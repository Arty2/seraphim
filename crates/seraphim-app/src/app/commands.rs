//! [`Command`] dispatch: what each command does to the app's state.

use egui::{Context, ViewportCommand};
use seraphim_core::profiles;
use seraphim_core::settings::{CanvasUnits, Settings, View};

use super::{Command, Confirm, Displays, ExitChoice, PatternWindowState, SeraphimApp};

impl SeraphimApp {
    pub fn dispatch(&mut self, ctx: &Context, cmd: Command) {
        seraphim_win::freeze::doing(&crate::freeze::command_name(&cmd));
        // What screens show of media waiting in Next is kept before anything changes.
        self.keep_on_air_media();
        let ui = &mut self.settings.ui;
        match cmd {
            Command::Remote(ask) => self.remote_ask(ctx, ask),
            Command::Virtual(edit) => self.edit_virtual(edit),
            Command::DemoConnect(key, on) => self.demo_connect(ctx, &key, on),
            Command::ToggleView => {
                ui.view = match ui.view {
                    View::Graphical => View::Tabular,
                    View::Tabular => View::Graphical,
                }
            }
            Command::TogglePreview => ui.preview = !ui.preview,
            Command::ToggleInteractive => {
                // The widget is all previews, whatever the full window's view and Preview.
                if self.widget.is_some() || (ui.preview && ui.view == View::Graphical) {
                    ui.interactive = !ui.interactive;
                }
            }
            Command::SetWidgetFps(fps, adaptive) => {
                self.settings.preview.widget_fps = fps;
                self.settings.preview.widget_fps_adaptive = adaptive;
            }
            Command::SetFps(fps, adaptive) => {
                ui.fps = fps;
                ui.fps_adaptive = adaptive;
            }
            Command::ToggleInspector => {
                ui.toggle_inspector();
            }
            Command::SetInspectorTab(tab) => ui.inspector_tab = tab,
            Command::ToggleUnits => {
                ui.canvas_units = match ui.canvas_units {
                    CanvasUnits::Pixels => CanvasUnits::Physical,
                    CanvasUnits::Physical => CanvasUnits::Pixels,
                }
            }
            Command::TogglePin => {
                ui.pinned = !ui.pinned;
                self.restack(ctx);
            }
            Command::LookForMpv => self.look_for_mpv(ctx),
            Command::DownloadUpdate => self.download_update(ctx),
            Command::InstallUpdate => self.install_update(ctx),
            Command::RollbackUpdate => self.rollback_update(ctx),
            Command::UpdateAndRestart => self.update_and_restart(ctx),
            Command::Restart => self.restart(ctx),
            Command::CheckUpdates => {
                let build = seraphim_core::update::BuildKind::current();
                if let Some(channel) = self.settings.window.channel_for(build)
                    && self.settings.window.check_updates
                    && !self.is_demo()
                {
                    let repaint = ctx.clone();
                    self.update_status = "checking".to_owned();
                    self.update_channel = channel;
                    self.update_rx = seraphim_win::update::start(
                        seraphim_core::update::REPO,
                        channel == seraphim_core::settings::UpdateChannel::PreRelease,
                        std::time::Duration::ZERO,
                        std::time::Duration::from_secs(24 * 60 * 60),
                        move || repaint.request_repaint(),
                    )
                    .inspect_err(|e| {
                        tracing::warn!(error = %e, "update check thread");
                        self.update_status = format!("failed: {e}");
                    })
                    .ok();
                }
            }
            Command::StartWindowDrag => ctx.send_viewport_cmd(ViewportCommand::StartDrag),
            Command::BeginResize(dir) => ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir)),
            // Always a way out: no minimizing onto a blacked-out screen.
            Command::Minimize if self.minimize_blocked() => {}
            Command::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            // A blackout changed by hand is yours: playing again leaves it.
            Command::ToggleBlackout(gdi) => {
                self.stop_blackouts.retain(|g| *g != gdi);
                self.toggle_blackout(ctx, gdi);
            }
            Command::FadeBlackout(gdi) => {
                self.stop_blackouts.retain(|g| *g != gdi);
                self.fade_blackout(ctx, gdi);
            }
            Command::BlackoutOthers(keep, on) => {
                let others: Vec<String> = self
                    .others_than(&keep)
                    .into_iter()
                    .filter(|g| self.is_blacked_out(g) != on)
                    .collect();
                for g in others {
                    self.fade_blackout(ctx, g);
                }
            }
            // In the demo the previews show no real desktop: the pointer stays put.
            Command::MovePointer(x, y) => {
                if !self.is_demo() {
                    seraphim_win::winlist::move_pointer(x, y);
                }
            }
            Command::FocusWindow(hwnd) => {
                if self.is_demo() {
                    // Bring it to the front of the made-up list.
                    if let Some(i) = self.windows.iter().position(|w| w.hwnd == hwnd) {
                        let w = self.windows.remove(i);
                        self.windows.insert(0, w);
                    }
                    self.demo_redraw = true;
                } else {
                    seraphim_win::winlist::focus(hwnd);
                }
                self.windows_at = None;
            }
            // The demo's video player: its full-screen key is its maximize.
            Command::RunPreferred(hwnd)
            | Command::Window(hwnd, seraphim_win::winlist::WindowCommand::Keys(_))
                if self.is_demo() && crate::demo::goes_full_screen(hwnd) =>
            {
                let maximize = seraphim_win::winlist::WindowCommand::Maximize;
                if !self.span_window(hwnd, maximize) {
                    self.demo_window(hwnd, maximize);
                }
                self.windows_at = None;
            }
            Command::RunPreferred(hwnd)
                if self
                    .settings
                    .window_actions
                    .preferred(&self.window_exe(hwnd))
                    == seraphim_core::winactions::Preferred::MaximizeRestore
                    && self.span_window(hwnd, seraphim_win::winlist::WindowCommand::Maximize) =>
            {
                self.windows_at = None;
            }
            Command::RunPreferred(hwnd) => {
                let exe = self.window_exe(hwnd);
                let preferred = self.settings.window_actions.preferred(&exe);
                if self.is_demo() {
                    self.demo_window(hwnd, preferred.into());
                } else {
                    seraphim_win::winlist::run_preferred(hwnd, preferred);
                    self.guard_behind(hwnd, preferred.into());
                }
                self.windows_at = None;
            }
            Command::Window(hwnd, cmd) if self.span_window(hwnd, cmd) => {
                self.windows_at = None;
            }
            Command::Window(hwnd, cmd) => {
                if self.is_demo() {
                    self.demo_window(hwnd, cmd);
                } else {
                    seraphim_win::winlist::run(hwnd, cmd);
                    self.guard_behind(hwnd, cmd);
                }
                self.windows_at = None;
            }
            Command::SetPreferred(exe, preferred) => {
                self.settings.window_actions.set_preferred(&exe, preferred);
            }
            Command::MinimizeAll(on) => {
                self.all_windows_on(on, seraphim_win::winlist::WindowCommand::Minimize);
            }
            Command::RestoreAll(on) => {
                self.all_windows_on(on, seraphim_win::winlist::WindowCommand::Restore);
            }
            Command::MoveWindow { hwnd, dx, dy } => {
                if self.is_demo() {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.hwnd == hwnd) {
                        w.rect.x += dx;
                        w.rect.y += dy;
                    }
                    self.demo_redraw = true;
                } else {
                    seraphim_win::winlist::move_by(hwnd, dx, dy);
                }
                self.windows_at = None;
            }
            // A question is waiting: nothing else that would need one goes ahead meanwhile.
            Command::SendWindow { .. } if self.confirm.is_some() => {}
            Command::SendWindow {
                hwnd,
                rect,
                unasked: false,
            } if self.settings.safety.warn_audience_drop
                && self.confirm.is_none()
                && self.lands_on_audience(rect) =>
            {
                self.confirm = Some(Confirm::Send { hwnd, rect });
            }
            Command::Confirmed(go) => {
                let asked = self.confirm.take();
                match asked {
                    Some(Confirm::Send { hwnd, rect }) if go => {
                        // Through the normal path, with the question answered.
                        self.dispatch(
                            ctx,
                            Command::SendWindow {
                                hwnd,
                                rect,
                                unasked: true,
                            },
                        );
                    }
                    #[cfg(feature = "apply")]
                    Some(Confirm::DdcChoice { key, code, value }) if go => {
                        self.set_ddc_choice(&key, code, value);
                    }
                    Some(Confirm::ProjectorStandby(key)) if go => {
                        // Asked a while ago: it may be the main display by now.
                        let m = self.monitors().iter().find(|m| m.key == key);
                        if m.is_none_or(|m| self.standby_allowed(m)) {
                            let to = seraphim_core::projector::Target::Standby;
                            self.power_projector(&key, to);
                        }
                    }
                    #[cfg(feature = "apply")]
                    Some(Confirm::Apply) if go => {
                        self.undo_into_history = 0;
                        self.forget_staged();
                        // Refused, the setup's projectors wait with its changes.
                        if self.apply_staged(true) {
                            self.switch_on_waiting();
                        }
                    }
                    _ => {}
                }
            }
            Command::SendWindow { hwnd, rect, .. } => {
                if self.is_demo() {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.hwnd == hwnd) {
                        w.rect = rect;
                    }
                    self.demo_redraw = true;
                } else {
                    // Sent to another monitor: brought forward there, and, if asked, its
                    // app's preferred action run (PowerPoint presents where it lands).
                    let preferred = self
                        .settings
                        .window_actions
                        .preferred(&self.window_exe(hwnd));
                    let then = match preferred {
                        seraphim_core::winactions::Preferred::Keys(k)
                            if self.settings.window_actions.run_on_send =>
                        {
                            Some(seraphim_win::winlist::WindowCommand::Keys(k))
                        }
                        _ => None,
                    };
                    // Onto the monitor Seraphim is on: behind Seraphim, or, with Seraphim
                    // maximized there, in front but restored.
                    let mine = self.self_rect.zip(self.hwnd).filter(|(me, _)| {
                        let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
                        let (mx, my) = (me.x + me.w / 2, me.y + me.h / 2);
                        self.monitors().iter().any(|m| {
                            m.mirror_of.is_none()
                                && m.rect.contains(cx, cy)
                                && m.rect.contains(mx, my)
                        })
                    });
                    match mine {
                        Some((_, me)) => seraphim_win::winlist::send_beside(
                            hwnd,
                            rect,
                            me.0,
                            self.maximized,
                            then,
                        ),
                        None => seraphim_win::winlist::move_all(vec![(hwnd, rect)], true, then),
                    }
                }
                self.windows_at = None;
            }
            Command::BringWindowsHere(to) => self.bring_windows_here(to),
            Command::ToggleMaximize => {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!self.maximized))
            }
            Command::WidgetMode => {
                if self.widget.is_some() {
                    self.exit_widget(ctx);
                } else {
                    self.enter_widget(ctx);
                }
            }
            Command::ShowWindow => {
                // The tray icon restores the full window (mockup 11).
                if self.widget.is_some() {
                    self.exit_widget(ctx);
                }
                self.hidden = false;
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            Command::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Command::Exit(choice) => {
                self.exit_prompt = false;
                match choice {
                    ExitChoice::Save => match self.active_profile().map(|p| p.name.clone()) {
                        Some(name) => {
                            if self.save_profile(&name) {
                                self.quit_now(ctx);
                            }
                        }
                        None => {
                            self.quit_after_save = true;
                            self.save_as_open = true;
                        }
                    },
                    ExitChoice::Discard => self.quit_now(ctx),
                    ExitChoice::Cancel => {}
                }
            }
            // With the Inspector closed nothing is selected: the Show panel, if open,
            // takes the monitor instead.
            Command::Select(key) if self.read_only() => {
                if let Some(w) = &mut self.pattern_window {
                    w.last = Some(key);
                }
            }
            Command::Select(key) => {
                // The panel on a screen that isn't connected follows the selection again.
                if let Some(w) = &mut self.pattern_window
                    && w.last.as_ref().is_some_and(|l| {
                        !matches!(&self.displays, Displays::Ready(m) if m.iter().any(|m| &m.key == l))
                    })
                {
                    w.last = Some(key.clone());
                }
                self.selected = Some(key);
            }
            Command::Deselect => {
                self.selected = None;
            }
            // A toggle: on until clicked again. The demo marks its tiles instead.
            Command::Identify if self.identifying() => {
                self.identify = None;
                self.identify_demo = false;
            }
            Command::Identify if self.is_demo() => self.identify_demo = true,
            Command::Identify => {
                let monitors = self.monitors();
                // Screens staged to stop duplicating still show the desktop they copy:
                // their label carries a map of where they'll go instead.
                let mut maps = self.staging.extend_maps(monitors);
                let labels = monitors
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let scale = m.scale_pct.unwrap_or(100);
                        // Mirrored screens show the same desktop: their labels go side
                        // by side.
                        let before =
                            monitors[..i].iter().filter(|o| o.rect == m.rect).count() as i32;
                        // The nickname over the model, or the model over the resolution.
                        let model = m.model();
                        let map = maps
                            .iter()
                            .position(|e| e.own == m.number)
                            .map(|i| maps.swap_remove(i).screens);
                        let title = m.nickname.clone().unwrap_or_else(|| model.clone());
                        // What its tile says: model, size, port and card; the mode; color.
                        let (mode, colour) = crate::specs::tile_lines(&self.i18n, m);
                        let lines = if map.is_some() {
                            vec![self.i18n.t("identify-extends")]
                        } else {
                            vec![crate::specs::subtitle(&self.i18n, m), mode, colour]
                        };
                        seraphim_win::overlay::Label {
                            number: m.number,
                            title,
                            lines,
                            primary: m.primary,
                            audience: self.show.is_audience(&m.key.id()),
                            rect: m.rect,
                            scale_pct: scale,
                            nth: before,
                            map,
                        }
                    })
                    .collect();
                self.identify = seraphim_win::overlay::identify(labels);
            }
            Command::Open(target) => seraphim_win::shell::open(&target),
            Command::CopyText(text) => ctx.copy_text(text),
            Command::OpenSettings(open) => self.settings_open = open,
            Command::OpenDevices(open) => {
                if open && self.devices_open {
                    let window = crate::views::devices::window_id();
                    ctx.send_viewport_cmd_to(window, egui::ViewportCommand::Focus);
                }
                self.devices_open = open;
            }
            Command::OpenSettingsAt(section) => {
                // Settings opens at the remembered section.
                self.settings.ui.settings_section = section;
                self.settings_open = true;
            }
            Command::UpdateSettings(new) => {
                if new.window.start_with_windows != self.settings.window.start_with_windows
                    && !self.is_demo()
                {
                    seraphim_win::shell::set_autostart(new.window.start_with_windows);
                }
                let history_size = new.safety.history_size as usize;
                self.settings = *new;
                super::settle_preview(&mut self.settings.ui, &mut self.show);
                seraphim_win::sync_audio::set_offset_ms(self.settings.test_pattern.sync_offset_ms);
                self.reapply_prefs();
                let trimmed = history_size < self.history.len();
                self.history.set_max(history_size);
                if trimmed {
                    self.save_history();
                }
            }
            // Any other change to the sound while a mute fades out cancels it (the fade's
            // own steps come through `fade_mute` / `finish_mute`, flagged).
            // Unmuted another way (the keyboard's Mute key) mid-fade: back to the level
            // from before, as Seraphim's own unmute.
            Command::SetMute(false) if self.mute_after.is_some() && !self.mute_fading_step => {
                self.fade_mute(ctx, false);
            }
            c @ (Command::SetVolume(_) | Command::RampVolume(_))
                if self.mute_after.is_some() && !self.mute_fading_step =>
            {
                self.mute_after = None;
                self.unmute_to = None;
                self.mute_fading_step = true;
                self.dispatch(ctx, c);
                self.mute_fading_step = false;
            }
            Command::SetVolume(v) => {
                self.ramping = None;
                if let Some(a) = &self.audio {
                    a.set_volume(v);
                }
                // Show it at once, and keep it over reports that predate it.
                let output = self.audio_state.as_ref().and_then(|s| s.default_id.clone());
                self.audio_requested
                    .volume(v, output.as_deref(), std::time::Instant::now());
                if let Some(s) = &mut self.audio_state {
                    s.volume = v;
                }
            }
            Command::RampVolume(v) => {
                // Reports during the fade are the fade itself: let them through.
                self.audio_requested.clear();
                let fade = self.settings.test_pattern.fade_ms;
                let until =
                    std::time::Instant::now() + std::time::Duration::from_millis(u64::from(fade));
                self.ramping = Some((until, v));
                match &self.audio {
                    Some(a) => a.ramp_volume(v, fade),
                    None => {
                        if let Some(s) = &mut self.audio_state {
                            s.volume = v;
                        }
                    }
                }
            }
            Command::FadeMute(mute) => self.fade_mute(ctx, mute),
            Command::SetMute(m) => {
                if let Some(a) = &self.audio {
                    a.set_mute(m);
                }
                let output = self.audio_state.as_ref().and_then(|s| s.default_id.clone());
                self.audio_requested
                    .muted(m, output.as_deref(), std::time::Instant::now());
                if let Some(s) = &mut self.audio_state {
                    s.muted = m;
                }
            }
            Command::SetOutput(id) => {
                // The one left is as asked, not part way there.
                self.settle_sound();
                // The new output has its own volume.
                self.audio_requested.clear();
                if self.is_demo()
                    && let Some(s) = &mut self.audio_state
                {
                    s.default_id = Some(id.clone());
                }
                if let Some(a) = &self.audio {
                    a.set_default(&id);
                }
            }
            Command::ResetSettings => {
                let keep_ui = self.settings.ui.clone();
                let keep_version = self.settings.last_seen_version.clone();
                // Nicknames and sizes belong to the monitors, not to the settings.
                let keep_monitors = self.settings.monitors.clone();
                if self.settings.window.start_with_windows && !self.is_demo() {
                    seraphim_win::shell::set_autostart(false);
                }
                // The Sync click's offset lives beside the settings too: back to 0 with them.
                seraphim_win::sync_audio::set_offset_ms(0);
                let had_image = self.any_media_picked();
                self.settings = Settings {
                    ui: keep_ui,
                    last_seen_version: keep_version,
                    monitors: keep_monitors,
                    remote: self.settings.remote.reset(),
                    ..Settings::default()
                };
                tracing::info!("settings reset to defaults");
                self.sound_volume_changed();
                self.reapply_prefs();
                if had_image {
                    self.forget_picture(ctx);
                }
                let history_size = self.settings.safety.history_size as usize;
                let trimmed = history_size < self.history.len();
                self.history.set_max(history_size);
                if trimmed {
                    self.save_history();
                }
            }
            Command::SaveProfile => match self.active_profile().map(|p| p.name.clone()) {
                Some(name) => {
                    self.save_profile(&name);
                }
                None => self.save_as_open = true,
            },
            Command::OpenSaveAs(open) => {
                self.save_as_open = open;
                if !open {
                    // Save As cancelled: so is quitting after it.
                    self.quit_after_save = false;
                }
            }
            Command::SaveProfileAs(name) => {
                let existing: Vec<&str> = self.profiles.iter().map(|p| p.name.as_str()).collect();
                let name = profiles::unique_name(&name, &existing);
                // Quitting after it is for this Save As only, saved or not.
                let then_quit = std::mem::take(&mut self.quit_after_save);
                if self.save_profile(&name) && then_quit {
                    self.quit_now(ctx);
                }
                self.save_as_open = false;
            }
            Command::SelectProfile(name) => {
                self.undo_into_history = 0;
                self.settings.ui.profile.clone_from(&name);
                self.load_profile(&name);
                self.setup_picked(&name);
            }
            Command::OpenProfiles(open) => self.profiles_open = open,
            Command::OpenPalette(open) => self.palette_open = open,
            Command::RememberAction(label) => {
                if self.settings.safety.remember_actions {
                    self.settings.ui.remember_action(&label);
                }
            }
            Command::MusicSeed(seed) => self.music_seed(seed),
            Command::ForgetAction(label) => {
                self.settings.ui.forget_action(&label);
            }
            Command::RenameProfile { from, to } => {
                let to = to.trim().to_owned();
                let taken = self
                    .profiles
                    .iter()
                    .any(|p| p.name != from && p.name.eq_ignore_ascii_case(&to));
                if to.is_empty() || taken || to == from {
                    return;
                }
                if let Some(i) = self.profiles.iter().position(|p| p.name == from) {
                    let mut p = self.profiles[i].clone();
                    p.name.clone_from(&to);
                    // Only what's on disk changes the list.
                    if let Err(e) = self.profile_store.rename(&from, &p) {
                        self.profile_error("profile-save-failed", &from, &e);
                        return;
                    }
                    self.profiles[i] = p;
                    if self.settings.ui.profile == from {
                        self.settings.ui.profile.clone_from(&to);
                    }
                    if self.staged_profile.as_ref() == Some(&from) {
                        self.staged_profile = Some(to.clone());
                    }
                    self.staging.rename_picked(&from, &to);
                    self.sort_profiles();
                }
            }
            Command::DuplicateProfile(name) => {
                let existing: Vec<&str> = self.profiles.iter().map(|p| p.name.as_str()).collect();
                if let Some(p) = self.profiles.iter().find(|p| p.name == name) {
                    let mut copy = p.clone();
                    copy.name = profiles::unique_name(&name, &existing);
                    self.store_profile(copy);
                }
            }
            Command::DeleteProfile(name) => {
                if let Err(e) = self.delete_profile(&name) {
                    self.profile_error("profile-delete-failed", &name, &e);
                }
            }
            Command::UpdateProfileFromCurrent(name) => {
                self.save_profile(&name);
            }
            Command::ImportProfiles => self.import_profiles(ctx),
            Command::DropMedia(screen, path) => {
                self.import_media(ctx, path, Some(Some(screen)), None);
            }
            Command::ExportProfiles => self.export_profiles(ctx),
            Command::SetNickname(key, name) => {
                let name: String = name
                    .trim()
                    .chars()
                    .take(seraphim_core::settings::NICKNAME_MAX)
                    .collect();
                let prefs = self.settings.monitors.entry(key.id()).or_default();
                prefs.nickname = Some(name).filter(|n| !n.is_empty());
                self.settings.monitors.retain(|_, p| !p.is_empty());
                self.reapply_prefs();
            }
            Command::ShowPattern { gdi_name, pattern } => self.show_pattern(ctx, gdi_name, pattern),
            Command::Screen(gdi, edit) => {
                // A message sent is kept for the message field's list.
                if let super::ScreenEdit::Message(text) = &edit {
                    self.settings.test_pattern.remember_message(text);
                }
                let now = seraphim_win::os::now();
                // Preview off: whatever the edit set goes Live.
                let direct = !self.settings.ui.show_preview;
                self.edit_screen(ctx, &gdi, |s| {
                    edit.apply(s, now);
                    if direct {
                        s.stage_all(false);
                    }
                });
            }
            Command::SetShowPreview(on) => {
                // Off: what waits in Preview is thrown away and every section goes Live;
                // no screen changes.
                // On: the sections with nothing on the screen go to Preview, ready to set
                // up; what shows stays Live.
                if on {
                    let ids: Vec<String> = self
                        .monitors()
                        .iter()
                        .filter(|m| m.mirror_of.is_none())
                        .map(|m| m.key.id())
                        .chain(self.own_virtuals().map(|(_, id)| id))
                        .collect();
                    self.show.preview_empty(ids.iter().map(String::as_str));
                } else {
                    self.drop_previews(ctx);
                }
                self.settings.ui.show_preview = on;
            }
            Command::ToggleAudience(key) => {
                let id = key.id();
                let on = !self.show.is_audience(&id);
                self.show.set_audience(&id, on);
            }
            Command::Panic => self.panic(ctx, false),
            Command::FadePanic => self.panic(ctx, true),
            Command::PanicScreens(fade) => self.panic_screens(ctx, fade, false),
            #[cfg(feature = "apply")]
            Command::SetDdc(key, code, pct) => self.set_ddc(&key, code, pct),
            // Turning it off or away, asked first (Settings → Safety).
            #[cfg(feature = "apply")]
            Command::SetDdcChoice(key, code, value)
                if self.settings.safety.confirm_disable
                    && (code == seraphim_core::ddc::INPUT_VCP
                        || value != seraphim_core::ddc::POWER_ON) =>
            {
                self.confirm = Some(Confirm::DdcChoice { key, code, value });
            }
            #[cfg(feature = "apply")]
            Command::SetDdcChoice(key, code, value) => self.set_ddc_choice(&key, code, value),
            #[cfg(not(feature = "apply"))]
            Command::SetDdcChoice(..) => {}
            Command::TurnOnDdc(key) => self.turn_on_ddc(&key),
            Command::ConnectProjector(..)
            | Command::CancelProjector(_)
            | Command::ForgetProjector(_)
            | Command::PowerProjector(..)
            | Command::SwitchOnWithSetup(..) => self.projector_command(cmd),
            Command::OpenPatternWindow(target) => {
                // The panel follows the selection: opened for a monitor, that monitor is
                // selected, so it shows that one whichever was selected before.
                // A screen that isn't connected is selected too: the Inspector shows
                // what's known of it.
                if let Some(k) = &target
                    && self.selected.as_ref() != Some(k)
                {
                    self.dispatch(ctx, Command::Select(k.clone()));
                }
                // Floating, it may be open already behind Seraphim's window: brought to
                // the front, so the click that opened it always shows it.
                if target.is_some() && self.pattern_window.is_some() && !self.patterns_docked() {
                    ctx.send_viewport_cmd_to(
                        crate::views::pattern_window::floating_id(),
                        ViewportCommand::Focus,
                    );
                }
                let in_widget = self.widget.is_some();
                self.pattern_window = target.map(|k| {
                    PatternWindowState::opened(self.pattern_window.as_ref(), k, in_widget)
                });
            }
            Command::PointerInSection(over) => {
                self.focus.pointer(over, super::remote::now_ms());
                ctx.request_repaint();
            }
            Command::DockPatternWindow(dock) => {
                if let Some(w) = &mut self.pattern_window {
                    w.quiet = false;
                    w.docked = dock;
                }
            }
            Command::PinPatternWindow(pin) => {
                if let Some(w) = &mut self.pattern_window {
                    w.on_top = pin;
                }
            }
            Command::ChoosePatternImage => self.choose_pattern_image(ctx),
            Command::UseRecentImage(name) => self.use_recent_image(ctx, &name),
            Command::UseRecentOn(gdi, name) => {
                self.media_target(ctx, &gdi);
                if self.settings.test_pattern.image != name {
                    self.use_recent_image(ctx, &name);
                }
            }
            Command::SyncScreens(gdi, on) => self.set_sync_screens(ctx, &gdi, on),
            Command::UseCamera(Some(source)) => {
                if self.mpv_found.is_none() {
                    self.look_for_mpv(ctx);
                }
                // Kept as the media's source (it comes back after a restart), not in the
                // recent list.
                self.settings.test_pattern.image = source;
                self.settings.test_pattern.subtitles = Default::default();
                self.load_pattern_image(ctx);
                self.reopen_patterns(ctx);
            }
            Command::UseCamera(None) => {
                if seraphim_core::video::is_live(&self.settings.test_pattern.image) {
                    self.settings.test_pattern.image.clear();
                    self.load_pattern_image(ctx);
                    self.reopen_patterns(ctx);
                }
            }
            Command::DownloadLink(link) => {
                if let Some(link) = seraphim_core::video::parse_link(&link) {
                    self.download_link(ctx, link);
                }
            }
            Command::SetCameraSize(size) => {
                self.settings.test_pattern.set_camera_size(size);
                // A camera showing now, on any screen, opens again at the new size.
                if !self.cameras_used().is_empty() {
                    self.reopen_patterns(ctx);
                }
            }
            Command::SetCameraEffects(effects) => {
                self.settings.test_pattern.camera_effects = effects.to_string();
            }
            Command::UseLink(link) => {
                if let Some(link) = seraphim_core::video::parse_link(&link) {
                    self.use_recent_image(ctx, &link);
                }
            }
            Command::ListCameras => {
                let list = std::sync::Arc::clone(&self.cameras);
                let wake = ctx.clone();
                let spawned = std::thread::Builder::new()
                    .name("cameras".into())
                    .spawn(move || {
                        let mut found = seraphim_win::media::cameras();
                        tracing::info!(cameras = found.len(), "cameras listed");
                        {
                            let mut l = seraphim_core::locks::lock(&list);
                            // A camera in use can't be asked: what's known from
                            // before stays.
                            for c in &mut found {
                                let old = l.iter().flatten().find(|old| old.name == c.name);
                                c.native = c.native.or_else(|| old?.native);
                                c.effects = c.effects.or_else(|| old?.effects);
                            }
                            *l = Some(found)
                        };
                        wake.request_repaint();
                    });
                if let Err(e) = spawned {
                    tracing::warn!(error = %e, "cameras not listed");
                }
            }
            Command::PlaySound(i) => self.press_sound(i, seraphim_core::playlist::How::Key),
            Command::SoundBack(i) => self.press_sound(i, seraphim_core::playlist::How::KeyBack),
            Command::ClickSound(i, double) => self.press_sound(
                i,
                if double {
                    seraphim_core::playlist::How::DoubleClick
                } else {
                    seraphim_core::playlist::How::Click
                },
            ),
            Command::StopSounds => self.stop_sounds(),
            Command::StopSound(i) => {
                if self.sound_playing() == Some(i) {
                    self.stop_sound();
                }
            }
            Command::ToggleMusic => self.toggle_music(),
            Command::PlayMusic => self.play_music(),
            Command::ShuffleMusic => self.shuffle_music(),
            Command::StopMusic => self.stop_music(),
            Command::SetLooping(i, on) => self.settings.sounds.set_looping(i, on),
            Command::SetLoopMode(i, mode) => self.settings.sounds.set_loop_mode(i, mode),
            Command::SoundTransport(i, t) => self.sound_transport(i, t),
            Command::MusicBack => self.music_back(),
            Command::MusicPick(k) => self.music_pick(k),
            Command::ChooseSound(slot) => {
                let dialog = rfd::FileDialog::new().add_filter(
                    self.i18n.t("filter-sounds"),
                    &[
                        seraphim_core::sounds::SOUND_TYPES,
                        seraphim_core::playlist::PLAYLIST_TYPES,
                    ]
                    .concat(),
                );
                let title = self.i18n.t("file-dialog-sound");
                self.pick_file(ctx, dialog, title, move |p| {
                    super::media::Picked::Sound(slot, p)
                });
            }
            Command::SetBellsAtZero(on) => {
                self.settings.sounds.bells_at_zero = on;
                // The marks above the digits change.
                self.reopen_patterns(ctx);
            }
            Command::SetChimeAtWarning(on) => {
                self.settings.sounds.chime_at_warning = on;
                self.reopen_patterns(ctx);
            }
            Command::SetFadeAtZero(on) => self.settings.sounds.fade_at_zero = on,
            Command::SetSoundVolume(pct) => {
                self.settings.sounds.volume_pct = pct.min(100);
                self.sound_volume_changed();
            }
            Command::SelectMediaSlot(k) => {
                self.media_slot = k.min(seraphim_core::settings::MEDIA_SLOTS - 1);
                if let Some(name) = self.settings.test_pattern.slots()[self.media_slot] {
                    let name = name.to_owned();
                    self.use_recent_image(ctx, &name);
                }
            }
            Command::MoveMediaSlot(from, to) => {
                self.settings.test_pattern.move_slot(from, to);
                self.media_slot = seraphim_core::settings::moved_slot(self.media_slot, from, to);
            }
            Command::RevealMedia => {
                // The picked place's file (a camera may be playing instead).
                let slots = self.settings.test_pattern.slots();
                let picked = slots
                    .get(self.media_slot)
                    .copied()
                    .flatten()
                    .map(str::to_owned);
                // A link or a camera isn't in a folder.
                if let Some(name) = picked
                    && Self::media_name_ok(&name)
                    && !seraphim_core::video::is_stream(&name)
                {
                    seraphim_win::shell::reveal(&self.media_path(&name));
                }
            }
            // Each staged edit is one step for Undo (and Ctrl+Z starts over from it).
            Command::StageMove(..)
            | Command::Nudge(..)
            | Command::StagePrimary(..)
            | Command::StageMode(..)
            | Command::StageRotation(..)
            | Command::StageScale(..)
            | Command::StageHdr(..)
            | Command::StageMirror(..)
            | Command::Unstage(..)
            | Command::DiscardStaged
            | Command::ForgetDisplay(..)
            | Command::RelocateDisconnected(..)
            | Command::PlanMonitor { .. }
            | Command::PrepareDisplay(..)
                if std::mem::take(&mut self.undo_into_history) > 0 =>
            {
                self.dispatch(ctx, cmd);
            }
            Command::StageMove(key, x, y) => self.staging.edit(|s| s.set_position(&key, x, y)),
            Command::Nudge(dx, dy) => {
                if let Some(key) = self.selected.clone() {
                    self.staging.edit(|s| s.nudge(&key, dx, dy));
                }
            }
            // Not connected: the primary once it connects.
            Command::StagePrimary(key) if !self.monitors().iter().any(|m| m.key == key) => {
                if let Some((_, mut d)) = self.gone_entry(&key) {
                    d.primary = true;
                    self.prepare_display(d);
                }
            }
            Command::StagePrimary(key) => self.staging.edit(|s| s.set_primary(&key)),
            Command::StageMode(key, mode) => self.staging.edit(|s| s.set_mode(&key, mode)),
            Command::StageRotation(key, r) => self.staging.edit(|s| s.set_rotation(&key, r)),
            Command::StageScale(key, pct) => self.staging.edit(|s| s.set_scale(&key, pct)),
            Command::StageHdr(key, on) => self.staging.edit(|s| s.set_hdr(&key, on)),
            Command::Join(key, with) => self.set_join(ctx, &key, with),
            Command::SetOverlap(key, px) => {
                if let Some(j) = self.joins.iter_mut().find(|j| j.has(&key)) {
                    j.overlap_px = px;
                }
                self.joins_changed(ctx, &key);
            }
            Command::SetSeam(key, on) => {
                if let Some(j) = self.joins.iter_mut().find(|j| j.has(&key)) {
                    j.seam = on;
                }
                self.joins_changed(ctx, &key);
            }
            Command::SetSeamFade(key, on) => {
                if let Some(j) = self.joins.iter_mut().find(|j| j.has(&key)) {
                    j.fade = on;
                }
            }
            Command::SetDesktopOverlap(key, on) => {
                if let Some(j) = self.joins.iter_mut().find(|j| j.has(&key)) {
                    j.desktop = on;
                }
                self.joins_changed(ctx, &key);
            }
            Command::StageMirror(key, of) => {
                self.staging.edit(|s| s.stage_mirror(&key, of));
            }
            Command::Unstage(change) => {
                let monitors = match &self.displays {
                    Displays::Ready(m) => m.as_slice(),
                    _ => &[],
                };
                self.staging.edit(|s| s.revert(&change, monitors));
            }
            Command::ForgetDisplay(k) => {
                // Taken out, it has no outline or row left to show as selected.
                if self.selected.as_ref() == Some(&k) {
                    self.selected = None;
                }
                self.staging.edit(|s| s.forget(&k));
            }
            Command::RelocateDisconnected(moves) => self.staging.edit(|s| {
                for (k, dx, dy) in &moves {
                    s.relocate(k, *dx, *dy);
                }
            }),
            Command::PlanMonitor { rect, size_mm } => self.plan_monitor(rect, size_mm),
            Command::MatchPlanned(placeholder, real) => {
                self.planned_choice = None;
                self.match_planned(&placeholder, &real);
            }
            Command::ClosePlannedChoice => self.planned_choice = None,
            Command::PrepareDisplay(d) => self.prepare_display(*d),
            Command::DiscardStaged => {
                let monitors = match &self.displays {
                    Displays::Ready(m) => m.as_slice(),
                    _ => &[],
                };
                self.staging.discard(monitors);
                self.staging.take_picked();
                self.staged_open = false;
                #[cfg(feature = "apply")]
                let _ = self.apply_error.take();
                self.staged_profile = None;
            }
            Command::Undo => {
                // Staged steps first; past them, the applied changes, one older each time.
                let into_history = self.undo_into_history > 0 || !self.staging.can_undo();
                if !into_history {
                    self.staging.undo();
                } else if self.undo_into_history < self.history.len() {
                    let n = self.undo_into_history;
                    self.dispatch(ctx, Command::UndoHistory(n));
                    self.undo_into_history = n + 1;
                }
            }
            Command::Redo => {
                self.undo_into_history = 0;
                self.staging.redo();
            }
            Command::OpenStaged(open) => {
                self.staged_open = open;
                if open {
                    self.history_open = false;
                }
            }
            Command::OpenHistory(open) => {
                self.history_open = open;
                if open {
                    self.staged_open = false;
                }
            }
            Command::UndoHistory(n) => {
                // From the History list: Ctrl+Z starts over (the Undo key sets it after).
                self.undo_into_history = 0;
                self.staging.take_picked();
                if let Some(e) = self.history.iter().nth(n) {
                    let before = e.before.clone();
                    let missing = self.staging.edit(|s| s.stage_setup(&before));
                    // Not its description, which can name a profile or a display.
                    tracing::info!(missing, "undo staged");
                    self.staged_profile = None;
                    self.history_open = false;
                    self.staged_open = true;
                }
            }
            // The demo's monitors are made up: Apply puts the staged setup in place at
            // once, and their windows (and the primary's icons) go along.
            // Each Apply that goes ahead first takes the disconnected monitors staged for
            // it out of the current profile (`forget_staged`).
            Command::Apply if self.is_demo() => {
                self.forget_staged();
                self.demo_apply(ctx);
                self.switch_on_waiting();
            }
            #[cfg(feature = "apply")]
            Command::Apply if self.confirm.is_some() => {}
            #[cfg(feature = "apply")]
            Command::Apply if self.apply_touches_audience() => {
                self.confirm = Some(Confirm::Apply);
            }
            #[cfg(feature = "apply")]
            Command::Apply => {
                self.undo_into_history = 0;
                self.forget_staged();
                // Refused, the setup's projectors wait with its changes.
                if self.apply_staged(true) {
                    self.switch_on_waiting();
                }
            }
            #[cfg(not(feature = "apply"))]
            Command::Apply => {
                // A profile's file is still Seraphim's own to change.
                self.forget_staged();
                // Without the `apply` feature nothing here changes the displays.
                tracing::info!(
                    "Apply is switched off in this build; {} staged change(s) kept",
                    self.staging.changes(self.monitors()).len()
                );
            }
            #[cfg(feature = "apply")]
            Command::KeepApplied => self.keep_applied(),
            #[cfg(feature = "apply")]
            Command::RevertApplied => self.revert_applied(),
            Command::Typed(t) => self.typed = t,
            Command::StopVideo => self.stop_video(ctx),
            Command::ToggleVideoPause => {
                self.pause_shown(!self.video_paused);
                if !self.video_paused {
                    self.resume_shown(ctx);
                }
            }
            Command::SetVideoLoop(on) => {
                self.settings.test_pattern.video_loop = on;
                self.reopen_patterns(ctx);
            }
            Command::SetVideoMuted(on) => {
                self.settings.test_pattern.video_muted = on;
                self.reopen_patterns(ctx);
            }
            Command::SetVideoVolume(pct) => {
                self.settings.test_pattern.video_volume_pct =
                    pct.min(*seraphim_core::settings::VIDEO_VOLUME.end());
                self.reopen_patterns(ctx);
            }
            Command::SyncVideos(gdi, on) => self.set_sync_videos(ctx, &gdi, on),
            Command::SetSubtitles(s) => {
                self.settings.test_pattern.subtitles = s;
                self.reopen_patterns(ctx);
            }
            Command::ChooseSubtitles => self.choose_subtitles(ctx),
            Command::ListSubtitles => {
                let name = self.settings.test_pattern.image.clone();
                let path = self.media_path(&name);
                self.media_workers.beside(ctx, name, path);
            }
            Command::SetImageScale(pct) => {
                self.settings.test_pattern.scale_pct = pct.clamp(
                    *seraphim_core::settings::IMAGE_SCALE.start(),
                    *seraphim_core::settings::IMAGE_SCALE.end(),
                );
                self.reopen_patterns(ctx);
            }
            Command::SetMediaRotation(deg) => {
                self.settings.test_pattern.rotation_deg = deg % 360;
                self.turn_pattern_image(ctx);
                self.reopen_patterns(ctx);
            }
            Command::SetMediaFlip(flip) => {
                self.settings.test_pattern.flip = flip;
                self.turn_pattern_image(ctx);
                self.reopen_patterns(ctx);
            }
            Command::SetMediaOffset(x, y) => {
                let r = seraphim_core::settings::MEDIA_OFFSET;
                self.settings.test_pattern.offset_x = x.clamp(*r.start(), *r.end());
                self.settings.test_pattern.offset_y = y.clamp(*r.start(), *r.end());
                self.reopen_patterns(ctx);
            }
            Command::SetImageFit(fit) => {
                self.settings.test_pattern.fit = fit;
                self.reopen_patterns(ctx);
            }
            Command::SetPhysicalSize(key, size) => {
                // Fitted into the accepted range, keeping its shape (dropped, the field would
                // seem to refuse the value); `None` goes back to EDID.
                let size = size.map(seraphim_core::settings::fit_size_mm);
                self.settings.monitors.entry(key.id()).or_default().size_mm = size;
                self.settings.monitors.retain(|_, p| !p.is_empty());
                self.reapply_prefs();
                // A planned display's size is the setup's too: what a new display is
                // matched by.
                if let Some(size) = size {
                    self.edit_active_profile(|p| {
                        let d = p.displays.iter_mut().find(|d| d.key == key && d.planned);
                        d.map(|d| d.size_mm = Some(size)).is_some()
                    });
                }
            }
            Command::AddPlanned => self.add_planned(ctx),
            Command::RemoveNotConnected(name) => {
                let Some(mut p) = self.profiles.iter().find(|p| p.name == name).cloned() else {
                    return;
                };
                let by = self.settings.profiles.match_by;
                let before = p.displays.clone();
                if p.remove_not_connected(self.monitors(), by) > 0 {
                    let gone: Vec<_> = before
                        .iter()
                        .filter(|d| !p.displays.iter().any(|o| o.key == d.key))
                        .map(|d| d.key.clone())
                        .collect();
                    if self.store_profile(p) {
                        for key in &gone {
                            self.drop_planned(key);
                        }
                        if self.selected.as_ref().is_some_and(|k| gone.contains(k)) {
                            self.selected = None;
                        }
                    }
                }
            }
        }
    }
}
