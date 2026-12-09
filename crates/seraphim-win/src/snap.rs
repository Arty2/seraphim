//! Snap Layouts on Seraphim's own Maximize button.
//!
//! Windows 11 opens the Snap Layouts flyout when the pointer rests on a window's Maximize
//! button, which it knows by `WM_NCHITTEST` answering `HTMAXBUTTON`. Seraphim draws its
//! own title bar, so the main window is subclassed: over the rect the title bar reports
//! ([`set_maximize_rect`]) the hit test says Maximize.
//!
//! Over that rect Windows sends non-client mouse messages instead of the client ones the
//! UI sees, so the button's hover and press are kept here ([`looks`]) and a click is
//! handed back to the UI ([`take_click`]), which maximizes or restores as for any click.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    HTMAXBUTTON, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
    WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
};

use crate::Hwnd;
use crate::shell::hwnd;

/// The Maximize button in client pixels: left, top, right, bottom.
static RECT: Mutex<Option<[i32; 4]>> = Mutex::new(None);
static HOVER: AtomicBool = AtomicBool::new(false);
static PRESS: AtomicBool = AtomicBool::new(false);
static CLICK: AtomicBool = AtomicBool::new(false);
/// Asks the UI for a frame (the button's look changed, or it was clicked).
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Our subclass id (any number unique to this window's subclasses).
const SUBCLASS_ID: usize = 0x5E7A_0042;

/// Subclasses the main window. `wake` asks the UI for a frame. Once per process.
pub fn install(h: Hwnd, wake: impl Fn() + Send + Sync + 'static) {
    if WAKE.set(Box::new(wake)).is_err() {
        return;
    }
    // SAFETY: `h` is this process's live main window, on this (its own) thread;
    // `proc_` stays valid for the life of the process.
    let ok = unsafe { SetWindowSubclass(hwnd(h), Some(proc_), SUBCLASS_ID, 0) };
    if !ok.as_bool() {
        tracing::warn!("Snap Layouts off: SetWindowSubclass failed");
    }
}

/// Where the Maximize button is now, in client pixels (left, top, right, bottom), or
/// `None` while it isn't shown (widget mode). The title bar sets it every frame.
pub fn set_maximize_rect(rect: Option<[i32; 4]>) {
    if let Ok(mut r) = RECT.lock() {
        *r = rect;
    }
    if rect.is_none() {
        set(&HOVER, false);
        set(&PRESS, false);
    }
}

/// How the button should look: (hovered, pressed), while the pointer is over it.
pub fn looks() -> (bool, bool) {
    (HOVER.load(Ordering::Relaxed), PRESS.load(Ordering::Relaxed))
}

/// Whether the button was clicked since the last call.
pub fn take_click() -> bool {
    CLICK.swap(false, Ordering::Relaxed)
}

fn set(flag: &AtomicBool, on: bool) {
    if flag.swap(on, Ordering::Relaxed) != on {
        wake();
    }
}

fn wake() {
    if let Some(w) = WAKE.get() {
        w();
    }
}

/// Whether the screen point in a mouse message's `lparam` is over the button.
fn over(hwnd: HWND, lparam: LPARAM) -> bool {
    let Some([l, t, r, b]) = RECT.lock().ok().and_then(|r| *r) else {
        return false;
    };
    // Screen coordinates, signed 16-bit each (GET_X_LPARAM / GET_Y_LPARAM).
    let mut p = POINT {
        x: i32::from(lparam.0 as u16 as i16),
        y: i32::from((lparam.0 >> 16) as u16 as i16),
    };
    // SAFETY: `hwnd` is the window the message came to; `p` outlives the call.
    if !unsafe { ScreenToClient(hwnd, &raw mut p) }.as_bool() {
        return false;
    }
    p.x >= l && p.x < r && p.y >= t && p.y < b
}

unsafe extern "system" fn proc_(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let on_button = wparam.0 == HTMAXBUTTON as usize;
    match msg {
        WM_NCHITTEST => {
            if over(hwnd, lparam) {
                return LRESULT(HTMAXBUTTON as isize);
            }
            set(&HOVER, false);
            set(&PRESS, false);
        }
        WM_NCMOUSEMOVE if on_button => {
            if !HOVER.load(Ordering::Relaxed) {
                // Told when the pointer leaves the non-client area (WM_NCMOUSELEAVE).
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: `track` describes this window and outlives the call.
                let _ = unsafe { TrackMouseEvent(&raw mut track) };
            }
            set(&HOVER, true);
            // On to Windows too: its handling of the hover opens the flyout.
        }
        WM_NCMOUSELEAVE => {
            set(&HOVER, false);
            set(&PRESS, false);
        }
        // Not to Windows: it would draw an old-style button and run its own loop.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_button => {
            set(&PRESS, true);
            return LRESULT(0);
        }
        WM_NCLBUTTONUP if on_button => {
            if PRESS.swap(false, Ordering::Relaxed) {
                CLICK.store(true, Ordering::Relaxed);
            }
            wake();
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: passes the message on to the window's own procedure, as received.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
