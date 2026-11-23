//! Other apps' windows for Interactive mode (PLAN.md §5 "Interactive"): the visible
//! top-level windows in z-order, and focus, move and maximize/restore on them.
//!
//! Skipped: invisible, minimized, cloaked (other virtual desktops, suspended UWP),
//! tool windows, the desktop, and Seraphim's own windows (including its overlays).

use seraphim_core::model::IRect;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Security::TOKEN_QUERY;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, SW_MAXIMIZE, SW_RESTORE,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
    WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

/// One window, as Interactive mode sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopWindow {
    pub hwnd: isize,
    pub title: String,
    /// Visible bounds in desktop pixels (without invisible resize borders).
    pub rect: IRect,
    pub maximized: bool,
    /// Probably runs as administrator: Seraphim can't move or focus it.
    pub elevated: bool,
}

/// Visible top-level windows, topmost first.
pub fn top_windows() -> Vec<TopWindow> {
    let mut out: Vec<TopWindow> = Vec::new();
    // SAFETY: the callback only runs during this call, with `out` alive.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut out as isize)) };
    out
}

extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the `Vec` passed by `top_windows`, alive for the enumeration.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<TopWindow>) };
    if let Some(w) = describe(hwnd) {
        out.push(w);
    }
    BOOL(1)
}

fn describe(hwnd: HWND) -> Option<TopWindow> {
    // SAFETY: plain queries on a window handle from EnumWindows.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        if cloaked != 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return None;
        }
        let mut title = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut title) as usize;
        let title = String::from_utf16_lossy(&title[..n]);
        if title.trim().is_empty() {
            return None;
        }
        let mut r = RECT::default();
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        let rect = IRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
        if rect.w <= 1 || rect.h <= 1 {
            return None;
        }
        Some(TopWindow {
            hwnd: hwnd.0 as isize,
            title,
            rect,
            maximized: IsZoomed(hwnd).as_bool(),
            elevated: elevated(pid),
        })
    }
}

/// A process whose token a normal process can't open is (almost always) elevated.
fn elevated(pid: u32) -> bool {
    // SAFETY: handles are closed before returning.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true;
        };
        let mut token = HANDLE::default();
        let ok = OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok();
        if ok {
            let _ = CloseHandle(token);
        }
        let _ = CloseHandle(process);
        !ok
    }
}

fn h(hwnd: isize) -> HWND {
    HWND(hwnd as *mut std::ffi::c_void)
}

/// Click: brings the window to the front (allowed: Seraphim had the last input).
pub fn focus(hwnd: isize) {
    // SAFETY: plain calls on a window handle; failures are harmless.
    unsafe {
        if IsIconic(h(hwnd)).as_bool() {
            let _ = ShowWindow(h(hwnd), SW_RESTORE);
        }
        if !SetForegroundWindow(h(hwnd)).as_bool() {
            tracing::warn!("couldn't focus a window (it may need administrator rights)");
        }
    }
}

/// Runs `f` on a short-lived thread of its own: changing another app's window waits for
/// that app, and a hung one mustn't freeze Seraphim.
fn off_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
        tracing::warn!(error = %e, "couldn't start changing a window");
    }
}

/// Double-click: maximize, or restore if maximized. Returns at once (see [`move_all`]).
pub fn toggle_maximize(hwnd: isize) {
    off_thread("maximize-window", move || toggle_maximize_now(hwnd));
}

fn toggle_maximize_now(hwnd: isize) {
    // SAFETY: as in `focus`.
    unsafe {
        let cmd = if IsZoomed(h(hwnd)).as_bool() {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        };
        let _ = ShowWindow(h(hwnd), cmd);
    }
}

/// Drag: moves the window by (dx, dy) desktop pixels; returns at once (see [`move_all`]).
///
/// A maximized window is restored, moved so its restored frame keeps the same offset from
/// the pointer's new monitor, and maximized again there.
pub fn move_by(hwnd: isize, dx: i32, dy: i32) {
    off_thread("move-window", move || move_by_now(hwnd, dx, dy));
}

fn move_by_now(hwnd: isize, dx: i32, dy: i32) {
    // SAFETY: as in `focus`.
    unsafe {
        let was_max = IsZoomed(h(hwnd)).as_bool();
        if was_max {
            let _ = ShowWindow(h(hwnd), SW_RESTORE);
        }
        let mut r = RECT::default();
        if GetWindowRect(h(hwnd), &mut r).is_err() {
            return;
        }
        let moved = SetWindowPos(
            h(hwnd),
            None,
            r.left + dx,
            r.top + dy,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if let Err(e) = moved {
            tracing::warn!("couldn't move a window: {e} (it may need administrator rights)");
        }
        if was_max {
            let _ = ShowWindow(h(hwnd), SW_MAXIMIZE);
        }
    }
}

/// Moves windows to their rectangles (see [`move_to`]) on a thread of its own: moving
/// another app's window waits for that app, and a hung one mustn't freeze Seraphim.
pub fn move_all(moves: Vec<(isize, IRect)>) {
    if moves.is_empty() {
        return;
    }
    off_thread("move-windows", move || {
        for (hwnd, rect) in moves {
            move_to(hwnd, rect);
        }
    });
}

/// Sends the window to `rect` (its visible bounds, desktop px), sized to fit: restored
/// first if maximized, and maximized again where it lands.
///
/// It's moved first and sized after: arriving on a monitor at another scale, the app
/// resizes itself for the new DPI, and a size set before that would be scaled twice.
pub fn move_to(hwnd: isize, rect: IRect) {
    // SAFETY: as in `focus`; the out-pointers are valid for the calls.
    unsafe {
        let was_max = IsZoomed(h(hwnd)).as_bool();
        if was_max {
            let _ = ShowWindow(h(hwnd), SW_RESTORE);
        }
        let Some(border) = borders(hwnd) else {
            if was_max {
                let _ = ShowWindow(h(hwnd), SW_MAXIMIZE);
            }
            return;
        };
        let moved = SetWindowPos(
            h(hwnd),
            None,
            rect.x - border.0,
            rect.y - border.1,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if let Err(e) = moved {
            tracing::warn!(error = %e, "couldn't move a window (it may need administrator rights)");
            if was_max {
                let _ = ShowWindow(h(hwnd), SW_MAXIMIZE);
            }
            return;
        }
        // The borders scale with the DPI too: measure them again where it is now.
        let border = borders(hwnd).unwrap_or(border);
        let _ = SetWindowPos(
            h(hwnd),
            None,
            rect.x - border.0,
            rect.y - border.1,
            rect.w + border.0 + border.2,
            rect.h + border.1 + border.3,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if was_max {
            let _ = ShowWindow(h(hwnd), SW_MAXIMIZE);
        }
    }
}

/// The invisible resize borders (left, top, right, bottom) around a window's visible
/// (DWM) bounds: SetWindowPos takes the outer rect, which includes them.
fn borders(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let mut outer = RECT::default();
    let mut visible = RECT::default();
    // SAFETY: plain queries; the out-pointers are valid for the calls.
    unsafe {
        GetWindowRect(h(hwnd), &mut outer).ok()?;
        Some(
            DwmGetWindowAttribute(
                h(hwnd),
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut visible).cast(),
                size_of::<RECT>() as u32,
            )
            .map(|()| {
                (
                    visible.left - outer.left,
                    visible.top - outer.top,
                    outer.right - visible.right,
                    outer.bottom - visible.bottom,
                )
            })
            .unwrap_or((0, 0, 0, 0)),
        )
    }
}
