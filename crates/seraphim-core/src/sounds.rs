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

/// A deep bell's partials: (ratio to the note, level, how much faster it fades). The hum
/// an octave down and the low harmonics carry it; the upper ones are only the strike.
const BELL_PARTIALS: [(f32, f32, f32); 5] = [
    (0.5, 0.45, 0.7),
    (1.0, 1.0, 1.0),
    (2.0, 0.45, 1.6),
    (3.0, 0.18, 2.4),
    (4.2, 0.08, 3.5),
];

/// One deep bell note at `freq` Hz, `secs` long, fading at `decay` per second.
fn bell_note(freq: f32, secs: f32, decay: f32) -> Vec<f32> {
    let n = (secs * RATE as f32) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // A soft 6 ms attack: a strike, without the click of a step.
            let attack = (t / 0.006).min(1.0);
            BELL_PARTIALS
                .iter()
                .map(|&(ratio, level, fade)| {
                    level
                        * (-t * decay * fade).exp()
                        * (std::f32::consts::TAU * freq * ratio * t).sin()
                })
                .sum::<f32>()
                * attack
        })
        .collect()
}

/// The bell's chord: C3, G3, C4, E4, struck together.
fn bell_chord(secs: f32, decay: f32) -> Vec<f32> {
    let notes = [130.81, 196.0, 261.63, 329.63];
    let mut out = vec![0.0; (secs * RATE as f32) as usize];
    for f in notes {
        add_at(&mut out, &bell_note(f, secs, decay), 0, 1.0);
    }
    out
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

/// The bell: a deep chord struck once, ringing out.
fn bell() -> Vec<f32> {
    bell_chord(3.0, 1.4)
}

/// Three strikes of the bell chord, as before a performance.
fn three_bells() -> Vec<f32> {
    let step = (0.9 * RATE as f32) as usize;
    let strike = bell_chord(2.4, 1.8);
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
}
