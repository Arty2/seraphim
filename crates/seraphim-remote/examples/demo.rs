//! The remote's page with a made-up show and no Windows: for working on the page, and
//! for driving it in a browser. In the clear and to this PC only.
//!
//! `cargo run -p seraphim-remote --example demo` prints the link to open. Typed here,
//! `watch`, `control`, `flash` and `off` act on every device; `stop` ends it.

use std::collections::HashMap;
use std::io::{BufRead, Read};
use std::time::Duration;

use seraphim_core::control::{Cue, Reply, Request, SoundAction, Switch, Target, Timer};
use seraphim_core::remote::devices::{Devices, Role};
use seraphim_core::remote::state::{
    CueState, MediaKind, ScreenState, SoundButton, State, VERSION, Volume,
};
use seraphim_core::show::{Clock, ClockMode, Now, Screen, Section};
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

struct Demo {
    screens: Vec<(&'static str, (u32, u32), Screen)>,
    sounds: Vec<SoundButton>,
    state: State,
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
        Self {
            screens: vec![
                ("Laptop", (1920, 1200), Screen::default()),
                ("Projector", (1920, 1080), stage),
                ("Portrait", (1080, 1920), Screen::default()),
                ("Lectern", (1920, 1080), Screen::default()),
            ],
            sounds,
            state: State {
                version: VERSION,
                preview_on: true,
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
                        ScreenState::new(key.clone(), key, (*name).into(), *size, s, |_| {
                            MediaKind::Video
                        });
                    out.audience = i > 0 && i != VIRTUAL;
                    out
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
                    (Timer::Message { text }, _) => s.message = text,
                    (Timer::Pause, Some(c)) => c.toggle_pause(now()),
                    (Timer::Reset, Some(c)) => c.reset(),
                    (Timer::Lap, Some(c)) => c.lap(now()),
                    (Timer::Adjust { secs }, Some(c)) => c.adjust(secs, now()),
                    _ => return Reply::failed("no timer"),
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
            Request::Clear { target, section } => {
                if let Some((_, _, s)) = at(&target).and_then(|i| self.screens.get_mut(i)) {
                    match section {
                        Some(x) => s.clear(x),
                        None => s.keep_only_blackout(),
                    }
                }
            }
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
            Request::Volume { percent } => {
                if let Some(v) = &mut self.state.volume {
                    v.percent = percent;
                }
            }
            Request::Mute { state } => {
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
    loop {
        for ask in server.asks() {
            let reply = demo.act(ask.request.clone());
            ask.answer(reply);
        }
        for line in typed.try_iter() {
            for d in server.devices() {
                match line.trim() {
                    "watch" => server.set_role(d.id, Role::Watch),
                    "control" => server.set_role(d.id, Role::Control),
                    "flash" => server.flash(d.id),
                    "off" => server.disconnect(d.id),
                    _ => {}
                }
            }
            if line.trim() == "stop" {
                return Ok(());
            }
        }
        server.publish(demo.state());
        std::thread::sleep(Duration::from_millis(15));
    }
}
