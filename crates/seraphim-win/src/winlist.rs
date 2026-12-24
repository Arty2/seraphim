//! Other apps' windows for Interactive mode (PLAN.md §5 "Interactive"): the visible
//! top-level windows in z-order, and focus, move and maximize/restore on them.
//!
//! Skipped: invisible, minimized, cloaked (other virtual desktops, suspended UWP),
//! tool windows, the desktop, and Seraphim's own windows (including its overlays).

use seraphim_core::leaving::{Move, Placed};
use seraphim_core::model::IRect;
use seraphim_core::shortcut::{Key, Shortcut};
use seraphim_core::winactions::Preferred;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Security::TOKEN_QUERY;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW,
    GetWindowPlacement, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, HWND_BOTTOM,
    HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, IsHungAppWindow, IsIconic, IsWindowVisible, IsZoomed,
    PostMessageW, SC_CLOSE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos,
    ShowWindow, WINDOWPLACEMENT, WM_SYSCOMMAND, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};
use windows::core::{BOOL, PWSTR};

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
    /// Its program's file name, in lower case (`powerpnt.exe`); empty when Windows won't
    /// say. Personal enough to keep out of logs and Debug.
    pub exe: String,
    /// Always on top of other windows ([`WindowCommand::OnTop`]).
    pub topmost: bool,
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

/// Every window as a person knows them (those of [`top_windows`], and the minimized
/// ones), and how it stands. Lighter than those: it's asked for every other second.
pub fn placed_windows() -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::new();
    // SAFETY: the callback only runs during this call, with `out` alive.
    let _ = unsafe { EnumWindows(Some(collect_placed), LPARAM(&raw mut out as isize)) };
    out
}

extern "system" fn collect_placed(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the `Vec` passed by `placed_windows`, alive for the enumeration.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<Placed>) };
    if persons(hwnd).is_some()
        && let Some(p) = placed(hwnd)
    {
        out.push(p);
    }
    BOOL(1)
}

fn placed(hwnd: HWND) -> Option<Placed> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries on a window handle; the out-pointer is valid for the call.
    let (minimized, maximized) = unsafe {
        GetWindowPlacement(hwnd, &mut placement).ok()?;
        (IsIconic(hwnd).as_bool(), IsZoomed(hwnd).as_bool())
    };
    let r = placement.rcNormalPosition;
    let normal = IRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
    let rect = if minimized { normal } else { bounds(hwnd)? };
    Some(Placed {
        hwnd: hwnd.0 as isize,
        rect,
        normal: if maximized { normal } else { rect },
        maximized,
        minimized,
    })
}

/// Restores, moves and maximizes windows as `moves` say, one after the other; none comes
/// to the front, and the keyboard stays where it was.
///
/// It waits for their apps, but for one that hangs, whose window stays: the others would
/// wait with it.
pub fn carry_out(moves: &[Move]) {
    // SAFETY: plain calls on window handles; failures are logged or harmless.
    unsafe {
        let foreground = GetForegroundWindow();
        for m in moves {
            let w = h(m.hwnd);
            if IsHungAppWindow(w).as_bool() {
                tracing::warn!("a window not moved: its app doesn't respond");
                continue;
            }
            if IsIconic(w).as_bool() || IsZoomed(w).as_bool() {
                let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            }
            // Twice: on a display of another scale the app sizes itself first.
            for _ in 0..2 {
                // A maximized one's place has them already: added again, it would grow by
                // them each time its display goes.
                let b = if m.maximized {
                    (0, 0, 0, 0)
                } else if let Some(b) = borders(m.hwnd) {
                    b
                } else {
                    break;
                };
                let r = m.rect;
                let done = SetWindowPos(
                    w,
                    None,
                    r.x - b.0,
                    r.y - b.1,
                    r.w + b.0 + b.2,
                    r.h + b.1 + b.3,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                if let Err(e) = done {
                    tracing::warn!(error = %e, "couldn't move a window (it may need administrator rights)");
                    break;
                }
            }
            if m.maximized {
                let _ = ShowWindow(w, SW_MAXIMIZE);
            }
        }
        if !foreground.is_invalid() && GetForegroundWindow() != foreground {
            let _ = SetForegroundWindow(foreground);
        }
    }
}

/// A window's visible bounds; `None` for one that has none to speak of.
fn bounds(hwnd: HWND) -> Option<IRect> {
    let mut r = RECT::default();
    // SAFETY: a plain query on a window handle; the pointer and size describe `r`.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?
    };
    let rect = IRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
    (rect.w > 1 && rect.h > 1).then_some(rect)
}

fn describe(hwnd: HWND) -> Option<TopWindow> {
    // SAFETY: a plain query on a window handle.
    if unsafe { IsIconic(hwnd).as_bool() } {
        return None;
    }
    let Persons { title, pid, ex } = persons(hwnd)?;
    let rect = bounds(hwnd)?;
    Some(TopWindow {
        hwnd: hwnd.0 as isize,
        title,
        rect,
        // SAFETY: a plain query on a window handle.
        maximized: unsafe { IsZoomed(hwnd).as_bool() },
        elevated: elevated(pid),
        exe: exe_name(pid).unwrap_or_default(),
        topmost: ex & WS_EX_TOPMOST.0 != 0,
    })
}

/// What tells a window a person opened from the rest.
struct Persons {
    title: String,
    pid: u32,
    /// Its extended style.
    ex: u32,
}

/// `None` for one no person would name: hidden, a tool's, the desktop's, or Seraphim's.
fn persons(hwnd: HWND) -> Option<Persons> {
    // SAFETY: plain queries on a window handle from EnumWindows.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 {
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
        Some(Persons { title, pid, ex })
    }
}

/// Minimized top-level windows, with where each was before (its restored place), for the
/// Windows menu's Restore All.
pub fn minimized_windows() -> Vec<TopWindow> {
    let mut out: Vec<isize> = Vec::new();
    // SAFETY: the callback only runs during this call, with `out` alive.
    let _ = unsafe { EnumWindows(Some(collect_minimized), LPARAM(&raw mut out as isize)) };
    out.into_iter()
        .filter_map(|hwnd| {
            let w = h(hwnd);
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            // SAFETY: plain query; the out-pointer is valid for the call.
            unsafe { GetWindowPlacement(w, &mut placement) }.ok()?;
            let r = placement.rcNormalPosition;
            let mut pid = 0u32;
            // SAFETY: plain query.
            unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
            Some(TopWindow {
                hwnd,
                title: String::new(),
                rect: IRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top),
                maximized: false,
                elevated: elevated(pid),
                exe: String::new(),
                topmost: false,
            })
        })
        .collect()
}

extern "system" fn collect_minimized(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the `Vec` passed by `minimized_windows`, alive for the enumeration.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
    // SAFETY: plain queries on a window handle from EnumWindows.
    let keep = unsafe {
        IsIconic(hwnd).as_bool()
            && IsWindowVisible(hwnd).as_bool()
            && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
            && {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                pid != GetCurrentProcessId()
            }
    };
    if keep {
        out.push(hwnd.0 as isize);
    }
    BOOL(1)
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

/// The file name of process `pid`'s program, in lower case.
fn exe_name(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed before returning; the buffer outlives the call.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(process);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_ascii_lowercase)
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
        // In front too, should Windows only flash its taskbar button.
        let _ = BringWindowToTop(h(hwnd));
    }
}

/// Moves the mouse pointer to `(x, y)` on the desktop (Interactive mode's click on a
/// preview). Failures are logged and otherwise harmless.
pub fn move_pointer(x: i32, y: i32) {
    use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;
    // SAFETY: a plain call with two integers.
    if let Err(e) = unsafe { SetCursorPos(x, y) } {
        tracing::warn!(error = %e, "couldn't move the pointer");
    }
}

/// Whether a window stays above the normal ones.
fn topmost(hwnd: isize) -> bool {
    // SAFETY: a plain query on a window handle.
    unsafe { GetWindowLongW(h(hwnd), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// After putting a window just below another: below a topmost one (Seraphim pinned or over
/// its overlays, the taskbar) Windows makes it topmost too, so back to the normal band
/// unless it `was_topmost`.
fn leave_topmost(hwnd: isize, was_topmost: bool) {
    if was_topmost || !topmost(hwnd) {
        return;
    }
    // SAFETY: a plain call on a window handle; failures are harmless.
    let _ = unsafe {
        SetWindowPos(
            h(hwnd),
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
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
    use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDPREV, GetWindow};
    let w = h(hwnd);
    // SAFETY: as in `focus`.
    unsafe {
        // Maximizing or restoring brings a window to the front; this one goes back where
        // it was in the stack, and the window that had the keyboard keeps it (Seraphim,
        // whose preview was double-clicked).
        let above = GetWindow(w, GW_HWNDPREV).ok();
        let foreground = GetForegroundWindow();
        let was_topmost = topmost(hwnd);
        let cmd = if IsZoomed(w).as_bool() {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        };
        let _ = ShowWindow(w, cmd);
        if let Some(above) = above {
            let _ = SetWindowPos(
                w,
                Some(above),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            leave_topmost(hwnd, was_topmost);
        }
        if foreground != w && !foreground.is_invalid() {
            let _ = SetForegroundWindow(foreground);
        }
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

/// Moves windows to their rectangles (see [`move_to`]) on a thread of its own.
///
/// Moving another app's window waits for that app, and a hung one mustn't freeze
/// Seraphim. `forward`: they're going to another monitor, so each is brought to the front
/// and focused there. `then`: run on each once it's there (a keystroke waits for the
/// move).
pub fn move_all(moves: Vec<(isize, IRect)>, forward: bool, then: Option<WindowCommand>) {
    if moves.is_empty() {
        return;
    }
    off_thread("move-windows", move || {
        for (hwnd, rect) in moves {
            move_to(hwnd, rect, forward);
            if let Some(cmd) = then {
                run_now(hwnd, cmd);
            }
        }
    });
}

/// Sends a window to `rect` on the monitor Seraphim's window `me` is on.
///
/// It never hides Seraphim by accident: it goes just behind Seraphim; or, with Seraphim
/// maximized there (nothing would show behind it), in front but restored, not maximized.
/// `then` runs once it's there, as in [`move_all`]. On a thread of its own.
pub fn send_beside(
    hwnd: isize,
    rect: IRect,
    me: isize,
    me_maximized: bool,
    then: Option<WindowCommand>,
) {
    off_thread("move-window", move || {
        let was_topmost = topmost(hwnd);
        move_to(hwnd, rect, me_maximized);
        if let Some(cmd) = then {
            run_now(hwnd, cmd);
        }
        // SAFETY: plain calls on window handles; failures are harmless.
        unsafe {
            if me_maximized {
                if IsZoomed(h(hwnd)).as_bool() {
                    let _ = ShowWindow(h(hwnd), SW_RESTORE);
                }
            } else {
                let _ = SetWindowPos(
                    h(hwnd),
                    Some(h(me)),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                leave_topmost(hwnd, was_topmost);
            }
        }
    });
}

/// Sends the window to `rect` (its visible bounds, desktop px): restored first if
/// maximized, and maximized again where it lands.
///
/// Its size is left to Windows (an app arriving on a monitor at another scale resizes
/// itself for the new DPI), unless `rect` is smaller than the window: then, once moved,
/// it's sized down to fit. `forward`: brought to the front and focused.
pub fn move_to(hwnd: isize, rect: IRect, forward: bool) {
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
        let before = visible_size(hwnd);
        let order = if forward {
            SWP_NOACTIVATE
        } else {
            SWP_NOZORDER | SWP_NOACTIVATE
        };
        let moved = SetWindowPos(
            h(hwnd),
            forward.then_some(HWND_TOP),
            rect.x - border.0,
            rect.y - border.1,
            0,
            0,
            SWP_NOSIZE | order,
        );
        if let Err(e) = moved {
            tracing::warn!(error = %e, "couldn't move a window (it may need administrator rights)");
            if was_max {
                let _ = ShowWindow(h(hwnd), SW_MAXIMIZE);
            }
            return;
        }
        let shrink = before.is_some_and(|(w, hgt)| rect.w < w || rect.h < hgt);
        if shrink {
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
        }
        // Arriving on a monitor at a larger scale, the app may have grown past it: kept
        // within that monitor's work area.
        fit_to_monitor(hwnd);
        if was_max {
            let _ = ShowWindow(h(hwnd), SW_MAXIMIZE);
        }
        if forward {
            let _ = SetForegroundWindow(h(hwnd));
        }
    }
}

/// Sets the window to exactly `rect` (its visible bounds, desktop px) and brings it front.
///
/// Restored first if maximized: "maximize" across two joined monitors, which Windows' own
/// maximize can't do. On a thread of its own, as [`move_all`].
pub fn place(hwnd: isize, rect: IRect) {
    off_thread("place-window", move || {
        // SAFETY: plain calls on a window handle; failures are logged or harmless.
        unsafe {
            if IsZoomed(h(hwnd)).as_bool() || IsIconic(h(hwnd)).as_bool() {
                let _ = ShowWindow(h(hwnd), SW_RESTORE);
            }
            let Some(b) = borders(hwnd) else {
                return;
            };
            let placed = SetWindowPos(
                h(hwnd),
                Some(HWND_TOP),
                rect.x - b.0,
                rect.y - b.1,
                rect.w + b.0 + b.2,
                rect.h + b.1 + b.3,
                SWP_NOACTIVATE,
            );
            if let Err(e) = placed {
                tracing::warn!(error = %e, "couldn't place a window (it may need administrator rights)");
                return;
            }
            let _ = SetForegroundWindow(h(hwnd));
        }
    });
}

/// The work area (the screen less the taskbar) of the monitor showing most of `rect`.
pub fn work_area(rect: IRect) -> Option<IRect> {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect,
    };
    let r = RECT {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries; the pointers are valid for the calls.
    unsafe {
        let mon = MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
        if mon.is_invalid() || !GetMonitorInfoW(mon, &mut info).as_bool() {
            return None;
        }
    }
    let w = info.rcWork;
    Some(IRect::new(
        w.left,
        w.top,
        w.right - w.left,
        w.bottom - w.top,
    ))
}

/// Shrinks and moves the window, if need be, to lie within its monitor's work area.
fn fit_to_monitor(hwnd: isize) {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    let mut r = RECT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries; the out-pointers are valid for the calls.
    unsafe {
        if DwmGetWindowAttribute(
            h(hwnd),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            return;
        }
        let mon = MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(mon, &mut info).as_bool() {
            return;
        }
    }
    let work = info.rcWork;
    let (ww, wh) = (work.right - work.left, work.bottom - work.top);
    let (w, hgt) = ((r.right - r.left).min(ww), (r.bottom - r.top).min(wh));
    let x = r.left.clamp(work.left, work.right - w);
    let y = r.top.clamp(work.top, work.bottom - hgt);
    if (x, y, w, hgt) == (r.left, r.top, r.right - r.left, r.bottom - r.top) {
        return;
    }
    let Some(border) = borders(hwnd) else {
        return;
    };
    // SAFETY: plain call on the window.
    let _ = unsafe {
        SetWindowPos(
            h(hwnd),
            None,
            x - border.0,
            y - border.1,
            w + border.0 + border.2,
            hgt + border.1 + border.3,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

/// The window's visible width and height, desktop px.
fn visible_size(hwnd: isize) -> Option<(i32, i32)> {
    let mut r = RECT::default();
    // SAFETY: plain query; the out-pointer is valid for the call.
    unsafe {
        DwmGetWindowAttribute(
            h(hwnd),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?
    };
    Some((r.right - r.left, r.bottom - r.top))
}

/// Something the window menu does to another app's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCommand {
    BringToFront,
    SendToBack,
    Minimize,
    Maximize,
    Restore,
    /// Closes it as Alt+F4 does (the app may ask to save first).
    Close,
    /// Focuses it and sends the keystroke.
    Keys(Shortcut),
    /// Keeps it above other windows (true), or lets them cover it again.
    OnTop(bool),
}

impl From<Preferred> for WindowCommand {
    /// A preferred action, for a window that isn't maximized (see [`run_preferred`]).
    fn from(p: Preferred) -> Self {
        match p {
            Preferred::MaximizeRestore => WindowCommand::Maximize,
            Preferred::Keys(k) => WindowCommand::Keys(k),
        }
    }
}

/// Runs a window command; returns at once (see [`move_all`]).
pub fn run(hwnd: isize, cmd: WindowCommand) {
    off_thread("window-command", move || run_now(hwnd, cmd));
}

/// A double-click's preferred action: Maximize / Restore toggles; a keystroke is sent.
pub fn run_preferred(hwnd: isize, preferred: Preferred) {
    match preferred {
        Preferred::MaximizeRestore => toggle_maximize(hwnd),
        Preferred::Keys(k) => run(hwnd, WindowCommand::Keys(k)),
    }
}

fn run_now(hwnd: isize, cmd: WindowCommand) {
    let w = h(hwnd);
    // SAFETY: plain calls on a window handle; failures are harmless.
    unsafe {
        match cmd {
            WindowCommand::BringToFront => {
                if IsIconic(w).as_bool() {
                    let _ = ShowWindow(w, SW_RESTORE);
                }
                let _ = SetWindowPos(w, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                let _ = SetForegroundWindow(w);
            }
            WindowCommand::SendToBack => {
                let _ = SetWindowPos(
                    w,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            WindowCommand::Minimize => {
                let _ = ShowWindow(w, SW_MINIMIZE);
            }
            WindowCommand::Maximize => {
                let _ = ShowWindow(w, SW_MAXIMIZE);
            }
            WindowCommand::Restore => {
                let _ = ShowWindow(w, SW_RESTORE);
            }
            WindowCommand::Close => {
                let _ = PostMessageW(
                    Some(w),
                    WM_SYSCOMMAND,
                    windows::Win32::Foundation::WPARAM(SC_CLOSE as usize),
                    LPARAM(0),
                );
            }
            WindowCommand::Keys(k) => send_keys(hwnd, k),
            WindowCommand::OnTop(on) => {
                let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = SetWindowPos(
                    w,
                    Some(after),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// How long to wait for a window to come to the front before sending it keys: long
/// enough for a busy app, short enough not to send them somewhere else later.
const FOCUS_WAIT: std::time::Duration = std::time::Duration::from_millis(400);

/// Focuses the window, then types the keystroke into it. Nothing is sent if it didn't
/// come to the front, so the keys never land in another app.
fn send_keys(hwnd: isize, keys: Shortcut) {
    let w = h(hwnd);
    // SAFETY: plain calls; the input array outlives SendInput.
    unsafe {
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        let _ = SetForegroundWindow(w);
        let start = std::time::Instant::now();
        while GetForegroundWindow() != w {
            if start.elapsed() > FOCUS_WAIT {
                tracing::warn!("window didn't come to the front; keystroke not sent");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let Some(vk) = virtual_key(keys.key) else {
            return;
        };
        let mods: Vec<VIRTUAL_KEY> = [
            (keys.ctrl, VK_CONTROL),
            (keys.shift, VK_SHIFT),
            (keys.alt, VK_MENU),
            (keys.win, VK_LWIN),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, k)| k)
        .collect();
        let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    ..Default::default()
                },
            },
        };
        let mut inputs: Vec<INPUT> = Vec::with_capacity(2 * mods.len() + 2);
        inputs.extend(mods.iter().map(|&m| key(m, false)));
        inputs.push(key(vk, false));
        inputs.push(key(vk, true));
        inputs.extend(mods.iter().rev().map(|&m| key(m, true)));
        let sent = SendInput(&inputs, size_of::<INPUT>() as i32);
        if sent as usize != inputs.len() {
            tracing::warn!("keystroke only partly sent (blocked by Windows)");
        }
    }
}

/// The virtual-key code for a key of a keystroke.
fn virtual_key(key: Key) -> Option<VIRTUAL_KEY> {
    Some(match key {
        Key::Letter(c) => VIRTUAL_KEY(c.to_ascii_uppercase() as u16),
        Key::Digit(d) => VIRTUAL_KEY(u16::from(b'0' + d)),
        Key::F(n @ 1..=24) => VIRTUAL_KEY(VK_F1.0 + u16::from(n) - 1),
        Key::F(_) => return None,
        Key::Enter => VK_RETURN,
        Key::Space => VK_SPACE,
        Key::Tab => VK_TAB,
        Key::Escape => VK_ESCAPE,
        Key::Left => VK_LEFT,
        Key::Right => VK_RIGHT,
        Key::Up => VK_UP,
        Key::Down => VK_DOWN,
    })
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
