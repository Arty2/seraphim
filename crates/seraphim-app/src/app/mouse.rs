//! Find My Mouse and moving the mouse between screens.

use egui::Context;
use seraphim_core::model::IRect;
use seraphim_core::settings::MouseEdges;

use super::SeraphimApp;

impl SeraphimApp {
    /// Find My Mouse: (re)starts the hooks when the setting changes, takes their
    /// decisions, and moves or fades the ring.
    pub(super) fn find_mouse(&mut self, ctx: &Context) {
        use seraphim_core::findmouse::{Output, Ring};
        // The demo runs it too: its hooks only listen, and the ring shows on the tiles.
        let want = (self.settings.find_mouse.enabled && self.shots.is_none())
            .then(|| self.settings.find_mouse.clone());
        if want != self.find_mouse_cfg {
            // Old hooks out before new ones in.
            self.find_mouse = None;
            self.mouse_ring = None;
            if let Some(cfg) = &want {
                let repaint = ctx.clone();
                match seraphim_win::findmouse::FindMouse::start(
                    cfg.double_ctrl,
                    cfg.shake,
                    cfg.shake_distance_px,
                    cfg.on_screen != seraphim_core::settings::FindMouseScreen::Never,
                    move || repaint.request_repaint(),
                ) {
                    Ok(f) => self.find_mouse = Some(f),
                    Err(e) => tracing::error!("find my mouse: {e}"),
                }
            }
            self.find_mouse_cfg = want;
        }
        let Some(f) = &self.find_mouse else {
            return;
        };
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        // Always: the ring on the screens as if Seraphim were hidden.
        let always =
            self.settings.find_mouse.on_screen == seraphim_core::settings::FindMouseScreen::Always;
        // The pointer over Seraphim's own window: its previews show Seraphim's marker
        // there, not the ring, so the ring goes on the screen as if it were hidden.
        let over_self = self.self_rect.is_some_and(|r| {
            seraphim_win::shell::cursor_pos()
                .is_some_and(|(x, y)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
        });
        f.set_app_hidden(always || self.hidden || minimized || over_self);
        let now = std::time::Instant::now();
        match f.take() {
            Some(Output::Show) => match seraphim_win::shell::cursor_pos() {
                Some(pos) => self.mouse_ring = Some(Ring::new(pos, now)),
                None => f.ring_ended(),
            },
            Some(Output::Dismiss) => {
                if let Some(r) = &mut self.mouse_ring {
                    r.dismiss(now);
                }
            }
            None => {}
        }
        if let Some(r) = &mut self.mouse_ring {
            if let Some(pos) = seraphim_win::shell::cursor_pos() {
                r.track(pos, now);
            }
            // Fully faded: the hooks stop treating keys as dismissals (`ring_ended` ignores
            // this if a newer Show is waiting). Until then it can come back if moved.
            if r.done(now) {
                f.ring_ended();
                self.mouse_ring = None;
            } else {
                // Follow the pointer at ~30 fps while the ring is up; nothing otherwise.
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
        }
    }

    /// Mouse between screens: the hook runs while the setting is on (not in demo mode,
    /// whose monitors aren't the real ones) and follows display changes.
    pub(super) fn mouse_edges(&mut self) {
        use seraphim_win::edges::MouseEdges as Hook;
        let mode = if self.is_demo() || self.mouse_edges_failed {
            MouseEdges::Off
        } else {
            self.settings.mouse_edges
        };
        let (old_mode, old_rects) = &self.mouse_edges_for;
        let same = *old_mode == mode
            && old_rects.len() == self.monitors().len()
            && old_rects
                .iter()
                .zip(self.monitors())
                .all(|(r, m)| *r == m.rect);
        if same {
            return;
        }
        let rects: Vec<IRect> = self.monitors().iter().map(|m| m.rect).collect();
        let wrap = mode == MouseEdges::Wrap;
        match (mode, self.mouse_edges.is_some()) {
            (MouseEdges::Off, _) => self.mouse_edges = None,
            (_, true) => Hook::set(rects.clone(), wrap),
            (_, false) => match Hook::start(rects.clone(), wrap) {
                Ok(h) => self.mouse_edges = Some(h),
                Err(e) => {
                    tracing::warn!(error = %e, "mouse between screens: hook not installed");
                    self.mouse_edges_failed = true;
                }
            },
        }
        self.mouse_edges_for = (mode, rects);
    }
}
