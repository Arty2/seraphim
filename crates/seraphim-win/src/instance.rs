//! One Seraphim at a time (per Windows session): a named mutex marks the running copy,
//! and a hidden message-only window lets a second launch ask it to come forward before
//! the second one quits.

use std::cell::RefCell;
use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, FindWindowExW, GetMessageW, GetWindowThreadProcessId,
    HWND_MESSAGE, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassExW,
    WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::{PCWSTR, w};

/// Per session ("Local\"), so another user on the same PC can run their own.
const MUTEX: PCWSTR = w!("Local\\Seraphim.SingleInstance");
const CLASS: PCWSTR = w!("SeraphimSingleInstance");
/// A start into the tray waits up to CLOSING_TRIES × CLOSING_STEP (2 s) for a copy that
/// is closing to let go; longer only delays a second start that changes nothing.
const CLOSING_TRIES: u32 = 10;
const CLOSING_STEP: std::time::Duration = std::time::Duration::from_millis(200);
/// "Come forward": posted by a second launch.
const WM_SHOW: u32 = WM_APP + 7;

/// Held by the running copy for its whole life.
pub struct SingleInstance {
    mutex: HANDLE,
    listener: Option<Listener>,
}

struct Listener {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

type Callback = Box<dyn Fn()>;

thread_local! {
    static ON_SHOW: RefCell<Option<Callback>> = const { RefCell::new(None) };
}

impl SingleInstance {
    /// `Some` if this is the only copy; `None` if another is running (asked to come
    /// forward when `come_forward`; a start into the tray leaves it as it is). An error
    /// means the check itself failed: carry on without it.
    pub fn acquire(come_forward: bool) -> windows::core::Result<Option<Self>> {
        if let Some(mutex) = take_mutex()? {
            return Ok(Some(Self {
                mutex,
                listener: None,
            }));
        }
        if !come_forward {
            // The other copy may be closing (seraphim-cli starts one when its pipe has
            // gone): wait for it a little before leaving it be.
            for _ in 0..CLOSING_TRIES {
                std::thread::sleep(CLOSING_STEP);
                if let Some(mutex) = take_mutex()? {
                    return Ok(Some(Self {
                        mutex,
                        listener: None,
                    }));
                }
            }
            return Ok(None);
        }
        if notify_running() {
            return Ok(None);
        }
        // Nobody answered: the other copy may have quit, or given single instance up.
        // Try once more before quitting with nothing to show.
        Ok(take_mutex()?.map(|mutex| Self {
            mutex,
            listener: None,
        }))
    }

    /// Listens for later launches; `on_show` runs on the listener thread for each.
    pub fn listen(&mut self, on_show: impl Fn() + Send + 'static) -> std::io::Result<()> {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("single-instance".into())
            .spawn(move || {
                ON_SHOW.with(|c| *c.borrow_mut() = Some(Box::new(on_show)));
                let hwnd = create_window();
                let _ = tx.send(hwnd.map(|h| h.0 as isize));
                if hwnd.is_some() {
                    pump();
                }
            })?;
        let hwnd = rx
            .recv()
            .ok()
            .flatten()
            .ok_or_else(|| std::io::Error::other("single-instance window not created"))?;
        self.listener = Some(Listener {
            hwnd,
            thread: Some(thread),
        });
        Ok(())
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if let Some(mut l) = self.listener.take() {
            // SAFETY: posting to the listener's window; harmless if it's gone.
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(l.hwnd as *mut std::ffi::c_void)),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
            if let Some(t) = l.thread.take() {
                let _ = t.join();
            }
        }
        // SAFETY: our own handle, closed once.
        let _ = unsafe { CloseHandle(self.mutex) };
    }
}

/// The mutex, if no other copy holds it.
fn take_mutex() -> windows::core::Result<Option<HANDLE>> {
    // SAFETY: a named mutex with default security; the handle is closed on drop.
    let mutex = unsafe { CreateMutexW(None, false, MUTEX) }?;
    // SAFETY: reads this thread's last error, set by CreateMutexW just now.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: our own handle.
        let _ = unsafe { CloseHandle(mutex) };
        return Ok(None);
    }
    Ok(Some(mutex))
}

/// Asks the running copy to come forward, and lets it take the foreground. Its window
/// appears a moment after it starts, so a quick second launch waits for it (up to 5 s).
/// Returns whether it was found.
fn notify_running() -> bool {
    let mut found = None;
    for _ in 0..50 {
        // SAFETY: looks up a message-only window by class.
        if let Ok(h) = unsafe { FindWindowExW(Some(HWND_MESSAGE), None, CLASS, PCWSTR::null()) } {
            found = Some(h);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let Some(hwnd) = found else {
        tracing::warn!("the running Seraphim didn't answer");
        return false;
    };
    // SAFETY: posts to the window just found.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // We were just launched by the user, so we may hand the foreground on.
        if pid != 0 {
            let _ = AllowSetForegroundWindow(pid);
        }
        let _ = PostMessageW(Some(hwnd), WM_SHOW, WPARAM(0), LPARAM(0));
    }
    true
}

fn create_window() -> Option<HWND> {
    // SAFETY: class registration and a message-only window on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Seraphim single instance"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        // If this copy runs as administrator, a normal launch may still ask it to show.
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SHOW, MSGFLT_ALLOW, None);
        Some(hwnd)
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: standard message loop on the window's own thread.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SHOW => {
            ON_SHOW.with(|c| {
                if let Some(f) = c.borrow().as_ref() {
                    f();
                }
            });
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: our own window.
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for SingleInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SingleInstance").finish_non_exhaustive()
    }
}
