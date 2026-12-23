//! Videos played on devices: their files' ids and types, which part of one is asked for,
//! and where a video plays that no player on the PC plays.

use std::fmt::Write as _;
use std::ops::Range;

use sha2::Digest as _;

use super::state::Played;

/// What a device calls the video file `name`: nothing of its name or place can be read
/// from it. `salt` is random, another each time the server starts, so an old page never
/// takes one file for another.
pub fn id(salt: &[u8], name: &str) -> String {
    let hash = sha2::Sha256::new()
        .chain_update(salt)
        .chain_update(name)
        .finalize();
    hash.iter()
        .take(16)
        .fold(String::with_capacity(32), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// A video file's type for a browser, by its ending.
///
/// A `.mov` says MP4: they are one family, and browsers refuse the other name for files
/// they can play.
pub fn mime(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map_or("", |(_, e)| e);
    match ending.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "mpg" | "mpeg" => "video/mpeg",
        "ts" | "m2ts" => "video/mp2t",
        _ => "application/octet-stream",
    }
}

/// What a request asks of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Whole,
    /// These bytes; never empty, never past its end.
    Bytes(Range<u64>),
    /// Bytes it doesn't have.
    Outside,
}

/// The part of a file of `length` bytes a `Range` header asks for. Several at once, or a
/// header that isn't understood, get the whole file, as HTTP allows.
pub fn part(range: Option<&str>, length: u64) -> Part {
    let Some((from, to)) = range
        .and_then(|r| r.trim().strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'))
    else {
        return Part::Whole;
    };
    let number = |s: &str| {
        let s = s.trim();
        let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| s.parse::<u64>().unwrap_or(u64::MAX))
    };
    let bytes = match (number(from), number(to)) {
        (Some(from), Some(to)) if from <= to => from..to.saturating_add(1).min(length),
        (Some(from), None) if to.trim().is_empty() => from..length,
        // The last so many.
        (None, Some(last)) if from.trim().is_empty() => length.saturating_sub(last)..length,
        _ => return Part::Whole,
    };
    if bytes.is_empty() {
        Part::Outside
    } else {
        Part::Bytes(bytes)
    }
}

/// How a video plays, as its screen has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Playing {
    pub paused: bool,
    pub looping: bool,
    /// None while it isn't known.
    pub length_ms: Option<u64>,
}

/// A video on a virtual screen with a show of its own: no player on the PC plays it, so
/// its place is counted here and the devices play it from that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    /// The media's name.
    name: String,
    /// Where it was, ms, …
    at_ms: u64,
    /// … and when, ms since 1970; none while it's paused.
    since_ms: Option<u64>,
    looping: bool,
    length_ms: Option<u64>,
}

impl Counted {
    /// `before` carried on: another video starts from its beginning, a pause holds its
    /// place, and Play at the end starts it over.
    pub fn follow(before: Option<Self>, name: &str, how: Playing, now_ms: u64) -> Self {
        let mut c = before.filter(|b| b.name == name).unwrap_or_else(|| Self {
            name: name.to_owned(),
            at_ms: 0,
            since_ms: None,
            looping: how.looping,
            length_ms: how.length_ms,
        });
        let plays = c.since_ms.is_some();
        if plays == how.paused || c.looping != how.looping {
            c.at_ms = c.at(now_ms);
            c.since_ms = (!how.paused).then_some(now_ms);
            if !plays && !how.paused && c.is_over(now_ms) {
                c.at_ms = 0;
            }
        }
        c.looping = how.looping;
        c.length_ms = how.length_ms;
        c
    }

    /// Whether `name` starts playing now, `before` being what the screen had: its file may
    /// be another one than when its length was read.
    pub fn starts(before: Option<&Self>, name: &str, how: Playing) -> bool {
        !how.paused && before.is_none_or(|b| b.name != name || b.since_ms.is_none())
    }

    fn at(&self, now_ms: u64) -> u64 {
        let on = self.since_ms.map_or(0, |s| now_ms.saturating_sub(s));
        let at = self.at_ms.saturating_add(on);
        match self.length_ms.filter(|l| *l > 0) {
            Some(l) if self.looping => at % l,
            Some(l) => at.min(l),
            None => at,
        }
    }

    /// How long until it ends by itself, ms; none when it's paused, loops, or its length
    /// isn't known.
    pub fn left_ms(&self, now_ms: u64) -> Option<u64> {
        self.since_ms?;
        let length = self.length_ms.filter(|l| *l > 0 && !self.looping)?;
        Some(length - self.at(now_ms))
    }

    fn is_over(&self, now_ms: u64) -> bool {
        self.left_ms(now_ms) == Some(0)
    }

    /// Played on from `at_ms`.
    pub fn seek(&mut self, at_ms: u64, now_ms: u64) {
        self.at_ms = at_ms;
        self.since_ms = self.since_ms.map(|_| now_ms);
    }

    /// As a device is told: a length that isn't known it finds in the file.
    pub fn played(&self) -> Played {
        Played {
            length_ms: self.length_ms,
            at_ms: self.at_ms,
            since_ms: self.since_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_tells_nothing_and_changes_with_the_salt() {
        let a = id(b"one", r"C:\Users\ann\opening.mp4");
        assert_eq!(a, id(b"one", r"C:\Users\ann\opening.mp4"));
        assert_ne!(a, id(b"two", r"C:\Users\ann\opening.mp4"));
        assert_ne!(a, id(b"one", r"C:\Users\ann\closing.mp4"));
        assert!(a.len() == 32 && a.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn every_video_seraphim_takes_has_a_type() {
        for ending in crate::video::VIDEO_TYPES {
            assert!(
                mime(&format!("a.{ending}")).starts_with("video/"),
                "{ending}"
            );
        }
        assert_eq!(mime("OPENING.MP4"), "video/mp4");
    }

    #[test]
    fn the_part_asked_for() {
        for (range, part_of_100) in [
            (None, Part::Whole),
            (Some("bytes=0-"), Part::Bytes(0..100)),
            (Some("bytes=0-0"), Part::Bytes(0..1)),
            (Some("bytes=10-19"), Part::Bytes(10..20)),
            (Some("bytes=90-500"), Part::Bytes(90..100)),
            (Some("bytes=-10"), Part::Bytes(90..100)),
            (Some("bytes=-500"), Part::Bytes(0..100)),
            (Some("bytes=100-"), Part::Outside),
            (Some("bytes=-0"), Part::Outside),
            (Some("bytes=99999999999999999999999-"), Part::Outside),
            (Some("bytes=20-10"), Part::Whole),
            (Some("bytes=0-1,5-6"), Part::Whole),
            (Some("bytes=-"), Part::Whole),
            (Some("bytes=a-b"), Part::Whole),
            (Some("bytes=+1-2"), Part::Whole),
            (Some("lines=1-2"), Part::Whole),
        ] {
            assert_eq!(part(range, 100), part_of_100, "{range:?}");
        }
        assert_eq!(part(Some("bytes=0-"), 0), Part::Outside);
    }

    #[test]
    fn a_video_starts_when_chosen_or_played_again() {
        let playing = Counted::follow(None, "a.mp4", PLAYS, 0);
        let paused = Counted::follow(None, "a.mp4", PAUSED, 0);
        for (before, name, how, starts) in [
            (None, "a.mp4", PLAYS, true),
            (None, "a.mp4", PAUSED, false),
            (Some(&playing), "a.mp4", PLAYS, false),
            (Some(&playing), "b.mp4", PLAYS, true),
            (Some(&playing), "a.mp4", PAUSED, false),
            (Some(&paused), "a.mp4", PLAYS, true),
        ] {
            assert_eq!(Counted::starts(before, name, how), starts, "{before:?}");
        }
    }

    #[test]
    fn a_counted_video_starts_pauses_seeks_and_starts_over_as_another() {
        let told = |c: &Counted| (c.played().at_ms, c.played().since_ms);
        let c = Counted::follow(None, "a.mp4", PLAYS, 1_000);
        assert_eq!(told(&c), (0, Some(1_000)));
        // Only playing on: nothing new to tell.
        let c = Counted::follow(Some(c), "a.mp4", PLAYS, 9_000);
        assert_eq!(told(&c), (0, Some(1_000)));
        let c = Counted::follow(Some(c), "a.mp4", PAUSED, 11_000);
        assert_eq!(told(&c), (10_000, None));
        let mut c = Counted::follow(Some(c), "a.mp4", PLAYS, 60_000);
        assert_eq!(told(&c), (10_000, Some(60_000)));
        c.seek(30_000, 61_000);
        assert_eq!(told(&c), (30_000, Some(61_000)));
        let mut c = Counted::follow(Some(c), "b.mp4", PAUSED, 70_000);
        assert_eq!(told(&c), (0, None));
        c.seek(5_000, 71_000);
        assert_eq!(told(&c), (5_000, None));
    }

    const PLAYS: Playing = Playing {
        paused: false,
        looping: false,
        length_ms: None,
    };
    const PAUSED: Playing = Playing {
        paused: true,
        ..PLAYS
    };

    #[test]
    fn a_counted_video_ends_and_play_starts_it_over() {
        let length_ms = Some(60_000);
        let plays = Playing { length_ms, ..PLAYS };
        let paused = Playing {
            length_ms,
            ..PAUSED
        };
        let c = Counted::follow(None, "a.mp4", plays, 0);
        assert_eq!(c.left_ms(10_000), Some(50_000));
        assert_eq!(c.left_ms(90_000), Some(0));
        // Noted late: it stands at its end, not past it.
        let c = Counted::follow(Some(c), "a.mp4", paused, 180_000);
        assert_eq!((c.played().at_ms, c.left_ms(180_000)), (60_000, None));
        let c = Counted::follow(Some(c), "a.mp4", plays, 200_000);
        assert_eq!(c.left_ms(200_000), Some(60_000));
    }

    #[test]
    fn a_counted_loop_goes_round_and_keeps_its_place_when_it_no_longer_loops() {
        let once = Playing {
            length_ms: Some(60_000),
            ..PLAYS
        };
        let round = Playing {
            looping: true,
            ..once
        };
        let c = Counted::follow(None, "a.mp4", round, 0);
        assert_eq!(c.left_ms(90_000), None);
        let c = Counted::follow(Some(c), "a.mp4", once, 130_000);
        assert_eq!(c.left_ms(130_000), Some(50_000));
    }
}
