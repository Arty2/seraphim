//! Where Seraphim puts its own windows (the floating Show panel, on the monitor the main
//! window is on), and how large it draws them.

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

/// How close to a side of its monitor's work area the floating panel counts as docked
/// there, pixels.
pub const SIDE_REACH: i32 = 8;

/// The floating panel against a side of `work` (its monitor less the taskbar).
///
/// The work area's full height at that side, `width` wide (its own: Windows' Snap may
/// have widened it). `None` when it's at neither side, or already so (within a pixel, its width
/// within [`SIDE_REACH`]).
pub fn snap_to_side(work: &IRect, panel: &IRect, width: i32) -> Option<IRect> {
    let near = |a: i32, b: i32| (a - b).abs() <= 1;
    let (to, at_side) = if (panel.x - work.x).abs() <= SIDE_REACH {
        (
            IRect::new(work.x, work.y, width, work.h),
            near(panel.x, work.x),
        )
    } else if (panel.right() - work.right()).abs() <= SIDE_REACH {
        let to = IRect::new(work.right() - width, work.y, width, work.h);
        // Where it was put (its left edge), or flush with the side whatever its
        // measured width.
        let at_side = near(panel.x, to.x) || near(panel.right(), work.right());
        (to, at_side)
    } else {
        return None;
    };
    // The width within the reach: the window's measured width can differ from `width`
    // by its frame or rounding, which must not move it again every frame; Snap's
    // widening is far more.
    let same = at_side
        && near(to.y, panel.y)
        && (to.w - panel.w).abs() <= SIDE_REACH
        && near(to.h, panel.h);
    (!same).then_some(to)
}

/// The room the UI keeps however large Windows' text size is, points: Settings at its full
/// width, tall enough to use. A larger minimum scales less on small displays.
const ZOOM_ROOM: (f32, f32) = (820.0, 540.0);

/// How much larger than usual the UI is drawn for Windows' text size (`percent`, 100 is
/// normal), on a display of `display` points (at its scaling, before this).
///
/// No more than leaves [`ZOOM_ROOM`] on the display, and never less than 1.
#[must_use]
pub fn ui_zoom(percent: u32, display: (f32, f32)) -> f32 {
    let fits = (display.0 / ZOOM_ROOM.0).min(display.1 / ZOOM_ROOM.1);
    (percent as f32 / 100.0).min(fits).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_size_enlarges_the_ui_only_as_far_as_it_fits() {
        let big = (2560.0, 1440.0);
        assert!((ui_zoom(100, big) - 1.0).abs() < f32::EPSILON);
        assert!((ui_zoom(150, big) - 1.5).abs() < f32::EPSILON);
        // 1920 x 1080 at 150 % scaling: less than asked, and the room is still there.
        let small = (1280.0, 720.0);
        let zoom = ui_zoom(225, small);
        assert!(zoom > 1.0 && zoom < 2.25);
        assert!(small.0 / zoom >= ZOOM_ROOM.0 - 0.1 && small.1 / zoom >= ZOOM_ROOM.1 - 0.1);
        // Smaller than the room: as usual, never shrunk.
        assert!((ui_zoom(200, (640.0, 360.0)) - 1.0).abs() < f32::EPSILON);
    }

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

    #[test]
    fn against_a_side_it_takes_the_full_height() {
        let work = IRect::new(0, 0, 1920, 1040);
        // Near the left side: there, full height, same width.
        let panel = IRect::new(5, 200, 360, 640);
        assert_eq!(
            snap_to_side(&work, &panel, 360),
            Some(IRect::new(0, 0, 360, 1040))
        );
        // Near the right side of a second monitor.
        let work2 = IRect::new(1920, 0, 2560, 1400);
        let panel = IRect::new(1920 + 2560 - 360 - 3, 100, 360, 640);
        assert_eq!(
            snap_to_side(&work2, &panel, 360),
            Some(IRect::new(1920 + 2560 - 360, 0, 360, 1400))
        );
        // In the middle: left alone.
        assert_eq!(
            snap_to_side(&work, &IRect::new(600, 100, 360, 640), 360),
            None
        );
        // Already there: nothing to do (no loop of moves).
        assert_eq!(snap_to_side(&work, &IRect::new(0, 0, 360, 1040), 360), None);
    }

    #[test]
    fn snapped_wide_by_windows_it_gets_its_own_width_back() {
        // Windows' own Snap made it half the screen at either side: back to its width.
        let work = IRect::new(0, 0, 1920, 1040);
        assert_eq!(
            snap_to_side(&work, &IRect::new(0, 0, 960, 1040), 360),
            Some(IRect::new(0, 0, 360, 1040))
        );
        assert_eq!(
            snap_to_side(&work, &IRect::new(960, 0, 960, 1040), 360),
            Some(IRect::new(1920 - 360, 0, 360, 1040))
        );
        // Measured a few pixels off its own width (frame, rounding), at either side:
        // already there, so not moved again every frame.
        assert_eq!(snap_to_side(&work, &IRect::new(0, 0, 363, 1040), 360), None);
        assert_eq!(
            snap_to_side(&work, &IRect::new(1920 - 363, 0, 363, 1040), 360),
            None
        );
        // Put at the right side by its own width, then measured wider: where it was put.
        assert_eq!(
            snap_to_side(&work, &IRect::new(1920 - 360, 0, 363, 1040), 360),
            None
        );
    }
}
