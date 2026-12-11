//! `seraphim.conf`: app settings and remembered toolbar state (PLAN.md §6 "Settings file").
//!
//! - TOML with a `schema_version`, written atomically (temp file + rename) on every change.
//! - Loading is lenient, value by value: out-of-range numbers are clamped to the nearest
//!   bound, unknown enum values and wrong types fall back to the default, unknown keys are
//!   ignored. Every such fix is reported so the app can log it.
//! - A file that doesn't parse at all is renamed to `seraphim.conf.bad` and defaults are used.
//!
//! Every field is described once, in `Settings::visit`; the reader and the writer both
//! walk that description, so they can't drift apart.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write as _};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::shortcut::{Key, Shortcut};

/// Bumped when the lenient reader can't take a change, or a stored value moves on once.
///
/// 2: Find My Mouse's On the Screen goes from When Seraphim Is Hidden to Always.
pub const SCHEMA_VERSION: i64 = 2;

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
        // As their stored names, in other files too (`show.json`).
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
    /// Settings → Preview → When Seraphim Is in the Background.
    BackgroundPreview { KeepRate = "keep_rate", DropTo1Fps = "drop_to_1fps", Pause = "pause" }
    default DropTo1Fps
);
choice!(
    /// Settings → Preview → Preview Quality.
    PreviewQuality { Low = "low", Balanced = "balanced", High = "high" } default Balanced
);
choice!(
    /// Settings → Window & Tray → Close Button.
    CloseButton {
        /// The close slot is the widget button (Carbon `shrink-screen`).
        WidgetMode = "widget_mode",
        /// A real × that quits; the widget button moves left of minimize.
        Quit = "quit",
    }
    default WidgetMode
);
choice!(
    /// Settings → Preview → Pointer in Previews: drawn larger (as big as over a window),
    /// as captured (tiny on a small preview), or not at all.
    PreviewCursor { Larger = "larger", Actual = "actual", Off = "off" } default Larger
);
choice!(
    /// Settings → Preview → Overlays on Previews: a screen's own picture (pattern, clock,
    /// media, mask) see-through on its tile, so the windows behind show, or solid.
    PreviewOverlays { Translucent = "translucent", Opaque = "opaque" } default Translucent
);
choice!(
    /// Settings → Window & Tray → Accent Color: Seraphim's cyan, Windows' own accent, or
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
    /// Inspector tab.
    InspectorTab { Settings = "settings", Specs = "specs" } default Settings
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
    /// Settings → Find My Mouse → Double-Tap Ctrl: which Ctrl, tapped twice, shows the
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
    /// The Settings window section last looked at; reopening Settings returns to it.
    SettingsSection {
        About = "about",
        Preview = "preview",
        Canvas = "canvas",
        Show = "show",
        Safety = "safety",
        Window = "window",
        Profiles = "profiles",
        Shortcuts = "shortcuts",
        FindMouse = "find_mouse",
        Debug = "debug",
    }
    default Preview
);

// ---------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------

/// Preview frame rates offered by the toolbar dropdown.
pub const PREVIEW_FPS: &[u32] = &[1, 5, 10, 15, 30, 60];
/// Frame rates offered for widget mode.
pub const WIDGET_FPS: &[u32] = &[1, 5, 10, 15, 30];
/// Fade times offered (ms): 1 s by default, matching the long press that starts one.
pub const FADE_MS: &[u32] = &[250, 500, 1000, 2000, 3000];
/// Shift+arrow nudge steps offered in Settings → Canvas.
pub const NUDGE_STEPS: &[u32] = &[5, 10, 20, 50, 100];
/// Revert countdown: 15 s minimum (PLAN.md §6).
pub const REVERT_SECONDS: RangeInclusive<u32> = 15..=120;
/// Allowed history sizes (0 keeps none).
pub const HISTORY_SIZE: RangeInclusive<u32> = 0..=500;
/// Allowed snapping distances, screen pixels.
pub const SNAP_THRESHOLD_PX: RangeInclusive<u32> = 2..=32;
/// Find My Mouse shake sensitivity: back-and-forth travel (screen pixels) within about a
/// second. Lower is more sensitive; too low and fast moves set it off.
pub const SHAKE_DISTANCES: &[u32] = &[600, 900, 1200, 1800, 2400, 3600];
/// Smallest and largest remembered window size, in logical pixels.
pub const WINDOW_SIZE: RangeInclusive<u32> = 320..=32768;

/// Everything in `seraphim.conf`.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub preview: PreviewSettings,
    pub canvas: CanvasSettings,
    pub safety: SafetySettings,
    pub window: WindowSettings,
    pub profiles: ProfileSettings,
    pub shortcuts: ShortcutSettings,
    pub find_mouse: FindMouseSettings,
    pub mouse_edges: MouseEdges,
    /// Show Seraphim's own CPU and memory use on the canvas / Tabular audio bar.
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
    /// The waiting music's piece (button 0), kept until it's shuffled; 0 before the
    /// first.
    pub music_seed: u32,
}

/// The highest seed the waiting music keeps (six digits, read out and typed back).
pub const MUSIC_SEED_MAX: u32 = 999_999;

impl SoundSettings {
    /// Whether button `slot` (0-based) loops: plays again from the start when it ends.
    pub fn looping(&self, slot: usize) -> bool {
        self.loop_slots().contains(&slot)
    }

    /// Sets button `slot` (0-based) looping or not.
    pub fn set_looping(&mut self, slot: usize, on: bool) {
        let mut slots = self.loop_slots();
        slots.retain(|s| *s != slot);
        if on {
            slots.push(slot);
        }
        slots.sort_unstable();
        self.looping = slots
            .iter()
            .map(|s| (s + 1).to_string())
            .collect::<Vec<_>>()
            .join(", ");
    }

    /// The looping buttons (0-based); numbers that aren't buttons are left out.
    fn loop_slots(&self) -> Vec<usize> {
        self.looping
            .split(',')
            .filter_map(|n| n.trim().parse::<usize>().ok())
            .filter(|n| (1..=crate::sounds::MAX_SLOTS).contains(n))
            .map(|n| n - 1)
            .collect()
    }
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            volume_pct: 80,
            bells_at_zero: false,
            chime_at_warning: false,
            fade_at_zero: false,
            looping: String::new(),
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
    /// The pictures chosen before, newest first, as in [`Self::image`], joined by `|`
    /// (which paths can't hold). Personal: never in Debug.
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
    /// The picture's offset right from the centre, screen pixels ([`MEDIA_OFFSET`]).
    pub offset_x: i32,
    /// The picture's offset down from the centre, screen pixels ([`MEDIA_OFFSET`]).
    pub offset_y: i32,
    /// The picture turned clockwise, degrees, any angle ([`ROTATION_DEG`]).
    pub rotation_deg: u32,
    /// The size a camera is asked to send, as `1920x1080`; empty for the camera's own.
    pub camera_size: String,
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

/// How many pictures the recent list keeps: the newest shown wide, four more under it.
pub const RECENT_IMAGES: usize = 5;

/// How many sent messages the message field's list keeps.
pub const RECENT_MESSAGES: usize = 5;

impl TestPatternSettings {
    /// The recent pictures, newest first.
    pub fn recent(&self) -> Vec<&str> {
        self.recent.split('|').filter(|s| !s.is_empty()).collect()
    }

    /// Takes `name` out of the recent list (its file is gone).
    pub fn forget(&mut self, name: &str) {
        self.recent = self
            .recent()
            .into_iter()
            .filter(|n| *n != name)
            .collect::<Vec<_>>()
            .join("|");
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

    /// Puts `name` first in the recent list, once, keeping [`RECENT_IMAGES`].
    pub fn remember(&mut self, name: &str) {
        let mut list: Vec<&str> = std::iter::once(name)
            .chain(self.recent().into_iter().filter(|n| *n != name))
            .collect();
        list.truncate(RECENT_IMAGES);
        self.recent = list.join("|");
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
            offset_x: 0,
            offset_y: 0,
            rotation_deg: 0,
            camera_size: String::new(),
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
}

impl MonitorPrefs {
    /// Whether nothing is set (the entry can be dropped).
    pub fn is_empty(&self) -> bool {
        self.nickname.is_none() && self.size_mm.is_none() && !self.shared_serial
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

/// Settings → Preview.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewSettings {
    pub background: BackgroundPreview,
    pub pause_when_hidden: bool,
    pub quality: PreviewQuality,
    /// The pointer on the previews.
    pub cursor: PreviewCursor,
    /// A screen's own picture on its tile: see-through or solid.
    pub overlays: PreviewOverlays,
    pub widget_fps: u32,
}

/// Settings → Canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasSettings {
    pub snap: bool,
    pub guides: bool,
    pub snap_threshold_px: u32,
    pub nudge_shift_px: u32,
}

/// Settings → Safety.
#[derive(Debug, Clone, PartialEq)]
pub struct SafetySettings {
    pub revert_seconds: u32,
    pub confirm_scale: bool,
    pub confirm_disable: bool,
    pub history_size: u32,
    pub clear_history_on_exit: bool,
    /// Ask before a window dropped on a preview lands on an audience screen.
    pub warn_audience_drop: bool,
}

/// Settings → Window & Tray.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSettings {
    pub start_with_windows: bool,
    /// Ask GitHub for new releases (the only network request Seraphim makes).
    pub check_updates: bool,
    pub remember_geometry: bool,
    pub close_button: CloseButton,
    /// The accent color: selection, lit buttons, what's chosen.
    pub accent: Accent,
    /// The accent when [`Accent::Custom`].
    pub accent_custom: Rgb,
    /// What waits in Preview: its switch, picture and outlines.
    pub preview_color: Rgb,
    /// What's Live (on the screen): its switch, picture and outlines.
    pub live_color: Rgb,
    pub geometry: Option<WindowGeometry>,
    /// Hide Seraphim's windows from screenshots and screen recorders too, not only from
    /// its own previews.
    pub hide_from_capture: bool,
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

/// Keys an older Seraphim wrote that no longer mean anything: read without a warning,
/// and gone at the next save.
const RETIRED: &[(&str, &str)] = &[("profiles", "store_ddc"), ("profiles", "store_input")];

/// Settings → Profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSettings {
    pub match_by: MatchBy,
}

/// Settings → Shortcuts: the global shortcuts.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortcutSettings {
    pub toggle_widget: Shortcut,
    pub identify: Shortcut,
    /// Another Find My Mouse trigger.
    pub find_mouse: Shortcut,
    /// The panic eye: black out the audience screens (or all), or bring them back.
    pub panic: Shortcut,
    /// Black out the monitor under the pointer, or bring it back.
    pub blackout_here: Shortcut,
    /// Start or pause the countdown on the pattern window's monitor; empty for none.
    pub clock_start: String,
    /// Reset that countdown; empty for none.
    pub clock_reset: String,
    /// Screen 1 … 5's Timer: brings Seraphim forward with that screen selected and its
    /// Show panel's Timer focused (its keys then work there); empty for none. Unset by
    /// default: Ctrl+Alt is AltGr on many layouts, where a global Ctrl+Alt+digit would
    /// take a character (`{`, `#`, `@`) from every app.
    pub focus_timer: [String; FOCUS_TIMER_SCREENS],
}

/// How many screens have a global shortcut to focus their Timer.
pub const FOCUS_TIMER_SCREENS: usize = 5;

/// The keys of the focus-Timer shortcuts in `seraphim.conf`, screen 1 first.
const FOCUS_TIMER_KEYS: [&str; FOCUS_TIMER_SCREENS] = [
    "focus_timer_1",
    "focus_timer_2",
    "focus_timer_3",
    "focus_timer_4",
    "focus_timer_5",
];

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
            shake_distance_px: 1200,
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
    pub inspector: bool,
    pub inspector_tab: InspectorTab,
    pub settings_section: SettingsSection,
    /// Name of the profile picked in the bottom bar; empty when none.
    pub profile: String,
    /// Pin, in widget mode: the widget stays on top. The full window never does.
    pub pinned: bool,
    /// "Adaptive": previews of screens where nothing changes drop towards 4 fps, and
    /// come back to `fps` at the first change.
    pub fps_adaptive: bool,
    /// The pattern window docked beside the Inspector (otherwise floating, the default).
    pub patterns_docked: bool,
    /// The Show panel's Preview: sections can be set up out of sight and put Live. Off
    /// (the default), every change in the panel goes Live at once.
    pub show_preview: bool,
    /// The Show panel's Media picture plays a video along with the screen (Windows
    /// decodes a second, silent copy of it). On by default.
    pub video_preview: bool,
    pub canvas_units: CanvasUnits,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preview: PreviewSettings {
                background: BackgroundPreview::default(),
                pause_when_hidden: true,
                quality: PreviewQuality::default(),
                cursor: PreviewCursor::default(),
                overlays: PreviewOverlays::default(),
                widget_fps: 10,
            },
            canvas: CanvasSettings {
                snap: true,
                guides: true,
                snap_threshold_px: 8,
                nudge_shift_px: 10,
            },
            safety: SafetySettings {
                revert_seconds: 15,
                confirm_scale: true,
                confirm_disable: true,
                history_size: 50,
                clear_history_on_exit: false,
                warn_audience_drop: false,
            },
            window: WindowSettings {
                start_with_windows: false,
                check_updates: true,
                remember_geometry: true,
                close_button: CloseButton::default(),
                accent: Accent::default(),
                accent_custom: Rgb::CYAN,
                preview_color: Rgb::PREVIEW_GREEN,
                live_color: Rgb::LIVE_RED,
                geometry: None,
                hide_from_capture: false,
            },
            profiles: ProfileSettings {
                match_by: MatchBy::default(),
            },
            shortcuts: ShortcutSettings::default(),
            find_mouse: FindMouseSettings::default(),
            mouse_edges: MouseEdges::default(),
            show_usage: false,
            ui: UiState {
                view: View::default(),
                preview: true,
                interactive: false,
                fps: 30,
                inspector: true,
                inspector_tab: InspectorTab::default(),
                settings_section: SettingsSection::default(),
                profile: String::new(),
                pinned: false,
                fps_adaptive: true,
                patterns_docked: false,
                show_preview: false,
                video_preview: true,
                canvas_units: CanvasUnits::default(),
            },
            last_seen_version: String::new(),
            test_pattern: TestPatternSettings::default(),
            monitors: BTreeMap::new(),
            window_actions: crate::winactions::WindowActions::default(),
            sounds: SoundSettings::default(),
        }
    }
}

/// The global widget-mode shortcut: Ctrl+Alt+W. Ctrl+W (widget mode) and Ctrl+Shift+W
/// (quit) are Seraphim's own keys in its window, and a global shortcut would take them.
const TOGGLE_WIDGET: Shortcut = Shortcut {
    ctrl: true,
    shift: false,
    alt: true,
    win: false,
    key: Key::Letter('W'),
};

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            toggle_widget: TOGGLE_WIDGET,
            identify: Shortcut::ctrl_shift(Key::Letter('I')),
            find_mouse: Shortcut::ctrl_shift(Key::Letter('L')),
            // Ctrl+Alt+Shift: free in browsers and Office (Ctrl+Shift+B is the bookmarks
            // bar, Ctrl+Shift+K a browser console), so pressing them on stage is no risk.
            panic: Shortcut {
                ctrl: true,
                shift: true,
                alt: true,
                win: false,
                key: Key::Letter('B'),
            },
            blackout_here: Shortcut {
                ctrl: true,
                shift: true,
                alt: true,
                win: false,
                key: Key::Letter('K'),
            },
            clock_start: String::new(),
            clock_reset: String::new(),
            focus_timer: Default::default(),
        }
    }
}

impl Settings {
    /// Describes every stored value: its section, key and allowed values.
    fn visit<V: Visitor>(&mut self, v: &mut V) {
        let p = &mut self.preview;
        v.choice("preview", "background", &mut p.background);
        v.bool("preview", "pause_when_hidden", &mut p.pause_when_hidden);
        v.choice("preview", "quality", &mut p.quality);
        v.choice("preview", "cursor", &mut p.cursor);
        v.choice("preview", "overlays", &mut p.overlays);
        v.one_of("preview", "widget_fps", &mut p.widget_fps, WIDGET_FPS);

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
        v.range("safety", "history_size", &mut s.history_size, HISTORY_SIZE);
        v.bool(
            "safety",
            "clear_history_on_exit",
            &mut s.clear_history_on_exit,
        );

        let w = &mut self.window;
        v.bool("window", "start_with_windows", &mut w.start_with_windows);
        v.bool("window", "check_updates", &mut w.check_updates);
        v.bool("window", "remember_geometry", &mut w.remember_geometry);
        v.choice("window", "close_button", &mut w.close_button);
        v.choice("window", "accent", &mut w.accent);
        v.color("window", "accent_custom", &mut w.accent_custom);
        v.color("window", "preview_color", &mut w.preview_color);
        v.color("window", "live_color", &mut w.live_color);
        v.geometry("window", "geometry", &mut w.geometry);
        v.bool("window", "hide_from_capture", &mut w.hide_from_capture);

        let pr = &mut self.profiles;
        v.choice("profiles", "match_by", &mut pr.match_by);

        let k = &mut self.shortcuts;
        v.shortcut("shortcuts", "toggle_widget", &mut k.toggle_widget);
        v.shortcut("shortcuts", "identify", &mut k.identify);
        v.shortcut("shortcuts", "find_mouse", &mut k.find_mouse);
        v.shortcut("shortcuts", "panic", &mut k.panic);
        v.shortcut("shortcuts", "blackout_here", &mut k.blackout_here);
        v.string("shortcuts", "clock_start", &mut k.clock_start);
        v.string("shortcuts", "clock_reset", &mut k.clock_reset);
        for (key, slot) in FOCUS_TIMER_KEYS.iter().zip(k.focus_timer.iter_mut()) {
            v.string("shortcuts", key, slot);
        }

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

        v.bool("debug", "show_usage", &mut self.show_usage);

        let u = &mut self.ui;
        v.choice("ui", "view", &mut u.view);
        v.bool("ui", "preview", &mut u.preview);
        v.bool("ui", "interactive", &mut u.interactive);
        v.one_of("ui", "fps", &mut u.fps, PREVIEW_FPS);
        v.bool("ui", "fps_adaptive", &mut u.fps_adaptive);
        v.bool("ui", "patterns_docked", &mut u.patterns_docked);
        v.bool("ui", "show_preview", &mut u.show_preview);
        v.bool("ui", "video_preview", &mut u.video_preview);
        v.bool("ui", "inspector", &mut u.inspector);
        v.choice("ui", "inspector_tab", &mut u.inspector_tab);
        v.choice("ui", "settings_section", &mut u.settings_section);
        v.string("ui", "profile", &mut u.profile);
        v.bool("ui", "pinned", &mut u.pinned);
        v.choice("ui", "canvas_units", &mut u.canvas_units);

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
    }

    /// Checks rules that span several values. Called after reading.
    fn check_cross_field(&mut self, fixes: &mut Vec<Fix>) {
        // A global shortcut on one of Seraphim's own window keys would take that key.
        // Checked before duplicates: a default put back may clash with another shortcut.
        let defaults = ShortcutSettings::default();
        let k = &mut self.shortcuts;
        for (slot, default) in [
            (&mut k.toggle_widget, defaults.toggle_widget),
            (&mut k.identify, defaults.identify),
            (&mut k.find_mouse, defaults.find_mouse),
            (&mut k.panic, defaults.panic),
            (&mut k.blackout_here, defaults.blackout_here),
        ] {
            if slot.is_in_app() {
                *slot = default;
                fixes.push(Fix::new(
                    "shortcuts",
                    "a global shortcut was one of Seraphim's own keys; reset to its default",
                ));
            }
        }
        // The countdown's and the focus-Timer ones are unset by default: one on an own
        // key is unset again.
        for slot in [&mut k.clock_start, &mut k.clock_reset]
            .into_iter()
            .chain(k.focus_timer.iter_mut())
        {
            if slot.trim().parse::<Shortcut>().is_ok_and(|s| s.is_in_app()) {
                slot.clear();
                fixes.push(Fix::new(
                    "shortcuts",
                    "a countdown shortcut was one of Seraphim's own keys; unset",
                ));
            }
        }
        // One key can't both start and reset the countdown: Reset's is unset.
        let start = k.clock_start.trim().parse::<Shortcut>().ok();
        if start.is_some() && start == k.clock_reset.trim().parse::<Shortcut>().ok() {
            k.clock_reset.clear();
            fixes.push(Fix::new(
                "shortcuts",
                "the countdown's Start / Pause and Reset shortcuts were the same; Reset unset",
            ));
        }
        let k = &self.shortcuts;
        let all = [
            k.toggle_widget,
            k.identify,
            k.find_mouse,
            k.panic,
            k.blackout_here,
        ];
        let has_duplicates = (0..all.len()).any(|i| all[i + 1..].contains(&all[i]));
        if has_duplicates {
            fixes.push(Fix::new(
                "shortcuts",
                "two global shortcuts are the same; all reset to defaults",
            ));
            self.shortcuts = ShortcutSettings::default();
        }
        // A countdown key that's another global shortcut's would fail to register (one
        // of the two silently lost): the countdown's is unset.
        let k = &mut self.shortcuts;
        let globals = [
            k.toggle_widget,
            k.identify,
            k.find_mouse,
            k.panic,
            k.blackout_here,
        ];
        // The optional ones in turn: one already taken (by a global shortcut or an
        // optional one before it) is unset.
        let mut taken: Vec<Shortcut> = globals.to_vec();
        for slot in [&mut k.clock_start, &mut k.clock_reset]
            .into_iter()
            .chain(k.focus_timer.iter_mut())
        {
            let parsed = slot.trim().parse::<Shortcut>().ok();
            if parsed.is_some_and(|s| taken.contains(&s)) {
                slot.clear();
                fixes.push(Fix::new(
                    "shortcuts",
                    "an optional shortcut used keys another shortcut has; unset",
                ));
            } else if let Some(s) = parsed {
                taken.push(s);
            }
        }
    }

    /// Puts what Settings shows in `section` back to its defaults, leaving everything
    /// else (and what isn't shown there, like the window's place). Whether the section
    /// has anything to reset (About and Debug don't).
    pub fn reset_section(&mut self, section: SettingsSection) -> bool {
        let d = Self::default();
        match section {
            SettingsSection::About | SettingsSection::Debug => return false,
            SettingsSection::Window => {
                let geometry = self.window.geometry.take();
                self.window = d.window;
                self.window.geometry = geometry;
            }
            SettingsSection::Preview => self.preview = d.preview,
            SettingsSection::Canvas => {
                self.canvas = d.canvas;
                self.window_actions = d.window_actions;
            }
            SettingsSection::Show => {
                self.test_pattern.fade_ms = d.test_pattern.fade_ms;
                self.safety.warn_audience_drop = d.safety.warn_audience_drop;
                self.ui.video_preview = d.ui.video_preview;
                self.shortcuts.clock_start = d.shortcuts.clock_start;
                self.shortcuts.clock_reset = d.shortcuts.clock_reset;
                self.shortcuts.focus_timer = d.shortcuts.focus_timer;
            }
            SettingsSection::Safety => {
                let warn = self.safety.warn_audience_drop;
                self.safety = d.safety;
                self.safety.warn_audience_drop = warn;
            }
            SettingsSection::Profiles => self.profiles = d.profiles,
            SettingsSection::Shortcuts => {
                let k = &mut self.shortcuts;
                k.toggle_widget = d.shortcuts.toggle_widget;
                k.identify = d.shortcuts.identify;
                k.find_mouse = d.shortcuts.find_mouse;
                k.panic = d.shortcuts.panic;
                k.blackout_here = d.shortcuts.blackout_here;
                // An optional one on a default's keys would clash now: unset it.
                let defaults = [
                    k.toggle_widget,
                    k.identify,
                    k.find_mouse,
                    k.panic,
                    k.blackout_here,
                ];
                for slot in [&mut k.clock_start, &mut k.clock_reset]
                    .into_iter()
                    .chain(k.focus_timer.iter_mut())
                {
                    if slot
                        .trim()
                        .parse::<Shortcut>()
                        .is_ok_and(|s| defaults.contains(&s))
                    {
                        slot.clear();
                    }
                }
            }
            SettingsSection::FindMouse => self.find_mouse = d.find_mouse,
        }
        true
    }

    /// Reads settings from TOML text, fixing what it can. Fails only if the text isn't
    /// TOML at all.
    pub fn from_toml(text: &str) -> Result<(Self, Vec<Fix>), toml::de::Error> {
        let table: Table = text.parse()?;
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
        // Up to v0.2.0 the widget's global shortcut was Ctrl+Shift+W, now the in-app quit.
        if settings.shortcuts.toggle_widget == Shortcut::ctrl_shift(Key::Letter('W')) {
            settings.shortcuts.toggle_widget = TOGGLE_WIDGET;
        }
        let mut fixes = reader.fixes;
        if let Some(v) = table.get("monitors") {
            settings.monitors = read_monitors(v, &mut fixes);
        }
        if let Some(v) = table.get("window_apps") {
            settings.window_actions.apps = read_window_apps(v, &mut fixes);
        }
        for (section, value) in &table {
            if section == "schema_version" || section == "monitors" || section == "window_apps" {
                continue;
            }
            match value {
                Value::Table(t) => {
                    for key in t.keys() {
                        let retired = RETIRED.contains(&(section.as_str(), key.as_str()));
                        if !retired && !reader.seen.contains(&(section.as_str(), key.as_str())) {
                            fixes
                                .push(Fix::new(format!("{section}.{key}"), "unknown key; ignored"));
                        }
                    }
                }
                _ => fixes.push(Fix::new(section.clone(), "unknown key; ignored")),
            }
        }
        settings.check_cross_field(&mut fixes);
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
                .insert("monitors".into(), Value::Table(monitors));
        }
        let body = toml::to_string(&writer.table).expect("settings table always serialises");
        format!("# Seraphim settings. Changes in the app save automatically.\n\n{body}")
    }

    /// Loads `path`. A missing file gives defaults; a file that isn't TOML is renamed to
    /// `<name>.bad` and gives defaults.
    pub fn load(path: &Path) -> Loaded {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Loaded {
                    settings: Settings::default(),
                    fixes: Vec::new(),
                    outcome: LoadOutcome::Missing,
                };
            }
            // Not UTF-8 (e.g. saved by an ANSI editor): as broken as bad TOML.
            Err(e) if e.kind() == io::ErrorKind::InvalidData => return corrupt(path, e),
            Err(e) => {
                return Loaded {
                    settings: Settings::default(),
                    fixes: Vec::new(),
                    outcome: LoadOutcome::Unreadable(e.to_string()),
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
                }
            }
            Err(e) => corrupt(path, e),
        }
    }

    /// Writes `path` atomically: a temp file in the same folder, flushed, then renamed over
    /// the old file. Creates the folder if needed.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, self.to_toml().as_bytes())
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

/// `[monitors."DEL-A1D2-7F2K3J3"]` tables → preferences, fixing what it can.
fn read_monitors(v: &Value, fixes: &mut Vec<Fix>) -> BTreeMap<String, MonitorPrefs> {
    let mut out = BTreeMap::new();
    let Some(t) = v.as_table() else {
        fixes.push(Fix::new("monitors", "expected a table; ignored"));
        return out;
    };
    for (id, entry) in t {
        // Fixes show in Settings → Debug, so they name the monitor without its serial.
        let shown = redacted_id(id);
        let at = |k: &str| format!("monitors.{shown}.{k}");
        let Some(e) = entry.as_table() else {
            fixes.push(Fix::new(
                format!("monitors.{shown}"),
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
    }
}

/// A free name beside `path` for keeping a file aside: `seraphim.conf.bad`, or
/// `seraphim.conf.bad.2`, `.bad.3`, … when earlier ones are still there, so an earlier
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
}

/// How reading `seraphim.conf` went.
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
    fn new(key: impl Into<String>, message: impl Into<String>) -> Self {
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
    fn shortcut(&mut self, section: &'static str, key: &'static str, v: &mut Shortcut);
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

    fn shortcut(&mut self, section: &'static str, key: &'static str, v: &mut Shortcut) {
        match self.get(section, key) {
            None => {}
            Some(Value::String(s)) => match s.parse() {
                Ok(sc) => *v = sc,
                Err(e) => {
                    let s = s.clone();
                    self.fix(section, key, format!("\"{s}\": {e}; using {v}"));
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

    fn shortcut(&mut self, section: &'static str, key: &'static str, v: &mut Shortcut) {
        self.put(section, key, Value::String(v.to_string()));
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
    fn a_recent_picture_is_forgotten() {
        let mut t = TestPatternSettings::default();
        for n in ["a.png", "b.png", "c.png"] {
            t.remember(n);
        }
        t.forget("b.png");
        assert_eq!(t.recent(), ["c.png", "a.png"]);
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
    fn recent_pictures_newest_first_once_each() {
        let mut t = TestPatternSettings::default();
        for n in [
            "a.png", "b.png", "a.png", "c.png", "d.png", "e.png", "f.png",
        ] {
            t.remember(n);
        }
        assert_eq!(t.recent(), ["f.png", "e.png", "d.png", "c.png", "a.png"]);
    }

    #[test]
    fn a_global_shortcut_on_an_in_app_key_resets() {
        let (s, fixes) = read("schema_version = 1\n[shortcuts]\nidentify = \"Ctrl+3\"\n");
        assert_eq!(s.shortcuts.identify, ShortcutSettings::default().identify);
        assert_eq!(fixes.len(), 1);
    }

    #[test]
    fn the_countdowns_two_shortcuts_cant_be_the_same() {
        let text = "schema_version = 1\n[shortcuts]\nclock_start = \"Ctrl+Alt+S\"\nclock_reset = \"ctrl+alt+s\"\n";
        let (s, fixes) = Settings::from_toml(text).unwrap();
        assert_eq!(s.shortcuts.clock_start, "Ctrl+Alt+S");
        assert_eq!(s.shortcuts.clock_reset, "", "Reset's unset");
        assert!(!fixes.is_empty());
    }

    #[test]
    fn a_section_reset_leaves_the_others() {
        let mut s = Settings::default();
        s.preview.widget_fps = 5;
        s.find_mouse.shake = false;
        s.window.geometry = Some(WindowGeometry {
            x: 1,
            y: 2,
            width: 800,
            height: 600,
            maximized: false,
        });
        s.window.check_updates = !s.window.check_updates;
        s.safety.warn_audience_drop = !s.safety.warn_audience_drop;
        s.safety.history_size = 3;
        assert!(s.reset_section(SettingsSection::Preview));
        assert_eq!(s.preview, Settings::default().preview);
        assert!(!s.find_mouse.shake, "Find My Mouse untouched");
        assert!(s.reset_section(SettingsSection::Window));
        assert_eq!(
            s.window.check_updates,
            Settings::default().window.check_updates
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
        assert!(!s.reset_section(SettingsSection::Debug));
    }

    #[test]
    fn a_focus_timer_shortcut_already_taken_is_unset() {
        let text = "schema_version = 1\n[shortcuts]\nclock_start = \"Ctrl+Alt+1\"\nfocus_timer_1 = \"Ctrl+Alt+1\"\nfocus_timer_2 = \"Ctrl+Alt+2\"\nfocus_timer_3 = \"Ctrl+Alt+2\"\n";
        let (s, fixes) = Settings::from_toml(text).unwrap();
        assert_eq!(s.shortcuts.focus_timer[0], "", "the countdown's had it");
        assert_eq!(s.shortcuts.focus_timer[1], "Ctrl+Alt+2");
        assert_eq!(s.shortcuts.focus_timer[2], "", "screen 2's had it");
        assert!(!fixes.is_empty());
    }

    #[test]
    fn a_countdown_shortcut_on_another_global_one_is_unset() {
        // Ctrl+Shift+I is Identify's by default.
        let text = "schema_version = 1\n[shortcuts]\nclock_start = \"Ctrl+Shift+I\"\nclock_reset = \"Ctrl+Alt+R\"\n";
        let (s, fixes) = Settings::from_toml(text).unwrap();
        assert_eq!(s.shortcuts.clock_start, "");
        assert_eq!(s.shortcuts.clock_reset, "Ctrl+Alt+R");
        assert_eq!(fixes.len(), 1, "{fixes:?}");
    }

    #[test]
    fn a_countdown_shortcut_on_an_in_app_key_is_unset() {
        let text = "schema_version = 1\n[shortcuts]\nclock_start = \"Ctrl+Enter\"\nclock_reset = \"Ctrl+Alt+R\"\n";
        let (s, _) = read(text);
        assert_eq!(s.shortcuts.clock_start, "");
        assert_eq!(s.shortcuts.clock_reset, "Ctrl+Alt+R");
    }

    #[test]
    fn an_in_app_key_put_back_never_clashes_with_another_shortcut() {
        // Identify's default is Ctrl+Shift+I; Blackout Here already has it.
        let text = "schema_version = 1\n[shortcuts]\nidentify = \"Ctrl+W\"\nblackout_here = \"Ctrl+Shift+I\"\n";
        let (s, _) = read(text);
        assert_ne!(s.shortcuts.identify, s.shortcuts.blackout_here);
    }

    #[test]
    fn the_old_widget_shortcut_moves_off_the_quit_key() {
        let old = "schema_version = 1\n[shortcuts]\ntoggle_widget = \"Ctrl+Shift+W\"\n";
        let (s, _) = Settings::from_toml(old).expect("reads");
        assert_eq!(s.shortcuts.toggle_widget.to_string(), "Ctrl+Alt+W");
        let mine = "schema_version = 1\n[shortcuts]\ntoggle_widget = \"Ctrl+Alt+F9\"\n";
        let (s, _) = Settings::from_toml(mine).expect("reads");
        assert_eq!(s.shortcuts.toggle_widget.to_string(), "Ctrl+Alt+F9");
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
    fn round_trip_without_fixes() {
        let mut s = Settings::default();
        s.ui.view = View::Tabular;
        s.ui.fps = 60;
        s.ui.fps_adaptive = false;
        s.ui.show_preview = true;
        s.ui.video_preview = false;
        s.ui.settings_section = SettingsSection::Debug;
        s.window.close_button = CloseButton::Quit;
        s.window.accent = Accent::Custom;
        s.window.accent_custom = Rgb([0x12, 0xab, 0xef]);
        s.window.preview_color = Rgb([0, 0xff, 0]);
        s.window.live_color = Rgb([0xee, 0, 0x10]);
        s.preview.cursor = PreviewCursor::Off;
        s.preview.overlays = PreviewOverlays::Opaque;
        s.window.hide_from_capture = true;
        s.window_actions.custom = "F9, Ctrl+Alt+P".into();
        s.window_actions.run_on_send = true;
        s.sounds.volume_pct = 40;
        s.sounds.bells_at_zero = true;
        s.sounds.chime_at_warning = true;
        s.sounds.fade_at_zero = true;
        s.sounds.set_looping(3, true);
        s.sounds.set_looping(10, true);
        s.window_actions
            .set_preferred("POWERPNT.EXE", "Shift+F5".parse().expect("a keystroke"));
        s.window.geometry = Some(WindowGeometry {
            x: -1200,
            y: 40,
            width: 1176,
            height: 716,
            maximized: false,
        });
        s.shortcuts.identify = "Ctrl+Alt+F9".parse().unwrap();
        s.shortcuts.focus_timer[1] = "Ctrl+Alt+2".into();
        s.find_mouse = FindMouseSettings {
            enabled: false,
            double_ctrl: FindMouseCtrl::Right,
            shake: false,
            shake_distance_px: 600,
            on_screen: FindMouseScreen::Never,
        };
        s.mouse_edges = MouseEdges::Wrap;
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
            offset_x: -120,
            offset_y: 40,
            rotation_deg: 45,
            camera_size: "1280x720".into(),
            sync_offset_ms: -120,
        };
        s.monitors.insert(
            "DEL-A1D2-7F2K3J3".into(),
            MonitorPrefs {
                nickname: Some("Left Dell".into()),
                size_mm: Some((597.0, 336.5)),
                shared_serial: false,
            },
        );
        s.monitors.insert(
            "GSM-0001-00001234".into(),
            MonitorPrefs {
                nickname: None,
                size_mm: Some((600.0, 340.0)),
                shared_serial: false,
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
        assert_eq!(s.shortcuts.identify, d.shortcuts.identify);
        assert_eq!(fixes.len(), 5, "{fixes:?}");
    }

    #[test]
    fn retired_keys_are_dropped_quietly() {
        let dir = std::env::temp_dir().join(format!("seraphim-retired-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.conf");
        fs::write(
            &path,
            format!("schema_version = {SCHEMA_VERSION}\n[profiles]\nstore_ddc = true\nstore_input = false\n"),
        )
        .unwrap();
        let loaded = Settings::load(&path);
        assert!(loaded.fixes.is_empty(), "{:?}", loaded.fixes);
        loaded.settings.save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("store_"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_keys_are_reported_and_ignored() {
        let (s, fixes) =
            read("schema_version = 1\nstray = 1\n[ui]\nwobble = true\n[future]\nx = 1\n");
        assert_eq!(s, Settings::default());
        let keys: Vec<_> = fixes.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, ["future.x", "stray", "ui.wobble"]);
    }

    #[test]
    fn monitor_prefs_are_checked() {
        let long = "x".repeat(60);
        let (s, fixes) = read(&format!(
            "schema_version = 1\n[monitors.A]\nnickname = \"  {long}  \"\n[monitors.B]\nwidth_mm = 5\nheight_mm = 300\n\
             [monitors.C]\nnickname = \"\"\ncolour = 3\n[monitors.D]\nwidth_mm = 600\nheight_mm = 340.5\n"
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
            "schema_version = 1\n[monitors.\"DEL-A1D2-7F2K3J3\"]\nwidth_mm = 5\n\
             [monitors.\"my own name\"]\nnickname = 3\n",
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
    fn duplicate_shortcuts_reset() {
        let (s, fixes) = read(
            "schema_version = 1\n[shortcuts]\nidentify = \"Ctrl+Alt+W\"\nfind_mouse = \"Ctrl+K\"\n",
        );
        assert_eq!(s.shortcuts, ShortcutSettings::default());
        assert_eq!(fixes.len(), 1);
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
        let path = dir.join("nested").join("seraphim.conf");

        let loaded = Settings::load(&path);
        assert_eq!(loaded.outcome, LoadOutcome::Missing);

        let mut s = Settings::default();
        s.ui.pinned = true;
        s.save(&path).unwrap();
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
        assert_eq!(backup, dir.join("nested").join("seraphim.conf.bad"));
        assert!(backup.exists());
        assert!(!path.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn newer_file_is_copied_before_it_can_be_overwritten() {
        let dir = std::env::temp_dir().join(format!("seraphim-newer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.conf");
        let text = "schema_version = 3\n[ui]\npinned = true\n[future]\nx = 1\n";
        fs::write(&path, text).unwrap();

        let loaded = Settings::load(&path);
        assert!(loaded.settings.ui.pinned, "what's understood is read");
        let LoadOutcome::Newer {
            version: 3,
            backup: Some(ref backup),
        } = loaded.outcome
        else {
            panic!(
                "expected a newer file with a copy, got {:?}",
                loaded.outcome
            );
        };
        assert_eq!(backup, &dir.join("seraphim.conf.v3"));
        assert_eq!(fs::read_to_string(backup).unwrap(), text);
        assert!(loaded.outcome.may_overwrite());

        // Saving now replaces the file, but the newer one survives beside it.
        loaded.settings.save(&path).unwrap();
        assert_eq!(fs::read_to_string(backup).unwrap(), text);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn non_utf8_file_is_moved_aside_like_bad_toml() {
        let dir = std::env::temp_dir().join(format!("seraphim-ansi-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seraphim.conf");
        let bytes = b"schema_version = 1\n[monitors.A]\nnickname = \"B\xFCro\"\n";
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
        let path = dir.join("seraphim.conf");
        for n in 1..=3 {
            fs::write(&path, format!("broken {n} [")).unwrap();
            Settings::load(&path);
        }
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(read("seraphim.conf.bad"), "broken 1 [");
        assert_eq!(read("seraphim.conf.bad.2"), "broken 2 [");
        assert_eq!(read("seraphim.conf.bad.3"), "broken 3 [");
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
}
