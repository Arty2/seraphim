//! Display change detection (PLAN.md §5).
//!
//! A hidden top-level window on its own thread receives `WM_DISPLAYCHANGE`,
//! `WM_DEVICECHANGE` and `WM_SETTINGCHANGE` broadcasts, waits 300 ms for them to settle,
//! then re-enumerates and reports. It also hears when Windows turns the displays off and
//! on (`GUID_CONSOLE_DISPLAY_STATE`).

use std::cell::{Cell, RefCell};
use std::sync::mpsc;
use std::thread::JoinHandle;

use seraphim_core::model::Monitor;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, UnregisterPowerSettingNotification,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetMessageW, KillTimer, MSG, PBT_POWERSETTINGCHANGE, PostMessageW, PostQuitMessage,
    RegisterClassExW, SetTimer, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_DEVICECHANGE, WM_DISPLAYCHANGE, WM_ENDSESSION, WM_POWERBROADCAST, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::{GUID, w};

use crate::display;

const DEBOUNCE_MS: u32 = 300;
const TIMER_ID: usize = 1;
/// How long after a reading that failed it's tried again: Windows can refuse one while the
/// displays change, and may say nothing more once they have.
const RETRY_MS: u32 = 1000;
/// How often in a row, before waiting for the next change.
const RETRIES: u8 = 5;
/// Posted by [`Watcher::refresh`].
const WM_REFRESH: u32 = WM_APP + 1;

/// `GUID_CONSOLE_DISPLAY_STATE`: a u32, 0 off, 1 on, 2 dimmed.
const DISPLAY_STATE: GUID = GUID::from_u128(0x6fe6_9556_704a_47a0_8f24_c28d_936f_da47);

/// What the watcher reports: the current displays, or why they couldn't be read.
pub type Report = Result<Vec<Monitor>, String>;

pub struct Watcher {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

type Callback = Box<dyn FnMut(Report)>;
type PowerCallback = Box<dyn Fn(bool)>;

thread_local! {
    static ON_CHANGE: RefCell<Option<Callback>> = const { RefCell::new(None) };
    /// The tries left after a failed reading.
    static TRIES: Cell<u8> = const { Cell::new(RETRIES) };
    static ON_POWER: RefCell<Option<PowerCallback>> = const { RefCell::new(None) };
}

impl Watcher {
    /// Starts watching. `on_change` runs on the watcher thread: once at start, then after
    /// every settled display change. `on_power` runs there too: whether Windows has the
    /// displays on, at start and when that changes.
    pub fn start(
        on_change: impl FnMut(Report) + Send + 'static,
        on_power: impl Fn(bool) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("display-watcher".into())
            .spawn(move || {
                let mut on_change = on_change;
                // The window first: the caller waits for it, not for the first reading
                // (registry and driver queries that can take a while).
                let hwnd = create_window();
                let _ = tx.send(hwnd.map(|h| h.0 as isize));
                on_change(read(hwnd));
                ON_CHANGE.with(|c| *c.borrow_mut() = Some(Box::new(on_change)));
                ON_POWER.with(|c| *c.borrow_mut() = Some(Box::new(on_power)));
                if let Some(h) = hwnd {
                    let handle = HANDLE(h.0);
                    // SAFETY: this thread's live window, and a GUID that outlives the call.
                    let power = unsafe {
                        RegisterPowerSettingNotification(
                            handle,
                            &DISPLAY_STATE,
                            DEVICE_NOTIFY_WINDOW_HANDLE,
                        )
                    }
                    .inspect_err(|e| tracing::warn!("display on/off notices: {e}"));
                    pump();
                    if let Ok(p) = power {
                        // SAFETY: registered above, let go once.
                        let _ = unsafe { UnregisterPowerSettingNotification(p) };
                    }
                }
            })?;
        let hwnd = rx
            .recv()
            .ok()
            .flatten()
            .ok_or_else(|| std::io::Error::other("watcher window not created"))?;
        Ok(Self {
            hwnd,
            thread: Some(thread),
        })
    }

    /// Asks for a fresh enumeration now (debounced like a real change).
    pub fn refresh(&self) {
        // SAFETY: posting to a window owned by the watcher thread; harmless if it's gone.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_REFRESH,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: as in `refresh`.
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

/// Reads the displays; when that fails, has `hwnd` read them again a little later.
fn read(hwnd: Option<HWND>) -> Report {
    let report = display::enumerate().map_err(|e| e.to_string());
    if report.is_ok() {
        TRIES.set(RETRIES);
    } else if let Some(left) = TRIES.get().checked_sub(1) {
        TRIES.set(left);
        // SAFETY: a timer on this thread's own window.
        unsafe { SetTimer(hwnd, TIMER_ID, RETRY_MS, None) };
    }
    report
}

fn create_window() -> Option<HWND> {
    // SAFETY: standard window class registration and creation on this thread. The window
    // is never shown, but being top-level it receives display broadcasts.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("SeraphimDisplayWatcher"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("SeraphimDisplayWatcher"),
            w!("Seraphim display watcher"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .inspect_err(|e| tracing::error!("display watcher window: {e}"))
        .ok()
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: standard message loop for this thread's windows.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DISPLAYCHANGE | WM_DEVICECHANGE | WM_SETTINGCHANGE | WM_REFRESH => {
            TRIES.set(RETRIES);
            // Restarting the timer debounces bursts (a dock connecting sends dozens).
            // SAFETY: timer on our own window.
            unsafe { SetTimer(Some(hwnd), TIMER_ID, DEBOUNCE_MS, None) };
            if msg == WM_REFRESH {
                return LRESULT(0);
            }
            // Broadcasts can be queries (e.g. "may this device be removed?"); the default
            // handling answers them as "yes" instead of an accidental 0.
            // SAFETY: default handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_POWERBROADCAST if wparam.0 == PBT_POWERSETTINGCHANGE as usize && lparam.0 != 0 => {
            // SAFETY: for this event Windows passes a POWERBROADCAST_SETTING, valid during
            // the message.
            let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
            if setting.PowerSetting == DISPLAY_STATE && setting.DataLength >= 1 {
                // The low byte tells 0, 1 and 2 apart.
                let on = setting.Data[0] != 0;
                ON_POWER.with(|c| {
                    if let Some(f) = c.borrow().as_ref() {
                        f(on);
                    }
                });
            }
            LRESULT(1)
        }
        WM_ENDSESSION => {
            // Windows shuts down for certain, and may end the process as soon as every
            // window has answered.
            if wparam.0 != 0 {
                crate::ddc::leave();
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_ID => {
            // SAFETY: timer on our own window.
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_ID) };
            let report = read(Some(hwnd));
            ON_CHANGE.with(|c| {
                if let Some(f) = c.borrow_mut().as_mut() {
                    f(report);
                }
            });
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: destroying our own window.
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher").finish_non_exhaustive()
    }
}
