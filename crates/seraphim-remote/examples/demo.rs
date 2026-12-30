//! The remote's page with a made-up show and no Windows: for working on the page, and
//! for driving it in a browser. In the clear and to this PC only.
//!
//! `cargo run -p seraphim-remote --example demo -- [port] [a video file] [an .h264 file]`
//! prints the link to open; the video is the second place's, played by the devices (the
//! demo's film in `assets/demo/` unless another is given); the raw H.264 (with access unit
//! delimiters) stands for the desktop, live. Typed here, `watch`, `control`, `flash`, `off`
//! (disconnected), `in` (let in again), `forget` and `name <name>` act on every device, `shut` closes
//! every screen to them (and opens them again), `lectern` puts them on the virtual screen;
//! `fit`, `fit cover`, `fit stretch`, `turn` and `mirror` (the desktop) change that one;
//! `stop` ends it.

use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::time::{Duration, Instant};

use seraphim_core::control::{
    Cue, MaskChange, MediaChange, Reply, Request, SoundAction, Switch, Target, Timer,
};
use seraphim_core::patterns::Pattern;
use seraphim_core::remote::devices::{Devices, Role};
use seraphim_core::remote::live::{FPS, Writer};
use seraphim_core::remote::picture::{Format, Picture};
use seraphim_core::remote::state::{
    Colors, CueState, MediaKind, MediaState, PatternChoice, Place, Played, ScreenState,
    SoundButton, State, Tell, VERSION, Volume,
};
use seraphim_core::settings::{ImageFit, MediaFlip};
use seraphim_core::show::{Clock, ClockMode, Mask, Media, Now, Screen, Section};
use seraphim_remote::{Config, Server, WORDS};

const FTL: &str = include_str!("../../../assets/i18n/en/seraphim.ftl");

fn words() -> HashMap<String, String> {
    FTL.lines()
        .filter_map(|l| l.split_once(" = "))
        .filter(|(id, _)| WORDS.contains(id))
        .map(|(id, text)| (id.to_owned(), text.to_owned()))
        .collect()
}

/// Which of the screens is a virtual one.
const VIRTUAL: usize = 3;

/// Where the displays before it stand on the desktop.
const AT: [(i32, i32); VIRTUAL] = [(0, 0), (1920, 0), (3840, -400)];

/// The stills' size.
const STILL: (u32, u32) = (480, 270);

/// Top-down BGRA as a PNG that isn't compressed.
fn png(bgra: &[u8], (w, h): (u32, u32)) -> Picture {
    let crc = |parts: [&[u8]; 2]| {
        !parts.concat().iter().fold(u32::MAX, |c, b| {
            (0..8).fold(c ^ u32::from(*b), |c, _| (c >> 1) ^ (0xEDB8_8320 * (c & 1)))
        })
    };
    let mut rows = Vec::new();
    for row in bgra.chunks_exact(w as usize * 4) {
        rows.push(0);
        rows.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
    }
    let mut data = vec![0x78, 0x01];
    let blocks = rows.chunks(0xFFFF);
    let last = blocks.len() - 1;
    for (i, b) in blocks.enumerate() {
        let n = b.len() as u16;
        data.push(u8::from(i == last));
        data.extend(n.to_le_bytes());
        data.extend((!n).to_le_bytes());
        data.extend(b);
    }
    let (a, b) = rows.iter().fold((1u32, 0u32), |(a, b), x| {
        let a = (a + u32::from(*x)) % 65521;
        (a, (b + a) % 65521)
    });
    data.extend((b << 16 | a).to_be_bytes());
    let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [(b"IHDR", &head), (b"IDAT", &data), (b"IEND", &Vec::new())] {
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(body);
        out.extend(crc([kind, body]).to_be_bytes());
    }
    Picture::new(Format::Png, out)
}

/// A close-up of the demo's film, for the picture, and a still of it for the video.
const FACE: &[u8] = include_bytes!("../../../assets/demo/face.png");
const FILM_STILL: &[u8] = include_bytes!("../../../assets/demo/stretch.png");
/// The film itself.
const FILM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/demo/burrow.mp4");

/// What the Media section's four places hold.
const PLACES: [Option<(MediaKind, &str)>; 4] = [
    Some((MediaKind::Picture, "Bunny.png")),
    Some((MediaKind::Video, "Burrow.mp4")),
    Some((MediaKind::Link, "")),
    None,
];

/// How the one media of the demo lies and plays, on every screen.
struct Stills {
    face: Picture,
    film: Picture,
    patterns: Vec<(Pattern, Picture)>,
    media: MediaState,
    /// Where the video was, ms, and when.
    from: (u64, u64),
}

const VIDEO_ID: &str = "burrow";
const DESKTOP_ID: &str = "desktop";

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Stills {
    fn at_ms(&self) -> u64 {
        let (at, since) = self.from;
        let on = if self.media.paused {
            0
        } else {
            now_ms() - since
        };
        at + on
    }

    /// The still of media of this kind; a link has none.
    fn of(&self, kind: MediaKind) -> Option<String> {
        let still = match kind {
            MediaKind::Link => return None,
            MediaKind::Video => &self.film,
            _ => &self.face,
        };
        Some(still.id().into())
    }
}

impl Tell for Stills {
    fn media(&self, _: &Screen, _: bool) -> MediaState {
        let m = &self.media;
        let video = m.kind == MediaKind::Video;
        MediaState {
            video: video.then(|| VIDEO_ID.into()),
            played: video.then(|| Played {
                // Devices find it in the file.
                length_ms: None,
                at_ms: self.at_ms(),
                since_ms: (!m.paused).then(now_ms),
            }),
            ..m.clone()
        }
    }
    fn pattern(&self, p: Pattern) -> Option<String> {
        let (_, still) = self.patterns.iter().find(|(x, _)| *x == p)?;
        Some(still.id().into())
    }
}

struct Demo {
    stills: Stills,
    screens: Vec<(&'static str, (u32, u32), Screen)>,
    sounds: Vec<SoundButton>,
    state: State,
    /// There's something to send as the desktop.
    desktop: bool,
    /// No screen is for devices.
    shut: bool,
    /// How the virtual screen's picture fills a device, how far it's turned there, and
    /// whether it mirrors the desktop.
    fit: ImageFit,
    turned_deg: u32,
    mirrors: bool,
}

fn now() -> Now {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    Now {
        unix,
        local_secs: u32::try_from(unix.rem_euclid(86400)).unwrap_or(0),
    }
}

impl Demo {
    fn new() -> Self {
        let mut stage = Screen {
            message: "Welcome".into(),
            ..Screen::default()
        };
        let mut clock = Clock::new(ClockMode::Minutes { secs: 900 });
        clock.start(now());
        stage.clock = Some(clock);
        let sounds = [
            "ding",
            "bells",
            "announcement",
            "playlist",
            "sound",
            "sound",
            "sound",
        ]
        .iter()
        .enumerate()
        .map(|(i, icon)| SoundButton {
            number: i + 1,
            icon: (*icon).into(),
            filled: i < 6,
            playing: false,
            looping: false,
        })
        .collect();
        let face = Picture::new(Format::Png, FACE.to_vec());
        let film = Picture::new(Format::Png, FILM_STILL.to_vec());
        let patterns = Pattern::ALL.map(|p| {
            let still = png(&seraphim_core::patterns::render(p, STILL.0, STILL.1), STILL);
            (p, still)
        });
        Self {
            stills: Stills {
                media: MediaState {
                    kind: MediaKind::Picture,
                    picture: Some(face.id().into()),
                    video: None,
                    size: Some((1920, 1080)),
                    fit: ImageFit::Cover,
                    size_pct: 100,
                    offset: (0, 0),
                    rotation_deg: 0,
                    flip: MediaFlip::None,
                    place: Some(1),
                    paused: false,
                    looping: true,
                    muted: false,
                    volume_pct: 100,
                    played: None,
                },
                face,
                film,
                patterns: patterns.to_vec(),
                from: (0, now_ms()),
            },
            screens: vec![
                ("Laptop", (1920, 1200), Screen::default()),
                ("Projector", (1920, 1080), stage),
                ("Portrait", (1080, 1920), Screen::default()),
                ("Lectern", (1920, 1080), Screen::default()),
            ],
            sounds,
            desktop: false,
            shut: false,
            fit: ImageFit::Fit,
            turned_deg: 0,
            mirrors: false,
            state: State {
                version: VERSION,
                preview_on: true,
                colors: Colors {
                    live: "#b00020".into(),
                    next: "#33ddaa".into(),
                    ..Colors::default()
                },
                cues: CueState {
                    heads_up: true,
                    ..CueState::default()
                },
                volume: Some(Volume {
                    percent: 60,
                    muted: false,
                }),
                ..State::default()
            },
        }
    }

    fn state(&self) -> State {
        State {
            screens: self
                .screens
                .iter()
                .enumerate()
                .map(|(i, (name, size, s))| {
                    let key = if i == VIRTUAL {
                        "V1".to_owned()
                    } else {
                        (i + 1).to_string()
                    };
                    let mut out =
                        ScreenState::new(key.clone(), key, (*name).into(), *size, s, &self.stills);
                    out.at = AT.get(i).copied();
                    out.audience = i > 0 && i != VIRTUAL;
                    out.open = i > 0 && !self.shut;
                    if i == VIRTUAL {
                        out.fit = self.fit;
                        out.turned_deg = self.turned_deg;
                        out.audience = self.mirrors;
                    }
                    out.desktop = (self.desktop && out.audience && out.shows_desktop())
                        .then(|| DESKTOP_ID.into());
                    out
                })
                .collect(),
            places: PLACES
                .iter()
                .map(|p| {
                    p.map(|(kind, name)| Place {
                        kind,
                        name: name.into(),
                        picture: self.stills.of(kind),
                    })
                })
                .collect(),
            patterns: Pattern::ALL
                .iter()
                .map(|p| PatternChoice {
                    name: p.name().into_owned(),
                    label: None,
                    picture: self.stills.pattern(*p),
                })
                .collect(),
            sounds: self.sounds.clone(),
            ..self.state.clone()
        }
    }

    fn act(&mut self, request: Request) -> Reply {
        let set = |on: &mut bool, to: Switch| *on = to.wants(*on);
        let at = |t: &Target| match t {
            Target::Number(n) => (*n as usize).checked_sub(1).filter(|i| *i != VIRTUAL),
            Target::Id(id) if id == "V1" => Some(VIRTUAL),
            _ => None,
        };
        match request {
            Request::Timer { target, timer, .. } => {
                let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) else {
                    return Reply::failed("no such screen");
                };
                match (timer, &mut s.clock) {
                    (Timer::Set { mode }, clock) => {
                        let mut c = Clock::new(mode);
                        if mode == ClockMode::Clock {
                            c.start(now());
                        }
                        *clock = Some(c);
                    }
                    (Timer::Off, clock) => *clock = None,
                    (Timer::White(to), _) => s.timer_white = to.wants(s.timer_white),
                    (Timer::Message { text }, _) => s.message = text,
                    (Timer::Pause, Some(c)) => c.toggle_pause(now()),
                    (Timer::Reset, Some(c)) => c.reset(),
                    (Timer::Lap, Some(c)) => c.lap(now()),
                    (Timer::Adjust { secs }, Some(c)) => c.adjust(secs, now()),
                    _ => return Reply::failed("no timer"),
                }
            }
            Request::Pattern {
                target, pattern, ..
            } => {
                if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                    s.pattern = pattern.as_deref().and_then(Pattern::from_name);
                }
            }
            Request::Mask { target, change, .. } => {
                if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                    match change {
                        MaskChange::Shape { w, h } => s.mask = Some(Mask::Aspect { w, h }),
                        MaskChange::White(to) => set(&mut s.mask_white, to),
                        MaskChange::Off => s.mask = None,
                    }
                }
            }
            Request::Media { target, recent, .. } => {
                let picked = recent.and_then(|n| *PLACES.get(n - 1)?);
                if recent.is_some() && picked.is_none() {
                    return Reply::failed("an empty place");
                }
                if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                    s.media = picked.map(|_| Media::picked());
                }
                if let Some((kind, _)) = picked {
                    let m = &mut self.stills.media;
                    m.kind = kind;
                    m.place = recent;
                    m.paused = false;
                    self.stills.from = (0, now_ms());
                    self.stills.media.picture = self.stills.of(kind);
                }
            }
            Request::MediaSet { target, change } => {
                self.stills.from = (self.stills.at_ms(), now_ms());
                let m = &mut self.stills.media;
                match change {
                    MediaChange::Seek(ms) => self.stills.from.0 = ms.into(),
                    MediaChange::Pause(to) => set(&mut m.paused, to),
                    MediaChange::Loop(to) => set(&mut m.looping, to),
                    MediaChange::Mute(to) => set(&mut m.muted, to),
                    MediaChange::Volume(v) => m.volume_pct = v,
                    MediaChange::Fit(f) => m.fit = f,
                    MediaChange::Size(s) => m.size_pct = s,
                    MediaChange::Position { x, y } => m.offset = (x, y),
                    MediaChange::Rotate(d) => m.rotation_deg = d,
                    MediaChange::Mirror(f) => m.flip = f,
                    // Drawn by the PC's player only.
                    MediaChange::Subtitles(_) => {}
                    MediaChange::White(to) => {
                        if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                            set(&mut s.media_white, to);
                        }
                    }
                }
            }
            Request::Blackout { target, state } => {
                if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                    set(&mut s.blackout, state);
                }
            }
            Request::BlackoutOthers { target, .. } => {
                let here = at(&target);
                let others = |i: usize| Some(i) != here && i != VIRTUAL;
                let all = self
                    .screens
                    .iter()
                    .enumerate()
                    .all(|(i, s)| !others(i) || s.2.blackout);
                for (i, s) in self.screens.iter_mut().enumerate() {
                    if others(i) {
                        s.2.blackout = !all;
                    }
                }
            }
            Request::Live {
                target,
                section,
                state,
                ..
            } => {
                if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                    for x in Section::ALL {
                        if section.is_none_or(|only| only == x) {
                            if state.wants(!s.staged.get(x)) {
                                s.go_live(x);
                            } else {
                                s.to_preview(x);
                            }
                        }
                    }
                }
            }
            Request::Clear {
                target, section, ..
            } => {
                if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                    match section {
                        Some(x) => s.clear(x),
                        None => s.keep_only_blackout(),
                    }
                }
            }
            Request::SyncVideos { .. } => {}
            Request::SyncScreens { target, state } => {
                set(&mut self.state.sync, state);
                if let Some(from) = at(&target).filter(|_| self.state.sync) {
                    let from = self.screens[from].2.clone();
                    for (_, _, s) in &mut self.screens[..VIRTUAL] {
                        s.take_sections(&from);
                    }
                }
            }
            Request::Preview { state } => {
                set(&mut self.state.preview_on, state);
                if !self.state.preview_on {
                    for (_, _, s) in &mut self.screens {
                        s.clear_preview();
                        s.stage_all(false);
                    }
                }
            }
            Request::Panic { state } => {
                set(&mut self.state.panic, state);
                let on = self.state.panic;
                for (_, _, s) in &mut self.screens[1..VIRTUAL] {
                    s.blackout = on;
                }
                if let Some(v) = &mut self.state.volume {
                    v.muted = on;
                }
            }
            Request::Cue { cue, state } => {
                let c = &mut self.state.cues;
                set(
                    match cue {
                        Cue::HeadsUp => &mut c.heads_up,
                        Cue::TimesUp => &mut c.times_up,
                        Cue::FadeOut => &mut c.fade_out,
                    },
                    state,
                );
            }
            Request::Music { state } => set(&mut self.state.music, state),
            Request::MusicShuffle => self.state.music = true,
            Request::Volume { percent, .. } => {
                if let Some(v) = &mut self.state.volume {
                    v.percent = percent;
                }
            }
            Request::Mute { state, .. } => {
                if let Some(v) = &mut self.state.volume {
                    set(&mut v.muted, state);
                }
            }
            Request::Sound { slot: None, .. } => {
                self.state.music = false;
                for s in &mut self.sounds {
                    s.playing = false;
                }
            }
            Request::Sound {
                slot: Some(i),
                action,
            } => {
                let Some(s) = self.sounds.get_mut(i).filter(|s| s.filled) else {
                    return Reply::failed("an empty button");
                };
                match action {
                    SoundAction::Play | SoundAction::Back => s.playing = true,
                    SoundAction::Stop => s.playing = false,
                    SoundAction::Loop(to) => set(&mut s.looping, to),
                }
            }
            _ => return Reply::failed("not in the demo"),
        }
        Reply::ok()
    }
}

/// Raw H.264's pictures, each from its delimiter to the next.
fn pictures(film: &[u8]) -> Vec<&[u8]> {
    const DELIMITER: [u8; 5] = [0, 0, 0, 1, 9];
    let starts: Vec<usize> = film
        .windows(DELIMITER.len())
        .enumerate()
        .filter(|(_, w)| *w == DELIMITER)
        .map(|(i, _)| i)
        .collect();
    let ends = starts.iter().skip(1).copied().chain([film.len()]);
    starts.iter().zip(ends).map(|(s, e)| &film[*s..e]).collect()
}

fn main() -> std::io::Result<()> {
    let port = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(7420);
    let server = Server::start(Config {
        port,
        local_only: true,
        secure: None,
        random: Box::new(|b| std::fs::File::open("/dev/urandom")?.read_exact(b)),
        devices: Devices::default(),
        words: words(),
        network: Box::new(|_| {
            Some(seraphim_remote::Network {
                name: Some("Foyer Wi-Fi".into()),
                wifi: true,
                speed: Some(866_000_000),
            })
        }),
        wake: Box::new(|| ()),
    })?;
    println!("http://localhost:{}/#{}", server.port(), server.pin());
    let (tx, typed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let mut demo = Demo::new();
    let film = std::env::args_os().nth(2).unwrap_or_else(|| FILM.into());
    server.set_videos(HashMap::from([(VIDEO_ID.to_owned(), film.into())]));
    let patterns = demo.stills.patterns.iter().map(|(_, p)| p);
    server.set_pictures(
        patterns
            .chain([&demo.stills.face, &demo.stills.film])
            .cloned(),
    );
    let film = std::env::args_os().nth(3).map(std::fs::read).transpose()?;
    let film = film.unwrap_or_default();
    let film = pictures(&film);
    demo.desktop = !film.is_empty();
    let mut desktop = None;
    loop {
        if server.watched_live().is_empty() {
            desktop = None;
        } else if demo.desktop {
            let (out, writer, began, n) = desktop.get_or_insert_with(|| {
                let out = server.live(DESKTOP_ID);
                (out, Writer::new((1280, 720)), Instant::now(), 0usize)
            });
            while began.elapsed() * FPS > Duration::from_secs(*n as u64) {
                if let Some(p) = writer.picture(film[*n % film.len()]) {
                    out.send(p);
                }
                *n += 1;
            }
        }
        // A still for the desktop in the layout: what the page does with it is the same.
        if server.watched_thumbs().contains_key(DESKTOP_ID) {
            server.thumbs().put(DESKTOP_ID, demo.stills.film.clone());
        }
        // As the app turns a device's own screen: here they all have the same one.
        let stood = server.stood();
        for d in server.devices() {
            if stood.contains_key(&d.id) {
                let is_upright = d.portrait == Some(true);
                demo.screens[VIRTUAL].1 = if is_upright {
                    (1080, 1920)
                } else {
                    (1920, 1080)
                };
                demo.turned_deg = if is_upright { 90 } else { 0 };
            }
        }
        for ask in server.asks() {
            let reply = demo.act(ask.request.clone());
            ask.answer(reply);
        }
        for line in typed.try_iter() {
            for d in server.devices() {
                if let Some(how) = line.trim().strip_prefix("layout ") {
                    match serde_json::from_str(how) {
                        Ok(layout) => server.set_layout(d.id, layout),
                        Err(e) => eprintln!("{e}"),
                    }
                }
                match line.trim() {
                    "watch" => server.set_role(d.id, Role::Watch),
                    "share" => server.set_role(d.id, Role::Share),
                    "film" => film_of(&server, d.id),
                    "live" => server.set_live_shares([d.id].into()),
                    "idle" => server.set_live_shares([].into()),
                    "control" => server.set_role(d.id, Role::Control),
                    "flash" => server.flash(d.id),
                    "off" => server.disconnect(d.id),
                    "in" => server.let_in(d.id),
                    "forget" => server.forget(d.id),
                    "lectern" => server.set_screen(d.id, Some("V1".into())),
                    said => {
                        if let Some(name) = said.strip_prefix("name ") {
                            server.rename(d.id, name);
                        }
                    }
                }
            }
            match line.trim() {
                "stop" => return Ok(()),
                "shut" => demo.shut = !demo.shut,
                "fit" => demo.fit = ImageFit::Fit,
                "fit cover" => demo.fit = ImageFit::Cover,
                "fit stretch" => demo.fit = ImageFit::Stretch,
                "turn" => demo.turned_deg = (demo.turned_deg + 90) % 360,
                "mirror" => demo.mirrors = !demo.mirrors,
                _ => {}
            }
        }
        server.publish(demo.state());
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// A few seconds of what the device shares, for mpv: `shared.mkv` among the temporary files.
fn film_of(server: &Server, id: seraphim_core::remote::devices::DeviceId) {
    const SECS: u64 = 6;
    let Some(mut film) = server.film(id) else {
        println!("shares nothing");
        return;
    };
    std::thread::spawn(move || {
        let from = Instant::now();
        let Ok(mut file) = std::fs::File::create(std::env::temp_dir().join("shared.mkv")) else {
            return;
        };
        let mut length = 0;
        while from.elapsed() < Duration::from_secs(SECS) {
            let Some(more) = film.read(Duration::from_millis(100)) else {
                break;
            };
            length += more.len();
            if file.write_all(&more).is_err() {
                return;
            }
        }
        println!("film {length}");
    });
}
