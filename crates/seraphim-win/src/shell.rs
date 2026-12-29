//! Window styling and shell calls: DWM corners, capture exclusion, topmost, message boxes,
//! opening links.

use windows::Win32::Foundation::{HWND, MAX_PATH, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMNCRP_USEWINDOWSTYLE, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT,
    DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetCursorPos, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, MB_ICONERROR,
    MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW, SW_SHOWNORMAL,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WS_CAPTION, WS_POPUP, WS_THICKFRAME, WindowFromPoint,
};
use windows::core::{HSTRING, w};

use crate::Hwnd;

pub(crate) fn hwnd(h: Hwnd) -> HWND {
    HWND(h.0 as *mut std::ffi::c_void)
}

/// Asks DWM for Windows 11 rounded corners on a borderless window.
pub fn round_corners(h: Hwnd) {
    set_dwm(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
}

/// Sets one of DWM's four-byte window attributes.
fn set_dwm(h: Hwnd, attribute: DWMWINDOWATTRIBUTE, value: u32) {
    // SAFETY: the pointer and size describe `value`, which outlives the call.
    let r = unsafe {
        DwmSetWindowAttribute(
            hwnd(h),
            attribute,
            (&raw const value).cast(),
            size_of_val(&value) as u32,
        )
    };
    if let Err(e) = r {
        tracing::warn!(attribute = attribute.0, error = %e, "DwmSetWindowAttribute failed");
    }
}

/// The styles DWM draws a border and shadow for.
const FRAME: u32 = WS_CAPTION.0 | WS_THICKFRAME.0;

/// A window style without a frame: a plain popup.
pub(crate) fn frameless(style: u32) -> u32 {
    (style & !FRAME) | WS_POPUP.0
}

/// Shows or hides the border and shadow Windows draws round the main window (the
/// widget's, only while it's hovered).
///
/// DWM draws them for a window with a caption or sizing-frame style, which winit sets
/// even on a borderless one, and for any window with rounded corners asked for, whatever
/// its style. Hiding takes off both; the subclass keeps the styles off
/// (`snap::set_frame_hidden`).
pub fn set_frame_shown(h: Hwnd, shown: bool) {
    // First: it filters the style set below, and answers for the frame's size.
    crate::snap::set_frame_hidden(!shown);
    // SAFETY: plain Win32 calls on a window handle owned by this process, on its UI thread.
    unsafe {
        let style = GetWindowLongPtrW(hwnd(h), GWL_STYLE) as u32;
        let want = if shown {
            (style & !WS_POPUP.0) | FRAME
        } else {
            frameless(style)
        };
        if want != style {
            SetWindowLongPtrW(hwnd(h), GWL_STYLE, want as i32 as isize);
        }
    }
    let (border, policy, corners) = if shown {
        (DWMWA_COLOR_DEFAULT, DWMNCRP_USEWINDOWSTYLE, DWMWCP_ROUND)
    } else {
        (DWMWA_COLOR_NONE, DWMNCRP_DISABLED, DWMWCP_DONOTROUND)
    };
    set_dwm(h, DWMWA_BORDER_COLOR, border);
    set_dwm(h, DWMWA_NCRENDERING_POLICY, policy.0 as u32);
    set_dwm(h, DWMWA_WINDOW_CORNER_PREFERENCE, corners.0 as u32);
    // The frame is worked out again, so the shadow comes or goes now rather than at the
    // next resize.
    // SAFETY: plain Win32 call; the flags leave the window's place, size and order alone.
    let r = unsafe {
        SetWindowPos(
            hwnd(h),
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    if let Err(e) = r {
        tracing::warn!(shown, error = %e, "the window's frame wasn't worked out again");
    }
}

/// Whether the window is the one under the pointer, its frame included.
pub fn under_pointer(h: Hwnd) -> bool {
    let mut p = POINT::default();
    // SAFETY: plain Win32 calls; `p` outlives the first, which writes it.
    unsafe { GetCursorPos(&raw mut p).is_ok() && WindowFromPoint(p) == hwnd(h) }
}

/// Hides the window from all screen capture, including Seraphim's own previews
/// (`WDA_EXCLUDEFROMCAPTURE`). Always on for every Seraphim window (PLAN.md §1).
pub fn exclude_from_capture(h: Hwnd) {
    // SAFETY: plain Win32 call on a window handle owned by this process.
    if let Err(e) = unsafe { SetWindowDisplayAffinity(hwnd(h), WDA_EXCLUDEFROMCAPTURE) } {
        tracing::warn!("SetWindowDisplayAffinity failed: {e}");
    }
}

/// Lets screenshots and screen recorders see the window, or hides it from all capture
/// (Settings → Application → Hide from screen captures).
pub fn set_capture_excluded(h: Hwnd, excluded: bool) {
    let affinity = if excluded {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    // SAFETY: plain Win32 call on a window handle owned by this process.
    if let Err(e) = unsafe { SetWindowDisplayAffinity(hwnd(h), affinity) } {
        tracing::warn!(excluded, error = %e, "SetWindowDisplayAffinity failed");
    }
}

/// Puts window `h` directly below window `above` in the z-order, without activating it:
/// Seraphim's overlays sit just under Seraphim, and never above other apps on their own.
pub fn place_below(h: Hwnd, above: Hwnd) {
    // SAFETY: plain Win32 call; NOMOVE | NOSIZE ignores the coordinates.
    let r = unsafe {
        SetWindowPos(
            hwnd(h),
            Some(hwnd(above)),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
    match r {
        Err(e) if is_dead_handle(&e) => {
            tracing::debug!("SetWindowPos(below) skipped: a window has closed");
        }
        Err(e) => tracing::warn!(error = %e, "SetWindowPos(below) failed"),
        Ok(()) => {}
    }
}

/// Whether a window call failed only because one of its windows has closed meanwhile.
///
/// Overlays close on their own threads (a fade ending, a screen leaving), so a restack
/// can name one that's just gone: nothing to put in order, so nothing to warn about.
fn is_dead_handle(e: &windows::core::Error) -> bool {
    e.code() == windows::Win32::Foundation::ERROR_INVALID_WINDOW_HANDLE.to_hresult()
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
    match r {
        Err(e) if is_dead_handle(&e) => {
            tracing::debug!(on, "SetWindowPos(topmost) skipped: the window has closed");
        }
        Err(e) => tracing::warn!(on, error = %e, "SetWindowPos(topmost) failed"),
        Ok(()) => {}
    }
}

/// Whether another app's visible window is above `h` in the z-order and overlaps it: a
/// window that was made topmost after it (Seraphim's own windows don't count).
pub fn covered_by_others(h: Hwnd) -> bool {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    /// Enough to reach past every window above it; a guard against a z-order that changes
    /// under the walk.
    const MOST: usize = 512;
    let me = hwnd(h);
    // SAFETY: plain queries on window handles; one that's gone just fails.
    unsafe {
        let mut mine = RECT::default();
        if GetWindowRect(me, &mut mine).is_err() {
            return false;
        }
        let ours = GetCurrentProcessId();
        let mut at = me;
        for _ in 0..MOST {
            let Ok(prev) = GetWindow(at, GW_HWNDPREV) else {
                return false;
            };
            if prev.is_invalid() {
                return false;
            }
            at = prev;
            if !IsWindowVisible(prev).as_bool() || IsIconic(prev).as_bool() {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(prev, Some(&mut pid));
            if pid == ours {
                continue;
            }
            let mut r = RECT::default();
            if GetWindowRect(prev, &mut r).is_ok()
                && r.left < mine.right
                && mine.left < r.right
                && r.top < mine.bottom
                && mine.top < r.bottom
            {
                return true;
            }
        }
        false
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

/// A message box that waits for nobody: on a thread of its own, above every window (a pinned
/// Seraphim's too), one at a time in the order they came.
pub fn tell(title: String, text: String) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let spawned = std::thread::Builder::new()
        .name("message".into())
        .spawn(move || {
            let _one = seraphim_core::locks::lock(&ONE);
            // SAFETY: both strings are valid, NUL-terminated HSTRINGs for the call's duration.
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(text),
                    &HSTRING::from(title),
                    MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
                )
            };
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "a message not shown");
    }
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
        // Not what: it can be a path under the user's folder.
        tracing::warn!(code = r.0 as isize, "opening a link, file or folder failed");
    }
}

/// Windows' own Explorer, by its full path: a bare name is looked for in the current
/// folder too, which a file dialog may have moved to one with an `explorer.exe` of its own.
fn explorer() -> Option<std::path::PathBuf> {
    let mut folder = [0u16; MAX_PATH as usize];
    // SAFETY: fills the buffer, whose length the binding passes.
    let len = unsafe { GetWindowsDirectoryW(Some(&mut folder)) } as usize;
    let folder = folder.get(..len).filter(|f| !f.is_empty())?;
    Some(std::path::PathBuf::from(String::from_utf16_lossy(folder)).join("explorer.exe"))
}

/// Opens Explorer at `path`'s folder with the file selected.
pub fn reveal(path: &std::path::Path) {
    let Some(explorer) = explorer() else {
        tracing::warn!("showing a file in Explorer failed: no Windows folder");
        return;
    };
    let args = format!("/select,\"{}\"", path.display());
    // SAFETY: valid NUL-terminated strings; a null directory is allowed.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(explorer.as_path()),
            &HSTRING::from(args),
            None,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value > 32 on success.
    if r.0 as isize <= 32 {
        tracing::warn!(code = r.0 as isize, "showing a file in Explorer failed");
    }
}

/// COM set up on this thread for as long as it lives (the UI thread is a single-threaded
/// apartment, as the shell objects here need).
///
/// Balances its own `CoInitializeEx` (including the `S_FALSE` it returns when the thread
/// is already set up) with `CoUninitialize` on drop, and does nothing on a thread already
/// in the multithreaded apartment.
struct ComApartment {
    /// Whether `CoInitializeEx` succeeded, so drop must call `CoUninitialize`.
    entered: bool,
    /// Not `Send`: CoUninitialize must run on the thread that called CoInitializeEx.
    _thread: std::marker::PhantomData<*const ()>,
}

impl ComApartment {
    /// Enters (or re-enters) the thread's single-threaded COM apartment.
    fn enter() -> Self {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: no reserved pointer; any result is fine, drop balances only a success.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            entered: hr.is_ok(),
            _thread: std::marker::PhantomData,
        }
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: balances the successful CoInitializeEx in `enter` on this same thread
            // (the type isn't Send); the COM objects made under it are already dropped.
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

/// The shortcut's file name in the user's Startup folder.
const STARTUP_LINK: &str = "Seraphim.lnk";

/// Settings → Start with Windows: creates or removes `Seraphim.lnk` in the user's Startup
/// folder (`shell:startup`), pointing at the running exe.
///
/// Per user, so it never needs administrator rights. Calling it at startup refreshes the
/// shortcut when the exe has moved. One shortcut per user: whichever copy of Seraphim last
/// changed the setting owns it, and switching it off removes it whichever exe it points
/// at. Once the shortcut is written (or when switching off) it also removes the
/// `HKCU\…\Run\Seraphim` value earlier builds wrote, so Seraphim never starts twice, and
/// a failed write leaves that value in place. Failures are logged.
///
/// The shell and file work runs on a background thread, so a slow Startup folder (a
/// roaming profile) never stalls the window; requests are applied in order, and a burst
/// only applies the last.
pub fn set_autostart(enabled: bool) {
    use std::sync::OnceLock;
    use std::sync::mpsc::{Sender, channel};
    static WORKER: OnceLock<Option<Sender<bool>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = channel::<bool>();
        std::thread::Builder::new()
            .name("autostart".into())
            .spawn(move || {
                while let Ok(mut enabled) = rx.recv() {
                    let mut taken = 1;
                    while let Ok(later) = rx.try_recv() {
                        enabled = later;
                        taken += 1;
                    }
                    apply_autostart(enabled);
                    let (count, done) = &AUTOSTART_QUEUED;
                    let mut n = count
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    *n = n.saturating_sub(taken);
                    done.notify_all();
                }
            })
            .inspect_err(|e| tracing::warn!(error = %e, "Start with Windows: no thread"))
            .ok()
            .map(|_| tx)
    });
    let queued = worker.as_ref().is_some_and(|tx| {
        let (count, _) = &AUTOSTART_QUEUED;
        let mut n = count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let sent = tx.send(enabled).is_ok();
        if sent {
            *n += 1;
        }
        sent
    });
    if !queued {
        // No thread: do it here rather than not at all.
        apply_autostart(enabled);
    }
}

/// Requests [`set_autostart`] hasn't finished yet, and a signal when that count drops.
static AUTOSTART_QUEUED: (std::sync::Mutex<usize>, std::sync::Condvar) =
    (std::sync::Mutex::new(0), std::sync::Condvar::new());

/// Waits up to `timeout` for [`set_autostart`]'s requests to finish; call before exiting,
/// so a change made just before quitting isn't lost with the process.
pub fn finish_autostart(timeout: std::time::Duration) {
    let (count, done) = &AUTOSTART_QUEUED;
    let n = count
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (n, wait) = done
        .wait_timeout_while(n, timeout, |n| *n > 0)
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if wait.timed_out() {
        tracing::warn!(pending = *n, "Start with Windows: not finished at exit");
    }
}

/// [`set_autostart`]'s work, on the calling thread.
fn apply_autostart(enabled: bool) {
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
}

/// The shortcut's path in the user's Startup folder (`FOLDERID_Startup`), creating the
/// folder if the user has none.
fn startup_link() -> windows::core::Result<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Startup, KF_FLAG_CREATE, SHGetKnownFolderPath};
    // SAFETY: the known-folder id is a valid static GUID; no access token (current user).
    let raw = unsafe { SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_CREATE, None) }?;
    // SAFETY: on success `raw` is a NUL-terminated UTF-16 string the shell allocated.
    let dir = unsafe { raw.to_hstring() }.to_os_string();
    // SAFETY: `raw` came from SHGetKnownFolderPath, which says to free it with CoTaskMemFree;
    // it isn't used after this.
    unsafe { CoTaskMemFree(Some(raw.0.cast_const().cast())) };
    Ok(std::path::PathBuf::from(dir).join(STARTUP_LINK))
}

/// Writes (or overwrites) the Startup shortcut to the running exe.
fn write_startup_link(link: &std::path::Path) -> windows::core::Result<()> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::Interface;

    let exe = std::env::current_exe()?;
    let dir = exe.parent().unwrap_or(&exe);
    // Declared first, so it outlives the COM objects below.
    let _com = ComApartment::enter();
    // SAFETY: COM is set up on this thread (`_com`). The strings are HSTRINGs that outlive
    // the calls, and the shell link object is used only on this thread.
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.SetPath(&HSTRING::from(exe.as_path()))?;
        // Started with Windows, it waits in the tray.
        shortcut.SetArguments(w!("--tray"))?;
        shortcut.SetWorkingDirectory(&HSTRING::from(dir))?;
        shortcut.SetDescription(w!("Seraphim"))?;
        shortcut
            .cast::<IPersistFile>()?
            .Save(&HSTRING::from(link), true)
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
    let mut p = POINT::default();
    // SAFETY: out-pointer to a POINT.
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

/// The top-level window over desktop pixel `x`, `y`, topmost first: click-through
/// windows (blackouts, mask bars, Find My Mouse's arrow) are passed over, as Windows
/// does. `None` over no window.
///
/// Read from the windows' z-order and places only, never by hit-testing: that sends a
/// message to the window's thread (an output window's, busy drawing its next frame, or
/// another app's, maybe hung) and would keep the caller waiting.
pub fn window_at(x: i32, y: i32) -> Option<Hwnd> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
    let mut found = Found { x, y, hwnd: None };
    // SAFETY: the callback only runs during this call, with `found` alive.
    let _ = unsafe { EnumWindows(Some(first_at), LPARAM(&raw mut found as isize)) };
    found.hwnd
}

/// [`window_at`]'s point and the window found there.
struct Found {
    x: i32,
    y: i32,
    hwnd: Option<Hwnd>,
}

/// Stops at the first shown, solid window whose place holds the point.
extern "system" fn first_at(
    h: HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, WS_EX_LAYERED,
        WS_EX_TRANSPARENT,
    };
    // SAFETY: lparam is the `Found` passed by `window_at`, alive for the enumeration.
    let found = unsafe { &mut *(lparam.0 as *mut Found) };
    // SAFETY: plain queries on a window handle from EnumWindows; out-pointers to locals.
    let hit = unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return windows::core::BOOL(1);
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let click_through = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        if ex & click_through == click_through {
            return windows::core::BOOL(1);
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        if cloaked != 0 {
            return windows::core::BOOL(1);
        }
        // Its visible frame (without the invisible resize borders round it), else its
        // window rectangle.
        let r = frame_bounds(Hwnd(h.0 as isize))
            .map(|b| RECT {
                left: b.x,
                top: b.y,
                right: b.right(),
                bottom: b.bottom(),
            })
            .or_else(|| {
                let mut r = RECT::default();
                GetWindowRect(h, &mut r).is_ok().then_some(r)
            });
        r.is_some_and(|r| {
            (r.left..r.right).contains(&found.x) && (r.top..r.bottom).contains(&found.y)
        })
    };
    if hit {
        found.hwnd = Some(Hwnd(h.0 as isize));
        return windows::core::BOOL(0);
    }
    windows::core::BOOL(1)
}

/// Shows or removes the window's taskbar button (widget mode has none; the tray icon
/// stays).
pub fn set_taskbar_button(h: Hwnd, shown: bool) {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    let hwnd = HWND(h.0 as *mut std::ffi::c_void);
    // Declared first, so it outlives the COM objects below.
    let _com = ComApartment::enter();
    // SAFETY: COM is set up on this thread (`_com`); the window is ours.
    unsafe {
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

/// The window in the foreground (the one the user works in), if any.
pub fn foreground() -> Option<Hwnd> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    // SAFETY: plain Win32 call without arguments.
    let h = unsafe { GetForegroundWindow() };
    (!h.0.is_null()).then_some(Hwnd(h.0 as isize))
}

/// Brings one of Seraphim's own windows (a file dialog) forward and keeps it above every
/// other window, a pinned Seraphim included, until it closes.
pub fn bring_forward(h: Hwnd) {
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    set_topmost(h, true);
    // SAFETY: plain Win32 call; refused harmlessly when Seraphim isn't in front.
    let _ = unsafe { SetForegroundWindow(hwnd(h)) };
}

/// Seraphim's own top-level window with this exact title.
pub fn own_window(title: &str) -> Option<Hwnd> {
    own_windows(title).into_iter().next()
}

/// Seraphim's own top-level windows with this exact title. Another app's never counts, nor
/// hides Seraphim's: Windows' own Settings has the title Seraphim's has.
pub fn own_windows(title: &str) -> Vec<Hwnd> {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
    /// Looked through at most: windows come and go meanwhile.
    const MOST: usize = 64;
    let title = HSTRING::from(title);
    let mut found = Vec::new();
    let mut last = None;
    for _ in 0..MOST {
        // SAFETY: plain Win32 call; the title outlives it, and a window that's gone meanwhile
        // only ends the search.
        let Ok(h) = (unsafe { FindWindowExW(None, last, None, &title) }) else {
            break;
        };
        let mut pid = 0u32;
        // SAFETY: plain Win32 calls; `pid` is valid for them.
        let own = unsafe {
            GetWindowThreadProcessId(h, Some(&mut pid));
            pid == GetCurrentProcessId()
        };
        if own {
            found.push(Hwnd(h.0 as isize));
        }
        last = Some(h);
    }
    found
}
