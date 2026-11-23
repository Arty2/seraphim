//! Mouse between screens: where the pointer goes when it's pushed off a monitor's edge
//! into a spot no monitor covers.
//!
//! Windows only lets the pointer cross where two monitors' edges overlap; past the end
//! of a shorter or offset neighbour it stops dead. Bridging carries it to the nearest
//! point of the monitor beside that edge instead. Wrapping (optional) carries it off the
//! desktop's outer edges (no monitor reaches further that way) to the far side. Pure logic, fed by the low-level mouse
//! hook in `seraphim-win/edges.rs` with the pointer's last and proposed positions.

use crate::model::IRect;

/// Which way the pointer left a monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Up,
    Down,
}

/// Where to put the pointer instead of `to`, when moving from `from` to `to` would push
/// it off every monitor; `None` to leave the move to Windows (it lands on a monitor, or
/// there's nowhere to carry it).
pub fn carry(
    monitors: &[IRect],
    from: (i32, i32),
    to: (i32, i32),
    wrap: bool,
) -> Option<(i32, i32)> {
    if monitors.iter().any(|m| m.contains(to.0, to.1)) {
        return None;
    }
    let a = monitors.iter().find(|m| m.contains(from.0, from.1))?;
    let side = side_left(a, to)?;
    let beside = |b: &&IRect| {
        !std::ptr::eq(*b, a)
            && match side {
                Side::Right => b.x == a.right(),
                Side::Left => b.right() == a.x,
                Side::Down => b.y == a.bottom(),
                Side::Up => b.bottom() == a.y,
            }
    };
    let target = match side {
        Side::Left | Side::Right => {
            let near = |b: &&IRect| gap(to.1, b.y, b.bottom());
            match monitors.iter().filter(beside).min_by_key(near) {
                Some(b) => *b,
                None if wrap && outermost(monitors, a, side) => *monitors
                    .iter()
                    .min_by_key(|b| (near(b), far_key(b, side)))?,
                None => return None,
            }
        }
        Side::Up | Side::Down => {
            let near = |b: &&IRect| gap(to.0, b.x, b.right());
            match monitors.iter().filter(beside).min_by_key(near) {
                Some(b) => *b,
                None if wrap && outermost(monitors, a, side) => *monitors
                    .iter()
                    .min_by_key(|b| (near(b), far_key(b, side)))?,
                None => return None,
            }
        }
    };
    // In through the edge facing the way it went, at the nearest point.
    let (x, y) = match side {
        Side::Right => (target.x, clamp(to.1, &target, false)),
        Side::Left => (target.right() - 1, clamp(to.1, &target, false)),
        Side::Down => (clamp(to.0, &target, true), target.y),
        Side::Up => (clamp(to.0, &target, true), target.bottom() - 1),
    };
    // Wrapping onto the same spot (one monitor across) would do nothing.
    ((x, y) != from).then_some((x, y))
}

/// The side of `a` that `to` lies past, the one it's furthest past when it's off a
/// corner.
fn side_left(a: &IRect, to: (i32, i32)) -> Option<Side> {
    let past = [
        (a.x - to.0, Side::Left),
        (to.0 - (a.right() - 1), Side::Right),
        (a.y - to.1, Side::Up),
        (to.1 - (a.bottom() - 1), Side::Down),
    ];
    past.into_iter()
        .filter(|(d, _)| *d > 0)
        .max_by_key(|(d, _)| *d)
        .map(|(_, s)| s)
}

/// Whether `a`'s `side` is the desktop's outer edge: no monitor reaches further that way.
fn outermost(monitors: &[IRect], a: &IRect, side: Side) -> bool {
    monitors.iter().all(|b| match side {
        Side::Right => b.right() <= a.right(),
        Side::Left => b.x >= a.x,
        Side::Down => b.bottom() <= a.bottom(),
        Side::Up => b.y >= a.y,
    })
}

/// How far `v` is outside `lo..hi` (0 inside).
fn gap(v: i32, lo: i32, hi: i32) -> i32 {
    if v < lo {
        lo - v
    } else if v >= hi {
        v - (hi - 1)
    } else {
        0
    }
}

/// Orders wrap targets: off the right edge the leftmost monitor comes first, and so on.
fn far_key(b: &IRect, side: Side) -> i32 {
    match side {
        Side::Right => b.x,
        Side::Left => -b.right(),
        Side::Down => b.y,
        Side::Up => -b.bottom(),
    }
}

/// `v` along the edge of `m`, inside it: x when `horizontal`, else y.
fn clamp(v: i32, m: &IRect, horizontal: bool) -> i32 {
    if horizontal {
        v.clamp(m.x, m.right() - 1)
    } else {
        v.clamp(m.y, m.bottom() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1920 × 1080 screen with a 1080p screen to its right, 400 px lower.
    fn offset() -> Vec<IRect> {
        vec![
            IRect::new(0, 0, 1920, 1080),
            IRect::new(1920, 400, 1920, 1080),
        ]
    }

    #[test]
    fn a_move_onto_a_monitor_is_left_alone() {
        let ms = offset();
        // Across the shared stretch of edge Windows handles itself.
        assert_eq!(carry(&ms, (1919, 600), (1925, 600), false), None);
        assert_eq!(carry(&ms, (100, 100), (120, 110), true), None);
    }

    #[test]
    fn bridges_past_the_end_of_an_offset_neighbour() {
        let ms = offset();
        // Pushed right near the top, above where the right screen starts.
        assert_eq!(
            carry(&ms, (1919, 100), (1924, 102), false),
            Some((1920, 400))
        );
        // And back left from low on the right screen, below the left one's bottom.
        assert_eq!(
            carry(&ms, (1920, 1300), (1915, 1300), false),
            Some((1919, 1079))
        );
    }

    #[test]
    fn bridges_up_and_down_too() {
        // A laptop under a wider monitor, its left end past the monitor's.
        let ms = vec![
            IRect::new(0, 0, 2560, 1440),
            IRect::new(-300, 1440, 1600, 1000),
        ];
        assert_eq!(
            carry(&ms, (-200, 1440), (-200, 1430), false),
            Some((0, 1439))
        );
    }

    #[test]
    fn outer_edges_stop_without_wrap() {
        let ms = offset();
        assert_eq!(carry(&ms, (0, 500), (-4, 500), false), None);
        assert_eq!(carry(&ms, (3839, 900), (3845, 900), false), None);
    }

    #[test]
    fn wraps_to_the_far_side() {
        let ms = offset();
        // Off the right screen's right edge to the left screen's left edge, same height.
        assert_eq!(carry(&ms, (3839, 900), (3845, 900), true), Some((0, 900)));
        // Off the left edge to the far right; that height is only on the right screen.
        assert_eq!(carry(&ms, (0, 1000), (-3, 1000), true), Some((3839, 1000)));
        // Off the top of the left screen to the bottom of the same screen.
        assert_eq!(carry(&ms, (500, 0), (500, -2), true), Some((500, 1079)));
        // One screen wide: wrapping left lands on its own right edge.
        let one = vec![IRect::new(0, 0, 1920, 1080)];
        assert_eq!(carry(&one, (0, 50), (-1, 50), true), Some((1919, 50)));
    }

    #[test]
    fn wraps_only_at_the_desktops_outer_edges() {
        // A small screen above the left end of a wide one: its right edge is inside the
        // desktop, which goes on further right below it.
        let ms = vec![
            IRect::new(0, 0, 1920, 1080),
            IRect::new(0, 1080, 3840, 1080),
        ];
        assert_eq!(carry(&ms, (1919, 500), (1925, 500), true), None);
        // The wide one's right edge is outer.
        assert_eq!(
            carry(&ms, (3839, 1500), (3842, 1500), true),
            Some((0, 1500))
        );
    }

    #[test]
    fn a_pointer_off_every_monitor_is_left_alone() {
        assert_eq!(carry(&offset(), (5000, 5000), (5001, 5000), true), None);
        assert_eq!(carry(&[], (0, 0), (-1, 0), true), None);
    }
}
