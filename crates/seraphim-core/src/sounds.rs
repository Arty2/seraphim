//! The soundboard: the files in the `assets\sounds\` folder beside the app.
//!
//! Numbered by button (`01_ding.wav`, `02_bells.wav`, `03_announcement.wav`, then the
//! user's own; only the number counts, the rest of the name is free), played once each from the bar at the window's right (the first nine with
//! Ctrl+1 … Ctrl+9). The shipped ones come in the release zip (made by `tools/make-assets`);
//! replacing a file switches its sound, and a missing one leaves its button empty.
//! Windows plays them, decoding whatever it supports: WAV, MP3, WMA, AAC/M4A, FLAC.
//! Pure: tested here.

/// The fewest buttons there are: the built-in sounds and the user's, one per Ctrl+digit
/// (Ctrl+1 … Ctrl+9). More come as files are added (always one empty to add another),
/// up to [`MAX_SLOTS`].
pub const SLOTS: usize = 9;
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

/// Sound files the slots take, by extension: what Windows plays itself.
pub const SOUND_TYPES: &[&str] = &["wav", "mp3", "wma", "m4a", "aac", "flac"];

/// The click's sample rate, Hz.
const RATE: u32 = 44_100;
/// The click's loudest sample, of full scale: headroom so nothing clips.
const PEAK: f32 = 0.6;

/// A short click as a WAV, for the Sync pattern's sound / picture check: a few
/// milliseconds of a high tone, sharp at the start so its moment is exact. Played from
/// memory, never written to the folder.
pub fn click_wav() -> Vec<u8> {
    let n = (0.012 * RATE as f32) as usize;
    let samples: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            (t * 2_000.0 * std::f32::consts::TAU).sin() * (-t * 400.0).exp() * PEAK
        })
        .collect();
    wav(&samples)
}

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

/// 16-bit mono PCM WAV of `samples` (−1.0 … 1.0, clipped).
fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_numbers_the_buttons() {
        let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // An empty folder: empty buttons.
        let s = slots(&[]);
        assert_eq!(s.len(), SLOTS);
        assert!(s.iter().all(Option::is_none));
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
    fn the_click_is_a_short_wav() {
        let w = click_wav();
        assert_eq!(&w[..4], b"RIFF");
        // 12 ms of 16-bit mono at 44.1 kHz, plus the header.
        assert!(w.len() < 2_000, "{}", w.len());
    }
}
