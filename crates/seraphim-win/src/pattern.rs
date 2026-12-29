//! The test-pattern window and Find My Mouse's ring on the real screen (PLAN.md §1).
//!
//! A pattern window is a borderless, topmost window covering one monitor, hidden from
//! capture and with no on-screen text. ← → cycle the patterns, Esc closes it (so does
//! Alt+F4, or Seraphim). Each window has its own thread; pixels come from a render
//! callback (`seraphim_core::patterns`), drawn 1:1 with `SetDIBitsToDevice`.
//!
//! Find My Mouse's [`ScreenRing`] is a click-through, per-pixel-alpha window that
//! follows the pointer until it's dismissed or fades.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use seraphim_core::findmouse::Ring;
use seraphim_core::model::IRect;
use seraphim_core::patterns::{ARROW_PAD, Pattern, find_mouse_arrow, sync};
use seraphim_core::show::Fill;

use crate::video::{Tick, Told, Video, VideoError, VideoSpec};
use seraphim_core::video_sync::Clock;
use windows::Win32::Foundation::RECT;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, EndPaint, GetDC, HDC, InvalidateRect, PAINTSTRUCT, ReleaseDC, SRCCOPY,
    SelectObject, SetDIBitsToDevice, StretchDIBits,
};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GetWindowLongW,
    HWND_TOPMOST, KillTimer, LWA_ALPHA, LWA_COLORKEY, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SW_SHOW, SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos,
    ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WM_APP,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_PAINT, WM_QUIT, WM_SETCURSOR, WM_TIMER,
    WM_WINDOWPOSCHANGING, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WaitMessage,
};
use windows::core::w;

/// Renders the screen at a size: the pattern if one is showing, else the other layers.
pub type Render = Arc<dyn Fn(Option<Pattern>, u32, u32) -> Frame + Send + Sync>;

/// One picture for the window: top-down BGRA, and a line of text to draw over it (the
/// clock's message).
#[derive(Debug)]
pub struct Frame {
    pub pixels: Vec<u8>,
    pub text: Option<Text>,
    /// The clock's shapes (already in `pixels`): drawn again over a playing video, with
    /// the text, which would otherwise cover them.
    pub clock: Vec<Fill>,
    /// A moving picture: draw again after this long (its next frame).
    pub next_in: Option<Duration>,
}

impl Frame {
    /// Draws the text into `pixels` (`width` × `height`), as the window draws it over them.
    ///
    /// The window draws the clock's message with GDI after the pixels, so a copy of
    /// `pixels` alone (a screenshot) would miss it. Does nothing when there's no text or
    /// the drawing surface can't be made.
    pub fn flatten_text(&mut self, width: u32, height: u32) {
        let Some(t) = self.text.as_ref().filter(|t| !t.text.is_empty()) else {
            return;
        };
        let len = width as usize * height as usize * 4;
        if width == 0 || height == 0 || self.pixels.len() != len {
            return;
        }
        // SAFETY: a memory DC and a DIB section of exactly `len` bytes, made, used and
        // deleted here; `bits` is only read or written while the DIB exists.
        unsafe {
            let mem = CreateCompatibleDC(None);
            if mem.is_invalid() {
                return;
            }
            let info = bitmap_info(width, height);
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(mem);
                return;
            };
            if bits.is_null() {
                let _ = DeleteObject(dib.into());
                let _ = DeleteDC(mem);
                return;
            }
            let old = SelectObject(mem, dib.into());
            std::ptr::copy_nonoverlapping(self.pixels.as_ptr(), bits.cast::<u8>(), len);
            draw_text(mem, t);
            // GDI flushes before the bits are read back.
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            std::ptr::copy_nonoverlapping(bits.cast::<u8>(), self.pixels.as_mut_ptr(), len);
            SelectObject(mem, old);
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(mem);
        }
        // GDI text leaves alpha at 0 where it drew: the picture is opaque.
        self.pixels.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    }
}

/// A line of text centred in a rectangle (screen pixels, from the window's corner).
#[derive(Debug)]
pub struct Text {
    pub text: String,
    pub rect: IRect,
    pub rgb: [u8; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatternEvent {
    /// The pattern on monitor `gdi_name` changed (← →).
    Changed(String, Pattern),
    /// The window closed (Esc, Alt+F4, or [`PatternWindow::close`]).
    Closed(String),
    /// Space paused (`true`) or played the video on monitor `gdi_name`.
    VideoPaused(String, bool),
    /// The video on monitor `gdi_name` ended without looping (it now counts as paused
    /// there; Play starts it over).
    VideoEnded(String),
    /// ← or → on monitor `gdi_name`, whose video follows a clock with others: they all go
    /// this many seconds on (back: negative).
    VideoSeek(String, f64),
    /// Neither player could play the video on monitor `gdi_name`.
    VideoFailed(String, crate::video::VideoError),
    /// ↑ or ↓ over the Sync pattern moved its click: the new offset, milliseconds.
    SyncOffset(i32),
    /// A window of its own opened above an output window (the clock over a video): what
    /// covers the screen goes back above it.
    Restack,
    /// A timer key pressed in this window while it shows the timer.
    ///
    /// The app does what the key does over the screen's tile.
    TimerKey(String, TimerKey),
}

/// The timer's keys, as the window passes them on ([`PatternEvent::TimerKey`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerKey {
    /// Space, Enter or Page Up.
    StartPause,
    /// Ctrl+Enter.
    Reset,
    /// Home: Timer, Clock, Stopwatch.
    Mode,
    /// End: the bells at zero on or off.
    Bells,
    /// Page Down: the bell at the warning on or off.
    Chime,
    /// Delete: the screen fades to black, or back.
    Black,
    /// The arrows: so many seconds more (← −1 min, → +1, ↑ +10, ↓ −5).
    Adjust(i64),
}

/// The timer key `key` is (with Ctrl held or not), if any.
fn timer_key(key: u16, ctrl: bool) -> Option<TimerKey> {
    Some(match key {
        k if k == VK_RETURN.0 && ctrl => TimerKey::Reset,
        k if ctrl && k != VK_RETURN.0 => return None,
        k if k == VK_SPACE.0 || k == VK_RETURN.0 || k == VK_PRIOR.0 => TimerKey::StartPause,
        k if k == VK_HOME.0 => TimerKey::Mode,
        k if k == VK_END.0 => TimerKey::Bells,
        k if k == VK_NEXT.0 => TimerKey::Chime,
        k if k == VK_DELETE.0 => TimerKey::Black,
        k if k == VK_LEFT.0 => TimerKey::Adjust(-60),
        k if k == VK_RIGHT.0 => TimerKey::Adjust(60),
        k if k == VK_UP.0 => TimerKey::Adjust(600),
        k if k == VK_DOWN.0 => TimerKey::Adjust(-300),
        _ => return None,
    })
}

/// What the app tells a window about its video.
enum VideoMsg {
    /// The video to play, if any, and whether the screen's media layer shows it.
    Spec(Option<VideoSpec>, bool),
    /// The clock it keeps with, if any.
    Follow(Option<Clock>),
    Paused(bool),
    /// To these seconds from its start.
    Seek(f64),
}

/// No pattern, in [`WM_SET_PATTERN`]'s `wparam` (a pattern's is its number, 0–100).
const NO_PATTERN: usize = 1000;

/// Your own patterns' numbers (07–99) that have files: ← → go through them after Noise.
static EXTRA_PATTERNS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// Sets which of your own patterns ← → go through ([`EXTRA_PATTERNS`]).
pub fn set_extra_patterns(numbers: Vec<u8>) {
    *seraphim_core::locks::lock(&EXTRA_PATTERNS) = numbers;
}

fn extra_patterns() -> Vec<u8> {
    seraphim_core::locks::lock(&EXTRA_PATTERNS).clone()
}

/// Posted with the new pattern's number in `wparam` ([`NO_PATTERN`]: none).
const WM_SET_PATTERN: u32 = WM_APP + 2;
/// Posted to draw the layers again (the clock's next second, a new mask).
const WM_REFRESH: u32 = WM_APP + 4;
/// Posted when a [`VideoMsg`] waits.
const WM_VIDEO: u32 = WM_APP + 5;
/// The timer that looks after a playing video.
const VIDEO_TIMER: usize = 1;
/// How often, in ms.
const VIDEO_TICK_MS: u32 = 100;
/// Posted when a video's still has been decoded.
const WM_STILL: u32 = WM_APP + 6;
/// Posted to fade the whole window: `wparam` the opacity to reach (0–255), `lparam` over
/// how many ms.
const WM_WINDOW_FADE: u32 = WM_APP + 7;
/// Posted when the window is retired ([`PatternWindow::retire`]): it ignores keys from
/// then on and gives up the keyboard.
const WM_RETIRE: u32 = WM_APP + 8;
/// The whole window's fade, stepping about once a frame.
const WINDOW_FADE_TIMER: usize = 6;
/// The timer for a moving picture's next frame.
const ANIM_TIMER: usize = 2;
/// How far a playing video may be from where it was last told to be, seconds: more than
/// mpv's place is late by (it's asked twice a second).
const TOLD_NEAR_SECS: f64 = 0.7;
/// The timer that steps a crossfade.
const FADE_TIMER: usize = 3;
/// [`PatternWindow::video_position`] with no video: −1.0's bits.
const NO_POSITION: u64 = 0xBFF0_0000_0000_0000;
/// A crossfade's steps, ms apart: about 60 a second, what the screen can show.
const FADE_STEP_MS: u32 = 16;
/// The shortest delay Windows' timers keep, ms.
const MIN_TIMER_MS: u32 = 10;

/// How often a covered window's moving picture looks whether it's uncovered, ms: soon
/// enough that it moves again as the blackout lifts (which fades over longer).
const HUSHED_CHECK_MS: u32 = 100;

/// Handle to one monitor's pattern window. Dropping it closes the window.
pub struct PatternWindow {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
    video: Sender<VideoMsg>,
    /// Set when Seraphim itself closes it (dropping the handle), so no
    /// [`PatternEvent::Closed`] says the user did.
    quiet: Arc<AtomicBool>,
    /// Where its video plays, seconds (an `f64`'s bits; below zero: none, or paused at
    /// a still), a few times a second.
    video_at: Arc<AtomicU64>,
    /// How long its video is, as `video_at`; below zero: not known.
    video_length: Arc<AtomicU64>,
    /// What else is known of its video ([`Video::told`]).
    video_known: Arc<Mutex<Option<Told>>>,
    /// Covered (blacked out): no hiss, and a moving picture waits ([`PatternWindow::hush`]).
    hushed: Arc<AtomicBool>,
}

struct State {
    gdi_name: String,
    pattern: Option<Pattern>,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    text: Option<Text>,
    clock: Vec<Fill>,
    /// A crossfade under way: from these pixels, since then, over so many ms.
    fade: Option<(Vec<u8>, Instant, u32)>,
    /// What a crossfade shows now (painted instead of `pixels` while it runs).
    blend: Vec<u8>,
    /// The clock and text over a playing video ([`sync_overlay`]).
    overlay: Option<isize>,
    /// Set by each paint: the Sync pattern then redraws in full.
    repainted: bool,
    /// When Space was last pressed over the Sync pattern: its hand leaves a red ghost
    /// where it was then.
    sync_ghost: Option<Instant>,
    render: Render,
    events: Sender<PatternEvent>,
    wake: Arc<dyn Fn() + Send + Sync>,
    quiet: Arc<AtomicBool>,
    video_at: Arc<AtomicU64>,
    video_length: Arc<AtomicU64>,
    video_known: Arc<Mutex<Option<Told>>>,
    /// The clock its video follows ([`Video::follow`]).
    video_clock: Option<Clock>,
    /// Where the app was last told the video is, seconds, and when.
    video_told: Option<(f64, Instant)>,
    hushed: Arc<AtomicBool>,
    video_rx: Receiver<VideoMsg>,
    video_spec: Option<VideoSpec>,
    video_as_media: bool,
    video_paused: bool,
    /// The file neither player could play: not tried again until another is chosen.
    video_failed: Option<std::path::PathBuf>,
    /// Taken out while it's worked on, so its calls never meet a borrowed state.
    video: Option<Video>,
    /// Since when the video has been paused.
    paused_since: Option<Instant>,
    /// A long-paused video, its player let go: its last frame, and where to go on.
    still: Option<Still>,
    /// This pause has asked for a still already (asked once, not every 30 s).
    release_tried: bool,
    /// Stills decoded on workers.
    still_tx: Sender<StillDone>,
    still_rx: Receiver<StillDone>,
}

/// A fade of the whole window: from, to, when it started, over how many ms.
type WindowFade = (u8, u8, Instant, u32);

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// The whole window's opacity now, and its fade (from, to, start, ms), if one is
    /// under way. Only while it isn't 255 is the window layered.
    static WINDOW_ALPHA: std::cell::Cell<(u8, Option<WindowFade>)> =
        const { std::cell::Cell::new((255, None)) };
    /// Retired ([`PatternWindow::retire`]): keys do nothing.
    static RETIRED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl PatternWindow {
    /// Opens a pattern on the monitor at `rect` (desktop pixels). `wake` runs after each
    /// event so the UI notices. `fade_in_ms`: it fades in from nothing over that long
    /// (0: at once).
    pub fn open(
        gdi_name: String,
        rect: IRect,
        pattern: Option<Pattern>,
        render: Render,
        events: Sender<PatternEvent>,
        wake: Arc<dyn Fn() + Send + Sync>,
        fade_in_ms: u32,
    ) -> std::io::Result<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let (video, video_rx) = std::sync::mpsc::channel();
        let (still_tx, still_rx) = std::sync::mpsc::channel();
        let quiet = Arc::new(AtomicBool::new(false));
        let quiet_here = Arc::clone(&quiet);
        let video_at = Arc::new(AtomicU64::new(NO_POSITION));
        let video_at_here = Arc::clone(&video_at);
        let video_length = Arc::new(AtomicU64::new(NO_POSITION));
        let video_length_here = Arc::clone(&video_length);
        let video_known = Arc::default();
        let video_known_here = Arc::clone(&video_known);
        let hushed = Arc::new(AtomicBool::new(false));
        let hushed_here = Arc::clone(&hushed);
        let thread = std::thread::Builder::new()
            .name("test-pattern".into())
            .spawn(move || {
                let (w, h) = (rect.w.max(1) as u32, rect.h.max(1) as u32);
                let frame = render(pattern, w, h);
                let next_in = frame.next_in;
                STATE.with(|s| {
                    *s.borrow_mut() = Some(State {
                        gdi_name,
                        pattern,
                        width: w,
                        height: h,
                        pixels: frame.pixels,
                        text: frame.text,
                        clock: frame.clock,
                        fade: None,
                        blend: Vec::new(),
                        overlay: None,
                        repainted: false,
                        sync_ghost: None,
                        render,
                        events,
                        wake,
                        quiet: quiet_here,
                        video_at: video_at_here,
                        video_length: video_length_here,
                        video_known: video_known_here,
                        video_clock: None,
                        video_told: None,
                        hushed: hushed_here,
                        video_rx,
                        video_spec: None,
                        video_as_media: false,
                        video_paused: false,
                        video_failed: None,
                        video: None,
                        paused_since: None,
                        still: None,
                        release_tried: false,
                        still_tx,
                        still_rx,
                    });
                });
                let hwnd = create_pattern_window(rect, fade_in_ms > 0);
                if let Some(h) = hwnd.filter(|_| fade_in_ms > 0) {
                    start_window_fade(h, 255, fade_in_ms);
                }
                let _ = tx.send(hwnd.map(|h| h.0 as isize));
                if let Some(hwnd) = hwnd {
                    // Without it, what opens moving (a clock) would stand still until the
                    // next change.
                    time_next_frame(hwnd, next_in);
                    pump(hwnd);
                }
                STATE.with(|s| s.borrow_mut().take());
            })?;
        let hwnd = rx
            .recv()
            .ok()
            .flatten()
            .ok_or_else(|| std::io::Error::other("pattern window not created"))?;
        Ok(Self {
            hwnd,
            thread: Some(thread),
            video,
            quiet,
            video_at,
            video_length,
            video_known,
            hushed,
        })
    }

    /// Covered (`true`: a blackout over it) or not: covered, Noise's hiss stops and a
    /// moving picture stops drawing new frames, as nobody sees them; uncovered, both go on.
    pub fn hush(&self, covered: bool) {
        self.hushed.store(covered, Ordering::Relaxed);
    }

    /// Its window, to keep it just below Seraphim ([`crate::shell::place_below`]).
    pub fn hwnd(&self) -> crate::Hwnd {
        crate::Hwnd(self.hwnd)
    }

    /// Where its video plays now, seconds (up to a few tenths old); `None` with no
    /// video playing in it.
    pub fn video_position(&self) -> Option<f64> {
        let at = f64::from_bits(self.video_at.load(Ordering::Relaxed));
        (at >= 0.0).then_some(at)
    }

    /// How long its video is, seconds, once that's known; `None` with no video, a camera
    /// or a live stream.
    pub fn video_length(&self) -> Option<f64> {
        let length = f64::from_bits(self.video_length.load(Ordering::Relaxed));
        (length > 0.0).then_some(length)
    }

    /// Puts the window over `rect` (desktop pixels) again, its size when it opened: Windows
    /// moves windows about while displays come and go.
    pub fn put_back(&self, rect: IRect) {
        // SAFETY: positions a window of ours without waiting for its thread; harmless if
        // it has closed.
        let _ = unsafe {
            SetWindowPos(
                HWND(self.hwnd as *mut std::ffi::c_void),
                None,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        };
    }

    /// Shows another pattern, or none (the other layers).
    pub fn set(&self, p: Option<Pattern>) {
        self.set_faded(p, 0);
    }

    /// Shows another pattern (or none), crossfading from what shows now over `fade_ms`
    /// (0: at once): for a new pattern or picture, not for the clock's every second.
    pub fn set_faded(&self, p: Option<Pattern>, fade_ms: u32) {
        let index = p.map_or(NO_PATTERN, |p| usize::from(p.number()));
        // SAFETY: posting to a window of ours; harmless if it has closed.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_SET_PATTERN,
                WPARAM(index),
                LPARAM(fade_ms as isize),
            )
        };
    }

    /// Draws the layers again (the clock's next second, a changed mask or message).
    pub fn refresh(&self) {
        // SAFETY: as in `set`.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_REFRESH,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }

    /// Plays `spec` (`None`: no video) in the media layer when `as_media`.
    pub fn set_video(&self, spec: Option<VideoSpec>, as_media: bool) {
        self.post_video(VideoMsg::Spec(spec, as_media));
    }

    /// Pauses or plays the video.
    pub fn set_video_paused(&self, paused: bool) {
        self.post_video(VideoMsg::Paused(paused));
    }

    /// Keeps the video with `clock`; `None` lets it play by itself.
    pub fn follow_video(&self, clock: Option<Clock>) {
        self.post_video(VideoMsg::Follow(clock));
    }

    /// What's known of its video while mpv plays it, up to a few tenths of a second old.
    pub fn video_told(&self) -> Option<Told> {
        seraphim_core::locks::lock(&self.video_known).clone()
    }

    /// Goes to `secs` from the video's start.
    pub fn seek_video(&self, secs: f64) {
        self.post_video(VideoMsg::Seek(secs));
    }

    fn post_video(&self, m: VideoMsg) {
        if self.video.send(m).is_ok() {
            // SAFETY: as in `set`.
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                    WM_VIDEO,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    }

    /// Takes it out of use before it closes (fading out): its keys do nothing, it says
    /// nothing more, and it lets go of the keyboard.
    pub fn retire(&self) {
        self.quiet.store(true, Ordering::SeqCst);
        // SAFETY: as in `set`.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_RETIRE,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }

    /// Fades the whole window to `opacity` (0: nothing of it shows; 255: all of it) over
    /// `ms`, smoothly, on its own thread: to take it away gently before closing it.
    pub fn fade_window(&self, opacity: u8, ms: u32) {
        // SAFETY: as in `set`.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_WINDOW_FADE,
                WPARAM(usize::from(opacity)),
                LPARAM(ms as isize),
            )
        };
    }

    pub fn close(&self) {
        // SAFETY: as in `set`.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

impl Drop for PatternWindow {
    fn drop(&mut self) {
        // Seraphim's own doing (a display change, the layers cleared): not the user's.
        self.quiet.store(true, Ordering::SeqCst);
        self.close();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn create_pattern_window(rect: IRect, faded_in: bool) -> Option<HWND> {
    // SAFETY: class registration and window creation on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(pattern_proc),
            hInstance: instance.into(),
            lpszClassName: w!("SeraphimTestPattern"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        // Fading in: layered, and clear, until the fade brings it up.
        let ex = if faded_in {
            WS_EX_TOOLWINDOW | WS_EX_LAYERED
        } else {
            WS_EX_TOOLWINDOW
        };
        let hwnd = CreateWindowExW(
            // Not topmost: Seraphim keeps it just below itself.
            ex,
            w!("SeraphimTestPattern"),
            w!("Seraphim test pattern"),
            WS_POPUP | WS_CLIPCHILDREN,
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .inspect_err(|e| tracing::error!("test pattern window: {e}"))
        .ok()?;
        if faded_in {
            WINDOW_ALPHA.with(|a| a.set((0, None)));
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        }
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOW);
        // Focused, so ← → and Esc reach it.
        let _ = SetForegroundWindow(hwnd);
        Some(hwnd)
    }
}

/// The window's message loop. While the Sync pattern shows it also animates, once per
/// refresh of its monitor ([`SyncLoop`]); otherwise it sleeps until a message comes.
/// While Noise shows, it holds the hiss ([`crate::noise_audio`]).
fn pump(hwnd: HWND) {
    let mut msg = MSG::default();
    let mut sync_loop: Option<SyncLoop> = None;
    // Held while this screen shows Noise: its hiss plays.
    let mut hiss: Option<crate::noise_audio::Hiss> = None;
    loop {
        // SAFETY: standard message handling for this thread's window.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let shown = STATE.with(|s| {
            s.borrow_mut().as_mut().map(|st| {
                let repainted = std::mem::take(&mut st.repainted);
                (
                    st.pattern,
                    st.width,
                    st.height,
                    st.gdi_name.clone(),
                    repainted,
                    st.sync_ghost.take(),
                )
            })
        });
        let hushed = STATE.with(|s| {
            s.borrow().as_ref().is_none_or(|st| {
                st.hushed.load(Ordering::Relaxed) || st.quiet.load(Ordering::SeqCst)
            })
        });
        let noise = !hushed && matches!(shown, Some((Some(Pattern::Noise), ..)));
        if noise && hiss.is_none() {
            hiss = Some(crate::noise_audio::Hiss::hold());
        } else if !noise {
            hiss = None;
        }
        match shown {
            Some((Some(Pattern::Sync), w, h, gdi, repainted, ghost)) => {
                let m = sync_loop.get_or_insert_with(|| SyncLoop::new(&gdi));
                if repainted {
                    // The paint put the still picture back: draw everything again.
                    m.prev = None;
                }
                if let Some(at) = ghost {
                    // Where the hand was seen when Space went down.
                    m.ghost = Some(
                        at.saturating_duration_since(sync_epoch().0)
                            .as_secs_f64()
                            .fract(),
                    );
                }
                m.frame(hwnd, w, h);
            }
            Some(_) => {
                sync_loop = None;
                // SAFETY: plain call; returns when a message arrives.
                let _ = unsafe { WaitMessage() };
            }
            None => return,
        }
    }
}

/// The Sync pattern's clock: when it started, as an `Instant` and on the audio clock
/// ([`seraphim_win::sync_audio::now_100ns`]). One for every screen, so all of them turn
/// and flash together, and the click is on their seconds.
fn sync_epoch() -> (Instant, u64) {
    static EPOCH: std::sync::OnceLock<(Instant, u64)> = std::sync::OnceLock::new();
    *EPOCH.get_or_init(|| (Instant::now(), crate::sync_audio::now_100ns()))
}

/// The Sync pattern's animation: waits for each refresh of its monitor, measures it, and
/// draws what changed (`seraphim_core::patterns::sync`).
///
/// Each frame is drawn for the moment it will be seen
/// (`seraphim_core::patterns::sync::seen_at`), and the click is placed in its own audio
/// stream on the seconds of the same clock ([`crate::sync_audio`]): the flash is seen as
/// the click is heard, as far as Seraphim's side goes.
struct SyncLoop {
    /// The monitor's DXGI output, to wait for its own vertical blank; without one, DWM's
    /// composition clock stands in.
    output: Option<windows::Win32::Graphics::Dxgi::IDXGIOutput>,
    frame: u64,
    last: Option<Instant>,
    /// Smoothed frame interval, seconds.
    period: f64,
    missed: u64,
    /// Long waits in a row, and the frames they'd count missed: a long run of them is a
    /// slower refresh rate, not missed frames.
    long_run: u64,
    long_missed: u64,
    prev: Option<sync::SyncFrame>,
    /// Where the hand's red ghost is (a turn), since Space was pressed.
    ghost: Option<f64>,
    /// The click stream; `None` when another screen's Sync has it ([`CLICKING`]).
    clicker: Option<crate::sync_audio::SyncClick>,
    /// When a stream that ended may be started again (not every frame).
    retry_at: Option<Instant>,
}

/// Whether a Sync loop plays the clicks: one stream for all the screens, which share one
/// clock.
static CLICKING: AtomicBool = AtomicBool::new(false);

impl SyncLoop {
    fn new(gdi_name: &str) -> Self {
        let mut s = Self {
            output: dxgi_output(gdi_name),
            frame: 0,
            last: None,
            period: 0.0,
            missed: 0,
            long_run: 0,
            long_missed: 0,
            prev: None,
            ghost: None,
            clicker: None,
            retry_at: None,
        };
        s.take_click();
        s
    }

    /// Starts the click stream if no other screen's Sync has it (the first, or the one
    /// that had it closed); one that ended (its device went) starts again on the current
    /// default device, at most once every [`CLICK_RETRY`].
    fn take_click(&mut self) {
        if self.clicker.as_ref().is_some_and(|c| !c.is_alive())
            && self.retry_at.is_none_or(|at| Instant::now() >= at)
        {
            self.retry_at = Some(Instant::now() + CLICK_RETRY);
            self.clicker = crate::sync_audio::SyncClick::start(sync_epoch().1);
            if self.clicker.is_none() {
                CLICKING.store(false, Ordering::SeqCst);
            }
            return;
        }
        if self.clicker.is_none()
            && CLICKING
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            self.clicker = crate::sync_audio::SyncClick::start(sync_epoch().1);
            if self.clicker.is_none() {
                CLICKING.store(false, Ordering::SeqCst);
            }
        }
    }

    fn frame(&mut self, hwnd: HWND, w: u32, h: u32) {
        let waited = match &self.output {
            // SAFETY: a plain wait on our output; returns at its next vertical blank.
            Some(o) => unsafe { o.WaitForVBlank() }.is_ok(),
            None => false,
            // SAFETY: a plain wait for the next DWM composition.
        } || unsafe { DwmFlush() }.is_ok();
        if !waited {
            std::thread::sleep(Duration::from_millis(SYNC_FALLBACK_MS));
        }
        let now = Instant::now();
        if let Some(last) = self.last {
            let dt = (now - last).as_secs_f64();
            if self.period == 0.0 {
                self.period = dt;
            } else {
                // A wait that took about two periods or more means frames went by unseen.
                let lost = (dt / self.period).round() as u64;
                if lost >= 2 && self.frame > SYNC_WARMUP {
                    self.long_run += 1;
                    self.long_missed += lost - 1;
                    if self.long_run >= SYNC_RESYNC {
                        // The refresh rate dropped: measure it again, nothing missed.
                        self.period = dt;
                        (self.long_run, self.long_missed) = (0, 0);
                    }
                } else {
                    self.missed += std::mem::take(&mut self.long_missed);
                    self.long_run = 0;
                    self.period += (dt - self.period) * SYNC_SMOOTHING;
                }
            }
        }
        self.last = Some(now);
        self.frame += 1;
        self.take_click();
        let hz = if self.period > 0.0 {
            (1.0 / self.period).round() as u32
        } else {
            0
        };
        // Drawn for the moment it's seen, on the clock the click keeps.
        let period = if self.period > 0.0 {
            self.period
        } else {
            1.0 / f64::from(SYNC_ASSUMED_HZ)
        };
        let t = sync::seen_at((now - sync_epoch().0).as_secs_f64(), period);
        let mut m = sync::layout(self.frame, t, hz, self.missed.min(9999) as u32, w, h);
        m.ghost = self.ghost;
        m.offset = f64::from(crate::sync_audio::offset_ms()) / 1000.0;
        let fills = sync::fills(self.prev.as_ref(), &m, w, h);
        self.prev = Some(m);
        // SAFETY: our own window's DC, released before returning; brushes deleted.
        unsafe {
            let dc = GetDC(Some(hwnd));
            for f in fills {
                let [r, g, b] = f.rgb;
                let brush = CreateSolidBrush(COLORREF(
                    u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16,
                ));
                let rect = RECT {
                    left: f.rect.x,
                    top: f.rect.y,
                    right: f.rect.right(),
                    bottom: f.rect.bottom(),
                };
                FillRect(dc, &rect, brush);
                let _ = DeleteObject(brush.into());
            }
            ReleaseDC(Some(hwnd), dc);
        }
    }
}

impl Drop for SyncLoop {
    fn drop(&mut self) {
        // Stops the stream, and lets the next Sync click.
        if self.clicker.take().is_some() {
            CLICKING.store(false, Ordering::SeqCst);
        }
    }
}

/// How long after a click stream ended a new one is tried.
const CLICK_RETRY: Duration = Duration::from_secs(1);

/// Before the refresh is measured (the first frame), this rate is assumed.
const SYNC_ASSUMED_HZ: u32 = 60;
/// The first frames only settle the measured interval; misses aren't counted yet.
const SYNC_WARMUP: u64 = 30;
/// Long waits in a row taken as a lower refresh rate rather than missed frames: far
/// more than a stutter lasts, about half a second at 60 Hz.
const SYNC_RESYNC: u64 = 30;
/// How fast the measured interval follows changes (exponential smoothing factor).
const SYNC_SMOOTHING: f64 = 0.05;
/// Without any refresh signal, about 60 Hz.
const SYNC_FALLBACK_MS: u64 = 16;

/// The DXGI output showing `gdi_name` (`\\.\DISPLAY1`), to wait for its vertical blank.
fn dxgi_output(gdi_name: &str) -> Option<windows::Win32::Graphics::Dxgi::IDXGIOutput> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    // SAFETY: plain DXGI enumeration; the interfaces are reference counted.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if let Ok(desc) = output.GetDesc() {
                    let n = desc.DeviceName.iter().position(|&c| c == 0).unwrap_or(32);
                    if String::from_utf16_lossy(&desc.DeviceName[..n]) == gdi_name {
                        return Some(output);
                    }
                }
                o += 1;
            }
            a += 1;
        }
        None
    }
}

/// Has a moving picture's next frame drawn when it's due; `None`: it doesn't move.
fn time_next_frame(hwnd: HWND, next_in: Option<Duration>) {
    // SAFETY: our own window's timer, on its own thread.
    unsafe {
        match next_in {
            Some(d) => {
                let ms = u32::try_from(d.as_millis()).unwrap_or(u32::MAX);
                SetTimer(Some(hwnd), ANIM_TIMER, ms.max(MIN_TIMER_MS), None);
            }
            None => {
                let _ = KillTimer(Some(hwnd), ANIM_TIMER);
            }
        }
    }
}

/// Re-renders with `p` and repaints; `announce`: tell the app (← →).
fn show_pattern(hwnd: HWND, p: Option<Pattern>, announce: bool) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(st) = s.as_mut() else { return };
        st.pattern = p;
        let frame = (st.render)(p, st.width, st.height);
        st.pixels = frame.pixels;
        st.text = frame.text;
        st.clock = frame.clock;
        time_next_frame(hwnd, frame.next_in);
        if announce && let Some(p) = p {
            let _ = st
                .events
                .send(PatternEvent::Changed(st.gdi_name.clone(), p));
            (st.wake)();
        }
    });
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    sync_video(hwnd);
    sync_overlay(hwnd);
}

/// The colour the clock overlay leaves see-through (`LWA_COLORKEY`): almost black, so
/// anti-aliased text edges blend towards black, as an outline would.
const OVERLAY_KEY: COLORREF = COLORREF(0x0001_0001);

/// Over a playing video (which covers the window's own drawing), the clock and its
/// message go in a click-through window of their own, owned by the output window so it
/// stays above it, and hidden from capture like it. Opened, repainted or closed here.
fn sync_overlay(hwnd: HWND) {
    let Some((wants, current)) = STATE.with(|s| {
        let s = s.borrow();
        let st = s.as_ref()?;
        let wants = (st.video.is_some() || st.still.is_some())
            && (!st.clock.is_empty() || st.text.is_some());
        Some((wants, st.overlay))
    }) else {
        return;
    };
    let overlay = match (wants, current) {
        (true, Some(o)) => {
            // SAFETY: our own window, on this thread.
            let _ = unsafe { InvalidateRect(Some(HWND(o as *mut std::ffi::c_void)), None, false) };
            Some(o)
        }
        (true, None) => {
            let made = create_overlay(hwnd).map(|h| h.0 as isize);
            // A new window above the output window: the app puts blackouts and masks
            // back over it.
            if made.is_some() {
                STATE.with(|s| {
                    if let Some(st) = s.borrow().as_ref() {
                        let _ = st.events.send(PatternEvent::Restack);
                        (st.wake)();
                    }
                });
            }
            made
        }
        (false, Some(o)) => {
            // SAFETY: our own window, on this thread.
            let _ = unsafe { DestroyWindow(HWND(o as *mut std::ffi::c_void)) };
            None
        }
        (false, None) => None,
    };
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.overlay = overlay;
        }
    });
}

fn create_overlay(owner: HWND) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    // SAFETY: class registration and window creation on this thread; plain calls after.
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(owner, &mut r).ok()?;
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(overlay_proc),
            hInstance: instance.into(),
            lpszClassName: w!("SeraphimClockOverVideo"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("SeraphimClockOverVideo"),
            w!(""),
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            // The owner: always above it.
            Some(owner),
            None,
            Some(instance.into()),
            None,
        )
        .inspect_err(|e| tracing::error!(error = %e, "clock over video"))
        .ok()?;
        let _ = SetLayeredWindowAttributes(hwnd, OVERLAY_KEY, 0, LWA_COLORKEY);
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(hwnd)
    }
}

extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, HTTRANSPARENT, WM_NCHITTEST};
    match msg {
        WM_PAINT => {
            // SAFETY: standard WM_PAINT; brushes are deleted after use.
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let screen_dc = BeginPaint(hwnd, &mut ps);
                let mut all = RECT::default();
                let _ = GetClientRect(hwnd, &mut all);
                paint_buffered(
                    screen_dc,
                    all.right - all.left,
                    all.bottom - all.top,
                    |hdc| {
                        let fill = |rect: &RECT, c: COLORREF| {
                            let brush = CreateSolidBrush(c);
                            FillRect(hdc, rect, brush);
                            let _ = DeleteObject(brush.into());
                        };
                        fill(&all, OVERLAY_KEY);
                        STATE.with(|s| {
                            if let Some(st) = s.borrow().as_ref() {
                                // The digits are many thin rectangles (their slanted
                                // ends): one brush per color, made once.
                                let mut brush: Option<(
                                    [u8; 3],
                                    windows::Win32::Graphics::Gdi::HBRUSH,
                                )> = None;
                                for f in &st.clock {
                                    let [r, g, b] = f.rgb;
                                    if brush.is_none_or(|(c, _)| c != f.rgb) {
                                        if let Some((_, old)) = brush.take() {
                                            let _ = DeleteObject(old.into());
                                        }
                                        let c = COLORREF(
                                            u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16,
                                        );
                                        brush = Some((f.rgb, CreateSolidBrush(c)));
                                    }
                                    let rect = RECT {
                                        left: f.rect.x,
                                        top: f.rect.y,
                                        right: f.rect.right(),
                                        bottom: f.rect.bottom(),
                                    };
                                    if let Some((_, b)) = brush {
                                        FillRect(hdc, &rect, b);
                                    }
                                }
                                if let Some((_, old)) = brush {
                                    let _ = DeleteObject(old.into());
                                }
                                if let Some(t) = &st.text {
                                    draw_text(hdc, t);
                                }
                            }
                        });
                    },
                );
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // SAFETY: default handling for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// After this long paused, a video's player is let go (its decoder and memory), leaving
/// its last frame; Play opens it again where it was.
const RELEASE_AFTER: Duration = Duration::from_secs(30);

/// A long-paused video's last frame, shown in its player's place.
struct Still {
    path: std::path::PathBuf,
    /// Where it was, seconds.
    at: f64,
    /// `at` is no longer the frame it shows (a seek).
    moved: bool,
    /// Where it's drawn, from the window's corner (as the video was placed).
    rect: IRect,
    width: u32,
    height: u32,
    /// Top-down BGRA.
    bgra: Vec<u8>,
}

/// A still decoded on a worker: which file, where Play goes on from, the pause it was
/// asked for (since when), and the frame (or why not).
type StillDone = (
    std::path::PathBuf,
    f64,
    Option<Instant>,
    Result<crate::media::Picture, crate::media::MediaError>,
);

/// Asks a worker for a long-paused video's frame (Windows decodes it, which can take a
/// moment); [`WM_STILL`] brings it back to [`take_still`]. Tried once a pause.
fn release_video(hwnd: HWND) {
    let Some((path, at, side, since, tx)) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut()?;
        st.release_tried = true;
        let v = st.video.as_ref()?;
        let shown = v.position().unwrap_or(0.0);
        // Stopped at its end, Play starts it over: so does the reopened one. The still is
        // the frame on screen either way.
        let resume = if v.at_end() { 0.0 } else { shown };
        Some((
            v.path().to_path_buf(),
            (shown, resume),
            st.width.max(st.height),
            st.paused_since,
            st.still_tx.clone(),
        ))
    }) else {
        return;
    };
    let (shown, resume) = at;
    let target = hwnd.0 as isize;
    let job = move || {
        let frame = crate::media::video_frame(&path, Some(shown), side);
        if tx.send((path, resume, since, frame)).is_ok() {
            // SAFETY: posting to our window; harmless if it has closed.
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(target as *mut std::ffi::c_void)),
                    WM_STILL,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("video-still".into())
        .spawn(job)
    {
        tracing::warn!(error = %e, "video: no still worker; its player stays");
    }
}

/// Takes a finished still: if the same video is still there, paused since the still was
/// asked for (not played and paused again meanwhile, which would leave the frame and the
/// place to go on from out of date), its player goes and the frame shows in its place;
/// otherwise it's dropped.
fn take_still(hwnd: HWND) {
    let done: Vec<StillDone> = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|st| st.still_rx.try_iter().collect())
            .unwrap_or_default()
    });
    for (path, at, since, frame) in done {
        let p = match frame {
            Ok(p) => p,
            Err(e) => {
                tracing::info!(error = %e, "video: no still for it; its player stays");
                continue;
            }
        };
        let old = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let st = s.as_mut()?;
            let same = st.paused_since == since
                && st
                    .video
                    .as_ref()
                    .is_some_and(|v| v.paused() && v.path() == path);
            if !same {
                return None;
            }
            let (fit, scale, offset) = st
                .video_spec
                .as_ref()
                .map_or((Default::default(), 1.0, (0, 0)), |v| {
                    (v.fit, v.scale, v.offset)
                });
            let rect = seraphim_core::video::video_rect_at(
                p.width, p.height, st.width, st.height, fit, scale, offset,
            );
            let mut bgra = p.rgba;
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
            st.still = Some(Still {
                path,
                at,
                moved: false,
                rect,
                width: p.width,
                height: p.height,
                bgra,
            });
            st.paused_since = None;
            st.video.take()
        });
        if let Some(v) = old {
            drop(v);
            tracing::info!("video: paused long, player let go");
            // SAFETY: our own window and its timer.
            unsafe {
                let _ = KillTimer(Some(hwnd), VIDEO_TIMER);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            sync_overlay(hwnd);
        }
    }
}

/// Starts, changes or stops the video to match the pattern and what the app asked for.
fn sync_video(hwnd: HWND) {
    let Some((wants, current, paused, w, h, start)) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut()?;
        let shown = st.pattern.is_none() && st.video_as_media;
        let wants = st
            .video_spec
            .clone()
            .filter(|v| shown && st.video_failed.as_ref() != Some(&v.path));
        // A still stays while its video is wanted and paused; otherwise it goes, and the
        // video starts again where it was.
        let still_path = st.still.as_ref().map(|k| k.path.clone());
        let moved = st.still.as_ref().is_some_and(|k| k.moved);
        let keep_still =
            st.video_paused && !moved && wants.as_ref().map(|v| &v.path) == still_path.as_ref();
        if keep_still {
            // Placed again for the fit and size asked for now.
            if let (Some(k), Some(spec)) = (st.still.as_mut(), wants.as_ref()) {
                k.rect = seraphim_core::video::video_rect_at(
                    k.width,
                    k.height,
                    st.width,
                    st.height,
                    spec.fit,
                    spec.scale,
                    spec.offset,
                );
            }
            return Some((None, None, true, st.width, st.height, None));
        }
        let start = st
            .still
            .take()
            .filter(|k| wants.as_ref().map(|v| &v.path) == Some(&k.path))
            .map(|k| k.at);
        Some((
            wants,
            st.video.take(),
            st.video_paused,
            st.width,
            st.height,
            Some(start.unwrap_or(0.0)),
        ))
    }) else {
        return;
    };
    // Keeping a still: nothing else changes.
    let Some(start) = start else {
        // SAFETY: our own window (the still may have moved).
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
        return;
    };
    // SAFETY: our own window (the still may have gone).
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    let mut failed = None;
    let video = match (wants, current) {
        (None, _) => None,
        // The same file (a camera at the same size) and player: changed where it plays.
        (Some(spec), Some(mut v))
            if v.path() == spec.path
                && v.run() == spec.feed.as_ref().map(|f| f.run)
                && v.camera_size() == spec.camera_size
                && v.mpv() == spec.mpv.as_deref() =>
        {
            v.update(&spec);
            Some(v)
        }
        (Some(spec), old) => {
            // The old one stops before the new one starts, and what was known of it, and
            // the clock it kept with, go with it.
            drop(old);
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    st.video_clock = None;
                    *seraphim_core::locks::lock(&st.video_known) = None;
                }
            });
            let path = spec.path.clone();
            Video::open(hwnd.0 as isize, w, h, spec, paused, start)
                .inspect_err(|e| failed = Some((path, e.clone())))
                .ok()
        }
    };
    // SAFETY: our own window's timer.
    unsafe {
        if video.is_some() {
            SetTimer(Some(hwnd), VIDEO_TIMER, VIDEO_TICK_MS, None);
        } else {
            let _ = KillTimer(Some(hwnd), VIDEO_TIMER);
        }
    }
    put_video(video, failed);
    // Started or stopped here too (← → onto a pattern or back off it, Space on a still).
    sync_capture(hwnd);
}

/// Puts the video back in the state; a failure is remembered and told to the app.
fn put_video(video: Option<Video>, failed: Option<(std::path::PathBuf, VideoError)>) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        // No video now: no position (the timer that reports it has stopped).
        if video.is_none()
            && let Some(st) = s.as_ref()
        {
            st.video_at.store(NO_POSITION, Ordering::Relaxed);
            st.video_length.store(NO_POSITION, Ordering::Relaxed);
            *seraphim_core::locks::lock(&st.video_known) = None;
        }
        let Some(st) = s.as_mut() else { return };
        st.video = video;
        if let Some((path, why)) = failed {
            tracing::warn!(error = %why, "video can't play");
            st.video_failed = Some(path);
            let _ = st
                .events
                .send(PatternEvent::VideoFailed(st.gdi_name.clone(), why));
            (st.wake)();
        }
    });
}

/// Runs `f` on the playing video, if any, outside the borrowed state.
fn with_video<R>(f: impl FnOnce(&mut Video) -> R) -> Option<R> {
    let mut v = STATE.with(|s| s.borrow_mut().as_mut().and_then(|st| st.video.take()))?;
    let r = f(&mut v);
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.video = Some(v);
        }
    });
    Some(r)
}

/// Takes the app's video messages.
fn video_messages(hwnd: HWND) {
    let msgs: Vec<VideoMsg> = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|st| st.video_rx.try_iter().collect())
            .unwrap_or_default()
    });
    let mut resync = false;
    for m in msgs {
        match m {
            VideoMsg::Spec(spec, as_media) => {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        let which = |v: &Option<VideoSpec>| {
                            v.as_ref()
                                .map(|v| (v.path.clone(), v.feed.as_ref().map(|f| f.run)))
                        };
                        if which(&spec) != which(&st.video_spec) {
                            st.video_failed = None;
                        }
                        st.video_spec = spec;
                        st.video_as_media = as_media;
                    }
                });
                resync = true;
            }
            VideoMsg::Follow(clock) => {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.video_clock = clock;
                    }
                });
                with_video(|v| v.follow(clock));
            }
            VideoMsg::Seek(secs) => {
                let playing = with_video(|v| v.seek_to(secs)).is_some();
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        // A still being made is of where it was.
                        st.paused_since = None;
                        st.release_tried = false;
                        // A still's video opens again, paused, on the frame asked for.
                        if let Some(k) = st.still.as_mut().filter(|_| !playing) {
                            k.at = secs;
                            k.moved = true;
                            resync = true;
                        }
                    }
                });
            }
            VideoMsg::Paused(p) => {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.video_paused = p;
                    }
                });
                with_video(|v| v.set_paused(p));
                // A still opens its video again.
                resync = true;
            }
        }
    }
    if resync {
        sync_video(hwnd);
        sync_overlay(hwnd);
        sync_capture(hwnd);
    }
}

/// While a video plays, or its frame stands in for it (paused long), the window can be
/// captured, so Seraphim's own previews (and the tile on its canvas) show the video, which
/// it can't draw itself. Otherwise it's left out of captures like Seraphim's other windows
/// (it draws those layers itself).
fn sync_capture(hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::WDA_NONE;
    let playing = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|st| st.video.is_some() || st.still.is_some())
    });
    let affinity = if playing {
        WDA_NONE
    } else {
        WDA_EXCLUDEFROMCAPTURE
    };
    // SAFETY: plain Win32 call on this thread's own window.
    if let Err(e) = unsafe { SetWindowDisplayAffinity(hwnd, affinity) } {
        tracing::warn!(error = %e, "output window capture affinity");
    }
}

extern "system" fn pattern_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            // SAFETY: standard WM_PAINT; the pixel buffer is w×h×4 and outlives the call.
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let screen_dc = BeginPaint(hwnd, &mut ps);
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.repainted = true;
                        // The picture and the message over it reach the screen together:
                        // drawn straight to it, the message flashed off each second.
                        paint_buffered(screen_dc, st.width as i32, st.height as i32, |hdc| {
                            let info = bitmap_info(st.width, st.height);
                            let shown = if st.fade.is_some() && st.blend.len() == st.pixels.len() {
                                &st.blend
                            } else {
                                &st.pixels
                            };
                            SetDIBitsToDevice(
                                hdc,
                                0,
                                0,
                                st.width,
                                st.height,
                                0,
                                0,
                                0,
                                st.height,
                                shown.as_ptr().cast(),
                                &info,
                                DIB_RGB_COLORS,
                            );
                            if let Some(k) = &st.still {
                                let info = bitmap_info(k.width, k.height);
                                StretchDIBits(
                                    hdc,
                                    k.rect.x,
                                    k.rect.y,
                                    k.rect.w,
                                    k.rect.h,
                                    0,
                                    0,
                                    k.width as i32,
                                    k.height as i32,
                                    Some(k.bgra.as_ptr().cast()),
                                    &info,
                                    DIB_RGB_COLORS,
                                    SRCCOPY,
                                );
                            }
                            if let Some(t) = &st.text {
                                draw_text(hdc, t);
                            }
                        });
                    }
                });
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            // No pointer over a test pattern.
            // SAFETY: plain Win32 call.
            unsafe { SetCursor(None) };
            LRESULT(1)
        }
        WM_WINDOWPOSCHANGING => {
            use windows::Win32::UI::WindowsAndMessaging::WINDOWPOS;
            // Clicked or focused, Windows would raise the window to the top of the
            // topmost band, over the blackouts. Seraphim alone orders it (below a window
            // or to HWND_TOPMOST), so a raise to plain HWND_TOP is ignored.
            // SAFETY: lparam points to the WINDOWPOS for this message.
            if let Some(pos) = unsafe { (lparam.0 as *mut WINDOWPOS).as_mut() }
                && pos.flags & SWP_NOZORDER == Default::default()
                && pos.hwndInsertAfter.0.is_null()
            {
                pos.flags |= SWP_NOZORDER;
            }
            // SAFETY: default handling for everything else.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        // Retired: keys do nothing.
        WM_KEYDOWN if RETIRED.with(std::cell::Cell::get) => LRESULT(0),
        WM_KEYDOWN => {
            let key = wparam.0 as u16;
            let (has_video, as_media) = STATE.with(|s| {
                s.borrow().as_ref().map_or((false, false), |st| {
                    (
                        st.video.is_some() || st.still.is_some(),
                        st.video.is_some() && st.pattern.is_none(),
                    )
                })
            });
            let sync = STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .is_some_and(|st| st.pattern == Some(Pattern::Sync))
            });
            // The timer on the screen (no pattern over it): its keys go to the app, as
            // over its tile; they win over the video's Space and ← →.
            let timer = STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .is_some_and(|st| st.pattern.is_none() && !st.clock.is_empty())
            });
            // SAFETY: plain Win32 call.
            let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
            let pressed = timer.then(|| timer_key(key, ctrl)).flatten();
            // A key held down repeats: only the arrows go on adding time; a toggle (Start,
            // Black, the bells, the mode) switches once per press.
            let repeat = lparam.0 & (1 << 30) != 0;
            if let Some(k) = pressed {
                if repeat && !matches!(k, TimerKey::Adjust(_)) {
                    return LRESULT(0);
                }
                STATE.with(|s| {
                    if let Some(st) = s.borrow().as_ref() {
                        let _ = st
                            .events
                            .send(PatternEvent::TimerKey(st.gdi_name.clone(), k));
                        (st.wake)();
                    }
                });
            } else if timer && timer_key(key, false).is_some() {
                // A timer key with Ctrl (but Ctrl+Enter): nothing, rather than the
                // video's or the patterns' use of the key over the timer.
            } else if key == VK_ESCAPE.0 {
                // SAFETY: destroying our own window.
                let _ = unsafe { DestroyWindow(hwnd) };
            } else if sync && (key == VK_UP.0 || key == VK_DOWN.0) {
                // ↑ ↓ move the click by a hundredth: later, earlier.
                let step = if key == VK_UP.0 {
                    seraphim_core::settings::SYNC_OFFSET_STEP_MS
                } else {
                    -seraphim_core::settings::SYNC_OFFSET_STEP_MS
                };
                let range = seraphim_core::settings::SYNC_OFFSET_MS;
                let ms = crate::sync_audio::offset_ms()
                    .saturating_add(step)
                    .clamp(*range.start(), *range.end());
                crate::sync_audio::set_offset_ms(ms);
                STATE.with(|s| {
                    if let Some(st) = s.borrow().as_ref() {
                        let _ = st.events.send(PatternEvent::SyncOffset(ms));
                        (st.wake)();
                    }
                });
            } else if sync && key == VK_SPACE.0 {
                // Over the Sync pattern, Space marks where the hand is seen: a red ghost
                // of it stays there, one at a time.
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.sync_ghost = Some(Instant::now());
                    }
                });
            } else if has_video && key == VK_SPACE.0 {
                // Space plays and pauses the video (a long-paused one's still: plays).
                let paused = with_video(|v| {
                    let p = !v.paused();
                    v.set_paused(p);
                    p
                })
                .or(Some(false));
                if let Some(p) = paused {
                    STATE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.video_paused = p;
                            let _ = st
                                .events
                                .send(PatternEvent::VideoPaused(st.gdi_name.clone(), p));
                            (st.wake)();
                        }
                    });
                    sync_video(hwnd);
                    sync_overlay(hwnd);
                }
            } else if as_media && (key == VK_LEFT.0 || key == VK_RIGHT.0) {
                // ← → seek the video in the media layer (Shift: further); with the Image
                // pattern they still step through the patterns.
                // SAFETY: plain Win32 call.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                let step = if shift {
                    seraphim_core::video::SEEK_STEP_BIG
                } else {
                    seraphim_core::video::SEEK_STEP
                };
                let delta = if key == VK_LEFT.0 { -step } else { step };
                let followed = STATE.with(|s| {
                    let s = s.borrow();
                    let st = s.as_ref().filter(|st| st.video_clock.is_some())?;
                    let _ = st
                        .events
                        .send(PatternEvent::VideoSeek(st.gdi_name.clone(), delta));
                    (st.wake)();
                    Some(())
                });
                if followed.is_none() {
                    with_video(|v| v.seek(delta));
                }
            } else if key == VK_LEFT.0 || key == VK_RIGHT.0 {
                // ← → cycle the patterns while one shows.
                let next = STATE.with(|s| {
                    s.borrow().as_ref().and_then(|st| {
                        st.pattern
                            .map(|p| p.step(key == VK_RIGHT.0, &extra_patterns()))
                    })
                });
                if let Some(p) = next {
                    show_pattern(hwnd, Some(p), true);
                }
            }
            LRESULT(0)
        }
        WM_RETIRE => {
            RETIRED.with(|r| r.set(true));
            // SAFETY: our own window: no longer the one with the keyboard.
            unsafe {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongW(hwnd, GWL_EXSTYLE, (ex | WS_EX_NOACTIVATE.0) as i32);
                if windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == hwnd {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(None);
                }
            }
            LRESULT(0)
        }
        WM_WINDOW_FADE => {
            let to = wparam.0.min(255) as u8;
            let ms = u32::try_from(lparam.0.max(0)).unwrap_or(0);
            start_window_fade(hwnd, to, ms);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == WINDOW_FADE_TIMER => {
            step_window_fade(hwnd);
            LRESULT(0)
        }
        WM_SET_PATTERN => {
            let p = u8::try_from(wparam.0).ok().and_then(Pattern::from_number);
            let fade_ms = u32::try_from(lparam.0).unwrap_or(0);
            // What shows now (mid-fade: the blend), to fade from. The Sync pattern
            // draws itself, so it never fades.
            let from = STATE.with(|s| {
                let s = s.borrow();
                let st = s.as_ref()?;
                let sync = st.pattern == Some(Pattern::Sync) || p == Some(Pattern::Sync);
                (fade_ms > 0 && !sync).then(|| {
                    if st.fade.is_some() && st.blend.len() == st.pixels.len() {
                        st.blend.clone()
                    } else {
                        st.pixels.clone()
                    }
                })
            });
            show_pattern(hwnd, p, false);
            if let Some(from) = from {
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.blend.clone_from(&from);
                        st.fade = Some((from, Instant::now(), fade_ms));
                    }
                });
                // SAFETY: our own window's timer.
                unsafe { SetTimer(Some(hwnd), FADE_TIMER, FADE_STEP_MS, None) };
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == ANIM_TIMER => {
            let (p, hushed) = STATE.with(|s| {
                s.borrow().as_ref().map_or((None, false), |st| {
                    (st.pattern, st.hushed.load(Ordering::Relaxed))
                })
            });
            // Covered: no new frame nobody would see; the timer looks again later.
            if hushed {
                // SAFETY: our own window's timer, set again.
                unsafe { SetTimer(Some(hwnd), ANIM_TIMER, HUSHED_CHECK_MS, None) };
                return LRESULT(0);
            }
            // SAFETY: our own window's timer; show_pattern sets it again if needed.
            let _ = unsafe { KillTimer(Some(hwnd), ANIM_TIMER) };
            show_pattern(hwnd, p, false);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == FADE_TIMER => {
            let done = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let Some(st) = s.as_mut() else { return true };
                let Some((from, start, ms)) = &st.fade else {
                    return true;
                };
                let t = start.elapsed().as_secs_f32() * 1000.0 / (*ms).max(1) as f32;
                if t >= 1.0 {
                    st.fade = None;
                    st.blend = Vec::new();
                    return true;
                }
                let mut out = std::mem::take(&mut st.blend);
                seraphim_core::patterns::crossfade(from, &st.pixels, t, &mut out);
                st.blend = out;
                false
            });
            // SAFETY: our own window and its timer.
            unsafe {
                if done {
                    let _ = KillTimer(Some(hwnd), FADE_TIMER);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_REFRESH => {
            let p = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.pattern));
            show_pattern(hwnd, p, false);
            LRESULT(0)
        }
        WM_VIDEO => {
            video_messages(hwnd);
            LRESULT(0)
        }
        WM_STILL => {
            take_still(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == VIDEO_TIMER => {
            // Paused long: the player is let go.
            let paused = with_video(|v| v.paused()).unwrap_or(false);
            let release = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let st = s.as_mut()?;
                if !paused {
                    st.paused_since = None;
                    st.release_tried = false;
                    return Some(false);
                }
                let long =
                    st.paused_since.get_or_insert_with(Instant::now).elapsed() > RELEASE_AFTER;
                // One in sync stays: played again, it has to start with the others.
                Some(long && !st.release_tried && st.video_clock.is_none())
            });
            if release == Some(true) {
                release_video(hwnd);
            }
            let at = with_video(|v| (v.position(), v.length(), v.paused(), v.told()));
            STATE.with(|s| {
                if let (Some(st), Some((at, length, paused, told))) = (s.borrow_mut().as_mut(), at)
                {
                    let track = |t: &Option<Told>| t.as_ref().and_then(|t| t.track);
                    let news = {
                        let mut known = seraphim_core::locks::lock(&st.video_known);
                        let news = track(&known) != track(&told);
                        *known = told;
                        news
                    };
                    let bits = |v: Option<f64>| v.map_or(NO_POSITION, f64::to_bits);
                    st.video_at.store(bits(at), Ordering::Relaxed);
                    let long = st.video_length.swap(bits(length), Ordering::Relaxed);
                    // The app hears of a length now known, and of a place that isn't where
                    // playing on from the last one told would be: a seek, a loop, a stall.
                    let now = at.unwrap_or(-1.0);
                    let (told, since) = *st.video_told.get_or_insert((now, Instant::now()));
                    let off = if paused {
                        now != told
                    } else {
                        (told + since.elapsed().as_secs_f64() - now).abs() > TOLD_NEAR_SECS
                    };
                    if long != bits(length) || off || news {
                        st.video_told = Some((now, Instant::now()));
                        (st.wake)();
                    }
                }
            });
            match with_video(Video::tick) {
                Some(Tick::Failed(why)) => {
                    let old =
                        STATE.with(|s| s.borrow_mut().as_mut().and_then(|st| st.video.take()));
                    let path = old.as_ref().map(|v| v.path().to_path_buf());
                    drop(old);
                    // SAFETY: our own window's timer.
                    let _ = unsafe { KillTimer(Some(hwnd), VIDEO_TIMER) };
                    put_video(None, path.map(|p| (p, why)));
                    sync_overlay(hwnd);
                    sync_capture(hwnd);
                }
                Some(Tick::Ended) => {
                    // It ended without looping: paused, so Play starts it over.
                    STATE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            st.video_paused = true;
                            let _ = st
                                .events
                                .send(PatternEvent::VideoEnded(st.gdi_name.clone()));
                            (st.wake)();
                        }
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // The video stops while its window still exists; the clock over it goes too.
            let old = STATE.with(|s| s.borrow_mut().as_mut().and_then(|st| st.video.take()));
            drop(old);
            sync_overlay(hwnd);
            STATE.with(|s| {
                if let Some(st) = s.borrow().as_ref()
                    && !st.quiet.load(Ordering::SeqCst)
                {
                    let _ = st.events.send(PatternEvent::Closed(st.gdi_name.clone()));
                    (st.wake)();
                }
            });
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling (WM_CLOSE → DestroyWindow, Alt+F4 included).
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Paints through an off-screen buffer of `w` × `h`: `draw` draws into it, then it's
/// copied to `hdc` in one go, so a picture and the text over it show up together.
///
/// When the buffer can't be made, `draw` draws straight to `hdc`.
fn paint_buffered(hdc: HDC, w: i32, h: i32, draw: impl FnOnce(HDC)) {
    // SAFETY: a memory DC and bitmap made, used and deleted here, on this thread; the old
    // bitmap is selected back before they go.
    unsafe {
        let mem = CreateCompatibleDC(Some(hdc));
        if mem.is_invalid() || w <= 0 || h <= 0 {
            if !mem.is_invalid() {
                let _ = DeleteDC(mem);
            }
            draw(hdc);
            return;
        }
        let bitmap = CreateCompatibleBitmap(hdc, w, h);
        if bitmap.is_invalid() {
            let _ = DeleteDC(mem);
            draw(hdc);
            return;
        }
        let old = SelectObject(mem, bitmap.into());
        draw(mem);
        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
    }
}

/// Draws a line of text centred in its rectangle, in Segoe UI at the rectangle's height,
/// smaller when that would be wider than the rectangle.
fn draw_text(hdc: windows::Win32::Graphics::Gdi::HDC, t: &Text) {
    use windows::Win32::Graphics::Gdi::{
        CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_QUALITY, DT_CENTER, DT_NOPREFIX,
        DT_SINGLELINE, DT_VCENTER, DrawTextW, FF_DONTCARE, FW_NORMAL, GetTextExtentPoint32W, HFONT,
        OUT_DEFAULT_PRECIS, SetBkMode, SetTextColor, TRANSPARENT,
    };
    if t.text.is_empty() {
        return;
    }
    let mut text: Vec<u16> = t.text.encode_utf16().collect();
    let font = |height: i32| -> HFONT {
        // SAFETY: plain GDI call; the caller deletes the font.
        unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                DEFAULT_QUALITY,
                FF_DONTCARE.0 as u32,
                w!("Segoe UI Variable Display"),
            )
        }
    };
    // SAFETY: plain GDI calls on a DC we're painting; each font is deselected and deleted.
    unsafe {
        let height = (t.rect.h * 8 / 10).max(MIN_TEXT_PX);
        let mut f = font(height);
        let old = SelectObject(hdc, f.into());
        // Too wide for the line: the same text, smaller, to fit (with a little room).
        let mut size = SIZE::default();
        let room = t.rect.w * 95 / 100;
        if GetTextExtentPoint32W(hdc, &text, &mut size).as_bool() && size.cx > room && size.cx > 0 {
            let fitted = (i64::from(height) * i64::from(room) / i64::from(size.cx)) as i32;
            SelectObject(hdc, old);
            let _ = DeleteObject(f.into());
            f = font(fitted.max(MIN_TEXT_PX));
            SelectObject(hdc, f.into());
        }
        SetBkMode(hdc, TRANSPARENT);
        let [r, g, b] = t.rgb;
        SetTextColor(
            hdc,
            COLORREF(u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16),
        );
        let mut rc = RECT {
            left: t.rect.x,
            top: t.rect.y,
            right: t.rect.right(),
            bottom: t.rect.bottom(),
        };
        DrawTextW(
            hdc,
            &mut text,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(hdc, old);
        let _ = DeleteObject(f.into());
    }
}

/// Smallest message text, pixels: below this a long message would be unreadable anyway,
/// and it's clipped at the sides instead.
const MIN_TEXT_PX: i32 = 8;

/// A top-down 32-bit BGRA DIB header.
fn bitmap_info(w: u32, h: u32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The ring window: nothing to draw on request (layered), default handling.
extern "system" fn ring_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: default handling.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Find My Mouse on the real screen: a big inverted arrow over the pointer that follows
/// it, on its own thread.
///
/// It ends after [`dismiss`](Self::dismiss) or when it fades (the pointer moved, then
/// stopped), like the ring on the previews. Dropping it dismisses it without waiting.
pub struct ScreenRing {
    dismissed: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ScreenRing {
    /// Shows the arrow over the pointer now, `height` logical pixels tall (scaled for
    /// the pointer's monitor).
    pub fn show(height: u32) -> Option<Self> {
        let dismissed = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let (d, f) = (Arc::clone(&dismissed), Arc::clone(&finished));
        let thread = std::thread::Builder::new()
            .name("find-mouse-ring".into())
            .spawn(move || {
                run_screen_ring(height, &d);
                f.store(true, Ordering::Relaxed);
            })
            .inspect_err(|e| tracing::error!("find my mouse ring thread: {e}"))
            .ok()?;
        Some(Self {
            dismissed,
            finished,
            thread: Some(thread),
        })
    }

    pub fn dismiss(&self) {
        self.dismissed.store(true, Ordering::Relaxed);
    }

    /// Gone from the screen.
    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }
}

impl Drop for ScreenRing {
    /// Asks the ring to fade (about 150 ms) and doesn't wait: its thread ends on its own.
    fn drop(&mut self) {
        self.dismiss();
        drop(self.thread.take());
    }
}

/// The pointer's monitor DPI scale (1.0 at 96 DPI).
fn scale_at(p: POINT) -> f32 {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (mut x, mut y) = (96u32, 96u32);
    // SAFETY: a monitor handle from the system and two out-pointers.
    unsafe {
        let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as f32 / 96.0
}

/// Held while the real pointer is hidden or put back, so that one ends before the other
/// starts. Not by [`show_cursor_after_crash`], which mustn't wait for anyone.
static CURSOR_CHANGE: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// What Find My Mouse has done to the real pointer: one of the three below.
static CURSOR: AtomicU8 = AtomicU8::new(CURSOR_OWN);
/// The user's own cursors.
const CURSOR_OWN: u8 = 0;
/// Blanked, or being blanked now.
const CURSOR_HIDDEN: u8 = 1;
/// Put back by [`show_cursor_after_crash`] while the arrow was still up: not blanked again.
const CURSOR_GIVEN_BACK: u8 = 2;

/// Hides the real pointer (every system cursor shape blank) while the big arrow is up,
/// so the arrow shows on top of where it is; false when the arrow was dismissed already.
///
/// [`show_real_cursor`] puts the user's own cursors back, [`show_cursor_after_crash`] when
/// Seraphim crashes; a marker file left behind (it was ended while hidden) makes
/// [`restore_cursor_if_left_hidden`] do that at the next start.
fn hide_real_cursor(dismissed: &AtomicBool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateCursor, OCR_APPSTARTING, OCR_CROSS, OCR_HAND, OCR_HELP, OCR_IBEAM, OCR_NO,
        OCR_NORMAL, OCR_SIZEALL, OCR_SIZENESW, OCR_SIZENS, OCR_SIZENWSE, OCR_SIZEWE, OCR_UP,
        OCR_WAIT, SetSystemCursor,
    };
    let _held = seraphim_core::locks::lock(&CURSOR_CHANGE);
    // Under the lock: Seraphim closing dismisses the arrow, then puts the pointer back, and
    // nothing would after that.
    if dismissed.load(Ordering::Relaxed) {
        return false;
    }
    crate::pointer::set_hidden(true);
    let _ = std::fs::write(cursor_marker(), b"");
    CURSOR.store(CURSOR_HIDDEN, Ordering::SeqCst);
    // 32 × 32, 1 bit a pixel: AND all set, XOR clear, which leaves the screen as it is.
    let and = [0xffu8; 128];
    let xor = [0u8; 128];
    for id in [
        OCR_NORMAL,
        OCR_IBEAM,
        OCR_WAIT,
        OCR_CROSS,
        OCR_UP,
        OCR_SIZENWSE,
        OCR_SIZENESW,
        OCR_SIZEWE,
        OCR_SIZENS,
        OCR_SIZEALL,
        OCR_NO,
        OCR_HAND,
        OCR_APPSTARTING,
        OCR_HELP,
    ] {
        if CURSOR.load(Ordering::SeqCst) != CURSOR_HIDDEN {
            break;
        }
        // SAFETY: both planes are 32 × 32 bits and outlive the call; SetSystemCursor
        // takes the new cursor over (it destroys it), so it's made again for each shape.
        unsafe {
            if let Ok(blank) =
                CreateCursor(None, 0, 0, 32, 32, and.as_ptr().cast(), xor.as_ptr().cast())
            {
                let _ = SetSystemCursor(blank, id);
            }
        }
    }
    // Given back while a shape was being blanked: that one too.
    if CURSOR.load(Ordering::SeqCst) == CURSOR_GIVEN_BACK {
        reload_cursors();
    }
    true
}

/// Has Windows load the user's own cursors again, from their settings.
fn reload_cursors() {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    // SAFETY: SPI_SETCURSORS takes no parameters; it reloads the cursors set for the user.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
}

/// Puts the user's own cursors back, after [`hide_real_cursor`].
fn show_real_cursor() {
    show_real_cursor_held(&seraphim_core::locks::lock(&CURSOR_CHANGE));
}

/// [`show_real_cursor`] with [`CURSOR_CHANGE`] held already.
fn show_real_cursor_held(_held: &std::sync::MutexGuard<'_, ()>) {
    reload_cursors();
    CURSOR.store(CURSOR_OWN, Ordering::SeqCst);
    let _ = std::fs::remove_file(cursor_marker());
    crate::pointer::set_hidden(false);
}

/// Puts the pointer back if Find My Mouse has it hidden: Seraphim is crashing.
///
/// For the panic hook and the crash reporter: it takes no lock and allocates nothing, as the
/// failing thread may hold any. The marker file stays, so the next start makes sure.
pub fn show_cursor_after_crash() {
    if CURSOR.load(Ordering::SeqCst) == CURSOR_OWN {
        return;
    }
    // Only from hidden: the arrow may have ended and put it back meanwhile.
    let _ = CURSOR.compare_exchange(
        CURSOR_HIDDEN,
        CURSOR_GIVEN_BACK,
        Ordering::SeqCst,
        Ordering::SeqCst,
    );
    reload_cursors();
}

/// The real pointer was hidden for Find My Mouse when Seraphim last stopped (it was
/// closed or crashed then): shows it again.
pub fn restore_cursor_if_left_hidden() {
    // Before looking for the marker: a hide under way hasn't written it yet.
    let held = seraphim_core::locks::lock(&CURSOR_CHANGE);
    if cursor_marker().exists() {
        tracing::warn!("the pointer was left hidden by Find My Mouse; showing it again");
        show_real_cursor_held(&held);
    }
}

fn cursor_marker() -> std::path::PathBuf {
    std::env::temp_dir().join("seraphim-find-mouse-cursor-hidden")
}

fn run_screen_ring(height: u32, dismissed: &AtomicBool) {
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    const TICK: Duration = Duration::from_millis(16);
    let mut p = POINT::default();
    // SAFETY: out-pointer to a POINT.
    if unsafe { GetCursorPos(&mut p) }.is_err() {
        return;
    }
    let height = ((height as f32 * scale_at(p)).round() as u32).max(24);
    // In the pointer's own colours, read before it's hidden.
    let (w, h, pixels) = find_mouse_arrow(height, crate::pointer::colours());
    // The arrow's tip sits on the pointer's spot.
    let pad = ARROW_PAD as i32;
    let mut ring = Ring::new((p.x, p.y), Instant::now());
    // SAFETY: window, DCs and the DIB section are created, used and destroyed on this
    // thread; the DIB's pixels are written once while the section is alive.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(ring_proc),
            hInstance: instance.into(),
            lpszClassName: w!("SeraphimFindMouse"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("SeraphimFindMouse"),
            w!("Seraphim find my mouse"),
            WS_POPUP,
            p.x - pad,
            p.y - pad,
            w as i32,
            h as i32,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        // Not in Seraphim's own previews (they draw their own).
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = bitmap_info(w, h);
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            let _ = DestroyWindow(hwnd);
            return;
        };
        let old = SelectObject(mem, dib.into());
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        // The arrow stands in for the pointer: the real one would show on top of it.
        let hidden = hide_real_cursor(dismissed);

        let extent = SIZE {
            cx: w as i32,
            cy: h as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let mut shown: Option<((i32, i32), u8)> = None;
        // Overlays put in order after it opened (a blackout, a mask, a picture: all
        // topmost) would cover it: it goes back on top every few ticks.
        const TOP_EVERY: u32 = 10;
        let mut ticks = 0u32;
        loop {
            let now = Instant::now();
            if ticks.is_multiple_of(TOP_EVERY) {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            ticks = ticks.wrapping_add(1);
            if dismissed.load(Ordering::Relaxed) {
                ring.dismiss(now);
            }
            if GetCursorPos(&mut p).is_ok() {
                ring.track((p.x, p.y), now);
            }
            if ring.done(now) {
                break;
            }
            let alpha = (ring.alpha(now) * 255.0).round() as u8;
            // Only touch the window when it moved or faded.
            if shown != Some((ring.pos, alpha)) {
                shown = Some((ring.pos, alpha));
                let pos = POINT {
                    x: ring.pos.0 - pad,
                    y: ring.pos.1 - pad,
                };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = UpdateLayeredWindow(
                    hwnd,
                    Some(screen),
                    Some(&pos),
                    Some(&extent),
                    Some(mem),
                    Some(&src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(TICK);
        }

        if hidden {
            show_real_cursor();
        }
        SelectObject(mem, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        let _ = DestroyWindow(hwnd);
    }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for PatternWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PatternWindow").finish_non_exhaustive()
    }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for ScreenRing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenRing").finish_non_exhaustive()
    }
}

/// Starts fading the whole window to `to` over `ms` from where it is now: layered while
/// it fades (a layered window takes one opacity for all of it).
fn start_window_fade(hwnd: HWND, to: u8, ms: u32) {
    let (now, _) = WINDOW_ALPHA.with(std::cell::Cell::get);
    // SAFETY: our own window, on its own thread.
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_LAYERED.0 == 0 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (ex | WS_EX_LAYERED.0) as i32);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), now, LWA_ALPHA);
        }
    }
    WINDOW_ALPHA.with(|a| a.set((now, Some((now, to, Instant::now(), ms.max(1))))));
    // SAFETY: a timer on our own window, killed when the fade ends.
    unsafe { SetTimer(Some(hwnd), WINDOW_FADE_TIMER, FADE_STEP_MS, None) };
}

/// One step of the whole window's fade; at full opacity it stops being layered, so a
/// video in it draws as before.
fn step_window_fade(hwnd: HWND) {
    let (_, fade) = WINDOW_ALPHA.with(std::cell::Cell::get);
    let Some((from, to, start, ms)) = fade else {
        // SAFETY: our own window's timer.
        let _ = unsafe { KillTimer(Some(hwnd), WINDOW_FADE_TIMER) };
        return;
    };
    let t = (start.elapsed().as_millis() as f32 / ms as f32).min(1.0);
    // Smoothstep, as the blackout's fade: gentle at both ends.
    let e = t * t * (3.0 - 2.0 * t);
    let alpha = (f32::from(from) + (f32::from(to) - f32::from(from)) * e).round() as u8;
    let done = t >= 1.0;
    WINDOW_ALPHA.with(|a| a.set((alpha, (!done).then_some((from, to, start, ms)))));
    // The clock over a video is a window of its own: it fades with this one.
    let overlay = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.overlay));
    // SAFETY: our own windows, on their own thread.
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        if let Some(ov) = overlay {
            let ov = HWND(ov as *mut std::ffi::c_void);
            let flags = if alpha == 255 {
                LWA_COLORKEY
            } else {
                LWA_COLORKEY | LWA_ALPHA
            };
            let _ = SetLayeredWindowAttributes(ov, OVERLAY_KEY, alpha, flags);
        }
        if done {
            let _ = KillTimer(Some(hwnd), WINDOW_FADE_TIMER);
            if alpha == 255 {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongW(hwnd, GWL_EXSTYLE, (ex & !WS_EX_LAYERED.0) as i32);
                let _ = windows::Win32::Graphics::Gdi::RedrawWindow(
                    Some(hwnd),
                    None,
                    None,
                    windows::Win32::Graphics::Gdi::RDW_INVALIDATE
                        | windows::Win32::Graphics::Gdi::RDW_ALLCHILDREN
                        | windows::Win32::Graphics::Gdi::RDW_FRAME,
                );
            }
        }
    }
}
