//! Top-level state and command dispatch (docs/architecture.md, "Threads and state").
//!
//! Views never change state directly: they return [`Command`]s, which [`SeraphimApp`]
//! applies after the frame is laid out. Settings are written to disk whenever they change.
//! Display information arrives from the watcher thread over a channel.
//!
//! The state and the frame loop are here; [`SeraphimApp`]'s methods for each topic are in
//! its own file below (`commands` applies a [`Command`]).

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

pub use audio::Transport;
use audio::{SoundLengths, SoundPut};

/// A profiles file read by Import…: where from, and what it held.
type ImportedProfiles = (
    std::path::PathBuf,
    Result<Vec<Profile>, seraphim_core::profiles::ProfileError>,
);

use egui::{Context, Ui, ViewportCommand, WindowLevel};
use seraphim_core::model::{IRect, Monitor, MonitorKey};
use seraphim_core::paths::DataDirs;
use seraphim_core::profiles::{Profile, ProfileStore};
use seraphim_core::settings::{
    BackgroundPreview, CloseButton, InspectorTab, MouseEdges, PreviewQuality, Settings, View,
    WindowGeometry,
};
use seraphim_win::Hwnd;
use seraphim_win::capture::Target;
use seraphim_win::watcher::{Report, Watcher};

use crate::i18n::I18n;
use crate::previews::{self, Previews};
use crate::tray::{Tray, TrayAction};
use crate::{chrome, dialogs, theme, views};

mod apply;
mod audio;
mod commands;
mod control;
mod ddc;
mod downloads;
mod joins;
mod keys;
mod leaving;
mod live;
pub mod marks;
mod masks;
pub mod media;
mod min_size;
mod mouse;
mod outputs;
mod planned;
mod profile;
mod projectors;
pub mod remote;
mod restack;
mod screen_media;
pub mod shares;
mod show;
mod thumbs;
pub mod updater;
pub mod video_sync;
pub mod virtuals;
mod windows;

use audio::NowPlaying;
use control::{
    CONTROL_REPLY_WAIT, ControlRequest, SCREENSHOT_REPLY_WAIT, STARTUP_REPLY_WAIT,
    UPDATE_REPLY_WAIT,
};
use downloads::Downloaded;
use keys::DIGIT_KEYS;
pub(crate) use keys::{press_once, typing_id};
use media::{Imported, PatternImage, RecentThumb, TurnedPicture};
use outputs::Output;
use remote::SAVE_RETRY;
use restack::Overlay;

/// The answers to "Save before quitting?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitChoice {
    /// Save (the active profile, or a new one), then quit.
    Save,
    /// Quit without saving.
    Discard,
    /// Stay.
    Cancel,
}

/// Everything the UI can ask for.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Devices: the show on phones, tablets and TVs.
    Remote(remote::Ask),
    /// The virtual screens: a new one, or one changed or taken out.
    Virtual(virtuals::Edit),
    /// Disconnects a display of the demo's, or connects it again.
    DemoConnect(MonitorKey, bool),
    /// The answer to "Save before quitting?".
    Exit(ExitChoice),
    ToggleView,
    TogglePreview,
    ToggleInteractive,
    /// The widget's frame rate, and whether it adapts (still screens slow down).
    SetWidgetFps(u32, bool),
    /// The toolbar's frame rate, and whether it adapts (still screens slow down).
    SetFps(u32, bool),
    ToggleInspector,
    SetInspectorTab(InspectorTab),
    ToggleUnits,
    TogglePin,
    /// Settings → About's Check for Updates: ask now (with the update check on).
    CheckUpdates,
    /// Settings → Show → Video Player opened: look for mpv again.
    LookForMpv,
    /// The update notice's Update: download, check and stage the newer release.
    DownloadUpdate,
    /// Install and Restart: swap the staged release in and start it.
    InstallUpdate,
    /// Settings → About's Go Back: the version the last update replaced.
    RollbackUpdate,
    /// The action search's (and seraphim-cli's) Update and Restart: check, download,
    /// check that and install it, restarting into it; nothing more when none is newer.
    UpdateAndRestart,
    /// Saves, starts a new copy of Seraphim and quits.
    Restart,
    StartWindowDrag,
    BeginResize(egui::ResizeDirection),
    Minimize,
    ToggleMaximize,
    /// The widget button, its global shortcut, and the widget's own exit button: into
    /// widget mode, or back to the full window.
    WidgetMode,
    ShowWindow,
    Quit,
    Select(MonitorKey),
    /// Nothing selected (Esc on the canvas).
    Deselect,
    Identify,
    /// The panic button held: its screens fade out (or back in).
    FadePanic,
    /// Interactive mode's click on a preview: the pointer to that spot on the desktop.
    MovePointer(i32, i32),
    /// The Show panel's Preview on, or off (every change goes Live at once). Off only
    /// when nothing set is held in Preview.
    SetShowPreview(bool),
    /// Opens a URL or folder with the shell.
    Open(String),
    CopyText(String),
    OpenSettings(bool),
    /// The Devices window; open already, it comes to the front.
    OpenDevices(bool),
    /// Interactive mode: bring a window to the front.
    FocusWindow(isize),
    /// Interactive mode, double-click: the window's app's preferred action (Maximize /
    /// Restore unless chosen otherwise in its menu).
    RunPreferred(isize),
    /// The window menu: something to do to a window.
    Window(isize, seraphim_win::winlist::WindowCommand),
    /// The window menu's check boxes: what a double-click does for this app (by its
    /// program's file name).
    SetPreferred(String, seraphim_core::winactions::Preferred),
    /// The monitor number's Windows menu: minimize, or restore, every window on the
    /// monitor with this desktop rectangle.
    MinimizeAll(IRect),
    RestoreAll(IRect),
    /// Interactive mode: move a window by (dx, dy) desktop pixels.
    MoveWindow {
        hwnd: isize,
        dx: i32,
        dy: i32,
    },
    /// Interactive mode: a window dropped on another monitor goes to `rect` there (its
    /// visible bounds, sized for that monitor). `unasked`: no question before an audience
    /// screen (dropped with Shift held, or the question already answered).
    SendWindow {
        hwnd: isize,
        rect: IRect,
        unasked: bool,
    },
    /// Brings every other monitor's windows to the monitor with this desktop rectangle,
    /// each at its relative place, its size kept (shrunk to fit if need be).
    BringWindowsHere(IRect),
    /// Blacks out a monitor (by GDI name), or shows it again.
    ToggleBlackout(String),
    /// The same, fading over Settings' fade time (a click on the eye).
    FadeBlackout(String),
    /// Every screen but this one (by GDI name) fades to black (`true`), or back.
    BlackoutOthers(String, bool),
    /// Opens Settings at a section (the toolbar's warning sign → Debug).
    OpenSettingsAt(seraphim_core::settings::SettingsSection),
    /// The Settings window edits a copy; this replaces the live settings.
    UpdateSettings(Box<Settings>),
    /// Settings → Reset Defaults: everything except remembered toolbar and window state.
    ResetSettings,
    /// Master volume of the default output, 0.0–1.0 (live).
    SetVolume(f32),
    /// Fades the volume to a level (the volume menu), over Settings' fade time.
    RampVolume(f32),
    SetMute(bool),
    /// Mute fading out over the Fade Time, or unmute fading back in to the level before.
    FadeMute(bool),
    /// Makes this audio endpoint the default output.
    SetOutput(String),
    /// Bottom bar Save: overwrite the active profile with the current setup, or ask for a
    /// name when there's none.
    SaveProfile,
    /// Opens or closes the "Save Profile As" prompt.
    OpenSaveAs(bool),
    SaveProfileAs(String),
    /// Picks a profile in the bottom bar and loads it.
    SelectProfile(String),
    OpenProfiles(bool),
    /// Opens or closes the Ctrl+K action search.
    OpenPalette(bool),
    /// Puts an action first among the action search's recent ones (by its name).
    RememberAction(String),
    /// Takes an action out of the action search's recent ones.
    ForgetAction(String),
    /// The waiting music plays the piece with this seed next (typed in its popup).
    MusicSeed(u64),
    RenameProfile {
        from: String,
        to: String,
    },
    DuplicateProfile(String),
    DeleteProfile(String),
    UpdateProfileFromCurrent(String),
    ImportProfiles,
    /// A picture or video dropped on the Show panel's Media section, for this screen.
    DropMedia(String, std::path::PathBuf),
    ExportProfiles,
    /// Empty clears the nickname.
    SetNickname(MonitorKey, String),
    /// Physical size override in mm (native orientation); `None` goes back to EDID.
    SetPhysicalSize(MonitorKey, Option<(f64, f64)>),
    /// Queues a planned display (Full HD, 24″) right of the others, in the current setup.
    AddPlanned,
    /// Takes the displays that aren't connected out of the named setup.
    RemoveNotConnected(String),
    /// Shows a test pattern on a monitor, or closes it with `None`.
    ShowPattern {
        gdi_name: String,
        pattern: Option<seraphim_core::patterns::Pattern>,
    },
    /// A change to one screen's layers (clock, mask, media), by display name.
    Screen(String, ScreenEdit),
    /// Marks a monitor as one the audience sees, or not.
    ToggleAudience(MonitorKey),
    /// Sets a monitor's brightness (VCP 0x10) or contrast (0x12), percent, over DDC/CI.
    #[cfg(feature = "apply")]
    SetDdc(MonitorKey, u8, u8),
    /// Switches a monitor's input (VCP 0x60) or power mode (0xD6) to a value, over
    /// DDC/CI; asked first when Settings → Safety says so. Only in builds with Apply.
    SetDdcChoice(MonitorKey, u8, u16),
    /// Uses DDC/CI again on a monitor it was turned off for, after the PC went down
    /// while reading it.
    TurnOnDdc(MonitorKey),
    /// Tries a projector's address and PJLink password for a display (an empty one: that
    /// stored), and links them once the projector answers.
    ConnectProjector(MonitorKey, String, seraphim_core::projector::Secret),
    /// Stops trying: the display stays as it was, whatever the projector answers.
    CancelProjector(MonitorKey),
    /// Forgets which projector a display is, and its password.
    ForgetProjector(MonitorKey),
    /// Switches a display's projector on, or to standby (asked first when Settings →
    /// Safety says so). Only in builds with Apply.
    PowerProjector(MonitorKey, seraphim_core::projector::Target),
    /// The current setup switches this display's projector on with it, or not.
    SwitchOnWithSetup(MonitorKey, bool),
    /// The answer to the audience confirmation (go ahead, or not).
    Confirmed(bool),
    /// The panic button: black out the audience screens (or all), or bring them back.
    Panic,
    /// The panic button with Shift: its screens only, the sound left as it is; faded
    /// (`true`) or at once.
    PanicScreens(bool),
    /// The pattern window: open (for a monitor), or closed.
    OpenPatternWindow(Option<MonitorKey>),
    /// The pattern window's pin: keep its monitor, or follow the selection.
    PinPatternWindow(bool),
    /// The pattern window docked beside the Inspector, or floating in its own window.
    DockPatternWindow(bool),
    /// The pointer went to this section of the Show panel, or out of them.
    PointerInSection(Option<seraphim_core::show::Section>),
    /// Picks a picture for the media layer and copies it into `images\`.
    ChoosePatternImage,
    /// Uses a picture from the recent list.
    UseRecentImage(String),
    /// The same for this screen (by display name), whichever the Show panel works on.
    UseRecentOn(String, String),
    /// Sync Settings: every screen set together, matching this one (by display name) now.
    SyncScreens(String, bool),
    /// Shows a camera, or what a device shares, as the media (by its source), or none.
    UseCamera(Option<String>),
    /// Shows a web video (a YouTube link, say) as the media.
    UseLink(String),
    /// Downloads a link (streaming it meanwhile) into the recent media.
    DownloadLink(String),
    /// The size cameras are asked for (`None`: their own).
    SetCameraSize(Option<(u32, u32)>),
    /// The effects the camera puts on its own picture.
    SetCameraEffects(seraphim_core::camera_effects::CameraEffects),
    /// Lists the cameras again (a worker; the Show panel's camera menu reads them).
    ListCameras,
    /// Digits typed over a tile for a countdown (screen, digits), or none.
    Typed(Option<(String, String)>),
    /// Plays or pauses the video on every screen.
    ToggleVideoPause,
    /// A video starts over at its end.
    SetVideoLoop(bool),
    /// A video plays without sound.
    SetVideoMuted(bool),
    /// A video's own volume, percent (0–200).
    SetVideoVolume(u32),
    /// Play in Sync on or off, from this display (by display name).
    SyncVideos(String, bool),
    /// The subtitles over the video.
    SetSubtitles(seraphim_core::subtitles::Subtitles),
    /// Choose a subtitle file for the video.
    ChooseSubtitles,
    /// Lists the subtitle files beside the video again (a worker; the menu reads them).
    ListSubtitles,
    /// Plays soundboard button n (0-based), once.
    PlaySound(usize),
    /// Ctrl+Shift+digit on a soundboard button: a playlist's entry before (a stream, a
    /// single sound: stop).
    SoundBack(usize),
    /// A click (`false`) or double-click on soundboard button n: a playing playlist
    /// stops, or goes to its next entry.
    ClickSound(usize, bool),
    /// Ctrl+Shift+0: fade out whatever the soundboard plays, the waiting music too.
    StopSounds,
    /// Ctrl+0 or button 0: the waiting music plays its piece, or fades out.
    ToggleMusic,
    /// The waiting music plays its piece (if it isn't playing).
    PlayMusic,
    /// Long press or Shift+click on button 0: a new piece, fading across.
    ShuffleMusic,
    /// The waiting music fades out.
    StopMusic,
    /// A soundboard button's Stop: fades it out if it plays.
    StopSound(usize),
    /// A soundboard button's Loop, on or off: it plays again from the start when it ends.
    SetLooping(usize, bool),
    /// A soundboard button's Loop, from its popup: off, its one track, or all of it.
    SetLoopMode(usize, seraphim_core::settings::LoopMode),
    /// A soundboard button's popup: Back, Play/Pause or Next.
    SoundTransport(usize, Transport),
    /// The waiting music's popup: Back, to the piece before.
    MusicBack,
    /// The waiting music's popup: a piece's row clicked (by its place in the list).
    MusicPick(usize),
    /// Choose a sound file for an empty soundboard slot (copied in under its number).
    ChooseSound(usize),
    /// The soundboard's volume, percent.
    SetSoundVolume(u32),
    /// Three Bells when a countdown reaches zero, or not.
    SetBellsAtZero(bool),
    /// Heads Up: the bell when a countdown turns orange, or not.
    SetChimeAtWarning(bool),
    /// A screen fades to black when its countdown reaches zero, or not.
    SetFadeAtZero(bool),
    /// Shows the chosen picture or video in Explorer, selected in its folder.
    RevealMedia,
    /// Stops the video: its screens fade to black, then it's taken off them.
    StopVideo,
    SetImageFit(seraphim_core::settings::ImageFit),
    /// The picture's size, percent of its fit.
    SetImageScale(u32),
    /// Moves the media picture from the centre, screen pixels (right, down).
    SetMediaOffset(i32, i32),
    /// Turns the media picture or video clockwise, degrees (0, 90, 180, 270).
    SetMediaRotation(u32),
    /// Mirror the media: none, left to right, or top to bottom.
    SetMediaFlip(seraphim_core::settings::MediaFlip),
    /// Pick a Media place (an empty one: Choose fills it).
    SelectMediaSlot(usize),
    /// Move a Media place to another, the others closing up (dragged).
    MoveMediaSlot(usize, usize),
    /// Canvas drop: a monitor's new desktop position (already snapped).
    StageMove(MonitorKey, i32, i32),
    /// Arrow keys on the canvas: moves the selected monitor, staying in contact.
    Nudge(i32, i32),
    StagePrimary(MonitorKey),
    StageMode(MonitorKey, seraphim_core::model::Mode),
    StageRotation(MonitorKey, seraphim_core::model::Rotation),
    StageHdr(MonitorKey, bool),
    /// Display scale, percent (one of the monitor's `scale_options`).
    StageScale(MonitorKey, u16),
    /// Mirror onto another monitor, or extend again with `None`.
    StageMirror(MonitorKey, Option<MonitorKey>),
    /// Joins a monitor with another into one screen, or splits it (`None`).
    Join(MonitorKey, Option<MonitorKey>),
    /// A joined pair's overlap (positive, projector edge blending) or gap (negative,
    /// behind monitors' frames), pixels.
    SetOverlap(MonitorKey, i32),
    /// A joined pair's seam line on the screens, on or off.
    SetSeam(MonitorKey, bool),
    /// A joined pair's overlap or gap applied to the desktop too (the shifted copy), on or
    /// off.
    SetDesktopOverlap(MonitorKey, bool),
    /// Whether a blended pair's canvas picture fades at the seam while one of them is off.
    SetSeamFade(MonitorKey, bool),
    /// Removes one staged change (× in the Staged list).
    Unstage(seraphim_core::staging::Change),
    DiscardStaged,
    /// Stages taking a monitor that isn't connected out of the current profile.
    ForgetDisplay(MonitorKey),
    /// Disconnected monitors of the current profile moved on the canvas, by so much
    /// each (one Undo step): moved in the profile on Apply.
    RelocateDisconnected(Vec<(MonitorKey, i32, i32)>),
    /// An anticipated monitor in the current setup, at this rectangle of the staged
    /// desktop (its size the resolution), this big in mm if known: a queued change.
    PlanMonitor {
        rect: seraphim_core::model::IRect,
        size_mm: Option<(f64, f64)>,
    },
    /// A connected monitor (the second) takes over an anticipated one (the first): a
    /// queued change, and the monitor goes where the anticipated one was.
    MatchPlanned(MonitorKey, MonitorKey),
    /// More than one anticipated monitor fits a new one: the choice is put away.
    ClosePlannedChoice,
    /// New settings for a monitor of the current setup that isn't connected (its entry
    /// with them): a queued change, applied when it connects.
    PrepareDisplay(Box<seraphim_core::profiles::ProfileDisplay>),
    OpenStaged(bool),
    /// Apply / Confirm. Only does anything with the `apply` feature.
    Apply,
    OpenHistory(bool),
    /// Undo the last staged edit, or past them the newest applied change (Ctrl+Z).
    Undo,
    /// Redo what Undo undid (Ctrl+Y).
    Redo,
    /// History → Undo: stages the setup from before entry `n` (0 = newest).
    UndoHistory(usize),
    /// Keep the applied setup (countdown dialog).
    #[cfg(feature = "apply")]
    KeepApplied,
    /// Put the previous setup back (countdown dialog, or when it runs out).
    #[cfg(feature = "apply")]
    RevertApplied,
}

/// An applied setup waiting for Keep or Revert.
#[cfg(feature = "apply")]
pub struct Pending {
    snapshot: seraphim_win::apply::Snapshot,
    /// What was applied: staged again if it's reverted, so nothing staged is lost.
    applied: Vec<seraphim_core::staging::MonitorSetup>,
    pub deadline: std::time::Instant,
}

/// How often Seraphim samples its own CPU and memory use.
const USAGE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// Facts from startup, shown in Settings → Debug.
pub struct Startup {
    /// Started by Windows (`--tray`): the window starts hidden, in the tray.
    pub in_tray: bool,
    pub dirs: DataDirs,
    /// How `seraphim.conf.toml` was read.
    pub settings_load: String,
    /// Values fixed while reading it.
    pub settings_fixes: Vec<String>,
    /// False when saving would destroy a file Seraphim couldn't read or keep a copy of
    /// (`LoadOutcome::may_overwrite`): settings then last for this session only.
    pub settings_writable: bool,
    /// The same for `seraphim.keys.toml` (`Loaded::may_write_keys`).
    pub keys_writable: bool,
    /// `--demo`: made-up monitors, nothing read from or done to the system.
    pub demo: Option<crate::demo::DemoRun>,
    /// Marks this as the one running Seraphim (none in demo mode, or if the check failed).
    pub instance: Option<seraphim_win::instance::SingleInstance>,
    /// The window was created see-through (Settings: the widget transparent until
    /// hovered, as it was at start): only then can the widget's background clear.
    pub transparent: bool,
}

/// What the display watcher last said.
pub enum Displays {
    /// Before the first report.
    Reading,
    Ready(Vec<Monitor>),
    Failed(String),
}

pub struct SeraphimApp {
    pub settings: Settings,
    /// What's on disk, to notice changes.
    saved: Settings,
    settings_path: PathBuf,
    pub startup: Startup,
    pub i18n: I18n,
    tray: Option<Tray>,
    pub settings_open: bool,
    pub devices_open: bool,
    /// Last known window placement, written to settings on exit only (not while dragging).
    live_geometry: Option<WindowGeometry>,
    pub maximized: bool,
    /// The window's smallest size last set (`keep_min_size`); `None` sets it afresh.
    min_size: Option<egui::Vec2>,
    /// The size asked for on leaving the widget, until `keep_min_size` has counted with it.
    returning_to: Option<egui::Vec2>,
    hidden: bool,
    /// In widget mode: the full window's place to go back to.
    pub widget: Option<WidgetRestore>,
    /// The widget's last size (points), for next time in this session.
    widget_size: egui::Vec2,
    /// The widget's window until it takes the size asked for on entering it: before that
    /// it reports the full window's.
    widget_resizing: Option<seraphim_core::resizing::Resizing>,
    /// Where the widget's window was when it was left (its top-left corner, outer), so
    /// it comes back there; none before the first time.
    widget_pos: Option<egui::Pos2>,
    /// Connected monitors already tried against the current setup's anticipated ones
    /// (matched, asked about, or fitting none), so each is tried once while connected.
    planned_seen: Vec<MonitorKey>,
    /// The displays planned in this run, to clean up after on exit.
    planned_now: Vec<MonitorKey>,
    /// Connected monitors whose settings saved while they weren't connected were staged,
    /// so it happens once while connected (even if the setup can't be saved after).
    prepared_seen: Vec<MonitorKey>,
    /// A new monitor more than one anticipated one fits: (it, those it fits), asked.
    pub planned_choice: Option<(MonitorKey, Vec<MonitorKey>)>,
    /// Whether the widget's border and shadow are shown now (`None`: not set yet).
    widget_framed: Option<bool>,
    /// Frames drawn see-through since the pointer left the widget, its frame still there.
    widget_cleared: u32,
    pub profiles: Vec<Profile>,
    profile_store: ProfileStore,
    /// When `seraphim.conf.toml` was last written.
    last_save: Option<std::time::Instant>,
    /// The last save of the settings failed: tried again after [`SAVE_RETRY`].
    save_failed: bool,
    /// Each screen's output window (pattern, or clock over media), by display name; open
    /// while the screen's layers take the screen (see `Screen::takes_input`).
    outputs: std::collections::HashMap<String, Output>,
    /// Each screen's mask bars (click-through black windows), by display name.
    masks: std::collections::HashMap<String, Vec<seraphim_win::overlay::Blackout>>,
    pattern_tx: std::sync::mpsc::Sender<seraphim_win::pattern::PatternEvent>,
    pattern_rx: Receiver<seraphim_win::pattern::PatternEvent>,
    /// Requests from `seraphim-cli`, with where to send each answer.
    control_rx: Option<Receiver<ControlRequest>>,
    /// Set once requests are answered (after the first reading of the monitors): until
    /// then the pipe waits longer for an answer ([`STARTUP_REPLY_WAIT`]).
    control_ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The media's picture, decoded.
    pub pattern_image: Option<PatternImage>,
    /// By screen id: the media a screen shows while its Media waits in Next
    /// ([`Self::keep_on_air_media`]).
    pub on_air_media: std::collections::HashMap<String, media::OnAirMedia>,
    /// The media of the screens other than the one the Show panel works on, by screen:
    /// that one's ([`Self::media_of`]) is in Settings, `pattern_image` and `pattern_video`.
    screen_media: std::collections::HashMap<String, screen_media::ScreenMedia>,
    /// The screen whose media the Show panel's fields are.
    media_of: Option<String>,
    pattern_image_tried: bool,
    /// The media when it's a video: its file name in `images\`.
    pub pattern_video: Option<String>,
    /// The video read along with its screen for the Show panel's Media picture
    /// (Settings → Show → Play Videos and Cameras in the Show Panel), and its newest frame.
    live_video: Option<crate::media::LiveVideo>,
    pub live_video_tex: Option<egui::TextureHandle>,
    /// When a live picture that ended (its camera taken by the player, say) starts again.
    live_retry: Option<std::time::Instant>,
    /// Keep the chosen effects on the cameras in use, one each.
    camera_effects: Vec<seraphim_win::camera_effects::Keeper>,
    /// The screen's position as last seen, and when: the picture runs on from it
    /// between the player's reports.
    live_seen: Option<(f64, std::time::Instant)>,
    /// A video waiting in Preview, which no screen plays: when the panel's copy of it
    /// started, the clock it plays by.
    preview_started: Option<(String, std::time::Instant)>,
    /// Whether videos play with mpv: it's found and Settings → Show → Video Player allows
    /// it. Links play only with mpv; cameras with Windows' player too (at their own size).
    pub mpv: bool,
    /// Where mpv was found: looked for at startup, then on a worker when it may have
    /// changed ([`Self::look_for_mpv`]'s callers). Personal: never in Debug.
    pub mpv_found: Option<PathBuf>,
    /// When to look for mpv again: a moment after Settings opens.
    mpv_look_at: Option<std::time::Instant>,
    /// Settings was open last frame (opening it schedules a look for mpv).
    mpv_settings_seen: bool,
    /// A look for mpv (and yt-dlp beside it) running on a worker.
    mpv_look: Option<std::sync::mpsc::Receiver<(Option<PathBuf>, Option<PathBuf>)>>,
    /// Whether yt-dlp is installed (looked for at startup): web links need it.
    pub ytdlp: bool,
    /// Where yt-dlp is, to download links with.
    ytdlp_exe: Option<PathBuf>,
    /// Links being downloaded into `images\` (each on a worker of its own).
    pub downloading: Vec<String>,
    /// Downloads that finished: the link, and its file or why there's none.
    downloads_tx: std::sync::mpsc::Sender<Downloaded>,
    downloads_rx: Receiver<Downloaded>,
    /// The media picture being turned on a worker: its name, the turn, and the turned
    /// pixels and size.
    turning: Option<Receiver<TurnedPicture>>,
    /// The cameras Windows has, once listed (a worker lists them when asked).
    pub cameras: std::sync::Arc<std::sync::Mutex<Option<Vec<seraphim_win::media::Camera>>>>,
    /// The video is paused (on every screen that shows it).
    pub video_paused: bool,
    /// "This video can't play" has been said for the current video.
    video_fail_told: bool,
    /// Pictures and videos chosen or dropped, to use on the next frame.
    imports_tx: std::sync::mpsc::Sender<Imported>,
    imports_rx: Receiver<Imported>,
    /// What an open file dialog chose (it runs on a worker, so Seraphim stays usable).
    picked_tx: std::sync::mpsc::Sender<media::Picked>,
    picked_rx: Receiver<media::Picked>,
    /// The title of the file dialog that's open, if one is (another waits until it
    /// closes), and whether it has been brought forward yet.
    picking: Option<(String, bool)>,
    hotkeys: Option<crate::hotkeys::Hotkeys>,
    /// Find My Mouse hooks, running with `find_mouse_cfg` (None: off, demo, or failed).
    find_mouse: Option<seraphim_win::findmouse::FindMouse>,
    find_mouse_cfg: Option<seraphim_core::settings::FindMouseSettings>,
    /// The Find My Mouse ring on the tile previews, while it's up.
    pub mouse_ring: Option<seraphim_core::findmouse::Ring>,
    pub profiles_open: bool,
    /// The Ctrl+K action search is open.
    pub palette_open: bool,
    pub save_as_open: bool,
    /// "Save before quitting?" is showing.
    pub exit_prompt: bool,
    /// Quitting was confirmed (or nothing needed saving): the next close goes through.
    quit_confirmed: bool,
    /// Quit once the Save As dialog saves (Save in the exit prompt with no profile).
    quit_after_save: bool,
    /// What the canvas and inspector edit; diffed against the monitors for Apply.
    pub staging: seraphim_core::staging::Staging,
    /// A reverted Apply's setup, staged again after the next display reading.
    restage: Option<Vec<seraphim_core::staging::MonitorSetup>>,
    /// Disconnected displays keeping their place, and the log of comings and goings.
    pub grace: seraphim_core::grace::Grace,
    /// Windows leaving a disconnected display, and returning with it.
    leaving: leaving::Leaving,
    /// Staged edits a disconnect dropped, staged again if the display is back by then.
    lost_edits: Vec<(std::time::Instant, seraphim_core::staging::LostEdits)>,
    /// Monitors joined into one screen (Seraphim's own, saved in profiles): in effect at
    /// once, and while both are connected and touch ([`seraphim_core::join::span`]).
    pub joins: Vec<seraphim_core::join::Join>,
    /// Windows "maximized" across a joined pair, with where each was before (Restore
    /// puts it back).
    spanned: std::collections::HashMap<isize, IRect>,
    /// Seam lines on the screens of joined pairs that show them (one per screen, two
    /// with an overlap), with each screen's display name.
    seams: Vec<(String, seraphim_win::overlay::SeamLine)>,
    /// Overlapped desktops: the shifted copy on the following screen of each joined pair
    /// with an overlap that asks for one.
    overlapped: Vec<(
        seraphim_win::overlap::OverlapSpec,
        seraphim_win::overlap::OverlapDesktop,
    )>,
    /// Apps' own maximize taken across joined pairs, with the pairs it watches; `None` with
    /// the setting off, nothing joined, or in demo mode.
    maximize_across: Option<(
        Vec<seraphim_core::join::MaximizeArea>,
        seraphim_win::maximize::MaximizeAcross,
    )>,
    /// The windows the last one took across, for the next: a pair may be gone for a while.
    maximize_left: Vec<isize>,
    /// The setting [`Self::refresh_maximize_across`] last worked from.
    maximize_across_set: bool,
    pub staged_open: bool,
    /// Blackouts fading on or off by GDI name: when the fade started, how long it takes,
    /// and whether it's to black. FTB shows it running.
    black_fades: std::collections::HashMap<String, (std::time::Instant, u32, bool)>,
    /// Blacked-out monitors by GDI name; `None` in demo mode (no real overlay).
    pub blackouts: std::collections::HashMap<String, Option<seraphim_win::overlay::Blackout>>,
    /// Blackouts and mask bars fading out (with their monitor's GDI name and the layer
    /// they stay in while they fade), closed once their fade is over. Until then Seraphim
    /// stays above them, or it would flash black.
    fading_out: Vec<(
        std::time::Instant,
        String,
        seraphim_win::overlay::Blackout,
        Overlay,
    )>,
    /// The foreground window last frame. When it changes the taskbar may have raised
    /// itself over the overlays, so they're put back on top.
    last_foreground: Option<seraphim_win::Hwnd>,
    /// When the overlays were last put back in order by the once-a-second check.
    last_restack: Option<std::time::Instant>,
    /// When the pinned widget last checked nothing was put over it.
    pinned_checked: Option<std::time::Instant>,
    /// A window that was just maximized or sent a full-screen key on Seraphim's screen,
    /// kept behind Seraphim until then ([`Self::keep_behind_tick`]).
    keep_behind: Option<(isize, std::time::Instant)>,
    /// Task Manager is open: blackouts are hidden and can't be added (PLAN.md §1).
    pub task_manager: bool,
    task_manager_checked: Option<std::time::Instant>,
    /// Update check answers (`None` while it's off).
    update_rx: Option<seraphim_win::update::UpdateCheck>,
    /// The channel the running check asks for: a change starts it again.
    update_channel: seraphim_core::settings::UpdateChannel,
    /// A newer release than this build, if one was found.
    pub update: Option<seraphim_core::update::Release>,
    /// How the last check went, for Settings → Debug.
    pub update_status: String,
    /// The updater: downloading, staged, refused, or handing over.
    pub updater: updater::Updater,
    /// This copy handed over to an update (or a rollback): quitting writes nothing more.
    handed_over: bool,
    /// Update and Restart asked: carried on from the check to the download and install.
    update_then_restart: bool,
    /// seraphim-cli's `update check` and `update`, answered when the check is.
    update_waiters: Vec<control::UpdateWaiter>,
    /// seraphim-cli's `restart`: done on the next frame, once its answer has gone.
    restart_asked: bool,
    /// seraphim-cli's `quit`: done on the next frame, once its answer has gone.
    quit_asked: bool,
    /// The first frame confirmed a swap that started this copy, if one was waiting.
    update_confirmed: bool,
    /// The version this copy was just updated to (it confirmed the swap).
    pub updated_to: Option<String>,
    /// The version Go Back returns to, if the last update's files are kept.
    pub previous_version: Option<String>,
    /// Other apps' windows, topmost first, for Interactive mode (refreshed while it's on).
    pub windows: Vec<seraphim_win::winlist::TopWindow>,
    /// Demo mode: a made-up window moved, so the drawn desktops need drawing again.
    demo_redraw: bool,
    /// Demo mode: which picture of its film the video player shows.
    pub demo_film: usize,
    windows_at: Option<std::time::Instant>,
    /// `--demo --screenshots`: the walk through the views.
    pub shots: Option<crate::demo::Shots>,
    /// The screenshot walk: what the Show panel opens or scrolls to for its picture.
    pub demo_focus: Option<crate::demo::Focus>,
    /// The Show panel's section with the focus.
    pub focus: seraphim_core::focus::Focus,
    #[cfg(feature = "apply")]
    pub pending: Option<Pending>,
    /// Applied changes kept for Undo (Settings → History), in `seraphim.history.toml`.
    pub history: seraphim_core::history::History,
    /// What each screen shows and which ones the audience sees (`seraphim.show.toml`).
    pub show: seraphim_core::show::Show,
    /// What's on disk, to save when `show` changes.
    show_saved: seraphim_core::show::Show,
    /// When `seraphim.show.toml` was last written.
    show_last_save: Option<std::time::Instant>,
    show_save_failed: bool,
    /// The saved show has been put back on the screens (once, after the first reading).
    show_restored: bool,
    /// `seraphim.show.toml` may be written (false when one is there that couldn't be read).
    show_writable: bool,
    /// Watches `seraphim.show.toml` and `seraphim.conf.toml`: one deleted while Seraphim runs resets
    /// to defaults ([`Self::files_gone`]). None in the demo, or when it couldn't start.
    file_watch: Option<seraphim_core::filewatch::FileWatch>,
    /// Displays changed: each screen's output window and mask bars are put back over
    /// its new area.
    relayer: bool,
    /// How many applied changes Ctrl+Z has stepped back through past the staged edits
    /// (each further Undo goes one older); any other edit starts over.
    undo_into_history: usize,
    /// The pattern window, while it's open.
    pub pattern_window: Option<PatternWindowState>,
    /// Demo mode: each maximized made-up window's place before, to restore it to.
    demo_restore: std::collections::HashMap<isize, IRect>,
    /// The recent pictures were checked for files gone since the pattern window opened.
    recent_checked: bool,
    /// The Media place picked (from 0): what Choose fills or replaces.
    pub media_slot: usize,
    /// The recent pictures' files found gone, from the worker that looked.
    recent_gone: Option<Receiver<Vec<String>>>,
    /// The second the countdowns were last checked for their warning and zero.
    bells_checked: Option<i64>,
    /// What the soundboard's player was last told: a sound is likely soon.
    sound_expected: bool,
    /// A running countdown has a bell to come (checked once a second).
    bells_ahead: bool,
    /// Windows is asked not to sleep (Keep Awake While Live).
    awake: bool,
    /// A Stop under way: when its fade to black ends, and the screens to take the media
    /// off.
    video_stopping: Option<(std::time::Instant, Vec<String>)>,
    /// The videos played in sync ([`Self::sync_videos`]).
    video_sync: video_sync::VideoSync,
    /// The subtitle files beside a video, by the video's name in the recent list
    /// ([`Command::ListSubtitles`]). Personal: never in logs.
    pub beside: Option<(String, Vec<String>)>,
    /// The screens Stop faded to black: playing again lifts their black
    /// ([`Self::resume_after_stop`]).
    stop_blackouts: Vec<String>,
    /// Seraphim was last put above its overlays (its window on a covered screen).
    above_overlays: bool,
    /// Whether `restack` set the window topmost directly (Win32), so it clears it again.
    topmost_set: bool,
    /// Identify's numbers on the screens, while on (dropping it takes them down).
    identify: Option<seraphim_win::overlay::Identify>,
    /// Identify on in demo mode: the canvas tiles show it.
    pub identify_demo: bool,
    /// The soundboard's player (none in demo mode, which leaves the real speakers alone).
    sounds: Option<seraphim_win::sound::Sounds>,
    /// Each playlist button's entry, playing or last played, with the file it was in (a
    /// new file starts again at its first).
    sound_at: std::collections::HashMap<usize, (String, usize)>,
    /// What the soundboard plays now, to go on with its playlist when it ends.
    sound_now: Option<NowPlaying>,
    /// A problem a button had, shown on it: a playlist that can't be read, a stream that
    /// stopped, a sound that couldn't play. Cleared when it plays again.
    pub sound_notes: std::collections::HashMap<usize, String>,
    /// Soundboard buttons whose sound is being copied in ([`Self::put_sound`]).
    pub sounds_copying: std::collections::HashSet<usize>,
    sound_puts_tx: std::sync::mpsc::Sender<SoundPut>,
    sound_puts_rx: Receiver<SoundPut>,
    /// The user's sound files' lengths, by path, read off the UI thread; none for one
    /// that can't be read ([`Self::sound_length`]).
    sound_lengths: std::collections::HashMap<String, Option<std::time::Duration>>,
    /// Paths whose lengths are being read.
    sound_lengths_asked: std::collections::HashSet<String>,
    /// The sounds' revision the lengths were last looked at for
    /// ([`crate::folders::Folders::sounds_revision`]).
    sound_lengths_for: Option<u64>,
    sound_lengths_tx: std::sync::mpsc::Sender<SoundLengths>,
    sound_lengths_rx: Receiver<SoundLengths>,
    /// Whether sounds play at all (not while the demo walks the views for screenshots).
    plays_sounds: bool,
    /// The waiting music (button 0), while it plays.
    music: Option<seraphim_win::music_stream::MusicStream>,
    /// The piece before, while it fades out under the next (or into silence).
    music_leaving: Option<seraphim_win::music_stream::MusicStream>,
    /// Button 0's pieces: the ones played, the one playing (its seed, shown in Settings
    /// → Debug and the button's tip) and the ones picked ahead, so what shows as next is
    /// what plays.
    pub music_pieces: seraphim_core::music::queue::Pieces,
    /// Why the music last couldn't play, on its button; cleared when it plays.
    pub music_note: Option<String>,
    /// The main window's title as last set: the app's name, with the longest overtime
    /// first while there is one.
    main_title: String,
    /// Profiles being read by Import… ([`Self::import_profiles`]).
    profile_import: Option<Receiver<ImportedProfiles>>,
    /// Why the chosen media can't be shown (its contents aren't what its name says, or it
    /// can't be read), for the Show panel; `None` when it shows.
    pub media_note: Option<String>,
    /// The `sounds\` and `patterns\` folders beside the app, and what's in them.
    pub folders: crate::folders::Folders,
    /// Small previews of the recent pictures, by file name (`None`: couldn't be read).
    /// Each recent file's preview and its size in pixels (`None`: it can't be read).
    recent_thumbs: std::collections::HashMap<String, Option<RecentThumb>>,
    /// Digits typed over a tile for a countdown: which screen, and the digits so far.
    typed: Option<(String, String)>,
    /// Previews being made.
    thumbs_asked: std::collections::HashSet<String>,
    /// Decoding off the UI thread.
    media_workers: crate::media::Workers,
    /// A question about an audience screen waiting for its answer.
    pub confirm: Option<Confirm>,
    pub history_open: bool,
    /// The profile whose settings are staged, for the History description.
    staged_profile: Option<String>,
    /// The show on phones, tablets and TVs.
    pub remote: remote::Remote,
    /// Why the last Apply failed, shown in the Staged list.
    #[cfg(feature = "apply")]
    pub apply_error: Option<String>,
    pub displays: Displays,
    pub selected: Option<MonitorKey>,
    /// Kept alive for its thread; dropped on exit.
    _watcher: Option<Watcher>,
    reports: Receiver<Report>,
    hwnd: Option<Hwnd>,
    /// Whether the window had focus last frame, to restack the overlays when it gains it.
    was_focused: bool,
    /// When Esc was last pressed, for Esc twice (widget ↔ full window).
    last_escape: Option<std::time::Instant>,
    /// The capture exclusion last set on the window (Settings → Application).
    capture_excluded: Option<bool>,
    /// Windows' text size, percent, as last read.
    pub(crate) text_scale: u32,
    /// The UI's zoom last set for it.
    text_zoom: f32,
    /// The accent the style was last built with.
    accent_applied: Option<(
        seraphim_core::settings::Accent,
        [seraphim_core::settings::Rgb; 4],
    )>,
    /// Output windows fading out before they close: when they're done, and their screen.
    closing_outputs: Vec<(std::time::Instant, String, Output)>,
    /// A mute fading out: when the sound reaches nothing, and the level to keep for
    /// unmuting (`fade_mute`).
    mute_after: Option<(std::time::Instant, f32)>,
    /// The panic button muted the sound (it wasn't muted before): bringing the screens back
    /// unmutes it.
    panic_muted: bool,
    /// The level an unmute fades back to.
    unmute_to: Option<f32>,
    /// Set while the mute fade itself changes the sound (so that isn't taken as the user
    /// changing it, which would cancel the fade).
    mute_fading_step: bool,
    /// The volume fading: until when, and the level it's going to.
    ramping: Option<(std::time::Instant, f32)>,
    /// Started in the tray (`--tray`): the window is hidden once eframe has shown it
    /// after the first frame.
    hide_after_first_frame: bool,
    /// The Show panel is still to open at start, with the first monitors read (once:
    /// a reading after a failed one doesn't reopen a panel the user closed).
    show_at_start: bool,
    /// Seraphim's main window in desktop pixels, for the marker in previews.
    pub self_rect: Option<IRect>,
    /// The floating Show panel's window in desktop pixels, outlined in previews too.
    pub panel_rect: Option<IRect>,
    /// The windows besides Seraphim's own (the floating Show panel, Settings, Devices, the
    /// widget's menus), and
    /// whether each is hidden from capture, as last set.
    windows_capture: Vec<(isize, bool)>,
    /// The pointer is over the widget (its background shows then, see-through or not).
    widget_hovered: bool,
    pub previews: Previews,
    audio: Option<seraphim_win::audio::Audio>,
    /// DDC/CI reader (read-only until M4).
    ddc: Option<seraphim_win::ddc::Ddc>,
    /// The displays DDC/CI is turned off for.
    ddc_off: seraphim_core::ddc_guard::Off,
    /// Latest DDC/CI values, by `MonitorKey::id()`.
    pub ddc_state: std::collections::HashMap<String, seraphim_core::ddc::DdcState>,
    /// The loaded setup's brightness and contrast for displays that haven't answered yet.
    ddc_waiting: seraphim_core::ddc::Waiting,
    /// Latest audio state from Windows; `None` when there's no output or no audio thread.
    pub audio_state: Option<seraphim_core::audio::AudioState>,
    /// Seraphim's own CPU and memory use, sampled every few seconds.
    usage: Option<seraphim_win::usage::UsageMonitor>,
    /// Set when a second launch asked this one to come forward.
    show_requested: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The audio thread's last report taken into `audio_state`.
    audio_seen: seraphim_core::published::Revision,
    /// Volume and mute asked for but not yet reported back; reports that predate them
    /// don't undo them (a dragged slider, a held volume key).
    audio_requested: seraphim_core::audio::Requested,
    /// The displays that are projectors, over PJLink.
    linked: projectors::Linked,
    /// The DDC/CI thread's last report taken into `ddc_state`.
    ddc_seen: seraphim_core::published::Revision,
    /// Whether the audio thread was last told to check for playback.
    activity_watched: bool,
    /// The volume-key hook, while the window has focus.
    volume_keys: Option<seraphim_win::volume_keys::VolumeKeys>,
    /// The hook couldn't start; not retried this session.
    volume_keys_failed: bool,
    /// Reports a frozen window (kept for its lifetime; dropping it stops the pings).
    _freeze_watch: Option<seraphim_win::freeze::FreezeWatch>,
    /// Mouse between screens, while the setting is on.
    mouse_edges: Option<seraphim_win::edges::MouseEdges>,
    /// What the hook was last given: the setting and the monitors' rectangles.
    mouse_edges_for: (MouseEdges, Vec<IRect>),
    /// The hook couldn't start; not retried this session.
    mouse_edges_failed: bool,
}

impl SeraphimApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        settings_path: PathBuf,
        mut startup: Startup,
        i18n: I18n,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        let show_requested = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Some(instance) = &mut startup.instance {
            let flag = std::sync::Arc::clone(&show_requested);
            let repaint = ctx.clone();
            let listening = instance.listen(move || {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
                repaint.request_repaint();
            });
            if let Err(e) = listening {
                // Without a way to be asked forward, don't make later launches quit.
                tracing::warn!("single instance off: can't listen for later launches: {e}");
                startup.instance = None;
            }
        }
        egui_extras::install_image_loaders(ctx);
        crate::fonts::install(ctx);
        theme::apply(ctx);

        let hwnd = hwnd_of(cc);
        if let Some(hwnd) = hwnd {
            seraphim_win::shell::round_corners(hwnd);
            let wake = ctx.clone();
            seraphim_win::snap::install(hwnd, move || wake.request_repaint());
            // Kept out of screen capture only when Settings asks (see `capture_setting`);
            // otherwise its own previews cover its place (`canvas::self_marker`).
        }
        // Not in demo mode, whose logs are a temporary folder nobody reads.
        let freeze_watch = hwnd
            .filter(|_| startup.demo.is_none())
            .and_then(|h| crate::freeze::watch(h, startup.dirs.logs.clone()));

        let demo = startup.demo.is_some();
        let in_tray = startup.in_tray;
        let plays_sounds = startup
            .demo
            .as_ref()
            .is_none_or(|d| d.screenshots.is_none());
        // In demo mode nothing talks to Windows' display, audio or DDC/CI APIs (the
        // soundboard only plays sounds), and there's no tray icon or global shortcuts.
        let tray = (!demo)
            .then(|| {
                Tray::new(ctx, &i18n)
                    .inspect_err(|e| tracing::warn!("no tray icon: {e:#}"))
                    .ok()
            })
            .flatten();

        // Before the watcher, which tells it when the displays sleep and wake.
        let (ddc, ddc_off) = if demo {
            (None, seraphim_core::ddc_guard::Off::default())
        } else {
            ddc::start(ctx, &startup.dirs.root)
        };
        let ddc_power = ddc.as_ref().map(seraphim_win::ddc::Ddc::power_listener);

        let (tx, reports) = channel();
        let repaint = ctx.clone();
        let watcher = (!demo)
            .then(|| {
                Watcher::start(
                    move |report| {
                        let _ = tx.send(report);
                        repaint.request_repaint();
                    },
                    move |on| {
                        if let Some(tell) = &ddc_power {
                            tell(on);
                        }
                    },
                )
                .inspect_err(|e| tracing::error!("display watcher: {e}"))
                .ok()
            })
            .flatten();

        if settings.window.start_with_windows && !demo {
            // Refresh the Startup shortcut in case the exe moved (PLAN.md §11.3).
            seraphim_win::shell::set_autostart(true);
        }

        // The soundboard and the pattern files, beside the app; sounds the settings kept
        // by name (before the numbered folder) move in, and the list is let go.
        let folders = crate::folders::Folders::open(&startup.dirs);

        // Links and cameras play only with mpv (and web video needs yt-dlp too).
        let mpv_exe = seraphim_win::video::find_mpv();
        let ytdlp_exe = seraphim_win::video::find_ytdlp(mpv_exe.as_deref());
        let uses_mpv =
            seraphim_core::video::uses_mpv(settings.test_pattern.video_player, mpv_exe.is_some());
        let (downloads_tx, downloads_rx) = channel();

        let profile_store = ProfileStore::new(startup.dirs.profiles());
        let (loaded_profiles, profile_errors) = profile_store.load_all();
        for e in &profile_errors {
            tracing::warn!("profile not loaded: {}", crate::redact::text(e));
        }
        tracing::info!("{} profile(s)", loaded_profiles.len());

        let (pattern_tx, pattern_rx) = channel();
        let (imports_tx, imports_rx) = channel();
        let (picked_tx, picked_rx) = channel();
        let (sound_puts_tx, sound_puts_rx) = channel();
        let (sound_lengths_tx, sound_lengths_rx) = channel();
        // seraphim-cli's requests: answered on the UI thread, where the state is. Demo
        // mode answers on a pipe of its own (`seraphim-cli --demo`), for test runs.
        let control_ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let control_rx = Some({
            let (tx, rx) = channel::<ControlRequest>();
            let wake = ctx.clone();
            let ready = std::sync::Arc::clone(&control_ready);
            let served = seraphim_win::control::serve(demo, move |line| {
                use seraphim_core::control::{Envelope, Reply};
                let reply = match serde_json::from_str::<Envelope>(line) {
                    Ok(e) if e.version == seraphim_core::control::VERSION => {
                        // A screenshot is drawn and saved before its answer: more time.
                        // Before the first reading of the monitors, requests wait for it.
                        // An update check asks GitHub before its answer.
                        let wait = if matches!(
                            e.request,
                            seraphim_core::control::Request::Screenshot { .. }
                        ) {
                            SCREENSHOT_REPLY_WAIT
                        } else if matches!(
                            e.request,
                            seraphim_core::control::Request::UpdateCheck { .. }
                        ) {
                            UPDATE_REPLY_WAIT
                        } else if !ready.load(std::sync::atomic::Ordering::Relaxed) {
                            STARTUP_REPLY_WAIT
                        } else {
                            CONTROL_REPLY_WAIT
                        };
                        let (reply_tx, reply_rx) = channel();
                        if tx.send((e.request, reply_tx)).is_err() {
                            Reply::failed("Seraphim is closing")
                        } else {
                            wake.request_repaint();
                            reply_rx
                                .recv_timeout(wait)
                                .unwrap_or_else(|_| Reply::failed("Seraphim didn't answer"))
                        }
                    }
                    Ok(_) => Reply::failed("another version of the request format"),
                    Err(e) => Reply::failed(format!("not a request: {e}")),
                };
                serde_json::to_string(&reply).unwrap_or_default()
            });
            if let Err(e) = served {
                tracing::warn!(error = %e, "control pipe: not started");
            }
            rx
        });

        let live_geometry = settings.window.geometry;
        // `saved` is what was read, so a first run or an update writes the file at once.
        let saved = settings.clone();
        let mut settings = settings;
        let show_loaded = seraphim_core::show::Show::load(&startup.dirs.show_file());
        if !show_loaded.writable {
            tracing::warn!(
                "seraphim.show.toml couldn't be read or moved aside; it won't be saved over"
            );
        }
        let show_writable = show_loaded.writable;
        // The demo writes no files, so there's nothing to watch.
        let file_watch = if startup.demo.is_some() {
            None
        } else {
            let wake = ctx.clone();
            let mut files = vec![PathBuf::new(); 2];
            files[show::WATCH_SHOW] = startup.dirs.show_file();
            files[show::WATCH_SETTINGS] = settings_path.clone();
            seraphim_core::filewatch::FileWatch::spawn(
                files,
                seraphim_core::filewatch::EVERY,
                move || wake.request_repaint(),
            )
            .inspect_err(|e| tracing::warn!(error = %e, "couldn't watch the data files"))
            .ok()
        };
        let mut show = show_loaded.show;
        settle_preview(&mut settings.ui, &mut show);
        let history = {
            let path = startup.dirs.history_file();
            let loaded =
                seraphim_core::history::History::load(&path, settings.safety.history_size as usize);
            if let Some(problem) = &loaded.problem {
                tracing::warn!(
                    "history {}: {}",
                    crate::redact::path(&path),
                    crate::redact::text(problem)
                );
            }
            loaded.history
        };
        settings.last_seen_version = seraphim_core::VERSION.to_owned();
        // Button 0's piece: `--music-seed`'s, else the one the settings kept (0: none yet).
        let music_seed = music_seed_arg().or_else(|| {
            let kept = settings.sounds.music_seed;
            (kept > 0).then_some(u64::from(kept))
        });
        let media_slot = settings
            .test_pattern
            .slot_of(&settings.test_pattern.image)
            .unwrap_or_default();
        let mut app = Self {
            media_slot,
            saved,
            settings,
            settings_path,
            startup,
            i18n,
            tray,
            settings_open: false,
            devices_open: false,
            live_geometry,
            maximized: false,
            min_size: None,
            returning_to: None,
            hidden: in_tray,
            widget: None,
            widget_size: egui::vec2(420.0, 200.0),
            widget_resizing: None,
            widget_pos: None,
            planned_seen: Vec::new(),
            planned_now: Vec::new(),
            prepared_seen: Vec::new(),
            planned_choice: None,
            widget_framed: None,
            widget_cleared: 0,
            // The demo fills this in right after.
            displays: if demo || watcher.is_some() {
                Displays::Reading
            } else {
                Displays::Failed("display watcher didn't start".into())
            },
            selected: None,
            _watcher: watcher,
            reports,
            hwnd,
            was_focused: false,
            last_escape: None,
            capture_excluded: None,
            accent_applied: None,
            text_scale: 100,
            text_zoom: 1.0,
            closing_outputs: Vec::new(),
            mute_after: None,
            panic_muted: false,
            unmute_to: None,
            mute_fading_step: false,
            ramping: None,
            hide_after_first_frame: in_tray,
            show_at_start: true,
            self_rect: None,
            panel_rect: None,
            windows_capture: Vec::new(),
            widget_hovered: false,
            previews: if demo {
                Previews::still()
            } else {
                Previews::new(ctx)
            },
            audio: (!demo)
                .then(|| {
                    let repaint = ctx.clone();
                    seraphim_win::audio::Audio::start(move || repaint.request_repaint())
                        .inspect_err(|e| tracing::error!("audio thread: {e}"))
                        .ok()
                })
                .flatten(),
            audio_state: None,
            show_requested,
            usage: {
                let repaint = ctx.clone();
                seraphim_win::usage::UsageMonitor::start(USAGE_INTERVAL, move || {
                    repaint.request_repaint();
                })
                .inspect_err(|e| tracing::warn!("no usage readout: {e}"))
                .ok()
            },
            audio_seen: seraphim_core::published::Revision::default(),
            ddc_seen: seraphim_core::published::Revision::default(),
            activity_watched: false,
            audio_requested: seraphim_core::audio::Requested::default(),
            volume_keys: None,
            volume_keys_failed: false,
            _freeze_watch: freeze_watch,
            mouse_edges: None,
            mouse_edges_for: (MouseEdges::Off, Vec::new()),
            mouse_edges_failed: false,
            ddc,
            ddc_off,
            ddc_state: std::collections::HashMap::new(),
            ddc_waiting: seraphim_core::ddc::Waiting::default(),
            linked: projectors::Linked::new(ctx, demo),
            profiles: loaded_profiles,
            profile_store,
            last_save: None,
            save_failed: false,
            outputs: std::collections::HashMap::new(),
            masks: std::collections::HashMap::new(),
            pattern_tx,
            pattern_rx,
            control_rx,
            control_ready,
            pattern_image: None,
            on_air_media: std::collections::HashMap::new(),
            screen_media: std::collections::HashMap::new(),
            media_of: None,
            pattern_image_tried: false,
            pattern_video: None,
            live_video: None,
            live_video_tex: None,
            live_retry: None,
            camera_effects: Vec::new(),
            live_seen: None,
            preview_started: None,
            mpv: uses_mpv,
            mpv_found: mpv_exe,
            mpv_look_at: None,
            mpv_settings_seen: false,
            mpv_look: None,
            ytdlp: ytdlp_exe.is_some(),
            ytdlp_exe,
            downloading: Vec::new(),
            downloads_tx,
            downloads_rx,
            turning: None,
            cameras: std::sync::Arc::new(std::sync::Mutex::new(None)),
            video_paused: false,
            video_fail_told: false,
            imports_tx,
            imports_rx,
            picked_tx,
            picked_rx,
            picking: None,
            hotkeys: (!demo)
                .then(|| {
                    crate::hotkeys::Hotkeys::new(ctx)
                        .inspect_err(|e| tracing::warn!("no global shortcuts: {e}"))
                        .ok()
                })
                .flatten(),
            find_mouse: None,
            find_mouse_cfg: None,
            mouse_ring: None,
            profiles_open: false,
            palette_open: false,
            save_as_open: false,
            exit_prompt: false,
            quit_confirmed: false,
            quit_after_save: false,
            staging: seraphim_core::staging::Staging::default(),
            restage: None,
            grace: Default::default(),
            leaving: Default::default(),
            lost_edits: Vec::new(),
            joins: Vec::new(),
            spanned: std::collections::HashMap::new(),
            seams: Vec::new(),
            overlapped: Vec::new(),
            maximize_across: None,
            maximize_left: Vec::new(),
            maximize_across_set: true,
            staged_open: false,
            shots: None,
            demo_focus: None,
            focus: seraphim_core::focus::Focus::default(),
            update_rx: None,
            update_channel: seraphim_core::settings::UpdateChannel::default(),
            update: None,
            update_status: "not checked".to_owned(),
            updater: updater::Updater::default(),
            handed_over: false,
            update_then_restart: false,
            update_waiters: Vec::new(),
            restart_asked: false,
            quit_asked: false,
            update_confirmed: false,
            updated_to: None,
            previous_version: None,
            windows: Vec::new(),
            windows_at: None,
            demo_redraw: false,
            demo_film: 0,
            blackouts: std::collections::HashMap::new(),
            fading_out: Vec::new(),
            black_fades: std::collections::HashMap::new(),
            last_foreground: None,
            last_restack: None,
            pinned_checked: None,
            keep_behind: None,
            task_manager: false,
            task_manager_checked: None,
            #[cfg(feature = "apply")]
            pending: None,
            history,
            show_saved: show.clone(),
            show_last_save: None,
            show_save_failed: false,
            show,
            show_restored: false,
            show_writable,
            file_watch,
            relayer: false,
            undo_into_history: 0,
            pattern_window: None,
            recent_thumbs: std::collections::HashMap::new(),
            thumbs_asked: std::collections::HashSet::new(),
            typed: None,
            media_workers: crate::media::Workers::default(),
            // The demo plays the soundboard too (a sound touches no settings of Windows'),
            // but not while it walks through the views for screenshots.
            sound_at: std::collections::HashMap::new(),
            sound_now: None,
            media_note: None,
            sound_notes: std::collections::HashMap::new(),
            sounds_copying: std::collections::HashSet::new(),
            sound_puts_tx,
            sound_puts_rx,
            sound_lengths: std::collections::HashMap::new(),
            sound_lengths_asked: std::collections::HashSet::new(),
            sound_lengths_for: None,
            sound_lengths_tx,
            sound_lengths_rx,
            plays_sounds,
            music: None,
            music_leaving: None,
            music_pieces: seraphim_core::music::queue::Pieces::new(
                music_seed,
                audio::other_music_seed,
            ),
            music_note: None,
            profile_import: None,
            main_title: String::new(),
            sounds: plays_sounds
                .then(|| {
                    let wake = ctx.clone();
                    seraphim_win::sound::Sounds::start(move || wake.request_repaint())
                        .inspect_err(|e| tracing::warn!(error = %e, "soundboard: no player"))
                        .ok()
                })
                .flatten(),
            folders,
            identify: None,
            identify_demo: false,
            above_overlays: false,
            topmost_set: false,
            video_stopping: None,
            video_sync: video_sync::VideoSync::default(),
            beside: None,
            stop_blackouts: Vec::new(),
            bells_checked: None,
            sound_expected: false,
            bells_ahead: false,
            awake: false,
            recent_checked: false,
            recent_gone: None,
            demo_restore: std::collections::HashMap::new(),
            confirm: None,
            history_open: false,
            staged_profile: None,
            remote: remote::Remote::default(),
            #[cfg(feature = "apply")]
            apply_error: None,
        };
        if demo {
            crate::demo::load(&mut app, ctx);
        } else {
            app.sync_update_check(ctx);
            app.start_remote(ctx);
        }
        app
    }

    /// Seraphim's own CPU and memory use, latest reading.
    pub fn usage(&self) -> Option<seraphim_core::usage::Usage> {
        self.usage.as_ref()?.latest()
    }

    /// Whether the pointer is over the widget, its frame included.
    pub fn widget_hovered(&self) -> bool {
        self.widget_hovered
    }

    /// Whether the widget's background is see-through now: the setting on (as at start,
    /// when the window was made see-through for it) and the pointer away.
    pub fn widget_see_through(&self) -> bool {
        self.widget.is_some()
            && self.startup.transparent
            && self.settings.window.widget_transparent
            && !self.widget_hovered
    }

    /// Running with `--demo`.
    pub fn is_demo(&self) -> bool {
        self.startup.demo.is_some()
    }

    /// Demo mode: puts made-up monitors, audio and DDC/CI values in place.
    pub fn set_demo_state(
        &mut self,
        monitors: Vec<Monitor>,
        audio: seraphim_core::audio::AudioState,
        ddc: std::collections::HashMap<String, seraphim_core::ddc::DdcState>,
    ) {
        self.staging = seraphim_core::staging::Staging::new(&monitors);
        self.selected = monitors.iter().find(|m| m.primary).map(|m| m.key.clone());
        self.displays = Displays::Ready(monitors);
        self.reapply_prefs();
        self.audio_state = Some(audio);
        self.ddc_state = ddc;
    }

    pub fn monitors(&self) -> &[Monitor] {
        match &self.displays {
            Displays::Ready(m) => m,
            _ => &[],
        }
    }

    pub fn selected_monitor(&self) -> Option<&Monitor> {
        let key = self.selected.as_ref()?;
        self.monitors().iter().find(|m| &m.key == key)
    }

    /// Whether Identify is on (its numbers on the screens, or on the demo's tiles).
    pub fn identifying(&self) -> bool {
        self.identify.is_some() || self.identify_demo
    }

    /// Starts or stops the update check to match Settings → About, and starts it again
    /// (at once) when the channel changes. A development build never checks.
    fn sync_update_check(&mut self, ctx: &Context) {
        let build = seraphim_core::update::BuildKind::current();
        let picked = self.settings.window.channel_for(build);
        let wanted = self.settings.window.check_updates && !self.is_demo() && picked.is_some();
        let channel = picked.unwrap_or_default();
        if self.update_rx.is_some() && wanted && channel != self.update_channel {
            self.update_rx = None;
            self.update = None;
            self.update_channel = channel;
            self.dispatch(ctx, Command::CheckUpdates);
            return;
        }
        if wanted == self.update_rx.is_some() {
            return;
        }
        if !wanted {
            // Dropping the check ends its thread at once, before any further request.
            self.update_rx = None;
            self.update = None;
            self.update_status = "off".to_owned();
            return;
        }
        let repaint = ctx.clone();
        self.update_channel = channel;
        self.update_rx = seraphim_win::update::start(
            seraphim_core::update::REPO,
            channel == seraphim_core::settings::UpdateChannel::PreRelease,
            std::time::Duration::from_secs(5),
            std::time::Duration::from_secs(24 * 60 * 60),
            move || repaint.request_repaint(),
        )
        .inspect_err(|e| tracing::warn!("update check thread: {e}"))
        .ok();
    }

    /// Takes the update check's answers; answers seraphim-cli's waiting `update` requests
    /// and carries Update and Restart on.
    fn poll_update(&mut self, ctx: &Context) {
        let Some(rx) = &self.update_rx else { return };
        let answers: Vec<_> = rx.try_iter().collect();
        let answered = !answers.is_empty();
        for answer in answers {
            use seraphim_win::update::Checked;
            match answer {
                Checked::Latest(r) => {
                    let newer = seraphim_core::update::is_newer(&r.tag, seraphim_core::VERSION);
                    self.update_status = format!(
                        "latest {} ({})",
                        r.tag,
                        if newer { "newer" } else { "up to date" }
                    );
                    tracing::info!("update check: {}", self.update_status);
                    // Staged in an earlier run, after its checks: ready to install.
                    if newer
                        && matches!(self.updater, updater::Updater::Idle)
                        && seraphim_core::update::install::staged(&self.startup.dirs.app)
                            .is_some_and(|t| t == r.tag)
                    {
                        self.updater = updater::Updater::Ready(r.tag.clone());
                    }
                    self.update = newer.then_some(r);
                }
                Checked::None => {
                    self.update_status = "no published release".to_owned();
                    self.update = None;
                }
                Checked::Failed(e) => {
                    // Not a warning: being offline is normal.
                    tracing::info!("update check failed: {e}");
                    self.update_status = format!("failed: {e}");
                }
            }
        }
        if answered {
            self.update_checked(ctx);
        }
    }

    /// One of Seraphim's windows opened in this frame: another at once, as only the next
    /// finds it to hide it from captures.
    fn hide_new_windows(&self, ctx: &Context) {
        let panel = views::pattern_window::window_title(ctx, self).is_some();
        let open = [panel, self.settings_open, self.devices_open];
        let open = open.into_iter().filter(|o| *o).count();
        if !self.is_demo() && !ctx.embed_viewports() && self.windows_capture.len() < open {
            ctx.request_repaint();
        }
    }

    /// Applies Settings → Application → Hide from screen captures when it changed.
    fn capture_setting(&mut self) {
        let want = self.settings.window.hide_from_capture;
        if self.capture_excluded == Some(want) {
            return;
        }
        if let Some(h) = self.hwnd {
            seraphim_win::shell::set_capture_excluded(h, want);
        }
        self.capture_excluded = Some(want);
    }

    /// Applies Settings → Appearance → Accent, Preview, Live and On Top Color when they
    /// changed: the accent is Seraphim's cyan, Windows' own (cyan when it can't be read,
    /// and in demo mode), or your own.
    fn accent_setting(&mut self, ctx: &Context) {
        use seraphim_core::settings::Accent;
        let w = &self.settings.window;
        let want = (
            w.accent,
            [
                w.accent_custom,
                w.preview_color,
                w.live_color,
                w.on_top_color,
            ],
        );
        if self.accent_applied == Some(want) {
            return;
        }
        let rgb = theme::rgb;
        let accent = match w.accent {
            Accent::Cyan => theme::CYAN,
            Accent::Custom => rgb(w.accent_custom),
            Accent::Windows => (!self.is_demo())
                .then(seraphim_win::os::accent_rgb)
                .flatten()
                .map_or(theme::CYAN, |c| rgb(seraphim_core::settings::Rgb(c))),
        };
        theme::set_accent(accent);
        theme::set_show_colors(rgb(w.preview_color), rgb(w.live_color));
        theme::set_on_top_color(rgb(w.on_top_color));
        theme::apply(ctx);
        self.accent_applied = Some(want);
    }

    /// Draws the whole UI larger by Windows' text size, as far as the window's display has
    /// room ([`seraphim_core::placement::ui_zoom`]). Set only when that changes, so a zoom
    /// by the keyboard (Ctrl + and −) stays.
    fn follow_text_size(&mut self, ctx: &Context) {
        let Some(window) = self.self_rect.filter(|_| !self.is_demo()) else {
            return;
        };
        let (x, y) = (window.x + window.w / 2, window.y + window.h / 2);
        let Some(display) = self.monitors().iter().find(|m| m.rect.contains(x, y)) else {
            return;
        };
        // From the display's pixels and its scaling alone: the viewport's own monitor size
        // is in zoomed points, a frame behind a change of zoom.
        let ppp = ctx
            .input(|i| i.viewport().native_pixels_per_point)
            .unwrap_or(1.0);
        let points = (display.rect.w as f32 / ppp, display.rect.h as f32 / ppp);
        let zoom = seraphim_core::placement::ui_zoom(self.text_scale, points);
        if (zoom - self.text_zoom).abs() > 0.001 {
            self.text_zoom = zoom;
            ctx.set_zoom_factor(zoom);
        }
    }

    /// Takes the newest display report and keeps the selection valid.
    fn poll_displays(&mut self, ctx: &Context) {
        // The newest reading; one that failed doesn't hide a good one just before it.
        let read = self.reports.try_iter().reduce(|before, now| {
            if now.is_err() && before.is_ok() {
                before
            } else {
                now
            }
        });
        let demo = self.leaving.demo_report.take().map(Ok);
        let Some(report) = read.or(demo) else {
            return;
        };
        // A change of Windows' text size is broadcast too, which brings a report.
        if !self.is_demo() {
            self.text_scale = seraphim_win::os::text_scale_percent();
        }
        match report {
            Ok(mut monitors) => {
                // Monitors that once shared a serial keep their port in the key.
                let mut shared = self.settings.shared_serials();
                seraphim_core::model::remember_shared_serials(&mut monitors, &mut shared);
                self.settings.mark_shared_serials(shared);
                apply_prefs(&self.settings, &mut monitors);
                // Settings broadcasts arrive often and usually change nothing.
                if matches!(&self.displays, Displays::Ready(prev) if *prev == monitors) {
                    // But a taskbar may have come, gone or moved, which no display tells.
                    self.refresh_maximize_across();
                    return;
                }
                self.follow_projectors(&monitors);
                self.windows_follow(&monitors);
                self.previews.displays_changed();
                self.remote.displays_changed();
                tracing::info!(
                    "{} display(s): {}",
                    monitors.len(),
                    monitors
                        .iter()
                        .map(|m| format!("{} {}", m.gdi_name, m.full_model()))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                // The Inspector and the Show panel stay on the same monitors, whatever
                // numbers Windows gives them now (or the port an identical monitor
                // arriving adds to their keys).
                let follow = |k: &MonitorKey| {
                    let Displays::Ready(prev) = &self.displays else {
                        return None;
                    };
                    let was = prev.iter().find(|m| &m.key == k)?;
                    seraphim_core::model::follow(was, &monitors).map(|m| m.key.clone())
                };
                if let Some(k) = self.selected.as_ref().and_then(follow) {
                    self.selected = Some(k);
                }
                if let Some(k) = self
                    .pattern_window
                    .as_ref()
                    .and_then(|w| w.last.as_ref())
                    .and_then(follow)
                    && let Some(w) = &mut self.pattern_window
                {
                    w.last = Some(k);
                }
                // A profile's monitor that went away stays selected: the Inspector shows
                // what's known of it until it's back.
                let still_there = self.selected.as_ref().is_some_and(|k| {
                    monitors.iter().any(|m| &m.key == k)
                        || self.virtual_of(k).is_some()
                        || (!self.staging.is_forgotten(k)
                            && self
                                .active_profile()
                                .is_some_and(|p| p.displays.iter().any(|d| &d.key == k)))
                });
                if !still_there {
                    self.selected = monitors
                        .iter()
                        .find(|m| m.primary)
                        .or(monitors.first())
                        .map(|m| m.key.clone());
                }
                // A test pattern covers its monitor's old area: close it when that moved,
                // changed size or went away, or when Windows gave its display name to
                // another monitor.
                if let Displays::Ready(prev) = &self.displays {
                    let at = |list: &[Monitor], g: &str| {
                        list.iter()
                            .find(|m| m.gdi_name == g)
                            .map(|m| (m.key.clone(), m.rect))
                    };
                    self.outputs.retain(|g, _| {
                        let keep = at(prev, g).is_some() && at(prev, g) == at(&monitors, g);
                        if !keep {
                            tracing::info!("test pattern on {g} closed: its display changed");
                        }
                        keep
                    });
                }
                // A blackout follows its monitor, found by key since Windows may renumber
                // displays when one comes or goes: kept under its new display name,
                // reopened at a new place or size, removed when the monitor goes.
                // (old display name, the monitor's new name and area if it's still here,
                // whether its area stayed the same)
                let moved = self
                    .blackouts
                    .keys()
                    .filter_map(|g| {
                        let before = self.monitors().iter().find(|m| &m.gdi_name == g);
                        let now = before
                            .and_then(|b| monitors.iter().find(|m| m.key == b.key))
                            .map(|n| (n.gdi_name.clone(), n.rect));
                        let same_place = now
                            .as_ref()
                            .is_some_and(|n| Some(n.1) == before.map(|b| b.rect));
                        let renamed = now.as_ref().is_some_and(|n| &n.0 != g);
                        (!same_place || renamed).then(|| (g.clone(), now, same_place))
                    })
                    .collect::<Vec<_>>();
                let any_moved = !moved.is_empty();
                // Those Stop put up stay Stop's, for Play to lift.
                for s in &mut self.stop_blackouts {
                    let now = moved.iter().find(|(g, ..)| g == s);
                    if let Some((g, _)) = now.and_then(|(_, now, _)| now.as_ref()) {
                        s.clone_from(g);
                    }
                }
                // All out first: two monitors can swap display names.
                let taken: Vec<_> = moved
                    .into_iter()
                    .map(|(g, now, same_place)| (self.blackouts.remove(&g), now, same_place))
                    .collect();
                for (old, now, same_place) in taken {
                    let Some((g, r)) = now else {
                        continue;
                    };
                    if let Some(b) = old.filter(|_| same_place || self.is_demo()) {
                        // Same area (only renumbered), or demo mode's stand-in.
                        self.blackouts.insert(g, b);
                    } else if !self.is_demo() {
                        match seraphim_win::overlay::Blackout::open(r) {
                            Ok(b) => {
                                // Still out of the way while Task Manager is open.
                                if self.task_manager {
                                    b.set_visible(false);
                                }
                                self.blackouts.insert(g, Some(b));
                            }
                            Err(e) => tracing::error!("blackout on {g}: {e}"),
                        }
                    }
                }
                if any_moved {
                    // A reopened overlay went above Seraphim; or the last one went away.
                    self.restack(ctx);
                }
                // Output windows and mask bars follow their screens (after the new list
                // is in place).
                self.relayer = true;
                // Monitors that just connected (none on the first reading, at startup).
                let arrived: Vec<seraphim_core::model::MonitorKey> = match &self.displays {
                    Displays::Ready(prev) => monitors
                        .iter()
                        .filter(|m| !prev.iter().any(|p| p.key == m.key))
                        .map(|m| m.key.clone())
                        .collect(),
                    _ => Vec::new(),
                };
                // With Sync Settings on, one that stopped being a duplicate missed what
                // changed meanwhile, as one that just connected.
                let to_match: Vec<seraphim_core::model::MonitorKey> = match &self.displays {
                    Displays::Ready(prev) => monitors
                        .iter()
                        .filter(|m| {
                            arrived.contains(&m.key)
                                || prev.iter().any(|p| p.key == m.key && p.mirror_of.is_some())
                        })
                        .map(|m| m.key.clone())
                        .collect(),
                    _ => Vec::new(),
                };
                self.share_pair_media();
                if let Displays::Ready(prev) = &self.displays {
                    let delay = std::time::Duration::from_secs(u64::from(
                        self.settings.window.disconnect_grace_s,
                    ));
                    let unix = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs());
                    let now = std::time::Instant::now();
                    self.grace.update(prev, &monitors, delay, now, unix);
                    if let Some(next) = self.grace.next_release() {
                        ctx.request_repaint_after(next.saturating_duration_since(now));
                    }
                    self.lost_edits.retain(|(until, _)| *until > now);
                    self.lost_edits.extend(
                        self.staging
                            .lost_to(prev, &monitors)
                            .into_iter()
                            .map(|l| (now + delay, l)),
                    );
                }
                match &self.displays {
                    Displays::Ready(prev) => {
                        for k in self.staging.reconcile(prev, &monitors) {
                            tracing::info!(
                                monitor = %seraphim_core::settings::redacted_id(&k.id()),
                                "staged changes dropped: monitor disconnected"
                            );
                        }
                    }
                    _ => self.staging = seraphim_core::staging::Staging::new(&monitors),
                }
                // Back within the disconnect delay: with what was staged for it.
                let (back, away): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lost_edits)
                    .into_iter()
                    .partition(|(_, l)| l.can_return(&monitors));
                self.lost_edits = away;
                for (_, l) in back {
                    self.staging.stage_again(&l, &monitors);
                }
                let first = !matches!(self.displays, Displays::Ready(_));
                self.watch_ddc(&monitors);
                self.displays = Displays::Ready(monitors);
                if first {
                    // The active profile's joins, as it was saved.
                    let by = self.settings.profiles.match_by;
                    let joins = self
                        .active_profile()
                        .map(|p| p.joins_for(self.monitors(), by))
                        .unwrap_or_default();
                    self.set_joins(joins);
                    #[cfg(feature = "apply")]
                    self.offer_interrupted();
                    if self.show_at_start {
                        self.open_show_at_start();
                    }
                }
                // (Not on the first reading: the show isn't restored yet.)
                if !first {
                    self.sync_left();
                }
                self.sync_arrived(&to_match);
                self.restore_active_profile(&arrived);
                // A reverted Apply: what was applied goes back into Staged.
                if let Some(setup) = self.restage.take() {
                    let missing = self.staging.edit(|s| s.stage_setup(&setup));
                    tracing::info!(missing, "reverted changes staged again");
                }
            }
            Err(e) => {
                tracing::error!("reading displays: {e}");
                // Windows can fail to answer while displays change; it's asked again. Until
                // then what was read last stands: with none, every blackout, staged change
                // and join would go.
                if !matches!(self.displays, Displays::Ready(_)) {
                    self.displays = Displays::Failed(e);
                }
            }
        }
    }

    /// The Show panel starts open, docked, on the primary screen (not in the widget).
    pub(crate) fn open_show_at_start(&mut self) {
        self.show_at_start = false;
        if self.pattern_window.is_none()
            && self.widget.is_none()
            && let Some(k) = crate::views::canvas::show_toggle(self)
        {
            self.pattern_window = Some(PatternWindowState::opened(None, k, false));
        }
    }

    fn track_window(&mut self, ctx: &Context) {
        let (outer, maximized, minimized) = ctx.input(|i| {
            (
                i.viewport().outer_rect,
                i.viewport().maximized,
                i.viewport().minimized,
            )
        });
        self.maximized = maximized.unwrap_or(false);
        // The widget's size and place aren't the window's to remember.
        if self.hidden || minimized == Some(true) || self.widget.is_some() {
            return;
        }
        if let Some(r) = outer {
            // Saved as before any zoom: the window is made again before one is set.
            let r = r * ctx.zoom_factor();
            let keep_size = self.maximized.then_some(self.live_geometry).flatten();
            self.live_geometry = Some(match keep_size {
                // While maximized, remember the restored size and only flag `maximized`.
                Some(g) => WindowGeometry {
                    maximized: true,
                    ..g
                },
                None => WindowGeometry {
                    x: r.min.x.round() as i32,
                    y: r.min.y.round() as i32,
                    width: r.width().round().max(1.0) as u32,
                    height: r.height().round().max(1.0) as u32,
                    maximized: self.maximized,
                },
            });
        }
    }

    /// Puts the window's place in the settings, for the next start.
    fn keep_geometry(&mut self) {
        let window = &mut self.settings.window;
        window.geometry = self.live_geometry.filter(|_| window.remember_geometry);
    }

    /// Writes `seraphim.conf.toml` if anything changed, at most every 0.5 s (dragging a value
    /// changes it every frame). Without a context (on exit) it writes at once.
    fn persist(&mut self, ctx: Option<&Context>) {
        const MIN_GAP: std::time::Duration = std::time::Duration::from_millis(500);
        let gap = if self.save_failed {
            SAVE_RETRY
        } else {
            MIN_GAP
        };
        if self.settings == self.saved || !self.startup.settings_writable {
            return;
        }
        if let Some(ctx) = ctx
            && self.last_save.is_some_and(|t| t.elapsed() < gap)
        {
            ctx.request_repaint_after(gap);
            return;
        }
        self.last_save = Some(std::time::Instant::now());
        let with_keys = self.startup.keys_writable;
        let saved = self.settings.save(&self.settings_path, with_keys);
        let path = crate::redact::path(&self.settings_path);
        match &saved {
            Ok(()) => {
                tracing::debug!("saved {path}");
                self.saved = self.settings.clone();
            }
            // Once, however often it's tried again.
            Err(e) if !self.save_failed => tracing::error!("couldn't save {path}: {e}"),
            Err(_) => {}
        }
        self.save_failed = saved.is_err();
        if let Some(ctx) = ctx.filter(|_| self.save_failed) {
            ctx.request_repaint_after(SAVE_RETRY);
        }
    }

    /// What to capture this frame (PLAN.md §1 "Previews"): nothing when previews are off
    /// or paused; 1 fps thumbnails in the Tabular view; otherwise the toolbar's rate at
    /// the tiles' size, slowed down in the background as Settings → Previews says.
    fn preview_targets(&self, ctx: &Context) -> Vec<Target> {
        let s = &self.settings;
        // The widget is nothing but previews: they run even with Preview off.
        if !s.ui.preview && self.widget.is_none() {
            return Vec::new();
        }
        let (minimized, focused, occluded) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.minimized.unwrap_or(false),
                v.focused.unwrap_or(true),
                v.occluded.unwrap_or(false),
            )
        });
        // The floating Show panel pinned on top shows its screen whatever the main window
        // does: its picture (a camera's, from the preview) keeps its rate.
        let floating = views::pattern_window::window_title(ctx, self).is_some();
        let pinned = floating && self.pattern_window.as_ref().is_some_and(|w| w.on_top);
        let panel_screen = pinned
            .then(|| self.pattern_target().map(|m| m.gdi_name.clone()))
            .flatten();
        // Nothing to see: minimized or in the tray, previews pause (but for the pinned
        // panel's screen).
        let away = self.hidden || minimized;
        if away && panel_screen.is_none() {
            return Vec::new();
        }
        // The floating Show panel is Seraphim's too: with it in front (or pinned), the
        // app is.
        let panel_focused = floating
            && ctx.input_for(views::pattern_window::floating_id(), |i| {
                i.viewport().focused.unwrap_or(false)
            });
        let focused = focused || panel_focused || pinned;
        let background = !focused || (occluded && !pinned);
        let mut interval_ms = match s.ui.view {
            _ if self.widget.is_some() => 1000 / s.preview.widget_fps.max(1),
            View::Tabular => 1000,
            View::Graphical => 1000 / s.ui.fps.max(1),
        };
        if background {
            match s.preview.background {
                BackgroundPreview::KeepRate => {}
                BackgroundPreview::DropTo1Fps => interval_ms = interval_ms.max(1000),
                BackgroundPreview::Pause => return Vec::new(),
            }
        }
        let tile_px: std::collections::HashMap<String, u32> = ctx
            .data(|d| d.get_temp(egui::Id::unique(previews::TILE_PX_KEY)))
            .unwrap_or_default();
        let quality = match s.preview.quality {
            PreviewQuality::Low => 0.5,
            PreviewQuality::Balanced => 1.0,
            PreviewQuality::High => 1.5,
        };
        let mut seen = std::collections::HashSet::new();
        self.monitors()
            .iter()
            // Mirrors share their source's screen (and GDI name): capture it once.
            .filter(|m| seen.insert(m.gdi_name.clone()))
            // Away, only the pinned panel's screen.
            .filter(|m| !away || panel_screen.as_deref() == Some(m.gdi_name.as_str()))
            .map(|m| {
                let width = match s.ui.view {
                    View::Tabular if self.widget.is_none() => previews::THUMB_PX,
                    // Rounded so resizing the window doesn't resend targets every frame.
                    _ => {
                        let px = tile_px.get(&m.gdi_name).copied().unwrap_or(640) as f32 * quality;
                        ((px / 64.0).ceil() as u32).max(1) * 64
                    }
                };
                // Adaptive: a still screen slows down (the Tabular view is 1 fps anyway).
                let adapts = if self.widget.is_some() {
                    s.preview.widget_fps_adaptive
                } else {
                    s.ui.fps_adaptive && s.ui.view == View::Graphical
                };
                let interval_ms = if adapts {
                    seraphim_core::rate::adaptive_interval(
                        interval_ms,
                        self.previews.still_for(&m.gdi_name),
                    )
                } else {
                    interval_ms
                };
                Target {
                    gdi_name: m.gdi_name.clone(),
                    rect: m.rect,
                    width,
                    interval_ms,
                    // Larger: drawn over the preview instead (`find_mouse::pointer`).
                    cursor: s.preview.cursor == seraphim_core::settings::PreviewCursor::Actual,
                }
            })
            .collect()
    }

    /// Whether the activity equalizer could be on screen: the mute button shows it while
    /// sound plays and it isn't muted (and the Tabular Sound cell too). The widget has
    /// neither. Only then does the audio thread check for playback.
    fn equalizer_shown(&self, ctx: &Context) -> bool {
        let Some(s) = &self.audio_state else {
            return false;
        };
        if s.default_output().is_none() || s.is_silenced() {
            return false;
        }
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        !(self.hidden || minimized || self.widget.is_some())
    }

    /// Whether the audio thread is checking for playback (`AudioState::playing` is current).
    pub fn activity_watched(&self) -> bool {
        self.activity_watched
    }

    pub fn settings_path(&self) -> &std::path::Path {
        &self.settings_path
    }

    /// Whether the far-right button is a real × (Close Button = Quit).
    pub fn close_quits(&self) -> bool {
        self.settings.window.close_button == CloseButton::Quit
    }
}

/// Between looks at whether the pointer has left the widget's frame.
const FRAME_LOOK: std::time::Duration = std::time::Duration::from_millis(33);

/// See-through frames drawn before the widget's border, shadow and round corners go. Windows
/// takes those off at once, but shows a drawn frame only up to two later: taken off first,
/// they'd leave the old background there, square, until then.
const CLEARED_FRAMES: u32 = 3;

impl eframe::App for SeraphimApp {
    /// Runs every frame, and also while the window is hidden in the tray.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        crate::widgets::track_keyboard_nav(ctx);
        if ctx.cumulative_frame_nr() == 0 {
            crate::widgets::set_toggle_words(
                ctx,
                self.i18n.t("toggle-on"),
                self.i18n.t("toggle-off"),
            );
        }
        self.files_gone(ctx);
        // Displays whose disconnect delay has passed leave the canvas.
        let now = std::time::Instant::now();
        self.grace.release(now);
        if let Some(next) = self.grace.next_release() {
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
        self.windows_follow_tick(ctx);
        // Settings → History's limit on the waiting music's pieces.
        self.music_pieces
            .set_limit(self.settings.safety.music_kept as usize);
        self.capture_setting();
        if self.maximize_across_set != self.settings.window.maximize_across {
            self.refresh_maximize_across();
        }
        self.accent_setting(ctx);
        self.finish_mute(ctx);
        // `--tray`: eframe shows the window after its first frame whatever it was told;
        // hidden again here, into the tray.
        if self.hide_after_first_frame && ctx.cumulative_frame_nr() >= 1 {
            self.hide_after_first_frame = false;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        // Faded-out output windows close (dropping them).
        let now = std::time::Instant::now();
        let closing = self.closing_outputs.len();
        self.closing_outputs.retain(|(until, ..)| *until > now);
        if self.closing_outputs.len() != closing {
            // Seraphim may leave the topmost band now the picture is gone.
            self.restack(ctx);
        }
        if self.is_demo() {
            if std::mem::take(&mut self.demo_redraw) {
                crate::demo::redraw(self, ctx);
            }
            crate::demo::play(self, ctx);
        }
        // Coming forward: overlays go back just below Seraphim (another app may have been
        // above them).
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        if focused && !self.was_focused {
            self.restack(ctx);
            // Back from another app (maybe after Get mpv) with Settings open: mpv may be
            // in place now.
            if self.settings_open {
                self.look_for_mpv(ctx);
            }
        }
        self.was_focused = focused;
        // Closing with unsaved changes asks first (from the window, the tray or Windows).
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quit_confirmed
            && self.needs_save()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.hidden {
                self.dispatch(ctx, Command::ShowWindow);
            }
            // The widget has no room for the prompt: back to the full window.
            if self.widget.is_some() {
                self.dispatch(ctx, Command::WidgetMode);
            }
            self.exit_prompt = true;
        }
        if self
            .show_requested
            .swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            self.dispatch(ctx, Command::ShowWindow);
        }
        let actions = self.tray.as_ref().map(Tray::poll).unwrap_or_default();
        for action in actions {
            match action {
                TrayAction::Open => self.dispatch(ctx, Command::ShowWindow),
                TrayAction::Widget => {
                    // From the tray, show it first: the widget is a window too.
                    if self.hidden {
                        self.hidden = false;
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    }
                    self.dispatch(ctx, Command::WidgetMode);
                }
                TrayAction::Minimize => {
                    if !self.hidden {
                        self.dispatch(ctx, Command::Minimize);
                    }
                }
                TrayAction::Settings => {
                    self.dispatch(ctx, Command::ShowWindow);
                    self.dispatch(ctx, Command::OpenSettings(true));
                }
                TrayAction::Exit => self.dispatch(ctx, Command::Quit),
            }
        }
        seraphim_win::freeze::doing("reading displays");
        self.poll_displays(ctx);
        self.restore_show(ctx);
        if std::mem::take(&mut self.relayer) && self.show_restored {
            self.relayer_screens(ctx);
        }
        self.load_recent_thumbs(ctx);
        self.watch_folders(ctx);
        self.media_done(ctx);
        self.dropped_files(ctx);
        self.take_picked(ctx);
        self.imported_media(ctx);
        self.sounds_put();
        self.profiles_imported();
        self.downloaded(ctx);
        self.turned_image(ctx);
        // seraphim-cli's restart, a frame after its answer went.
        if std::mem::take(&mut self.restart_asked) {
            self.dispatch(ctx, Command::Restart);
        }
        if std::mem::take(&mut self.quit_asked) {
            self.quit_now(ctx);
        }
        let panel = self.pattern_target().map(|m| m.gdi_name);
        self.focus.panel(panel.as_deref());
        if self.hidden {
            // The panel isn't drawn, so it can't tell that the pointer left.
            self.focus.pointer(None, remote::now_ms());
        }
        // Here, not in `ui`: a playlist goes on in the tray too.
        self.sound_events();
        self.sound_lengths_step(ctx);
        self.music_step(ctx);
        self.control_requests(ctx);
        if self.show.set_warning(self.settings.show.warning_secs()) {
            for g in self.outputs.keys().cloned().collect::<Vec<_>>() {
                self.refresh_output(ctx, &g);
            }
        }
        self.remote_tick(ctx);
        self.follow_shares(ctx);
        self.keep_awake_tick();
        // Blackouts that faded out close now.
        let now = std::time::Instant::now();
        let fading = self.fading_out.len();
        self.fading_out.retain(|(till, ..)| *till > now);
        if self.fading_out.len() != fading {
            // Seraphim may leave the topmost band now the black is gone.
            self.restack(ctx);
        }
        self.keep_overlays_up(ctx);
        self.keep_pinned_on_top(ctx);
        self.check_planned();
        if self.stage_prepared_on_connect() {
            self.dispatch(ctx, Command::Apply);
        }
        self.keep_behind_tick(ctx);
        self.tick_clocks(ctx);
        self.finish_video_stop(ctx);
        self.sync_live_video(ctx);
        self.sync_camera_effects();
        self.save_show(Some(ctx));
        // In the tray or minimized, `ui`, which saves them otherwise, doesn't run.
        if self.hidden || ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.persist(Some(ctx));
        }
        self.sync_update_check(ctx);
        self.poll_update(ctx);
        self.sync_video_player(ctx);
        self.confirm_update();
        self.poll_updater(ctx);
        self.watch_task_manager();
        seraphim_win::freeze::doing("listing windows");
        self.refresh_windows();
        #[cfg(feature = "apply")]
        if let Some(p) = &self.pending {
            if std::time::Instant::now() >= p.deadline {
                self.revert_applied();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        self.track_window(ctx);
        self.keep_min_size(ctx);
        if let Some(u) = &self.usage {
            u.set_notify(self.settings.show_usage);
        }
        seraphim_win::freeze::doing("mouse hooks");
        self.find_mouse(ctx);
        self.mouse_edges();
        // A blacked-out screen's window: no hiss, no frames nobody sees.
        for (g, o) in &self.outputs {
            o.win.hush(self.blackouts.contains_key(g));
        }
        self.follow_media_target(ctx);
        self.pattern_events(ctx);
        self.sync_videos(ctx);
        if let Some(h) = &mut self.hotkeys {
            let recording =
                self.settings_open && crate::dialogs::settings::recording(ctx).is_some();
            // Handing over to an update: the new copy registers them.
            let handing_over = matches!(self.updater, updater::Updater::HandingOver { .. });
            h.sync(&self.settings.shortcuts, recording || handing_over);
            for action in h.poll() {
                match action {
                    crate::hotkeys::HotkeyAction::FindMouse => {
                        // Another Find My Mouse trigger: off with the feature.
                        if let Some(f) = &self.find_mouse {
                            f.show();
                        }
                    }
                    crate::hotkeys::HotkeyAction::Identify => self.dispatch(ctx, Command::Identify),
                    crate::hotkeys::HotkeyAction::ToggleWidget => {
                        // From the tray or hidden, the shortcut brings the widget up.
                        if self.hidden {
                            self.dispatch(ctx, Command::ShowWindow);
                        }
                        self.dispatch(ctx, Command::WidgetMode);
                    }
                    crate::hotkeys::HotkeyAction::Panic => self.dispatch(ctx, Command::Panic),
                    crate::hotkeys::HotkeyAction::BlackoutHere => {
                        let pointer = seraphim_win::os::cursor_pos();
                        let here = pointer.and_then(|(x, y)| {
                            self.monitors()
                                .iter()
                                .find(|m| m.mirror_of.is_none() && m.rect.contains(x, y))
                                .map(|m| m.gdi_name.clone())
                        });
                        if let Some(g) = here {
                            self.dispatch(ctx, Command::ToggleBlackout(g));
                        }
                    }
                    crate::hotkeys::HotkeyAction::ClockStart
                    | crate::hotkeys::HotkeyAction::ClockReset
                    | crate::hotkeys::HotkeyAction::ClearScreen => {
                        let edit = match action {
                            crate::hotkeys::HotkeyAction::ClockStart => ScreenEdit::StartPause,
                            crate::hotkeys::HotkeyAction::ClockReset => ScreenEdit::Reset,
                            _ => ScreenEdit::ClearAll,
                        };
                        // The pattern window's monitor, else the selected one.
                        let target = self
                            .pattern_target()
                            .or_else(|| {
                                let k = self.selected.as_ref()?;
                                self.monitors().iter().find(|m| &m.key == k).cloned()
                            })
                            .or_else(|| self.selected_stand_in())
                            .or_else(|| self.virtual_target(self.selected.as_ref()?))
                            .map(|m| m.gdi_name.clone());
                        if let Some(g) = target {
                            self.dispatch(ctx, Command::Screen(g, edit));
                        }
                    }
                }
            }
        }
        self.load_media_once(ctx);
        self.update_projectors(ctx);
        // Copied only when the workers publish something new.
        if let Some(s) = self.ddc.as_ref().and_then(|d| d.newer(&mut self.ddc_seen)) {
            self.ddc_state = s;
            #[cfg(feature = "apply")]
            self.set_waiting_ddc();
        }
        if let Some(s) = self
            .audio
            .as_ref()
            .and_then(|a| a.newer(&mut self.audio_seen))
        {
            let mut s = s;
            // Windows moved to another output (this one was unplugged) while a mute faded:
            // that one is muted, its own level left alone.
            let output = |s: &Option<seraphim_core::audio::AudioState>| {
                s.as_ref().and_then(|s| s.default_id.clone())
            };
            if self.mute_after.is_some() && output(&s) != output(&self.audio_state) {
                self.mute_after = None;
                self.ramping = None;
                self.unmute_to = None;
                if let Some(a) = &self.audio {
                    a.set_mute(true);
                }
            }
            if let Some(report) = &mut s {
                self.audio_requested
                    .reconcile(report, std::time::Instant::now());
                // A mute fading out shows as muted, though the sound is still going down.
                if self.mute_after.is_some() {
                    report.muted = true;
                }
            }
            self.audio_state = s;
        }
        seraphim_win::freeze::doing("audio");
        self.volume_keys(ctx);
        let equalizer = self.equalizer_shown(ctx);
        if let Some(a) = &self.audio
            && equalizer != self.activity_watched
        {
            a.watch_activity(equalizer);
            self.activity_watched = equalizer;
        }
        if equalizer && self.audio_state.as_ref().is_some_and(|s| s.playing) {
            // The activity equalizer animates.
            ctx.request_repaint_after(crate::views::audio::EQUALIZER_FRAME);
        }
        if self.is_demo() {
            // Still pictures, no capture; Seraphim's own window stands in the middle of
            // the made-up primary monitor (set by `demo::redraw`, when they change).
            if let Some(mut shots) = self.shots.take()
                && !shots.step(self, ctx)
            {
                self.shots = Some(shots);
            }
            return;
        }
        self.self_rect = if self.hidden {
            None
        } else {
            self.hwnd.and_then(seraphim_win::shell::frame_bounds)
        };
        self.follow_text_size(ctx);
        let panel = views::pattern_window::window_title(ctx, self)
            .and_then(|title| seraphim_win::shell::own_window(&title));
        self.panel_rect = panel.and_then(seraphim_win::shell::frame_bounds);
        // The floating Show panel, Settings, Devices, with the PIN in it, and the widget's
        // menus, as Seraphim's window: out of the previews and what devices are sent (Settings → Hide from Screen
        // Captures); the Live picture marks where the panel covers the screen.
        let titles = [
            (self.settings_open, "settings-title"),
            (self.devices_open, "devices"),
        ];
        let open = titles.iter().filter(|(open, _)| *open);
        let dialogs = open.filter_map(|(_, id)| seraphim_win::shell::own_window(&self.i18n.t(id)));
        // By a title Seraphim's own window has too.
        let menus = (self.widget.as_ref())
            .map(|_| seraphim_win::shell::own_windows(crate::widgets::MENU_TITLE))
            .into_iter()
            .flatten()
            .filter(|h| self.hwnd != Some(*h));
        let hide = self.settings.window.hide_from_capture;
        let want: Vec<(isize, bool)> = panel
            .into_iter()
            .chain(dialogs)
            .chain(menus)
            .map(|h| (h.0, hide))
            .collect();
        for w in want.iter().filter(|w| !self.windows_capture.contains(w)) {
            seraphim_win::shell::set_capture_excluded(seraphim_win::Hwnd(w.0), w.1);
        }
        self.windows_capture = want;
        // Moved onto (or off) a covered screen, or back from the widget: restack, so it's
        // above its overlays there and an ordinary window elsewhere.
        if self.on_covered_screen() != self.above_overlays {
            self.restack(ctx);
        }
        let targets = self.preview_targets(ctx);
        // Adaptive: a still screen's rate steps down once a second, which only happens on
        // a frame, so wake up for the next step while any is above the slowest.
        if targets
            .iter()
            .any(|t| t.interval_ms < seraphim_core::rate::STILL_INTERVAL_MS)
            && if self.widget.is_some() {
                self.settings.preview.widget_fps_adaptive
            } else {
                self.settings.ui.fps_adaptive
            }
        {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        self.previews.sync(targets);
        // Field borrows (not `self.monitors()`), so `previews` can be borrowed mutably.
        let monitors = match &self.displays {
            Displays::Ready(m) => m.as_slice(),
            _ => &[],
        };
        self.previews.upload(ctx, monitors, self.self_rect);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        seraphim_win::freeze::doing("drawing or showing a frame");
        let ctx = ui.ctx().clone();
        let mut cmds = Vec::new();
        self.shortcuts(&ctx, &mut cmds);
        self.escape_twice(&ctx, &mut cmds);
        // The soundboard's keys work in the widget too: Ctrl+1 … Ctrl+9 (a playlist: next),
        // Ctrl+Shift+1 … 9 (back, or stop), Ctrl+0 (the waiting music, on or off),
        // Ctrl+Shift+0 (stop all, fading).
        if !ctx.egui_wants_keyboard_input() {
            // By the physical digit key: with Shift held, most layouts report the shifted
            // symbol (`!`, `@`, …) as the key, so Ctrl+Shift+1 would never match Num1.
            let presses: Vec<(egui::Key, egui::Modifiers, usize)> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Key {
                            key,
                            physical_key,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        } if modifiers.command && !modifiers.alt => {
                            let at = physical_key.unwrap_or(*key);
                            let digit = DIGIT_KEYS.iter().position(|d| *d == at)?;
                            Some((*key, *modifiers, digit))
                        }
                        _ => None,
                    })
                    .collect()
            });
            for (key, modifiers, digit) in presses {
                ctx.input_mut(|i| i.consume_key(modifiers, key));
                cmds.push(match (digit, modifiers.shift) {
                    (0, false) => Command::ToggleMusic,
                    (0, true) => Command::StopSounds,
                    (d, true) => Command::SoundBack(d - 1),
                    (d, false) => Command::PlaySound(d - 1),
                });
            }
        }

        // Widget mode and back (Ctrl+W), and quit (Ctrl+Shift+W, asking first, as any quit
        // does, when there's something unsaved). Both in the full window and the widget,
        // unless a dialog has the keyboard.
        if !(self.settings_open
            || self.profiles_open
            || self.save_as_open
            || self.exit_prompt
            || self.palette_open)
        {
            use seraphim_core::keymap::Action;
            let map = &self.settings.shortcuts;
            ctx.input_mut(|i| {
                if keys::take(i, map.keys(Action::Quit)) {
                    cmds.push(Command::Quit);
                } else if keys::take(i, map.keys(Action::WidgetMode)) {
                    cmds.push(Command::WidgetMode);
                }
            });
        }

        if self.widget.is_some() {
            let was_hovered = self.widget_hovered;
            self.widget_hovered = ctx.input(|i| i.pointer.hover_pos().is_some());
            // Shown, its frame takes the top row of pixels from the client area: a pointer
            // there has left egui, but not the widget, whose frame would come and go under
            // it. Looked at again, as nothing says when it leaves from there.
            if was_hovered
                && !self.widget_hovered
                && self.hwnd.is_some_and(seraphim_win::shell::under_pointer)
            {
                self.widget_hovered = true;
                ctx.request_repaint_after(FRAME_LOOK);
            }
            if was_hovered && self.widget_see_through() {
                self.widget_under_panel(&ctx);
            }
            // Its border and shadow only while hovered (or held, as when resizing).
            let mut framed = self.widget_hovered || ctx.input(|i| i.pointer.any_down());
            if framed || self.widget_framed != Some(true) || !self.widget_see_through() {
                self.widget_cleared = 0;
            } else if self.widget_cleared < CLEARED_FRAMES {
                self.widget_cleared += 1;
                framed = true;
                ctx.request_repaint();
            }
            if let Some(h) = self.hwnd
                && self.widget_framed != Some(framed)
            {
                seraphim_win::shell::set_frame_shown(h, framed);
                self.widget_framed = Some(framed);
            }
            // No Maximize button in the widget: Windows' hit test is its own again.
            seraphim_win::snap::set_maximize_rect(None);
            // Tight round the monitors: resizing keeps their shape, and a size from
            // before (or a display change) is put right once the mouse is up. Not while
            // the window still has the full window's size: the widget would be as wide.
            seraphim_win::snap::set_aspect(views::widget::aspect(self, ctx.pixels_per_point()));
            let inner = ctx.input(|i| i.viewport().inner_rect);
            if let (Some(r), Some(inner)) = (&mut self.widget_resizing, inner)
                && r.done(inner.width())
            {
                self.widget_resizing = None;
            }
            if self.widget_resizing.is_none()
                && !ctx.input(|i| i.pointer.any_down())
                && let Some(inner) = inner
                && let Some(want) =
                    views::widget::tight(self, inner.width()).map(|w| w.max(keys::WIDGET_MIN))
                && (want - inner.size()).length() > 1.0
            {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
            }
            views::widget::show(ui, self, &mut cmds);
            // The Show panel floats beside the widget.
            views::pattern_window::floating(ui, self, &mut cmds);
            chrome::resize_edges(ui, &mut cmds);
            for cmd in cmds {
                self.dispatch(&ctx, cmd);
            }
            seraphim_win::freeze::doing("saving settings");
            self.persist(Some(&ctx));
            seraphim_win::freeze::doing("drawing or showing a frame");
            return;
        }
        // With the Inspector closed nothing is selected (closed, or the Graphical view
        // came back with it closed).
        // The Show panel stays on the monitor it showed.
        if self.read_only()
            && let Some(k) = self.selected.take()
            && let Some(w) = &mut self.pattern_window
        {
            w.last = Some(k);
        }
        chrome::toolbar(ui, self, &mut cmds);
        views::bottom_bar::show(ui, self, &mut cmds);
        views::soundboard::show(ui, self, &mut cmds);
        match self.settings.ui.view {
            View::Graphical => {
                if self.settings.ui.inspector {
                    views::inspector::show(ui, self, &mut cmds);
                }
                views::pattern_window::docked(ui, self, &mut cmds);
                views::canvas::show(ui, self, &mut cmds);
            }
            View::Tabular => {
                if self.settings.ui.inspector_open() {
                    views::inspector::show(ui, self, &mut cmds);
                }
                views::pattern_window::docked(ui, self, &mut cmds);
                views::table::show(ui, self, &mut cmds);
            }
        }
        if self.confirm.is_some() {
            dialogs::confirm::show(ui, self, &mut cmds);
        } else if self.planned_choice.is_some() {
            dialogs::planned::show(ui, self, &mut cmds);
        }
        views::pattern_window::floating(ui, self, &mut cmds);
        if self.settings_open {
            dialogs::settings::show(ui, self, &mut cmds);
        } else {
            dialogs::window::forget_place(ui.ctx(), dialogs::settings::WINDOW);
        }
        if self.devices_open {
            views::devices::show(ui, self, &mut cmds);
        } else {
            views::devices::closed(ui.ctx());
        }
        self.hide_new_windows(ui.ctx());
        if self.profiles_open {
            dialogs::profiles::show(ui, self, &mut cmds);
        }
        if self.save_as_open {
            dialogs::profiles::save_as(ui, self, &mut cmds);
        }
        if self.palette_open {
            dialogs::palette::show(ui, self, &mut cmds);
        }
        if self.exit_prompt {
            dialogs::exit::show(ui, self, &mut cmds);
        }
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            dialogs::keep::show(ui, self, &mut cmds);
        }
        if !self.maximized {
            chrome::resize_edges(ui, &mut cmds);
        }

        for cmd in cmds {
            self.dispatch(&ctx, cmd);
        }
        seraphim_win::freeze::doing("saving settings");
        self.persist(Some(&ctx));
        // What follows this call: egui lays out the shapes and the frame is presented.
        seraphim_win::freeze::doing("drawing or showing a frame");
    }

    fn on_exit(&mut self) {
        self.stop_remote();
        self.settle_sound();
        self.keep_geometry();
        // The camera's own effects go back to how they were found; short enough not to
        // hang exit.
        seraphim_win::camera_effects::Keeper::finish(
            std::mem::take(&mut self.camera_effects),
            std::time::Duration::from_secs(2),
        );
        if !self.handed_over {
            self.drop_unsaved_planned();
        }
        // Overlays never outlive Seraphim, nor do the projectors' closed shutters.
        self.unmute_projectors();
        self.blackouts.clear();
        // Saved before the new copy started, which may have written the files since.
        if self.handed_over {
            tracing::info!("exit: handed over to the updated copy");
            return;
        }
        // Quitting during the keep-or-revert countdown is not a Keep: put the old setup
        // back, as when the countdown runs out.
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            tracing::info!("exit during the countdown: reverting");
            self.revert_applied();
        }
        // The messages sent, and the actions searched for, go with the history.
        if self.settings.safety.clear_history_on_exit {
            self.settings.test_pattern.messages.clear();
            self.settings.ui.recent_actions.clear();
        }
        self.persist(None);
        self.save_show(None);
        // A Start with Windows change made just before quitting still lands. Long enough
        // for a slow roaming-profile Startup folder; short enough not to hang exit.
        seraphim_win::shell::finish_autostart(std::time::Duration::from_secs(3));
        if self.settings.safety.clear_history_on_exit {
            self.history.clear();
            self.save_history();
        }
        tracing::info!("exit");
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.widget_see_through() {
            [0.0; 4]
        } else {
            theme::BG.to_normalized_gamma_f32()
        }
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    /// The screenshot walk keeps the pointer off the window: wherever the test machine's
    /// mouse rests, no control is hovered and no tooltip opens in the pictures.
    fn raw_input_hook(&mut self, _ctx: &Context, raw_input: &mut egui::RawInput) {
        if self.shots.is_some() {
            raw_input.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
                )
            });
            raw_input.events.push(egui::Event::PointerGone);
        }
    }
}

/// Where the full window was before widget mode.
pub struct WidgetRestore {
    rect: egui::Rect,
    maximized: bool,
    /// The Show panel was docked in it.
    show_docked: bool,
}

/// What's waiting for a second confirmation because an audience screen would see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    /// A window dropped on an audience screen's preview.
    Send { hwnd: isize, rect: IRect },
    /// Apply, with a staged change that would flash or move an audience screen.
    #[cfg(feature = "apply")]
    Apply,
    /// A monitor turned off (or to standby), or switched to another input, over DDC/CI:
    /// it may not come back by itself.
    #[cfg(feature = "apply")]
    DdcChoice {
        key: MonitorKey,
        code: u8,
        value: u16,
    },
    /// A projector to standby, over PJLink.
    ProjectorStandby(MonitorKey),
}

/// The movable pattern window (Clock / Timer, Media, Masks, Patterns).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternWindowState {
    /// Pinned: the floating panel stays above other windows.
    pub on_top: bool,
    /// The monitor it was opened for (shown while none is selected).
    pub last: Option<MonitorKey>,
    /// Docked beside the Inspector, rather than floating in a window of its own. Each
    /// opening decides ([`Self::opened`]); Dock / Float changes it while it's open.
    pub docked: bool,
    /// Opened by `seraphim-cli focus`: its window didn't take the keyboard.
    pub quiet: bool,
}

impl PatternWindowState {
    /// The monitor it works on: the selected one, else the one it was opened for.
    pub fn target<'a>(&'a self, selected: Option<&'a MonitorKey>) -> Option<&'a MonitorKey> {
        selected.or(self.last.as_ref())
    }

    /// The panel opened for `key`, from the widget (`in_widget`) or the full window,
    /// replacing `before` (the panel as it was, if open). From the full window it starts
    /// docked; from the widget it floats, as the widget has nowhere to dock it. Already
    /// open in the full window, it stays as it was.
    pub fn opened(before: Option<&Self>, key: MonitorKey, in_widget: bool) -> Self {
        PatternWindowState {
            on_top: before.is_some_and(|w| w.on_top),
            last: Some(key),
            docked: !in_widget && before.is_none_or(|w| w.docked),
            quiet: before.is_some_and(|w| w.quiet),
        }
    }
}

/// Keeps Preview's switch true to the show. Something set waiting in Preview keeps
/// Preview on, or the panel would hide it and the next edit would put it Live unseen.
/// With Preview off, empty sections left in Preview go Live (no screen changes), so
/// nothing set later is held out of sight.
fn settle_preview(ui: &mut seraphim_core::settings::UiState, show: &mut seraphim_core::show::Show) {
    if show.holds_in_preview() {
        ui.show_preview = true;
    } else if !ui.show_preview {
        show.all_live();
    }
}

#[cfg(test)]
mod pattern_window_tests {
    use super::*;

    #[test]
    fn start_with_no_timer_runs_the_default_countdown() {
        use seraphim_core::show::{ClockMode, Now, Screen};
        let now = Now {
            unix: 1_000,
            local_secs: 0,
        };
        let mut s = Screen::default();
        ScreenEdit::StartPause.apply(&mut s, now);
        let c = s.clock.as_ref().expect("Start made a countdown");
        assert_eq!(c.mode, ClockMode::DEFAULT_COUNTDOWN);
        assert!(c.running());
        // Again, it pauses that one rather than making another.
        ScreenEdit::StartPause.apply(&mut s, now);
        assert!(s.clock.as_ref().is_some_and(|c| !c.running()));
    }

    #[test]
    fn a_key_on_the_screen_leaves_the_clock_in_next() {
        use seraphim_core::show::{Now, Screen, Section};
        let now = Now {
            unix: 1_000,
            local_secs: 0,
        };
        let mut s = Screen::default();
        ScreenEdit::StartPause.apply(&mut s, now);
        s.to_preview(Section::Timer);
        let next = seraphim_core::show::ClockMode::Minutes { secs: 300 };
        ScreenEdit::Clock(Some(next)).apply(&mut s, now);
        let waits = s.clock.clone();
        ScreenEdit::OnScreen(Box::new(ScreenEdit::StartPause)).apply(&mut s, now);
        assert_eq!(s.clock, waits);
        assert!(s.on_air.clock.as_ref().is_some_and(|c| !c.running()));
    }

    fn key(n: u32) -> MonitorKey {
        MonitorKey::new("DEL", 1, Some(n), None, "")
    }

    #[test]
    fn the_panel_follows_the_selection() {
        // Opened for 1, then 2 selected: it shows 2; with nothing selected, 1. Pinning
        // only keeps it on top.
        let w = PatternWindowState {
            on_top: true,
            last: Some(key(1)),
            docked: false,
            quiet: false,
        };
        let two = key(2);
        assert_eq!(w.target(Some(&two)), Some(&two));
        assert_eq!(w.target(None), Some(&key(1)));
    }

    #[test]
    fn docked_from_the_window_floating_from_the_widget() {
        let opened = |before: Option<&PatternWindowState>, widget| {
            PatternWindowState::opened(before, key(1), widget)
        };
        assert!(opened(None, false).docked, "the full window docks it");
        assert!(!opened(None, true).docked, "the widget floats it");
        // Floated by hand, opened again for another monitor: still floating.
        let floating = PatternWindowState {
            docked: false,
            ..opened(None, false)
        };
        assert!(!opened(Some(&floating), false).docked);
        // Docked, then opened from the widget: it floats (the widget can't dock it).
        assert!(!opened(Some(&opened(None, false)), true).docked);
        // Pinning carries over.
        let pinned = PatternWindowState {
            on_top: true,
            ..opened(None, true)
        };
        assert!(opened(Some(&pinned), true).on_top);
    }
}

/// A change to one screen's layers, from the pattern window or a shortcut.
#[derive(Debug, Clone, PartialEq)]
pub enum ScreenEdit {
    /// Show a clock or countdown (stopped), or take it away.
    Clock(Option<seraphim_core::show::ClockMode>),
    /// Start, or pause / resume, the countdown; with no timer set, start the default
    /// countdown (`ClockMode::DEFAULT_COUNTDOWN`).
    StartPause,
    /// Back to the full length, stopped (a stopwatch: to 0:00, its laps gone).
    Reset,
    /// A running stopwatch's lap: the time since the last one.
    Lap,
    /// Adds seconds to the countdown (negative: takes them off).
    Adjust(i64),
    Message(String),
    Mask(Option<seraphim_core::show::Mask>),
    /// The mask's bars white (true) or black.
    MaskWhite(bool),
    /// The ground round the media white (true) or black.
    MediaWhite(bool),
    /// The timer's ground white (true, its white ink black) or black.
    TimerWhite(bool),
    /// Show the chosen picture as media, or take it away.
    Media(bool),
    /// A section to Preview (true; the screen keeps what it shows and the section starts
    /// empty), or Live (what waits in it goes on the screen).
    Stage(seraphim_core::show::Section, bool),
    /// Every section to Preview, or every one Live.
    StageAll(bool),
    /// A section back as it started (nothing set), in Preview.
    Clear(seraphim_core::show::Section),
    /// Everything waiting in Preview gone; the Live sections stay.
    ClearPreview,
    /// A section off the screen and Live, what waits in Next too (a script's `off`, No
    /// Pattern): [`seraphim_core::show::Screen::switch_off`].
    SwitchOff(seraphim_core::show::Section),
    /// Clear All: every section emptied and in Preview, what waits in Preview too, the
    /// whites back to black; Black stays.
    ClearAll,
    /// A change to the clock (or message) the screen shows, while another may wait in Next.
    OnScreen(Box<ScreenEdit>),
}

impl ScreenEdit {
    fn apply(&self, s: &mut seraphim_core::show::Screen, now: seraphim_core::show::Now) {
        use seraphim_core::show::Clock;
        match self {
            ScreenEdit::Clock(None) => s.clock = None,
            ScreenEdit::Clock(Some(mode)) => {
                let mut c = Clock::new(*mode);
                // The clock runs at once; a countdown or stopwatch waits for Start.
                if *mode == seraphim_core::show::ClockMode::Clock {
                    c.start(now);
                }
                s.clock = Some(c);
            }
            ScreenEdit::StartPause => match &mut s.clock {
                Some(c) => c.toggle_pause(now),
                // Nothing set: the default countdown, running.
                None => {
                    let mut c = Clock::new(seraphim_core::show::ClockMode::DEFAULT_COUNTDOWN);
                    c.start(now);
                    s.clock = Some(c);
                }
            },
            ScreenEdit::Reset => {
                if let Some(c) = &mut s.clock {
                    c.reset();
                }
            }
            ScreenEdit::Lap => {
                if let Some(c) = &mut s.clock {
                    c.lap(now);
                }
            }
            ScreenEdit::Adjust(secs) => {
                if let Some(c) = &mut s.clock {
                    c.adjust(*secs, now);
                }
            }
            ScreenEdit::Message(m) => s.message.clone_from(m),
            ScreenEdit::Mask(m) => s.mask = *m,
            ScreenEdit::MaskWhite(white) => s.mask_white = *white,
            ScreenEdit::MediaWhite(white) => s.media_white = *white,
            ScreenEdit::TimerWhite(white) => s.timer_white = *white,
            ScreenEdit::Stage(section, true) => s.to_preview(*section),
            ScreenEdit::Stage(section, false) => s.go_live(*section),
            ScreenEdit::StageAll(staged) => s.stage_all(*staged),
            ScreenEdit::Clear(section) => s.clear(*section),
            ScreenEdit::OnScreen(edit) if s.staged.timer => {
                let swap = |s: &mut seraphim_core::show::Screen| {
                    std::mem::swap(&mut s.clock, &mut s.on_air.clock);
                    std::mem::swap(&mut s.message, &mut s.on_air.message);
                };
                swap(s);
                edit.apply(s, now);
                swap(s);
            }
            ScreenEdit::OnScreen(edit) => edit.apply(s, now),
            ScreenEdit::ClearPreview => s.clear_preview(),
            ScreenEdit::SwitchOff(section) => s.switch_off(*section),
            ScreenEdit::ClearAll => {
                // Every section empty and in Preview, as a new screen with Preview on
                // has it; with Preview off, the caller puts them back Live.
                s.keep_only_blackout();
                s.stage_all(true);
            }
            ScreenEdit::Media(on) => {
                s.media = on.then(seraphim_core::show::Media::picked);
            }
        }
    }
}

/// Nicknames and physical sizes from `seraphim.conf.toml`, per monitor.
fn apply_prefs(settings: &Settings, monitors: &mut [Monitor]) {
    for m in monitors {
        let p = settings.monitors.get(&m.key.id());
        m.nickname = p.and_then(|p| p.nickname.clone());
        m.size_override_mm = p.and_then(|p| p.size_mm);
    }
}

pub fn window_level(pinned: bool) -> WindowLevel {
    if pinned {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}

fn hwnd_of(cc: &eframe::CreationContext<'_>) -> Option<Hwnd> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(Hwnd(h.hwnd.get())),
        _ => None,
    }
}

/// `--music-seed <n>` on the command line: every piece of waiting music from seed `n`.
fn music_seed_arg() -> Option<u64> {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == "--music-seed")?;
    let seed = args.get(at + 1)?.parse().ok();
    if seed.is_none() {
        tracing::warn!("--music-seed wants a number; ignored");
    }
    seed
}
