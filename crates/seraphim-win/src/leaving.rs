//! Windows leave a display that disconnects, and come back with it.
//!
//! `seraphim_core::leaving` decides; here is a thread that watches where they are and
//! moves them, since an app that hangs would hold up whoever moves its windows.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use seraphim_core::leaving::{Keeper, RETURN_WAIT};
use seraphim_core::model::IRect;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::core::BOOL;

use crate::winlist;

/// How often the windows' places are noted: what moved in the last of these before its
/// display went returns to where it was before that.
const NOTE_EVERY: Duration = Duration::from_secs(2);

enum Told {
    Left(Vec<(String, IRect)>, Instant),
    Back(String, IRect),
}

/// Watches the windows until it's dropped.
#[derive(Debug)]
pub struct WindowKeeper {
    tell: Sender<Told>,
}

impl WindowKeeper {
    /// # Errors
    ///
    /// When Windows gives no thread.
    pub fn start() -> std::io::Result<Self> {
        let (tell, told) = channel();
        std::thread::Builder::new()
            .name("window-keeper".into())
            .spawn(move || keep(&told))?;
        Ok(Self { tell })
    }

    /// The displays `gone` (their keys, and where they were) went: what was on them goes
    /// to the main one in `wait`, unless they're back.
    pub fn left(&self, gone: Vec<(String, IRect)>, wait: Duration) {
        // The thread ends only with this.
        let _ = self.tell.send(Told::Left(gone, Instant::now() + wait));
    }

    /// The display `key` is back, at `screen`.
    pub fn back(&self, key: String, screen: IRect) {
        let _ = self.tell.send(Told::Back(key, screen));
    }
}

fn keep(told: &Receiver<Told>) {
    let mut keeper = Keeper::default();
    loop {
        // Only of a layout that stood still meanwhile: Windows moves them as it changes.
        let before = screens();
        let windows = winlist::placed_windows();
        let after = screens();
        if before == after && !before.is_empty() {
            act(&mut keeper, &windows);
            keeper.seen(before, windows);
        }
        let due = keeper
            .next_due()
            .map(|at| at.saturating_duration_since(Instant::now()));
        let wait = due.map_or(NOTE_EVERY, |d| d.min(NOTE_EVERY));
        match told.recv_timeout(wait) {
            Ok(Told::Left(gone, at)) => keeper.left(&gone, at),
            Ok(Told::Back(key, screen)) => {
                keeper.back(&key, screen, Instant::now() + RETURN_WAIT);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Makes the moves that are due.
fn act(keeper: &mut Keeper, windows: &[seraphim_core::leaving::Placed]) {
    // The main display always has the desktop's first pixel.
    let Some(main) = winlist::work_area(IRect::new(0, 0, 1, 1)) else {
        return;
    };
    let moves = keeper.due(Instant::now(), main, windows);
    if moves.is_empty() {
        return;
    }
    winlist::carry_out(&moves);
    keeper.moved(&moves, &winlist::placed_windows());
    tracing::info!(
        moved = moves.len(),
        "windows moved: their display disconnected, or is back"
    );
}

/// Where the displays are; duplicates count once.
fn screens() -> Vec<IRect> {
    extern "system" fn collect(_: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the `Vec` passed below, alive for the enumeration, and `r` the
        // display's rectangle, valid for this call.
        unsafe {
            let (out, r) = (&mut *(out.0 as *mut Vec<IRect>), *r);
            out.push(IRect::new(
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
            ))
        };
        BOOL(1)
    }
    let mut out: Vec<IRect> = Vec::new();
    // SAFETY: the callback only runs during this call, with `out` alive.
    let _ =
        unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut out as isize)) };
    out.sort_unstable_by_key(|r| (r.x, r.y));
    out
}
