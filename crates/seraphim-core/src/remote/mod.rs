//! The remote: a phone, tablet or TV on the local network, showing a screen or running
//! the show from a web page Seraphim serves (docs/proposals/remote-control.md).
//!
//! Pure: what a device is sent ([`state`]), who the devices are ([`devices`]), the PIN
//! and its limits ([`pin`]), the QR code ([`qr`]), the videos it plays ([`videos`]), a screen's live
//! picture ([`live`]) and which requests a device may make
//! ([`check`]). The server itself is the `seraphim-remote` crate.

pub mod devices;
pub mod live;
pub mod picture;
pub mod pin;
pub mod qr;
pub mod share;
pub mod state;
pub mod videos;

use crate::control::{MaskChange, MediaChange, Request, Target, Timer};
use crate::settings::{IMAGE_SCALE, MEDIA_OFFSET, MEDIA_SLOTS, ROTATION_DEG, VIDEO_VOLUME};
use crate::show::{ClockMode, MAX_COUNTDOWN_SECS};

/// The port the server listens on unless Settings says otherwise.
pub const DEFAULT_PORT: u16 = 7420;

/// The longest message a device may send, characters: as long as `state` reports.
pub const MAX_MESSAGE_CHARS: usize = 500;

/// Why a device's request isn't carried out ([`check`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// The audience doesn't see that screen.
    #[error("that screen isn't open to devices")]
    Shut,
    /// Seraphim takes it from scripts on the PC, not from another device.
    #[error("not a request a remote may make")]
    NotForRemotes,
    /// One screen, by its number (or `V1` for a virtual one).
    #[error("a remote names one screen, by its number")]
    Screen,
    /// A length, time of day or message out of range.
    #[error("a value out of range")]
    Value,
}

/// Whether a Control device may make this request.
///
/// The show only: the timer, the message, the media in the Show panel's places, masks,
/// patterns, blackouts, Preview and Live, the soundboard and the volume. Nothing that changes the displays, reads or writes files, changes
/// settings, or starts and stops Seraphim.
///
/// # Errors
///
/// Why not.
pub fn check(r: &Request) -> Result<(), Refused> {
    match r {
        Request::Timer { target, timer, .. } => one_screen(target).and_then(|()| in_range(timer)),
        // The Show panel's focus is the PC's.
        Request::Live { focused: true, .. }
        | Request::Clear { focused: true, .. }
        | Request::Focus { .. } => Err(Refused::NotForRemotes),
        Request::Blackout { target, .. }
        | Request::BlackoutOthers { target, .. }
        | Request::Live { target, .. }
        | Request::SyncScreens { target, .. }
        | Request::SyncVideos { target, .. }
        | Request::Pattern { target, .. }
        | Request::Clear { target, .. } => one_screen(target),
        Request::Media { target, recent, .. } => one_screen(target).and_then(|()| match recent {
            Some(n) => within((1..=MEDIA_SLOTS).contains(n)),
            None => Ok(()),
        }),
        // A device never names one of the PC's files.
        Request::MediaSet {
            change: MediaChange::Subtitles(crate::subtitles::Subtitles::File(_)),
            ..
        } => Err(Refused::NotForRemotes),
        Request::MediaSet { target, change } => one_screen(target).and_then(|()| {
            within(match change {
                MediaChange::Volume(v) => VIDEO_VOLUME.contains(v),
                MediaChange::Size(s) => IMAGE_SCALE.contains(s),
                MediaChange::Position { x, y } => {
                    MEDIA_OFFSET.contains(x) && MEDIA_OFFSET.contains(y)
                }
                MediaChange::Rotate(d) => ROTATION_DEG.contains(d),
                MediaChange::Subtitles(_)
                | MediaChange::Mirror(_)
                | MediaChange::Pause(_)
                | MediaChange::Loop(_)
                | MediaChange::Mute(_)
                | MediaChange::Seek(_)
                | MediaChange::Fit(_)
                | MediaChange::White(_) => true,
            })
        }),
        Request::Mask { target, change, .. } => one_screen(target).and_then(|()| {
            within(match change {
                // As show::parse_aspect takes them.
                MaskChange::Shape { w, h } => {
                    (0.1..=10.0).contains(&(f64::from(*w) / f64::from(*h)))
                }
                MaskChange::White(_) | MaskChange::Off => true,
            })
        }),
        Request::Volume { percent, .. } if *percent > 100 => Err(Refused::Value),
        Request::Preview { .. }
        | Request::Sound { .. }
        | Request::Panic { .. }
        | Request::Music { .. }
        | Request::MusicShuffle
        | Request::Cue { .. }
        | Request::Volume { .. }
        | Request::Mute { .. } => Ok(()),
        // Named one by one, so a new request is refused until someone decides.
        Request::Audience { .. }
        | Request::ProfileLoad { .. }
        | Request::ProfileSave { .. }
        | Request::ProfileDelete { .. }
        | Request::Camera { .. }
        | Request::MediaOpen { .. }
        | Request::Cameras
        | Request::Reset { .. }
        | Request::SyncOffset { .. }
        | Request::State
        | Request::Restart
        | Request::Quit
        | Request::DemoDisplay { .. }
        | Request::Identify { .. }
        | Request::Window { .. }
        | Request::Setting { .. }
        | Request::Ddc { .. }
        | Request::UpdateCheck { .. }
        | Request::Screenshot { .. } => Err(Refused::NotForRemotes),
    }
}

/// The screen a request that passed [`check`] is about, as a device names it; none for
/// the show as a whole.
pub fn screen_of(r: &Request) -> Option<String> {
    match r {
        Request::Timer { target, .. }
        | Request::Blackout { target, .. }
        | Request::BlackoutOthers { target, .. }
        | Request::Live { target, .. }
        | Request::SyncScreens { target, .. }
        | Request::SyncVideos { target, .. }
        | Request::Pattern { target, .. }
        | Request::Clear { target, .. }
        | Request::Media { target, .. }
        | Request::MediaSet { target, .. }
        | Request::Mask { target, .. } => match target {
            Target::Number(n) => Some(n.to_string()),
            Target::Id(id) => Some(id.clone()),
            Target::All | Target::Audience | Target::Focused => None,
        },
        _ => None,
    }
}

fn within(ok: bool) -> Result<(), Refused> {
    ok.then_some(()).ok_or(Refused::Value)
}

/// A device is never told a display's id (its serial is in it), so it can't send one.
fn one_screen(t: &Target) -> Result<(), Refused> {
    match t {
        Target::Number(_) => Ok(()),
        Target::Id(id) if is_virtual(id) => Ok(()),
        Target::Id(_) | Target::All | Target::Audience | Target::Focused => Err(Refused::Screen),
    }
}

/// Whether a screen's id is a virtual screen's: `V` and its number.
pub fn is_virtual(id: &str) -> bool {
    id.strip_prefix('V')
        .is_some_and(|n| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether a window with this title shows the devices' page: a browser puts its own name,
/// and how many more pages it has, after the page's.
pub fn is_page_title(window: &str) -> bool {
    /// `remote-title`, which the page takes for its own.
    const PAGE: &str = "Seraphim";
    window
        .strip_prefix(PAGE)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

fn in_range(t: &Timer) -> Result<(), Refused> {
    let length = |s: i64| (0..=MAX_COUNTDOWN_SECS).contains(&s);
    let time = |m: u32| m <= 24 * 60;
    let ok = match t {
        Timer::Start { secs } => length(*secs),
        Timer::To { minute_of_day } => time(*minute_of_day),
        Timer::Set { mode } => match mode {
            ClockMode::Minutes { secs } => length(*secs),
            ClockMode::Until { minute_of_day } => time(*minute_of_day),
            ClockMode::Clock | ClockMode::Stopwatch => true,
        },
        Timer::Adjust { secs } => length(secs.saturating_abs()),
        Timer::Message { text } => {
            text.chars().count() <= MAX_MESSAGE_CHARS && !text.chars().any(char::is_control)
        }
        Timer::Clock
        | Timer::Stopwatch
        | Timer::Pause
        | Timer::Reset
        | Timer::Lap
        | Timer::White(_)
        | Timer::Off => true,
    };
    within(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Request {
        let words: Vec<String> = s.split(' ').map(str::to_owned).collect();
        crate::control::parse(&words).unwrap()
    }

    #[test]
    fn the_page_is_known_by_its_title() {
        for yes in [
            "Seraphim",
            "Seraphim - Google Chrome",
            "Seraphim and 2 more pages - Personal - Microsoft Edge",
            "Seraphim — Mozilla Firefox",
        ] {
            assert!(is_page_title(yes), "{yes}");
        }
        for no in ["", "Seraphims", "Arty2/seraphim - Google Chrome"] {
            assert!(!is_page_title(no), "{no}");
        }
    }

    #[test]
    fn a_remote_runs_the_show_and_nothing_else() {
        for ok in [
            "timer 1 set 15",
            "timer 2 pause",
            "timer V1 message Two minutes",
            "blackout 1",
            "blackout others 2",
            "live 1 timer",
            "clear 1",
            "sound 4",
            "sound stop all",
            "sound 0",
            "volume 30",
            "cue heads-up",
            "panic",
            "pattern 1 grid",
            "mask V1 16:9",
            "timer A 5",
            "media 2 4",
            "media 2 pause",
            "media 2 seek 1:30",
            "media 2 position 10 -10",
            "media 2 rotate 90",
            "media 2 mirror vertical",
            "media 2 subtitles off",
            "media 2 subtitles track 2",
            "sync videos 2 on",
            "timer 1 white",
        ] {
            assert_eq!(check(&p(ok)), Ok(()), "{ok}");
        }
        for no in [
            "quit",
            "restart",
            "update",
            "state",
            "setting check_updates off",
            "profile load Stage",
            "profile save Stage",
            "profile delete Stage",
            "brightness 1 0",
            "screenshot 1 a.png",
            "window hide",
            "reset",
            "cameras",
            "media 1 camera USB",
            "media 1 open a.png",
            "media 1 open https://example.com/a",
        ] {
            assert_eq!(check(&p(no)), Err(Refused::NotForRemotes), "{no}");
        }
    }

    #[test]
    fn a_remote_names_one_screen_and_values_in_range() {
        for t in ["all", "audience", "DEL-1-2", "V", "V1x"] {
            assert_eq!(
                check(&p(&format!("blackout {t} on"))),
                Err(Refused::Screen),
                "{t}"
            );
        }
        let shape = |w, h| Request::Mask {
            target: Target::Number(1),
            change: MaskChange::Shape { w, h },
            hold: true,
        };
        let set = |change| Request::MediaSet {
            target: Target::Number(1),
            change,
        };
        for bad in [
            shape(0, 0),
            shape(1, 0),
            shape(1, 11),
            set(MediaChange::Size(0)),
            set(MediaChange::Volume(201)),
            set(MediaChange::Position { x: 0, y: i32::MIN }),
            set(MediaChange::Rotate(360)),
            Request::Media {
                target: Target::Number(1),
                recent: Some(0),
                hold: true,
            },
        ] {
            assert_eq!(check(&bad), Err(Refused::Value), "{bad:?}");
        }
        let timer = |timer| Request::Timer {
            target: Target::Number(1),
            timer,
            hold: true,
        };
        for bad in [
            Timer::Start { secs: -1 },
            Timer::Start {
                secs: MAX_COUNTDOWN_SECS + 1,
            },
            Timer::Adjust { secs: i64::MIN },
            Timer::To {
                minute_of_day: 1441,
            },
            Timer::Message {
                text: "x".repeat(MAX_MESSAGE_CHARS + 1),
            },
            Timer::Message {
                text: "a\u{1b}b".into(),
            },
        ] {
            assert_eq!(check(&timer(bad.clone())), Err(Refused::Value), "{bad:?}");
        }
    }
}
