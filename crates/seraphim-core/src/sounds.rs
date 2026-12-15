//! The soundboard: the files in the `assets\sounds\` folder beside the app.
//!
//! Numbered by button (`01_ding.wav`, `02_bells.wav`, `03_announcement.wav`, then the
//! user's own; only the number counts, the rest of the name is free), played once each from the bar at the window's right (the first nine with
//! Ctrl+1 … Ctrl+9). The shipped ones come in the release zip (made by `tools/make-assets`);
//! replacing a file switches its sound, and a missing one leaves its button empty.
//! Windows plays them, decoding whatever it supports: WAV, MP3, WMA, AAC/M4A, FLAC.
//! Also how the soundboard's popups show a length ([`clock`]) and a long name
//! ([`middle_cut`]), and where in a recording a sound is heard ([`audible_span`]), which
//! checks that sounds play whole. Pure: tested here.

/// The fewest buttons there are: the built-in sounds and one empty to add another. More
/// come as files are added (always one empty after the last), up to [`MAX_SLOTS`].
pub const SLOTS: usize = BUILT_IN + 1;
/// The buttons with a key: Ctrl+1 … Ctrl+9.
pub const KEYED_SLOTS: usize = 9;
/// The most buttons: a file's number has two digits.
pub const MAX_SLOTS: usize = 99;
/// The sounds shipped with Seraphim, first on the bar: the ding, the bells, the
/// announcement. A sound dropped on the bar goes after them (unless dropped on one).
pub const BUILT_IN: usize = 3;
/// The ding's button: rung at a countdown's Heads Up, if asked for.
pub const DING: usize = 0;
/// The bells' button: rung at a countdown's Time's Up, if asked for.
pub const BELLS: usize = 1;
/// The announcement's button.
pub const ANNOUNCEMENT: usize = 2;

/// A sound of your own shorter than this is a cue, like the built-in ones: it starts at
/// full level, and its popup has only its name and Replace.
pub const CUE_UNDER: std::time::Duration = std::time::Duration::from_secs(10);

/// Whether button `slot`'s sound fades in as it starts (its `length`, when known): yes
/// but for a cue (the built-in sounds, and your own under [`CUE_UNDER`]), heard sharp
/// from its first moment.
pub fn fades_in(slot: usize, length: Option<std::time::Duration>) -> bool {
    slot >= BUILT_IN && !length.is_some_and(|l| l < CUE_UNDER)
}

/// Sound files the slots take, by extension: what Windows plays itself.
pub const SOUND_TYPES: &[&str] = &["wav", "mp3", "wma", "m4a", "aac", "flac"];

/// The click's loudest sample, of full scale: headroom so nothing clips.
const PEAK: f32 = 0.6;

/// The Sync pattern's click as samples at `rate` Hz (−1 … 1): it starts at full level
/// on its first sample, so its moment is that sample's.
pub fn click(rate: u32) -> Vec<f32> {
    let n = (CLICK_SECS * rate as f32) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate as f32;
            (t * CLICK_HZ * std::f32::consts::TAU).cos() * (-t * CLICK_DECAY).exp() * PEAK
        })
        .collect()
}

/// White noise's level, of full scale: a hiss heard under a room's talk, not over it;
/// higher makes the Noise pattern's sound louder.
const HISS: f32 = 0.08;

/// White noise for the Noise pattern, filling `out` (−[`HISS`] … [`HISS`]) and carrying
/// the generator's `state` (xorshift32; any start but 0) on to the next call.
pub fn hiss(out: &mut [f32], state: &mut u32) {
    for v in out {
        let mut x = (*state).max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *state = x;
        // The top 24 bits as a fraction, 0 … 1, then centred.
        let unit = (x >> 8) as f32 / (1u32 << 24) as f32;
        *v = (unit * 2.0 - 1.0) * HISS;
    }
}

/// The click's length, seconds.
const CLICK_SECS: f32 = 0.012;
/// The click's pitch, Hz: high and short, so its moment is exact.
const CLICK_HZ: f32 = 2_000.0;
/// How fast the click dies, per second.
const CLICK_DECAY: f32 = 400.0;

/// The number a file's name starts with: two digits, then anything but a third digit
/// (`05_applause.mp3`, `05-applause.mp3`, `05 applause.mp3`, `05.mp3`). `None` for 00 or
/// a name without one.
pub fn leading_number(file_name: &str) -> Option<usize> {
    let b = file_name.as_bytes();
    if b.len() < 2
        || !b[..2].iter().all(u8::is_ascii_digit)
        || b.get(2).is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    let n = usize::from(b[0] - b'0') * 10 + usize::from(b[1] - b'0');
    (n > 0).then_some(n)
}

/// The button (0-based) a file in the sounds folder is for.
///
/// Its name starts with the button's number, two digits ([`leading_number`]; anything
/// may follow: `05_applause.mp3` is the fifth button, Ctrl+5). `None` for any other
/// file, or one that isn't a sound or a playlist ([`crate::playlist`]).
pub fn slot_of(file_name: &str) -> Option<usize> {
    let n = leading_number(file_name)?;
    let ext = file_name.rsplit_once('.')?.1.to_ascii_lowercase();
    if !SOUND_TYPES.contains(&ext.as_str())
        && !crate::playlist::PLAYLIST_TYPES.contains(&ext.as_str())
    {
        return None;
    }
    (n <= MAX_SLOTS).then(|| n - 1)
}

/// The separators a number may have after it, taken off for a button's name.
const SEPARATORS: [char; 3] = ['_', '-', ' '];

/// `name` without the number in front (and the separator after it), if it has one.
fn bare(name: &str) -> &str {
    if leading_number(name).is_some() {
        let rest = &name[2..];
        rest.strip_prefix(SEPARATORS).unwrap_or(rest)
    } else {
        name
    }
}

/// `name` as button `slot`'s file: the button's number and an underscore in front
/// (`05_applause.mp3`), replacing a number it had, its spaces made dashes.
pub fn numbered(slot: usize, name: &str) -> String {
    format!("{:02}_{}", slot + 1, bare(name).replace(' ', "-"))
}

/// The name a button shows: its file's name without the number in front.
pub fn display_name(file_name: &str) -> &str {
    bare(file_name)
}

/// The buttons' files, in order, from the files in the sounds folder (`files`); `None`
/// for an empty button.
///
/// At least [`SLOTS`] buttons, and one empty after the last file (to add another), up
/// to [`MAX_SLOTS`]. Each button plays the first file numbered for it ([`slot_of`]).
pub fn slots(files: &[String]) -> Vec<Option<String>> {
    let mut sorted: Vec<&String> = files.iter().collect();
    sorted.sort();
    let last = sorted.iter().filter_map(|f| slot_of(f)).max();
    let count = last.map_or(SLOTS, |l| (l + 2).max(SLOTS)).min(MAX_SLOTS);
    (0..count)
        .map(|slot| {
            sorted
                .iter()
                .find(|f| slot_of(f) == Some(slot))
                .map(|f| (*f).clone())
        })
        .collect()
}

/// The soundboard's files from the shipped folder and your own: for each button, your
/// own file if you have one numbered for it, else the shipped one. `(name, own)`.
pub fn merged(shipped: &[String], own: &[String]) -> Vec<(String, bool)> {
    let taken: Vec<usize> = own.iter().filter_map(|f| slot_of(f)).collect();
    own.iter()
        .map(|f| (f.clone(), true))
        .chain(
            shipped
                .iter()
                .filter(|f| slot_of(f).is_none_or(|s| !taken.contains(&s)))
                .map(|f| (f.clone(), false)),
        )
        .collect()
}

/// How many numbered copies ([`free_name`]) are tried before giving up.
const MAX_COPIES: u32 = 1000;

/// A name for a file set aside (a replaced sound moved to `replaced\`).
///
/// Never replaces another: `name` itself when free, else `name (2).mp3`, `name (3).mp3`, …. `taken` says
/// whether a name is used. `None` when none is free.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    if !taken(name) {
        return Some(name.to_owned());
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    (2..=MAX_COPIES)
        .map(|i| format!("{stem} ({i}){ext}"))
        .find(|n| !taken(n))
}

/// A time as a clock reads it: `m:ss`, or `h:mm:ss` from an hour.
pub fn clock(d: std::time::Duration) -> String {
    let s = d.as_secs();
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// `name` cut in its middle to what `fits`, so its end (the extension and a little
/// before it) still shows: `applause-long-versi…sounds.mp3`.
pub fn middle_cut(name: &str, fits: impl Fn(&str) -> bool) -> String {
    /// Characters kept before the extension, besides it.
    const TAIL_BEFORE_DOT: usize = 6;
    /// The fewest characters kept at the end.
    const TAIL_MIN: usize = 10;
    if fits(name) {
        return name.to_owned();
    }
    let chars: Vec<char> = name.chars().collect();
    let ext = name.rfind('.').map_or(0, |dot| name[dot..].chars().count());
    let keep = (ext + TAIL_BEFORE_DOT).max(TAIL_MIN).min(chars.len());
    let tail: String = chars[chars.len() - keep..].iter().collect();
    let mut head = chars.len() - keep;
    loop {
        let cut = format!("{}…{tail}", chars[..head].iter().collect::<String>());
        if head <= 1 || fits(&cut) {
            return cut;
        }
        head -= 1;
    }
}

/// How quiet, of a recording's loudest sample, still counts as heard: −50 dB.
///
/// Used by [`audible_span`]: below a cue's fading tail, well above a quiet room's dither.
pub const HEARD: f32 = 0.003_16;

/// Where a sound is heard in a recording, as seconds from its start; `None` for silence.
///
/// `samples` are interleaved, `channels` to a frame, `rate` frames a second. Heard: from
/// the first frame to the last that reaches [`HEARD`] of the loudest sample.
pub fn audible_span(samples: &[f32], channels: usize, rate: u32) -> Option<(f64, f64)> {
    let channels = channels.max(1);
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak <= 0.0 || rate == 0 {
        return None;
    }
    let floor = peak * HEARD;
    let heard = |frame: &[f32]| frame.iter().any(|s| s.abs() >= floor);
    let frames: Vec<&[f32]> = samples.chunks(channels).collect();
    let first = frames.iter().position(|f| heard(f))?;
    let last = frames.iter().rposition(|f| heard(f))?;
    let secs = |frame: usize| frame as f64 / f64::from(rate);
    Some((secs(first), secs(last + 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiss_spreads_both_ways_within_its_level_and_goes_on() {
        let mut state = 1;
        let mut a = vec![0.0f32; 4800];
        hiss(&mut a, &mut state);
        assert!(a.iter().all(|v| v.abs() <= HISS));
        let mean = a.iter().sum::<f32>() / a.len() as f32;
        assert!(mean.abs() < HISS / 10.0, "centred on silence: {mean}");
        assert!(a.iter().any(|v| *v > HISS / 2.0) && a.iter().any(|v| *v < -HISS / 2.0));
        let mut b = vec![0.0f32; 4800];
        hiss(&mut b, &mut state);
        assert_ne!(a, b, "the next block carries on, not repeats");
    }

    #[test]
    fn cues_start_sharp_and_the_rest_fade_in() {
        use std::time::Duration;
        assert!(!fades_in(DING, None), "a built-in cue");
        assert!(!fades_in(ANNOUNCEMENT, Some(Duration::from_secs(60))));
        assert!(
            !fades_in(BUILT_IN, Some(Duration::from_secs(2))),
            "a short one of yours"
        );
        assert!(fades_in(BUILT_IN, Some(Duration::from_secs(180))), "a song");
        assert!(fades_in(BUILT_IN + 4, None), "a stream, or not read yet");
    }

    #[test]
    fn the_audible_span_is_where_a_sound_is_heard() {
        // A second of stereo at 1 kHz: silent, then a tone from 0.25 s to 0.75 s.
        let rate = 1_000;
        let mut samples = vec![0.0f32; 2 * rate as usize];
        for f in 250..750 {
            samples[2 * f + 1] = if f % 2 == 0 { 0.5 } else { -0.5 };
        }
        // Noise far below the tone doesn't count.
        samples[2 * 900] = 0.5 * HEARD / 2.0;
        assert_eq!(audible_span(&samples, 2, rate), Some((0.25, 0.75)));
        assert_eq!(audible_span(&[0.0; 10], 2, rate), None, "silence");
        assert_eq!(audible_span(&[], 1, rate), None);
    }
    use std::time::Duration;

    #[test]
    fn the_folder_numbers_the_buttons() {
        let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // An empty folder: empty buttons.
        let s = slots(&[]);
        assert_eq!(s.len(), SLOTS);
        assert!(s.iter().all(Option::is_none));
        // One file after the built-in ones: one empty after it, not a row of them.
        assert_eq!(slots(&names(&["05-applause.mp3"])).len(), 6);
        // More files, more buttons: one empty after the last.
        assert_eq!(slots(&names(&["12-more.wav"])).len(), 13);
        assert_eq!(slots(&names(&["99-last.wav"])).len(), MAX_SLOTS);
        // A file numbered 05 is the fifth button; 10 the tenth (no key); unnumbered
        // files, other types and 00 are left out.
        let s = slots(&names(&[
            "01_ding.wav",
            "05-applause.mp3",
            "10 last.flac",
            "notes.txt",
            "06-readme.txt",
            "07_walk-in.m3u8",
            "00-zero.wav",
            "applause.mp3",
        ]));
        assert_eq!(s[DING].as_deref(), Some("01_ding.wav"));
        assert_eq!(s[4].as_deref(), Some("05-applause.mp3"));
        assert_eq!(s[9].as_deref(), Some("10 last.flac"));
        assert_eq!(s.len(), 11, "one empty after the tenth");
        assert_eq!(s[6].as_deref(), Some("07_walk-in.m3u8"), "a playlist");
        assert_eq!(s.iter().flatten().count(), 4);
        // Two for one number: the first by name wins.
        let s = slots(&names(&["02_gong.mp3", "02-another.wav"]));
        assert_eq!(s[BELLS].as_deref(), Some("02-another.wav"));
    }

    #[test]
    fn numbers_in_names() {
        // Only the number counts.
        for name in [
            "05_Applause.MP3",
            "05-applause.mp3",
            "05 applause.mp3",
            "05.mp3",
            "05x.wav",
        ] {
            assert_eq!(slot_of(name), Some(4), "{name}");
        }
        assert_eq!(slot_of("5-applause.mp3"), None);
        assert_eq!(slot_of("055-applause.mp3"), None);
        assert_eq!(slot_of("00-zero.wav"), None);
        assert_eq!(numbered(4, "applause.mp3"), "05_applause.mp3");
        assert_eq!(numbered(9, "07-applause.mp3"), "10_applause.mp3");
        assert_eq!(numbered(9, "07_applause.mp3"), "10_applause.mp3");
        assert_eq!(
            numbered(5, "big hall applause.mp3"),
            "06_big-hall-applause.mp3"
        );
        assert_eq!(display_name("05_applause.mp3"), "applause.mp3");
        assert_eq!(display_name("05 applause.mp3"), "applause.mp3");
        assert_eq!(display_name("applause.mp3"), "applause.mp3");
    }

    #[test]
    fn your_own_sound_takes_the_shipped_ones_place() {
        let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let shipped = names(&["01_ding.wav", "02_bells.wav", "03_announcement.wav"]);
        let own = names(&["02_gong.mp3", "05_applause.mp3"]);
        let m = merged(&shipped, &own);
        let files: Vec<String> = m.iter().map(|(n, _)| n.clone()).collect();
        let s = slots(&files);
        assert_eq!(s[DING].as_deref(), Some("01_ding.wav"));
        assert_eq!(s[BELLS].as_deref(), Some("02_gong.mp3"), "yours wins");
        assert_eq!(s[4].as_deref(), Some("05_applause.mp3"));
        assert!(m.contains(&("02_gong.mp3".to_owned(), true)));
        assert!(m.contains(&("01_ding.wav".to_owned(), false)));
        assert!(!files.contains(&"02_bells.wav".to_owned()));
    }

    #[test]
    fn a_set_aside_sound_never_replaces_another() {
        let none = |_: &str| false;
        assert_eq!(
            free_name("applause.mp3", none).as_deref(),
            Some("applause.mp3")
        );
        let taken = |n: &str| n == "applause.mp3" || n == "applause (2).mp3";
        assert_eq!(
            free_name("applause.mp3", taken).as_deref(),
            Some("applause (3).mp3")
        );
        assert_eq!(free_name("x.wav", |_| true), None);
    }

    #[test]
    fn the_click_is_short_and_starts_at_full_level() {
        // Full level on its first sample: its moment is exact. 12 ms at 48 kHz.
        let c = click(48_000);
        assert!((c[0] - PEAK).abs() < 1e-6 && c.len() == 576);
    }

    #[test]
    fn clocks_read_minutes_and_hours() {
        assert_eq!(clock(Duration::from_secs(0)), "0:00");
        assert_eq!(clock(Duration::from_secs(245)), "4:05");
        assert_eq!(clock(Duration::from_secs(48 * 60 + 36)), "48:36");
        assert_eq!(clock(Duration::from_secs(3600 + 62)), "1:01:02");
    }

    #[test]
    fn names_are_cut_in_the_middle_keeping_their_end() {
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(middle_cut("short.mp3", fits(40)), "short.mp3");
        let long = "applause-long-version-for-the-closing-of-the-evening-sounds.mp3";
        let cut = middle_cut(long, fits(30));
        assert_eq!(cut, "applause-long-versi…sounds.mp3");
        assert_eq!(cut.chars().count(), 30);
        // Never cut to nothing at the front.
        assert!(middle_cut(long, fits(3)).starts_with('a'));
    }
}
