//! The displays' small pictures, for the layout on a device's page.
//!
//! A device asks for each again and again, as often as it wants new ones; the app makes
//! only those asked for lately ([`crate::Server::watched_thumbs`]), and none is kept once
//! nobody asks.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use seraphim_core::remote::devices::DeviceId;
use seraphim_core::remote::picture::Picture;

use crate::Shared;
use crate::http::{Request, Response};
use crate::serve::{device, shown};

/// Where they are: the display's live picture's id follows, then `/` and how many a second
/// the device wants.
pub(crate) const THUMB: &str = "/thumb/";
/// The most a second: more would cost the PC much for little to see.
const MOST_FPS: u32 = 10;
/// How long after a device last asked for one it's still made: three of the slowest rate's
/// turns, so one late request doesn't stop the capture.
pub(crate) const WANTED_FOR: Duration = Duration::from_secs(3);

/// What the app and the devices share of them, by the live pictures' ids.
#[derive(Default)]
pub(crate) struct Thumbs(Mutex<HashMap<String, Thumb>>);

#[derive(Default)]
struct Thumb {
    picture: Option<Picture>,
    /// Who asked, when last, and how many a second they want.
    wanted: HashMap<DeviceId, (Instant, u32)>,
}

impl Thumbs {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Thumb>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The ones asked for lately, with the highest rate wanted; the others go.
    pub(crate) fn watched(&self) -> HashMap<String, u32> {
        let mut all = self.lock();
        for t in all.values_mut() {
            t.wanted.retain(|_, (at, _)| at.elapsed() < WANTED_FOR);
        }
        all.retain(|_, t| !t.wanted.is_empty());
        all.iter()
            .filter_map(|(id, t)| Some((id.clone(), t.wanted.values().map(|(_, fps)| *fps).max()?)))
            .collect()
    }

    /// A new picture for `id`, if it's still wanted.
    pub(crate) fn put(&self, id: &str, picture: Picture) {
        if let Some(t) = self.lock().get_mut(id) {
            t.picture = Some(picture);
        }
    }

    /// Device `who` wants `id`, `fps` a second: the newest one there is, and whether the app
    /// has to hear of it.
    fn want(&self, id: &str, who: DeviceId, fps: u32) -> (Option<Picture>, bool) {
        let mut all = self.lock();
        let t = all.entry(id.to_owned()).or_default();
        let before = t.wanted.insert(who, (Instant::now(), fps));
        let news = before.is_none_or(|(at, was)| was != fps || at.elapsed() >= WANTED_FOR);
        (t.picture.clone(), news)
    }
}

/// The newest small picture of a display, to a device that may have its live one; 304 when
/// the device has it already, 204 before there's one.
pub(crate) fn answer(shared: &Shared, r: &Request) -> Response {
    let Some(who) = device(shared, r) else {
        return Response::status(401);
    };
    let asked = r.path[THUMB.len()..].split_once('/');
    let Some((id, fps)) = asked.and_then(|(id, fps)| Some((id, fps.parse::<u32>().ok()?))) else {
        return Response::status(404);
    };
    if !shown(&shared.lock(), who).is_some_and(|s| s.streams(id)) {
        return Response::status(404);
    }
    let (picture, news) = shared.thumbs.want(id, who, fps.clamp(1, MOST_FPS));
    if news {
        (shared.wake)();
    }
    let Some(p) = picture else {
        return Response::new(204, "text/plain; charset=utf-8", []);
    };
    let tag = format!("\"{}\"", p.id());
    if r.header("if-none-match") == Some(&tag) {
        return Response::new(304, p.format.mime(), []);
    }
    Response::new(200, p.format.mime(), &*p.bytes).with("ETag", tag)
}
