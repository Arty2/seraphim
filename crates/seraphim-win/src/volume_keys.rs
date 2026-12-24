//! The keyboard's Volume Up, Volume Down and Mute keys, taken over while Seraphim's window
//! is in front, so they move Seraphim's volume in its own steps.
//!
//! A low-level keyboard hook on its own thread sees the keys before Windows acts on them
//! (its volume flyout and 2 % steps). While Seraphim's window is the foreground window it
//! swallows them and hands them to the app; otherwise it passes them on untouched. The app
//! runs it only while its window has focus, so it costs nothing the rest of the time.
//!
//! It also takes Ctrl+Shift+0 (the soundboard's Stop All) while Seraphim is in front:
//! Windows' input-language hotkeys often hold that combination and swallow it before any
//! window sees it.

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_0, VK_CONTROL, VK_MENU, VK_SHIFT, VK_VOLUME_DOWN,
    VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use seraphim_core::audio::VolumeKey;

use crate::Hwnd;

/// Why the volume-key hook couldn't start.
#[derive(Debug, thiserror::Error)]
pub enum VolumeKeysError {
    #[error("couldn't start the hook thread: {0}")]
    Thread(#[from] std::io::Error),
    #[error("Windows refused the keyboard hook: {0}")]
    Hook(windows::core::Error),
    #[error("the hook thread ended before the hook was in place")]
    Ended,
}

struct Shared {
    /// Seraphim's window, as the integer `GetForegroundWindow` is compared with.
    window: isize,
    pending: Mutex<Vec<VolumeKey>>,
    /// Ctrl+Shift+0 presses not taken yet.
    stops: AtomicUsize,
    /// How many swallowed key-downs still wait for their key-up.
    held: AtomicUsize,
    wake: Box<dyn Fn() + Send + Sync>,
}

thread_local! {
    static SHARED: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
    /// Volume keys whose key-down was swallowed, by virtual-key code: only their key-ups
    /// are swallowed, so Windows never sees half a press.
    static HELD: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// The running hook. Dropping it removes the hook and ends its thread.
pub struct VolumeKeys {
    thread_id: u32,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for VolumeKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VolumeKeys").finish_non_exhaustive()
    }
}

impl VolumeKeys {
    /// Installs the hook for `window`. `wake` runs on the hook thread when a key arrives.
    ///
    /// # Errors
    /// When the thread can't start or Windows refuses the hook.
    pub fn start(
        window: Hwnd,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, VolumeKeysError> {
        let shared = Arc::new(Shared {
            window: window.0,
            pending: Mutex::new(Vec::new()),
            stops: AtomicUsize::new(0),
            held: AtomicUsize::new(0),
            wake: Box::new(wake),
        });
        let (tx, rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("volume-keys".into())
            .spawn(move || run(worker_shared, &tx))?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                shared,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(VolumeKeysError::Hook(e))
            }
            Err(_) => Err(VolumeKeysError::Ended),
        }
    }

    /// Whether a swallowed key is still held down. Keep the hook until it's released, or
    /// Windows would get a key-up (and repeats) without the key-down.
    pub fn holding(&self) -> bool {
        self.shared.held.load(Ordering::Relaxed) > 0
    }

    /// The keys pressed since the last call, oldest first.
    pub fn take(&self) -> Vec<VolumeKey> {
        std::mem::take(
            &mut *self
                .shared
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

impl VolumeKeys {
    /// Whether Ctrl+Shift+0 was pressed since the last call.
    pub fn take_stop_all(&self) -> bool {
        self.shared.stops.swap(0, Ordering::Relaxed) > 0
    }
}

impl Drop for VolumeKeys {
    fn drop(&mut self) {
        // SAFETY: posting to a thread with a message queue; harmless if it's gone.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(shared: Arc<Shared>, started: &mpsc::Sender<windows::core::Result<u32>>) {
    crate::hook_thread::favour_current();
    // SAFETY: the hook is installed, called and removed on this thread, which pumps
    // messages (low-level hooks are delivered through its message loop). The state the
    // hook procedure uses is this thread's own.
    unsafe {
        let mut msg = MSG::default();
        // Creates this thread's message queue before anyone posts to it.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let instance = match GetModuleHandleW(None) {
            Ok(i) => i,
            Err(e) => {
                let _ = started.send(Err(e));
                return;
            }
        };
        SHARED.with(|s| *s.borrow_mut() = Some(shared));
        let hook = match SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_proc),
            Some(instance.into()),
            0,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = started.send(Err(e));
                return;
            }
        };
        let _ = started.send(Ok(GetCurrentThreadId()));
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let is = |vk: VIRTUAL_KEY| k.vkCode == u32::from(vk.0);
        let volume = is(VK_VOLUME_UP) || is(VK_VOLUME_DOWN) || is(VK_VOLUME_MUTE);
        if volume || is(VK_0) {
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let taken = if down && volume {
                take_down(k.vkCode)
            } else if down {
                take_stop_all(k.vkCode)
            } else {
                // The key-up of a swallowed key-down, wherever the focus is now.
                with_held(|h| {
                    let held = h.contains(&k.vkCode);
                    h.retain(|&v| v != k.vkCode);
                    held
                })
            };
            if taken {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: passing the event on, as every hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The 0 key went down: with Ctrl and Shift (and no Alt) held and Seraphim's window in
/// front, counts a Stop All and returns true (swallow it).
fn take_stop_all(vk: u32) -> bool {
    // SAFETY: plain queries; the high bit means the key is down.
    let held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
    if !(held(VK_CONTROL) && held(VK_SHIFT) && !held(VK_MENU)) {
        // Windows gets this press (Ctrl let go of while 0 is held), so its key-up too.
        with_held(|h| h.retain(|&v| v != vk));
        return false;
    }
    SHARED.with(|s| {
        let s = s.borrow();
        let Some(shared) = s.as_ref() else {
            return false;
        };
        // SAFETY: a plain query.
        let front = unsafe { GetForegroundWindow() };
        if front != HWND(shared.window as *mut std::ffi::c_void) {
            with_held(|h| h.retain(|&v| v != vk));
            return false;
        }
        shared.stops.fetch_add(1, Ordering::Relaxed);
        (shared.wake)();
        with_held(|h| {
            if !h.contains(&vk) {
                h.push(vk);
            }
        });
        true
    })
}

/// Changes the held keys and publishes how many there are.
fn with_held<R>(f: impl FnOnce(&mut Vec<u32>) -> R) -> R {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        let r = f(&mut h);
        let n = h.len();
        SHARED.with(|s| {
            if let Some(s) = s.borrow().as_ref() {
                s.held.store(n, Ordering::Relaxed);
            }
        });
        r
    })
}

/// A volume key went down: hands it to the app and returns true (swallow it) if
/// Seraphim's window is in front.
fn take_down(vk: u32) -> bool {
    let is = |key: VIRTUAL_KEY| vk == u32::from(key.0);
    SHARED.with(|s| {
        let s = s.borrow();
        let Some(shared) = s.as_ref() else {
            return false;
        };
        // SAFETY: plain queries.
        let front = unsafe { GetForegroundWindow() };
        if front != HWND(shared.window as *mut std::ffi::c_void) {
            // Windows gets this press (or the rest of a held one), so its key-up too.
            with_held(|h| h.retain(|&v| v != vk));
            return false;
        }
        // SAFETY: a plain query; the high bit means the key is down.
        let big = unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) } < 0;
        let key = if is(VK_VOLUME_UP) {
            VolumeKey::Up { big }
        } else if is(VK_VOLUME_DOWN) {
            VolumeKey::Down { big }
        } else {
            VolumeKey::Mute
        };
        shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(key);
        (shared.wake)();
        with_held(|h| {
            if !h.contains(&vk) {
                h.push(vk);
            }
        });
        true
    })
}
