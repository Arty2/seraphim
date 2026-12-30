//! The show per screen: edits, audience screens, and saving and restoring it.

use egui::Context;
use seraphim_core::model::{IRect, Monitor, MonitorKey};

use super::SeraphimApp;

/// The watched data files' places in the file watch's list.
pub(super) const WATCH_SHOW: usize = 0;
pub(super) const WATCH_SETTINGS: usize = 1;

impl SeraphimApp {
    /// Changes one screen's layers, then brings its windows in line.
    pub(crate) fn edit_screen(
        &mut self,
        ctx: &Context,
        gdi_name: &str,
        f: impl FnOnce(&mut seraphim_core::show::Screen),
    ) {
        let Some(id) = self.screen_id(gdi_name) else {
            return;
        };
        let before = self.show.live(&id);
        let was = self.show.screen(&id);
        self.show.update(&id, f);
        // What waited went on the screen, unless there was none.
        if was.media.is_none() {
            self.take_media_back(ctx, &id, &was);
        }
        self.keep_on_air_media();
        self.refresh_output(ctx, gdi_name);
        let after = self.show.live(&id);
        self.bars_changed(gdi_name, &before, &after);
        self.restack_if_changed(ctx, &before, &id);
        self.mirror_to_partner(ctx, gdi_name);
        self.sync_screens(ctx, gdi_name);
        // Media put back on a screen Stop blacked out: its black lifts.
        if before.media.is_none() && after.media.is_some() {
            self.resume_after_stop(ctx, gdi_name);
        }
    }

    /// The monitor whose tile the pointer is over (canvas), by display name.
    pub(super) fn hovered_screen(&self, ctx: &Context) -> Option<String> {
        let p = ctx.pointer_hover_pos()?;
        let tiles: Vec<(String, egui::Rect)> = ctx
            .data(|d| d.get_temp(egui::Id::unique(crate::views::canvas::TILE_RECTS_KEY)))
            .unwrap_or_default();
        tiles
            .into_iter()
            .find(|(_, r)| r.contains(p))
            .map(|(g, _)| g)
    }

    /// Whether this global shortcut couldn't be registered: another app already has it.
    pub fn shortcut_clashes(&self, s: seraphim_core::shortcut::Shortcut) -> bool {
        self.hotkeys.as_ref().is_some_and(|h| h.clashes(s))
    }

    /// The `seraphim.show.toml` id of the monitor with this display name.
    pub fn screen_id(&self, gdi: &str) -> Option<String> {
        if let Some(id) = seraphim_core::profiles::stand_in_id(gdi) {
            return Some(id.to_owned());
        }
        self.monitors()
            .iter()
            .find(|m| m.gdi_name == gdi)
            .map(|m| m.key.id())
    }

    /// Whether the audience sees this monitor (marked in Seraphim).
    pub fn is_audience(&self, key: &MonitorKey) -> bool {
        self.show.is_audience(&key.id())
    }

    /// Saves `seraphim.show.toml` when the show changed: once a drag ends (an offset or volume
    /// changes every frame while it's dragged), and at most every 0.5 s. Without a
    /// context (on exit) it writes at once.
    pub(super) fn save_show(&mut self, ctx: Option<&Context>) {
        const MIN_GAP: std::time::Duration = std::time::Duration::from_millis(500);
        self.record_media();
        if self.show == self.show_saved || self.is_demo() || !self.show_writable {
            return;
        }
        if let Some(ctx) = ctx {
            if ctx.input(|i| i.pointer.any_down()) {
                // Asked again on the frame the button comes up.
                return;
            }
            let gap = if self.show_save_failed {
                super::remote::SAVE_RETRY
            } else {
                MIN_GAP
            };
            if let Some(t) = self.show_last_save
                && t.elapsed() < gap
            {
                ctx.request_repaint_after(gap.saturating_sub(t.elapsed()));
                return;
            }
        }
        self.show_last_save = Some(std::time::Instant::now());
        let saved = self.show.save(&self.startup.dirs.show_file());
        match &saved {
            Ok(()) => self.show_saved = self.show.clone(),
            // Once, however often it's tried again.
            Err(e) if !self.show_save_failed => {
                tracing::error!(error = %e, "saving seraphim.show.toml");
            }
            Err(_) => {}
        }
        self.show_save_failed = saved.is_err();
        if let Some(ctx) = ctx.filter(|_| self.show_save_failed) {
            ctx.request_repaint_after(super::remote::SAVE_RETRY);
        }
    }

    /// A data file deleted while Seraphim runs is a reset: `seraphim.show.toml` clears every
    /// screen (patterns, media, timers, masks, audience marks; a blackout stays, for
    /// safety); `seraphim.conf.toml` puts every setting back to its default. Either is written
    /// again, fresh, at the next change.
    pub(super) fn files_gone(&mut self, ctx: &Context) {
        let Some(gone) = self
            .file_watch
            .as_ref()
            .map(seraphim_core::filewatch::FileWatch::take_gone)
        else {
            return;
        };
        for i in gone {
            match i {
                WATCH_SHOW => self.reset_show(ctx),
                WATCH_SETTINGS => self.reset_settings(ctx),
                _ => {}
            }
        }
    }

    /// `seraphim.show.toml` was deleted: every screen cleared but for its blackout.
    fn reset_show(&mut self, ctx: &Context) {
        tracing::info!("seraphim.show.toml deleted: the show is reset");
        let screens: Vec<String> = self.monitors().iter().map(|m| m.gdi_name.clone()).collect();
        for g in screens {
            self.edit_screen(ctx, &g, seraphim_core::show::Screen::keep_only_blackout);
        }
        // Screens not connected now too, and the audience.
        self.show.keep_only_blackouts();
        self.forget_gone_virtuals();
        // The file is gone: nothing left to protect, and nothing written until a change.
        self.show_writable = true;
        self.show_saved = self.show.clone();
    }

    /// `seraphim.conf.toml` was deleted: every setting back to its default, applied as if
    /// chosen in Settings. The window stays where it is.
    fn reset_settings(&mut self, ctx: &Context) {
        tracing::info!("seraphim.conf.toml deleted: settings are reset to their defaults");
        // Not news: the What's New dot stays as it was. The shortcuts have their own
        // file, still there: they stay too.
        let defaults = seraphim_core::settings::Settings {
            last_seen_version: self.settings.last_seen_version.clone(),
            shortcuts: self.settings.shortcuts.clone(),
            remote: self.settings.remote.reset(),
            ..Default::default()
        };
        self.forget_projectors();
        let had_image = self.any_media_picked();
        self.startup.settings_writable = true;
        self.dispatch(ctx, super::Command::UpdateSettings(Box::new(defaults)));
        self.sound_volume_changed();
        self.saved = self.settings.clone();
        if had_image {
            self.forget_picture(ctx);
        }
    }

    /// After the first reading of the monitors: puts back what each screen showed
    /// (blackouts, patterns) when Seraphim last ran. Seraphim stays above all of it.
    pub(super) fn restore_show(&mut self, ctx: &Context) {
        if self.show_restored || self.monitors().is_empty() {
            return;
        }
        // The Show panel's media first: the others' are told apart from it.
        self.load_media_once(ctx);
        self.show_restored = true;
        // Sync Settings: one connected while Seraphim was closed matches the others.
        if self.settings.ui.sync_screens {
            let here: Vec<String> = self
                .monitors()
                .iter()
                .filter(|m| m.mirror_of.is_none())
                .map(|m| m.key.id())
                .collect();
            self.show.match_last_edited(&here);
        }
        self.load_others_media(ctx);
        let screens: Vec<(String, seraphim_core::show::Screen)> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| (m.gdi_name.clone(), self.show.live(&m.key.id())))
            .filter(|(_, s)| !s.is_clear())
            .collect();
        for (gdi, screen) in screens {
            if screen.blackout && !self.blackouts.contains_key(&gdi) {
                self.toggle_blackout(ctx, gdi.clone());
            }
            if screen.takes_input() {
                self.refresh_output(ctx, &gdi);
            }
            if screen.mask.is_some() {
                self.refresh_masks(&gdi, false);
            }
        }
        tracing::info!("show restored");
    }

    /// Whether a window at `rect` (desktop px) would sit on an audience screen.
    pub(super) fn lands_on_audience(&self, rect: IRect) -> bool {
        let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
        self.monitors()
            .iter()
            .any(|m| m.rect.contains(cx, cy) && self.show.is_audience(&m.key.id()))
    }

    /// Whether a staged change would flash or move an audience screen: any change to its
    /// mode, orientation, position, primary or duplicate (HDR and scale too: Windows
    /// redraws the screen for them).
    #[cfg(feature = "apply")]
    pub(super) fn apply_touches_audience(&self) -> bool {
        self.staging
            .changes(self.monitors())
            .iter()
            // Changes to the profile's disconnected and anticipated monitors change no screen.
            .filter(|c| {
                !matches!(
                    c,
                    seraphim_core::staging::Change::Forget { .. }
                        | seraphim_core::staging::Change::Relocate { .. }
                        | seraphim_core::staging::Change::Plan { .. }
                        | seraphim_core::staging::Change::Match { .. }
                        | seraphim_core::staging::Change::Prepare { .. }
                )
            })
            .any(|c| self.show.is_audience(&c.key().id()))
    }

    /// Whether the Show panel is open and docked beside the Inspector.
    pub fn patterns_docked(&self) -> bool {
        self.pattern_window.as_ref().is_some_and(|w| w.docked)
    }

    /// The monitor the pattern window works on ([`super::PatternWindowState::target`]).
    pub fn pattern_target(&self) -> Option<Monitor> {
        let w = self.pattern_window.as_ref()?;
        // Opened on a screen that isn't connected: that one, whatever is selected.
        let connected = |k: &MonitorKey| self.monitors().iter().any(|m| &m.key == k);
        let key = match &w.last {
            Some(l) if !connected(l) => l,
            _ => w.target(self.selected.as_ref())?,
        };
        self.monitors()
            .iter()
            .find(|m| &m.key == key)
            .cloned()
            .or_else(|| self.stand_ins().into_iter().find(|m| &m.key == key))
            .or_else(|| self.virtual_target(key))
    }

    /// Stand-ins for the current profile's monitors that aren't connected, anticipated
    /// ones included (but for those staged to leave it), where the canvas shows them: their
    /// screens can be set up for when they're back.
    pub fn stand_ins(&self) -> Vec<Monitor> {
        // As the canvas has them: anticipated ones staged too, matched ones gone.
        crate::views::canvas::disconnected(self, (0, 0))
            .into_iter()
            .map(|(d, r)| {
                let mut m = d.stand_in(r);
                // Its own nickname only (the Inspector's): its title is the saved name
                // otherwise, not said again under it.
                let prefs = self.settings.monitors.get(&d.key.id());
                m.nickname = prefs.and_then(|p| p.nickname.clone());
                // Its physical size, set by hand, else a planned display's as drawn.
                m.size_override_mm = prefs.and_then(|p| p.size_mm).or(d.size_mm);
                m
            })
            .collect()
    }

    /// Whether a display shows another's picture: its blackout and what's shown on it are
    /// that one's. One that isn't connected goes by the setup.
    pub fn is_duplicate(&self, m: &Monitor) -> bool {
        let connected = self.monitors().iter().find(|c| c.key == m.key);
        connected.map_or_else(
            || {
                let mut all = self.active_profile().into_iter().flat_map(|p| &p.displays);
                all.any(|d| d.key == m.key && d.mirror_of.is_some())
            },
            |c| c.mirror_of.is_some(),
        )
    }

    /// The selected monitor when it isn't connected: its stand-in ([`Self::stand_ins`]),
    /// for the Inspector to show what's known of it.
    pub fn selected_stand_in(&self) -> Option<Monitor> {
        let k = self.selected.as_ref()?;
        if self.monitors().iter().any(|m| &m.key == k) {
            return None;
        }
        self.stand_ins().into_iter().find(|m| &m.key == k)
    }
}
