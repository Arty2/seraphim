//! Windows leave a display that disconnects, and come back with it.
//!
//! By the time a display's loss is heard of, Windows has already moved or minimized what
//! was on it. So where the windows stand is noted all along ([`Keeper::seen`]), and the
//! last note from before the loss says what was there and where. Pure: whoever has the
//! windows (Windows' own, or the demo's) reports them and carries out the [`Move`]s.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::layout::bring_window;
use crate::model::{IRect, Monitor, follow, renamed};

/// Between a display's return and looking at its windows: Windows puts back those it
/// remembers itself, a little after.
pub const RETURN_WAIT: Duration = Duration::from_secs(2);
/// Layouts of displays noted: a dock's displays can go one by one.
const LAYOUTS: usize = 6;
/// A window this near where it was put, pixels, wasn't moved by hand since.
const SAME_PLACE: i32 = 3;

/// The displays of `previous` whose windows lost their place in `now`: gone, with no
/// duplicate left that still shows the same area.
pub fn went<'a>(previous: &'a [Monitor], now: &[Monitor]) -> Vec<&'a Monitor> {
    let renamed = renamed(previous, now);
    let here = |m: &Monitor| {
        now.iter().any(|n| n.key == m.key) || renamed.iter().any(|(was, _)| **was == m.key)
    };
    let shown = |m: &Monitor| {
        let mut all = previous.iter();
        all.any(|d| d.mirror_of == Some(m.number) && here(d))
    };
    previous
        .iter()
        .filter(|m| m.mirror_of.is_none() && !here(m) && !shown(m))
        .collect()
}

/// The display that `was`, gone before `previous`, is in `now`; `None` while it's away, or
/// duplicates another.
pub fn came_back<'a>(
    was: &Monitor,
    previous: &[Monitor],
    now: &'a [Monitor],
) -> Option<&'a Monitor> {
    let back = now.iter().find(|n| n.key == was.key).or_else(|| {
        // Its port may differ; an identical one that was here all along isn't it.
        let renamed = renamed(previous, now);
        let new: Vec<Monitor> = (now.iter())
            .filter(|n| !previous.iter().any(|p| p.key == n.key))
            .filter(|n| !renamed.iter().any(|(_, is)| **is == n.key))
            .cloned()
            .collect();
        let key = &follow(was, &new)?.key;
        now.iter().find(|n| &n.key == key)
    });
    back.filter(|m| m.mirror_of.is_none())
}

/// A window, and how it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub hwnd: isize,
    /// Where it's seen; minimized, where it would be.
    pub rect: IRect,
    /// Where it is when not maximized: while it is, with the invisible borders Windows counts.
    pub normal: IRect,
    pub maximized: bool,
    pub minimized: bool,
}

/// Whether a window at `r` is on `screen`, by its middle.
fn on(r: &IRect, screen: &IRect) -> bool {
    screen.contains(r.x + r.w / 2, r.y + r.h / 2)
}

impl Placed {
    /// Its place on `screen` when it isn't maximized; as it's seen, when that's on another.
    fn size_on(&self, screen: &IRect) -> IRect {
        if on(&self.normal, screen) {
            self.normal
        } else {
            self.rect
        }
    }

    /// Whether it still stands as in `before`.
    fn stands_as(&self, before: &Self) -> bool {
        let near = |a: i32, b: i32| (a - b).abs() <= SAME_PLACE;
        let (a, b) = (self.rect, before.rect);
        self.maximized == before.maximized
            && self.minimized == before.minimized
            && near(a.x, b.x)
            && near(a.y, b.y)
            && near(a.w, b.w)
            && near(a.h, b.h)
    }
}

/// A window to put at `rect`, restored first if it's minimized, and maximized there if
/// `maximized` (`rect` is then a [`Placed::normal`], borders and all).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub hwnd: isize,
    pub rect: IRect,
    pub maximized: bool,
}

/// What a gone display's windows wait for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// Moved to the main display at this time, unless it's back before.
    Leave(Instant),
    /// Moved; it's still gone.
    Nothing,
    /// It's back, here: they return at this time.
    Return(Instant, IRect),
}

#[derive(Debug)]
struct Gone {
    key: String,
    screen: IRect,
    /// Those that were on it, and how each stood after it was moved to the main display.
    windows: Vec<(Placed, Option<Placed>)>,
    next: Next,
}

/// Where windows were, and those whose display is gone.
#[derive(Debug, Default)]
pub struct Keeper {
    /// The last note of each layout of displays, the newest first.
    notes: VecDeque<(Vec<IRect>, Vec<Placed>)>,
    gone: Vec<Gone>,
}

impl Keeper {
    /// Notes where the windows are, with displays at `screens`.
    pub fn seen(&mut self, screens: Vec<IRect>, windows: Vec<Placed>) {
        if self.notes.front().is_some_and(|(s, _)| *s == screens) {
            self.notes.pop_front();
        }
        self.notes.push_front((screens, windows));
        self.notes.truncate(LAYOUTS);
    }

    /// The displays `gone` (their keys, and where they were) went together, from among those
    /// at `before`, in any order: what was on them goes to the main one at `at`.
    pub fn left(&mut self, gone: &[(String, IRect)], before: &[IRect], at: Instant) {
        let went = |g: &Gone| gone.iter().any(|(k, _)| *k == g.key);
        // One that went again before its windows returned: they wait for it still.
        self.gone
            .retain(|g| !went(g) || matches!(g.next, Next::Return(..)));
        for g in self.gone.iter_mut().filter(|g| went(g)) {
            g.next = Next::Leave(at);
        }
        // From before the first of them went, had they gone one by one: Windows moves a
        // window from the first to the next.
        // The layout before is looked for first: with the main display gone, one as large
        // has its place, and a note made since would have that one's windows.
        let same = |s: &[IRect]| s.len() == before.len() && s.iter().all(|r| before.contains(r));
        let all = |s: &[IRect]| gone.iter().all(|(_, screen)| s.contains(screen));
        let mut notes = self.notes.iter();
        let exact = notes.clone().find(|(s, _)| same(s));
        let Some((_, noted)) = exact.or_else(|| notes.find(|(s, _)| all(s))) else {
            return;
        };
        // Those of a display gone before, moved to one that goes now, aren't moved by hand
        // when Windows moves them off it: they leave it too, and wait for their own still.
        for g in &mut self.gone {
            for (was, after) in &mut g.windows {
                let stood = after.is_some_and(|a| {
                    gone.iter().any(|(_, screen)| on(&a.rect, screen))
                        && (noted.iter()).any(|w| w.hwnd == was.hwnd && w.stands_as(&a))
                });
                if stood {
                    *after = None;
                    if g.next == Next::Nothing {
                        g.next = Next::Leave(at);
                    }
                }
            }
        }
        for (key, screen) in gone {
            let held = |w: &Placed| {
                let mut windows = self.gone.iter().flat_map(|g| &g.windows);
                // Not one moved by hand since: it's this display's now.
                windows.any(|(h, after)| {
                    h.hwnd == w.hwnd && after.is_none_or(|after| w.stands_as(&after))
                })
            };
            let windows: Vec<_> = (noted.iter())
                .filter(|w| !w.minimized && on(&w.rect, screen) && !held(w))
                .map(|w| (*w, None))
                .collect();
            if !windows.is_empty() {
                self.gone.push(Gone {
                    key: key.clone(),
                    screen: *screen,
                    windows,
                    next: Next::Leave(at),
                });
            }
        }
    }

    /// The display `key` is back, at `screen`: its windows return at `at`.
    pub fn back(&mut self, key: &str, screen: IRect, at: Instant) {
        for g in self.gone.iter_mut().filter(|g| g.key == key) {
            g.next = Next::Return(at, screen);
        }
    }

    /// Before [`Self::due`], with displays at `screens`: windows due back on one that went
    /// again, before that's told, wait on. Nothing goes where no display is.
    pub fn put_off(&mut self, now: Instant, screens: &[IRect]) {
        for g in &mut self.gone {
            if let Next::Return(at, screen) = g.next
                && at <= now
                && !screens.iter().any(|s| on(&screen, s))
            {
                g.next = Next::Return(now + RETURN_WAIT, screen);
            }
        }
    }

    /// When [`Self::due`] next has something to say.
    pub fn next_due(&self) -> Option<Instant> {
        let times = self.gone.iter().filter_map(|g| match g.next {
            Next::Leave(at) | Next::Return(at, _) => Some(at),
            Next::Nothing => None,
        });
        times.min()
    }

    /// The moves due by `now`, with the windows as they are and the main display's work
    /// area. Once they're made, [`Self::moved`].
    pub fn due(&mut self, now: Instant, main: IRect, windows: &[Placed]) -> Vec<Move> {
        let mut moves = Vec::new();
        for g in &mut self.gone {
            match g.next {
                Next::Leave(at) if at <= now => {
                    g.next = Next::Nothing;
                    // Those moved already stay where they are.
                    for (was, _) in g.windows.iter().filter(|(_, after)| after.is_none()) {
                        // Closed since.
                        if windows.iter().any(|w| w.hwnd == was.hwnd) {
                            moves.push(sent(was, g.screen, main));
                        }
                    }
                }
                Next::Return(at, screen) if at <= now => {
                    for (was, after) in &g.windows {
                        let Some(is) = windows.iter().find(|w| w.hwnd == was.hwnd) else {
                            continue;
                        };
                        let there = !is.minimized && on(&is.rect, &screen);
                        let by_hand = after
                            .is_some_and(|a| !is.stands_as(&a) && !carried(&self.notes, &a, is));
                        if !there && !by_hand {
                            moves.push(returned(was, g.screen, screen));
                        }
                    }
                }
                _ => {}
            }
        }
        self.gone
            .retain(|g| !matches!(g.next, Next::Return(at, _) if at <= now));
        moves
    }

    /// Notes how the windows just moved stand, `windows` being as they are now: one that
    /// stands otherwise when its display is back was moved by hand.
    pub fn moved(&mut self, moves: &[Move], windows: &[Placed]) {
        for g in self.gone.iter_mut().filter(|g| g.next == Next::Nothing) {
            for (was, after) in &mut g.windows {
                if after.is_none() && moves.iter().any(|m| m.hwnd == was.hwnd) {
                    *after = windows.iter().find(|w| w.hwnd == was.hwnd).copied();
                }
            }
        }
    }
}

/// Whether a window that stood as `after` stands as `is` only because its display is at
/// another place since the layout changed: the main one is always at the desktop's origin,
/// so when it's back the others move, and Windows takes their windows with them.
fn carried(notes: &VecDeque<(Vec<IRect>, Vec<Placed>)>, after: &Placed, is: &Placed) -> bool {
    let Some((now, _)) = notes.front() else {
        return false;
    };
    let Some((before, windows)) = notes.iter().find(|(s, _)| s != now) else {
        return false;
    };
    // Not one moved by hand before that.
    if !(windows.iter()).any(|w| w.hwnd == is.hwnd && w.stands_as(after)) {
        return false;
    }
    let under = |all: &[IRect], r: &IRect| all.iter().find(|s| on(r, s)).copied();
    let (Some(was), Some(to)) = (under(before, &after.rect), under(now, &is.rect)) else {
        return false;
    };
    let mut there = *after;
    there.rect.x += to.x - was.x;
    there.rect.y += to.y - was.y;
    (was.w, was.h) == (to.w, to.h) && is.stands_as(&there)
}

/// `w`, from the display at `from`, at the same relative place on `to`, no larger than it.
fn sent(w: &Placed, from: IRect, to: IRect) -> Move {
    Move {
        hwnd: w.hwnd,
        rect: bring_window(w.size_on(&from), from, to),
        maximized: w.maximized,
    }
}

/// `w` as it was on the display that was at `from` and is back at `to`: exactly, when
/// that's as large as before.
fn returned(w: &Placed, from: IRect, to: IRect) -> Move {
    let mut m = sent(w, from, to);
    if (from.w, from.h) == (to.w, to.h) {
        let was = w.size_on(&from);
        m.rect = IRect::new(was.x + to.x - from.x, was.y + to.y - from.y, was.w, was.h);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: IRect = IRect::new(0, 0, 1920, 1080);
    const WORK: IRect = IRect::new(0, 0, 1920, 1040);
    const SIDE: IRect = IRect::new(1920, 0, 2560, 1440);

    fn side() -> (String, IRect) {
        ("SIDE".into(), SIDE)
    }

    fn window(hwnd: isize, rect: IRect) -> Placed {
        Placed {
            hwnd,
            rect,
            normal: rect,
            maximized: false,
            minimized: false,
        }
    }

    /// Carries `moves` out on `windows`, as Windows would.
    fn make(moves: &[Move], windows: &mut [Placed]) {
        for m in moves {
            let w = windows.iter_mut().find(|w| w.hwnd == m.hwnd).unwrap();
            (w.rect, w.normal) = (m.rect, m.rect);
            (w.maximized, w.minimized) = (m.maximized, false);
        }
    }

    /// The side display gone with `windows` on it, and everything due done.
    fn gone(windows: &mut [Placed], now: Instant) -> Keeper {
        let mut k = Keeper::default();
        k.seen(vec![MAIN, SIDE], windows.to_vec());
        k.seen(vec![MAIN], Vec::new());
        k.left(&[side()], &[MAIN, SIDE], now);
        assert_eq!(k.next_due(), Some(now));
        let moves = k.due(now, WORK, windows);
        make(&moves, windows);
        k.moved(&moves, windows);
        assert_eq!(k.next_due(), None);
        k
    }

    #[test]
    fn windows_go_to_the_main_display_and_come_back() {
        let now = Instant::now();
        let at_home = window(1, IRect::new(100, 100, 400, 300));
        let mut max = window(3, SIDE);
        max.normal = IRect::new(2000, 100, 800, 600);
        max.maximized = true;
        let start = [
            at_home,
            window(2, IRect::new(1920 + 1280, 720, 2000, 700)),
            max,
        ];
        let mut w = start;
        // Windows minimized one for it.
        w[1].minimized = true;
        let mut k = Keeper::default();
        k.seen(vec![MAIN, SIDE], start.to_vec());
        k.left(&[side()], &[MAIN, SIDE], now + RETURN_WAIT);
        assert!(k.due(now, WORK, &w).is_empty(), "not yet");
        let moves = k.due(now + RETURN_WAIT, WORK, &w);
        assert_eq!(moves.len(), 2);
        make(&moves, &mut w);
        k.moved(&moves, &w);
        assert_eq!(w[0], at_home);
        for w in &w[1..] {
            assert!(w.rect.x >= 0 && w.rect.right() <= WORK.right(), "{w:?}");
            assert!(w.rect.y >= 0 && w.rect.bottom() <= WORK.bottom(), "{w:?}");
        }
        assert!(!w[1].minimized && w[2].maximized);
        k.back("SIDE", SIDE, now);
        let moves = k.due(now, WORK, &w);
        make(&moves, &mut w);
        assert_eq!(w[1], start[1]);
        assert_eq!((w[2].rect, w[2].maximized), (max.normal, true));
        assert_eq!(k.next_due(), None);
        k.back("SIDE", SIDE, now);
        assert!(k.due(now, WORK, &w).is_empty(), "only once");
    }

    #[test]
    fn one_moved_by_hand_minimized_or_closed_stays() {
        let now = Instant::now();
        let at = |hwnd| window(hwnd, IRect::new(2000 + 50 * hwnd as i32, 200, 600, 400));
        let mut w = vec![at(1), at(2), at(3), at(4)];
        let mut k = gone(&mut w, now);
        w[0].rect.x += 200;
        w[1].minimized = true;
        w.remove(3);
        k.back("SIDE", SIDE, now);
        let moves = k.due(now, WORK, &w);
        assert_eq!(moves.iter().map(|m| m.hwnd).collect::<Vec<_>>(), [3]);
        assert_eq!(moves[0].rect, at(3).rect);
    }

    #[test]
    fn one_windows_put_back_itself_is_left_there() {
        let now = Instant::now();
        let start = window(1, IRect::new(2000, 200, 600, 400));
        let mut w = [start];
        let mut k = gone(&mut w, now);
        w[0] = start;
        k.back("SIDE", SIDE, now);
        assert!(k.due(now, WORK, &w).is_empty());
    }

    #[test]
    fn back_before_they_left_they_return_if_windows_moved_them() {
        let now = Instant::now();
        let start = window(1, IRect::new(2000, 200, 600, 400));
        let mut k = Keeper::default();
        k.seen(vec![MAIN, SIDE], vec![start]);
        k.left(&[side()], &[MAIN, SIDE], now + RETURN_WAIT);
        // Back at another place among the displays.
        let moved = IRect::new(-2560, 0, 2560, 1440);
        k.back("SIDE", moved, now);
        let w = [window(1, IRect::new(10, 10, 600, 400))];
        let moves = k.due(now, WORK, &w);
        assert_eq!(moves[0].rect, IRect::new(-2560 + 80, 200, 600, 400));
    }

    #[test]
    fn a_display_that_goes_again_before_they_return_still_gets_them_back() {
        let now = Instant::now();
        let start = window(1, IRect::new(2000, 200, 600, 400));
        let mut w = [start];
        let mut k = gone(&mut w, now);
        k.back("SIDE", SIDE, now + RETURN_WAIT);
        // Noted while it was back, its window not on it yet.
        k.seen(vec![MAIN, SIDE], w.to_vec());
        k.left(&[side()], &[MAIN, SIDE], now);
        assert!(k.due(now, WORK, &w).is_empty(), "moved already");
        k.back("SIDE", SIDE, now);
        let moves = k.due(now, WORK, &w);
        make(&moves, &mut w);
        assert_eq!(w, [start]);
    }

    #[test]
    fn one_moved_by_hand_to_another_display_is_that_ones() {
        let now = Instant::now();
        let mut w = [window(1, IRect::new(2000, 200, 600, 400))];
        let mut k = gone(&mut w, now);
        // SIDE stays away; the window is put on another display, which goes too.
        let other = IRect::new(-1920, 0, 1920, 1080);
        let there = window(1, IRect::new(-1800, 100, 600, 400));
        w[0] = there;
        k.seen(vec![other, MAIN], w.to_vec());
        k.left(&[("OTHER".into(), other)], &[other, MAIN], now);
        let moves = k.due(now, WORK, &w);
        assert_eq!(moves.len(), 1);
        make(&moves, &mut w);
        k.moved(&moves, &w);
        k.back("OTHER", other, now);
        let moves = k.due(now, WORK, &w);
        make(&moves, &mut w);
        assert_eq!(w, [there]);
    }

    #[test]
    fn one_whose_second_display_goes_too_still_returns_to_its_own() {
        let now = Instant::now();
        let start = window(1, IRect::new(2000, 200, 600, 400));
        let mut w = [start];
        let mut k = gone(&mut w, now);
        // It stands on the main display, which goes next; Windows moves it to a third.
        let third = IRect::new(-1920, 0, 1920, 1080);
        k.seen(vec![third, MAIN], w.to_vec());
        k.left(&[("MAIN".into(), MAIN)], &[third, MAIN], now);
        w[0] = window(1, IRect::new(-1900, 10, 600, 400));
        let moves = k.due(now, third, &w);
        assert_eq!(moves.len(), 1);
        make(&moves, &mut w);
        k.moved(&moves, &w);
        k.back("SIDE", SIDE, now);
        let moves = k.due(now, third, &w);
        make(&moves, &mut w);
        assert_eq!(w, [start]);
    }

    #[test]
    fn the_main_displays_windows_go_and_return_though_the_other_takes_its_place() {
        let now = Instant::now();
        // Two as large: when the main one goes, the other is where it was.
        let other = IRect::new(1920, 0, 1920, 1080);
        let start = [
            window(1, IRect::new(100, 100, 600, 400)),
            window(2, IRect::new(2000, 200, 600, 400)),
            window(3, IRect::new(300, 300, 600, 400)),
        ];
        let at = |x| window(2, IRect::new(x, 200, 600, 400));
        let mut k = Keeper::default();
        k.seen(vec![MAIN, other], start.to_vec());
        // Noted since, before the loss is told.
        let mut w = [start[0], at(80), start[2]];
        k.seen(vec![MAIN], w.to_vec());
        k.left(&[("MAIN".into(), MAIN)], &[other, MAIN], now);
        let moves = k.due(now, WORK, &w);
        let moved = |m: &[Move]| m.iter().map(|m| m.hwnd).collect::<Vec<_>>();
        assert_eq!(moved(&moves), [1, 3], "not the other display's own");
        make(&moves, &mut w);
        k.moved(&moves, &w);
        // One is moved by hand.
        w[2].rect.x += 200;
        k.seen(vec![MAIN], w.to_vec());
        // It's back; the other moves aside, its windows with it.
        for w in &mut w {
            w.rect.x += 1920;
        }
        k.back("MAIN", MAIN, now);
        k.seen(vec![MAIN, other], w.to_vec());
        let moves = k.due(now, WORK, &w);
        assert_eq!(moved(&moves), [1]);
        assert_eq!(moves[0].rect, start[0].rect);
    }

    #[test]
    fn windows_wait_for_a_display_that_went_again_before_it_was_told() {
        let now = Instant::now();
        let start = window(1, IRect::new(2000, 100, 600, 400));
        let mut w = [start];
        let mut k = Keeper::default();
        k.seen(vec![MAIN, SIDE], w.to_vec());
        k.left(&[side()], &[MAIN, SIDE], now);
        let moves = k.due(now, WORK, &w);
        make(&moves, &mut w);
        k.moved(&moves, &w);
        // Back, and gone again as they're due.
        k.back("SIDE", SIDE, now);
        k.seen(vec![MAIN, SIDE], w.to_vec());
        k.put_off(now, &[MAIN]);
        assert_eq!(k.due(now, WORK, &w), []);
        k.left(&[side()], &[MAIN, SIDE], now);
        assert_eq!(k.due(now, WORK, &w), []);
        // Back to stay.
        k.back("SIDE", SIDE, now);
        k.put_off(now, &[MAIN, SIDE]);
        let moves = k.due(now, WORK, &w);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].rect, start.rect);
    }

    #[test]
    fn one_of_two_identical_displays_goes_and_comes_back() {
        let mut both: Vec<Monitor> = crate::demo::monitors().into_iter().take(3).collect();
        both[2].key = both[1].key.clone();
        for (i, m) in both.iter_mut().enumerate() {
            m.mirror_of = None;
            m.device_path = format!("port {i}");
        }
        // Told apart by port, and so for good.
        crate::model::disambiguate_keys(&mut both);
        for gone in [1, 2] {
            let mut left = both.clone();
            let was = left.remove(gone);
            let keys: Vec<_> = went(&both, &left).iter().map(|m| &m.key).collect();
            assert_eq!(keys, [&was.key]);
            assert_eq!(came_back(&was, &both, &left), None, "that's the other");
            assert_eq!(came_back(&was, &left, &both), Some(&was));
        }
    }

    #[test]
    fn a_display_whose_duplicate_stays_keeps_its_windows() {
        let mut before: Vec<Monitor> = crate::demo::monitors().into_iter().take(3).collect();
        for m in &mut before {
            m.mirror_of = None;
        }
        before[2].mirror_of = Some(before[1].number);
        let mut after = before.clone();
        after.remove(1);
        after[1].mirror_of = None;
        assert!(went(&before, &after).is_empty());
        // The last one that shows it goes too.
        let last = went(&after, &after[..1]);
        assert_eq!(last.len(), 1);
        assert_eq!(last[0].key, before[2].key);
    }

    #[test]
    fn a_docks_displays_that_go_one_by_one_each_keep_their_windows() {
        let now = Instant::now();
        let far = IRect::new(4480, 0, 1920, 1080);
        let (a, b) = (
            window(1, IRect::new(2000, 0, 600, 400)),
            window(2, IRect::new(4500, 0, 600, 400)),
        );
        let mut k = Keeper::default();
        k.seen(vec![MAIN, SIDE, far], vec![a, b]);
        k.seen(vec![MAIN, SIDE], vec![a, window(2, a.rect)]);
        k.seen(vec![MAIN], vec![]);
        // The order they're told in doesn't matter.
        k.left(&[side(), ("FAR".into(), far)], &[far, SIDE, MAIN], now);
        assert_eq!(k.gone.len(), 2);
        assert_eq!(k.gone[0].windows, [(a, None)]);
        assert_eq!(k.gone[1].windows, [(b, None)]);
        // Told one at a time, a window stays the first's.
        let mut k = Keeper::default();
        k.seen(vec![MAIN, SIDE, far], vec![a, b]);
        k.left(&[("FAR".into(), far)], &[MAIN, SIDE, far], now);
        k.seen(vec![MAIN, SIDE], vec![a, window(2, a.rect)]);
        k.left(&[side()], &[MAIN, SIDE], now);
        assert_eq!(k.gone[1].windows, [(a, None)]);
    }
}
