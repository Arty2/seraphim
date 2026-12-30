//! One connection: TLS, then requests until it closes.

use std::fmt::Write as _;
use std::io;
use std::net::{IpAddr, TcpStream};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use seraphim_core::control::{Envelope, Reply, VERSION};
use seraphim_core::remote::Refused;
use seraphim_core::remote::devices::{
    DeviceId, Reached, Role, TokenHash, browser_from_agent, name_from_agent, only_mirrors,
    says_something,
};
use seraphim_core::remote::state::State;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::{self, Bad, MAX_BODY, Method, Request, Response};
use crate::live::{self, LIVE};
use crate::share::{self, SHARE};
use crate::thumbs::{self, THUMB};
use crate::video::{self, VIDEO};
use crate::{Ask, Connection, REPLY_WAIT, Shared, Stood, since_epoch, unix_now};

/// How long one read or write may take: past it the device is gone.
pub(crate) const SOCKET_WAIT: Duration = Duration::from_secs(10);
/// How long a connection may sit between requests, and one request take to arrive.
const REQUEST_WAIT: Duration = Duration::from_secs(30);
/// How often an event stream says it's still there; the page takes three missed ones for
/// a lost connection (`web/app.js`, `QUIET_MS`).
const PING: Duration = Duration::from_secs(5);
/// The first byte of a TLS connection: a handshake record.
const TLS_HANDSHAKE: u8 = 0x16;
/// The session cookie.
const COOKIE: &str = "seraphim";
/// How long a device's cookie lasts: 400 days, the most browsers keep one.
const COOKIE_SECS: u64 = 400 * 24 * 3600;

/// Where the stills are: their ids follow.
const PICTURE: &str = "/picture/";

/// The page's files, in the exe: (path, type, bytes).
const FILES: &[(&str, &str, &[u8])] = &[
    (
        "/",
        "text/html; charset=utf-8",
        include_bytes!("../web/index.html"),
    ),
    (
        "/app.css",
        "text/css; charset=utf-8",
        include_bytes!("../web/app.css"),
    ),
    (
        "/app.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/app.js"),
    ),
    (
        "/face.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/face.js"),
    ),
    (
        "/video.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/video.js"),
    ),
    (
        "/live.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/live.js"),
    ),
    (
        "/share.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/share.js"),
    ),
    (
        "/thumbs.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/thumbs.js"),
    ),
    (
        "/debug.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/debug.js"),
    ),
    (
        "/qr.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/qr.js"),
    ),
    (
        "/draw.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/draw.js"),
    ),
    (
        "/worker.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/worker.js"),
    ),
    (
        "/icons.svg",
        "image/svg+xml",
        include_bytes!("../web/icons.svg"),
    ),
    (
        "/seraphim.svg",
        "image/svg+xml",
        include_bytes!("../../../assets/icon/seraphim.svg"),
    ),
    (
        "/manifest.webmanifest",
        "application/manifest+json",
        include_bytes!("../web/manifest.webmanifest"),
    ),
];

pub(crate) fn connection(shared: &Shared, socket: TcpStream, from: IpAddr) {
    let limits = socket
        .set_read_timeout(Some(SOCKET_WAIT))
        .and_then(|()| socket.set_write_timeout(Some(SOCKET_WAIT)))
        // Presses are small and wanted at once.
        .and_then(|()| socket.set_nodelay(true));
    if limits.is_err() {
        return;
    }
    // Its time limits, once TLS has the socket itself.
    let Ok(limits) = socket.try_clone() else {
        return;
    };
    let mut stream: Box<dyn Connection> = match &shared.secure {
        None => Box::new(socket),
        Some(tls) => {
            let mut first = [0u8; 1];
            match socket.peek(&mut first) {
                Ok(1) if first[0] == TLS_HANDSHAKE => match tls.accept(socket) {
                    Ok(s) => s,
                    Err(e) => {
                        // A browser closes the first try to show its warning.
                        tracing::debug!(error = %e, "remote: TLS not agreed");
                        return;
                    }
                },
                Ok(1) => {
                    to_https(socket);
                    return;
                }
                _ => return,
            }
        }
    };
    let mut rest = Vec::new();
    while !shared.stopping() {
        match Request::read(&mut stream, &mut rest, Instant::now() + REQUEST_WAIT, |r| {
            share::most(shared, r)
        }) {
            Ok(r) if r.method == Method::Get && r.path == "/events" => {
                // It ends when the device goes; an error only says so.
                let _ = events(shared, &mut *stream, &r, from);
                return;
            }
            Ok(r) if r.method == Method::Get && r.path.starts_with(LIVE) => {
                let _ = live::send(shared, &mut stream, &limits, &r);
                return;
            }
            Ok(r) if r.method == Method::Get && r.path.starts_with(VIDEO) => {
                if !matches!(video::send(shared, &mut stream, &limits, &r), Ok(true)) {
                    return;
                }
            }
            Ok(r) => {
                let answer = if r.method == Method::Get && r.path == "/network" {
                    network(shared, &r, limits.local_addr().map(|a| a.ip()).ok())
                } else {
                    answer(shared, &r, from)
                };
                if answer.write(&mut stream, r.keep).is_err() || !r.keep {
                    return;
                }
            }
            Err(Bad::Refused(status)) => {
                let _ = Response::status(status).write(&mut stream, false);
                return;
            }
            Err(Bad::Closed | Bad::Io(_)) => return,
        }
    }
}

/// The network this device reaches the PC on, `at` its address there; `{}` when it's not
/// known.
fn network(shared: &Shared, r: &Request, at: Option<IpAddr>) -> Response {
    if device(shared, r).is_none() {
        return Response::status(401);
    }
    let found = match at {
        Some(IpAddr::V4(at)) => (shared.network)(at),
        _ => None,
    };
    found.map_or_else(
        || Response::json(200, &json!({})),
        |n| Response::json(200, &json!(n)),
    )
}

/// An address typed without `https://`: sent on to it, and told nothing else.
fn to_https(mut socket: TcpStream) {
    let own = socket.local_addr().map(|a| a.to_string());
    let asked = Request::read(
        &mut socket,
        &mut Vec::new(),
        Instant::now() + SOCKET_WAIT,
        |_| MAX_BODY,
    );
    let host = asked
        .ok()
        .and_then(|r| r.header("host").map(str::to_owned))
        // It goes into a header: a name, an address and a port, nothing else.
        .filter(|h| {
            !h.is_empty()
                && h.len() <= 255
                && h.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-.:[]".contains(&b))
        })
        .or_else(|| own.ok());
    if let Some(host) = host {
        let _ = Response::status(302)
            .with("Location", format!("https://{host}/"))
            .write(&mut socket, false);
    }
}

/// The device a request comes from, if it's in.
pub(crate) fn device(shared: &Shared, r: &Request) -> Option<DeviceId> {
    shared.lock().devices.find(r.cookie(COOKIE)?)
}

/// The answer to a device that was disconnected on the PC, or comes from the address of
/// one: it waits there until it's let in. None for any other.
fn kept_out(shared: &Shared, r: &Request, from: IpAddr) -> Option<Response> {
    let token = r.cookie(COOKIE);
    let mut i = shared.lock();
    if !i.devices.keeps_out(token, from) {
        return None;
    }
    // Its address may be another by now.
    let moved = token.is_some_and(|t| i.devices.seen_at(t, from));
    i.unsaved |= moved;
    drop(i);
    if moved {
        (shared.wake)();
    }
    Some(Response::json(403, &json!({ "blocked": true })))
}

fn answer(shared: &Shared, r: &Request, from: IpAddr) -> Response {
    match (r.method, r.path.as_str()) {
        (Method::Get, "/words.json") => {
            Response::new(200, "application/json", shared.words.as_bytes())
        }
        // Whether this device is in, before it opens its events.
        (Method::Get, "/me") => match device(shared, r) {
            Some(_) => renewed(r, Response::json(200, &json!({}))),
            None => kept_out(shared, r, from).unwrap_or_else(|| Response::status(401)),
        },
        // The PC's clock, for the device to measure how far its own is off.
        (Method::Get, "/time") => Response::json(
            200,
            &json!({ "ms": u64::try_from(since_epoch().as_millis()).unwrap_or(u64::MAX) }),
        ),
        (Method::Get, path) if path.starts_with(PICTURE) => {
            picture(shared, r, &path[PICTURE.len()..])
        }
        (Method::Get, path) if path.starts_with(THUMB) => thumbs::answer(shared, r),
        (Method::Get, path) => FILES.iter().find(|(p, _, _)| *p == path).map_or_else(
            || Response::status(404),
            |(_, kind, bytes)| Response::new(200, kind, *bytes),
        ),
        (Method::Post, path) if path.starts_with(SHARE) => share::answer(shared, r),
        (Method::Post, _) if !r.is_from_page() => Response::status(403),
        (Method::Post, "/join") => join(shared, r, from),
        (Method::Post, path) => {
            let Some(id) = device(shared, r) else {
                return Response::status(401);
            };
            match path {
                "/leave" => {
                    shared.change(|i| {
                        i.devices.forget(id);
                        shared.shares.end(id);
                        i.unsaved = true;
                    });
                    Response::json(200, &json!({})).with("Set-Cookie", cookie("", 0))
                }
                "/name" => rename(shared, r, id),
                "/stand" => stand(shared, r, id),
                "/do" => carry_out(shared, r, id),
                _ => Response::status(404),
            }
        }
    }
}

/// A still, to a device in, if what it's sent of the show has it.
fn picture(shared: &Shared, r: &Request, id: &str) -> Response {
    let Some(device) = device(shared, r) else {
        return Response::status(401);
    };
    let found = {
        let i = shared.lock();
        shown(&i, device)
            .filter(|show| show.draws(id))
            .and_then(|_| i.pictures.get(id).cloned())
    };
    found.map_or_else(
        || Response::status(404),
        |p| Response::new(200, p.format.mime(), &*p.bytes),
    )
}

fn cookie(token: &str, seconds: u64) -> String {
    format!("{COOKIE}={token}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={seconds}")
}

/// A device's cookie lasts from its latest visit.
fn renewed(r: &Request, answer: Response) -> Response {
    match r.cookie(COOKIE) {
        Some(token) => answer.with("Set-Cookie", cookie(token, COOKIE_SECS)),
        None => answer,
    }
}

#[derive(Deserialize)]
struct Join {
    pin: String,
    /// What a device that isn't a browser calls itself (docs/devices-protocol.md).
    #[serde(default)]
    name: Option<String>,
}

/// The answer to a wrong PIN, or to any while its address has to wait.
fn check_pin(shared: &Shared, pin: &str, from: IpAddr) -> Option<Response> {
    let now = shared.uptime();
    let mut i = shared.lock();
    let wait = i.attempts.wait(from, now);
    if wait > 0 {
        // The right PIN too: else the wait would tell which one it is.
        return Some(Response::json(429, &json!({ "wait": wait })));
    }
    if !i.pin.matches(pin) {
        let wait = i.attempts.wrong(from, now);
        tracing::info!(wait, "remote: wrong PIN");
        return Some(Response::json(403, &json!({ "wait": wait })));
    }
    i.attempts.right(from);
    None
}

fn join(shared: &Shared, r: &Request, from: IpAddr) -> Response {
    // Before the PIN is looked at, so it isn't told whether that was right.
    if let Some(refused) = kept_out(shared, r, from) {
        if shared.says("kept out") {
            tracing::info!("remote: a disconnected device tried to join");
        }
        return refused;
    }
    let Ok(asked) = serde_json::from_slice::<Join>(&r.body) else {
        return Response::status(400);
    };
    let mut bytes = [0u8; 16];
    if let Err(e) = (shared.random)(&mut bytes) {
        if shared.says("no randomness") {
            tracing::error!(error = %e, "remote: no randomness, nobody can join");
        }
        return Response::status(503);
    }
    let token = bytes.iter().fold(String::with_capacity(32), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    });
    if let Some(refused) = check_pin(shared, &asked.pin, from) {
        return refused;
    }
    // In already (the link opened again): the same device, not another one.
    if device(shared, r).is_some() {
        return renewed(r, Response::json(200, &json!({})));
    }
    let own = asked.name.as_deref().filter(|n| says_something(n));
    let name = own.unwrap_or_else(|| name_from_agent(r.header("user-agent").unwrap_or_default()));
    let joined = shared.change(|i| {
        i.unsaved = true;
        let streams = &i.streams;
        let connected = |id| streams.contains_key(&id);
        let hash = TokenHash::of(&token);
        let id = (i.devices).join(name, hash, unix_now(), connected);
        // Known from now on, should it be disconnected before its events open.
        i.devices.seen_at(&token, from);
        if let Some(id) = id
            && only_mirrors(r.header("user-agent").unwrap_or_default())
        {
            i.devices.set_mirrors_only(id);
        }
        id
    });
    if joined.is_none() {
        if shared.says("full") {
            tracing::warn!("remote: a device can't join, the list is full");
        }
        return Response::json(503, &json!({ "full": true }));
    }
    tracing::info!("remote: a device joined");
    Response::json(200, &json!({})).with("Set-Cookie", cookie(&token, COOKIE_SECS))
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

/// A device's new name for itself, unless the PC gave it one.
fn rename(shared: &Shared, r: &Request, id: DeviceId) -> Response {
    let asked = serde_json::from_slice::<Name>(&r.body);
    let Some(Name { name }) = asked.ok().filter(|n| says_something(&n.name)) else {
        return Response::status(400);
    };
    let is_renamed = shared.change(|i| {
        let is_renamed = i.devices.rename_itself(id, &name);
        i.unsaved |= is_renamed;
        is_renamed
    });
    if is_renamed {
        Response::json(200, &json!({}))
    } else {
        Response::json(403, &json!({ "named": true }))
    }
}

#[derive(Deserialize)]
struct Stands {
    portrait: bool,
}

/// How a device stands, for the app to turn its virtual screen.
fn stand(shared: &Shared, r: &Request, id: DeviceId) -> Response {
    let Ok(Stands { portrait }) = serde_json::from_slice(&r.body) else {
        return Response::status(400);
    };
    shared.change(|i| {
        if let Some(first) = i.devices.stand(id, portrait) {
            i.unsaved = true;
            // Turned twice before the app looks, it's still the first time.
            let stood = i.stood.entry(id).or_insert(Stood { portrait, first });
            stood.portrait = portrait;
        }
    });
    Response::json(200, &json!({}))
}

/// A Control device's request, as `seraphim-cli` sends them, handed to the app.
fn carry_out(shared: &Shared, r: &Request, id: DeviceId) -> Response {
    let refused = |status, why: String| Response::json(status, &json!(Reply::failed(why)));
    let role = shared.lock().devices.get(id).map(|d| d.role);
    if role != Some(Role::Control) {
        return refused(403, "this device only watches".into());
    }
    let request = match serde_json::from_slice::<Envelope>(&r.body) {
        Ok(e) if e.version == VERSION => e.request,
        Ok(_) => return refused(400, "another version of the request format".into()),
        Err(e) => return refused(400, format!("not a request: {e}")),
    };
    let open = || {
        let shut = shared.lock().state.is_shut_to(&request);
        (!shut).then_some(()).ok_or(Refused::Shut)
    };
    if let Err(why) = seraphim_core::remote::check(&request).and_then(|()| open()) {
        if shared.says("refused") {
            tracing::warn!(error = %why, "remote: request refused");
        }
        return refused(403, why.to_string());
    }
    let (tx, rx) = channel();
    let sent = {
        let asks = shared
            .asks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        asks.send(Ask {
            device: id,
            request,
            since: Instant::now(),
            reply: tx,
        })
    };
    if sent.is_err() {
        return refused(503, "Seraphim is closing".into());
    }
    (shared.wake)();
    match rx.recv_timeout(REPLY_WAIT) {
        Ok(reply) => Response::json(200, &json!(reply)),
        Err(_) => refused(503, "Seraphim didn't answer".into()),
    }
}

/// Counts a device's open event streams: it's connected while there's one.
struct Stream<'a> {
    shared: &'a Shared,
    id: DeviceId,
}

impl<'a> Stream<'a> {
    fn open(shared: &'a Shared, id: DeviceId, reached: Reached, token: &str) -> Self {
        shared.change(|i| {
            i.unsaved |= i.devices.seen_at(token, reached.address);
            i.reached.insert(id, reached);
            *i.streams.entry(id).or_default() += 1;
            if let Some(d) = i.devices.get_mut(id) {
                d.last_seen = unix_now();
                i.unsaved = true;
            }
        });
        Self { shared, id }
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        self.shared.change(|i| {
            if let Some(n) = i.streams.get_mut(&self.id) {
                *n -= 1;
                if *n == 0 {
                    i.streams.remove(&self.id);
                    i.reached.remove(&self.id);
                }
            }
            if let Some(d) = i.devices.get_mut(self.id) {
                d.last_seen = unix_now();
                i.unsaved = true;
            }
        });
    }
}

/// The show as a device's role gets it; none for one that was disconnected.
pub(crate) fn shown(i: &crate::Inner, id: DeviceId) -> Option<std::borrow::Cow<'_, State>> {
    use std::borrow::Cow;
    let d = i.devices.get(id).filter(|d| !d.is_blocked())?;
    Some(match d.role {
        Role::Control => Cow::Borrowed(&*i.state),
        Role::Watch => Cow::Owned(i.state.for_watch(d.screen.as_deref())),
        // The page's colors, and nothing of the show.
        Role::Share => Cow::Owned(State {
            version: i.state.version,
            utc_offset_secs: i.state.utc_offset_secs,
            colors: i.state.colors.clone(),
            ..State::default()
        }),
    })
}

/// What one device sees now: itself, and the show.
fn view(i: &crate::Inner, id: DeviceId) -> Option<Value> {
    let d = i.devices.get(id)?;
    let show = json!(shown(i, id)?);
    Some(json!({
        "me": {
            "name": d.name,
            // Until the PC gives it a name.
            "may_rename": d.may_rename(),
            "role": d.role,
            // Every device is; for the programs that look at it.
            "remembered": true,
            "flash": i.flashes.get(&id).copied().unwrap_or(0),
            // What it shares is on a display now.
            "live": i.live_shares.contains(&id),
            // How it puts its screen and its camera together.
            "layout": d.layout,
            "address": i.reached.get(&id).map(|r| r.address),
            "server": env!("CARGO_PKG_VERSION"),
        },
        "show": show,
    }))
}

/// The show's state for as long as the device stays: whole, after every change it can
/// see.
fn events(shared: &Shared, to: &mut dyn Connection, r: &Request, from: IpAddr) -> io::Result<()> {
    let mut to = to;
    let Some(id) = device(shared, r) else {
        return Response::status(401).write(&mut to, false);
    };
    let reached = Reached {
        browser: browser_from_agent(r.header("user-agent").unwrap_or_default()),
        address: from,
    };
    let token = r.cookie(COOKIE).unwrap_or_default();
    // One that joined before it was known for what it is.
    if only_mirrors(r.header("user-agent").unwrap_or_default()) {
        shared.change(|i| i.unsaved |= i.devices.set_mirrors_only(id));
    }
    let _open = Stream::open(shared, id, reached, token);
    http::write_events_head(&mut to)?;
    let mut sent = None;
    let mut last = None;
    // Counted from the last word sent, not the last change: those it isn't told of (another
    // screen's) would otherwise hold the pings back until it takes the link for lost.
    let mut said = Instant::now();
    loop {
        // The whole wait under one lock would miss nothing, but writing must not hold it.
        let next = {
            let mut i = shared.lock();
            let until = said + PING;
            while last == Some(i.revision) && !shared.stopping() {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                i = shared
                    .changed
                    .wait_timeout(i, left)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0;
            }
            if shared.stopping() {
                return Ok(());
            }
            if last == Some(i.revision) {
                None
            } else {
                last = Some(i.revision);
                let blocked = i.devices.get(id).is_some_and(|d| d.is_blocked());
                Some(view(&i, id).ok_or(blocked))
            }
        };
        match next {
            // Disconnected on the PC, or forgotten: the page goes back to the PIN.
            Some(Err(blocked)) => {
                let why = json!({ "blocked": blocked });
                to.write_all(format!("event: gone\ndata: {why}\n\n").as_bytes())?;
                return to.flush();
            }
            Some(Ok(v)) => {
                let text = v.to_string();
                if sent.as_ref() != Some(&text) {
                    to.write_all(format!("event: state\ndata: {text}\n\n").as_bytes())?;
                    to.flush()?;
                    sent = Some(text);
                    said = Instant::now();
                }
            }
            None => {}
        }
        if said.elapsed() >= PING {
            to.write_all(b"event: ping\ndata: {}\n\n")?;
            to.flush()?;
            said = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FILES;

    /// One it doesn't know would be missing from the page it keeps.
    #[test]
    fn the_worker_keeps_every_file() {
        let worker = include_str!("../web/worker.js");
        let list = worker.split("const FILES = [").nth(1).unwrap();
        let mut kept: Vec<&str> = list
            .split(']')
            .next()
            .unwrap()
            .split('"')
            .skip(1)
            .step_by(2)
            .collect();
        let mut files: Vec<&str> = FILES
            .iter()
            .map(|(p, _, _)| *p)
            .filter(|p| *p != "/worker.js")
            .collect();
        files.push("/words.json");
        kept.sort_unstable();
        files.sort_unstable();
        assert_eq!(kept, files);
    }
}
