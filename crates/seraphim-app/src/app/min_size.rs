//! The main window's smallest size: room for the canvas beside the panels that are open,
//! so the tiles still fit after Windows shrinks the window (undocking a laptop, a monitor
//! unplugged) or a drag of its edge.

use egui::{Context, Vec2, ViewportCommand, vec2};
use seraphim_core::settings::View;

use super::SeraphimApp;
use crate::theme;
use crate::views::{pattern_window, soundboard};

/// The canvas's (or the table's) smallest size, points: about three monitor tiles across
/// with their labels, at the zoom that fits them. Smaller, the tiles' names and numbers
/// crowd each other out. Raising it makes the window's floor bigger.
const CANVAS_MIN: Vec2 = vec2(400.0, 320.0);

/// Room kept free on the monitor when the panels and the canvas wouldn't fit it, points:
/// the taskbar's height with a margin, so the window can still be fully seen.
const SCREEN_MARGIN: f32 = 64.0;

/// The panels open beside the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Panels {
    /// The Show panel docked in the window.
    pub show_docked: bool,
    /// The Inspector (the Graphical view only).
    pub inspector: bool,
}

/// The window's smallest inner size for `panels`, points, kept within `monitor` (less
/// [`SCREEN_MARGIN`]) and never under [`crate::MIN_SIZE`].
pub(super) fn min_size(panels: Panels, monitor: Option<Vec2>) -> Vec2 {
    let mut w = soundboard::WIDTH + CANVAS_MIN.x;
    if panels.show_docked {
        w += pattern_window::DOCKED_W;
    }
    if panels.inspector {
        w += theme::INSPECTOR_W;
    }
    let h = theme::TOOLBAR_H + theme::BOTTOM_BAR_H + CANVAS_MIN.y;
    let floor = Vec2::from(crate::MIN_SIZE);
    let mut want = vec2(w, h).max(floor);
    if let Some(m) = monitor.filter(|m| m.x > 0.0 && m.y > 0.0) {
        want = want.min(m - Vec2::splat(SCREEN_MARGIN)).max(floor);
    }
    want
}

impl SeraphimApp {
    /// Sets the window's smallest size when what's open or the monitor changed; a window
    /// smaller than that (Windows shrank it) grows to it. Not in the widget, which has
    /// its own.
    pub(super) fn keep_min_size(&mut self, ctx: &Context) {
        if self.widget.is_some() {
            return;
        }
        let panels = Panels {
            show_docked: self.patterns_docked(),
            inspector: self.settings.ui.view == View::Graphical && self.settings.ui.inspector,
        };
        let (monitor, inner) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().inner_rect));
        let min = min_size(panels, monitor);
        if self.min_size == Some(min) {
            return;
        }
        self.min_size = Some(min);
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(min));
        if let Some(r) = inner
            && !self.maximized
            && (r.width() < min.x || r.height() < min.y)
        {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(r.size().max(min)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Panels = Panels {
        show_docked: true,
        inspector: true,
    };
    const NONE: Panels = Panels {
        show_docked: false,
        inspector: false,
    };

    #[test]
    fn each_open_panel_leaves_the_canvas_its_room() {
        let bare = min_size(NONE, None);
        for (show_docked, inspector) in [(false, false), (true, false), (false, true), (true, true)]
        {
            let size = min_size(
                Panels {
                    show_docked,
                    inspector,
                },
                None,
            );
            let mut panels = soundboard::WIDTH;
            if show_docked {
                panels += pattern_window::DOCKED_W;
            }
            if inspector {
                panels += theme::INSPECTOR_W;
            }
            assert!(
                size.x - panels >= CANVAS_MIN.x,
                "the canvas keeps its room beside {show_docked} / {inspector}"
            );
            assert_eq!(
                size.y, bare.y,
                "the panels sit beside the canvas, not above it"
            );
        }
        assert!(min_size(ALL, None).x > bare.x, "open panels widen it");
    }

    #[test]
    fn the_canvas_keeps_its_room_on_a_big_monitor() {
        let all = min_size(ALL, Some(vec2(2560.0, 1440.0)));
        let panels = soundboard::WIDTH + pattern_window::DOCKED_W + theme::INSPECTOR_W;
        assert!(all.x - panels >= CANVAS_MIN.x);
        assert!(all.y - theme::TOOLBAR_H - theme::BOTTOM_BAR_H >= CANVAS_MIN.y);
    }

    #[test]
    fn a_small_monitor_caps_it_but_never_under_the_floor() {
        let small = vec2(1024.0, 600.0);
        let all = min_size(ALL, Some(small));
        assert!(
            all.x <= small.x && all.y <= small.y,
            "{all:?} fits on {small:?}"
        );
        let tiny = min_size(ALL, Some(vec2(300.0, 200.0)));
        assert_eq!(tiny, Vec2::from(crate::MIN_SIZE));
    }
}
