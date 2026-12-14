//! Waiting music: endless light music, made as it plays from a seed (button 0).
//!
//! Walk-in music for an event, in one of four styles the seed picks ([`Style`]):
//! bright straight-time pop, a jazz-leaning lounge, electro swing, or slow noir jazz.
//! [`composer`] writes it a phrase at a time as notes; [`voices`] plays them. Nothing
//! else of Seraphim's is involved, and no recording ships: [`WaitingMusic::fill`] writes
//! 48 kHz stereo samples, its peaks under [`PEAK_LIMIT`].
//!
//! [`level::Level`] fades it in and out and ducks it under a cue, as it plays.
//!
//! `cargo run -p seraphim-core --release --example waiting-music -- <seed> <minutes> out.wav [style]`
//! writes some to a WAV file, to listen to on any machine (the style the seed picks,
//! or `pop`, `lounge`, `swing` or `noir`).

pub mod composer;
pub mod level;
pub mod queue;
pub mod voices;

use std::collections::VecDeque;

use composer::{Composer, Ensemble, Note, Style};
use voices::{Band, Bell};

/// Samples a second, per channel.
pub const SAMPLE_RATE: u32 = 48_000;
/// Channels, interleaved left then right.
pub const CHANNELS: usize = 2;
/// The loudest sample, −6 dBFS: room under the soundboard's volume, never a clip.
pub const PEAK_LIMIT: f32 = 0.5;
/// The mix's level into the limiter: loud enough to be heard, low enough that the limiter
/// rarely acts.
const MASTER_GAIN: f32 = 0.75;
/// How fast the limiter lets go after it pulls a peak down, seconds.
const LIMITER_RELEASE_S: f32 = 0.25;

/// What a piece is, read from its seed without making it: for showing a piece before it
/// plays (the soundboard's next one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub style: Style,
    /// What plays its melody.
    pub lead: Bell,
    /// What plays its chords.
    pub comp: composer::Comp,
    /// Its tempo, BPM.
    pub bpm: f64,
}

impl Piece {
    /// The piece seed `seed` plays, as [`WaitingMusic::new`] would make it.
    pub fn of(seed: u64) -> Self {
        let style = Style::of_seed(seed);
        let mut rng = Rng::new(seed);
        let lead = style.pick_lead(&mut rng);
        let composer = Composer::new(rng, style);
        Self {
            style,
            lead,
            comp: composer.ensemble().comp,
            bpm: composer.bpm(),
        }
    }
}

/// A piece of waiting music, from its seed: the same seed, the same music.
#[derive(Debug)]
pub struct WaitingMusic {
    seed: u64,
    composer: Composer,
    band: Band,
    /// Notes still to start, in samples from the beginning, in order.
    pending: VecDeque<(u64, Note)>,
    /// Where the next phrase starts, samples.
    next_phrase: u64,
    /// Samples made so far.
    at: u64,
    limiter_gain: f32,
    limiter_release: f32,
}

impl WaitingMusic {
    /// A new piece from `seed`, in the style the seed picks ([`Style::of_seed`]).
    pub fn new(seed: u64) -> Self {
        Self::with_style(seed, Style::of_seed(seed))
    }

    /// A new piece from `seed`, in `style`.
    pub fn with_style(seed: u64, style: Style) -> Self {
        let mut rng = Rng::new(seed);
        let bell = style.pick_lead(&mut rng);
        Self {
            seed,
            composer: Composer::new(rng, style),
            band: Band::new(bell, style),
            pending: VecDeque::with_capacity(256),
            next_phrase: 0,
            at: 0,
            limiter_gain: 1.0,
            limiter_release: 1.0 - (-1.0 / (LIMITER_RELEASE_S * SAMPLE_RATE as f32)).exp(),
        }
    }

    /// Its seed, to hear it again.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// What plays its melody.
    pub fn lead(&self) -> Bell {
        self.band.bell()
    }

    /// Its style.
    pub fn style(&self) -> Style {
        self.composer.ensemble().style
    }

    /// Who's in its band.
    pub fn ensemble(&self) -> Ensemble {
        self.composer.ensemble()
    }

    /// Its tempo, BPM.
    pub fn bpm(&self) -> f64 {
        self.composer.bpm()
    }

    /// Writes the next samples into `out`, interleaved stereo (left, right). An odd
    /// sample left at the end is set to silence.
    pub fn fill(&mut self, out: &mut [f32]) {
        let mut frames = out.chunks_exact_mut(CHANNELS);
        for frame in &mut frames {
            if self.at >= self.next_phrase {
                self.compose();
            }
            while let Some((start, note)) = self.pending.front().copied()
                && start <= self.at
            {
                self.pending.pop_front();
                let secs = (note.len * 60.0 / self.composer.bpm()) as f32;
                self.band.play(note.part, note.pitch, secs, note.vel);
            }
            let (l, r) = self.band.next_frame();
            let (l, r) = self.limit(l * MASTER_GAIN, r * MASTER_GAIN);
            frame[0] = l;
            frame[1] = r;
            self.at += 1;
        }
        for s in frames.into_remainder() {
            *s = 0.0;
        }
    }

    /// The next phrase's notes, queued after what's still to play.
    fn compose(&mut self) {
        let phrase = self.composer.next_phrase();
        let per_beat = 60.0 / phrase.bpm * f64::from(SAMPLE_RATE);
        let start = self.next_phrase;
        self.pending.extend(
            phrase
                .notes
                .iter()
                .map(|n| (start + (n.start * per_beat) as u64, *n)),
        );
        self.next_phrase = start + (phrase.beats() * per_beat) as u64;
    }

    /// Pulls a peak over the limit down at once (one gain for both sides, so the
    /// stereo picture holds) and lets go slowly; nothing gets past it, nor a NaN.
    fn limit(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (l, r) = if l.is_finite() && r.is_finite() {
            (l, r)
        } else {
            (0.0, 0.0)
        };
        self.limiter_gain += (1.0 - self.limiter_gain) * self.limiter_release;
        let peak = l.abs().max(r.abs());
        if peak * self.limiter_gain > PEAK_LIMIT {
            self.limiter_gain = PEAK_LIMIT / peak;
        }
        let g = self.limiter_gain;
        (
            (l * g).clamp(-PEAK_LIMIT, PEAK_LIMIT),
            (r * g).clamp(-PEAK_LIMIT, PEAK_LIMIT),
        )
    }
}

/// The music's random numbers: SplitMix64, small and the same everywhere.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// A generator from `seed`.
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0.0..1.0`.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// True with probability `p`.
    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    /// A number in `0..n` (`n` > 0).
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next_u64() % u64::from(n.max(1))) as u32
    }

    /// A number in `lo..=hi`.
    pub fn range_u32(&mut self, lo: u32, hi: u32) -> u32 {
        lo + self.below(hi - lo + 1)
    }

    /// A number in `lo..=hi`.
    pub fn range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below((hi - lo + 1) as u32) as i32
    }

    /// A number in `lo..hi`.
    pub fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    /// One of `items` (not empty).
    ///
    /// # Panics
    /// If `items` is empty.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        assert!(!items.is_empty(), "picking from an empty list of choices");
        &items[self.below(items.len() as u32) as usize]
    }

    /// One of the values, as likely as its weight.
    pub fn weighted<T: Copy>(&mut self, items: &[(T, u32)]) -> T {
        let total: u32 = items.iter().map(|(_, w)| w).sum();
        let mut x = self.below(total);
        for &(v, w) in items {
            if x < w {
                return v;
            }
            x -= w;
        }
        items[items.len() - 1].0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(seed: u64, secs: u32) -> Vec<f32> {
        let mut m = WaitingMusic::new(seed);
        let mut out = vec![0.0; (SAMPLE_RATE * secs) as usize * CHANNELS];
        m.fill(&mut out);
        out
    }

    #[test]
    fn a_piece_reads_as_it_plays() {
        for seed in [1, 42, 777, 123_456] {
            let music = WaitingMusic::new(seed);
            let piece = Piece::of(seed);
            assert_eq!(piece.style, music.style());
            assert_eq!(piece.lead, music.lead());
            assert_eq!(piece.comp, music.ensemble().comp);
            assert!((piece.bpm - music.bpm()).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn same_seed_same_samples() {
        assert_eq!(render(42, 3), render(42, 3));
    }

    #[test]
    fn blocks_join_up_as_one_long_fill() {
        let whole = render(5, 2);
        let mut m = WaitingMusic::new(5);
        let mut parts = vec![0.0; whole.len()];
        // 10 ms blocks, as a sound device asks for them.
        for block in parts.chunks_mut(480 * CHANNELS) {
            m.fill(block);
        }
        assert_eq!(whole, parts);
    }

    #[test]
    fn different_seeds_differ() {
        assert_ne!(render(1, 3), render(2, 3));
    }

    #[test]
    fn it_makes_sound() {
        let out = render(3, 10);
        let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt();
        assert!(rms > 0.01, "too quiet: rms {rms}");
    }

    #[test]
    fn an_hour_never_passes_the_peak_limit_nor_gives_nan() {
        // A quarter of an hour in each style, side by side.
        const MINUTES: u32 = 15;
        std::thread::scope(|s| {
            for (seed, style) in (0u64..).zip(Style::ALL) {
                s.spawn(move || {
                    let mut m = WaitingMusic::with_style(0xC0FFEE + seed, style);
                    let mut block = vec![0.0; SAMPLE_RATE as usize * CHANNELS];
                    for _ in 0..MINUTES * 60 {
                        m.fill(&mut block);
                        let worst = block.iter().fold(0.0f32, |w, s| {
                            if s.is_finite() {
                                w.max(s.abs())
                            } else {
                                f32::INFINITY
                            }
                        });
                        assert!(worst <= PEAK_LIMIT, "{style:?}: a sample at {worst}");
                    }
                });
            }
        });
    }

    #[test]
    fn a_block_takes_well_under_its_own_length_to_make() {
        let mut m = WaitingMusic::new(9);
        let mut block = vec![0.0; SAMPLE_RATE as usize * CHANNELS];
        let started = std::time::Instant::now();
        let secs = 10;
        for _ in 0..secs {
            m.fill(&mut block);
        }
        let took = started.elapsed().as_secs_f64();
        // A quarter of real time even in an unoptimized test build: the stream's thread
        // has room to spare.
        assert!(
            took < f64::from(secs) / 4.0,
            "{secs} s of music took {took:.2} s"
        );
    }

    #[test]
    fn odd_sample_left_silent() {
        let mut m = WaitingMusic::new(1);
        let mut out = vec![1.0; 9];
        m.fill(&mut out);
        assert_eq!(out[8], 0.0);
    }
}
