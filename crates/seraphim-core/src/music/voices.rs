//! The band's instruments and the room they play in, synthesized (no samples).
//!
//! Clean, bright and polished, as music for walking into an event: the melody on FM
//! bells (a marimba, or a vibraphone with its tremolo) or a soft flute-like whistle; an
//! FM piano for the stabs, or a drawbar organ as a pad (a few sines, a key click and a
//! rotary speaker's wobble); a voice organ (a saw through a vowel's formants, babbling
//! each chord as a syllable); a soft synth pluck for the arpeggio (a saw whose filter
//! closes fast); a bass (a filtered saw rounded with a sine); a sine for the whistle
//! doubling the melody; and a kit: a kick (a falling sine), a clap (bursts of filtered
//! noise) and closed hats (bright noise). The pad, the voice organ and the pluck duck
//! under each kick and swell back (the "pump" of dance music). The saws are
//! band-limited (polyBLEP). A small room reverb (Freeverb's combs and all-passes, fewer
//! of them) sits behind it all.
//!
//! The jazz styles add a trumpet in a Harmon mute (a saw opening as it's blown, through
//! the mute's resonances, scooping into each note), a Rhodes (the FM piano warmer, with
//! its stereo tremolo), an upright bass (a quick-closing filtered saw, a sine and the
//! finger's thump), a horn section's stabs (three saws a hair apart), a ride cymbal (FM
//! sines over a short burst of noise) and brushes; their pad doesn't pump, but electro
//! swing's does, and noir's room is bigger and darker.
//!
//! Each instrument's settings are the constants at the top of this file.

use std::f32::consts::TAU;

use super::SAMPLE_RATE;
use super::composer::{Part, Style};

// ── Levels and places ───────────────────────────────────────────────────────────────

/// Each part's level (at full velocity) and its place left (−1) to right (+1). The
/// mix: the melody in front, the keys and bass under it, the drums light.
const fn level_and_pan(part: Part) -> (f32, f32) {
    match part {
        Part::Melody => (0.20, 0.1),
        Part::Whistle => (0.05, -0.3),
        Part::Keys => (0.075, -0.25),
        Part::Organ => (0.075, 0.25),
        Part::Voice => (0.16, -0.2),
        Part::Pluck => (0.16, 0.35),
        Part::Bass => (0.26, 0.0),
        Part::Kick => (0.3, 0.0),
        Part::Clap => (0.26, -0.1),
        Part::Hat => (0.2, 0.3),
        Part::Brass => (0.1, -0.3),
        Part::Ride => (0.075, 0.35),
        Part::Brush => (0.16, -0.15),
    }
}

/// Each lead's level against the vibraphone's: the flute's held notes carry more than
/// struck ones; the marimba's bright strike sits back (it stood out too much).
const FLUTE_LEVEL: f32 = 0.85;
const MARIMBA_LEVEL: f32 = 0.65;

/// How much of each part goes to the room: the bells and keys most, the bass none.
const fn reverb_send(part: Part) -> f32 {
    match part {
        Part::Melody | Part::Whistle => 0.3,
        Part::Keys | Part::Pluck => 0.3,
        Part::Organ => 0.2,
        Part::Voice => 0.3,
        Part::Clap => 0.25,
        Part::Bass | Part::Kick => 0.0,
        Part::Hat => 0.05,
        Part::Brass => 0.3,
        Part::Ride => 0.15,
        Part::Brush => 0.1,
    }
}

/// The muted trumpet's and the Rhodes' levels against the parts' own.
const TRUMPET_LEVEL: f32 = 0.9;
const RHODES_LEVEL: f32 = 1.6;

// ── Instruments ─────────────────────────────────────────────────────────────────────

/// Marimba: modulator at 4× the pitch, its brightness gone in a blink; a short ring.
const MARIMBA_RATIO: f32 = 4.0;
const MARIMBA_INDEX: f32 = 2.2;
const MARIMBA_INDEX_DECAY_S: f32 = 0.05;
const MARIMBA_DECAY_S: f32 = 0.45;
/// Vibraphone: a purer bell (3.5× gives the metal's inharmonic shimmer, kept small),
/// a long ring and the motor's tremolo.
const VIBES_RATIO: f32 = 3.5;
const VIBES_INDEX: f32 = 0.9;
const VIBES_INDEX_DECAY_S: f32 = 0.15;
const VIBES_DECAY_S: f32 = 1.4;
const VIBES_TREMOLO_HZ: f32 = 5.2;
const VIBES_TREMOLO_DEPTH: f32 = 0.22;
/// Bells are damped this fast once let go.
const BELL_RELEASE_S: f32 = 0.25;

/// Electric piano: a body (1:1, a little brightness that fades) and the tine's bell
/// (modulator at 14×, a quick ping).
const EP_INDEX: f32 = 1.8;
const EP_INDEX_DECAY_S: f32 = 0.5;
const EP_TINE_RATIO: f32 = 14.0;
const EP_TINE_INDEX: f32 = 0.8;
const EP_TINE_DECAY_S: f32 = 0.03;
const EP_DECAY_S: f32 = 2.0;
const EP_RELEASE_S: f32 = 0.12;

/// Organ: drawbars as the sines' levels (the pitch, its octave, the twelfth and two
/// octaves up), a click of noise as a key closes, and a rotary speaker's slow wobble
/// in pitch and level. It holds while the key's down.
const ORGAN_DRAWBARS: [(f32, f32); 4] = [(1.0, 1.0), (2.0, 0.55), (3.0, 0.3), (4.0, 0.22)];
/// One over the drawbars' sum, so a note's peak is about one.
const ORGAN_NORM: f32 = 1.0 / (1.0 + 0.55 + 0.3 + 0.22);
const ORGAN_CLICK: f32 = 0.25;
const ORGAN_CLICK_S: f32 = 0.004;
const ORGAN_ROTOR_HZ: f32 = 6.2;
const ORGAN_ROTOR_PITCH: f32 = 0.0015;
const ORGAN_ROTOR_LEVEL: f32 = 0.12;
const ORGAN_DECAY_S: f32 = 12.0;
const ORGAN_RELEASE_S: f32 = 0.05;

/// Voice organ: a saw (the voice's buzz) through three band-pass filters at a vowel's
/// formants, sliding from one vowel to the next as each syllable is sung ("wah", "you")
/// with a breath of noise as it starts: the babbling, talking-synth choir of a cosy
/// life-sim game's villagers, singing chords. The formants sit a little higher than an
/// adult's (a small creature's voice).
///
/// Vowels' formants, Hz: F1, F2, F3.
const VOWELS: [[f32; 3]; 5] = [
    [800.0, 1150.0, 2900.0], // a
    [400.0, 2000.0, 2550.0], // e
    [300.0, 2300.0, 3000.0], // i
    [450.0, 800.0, 2830.0],  // o
    [325.0, 700.0, 2530.0],  // u
];
/// The formants' levels and sharpness (Q).
const FORMANT_GAIN: [f32; 3] = [1.0, 0.6, 0.3];
const FORMANT_Q: [f32; 3] = [8.0, 12.0, 16.0];
/// How much higher than an adult's the formants are.
const VOICE_SIZE: f32 = 1.18;
/// How long the vowel takes to slide to the next, seconds.
const VOICE_GLIDE_S: f32 = 0.12;
/// The breath at a syllable's start: its level and length, seconds.
const VOICE_BREATH: f32 = 0.5;
const VOICE_BREATH_S: f32 = 0.012;
/// Its vibrato, coming in after a moment.
const VOICE_VIBRATO_HZ: f32 = 5.0;
const VOICE_VIBRATO_DEPTH: f32 = 0.005;
const VOICE_VIBRATO_DELAY_S: f32 = 0.15;
const VOICE_DECAY_S: f32 = 6.0;
const VOICE_RELEASE_S: f32 = 0.06;
/// The filters take out most of the saw: brought back up to about the other parts'.
const VOICE_MAKEUP: f32 = 2.5;
/// Notes starting closer together than this (samples) are one syllable, sung together.
const SYLLABLE_SAMPLES: u32 = 480;

/// Bass: a saw through a two-pole low-pass whose cutoff falls after the pluck, and a
/// sine under it for the body.
const BASS_CUTOFF_START_HZ: f32 = 1400.0;
const BASS_CUTOFF_END_HZ: f32 = 220.0;
const BASS_CUTOFF_DECAY_S: f32 = 0.07;
const BASS_DECAY_S: f32 = 0.4;
const BASS_RELEASE_S: f32 = 0.05;
const BASS_SUB: f32 = 0.8;

/// Whistle: a sine that swells in, with a vibrato that comes in after a moment.
const WHISTLE_ATTACK_S: f32 = 0.04;
const WHISTLE_RELEASE_S: f32 = 0.12;
const WHISTLE_VIBRATO_HZ: f32 = 5.5;
const WHISTLE_VIBRATO_DEPTH: f32 = 0.004;
const WHISTLE_VIBRATO_DELAY_S: f32 = 0.18;

/// Flute: a sine with a touch of its octave (warmth), a breathy swell and a vibrato
/// that comes in after a moment; it sustains while held.
const FLUTE_OCTAVE: f32 = 0.12;
const FLUTE_ATTACK_S: f32 = 0.035;
const FLUTE_DECAY_S: f32 = 2.5;
const FLUTE_RELEASE_S: f32 = 0.09;
const FLUTE_VIBRATO_HZ: f32 = 5.6;
const FLUTE_VIBRATO_DEPTH: f32 = 0.006;
const FLUTE_VIBRATO_DELAY_S: f32 = 0.22;

/// Muted trumpet (a Harmon mute): a saw through a low-pass that opens as the note is
/// blown, then the mute's nasal resonances; each note scoops up into pitch, and a
/// vibrato comes in late.
const TRUMPET_ATTACK_S: f32 = 0.045;
const TRUMPET_DARK_HZ: f32 = 700.0;
const TRUMPET_BRIGHT_HZ: f32 = 2600.0;
const TRUMPET_MUTE_HZ: [f32; 3] = [1500.0, 2400.0, 3600.0];
const TRUMPET_MUTE_GAIN: f32 = 2.2;
const TRUMPET_BODY: f32 = 0.35;
const TRUMPET_SCOOP: f32 = 0.03;
const TRUMPET_SCOOP_S: f32 = 0.035;
const TRUMPET_BREATH: f32 = 0.06;
const TRUMPET_VIBRATO_HZ: f32 = 5.2;
const TRUMPET_VIBRATO_DEPTH: f32 = 0.007;
const TRUMPET_VIBRATO_DELAY_S: f32 = 0.3;
const TRUMPET_DECAY_S: f32 = 5.0;
const TRUMPET_RELEASE_S: f32 = 0.07;

/// Rhodes: the electric piano warmer (a smaller index, a softer tine), longer, and
/// its stereo tremolo.
const RHODES_INDEX: f32 = 1.1;
const RHODES_INDEX_DECAY_S: f32 = 0.6;
const RHODES_TINE_INDEX: f32 = 0.45;
const RHODES_DECAY_S: f32 = 3.0;
const RHODES_TREMOLO_HZ: f32 = 4.2;
const RHODES_TREMOLO_DEPTH: f32 = 0.45;

/// Upright bass: a saw through a low-pass that closes quickly after the pluck, a sine
/// for the body, and the finger's thump.
const UPRIGHT_CUTOFF_START_HZ: f32 = 900.0;
const UPRIGHT_CUTOFF_END_HZ: f32 = 160.0;
const UPRIGHT_CUTOFF_DECAY_S: f32 = 0.06;
const UPRIGHT_DECAY_S: f32 = 1.1;
const UPRIGHT_RELEASE_S: f32 = 0.06;
const UPRIGHT_SUB: f32 = 0.75;
const UPRIGHT_THUMP: f32 = 1.2;
const UPRIGHT_THUMP_S: f32 = 0.012;

/// Ride cymbal: two FM'd inharmonic sines for the ping, a third for the bell, over
/// bright noise for the wash, ringing on.
const RIDE_HZ: f32 = 3170.0;
const RIDE_RATIO: f32 = 1.47;
const RIDE_BELL_RATIO: f32 = 0.71;
const RIDE_FM: f32 = 4.0;
const RIDE_PING: f32 = 0.25;
const RIDE_PING_S: f32 = 0.1;
const RIDE_WASH: f32 = 0.35;
const RIDE_WASH_HZ: f32 = 6000.0;
/// The wash dies fast, so it never builds into a steady hiss between hits.
const RIDE_WASH_S: f32 = 0.06;
const RIDE_DECAY_S: f32 = 0.6;

/// Brushes: noise between about 1.2 and 7 kHz; a slap, short, or a sweep that swells.
const BRUSH_LOW_HZ: f32 = 1200.0;
const BRUSH_HIGH_HZ: f32 = 7000.0;
const BRUSH_SLAP_S: f32 = 0.1;
const BRUSH_SWEEP_S: f32 = 0.11;
const BRUSH_SWELL_S: f32 = 0.12;
const BRUSH_SWEEP_LEVEL: f32 = 0.09;

/// A horn section: three saws a little apart (players not quite together) through a
/// low-pass that opens as they blow.
const BRASS_DETUNE: [f32; 2] = [1.006, 0.995];
const BRASS_DARK_HZ: f32 = 500.0;
const BRASS_OPEN_HZ: f32 = 5000.0;
const BRASS_ATTACK_S: f32 = 0.03;
const BRASS_DECAY_S: f32 = 1.2;
const BRASS_RELEASE_S: f32 = 0.06;

/// Pluck: a saw through a two-pole low-pass that closes fast after the attack, and a
/// short ring: soft, not a bell.
const PLUCK_CUTOFF_START_HZ: f32 = 3200.0;
const PLUCK_CUTOFF_END_HZ: f32 = 450.0;
const PLUCK_CUTOFF_DECAY_S: f32 = 0.06;
const PLUCK_DECAY_S: f32 = 0.3;
const PLUCK_RELEASE_S: f32 = 0.15;

/// Kick: a sine whose pitch falls from about 160 Hz to its floor in a blink.
const KICK_FLOOR_HZ: f32 = 48.0;
const KICK_SWEEP_HZ: f32 = 110.0;
const KICK_SWEEP_S: f32 = 0.035;
const KICK_DECAY_S: f32 = 0.2;
/// Clap: noise between about 900 Hz and 3.5 kHz, in three quick bursts (hands not quite
/// together), then a short tail.
const CLAP_LOW_HZ: f32 = 900.0;
const CLAP_HIGH_HZ: f32 = 3500.0;
const CLAP_BURST_S: f32 = 0.009;
const CLAP_BURSTS: f32 = 3.0;
const CLAP_DECAY_S: f32 = 0.09;
/// Hat: noise above 7 kHz, short.
const HAT_HZ: f32 = 7000.0;
const HAT_DECAY_S: f32 = 0.03;
/// The pump: how far the pad, the voice organ and the pluck duck under a kick, and how
/// fast they swell back (to 1/e).
const PUMP_DEPTH: f32 = 0.45;
const PUMP_RECOVER_S: f32 = 0.12;

/// Every note starts this softly, so none clicks.
const ATTACK_S: f32 = 0.003;
/// The most notes sounding at once; the oldest goes for a new one (fades too quick to hear).
pub const MAX_VOICES: usize = 48;

/// A phase in turns brought back into 0..1 (phases only ever grow by under a turn).
fn wrap(p: f32) -> f32 {
    if p >= 1.0 { p - 1.0 } else { p }
}

/// sin(2π·`t`), `t` in turns: a polynomial, much quicker than `f32::sin` and within
/// 4·10⁻⁶ of it (far under what 16 bits can hold).
pub fn sin_turns(t: f32) -> f32 {
    // Into −¼..¼ of a turn, where sine is odd and monotonic.
    // Nearest whole turn by a cast (`round` is a library call without SSE4.1).
    let whole = (t + if t >= 0.0 { 0.5 } else { -0.5 }) as i32 as f32;
    let mut x = t - whole;
    if x > 0.25 {
        x = 0.5 - x;
    } else if x < -0.25 {
        x = -0.5 - x;
    }
    let y = TAU * x;
    let y2 = y * y;
    // Taylor to the ninth power: enough on −π/2..π/2.
    // (Multiplying by reciprocals: a division takes several times as long.)
    y * (1.0
        - y2 * (1.0 / 6.0)
            * (1.0 - y2 * (1.0 / 20.0) * (1.0 - y2 * (1.0 / 42.0) * (1.0 - y2 * (1.0 / 72.0)))))
}

/// A saw from −1 to 1 at phase `p` (turns), `dt` turns a sample, its jump smoothed
/// (polyBLEP) so it doesn't alias.
fn saw(p: f32, dt: f32) -> f32 {
    let mut s = 2.0 * p - 1.0;
    if p < dt {
        let x = p / dt;
        s -= x + x - x * x - 1.0;
    } else if p > 1.0 - dt {
        let x = (p - 1.0) / dt;
        s -= x * x + x + x + 1.0;
    }
    s
}

/// A multiplier per sample that decays to 1/e in `secs`.
fn decay(secs: f32) -> f32 {
    (-1.0 / (secs * SAMPLE_RATE as f32)).exp()
}

/// A one-pole low-pass's coefficient for `hz`.
fn one_pole(hz: f32) -> f32 {
    1.0 - (-TAU * hz / SAMPLE_RATE as f32).exp()
}

/// Coefficients worked out once.
#[derive(Debug)]
struct Consts {
    tine_decay: f32,
    hat_hp: f32,
    clap_hp: f32,
    clap_lp: f32,
    pump: f32,
    ride_hp: f32,
    ride_wash: f32,
    brush_lp: f32,
    brush_hp: f32,
}

fn consts() -> &'static Consts {
    static C: std::sync::OnceLock<Consts> = std::sync::OnceLock::new();
    C.get_or_init(|| Consts {
        tine_decay: decay(EP_TINE_DECAY_S),
        hat_hp: one_pole(HAT_HZ),
        clap_hp: one_pole(CLAP_LOW_HZ),
        clap_lp: one_pole(CLAP_HIGH_HZ),
        pump: 1.0 - decay(PUMP_RECOVER_S),
        ride_hp: one_pole(RIDE_WASH_HZ),
        ride_wash: decay(RIDE_WASH_S),
        brush_lp: one_pole(BRUSH_HIGH_HZ),
        brush_hp: one_pole(BRUSH_LOW_HZ),
    })
}

/// What plays the melody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bell {
    Marimba,
    Vibes,
    /// A soft flute-like whistle.
    Flute,
    /// A trumpet in a Harmon mute.
    Trumpet,
}

/// How the band sounds, from its style.
#[derive(Debug, Clone, Copy)]
struct Sound {
    rhodes: bool,
    upright: bool,
    /// The pad, voice organ and pluck duck under the kick.
    pump: bool,
}

impl Sound {
    fn of(style: Style) -> Self {
        let jazz = style != Style::Pop;
        Self {
            rhodes: jazz,
            upright: jazz,
            pump: matches!(style, Style::Pop | Style::Swing),
        }
    }
}

/// One sounding note.
#[derive(Debug, Clone)]
struct Voice {
    part: Part,
    /// Cycles per sample.
    freq: f32,
    phase: f32,
    mod_phase: f32,
    tine_phase: f32,
    /// The tine's FM index, decaying.
    tine: f32,
    /// Samples played.
    age: u32,
    /// Samples until it's let go.
    gate: u32,
    /// The amplitude envelope, and what it decays by each sample (held, then released).
    env: f32,
    env_decay: f32,
    release: f32,
    /// FM index, or the bass's cutoff, decaying.
    bright: f32,
    bright_decay: f32,
    /// Filter states.
    lp1: f32,
    lp2: f32,
    hp: f32,
    noise: u32,
    gain_l: f32,
    gain_r: f32,
    send: f32,
    /// The voice organ's formants, or the trumpet's mute (unused by other parts).
    formants: Formants,
    sound: Sound,
}

/// Three band-pass filters (state-variable, topology-preserving: stable as they move),
/// sliding from one vowel to another.
#[derive(Debug, Clone, Copy, Default)]
struct Formants {
    /// Each filter's two states.
    state: [[f32; 2]; 3],
    /// Each filter's `g` (its tuning) at the start and the end of the slide.
    from: [f32; 3],
    to: [f32; 3],
}

impl Formants {
    /// From vowel `a` to vowel `b` ([`VOWELS`]).
    fn new(a: usize, b: usize) -> Self {
        let g = |hz: f32| (std::f32::consts::PI * hz * VOICE_SIZE / SAMPLE_RATE as f32).tan();
        Self {
            state: [[0.0; 2]; 3],
            from: VOWELS[a].map(g),
            to: VOWELS[b].map(g),
        }
    }

    /// Fixed at `hz`, Hz as they are (a mute's resonances).
    fn fixed(hz: [f32; 3]) -> Self {
        let g = hz.map(|f| (std::f32::consts::PI * f / SAMPLE_RATE as f32).tan());
        Self {
            state: [[0.0; 2]; 3],
            from: g,
            to: g,
        }
    }

    /// One sample of `x` through the three, `t` seconds into the syllable.
    fn next(&mut self, x: f32, t: f32) -> f32 {
        let along = (t * (1.0 / VOICE_GLIDE_S)).min(1.0);
        let mut out = 0.0;
        for f in 0..3 {
            let g = self.from[f] + (self.to[f] - self.from[f]) * along;
            let k = 1.0 / FORMANT_Q[f];
            let [ic1, ic2] = &mut self.state[f];
            let a1 = 1.0 / (1.0 + g * (g + k));
            let v1 = a1 * (*ic1 + g * (x - *ic2));
            let v2 = *ic2 + g * v1;
            *ic1 = 2.0 * v1 - *ic1;
            *ic2 = 2.0 * v2 - *ic2;
            // Flushed before they turn denormal (slow on x86).
            if ic1.abs() < 1e-20 {
                *ic1 = 0.0;
            }
            if ic2.abs() < 1e-20 {
                *ic2 = 0.0;
            }
            // Band-pass, its peak at one.
            out += FORMANT_GAIN[f] * k * v1;
        }
        out
    }
}

/// The band: whatever is sounding, and the room.
#[derive(Debug)]
pub struct Band {
    bell: Bell,
    sound: Sound,
    /// The Rhodes' tremolo, turns.
    trem: f32,
    voices: Vec<Voice>,
    room: Room,
    noise_seed: u32,
    tick: u32,
    /// The pump (1 open, lower under a kick): see [`PUMP_DEPTH`].
    pump: f32,
    /// The voice organ's syllable: when its notes started (`tick`), and its vowels.
    syllable_at: u32,
    vowel: usize,
    next_vowel: usize,
}

impl Band {
    /// A band in `style` whose melody plays `bell`.
    pub fn new(bell: Bell, style: Style) -> Self {
        Self {
            bell,
            sound: Sound::of(style),
            trem: 0.0,
            voices: Vec::with_capacity(MAX_VOICES),
            room: Room::new(style),
            noise_seed: 0x9E37_79B9,
            tick: 0,
            pump: 1.0,
            syllable_at: 0,
            vowel: 0,
            next_vowel: 0,
        }
    }

    /// What plays the melody.
    pub fn bell(&self) -> Bell {
        self.bell
    }

    /// Starts a note: `pitch` (MIDI), held `secs`, at `vel` (0–1).
    pub fn play(&mut self, part: Part, pitch: i32, secs: f32, vel: f32) {
        if self.voices.len() >= MAX_VOICES {
            self.voices.remove(0);
        }
        // The drums have pitches of their own.
        let hz = match part {
            Part::Kick => KICK_FLOOR_HZ,
            Part::Ride => RIDE_HZ,
            _ => 440.0 * 2f32.powf((pitch - 69) as f32 / 12.0),
        };
        let (level, pan) = level_and_pan(part);
        let level = match (part, self.bell) {
            (Part::Melody, Bell::Flute) => level * FLUTE_LEVEL,
            (Part::Melody, Bell::Marimba) => level * MARIMBA_LEVEL,
            (Part::Melody, Bell::Trumpet) => level * TRUMPET_LEVEL,
            (Part::Keys, _) if self.sound.rhodes => level * RHODES_LEVEL,
            _ => level,
        };
        let amp = level * vel.clamp(0.0, 1.0);
        // Equal-power pan.
        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        let (env_decay, release, bright, bright_decay) = match part {
            Part::Melody => match self.bell {
                Bell::Marimba => (
                    decay(MARIMBA_DECAY_S),
                    decay(BELL_RELEASE_S),
                    MARIMBA_INDEX,
                    decay(MARIMBA_INDEX_DECAY_S),
                ),
                Bell::Vibes => (
                    decay(VIBES_DECAY_S),
                    decay(BELL_RELEASE_S),
                    VIBES_INDEX,
                    decay(VIBES_INDEX_DECAY_S),
                ),
                Bell::Flute => (decay(FLUTE_DECAY_S), decay(FLUTE_RELEASE_S), 0.0, 1.0),
                Bell::Trumpet => (
                    decay(TRUMPET_DECAY_S),
                    decay(TRUMPET_RELEASE_S),
                    TRUMPET_SCOOP,
                    decay(TRUMPET_SCOOP_S),
                ),
            },
            Part::Keys if self.sound.rhodes => (
                decay(RHODES_DECAY_S),
                decay(EP_RELEASE_S),
                RHODES_INDEX,
                decay(RHODES_INDEX_DECAY_S),
            ),
            Part::Bass if self.sound.upright => (
                decay(UPRIGHT_DECAY_S),
                decay(UPRIGHT_RELEASE_S),
                UPRIGHT_CUTOFF_START_HZ - UPRIGHT_CUTOFF_END_HZ,
                decay(UPRIGHT_CUTOFF_DECAY_S),
            ),
            Part::Brass => (decay(BRASS_DECAY_S), decay(BRASS_RELEASE_S), 0.0, 1.0),
            Part::Ride => (
                decay(RIDE_DECAY_S),
                decay(RIDE_DECAY_S),
                1.0,
                decay(RIDE_PING_S),
            ),
            // The sweep's flag rides in `bright` (1: a sweep), never decaying.
            Part::Brush if pitch == 1 => (decay(BRUSH_SWEEP_S), decay(BRUSH_SWEEP_S), 1.0, 1.0),
            Part::Brush => (decay(BRUSH_SLAP_S), decay(BRUSH_SLAP_S), 0.0, 1.0),
            Part::Pluck => (
                decay(PLUCK_DECAY_S),
                decay(PLUCK_RELEASE_S),
                PLUCK_CUTOFF_START_HZ - PLUCK_CUTOFF_END_HZ,
                decay(PLUCK_CUTOFF_DECAY_S),
            ),
            Part::Keys => (
                decay(EP_DECAY_S),
                decay(EP_RELEASE_S),
                EP_INDEX,
                decay(EP_INDEX_DECAY_S),
            ),
            Part::Organ => (decay(ORGAN_DECAY_S), decay(ORGAN_RELEASE_S), 0.0, 1.0),
            Part::Voice => (decay(VOICE_DECAY_S), decay(VOICE_RELEASE_S), 0.0, 1.0),
            Part::Bass => (
                decay(BASS_DECAY_S),
                decay(BASS_RELEASE_S),
                BASS_CUTOFF_START_HZ - BASS_CUTOFF_END_HZ,
                decay(BASS_CUTOFF_DECAY_S),
            ),
            Part::Whistle => (1.0, decay(WHISTLE_RELEASE_S), 0.0, 1.0),
            Part::Kick => (
                decay(KICK_DECAY_S),
                decay(KICK_DECAY_S),
                KICK_SWEEP_HZ,
                decay(KICK_SWEEP_S),
            ),
            Part::Clap => (decay(CLAP_DECAY_S), decay(CLAP_DECAY_S), 0.0, 1.0),
            Part::Hat => (decay(HAT_DECAY_S), decay(HAT_DECAY_S), 0.0, 1.0),
        };
        if part == Part::Kick {
            self.pump = 0.0;
        }
        // A new syllable for the voice organ, unless its other notes just started: it
        // slides from the last one's vowel to a new one.
        let formants = if part == Part::Voice {
            if self.tick.wrapping_sub(self.syllable_at) > SYLLABLE_SAMPLES {
                self.syllable_at = self.tick;
                self.vowel = self.next_vowel;
                // Another vowel, picked by the noise's generator: as much the seed's as
                // the rest.
                let step = 1 + (self.noise_seed >> 16) as usize % (VOWELS.len() - 1);
                self.next_vowel = (self.vowel + step) % VOWELS.len();
            }
            Formants::new(self.vowel, self.next_vowel)
        } else if part == Part::Melody && self.bell == Bell::Trumpet {
            Formants::fixed(TRUMPET_MUTE_HZ)
        } else {
            Formants::default()
        };
        self.noise_seed = self
            .noise_seed
            .wrapping_mul(747_796_405)
            .wrapping_add(2_891_336_453);
        self.voices.push(Voice {
            part,
            freq: hz / SAMPLE_RATE as f32,
            phase: 0.0,
            mod_phase: 0.0,
            tine_phase: 0.0,
            tine: if part == Part::Ride {
                1.0
            } else if self.sound.rhodes {
                RHODES_TINE_INDEX
            } else {
                EP_TINE_INDEX
            },
            age: 0,
            gate: (secs.max(0.0) * SAMPLE_RATE as f32) as u32,
            env: 1.0,
            env_decay,
            release,
            bright,
            bright_decay,
            lp1: 0.0,
            lp2: 0.0,
            hp: 0.0,
            noise: self.noise_seed | 1,
            gain_l: amp * angle.cos(),
            gain_r: amp * angle.sin(),
            send: reverb_send(part),
            formants,
            sound: self.sound,
        });
    }

    /// The next stereo sample, before the master's limiter.
    pub fn next_frame(&mut self) -> (f32, f32) {
        let (mut l, mut r, mut send) = (0.0, 0.0, 0.0);
        let bell = self.bell;
        self.pump += (1.0 - self.pump) * consts().pump;
        let pumped = if self.sound.pump {
            1.0 - PUMP_DEPTH * (1.0 - self.pump)
        } else {
            1.0
        };
        self.trem = wrap(self.trem + RHODES_TREMOLO_HZ / SAMPLE_RATE as f32);
        let trem = RHODES_TREMOLO_DEPTH * sin_turns(self.trem);
        let rhodes = self.sound.rhodes;
        for v in &mut self.voices {
            let s = v.sample(bell)
                * if matches!(v.part, Part::Organ | Part::Voice | Part::Pluck) {
                    pumped
                } else {
                    1.0
                };
            // The Rhodes' tremolo pans it side to side.
            let (pl, pr) = if rhodes && v.part == Part::Keys {
                (1.0 + trem, 1.0 - trem)
            } else {
                (1.0, 1.0)
            };
            l += s * v.gain_l * pl;
            r += s * v.gain_r * pr;
            send += s * (v.gain_l + v.gain_r) * 0.5 * v.send;
        }
        // Finished voices go now and then, not every sample.
        self.tick = self.tick.wrapping_add(1);
        if self.tick.is_multiple_of(SWEEP_EVERY) {
            self.voices.retain(|v| v.env > SILENT);
        }
        let (wl, wr) = self.room.next(send);
        (l + wl, r + wr)
    }
}

/// How often, in samples, finished voices are cleared away.
const SWEEP_EVERY: u32 = 64;

/// Below this a decaying modulation is zero (before it turns denormal, slow on x86).
const FLUSH: f32 = 1e-6;

/// Below this a voice is done.
const SILENT: f32 = 1e-4;

impl Voice {
    fn sample(&mut self, bell: Bell) -> f32 {
        let t = self.age as f32 * (1.0 / SAMPLE_RATE as f32);
        let attack_samples = ATTACK_S * SAMPLE_RATE as f32;
        let attack = if (self.age as f32) < attack_samples {
            self.age as f32 * (1.0 / attack_samples)
        } else {
            1.0
        };
        self.age += 1;
        let held = self.gate > 0;
        if held {
            self.gate -= 1;
        }
        let out = match self.part {
            Part::Melody if bell == Bell::Trumpet => {
                let vib = if t > TRUMPET_VIBRATO_DELAY_S {
                    TRUMPET_VIBRATO_DEPTH * sin_turns(TRUMPET_VIBRATO_HZ * t)
                } else {
                    0.0
                };
                let swell = (t * (1.0 / TRUMPET_ATTACK_S)).min(1.0);
                let mut x = saw(self.phase, self.freq);
                // Breath as the note starts, gone once it's blown.
                x += TRUMPET_BREATH * self.white() * (1.0 - swell);
                let x2 = TAU * (TRUMPET_DARK_HZ + TRUMPET_BRIGHT_HZ * swell * self.env)
                    / SAMPLE_RATE as f32;
                let k = x2 - 0.5 * x2 * x2;
                self.lp1 += k * (x - self.lp1);
                self.lp2 += k * (self.lp1 - self.lp2);
                // The scoop: a little flat at first (`bright`, decaying), into pitch.
                self.phase = (self.phase + self.freq * (vib - self.bright)).max(0.0);
                (TRUMPET_MUTE_GAIN * self.formants.next(self.lp2, 1.0) + TRUMPET_BODY * self.lp2)
                    * swell
            }
            Part::Brass => {
                let swell = (t * (1.0 / BRASS_ATTACK_S)).min(1.0);
                let x = (saw(self.phase, self.freq)
                    + saw(self.mod_phase, self.freq * BRASS_DETUNE[0])
                    + saw(self.tine_phase, self.freq * BRASS_DETUNE[1]))
                    * (1.0 / 3.0);
                self.mod_phase = wrap(self.mod_phase + self.freq * BRASS_DETUNE[0]);
                self.tine_phase = wrap(self.tine_phase + self.freq * BRASS_DETUNE[1]);
                let x2 =
                    TAU * (BRASS_DARK_HZ + BRASS_OPEN_HZ * swell * self.env) / SAMPLE_RATE as f32;
                let k = x2 - 0.5 * x2 * x2;
                self.lp1 += k * (x - self.lp1);
                self.lp2 += k * (self.lp1 - self.lp2);
                self.lp2 * swell
            }
            Part::Ride => {
                let m = sin_turns(self.mod_phase) * RIDE_FM;
                self.mod_phase = wrap(self.mod_phase + self.freq * RIDE_RATIO);
                let ping = sin_turns(self.phase + m * (1.0 / TAU));
                let bell = sin_turns(self.tine_phase);
                self.tine_phase = wrap(self.tine_phase + self.freq * RIDE_BELL_RATIO);
                let n = self.white();
                self.hp += consts().ride_hp * (n - self.hp);
                let wash = n - self.hp;
                let washed = RIDE_WASH * wash * self.tine;
                self.tine = if self.tine > FLUSH {
                    self.tine * consts().ride_wash
                } else {
                    0.0
                };
                (RIDE_PING * (ping + 0.3 * bell) * self.bright) + washed
            }
            Part::Brush => {
                let n = self.white();
                self.lp1 += consts().brush_lp * (n - self.lp1);
                self.hp += consts().brush_hp * (self.lp1 - self.hp);
                let band = self.lp1 - self.hp;
                if self.bright > 0.5 {
                    // A sweep: swells in, then lets go.
                    let swell = (t * (1.0 / BRUSH_SWELL_S)).min(1.0);
                    BRUSH_SWEEP_LEVEL * band * swell * swell * 2.0
                } else {
                    2.0 * band
                }
            }
            Part::Melody if bell == Bell::Flute => {
                let vib = if t > FLUTE_VIBRATO_DELAY_S {
                    1.0 + FLUTE_VIBRATO_DEPTH * sin_turns(FLUTE_VIBRATO_HZ * t)
                } else {
                    1.0
                };
                let swell = (t * (1.0 / FLUTE_ATTACK_S)).min(1.0);
                let s = sin_turns(self.phase) + FLUTE_OCTAVE * sin_turns(2.0 * self.phase);
                self.phase = wrap(self.phase + self.freq * (vib - 1.0)).max(0.0);
                s * swell
            }
            Part::Pluck => {
                let saw = saw(self.phase, self.freq);
                // 1 − e^−x to second order, as the bass's.
                let x = TAU * (PLUCK_CUTOFF_END_HZ + self.bright) / SAMPLE_RATE as f32;
                let k = x - 0.5 * x * x;
                self.lp1 += k * (saw - self.lp1);
                self.lp2 += k * (self.lp1 - self.lp2);
                self.lp2
            }
            Part::Melody => {
                let ratio = match bell {
                    Bell::Vibes | Bell::Trumpet => VIBES_RATIO,
                    _ => MARIMBA_RATIO,
                };
                let m = sin_turns(self.mod_phase) * self.bright;
                self.mod_phase = wrap(self.mod_phase + self.freq * ratio);
                let s = sin_turns(self.phase + m * (1.0 / TAU));
                let trem = match bell {
                    Bell::Vibes => {
                        1.0 - VIBES_TREMOLO_DEPTH * (0.5 + 0.5 * sin_turns(VIBES_TREMOLO_HZ * t))
                    }
                    _ => 1.0,
                };
                s * trem
            }
            Part::Keys => {
                let m = sin_turns(self.mod_phase) * self.bright;
                let tine = sin_turns(self.tine_phase) * self.tine;
                // To zero once inaudible: left to decay it turns denormal (slow on x86).
                self.tine = if self.tine > FLUSH {
                    self.tine * consts().tine_decay
                } else {
                    0.0
                };
                self.mod_phase = wrap(self.mod_phase + self.freq);
                self.tine_phase = wrap(self.tine_phase + self.freq * EP_TINE_RATIO);
                sin_turns(self.phase + (m + tine) * (1.0 / TAU))
            }
            Part::Voice => {
                let vib = if t > VOICE_VIBRATO_DELAY_S {
                    VOICE_VIBRATO_DEPTH * sin_turns(VOICE_VIBRATO_HZ * t)
                } else {
                    0.0
                };
                let mut x = saw(self.phase, self.freq);
                if t < VOICE_BREATH_S {
                    x += VOICE_BREATH * self.white() * (1.0 - t * (1.0 / VOICE_BREATH_S));
                }
                self.phase = (self.phase + self.freq * vib).max(0.0);
                VOICE_MAKEUP * self.formants.next(x, t)
            }
            Part::Organ => {
                let wobble = sin_turns(ORGAN_ROTOR_HZ * t);
                let p = self.phase;
                let mut s = 0.0;
                for (h, level) in ORGAN_DRAWBARS {
                    s += level * sin_turns(h * p);
                }
                // The key's click, the first few milliseconds.
                if t < ORGAN_CLICK_S {
                    s += ORGAN_CLICK * self.white() * (1.0 - t * (1.0 / ORGAN_CLICK_S));
                }
                // The rotor's pitch wobble, either way (a negative phase is fine: the
                // step below brings it back over zero).
                self.phase += self.freq * ORGAN_ROTOR_PITCH * wobble;
                s * ORGAN_NORM * (1.0 - ORGAN_ROTOR_LEVEL * (0.5 + 0.5 * wobble))
            }
            Part::Bass if self.sound.upright => {
                let p = self.phase;
                let mut x = saw(p, self.freq);
                if t < UPRIGHT_THUMP_S {
                    x += UPRIGHT_THUMP * self.white() * (1.0 - t * (1.0 / UPRIGHT_THUMP_S));
                }
                let c = TAU * (UPRIGHT_CUTOFF_END_HZ + self.bright) / SAMPLE_RATE as f32;
                let k = c - 0.5 * c * c;
                self.lp1 += k * (x - self.lp1);
                self.lp2 += k * (self.lp1 - self.lp2);
                0.55 * self.lp2 + UPRIGHT_SUB * sin_turns(p) * (0.6 + 0.4 * self.env)
            }
            Part::Bass => {
                // A saw with its jump smoothed (polyBLEP), so the low notes don't alias.
                let p = self.phase;
                let dt = self.freq;
                let saw = saw(p, dt);
                // 1 − e^−x to second order: exact enough at a bass's cutoffs, and cheap.
                let x = TAU * (BASS_CUTOFF_END_HZ + self.bright) / SAMPLE_RATE as f32;
                let k = x - 0.5 * x * x;
                self.lp1 += k * (saw - self.lp1);
                self.lp2 += k * (self.lp1 - self.lp2);
                self.lp2 + BASS_SUB * sin_turns(p)
            }
            Part::Whistle => {
                let vib = if t > WHISTLE_VIBRATO_DELAY_S {
                    1.0 + WHISTLE_VIBRATO_DEPTH * sin_turns(WHISTLE_VIBRATO_HZ * t)
                } else {
                    1.0
                };
                let swell = (t / WHISTLE_ATTACK_S).min(1.0);
                let s = sin_turns(self.phase) * swell;
                self.phase = (self.phase + self.freq * (vib - 1.0)).fract();
                s
            }
            Part::Kick => {
                let s = sin_turns(self.phase);
                // The pitch falls: the phase runs at the floor plus what's left of the sweep.
                self.phase = wrap(self.phase + self.bright * (1.0 / SAMPLE_RATE as f32));
                s
            }
            Part::Clap => {
                let n = self.white();
                // Band-passed: a low-pass, less what's under its floor.
                self.lp1 += consts().clap_lp * (n - self.lp1);
                self.hp += consts().clap_hp * (self.lp1 - self.hp);
                let band = self.lp1 - self.hp;
                // Each burst starts loud and falls; after them, the envelope's tail.
                let bursts = if t < CLAP_BURST_S * CLAP_BURSTS {
                    let within = t - (t * (1.0 / CLAP_BURST_S)).floor() * CLAP_BURST_S;
                    1.0 - 0.7 * within * (1.0 / CLAP_BURST_S)
                } else {
                    1.0
                };
                2.0 * band * bursts
            }
            Part::Hat => {
                let n = self.white();
                self.hp += consts().hat_hp * (n - self.hp);
                n - self.hp
            }
        };
        self.phase = wrap(self.phase + self.freq);
        if self.bright_decay < 1.0 {
            self.bright = if self.bright > FLUSH {
                self.bright * self.bright_decay
            } else {
                0.0
            };
        }
        let e = self.env * attack;
        self.env *= if held {
            self.env_decay
        } else {
            self.release.min(self.env_decay)
        };
        out * e
    }

    /// White noise, −1 to 1.
    fn white(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        (self.noise as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

// ── The room ────────────────────────────────────────────────────────────────────────

/// Comb lengths, samples at 48 kHz (Freeverb's, scaled from 44.1 kHz; four of its
/// eight, for a small room); the right side's are a little longer, for width.
const COMBS: [usize; 4] = [1214, 1293, 1390, 1476];
const ALLPASSES: [usize; 2] = [605, 480];
const STEREO_SPREAD: usize = 25;
/// How long the room rings (the combs' feedback) and how dark it is (their damping).
const ROOM_FEEDBACK: f32 = 0.78;
const ROOM_DAMP: f32 = 0.35;
const ALLPASS_FEEDBACK: f32 = 0.5;
/// The wet signal's level.
const ROOM_WET: f32 = 0.22;

#[derive(Debug)]
struct Comb {
    buf: Vec<f32>,
    at: usize,
    store: f32,
    feedback: f32,
    damp: f32,
}

impl Comb {
    fn new(len: usize, feedback: f32, damp: f32) -> Self {
        Self {
            buf: vec![0.0; len],
            at: 0,
            store: 0.0,
            feedback,
            damp,
        }
    }

    fn next(&mut self, x: f32) -> f32 {
        let y = self.buf[self.at];
        self.store = y * (1.0 - self.damp) + self.store * self.damp;
        // Flushed to zero before it turns denormal (slow on x86).
        if self.store.abs() < 1e-20 {
            self.store = 0.0;
        }
        self.buf[self.at] = x + self.store * self.feedback;
        self.at += 1;
        if self.at == self.buf.len() {
            self.at = 0;
        }
        y
    }
}

#[derive(Debug)]
struct Allpass {
    buf: Vec<f32>,
    at: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len],
            at: 0,
        }
    }

    fn next(&mut self, x: f32) -> f32 {
        let b = self.buf[self.at];
        self.buf[self.at] = x + b * ALLPASS_FEEDBACK;
        self.at += 1;
        if self.at == self.buf.len() {
            self.at = 0;
        }
        b - x
    }
}

#[derive(Debug)]
struct Room {
    combs: [Vec<Comb>; 2],
    allpasses: [Vec<Allpass>; 2],
    wet: f32,
}

impl Room {
    fn new(style: Style) -> Self {
        // (feedback, damping, wet): noir's room is bigger and darker.
        let (feedback, damp, wet) = match style {
            Style::Noir => (0.86, 0.5, 0.3),
            Style::Lounge | Style::Swing => (0.8, 0.4, 0.22),
            Style::Pop => (ROOM_FEEDBACK, ROOM_DAMP, ROOM_WET),
        };
        let side = |extra: usize| {
            (
                COMBS
                    .iter()
                    .map(|&n| Comb::new(n + extra, feedback, damp))
                    .collect(),
                ALLPASSES.iter().map(|&n| Allpass::new(n + extra)).collect(),
            )
        };
        let (cl, al) = side(0);
        let (cr, ar) = side(STEREO_SPREAD);
        Self {
            combs: [cl, cr],
            allpasses: [al, ar],
            wet,
        }
    }

    fn next(&mut self, x: f32) -> (f32, f32) {
        let mut out = [0.0; 2];
        for (side, o) in out.iter_mut().enumerate() {
            let mut y: f32 = self.combs[side].iter_mut().map(|c| c.next(x)).sum();
            for a in &mut self.allpasses[side] {
                y = a.next(y);
            }
            *o = y * self.wet;
        }
        (out[0], out[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RMS of `frames` stereo frames from `band`.
    fn rms(band: &mut Band, frames: usize) -> f32 {
        let sum: f32 = (0..frames)
            .map(|_| {
                let (l, r) = band.next_frame();
                l * l + r * r
            })
            .sum();
        (sum / (2 * frames) as f32).sqrt()
    }

    #[test]
    fn a_cymbal_and_a_brush_fall_quiet_between_beats() {
        // At the slowest tempo a ride is hit every beat or so; its noise must be gone
        // well before, or the hits build into a steady hiss.
        let ms = |n: u32| (SAMPLE_RATE / 1000 * n) as usize;
        for (part, pitch) in [(Part::Ride, 0), (Part::Brush, 0), (Part::Brush, 1)] {
            let mut band = Band::new(Bell::Vibes, Style::Noir);
            band.play(part, pitch, 0.05, 1.0);
            // The hit, or a sweep's swell; then what's left by the next beat.
            let hit = rms(&mut band, ms(200));
            rms(&mut band, ms(300));
            let after = rms(&mut band, ms(100));
            assert!(after < hit * 0.05, "{part:?} {pitch}: {after} after {hit}");
        }
    }

    #[test]
    fn fast_sine_matches_sine() {
        for i in -4000..4000 {
            let t = i as f32 / 997.0;
            assert!((sin_turns(t) - (TAU * t).sin()).abs() < 1e-5, "{t}");
        }
    }
}
