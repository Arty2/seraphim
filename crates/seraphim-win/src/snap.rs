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
//!
//! The same subclass keeps the widget's shape while it's resized ([`set_aspect`]): the
//! side not dragged follows the one that is, so it stays tight around the monitors. And it
//! keeps the widget's frame off while that's hidden ([`set_frame_hidden`]).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, HTMAXBUTTON, STYLESTRUCT, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
    WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_SIZING, WM_STYLECHANGING,
    WMSZ_BOTTOM, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
};

use crate::Hwnd;
use crate::shell::hwnd;

/// The Maximize button in client pixels: left, top, right, bottom.
static RECT: Mutex<Option<[i32; 4]>> = Mutex::new(None);
/// The widget's shape while it's resized: see [`set_aspect`].
static ASPECT: Mutex<Option<Aspect>> = Mutex::new(None);
/// The window has no frame at all now: see [`set_frame_hidden`].
static FRAMELESS: AtomicBool = AtomicBool::new(false);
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

/// A window kept to one shape while resized: `extra_w` and `extra_h` pixels round a
/// content `ratio` (width over height) wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aspect {
    pub ratio: f64,
    pub extra_w: f64,
    pub extra_h: f64,
}

impl Aspect {
    /// `r` (left, top, right, bottom) resized from `edge` (a `WMSZ_` value), with the
    /// side not dragged moved to keep the shape: the height follows the width, but for
    /// the top and bottom edges, where the width follows the height.
    pub fn keep(&self, r: [i32; 4], edge: u32) -> [i32; 4] {
        let [l, t, right, b] = r;
        let ratio = self.ratio.max(1e-6);
        if edge == WMSZ_TOP || edge == WMSZ_BOTTOM {
            let h = f64::from(b - t);
            let w = (self.extra_w + (h - self.extra_h).max(1.0) * ratio).round() as i32;
            return [l, t, l + w, b];
        }
        let w = f64::from(right - l);
        let h = (self.extra_h + (w - self.extra_w).max(1.0) / ratio).round() as i32;
        if edge == WMSZ_TOPLEFT || edge == WMSZ_TOPRIGHT {
            [l, b - h, right, b]
        } else {
            [l, t, right, t + h]
        }
    }
}

/// Keeps the window to `aspect` while it's resized, or lets it be any shape (`None`).
/// The widget sets it every frame.
pub fn set_aspect(aspect: Option<Aspect>) {
    if let Ok(mut a) = ASPECT.lock() {
        *a = aspect;
    }
}

/// Keeps the window without any frame until told otherwise: winit writes the caption and
/// sizing styles back each time it changes the window (pinned, its level), which would
/// bring the shadow back, and leaves a 1-pixel strip of frame at the top.
/// `shell::set_frame_shown` changes what's there now.
pub(crate) fn set_frame_hidden(hidden: bool) {
    FRAMELESS.store(hidden, Ordering::Relaxed);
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
        WM_SIZING => {
            let aspect = ASPECT.lock().ok().and_then(|a| *a);
            if let Some(aspect) = aspect {
                // SAFETY: for WM_SIZING, lparam points at the window's proposed RECT,
                // which the handler may change in place.
                let r = unsafe { &mut *(lparam.0 as *mut windows::Win32::Foundation::RECT) };
                let [l, t, right, b] =
                    aspect.keep([r.left, r.top, r.right, r.bottom], wparam.0 as u32);
                *r = windows::Win32::Foundation::RECT {
                    left: l,
                    top: t,
                    right,
                    bottom: b,
                };
                return LRESULT(1);
            }
        }
        WM_STYLECHANGING if FRAMELESS.load(Ordering::Relaxed) && wparam.0 as i32 == GWL_STYLE.0 => {
            // SAFETY: for WM_STYLECHANGING, lparam points at a STYLESTRUCT, whose new
            // style the handler may change in place.
            let s = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
            s.styleNew = crate::shell::frameless(s.styleNew);
        }
        // The client area is the whole window: the proposed rect, left as it is.
        WM_NCCALCSIZE if FRAMELESS.load(Ordering::Relaxed) && wparam.0 != 0 => {
            return LRESULT(0);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shape_is_kept_from_any_edge() {
        let a = Aspect {
            ratio: 2.0,
            extra_w: 20.0,
            extra_h: 100.0,
        };
        // Wider from the right edge: taller at the bottom.
        assert_eq!(a.keep([0, 0, 420, 10], 2), [0, 0, 420, 300]);
        // From the top-left corner: the top moves, the bottom stays.
        assert_eq!(a.keep([0, 0, 420, 500], WMSZ_TOPLEFT), [0, 200, 420, 500]);
        // Taller from the bottom: wider to the right.
        assert_eq!(a.keep([0, 0, 10, 300], WMSZ_BOTTOM), [0, 0, 420, 300]);
    }
}
