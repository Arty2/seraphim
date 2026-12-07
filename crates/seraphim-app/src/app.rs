//! Top-level state and command dispatch (docs/architecture.md, "Threads and state").
//!
//! Views never change state directly: they return [`Command`]s, which [`SeraphimApp`]
//! applies after the frame is laid out. Settings are written to disk whenever they change.
//! Display information arrives from the watcher thread over a channel.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use egui::{Context, Ui, ViewportCommand, WindowLevel};
use seraphim_core::model::{IRect, Monitor, MonitorKey};
use seraphim_core::paths::DataDirs;
use seraphim_core::profiles::{self, Profile, ProfileStore, Stored};
use seraphim_core::settings::{
    BackgroundPreview, CanvasUnits, CloseButton, InspectorTab, MouseEdges, PreviewQuality,
    Settings, View, WindowGeometry,
};
use seraphim_win::Hwnd;
use seraphim_win::capture::Target;
use seraphim_win::watcher::{Report, Watcher};

use crate::i18n::I18n;
use crate::previews::{self, Previews};
use crate::tray::{Tray, TrayAction};
use crate::{chrome, dialogs, theme, views};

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
    /// The answer to "Save before quitting?".
    Exit(ExitChoice),
    ToggleView,
    TogglePreview,
    ToggleInteractive,
    /// The widget's frame rate.
    SetWidgetFps(u32),
    /// The toolbar's frame rate, and whether it adapts (still screens slow down).
    SetFps(u32, bool),
    ToggleInspector,
    SetInspectorTab(InspectorTab),
    ToggleUnits,
    TogglePin,
    /// Settings → About's Check for Updates: ask now (with the update check on).
    CheckUpdates,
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
    Identify,
    /// The panic eye held: its screens fade out (or back in).
    FadePanic,
    /// Opens a URL or folder with the shell.
    Open(String),
    CopyText(String),
    OpenSettings(bool),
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
    RenameProfile {
        from: String,
        to: String,
    },
    DuplicateProfile(String),
    DeleteProfile(String),
    UpdateProfileFromCurrent(String),
    SetProfileStored(String, Stored),
    ImportProfiles,
    ExportProfiles,
    /// Empty clears the nickname.
    SetNickname(MonitorKey, String),
    /// Physical size override in mm (native orientation); `None` goes back to EDID.
    SetPhysicalSize(MonitorKey, Option<(f64, f64)>),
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
    /// The answer to the audience confirmation (go ahead, or not).
    Confirmed(bool),
    /// The panic eye: black out the audience screens (or all), or bring them back.
    Panic,
    /// The pattern window: open (for a monitor), or closed.
    OpenPatternWindow(Option<MonitorKey>),
    /// The pattern window's pin: keep its monitor, or follow the selection.
    PinPatternWindow(bool),
    /// The pattern window docked beside the Inspector, or floating in its own window.
    DockPatternWindow(bool),
    /// Picks a picture for the media layer and copies it into `images\`.
    ChoosePatternImage,
    /// Uses a picture from the recent list.
    UseRecentImage(String),
    /// Shows a camera as the media (by its name), or none.
    UseCamera(Option<String>),
    /// Shows a web video (a YouTube link, say) as the media.
    UseLink(String),
    /// Downloads a link (streaming it meanwhile) into the recent media.
    DownloadLink(String),
    /// The size cameras are asked for (`None`: their own).
    SetCameraSize(Option<(u32, u32)>),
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
    /// Plays soundboard button n (0-based), once.
    PlaySound(usize),
    /// Ctrl+Shift+digit on a soundboard button: a playlist's entry before (a stream, a
    /// single sound: stop).
    SoundBack(usize),
    /// Ctrl+0: fade out whatever the soundboard plays.
    StopSounds,
    /// A soundboard button's Stop: fades it out if it plays.
    StopSound(usize),
    /// A soundboard button's Loop, on or off: it plays again from the start when it ends.
    SetLooping(usize, bool),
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
    /// Removes one staged change (× in the Staged list).
    Unstage(seraphim_core::staging::Change),
    DiscardStaged,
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
    before: Vec<seraphim_core::staging::MonitorSetup>,
    /// What was applied: staged again if it's reverted, so nothing staged is lost.
    applied: Vec<seraphim_core::staging::MonitorSetup>,
    pub deadline: std::time::Instant,
    pub description: String,
}

/// How often Seraphim samples its own CPU and memory use.
const USAGE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// Facts from startup, shown in Settings → Debug.
pub struct Startup {
    /// Started by Windows (`--tray`): the window starts hidden, in the tray.
    pub in_tray: bool,
    pub dirs: DataDirs,
    /// How `seraphim.conf` was read.
    pub settings_load: String,
    /// Values fixed while reading it.
    pub settings_fixes: Vec<String>,
    /// False when saving would destroy a file Seraphim couldn't read or keep a copy of
    /// (`LoadOutcome::may_overwrite`): settings then last for this session only.
    pub settings_writable: bool,
    /// `--demo`: made-up monitors, nothing read from or done to the system.
    pub demo: Option<crate::demo::DemoRun>,
    /// Marks this as the one running Seraphim (none in demo mode, or if the check failed).
    pub instance: Option<seraphim_win::instance::SingleInstance>,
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
    /// Last known window placement, written to settings on exit only (not while dragging).
    live_geometry: Option<WindowGeometry>,
    pub maximized: bool,
    hidden: bool,
    /// In widget mode: the full window's place to go back to.
    pub widget: Option<WidgetRestore>,
    /// The widget's last size (points), for next time in this session.
    widget_size: egui::Vec2,
    pub profiles: Vec<Profile>,
    profile_store: ProfileStore,
    /// When `seraphim.conf` was last written.
    last_save: Option<std::time::Instant>,
    /// Each screen's output window (pattern, or clock over media), by display name; open
    /// while the screen's layers take the screen (see `Screen::takes_input`).
    outputs: std::collections::HashMap<String, Output>,
    /// Each screen's mask bars (click-through black windows), by display name.
    masks: std::collections::HashMap<String, Vec<seraphim_win::overlay::Blackout>>,
    pattern_tx: std::sync::mpsc::Sender<seraphim_win::pattern::PatternEvent>,
    pattern_rx: Receiver<seraphim_win::pattern::PatternEvent>,
    /// Requests from `seraphim-cli`, with where to send each answer.
    control_rx: Option<Receiver<ControlRequest>>,
    /// The media's picture, decoded.
    pub pattern_image: Option<PatternImage>,
    pattern_image_tried: bool,
    /// The media when it's a video: its file name in `images\`.
    pub pattern_video: Option<String>,
    /// Whether mpv, and yt-dlp for web video, are installed (looked for at startup): links
    /// and cameras play only with mpv.
    pub mpv: bool,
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
    pub cameras: std::sync::Arc<std::sync::Mutex<Option<Vec<String>>>>,
    /// The video is paused (on every screen that shows it).
    pub video_paused: bool,
    /// "This video can't play" has been said for the current video.
    video_fail_told: bool,
    /// Pictures and videos chosen or dropped, to use on the next frame.
    imports_tx: std::sync::mpsc::Sender<Imported>,
    imports_rx: Receiver<Imported>,
    hotkeys: Option<crate::hotkeys::Hotkeys>,
    /// Find My Mouse hooks, running with `find_mouse_cfg` (None: off, demo, or failed).
    find_mouse: Option<seraphim_win::findmouse::FindMouse>,
    find_mouse_cfg: Option<seraphim_core::settings::FindMouseSettings>,
    /// The Find My Mouse ring on the tile previews, while it's up.
    pub mouse_ring: Option<seraphim_core::findmouse::Ring>,
    pub profiles_open: bool,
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
    pub staged_open: bool,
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
    /// Task Manager is open: blackouts are hidden and can't be added (PLAN.md §1).
    pub task_manager: bool,
    task_manager_checked: Option<std::time::Instant>,
    /// Update check answers (`None` while it's off).
    update_rx: Option<seraphim_win::update::UpdateCheck>,
    /// A newer release than this build, if one was found.
    pub update: Option<seraphim_core::update::Release>,
    /// How the last check went, for Settings → Debug.
    pub update_status: String,
    /// Other apps' windows, topmost first, for Interactive mode (refreshed while it's on).
    pub windows: Vec<seraphim_win::winlist::TopWindow>,
    /// Demo mode: a made-up window moved, so the drawn desktops need drawing again.
    demo_redraw: bool,
    windows_at: Option<std::time::Instant>,
    /// `--demo --screenshots`: the walk through the views.
    pub shots: Option<crate::demo::Shots>,
    /// The screenshot walk: what the Show panel opens or scrolls to for its picture.
    pub demo_focus: Option<crate::demo::Focus>,
    #[cfg(feature = "apply")]
    pub pending: Option<Pending>,
    /// Applied changes kept for Undo (Settings → Safety), in `history.json`.
    pub history: seraphim_core::history::History,
    /// What each screen shows and which ones the audience sees (`show.json`).
    pub show: seraphim_core::show::Show,
    /// What's on disk, to save when `show` changes.
    show_saved: seraphim_core::show::Show,
    /// The saved show has been put back on the screens (once, after the first reading).
    show_restored: bool,
    /// `show.json` may be written (false when one is there that couldn't be read).
    show_writable: bool,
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
    /// The recent pictures' files found gone, from the worker that looked.
    recent_gone: Option<Receiver<Vec<String>>>,
    /// The second the countdowns were last checked for their warning and zero.
    bells_checked: Option<i64>,
    /// A Stop under way: when its fade to black ends, and the screens to take the media
    /// off.
    video_stopping: Option<(std::time::Instant, Vec<String>)>,
    /// Seraphim was last put above its overlays (its window on a covered screen).
    above_overlays: bool,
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
    /// The capture exclusion last set on the window (Settings → Window & Tray).
    capture_excluded: Option<bool>,
    /// The accent the style was last built with.
    accent_applied: Option<seraphim_core::settings::Accent>,
    /// Output windows fading out before they close, and when they're done.
    closing_outputs: Vec<(std::time::Instant, Output)>,
    /// A mute fading out: when the sound reaches nothing, and the level to keep for
    /// unmuting (`fade_mute`).
    mute_after: Option<(std::time::Instant, f32)>,
    /// The level an unmute fades back to.
    unmute_to: Option<f32>,
    /// Set while the mute fade itself changes the sound (so that isn't taken as the user
    /// changing it, which would cancel the fade).
    mute_fading_step: bool,
    /// An unmute fading in: until when, and the level it's going to.
    unmuting: Option<(std::time::Instant, f32)>,
    /// Started in the tray (`--tray`): the window is hidden once eframe has shown it
    /// after the first frame.
    hide_after_first_frame: bool,
    /// Seraphim's main window in desktop pixels, for the marker in previews.
    pub self_rect: Option<IRect>,
    pub previews: Previews,
    audio: Option<seraphim_win::audio::Audio>,
    /// DDC/CI reader (read-only until M4).
    ddc: Option<seraphim_win::ddc::Ddc>,
    /// Latest DDC/CI values, by `MonitorKey::id()`.
    pub ddc_state: std::collections::HashMap<String, seraphim_core::ddc::DdcState>,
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

        let (tx, reports) = channel();
        let repaint = ctx.clone();
        let watcher = (!demo)
            .then(|| {
                Watcher::start(move |report| {
                    let _ = tx.send(report);
                    repaint.request_repaint();
                })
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
        let (downloads_tx, downloads_rx) = channel();

        let profile_store = ProfileStore::new(startup.dirs.profiles());
        let (loaded_profiles, profile_errors) = profile_store.load_all();
        for e in &profile_errors {
            tracing::warn!("profile not loaded: {}", crate::redact::text(e));
        }
        tracing::info!("{} profile(s)", loaded_profiles.len());

        let (pattern_tx, pattern_rx) = channel();
        let (imports_tx, imports_rx) = channel();
        // seraphim-cli's requests: answered on the UI thread, where the state is. Demo
        // mode answers on a pipe of its own (`seraphim-cli --demo`), for test runs.
        let control_rx = Some({
            let (tx, rx) = channel::<ControlRequest>();
            let wake = ctx.clone();
            let served = seraphim_win::control::serve(demo, move |line| {
                use seraphim_core::control::{Envelope, Reply};
                let reply = match serde_json::from_str::<Envelope>(line) {
                    Ok(e) if e.version == seraphim_core::control::VERSION => {
                        // A screenshot is drawn and saved before its answer: more time.
                        let wait = if matches!(
                            e.request,
                            seraphim_core::control::Request::Screenshot { .. }
                        ) {
                            SCREENSHOT_REPLY_WAIT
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
            tracing::warn!("show.json couldn't be read or moved aside; it won't be saved over");
        }
        let show_writable = show_loaded.writable;
        let show = show_loaded.show;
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
        let mut app = Self {
            saved,
            settings,
            settings_path,
            startup,
            i18n,
            tray,
            settings_open: false,
            live_geometry,
            maximized: false,
            hidden: in_tray,
            widget: None,
            widget_size: egui::vec2(420.0, 200.0),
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
            closing_outputs: Vec::new(),
            mute_after: None,
            unmute_to: None,
            mute_fading_step: false,
            unmuting: None,
            hide_after_first_frame: in_tray,
            self_rect: None,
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
            ddc: (!demo)
                .then(|| {
                    let repaint = ctx.clone();
                    seraphim_win::ddc::Ddc::start(move || repaint.request_repaint())
                        .inspect_err(|e| tracing::error!("DDC/CI thread: {e}"))
                        .ok()
                })
                .flatten(),
            ddc_state: std::collections::HashMap::new(),
            profiles: loaded_profiles,
            profile_store,
            last_save: None,
            outputs: std::collections::HashMap::new(),
            masks: std::collections::HashMap::new(),
            pattern_tx,
            pattern_rx,
            control_rx,
            pattern_image: None,
            pattern_image_tried: false,
            pattern_video: None,
            mpv: mpv_exe.is_some(),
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
            save_as_open: false,
            exit_prompt: false,
            quit_confirmed: false,
            quit_after_save: false,
            staging: seraphim_core::staging::Staging::default(),
            restage: None,
            joins: Vec::new(),
            spanned: std::collections::HashMap::new(),
            seams: Vec::new(),
            overlapped: Vec::new(),
            staged_open: false,
            shots: None,
            demo_focus: None,
            update_rx: None,
            update: None,
            update_status: "not checked".to_owned(),
            windows: Vec::new(),
            windows_at: None,
            demo_redraw: false,
            blackouts: std::collections::HashMap::new(),
            fading_out: Vec::new(),
            last_foreground: None,
            task_manager: false,
            task_manager_checked: None,
            #[cfg(feature = "apply")]
            pending: None,
            history,
            show_saved: show.clone(),
            show,
            show_restored: false,
            show_writable,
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
            video_stopping: None,
            bells_checked: None,
            recent_checked: false,
            recent_gone: None,
            demo_restore: std::collections::HashMap::new(),
            confirm: None,
            history_open: false,
            staged_profile: None,
            #[cfg(feature = "apply")]
            apply_error: None,
        };
        if demo {
            crate::demo::load(&mut app, ctx);
        } else {
            app.sync_update_check(ctx);
        }
        app
    }

    /// Seraphim's own CPU and memory use, latest reading.
    pub fn usage(&self) -> Option<seraphim_core::usage::Usage> {
        self.usage.as_ref()?.latest()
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

    pub fn dispatch(&mut self, ctx: &Context, cmd: Command) {
        seraphim_win::freeze::doing(&crate::freeze::command_name(&cmd));
        let ui = &mut self.settings.ui;
        match cmd {
            Command::ToggleView => {
                ui.view = match ui.view {
                    View::Graphical => View::Tabular,
                    View::Tabular => View::Graphical,
                }
            }
            Command::TogglePreview => ui.preview = !ui.preview,
            Command::ToggleInteractive => {
                // The widget is all previews, whatever the full window's view and Preview.
                if self.widget.is_some() || (ui.preview && ui.view == View::Graphical) {
                    ui.interactive = !ui.interactive;
                }
            }
            Command::SetWidgetFps(fps) => self.settings.preview.widget_fps = fps,
            Command::SetFps(fps, adaptive) => {
                ui.fps = fps;
                ui.fps_adaptive = adaptive;
            }
            Command::ToggleInspector => {
                if ui.view == View::Graphical {
                    ui.inspector = !ui.inspector;
                }
            }
            Command::SetInspectorTab(tab) => ui.inspector_tab = tab,
            Command::ToggleUnits => {
                ui.canvas_units = match ui.canvas_units {
                    CanvasUnits::Pixels => CanvasUnits::Physical,
                    CanvasUnits::Physical => CanvasUnits::Pixels,
                }
            }
            Command::TogglePin => {
                ui.pinned = !ui.pinned;
                self.restack(ctx);
            }
            Command::CheckUpdates => {
                if self.settings.window.check_updates && !self.is_demo() {
                    let repaint = ctx.clone();
                    self.update_status = "checking".to_owned();
                    self.update_rx = seraphim_win::update::start(
                        seraphim_core::update::REPO,
                        std::time::Duration::ZERO,
                        std::time::Duration::from_secs(24 * 60 * 60),
                        move || repaint.request_repaint(),
                    )
                    .inspect_err(|e| tracing::warn!(error = %e, "update check thread"))
                    .ok();
                }
            }
            Command::StartWindowDrag => ctx.send_viewport_cmd(ViewportCommand::StartDrag),
            Command::BeginResize(dir) => ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir)),
            // Always a way out: no minimizing onto a blacked-out screen.
            Command::Minimize if self.minimize_blocked() => {}
            Command::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            Command::ToggleBlackout(gdi) => self.toggle_blackout(ctx, gdi),
            Command::FadeBlackout(gdi) => self.fade_blackout(ctx, gdi),
            Command::BlackoutOthers(keep, on) => {
                let others: Vec<String> = self
                    .others_than(&keep)
                    .into_iter()
                    .filter(|g| self.is_blacked_out(g) != on)
                    .collect();
                for g in others {
                    self.fade_blackout(ctx, g);
                }
            }
            Command::FocusWindow(hwnd) => {
                if self.is_demo() {
                    // Bring it to the front of the made-up list.
                    if let Some(i) = self.windows.iter().position(|w| w.hwnd == hwnd) {
                        let w = self.windows.remove(i);
                        self.windows.insert(0, w);
                    }
                    self.demo_redraw = true;
                } else {
                    seraphim_win::winlist::focus(hwnd);
                }
                self.windows_at = None;
            }
            Command::RunPreferred(hwnd)
                if self
                    .settings
                    .window_actions
                    .preferred(&self.window_exe(hwnd))
                    == seraphim_core::winactions::Preferred::MaximizeRestore
                    && self.span_window(hwnd, seraphim_win::winlist::WindowCommand::Maximize) =>
            {
                self.windows_at = None;
            }
            Command::RunPreferred(hwnd) => {
                let exe = self.window_exe(hwnd);
                let preferred = self.settings.window_actions.preferred(&exe);
                if self.is_demo() {
                    self.demo_window(hwnd, preferred.into());
                } else {
                    seraphim_win::winlist::run_preferred(hwnd, preferred);
                }
                self.windows_at = None;
            }
            Command::Window(hwnd, cmd) if self.span_window(hwnd, cmd) => {
                self.windows_at = None;
            }
            Command::Window(hwnd, cmd) => {
                if self.is_demo() {
                    self.demo_window(hwnd, cmd);
                } else {
                    seraphim_win::winlist::run(hwnd, cmd);
                }
                self.windows_at = None;
            }
            Command::SetPreferred(exe, preferred) => {
                self.settings.window_actions.set_preferred(&exe, preferred);
            }
            Command::MinimizeAll(on) => {
                self.all_windows_on(on, seraphim_win::winlist::WindowCommand::Minimize);
            }
            Command::RestoreAll(on) => {
                self.all_windows_on(on, seraphim_win::winlist::WindowCommand::Restore);
            }
            Command::MoveWindow { hwnd, dx, dy } => {
                if self.is_demo() {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.hwnd == hwnd) {
                        w.rect.x += dx;
                        w.rect.y += dy;
                    }
                    self.demo_redraw = true;
                } else {
                    seraphim_win::winlist::move_by(hwnd, dx, dy);
                }
                self.windows_at = None;
            }
            // A question is waiting: nothing else that would need one goes ahead meanwhile.
            Command::SendWindow { .. } if self.confirm.is_some() => {}
            Command::SendWindow {
                hwnd,
                rect,
                unasked: false,
            } if self.settings.safety.warn_audience_drop
                && self.confirm.is_none()
                && self.lands_on_audience(rect) =>
            {
                self.confirm = Some(Confirm::Send { hwnd, rect });
            }
            Command::Confirmed(go) => {
                let asked = self.confirm.take();
                match asked {
                    Some(Confirm::Send { hwnd, rect }) if go => {
                        // Through the normal path, with the question answered.
                        self.dispatch(
                            ctx,
                            Command::SendWindow {
                                hwnd,
                                rect,
                                unasked: true,
                            },
                        );
                    }
                    #[cfg(feature = "apply")]
                    Some(Confirm::Apply) if go => self.apply_staged(true),
                    _ => {}
                }
            }
            Command::SendWindow { hwnd, rect, .. } => {
                if self.is_demo() {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.hwnd == hwnd) {
                        w.rect = rect;
                    }
                    self.demo_redraw = true;
                } else {
                    // Sent to another monitor: brought forward there, and, if asked, its
                    // app's preferred action run (PowerPoint presents where it lands).
                    let preferred = self
                        .settings
                        .window_actions
                        .preferred(&self.window_exe(hwnd));
                    let then = match preferred {
                        seraphim_core::winactions::Preferred::Keys(k)
                            if self.settings.window_actions.run_on_send =>
                        {
                            Some(seraphim_win::winlist::WindowCommand::Keys(k))
                        }
                        _ => None,
                    };
                    // Onto the monitor Seraphim is on: behind Seraphim, or, with Seraphim
                    // maximized there, in front but restored.
                    let mine = self.self_rect.zip(self.hwnd).filter(|(me, _)| {
                        let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
                        let (mx, my) = (me.x + me.w / 2, me.y + me.h / 2);
                        self.monitors().iter().any(|m| {
                            m.mirror_of.is_none()
                                && m.rect.contains(cx, cy)
                                && m.rect.contains(mx, my)
                        })
                    });
                    match mine {
                        Some((_, me)) => seraphim_win::winlist::send_beside(
                            hwnd,
                            rect,
                            me.0,
                            self.maximized,
                            then,
                        ),
                        None => seraphim_win::winlist::move_all(vec![(hwnd, rect)], true, then),
                    }
                }
                self.windows_at = None;
            }
            Command::BringWindowsHere(to) => self.bring_windows_here(to),
            Command::ToggleMaximize => {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!self.maximized))
            }
            Command::WidgetMode => {
                if self.widget.is_some() {
                    self.exit_widget(ctx);
                } else {
                    self.enter_widget(ctx);
                }
            }
            Command::ShowWindow => {
                // The tray icon restores the full window (mockup 11).
                if self.widget.is_some() {
                    self.exit_widget(ctx);
                }
                self.hidden = false;
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            Command::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Command::Exit(choice) => {
                self.exit_prompt = false;
                match choice {
                    ExitChoice::Save => match self.active_profile().map(|p| p.name.clone()) {
                        Some(name) => {
                            if self.save_profile(&name) {
                                self.quit_now(ctx);
                            }
                        }
                        None => {
                            self.quit_after_save = true;
                            self.save_as_open = true;
                        }
                    },
                    ExitChoice::Discard => self.quit_now(ctx),
                    ExitChoice::Cancel => {}
                }
            }
            Command::Select(key) => self.selected = Some(key),
            // A toggle: on until clicked again. The demo marks its tiles instead.
            Command::Identify if self.identifying() => {
                self.identify = None;
                self.identify_demo = false;
            }
            Command::Identify if self.is_demo() => self.identify_demo = true,
            Command::Identify => {
                let monitors = self.monitors();
                // Screens staged to stop duplicating still show the desktop they copy:
                // their label carries a map of where they'll go instead.
                let mut maps = self.staging.extend_maps(monitors);
                let labels = monitors
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let scale = m.scale_pct.unwrap_or(100);
                        // Mirrored screens show the same desktop: put their boxes side
                        // by side instead of on top of each other.
                        let before =
                            monitors[..i].iter().filter(|o| o.rect == m.rect).count() as i32;
                        let step = 220 * i32::from(scale) / 100;
                        let mut rect = m.rect;
                        rect.x += before * step * seraphim_win::overlay::LABEL_WIDTH;
                        // The nickname over the model, or the model over the resolution.
                        let model = m.model();
                        let map = maps
                            .iter()
                            .position(|e| e.own == m.number)
                            .map(|i| maps.swap_remove(i).screens);
                        let title = m.nickname.clone().unwrap_or_else(|| model.clone());
                        // What its tile says: model, size, port and card; the mode; color.
                        let (mode, colour) = crate::specs::tile_lines(&self.i18n, m);
                        let lines = if map.is_some() {
                            vec![self.i18n.t("identify-extends")]
                        } else {
                            vec![crate::specs::subtitle(&self.i18n, m), mode, colour]
                        };
                        seraphim_win::overlay::Label {
                            number: m.number,
                            title,
                            lines,
                            primary: m.primary,
                            audience: self.show.is_audience(&m.key.id()),
                            rect,
                            scale_pct: scale,
                            border: before == 0,
                            map,
                        }
                    })
                    .collect();
                self.identify = seraphim_win::overlay::identify(labels);
            }
            Command::Open(target) => seraphim_win::shell::open(&target),
            Command::CopyText(text) => ctx.copy_text(text),
            Command::OpenSettings(open) => self.settings_open = open,
            Command::OpenSettingsAt(section) => {
                // Settings opens at the remembered section.
                self.settings.ui.settings_section = section;
                self.settings_open = true;
            }
            Command::UpdateSettings(new) => {
                if new.window.start_with_windows != self.settings.window.start_with_windows
                    && !self.is_demo()
                {
                    seraphim_win::shell::set_autostart(new.window.start_with_windows);
                }
                let history_size = new.safety.history_size as usize;
                self.settings = *new;
                seraphim_win::sync_audio::set_offset_ms(self.settings.test_pattern.sync_offset_ms);
                self.reapply_prefs();
                let trimmed = history_size < self.history.len();
                self.history.set_max(history_size);
                if trimmed {
                    self.save_history();
                }
            }
            // Any other change to the sound while a mute fades out cancels it (the fade's
            // own steps come through `fade_mute` / `finish_mute`, flagged).
            // Unmuted another way (the keyboard's Mute key) mid-fade: back to the level
            // from before, as Seraphim's own unmute.
            Command::SetMute(false) if self.mute_after.is_some() && !self.mute_fading_step => {
                self.fade_mute(ctx, false);
            }
            c @ (Command::SetVolume(_) | Command::RampVolume(_))
                if self.mute_after.is_some() && !self.mute_fading_step =>
            {
                self.mute_after = None;
                self.unmute_to = None;
                self.mute_fading_step = true;
                self.dispatch(ctx, c);
                self.mute_fading_step = false;
            }
            Command::SetVolume(v) => {
                if let Some(a) = &self.audio {
                    a.set_volume(v);
                }
                // Show it at once, and keep it over reports that predate it.
                let output = self.audio_state.as_ref().and_then(|s| s.default_id.clone());
                self.audio_requested
                    .volume(v, output.as_deref(), std::time::Instant::now());
                if let Some(s) = &mut self.audio_state {
                    s.volume = v;
                }
            }
            Command::RampVolume(v) => {
                // Reports during the fade are the fade itself: let them through.
                self.audio_requested.clear();
                match &self.audio {
                    Some(a) => a.ramp_volume(v, self.settings.test_pattern.fade_ms),
                    None => {
                        if let Some(s) = &mut self.audio_state {
                            s.volume = v;
                        }
                    }
                }
            }
            Command::FadeMute(mute) => self.fade_mute(ctx, mute),
            Command::SetMute(m) => {
                if let Some(a) = &self.audio {
                    a.set_mute(m);
                }
                let output = self.audio_state.as_ref().and_then(|s| s.default_id.clone());
                self.audio_requested
                    .muted(m, output.as_deref(), std::time::Instant::now());
                if let Some(s) = &mut self.audio_state {
                    s.muted = m;
                }
            }
            Command::SetOutput(id) => {
                // The new output has its own volume.
                self.audio_requested.clear();
                if self.is_demo()
                    && let Some(s) = &mut self.audio_state
                {
                    s.default_id = Some(id.clone());
                }
                if let Some(a) = &self.audio {
                    a.set_default(&id);
                }
            }
            Command::ResetSettings => {
                let keep_ui = self.settings.ui.clone();
                let keep_version = self.settings.last_seen_version.clone();
                // Nicknames and sizes belong to the monitors, not to the settings.
                let keep_monitors = self.settings.monitors.clone();
                if self.settings.window.start_with_windows && !self.is_demo() {
                    seraphim_win::shell::set_autostart(false);
                }
                // The Sync click's offset lives beside the settings too: back to 0 with them.
                seraphim_win::sync_audio::set_offset_ms(0);
                let had_image = !self.settings.test_pattern.image.is_empty();
                self.settings = Settings {
                    ui: keep_ui,
                    last_seen_version: keep_version,
                    monitors: keep_monitors,
                    ..Settings::default()
                };
                tracing::info!("settings reset to defaults");
                self.reapply_prefs();
                // No picture is chosen any more: open patterns stop showing the old one.
                if had_image {
                    self.pattern_image = None;
                    self.pattern_image_tried = false;
                    self.pattern_video = None;
                    self.video_paused = false;
                    self.video_fail_told = false;
                    self.reopen_patterns(ctx);
                }
                let history_size = self.settings.safety.history_size as usize;
                let trimmed = history_size < self.history.len();
                self.history.set_max(history_size);
                if trimmed {
                    self.save_history();
                }
            }
            Command::SaveProfile => match self.active_profile().map(|p| p.name.clone()) {
                Some(name) => {
                    self.save_profile(&name);
                }
                None => self.save_as_open = true,
            },
            Command::OpenSaveAs(open) => {
                self.save_as_open = open;
                if !open {
                    // Save As cancelled: so is quitting after it.
                    self.quit_after_save = false;
                }
            }
            Command::SaveProfileAs(name) => {
                let existing: Vec<&str> = self.profiles.iter().map(|p| p.name.as_str()).collect();
                let name = profiles::unique_name(&name, &existing);
                // Quitting after it is for this Save As only, saved or not.
                let then_quit = std::mem::take(&mut self.quit_after_save);
                if self.save_profile(&name) && then_quit {
                    self.quit_now(ctx);
                }
                self.save_as_open = false;
            }
            Command::SelectProfile(name) => {
                self.undo_into_history = 0;
                self.settings.ui.profile.clone_from(&name);
                self.load_profile(&name);
            }
            Command::OpenProfiles(open) => self.profiles_open = open,
            Command::RenameProfile { from, to } => {
                let to = to.trim().to_owned();
                let taken = self
                    .profiles
                    .iter()
                    .any(|p| p.name != from && p.name.eq_ignore_ascii_case(&to));
                if to.is_empty() || taken || to == from {
                    return;
                }
                if let Some(i) = self.profiles.iter().position(|p| p.name == from) {
                    let mut p = self.profiles[i].clone();
                    p.name.clone_from(&to);
                    // Only what's on disk changes the list.
                    if let Err(e) = self.profile_store.rename(&from, &p) {
                        self.profile_error("profile-save-failed", &from, &e);
                        return;
                    }
                    self.profiles[i] = p;
                    if self.settings.ui.profile == from {
                        self.settings.ui.profile = to;
                    }
                    self.sort_profiles();
                }
            }
            Command::DuplicateProfile(name) => {
                let existing: Vec<&str> = self.profiles.iter().map(|p| p.name.as_str()).collect();
                if let Some(p) = self.profiles.iter().find(|p| p.name == name) {
                    let mut copy = p.clone();
                    copy.name = profiles::unique_name(&name, &existing);
                    self.store_profile(copy);
                }
            }
            Command::DeleteProfile(name) => {
                // Only what's gone from disk leaves the list.
                if let Err(e) = self.profile_store.delete(&name) {
                    self.profile_error("profile-delete-failed", &name, &e);
                    return;
                }
                self.profiles.retain(|p| p.name != name);
                if self.settings.ui.profile == name {
                    self.settings.ui.profile.clear();
                }
            }
            Command::UpdateProfileFromCurrent(name) => {
                self.save_profile(&name);
            }
            Command::SetProfileStored(name, stored) => {
                if let Some(p) = self.profiles.iter().find(|p| p.name == name) {
                    let mut p = p.clone();
                    p.stored = stored;
                    self.store_profile(p);
                }
            }
            Command::ImportProfiles => self.import_profiles(),
            Command::ExportProfiles => self.export_profiles(),
            Command::SetNickname(key, name) => {
                let name: String = name
                    .trim()
                    .chars()
                    .take(seraphim_core::settings::NICKNAME_MAX)
                    .collect();
                let prefs = self.settings.monitors.entry(key.id()).or_default();
                prefs.nickname = Some(name).filter(|n| !n.is_empty());
                self.settings.monitors.retain(|_, p| !p.is_empty());
                self.reapply_prefs();
            }
            Command::ShowPattern { gdi_name, pattern } => self.show_pattern(ctx, gdi_name, pattern),
            Command::Screen(gdi, edit) => {
                let now = seraphim_win::os::now();
                self.edit_screen(ctx, &gdi, |s| edit.apply(s, now));
            }
            Command::ToggleAudience(key) => {
                let id = key.id();
                let on = !self.show.is_audience(&id);
                self.show.set_audience(&id, on);
            }
            Command::Panic => self.panic(ctx, false),
            Command::FadePanic => self.panic(ctx, true),
            #[cfg(feature = "apply")]
            Command::SetDdc(key, code, pct) => {
                let id = key.id();
                if let Some(state) = self.ddc_state.get_mut(&id) {
                    let vcp = match code {
                        0x10 => state.brightness.as_mut(),
                        _ => state.contrast.as_mut(),
                    };
                    if let Some(v) = vcp {
                        // Shown at once; the next reading confirms it.
                        v.current = u32::from(pct) * v.max / 100;
                        if let Some(d) = &self.ddc {
                            d.set(&id, code, v.current);
                        }
                    }
                }
            }
            Command::OpenPatternWindow(target) => {
                let on_top = self.pattern_window.as_ref().is_some_and(|w| w.on_top);
                self.pattern_window = target.map(|k| PatternWindowState {
                    on_top,
                    last: Some(k),
                });
            }
            Command::DockPatternWindow(dock) => self.settings.ui.patterns_docked = dock,
            Command::PinPatternWindow(pin) => {
                if let Some(w) = &mut self.pattern_window {
                    w.on_top = pin;
                }
            }
            Command::ChoosePatternImage => self.choose_pattern_image(ctx),
            Command::UseRecentImage(name) => self.use_recent_image(ctx, &name),
            Command::UseCamera(Some(device)) => {
                // Kept as the media's source (it comes back after a restart), not in the
                // recent list.
                self.settings.test_pattern.image = seraphim_core::video::camera_source(&device);
                self.load_pattern_image(ctx);
                self.reopen_patterns(ctx);
            }
            Command::UseCamera(None) => {
                if seraphim_core::video::camera_of(&self.settings.test_pattern.image).is_some() {
                    self.settings.test_pattern.image.clear();
                    self.load_pattern_image(ctx);
                    self.reopen_patterns(ctx);
                }
            }
            Command::DownloadLink(link) => {
                if let Some(link) = seraphim_core::video::parse_link(&link) {
                    self.download_link(ctx, link);
                }
            }
            Command::SetCameraSize(size) => {
                self.settings.test_pattern.set_camera_size(size);
                // A camera showing now opens again at the new size.
                if seraphim_core::video::camera_of(&self.settings.test_pattern.image).is_some() {
                    self.reopen_patterns(ctx);
                }
            }
            Command::UseLink(link) => {
                if let Some(link) = seraphim_core::video::parse_link(&link) {
                    self.use_recent_image(ctx, &link);
                }
            }
            Command::ListCameras => {
                let list = std::sync::Arc::clone(&self.cameras);
                let wake = ctx.clone();
                let spawned = std::thread::Builder::new()
                    .name("cameras".into())
                    .spawn(move || {
                        let found = seraphim_win::media::cameras();
                        tracing::info!(cameras = found.len(), "cameras listed");
                        if let Ok(mut l) = list.lock() {
                            *l = Some(found);
                        }
                        wake.request_repaint();
                    });
                if let Err(e) = spawned {
                    tracing::warn!(error = %e, "cameras not listed");
                }
            }
            Command::PlaySound(i) => self.press_sound(i, false),
            Command::SoundBack(i) => self.press_sound(i, true),
            Command::StopSounds => self.stop_sounds(),
            Command::StopSound(i) => {
                if self.sound_playing() == Some(i) {
                    self.stop_sounds();
                }
            }
            Command::SetLooping(i, on) => self.settings.sounds.set_looping(i, on),
            Command::ChooseSound(slot) => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        self.i18n.t("filter-sounds"),
                        &[
                            seraphim_core::sounds::SOUND_TYPES,
                            seraphim_core::playlist::PLAYLIST_TYPES,
                        ]
                        .concat(),
                    )
                    .pick_file()
                {
                    self.put_sound(slot, &path);
                }
            }
            Command::SetBellsAtZero(on) => {
                self.settings.sounds.bells_at_zero = on;
                // The marks above the digits change.
                self.reopen_patterns(ctx);
            }
            Command::SetChimeAtWarning(on) => {
                self.settings.sounds.chime_at_warning = on;
                self.reopen_patterns(ctx);
            }
            Command::SetFadeAtZero(on) => self.settings.sounds.fade_at_zero = on,
            Command::SetSoundVolume(pct) => {
                self.settings.sounds.volume_pct = pct.min(100);
                if let Some(s) = &self.sounds {
                    s.set_volume(pct.min(100) as f32 / 100.0);
                }
            }
            Command::RevealMedia => {
                let name = &self.settings.test_pattern.image;
                // A link or a camera isn't in a folder.
                if Self::media_name_ok(name) && !seraphim_core::video::is_stream(name) {
                    seraphim_win::shell::reveal(&self.media_path(name));
                }
            }
            // Each staged edit is one step for Undo (and Ctrl+Z starts over from it).
            Command::StageMove(..)
            | Command::Nudge(..)
            | Command::StagePrimary(..)
            | Command::StageMode(..)
            | Command::StageRotation(..)
            | Command::StageScale(..)
            | Command::StageHdr(..)
            | Command::StageMirror(..)
            | Command::Unstage(..)
            | Command::DiscardStaged
                if std::mem::take(&mut self.undo_into_history) > 0 =>
            {
                self.dispatch(ctx, cmd);
            }
            Command::StageMove(key, x, y) => self.staging.edit(|s| s.set_position(&key, x, y)),
            Command::Nudge(dx, dy) => {
                if let Some(key) = self.selected.clone() {
                    self.staging.edit(|s| s.nudge(&key, dx, dy));
                }
            }
            Command::StagePrimary(key) => self.staging.edit(|s| s.set_primary(&key)),
            Command::StageMode(key, mode) => self.staging.edit(|s| s.set_mode(&key, mode)),
            Command::StageRotation(key, r) => self.staging.edit(|s| s.set_rotation(&key, r)),
            Command::StageScale(key, pct) => self.staging.edit(|s| s.set_scale(&key, pct)),
            Command::StageHdr(key, on) => self.staging.edit(|s| s.set_hdr(&key, on)),
            Command::Join(key, with) => self.set_join(ctx, &key, with),
            Command::SetOverlap(key, px) => {
                if let Some(j) = self.joins.iter_mut().find(|j| j.has(&key)) {
                    j.overlap_px = px;
                }
                self.joins_changed(ctx, &key);
            }
            Command::SetSeam(key, on) => {
                if let Some(j) = self.joins.iter_mut().find(|j| j.has(&key)) {
                    j.seam = on;
                }
                self.joins_changed(ctx, &key);
            }
            Command::SetDesktopOverlap(key, on) => {
                if let Some(j) = self.joins.iter_mut().find(|j| j.has(&key)) {
                    j.desktop = on;
                }
                self.joins_changed(ctx, &key);
            }
            Command::StageMirror(key, of) => {
                self.staging.edit(|s| s.stage_mirror(&key, of));
            }
            Command::Unstage(change) => {
                let monitors = match &self.displays {
                    Displays::Ready(m) => m.as_slice(),
                    _ => &[],
                };
                self.staging.edit(|s| s.revert(&change, monitors));
            }
            Command::DiscardStaged => {
                let monitors = match &self.displays {
                    Displays::Ready(m) => m.as_slice(),
                    _ => &[],
                };
                self.staging.discard(monitors);
                self.staged_open = false;
                self.staged_profile = None;
            }
            Command::Undo => {
                // Staged steps first; past them, the applied changes, one older each time.
                let into_history = self.undo_into_history > 0 || !self.staging.can_undo();
                if !into_history {
                    self.staging.undo();
                } else if self.undo_into_history < self.history.len() {
                    let n = self.undo_into_history;
                    self.dispatch(ctx, Command::UndoHistory(n));
                    self.undo_into_history = n + 1;
                }
            }
            Command::Redo => {
                self.undo_into_history = 0;
                self.staging.redo();
            }
            Command::OpenStaged(open) => {
                self.staged_open = open;
                if open {
                    self.history_open = false;
                }
            }
            Command::OpenHistory(open) => {
                self.history_open = open;
                if open {
                    self.staged_open = false;
                }
            }
            Command::UndoHistory(n) => {
                // From the History list: Ctrl+Z starts over (the Undo key sets it after).
                self.undo_into_history = 0;
                if let Some(e) = self.history.iter().nth(n) {
                    let before = e.before.clone();
                    let missing = self.staging.edit(|s| s.stage_setup(&before));
                    tracing::info!(
                        "undo staged: {} ({missing} display(s) missing)",
                        e.description
                    );
                    self.staged_profile = None;
                    self.history_open = false;
                    self.staged_open = true;
                }
            }
            // The demo's monitors are made up: Apply puts the staged setup in place at
            // once, and their windows (and the primary's icons) go along.
            Command::Apply if self.is_demo() => self.demo_apply(ctx),
            #[cfg(feature = "apply")]
            Command::Apply if self.confirm.is_some() => {}
            #[cfg(feature = "apply")]
            Command::Apply if self.apply_touches_audience() => {
                self.confirm = Some(Confirm::Apply);
            }
            #[cfg(feature = "apply")]
            Command::Apply => {
                self.undo_into_history = 0;
                self.apply_staged(true);
            }
            #[cfg(not(feature = "apply"))]
            Command::Apply => {
                // Without the `apply` feature nothing here changes the displays.
                tracing::info!(
                    "Apply is switched off in this build; {} staged change(s) kept",
                    self.staging.changes(self.monitors()).len()
                );
            }
            #[cfg(feature = "apply")]
            Command::KeepApplied => self.keep_applied(),
            #[cfg(feature = "apply")]
            Command::RevertApplied => self.revert_applied(),
            Command::Typed(t) => self.typed = t,
            Command::StopVideo => self.stop_video(ctx),
            Command::ToggleVideoPause => {
                self.video_paused = !self.video_paused;
                for o in self.outputs.values() {
                    o.win.set_video_paused(self.video_paused);
                }
            }
            Command::SetVideoLoop(on) => {
                self.settings.test_pattern.video_loop = on;
                self.reopen_patterns(ctx);
            }
            Command::SetVideoMuted(on) => {
                self.settings.test_pattern.video_muted = on;
                self.reopen_patterns(ctx);
            }
            Command::SetVideoVolume(pct) => {
                self.settings.test_pattern.video_volume_pct =
                    pct.min(*seraphim_core::settings::VIDEO_VOLUME.end());
                self.reopen_patterns(ctx);
            }
            Command::SetImageScale(pct) => {
                self.settings.test_pattern.scale_pct = pct.clamp(
                    *seraphim_core::settings::IMAGE_SCALE.start(),
                    *seraphim_core::settings::IMAGE_SCALE.end(),
                );
                self.reopen_patterns(ctx);
            }
            Command::SetMediaRotation(deg) => {
                self.settings.test_pattern.rotation_deg = deg % 360;
                self.turn_pattern_image(ctx);
                self.reopen_patterns(ctx);
            }
            Command::SetMediaOffset(x, y) => {
                let r = seraphim_core::settings::MEDIA_OFFSET;
                self.settings.test_pattern.offset_x = x.clamp(*r.start(), *r.end());
                self.settings.test_pattern.offset_y = y.clamp(*r.start(), *r.end());
                self.reopen_patterns(ctx);
            }
            Command::SetImageFit(fit) => {
                self.settings.test_pattern.fit = fit;
                self.reopen_patterns(ctx);
            }
            Command::SetPhysicalSize(key, size) => {
                // Fitted into the accepted range, keeping its shape (it used to be
                // dropped, which looked like the field refusing the value); `None` goes
                // back to EDID.
                let size = size.map(seraphim_core::settings::fit_size_mm);
                self.settings.monitors.entry(key.id()).or_default().size_mm = size;
                self.settings.monitors.retain(|_, p| !p.is_empty());
                self.reapply_prefs();
            }
        }
    }

    /// The test pattern showing on a monitor, if any.
    pub fn pattern_on(&self, gdi_name: &str) -> Option<seraphim_core::patterns::Pattern> {
        self.screen_id(gdi_name)
            .and_then(|id| self.show.live(&id).pattern)
    }

    /// Shows a test pattern on a monitor (or none), over its other layers.
    fn show_pattern(
        &mut self,
        ctx: &Context,
        gdi_name: String,
        pattern: Option<seraphim_core::patterns::Pattern>,
    ) {
        let Some(id) = self.screen_id(&gdi_name) else {
            return;
        };
        let before = self.show.live(&id);
        self.show.update(&id, |s| s.pattern = pattern);
        self.refresh_output(ctx, &gdi_name);
        self.restack_if_changed(ctx, &before, &id);
        self.mirror_to_partner(ctx, &gdi_name);
    }

    /// What monitor `key`'s output window draws for `screen`: its layers and the chosen
    /// picture, and, when it's joined, which part of the pair's picture is its own.
    fn output_state(&self, screen: &seraphim_core::show::Screen, key: &MonitorKey) -> OutputState {
        let span = self.span_of(key).and_then(|s| {
            Some(SpanCut {
                width: s.width,
                height: s.height,
                slice: s.slice(key)?,
                overlap: (s.overlap_px > 0)
                    .then(|| (s.seam(), s.axis == seraphim_core::join::Axis::Across)),
            })
        });
        // Turned as asked (made once, in `turn_pattern_image`).
        let image = self.pattern_image.as_ref().map(|i| match &i.turned {
            Some((_, rgba, w, h)) => (std::sync::Arc::clone(rgba), *w, *h),
            None => (std::sync::Arc::clone(&i.rgba), i.width, i.height),
        });
        let animation = self
            .pattern_image
            .as_ref()
            .and_then(|i| Some((std::sync::Arc::clone(i.animation.as_ref()?), i.loaded_at)));
        OutputState {
            screen: screen.clone(),
            image,
            animation,
            fit: self.settings.test_pattern.fit,
            scale: f64::from(self.settings.test_pattern.scale_pct) / 100.0,
            offset: (
                self.settings.test_pattern.offset_x,
                self.settings.test_pattern.offset_y,
            ),
            span,
            svgs: std::sync::Arc::clone(&self.folders.svgs),
            cues: Cues {
                heads_up: self.settings.sounds.chime_at_warning,
                ending: self.settings.sounds.bells_at_zero,
            },
            paused_label: self.i18n.t("show-paused"),
        }
    }

    /// Opens, updates or closes a screen's output window to match its layers.
    fn refresh_output(&mut self, ctx: &Context, gdi_name: &str) {
        let Some(id) = self.screen_id(gdi_name) else {
            return;
        };
        let screen = self.show.live(&id);
        if !screen.takes_input() || self.is_demo() {
            // Dropping the handle closes the window; a pattern or picture taken away
            // fades out first.
            if let Some(o) = self.outputs.remove(gdi_name) {
                let showed = o
                    .shared
                    .lock()
                    .is_ok_and(|s| s.screen.pattern.is_some() || s.screen.media.is_some());
                let ms = self.settings.test_pattern.fade_ms;
                if showed && ms > 0 && !self.is_demo() {
                    o.win.retire();
                    o.win.fade_window(0, ms);
                    let until =
                        std::time::Instant::now() + std::time::Duration::from_millis(u64::from(ms));
                    self.closing_outputs.push((until, o));
                    ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(ms)));
                }
            }
            return;
        }
        let Some(key) = self
            .monitors()
            .iter()
            .find(|m| m.gdi_name == gdi_name)
            .map(|m| m.key.clone())
        else {
            return;
        };
        let state = self.output_state(&screen, &key);
        let video = self.video_spec();
        let as_media = screen.media.is_some();
        let fade_ms = self.settings.test_pattern.fade_ms;
        if let Some(o) = self.outputs.get_mut(gdi_name) {
            // A new pattern or picture crossfades, as does the timer or message coming or
            // going (Preview ↔ Live); a ticking clock just changes.
            let mut fade = false;
            if let Ok(mut s) = o.shared.lock() {
                // A new picture only fades where it shows.
                let shows_picture = state.screen.media.is_some();
                fade = s.screen.pattern != state.screen.pattern
                    || s.screen.media.is_some() != state.screen.media.is_some()
                    || s.screen.clock.is_some() != state.screen.clock.is_some()
                    || s.screen.message.is_empty() != state.screen.message.is_empty()
                    || (shows_picture && !same_picture(&s, &state));
                *s = state;
            }
            o.win
                .set_faded(screen.pattern, if fade { fade_ms } else { 0 });
            o.win.set_video(video, as_media);
            return;
        }
        // A window closed on this monitor (dropped handles join their thread) has already
        // queued its Closed event; take it now, or it would close the new window.
        self.pattern_events(ctx);
        let Some(m) = self.monitors().iter().find(|m| m.gdi_name == gdi_name) else {
            return;
        };
        let shared = std::sync::Arc::new(std::sync::Mutex::new(state));
        let reader = std::sync::Arc::clone(&shared);
        let render: seraphim_win::pattern::Render = std::sync::Arc::new(move |p, w, h| {
            // A copy drawn from (its pictures are shared), so the lock isn't held while a
            // pattern file is drawn and the UI thread can update the state meanwhile.
            let st = reader.lock().map(|st| st.clone());
            let Ok(st) = st else {
                return seraphim_win::pattern::Frame {
                    pixels: seraphim_core::patterns::render(
                        seraphim_core::patterns::Pattern::Grid,
                        w,
                        h,
                    ),
                    text: None,
                    clock: Vec::new(),
                    next_in: None,
                };
            };
            render_screen(&st, p, w, h)
        });
        let wake = ctx.clone();
        match seraphim_win::pattern::PatternWindow::open(
            gdi_name.to_owned(),
            m.rect,
            screen.pattern,
            render,
            self.pattern_tx.clone(),
            std::sync::Arc::new(move || wake.request_repaint()),
            // Whatever it shows fades in, as a change crossfades.
            fade_ms,
        ) {
            Ok(win) => {
                win.set_video(video, as_media);
                if self.video_paused {
                    win.set_video_paused(true);
                }
                self.outputs.insert(
                    gdi_name.to_owned(),
                    Output {
                        win,
                        shared,
                        drawn_at: 0,
                    },
                );
                self.restack(ctx);
            }
            Err(e) => tracing::error!(error = %e, screen = gdi_name, "output window not opened"),
        }
    }

    /// Puts a screen's mask bars up, moves them, or takes them down; with `fade`, the old
    /// bars fade out as the new ones fade in.
    fn refresh_masks(&mut self, gdi_name: &str, fade: bool) {
        let ms = if fade && !self.is_demo() {
            self.settings.test_pattern.fade_ms
        } else {
            0
        };
        let old = self.masks.remove(gdi_name).unwrap_or_default();
        if ms > 0 {
            let till = std::time::Instant::now() + std::time::Duration::from_millis(u64::from(ms));
            for b in old {
                b.fade(0, ms);
                self.fading_out
                    .push((till, gdi_name.to_owned(), b, Overlay::Mask));
            }
        }
        let Some(m) = self
            .monitors()
            .iter()
            .find(|m| m.gdi_name == gdi_name)
            .cloned()
        else {
            return;
        };
        let live = self.show.live(&m.key.id());
        let Some(mask) = live.mask else {
            return;
        };
        if self.is_demo() {
            return;
        }
        // Bars for the screen's picture: a joined pair's, cut to this screen's slice.
        let (size, slice) = match self.span_of(&m.key) {
            Some(span) => (
                (span.width, span.height),
                span.slice(&m.key)
                    .unwrap_or(IRect::new(0, 0, m.rect.w, m.rect.h)),
            ),
            None => (
                (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32),
                IRect::new(0, 0, m.rect.w, m.rect.h),
            ),
        };
        let bars: Vec<seraphim_win::overlay::Blackout> = mask
            .bars(size.0, size.1)
            .into_iter()
            .filter_map(|b| b.intersect(&slice))
            .filter_map(|b| {
                let r = IRect::new(m.rect.x + b.x - slice.x, m.rect.y + b.y - slice.y, b.w, b.h);
                let opacity = if ms > 0 { 0 } else { 255 };
                seraphim_win::overlay::Blackout::open_colored(r, opacity, live.mask_white)
                    .inspect(|b| {
                        if ms > 0 {
                            b.fade(255, ms);
                        }
                    })
                    .inspect_err(
                        |e| tracing::error!(error = %e, screen = gdi_name, "mask bars not opened"),
                    )
                    .ok()
            })
            .collect();
        self.masks.insert(gdi_name.to_owned(), bars);
    }

    /// Clocks tick: each output window with a clock is drawn again once a second.
    fn tick_clocks(&mut self, ctx: &Context) {
        let now = seraphim_win::os::now();
        // A countdown on a connected screen just turned orange or reached zero: the
        // bell (Heads Up), the three bells and the fade to black, each if asked for.
        let from = self.bells_checked.replace(now.unix).unwrap_or(now.unix);
        if from < now.unix {
            let mut warned = false;
            let mut zero: Vec<String> = Vec::new();
            for m in self.monitors() {
                if let Some(c) = self.show.live(&m.key.id()).clock {
                    warned |= c.reached_warning(from, now.unix);
                    if c.reached_zero(from, now.unix) {
                        zero.push(m.gdi_name.clone());
                    }
                }
            }
            let s = &self.settings.sounds;
            let (chime, bells, fade) = (s.chime_at_warning, s.bells_at_zero, s.fade_at_zero);
            if warned && chime {
                // Heads Up: the single bell.
                self.press_sound(seraphim_core::sounds::DING, false);
            }
            if !zero.is_empty() && bells {
                self.press_sound(seraphim_core::sounds::BELLS, false);
            }
            if fade {
                for g in zero {
                    // No overtime: the count stops at 0:00 (paused there) as the screen
                    // fades to black.
                    if let Some(id) = self.screen_id(&g) {
                        self.show.update(&id, |s| {
                            if let Some(c) = &mut s.clock {
                                c.paused_at = c.ends_at;
                            }
                        });
                        self.refresh_output(ctx, &g);
                    }
                    if !self.is_blacked_out(&g) {
                        self.fade_blackout(ctx, g);
                    }
                }
            }
        }
        let mut any = false;
        for o in self.outputs.values_mut() {
            let has_clock = o.shared.lock().is_ok_and(|s| s.screen.clock.is_some());
            if has_clock {
                any = true;
                if o.drawn_at != now.unix {
                    o.drawn_at = now.unix;
                    o.win.refresh();
                }
            }
        }
        // Only clocks on connected screens have tiles to tick on.
        let on_tiles = self
            .monitors()
            .iter()
            .any(|m| self.show.screen(&m.key.id()).clock.is_some());
        if any || on_tiles {
            // The next second, on the screens and on the tiles.
            ctx.request_repaint_after(CLOCK_TICK);
        }
    }

    /// Stop: every screen showing the media fades to black over the Fade Time (staying
    /// black), and once it's black the media comes off it ([`Self::finish_video_stop`]).
    fn stop_video(&mut self, ctx: &Context) {
        let screens: Vec<String> = self
            .monitors()
            .iter()
            // Only where the media shows: one held on Stage isn't on the screen.
            .filter(|m| self.show.live(&m.key.id()).media.is_some())
            .map(|m| m.gdi_name.clone())
            .collect();
        for g in &screens {
            if !self.is_blacked_out(g) {
                self.fade_blackout(ctx, g.clone());
            }
        }
        let ms = u64::from(self.settings.test_pattern.fade_ms);
        let at = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        self.video_stopping = Some((at, screens));
        ctx.request_repaint_after(std::time::Duration::from_millis(ms));
    }

    /// The second half of Stop: once the fade to black is done, the media comes off the
    /// screens behind it and the video is paused for next time.
    fn finish_video_stop(&mut self, ctx: &Context) {
        let Some((at, _)) = &self.video_stopping else {
            return;
        };
        let now = std::time::Instant::now();
        if now < *at {
            ctx.request_repaint_after(*at - now);
            return;
        }
        let Some((_, screens)) = self.video_stopping.take() else {
            return;
        };
        for g in screens {
            self.edit_screen(ctx, &g, |s| s.media = None);
        }
        self.video_paused = true;
        for o in self.outputs.values() {
            o.win.set_video_paused(true);
        }
    }

    /// Changes one screen's layers, then brings its windows in line.
    pub(crate) fn edit_screen(
        &mut self,
        ctx: &Context,
        gdi_name: &str,
        f: impl FnOnce(&mut seraphim_core::show::Screen),
    ) {
        let Some(id) = self.screen_id(gdi_name) else {
            return;
        };
        let before = self.show.live(&id);
        self.show.update(&id, f);
        self.refresh_output(ctx, gdi_name);
        let after = self.show.live(&id);
        if (after.mask, after.mask_white) != (before.mask, before.mask_white) {
            self.refresh_masks(gdi_name, true);
        }
        self.restack_if_changed(ctx, &before, &id);
        self.mirror_to_partner(ctx, gdi_name);
    }

    /// A joined screen's partner takes its layers (pattern, media, clock and message,
    /// mask): the pair
    /// shows one picture. Blackouts and audience marks stay each screen's own.
    fn mirror_to_partner(&mut self, ctx: &Context, gdi_name: &str) {
        let Some(m) = self.monitors().iter().find(|m| m.gdi_name == gdi_name) else {
            return;
        };
        let key = m.key.clone();
        if self.span_of(&key).is_none() {
            return;
        }
        let Some(partner) = seraphim_core::join::join_of(&self.joins, &key)
            .and_then(|j| j.partner(&key))
            .and_then(|k| self.monitors().iter().find(|o| &o.key == k))
            .map(|o| (o.key.id(), o.gdi_name.clone()))
        else {
            return;
        };
        let (pid, pgdi) = partner;
        let from = self.show.screen(&key.id());
        let before = self.show.live(&pid);
        self.show.update(&pid, |p| {
            p.pattern = from.pattern;
            p.media.clone_from(&from.media);
            p.clock.clone_from(&from.clock);
            p.message.clone_from(&from.message);
            p.mask = from.mask;
            p.mask_white = from.mask_white;
            p.staged = from.staged;
        });
        self.refresh_output(ctx, &pgdi);
        let after = self.show.live(&pid);
        if (after.mask, after.mask_white) != (before.mask, before.mask_white) {
            self.refresh_masks(&pgdi, true);
        }
        self.restack_if_changed(ctx, &before, &pid);
    }

    /// What the folders' worker found: new sound files, or new pattern files, whose tile
    /// previews are made again and whose screens are drawn again.
    fn watch_folders(&mut self, ctx: &Context) {
        self.folders.watch(ctx);
        let Some(images) = self.folders.take_scans() else {
            return;
        };
        // ← → on the screens go through your own patterns too (those that can't be drawn
        // show black, as the built-in file patterns do).
        seraphim_win::pattern::set_extra_patterns(self.folders.extra_patterns());
        let previews: std::collections::HashMap<
            seraphim_core::patterns::Pattern,
            egui::TextureHandle,
        > = images
            .into_iter()
            .map(|(p, img)| {
                let tex = ctx.load_texture(
                    format!("pattern-file-{}", p.name()),
                    img,
                    egui::TextureOptions::NEAREST,
                );
                (p, tex)
            })
            .collect();
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(crate::views::patterns::FILE_PREVIEWS_KEY),
                std::sync::Arc::new(previews),
            );
        });
        self.reopen_patterns(ctx);
        for o in self.outputs.values() {
            o.win.refresh();
        }
    }

    /// Open output windows pick up a new picture or fit.
    fn reopen_patterns(&mut self, ctx: &Context) {
        let open: Vec<String> = self.outputs.keys().cloned().collect();
        for g in open {
            self.refresh_output(ctx, &g);
        }
    }

    /// Takes the output windows' news: ← → changed the pattern; Esc (or Alt+F4) closed
    /// the window, which clears what it showed (pattern, media, clock).
    fn pattern_events(&mut self, ctx: &Context) {
        // Said once, however many screens couldn't play it.
        let mut video_failed = false;
        for e in self.pattern_rx.try_iter().collect::<Vec<_>>() {
            match e {
                seraphim_win::pattern::PatternEvent::Changed(g, p) => {
                    if let Some(id) = self.screen_id(&g) {
                        self.show.update(&id, |s| s.pattern = Some(p));
                        self.mirror_to_partner(ctx, &g);
                    }
                }
                seraphim_win::pattern::PatternEvent::VideoPaused(_, paused) => {
                    // Space on one screen pauses or plays them all.
                    self.video_paused = paused;
                    for o in self.outputs.values() {
                        o.win.set_video_paused(paused);
                    }
                }
                seraphim_win::pattern::PatternEvent::Restack => self.restack(ctx),
                seraphim_win::pattern::PatternEvent::SyncOffset(ms) => {
                    self.settings.test_pattern.sync_offset_ms = ms;
                }
                seraphim_win::pattern::PatternEvent::VideoEnded(_) => {
                    // Shown as paused, so Play starts it over; screens still playing it
                    // carry on (Play leaves them playing).
                    self.video_paused = true;
                }
                seraphim_win::pattern::PatternEvent::VideoFailed(g, why) => {
                    tracing::warn!(screen = g, error = %why, "video not played");
                    video_failed = true;
                }
                seraphim_win::pattern::PatternEvent::Closed(g) => {
                    self.outputs.remove(&g);
                    if let Some(id) = self.screen_id(&g) {
                        self.show.update(&id, |s| {
                            s.pattern = None;
                            s.media = None;
                            s.clock = None;
                        });
                        self.mirror_to_partner(ctx, &g);
                    }
                }
            }
        }
        if video_failed && !self.video_fail_told {
            self.video_fail_told = true;
            let _ = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title(self.i18n.t("video-failed"))
                .set_description(self.i18n.t("video-failed-detail"))
                .show();
        }
    }

    /// Loads `images\<name>` from Settings, if set: a video at once (the output windows
    /// play it), a picture on a worker ([`Self::media_done`] takes it). The picture shown
    /// stays until the new one is ready, so the change can crossfade.
    fn load_pattern_image(&mut self, ctx: &Context) {
        let name = self.settings.test_pattern.image.clone();
        let before = self.pattern_video.take();
        self.media_note = None;
        // A full path, or a file inside `images\` (from earlier versions).
        if !Self::media_name_ok(&name) {
            if !name.is_empty() {
                tracing::warn!("test pattern image setting isn't a file; ignored");
            }
            self.pattern_image = None;
            return;
        }
        let path = self.media_path(&name);
        if seraphim_core::video::is_video(&name) {
            self.pattern_image = None;
            // Played by mpv or Windows in the output windows; nothing to decode here. A
            // link or a camera isn't a file: mpv says if it can't open it.
            if path.is_file() || seraphim_core::video::is_stream(&name) {
                if before.as_deref() != Some(name.as_str()) {
                    // Another video: it plays, and may say once that it can't.
                    self.video_paused = false;
                    self.video_fail_told = false;
                    for o in self.outputs.values() {
                        o.win.set_video_paused(false);
                    }
                }
                if path.is_file() && before.as_deref() != Some(name.as_str()) {
                    // Its contents, not only its name: a picture renamed .mp4 is taken
                    // away again when the worker finds it ([`Self::media_done`]).
                    self.media_workers
                        .check_video(ctx, name.clone(), path.clone());
                }
                self.pattern_video = Some(name);
            }
            return;
        }
        self.media_workers.picture(ctx, name, path);
    }

    /// Takes what the media workers finished: the chosen picture (shown at once on every
    /// screen with media), and recent files' previews.
    fn media_done(&mut self, ctx: &Context) {
        for done in self.media_workers.done() {
            match done {
                crate::media::Done::Picture { name, decoded } => {
                    if name != self.settings.test_pattern.image {
                        // Another was chosen meanwhile.
                        continue;
                    }
                    match decoded {
                        Ok(d) => {
                            self.media_note = None;
                            let (w, h) = d.still.dimensions();
                            // A small copy for previews in the swatch and picker.
                            let k = (PREVIEW_SIDE / f64::from(w.max(h).max(1))).min(1.0);
                            let thumb = image::imageops::thumbnail(
                                &d.still,
                                ((f64::from(w) * k).round() as u32).max(1),
                                ((f64::from(h) * k).round() as u32).max(1),
                            );
                            let mut preview = egui::ColorImage::from_rgba_unmultiplied(
                                [thumb.width() as usize, thumb.height() as usize],
                                thumb.as_raw(),
                            );
                            crate::icons::guard_transparent(&mut preview);
                            let texture = ctx.load_texture(
                                "pattern image",
                                preview,
                                egui::TextureOptions::LINEAR,
                            );
                            // A larger copy for the tiles and the Show panel's picture, so
                            // the picture itself shows there, sharp.
                            let k = (SHARP_SIDE / f64::from(w.max(h).max(1))).min(1.0);
                            let big = image::imageops::resize(
                                &d.still,
                                ((f64::from(w) * k).round() as u32).max(1),
                                ((f64::from(h) * k).round() as u32).max(1),
                                image::imageops::FilterType::Triangle,
                            );
                            let mut big_image = egui::ColorImage::from_rgba_unmultiplied(
                                [big.width() as usize, big.height() as usize],
                                big.as_raw(),
                            );
                            crate::icons::guard_transparent(&mut big_image);
                            let sharp = ctx.load_texture(
                                "pattern image sharp",
                                big_image,
                                egui::TextureOptions::LINEAR,
                            );
                            self.pattern_image = Some(PatternImage {
                                name,
                                width: w,
                                height: h,
                                rgba: std::sync::Arc::new(d.still.into_raw()),
                                animation: d.animation,
                                loaded_at: std::time::Instant::now(),
                                texture,
                                sharp,
                                turned: None,
                            });
                            self.turn_pattern_image(ctx);
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "test pattern image not read");
                            self.pattern_image = None;
                            let file = file_name_of(&name);
                            self.media_note =
                                Some(match e.downcast_ref::<crate::media::WrongContent>() {
                                    Some(w) => {
                                        crate::messages::wrong_media(&self.i18n, &file, false, w.0)
                                    }
                                    None => self.i18n.t_args(
                                        "media-unreadable",
                                        &[
                                            ("name", file.into()),
                                            ("error", e.root_cause().to_string().into()),
                                        ],
                                    ),
                                });
                        }
                    }
                    self.reopen_patterns(ctx);
                }
                crate::media::Done::VideoChecked {
                    name,
                    mismatch: Some(m),
                } if self.pattern_video.as_deref() == Some(name.as_str()) => {
                    tracing::warn!(error = %m, "the chosen video isn't a video inside");
                    self.media_note = Some(crate::messages::wrong_media(
                        &self.i18n,
                        &file_name_of(&name),
                        true,
                        m,
                    ));
                    self.pattern_video = None;
                    self.reopen_patterns(ctx);
                }
                crate::media::Done::VideoChecked { .. } => {}
                crate::media::Done::Thumb { name, image } => {
                    let tex = image.map(|(mut i, size)| {
                        crate::icons::guard_transparent(&mut i);
                        let tex = ctx.load_texture(
                            format!("recent {name}"),
                            i,
                            egui::TextureOptions::LINEAR,
                        );
                        (tex, size)
                    });
                    self.recent_thumbs.insert(name, tex);
                }
            }
        }
    }

    fn choose_pattern_image(&mut self, ctx: &Context) {
        let Some(src) = rfd::FileDialog::new()
            .add_filter(self.i18n.t("filter-media"), &media_types())
            .add_filter(self.i18n.t("filter-pictures"), PICTURE_TYPES)
            .add_filter(
                self.i18n.t("filter-videos"),
                seraphim_core::video::VIDEO_TYPES,
            )
            .pick_file()
        else {
            return;
        };
        self.import_media(ctx, src, None);
    }

    /// Uses a picture or video where it is (nothing is copied), through the same path a
    /// finished import takes ([`Self::imported_media`]). `dropped`: it was dropped on the
    /// canvas, over this screen's tile if any.
    fn import_media(&mut self, ctx: &Context, src: PathBuf, dropped: Option<Option<String>>) {
        let name = src.display().to_string();
        let _ = self.imports_tx.send(Imported { name, dropped });
        ctx.request_repaint();
    }

    /// Where a picture or video in the recent list is: a full path as chosen, or (from
    /// earlier versions) a file name in `images\`.
    pub fn media_path(&self, name: &str) -> PathBuf {
        let p = std::path::Path::new(name);
        if p.is_absolute() || seraphim_core::video::is_stream(name) {
            p.to_path_buf()
        } else {
            self.startup.dirs.images().join(name)
        }
    }

    /// Whether `name` is a usable entry of the recent list: a full path, or a plain file
    /// name (the setting comes from a hand-editable file).
    fn media_name_ok(name: &str) -> bool {
        !name.is_empty()
            && (std::path::Path::new(name).is_absolute()
                || seraphim_core::video::is_stream(name)
                || !(name.contains(['/', '\\', ':']) || name.starts_with('.')))
    }

    /// Starts downloading a link with yt-dlp, on a worker; it streams meanwhile.
    fn download_link(&mut self, ctx: &Context, link: String) {
        let Some(exe) = self.ytdlp_exe.clone() else {
            return;
        };
        if self.settings.test_pattern.image != link {
            self.use_recent_image(ctx, &link);
        }
        if self.downloading.contains(&link) || self.is_demo() {
            return;
        }
        let dir = self.startup.dirs.images();
        let tx = self.downloads_tx.clone();
        let wake = ctx.clone();
        let job = link.clone();
        let spawned = std::thread::Builder::new()
            .name("download".into())
            .spawn(move || {
                let result = std::fs::create_dir_all(&dir)
                    .map_err(|e| seraphim_win::video::DownloadError::Start(e.to_string()))
                    .and_then(|()| seraphim_win::video::download(&exe, &job, &dir));
                let _ = tx.send(Downloaded { link: job, result });
                wake.request_repaint();
            });
        match spawned {
            Ok(_) => {
                tracing::info!("link download started");
                self.downloading.push(link);
            }
            Err(e) => tracing::warn!(error = %e, "link download not started"),
        }
    }

    /// Downloads that finished: the file joins the recent media (what plays doesn't
    /// change).
    fn downloaded(&mut self, ctx: &Context) {
        for done in self.downloads_rx.try_iter().collect::<Vec<_>>() {
            self.downloading.retain(|l| *l != done.link);
            match done.result {
                Ok(path) => {
                    tracing::info!("link downloaded");
                    let images = self.startup.dirs.images();
                    let name = match path.strip_prefix(&images) {
                        Ok(rel) => rel.to_string_lossy().into_owned(),
                        Err(_) => path.to_string_lossy().into_owned(),
                    };
                    let current = self.settings.test_pattern.image.clone();
                    // What plays now stays first, if it was (a camera isn't in the list).
                    let first = self.settings.test_pattern.recent().first().copied()
                        == Some(current.as_str());
                    self.settings.test_pattern.remember(&name);
                    if first {
                        self.settings.test_pattern.remember(&current);
                    }
                    self.thumbs_asked.remove(&name);
                    ctx.request_repaint();
                }
                Err(e) => {
                    // yt-dlp's words can name the video: not logged.
                    tracing::warn!("link not downloaded");
                    self.media_note = Some(crate::messages::download_error(&self.i18n, &e));
                }
            }
        }
    }

    /// Uses media chosen or dropped.
    fn imported_media(&mut self, ctx: &Context) {
        for done in self.imports_rx.try_iter().collect::<Vec<_>>() {
            if done.dropped.is_some() {
                // Dropped media fills its screen (Cover), at its fitted size.
                self.settings.test_pattern.fit = seraphim_core::settings::ImageFit::Cover;
                self.settings.test_pattern.scale_pct = 100;
            }
            self.use_recent_image(ctx, &done.name);
            if let Some(Some(g)) = done.dropped {
                self.edit_screen(ctx, &g, |s| {
                    s.media = Some(seraphim_core::show::Media {
                        path: String::new(),
                        fit: seraphim_core::settings::ImageFit::default(),
                        looping: true,
                        muted: true,
                        position_secs: 0.0,
                        paused: false,
                    });
                });
            }
        }
    }

    /// Turns the media picture as asked, once (not on every drawing).
    ///
    /// The turned copy is made on a worker (a big picture at an odd angle takes a while);
    /// the screens show it once it's ready ([`Self::turned_image`]).
    fn turn_pattern_image(&mut self, ctx: &Context) {
        let deg = self.settings.test_pattern.rotation_deg % 360;
        let Some(i) = self.pattern_image.as_mut() else {
            return;
        };
        if deg == 0 {
            i.turned = None;
            self.turning = None;
            return;
        }
        if i.turned.as_ref().is_some_and(|t| t.0 == deg) {
            return;
        }
        let (rgba, w, h, name) = (
            std::sync::Arc::clone(&i.rgba),
            i.width,
            i.height,
            i.name.clone(),
        );
        let (tx, rx) = channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("turn-picture".into())
            .spawn(move || {
                let (px, tw, th) = seraphim_core::patterns::rotate_any(&rgba, w, h, deg);
                let _ = tx.send((name, deg, std::sync::Arc::new(px), tw, th));
                wake.request_repaint();
            });
        match spawned {
            Ok(_) => self.turning = Some(rx),
            Err(e) => tracing::warn!(error = %e, "picture not turned"),
        }
    }

    /// A turned copy made by [`Self::turn_pattern_image`]: used if it's still for the
    /// picture and angle chosen, and the screens drawn again.
    fn turned_image(&mut self, ctx: &Context) {
        let Some(done) = self.turning.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        self.turning = None;
        let (name, deg, px, w, h) = done;
        let want = self.settings.test_pattern.rotation_deg % 360;
        if let Some(i) = self.pattern_image.as_mut()
            && i.name == name
            && deg == want
        {
            i.turned = Some((deg, px, w, h));
            self.reopen_patterns(ctx);
        }
    }

    /// What the output windows play when the media is a video.
    fn video_spec(&self) -> Option<seraphim_win::video::VideoSpec> {
        let name = self.pattern_video.as_ref()?;
        let t = &self.settings.test_pattern;
        Some(seraphim_win::video::VideoSpec {
            path: self.media_path(name),
            fit: t.fit,
            scale: f64::from(t.scale_pct) / 100.0,
            looping: t.video_loop,
            muted: t.video_muted,
            volume_pct: t.video_volume_pct,
            fade_ms: t.fade_ms,
            offset: (t.offset_x, t.offset_y),
            rotation_deg: t.rotation_deg % 360,
            camera_size: seraphim_core::video::camera_of(&t.image).and(t.camera_size()),
        })
    }

    /// Whether Identify is on (its numbers on the screens, or on the demo's tiles).
    pub fn identifying(&self) -> bool {
        self.identify.is_some() || self.identify_demo
    }

    /// The soundboard button whose sound plays now.
    pub fn sound_playing(&self) -> Option<usize> {
        self.sounds
            .as_ref()
            .and_then(seraphim_win::sound::Sounds::playing)
    }

    /// A soundboard button pressed: a click or Ctrl+digit (`back` false), Ctrl+Shift+digit
    /// (`back` true). A sound plays from its start (back: stops); a playlist starts, goes
    /// on or back ([`seraphim_core::playlist::press`]). A playlist that can't be read is
    /// noted on its button; nothing else stops.
    fn press_sound(&mut self, i: usize, back: bool) {
        use seraphim_core::playlist::{self, Entry, Press};
        let Some(Some(file)) = seraphim_core::sounds::slots(&self.folders.sound_files)
            .into_iter()
            .nth(i)
        else {
            return;
        };
        let path = self.folders.sound_path(&file);
        let is_list = playlist::is_playlist(&file);
        let name = seraphim_core::sounds::display_name(&file).to_owned();
        let entries = if is_list {
            // Read by the folders' worker; not yet (just dropped): nothing for now.
            let Some(read) = self.folders.playlists.get(&file) else {
                return;
            };
            match read {
                Ok(e) => e.clone(),
                Err(problem) => {
                    use crate::folders::PlaylistProblem;
                    let why = match problem {
                        PlaylistProblem::Bad(playlist::PlaylistError::NotText) => self
                            .i18n
                            .t_args("sound-playlist-not-text", &[("name", name.into())]),
                        PlaylistProblem::Bad(playlist::PlaylistError::Empty) => self
                            .i18n
                            .t_args("sound-playlist-empty", &[("name", name.into())]),
                        PlaylistProblem::Unread(e) => self.i18n.t_args(
                            "sound-playlist-unread",
                            &[("name", name.into()), ("error", e.clone().into())],
                        ),
                    };
                    tracing::warn!(slot = i, ?problem, "soundboard: a playlist can't be read");
                    self.sound_notes.insert(i, why);
                    return;
                }
            }
        } else {
            vec![Entry {
                location: path.to_string_lossy().into_owned(),
                title: None,
            }]
        };
        let at = self
            .sound_at
            .get(&i)
            .filter(|(f, _)| *f == file)
            .map_or(0, |(_, a)| *a);
        let playing = self.sound_playing() == Some(i);
        match playlist::press(&entries, is_list, at, playing, back) {
            Press::Play(k) => self.play_entry(i, file, entries, k, is_list),
            Press::Stop if playing => self.stop_sounds(),
            Press::Stop => {}
        }
    }

    /// Plays entry `k` of button `slot`'s `entries` (its file `file`).
    fn play_entry(
        &mut self,
        slot: usize,
        file: String,
        entries: Vec<seraphim_core::playlist::Entry>,
        k: usize,
        playlist: bool,
    ) {
        let Some(entry) = entries.get(k) else {
            return;
        };
        self.sound_notes.remove(&slot);
        let Some(id) = self.sounds.as_ref().map(|s| {
            s.play(
                slot,
                entry.location.clone(),
                self.settings.sounds.volume_pct as f32 / 100.0,
            )
        }) else {
            return;
        };
        self.sound_at.insert(slot, (file.clone(), k));
        self.sound_now = Some(NowPlaying {
            slot,
            id,
            file,
            entries,
            at: k,
            playlist,
        });
    }

    /// Fades out whatever the soundboard plays, over a second.
    fn stop_sounds(&mut self) {
        if let Some(s) = &self.sounds {
            s.stop();
        }
        self.sound_now = None;
    }

    /// What the soundboard's player reported: a playlist goes on to its next entry when
    /// one ends; a stream that stopped, or a sound that couldn't play, is noted on its
    /// button (never a dialog: the show goes on).
    fn sound_events(&mut self) {
        let Some(events) = self
            .sounds
            .as_ref()
            .map(seraphim_win::sound::Sounds::events)
        else {
            return;
        };
        use seraphim_win::sound::{Failure, SoundEvent};
        for ev in events {
            let (slot, id, failed) = match ev {
                SoundEvent::Ended { slot, id } => (slot, id, None),
                SoundEvent::Failed { slot, id, why } => (slot, id, Some(why)),
            };
            // Only news of what plays now: a sound since replaced or restarted is done.
            let Some(now) = self.sound_now.take_if(|n| n.slot == slot && n.id == id) else {
                continue;
            };
            let entry = &now.entries[now.at];
            let label = entry.label().to_owned();
            let next = seraphim_core::playlist::after_end(&now.entries, now.at);
            match failed {
                Some(why) => {
                    tracing::warn!(slot, ?why, "soundboard: a sound couldn't play");
                    let note = match why {
                        Failure::NoStart => self
                            .i18n
                            .t_args("sound-no-start", &[("name", label.into())]),
                        Failure::Open(e) | Failure::Broke(e) => self.i18n.t_args(
                            "sound-failed",
                            &[("name", label.into()), ("error", e.into())],
                        ),
                    };
                    self.sound_notes.insert(slot, note);
                    // The next press tries the entry after, so one bad entry doesn't
                    // block the rest.
                    if now.playlist {
                        self.sound_at.insert(slot, (now.file, next.unwrap_or(0)));
                    }
                }
                // An address that played to its end: on to the next entry if there's
                // one; else a stream that stopped (a live one ends only when cut off).
                None if entry.is_stream() && !(now.playlist && next.is_some()) => {
                    tracing::info!(slot, "soundboard: a stream stopped");
                    let note = self
                        .i18n
                        .t_args("sound-stream-stopped", &[("name", label.into())]);
                    self.sound_notes.insert(slot, note);
                }
                None => match next.filter(|_| now.playlist) {
                    Some(k) => self.play_entry(slot, now.file, now.entries, k, true),
                    // Looping: from the top again (a playlist from its first entry).
                    None if slot >= seraphim_core::sounds::BUILT_IN
                        && self.settings.sounds.looping(slot) =>
                    {
                        self.play_entry(slot, now.file, now.entries, 0, now.playlist);
                    }
                    // Played to its end: the next press starts it again from the top.
                    None if now.playlist => {
                        self.sound_at.insert(slot, (now.file, 0));
                    }
                    None => {}
                },
            }
        }
    }

    /// The label of what button `slot` plays now from its playlist, if it does.
    pub fn sound_entry(&self, slot: usize) -> Option<&str> {
        self.sound_now
            .as_ref()
            .filter(|n| n.slot == slot && n.playlist)
            .map(|n| n.entries[n.at].label())
    }

    /// A sound file dropped on the soundboard: put on the user button it was dropped on
    /// (or the first free one), numbered for it ([`Self::put_sound`]).
    fn drop_sound(&mut self, ctx: &Context, path: &std::path::Path, at: Option<egui::Pos2>) {
        use seraphim_core::sounds::{BUILT_IN, slots};
        let rects: Vec<(usize, egui::Rect)> = ctx
            .data(|d| d.get_temp(egui::Id::unique(crate::views::soundboard::SLOT_RECTS_KEY)))
            .unwrap_or_default();
        let on = at
            .and_then(|p| rects.iter().find(|(_, r)| r.contains(p)))
            .map(|(i, _)| *i)
            .filter(|i| *i >= BUILT_IN);
        let free = || {
            slots(&self.folders.sound_files)
                .iter()
                .enumerate()
                .skip(BUILT_IN)
                .find(|(_, s)| s.is_none())
                .map(|(i, _)| i)
        };
        let Some(slot) = on.or_else(free) else {
            tracing::info!("soundboard: no free slot for a dropped sound");
            return;
        };
        self.put_sound(slot, path);
    }

    /// Copies a sound or playlist onto button `slot`, into your own sounds folder
    /// (`crate::folders::Folders::put_sound`); why not, on the button, when it can't be
    /// (the file can't be read, or no folder can be written to).
    fn put_sound(&mut self, slot: usize, path: &std::path::Path) {
        match self.folders.put_sound(slot, path) {
            Ok(()) => {
                self.sound_notes.remove(&slot);
            }
            Err(err) => {
                let name = file_name_of(&path.to_string_lossy());
                let note = match err {
                    crate::folders::PutError::Unread(e) => {
                        tracing::warn!(error = %e, file = %crate::redact::path(path), "soundboard: a sound can't be read");
                        self.i18n.t_args(
                            "sound-not-read",
                            &[("name", name.into()), ("error", e.to_string().into())],
                        )
                    }
                    crate::folders::PutError::Unwritable(e, folder) => {
                        tracing::error!(error = %e, file = %crate::redact::path(path), "soundboard: copying a sound");
                        self.i18n.t_args(
                            "sound-not-saved",
                            &[
                                ("name", name.into()),
                                ("folder", folder.display().to_string().into()),
                                ("error", e.to_string().into()),
                            ],
                        )
                    }
                };
                self.sound_notes.insert(slot, note);
            }
        }
    }

    /// Uses a picture or video from the recent list, where it is.
    fn use_recent_image(&mut self, ctx: &Context, name: &str) {
        if !Self::media_name_ok(name)
            || !(self.media_path(name).is_file() || seraphim_core::video::is_stream(name))
        {
            return;
        }
        self.settings.test_pattern.remember(name);
        name.clone_into(&mut self.settings.test_pattern.image);
        self.load_pattern_image(ctx);
        self.reopen_patterns(ctx);
    }

    /// A small preview of a recent picture or video, made on a worker the first time it's
    /// asked for.
    pub fn recent_thumb(&self, name: &str) -> Option<&egui::TextureHandle> {
        self.recent_thumbs.get(name)?.as_ref().map(|(t, _)| t)
    }

    /// A recent picture's or video's size in pixels, once its preview is made.
    pub fn recent_size(&self, name: &str) -> Option<(u32, u32)> {
        self.recent_thumbs.get(name)?.as_ref().map(|(_, s)| *s)
    }

    fn load_recent_thumbs(&mut self, ctx: &Context) {
        if self.pattern_window.is_none() {
            self.recent_checked = false;
            return;
        }
        // Each time the pattern window opens, a worker looks for recent pictures and
        // videos deleted since (a file looked for on a sleeping drive or an offline share
        // can take seconds). Only a file missing from a folder that's there counts as
        // gone: an unplugged drive's pictures stay for when it's back. The one in use
        // stays, to say it's missing.
        if !std::mem::replace(&mut self.recent_checked, true) {
            let entries: Vec<(String, PathBuf)> = self
                .settings
                .test_pattern
                .recent()
                .into_iter()
                .filter(|n| *n != self.settings.test_pattern.image)
                .map(|n| (n.to_owned(), self.media_path(n)))
                .collect();
            let (tx, rx) = std::sync::mpsc::channel();
            let wake = ctx.clone();
            let spawned = std::thread::Builder::new()
                .name("recent-check".into())
                .spawn(move || {
                    let gone: Vec<String> = entries
                        .into_iter()
                        .filter(|(_, p)| {
                            p.parent().is_some_and(std::path::Path::is_dir) && !p.exists()
                        })
                        .map(|(n, _)| n)
                        .collect();
                    if !gone.is_empty() {
                        let _ = tx.send(gone);
                        wake.request_repaint();
                    }
                });
            match spawned {
                Ok(_) => self.recent_gone = Some(rx),
                Err(e) => tracing::warn!(error = %e, "recent pictures not checked"),
            }
        }
        if let Some(gone) = self.recent_gone.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.recent_gone = None;
            for name in gone {
                tracing::info!("a recent picture's file is gone; left out of the list");
                self.settings.test_pattern.forget(&name);
                self.recent_thumbs.remove(&name);
                self.thumbs_asked.remove(&name);
            }
        }
        let missing: Vec<String> = self
            .settings
            .test_pattern
            .recent()
            .into_iter()
            .filter(|n| !self.recent_thumbs.contains_key(*n) && !self.thumbs_asked.contains(*n))
            .map(str::to_owned)
            .collect();
        for name in missing {
            let path = self.media_path(&name);
            self.thumbs_asked.insert(name.clone());
            // A link has no frame to read here: its place shows a video icon.
            if seraphim_core::video::is_stream(&name) {
                continue;
            }
            self.media_workers
                .thumb(ctx, name, path, RECENT_THUMB.0, RECENT_THUMB.1);
        }
    }

    /// Pictures and videos dropped from Explorer: used where they are and shown as media
    /// on the monitor whose tile they were dropped on (else the selected one).
    fn dropped_files(&mut self, ctx: &Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        let at = if files.is_empty() {
            None
        } else {
            file_drag_pos(ctx)
        };
        // Sound files go to the soundboard.
        if let Some(sound) = files.iter().map(|f| f.path().to_path_buf()).find(|p| {
            p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                let e = e.to_ascii_lowercase();
                seraphim_core::sounds::SOUND_TYPES.contains(&e.as_str())
                    || seraphim_core::playlist::PLAYLIST_TYPES.contains(&e.as_str())
            })
        }) {
            self.drop_sound(ctx, &sound, at);
            return;
        }
        let Some(path) = files
            .iter()
            .map(|f| f.path().to_path_buf())
            .find(|p| is_media_file(p))
        else {
            return;
        };
        let tiles: Vec<(String, egui::Rect)> = ctx
            .data(|d| d.get_temp(egui::Id::unique(crate::views::canvas::TILE_RECTS_KEY)))
            .unwrap_or_default();
        let target = at
            .and_then(|p| {
                tiles
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(g, _)| g.clone())
            })
            .or_else(|| {
                let k = self.selected.as_ref()?;
                self.monitors()
                    .iter()
                    .find(|m| &m.key == k)
                    .map(|m| m.gdi_name.clone())
            });
        self.import_media(ctx, path, Some(target));
    }

    /// Find My Mouse: (re)starts the hooks when the setting changes, takes their
    /// decisions, and moves or fades the ring.
    fn find_mouse(&mut self, ctx: &Context) {
        use seraphim_core::findmouse::{Output, Ring};
        // The demo runs it too: its hooks only listen, and the ring shows on the tiles.
        let want = (self.settings.find_mouse.enabled && self.shots.is_none())
            .then(|| self.settings.find_mouse.clone());
        if want != self.find_mouse_cfg {
            // Old hooks out before new ones in.
            self.find_mouse = None;
            self.mouse_ring = None;
            if let Some(cfg) = &want {
                let repaint = ctx.clone();
                match seraphim_win::findmouse::FindMouse::start(
                    cfg.double_ctrl,
                    cfg.shake,
                    cfg.shake_distance_px,
                    cfg.on_screen != seraphim_core::settings::FindMouseScreen::Never,
                    move || repaint.request_repaint(),
                ) {
                    Ok(f) => self.find_mouse = Some(f),
                    Err(e) => tracing::error!("find my mouse: {e}"),
                }
            }
            self.find_mouse_cfg = want;
        }
        let Some(f) = &self.find_mouse else {
            return;
        };
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        // Always: the ring on the screens as if Seraphim were hidden.
        let always =
            self.settings.find_mouse.on_screen == seraphim_core::settings::FindMouseScreen::Always;
        f.set_app_hidden(always || self.hidden || minimized);
        let now = std::time::Instant::now();
        match f.take() {
            Some(Output::Show) => match seraphim_win::shell::cursor_pos() {
                Some(pos) => self.mouse_ring = Some(Ring::new(pos, now)),
                None => f.ring_ended(),
            },
            Some(Output::Dismiss) => {
                if let Some(r) = &mut self.mouse_ring {
                    r.dismiss(now);
                }
            }
            None => {}
        }
        if let Some(r) = &mut self.mouse_ring {
            if let Some(pos) = seraphim_win::shell::cursor_pos() {
                r.track(pos, now);
            }
            // Fully faded: the hooks stop treating keys as dismissals (`ring_ended` ignores
            // this if a newer Show is waiting). Until then it can come back if moved.
            if r.done(now) {
                f.ring_ended();
                self.mouse_ring = None;
            } else {
                // Follow the pointer at ~30 fps while the ring is up; nothing otherwise.
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
        }
    }

    /// The profile picked in the bottom bar, if it still exists.
    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.name == self.settings.ui.profile)
    }

    /// Joins `key` with `with` (splitting either from any other join first), or splits it.
    fn set_join(&mut self, ctx: &Context, key: &MonitorKey, with: Option<MonitorKey>) {
        let monitors = self.monitors();
        let fits = with.as_ref().is_some_and(|w| {
            let find = |k: &MonitorKey| monitors.iter().find(|m| &m.key == k);
            find(key)
                .zip(find(w))
                .is_some_and(|(a, b)| seraphim_core::join::can_join(a, b).is_some())
        });
        if with.is_some() && !fits {
            return;
        }
        let before: Vec<MonitorKey> = self
            .joins
            .iter()
            .filter(|j| j.has(key) || with.as_ref().is_some_and(|w| j.has(w)))
            .flat_map(|j| [j.a.clone(), j.b.clone()])
            .collect();
        self.joins
            .retain(|j| !j.has(key) && !with.as_ref().is_some_and(|w| j.has(w)));
        if let Some(w) = with {
            tracing::info!("joined two monitors");
            self.joins
                .push(seraphim_core::join::Join::new(key.clone(), w));
            // The pair shows what this one shows.
            if let Some(g) = self
                .monitors()
                .iter()
                .find(|m| &m.key == key)
                .map(|m| m.gdi_name.clone())
            {
                self.mirror_to_partner(ctx, &g);
            }
        } else {
            tracing::info!("split a joined pair");
        }
        for k in before {
            self.joins_changed(ctx, &k);
        }
        self.joins_changed(ctx, key);
    }

    /// Maximize and Restore for a window on a joined pair: it spans both screens' work
    /// areas (Windows' own maximize covers one), and goes back to where it was. Returns
    /// whether it handled `cmd` (otherwise it's an ordinary window command).
    fn span_window(&mut self, hwnd: isize, cmd: seraphim_win::winlist::WindowCommand) -> bool {
        use seraphim_win::winlist::WindowCommand;
        let Some(rect) = self.windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.rect) else {
            return false;
        };
        let back = |app: &mut Self, to: IRect| {
            if app.is_demo() {
                if let Some(w) = app.windows.iter_mut().find(|w| w.hwnd == hwnd) {
                    w.rect = to;
                }
                app.demo_redraw = true;
            } else {
                seraphim_win::winlist::place(hwnd, to);
            }
        };
        match cmd {
            // Spanned already: Maximize (a double-click) puts it back, as for a
            // maximized window.
            WindowCommand::Maximize | WindowCommand::Restore
                if self.spanned.contains_key(&hwnd) =>
            {
                let before = self.spanned.remove(&hwnd).unwrap_or(rect);
                back(self, before);
                true
            }
            WindowCommand::Maximize => {
                let Some(area) = self.joined_work_area(rect) else {
                    return false;
                };
                // Its place before, the restored one if Windows had it maximized.
                self.spanned.insert(hwnd, rect);
                tracing::info!("window spanned across a joined pair");
                back(self, area);
                true
            }
            _ => false,
        }
    }

    /// The joined pair's work area for a window at `rect` (by where its middle is), when
    /// that monitor is joined.
    fn joined_work_area(&self, rect: IRect) -> Option<IRect> {
        let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
        let m = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .find(|m| m.rect.contains(cx, cy))?;
        let span = self.span_of(&m.key)?;
        let work = |k: &MonitorKey| {
            let r = self.monitors().iter().find(|o| &o.key == k)?.rect;
            Some(if self.is_demo() {
                crate::demo::work_area(r)
            } else {
                seraphim_win::winlist::work_area(r).unwrap_or(r)
            })
        };
        let a = work(&span.slices[0].0)?;
        let b = work(&span.slices[1].0)?;
        let mut area = seraphim_core::join::work_area(span.axis, [a, b]);
        // With the desktop shifted for an overlap, the following screen's far strip isn't
        // seen: a window spanning the pair stops short of it. (For a gap, what's hidden
        // lies behind the frames, at the seam, and the desktop reaches the far edge.)
        let shifted = seraphim_core::join::join_of(&self.joins, &m.key).is_some_and(|j| j.desktop);
        if shifted && span.overlap_px > 0 {
            let o = span.overlap_px;
            match span.axis {
                seraphim_core::join::Axis::Across => area.w = (area.w - o).max(1),
                seraphim_core::join::Axis::Down => area.h = (area.h - o).max(1),
            }
        }
        Some(area)
    }

    /// The area the monitor menu's Bring All Windows Here, Minimize All and Restore All
    /// work on: the joined pair's, or the monitor's own.
    pub fn screen_area(&self, m: &Monitor) -> IRect {
        self.span_of(&m.key).map_or(m.rect, |s| s.desktop)
    }

    /// Puts `joins` in place (a profile loaded, or at start).
    fn set_joins(&mut self, joins: Vec<seraphim_core::join::Join>) {
        self.joins = joins;
        self.relayer = true;
    }

    /// After a join changed around `key`: its screens (and its partner's) are drawn
    /// again, their mask bars put back, and the overlays re-stacked.
    fn joins_changed(&mut self, ctx: &Context, key: &MonitorKey) {
        let mut keys = vec![key.clone()];
        keys.extend(
            seraphim_core::join::join_of(&self.joins, key)
                .and_then(|j| j.partner(key))
                .cloned(),
        );
        let gdis: Vec<String> = self
            .monitors()
            .iter()
            .filter(|m| keys.contains(&m.key))
            .map(|m| m.gdi_name.clone())
            .collect();
        for g in gdis {
            self.refresh_output(ctx, &g);
            self.refresh_masks(&g, false);
        }
        self.refresh_seams();
        self.refresh_overlapped();
        self.restack(ctx);
    }

    /// Starts the overlapped desktops joined pairs ask for (and stops the rest): on each
    /// pair with an overlap and Overlap Desktop on, a live, shifted copy of the desktop
    /// over the following screen ([`seraphim_win::overlap`]).
    fn refresh_overlapped(&mut self) {
        if self.is_demo() {
            self.overlapped.clear();
            return;
        }
        let mut specs = Vec::new();
        for j in self.joins.iter().filter(|j| j.desktop) {
            let Some(span) = seraphim_core::join::span(j, self.monitors()) else {
                continue;
            };
            let Some(copies) = span.desktop_copies() else {
                continue;
            };
            let rect =
                |k: &MonitorKey| self.monitors().iter().find(|m| &m.key == k).map(|m| m.rect);
            if let (Some(lead), Some(follow)) = (rect(&span.slices[0].0), rect(&span.slices[1].0)) {
                specs.push(seraphim_win::overlap::OverlapSpec {
                    lead,
                    follow,
                    copies,
                });
            }
        }
        // Those whose place hasn't changed keep running (starting one takes a moment on
        // this thread, and the projector flickers); the rest stop first, as a new one
        // mustn't capture while an old one still shows.
        self.overlapped.retain(|(spec, _)| specs.contains(spec));
        let running: Vec<_> = self.overlapped.iter().map(|(spec, _)| *spec).collect();
        for spec in specs.into_iter().filter(|s| !running.contains(s)) {
            match seraphim_win::overlap::OverlapDesktop::start(spec) {
                Ok(d) => self.overlapped.push((spec, d)),
                Err(e) => tracing::error!(error = %e, "overlapped desktop not started"),
            }
        }
    }

    /// Puts up the seam lines joined pairs ask for (and takes down the rest): on each
    /// screen, a strip along the edge it shares with its partner, and with an overlap a
    /// second one at the overlap's far edge ([`seraphim_core::join::Span::seam_lines`]).
    fn refresh_seams(&mut self) {
        /// The strip's thickness, pixels: plain to see, thin enough to hide little.
        const SEAM_PX: i32 = 3;
        if self.is_demo() {
            self.seams.clear();
            return;
        }
        let mut want: Vec<(String, IRect)> = Vec::new();
        for j in self.joins.iter().filter(|j| j.seam) {
            let Some(span) = seraphim_core::join::span(j, self.monitors()) else {
                continue;
            };
            // One line per screen, or two with an overlap (its two edges, on both).
            for (key, lines) in span.seam_lines(SEAM_PX) {
                let Some(m) = self.monitors().iter().find(|m| m.key == key) else {
                    continue;
                };
                for l in lines {
                    want.push((
                        m.gdi_name.clone(),
                        IRect::new(m.rect.x + l.x, m.rect.y + l.y, l.w, l.h),
                    ));
                }
            }
        }
        self.seams.clear();
        for (g, r) in want {
            match seraphim_win::overlay::SeamLine::open(r) {
                Ok(line) => self.seams.push((g, line)),
                Err(e) => tracing::error!(error = %e, screen = g, "seam line not shown"),
            }
        }
    }

    /// The joined pair `key` belongs to, as it lies now (`None` when not joined, or the
    /// pair doesn't touch or isn't all connected).
    pub fn span_of(&self, key: &MonitorKey) -> Option<seraphim_core::join::Span> {
        let j = seraphim_core::join::join_of(&self.joins, key)?;
        seraphim_core::join::span(j, self.monitors())
    }

    /// Saves the current setup as `name` (keeping that profile's stored-settings choice)
    /// and makes it the active profile.
    /// Returns whether it saved.
    fn save_profile(&mut self, name: &str) -> bool {
        let stored = self.profiles.iter().find(|p| p.name == name).map_or_else(
            || {
                Stored::new_profile(
                    self.settings.profiles.store_ddc,
                    self.settings.profiles.store_input,
                )
            },
            |p| p.stored,
        );
        // Which screens the audience sees goes with the setup.
        let audience = self.audience_keys();
        let mut p = Profile::from_current(name, self.monitors(), stored)
            .with_joins(&self.joins)
            .with_audience(&audience);
        // DDC/CI values the monitors answered with.
        for d in &mut p.displays {
            if let Some(s) = self.ddc_state.get(&d.key.id()).filter(|s| s.responds()) {
                d.brightness = s.brightness.map(seraphim_core::ddc::Vcp::percent);
                d.contrast = s.contrast.map(seraphim_core::ddc::Vcp::percent);
                d.input = s.input;
            }
        }
        let saved = self.store_profile(p);
        if saved {
            self.settings.ui.profile = name.to_owned();
        }
        saved
    }

    /// Read-only: the Graphical view with the Inspector closed. Monitors can't be picked
    /// or moved, and staging (Staged, Apply, Undo, History) is out of sight; windows on
    /// the previews still work, as in the widget.
    pub fn read_only(&self) -> bool {
        self.settings.ui.view == View::Graphical && !self.settings.ui.inspector
    }

    /// The program file name of a window in the list (empty if it's gone or unknown).
    fn window_exe(&self, hwnd: isize) -> String {
        self.windows
            .iter()
            .find(|w| w.hwnd == hwnd)
            .map(|w| w.exe.clone())
            .unwrap_or_default()
    }

    /// Minimizes or restores every window on the monitor at `on` (by where its middle is;
    /// for restoring, where it was before it was minimized).
    fn all_windows_on(&mut self, on: IRect, cmd: seraphim_win::winlist::WindowCommand) {
        use seraphim_win::winlist::WindowCommand;
        let centre_on = |r: &IRect| on.contains(r.x + r.w / 2, r.y + r.h / 2);
        if self.is_demo() {
            if cmd == WindowCommand::Minimize {
                self.windows.retain(|w| !centre_on(&w.rect));
                self.demo_redraw = true;
            }
            return;
        }
        let windows = if cmd == WindowCommand::Restore {
            seraphim_win::winlist::minimized_windows()
        } else {
            seraphim_win::winlist::top_windows()
        };
        for w in windows.iter().filter(|w| !w.elevated && centre_on(&w.rect)) {
            seraphim_win::winlist::run(w.hwnd, cmd);
        }
        self.windows_at = None;
    }

    /// Demo mode's Apply: the staged setup becomes the made-up monitors' own, each one's
    /// windows moved and sized along with it.
    fn demo_apply(&mut self, ctx: &Context) {
        let current = self.monitors().to_vec();
        let applied = self.staging.overlay(&current);
        for w in &mut self.windows {
            let centre = (w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2);
            let Some((from, to)) = current
                .iter()
                .zip(&applied)
                .find(|(c, _)| c.mirror_of.is_none() && c.rect.contains(centre.0, centre.1))
                .map(|(c, a)| (c.rect, a.rect))
            else {
                continue;
            };
            if from != to {
                w.rect = if w.maximized {
                    // Its place before maximizing goes along, so Restore still finds it.
                    if let Some(r) = self.demo_restore.get_mut(&w.hwnd) {
                        *r = seraphim_core::layout::bring_window(*r, from, to);
                    }
                    crate::demo::work_area(to)
                } else {
                    seraphim_core::layout::bring_window(w.rect, from, to)
                };
            }
        }
        tracing::info!("demo: staged setup applied to the made-up monitors");
        // Undo and Redo keep their steps, as after a real Apply.
        let old = std::mem::take(&mut self.staging);
        self.staging = seraphim_core::staging::Staging::new(&applied);
        self.staging.keep_steps_from(old);
        self.displays = Displays::Ready(applied);
        crate::demo::redraw(self, ctx);
    }

    /// Demo mode: a window command on the made-up windows.
    fn demo_window(&mut self, hwnd: isize, cmd: seraphim_win::winlist::WindowCommand) {
        use seraphim_win::winlist::WindowCommand;
        let Some(i) = self.windows.iter().position(|w| w.hwnd == hwnd) else {
            return;
        };
        // A double-click on a maximized window restores it, as Windows' own does.
        let cmd = match cmd {
            WindowCommand::Maximize if self.windows[i].maximized => WindowCommand::Restore,
            c => c,
        };
        match cmd {
            WindowCommand::BringToFront | WindowCommand::Keys(_) => {}
            WindowCommand::SendToBack => {
                let w = self.windows.remove(i);
                self.windows.push(w);
                self.demo_redraw = true;
                return;
            }
            WindowCommand::Minimize | WindowCommand::Close => {
                self.windows.remove(i);
                self.demo_restore.remove(&hwnd);
                self.demo_redraw = true;
                return;
            }
            WindowCommand::Borderless => {
                self.windows[i].borderless = !self.windows[i].borderless;
            }
            WindowCommand::OnTop(on) => self.windows[i].topmost = on,
            WindowCommand::Maximize => {
                let w = &self.windows[i];
                let centre = (w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2);
                let screen = self
                    .monitors()
                    .iter()
                    .filter(|m| m.mirror_of.is_none())
                    .find(|m| m.rect.contains(centre.0, centre.1))
                    .map(|m| m.rect);
                if let Some(screen) = screen {
                    self.demo_restore.insert(hwnd, self.windows[i].rect);
                    self.windows[i].rect = crate::demo::work_area(screen);
                    self.windows[i].maximized = true;
                }
            }
            WindowCommand::Restore => {
                if let Some(r) = self.demo_restore.remove(&hwnd) {
                    self.windows[i].rect = r;
                }
                self.windows[i].maximized = false;
            }
        }
        // Whatever was done to it, it's in front now (as Windows activates it).
        let w = self.windows.remove(i);
        self.windows.insert(0, w);
        self.demo_redraw = true;
    }

    /// Moves every window on the other monitors to `to`, each at its relative place and
    /// share of the screen (maximized ones maximized there). Windows that run as
    /// administrator can't be moved and are left.
    fn bring_windows_here(&mut self, to: IRect) {
        let windows = if self.is_demo() {
            self.windows.clone()
        } else {
            seraphim_win::winlist::top_windows()
        };
        let screens: Vec<IRect> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.rect)
            .collect();
        let mut moves = Vec::new();
        for w in windows.iter().filter(|w| !w.elevated) {
            let centre = (w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2);
            let Some(from) = screens
                .iter()
                .copied()
                .find(|r| r.contains(centre.0, centre.1))
            else {
                continue;
            };
            // Already there (on either screen of a joined pair too).
            if from == to || to.contains(centre.0, centre.1) {
                continue;
            }
            moves.push((
                w.hwnd,
                seraphim_core::layout::bring_window(w.rect, from, to),
            ));
        }
        tracing::info!(moved = moves.len(), "windows brought to one monitor");
        if self.is_demo() {
            for (hwnd, rect) in moves {
                if let Some(d) = self.windows.iter_mut().find(|d| d.hwnd == hwnd) {
                    d.rect = rect;
                }
            }
            self.demo_redraw = true;
        } else {
            seraphim_win::winlist::move_all(moves, true, None);
        }
        self.windows_at = None;
    }

    /// Quits without asking again.
    fn quit_now(&mut self, ctx: &Context) {
        self.quit_confirmed = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// The connected screens marked as ones the audience sees.
    pub(crate) fn audience_keys(&self) -> Vec<MonitorKey> {
        self.monitors()
            .iter()
            .filter(|m| self.show.is_audience(&m.key.id()))
            .map(|m| m.key.clone())
            .collect()
    }

    /// What isn't saved, for the exit prompt: the active profile's name and how many of
    /// its settings differ, or `None` when no profile is saved at all. Only asked when
    /// [`needs_save`](Self::needs_save).
    pub fn unsaved(&self) -> Option<(String, usize)> {
        let p = self.active_profile()?;
        let by = self.settings.profiles.match_by;
        let n = seraphim_core::profiles::differences(p, self.monitors(), by)
            + seraphim_core::profiles::join_differences(p, &self.joins, self.monitors(), by)
            + seraphim_core::profiles::audience_differences(
                p,
                &self.audience_keys(),
                self.monitors(),
                by,
            );
        Some((p.name.clone(), n))
    }

    /// Whether quitting should ask to save: nothing is saved yet and something would be
    /// lost (staged changes, joins), or the active profile's monitors are all here and
    /// something differs. Never in demo mode.
    fn needs_save(&self) -> bool {
        if self.is_demo() || self.monitors().is_empty() {
            return false;
        }
        // No profile saved yet: only when there's something to lose (changes staged but
        // not applied, or monitors joined), not every time Seraphim closes.
        if self.profiles.is_empty() {
            return !self.staging.changes(self.monitors()).is_empty() || !self.joins.is_empty();
        }
        let by = self.settings.profiles.match_by;
        self.active_profile().is_some_and(|p| {
            seraphim_core::profiles::match_monitors(p, self.monitors(), by)
                .missing
                .is_empty()
                && seraphim_core::profiles::differences(p, self.monitors(), by)
                    + seraphim_core::profiles::join_differences(p, &self.joins, self.monitors(), by)
                    + seraphim_core::profiles::audience_differences(
                        p,
                        &self.audience_keys(),
                        self.monitors(),
                        by,
                    )
                    > 0
        })
    }

    /// Writes a profile and puts it in the list (replacing one of the same name). If the
    /// write fails the list is left alone and the user is told. Returns whether it saved.
    fn store_profile(&mut self, p: Profile) -> bool {
        if let Err(e) = self.profile_store.save(&p) {
            self.profile_error("profile-save-failed", &p.name, &e);
            return false;
        }
        self.profiles.retain(|o| o.name != p.name);
        self.profiles.push(p);
        self.sort_profiles();
        true
    }

    /// Logs a profile file error and shows it.
    /// `title` is the Fluent id of what failed: "profile-save-failed" or
    /// "profile-delete-failed".
    fn profile_error(&self, title: &str, name: &str, e: &std::io::Error) {
        tracing::error!(error = %e, "{title}");
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(self.i18n.t_args(title, &[("name", name.to_owned().into())]))
            .set_description(crate::messages::profile_save_error(&self.i18n, e))
            .show();
    }

    fn sort_profiles(&mut self) {
        self.profiles.sort_by_key(|p| p.name.to_lowercase());
    }

    /// Applies the staged setup and starts the keep-or-revert countdown.
    #[cfg(feature = "apply")]
    /// Applies the staged changes. With `countdown`, the keep-or-revert dialog follows;
    /// without (a profile restored when its monitor connects), the change is kept and
    /// goes into History at once, so Undo can still take it back.
    fn apply_staged(&mut self, countdown: bool) {
        if self.is_demo() {
            tracing::info!("demo: Apply skipped (the monitors are made up)");
            return;
        }
        let monitors = self.monitors().to_vec();
        let changes = self.staging.changes(&monitors);
        if changes.is_empty() || self.pending.is_some() {
            return;
        }
        let targets: Vec<_> = self
            .staging
            .normalized()
            .into_iter()
            .filter_map(|t| {
                monitors
                    .iter()
                    .find(|m| m.key == t.key)
                    .map(|m| (m.target, t))
            })
            .collect();
        let result = seraphim_win::apply::snapshot()
            .and_then(|snapshot| seraphim_win::apply::apply(&targets).map(|()| snapshot));
        match result {
            Ok(snapshot) => {
                tracing::info!(changes = changes.len(), countdown, "applied");
                let secs = u64::from(self.settings.safety.revert_seconds.max(5));
                self.pending = Some(Pending {
                    snapshot,
                    before: seraphim_core::staging::Staging::new(&monitors)
                        .targets()
                        .to_vec(),
                    applied: self.staging.targets().to_vec(),
                    deadline: std::time::Instant::now() + std::time::Duration::from_secs(secs),
                    description: self.staged_description(&changes),
                });
                self.apply_error = None;
                self.staged_open = false;
                if !countdown {
                    self.keep_applied();
                }
            }
            Err(e) => {
                tracing::error!("apply: {e}");
                self.apply_error = Some(crate::messages::apply_error(&self.i18n, &e));
            }
        }
    }

    /// Keeps the applied change: it goes into History.
    #[cfg(feature = "apply")]
    fn keep_applied(&mut self) {
        if let Some(p) = self.pending.take() {
            self.history
                .set_max(self.settings.safety.history_size as usize);
            self.history.push(seraphim_core::history::Entry {
                when: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
                description: p.description,
                before: p.before,
            });
            self.save_history();
            self.staged_profile = None;
        }
    }

    /// Puts the active profile back when one of its monitors connects: staged, and in
    /// builds with Apply applied at once, without the keep-or-revert countdown (Undo in
    /// History takes it back). Skipped when the user has staged edits of their own, so
    /// those aren't overwritten, and while a countdown is running.
    fn restore_active_profile(&mut self, arrived: &[seraphim_core::model::MonitorKey]) {
        if arrived.is_empty() || self.is_demo() {
            return;
        }
        let Some(p) = self.active_profile() else {
            return;
        };
        let by = self.settings.profiles.match_by;
        let monitors = self.monitors();
        let ours = seraphim_core::profiles::match_monitors(p, monitors, by)
            .pairs
            .iter()
            .any(|&(_, mi)| arrived.contains(&monitors[mi].key));
        if !ours {
            return;
        }
        let name = p.name.clone();
        if !self.staging.changes(monitors).is_empty() {
            tracing::info!(
                "a monitor of the active profile connected; staged edits kept, profile not restored"
            );
            return;
        }
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            return;
        }
        tracing::info!("a monitor of the active profile connected: restoring the profile");
        self.load_profile(&name);
        #[cfg(feature = "apply")]
        self.apply_staged(false);
    }

    #[cfg(feature = "apply")]
    fn revert_applied(&mut self) {
        if let Some(p) = self.pending.take() {
            // Staged again once Windows reports the old setup back (the display change
            // that follows the revert would otherwise leave nothing staged).
            self.restage = Some(p.applied.clone());
            match seraphim_win::apply::restore(&p.snapshot) {
                Ok(()) => tracing::info!("reverted; the applied changes stay staged"),
                Err(e) => {
                    tracing::error!("revert: {e}");
                    self.apply_error = Some(crate::messages::apply_error(&self.i18n, &e));
                }
            }
        }
    }

    fn save_history(&self) {
        if let Err(e) = self.history.save(&self.startup.dirs.history_file()) {
            tracing::error!("saving history: {e}");
        }
    }

    /// "Display 2 → Portrait", "Display 2 → Portrait · +2 more" or "Loaded profile “Desk”".
    #[cfg(feature = "apply")]
    fn staged_description(&self, changes: &[seraphim_core::staging::Change]) -> String {
        if let Some(name) = &self.staged_profile {
            return self
                .i18n
                .t_args("history-profile", &[("name", name.clone().into())]);
        }
        let first = changes
            .first()
            .map(|c| crate::views::bottom_bar::change_label(self, c))
            .unwrap_or_default();
        if changes.len() > 1 {
            self.i18n.t_args(
                "history-more",
                &[
                    ("first", first.into()),
                    ("count", (changes.len() - 1).to_string().into()),
                ],
            )
        } else {
            first
        }
    }

    /// Stages the profile's settings for the connected monitors it knows (Apply then
    /// applies them, once applying is switched on).
    fn load_profile(&mut self, name: &str) {
        let Some(p) = self.profiles.iter().find(|p| p.name == name) else {
            return;
        };
        let monitors = match &self.displays {
            Displays::Ready(m) => m.as_slice(),
            _ => &[],
        };
        let by = self.settings.profiles.match_by;
        let missing = self.staging.edit(|s| s.stage_profile(p, monitors, by));
        // Joins and audience marks are Seraphim's own: in effect at once, nothing to
        // apply.
        let joins = p.joins_for(monitors, by);
        let marked = p.audience_for(monitors, by);
        let audience: Vec<(String, bool)> = monitors
            .iter()
            .map(|m| (m.key.id(), marked.contains(&m.key)))
            .collect();
        tracing::info!(
            "profile {name} staged: {} change(s), {missing} display(s) missing",
            self.staging.changes(monitors).len()
        );
        self.staged_profile = Some(name.to_owned());
        self.set_joins(joins);
        for (id, on) in audience {
            self.show.set_audience(&id, on);
        }
    }

    fn import_profiles(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(self.i18n.t("filter-profiles"), &["json"])
            .pick_file()
        else {
            return;
        };
        let imported = std::fs::read_to_string(&path)
            .map_err(profiles::ProfileError::from)
            .and_then(|t| profiles::import(&t));
        match imported {
            Ok(list) => {
                for mut p in list {
                    let existing: Vec<&str> =
                        self.profiles.iter().map(|p| p.name.as_str()).collect();
                    p.name = profiles::unique_name(&p.name, &existing);
                    self.store_profile(p);
                }
            }
            Err(e) => {
                tracing::error!("importing {}: {e}", crate::redact::path(&path));
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Error)
                    .set_title(self.i18n.t("import"))
                    .set_description(crate::messages::profile_error(&self.i18n, &e))
                    .show();
            }
        }
    }

    fn export_profiles(&mut self) {
        if self.profiles.is_empty() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter(self.i18n.t("filter-profiles"), &["json"])
            .set_file_name("seraphim-profiles.json")
            .save_file()
        else {
            return;
        };
        let bundle = profiles::export_bundle(&self.profiles);
        if let Err(e) = seraphim_core::settings::write_atomic(&path, bundle.as_bytes()) {
            tracing::error!("exporting to {}: {e}", crate::redact::path(&path));
        }
    }

    /// Puts nicknames and size overrides from the settings onto the monitor list.
    fn reapply_prefs(&mut self) {
        if let Displays::Ready(monitors) = &mut self.displays {
            apply_prefs(&self.settings, monitors);
        }
    }

    /// Esc pressed twice in quick succession, with nothing else to close: between the
    /// widget and the full window.
    fn escape_twice(&mut self, ctx: &Context, out: &mut Vec<Command>) {
        /// As quick as a double-click.
        const WITHIN: std::time::Duration = std::time::Duration::from_millis(500);
        if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        // Esc turns Identify off first.
        if self.identifying() && !ctx.egui_wants_keyboard_input() {
            self.last_escape = None;
            out.push(Command::Identify);
            return;
        }
        // The first Esc closes whatever is open; only Esc with nothing open counts.
        let busy = self.settings_open
            || self.profiles_open
            || self.save_as_open
            || self.exit_prompt
            || self.staged_open
            || self.history_open
            || self.confirm.is_some()
            || (self.pattern_window.is_some() && self.settings.ui.patterns_docked)
            || ctx.egui_wants_keyboard_input();
        if busy {
            self.last_escape = None;
            return;
        }
        let now = std::time::Instant::now();
        if self.last_escape.is_some_and(|t| now - t <= WITHIN) {
            self.last_escape = None;
            out.push(Command::WidgetMode);
        } else {
            self.last_escape = Some(now);
        }
    }

    /// In-app shortcuts (Settings → Shortcuts → In Seraphim).
    fn shortcuts(&self, ctx: &Context, out: &mut Vec<Command>) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        // A modal dialog (exit prompt, keep-or-revert countdown) takes the keyboard: the
        // shortcuts would stage or apply behind it.
        #[cfg(feature = "apply")]
        let countdown = self.pending.is_some();
        #[cfg(not(feature = "apply"))]
        let countdown = false;
        // In widget mode the full window's shortcuts would act on things out of sight.
        if self.settings_open
            || self.profiles_open
            || self.save_as_open
            || self.exit_prompt
            || countdown
            || self.widget.is_some()
        {
            return;
        }
        let ctrl = Modifiers::COMMAND;
        // Over a monitor's tile: Ctrl+B blacks out that screen; over one with a clock or
        // countdown, Space or Enter starts / pauses it, Ctrl+Enter resets it, and the
        // arrows add or take off time (↑ +10 min, ↓ −5, → +1, ← −1). They win over the
        // keys' other uses (Apply, nudging) while the pointer is there.
        let mut timer_keys = false;
        if !ctx.egui_wants_keyboard_input()
            && let Some(g) = self.hovered_screen(ctx)
        {
            ctx.input_mut(|i| {
                if i.consume_shortcut(&KeyboardShortcut::new(ctrl, Key::B)) {
                    out.push(Command::ToggleBlackout(g.clone()));
                }
            });
            // Digits typed over a tile: a countdown (`15`: minutes; `1830`: until 18:30),
            // started with Enter; Backspace takes one back, Esc drops them.
            let none = Modifiers::NONE;
            let typed = ctx.input_mut(|i| {
                let mut digits = match &self.typed {
                    Some((on, d)) if *on == g => d.clone(),
                    _ => String::new(),
                };
                // Not with Alt held: Alt+0 … Alt+5 are the screen's pattern and media keys
                // (`timer_keys`), and a plain-digit match would take them.
                for (n, key) in DIGIT_KEYS.iter().enumerate() {
                    if !i.modifiers.alt
                        && i.consume_key(none, *key)
                        && digits.len() < seraphim_core::show::TYPED_DIGITS
                    {
                        digits.push(char::from(b'0' + n as u8));
                    }
                }
                if !digits.is_empty() {
                    if i.consume_key(none, Key::Backspace) {
                        digits.pop();
                    }
                    if i.consume_key(none, Key::Escape) {
                        digits.clear();
                    }
                    if i.consume_key(none, Key::Enter) {
                        if let Some(mode) = seraphim_core::show::parse_typed(&digits) {
                            out.push(Command::Screen(g.clone(), ScreenEdit::Go(mode)));
                        }
                        digits.clear();
                    }
                }
                digits
            });
            if typed.is_empty() {
                if self.typed.is_some() {
                    out.push(Command::Typed(None));
                }
            } else {
                let hint = match seraphim_core::show::parse_typed(&typed) {
                    Some(seraphim_core::show::ClockMode::Until { .. }) => self.i18n.t_args(
                        "typed-until",
                        &[("time", format!("{}:{}", &typed[..2], &typed[2..]).into())],
                    ),
                    Some(seraphim_core::show::ClockMode::Stopwatch) => {
                        self.i18n.t("typed-stopwatch")
                    }
                    Some(_) => self
                        .i18n
                        .t_args("typed-minutes", &[("n", typed.clone().into())]),
                    None => self
                        .i18n
                        .t_args("typed-bad", &[("typed", typed.clone().into())]),
                };
                egui::Tooltip::always_open(
                    ctx.clone(),
                    egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("typed countdown")),
                    egui::Id::unique("typed countdown tip"),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| ui.label(hint));
                if self.typed.as_ref() != Some(&(g.clone(), typed.clone())) {
                    out.push(Command::Typed(Some((g.clone(), typed))));
                }
            }
            // Insert, Page Up, Home, End, Page Down, Delete (the Show panel's keys).
            if let Some(m) = self.monitors().iter().find(|m| m.gdi_name == g) {
                crate::views::pattern_window::timer_keys(ctx, self, m, out);
            }
            let has_clock = self
                .screen_id(&g)
                .is_some_and(|id| self.show.screen(&id).clock.is_some());
            if has_clock {
                timer_keys = true;
                ctx.input_mut(|i| {
                    let mut edit = |e| out.push(Command::Screen(g.clone(), e));
                    if i.consume_shortcut(&KeyboardShortcut::new(ctrl, Key::Enter)) {
                        edit(ScreenEdit::Reset);
                    }
                    if i.consume_key(none, Key::Space) || i.consume_key(none, Key::Enter) {
                        edit(ScreenEdit::StartPause);
                    }
                    for (key, mins) in [
                        (Key::ArrowUp, 10),
                        (Key::ArrowDown, -5),
                        (Key::ArrowRight, 1),
                        (Key::ArrowLeft, -1),
                    ] {
                        if i.consume_key(none, key) {
                            edit(ScreenEdit::Adjust(mins * 60));
                        }
                    }
                });
            }
        } else if self.typed.is_some() {
            // Off the tiles, digits typed there are dropped (no surprise countdown later).
            out.push(Command::Typed(None));
        }
        let table = [
            (ctrl, Key::T, Command::ToggleView),
            (ctrl, Key::P, Command::TogglePreview),
            (ctrl, Key::I, Command::ToggleInteractive),
            (ctrl, Key::J, Command::ToggleInspector),
        ];
        ctx.input_mut(|i| {
            for (mods, key, cmd) in table {
                if i.consume_shortcut(&KeyboardShortcut::new(mods, key)) {
                    out.push(cmd);
                }
            }
        });
        // Ctrl+Enter and Ctrl+Z belong to a text field while one is being typed in, and
        // there's no staging while read-only.
        if !ctx.egui_wants_keyboard_input() && !self.read_only() {
            ctx.input_mut(|i| {
                if i.consume_shortcut(&KeyboardShortcut::new(ctrl, Key::Enter)) {
                    out.push(Command::Apply);
                }
                let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
                // Ctrl+Shift+Z before Ctrl+Z, which would take it otherwise.
                if i.consume_shortcut(&KeyboardShortcut::new(ctrl_shift, Key::Z))
                    || i.consume_shortcut(&KeyboardShortcut::new(ctrl, Key::Y))
                {
                    out.push(Command::Redo);
                }
                if i.consume_shortcut(&KeyboardShortcut::new(ctrl, Key::Z)) {
                    out.push(Command::Undo);
                }
            });
        }
        // Arrow keys nudge the selected monitor on the Pixels canvas (Shift: the
        // Settings → Canvas step), unless a text field has the keyboard.
        let ui = &self.settings.ui;
        if ui.view == View::Graphical
            && ui.canvas_units == CanvasUnits::Pixels
            && !ctx.egui_wants_keyboard_input()
            && self.selected.is_some()
            && !self.read_only()
            && !timer_keys
        {
            let step = self.settings.canvas.nudge_shift_px as i32;
            ctx.input(|i| {
                let n = if i.modifiers.shift { step } else { 1 };
                for (key, d) in [
                    (Key::ArrowLeft, (-n, 0)),
                    (Key::ArrowRight, (n, 0)),
                    (Key::ArrowUp, (0, -n)),
                    (Key::ArrowDown, (0, n)),
                ] {
                    if i.key_pressed(key) {
                        out.push(Command::Nudge(d.0, d.1));
                    }
                }
            });
        }
        if self.staged_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::OpenStaged(false));
        }
        if self.history_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::OpenHistory(false));
        }
    }

    /// Widget mode (PLAN.md §1): previews only, no taskbar button, small; the window keeps
    /// its bottom-right corner where it was.
    fn enter_widget(&mut self, ctx: &Context) {
        // The widget has no Keep dialog: while one counts down, stay in the full window.
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            return;
        }
        let outer = ctx.input(|i| i.viewport().outer_rect);
        let Some(outer) = outer else {
            return;
        };
        self.widget = Some(WidgetRestore {
            rect: outer,
            maximized: self.maximized,
        });
        self.staged_open = false;
        self.history_open = false;
        if self.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        let size = self.widget_size;
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(WIDGET_MIN));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(outer.max - size));
        if let Some(h) = self.hwnd {
            seraphim_win::shell::set_taskbar_button(h, false);
        }
        self.restack(ctx);
        tracing::info!("widget mode");
    }

    fn exit_widget(&mut self, ctx: &Context) {
        let Some(w) = self.widget.take() else {
            return;
        };
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            self.widget_size = r.size();
        }
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(crate::MIN_SIZE.into()));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(w.rect.min));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(w.rect.size()));
        if w.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        if let Some(h) = self.hwnd {
            seraphim_win::shell::set_taskbar_button(h, true);
        }
        self.restack(ctx);
        tracing::info!("full window");
    }

    /// Starts or stops the update check to match Settings → Window & Tray.
    fn sync_update_check(&mut self, ctx: &Context) {
        let wanted = self.settings.window.check_updates && !self.is_demo();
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
        self.update_rx = seraphim_win::update::start(
            seraphim_core::update::REPO,
            std::time::Duration::from_secs(5),
            std::time::Duration::from_secs(24 * 60 * 60),
            move || repaint.request_repaint(),
        )
        .inspect_err(|e| tracing::warn!("update check thread: {e}"))
        .ok();
    }

    /// Takes the update check's answers.
    fn poll_update(&mut self) {
        let Some(rx) = &self.update_rx else { return };
        for answer in rx.try_iter().collect::<Vec<_>>() {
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
    }

    /// Interactive mode is on and has previews to work on (Graphical view, not the widget).
    pub fn interactive_active(&self) -> bool {
        let ui = &self.settings.ui;
        // The widget is all previews (they run even with Preview off); otherwise the
        // Graphical view's previews.
        ui.interactive && (self.widget.is_some() || (ui.preview && ui.view == View::Graphical))
    }

    /// Re-reads other apps' windows every 250 ms while Interactive mode is on.
    fn refresh_windows(&mut self) {
        if !self.interactive_active() || self.is_demo() {
            return;
        }
        let due = self
            .windows_at
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(250));
        if due {
            self.windows = seraphim_win::winlist::top_windows();
            self.windows_at = Some(std::time::Instant::now());
        }
    }

    /// Blackout on or off for one monitor (mirrors share their source's screen).
    fn toggle_blackout(&mut self, ctx: &Context, gdi: String) {
        if self.blackouts.remove(&gdi).is_some() {
            tracing::info!("blackout off: {gdi}");
        } else if self.task_manager {
            tracing::info!("blackout refused while Task Manager is open");
            return;
        } else {
            let Some(rect) = self
                .monitors()
                .iter()
                .find(|m| m.gdi_name == gdi)
                .map(|m| m.rect)
            else {
                return;
            };
            if self.is_demo() {
                tracing::info!(screen = %gdi, demo = true, "blackout on");
                self.blackouts.insert(gdi.clone(), None);
            } else {
                match seraphim_win::overlay::Blackout::open(rect) {
                    Ok(b) => {
                        tracing::info!("blackout on: {gdi}");
                        self.blackouts.insert(gdi.clone(), Some(b));
                    }
                    Err(e) => {
                        tracing::error!("blackout on {gdi}: {e}");
                        return;
                    }
                }
            }
        }
        if let Some(id) = self.screen_id(&gdi) {
            let on = self.blackouts.contains_key(&gdi);
            self.show.update(&id, |s| s.blackout = on);
        }
        self.restack(ctx);
    }

    /// Fades a monitor to black, or back (a long press on its eye).
    fn fade_blackout(&mut self, ctx: &Context, gdi: String) {
        let ms = self.settings.test_pattern.fade_ms;
        let till = std::time::Instant::now() + std::time::Duration::from_millis(u64::from(ms));
        if let Some(b) = self.blackouts.remove(&gdi) {
            if let Some(b) = b {
                b.fade(0, ms);
                self.fading_out
                    .push((till, gdi.clone(), b, Overlay::Blackout));
            }
            tracing::info!(screen = %gdi, "blackout fading off");
        } else {
            if self.task_manager {
                return;
            }
            let Some(rect) = self
                .monitors()
                .iter()
                .find(|m| m.gdi_name == gdi)
                .map(|m| m.rect)
            else {
                return;
            };
            if self.is_demo() {
                self.blackouts.insert(gdi.clone(), None);
            } else {
                match seraphim_win::overlay::Blackout::open_at(rect, 0) {
                    Ok(b) => {
                        b.fade(255, ms);
                        tracing::info!(screen = %gdi, "blackout fading on");
                        self.blackouts.insert(gdi.clone(), Some(b));
                    }
                    Err(e) => {
                        tracing::error!(screen = %gdi, error = %e, "blackout not opened");
                        return;
                    }
                }
            }
        }
        if let Some(id) = self.screen_id(&gdi) {
            let on = self.blackouts.contains_key(&gdi);
            self.show.update(&id, |s| s.blackout = on);
        }
        self.restack(ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(ms) + 50));
    }

    /// The monitor whose tile the pointer is over (canvas), by display name.
    fn hovered_screen(&self, ctx: &Context) -> Option<String> {
        let p = ctx.pointer_hover_pos()?;
        let tiles: Vec<(String, egui::Rect)> = ctx
            .data(|d| d.get_temp(egui::Id::unique(crate::views::canvas::TILE_RECTS_KEY)))
            .unwrap_or_default();
        tiles
            .into_iter()
            .find(|(_, r)| r.contains(p))
            .map(|(g, _)| g)
    }

    /// The `show.json` id of the monitor with this display name.
    pub fn screen_id(&self, gdi: &str) -> Option<String> {
        self.monitors()
            .iter()
            .find(|m| m.gdi_name == gdi)
            .map(|m| m.key.id())
    }

    /// Whether the audience sees this monitor (marked in Seraphim).
    pub fn is_audience(&self, key: &MonitorKey) -> bool {
        self.show.is_audience(&key.id())
    }

    /// Saves `show.json` when the show changed.
    fn save_show(&mut self) {
        if self.show == self.show_saved || self.is_demo() || !self.show_writable {
            return;
        }
        match self.show.save(&self.startup.dirs.show_file()) {
            Ok(()) => self.show_saved = self.show.clone(),
            Err(e) => {
                tracing::error!(error = %e, "saving show.json");
                // Don't try again every frame.
                self.show_saved = self.show.clone();
            }
        }
    }

    /// After the first reading of the monitors: puts back what each screen showed
    /// (blackouts, patterns) when Seraphim last ran. Seraphim stays above all of it.
    fn restore_show(&mut self, ctx: &Context) {
        if self.show_restored || self.monitors().is_empty() {
            return;
        }
        self.show_restored = true;
        let screens: Vec<(String, seraphim_core::show::Screen)> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| (m.gdi_name.clone(), self.show.live(&m.key.id())))
            .filter(|(_, s)| !s.is_clear())
            .collect();
        for (gdi, screen) in screens {
            if screen.blackout && !self.blackouts.contains_key(&gdi) {
                self.toggle_blackout(ctx, gdi.clone());
            }
            if screen.takes_input() {
                self.refresh_output(ctx, &gdi);
            }
            if screen.mask.is_some() {
                self.refresh_masks(&gdi, false);
            }
        }
        tracing::info!("show restored");
    }

    /// After a display change: each screen's output window and mask bars again, over its
    /// area now; those of screens that left go.
    fn relayer_screens(&mut self, ctx: &Context) {
        // Staged steps start over after a display change (`Staging::reconcile`).
        self.undo_into_history = 0;
        let here: Vec<String> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.gdi_name.clone())
            .collect();
        self.masks.retain(|g, _| here.contains(g));
        self.outputs.retain(|g, _| here.contains(g));
        for g in here {
            // A window over the old area is closed (quietly) and opened again.
            self.outputs.remove(&g);
            self.refresh_output(ctx, &g);
            self.refresh_masks(&g, false);
        }
        self.refresh_seams();
        // The captures start over: a display change can end them even where nothing moved.
        self.overlapped.clear();
        self.refresh_overlapped();
        self.restack(ctx);
    }

    /// Blacks out the audience screens, or every screen when none is marked; all back if
    /// they're all out already (the panic eye, top left of the canvas). `fade`: they fade
    /// out or in instead of at once.
    fn panic(&mut self, ctx: &Context, fade: bool) {
        let audience: Vec<String> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none() && self.show.is_audience(&m.key.id()))
            .map(|m| m.gdi_name.clone())
            .collect();
        let targets = if audience.is_empty() {
            self.monitors()
                .iter()
                .filter(|m| m.mirror_of.is_none())
                .map(|m| m.gdi_name.clone())
                .collect()
        } else {
            audience
        };
        let all_out = targets.iter().all(|g| self.blackouts.contains_key(g));
        for g in targets {
            if all_out == self.blackouts.contains_key(&g) {
                if fade {
                    self.fade_blackout(ctx, g);
                } else {
                    self.toggle_blackout(ctx, g);
                }
            }
        }
    }

    /// Whether the panic eye's screens (the audience's, or all) are all blacked out.
    pub fn panic_on(&self) -> bool {
        let screens: Vec<&Monitor> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .collect();
        let audience: Vec<&&Monitor> = screens
            .iter()
            .filter(|m| self.show.is_audience(&m.key.id()))
            .collect();
        let targets: Vec<&str> = if audience.is_empty() {
            screens.iter().map(|m| m.gdi_name.as_str()).collect()
        } else {
            audience.iter().map(|m| m.gdi_name.as_str()).collect()
        };
        !targets.is_empty() && targets.iter().all(|g| self.blackouts.contains_key(*g))
    }

    /// Applies Settings → Window & Tray → Hide from screen captures when it changed.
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

    /// Mute fades the sound out over the Fade Time and then mutes, keeping the level for
    /// later (Windows keeps it too, under the mute); unmute fades in from nothing to it.
    fn fade_mute(&mut self, ctx: &Context, mute: bool) {
        let Some(s) = &self.audio_state else {
            return;
        };
        let fade = std::time::Duration::from_millis(u64::from(self.settings.test_pattern.fade_ms));
        self.mute_fading_step = true;
        if mute {
            // Already fading out: the level to come back to stays the one from before.
            // Fading in from an unmute: the level it was going to.
            if self.mute_after.is_none() {
                let now = std::time::Instant::now();
                let level = self
                    .unmuting
                    .take()
                    .filter(|(until, _)| *until > now)
                    .map_or(s.volume, |(_, to)| to);
                self.unmute_to = Some(level);
                self.mute_after = Some((std::time::Instant::now() + fade, level));
                if let Some(s) = &mut self.audio_state {
                    // Shown as 0 % at once.
                    s.muted = true;
                }
                self.dispatch(ctx, Command::RampVolume(0.0));
            }
        } else {
            let to = self
                .mute_after
                .take()
                .map(|(_, level)| level)
                .or(self.unmute_to.take())
                .filter(|v| *v > 0.0)
                .or_else(|| (s.volume > 0.0).then_some(s.volume))
                .unwrap_or(seraphim_core::audio::UNMUTE_VOLUME);
            self.unmute_to = None;
            self.unmuting = Some((std::time::Instant::now() + fade, to));
            self.dispatch(ctx, Command::SetVolume(0.0));
            self.dispatch(ctx, Command::SetMute(false));
            self.dispatch(ctx, Command::RampVolume(to));
        }
        self.mute_fading_step = false;
    }

    /// The end of a mute's fade: muted, and the level put back under the mute.
    fn finish_mute(&mut self, ctx: &Context) {
        let Some((at, level)) = self.mute_after else {
            return;
        };
        let now = std::time::Instant::now();
        if now < at {
            ctx.request_repaint_after(at - now);
            return;
        }
        self.mute_after = None;
        self.mute_fading_step = true;
        self.dispatch(ctx, Command::SetMute(true));
        self.dispatch(ctx, Command::SetVolume(level));
        self.mute_fading_step = false;
    }

    /// Applies Settings → Window & Tray → Accent Color when it changed: Seraphim's cyan,
    /// or Windows' own (cyan when it can't be read, and in demo mode).
    fn accent_setting(&mut self, ctx: &Context) {
        use seraphim_core::settings::Accent;
        let want = self.settings.window.accent;
        if self.accent_applied == Some(want) {
            return;
        }
        let windows = (want == Accent::Windows && !self.is_demo())
            .then(seraphim_win::os::accent_rgb)
            .flatten();
        theme::set_accent(
            windows.map_or(theme::CYAN, |[r, g, b]| egui::Color32::from_rgb(r, g, b)),
        );
        theme::apply(ctx);
        self.accent_applied = Some(want);
    }

    /// Puts Seraphim and its overlays in order.
    ///
    /// Overlays (blackouts, masks, test patterns) are topmost, so they cover the taskbar
    /// too. Seraphim is topmost when it's the pinned widget, or while its window is on a
    /// screen an overlay covers: then it's put above them, so it's never hidden behind its
    /// own black. Otherwise the full window is a normal one.
    ///
    /// Among the overlays, what wins goes on top ([`overlay_layers`]): a blackout over
    /// everything, then a test pattern, then mask bars, then the clock and media.
    fn restack(&mut self, ctx: &Context) {
        let covered = self.on_covered_screen();
        self.above_overlays = covered;
        let top = (self.settings.ui.pinned && self.widget.is_some()) || covered;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(window_level(top)));
        let me = self.hwnd;
        if let Some(me) = me
            && top
        {
            seraphim_win::shell::set_topmost(me, true);
        }
        let outputs: Vec<(Overlay, seraphim_win::Hwnd)> = self
            .outputs
            .iter()
            .map(|(g, o)| {
                let layer = if self.pattern_on(g).is_some() {
                    Overlay::Pattern
                } else {
                    Overlay::Layers
                };
                (layer, o.win.hwnd())
            })
            .collect();
        let masks = self
            .masks
            .values()
            .flatten()
            .map(|b| (Overlay::Mask, b.hwnd()));
        let blackouts = self
            .blackouts
            .values()
            .flatten()
            .map(|b| (Overlay::Blackout, b.hwnd()));
        let fading = self
            .fading_out
            .iter()
            .map(|(_, _, b, layer)| (*layer, b.hwnd()));
        let seams = self.seams.iter().map(|(_, s)| (Overlay::Seam, s.hwnd()));
        let desktops = self
            .overlapped
            .iter()
            .map(|(_, d)| (Overlay::Desktop, d.hwnd()));
        let overlays = overlay_layers(
            desktops
                .chain(outputs)
                .chain(masks)
                .chain(seams)
                .chain(fading)
                .chain(blackouts),
        );
        // Each goes to the top of the band in turn: the last one ends highest.
        let any = !overlays.is_empty();
        for h in overlays {
            match me.filter(|_| top) {
                // Just under Seraphim, in the topmost band with it.
                Some(me) => seraphim_win::shell::place_below(h, me),
                None => seraphim_win::shell::set_topmost(h, true),
            }
        }
        // The floating Show panel goes above them all: it's never covered.
        if any
            && let Some(title) = views::pattern_window::window_title(self)
            && let Some(panel) = seraphim_win::shell::own_window(&title)
        {
            seraphim_win::shell::set_topmost(panel, true);
        }
    }

    /// Puts the overlays back over the taskbar, which raises itself when another window
    /// comes to the front. Checked about once a second while any overlay is up.
    fn keep_overlays_up(&mut self, ctx: &Context) {
        if !self.overlays_up() || self.is_demo() {
            self.last_foreground = None;
            return;
        }
        let front = seraphim_win::shell::foreground();
        if front != self.last_foreground {
            self.last_foreground = front;
            self.restack(ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    /// Whether any overlay window is up on a screen (a blackout, mask, output, seam).
    pub fn overlays_up(&self) -> bool {
        !self.blackouts.is_empty()
            || self.masks.values().any(|v| !v.is_empty())
            || !self.outputs.is_empty()
            || !self.seams.is_empty()
            || !self.overlapped.is_empty()
            || !self.fading_out.is_empty()
    }

    /// Re-stacks after a screen's pattern or mask changed, so what wins stays on top.
    fn restack_if_changed(
        &mut self,
        ctx: &Context,
        before: &seraphim_core::show::Screen,
        id: &str,
    ) {
        let after = self.show.live(id);
        if after.pattern != before.pattern || after.mask != before.mask {
            self.restack(ctx);
        }
    }

    /// Whether Seraphim's window sits on a screen one of its overlays covers.
    fn on_covered_screen(&self) -> bool {
        let Some(r) = self.self_rect.filter(|_| !self.is_demo()) else {
            return false;
        };
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        self.monitors().iter().any(|m| {
            let g = &m.gdi_name;
            (self.blackouts.contains_key(g)
                || self.fading_out.iter().any(|(_, f, ..)| f == g)
                || self.masks.get(g).is_some_and(|v| !v.is_empty())
                || self.outputs.contains_key(g))
                && (m.rect.x..m.rect.right()).contains(&cx)
                && (m.rect.y..m.rect.bottom()).contains(&cy)
        })
    }

    pub fn is_blacked_out(&self, gdi: &str) -> bool {
        self.blackouts.contains_key(gdi)
    }

    /// Minimizing is off while the monitor Seraphim's window is on is blacked out.
    pub fn minimize_blocked(&self) -> bool {
        // In demo mode the window's place is made up (the marker on the primary tile).
        if self.is_demo() {
            return false;
        }
        let Some(r) = self.self_rect else {
            return false;
        };
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        self.monitors().iter().any(|m| {
            self.is_blacked_out(&m.gdi_name)
                && (m.rect.x..m.rect.right()).contains(&cx)
                && (m.rect.y..m.rect.bottom()).contains(&cy)
        })
    }

    /// Once a second: is Task Manager open? Blackouts hide while it is.
    fn watch_task_manager(&mut self) {
        if self.blackouts.is_empty() && !self.task_manager {
            return;
        }
        let due = self
            .task_manager_checked
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
        if !due {
            return;
        }
        self.task_manager_checked = Some(std::time::Instant::now());
        let open = !self.is_demo() && seraphim_win::overlay::task_manager_open();
        if open != self.task_manager {
            self.task_manager = open;
            tracing::info!(
                "Task Manager {}: blackouts {}",
                if open { "open" } else { "closed" },
                if open { "hidden" } else { "back" }
            );
            for b in self.blackouts.values().flatten() {
                b.set_visible(!open);
            }
        }
    }

    /// Tells the DDC/CI reader which monitors to read.
    fn watch_ddc(&self, monitors: &[Monitor]) {
        let Some(ddc) = &self.ddc else {
            return;
        };
        ddc.watch(seraphim_win::ddc::targets_for(monitors));
    }

    /// The monitor's DDC/CI values, if it answered.
    pub fn ddc_of(&self, m: &Monitor) -> Option<&seraphim_core::ddc::DdcState> {
        self.ddc_state.get(&m.key.id()).filter(|s| s.responds())
    }

    /// Takes the newest display report and keeps the selection valid.
    fn poll_displays(&mut self, ctx: &Context) {
        let Some(report) = self.reports.try_iter().last() else {
            return;
        };
        match report {
            Ok(mut monitors) => {
                // Monitors that once shared a serial keep their port in the key.
                let mut shared = self.settings.shared_serials();
                seraphim_core::model::remember_shared_serials(&mut monitors, &mut shared);
                self.settings.mark_shared_serials(shared);
                apply_prefs(&self.settings, &mut monitors);
                // Settings broadcasts arrive often and usually change nothing.
                if matches!(&self.displays, Displays::Ready(prev) if *prev == monitors) {
                    return;
                }
                self.previews.displays_changed();
                tracing::info!(
                    "{} display(s): {}",
                    monitors.len(),
                    monitors
                        .iter()
                        .map(|m| format!("{} {}", m.gdi_name, m.full_model()))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                let still_there = self
                    .selected
                    .as_ref()
                    .is_some_and(|k| monitors.iter().any(|m| &m.key == k));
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
                }
                self.restore_active_profile(&arrived);
                // A reverted Apply: what was applied goes back into Staged.
                if let Some(setup) = self.restage.take() {
                    let missing = self.staging.edit(|s| s.stage_setup(&setup));
                    tracing::info!(missing, "reverted changes staged again");
                }
            }
            Err(e) => {
                tracing::error!("reading displays: {e}");
                self.displays = Displays::Failed(e);
            }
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

    /// Writes `seraphim.conf` if anything changed, at most every 0.5 s (dragging a value
    /// changes it every frame). Without a context (on exit) it writes at once.
    fn persist(&mut self, ctx: Option<&Context>) {
        const MIN_GAP: std::time::Duration = std::time::Duration::from_millis(500);
        if self.settings == self.saved || !self.startup.settings_writable {
            return;
        }
        if let Some(ctx) = ctx
            && self.last_save.is_some_and(|t| t.elapsed() < MIN_GAP)
        {
            ctx.request_repaint_after(MIN_GAP);
            return;
        }
        self.last_save = Some(std::time::Instant::now());
        match self.settings.save(&self.settings_path) {
            Ok(()) => tracing::debug!("saved {}", crate::redact::path(&self.settings_path)),
            Err(e) => tracing::error!(
                "couldn't save {}: {e}",
                crate::redact::path(&self.settings_path)
            ),
        }
        // Don't retry every frame on failure; the next change tries again.
        self.saved = self.settings.clone();
    }

    /// What to capture this frame (PLAN.md §1 "Previews"): nothing when previews are off
    /// or paused; 1 fps thumbnails in the Tabular view; otherwise the toolbar's rate at
    /// the tiles' size, slowed down in the background as Settings → Preview says.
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
        if (self.hidden || minimized) && s.preview.pause_when_hidden {
            return Vec::new();
        }
        let background = !focused || occluded || self.hidden || minimized;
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
                let adapts =
                    s.ui.fps_adaptive && (self.widget.is_some() || s.ui.view == View::Graphical);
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

    /// Mouse between screens: the hook runs while the setting is on (not in demo mode,
    /// whose monitors aren't the real ones) and follows display changes.
    fn mouse_edges(&mut self) {
        use seraphim_win::edges::MouseEdges as Hook;
        let mode = if self.is_demo() || self.mouse_edges_failed {
            MouseEdges::Off
        } else {
            self.settings.mouse_edges
        };
        let (old_mode, old_rects) = &self.mouse_edges_for;
        let same = *old_mode == mode
            && old_rects.len() == self.monitors().len()
            && old_rects
                .iter()
                .zip(self.monitors())
                .all(|(r, m)| *r == m.rect);
        if same {
            return;
        }
        let rects: Vec<IRect> = self.monitors().iter().map(|m| m.rect).collect();
        let wrap = mode == MouseEdges::Wrap;
        match (mode, self.mouse_edges.is_some()) {
            (MouseEdges::Off, _) => self.mouse_edges = None,
            (_, true) => Hook::set(rects.clone(), wrap),
            (_, false) => match Hook::start(rects.clone(), wrap) {
                Ok(h) => self.mouse_edges = Some(h),
                Err(e) => {
                    tracing::warn!(error = %e, "mouse between screens: hook not installed");
                    self.mouse_edges_failed = true;
                }
            },
        }
        self.mouse_edges_for = (mode, rects);
    }

    /// The keyboard's volume keys move Seraphim's volume, in its own steps, while its
    /// window has focus and there's an output (not in demo mode, which leaves the real
    /// keyboard alone). Otherwise Windows handles them as usual.
    fn volume_keys(&mut self, ctx: &Context) {
        use seraphim_win::volume_keys::VolumeKeys;
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let want = focused
            && !self.hidden
            && !self.is_demo()
            && !self.volume_keys_failed
            && self
                .audio_state
                .as_ref()
                .is_some_and(|s| s.default_output().is_some());
        match (want, self.volume_keys.is_some(), self.hwnd) {
            (true, false, Some(h)) => {
                let repaint = ctx.clone();
                match VolumeKeys::start(h, move || repaint.request_repaint()) {
                    Ok(k) => self.volume_keys = Some(k),
                    Err(e) => {
                        tracing::warn!(error = %e, "volume keys: hook not installed");
                        self.volume_keys_failed = true;
                    }
                }
            }
            // Kept while a swallowed key is held, so Windows never gets half a press.
            (false, true, _) if !self.volume_keys.as_ref().is_some_and(VolumeKeys::holding) => {
                self.volume_keys = None;
            }
            _ => {}
        }
        // Keys the hook swallowed are taken only with somewhere to apply them.
        if self.audio_state.is_none() {
            return;
        }
        let keys = self
            .volume_keys
            .as_ref()
            .map(VolumeKeys::take)
            .unwrap_or_default();
        for key in keys {
            let Some(s) = &self.audio_state else {
                continue;
            };
            let (volume, muted) = seraphim_core::audio::press(s.volume, s.muted, key);
            // SetVolume and SetMute update `audio_state` at once, so a burst of presses
            // (a held key) steps on from each other.
            if volume != s.volume {
                self.dispatch(ctx, Command::SetVolume(volume));
            }
            if self.audio_state.as_ref().is_some_and(|s| s.muted != muted) {
                self.dispatch(ctx, Command::SetMute(muted));
            }
        }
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

impl eframe::App for SeraphimApp {
    /// Runs every frame, and also while the window is hidden in the tray.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.capture_setting();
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
        self.closing_outputs.retain(|(until, _)| *until > now);
        if self.is_demo() && std::mem::take(&mut self.demo_redraw) {
            crate::demo::redraw(self, ctx);
        }
        // Coming forward: overlays go back just below Seraphim (another app may have been
        // above them).
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        if focused && !self.was_focused {
            self.restack(ctx);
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
        self.imported_media(ctx);
        self.downloaded(ctx);
        self.turned_image(ctx);
        self.control_requests(ctx);
        // Blackouts that faded out close now.
        let now = std::time::Instant::now();
        let fading = self.fading_out.len();
        self.fading_out.retain(|(till, ..)| *till > now);
        if self.fading_out.len() != fading {
            // Seraphim may leave the topmost band now the black is gone.
            self.restack(ctx);
        }
        self.keep_overlays_up(ctx);
        self.tick_clocks(ctx);
        self.finish_video_stop(ctx);
        self.save_show();
        self.sync_update_check(ctx);
        self.poll_update();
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
        if let Some(u) = &self.usage {
            u.set_notify(self.settings.show_usage);
        }
        seraphim_win::freeze::doing("mouse hooks");
        self.find_mouse(ctx);
        self.mouse_edges();
        self.pattern_events(ctx);
        if let Some(h) = &mut self.hotkeys {
            h.sync(&self.settings.shortcuts);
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
                    | crate::hotkeys::HotkeyAction::ClockReset => {
                        let edit = if action == crate::hotkeys::HotkeyAction::ClockStart {
                            ScreenEdit::StartPause
                        } else {
                            ScreenEdit::Reset
                        };
                        // The pattern window's monitor, else the selected one.
                        let target = self
                            .pattern_target()
                            .or_else(|| {
                                let k = self.selected.as_ref()?;
                                self.monitors().iter().find(|m| &m.key == k)
                            })
                            .map(|m| m.gdi_name.clone());
                        if let Some(g) = target {
                            self.dispatch(ctx, Command::Screen(g, edit));
                        }
                    }
                }
            }
        }
        if self.pattern_image.is_none()
            && !self.settings.test_pattern.image.is_empty()
            && !self.pattern_image_tried
        {
            self.pattern_image_tried = true;
            self.load_pattern_image(ctx);
        }
        // Copied only when the workers publish something new.
        if let Some(s) = self.ddc.as_ref().and_then(|d| d.newer(&mut self.ddc_seen)) {
            self.ddc_state = s;
        }
        if let Some(s) = self
            .audio
            .as_ref()
            .and_then(|a| a.newer(&mut self.audio_seen))
        {
            let mut s = s;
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
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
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
            && self.settings.ui.fps_adaptive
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
        self.sound_events();
        // The soundboard's keys work in the widget too: Ctrl+1 … Ctrl+9 (a playlist: next),
        // Ctrl+Shift+1 … 9 (back, or stop), Ctrl+0 (stop all, fading).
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
                    (0, _) => Command::StopSounds,
                    (d, true) => Command::SoundBack(d - 1),
                    (d, false) => Command::PlaySound(d - 1),
                });
            }
        }

        // Ctrl+W: widget mode and back; Ctrl+Shift+W: quit (asking first, as any quit
        // does, when there's something unsaved). Both in the full window and the widget,
        // unless a dialog has the keyboard.
        if !(self.settings_open || self.profiles_open || self.save_as_open || self.exit_prompt) {
            use egui::{Key, KeyboardShortcut, Modifiers};
            ctx.input_mut(|i| {
                let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
                if i.consume_shortcut(&KeyboardShortcut::new(ctrl_shift, Key::W)) {
                    cmds.push(Command::Quit);
                } else if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::W)) {
                    cmds.push(Command::WidgetMode);
                }
            });
        }

        if self.widget.is_some() {
            views::widget::show(ui, self, &mut cmds);
            // A pinned Show panel stays up beside the widget.
            if self.pattern_window.as_ref().is_some_and(|w| w.on_top) {
                views::pattern_window::floating(ui, self, &mut cmds);
            }
            chrome::resize_edges(ui, &mut cmds);
            for cmd in cmds {
                self.dispatch(&ctx, cmd);
            }
            seraphim_win::freeze::doing("saving settings");
            self.persist(Some(&ctx));
            seraphim_win::freeze::doing("drawing or showing a frame");
            return;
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
                views::pattern_window::docked(ui, self, &mut cmds);
                views::table::show(ui, self, &mut cmds);
            }
        }
        if self.confirm.is_some() {
            dialogs::confirm::show(ui, self, &mut cmds);
        }
        views::pattern_window::floating(ui, self, &mut cmds);
        if self.settings_open {
            dialogs::settings::show(ui, self, &mut cmds);
        }
        if self.profiles_open {
            dialogs::profiles::show(ui, self, &mut cmds);
        }
        if self.save_as_open {
            dialogs::profiles::save_as(ui, self, &mut cmds);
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
        self.settings.window.geometry = if self.settings.window.remember_geometry {
            self.live_geometry
        } else {
            None
        };
        // Overlays never outlive Seraphim.
        self.blackouts.clear();
        // Quitting during the keep-or-revert countdown is not a Keep: put the old setup
        // back, as when the countdown runs out.
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            tracing::info!("exit during the countdown: reverting");
            self.revert_applied();
        }
        self.persist(None);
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
        theme::BG.to_normalized_gamma_f32()
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

/// Where the full window was before widget mode.
pub struct WidgetRestore {
    rect: egui::Rect,
    maximized: bool,
}

/// The smallest widget, in points: its buttons (Interactive, frame rate, readout, Pin,
/// exit) fit in one row, with room for previews under them.
const WIDGET_MIN: egui::Vec2 = egui::vec2(300.0, 140.0);

/// A file's name from its full path (or the name itself).
fn file_name_of(name: &str) -> String {
    std::path::Path::new(name)
        .file_name()
        .map_or_else(|| name.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// What the soundboard plays now.
#[derive(Debug)]
struct NowPlaying {
    slot: usize,
    /// The player's id for it ([`seraphim_win::sound::Sounds::play`]).
    id: u64,
    /// The button's file (a playlist, or the sound itself).
    file: String,
    entries: Vec<seraphim_core::playlist::Entry>,
    at: usize,
    playlist: bool,
}

/// How often the UI wakes while a clock shows: four times a second, so the second's
/// change is never more than a quarter of a second late on the tiles.
const CLOCK_TICK: std::time::Duration = std::time::Duration::from_millis(250);
/// How long the control pipe waits for the UI thread's answer before telling the CLI
/// it failed: a frame takes milliseconds; this only covers a busy or frozen UI.
const CONTROL_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
/// For a screenshot: an 8K screen's PNG takes a few seconds to encode and write.
const SCREENSHOT_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);
/// A clock message in `state` is cut to this many characters, so the reply always fits
/// the control pipe's message, however many screens have long messages.
const STATE_MESSAGE_CHARS: usize = 500;
/// Recent pictures' previews in the pattern window, px (they're drawn 68 × 40).
const RECENT_THUMB: (u32, u32) = (96, 64);
/// The digit keys, 0 to 9, for typed countdowns.
const DIGIT_KEYS: [egui::Key; 10] = [
    egui::Key::Num0,
    egui::Key::Num1,
    egui::Key::Num2,
    egui::Key::Num3,
    egui::Key::Num4,
    egui::Key::Num5,
    egui::Key::Num6,
    egui::Key::Num7,
    egui::Key::Num8,
    egui::Key::Num9,
];
/// The chosen picture's preview in the swatch and picker, longest side in pixels.
const PREVIEW_SIDE: f64 = 136.0;
/// The media picture's copy for the tiles, px on its longer side: sharp on a large tile
/// at 200 %.
pub const SHARP_SIDE: f64 = 1600.0;

/// A request from `seraphim-cli`, and where its answer goes.
type ControlRequest = (
    seraphim_core::control::Request,
    std::sync::mpsc::Sender<seraphim_core::control::Reply>,
);

impl SeraphimApp {
    /// Answers `seraphim-cli`'s requests: the same commands as the UI's buttons.
    fn control_requests(&mut self, ctx: &Context) {
        let Some(rx) = &self.control_rx else {
            return;
        };
        let requests: Vec<ControlRequest> = rx.try_iter().collect();
        for (request, reply_to) in requests {
            // A screenshot is drawn here and saved on a worker, which answers.
            if let seraphim_core::control::Request::Screenshot {
                target,
                path,
                replace,
            } = request
            {
                tracing::info!(replace, "seraphim-cli request: screenshot");
                match self.control_screenshot(&target, std::path::Path::new(&path), replace) {
                    Ok(job) => {
                        let spawned = std::thread::Builder::new()
                            .name("cli-screenshot".into())
                            .spawn(move || {
                                let reply = match job() {
                                    Ok(()) => seraphim_core::control::Reply::ok(),
                                    Err(e) => {
                                        tracing::warn!(error = %e, "screenshot not saved");
                                        seraphim_core::control::Reply::failed(e)
                                    }
                                };
                                let _ = reply_to.send(reply);
                            });
                        if let Err(e) = spawned {
                            tracing::error!(error = %e, "screenshot not saved");
                        }
                    }
                    Err(reply) => {
                        let _ = reply_to.send(reply);
                    }
                }
                continue;
            }
            let reply = self.control(ctx, request);
            let _ = reply_to.send(reply);
        }
    }

    /// The screens Black Out All Other Screens acts on for screen `keep` (a display name):
    /// every other, but no duplicate, nor any screen where `keep` is (a blackout there
    /// would cover it too).
    pub fn others_than(&self, keep: &str) -> Vec<String> {
        let kept = self
            .monitors()
            .iter()
            .find(|m| m.gdi_name == keep)
            .map(|m| m.rect);
        self.monitors()
            .iter()
            .filter(|m| m.gdi_name != keep && m.mirror_of.is_none() && Some(m.rect) != kept)
            .map(|m| m.gdi_name.clone())
            .collect()
    }

    /// The screens a request names (display names), or why there are none.
    fn control_targets(
        &self,
        target: &seraphim_core::control::Target,
    ) -> Result<Vec<String>, seraphim_core::control::Reply> {
        use seraphim_core::control::{Reply, Target};
        let screens = self.monitors().iter().filter(|m| m.mirror_of.is_none());
        let found: Vec<String> = match target {
            Target::Number(n) => screens
                .filter(|m| m.number == *n)
                .map(|m| m.gdi_name.clone())
                .collect(),
            Target::Id(id) => screens
                .filter(|m| &m.key.id() == id)
                .map(|m| m.gdi_name.clone())
                .collect(),
            Target::All => screens.map(|m| m.gdi_name.clone()).collect(),
            Target::Audience => screens
                .filter(|m| self.show.is_audience(&m.key.id()))
                .map(|m| m.gdi_name.clone())
                .collect(),
        };
        if found.is_empty() {
            return Err(Reply::not_found(format!("no monitor {target:?}")));
        }
        Ok(found)
    }

    fn control(
        &mut self,
        ctx: &Context,
        request: seraphim_core::control::Request,
    ) -> seraphim_core::control::Reply {
        use seraphim_core::control::{Reply, Request, Switch, Timer};
        use seraphim_core::show::ClockMode;
        tracing::info!("seraphim-cli request");
        let targets = |app: &Self, t| app.control_targets(t);
        match request {
            Request::Blackout { target, state } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let all_on = gdis.iter().all(|g| self.blackouts.contains_key(g));
                let want = match state {
                    Switch::On => true,
                    Switch::Off => false,
                    Switch::Toggle => !all_on,
                };
                for g in gdis {
                    if self.blackouts.contains_key(&g) != want {
                        self.toggle_blackout(ctx, g);
                    }
                }
                Reply::ok()
            }
            Request::Pattern { target, pattern } => {
                let pattern = match pattern
                    .as_deref()
                    .map(seraphim_core::patterns::Pattern::from_name)
                {
                    Some(None) => return Reply::not_found("no such pattern"),
                    // Your own: only one there's a file for.
                    Some(Some(p @ seraphim_core::patterns::Pattern::Extra(n)))
                        if !self.folders.pattern_files.contains_key(&p) =>
                    {
                        return Reply::not_found(format!("no pattern file numbered {n:02}"));
                    }
                    Some(p) => p,
                    None => None,
                };
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                // A script acts on the screen: the section goes Live, after the change
                // (so a pattern held on Stage never shows on the way).
                for g in gdis {
                    let live = ScreenEdit::Stage(seraphim_core::show::Section::Pattern, false);
                    self.show_pattern(ctx, g.clone(), pattern);
                    self.dispatch(ctx, Command::Screen(g, live));
                }
                Reply::ok()
            }
            Request::Live {
                target,
                section,
                state,
            } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                for g in gdis {
                    let Some(id) = self.screen_id(&g) else {
                        continue;
                    };
                    let staged = self.show.screen(&id).staged;
                    let edit = match section {
                        Some(sec) => ScreenEdit::Stage(
                            sec,
                            match state {
                                Switch::On => false,
                                Switch::Off => true,
                                Switch::Toggle => !staged.get(sec),
                            },
                        ),
                        None => ScreenEdit::StageAll(match state {
                            Switch::On => false,
                            Switch::Off => true,
                            // Toggle: all on Stage unless something already is.
                            Switch::Toggle => staged.is_none(),
                        }),
                    };
                    self.dispatch(ctx, Command::Screen(g, edit));
                }
                Reply::ok()
            }
            Request::Audience { target, state } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                for g in gdis {
                    if let Some(id) = self.screen_id(&g) {
                        let on = match state {
                            Switch::On => true,
                            Switch::Off => false,
                            Switch::Toggle => !self.show.is_audience(&id),
                        };
                        self.show.set_audience(&id, on);
                    }
                }
                Reply::ok()
            }
            Request::Timer { target, timer } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                // Pause and reset act on a clock already there: with none on any of the
                // screens there's nothing to do, which the caller is told. A message
                // shows with a clock or alone.
                let needs_clock = matches!(timer, Timer::Pause | Timer::Reset | Timer::Lap);
                if needs_clock
                    && !gdis.iter().any(|g| {
                        self.screen_id(g)
                            .is_some_and(|id| self.show.screen(&id).clock.is_some())
                    })
                {
                    return Reply::not_found("no clock or countdown on that screen");
                }
                let edits: Vec<ScreenEdit> = match timer {
                    Timer::Start { secs } => vec![
                        ScreenEdit::Clock(Some(ClockMode::Minutes { secs })),
                        ScreenEdit::StartPause,
                    ],
                    Timer::To { minute_of_day } => vec![
                        ScreenEdit::Clock(Some(ClockMode::Until { minute_of_day })),
                        ScreenEdit::StartPause,
                    ],
                    Timer::Clock => vec![ScreenEdit::Clock(Some(ClockMode::Clock))],
                    Timer::Stopwatch => vec![
                        ScreenEdit::Clock(Some(ClockMode::Stopwatch)),
                        ScreenEdit::StartPause,
                    ],
                    Timer::Pause => vec![ScreenEdit::StartPause],
                    Timer::Reset => vec![ScreenEdit::Reset],
                    Timer::Lap => vec![ScreenEdit::Lap],
                    Timer::Message { text } => vec![ScreenEdit::Message(text)],
                    Timer::Off => vec![ScreenEdit::Clock(None)],
                };
                // A script acts on the screen: the timer goes Live, after the change (so a
                // timer held on Stage never shows on the way).
                let edits: Vec<ScreenEdit> = edits
                    .into_iter()
                    .chain(std::iter::once(ScreenEdit::Stage(
                        seraphim_core::show::Section::Timer,
                        false,
                    )))
                    .collect();
                for g in gdis {
                    for e in &edits {
                        self.dispatch(ctx, Command::Screen(g.clone(), e.clone()));
                    }
                }
                Reply::ok()
            }
            Request::Sound { slot, action } => {
                use seraphim_core::control::SoundAction;
                if let Some(i) = slot {
                    let files = seraphim_core::sounds::slots(&self.folders.sound_files);
                    if files.get(i).is_none_or(Option::is_none) {
                        return Reply::not_found(format!("no sound on button {}", i + 1));
                    }
                }
                let command = match (slot, action) {
                    (Some(i), SoundAction::Play) => Command::PlaySound(i),
                    (Some(i), SoundAction::Back) => Command::SoundBack(i),
                    (Some(i), SoundAction::Stop) => Command::StopSound(i),
                    (Some(i), SoundAction::Loop(state)) => {
                        let on = match state {
                            Switch::On => true,
                            Switch::Off => false,
                            Switch::Toggle => !self.settings.sounds.looping(i),
                        };
                        Command::SetLooping(i, on)
                    }
                    (None, _) => Command::StopSounds,
                };
                self.dispatch(ctx, command);
                Reply::ok()
            }
            Request::BlackoutOthers { target, state } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                let [keep] = gdis.as_slice() else {
                    return Reply::failed("blackout others: name one screen");
                };
                let others = self.others_than(keep);
                let others_out =
                    !others.is_empty() && others.iter().all(|g| self.is_blacked_out(g));
                let on = match state {
                    Switch::On => true,
                    Switch::Off => false,
                    Switch::Toggle => !others_out,
                };
                self.dispatch(ctx, Command::BlackoutOthers(keep.clone(), on));
                Reply::ok()
            }
            Request::Media { target, recent } => {
                let gdis = match targets(self, &target) {
                    Ok(g) => g,
                    Err(r) => return r,
                };
                if let Some(n) = recent {
                    let list = self.settings.test_pattern.recent();
                    let Some(name) = n
                        .checked_sub(1)
                        .and_then(|k| list.get(k))
                        .map(|s| (*s).to_owned())
                    else {
                        return Reply::not_found(format!("no recent media {n}"));
                    };
                    if n > 1 {
                        self.dispatch(ctx, Command::UseRecentImage(name));
                    }
                }
                // Live, as Alt+1 … Alt+5 do; off takes it off the screen.
                for g in gdis {
                    self.dispatch(
                        ctx,
                        Command::Screen(g.clone(), ScreenEdit::Media(recent.is_some())),
                    );
                    if recent.is_some() {
                        self.dispatch(
                            ctx,
                            Command::Screen(
                                g,
                                ScreenEdit::Stage(seraphim_core::show::Section::Media, false),
                            ),
                        );
                    }
                }
                Reply::ok()
            }
            Request::SyncOffset { ms } => {
                let range = seraphim_core::settings::SYNC_OFFSET_MS;
                if !range.contains(&ms) {
                    return Reply::failed("sync offset: between -500 and 500 ms");
                }
                seraphim_win::sync_audio::set_offset_ms(ms);
                self.settings.test_pattern.sync_offset_ms = ms;
                Reply::ok()
            }
            Request::ProfileLoad { name } => {
                if !self.profiles.iter().any(|p| p.name == name) {
                    return Reply::not_found(format!("no profile {name}"));
                }
                self.dispatch(ctx, Command::SelectProfile(name));
                Reply::ok()
            }
            Request::State => Reply::with(self.control_state()),
            // Answered in `control_requests` (saved on a worker).
            Request::Screenshot { .. } => Reply::failed("screenshot taken elsewhere"),
        }
    }

    /// `state`: what every screen shows, and the media, as JSON for scripts.
    fn control_state(&self) -> serde_json::Value {
        use serde_json::json;
        let now = seraphim_win::os::now();
        let screens: Vec<serde_json::Value> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| {
                let id = m.key.id();
                // What the screen shows: sections held on Stage aren't on it.
                let s = self.show.live(&id);
                // Sections in Preview (switched off the screen, empty or not): a script
                // can tell what waits, and put the switches back.
                let held = self.show.screen(&id);
                let preview: Vec<&str> = seraphim_core::show::Section::ALL
                    .into_iter()
                    .filter(|x| held.staged.get(*x))
                    .map(seraphim_core::show::Section::name)
                    .collect();
                json!({
                    "preview": preview,
                    "number": m.number,
                    "id": id,
                    "primary": m.primary,
                    "audience": self.show.is_audience(&id),
                    "blackout": self.is_blacked_out(&m.gdi_name),
                    "output_open": self.outputs.contains_key(&m.gdi_name),
                    "pattern": s.pattern.map(seraphim_core::patterns::Pattern::name),
                    "media": s.media.is_some(),
                    "mask": s.mask.is_some(),
                    "clock": s.clock.as_ref().map(|c| {
                        let face = c.face(now);
                        json!({
                            "mode": c.mode,
                            "digits": face.digits,
                            "running": c.running(),
                            "laps": face.laps,
                        })
                    }),
                    "message": s.message.chars().take(STATE_MESSAGE_CHARS).collect::<String>(),
                })
            })
            .collect();
        let kind = if self.pattern_video.is_some() {
            "video"
        } else if self
            .pattern_image
            .as_ref()
            .is_some_and(|i| i.animation.is_some())
        {
            "animation"
        } else if self.pattern_image.is_some() {
            "picture"
        } else {
            "none"
        };
        json!({
            "demo": self.is_demo(),
            "screens": screens,
            "sounds": {
                "playing": self.sound_playing().map(|i| i + 1),
                "looping": (1..=seraphim_core::sounds::MAX_SLOTS)
                    .filter(|n| self.settings.sounds.looping(n - 1))
                    .collect::<Vec<_>>(),
            },
            "sync_offset_ms": self.settings.test_pattern.sync_offset_ms,
            "media": {
                "kind": kind,
                "fit": self.settings.test_pattern.fit,
                "scale_pct": self.settings.test_pattern.scale_pct,
                "video_paused": self.video_paused,
            },
        })
    }

    /// `screenshot`: one screen as its output window draws it, the clock's message too (a
    /// blackout is black; a video, drawn by its player, isn't in it). Drawn now; the
    /// returned job saves it as a PNG at `path` (off the UI thread: encoding a big screen
    /// takes a while): a new file, or over the one there when `replace` is set.
    ///
    /// # Errors
    ///
    /// The reply to send when it can't be taken (no such screen, a bad path).
    fn control_screenshot(
        &self,
        target: &seraphim_core::control::Target,
        path: &std::path::Path,
        replace: bool,
    ) -> Result<impl FnOnce() -> Result<(), String> + Send + 'static, seraphim_core::control::Reply>
    {
        use seraphim_core::control::Reply;
        let is_png = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if !path.is_absolute() || !is_png {
            return Err(Reply::failed("the path must be absolute and end in .png"));
        }
        let gdis = self.control_targets(target)?;
        let [gdi] = gdis.as_slice() else {
            return Err(Reply::failed("a screenshot is of one screen"));
        };
        let m = self
            .monitors()
            .iter()
            .find(|m| &m.gdi_name == gdi)
            .ok_or_else(|| Reply::not_found("no such screen"))?;
        let (w, h) = (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32);
        let screen = self.show.live(&m.key.id());
        let bgra = if self.is_blacked_out(gdi) {
            let mut b = vec![0u8; (w * h * 4) as usize];
            b.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            b
        } else {
            let state = self.output_state(&screen, &m.key);
            let mut frame = render_screen(&state, screen.pattern, w, h);
            // The clock's message, which the window draws over the pixels.
            frame.flatten_text(w, h);
            frame.pixels
        };
        let path = path.to_path_buf();
        Ok(move || {
            let mut rgba = bgra;
            rgba.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
            let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("picture size")?;
            // Encoded whole first: a failure leaves any file at `path` as it was.
            let mut png = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            seraphim_core::control::save_screenshot(&path, png.get_ref(), replace)
                .map_err(|e| e.to_string())
        })
    }
}

/// Seraphim's overlay windows, by what wins on a screen: later ones go above earlier ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Overlay {
    /// An overlapped desktop's shifted copy: the desktop itself, under all of Seraphim's
    /// own pictures.
    Desktop,
    /// An output window drawing the clock, timer or media (no pattern).
    Layers,
    /// Mask bars: over the picture, under a pattern.
    Mask,
    /// An output window showing a test pattern: over masks, clock and media.
    Pattern,
    /// A joined pair's seam line: over the picture, so it marks the seam on anything.
    Seam,
    /// A blackout: over everything.
    Blackout,
}

/// The overlays' windows in the order to raise them, lowest first (each raised to the top
/// in turn, the last ends highest).
fn overlay_layers<H>(overlays: impl IntoIterator<Item = (Overlay, H)>) -> Vec<H> {
    let mut v: Vec<(Overlay, H)> = overlays.into_iter().collect();
    // Stable: windows of one kind keep their order.
    v.sort_by_key(|(layer, _)| *layer);
    v.into_iter().map(|(_, h)| h).collect()
}

/// What's waiting for a second confirmation because an audience screen would see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    /// A window dropped on an audience screen's preview.
    Send { hwnd: isize, rect: IRect },
    /// Apply, with a staged change that would flash or move an audience screen.
    #[cfg(feature = "apply")]
    Apply,
}

impl SeraphimApp {
    /// Whether a window at `rect` (desktop px) would sit on an audience screen.
    fn lands_on_audience(&self, rect: IRect) -> bool {
        let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
        self.monitors()
            .iter()
            .any(|m| m.rect.contains(cx, cy) && self.show.is_audience(&m.key.id()))
    }

    /// Whether a staged change would flash or move an audience screen: any change to its
    /// mode, orientation, position, primary or duplicate (HDR and scale too: Windows
    /// redraws the screen for them).
    #[cfg(feature = "apply")]
    fn apply_touches_audience(&self) -> bool {
        self.staging
            .changes(self.monitors())
            .iter()
            .any(|c| self.show.is_audience(&c.key().id()))
    }
}

/// The movable pattern window (Clock / Timer, Media, Masks, Patterns).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternWindowState {
    /// Pinned: the floating panel stays above other windows.
    pub on_top: bool,
    /// The monitor it was opened for (shown while none is selected).
    pub last: Option<MonitorKey>,
}

impl PatternWindowState {
    /// The monitor it works on: the selected one, else the one it was opened for.
    pub fn target<'a>(&'a self, selected: Option<&'a MonitorKey>) -> Option<&'a MonitorKey> {
        selected.or(self.last.as_ref())
    }
}

impl SeraphimApp {
    /// The monitor the pattern window works on ([`PatternWindowState::target`]).
    pub fn pattern_target(&self) -> Option<&Monitor> {
        let w = self.pattern_window.as_ref()?;
        let key = w.target(self.selected.as_ref())?;
        self.monitors().iter().find(|m| &m.key == key)
    }
}

#[cfg(test)]
mod pattern_window_tests {
    use super::*;

    #[test]
    fn a_blackout_ends_on_top_then_a_pattern_then_masks() {
        // Handed over in the order the app keeps them; raised lowest first.
        let order = overlay_layers([
            (Overlay::Blackout, "black 1"),
            (Overlay::Pattern, "pattern 2"),
            (Overlay::Mask, "mask 1"),
            (Overlay::Layers, "clock 1"),
            (Overlay::Blackout, "black 2"),
            (Overlay::Seam, "seam 1"),
            (Overlay::Layers, "media 3"),
            (Overlay::Desktop, "desktop 2"),
        ]);
        assert_eq!(
            order,
            [
                "desktop 2",
                "clock 1",
                "media 3",
                "mask 1",
                "pattern 2",
                "seam 1",
                "black 1",
                "black 2"
            ]
        );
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
        };
        let two = key(2);
        assert_eq!(w.target(Some(&two)), Some(&two));
        assert_eq!(w.target(None), Some(&key(1)));
    }
}

/// A change to one screen's layers, from the pattern window or a shortcut.
#[derive(Debug, Clone, PartialEq)]
pub enum ScreenEdit {
    /// Show a clock or countdown (stopped), or take it away.
    Clock(Option<seraphim_core::show::ClockMode>),
    /// Start, or pause / resume, the countdown.
    StartPause,
    /// Back to the full length, stopped (a stopwatch: to 0:00, its laps gone).
    Reset,
    /// A running stopwatch's lap: the time since the last one.
    Lap,
    /// Adds seconds to the countdown (negative: takes them off).
    Adjust(i64),
    /// A typed countdown (minutes, or a time to count to), started at once.
    Go(seraphim_core::show::ClockMode),
    Message(String),
    Mask(Option<seraphim_core::show::Mask>),
    /// The mask's bars white (true) or black.
    MaskWhite(bool),
    /// Show the chosen picture as media, or take it away.
    Media(bool),
    /// Hold a section on Stage (true) or put it Live.
    Stage(seraphim_core::show::Section, bool),
    /// Every section on Stage, or every one Live.
    StageAll(bool),
    /// A section back as it started (nothing set), in Preview.
    Clear(seraphim_core::show::Section),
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
            ScreenEdit::Go(mode) => {
                let mut c = Clock::new(*mode);
                c.start(now);
                s.clock = Some(c);
            }
            ScreenEdit::StartPause => {
                if let Some(c) = &mut s.clock {
                    c.toggle_pause(now);
                }
            }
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
            ScreenEdit::Stage(section, staged) => s.staged.set(*section, *staged),
            ScreenEdit::StageAll(staged) => s.staged = seraphim_core::show::Staged::all(*staged),
            ScreenEdit::Clear(section) => s.clear(*section),
            ScreenEdit::Media(on) => {
                s.media = on.then(|| seraphim_core::show::Media {
                    path: String::new(),
                    fit: seraphim_core::settings::ImageFit::default(),
                    looping: true,
                    muted: true,
                    position_secs: 0.0,
                    paused: false,
                });
            }
        }
    }
}

/// Where the pointer is, in this window's points, while a file is dragged in from
/// Explorer or dropped. The window gets no pointer moves during such a drag (and the
/// drop's own point isn't passed on), so egui's pointer is stale then: the cursor is
/// asked for instead.
pub fn file_drag_pos(ctx: &Context) -> Option<egui::Pos2> {
    let fallback = ctx.input(|i| i.pointer.hover_pos());
    let Some((x, y)) = seraphim_win::shell::cursor_pos() else {
        return fallback;
    };
    // egui gives the window's place in its points (zoom included), as everything else.
    let Some(inner) = ctx.input(|i| i.viewport().inner_rect) else {
        return fallback;
    };
    let ppp = ctx.pixels_per_point();
    Some(egui::pos2(
        x as f32 / ppp - inner.min.x,
        y as f32 / ppp - inner.min.y,
    ))
}

/// A turned copy of the media picture: its name, the turn, its pixels and size.
type TurnedPicture = (String, u32, std::sync::Arc<Vec<u8>>, u32, u32);

/// A link's download, finished.
struct Downloaded {
    link: String,
    result: Result<PathBuf, seraphim_win::video::DownloadError>,
}

/// A recent file's preview, and the file's size in pixels.
type RecentThumb = (egui::TextureHandle, (u32, u32));

/// A screen's output window and what it draws from.
struct Output {
    win: seraphim_win::pattern::PatternWindow,
    shared: std::sync::Arc<std::sync::Mutex<OutputState>>,
    /// The second it was last drawn for, so a clock is drawn once a second.
    drawn_at: i64,
}

/// What an output window draws: the screen's layers and the picture for its media.
#[derive(Clone)]
struct OutputState {
    screen: seraphim_core::show::Screen,
    image: Option<(std::sync::Arc<Vec<u8>>, u32, u32)>,
    /// The picture's frames when it moves, and when it started.
    animation: Option<(
        std::sync::Arc<seraphim_core::animation::Animation>,
        std::time::Instant,
    )>,
    fit: seraphim_core::settings::ImageFit,
    /// The picture's scale, 1.0 as fitted.
    scale: f64,
    /// The picture moved from the centre, screen pixels.
    offset: (i32, i32),
    /// For a joined screen: the pair's picture and the part this screen shows.
    span: Option<SpanCut>,
    /// The patterns drawn from files (`patterns\` beside the app).
    svgs: crate::folders::Svgs,
    /// The countdown's cues, marked above its digits.
    cues: Cues,
    /// PAUSED, shown under a paused countdown.
    paused_label: String,
}

/// A joined screen's share of the pair's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SpanCut {
    /// The pair's picture, pixels.
    width: u32,
    height: u32,
    /// This screen's part of it.
    slice: IRect,
    /// The overlap both screens show (projector edge blending), in the pair's picture,
    /// and whether the pair is side by side (else stacked).
    overlap: Option<(IRect, bool)>,
}

/// Whether two output states show the same picture (the same decoded pixels).
fn same_picture(a: &OutputState, b: &OutputState) -> bool {
    match (&a.image, &b.image) {
        (Some((x, ..)), Some((y, ..))) => {
            std::sync::Arc::ptr_eq(x, y) && a.fit == b.fit && a.offset == b.offset
        }
        (None, None) => true,
        _ => false,
    }
}

/// An output window's picture at `w`×`h`: for a joined screen, its part of the pair's
/// picture ([`render_whole`] at the pair's size, cut to this screen's slice, the overlap
/// shown on both); otherwise [`render_whole`] itself.
fn render_screen(
    st: &OutputState,
    p: Option<seraphim_core::patterns::Pattern>,
    w: u32,
    h: u32,
) -> seraphim_win::pattern::Frame {
    let Some(cut) = st.span else {
        return render_whole(st, p, w, h);
    };
    let mut whole = render_whole(st, p, cut.width, cut.height);
    if p == Some(seraphim_core::patterns::Pattern::Checkerboard)
        && let Some((band, across)) = cut.overlap
    {
        seraphim_core::patterns::blend_ramp(&mut whole.pixels, cut.width, band, across);
    }
    let (dx, dy) = (cut.slice.x, cut.slice.y);
    let shift = |r: IRect| IRect::new(r.x - dx, r.y - dy, r.w, r.h);
    seraphim_win::pattern::Frame {
        pixels: seraphim_core::join::crop(&whole.pixels, cut.width, cut.height, cut.slice),
        text: whole.text.map(|t| seraphim_win::pattern::Text {
            rect: shift(t.rect),
            ..t
        }),
        clock: whole
            .clock
            .into_iter()
            .map(|f| seraphim_core::show::Fill {
                rect: shift(f.rect),
                ..f
            })
            .collect(),
        next_in: whole.next_in,
    }
}

/// A screen's whole picture at `w`×`h`: the pattern `p` the window shows (it can change
/// it with ← →), else the media, clock and mask, with the clock's message.
fn render_whole(
    st: &OutputState,
    p: Option<seraphim_core::patterns::Pattern>,
    w: u32,
    h: u32,
) -> seraphim_win::pattern::Frame {
    use seraphim_core::patterns::{Pattern, compose_image_placed};
    let mut screen = st.screen.clone();
    screen.pattern = p;
    screen.blackout = false;
    // A moving picture: the frame for now, and when the next one is due.
    let (frame, next_in) = match &st.animation {
        Some((a, start)) => {
            let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            let (i, next) = seraphim_core::animation::frame_at(&a.delays_ms, ms);
            (
                a.frames.get(i).map(|f| (f.as_slice(), a.width, a.height)),
                Some(std::time::Duration::from_millis(u64::from(next))),
            )
        }
        None => (None, None),
    };
    let picture = frame.or_else(|| {
        st.image
            .as_ref()
            .map(|(rgba, iw, ih)| (rgba.as_slice(), *iw, *ih))
    });
    // A pattern from its file covers everything else, as a built-in one does; one kept
    // as a file with no file (or one that can't be drawn) is black.
    if let Some(pixels) = p
        .filter(|p| seraphim_core::pattern_files::is_file_pattern(*p))
        .map(|p| {
            st.svgs
                .get(&p)
                .and_then(|svg| crate::folders::render_svg(svg, w, h))
                .map(|mut px| {
                    // The Grid: a thin white line round the screen's edge, behind it.
                    if p == Pattern::Grid {
                        seraphim_core::patterns::edge_behind(
                            &mut px,
                            w,
                            h,
                            seraphim_core::patterns::GRID_EDGE,
                        );
                    }
                    px
                })
                .unwrap_or_else(|| seraphim_core::patterns::render(Pattern::Black, w, h))
        })
    {
        return seraphim_win::pattern::Frame {
            pixels,
            text: None,
            clock: Vec::new(),
            next_in: None,
        };
    }
    let shows_media = screen.media.is_some() && picture.is_some();
    let media = screen.media.as_ref().and(picture).map(|(rgba, iw, ih)| {
        compose_image_placed(rgba, iw, ih, w, h, st.fit, st.scale, st.offset)
    });
    let now = seraphim_win::os::now();
    let mut pixels = seraphim_core::show::compose(&screen, w, h, media, now)
        .unwrap_or_else(|| seraphim_core::patterns::render(Pattern::Black, w, h));
    let (text, clock) = match (&screen.clock, p) {
        (None, None) if !screen.message.is_empty() => {
            let area = screen
                .mask
                .map_or(IRect::new(0, 0, w as i32, h as i32), |m| m.visible(w, h));
            let text = seraphim_win::pattern::Text {
                text: screen.message.clone(),
                rect: seraphim_core::show::message_alone(area),
                rgb: seraphim_core::show::MESSAGE_RGB,
            };
            (Some(text), Vec::new())
        }
        (Some(c), None) => {
            let area = screen
                .mask
                .map_or(IRect::new(0, 0, w as i32, h as i32), |m| m.visible(w, h));
            let face = c.face(now);
            let art = seraphim_core::show::clock_art(&face, area);
            let rect = art.message;
            // Paused: PAUSED in yellow where the message goes; else the message.
            let text = if face.paused {
                Some(seraphim_win::pattern::Text {
                    text: st.paused_label.clone(),
                    rect,
                    rgb: seraphim_core::show::YELLOW,
                })
            } else {
                (!screen.message.is_empty()).then(|| seraphim_win::pattern::Text {
                    text: screen.message.clone(),
                    rect,
                    rgb: seraphim_core::show::MESSAGE_RGB,
                })
            };
            let countdown = c.mode.counts_down();
            let marks = cue_icons(&face, countdown, st.cues);
            let at = seraphim_core::show::cue_marks(art.digits, area, marks.len());
            for (i, ((icon, rgb), r)) in marks.into_iter().zip(at).enumerate() {
                // A mark over the one before hides it there: its silhouette in black
                // first, a little larger, then the mark.
                if i > 0 {
                    let grow = mark_grow(r.w);
                    let side = r.w.min(r.h).max(1) as u32;
                    if let Some(sil) = mark_silhouette(icon, side, grow) {
                        let g = grow as i32;
                        paint_alpha(&mut pixels, w, h, &sil, r.x - g, r.y - g, [0, 0, 0]);
                    }
                }
                paint_icon(&mut pixels, w, h, icon, r, rgb);
            }
            (text, art.fills())
        }
        _ => (None, Vec::new()),
    };
    seraphim_win::pattern::Frame {
        pixels,
        text,
        clock,
        next_in: next_in.filter(|_| shows_media && p.is_none()),
    }
}

pub use crate::media::PICTURE_TYPES;

/// Picture and video extensions together, for the Choose dialog.
fn media_types() -> Vec<&'static str> {
    PICTURE_TYPES
        .iter()
        .chain(seraphim_core::video::VIDEO_TYPES)
        .copied()
        .collect()
}

/// Whether `path` is a picture or a video the media can show, by its extension.
pub fn is_media_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        let e = e.to_ascii_lowercase();
        PICTURE_TYPES.contains(&e.as_str())
            || seraphim_core::video::VIDEO_TYPES.contains(&e.as_str())
    })
}

/// A picture or video chosen or dropped, with what to do next.
struct Imported {
    /// Its full path, as the recent list keeps it.
    name: String,
    /// Dropped on the canvas: shown on that screen (if one was under the pointer or
    /// selected). `None`: chosen in the dialog.
    dropped: Option<Option<String>>,
}

/// Which countdown cues are on: Heads Up (the bell when it turns orange) and Time's Up (the three
/// bells at zero).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cues {
    /// The bell at the warning is on.
    pub heads_up: bool,
    /// The three bells at zero are on.
    pub ending: bool,
}

/// The marks above a countdown's digits: the bell while its warning is still to
/// come, the bells while its Time's Up is (orange once warned); none for the clock or in
/// overtime.
pub fn cue_icons(
    face: &seraphim_core::show::Face,
    countdown: bool,
    cues: Cues,
) -> Vec<(crate::icons::Icon, [u8; 3])> {
    if !countdown || face.band == seraphim_core::show::Band::Over {
        return Vec::new();
    }
    let mut out = Vec::new();
    // The digits' own colors: white, orange once warned, yellow while paused.
    let white = if face.paused {
        seraphim_core::show::YELLOW
    } else {
        seraphim_core::show::Band::Normal.rgb()
    };
    if cues.heads_up && !face.warned {
        out.push((crate::icons::Icon::Notification, white));
    }
    if cues.ending {
        let rgb = if face.warned && !face.paused {
            seraphim_core::show::Band::Warning.rgb()
        } else {
            white
        };
        out.push((crate::icons::Icon::NotificationNew, rgb));
    }
    out
}

/// A Carbon icon drawn `side` pixels square, made once per icon and size: the countdown's
/// marks are drawn again every second, on every screen with one.
fn icon_pixels(icon: crate::icons::Icon, side: u32) -> Option<std::sync::Arc<egui::ColorImage>> {
    type Cache = std::collections::HashMap<(&'static str, u32), std::sync::Arc<egui::ColorImage>>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Cache>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(img) = cache.lock().ok()?.get(&(icon.name(), side)) {
        return Some(std::sync::Arc::clone(img));
    }
    let img = std::sync::Arc::new(
        egui_extras::image::load_svg_bytes_with_size(
            icon.svg().as_bytes(),
            egui::SizeHint::Size {
                width: side,
                height: side,
                maintain_aspect_ratio: true,
            },
            &resvg::usvg::Options::default(),
        )
        .ok()?,
    );
    let mut cache = cache.lock().ok()?;
    if cache.len() >= MARK_CACHE_MAX {
        cache.clear();
    }
    cache.insert((icon.name(), side), std::sync::Arc::clone(&img));
    Some(img)
}

/// A cue mark's silhouette, `side` square plus `grow` all round: the icon with its
/// insides filled (everything the outside can't reach through gaps in its lines), grown
/// by `grow` pixels. Drawn in black before the mark over another, so the one behind
/// doesn't show through it. Made once per icon and size.
pub fn mark_silhouette(
    icon: crate::icons::Icon,
    side: u32,
    grow: u32,
) -> Option<std::sync::Arc<egui::ColorImage>> {
    type Cache =
        std::collections::HashMap<(&'static str, u32, u32), std::sync::Arc<egui::ColorImage>>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Cache>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(img) = cache.lock().ok()?.get(&(icon.name(), side, grow)) {
        return Some(std::sync::Arc::clone(img));
    }
    let img = icon_pixels(icon, side)?;
    let [iw, ih] = img.size;
    let g = grow as usize;
    let (w, h) = (iw + 2 * g, ih + 2 * g);
    // Inked pixels, on a canvas with room to grow.
    let mut ink = vec![false; w * h];
    for y in 0..ih {
        for x in 0..iw {
            ink[(y + g) * w + x + g] = img.pixels[y * iw + x].a() >= SILHOUETTE_INK;
        }
    }
    // The outside: everything reached from the edges without crossing ink.
    let mut outside = vec![false; w * h];
    let mut todo: Vec<usize> = (0..w)
        .flat_map(|x| [x, (h - 1) * w + x])
        .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]))
        .filter(|&i| !ink[i])
        .collect();
    while let Some(i) = todo.pop() {
        if outside[i] || ink[i] {
            continue;
        }
        outside[i] = true;
        let (x, y) = (i % w, i / w);
        if x > 0 {
            todo.push(i - 1);
        }
        if x + 1 < w {
            todo.push(i + 1);
        }
        if y > 0 {
            todo.push(i - w);
        }
        if y + 1 < h {
            todo.push(i + w);
        }
    }
    // Inside, grown by `grow`.
    let inside = |x: usize, y: usize| !outside[y * w + x];
    let gi = grow as i64;
    let mut out = egui::ColorImage::filled([w, h], egui::Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            let near = (-gi..=gi).any(|dy| {
                (-gi..=gi).any(|dx| {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    nx >= 0
                        && ny >= 0
                        && (nx as usize) < w
                        && (ny as usize) < h
                        && dx * dx + dy * dy <= gi * gi
                        && inside(nx as usize, ny as usize)
                })
            });
            if near {
                out.pixels[y * w + x] = egui::Color32::WHITE;
            }
        }
    }
    let out = std::sync::Arc::new(out);
    let mut cache = cache.lock().ok()?;
    // Sizes come and go (a mask dragged changes the clock's): only the latest few kept.
    if cache.len() >= MARK_CACHE_MAX {
        cache.clear();
    }
    cache.insert((icon.name(), side, grow), std::sync::Arc::clone(&out));
    Some(out)
}

/// The most cue-mark pictures (or silhouettes) kept at once, each a size of one icon.
pub const MARK_CACHE_MAX: usize = 8;

/// Ink in an icon's picture: alpha from here up counts as its lines.
const SILHOUETTE_INK: u8 = 96;

/// How far a cue mark's silhouette reaches past its lines, pixels: its side's 1/16th.
pub fn mark_grow(side: i32) -> u32 {
    u32::try_from((side / 16).max(1)).unwrap_or(1)
}

/// Draws a Carbon icon in `rgb` into a top-down BGRA picture, inside `r`.
fn paint_icon(pixels: &mut [u8], w: u32, h: u32, icon: crate::icons::Icon, r: IRect, rgb: [u8; 3]) {
    let side = r.w.min(r.h).max(1) as u32;
    if let Some(img) = icon_pixels(icon, side) {
        paint_alpha(pixels, w, h, &img, r.x, r.y, rgb);
    }
}

/// Draws a picture's alpha in `rgb` into a top-down BGRA picture, its corner at `x0`, `y0`.
fn paint_alpha(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    img: &egui::ColorImage,
    x0: i32,
    y0: i32,
    rgb: [u8; 3],
) {
    let r = IRect::new(x0, y0, 0, 0);
    let [iw, ih] = img.size;
    for y in 0..ih {
        for x in 0..iw {
            let (px, py) = (r.x + x as i32, r.y + y as i32);
            if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                continue;
            }
            let a = u32::from(img.pixels[y * iw + x].a());
            if a == 0 {
                continue;
            }
            let i = (py as usize * w as usize + px as usize) * 4;
            for (k, c) in [rgb[2], rgb[1], rgb[0]].into_iter().enumerate() {
                let d = u32::from(pixels[i + k]);
                pixels[i + k] = ((u32::from(c) * a + d * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// The decoded picture for the media layer.
pub struct PatternImage {
    /// Its entry in the recent list: a full path, or a file name in `images\`.
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// RGBA pixels (the first frame of an animation).
    pub rgba: std::sync::Arc<Vec<u8>>,
    /// All its frames, when it moves (GIF, WebP, APNG).
    pub animation: Option<std::sync::Arc<seraphim_core::animation::Animation>>,
    /// When it was loaded: every screen's animation counts from here, so they agree.
    pub loaded_at: std::time::Instant,
    /// Small preview for the swatch and picker.
    pub texture: egui::TextureHandle,
    /// A larger copy (up to [`SHARP_SIDE`] px across) for the tiles and the Show panel.
    pub sharp: egui::TextureHandle,
    /// The still picture turned as Settings asks: the turn (degrees), its pixels and
    /// size. `None` when it isn't turned. A moving picture's frames aren't turned.
    pub turned: Option<(u32, std::sync::Arc<Vec<u8>>, u32, u32)>,
}

/// Nicknames and physical sizes from `seraphim.conf`, per monitor.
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
