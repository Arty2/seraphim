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
    HWND(h.0 as *mut std::ffi::c_void)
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
/// monitor.
///
/// Checked before restoring a remembered position, so the window never opens off-screen
/// after a monitor is unplugged.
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

/// Opens a URL or file in its default app (`ShellExecuteW`): links go to the user's
/// browser.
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

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Seraphim";

/// Settings → Start with Windows: writes or removes `HKCU\…\Run\Seraphim`, pointing at the
/// running exe (so calling it at startup refreshes a moved exe's path).
pub fn set_autostart(enabled: bool) {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };

    let key = HSTRING::from(RUN_KEY);
    let name = HSTRING::from(RUN_VALUE);
    let r = if enabled {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let command: Vec<u16> = format!("\"{}\"", exe.display())
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: `command` is a NUL-terminated UTF-16 buffer of the given byte length.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &key,
                &name,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                (command.len() * 2) as u32,
            )
        }
    } else {
        // SAFETY: plain registry call with valid strings.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            r => r,
        }
    };
    if r.is_err() {
        tracing::warn!("set_autostart({enabled}) failed: {r:?}");
    }
}

/// The window's visible bounds in desktop pixels (`DWMWA_EXTENDED_FRAME_BOUNDS`, without
/// the invisible resize borders). Previews draw Seraphim's outline here.
pub fn frame_bounds(h: Hwnd) -> Option<seraphim_core::model::IRect> {
    use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    let mut r = RECT::default();
    // SAFETY: out-pointer to a RECT of the size passed.
    unsafe {
        DwmGetWindowAttribute(
            hwnd(h),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    Some(seraphim_core::model::IRect::new(
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
    ))
}

/// Makes this process per-monitor (v2) DPI aware.
///
/// As `seraphim.exe` is through its manifest, so display rectangles and scale factors
/// read in physical pixels. For `seraphim-cli`, which has no manifest; call it first,
/// before reading any display.
pub fn set_per_monitor_dpi_aware() {
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    // SAFETY: a process-wide setting with a system-defined context; failing (already
    // set) leaves the current awareness, which is fine.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// The mouse pointer's position in desktop pixels.
pub fn cursor_pos() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT::default();
    // SAFETY: out-pointer to a POINT.
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

/// Shows or removes the window's taskbar button (widget mode has none; the tray icon
/// stays).
pub fn set_taskbar_button(h: Hwnd, shown: bool) {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    let hwnd = HWND(h.0 as *mut std::ffi::c_void);
    // SAFETY: COM on the UI thread, where it's normally initialised already (then this
    // returns S_FALSE and changes nothing); the window is ours.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let list: windows::core::Result<ITaskbarList> =
            CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER);
        let result = list.and_then(|l| {
            l.HrInit()?;
            if shown {
                l.AddTab(hwnd)
            } else {
                l.DeleteTab(hwnd)
            }
        });
        if let Err(e) = result {
            tracing::warn!(
                "taskbar button {}: {e}",
                if shown { "add" } else { "remove" }
            );
        }
    }
}
