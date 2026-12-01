//! The soundboard: a bell, a three-tone announcement chime, three bells, and slots for
//! the user's own sounds, played once each from the bar at the window's right (the first
//! nine with Ctrl+1 … Ctrl+9).
//!
//! The buttons are the files in the `sounds\` folder beside the app, numbered by button
//! (`01 Bell.wav` … `99 …`): replacing a file switches its sound. The three built-in
//! sounds are made here as WAV files (so nothing is bundled) and written there when
//! missing; Windows plays them like any other (`seraphim-win::sound`), decoding whatever
//! it supports: WAV, MP3, WMA, AAC/M4A, FLAC. Pure: tested here.

/// The fewest buttons there are: the built-in sounds and the user's, one per Ctrl+digit
/// (Ctrl+1 … Ctrl+9). More come as files are added (always one empty to add another),
/// up to [`MAX_SLOTS`].
pub const SLOTS: usize = 9;
/// The buttons with a key: Ctrl+1 … Ctrl+9.
pub const KEYED_SLOTS: usize = 9;
/// The most buttons: a file's number has two digits.
pub const MAX_SLOTS: usize = 99;
/// The built-in sounds, first on the bar: the bell, the chime, the three bells.
pub const BUILT_IN: usize = 3;
/// The chime's button: rung when a countdown turns to its warning, if asked for.
pub const CHIME: usize = 1;
/// The bell's button: rung at a countdown's warning, if asked for.
pub const BELL: usize = 0;
/// The Three Bells' button: rung when a countdown reaches zero, if asked for.
pub const THREE_BELLS: usize = 2;
/// The user's slots kept by name in settings before the numbered folder (seven).
pub const CUSTOM_SLOTS: usize = 7;

/// Sound files the slots take, by extension: what Windows plays itself.
pub const SOUND_TYPES: &[&str] = &["wav", "mp3", "wma", "m4a", "aac", "flac"];

/// The samples' rate, Hz: plenty for a bell.
const RATE: u32 = 44_100;
/// The loudest sample, of full scale (−4.4 dBFS): headroom so the player's resampling and
/// volume never clip a peak.
const PEAK: f32 = 0.6;
/// The last stretch of every built-in sound fades to silence, seconds, so it never ends on
/// a click.
const TAIL_FADE: f32 = 0.08;

/// What a button plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sound {
    /// A bell, to call attention (a buzz on the speakers).
    Bell,
    /// Three rising tones, as before an announcement or a session.
    Chime,
    /// Three strikes of the bell, as before a performance starts.
    ThreeBells,
    /// A file in the sounds folder, by name.
    File(String),
}

impl Sound {
    /// The file name it's played from in the sounds folder.
    pub fn file_name(&self) -> &str {
        match self {
            Sound::Bell => "01 Bell.wav",
            Sound::Chime => "02 Chime.wav",
            Sound::ThreeBells => "03 Three Bells.wav",
            Sound::File(name) => name,
        }
    }

    /// The WAV to write for a built-in sound; `None` for the user's own.
    pub fn built_in_wav(&self) -> Option<Vec<u8>> {
        match self {
            Sound::Bell => Some(wav(&finish(bell()))),
            Sound::Chime => Some(wav(&finish(chime()))),
            Sound::ThreeBells => Some(wav(&finish(three_bells()))),
            Sound::File(_) => None,
        }
    }
}

/// The built-in sound for button `slot` (0-based), if it's one of theirs.
pub fn built_in(slot: usize) -> Option<Sound> {
    match slot {
        0 => Some(Sound::Bell),
        1 => Some(Sound::Chime),
        2 => Some(Sound::ThreeBells),
        _ => None,
    }
}

/// A short click as a WAV, for the Motion pattern's sound / picture check: a few
/// milliseconds of a high tone, sharp at the start so its moment is exact.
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

/// The button (0-based) a file in the sounds folder is for.
///
/// Its name starts with the button's number, two digits, then a space (`05 Applause.mp3` is the fifth button,
/// Ctrl+5). `None` for any other file, or one that isn't a sound.
pub fn slot_of(file_name: &str) -> Option<usize> {
    let (num, rest) = file_name.split_at_checked(2)?;
    if !num.bytes().all(|b| b.is_ascii_digit()) || !rest.starts_with(' ') {
        return None;
    }
    let ext = file_name.rsplit_once('.')?.1.to_ascii_lowercase();
    if !SOUND_TYPES.contains(&ext.as_str()) {
        return None;
    }
    let n: usize = num.parse().ok()?;
    (1..=MAX_SLOTS).contains(&n).then(|| n - 1)
}

/// `name` as button `slot`'s file: the button's number in front (`05 Applause.mp3`),
/// replacing a number it had.
pub fn numbered(slot: usize, name: &str) -> String {
    let bare = name
        .split_at_checked(3)
        .filter(|(num, _)| {
            num.len() == 3
                && num.as_bytes()[..2].iter().all(u8::is_ascii_digit)
                && num.ends_with(' ')
        })
        .map_or(name, |(_, rest)| rest);
    format!("{:02} {bare}", slot + 1)
}

/// The name a button shows: its file's name without the number in front.
pub fn display_name(file_name: &str) -> &str {
    if slot_of(file_name).is_some() {
        &file_name[3..]
    } else {
        file_name
    }
}

/// The buttons' sounds, in order, from the files in the sounds folder (`files`).
///
/// At least [`SLOTS`] buttons, and one empty after the last file (to add another), up
/// to [`MAX_SLOTS`]. Each button plays the first file numbered for it ([`slot_of`]). A built-in
/// button with no file of its own plays its sound (written to the folder when first
/// played); its own default file reads as the built-in sound.
pub fn slots(files: &[String]) -> Vec<Option<Sound>> {
    let mut sorted: Vec<&String> = files.iter().collect();
    sorted.sort();
    let last = sorted.iter().filter_map(|f| slot_of(f)).max();
    let count = last.map_or(SLOTS, |l| (l + 2).max(SLOTS)).min(MAX_SLOTS);
    (0..count)
        .map(|slot| {
            let file = sorted.iter().find(|f| slot_of(f) == Some(slot));
            match (file, built_in(slot)) {
                (Some(f), Some(b)) if b.file_name() == f.as_str() => Some(b),
                (Some(f), _) => Some(Sound::File((*f).clone())),
                (None, b) => b,
            }
        })
        .collect()
}

/// Settings from before the numbered folder kept the user's sounds by name, `|` between
/// the slots: each kept sound's slot (0-based among all buttons) and file name, to move
/// into the folder numbered.
pub fn legacy_slots(custom: &str) -> Vec<(usize, String)> {
    custom
        .split('|')
        .enumerate()
        .filter(|(i, n)| !n.is_empty() && *i < CUSTOM_SLOTS)
        .map(|(i, n)| (BUILT_IN + i, n.to_owned()))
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

/// A tone that rings and fades: `freq` Hz with a few overtones, `secs` long, decaying.
fn ring(freq: f32, secs: f32, decay: f32) -> Vec<f32> {
    let n = (secs * RATE as f32) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let env = (-t * decay).exp() * (t * 400.0).min(1.0);
            let tone = (std::f32::consts::TAU * freq * t).sin()
                + 0.4 * (std::f32::consts::TAU * freq * 2.76 * t).sin()
                + 0.2 * (std::f32::consts::TAU * freq * 5.4 * t).sin();
            env * tone
        })
        .collect()
}

/// A struck bell's partials, as a cast bell's: (ratio to its strike note, level, how much
/// faster than the note it fades). The hum an octave down rings longest; the tierce (a
/// minor third), quint and nominal give the bell its colour; the upper ones are the bright
/// "tink" of the strike, gone in a moment. The ratios are a tuned church bell's.
const BELL_PARTIALS: [(f32, f32, f32); 9] = [
    (0.5, 0.35, 0.55),
    (1.0, 1.0, 1.0),
    (1.183, 0.55, 1.2),
    (1.506, 0.3, 1.5),
    (2.0, 0.45, 1.8),
    (2.514, 0.22, 2.6),
    (2.662, 0.18, 3.0),
    (3.011, 0.14, 3.6),
    (4.166, 0.1, 5.5),
];

/// One bell struck at `freq` Hz, ringing for `secs`, its note fading at `decay` per
/// second. Each partial is a touch detuned against a twin, so it shimmers (beats) as a
/// real bell does instead of sounding like a pure tone.
fn bell_note(freq: f32, secs: f32, decay: f32) -> Vec<f32> {
    /// The twin's detuning, Hz: a slow shimmer, a few beats a second.
    const BEAT_HZ: f32 = 1.3;
    /// The strike's attack, seconds: short enough to sound hard, long enough not to click.
    const ATTACK_SECS: f32 = 0.002;
    /// The strike's metallic tick: its level against the note's, how fast it dies (per
    /// second; gone within ~30 ms) and its pitch as a ratio to the note (inharmonic, so
    /// it reads as metal).
    const TICK_LEVEL: f32 = 0.25;
    const TICK_DECAY: f32 = 120.0;
    const TICK_RATIO: f32 = 6.79;
    let n = (secs * RATE as f32) as usize;
    let tau = std::f32::consts::TAU;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let attack = (t / ATTACK_SECS).min(1.0);
            let ring: f32 = BELL_PARTIALS
                .iter()
                .map(|&(ratio, level, fade)| {
                    let f = freq * ratio;
                    let env = (-t * decay * fade).exp();
                    level * env * 0.5 * ((tau * f * t).sin() + (tau * (f + BEAT_HZ) * t).sin())
                })
                .sum();
            let tick = TICK_LEVEL * (-t * TICK_DECAY).exp() * (tau * freq * TICK_RATIO * t).sin();
            (ring + tick) * attack
        })
        .collect()
}

/// Adds `src` into `out` from sample `at`, scaled by `gain`, growing `out` as needed.
fn add_at(out: &mut Vec<f32>, src: &[f32], at: usize, gain: f32) {
    if out.len() < at + src.len() {
        out.resize(at + src.len(), 0.0);
    }
    for (o, v) in out[at..].iter_mut().zip(src) {
        *o += v * gain;
    }
}

/// The bell: a deep chord (C3, G3, C4) for its body, with a crystal bell an octave and a
/// half up (G5) struck with it, so it's both warm and clear.
///
/// Short: it calls attention and gets out of the way. [`BELL_SECS`] long, its notes dying
/// at [`BELL_DECAY`] (the crystal one faster), so even the slowest partial (the hum) is
/// down to under a tenth by the end, where the last fade takes it to silence. Longer or
/// slower decays bring back a long ringing tail.
fn bell() -> Vec<f32> {
    let mut out = Vec::new();
    for (f, gain) in [(130.81, 0.8), (196.0, 0.6), (261.63, 0.6)] {
        add_at(&mut out, &bell_note(f, BELL_SECS, BELL_DECAY), 0, gain);
    }
    add_at(
        &mut out,
        &bell_note(783.99, BELL_SECS, BELL_DECAY * 1.3),
        0,
        0.7,
    );
    out
}

/// The bell's length, seconds.
const BELL_SECS: f32 = 1.8;
/// How fast the bell's notes die, per second.
const BELL_DECAY: f32 = 2.6;

/// Three strikes of a clear bell (A5), each left to ring under the next, as a theatre's
/// bells before the curtain.
fn three_bells() -> Vec<f32> {
    let step = (0.75 * RATE as f32) as usize;
    let strike = bell_note(880.0, 2.8, 1.5);
    let mut out = Vec::new();
    for k in 0..3 {
        add_at(&mut out, &strike, k * step, 1.0);
    }
    out
}

/// Three rising tones (G4, C5, E5), as a theatre's or a station's announcement chime.
fn chime() -> Vec<f32> {
    let step = (0.55 * RATE as f32) as usize;
    let mut out = Vec::new();
    for (k, f) in [392.0, 523.25, 659.25].into_iter().enumerate() {
        add_at(&mut out, &ring(f, 1.6, 2.2), k * step, 1.0);
    }
    out
}

/// Scales `samples` so the loudest is [`PEAK`] and fades out the last [`TAIL_FADE`].
fn finish(mut samples: Vec<f32>) -> Vec<f32> {
    let loudest = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if loudest > 0.0 {
        let gain = PEAK / loudest;
        samples.iter_mut().for_each(|v| *v *= gain);
    }
    let tail = ((TAIL_FADE * RATE as f32) as usize).min(samples.len());
    let from = samples.len() - tail;
    for (i, v) in samples[from..].iter_mut().enumerate() {
        *v *= 1.0 - i as f32 / tail as f32;
    }
    samples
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
    fn built_in_sounds_are_wavs_that_fit_and_fade() {
        for s in [Sound::Bell, Sound::Chime, Sound::ThreeBells] {
            let w = s.built_in_wav().unwrap();
            assert_eq!(&w[..4], b"RIFF");
            assert_eq!(&w[8..16], b"WAVEfmt ");
            let len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
            assert_eq!(len, w.len() - 44);
            let samples: Vec<i16> = w[44..]
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect();
            assert!(samples.iter().any(|v| v.unsigned_abs() > 8000), "audible");
            // Headroom: nothing near full scale, so nothing clips.
            let peak = samples.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(peak < 22_000, "{s:?} peaks at {peak}");
            let tail = &samples[samples.len() - 100..];
            assert!(tail.iter().all(|v| v.unsigned_abs() < 300), "fades out");
        }
        assert!(Sound::File("a.mp3".into()).built_in_wav().is_none());
    }

    #[test]
    fn the_bell_has_rung_out_before_its_last_fade() {
        // Just before the final fade, the bell is already near silence: the fade only
        // tidies the end, it doesn't cut off a tail you'd hear.
        let samples = finish(bell());
        let fade = (TAIL_FADE * RATE as f32) as usize;
        let window = RATE as usize / 5;
        let end = samples.len() - fade;
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        let loud = rms(&samples[..window]);
        let last = rms(&samples[end - window..end]);
        assert!(
            last < loud * 0.05,
            "still ringing: {last} against {loud} at the start"
        );
        assert!(
            samples.len() < 2 * RATE as usize,
            "short: under two seconds"
        );
    }

    #[test]
    fn the_folder_numbers_the_buttons() {
        let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // An empty folder: the built-in sounds, the rest empty.
        let s = slots(&[]);
        assert_eq!(s.len(), SLOTS);
        // More files, more buttons: one empty after the last.
        assert_eq!(slots(&names(&["12 More.wav"])).len(), 13);
        assert_eq!(slots(&names(&["99 Last.wav"])).len(), MAX_SLOTS);
        assert_eq!(
            s[..BUILT_IN],
            [
                Some(Sound::Bell),
                Some(Sound::Chime),
                Some(Sound::ThreeBells)
            ]
        );
        assert!(s[BUILT_IN..].iter().all(Option::is_none));
        // The defaults read as built in; a file numbered 05 is the fifth button; 10 the
        // tenth (no key); unnumbered files and other types are left out.
        let s = slots(&names(&[
            "01 Bell.wav",
            "05 Applause.mp3",
            "10 Last.flac",
            "notes.txt",
            "06 readme.txt",
            "00 Zero.wav",
            "Applause.mp3",
        ]));
        assert_eq!(s[0], Some(Sound::Bell));
        assert_eq!(s[4], Some(Sound::File("05 Applause.mp3".into())));
        assert_eq!(s[9], Some(Sound::File("10 Last.flac".into())));
        assert_eq!(s.len(), 11, "one empty after the tenth");
        assert_eq!(s.iter().flatten().count(), BUILT_IN + 2);
        // A built-in replaced by another file plays that file; the first by name wins.
        let s = slots(&names(&["02 Gong.mp3", "02 Another.wav"]));
        assert_eq!(s[1], Some(Sound::File("02 Another.wav".into())));
    }

    #[test]
    fn numbers_in_names() {
        assert_eq!(slot_of("05 Applause.MP3"), Some(4));
        assert_eq!(slot_of("5 Applause.mp3"), None);
        assert_eq!(slot_of("00 Zero.wav"), None);
        assert_eq!(slot_of("05Applause.mp3"), None);
        assert_eq!(numbered(4, "applause.mp3"), "05 applause.mp3");
        assert_eq!(numbered(9, "07 applause.mp3"), "10 applause.mp3");
        assert_eq!(display_name("05 Applause.mp3"), "Applause.mp3");
        assert_eq!(display_name("Applause.mp3"), "Applause.mp3");
        for slot in 0..BUILT_IN {
            let b = built_in(slot).unwrap();
            assert_eq!(slot_of(b.file_name()), Some(slot));
        }
    }

    #[test]
    fn old_settings_move_into_the_folder() {
        assert_eq!(
            legacy_slots("|applause.mp3||gong.wav"),
            vec![
                (BUILT_IN + 1, "applause.mp3".into()),
                (BUILT_IN + 3, "gong.wav".into())
            ]
        );
        assert!(legacy_slots("").is_empty());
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
