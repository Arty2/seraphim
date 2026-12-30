//! `seraphim-cli` control requests, answered on the UI thread.

use egui::Context;

use super::outputs::render_screen;
use super::{Command, ScreenEdit, SeraphimApp};

impl SeraphimApp {
    /// Answers `seraphim-cli`'s requests: the same commands as the UI's buttons.
    pub(super) fn control_requests(&mut self, ctx: &Context) {
        let Some(rx) = &self.control_rx else {
            return;
        };
        // Started by seraphim-cli, the pipe is up before the first reading of the
        // monitors: requests wait for it (and for the show it restores), or they'd find
        // no screens, or be undone by the restore.
        if matches!(self.displays, super::Displays::Reading) {
            return;
        }
        self.control_ready
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let requests: Vec<ControlRequest> = rx.try_iter().collect();
        for (request, reply_to) in requests {
            // An update check answers once GitHub has (`update_checked`).
            if let seraphim_core::control::Request::UpdateCheck { install } = request {
                tracing::info!(install, "seraphim-cli request: update");
                match self.control_update(ctx, install) {
                    Ok(()) => self.update_waiters.push(UpdateWaiter { install, reply_to }),
                    Err(reply) => {
                        let _ = reply_to.send(reply);
                    }
                }
                continue;
            }
            // A screenshot is drawn here and saved on a worker, which answers.
            if let seraphim_core::control::Request::Screenshot {
                target,
                path,
                replace,
            } = request
            {
                tracing::info!(replace, "seraphim-cli request: screenshot");
                match self.control_screenshot(&target, std::path::Path::new(&path), replace) {
                    Ok(job) => {
                        let spawned = std::thread::Builder::new()
                            .name("cli-screenshot".into())
                            .spawn(move || {
                                let reply = match job() {
                                    Ok(()) => seraphim_core::control::Reply::ok(),
                                    // Refusing to replace a file is what was asked for
                                    // (no --replace): not worth a warning.
                                    Err(e) if e.exists => {
                                        tracing::info!(error = %e.message, "screenshot not saved");
                                        seraphim_core::control::Reply::failed(e.message)
                                    }
                                    Err(e) => {
                                        tracing::warn!(error = %e.message, "screenshot not saved");
                                        seraphim_core::control::Reply::failed(e.message)
                                    }
                                };
                                let _ = reply_to.send(reply);
                            });
                        if let Err(e) = spawned {
                            tracing::error!(error = %e, "screenshot not saved");
                        }
                    }
                    Err(reply) => {
                        let _ = reply_to.send(reply);
                    }
                }
                continue;
            }
            let reply = self.control(ctx, request);
            let _ = reply_to.send(reply);
        }
    }

    /// Starts the update check for seraphim-cli's `update check` or `update`, or why it
    /// can't be: the demo, a development build, update checks off, an update under way.
    fn control_update(
        &mut self,
        ctx: &Context,
        install: bool,
    ) -> Result<(), seraphim_core::control::Reply> {
        use seraphim_core::control::Reply;
        if self.is_demo() {
            return Err(Reply::failed("the demo doesn't check for updates"));
        }
        let build = seraphim_core::update::BuildKind::current();
        if self.settings.window.channel_for(build).is_none() {
            return Err(Reply::failed(
                "this build is not a release: it never checks for updates",
            ));
        }
        if !self.settings.window.check_updates {
            return Err(Reply::failed(
                "update checks are off (Settings > About > Check for Updates Automatically)",
            ));
        }
        if install && !self.can_self_update() {
            return Err(Reply::failed("this copy can't update itself"));
        }
        if self.updater.busy() {
            return Err(Reply::failed("an update is under way"));
        }
        // One check answers every request waiting; a new one only when none runs.
        if self.update_status != "checking" {
            self.dispatch(ctx, Command::CheckUpdates);
        }
        // It didn't start: nothing would answer.
        if self.update_status != "checking" {
            return Err(Reply::failed("the update check didn't start"));
        }
        Ok(())
    }

    /// The screens Black Out All Other Screens acts on for screen `keep` (a display name):
    /// every other, but no duplicate, nor any screen where `keep` is (a blackout there
    /// would cover it too), and the virtual ones the audience sees (as for the panic
    /// button, a speaker's timer stays).
    pub fn others_than(&self, keep: &str) -> Vec<String> {
        let kept = self
            .monitors()
            .iter()
            .find(|m| m.gdi_name == keep)
            .map(|m| m.rect);
        self.monitors()
            .iter()
            .filter(|m| m.gdi_name != keep && m.mirror_of.is_none() && Some(m.rect) != kept)
            .map(|m| m.gdi_name.clone())
            .chain(
                self.own_virtuals()
                    .filter(|(gdi, id)| gdi != keep && self.show.is_audience(id))
                    .map(|(gdi, _)| gdi),
            )
            .collect()
    }

    /// The screens a request names (display names), or why there are none.
    pub(super) fn control_targets(
        &self,
        target: &seraphim_core::control::Target,
    ) -> Result<Vec<String>, seraphim_core::control::Reply> {
        use seraphim_core::control::{Reply, Target};
        // A virtual screen with another's show: that display.
        if let Target::Id(id) = target
            && let Some(source) = self.show.virtual_screen(id).and_then(|v| v.follows.clone())
        {
            return self.control_targets(&Target::Id(source));
        }
        let found: Vec<String> = match target {
            Target::Focused => match self.focused_screen() {
                Some(gdi) => vec![gdi],
                None => return Err(Reply::not_found("the Show panel is closed")),
            },
            Target::Number(n) => self
                .monitors()
                .iter()
                .filter(|m| m.mirror_of.is_none() && m.number == *n)
                .map(|m| m.gdi_name.clone())
                .collect(),
            _ => self
                .monitors()
                .iter()
                .filter(|m| m.mirror_of.is_none())
                .map(|m| (m.gdi_name.clone(), m.key.id()))
                .chain(self.own_virtuals())
                .filter(|(_, id)| match target {
                    Target::Id(wanted) => id == wanted,
                    Target::Audience => self.show.is_audience(id),
                    _ => true,
                })
                .map(|(gdi, _)| gdi)
                .collect(),
        };
        if found.is_empty() {
            return Err(Reply::not_found(format!("no display {target}")));
        }
        Ok(found)
    }

    /// `gdis` without the screens that take an earlier one's sections anyway (every one
    /// with Sync Settings on, a joined screen's partner): a toggle sent to each would
    /// undo itself, and a Clear would clear twice.
    fn set_apart(&self, gdis: Vec<String>) -> Vec<String> {
        if self.settings.ui.sync_screens {
            // A virtual screen isn't set with the others.
            let (own, synced): (Vec<_>, Vec<_>) = gdis
                .into_iter()
                .partition(|g| super::virtuals::is_virtual_name(g));
            return synced.into_iter().take(1).chain(own).collect();
        }
        let key_of = |g: &str| {
            let m = self.monitors().iter().find(|m| m.gdi_name == g)?;
            Some(m.key.clone())
        };
        let mut reached = Vec::new();
        gdis.into_iter()
            .filter(|g| {
                let Some(key) = key_of(g) else {
                    return true;
                };
                if reached.contains(&key) {
                    return false;
                }
                if self.span_of(&key).is_some() {
                    reached.extend(
                        seraphim_core::join::join_of(&self.joins, &key)
                            .and_then(|j| j.partner(&key))
                            .cloned(),
                    );
                }
                true
            })
            .collect()
    }

    /// The screen the open Show panel works on (its display name).
    fn focused_screen(&self) -> Option<String> {
        self.pattern_target().map(|m| m.gdi_name)
    }

    /// The section a request names, or the one with the focus.
    fn section_asked(
        &self,
        section: Option<seraphim_core::show::Section>,
        focused: bool,
    ) -> Result<Option<seraphim_core::show::Section>, seraphim_core::control::Reply> {
        if !focused {
            return Ok(section);
        }
        self.focus.now().map(|(_, s)| Some(s)).ok_or_else(|| {
            seraphim_core::control::Reply::not_found("no section of the Show panel has the focus")
        })
    }

    /// `focus`: the Show panel's focus moved, the panel opened on that screen if it isn't
    /// there. No window takes the keyboard, nor comes out of the tray, but with `front`.
    fn control_focus(
        &mut self,
        ctx: &Context,
        target: Option<seraphim_core::control::Target>,
        to: seraphim_core::focus::FocusTo,
        front: bool,
    ) -> seraphim_core::control::Reply {
        use seraphim_core::control::{Reply, Target};
        let gdis = match self.control_targets(&target.unwrap_or(Target::Focused)) {
            Ok(g) => g,
            Err(r) => return r,
        };
        let [gdi] = gdis.as_slice() else {
            return Reply::failed("focus: name one display");
        };
        if self.focused_screen().as_deref() != Some(gdi) {
            let virtuals = self.virtual_monitors(&[]);
            let key = self
                .monitors()
                .iter()
                .chain(virtuals.iter().map(|(_, m)| m))
                .find(|m| &m.gdi_name == gdi)
                .map(|m| m.key.clone());
            let Some(key) = key else {
                return Reply::not_found("no such screen");
            };
            if self.pattern_window.is_some() {
                self.dispatch(ctx, Command::Select(key));
            } else {
                self.dispatch(ctx, Command::OpenPatternWindow(Some(key)));
                if let Some(w) = &mut self.pattern_window {
                    w.quiet = !front;
                }
            }
        }
        self.focus.panel(self.focused_screen().as_deref());
        self.focus.go(to, super::remote::now_ms());
        if front {
            if self.hidden {
                self.hidden = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
            let window = if self.patterns_docked() {
                egui::ViewportId::ROOT
            } else {
                crate::views::pattern_window::floating_id()
            };
            ctx.send_viewport_cmd_to(window, egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(window, egui::ViewportCommand::Focus);
        }
        ctx.request_repaint();
        Reply::ok()
    }

    /// Changes how screen `gdi`'s media plays or lies, as the Show panel's Media section
    /// does for the screen it works on; or why it can't be.
    fn set_media(
        &mut self,
        ctx: &Context,
        gdi: &str,
        change: seraphim_core::control::MediaChange,
    ) -> Result<(), &'static str> {
        use seraphim_core::control::MediaChange;
        use seraphim_core::settings::{ImageFit, MediaFlip};
        use seraphim_core::subtitles::Subtitles;
        if let MediaChange::White(to) = change {
            let white = self
                .screen_id(gdi)
                .is_some_and(|id| self.show.screen(&id).media_white);
            let edit = ScreenEdit::MediaWhite(to.wants(white));
            self.dispatch(ctx, Command::Screen(gdi.to_owned(), edit));
            return Ok(());
        }
        if let MediaChange::Seek(ms) = change {
            let counted = self
                .screen_id(gdi)
                .is_some_and(|id| self.seek_counted(&id, ms));
            return if counted || self.seek_on(gdi, f64::from(ms) / 1000.0) {
                Ok(())
            } else {
                Err("no video playing on that screen")
            };
        }
        // The panel goes back to its own screen's on the next frame.
        self.media_target(ctx, gdi);
        let video = self.pattern_video.is_some();
        let tp = &self.settings.test_pattern;
        let command = match change {
            MediaChange::Pause(_) if !video => return Err("no video on that screen"),
            MediaChange::Pause(to) if to.wants(self.video_paused) == self.video_paused => {
                return Ok(());
            }
            MediaChange::Pause(_) => Command::ToggleVideoPause,
            MediaChange::Loop(to) => Command::SetVideoLoop(to.wants(tp.video_loop)),
            MediaChange::Mute(to) => Command::SetVideoMuted(to.wants(tp.video_muted)),
            MediaChange::Volume(pct) => Command::SetVideoVolume(pct),
            MediaChange::Fit(ImageFit::Tile) if video => return Err("a video can't be tiled"),
            MediaChange::Fit(fit) => Command::SetImageFit(fit),
            MediaChange::Size(pct) => Command::SetImageScale(pct),
            MediaChange::Position { x, y } => Command::SetMediaOffset(x, y),
            // As the Show panel's own field and button: only mpv turns a video.
            MediaChange::Rotate(d) if d != 0 && video && !self.mpv => {
                return Err("only mpv turns a video");
            }
            MediaChange::Rotate(d) => Command::SetMediaRotation(d),
            MediaChange::Mirror(f) if f != MediaFlip::None && video && !self.mpv => {
                return Err("only mpv mirrors a video");
            }
            MediaChange::Mirror(f)
                if f != MediaFlip::None
                    && self
                        .pattern_image
                        .as_ref()
                        .is_some_and(|i| i.animation.is_some()) =>
            {
                return Err("a moving picture can't be mirrored");
            }
            MediaChange::Mirror(f) => Command::SetMediaFlip(f),
            MediaChange::Subtitles(_) if !video => return Err("no video on that screen"),
            MediaChange::Subtitles(ref s) if *s != Subtitles::Off && !self.mpv => {
                return Err("only mpv shows subtitles");
            }
            // Whether it's there, seraphim-cli looked: not on this thread.
            MediaChange::Subtitles(Subtitles::File(ref f))
                if !seraphim_core::subtitles::is_file(f) =>
            {
                return Err("not a subtitle file Seraphim knows");
            }
            MediaChange::Subtitles(s) => Command::SetSubtitles(s),
            MediaChange::White(_) | MediaChange::Seek(_) => return Ok(()),
        };
        self.dispatch(ctx, command);
        Ok(())
    }

    /// `control`, for a device: it leaves alone the screens devices may not use. The
    /// server refuses what names one.
    pub(super) fn control_from_device(
        &mut self,
        ctx: &Context,
        request: seraphim_core::control::Request,
    ) -> seraphim_core::control::Reply {
        use seraphim_core::control::Request;
        match request {
            Request::BlackoutOthers { target, state } => {
                self.control_blackout_others(ctx, target, state, |app, gdi| {
                    app.screen_id(gdi)
                        .is_some_and(|id| app.show.is_open_to_devices(&id))
                })
            }
            // Off throws away what waits, on every screen.
            Request::Preview { state } if !state.wants(self.settings.ui.show_preview) => {
                let waits = |app: &Self, id: &str| {
                    let s = app.show.screen(id);
                    seraphim_core::show::Section::ALL
                        .into_iter()
                        .any(|x| s.staged.get(x) && s.has(x))
                };
                // One that isn't connected too: what waits for it would go as well.
                let shut = self
                    .monitors()
                    .iter()
                    .chain(&self.stand_ins())
                    .map(|m| m.key.id())
                    .any(|id| !self.show.is_open_to_devices(&id) && waits(self, &id));
                if shut {
                    return seraphim_core::control::Reply::failed(
                        "something waits in Preview on a screen that isn't open to devices",
                    );
                }
                self.control(ctx, request)
            }
            r => self.control(ctx, r),
        }
    }

    fn control_blackout_others(
        &mut self,
        ctx: &Context,
        target: seraphim_core::control::Target,
        state: seraphim_core::control::Switch,
        may: impl Fn(&Self, &str) -> bool,
    ) -> seraphim_core::control::Reply {
        use seraphim_core::control::{Reply, Switch};
        let gdis = match self.control_targets(&target) {
            Ok(g) => g,
            Err(r) => return r,
        };
        let [keep] = gdis.as_slice() else {
            return Reply::failed("blackout others: name one screen");
        };
        let mut others = self.others_than(keep);
        others.retain(|g| may(self, g));
        let on = match state {
            Switch::On => true,
            Switch::Off => false,
            Switch::Toggle => others.is_empty() || !others.iter().all(|g| self.is_blacked_out(g)),
        };
        for g in others {
            if self.is_blacked_out(&g) != on {
                self.fade_blackout(ctx, g);
            }
        }
        Reply::ok()
    }

    pub(super) fn control(
        &mut self,
        ctx: &Context,
        request: seraphim_core::control::Request,
    ) -> seraphim_core::control::Reply {
        use seraphim_core::control::{Reply, Request, Switch, Timer};
        use seraphim_core::show::ClockMode;
        // `watch show` asks for the state twice a second: not the log's business.
        if !matches!(request, Request::State) {
            tracing::info!("seraphim-cli request");
        }
        let targets = |app: &Self, t| app.control_targets(t);
        match request {
            Request::Blackout { target, state } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let all_on = gdis.iter().all(|g| self.is_blacked_out(g));
                let want = match state {
                    Switch::On => true,
                    Switch::Off => false,
                    Switch::Toggle => !all_on,
                };
                for g in gdis {
                    if self.is_blacked_out(&g) != want {
                        self.toggle_blackout(ctx, g);
                    }
                }
                Reply::ok()
            }
            Request::Pattern {
                target,
                pattern,
                hold,
            } => {
                let pattern = match pattern
                    .as_deref()
                    .map(seraphim_core::patterns::Pattern::from_name)
                {
                    Some(None) => return Reply::not_found("no such pattern"),
                    // Your own: only one there's a file for.
                    Some(Some(p @ seraphim_core::patterns::Pattern::Extra(n)))
                        if !self.folders.pattern_files.contains_key(&p) =>
                    {
                        return Reply::not_found(format!("no pattern file numbered {n:02}"));
                    }
                    Some(p) => p,
                    None => None,
                };
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                // A script acts on the screen: the section goes Live, after the change
                // (so a pattern held on Stage never shows on the way). A remote's stays
                // where the section is (`hold`).
                for g in gdis {
                    use seraphim_core::show::Section;
                    let live = ScreenEdit::Stage(Section::Pattern, false);
                    if hold && pattern.is_none() {
                        // Only the section's own goes: one waiting in Next leaves the Live one,
                        // and the section stays where it is.
                        self.edit_screen(ctx, &g, |s| s.pattern = None);
                        continue;
                    }
                    self.show_pattern(ctx, g.clone(), pattern);
                    if !hold {
                        self.dispatch(ctx, Command::Screen(g, live));
                    }
                }
                Reply::ok()
            }
            Request::Mask {
                target,
                change,
                hold,
            } => {
                use seraphim_core::control::MaskChange;
                use seraphim_core::show::{Mask, Section};
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                for g in self.set_apart(gdis) {
                    let edit = match change {
                        MaskChange::Shape { w, h } => ScreenEdit::Mask(Some(Mask::Aspect { w, h })),
                        MaskChange::White(to) => {
                            let white = self
                                .screen_id(&g)
                                .is_some_and(|id| self.show.screen(&id).mask_white);
                            ScreenEdit::MaskWhite(to.wants(white))
                        }
                        MaskChange::Off if hold => ScreenEdit::Mask(None),
                        // Off the screen too, even while the mask waits in Next.
                        MaskChange::Off => ScreenEdit::SwitchOff(Section::Mask),
                    };
                    self.dispatch(ctx, Command::Screen(g.clone(), edit));
                    if !hold && matches!(change, MaskChange::Shape { .. }) {
                        self.dispatch(
                            ctx,
                            Command::Screen(g, ScreenEdit::Stage(Section::Mask, false)),
                        );
                    }
                }
                Reply::ok()
            }
            Request::MediaSet { target, change } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                // Every screen that can; it fails only when none could.
                let done: Vec<Result<(), &str>> = self
                    .set_apart(gdis)
                    .iter()
                    .map(|g| self.set_media(ctx, g, change.clone()))
                    .collect();
                match done.iter().find_map(|d| d.err()) {
                    Some(why) if done.iter().all(Result::is_err) => Reply::failed(why),
                    _ => Reply::ok(),
                }
            }
            Request::Live {
                target,
                section,
                state,
                focused,
            } => {
                let section = match self.section_asked(section, focused) {
                    Ok(s) => s,
                    Err(r) => return r,
                };
                // Preview off: everything is Live, nothing can be held in Preview.
                if !self.settings.ui.show_preview && state != Switch::On {
                    return Reply::failed("Preview is off in the Show panel: everything is Live");
                }
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                for g in self.set_apart(gdis) {
                    let Some(id) = self.screen_id(&g) else {
                        continue;
                    };
                    let staged = self.show.screen(&id).staged;
                    let edit = match section {
                        Some(sec) => ScreenEdit::Stage(
                            sec,
                            match state {
                                Switch::On => false,
                                Switch::Off => true,
                                Switch::Toggle => !staged.get(sec),
                            },
                        ),
                        None => ScreenEdit::StageAll(match state {
                            Switch::On => false,
                            Switch::Off => true,
                            // Toggle: all on Stage unless something already is.
                            Switch::Toggle => staged.is_none(),
                        }),
                    };
                    self.dispatch(ctx, Command::Screen(g, edit));
                }
                Reply::ok()
            }
            Request::Focus { target, to, front } => self.control_focus(ctx, target, to, front),
            Request::Preview { state } => {
                let on = match state {
                    Switch::On => true,
                    Switch::Off => false,
                    Switch::Toggle => !self.settings.ui.show_preview,
                };
                // Off throws away what waits in Preview, as the Show panel's Preview toggle.
                // On already: an empty section someone put Live stays Live.
                if !on || !self.settings.ui.show_preview {
                    self.dispatch(ctx, Command::SetShowPreview(on));
                }
                Reply::ok()
            }
            Request::Audience { target, state } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                for g in gdis {
                    if let Some(id) = self.screen_id(&g) {
                        let on = match state {
                            Switch::On => true,
                            Switch::Off => false,
                            Switch::Toggle => !self.show.is_audience(&id),
                        };
                        self.show.set_audience(&id, on);
                    }
                }
                Reply::ok()
            }
            Request::Timer {
                target,
                timer,
                hold,
            } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                // Only the ground's color: the section stays where it is.
                if let Timer::White(to) = timer {
                    for g in self.set_apart(gdis) {
                        let white = self
                            .screen_id(&g)
                            .is_some_and(|id| self.show.screen(&id).timer_white);
                        let edit = ScreenEdit::TimerWhite(to.wants(white));
                        self.dispatch(ctx, Command::Screen(g, edit));
                    }
                    return Reply::ok();
                }
                // Pause, reset, lap and adding time act on a clock already there: with none on
                // any of the screens there's nothing to do, which the caller is told. A
                // message shows with a clock or alone.
                let needs_clock = matches!(
                    timer,
                    Timer::Pause | Timer::Reset | Timer::Lap | Timer::Adjust { .. }
                );
                let waits_beside = |app: &Self, g: &str| {
                    let s = app.screen_id(g).map(|id| app.show.screen(&id));
                    // A remote's acts on what the section holds.
                    s.is_some_and(|s| !hold && s.staged.timer && s.on_air.clock.is_some())
                };
                let has_clock = |app: &Self, g: &str| {
                    let id = app.screen_id(g);
                    waits_beside(app, g)
                        || id.is_some_and(|id| app.show.screen(&id).clock.is_some())
                };
                if needs_clock && !gdis.iter().any(|g| has_clock(self, g)) {
                    return Reply::not_found("no clock or countdown on that screen");
                }
                let edits: Vec<ScreenEdit> = match timer {
                    Timer::Start { secs } => vec![
                        ScreenEdit::Clock(Some(ClockMode::Minutes { secs })),
                        ScreenEdit::StartPause,
                    ],
                    Timer::To { minute_of_day } => vec![
                        ScreenEdit::Clock(Some(ClockMode::Until { minute_of_day })),
                        ScreenEdit::StartPause,
                    ],
                    Timer::Clock => vec![ScreenEdit::Clock(Some(ClockMode::Clock))],
                    Timer::Stopwatch => vec![
                        ScreenEdit::Clock(Some(ClockMode::Stopwatch)),
                        ScreenEdit::StartPause,
                    ],
                    Timer::Set { mode } => vec![ScreenEdit::Clock(Some(mode))],
                    Timer::Adjust { secs } => vec![ScreenEdit::Adjust(secs)],
                    Timer::Pause => vec![ScreenEdit::StartPause],
                    Timer::Reset => vec![ScreenEdit::Reset],
                    Timer::Lap => vec![ScreenEdit::Lap],
                    Timer::Message { text } => vec![ScreenEdit::Message(text)],
                    // Done above.
                    Timer::White(_) => Vec::new(),
                    // The Show panel's own Clear beside the time: the message stays.
                    Timer::Off if hold => vec![ScreenEdit::Clock(None)],
                    // Off the screen too, even while the timer waits in Next.
                    Timer::Off => vec![ScreenEdit::SwitchOff(seraphim_core::show::Section::Timer)],
                };
                // A script acts on the screen: the timer goes Live, after the change (so a
                // timer held on Stage never shows on the way). A remote's stays where the
                // section is (`hold`).
                let live = ScreenEdit::Stage(seraphim_core::show::Section::Timer, false);
                let edits: Vec<ScreenEdit> =
                    edits.into_iter().chain((!hold).then_some(live)).collect();
                // Pause, reset and lap only where there's a clock: on a screen with none,
                // StartPause would start a countdown.
                let gdis = gdis
                    .into_iter()
                    .filter(|g| !needs_clock || has_clock(self, g))
                    .collect();
                for g in self.set_apart(gdis) {
                    // The clock on the screen, not one that waits in Next, which stays there.
                    if needs_clock && waits_beside(self, &g) {
                        if let Some(e) = edits.first() {
                            let e = ScreenEdit::OnScreen(Box::new(e.clone()));
                            self.dispatch(ctx, Command::Screen(g, e));
                        }
                        continue;
                    }
                    for e in &edits {
                        self.dispatch(ctx, Command::Screen(g.clone(), e.clone()));
                    }
                }
                Reply::ok()
            }
            Request::Clear {
                target,
                section,
                focused,
            } => {
                let section = match self.section_asked(section, focused) {
                    Ok(s) => s,
                    Err(r) => return r,
                };
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let edit = section.map_or(ScreenEdit::ClearAll, ScreenEdit::Clear);
                // Each once: a second Clear takes away what the first left on the screen.
                for g in self.set_apart(gdis) {
                    self.dispatch(ctx, Command::Screen(g, edit.clone()));
                }
                Reply::ok()
            }
            Request::Volume { percent, fade } => {
                if self.audio_state.is_none() {
                    return Reply::failed("no sound output");
                }
                let level = f32::from(percent.min(100)) / 100.0;
                if fade {
                    self.fade_volume(ctx, level);
                } else {
                    self.dispatch(ctx, Command::SetVolume(level));
                }
                Reply::ok()
            }
            Request::Mute { state, fade } => {
                let Some(muted) = self.audio_state.as_ref().map(|s| s.muted) else {
                    return Reply::failed("no sound output");
                };
                let to = state.wants(muted);
                if !fade {
                    self.dispatch(ctx, Command::SetMute(to));
                } else if to != muted {
                    self.dispatch(ctx, Command::FadeMute(to));
                }
                Reply::ok()
            }
            Request::Cue { cue, state } => {
                use seraphim_core::control::Cue;
                let s = &self.settings.sounds;
                self.dispatch(
                    ctx,
                    match cue {
                        Cue::HeadsUp => Command::SetChimeAtWarning(state.wants(s.chime_at_warning)),
                        Cue::TimesUp => Command::SetBellsAtZero(state.wants(s.bells_at_zero)),
                        Cue::FadeOut => Command::SetFadeAtZero(state.wants(s.fade_at_zero)),
                    },
                );
                Reply::ok()
            }
            Request::Sound { slot, action } => {
                use seraphim_core::control::SoundAction;
                if let Some(i) = slot {
                    let files = seraphim_core::sounds::slots(&self.folders.sound_files);
                    if files.get(i).is_none_or(Option::is_none) {
                        return Reply::not_found(format!("no sound on button {}", i + 1));
                    }
                    // As on the buttons: the built-in sounds (the ding, the bells, the
                    // announcement) don't loop.
                    if matches!(action, SoundAction::Loop(_)) && i < seraphim_core::sounds::BUILT_IN
                    {
                        return Reply::failed(format!(
                            "button {} is a built-in sound: it doesn't loop",
                            i + 1
                        ));
                    }
                }
                let command = match (slot, action) {
                    (Some(i), SoundAction::Play) => Command::PlaySound(i),
                    (Some(i), SoundAction::Back) => Command::SoundBack(i),
                    (Some(i), SoundAction::Stop) => Command::StopSound(i),
                    (Some(i), SoundAction::Loop(state)) => {
                        let on = match state {
                            Switch::On => true,
                            Switch::Off => false,
                            Switch::Toggle => !self.settings.sounds.looping(i),
                        };
                        Command::SetLooping(i, on)
                    }
                    (None, _) => Command::StopSounds,
                };
                self.dispatch(ctx, command);
                Reply::ok()
            }
            Request::Panic { state } => {
                let on = self.panic_on();
                if match state {
                    Switch::On => !on,
                    Switch::Off => on,
                    Switch::Toggle => true,
                } {
                    self.panic(ctx, false);
                } else if state == Switch::On && !self.audio_state.as_ref().is_some_and(|s| s.muted)
                {
                    // The screens went black some other way: the sound goes too, and comes
                    // back with them.
                    self.panic_muted = true;
                    self.dispatch(ctx, Command::SetMute(true));
                } else if state == Switch::Off && std::mem::take(&mut self.panic_muted) {
                    // The screens came back some other way: the sound the panic muted
                    // comes back too.
                    self.dispatch(ctx, Command::SetMute(false));
                }
                Reply::ok()
            }
            Request::Music { state } => {
                self.dispatch(
                    ctx,
                    match state {
                        Switch::On => Command::PlayMusic,
                        Switch::Off => Command::StopMusic,
                        Switch::Toggle => Command::ToggleMusic,
                    },
                );
                Reply::ok()
            }
            Request::MusicShuffle => {
                self.dispatch(ctx, Command::ShuffleMusic);
                Reply::ok()
            }
            Request::BlackoutOthers { target, state } => {
                self.control_blackout_others(ctx, target, state, |_, _| true)
            }
            Request::Media {
                target,
                recent,
                hold,
            } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let name = match recent {
                    Some(n) => {
                        let slots = self.settings.test_pattern.slots();
                        let name = n
                            .checked_sub(1)
                            .and_then(|k| slots.get(k).copied().flatten())
                            .map(str::to_owned);
                        if name.is_none() {
                            return Reply::not_found(format!("media place {n} is empty"));
                        }
                        name
                    }
                    None => None,
                };
                if let Some(name) = &name
                    && gdis.iter().any(|g| !self.can_show(g, name))
                {
                    return Reply::failed("that media's file isn't there");
                }
                // Live, as Alt+1 … Alt+4 do; off takes it off the screen (what waits in
                // Next too). A remote's stays where the section is (`hold`).
                for g in gdis {
                    if let Some(name) = &name {
                        self.dispatch(ctx, Command::UseRecentOn(g.clone(), name.clone()));
                    }
                    let edit = match recent {
                        Some(_) => ScreenEdit::Media(true),
                        None if hold => ScreenEdit::Media(false),
                        None => ScreenEdit::SwitchOff(seraphim_core::show::Section::Media),
                    };
                    self.dispatch(ctx, Command::Screen(g.clone(), edit));
                    if recent.is_some() && !hold {
                        self.dispatch(
                            ctx,
                            Command::Screen(
                                g,
                                ScreenEdit::Stage(seraphim_core::show::Section::Media, false),
                            ),
                        );
                    }
                }
                Reply::ok()
            }
            Request::MediaOpen { target, source } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                if seraphim_core::video::is_stream(&source) {
                    // Links only: `camera` has the cameras.
                    if seraphim_core::video::parse_link(&source).as_ref() != Some(&source) {
                        return Reply::failed("not a web link");
                    }
                    if !(self.mpv && self.ytdlp) {
                        return Reply::failed("links need mpv and yt-dlp");
                    }
                } else {
                    let path = std::path::Path::new(&source);
                    if !path.is_absolute() || !super::media::is_media_file(path) {
                        return Reply::failed("not a picture or video Seraphim knows");
                    }
                    // Whether it's there, seraphim-cli looked: not on this thread.
                }
                // In an empty place, else the last that isn't playing's, as a file dropped
                // on the canvas: not over the place picked in the panel.
                let tp = &mut self.settings.test_pattern;
                if let Some(slot) = tp.place_for_new(&source, &tp.image) {
                    tp.put(slot, &source);
                }
                for g in gdis {
                    self.dispatch(ctx, Command::UseRecentOn(g.clone(), source.clone()));
                    self.dispatch(ctx, Command::Screen(g.clone(), ScreenEdit::Media(true)));
                    self.dispatch(
                        ctx,
                        Command::Screen(
                            g,
                            ScreenEdit::Stage(seraphim_core::show::Section::Media, false),
                        ),
                    );
                }
                Reply::ok()
            }
            Request::Camera { target, name } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let cameras = self.cameras_there();
                let names: Vec<String> = cameras.iter().map(|(name, _)| name.clone()).collect();
                let source = match seraphim_core::video::find_camera(&names, name.as_deref()) {
                    Ok(d) => cameras.iter().find(|(name, _)| name == d).map(|(_, s)| s),
                    Err(why) => return Reply::not_found(why),
                };
                let source = source.cloned();
                let device = source.as_deref().and_then(seraphim_core::video::device_of);
                if device.is_some() && !self.mpv {
                    return Reply::failed("a device's camera or screen needs mpv");
                }
                // Live, as `media <monitor> <n>` puts a recent one.
                for g in gdis {
                    self.media_target(ctx, &g);
                    self.dispatch(ctx, Command::UseCamera(source.clone()));
                    self.dispatch(ctx, Command::Screen(g.clone(), ScreenEdit::Media(true)));
                    self.dispatch(
                        ctx,
                        Command::Screen(
                            g,
                            ScreenEdit::Stage(seraphim_core::show::Section::Media, false),
                        ),
                    );
                }
                Reply::ok()
            }
            Request::Cameras => {
                use serde_json::json;
                let in_use = self.cameras_used();
                let cameras: Vec<_> = self
                    .cameras_there()
                    .into_iter()
                    .map(|(name, source)| {
                        let used = in_use.contains(&source.as_str());
                        let device = seraphim_core::video::device_of(&source).is_some();
                        json!({ "name": name, "in_use": used, "device": device })
                    })
                    .collect();
                Reply::with(json!({ "cameras": cameras }))
            }
            Request::Reset { part } => {
                use seraphim_core::control::ResetPart;
                let all = part.is_none();
                if all || part == Some(ResetPart::Queue) {
                    self.dispatch(ctx, Command::DiscardStaged);
                }
                if all || part == Some(ResetPart::Preview) {
                    // Preview stays on or off; only what waits in it goes.
                    self.drop_previews(ctx);
                }
                if all || part == Some(ResetPart::Blackouts) {
                    // The panic button first: it gives back the sound it muted.
                    if self.panic_on() {
                        self.panic(ctx, false);
                    }
                    // A virtual screen's is kept in the show, not in a window.
                    let virtuals: Vec<String> = self
                        .own_virtuals()
                        .map(|(g, _)| g)
                        .filter(|g| self.is_blacked_out(g))
                        .collect();
                    let black: Vec<String> =
                        self.blackouts.keys().cloned().chain(virtuals).collect();
                    for g in black {
                        self.toggle_blackout(ctx, g);
                    }
                    if std::mem::take(&mut self.panic_muted) {
                        self.dispatch(ctx, Command::SetMute(false));
                    }
                }
                Reply::ok()
            }
            Request::SyncScreens { target, state } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let [gdi] = gdis.as_slice() else {
                    return Reply::failed("sync settings: name one display");
                };
                if super::virtuals::is_virtual_name(gdi) {
                    return Reply::failed("a virtual screen isn't set with the displays");
                }
                let on = state.wants(self.settings.ui.sync_screens);
                if on != self.settings.ui.sync_screens {
                    self.dispatch(ctx, Command::SyncScreens(gdi.clone(), on));
                }
                Reply::ok()
            }
            Request::SyncVideos { target, state } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let [gdi] = gdis.as_slice() else {
                    return Reply::failed("sync videos: name one display");
                };
                if super::virtuals::is_virtual_name(gdi) {
                    return Reply::failed("a virtual screen's video isn't played in sync");
                }
                let on = state.wants(self.settings.ui.sync_videos);
                if on && !self.mpv {
                    return Reply::failed("only mpv plays videos in sync");
                }
                if on != self.settings.ui.sync_videos {
                    self.dispatch(ctx, Command::SyncVideos(gdi.clone(), on));
                }
                Reply::ok()
            }
            Request::SyncOffset { ms } => {
                let range = seraphim_core::settings::SYNC_OFFSET_MS;
                if !range.contains(&ms) {
                    return Reply::failed("sync offset: between -500 and 500 ms");
                }
                seraphim_win::sync_audio::set_offset_ms(ms);
                self.settings.test_pattern.sync_offset_ms = ms;
                Reply::ok()
            }
            Request::ProfileLoad { name } => {
                let Some(name) = self.profile_named(&name) else {
                    return Reply::not_found(format!("no profile named {name:?}"));
                };
                self.dispatch(ctx, Command::SelectProfile(name));
                Reply::ok()
            }
            Request::ProfileSave { name, replace } => {
                // As the Save button, off then: it would save a setup of nothing.
                if self.monitors().is_empty() {
                    return Reply::failed("not saved: the displays couldn't be read");
                }
                let name = match self.profile_named(&name) {
                    Some(taken) if !replace => {
                        return Reply::failed(format!(
                            "a profile named {taken:?} exists (--replace saves over it)"
                        ));
                    }
                    taken => taken.unwrap_or(name),
                };
                match self.try_save_profile(&name) {
                    Ok(()) => Reply::ok(),
                    Err(e) => {
                        tracing::error!(error = %e, "seraphim-cli: setup not saved");
                        Reply::failed(format!("not saved: {e}"))
                    }
                }
            }
            Request::ProfileDelete { name } => {
                let Some(name) = self.profile_named(&name) else {
                    return Reply::not_found(format!("no profile named {name:?}"));
                };
                match self.delete_profile(&name) {
                    Ok(()) => Reply::ok(),
                    Err(e) => {
                        tracing::error!(error = %e, "seraphim-cli: setup not deleted");
                        Reply::failed(format!("not deleted: {e}"))
                    }
                }
            }
            Request::State => Reply::with(self.control_state(ctx)),
            Request::Restart => {
                if self.updater.busy() {
                    return Reply::failed("an update is under way");
                }
                self.restart_asked = true;
                ctx.request_repaint();
                Reply::ok()
            }
            Request::UpdateCheck { .. } => Reply::failed("update check taken elsewhere"),
            Request::Quit => {
                self.quit_asked = true;
                ctx.request_repaint();
                Reply::ok()
            }
            Request::DemoDisplay { number, on } => {
                if !self.is_demo() {
                    return Reply::failed("only the demo's displays disconnect by a command");
                }
                let Some(key) = self.demo_display(number) else {
                    return Reply::not_found(format!("no display {number}"));
                };
                // Already as asked.
                if on != self.demo_unplugged(&key) {
                    return Reply::ok();
                }
                if !on && !self.demo_can_unplug(&key) {
                    return Reply::failed("not the main display, nor one another duplicates");
                }
                self.dispatch(ctx, Command::DemoConnect(key, on));
                Reply::ok()
            }
            Request::Identify { state } => {
                let on = self.identifying();
                let want = match state {
                    Switch::On => true,
                    Switch::Off => false,
                    Switch::Toggle => !on,
                };
                if want != on {
                    self.dispatch(ctx, Command::Identify);
                }
                Reply::ok()
            }
            Request::Window { action } => {
                use seraphim_core::control::WindowAction;
                match action {
                    WindowAction::Show => self.dispatch(ctx, Command::ShowWindow),
                    WindowAction::Widget => {
                        if self.hidden {
                            self.dispatch(ctx, Command::ShowWindow);
                        }
                        if self.widget.is_none() {
                            self.dispatch(ctx, Command::WidgetMode);
                        }
                    }
                    // With no tray icon (the demo) nothing would bring it back.
                    WindowAction::Hide if self.tray.is_none() => {
                        return Reply::failed("no tray icon to bring Seraphim back from");
                    }
                    WindowAction::Hide => {
                        if self.widget.is_some() {
                            self.dispatch(ctx, Command::WidgetMode);
                        }
                        self.hidden = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    }
                }
                Reply::ok()
            }
            Request::Setting { name, value } => {
                use seraphim_core::control::{SETTINGS, setting_get, setting_set};
                match (name, value) {
                    (None, _) => Reply::with(serde_json::Value::Object(
                        SETTINGS
                            .iter()
                            .filter_map(|n| {
                                Some(((*n).to_owned(), setting_get(&self.settings, n)?))
                            })
                            .collect(),
                    )),
                    (Some(n), None) => match setting_get(&self.settings, &n) {
                        Some(v) => Reply::with(serde_json::json!({ n: v })),
                        None => Reply::not_found(format!("no setting {n}")),
                    },
                    (Some(n), Some(v)) => {
                        let mut new = self.settings.clone();
                        match setting_set(&mut new, &n, &v) {
                            Ok(()) => {
                                let now = setting_get(&new, &n);
                                // As Settings does: saved, and what it changes applied.
                                self.dispatch(ctx, Command::UpdateSettings(Box::new(new)));
                                Reply::with(serde_json::json!({ n: now }))
                            }
                            Err(e) => Reply::failed(e),
                        }
                    }
                }
            }
            // A build without Apply never changes the monitors.
            #[cfg(not(feature = "apply"))]
            Request::Ddc { .. } => Reply::failed("this build never changes the displays"),
            #[cfg(feature = "apply")]
            Request::Ddc {
                target,
                control,
                percent,
            } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let keys: Vec<_> = self
                    .monitors()
                    .iter()
                    .filter(|m| gdis.contains(&m.gdi_name))
                    .filter(|m| {
                        self.ddc_of(m).is_some_and(|d| match control {
                            seraphim_core::control::DdcControl::Brightness => {
                                d.brightness.is_some()
                            }
                            seraphim_core::control::DdcControl::Contrast => d.contrast.is_some(),
                        })
                    })
                    .map(|m| m.key.clone())
                    .collect();
                if keys.is_empty() {
                    return Reply::failed(
                        "no DDC/CI answer from that display (or it has no such control)",
                    );
                }
                for k in keys {
                    self.dispatch(ctx, Command::SetDdc(k, control.vcp(), percent));
                }
                Reply::ok()
            }
            // Answered in `control_requests` (saved on a worker).
            Request::Screenshot { .. } => Reply::failed("screenshot taken elsewhere"),
        }
    }

    /// `state`: what every screen shows, and the media, as JSON for scripts.
    pub(super) fn control_state(&self, ctx: &Context) -> serde_json::Value {
        use serde_json::json;
        let now = seraphim_win::os::now();
        // What a screen shows, by its show id and display name.
        let shown = |id: &str, gdi: &str| {
            // What the screen shows: sections held on Stage aren't on it.
            let s = self.show.live(id);
            // Sections in Preview (switched off the screen, empty or not): a script
            // can tell what waits, and put the switches back.
            let held = self.show.screen(id);
            let preview: Vec<&str> = seraphim_core::show::Section::ALL
                .into_iter()
                .filter(|x| held.staged.get(*x))
                .map(seraphim_core::show::Section::name)
                .collect();
            // Of those, the ones holding something (an empty one in Preview only has
            // its switch to put back).
            let waiting: Vec<&str> = seraphim_core::show::Section::ALL
                .into_iter()
                .filter(|x| held.staged.get(*x) && held.has(*x))
                .map(seraphim_core::show::Section::name)
                .collect();
            json!({
                "preview": preview,
                "waiting": waiting,
                "id": id,
                "audience": self.show.is_audience(id),
                "blackout": self.is_blacked_out(gdi),
                "pattern": s.pattern.map(seraphim_core::patterns::Pattern::name),
                "media": s.media.is_some(),
                // What it is and how it lies; null with no media on the screen.
                "media_info": s.media.is_some().then(|| {
                    let set = self.shown_set(id, &s);
                    set.info(self.live_name(set.name))
                }),
                "mask": s.mask.is_some(),
                "clock": s.clock.as_ref().map(|c| {
                    let face = c.face(now);
                    json!({
                        "mode": c.mode,
                        "digits": face.digits,
                        "running": c.running(),
                        // When it reaches zero (a stopwatch: started), and when it was
                        // paused, Unix seconds: a script can count for itself.
                        "ends_at": c.ends_at,
                        "paused_at": c.paused_at,
                        "laps": face.laps,
                    })
                }),
                "message": s.message.chars().take(STATE_MESSAGE_CHARS).collect::<String>(),
            })
        };
        let screens: Vec<serde_json::Value> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| {
                let mut s = shown(&m.key.id(), &m.gdi_name);
                s["number"] = json!(m.number);
                s["primary"] = json!(m.primary);
                if self.is_demo() {
                    let here = |w: &&seraphim_win::winlist::TopWindow| {
                        let r = w.rect;
                        m.rect.contains(r.x + r.w / 2, r.y + r.h / 2)
                    };
                    s["windows"] = json!(self.windows.iter().filter(here).count());
                }
                s["output_open"] = json!(self.outputs.contains_key(&m.gdi_name));
                // The numbers of the displays its video plays in sync with.
                s["in_sync_with"] = match self.in_sync(&m.gdi_name) {
                    super::video_sync::InSync::With(n) => json!(n),
                    _ => json!([]),
                };
                s
            })
            .collect();
        // Virtual screens; one that follows a display has what that one shows.
        let virtual_screens: Vec<serde_json::Value> = self
            .show
            .virtual_screens
            .iter()
            .map(|v| {
                let id = v.id();
                let mut s = shown(self.show.source(&id), "");
                s["id"] = json!(id);
                s["letter"] = json!(v.letter());
                s["name"] = json!(v.name);
                s["orientation"] = json!(v.rotation);
                s["resolution"] = json!(v.resolution());
                s["fit"] = json!(v.fit);
                s["follows"] = json!(v.follows);
                s["blackout"] = json!(self.virtual_black(v));
                s
            })
            .collect();
        use super::updater::Updater;
        let step = match &self.updater {
            Updater::Idle if self.update_status == "checking" => "checking",
            Updater::Idle => "idle",
            Updater::Downloading { .. } => "downloading",
            Updater::Ready(_) => "ready",
            Updater::Failed(_) => "failed",
            Updater::HandingOver { .. } => "installing",
        };
        json!({
            "demo": self.is_demo(),
            // The running app's version (seraphim-cli's own: `seraphim-cli version`).
            "version": seraphim_core::update::BUILT_FOR_TAG
                .map_or_else(|| format!("v{}", seraphim_core::VERSION), str::to_owned),
            // The newest release the last check found when it's newer, and where the
            // updater is: idle, checking, downloading, ready, installing or failed.
            "update": {
                "latest": self.update.as_ref().map(|u| u.tag.clone()),
                "step": step,
            },
            // The open Show panel: its screen, and the section its keys act on.
            "show_panel": self.pattern_target().map(|m| {
                let floating = crate::views::pattern_window::floating_id();
                let has_keyboard = |id| {
                    ctx.input_for(id, |i| i.viewport().focused.unwrap_or(false))
                };
                let docked = self.patterns_docked();
                let display = if m.gdi_name.is_empty() || super::virtuals::is_virtual_name(&m.gdi_name) {
                    json!(m.key.id())
                } else {
                    json!(m.number)
                };
                json!({
                    "display": display,
                    "section": self
                        .focus
                        .told(super::remote::now_ms())
                        .map(seraphim_core::show::Section::name),
                    "docked": docked,
                    // Whether keys typed (or sent by a Stream Deck) reach Seraphim.
                    "keyboard": has_keyboard(egui::ViewportId::ROOT)
                        || (!docked && has_keyboard(floating)),
                })
            }),
            "screens": screens,
            "virtual_screens": virtual_screens,
            "sounds": {
                "playing": self.sound_playing().map(|i| i + 1),
                "looping": (1..=seraphim_core::sounds::MAX_SLOTS)
                    .filter(|n| self.settings.sounds.looping(n - 1))
                    .collect::<Vec<_>>(),
            },
            "music": {
                "playing": self.music_playing(),
                "seed": self.music_pieces.now(),
                "next": self.music_pieces.next(),
            },
            "sync_offset_ms": self.settings.test_pattern.sync_offset_ms,
            "preview_on": self.settings.ui.show_preview,
            "sync_screens": self.settings.ui.sync_screens,
            "sync_videos": self.settings.ui.sync_videos,
            // Display changes waiting in the Queue (0: nothing to Apply).
            "queued": self.staging.changes(self.monitors()).len(),
            // The Show panel's (each screen's own: `media_info`).
            "media": self.panel_set().info(self.live_name(self.panel_set().name)),
        })
    }

    /// `screenshot`: one screen as its output window draws it, the clock's message too (a
    /// blackout is black; a video, drawn by its player, isn't in it). Drawn now; the
    /// returned job saves it as a PNG at `path` (off the UI thread: encoding a big screen
    /// takes a while): a new file, or over the one there when `replace` is set.
    ///
    /// # Errors
    ///
    /// The reply to send when it can't be taken (no such screen, a bad path).
    pub(super) fn control_screenshot(
        &self,
        target: &seraphim_core::control::Target,
        path: &std::path::Path,
        replace: bool,
    ) -> Result<impl FnOnce() -> Result<(), NotSaved> + Send + 'static, seraphim_core::control::Reply>
    {
        use seraphim_core::control::Reply;
        let is_png = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if !path.is_absolute() || !is_png {
            return Err(Reply::failed("the path must be absolute and end in .png"));
        }
        let gdis = self.control_targets(target)?;
        let [gdi] = gdis.as_slice() else {
            return Err(Reply::failed("a screenshot is of one screen"));
        };
        let virtuals = self.virtual_monitors(&[]);
        let m = self
            .monitors()
            .iter()
            .chain(virtuals.iter().map(|(_, m)| m))
            .find(|m| &m.gdi_name == gdi)
            .ok_or_else(|| Reply::not_found("no such screen"))?;
        let (w, h) = (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32);
        let screen = self.show.live(&m.key.id());
        let bgra = if self.is_blacked_out(gdi) {
            let mut b = vec![0u8; (w * h * 4) as usize];
            b.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            b
        } else {
            let state = self.output_state(&screen, &m.key);
            let mut frame = render_screen(&state, screen.pattern, w, h);
            // The clock's message, which the window draws over the pixels.
            frame.flatten_text(w, h);
            frame.pixels
        };
        let path = path.to_path_buf();
        Ok(move || {
            let mut rgba = bgra;
            rgba.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
            let img = image::RgbaImage::from_raw(w, h, rgba)
                .ok_or_else(|| NotSaved::other("picture size"))?;
            // Encoded whole first: a failure leaves any file at `path` as it was.
            let mut png = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png, image::ImageFormat::Png)
                .map_err(NotSaved::other)?;
            seraphim_core::control::save_screenshot(&path, png.get_ref(), replace).map_err(|e| {
                NotSaved {
                    exists: e.kind() == std::io::ErrorKind::AlreadyExists,
                    message: e.to_string(),
                }
            })
        })
    }
}

/// Why a screenshot wasn't saved: the message for the CLI and the log, and whether a
/// file was already there (refused without `--replace`, as asked).
#[derive(Debug)]
pub(super) struct NotSaved {
    message: String,
    exists: bool,
}

impl NotSaved {
    fn other(e: impl std::fmt::Display) -> Self {
        Self {
            message: e.to_string(),
            exists: false,
        }
    }
}

/// How long the control pipe waits for the UI thread's answer before telling the CLI
/// it failed: a frame takes milliseconds; this only covers a busy or frozen UI.
pub(super) const CONTROL_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Before the first reading of the monitors (Seraphim just started, as seraphim-cli
/// does): requests wait for it, which can take some seconds, so the CLI isn't told it
/// failed while the request is still carried out afterwards.
pub(super) const STARTUP_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// For a screenshot: an 8K screen's PNG takes a few seconds to encode and write.
pub(super) const SCREENSHOT_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// For an update check: GitHub answers in a second or two; this covers a slow network.
pub(super) const UPDATE_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// seraphim-cli's `update check` (or `update`: `install`), waiting for the check's answer.
pub(super) struct UpdateWaiter {
    pub install: bool,
    pub reply_to: std::sync::mpsc::Sender<seraphim_core::control::Reply>,
}

/// A clock message in `state` is cut to this many characters, so the reply always fits
/// the control pipe's message, however many screens have long messages.
pub(super) const STATE_MESSAGE_CHARS: usize = 500;

/// A request from `seraphim-cli`, and where its answer goes.
pub(super) type ControlRequest = (
    seraphim_core::control::Request,
    std::sync::mpsc::Sender<seraphim_core::control::Reply>,
);
