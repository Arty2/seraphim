//! Window styling and shell calls: DWM corners, capture exclusion, topmost, message boxes,
//! opening links.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_NOTOPMOST, HWND_TOPMOST, MB_ICONERROR, MB_OK, MessageBoxW, SW_SHOWNORMAL, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetWindowDisplayAffinity, SetWindowPos, WDA_EXCLUDEFROMCAPTURE,
};
use windows::core::{HSTRING, w};

use crate::Hwnd;

pub(crate) fn hwnd(h: Hwnd) -> HWND {
    HWND(h.0 as *mut _)
}

/// Asks DWM for Windows 11 rounded corners on a borderless window.
pub fn round_corners(h: Hwnd) {
    let pref = DWMWCP_ROUND;
    // SAFETY: the attribute pointer and size describe `pref`, which outlives the call.
    let r = unsafe {
        DwmSetWindowAttribute(
            hwnd(h),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const pref).cast(),
            size_of_val(&pref) as u32,
        )
    };
    if let Err(e) = r {
        tracing::warn!("DwmSetWindowAttribute(corner preference) failed: {e}");
    }
}

/// Hides the window from all screen capture, including Seraphim's own previews
/// (`WDA_EXCLUDEFROMCAPTURE`). Always on for every Seraphim window (PLAN.md §1).
pub fn exclude_from_capture(h: Hwnd) {
    // SAFETY: plain Win32 call on a window handle owned by this process.
    if let Err(e) = unsafe { SetWindowDisplayAffinity(hwnd(h), WDA_EXCLUDEFROMCAPTURE) } {
        tracing::warn!("SetWindowDisplayAffinity failed: {e}");
    }
}

/// Pins the window above normal windows, or unpins it.
pub fn set_topmost(h: Hwnd, on: bool) {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: plain Win32 call; NOMOVE | NOSIZE ignores the coordinates.
    let r = unsafe {
        SetWindowPos(
            hwnd(h),
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
    if let Err(e) = r {
        tracing::warn!("SetWindowPos(topmost={on}) failed: {e}");
    }
}

/// Whether a window placed here would have its title strip (top 50 px) on a connected
/// monitor. Checked before restoring a remembered position, so the window never opens
/// off-screen after a monitor is unplugged.
pub fn is_on_screen(x: i32, y: i32, width: u32) -> bool {
    let w = i32::try_from(width).unwrap_or(i32::MAX);
    let rect = RECT {
        left: x,
        top: y,
        right: x.saturating_add(w),
        bottom: y.saturating_add(50),
    };
    // SAFETY: `rect` is a valid RECT for the duration of the call.
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    !monitor.is_invalid()
}

/// A blocking error message, for problems found before the UI exists.
pub fn error_box(title: &str, text: &str) {
    // SAFETY: both strings are valid, NUL-terminated HSTRINGs for the call's duration.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | MB_ICONERROR,
        )
    };
}

/// Opens a URL or file in its default app (`ShellExecuteW`). Seraphim itself never makes
/// network requests; this hands the link to the user's browser.
pub fn open(target: &str) {
    // SAFETY: valid NUL-terminated strings; null parameters and directory are allowed.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value > 32 on success.
    if r.0 as isize <= 32 {
        tracing::warn!("ShellExecuteW({target}) failed with code {}", r.0 as isize);
    }
}
