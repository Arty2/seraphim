//! What each screen shows on top of its desktop, and which screens the audience sees.
//!
//! A clock or countdown, a mask, a test pattern, a blackout (docs/plan-v0.2.0.md §2.2),
//! and `show.json`, which brings it all back after a restart.
//!
//! Layers, bottom to top: media (or black under a clock), clock, mask. A test pattern
//! covers them all while it's on; a blackout covers everything. Pure: the time comes in
//! as an argument, and rendering is to BGRA pixels or rectangles, so it's tested here and
//! drawn by `seraphim-win` on the screen and by the app on the tiles.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::IRect;
use crate::patterns::Pattern;

/// `show.json`'s format version.
pub const SCHEMA_VERSION: u32 = 1;

/// The longest countdown: 99:59:59, all the digits show.
pub const MAX_COUNTDOWN_SECS: i64 = 100 * 3600 - 1;

/// When a countdown turns orange, by its length: (up to this many seconds
/// long, this many seconds left). Longer ones warn at [`LONG_WARN_SECS`].
pub const WARN_STEPS: [(i64, i64); 3] = [(60, 30), (2 * 60, 60), (10 * 60, 2 * 60)];
/// Orange from five minutes left, for countdowns over ten minutes.
pub const LONG_WARN_SECS: i64 = 5 * 60;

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
}

/// The most digits a typed countdown takes: four make a time of day.
pub const TYPED_DIGITS: usize = 4;

/// A countdown typed as digits.
///
/// One to three are minutes (`15` → 15:00), four are a 24-hour time to count down to (`1830` → until 18:30; `2400` is midnight). `18:30`
/// works too. `None` for anything else, or nothing to count.
pub fn parse_typed(s: &str) -> Option<ClockMode> {
    let s = s.trim();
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
}

impl Clock {
    /// A clock or countdown, not started (a countdown shows its full length until Start).
    pub fn new(mode: ClockMode) -> Self {
        Self {
            mode,
            ends_at: None,
            total_secs: 0,
            paused_at: None,
        }
    }

    /// Starts (or restarts) a countdown from `now`; the clock just runs.
    pub fn start(&mut self, now: Now) {
        self.paused_at = None;
        let length = match self.mode {
            ClockMode::Clock => {
                self.ends_at = None;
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
    /// past zero while counting. The clock doesn't change.
    pub fn adjust(&mut self, secs: i64, now: Now) {
        match (&mut self.mode, self.ends_at) {
            (ClockMode::Clock, _) => {}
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

    /// Back to the full length, stopped.
    pub fn reset(&mut self) {
        self.ends_at = None;
        self.paused_at = None;
    }

    /// Whether a countdown is counting now (started and not paused).
    pub fn running(&self) -> bool {
        self.ends_at.is_some() && self.paused_at.is_none()
    }

    /// Whether a running countdown reached zero after `from` and by `to`.
    ///
    /// Both are Unix seconds: the moment to ring its bells, seen once.
    pub fn reached_zero(&self, from: i64, to: i64) -> bool {
        self.running()
            && !matches!(self.mode, ClockMode::Clock)
            && self.ends_at.is_some_and(|end| from < end && end <= to)
    }

    /// Whether a running countdown turned to its warning (orange) after `from` and by `to`.
    ///
    /// Both are Unix seconds; not for one started already inside its warning.
    pub fn reached_warning(&self, from: i64, to: i64) -> bool {
        let warn = warn_secs(self.total_secs);
        self.running()
            && !matches!(self.mode, ClockMode::Clock)
            && self.total_secs > warn
            && self
                .ends_at
                .is_some_and(|end| from < end - warn && end - warn <= to)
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
                let warn_from = warn_secs(total);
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    /// Full path. Personal: never in Debug or logs.
    pub path: String,
    pub fit: crate::settings::ImageFit,
    /// Video only: start over at the end.
    pub looping: bool,
    /// Video only: no sound.
    pub muted: bool,
    /// Video only: where it was, seconds, to resume after a pause or a restart.
    pub position_secs: f64,
    pub paused: bool,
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
    /// The sections held on Stage: set up but not on the screen ([`Self::live`]).
    #[serde(
        default,
        rename = "preview",
        alias = "staged",
        skip_serializing_if = "Staged::is_none"
    )]
    pub staged: Staged,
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
    /// Its name in scripts and `show.json`: `timer`, `media`, `mask`, `pattern`.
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
    /// What the screen shows: its layers without the sections held on Stage.
    pub fn live(&self) -> Screen {
        let st = self.staged;
        Screen {
            blackout: self.blackout,
            pattern: self.pattern.filter(|_| !st.pattern),
            media: self.media.clone().filter(|_| !st.media),
            clock: self.clock.clone().filter(|_| !st.timer),
            message: if st.timer {
                String::new()
            } else {
                self.message.clone()
            },
            mask: self.mask.filter(|_| !st.mask),
            mask_white: self.mask_white,
            staged: Staged::default(),
        }
    }

    /// The mask bars' color: black, or white.
    pub fn mask_rgb(&self) -> [u8; 3] {
        if self.mask_white { WHITE } else { [0, 0, 0] }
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

    /// Nothing on it, and nothing held on Stage: the desktop shows.
    pub fn is_clear(&self) -> bool {
        !self.blackout
            && self.pattern.is_none()
            && self.media.is_none()
            && self.clock.is_none()
            && self.message.is_empty()
            && self.mask.is_none()
            && self.staged.is_none()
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

/// Serialises a pattern by its stable name (`colour_bars`), not its position.
mod pattern_name {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::patterns::Pattern;

    pub fn serialize<S: Serializer>(p: &Option<Pattern>, s: S) -> Result<S::Ok, S::Error> {
        match p {
            Some(p) => s.serialize_some(p.name()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Pattern>, D::Error> {
        let name: Option<String> = Option::deserialize(d)?;
        Ok(name.and_then(|n| Pattern::from_name(&n)))
    }
}

/// Every screen's layers and the audience marks, as saved in `show.json`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Show {
    /// By [`crate::model::MonitorKey::id`]; screens that aren't connected keep theirs for
    /// when they come back.
    #[serde(default)]
    pub screens: BTreeMap<String, Screen>,
    /// The screens the audience sees, by the same ids.
    #[serde(default)]
    pub audience: Vec<String>,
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
        if s.is_clear() && !s.mask_white {
            self.screens.remove(id);
        } else {
            self.screens.insert(id.to_owned(), s);
        }
    }

    /// Whether the audience sees screen `id`.
    pub fn is_audience(&self, id: &str) -> bool {
        self.audience.iter().any(|a| a == id)
    }

    /// Marks a screen as one the audience sees, or not.
    pub fn set_audience(&mut self, id: &str, on: bool) {
        self.audience.retain(|a| a != id);
        if on {
            self.audience.push(id.to_owned());
        }
    }

    /// Reads `show.json`. A missing file is an empty show. One that isn't a show (or is
    /// from a newer Seraphim) is renamed `.bad` (as `history.json` is) and gives an empty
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
        let file = serde_json::from_str::<serde_json::Value>(&text)
            .map(move_messages_out_of_clocks)
            .and_then(serde_json::from_value::<File>);
        match file {
            Ok(f) if f.schema_version <= SCHEMA_VERSION => Loaded {
                show: f.show,
                writable: true,
            },
            _ => empty(std::fs::rename(path, crate::settings::aside_path(path, "bad")).is_ok()),
        }
    }

    /// Writes `show.json` (atomically).
    ///
    /// # Errors
    ///
    /// When the file can't be written.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let file = File {
            schema_version: SCHEMA_VERSION,
            show: self.clone(),
        };
        let json = serde_json::to_string_pretty(&file).map_err(io::Error::other)?;
        crate::settings::write_atomic(path, json.as_bytes())
    }
}

/// Moves each screen's message from its clock (where v0.2 kept it) to the screen.
fn move_messages_out_of_clocks(mut file: serde_json::Value) -> serde_json::Value {
    let screens = file
        .pointer_mut("/screens")
        .and_then(serde_json::Value::as_object_mut);
    for screen in screens.into_iter().flat_map(|m| m.values_mut()) {
        let message = screen
            .pointer_mut("/clock")
            .and_then(serde_json::Value::as_object_mut)
            .and_then(|c| c.remove("message"));
        if let (Some(m), Some(s)) = (message, screen.as_object_mut()) {
            s.entry("message").or_insert(m);
        }
    }
    file
}

/// `show.json` as read, and whether it may be saved over.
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

/// The message's colour under the clock: a light grey, so it reads below the digits
/// without competing with them.
pub const MESSAGE_RGB: [u8; 3] = [0xa8, 0xa8, 0xa8];

/// A paused countdown's digits and PAUSED: Carbon yellow 30.
pub const YELLOW: [u8; 3] = [0xf1, 0xc2, 0x1b];

/// Where the Heads Up and Time's Up marks go above the digits [`clock_fills`] drew in `area`.
///
/// Squares a sixth of a digit tall, centered on the area as the digits are, a little
/// above them. `n` marks, each a little right of the one before and over it (drawn
/// after it), so two take little room; none when there are no digits.
pub fn cue_marks(fills: &[Fill], area: IRect, n: usize) -> Vec<IRect> {
    if n == 0 || fills.is_empty() {
        return Vec::new();
    }
    let top = fills.iter().map(|f| f.rect.y).min().unwrap_or(0);
    let bottom = fills.iter().map(|f| f.rect.bottom()).max().unwrap_or(0);
    let side = ((bottom - top) / CUE_MARK_PARTS).max(8);
    let gap = side / 2;
    let step = side * CUE_MARK_STEP / 100;
    let n = n as i32;
    let row = side + (n - 1) * step;
    let x0 = area.x + (area.w - row) / 2;
    let y = (top - gap - side).max(area.y);
    (0..n)
        .map(|i| IRect::new(x0 + i * step, y, side, side))
        .collect()
}

/// A cue mark's side, as a part of the digits' height.
const CUE_MARK_PARTS: i32 = 6;

/// How far right each cue mark sits of the one before, percent of its side: they
/// overlap.
const CUE_MARK_STEP: i32 = 55;

/// Room left free on each side of the digits for overtime's `+`, in digit heights: the
/// `+` (as wide as a digit, 1/2) and its gap (1/10). Less would let a long countdown's
/// `+` run off the screen.
const PLUS_ROOM: f32 = 0.6;

/// The share of the area's width the digits (with [`PLUS_ROOM`]) may take.
const DIGITS_OF_WIDTH: f32 = 0.96;

/// The share of the area's height the digits may take, leaving room for the marks above
/// and the message under them.
const DIGITS_OF_HEIGHT: i32 = 50;

/// The gap after each digit, as a part of the digits' height.
const DIGIT_GAP_PARTS: i32 = 5;

/// The clock's digits as rectangles, large and centred in `area`.
///
/// Seven-segment digits of one width (so nothing shifts as they change), colons as two
/// squares centred on the digits' height, and overtime's `+` hanging to the left without
/// moving the digits.
///
/// Also returns where the message line goes: under the digits, the same whether there's
/// a message or not.
pub fn clock_fills(face: &Face, area: IRect) -> (Vec<Fill>, IRect) {
    let (pieces, line) = clock_pieces(face, area);
    let fills = pieces
        .into_iter()
        .flat_map(|(piece, rgb)| {
            piece
                .rects()
                .into_iter()
                .map(move |rect| Fill { rect, rgb })
        })
        .collect();
    (fills, line)
}

/// The clock's shapes as [`clock_fills`] lays them out, each a whole, and where the
/// message line goes.
///
/// The digits' pointed segments, the colon's squares, the +'s arms: for drawing them as
/// shapes (a tile's small picture) rather than pixel rows.
pub fn clock_pieces(face: &Face, area: IRect) -> (Vec<(Piece, [u8; 3])>, IRect) {
    let chars: Vec<char> = face.digits.chars().collect();
    let digits = chars.iter().filter(|c| c.is_ascii_digit()).count() as i32;
    let colons = chars.len() as i32 - digits;
    // In units of the digit height: a digit is 0.5 wide plus its gap; a colon 0.3; and
    // room on each side for overtime's + (with its gap), so it's never off screen.
    let gap_units = 1.0 / DIGIT_GAP_PARTS as f32;
    let units_w = digits as f32 * (0.5 + gap_units) + colons as f32 * 0.3 + 2.0 * PLUS_ROOM;
    let by_width = (area.w as f32 * DIGITS_OF_WIDTH / units_w.max(1.0)) as i32;
    let by_height = area.h * DIGITS_OF_HEIGHT / 100;
    let h = by_width.min(by_height).max(8);
    let w = h / 2;
    let gap = h / DIGIT_GAP_PARTS;
    let colon_w = h * 3 / 10;
    let total = digits * (w + gap) - gap + colons * colon_w;
    let x0 = area.x + (area.w - total) / 2;
    // The marks above, the digits, and the message's text under them (its line is two
    // thirds of the digits' height, the text 80 % of that, centered in it), centered
    // together. The room is kept whether there's a message or not, so nothing moves.
    let marks = h / CUE_MARK_PARTS + h / (2 * CUE_MARK_PARTS);
    let block = marks + h + h / 4 + h * 3 / 5;
    let y = area.y + ((area.h - block) / 2).max(0) + marks;
    let rgb = face.band.rgb();
    let t = (h / 10).max(2);
    let mut out = Vec::with_capacity(chars.len() * 7 + 2);
    let mut x = x0;
    for c in &chars {
        if let Some(d) = c.to_digit(10) {
            out.extend(segments(d as u8, x, y, w, h, t).map(|piece| (piece, rgb)));
            x += w + gap;
        } else {
            if face.colon {
                let dot = t + t / 2;
                let cx = x + (colon_w - dot) / 2 - gap / 2;
                for fy in [y + h / 3 - dot / 2, y + 2 * h / 3 - dot / 2] {
                    out.push((Piece::Square(IRect::new(cx, fy, dot, dot)), rgb));
                }
            }
            x += colon_w;
        }
    }
    if face.plus {
        // As wide as a digit, its strokes as thick as theirs.
        let s = w;
        // Right beside the first digit (a stroke's width away), inside the area.
        let px = (x0 - s - t).max(area.x);
        let py = y + (h - s) / 2;
        // Its arms pointed, as the digits' segments are.
        out.push((
            Piece::Bar {
                x0: px,
                x1: px + s,
                top: py + (s - t) / 2,
                t,
            },
            rgb,
        ));
        out.push((
            Piece::Upright {
                y0: py,
                y1: py + s,
                left: px + (s - t) / 2,
                t,
            },
            rgb,
        ));
    }
    // Two thirds of the digits' height, kept inside the area (a long message is shrunk
    // to its width where it's drawn).
    let top = y + h + h / 4;
    let tall = (h * 2 / 3).min(area.bottom() - top).max(12);
    let message = IRect::new(area.x, top, area.w, tall);
    (out, message)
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
    };
    let (_, line) = clock_fills(&face, area);
    IRect::new(line.x, area.y + (area.h - line.h) / 2, line.w, line.h)
}

/// Segments a–g of each digit: a top, b top right, c bottom right, d bottom, e bottom
/// left, f top left, g middle.
const SEGMENTS: [u8; 10] = [
    0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111,
    0b1111111, 0b1101111,
];

/// A digit's rectangles in the box at `x`, `y`, `w`×`h`, strokes `t` thick.
///
/// Seven separate segments, as an LCD draws them: each ends in a point, its sides
/// slanting at 45°, so two meet at a corner along its diagonal with a small gap between
/// them. Each slanted segment is laid down as one-pixel rows (or columns), so the
/// slants are exact on the screen.
fn segments(d: u8, x: i32, y: i32, w: i32, h: i32, t: i32) -> impl Iterator<Item = Piece> {
    let bits = SEGMENTS[usize::from(d.min(9))];
    let g = (t / SEGMENT_GAP_PARTS).max(1);
    let half = h / 2;
    let tip = t / 2;
    let bar = |top: i32| Piece::Bar {
        x0: x + tip + g,
        x1: x + w - tip - g,
        top,
        t,
    };
    let upright = |y0: i32, y1: i32, left: i32| Piece::Upright { y0, y1, left, t };
    let segs = [
        bar(y),
        upright(y + tip + g, y + half - g, x + w - t),
        upright(y + half + g, y + h - tip - g, x + w - t),
        bar(y + h - t),
        upright(y + half + g, y + h - tip - g, x),
        upright(y + tip + g, y + half - g, x),
        bar(y + half - tip),
    ];
    segs.into_iter()
        .enumerate()
        .filter(move |(s, _)| bits & (1 << s) != 0)
        .map(|(_, piece)| piece)
}

/// One shape of the clock ([`clock_pieces`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// A square: a colon's dot.
    Square(IRect),
    /// A bar across from `x0` to `x1` (its points), `t` thick from `top`, its ends
    /// pointed at 45°.
    Bar { x0: i32, x1: i32, top: i32, t: i32 },
    /// An upright from `y0` to `y1` (its points), `t` wide from `left`, its ends pointed.
    Upright { y0: i32, y1: i32, left: i32, t: i32 },
}

impl Piece {
    /// The piece as rectangles to fill: itself for a square; one-pixel rows (or
    /// columns) for a pointed one, so its slants are exact on the screen.
    pub fn rects(self) -> Vec<IRect> {
        match self {
            Piece::Square(r) => vec![r],
            Piece::Bar { x0, x1, top, t } => pointed_bar(x0, x1, top, t),
            Piece::Upright { y0, y1, left, t } => pointed_upright(y0, y1, left, t),
        }
    }

    /// Its outline, corners in order (a square's four, a pointed piece's six), for
    /// drawing it as one shape.
    pub fn outline(self) -> Vec<(i32, i32)> {
        match self {
            Piece::Square(r) => vec![
                (r.x, r.y),
                (r.right(), r.y),
                (r.right(), r.bottom()),
                (r.x, r.bottom()),
            ],
            Piece::Bar { x0, x1, top, t } => {
                let (m, k) = (top + t / 2, t / 2);
                vec![
                    (x0, m),
                    (x0 + k, top),
                    (x1 - k, top),
                    (x1, m),
                    (x1 - k, top + t),
                    (x0 + k, top + t),
                ]
            }
            Piece::Upright { y0, y1, left, t } => {
                let (m, k) = (left + t / 2, t / 2);
                vec![
                    (m, y0),
                    (left + t, y0 + k),
                    (left + t, y1 - k),
                    (m, y1),
                    (left, y1 - k),
                    (left, y0 + k),
                ]
            }
        }
    }
}

/// A bar across from `x0` to `x1` (its points), `t` thick from `top`, in one-pixel rows.
fn pointed_bar(x0: i32, x1: i32, top: i32, t: i32) -> Vec<IRect> {
    (0..t)
        .filter_map(|r| {
            let inset = slant(r, t);
            let (a, b) = (x0 + inset, x1 - inset);
            (b > a).then(|| IRect::new(a, top + r, b - a, 1))
        })
        .collect()
}

/// An upright from `y0` to `y1` (its points), `t` wide from `left`, in one-pixel columns.
fn pointed_upright(y0: i32, y1: i32, left: i32, t: i32) -> Vec<IRect> {
    (0..t)
        .filter_map(|c| {
            let inset = slant(c, t);
            let (a, b) = (y0 + inset, y1 - inset);
            (b > a).then(|| IRect::new(left + c, a, 1, b - a))
        })
        .collect()
}

/// How far in from a segment's point its row (or column) `i` of `t` starts: none at its
/// middle, half its thickness at its edges (a 45° slant).
fn slant(i: i32, t: i32) -> i32 {
    ((2 * i + 1 - t).abs()) / 2
}

/// The gap between a digit's segments, as a part of their thickness.
const SEGMENT_GAP_PARTS: i32 = 3;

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
    let black = || {
        let mut b = vec![0u8; (w.max(1) * h.max(1) * 4) as usize];
        for px in b.chunks_exact_mut(4) {
            px[3] = 255;
        }
        b
    };
    if screen.blackout {
        return Some(black());
    }
    if let Some(p) = screen.pattern {
        return Some(crate::patterns::render(p, w, h));
    }
    let mut buf = media
        .filter(|m| m.len() == (w * h * 4) as usize)
        .unwrap_or_else(black);
    let visible = screen
        .mask
        .map_or(IRect::new(0, 0, w as i32, h as i32), |m| m.visible(w, h));
    if let Some(c) = &screen.clock {
        let (fills, _) = clock_fills(&c.face(now), visible);
        paint(&mut buf, w, &fills);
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
            "", "0", "000", "2460", "2401", "12345", "1a", "-5", "9:3", ":30", "25:00", "123:00",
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
        let face = Face {
            digits: "15:00".into(),
            plus: false,
            band: Band::Normal,
            colon: true,
            paused: false,
            warned: false,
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
        let face = Face {
            digits: "88:88".into(),
            plus: true,
            band: Band::Over,
            colon: true,
            paused: false,
            warned: false,
        };
        for area in [
            IRect::new(0, 0, 1920, 1080),
            IRect::new(0, 0, 1080, 1920),
            IRect::new(0, 0, 640, 480),
        ] {
            let (fills, _) = clock_fills(&face, area);
            let left = fills.iter().map(|f| f.rect.x).min().unwrap();
            let right = fills.iter().map(|f| f.rect.right()).max().unwrap();
            assert!(
                left >= area.x && right <= area.right(),
                "{area:?}: on screen"
            );
            // The + is the leftmost shape; the first digit starts close after it.
            let plus = fills.iter().min_by_key(|f| f.rect.x).unwrap().rect;
            let first_digit = fills
                .iter()
                .filter(|f| f.rect.x > plus.right())
                .map(|f| f.rect.x)
                .min()
                .unwrap();
            assert!(
                first_digit - plus.right() < plus.w,
                "{area:?}: the + sits right by the digits"
            );
        }
    }

    #[test]
    fn digits_stay_put_as_they_change() {
        let area = IRect::new(0, 0, 1920, 1080);
        let face = |d: &str, plus| Face {
            digits: d.into(),
            plus,
            band: Band::Normal,
            colon: true,
            paused: false,
            warned: false,
        };
        // 1 lights a subset of 8's segments: drawn at the same places, every digit is
        // as wide, and nothing moves as the digits change.
        let (ones, _) = clock_fills(&face("11:11", false), area);
        let (eights, _) = clock_fills(&face("88:88", false), area);
        assert!(ones.iter().all(|f| eights.contains(f)));
        // The segments don't touch: an LCD's.
        for (i, a) in eights.iter().enumerate() {
            for b in &eights[i + 1..] {
                assert!(a.rect.intersect(&b.rect).is_none(), "{a:?} and {b:?} touch");
            }
        }
        // The + hangs left; the digits don't move.
        let (with_plus, msg_a) = clock_fills(&face("00:42", true), area);
        let (without, msg_b) = clock_fills(&face("00:42", false), area);
        // The + is exactly two arms, a bar and an upright as long as a digit is wide,
        // crossing at their middles, left of the digits.
        let pieces = |plus| clock_pieces(&face("00:42", plus), area).0;
        let extra: Vec<Piece> = pieces(true)
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| !pieces(false).iter().any(|(q, _)| q == p))
            .collect();
        let first_x = without.iter().map(|f| f.rect.x).min().unwrap();
        match extra.as_slice() {
            [
                Piece::Bar { x0, x1, top, t },
                Piece::Upright {
                    y0,
                    y1,
                    left,
                    t: t2,
                },
            ] => {
                assert_eq!(x1 - x0, y1 - y0, "arms as long as each other");
                assert_eq!(t, t2);
                assert_eq!(x0 + (x1 - x0 - t) / 2, *left, "upright in the bar's middle");
                assert_eq!(y0 + (y1 - y0 - t) / 2, *top, "bar in the upright's middle");
                assert!(*x1 < first_x, "left of the digits");
            }
            other => panic!("the + is two arms, not {other:?}"),
        }
        assert_eq!(msg_a, msg_b, "the message line doesn't move either");
        for f in &without {
            assert!(with_plus.contains(f));
        }
    }

    #[test]
    fn colon_is_centred_on_the_digits() {
        let area = IRect::new(0, 0, 1000, 500);
        let face = Face {
            digits: "12:34".into(),
            plus: false,
            band: Band::Normal,
            colon: true,
            paused: false,
            warned: false,
        };
        let (fills, _) = clock_fills(&face, area);
        let top = fills.iter().map(|f| f.rect.y).min().unwrap();
        let bottom = fills.iter().map(|f| f.rect.bottom()).max().unwrap();
        // The two colon dots: the small squares.
        let dots: Vec<IRect> = fills
            .iter()
            .map(|f| f.rect)
            .filter(|r| r.w == r.h)
            .collect();
        assert_eq!(dots.len(), 2);
        let mid = (dots[0].y + dots[1].bottom()) / 2;
        assert!(
            (mid - (top + bottom) / 2).abs() <= 2,
            "{mid} vs {}",
            (top + bottom) / 2
        );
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
        let with_clock = compose(&s, 64, 36, None, now).unwrap();
        assert!(with_clock.chunks(4).any(|p| p[0] == 255), "white digits");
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
        });
        // White bars chosen before there's a mask are kept, and draw nothing yet.
        show.update("D", |s| s.mask_white = true);
        assert!(show.screen("D").is_clear());
        show.update("C", |s| s.message = "Doors open".into());
        show.update("B", |s| s.blackout = true);
        show.set_audience("B", true);
        show.update("B", |s| s.blackout = false);
        assert!(!show.screens.contains_key("B"), "nothing left on B");
        assert!(show.is_audience("B"));
        let dir = std::env::temp_dir().join(format!("seraphim-show-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("show.json");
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
                || dir.join("show.json.bad").exists()
        );
        // v0.2 kept the message in the clock: it moves to the screen.
        std::fs::write(
            &path,
            r#"{"schema_version":1,"screens":{"A":{"clock":{"mode":{"kind":"clock"},"ends_at":null,"total_secs":0,"paused_at":null,"message":"Q&A"}}}}"#,
        )
        .unwrap();
        let old = Show::load(&path).show;
        assert_eq!(old.screen("A").message, "Q&A");
        assert!(old.screen("A").clock.is_some());
        let _ = std::fs::remove_dir_all(&dir);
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
        // Nothing on Stage isn't written (older files read the same).
        let plain = Screen::default();
        assert!(!serde_json::to_string(&plain).unwrap().contains("preview"));
        // Saved as `preview`; an older `staged` reads the same.
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#""preview""#), "{json}");
        let old: Screen =
            serde_json::from_str(&json.replace(r#""preview""#, r#""staged""#)).unwrap();
        assert_eq!(old, s);
        assert!(Staged::all(true).get(Section::Media));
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
        let face = Clock::new(ClockMode::Minutes { secs: 900 }).face(Now {
            unix: 0,
            local_secs: 0,
        });
        let area = IRect::new(0, 0, 1920, 1080);
        let (fills, _) = clock_fills(&face, area);
        let top = fills.iter().map(|f| f.rect.y).min().unwrap();
        let marks = cue_marks(&fills, area, 2);
        assert_eq!(marks.len(), 2);
        assert!(
            marks
                .iter()
                .all(|m| m.bottom() < top && m.y >= 0 && m.w == m.h)
        );
        let mid = (marks[0].x + marks[1].right()) / 2;
        assert!((mid - 960).abs() <= 1, "centred: {mid}");
        assert!(cue_marks(&fills, area, 0).is_empty());
    }
}
