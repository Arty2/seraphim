//! The server over real sockets: joining, the PIN's limits, roles, events and stopping.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use seraphim_core::control::{Reply, Request, Switch};
use seraphim_core::remote::devices::{Devices, MAX_DEVICES, Role};
use seraphim_core::remote::devices::{Layout, Place};
use seraphim_core::remote::live::{Piece, Start};
use seraphim_core::remote::picture::{Format, Picture};
use seraphim_core::remote::share::Sends;
use seraphim_core::remote::state::{
    MediaKind, MediaState, PatternChoice, ScreenState, State, Tell,
};
use seraphim_core::settings::{ImageFit, MediaFlip};
use seraphim_core::show::{Media, Screen};
use seraphim_remote::{Config, Connection, Secure, Server, Stood};

const WAIT: Duration = Duration::from_secs(5);

fn config() -> Config {
    let next = AtomicU8::new(1);
    Config {
        port: 0,
        local_only: true,
        secure: None,
        // Different each time, the same every run.
        random: Box::new(move |b| {
            for x in b {
                *x = next.fetch_add(1, Ordering::Relaxed);
            }
            Ok(())
        }),
        devices: Devices::default(),
        words: HashMap::from([("remote-title".into(), "Seraphim".into())]),
        network: Box::new(|at| {
            at.is_loopback().then(|| seraphim_remote::Network {
                name: Some("Foyer".into()),
                wifi: true,
                speed: Some(866_000_000),
            })
        }),
        wake: Box::new(|| ()),
    }
}

fn start() -> Server {
    Server::start(config()).unwrap()
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Answer {
    fn cookie(&self) -> String {
        let line = self
            .head
            .lines()
            .find(|l| l.starts_with("Set-Cookie: "))
            .unwrap();
        line["Set-Cookie: ".len()..]
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    }
}

fn open(server: &Server) -> TcpStream {
    open_port(server.port())
}

fn open_port(port: u16) -> TcpStream {
    let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(WAIT)).unwrap();
    s
}

fn send(server: &Server, raw: &str) -> Answer {
    send_port(server.port(), raw)
}

fn send_port(port: u16, raw: &str) -> Answer {
    let mut s = open_port(port);
    s.write_all(raw.as_bytes()).unwrap();
    let mut text = String::new();
    s.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    Answer {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        head: head.to_owned(),
        body: body.to_owned(),
    }
}

fn get(server: &Server, path: &str, cookie: &str) -> Answer {
    send(
        server,
        &format!(
            "GET {path} HTTP/1.1\r\nHost: pc\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"
        ),
    )
}

fn post_text(origin: &str, path: &str, cookie: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: pc\r\nOrigin: {origin}\r\nCookie: {cookie}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn post_from(server: &Server, origin: &str, path: &str, cookie: &str, body: &str) -> Answer {
    send(server, &post_text(origin, path, cookie, body))
}

fn post(server: &Server, path: &str, cookie: &str, body: &str) -> Answer {
    post_from(server, "https://pc", path, cookie, body)
}

fn join(server: &Server) -> String {
    let a = post(
        server,
        "/join",
        "",
        &format!(r#"{{"pin":"{}"}}"#, server.pin()),
    );
    assert_eq!(a.status, 200);
    a.cookie()
}

/// A PIN that isn't this one.
fn wrong(server: &Server) -> &'static str {
    if server.pin().matches("1111") {
        "2222"
    } else {
        "1111"
    }
}

/// An open event stream, read as far as asked.
struct Events(TcpStream, String);

impl Events {
    fn open(server: &Server, cookie: &str) -> Self {
        let mut s = open(server);
        write!(
            s,
            "GET /events HTTP/1.1\r\nHost: pc\r\nCookie: {cookie}\r\n\r\n"
        )
        .unwrap();
        Self(s, String::new())
    }

    /// Reads until `wanted` comes; everything before it is dropped.
    fn until(&mut self, wanted: &str) -> String {
        let deadline = Instant::now() + WAIT;
        let mut buf = [0u8; 4096];
        loop {
            if let Some(at) = self.1.find(wanted) {
                let end = self.1[at..].find("\n\n").map_or(self.1.len(), |e| at + e);
                return self.1.drain(..end).collect();
            }
            assert!(Instant::now() < deadline, "no {wanted:?} in {:?}", self.1);
            let n = self.0.read(&mut buf).unwrap();
            assert!(n > 0, "closed before {wanted:?}: {:?}", self.1);
            self.1.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
    }
}

/// Waits for something another thread does.
fn eventually(what: &str, mut is: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !is() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// No screen here has media.
struct NoMedia;
impl Tell for NoMedia {
    fn media(&self, _: &Screen, _: bool) -> MediaState {
        unreachable!("no media")
    }
    fn pattern(&self, _: seraphim_core::patterns::Pattern) -> Option<String> {
        None
    }
}

fn show(message: &str) -> State {
    let s = Screen {
        message: message.into(),
        ..Screen::default()
    };
    let screen = |id: &str, key: &str, s: &Screen| {
        ScreenState::new(
            id.into(),
            key.into(),
            "Name".into(),
            (1920, 1080),
            s,
            &NoMedia,
        )
    };
    // A display is open because the audience sees it.
    let open = |s: ScreenState| ScreenState {
        open: true,
        audience: true,
        ..s
    };
    State {
        screens: vec![
            open(screen("ID-ONE", "1", &s)),
            open(screen("ID-TWO", "2", &Screen::default())),
        ],
        ..State::default()
    }
}

#[test]
fn the_page_is_open_and_the_show_is_not() {
    let s = start();
    for path in [
        "/",
        "/app.js",
        "/share.js",
        "/worker.js",
        "/app.css",
        "/face.js",
        "/draw.js",
        "/icons.svg",
        "/words.json",
    ] {
        let a = get(&s, path, "");
        assert_eq!(a.status, 200, "{path}");
        assert!(a.head.contains("Content-Security-Policy"), "{path}");
        assert!(
            a.head.contains("Cross-Origin-Resource-Policy: same-origin"),
            "{path}"
        );
        assert!(!a.body.is_empty(), "{path}");
    }
    assert_eq!(get(&s, "/events", "").status, 401);
    assert_eq!(get(&s, "/me", "seraphim=0123").status, 401);
    assert_eq!(post(&s, "/do", "", "{}").status, 401);
    assert_eq!(get(&s, "/../Cargo.toml", "").status, 404);
}

#[test]
fn the_pin_lets_a_device_in_and_a_new_pin_keeps_it() {
    let s = start();
    let a = post(&s, "/join", "", &format!(r#"{{"pin":"{}"}}"#, s.pin()));
    assert_eq!(a.status, 200);
    for part in ["Secure", "HttpOnly", "SameSite=Strict", "Max-Age="] {
        assert!(a.head.contains(part), "{part} in {}", a.head);
    }
    assert!(s.unsaved_devices().is_some());
    assert!(s.unsaved_devices().is_none());
    let old = s.pin();
    s.new_pin().unwrap();
    assert_ne!(s.pin(), old);
    assert_eq!(get(&s, "/me", &a.cookie()).status, 200);
    // The PC's network is for those who joined.
    assert_eq!(get(&s, "/network", "seraphim=0123").status, 401);
    let network = get(&s, "/network", &a.cookie());
    assert_eq!(network.status, 200);
    assert!(network.body.contains("Foyer"));
    assert_eq!(
        post(&s, "/join", "", &format!(r#"{{"pin":"{old}"}}"#)).status,
        403
    );
    // The link opened again by a device that's in: still one device.
    assert_eq!(
        post(
            &s,
            "/join",
            &a.cookie(),
            &format!(r#"{{"pin":"{}"}}"#, s.pin())
        )
        .status,
        200
    );
    assert_eq!(s.devices().len(), 1);
}

#[test]
fn a_device_may_say_its_name() {
    let s = start();
    let joins = |cookie: &str, name: &str| {
        let pin = s.pin();
        let body = format!(r#"{{"pin":"{pin}","name":{name}}}"#);
        let a = post(&s, "/join", cookie, &body);
        assert_eq!(a.status, 200, "{name}");
        a.cookie()
    };
    let first = joins("", r#""Companion""#);
    joins("", r#"" FOH\nCompanion ""#);
    // Nothing in it: named from its browser, as without one.
    joins("", r#"" \t ""#);
    joins("", "null");
    let names = || s.devices().into_iter().map(|d| d.name).collect::<Vec<_>>();
    assert_eq!(names(), ["Companion", "FOH Companion", "Device", "Device"]);
    // Renamed on the PC, it keeps that name when it joins again.
    s.rename(s.devices()[0].id, "Stage left");
    let again = format!(r#"{{"pin":"{}","name":"Companion"}}"#, s.pin());
    assert_eq!(post(&s, "/join", &first, &again).status, 200);
    assert_eq!(names()[0], "Stage left");
}

#[test]
fn a_device_names_itself_until_the_pc_does() {
    let s = start();
    let cookie = join(&s);
    let id = s.devices()[0].id;
    let name = |to: &str| post(&s, "/name", &cookie, &format!(r#"{{"name":"{to}"}}"#));
    assert_eq!(name("Lectern").status, 200);
    assert_eq!(s.devices()[0].name, "Lectern");
    assert!(s.unsaved_devices().is_some());
    assert_eq!(name(" ").status, 400);
    assert_eq!(post(&s, "/name", "", r#"{"name":"Nobody"}"#).status, 401);
    // Left as it was on the PC, it's still the device's to change.
    s.rename(id, "Lectern");
    assert_eq!(name("Wall").status, 200);
    let mut stream = Events::open(&s, &cookie);
    let told = stream.until("event: state");
    assert!(told.contains(r#""name":"Wall""#) && told.contains(r#""may_rename":true"#));
    // The PC's name is told at once, and stays.
    s.rename(id, "Stage left");
    let told = stream.until("event: state");
    assert!(told.contains(r#""name":"Stage left""#) && told.contains(r#""may_rename":false"#));
    let refused = name("Wall");
    assert_eq!(
        (refused.status, refused.body.as_str()),
        (403, r#"{"named":true}"#)
    );
    assert_eq!(s.devices()[0].name, "Stage left");
}

#[test]
fn a_device_says_how_it_stands() {
    let s = start();
    let cookie = join(&s);
    let id = s.devices()[0].id;
    let stood = |portrait, first| Stood { portrait, first };
    let stand = |body: &str| post(&s, "/stand", &cookie, body).status;
    assert_eq!(s.devices()[0].portrait, None);
    assert_eq!(stand(r#"{"portrait":true}"#), 200);
    assert_eq!(s.devices()[0].portrait, Some(true));
    assert_eq!(s.stood(), [(id, stood(true, true))].into());
    // Said again, it's no news.
    assert_eq!(stand(r#"{"portrait":true}"#), 200);
    assert!(s.stood().is_empty());
    assert_eq!(stand(r#"{"portrait":false}"#), 200);
    assert_eq!(s.stood(), [(id, stood(false, false))].into());
    assert_eq!(stand(r#"{"portrait":"yes"}"#), 400);
    assert_eq!(post(&s, "/stand", "", r#"{"portrait":true}"#).status, 401);
}

#[test]
fn three_wrong_pins_make_the_right_one_wait() {
    let s = start();
    let bad = format!(r#"{{"pin":"{}"}}"#, wrong(&s));
    assert_eq!(post(&s, "/join", "", &bad).body, r#"{"wait":0}"#);
    assert_eq!(post(&s, "/join", "", &bad).status, 403);
    assert_eq!(post(&s, "/join", "", &bad).body, r#"{"wait":60}"#);
    let right = format!(r#"{{"pin":"{}"}}"#, s.pin());
    assert_eq!(post(&s, "/join", "", &right).status, 429);
    assert!(s.devices().is_empty());
}

#[test]
fn a_full_list_says_so_and_not_a_wrong_pin() {
    let s = start();
    let right = format!(r#"{{"pin":"{}"}}"#, s.pin());
    for _ in 0..MAX_DEVICES {
        assert_eq!(post(&s, "/join", "", &right).status, 200);
    }
    let a = post(&s, "/join", "", &right);
    assert_eq!((a.status, a.body.as_str()), (503, r#"{"full":true}"#));
    assert_eq!(s.devices().len(), MAX_DEVICES);
}

#[test]
fn another_site_cant_join_or_ask() {
    let s = start();
    let right = format!(r#"{{"pin":"{}"}}"#, s.pin());
    assert_eq!(
        post_from(&s, "https://evil.example", "/join", "", &right).status,
        403
    );
    let cookie = join(&s);
    s.set_role(s.devices()[0].id, Role::Control);
    let panic = r#"{"version":1,"command":"panic","state":"on"}"#;
    assert_eq!(post_from(&s, "null", "/do", &cookie, panic).status, 403);
    assert!(s.asks().is_empty());
}

#[test]
fn ophanim_only_mirrors() {
    let s = start();
    let agent = "Content-Type: application/json\r\nUser-Agent: Ophanim/0.4.5\r\n";
    let pin = format!(r#"{{"pin":"{}"}}"#, s.pin());
    let text = post_text("https://pc", "/join", "", &pin);
    let text = text.replace("Content-Type: application/json\r\n", agent);
    assert_eq!(send(&s, &text).status, 200);
    let d = &s.devices()[0];
    assert!(d.mirrors_only);
    for role in [Role::Share, Role::Control] {
        s.set_role(d.id, role);
        assert_eq!(s.devices()[0].role, Role::Watch);
    }
}

#[test]
fn only_control_asks_and_only_for_the_show() {
    let s = start();
    let cookie = join(&s);
    let panic = r#"{"version":1,"command":"panic","state":"on"}"#;
    assert_eq!(
        post(&s, "/do", &cookie, panic).status,
        403,
        "joins as Watch"
    );
    s.set_role(s.devices()[0].id, Role::Control);
    assert_eq!(
        post(&s, "/do", &cookie, r#"{"version":1,"command":"quit"}"#).status,
        403
    );
    assert_eq!(post(&s, "/do", &cookie, "not json").status, 400);
    assert!(s.asks().is_empty());
    let port = s.port();
    std::thread::scope(|scope| {
        let asked =
            scope.spawn(|| send_port(port, &post_text("https://pc", "/do", &cookie, panic)));
        let mut asks = Vec::new();
        eventually("the app hears of it", || {
            asks.extend(s.asks());
            !asks.is_empty()
        });
        let ask = asks.remove(0);
        assert_eq!(ask.request, Request::Panic { state: Switch::On });
        ask.answer(Reply::ok());
        let a = asked.join().unwrap();
        assert_eq!(a.status, 200);
        assert!(a.body.contains(r#""ok":true"#));
    });
}

#[test]
fn a_request_told_it_failed_isnt_carried_out_later() {
    let s = start();
    let cookie = join(&s);
    s.set_role(s.devices()[0].id, Role::Control);
    let panic = r#"{"version":1,"command":"panic","state":"toggle"}"#;
    // The app is busy: nobody takes the request.
    assert_eq!(post(&s, "/do", &cookie, panic).status, 503);
    assert!(s.asks().is_empty());
}

#[test]
fn a_request_waiting_when_control_is_taken_away_isnt_carried_out() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let wakes = std::sync::Arc::new(AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&wakes);
    let s = Server::start(Config {
        wake: Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }),
        ..config()
    })
    .unwrap();
    let cookie = join(&s);
    let id = s.devices()[0].id;
    s.set_role(id, Role::Control);
    let before = wakes.load(Ordering::SeqCst);
    let panic = r#"{"version":1,"command":"panic","state":"on"}"#;
    let port = s.port();
    std::thread::scope(|scope| {
        let asked =
            scope.spawn(|| send_port(port, &post_text("https://pc", "/do", &cookie, panic)));
        eventually("the app is told of it", || {
            wakes.load(Ordering::SeqCst) > before
        });
        s.set_role(id, Role::Watch);
        assert!(s.asks().is_empty());
        assert_eq!(asked.join().unwrap().status, 503);
    });
}

#[test]
fn events_follow_the_show_the_role_and_a_disconnect() {
    let s = start();
    s.publish(show("Welcome"));
    let cookie = join(&s);
    let mut e = Events::open(&s, &cookie);
    let first = e.until("Welcome");
    assert!(first.contains("text/event-stream"));
    assert!(first.contains(r#""role":"watch""#));
    assert!(!first.contains("ID-ONE") && !first.contains("ID-TWO"));
    let id = s.devices()[0].id;
    assert!(s.devices()[0].connected);
    s.publish(show("Goodbye"));
    e.until("Goodbye");
    // The other screen, with nothing on it.
    s.set_screen(id, Some("ID-TWO".into()));
    let two = e.until(r#""key":"2""#);
    assert!(!two.contains("Goodbye"));
    s.set_role(id, Role::Control);
    e.until(r#""role":"control""#);
    s.flash(id);
    let asked = e.until(r#""flash":1"#);
    assert!(asked.contains(r#""address":"127.0.0.1""#));
    s.disconnect(id);
    e.until(r#"{"blocked":true}"#);
    assert_eq!(get(&s, "/me", &cookie).status, 403);
    assert_eq!(get(&s, "/network", &cookie).status, 401);
}

#[test]
fn a_disconnected_device_waits_until_its_let_in() {
    let s = start();
    s.publish(show("Welcome"));
    let cookie = join(&s);
    let id = s.devices()[0].id;
    s.set_role(id, Role::Control);
    let mut e = Events::open(&s, &cookie);
    e.until("Welcome");
    s.disconnect(id);
    e.until("event: gone");
    // The right PIN doesn't help it, nor another browser on it.
    let pin = format!(r#"{{"pin":"{}"}}"#, s.pin());
    for who in [cookie.as_str(), "", "seraphim=made-up"] {
        let answer = post(&s, "/join", who, &pin);
        assert_eq!(answer.status, 403, "{who}");
        assert!(answer.body.contains("blocked"), "{}", answer.body);
        assert_eq!(get(&s, "/me", who).status, 403, "{who}");
    }
    assert_eq!(get(&s, "/events", &cookie).status, 401);
    let panic = r#"{"version":1,"command":"panic","state":"on"}"#;
    assert_eq!(post(&s, "/do", &cookie, panic).status, 401);
    let listed = s.devices();
    assert!(listed.len() == 1 && listed[0].blocked);
    // Let in, it's itself again, but controls nothing.
    s.let_in(id);
    assert_eq!(get(&s, "/me", &cookie).status, 200);
    assert_eq!(s.devices()[0].role, Role::Watch);
    // Forgotten, it's as any other.
    s.disconnect(id);
    s.forget(id);
    assert_eq!(get(&s, "/me", &cookie).status, 401);
    join(&s);
    assert_eq!(s.devices().len(), 1);
}

#[test]
fn pings_go_on_while_only_other_screens_change() {
    let s = start();
    let cookie = join(&s);
    s.publish(show("Hello"));
    let mut e = Events::open(&s, &cookie);
    e.until("Hello");
    let reader = std::thread::spawn(move || {
        // Longer than a ping takes.
        e.0.set_read_timeout(Some(WAIT * 2)).unwrap();
        e.until("event: ping")
    });
    // It watches the first screen; the second changes all the time.
    let from = Instant::now();
    let mut n = 0;
    while !reader.is_finished() && from.elapsed() < WAIT * 2 {
        n += 1;
        let mut state = show("Hello");
        state.screens[1].name = n.to_string();
        s.publish(state);
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(s);
    let before = reader.join().unwrap();
    assert!(!before.contains("event: state"), "{before:?}");
}

#[test]
fn a_device_that_goes_is_not_connected() {
    let s = start();
    let cookie = join(&s);
    let mut e = Events::open(&s, &cookie);
    e.until("event: state");
    assert!(s.devices()[0].connected);
    let at = s.devices()[0].reached.unwrap();
    assert!(at.address.is_loopback());
    e.0.shutdown(Shutdown::Both).unwrap();
    // It's noticed when something is next written to it.
    let mut n = 0;
    eventually("the device is gone", || {
        n += 1;
        s.publish(show(&n.to_string()));
        !s.devices()[0].connected
    });
    assert_eq!(s.devices()[0].reached, None, "forgotten with it");
}

#[test]
fn leaving_forgets_the_device() {
    let s = start();
    let cookie = join(&s);
    assert_eq!(post(&s, "/leave", &cookie, "{}").status, 200);
    assert!(s.devices().is_empty());
    assert_eq!(get(&s, "/me", &cookie).status, 401);
}

#[test]
fn stopping_cuts_every_device_off_and_frees_the_port() {
    let s = start();
    let port = s.port();
    let cookie = join(&s);
    let mut e = Events::open(&s, &cookie);
    e.until("event: state");
    let began = Instant::now();
    drop(s);
    assert!(began.elapsed() < Duration::from_secs(2));
    let mut rest = Vec::new();
    // Closed, whichever way the system says it.
    let _ = e.0.read_to_end(&mut rest);
    TcpStream::connect(("127.0.0.1", port)).unwrap_err();
}

#[test]
fn an_address_without_https_is_sent_on() {
    struct Never;
    impl Secure for Never {
        fn accept(&self, _: TcpStream) -> std::io::Result<Box<dyn Connection>> {
            Err(std::io::ErrorKind::ConnectionAborted.into())
        }
    }
    let s = Server::start(Config {
        secure: Some(Arc::new(Never)),
        ..config()
    })
    .unwrap();
    let a = send(&s, "GET /anything HTTP/1.1\r\nHost: pc.local:7420\r\n\r\n");
    assert_eq!(a.status, 302);
    assert!(
        a.head
            .lines()
            .any(|l| l == "Location: https://pc.local:7420/")
    );
    // What the host says goes into a header: only an address does.
    let a = send(&s, "GET / HTTP/1.1\r\nHost: evil/path?x\r\n\r\n");
    assert!(!a.head.contains("evil"));
}

#[test]
fn one_address_cant_take_every_connection() {
    let s = start();
    let held: Vec<_> = (0..16).map(|_| open(&s)).collect();
    let mut one_more = open(&s);
    let _ = one_more.write_all(b"GET / HTTP/1.1\r\nHost: pc\r\nConnection: close\r\n\r\n");
    let mut text = Vec::new();
    let _ = one_more.read_to_end(&mut text);
    assert!(text.is_empty());
    drop(held);
    eventually("there's room again", || {
        let mut c = open(&s);
        let _ = c.write_all(b"GET /time HTTP/1.1\r\nHost: pc\r\nConnection: close\r\n\r\n");
        let mut text = Vec::new();
        let _ = c.read_to_end(&mut text);
        text.starts_with(b"HTTP/1.1 200")
    });
}

#[test]
fn a_still_goes_only_to_a_device_that_draws_it() {
    let s = start();
    let still = Picture::new(Format::Png, b"a grid".to_vec());
    let path = format!("/picture/{}", still.id());
    s.set_pictures([still.clone()]);
    s.publish(State {
        patterns: vec![PatternChoice {
            name: "grid".into(),
            label: None,
            picture: Some(still.id().into()),
        }],
        ..show("Welcome")
    });
    assert_eq!(get(&s, &path, "").status, 401);
    let cookie = join(&s);
    // Its screen doesn't show the grid.
    assert_eq!(get(&s, &path, &cookie).status, 404);
    s.set_role(s.devices()[0].id, Role::Control);
    let a = get(&s, &path, &cookie);
    assert_eq!((a.status, a.body.as_str()), (200, "a grid"));
    assert!(a.head.contains("Content-Type: image/png"));
    assert_eq!(get(&s, "/picture/", &cookie).status, 404);
    // Gone from the show: gone for devices.
    s.publish(show("Welcome"));
    assert_eq!(get(&s, &path, &cookie).status, 404);
}

/// Every screen's media is this video.
struct Plays(&'static str);
impl Tell for Plays {
    fn media(&self, _: &Screen, _: bool) -> MediaState {
        MediaState {
            kind: MediaKind::Video,
            picture: None,
            video: Some(self.0.into()),
            size: None,
            fit: ImageFit::Fit,
            size_pct: 100,
            offset: (0, 0),
            rotation_deg: 0,
            flip: MediaFlip::None,
            place: None,
            paused: false,
            looping: false,
            muted: false,
            volume_pct: 100,
            played: None,
        }
    }
    fn pattern(&self, _: seraphim_core::patterns::Pattern) -> Option<String> {
        None
    }
}

fn plays(id: &'static str) -> State {
    let s = Screen {
        media: Some(Media::picked()),
        ..Screen::default()
    };
    let size = (1920, 1080);
    State {
        screens: vec![ScreenState {
            open: true,
            audience: true,
            ..ScreenState::new(
                "ID-ONE".into(),
                "1".into(),
                "Name".into(),
                size,
                &s,
                &Plays(id),
            )
        }],
        ..State::default()
    }
}

/// A file for one test, gone after it.
struct Clip(std::path::PathBuf);
impl Clip {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("seraphim-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn get_part(server: &Server, path: &str, cookie: &str, range: &str) -> Answer {
    send(
        server,
        &format!(
            "GET {path} HTTP/1.1\r\nHost: pc\r\nCookie: {cookie}\r\nRange: {range}\r\n\
             Connection: close\r\n\r\n"
        ),
    )
}

#[test]
fn a_video_goes_in_parts_to_a_device_whose_screen_shows_it() {
    let clip = Clip::new("parts.mp4", b"0123456789");
    let s = start();
    s.set_videos(HashMap::from([("abc".to_owned(), clip.0.clone())]));
    s.publish(plays("abc"));
    assert_eq!(get(&s, "/video/abc", "").status, 401);
    let cookie = join(&s);
    let a = get(&s, "/video/abc", &cookie);
    assert_eq!((a.status, a.body.as_str()), (200, "0123456789"));
    assert!(a.head.contains("Content-Type: video/mp4"));
    assert!(a.head.contains("Accept-Ranges: bytes"));
    let a = get_part(&s, "/video/abc", &cookie, "bytes=2-4");
    assert_eq!((a.status, a.body.as_str()), (206, "234"));
    assert!(a.head.contains("Content-Range: bytes 2-4/10"));
    assert!(a.head.contains("Content-Length: 3"));
    let a = get_part(&s, "/video/abc", &cookie, "bytes=10-");
    assert_eq!(a.status, 416);
    assert!(a.head.contains("Content-Range: bytes */10"));
    // Only what's named, and never by a path.
    for no in ["/video/", "/video/abd", "/video/../abc"] {
        assert_eq!(get(&s, no, &cookie).status, 404, "{no}");
    }
    // Off the screen, for a Control device too: gone, though the server has it.
    s.set_role(s.devices()[0].id, Role::Control);
    s.publish(show("Welcome"));
    assert_eq!(get(&s, "/video/abc", &cookie).status, 404);
    // Its file deleted meanwhile.
    s.publish(plays("abc"));
    drop(clip);
    assert_eq!(get(&s, "/video/abc", &cookie).status, 404);
}

#[test]
fn a_video_replaced_under_its_name_isnt_mixed_with_the_one_before() {
    let clip = Clip::new("replaced.mp4", b"0123456789");
    let s = start();
    s.set_videos(HashMap::from([("abc".to_owned(), clip.0.clone())]));
    s.publish(plays("abc"));
    let cookie = join(&s);
    let tag = |a: &Answer| {
        let line = a.head.lines().find_map(|l| l.strip_prefix("ETag: "));
        line.expect("a tag").to_owned()
    };
    let first = tag(&get(&s, "/video/abc", &cookie));
    let on_from = |tag: &str| {
        let range = format!("bytes=4-\r\nIf-Range: {tag}");
        get_part(&s, "/video/abc", &cookie, &range)
    };
    let a = on_from(&first);
    assert_eq!((a.status, a.body.as_str()), (206, "456789"));
    std::fs::write(&clip.0, b"another film").unwrap();
    // The rest of the old one is asked for: the new one comes, whole.
    let a = on_from(&first);
    assert_eq!((a.status, a.body.as_str()), (200, "another film"));
    assert_ne!(tag(&a), first);
}

#[test]
fn a_video_taken_off_its_screen_stops_going_out() {
    // More than the socket's buffers hold, so it's still being sent.
    const LONG: usize = 64 * 1024 * 1024;
    let clip = Clip::new("long.webm", &vec![7; LONG]);
    let s = start();
    s.set_videos(HashMap::from([("abc".to_owned(), clip.0.clone())]));
    s.publish(plays("abc"));
    let cookie = join(&s);
    let mut c = open(&s);
    write!(
        c,
        "GET /video/abc HTTP/1.1\r\nHost: pc\r\nCookie: {cookie}\r\n\r\n"
    )
    .unwrap();
    let mut some = [0u8; 4096];
    c.read_exact(&mut some).unwrap();
    s.publish(show("Welcome"));
    let mut rest = Vec::new();
    // Closed, cleanly or not, well before its end.
    let _ = c.read_to_end(&mut rest);
    assert!(rest.len() < LONG / 2, "{}", rest.len());
}

fn piece(bytes: &str, key: bool, start: Option<&str>) -> Piece {
    Piece {
        start: start.map(|s| Start {
            codec: "avc1.42c01f".into(),
            bytes: s.into(),
        }),
        key,
        bytes: bytes.into(),
    }
}

#[test]
fn a_small_picture_goes_only_where_the_desktop_shows_and_once() {
    let s = start();
    let mut d = show("");
    d.screens[0].desktop = Some("abc".into());
    s.publish(d);
    assert_eq!(get(&s, "/thumb/abc/2", "").status, 401);
    let cookie = join(&s);
    for no in ["/thumb/", "/thumb/abc", "/thumb/abc/x", "/thumb/abd/2"] {
        assert_eq!(get(&s, no, &cookie).status, 404, "{no}");
    }
    // Asked for by nobody: not made.
    assert!(s.watched_thumbs().is_empty());
    let still = Picture::new(Format::Jpeg, b"small".to_vec());
    s.thumbs().put("abc", still.clone());

    assert_eq!(get(&s, "/thumb/abc/2", &cookie).status, 204);
    assert_eq!(s.watched_thumbs(), HashMap::from([("abc".into(), 2)]));
    s.thumbs().put("abc", still.clone());
    // No more a second than the PC makes for anyone.
    let a = get(&s, "/thumb/abc/500", &cookie);
    assert_eq!((a.status, a.body.as_str()), (200, "small"));
    assert!(a.head.contains("Content-Type: image/jpeg"));
    assert_eq!(s.watched_thumbs()["abc"], 10);
    // The one it has isn't sent again.
    let has = format!("{cookie}\r\nIf-None-Match: \"{}\"", still.id());
    let a = get(&s, "/thumb/abc/2", &has);
    assert_eq!((a.status, a.body.as_str()), (304, ""));

    // A timer covers the desktop.
    s.publish(show("Welcome"));
    assert_eq!(get(&s, "/thumb/abc/2", &cookie).status, 404);
}

#[test]
fn a_live_picture_goes_only_where_the_desktop_shows_and_only_while_watched() {
    let s = start();
    let desktop = || {
        let mut d = show("");
        d.screens[0].desktop = Some("abc".into());
        d
    };
    s.publish(desktop());
    assert_eq!(get(&s, "/live/abc", "").status, 401);
    let cookie = join(&s);
    assert_eq!(get(&s, "/live/abd", &cookie).status, 404);
    assert!(s.watched_live().is_empty());

    let ask = format!("GET /live/abc HTTP/1.1\r\nHost: pc\r\nCookie: {cookie}\r\n\r\n");
    let mut c = open(&s);
    c.write_all(ask.as_bytes()).unwrap();
    eventually("watched", || s.watched_live() == ["abc"]);
    let out = s.live("abc");
    out.send(piece("<one>", true, Some("<head>")));
    out.send(piece("<two>", false, None));
    let mut events = Events(c, String::new());
    let got = events.until("<two>");
    assert!(got.contains("video/mp4; codecs=\"avc1.42c01f\""), "{got}");
    assert!(got.contains("<head><one>"), "{got}");

    // Another device joins later: from the last picture that stands on its own.
    out.send(piece("<three>", true, None));
    let mut c = open(&s);
    c.write_all(ask.as_bytes()).unwrap();
    let mut later = Events(c, String::new());
    let got = later.until("<three>");
    assert!(got.contains("<head><three>"), "{got}");

    // A timer covers the desktop: no more of it goes out.
    s.publish(show("Welcome"));
    let began = Instant::now();
    let mut rest = String::new();
    let mut n = 0;
    while !s.watched_live().is_empty() {
        assert!(began.elapsed() < WAIT, "still sent");
        n += 1;
        out.send(piece(&format!("<late {n}>"), n % 20 == 0, None));
        std::thread::sleep(Duration::from_millis(10));
    }
    events.0.read_to_string(&mut rest).unwrap();
    assert_eq!(get(&s, "/live/abc", &cookie).status, 404);
}

#[test]
fn a_new_device_isnt_shown_a_screen_the_audience_doesnt_see() {
    let s = start();
    // Open, as a virtual screen is, but with notes for the speaker on it.
    let mut state = show("Wrap up");
    state.screens[0].audience = false;
    state.screens[1].audience = false;
    s.publish(state);
    let mut e = Events::open(&s, &join(&s));
    assert!(!e.until(r#""role":"watch""#).contains("Wrap up"));
    // Someone's choice gives it.
    s.set_screen(s.devices()[0].id, Some("ID-ONE".into()));
    e.until("Wrap up");
}

#[test]
fn a_screen_not_for_the_audience_isnt_watched() {
    let s = start();
    let mut shut = show("Secret");
    for x in &mut shut.screens {
        x.open = false;
    }
    s.publish(shut);
    let cookie = join(&s);
    s.set_screen(s.devices()[0].id, Some("ID-ONE".into()));
    let mut e = Events::open(&s, &cookie);
    let got = e.until("event: state");
    assert!(
        got.contains("\"screens\":[]") && !got.contains("Secret"),
        "{got}"
    );
    // Nor run, by a Control device: what's sent past the greyed-out button is refused.
    s.set_role(s.devices()[0].id, Role::Control);
    let ask = r#"{"version":1,"command":"clear","target":{"number":1}}"#;
    let a = post(&s, "/do", &cookie, ask);
    assert_eq!(a.status, 403);
    assert!(a.body.contains("isn't open to devices"), "{}", a.body);
    assert!(s.asks().is_empty());
}

fn post_bytes(server: &Server, path: &str, cookie: &str, kind: &str, body: &[u8]) -> u16 {
    let mut s = open(server);
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: pc\r\nOrigin: https://pc\r\nCookie: {cookie}\r\n\
         Content-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).unwrap();
    // One refused by its length is closed before it's all sent.
    let _ = s.write_all(body);
    let mut answer = [0u8; 12];
    match s.read_exact(&mut answer) {
        Ok(()) => std::str::from_utf8(&answer[9..]).unwrap().parse().unwrap(),
        Err(_) => 413,
    }
}

fn unit(kind: u8, at_ms: u32, bytes: &[u8]) -> Vec<u8> {
    let length = (bytes.len() as u32).to_be_bytes();
    [&[kind][..], &at_ms.to_be_bytes(), &length, bytes].concat()
}

const FORMAT: &str = r#"{"codec":"vp8","width":640,"height":360,"sound":true}"#;
const UNITS: &str = "application/octet-stream";

/// A device that shares, and where it sends its units.
fn sharing(s: &Server) -> (String, String) {
    let cookie = join(s);
    s.set_role(s.devices()[0].id, Role::Share);
    let send = share(s, &cookie);
    (cookie, send)
}

fn share(s: &Server, cookie: &str) -> String {
    let a = post(s, "/share/start", cookie, FORMAT);
    assert_eq!(a.status, 200);
    let run: serde_json::Value = serde_json::from_str(&a.body).unwrap();
    format!("/share/send/{}/camera", run["run"])
}

fn has(film: &[u8], part: &[u8]) -> bool {
    film.windows(part.len()).any(|w| w == part)
}

#[test]
fn only_a_device_that_may_share_shares() {
    let s = start();
    s.publish(show("Doors"));
    assert_eq!(post(&s, "/share/start", "", FORMAT).status, 401);
    let cookie = join(&s);
    let id = s.devices()[0].id;
    for role in [Role::Watch, Role::Control] {
        s.set_role(id, role);
        assert_eq!(post(&s, "/share/start", &cookie, FORMAT).status, 403);
        // Nor does it get to send a long body.
        let long = vec![0; 100_000];
        let sent = post_bytes(&s, "/share/send/1/camera", &cookie, UNITS, &long);
        assert_eq!(sent, 413);
    }
    s.set_role(id, Role::Share);
    // It's told nothing of the show.
    let told = Events::open(&s, &cookie).until(r#""role":"share""#);
    let rest = Events::open(&s, &cookie).until(r#""show""#);
    assert!(!told.contains("Doors") && !rest.contains("Doors"));
    let from = |origin| post_from(&s, origin, "/share/start", &cookie, FORMAT).status;
    assert_eq!(from("https://elsewhere"), 403);
    for bad in ["{}", r#"{"codec":"vp8","width":0,"height":9}"#, "x"] {
        assert_eq!(post(&s, "/share/start", &cookie, bad).status, 400, "{bad}");
    }
    let to = share(&s, &cookie);
    let whole = unit(1, 0, b"whole");
    let sent = |kind, body: &[u8]| post_bytes(&s, &to, &cookie, kind, body);
    // No form sends it so; and it's units or nothing.
    assert_eq!(sent("text/plain", &whole), 403);
    assert_eq!(sent(UNITS, &whole[..4]), 400);
    assert_eq!(sent(UNITS, &vec![1; 3 * 1024 * 1024]), 413);
    assert_eq!(sent(UNITS, &unit(1, 0, &vec![7; 1024 * 1024])), 200);
    assert_eq!(sent(UNITS, &whole), 200);
}

#[test]
fn a_player_starts_at_the_last_whole_picture_and_keeps_up() {
    let s = start();
    let (cookie, to) = sharing(&s);
    let send = |units: &[Vec<u8>]| {
        assert_eq!(post_bytes(&s, &to, &cookie, UNITS, &units.concat()), 200);
    };
    let id = s.devices()[0].id;
    let now = Duration::ZERO;
    let mut early = s.film(id).unwrap();
    assert_eq!(early.read(now), Some(vec![]));
    send(&[
        unit(1, 0, b"first"),
        unit(0, 33, b"second"),
        unit(1, 66, b"third"),
        unit(2, 70, b"sound"),
        unit(0, 99, b"fourth"),
    ]);
    let film = early.read(now).unwrap();
    assert!(has(&film, b"A_OPUS") && has(&film, b"third") && has(&film, b"fourth"));
    assert!(!has(&film, b"first") && !has(&film, b"second"));
    // What comes then, each once; another player starts for itself.
    send(&[unit(0, 132, b"fifth")]);
    let next = early.read(WAIT).unwrap();
    assert!(has(&next, b"fifth") && !has(&next, b"fourth") && !has(&next, b"A_OPUS"));
    assert_eq!(early.read(now), Some(vec![]));
    let late = s.film(id).unwrap().read(now).unwrap();
    assert!(has(&late, b"third") && has(&late, b"fifth"));
    // One that stood still for long goes on from the last whole picture.
    for n in 0..100u32 {
        let kind = u8::from(n == 90);
        send(&[unit(kind, 200 + n * 33, format!("n{n:03}").as_bytes())]);
    }
    let after = early.read(now).unwrap();
    assert!(has(&after, b"n090") && has(&after, b"n099") && !has(&after, b"n089"));
    // Gone meanwhile: over.
    let v = s.devices().remove(0).share.unwrap();
    assert!(v.format.sound && !v.lost && v.run == early.run());
}

#[test]
fn what_a_device_shares_ends_with_its_role_and_its_place() {
    let s = start();
    let (cookie, to) = sharing(&s);
    let id = s.devices()[0].id;
    let key = s.devices()[0].key.clone();
    let whole = unit(1, 0, b"whole");
    let send = |to: &str| post_bytes(&s, to, &cookie, UNITS, &whole);
    assert_eq!(send(&to), 200);
    // A small picture, a real one's start only.
    let still = to.replace("send", "still").replace("/camera", "");
    let jpeg = |body: &[u8]| post_bytes(&s, &still, &cookie, "image/jpeg", body);
    assert_eq!(jpeg(b"GIF89a"), 400);
    assert_eq!(jpeg(&[0xFF, 0xD8, 0xFF, 1]), 200);
    assert!(s.devices()[0].share.as_ref().unwrap().still.is_some());
    // What it sends: its camera, and since, its screen with the camera over it.
    let sends = || s.devices()[0].share.as_ref().unwrap().sends;
    assert_eq!(sends(), Some(Sends::Camera));
    assert_eq!(send(&to.replace("camera", "both")), 200);
    assert_eq!(sends(), Some(Sends::Both));
    assert_eq!(send(&to.replace("camera", "x")), 404);
    assert_eq!(sends(), Some(Sends::Both));
    // Told while it's on a display.
    let mut events = Events::open(&s, &cookie);
    events.until(r#""live":false"#);
    s.set_live_shares([id].into());
    events.until(r#""live":true"#);
    // How it's to put its screen and its camera together.
    let layout = Layout {
        place: Place::Side,
        swapped: true,
        turns: 1,
    };
    s.set_layout(id, layout);
    events.until(r#""layout":{"place":"side","swapped":true,"turns":1}"#);
    assert_eq!(s.devices()[0].layout, layout);
    // A player that waits hears at once that it's over; the page, its new role.
    let mut film = s.film(id).unwrap();
    assert!(film.read(Duration::ZERO).is_some());
    let waits = std::thread::spawn(move || film.read(WAIT * 10));
    s.set_role(id, Role::Watch);
    assert_eq!(waits.join().unwrap(), None);
    events.until(r#""role":"watch""#);
    assert!(s.devices()[0].share.is_none() && s.film(id).is_none());
    assert_eq!(send(&to), 403);
    // Shared again, it's another run: the old page's doesn't go in with it.
    s.set_role(id, Role::Share);
    assert_eq!(send(&to), 409);
    let again = share(&s, &cookie);
    assert_eq!((send(&to), send(&again)), (409, 200));
    let run = again.split('/').nth(3).unwrap();
    let old = post(&s, "/share/stop", &cookie, r#"{"run":1}"#);
    assert!(old.status == 200 && s.film(id).is_some());
    let stop = format!(r#"{{"run":{run}}}"#);
    assert_eq!(post(&s, "/share/stop", &cookie, &stop).status, 200);
    assert!(s.film(id).is_none());
    share(&s, &cookie);
    s.disconnect(id);
    assert!(s.film(id).is_none());
    assert_eq!(s.devices()[0].key, key);
}
