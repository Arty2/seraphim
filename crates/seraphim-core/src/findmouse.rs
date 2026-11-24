//! Find My Mouse: tells, from raw keyboard and mouse events, when to show the ring
//! (Ctrl pressed twice, or a shake) and when to dismiss it (any key or click).
//!
//! Pure logic, fed by the low-level hooks in `seraphim-win/findmouse.rs`. Times are the
//! hooks' millisecond tick counts, compared with wrapping arithmetic.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::settings::FindMouseCtrl;

/// A Ctrl key, told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ctrl {
    Left,
    Right,
}

/// A raw input event, as the low-level hooks see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// A key press or release; `ctrl` is set for the Ctrl keys.
    Key {
        ctrl: Option<Ctrl>,
        down: bool,
        at: u32,
    },
    /// A mouse button press.
    Button { at: u32 },
    /// The pointer moved, in screen pixels.
    Move { x: i32, y: i32, at: u32 },
}

/// What to do with the ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Show,
    Dismiss,
}

/// A press and release this quick is a tap.
const TAP_MAX_MS: u32 = 350;
/// The second tap's press must follow the first tap's release this soon.
const DOUBLE_GAP_MS: u32 = 400;
/// Longer than Windows' longest key-repeat delay (1 s): a held key repeats sooner.
const REPEAT_SILENCE_MS: u32 = 1100;
/// A shake is judged over this much recent movement.
const SHAKE_WINDOW_MS: u32 = 1000;
/// A change of direction counts once the stroke before it is this long.
const SHAKE_MIN_STROKE_PX: i32 = 40;
/// A shake needs this many changes of direction (left-right-left-right).
const SHAKE_MIN_TURNS: u32 = 3;
/// Moves closer than this to the last kept point are skipped, so a 1000 Hz mouse
/// doesn't fill the window with near-duplicates.
const SHAKE_MIN_STEP_PX: i32 = 4;
const SHAKE_MAX_POINTS: usize = 256;

/// Decides from input events when the ring shows or goes.
#[derive(Debug, Clone)]
pub struct Detector {
    /// The Ctrl whose double tap shows the ring, if any.
    ctrl: Option<Ctrl>,
    /// Whether shaking the mouse shows it.
    shake: bool,
    shake_distance: u32,
    /// When the chosen Ctrl went down, if nothing else has been pressed since.
    ctrl_down: Option<u32>,
    /// The chosen Ctrl is physically down (whatever the tap logic made of the press).
    held: bool,
    /// The last press or key repeat of the chosen Ctrl, to tell a held key from one
    /// whose release never arrived.
    ctrl_seen: Option<u32>,
    /// When the last clean tap ended.
    last_tap: Option<u32>,
    points: VecDeque<(i32, i32, u32)>,
}

impl Detector {
    /// A detector for a double tap of `ctrl` and, if `shake`, a shake of the mouse; any
    /// of them shows the ring. `shake_distance_px` sets shake sensitivity.
    pub fn new(ctrl: FindMouseCtrl, shake: bool, shake_distance_px: u32) -> Self {
        Self {
            ctrl: match ctrl {
                FindMouseCtrl::Off => None,
                FindMouseCtrl::Left => Some(Ctrl::Left),
                FindMouseCtrl::Right => Some(Ctrl::Right),
            },
            shake,
            shake_distance: shake_distance_px,
            ctrl_down: None,
            held: false,
            ctrl_seen: None,
            last_tap: None,
            points: VecDeque::new(),
        }
    }

    /// Whether mouse movement is needed for the trigger (shake), so the mouse hook can
    /// stay off otherwise.
    pub fn needs_moves(&self) -> bool {
        self.shake
    }

    /// Whether a Ctrl tap is under way at `now` (held, or a first tap waiting for its
    /// second): clicks and wheel turns must be seen then, so Ctrl+click and Ctrl+wheel
    /// don't count as taps.
    pub fn tap_pending(&self, now: u32) -> bool {
        // A press held longer than a tap isn't one (and a key-up lost to a secure
        // desktop mustn't keep the mouse hook on).
        self.ctrl_down
            .is_some_and(|t| now.wrapping_sub(t) <= TAP_MAX_MS)
            || self
                .last_tap
                .is_some_and(|t| now.wrapping_sub(t) <= DOUBLE_GAP_MS)
    }

    /// One event. `showing` is whether the ring is up now: then any key or click
    /// dismisses it (and Ctrl twice dismisses it and shows a fresh one).
    pub fn feed(&mut self, input: Input, showing: bool) -> Option<Output> {
        match input {
            Input::Key { ctrl, down, at } => self.key(ctrl, down, at, showing),
            Input::Button { .. } => {
                self.reset_taps();
                showing.then_some(Output::Dismiss)
            }
            Input::Move { x, y, at } => {
                if showing || !self.needs_moves() {
                    self.points.clear();
                    return None;
                }
                self.shake(x, y, at).then_some(Output::Show)
            }
        }
    }

    fn reset_taps(&mut self) {
        self.ctrl_down = None;
        self.last_tap = None;
    }

    fn key(&mut self, ctrl: Option<Ctrl>, down: bool, at: u32, showing: bool) -> Option<Output> {
        let wanted = self.ctrl;
        let chosen = wanted.is_some() && ctrl == wanted;
        if chosen {
            if down {
                // Key repeat while held: still the same press, whatever happened meanwhile
                // (a dismissal, a click). Repeats come every ~30 ms after a delay of at
                // most 1 s, so a longer silence means the release was lost (to the secure
                // desktop, say) and this is a new press.
                let repeat = self.held
                    && self
                        .ctrl_seen
                        .is_some_and(|t| at.wrapping_sub(t) <= REPEAT_SILENCE_MS);
                self.held = true;
                self.ctrl_seen = Some(at);
                if repeat {
                    return None;
                }
            } else {
                self.held = false;
            }
        }
        if showing {
            if !down {
                return None;
            }
            self.reset_taps();
            // The chosen Ctrl dismisses too, but also counts as the start of a tap, so
            // Ctrl twice while the ring is up (or fading) shows a fresh one.
            if chosen {
                self.ctrl_down = Some(at);
            }
            return Some(Output::Dismiss);
        }
        let wanted = wanted?;
        match (ctrl == Some(wanted), down) {
            // A fresh press (repeats returned above).
            (true, true) => {
                // Too long since the first tap: this starts over.
                if self
                    .last_tap
                    .is_some_and(|t| at.wrapping_sub(t) > DOUBLE_GAP_MS)
                {
                    self.last_tap = None;
                }
                self.ctrl_down = Some(at);
                None
            }
            (true, false) => {
                let pressed = self.ctrl_down.take()?;
                if at.wrapping_sub(pressed) > TAP_MAX_MS {
                    self.last_tap = None;
                    return None;
                }
                if self.last_tap.take().is_some() {
                    return Some(Output::Show);
                }
                self.last_tap = Some(at);
                None
            }
            // Any other key (or the other Ctrl) in between: a shortcut, not a tap.
            (false, true) => {
                self.reset_taps();
                None
            }
            (false, false) => None,
        }
    }

    /// Adds a point; true when the recent movement is a shake.
    fn shake(&mut self, x: i32, y: i32, at: u32) -> bool {
        if let Some(&(lx, ly, _)) = self.points.back()
            && (x - lx).abs() < SHAKE_MIN_STEP_PX
            && (y - ly).abs() < SHAKE_MIN_STEP_PX
        {
            return false;
        }
        self.points.push_back((x, y, at));
        while self
            .points
            .front()
            .is_some_and(|&(_, _, t)| at.wrapping_sub(t) > SHAKE_WINDOW_MS)
            || self.points.len() > SHAKE_MAX_POINTS
        {
            self.points.pop_front();
        }
        let mut path = 0.0f64;
        let mut turns_x = Turns::default();
        let mut turns_y = Turns::default();
        for (a, b) in self.points.iter().zip(self.points.iter().skip(1)) {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            path += f64::from(dx).hypot(f64::from(dy));
            turns_x.step(dx);
            turns_y.step(dy);
        }
        let shaken = path >= f64::from(self.shake_distance)
            && turns_x.count.max(turns_y.count) >= SHAKE_MIN_TURNS;
        if shaken {
            self.points.clear();
        }
        shaken
    }
}

/// Counts changes of direction along one axis, ignoring jitter.
#[derive(Default)]
struct Turns {
    /// +1 or −1 once moving.
    dir: i32,
    /// Length of the current stroke.
    stroke: i32,
    count: u32,
}

impl Turns {
    fn step(&mut self, d: i32) {
        if d == 0 {
            return;
        }
        let dir = d.signum();
        if dir == self.dir {
            self.stroke += d.abs();
            return;
        }
        if self.dir != 0 && self.stroke >= SHAKE_MIN_STROKE_PX {
            self.count += 1;
        }
        self.dir = dir;
        self.stroke = d.abs();
    }
}

/// The ring on the tile previews: where the pointer is, and how visible the ring is.
///
/// It stays until a key or click dismisses it. Once the pointer moves, it fades on its
/// own shortly after the pointer stops (moving again brings it back while it fades).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    /// Pointer position, desktop pixels.
    pub pos: (i32, i32),
    shown: Instant,
    last_move: Option<Instant>,
    dismissed: Option<Instant>,
}

/// How long the ring takes to grow in.
const RING_IN: Duration = Duration::from_millis(220);
/// After the pointer stops, the ring waits this long before fading.
const RING_IDLE: Duration = Duration::from_millis(700);
const RING_FADE: Duration = Duration::from_millis(400);
/// Fade after a key or click.
const RING_DISMISS: Duration = Duration::from_millis(150);

impl Ring {
    /// A ring at `pos` (desktop pixels), shown at `now`.
    pub fn new(pos: (i32, i32), now: Instant) -> Self {
        Self {
            pos,
            shown: now,
            last_move: None,
            dismissed: None,
        }
    }

    /// The pointer's position this frame.
    pub fn track(&mut self, pos: (i32, i32), now: Instant) {
        if pos != self.pos && self.dismissed.is_none() {
            self.pos = pos;
            self.last_move = Some(now);
        }
    }

    /// Starts the quick fade after a key or click.
    pub fn dismiss(&mut self, now: Instant) {
        self.dismissed.get_or_insert(now);
    }

    /// Opacity, 0 to 1.
    pub fn alpha(&self, now: Instant) -> f32 {
        let gone = |since: Instant, d: Duration| {
            1.0 - (now.saturating_duration_since(since).as_secs_f32() / d.as_secs_f32()).min(1.0)
        };
        let idle = self
            .last_move
            .map_or(1.0, |m| gone(m + RING_IDLE, RING_FADE));
        let dismissed = self.dismissed.map_or(1.0, |d| gone(d, RING_DISMISS));
        idle.min(dismissed)
    }

    /// Size factor while growing in: from 2.5× down to 1×.
    pub fn scale(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.shown).as_secs_f32() / RING_IN.as_secs_f32())
            .min(1.0);
        let ease = 1.0 - (1.0 - t).powi(3);
        2.5 - 1.5 * ease
    }

    /// Fully faded: the app drops it.
    pub fn done(&self, now: Instant) -> bool {
        self.alpha(now) <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ctrl: Option<Ctrl>, down: bool, at: u32) -> Input {
        Input::Key { ctrl, down, at }
    }

    /// Feeds a sequence and returns every output.
    fn run(d: &mut Detector, inputs: &[Input], showing: bool) -> Vec<Output> {
        inputs.iter().filter_map(|&i| d.feed(i, showing)).collect()
    }

    fn tap(ctrl: Ctrl, at: u32) -> [Input; 2] {
        [key(Some(ctrl), true, at), key(Some(ctrl), false, at + 80)]
    }

    #[test]
    fn ctrl_and_shake_work_together() {
        let mut d = Detector::new(FindMouseCtrl::Left, true, 1200);
        assert!(d.needs_moves());
        // Double tap.
        let key = |ctrl, down, at| Input::Key { ctrl, down, at };
        assert_eq!(d.feed(key(Some(Ctrl::Left), true, 0), false), None);
        assert_eq!(d.feed(key(Some(Ctrl::Left), false, 50), false), None);
        assert_eq!(d.feed(key(Some(Ctrl::Left), true, 150), false), None);
        assert_eq!(
            d.feed(key(Some(Ctrl::Left), false, 200), false),
            Some(Output::Show)
        );
        // And a shake, from the same detector.
        let mut shown = false;
        for i in 0..40u32 {
            let x = if i % 2 == 0 { 0 } else { 300 };
            shown |= d.feed(
                Input::Move {
                    x,
                    y: 0,
                    at: 1000 + i * 15,
                },
                false,
            ) == Some(Output::Show);
        }
        assert!(shown, "shaking shows the ring with a Ctrl trigger on too");
        // Ctrl off, shake off: nothing shows it.
        let mut none = Detector::new(FindMouseCtrl::Off, false, 1200);
        assert!(!none.needs_moves());
        assert_eq!(none.feed(key(Some(Ctrl::Left), true, 0), false), None);
        assert_eq!(none.feed(key(Some(Ctrl::Left), false, 50), false), None);
        assert_eq!(none.feed(key(Some(Ctrl::Left), true, 150), false), None);
        assert_eq!(none.feed(key(Some(Ctrl::Left), false, 200), false), None);
    }

    #[test]
    fn left_ctrl_twice_shows() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let [a, b] = tap(Ctrl::Left, 1000);
        let [c, e] = tap(Ctrl::Left, 1250);
        assert_eq!(run(&mut d, &[a, b, c, e], false), vec![Output::Show]);
    }

    #[test]
    fn right_ctrl_only_when_chosen() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let taps: Vec<Input> = [tap(Ctrl::Right, 0), tap(Ctrl::Right, 200)].concat();
        assert!(run(&mut d, &taps, false).is_empty());
        let mut d = Detector::new(FindMouseCtrl::Right, false, 1200);
        assert_eq!(run(&mut d, &taps, false), vec![Output::Show]);
    }

    #[test]
    fn slow_taps_held_ctrl_and_shortcuts_dont_show() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        // Too far apart.
        let slow: Vec<Input> = [tap(Ctrl::Left, 0), tap(Ctrl::Left, 900)].concat();
        assert!(run(&mut d, &slow, false).is_empty());
        // Held, with key repeat, then a tap.
        let held = [
            key(Some(Ctrl::Left), true, 2000),
            key(Some(Ctrl::Left), true, 2030),
            key(Some(Ctrl::Left), true, 2060),
            key(Some(Ctrl::Left), false, 2600),
        ];
        assert!(run(&mut d, &held, false).is_empty());
        let one = tap(Ctrl::Left, 2700);
        assert!(
            run(&mut d, &one, false).is_empty(),
            "a long press isn't a tap"
        );
        // Ctrl+C then Ctrl+V.
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let copy_paste = [
            key(Some(Ctrl::Left), true, 0),
            key(None, true, 30),
            key(None, false, 60),
            key(Some(Ctrl::Left), false, 90),
            key(Some(Ctrl::Left), true, 200),
            key(None, true, 230),
            key(None, false, 260),
            key(Some(Ctrl::Left), false, 290),
        ];
        assert!(run(&mut d, &copy_paste, false).is_empty());
        // A tap, a click, a tap.
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let mut clicked = tap(Ctrl::Left, 0).to_vec();
        clicked.push(Input::Button { at: 120 });
        clicked.extend(tap(Ctrl::Left, 200));
        assert!(run(&mut d, &clicked, false).is_empty());
    }

    #[test]
    fn three_taps_show_once() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let taps: Vec<Input> = [
            tap(Ctrl::Left, 0),
            tap(Ctrl::Left, 200),
            tap(Ctrl::Left, 400),
        ]
        .concat();
        assert_eq!(run(&mut d, &taps, false), vec![Output::Show]);
    }

    #[test]
    fn tick_count_wrapping() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let start = u32::MAX - 100;
        let taps = [
            key(Some(Ctrl::Left), true, start),
            key(Some(Ctrl::Left), false, start.wrapping_add(60)),
            key(Some(Ctrl::Left), true, start.wrapping_add(200)),
            key(Some(Ctrl::Left), false, start.wrapping_add(260)),
        ];
        assert_eq!(run(&mut d, &taps, false), vec![Output::Show]);
    }

    #[test]
    fn any_key_or_click_dismisses() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        assert_eq!(d.feed(key(None, true, 0), true), Some(Output::Dismiss));
        assert_eq!(d.feed(key(None, false, 10), true), None);
        assert_eq!(
            d.feed(key(Some(Ctrl::Left), true, 20), true),
            Some(Output::Dismiss)
        );
        assert_eq!(
            d.feed(Input::Button { at: 30 }, true),
            Some(Output::Dismiss)
        );
        assert_eq!(d.feed(Input::Move { x: 5, y: 5, at: 40 }, true), None);
    }

    /// Back and forth along x: `strokes` strokes of `len` px, one point every 10 ms.
    fn shake(strokes: u32, len: i32, start: u32) -> Vec<Input> {
        let mut out = Vec::new();
        let (mut x, mut at) = (500, start);
        for s in 0..strokes {
            let dir = if s % 2 == 0 { 1 } else { -1 };
            for _ in 0..len / 20 {
                x += 20 * dir;
                at += 10;
                out.push(Input::Move { x, y: 300, at });
            }
        }
        out
    }

    #[test]
    fn a_shake_shows() {
        let mut d = Detector::new(FindMouseCtrl::Off, true, 1200);
        // 5 strokes of 300 px = 1500 px with 4 turns, in 0.75 s.
        assert_eq!(run(&mut d, &shake(5, 300, 0), false), vec![Output::Show]);
    }

    #[test]
    fn a_short_shake_or_a_fast_straight_move_doesnt() {
        let mut d = Detector::new(FindMouseCtrl::Off, true, 1200);
        // 3 strokes of 150 px: below the distance.
        assert!(run(&mut d, &shake(3, 150, 0), false).is_empty());
        // 2000 px in one direction: no turns.
        let mut d = Detector::new(FindMouseCtrl::Off, true, 1200);
        assert!(run(&mut d, &shake(1, 2000, 5000), false).is_empty());
        // The distance setting is the sensitivity: the same shake passes a lower one.
        let mut d = Detector::new(FindMouseCtrl::Off, true, 600);
        assert_eq!(run(&mut d, &shake(4, 200, 9000), false), vec![Output::Show]);
    }

    #[test]
    fn a_slow_shake_doesnt() {
        // The same strokes, one point every 100 ms: spread over 7.5 s.
        let mut d = Detector::new(FindMouseCtrl::Off, true, 1200);
        let slow: Vec<Input> = shake(5, 300, 0)
            .into_iter()
            .map(|i| match i {
                Input::Move { x, y, at } => Input::Move { x, y, at: at * 10 },
                other => other,
            })
            .collect();
        assert!(run(&mut d, &slow, false).is_empty());
    }

    #[test]
    fn ctrl_taps_dont_count_when_shake_is_chosen() {
        let mut d = Detector::new(FindMouseCtrl::Off, true, 1200);
        let taps: Vec<Input> = [tap(Ctrl::Left, 0), tap(Ctrl::Left, 200)].concat();
        assert!(run(&mut d, &taps, false).is_empty());
        assert!(d.needs_moves());
        assert!(!Detector::new(FindMouseCtrl::Left, false, 1200).needs_moves());
    }

    #[test]
    fn ring_stays_until_dismissed_when_still() {
        let t0 = Instant::now();
        let mut r = Ring::new((10, 10), t0);
        assert!(r.scale(t0) > 2.0);
        let later = t0 + Duration::from_secs(30);
        r.track((10, 10), later);
        assert_eq!(r.alpha(later), 1.0);
        assert_eq!(r.scale(later), 1.0);
        r.dismiss(later);
        assert!(!r.done(later));
        assert!(r.done(later + Duration::from_millis(200)));
    }

    #[test]
    fn ring_fades_after_the_pointer_stops() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut r = Ring::new((0, 0), t0);
        r.track((50, 0), ms(100));
        assert_eq!(r.pos, (50, 0));
        assert_eq!(r.alpha(ms(700)), 1.0, "still within the idle wait");
        assert!(r.alpha(ms(1000)) < 1.0, "fading");
        // Moving again while it fades brings it back.
        r.track((60, 0), ms(1000));
        assert_eq!(r.alpha(ms(1000)), 1.0);
        assert!(r.done(ms(1000 + 700 + 400)));
    }

    #[test]
    fn a_tap_is_pending_while_held_and_until_the_gap_ends() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        assert!(!d.tap_pending(0));
        d.feed(key(Some(Ctrl::Left), true, 100), false);
        assert!(d.tap_pending(150), "held");
        d.feed(key(Some(Ctrl::Left), false, 180), false);
        assert!(d.tap_pending(400), "waiting for the second tap");
        assert!(!d.tap_pending(700), "gap over");
        // Ctrl+click (the click seen because a tap was pending) is not a tap.
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let ctrl_click = [
            key(Some(Ctrl::Left), true, 0),
            Input::Button { at: 50 },
            key(Some(Ctrl::Left), false, 120),
            key(Some(Ctrl::Left), true, 250),
            Input::Button { at: 300 },
            key(Some(Ctrl::Left), false, 350),
        ];
        assert!(run(&mut d, &ctrl_click, false).is_empty());
    }

    #[test]
    fn ctrl_twice_while_showing_shows_a_fresh_ring() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        // The hooks flip `showing` on each decision; mirror that here.
        let mut showing = true;
        let mut out = Vec::new();
        for i in [tap(Ctrl::Left, 0), tap(Ctrl::Left, 200)].concat() {
            if let Some(o) = d.feed(i, showing) {
                showing = o == Output::Show;
                out.push(o);
            }
        }
        assert_eq!(out, vec![Output::Dismiss, Output::Show]);
    }

    #[test]
    fn a_long_held_ctrl_stops_being_a_pending_tap() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        d.feed(key(Some(Ctrl::Left), true, 0), false);
        assert!(d.tap_pending(100));
        assert!(!d.tap_pending(2000), "key-up never came");
    }

    #[test]
    fn a_lost_key_up_doesnt_eat_the_next_double_tap() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        // Pressed, then the release went to the secure desktop.
        d.feed(key(Some(Ctrl::Left), true, 0), false);
        let later: Vec<Input> = [tap(Ctrl::Left, 30_000), tap(Ctrl::Left, 30_200)].concat();
        assert_eq!(run(&mut d, &later, false), vec![Output::Show]);
    }

    #[test]
    fn holding_ctrl_to_dismiss_then_one_tap_doesnt_show() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let mut showing = true;
        let mut out = Vec::new();
        let inputs = [
            key(Some(Ctrl::Left), true, 0),
            key(Some(Ctrl::Left), true, 500),
            key(Some(Ctrl::Left), true, 530),
            key(Some(Ctrl::Left), false, 600),
            key(Some(Ctrl::Left), true, 800),
            key(Some(Ctrl::Left), false, 850),
        ];
        for i in inputs {
            if let Some(o) = d.feed(i, showing) {
                showing = o == Output::Show;
                out.push(o);
            }
        }
        assert_eq!(out, vec![Output::Dismiss], "a hold isn't a tap");
    }

    #[test]
    fn a_held_ctrl_click_then_one_tap_doesnt_show() {
        let mut d = Detector::new(FindMouseCtrl::Left, false, 1200);
        let inputs = [
            key(Some(Ctrl::Left), true, 0),
            Input::Button { at: 100 },
            key(Some(Ctrl::Left), true, 500),
            key(Some(Ctrl::Left), true, 530),
            key(Some(Ctrl::Left), false, 600),
            key(Some(Ctrl::Left), true, 800),
            key(Some(Ctrl::Left), false, 850),
        ];
        assert!(run(&mut d, &inputs, false).is_empty());
    }
}
