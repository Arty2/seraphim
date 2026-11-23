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

/// The shortcut's file name in the user's Startup folder.
const STARTUP_LINK: &str = "Seraphim.lnk";

/// Settings → Start with Windows: creates or removes `Seraphim.lnk` in the user's Startup
/// folder (`shell:startup`), pointing at the running exe.
///
/// Per user, so it never needs administrator rights. Calling it at startup refreshes the
/// shortcut when the exe has moved. Both ways it also removes the `HKCU\…\Run\Seraphim`
/// value that earlier builds wrote, so Seraphim never starts twice. Failures are logged.
pub fn set_autostart(enabled: bool) {
    let result = startup_link().and_then(|link| {
        if enabled {
            write_startup_link(&link)
        } else {
            match std::fs::remove_file(&link) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(windows::core::Error::from(e))
                }
                _ => Ok(()),
            }
        }
    });
    if let Err(e) = result {
        tracing::warn!(enabled, error = %e, "Start with Windows: shortcut not updated");
    }
    remove_legacy_run_value();
}

/// The shortcut's path in the user's Startup folder (`FOLDERID_Startup`).
fn startup_link() -> windows::core::Result<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Startup, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: the known-folder id is a valid static GUID; no access token (current user).
    let raw = unsafe { SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DEFAULT, None) }?;
    // SAFETY: on success `raw` is a NUL-terminated UTF-16 string the shell allocated.
    let dir = unsafe { raw.to_hstring() }.to_os_string();
    // SAFETY: `raw` came from SHGetKnownFolderPath, which says to free it with CoTaskMemFree;
    // it isn't used after this.
    unsafe { CoTaskMemFree(Some(raw.0.cast_const().cast())) };
    Ok(std::path::PathBuf::from(dir).join(STARTUP_LINK))
}

/// Writes (or overwrites) the Startup shortcut to the running exe.
fn write_startup_link(link: &std::path::Path) -> windows::core::Result<()> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::Interface;

    let exe = std::env::current_exe()?;
    let dir = exe.parent().unwrap_or(&exe);
    // SAFETY: COM on the UI thread, where it's normally initialised already (then this
    // returns S_FALSE and changes nothing). The strings are HSTRINGs that outlive the
    // calls, and the shell link object is used only on this thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.SetPath(&HSTRING::from(exe.as_path()))?;
        shortcut.SetWorkingDirectory(&HSTRING::from(dir))?;
        shortcut.SetDescription(w!("Seraphim"))?;
        shortcut
            .cast::<IPersistFile>()?
            .Save(&HSTRING::from(link), true)
    }
}

/// Removes the `HKCU\…\Run\Seraphim` value earlier builds used for Start with Windows.
fn remove_legacy_run_value() {
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW};
    // SAFETY: plain registry call with valid static strings.
    let r = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            w!("Seraphim"),
        )
    };
    if r.is_err() && r != ERROR_FILE_NOT_FOUND {
        tracing::warn!(error = ?r, "Start with Windows: old Run value not removed");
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
