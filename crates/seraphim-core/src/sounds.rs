//! The soundboard: a bell, a three-tone announcement chime, three bells, and slots for
//! the user's own sounds, played once each from the bar at the window's right (Ctrl+1 …
//! Ctrl+9, Ctrl+0).
//!
//! The three built-in sounds are made here as WAV files (so nothing is bundled), and played
//! by Windows like any other (`seraphim-win::sound`), which decodes whatever it supports:
//! WAV, MP3, WMA, AAC/M4A, FLAC. Pure: tested here.

/// How many buttons: the built-in sounds, then the user's slots, one per Ctrl+digit
/// (Ctrl+1 … Ctrl+9, then Ctrl+0 for the tenth). Seven of the user's, as before the third
/// built-in sound.
pub const SLOTS: usize = 10;
/// The built-in sounds, first on the bar: the bell, the chime, the three bells.
pub const BUILT_IN: usize = 3;
/// The chime's button: rung when a countdown turns to its warning, if asked for.
pub const CHIME: usize = 1;
/// The Three Bells' button: rung when a countdown reaches zero, if asked for.
pub const THREE_BELLS: usize = 2;
/// The user's slots: after the built-in sounds.
pub const CUSTOM_SLOTS: usize = SLOTS - BUILT_IN;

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
            Sound::Bell => "seraphim-bell.wav",
            Sound::Chime => "seraphim-chime.wav",
            Sound::ThreeBells => "seraphim-three-bells.wav",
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

/// The buttons' sounds, in order: the built-in ones, then each user slot (empty: none).
/// `custom` is the slots' file names joined by `|`.
pub fn slots(custom: &str) -> Vec<Option<Sound>> {
    let mine: Vec<&str> = custom.split('|').collect();
    let mut out = Vec::with_capacity(SLOTS);
    out.extend([
        Some(Sound::Bell),
        Some(Sound::Chime),
        Some(Sound::ThreeBells),
    ]);
    out.extend((0..CUSTOM_SLOTS).map(|i| {
        mine.get(i)
            .filter(|n| !n.is_empty())
            .map(|n| Sound::File((*n).to_owned()))
    }));
    out
}

/// `custom` with user slot `slot` (0-based among the user's) set to `name`.
pub fn set_slot(custom: &str, slot: usize, name: &str) -> String {
    let mut mine: Vec<String> = custom.split('|').map(str::to_owned).collect();
    mine.resize(CUSTOM_SLOTS, String::new());
    if let Some(s) = mine.get_mut(slot) {
        name.clone_into(s);
    }
    mine.join("|")
}

/// How many numbered copies ([`free_name`]) are tried before giving up: far more sounds
/// of one name than anyone keeps.
const MAX_COPIES: u32 = 1000;

/// The name a dropped sound is kept under in the sounds folder, never replacing another.
///
/// `name` itself when free, else `name (2).mp3`, `name (3).mp3`, …; never a built-in
/// sound's name. `taken` says whether a name is already used by a different sound.
/// `None` when no name is free.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    let built_in = |n: &str| {
        [Sound::Bell, Sound::Chime, Sound::ThreeBells]
            .iter()
            .any(|s| s.file_name().eq_ignore_ascii_case(n))
    };
    let free = |n: &str| !built_in(n) && !taken(n);
    if free(name) {
        return Some(name.to_owned());
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    (2..=MAX_COPIES)
        .map(|i| format!("{stem} ({i}){ext}"))
        .find(|n| free(n))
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
    fn slots_fill_and_change() {
        let s = slots("");
        assert_eq!(s.len(), SLOTS);
        assert_eq!(s[0], Some(Sound::Bell));
        assert_eq!(s[1], Some(Sound::Chime));
        assert_eq!(s[2], Some(Sound::ThreeBells));
        assert!(s[BUILT_IN..].iter().all(Option::is_none));
        let custom = set_slot("", 2, "applause.mp3");
        let s = slots(&custom);
        assert_eq!(s[BUILT_IN + 2], Some(Sound::File("applause.mp3".into())));
        assert_eq!(s.iter().flatten().count(), BUILT_IN + 1);
    }

    #[test]
    fn a_dropped_sound_never_replaces_another() {
        let none = |_: &str| false;
        assert_eq!(
            free_name("applause.mp3", none).as_deref(),
            Some("applause.mp3")
        );
        // Another sound of that name is there: a numbered copy.
        let taken = |n: &str| n == "applause.mp3" || n == "applause (2).mp3";
        assert_eq!(
            free_name("applause.mp3", taken).as_deref(),
            Some("applause (3).mp3")
        );
        // A built-in sound's name is never taken over.
        assert_eq!(
            free_name("Seraphim-Bell.wav", none).as_deref(),
            Some("Seraphim-Bell (2).wav")
        );
        assert_eq!(free_name("x.wav", |_| true), None);
    }
}
