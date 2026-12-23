//! `web/vectors.json`: what seraphim-core says a screen shows, for the page's own port
//! of it (`web/face.js`) to be checked against (`node --test crates/seraphim-remote/web/face.test.mjs`).
//!
//! Its `requests` are for readers other than the page (docs/devices-protocol.md): what a
//! Control device may send to `/do`, and what it may not.
//!
//! `SERAPHIM_WRITE_VECTORS=1 cargo test -p seraphim-remote --test vectors` writes it again
//! after a change to the face.

use seraphim_core::control::{self, Envelope, Request, Target};
use seraphim_core::remote::state::{MediaKind, MediaState, ScreenState, Tell};
use seraphim_core::settings::{ImageFit, MediaFlip};
use seraphim_core::show::{
    Clock, ClockMode, Mask, Now, Screen, Section, parse_aspect, parse_typed,
};
use serde_json::{Value, json};

fn clocks() -> Vec<Clock> {
    let start = Now {
        unix: 1_000_000,
        local_secs: 64_800,
    };
    let mut all = Vec::new();
    for mode in [
        ClockMode::Clock,
        ClockMode::Stopwatch,
        ClockMode::Minutes { secs: 60 },
        ClockMode::Minutes { secs: 600 },
        ClockMode::Minutes { secs: 5400 },
        ClockMode::Until {
            minute_of_day: 1110,
        },
        ClockMode::Until {
            minute_of_day: 1440,
        },
        ClockMode::Until { minute_of_day: 540 },
    ] {
        let mut c = Clock::new(mode);
        all.push(c.clone());
        c.start(start);
        all.push(c.clone());
        if mode != ClockMode::Clock {
            c.lap(Now {
                unix: start.unix + 20,
                ..start
            });
            c.lap(Now {
                unix: start.unix + 4000,
                ..start
            });
            c.toggle_pause(Now {
                unix: start.unix + 4100,
                ..start
            });
            all.push(c);
        }
    }
    for secs in [180, 600, 1800] {
        let mut c = Clock::new(ClockMode::Minutes { secs });
        c.warn_secs = Some(180);
        c.start(start);
        all.push(c);
    }
    all
}

fn vectors() -> Value {
    let mut faces = Vec::new();
    for c in clocks() {
        for after in [
            0, 1, 29, 30, 31, 59, 60, 61, 480, 419, 420, 540, 600, 1500, 1619, 1620, 1800, 3661,
            5100, 5400, 9001,
        ] {
            let now = Now {
                unix: 1_000_000 + after,
                local_secs: ((64_800 + after) % 86_400) as u32,
            };
            let f = c.face(now);
            let takes_off: Vec<bool> = [60, 300].map(|s| c.can_take_off(s, now)).to_vec();
            faces.push(json!({
                "clock": c,
                "now": { "unix": now.unix, "local": now.local_secs },
                "face": {
                    "digits": f.digits,
                    "plus": f.plus,
                    "band": format!("{:?}", f.band).to_lowercase(),
                    "colon": f.colon,
                    "paused": f.paused,
                    "warned": f.warned,
                    "laps": f.laps,
                },
                "running": c.running(),
                "takes_off": takes_off,
            }));
        }
    }
    let mut masks = Vec::new();
    for (w, h) in [
        (1920, 1080),
        (1920, 1200),
        (1080, 1920),
        (3440, 1440),
        (801, 599),
    ] {
        for mask in [
            Mask::Aspect { w: 16, h: 9 },
            Mask::Aspect { w: 239, h: 100 },
            Mask::Aspect { w: 1, h: 1 },
            Mask::Edges {
                left: 0.1,
                top: 0.25,
                right: 0.6,
                bottom: 0.0,
            },
        ] {
            let v = mask.visible(w, h);
            masks.push(json!({
                "mask": mask, "w": w, "h": h,
                "cuts": mask.has_effect(w, h),
                "visible": { "x": v.x, "y": v.y, "w": v.w, "h": v.h },
            }));
        }
    }
    let typed: Vec<Value> = [
        "15", "0", "00", "000", "5", "120", "999", "1830", "2400", "2401", "0905", "18:30", "9:30",
        "9:3", "24:00", "24:01", "12:60", "7m30", "7m30s", "7M05", "7m60", "7ms", "45m", "90s",
        "99999s", "0s", "0m", " 1m ", "1h", "", "soon", "-5", "1.5", "12345",
    ]
    .iter()
    .map(|t| json!({ "typed": t, "mode": parse_typed(t) }))
    .collect();
    let shapes: Vec<Value> = [
        "16:9",
        "1.85:1",
        "2.39",
        "239:100",
        "4/3",
        "5x4",
        " 21 : 9 ",
        "10:1",
        "11:1",
        "1:10",
        "0:1",
        "1:0",
        "0.001",
        ".5",
        "1.",
        "wide",
        "",
        "16:",
        "-4:3",
        "1001:1000",
        "999.99:1000",
    ]
    .iter()
    .map(|t| json!({ "typed": t, "shape": parse_aspect(t) }))
    .collect();
    json!({
        "faces": faces, "masks": masks, "screens": screens(), "typed": typed, "shapes": shapes,
        "requests": requests(),
    })
}

/// Requests as they're sent, each with why it's refused (`null`: it's allowed).
fn requests() -> Vec<Value> {
    let words = [
        "timer 1 start 15m",
        "timer 1 to 18:30",
        "timer 1 set 15",
        "timer 1 clock",
        "timer 1 stopwatch",
        "timer 1 add 1m",
        "timer 1 pause",
        "timer 1 reset",
        "timer 1 lap",
        "timer 1 message Two minutes",
        "timer V1 off",
        "blackout 1 on",
        "blackout others 2",
        "live 1 timer",
        "live 1 all off",
        "live focused",
        "preview on",
        "clear 1",
        "clear 1 media",
        "pattern 1 grid",
        "pattern 1 none",
        "mask V1 16:9",
        "mask 1 white",
        "mask 1 off",
        "media 2 4",
        "media 2 off",
        "media 2 pause",
        "media 2 seek 1:30",
        "media 2 volume 50",
        "media 2 size 150",
        "media 1 camera USB",
        "sound 4",
        "sound stop all",
        "sound 0",
        "volume 30",
        "mute on",
        "cue heads-up",
        "panic",
        "blackout all",
        "blackout audience",
        "blackout focused",
        "blackout DEL-1-2",
        "audience 1 on",
        "brightness 1 50",
        "profile load Stage",
        "setting fade_ms 0",
        "state",
        "restart",
        "quit",
    ];
    let typed = words.iter().map(|w| {
        let w: Vec<String> = w.split(' ').map(str::to_owned).collect();
        control::parse(&w).unwrap_or_else(|e| panic!("{w:?}: {e}"))
    });
    // What the command line has no words for, or doesn't take.
    let one = Target::Number(1);
    let made = [
        Request::Timer {
            target: one.clone(),
            timer: control::Timer::Pause,
            hold: true,
        },
        Request::Timer {
            target: one.clone(),
            timer: control::Timer::Start { secs: -1 },
            hold: false,
        },
        Request::Timer {
            target: one.clone(),
            timer: control::Timer::To {
                minute_of_day: 1441,
            },
            hold: false,
        },
        Request::Timer {
            target: one.clone(),
            timer: control::Timer::Message {
                text: "two\nlines".into(),
            },
            hold: false,
        },
        Request::Media {
            target: one.clone(),
            recent: Some(5),
            hold: false,
        },
        Request::SyncScreens {
            target: one,
            state: control::Switch::On,
        },
        Request::MusicShuffle,
        Request::Volume {
            percent: 101,
            fade: false,
        },
    ];
    typed
        .chain(made)
        .map(|request| {
            let refused = seraphim_core::remote::check(&request).err();
            let request = Envelope {
                version: control::VERSION,
                request,
            };
            json!({ "request": request, "refused": refused.map(|r| r.to_string()) })
        })
        .collect()
}

struct Picked;
impl Tell for Picked {
    fn media(&self, _: &Screen, _: bool) -> MediaState {
        MediaState {
            kind: MediaKind::Picture,
            picture: None,
            video: None,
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

/// Screens with sections in Preview and on white, and what they'd show all Live.
fn screens() -> Vec<Value> {
    let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
    let media = serde_json::from_value(json!({
        "path": "", "fit": "fit", "looping": true, "muted": true, "position_secs": 0.0,
        "paused": false,
    }))
    .expect("a picture");
    let mut all = Vec::new();
    for bits in 0..64u32 {
        let on = |b: u32| bits & (1 << b) != 0;
        let mut s = Screen {
            message: if on(0) { "On air" } else { "" }.into(),
            timer_white: on(1),
            media: on(2).then(|| Clone::clone(&media)),
            media_white: on(3),
            ..Screen::default()
        };
        if on(4) {
            s.to_preview(Section::Timer);
            s.message = if on(5) { "Next" } else { "" }.into();
            s.timer_white = on(5);
        }
        if on(5) {
            s.to_preview(Section::Media);
        }
        let state = ScreenState::new("id".into(), "1".into(), "".into(), (16, 9), &s, &Picked);
        let look = |s: &Screen| {
            json!({
                "message": s.message, "media": s.media.is_some(),
                "ground": hex(s.background_rgb()), "ink": hex(s.ink([255; 3])),
            })
        };
        all.push(json!({
            "screen": state, "live": look(&s.live()), "preview": look(&s.preview()),
        }));
    }
    all
}

#[test]
fn the_pages_vectors_are_what_core_says() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/vectors.json");
    let now = format!("{}\n", vectors());
    if std::env::var_os("SERAPHIM_WRITE_VECTORS").is_some() {
        std::fs::write(&path, &now).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        kept.trim_end() == now.trim_end(),
        "the face changed: write web/vectors.json again (see this file's top), then run \
         node --test crates/seraphim-remote/web/face.test.mjs"
    );
}
