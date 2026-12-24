//! Mouse between screens (Settings → Shortcuts): a low-level mouse hook.
//!
//! It carries the pointer past where monitors' edges don't meet, and optionally round
//! the desktop's outer edges. Where it goes is `seraphim_core::edges::carry`.
//!
//! Cost: the hook sees every pointer move anywhere and does a few rectangle checks; it
//! runs only while the setting is on. Its own thread sleeps in `GetMessageW` otherwise.

use std::sync::{Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;

use seraphim_core::edges::carry;
use seraphim_core::model::IRect;
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetMessageW, HC_ACTION, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT,
    PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetCursorPos, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_MOUSE_LL, WM_MOUSEMOVE, WM_QUIT,
};

/// Why the mouse hook couldn't start.
#[derive(Debug, thiserror::Error)]
pub enum EdgesError {
    #[error("couldn't start the hook thread: {0}")]
    Thread(#[from] std::io::Error),
    #[error("Windows refused the mouse hook: {0}")]
    Hook(windows::core::Error),
    #[error("the hook thread ended before the hook was in place")]
    Ended,
}

/// What the hook works from: the monitors' desktop rectangles and whether to wrap.
/// Process-wide, as hook procedures get no context; there's one hook at a time.
#[derive(Debug, Default)]
struct Layout {
    monitors: Vec<IRect>,
    wrap: bool,
}

static LAYOUT: Mutex<Layout> = Mutex::new(Layout {
    monitors: Vec::new(),
    wrap: false,
});

/// The running hook. Dropping it removes the hook and ends its thread.
pub struct MouseEdges {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for MouseEdges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MouseEdges").finish_non_exhaustive()
    }
}

impl MouseEdges {
    /// Installs the hook for `monitors` (desktop rectangles of the active ones).
    ///
    /// # Errors
    /// When the thread can't start or Windows refuses the hook.
    pub fn start(monitors: Vec<IRect>, wrap: bool) -> Result<Self, EdgesError> {
        Self::set(monitors, wrap);
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("mouse-edges".into())
            .spawn(move || run(&tx))?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(EdgesError::Hook(e))
            }
            Err(_) => Err(EdgesError::Ended),
        }
    }

    /// New monitor rectangles (after a display change) or wrap setting.
    pub fn set(monitors: Vec<IRect>, wrap: bool) {
        let mut l = LAYOUT.lock().unwrap_or_else(PoisonError::into_inner);
        l.monitors = monitors;
        l.wrap = wrap;
    }
}

impl Drop for MouseEdges {
    fn drop(&mut self) {
        // SAFETY: posting to a thread with a message queue; harmless if it's gone.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(started: &mpsc::Sender<windows::core::Result<u32>>) {
    crate::hook_thread::favour_current();
    // SAFETY: the hook is installed, called and removed on this thread, which pumps
    // messages (low-level hooks are delivered through its message loop).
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
        let hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(instance.into()), 0)
        {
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

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wparam.0 as u32 == WM_MOUSEMOVE {
        // SAFETY: for WH_MOUSE_LL with HC_ACTION, lparam points to an MSLLHOOKSTRUCT.
        let m = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        // Moves other programs make (remote desktop, automation) go where they're sent.
        if m.flags & LLMHF_INJECTED == 0
            && let Some((x, y)) = target(m.pt)
        {
            // SAFETY: plain calls; the move is swallowed and replaced by this one.
            if unsafe { SetCursorPos(x, y) }.is_ok() {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: passing the event on, as every hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Where the pointer should go instead of `to`, if anywhere. The hook runs before the
/// pointer moves, so `GetCursorPos` is where it's coming from.
fn target(to: POINT) -> Option<(i32, i32)> {
    // A move that can't wait for the lock is left alone rather than delayed.
    let l = seraphim_core::locks::try_lock(&LAYOUT)?;
    // Nearly every move stays on a monitor: answered without asking Windows anything.
    if l.monitors.iter().any(|m| m.contains(to.x, to.y)) {
        return None;
    }
    let mut from = POINT::default();
    // SAFETY: out-pointer to a POINT.
    unsafe { GetCursorPos(&mut from) }.ok()?;
    let (x, y) = carry(&l.monitors, (from.x, from.y), (to.x, to.y), l.wrap)?;
    // The rectangles can lag a display change Seraphim hasn't seen yet (hidden in the
    // tray): act only if Windows agrees `to` is off every monitor and the target is on one.
    let on_screen = |p: POINT| {
        // SAFETY: a plain query.
        !unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONULL) }.is_invalid()
    };
    (!on_screen(to) && on_screen(POINT { x, y })).then_some((x, y))
}
