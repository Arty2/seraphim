//! The remote: a phone, tablet or TV on the local network, showing a screen or running
//! the show from a web page Seraphim serves (docs/proposals/remote-control.md).
//!
//! Pure: what a device is sent ([`state`]), who the devices are ([`devices`]), the PIN
//! and its limits ([`pin`]), the QR code ([`qr`]) and which requests a device may make
//! ([`check`]). The server itself is the `seraphim-remote` crate.

pub mod devices;
pub mod pin;
pub mod qr;
pub mod state;

use crate::control::{Request, Target, Timer};
use crate::show::{ClockMode, MAX_COUNTDOWN_SECS};

/// The port the server listens on unless Settings says otherwise.
pub const DEFAULT_PORT: u16 = 7420;

/// The longest message a device may send, characters: as long as `state` reports.
pub const MAX_MESSAGE_CHARS: usize = 500;

/// Why a device's request isn't carried out ([`check`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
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
/// The show only: the timer, the message, blackouts, Preview and Live, the soundboard
/// and the volume. Nothing that changes the displays, reads or writes files, changes
/// settings, or starts and stops Seraphim.
///
/// # Errors
///
/// Why not.
pub fn check(r: &Request) -> Result<(), Refused> {
    match r {
        Request::Timer { target, timer, .. } => one_screen(target).and_then(|()| in_range(timer)),
        Request::Blackout { target, .. }
        | Request::BlackoutOthers { target, .. }
        | Request::Live { target, .. }
        | Request::SyncScreens { target, .. }
        | Request::Clear { target, .. } => one_screen(target),
        Request::Volume { percent } if *percent > 100 => Err(Refused::Value),
        Request::Preview { .. }
        | Request::Sound { .. }
        | Request::Panic { .. }
        | Request::Music { .. }
        | Request::MusicShuffle
        | Request::Cue { .. }
        | Request::Volume { .. }
        | Request::Mute { .. } => Ok(()),
        // Named one by one, so a new request is refused until someone decides.
        Request::Pattern { .. }
        | Request::Audience { .. }
        | Request::ProfileLoad { .. }
        | Request::Media { .. }
        | Request::Camera { .. }
        | Request::Cameras
        | Request::Reset { .. }
        | Request::SyncOffset { .. }
        | Request::State
        | Request::Restart
        | Request::Quit
        | Request::Identify { .. }
        | Request::Window { .. }
        | Request::Setting { .. }
        | Request::Ddc { .. }
        | Request::UpdateCheck { .. }
        | Request::Screenshot { .. } => Err(Refused::NotForRemotes),
    }
}

/// A device is never told a display's id (its serial is in it), so it can't send one.
fn one_screen(t: &Target) -> Result<(), Refused> {
    match t {
        Target::Number(_) => Ok(()),
        Target::Id(id) if is_virtual(id) => Ok(()),
        Target::Id(_) | Target::All | Target::Audience => Err(Refused::Screen),
    }
}

/// Whether a screen's id is a virtual screen's: `V` and its number.
pub fn is_virtual(id: &str) -> bool {
    id.strip_prefix('V')
        .is_some_and(|n| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()))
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
        Timer::Clock | Timer::Stopwatch | Timer::Pause | Timer::Reset | Timer::Lap | Timer::Off => {
            true
        }
    };
    ok.then_some(()).ok_or(Refused::Value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Request {
        let words: Vec<String> = s.split(' ').map(str::to_owned).collect();
        crate::control::parse(&words).unwrap()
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
            "brightness 1 0",
            "screenshot 1 a.png",
            "window hide",
            "reset",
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
