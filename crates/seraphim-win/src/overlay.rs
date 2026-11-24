//! Overlay windows (PLAN.md §5 "Identify").
//!
//! Identify shows each monitor's number in a large square in its top-left corner, its
//! nickname and model beside it, and a border around the screen's edge, for two seconds:
//! topmost, click-through, never activated, and hidden from capture.

use std::sync::Once;

use seraphim_core::model::IRect;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
    DEFAULT_QUALITY, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    DrawTextW, EndPaint, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, FillRect, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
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
/// The label window's width in squares: the number's square, then room for the names.
pub const LABEL_WIDTH: i32 = 4;
/// The border's thickness at 100 % scale, logical px: plain to see at the edge, thin
/// enough not to hide what's under it.
const BORDER: i32 = 8;
/// The names' background, Seraphim's dark grey.
const PANEL: COLORREF = COLORREF(0x001C_1C1C);
const GREY: COLORREF = COLORREF(0x00A8_A8A8);
/// Accent #4589ff as COLORREF (0x00BBGGRR).
const ACCENT: COLORREF = COLORREF(0x00FF_8945);
const WHITE: COLORREF = COLORREF(0x00FF_FFFF);

/// One monitor to label.
#[derive(Debug, Clone)]
pub struct Label {
    pub number: u32,
    /// The nickname, or the model when there's none.
    pub title: String,
    /// The model under a nickname; otherwise what else tells it apart (its resolution).
    pub subtitle: String,
    /// Desktop rectangle, physical pixels.
    pub rect: IRect,
    pub scale_pct: u16,
    /// Draw the border around the screen (once per screen: duplicates share one).
    pub border: bool,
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
        let ex =
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        for l in labels {
            let size = BOX * i32::from(l.scale_pct.max(100)) / 100;
            let margin = MARGIN * i32::from(l.scale_pct.max(100)) / 100;
            // The border: four thin strips along the screen's edges (user data 0).
            if l.border {
                let t = BORDER * i32::from(l.scale_pct.max(100)) / 100;
                let r = l.rect;
                for (x, y, w, h) in [
                    (r.x, r.y, r.w, t),
                    (r.x, r.bottom() - t, r.w, t),
                    (r.x, r.y, t, r.h),
                    (r.right() - t, r.y, t, r.h),
                ] {
                    let Ok(strip) = CreateWindowExW(
                        ex,
                        w!("SeraphimIdentify"),
                        w!("Seraphim identify"),
                        WS_POPUP,
                        x,
                        y,
                        w,
                        h,
                        None,
                        None,
                        Some(instance.into()),
                        None,
                    ) else {
                        continue;
                    };
                    let _ = SetLayeredWindowAttributes(strip, COLORREF(0), 240, LWA_ALPHA);
                    let _ = SetWindowDisplayAffinity(strip, WDA_EXCLUDEFROMCAPTURE);
                    let _ = ShowWindow(strip, SW_SHOWNOACTIVATE);
                    windows.push(strip);
                }
            }
            let Ok(hwnd) = CreateWindowExW(
                ex,
                w!("SeraphimIdentify"),
                w!("Seraphim identify"),
                WS_POPUP,
                l.rect.x + margin,
                l.rect.y + margin,
                // The number's square, then the names beside it.
                size * LABEL_WIDTH,
                size,
                None,
                None,
                Some(instance.into()),
                None,
            ) else {
                continue;
            };
            // The label to paint; `labels` outlives every window (destroyed below).
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, std::ptr::from_ref(l) as isize);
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
        let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let accent = CreateSolidBrush(ACCENT);
        if data == 0 {
            // A border strip.
            FillRect(hdc, &rc, accent);
            let _ = DeleteObject(accent.into());
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        // SAFETY: set in `run_identify` to a `Label` that outlives the window.
        let label = &*(data as *const Label);
        let side = rc.bottom - rc.top;
        let square = RECT {
            right: rc.left + side,
            ..rc
        };
        FillRect(hdc, &square, accent);
        let _ = DeleteObject(accent.into());
        let panel_brush = CreateSolidBrush(PANEL);
        let mut panel = RECT {
            left: square.right,
            ..rc
        };
        FillRect(hdc, &panel, panel_brush);
        let _ = DeleteObject(panel_brush.into());
        SetBkMode(hdc, TRANSPARENT);

        let font = |height: i32, weight: i32| {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight,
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
        };
        let big = font(side * 62 / 100, FW_SEMIBOLD.0 as i32);
        let old = SelectObject(hdc, big.into());
        SetTextColor(hdc, WHITE);
        let mut number: Vec<u16> = label.number.to_string().encode_utf16().collect();
        let mut sq = square;
        DrawTextW(
            hdc,
            &mut number,
            &mut sq,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // The names: the title over the subtitle, left-aligned in the panel.
        let pad = side / 8;
        panel.left += pad;
        panel.right -= pad / 2;
        let title_font = font(side * 24 / 100, FW_SEMIBOLD.0 as i32);
        SelectObject(hdc, title_font.into());
        let mut title_rect = RECT {
            top: rc.top + side * 22 / 100,
            bottom: rc.top + side * 55 / 100,
            ..panel
        };
        let mut title: Vec<u16> = label.title.encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut title,
            &mut title_rect,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        let sub_font = font(side * 15 / 100, FW_NORMAL.0 as i32);
        SelectObject(hdc, sub_font.into());
        SetTextColor(hdc, GREY);
        let mut sub_rect = RECT {
            top: rc.top + side * 58 / 100,
            bottom: rc.top + side * 80 / 100,
            ..panel
        };
        let mut sub: Vec<u16> = label.subtitle.encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut sub,
            &mut sub_rect,
            DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        SelectObject(hdc, old);
        for f in [big, title_font, sub_font] {
            let _ = DeleteObject(f.into());
        }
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
