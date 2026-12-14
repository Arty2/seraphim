//! The sounds shipped in `assets/sounds` are whole: every byte their header promises is
//! there, they're heard from their first moment and until their last fade.
//!
//! The soundboard's own test (`seraphim-win`'s `sound`, run on Windows with `--ignored`)
//! plays them and checks Windows plays them as long as these say they are.

use std::path::{Path, PathBuf};

use seraphim_core::sounds::audible_span;

/// How late a shipped sound may start being heard, seconds: its attack.
const START_BY: f64 = 0.005;
/// How early before its end a shipped sound may stop being heard, seconds: its last fade
/// (`tools/make-assets`' `TAIL_FADE`) falls below `HEARD` a little before the end.
const HEARD_UNTIL_WITHIN: f64 = 0.08;

/// A 16-bit PCM WAV's samples, as −1 to 1, with its channels and rate; why not, when the
/// file isn't one or isn't whole.
fn read_wav(path: &Path) -> Result<(Vec<f32>, usize, u32), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    let u16_at = |at: usize| -> Option<u16> {
        Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
    };
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV".into());
    }
    let riff = u32_at(4).ok_or("no RIFF size")? as usize;
    if riff + 8 != bytes.len() {
        return Err(format!(
            "RIFF says {} bytes, the file has {}",
            riff + 8,
            bytes.len()
        ));
    }
    let (mut channels, mut rate, mut bits) = (0usize, 0u32, 0u16);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32_at(at + 4).ok_or("no chunk size")? as usize;
        let body = at + 8;
        if body + size > bytes.len() {
            return Err(format!(
                "the {} chunk is cut short",
                String::from_utf8_lossy(id)
            ));
        }
        match id {
            b"fmt " => {
                if u16_at(body) != Some(1) {
                    return Err("not PCM".into());
                }
                channels = usize::from(u16_at(body + 2).ok_or("no channels")?);
                rate = u32_at(body + 4).ok_or("no rate")?;
                bits = u16_at(body + 14).ok_or("no bits")?;
            }
            b"data" => {
                if bits != 16 || channels == 0 {
                    return Err("not 16-bit, or data before fmt".into());
                }
                if !size.is_multiple_of(2 * channels) {
                    return Err("data isn't whole frames".into());
                }
                let samples = bytes[body..body + size]
                    .chunks_exact(2)
                    .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
                    .collect();
                return Ok((samples, channels, rate));
            }
            _ => {}
        }
        at = body + size + size % 2;
    }
    Err("no data chunk".into())
}

fn shipped() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("assets/sounds is in the repository")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "wav"))
        .collect();
    found.sort();
    found
}

#[test]
fn every_built_in_sound_is_shipped() {
    assert_eq!(shipped().len(), seraphim_core::sounds::BUILT_IN);
}

#[test]
fn shipped_sounds_are_whole_and_heard_from_start_to_end() {
    for path in shipped() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let (samples, channels, rate) = read_wav(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let length = (samples.len() / channels) as f64 / f64::from(rate);
        let (start, end) =
            audible_span(&samples, channels, rate).unwrap_or_else(|| panic!("{name}: silent"));
        assert!(start <= START_BY, "{name}: heard only from {start:.3} s");
        assert!(
            end >= length - HEARD_UNTIL_WITHIN,
            "{name}: heard until {end:.3} s of {length:.3} s"
        );
    }
}
