//! Writes waiting music to a WAV file, to listen to on any machine.
//!
//! `cargo run -p seraphim-core --release --example waiting-music -- <seed> <minutes> out.wav [style]`
//!
//! Without a style, the one the seed picks; else `pop`, `lounge`, `swing` or `noir`.

use std::io::Write;

use seraphim_core::music::composer::Style;
use seraphim_core::music::{CHANNELS, SAMPLE_RATE, WaitingMusic};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (seed, minutes, path, style) = match args.as_slice() {
        [seed, minutes, path] => (seed, minutes, path, None),
        [seed, minutes, path, style] => (
            seed,
            minutes,
            path,
            Some(match style.as_str() {
                "pop" => Style::Pop,
                "lounge" => Style::Lounge,
                "swing" => Style::Swing,
                "noir" => Style::Noir,
                _ => return Err("style: pop, lounge, swing or noir".into()),
            }),
        ),
        _ => return Err("usage: waiting-music <seed> <minutes> <out.wav> [style]".into()),
    };
    let seed: u64 = seed.parse()?;
    let minutes: f64 = minutes.parse()?;
    let frames = (minutes * 60.0 * f64::from(SAMPLE_RATE)) as usize;
    let mut music = match style {
        Some(style) => WaitingMusic::with_style(seed, style),
        None => WaitingMusic::new(seed),
    };
    eprintln!(
        "seed {seed}, {:?}, {} BPM, {:?}, {:?}",
        music.style(),
        music.bpm(),
        music.lead(),
        music.ensemble()
    );
    let mut samples = vec![0.0f32; frames * CHANNELS];
    let started = std::time::Instant::now();
    music.fill(&mut samples);
    eprintln!("made in {:.2} s", started.elapsed().as_secs_f64());
    // 16-bit PCM: every player opens it.
    let data_len = (samples.len() * 2) as u32;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&(CHANNELS as u16).to_le_bytes())?;
    f.write_all(&SAMPLE_RATE.to_le_bytes())?;
    f.write_all(&(SAMPLE_RATE * CHANNELS as u32 * 2).to_le_bytes())?;
    f.write_all(&(CHANNELS as u16 * 2).to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for s in samples {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    f.flush()?;
    Ok(())
}
