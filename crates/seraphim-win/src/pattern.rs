//! The test-pattern window and the cursor locator's ring (PLAN.md §1).
//!
//! A pattern window is a borderless, topmost window covering one monitor, hidden from
//! capture and with no on-screen text. ← → cycle the patterns, Esc closes it (so does
//! Alt+F4, or Seraphim). Each window has its own thread; pixels come from a render
//! callback (`seraphim_core::patterns`), drawn 1:1 with `SetDIBitsToDevice`.
//!
//! The locator ring is a click-through, per-pixel-alpha window that grows and fades
//! around the pointer for about a second. Find My Mouse's [`ScreenRing`] is the same kind
//! of window, following the pointer until it's dismissed or fades.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use seraphim_core::findmouse::Ring;
use seraphim_core::model::IRect;
use seraphim_core::patterns::{Pattern, find_mouse_ring, locator_ring};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GetDC,
    InvalidateRect, PAINTSTRUCT, ReleaseDC, SelectObject, SetDIBitsToDevice,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PM_REMOVE,
    PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW, SW_SHOW, SW_SHOWNOACTIVATE,
    SetCursor, SetForegroundWindow, SetWindowDisplayAffinity, ShowWindow, TranslateMessage,
    ULW_ALPHA, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_PAINT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

/// Renders a pattern at a size as top-down BGRA.
pub type Render = Arc<dyn Fn(Pattern, u32, u32) -> Vec<u8> + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternEvent {
    /// The pattern on monitor `gdi_name` changed (← →).
    Changed(String, Pattern),
    /// The window closed (Esc, Alt+F4, or [`PatternWindow::close`]).
    Closed(String),
}

/// Posted with the new pattern's index in `wparam`.
const WM_SET_PATTERN: u32 = WM_APP + 2;

/// Handle to one monitor's pattern window. Dropping it closes the window.
pub struct PatternWindow {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

struct State {
    gdi_name: String,
    pattern: Pattern,
    has_image: bool,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    render: Render,
    events: Sender<PatternEvent>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

impl PatternWindow {
    /// Opens a pattern on the monitor at `rect` (desktop pixels). `wake` runs after each
    /// event so the UI notices.
    pub fn open(
        gdi_name: String,
        rect: IRect,
        pattern: Pattern,
        has_image: bool,
        render: Render,
        events: Sender<PatternEvent>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> std::io::Result<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("test-pattern".into())
            .spawn(move || {
                let (w, h) = (rect.w.max(1) as u32, rect.h.max(1) as u32);
                let pixels = render(pattern, w, h);
                STATE.with(|s| {
                    *s.borrow_mut() = Some(State {
                        gdi_name,
                        pattern,
                        has_image,
                        width: w,
                        height: h,
                        pixels,
                        render,
                        events,
                        wake,
                    });
                });
                let hwnd = create_pattern_window(rect);
                let _ = tx.send(hwnd.map(|h| h.0 as isize));
                if hwnd.is_some() {
                    pump();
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
        })
    }

    /// Shows another pattern.
    pub fn set(&self, p: Pattern) {
        // SAFETY: posting to a window of ours; harmless if it has closed.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_SET_PATTERN,
                WPARAM(p.index()),
                LPARAM(0),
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
        self.close();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn create_pattern_window(rect: IRect) -> Option<HWND> {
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
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("SeraphimTestPattern"),
            w!("Seraphim test pattern"),
            WS_POPUP,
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
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOW);
        // Focused, so ← → and Esc reach it.
        let _ = SetForegroundWindow(hwnd);
        Some(hwnd)
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: standard message loop for this thread's window.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Re-renders with `p` and repaints.
fn show_pattern(hwnd: HWND, p: Pattern) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(st) = s.as_mut() else { return };
        st.pattern = p;
        st.pixels = (st.render)(p, st.width, st.height);
        let _ = st
            .events
            .send(PatternEvent::Changed(st.gdi_name.clone(), p));
        (st.wake)();
    });
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

extern "system" fn pattern_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            // SAFETY: standard WM_PAINT; the pixel buffer is w×h×4 and outlives the call.
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                STATE.with(|s| {
                    if let Some(st) = s.borrow().as_ref() {
                        let info = bitmap_info(st.width, st.height);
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
                            st.pixels.as_ptr().cast(),
                            &info,
                            DIB_RGB_COLORS,
                        );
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
        WM_KEYDOWN => {
            let key = wparam.0 as u16;
            if key == VK_ESCAPE.0 {
                // SAFETY: destroying our own window.
                let _ = unsafe { DestroyWindow(hwnd) };
            } else if key == VK_LEFT.0 || key == VK_RIGHT.0 {
                let next = STATE.with(|s| {
                    s.borrow()
                        .as_ref()
                        .map(|st| st.pattern.step(key == VK_RIGHT.0, st.has_image))
                });
                if let Some(p) = next {
                    show_pattern(hwnd, p);
                }
            }
            LRESULT(0)
        }
        WM_SET_PATTERN => {
            if let Some(&p) = Pattern::ALL.get(wparam.0) {
                show_pattern(hwnd, p);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            STATE.with(|s| {
                if let Some(st) = s.borrow().as_ref() {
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

/// Draws the locator ring centred on `at` (desktop pixels), `size` pixels across, for
/// about a second. Returns at once; the ring runs on its own thread.
pub fn locate(at: (i32, i32), size: u32, rgb: [u8; 3]) {
    let spawned = std::thread::Builder::new()
        .name("cursor-locator".into())
        .spawn(move || run_locator(at, size, rgb));
    if let Err(e) = spawned {
        tracing::error!("cursor locator thread: {e}");
    }
}

fn run_locator(at: (i32, i32), size: u32, rgb: [u8; 3]) {
    const DURATION: Duration = Duration::from_millis(900);
    let size = size.max(16);
    let half = (size / 2) as i32;
    // SAFETY: window, DCs and the DIB section are created and destroyed on this thread;
    // the DIB's pixel pointer is only written while the section is alive.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(locator_proc),
            hInstance: instance.into(),
            lpszClassName: w!("SeraphimLocator"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("SeraphimLocator"),
            w!("Seraphim cursor locator"),
            WS_POPUP,
            at.0 - half,
            at.1 - half,
            size as i32,
            size as i32,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);

        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = bitmap_info(size, size);
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            let _ = DestroyWindow(hwnd);
            return;
        };
        let old = SelectObject(mem, dib.into());
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let pos = POINT {
            x: at.0 - half,
            y: at.1 - half,
        };
        let extent = SIZE {
            cx: size as i32,
            cy: size as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let start = Instant::now();
        loop {
            let t = start.elapsed().as_secs_f32() / DURATION.as_secs_f32();
            if t >= 1.0 {
                break;
            }
            let frame = locator_ring(size, t, rgb);
            std::ptr::copy_nonoverlapping(frame.as_ptr(), bits.cast::<u8>(), frame.len());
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
            // Keep the window responsive while animating.
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(16));
        }

        SelectObject(mem, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        let _ = DestroyWindow(hwnd);
    }
}

extern "system" fn locator_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: default handling.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Find My Mouse on the real screen: a ring around the pointer that follows it, on its own
/// thread.
///
/// It ends after [`dismiss`](Self::dismiss) or when it fades (the pointer moved, then
/// stopped), like the ring on the previews. Dropping it dismisses it without waiting.
pub struct ScreenRing {
    dismissed: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ScreenRing {
    /// Shows the ring around the pointer now, `size` logical pixels across (scaled for
    /// the pointer's monitor).
    pub fn show(size: u32, rgb: [u8; 3]) -> Option<Self> {
        let dismissed = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let (d, f) = (Arc::clone(&dismissed), Arc::clone(&finished));
        let thread = std::thread::Builder::new()
            .name("find-mouse-ring".into())
            .spawn(move || {
                run_screen_ring(size, rgb, &d);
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

fn run_screen_ring(size: u32, rgb: [u8; 3], dismissed: &AtomicBool) {
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    const TICK: Duration = Duration::from_millis(16);
    let mut p = POINT::default();
    // SAFETY: out-pointer to a POINT.
    if unsafe { GetCursorPos(&mut p) }.is_err() {
        return;
    }
    let size = ((size as f32 * scale_at(p)).round() as u32).max(24);
    let half = (size / 2) as i32;
    let mut ring = Ring::new((p.x, p.y), Instant::now());
    // SAFETY: window, DCs and the DIB section are created, used and destroyed on this
    // thread; the DIB's pixels are written once while the section is alive.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(locator_proc),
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
            p.x - half,
            p.y - half,
            size as i32,
            size as i32,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        // Not in Seraphim's own previews (they get their own ring).
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = bitmap_info(size, size);
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            let _ = DestroyWindow(hwnd);
            return;
        };
        let old = SelectObject(mem, dib.into());
        let pixels = find_mouse_ring(size, rgb);
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let extent = SIZE {
            cx: size as i32,
            cy: size as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let mut shown: Option<((i32, i32), u8)> = None;
        loop {
            let now = Instant::now();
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
                    x: ring.pos.0 - half,
                    y: ring.pos.1 - half,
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
