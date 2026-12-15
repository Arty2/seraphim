//! The composer: a phrase at a time, from a seed, as notes in beats.
//!
//! A piece is a run of 8-bar phrases in one tempo: the uplifting
//! music played as people walk into an event, before the lights go down. A short motif
//! is stated, repeated with a small change, stated again over new chords and answered
//! by a cadence; it carries on from phrase to phrase, varied. Every few phrases comes a
//! turn: a bridge (new chords, a motif of its own), a breakdown (drums and bass out,
//! building back in) or a lift up a fourth, and then the home key again. The harmony is
//! pop's: four-chord loops (I–V–vi–IV, vi–IV–I–V, IV–V–iii–vi and kin) with added
//! ninths and sevenths, now and then a borrowed iv or the ♭VI–♭VII rise into I. Under
//! the melody: the chords on a pad pumping with the kick (an organ, or a voice organ
//! singing them as syllables) or pushed piano stabs, a synth pluck arpeggio running
//! through them, a bass pulsing in eighths or octaves, and a kit (kick on every beat or
//! a pop beat, a clap on 2 and 4, off-beat hats). The first phrase builds in. Who
//! plays, and how much, is picked per piece ([`Ensemble`]).
//!
//! That is the pop style; the seed picks one of four ([`Style`]). The jazz styles keep
//! the form and the melody's rules but swing, play jazz's chords (turnarounds and
//! ii–V's, or minor ones around vi) in rootless voicings, comp in the Charleston, walk
//! the bass on an upright and keep time on a ride: lounge lightly, at pop's pace;
//! electro swing hard, over a four-on-the-floor kick with horn stabs; noir slowly, in
//! a minor key, with brushes.
//!
//! The rules' numbers are the constants at the top of this file.

use std::ops::RangeInclusive;

use super::Rng;
use super::voices::Bell;

// ── Style ───────────────────────────────────────────────────────────────────────────

/// The music's style: what the band plays and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Bright, straight-time pop: the walk-in music as it was.
    Pop,
    /// Pop's lift with a jazz lean: a light swing, jazz chords on a Rhodes or vibes,
    /// a walking bass and a ride cymbal.
    Lounge,
    /// Electro swing: a full swing over a four-on-the-floor kick, a walking upright,
    /// horn stabs and a muted trumpet.
    Swing,
    /// Late-night noir jazz: slow, minor, brushes and a ride, a Rhodes and an upright,
    /// a muted trumpet in a big dark room.
    Noir,
}

/// Mixed into a seed to pick its style: any fixed odd number keeps the style apart
/// from the piece's own numbers.
const STYLE_SALT: u64 = 0x5EED_57C1_E000_0001;

/// A style's rules.
#[derive(Debug)]
struct Spec {
    tempo: RangeInclusive<f64>,
    swing: RangeInclusive<f64>,
    chromatic: f64,
    loops: &'static [[Bar; 4]],
    bridges: &'static [[Bar; 8]],
    /// Rootless jazz voicings (third, seventh, ninth, thirteenth) over pop's.
    jazz: bool,
    comps: &'static [(Comp, u32)],
    kits: &'static [(Kit, u32)],
    /// What plays the melody, with weights (pop keeps its own pick: see
    /// [`Style::pick_lead`]).
    leads: &'static [(Bell, u32)],
    /// How often a phrase's bass walks (else it pulses, or plays two to the bar).
    walk: f64,
    pluck_in_piece: f64,
    whistle_in_piece: f64,
}

impl Style {
    /// Every style.
    pub const ALL: [Style; 4] = [Style::Pop, Style::Lounge, Style::Swing, Style::Noir];

    /// The style a seed plays in: each as likely. From its own generator (the seed
    /// mixed with [`STYLE_SALT`]), so the piece's own random numbers are left as they
    /// are.
    pub fn of_seed(seed: u64) -> Style {
        let mut rng = Rng::new(seed ^ STYLE_SALT);
        Style::ALL[rng.below(Style::ALL.len() as u32) as usize]
    }

    fn spec(self) -> &'static Spec {
        match self {
            Style::Pop => &POP,
            Style::Lounge => &LOUNGE,
            Style::Swing => &SWING_SPEC,
            Style::Noir => &NOIR,
        }
    }

    /// What plays the melody, picked for a piece.
    pub fn pick_lead(self, rng: &mut Rng) -> Bell {
        if self == Style::Pop {
            // As the pop style always has.
            return match rng.below(3) {
                0 => Bell::Marimba,
                1 => Bell::Vibes,
                _ => Bell::Flute,
            };
        }
        rng.weighted(self.spec().leads)
    }
}

static POP: Spec = Spec {
    tempo: TEMPO_BPM,
    swing: SWING,
    chromatic: CHROMATIC_CHANCE,
    loops: LOOPS,
    bridges: BRIDGE,
    jazz: false,
    comps: COMPS,
    kits: KITS,
    leads: &[(Bell::Marimba, 1), (Bell::Vibes, 1), (Bell::Flute, 1)],
    walk: 0.0,
    pluck_in_piece: PLUCK_IN_PIECE,
    whistle_in_piece: WHISTLE_IN_PIECE,
};

static LOUNGE: Spec = Spec {
    tempo: 108.0..=118.0,
    swing: 0.56..=0.6,
    chromatic: 0.18,
    loops: JAZZ_LOOPS,
    bridges: JAZZ_BRIDGE,
    jazz: true,
    comps: &[(Comp::Rhodes, 7), (Comp::Organ, 2)],
    kits: &[(Kit::Ride, 1)],
    leads: &[(Bell::Vibes, 4), (Bell::Flute, 2), (Bell::Trumpet, 2)],
    walk: 0.75,
    pluck_in_piece: 0.0,
    whistle_in_piece: 0.0,
};

static SWING_SPEC: Spec = Spec {
    tempo: 118.0..=126.0,
    swing: 0.62..=0.65,
    chromatic: 0.22,
    loops: SWING_LOOPS,
    bridges: JAZZ_BRIDGE,
    jazz: true,
    comps: &[(Comp::Horns, 5), (Comp::Rhodes, 4)],
    kits: &[(Kit::Swing, 1)],
    leads: &[(Bell::Trumpet, 5), (Bell::Vibes, 2)],
    walk: 0.85,
    pluck_in_piece: 0.0,
    whistle_in_piece: 0.0,
};

static NOIR: Spec = Spec {
    tempo: 84.0..=94.0,
    swing: 0.62..=0.66,
    chromatic: 0.2,
    loops: NOIR_LOOPS,
    bridges: NOIR_BRIDGE,
    jazz: true,
    comps: &[(Comp::Rhodes, 1)],
    kits: &[(Kit::Brushes, 1)],
    leads: &[(Bell::Trumpet, 3), (Bell::Vibes, 2)],
    walk: 0.45,
    pluck_in_piece: 0.0,
    whistle_in_piece: 0.0,
};

// ── Form ────────────────────────────────────────────────────────────────────────────

/// The tempos a piece can have, BPM: a few classic ones a band counts off, well apart,
/// not any number. Each style picks among those inside its range: pop and swing 120 or
/// 124, lounge 110, noir 90.
pub const COMMON_BPM: [f64; 5] = [90.0, 100.0, 110.0, 120.0, 124.0];

/// One of [`COMMON_BPM`] inside `range` (its middle, rounded, if none is).
fn pick_tempo(rng: &mut Rng, range: &RangeInclusive<f64>) -> f64 {
    let inside: Vec<f64> = COMMON_BPM
        .into_iter()
        .filter(|b| range.contains(b))
        .collect();
    if inside.is_empty() {
        return ((range.start() + range.end()) / 2.0).round();
    }
    *rng.pick(&inside)
}

/// The tempo's range, BPM: a walking pace with a lift in it. Each piece picks one.
pub const TEMPO_BPM: RangeInclusive<f64> = 112.0..=124.0;
/// Where an off-beat eighth falls, as a share of the beat: 0.5 is straight, 0.667 a full
/// triplet swing. Straight, with at most a hair of push: a swing turns it into a jingle.
pub const SWING: RangeInclusive<f64> = 0.5..=0.52;
/// How often a note on an off-beat, just before a chord tone on the beat, becomes a
/// half step under it: a rare chromatic approach (more would sound jazzy).
pub const CHROMATIC_CHANCE: f64 = 0.08;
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
    /// A major triad with the ninth: pop's open, bright major.
    Add9,
    Maj7,
    Min7,
    Dom7,
    HalfDim,
}

impl Quality {
    /// Its chord tones, semitones over the root: the triad and the seventh.
    pub const fn tones(self) -> [i32; 4] {
        match self {
            Quality::Add9 => [0, 4, 7, 14],
            Quality::Maj7 => [0, 4, 7, 11],
            Quality::Min7 => [0, 3, 7, 10],
            Quality::Dom7 => [0, 4, 7, 10],
            Quality::HalfDim => [0, 3, 6, 10],
        }
    }

    /// The tension added when voiced: the ninth (a half-diminished chord's eleventh,
    /// as its ninth clashes; an add9 chord, which has its ninth, the root on top).
    const fn tension(self) -> i32 {
        match self {
            Quality::HalfDim => 17,
            Quality::Add9 => 12,
            _ => 14,
        }
    }
}

/// A chord in the key: its root in semitones over the tonic, and its shape.
type Sym = (i32, Quality);

const I: Sym = (0, Quality::Add9);
const II: Sym = (2, Quality::Min7);
const III: Sym = (4, Quality::Min7);
const IV: Sym = (5, Quality::Maj7);
/// V as pop has it, open (add9); the dominant seventh only to lead back from a bridge.
const V: Sym = (7, Quality::Add9);
const V7: Sym = (7, Quality::Dom7);
const VI: Sym = (9, Quality::Min7);
/// Borrowed from the minor: iv, and ♭VI–♭VII (the rise into I).
const IV_MIN: Sym = (5, Quality::Min7);
const FLAT_VII: Sym = (10, Quality::Add9);
const FLAT_VI: Sym = (8, Quality::Maj7);

/// Jazz's: the tonic as a major seventh, the secondary dominants, the backdoor ♭VII7.
const IMAJ: Sym = (0, Quality::Maj7);
const II7: Sym = (2, Quality::Dom7);
const III7: Sym = (4, Quality::Dom7);
const VI7: Sym = (9, Quality::Dom7);
const VII_HALF: Sym = (11, Quality::HalfDim);
const FLAT_VII7: Sym = (10, Quality::Dom7);

/// A bar's chords: one, or two of two beats each.
type Bar = &'static [Sym];

/// Four-bar loops, a chord a bar: the phrase plays one, then it or another.
const LOOPS: &[[Bar; 4]] = &[
    [&[I], &[V], &[VI], &[IV]],
    [&[VI], &[IV], &[I], &[V]],
    [&[I], &[VI], &[IV], &[V]],
    [&[IV], &[I], &[V], &[VI]],
    [&[I], &[IV], &[VI], &[V]],
    // The "royal road": rising, hopeful.
    [&[IV], &[V], &[III], &[VI]],
    [&[VI], &[V], &[IV], &[V]],
];
/// The jazz styles' loops: turnarounds and ii–V's.
const JAZZ_LOOPS: &[[Bar; 4]] = &[
    [&[IMAJ], &[VI7], &[II], &[V7]],
    [&[IMAJ, VI], &[II, V7], &[IMAJ, VI], &[II, V7]],
    [&[II], &[V7], &[IMAJ], &[IMAJ, VI7]],
    [&[IV], &[IV_MIN, FLAT_VII7], &[IMAJ], &[II, V7]],
    [&[III], &[VI7], &[II], &[V7]],
    [&[IMAJ], &[IV], &[III, VI7], &[II, V7]],
];
/// Electro swing's: the jazz loops, and minor gypsy-jazz ones around vi (i–iv–V7).
const SWING_LOOPS: &[[Bar; 4]] = &[
    [&[VI], &[VI], &[II], &[III7]],
    [&[VI], &[II], &[VII_HALF, III7], &[VI]],
    [&[IMAJ], &[VI7], &[II], &[V7]],
    [&[II], &[V7], &[IMAJ], &[IMAJ, VI7]],
    [&[VI], &[IV], &[VII_HALF], &[III7]],
];
/// Noir's: minor, around vi, slow and dark.
const NOIR_LOOPS: &[[Bar; 4]] = &[
    [&[VI], &[VI], &[II], &[III7]],
    [&[VI], &[IV], &[VII_HALF], &[III7]],
    [&[VI], &[II], &[IV], &[III7]],
    [&[IV], &[III7], &[VI], &[VI]],
    [&[VI], &[FLAT_VII7], &[IV], &[III7]],
];
const JAZZ_BRIDGE: &[[Bar; 8]] = &[
    [&[IV], &[IV], &[III], &[VI7], &[II], &[II], &[II7], &[V7]],
    [&[III], &[VI7], &[II], &[V7], &[IMAJ], &[IV], &[II], &[V7]],
];
const NOIR_BRIDGE: &[[Bar; 8]] = &[
    [
        &[IV],
        &[IV],
        &[II],
        &[II],
        &[VI],
        &[VI],
        &[VII_HALF],
        &[III7],
    ],
    [
        &[II],
        &[III7],
        &[VI],
        &[VI7],
        &[II],
        &[FLAT_VII7],
        &[VII_HALF],
        &[III7],
    ],
];

/// How often the phrase's second half is another loop (else the first again).
const NEW_LOOP_CHANCE: f64 = 0.35;
/// A bridge's eight bars: away from I, back through V.
const BRIDGE: &[[Bar; 8]] = &[
    [&[IV], &[V], &[III], &[VI], &[IV], &[V], &[I], &[V7]],
    [&[VI], &[VI], &[IV], &[IV], &[I], &[I], &[II], &[V7]],
    [
        &[IV],
        &[IV_MIN],
        &[I],
        &[VI],
        &[II],
        &[IV],
        &[FLAT_VI],
        &[FLAT_VII],
    ],
];
/// How often a phrase borrows a chord: IV followed by iv, or ♭VI–♭VII in place of the
/// last bar's V (the rise into I).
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

// ── The band, per piece ─────────────────────────────────────────────────────────────

/// How likely a piece is to have the pluck arpeggio at all, and then how often a phrase
/// has it (always in a lift; never in the first phrase's first half).
pub const PLUCK_IN_PIECE: f64 = 0.85;
pub const PLUCK_CHANCE: RangeInclusive<f64> = 0.6..=0.95;
/// How likely a piece is to double its melody on the whistle at all, and then how often
/// a phrase does (always in a lift).
pub const WHISTLE_IN_PIECE: f64 = 0.5;
pub const DOUBLING_CHANCE: RangeInclusive<f64> = 0.2..=0.45;
/// How often the bass plays octaves (else it pulses on the root): each piece leans one
/// way or the other.
pub const OCTAVES_CHANCE: RangeInclusive<f64> = 0.15..=0.8;
/// What plays the chords, with their weights: piano stabs alone, the organ's pad alone,
/// the stabs over the pad, or the voice organ (sung syllables).
const COMPS: &[(Comp, u32)] = &[
    (Comp::Piano, 4),
    (Comp::Organ, 3),
    (Comp::Both, 3),
    (Comp::Voice, 3),
];
/// The kit, with its weights: the kick on every beat, or a pop beat.
const KITS: &[(Kit, u32)] = &[(Kit::Four, 6), (Kit::Pop, 4)];

/// What plays the chords.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comp {
    /// Piano stabs, pushed (on 1, the "and" of 2, and 4).
    Piano,
    /// The organ holding each chord, a pad pumping with the kick.
    Organ,
    /// The piano's stabs over the organ's pad.
    Both,
    /// The voice organ: each chord sung as babbled syllables ("doo", "wah"), a
    /// vocoder-like choir of formants, pushed like the stabs.
    Voice,
    /// A Rhodes with its tremolo: Charleston stabs, or held chords in a slow piece.
    Rhodes,
    /// A horn section's stabs, pushed (electro swing).
    Horns,
}

/// The kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kit {
    /// The kick on every beat (four on the floor).
    Four,
    /// The kick on 1, the "and" of 2, and 3.
    Pop,
    /// A ride's swing pattern over the kick on every beat, a clap on 2 and 4.
    Swing,
    /// A ride's swing pattern, a soft kick, a hat's chick on 2 and 4.
    Ride,
    /// Brushes sweeping the snare, slapping it on 2 and 4, a ride, a feathered kick.
    Brushes,
}

/// Who's in the band for one piece, and how they play: so two pieces differ in sound,
/// not only in tune.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ensemble {
    pub comp: Comp,
    pub kit: Kit,
    /// How often a phrase has the pluck arpeggio (0: never in this piece).
    pub pluck: f64,
    /// How often a phrase doubles the melody on the whistle (0: never in this piece).
    pub whistle: f64,
    /// How often a phrase's bass plays octaves.
    pub octaves: f64,
    /// Where an off-beat eighth falls (see [`SWING`]).
    pub swing: f64,
    pub style: Style,
}

impl Ensemble {
    /// A band for a piece, at random.
    fn pick(rng: &mut Rng, style: Style) -> Self {
        let spec = style.spec();
        let mut chance_or_never = |in_piece: f64, range: &RangeInclusive<f64>| {
            if rng.chance(in_piece) {
                rng.range_f64(*range.start(), *range.end())
            } else {
                0.0
            }
        };
        let pluck = chance_or_never(spec.pluck_in_piece, &PLUCK_CHANCE);
        let whistle = chance_or_never(spec.whistle_in_piece, &DOUBLING_CHANCE);
        Self {
            comp: rng.weighted(spec.comps),
            kit: rng.weighted(spec.kits),
            pluck,
            whistle,
            octaves: rng.range_f64(*OCTAVES_CHANCE.start(), *OCTAVES_CHANCE.end()),
            swing: rng.range_f64(*spec.swing.start(), *spec.swing.end()),
            style,
        }
    }
}

// ── Parts ───────────────────────────────────────────────────────────────────────────

/// Who plays a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The melody: FM bells (marimba or vibraphone) or a soft flute-like whistle.
    Melody,
    /// The melody's double an octave up, a soft sine.
    Whistle,
    /// Pushed chord stabs, a bright FM piano.
    Keys,
    /// Chords held on a drawbar organ: the pad.
    Organ,
    /// Chords sung by the voice organ (formants over a saw).
    Voice,
    /// The chord's notes running in eighths, a soft synth pluck.
    Pluck,
    /// Bass, a filtered saw rounded with a sine.
    Bass,
    /// The kick drum.
    Kick,
    /// A clap on 2 and 4.
    Clap,
    /// Closed hi-hats on the off-beats.
    Hat,
    /// A horn section's stab (a brassy saw that opens as it's blown).
    Brass,
    /// A ride cymbal.
    Ride,
    /// A brush on the snare: a slap (pitch 0) or a sweep (pitch 1).
    Brush,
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
    /// Whether the bass plays octaves (else it pulses on the root).
    octaves: bool,
    /// Whether the bass walks this phrase.
    walk: bool,
    band: Ensemble,
}

impl Composer {
    /// A new piece from `rng`, in `style`.
    pub fn new(mut rng: Rng, style: Style) -> Self {
        let band = Ensemble::pick(&mut rng, style);
        let spec = style.spec();
        let bpm = pick_tempo(&mut rng, &spec.tempo);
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
            octaves: false,
            walk: false,
            band,
        }
    }

    /// Who's in the band.
    pub fn ensemble(&self) -> Ensemble {
        self.band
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
        self.octaves = self.rng.chance(self.band.octaves);
        self.walk = self.rng.chance(self.band.style.spec().walk);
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
        let doubled = (kind == Kind::Lift && self.band.whistle > 0.0)
            || (!first && self.rng.chance(self.band.whistle));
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
        if self.band.pluck > 0.0
            && (kind == Kind::Lift || first || self.rng.chance(self.band.pluck))
        {
            // In the first phrase it comes in halfway, as the piece builds.
            let from = if first {
                (BARS_PER_PHRASE * BEATS_PER_BAR / 2) as f64
            } else {
                0.0
            };
            self.arp(&chords, kind, from, &mut notes);
        }
        if kind != Kind::Breakdown {
            if self.band.style == Style::Pop {
                self.bass(&chords, first, &mut notes);
            } else {
                self.upright(&chords, first, &mut notes);
            }
        }
        if matches!(self.band.kit, Kit::Four | Kit::Pop) {
            self.drums(kind, first, &mut notes);
        } else {
            self.jazz_drums(kind, first, &mut notes);
        }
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

    /// The phrase's chords: a loop played twice (or two loops), or a bridge; maybe one
    /// borrowed.
    fn chords(&mut self, kind: Kind, key: i32) -> Vec<ChordSpan> {
        let spec = self.band.style.spec();
        let mut bars: Vec<Vec<Sym>> = if kind == Kind::Bridge {
            self.rng
                .pick(spec.bridges)
                .iter()
                .map(|b| b.to_vec())
                .collect()
        } else {
            let first = self.rng.pick(spec.loops);
            let second = if self.rng.chance(NEW_LOOP_CHANCE) {
                self.rng.pick(spec.loops)
            } else {
                first
            };
            first
                .iter()
                .chain(second.iter())
                .map(|b| b.to_vec())
                .collect()
        };
        if !spec.jazz && kind != Kind::Bridge && self.rng.chance(BORROW_CHANCE) {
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
        // Now and then an off-beat note just before a chord tone on the beat becomes a
        // half step under it, where the note before it doesn't hang on it.
        for i in 0..pitches.len().saturating_sub(1) {
            let (n, next) = (eighths[i], eighths[i + 1]);
            let before_ok =
                i == 0 || chord_at(chords, f64::from(eighths[i - 1].at) / 2.0).has(pitches[i - 1]);
            if n.at % 2 == 1
                && next.at == n.at + 1
                && next.at % 4 == 0
                && before_ok
                && pitches[i + 1] > low
                && self.rng.chance(self.band.style.spec().chromatic)
            {
                pitches[i] = pitches[i + 1] - 1;
            }
        }
        self.last_pitch = pitches.last().copied();
        eighths
            .iter()
            .zip(&pitches)
            .map(|(n, &pitch)| {
                let strong = n.at % 4 == 0;
                let vel = match (self.band.style, strong) {
                    (Style::Pop, true) => 0.85,
                    (Style::Pop, false) => 0.68,
                    // Jazz leans on the off-beats.
                    (_, true) => 0.74,
                    (_, false) => {
                        if n.at % 2 == 1 {
                            0.82
                        } else {
                            0.7
                        }
                    }
                } + self.rng.range_f64(-0.06, 0.06);
                let start = swung(n.at, self.band.swing);
                Note {
                    part: Part::Melody,
                    start,
                    len: (swung(n.at + n.len, self.band.swing) - start) * 0.92,
                    pitch,
                    vel: vel as f32,
                }
            })
            .collect()
    }

    /// The chords: close voicings led smoothly. Piano stabs (or the voice organ's
    /// syllables) pushed: on 1, the "and" of 2 and on 4, or on every off-beat now and
    /// then; the organ's pad holds each chord. In a breakdown everything holds.
    fn keys(&mut self, chords: &[ChordSpan], kind: Kind, notes: &mut Vec<Note>) {
        let swing = self.band.swing;
        let (part, short) = match self.band.comp {
            Comp::Organ => (Part::Organ, 0.0),
            Comp::Voice => (Part::Voice, VOICE_STAB_BEATS),
            Comp::Piano | Comp::Both | Comp::Rhodes => (Part::Keys, PIANO_STAB_BEATS),
            Comp::Horns => (Part::Brass, HORN_STAB_BEATS),
        };
        let jazz = self.band.style != Style::Pop;
        // A slow piece's Rhodes holds its chords, as the organ does.
        let held = self.band.comp == Comp::Rhodes && self.band.style == Style::Noir;
        let pad = matches!(self.band.comp, Comp::Organ | Comp::Both);
        let offbeats = !jazz && self.rng.chance(0.3);
        for c in chords {
            let voicing = self.voice(c, jazz);
            let beats = c.len.round() as u32;
            if pad {
                // The pad holds the chord, a little short of its end.
                for &pitch in &voicing {
                    notes.push(Note {
                        part: Part::Organ,
                        start: c.start,
                        len: c.len - 0.1,
                        pitch,
                        vel: ORGAN_HELD_VEL,
                    });
                }
            }
            if part == Part::Organ {
                continue;
            }
            let hits: Vec<(f64, f64)> = if kind == Kind::Breakdown || held {
                vec![(0.0, c.len * 0.95)]
            } else if jazz {
                // The Charleston (1, the "and" of 2), now and then pushed to the "and"
                // of 4 before; a two-beat chord gets its first beat.
                if beats == 4 {
                    match self.rng.below(3) {
                        0 => vec![(0.0, short), (1.0 + swing, short)],
                        1 => vec![(0.0, short * 2.0), (2.0 + swing, short)],
                        _ => vec![(1.0 + swing, short), (3.0 + swing, short * 1.5)],
                    }
                } else {
                    vec![(0.0, short)]
                }
            } else if offbeats {
                (0..beats).map(|b| (f64::from(b) + swing, short)).collect()
            } else if beats == 4 {
                // Pushed: 1, the "and" of 2, 4 (three, three and two eighths).
                vec![(0.0, short * 2.0), (1.0 + swing, short * 2.0), (3.0, short)]
            } else {
                vec![(0.0, short), (1.0, short)]
            };
            // Horns play their stabs an octave over the keys.
            let up = if part == Part::Brass { 12 } else { 0 };
            for (at, len) in hits {
                for (k, &pitch) in voicing.iter().enumerate() {
                    notes.push(Note {
                        part,
                        // A slight roll, low to high.
                        start: c.start + at + k as f64 * 0.004,
                        len,
                        pitch: pitch + up,
                        vel: if held { 0.4 } else { 0.55 } + self.rng.range_f64(0.0, 0.1) as f32,
                    });
                }
            }
        }
    }

    /// The pluck: the chord's tones (and its ninth) running in eighths (sixteenths in a
    /// lift) over the whole chord, up, or up and back down, from `from` (beats).
    fn arp(&mut self, chords: &[ChordSpan], kind: Kind, from: f64, notes: &mut Vec<Note>) {
        let per_beat = if kind == Kind::Lift { 4 } else { 2 };
        let up_down = self.rng.chance(0.5);
        for c in chords.iter().filter(|c| c.start >= from) {
            let [root, third, fifth, seventh] = c.quality.tones();
            let base = ARP_LOW + (c.root - ARP_LOW).rem_euclid(12);
            let run = [root, fifth, third + 12, seventh % 12 + 12, root + 24].map(|t| base + t);
            let mut order: Vec<i32> = run.to_vec();
            if up_down {
                order.extend(run[1..run.len() - 1].iter().rev());
            }
            let steps = (c.len * f64::from(per_beat)).round() as usize;
            for k in 0..steps {
                let at = k as f64 / f64::from(per_beat);
                notes.push(Note {
                    part: Part::Pluck,
                    start: c.start + at,
                    len: 0.6 / f64::from(per_beat),
                    pitch: order[k % order.len()],
                    vel: if k % per_beat as usize == 0 { 0.8 } else { 0.6 },
                });
            }
        }
    }

    /// A close voicing of `c` near the last one: third, fifth, seventh and the
    /// tension (the root is the bass's), in one octave and a bit, inverted to move least.
    fn voice(&mut self, c: &ChordSpan, jazz: bool) -> Vec<i32> {
        let [_, third, fifth, seventh] = c.quality.tones();
        let tones = if jazz {
            // Rootless, as a jazz pianist voices them: the dominant with its 13th, the
            // half-diminished with its 11th, the rest with their fifth.
            match c.quality {
                Quality::Dom7 => [third, seventh, 14, 21],
                Quality::HalfDim => [third, fifth, seventh, 17],
                _ => [third, fifth, seventh, 14],
            }
        } else {
            [third, fifth, seventh, c.quality.tension()]
        };
        let pcs = tones.map(|t| (c.root + t).rem_euclid(12));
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

    /// The bass: pulsing eighths on the root (the last one now and then a step into
    /// the next chord), or the root and its octave bouncing. In the first phrase it
    /// comes in halfway.
    fn bass(&mut self, chords: &[ChordSpan], first: bool, notes: &mut Vec<Note>) {
        let swing = self.band.swing;
        let from = if first {
            (BARS_PER_PHRASE * BEATS_PER_BAR / 2) as f64
        } else {
            0.0
        };
        for (i, c) in chords.iter().enumerate().filter(|(_, c)| c.start >= from) {
            let root = BASS_LOW + (c.root - BASS_LOW).rem_euclid(12);
            let next_root = chords
                .get(i + 1)
                .map(|n| BASS_LOW + (n.root - BASS_LOW).rem_euclid(12));
            let eighths = (c.len * 2.0).round() as u32;
            for e in 0..eighths {
                let on_beat = e % 2 == 0;
                let mut pitch = if self.octaves && !on_beat {
                    root + 12
                } else {
                    root
                };
                // The last eighth leads into the next chord, now and then.
                if e + 1 == eighths
                    && let Some(next) = next_root.filter(|_| self.rng.chance(0.3))
                {
                    pitch = if next > root { next - 2 } else { next + 2 };
                }
                notes.push(Note {
                    part: Part::Bass,
                    start: c.start + swung(e, swing),
                    len: 0.4,
                    pitch,
                    vel: if on_beat { 0.9 } else { 0.72 },
                });
            }
        }
    }

    /// The upright bass: walking quarter notes (chord tones, then a half step or a
    /// fifth into the next chord's root), or two to the bar (root and fifth, a swung
    /// pickup now and then). In the first phrase it comes in halfway.
    fn upright(&mut self, chords: &[ChordSpan], first: bool, notes: &mut Vec<Note>) {
        let swing = self.band.swing;
        let from = if first {
            (BARS_PER_PHRASE * BEATS_PER_BAR / 2) as f64
        } else {
            0.0
        };
        let place = |pc: i32, near: i32| {
            let mut p = near + (pc - near).rem_euclid(12);
            if p - near > 6 {
                p -= 12;
            }
            // Folded by octaves into the upright's range.
            while p < UPRIGHT_LOW {
                p += 12;
            }
            while p > UPRIGHT_LOW + UPRIGHT_SPAN {
                p -= 12;
            }
            p
        };
        let mut last = BASS_LOW + 5;
        for (i, c) in chords.iter().enumerate().filter(|(_, c)| c.start >= from) {
            let root = place(c.root, last);
            let next = chords.get(i + 1).map_or(c.root, |n| n.root);
            let beats = c.len.round() as usize;
            let [_, third, fifth, _] = c.quality.tones();
            let line: Vec<i32> = if self.walk {
                let target = place(next, root);
                let approach = match self.rng.below(3) {
                    0 => target + 1,
                    1 => target - 1,
                    _ => place(next + 7, target),
                };
                let mut l = vec![root];
                if beats == 4 {
                    // Up through the chord, up by step, or down from the octave:
                    // (interval, and the note it's placed near, over the root).
                    let [(a, na), (b, nb)] = match self.rng.below(3) {
                        0 => [(third, 3), (fifth, 7)],
                        1 => [(2, 2), (third, 4)],
                        _ => [(12, 11), (fifth, 7)],
                    };
                    l.push(place(c.root + a, root + na));
                    l.push(place(c.root + b, root + nb));
                }
                if beats >= 2 {
                    l.push(approach);
                }
                l
            } else {
                // Two to the bar: root on 1, the fifth on 3.
                let mut l = vec![root];
                if beats == 4 {
                    l.push(place(c.root + fifth, root));
                }
                l
            };
            let each = c.len / line.len() as f64;
            for (k, &pitch) in line.iter().enumerate() {
                notes.push(Note {
                    part: Part::Bass,
                    start: c.start + k as f64 * each,
                    len: each * 0.92,
                    pitch,
                    vel: if k == 0 { 0.92 } else { 0.8 },
                });
                // A swung pickup into the next note, now and then, in two.
                if !self.walk && k + 1 == line.len() && self.rng.chance(0.4) {
                    notes.push(Note {
                        part: Part::Bass,
                        start: c.start + c.len - 1.0 + swing,
                        len: 1.0 - swing,
                        pitch: place(next, pitch) + if self.rng.chance(0.5) { 1 } else { -1 },
                        vel: 0.6,
                    });
                }
            }
            last = *line.last().unwrap_or(&root);
        }
    }

    /// The jazz kits: a ride's swing pattern (1, 2 and its swung "and", 3, 4 and its
    /// "and"), with the kick on every beat and a clap on 2 and 4 (electro swing), a soft
    /// kick and the hat's chick on 2 and 4, or brushes. The first phrase builds in; a
    /// breakdown keeps the ride for its last two bars.
    fn jazz_drums(&mut self, kind: Kind, first: bool, notes: &mut Vec<Note>) {
        let swing = self.band.swing;
        let half = BARS_PER_PHRASE / 2;
        let kit = self.band.kit;
        for bar in 0..BARS_PER_PHRASE {
            let at = (bar * BEATS_PER_BAR) as f64;
            let ride = kind != Kind::Breakdown || bar + 2 >= BARS_PER_PHRASE;
            let kick = !(kind == Kind::Breakdown || (first && bar < half));
            let back = !(kind == Kind::Breakdown || (first && bar + 2 < BARS_PER_PHRASE));
            if ride {
                for (r, v) in [
                    (0.0, 0.8),
                    (1.0, 0.9),
                    (1.0 + swing, 0.55),
                    (2.0, 0.8),
                    (3.0, 0.9),
                    (3.0 + swing, 0.55),
                ] {
                    notes.push(Note {
                        part: Part::Ride,
                        start: at + r,
                        len: 0.1,
                        pitch: 0,
                        vel: v + self.rng.range_f64(-0.06, 0.06) as f32,
                    });
                }
            }
            if kit == Kit::Brushes && ride {
                // A sweep through every beat, the slap on 2 and 4.
                for b in 0..BEATS_PER_BAR {
                    notes.push(Note {
                        part: Part::Brush,
                        start: at + b as f64,
                        len: 0.9,
                        pitch: 1,
                        vel: 0.5,
                    });
                }
            }
            if kick {
                let kicks: &[(f64, f32)] = match kit {
                    Kit::Swing => &[(0.0, 0.85), (1.0, 0.85), (2.0, 0.85), (3.0, 0.85)],
                    // Feathered: barely there.
                    Kit::Brushes => &[(0.0, 0.5), (2.0, 0.4)],
                    _ => &[(0.0, 0.6), (2.5, 0.4)],
                };
                for &(k, v) in kicks {
                    notes.push(Note {
                        part: Part::Kick,
                        start: at + k,
                        len: 0.2,
                        pitch: 0,
                        vel: v,
                    });
                }
            }
            if back {
                let last = bar + 1 == BARS_PER_PHRASE;
                for r in [1.0, 3.0] {
                    match kit {
                        Kit::Swing => {
                            notes.push(Note {
                                part: Part::Clap,
                                start: at + r,
                                len: 0.1,
                                pitch: 0,
                                vel: 0.75,
                            });
                        }
                        Kit::Brushes => notes.push(Note {
                            part: Part::Brush,
                            start: at + r,
                            len: 0.2,
                            pitch: 0,
                            vel: 0.8,
                        }),
                        _ => notes.push(Note {
                            part: Part::Hat,
                            start: at + r,
                            len: 0.05,
                            pitch: 0,
                            vel: 0.55,
                        }),
                    }
                }
                // A fill into the next phrase: swung snare/clap on the last beat.
                if last && kit == Kit::Swing {
                    for (r, v) in [(3.0 + swing, 0.5), (2.0 + swing, 0.45)] {
                        notes.push(Note {
                            part: Part::Clap,
                            start: at + r,
                            len: 0.1,
                            pitch: 0,
                            vel: v,
                        });
                    }
                }
            }
        }
    }

    /// The kit: closed hats on the off-beats (sixteenths in a lift), the kick on every
    /// beat or a pop beat, a clap on 2 and 4 with a roll into the next phrase. The first
    /// phrase builds: hats, then the kick halfway, the clap in its last bars; a
    /// breakdown keeps quiet till the hats come back for its last two bars.
    fn drums(&mut self, kind: Kind, first: bool, notes: &mut Vec<Note>) {
        let swing = self.band.swing;
        let half = BARS_PER_PHRASE / 2;
        for bar in 0..BARS_PER_PHRASE {
            let at = (bar * BEATS_PER_BAR) as f64;
            let hats = kind != Kind::Breakdown || bar + 2 >= BARS_PER_PHRASE;
            let kick = !(kind == Kind::Breakdown || (first && bar < half));
            let clap = !(kind == Kind::Breakdown || (first && bar + 2 < BARS_PER_PHRASE));
            if hats {
                let sixteenths = kind == Kind::Lift;
                for b in 0..BEATS_PER_BAR {
                    let beat = at + b as f64;
                    notes.push(Note {
                        part: Part::Hat,
                        start: beat + swing,
                        len: 0.1,
                        pitch: 0,
                        vel: 0.75 + self.rng.range_f64(-0.05, 0.05) as f32,
                    });
                    if sixteenths {
                        for q in [0.25, 0.75] {
                            notes.push(Note {
                                part: Part::Hat,
                                start: beat + q,
                                len: 0.05,
                                pitch: 0,
                                vel: 0.35,
                            });
                        }
                    }
                }
            }
            if kick {
                let kicks: &[f64] = match self.band.kit {
                    Kit::Four => &[0.0, 1.0, 2.0, 3.0],
                    Kit::Pop => &[0.0, 1.5, 2.0],
                    // The jazz kits play `jazz_drums`; four on the floor, if ever here.
                    Kit::Swing | Kit::Ride | Kit::Brushes => &[0.0, 1.0, 2.0, 3.0],
                };
                for &k in kicks {
                    notes.push(Note {
                        part: Part::Kick,
                        start: at + k,
                        len: 0.2,
                        pitch: 0,
                        vel: 0.85,
                    });
                }
            }
            if clap {
                let last = bar + 1 == BARS_PER_PHRASE;
                let claps: &[f64] = if last {
                    &[1.0, 3.0, 3.5, 3.75]
                } else {
                    &[1.0, 3.0]
                };
                for &r in claps {
                    notes.push(Note {
                        part: Part::Clap,
                        start: at + r,
                        len: 0.1,
                        pitch: 0,
                        vel: if r.fract() == 0.0 { 0.85 } else { 0.55 },
                    });
                }
            }
        }
    }
}

/// One borrowed chord: a bar of IV becomes IV then iv; or the last bar's V becomes
/// ♭VI–♭VII, rising into the next phrase's I.
fn borrow(bars: &mut [Vec<Sym>], rng: &mut Rng) {
    let last = bars.len() - 1;
    if rng.chance(0.5) && bars[last].as_slice() == [V] {
        bars[last] = vec![FLAT_VI, FLAT_VII];
    } else if let Some(b) = bars.iter_mut().find(|b| b.as_slice() == [IV]) {
        *b = vec![IV, IV_MIN];
    }
}

/// How long a stab is held, beats (a pushed one twice as long).
const PIANO_STAB_BEATS: f64 = 0.3;
/// A horn stab: short and punchy.
const HORN_STAB_BEATS: f64 = 0.28;
/// The voice organ's syllable: long enough for its vowel to be heard moving.
const VOICE_STAB_BEATS: f64 = 0.45;
/// The organ's pad, soft.
const ORGAN_HELD_VEL: f32 = 0.5;

/// The keys' lowest note (E3): close voicings sit from here up an octave and a half.
const KEYS_LOW: i32 = 52;
/// The bass's roots sit from E2 up an octave; its lines reach a little higher.
const BASS_LOW: i32 = 40;
/// The upright's lowest note (E1): its lines walk from here up an octave and a half.
const UPRIGHT_LOW: i32 = 28;
const UPRIGHT_SPAN: i32 = 24;
/// The pluck's roots sit from C5 up an octave, its run reaching two over.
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

/// The beat an eighth falls on, swung by `swing` (see [`SWING`]).
fn swung(eighth: u32, swing: f64) -> f64 {
    let beat = f64::from(eighth / 2);
    if eighth % 2 == 1 { beat + swing } else { beat }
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
        phrases_in(Style::Pop, seed, n)
    }

    fn phrases_in(style: Style, seed: u64, n: usize) -> Vec<Phrase> {
        let mut c = Composer::new(Rng::new(seed), style);
        (0..n).map(|_| c.next_phrase()).collect()
    }

    /// Every style's phrases, for a range of seeds.
    fn every_style(seeds: std::ops::Range<u64>, n: usize) -> Vec<(Style, u64, Phrase)> {
        Style::ALL
            .iter()
            .flat_map(|&style| {
                seeds.clone().flat_map(move |seed| {
                    phrases_in(style, seed, n)
                        .into_iter()
                        .map(move |p| (style, seed, p))
                })
            })
            .collect()
    }

    #[test]
    fn phrases_are_eight_bars_and_notes_start_inside_them() {
        for (_, _, p) in every_style(0..20, 12) {
            {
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
        for (style, seed, p) in every_style(0..40, 12) {
            {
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
                        "{style:?} seed {seed}: {n:?} doesn't resolve to {next:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn melody_stays_within_an_octave_and_a_half() {
        for (style, seed, p) in every_style(0..20, 12) {
            {
                let (lo, hi) = p
                    .notes
                    .iter()
                    .filter(|n| n.part == Part::Melody)
                    .fold((i32::MAX, i32::MIN), |(lo, hi), n| {
                        (lo.min(n.pitch), hi.max(n.pitch))
                    });
                assert!(hi - lo <= MELODY_SPAN, "{style:?} seed {seed}: {lo}..{hi}");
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
    fn pieces_differ_in_their_band() {
        let bands: Vec<Ensemble> = (0..40)
            .map(|seed| Composer::new(Rng::new(seed), Style::Pop).ensemble())
            .collect();
        for comp in [Comp::Piano, Comp::Organ, Comp::Both, Comp::Voice] {
            assert!(bands.iter().any(|b| b.comp == comp), "no {comp:?}");
        }
        assert!(bands.iter().any(|b| b.kit == Kit::Pop));
        assert!(bands.iter().any(|b| b.pluck == 0.0) && bands.iter().any(|b| b.pluck > 0.0));
        assert!(bands.iter().any(|b| b.whistle == 0.0) && bands.iter().any(|b| b.whistle > 0.0));
        assert!(bands.iter().all(|b| SWING.contains(&b.swing)));
    }

    #[test]
    fn who_is_left_out_stays_out() {
        for seed in 0..40 {
            let mut c = Composer::new(Rng::new(seed), Style::Pop);
            let band = c.ensemble();
            let parts: Vec<Part> = (0..16)
                .flat_map(|_| c.next_phrase().notes)
                .map(|n| n.part)
                .collect();
            assert_eq!(
                parts.contains(&Part::Pluck),
                band.pluck > 0.0,
                "seed {seed}"
            );
            assert_eq!(
                parts.contains(&Part::Whistle),
                band.whistle > 0.0,
                "seed {seed}"
            );
            assert!(parts.contains(&Part::Kick), "seed {seed}");
            assert_eq!(
                parts.contains(&Part::Organ),
                matches!(band.comp, Comp::Organ | Comp::Both),
                "seed {seed}"
            );
            assert_eq!(
                parts.contains(&Part::Keys),
                matches!(band.comp, Comp::Piano | Comp::Both),
                "seed {seed}"
            );
            assert_eq!(
                parts.contains(&Part::Voice),
                band.comp == Comp::Voice,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn seeds_pick_every_style_about_as_often() {
        let mut counts = [0u32; Style::ALL.len()];
        for seed in 0..400 {
            let style = Style::of_seed(seed);
            let i = Style::ALL
                .iter()
                .position(|s| *s == style)
                .expect("a style");
            counts[i] += 1;
        }
        // A quarter each is 100; well inside chance's reach of it.
        assert!(
            counts.iter().all(|&n| (60..=140).contains(&n)),
            "{counts:?}"
        );
    }

    #[test]
    fn each_style_has_its_own_band() {
        for seed in 0..20 {
            for style in Style::ALL {
                let mut c = Composer::new(Rng::new(seed), style);
                let band = c.ensemble();
                assert_eq!(band.style, style);
                assert!(
                    style.spec().tempo.contains(&c.bpm()) && COMMON_BPM.contains(&c.bpm()),
                    "{style:?} {}",
                    c.bpm()
                );
                let parts: Vec<Part> = (0..12)
                    .flat_map(|_| c.next_phrase().notes)
                    .map(|n| n.part)
                    .collect();
                let has = |p: Part| parts.contains(&p);
                assert!(has(Part::Melody) && has(Part::Bass) && has(Part::Kick));
                match style {
                    Style::Pop => {
                        assert!(has(Part::Hat) && has(Part::Clap));
                        assert!(!has(Part::Ride) && !has(Part::Brush) && !has(Part::Brass));
                    }
                    Style::Lounge => assert!(has(Part::Ride) && !has(Part::Clap)),
                    Style::Swing => assert!(has(Part::Ride) && has(Part::Clap)),
                    Style::Noir => {
                        assert!(has(Part::Ride) && has(Part::Brush) && !has(Part::Clap));
                    }
                }
                if style != Style::Pop {
                    assert!(!has(Part::Pluck) && !has(Part::Whistle) && !has(Part::Voice));
                }
            }
        }
    }

    #[test]
    fn a_walking_bass_plays_every_beat_and_stays_on_the_upright() {
        for seed in 0..20 {
            for style in [Style::Lounge, Style::Swing, Style::Noir] {
                let mut c = Composer::new(Rng::new(seed), style);
                for _ in 0..12 {
                    let p = c.next_phrase();
                    let bass: Vec<&Note> =
                        p.notes.iter().filter(|n| n.part == Part::Bass).collect();
                    for n in &bass {
                        assert!(
                            (UPRIGHT_LOW - 1..=UPRIGHT_LOW + UPRIGHT_SPAN + 1).contains(&n.pitch),
                            "{style:?} seed {seed}: {n:?}"
                        );
                    }
                    if c.walk && p.kind != Kind::Breakdown {
                        // A bass note on every beat (from halfway: the first phrase's
                        // bass comes in there).
                        let beats = (p.beats() / 2.0) as usize..p.beats() as usize;
                        for b in beats {
                            assert!(
                                bass.iter().any(|n| (n.start - b as f64).abs() < 0.05),
                                "{style:?} seed {seed}: no bass on beat {b}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn degrees_and_pitches_agree() {
        for d in -10..20 {
            assert_eq!(degree_of(pitch_of(d)), d);
        }
    }
}
