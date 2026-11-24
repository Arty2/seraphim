//! Overlay windows (PLAN.md §5 "Identify").
//!
//! Identify shows each monitor's number in a large square in its top-left corner for two
//! seconds: topmost, click-through, never activated, and hidden from capture.

use std::sync::Once;

use seraphim_core::model::IRect;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
    DEFAULT_QUALITY, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint,
    FF_DONTCARE, FW_SEMIBOLD, FillRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetWindowLongPtrW, KillTimer, LWA_ALPHA, MSG, RegisterClassExW, SW_SHOWNOACTIVATE,
    SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity, SetWindowLongPtrW, ShowWindow,
    WDA_EXCLUDEFROMCAPTURE, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

const IDENTIFY_MS: u32 = 2000;
/// Square size at 100 % scale, logical px.
const BOX: i32 = 180;
const MARGIN: i32 = 40;
/// Accent #4589ff as COLORREF (0x00BBGGRR).
const ACCENT: COLORREF = COLORREF(0x00FF_8945);
const WHITE: COLORREF = COLORREF(0x00FF_FFFF);

/// One monitor to label.
#[derive(Debug, Clone, Copy)]
pub struct Label {
    pub number: u32,
    /// Desktop rectangle, physical pixels.
    pub rect: IRect,
    pub scale_pct: u16,
}

/// Shows the numbers for two seconds on a short-lived thread. Returns at once.
pub fn identify(labels: Vec<Label>) {
    let spawned = std::thread::Builder::new()
        .name("identify".into())
        .spawn(move || run_identify(&labels));
    if let Err(e) = spawned {
        tracing::error!("identify thread: {e}");
    }
}

fn run_identify(labels: &[Label]) {
    static REGISTER: Once = Once::new();
    // SAFETY: window class registration, window creation and the message loop all happen
    // on this thread; the windows are destroyed before it ends.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        REGISTER.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(identify_proc),
                hInstance: instance.into(),
                lpszClassName: w!("SeraphimIdentify"),
                ..Default::default()
            };
            RegisterClassExW(&class);
        });

        let mut windows = Vec::new();
        for l in labels {
            let size = BOX * i32::from(l.scale_pct.max(100)) / 100;
            let margin = MARGIN * i32::from(l.scale_pct.max(100)) / 100;
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                w!("SeraphimIdentify"),
                w!("Seraphim identify"),
                WS_POPUP,
                l.rect.x + margin,
                l.rect.y + margin,
                size,
                size,
                None,
                None,
                Some(instance.into()),
                None,
            ) else {
                continue;
            };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, l.number as isize);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 240, LWA_ALPHA);
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            windows.push(hwnd);
        }
        let Some(&first) = windows.first() else {
            return;
        };
        SetTimer(Some(first), 1, IDENTIFY_MS, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && msg.hwnd == first {
                let _ = KillTimer(Some(first), 1);
                break;
            }
            DispatchMessageW(&msg);
        }
        for hwnd in windows {
            let _ = DestroyWindow(hwnd);
        }
    }
}

extern "system" fn identify_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg != WM_PAINT {
        // SAFETY: default handling.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: standard WM_PAINT handling on our own window; every GDI object created is
    // deselected and deleted before returning.
    unsafe {
        let number = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let brush = CreateSolidBrush(ACCENT);
        FillRect(hdc, &rc, brush);
        let _ = DeleteObject(brush.into());

        let font = CreateFontW(
            -(rc.bottom - rc.top) * 62 / 100,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            FF_DONTCARE.0 as u32,
            w!("Segoe UI Variable Display"),
        );
        let old = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, WHITE);
        let mut text: Vec<u16> = number.to_string().encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut text,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(hwnd, &ps);
    }
    LRESULT(0)
}

/// A blackout (PLAN.md §5 "Blackout"): one black window over a monitor.
///
/// Clicks pass through it, it's never activated, and it's hidden from capture, so
/// Seraphim's preview still shows what's underneath. Dropping the handle removes it; it
/// never outlives the app.
pub struct Blackout {
    hwnd: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Posted with `wparam` 1 to show, 0 to hide (Task Manager open).
const WM_BLACKOUT_SHOW: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 3;

impl Blackout {
    pub fn open(rect: IRect) -> std::io::Result<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("blackout".into())
            .spawn(move || {
                let hwnd = create_blackout(rect);
                let _ = tx.send(hwnd.map(|h| h.0 as isize));
                if hwnd.is_some() {
                    let mut msg = MSG::default();
                    // SAFETY: this thread's message loop.
                    unsafe {
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            DispatchMessageW(&msg);
                        }
                    }
                }
            })?;
        let hwnd = rx
            .recv()
            .ok()
            .flatten()
            .ok_or_else(|| std::io::Error::other("blackout window not created"))?;
        Ok(Self {
            hwnd,
            thread: Some(thread),
        })
    }

    /// Its window, to keep it just below Seraphim ([`crate::shell::place_below`]).
    pub fn hwnd(&self) -> crate::Hwnd {
        crate::Hwnd(self.hwnd)
    }

    /// Hides or shows it again without closing it.
    pub fn set_visible(&self, visible: bool) {
        use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
        // SAFETY: posting to our own window; harmless if it has gone.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_BLACKOUT_SHOW,
                WPARAM(usize::from(visible)),
                LPARAM(0),
            )
        };
    }
}

impl Drop for Blackout {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        // SAFETY: as in `set_visible`.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn create_blackout(rect: IRect) -> Option<HWND> {
    use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
    static REGISTER: Once = Once::new();
    // SAFETY: class registration and window creation on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        REGISTER.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(blackout_proc),
                hInstance: instance.into(),
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: w!("SeraphimBlackout"),
                ..Default::default()
            };
            RegisterClassExW(&class);
        });
        let hwnd = CreateWindowExW(
            // Not topmost: Seraphim keeps it just below itself, and other apps can still
            // come above it.
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("SeraphimBlackout"),
            w!("Seraphim blackout"),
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
        .inspect_err(|e| tracing::error!("blackout window: {e}"))
        .ok()?;
        // Layered + transparent is what lets clicks through; fully opaque black.
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(hwnd)
    }
}

extern "system" fn blackout_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{PostQuitMessage, SW_HIDE, WM_DESTROY};
    match msg {
        WM_BLACKOUT_SHOW => {
            let cmd = if wparam.0 == 1 {
                SW_SHOWNOACTIVATE
            } else {
                SW_HIDE
            };
            // SAFETY: our own window.
            let _ = unsafe { ShowWindow(hwnd, cmd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling (WM_CLOSE → DestroyWindow, background erase).
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Whether Task Manager has a window open (blackouts step aside while it does).
pub fn task_manager_open() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    // SAFETY: plain Win32 call.
    unsafe { FindWindowW(w!("TaskManagerWindow"), None) }.is_ok_and(|h| !h.is_invalid())
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Blackout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Blackout").finish_non_exhaustive()
    }
}
