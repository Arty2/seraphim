//! Apps' own maximize across a joined pair (Settings → General).
//!
//! Windows maximizes a window on one screen. While this runs, a window maximized on one of
//! a joined pair's is resized to cover both (`seraphim_core::join::MaximizeArea`). It stays
//! maximized as far as Windows and the app know, so the app's own Restore puts it back
//! where it was before, on whichever screen that was, with Seraphim running or not.
//!
//! Windows tells of every window that moves or changes size (`SetWinEventHook`, out of
//! context: nothing is loaded into other apps); each is a few checks here. It runs only
//! while there's a joined pair and the setting is on.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc;
use std::thread::JoinHandle;

use seraphim_core::join::MaximizeArea;
use seraphim_core::model::IRect;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_LOCATIONCHANGE, GA_ROOT, GetAncestor, GetMessageW,
    GetWindowRect, IsIconic, IsWindow, IsWindowVisible, IsZoomed, MSG, OBJID_WINDOW, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
    SWP_NOZORDER, SetWindowPos, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
};

/// Why the watcher couldn't start.
#[derive(Debug, thiserror::Error)]
pub enum MaximizeError {
    #[error("couldn't start the watching thread: {0}")]
    Thread(#[from] std::io::Error),
    #[error("Windows refused the window event hook")]
    Hook,
    #[error("the watching thread ended before the hook was in place")]
    Ended,
}

/// What the watching thread works from; hook procedures get no context of their own.
#[derive(Default)]
struct Watch {
    pairs: Vec<MaximizeArea>,
    /// Windows taken across already: once per maximize, so an app that insists on its own
    /// size isn't fought over it.
    /// Each with the half it was taken from ([`MaximizeArea::half_of`]).
    done: HashMap<isize, Option<usize>>,
}

thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

/// The running watcher. Dropping it removes the hook and ends its thread; windows that
/// cover a pair stay as they are.
pub struct MaximizeAcross {
    thread_id: u32,
    /// It ends with the windows it took across.
    thread: Option<JoinHandle<Vec<isize>>>,
}

impl std::fmt::Debug for MaximizeAcross {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaximizeAcross").finish_non_exhaustive()
    }
}

impl MaximizeAcross {
    /// Watches for windows maximized on one of `pairs`. Those an earlier watcher took across
    /// (`before`, from [`Self::stop`]) go across again if Windows has put them back on one
    /// screen, as it does when a taskbar or a display changes.
    ///
    /// # Errors
    /// When the thread can't start or Windows refuses the hook.
    pub fn start(pairs: Vec<MaximizeArea>, before: Vec<isize>) -> Result<Self, MaximizeError> {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("maximize-across".into())
            .spawn(move || run(pairs, before, &tx))?;
        match rx.recv() {
            Ok(Some(thread_id)) => Ok(Self {
                thread_id,
                thread: Some(thread),
            }),
            answer => {
                let _ = thread.join();
                Err(match answer {
                    Ok(_) => MaximizeError::Hook,
                    Err(_) => MaximizeError::Ended,
                })
            }
        }
    }
}

impl MaximizeAcross {
    /// Ends it; the windows it took across, for the next one.
    pub fn stop(mut self) -> Vec<isize> {
        self.end()
    }

    fn end(&mut self) -> Vec<isize> {
        let Some(thread) = self.thread.take() else {
            return Vec::new();
        };
        // SAFETY: posting to a thread with a message queue; harmless if it's gone.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        thread.join().unwrap_or_default()
    }
}

impl Drop for MaximizeAcross {
    fn drop(&mut self) {
        self.end();
    }
}

/// The watching thread: `started` hears its id, or `None` when Windows refused the hook.
/// The windows it took across, those of `before` still so among them.
fn run(
    pairs: Vec<MaximizeArea>,
    before: Vec<isize>,
    started: &mpsc::Sender<Option<u32>>,
) -> Vec<isize> {
    WATCH.with_borrow_mut(|w| w.pairs = pairs);
    // SAFETY: the hook is set, called and removed on this thread, which pumps messages
    // (out-of-context events are delivered through its message loop).
    unsafe {
        let mut msg = MSG::default();
        // Creates this thread's message queue before anyone posts to it.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let hook = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(moved),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if hook.is_invalid() {
            let _ = started.send(None);
            return Vec::new();
        }
        let _ = started.send(Some(GetCurrentThreadId()));
        for id in before {
            take_across(HWND(id as *mut std::ffi::c_void));
        }
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        let _ = UnhookWinEvent(hook);
    }
    WATCH.with_borrow(|w| w.done.keys().copied().collect())
}

/// Something moved or changed size: the pointer and controls too, left out first.
unsafe extern "system" fn moved(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 || hwnd.is_invalid() {
        return;
    }
    // SAFETY: a plain query on a window handle.
    if unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd {
        return;
    }
    take_across(hwnd);
}

/// Takes `hwnd` across its pair, if it's maximized on one and wasn't already.
fn take_across(hwnd: HWND) {
    // Not borrowed while Windows is asked to move it: a call may let another event in.
    if let Some(to) = WATCH.with_borrow_mut(|w| w.across(hwnd)) {
        place(hwnd, to);
    }
}

impl Watch {
    /// Where `hwnd` goes, if it was just maximized on a pair.
    fn across(&mut self, hwnd: HWND) -> Option<IRect> {
        let id = hwnd.0 as isize;
        // SAFETY: plain queries on a window handle.
        let (zoomed, minimized, visible) = unsafe {
            (
                IsZoomed(hwnd).as_bool(),
                IsIconic(hwnd).as_bool(),
                IsWindowVisible(hwnd).as_bool(),
            )
        };
        // Restored; or minimized, and Windows brings it back on one screen: across then.
        if minimized || !zoomed {
            self.done.remove(&id);
            return None;
        }
        if !visible {
            return None;
        }
        let mut r = RECT::default();
        // SAFETY: the out-pointer is valid for the call.
        unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
        let r = IRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
        let Some(pair) = self.pairs.iter().find(|p| p.holds(r)) else {
            // Sent to another screen, still maximized: across again if it comes back.
            self.done.remove(&id);
            return None;
        };
        // Taken across once already: an app that goes back to the half it was on keeps it,
        // but one Windows has since moved to the other half goes across again.
        let half = pair.half_of(r);
        if let Some(from) = self.done.get(&id)
            && (half.is_none() || half == *from)
        {
            return None;
        }
        let to = pair.across(r)?;
        // Handles are used again: those of closed windows go.
        self.done.retain(|&w, _| {
            // SAFETY: a plain query; any value is allowed.
            unsafe { IsWindow(Some(HWND(w as *mut std::ffi::c_void))) }.as_bool()
        });
        self.done.insert(id, half);
        (to != r).then_some(to)
    }
}

/// Resizes the maximized window, without waiting for its app.
fn place(hwnd: HWND, to: IRect) {
    // SAFETY: a plain call on a window handle; a window that's gone only fails.
    let placed = unsafe {
        SetWindowPos(
            hwnd,
            None,
            to.x,
            to.y,
            to.w,
            to.h,
            SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
    };
    match placed {
        Ok(()) => tracing::info!("maximized window taken across a joined pair"),
        Err(e) => tracing::warn!(
            error = %e,
            "couldn't take a maximized window across (it may need administrator rights)"
        ),
    }
}
