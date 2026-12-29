//! What devices share, their camera or their screen, on its way to the players on the PC.
//!
//! A page whose device may share starts a run ([`Format`]), then sends its units, one body
//! after another. What's kept is a few seconds, for a player that starts or falls behind.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use seraphim_core::remote::devices::{DeviceId, Role};
use seraphim_core::remote::picture::{self, Picture};
use seraphim_core::remote::share::{self as wire, Format, Kind, Sends, Unit, units};
use serde::Deserialize;
use serde_json::json;

use crate::Shared;
use crate::http::{MAX_BODY, Request, Response};
use crate::serve::device;

/// Where the page sends it: `start`, `stop`, and `send/<run>/<what>`
/// ([`Sends`]) and `still/<run>`.
pub(crate) const SHARE: &str = "/share/";
const SEND: &str = "/share/send/";
const STILL: &str = "/share/still/";
/// The most kept of one device's, bytes: seconds of the best picture. Past it, all of it goes,
/// and the page is asked for a whole picture.
const MAX_KEPT: usize = 24 * 1024 * 1024;
/// Nothing for this long: the link is lost, or the page is gone. It sends all the time.
const LOST_AFTER: Duration = Duration::from_secs(3);
/// How far behind the newest a player may be, ms, before it skips to the last whole picture.
const LATE_MS: u32 = 700;
/// What keeping a unit takes besides its bytes, about: many tiny ones count too.
const UNIT_COST: usize = 128;

/// What a device shares now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareView {
    /// Another one each time it starts.
    pub run: u64,
    pub format: Format,
    /// Its camera, its screen or both; none before its first body.
    pub sends: Option<Sends>,
    /// Nothing has come for a while: the last picture stands still.
    pub lost: bool,
    /// A small picture of it, a second or so old.
    pub still: Option<Picture>,
}

struct Share {
    run: u64,
    format: Format,
    sends: Option<Sends>,
    kept: VecDeque<Arc<Unit>>,
    /// The number of the first one kept, …
    first: u64,
    /// … and that of the last whole picture; none while there's no use starting.
    whole: Option<u64>,
    bytes: usize,
    heard: Instant,
    still: Option<Picture>,
}

impl Share {
    fn cost(unit: &Unit) -> usize {
        unit.bytes.len() + UNIT_COST
    }

    fn next(&self) -> u64 {
        self.first + self.kept.len() as u64
    }

    fn at(&self, n: u64) -> Option<&Arc<Unit>> {
        self.kept
            .get(usize::try_from(n.checked_sub(self.first)?).ok()?)
    }

    fn add(&mut self, unit: Unit) {
        if unit.kind == Kind::Whole {
            // From the last one before this: a player in the middle of it can finish.
            while self.whole.is_some_and(|w| self.first < w)
                && let Some(u) = self.kept.pop_front()
            {
                self.first += 1;
                self.bytes -= Self::cost(&u);
            }
            self.whole = Some(self.next());
        }
        self.bytes += Self::cost(&unit);
        self.kept.push_back(Arc::new(unit));
        if self.bytes > MAX_KEPT {
            self.first = self.next();
            self.kept.clear();
            self.bytes = 0;
            self.whole = None;
        }
    }
}

/// What every device shares.
#[derive(Default)]
pub(crate) struct Shares {
    by_device: Mutex<(HashMap<DeviceId, Share>, u64)>,
    changed: Condvar,
}

impl Shares {
    fn lock(&self) -> MutexGuard<'_, (HashMap<DeviceId, Share>, u64)> {
        self.by_device
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A new run, in the place of any before.
    fn start(&self, id: DeviceId, format: Format) -> u64 {
        let mut s = self.lock();
        s.1 += 1;
        let run = s.1;
        let share = Share {
            run,
            format,
            sends: None,
            kept: VecDeque::new(),
            first: 0,
            whole: None,
            bytes: 0,
            heard: Instant::now(),
            still: None,
        };
        s.0.insert(id, share);
        drop(s);
        self.changed.notify_all();
        run
    }

    /// Changes run `run` of `id`; none when it's over.
    fn with<T>(&self, id: DeviceId, run: u64, f: impl FnOnce(&mut Share) -> T) -> Option<T> {
        let out = {
            let mut s = self.lock();
            let share = s.0.get_mut(&id).filter(|s| s.run == run)?;
            share.heard = Instant::now();
            f(share)
        };
        self.changed.notify_all();
        Some(out)
    }

    /// It shares nothing any more.
    pub fn end(&self, id: DeviceId) {
        self.lock().0.remove(&id);
        self.changed.notify_all();
    }

    /// Ends run `run` of `id`, and no later one; false when it's over already.
    fn end_run(&self, id: DeviceId, run: u64) -> bool {
        let mut s = self.lock();
        let is_on = s.0.get(&id).is_some_and(|s| s.run == run);
        if is_on {
            s.0.remove(&id);
        }
        drop(s);
        self.changed.notify_all();
        is_on
    }

    pub fn end_all(&self) {
        self.lock().0.clear();
        self.changed.notify_all();
    }

    pub fn view(&self, id: DeviceId) -> Option<ShareView> {
        let s = self.lock();
        s.0.get(&id).map(|s| ShareView {
            run: s.run,
            format: s.format,
            sends: s.sends,
            lost: s.heard.elapsed() >= LOST_AFTER,
            still: s.still.clone(),
        })
    }

    pub fn film(shares: &Arc<Self>, id: DeviceId) -> Option<Film> {
        let (run, format) = {
            let s = shares.lock();
            let share = s.0.get(&id)?;
            (share.run, share.format)
        };
        Some(Film {
            shares: Arc::clone(shares),
            id,
            run,
            film: wire::Film::new(format),
            next: None,
        })
    }
}

/// What a device shares, for one player, for as long as that run of it lasts.
pub struct Film {
    shares: Arc<Shares>,
    id: DeviceId,
    run: u64,
    film: wire::Film,
    /// The unit it's at; none before its first.
    next: Option<u64>,
}

impl std::fmt::Debug for Film {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Film").finish_non_exhaustive()
    }
}

impl Film {
    /// The same one, for another player.
    pub fn afresh(&self) -> Self {
        Self {
            shares: Arc::clone(&self.shares),
            id: self.id,
            run: self.run,
            film: self.film.afresh(),
            next: None,
        }
    }

    /// Which run it's of ([`ShareView::run`]).
    pub fn run(&self) -> u64 {
        self.run
    }

    /// Up to where it has gone, seconds: a player that's not late is there.
    pub fn end_secs(&self) -> f64 {
        self.film.end_ms() as f64 / 1000.0
    }

    /// What comes next, waiting for it up to `wait`: empty when nothing came. None once it's
    /// over.
    pub fn read(&mut self, wait: Duration) -> Option<Vec<u8>> {
        let until = Instant::now() + wait;
        let shares = Arc::clone(&self.shares);
        let mut s = shares.lock();
        loop {
            let share = s.0.get(&self.id).filter(|s| s.run == self.run)?;
            let end = share.next();
            let from = self.next.or(share.whole).filter(|n| *n < end);
            if let Some(from) = from {
                let units = self.take(share, from, end);
                // Written without the lock: the app looks at the shares each frame.
                drop(s);
                return Some(self.write(&units));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Some(Vec::new());
            }
            s = shares
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    /// Units `from` to `end`, each with whether it's past already; none that a later whole
    /// picture makes needless.
    fn take(&mut self, share: &Share, from: u64, end: u64) -> Vec<(Arc<Unit>, bool)> {
        let at = |n| share.at(n).map(|u| u.at_ms);
        let newest = at(end - 1);
        let late = |n| {
            let behind = newest.zip(at(n)).map(|(new, at)| new.wrapping_sub(at));
            // Sound may be a little newer than the picture after it.
            behind.is_some_and(|b| (LATE_MS..u32::MAX / 2).contains(&b))
        };
        let first = self.next.is_none();
        let behind = first || late(from) || from < share.first;
        let mut n = from;
        self.next = Some(end);
        if behind {
            // On from the last whole picture, unless it's in the middle of that one already.
            match share.whole {
                Some(w) => n = from.max(w),
                // Those it had to have are gone: nothing until there's a whole one.
                None if from < share.first => {
                    n = end;
                    self.next = None;
                }
                None => {}
            }
            self.film.skipped();
        }
        // The newest picture is the first in its own time.
        let last = (n..end)
            .rev()
            .find(|n| share.at(*n).is_some_and(|u| u.kind != Kind::Sound));
        (n..end)
            .filter_map(|n| {
                let past = behind && last.is_some_and(|last| n < last);
                Some((Arc::clone(share.at(n)?), past))
            })
            .collect()
    }

    fn write(&mut self, units: &[(Arc<Unit>, bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (unit, past) in units {
            let written = if *past {
                self.film.hurry(unit)
            } else {
                self.film.add(unit)
            };
            out.extend(written.unwrap_or_default());
        }
        out
    }
}

/// How long a body may be: more than a line of JSON only from a device that may share.
pub(crate) fn most(shared: &Shared, r: &Request) -> usize {
    let most = if r.path.starts_with(SEND) {
        wire::MAX_BODY
    } else if r.path.starts_with(STILL) {
        wire::MAX_STILL
    } else {
        return MAX_BODY;
    };
    if may(shared, r).is_ok() {
        most
    } else {
        MAX_BODY
    }
}

/// The device a request comes from, if it may share.
fn may(shared: &Shared, r: &Request) -> Result<DeviceId, u16> {
    let id = device(shared, r).ok_or(401u16)?;
    let role = shared.lock().devices.get(id).map(|d| d.role);
    if role == Some(Role::Share) {
        Ok(id)
    } else {
        Err(403)
    }
}

#[derive(Deserialize)]
struct Stop {
    run: u64,
}

pub(crate) fn answer(shared: &Shared, r: &Request) -> Response {
    match answered(shared, r) {
        Ok(a) => a,
        Err(status) => Response::status(status),
    }
}

fn answered(shared: &Shared, r: &Request) -> Result<Response, u16> {
    let own = |kind| if r.is_own(kind) { Ok(()) } else { Err(403u16) };
    let run = |prefix| {
        let run = r.path.strip_prefix(prefix)?;
        run.parse::<u64>().ok()
    };
    let path = r.path.as_str();
    if path == "/share/start" {
        own("application/json")?;
        let id = may(shared, r)?;
        let format = serde_json::from_slice::<Format>(&r.body).map_err(|_bad| 400u16)?;
        if !format.is_fine() {
            return Err(400);
        }
        // Under the lock the role changes under: one taken away since doesn't start it.
        let run = shared.change(|i| {
            let shares = i.devices.get(id).is_some_and(|d| d.role == Role::Share);
            shares.then(|| shared.shares.start(id, format))
        });
        let run = run.ok_or(403u16)?;
        tracing::info!(codec = ?format.codec, sound = format.sound, "remote: a device shares");
        return Ok(Response::json(200, &json!({ "run": run })));
    }
    if path == "/share/stop" {
        own("application/json")?;
        let id = may(shared, r)?;
        let stop = serde_json::from_slice::<Stop>(&r.body).map_err(|_bad| 400u16)?;
        // Both in one: the page may have started its next run meanwhile.
        shared.change(|_| shared.shares.end_run(id, stop.run));
        return Ok(Response::json(200, &json!({})));
    }
    if let Some(to) = path.strip_prefix(SEND) {
        own("application/octet-stream")?;
        let id = may(shared, r)?;
        let (run, what) = to.split_once('/').ok_or(404u16)?;
        let run = run.parse::<u64>().map_err(|_bad| 404u16)?;
        let sends = Sends::from_word(what).ok_or(404u16)?;
        let units = units(&r.body).ok_or(400u16)?;
        let took = shared.shares.with(id, run, |s| {
            for u in units {
                s.add(u);
            }
            let other = s.sends.replace(sends) != Some(sends);
            (s.whole.is_none(), other)
        });
        // Another page of this device's shares since, or it was stopped.
        let (whole, other) = took.ok_or(409u16)?;
        if other {
            (shared.wake)();
        }
        return Ok(Response::json(200, &json!({ "whole": whole })));
    }
    if let Some(run) = run(STILL) {
        own("image/jpeg")?;
        let id = may(shared, r)?;
        if !r.body.starts_with(&[0xFF, 0xD8, 0xFF]) || r.body.len() > wire::MAX_STILL {
            return Err(400);
        }
        let still = Picture::new(picture::Format::Jpeg, r.body.clone());
        shared
            .shares
            .with(id, run, |s| s.still = Some(still))
            .ok_or(409u16)?;
        (shared.wake)();
        return Ok(Response::json(200, &json!({})));
    }
    Err(404)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(kind: Kind, size: usize) -> Unit {
        Unit {
            kind,
            at_ms: 0,
            bytes: vec![1; size],
        }
    }

    #[test]
    fn a_late_stop_leaves_the_next_run_alone() {
        let shares = Shares::default();
        let mut devices = seraphim_core::remote::devices::Devices::default();
        let hash = seraphim_core::remote::devices::TokenHash::of("a");
        let id = devices.join("a", hash, 0, |_| false).unwrap();
        let format = Format {
            codec: wire::Codec::Vp8,
            width: 64,
            height: 36,
            sound: false,
        };
        let old = shares.start(id, format);
        let new = shares.start(id, format);
        assert!(!shares.end_run(id, old));
        assert_eq!(shares.view(id).map(|s| s.run), Some(new));
        assert!(shares.end_run(id, new));
        assert!(shares.view(id).is_none());
    }

    #[test]
    fn whats_kept_has_an_end_and_a_player_waits_for_a_whole_picture_after() {
        let shares = Arc::new(Shares::default());
        let mut devices = seraphim_core::remote::devices::Devices::default();
        let hash = seraphim_core::remote::devices::TokenHash::of("a");
        let id = devices.join("a", hash, 0, |_| false).unwrap();
        let format = Format {
            codec: wire::Codec::Vp8,
            width: 64,
            height: 36,
            sound: false,
        };
        let run = shares.start(id, format);
        let add = |u| shares.with(id, run, |s| s.add(u)).unwrap();
        let mut film = Shares::film(&shares, id).unwrap();
        add(unit(Kind::Whole, 1));
        assert!(!film.read(Duration::ZERO).unwrap().is_empty());
        // Tiny ones, that count for little by their bytes alone.
        let most = MAX_KEPT / UNIT_COST;
        for _ in 0..most {
            add(unit(Kind::Picture, 1));
        }
        let kept = shares.with(id, run, |s| (s.kept.len(), s.whole)).unwrap();
        assert!(kept.0 < most && kept.1.is_none(), "{kept:?}");
        add(unit(Kind::Picture, 1));
        assert_eq!(film.read(Duration::ZERO), Some(vec![]));
        add(unit(Kind::Picture, 1));
        assert_eq!(film.read(Duration::ZERO), Some(vec![]));
        add(unit(Kind::Whole, 1));
        assert!(!film.read(Duration::ZERO).unwrap().is_empty());
    }
}
