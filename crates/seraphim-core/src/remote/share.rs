//! What a device shares, its camera or its screen, on its way to a player.
//!
//! The page sends [`Unit`]s, pictures and sound as its browser encoded them, several in one
//! body ([`units`]). A [`Film`] writes them as Matroska without an end, which mpv plays from
//! its standard input: one for each player, as each starts and skips at its own place.

use serde::{Deserialize, Serialize};

/// The most a body of units may hold, bytes: one large whole picture, and what waited with it.
pub const MAX_BODY: usize = 2 * 1024 * 1024;
/// The most a still may, bytes: it's a few hundred pixels wide.
pub const MAX_STILL: usize = 128 * 1024;
/// The longest side a device may share, pixels: as large as a decoder surely takes.
const MAX_SIDE: u16 = 4096;
/// A unit's kind, its time and its length, before its bytes.
const UNIT_HEAD: usize = 9;

/// How the pictures are encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// As Annex B, each whole picture with its parameters.
    H264,
    Vp8,
}

/// What a device shares: told before its first unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    pub codec: Codec,
    /// At first: a phone that's turned goes on in another shape.
    pub width: u16,
    pub height: u16,
    /// Opus, 48 kHz stereo, comes along.
    #[serde(default)]
    pub sound: bool,
}

/// What a device's picture is made of: told with each body, as the camera comes and goes
/// over a shared screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sends {
    Camera,
    Screen,
    /// Both, put together as the device's `Layout` says.
    Both,
}

impl Sends {
    /// By its word in the path a body is sent to.
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "camera" => Some(Self::Camera),
            "screen" => Some(Self::Screen),
            "both" => Some(Self::Both),
            _ => None,
        }
    }
}

impl Format {
    /// Whether a player can be given it.
    pub fn is_fine(&self) -> bool {
        (1..=MAX_SIDE).contains(&self.width) && (1..=MAX_SIDE).contains(&self.height)
    }

    /// How large the pictures are now, going by the shape of the latest small one: they
    /// change it when the device or its camera is turned.
    pub fn size_now(&self, still: Option<(u32, u32)>) -> (u32, u32) {
        let first = (u32::from(self.width), u32::from(self.height));
        let Some((w, h)) = still.filter(|(w, h)| *w > 0 && *h > 0) else {
            return first;
        };
        // `n` of `of`, scaled to `to`: rounded, and never nothing.
        let scaled = |n: u32, of: u32, to: u32| {
            let n = (u64::from(n) * u64::from(to) + u64::from(of) / 2) / u64::from(of);
            u32::try_from(n.max(1)).unwrap_or(to)
        };
        let (long, most) = (first.0.max(first.1), w.max(h));
        // The small one's sides are rounded: the same shape is the very same size.
        for (fw, fh) in [first, (first.1, first.0)] {
            if scaled(fw, long, most).abs_diff(w) <= 1 && scaled(fh, long, most).abs_diff(h) <= 1 {
                return (fw, fh);
            }
        }
        (scaled(w, most, long), scaled(h, most, long))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One that needs those before it.
    Picture,
    /// One that stands on its own: a player starts there.
    Whole,
    Sound,
}

/// One picture, or a moment of sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub kind: Kind,
    /// By the device's own clock, ms.
    pub at_ms: u32,
    pub bytes: Vec<u8>,
}

/// The units in a body: each a byte for its kind (0 a picture, 1 a whole one, 2 sound), its
/// time and its length (32 bits, the high byte first), then its bytes. `None` when it's
/// anything else.
pub fn units(mut body: &[u8]) -> Option<Vec<Unit>> {
    let mut out = Vec::new();
    while !body.is_empty() {
        let (head, rest) = body.split_at_checked(UNIT_HEAD)?;
        let number = |at: usize| u32::from_be_bytes([0, 1, 2, 3].map(|i| head[at + i]));
        let kind = match head[0] {
            0 => Kind::Picture,
            1 => Kind::Whole,
            2 => Kind::Sound,
            _ => return None,
        };
        let (bytes, rest) = rest.split_at_checked(usize::try_from(number(5)).ok()?)?;
        if bytes.is_empty() {
            return None;
        }
        out.push(Unit {
            kind,
            at_ms: number(1),
            bytes: bytes.to_vec(),
        });
        body = rest;
    }
    Some(out)
}

/// How fast to play what's `behind` seconds late: a little faster until it's caught up.
///
/// A player that stood still for a moment (the network did) would else stay late for good.
/// `now` is how fast it plays: it goes back to 1 only well within what sets it off, or it
/// would change all the time.
pub fn speed(behind: f64, now: f64) -> f64 {
    /// What a player keeps to play smoothly: a third of a second with sound.
    const FINE: f64 = 0.4;
    const LATE: f64 = 0.6;
    /// Heard as little else than haste.
    const FASTER: f64 = 1.1;
    /// Further back it isn't worth listening to.
    const FAR: f64 = 1.5;
    const MUCH_FASTER: f64 = 2.0;
    if behind > FAR {
        MUCH_FASTER
    } else if behind > LATE || (behind > FINE && now > 1.0) {
        FASTER
    } else {
        1.0
    }
}

const PICTURES: u8 = 1;
const SOUND: u8 = 2;
/// A Matroska length that's not known.
const NO_END: [u8; 8] = [0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
/// A block's time is 16 bits from its cluster's: another cluster well before that's full.
const CLUSTER_MS: u64 = 20_000;

/// 20 ms of silence, as Opus.
const SILENCE: [u8; 3] = [0xFC, 0xFF, 0xFE];
/// How long a piece of Opus is, as browsers and [`SILENCE`] have it, ms.
const SOUND_MS: u64 = 20;
/// With no sound for this long, there's silence instead: a player would else wait for it, and
/// the pictures with it. Sound comes well within it.
const SOUND_LATE_MS: u64 = 120;
/// The most silence written at once: over a longer gap a player goes by itself.
const MOST_SILENCE_MS: u64 = 1_000;

/// Writes units as one film for one player.
#[derive(Debug)]
pub struct Film {
    format: Format,
    /// The current cluster's time; none before the first whole picture.
    cluster: Option<u64>,
    /// The last picture's or sound's time in the film, ms.
    last: u64,
    /// Up to where there's sound, ms.
    heard: u64,
    /// The newest unit's time, the device's and the film's; none after a skip.
    from: Option<(u32, u64)>,
}

impl Film {
    pub fn new(format: Format) -> Self {
        Self {
            format,
            cluster: None,
            last: 0,
            heard: 0,
            from: None,
        }
    }

    /// The same one, from its start.
    pub fn afresh(&self) -> Self {
        Self::new(self.format)
    }

    /// Up to where the film goes, ms: what a player that isn't late shows now.
    pub fn end_ms(&self) -> u64 {
        self.last
    }

    /// The next unit, in its own time. None for what no player could use: before the first
    /// whole picture, or not what it says it is.
    pub fn add(&mut self, unit: &Unit) -> Option<Vec<u8>> {
        let at = match self.from {
            // The device's clock may go round, and sound a little back.
            Some((theirs, ours)) => {
                let since = unit.at_ms.wrapping_sub(theirs).cast_signed();
                ours.saturating_add_signed(since.into())
            }
            None => self.last + 1,
        };
        let out = self.write(unit, at)?;
        // From the newest each time: from the first, it would be too far after 25 days. Not
        // from an older one, whose time may have been cut off at the film's start.
        if self.from.is_none_or(|(_, ours)| at > ours) {
            self.from = Some((unit.at_ms, at));
        }
        Some(out)
    }

    /// One that's past already, needed only for those after it: a player goes over it as fast
    /// as it can. No sound.
    pub fn hurry(&mut self, unit: &Unit) -> Option<Vec<u8>> {
        self.from = None;
        if unit.kind == Kind::Sound {
            return None;
        }
        self.write(unit, self.last + 1)
    }

    /// Units were left out: the next one follows the last at once.
    pub fn skipped(&mut self) {
        self.from = None;
    }

    fn write(&mut self, unit: &Unit, at: u64) -> Option<Vec<u8>> {
        let sound = unit.kind == Kind::Sound;
        if sound && !self.format.sound {
            return None;
        }
        let h264 = !sound && self.format.codec == Codec::H264;
        let bytes = if h264 {
            std::borrow::Cow::Owned(with_lengths(&unit.bytes))
        } else {
            std::borrow::Cow::Borrowed(&unit.bytes)
        };
        if bytes.is_empty() {
            return None;
        }
        let mut out = Vec::with_capacity(bytes.len() + 64);
        if self.cluster.is_none() {
            if unit.kind != Kind::Whole {
                return None;
            }
            out = head(self.format, &unit.bytes)?;
        }
        let whole = unit.kind == Kind::Whole;
        let cluster = match self.cluster {
            Some(c) if !whole && at < c + CLUSTER_MS => c,
            _ => {
                out.extend([0x1F, 0x43, 0xB6, 0x75]);
                out.extend(NO_END);
                out.extend(element(&[0xE7], &at.to_be_bytes()));
                self.cluster = Some(at);
                at
            }
        };
        if self.format.sound && !sound {
            let due = at.saturating_sub(SOUND_LATE_MS);
            self.heard = self.heard.max(due.saturating_sub(MOST_SILENCE_MS));
            while self.heard + SOUND_MS <= due {
                out.extend(block(SOUND, true, cluster, self.heard, &SILENCE)?);
                self.heard += SOUND_MS;
            }
        }
        let track = if sound { SOUND } else { PICTURES };
        // Sound can always be started from.
        out.extend(block(track, whole || sound, cluster, at, &bytes)?);
        if sound {
            self.heard = self.heard.max(at + SOUND_MS);
        }
        self.last = self.last.max(at);
        Some(out)
    }
}

/// What `track` has at `at`, in the cluster of time `cluster`.
fn block(track: u8, whole: bool, cluster: u64, at: u64, bytes: &[u8]) -> Option<Vec<u8>> {
    let since = i64::try_from(at).ok()? - i64::try_from(cluster).ok()?;
    let [high, low] = i16::try_from(since).ok()?.to_be_bytes();
    let flags = if whole { 0x80 } else { 0 };
    let head = [0x80 | track, high, low, flags];
    Some(element(&[0xA3], &[&head[..], bytes].concat()))
}

/// An Annex B picture with each part's length in place of its start code, its parameters
/// left in: they may change on the way.
fn with_lengths(picture: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(picture.len() + 16);
    for u in super::live::units(picture) {
        out.extend((u.len() as u32).to_be_bytes());
        out.extend(u);
    }
    out
}

/// An element: its id, its length, what's in it.
fn element(id: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(id.len() + 8 + data.len());
    out.extend(id);
    // Always in eight bytes: the first says so, the rest hold it.
    let mut length = (data.len() as u64).to_be_bytes();
    length[0] = 0x01;
    out.extend(length);
    out.extend(data);
    out
}

fn elements(id: &[u8], parts: &[Vec<u8>]) -> Vec<u8> {
    element(id, &parts.concat())
}

/// The film's start, up to its first cluster. `first`: its first whole picture.
fn head(format: Format, first: &[u8]) -> Option<Vec<u8>> {
    let number = |id: &[u8], n: u32| element(id, &n.to_be_bytes());
    let ebml = elements(
        &[0x1A, 0x45, 0xDF, 0xA3],
        &[
            element(&[0x42, 0x82], b"matroska"),
            number(&[0x42, 0x87], 4),
            number(&[0x42, 0x85], 2),
        ],
    );
    let info = elements(
        &[0x15, 0x49, 0xA9, 0x66],
        &[
            // Times are in ms.
            number(&[0x2A, 0xD7, 0xB1], 1_000_000),
            element(&[0x4D, 0x80], b"Seraphim"),
            element(&[0x57, 0x41], b"Seraphim"),
        ],
    );
    let track = |n: u8, kind: u8, codec: &[u8]| {
        vec![
            element(&[0xD7], &[n]),
            element(&[0x73, 0xC5], &[n]),
            element(&[0x83], &[kind]),
            // No lacing: a block is one picture, or one piece of sound.
            element(&[0x9C], &[0]),
            element(&[0x86], codec),
        ]
    };
    let mut pictures = match format.codec {
        Codec::H264 => track(PICTURES, 1, b"V_MPEG4/ISO/AVC"),
        Codec::Vp8 => track(PICTURES, 1, b"V_VP8"),
    };
    if format.codec == Codec::H264 {
        pictures.push(element(&[0x63, 0xA2], &parameters(first)?));
    }
    pictures.push(elements(
        &[0xE0],
        &[
            number(&[0xB0], format.width.into()),
            number(&[0xBA], format.height.into()),
        ],
    ));
    let mut tracks = vec![elements(&[0xAE], &pictures)];
    if format.sound {
        let mut sound = track(SOUND, 2, b"A_OPUS");
        // Two channels, nothing to leave out at the start, 48 kHz, no gain.
        let opus = b"OpusHead\x01\x02\x00\x00\x80\xBB\x00\x00\x00\x00\x00";
        sound.push(element(&[0x63, 0xA2], opus));
        sound.push(elements(
            &[0xE1],
            &[
                element(&[0xB5], &48_000f64.to_be_bytes()),
                element(&[0x9F], &[2]),
            ],
        ));
        tracks.push(elements(&[0xAE], &sound));
    }
    let mut out = ebml;
    out.extend([0x18, 0x53, 0x80, 0x67]);
    out.extend(NO_END);
    out.extend(info);
    out.extend(elements(&[0x16, 0x54, 0xAE, 0x6B], &tracks));
    Some(out)
}

/// H.264's parameters as Matroska has them (an `avcC`), from a whole picture.
fn parameters(first: &[u8]) -> Option<Vec<u8>> {
    let of = |kind: u8| {
        super::live::units(first)
            .into_iter()
            .find(|u| u[0] & 0x1F == kind)
    };
    let (sequence, picture) = (of(7)?, of(8)?);
    let mut out = vec![1, *sequence.get(1)?, *sequence.get(2)?, *sequence.get(3)?];
    out.extend([0xFF, 0xE1]);
    out.extend(u16::try_from(sequence.len()).ok()?.to_be_bytes());
    out.extend(sequence);
    out.push(1);
    out.extend(u16::try_from(picture.len()).ok()?.to_be_bytes());
    out.extend(picture);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARED: Format = Format {
        codec: Codec::Vp8,
        width: 640,
        height: 360,
        sound: true,
    };

    fn unit(kind: Kind, at_ms: u32) -> Unit {
        Unit {
            kind,
            at_ms,
            bytes: vec![7; 5],
        }
    }

    #[test]
    fn the_size_follows_a_picture_that_turned() {
        let f = Format {
            width: 1920,
            height: 1080,
            ..SHARED
        };
        assert_eq!(f.size_now(None), (1920, 1080));
        assert_eq!(f.size_now(Some((0, 5))), (1920, 1080));
        assert_eq!(f.size_now(Some((480, 270))), (1920, 1080));
        assert_eq!(f.size_now(Some((270, 480))), (1080, 1920));
        assert_eq!(f.size_now(Some((480, 1))), (1920, 4));
        let phone = Format {
            width: 828,
            height: 1792,
            ..f
        };
        assert_eq!(phone.size_now(Some((222, 480))), (828, 1792));
        assert_eq!(phone.size_now(Some((480, 222))), (1792, 828));
    }

    #[test]
    fn a_share_goes_on_for_weeks() {
        let mut film = Film::new(SHARED);
        let day = 24 * 60 * 60 * 1000_u32;
        for n in 0..60u32 {
            assert!(film.add(&unit(Kind::Whole, day.wrapping_mul(n))).is_some());
        }
        assert_eq!(film.end_ms(), 59 * u64::from(day) + 1);
    }

    /// The times of the blocks in `film`, by its clusters' and their own.
    fn times(film: &[u8]) -> Vec<(u8, u64)> {
        let mut out = Vec::new();
        let mut cluster = 0;
        for at in 0..film.len() {
            let rest = &film[at..];
            if rest.starts_with(&[0x1F, 0x43, 0xB6, 0x75]) {
                let time = &rest[4 + 8 + 9..];
                cluster = u64::from_be_bytes(time[..8].try_into().unwrap());
            } else if rest.starts_with(&[0xA3, 0x01, 0, 0, 0, 0, 0, 0, 9]) {
                let since = i16::from_be_bytes([rest[10], rest[11]]);
                out.push((rest[9] & 0x7F, cluster.strict_add_signed(since.into())));
            }
        }
        out
    }

    #[test]
    fn a_body_is_units_or_nothing() {
        let one = [&[1u8, 0, 0, 1, 0, 0, 0, 0, 2][..], b"ab"].concat();
        let two = [&*one, &[2, 0, 0, 1, 5, 0, 0, 0, 1], b"c"].concat();
        let read = units(&two).unwrap();
        assert_eq!((read[0].kind, read[0].at_ms), (Kind::Whole, 256));
        assert_eq!((read[1].kind, &*read[1].bytes), (Kind::Sound, &b"c"[..]));
        assert_eq!(units(&[]), Some(Vec::new()));
        // Cut short anywhere, a length past its end, an unknown kind, an empty one.
        for cut in (1..two.len()).filter(|c| *c != one.len()) {
            assert_eq!(units(&two[..cut]), None, "{cut}");
        }
        for bad in [
            [0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF],
            [9, 0, 0, 0, 0, 0, 0, 0, 0],
            [0; 9],
        ] {
            assert_eq!(units(&bad), None);
        }
    }

    #[test]
    fn a_film_starts_whole_and_keeps_the_devices_time() {
        let mut f = Film::new(SHARED);
        assert_eq!(f.add(&unit(Kind::Sound, 0)), None);
        assert_eq!(f.add(&unit(Kind::Picture, 0)), None);
        let mut film = f.add(&unit(Kind::Whole, 5000)).unwrap();
        // Sound a little older than the picture before it, as it comes.
        for (kind, at) in [
            (Kind::Sound, 4990),
            (Kind::Picture, 5033),
            (Kind::Picture, 65_033),
        ] {
            film.extend(f.add(&unit(kind, at)).unwrap());
        }
        let units = |film: &[u8]| {
            let mut t = times(film);
            t.dedup();
            t
        };
        assert_eq!(units(&film), [(1, 1), (2, 0), (1, 34), (1, 60_034)]);
        assert_eq!(f.end_ms(), 60_034);
    }

    #[test]
    fn what_is_past_takes_no_time_and_a_skip_leaves_no_gap() {
        let mut f = Film::new(SHARED);
        let mut film = f.hurry(&unit(Kind::Whole, 1000)).unwrap();
        film.extend(f.hurry(&unit(Kind::Picture, 2000)).unwrap());
        assert_eq!(f.hurry(&unit(Kind::Sound, 2010)), None);
        film.extend(f.add(&unit(Kind::Picture, 2500)).unwrap());
        film.extend(f.add(&unit(Kind::Picture, 2540)).unwrap());
        f.skipped();
        film.extend(f.add(&unit(Kind::Whole, 9000)).unwrap());
        film.extend(f.add(&unit(Kind::Picture, 9040)).unwrap());
        assert_eq!(
            times(&film),
            [(1, 1), (1, 2), (1, 3), (1, 43), (1, 44), (1, 84)]
        );
    }

    #[test]
    fn a_shared_tab_that_says_nothing_is_silent_and_holds_nothing_up() {
        let film = |sound: &[u32]| {
            let mut f = Film::new(SHARED);
            let mut film = f.add(&unit(Kind::Whole, 0)).unwrap();
            for at in (20..=2000).step_by(20) {
                if sound.contains(&at) {
                    film.extend(f.add(&unit(Kind::Sound, at)).unwrap());
                }
                film.extend(f.add(&unit(Kind::Picture, at)).unwrap());
            }
            film
        };
        let silences = |film: &[u8]| film.windows(3).filter(|w| *w == SILENCE).count();
        // Up to a little before the last picture.
        assert_eq!(silences(&film(&[])), 94);
        let all: Vec<u32> = (0..=2000).step_by(20).collect();
        assert_eq!(silences(&film(&all)), 0);
        // A gap is filled, and only it.
        let but: Vec<u32> = all
            .into_iter()
            .filter(|a| !(500..700).contains(a))
            .collect();
        assert_eq!(silences(&film(&but)), 3);
    }

    #[test]
    fn the_devices_clock_may_go_round() {
        let mut f = Film::new(SHARED);
        let mut film = f.add(&unit(Kind::Whole, u32::MAX - 9)).unwrap();
        film.extend(f.add(&unit(Kind::Picture, 10)).unwrap());
        assert_eq!(times(&film), [(1, 1), (1, 21)]);
    }

    #[test]
    fn h264_without_its_parameters_starts_no_film() {
        let mut f = Film::new(Format {
            codec: Codec::H264,
            ..SHARED
        });
        let whole = |bytes: &[u8]| Unit {
            kind: Kind::Whole,
            at_ms: 0,
            bytes: bytes.to_vec(),
        };
        assert_eq!(f.add(&whole(&[0, 0, 1, 0x65, 1, 2])), None);
        assert_eq!(f.add(&whole(b"no start code")), None);
        let all = [
            0, 0, 0, 1, 0x67, 66, 0, 31, 9, 0, 0, 1, 0x68, 5, 0, 0, 1, 0x65, 1,
        ];
        let film = f.add(&whole(&all)).unwrap();
        let has = |part: &[u8]| film.windows(part.len()).any(|w| w == part);
        assert!(has(&[1, 66, 0, 31, 0xFF, 0xE1, 0, 5, 0x67, 66]));
        // Each part by its length.
        assert!(has(&[0, 0, 0, 2, 0x65, 1]));
    }

    #[test]
    fn a_late_player_hurries_until_it_has_caught_up() {
        assert!(speed(0.1, 1.0) == 1.0 && speed(0.5, 1.0) == 1.0);
        let faster = speed(0.7, 1.0);
        assert!(faster > 1.0 && speed(5.0, 1.0) > faster);
        // On until it's well within.
        assert!(speed(0.5, faster) > 1.0 && speed(0.3, faster) == 1.0);
    }
}
