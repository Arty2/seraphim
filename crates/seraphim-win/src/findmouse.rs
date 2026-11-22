//! Find My Mouse input: low-level keyboard and mouse hooks on their own thread, feeding
//! `seraphim_core::findmouse::Detector`, which decides when the ring shows or goes.
//!
//! Cost: the keyboard hook runs on every key press anywhere, and only does a few
//! comparisons. The mouse hook (every pointer move anywhere) is installed only while it's
//! needed: for the Shake trigger, or while the ring is up so a click can dismiss it.
//! The thread otherwise sleeps in `GetMessageW`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use seraphim_core::findmouse::{Ctrl, Detector, Input, Output};
use seraphim_core::settings::FindMouseTrigger;

use crate::pattern::ScreenRing;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LCONTROL, VK_RCONTROL};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT,
    PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE,
    WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
};

/// Posted to the hook thread when the ring shows or goes, to add or remove the mouse hook.
const WM_SHOWING_CHANGED: u32 = WM_APP + 1;

struct Shared {
    showing: AtomicBool,
    /// Seraphim's window is hidden or minimized: the ring goes on the real screen too.
    app_hidden: AtomicBool,
    /// The latest decision not yet taken by the app.
    pending: Mutex<Option<Output>>,
    wake: Box<dyn Fn() + Send + Sync>,
}

/// The running hooks. Dropping it removes them and ends the thread.
pub struct FindMouse {
    thread_id: u32,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

struct HookState {
    detector: Detector,
    shared: Arc<Shared>,
    mouse: Option<HHOOK>,
    /// Ring the real pointer when Seraphim is hidden.
    on_screen: bool,
    screen: Option<ScreenRing>,
}

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

impl FindMouse {
    /// Installs the hooks. `wake` runs on the hook thread when there's a decision to take.
    /// `on_screen`: also ring the real pointer while [`set_app_hidden`](Self::set_app_hidden)
    /// is on.
    pub fn start(
        trigger: FindMouseTrigger,
        shake_distance_px: u32,
        on_screen: bool,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            showing: AtomicBool::new(false),
            app_hidden: AtomicBool::new(false),
            pending: Mutex::new(None),
            wake: Box::new(wake),
        });
        let (tx, rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("find-mouse".into())
            .spawn(move || run(trigger, shake_distance_px, on_screen, worker_shared, &tx))?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                shared,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(std::io::Error::other(e))
            }
            Err(_) => Err(std::io::Error::other("find-mouse thread ended")),
        }
    }

    /// The latest decision, if any, since the last call.
    pub fn take(&self) -> Option<Output> {
        self.shared.pending.lock().ok()?.take()
    }

    /// Whether Seraphim's window is hidden (tray) or minimized, so its previews can't be
    /// seen.
    pub fn set_app_hidden(&self, hidden: bool) {
        self.shared.app_hidden.store(hidden, Ordering::Relaxed);
    }

    /// Tells the hooks the ring is up or gone. The hooks already know when they decided
    /// it themselves; this is for the app ending it (it faded out).
    pub fn set_showing(&self, on: bool) {
        if self.shared.showing.swap(on, Ordering::Relaxed) != on {
            // SAFETY: posting to a thread with a message queue; harmless if it's gone.
            let _ = unsafe {
                PostThreadMessageW(self.thread_id, WM_SHOWING_CHANGED, WPARAM(0), LPARAM(0))
            };
        }
    }
}

impl Drop for FindMouse {
    fn drop(&mut self) {
        // SAFETY: as in `set_showing`.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(
    trigger: FindMouseTrigger,
    shake_distance_px: u32,
    on_screen: bool,
    shared: Arc<Shared>,
    started: &mpsc::Sender<Result<u32, String>>,
) {
    // SAFETY: hooks are installed, called and removed on this thread, which pumps
    // messages (low-level hooks are delivered through its message loop). The state the
    // hook procedures use is this thread's own.
    unsafe {
        let mut msg = MSG::default();
        // Creates this thread's message queue before anyone posts to it.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let instance = match GetModuleHandleW(None) {
            Ok(i) => i,
            Err(e) => {
                let _ = started.send(Err(e.to_string()));
                return;
            }
        };
        let keyboard = match SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_proc),
            Some(instance.into()),
            0,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = started.send(Err(format!("keyboard hook: {e}")));
                return;
            }
        };
        let detector = Detector::new(trigger, shake_distance_px);
        STATE.with(|s| {
            *s.borrow_mut() = Some(HookState {
                detector,
                shared,
                mouse: None,
                on_screen,
                screen: None,
            });
        });
        update_mouse_hook(instance.into());
        let _ = started.send(Ok(GetCurrentThreadId()));

        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_SHOWING_CHANGED {
                update_mouse_hook(instance.into());
                update_screen_ring();
            }
        }

        let _ = UnhookWindowsHookEx(keyboard);
        STATE.with(|s| {
            if let Some(m) = s.borrow_mut().take().and_then(|st| st.mouse) {
                let _ = UnhookWindowsHookEx(m);
            }
        });
    }
}

/// Installs the mouse hook when the trigger or the ring needs it, removes it otherwise.
///
/// # Safety
/// Call on the hook thread.
unsafe fn update_mouse_hook(instance: windows::Win32::Foundation::HINSTANCE) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(st) = s.as_mut() else {
            return;
        };
        let wanted = st.detector.needs_moves() || st.shared.showing.load(Ordering::Relaxed);
        match (wanted, st.mouse) {
            (true, None) => {
                // SAFETY: see `run`.
                match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(instance), 0) }
                {
                    Ok(h) => st.mouse = Some(h),
                    Err(e) => tracing::warn!("find my mouse: mouse hook: {e}"),
                }
            }
            (false, Some(h)) => {
                // SAFETY: a hook this thread installed.
                let _ = unsafe { UnhookWindowsHookEx(h) };
                st.mouse = None;
            }
            _ => {}
        }
    });
}

/// Starts the on-screen ring when the ring shows while Seraphim is hidden; dismisses it
/// when the ring goes. Runs in the hook thread's loop, never inside a hook procedure.
fn update_screen_ring() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(st) = s.as_mut() else {
            return;
        };
        let showing = st.shared.showing.load(Ordering::Relaxed);
        if !showing {
            if let Some(r) = &st.screen {
                r.dismiss();
            }
            return;
        }
        let running = st.screen.as_ref().is_some_and(|r| !r.finished());
        if st.on_screen && st.shared.app_hidden.load(Ordering::Relaxed) && !running {
            // The previous ring, if any, has already finished: dropping it is quick.
            st.screen = ScreenRing::show(RING_SIZE, ACCENT);
        }
    });
}

/// The on-screen ring's size (logical px) and colour (theme accent).
const RING_SIZE: u32 = 120;
const ACCENT: [u8; 3] = [0x45, 0x89, 0xff];

/// Feeds one event to the detector and publishes its decision.
fn feed(input: Input) {
    STATE.with(|s| {
        // A hook can't re-enter while we hold this, but be safe rather than panic.
        let Ok(mut s) = s.try_borrow_mut() else {
            return;
        };
        let Some(st) = s.as_mut() else {
            return;
        };
        let showing = st.shared.showing.load(Ordering::Relaxed);
        if let Some(out) = st.detector.feed(input, showing) {
            // Flip `showing` here rather than wait for the app, so a key pressed right
            // after the ring shows still dismisses it; the mouse hook follows.
            st.shared
                .showing
                .store(out == Output::Show, Ordering::Relaxed);
            // SAFETY: posting to this thread's own queue.
            let _ = unsafe {
                PostThreadMessageW(
                    GetCurrentThreadId(),
                    WM_SHOWING_CHANGED,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
            if let Ok(mut p) = st.shared.pending.lock() {
                *p = Some(out);
            }
            (st.shared.wake)();
        }
    });
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let ctrl = match k.vkCode {
            v if v == u32::from(VK_LCONTROL.0) => Some(Ctrl::Left),
            v if v == u32::from(VK_RCONTROL.0) => Some(Ctrl::Right),
            _ => None,
        };
        feed(Input::Key {
            ctrl,
            down,
            at: k.time,
        });
    }
    // SAFETY: passing the event on, as every hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_MOUSE_LL with HC_ACTION, lparam points to an MSLLHOOKSTRUCT.
        let m = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        match wparam.0 as u32 {
            WM_MOUSEMOVE => feed(Input::Move {
                x: m.pt.x,
                y: m.pt.y,
                at: m.time,
            }),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                feed(Input::Button { at: m.time });
            }
            _ => {}
        }
    }
    // SAFETY: passing the event on.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
