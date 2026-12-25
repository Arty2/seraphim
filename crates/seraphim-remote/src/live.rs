//! Screens' live pictures, handed on from the app's encoder to the devices watching them.
//!
//! Each is made only while a device watches it ([`crate::Server::watched_live`]); what's
//! kept is a few seconds, for a device that joins or falls behind to start from.

use std::collections::HashMap;
use std::io::{self, Write as _};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use seraphim_core::remote::live::{FPS, Piece};

use crate::http::{Request, Response, write_open_head};
use crate::serve::{device, shown};
use crate::{Connection, Shared};

/// Where the live pictures are: their ids follow.
pub(crate) const LIVE: &str = "/live/";
/// How long a device waits for the first picture, or the next: starting the capture and
/// the encoder takes a moment.
const WAIT: Duration = Duration::from_secs(10);
/// How often it's checked that the device may still have it.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// How long one write may wait: a device further behind is let go, and asks again.
const PATIENCE: Duration = Duration::from_secs(5);

/// How many pictures behind the newest a device may be before it skips to the last that
/// stands on its own: half a second, about what the page plays off by going faster
/// (`web/live.js`, `BEHIND`). Fewer skips on every hiccup; more leaves a slow device late.
const LATE: u64 = FPS as u64 / 2;

/// What the app and the devices share of the live pictures.
#[derive(Default)]
pub(crate) struct Lives {
    pictures: Mutex<HashMap<String, Live>>,
    changed: Condvar,
    /// Who makes them, counted: one that's told to stop may still send a last piece.
    makers: AtomicU64,
}

#[derive(Default)]
struct Live {
    /// The codec and the film's head, once there.
    start: Option<Arc<(String, Vec<u8>)>>,
    /// How many times it started over: a device in an earlier run asks again.
    run: u64,
    /// From the start before last on, …
    pieces: Vec<Arc<[u8]>>,
    /// … the first one's number, …
    first: u64,
    /// … and that of the last that stands on its own.
    key: u64,
    /// The piece `start` came with: a device that skips it needs `start` again.
    described: u64,
    watching: usize,
    /// Who makes it now; none when nobody does.
    maker: Option<u64>,
}

impl Live {
    /// Kept while it's watched or made: a page opened again finds the film's head there.
    fn is_needed(&self) -> bool {
        self.watching > 0 || self.maker.is_some()
    }

    fn over(&mut self) {
        self.start = None;
        self.run += 1;
        self.first += self.pieces.len() as u64;
        self.key = self.first;
        self.pieces.clear();
    }

    fn add(&mut self, piece: Piece) {
        let mut bytes = piece.bytes;
        let described = piece.start.is_some();
        if let Some(s) = piece.start {
            if self.start.as_ref().is_some_and(|now| now.0 == s.codec) {
                // The same film, described anew: a browser takes that in the middle of it.
                // Ending it here would leave every device black for a moment.
                bytes = [s.bytes.as_slice(), &bytes].concat();
            } else {
                self.over();
            }
            self.start = Some(Arc::new((s.codec, s.bytes)));
        }
        if piece.key {
            // A device in the middle of the last run of pictures can still finish it.
            let old = (self.key - self.first) as usize;
            self.pieces.drain(..old);
            self.first = self.key;
            self.key = self.first + self.pieces.len() as u64;
        }
        if described {
            self.described = self.first + self.pieces.len() as u64;
        }
        self.pieces.push(bytes.into());
    }

    /// The film's head, for a device that wanted piece `next` and goes on from `from`, when
    /// it was described anew in between.
    fn missed(&self, next: u64, from: u64) -> Option<Arc<(String, Vec<u8>)>> {
        let missed = (next..from).contains(&self.described);
        self.start.clone().filter(|_| missed)
    }

    /// Where a device that wants piece `next` goes on from: there, or, too far behind, from
    /// the last that stands on its own.
    fn from(&self, next: u64) -> u64 {
        let newest = self.first + self.pieces.len() as u64;
        if next < self.first || (next < self.key && newest - next > LATE) {
            self.key
        } else {
            next
        }
    }
}

impl Lives {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Live>> {
        self.pictures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Lets every device waiting look again: the server stops.
    pub(crate) fn wake(&self) {
        // Taken and let go: a thread that looked before the server's stop was set is
        // waiting by now, so it hears this.
        drop(self.lock());
        self.changed.notify_all();
    }

    pub(crate) fn watched(&self) -> Vec<String> {
        let all = self.lock();
        let watched = all.iter().filter(|(_, l)| l.watching > 0);
        watched.map(|(id, _)| id.clone()).collect()
    }

    /// A new maker of `id`, instead of any before.
    pub(crate) fn make(&self, id: &str) -> u64 {
        let maker = self.makers.fetch_add(1, Ordering::Relaxed);
        let mut all = self.lock();
        let l = all.entry(id.to_owned()).or_default();
        l.over();
        l.maker = Some(maker);
        maker
    }

    pub(crate) fn add(&self, id: &str, maker: u64, piece: Piece) {
        if let Some(l) = self.lock().get_mut(id).filter(|l| l.maker == Some(maker)) {
            l.add(piece);
        }
        self.changed.notify_all();
    }

    pub(crate) fn over(&self, id: &str, maker: u64) {
        let mut all = self.lock();
        if let Some(l) = all.get_mut(id).filter(|l| l.maker == Some(maker)) {
            l.over();
            l.maker = None;
        }
        all.retain(|_, l| l.is_needed());
        drop(all);
        self.changed.notify_all();
    }
}

/// A device watching one, for as long as it does.
struct Watching<'a> {
    shared: &'a Shared,
    id: &'a str,
}

impl<'a> Watching<'a> {
    fn new(shared: &'a Shared, id: &'a str) -> Self {
        let mut all = shared.lives.lock();
        all.entry(id.to_owned()).or_default().watching += 1;
        drop(all);
        // The app starts the capture.
        (shared.wake)();
        Self { shared, id }
    }

    /// Waits for what `take` finds; none after [`WAIT`], or when the server stops.
    fn wait<T>(&self, mut take: impl FnMut(&Live) -> Option<T>) -> Option<T> {
        let until = Instant::now() + WAIT;
        let mut all = self.shared.lives.lock();
        loop {
            if self.shared.stopping() {
                return None;
            }
            if let Some(found) = all.get(self.id).and_then(&mut take) {
                return Some(found);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            all = self
                .shared
                .lives
                .changed
                .wait_timeout(all, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
}

impl Drop for Watching<'_> {
    fn drop(&mut self) {
        let mut all = self.shared.lives.lock();
        if let Some(l) = all.get_mut(self.id) {
            l.watching -= 1;
        }
        all.retain(|_, l| l.is_needed());
        drop(all);
        (self.shared.wake)();
    }
}

/// Sends a live picture for as long as the device may have it.
///
/// # Errors
///
/// When the device goes.
pub(crate) fn send(
    shared: &Shared,
    to: &mut Box<dyn Connection>,
    socket: &TcpStream,
    r: &Request,
) -> io::Result<()> {
    let id = &r.path[LIVE.len()..];
    let Some(who) = device(shared, r) else {
        return Response::status(401).write(to, false);
    };
    let may = || shown(&shared.lock(), who).is_some_and(|s| s.streams(id));
    if !may() {
        return Response::status(404).write(to, false);
    }
    let watching = Watching::new(shared, id);
    let Some((start, run, mut next)) =
        watching.wait(|l| Some((Arc::clone(l.start.as_ref()?), l.run, l.key)))
    else {
        return Response::status(503).write(to, false);
    };
    // It could have been covered while this waited.
    if !may() {
        return Response::status(404).write(to, false);
    }
    socket.set_write_timeout(Some(PATIENCE))?;
    let kind = format!("video/mp4; codecs=\"{}\"", start.0);
    write_open_head(to, &kind)?;
    to.write_all(&start.1)?;
    let mut checked = Instant::now();
    loop {
        // None: it started over, or stopped.
        let pieces = watching
            .wait(|l| {
                if l.run != run {
                    return Some(None);
                }
                let from = l.from(next);
                let new = l.pieces.get((from - l.first) as usize..)?;
                (!new.is_empty()).then(|| Some((l.missed(next, from), from, new.to_vec())))
            })
            .flatten();
        let Some((head, from, pieces)) = pieces else {
            return Ok(());
        };
        if checked.elapsed() >= CHECK_EVERY {
            if !may() {
                return Ok(());
            }
            checked = Instant::now();
        }
        next = from + pieces.len() as u64;
        if let Some(head) = head {
            to.write_all(&head.1)?;
        }
        to.write_all(&pieces.concat())?;
        to.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seraphim_core::remote::live::Start;

    fn piece(n: u8, key: bool, start: bool) -> Piece {
        Piece {
            start: start.then(|| Start {
                codec: "avc1.42c01f".into(),
                bytes: vec![n],
            }),
            key,
            bytes: vec![n],
        }
    }

    #[test]
    fn two_runs_of_pictures_are_kept() {
        let mut l = Live::default();
        l.add(piece(0, true, true));
        l.add(piece(1, false, false));
        assert_eq!((l.first, l.key, l.pieces.len()), (0, 0, 2));
        l.add(piece(2, true, false));
        l.add(piece(3, false, false));
        assert_eq!((l.first, l.key, l.pieces.len()), (0, 2, 4));
        l.add(piece(4, true, false));
        assert_eq!((l.first, l.key, l.pieces.len()), (2, 4, 3));
        assert_eq!(*l.pieces[2], [4]);
        // Described anew, it's the same film, with the description in it.
        let run = l.run;
        l.add(piece(5, true, true));
        assert_eq!((l.run, l.pieces.last().map(|p| p.len())), (run, Some(2)));
        // A device that skips that piece gets the description by itself.
        let at = l.described;
        assert!(l.missed(at, at + 1).is_some());
        assert!(l.missed(at, at).is_none() && l.missed(at + 1, at + 2).is_none());
        // Another codec: nothing before goes with what comes.
        let mut other = piece(5, true, true);
        other.start = Some(Start {
            codec: "avc1.42c028".into(),
            bytes: vec![5],
        });
        l.add(other);
        assert_eq!((l.first, l.key, l.pieces.len()), (6, 6, 1));
        assert_ne!(l.run, run);
    }

    #[test]
    fn a_late_device_skips_to_the_last_that_stands_alone() {
        let mut l = Live::default();
        l.add(piece(0, true, true));
        for n in 1..=LATE {
            l.add(piece(n as u8, false, false));
        }
        // Late, but nothing newer stands on its own.
        assert_eq!(l.from(0), 0);
        l.add(piece(0, true, false));
        assert_eq!(l.from(0), l.key);
        // A little behind: it finishes the run of pictures it's in.
        assert_eq!(l.from(l.key - 1), l.key - 1);
        assert_eq!(l.from(l.key + 1), l.key + 1);
        l.add(piece(0, true, false));
        assert_eq!(l.from(0), l.key);
    }

    #[test]
    fn one_told_to_stop_doesnt_end_the_next() {
        let all = Lives::default();
        let first = all.make("a");
        all.add("a", first, piece(0, true, true));
        let second = all.make("a");
        all.add("a", second, piece(1, true, true));
        all.add("a", first, piece(2, false, false));
        all.over("a", first);
        {
            let l = &all.lock()["a"];
            assert!(l.start.is_some());
            assert_eq!(l.pieces.len(), 1);
        };
        all.over("a", second);
        assert!(all.lock().is_empty());
    }
}
