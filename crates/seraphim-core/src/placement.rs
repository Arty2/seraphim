//! Where Seraphim puts its own windows: the floating Show panel, on the monitor the main
//! window is on.

use crate::model::IRect;

/// The gap between the main window and the floating panel beside it, pixels.
const GAP: i32 = 8;

/// Where the floating Show panel goes (its top-left), `panel` (width, height) in size,
/// for the main window at `window` among the monitors `screens` (all in desktop pixels).
///
/// On the monitor the main window's middle is on, never elsewhere: right of the window
/// if it fits there, else left of it, else over its right edge; top-aligned with it,
/// and inside the monitor. With the window on no monitor, the first one's.
pub fn float_panel(screens: &[IRect], window: &IRect, panel: (i32, i32)) -> (i32, i32) {
    let (cx, cy) = (window.x + window.w / 2, window.y + window.h / 2);
    let screen = screens
        .iter()
        .find(|s| s.contains(cx, cy))
        .or_else(|| screens.first())
        .copied()
        .unwrap_or(*window);
    let (w, h) = (panel.0.min(screen.w), panel.1.min(screen.h));
    let right = window.right() + GAP;
    let left = window.x - GAP - w;
    let x = if right + w <= screen.right() {
        right
    } else if left >= screen.x {
        left
    } else {
        window.right() - w - GAP
    };
    let x = x.clamp(screen.x, screen.right() - w);
    let y = window.y.clamp(screen.y, screen.bottom() - h);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: IRect = IRect::new(0, 0, 1920, 1080);
    const RIGHT: IRect = IRect::new(1920, 0, 2560, 1440);
    const PANEL: (i32, i32) = (360, 800);

    fn on(screen: &IRect, at: (i32, i32)) -> bool {
        screen.contains(at.0, at.1)
            && screen.contains(at.0 + PANEL.0 - 1, at.1 + PANEL.1.min(screen.h) - 1)
    }

    #[test]
    fn floats_beside_a_small_window_on_its_monitor() {
        // A widget near the left monitor's right edge: no room right, so left of it.
        let widget = IRect::new(1500, 100, 400, 300);
        let at = float_panel(&[LEFT, RIGHT], &widget, PANEL);
        assert!(on(&LEFT, at), "{at:?} stays on the widget's monitor");
        assert_eq!(at, (1500 - GAP - PANEL.0, 100));
        // With room on the right: there.
        let widget = IRect::new(100, 100, 400, 300);
        assert_eq!(float_panel(&[LEFT, RIGHT], &widget, PANEL), (508, 100));
    }

    #[test]
    fn a_full_window_gets_it_over_its_right_edge() {
        let full = IRect::new(1920, 0, 2560, 1400);
        let at = float_panel(&[LEFT, RIGHT], &full, PANEL);
        assert!(
            on(&RIGHT, at),
            "{at:?} on the second monitor, where the window is"
        );
        assert_eq!(at.0, RIGHT.right() - PANEL.0 - GAP);
    }

    #[test]
    fn it_stays_inside_the_monitor() {
        // A window low on the screen: the panel moves up to fit.
        let low = IRect::new(200, 700, 400, 300);
        let at = float_panel(&[LEFT], &low, PANEL);
        assert_eq!(at.1, LEFT.bottom() - PANEL.1);
        // A panel taller than the monitor: its top at the monitor's.
        let small = IRect::new(0, 0, 1280, 720);
        let at = float_panel(&[small], &IRect::new(10, 10, 200, 200), PANEL);
        assert_eq!(at.1, 0);
        // A window off every monitor: the first one's.
        let at = float_panel(&[RIGHT, LEFT], &IRect::new(-5000, 0, 100, 100), PANEL);
        assert!(on(&RIGHT, at));
    }
}
