//! What each screen shows on top of its desktop, and which screens the audience sees.
//!
//! A clock or countdown, a mask, a test pattern, a blackout,
//! and `seraphim.show.toml`, which brings it all back after a restart.
//!
//! Layers, bottom to top: media (or black under a clock), clock, mask. A test pattern
//! covers them all while it's on; a blackout covers everything. Pure: the time comes in
//! as an argument, and rendering is to BGRA pixels or rectangles, so it's tested here and
//! drawn by `seraphim-win` on the screen and by the app on the tiles.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::{IRect, Rotation};
use crate::patterns::Pattern;
use crate::virtuals::{TurnedBy, VirtualScreen};

/// `seraphim.show.toml`'s format version.
pub const SCHEMA_VERSION: u32 = 1;

/// The longest countdown: 99:59:59, all the digits show.
pub const MAX_COUNTDOWN_SECS: i64 = 100 * 3600 - 1;

/// When a countdown turns orange, by its length: (up to this many seconds
/// long, this many seconds left). Longer ones warn at [`LONG_WARN_SECS`].
pub const WARN_STEPS: [(i64, i64); 3] = [(60, 30), (2 * 60, 60), (10 * 60, 2 * 60)];
/// Orange from five minutes left, for countdowns over ten minutes.
pub const LONG_WARN_SECS: i64 = 5 * 60;

/// [`ClockMode::DEFAULT_COUNTDOWN`]'s length, seconds.
pub const DEFAULT_COUNTDOWN_SECS: i64 = 15 * 60;

/// What the clock layer counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClockMode {
    /// The time of day, 24-hour.
    Clock,
    /// Down from this many seconds.
    Minutes { secs: i64 },
    /// Down to this time of day (minutes after midnight, 0–1440; 1440 is 24:00).
    Until { minute_of_day: u32 },
    /// Up from 0:00: a stopwatch, started, paused and reset as a countdown is.
    Stopwatch,
}

impl ClockMode {
    /// The countdown Start makes with no timer set, and Timer's after the Clock until
    /// one has been used: a quarter hour, a common break.
    pub const DEFAULT_COUNTDOWN: Self = Self::Minutes {
        secs: DEFAULT_COUNTDOWN_SECS,
    };

    /// A countdown: it has a zero, a warning, Heads Up and Time's Up.
    pub fn counts_down(self) -> bool {
        matches!(self, ClockMode::Minutes { .. } | ClockMode::Until { .. })
    }
}

/// A display number as a monochrome keycap, digit by digit (`1` → `1︎⃣`), for window
/// titles: the digit, the text-presentation selector and the enclosing keycap.
pub fn keycap(n: u32) -> String {
    n.to_string()
        .chars()
        .flat_map(|c| [c, '\u{FE0E}', '\u{20E3}'])
        .collect()
}

/// The main window's title: the longest overtime on any screen first (`+2:14 · Seraphim`),
/// so it shows in the taskbar with Seraphim minimized.
pub fn main_title(app_name: &str, longest_overtime: Option<i64>) -> String {
    match longest_overtime {
        Some(secs) => format!("+{} · {app_name}", lap_text(secs)),
        None => app_name.to_owned(),
    }
}

/// A lap's length as shown: `m:ss`, or `h:mm:ss` from an hour.
pub fn lap_text(secs: i64) -> String {
    let s = secs.max(0);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The most digits a typed countdown takes: four make a time of day.
pub const TYPED_DIGITS: usize = 4;

/// A countdown typed as digits.
///
/// One to three are minutes (`15` → 15:00), four are a 24-hour time to count down to
/// (`1830` → until 18:30; `2400` is midnight); `18:30` works too. `0` counts up from 0:00
/// (a stopwatch). A length with seconds takes `m` and `s`: `7m30` (or `7m30s`), `90s`,
/// `45m`. `None` for anything else.
pub fn parse_typed(s: &str) -> Option<ClockMode> {
    let s = s.trim();
    if s.contains(['m', 's', 'M', 'S']) {
        return parse_length(&s.to_ascii_lowercase()).map(|secs| ClockMode::Minutes { secs });
    }
    // With a colon it's always a time: `9:30`, `18:30`.
    if let Some((h, m)) = s.split_once(':') {
        let all_digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
        if !all_digits(h) || m.len() != 2 || !all_digits(m) || h.len() > 2 {
            return None;
        }
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        return (h <= 24 && m < 60 && h * 60 + m <= 24 * 60).then_some(ClockMode::Until {
            minute_of_day: h * 60 + m,
        });
    }
    let digits = s;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: u32 = digits.parse().ok()?;
    if n == 0 && digits.len() == 1 {
        return Some(ClockMode::Stopwatch);
    }
    match digits.len() {
        1..=3 if n > 0 => Some(ClockMode::Minutes {
            secs: i64::from(n) * 60,
        }),
        TYPED_DIGITS => {
            let (h, m) = (n / 100, n % 100);
            (h <= 24 && m < 60 && h * 60 + m <= 24 * 60).then_some(ClockMode::Until {
                minute_of_day: h * 60 + m,
            })
        }
        _ => None,
    }
}

/// A length typed with units: `7m30`, `7m30s`, `7m`, `90s`. Minutes up to three digits,
/// seconds after minutes up to 59; more than zero and no longer than a countdown can be.
fn parse_length(s: &str) -> Option<i64> {
    let number = |t: &str, most: usize| -> Option<i64> {
        (!t.is_empty() && t.len() <= most && t.chars().all(|c| c.is_ascii_digit()))
            .then(|| t.parse().ok())
            .flatten()
    };
    let secs = match s.split_once('m') {
        Some((m, rest)) => {
            let m = number(m, 3)?;
            // `7m`, `7m30` or `7m30s`; not `7ms`.
            let sec = match rest {
                "" => 0,
                r => number(r.strip_suffix('s').unwrap_or(r), 2)?,
            };
            if sec >= 60 {
                return None;
            }
            m * 60 + sec
        }
        None => number(s.strip_suffix('s')?, 5)?,
    };
    (secs > 0 && secs <= MAX_COUNTDOWN_SECS).then_some(secs)
}

/// How late, in seconds, a bell may still ring: a later one would only confuse.
pub const BELL_LATE_SECS: i64 = 3;

/// What a countdown reached since the last tick ([`Clock::cues`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cues {
    /// Turned orange: the Heads Up bell.
    pub heads_up: bool,
    /// Reached zero in time to ring the three bells.
    pub bells: bool,
    /// Reached zero (the fade to black, if asked for, whenever it's seen).
    pub zero: bool,
}

/// When an output window draws its next frame by itself.
///
/// At the clock's next second (`to_second`) when it shows a clock, at a moving picture's
/// next frame (`picture`) when it shows one, whichever is sooner; never under a pattern,
/// which covers both.
pub fn next_frame_in(
    picture: Option<std::time::Duration>,
    shows_clock: bool,
    under_pattern: bool,
    to_second: std::time::Duration,
) -> Option<std::time::Duration> {
    if under_pattern {
        return None;
    }
    let tick = shows_clock.then_some(to_second);
    match (picture, tick) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// How long until the next whole second, `subsec_ms` into this one, and a little after
/// it, so a clock drawn then shows the new second.
pub fn to_next_second(subsec_ms: u32) -> std::time::Duration {
    const AFTER_MS: u64 = 15;
    std::time::Duration::from_millis(1000 - u64::from(subsec_ms.min(999)) + AFTER_MS)
}

/// The time, as the clock needs it: Unix seconds (for counting) and the local time of
/// day (for the clock and "until"), both from the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub unix: i64,
    /// Seconds since local midnight.
    pub local_secs: u32,
}

/// A clock or countdown on a screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    pub mode: ClockMode,
    /// When the countdown reaches zero (Unix seconds); unset for the clock, or before
    /// Start.
    pub ends_at: Option<i64>,
    /// How long the countdown was when started, for the warning threshold and its format.
    pub total_secs: i64,
    /// Paused at this moment (Unix seconds); the countdown resumes from where it was.
    pub paused_at: Option<i64>,
    /// Settings' Timer Warning, seconds before zero ([`Show::set_warning`]); none for the
    /// automatic one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warn_secs: Option<i64>,
    /// A stopwatch's laps, in order: each one's length, seconds ([`Clock::lap`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub laps: Vec<i64>,
}

/// How the clock layer's digits are coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Normal,
    /// Near the end: orange.
    Warning,
    /// Past zero: red, counting up.
    Over,
    /// A started countdown, paused: yellow.
    Paused,
}

/// What the clock layer shows now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    /// Digits and colons only (`12:05`, `4:59`, `1:02:03`); the sign is apart.
    pub digits: String,
    /// The `+` of overtime, drawn hanging left of the digits.
    pub plus: bool,
    pub band: Band,
    /// The clock's colon blinks with the seconds; a countdown's always shows.
    pub colon: bool,
    /// A started countdown that's paused (PAUSED shows as its message).
    pub paused: bool,
    /// Its warning has come: orange, or past zero.
    pub warned: bool,
    /// A stopwatch's laps, newest first (`1:53`), shown above its count.
    pub laps: Vec<String>,
}

impl Clock {
    /// A clock or countdown, not started (a countdown shows its full length until Start).
    pub fn new(mode: ClockMode) -> Self {
        Self {
            mode,
            ends_at: None,
            total_secs: 0,
            paused_at: None,
            warn_secs: None,
            laps: Vec::new(),
        }
    }

    /// How long before zero a countdown of `total` seconds turns orange: as set, unless
    /// it's no longer than that and would start orange, else by its length
    /// ([`WARN_STEPS`]).
    fn warns_at(&self, total: i64) -> i64 {
        self.warn_secs
            .filter(|w| *w < total)
            .unwrap_or_else(|| warn_secs(total))
    }

    /// Starts (or restarts) a countdown from `now`; the clock just runs.
    pub fn start(&mut self, now: Now) {
        self.paused_at = None;
        let length = match self.mode {
            ClockMode::Clock => {
                self.ends_at = None;
                return;
            }
            // A stopwatch keeps when it started where a countdown keeps its end.
            ClockMode::Stopwatch => {
                self.total_secs = 0;
                self.ends_at = Some(now.unix);
                return;
            }
            ClockMode::Minutes { secs } => secs.clamp(0, MAX_COUNTDOWN_SECS),
            ClockMode::Until { minute_of_day } => {
                let target = i64::from(minute_of_day.min(24 * 60)) * 60;
                let mut d = target - i64::from(now.local_secs);
                if d <= 0 {
                    // Already past today: tomorrow's.
                    d += 24 * 3600;
                }
                d
            }
        };
        self.total_secs = length;
        self.ends_at = Some(now.unix + length);
    }

    /// Pauses a running countdown, or resumes a paused one where it was.
    pub fn toggle_pause(&mut self, now: Now) {
        match (self.paused_at, self.ends_at) {
            (Some(p), Some(end)) => {
                self.ends_at = Some(end + (now.unix - p).max(0));
                self.paused_at = None;
            }
            (None, Some(_)) => self.paused_at = Some(now.unix),
            (_, None) => self.start(now),
        }
    }

    /// Adds `secs` (or takes them off, when negative) to a countdown: to its length
    /// before Start, to what's left once started. Never below a minute before Start, nor
    /// past zero while counting. The clock and a stopwatch don't change.
    pub fn adjust(&mut self, secs: i64, now: Now) {
        match (&mut self.mode, self.ends_at) {
            (ClockMode::Clock | ClockMode::Stopwatch, _) => {}
            (ClockMode::Minutes { secs: len }, None) => {
                *len = len.saturating_add(secs).clamp(60, MAX_COUNTDOWN_SECS);
            }
            (ClockMode::Until { minute_of_day }, None) => {
                // Round the clock: past midnight comes 00:10, not 00:09. 24:00 stays itself
                // (it's midnight at the end of today, which is what was asked).
                let m = i64::from(*minute_of_day) + (secs / 60).rem_euclid(24 * 60);
                *minute_of_day = if m == 24 * 60 {
                    24 * 60
                } else {
                    m.rem_euclid(24 * 60) as u32
                };
            }
            (_, Some(end)) => {
                let at = self.paused_at.unwrap_or(now.unix);
                let left = end - at;
                // Taking time off stops at zero; adding to an overrun counts from zero.
                let new_left = left
                    .max(0)
                    .saturating_add(secs)
                    .clamp(0, MAX_COUNTDOWN_SECS);
                self.ends_at = Some(at + new_left);
                self.total_secs = self
                    .total_secs
                    .saturating_add(secs)
                    .clamp(new_left, MAX_COUNTDOWN_SECS);
            }
        }
    }

    /// Whether `secs` can be taken off: the countdown shows more than that. Off for a
    /// minute at 1:00 or less, five at 5:00 or less, and in overtime; a countdown to a
    /// time of day not started moves round the clock, so always; the clock and a
    /// stopwatch never.
    pub fn can_take_off(&self, secs: i64, now: Now) -> bool {
        match (self.mode, self.ends_at) {
            (ClockMode::Clock | ClockMode::Stopwatch, _) => false,
            (ClockMode::Minutes { secs: len }, None) => len > secs,
            (ClockMode::Until { .. }, None) => true,
            (_, Some(_)) => self.left(now).is_some_and(|l| l > secs),
        }
    }

    /// Back to the full length, stopped.
    pub fn reset(&mut self) {
        self.ends_at = None;
        self.paused_at = None;
        self.laps.clear();
    }

    /// A running stopwatch's time since it started, seconds; `None` for anything else.
    fn elapsed(&self, now: Now) -> Option<i64> {
        if self.mode != ClockMode::Stopwatch {
            return None;
        }
        let start = self.ends_at?;
        Some((self.paused_at.unwrap_or(now.unix) - start).max(0))
    }

    /// A stopwatch's lap: the time since the last one (or since Start) is kept, newest
    /// last. Nothing for a stopwatch not started, or anything else.
    pub fn lap(&mut self, now: Now) {
        if let Some(up) = self.elapsed(now) {
            let before: i64 = self.laps.iter().sum();
            self.laps.push((up - before).max(0));
        }
    }

    /// Whether a countdown is counting now (started and not paused).
    pub fn running(&self) -> bool {
        self.ends_at.is_some() && self.paused_at.is_none()
    }

    /// Whether a running countdown's zero is still to come: its bells may ring.
    ///
    /// `now` is Unix seconds.
    pub fn zero_ahead(&self, now: i64) -> bool {
        self.running() && self.mode.counts_down() && self.ends_at.is_some_and(|end| now < end)
    }

    /// Whether a running countdown reached zero after `from` and by `to`.
    ///
    /// Both are Unix seconds: the moment to ring its bells, seen once.
    pub fn reached_zero(&self, from: i64, to: i64) -> bool {
        self.running()
            && self.mode.counts_down()
            && self.ends_at.is_some_and(|end| from < end && end <= to)
    }

    /// Whether a running countdown turned to its warning (orange) after `from` and by `to`.
    ///
    /// Both are Unix seconds; not for one started already inside its warning.
    pub fn reached_warning(&self, from: i64, to: i64) -> bool {
        let warn = self.warns_at(self.total_secs);
        self.running()
            && self.mode.counts_down()
            && self.total_secs > warn
            && self
                .ends_at
                .is_some_and(|end| from < end - warn && end - warn <= to)
    }

    /// What a countdown reached between two ticks, `from` (the last) and `to` (now), both
    /// Unix seconds. A bell that would come more than [`BELL_LATE_SECS`] late (the ticks
    /// were held up) is left out; reaching zero still counts, for the fade.
    pub fn cues(&self, from: i64, to: i64) -> Cues {
        // `from` is exclusive: a cue at `to - BELL_LATE_SECS` is that late, and rings.
        let ring_from = from.max(to - BELL_LATE_SECS - 1);
        Cues {
            heads_up: self.reached_warning(ring_from, to),
            bells: self.reached_zero(ring_from, to),
            zero: self.reached_zero(from, to),
        }
    }

    /// How far a running countdown is past zero, seconds; `None` before zero, paused, or
    /// for anything but a countdown.
    pub fn overtime(&self, now: Now) -> Option<i64> {
        if !self.running() || !self.mode.counts_down() {
            return None;
        }
        self.left(now).map(|l| -l).filter(|&o| o > 0)
    }

    /// Seconds left (negative past zero), as of `now` or the pause.
    fn left(&self, now: Now) -> Option<i64> {
        let end = self.ends_at?;
        Some(end - self.paused_at.unwrap_or(now.unix))
    }

    /// What it shows at `now`.
    pub fn face(&self, now: Now) -> Face {
        match self.mode {
            ClockMode::Clock => {
                let s = now.local_secs % (24 * 3600);
                Face {
                    digits: format!("{:02}:{:02}", s / 3600, s / 60 % 60),
                    plus: false,
                    band: Band::Normal,
                    colon: s.is_multiple_of(2),
                    paused: false,
                    warned: false,
                    laps: Vec::new(),
                }
            }
            ClockMode::Stopwatch => {
                let at = self.paused_at.unwrap_or(now.unix);
                let up = self.ends_at.map_or(0, |start| (at - start).max(0));
                let paused = self.ends_at.is_some() && self.paused_at.is_some();
                let digits = if up >= 3600 {
                    format!("{}:{:02}:{:02}", up / 3600, up / 60 % 60, up % 60)
                } else {
                    format!("{:02}:{:02}", up / 60, up % 60)
                };
                Face {
                    digits,
                    plus: false,
                    band: if paused { Band::Paused } else { Band::Normal },
                    colon: true,
                    paused,
                    warned: false,
                    laps: self.laps.iter().rev().map(|l| lap_text(*l)).collect(),
                }
            }
            ClockMode::Minutes { .. } | ClockMode::Until { .. } => {
                let total = if self.ends_at.is_some() {
                    self.total_secs
                } else {
                    self.preview_length(now)
                };
                let left = self.left(now).unwrap_or(total);
                let long = total >= 3600;
                let warn_from = self.warns_at(total);
                let started = self.ends_at.is_some();
                // Stopped at 0:00 (Fade Out) isn't paused: it has ended.
                let paused = started && self.paused_at.is_some() && left > 0;
                let warned = started && left <= warn_from;
                let band = if left < 0 {
                    Band::Over
                } else if paused {
                    Band::Paused
                } else if warned {
                    Band::Warning
                } else {
                    Band::Normal
                };
                let shown = left.unsigned_abs();
                let digits = if long && left >= 0 {
                    format!("{}:{:02}:{:02}", shown / 3600, shown / 60 % 60, shown % 60)
                } else {
                    format!("{:02}:{:02}", shown / 60, shown % 60)
                };
                Face {
                    digits,
                    plus: left < 0,
                    band,
                    colon: true,
                    paused,
                    warned,
                    laps: Vec::new(),
                }
            }
        }
    }

    /// The length a countdown would have if started at `now` (shown before Start).
    fn preview_length(&self, now: Now) -> i64 {
        let mut c = self.clone();
        c.start(now);
        c.total_secs
    }
}

/// A mask: black bars that leave part of the screen showing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mask {
    /// The largest area of this shape, centred (16:9 on a 16:10 projector).
    Aspect { w: u16, h: u16 },
    /// Shares of the screen cut off at each edge, 0–0.45 each.
    Edges {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    },
}

/// The masks offered as presets: 16:9, 4:3, 2.39:1 (cinema), 1:1.
pub const MASK_PRESETS: [(u16, u16); 4] = [(16, 9), (4, 3), (239, 100), (1, 1)];

impl Mask {
    /// The part of a `w`×`h` screen left showing.
    pub fn visible(&self, w: u32, h: u32) -> IRect {
        let (w, h) = (w as i32, h as i32);
        match *self {
            Mask::Aspect { w: aw, h: ah } => {
                let (aw, ah) = (i64::from(aw.max(1)), i64::from(ah.max(1)));
                // As wide as fits, then as tall as fits.
                let mut vw = i64::from(w);
                let mut vh = vw * ah / aw;
                if vh > i64::from(h) {
                    vh = i64::from(h);
                    vw = vh * aw / ah;
                }
                let (vw, vh) = (vw as i32, vh as i32);
                IRect::new((w - vw) / 2, (h - vh) / 2, vw, vh)
            }
            Mask::Edges {
                left,
                top,
                right,
                bottom,
            } => {
                let c = |v: f32| v.clamp(0.0, 0.45);
                let l = (c(left) * w as f32).round() as i32;
                let t = (c(top) * h as f32).round() as i32;
                let r = (c(right) * w as f32).round() as i32;
                let b = (c(bottom) * h as f32).round() as i32;
                IRect::new(l, t, (w - l - r).max(1), (h - t - b).max(1))
            }
        }
    }

    /// Whether it blacks out anything on a `w`×`h` screen (a mask of the screen's own
    /// shape doesn't): bars thinner than two pixels are rounding, not a mask.
    pub fn has_effect(&self, w: u32, h: u32) -> bool {
        self.bars(w, h).iter().any(|r| r.w > 1 && r.h > 1)
    }

    /// The black bars around [`Mask::visible`], as rectangles.
    pub fn bars(&self, w: u32, h: u32) -> Vec<IRect> {
        let v = self.visible(w, h);
        let (w, h) = (w as i32, h as i32);
        [
            IRect::new(0, 0, w, v.y),
            IRect::new(0, v.bottom(), w, h - v.bottom()),
            IRect::new(0, v.y, v.x, v.h),
            IRect::new(v.right(), v.y, w - v.right(), v.h),
        ]
        .into_iter()
        .filter(|r| r.w > 0 && r.h > 0)
        .collect()
    }
}

/// A shape typed for a custom mask: `"1.85:1"`, `"21:9"`, `"4/3"`, `"5x4"` or `"2.39"`
/// (to 1), as whole numbers in lowest terms; `None` for anything else.
pub fn parse_aspect(s: &str) -> Option<(u16, u16)> {
    let s = s.trim();
    let (a, b) = match s.split_once([':', '/', 'x', 'X', '×']) {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (s, "1"),
    };
    // Hundredths, so 1.85 and 2.39 stay exact; a side that rounds to none is no shape.
    let hundredths = |v: &str| -> Option<u64> {
        let f: f64 = v.parse().ok()?;
        (f.is_finite() && f > 0.0 && f <= 1000.0)
            .then(|| (f * 100.0).round() as u64)
            .filter(|h| *h > 0)
    };
    let (mut w, mut h) = (hundredths(a)?, hundredths(b)?);
    let (mut x, mut y) = (w, h);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    w /= x;
    h /= x;
    // A shape between 1:10 and 10:1 is a screen's; past that it's a typo.
    let ratio = w as f64 / h as f64;
    if !(0.1..=10.0).contains(&ratio) {
        return None;
    }
    Some((u16::try_from(w).ok()?, u16::try_from(h).ok()?))
}

/// How long before zero a countdown of `total` seconds turns orange ([`WARN_STEPS`]).
fn warn_secs(total: i64) -> i64 {
    WARN_STEPS
        .iter()
        .find(|(up_to, _)| total <= *up_to)
        .map_or(LONG_WARN_SECS, |(_, at)| *at)
}

/// A picture or video shown full screen (the Media section).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    /// Which picture or video, as the recent list names it (a full path, or a file name
    /// in `images\`); empty: the one picked in the Show panel. A section in Preview keeps
    /// the one on the screen while another is picked for what comes next. Personal:
    /// never in logs.
    pub path: String,
    pub fit: crate::settings::ImageFit,
    /// Video only: start over at the end.
    pub looping: bool,
    /// Video only: no sound.
    pub muted: bool,
    /// Video only: where it was, seconds, to resume after a pause or a restart.
    pub position_secs: f64,
    pub paused: bool,
    /// Its size, percent of its fitted size; 0 as read from a file without it
    /// ([`Self::saved_per_screen`]).
    #[serde(default)]
    pub scale_pct: u32,
    /// Moved from the centre, screen pixels.
    #[serde(default)]
    pub offset: (i32, i32),
    /// Turned clockwise, degrees.
    #[serde(default)]
    pub rotation_deg: u32,
    #[serde(default)]
    pub flip: crate::settings::MediaFlip,
    /// Video only: its volume, percent.
    #[serde(default = "full_pct")]
    pub volume_pct: u32,
    /// Video only: its subtitles.
    #[serde(default)]
    pub subtitles: crate::subtitles::Subtitles,
}

const fn full_pct() -> u32 {
    100
}

impl Media {
    /// The one picked in the Show panel, as it's set there.
    pub fn picked() -> Self {
        Self {
            path: String::new(),
            fit: crate::settings::ImageFit::default(),
            looping: true,
            muted: true,
            position_secs: 0.0,
            paused: false,
            scale_pct: full_pct(),
            offset: (0, 0),
            rotation_deg: 0,
            flip: crate::settings::MediaFlip::None,
            volume_pct: full_pct(),
            subtitles: crate::subtitles::Subtitles::Off,
        }
    }

    /// Whether it was saved as this screen's own, with how it lies: older files had one
    /// media for every screen, and only its name here.
    pub const fn saved_per_screen(&self) -> bool {
        self.scale_pct != 0
    }
}

/// Its path left out: a file's path is personal, and a screen's Debug can reach a log or
/// a crash report.
impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Media")
            .field("path", &if self.path.is_empty() { "" } else { "…" })
            .field("fit", &self.fit)
            .field("looping", &self.looping)
            .field("muted", &self.muted)
            .field("position_secs", &self.position_secs)
            .field("paused", &self.paused)
            .finish()
    }
}

/// Everything on one screen.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Screen {
    #[serde(default)]
    pub blackout: bool,
    /// A test pattern, by its name in [`Pattern::ALL`]; covers the layers below.
    #[serde(default, with = "pattern_name")]
    pub pattern: Option<Pattern>,
    #[serde(default)]
    pub media: Option<Media>,
    #[serde(default)]
    pub clock: Option<Clock>,
    /// A line of text, part of the Timer section: under the digits, or alone in the
    /// middle of the screen when there's no clock. Empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(default)]
    pub mask: Option<Mask>,
    /// The mask's bars are white instead of black.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mask_white: bool,
    /// Round the media (where the picture doesn't reach) is white instead of black.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub media_white: bool,
    /// The timer's ground is white instead of black (with no media under it); its white
    /// digits and message turn black on it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub timer_white: bool,
    /// The sections held on Stage: set up but not on the screen ([`Self::live`]).
    #[serde(default, rename = "preview", skip_serializing_if = "Staged::is_none")]
    pub staged: Staged,
    /// What the screen still shows for the sections in Preview, while their own fields
    /// above hold what waits to go Live ([`Self::to_preview`], [`Self::go_live`]).
    #[serde(default, skip_serializing_if = "OnAir::is_empty")]
    pub on_air: OnAir,
}

impl Screen {
    /// Every section as `from` has it, what waits in Preview too. The blackout stays its
    /// own.
    pub fn take_sections(&mut self, from: &Self) {
        let blackout = self.blackout;
        self.clone_from(from);
        self.blackout = blackout;
    }
}

/// What a screen shows for its sections held in Preview: switching a section to Preview
/// leaves the screen as it was, and Live replaces it with what was set up meanwhile.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OnAir {
    #[serde(default, with = "pattern_name")]
    pub pattern: Option<Pattern>,
    #[serde(default)]
    pub media: Option<Media>,
    #[serde(default)]
    pub clock: Option<Clock>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(default)]
    pub mask: Option<Mask>,
    /// The sections' whites as the screen shows them: what is set for Next may differ.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mask_white: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub media_white: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub timer_white: bool,
}

impl OnAir {
    /// Nothing on the screen for any section in Preview.
    pub fn is_empty(&self) -> bool {
        *self == OnAir::default()
    }

    /// The screen no longer shows section `s` (its white back to black).
    fn take_off(&mut self, s: Section) {
        match s {
            Section::Timer => {
                self.clock = None;
                self.message.clear();
                self.timer_white = false;
            }
            Section::Media => {
                self.media = None;
                self.media_white = false;
            }
            Section::Mask => {
                self.mask = None;
                self.mask_white = false;
            }
            Section::Pattern => self.pattern = None,
        }
    }

    /// Whether the screen shows something for section `s`.
    pub fn has(&self, s: Section) -> bool {
        match s {
            Section::Timer => self.clock.is_some() || !self.message.is_empty(),
            Section::Media => self.media.is_some(),
            Section::Mask => self.mask.is_some(),
            Section::Pattern => self.pattern.is_some(),
        }
    }
}

/// A section of a screen's layers, as the Show panel has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// The clock or countdown.
    Timer,
    /// A picture or video full screen.
    Media,
    /// The mask around a shape.
    Mask,
    /// A test pattern.
    Pattern,
}

impl Section {
    /// Its name in scripts and `seraphim.show.toml`: `timer`, `media`, `mask`, `pattern`.
    pub fn name(self) -> &'static str {
        match self {
            Section::Timer => "timer",
            Section::Media => "media",
            Section::Mask => "mask",
            Section::Pattern => "pattern",
        }
    }

    /// The section with this [`Self::name`].
    pub fn from_name(name: &str) -> Option<Section> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// Every section, in the panel's order.
    pub const ALL: [Section; 4] = [
        Section::Timer,
        Section::Media,
        Section::Mask,
        Section::Pattern,
    ];
}

/// Which of a screen's sections are on Stage (true) rather than Live.
///
/// A staged section keeps its settings and is edited as usual, but the screen doesn't show it until it's
/// put Live. New sections are Live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Staged {
    /// The timer is on Stage.
    #[serde(default)]
    pub timer: bool,
    /// The media is on Stage.
    #[serde(default)]
    pub media: bool,
    /// The mask is on Stage.
    #[serde(default)]
    pub mask: bool,
    /// The pattern is on Stage.
    #[serde(default)]
    pub pattern: bool,
}

impl Staged {
    /// Nothing on Stage: every section Live.
    pub fn is_none(&self) -> bool {
        *self == Staged::default()
    }

    /// Whether section `s` is on Stage.
    pub fn get(&self, s: Section) -> bool {
        match s {
            Section::Timer => self.timer,
            Section::Media => self.media,
            Section::Mask => self.mask,
            Section::Pattern => self.pattern,
        }
    }

    /// Holds section `s` on Stage (true) or puts it Live.
    pub fn set(&mut self, s: Section, staged: bool) {
        match s {
            Section::Timer => self.timer = staged,
            Section::Media => self.media = staged,
            Section::Mask => self.mask = staged,
            Section::Pattern => self.pattern = staged,
        }
    }

    /// Every section on Stage, or every one Live.
    pub fn all(staged: bool) -> Staged {
        Staged {
            timer: staged,
            media: staged,
            mask: staged,
            pattern: staged,
        }
    }
}

impl Screen {
    /// What the screen shows: its Live sections, and for those in Preview what was on
    /// the screen when they went to Preview ([`OnAir`]).
    pub fn live(&self) -> Screen {
        let st = self.staged;
        let air = &self.on_air;
        Screen {
            blackout: self.blackout,
            pattern: if st.pattern {
                air.pattern
            } else {
                self.pattern
            },
            media: if st.media {
                air.media.clone()
            } else {
                self.media.clone()
            },
            clock: if st.timer {
                air.clock.clone()
            } else {
                self.clock.clone()
            },
            message: if st.timer {
                air.message.clone()
            } else {
                self.message.clone()
            },
            mask: if st.mask { air.mask } else { self.mask },
            // Each white as the screen shows it: one set for Next waits with its section.
            mask_white: if st.mask {
                air.mask_white
            } else {
                self.mask_white
            },
            media_white: if st.media {
                air.media_white
            } else {
                self.media_white
            },
            timer_white: if st.timer {
                air.timer_white
            } else {
                self.timer_white
            },
            staged: Staged::default(),
            on_air: OnAir::default(),
        }
    }

    /// What the Preview picture shows: each section in Preview as it would go Live (what
    /// waits, or the screen's own when nothing waits), the others as they are.
    pub fn preview(&self) -> Screen {
        let mut p = self.live();
        for x in Section::ALL {
            if self.staged.get(x) && self.has(x) {
                p.take_section(self, x);
            }
        }
        p
    }

    /// Section `s` as `from` has it in its own fields.
    fn take_section(&mut self, from: &Screen, s: Section) {
        match s {
            Section::Timer => {
                self.clock = from.clock.clone();
                self.message = from.message.clone();
                self.timer_white = from.timer_white;
            }
            Section::Media => {
                self.media = from.media.clone();
                self.media_white = from.media_white;
            }
            Section::Mask => {
                self.mask = from.mask;
                self.mask_white = from.mask_white;
            }
            Section::Pattern => self.pattern = from.pattern,
        }
    }

    /// Section `s` to Preview: the screen keeps showing it, and the section starts empty,
    /// for what comes next.
    pub fn to_preview(&mut self, s: Section) {
        if self.staged.get(s) {
            return;
        }
        match s {
            Section::Timer => {
                self.on_air.clock = self.clock.take();
                self.on_air.message = std::mem::take(&mut self.message);
                self.on_air.timer_white = self.timer_white && self.on_air.has(s);
            }
            Section::Media => {
                self.on_air.media = self.media.take();
                self.on_air.media_white = self.media_white && self.on_air.has(s);
            }
            Section::Mask => {
                self.on_air.mask = self.mask.take();
                self.on_air.mask_white = self.mask_white && self.on_air.has(s);
            }
            Section::Pattern => self.on_air.pattern = self.pattern.take(),
        }
        self.staged.set(s, true);
    }

    /// Section `s` Live: what waits in it goes on the screen. With nothing waiting, the
    /// screen keeps what it shows, and the section holds it again.
    pub fn go_live(&mut self, s: Section) {
        if !self.staged.get(s) {
            return;
        }
        let air = std::mem::take(&mut self.on_air);
        let mut rest = air.clone();
        if !self.has(s) {
            match s {
                Section::Timer => {
                    self.clock = air.clock;
                    self.message = air.message;
                    self.timer_white = air.timer_white;
                }
                Section::Media => {
                    self.media = air.media;
                    self.media_white = air.media_white;
                }
                Section::Mask => {
                    self.mask = air.mask;
                    self.mask_white = air.mask_white;
                }
                Section::Pattern => self.pattern = air.pattern,
            }
        }
        rest.take_off(s);
        self.on_air = rest;
        self.staged.set(s, false);
    }

    /// Every section to Preview (`true`) or Live, as [`Self::to_preview`] and
    /// [`Self::go_live`].
    pub fn stage_all(&mut self, preview: bool) {
        for x in Section::ALL {
            if preview {
                self.to_preview(x);
            } else {
                self.go_live(x);
            }
        }
    }

    /// Section `s` off the screen at once, and Live: what the screen shows of it and what
    /// waits in Next both go. A script's `off` and `none`, and No Pattern. The timer's
    /// message stays (only its clock goes), as its `off` always had it; the whites stay.
    pub fn switch_off(&mut self, s: Section) {
        if s == Section::Timer {
            self.clock = None;
            self.on_air.clock = None;
            // A message waiting in Next keeps waiting; the screen keeps its own.
            if self.staged.timer && !self.message.is_empty() {
                return;
            }
        } else {
            self.take_off(s);
            self.on_air.take_off(s);
        }
        // Nothing waits now: going Live keeps what the screen still shows (a message).
        self.go_live(s);
    }

    /// What the screen shows of section `s` gone; what waits in Preview keeps waiting.
    pub fn take_off_screen(&mut self, s: Section) {
        if self.staged.get(s) {
            self.on_air.take_off(s);
        } else {
            self.take_off(s);
        }
    }

    /// Its window closed by hand (Esc, Alt+F4): all the window showed is off the screen.
    pub fn window_closed(&mut self) {
        for s in [Section::Pattern, Section::Media, Section::Timer] {
            self.take_off_screen(s);
        }
    }

    /// The pattern on the screen changed to `p` there (← →).
    pub fn set_shown_pattern(&mut self, p: Pattern) {
        if self.staged.pattern {
            self.on_air.pattern = Some(p);
        } else {
            self.pattern = Some(p);
        }
    }

    /// The clock on the screen, not one waiting in Preview.
    pub fn shown_clock_mut(&mut self) -> Option<&mut Clock> {
        if self.staged.timer {
            self.on_air.clock.as_mut()
        } else {
            self.clock.as_mut()
        }
    }

    /// Everything waiting in Preview gone ([`Self::clear`] on each section with something
    /// waiting); the Live sections, and what the screen shows, stay. The long-click on a
    /// tile's Show square.
    pub fn clear_preview(&mut self) {
        for x in Section::ALL {
            if self.staged.get(x) && self.has(x) {
                self.clear(x);
            }
        }
    }

    /// Section `s`'s own fields emptied.
    fn take_off(&mut self, s: Section) {
        match s {
            Section::Timer => {
                self.clock = None;
                self.message.clear();
            }
            Section::Media => self.media = None,
            Section::Mask => self.mask = None,
            Section::Pattern => self.pattern = None,
        }
    }

    /// Section `s`'s white back to black, once the screen no longer shows it.
    fn clear_white(&mut self, s: Section) {
        match s {
            Section::Timer => self.timer_white = false,
            Section::Media => self.media_white = false,
            Section::Mask => self.mask_white = false,
            Section::Pattern => {}
        }
    }

    /// Clear but for its blackout.
    pub fn keep_only_blackout(&mut self) {
        *self = Screen {
            blackout: self.blackout,
            ..Screen::default()
        };
    }

    /// Whether the show keeps it: anything set, or a section's white.
    fn worth_keeping(&self) -> bool {
        !self.is_clear() || self.mask_white || self.media_white || self.timer_white
    }

    /// Whether something set is held in Preview: putting the screen all Live would show
    /// something new.
    pub fn holds_in_preview(&self) -> bool {
        Section::ALL
            .iter()
            .any(|x| self.has(*x) && self.staged.get(*x))
    }

    /// The mask bars' color: black, or white.
    pub fn mask_rgb(&self) -> [u8; 3] {
        if self.mask_white { WHITE } else { BLACK }
    }

    /// The screen's ground under the timer and round the media: the media's choice while
    /// it shows, else the timer's.
    pub fn background_rgb(&self) -> [u8; 3] {
        let white = if self.media.is_some() {
            self.media_white
        } else {
            self.timer_white
        };
        if white { WHITE } else { BLACK }
    }

    /// The color to draw `rgb` in over [`Self::background_rgb`]: white turns black on
    /// a white ground, so the digits and message still show; other colors stay. Over
    /// media, the timer's white is its ink's choice: black digits on the picture.
    pub fn ink(&self, rgb: [u8; 3]) -> [u8; 3] {
        let dark = if self.media.is_some() {
            self.timer_white
        } else {
            self.background_rgb() == WHITE
        };
        if rgb == WHITE && dark { BLACK } else { rgb }
    }

    /// Whether a section has something set (shown or held on Stage).
    pub fn has(&self, s: Section) -> bool {
        match s {
            Section::Timer => self.clock.is_some() || !self.message.is_empty(),
            Section::Media => self.media.is_some(),
            Section::Mask => self.mask.is_some(),
            Section::Pattern => self.pattern.is_some(),
        }
    }

    /// Takes what's set in a section away (as a new screen has it) and puts the section
    /// in Preview. In Preview already, what waits goes first (the screen keeps what it
    /// shows); with nothing waiting, what the screen still shows of it goes.
    pub fn clear(&mut self, s: Section) {
        let live = !self.staged.get(s);
        if !live && !self.has(s) && self.on_air.has(s) {
            self.on_air.take_off(s);
            self.clear_white(s);
            return;
        }
        self.take_off(s);
        // The whites are the screen's: kept while the screen still shows the section.
        if live {
            self.clear_white(s);
        }
        self.staged.set(s, true);
    }

    /// Whether a section shows something on the screen (Live, or kept on the screen
    /// while it's in Preview).
    pub fn on_screen(&self, s: Section) -> bool {
        if self.staged.get(s) {
            self.on_air.has(s)
        } else {
            self.has(s)
        }
    }

    /// Nothing on it, and nothing held on Stage: the desktop shows.
    pub fn is_clear(&self) -> bool {
        !self.blackout
            && self.pattern.is_none()
            && self.media.is_none()
            && self.clock.is_none()
            && self.message.is_empty()
            && self.mask.is_none()
            && self.staged.is_none()
            && self.on_air.is_empty()
    }

    /// Gives its clocks Settings' Timer Warning; whether that changed one.
    fn set_warning(&mut self, secs: Option<i64>) -> bool {
        let mut changed = false;
        for c in [&mut self.clock, &mut self.on_air.clock]
            .into_iter()
            .flatten()
        {
            changed |= c.warn_secs != secs;
            c.warn_secs = secs;
        }
        changed
    }

    /// Whether it shows anything: black counts, the audience sees that too.
    pub fn shows_something(&self) -> bool {
        !self.live().is_clear()
    }

    /// Whether its window takes the mouse and keys (and hides the pointer): a pattern,
    /// media, the clock or a message fill the screen; a blackout or a mask alone let
    /// clicks through to the desktop, as a blackout always has.
    pub fn takes_input(&self) -> bool {
        self.pattern.is_some()
            || self.media.is_some()
            || self.clock.is_some()
            || !self.message.is_empty()
    }
}

/// Serialises a pattern by its stable name (`color_bars`), not its position.
mod pattern_name {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::patterns::Pattern;

    pub fn serialize<S: Serializer>(p: &Option<Pattern>, s: S) -> Result<S::Ok, S::Error> {
        match p {
            Some(p) => s.serialize_some(&p.name()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Pattern>, D::Error> {
        let name: Option<String> = Option::deserialize(d)?;
        Ok(name.and_then(|n| Pattern::from_name(&n)))
    }
}

/// Every screen's layers and the audience marks, as saved in `seraphim.show.toml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Show {
    /// Settings' Timer Warning, for every clock ([`Self::set_warning`]).
    #[serde(skip)]
    warning: Option<i64>,
    /// The screen last edited with Sync Settings on, by its id: the others match it when
    /// Seraphim starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_edited: Option<String>,
    /// By [`crate::model::MonitorKey::id`]; screens that aren't connected keep theirs for
    /// when they come back.
    #[serde(default)]
    pub screens: BTreeMap<String, Screen>,
    /// The screens the audience sees, by the same ids.
    #[serde(default)]
    pub audience: Vec<String>,
    /// The virtual screens, by number; their layers are in `screens` too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub virtual_screens: Vec<VirtualScreen>,
}

#[derive(Serialize, Deserialize)]
struct File {
    schema_version: u32,
    #[serde(flatten)]
    show: Show,
}

impl Show {
    /// A screen's layers (clear if it has none).
    pub fn screen(&self, id: &str) -> Screen {
        self.screens.get(id).cloned().unwrap_or_default()
    }

    /// What screen `id` shows: its layers without the sections held on Stage.
    pub fn live(&self, id: &str) -> Screen {
        self.screen(id).live()
    }

    /// Changes a screen's layers; a screen left clear (and with the mask's black) isn't
    /// kept.
    pub fn update(&mut self, id: &str, f: impl FnOnce(&mut Screen)) {
        let mut s = self.screen(id);
        f(&mut s);
        s.set_warning(self.warning);
        if !s.worth_keeping() {
            self.screens.remove(id);
        } else {
            self.screens.insert(id.to_owned(), s);
        }
    }

    /// Whether any screen holds something set in Preview ([`Screen::holds_in_preview`]).
    pub fn holds_in_preview(&self) -> bool {
        self.screens.values().any(Screen::holds_in_preview)
    }

    /// Every section of every screen Live (Preview switched off). Only empty sections
    /// may be in Preview, so the screens show nothing new: with something set held in
    /// Preview ([`Self::holds_in_preview`]) nothing changes and it returns false.
    pub fn all_live(&mut self) -> bool {
        if self.holds_in_preview() {
            return false;
        }
        for s in self.screens.values_mut() {
            s.stage_all(false);
        }
        self.screens.retain(|_, s| s.worth_keeping());
        true
    }

    /// Preview switched off with something waiting in it: what waits is thrown away (as
    /// each section's Reset), and every section goes Live. The screens show nothing new.
    pub fn drop_previews(&mut self) {
        for s in self.screens.values_mut() {
            for x in Section::ALL {
                if s.staged.get(x) && s.has(x) {
                    s.clear(x);
                }
            }
            // Nothing waits now: each section holds what the screen shows again.
            s.stage_all(false);
        }
        self.screens.retain(|_, s| s.worth_keeping());
    }

    /// Preview switched on: on each of the screens `ids`, the sections with nothing on
    /// the screen go to Preview, ready to set up; what shows stays Live. No screen changes.
    pub fn preview_empty<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        for id in ids {
            self.update(id, |s| {
                for x in Section::ALL {
                    if !s.on_screen(x) {
                        s.to_preview(x);
                    }
                }
            });
        }
    }

    /// Another picture or video picked (`now`; `was` before it) for the screens `whose`
    /// says yes to: their Media sections take it, so one whose Media is Live shows it, and
    /// one in Preview gets it as what waits; what a screen in Preview shows keeps naming
    /// `was`.
    pub fn media_picked(&mut self, now: &str, was: &str, whose: impl Fn(&str) -> bool) {
        for (id, s) in &mut self.screens {
            if !whose(id) {
                continue;
            }
            if let Some(m) = &mut s.media {
                now.clone_into(&mut m.path);
            }
            if let Some(m) = &mut s.on_air.media
                && m.path.is_empty()
            {
                was.clone_into(&mut m.path);
            }
        }
    }

    /// The virtual screen with this id (`V1`), if there's one.
    pub fn virtual_screen(&self, id: &str) -> Option<&VirtualScreen> {
        self.virtual_screens.iter().find(|v| v.id() == id)
    }

    /// Adds a virtual screen with a show of its own, empty, and returns its number;
    /// `None` when there are as many as can be.
    pub fn add_virtual(&mut self) -> Option<u32> {
        let number = crate::virtuals::next_number(&self.virtual_screens)?;
        self.virtual_screens.push(VirtualScreen {
            number,
            ..Default::default()
        });
        self.virtual_screens.sort_by_key(|v| v.number);
        Some(number)
    }

    /// Takes virtual screen `number` out, with what it showed.
    pub fn remove_virtual(&mut self, number: u32) {
        let id = crate::virtuals::id(number);
        self.virtual_screens.retain(|v| v.number != number);
        self.screens.remove(&id);
        self.set_audience(&id, false);
    }

    /// The screen for a device that only mirrors, by id: the virtual one it `has`, else a free
    /// one, else a new one. `kept` are those of the other devices, there or not. A new one
    /// duplicates the display it had, else `display`, the audience's: with neither there's
    /// nothing to show it yet, and `None`. With no room for one more, it has the display.
    pub fn screen_for_device(
        &mut self,
        has: Option<&str>,
        kept: &[String],
        display: Option<&str>,
    ) -> Option<String> {
        if let Some(v) = has.and_then(|id| self.virtual_screen(id)) {
            return Some(v.id());
        }
        let had = has.filter(|id| !crate::remote::is_virtual(id));
        if had.is_none() {
            let free = |v: &&VirtualScreen| !kept.contains(&v.id()) && self.is_for_newcomers(v);
            if let Some(v) = self.virtual_screens.iter().find(free) {
                return Some(v.id());
            }
        }
        let follows = had.or(display)?.to_owned();
        Some(self.add_virtual_of(Some(&follows)).unwrap_or(follows))
    }

    /// Adds a virtual screen that duplicates display `follows`, or has a show of its own,
    /// and returns its id; `None` when there's no room.
    pub fn add_virtual_of(&mut self, follows: Option<&str>) -> Option<String> {
        let number = self.add_virtual()?;
        let added = self.virtual_screens.iter_mut().find(|v| v.number == number);
        if let Some(v) = added {
            v.follows = follows.map(str::to_owned);
        }
        Some(crate::virtuals::id(number))
    }

    /// Whether a device may be given virtual screen `v` without anyone's choice: not one
    /// that duplicates a display the audience doesn't see, where it would see nothing, nor
    /// one with something of its own on it that isn't for the audience, as notes for the
    /// speaker.
    fn is_for_newcomers(&self, v: &VirtualScreen) -> bool {
        let id = v.id();
        self.is_audience(self.source(&id))
            || v.follows.is_none() && self.screen(&id) == Screen::default()
    }

    /// Whether virtual screen `v` is as it was added, whatever it duplicates and however its
    /// device turned it: nothing of it is lost when it goes.
    pub fn is_untouched(&self, v: &VirtualScreen) -> bool {
        let id = v.id();
        let added = VirtualScreen {
            number: v.number,
            follows: v.follows.clone(),
            rotation: if v.turned_by == TurnedBy::Device {
                v.rotation
            } else {
                Rotation::default()
            },
            // Turned by a person, it was set up.
            turned_by: match v.turned_by {
                TurnedBy::Device => TurnedBy::Device,
                TurnedBy::Nobody | TurnedBy::Person => TurnedBy::Nobody,
            },
            ..Default::default()
        };
        *v == added && !self.is_audience(&id) && self.screen(&id) == Screen::default()
    }

    /// The device that shows virtual screen `id` was turned: how it was chosen here to stand
    /// no longer counts.
    pub fn let_turn(&mut self, id: &str) {
        if let Some(v) = self.virtual_screens.iter_mut().find(|v| v.id() == id) {
            v.turned_by = TurnedBy::Device;
        }
    }

    /// Turns virtual screen `id` as the only device that shows it stands, but for one that
    /// somebody set up ([`Self::let_turn`]). Whether it was turned.
    pub fn stand(&mut self, id: &str, portrait: bool) -> bool {
        let may_turn = self
            .virtual_screen(id)
            .is_some_and(|v| v.turned_by == TurnedBy::Device || self.is_untouched(v));
        if !may_turn {
            return false;
        }
        // Also when it stands so already: it's turned for the next device.
        self.let_turn(id);
        let v = self.virtual_screens.iter_mut().find(|v| v.id() == id);
        let turned = v.filter(|v| v.rotation.is_portrait() != portrait);
        turned.is_some_and(|v| {
            v.rotation = if portrait {
                Rotation::Portrait
            } else {
                Rotation::Landscape
            };
            true
        })
    }

    /// The screen whose layers `id` shows: the one it follows, for a virtual screen that
    /// does; else itself.
    pub fn source<'a>(&'a self, id: &'a str) -> &'a str {
        self.virtual_screen(id)
            .and_then(|v| v.follows.as_deref())
            .unwrap_or(id)
    }

    /// The show reset (its file deleted): no audience, no virtual screens, and every
    /// screen clear but for its blackout.
    pub fn keep_only_blackouts(&mut self) {
        self.audience.clear();
        self.virtual_screens.clear();
        self.screens
            .retain(|id, s| s.blackout && !crate::remote::is_virtual(id));
        for s in self.screens.values_mut() {
            s.keep_only_blackout();
        }
    }

    /// Whether the audience sees screen `id`.
    pub fn is_audience(&self, id: &str) -> bool {
        self.audience.iter().any(|a| a == id)
    }

    /// Every countdown warns `secs` before its end, or by its length with none: Settings'
    /// Timer Warning. Whether that changed a clock: its output window has it to draw.
    pub fn set_warning(&mut self, secs: Option<i64>) -> bool {
        self.warning = secs;
        let mut changed = false;
        for s in self.screens.values_mut() {
            changed |= s.set_warning(secs);
        }
        changed
    }

    /// Whether a device may have screen `id`: a display the audience sees, or a virtual
    /// screen, which is there for devices. One that follows a display goes as that does.
    pub fn is_open_to_devices(&self, id: &str) -> bool {
        let source = self.source(id);
        self.is_audience(source) || crate::remote::is_virtual(source)
    }

    /// Marks a screen as one the audience sees, or not.
    pub fn set_audience(&mut self, id: &str, on: bool) {
        self.audience.retain(|a| a != id);
        if on {
            self.audience.push(id.to_owned());
        }
    }

    /// Gives screen `to` what was set up for `from` (an anticipated monitor's, taken over
    /// by a connected one): its layers, unless `to` has its own, and its audience mark.
    pub fn hand_over(&mut self, from: &str, to: &str) {
        let keeps_own = self.screens.contains_key(to);
        let had_layers = if let Some(screen) = self.screens.remove(from) {
            self.screens.entry(to.to_owned()).or_insert(screen);
            true
        } else {
            false
        };
        if self.is_audience(from) {
            self.set_audience(from, false);
            self.set_audience(to, true);
        }
        if self.last_edited.as_deref() == Some(from) {
            // With layers of its own, `to` isn't what was last edited: none is known.
            self.last_edited = (!keeps_own).then(|| to.to_owned());
        } else if self.last_edited.as_deref() == Some(to) && had_layers && !keeps_own {
            // Left clear when it was last edited, `to` has others' layers now.
            self.last_edited = None;
        }
    }

    /// The last edited screen left: one of `connected` that matches it stands for it.
    ///
    /// What changes from here reaches only the connected ones, and only a connected one is
    /// matched when Seraphim starts. Nothing when it's still there, or none matches it.
    pub fn last_edited_left(&mut self, connected: &[String]) {
        let Some(gone) = self
            .last_edited
            .as_ref()
            .filter(|id| !connected.contains(id))
        else {
            return;
        };
        let from = self.screen(gone);
        let same = connected.iter().find(|id| {
            let own = self.screen(id);
            let mut synced = own.clone();
            synced.take_sections(&from);
            synced == own
        });
        if let Some(id) = same.cloned() {
            self.last_edited = Some(id);
        }
    }

    /// The screens `connected` other than the one last edited take its sections (Sync
    /// Settings, when Seraphim starts); nothing when that one isn't among them.
    pub fn match_last_edited(&mut self, connected: &[String]) {
        let Some(from_id) = self.last_edited.clone().filter(|id| connected.contains(id)) else {
            return;
        };
        let from = self.screen(&from_id);
        for id in connected.iter().filter(|id| **id != from_id) {
            self.update(id, |s| s.take_sections(&from));
        }
    }

    /// Reads `seraphim.show.toml`. A missing file is an empty show. One that isn't a show (or is
    /// from a newer Seraphim) is renamed `.bad` (as `seraphim.history.toml` is) and gives an empty
    /// show. When it can't be read at all (locked by another program), or the rename
    /// fails, the show is empty and [`Loaded::writable`] is false: it mustn't be saved
    /// over.
    pub fn load(path: &Path) -> Loaded {
        let empty = |writable| Loaded {
            show: Show::default(),
            writable,
        };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return empty(true),
            // Perhaps only for now (a sharing violation): leave it be, and don't save.
            Err(_) => return empty(false),
        };
        match crate::tomlfile::from_str::<File>(&text) {
            Ok(mut f) if f.schema_version <= SCHEMA_VERSION => {
                crate::virtuals::tidy(&mut f.show.virtual_screens);
                Loaded {
                    show: f.show,
                    writable: true,
                }
            }
            _ => empty(std::fs::rename(path, crate::settings::aside_path(path, "bad")).is_ok()),
        }
    }

    /// Writes `seraphim.show.toml` (atomically).
    ///
    /// # Errors
    ///
    /// When the file can't be written.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let file = File {
            schema_version: SCHEMA_VERSION,
            show: self.clone(),
        };
        let text = crate::tomlfile::to_string(&file).map_err(io::Error::other)?;
        crate::settings::write_atomic(path, text.as_bytes())
    }
}

/// `seraphim.show.toml` as read, and whether it may be saved over.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub show: Show,
    /// False when a file is there that couldn't be read or moved aside: saving would
    /// lose it.
    pub writable: bool,
}

/// A file name shortened to `max` characters in the middle, keeping its start and its end
/// with the extension: `my-long-wallp…final-v2.png`.
pub fn short_name(name: &str, max: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max || max < 5 {
        return name.to_owned();
    }
    // The end keeps the extension and a little before it; the start gets the rest.
    let ext = name.rfind('.').map_or(0, |i| name[i..].chars().count());
    let tail = (ext + 8).min(max / 2);
    let head = max - 1 - tail;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// A filled rectangle in a picture, for the clock's digits and the mask's bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fill {
    pub rect: IRect,
    pub rgb: [u8; 3],
}

/// White, orange and red, for the clock's bands.
const WHITE: [u8; 3] = [255, 255, 255];
/// The ground a screen starts on, and the digits' color on a white one.
const BLACK: [u8; 3] = [0, 0, 0];
const ORANGE: [u8; 3] = [255, 131, 43];
const RED: [u8; 3] = [218, 30, 40];

impl Band {
    /// The digits' colour: white, orange, red, or yellow while paused.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Band::Normal => WHITE,
            Band::Warning => ORANGE,
            Band::Over => RED,
            Band::Paused => YELLOW,
        }
    }
}

/// The colour of a message on its own, with no clock: the clock's white. With a clock the
/// message, the laps and PAUSED take the digits' colour ([`Band::rgb`]).
pub const MESSAGE_RGB: [u8; 3] = WHITE;

/// A paused countdown's digits and PAUSED: Carbon yellow 30.
pub const YELLOW: [u8; 3] = [0xf1, 0xc2, 0x1b];

/// Where the Heads Up and Time's Up marks go above the clock's digits (`digits`, as
/// [`ClockArt::digits`]) in `area`.
///
/// Squares [`CUE_MARK_PCT`] of the digits' height, centered on the area as the digits
/// are, a little above them. `n` marks, each a little right of the one before and over
/// it (drawn after it), so two take little room; none when there are no digits.
pub fn cue_marks(digits: IRect, area: IRect, n: usize) -> Vec<IRect> {
    if n == 0 || digits.h <= 0 {
        return Vec::new();
    }
    let side = (digits.h * CUE_MARK_PCT / 100).max(8);
    let gap = side / 3;
    let step = side * CUE_MARK_STEP / 100;
    let n = n as i32;
    let row = side + (n - 1) * step;
    let x0 = area.x + (area.w - row) / 2;
    let y = (digits.y - gap - side).max(area.y);
    (0..n)
        .map(|i| IRect::new(x0 + i * step, y, side, side))
        .collect()
}

/// A cue mark's side, percent of the digits' height.
const CUE_MARK_PCT: i32 = 22;

/// A stopwatch's laps line: its figures' height, and its gap above the count, percent
/// of the count's height and of its own; in the room the cue marks have otherwise.
const LAP_PCT: i32 = 13;
const LAP_GAP_PCT: i32 = 90;

/// How far right each cue mark sits of the one before, percent of its side: they
/// overlap.
const CUE_MARK_STEP: i32 = 55;

/// The gap between overtime's `+` and the first digit, as a part of the digits' height.
const PLUS_GAP_PARTS: f32 = 10.0;

/// The room each side of the colon's dots, as a share of the digits' height.
const COLON_SPACE: f32 = 0.1;

/// The share of the area's width the digits (with room for the `+` each side) may take.
const DIGITS_OF_WIDTH: f32 = 0.96;

/// The share of the area's height the digits may take, leaving room for the marks above
/// and the message under them.
const DIGITS_OF_HEIGHT: i32 = 50;

/// What a glyph of the clock is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphKind {
    Digit,
    Colon,
    Plus,
    /// A stopwatch's laps, above its count.
    Lap,
}

/// One glyph of the clock, filled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockGlyph {
    pub kind: GlyphKind,
    pub mask: crate::glyphs::Mask,
    pub rgb: [u8; 3],
}

/// The clock drawn in an area ([`clock_art`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockArt {
    pub glyphs: Vec<ClockGlyph>,
    /// The digits' row: from the first digit's cell to the last's, a figure tall.
    pub digits: IRect,
    /// Where the message line goes, under the digits (the same with or without one).
    pub message: IRect,
}

impl ClockArt {
    /// Its glyphs recolored by `ink` (each glyph's color in, the one to draw out), for
    /// a white ground ([`Screen::ink`]).
    #[must_use]
    pub fn inked(mut self, ink: impl Fn([u8; 3]) -> [u8; 3]) -> Self {
        for g in &mut self.glyphs {
            g.rgb = ink(g.rgb);
        }
        self
    }

    /// The glyphs blended onto a top-down BGRA picture `w` × `h`.
    pub fn paint(&self, buf: &mut [u8], w: u32, h: u32) {
        for g in &self.glyphs {
            g.mask.blend(buf, w, h, g.rgb);
        }
    }

    /// The glyphs as solid one-pixel rows, for a surface that can't blend.
    pub fn fills(&self) -> Vec<Fill> {
        self.glyphs
            .iter()
            .flat_map(|g| {
                g.mask
                    .runs()
                    .into_iter()
                    .map(move |rect| Fill { rect, rgb: g.rgb })
            })
            .collect()
    }
}

/// The clock, large and centered in `area`, in the timer's font
/// ([`crate::glyphs::timer_font`]).
///
/// Every digit has a cell as wide as the widest, its glyph centered in it (tabular
/// figures, whatever the font's own), so nothing shifts as they change; the colon and overtime's `+`
/// are centered on the digits' height, the `+` hanging to the left without moving them.
pub fn clock_art(face: &Face, area: IRect) -> ClockArt {
    match crate::glyphs::timer_font() {
        Some(font) => clock_art_in(font, face, area),
        None => ClockArt {
            glyphs: Vec::new(),
            digits: IRect::default(),
            message: area,
        },
    }
}

/// [`clock_art`] in another font (for comparing weights).
pub fn clock_art_in(font: &crate::glyphs::Font<'_>, face: &Face, area: IRect) -> ClockArt {
    let glyph = |c: char| {
        font.glyph(if c.is_ascii_digit() || c == '+' {
            c
        } else {
            ':'
        })
    };
    let cap = font.cap_height();
    let digit_adv = ('0'..='9')
        .filter_map(glyph)
        .map(|g| font.advance(g))
        .fold(0.0_f32, f32::max)
        .max(cap * 0.5);
    // The colon's cell: its ink with room each side (heavy weights' dots are wider than
    // the font's own colon leaves room for), the ink centered in it.
    let colon_ink = glyph(':')
        .and_then(|g| font.bounds(g))
        .map_or(cap * 0.15, |b| b.x_max - b.x_min);
    let colon_adv = colon_ink + 2.0 * cap * COLON_SPACE;
    let plus = glyph('+');
    let plus_w = plus
        .and_then(|g| font.bounds(g))
        .map_or(digit_adv, |b| b.x_max - b.x_min);
    let chars: Vec<char> = face.digits.chars().collect();
    let digits = chars.iter().filter(|c| c.is_ascii_digit()).count() as f32;
    let colons = chars.len() as f32 - digits;
    // In font units: the row, and room each side for overtime's + and its gap (so it's
    // never off screen and the digits stay centered).
    let gap_u = cap / PLUS_GAP_PARTS;
    let row_u = digits * digit_adv + colons * colon_adv;
    let units_w = row_u + 2.0 * (plus_w + gap_u);
    let by_width = area.w as f32 * DIGITS_OF_WIDTH / units_w.max(1.0);
    let by_height = (area.h * DIGITS_OF_HEIGHT / 100) as f32 / cap;
    let scale = by_width.min(by_height).max(8.0 / cap);
    let h = (cap * scale).round() as i32;
    let total = (row_u * scale).round() as i32;
    let x0 = area.x + (area.w - total) / 2;
    // The marks above, the digits, and the message's text under them (its line is two
    // thirds of the digits' height), centered together. The room is kept whether there's
    // a message or not, so nothing moves.
    let marks = h * CUE_MARK_PCT / 100 + h * CUE_MARK_PCT / 300;
    let block = marks + h + h / 4 + h * 3 / 5;
    let y = area.y + ((area.h - block) / 2).max(0) + marks;
    let baseline = (y + h) as f32;
    let middle = y as f32 + h as f32 / 2.0;
    let rgb = face.band.rgb();
    // A glyph centered on the digits' height, with its pen at `x`.
    let centered = |g, x: f32| {
        let b = font.bounds(g)?;
        font.render(g, scale, x, middle + (b.y_min + b.y_max) / 2.0 * scale)
    };
    let mut out = Vec::with_capacity(chars.len() + 1);
    let mut x = x0 as f32;
    for c in &chars {
        let Some(g) = glyph(*c) else { continue };
        if c.is_ascii_digit() {
            let pen = x + (digit_adv - font.advance(g)) / 2.0 * scale;
            if let Some(mask) = font.render(g, scale, pen.round(), baseline) {
                out.push(ClockGlyph {
                    kind: GlyphKind::Digit,
                    mask,
                    rgb,
                });
            }
            x += digit_adv * scale;
        } else {
            let left_bearing = font.bounds(g).map_or(0.0, |b| b.x_min);
            let pen = x + (cap * COLON_SPACE - left_bearing) * scale;
            if face.colon
                && let Some(mask) = centered(g, pen.round())
            {
                out.push(ClockGlyph {
                    kind: GlyphKind::Colon,
                    mask,
                    rgb,
                });
            }
            x += colon_adv * scale;
        }
    }
    if face.plus
        && let Some(g) = plus
        && let Some(b) = font.bounds(g)
    {
        // Its ink ends a gap before the first digit's cell, inside the area.
        let right = x0 as f32 - gap_u * scale;
        let pen = (right - b.x_max * scale).max(area.x as f32 - b.x_min * scale);
        if let Some(mask) = centered(g, pen.round()) {
            out.push(ClockGlyph {
                kind: GlyphKind::Plus,
                mask,
                rgb,
            });
        }
    }
    // A stopwatch's laps, newest first, on a line above the count, in the digits'
    // colour; as many as fit the area's width, then `…`.
    if !face.laps.is_empty() {
        let lap_h = h * LAP_PCT / 100;
        let lap_scale = lap_h as f32 / cap;
        let room = area.w as f32 * DIGITS_OF_WIDTH;
        let width = |t: &str| {
            t.chars()
                .filter_map(|c| font.glyph(c))
                .map(|g| font.advance(g) * lap_scale)
                .sum::<f32>()
        };
        let mut line = String::new();
        for (k, lap) in face.laps.iter().enumerate() {
            let next = if k == 0 {
                lap.clone()
            } else {
                format!("{line} / {lap}")
            };
            if k > 0 && width(&format!("{next} / …")) > room {
                line.push_str(" / …");
                break;
            }
            line = next;
        }
        // Above the digits as drawn (a font's figures can stand above its capitals).
        let ink_top = out
            .iter()
            .filter(|g| g.kind == GlyphKind::Digit)
            .map(|g| g.mask.rect.y)
            .min()
            .unwrap_or(y)
            .min(y);
        let baseline = (ink_top - lap_h * LAP_GAP_PCT / 100) as f32;
        let mut pen = area.x as f32 + (area.w as f32 - width(&line)) / 2.0;
        for c in line.chars() {
            let Some(g) = font.glyph(c) else { continue };
            if let Some(mask) = font.render(g, lap_scale, pen.round(), baseline) {
                out.push(ClockGlyph {
                    kind: GlyphKind::Lap,
                    mask,
                    rgb,
                });
            }
            pen += font.advance(g) * lap_scale;
        }
    }
    // Two thirds of the digits' height, kept inside the area (a long message is shrunk
    // to its width where it's drawn).
    let top = y + h + h / 4;
    let tall = (h * 2 / 3).min(area.bottom() - top).max(12);
    ClockArt {
        glyphs: out,
        digits: IRect::new(x0, y, total, h),
        message: IRect::new(area.x, top, area.w, tall),
    }
}

/// The clock's glyphs as solid one-pixel rows ([`ClockArt::fills`]), and where the
/// message line goes.
pub fn clock_fills(face: &Face, area: IRect) -> (Vec<Fill>, IRect) {
    let art = clock_art(face, area);
    (art.fills(), art.message)
}

/// Where a message goes with no clock: the line it would have under the digits, centered
/// on the area's height.
pub fn message_alone(area: IRect) -> IRect {
    let face = Face {
        digits: "00:00".into(),
        plus: false,
        band: Band::Normal,
        colon: true,
        paused: false,
        warned: false,
        laps: Vec::new(),
    };
    let line = clock_art(&face, area).message;
    IRect::new(line.x, area.y + (area.h - line.h) / 2, line.w, line.h)
}

/// Paints `fills` onto a top-down BGRA picture `w` wide.
pub fn paint(buf: &mut [u8], w: u32, fills: &[Fill]) {
    let w = w as i32;
    let h = (buf.len() / 4) as i32 / w.max(1);
    for f in fills {
        let r = f.rect;
        let (x0, x1) = (r.x.max(0), r.right().min(w));
        let (y0, y1) = (r.y.max(0), r.bottom().min(h));
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * w + x) * 4) as usize;
                buf[i..i + 4].copy_from_slice(&[f.rgb[2], f.rgb[1], f.rgb[0], 255]);
            }
        }
    }
}

/// A screen's picture, `w`×`h` BGRA; `None` when there's nothing to draw.
///
/// Media (`media`, already fitted to the size) or black, the clock, the mask; or the
/// pattern over all of it; or black for a blackout. With nothing on the screen, its
/// desktop shows.
pub fn compose(
    screen: &Screen,
    w: u32,
    h: u32,
    media: Option<Vec<u8>>,
    now: Now,
) -> Option<Vec<u8>> {
    if screen.is_clear() {
        return None;
    }
    let fill = |[r, g, b]: [u8; 3]| {
        let mut buf = vec![0u8; (w.max(1) * h.max(1) * 4) as usize];
        for px in buf.chunks_exact_mut(4) {
            px.copy_from_slice(&[b, g, r, 255]);
        }
        buf
    };
    if screen.blackout {
        return Some(fill(BLACK));
    }
    if let Some(p) = screen.pattern {
        return Some(crate::patterns::render(p, w, h));
    }
    let mut buf = media
        .filter(|m| m.len() == (w * h * 4) as usize)
        .unwrap_or_else(|| fill(screen.background_rgb()));
    let visible = screen
        .mask
        .map_or(IRect::new(0, 0, w as i32, h as i32), |m| m.visible(w, h));
    if let Some(c) = &screen.clock {
        clock_art(&c.face(now), visible)
            .inked(|rgb| screen.ink(rgb))
            .paint(&mut buf, w, h);
    }
    if let Some(m) = screen.mask {
        let bars: Vec<Fill> = m
            .bars(w, h)
            .into_iter()
            .map(|rect| Fill {
                rect,
                rgb: screen.mask_rgb(),
            })
            .collect();
        paint(&mut buf, w, &bars);
    }
    Some(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_is_reached_once() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 15 * 60 });
        c.total_secs = 15 * 60;
        c.ends_at = Some(10_000);
        // 15 minutes: orange from 5 minutes left.
        let at = 10_000 - LONG_WARN_SECS;
        assert!(c.reached_warning(at - 1, at));
        assert!(!c.reached_warning(at, at + 1));
        // Started inside its warning: no chime.
        c.total_secs = 60;
        c.ends_at = Some(10_000);
        assert!(!c.reached_warning(9_939, 9_941));
    }

    #[test]
    fn the_main_title_carries_overtime() {
        assert_eq!(keycap(1), "1\u{FE0E}\u{20E3}");
        assert_eq!(keycap(12).chars().count(), 6);
        assert_eq!(main_title("Seraphim", None), "Seraphim");
        assert_eq!(main_title("Seraphim", Some(134)), "+2:14 · Seraphim");
        let mut c = Clock::new(ClockMode::Minutes { secs: 600 });
        c.total_secs = 600;
        c.ends_at = Some(10_000);
        let now = at(9_400, 0);
        assert_eq!(c.overtime(now), None);
        let late = at(10_134, 0);
        assert_eq!(c.overtime(late), Some(134));
        c.paused_at = Some(9_500);
        assert_eq!(c.overtime(late), None, "paused");
    }

    #[test]
    fn late_bells_are_left_out_but_zero_still_counts() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 15 * 60 });
        c.total_secs = 15 * 60;
        c.ends_at = Some(10_000);
        let on_time = c.cues(9_999, 10_000);
        assert!(on_time.bells && on_time.zero);
        // Three seconds late still rings.
        let late = c.cues(9_999, 10_000 + BELL_LATE_SECS);
        assert!(late.bells && late.zero);
        // Four seconds late: no bells, but zero is seen (the fade).
        let too_late = c.cues(9_999, 10_000 + BELL_LATE_SECS + 1);
        assert!(!too_late.bells && too_late.zero);
        // The same for Heads Up.
        let warn = 10_000 - LONG_WARN_SECS;
        assert!(c.cues(warn - 1, warn + BELL_LATE_SECS).heads_up);
        assert!(!c.cues(warn - 1, warn + BELL_LATE_SECS + 1).heads_up);
        // Seen once.
        assert_eq!(c.cues(10_000, 10_001), Cues::default());
    }

    #[test]
    fn a_clock_frame_asks_for_its_next_second() {
        use std::time::Duration;
        let second = to_next_second(400);
        assert_eq!(second, Duration::from_millis(615));
        assert!(to_next_second(0) <= Duration::from_millis(1015));
        assert!(to_next_second(999) >= Duration::from_millis(1));
        // A clock always asks, within a second (the freeze under a file dialog).
        let n = next_frame_in(None, true, false, second).unwrap();
        assert!(n <= Duration::from_millis(1015));
        // A moving picture's sooner frame wins; a later one waits for the second.
        let soon = Duration::from_millis(40);
        assert_eq!(next_frame_in(Some(soon), true, false, second), Some(soon));
        let late = Duration::from_millis(2000);
        assert_eq!(next_frame_in(Some(late), true, false, second), Some(second));
        assert_eq!(next_frame_in(Some(soon), false, false, second), Some(soon));
        // Nothing moving, or a pattern over it all: no frame of its own.
        assert_eq!(next_frame_in(None, false, false, second), None);
        assert_eq!(next_frame_in(Some(soon), true, true, second), None);
    }

    #[test]
    fn zero_is_ahead_only_while_a_countdown_runs_to_it() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 60 });
        assert!(!c.zero_ahead(900), "not started");
        c.ends_at = Some(1_000);
        assert!(c.zero_ahead(900));
        assert!(!c.zero_ahead(1_000), "reached");
        c.paused_at = Some(950);
        assert!(!c.zero_ahead(960), "paused");
        let mut watch = Clock::new(ClockMode::Stopwatch);
        watch.ends_at = Some(1_000);
        assert!(!watch.zero_ahead(900), "a stopwatch has no zero");
    }

    #[test]
    fn zero_is_reached_once_and_only_while_running() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 60 });
        c.ends_at = Some(1_000);
        assert!(c.reached_zero(999, 1_000));
        assert!(!c.reached_zero(1_000, 1_001), "already past");
        assert!(!c.reached_zero(990, 999), "not yet");
        c.paused_at = Some(995);
        assert!(!c.reached_zero(999, 1_000), "paused");
        let mut clock = Clock::new(ClockMode::Clock);
        clock.ends_at = Some(1_000);
        assert!(
            !clock.reached_zero(999, 1_000),
            "the time of day has no zero"
        );
    }

    #[test]
    fn aspects_parse_in_lowest_terms() {
        assert_eq!(parse_aspect("16:9"), Some((16, 9)));
        assert_eq!(parse_aspect(" 1.85:1 "), Some((37, 20)));
        assert_eq!(parse_aspect("2.39"), Some((239, 100)));
        assert_eq!(parse_aspect("4/3"), Some((4, 3)));
        assert_eq!(parse_aspect("10x8"), Some((5, 4)));
        for bad in [
            "",
            "abc",
            "0:1",
            "-4:3",
            "1:20",
            "16:",
            "0.001:0.001",
            "0.004",
        ] {
            assert_eq!(parse_aspect(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_mask_of_the_screens_own_shape_does_nothing() {
        let m = Mask::Aspect { w: 16, h: 9 };
        assert!(!m.has_effect(1920, 1080));
        assert!(!m.has_effect(3840, 2160));
        assert!(m.has_effect(1920, 1200));
        assert!(Mask::Aspect { w: 4, h: 3 }.has_effect(1920, 1080));
    }

    #[test]
    fn typed_countdowns() {
        assert_eq!(parse_typed("15"), Some(ClockMode::Minutes { secs: 900 }));
        assert_eq!(parse_typed("5"), Some(ClockMode::Minutes { secs: 300 }));
        assert_eq!(parse_typed("120"), Some(ClockMode::Minutes { secs: 7200 }));
        assert_eq!(
            parse_typed("1830"),
            Some(ClockMode::Until {
                minute_of_day: 1110
            })
        );
        assert_eq!(
            parse_typed("18:30"),
            Some(ClockMode::Until {
                minute_of_day: 1110
            })
        );
        assert_eq!(
            parse_typed("0905"),
            Some(ClockMode::Until { minute_of_day: 545 })
        );
        assert_eq!(
            parse_typed("2400"),
            Some(ClockMode::Until {
                minute_of_day: 1440
            })
        );
        assert_eq!(
            parse_typed("9:30"),
            Some(ClockMode::Until { minute_of_day: 570 })
        );
        for bad in [
            "", "000", "2460", "2401", "12345", "1a", "-5", "9:3", ":30", "25:00", "123:00",
        ] {
            assert_eq!(parse_typed(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn typed_lengths_take_minutes_and_seconds() {
        let len = |secs| Some(ClockMode::Minutes { secs });
        assert_eq!(parse_typed("7m30"), len(450));
        assert_eq!(parse_typed("7m30s"), len(450));
        assert_eq!(parse_typed("7M05"), len(425));
        assert_eq!(parse_typed("45m"), len(2700));
        assert_eq!(parse_typed("90s"), len(90));
        assert_eq!(parse_typed(" 1m "), len(60));
        for bad in [
            "m", "s", "0s", "0m", "7m60", "7m300", "m30", "7s30", "1000m", "7m30m", "7ms", "7 m",
            "1.5m", "-5m",
        ] {
            assert_eq!(parse_typed(bad), None, "{bad:?}");
        }
    }

    fn at(unix: i64, local_secs: u32) -> Now {
        Now { unix, local_secs }
    }

    #[test]
    fn countdown_counts_down_then_up_in_red() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 15 * 60 });
        assert_eq!(c.face(at(0, 0)).digits, "15:00", "full length before Start");
        c.start(at(1000, 0));
        assert_eq!(c.face(at(1000, 0)).digits, "15:00");
        assert_eq!(c.face(at(1001, 0)).digits, "14:59");
        assert_eq!(c.face(at(1000 + 15 * 60, 0)).band, Band::Warning);
        let over = c.face(at(1000 + 15 * 60 + 42, 0));
        assert_eq!((over.digits.as_str(), over.plus), ("00:42", true));
        assert_eq!(over.band, Band::Over);
    }

    #[test]
    fn time_is_taken_off_only_while_more_is_left() {
        let now = at(0, 0);
        // Not started: by its length.
        let c = |secs| Clock::new(ClockMode::Minutes { secs });
        assert!(!c(60).can_take_off(60, now), "−1 at 1:00");
        assert!(c(61).can_take_off(60, now));
        assert!(!c(300).can_take_off(300, now), "−5 at 5:00");
        assert!(c(300).can_take_off(60, now));
        // Running and paused: by what's left.
        let mut run = c(600);
        run.start(at(0, 0));
        assert!(run.can_take_off(300, at(299, 0)));
        assert!(!run.can_take_off(300, at(300, 0)), "5:00 left");
        assert!(!run.can_take_off(60, at(600 + 5, 0)), "in overtime");
        run.toggle_pause(at(540, 0));
        assert!(!run.can_take_off(60, at(9_999, 0)), "paused at 1:00");
        // A time of day moves round the clock; the clock and a stopwatch don't move.
        let until = Clock::new(ClockMode::Until { minute_of_day: 1 });
        assert!(until.can_take_off(300, now));
        assert!(!Clock::new(ClockMode::Clock).can_take_off(60, now));
        assert!(!Clock::new(ClockMode::Stopwatch).can_take_off(60, now));
    }

    #[test]
    fn warning_starts_by_length() {
        let band_at = |total: i64, left: i64| {
            let mut c = Clock::new(ClockMode::Minutes { secs: total });
            c.start(at(0, 0));
            c.face(at(total - left, 0)).band
        };
        // Ten minutes or less: orange from two minutes left.
        assert_eq!(band_at(600, 121), Band::Normal);
        assert_eq!(band_at(600, 120), Band::Warning);
        // Longer: from five minutes left.
        assert_eq!(band_at(601, 301), Band::Normal);
        assert_eq!(band_at(601, 300), Band::Warning);
        assert_eq!(band_at(3600, 300), Band::Warning);
    }

    #[test]
    fn a_warning_of_your_own_replaces_the_automatic_one() {
        let mut show = Show::default();
        for (id, secs) in [("a", 1800), ("b", 180)] {
            let mut c = Clock::new(ClockMode::Minutes { secs });
            c.start(at(0, 0));
            show.update(id, |s| s.clock = Some(c));
        }
        show.set_warning(Some(180));
        let clock = |show: &Show, id: &str| show.screen(id).clock.unwrap();
        let long = clock(&show, "a");
        assert_eq!(long.face(at(1800 - 181, 0)).band, Band::Normal);
        assert_eq!(long.face(at(1800 - 180, 0)).band, Band::Warning);
        assert!(long.reached_warning(1800 - 181, 1800 - 180));
        assert!(!long.reached_warning(1800 - 301, 1800 - 300));
        // As long as the warning: it would start orange, so it warns by its length.
        let short = clock(&show, "b");
        assert_eq!(short.face(at(1, 0)).band, Band::Normal);
        assert_eq!(short.face(at(60, 0)).band, Band::Warning);
        // One set later has it from the start: its output window draws it at once.
        assert!(!show.set_warning(Some(180)));
        show.update("c", |s| s.clock = Some(long.clone()));
        show.update("c", |s| {
            s.clock = Some(Clock::new(ClockMode::Minutes { secs: 900 }))
        });
        assert_eq!(clock(&show, "c").warn_secs, Some(180));
        assert!(show.set_warning(None));
        assert!(clock(&show, "a").reached_warning(1800 - 301, 1800 - 300));
    }

    #[test]
    fn a_screen_shows_something_when_live_or_black() {
        let mut s = Screen::default();
        assert!(!s.shows_something());
        s.blackout = true;
        assert!(s.shows_something());
        s.blackout = false;
        s.staged.set(Section::Timer, true);
        s.message = "Later".into();
        assert!(!s.shows_something(), "only in Preview");
        s.staged.set(Section::Timer, false);
        assert!(s.shows_something());
    }

    #[test]
    fn an_hour_or_more_shows_hours_and_keeps_its_format() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 3600 });
        c.start(at(0, 0));
        assert_eq!(c.face(at(0, 0)).digits, "1:00:00");
        // Below an hour left: same format, so the digits don't jump.
        assert_eq!(c.face(at(1, 0)).digits, "0:59:59");
    }

    #[test]
    fn until_a_time_crosses_midnight() {
        // 23:30 now, to 24:00: half an hour.
        let mut c = Clock::new(ClockMode::Until {
            minute_of_day: 24 * 60,
        });
        c.start(at(0, 23 * 3600 + 30 * 60));
        assert_eq!(c.face(at(0, 0)).digits, "30:00");
        // 18:30 asked at 19:00: tomorrow's.
        let mut c = Clock::new(ClockMode::Until {
            minute_of_day: 18 * 60 + 30,
        });
        c.start(at(0, 19 * 3600));
        assert_eq!(c.face(at(0, 0)).digits, "23:30:00");
    }

    #[test]
    fn pause_holds_and_resume_carries_on() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 60 });
        c.start(at(0, 0));
        c.toggle_pause(at(10, 0));
        assert_eq!(c.face(at(500, 0)).digits, "00:50", "held while paused");
        c.toggle_pause(at(500, 0));
        assert_eq!(c.face(at(505, 0)).digits, "00:45");
        c.reset();
        assert_eq!(c.face(at(600, 0)).digits, "01:00");
    }

    #[test]
    fn huge_lengths_are_capped() {
        let mut c = Clock::new(ClockMode::Minutes { secs: i64::MAX });
        c.start(at(1_000, 0));
        assert_eq!(c.face(at(1_000, 0)).digits, "99:59:59");
        c.adjust(i64::MAX, at(1_000, 0));
        assert_eq!(c.face(at(1_000, 0)).digits, "99:59:59");
    }

    #[test]
    fn arrows_add_and_take_time() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 300 });
        c.adjust(600, at(0, 0));
        assert_eq!(c.face(at(0, 0)).digits, "15:00", "before Start: the length");
        c.adjust(-3600, at(0, 0));
        assert_eq!(c.face(at(0, 0)).digits, "01:00", "never under a minute");
        c.start(at(0, 0));
        c.adjust(60, at(30, 0));
        assert_eq!(c.face(at(30, 0)).digits, "01:30", "running: what's left");
        c.adjust(-600, at(30, 0));
        assert_eq!(c.face(at(30, 0)).digits, "00:00", "stops at zero");
        let mut until = Clock::new(ClockMode::Until {
            minute_of_day: 23 * 60 + 55,
        });
        until.adjust(600, at(0, 0));
        assert_eq!(until.mode, ClockMode::Until { minute_of_day: 5 });
        until.adjust(-600, at(0, 0));
        assert_eq!(
            until.mode,
            ClockMode::Until {
                minute_of_day: 23 * 60 + 55
            }
        );
        let mut clock = Clock::new(ClockMode::Clock);
        clock.adjust(600, at(0, 0));
        assert_eq!(clock.mode, ClockMode::Clock);
    }

    #[test]
    fn clock_blinks_its_colon() {
        let c = Clock::new(ClockMode::Clock);
        let f = c.face(at(0, 9 * 3600 + 5 * 60));
        assert_eq!(f.digits, "09:05");
        assert_ne!(f.colon, c.face(at(0, 9 * 3600 + 5 * 60 + 1)).colon);
    }

    #[test]
    fn the_message_line_sits_under_the_digits_inside_the_area() {
        if !crate::glyphs::test_font() {
            return;
        }
        let face = Face {
            digits: "15:00".into(),
            plus: false,
            band: Band::Normal,
            colon: true,
            paused: false,
            warned: false,
            laps: Vec::new(),
        };
        for area in [
            IRect::new(0, 0, 1920, 1080),
            IRect::new(0, 0, 1080, 1920),
            IRect::new(100, 50, 3840, 1600),
            IRect::new(0, 0, 640, 200),
        ] {
            let (fills, msg) = clock_fills(&face, area);
            let digits_bottom = fills.iter().map(|f| f.rect.bottom()).max().unwrap();
            let digit_h = digits_bottom - fills.iter().map(|f| f.rect.y).min().unwrap();
            assert!(msg.y >= digits_bottom, "{area:?}: under the digits");
            assert!(msg.bottom() <= area.bottom(), "{area:?}: inside the area");
            // About two thirds of the digits' height, unless the area ends first.
            assert!(
                msg.h >= digit_h / 2 || msg.bottom() == area.bottom(),
                "{area:?}: {msg:?} too small for digits {digit_h} tall"
            );
        }
    }

    #[test]
    fn a_stopwatch_counts_up_pauses_and_resets() {
        assert_eq!(parse_typed("0"), Some(ClockMode::Stopwatch));
        assert_eq!(parse_typed("00"), None);
        let mut c = Clock::new(ClockMode::Stopwatch);
        assert_eq!(c.face(at(100, 0)).digits, "00:00", "before Start");
        c.start(at(100, 0));
        assert_eq!(c.face(at(165, 0)).digits, "01:05");
        assert_eq!(c.face(at(100 + 3725, 0)).digits, "1:02:05");
        // Paused: yellow, held; resumed where it was.
        c.toggle_pause(at(130, 0));
        let f = c.face(at(500, 0));
        assert!(f.paused && f.band == Band::Paused && f.digits == "00:30");
        c.toggle_pause(at(500, 0));
        assert_eq!(c.face(at(510, 0)).digits, "00:40");
        // −1 +1 −5 +10 don't move it (its laps would no longer add up).
        c.lap(at(505, 0));
        c.adjust(60, at(510, 0));
        c.adjust(-300, at(510, 0));
        assert_eq!(c.face(at(510, 0)).digits, "00:40");
        assert_eq!(c.laps, vec![35]);
        // No zero, no warning, no bells.
        assert!(!c.reached_zero(0, 10_000) && !c.reached_warning(0, 10_000));
        assert!(!c.face(at(9_000, 0)).warned);
        c.reset();
        assert_eq!(c.face(at(9_000, 0)).digits, "00:00");
    }

    #[test]
    fn a_stopwatch_counts_laps_from_the_last() {
        let mut c = Clock::new(ClockMode::Stopwatch);
        c.lap(at(10, 0));
        assert!(c.laps.is_empty(), "not started: no lap");
        c.start(at(100, 0));
        c.lap(at(213, 0));
        c.lap(at(323, 0));
        c.lap(at(435, 0));
        assert_eq!(c.laps, vec![113, 110, 112]);
        let f = c.face(at(440, 0));
        assert_eq!(f.laps, vec!["1:52", "1:50", "1:53"], "newest first");
        assert_eq!(lap_text(3725), "1:02:05");
        // Drawn above the count, in the digits' colour.
        if crate::glyphs::test_font() {
            let art = clock_art(&f, IRect::new(0, 0, 1920, 1080));
            let laps: Vec<&ClockGlyph> = art
                .glyphs
                .iter()
                .filter(|g| g.kind == GlyphKind::Lap)
                .collect();
            assert!(!laps.is_empty());
            assert!(
                laps.iter()
                    .all(|g| g.mask.rect.bottom() <= art.digits.y && g.rgb == f.band.rgb())
            );
        }
        // Reset clears them.
        c.reset();
        assert!(c.laps.is_empty());
    }

    #[test]
    fn a_countdown_stopped_at_zero_is_not_paused() {
        let mut c = Clock::new(ClockMode::Minutes { secs: 60 });
        c.start(at(0, 0));
        c.paused_at = c.ends_at;
        let f = c.face(at(70, 0));
        assert_eq!(f.digits, "00:00");
        assert!(!f.paused);
        assert_eq!(f.band, Band::Warning);
    }

    #[test]
    fn a_message_alone_is_centered() {
        if !crate::glyphs::test_font() {
            return;
        }
        for area in [
            IRect::new(0, 0, 1920, 1080),
            IRect::new(100, 50, 1080, 1920),
        ] {
            let line = message_alone(area);
            let mid = line.y + line.h / 2;
            assert!(
                (mid - (area.y + area.h / 2)).abs() <= 1,
                "{area:?}: {line:?}"
            );
            assert!(line.h > 12 && line.bottom() <= area.bottom());
        }
    }

    #[test]
    fn overtimes_plus_stays_on_screen_beside_the_digits() {
        if !crate::glyphs::test_font() {
            return;
        }
        let face = Face {
            digits: "88:88".into(),
            plus: true,
            band: Band::Over,
            colon: true,
            paused: false,
            warned: false,
            laps: Vec::new(),
        };
        for area in [
            IRect::new(0, 0, 1920, 1080),
            IRect::new(0, 0, 1080, 1920),
            IRect::new(0, 0, 640, 480),
        ] {
            let art = clock_art(&face, area);
            let left = art.glyphs.iter().map(|g| g.mask.rect.x).min().unwrap();
            let right = art
                .glyphs
                .iter()
                .map(|g| g.mask.rect.right())
                .max()
                .unwrap();
            assert!(
                left >= area.x - 1 && right <= area.right() + 1,
                "{area:?}: on screen"
            );
            // The + is left of the digits, close by.
            let plus = art
                .glyphs
                .iter()
                .find(|g| g.kind == GlyphKind::Plus)
                .unwrap()
                .mask
                .rect;
            assert!(
                plus.right() <= art.digits.x + 1,
                "{area:?}: left of the digits"
            );
            assert!(
                art.digits.x - plus.right() < art.digits.h / 4,
                "{area:?}: the + sits right by the digits"
            );
        }
    }

    #[test]
    fn digits_stay_put_as_they_change() {
        if !crate::glyphs::test_font() {
            return;
        }
        let area = IRect::new(0, 0, 1920, 1080);
        let face = |d: &str, plus| Face {
            digits: d.into(),
            plus,
            band: Band::Normal,
            colon: true,
            paused: false,
            warned: false,
            laps: Vec::new(),
        };
        // Tabular figures: every digit in the same cell, so the row and the colon don't
        // move as the digits change.
        let ones = clock_art(&face("11:11", false), area);
        let eights = clock_art(&face("88:88", false), area);
        assert_eq!(ones.digits, eights.digits);
        let colon = |a: &ClockArt| {
            a.glyphs
                .iter()
                .find(|g| g.kind == GlyphKind::Colon)
                .unwrap()
                .mask
                .rect
        };
        assert_eq!(colon(&ones), colon(&eights));
        // The + hangs left; the digits and the message line don't move.
        let with_plus = clock_art(&face("00:42", true), area);
        let without = clock_art(&face("00:42", false), area);
        assert_eq!(with_plus.digits, without.digits);
        assert_eq!(with_plus.message, without.message);
        assert_eq!(with_plus.glyphs.len(), without.glyphs.len() + 1);
        for g in &without.glyphs {
            assert!(with_plus.glyphs.contains(g));
        }
    }

    #[test]
    fn the_colon_and_plus_are_centered_on_the_digits() {
        if !crate::glyphs::test_font() {
            return;
        }
        let area = IRect::new(0, 0, 1000, 500);
        let face = Face {
            digits: "12:34".into(),
            plus: true,
            band: Band::Over,
            colon: true,
            paused: false,
            warned: false,
            laps: Vec::new(),
        };
        let art = clock_art(&face, area);
        let mid = art.digits.y * 2 + art.digits.h;
        // Its ink's middle (the mask has a pixel of room each side).
        for kind in [GlyphKind::Colon, GlyphKind::Plus] {
            let r = art
                .glyphs
                .iter()
                .find(|g| g.kind == kind)
                .unwrap()
                .mask
                .rect;
            let ink_mid = r.y * 2 + r.h;
            assert!(
                (ink_mid - mid).abs() <= 3,
                "{kind:?}: {r:?} vs {:?}",
                art.digits
            );
        }
    }

    #[test]
    fn long_names_lose_their_middle() {
        assert_eq!(short_name("sunset.png", 20), "sunset.png");
        let s = short_name("my-long-wallpaper-for-the-stage-final-v2.png", 26);
        assert_eq!(s.chars().count(), 26);
        assert!(
            s.starts_with("my-long-wallp") && s.ends_with("final-v2.png"),
            "{s}"
        );
        assert!(s.contains('…'));
    }

    #[test]
    fn masks_leave_the_right_area() {
        // 16:9 on 16:10: bars top and bottom.
        let v = Mask::Aspect { w: 16, h: 9 }.visible(1920, 1200);
        assert_eq!(v, IRect::new(0, 60, 1920, 1080));
        assert_eq!(Mask::Aspect { w: 16, h: 9 }.bars(1920, 1200).len(), 2);
        // 4:3 on 16:9: bars left and right.
        let v = Mask::Aspect { w: 4, h: 3 }.visible(1920, 1080);
        assert_eq!(v, IRect::new(240, 0, 1440, 1080));
        let e = Mask::Edges {
            left: 0.1,
            top: 0.0,
            right: 0.0,
            bottom: 0.9,
        };
        assert_eq!(e.visible(1000, 1000), IRect::new(100, 0, 900, 550));
    }

    #[test]
    fn layers_pattern_wins_blackout_wins_all() {
        let now = at(0, 0);
        let mut s = Screen {
            clock: Some(Clock::new(ClockMode::Clock)),
            ..Default::default()
        };
        assert!(s.takes_input());
        let has_font = crate::glyphs::test_font();
        let with_clock = compose(&s, 64, 36, None, now).unwrap();
        if has_font {
            assert!(with_clock.chunks(4).any(|p| p[0] == 255), "white digits");
        }
        s.pattern = Some(Pattern::Gray50);
        let grey = compose(&s, 64, 36, None, now).unwrap();
        assert!(grey.chunks(4).all(|p| p == [128, 128, 128, 255]));
        s.blackout = true;
        let black = compose(&s, 64, 36, None, now).unwrap();
        assert!(black.chunks(4).all(|p| p == [0, 0, 0, 255]));
        let mask_only = Screen {
            mask: Some(Mask::Aspect { w: 1, h: 1 }),
            ..Default::default()
        };
        assert!(!mask_only.takes_input(), "a mask alone lets clicks through");
        assert!(compose(&Screen::default(), 4, 4, None, now).is_none());
    }

    #[test]
    fn a_virtual_screen_shows_its_own_layers_or_those_it_follows() {
        let mut show = Show::default();
        show.update("A", |s| s.message = "On stage".into());
        show.add_virtual();
        show.update("V1", |s| s.message = "Wrap up".into());
        show.set_audience("V1", true);
        assert_eq!(show.source("V1"), "V1");
        assert_eq!(show.source("A"), "A");
        show.virtual_screens[0].follows = Some("A".into());
        assert_eq!(show.source("V1"), "A");
        // Taken out, nothing of it is left for the next one with its number.
        show.remove_virtual(1);
        assert!(show.virtual_screen("V1").is_none());
        assert!(show.screen("V1").is_clear() && !show.is_audience("V1"));
        // A reset takes them out, black or not.
        show.add_virtual();
        show.update("V1", |s| s.blackout = true);
        show.keep_only_blackouts();
        assert_eq!(show, Show::default());
    }

    #[test]
    fn a_device_gets_a_virtual_screen_as_it_joins() {
        let mut show = Show::default();
        let ids = |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).into()).collect() };
        let follows = |show: &Show, id: &str| show.virtual_screen(id).unwrap().follows.clone();
        // Nothing for the audience yet: none.
        assert_eq!(show.screen_for_device(None, &[], None), None);
        assert!(show.virtual_screens.is_empty());
        // A new one, with the audience's display. It keeps it, shared or not.
        let a = show.screen_for_device(None, &[], Some("HALL"));
        assert_eq!(a.as_deref(), Some("V1"));
        assert_eq!(follows(&show, "V1").as_deref(), Some("HALL"));
        let kept = ids(&["V1"]);
        assert_eq!(show.screen_for_device(Some("V1"), &kept, None), a);
        // One that had a display: a new one that duplicates it.
        let real = show.screen_for_device(Some("SIDE"), &kept, Some("HALL"));
        assert_eq!(real.as_deref(), Some("V2"));
        assert_eq!(follows(&show, "V2").as_deref(), Some("SIDE"));
        // A free one goes to the next to join, as it is, while the audience sees what it
        // duplicates; one kept for a device doesn't.
        show.set_audience("HALL", true);
        let shut = show.clone().screen_for_device(None, &kept, Some("HALL"));
        assert_eq!(shut.as_deref(), Some("V3"));
        show.set_audience("SIDE", true);
        let next = show.screen_for_device(None, &kept, Some("HALL"));
        assert_eq!(next.as_deref(), Some("V2"));
        assert_eq!(follows(&show, "V2").as_deref(), Some("SIDE"));
        // Nor does one with something private on it, unless the audience sees it.
        show.virtual_screens[1].follows = None;
        show.update("V2", |s| s.message = "Wrap up".into());
        let next = show.screen_for_device(None, &kept, Some("HALL"));
        assert_eq!(next.as_deref(), Some("V3"));
        show.set_audience("V2", true);
        let next = show.screen_for_device(Some("V9"), &ids(&["V1", "V3"]), Some("HALL"));
        assert_eq!(next.as_deref(), Some("V2"));
        // No room: the display itself.
        while show.add_virtual().is_some() {}
        let all: Vec<String> = show.virtual_screens.iter().map(VirtualScreen::id).collect();
        let full = show.screen_for_device(None, &all, Some("HALL"));
        assert_eq!(full.as_deref(), Some("HALL"));
        let full = show.screen_for_device(Some("HALL"), &all, None);
        assert_eq!(full.as_deref(), Some("HALL"));
    }

    #[test]
    fn a_virtual_screen_stands_as_its_device() {
        let mut show = Show::default();
        let id = show.add_virtual_of(None).unwrap();
        let turn = |show: &Show| show.virtual_screen(&id).unwrap().rotation;
        assert!(!show.stand(&id, false), "it's landscape already");
        // With something on it since, it's still turned for the next device.
        show.update(&id, |s| s.message = "Wrap up".into());
        assert!(show.stand(&id, true));
        assert_eq!(turn(&show), Rotation::Portrait);
        show.update(&id, |s| s.message.clear());
        assert!(show.is_untouched(&show.virtual_screens[0]));
        // Turned on the PC, also back to landscape, it stays so until a device is turned.
        for rotation in [Rotation::Portrait, Rotation::Landscape] {
            let v = &mut show.virtual_screens[0];
            (v.rotation, v.turned_by) = (rotation, TurnedBy::Person);
            assert!(!show.stand(&id, !rotation.is_portrait()));
            assert!(!show.is_untouched(&show.virtual_screens[0]));
            show.let_turn(&id);
            assert!(show.stand(&id, !rotation.is_portrait()));
        }
        assert!(!show.stand("V9", true));
    }

    #[test]
    fn an_untouched_virtual_screen_has_nothing_to_lose() {
        let mut show = Show::default();
        show.add_virtual();
        show.virtual_screens[0].follows = Some("HALL".into());
        assert!(show.is_untouched(&show.virtual_screens[0]));
        show.update("V1", |s| s.message = "Wrap up".into());
        assert!(!show.is_untouched(&show.virtual_screens[0]));
        show.update("V1", |s| s.message.clear());
        assert!(show.is_untouched(&show.virtual_screens[0]));
        show.virtual_screens[0].name = "Lectern".into();
        assert!(!show.is_untouched(&show.virtual_screens[0]));
    }

    #[test]
    fn show_round_trips_and_drops_clear_screens() {
        let mut show = Show::default();
        show.update("A", |s| {
            s.pattern = Some(Pattern::Grid);
            s.mask = Some(Mask::Aspect { w: 16, h: 9 });
            let mut c = Clock::new(ClockMode::Minutes { secs: 900 });
            c.start(at(100, 0));
            s.clock = Some(c);
            s.message = "Q&A".into();
            s.mask_white = true;
            s.media_white = true;
            s.timer_white = true;
        });
        // White bars chosen before there's a mask are kept, and draw nothing yet.
        show.update("D", |s| s.mask_white = true);
        assert!(show.screen("D").is_clear());
        show.update("C", |s| s.message = "Doors open".into());
        show.update("B", |s| s.blackout = true);
        show.set_audience("B", true);
        show.last_edited = Some("A".into());
        show.update("B", |s| s.blackout = false);
        assert!(!show.screens.contains_key("B"), "nothing left on B");
        assert!(show.is_audience("B"));
        // A virtual screen of each kind.
        assert_eq!(show.add_virtual(), Some(1));
        assert_eq!(show.add_virtual(), Some(2));
        show.update("V1", |s| s.message = "Wrap up".into());
        show.virtual_screens[1].name = "Overflow".into();
        show.virtual_screens[1].rotation = crate::model::Rotation::PortraitFlipped;
        show.virtual_screens[1].follows = Some("A".into());
        let dir = std::env::temp_dir().join(format!("seraphim-show-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.show.toml");
        show.save(&path).unwrap();
        assert_eq!(Show::load(&path).show, show);
        // A countdown carries on across a restart: it counts from when it started.
        let back = Show::load(&path).show;
        let c = back.screen("A").clock.unwrap();
        assert_eq!(c.face(at(100 + 600, 0)).digits, "05:00");
        std::fs::write(&path, "not json").unwrap();
        let bad = Show::load(&path);
        assert_eq!(bad.show, Show::default());
        assert!(bad.writable, "moved aside, so a new one may be written");
        assert!(
            crate::settings::aside_path(&path, "bad").exists()
                || dir.join("seraphim.show.toml.bad").exists()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clearing_a_section_leaves_the_others_and_puts_it_in_preview() {
        let mut s = Screen {
            message: "Doors open".into(),
            clock: Some(Clock::new(ClockMode::Minutes { secs: 60 })),
            pattern: Some(Pattern::Grid),
            mask_white: true,
            mask: Some(Mask::Aspect { w: 16, h: 9 }),
            ..Default::default()
        };
        s.clear(Section::Timer);
        assert!(!s.has(Section::Timer));
        assert!(s.staged.get(Section::Timer));
        assert_eq!(s.pattern, Some(Pattern::Grid));
        s.clear(Section::Mask);
        assert!(s.mask.is_none() && !s.mask_white);
        assert!(!s.staged.get(Section::Pattern));
        // Each section's white goes with it when it's cleared Live, as the mask's does.
        let mut s = Screen {
            media_white: true,
            timer_white: true,
            ..Default::default()
        };
        s.clear(Section::Media);
        assert!(!s.media_white && s.timer_white);
        s.clear(Section::Timer);
        assert!(!s.timer_white);
    }

    #[test]
    fn preview_on_puts_only_empty_sections_in_preview() {
        let mut show = Show::default();
        show.update("A", |s| s.pattern = Some(Pattern::Grid));
        let before_a = show.screen("A").live();
        show.preview_empty(["A", "B"]);
        let a = show.screen("A");
        assert!(!a.staged.get(Section::Pattern), "what shows stays Live");
        for x in [Section::Timer, Section::Media, Section::Mask] {
            assert!(a.staged.get(x), "{x:?} was empty: in Preview");
        }
        assert_eq!(a.live(), before_a, "the screen doesn't change");
        // A screen with nothing on it: every section in Preview, and kept as such.
        let b = show.screen("B");
        assert!(Section::ALL.iter().all(|x| b.staged.get(*x)));
        assert!(b.live().is_clear(), "and nothing on its screen");
    }

    #[test]
    fn reset_with_nothing_waiting_takes_the_section_off_the_screen() {
        // The timer Live, then in Preview with another set up: the screen keeps the
        // first, and the mask's Live.
        let mut s = Screen {
            clock: Some(Clock::new(ClockMode::Minutes { secs: 900 })),
            timer_white: true,
            ..Screen::default()
        };
        s.to_preview(Section::Timer);
        s.clock = Some(Clock::new(ClockMode::Minutes { secs: 600 }));
        assert!(s.on_screen(Section::Timer));
        // First, what waits goes; the screen still shows the first.
        s.clear(Section::Timer);
        assert!(!s.has(Section::Timer) && s.on_screen(Section::Timer));
        assert!(s.timer_white, "kept while the screen shows it");
        // Again: off the screen, and the section stays in Preview.
        s.clear(Section::Timer);
        assert!(!s.on_screen(Section::Timer) && s.staged.get(Section::Timer));
        assert!(s.live().clock.is_none() && !s.timer_white);
        // Clearing what waits in Preview never takes anything off the screen.
        let mut t = Screen {
            mask: Some(Mask::Aspect { w: 4, h: 3 }),
            ..Screen::default()
        };
        t.to_preview(Section::Mask);
        t.clear_preview();
        assert!(t.on_screen(Section::Mask));
    }

    #[test]
    fn clearing_preview_leaves_the_screen_and_live_sections() {
        let mut s = Screen {
            pattern: Some(Pattern::Grid),
            mask: Some(Mask::Aspect { w: 16, h: 9 }),
            ..Default::default()
        };
        // The pattern shows; the mask goes to Preview (kept on the screen) and a clock
        // waits there.
        s.to_preview(Section::Mask);
        s.mask = Some(Mask::Aspect { w: 4, h: 3 });
        s.to_preview(Section::Timer);
        s.clock = Some(Clock::new(ClockMode::Clock));
        let on_screen = s.live();
        s.clear_preview();
        assert_eq!(s.live(), on_screen, "the screen doesn't change");
        assert_eq!(s.pattern, Some(Pattern::Grid), "a Live section stays");
        assert!(
            !s.has(Section::Timer) && !s.has(Section::Mask),
            "Preview empty"
        );
        assert!(s.staged.get(Section::Timer) && s.staged.get(Section::Mask));
    }

    #[test]
    fn clear_all_empties_the_screen_and_keeps_black() {
        // A pattern Live, a mask Live with another waiting in Preview, a clock waiting,
        // whites set, Black on.
        let mut s = Screen {
            pattern: Some(Pattern::Grid),
            mask: Some(Mask::Aspect { w: 16, h: 9 }),
            mask_white: true,
            timer_white: true,
            blackout: true,
            ..Default::default()
        };
        s.to_preview(Section::Mask);
        s.mask = Some(Mask::Aspect { w: 4, h: 3 });
        s.to_preview(Section::Timer);
        s.clock = Some(Clock::new(ClockMode::Clock));
        // Clear All with Preview on: emptied, then every section in Preview.
        s.keep_only_blackout();
        s.stage_all(true);
        assert!(s.blackout, "Black stays");
        assert!(!s.mask_white && !s.timer_white, "the whites back to black");
        assert_eq!(s.staged, Staged::all(true), "every section in Preview");
        assert!(!s.holds_in_preview(), "nothing waits: {s:?}");
        let mut shown = s.live();
        shown.blackout = false;
        assert!(shown.is_clear(), "nothing on the screen: {shown:?}");
        // With Preview off the sections go back Live: a clear screen, but for Black.
        s.stage_all(false);
        s.blackout = false;
        assert!(s.is_clear(), "{s:?}");
    }

    /// Picking another picture while a screen's Media waits in Preview changes only what
    /// waits: the screen keeps the one it shows.
    #[test]
    fn a_picture_picked_in_preview_waits() {
        let media = |path: &str| Media {
            path: path.into(),
            ..Media::picked()
        };
        let mut show = Show::default();
        // Screen a: Live, showing whatever is picked (an older show: no name).
        show.update("a", |s| s.media = Some(media("")));
        // Screen b: its Media in Preview, the screen showing it.
        show.update("b", |s| {
            s.media = Some(media(""));
            s.to_preview(Section::Media);
            s.media = Some(media(""));
        });
        // Screen c has a picture of its own.
        show.update("c", |s| s.media = Some(media("three.png")));
        show.media_picked("two.png", "one.png", |id| id != "c");
        assert_eq!(show.live("c").media.unwrap().path, "three.png", "its own");
        assert!(
            !format!("{:?}", show.screen("a")).contains("two.png"),
            "no path in Debug"
        );
        assert_eq!(
            show.live("a").media.unwrap().path,
            "two.png",
            "Live: the new one"
        );
        assert_eq!(
            show.live("b").media.unwrap().path,
            "one.png",
            "Preview: kept"
        );
        assert_eq!(
            show.screen("b").media.unwrap().path,
            "two.png",
            "what waits"
        );
        show.update("b", |s| s.go_live(Section::Media));
        assert_eq!(show.live("b").media.unwrap().path, "two.png");
    }

    /// A show saved before media was per screen has only its name and fit.
    #[test]
    fn media_saved_without_its_look_is_told_apart() {
        let mut show = Show::default();
        show.update("a", |s| s.media = Some(Media::picked()));
        let text = crate::tomlfile::to_string(&show).unwrap();
        let read = |t: &str| {
            let show: Show = crate::tomlfile::from_str(t).unwrap();
            show.screen("a").media.unwrap()
        };
        assert!(read(&text).saved_per_screen());
        let older: String = text
            .lines()
            .filter(|l| !l.starts_with("scale_pct"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_ne!(older, text);
        assert!(!read(&older).saved_per_screen());
    }

    #[test]
    fn at_start_the_others_match_the_last_edited() {
        let mut show = Show::default();
        show.update("a", |s| s.message = "Back soon".into());
        show.update("b", |s| {
            s.pattern = Some(Pattern::Grid);
            s.blackout = true;
        });
        show.update("away", |s| s.pattern = Some(Pattern::Grid));
        let before = show.clone();
        let here = ["a".to_owned(), "b".to_owned(), "new".to_owned()];
        // None known, or one that isn't connected: nothing changes.
        show.match_last_edited(&here);
        assert_eq!(show, before);
        show.last_edited = Some("away".into());
        show.match_last_edited(&here);
        assert_eq!(show.screens, before.screens);
        show.last_edited = Some("a".into());
        show.match_last_edited(&here);
        assert_eq!(show.screen("new"), show.screen("a"));
        assert_eq!(show.screen("b").message, "Back soon");
        assert_eq!(show.screen("b").pattern, None);
        assert!(show.screen("b").blackout, "its own");
        assert_eq!(show.screen("away"), before.screen("away"));
    }

    #[test]
    fn handed_over_the_last_edited_goes_along_only_with_its_layers() {
        let mut show = Show::default();
        show.update("planned", |s| s.message = "Back soon".into());
        show.last_edited = Some("planned".into());
        let mut own = show.clone();
        show.hand_over("planned", "real");
        assert_eq!(show.last_edited.as_deref(), Some("real"));
        assert_eq!(show.screen("real").message, "Back soon");
        // One keeping its own layers isn't what the others should match.
        own.update("real", |s| s.pattern = Some(Pattern::Grid));
        own.update("other", |s| s.message = "Back soon".into());
        own.hand_over("planned", "real");
        own.match_last_edited(&["real".to_owned(), "other".to_owned()]);
        assert_eq!(own.screen("other").message, "Back soon");
        assert_eq!(own.screen("other").pattern, None);
    }

    #[test]
    fn handed_layers_a_clear_last_edited_screen_is_no_longer_it() {
        let mut show = Show::default();
        show.update("planned", |s| s.message = "Old".into());
        show.last_edited = Some("real".into());
        show.hand_over("planned", "real");
        show.match_last_edited(&["real".to_owned(), "other".to_owned()]);
        assert_eq!(show.screen("real").message, "Old");
        assert_eq!(show.screen("other"), Screen::default(), "left clear");
    }

    #[test]
    fn when_the_last_edited_leaves_one_that_matches_stands_for_it() {
        let mut show = Show::default();
        show.update("odd", |s| s.pattern = Some(Pattern::Grid));
        show.update("a", |s| s.message = "Back soon".into());
        show.update("b", |s| {
            s.message = "Back soon".into();
            s.blackout = true;
        });
        show.last_edited = Some("a".into());
        let ids = |l: &[&str]| l.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        show.last_edited_left(&ids(&["odd", "b", "a"]));
        assert_eq!(show.last_edited.as_deref(), Some("a"), "still there");
        show.last_edited_left(&ids(&["odd"]));
        assert_eq!(show.last_edited.as_deref(), Some("a"), "none matches it");
        show.last_edited_left(&ids(&["odd", "b"]));
        assert_eq!(show.last_edited.as_deref(), Some("b"));
        // Another connected while Seraphim was closed matches it at the next start.
        show.match_last_edited(&ids(&["b", "new"]));
        assert_eq!(show.screen("new").message, "Back soon");
    }

    #[test]
    fn synced_screens_match_but_for_the_blackout() {
        let mut from = Screen {
            blackout: true,
            media: Some(Media::picked()),
            clock: Some(Clock::new(ClockMode::Clock)),
            message: "Back soon".into(),
            mask_white: true,
            ..Screen::default()
        };
        from.to_preview(Section::Media);
        let mut to = Screen {
            pattern: Some(Pattern::Grid),
            ..Screen::default()
        };
        to.take_sections(&from);
        assert!(!to.blackout);
        to.blackout = true;
        assert_eq!(to, from);
    }

    /// `off` while the section waits in Next takes it off the screen too, not only what
    /// waits (going Live used to put the screen's own back).
    #[test]
    fn switched_off_in_next_leaves_the_screen() {
        let mut s = Screen {
            pattern: Some(Pattern::Grid),
            clock: Some(Clock::new(ClockMode::Clock)),
            ..Screen::default()
        };
        s.to_preview(Section::Pattern);
        s.pattern = Some(Pattern::White);
        s.switch_off(Section::Pattern);
        assert!(s.live().pattern.is_none() && s.pattern.is_none());
        assert!(!s.staged.pattern);
        // The timer: its clock goes from both; a message on the screen stays.
        s.message = "Doors".into();
        s.to_preview(Section::Timer);
        s.clock = Some(Clock::new(ClockMode::Stopwatch));
        s.switch_off(Section::Timer);
        let live = s.live();
        assert!(live.clock.is_none() && live.message == "Doors");
        // A message waiting in Next keeps waiting: off doesn't put it on the screen.
        s.to_preview(Section::Timer);
        s.message = "Later".into();
        s.switch_off(Section::Timer);
        assert_eq!(s.live().message, "Doors");
        assert!(s.staged.timer && s.message == "Later");
        // Live already: as before, the section emptied.
        let mut t = Screen {
            pattern: Some(Pattern::Grid),
            ..Screen::default()
        };
        t.switch_off(Section::Pattern);
        assert!(t.is_clear());
    }

    #[test]
    fn a_white_ground_turns_white_ink_black() {
        let now = at(0, 9 * 3600);
        let clock = Some(Clock::new(ClockMode::Clock));
        let timer = Screen {
            clock: clock.clone(),
            timer_white: true,
            ..Default::default()
        };
        assert_eq!(timer.background_rgb(), WHITE);
        assert_eq!(
            timer.ink(WHITE),
            BLACK,
            "white digits on white would vanish"
        );
        assert_eq!(timer.ink(RED), RED, "a colored band keeps its color");
        // The picture: the ground white, the digits black somewhere on it.
        let px = compose(&timer, 320, 180, None, now).expect("a clock draws");
        assert_eq!(&px[..4], &[255, 255, 255, 255], "the corner is the ground");
        // The digits need a font (none on a machine without one: only the ground then).
        if crate::glyphs::test_font() {
            let px = compose(&timer, 320, 180, None, now).expect("a clock draws");
            assert!(
                px.chunks_exact(4).any(|p| p[..3].iter().all(|&c| c < 64)),
                "dark digits"
            );
        }
        // Black by default; media decides the ground while it shows.
        let plain = Screen {
            clock,
            ..Default::default()
        };
        assert_eq!(plain.background_rgb(), BLACK);
        assert_eq!(plain.ink(WHITE), WHITE);
        let media = Screen {
            media: Some(Media {
                path: "a.png".into(),
                fit: crate::settings::ImageFit::Fit,
                looping: false,
                muted: false,
                position_secs: 0.0,
                paused: false,
                scale_pct: 140,
                offset: (-12, 30),
                rotation_deg: 90,
                flip: crate::settings::MediaFlip::Horizontal,
                volume_pct: 60,
                subtitles: crate::subtitles::Subtitles::Track(2),
            }),
            timer_white: true,
            ..Default::default()
        };
        assert_eq!(media.background_rgb(), BLACK, "the media's own ground");
        assert_eq!(
            media.ink(WHITE),
            BLACK,
            "the timer's white: black digits on it"
        );
        let media = Screen {
            timer_white: false,
            ..media
        };
        assert_eq!(media.ink(WHITE), WHITE);
        let media = Screen {
            timer_white: true,
            media_white: true,
            ..media
        };
        assert_eq!(media.background_rgb(), WHITE);
        // Each section's white is the screen's: Live keeps it with Preview held.
        let mut held = media.clone();
        held.to_preview(Section::Media);
        assert!(held.live().media_white && held.live().timer_white);
        // One changed for Next waits with it: the screen keeps its own until Live.
        held.media.clone_from(&media.media);
        held.media_white = false;
        assert!(held.live().media_white, "Live keeps white");
        assert!(!held.preview().media_white, "Next shows black");
        held.go_live(Section::Media);
        assert!(!held.live().media_white, "Live now black");
        // With nothing waiting, going Live keeps the screen's white.
        let mut kept = media.clone();
        kept.to_preview(Section::Media);
        kept.media = None;
        kept.media_white = false;
        kept.go_live(Section::Media);
        assert!(kept.media.is_some() && kept.media_white);
    }

    #[test]
    fn a_message_alone_is_the_timer_section() {
        let s = Screen {
            message: "Doors open".into(),
            ..Default::default()
        };
        assert!(!s.is_clear());
        assert!(s.has(Section::Timer));
        assert!(s.takes_input());
        let mut held = s.clone();
        held.staged.set(Section::Timer, true);
        assert!(
            held.live().message.is_empty(),
            "held in Preview with its section"
        );
        assert_eq!(s.live().message, "Doors open");
    }

    #[test]
    fn staged_sections_stay_off_the_screen() {
        let mut s = Screen {
            pattern: Some(Pattern::Grid),
            mask: Some(Mask::Aspect { w: 16, h: 9 }),
            clock: Some(Clock::new(ClockMode::Clock)),
            ..Default::default()
        };
        assert_eq!(s.live(), s, "new sections are Live");
        s.staged.set(Section::Pattern, true);
        s.staged.set(Section::Timer, true);
        let live = s.live();
        assert_eq!(live.pattern, None);
        assert_eq!(live.clock, None);
        assert_eq!(live.mask, Some(Mask::Aspect { w: 16, h: 9 }));
        assert!(live.staged.is_none());
        // Kept as set, to put Live later; saved and read back.
        assert!(s.has(Section::Pattern) && s.staged.get(Section::Pattern));
        let back: Screen = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        // Nothing in Preview isn't written.
        let plain = Screen::default();
        assert!(!serde_json::to_string(&plain).unwrap().contains("preview"));
        // Saved as `preview`.
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#""preview""#), "{json}");
        assert!(Staged::all(true).get(Section::Media));
    }

    #[test]
    fn preview_holds_the_next_thing_and_the_screen_keeps_its_own() {
        let grid = Some(Pattern::Grid);
        let mut s = Screen {
            pattern: grid,
            clock: Some(Clock::new(ClockMode::Minutes { secs: 600 })),
            message: "Doors open".into(),
            ..Default::default()
        };
        let before = s.live();
        // To Preview: the screen doesn't change, and the section starts empty.
        s.to_preview(Section::Pattern);
        s.to_preview(Section::Timer);
        assert_eq!(s.live(), before, "switching to Preview leaves the screen");
        assert!(!s.has(Section::Pattern) && !s.has(Section::Timer));
        assert!(s.on_screen(Section::Pattern) && !s.holds_in_preview());
        // Set up out of sight: still not on the screen, but in the Preview picture.
        s.pattern = Some(Pattern::ColorBars);
        assert_eq!(s.live().pattern, grid);
        assert_eq!(s.preview().pattern, Some(Pattern::ColorBars));
        assert_eq!(
            s.preview().message,
            "Doors open",
            "nothing waits in the timer"
        );
        // Saved and read back with what's on the screen.
        let back: Screen = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        // Live: what waited goes on the screen, and the section is Live again.
        s.go_live(Section::Pattern);
        assert_eq!(s.live().pattern, Some(Pattern::ColorBars));
        assert!(!s.staged.get(Section::Pattern));
        // Live with nothing waiting: the screen keeps its own, held by the section again.
        s.go_live(Section::Timer);
        assert_eq!(s.live().message, "Doors open");
        assert_eq!(s.message, "Doors open");
        assert!(s.staged.is_none() && s.on_air.is_empty());
    }

    #[test]
    fn what_happens_on_the_screen_leaves_what_waits_in_preview() {
        let mut s = Screen {
            pattern: Some(Pattern::Grid),
            media: Some(Media::picked()),
            clock: Some(Clock::new(ClockMode::Minutes { secs: 600 })),
            message: "Doors open".into(),
            ..Default::default()
        };
        for x in [Section::Pattern, Section::Media, Section::Timer] {
            s.to_preview(x);
        }
        s.pattern = Some(Pattern::ColorBars);
        let next = Clock::new(ClockMode::Minutes { secs: 60 });
        s.clock = Some(next.clone());
        // The arrow keys over the screen change the pattern it shows, not the next one.
        s.set_shown_pattern(Pattern::Noise);
        assert_eq!(s.live().pattern, Some(Pattern::Noise));
        assert_eq!(s.pattern, Some(Pattern::ColorBars));
        // The countdown stopped at zero is the one on the screen.
        s.shown_clock_mut().unwrap().paused_at = Some(5);
        assert_eq!(s.live().clock.unwrap().paused_at, Some(5));
        assert_eq!(s.clock, Some(next.clone()));
        // Esc on the screen: nothing left on it, and what's next still waits.
        s.take_off_screen(Section::Media);
        assert_eq!(s.live().media, None);
        s.window_closed();
        assert!(!s.live().takes_input(), "nothing opens the window again");
        assert_eq!(s.pattern, Some(Pattern::ColorBars));
        assert_eq!(s.clock, Some(next));
    }

    #[test]
    fn closing_the_window_empties_live_sections() {
        let mut s = Screen {
            pattern: Some(Pattern::Grid),
            clock: Some(Clock::new(ClockMode::Clock)),
            message: "Doors open".into(),
            mask: Some(Mask::Aspect { w: 16, h: 9 }),
            ..Default::default()
        };
        s.set_shown_pattern(Pattern::Noise);
        assert_eq!(s.pattern, Some(Pattern::Noise));
        s.window_closed();
        assert!(!s.live().takes_input(), "the message goes too");
        assert!(s.mask.is_some(), "the bars are windows of their own");
    }

    #[test]
    fn a_reset_in_preview_takes_only_what_waits() {
        let mut s = Screen {
            mask: Some(Mask::Aspect { w: 16, h: 9 }),
            mask_white: true,
            ..Default::default()
        };
        s.to_preview(Section::Mask);
        s.mask = Some(Mask::Aspect { w: 4, h: 3 });
        s.clear(Section::Mask);
        assert_eq!(s.live().mask, Some(Mask::Aspect { w: 16, h: 9 }));
        assert!(s.mask_white, "the screen's bars keep their colour");
        // Preview switched off with something waiting: thrown away, the screen as it was.
        let mut show = Show::default();
        show.update("a", |x| {
            *x = s.clone();
            x.media = Some(Media {
                path: "next.mp4".into(),
                fit: crate::settings::ImageFit::default(),
                looping: true,
                muted: true,
                position_secs: 0.0,
                paused: false,
                ..Media::picked()
            });
            x.staged.set(Section::Media, true);
        });
        assert!(show.holds_in_preview());
        show.drop_previews();
        assert_eq!(show.live("a").mask, Some(Mask::Aspect { w: 16, h: 9 }));
        assert_eq!(show.live("a").media, None);
        assert!(show.screen("a").staged.is_none() && show.screen("a").on_air.is_empty());
    }

    #[test]
    fn preview_switches_off_only_when_nothing_new_would_show() {
        let mut show = Show::default();
        // A section reset (empty, in Preview) and a pattern that's Live.
        show.update("a", |s| {
            s.pattern = Some(Pattern::Grid);
            s.clear(Section::Timer);
        });
        // A screen with only an empty section in Preview.
        show.update("b", |s| s.clear(Section::Media));
        assert!(!show.holds_in_preview());
        assert!(show.all_live());
        assert!(show.screen("a").staged.is_none());
        assert_eq!(show.live("a").pattern, Some(Pattern::Grid));
        assert!(!show.screens.contains_key("b"), "nothing left on it");
        // A mask set up out of sight: Preview stays, nothing changes.
        show.update("a", |s| {
            s.mask = Some(Mask::Aspect { w: 4, h: 3 });
            s.staged.set(Section::Mask, true);
        });
        assert!(show.holds_in_preview());
        let before = show.clone();
        assert!(!show.all_live());
        assert_eq!(show, before);
        // Switched off anyway: the waiting mask is thrown away, the Live pattern stays.
        show.drop_previews();
        assert!(!show.holds_in_preview());
        assert!(show.screen("a").staged.is_none());
        assert_eq!(show.live("a").mask, None);
        assert_eq!(show.live("a").pattern, Some(Pattern::Grid));
    }

    #[test]
    fn a_reset_keeps_only_blackouts() {
        let mut show = Show::default();
        show.update("dark", |s| {
            s.blackout = true;
            s.pattern = Some(Pattern::Grid);
            s.mask = Some(Mask::Aspect { w: 4, h: 3 });
        });
        show.update("lit", |s| s.pattern = Some(Pattern::Grid));
        show.set_audience("lit", true);
        show.keep_only_blackouts();
        assert!(show.audience.is_empty());
        assert!(!show.screens.contains_key("lit"));
        assert_eq!(
            show.screen("dark"),
            Screen {
                blackout: true,
                ..Screen::default()
            }
        );
    }

    #[test]
    fn short_countdowns_warn_later_and_a_paused_one_is_yellow() {
        let now = |unix| Now {
            unix,
            local_secs: 0,
        };
        let warn_at = |mins: i64| {
            let mut c = Clock::new(ClockMode::Minutes { secs: mins * 60 });
            c.start(now(0));
            // The first second it shows orange.
            (0..=mins * 60)
                .find(|t| c.face(now(*t)).band == Band::Warning)
                .map(|t| mins * 60 - t)
        };
        assert_eq!(warn_at(1), Some(30));
        assert_eq!(warn_at(2), Some(60));
        assert_eq!(warn_at(10), Some(120));
        assert_eq!(warn_at(15), Some(300));
        let mut c = Clock::new(ClockMode::Minutes { secs: 600 });
        c.start(now(0));
        c.toggle_pause(now(10));
        let f = c.face(now(20));
        assert!(f.paused && f.band == Band::Paused && f.band.rgb() == YELLOW);
        assert!(!f.warned);
        // Not started: not paused, just its length.
        assert!(
            !Clock::new(ClockMode::Minutes { secs: 600 })
                .face(now(0))
                .paused
        );
    }

    #[test]
    fn cue_marks_sit_centred_above_the_digits() {
        if !crate::glyphs::test_font() {
            return;
        }
        let face = Clock::new(ClockMode::Minutes { secs: 900 }).face(Now {
            unix: 0,
            local_secs: 0,
        });
        let area = IRect::new(0, 0, 1920, 1080);
        let art = clock_art(&face, area);
        let top = art.glyphs.iter().map(|g| g.mask.rect.y).min().unwrap();
        let marks = cue_marks(art.digits, area, 2);
        assert_eq!(marks.len(), 2);
        assert!(
            marks
                .iter()
                .all(|m| m.bottom() < top && m.y >= 0 && m.w == m.h)
        );
        let mid = (marks[0].x + marks[1].right()) / 2;
        assert!((mid - 960).abs() <= 1, "centred: {mid}");
        assert!(cue_marks(art.digits, area, 0).is_empty());
    }

    #[test]
    fn a_taken_over_screen_hands_its_show_and_role_on() {
        let mut show = Show::default();
        show.update("planned:1", |s| s.blackout = true);
        show.set_audience("planned:1", true);
        show.hand_over("planned:1", "DEL-1");
        assert!(show.screen("DEL-1").blackout);
        assert!(!show.screens.contains_key("planned:1"));
        assert!(show.is_audience("DEL-1"));
        assert!(!show.is_audience("planned:1"));
    }

    #[test]
    fn devices_get_audience_displays_and_virtual_screens() {
        let mut show = Show::default();
        show.set_audience("BEAMER", true);
        show.add_virtual();
        show.add_virtual();
        assert!(show.is_open_to_devices("BEAMER"));
        assert!(!show.is_open_to_devices("LAPTOP"));
        assert!(show.is_open_to_devices("V1"));
        // A copy is no way round it.
        show.virtual_screens[1].follows = Some("LAPTOP".into());
        assert!(!show.is_open_to_devices("V2"));
        show.set_audience("LAPTOP", true);
        assert!(show.is_open_to_devices("V2"));
    }
}
