//! Video in an output window: played by mpv when it's installed, else by the player
//! built into Windows (Media Foundation's `MFPlay`). Seraphim decodes nothing itself.
//!
//! The video draws into a child window of the output window ([`crate::pattern`]), on that
//! window's thread, which pumps the messages `MFPlay` needs. The child is disabled, so
//! clicks never take the keyboard from the output window (Space and ← → stay ours).
//!
//! - **mpv** (`mpv.exe` beside `seraphim.exe` or on PATH) is started with `--wid` to draw
//!   into the child, and steered over its JSON control pipe; it fits, covers and loops
//!   by itself. A file mpv gives up on in its first seconds is tried with Windows.
//! - **Windows** plays MP4 (H.264/AAC) everywhere, and HEVC, VP9, AV1 and more when the
//!   Store's codec extensions are installed. It stretches the video to the child window,
//!   which is sized and placed for the fit (`seraphim_core::video::video_rect`); looping
//!   is done here, by starting over when it stops. It shows cameras too (their own size;
//!   asking for one needs mpv).
//!
//! What a device shares ([`Feed`]) only mpv plays: it's written to its standard input as it
//! comes, on a thread of its own.

use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seraphim_core::locks::lock;
use seraphim_core::settings::ImageFit;
use seraphim_core::subtitles::{self, InVideo, Subtitles};
use seraphim_core::video as core_video;
use seraphim_core::video_sync::{Clock, Follower, Track};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::Media::MediaFoundation::{
    IMFPMediaPlayer, IMFPMediaPlayerCallback, MF_VERSION, MFP_MEDIAPLAYER_STATE_PAUSED,
    MFP_MEDIAPLAYER_STATE_PLAYING, MFP_MEDIAPLAYER_STATE_STOPPED, MFP_POSITIONTYPE_100NS,
    MFPCreateMediaPlayer, MFSTARTUP_FULL, MFShutdown, MFStartup, MFVideoARMode_None,
    MFVideoARMode_PreservePicture,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::VT_I8;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, MoveWindow, RegisterClassExW, SetCursor,
    WM_SETCURSOR, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_DISABLED, WS_VISIBLE,
};
use windows::core::{HSTRING, w};

/// How long a video may take to start before it's given up (a file the player can't read).
const START_LIMIT: Duration = Duration::from_secs(5);
/// How long mpv may take to open its control pipe.
const PIPE_WAIT: Duration = Duration::from_secs(5);
/// Between tries at mpv's control pipe.
const PIPE_RETRY: Duration = Duration::from_millis(50);
/// How often the pipe thread asks mpv whether it stands at the end, and where it plays.
const END_POLL: Duration = Duration::from_millis(500);
/// How long mpv gets to quit when asked before it's stopped.
const QUIT_WAIT: Duration = Duration::from_millis(500);
/// Media Foundation's time unit: 100 ns.
const TICKS_PER_SEC: f64 = 10_000_000.0;
/// The loudest Windows' player goes, percent: its volume stops at the video's own level
/// (boosting needs mpv).
const MF_VOLUME_MAX: u32 = 100;
/// No console window for mpv (`CREATE_NO_WINDOW`).
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// How long the feeding thread waits for more at a time.
const FEED_WAIT: Duration = Duration::from_secs(1);

/// A film made as it plays, for mpv's standard input.
pub trait Film: Send + Sync {
    /// What comes next, waiting for it up to `wait`: empty when nothing came. None once it's
    /// over.
    fn read(&mut self, wait: Duration) -> Option<Vec<u8>>;
    /// Up to where it has gone, seconds: a player that's not late is there.
    fn end_secs(&self) -> f64;
    /// The same one for another player, from its newest picture on.
    fn afresh(&self) -> Box<dyn Film>;
}

/// What's fed to mpv, in the place of a file it opens.
#[derive(Clone)]
pub struct Feed {
    /// Another one is another film: the player starts again.
    pub run: u64,
    pub film: Arc<dyn Film>,
}

impl std::fmt::Debug for Feed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Feed")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Feed {
    fn eq(&self, other: &Self) -> bool {
        self.run == other.run
    }
}

/// What to play and how.
#[derive(Clone, PartialEq)]
pub struct VideoSpec {
    /// Full path. Personal: never in Debug or logs.
    pub path: PathBuf,
    /// What's fed to mpv instead of `path`, which then only names it.
    pub feed: Option<Feed>,
    /// Fitted, covering or stretched (Tile fits).
    pub fit: ImageFit,
    /// 1.0 as fitted.
    pub scale: f64,
    /// Starts over at its end.
    pub looping: bool,
    /// Plays without sound.
    pub muted: bool,
    /// Its volume, percent of its own level (0–200; Windows' player stops at 100).
    pub volume_pct: u32,
    /// How long a volume change fades over, ms (Settings' Fade Time).
    pub fade_ms: u32,
    /// Moved from the centre, screen pixels (right, down).
    pub offset: (i32, i32),
    /// Turned clockwise, degrees (mpv only; Windows' player doesn't turn video).
    pub rotation_deg: u32,
    /// Mirrored, before it's turned (mpv only).
    pub flip: seraphim_core::settings::MediaFlip,
    /// A camera asked for this size, pixels; `None` for its own (mpv only).
    pub camera_size: Option<(u32, u32)>,
    /// White round the picture rather than black (the screen's Media White).
    pub white: bool,
    /// The subtitles over it (mpv only).
    pub subtitles: Subtitles,
    /// The mpv to play with (Settings → Show → Video Player, and found); `None` for
    /// Windows' player. Personal: never in Debug.
    pub mpv: Option<PathBuf>,
}

impl VideoSpec {
    /// How loud it's to be: nothing while it's muted, so a mute fades too.
    fn loudness(&self) -> u32 {
        if self.muted { 0 } else { self.volume_pct }
    }
}

impl std::fmt::Debug for VideoSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoSpec")
            .field("fit", &self.fit)
            .field("scale", &self.scale)
            .field("looping", &self.looping)
            .field("muted", &self.muted)
            .field("volume_pct", &self.volume_pct)
            .field("offset", &self.offset)
            .field("white", &self.white)
            .field("mpv", &self.mpv.is_some())
            .finish_non_exhaustive()
    }
}

/// Which player plays a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// `mpv.exe`, steered over its control pipe.
    Mpv,
    /// Windows' own player (`MFPlay`).
    Windows,
}

/// Whether yt-dlp (which mpv uses for YouTube and other web video) is installed: beside
/// Seraphim, beside mpv, or on PATH.
pub fn has_ytdlp(mpv: Option<&Path>) -> bool {
    find_ytdlp(mpv).is_some()
}

/// Where `yt-dlp.exe` is, looked for as [`has_ytdlp`] does.
pub fn find_ytdlp(mpv: Option<&Path>) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        dirs.push(d);
    }
    if let Some(d) = mpv.and_then(Path::parent) {
        dirs.push(d.to_path_buf());
    }
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    dirs.into_iter()
        // An empty or relative PATH entry is the current folder: never run from there.
        .filter(|d| d.is_absolute())
        .map(|d| d.join("yt-dlp.exe"))
        .find(|p| p.is_file())
}

/// Why a link wasn't downloaded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DownloadError {
    /// yt-dlp couldn't be started (the system's message).
    #[error("yt-dlp didn't start: {0}")]
    Start(String),
    /// yt-dlp stopped without a file (its last words).
    #[error("yt-dlp couldn't download it: {0}")]
    Failed(String),
}

/// Has `exe` start in its own folder, not in the one Seraphim was started from: yt-dlp (mpv
/// runs it for links) reads a `yt-dlp.conf` in the current folder, which can run any
/// command, and Seraphim may have been started from a folder of downloads.
///
/// Seraphim's folder goes first on its PATH: a yt-dlp or ffmpeg kept there is found
/// wherever `exe` is.
fn in_own_folder(command: &mut Command, exe: &Path) {
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    let ours = std::env::current_exe().ok();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = ours
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .into_iter()
        .chain(std::env::split_paths(&path));
    if let Ok(path) = std::env::join_paths(dirs) {
        command.env("PATH", path);
    }
}

/// Downloads the video at `link` into `dir` with yt-dlp and returns the file it made.
///
/// It waits until the download is done, so call it on a worker. It takes the best video
/// and sound yt-dlp can join (with ffmpeg), else the best single file, named after the
/// video's title.
///
/// # Errors
///
/// When yt-dlp can't be started or makes no file.
pub fn download(ytdlp: &Path, link: &str, dir: &Path) -> Result<PathBuf, DownloadError> {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(ytdlp);
    in_own_folder(&mut command, ytdlp);
    let out = command
        .args(core_video::download_args(dir))
        .arg("--")
        .arg(link)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| DownloadError::Start(e.to_string()))?;
    let printed = String::from_utf8_lossy(&out.stdout);
    let file = printed
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    match file {
        Some(p) if out.status.success() => Ok(p),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let last = err.lines().map(str::trim).rfind(|l| !l.is_empty());
            Err(DownloadError::Failed(
                last.unwrap_or("no file was made").to_owned(),
            ))
        }
    }
}

/// The first `mpv.exe` found where [`core_video::mpv_candidates`] looks.
///
/// Beside Seraphim, in an `mpv…` folder there or one level up, then on PATH (this
/// process's, then as saved now, so an install since Seraphim started is found). It
/// reads folders: call it off the UI thread once Seraphim runs.
pub fn find_mpv() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf));
    let siblings: Vec<String> = exe_dir
        .as_deref()
        .and_then(Path::parent)
        .and_then(|p| std::fs::read_dir(p).ok())
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let mut path: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for p in crate::os::saved_path() {
        if !path.contains(&p) {
            path.push(p);
        }
    }
    // An empty or relative PATH entry is the current folder: never run from there.
    path.retain(|p| p.is_absolute());
    core_video::mpv_candidates(exe_dir.as_deref(), &siblings, &path)
        .into_iter()
        .find(|p| p.is_absolute() && p.is_file())
}

/// Why a video didn't play.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VideoError {
    /// The child window for the video couldn't be made.
    #[error("no window for the video")]
    NoWindow,
    /// mpv couldn't be started (the system's message).
    #[error("mpv didn't start: {0}")]
    MpvStart(String),
    /// Windows' player refused the file (its message).
    #[error("Windows can't open it: {0}")]
    Windows(String),
    /// Windows' player never started it: usually a codec extension is missing.
    #[error("Windows can't play it (a codec extension may be missing; mpv plays it)")]
    Unsupported,
    /// A web link, which only mpv plays, and mpv isn't installed.
    #[error("links play with mpv, which isn't installed")]
    NeedsMpv,
    /// The camera isn't there, is in use, or Windows' privacy settings keep it from apps.
    #[error("the camera isn't there, is in use, or is off for apps (Windows' privacy settings)")]
    CameraUnavailable,
}

/// What [`Video::tick`] noticed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tick {
    /// Nothing to tell.
    Fine,
    /// It reached its end without looping, and now counts as paused (Play starts it over).
    Ended,
    /// Neither player could play it.
    Failed(VideoError),
}

/// A video playing in an output window. Lives on that window's thread; dropping it stops
/// the player and removes its child window.
pub struct Video {
    host: HWND,
    /// The output window's size.
    screen: (u32, u32),
    spec: VideoSpec,
    paused: bool,
    /// Where it was asked to start, seconds (for the Windows player if mpv gives up).
    start: f64,
    player: Player,
    /// A volume fade under way: ([`Fade`]), stepped on mpv's own thread or, for
    /// Windows' player (which must be called from this thread), on [`Video::tick`].
    fade: Option<Fade>,
    /// The volume it plays at now, percent (where a new fade starts from).
    level: Arc<AtomicU32>,
    /// Bumped by every new fade, so an older one still running for mpv stops.
    fade_gen: Arc<AtomicU64>,
}

/// A volume fade from one level to another, percent.
#[derive(Debug, Clone, Copy)]
struct Fade {
    from: u32,
    to: u32,
    start: Instant,
    ms: u32,
}

/// Between steps of a volume fade sent to mpv, ms: smooth to the ear (about 50 a
/// second); a fade's steps go no faster than mpv takes them.
const FADE_STEP_MS: u64 = 20;

enum Player {
    Mpv(Mpv),
    Windows(Mf),
}

impl std::fmt::Debug for Video {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Video")
            .field("engine", &self.engine())
            .field("paused", &self.paused)
            .finish_non_exhaustive()
    }
}

impl Video {
    /// Starts `spec` in a new child of `parent`, a `w`×`h` window, `start` seconds in.
    /// Tries `spec.mpv` first when there is one; Windows' player otherwise, or when mpv
    /// doesn't start.
    ///
    /// # Errors
    ///
    /// When neither player can start; the message says why.
    pub fn open(
        parent: isize,
        w: u32,
        h: u32,
        spec: VideoSpec,
        paused: bool,
        start: f64,
    ) -> Result<Self, VideoError> {
        let parent = HWND(parent as *mut std::ffi::c_void);
        let host = create_host(parent, w, h).ok_or(VideoError::NoWindow)?;
        let stream = core_video::is_stream(&spec.path.to_string_lossy());
        let mpv = spec.mpv.clone();
        let player = match mpv.map(|exe| Mpv::start(&exe, host, &spec, paused, start)) {
            Some(Ok(m)) => Player::Mpv(m),
            // A link: mpv's, or none (a camera falls through to Windows' player).
            other if stream && core_video::camera_of(&spec.path.to_string_lossy()).is_none() => {
                // SAFETY: our own child window, on this thread.
                let _ = unsafe { DestroyWindow(host) };
                return Err(match other {
                    Some(Err(e)) => e,
                    _ => VideoError::NeedsMpv,
                });
            }
            other => {
                if let Some(Err(e)) = other {
                    tracing::warn!(error = %e, "video: mpv didn't start; trying Windows");
                }
                match Mf::start(host, &spec, paused, start) {
                    Ok(m) => Player::Windows(m),
                    Err(e) => {
                        // SAFETY: our own child window, on this thread.
                        let _ = unsafe { DestroyWindow(host) };
                        return Err(e);
                    }
                }
            }
        };
        // mpv draws in the whole host: an offset moves the host.
        if matches!(player, Player::Mpv(_)) {
            place_host(host, (w, h), spec.offset);
        }
        // Each player was started paused or playing already.
        let level = Arc::new(AtomicU32::new(spec.loudness()));
        Ok(Self {
            host,
            screen: (w, h),
            spec,
            paused,
            start,
            player,
            fade: None,
            level,
            fade_gen: Arc::new(AtomicU64::new(0)),
        })
    }

    /// The player in use.
    pub fn engine(&self) -> Engine {
        match self.player {
            Player::Mpv(_) => Engine::Mpv,
            Player::Windows(_) => Engine::Windows,
        }
    }

    /// The file it plays.
    pub fn path(&self) -> &Path {
        &self.spec.path
    }

    /// Where it plays, seconds (mpv's is up to half a second old).
    pub fn position(&self) -> Option<f64> {
        match &self.player {
            Player::Mpv(m) => {
                let p = f64::from_bits(m.shared.position.load(Ordering::Relaxed));
                (p >= 0.0).then_some(p)
            }
            Player::Windows(m) => m.position(),
        }
    }

    /// How long it is, seconds, once that's known; none for a camera or a live stream.
    pub fn length(&self) -> Option<f64> {
        match &self.player {
            Player::Mpv(m) => Some(f64::from_bits(m.shared.length.load(Ordering::Relaxed))),
            Player::Windows(m) => m.duration(),
        }
        .filter(|l| *l > 0.0 && !core_video::is_live(&self.spec.path.to_string_lossy()))
    }

    /// Which film it's fed ([`Feed::run`]).
    pub fn run(&self) -> Option<u64> {
        self.spec.feed.as_ref().map(|f| f.run)
    }

    /// Paused, or ended without looping.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// It stands at its end (not looping): Play would start it over.
    pub fn at_end(&self) -> bool {
        match &self.player {
            Player::Mpv(m) => m.shared.at_end.load(Ordering::Relaxed),
            Player::Windows(m) => m.ended,
        }
    }

    /// The mpv it was asked to play with (not the player it ended up with: see
    /// [`Self::engine`]).
    pub fn mpv(&self) -> Option<&Path> {
        self.spec.mpv.as_deref()
    }

    /// The size its camera was asked for, if it's a camera asked for one.
    pub fn camera_size(&self) -> Option<(u32, u32)> {
        self.spec.camera_size
    }

    /// Takes a new fit, scale, loop or mute for the same file.
    pub fn update(&mut self, spec: &VideoSpec) {
        if self.spec == *spec {
            // The same as before (the app sends it with every refresh).
            return;
        }
        let old = std::mem::replace(&mut self.spec, spec.clone());
        match &mut self.player {
            Player::Mpv(m) => {
                if old.looping != spec.looping {
                    m.send(core_video::mpv_set(
                        "loop-file",
                        if spec.looping { "inf" } else { "no" }.into(),
                    ));
                }
                // Started muted; from then on a mute is its volume faded to nothing.
                if old.muted && !spec.muted {
                    m.send(core_video::mpv_set("mute", false.into()));
                }
                if old.loudness() != spec.loudness() {
                    let fade = Fade {
                        from: self.level.load(Ordering::Relaxed),
                        to: spec.loudness().min(core_video::VOLUME_MAX),
                        start: Instant::now(),
                        ms: spec.fade_ms,
                    };
                    m.fade_volume(fade, &self.level, &self.fade_gen);
                }
                if old.fit != spec.fit || old.scale != spec.scale {
                    for (name, value) in core_video::mpv_fit(spec.fit, spec.scale) {
                        m.send(core_video::mpv_set(name, value));
                    }
                }
                if old.rotation_deg != spec.rotation_deg {
                    m.send(core_video::mpv_set(
                        "video-rotate",
                        (spec.rotation_deg % 360).into(),
                    ));
                }
                if old.flip != spec.flip {
                    m.send(core_video::mpv_set(
                        "vf",
                        core_video::mpv_flip(spec.flip).into(),
                    ));
                }
                if old.offset != spec.offset {
                    place_host(self.host, self.screen, spec.offset);
                }
                if old.white != spec.white {
                    m.ground(spec.white);
                }
                if old.subtitles != spec.subtitles {
                    // Off first: a file that's gone would leave the ones before.
                    m.send(subtitles::mpv_line(&Subtitles::Off));
                    m.send(subtitles::mpv_line(&spec.subtitles));
                }
            }
            Player::Windows(m) => {
                // As with mpv.
                if old.muted && !spec.muted {
                    // SAFETY: plain COM call on this thread's player.
                    let _ = unsafe { m.player.SetMute(false) };
                }
                if old.loudness() != spec.loudness() {
                    // Stepped on each tick (this thread's player).
                    self.fade = Some(Fade {
                        from: self.level.load(Ordering::Relaxed),
                        to: spec.loudness().min(MF_VOLUME_MAX),
                        start: Instant::now(),
                        ms: spec.fade_ms,
                    });
                }
                if old.white != spec.white {
                    // SAFETY: plain COM call on this thread's player.
                    let _ = unsafe { m.player.SetBorderColor(ground(spec.white)) };
                }
                m.place(self.host, self.screen, spec);
            }
        }
    }

    /// Pauses or plays.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if let Player::Mpv(m) = &self.player {
            m.shared.paused.store(paused, Ordering::Relaxed);
        }
        match &mut self.player {
            Player::Mpv(m) if paused => m.send(core_video::mpv_set("pause", true.into())),
            // At its end (not looping), Play starts it over.
            Player::Mpv(m) => m.send(PLAY.to_owned()),
            Player::Windows(m) => m.set_paused(paused),
        }
    }

    /// Keeps it with `clock`, or (`None`) lets it play by itself. mpv only.
    pub fn follow(&self, clock: Option<Clock>) {
        if let Player::Mpv(m) = &self.player
            && std::mem::replace(&mut *lock(&m.shared.clock), clock) != clock
        {
            m.send(FOLLOW.to_owned());
        }
    }

    /// What else is known of it while mpv plays it; `None` with Windows' player.
    pub fn told(&self) -> Option<Told> {
        match &self.player {
            Player::Mpv(m) => Some(lock(&m.shared.told).clone()),
            Player::Windows(_) => None,
        }
    }

    /// Seeks `delta` seconds, within the video.
    pub fn seek(&mut self, delta: f64) {
        match &mut self.player {
            Player::Mpv(m) => m.send(core_video::mpv_seek(delta)),
            Player::Windows(m) => m.seek(delta),
        }
    }

    /// Goes to `secs` from its start (at most its end), playing or paused as it was.
    pub fn seek_to(&mut self, secs: f64) {
        let to = core_video::seek_target(0.0, secs, self.length());
        match &mut self.player {
            Player::Mpv(m) => {
                m.send(core_video::mpv_seek_to(to));
                // Not where it was, until mpv says itself.
                m.shared.position.store(to.to_bits(), Ordering::Relaxed);
            }
            Player::Windows(m) => m.seek_to(to),
        }
    }

    /// Called a few times a second: Windows' player is placed once the video's size is
    /// known and started over at the end when it loops; a player that never started is
    /// replaced (mpv by Windows) or given up.
    pub fn tick(&mut self) -> Tick {
        self.step_fade();
        let tick = self.tick_player();
        if tick == Tick::Ended {
            self.paused = true;
            if let Player::Mpv(m) = &self.player {
                m.shared.paused.store(true, Ordering::Relaxed);
            }
        }
        tick
    }

    /// One step of a volume fade on Windows' player (mpv fades on its own thread).
    fn step_fade(&mut self) {
        let (Some(f), Player::Windows(m)) = (self.fade, &self.player) else {
            return;
        };
        let elapsed = u32::try_from(f.start.elapsed().as_millis()).unwrap_or(u32::MAX);
        let v = core_video::volume_at(f.from, f.to, elapsed, f.ms);
        m.set_volume(v);
        self.level.store(v, Ordering::Relaxed);
        if v == f.to {
            self.fade = None;
        }
    }

    fn tick_player(&mut self) -> Tick {
        match &mut self.player {
            Player::Mpv(m) => {
                let Some(status) = m.exited() else {
                    // mpv keeps its last frame at the end (`--keep-open`): told once.
                    // (A film that's fed ends as its device stops: there's nothing to play again.)
                    let ended = self.spec.feed.is_none() && m.shared.at_end.load(Ordering::Relaxed);
                    let told = std::mem::replace(&mut m.told_end, ended);
                    return if ended && !told && !self.paused {
                        Tick::Ended
                    } else {
                        Tick::Fine
                    };
                };
                if m.started.elapsed() > START_LIMIT {
                    // It played, then quit (closed from outside, or crashed): leave black.
                    return Tick::Fine;
                }
                if self.spec.feed.is_some() {
                    if std::mem::replace(&mut m.told_end, true) {
                        return Tick::Fine;
                    }
                    return Tick::Failed(VideoError::MpvStart(status.to_string()));
                }
                tracing::warn!(%status, "video: mpv couldn't play it; trying Windows");
                match Mf::start(self.host, &self.spec, self.paused, self.start) {
                    Ok(mf) => {
                        self.player = Player::Windows(mf);
                        Tick::Fine
                    }
                    Err(e) => Tick::Failed(e),
                }
            }
            Player::Windows(m) => m.tick(self.host, self.screen, &self.spec, self.paused),
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        // The player first (mpv draws into the child), then its window.
        let host = self.host;
        drop(std::mem::replace(
            &mut self.player,
            Player::Mpv(Mpv::none()),
        ));
        // SAFETY: our own child window, on the thread that made it.
        let _ = unsafe { DestroyWindow(host) };
    }
}

/// The Windows player's colour round the picture.
fn ground(white: bool) -> COLORREF {
    COLORREF(if white { 0x00FF_FFFF } else { 0 })
}

/// Puts mpv's host window (as big as the screen) `offset` pixels from the screen's corner:
/// the video moves with it, and the window it's in cuts it at the screen's edge.
fn place_host(host: HWND, screen: (u32, u32), offset: (i32, i32)) {
    // SAFETY: our own child window.
    let _ = unsafe {
        MoveWindow(
            host,
            offset.0,
            offset.1,
            screen.0 as i32,
            screen.1 as i32,
            true,
        )
    };
}

/// The child window a video draws into: black, disabled (clicks never take the focus),
/// no pointer.
fn create_host(parent: HWND, w: u32, h: u32) -> Option<HWND> {
    // SAFETY: class registration and window creation on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(host_proc),
            hInstance: instance.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: w!("SeraphimVideo"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            Default::default(),
            w!("SeraphimVideo"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_DISABLED | WS_CLIPCHILDREN,
            0,
            0,
            w as i32,
            h as i32,
            Some(parent),
            None,
            Some(instance.into()),
            None,
        )
        .inspect_err(|e| tracing::error!(error = %e, "video window"))
        .ok()
    }
}

extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_SETCURSOR {
        // No pointer over a video, as over a pattern.
        // SAFETY: plain Win32 call.
        unsafe { SetCursor(None) };
        return LRESULT(1);
    }
    // SAFETY: default handling for our own window.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// mpv, drawing into the child window, and the thread that talks to its control pipe.
struct Mpv {
    process: Option<Child>,
    /// Lines for the control pipe.
    tx: Option<Sender<String>>,
    started: Instant,
    /// What the pipe thread learns from mpv.
    shared: Arc<MpvShared>,
    /// The end has been reported ([`Tick::Ended`]).
    told_end: bool,
}

/// What the pipe thread learns from mpv, asked every [`END_POLL`].
#[derive(Debug)]
struct MpvShared {
    /// It stands at the video's end.
    at_end: AtomicBool,
    /// Where it plays, seconds, as `f64` bits (negative: not known yet).
    position: AtomicU64,
    /// How long the video is, seconds, as `f64` bits (negative: not known).
    length: AtomicU64,
    /// What mpv was last told: paused or not.
    paused: AtomicBool,
    /// What it follows ([`Video::follow`]).
    clock: Mutex<Option<Clock>>,
    /// Up to where the film it's fed has gone, seconds, as `f64` bits (negative: it's a file).
    fed: AtomicU64,
    /// The player was let go of: the thread that feeds it ends.
    gone: AtomicBool,
    told: Mutex<Told>,
}

/// What's known of a video mpv plays, for playing it in sync and for its subtitles.
#[derive(Debug, Clone)]
pub struct Told {
    /// Which of the videos played since Seraphim started: opened again, it's another.
    pub playing: u32,
    pub opened: Instant,
    /// Where it was, seconds, and when that was so.
    pub at: Option<(f64, Instant)>,
    /// Its picture track; `None` until it's known, and for what isn't a file.
    pub track: Option<Track>,
    /// The subtitle tracks in it.
    pub subtitles: Vec<InVideo>,
}

impl MpvShared {
    /// Of video number `playing`, opened now, `paused` or not.
    fn new(playing: u32, paused: bool) -> Self {
        Self {
            at_end: AtomicBool::new(false),
            position: AtomicU64::new((-1.0f64).to_bits()),
            length: AtomicU64::new((-1.0f64).to_bits()),
            paused: AtomicBool::new(paused),
            clock: Mutex::default(),
            fed: AtomicU64::new((-1.0f64).to_bits()),
            gone: AtomicBool::new(false),
            told: Mutex::new(Told {
                playing,
                opened: Instant::now(),
                at: None,
                track: None,
                subtitles: Vec::new(),
            }),
        }
    }
}

/// Each mpv's control pipe has its own name.
static PIPES: AtomicU32 = AtomicU32::new(0);

/// 64 bits no other process can guess (the standard library's hasher keys come from the
/// system's random source).
fn unguessable() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(u64::from(std::process::id()));
    h.finish()
}

impl Mpv {
    /// Nothing running (what's left once one is dropped).
    fn none() -> Self {
        Self {
            process: None,
            tx: None,
            started: Instant::now(),
            shared: Arc::new(MpvShared::new(0, true)),
            told_end: false,
        }
    }

    fn start(
        exe: &Path,
        host: HWND,
        spec: &VideoSpec,
        paused: bool,
        start: f64,
    ) -> Result<Self, VideoError> {
        use std::os::windows::process::CommandExt;
        // Unguessable as well as unique: no other process can make the pipe first and
        // stand in for mpv (talk() also checks who serves it).
        let number = PIPES.fetch_add(1, Ordering::Relaxed);
        let pipe = format!(
            r"\\.\pipe\seraphim-mpv-{}-{}-{:016x}",
            std::process::id(),
            number,
            unguessable()
        );
        let args = core_video::mpv_args(
            host.0 as isize,
            &pipe,
            &core_video::MpvStart {
                fit: spec.fit,
                scale: spec.scale,
                looping: spec.looping,
                muted: spec.muted,
                paused,
                volume_pct: spec.loudness(),
                rotation_deg: spec.rotation_deg,
                flip: spec.flip,
                camera_size: spec.camera_size,
            },
        );
        let mut command = Command::new(exe);
        in_own_folder(&mut command, exe);
        command.args(args);
        if spec.feed.is_none() {
            command.arg(format!("--start={start:.3}"));
        }
        let mut process = command
            .arg(subtitles::mpv_arg(match &spec.subtitles {
                // A file that's gone: mpv would show a track in the video instead.
                Subtitles::File(p) if !Path::new(p).is_file() => &Subtitles::Off,
                s => s,
            }))
            .args(match &spec.feed {
                Some(_) => core_video::mpv_fed_args().map(Into::into).to_vec(),
                None => vec!["--".into(), spec.path.clone().into_os_string()],
            })
            .stdin(if spec.feed.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| VideoError::MpvStart(e.to_string()))?;
        // Told to quit when the video goes; after a crash nobody would tell it.
        if let Err(e) = crate::job::end_with_seraphim(&process) {
            tracing::warn!(error = %e, "video: mpv not tied to Seraphim's life");
        }
        let (tx, rx) = channel::<String>();
        let shared = Arc::new(MpvShared::new(number, paused));
        let theirs = Arc::clone(&shared);
        let file = Some(spec.path.clone()).filter(|p| !core_video::is_stream(&p.to_string_lossy()));
        let thread = std::thread::Builder::new()
            .name("mpv-pipe".into())
            .spawn(move || talk(&pipe, &rx, &theirs, file.as_deref()));
        let fed = spec.feed.as_ref().zip(process.stdin.take());
        let thread = thread.and_then(|_| match fed {
            Some((feed, to)) => {
                let (film, shared) = (feed.film.afresh(), Arc::clone(&shared));
                std::thread::Builder::new()
                    .name("mpv-feed".into())
                    .spawn(move || keep_fed(film, to, &shared))
                    .map(drop)
            }
            None => Ok(()),
        });
        if let Err(e) = thread {
            // Not left playing into the window the Windows player is about to use.
            let _ = process.kill();
            let _ = process.wait();
            return Err(VideoError::MpvStart(e.to_string()));
        }
        tracing::info!("video: playing with mpv");
        let mpv = Self {
            process: Some(process),
            tx: Some(tx),
            started: Instant::now(),
            shared,
            told_end: false,
        };
        if spec.white {
            mpv.ground(true);
        }
        Ok(mpv)
    }

    fn send(&self, line: String) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(line);
        }
    }

    /// Sets the colour round the picture, once it's running: an option an mpv doesn't
    /// know only fails its reply, where at start it would stop mpv.
    fn ground(&self, white: bool) {
        for (name, value) in core_video::mpv_ground(white) {
            self.send(core_video::mpv_set(name, value.into()));
        }
    }

    /// Fades mpv's volume on a thread of its own, a step every [`FADE_STEP_MS`], keeping
    /// `level` current; a newer fade (a bumped `generation`) stops this one where it is.
    fn fade_volume(&self, fade: Fade, level: &Arc<AtomicU32>, generation: &Arc<AtomicU64>) {
        let Some(tx) = self.tx.clone() else {
            return;
        };
        let mine = generation.fetch_add(1, Ordering::Relaxed) + 1;
        let (shown, generation) = (Arc::clone(level), Arc::clone(generation));
        let spawned = std::thread::Builder::new()
            .name("mpv-volume".into())
            .spawn(move || {
                loop {
                    if generation.load(Ordering::Relaxed) != mine {
                        return;
                    }
                    let elapsed =
                        u32::try_from(fade.start.elapsed().as_millis()).unwrap_or(u32::MAX);
                    let v = core_video::volume_at(fade.from, fade.to, elapsed, fade.ms);
                    if tx.send(core_video::mpv_set("volume", v.into())).is_err() {
                        return;
                    }
                    shown.store(v, Ordering::Relaxed);
                    if v == fade.to {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(FADE_STEP_MS));
                }
            });
        if let Err(e) = spawned {
            // No fade: straight to the new level.
            tracing::warn!(error = %e, "video: volume fade thread");
            self.send(core_video::mpv_set("volume", fade.to.into()));
            level.store(fade.to, Ordering::Relaxed);
        }
    }

    /// Its exit status, once it has quit.
    fn exited(&mut self) -> Option<std::process::ExitStatus> {
        self.process.as_mut()?.try_wait().ok().flatten()
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        self.send(core_video::mpv_command(&["quit".into()]));
        self.shared.gone.store(true, Ordering::Relaxed);
        // Closing the channel ends the pipe thread.
        self.tx = None;
        let Some(mut p) = self.process.take() else {
            return;
        };
        // Waited for elsewhere: the output window's thread is joined by the UI thread,
        // which never waits on mpv.
        let reap = move || {
            let until = Instant::now() + QUIT_WAIT;
            while Instant::now() < until {
                if p.try_wait().ok().flatten().is_some() {
                    return;
                }
                std::thread::sleep(PIPE_RETRY);
            }
            let _ = p.kill();
            let _ = p.wait();
        };
        if let Err(e) = std::thread::Builder::new()
            .name("mpv-quit".into())
            .spawn(reap)
        {
            tracing::warn!(error = %e, "video: mpv left to quit by itself");
        }
    }
}

/// Writes `film` to mpv until it's over, or mpv is gone. While mpv is paused it takes no
/// more, and this waits: then the film goes on from its newest picture.
fn keep_fed(mut film: Box<dyn Film>, mut to: ChildStdin, shared: &MpvShared) {
    while let Some(more) = film.read(FEED_WAIT) {
        // A device that's lost sends nothing for the write to fail at.
        if shared.gone.load(Ordering::Relaxed) {
            return;
        }
        if more.is_empty() {
            continue;
        }
        if to.write_all(&more).and_then(|()| to.flush()).is_err() {
            return;
        }
        shared
            .fed
            .store(film.end_secs().to_bits(), Ordering::Relaxed);
    }
}

/// Not a line for mpv: the pipe thread plays, from the start if it has ended.
const PLAY: &str = "play";

/// Not a line for mpv either: there's another clock to follow, or none.
const FOLLOW: &str = "follow";

/// Waits up to this long are slept: a channel's own wait can end a whole timer tick of
/// Windows' (16 ms) late, which is most of a picture.
const EXACT_WAIT: Duration = Duration::from_millis(20);

/// How long the picture track of the file at `path` is, seconds, if it says.
fn picture_secs(path: &Path) -> Option<f64> {
    let file = std::fs::File::open(path).ok()?;
    seraphim_core::mp4::picture_secs(&mut BufReader::new(file))
}

/// The control pipe's thread: connects once mpv has opened it, turns events off, then
/// writes each line and reads its answer (so the pipe never fills).
///
/// Between those it keeps mpv with the clock it follows, and it reads `video`, the file
/// mpv plays, for its picture track's length.
fn talk(
    pipe: &str,
    rx: &std::sync::mpsc::Receiver<String>,
    shared: &MpvShared,
    video: Option<&Path>,
) {
    let at_end = &shared.at_end;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
    use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    let start = Instant::now();
    let file = loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            // Whoever serves the pipe may see who asks, not act as them.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(pipe)
        {
            // Served by a process of this user (mpv, or the one a launcher shim starts):
            // another user's never gets its commands nor answers for it.
            Ok(f) if crate::control::pipe_served_by_this_user(&f) => break f,
            Ok(_) => {
                tracing::warn!("video: mpv's control pipe is served by another process");
                return;
            }
            Err(_) if start.elapsed() < PIPE_WAIT => std::thread::sleep(PIPE_RETRY),
            Err(e) => {
                tracing::warn!(error = %e, "video: mpv's control pipe didn't open");
                return;
            }
        }
    };
    let Ok(read_half) = file.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut writer = file;
    // Writes a line and reads up to its answer, skipping events (some may come before
    // they're turned off). `None`: mpv has gone.
    let mut ask = |line: &str| -> Option<String> {
        writer.write_all(line.as_bytes()).ok()?;
        core_video::mpv_read_answer(&mut reader)
    };
    let eof = core_video::mpv_command(&["get_property".into(), "eof-reached".into()]);
    let time_pos = core_video::mpv_command(&["get_property".into(), "time-pos".into()]);
    let duration = core_video::mpv_command(&["get_property".into(), "duration".into()]);
    ask(&core_video::mpv_command(&[
        "disable_event".into(),
        "all".into(),
    ]));
    // Asked every END_POLL, also while lines keep coming (a volume fade sends one every
    // FADE_STEP_MS, which would otherwise hold the end and position back until it's over).
    let mut polled = Instant::now();
    let mut told = core_video::LengthTold::default();
    let mut follower = Follower::default();
    let mut follow_at = Instant::now();
    // What the file says, once: before mpv has opened it, nothing else is known of it.
    let mut secs = None;
    let mut speed = 1.0;
    loop {
        let wait = END_POLL
            .saturating_sub(polled.elapsed())
            .min(follow_at.saturating_duration_since(Instant::now()));
        let line = if wait <= EXACT_WAIT {
            match rx.try_recv() {
                Ok(l) => Some(l),
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => {
                    std::thread::sleep(wait);
                    None
                }
            }
        } else {
            match rx.recv_timeout(wait) {
                Ok(l) => Some(l),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        if line.as_deref() == Some(FOLLOW) {
            follow_at = Instant::now();
        }
        if Instant::now() >= follow_at {
            let clock = *lock(&shared.clock);
            let frame = lock(&shared.told).track.map_or(0.04, |t| t.frame());
            let paused = shared.paused.load(Ordering::Relaxed);
            let Some(wait) = follower.turn(clock.as_ref(), paused, frame, &mut ask) else {
                return;
            };
            follow_at = Instant::now() + wait;
        }
        if polled.elapsed() >= END_POLL {
            polled = Instant::now();
            let Some(a) = ask(&eof) else { return };
            at_end.store(core_video::mpv_answer_is_true(&a), Ordering::Relaxed);
            let Some(a) = ask(&time_pos) else { return };
            if let Some(p) = core_video::mpv_answer_number(&a) {
                shared.position.store(p.to_bits(), Ordering::Relaxed);
                lock(&shared.told).at = Some((p, Instant::now()));
                let fed = f64::from_bits(shared.fed.load(Ordering::Relaxed));
                if fed >= 0.0 && !shared.paused.load(Ordering::Relaxed) {
                    let now = seraphim_core::remote::share::speed(fed - p, speed);
                    if now != speed {
                        speed = now;
                        if ask(&core_video::mpv_set("speed", now.into())).is_none() {
                            return;
                        }
                    }
                }
            }
            let Some(a) = ask(&duration) else { return };
            let length = told.next(core_video::mpv_answer_number(&a)).unwrap_or(-1.0);
            shared.length.store(length.to_bits(), Ordering::Relaxed);
            if length > 0.0
                && let Some(path) = video.filter(|_| lock(&shared.told).track.is_none())
            {
                let secs = *secs.get_or_insert_with(|| picture_secs(path));
                let Some(fps) = ask(&core_video::mpv_get("container-fps")) else {
                    return;
                };
                let Some(tracks) = ask(&core_video::mpv_get("track-list")) else {
                    return;
                };
                let mut told = lock(&shared.told);
                told.subtitles = subtitles::in_video(&tracks);
                told.track = Some(Track {
                    // Other kinds of file say only how long all of it is.
                    secs: secs.unwrap_or(length),
                    fps: core_video::mpv_answer_number(&fps),
                });
            }
        }
        let Some(line) = line.filter(|l| l != FOLLOW) else {
            continue;
        };
        let asked = if line == PLAY {
            match ask(&eof).map(|a| core_video::mpv_answer_is_true(&a)) {
                Some(true) => ask(&core_video::mpv_command(&[
                    "seek".into(),
                    0.into(),
                    "absolute".into(),
                ]))
                .and_then(|_| ask(&core_video::mpv_set("pause", false.into()))),
                Some(false) => ask(&core_video::mpv_set("pause", false.into())),
                None => None,
            }
        } else {
            ask(&line)
        };
        if asked.is_none() {
            return;
        }
        if line == PLAY {
            at_end.store(false, Ordering::Relaxed);
        }
    }
}

/// Windows' own player, drawing into the child window.
struct Mf {
    /// Released in Drop before Media Foundation and COM are shut down.
    player: std::mem::ManuallyDrop<IMFPMediaPlayer>,
    started: Instant,
    /// It has opened the file (playing, paused, or its size known).
    began: bool,
    /// It has reported playing since it was last told to play.
    running: bool,
    /// Where to start, applied once the file has opened (it can't seek before).
    pending_seek: Option<f64>,
    /// The child window has been placed for the video's size.
    placed: bool,
    /// It ended and isn't looping (Play starts it over).
    ended: bool,
    /// A camera's source, shut down with the player (the player doesn't shut down a
    /// source it was handed).
    camera: Option<windows::Win32::Media::MediaFoundation::IMFMediaSource>,
    /// Media Foundation and COM were started for it on this thread.
    mf_started: bool,
    com_started: bool,
}

impl Mf {
    /// Opens `spec` into `host`, playing at once unless `paused`, `start` seconds in.
    fn start(host: HWND, spec: &VideoSpec, paused: bool, start: f64) -> Result<Self, VideoError> {
        // SAFETY: COM and Media Foundation for this thread, matched in Drop; both count.
        let com_started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        // SAFETY: as above.
        let mf_started = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok() };
        let source = spec.path.to_string_lossy();
        let camera = core_video::camera_of(&source);
        let url = HSTRING::from(spec.path.as_os_str());
        // A camera has no file: the player starts empty and is given the camera's source.
        let url = if camera.is_some() {
            windows::core::PCWSTR::null()
        } else {
            windows::core::PCWSTR(url.as_ptr())
        };
        let mut player: Option<IMFPMediaPlayer> = None;
        // SAFETY: plain call; `url` (null, or the HSTRING above, alive) and the
        // out-pointer are valid for it.
        let made = unsafe {
            MFPCreateMediaPlayer(
                url,
                !paused && camera.is_none(),
                Default::default(),
                None::<&IMFPMediaPlayerCallback>,
                Some(host),
                Some(&mut player),
            )
        };
        let mut mf = Self {
            player: match (made, player) {
                (Ok(()), Some(p)) => std::mem::ManuallyDrop::new(p),
                (Err(e), _) => {
                    Self::release(com_started, mf_started);
                    return Err(VideoError::Windows(e.to_string()));
                }
                (Ok(()), None) => {
                    Self::release(com_started, mf_started);
                    return Err(VideoError::Windows("no player".into()));
                }
            },
            started: Instant::now(),
            began: false,
            running: false,
            pending_seek: (start > 0.0 && camera.is_none()).then_some(start),
            placed: false,
            camera: None,
            ended: false,
            mf_started,
            com_started,
        };
        // SAFETY: plain COM calls on this thread's player.
        unsafe {
            let _ = mf.player.SetMute(spec.muted);
            let _ = mf.player.SetBorderColor(ground(spec.white));
            // Letterboxed until its size is known and the window is placed.
            let _ = mf
                .player
                .SetAspectRatioMode(MFVideoARMode_PreservePicture.0 as u32);
        }
        if let Some(name) = camera {
            let Some(src) = crate::media::camera_source(name) else {
                return Err(VideoError::CameraUnavailable);
            };
            // Kept first, so it's shut down whatever happens next.
            mf.camera = Some(src.clone());
            let mut item = None;
            // SAFETY: plain COM calls on this thread's player; the camera source and the
            // item are released when dropped (the player keeps its own reference).
            let set = unsafe {
                mf.player
                    .CreateMediaItemFromObject(&src, true, 0, Some(&mut item))
                    .and_then(|()| match &item {
                        Some(i) => mf.player.SetMediaItem(i),
                        None => Err(windows::core::Error::empty()),
                    })
                    .and_then(|()| if paused { Ok(()) } else { mf.player.Play() })
            };
            if let Err(e) = set {
                return Err(VideoError::Windows(e.to_string()));
            }
            tracing::info!("video: camera with Windows");
            return Ok(mf);
        }
        mf.set_volume(spec.loudness());
        tracing::info!("video: playing with Windows");
        Ok(mf)
    }

    /// Its volume, percent (above [`MF_VOLUME_MAX`] plays as that: it can't boost).
    fn set_volume(&self, pct: u32) {
        let v = pct.min(MF_VOLUME_MAX) as f32 / 100.0;
        // SAFETY: plain COM call on this thread's player.
        let _ = unsafe { self.player.SetVolume(v) };
    }

    fn release(com: bool, mf: bool) {
        // SAFETY: matches the startups in `start`.
        unsafe {
            if mf {
                let _ = MFShutdown();
            }
            if com {
                CoUninitialize();
            }
        }
    }

    /// The video's display size, once it's known.
    fn size(&self) -> Option<(u32, u32)> {
        let (mut video, mut ratio) = (SIZE::default(), SIZE::default());
        // SAFETY: plain COM call; the out-pointers are valid for it.
        unsafe {
            self.player
                .GetNativeVideoSize(Some(&mut video), Some(&mut ratio))
        }
        .ok()?;
        if video.cx <= 0 || video.cy <= 0 {
            return None;
        }
        // Non-square pixels: the width as shown.
        let w = if ratio.cx > 0 && ratio.cy > 0 {
            (i64::from(video.cy) * i64::from(ratio.cx) / i64::from(ratio.cy)) as u32
        } else {
            video.cx as u32
        };
        Some((w, video.cy as u32))
    }

    /// Sizes and places the child window for the fit, and stretches the video to it.
    fn place(&mut self, host: HWND, screen: (u32, u32), spec: &VideoSpec) {
        let Some((vw, vh)) = self.size() else {
            return;
        };
        let r = core_video::video_rect_at(
            vw,
            vh,
            screen.0,
            screen.1,
            spec.fit,
            spec.scale,
            spec.offset,
        );
        // SAFETY: our own child window and this thread's player.
        unsafe {
            let _ = MoveWindow(host, r.x, r.y, r.w, r.h, true);
            let _ = self.player.SetAspectRatioMode(MFVideoARMode_None.0 as u32);
            let _ = self.player.UpdateVideo();
        }
        self.placed = true;
    }

    fn set_paused(&mut self, paused: bool) {
        // SAFETY: plain COM calls on this thread's player.
        unsafe {
            if paused {
                let _ = self.player.Pause();
            } else {
                if self.ended {
                    self.ended = false;
                    self.set_position(0.0);
                }
                self.running = false;
                if !self.began {
                    self.started = Instant::now();
                }
                let _ = self.player.Play();
            }
        }
    }

    fn position(&self) -> Option<f64> {
        // SAFETY: plain COM call; a VT_I8 answer is read as such.
        unsafe {
            let v = self.player.GetPosition(&MFP_POSITIONTYPE_100NS).ok()?;
            read_i64(&v).map(|t| t as f64 / TICKS_PER_SEC)
        }
    }

    fn duration(&self) -> Option<f64> {
        // SAFETY: as in `position`.
        unsafe {
            let v = self.player.GetDuration(&MFP_POSITIONTYPE_100NS).ok()?;
            read_i64(&v).map(|t| t as f64 / TICKS_PER_SEC)
        }
    }

    fn set_position(&self, secs: f64) {
        let mut v = PROPVARIANT::default();
        // SAFETY: a VT_I8 PROPVARIANT, written field by field; nothing to free.
        unsafe {
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = VT_I8;
            inner.Anonymous.hVal = (secs * TICKS_PER_SEC) as i64;
            let _ = self.player.SetPosition(&MFP_POSITIONTYPE_100NS, &v);
        }
    }

    fn seek(&mut self, delta: f64) {
        let Some(pos) = self.position() else {
            return;
        };
        self.seek_to(core_video::seek_target(pos, delta, self.duration()));
    }

    fn seek_to(&mut self, secs: f64) {
        if !self.began {
            // It can't seek until the file has opened.
            self.pending_seek = Some(secs);
            return;
        }
        self.ended = false;
        self.set_position(secs);
    }

    fn tick(&mut self, host: HWND, screen: (u32, u32), spec: &VideoSpec, paused: bool) -> Tick {
        if !self.placed {
            self.place(host, screen, spec);
        }
        // SAFETY: plain COM call on this thread's player.
        let state = unsafe { self.player.GetState() }.ok();
        let playing = state == Some(MFP_MEDIAPLAYER_STATE_PLAYING);
        // Opened: playing, paused, or (started paused) its size known.
        self.began |=
            playing || state == Some(MFP_MEDIAPLAYER_STATE_PAUSED) || self.size().is_some();
        self.running |= playing;
        if self.began
            && let Some(at) = self.pending_seek.take()
        {
            self.set_position(at);
        }
        if !self.began {
            // Opened paused, it may not say it has opened until it's played: the limit
            // counts from Play.
            return if !paused && self.started.elapsed() > START_LIMIT {
                Tick::Failed(VideoError::Unsupported)
            } else {
                Tick::Fine
            };
        }
        // Stopped after playing (not before a Play has taken effect): the end.
        if state == Some(MFP_MEDIAPLAYER_STATE_STOPPED) && self.running && !paused && !self.ended {
            self.running = false;
            if spec.looping {
                self.set_position(0.0);
                // SAFETY: plain COM call on this thread's player.
                let _ = unsafe { self.player.Play() };
            } else {
                self.ended = true;
                return Tick::Ended;
            }
        }
        Tick::Fine
    }
}

/// A PROPVARIANT's 64-bit integer, when it holds one.
///
/// # Safety
///
/// `v` must be an initialised PROPVARIANT.
unsafe fn read_i64(v: &PROPVARIANT) -> Option<i64> {
    // SAFETY: the type tag says which union member is live.
    unsafe {
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt == VT_I8).then_some(inner.Anonymous.hVal)
    }
}

impl Drop for Mf {
    fn drop(&mut self) {
        // SAFETY: plain COM calls on this thread's player.
        unsafe {
            let _ = self.player.Stop();
            let _ = self.player.Shutdown();
            if let Some(camera) = self.camera.take() {
                let _ = camera.Shutdown();
            }
            // SAFETY: never used again; released while COM is still up.
            std::mem::ManuallyDrop::drop(&mut self.player)
        };
        Self::release(self.com_started, self.mf_started);
    }
}
