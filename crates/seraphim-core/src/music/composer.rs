//! The composer: a phrase at a time, from a seed, as notes in beats.
//!
//! A piece is a run of 8-bar phrases in one bright tempo with a bounce. A short motif is
//! stated, repeated with a small change, stated again over new chords and answered by a
//! cadence; it carries on from phrase to phrase, varied. Every few phrases comes a turn:
//! a bridge (new chords, a motif of its own), a breakdown (drums and bass out) or a lift
//! up a fourth, and then the home key again. The harmony is major with sevenths and
//! ninths, from the turnarounds below, now and then a borrowed chord. Under the melody,
//! as in console game music: an arpeggio running up the chord in sixteenths, off-beat
//! stabs on the electric piano, a bass bouncing between octaves, and a light kit (kick,
//! snare on 2 and 4, hi-hats).
//!
//! The rules' numbers are the constants at the top of this file.

use std::ops::RangeInclusive;

use super::Rng;

// ── Form ────────────────────────────────────────────────────────────────────────────

/// The tempo's range, BPM: upbeat, as a game's title or menu music. Each piece picks one.
pub const TEMPO_BPM: RangeInclusive<f64> = 120.0..=136.0;
/// Where an off-beat eighth falls, as a share of the beat: 0.5 is straight, 0.667 a full
/// triplet swing. Just over straight: a bounce, not a lilt.
pub const SWING: f64 = 0.53;
/// How often a phrase has the arpeggio (always in a lift; never in the first phrase).
pub const ARP_CHANCE: f64 = 0.65;
/// Bars in a phrase, and beats in a bar.
pub const BARS_PER_PHRASE: usize = 8;
pub const BEATS_PER_BAR: usize = 4;
/// Eighths in a bar: the grid the melody's rhythm is written on.
const EIGHTHS_PER_BAR: u32 = 2 * BEATS_PER_BAR as u32;
/// Phrases in the home key between turns (a bridge, breakdown or lift), at random.
pub const PHRASES_BETWEEN_TURNS: RangeInclusive<u32> = 4..=8;
/// A lift's key change, semitones: up a fourth.
pub const LIFT: i32 = 5;
/// After this many turns the main motif is made anew, so a long break keeps moving.
pub const TURNS_PER_MOTIF: u32 = 2;
/// The home key's tonic, MIDI notes: C4 to G4 (the melody sits above it).
pub const TONICS: RangeInclusive<i32> = 60..=67;
/// How far timing is nudged at random, in beats either way: enough to sound played.
pub const HUMANIZE_BEATS: f64 = 0.012;

// ── Harmony ─────────────────────────────────────────────────────────────────────────

/// A chord's shape over its root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Maj7,
    Min7,
    Dom7,
    HalfDim,
}

impl Quality {
    /// Its chord tones, semitones over the root: the triad and the seventh.
    pub const fn tones(self) -> [i32; 4] {
        match self {
            Quality::Maj7 => [0, 4, 7, 11],
            Quality::Min7 => [0, 3, 7, 10],
            Quality::Dom7 => [0, 4, 7, 10],
            Quality::HalfDim => [0, 3, 6, 10],
        }
    }

    /// The tension added when voiced: the ninth (a half-diminished chord's eleventh,
    /// as its ninth clashes).
    const fn tension(self) -> i32 {
        match self {
            Quality::HalfDim => 17,
            _ => 14,
        }
    }
}

/// A chord in the key: its root in semitones over the tonic, and its shape.
type Sym = (i32, Quality);

const I: Sym = (0, Quality::Maj7);
const II: Sym = (2, Quality::Min7);
const III: Sym = (4, Quality::Min7);
const IV: Sym = (5, Quality::Maj7);
const V: Sym = (7, Quality::Dom7);
const VI: Sym = (9, Quality::Min7);
/// Borrowed from the minor: iv, ♭VII (the backdoor to I) and ♭VI.
const IV_MIN: Sym = (5, Quality::Min7);
const FLAT_VII: Sym = (10, Quality::Dom7);
const FLAT_VI: Sym = (8, Quality::Maj7);
/// The ii of the relative minor, for the bridge.
const VII_HALF: Sym = (11, Quality::HalfDim);

/// A bar's chords: one, or two of two beats each.
type Bar = &'static [Sym];

/// The phrase's first four bars, ending open, on V (I–vi–ii–V and kin).
const OPENING: &[[Bar; 4]] = &[
    [&[I], &[VI], &[II], &[V]],
    [&[I], &[IV], &[II], &[V]],
    [&[IV], &[III], &[II], &[V]],
    [&[I, VI], &[II, V], &[III, VI], &[II, V]],
    [&[I], &[III], &[IV], &[II, V]],
];
/// Its last four, closing on I (ii–V–I, IV–iii–ii–I and kin).
const CLOSING: &[[Bar; 4]] = &[
    [&[I], &[VI], &[II, V], &[I]],
    [&[IV], &[III], &[II, V], &[I]],
    [&[II], &[V], &[I], &[I]],
    [&[IV], &[III], &[II], &[I]],
    [&[I, VI], &[II, V], &[III, VI], &[I]],
];
/// A bridge's eight bars: away from I, back through ii–V.
const BRIDGE: &[[Bar; 8]] = &[
    [&[IV], &[IV], &[III], &[VI], &[II], &[II], &[V], &[V]],
    [
        &[VI],
        &[III],
        &[IV],
        &[I],
        &[II],
        &[VII_HALF, III],
        &[II],
        &[V],
    ],
    [
        &[IV],
        &[IV_MIN],
        &[III],
        &[VI],
        &[II],
        &[V],
        &[III, VI],
        &[II, V],
    ],
];
/// How often a phrase borrows a chord: IV followed by iv, or the backdoor (iv–♭VII)
/// for the closing ii–V, or ♭VI before it.
pub const BORROW_CHANCE: f64 = 0.25;

// ── Melody ──────────────────────────────────────────────────────────────────────────

/// The major scale, semitones over the tonic.
const SCALE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
/// The melody's lowest note over the tonic, and its span: an octave and a half.
pub const MELODY_LOW: i32 = 4;
pub const MELODY_SPAN: i32 = 18;
/// A bar's rhythms for the motif, as (start, length) in eighths.
const CELLS: &[&[(u32, u32)]] = &[
    &[(0, 2), (2, 2), (4, 3)],
    &[(0, 3), (3, 1), (4, 4)],
    &[(1, 1), (2, 2), (4, 2), (6, 2)],
    &[(0, 2), (3, 1), (4, 2), (6, 2)],
    &[(0, 1), (1, 1), (2, 2), (4, 4)],
    &[(0, 2), (2, 1), (3, 3)],
    &[(1, 2), (3, 1), (4, 4)],
    &[(0, 2), (2, 2), (4, 2), (6, 1)],
];
/// Rhythms for a motif's second bar, which rests more: long notes.
const LONG_CELLS: &[&[(u32, u32)]] = &[
    &[(0, 6)],
    &[(0, 3), (3, 1), (4, 4)],
    &[(0, 2), (2, 4)],
    &[(0, 2), (2, 2), (4, 3)],
];
/// The cadence's last bar: one long note, or two.
const CADENCE_CELLS: &[&[(u32, u32)]] = &[&[(0, 6)], &[(0, 2), (2, 5)], &[(0, 7)]];
/// The steps between motif notes, scale degrees, with their weights: mostly steps, some
/// repeats and thirds, the odd leap (which the next step turns back from).
const STEPS: &[(i32, u32)] = &[
    (-1, 26),
    (1, 26),
    (-2, 12),
    (2, 12),
    (0, 3),
    (3, 6),
    (-3, 5),
    (4, 4),
    (-4, 3),
    (5, 2),
    (7, 1),
];
/// How often a phrase doubles the melody an octave up on the whistle (always in a lift).
pub const DOUBLING_CHANCE: f64 = 0.3;

// ── Parts ───────────────────────────────────────────────────────────────────────────

/// Who plays a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The melody: FM bells (marimba or vibraphone) or a soft square lead.
    Melody,
    /// The melody's double an octave up, a soft sine.
    Whistle,
    /// Off-beat chord stabs, FM electric piano.
    Keys,
    /// The chord's notes running up in sixteenths, a soft pulse wave.
    Arp,
    /// Bass, a filtered saw.
    Bass,
    /// A soft kick drum.
    Kick,
    /// A snare on 2 and 4.
    Snare,
    /// Closed hi-hat.
    Hat,
}

/// A note, in beats from its phrase's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub part: Part,
    /// When it starts, beats (swing and humanizing applied).
    pub start: f64,
    /// How long it's held, beats.
    pub len: f64,
    /// MIDI note number (drums: none, 0).
    pub pitch: i32,
    /// Loudness, 0–1.
    pub vel: f32,
}

/// A chord and the beats it lasts, in its phrase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChordSpan {
    /// First beat (straight time).
    pub start: f64,
    /// Beats.
    pub len: f64,
    /// Root, MIDI pitch class in the phrase's key (0–11 over C).
    pub root: i32,
    pub quality: Quality,
}

impl ChordSpan {
    /// Whether `pitch` is one of its chord tones.
    pub fn has(&self, pitch: i32) -> bool {
        self.quality
            .tones()
            .iter()
            .any(|t| (self.root + t - pitch).rem_euclid(12) == 0)
    }
}

/// What kind of phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// In the home key, with the main motif.
    Main,
    /// New chords and a motif of its own.
    Bridge,
    /// The band drops out but for keys, melody and shaker.
    Breakdown,
    /// Up a fourth.
    Lift,
}

/// One phrase: its notes, chords and tempo.
#[derive(Debug, Clone)]
pub struct Phrase {
    pub kind: Kind,
    pub bpm: f64,
    /// Bars long.
    pub bars: usize,
    pub chords: Vec<ChordSpan>,
    /// Sorted by start.
    pub notes: Vec<Note>,
}

impl Phrase {
    /// Its length in beats.
    pub fn beats(&self) -> f64 {
        (self.bars * BEATS_PER_BAR) as f64
    }

    /// The chord sounding at beat `at` (straight time).
    pub fn chord_at(&self, at: f64) -> Option<&ChordSpan> {
        self.chords
            .iter()
            .find(|c| at >= c.start - 1e-9 && at < c.start + c.len - 1e-9)
    }
}

// ── The composer ────────────────────────────────────────────────────────────────────

/// A motif's note: where it starts and how long, in eighths from the motif's start, and
/// its step from the note before, in scale degrees.
#[derive(Debug, Clone, Copy)]
struct MotifNote {
    at: u32,
    len: u32,
    step: i32,
}

/// Makes phrase after phrase for one piece.
#[derive(Debug)]
pub struct Composer {
    rng: Rng,
    bpm: f64,
    tonic: i32,
    motif: Vec<MotifNote>,
    phrases: u32,
    until_turn: u32,
    turns: u32,
    /// The melody's last pitch, so a phrase carries on from the one before.
    last_pitch: Option<i32>,
    /// The keys' last voicing, to lead from.
    last_voicing: Vec<i32>,
    /// Whether the bass bounces between octaves (else it drives on the root and fifth).
    bounce: bool,
}

impl Composer {
    /// A new piece from `rng`.
    pub fn new(mut rng: Rng) -> Self {
        let bpm = rng.range_f64(*TEMPO_BPM.start(), *TEMPO_BPM.end()).round();
        let tonic = rng.range_i32(*TONICS.start(), *TONICS.end());
        let motif = make_motif(&mut rng);
        let until_turn =
            rng.range_u32(*PHRASES_BETWEEN_TURNS.start(), *PHRASES_BETWEEN_TURNS.end());
        Self {
            rng,
            bpm,
            tonic,
            motif,
            phrases: 0,
            until_turn,
            turns: 0,
            last_pitch: None,
            last_voicing: Vec::new(),
            bounce: true,
        }
    }

    /// The piece's tempo.
    pub fn bpm(&self) -> f64 {
        self.bpm
    }

    /// The next phrase.
    pub fn next_phrase(&mut self) -> Phrase {
        let kind = if self.until_turn == 0 {
            self.turns += 1;
            self.until_turn = self
                .rng
                .range_u32(*PHRASES_BETWEEN_TURNS.start(), *PHRASES_BETWEEN_TURNS.end());
            match self.rng.below(3) {
                0 => Kind::Bridge,
                1 => Kind::Breakdown,
                _ => Kind::Lift,
            }
        } else {
            self.until_turn -= 1;
            if self.turns > 0
                && self.turns.is_multiple_of(TURNS_PER_MOTIF)
                && self.until_turn + 1 == *PHRASES_BETWEEN_TURNS.end()
            {
                self.motif = make_motif(&mut self.rng);
            }
            Kind::Main
        };
        // The bass bounces between octaves, mostly.
        self.bounce = self.rng.chance(0.7);
        let first = self.phrases == 0;
        self.phrases += 1;
        let key = self.tonic + if kind == Kind::Lift { LIFT } else { 0 };
        let chords = self.chords(kind, key);
        let motif = if kind == Kind::Bridge {
            make_motif(&mut self.rng)
        } else {
            self.motif.clone()
        };
        let mut notes = Vec::with_capacity(160);
        let melody = self.melody(&motif, &chords, key);
        let doubled = kind == Kind::Lift || (!first && self.rng.chance(DOUBLING_CHANCE));
        for n in &melody {
            notes.push(*n);
            if doubled {
                notes.push(Note {
                    part: Part::Whistle,
                    pitch: n.pitch + 12,
                    vel: n.vel * 0.8,
                    ..*n
                });
            }
        }
        self.keys(&chords, kind, &mut notes);
        if !first && (kind == Kind::Lift || self.rng.chance(ARP_CHANCE)) {
            self.arp(&chords, &mut notes);
        }
        if kind != Kind::Breakdown {
            self.bass(&chords, &mut notes);
        }
        self.drums(kind, first, &mut notes);
        for n in &mut notes {
            n.start = (n.start + self.rng.range_f64(-HUMANIZE_BEATS, HUMANIZE_BEATS)).max(0.0);
        }
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        Phrase {
            kind,
            bpm: self.bpm,
            bars: BARS_PER_PHRASE,
            chords,
            notes,
        }
    }

    /// The phrase's chords: an opening and a closing half, or a bridge; maybe one
    /// borrowed.
    fn chords(&mut self, kind: Kind, key: i32) -> Vec<ChordSpan> {
        let mut bars: Vec<Vec<Sym>> = if kind == Kind::Bridge {
            self.rng.pick(BRIDGE).iter().map(|b| b.to_vec()).collect()
        } else {
            let open = self.rng.pick(OPENING);
            let close = self.rng.pick(CLOSING);
            open.iter()
                .chain(close.iter())
                .map(|b| b.to_vec())
                .collect()
        };
        if kind != Kind::Bridge && self.rng.chance(BORROW_CHANCE) {
            borrow(&mut bars, &mut self.rng);
        }
        let mut spans = Vec::with_capacity(12);
        for (i, bar) in bars.iter().enumerate() {
            let each = BEATS_PER_BAR as f64 / bar.len() as f64;
            for (k, (root, quality)) in bar.iter().enumerate() {
                spans.push(ChordSpan {
                    start: (i * BEATS_PER_BAR) as f64 + k as f64 * each,
                    len: each,
                    root: (key + root).rem_euclid(12),
                    quality: *quality,
                });
            }
        }
        spans
    }

    /// The melody: the motif stated (bars 1–2), varied (3–4), stated over the next
    /// chords (5–6) and answered by a cadence (7–8), its notes fitted to the chords.
    fn melody(&mut self, motif: &[MotifNote], chords: &[ChordSpan], key: i32) -> Vec<Note> {
        let varied = vary(motif, &mut self.rng);
        let third = if self.rng.chance(0.5) {
            vary(motif, &mut self.rng)
        } else {
            motif.to_vec()
        };
        let answer = answer(motif, &mut self.rng);
        let mut eighths: Vec<MotifNote> = Vec::with_capacity(32);
        for (i, part) in [motif, &varied, &third, &answer].into_iter().enumerate() {
            let at = i as u32 * 2 * EIGHTHS_PER_BAR;
            eighths.extend(part.iter().map(|n| MotifNote {
                at: n.at + at,
                ..*n
            }));
        }
        let low = key + MELODY_LOW;
        let high = low + MELODY_SPAN;
        // Each statement starts again from a chord tone near the middle (or near the
        // last note), so the motif is recognisable; the steps run on from there.
        let mut degree = 0;
        let mut pitches: Vec<i32> = Vec::with_capacity(eighths.len());
        let starts: Vec<u32> = (0..4).map(|i| i * 2 * EIGHTHS_PER_BAR).collect();
        let mut prev_step: i32 = 0;
        for n in &eighths {
            let beat = n.at as f64 / 2.0;
            let chord = chord_at(chords, beat);
            if starts.contains(&n.at) || pitches.is_empty() {
                let near = self.last_pitch.unwrap_or(low + MELODY_SPAN / 2);
                let pitch = nearest_chord_tone(chord, near, low, high);
                degree = degree_of(pitch - key);
            } else {
                let mut step = n.step;
                // After a leap, step back the other way.
                if prev_step.abs() >= 3 {
                    step = -prev_step.signum() * step.abs().clamp(1, 2);
                }
                let next = key + pitch_of(degree + step);
                if next < low || next > high {
                    step = -step;
                }
                degree += step;
                prev_step = step;
            }
            let mut pitch = key + pitch_of(degree);
            // On the strong beats (1 and 3), a chord tone.
            if n.at % 4 == 0 {
                pitch = nearest_chord_tone(chord, pitch, low, high);
                degree = degree_of(pitch - key);
            }
            pitches.push(pitch.clamp(low, high));
            self.last_pitch = pitches.last().copied();
        }
        // The phrase ends at home: the last note on the tonic or the third.
        if let (Some(last), Some(n)) = (pitches.last_mut(), eighths.last()) {
            let chord = chord_at(chords, n.at as f64 / 2.0);
            let home = [chord.root, chord.root + chord.quality.tones()[1]];
            *last = (0..=12)
                .flat_map(|d| [*last - d, *last + d])
                .find(|p| {
                    (low..=high).contains(p) && home.iter().any(|h| (h - p).rem_euclid(12) == 0)
                })
                .unwrap_or(*last);
        }
        // Every note off the chord must step to a chord tone within a beat; else it
        // becomes one. From the end, so each note's next is settled.
        for i in (0..pitches.len()).rev() {
            let at = eighths[i].at as f64 / 2.0;
            let chord = chord_at(chords, at);
            if chord.has(pitches[i]) {
                continue;
            }
            let resolves = eighths.get(i + 1).is_some_and(|next| {
                let next_at = next.at as f64 / 2.0;
                next_at - at <= 1.0
                    && (pitches[i + 1] - pitches[i]).abs() <= 2
                    && chord_at(chords, next_at).has(pitches[i + 1])
            });
            if !resolves {
                // A chord tone, but not the note before or after it again, if another
                // is near: a line, not a drone.
                let neighbours = [
                    i.checked_sub(1).map(|j| pitches[j]),
                    pitches.get(i + 1).copied(),
                ];
                pitches[i] = chord_tone_avoiding(chord, pitches[i], low, high, &neighbours);
            }
        }
        self.last_pitch = pitches.last().copied();
        eighths
            .iter()
            .zip(&pitches)
            .map(|(n, &pitch)| {
                let strong = n.at % 4 == 0;
                let vel = if strong { 0.85 } else { 0.68 } + self.rng.range_f64(-0.06, 0.06);
                let start = swung(n.at);
                Note {
                    part: Part::Melody,
                    start,
                    len: (swung(n.at + n.len) - start) * 0.92,
                    pitch,
                    vel: vel as f32,
                }
            })
            .collect()
    }

    /// The electric piano: close voicings led smoothly, as stabs on the off-beats (held
    /// in a breakdown).
    fn keys(&mut self, chords: &[ChordSpan], kind: Kind, notes: &mut Vec<Note>) {
        for c in chords {
            let voicing = self.voice(c);
            let beats = c.len.round() as u32;
            let hits: Vec<(f64, f64)> = if kind == Kind::Breakdown {
                vec![(0.0, c.len * 0.95)]
            } else {
                (0..beats).map(|b| (f64::from(b) + SWING, 0.3)).collect()
            };
            for (at, len) in hits {
                for (k, &pitch) in voicing.iter().enumerate() {
                    notes.push(Note {
                        part: Part::Keys,
                        // A slight roll, low to high.
                        start: c.start + at + k as f64 * 0.004,
                        len,
                        pitch,
                        vel: 0.55 + self.rng.range_f64(0.0, 0.1) as f32,
                    });
                }
            }
        }
    }

    /// The arpeggio: the chord's tones (with its ninth) running up and back in
    /// sixteenths, an octave above the keys.
    fn arp(&mut self, chords: &[ChordSpan], notes: &mut Vec<Note>) {
        let up_down = self.rng.chance(0.5);
        for c in chords {
            let [root, third, fifth, seventh] = c.quality.tones();
            let base = ARP_LOW + (c.root - ARP_LOW).rem_euclid(12);
            let mut run: Vec<i32> = [root, third, fifth, seventh, 12 + root, 12 + third]
                .iter()
                .map(|t| base + t)
                .collect();
            if up_down {
                let back: Vec<i32> = run[1..run.len() - 1].iter().rev().copied().collect();
                run.extend(back);
            }
            let steps = (c.len * 4.0).round() as usize;
            for k in 0..steps {
                notes.push(Note {
                    part: Part::Arp,
                    start: c.start + k as f64 * 0.25,
                    len: 0.2,
                    pitch: run[k % run.len()],
                    vel: if k % 4 == 0 { 0.8 } else { 0.6 },
                });
            }
        }
    }

    /// A close voicing of `c` near the last one: third, fifth, seventh and the
    /// tension (the root is the bass's), in one octave and a bit, inverted to move least.
    fn voice(&mut self, c: &ChordSpan) -> Vec<i32> {
        let [_, third, fifth, seventh] = c.quality.tones();
        let pcs = [third, fifth, seventh, c.quality.tension()].map(|t| (c.root + t).rem_euclid(12));
        let mut best: Option<(i32, Vec<i32>)> = None;
        for rot in 0..pcs.len() {
            for low in KEYS_LOW..KEYS_LOW + 12 {
                if low.rem_euclid(12) != pcs[rot] {
                    continue;
                }
                let mut v = Vec::with_capacity(4);
                let mut at = low;
                for k in 0..pcs.len() {
                    let pc = pcs[(rot + k) % pcs.len()];
                    while at.rem_euclid(12) != pc {
                        at += 1;
                    }
                    v.push(at);
                    at += 1;
                }
                let cost = if self.last_voicing.is_empty() {
                    (v[0] - KEYS_LOW - 6).abs()
                } else {
                    v.iter()
                        .zip(&self.last_voicing)
                        .map(|(a, b)| (a - b).abs())
                        .sum()
                };
                if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                    best = Some((cost, v));
                }
            }
        }
        let v = best.map(|(_, v)| v).unwrap_or_default();
        self.last_voicing.clone_from(&v);
        v
    }

    /// The bass in eighths: bouncing between the root and its octave, or driving on the
    /// root with the fifth, stepping into the next chord on the last eighth.
    fn bass(&mut self, chords: &[ChordSpan], notes: &mut Vec<Note>) {
        for (i, c) in chords.iter().enumerate() {
            let root = BASS_LOW + (c.root - BASS_LOW).rem_euclid(12);
            let next_root = chords
                .get(i + 1)
                .map(|n| BASS_LOW + (n.root - BASS_LOW).rem_euclid(12))
                .unwrap_or(root);
            let fifth = root + c.quality.tones()[2];
            let eighths = (c.len * 2.0).round() as usize;
            for k in 0..eighths {
                let last = k + 1 == eighths;
                let pitch = if last && next_root != root {
                    // A step into the next root, from above or below.
                    if next_root > root {
                        next_root - 1
                    } else {
                        next_root + 1
                    }
                } else if self.bounce {
                    if k % 2 == 1 { root + 12 } else { root }
                } else if k % 4 == 2 {
                    fifth
                } else {
                    root
                };
                notes.push(Note {
                    part: Part::Bass,
                    start: c.start + swung(k as u32),
                    len: 0.4,
                    pitch,
                    vel: if k % 2 == 0 { 0.9 } else { 0.7 },
                });
            }
        }
    }

    /// The kit: hi-hats on every eighth (sixteenths in a lift), the off-beats leaning;
    /// the kick on 1 and 3 and now and then the "and" of 2; the snare on 2 and 4, with
    /// a fill at the phrase's end. The first phrase and a breakdown keep to the hats.
    fn drums(&mut self, kind: Kind, first: bool, notes: &mut Vec<Note>) {
        let full = !first && kind != Kind::Breakdown;
        let sixteenths = kind == Kind::Lift;
        for bar in 0..BARS_PER_PHRASE {
            let at = (bar * BEATS_PER_BAR) as f64;
            let hats: Vec<f64> = if sixteenths {
                (0..16).map(|k| f64::from(k) * 0.25).collect()
            } else {
                (0..EIGHTHS_PER_BAR).map(swung).collect()
            };
            for (k, &h) in hats.iter().enumerate() {
                let accent = if sixteenths { k % 4 == 2 } else { k % 2 == 1 };
                notes.push(Note {
                    part: Part::Hat,
                    start: at + h,
                    len: 0.1,
                    pitch: 0,
                    vel: if accent { 0.8 } else { 0.5 } + self.rng.range_f64(-0.06, 0.06) as f32,
                });
            }
            if !full {
                continue;
            }
            let mut kicks = vec![0.0, 2.0];
            if self.rng.chance(0.4) {
                kicks.push(1.0 + SWING);
            }
            for k in kicks {
                notes.push(Note {
                    part: Part::Kick,
                    start: at + k,
                    len: 0.2,
                    pitch: 0,
                    vel: 0.9,
                });
            }
            let last = bar + 1 == BARS_PER_PHRASE;
            let snares: &[f64] = if last {
                &[1.0, 3.0, 3.5, 3.75]
            } else {
                &[1.0, 3.0]
            };
            for &sn in snares {
                notes.push(Note {
                    part: Part::Snare,
                    start: at + sn,
                    len: 0.1,
                    pitch: 0,
                    vel: if sn.fract() == 0.0 { 0.85 } else { 0.6 },
                });
            }
        }
    }
}

/// One borrowed chord: a bar of IV becomes IV then iv; or the closing ii–V becomes the
/// backdoor iv–♭VII; or ♭VI comes before the closing ii–V.
fn borrow(bars: &mut [Vec<Sym>], rng: &mut Rng) {
    let closing_ii_v = bars.iter().rposition(|b| b.as_slice() == [II, V]);
    match (rng.below(3), closing_ii_v) {
        (1, Some(i)) => bars[i] = vec![IV_MIN, FLAT_VII],
        (2, Some(i)) if i > 0 && bars[i - 1].len() == 1 && bars[i - 1][0] != I => {
            bars[i - 1] = vec![bars[i - 1][0], FLAT_VI];
        }
        _ => {
            if let Some(b) = bars.iter_mut().find(|b| b.as_slice() == [IV]) {
                *b = vec![IV, IV_MIN];
            }
        }
    }
}

/// The keys' lowest note (E3): close voicings sit from here up an octave and a half.
const KEYS_LOW: i32 = 52;
/// The bass's roots sit from E2 up an octave (its octave notes reach E4).
const BASS_LOW: i32 = 40;
/// The arpeggio's roots sit from C5 up an octave, above the keys and around the melody.
const ARP_LOW: i32 = 60;

/// A new motif: two bars, a busier one and a longer one, with its steps.
fn make_motif(rng: &mut Rng) -> Vec<MotifNote> {
    let mut notes = Vec::with_capacity(10);
    for (bar, cells) in [CELLS, LONG_CELLS].into_iter().enumerate() {
        for &(at, len) in rng.pick(cells).iter() {
            notes.push(MotifNote {
                at: at + bar as u32 * EIGHTHS_PER_BAR,
                len,
                step: rng.weighted(STEPS),
            });
        }
    }
    notes
}

/// The motif with one small change: a note moved a step, a note shifted an eighth, or
/// the second bar's rhythm swapped.
fn vary(motif: &[MotifNote], rng: &mut Rng) -> Vec<MotifNote> {
    let mut v = motif.to_vec();
    match rng.below(3) {
        0 => {
            let i = rng.below(v.len() as u32) as usize;
            v[i].step += if rng.chance(0.5) { 1 } else { -1 };
        }
        1 => {
            let i = rng.below(v.len() as u32) as usize;
            let room_before = if i == 0 {
                v[i].at
            } else {
                v[i].at - (v[i - 1].at + 1)
            };
            if v[i].len > 1 && v.get(i + 1).is_none_or(|n| n.at > v[i].at + 1) {
                v[i].at += 1;
                v[i].len -= 1;
            } else if room_before > 0 {
                v[i].at -= 1;
                v[i].len += 1;
            }
        }
        _ => {
            v.retain(|n| n.at < EIGHTHS_PER_BAR);
            for &(at, len) in rng.pick(LONG_CELLS).iter() {
                v.push(MotifNote {
                    at: at + EIGHTHS_PER_BAR,
                    len,
                    step: rng.weighted(STEPS),
                });
            }
        }
    }
    v
}

/// The answer: the motif's first bar, then a cadence that settles.
fn answer(motif: &[MotifNote], rng: &mut Rng) -> Vec<MotifNote> {
    let mut v: Vec<MotifNote> = motif
        .iter()
        .filter(|n| n.at < EIGHTHS_PER_BAR)
        .copied()
        .collect();
    for &(at, len) in rng.pick(CADENCE_CELLS).iter() {
        v.push(MotifNote {
            at: at + EIGHTHS_PER_BAR,
            len,
            step: -1,
        });
    }
    v
}

/// The beat an eighth falls on, swung.
fn swung(eighth: u32) -> f64 {
    let beat = f64::from(eighth / 2);
    if eighth % 2 == 1 { beat + SWING } else { beat }
}

fn chord_at(chords: &[ChordSpan], beat: f64) -> &ChordSpan {
    chords
        .iter()
        .rev()
        .find(|c| beat >= c.start - 1e-9)
        .unwrap_or(&chords[0])
}

/// The chord tone nearest `pitch` within `low..=high` (ties go up).
fn nearest_chord_tone(chord: &ChordSpan, pitch: i32, low: i32, high: i32) -> i32 {
    (0..=12)
        .flat_map(|d| [pitch + d, pitch - d])
        .find(|&p| (low..=high).contains(&p) && chord.has(p))
        .unwrap_or(pitch)
}

/// The chord tone nearest `pitch` within `low..=high` that isn't one of `avoid`, within
/// a fourth; else the nearest.
fn chord_tone_avoiding(
    chord: &ChordSpan,
    pitch: i32,
    low: i32,
    high: i32,
    avoid: &[Option<i32>],
) -> i32 {
    (0..=5)
        .flat_map(|d| [pitch - d, pitch + d])
        .find(|&p| (low..=high).contains(&p) && chord.has(p) && !avoid.contains(&Some(p)))
        .unwrap_or_else(|| nearest_chord_tone(chord, pitch, low, high))
}

/// Semitones over the tonic of scale degree `d` (0 the tonic, 7 an octave up).
fn pitch_of(d: i32) -> i32 {
    12 * d.div_euclid(7) + SCALE[d.rem_euclid(7) as usize]
}

/// The scale degree at or just under `semis` over the tonic.
fn degree_of(semis: i32) -> i32 {
    let octave = semis.div_euclid(12);
    let within = semis.rem_euclid(12);
    let idx = SCALE.iter().rposition(|&s| s <= within).unwrap_or(0) as i32;
    octave * 7 + idx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phrases(seed: u64, n: usize) -> Vec<Phrase> {
        let mut c = Composer::new(Rng::new(seed));
        (0..n).map(|_| c.next_phrase()).collect()
    }

    #[test]
    fn phrases_are_eight_bars_and_notes_start_inside_them() {
        for seed in 0..20 {
            for p in phrases(seed, 12) {
                assert_eq!(p.bars, 8);
                let covered: f64 = p.chords.iter().map(|c| c.len).sum();
                assert!(
                    (covered - p.beats()).abs() < 1e-9,
                    "chords cover the phrase"
                );
                assert!(
                    p.notes
                        .iter()
                        .all(|n| n.start >= 0.0 && n.start < p.beats())
                );
            }
        }
    }

    #[test]
    fn melody_notes_are_chord_tones_or_step_to_one_within_a_beat() {
        for seed in 0..40 {
            for p in phrases(seed, 12) {
                let melody: Vec<&Note> =
                    p.notes.iter().filter(|n| n.part == Part::Melody).collect();
                assert!(!melody.is_empty());
                for (i, n) in melody.iter().enumerate() {
                    // Straight time for the chord: humanizing nudges a note by a hair.
                    let at = n.start + HUMANIZE_BEATS;
                    let chord = p
                        .chord_at(at.min(p.beats() - 1e-6))
                        .expect("a chord sounds");
                    if chord.has(n.pitch) {
                        continue;
                    }
                    let next = melody.get(i + 1).expect("a note off the chord isn't last");
                    let next_chord = p.chord_at(next.start + HUMANIZE_BEATS).expect("a chord");
                    assert!(
                        next.start - n.start <= 1.0 + 2.0 * HUMANIZE_BEATS
                            && (next.pitch - n.pitch).abs() <= 2
                            && next_chord.has(next.pitch),
                        "seed {seed}: {n:?} doesn't resolve to {next:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn melody_stays_within_an_octave_and_a_half() {
        for seed in 0..20 {
            for p in phrases(seed, 12) {
                let (lo, hi) = p
                    .notes
                    .iter()
                    .filter(|n| n.part == Part::Melody)
                    .fold((i32::MAX, i32::MIN), |(lo, hi), n| {
                        (lo.min(n.pitch), hi.max(n.pitch))
                    });
                assert!(hi - lo <= MELODY_SPAN, "seed {seed}: {lo}..{hi}");
            }
        }
    }

    #[test]
    fn turns_come_every_four_to_eight_phrases_and_return_home() {
        let kinds: Vec<Kind> = phrases(7, 60).iter().map(|p| p.kind).collect();
        let turns: Vec<usize> = kinds
            .iter()
            .enumerate()
            .filter(|(_, k)| **k != Kind::Main)
            .map(|(i, _)| i)
            .collect();
        assert!(turns.len() >= 6, "{kinds:?}");
        for w in turns.windows(2) {
            let between = (w[1] - w[0] - 1) as u32;
            assert!(PHRASES_BETWEEN_TURNS.contains(&between), "{kinds:?}");
        }
    }

    #[test]
    fn tempo_is_in_range_and_pieces_differ() {
        let a = phrases(1, 2);
        let b = phrases(2, 2);
        assert!(TEMPO_BPM.contains(&a[0].bpm));
        assert_ne!(
            a[0].notes.iter().map(|n| n.pitch).collect::<Vec<_>>(),
            b[0].notes.iter().map(|n| n.pitch).collect::<Vec<_>>()
        );
    }

    #[test]
    fn degrees_and_pitches_agree() {
        for d in -10..20 {
            assert_eq!(degree_of(pitch_of(d)), d);
        }
    }
}
