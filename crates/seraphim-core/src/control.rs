//! Asking the running Seraphim to act, from `seraphim-cli` (a Stream Deck button, a
//! script): black out a screen, show a pattern, mark an audience screen, run a countdown,
//! load a profile.
//!
//! One JSON request line, one JSON reply line, over a local named pipe that rejects
//! remote clients (`seraphim-win::instance`). The CLI itself still changes nothing: the
//! app does, by its usual rules. Pure: parsing and the wire format, tested here.

use serde::{Deserialize, Serialize};

use crate::focus::FocusTo;

/// Which screens a request is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// By display number, as Identify shows it.
    Number(u32),
    /// By monitor id (`seraphim-cli monitors`), or a virtual screen's (`V1`).
    Id(String),
    /// Every screen.
    All,
    /// The screens marked as the audience's.
    Audience,
    /// The one the open Show panel works on.
    Focused,
}

/// As it's typed: `9`, `A`, `all`, an id.
impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::Id(id) => f.write_str(
                &crate::virtuals::letter_of_id(id).map_or_else(|| id.clone(), |l| l.to_string()),
            ),
            Self::All => f.write_str("all"),
            Self::Audience => f.write_str("audience"),
            Self::Focused => f.write_str("focused"),
        }
    }
}

/// On, off, or the other way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    On,
    Off,
    Toggle,
}

impl Switch {
    /// What it asks for, given how things are `now`.
    pub fn wants(self, now: bool) -> bool {
        match self {
            Self::On => true,
            Self::Off => false,
            Self::Toggle => !now,
        }
    }
}

/// What to do with a screen's clock or countdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "do")]
pub enum Timer {
    /// A countdown of this many seconds, started now.
    Start {
        secs: i64,
    },
    /// A countdown to this time of day (minutes after midnight), started now.
    To {
        minute_of_day: u32,
    },
    /// The clock.
    Clock,
    /// A stopwatch, started now: counts up from 0:00.
    Stopwatch,
    /// Set, not started: a length, a time of day or a stopwatch waits for `Pause`
    /// (which starts it too); the clock runs at once.
    Set {
        mode: crate::show::ClockMode,
    },
    /// Adds seconds to the countdown (negative: takes them off).
    Adjust {
        secs: i64,
    },
    /// Pause, or resume.
    Pause,
    Reset,
    /// A running stopwatch's lap.
    Lap,
    Message {
        text: String,
    },
    /// The timer's ground white, or black; it goes neither Live nor off.
    White(Switch),
    /// Take it away.
    Off,
}

/// What a `sound` request does to its button: as its key (Ctrl+digit), as Ctrl+Shift,
/// or a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundAction {
    /// Plays it (a playlist: starts, then goes to the next entry).
    Play,
    /// A playlist's entry before (a stream, a single sound: stops).
    Back,
    /// Fades it out (every sound, with no button).
    Stop,
    /// Loop on or off: it plays again from the start when it ends.
    Loop(Switch),
}

/// How a screen's media plays and lies, for [`Request::MediaSet`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaChange {
    /// A video paused (`On`) or playing (`Off`).
    Pause(Switch),
    Loop(Switch),
    /// The video's own sound.
    Mute(Switch),
    /// The video's own volume, percent ([`crate::settings::VIDEO_VOLUME`]).
    Volume(u32),
    /// A video played on from here, ms from its start (at most its end).
    Seek(u32),
    Fit(crate::settings::ImageFit),
    /// The size on top of its fit, percent ([`crate::settings::IMAGE_SCALE`]).
    Size(u32),
    /// The ground round it white, or black.
    White(Switch),
    /// Moved from the centre, screen pixels right and down
    /// ([`crate::settings::MEDIA_OFFSET`]).
    Position {
        x: i32,
        y: i32,
    },
    /// Turned clockwise, degrees ([`crate::settings::ROTATION_DEG`]).
    Rotate(u32),
    Mirror(crate::settings::MediaFlip),
    /// A video's subtitles; a file by its full path, which is personal: never in logs.
    Subtitles(crate::subtitles::Subtitles),
}

/// What [`Request::Mask`] changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskChange {
    /// The largest area of this shape stays showing.
    Shape {
        w: u16,
        h: u16,
    },
    /// The bars white, or black.
    White(Switch),
    Off,
}

/// What `reset` clears; all three when none is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetPart {
    /// The Queue: display changes waiting for Apply (a loaded profile's too).
    Queue,
    /// What waits in the Show panel's Preview; Preview stays on or off as it was.
    Preview,
    /// Every blackout, the panic button's too (the sound it muted comes back).
    Blackouts,
}

/// What happens by itself as a countdown ends: the Show panel's three switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cue {
    /// The ding as the countdown turns orange.
    HeadsUp,
    /// The bells at zero.
    TimesUp,
    /// The screen fades to black at zero.
    FadeOut,
}

/// What `window` does to Seraphim's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowAction {
    /// The full window, in front (out of the tray or the widget).
    Show,
    /// Into the tray: no window.
    Hide,
    /// The small widget.
    Widget,
}

/// A monitor's control over DDC/CI that `brightness` and `contrast` set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DdcControl {
    Brightness,
    Contrast,
}

impl DdcControl {
    /// Its VCP code.
    pub fn vcp(self) -> u8 {
        match self {
            Self::Brightness => 0x10,
            Self::Contrast => 0x12,
        }
    }
}

/// The settings `setting` reads and changes, by the name it takes: the ones a script may
/// want and that can't lose anything.
pub const SETTINGS: &[&str] = &[
    "hide_from_capture",
    "maximize_across",
    "check_updates",
    "update_channel",
    "start_with_windows",
    "remember_geometry",
    "widget_transparent",
    "windows_follow",
    "fade_ms",
    "timer_warning_min",
    "keep_awake",
];

/// A setting `setting` reads, by its name in [`SETTINGS`], as JSON.
pub fn setting_get(s: &crate::settings::Settings, name: &str) -> Option<serde_json::Value> {
    use crate::settings::Choice;
    use serde_json::json;
    let w = &s.window;
    Some(match name {
        "hide_from_capture" => json!(w.hide_from_capture),
        "maximize_across" => json!(w.maximize_across),
        "check_updates" => json!(w.check_updates),
        "update_channel" => json!(w.update_channel.as_str()),
        "start_with_windows" => json!(w.start_with_windows),
        "remember_geometry" => json!(w.remember_geometry),
        "widget_transparent" => json!(w.widget_transparent),
        "windows_follow" => json!(w.windows_follow),
        "fade_ms" => json!(s.test_pattern.fade_ms),
        "timer_warning_min" => json!(s.show.timer_warning_min),
        "keep_awake" => json!(s.show.keep_awake),
        _ => return None,
    })
}

/// Sets a setting `setting` changes, from the word typed: on / off (true, false, 1, 0)
/// for a switch, a name for a choice, a number from its list for the rest.
///
/// # Errors
///
/// A name not in [`SETTINGS`], or a value it doesn't take; the message says which do.
pub fn setting_set(
    s: &mut crate::settings::Settings,
    name: &str,
    value: &str,
) -> Result<(), String> {
    use crate::settings::{Choice, UpdateChannel};
    let switch = |v: &str| match v {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        o => Err(format!("{o}: on or off")),
    };
    let one_of = |list: &[u32], unit: &str| {
        let typed = value.parse::<u32>().ok();
        typed.filter(|v| list.contains(v)).ok_or_else(|| {
            let all: Vec<String> = list.iter().map(u32::to_string).collect();
            format!("{value}: {} ({unit})", all.join(", "))
        })
    };
    let w = &mut s.window;
    match name {
        "hide_from_capture" => w.hide_from_capture = switch(value)?,
        "maximize_across" => w.maximize_across = switch(value)?,
        "check_updates" => w.check_updates = switch(value)?,
        "start_with_windows" => w.start_with_windows = switch(value)?,
        "remember_geometry" => w.remember_geometry = switch(value)?,
        "widget_transparent" => w.widget_transparent = switch(value)?,
        "windows_follow" => w.windows_follow = switch(value)?,
        "update_channel" => {
            w.update_channel = UpdateChannel::from_str(value).ok_or_else(|| {
                let names: Vec<&str> = UpdateChannel::ALL.iter().map(|(_, n)| *n).collect();
                format!("{value}: {}", names.join(" or "))
            })?;
            w.update_channel_picked = true;
        }
        "keep_awake" => s.show.keep_awake = switch(value)?,
        "fade_ms" => {
            s.test_pattern.fade_ms = one_of(crate::settings::FADE_MS, "milliseconds")?;
        }
        "timer_warning_min" => {
            let list = crate::settings::TIMER_WARNING_MIN;
            s.show.timer_warning_min = one_of(list, "minutes; 0: automatic")?;
        }
        o => return Err(format!("{o}: one of {}", SETTINGS.join(", "))),
    }
    Ok(())
}

/// One request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "command")]
pub enum Request {
    Blackout {
        target: Target,
        state: Switch,
    },
    /// A test pattern by name (`colour_bars`, `grid`, …), or none.
    Pattern {
        target: Target,
        pattern: Option<String>,
        /// As [`Request::Timer`]'s.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hold: bool,
    },
    /// The mask on a screen: a shape, its bars' color, or none.
    Mask {
        target: Target,
        change: MaskChange,
        /// As [`Request::Timer`]'s.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hold: bool,
    },
    Audience {
        target: Target,
        state: Switch,
    },
    Timer {
        target: Target,
        timer: Timer,
        /// The Timer section stays where it is, Preview or Live, as the Show panel's own
        /// buttons leave it. Without it the timer goes Live (a script acts on the screen).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hold: bool,
    },
    /// A section (or all of them, `None`) emptied, as the Show panel's Clear and Clear
    /// Everything; a blackout stays.
    Clear {
        target: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<crate::show::Section>,
        /// As [`Request::Live`]'s.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        focused: bool,
    },
    /// The PC's volume, in percent (it unmutes nothing, unless it fades).
    Volume {
        percent: u8,
        /// Over the Fade Time, and out of a mute, as the soundbar's own list does it.
        /// Without it at once (a script knows the level as it goes on).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fade: bool,
    },
    /// The PC's sound muted, or back.
    Mute {
        state: Switch,
        /// Over the Fade Time, as the soundbar's own button does it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fade: bool,
    },
    /// One of the switches for a countdown's end, for every screen.
    Cue {
        cue: Cue,
        state: Switch,
    },
    ProfileLoad {
        name: String,
    },
    /// Saves the current setup as `name`; over one of that name only with `replace`.
    ProfileSave {
        name: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        replace: bool,
    },
    ProfileDelete {
        name: String,
    },
    /// Puts a section (or every one, `None`) Live, or in Preview (`Off`: the screen keeps what it shows).
    Live {
        target: Target,
        section: Option<crate::show::Section>,
        state: Switch,
        /// The section with the Show panel's focus ([`crate::focus`]), in place of
        /// `section`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        focused: bool,
    },
    /// The Show panel's focus moved: to a section, the next or the one before, or off.
    /// The panel opens on `target` if it isn't there (none: it stays on its screen).
    Focus {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<Target>,
        to: crate::focus::FocusTo,
        /// Seraphim to the front too, with the keyboard.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        front: bool,
    },
    /// The Show panel's Preview toggle: `On` lets sections wait in Preview, `Off` puts
    /// everything Live and throws away what waited there.
    Preview {
        state: Switch,
    },
    /// The Show panel's Sync Settings: `On`, every display takes `target`'s sections and
    /// is set together with it; `Off`, each keeps what it shows.
    SyncScreens {
        target: Target,
        state: Switch,
    },
    /// Play in Sync: `On`, every display whose video is as long as another's plays it in
    /// sync with it, from where `target`'s is.
    SyncVideos {
        target: Target,
        state: Switch,
    },
    /// A soundboard button (`slot`, 0-based) played, sent back, stopped; or, with no
    /// slot, every sound stopped, the waiting music too.
    Sound {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<usize>,
        action: SoundAction,
    },
    /// The panic button: the audience screens (every screen when none is marked) to black
    /// and the sound muted (`On`), or back, unmuted if it muted it (`Off`); `Toggle`:
    /// back when they all are, else to black.
    Panic {
        state: Switch,
    },
    /// The waiting music (button 0): `On` plays a new piece (fading in), `Off` fades it
    /// out, `Toggle` one or the other, as Ctrl+0.
    Music {
        state: Switch,
    },
    /// The waiting music changes to a new piece (fading across), as a long press or
    /// Shift+click on button 0; played if it wasn't.
    MusicShuffle,
    /// Every screen but this one fades to black (`On`), or back (`Off`); `Toggle`: back
    /// when they all are, else to black.
    BlackoutOthers {
        target: Target,
        state: Switch,
    },
    /// The media on a screen, Live: the Media section's place `recent` (1 to 4, left to
    /// right; an empty one is refused); `None` takes it off the screen.
    Media {
        target: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recent: Option<usize>,
        /// As [`Request::Timer`]'s.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hold: bool,
    },
    /// A picture or video file (absolute path) or a web link becomes the media and goes
    /// Live on a screen. Personal: never in logs.
    MediaOpen {
        target: Target,
        source: String,
    },
    /// How a screen's media plays and lies; it goes neither Live nor off.
    MediaSet {
        target: Target,
        change: MediaChange,
    },
    /// A camera, by its name (see [`crate::video::find_camera`]), becomes the media and
    /// goes Live on a screen. No name: the only camera there is.
    Camera {
        target: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// The cameras Windows has, and the one in use.
    Cameras,
    /// A known start for a script: the Queue emptied, Preview's waiting things thrown
    /// away, every blackout lifted; or only `part`.
    Reset {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<ResetPart>,
    },
    /// The Sync pattern's click moved from the second, milliseconds (earlier when
    /// negative), as ↑ ↓ over the pattern do.
    SyncOffset {
        ms: i32,
    },
    /// What every screen shows now (for scripts and tests).
    State,
    /// Seraphim saves, starts again and quits (answered before it does).
    Restart,
    /// Seraphim quits (answered before it does): its settings and show saved, as on
    /// closing; display changes waiting in the Queue are not applied.
    Quit,
    /// In the demo only: a made-up display disconnects, or is connected again.
    DemoDisplay {
        number: u32,
        on: bool,
    },
    /// The big numbers on every screen, as the Identify button.
    Identify {
        state: Switch,
    },
    /// The full window shown, Seraphim in the tray, or the widget.
    Window {
        action: WindowAction,
    },
    /// One of [`SETTINGS`] read, or set to `value`; no name: all of them.
    Setting {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
    /// A monitor's brightness or contrast over DDC/CI, in percent, as the Inspector's
    /// sliders.
    Ddc {
        target: Target,
        control: DdcControl,
        percent: u8,
    },
    /// Asks GitHub for the newest release now, and answers with it (`current`, `latest`,
    /// `newer`). With `install`, a newer one is then downloaded, checked and installed,
    /// and Seraphim restarts into it (`installing`), as the action search's Update and
    /// Restart.
    UpdateCheck {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        install: bool,
    },
    /// One screen as Seraphim draws it, saved as a PNG at `path` (absolute). An existing
    /// file is refused unless `replace` is set.
    Screenshot {
        target: Target,
        path: String,
        /// Replace a file already at `path`. Left out of the JSON when false, so an app
        /// that doesn't know it still refuses (the safe way round).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        replace: bool,
    },
}

impl Request {
    /// Whether seraphim-cli starts Seraphim for it when it isn't running. Not for one
    /// that only asks (what's shown, a screenshot), nor one that only takes something
    /// away (off, none, stop) or acts on what runs (pause, reset, lap, back): with
    /// Seraphim closed nothing shows or plays, and a start would bring the saved show
    /// back on the screens. `--start` starts it anyway.
    pub fn starts_seraphim(&self) -> bool {
        use Switch::Off;
        match self {
            Self::State
            | Self::Screenshot { .. }
            | Self::Cameras
            | Self::Reset { .. }
            | Self::UpdateCheck { install: false }
            | Self::Quit
            | Self::Clear { .. }
            | Self::ProfileDelete { .. }
            | Self::Focus { .. }
            | Self::DemoDisplay { .. }
            | Self::Volume { .. }
            | Self::Mute { .. }
            | Self::Cue { .. }
            | Self::MediaSet { .. }
            | Self::Window {
                action: WindowAction::Hide,
            }
            | Self::Setting { value: None, .. } => false,
            Self::Identify { state } => *state != Off,
            Self::Blackout { state, .. }
            | Self::BlackoutOthers { state, .. }
            | Self::Panic { state }
            | Self::Music { state }
            | Self::Live { state, .. }
            | Self::SyncScreens { state, .. }
            | Self::SyncVideos { state, .. }
            | Self::Preview { state } => *state != Off,
            Self::Pattern { pattern, .. } => pattern.is_some(),
            Self::Media { recent, .. } => recent.is_some(),
            Self::Mask { change, .. } => matches!(change, MaskChange::Shape { .. }),
            // No text: the message taken away.
            Self::Timer {
                timer: Timer::Message { text },
                ..
            } => !text.is_empty(),
            Self::Timer { timer, .. } => !matches!(
                timer,
                Timer::Off
                    | Timer::Pause
                    | Timer::Reset
                    | Timer::Lap
                    | Timer::White(_)
                    | Timer::Adjust { .. }
            ),
            Self::Sound { action, .. } => !matches!(
                action,
                SoundAction::Stop | SoundAction::Back | SoundAction::Loop(Off)
            ),
            Self::Audience { .. }
            | Self::ProfileLoad { .. }
            | Self::ProfileSave { .. }
            | Self::SyncOffset { .. }
            | Self::Camera { .. }
            | Self::MediaOpen { .. }
            | Self::MusicShuffle
            | Self::Restart
            | Self::UpdateCheck { install: true }
            | Self::Window { .. }
            | Self::Setting { value: Some(_), .. }
            | Self::Ddc { .. } => true,
        }
    }
}

/// The request as sent: the contract's version and the request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub version: u32,
    #[serde(flatten)]
    pub request: Request,
}

/// The answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub version: u32,
    pub ok: bool,
    /// `not_found` (no such screen or profile) or `failed`, with why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<(String, String)>,
    /// What was asked for, when a request returns something (`state`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// The wire format's version.
pub const VERSION: u32 = 1;

impl Reply {
    /// Done.
    pub fn ok() -> Self {
        Self {
            version: VERSION,
            ok: true,
            error: None,
            data: None,
        }
    }

    /// Done, with what was asked for.
    pub fn with(data: serde_json::Value) -> Self {
        Self {
            data: Some(data),
            ..Self::ok()
        }
    }

    /// No such screen, pattern or profile; `why` says which.
    pub fn not_found(why: impl Into<String>) -> Self {
        Self {
            version: VERSION,
            ok: false,
            error: Some(("not_found".into(), why.into())),
            data: None,
        }
    }

    /// It couldn't be done; `why` says why.
    pub fn failed(why: impl Into<String>) -> Self {
        Self {
            version: VERSION,
            ok: false,
            error: Some(("failed".into(), why.into())),
            data: None,
        }
    }
}

/// `2`, `all`, `audience`, `focused`, a virtual screen's letter (`A`), or an id.
pub fn parse_target(s: &str) -> Target {
    match s {
        "all" => Target::All,
        "audience" => Target::Audience,
        "focused" => Target::Focused,
        _ => s.parse::<u32>().map(Target::Number).unwrap_or_else(|_| {
            Target::Id(crate::virtuals::id_of_letter(s).unwrap_or_else(|| s.to_owned()))
        }),
    }
}

fn parse_switch(s: Option<&str>) -> Result<Switch, String> {
    match s {
        None | Some("toggle") => Ok(Switch::Toggle),
        Some("on") => Ok(Switch::On),
        Some("off") => Ok(Switch::Off),
        Some(o) => Err(format!("{o}: on, off or toggle")),
    }
}

/// A section's name, `all` (none) or `focused` (true).
fn parse_section(s: &str) -> Result<(Option<crate::show::Section>, bool), String> {
    match s {
        "all" => Ok((None, false)),
        "focused" => Ok((None, true)),
        _ => crate::show::Section::from_name(s)
            .map(|s| (Some(s), false))
            .ok_or_else(|| format!("{s}: timer, media, mask, pattern, all or focused")),
    }
}

fn live_focused(state: Switch) -> Request {
    Request::Live {
        target: Target::Focused,
        section: None,
        state,
        focused: true,
    }
}

/// `40` or `40%`, 0 to 100.
fn parse_percent(s: &str) -> Result<u8, String> {
    s.trim_end_matches('%')
        .parse::<u8>()
        .ok()
        .filter(|p| *p <= 100)
        .ok_or_else(|| format!("{s}: 0 to 100"))
}

/// `150` or `150%`, within `range`.
fn parse_percent_in(s: &str, range: std::ops::RangeInclusive<u32>) -> Result<u32, String> {
    s.trim_end_matches('%')
        .parse::<u32>()
        .ok()
        .filter(|p| range.contains(p))
        .ok_or_else(|| format!("{s}: {} to {}", range.start(), range.end()))
}

fn media_set(target: &str, change: MediaChange) -> Request {
    Request::MediaSet {
        target: parse_target(target),
        change,
    }
}

/// A place in a video, ms: seconds (`90`), `1:30` or `1:02:03`.
fn parse_position(s: &str) -> Option<u32> {
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let secs = parts.iter().enumerate().try_fold(0u32, |sum, (i, p)| {
        let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
        let n: u32 = p.parse().ok().filter(|n| digits && (i == 0 || *n < 60))?;
        sum.checked_mul(60)?.checked_add(n)
    })?;
    secs.checked_mul(1000)
}

/// `15m`, `90s`, `1h`, `1h30m`, or plain minutes (`15`).
pub fn parse_duration(s: &str) -> Option<i64> {
    if let Ok(m) = s.parse::<i64>() {
        return (m > 0).then(|| m.checked_mul(60)).flatten();
    }
    let mut total = 0i64;
    let mut num = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            num.push(c);
            continue;
        }
        let n: i64 = num.parse().ok()?;
        num.clear();
        let unit = match c {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
    }
    (num.is_empty() && total > 0).then_some(total)
}

/// `18:30` or `24:00` → minutes after midnight.
pub fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h <= 24 && m < 60 && h * 60 + m <= 24 * 60).then_some(h * 60 + m)
}

/// A request from command-line words (`blackout 2 on`, `timer 1 start 15m`).
///
/// # Errors
///
/// When the words aren't a request; the message says what was expected.
pub fn parse(words: &[String]) -> Result<Request, String> {
    let w: Vec<&str> = words.iter().map(String::as_str).collect();
    match w.as_slice() {
        ["blackout", "others", t, ..] if matches!(*t, "on" | "off" | "toggle") => {
            Err("blackout others <display> [on|off|toggle]".into())
        }
        ["blackout", "others"] => Err("blackout others <display> [on|off|toggle]".into()),
        ["blackout", "others", t, rest @ ..] if rest.len() <= 1 => Ok(Request::BlackoutOthers {
            target: parse_target(t),
            state: parse_switch(rest.first().copied())?,
        }),
        ["preview", rest @ ..] if rest.len() <= 1 => Ok(Request::Preview {
            state: parse_switch(rest.first().copied())?,
        }),
        ["panic", rest @ ..] if rest.len() <= 1 => Ok(Request::Panic {
            state: parse_switch(rest.first().copied())?,
        }),
        ["blackout", t, rest @ ..] if rest.len() <= 1 => Ok(Request::Blackout {
            target: parse_target(t),
            state: parse_switch(rest.first().copied())?,
        }),
        ["audience", t, rest @ ..] if rest.len() <= 1 => Ok(Request::Audience {
            target: parse_target(t),
            state: parse_switch(rest.first().copied())?,
        }),
        // None, as the Show panel says (off too).
        ["pattern", t, p] => Ok(Request::Pattern {
            target: parse_target(t),
            pattern: (!matches!(*p, "none" | "off")).then(|| (*p).to_owned()),
            hold: false,
        }),
        ["mask", t, "white", rest @ ..] if rest.len() <= 1 => Ok(Request::Mask {
            target: parse_target(t),
            change: MaskChange::White(parse_switch(rest.first().copied())?),
            hold: false,
        }),
        ["mask", t, shape] => Ok(Request::Mask {
            target: parse_target(t),
            change: if matches!(*shape, "none" | "off") {
                MaskChange::Off
            } else {
                let (w, h) = crate::show::parse_aspect(shape)
                    .ok_or_else(|| format!("{shape}: a shape like 16:9 or 2.39:1, white or off"))?;
                MaskChange::Shape { w, h }
            },
            hold: false,
        }),
        // A camera's name can have spaces: the rest of the words, quoted or not. None
        // (or blank): the only camera there is.
        ["media", t, "camera", name @ ..] => Ok(Request::Camera {
            target: parse_target(t),
            name: Some(name.join(" ").trim().to_owned()).filter(|n| !n.is_empty()),
        }),
        ["cameras"] => Ok(Request::Cameras),
        ["media", t, "open", source] if !source.trim().is_empty() => {
            let source = source.trim();
            if crate::video::is_stream(source) && crate::video::parse_link(source).is_none() {
                return Err(format!("{source}: a file, or a link like https://…"));
            }
            Ok(Request::MediaOpen {
                target: parse_target(t),
                source: source.to_owned(),
            })
        }
        ["media", t, "position", "center"] => {
            Ok(media_set(t, MediaChange::Position { x: 0, y: 0 }))
        }
        ["media", t, "position", x, y] => {
            let px = |s: &str| {
                let r = crate::settings::MEDIA_OFFSET;
                s.parse::<i32>()
                    .ok()
                    .filter(|v| r.contains(v))
                    .ok_or_else(|| format!("{s}: pixels, {} to {}", r.start(), r.end()))
            };
            Ok(media_set(
                t,
                MediaChange::Position {
                    x: px(x)?,
                    y: px(y)?,
                },
            ))
        }
        // A turn either way, as the Show panel's field: -90 is 270.
        ["media", t, "rotate", deg] => deg
            .trim_end_matches('°')
            .parse::<i32>()
            .ok()
            .filter(|d| (-360..=360).contains(d))
            .map(|d| media_set(t, MediaChange::Rotate(d.rem_euclid(360).unsigned_abs())))
            .ok_or_else(|| format!("{deg}: degrees clockwise, -360 to 360")),
        ["media", t, "subtitles", "off"] => Ok(media_set(
            t,
            MediaChange::Subtitles(crate::subtitles::Subtitles::Off),
        )),
        ["media", t, "subtitles", "track", n] => n
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
            .map(|n| {
                media_set(
                    t,
                    MediaChange::Subtitles(crate::subtitles::Subtitles::Track(n)),
                )
            })
            .ok_or_else(|| format!("{n}: the track's number, from 1")),
        ["media", t, "subtitles", file] => {
            let types = crate::subtitles::TYPES;
            if crate::video::is_stream(file) || !crate::subtitles::has_type(file) {
                return Err(format!(
                    "{file}: a subtitle file ({}), track <n>, or off",
                    types.join(", ")
                ));
            }
            Ok(media_set(
                t,
                MediaChange::Subtitles(crate::subtitles::Subtitles::File((*file).to_owned())),
            ))
        }
        ["media", t, "mirror", how] => {
            use crate::settings::{Choice as _, MediaFlip};
            let how = if *how == "off" { "none" } else { *how };
            MediaFlip::ALL
                .iter()
                .find(|(_, name)| *name == how)
                .map(|(flip, _)| media_set(t, MediaChange::Mirror(*flip)))
                .ok_or_else(|| format!("{how}: horizontal, vertical or none"))
        }
        ["media", t, "play"] => Ok(media_set(t, MediaChange::Pause(Switch::Off))),
        [
            "media",
            t,
            what @ ("pause" | "loop" | "mute" | "white"),
            rest @ ..,
        ] if rest.len() <= 1 => {
            let to = parse_switch(rest.first().copied())?;
            Ok(media_set(
                t,
                match *what {
                    "pause" => MediaChange::Pause(to),
                    "loop" => MediaChange::Loop(to),
                    "mute" => MediaChange::Mute(to),
                    _ => MediaChange::White(to),
                },
            ))
        }
        ["media", t, "volume", pct] => parse_percent_in(pct, crate::settings::VIDEO_VOLUME)
            .map(|p| media_set(t, MediaChange::Volume(p))),
        ["media", t, "size", pct] => parse_percent_in(pct, crate::settings::IMAGE_SCALE)
            .map(|p| media_set(t, MediaChange::Size(p))),
        ["media", t, "seek", at] => parse_position(at)
            .map(|ms| media_set(t, MediaChange::Seek(ms)))
            .ok_or_else(|| format!("{at}: seconds, or like 1:30")),
        ["media", t, "fit", how] => {
            use crate::settings::{Choice as _, ImageFit};
            ImageFit::ALL
                .iter()
                .find(|(_, name)| name == how)
                .map(|(fit, _)| media_set(t, MediaChange::Fit(*fit)))
                .ok_or_else(|| format!("{how}: fit, cover, stretch or tile"))
        }
        ["reset", rest @ ..] if rest.len() <= 1 => Ok(Request::Reset {
            part: match rest.first().copied() {
                None | Some("all") => None,
                Some("queue") => Some(ResetPart::Queue),
                Some("preview") => Some(ResetPart::Preview),
                Some("blackouts") => Some(ResetPart::Blackouts),
                Some(o) => return Err(format!("{o}: queue, preview, blackouts or all")),
            },
        }),
        ["media", t, which] => Ok(Request::Media {
            target: parse_target(t),
            recent: match *which {
                "off" => None,
                n => Some(
                    n.parse::<usize>()
                        .ok()
                        .filter(|n| (1..=crate::settings::MEDIA_SLOTS).contains(n))
                        .ok_or_else(|| {
                            format!(
                                "{n}: 1 to {} (the media places), or off",
                                crate::settings::MEDIA_SLOTS
                            )
                        })?,
                ),
            },
            hold: false,
        }),
        ["sync", "settings", t, rest @ ..] if rest.len() <= 1 => Ok(Request::SyncScreens {
            target: parse_target(t),
            state: parse_switch(rest.first().copied())?,
        }),
        ["sync", "videos", t, rest @ ..] if rest.len() <= 1 => Ok(Request::SyncVideos {
            target: parse_target(t),
            state: parse_switch(rest.first().copied())?,
        }),
        ["sync", "offset", secs] => {
            let s: f64 = secs
                .parse()
                .map_err(|e| format!("{secs}: seconds, like 0.12 or -0.04 ({e})"))?;
            if !s.is_finite() {
                return Err(format!("{secs}: seconds, like 0.12 or -0.04"));
            }
            let ms = (s * 1000.0).round() as i32;
            let range = crate::settings::SYNC_OFFSET_MS;
            if !range.contains(&ms) {
                return Err(format!("{secs}: between -0.5 and 0.5 seconds"));
            }
            Ok(Request::SyncOffset { ms })
        }
        // The section with the focus, on the panel's screen.
        ["live", "focused"] => Ok(live_focused(Switch::Toggle)),
        ["live", "focused", to @ ("on" | "off" | "toggle")] => {
            Ok(live_focused(parse_switch(Some(to))?))
        }
        ["live", t, section, rest @ ..] if rest.len() <= 1 => {
            let (section, focused) = parse_section(section)?;
            Ok(Request::Live {
                target: parse_target(t),
                section,
                state: parse_switch(rest.first().copied())?,
                focused,
            })
        }
        ["clear", "focused"] => Ok(Request::Clear {
            target: Target::Focused,
            section: None,
            focused: true,
        }),
        ["clear", t, rest @ ..] if rest.len() <= 1 => {
            let (section, focused) = parse_section(rest.first().copied().unwrap_or("all"))?;
            Ok(Request::Clear {
                target: parse_target(t),
                section,
                focused,
            })
        }
        ["focus", rest @ ..] if matches!(rest.len(), 1 | 2) => {
            let (target, to) = match rest {
                [t, to] => (Some(parse_target(t)), to),
                _ => (None, &rest[0]),
            };
            if matches!(target, Some(Target::All | Target::Audience)) {
                return Err("focus: one display".into());
            }
            Ok(Request::Focus {
                target,
                to: match *to {
                    "next" => FocusTo::Next,
                    "back" => FocusTo::Back,
                    "off" => FocusTo::Off,
                    s => FocusTo::Section(crate::show::Section::from_name(s).ok_or_else(|| {
                        format!("{s}: timer, media, mask, pattern, next, back or off")
                    })?),
                },
                front: false,
            })
        }
        ["volume", pct] => Ok(Request::Volume {
            percent: parse_percent(pct)?,
            fade: false,
        }),
        ["mute", rest @ ..] if rest.len() <= 1 => Ok(Request::Mute {
            state: parse_switch(rest.first().copied())?,
            fade: false,
        }),
        ["cue", which, rest @ ..] if rest.len() <= 1 => Ok(Request::Cue {
            cue: match *which {
                "heads-up" => Cue::HeadsUp,
                "times-up" => Cue::TimesUp,
                "fade-out" => Cue::FadeOut,
                o => return Err(format!("{o}: heads-up, times-up or fade-out")),
            },
            state: parse_switch(rest.first().copied())?,
        }),
        ["profile", "load", name] => Ok(Request::ProfileLoad {
            name: (*name).to_owned(),
        }),
        ["profile", "save" | "delete", name] if name.trim().is_empty() => {
            Err("a setup needs a name".into())
        }
        ["profile", "save", name] => Ok(Request::ProfileSave {
            name: name.trim().to_owned(),
            replace: false,
        }),
        ["profile", "delete", name] => Ok(Request::ProfileDelete {
            name: (*name).to_owned(),
        }),
        ["state"] => Ok(Request::State),
        ["restart"] => Ok(Request::Restart),
        ["quit"] => Ok(Request::Quit),
        ["demo-display", number, state @ ("on" | "off")] => Ok(Request::DemoDisplay {
            number: number
                .parse()
                .map_err(|e| format!("{number}: a display's number ({e})"))?,
            on: *state == "on",
        }),
        ["identify", rest @ ..] if rest.len() <= 1 => Ok(Request::Identify {
            state: parse_switch(rest.first().copied())?,
        }),
        ["window", action] => Ok(Request::Window {
            action: match *action {
                "show" => WindowAction::Show,
                "hide" => WindowAction::Hide,
                "widget" => WindowAction::Widget,
                o => return Err(format!("{o}: show, hide or widget")),
            },
        }),
        ["setting"] => Ok(Request::Setting {
            name: None,
            value: None,
        }),
        ["setting", name, rest @ ..] if rest.len() <= 1 => {
            if !SETTINGS.contains(name) {
                return Err(format!("{name}: one of {}", SETTINGS.join(", ")));
            }
            Ok(Request::Setting {
                name: Some((*name).to_owned()),
                value: rest.first().map(|v| (*v).to_owned()),
            })
        }
        [which @ ("brightness" | "contrast"), t, pct] => Ok(Request::Ddc {
            target: parse_target(t),
            control: if *which == "brightness" {
                DdcControl::Brightness
            } else {
                DdcControl::Contrast
            },
            percent: parse_percent(pct)?,
        }),
        ["update", "check"] => Ok(Request::UpdateCheck { install: false }),
        ["update"] => Ok(Request::UpdateCheck { install: true }),
        ["update", other, ..] => Err(format!("{other}: update, or update check")),
        ["sound", "stop", "all"] => Ok(Request::Sound {
            slot: None,
            action: SoundAction::Stop,
        }),
        // Button 0, the waiting music: as Ctrl+0, or played, stopped or changed.
        ["sound", "0", "shuffle"] => Ok(Request::MusicShuffle),
        ["sound", "0", rest @ ..] => Ok(Request::Music {
            state: match rest {
                [] => Switch::Toggle,
                ["play"] => Switch::On,
                ["stop"] => Switch::Off,
                [other] => {
                    return Err(format!(
                        "{other}: button 0 (the music) plays, stops or shuffles"
                    ));
                }
                [_, extra, ..] => return Err(format!("{extra}: one word after the button")),
            },
        }),
        ["sound", n, rest @ ..] if rest.len() <= 2 => {
            let slot = n
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=crate::sounds::MAX_SLOTS).contains(n))
                .ok_or_else(|| {
                    format!(
                        "{n}: a button number, 0 to {}, or stop all",
                        crate::sounds::MAX_SLOTS
                    )
                })?
                - 1;
            let action = match rest {
                [] | ["play"] => SoundAction::Play,
                ["back"] => SoundAction::Back,
                ["stop"] => SoundAction::Stop,
                ["loop", rest @ ..] if rest.len() <= 1 => {
                    SoundAction::Loop(parse_switch(rest.first().copied())?)
                }
                [other] => return Err(format!("{other}: play, back, stop or loop")),
                [_, extra, ..] => return Err(format!("{extra}: one word after the button")),
            };
            Ok(Request::Sound {
                slot: Some(slot),
                action,
            })
        }
        ["screenshot", t, path] => Ok(Request::Screenshot {
            target: parse_target(t),
            path: (*path).to_owned(),
            replace: false,
        }),
        ["timer", t, rest @ ..] => {
            let timer = match rest {
                ["start", d] => Timer::Start {
                    secs: parse_duration(d)
                        .or_else(|| match crate::show::parse_typed(d) {
                            // `7m30`, as typed in the Show panel.
                            Some(crate::show::ClockMode::Minutes { secs }) if d.contains('m') => {
                                Some(secs)
                            }
                            _ => None,
                        })
                        .ok_or_else(|| format!("{d}: a length like 15m or 7m30"))?,
                },
                ["to", at] => Timer::To {
                    minute_of_day: parse_time(at)
                        .ok_or_else(|| format!("{at}: a time like 18:30"))?,
                },
                ["set", "clock"] => Timer::Set {
                    mode: crate::show::ClockMode::Clock,
                },
                ["set", typed] => Timer::Set {
                    mode: crate::show::parse_typed(typed)
                        .ok_or_else(|| format!("{typed}: 15, 7m30, 18:30, 0 or clock"))?,
                },
                [way @ ("add" | "sub"), d] => {
                    let secs = parse_duration(d).ok_or_else(|| format!("{d}: a length like 5m"))?;
                    Timer::Adjust {
                        secs: if *way == "add" { secs } else { -secs },
                    }
                }
                ["clock"] => Timer::Clock,
                ["stopwatch"] => Timer::Stopwatch,
                ["pause"] => Timer::Pause,
                ["reset"] => Timer::Reset,
                ["lap"] => Timer::Lap,
                ["off"] => Timer::Off,
                ["white", rest @ ..] if rest.len() <= 1 => {
                    Timer::White(parse_switch(rest.first().copied())?)
                }
                ["message", text @ ..] => Timer::Message {
                    text: text.join(" "),
                },
                // As typed in the Show panel: 15 (minutes), 7m30, 90s, 1830 or 18:30, 0 (stopwatch).
                [typed] if crate::show::parse_typed(typed).is_some() => {
                    match crate::show::parse_typed(typed) {
                        Some(crate::show::ClockMode::Minutes { secs }) => Timer::Start { secs },
                        Some(crate::show::ClockMode::Until { minute_of_day }) => {
                            Timer::To { minute_of_day }
                        }
                        _ => Timer::Stopwatch,
                    }
                }
                _ => {
                    return Err(
                        "timer <display> 15 | 7m30 | 18:30 | 0 | start 15m | to 18:30 | stopwatch | lap | clock | set 15 | add 5m | sub 1m | pause | reset | message … | white [on|off|toggle] | off"
                            .into(),
                    );
                }
            };
            Ok(Request::Timer {
                target: parse_target(t),
                timer,
                hold: false,
            })
        }
        [] => Err("no command".into()),
        [command, ..] => Err(format!(
            "{command}: not in that form; `seraphim-cli help` has each command's"
        )),
    }
}

/// Writes a screenshot's PNG to `path`: a new file only, unless `replace`.
///
/// Replacing goes through a new temp file beside it and a rename, so the old picture is
/// only swapped for a complete new one. A folder at `path` is never replaced.
///
/// # Errors
///
/// A file already there (without `replace`), a missing folder, or the write failing.
pub fn save_screenshot(path: &std::path::Path, png: &[u8], replace: bool) -> std::io::Result<()> {
    use std::io::Write;
    let create = |p: &std::path::Path| {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
    };
    let write = |p: &std::path::Path| -> std::io::Result<()> {
        let mut f = create(p)?;
        f.write_all(png)
            .and_then(|()| f.sync_all())
            .inspect_err(|_| {
                // No half-written picture left behind (it would also block a retry).
                let _ = std::fs::remove_file(p);
            })
    };
    if !replace {
        return write(path);
    }
    if path.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::IsADirectory,
            "a folder is there",
        ));
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    write(&tmp)?;
    // `rename` replaces an existing file on Windows too (MoveFileExW + REPLACE_EXISTING).
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_what_shows_or_plays_something_starts_seraphim() {
        let starts = |words: &str| {
            let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
            parse(&words).unwrap().starts_seraphim()
        };
        for on in [
            "panic on",
            "panic toggle",
            "blackout 1 on",
            "pattern 1 grid",
            "media 1 2",
            "media 1 camera USB Camera",
            "timer 1 start 15m",
            "timer 1 message Q&A next",
            "sound 3",
            "sound 0",
            "sound 0 shuffle",
            "sound 0 play",
            "audience 1 off",
            "profile load Desk",
            "profile save Desk",
            "sync offset 0.1",
            "restart",
            "update",
            "window show",
            "setting fade_ms 500",
            "brightness 1 50",
            "identify",
        ] {
            assert!(starts(on), "{on}");
        }
        for off in [
            "panic off",
            "blackout 1 off",
            "blackout others 1 off",
            "profile delete Desk",
            "pattern 1 none",
            "media 1 off",
            "cameras",
            "update check",
            "quit",
            "window hide",
            "identify off",
            "setting",
            "setting fade_ms",
            "reset",
            "reset blackouts",
            "timer 1 off",
            "timer 1 message",
            "timer 1 pause",
            "timer 1 reset",
            "timer 1 lap",
            "sound 3 back",
            "sound stop all",
            "sound 3 stop",
            "sound 3 loop off",
            "sound 0 stop",
            "live 1 all off",
            "clear focused",
            "focus 1 timer",
            "state",
        ] {
            assert!(!starts(off), "{off}");
        }
    }

    #[test]
    fn a_target_reads_as_it_is_typed() {
        for typed in ["9", "A", "all", "audience", "focused", "DEL-D271-00001001"] {
            assert_eq!(parse_target(typed).to_string(), typed);
        }
        assert_eq!(parse_target("a"), parse_target("A"));
    }

    #[test]
    fn a_command_in_the_wrong_form_says_which() {
        let words = ["panic", "on", "now"].map(str::to_owned);
        assert!(parse(&words).unwrap_err().starts_with("panic: "));
        parse(&[]).unwrap_err();
    }

    #[test]
    fn the_focus_from_words() {
        use crate::show::Section;
        let p = |s: &str| parse(&s.split(' ').map(str::to_owned).collect::<Vec<_>>());
        let focus = |target, to| {
            Ok(Request::Focus {
                target,
                to,
                front: false,
            })
        };
        assert_eq!(
            p("focus 2 media"),
            focus(Some(Target::Number(2)), FocusTo::Section(Section::Media))
        );
        assert_eq!(p("focus next"), focus(None, FocusTo::Next));
        assert_eq!(p("focus off"), focus(None, FocusTo::Off));
        p("focus all timer").unwrap_err();
        p("focus 2 volume").unwrap_err();
        p("focus").unwrap_err();
        // One button for whatever has it.
        assert_eq!(p("live focused"), Ok(live_focused(Switch::Toggle)));
        assert_eq!(p("live focused off"), Ok(live_focused(Switch::Off)));
        assert_eq!(
            p("live focused timer on"),
            Ok(Request::Live {
                target: Target::Focused,
                section: Some(Section::Timer),
                state: Switch::On,
                focused: false,
            })
        );
        assert_eq!(
            p("clear focused all"),
            Ok(Request::Clear {
                target: Target::Focused,
                section: None,
                focused: false,
            })
        );
        assert_eq!(
            p("clear focused"),
            Ok(Request::Clear {
                target: Target::Focused,
                section: None,
                focused: true,
            })
        );
        // As scripts and devices of before send it.
        let old = r#"{"command":"clear","target":{"number":1},"section":null}"#;
        assert_eq!(
            serde_json::from_str::<Request>(old).unwrap(),
            p("clear 1").unwrap()
        );
    }

    #[test]
    fn sounds_and_short_timers_from_words() {
        let p = |s: &str| parse(&s.split(' ').map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(
            p("sound 3"),
            Ok(Request::Sound {
                slot: Some(2),
                action: SoundAction::Play
            })
        );
        assert_eq!(
            p("sound 3 back"),
            Ok(Request::Sound {
                slot: Some(2),
                action: SoundAction::Back
            })
        );
        assert_eq!(
            p("sound stop all"),
            Ok(Request::Sound {
                slot: None,
                action: SoundAction::Stop
            })
        );
        assert!(p("sound stop").is_err() && p("sound 3 loud").is_err());
        let music = |state| Ok(Request::Music { state });
        assert_eq!(p("sound 0"), music(Switch::Toggle));
        assert_eq!(p("sound 0 play"), music(Switch::On));
        assert_eq!(p("sound 0 stop"), music(Switch::Off));
        assert_eq!(p("sound 0 shuffle"), Ok(Request::MusicShuffle));
        assert!(
            p("sound 0 back").is_err()
                && p("sound 0 loop").is_err()
                && p("sound 0 shuffle now").is_err()
        );
        let timer = |s: &str| match p(s) {
            Ok(Request::Timer { timer, .. }) => Some(timer),
            _ => None,
        };
        assert_eq!(timer("timer 1 15"), Some(Timer::Start { secs: 900 }));
        assert_eq!(
            timer("timer 1 18:30"),
            Some(Timer::To {
                minute_of_day: 1110
            })
        );
        assert_eq!(
            timer("timer 1 1830"),
            Some(Timer::To {
                minute_of_day: 1110
            })
        );
        assert_eq!(timer("timer 1 0"), Some(Timer::Stopwatch));
        assert_eq!(timer("timer 1 stopwatch"), Some(Timer::Stopwatch));
        assert_eq!(timer("timer 1 lap"), Some(Timer::Lap));
        assert_eq!(
            p("sound 4 loop"),
            Ok(Request::Sound {
                slot: Some(3),
                action: SoundAction::Loop(Switch::Toggle)
            })
        );
        assert_eq!(
            p("sound 4 loop off"),
            Ok(Request::Sound {
                slot: Some(3),
                action: SoundAction::Loop(Switch::Off)
            })
        );
        assert_eq!(
            p("sync settings 2 on"),
            Ok(Request::SyncScreens {
                target: Target::Number(2),
                state: Switch::On
            })
        );
        assert_eq!(
            p("sync videos 2 on"),
            Ok(Request::SyncVideos {
                target: Target::Number(2),
                state: Switch::On
            })
        );
        p("sync videos").unwrap_err();
        assert_eq!(p("sync offset -0.12"), Ok(Request::SyncOffset { ms: -120 }));
        assert!(p("sync offset 0.9").is_err() && p("sync offset x").is_err());
        assert!(p("sync offset nan").is_err() && p("sync offset inf").is_err());
        assert_eq!(
            p("sound 3 play now"),
            Err("now: one word after the button".into())
        );
        assert_eq!(
            p("blackout others 2"),
            Ok(Request::BlackoutOthers {
                target: Target::Number(2),
                state: Switch::Toggle
            })
        );
        assert_eq!(
            p("media 1 2"),
            Ok(Request::Media {
                target: Target::Number(1),
                recent: Some(2),
                hold: false
            })
        );
        assert_eq!(
            p("media 1 off"),
            Ok(Request::Media {
                target: Target::Number(1),
                recent: None,
                hold: false
            })
        );
        p("media 1 9").unwrap_err();
        assert_eq!(
            p("media 2 camera OBS Virtual Camera"),
            Ok(Request::Camera {
                target: Target::Number(2),
                name: Some("OBS Virtual Camera".into())
            })
        );
        let only = Ok(Request::Camera {
            target: Target::Number(2),
            name: None,
        });
        assert_eq!(p("media 2 camera"), only);
        assert_eq!(p("media 2 camera  "), only);
        assert_eq!(
            p("media 2 camera  usb "),
            Ok(Request::Camera {
                target: Target::Number(2),
                name: Some("usb".into())
            })
        );
        assert_eq!(p("cameras"), Ok(Request::Cameras));
        assert_eq!(p("reset"), Ok(Request::Reset { part: None }));
        assert_eq!(p("reset all"), Ok(Request::Reset { part: None }));
        assert_eq!(
            p("reset queue"),
            Ok(Request::Reset {
                part: Some(ResetPart::Queue)
            })
        );
        p("reset screens").unwrap_err();
        p("reset queue preview").unwrap_err();
        p("cameras now").unwrap_err();
        p("blackout others").unwrap_err();
        p("blackout others on").unwrap_err();
        assert_eq!(
            p("pattern 1 none"),
            Ok(Request::Pattern {
                target: Target::Number(1),
                pattern: None,
                hold: false
            })
        );
        assert_eq!(timer("timer 1 99999"), None);
    }

    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn parses_what_a_remote_needs() {
        let p = |s: &str| parse(&words(s));
        let timer = |s: &str| match p(s) {
            Ok(Request::Timer { timer, hold, .. }) => {
                assert!(!hold, "a script's timer goes Live");
                Some(timer)
            }
            _ => None,
        };
        assert_eq!(
            timer("timer 1 set 15"),
            Some(Timer::Set {
                mode: crate::show::ClockMode::Minutes { secs: 900 }
            })
        );
        assert_eq!(timer("timer 1 add 5m"), Some(Timer::Adjust { secs: 300 }));
        assert_eq!(timer("timer 1 sub 1m"), Some(Timer::Adjust { secs: -60 }));
        assert_eq!(timer("timer 1 set soon"), None);
        assert_eq!(
            p("clear 2 mask"),
            Ok(Request::Clear {
                target: Target::Number(2),
                section: Some(crate::show::Section::Mask),
                focused: false,
            })
        );
        assert_eq!(p("clear 2 all"), p("clear 2"));
        assert_eq!(
            p("volume 40%"),
            Ok(Request::Volume {
                percent: 40,
                fade: false
            })
        );
        assert_eq!(
            p("cue heads-up on"),
            Ok(Request::Cue {
                cue: Cue::HeadsUp,
                state: Switch::On
            })
        );
        for bad in [
            "clear",
            "clear 1 sound",
            "volume 101",
            "mute loud",
            "cue bell",
        ] {
            p(bad).unwrap_err();
        }
        // Left out of the JSON unless set, so an older app still reads a script's timer.
        let json = serde_json::to_string(&p("timer 1 pause").unwrap()).unwrap();
        assert!(!json.contains("hold"), "{json}");
    }

    #[test]
    fn parses_live() {
        assert_eq!(
            parse(&words("live 2 pattern off")),
            Ok(Request::Live {
                target: Target::Number(2),
                section: Some(crate::show::Section::Pattern),
                state: Switch::Off,
                focused: false,
            })
        );
        assert_eq!(
            parse(&words("live all all")),
            Ok(Request::Live {
                target: Target::All,
                section: None,
                state: Switch::Toggle,
                focused: false,
            })
        );
        parse(&words("live 1 clock on")).unwrap_err();
        // The wire: the section by its name.
        let json = serde_json::to_string(&Request::Live {
            target: Target::Number(1),
            section: Some(crate::show::Section::Mask),
            state: Switch::On,
            focused: false,
        })
        .unwrap();
        assert!(json.contains(r#""section":"mask""#), "{json}");
    }

    #[test]
    fn parses_restart_and_update() {
        assert_eq!(parse(&words("restart")), Ok(Request::Restart));
        assert_eq!(
            parse(&words("update check")),
            Ok(Request::UpdateCheck { install: false })
        );
        assert_eq!(
            parse(&words("update")),
            Ok(Request::UpdateCheck { install: true })
        );
        parse(&words("update now")).unwrap_err();
        assert_eq!(parse(&words("quit")), Ok(Request::Quit));
        assert_eq!(
            parse(&words("identify off")),
            Ok(Request::Identify { state: Switch::Off })
        );
        assert_eq!(
            parse(&words("window widget")),
            Ok(Request::Window {
                action: WindowAction::Widget
            })
        );
        parse(&words("window minimize")).unwrap_err();
        assert_eq!(
            parse(&words("setting hide_from_capture off")),
            Ok(Request::Setting {
                name: Some("hide_from_capture".into()),
                value: Some("off".into())
            })
        );
        parse(&words("setting geometry 1")).unwrap_err();
        assert_eq!(
            parse(&words("brightness 2 40%")),
            Ok(Request::Ddc {
                target: Target::Number(2),
                control: DdcControl::Brightness,
                percent: 40
            })
        );
        parse(&words("contrast 2 101")).unwrap_err();
        let mut s = crate::settings::Settings::default();
        for name in SETTINGS {
            assert!(setting_get(&s, name).is_some(), "{name} reads");
        }
        setting_set(&mut s, "hide_from_capture", "off").unwrap();
        assert_eq!(
            setting_get(&s, "hide_from_capture"),
            Some(serde_json::json!(false))
        );
        setting_set(&mut s, "update_channel", "prerelease").unwrap();
        assert!(s.window.update_channel_picked);
        setting_set(&mut s, "fade_ms", "1000").unwrap();
        assert_eq!(s.test_pattern.fade_ms, 1000);
        setting_set(&mut s, "fade_ms", "999").unwrap_err();
        setting_set(&mut s, "timer_warning_min", "3").unwrap();
        assert_eq!(s.show.warning_secs(), Some(180));
        setting_set(&mut s, "timer_warning_min", "0").unwrap();
        assert_eq!(s.show.warning_secs(), None);
        setting_set(&mut s, "timer_warning_min", "6").unwrap_err();
        setting_set(&mut s, "keep_awake", "off").unwrap();
        assert!(!s.show.keep_awake);
        setting_set(&mut s, "check_updates", "maybe").unwrap_err();
        parse(&words("restart now")).unwrap_err();
        // `install` left out of the JSON when false: an app that doesn't know it checks only.
        let check = serde_json::to_string(&Request::UpdateCheck { install: false }).unwrap();
        assert_eq!(check, r#"{"command":"update_check"}"#);
        let back: Request =
            serde_json::from_str(r#"{"command":"update_check","install":true}"#).unwrap();
        assert_eq!(back, Request::UpdateCheck { install: true });
    }

    #[test]
    fn parses_requests() {
        assert_eq!(
            parse(&words("blackout 2 on")),
            Ok(Request::Blackout {
                target: Target::Number(2),
                state: Switch::On
            })
        );
        assert_eq!(
            parse(&words("panic")),
            Ok(Request::Panic {
                state: Switch::Toggle
            })
        );
        assert_eq!(
            parse(&words("panic off")),
            Ok(Request::Panic { state: Switch::Off })
        );
        parse(&words("panic 2 on")).unwrap_err();
        assert_eq!(
            parse(&words("preview on")),
            Ok(Request::Preview { state: Switch::On })
        );
        assert_eq!(
            parse(&words("preview")),
            Ok(Request::Preview {
                state: Switch::Toggle
            })
        );
        parse(&words("preview 2 on")).unwrap_err();
        assert!(Request::Preview { state: Switch::On }.starts_seraphim());
        assert!(!Request::Preview { state: Switch::Off }.starts_seraphim());
        assert_eq!(
            parse(&words("blackout audience")),
            Ok(Request::Blackout {
                target: Target::Audience,
                state: Switch::Toggle
            })
        );
        assert_eq!(
            parse(&words("timer 1 start 1h30m")),
            Ok(Request::Timer {
                target: Target::Number(1),
                timer: Timer::Start { secs: 5400 },
                hold: false,
            })
        );
        assert_eq!(
            parse(&words("timer DEL-1 to 24:00")),
            Ok(Request::Timer {
                target: Target::Id("DEL-1".into()),
                timer: Timer::To {
                    minute_of_day: 1440
                },
                hold: false
            })
        );
        assert_eq!(
            parse(&words("pattern all off")),
            Ok(Request::Pattern {
                target: Target::All,
                pattern: None,
                hold: false
            })
        );
        parse(&words("timer 1 start soon")).unwrap_err();
        parse(&words("blackout 2 maybe")).unwrap_err();
        parse(&words("dance")).unwrap_err();
        assert_eq!(parse(&words("state")), Ok(Request::State));
        assert_eq!(
            parse(&words("screenshot 2 C:/t/a.png")),
            Ok(Request::Screenshot {
                target: Target::Number(2),
                path: "C:/t/a.png".into(),
                replace: false,
            })
        );
        parse(&words("screenshot 2")).unwrap_err();
    }

    #[test]
    fn replacing_a_screenshot_is_only_ever_asked_for() {
        let shot = |replace| Envelope {
            version: 1,
            request: Request::Screenshot {
                target: Target::Number(2),
                path: "C:/t/a.png".into(),
                replace,
            },
        };
        // Not asked: nothing on the wire, as before the flag existed.
        let plain = serde_json::to_value(shot(false)).unwrap();
        assert!(plain.get("replace").is_none(), "{plain}");
        let back: Envelope = serde_json::from_value(plain).unwrap();
        assert_eq!(back, shot(false));
        // Asked: sent, and read back.
        let asked = serde_json::to_value(shot(true)).unwrap();
        assert_eq!(asked["replace"], true);
        let back: Envelope = serde_json::from_value(asked).unwrap();
        assert_eq!(back, shot(true));
    }

    #[test]
    fn durations_and_times() {
        assert_eq!(parse_duration("15"), Some(900));
        assert_eq!(parse_duration("90s"), Some(90));
        assert_eq!(parse_duration("2h"), Some(7200));
        assert_eq!(parse_duration("1h5"), None);
        assert_eq!(parse_duration("200000000000000000"), None, "no overflow");
        assert_eq!(parse_time("18:30"), Some(1110));
        assert_eq!(parse_time("24:01"), None);
    }

    #[test]
    fn timer_takes_typed_lengths() {
        let timer = |w: &[&str]| match parse(&w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
        {
            Ok(Request::Timer { timer, .. }) => Some(timer),
            _ => None,
        };
        assert_eq!(
            timer(&["timer", "1", "7m30"]),
            Some(Timer::Start { secs: 450 })
        );
        assert_eq!(
            timer(&["timer", "1", "start", "7m30"]),
            Some(Timer::Start { secs: 450 })
        );
        assert_eq!(
            timer(&["timer", "1", "90s"]),
            Some(Timer::Start { secs: 90 })
        );
        assert_eq!(timer(&["timer", "1", "7m60"]), None);
    }

    #[test]
    fn wire_round_trips() {
        let e = Envelope {
            version: VERSION,
            request: Request::Timer {
                target: Target::Audience,
                timer: Timer::Message { text: "Q&A".into() },
                hold: false,
            },
        };
        let line = serde_json::to_string(&e).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Envelope>(&line).unwrap(), e);
        let r = Reply::with(serde_json::json!({"screens": []}));
        let back: Reply = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
        let old: Reply = serde_json::from_str(r#"{"version":1,"ok":true}"#).unwrap();
        assert_eq!(old, Reply::ok(), "replies without data still read");
        let r = Reply::not_found("no monitor 9");
        let back: Reply = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn masks_and_how_media_plays_are_read() {
        let p = |s: &str| {
            let words: Vec<String> = s.split(' ').map(str::to_owned).collect();
            parse(&words)
        };
        let mask = |change| Request::Mask {
            target: Target::Number(1),
            change,
            hold: false,
        };
        assert_eq!(
            p("mask 1 2.39:1"),
            Ok(mask(MaskChange::Shape { w: 239, h: 100 }))
        );
        assert_eq!(p("mask 1 off"), Ok(mask(MaskChange::Off)));
        assert_eq!(
            p("mask 1 white"),
            Ok(mask(MaskChange::White(Switch::Toggle)))
        );
        p("mask 1 wide").unwrap_err();
        for (words, change) in [
            ("play", MediaChange::Pause(Switch::Off)),
            ("pause", MediaChange::Pause(Switch::Toggle)),
            ("loop on", MediaChange::Loop(Switch::On)),
            ("mute off", MediaChange::Mute(Switch::Off)),
            ("volume 150%", MediaChange::Volume(150)),
            ("size 10", MediaChange::Size(10)),
            ("seek 90", MediaChange::Seek(90_000)),
            ("seek 1:30", MediaChange::Seek(90_000)),
            ("seek 1:02:03", MediaChange::Seek(3_723_000)),
            (
                "fit stretch",
                MediaChange::Fit(crate::settings::ImageFit::Stretch),
            ),
            ("position 100 -50", MediaChange::Position { x: 100, y: -50 }),
            ("position center", MediaChange::Position { x: 0, y: 0 }),
            ("rotate -90", MediaChange::Rotate(270)),
            ("rotate 360", MediaChange::Rotate(0)),
            (
                "mirror vertical",
                MediaChange::Mirror(crate::settings::MediaFlip::Vertical),
            ),
            (
                "subtitles off",
                MediaChange::Subtitles(crate::subtitles::Subtitles::Off),
            ),
            (
                "subtitles track 2",
                MediaChange::Subtitles(crate::subtitles::Subtitles::Track(2)),
            ),
            (
                "mirror off",
                MediaChange::Mirror(crate::settings::MediaFlip::None),
            ),
        ] {
            let r = p(&format!("media 1 {words}")).unwrap();
            assert_eq!(r, media_set("1", change), "{words}");
            let line = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), r);
        }
        for no in [
            "volume 201",
            "size 9",
            "fit wide",
            "pause now",
            "play on",
            "seek 1:75",
            "seek +5",
            "seek 1:",
            "seek 9999999",
            "position 5",
            "position 16001 0",
            "rotate 361",
            "mirror both",
            "subtitles",
            "subtitles on",
            "subtitles track 0",
            "subtitles film.exe",
            "subtitles https://example.com/a.srt",
            "open",
            "open av://dshow:video=x",
            "open https://youtube.com@evil.example",
        ] {
            p(&format!("media 1 {no}")).unwrap_err();
        }
        assert_eq!(
            p("media 1 open https://example.com/a"),
            Ok(Request::MediaOpen {
                target: Target::Number(1),
                source: "https://example.com/a".into(),
            })
        );
        // As typed: seraphim-cli makes the path whole.
        assert_eq!(
            p("media 1 subtitles film.el.srt"),
            Ok(media_set(
                "1",
                MediaChange::Subtitles(crate::subtitles::Subtitles::File("film.el.srt".into()))
            ))
        );
        assert_eq!(
            p("timer 1 white on"),
            Ok(Request::Timer {
                target: Target::Number(1),
                timer: Timer::White(Switch::On),
                hold: false,
            })
        );
    }

    /// A folder of its own under the temp folder, for one test.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("seraphim-shot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_screenshot_replaces_a_file_only_when_asked() {
        let dir = scratch("replace");
        let path = dir.join("a.png");
        std::fs::write(&path, b"x").unwrap();
        let e = save_screenshot(&path, b"new", false).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).unwrap(), b"x", "kept when not asked");

        save_screenshot(&path, b"new", true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        // Nothing left beside it.
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("a.png")]);

        // A new file either way.
        save_screenshot(&dir.join("b.png"), b"b", false).unwrap();
        save_screenshot(&dir.join("c.png"), b"c", true).unwrap();
        assert_eq!(std::fs::read(dir.join("c.png")).unwrap(), b"c");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_screenshot_never_replaces_a_folder_or_makes_one() {
        let dir = scratch("folder");
        let sub = dir.join("shots.png");
        std::fs::create_dir(&sub).unwrap();
        save_screenshot(&sub, b"x", true).unwrap_err();
        assert!(sub.is_dir());
        save_screenshot(&dir.join("missing").join("a.png"), b"x", true).unwrap_err();
        assert!(!dir.join("missing").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
