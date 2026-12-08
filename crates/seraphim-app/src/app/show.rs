//! The show per screen: edits, audience screens, and saving and restoring it.

use egui::Context;
use seraphim_core::model::{IRect, Monitor, MonitorKey};

use super::SeraphimApp;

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
        self.show.update(&id, f);
        self.refresh_output(ctx, gdi_name);
        let after = self.show.live(&id);
        if (after.mask, after.mask_white) != (before.mask, before.mask_white) {
            self.refresh_masks(gdi_name, true);
        }
        self.restack_if_changed(ctx, &before, &id);
        self.mirror_to_partner(ctx, gdi_name);
    }

    /// The connected screens marked as ones the audience sees.
    pub(crate) fn audience_keys(&self) -> Vec<MonitorKey> {
        self.monitors()
            .iter()
            .filter(|m| self.show.is_audience(&m.key.id()))
            .map(|m| m.key.clone())
            .collect()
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

    /// The `show.json` id of the monitor with this display name.
    pub fn screen_id(&self, gdi: &str) -> Option<String> {
        self.monitors()
            .iter()
            .find(|m| m.gdi_name == gdi)
            .map(|m| m.key.id())
    }

    /// Whether the audience sees this monitor (marked in Seraphim).
    pub fn is_audience(&self, key: &MonitorKey) -> bool {
        self.show.is_audience(&key.id())
    }

    /// Saves `show.json` when the show changed: once a drag ends (an offset or volume
    /// changes every frame while it's dragged), and at most every 0.5 s. Without a
    /// context (on exit) it writes at once.
    pub(super) fn save_show(&mut self, ctx: Option<&Context>) {
        const MIN_GAP: std::time::Duration = std::time::Duration::from_millis(500);
        if self.show == self.show_saved || self.is_demo() || !self.show_writable {
            return;
        }
        if let Some(ctx) = ctx {
            if ctx.input(|i| i.pointer.any_down()) {
                // Asked again on the frame the button comes up.
                return;
            }
            if let Some(t) = self.show_last_save
                && t.elapsed() < MIN_GAP
            {
                ctx.request_repaint_after(MIN_GAP.saturating_sub(t.elapsed()));
                return;
            }
        }
        self.show_last_save = Some(std::time::Instant::now());
        match self.show.save(&self.startup.dirs.show_file()) {
            Ok(()) => self.show_saved = self.show.clone(),
            Err(e) => {
                tracing::error!(error = %e, "saving show.json");
                // Don't try again every frame.
                self.show_saved = self.show.clone();
            }
        }
    }

    /// After the first reading of the monitors: puts back what each screen showed
    /// (blackouts, patterns) when Seraphim last ran. Seraphim stays above all of it.
    pub(super) fn restore_show(&mut self, ctx: &Context) {
        if self.show_restored || self.monitors().is_empty() {
            return;
        }
        self.show_restored = true;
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
            .any(|c| self.show.is_audience(&c.key().id()))
    }

    /// The monitor the pattern window works on ([`super::PatternWindowState::target`]).
    pub fn pattern_target(&self) -> Option<&Monitor> {
        let w = self.pattern_window.as_ref()?;
        let key = w.target(self.selected.as_ref())?;
        self.monitors().iter().find(|m| &m.key == key)
    }
}
