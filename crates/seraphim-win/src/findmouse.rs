//! Find My Mouse input: low-level keyboard and mouse hooks on their own thread, feeding
//! `seraphim_core::findmouse::Detector`, which decides when the ring shows or goes.
//!
//! Cost: the keyboard hook runs on every key press anywhere, and only does a few
//! comparisons. The mouse hook (every pointer move anywhere) is installed only while it's
//! needed: for the Shake trigger, while the ring is up so a click can dismiss it, and
//! while a Ctrl tap is under way so Ctrl+click and Ctrl+wheel aren't taken for taps.
//! The thread otherwise sleeps in `GetMessageW`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use seraphim_core::findmouse::{Ctrl, Detector, Input, Output};
use seraphim_core::settings::FindMouseCtrl;

use crate::pattern::ScreenRing;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LCONTROL, VK_RCONTROL};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, KillTimer, MSG, MSLLHOOKSTRUCT,
    PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetTimer, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONDOWN,
};

/// Posted to the hook thread when the ring shows or goes, or a Ctrl tap starts or ends:
/// the mouse hook and the on-screen ring follow.
const WM_UPDATE: u32 = WM_APP + 1;
/// While a tap is pending, this often the thread checks whether it has lapsed.
const TAP_CHECK_MS: u32 = 450;

struct Shared {
    showing: AtomicBool,
    /// Seraphim's window is hidden or minimized: the ring goes on the real screen too.
    app_hidden: AtomicBool,
    /// The latest decision not yet taken by the app. Its lock also orders `showing`
    /// changes between the hooks and the app (see `ring_ended`).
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
    /// Thread timer re-checking a pending tap, when set.
    timer: usize,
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
        ctrl: FindMouseCtrl,
        shake: bool,
        shake_distance_px: u32,
        on_screen: bool,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        // Seraphim stopped while the big arrow had the real pointer hidden.
        crate::pattern::restore_cursor_if_left_hidden();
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
            .spawn(move || {
                run(
                    ctrl,
                    shake,
                    shake_distance_px,
                    on_screen,
                    worker_shared,
                    &tx,
                )
            })?;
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

    /// Shows the ring now, as a trigger would (the Find My Mouse shortcut). Keys and
    /// clicks then dismiss it, and the ring goes on the real screen too when Seraphim is
    /// hidden.
    pub fn show(&self) {
        let Ok(mut pending) = self.shared.pending.lock() else {
            return;
        };
        self.shared.showing.store(true, Ordering::Relaxed);
        *pending = Some(Output::Show);
        drop(pending);
        // SAFETY: posting to a thread with a message queue; harmless if it's gone.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_UPDATE, WPARAM(0), LPARAM(0)) };
        (self.shared.wake)();
    }

    /// The app's ring has fully faded: keys and clicks stop dismissing, and a new
    /// trigger shows a fresh ring. Ignored when the hooks have a newer decision
    /// the app hasn't taken yet (a Show that raced the fade).
    pub fn ring_ended(&self) {
        let Ok(pending) = self.shared.pending.lock() else {
            return;
        };
        if pending.is_none() && self.shared.showing.swap(false, Ordering::Relaxed) {
            // SAFETY: posting to a thread with a message queue; harmless if it's gone.
            let _ = unsafe { PostThreadMessageW(self.thread_id, WM_UPDATE, WPARAM(0), LPARAM(0)) };
        }
    }
}

impl Drop for FindMouse {
    fn drop(&mut self) {
        // SAFETY: as in `ring_ended`.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // Closing while the big arrow is up: the arrow's thread may not get to it.
        crate::pattern::restore_cursor_if_left_hidden();
    }
}

fn run(
    ctrl: FindMouseCtrl,
    shake: bool,
    shake_distance_px: u32,
    on_screen: bool,
    shared: Arc<Shared>,
    started: &mpsc::Sender<Result<u32, String>>,
) {
    crate::hook_thread::favour_current();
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
        let detector = Detector::new(ctrl, shake, shake_distance_px);
        STATE.with(|s| {
            *s.borrow_mut() = Some(HookState {
                detector,
                shared,
                mouse: None,
                timer: 0,
                on_screen,
                screen: None,
            });
        });
        update_mouse_hook(instance.into());
        let _ = started.send(Ok(GetCurrentThreadId()));

        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_UPDATE {
                update_mouse_hook(instance.into());
                update_screen_ring();
            } else if msg.message == WM_TIMER {
                update_mouse_hook(instance.into());
            }
        }

        // Hooks out first, so input never waits on this thread while it tidies up.
        let _ = UnhookWindowsHookEx(keyboard);
        let state = STATE.with(|s| s.borrow_mut().take());
        if let Some(st) = state {
            if let Some(m) = st.mouse {
                let _ = UnhookWindowsHookEx(m);
            }
            if st.timer != 0 {
                let _ = KillTimer(None, st.timer);
            }
            // Dropping the on-screen ring only asks it to fade; it doesn't wait.
            drop(st);
        }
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
        // SAFETY: a plain query.
        let tap = st.detector.tap_pending(unsafe { GetTickCount() });
        let wanted = st.detector.needs_moves() || st.shared.showing.load(Ordering::Relaxed) || tap;
        // While a tap is pending, check again shortly so the hook goes once it lapses.
        match (tap, st.timer) {
            // SAFETY: a thread timer; WM_TIMER arrives in this thread's queue.
            (true, 0) => st.timer = unsafe { SetTimer(None, 0, TAP_CHECK_MS, None) },
            (false, id) if id != 0 => {
                // SAFETY: a timer this thread set.
                let _ = unsafe { KillTimer(None, id) };
                st.timer = 0;
            }
            _ => {}
        }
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
            st.screen = ScreenRing::show(ARROW_HEIGHT);
        }
    });
}

/// The on-screen arrow's height, logical px: several times the pointer's own.
const ARROW_HEIGHT: u32 = 128;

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
        let at = match input {
            Input::Key { at, .. } | Input::Button { at } | Input::Move { at, .. } => at,
        };
        let tap_before = st.detector.tap_pending(at);
        let showing = st.shared.showing.load(Ordering::Relaxed);
        let decided = st.detector.feed(input, showing);
        let post = || {
            // SAFETY: posting to this thread's own queue.
            let _ = unsafe {
                PostThreadMessageW(GetCurrentThreadId(), WM_UPDATE, WPARAM(0), LPARAM(0))
            };
        };
        if let Some(out) = decided {
            // Flip `showing` here rather than wait for the app, so a key pressed right
            // after the ring shows still dismisses it. Under the `pending` lock, so the
            // app's `ring_ended` can't undo a Show it hasn't taken.
            if let Ok(mut p) = st.shared.pending.lock() {
                st.shared
                    .showing
                    .store(out == Output::Show, Ordering::Relaxed);
                *p = Some(out);
            }
            post();
            (st.shared.wake)();
        } else if st.detector.tap_pending(at) != tap_before {
            // A tap started or ended: the mouse hook comes or goes for Ctrl+click.
            post();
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
            // A wheel turn counts like a click: Ctrl+wheel (zoom) isn't a tap, and it
            // dismisses the ring.
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL => {
                feed(Input::Button { at: m.time });
            }
            _ => {}
        }
    }
    // SAFETY: passing the event on.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for FindMouse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FindMouse").finish_non_exhaustive()
    }
}
