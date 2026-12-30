//! `seraphim.conf.toml`: app settings and remembered toolbar state (PLAN.md §6 "Settings file").
//!
//! - TOML with a `schema_version`, written atomically (temp file + rename) on every change.
//! - Loading is lenient, value by value: out-of-range numbers are clamped to the nearest
//!   bound, unknown enum values and wrong types fall back to the default, unknown keys are
//!   ignored. Every such fix is reported so the app can log it.
//! - A file that doesn't parse at all is renamed to `seraphim.conf.toml.bad` and defaults are used.
//!
//! Every field is described once, in `Settings::visit`; the reader and the writer both
//! walk that description, so they can't drift apart.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write as _};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::keymap::{self, Action, Keymap};

/// Bumped when the lenient reader can't take a change, or a stored value moves on once.
///
/// 2: Find My Mouse's On the Screen goes from When Seraphim Is Hidden to Always.
pub const SCHEMA_VERSION: i64 = 3;

// ---------------------------------------------------------------------------------------
// Choices
// ---------------------------------------------------------------------------------------

/// An enum stored in the file as a fixed string.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [(Self, &'static str)];

    fn as_str(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(c, _)| *c == self)
            .map(|(_, s)| *s)
            .unwrap_or_default()
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, name)| *name == s)
            .map(|(c, _)| *c)
    }
}

macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $variant:ident = $s:literal),+ $(,)? } default $default:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$vm])* $variant),+ }
        impl Choice for $name {
            const ALL: &'static [(Self, &'static str)] = &[$((Self::$variant, $s)),+];
        }
        impl Default for $name {
            fn default() -> Self { Self::$default }
        }
        // As their stored names, in other files too (`seraphim.show.toml`).
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let name = Self::ALL.iter().find(|(v, _)| v == self).map_or("", |(_, n)| *n);
                s.serialize_str(name)
            }
        }
        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let n = String::deserialize(d)?;
                Ok(Self::ALL.iter().find(|(_, s)| *s == n).map(|(v, _)| *v).unwrap_or_default())
            }
        }
    };
}

choice!(
    /// Settings → Previews → When Seraphim Is in the Background.
    BackgroundPreview { KeepRate = "keep_rate", DropTo1Fps = "drop_to_1fps", Pause = "pause" }
    default DropTo1Fps
);
choice!(
    /// Settings → Previews → Preview Quality.
    PreviewQuality { Low = "low", Balanced = "balanced", High = "high" } default Balanced
);
choice!(
    /// Settings → Application → Close Button.
    CloseButton {
        /// The close slot is the widget button (Carbon `shrink-screen`).
        WidgetMode = "widget_mode",
        /// A real × that quits; the widget button moves left of minimize.
        Quit = "quit",
    }
    default WidgetMode
);
choice!(
    /// Settings → Previews → Pointer in Previews: drawn larger (as big as over a window),
    /// as captured (tiny on a small preview), or not at all.
    PreviewCursor { Larger = "larger", Actual = "actual", Off = "off" } default Larger
);
choice!(
    /// Settings → Previews → Overlays on Previews: a screen's own picture (pattern, clock,
    /// media, mask) see-through on its tile, so the windows behind show, or solid.
    PreviewOverlays { Translucent = "translucent", Opaque = "opaque" } default Translucent
);
choice!(
    /// The media mirrored: left to right, top to bottom, or not. Its button goes through
    /// them in this order ([`MediaFlip::next`]).
    MediaFlip {
        None = "none",
        Horizontal = "horizontal",
        Vertical = "vertical",
    }
    default None
);

impl MediaFlip {
    /// The one after it: none → horizontal → vertical → none.
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Horizontal,
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::None,
        }
    }
}

choice!(
    /// Settings → Show → Video Player: mpv when it's found (Auto), mpv wanted, or always
    /// Windows' own player. See [`crate::video::uses_mpv`].
    VideoPlayer {
        /// mpv if it's installed, else Windows' player.
        Auto = "auto",
        /// mpv; Windows' player only while mpv isn't found (and Settings says so).
        Mpv = "mpv",
        /// Windows' player, even with mpv installed (web links then don't play).
        Windows = "windows",
    }
    default Auto
);
choice!(
    /// Settings → Appearance → Accent Color: Seraphim's cyan, Windows' own accent, or
    /// one of your own ([`WindowSettings::accent_custom`]).
    Accent { Cyan = "cyan", Windows = "windows", Custom = "custom" } default Cyan
);

/// A colour, as `#rrggbb` in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// Seraphim's own accent, Carbon's Cyan 40.
    pub const CYAN: Rgb = Rgb([0x33, 0xb1, 0xff]);
    /// Preview, as vision mixers mark it: green (Carbon's Green 40, light to read on dark).
    pub const PREVIEW_GREEN: Rgb = Rgb([0x42, 0xbe, 0x65]);
    /// Live, as vision mixers mark Program: red, light to read on dark.
    pub const LIVE_RED: Rgb = Rgb([0xff, 0x6b, 0x72]);
    /// Windows kept on top: Carbon's Purple 50, apart from the accent and the warnings.
    pub const ON_TOP_PURPLE: Rgb = Rgb([0xa5, 0x6e, 0xff]);
}

impl std::fmt::Display for Rgb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

/// Text that isn't a colour like `#42be65`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a colour like #42be65")]
pub struct RgbError;

impl std::str::FromStr for Rgb {
    type Err = RgbError;

    /// `#rrggbb` or `rrggbb`, either case.
    fn from_str(s: &str) -> Result<Self, RgbError> {
        let s = s.trim();
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(RgbError);
        }
        // Every digit is hex: each pair parses.
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().ok_or(RgbError);
        Ok(Rgb([byte(0)?, byte(2)?, byte(4)?]))
    }
}
choice!(
    /// Settings → Profiles → Match Monitors By.
    MatchBy { ModelAndSerial = "model_and_serial", ModelOnly = "model_only" } default ModelAndSerial
);
choice!(
    /// Toolbar: Graphical / Tabular.
    View { Graphical = "graphical", Tabular = "tabular" } default Graphical
);
choice!(
    /// Canvas corner button: Pixels / Physical.
    CanvasUnits { Pixels = "pixels", Physical = "physical" } default Pixels
);
choice!(
    /// Settings → Canvas → Measure In: the canvas ruler's unit in Physical (in Pixels it
    /// measures pixels).
    MeasureUnits { Centimeters = "cm", Inches = "in" } default Centimeters
);
choice!(
    /// Inspector tab.
    InspectorTab { Settings = "settings", Specs = "specs", PjLink = "pjlink" } default Settings
);
choice!(
    /// How a test-pattern image fills the screen.
    ImageFit {
        /// Repeated at 1:1 pixels from the top-left.
        Tile = "tile",
        /// The whole image, letterboxed.
        Fit = "fit",
        /// Cropped to fill.
        Cover = "cover",
        /// Fills the screen, ignoring the picture's shape.
        Stretch = "stretch",
    }
    default Cover
);
choice!(
    /// A virtual screen's resolution, and the most a desktop is sent to devices at.
    ScreenResolution { P720 = "720p", P1080 = "1080p" } default P720
);
choice!(
    /// Settings → Mouse → Find My Mouse → Double-Tap Ctrl: which Ctrl, tapped twice, shows the
    /// ring.
    FindMouseCtrl {
        /// Not by Ctrl.
        Off = "off",
        /// Left Ctrl pressed twice: fast, and unlikely by accident.
        Left = "left",
        /// Right Ctrl pressed twice: for heavy Left Ctrl shortcut users.
        Right = "right",
    }
    default Left
);
choice!(
    /// Settings → Mouse → Find My Mouse → On the Screen.
    FindMouseScreen {
        /// Ring the real pointer on the screens too, always.
        Always = "always",
        /// Ring the real pointer only while Seraphim is hidden (tray) or minimized.
        WhenHidden = "when_hidden",
        /// Only on Seraphim's previews.
        Never = "never",
    }
    default Always
);
choice!(
    /// Settings → Mouse → Mouse Between Screens.
    MouseEdges {
        /// Windows' own behaviour: the pointer stops where monitors' edges don't meet.
        Off = "off",
        /// Carried across past the end of an offset or smaller neighbour.
        Bridge = "bridge",
        /// That, and off the desktop's outer edges round to the far side.
        Wrap = "wrap",
    }
    default Off
);
choice!(
    /// Settings → About → Updates: which releases the update check offers.
    UpdateChannel {
        /// Finished releases only.
        Stable = "stable",
        /// Test versions too (alpha, beta, release candidates), and the finished ones.
        PreRelease = "prerelease",
    }
    default Stable
);
choice!(
    /// Settings → Remote → At Start: whether the remote's server starts with Seraphim.
    RemoteStart {
        /// On again if it was on when Seraphim quit.
        LastState = "last_state",
        Off = "off",
        On = "on",
    }
    default LastState
);
choice!(
    /// The Settings window section last looked at; reopening Settings returns to it.
    SettingsSection {
        /// The version and updates.
        About = "about",
        /// Starting, closing and the window itself.
        General = "general",
        /// Colors.
        Appearance = "appearance",
        Preview = "preview",
        Canvas = "canvas",
        /// Other apps' windows: keystrokes and Maximize Apps.
        AppWindows = "app_windows",
        Show = "show",
        /// The show on phones, tablets and TVs.
        Remote = "remote",
        Safety = "safety",
        Profiles = "profiles",
        Shortcuts = "shortcuts",
        /// Find My Mouse and Mouse Assist.
        Mouse = "mouse",
        Debug = "debug",
    }
    default Preview
);

// ---------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------

/// Preview frame rates offered by the toolbar dropdown, after Adaptive.
pub const PREVIEW_FPS: &[u32] = &[1, 15, 30, 60];
/// Frame rates offered for widget mode, after Adaptive.
pub const WIDGET_FPS: &[u32] = &[1, 15, 30];
/// Rates once offered and saved by earlier versions: read as Adaptive, which took their
/// place (a still screen drops lower than they did; a moving one is smooth).
const DROPPED_FPS: &[i64] = &[5, 10];
/// Adaptive's full rate: smooth when something moves; still screens slow down on their
/// own ([`crate::rate::adaptive_interval`]).
pub const ADAPTIVE_FPS: u32 = 30;
/// Fade times offered (ms): 1 s by default, matching the long press that starts one.
pub const FADE_MS: &[u32] = &[250, 500, 1000, 2000, 3000];
/// Minutes before its end a countdown can turn orange; 0 for by its length.
pub const TIMER_WARNING_MIN: &[u32] = &[0, 1, 2, 3, 4, 5, 7, 10, 15, 20, 30];
/// Shift+arrow nudge steps offered in Settings → Canvas.
pub const NUDGE_STEPS: &[u32] = &[5, 10, 20, 50, 100];
/// Revert countdown: 15 s minimum (PLAN.md §6).
pub const REVERT_SECONDS: RangeInclusive<u32> = 15..=120;
/// Allowed history sizes (0 keeps none).
pub const HISTORY_SIZE: RangeInclusive<u32> = 0..=500;
/// Allowed snapping distances, screen pixels.
/// How long a disconnected display keeps its place, in seconds; 0: not at all.
pub const DISCONNECT_GRACE_S: RangeInclusive<u32> = 0..=60;
pub const SNAP_THRESHOLD_PX: RangeInclusive<u32> = 2..=32;
/// Find My Mouse shake sensitivity: back-and-forth travel (screen pixels) within about a
/// second. Lower is more sensitive; too low and fast moves set it off.
pub const SHAKE_DISTANCES: &[u32] = &[1200, 1800, 2400, 3600, 4800];
/// Smallest and largest remembered window size, in logical pixels.
pub const WINDOW_SIZE: RangeInclusive<u32> = 320..=32768;

/// Everything in `seraphim.conf.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub preview: PreviewSettings,
    pub canvas: CanvasSettings,
    pub safety: SafetySettings,
    pub window: WindowSettings,
    pub profiles: ProfileSettings,
    /// Every shortcut, kept in `seraphim.keys.toml` beside `seraphim.conf.toml`.
    pub shortcuts: Keymap,
    pub find_mouse: FindMouseSettings,
    pub mouse_edges: MouseEdges,
    pub show: ShowSettings,
    /// Show Seraphim's own CPU and memory use on the canvas / Tabular audio bar. On by
    /// default in beta builds.
    pub show_usage: bool,
    /// Toolbar and layout state, remembered between runs instead of being settings.
    pub ui: UiState,
    /// Version of the last run, for the "what's new" dot on the version label.
    pub last_seen_version: String,
    pub test_pattern: TestPatternSettings,
    /// Per-monitor preferences, keyed by [`crate::model::MonitorKey::id`].
    pub monitors: BTreeMap<String, MonitorPrefs>,
    /// The window menu's keystrokes and each app's preferred action.
    pub window_actions: crate::winactions::WindowActions,
    /// The soundboard's own sounds and its volume.
    pub sounds: SoundSettings,
    /// The show on other devices ([`crate::remote`]).
    pub remote: RemoteSettings,
    /// Settings this version doesn't know (a newer one wrote them), kept as they were in
    /// the file's `[unknown]` section, so going back to an older version and forward
    /// again loses nothing. A version that knows one takes it back from there.
    pub unknown: Table,
}

/// The remote's server ([`crate::remote`]); its devices have a file of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSettings {
    pub at_start: RemoteStart,
    /// The port it listens on ([`REMOTE_PORT`]).
    pub port: u32,
    /// Switched on, now or when Seraphim last quit (for [`RemoteStart::LastState`]).
    pub on: bool,
}

/// The ports the remote may use: under 1024 are the system's.
pub const REMOTE_PORT: RangeInclusive<u32> = 1024..=65535;

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            at_start: RemoteStart::default(),
            port: u32::from(crate::remote::DEFAULT_PORT),
            on: false,
        }
    }
}

impl RemoteSettings {
    /// Whether the server starts with Seraphim.
    pub fn starts(&self) -> bool {
        match self.at_start {
            RemoteStart::LastState => self.on,
            RemoteStart::Off => false,
            RemoteStart::On => true,
        }
    }

    /// The defaults, but on or off as it is: its switch is under Devices, and a reset
    /// leaves the devices connected.
    #[must_use]
    pub fn reset(&self) -> Self {
        Self {
            on: self.on,
            ..Self::default()
        }
    }
}

/// The soundboard (`crate::sounds`): the user's slots and the buttons' volume.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundSettings {
    /// The buttons' volume, percent of the output's.
    pub volume_pct: u32,
    /// Time's Up: the Three Bells sound plays when a countdown reaches zero (the Show
    /// panel's Timer).
    pub bells_at_zero: bool,
    /// Heads Up: the bell plays when a countdown turns to its warning (orange). Its old
    /// name stays, for the files already written.
    pub chime_at_warning: bool,
    /// A screen fades to black when its countdown reaches zero.
    pub fade_at_zero: bool,
    /// The buttons that loop, by number, comma-separated (`4, 5`): [`Self::looping`].
    pub looping: String,
    /// The buttons that loop their one entry (a playlist's current one), in the same
    /// form: [`Self::loop_mode`].
    pub looping_one: String,
    /// The waiting music's piece (button 0), kept until it's shuffled; 0 before the
    /// first.
    pub music_seed: u32,
}

/// How the show runs, whatever is on the screens (Settings → Show).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShowSettings {
    /// Minutes before its end a countdown turns orange, one of [`TIMER_WARNING_MIN`]; 0:
    /// by its length ([`crate::show::WARN_STEPS`]).
    pub timer_warning_min: u32,
    /// The PC and its displays don't sleep while a screen shows something.
    pub keep_awake: bool,
}

impl ShowSettings {
    /// The timer's warning, seconds before the end; none for by its length.
    pub fn warning_secs(&self) -> Option<i64> {
        (self.timer_warning_min > 0).then(|| i64::from(self.timer_warning_min) * 60)
    }
}

impl Default for ShowSettings {
    fn default() -> Self {
        Self {
            timer_warning_min: 0,
            keep_awake: true,
        }
    }
}

/// The highest seed the waiting music keeps (six digits, read out and typed back).
pub const MUSIC_SEED_MAX: u32 = 999_999;

/// How a soundboard button loops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoopMode {
    /// Plays once (a playlist: to its last entry).
    #[default]
    Off,
    /// Plays its one entry again and again (a playlist: the entry playing).
    One,
    /// Plays again from the start when it ends (a playlist: from its first entry).
    All,
}

impl LoopMode {
    /// The next mode in the popup's Loop button's turn: Off, One, All (a single file
    /// skips All: for it they're the same).
    pub fn next(self, playlist: bool) -> Self {
        match (self, playlist) {
            (Self::Off, _) => Self::One,
            (Self::One, true) => Self::All,
            _ => Self::Off,
        }
    }
}

impl SoundSettings {
    /// Whether button `slot` (0-based) loops, either way ([`Self::loop_mode`]).
    pub fn looping(&self, slot: usize) -> bool {
        self.loop_mode(slot) != LoopMode::Off
    }

    /// How button `slot` (0-based) loops. Listed both ways (a file edited by hand):
    /// Single.
    pub fn loop_mode(&self, slot: usize) -> LoopMode {
        if slots_in(&self.looping_one).contains(&slot) {
            LoopMode::One
        } else if slots_in(&self.looping).contains(&slot) {
            LoopMode::All
        } else {
            LoopMode::Off
        }
    }

    /// Sets button `slot` (0-based) looping (from the start: All) or not.
    pub fn set_looping(&mut self, slot: usize, on: bool) {
        self.set_loop_mode(slot, if on { LoopMode::All } else { LoopMode::Off });
    }

    /// Sets how button `slot` (0-based) loops.
    pub fn set_loop_mode(&mut self, slot: usize, mode: LoopMode) {
        self.looping = with_slot(&self.looping, slot, mode == LoopMode::All);
        self.looping_one = with_slot(&self.looping_one, slot, mode == LoopMode::One);
    }
}

/// The buttons (0-based) in a list of button numbers (`4, 5`); numbers that aren't
/// buttons are left out.
fn slots_in(list: &str) -> Vec<usize> {
    list.split(',')
        .filter_map(|n| n.trim().parse::<usize>().ok())
        .filter(|n| (1..=crate::sounds::MAX_SLOTS).contains(n))
        .map(|n| n - 1)
        .collect()
}

/// A list of button numbers with button `slot` (0-based) in it or not, in order.
fn with_slot(list: &str, slot: usize, on: bool) -> String {
    let mut slots = slots_in(list);
    slots.retain(|s| *s != slot);
    if on {
        slots.push(slot);
    }
    slots.sort_unstable();
    slots
        .iter()
        .map(|s| (s + 1).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            volume_pct: 80,
            bells_at_zero: false,
            chime_at_warning: false,
            fade_at_zero: false,
            looping: String::new(),
            looping_one: String::new(),
            music_seed: 0,
        }
    }
}

/// Test patterns' Image choice and fades (app-wide, not in profiles).
#[derive(Debug, Clone, PartialEq)]
pub struct TestPatternSettings {
    /// The chosen picture or video: its full path, or a file name in `images\`; empty
    /// when none. Personal: never in Debug.
    pub image: String,
    pub fit: ImageFit,
    /// How long every fade takes, in ms: blackouts and patterns faded in or out with a
    /// long press, and the volume menu's steps. One of [`FADE_MS`].
    pub fade_ms: u32,
    /// The Media section's places ([`MEDIA_SLOTS`]), in order, as in [`Self::image`],
    /// joined by `|` (which paths can't hold); an empty place is an empty name. Personal:
    /// never in Debug. ([`Self::slots`].)
    pub recent: String,
    /// The messages sent to screens before, newest first, one per line (a message is a
    /// single line). Personal: never in Debug. ([`Self::remember_message`].)
    pub messages: String,
    /// The picture's size, percent of its fit (100: as fitted).
    pub scale_pct: u32,
    /// A video plays again from the start when it ends.
    pub video_loop: bool,
    /// A video plays without sound.
    pub video_muted: bool,
    /// A video's own volume, percent ([`VIDEO_VOLUME`]): above 100 boosts a quiet one
    /// (mpv only; Windows' player stops at 100).
    pub video_volume_pct: u32,
    /// The subtitles over a video (mpv only).
    pub subtitles: crate::subtitles::Subtitles,
    /// The picture's offset right from the centre, screen pixels ([`MEDIA_OFFSET`]).
    pub offset_x: i32,
    /// The picture's offset down from the centre, screen pixels ([`MEDIA_OFFSET`]).
    pub offset_y: i32,
    /// The picture turned clockwise, degrees, any angle ([`ROTATION_DEG`]).
    pub rotation_deg: u32,
    /// The picture mirrored (before it's turned).
    pub flip: MediaFlip,
    /// The size a camera is asked to send, as `1920x1080`; empty for the camera's own.
    pub camera_size: String,
    /// The camera's own effects turned on, as `background_blur, eye_contact`
    /// ([`CameraEffects`]); empty for none.
    ///
    /// [`CameraEffects`]: crate::camera_effects::CameraEffects
    pub camera_effects: String,
    /// Which player plays videos, links and cameras.
    pub video_player: VideoPlayer,
    /// The Sync pattern's click moved from the second, milliseconds (earlier when
    /// negative): to cancel a delay already measured ([`SYNC_OFFSET_MS`]).
    pub sync_offset_ms: i32,
}

/// How far the Sync pattern's click can be moved, milliseconds either way: half a second.
pub const SYNC_OFFSET_MS: std::ops::RangeInclusive<i32> = -500..=500;

/// One press of ↑ or ↓ over the Sync pattern moves its click this far, milliseconds.
pub const SYNC_OFFSET_STEP_MS: i32 = 10;

/// The sizes a camera can be asked for, pixels, largest first.
pub const CAMERA_SIZES: [(u32, u32); 4] = [(3840, 2160), (1920, 1080), (1280, 720), (640, 480)];

impl TestPatternSettings {
    /// The size a camera is asked for ([`Self::camera_size`]); `None` for its own.
    pub fn camera_size(&self) -> Option<(u32, u32)> {
        let (w, h) = self.camera_size.trim().split_once(['x', 'X', '×'])?;
        Some((w.trim().parse().ok()?, h.trim().parse().ok()?)).filter(|&(w, h)| w > 0 && h > 0)
    }

    /// Asks cameras for `size`, or (`None`) for their own.
    pub fn set_camera_size(&mut self, size: Option<(u32, u32)>) {
        self.camera_size = size.map_or_else(String::new, |(w, h)| format!("{w}x{h}"));
    }
}

/// How far a picture or video can be turned, degrees clockwise.
pub const ROTATION_DEG: RangeInclusive<u32> = 0..=359;

/// How far the picture can be moved from the centre, pixels either way.
pub const MEDIA_OFFSET: std::ops::RangeInclusive<i32> = -16_000..=16_000;

/// A video's volume, percent: silent to twice its own level (mpv's `--volume-max`).
pub const VIDEO_VOLUME: std::ops::RangeInclusive<u32> = 0..=200;

/// The picture's scale, percent: from a tenth to ten times its fitted size.
pub const IMAGE_SCALE: std::ops::RangeInclusive<u32> = 10..=1000;

/// The Media section's places for pictures, videos and links, side by side.
pub const MEDIA_SLOTS: usize = 4;

/// Where the place at `i` ends up once the place `from` is moved to `to`
/// ([`TestPatternSettings::move_slot`]), the others closing up behind it.
pub fn moved_slot(i: usize, from: usize, to: usize) -> usize {
    if i == from {
        return to;
    }
    let mut i = i;
    if from < i {
        i -= 1;
    }
    if to <= i {
        i += 1;
    }
    i
}

/// How many sent messages the message field's list keeps.
pub const RECENT_MESSAGES: usize = 5;

impl TestPatternSettings {
    /// The Media section's places, in order; `None` where one is empty. Lists from
    /// before places (newest first, five long) keep their first four.
    pub fn slots(&self) -> [Option<&str>; MEDIA_SLOTS] {
        let mut out = [None; MEDIA_SLOTS];
        for (slot, name) in out.iter_mut().zip(self.recent.split('|')) {
            *slot = Some(name).filter(|n| !n.is_empty());
        }
        out
    }

    /// Changes the places through `f`, then stores them.
    fn edit_slots(&mut self, f: impl FnOnce(&mut Vec<Option<String>>)) {
        let mut slots: Vec<Option<String>> =
            self.slots().iter().map(|s| s.map(str::to_owned)).collect();
        f(&mut slots);
        let names: Vec<&str> = slots.iter().map(|s| s.as_deref().unwrap_or("")).collect();
        self.recent = names.join("|").trim_end_matches('|').to_owned();
    }

    /// The pictures, videos and links in the places, in their order.
    pub fn recent(&self) -> Vec<&str> {
        self.slots().into_iter().flatten().collect()
    }

    /// The place `name` is in, if any.
    pub fn slot_of(&self, name: &str) -> Option<usize> {
        self.slots().iter().position(|s| *s == Some(name))
    }

    /// Puts `name` in place `slot` (the last if past it), replacing what was there; out
    /// of another place it was in, which is left empty.
    pub fn put(&mut self, slot: usize, name: &str) {
        self.edit_slots(|slots| {
            for s in slots.iter_mut() {
                if s.as_deref() == Some(name) {
                    *s = None;
                }
            }
            slots[slot.min(MEDIA_SLOTS - 1)] = Some(name.to_owned());
        });
    }

    /// The place for `name`: the one it's in already, or else `slot`, which it then fills
    /// (replacing what was there).
    pub fn remember(&mut self, name: &str, slot: usize) -> usize {
        if let Some(at) = self.slot_of(name) {
            return at;
        }
        self.put(slot, name);
        slot.min(MEDIA_SLOTS - 1)
    }

    /// The place for something new that shouldn't take the place of `keep` (what plays):
    /// the first empty one, else the last that isn't `keep`'s. `None` when it's there
    /// already.
    pub fn place_for_new(&self, name: &str, keep: &str) -> Option<usize> {
        let slots = self.slots();
        if slots.contains(&Some(name)) {
            return None;
        }
        slots
            .iter()
            .position(Option::is_none)
            .or_else(|| slots.iter().rposition(|s| *s != Some(keep)))
    }

    /// Moves the place `from` to `to`, the others closing up behind it (empty ones too).
    pub fn move_slot(&mut self, from: usize, to: usize) {
        if from >= MEDIA_SLOTS || to >= MEDIA_SLOTS || from == to {
            return;
        }
        self.edit_slots(|slots| {
            let moved = slots.remove(from);
            slots.insert(to, moved);
        });
    }

    /// Empties the place `name` is in (its file is gone).
    pub fn forget(&mut self, name: &str) {
        self.edit_slots(|slots| {
            for s in slots.iter_mut() {
                if s.as_deref() == Some(name) {
                    *s = None;
                }
            }
        });
    }

    /// The messages sent before, newest first.
    pub fn recent_messages(&self) -> Vec<&str> {
        self.messages
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(RECENT_MESSAGES)
            .collect()
    }

    /// Puts `text` first among the messages sent, once, keeping [`RECENT_MESSAGES`].
    pub fn remember_message(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() || text.contains(['\n', '\r']) {
            return;
        }
        let mut list: Vec<&str> = std::iter::once(text)
            .chain(self.recent_messages().into_iter().filter(|m| *m != text))
            .collect();
        list.truncate(RECENT_MESSAGES);
        self.messages = list.join("\n");
    }
}

impl Default for TestPatternSettings {
    fn default() -> Self {
        Self {
            image: String::new(),
            fit: ImageFit::default(),
            fade_ms: 1000,
            recent: String::new(),
            messages: String::new(),
            scale_pct: 100,
            video_loop: true,
            video_muted: true,
            video_volume_pct: 100,
            subtitles: crate::subtitles::Subtitles::Off,
            video_player: VideoPlayer::Auto,
            offset_x: 0,
            offset_y: 0,
            rotation_deg: 0,
            flip: MediaFlip::None,
            camera_size: String::new(),
            camera_effects: String::new(),
            sync_offset_ms: 0,
        }
    }
}

/// Nickname and physical size override for one monitor.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonitorPrefs {
    pub nickname: Option<String>,
    /// Width × height in mm, native orientation.
    pub size_mm: Option<(f64, f64)>,
    /// Identical monitors have shared this (port-less) id's serial: they're told apart
    /// by port from now on, even alone ([`crate::model::remember_shared_serials`]).
    pub shared_serial: bool,
    /// The address of the projector this display is, once connected over PJLink
    /// ([`crate::projector`]). Its password isn't kept here.
    pub projector: Option<String>,
    /// Its picture is off with a blackout (A/V mute): turned back on by the next run if
    /// Seraphim ends before it could.
    pub projector_muted: bool,
}

impl MonitorPrefs {
    /// Takes over what a planned display had once this one, which it stood for, is
    /// connected: only its projector, as the rest is this one's own. Returns the projector
    /// it had that isn't taken, if any.
    pub fn take_projector(&mut self, from: Self) -> Option<String> {
        if self.projector.is_some() {
            return from.projector;
        }
        self.projector = from.projector;
        self.projector_muted |= from.projector_muted;
        None
    }

    /// Whether nothing is set (the entry can be dropped).
    pub fn is_empty(&self) -> bool {
        self.nickname.is_none()
            && self.size_mm.is_none()
            && !self.shared_serial
            && self.projector.is_none()
            && !self.projector_muted
    }
}

impl Settings {
    /// The port-less ids seen shared by identical monitors.
    pub fn shared_serials(&self) -> std::collections::BTreeSet<String> {
        self.monitors
            .iter()
            .filter(|(_, p)| p.shared_serial)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Remembers `ids` as shared by identical monitors.
    pub fn mark_shared_serials(&mut self, ids: impl IntoIterator<Item = String>) {
        for id in ids {
            self.monitors.entry(id).or_default().shared_serial = true;
        }
    }
}

/// Longest nickname kept.
pub const NICKNAME_MAX: usize = 40;
/// Accepted physical sizes, mm per side: from a small display (3 cm) to a large
/// projection screen (10 m wide, about 450″ across). A smaller top refused real
/// projection screens.
pub const SIZE_MM: RangeInclusive<f64> = 30.0..=10_000.0;

/// A physical size (mm) scaled down, keeping its shape, so neither side passes
/// [`SIZE_MM`]'s top, and up so neither falls under its bottom.
pub fn fit_size_mm((w, h): (f64, f64)) -> (f64, f64) {
    let (lo, hi) = (*SIZE_MM.start(), *SIZE_MM.end());
    if w <= 0.0 || h <= 0.0 {
        return (w.clamp(lo, hi), h.clamp(lo, hi));
    }
    let down = (hi / w.max(h)).min(1.0);
    let (w, h) = (w * down, h * down);
    let up = (lo / w.min(h)).max(1.0);
    ((w * up).min(hi), (h * up).min(hi))
}

/// Settings → Previews.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewSettings {
    pub background: BackgroundPreview,
    pub quality: PreviewQuality,
    /// The pointer on the previews.
    pub cursor: PreviewCursor,
    /// A screen's own picture on its tile: see-through or solid.
    pub overlays: PreviewOverlays,
    /// The toolbar has the Preview button while the previews are on too.
    pub toolbar_button: bool,
    pub widget_fps: u32,
    /// The widget's Adaptive (its default): still screens slow down from
    /// [`ADAPTIVE_FPS`], as in the full window.
    pub widget_fps_adaptive: bool,
}

/// Settings → Canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasSettings {
    pub snap: bool,
    pub guides: bool,
    pub snap_threshold_px: u32,
    pub nudge_shift_px: u32,
    /// The unit of the lines measured on the canvas.
    pub measure_units: MeasureUnits,
}

/// Settings → History.
#[derive(Debug, Clone, PartialEq)]
pub struct SafetySettings {
    pub revert_seconds: u32,
    pub confirm_scale: bool,
    pub confirm_disable: bool,
    pub history_size: u32,
    pub clear_history_on_exit: bool,
    /// Ask before a window dropped on a preview lands on an audience screen.
    pub warn_audience_drop: bool,
    /// The action search lists the last actions run from it first ([`UiState::recent_actions`]).
    pub remember_actions: bool,
    /// How many pieces the waiting music's popup keeps, one of [`MUSIC_KEPT`].
    pub music_kept: u32,
}

/// How many pieces the waiting music's popup can keep: the one playing and three ready
/// after it at least.
pub const MUSIC_KEPT: [u32; 5] = [6, 12, 25, 50, 100];

/// Settings → Application and Appearance, and About's updates.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSettings {
    pub start_with_windows: bool,
    /// Ask GitHub for new releases (the only network request Seraphim makes).
    pub check_updates: bool,
    /// Which releases count: stable ones, or test versions too. Only when picked by
    /// hand ([`Self::update_channel_picked`]); else the build's ([`Self::channel_for`]).
    pub update_channel: UpdateChannel,
    /// The channel was picked in Settings: kept whatever build runs next.
    pub update_channel_picked: bool,
    pub remember_geometry: bool,
    /// Seconds a disconnected display keeps its place on the canvas ([`DISCONNECT_GRACE_S`]).
    pub disconnect_grace_s: u32,
    /// Windows on a display that disconnects go to the main one, and back with it.
    pub windows_follow: bool,
    pub close_button: CloseButton,
    /// The accent color: selection, lit buttons, what's chosen.
    pub accent: Accent,
    /// The accent when [`Accent::Custom`].
    pub accent_custom: Rgb,
    /// What waits in Preview: its switch, picture and outlines.
    pub preview_color: Rgb,
    /// What's Live (on the screen): its switch, picture and outlines.
    pub live_color: Rgb,
    /// Windows kept on top of the others: their outline in the previews.
    pub on_top_color: Rgb,
    pub geometry: Option<WindowGeometry>,
    /// Hide Seraphim's windows from screenshots and screen recorders too, not only from
    /// its own previews. On by default.
    pub hide_from_capture: bool,
    /// Apps' own maximize fills both screens of a joined pair, not just one. On by default.
    pub maximize_across: bool,
    /// The widget's background see-through until the pointer is over it. Off by default:
    /// the window is created see-through for it, which a restart applies.
    pub widget_transparent: bool,
}

impl WindowSettings {
    /// The update channel for a build of `kind`: the one picked by hand, else the
    /// build's own (a pre-release starts on Pre-release). `None` for a development
    /// build, which never checks.
    pub fn channel_for(&self, kind: crate::update::BuildKind) -> Option<UpdateChannel> {
        let own = kind.channel()?;
        Some(if self.update_channel_picked {
            self.update_channel
        } else {
            own
        })
    }
}

/// The main window's last position and size, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// A rate earlier versions offered and this one doesn't (5 or 10 fps): Adaptive, in the
/// toolbar and the widget alike, rather than the nearest fixed rate; not a fix to report.
fn read_dropped_fps(table: &Table, settings: &mut Settings, fixes: &mut Vec<Fix>) {
    let dropped = |section: &str, key: &str| {
        table
            .get(section)
            .and_then(|t| t.get(key))
            .and_then(Value::as_integer)
            .is_some_and(|v| DROPPED_FPS.contains(&v))
    };
    if dropped("ui", "fps") {
        settings.ui.fps = ADAPTIVE_FPS;
        settings.ui.fps_adaptive = true;
        fixes.retain(|f| f.key != "ui.fps");
    }
    if dropped("preview", "widget_fps") {
        settings.preview.widget_fps = ADAPTIVE_FPS;
        settings.preview.widget_fps_adaptive = true;
        fixes.retain(|f| f.key != "preview.widget_fps");
    }
}

/// The section holding settings this version doesn't know.
const UNKNOWN: &str = "unknown";

/// Keys an older Seraphim wrote that no longer mean anything: read without a warning,
/// and gone at the next save.
const RETIRED: &[(&str, &str)] = &[
    ("profiles", "store_ddc"),
    ("profiles", "store_input"),
    // Previews always pause while Seraphim is minimized or in the tray.
    ("preview", "pause_when_hidden"),
    // The Show panel opens docked from the full window, floating from the widget.
    ("ui", "patterns_docked"),
];

/// Settings → Profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSettings {
    pub match_by: MatchBy,
}

/// Find My Mouse: a ring on the tile previews where the pointer is.
#[derive(Debug, Clone, PartialEq)]
pub struct FindMouseSettings {
    pub enabled: bool,
    /// Tapping this Ctrl twice shows the ring (or not at all).
    pub double_ctrl: FindMouseCtrl,
    /// Shaking the mouse, past `shake_distance_px` of back-and-forth, shows the ring.
    pub shake: bool,
    pub shake_distance_px: u32,
    pub on_screen: FindMouseScreen,
}

impl Default for FindMouseSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            double_ctrl: FindMouseCtrl::default(),
            shake: true,
            shake_distance_px: 2400,
            on_screen: FindMouseScreen::default(),
        }
    }
}

/// Toolbar and layout state, remembered between runs.
#[derive(Debug, Clone, PartialEq)]
pub struct UiState {
    pub view: View,
    pub preview: bool,
    pub interactive: bool,
    pub fps: u32,
    /// The Inspector beside the canvas; closed, the canvas is read-only.
    pub inspector: bool,
    /// The Inspector beside the table, open or closed on its own.
    pub table_inspector: bool,
    pub inspector_tab: InspectorTab,
    pub settings_section: SettingsSection,
    /// Name of the profile picked in the bottom bar; empty when none.
    pub profile: String,
    /// Pin, in widget mode: the widget stays on top. The full window never does.
    pub pinned: bool,
    /// "Adaptive": previews of screens where nothing changes drop towards 4 fps, and
    /// come back to `fps` at the first change.
    pub fps_adaptive: bool,
    /// The Show panel's Preview: sections can be set up out of sight and put Live. Off
    /// (the default), every change in the panel goes Live at once.
    pub show_preview: bool,
    /// Sync Settings: every screen shows the same sections, set together.
    pub sync_screens: bool,
    /// Displays whose videos are as long play them in sync
    /// ([`crate::video_sync`]).
    pub sync_videos: bool,
    /// The Show panel's Media picture plays a video along with the screen (Windows
    /// decodes a second, silent copy of it). On by default.
    pub video_preview: bool,
    pub canvas_units: CanvasUnits,
    /// The actions last run from the action search, newest first, one name per line
    /// (as the search lists them). Personal (a monitor's name): never in Debug.
    pub recent_actions: String,
}

/// How many actions the action search remembers.
pub const RECENT_ACTIONS: usize = 3;

impl UiState {
    /// Whether the Inspector is open in the view shown: each view has its own.
    pub fn inspector_open(&self) -> bool {
        match self.view {
            View::Graphical => self.inspector,
            View::Tabular => self.table_inspector,
        }
    }

    /// Opens or closes the Inspector in the view shown; the other view keeps its own.
    pub fn toggle_inspector(&mut self) {
        let open = match self.view {
            View::Graphical => &mut self.inspector,
            View::Tabular => &mut self.table_inspector,
        };
        *open = !*open;
    }

    /// The actions last run from the action search, newest first.
    pub fn recent_actions(&self) -> Vec<&str> {
        self.recent_actions
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(RECENT_ACTIONS)
            .collect()
    }

    /// Puts `label` first among the recent actions, once, keeping [`RECENT_ACTIONS`].
    pub fn remember_action(&mut self, label: &str) {
        let label = label.trim();
        if label.is_empty() || label.contains(['\n', '\r']) {
            return;
        }
        let mut list: Vec<&str> = std::iter::once(label)
            .chain(self.recent_actions().into_iter().filter(|a| *a != label))
            .collect();
        list.truncate(RECENT_ACTIONS);
        self.recent_actions = list.join("\n");
    }

    /// Takes `label` out of the recent actions.
    pub fn forget_action(&mut self, label: &str) {
        self.recent_actions = self
            .recent_actions()
            .into_iter()
            .filter(|a| *a != label)
            .collect::<Vec<_>>()
            .join("\n");
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preview: PreviewSettings {
                background: BackgroundPreview::default(),
                quality: PreviewQuality::default(),
                cursor: PreviewCursor::default(),
                overlays: PreviewOverlays::default(),
                toolbar_button: false,
                widget_fps: ADAPTIVE_FPS,
                widget_fps_adaptive: true,
            },
            canvas: CanvasSettings {
                snap: true,
                guides: true,
                snap_threshold_px: 8,
                nudge_shift_px: 10,
                measure_units: MeasureUnits::default(),
            },
            safety: SafetySettings {
                revert_seconds: 15,
                confirm_scale: true,
                confirm_disable: true,
                history_size: 50,
                clear_history_on_exit: false,
                warn_audience_drop: false,
                remember_actions: true,
                music_kept: 12,
            },
            window: WindowSettings {
                start_with_windows: false,
                check_updates: true,
                update_channel: UpdateChannel::default(),
                update_channel_picked: false,
                remember_geometry: true,
                disconnect_grace_s: 3,
                windows_follow: true,
                close_button: CloseButton::default(),
                accent: Accent::default(),
                accent_custom: Rgb::CYAN,
                preview_color: Rgb::PREVIEW_GREEN,
                live_color: Rgb::LIVE_RED,
                on_top_color: Rgb::ON_TOP_PURPLE,
                geometry: None,
                hide_from_capture: true,
                maximize_across: true,
                widget_transparent: false,
            },
            profiles: ProfileSettings {
                match_by: MatchBy::default(),
            },
            shortcuts: Keymap::default(),
            find_mouse: FindMouseSettings::default(),
            mouse_edges: MouseEdges::default(),
            show: ShowSettings::default(),
            // On in beta builds, where how much they use is worth seeing.
            show_usage: crate::update::BuildKind::current() == crate::update::BuildKind::PreRelease,
            ui: UiState {
                view: View::default(),
                preview: true,
                interactive: false,
                fps: 30,
                inspector: false,
                table_inspector: false,
                inspector_tab: InspectorTab::default(),
                settings_section: SettingsSection::default(),
                profile: String::new(),
                pinned: false,
                fps_adaptive: true,
                show_preview: false,
                sync_screens: false,
                sync_videos: false,
                video_preview: true,
                canvas_units: CanvasUnits::default(),
                recent_actions: String::new(),
            },
            last_seen_version: String::new(),
            test_pattern: TestPatternSettings::default(),
            monitors: BTreeMap::new(),
            window_actions: crate::winactions::WindowActions::default(),
            sounds: SoundSettings::default(),
            remote: RemoteSettings::default(),
            unknown: Table::new(),
        }
    }
}

impl Settings {
    /// Describes every stored value: its section, key and allowed values.
    fn visit<V: Visitor>(&mut self, v: &mut V) {
        let p = &mut self.preview;
        v.choice("preview", "background", &mut p.background);
        v.choice("preview", "quality", &mut p.quality);
        v.choice("preview", "cursor", &mut p.cursor);
        v.choice("preview", "overlays", &mut p.overlays);
        v.bool("preview", "toolbar_button", &mut p.toolbar_button);
        v.one_of("preview", "widget_fps", &mut p.widget_fps, WIDGET_FPS);
        v.bool("preview", "widget_fps_adaptive", &mut p.widget_fps_adaptive);

        let r = &mut self.remote;
        v.choice("remote", "at_start", &mut r.at_start);
        v.range("remote", "port", &mut r.port, REMOTE_PORT);
        v.bool("remote", "on", &mut r.on);

        let c = &mut self.canvas;
        v.bool("canvas", "snap", &mut c.snap);
        v.bool("canvas", "guides", &mut c.guides);
        v.range(
            "canvas",
            "snap_threshold_px",
            &mut c.snap_threshold_px,
            SNAP_THRESHOLD_PX,
        );
        v.one_of(
            "canvas",
            "nudge_shift_px",
            &mut c.nudge_shift_px,
            NUDGE_STEPS,
        );
        v.choice("canvas", "measure_units", &mut c.measure_units);

        let s = &mut self.safety;
        v.range(
            "safety",
            "revert_seconds",
            &mut s.revert_seconds,
            REVERT_SECONDS,
        );
        v.bool("safety", "confirm_scale", &mut s.confirm_scale);
        v.bool("safety", "confirm_disable", &mut s.confirm_disable);
        v.bool("safety", "warn_audience_drop", &mut s.warn_audience_drop);
        v.bool("safety", "remember_actions", &mut s.remember_actions);
        v.one_of("safety", "music_kept", &mut s.music_kept, &MUSIC_KEPT);
        v.range("safety", "history_size", &mut s.history_size, HISTORY_SIZE);
        v.bool(
            "safety",
            "clear_history_on_exit",
            &mut s.clear_history_on_exit,
        );

        let w = &mut self.window;
        v.bool("window", "start_with_windows", &mut w.start_with_windows);
        v.bool("window", "check_updates", &mut w.check_updates);
        v.choice("window", "update_channel", &mut w.update_channel);
        v.bool(
            "window",
            "update_channel_picked",
            &mut w.update_channel_picked,
        );
        v.bool("window", "remember_geometry", &mut w.remember_geometry);
        v.range(
            "window",
            "disconnect_grace_s",
            &mut w.disconnect_grace_s,
            DISCONNECT_GRACE_S,
        );
        v.bool("window", "windows_follow", &mut w.windows_follow);
        v.choice("window", "close_button", &mut w.close_button);
        v.choice("window", "accent", &mut w.accent);
        v.color("window", "accent_custom", &mut w.accent_custom);
        v.color("window", "preview_color", &mut w.preview_color);
        v.color("window", "live_color", &mut w.live_color);
        v.color("window", "on_top_color", &mut w.on_top_color);
        v.geometry("window", "geometry", &mut w.geometry);
        v.bool("window", "hide_from_capture", &mut w.hide_from_capture);
        v.bool("window", "maximize_across", &mut w.maximize_across);
        v.bool("window", "widget_transparent", &mut w.widget_transparent);

        let pr = &mut self.profiles;
        v.choice("profiles", "match_by", &mut pr.match_by);

        let f = &mut self.find_mouse;
        v.bool("find_mouse", "enabled", &mut f.enabled);
        v.choice("find_mouse", "double_ctrl", &mut f.double_ctrl);
        v.bool("find_mouse", "shake", &mut f.shake);
        v.one_of(
            "find_mouse",
            "shake_distance_px",
            &mut f.shake_distance_px,
            SHAKE_DISTANCES,
        );
        v.choice("find_mouse", "on_screen", &mut f.on_screen);

        v.choice("mouse", "edges", &mut self.mouse_edges);

        let sh = &mut self.show;
        v.one_of(
            "show",
            "timer_warning_min",
            &mut sh.timer_warning_min,
            TIMER_WARNING_MIN,
        );
        v.bool("show", "keep_awake", &mut sh.keep_awake);

        v.bool("debug", "show_usage", &mut self.show_usage);

        let u = &mut self.ui;
        v.choice("ui", "view", &mut u.view);
        v.bool("ui", "preview", &mut u.preview);
        v.bool("ui", "interactive", &mut u.interactive);
        v.one_of("ui", "fps", &mut u.fps, PREVIEW_FPS);
        v.bool("ui", "fps_adaptive", &mut u.fps_adaptive);
        v.bool("ui", "show_preview", &mut u.show_preview);
        v.bool("ui", "sync_screens", &mut u.sync_screens);
        v.bool("ui", "sync_videos", &mut u.sync_videos);
        v.bool("ui", "video_preview", &mut u.video_preview);
        v.bool("ui", "inspector", &mut u.inspector);
        v.bool("ui", "table_inspector", &mut u.table_inspector);
        v.choice("ui", "inspector_tab", &mut u.inspector_tab);
        v.choice("ui", "settings_section", &mut u.settings_section);
        v.string("ui", "profile", &mut u.profile);
        v.bool("ui", "pinned", &mut u.pinned);
        v.choice("ui", "canvas_units", &mut u.canvas_units);
        v.string("ui", "recent_actions", &mut u.recent_actions);

        v.string("app", "last_seen_version", &mut self.last_seen_version);

        v.string("test_pattern", "image", &mut self.test_pattern.image);
        v.choice("test_pattern", "fit", &mut self.test_pattern.fit);
        v.string("window_actions", "custom", &mut self.window_actions.custom);
        v.range("sounds", "volume_pct", &mut self.sounds.volume_pct, 0..=100);
        v.bool("sounds", "bells_at_zero", &mut self.sounds.bells_at_zero);
        v.bool(
            "sounds",
            "chime_at_warning",
            &mut self.sounds.chime_at_warning,
        );
        v.bool("sounds", "fade_at_zero", &mut self.sounds.fade_at_zero);
        v.string("sounds", "looping", &mut self.sounds.looping);
        v.string("sounds", "looping_one", &mut self.sounds.looping_one);
        v.range(
            "sounds",
            "music_seed",
            &mut self.sounds.music_seed,
            0..=MUSIC_SEED_MAX,
        );
        v.bool(
            "window_actions",
            "run_on_send",
            &mut self.window_actions.run_on_send,
        );
        v.one_of(
            "test_pattern",
            "fade_ms",
            &mut self.test_pattern.fade_ms,
            FADE_MS,
        );
        v.string("test_pattern", "recent", &mut self.test_pattern.recent);
        v.string("test_pattern", "messages", &mut self.test_pattern.messages);
        v.string(
            "test_pattern",
            "camera_size",
            &mut self.test_pattern.camera_size,
        );
        v.string(
            "test_pattern",
            "camera_effects",
            &mut self.test_pattern.camera_effects,
        );
        v.range(
            "test_pattern",
            "scale_pct",
            &mut self.test_pattern.scale_pct,
            IMAGE_SCALE,
        );
        v.bool(
            "test_pattern",
            "video_loop",
            &mut self.test_pattern.video_loop,
        );
        v.bool(
            "test_pattern",
            "video_muted",
            &mut self.test_pattern.video_muted,
        );
        v.range(
            "test_pattern",
            "video_volume_pct",
            &mut self.test_pattern.video_volume_pct,
            VIDEO_VOLUME,
        );
        let mut subtitles = String::from(self.test_pattern.subtitles.clone());
        v.string("test_pattern", "subtitles", &mut subtitles);
        self.test_pattern.subtitles = subtitles.into();
        v.choice(
            "test_pattern",
            "video_player",
            &mut self.test_pattern.video_player,
        );
        v.signed(
            "test_pattern",
            "offset_x",
            &mut self.test_pattern.offset_x,
            MEDIA_OFFSET,
        );
        v.signed(
            "test_pattern",
            "sync_offset_ms",
            &mut self.test_pattern.sync_offset_ms,
            SYNC_OFFSET_MS,
        );
        v.signed(
            "test_pattern",
            "offset_y",
            &mut self.test_pattern.offset_y,
            MEDIA_OFFSET,
        );
        v.range(
            "test_pattern",
            "rotation_deg",
            &mut self.test_pattern.rotation_deg,
            ROTATION_DEG,
        );
        v.choice("test_pattern", "flip", &mut self.test_pattern.flip);
    }

    /// Puts what Settings shows in `section` back to its defaults, leaving everything
    /// else (and what isn't shown there, like the window's place). Whether the section
    /// has anything to reset (About and Debug don't).
    pub fn reset_section(&mut self, section: SettingsSection) -> bool {
        let d = Self::default();
        match section {
            SettingsSection::About | SettingsSection::Debug => return false,
            SettingsSection::General => {
                let (w, dw) = (&mut self.window, &d.window);
                w.start_with_windows = dw.start_with_windows;
                w.remember_geometry = dw.remember_geometry;
                w.disconnect_grace_s = dw.disconnect_grace_s;
                w.windows_follow = dw.windows_follow;
                w.hide_from_capture = dw.hide_from_capture;
                w.maximize_across = dw.maximize_across;
                w.close_button = dw.close_button;
                w.widget_transparent = dw.widget_transparent;
            }
            SettingsSection::Appearance => {
                let (w, dw) = (&mut self.window, &d.window);
                w.accent = dw.accent;
                w.accent_custom = dw.accent_custom;
                w.preview_color = dw.preview_color;
                w.live_color = dw.live_color;
                w.on_top_color = dw.on_top_color;
            }
            SettingsSection::Preview => self.preview = d.preview,
            SettingsSection::Canvas => self.canvas = d.canvas,
            SettingsSection::AppWindows => {
                self.window_actions = d.window_actions;
            }
            SettingsSection::Show => {
                self.show = d.show;
                self.test_pattern.fade_ms = d.test_pattern.fade_ms;
                self.safety.warn_audience_drop = d.safety.warn_audience_drop;
                self.ui.video_preview = d.ui.video_preview;
                self.test_pattern.video_player = d.test_pattern.video_player;
            }
            SettingsSection::Remote => self.remote = self.remote.reset(),
            SettingsSection::Safety => {
                let warn = self.safety.warn_audience_drop;
                self.safety = d.safety;
                self.safety.warn_audience_drop = warn;
            }
            SettingsSection::Profiles => self.profiles = d.profiles,
            SettingsSection::Shortcuts => self.shortcuts.reset(Action::ALL),
            SettingsSection::Mouse => {
                self.find_mouse = d.find_mouse;
                self.mouse_edges = d.mouse_edges;
            }
        }
        true
    }

    /// Reads settings from TOML text, fixing what it can. Fails only if the text isn't
    /// TOML at all.
    pub fn from_toml(text: &str) -> Result<(Self, Vec<Fix>), toml::de::Error> {
        let mut table: Table = text.parse()?;
        // Kept from an earlier save: back where they belong, unless there's a newer value
        // there. What this version knows is read; the rest is kept again.
        // Those already kept were warned about when first found: kept again quietly.
        let mut was_kept: BTreeSet<(String, String)> = BTreeSet::new();
        if let Some(Value::Table(kept)) = table.remove(UNKNOWN) {
            for (key, value) in kept {
                match (table.get_mut(&key), value) {
                    (Some(Value::Table(section)), Value::Table(values)) => {
                        for (k, v) in values {
                            if !section.contains_key(&k) {
                                was_kept.insert((key.clone(), k.clone()));
                                section.insert(k, v);
                            }
                        }
                    }
                    (None, value) => {
                        if let Value::Table(values) = &value {
                            was_kept.extend(values.keys().map(|k| (key.clone(), k.clone())));
                        } else {
                            was_kept.insert((key.clone(), String::new()));
                        }
                        table.insert(key, value);
                    }
                    _ => {}
                }
            }
        }
        let table = table;
        let mut reader = Reader {
            table: &table,
            fixes: Vec::new(),
            seen: BTreeSet::new(),
        };

        match table.get("schema_version") {
            None => reader
                .fixes
                .push(Fix::new("schema_version", "missing; assuming current")),
            Some(Value::Integer(v)) if *v > SCHEMA_VERSION => {
                reader.fixes.push(Fix::new(
                    "schema_version",
                    format!("{v} is newer than {SCHEMA_VERSION}; reading what's understood"),
                ));
            }
            Some(Value::Integer(_)) => {}
            Some(_) => reader
                .fixes
                .push(Fix::new("schema_version", "not a number; ignored")),
        }

        let mut settings = Settings::default();
        settings.visit(&mut reader);
        read_old_find_mouse(&table, &mut settings, &mut reader.seen);
        // Before schema 2, On the Screen was often left at When Seraphim Is Hidden, so the
        // ring never reached the real pointer with Seraphim in front: Always, once.
        let before_2 = table
            .get("schema_version")
            .and_then(Value::as_integer)
            .is_some_and(|v| v < 2);
        if before_2 && settings.find_mouse.on_screen == FindMouseScreen::WhenHidden {
            settings.find_mouse.on_screen = FindMouseScreen::Always;
        }
        // Before schema 3 the shake was far too easy to set off (1200 was the default):
        // the new default, once. And betas show their CPU and memory use from now on.
        let before_3 = table
            .get("schema_version")
            .and_then(Value::as_integer)
            .is_some_and(|v| v < 3);
        if before_3 {
            let f = &mut settings.find_mouse;
            f.shake_distance_px = f
                .shake_distance_px
                .max(FindMouseSettings::default().shake_distance_px);
            settings.show_usage |= Settings::default().show_usage;
        }
        let mut fixes = reader.fixes;
        read_dropped_fps(&table, &mut settings, &mut fixes);
        // Before the channel followed the build, Pre-release could only be picked by
        // hand: kept as picked, whatever build reads it.
        let window = table.get("window");
        let saved = |key: &str| window.and_then(|w| w.get(key)).is_some();
        if saved("update_channel")
            && !saved("update_channel_picked")
            && settings.window.update_channel == UpdateChannel::PreRelease
        {
            settings.window.update_channel_picked = true;
        }
        // Up to this version the global shortcuts were here; now in `seraphim.keys.toml`,
        // which wins when it's there.
        match table.get("shortcuts") {
            Some(Value::Table(t)) => {
                settings.shortcuts = Keymap::from_settings_section(t, &mut fixes);
            }
            Some(_) => fixes.push(Fix::new("shortcuts", "not a table; defaults")),
            None => {}
        }
        if let Some(v) = table.get("displays") {
            settings.monitors = read_monitors(v, &mut fixes);
        }
        if let Some(v) = table.get("window_apps") {
            settings.window_actions.apps = read_window_apps(v, &mut fixes);
        }
        const KEPT: &str = "unknown; kept in [unknown]";
        for (section, value) in &table {
            if ["schema_version", "displays", "window_apps", "shortcuts"]
                .contains(&section.as_str())
            {
                continue;
            }
            match value {
                Value::Table(t) => {
                    for (key, v) in t {
                        let retired = RETIRED.contains(&(section.as_str(), key.as_str()));
                        if !retired && !reader.seen.contains(&(section.as_str(), key.as_str())) {
                            if !was_kept.contains(&(section.clone(), key.clone())) {
                                fixes.push(Fix::new(format!("{section}.{key}"), KEPT));
                            }
                            let kept = settings
                                .unknown
                                .entry(section.clone())
                                .or_insert_with(|| Value::Table(Table::new()));
                            if let Value::Table(kept) = kept {
                                kept.insert(key.clone(), v.clone());
                            }
                        }
                    }
                }
                other => {
                    if !was_kept.contains(&(section.clone(), String::new())) {
                        fixes.push(Fix::new(section.clone(), KEPT));
                    }
                    settings.unknown.insert(section.clone(), other.clone());
                }
            }
        }
        Ok((settings, fixes))
    }

    /// Writes the settings as TOML, with every value present.
    pub fn to_toml(&self) -> String {
        let mut writer = Writer {
            table: Table::new(),
        };
        writer
            .table
            .insert("schema_version".into(), Value::Integer(SCHEMA_VERSION));
        // `visit` takes `&mut self` so the reader can fill it in; the writer only reads.
        self.clone().visit(&mut writer);
        // Always written, empty too: the list replaces the presets once saved.
        let apps: Table = self
            .window_actions
            .apps
            .iter()
            .map(|(exe, p)| (exe.clone(), Value::String(p.to_string())))
            .collect();
        writer
            .table
            .insert("window_apps".into(), Value::Table(apps));
        let monitors = write_monitors(&self.monitors);
        if !monitors.is_empty() {
            writer
                .table
                .insert("displays".into(), Value::Table(monitors));
        }
        if !self.unknown.is_empty() {
            writer
                .table
                .insert(UNKNOWN.into(), Value::Table(self.unknown.clone()));
        }
        let body = toml::to_string(&writer.table).expect("settings table always serialises");
        format!("# Seraphim settings. Changes in the app save automatically.\n\n{body}")
    }

    /// Loads `path`, and the shortcuts from `seraphim.keys.toml` beside it when it's there.
    /// A missing file gives defaults; a file that isn't TOML is renamed to `<name>.bad`
    /// and gives defaults.
    pub fn load(path: &Path) -> Loaded {
        let mut loaded = Self::load_conf(path);
        match Keymap::load(&path.with_file_name(keymap::FILE)) {
            Ok(Some((keys, fixes))) => {
                loaded.settings.shortcuts = keys;
                loaded.fixes.extend(fixes);
            }
            Ok(None) => {}
            Err(keymap::LoadError::Aside(fix)) => loaded.fixes.push(fix),
            Err(keymap::LoadError::Unreadable(why)) => {
                loaded.fixes.push(Fix::new(
                    keymap::FILE,
                    format!("unreadable ({why}); changes to shortcuts are for this session only"),
                ));
                loaded.may_write_keys = false;
            }
        }
        loaded
    }

    fn load_conf(path: &Path) -> Loaded {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Loaded {
                    settings: Settings::default(),
                    fixes: Vec::new(),
                    outcome: LoadOutcome::Missing,
                    may_write_keys: true,
                };
            }
            // Not UTF-8 (e.g. saved by an ANSI editor): as broken as bad TOML.
            Err(e) if e.kind() == io::ErrorKind::InvalidData => return corrupt(path, e),
            Err(e) => {
                return Loaded {
                    settings: Settings::default(),
                    fixes: Vec::new(),
                    outcome: LoadOutcome::Unreadable(e.to_string()),
                    may_write_keys: true,
                };
            }
        };
        match Settings::from_toml(&text) {
            Ok((settings, fixes)) => {
                let outcome = match file_schema(&text) {
                    // Saving would drop what this version doesn't understand: keep a copy
                    // of the file as it was first.
                    Some(version) if version > SCHEMA_VERSION => {
                        let copy = aside_path(path, &format!("v{version}"));
                        let backup = fs::copy(path, &copy).ok().map(|_| copy);
                        LoadOutcome::Newer { version, backup }
                    }
                    _ => LoadOutcome::Loaded,
                };
                Loaded {
                    settings,
                    fixes,
                    outcome,
                    may_write_keys: true,
                }
            }
            Err(e) => corrupt(path, e),
        }
    }

    /// Writes `path` atomically: a temp file in the same folder, flushed, then renamed over
    /// the old file. Creates the folder if needed. The shortcuts go to `seraphim.keys.toml`
    /// beside it, if they're to be written ([`Loaded::may_write_keys`]).
    pub fn save(&self, path: &Path, with_keys: bool) -> io::Result<()> {
        write_atomic(path, self.to_toml().as_bytes())?;
        if with_keys {
            self.shortcuts.save(&path.with_file_name(keymap::FILE))?;
        }
        Ok(())
    }
}

/// `DEL-A1D2-7F2K3J3` → `DEL-A1D2-<serial>`: a monitor id (`MonitorKey::id`) without the
/// serial or device path, for anything shown in Settings → Debug.
///
/// An id of another shape (edited by hand) becomes `<id>`.
pub fn redacted_id(id: &str) -> String {
    let mut parts = id.splitn(3, '-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(pnp), Some(product), Some(_))
            if pnp.len() == 3
                && product.len() == 4
                && pnp.chars().all(|c| c.is_ascii_alphanumeric())
                && product.chars().all(|c| c.is_ascii_hexdigit()) =>
        {
            format!("{pnp}-{product}-<serial>")
        }
        _ => "<id>".to_owned(),
    }
}

/// v0.1.0's `find_mouse.trigger` (one of Left Ctrl twice, Right Ctrl twice, Shake),
/// as v0.2.0's separate Double-Tap Ctrl and Shake, when the file has no newer keys.
fn read_old_find_mouse(
    table: &Table,
    settings: &mut Settings,
    seen: &mut BTreeSet<(&'static str, &'static str)>,
) {
    let Some(section) = table.get("find_mouse").and_then(Value::as_table) else {
        return;
    };
    let Some(old) = section.get("trigger").and_then(Value::as_str) else {
        return;
    };
    seen.insert(("find_mouse", "trigger"));
    if section.contains_key("double_ctrl") || section.contains_key("shake") {
        return;
    }
    let f = &mut settings.find_mouse;
    (f.double_ctrl, f.shake) = match old {
        "double_right_ctrl" => (FindMouseCtrl::Right, false),
        "shake" => (FindMouseCtrl::Off, true),
        _ => (FindMouseCtrl::Left, false),
    };
}

/// `[window_apps]` `"powerpnt.exe" = "Shift+F5"` → each app's preferred window action.
fn read_window_apps(
    v: &Value,
    fixes: &mut Vec<Fix>,
) -> BTreeMap<String, crate::winactions::Preferred> {
    let Value::Table(t) = v else {
        fixes.push(Fix::new("window_apps", "expected a table; ignored"));
        return BTreeMap::new();
    };
    t.iter()
        .filter_map(|(exe, v)| match v.as_str().map(str::parse) {
            Some(Ok(p)) => Some((exe.to_ascii_lowercase(), p)),
            _ => {
                // An app name is personal enough to leave out of Debug's list of fixes.
                fixes.push(Fix::new("window_apps", "an entry isn't an action; ignored"));
                None
            }
        })
        .collect()
}

/// `[displays."DEL-A1D2-7F2K3J3"]` tables → preferences, fixing what it can.
fn read_monitors(v: &Value, fixes: &mut Vec<Fix>) -> BTreeMap<String, MonitorPrefs> {
    let mut out = BTreeMap::new();
    let Some(t) = v.as_table() else {
        fixes.push(Fix::new("displays", "expected a table; ignored"));
        return out;
    };
    for (id, entry) in t {
        // Fixes show in Settings → Debug, so they name the monitor without its serial.
        let shown = redacted_id(id);
        let at = |k: &str| format!("displays.{shown}.{k}");
        let Some(e) = entry.as_table() else {
            fixes.push(Fix::new(
                format!("displays.{shown}"),
                "expected a table; ignored",
            ));
            continue;
        };
        let mut p = MonitorPrefs::default();
        for (k, val) in e {
            match (k.as_str(), val) {
                ("nickname", Value::String(n)) => {
                    let n = n.trim();
                    if n.chars().count() > NICKNAME_MAX {
                        fixes.push(Fix::new(
                            at("nickname"),
                            format!("longer than {NICKNAME_MAX} characters; cut"),
                        ));
                    }
                    let n: String = n.chars().take(NICKNAME_MAX).collect();
                    p.nickname = Some(n).filter(|n| !n.is_empty());
                }
                ("width_mm" | "height_mm", Value::Float(_) | Value::Integer(_)) => {}
                ("shared_serial", Value::Boolean(b)) => p.shared_serial = *b,
                ("projector_muted", Value::Boolean(b)) => p.projector_muted = *b,
                ("projector", Value::String(a)) => {
                    p.projector = Some(a.trim().to_lowercase()).filter(|a| !a.is_empty());
                }
                _ => fixes.push(Fix::new(at(k), "unknown key or wrong type; ignored")),
            }
        }
        let num = |k: &str| {
            e.get(k)
                .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        };
        match (num("width_mm"), num("height_mm")) {
            (Some(w), Some(h)) if SIZE_MM.contains(&w) && SIZE_MM.contains(&h) => {
                p.size_mm = Some((w, h))
            }
            (None, None) => {}
            _ => fixes.push(Fix::new(
                at("width_mm"),
                "size missing or out of range; forgotten",
            )),
        }
        if !p.is_empty() {
            out.insert(id.clone(), p);
        }
    }
    out
}

fn write_monitors(monitors: &BTreeMap<String, MonitorPrefs>) -> Table {
    let mut t = Table::new();
    for (id, p) in monitors.iter().filter(|(_, p)| !p.is_empty()) {
        let mut e = Table::new();
        if let Some(n) = &p.nickname {
            e.insert("nickname".into(), Value::String(n.clone()));
        }
        if let Some((w, h)) = p.size_mm {
            e.insert("width_mm".into(), Value::Float((w * 10.0).round() / 10.0));
            e.insert("height_mm".into(), Value::Float((h * 10.0).round() / 10.0));
        }
        if p.shared_serial {
            e.insert("shared_serial".into(), Value::Boolean(true));
        }
        if let Some(a) = &p.projector {
            e.insert("projector".into(), Value::String(a.clone()));
        }
        if p.projector_muted {
            e.insert("projector_muted".into(), Value::Boolean(true));
        }
        t.insert(id.clone(), Value::Table(e));
    }
    t
}

/// Writes `bytes` to `path` through a temp file and a rename, so a crash never leaves a
/// half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?
    };
    // `rename` replaces an existing file on Windows too (MoveFileExW + REPLACE_EXISTING).
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// The `schema_version` a settings file declares, if it parses and has one.
fn file_schema(text: &str) -> Option<i64> {
    text.parse::<Table>()
        .ok()?
        .get("schema_version")?
        .as_integer()
}

/// Moves a file that isn't valid settings aside and gives defaults.
fn corrupt(path: &Path, error: impl std::fmt::Display) -> Loaded {
    let bad = aside_path(path, "bad");
    let backup = fs::rename(path, &bad).ok().map(|()| bad);
    Loaded {
        settings: Settings::default(),
        fixes: Vec::new(),
        outcome: LoadOutcome::Corrupt {
            error: error.to_string(),
            backup,
        },
        may_write_keys: true,
    }
}

/// A free name beside `path` for keeping a file aside: `seraphim.conf.toml.bad`, or
/// `seraphim.conf.toml.bad.2`, `.bad.3`, … when earlier ones are still there, so an earlier
/// copy is never replaced.
pub fn aside_path(path: &Path, suffix: &str) -> PathBuf {
    let with = |extra: &str| {
        let mut s = path.as_os_str().to_owned();
        s.push(format!(".{suffix}{extra}"));
        PathBuf::from(s)
    };
    let first = with("");
    if !first.exists() {
        return first;
    }
    (2u32..)
        .map(|n| with(&format!(".{n}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// The result of [`Settings::load`].
#[derive(Debug)]
pub struct Loaded {
    pub settings: Settings,
    /// Values that were fixed while reading; each should be logged.
    pub fixes: Vec<Fix>,
    pub outcome: LoadOutcome,
    /// False when `seraphim.keys.toml` is there but couldn't be read: it's not to be written.
    pub may_write_keys: bool,
}

/// How reading `seraphim.conf.toml` went.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadOutcome {
    Loaded,
    /// No file yet (first run).
    Missing,
    /// The file exists but couldn't be read (permissions, locked); it was left alone.
    Unreadable(String),
    /// The file isn't TOML. It was renamed to `backup` if that worked.
    Corrupt {
        error: String,
        backup: Option<PathBuf>,
    },
    /// The file comes from a newer Seraphim (`schema_version` above ours). What was
    /// understood is loaded; the file was first copied to `backup` if that worked.
    Newer {
        version: i64,
        backup: Option<PathBuf>,
    },
}

impl LoadOutcome {
    /// Whether saving over the file is safe: it would lose nothing the user hasn't got a
    /// copy of. False for a file that couldn't be read, or that couldn't be moved or
    /// copied aside; the app then keeps changes for this session only.
    pub fn may_overwrite(&self) -> bool {
        match self {
            Self::Loaded | Self::Missing => true,
            Self::Unreadable(_) => false,
            Self::Corrupt { backup, .. } | Self::Newer { backup, .. } => backup.is_some(),
        }
    }
}

/// One value fixed while loading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// `section.key`
    pub key: String,
    pub message: String,
}

impl Fix {
    pub(crate) fn new(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Fix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.key, self.message)
    }
}

// ---------------------------------------------------------------------------------------
// Reader / writer
// ---------------------------------------------------------------------------------------

trait Visitor {
    fn bool(&mut self, section: &'static str, key: &'static str, v: &mut bool);
    fn range(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut u32,
        range: RangeInclusive<u32>,
    );
    /// A whole number that can be negative, within `range`.
    fn signed(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut i32,
        range: RangeInclusive<i32>,
    );
    /// One of a fixed list of numbers; other values snap to the nearest.
    fn one_of(&mut self, section: &'static str, key: &'static str, v: &mut u32, allowed: &[u32]);
    fn choice<C: Choice>(&mut self, section: &'static str, key: &'static str, v: &mut C);
    fn string(&mut self, section: &'static str, key: &'static str, v: &mut String);
    /// A colour, `#rrggbb`.
    fn color(&mut self, section: &'static str, key: &'static str, v: &mut Rgb);
    fn geometry(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut Option<WindowGeometry>,
    );
}

struct Reader<'a> {
    table: &'a Table,
    fixes: Vec<Fix>,
    seen: BTreeSet<(&'static str, &'static str)>,
}

impl Reader<'_> {
    /// The raw value, if present. Missing keys are normal (older file) and not a fix.
    fn get(&mut self, section: &'static str, key: &'static str) -> Option<&Value> {
        self.seen.insert((section, key));
        self.table.get(section)?.as_table()?.get(key)
    }

    fn fix(&mut self, section: &str, key: &str, message: impl Into<String>) {
        self.fixes
            .push(Fix::new(format!("{section}.{key}"), message));
    }

    fn integer(&mut self, section: &'static str, key: &'static str) -> Option<i64> {
        match self.get(section, key)? {
            Value::Integer(i) => Some(*i),
            // Accept whole floats ("15.0"), people edit this file by hand.
            Value::Float(f) if f.fract() == 0.0 && f.is_finite() => Some(*f as i64),
            other => {
                let ty = other.type_str();
                self.fix(
                    section,
                    key,
                    format!("expected a number, found {ty}; using default"),
                );
                None
            }
        }
    }
}

impl Visitor for Reader<'_> {
    fn bool(&mut self, section: &'static str, key: &'static str, v: &mut bool) {
        match self.get(section, key) {
            None => {}
            Some(Value::Boolean(b)) => *v = *b,
            Some(other) => {
                let ty = other.type_str();
                self.fix(
                    section,
                    key,
                    format!("expected true or false, found {ty}; using default"),
                );
            }
        }
    }

    fn range(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut u32,
        range: RangeInclusive<u32>,
    ) {
        let Some(raw) = self.integer(section, key) else {
            return;
        };
        let clamped = raw.clamp(i64::from(*range.start()), i64::from(*range.end())) as u32;
        if i64::from(clamped) != raw {
            self.fix(
                section,
                key,
                format!("{raw} is out of range; clamped to {clamped}"),
            );
        }
        *v = clamped;
    }

    fn signed(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut i32,
        range: RangeInclusive<i32>,
    ) {
        let Some(raw) = self.integer(section, key) else {
            return;
        };
        let clamped = raw.clamp(i64::from(*range.start()), i64::from(*range.end())) as i32;
        if i64::from(clamped) != raw {
            self.fix(
                section,
                key,
                format!("{raw} is out of range; clamped to {clamped}"),
            );
        }
        *v = clamped;
    }

    fn one_of(&mut self, section: &'static str, key: &'static str, v: &mut u32, allowed: &[u32]) {
        let Some(raw) = self.integer(section, key) else {
            return;
        };
        let nearest = *allowed
            .iter()
            .min_by_key(|a| i64::from(**a).abs_diff(raw))
            .expect("allowed list is never empty");
        if i64::from(nearest) != raw {
            self.fix(
                section,
                key,
                format!("{raw} is not offered; using {nearest}"),
            );
        }
        *v = nearest;
    }

    fn choice<C: Choice>(&mut self, section: &'static str, key: &'static str, v: &mut C) {
        match self.get(section, key) {
            None => {}
            Some(Value::String(s)) => match C::from_str(s) {
                Some(c) => *v = c,
                None => {
                    let s = s.clone();
                    self.fix(
                        section,
                        key,
                        format!("unknown value \"{s}\"; using \"{}\"", v.as_str()),
                    );
                }
            },
            Some(other) => {
                let ty = other.type_str();
                self.fix(
                    section,
                    key,
                    format!("expected text, found {ty}; using default"),
                );
            }
        }
    }

    fn string(&mut self, section: &'static str, key: &'static str, v: &mut String) {
        match self.get(section, key) {
            None => {}
            Some(Value::String(s)) => *v = s.clone(),
            Some(other) => {
                let ty = other.type_str();
                self.fix(section, key, format!("expected text, found {ty}; ignored"));
            }
        }
    }

    fn color(&mut self, section: &'static str, key: &'static str, v: &mut Rgb) {
        let found = match self.get(section, key) {
            None => return,
            Some(Value::String(s)) => s.parse::<Rgb>().map_err(|RgbError| format!("{s:?}")),
            Some(other) => Err(other.type_str().to_owned()),
        };
        match found {
            Ok(c) => *v = c,
            Err(what) => self.fix(
                section,
                key,
                format!("expected a colour like \"#42be65\", found {what}; using default"),
            ),
        }
    }

    fn geometry(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut Option<WindowGeometry>,
    ) {
        let Some(value) = self.get(section, key) else {
            return;
        };
        let parsed = value.as_table().and_then(|t| {
            let int = |k: &str| t.get(k)?.as_integer();
            Some((
                int("x")?,
                int("y")?,
                int("width")?,
                int("height")?,
                t.get("maximized")?.as_bool()?,
            ))
        });
        let Some((x, y, w, h, maximized)) = parsed else {
            self.fix(
                section,
                key,
                "expected { x, y, width, height, maximized }; forgotten",
            );
            return;
        };
        let size = |n: i64| {
            n.clamp(
                i64::from(*WINDOW_SIZE.start()),
                i64::from(*WINDOW_SIZE.end()),
            ) as u32
        };
        let pos = |n: i64| n.clamp(-100_000, 100_000) as i32;
        let g = WindowGeometry {
            x: pos(x),
            y: pos(y),
            width: size(w),
            height: size(h),
            maximized,
        };
        if (
            i64::from(g.x),
            i64::from(g.y),
            i64::from(g.width),
            i64::from(g.height),
        ) != (x, y, w, h)
        {
            self.fix(section, key, "out of range; clamped");
        }
        *v = Some(g);
    }
}

struct Writer {
    table: Table,
}

impl Writer {
    fn put(&mut self, section: &str, key: &str, value: Value) {
        let sec = self
            .table
            .entry(section)
            .or_insert_with(|| Value::Table(Table::new()));
        sec.as_table_mut()
            .expect("sections are tables")
            .insert(key.to_owned(), value);
    }
}

impl Visitor for Writer {
    fn bool(&mut self, section: &'static str, key: &'static str, v: &mut bool) {
        self.put(section, key, Value::Boolean(*v));
    }

    fn range(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut u32,
        _: RangeInclusive<u32>,
    ) {
        self.put(section, key, Value::Integer(i64::from(*v)));
    }

    fn signed(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut i32,
        _: RangeInclusive<i32>,
    ) {
        self.put(section, key, Value::Integer(i64::from(*v)));
    }

    fn one_of(&mut self, section: &'static str, key: &'static str, v: &mut u32, _: &[u32]) {
        self.put(section, key, Value::Integer(i64::from(*v)));
    }

    fn choice<C: Choice>(&mut self, section: &'static str, key: &'static str, v: &mut C) {
        self.put(section, key, Value::String(v.as_str().to_owned()));
    }

    fn string(&mut self, section: &'static str, key: &'static str, v: &mut String) {
        self.put(section, key, Value::String(v.clone()));
    }

    fn color(&mut self, section: &'static str, key: &'static str, v: &mut Rgb) {
        self.put(section, key, Value::String(v.to_string()));
    }

    fn geometry(
        &mut self,
        section: &'static str,
        key: &'static str,
        v: &mut Option<WindowGeometry>,
    ) {
        let Some(g) = v else { return };
        let mut t = Table::new();
        t.insert("x".into(), Value::Integer(g.x.into()));
        t.insert("y".into(), Value::Integer(g.y.into()));
        t.insert("width".into(), Value::Integer(g.width.into()));
        t.insert("height".into(), Value::Integer(g.height.into()));
        t.insert("maximized".into(), Value::Boolean(g.maximized));
        self.put(section, key, Value::Table(t));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_display_takes_over_a_planned_ones_projector() {
        let planned = MonitorPrefs {
            nickname: Some("Hall".into()),
            projector: Some("10.0.0.4".into()),
            ..MonitorPrefs::default()
        };
        let mut real = MonitorPrefs {
            nickname: Some("Mine".into()),
            ..MonitorPrefs::default()
        };
        assert_eq!(real.take_projector(planned.clone()), None);
        assert_eq!(real.nickname.as_deref(), Some("Mine"));
        assert_eq!(real.projector.as_deref(), Some("10.0.0.4"));
        // One with its own keeps that, and says which isn't used.
        real.projector = Some("10.0.0.5".into());
        assert_eq!(real.take_projector(planned), Some("10.0.0.4".into()));
        assert_eq!(real.projector.as_deref(), Some("10.0.0.5"));
    }

    #[test]
    fn buttons_loop_by_number() {
        let mut s = SoundSettings::default();
        assert!(!s.looping(4));
        s.set_looping(4, true);
        s.set_looping(1, true);
        assert_eq!(s.looping, "2, 5");
        assert!(s.looping(4) && s.looping(1) && !s.looping(2));
        s.set_looping(4, false);
        assert_eq!(s.looping, "2");
        // Not buttons: left out.
        s.looping = "0, x, 3, 500".into();
        assert!(s.looping(2) && !s.looping(0));
        // Three ways: Single moves a button off the All list, and back.
        s.set_loop_mode(2, LoopMode::One);
        assert_eq!((s.looping.as_str(), s.looping_one.as_str()), ("", "3"));
        assert_eq!(s.loop_mode(2), LoopMode::One);
        assert!(s.looping(2));
        s.set_loop_mode(2, LoopMode::All);
        assert_eq!((s.looping.as_str(), s.looping_one.as_str()), ("3", ""));
        s.set_loop_mode(2, LoopMode::Off);
        assert_eq!(s.loop_mode(2), LoopMode::Off);
        // The Loop button's turn: a single file has no All.
        assert_eq!(LoopMode::Off.next(true), LoopMode::One);
        assert_eq!(LoopMode::One.next(true), LoopMode::All);
        assert_eq!(LoopMode::All.next(true), LoopMode::Off);
        assert_eq!(LoopMode::One.next(false), LoopMode::Off);
    }

    use super::*;

    fn read(text: &str) -> (Settings, Vec<Fix>) {
        Settings::from_toml(text).expect("valid TOML")
    }

    #[test]
    fn sizes_are_fitted_keeping_their_shape() {
        // A 150″ 16:9 projection screen is taken as it is.
        let screen = (3320.0, 1868.0);
        assert_eq!(fit_size_mm(screen), screen);
        // Past the top: scaled down, same shape.
        let (w, h) = fit_size_mm((20_000.0, 10_000.0));
        assert_eq!(w, 10_000.0);
        assert!((w / h - 2.0).abs() < 1e-9);
        // Under the bottom: scaled up.
        let (w, h) = fit_size_mm((10.0, 20.0));
        assert_eq!(w, 30.0);
        assert!((h / w - 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_gone_file_leaves_its_place_empty() {
        let mut t = TestPatternSettings {
            recent: "a.png|b.png|c.png".into(),
            ..Default::default()
        };
        t.forget("b.png");
        assert_eq!(t.slots(), [Some("a.png"), None, Some("c.png"), None]);
        assert_eq!(t.recent(), ["a.png", "c.png"]);
        assert_eq!(t.recent, "a.png||c.png");
        t.forget("c.png");
        assert_eq!(t.recent, "a.png", "no empty places kept at the end");
    }

    #[test]
    fn find_mouse_trigger_from_v0_1_0_is_kept() {
        for (old, ctrl, shake) in [
            ("double_left_ctrl", FindMouseCtrl::Left, false),
            ("double_right_ctrl", FindMouseCtrl::Right, false),
            ("shake", FindMouseCtrl::Off, true),
        ] {
            let text = format!("schema_version = 1\n[find_mouse]\ntrigger = \"{old}\"\n");
            let (s, fixes) = Settings::from_toml(&text).unwrap();
            assert_eq!(
                (s.find_mouse.double_ctrl, s.find_mouse.shake),
                (ctrl, shake)
            );
            assert!(fixes.is_empty(), "{fixes:?}");
        }
    }

    #[test]
    fn sent_messages_newest_first_once_each() {
        let mut t = TestPatternSettings::default();
        for m in [
            "Q&A",
            "Break | 10 min",
            "Q&A",
            " ",
            "Back at 3",
            "a",
            "b",
            "c",
        ] {
            t.remember_message(m);
        }
        assert_eq!(t.recent_messages(), ["c", "b", "a", "Back at 3", "Q&A"]);
        t.remember_message("two\nlines");
        assert_eq!(t.recent_messages().len(), RECENT_MESSAGES, "not kept");
        // Through the file.
        let s = Settings {
            test_pattern: t.clone(),
            ..Default::default()
        };
        let (back, _) = Settings::from_toml(&s.to_toml()).unwrap();
        assert_eq!(back.test_pattern.recent_messages(), t.recent_messages());
    }

    #[test]
    fn media_places_are_filled_replaced_and_moved() {
        let mut t = TestPatternSettings::default();
        assert_eq!(t.slots(), [None; MEDIA_SLOTS]);
        // Chosen into the place picked; one already in a place stays where it is.
        assert_eq!(t.remember("a.png", 2), 2);
        assert_eq!(t.remember("b.png", 0), 0);
        assert_eq!(t.remember("a.png", 3), 2);
        assert_eq!(t.slots(), [Some("b.png"), None, Some("a.png"), None]);
        // Chosen over a filled place: replaces it.
        assert_eq!(t.remember("c.png", 2), 2);
        assert_eq!(t.slots(), [Some("b.png"), None, Some("c.png"), None]);
        // Put where another is: out of its old place.
        t.put(1, "b.png");
        assert_eq!(t.slots(), [None, Some("b.png"), Some("c.png"), None]);
        // Past the end: the last place.
        t.put(9, "d.png");
        assert_eq!(t.slots()[MEDIA_SLOTS - 1], Some("d.png"));
        // Dragged to the front: the others close up behind it, empty ones too.
        t.move_slot(2, 0);
        assert_eq!(
            t.slots(),
            [Some("c.png"), None, Some("b.png"), Some("d.png")]
        );
        t.move_slot(0, 3);
        assert_eq!(
            t.slots(),
            [None, Some("b.png"), Some("d.png"), Some("c.png")]
        );
        // A place picked follows its media.
        let before = t.slots();
        for (from, to) in [(0, 3), (3, 0), (1, 2), (2, 1)] {
            let mut moved = t.clone();
            moved.move_slot(from, to);
            for (i, was) in before.iter().enumerate() {
                assert_eq!(
                    moved.slots()[moved_slot(i, from, to)],
                    *was,
                    "{i} {from}→{to}"
                );
            }
        }
        t.move_slot(0, 9);
        assert_eq!(
            t.slots(),
            [None, Some("b.png"), Some("d.png"), Some("c.png")]
        );
        // Through the file.
        let s = Settings {
            test_pattern: t.clone(),
            ..Default::default()
        };
        let (back, _) = Settings::from_toml(&s.to_toml()).unwrap();
        assert_eq!(back.test_pattern.slots(), t.slots());
    }

    #[test]
    fn new_media_takes_an_empty_place_and_never_what_plays() {
        let mut t = TestPatternSettings {
            recent: "a.png||c.png".into(),
            ..Default::default()
        };
        assert_eq!(t.place_for_new("n.mp4", "a.png"), Some(1));
        assert_eq!(t.place_for_new("c.png", "a.png"), None, "there already");
        t.recent = "a.png|b.png|c.png|d.png".into();
        assert_eq!(t.place_for_new("n.mp4", "a.png"), Some(3));
        assert_eq!(t.place_for_new("n.mp4", "d.png"), Some(2));
    }

    #[test]
    fn a_list_from_before_places_keeps_its_first_four() {
        let t = TestPatternSettings {
            recent: "f.png|e.png|d.png|c.png|a.png".into(),
            ..Default::default()
        };
        assert_eq!(t.recent(), ["f.png", "e.png", "d.png", "c.png"]);
    }

    #[test]
    fn flip_goes_round() {
        assert_eq!(MediaFlip::None.next(), MediaFlip::Horizontal);
        assert_eq!(MediaFlip::Horizontal.next(), MediaFlip::Vertical);
        assert_eq!(MediaFlip::Vertical.next(), MediaFlip::None);
    }

    #[test]
    fn a_section_reset_leaves_the_others() {
        let mut s = Settings::default();
        s.preview.widget_fps = 15;
        s.find_mouse.shake = false;
        s.window.geometry = Some(WindowGeometry {
            x: 1,
            y: 2,
            width: 800,
            height: 600,
            maximized: false,
        });
        s.window.hide_from_capture = !s.window.hide_from_capture;
        s.window.disconnect_grace_s = 10;
        s.window.check_updates = !s.window.check_updates;
        s.safety.warn_audience_drop = !s.safety.warn_audience_drop;
        s.safety.history_size = 3;
        assert!(s.reset_section(SettingsSection::Preview));
        assert_eq!(s.preview, Settings::default().preview);
        assert!(!s.find_mouse.shake, "Find My Mouse untouched");
        assert!(s.reset_section(SettingsSection::General));
        assert!(!s.reset_section(SettingsSection::About));
        assert_eq!(
            s.window.hide_from_capture,
            Settings::default().window.hide_from_capture
        );
        assert_eq!(
            s.window.disconnect_grace_s,
            Settings::default().window.disconnect_grace_s
        );
        assert_ne!(
            s.window.check_updates,
            Settings::default().window.check_updates,
            "under About, which has no reset"
        );
        assert!(s.window.geometry.is_some(), "the window's place stays");
        assert!(s.reset_section(SettingsSection::Safety));
        assert_eq!(
            s.safety.history_size,
            Settings::default().safety.history_size
        );
        assert_ne!(
            s.safety.warn_audience_drop,
            Settings::default().safety.warn_audience_drop,
            "shown under Show, so Safety's reset leaves it"
        );
        s.test_pattern.video_player = VideoPlayer::Windows;
        s.show.timer_warning_min = 3;
        assert!(s.reset_section(SettingsSection::Show));
        assert_eq!(s.show, ShowSettings::default());
        assert_eq!(s.test_pattern.video_player, VideoPlayer::Auto);
        assert!(!s.reset_section(SettingsSection::Debug));
    }

    #[test]
    fn the_old_shortcuts_section_is_read() {
        let old = "schema_version = 1\n[shortcuts]\ntoggle_widget = \"Ctrl+Shift+W\"\npanic = \"Ctrl+Alt+F9\"\n";
        let (s, fixes) = Settings::from_toml(old).expect("reads");
        assert_eq!(s.shortcuts.text(Action::ToggleWidget), "Ctrl+Shift+Alt+W");
        assert_eq!(s.shortcuts.text(Action::Panic), "Ctrl+Alt+F9");
        assert!(fixes.is_empty(), "{fixes:?}");
        assert!(
            !s.to_toml().contains("[shortcuts]"),
            "saved in seraphim.keys.toml"
        );
    }

    #[test]
    fn the_shortcuts_file_wins_and_is_saved_beside() {
        let dir = std::env::temp_dir().join(format!("seraphim-keys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let conf = dir.join("seraphim.conf.toml");
        fs::write(
            &conf,
            "schema_version = 1\n[shortcuts]\npanic = \"Ctrl+Alt+F9\"\n",
        )
        .unwrap();
        fs::write(
            dir.join(keymap::FILE),
            "[global]\npanic = [\"Ctrl+Alt+F8\"]\n",
        )
        .unwrap();
        let loaded = Settings::load(&conf);
        assert_eq!(loaded.settings.shortcuts.text(Action::Panic), "Ctrl+Alt+F8");
        let mut s = loaded.settings;
        s.shortcuts
            .set(Action::Undo, vec!["Ctrl+Alt+Z".parse().unwrap()]);
        s.save(&conf, true).unwrap();
        let back = Settings::load(&conf).settings;
        assert_eq!(back.shortcuts, s.shortcuts);
        // A broken one is set aside; the keys seraphim.conf.toml had (none now) are used.
        fs::write(dir.join(keymap::FILE), "[global\n").unwrap();
        let loaded = Settings::load(&conf);
        assert_eq!(loaded.settings.shortcuts, Keymap::default());
        assert!(loaded.fixes.iter().any(|f| f.key == keymap::FILE));
        assert!(dir.join("seraphim.keys.toml.bad").exists());
        assert!(loaded.outcome.may_overwrite());
        // One in other letters too, and one that can't be read isn't written over.
        fs::write(dir.join(keymap::FILE), b"# \xE4\n[global]\n").unwrap();
        assert!(Settings::load(&conf).outcome.may_overwrite());
        assert!(!dir.join(keymap::FILE).exists());
        fs::create_dir(dir.join(keymap::FILE)).unwrap();
        let loaded = Settings::load(&conf);
        assert!(loaded.outcome.may_overwrite() && !loaded.may_write_keys);
        loaded.settings.save(&conf, loaded.may_write_keys).unwrap();
        assert!(dir.join(keymap::FILE).is_dir());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_apps_removed_stay_removed() {
        let mut s = Settings::default();
        s.window_actions.apps.remove("chrome.exe");
        let (back, fixes) = Settings::from_toml(&s.to_toml()).expect("reads its own file");
        assert!(fixes.is_empty(), "{fixes:?}");
        assert!(!back.window_actions.apps.contains_key("chrome.exe"));
        assert!(back.window_actions.apps.contains_key("vlc.exe"));
    }

    #[test]
    fn colours_read_as_hex_and_bad_ones_fall_back() {
        assert_eq!("#42BE65".parse::<Rgb>(), Ok(Rgb::PREVIEW_GREEN));
        assert_eq!("ff6b72".parse::<Rgb>(), Ok(Rgb::LIVE_RED));
        assert_eq!(Rgb::CYAN.to_string(), "#33b1ff");
        for bad in [
            "#12345", "#1234567", "#gggggg", "#ééé", "", "+1+2+3", "##123456",
        ] {
            assert!(bad.parse::<Rgb>().is_err(), "{bad}");
        }
        let (s, fixes) = read(
            "schema_version = 1\n[window]\npreview_color = \"#00ff00\"\nlive_color = \"red\"\naccent_custom = 3\n",
        );
        assert_eq!(s.window.preview_color, Rgb([0, 0xff, 0]));
        assert_eq!(s.window.live_color, Rgb::LIVE_RED);
        assert_eq!(s.window.accent_custom, Rgb::CYAN);
        assert_eq!(fixes.len(), 2, "{fixes:?}");
    }

    #[test]
    fn dropped_frame_rates_read_as_adaptive() {
        let (s, fixes) = Settings::from_toml(
            "schema_version = 2\n[ui]\nfps = 10\nfps_adaptive = false\n[preview]\nwidget_fps = 5\nwidget_fps_adaptive = false\n",
        )
        .expect("TOML");
        assert!(fixes.is_empty(), "not a fix to report: {fixes:?}");
        assert!(s.ui.fps_adaptive && s.preview.widget_fps_adaptive);
        assert_eq!(
            (s.ui.fps, s.preview.widget_fps),
            (ADAPTIVE_FPS, ADAPTIVE_FPS)
        );
        // A rate still offered is kept as it was.
        let (s, _) = Settings::from_toml("[ui]\nfps = 15\nfps_adaptive = false\n").expect("TOML");
        assert_eq!((s.ui.fps, s.ui.fps_adaptive), (15, false));
        // Nothing saved: the widget is Adaptive.
        assert!(Settings::default().preview.widget_fps_adaptive);
    }

    #[test]
    fn an_earlier_pre_release_pick_is_kept() {
        use crate::update::BuildKind;
        let (s, _) =
            Settings::from_toml("[window]\nupdate_channel = \"prerelease\"\n").expect("TOML");
        assert!(s.window.update_channel_picked);
        assert_eq!(
            s.window.channel_for(BuildKind::Stable),
            Some(UpdateChannel::PreRelease)
        );
        // Stable saved (the old default): the build decides.
        let (s, _) = Settings::from_toml("[window]\nupdate_channel = \"stable\"\n").expect("TOML");
        assert!(!s.window.update_channel_picked);
        // Saved since, with the key: as saved.
        let (s, _) = Settings::from_toml(
            "[window]\nupdate_channel = \"prerelease\"\nupdate_channel_picked = false\n",
        )
        .expect("TOML");
        assert!(!s.window.update_channel_picked);
    }

    #[test]
    fn the_update_channel_follows_the_build_until_picked() {
        use crate::update::BuildKind;
        let mut w = Settings::default().window;
        assert_eq!(w.channel_for(BuildKind::Development), None, "never checks");
        assert_eq!(
            w.channel_for(BuildKind::PreRelease),
            Some(UpdateChannel::PreRelease)
        );
        assert_eq!(
            w.channel_for(BuildKind::Stable),
            Some(UpdateChannel::Stable)
        );
        w.update_channel = UpdateChannel::Stable;
        w.update_channel_picked = true;
        assert_eq!(
            w.channel_for(BuildKind::PreRelease),
            Some(UpdateChannel::Stable),
            "a pick is kept"
        );
        assert_eq!(w.channel_for(BuildKind::Development), None);
    }

    #[test]
    fn recent_actions_newest_first_once_each() {
        let mut u = Settings::default().ui;
        for a in [
            "Identify Displays",
            "Toggle Inspector",
            "Undo",
            "Identify Displays",
        ] {
            u.remember_action(a);
        }
        assert_eq!(
            u.recent_actions(),
            ["Identify Displays", "Undo", "Toggle Inspector"]
        );
        u.remember_action("Redo");
        assert_eq!(u.recent_actions(), ["Redo", "Identify Displays", "Undo"]);
        u.forget_action("Identify Displays");
        assert_eq!(u.recent_actions(), ["Redo", "Undo"]);
        u.remember_action("two\nlines");
        assert_eq!(u.recent_actions(), ["Redo", "Undo"]);
    }

    #[test]
    fn round_trip_without_fixes() {
        let mut s = Settings::default();
        s.ui.view = View::Tabular;
        s.ui.fps = 60;
        s.ui.fps_adaptive = false;
        s.preview.widget_fps = 15;
        s.preview.widget_fps_adaptive = false;
        s.ui.show_preview = true;
        s.ui.table_inspector = true;
        s.ui.sync_screens = true;
        s.ui.sync_videos = true;
        s.ui.video_preview = false;
        s.ui.recent_actions = "Identify Displays\nBlack Out [ 2 ] WIDE 34".into();
        s.safety.remember_actions = false;
        s.safety.music_kept = 25;
        s.ui.settings_section = SettingsSection::Debug;
        s.window.close_button = CloseButton::Quit;
        s.window.accent = Accent::Custom;
        s.window.accent_custom = Rgb([0x12, 0xab, 0xef]);
        s.window.preview_color = Rgb([0, 0xff, 0]);
        s.window.live_color = Rgb([0xee, 0, 0x10]);
        s.window.on_top_color = Rgb([0x80, 0x20, 0xc0]);
        s.canvas.measure_units = MeasureUnits::Inches;
        s.remote = RemoteSettings {
            at_start: RemoteStart::On,
            port: 8000,
            on: true,
        };
        s.preview.cursor = PreviewCursor::Off;
        s.preview.overlays = PreviewOverlays::Opaque;
        s.preview.toolbar_button = true;
        s.window.hide_from_capture = false;
        s.window.maximize_across = false;
        s.window.widget_transparent = true;
        s.window.windows_follow = false;
        s.window.update_channel = UpdateChannel::PreRelease;
        s.window.update_channel_picked = true;
        s.window_actions.custom = "F9, Ctrl+Alt+P".into();
        s.window_actions.run_on_send = true;
        s.sounds.volume_pct = 40;
        s.sounds.bells_at_zero = true;
        s.sounds.chime_at_warning = true;
        s.sounds.fade_at_zero = true;
        s.sounds.set_looping(3, true);
        s.sounds.set_looping(10, true);
        s.sounds.set_loop_mode(6, LoopMode::One);
        s.window_actions
            .set_preferred("POWERPNT.EXE", "Shift+F5".parse().expect("a keystroke"));
        s.window.geometry = Some(WindowGeometry {
            x: -1200,
            y: 40,
            width: 1176,
            height: 716,
            maximized: false,
        });
        s.find_mouse = FindMouseSettings {
            enabled: false,
            double_ctrl: FindMouseCtrl::Right,
            shake: false,
            shake_distance_px: 1200,
            on_screen: FindMouseScreen::Never,
        };
        s.mouse_edges = MouseEdges::Wrap;
        s.show = ShowSettings {
            timer_warning_min: 3,
            keep_awake: false,
        };
        s.show_usage = true;
        s.last_seen_version = "0.1.0".into();
        s.test_pattern = TestPatternSettings {
            image: "sunset.png".into(),
            fit: ImageFit::Cover,
            fade_ms: 2000,
            recent: "a.png|b.jpg".into(),
            messages: "Back at 3\nQ&A".into(),
            scale_pct: 150,
            video_loop: false,
            video_muted: false,
            video_volume_pct: 160,
            subtitles: crate::subtitles::Subtitles::Track(2),
            video_player: VideoPlayer::Windows,
            offset_x: -120,
            offset_y: 40,
            rotation_deg: 45,
            flip: MediaFlip::Vertical,
            camera_size: "1280x720".into(),
            camera_effects: "portrait_blur, eye_contact".into(),
            sync_offset_ms: -120,
        };
        s.monitors.insert(
            "DEL-A1D2-7F2K3J3".into(),
            MonitorPrefs {
                nickname: Some("Left Dell".into()),
                size_mm: Some((597.0, 336.5)),
                shared_serial: false,
                projector: None,
                projector_muted: false,
            },
        );
        s.monitors.insert(
            "GSM-0001-00001234".into(),
            MonitorPrefs {
                nickname: None,
                size_mm: Some((600.0, 340.0)),
                shared_serial: false,
                projector: None,
                projector_muted: false,
            },
        );
        s.monitors.insert(
            "SEC-0A11-00005005".into(),
            MonitorPrefs {
                projector: Some("192.168.1.40".into()),
                projector_muted: true,
                ..MonitorPrefs::default()
            },
        );
        s.monitors.insert(
            "DEL-0001-01010101".into(),
            MonitorPrefs {
                shared_serial: true,
                ..MonitorPrefs::default()
            },
        );

        let text = s.to_toml();
        let (back, fixes) = read(&text);
        assert_eq!(fixes, vec![]);
        assert_eq!(back, s);
    }

    #[test]
    fn extreme_numbers_snap_without_overflow() {
        for n in ["-9223372036854775808", "-1e300"] {
            let (s, _) = read(&format!("schema_version = 1\n[ui]\nfps = {n}\n"));
            assert_eq!(s.ui.fps, PREVIEW_FPS[0]);
        }
    }

    #[test]
    fn empty_file_gives_defaults() {
        let (s, fixes) = read("");
        assert_eq!(s, Settings::default());
        assert_eq!(fixes.len(), 1, "only the missing schema_version: {fixes:?}");
    }

    #[test]
    fn clamps_and_snaps_numbers() {
        let (s, fixes) = read(
            "schema_version = 1\n[safety]\nrevert_seconds = 3\nhistory_size = 9999\n[ui]\nfps = 24\n[preview]\nwidget_fps = 0\n",
        );
        assert_eq!(s.safety.revert_seconds, 15);
        assert_eq!(s.safety.history_size, 500);
        assert_eq!(s.ui.fps, 30);
        assert_eq!(s.preview.widget_fps, 1);
        assert_eq!(fixes.len(), 4, "{fixes:?}");
        assert!(fixes[0].key == "preview.widget_fps");
    }

    #[test]
    fn bad_types_and_values_fall_back() {
        let (s, fixes) = read(
            "schema_version = 1\n[window]\nclose_button = \"explode\"\nremember_geometry = \"yes\"\n\
             geometry = 5\n[ui]\nview = 3\n[shortcuts]\nidentify = \"Q\"\n",
        );
        let d = Settings::default();
        assert_eq!(s.window.close_button, d.window.close_button);
        assert_eq!(s.window.remember_geometry, d.window.remember_geometry);
        assert_eq!(s.window.geometry, None);
        assert_eq!(s.ui.view, d.ui.view);
        assert_eq!(s.shortcuts, d.shortcuts);
        assert_eq!(fixes.len(), 5, "{fixes:?}");
    }

    #[test]
    fn retired_keys_are_dropped_quietly() {
        let dir = std::env::temp_dir().join(format!("seraphim-retired-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.conf.toml");
        fs::write(
            &path,
            format!("schema_version = {SCHEMA_VERSION}\n[profiles]\nstore_ddc = true\nstore_input = false\n[preview]\npause_when_hidden = false\n[ui]\npatterns_docked = true\n[unknown.ui]\npatterns_docked = false\n"),
        )
        .unwrap();
        let loaded = Settings::load(&path);
        assert!(loaded.fixes.is_empty(), "{:?}", loaded.fixes);
        loaded.settings.save(&path, true).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(
            !saved.contains("store_")
                && !saved.contains("pause_when_hidden")
                && !saved.contains("patterns_docked"),
            "{saved}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_keys_are_kept_in_their_own_section() {
        let (s, fixes) =
            read("schema_version = 1\nstray = 1\n[ui]\nwobble = true\nfps = 30\n[future]\nx = 1\n");
        let keys: Vec<_> = fixes.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, ["future.x", "stray", "ui.wobble"]);
        let saved = s.to_toml();
        assert!(
            saved.contains("[unknown]") && saved.contains("[unknown.ui]"),
            "{saved}"
        );
        assert!(!saved.contains("[future]"), "moved, not left in place");
        // Read back: the same, still kept.
        let (back, again) = read(&saved);
        assert_eq!(back, s);
        assert!(
            again.is_empty(),
            "warned once, kept quietly after: {again:?}"
        );
        // A version that knows `ui.wobble` would find it in [ui] again; a value in [ui]
        // itself wins over the kept one.
        let (s, _) = read("schema_version = 1\n[ui]\nfps = 60\n[unknown.ui]\nfps = 15\n");
        assert_eq!(s.ui.fps, 60);
        let (s, _) = read("schema_version = 1\n[unknown.ui]\nfps = 15\n");
        assert_eq!(s.ui.fps, 15);
        assert!(s.unknown.is_empty(), "known now: not kept");
    }

    #[test]
    fn monitor_prefs_are_checked() {
        let long = "x".repeat(60);
        let (s, fixes) = read(&format!(
            "schema_version = 1\n[displays.A]\nnickname = \"  {long}  \"\n[displays.B]\nwidth_mm = 5\nheight_mm = 300\n\
             [displays.C]\nnickname = \"\"\ncolour = 3\n[displays.D]\nwidth_mm = 600\nheight_mm = 340.5\n"
        ));
        assert_eq!(
            s.monitors["A"].nickname.as_deref().map(str::len),
            Some(NICKNAME_MAX)
        );
        assert!(!s.monitors.contains_key("B"));
        assert!(!s.monitors.contains_key("C"));
        assert_eq!(s.monitors["D"].size_mm, Some((600.0, 340.5)));
        assert_eq!(fixes.len(), 3, "{fixes:?}");
    }

    #[test]
    fn monitor_fixes_never_show_the_serial() {
        let (_, fixes) = read(
            "schema_version = 1\n[displays.\"DEL-A1D2-7F2K3J3\"]\nwidth_mm = 5\n\
             [displays.\"my own name\"]\nnickname = 3\n",
        );
        let text = format!("{fixes:?}");
        assert!(text.contains("DEL-A1D2-<serial>"), "{text}");
        assert!(
            !text.contains("7F2K3J3") && !text.contains("my own name"),
            "{text}"
        );
        assert_eq!(redacted_id("DEL-A1D2-7F2K3J3"), "DEL-A1D2-<serial>");
        assert_eq!(redacted_id("DEL-A1D2"), "<id>");
    }

    #[test]
    fn newer_schema_is_read_leniently() {
        let (s, fixes) = read("schema_version = 7\n[ui]\npinned = true\n");
        assert!(s.ui.pinned);
        assert_eq!(fixes.len(), 1);
    }

    #[test]
    fn load_save_and_corrupt_file() {
        let dir = std::env::temp_dir().join(format!("seraphim-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("seraphim.conf.toml");

        let loaded = Settings::load(&path);
        assert_eq!(loaded.outcome, LoadOutcome::Missing);

        let mut s = Settings::default();
        s.ui.pinned = true;
        s.save(&path, true).unwrap();
        assert!(!path.with_extension("conf.tmp").exists());
        let loaded = Settings::load(&path);
        assert_eq!(loaded.outcome, LoadOutcome::Loaded);
        assert_eq!(loaded.settings, s);

        fs::write(&path, "this is [not toml").unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.settings, Settings::default());
        let LoadOutcome::Corrupt {
            backup: Some(backup),
            ..
        } = loaded.outcome
        else {
            panic!("expected a renamed corrupt file, got {:?}", loaded.outcome);
        };
        assert_eq!(backup, dir.join("nested").join("seraphim.conf.toml.bad"));
        assert!(backup.exists());
        assert!(!path.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn newer_file_is_copied_before_it_can_be_overwritten() {
        let dir = std::env::temp_dir().join(format!("seraphim-newer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.conf.toml");
        let text = "schema_version = 99\n[ui]\npinned = true\n[future]\nx = 1\n";
        fs::write(&path, text).unwrap();

        let loaded = Settings::load(&path);
        assert!(loaded.settings.ui.pinned, "what's understood is read");
        let LoadOutcome::Newer {
            version: 99,
            backup: Some(ref backup),
        } = loaded.outcome
        else {
            panic!(
                "expected a newer file with a copy, got {:?}",
                loaded.outcome
            );
        };
        assert_eq!(backup, &dir.join("seraphim.conf.toml.v99"));
        assert_eq!(fs::read_to_string(backup).unwrap(), text);
        assert!(loaded.outcome.may_overwrite());

        // Saving now replaces the file, but the newer one survives beside it.
        loaded.settings.save(&path, true).unwrap();
        assert_eq!(fs::read_to_string(backup).unwrap(), text);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn non_utf8_file_is_moved_aside_like_bad_toml() {
        let dir = std::env::temp_dir().join(format!("seraphim-ansi-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.conf.toml");
        let bytes = b"schema_version = 1\n[displays.A]\nnickname = \"B\xFCro\"\n";
        fs::write(&path, bytes).unwrap();
        let loaded = Settings::load(&path);
        let LoadOutcome::Corrupt {
            backup: Some(ref backup),
            ..
        } = loaded.outcome
        else {
            panic!("expected a moved file, got {:?}", loaded.outcome);
        };
        assert!(loaded.outcome.may_overwrite());
        assert_eq!(fs::read(backup).unwrap(), bytes);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn earlier_copies_kept_aside_are_never_replaced() {
        let dir = std::env::temp_dir().join(format!("seraphim-aside-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.conf.toml");
        for n in 1..=3 {
            fs::write(&path, format!("broken {n} [")).unwrap();
            Settings::load(&path);
        }
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(read("seraphim.conf.toml.bad"), "broken 1 [");
        assert_eq!(read("seraphim.conf.toml.bad.2"), "broken 2 [");
        assert_eq!(read("seraphim.conf.toml.bad.3"), "broken 3 [");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn may_overwrite_only_what_is_kept_elsewhere() {
        assert!(LoadOutcome::Loaded.may_overwrite());
        assert!(LoadOutcome::Missing.may_overwrite());
        assert!(!LoadOutcome::Unreadable("locked".into()).may_overwrite());
        let corrupt = |backup| LoadOutcome::Corrupt {
            error: String::new(),
            backup,
        };
        assert!(corrupt(Some(PathBuf::from("x.bad"))).may_overwrite());
        assert!(!corrupt(None).may_overwrite());
        assert!(
            !LoadOutcome::Newer {
                version: 2,
                backup: None
            }
            .may_overwrite()
        );
    }

    mod prop {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            /// Any integer for a ranged value loads within range.
            #[test]
            fn ranged_values_always_in_range(n in any::<i64>()) {
                let (s, _) = read(&format!("schema_version = 1\n[safety]\nrevert_seconds = {n}\nhistory_size = {n}\n[ui]\nfps = {n}\n"));
                prop_assert!(REVERT_SECONDS.contains(&s.safety.revert_seconds));
                prop_assert!(HISTORY_SIZE.contains(&s.safety.history_size));
                prop_assert!(PREVIEW_FPS.contains(&s.ui.fps));
            }

            /// Arbitrary text never panics the reader.
            #[test]
            fn never_panics(text in ".{0,200}") {
                let _ = Settings::from_toml(&text);
            }
        }
    }

    #[test]
    fn find_mouse_on_screen_moves_to_always_once() {
        let old = "schema_version = 1\n[find_mouse]\non_screen = \"when_hidden\"\n";
        let (s, _) = Settings::from_toml(old).unwrap();
        assert_eq!(s.find_mouse.on_screen, FindMouseScreen::Always);
        // Chosen again after the move: kept.
        let new = "schema_version = 2\n[find_mouse]\non_screen = \"when_hidden\"\n";
        let (s, _) = Settings::from_toml(new).unwrap();
        assert_eq!(s.find_mouse.on_screen, FindMouseScreen::WhenHidden);
        let never = "schema_version = 1\n[find_mouse]\non_screen = \"never\"\n";
        assert_eq!(
            Settings::from_toml(never).unwrap().0.find_mouse.on_screen,
            FindMouseScreen::Never
        );
    }

    #[test]
    fn camera_size_reads_back() {
        let mut t = TestPatternSettings::default();
        assert_eq!(t.camera_size(), None);
        t.set_camera_size(Some((1920, 1080)));
        assert_eq!(t.camera_size, "1920x1080");
        assert_eq!(t.camera_size(), Some((1920, 1080)));
        t.camera_size = "junk".into();
        assert_eq!(t.camera_size(), None);
        t.set_camera_size(None);
        assert!(t.camera_size.is_empty());
    }
    #[test]
    fn schema_2_shakes_take_the_new_default_once() {
        let old = "schema_version = 2\n[find_mouse]\nshake_distance_px = 1200\n";
        let (s, _) = Settings::from_toml(old).unwrap();
        assert_eq!(s.find_mouse.shake_distance_px, 2400);
        let kept = "schema_version = 2\n[find_mouse]\nshake_distance_px = 3600\n";
        assert_eq!(
            Settings::from_toml(kept)
                .unwrap()
                .0
                .find_mouse
                .shake_distance_px,
            3600
        );
        let now =
            format!("schema_version = {SCHEMA_VERSION}\n[find_mouse]\nshake_distance_px = 1200\n");
        assert_eq!(
            Settings::from_toml(&now)
                .unwrap()
                .0
                .find_mouse
                .shake_distance_px,
            1200
        );
    }

    #[test]
    fn each_view_opens_and_closes_its_own_inspector() {
        let mut ui = Settings::default().ui;
        ui.view = View::Tabular;
        ui.toggle_inspector();
        assert!(ui.inspector_open());
        ui.view = View::Graphical;
        assert!(!ui.inspector_open(), "the canvas's stays closed");
        ui.toggle_inspector();
        ui.view = View::Tabular;
        ui.toggle_inspector();
        assert!(!ui.inspector_open());
        ui.view = View::Graphical;
        assert!(ui.inspector_open(), "the canvas's stays open");
    }
}
