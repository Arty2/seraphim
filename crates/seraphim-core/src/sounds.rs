//! The soundboard: a bell, a three-tone announcement chime, and slots for the user's own
//! sounds, played once each from the bar at the window's right (Ctrl+1 … Ctrl+9).
//!
//! The two built-in sounds are made here as WAV files (so nothing is bundled), and played
//! by Windows like any other (`seraphim-win::sound`), which decodes whatever it supports:
//! WAV, MP3, WMA, AAC/M4A, FLAC. Pure: tested here.

/// How many buttons: the bell, the chime, then the user's slots.
pub const SLOTS: usize = 9;
/// The user's slots: after the two built-in sounds.
pub const CUSTOM_SLOTS: usize = SLOTS - 2;

/// Sound files the slots take, by extension: what Windows plays itself.
pub const SOUND_TYPES: &[&str] = &["wav", "mp3", "wma", "m4a", "aac", "flac"];

/// The samples' rate, Hz: plenty for a bell.
const RATE: u32 = 44_100;

/// What a button plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sound {
    /// A bell, to call attention (a buzz on the speakers).
    Bell,
    /// Three rising tones, as before an announcement or a session.
    Chime,
    /// A file in the sounds folder, by name.
    File(String),
}

impl Sound {
    /// The file name it's played from in the sounds folder.
    pub fn file_name(&self) -> &str {
        match self {
            Sound::Bell => "seraphim-bell.wav",
            Sound::Chime => "seraphim-chime.wav",
            Sound::File(name) => name,
        }
    }

    /// The WAV to write for a built-in sound; `None` for the user's own.
    pub fn built_in_wav(&self) -> Option<Vec<u8>> {
        match self {
            Sound::Bell => Some(wav(&bell())),
            Sound::Chime => Some(wav(&chime())),
            Sound::File(_) => None,
        }
    }
}

/// The buttons' sounds, in order: the bell, the chime, then each user slot (empty: none).
/// `custom` is the slots' file names joined by `|`.
pub fn slots(custom: &str) -> Vec<Option<Sound>> {
    let mine: Vec<&str> = custom.split('|').collect();
    let mut out = vec![Some(Sound::Bell), Some(Sound::Chime)];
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
            env * tone / 1.6
        })
        .collect()
}

/// The bell: two quick strikes, clear on small speakers.
fn bell() -> Vec<f32> {
    let strike = ring(1318.5, 0.9, 4.0);
    let gap = (0.18 * RATE as f32) as usize;
    let mut out = vec![0.0; gap + strike.len()];
    for (i, v) in strike.iter().enumerate() {
        out[i] += v;
        out[i + gap] += v * 0.8;
    }
    out
}

/// Three rising tones (G4, C5, E5), as a theatre's or a station's announcement chime.
fn chime() -> Vec<f32> {
    let step = (0.55 * RATE as f32) as usize;
    let notes = [392.0, 523.25, 659.25];
    let tone = |f| ring(f, 1.6, 2.2);
    let mut out = vec![0.0; 2 * step + tone(1.0).len()];
    for (k, f) in notes.into_iter().enumerate() {
        for (i, v) in tone(f).iter().enumerate() {
            out[k * step + i] += v * 0.8;
        }
    }
    out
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
        for s in [Sound::Bell, Sound::Chime] {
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
            let tail = &samples[samples.len() - 100..];
            assert!(tail.iter().all(|v| v.unsigned_abs() < 1500), "fades out");
        }
        assert!(Sound::File("a.mp3".into()).built_in_wav().is_none());
    }

    #[test]
    fn slots_fill_and_change() {
        let s = slots("");
        assert_eq!(s.len(), SLOTS);
        assert_eq!(s[0], Some(Sound::Bell));
        assert_eq!(s[1], Some(Sound::Chime));
        assert!(s[2..].iter().all(Option::is_none));
        let custom = set_slot("", 2, "applause.mp3");
        let s = slots(&custom);
        assert_eq!(s[4], Some(Sound::File("applause.mp3".into())));
        assert_eq!(s.iter().flatten().count(), 3);
    }
}
