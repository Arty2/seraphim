//! Test patterns (PLAN.md §1 "Test patterns"), rendered on the CPU into BGRA pixels the
//! size of the monitor, and Find My Mouse's on-screen ring.
//!
//! Pure functions so they're tested here; `seraphim-win` only puts the pixels on screen.

use crate::settings::ImageFit;

/// The patterns in picker order. ← → on the pattern window cycle through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// SMPTE RP 219 HD colour bars ([`smpte_bars`]).
    ColorBars,
    White,
    Black,
    Gray50,
    Grid,
    /// Squares the size of the Grid's, 80 % and 50 % gray in turn, each named by its row
    /// letter and column number (A1, A2 … B1) in seven-segment letters: to find a spot on
    /// the screen by name. On joined projectors with an overlap, a black-to-white ramp over
    /// it that both show ([`blend_ramp`]), to line them up.
    Checkerboard,
    /// Moving: a clock face turning once a second with a flash and a beep at 0, to read
    /// how far the sound lags the picture, and the measured refresh rate and missed
    /// frames ([`sync`]).
    Sync,
    /// Moving: black and white pixels at random, new every [`NOISE_FRAME`] ([`noise`],
    /// [`noise_seed`]), like a television's static, with a hiss.
    Noise,
    /// One of your own: an SVG numbered 07 to 99 in the patterns folder
    /// ([`crate::pattern_files`]), after the built-in ones in ← → order.
    Extra(u8),
}

/// The numbers your own patterns can have: after the Checkerboard (06), up to 99.
pub const EXTRA_NUMBERS: std::ops::RangeInclusive<u8> = 7..=99;

/// Noise's [`Pattern::number`]: past your own (they keep 07 to 99), as it came later
/// than the others' fixed numbers.
const NOISE_NUMBER: u8 = 100;

impl Pattern {
    /// Every built-in pattern, in the order the picker shows them and ← → cycles through
    /// them.
    pub const ALL: [Pattern; 8] = [
        Pattern::Grid,
        Pattern::Checkerboard,
        Pattern::ColorBars,
        Pattern::Sync,
        Pattern::Black,
        Pattern::White,
        Pattern::Gray50,
        Pattern::Noise,
    ];

    /// Whether the screen plays a sound while showing it: Sync's click on the second,
    /// Noise's hiss.
    pub const fn sounds(self) -> bool {
        matches!(self, Pattern::Sync | Pattern::Noise)
    }

    /// UI text id of the name (your own patterns are named by their files instead).
    pub const fn text_id(self) -> &'static str {
        match self {
            Pattern::ColorBars => "pattern-bars",
            Pattern::White => "pattern-white",
            Pattern::Black => "pattern-black",
            Pattern::Gray50 => "pattern-grey",
            Pattern::Grid => "pattern-grid",
            Pattern::Checkerboard => "pattern-checkerboard",
            Pattern::Sync => "pattern-sync",
            Pattern::Noise => "pattern-noise",
            Pattern::Extra(_) => "pattern-extra",
        }
    }

    /// Its stable name, for files (`seraphim.show.toml`) and scripts: `color_bars`, …; your own
    /// patterns by their number (`07`).
    pub fn name(self) -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed(match self {
            Pattern::ColorBars => "color_bars",
            Pattern::White => "white",
            Pattern::Black => "black",
            Pattern::Gray50 => "gray",
            Pattern::Grid => "grid",
            Pattern::Checkerboard => "checkerboard",
            Pattern::Sync => "sync",
            Pattern::Noise => "noise",
            Pattern::Extra(n) => return std::borrow::Cow::Owned(format!("{n:02}")),
        })
    }

    /// The pattern with this [`Pattern::name`]; `None` for any other name.
    pub fn from_name(name: &str) -> Option<Pattern> {
        if let Some(p) = Self::ALL.into_iter().find(|p| p.name() == name) {
            return Some(p);
        }
        if name.len() != 2 || !name.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n: u8 = name.parse().ok()?;
        EXTRA_NUMBERS.contains(&n).then_some(Pattern::Extra(n))
    }

    /// Its number, which never changes (the shipped files are named by it, `01_grid.svg`):
    /// Sync 00 to the Checkerboard 06, Noise [`NOISE_NUMBER`]; your own, theirs. Not the
    /// order they're shown in ([`Pattern::ALL`]).
    pub fn number(self) -> u8 {
        match self {
            Pattern::Sync => 0,
            Pattern::Grid => 1,
            Pattern::ColorBars => 2,
            Pattern::White => 3,
            Pattern::Black => 4,
            Pattern::Gray50 => 5,
            Pattern::Checkerboard => 6,
            Pattern::Noise => NOISE_NUMBER,
            Pattern::Extra(n) => n,
        }
    }

    /// The pattern numbered `n` ([`Pattern::number`]), if there can be one.
    pub fn from_number(n: u8) -> Option<Pattern> {
        Self::ALL
            .into_iter()
            .find(|p| p.number() == n)
            .or_else(|| EXTRA_NUMBERS.contains(&n).then_some(Pattern::Extra(n)))
    }

    /// The next (or previous) pattern, wrapping: the built-in ones, then your own whose
    /// numbers are in `extras` (in order).
    pub fn step(self, forward: bool, extras: &[u8]) -> Pattern {
        let order: Vec<Pattern> = Self::ALL
            .into_iter()
            .chain(extras.iter().map(|n| Pattern::Extra(*n)))
            .collect();
        let n = order.len();
        let i = order.iter().position(|p| *p == self).unwrap_or(0);
        order[if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        }]
    }
}

/// How a part of the colour bars is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarFill {
    Solid([u8; 3]),
    /// Black to white, left to right.
    Ramp,
}

/// One part of the colour bars: where, as fractions of the screen (x, y, width,
/// height), and its fill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fill: BarFill,
}

/// SMPTE RP 219 HD colour bars, in 8-bit full-range RGB: four rows (7/12, 1/12, 1/12 and
/// 3/12 of the height), 40 % grey sides an eighth of the width each.
///
/// 1. The seven 75 % bars (white, yellow, cyan, green, magenta, red, blue).
/// 2. 100 % cyan and blue at the sides; 100 % white under the first bar, 75 % white on.
/// 3. 100 % yellow and red at the sides; a black-to-white ramp across.
/// 4. 15 % grey sides; black, 100 % white, black, the PLUGE (black, +2 %, black, +4 %;
///    the −2 % bar can't be shown in full-range RGB, so it's black), black.
pub fn smpte_bars() -> Vec<Bar> {
    const L75: u8 = 191;
    // 40 % of full range (RP 219's 10-bit 414, 0.40 of 64..940), as the other levels.
    const GREY40: u8 = 102;
    const GREY15: u8 = 38;
    let side = 1.0 / 8.0;
    let c = (1.0 - 2.0 * side) / 7.0;
    let rows = [0.0, 7.0 / 12.0, 8.0 / 12.0, 9.0 / 12.0, 1.0];
    let mut out = Vec::new();
    let mut row = |r: usize, parts: &[(f64, BarFill)]| {
        let mut x = 0.0;
        for (w, fill) in parts {
            out.push(Bar {
                x,
                y: rows[r],
                w: *w,
                h: rows[r + 1] - rows[r],
                fill: *fill,
            });
            x += w;
        }
    };
    use BarFill::{Ramp, Solid};
    let bar = |rgb: [u8; 3]| (c, Solid(rgb));
    row(
        0,
        &[
            (side, Solid([GREY40; 3])),
            bar([L75, L75, L75]),
            bar([L75, L75, 0]),
            bar([0, L75, L75]),
            bar([0, L75, 0]),
            bar([L75, 0, L75]),
            bar([L75, 0, 0]),
            bar([0, 0, L75]),
            (side, Solid([GREY40; 3])),
        ],
    );
    row(
        1,
        &[
            (side, Solid([0, 255, 255])),
            (c, Solid([255; 3])),
            (6.0 * c, Solid([L75; 3])),
            (side, Solid([0, 0, 255])),
        ],
    );
    row(
        2,
        &[
            (side, Solid([255, 255, 0])),
            (7.0 * c, Ramp),
            (side, Solid([255, 0, 0])),
        ],
    );
    row(
        3,
        &[
            (side, Solid([GREY15; 3])),
            (1.5 * c, Solid([0; 3])),
            (2.0 * c, Solid([255; 3])),
            (5.0 / 6.0 * c, Solid([0; 3])),
            (c / 3.0, Solid([0; 3])),
            (c / 3.0, Solid([0; 3])),
            (c / 3.0, Solid([5; 3])),
            (c / 3.0, Solid([0; 3])),
            (c / 3.0, Solid([10; 3])),
            (c, Solid([0; 3])),
            (side, Solid([GREY15; 3])),
        ],
    );
    out
}

/// The colour bars' colour at a point (fractions of the screen).
fn bars_at(bars: &[Bar], fx: f64, fy: f64) -> [u8; 3] {
    let Some(b) = bars
        .iter()
        .find(|b| fx >= b.x && fx < b.x + b.w + 1e-9 && fy >= b.y && fy < b.y + b.h + 1e-9)
    else {
        return [0; 3];
    };
    match b.fill {
        BarFill::Solid(rgb) => rgb,
        BarFill::Ramp => {
            let v = (((fx - b.x) / b.w).clamp(0.0, 1.0) * 255.0).round() as u8;
            [v; 3]
        }
    }
}

/// The Grid file's own shape (its `viewBox`, chart units) and its squares' side: the
/// Checkerboard's squares are the Grid's, at the size it's drawn ([`checker_side`]).
pub const GRID_VIEW: (f64, f64) = (2400.0, 1500.0);
pub const GRID_SQUARE: f64 = 100.0;
/// The Checkerboard's two grays: 80 % and 50 %.
pub const CHECKER_LIGHT: [u8; 3] = [204, 204, 204];
pub const CHECKER_DARK: [u8; 3] = [128, 128, 128];
/// A Checkerboard square's name's height, as a share of the square's side.
const CHECKER_LABEL: f64 = 0.28;

/// A Checkerboard square's side on a `w`×`h` screen, pixels: the Grid's squares, as the
/// Grid is drawn there (its whole shape fitted in the screen).
pub fn checker_side(w: u32, h: u32) -> f64 {
    let k = (f64::from(w) / GRID_VIEW.0).min(f64::from(h) / GRID_VIEW.1);
    (GRID_SQUARE * k).max(4.0)
}

/// A square's name: its row's letters (A … Z, then AA …) and its column's number from 1.
pub fn checker_name(row: u32, col: u32) -> String {
    let mut letters = String::new();
    let mut n = row + 1;
    while n > 0 {
        let k = (n - 1) % 26;
        letters.insert(0, char::from(b'A' + k as u8));
        n = (n - 1) / 26;
    }
    format!("{letters}{}", col + 1)
}

/// The Checkerboard's pixels (RGB, top-down): squares from the top-left corner (A1, light),
/// each with its name in its middle in black; a square cut by the right or bottom edge
/// keeps as much of its name as shows.
fn checkerboard(w: u32, h: u32) -> Vec<[u8; 3]> {
    let side = checker_side(w, h);
    let mut px = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let row = ((f64::from(y) + 0.5) / side).floor() as i64;
        for x in 0..w {
            let col = ((f64::from(x) + 0.5) / side).floor() as i64;
            px.push(if (row + col).rem_euclid(2) == 0 {
                CHECKER_LIGHT
            } else {
                CHECKER_DARK
            });
        }
    }
    let text_h = (side * CHECKER_LABEL).round().max(5.0) as i32;
    let cols = (f64::from(w) / side).ceil() as u32;
    let rows = (f64::from(h) / side).ceil() as u32;
    for row in 0..rows {
        for col in 0..cols {
            let name = checker_name(row, col);
            let mid_x = ((f64::from(col) + 0.5) * side).round() as i32;
            let mid_y = ((f64::from(row) + 0.5) * side).round() as i32;
            for r in seven_segment_text(&name, mid_x, mid_y, text_h) {
                for y in r.y.max(0)..r.bottom().min(h as i32) {
                    for x in r.x.max(0)..r.right().min(w as i32) {
                        px[(y as u32 * w + x as u32) as usize] = [0, 0, 0];
                    }
                }
            }
        }
    }
    px
}

/// Segments a–g of a character (a top, b top right, c bottom right, d bottom, e bottom
/// left, f top left, g middle): digits, and letters as seven-segment displays show them.
fn seven_segment_bits(ch: char) -> u8 {
    match ch.to_ascii_uppercase() {
        '0' | 'O' => 0b0111111,
        '1' => 0b0000110,
        '2' | 'Z' => 0b1011011,
        '3' => 0b1001111,
        '4' => 0b1100110,
        '5' | 'S' => 0b1101101,
        '6' => 0b1111101,
        '7' => 0b0000111,
        '8' | 'B' => 0b1111111,
        '9' => 0b1101111,
        'A' | 'R' => 0b1110111,
        'C' => 0b0111001,
        'D' => 0b1011110,
        'E' => 0b1111001,
        'F' => 0b1110001,
        'G' => 0b0111101,
        'H' | 'X' | 'K' => 0b1110110,
        'I' => 0b0110000,
        'J' => 0b0011110,
        'L' => 0b0111000,
        'M' | 'N' => 0b0110111,
        'P' => 0b1110011,
        'Q' => 0b1100111,
        'T' => 0b1111000,
        'U' | 'V' | 'W' => 0b0111110,
        'Y' => 0b1101110,
        _ => 0,
    }
}

/// `text` in seven-segment characters `h` tall, centered on (`cx`, `cy`): as rectangles,
/// as the Sync pattern draws its digits (half as wide as tall, a quarter of the height
/// between them).
pub fn seven_segment_text(text: &str, cx: i32, cy: i32, h: i32) -> Vec<crate::model::IRect> {
    use crate::model::IRect;
    let w = (h / 2).max(2);
    let t = (h / 10).max(1);
    let advance = w + h / 4;
    let n = text.chars().count() as i32;
    let total = n * advance - h / 4;
    let (x0, y) = (cx - total / 2, cy - h / 2);
    let half = h / 2;
    let mut out = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let dx = x0 + i as i32 * advance;
        let seg = [
            IRect::new(dx, y, w, t),
            IRect::new(dx + w - t, y, t, half),
            IRect::new(dx + w - t, y + half, t, h - half),
            IRect::new(dx, y + h - t, w, t),
            IRect::new(dx, y + half, t, h - half),
            IRect::new(dx, y, t, half),
            IRect::new(dx, y + half - t / 2, w, t),
        ];
        let bits = seven_segment_bits(ch);
        out.extend((0..7).filter(|s| bits & (1 << s) != 0).map(|s| seg[s]));
    }
    out
}

/// Renders a pattern as top-down BGRA (opaque).
pub fn render(p: Pattern, w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let mut buf = vec![0u8; w * h * 4];
    if p == Pattern::Noise {
        noise(&mut buf, noise_seed(0));
    }
    let mut put = |x: usize, y: usize, [r, g, b]: [u8; 3]| {
        let i = (y * w + x) * 4;
        buf[i..i + 4].copy_from_slice(&[b, g, r, 255]);
    };
    let solid = |c: [u8; 3]| move |_x: usize, _y: usize| c;
    let pixel: Box<dyn Fn(usize, usize) -> [u8; 3]> = match p {
        Pattern::ColorBars => {
            let bars = smpte_bars();
            Box::new(move |x, y| {
                bars_at(
                    &bars,
                    (x as f64 + 0.5) / w as f64,
                    (y as f64 + 0.5) / h as f64,
                )
            })
        }
        Pattern::White => Box::new(solid([255, 255, 255])),
        // Your own: drawn from its file; black where there's none.
        Pattern::Black | Pattern::Extra(_) => Box::new(solid([0, 0, 0])),
        Pattern::Gray50 => Box::new(solid([128, 128, 128])),
        // Drawn from its file (a framing chart); this plain grid is only where no file is
        // read (tests, a scratch picture).
        Pattern::Grid => {
            // Lines every 1/16 of the width (square cells), plus the edges.
            let step = (w / 16).max(8);
            Box::new(move |x, y| {
                if x % step == 0 || y % step == 0 || x == w - 1 || y == h - 1 {
                    [255, 255, 255]
                } else {
                    [0, 0, 0]
                }
            })
        }
        Pattern::Checkerboard => {
            let (wu, hu) = (w as u32, h as u32);
            let px = checkerboard(wu, hu);
            Box::new(move |x, y| px[y * w + x])
        }
        // The dial with the hand at a quarter turn: what the swatch shows; the window
        // animates it ([`sync`]).
        Pattern::Sync => {
            let (wu, hu) = (w as u32, h as u32);
            let mut px = vec![[0u8; 3]; (wu * hu) as usize];
            for f in sync::fills(None, &sync::layout(0, 0.25, 0, 0, wu, hu), wu, hu) {
                let r = f.rect;
                for y in r.y.max(0)..r.bottom().min(hu as i32) {
                    for x in r.x.max(0)..r.right().min(wu as i32) {
                        px[(y as u32 * wu + x as u32) as usize] = f.rgb;
                    }
                }
            }
            Box::new(move |x, y| px[(y as u32 * wu + x as u32) as usize])
        }
        // Filled whole above: no work per pixel through a closure.
        Pattern::Noise => return buf,
    };
    for y in 0..h {
        for x in 0..w {
            put(x, y, pixel(x, y));
        }
    }
    buf
}

/// Noise's seed for its first frame; the frames after it are its numbered neighbours,
/// spread by [`noise_seed`].
const NOISE_SEED: u64 = 0x5EED_5E4A_F1A0_0001;

/// How long each of Noise's frames shows: 25 a second, as a television's static, smooth
/// to the eye at a quarter or less of what drawing a new frame per refresh would cost.
pub const NOISE_FRAME: std::time::Duration = std::time::Duration::from_millis(40);

/// The seed for Noise's frame `n`: SplitMix64's mixing of the frame's number, so frames
/// next to each other share no dots.
pub fn noise_seed(n: u64) -> u64 {
    let mut z = NOISE_SEED.wrapping_add(n.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Fills BGRA pixels with black and white at random, half of each, opaque. One 64-bit
/// draw of xorshift64* decides 64 pixels, and each pixel is one 32-bit write: about a
/// millisecond for a 4K screen.
pub fn noise(bgra: &mut [u8], seed: u64) {
    const BLACK: u32 = u32::from_le_bytes([0, 0, 0, 255]);
    const WHITE: u32 = u32::from_le_bytes([255, 255, 255, 255]);
    // xorshift64* never leaves 0: start anywhere else.
    let mut state = seed | 1;
    let mut next = || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    };
    for chunk in bgra.chunks_mut(64 * 4) {
        let bits = next();
        for (i, px) in chunk.chunks_exact_mut(4).enumerate() {
            let c = if bits >> i & 1 == 1 { WHITE } else { BLACK };
            px.copy_from_slice(&c.to_le_bytes());
        }
    }
}

/// Places an RGBA picture (`sw`×`sh`) on a black BGRA canvas of `w`×`h`:
///
/// Tile repeats it at 1:1 from the middle outwards, Fit shows all of it (letterboxed),
/// Cover fills the screen (cropped), Stretch fills it ignoring the picture's shape. Nearest-neighbour sampling: patterns are for checking pixels.
pub fn compose_image(src: &[u8], sw: u32, sh: u32, w: u32, h: u32, fit: ImageFit) -> Vec<u8> {
    compose_image_scaled(src, sw, sh, w, h, fit, 1.0)
}

/// [`compose_image`], the picture then made `scale` times bigger (1.0 as fitted), round
/// the screen's middle: Fit and Cover from their size, Tile from 1:1. Stretch fills the
/// screen whatever the scale.
pub fn compose_image_scaled(
    src: &[u8],
    sw: u32,
    sh: u32,
    w: u32,
    h: u32,
    fit: ImageFit,
    scale: f64,
) -> Vec<u8> {
    compose_image_placed(src, sw, sh, w, h, fit, scale, (0, 0), [0, 0, 0])
}

/// An RGBA (or BGRA) picture turned `turns` quarter turns clockwise: its pixels, width and
/// height.
pub fn rotate_pixels(src: &[u8], w: u32, h: u32, turns: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = (w as usize, h as usize);
    if src.len() < w * h * 4 || turns.is_multiple_of(4) {
        return (src.to_vec(), w as u32, h as u32);
    }
    let (nw, nh) = if turns % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match turns % 4 {
                1 => (h - 1 - y, x),
                2 => (w - 1 - x, h - 1 - y),
                _ => (y, w - 1 - x),
            };
            let s = (y * w + x) * 4;
            let d = (ny * nw + nx) * 4;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    (out, nw as u32, nh as u32)
}

/// A `w`×`h` picture (4 bytes a pixel) mirrored as `flip` says.
pub fn flip_pixels(src: &[u8], w: u32, h: u32, flip: crate::settings::MediaFlip) -> Vec<u8> {
    use crate::settings::MediaFlip;
    let (w, h) = (w as usize, h as usize);
    if src.len() < w * h * 4 || flip == MediaFlip::None {
        return src.to_vec();
    }
    let row = w * 4;
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let from_y = if flip == MediaFlip::Vertical {
            h - 1 - y
        } else {
            y
        };
        let line = &src[from_y * row..(from_y + 1) * row];
        if flip == MediaFlip::Horizontal {
            for px in line.chunks_exact(4).rev() {
                out.extend_from_slice(px);
            }
        } else {
            out.extend_from_slice(line);
        }
    }
    out
}

/// A picture mirrored as `flip` says, then turned `deg` clockwise ([`rotate_any`]).
pub fn orient(
    src: &[u8],
    w: u32,
    h: u32,
    deg: u32,
    flip: crate::settings::MediaFlip,
) -> (Vec<u8>, u32, u32) {
    if flip == crate::settings::MediaFlip::None {
        return rotate_any(src, w, h, deg);
    }
    rotate_any(&flip_pixels(src, w, h, flip), w, h, deg)
}

/// The size of the box a `w`×`h` picture fills once turned `deg` clockwise.
pub fn rotated_box(w: f64, h: f64, deg: u32) -> (f64, f64) {
    let a = f64::from(deg % 360).to_radians();
    let (c, s) = (a.cos().abs(), a.sin().abs());
    (w * c + h * s, w * s + h * c)
}

/// A picture turned `deg` clockwise, any angle: quarter turns exactly, others smoothly
/// into the box that holds it ([`rotated_box`]), black around it.
pub fn rotate_any(src: &[u8], w: u32, h: u32, deg: u32) -> (Vec<u8>, u32, u32) {
    let deg = deg % 360;
    if deg.is_multiple_of(90) || src.len() < (w as usize) * (h as usize) * 4 {
        return rotate_pixels(src, w, h, deg / 90);
    }
    let (bw, bh) = rotated_box(f64::from(w), f64::from(h), deg);
    let (nw, nh) = (bw.ceil().max(1.0) as usize, bh.ceil().max(1.0) as usize);
    let a = f64::from(deg).to_radians();
    let (cos, sin) = (a.cos(), a.sin());
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    let (ncx, ncy) = (nw as f64 / 2.0, nh as f64 / 2.0);
    let (wi, hi) = (w as usize, h as usize);
    let px = |x: usize, y: usize, k: usize| f64::from(src[(y * wi + x) * 4 + k]);
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            // Back through the turn to the picture's own pixels (centres at .5).
            let (dx, dy) = (x as f64 + 0.5 - ncx, y as f64 + 0.5 - ncy);
            let sx = cos * dx + sin * dy + cx - 0.5;
            let sy = -sin * dx + cos * dy + cy - 0.5;
            if sx < -0.5 || sy < -0.5 || sx > f64::from(w) - 0.5 || sy > f64::from(h) - 0.5 {
                out.extend_from_slice(&[0, 0, 0, 255]);
                continue;
            }
            // Between the four nearest pixels.
            let (x0, y0) = (sx.floor().max(0.0), sy.floor().max(0.0));
            let (fx, fy) = ((sx - x0).clamp(0.0, 1.0), (sy - y0).clamp(0.0, 1.0));
            let (x0, y0) = ((x0 as usize).min(wi - 1), (y0 as usize).min(hi - 1));
            let (x1, y1) = ((x0 + 1).min(wi - 1), (y0 + 1).min(hi - 1));
            for k in 0..4 {
                let top = px(x0, y0, k) * (1.0 - fx) + px(x1, y0, k) * fx;
                let bottom = px(x0, y1, k) * (1.0 - fx) + px(x1, y1, k) * fx;
                out.push((top * (1.0 - fy) + bottom * fy).round() as u8);
            }
        }
    }
    (out, nw as u32, nh as u32)
}

/// [`compose_image_scaled`], moved `offset` screen pixels (right, down) from the
/// centre; what's uncovered is `ground` (RGB).
#[expect(
    clippy::too_many_arguments,
    reason = "a picture, its size, the screen's, how it's placed and on what: one call site per use"
)]
pub fn compose_image_placed(
    src: &[u8],
    sw: u32,
    sh: u32,
    w: u32,
    h: u32,
    fit: ImageFit,
    scale: f64,
    offset: (i32, i32),
    ground: [u8; 3],
) -> Vec<u8> {
    let (dx, dy) = (f64::from(offset.0), f64::from(offset.1));
    let scale = crate::video::clamp_scale(scale);
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let (sw, sh) = (sw.max(1) as usize, sh.max(1) as usize);
    let mut out = vec![0u8; w * h * 4];
    let [gr, gg, gb] = ground;
    for px in out.chunks_exact_mut(4) {
        px.copy_from_slice(&[gb, gg, gr, 255]);
    }
    if src.len() < sw * sh * 4 {
        return out;
    }
    let copy = |out: &mut [u8], x: usize, y: usize, sx: usize, sy: usize| {
        let s = (sy * sw + sx) * 4;
        let d = (y * w + x) * 4;
        out[d..d + 4].copy_from_slice(&[src[s + 2], src[s + 1], src[s], 255]);
    };
    match fit {
        ImageFit::Tile => {
            // From the middle outwards: one copy centred, the rest around it.
            let start = |len: usize, s: usize| len as f64 / 2.0 - s as f64 * scale / 2.0;
            let (ox, oy) = (start(w, sw) + dx, start(h, sh) + dy);
            let at = |d: usize, o: f64, s: usize| {
                (((d as f64 - o) / scale).floor() as isize).rem_euclid(s as isize) as usize
            };
            for y in 0..h {
                let sy = at(y, oy, sh);
                for x in 0..w {
                    copy(&mut out, x, y, at(x, ox, sw), sy);
                }
            }
        }
        ImageFit::Stretch => {
            let (ox, oy) = (offset.0 as isize, offset.1 as isize);
            for y in 0..h {
                let ty = y as isize - oy;
                if ty < 0 || ty >= h as isize {
                    continue;
                }
                for x in 0..w {
                    let tx = x as isize - ox;
                    if tx < 0 || tx >= w as isize {
                        continue;
                    }
                    copy(
                        &mut out,
                        x,
                        y,
                        (tx as usize * sw / w).min(sw - 1),
                        (ty as usize * sh / h).min(sh - 1),
                    );
                }
            }
        }
        ImageFit::Fit | ImageFit::Cover => {
            let (sx, sy) = (w as f64 / sw as f64, h as f64 / sh as f64);
            let s = if fit == ImageFit::Fit {
                sx.min(sy)
            } else {
                sx.max(sy)
            } * scale;
            let (dw, dh) = (sw as f64 * s, sh as f64 * s);
            let (ox, oy) = ((w as f64 - dw) / 2.0 + dx, (h as f64 - dh) / 2.0 + dy);
            for y in 0..h {
                let fy = (y as f64 - oy) / s;
                if fy < 0.0 || fy >= sh as f64 {
                    continue;
                }
                for x in 0..w {
                    let fx = (x as f64 - ox) / s;
                    if fx < 0.0 || fx >= sw as f64 {
                        continue;
                    }
                    copy(
                        &mut out,
                        x,
                        y,
                        (fx as usize).min(sw - 1),
                        (fy as usize).min(sh - 1),
                    );
                }
            }
        }
    }
    out
}

/// Windows' arrow pointer, in its own 12 × 19 grid, its tip at (0, 0). Shared by the
/// on-screen Find My Mouse arrow and the previews' drawn pointers.
pub const ARROW: [(f32, f32); 7] = [
    (0.0, 0.0),
    (0.0, 16.0),
    (4.0, 12.5),
    (7.0, 19.0),
    (9.5, 18.0),
    (6.5, 11.5),
    (11.5, 11.5),
];

/// Find My Mouse's on-screen pointer: Windows' arrow, `height` pixels tall, in the
/// pointer's own colours.
///
/// Returns its picture's width and height and the premultiplied BGRA pixels; the
/// arrow's tip is at (`ARROW_PAD`, `ARROW_PAD`).
pub fn find_mouse_arrow(
    height: u32,
    colours: crate::pointer::PointerColours,
) -> (u32, u32, Vec<u8>) {
    let unit = height.max(19) as f32 / 19.0;
    let pad = ARROW_PAD as f32;
    let pts: Vec<(f32, f32)> = ARROW
        .iter()
        .map(|&(x, y)| (pad + x * unit, pad + y * unit))
        .collect();
    let w = (pad * 2.0 + 11.5 * unit).ceil() as u32;
    let h = (pad * 2.0 + 19.0 * unit).ceil() as u32;
    // The edge: about Windows' own, in proportion; half outside, half inside.
    let edge = (unit * 1.1).max(1.5);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let q = (x as f32 + 0.5, y as f32 + 0.5);
            let d = signed_distance(&pts, q);
            let shape = (0.5 - (d - edge / 2.0)).clamp(0.0, 1.0);
            if shape <= 0.0 {
                continue;
            }
            let inner = (0.5 - (d + edge / 2.0)).clamp(0.0, 1.0);
            // The edge colour where it's edge, the fill inside; premultiplied by the
            // shape's cover (the two covers add up to it).
            let mix = |k: usize| {
                (f32::from(colours.edge[k]) * (shape - inner) + f32::from(colours.fill[k]) * inner)
                    .round() as u8
            };
            let i = ((y * w + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&[mix(2), mix(1), mix(0), (shape * 255.0).round() as u8]);
        }
    }
    (w, h, out)
}

/// Clear pixels round the on-screen arrow, so its white edge isn't cut off.
pub const ARROW_PAD: u32 = 4;

/// The distance from `q` to the polygon's edge: negative inside, positive outside.
fn signed_distance(poly: &[(f32, f32)], q: (f32, f32)) -> f32 {
    let mut best = f32::MAX;
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let (px, py) = (q.0 - a.0, q.1 - a.1);
        let len2 = (ex * ex + ey * ey).max(f32::EPSILON);
        let t = ((px * ex + py * ey) / len2).clamp(0.0, 1.0);
        let (dx, dy) = (px - ex * t, py - ey * t);
        best = best.min((dx * dx + dy * dy).sqrt());
        if (a.1 > q.1) != (b.1 > q.1) && q.0 < a.0 + (q.1 - a.1) / (b.1 - a.1) * ex {
            inside = !inside;
        }
    }
    if inside { -best } else { best }
}

/// The Grid's white line round the screen's edge, pixels thick: as the Sync pattern's.
pub const GRID_EDGE: u32 = sync::EDGE as u32;

/// A white line `thick` pixels wide round the edge of a top-down BGRA picture, behind
/// what's drawn: only its black (background) pixels turn white, so lines that reach the
/// edge stay on top.
pub fn edge_behind(pixels: &mut [u8], w: u32, h: u32, thick: u32) {
    let (w, h) = (w as usize, h as usize);
    if pixels.len() < w * h * 4 {
        return;
    }
    let t = thick as usize;
    for y in 0..h {
        for x in 0..w {
            let edge = x < t || y < t || x + t >= w || y + t >= h;
            let i = (y * w + x) * 4;
            if edge && pixels[i..i + 3] == [0, 0, 0] {
                pixels[i..i + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
    }
}

/// Paints the Checkerboard's black-to-white ramp over `band` of a `width`-wide picture.
///
/// The picture is top-down BGRA; `band` is the overlap of two joined projectors, so each
/// shows the same ramp there and their blend can be tuned until the strip looks even.
/// `across`: side-by-side projectors, ramping left to right; else stacked, top to bottom.
pub fn blend_ramp(pixels: &mut [u8], width: u32, band: crate::model::IRect, across: bool) {
    let w = width as i32;
    let rows = pixels.len() as i32 / (w * 4).max(1);
    for y in band.y.max(0)..band.bottom().min(rows) {
        for x in band.x.max(0)..band.right().min(w) {
            let (pos, len) = if across {
                (x - band.x, band.w)
            } else {
                (y - band.y, band.h)
            };
            let v = (pos * 255 / (len - 1).max(1)) as u8;
            let i = ((y * w + x) * 4) as usize;
            pixels[i..i + 3].copy_from_slice(&[v, v, v]);
        }
    }
}

/// The Sync pattern: what each frame draws, as rectangles.
///
/// A clock face that turns once a second: a hand sweeping over a dial marked in tenths
/// (labeled 0 … 9) and hundredths of a second. Each second starts with the hand at 0, a
/// white flash in the middle and a beep. Film the screen with its sound: in the frame
/// where the beep is heard, the hand shows how late the sound is behind the picture, in
/// hundredths (before 0, on the 9s side: the sound is early). Below, the measured refresh
/// rate (Hz) and the frames missed so far; a white edge shows whether the whole picture
/// reaches the screen's sides (overscan). Digits are drawn from rectangles: test patterns
/// carry no text.
pub mod sync {
    use crate::model::IRect;
    use std::f64::consts::TAU;

    /// The white edge's thickness, pixels.
    pub const EDGE: i32 = 2;
    /// How long the flash lasts at the start of each second: a few frames.
    pub const FLASH_SECS: f64 = 0.05;
    /// The dial's ticks: hundredths of a second.
    const TICKS: u32 = 100;
    /// The dial's radius, as a share of the screen's shorter side.
    const RADIUS: f64 = 0.33;
    /// The dial's middle, as a share of the screen's height: the screen's middle (the
    /// rate and missed frames go under it, in the room below the dial).
    const CENTER_Y: f64 = 0.5;
    /// Where the ticks start, as shares of the radius: tenths, half tenths, hundredths.
    const TICK_IN: [f64; 3] = [0.84, 0.9, 0.94];
    /// The hand's ends, as shares of the radius: clear of the flash and of the ticks, so
    /// moving it never touches either.
    const HAND: (f64, f64) = (0.4, 0.8);
    /// The flash's radius, as a share of the dial's.
    const FLASH_R: f64 = 0.3;
    /// The tenths' labels: their middles' distance from the dial's middle and their
    /// height, as shares of the radius.
    const LABEL_AT: f64 = 1.13;
    const LABEL_H: f64 = 0.11;
    /// The rate and missed-frames digits' height, as a share of the radius, and their
    /// top below the dial's middle.
    const DIGITS_H: f64 = 0.13;
    const DIGITS_TOP: f64 = 1.28;

    /// One frame's moving parts.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct SyncFrame {
        /// The hand's turn, 0 … 1 (0: pointing up, at 0).
        pub turn: f64,
        /// Shown in the digits: measured refresh rate, Hz, and missed frames.
        pub hz: u32,
        pub missed: u32,
        /// The start of a second: the middle flashes white while the beep plays.
        pub flash: bool,
        /// Where the hand was when Space was last pressed (a turn, 0 … 1): a red ghost
        /// of it stays there, one at a time, with its reading.
        pub ghost: Option<f64>,
        /// How far the click is moved from the second, seconds (−0.5 … 0.5; earlier when
        /// negative): to cancel a delay already measured. A green ghost marks it, with
        /// its value, when it isn't 0.
        pub offset: f64,
    }

    /// A hand's turn (0 … 1) as a reading, seconds: after the second up to half way
    /// round (late, positive), before it from there on (early, negative).
    pub fn reading(turn: f64) -> f64 {
        if turn > 0.5 { turn - 1.0 } else { turn }
    }

    /// A reading as shown: sign and hundredths (`+0.12`, `−0.04` written `-0.04`).
    pub fn reading_text(secs: f64) -> String {
        format!("{secs:+.2}")
    }

    /// A rectangle to fill with a color (RGB).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Fill {
        pub rect: IRect,
        pub rgb: [u8; 3],
    }

    const WHITE: [u8; 3] = [255, 255, 255];
    const BLACK: [u8; 3] = [0, 0, 0];
    /// Missed frames show amber, so they stand out from the rate.
    const AMBER: [u8; 3] = [241, 194, 27];
    /// The ghost of the hand where Space was pressed.
    const RED: [u8; 3] = [218, 30, 40];
    /// The ghost marking the click's offset.
    const GREEN: [u8; 3] = [36, 161, 72];

    /// A reading's height, as a share of the dial's radius.
    const READING_H: f64 = 0.09;
    /// Each reading's box: as wide as `+0.00` and a margin, its middle this far above (the
    /// offset) or below (the ghost) the dial's middle, shares of the radius; inside the
    /// flash, clear of the hand.
    const READING_FROM_MIDDLE: f64 = 0.12;

    /// Where the offset's reading goes (above the middle) and the ghost's (below).
    fn label_boxes(w: u32, h: u32) -> (IRect, IRect) {
        let (cx, cy, r) = dial(w, h);
        let lh = ((r * READING_H) as i32).max(8);
        let bw = text_width("+0.00", lh) + lh / 2;
        let bh = lh + lh / 2;
        let at = |dy: f64| IRect::new(cx as i32 - bw / 2, (cy + dy * r) as i32 - bh / 2, bw, bh);
        (at(-READING_FROM_MIDDLE), at(READING_FROM_MIDDLE))
    }

    /// How wide `text` is in seven-segment characters `h` tall.
    fn text_width(text: &str, h: i32) -> i32 {
        text.chars().map(|c| char_advance(c, h)).sum::<i32>() - h / 4
    }

    /// How far a character moves the pen: a digit or sign a cell, the point less.
    fn char_advance(c: char, h: i32) -> i32 {
        if c == '.' { h / 3 } else { h / 2 + h / 4 }
    }

    /// `text` (digits, `+`, `-`, `.`) as seven-segment rectangles, centered in `bx`.
    fn centered_text(text: &str, bx: IRect) -> Vec<IRect> {
        let h = bx.h * 2 / 3;
        let mut x = bx.x + (bx.w - text_width(text, h)) / 2;
        let y = bx.y + (bx.h - h) / 2;
        let (w, t) = (h / 2, (h / 10).max(2));
        let mut out = Vec::new();
        for c in text.chars() {
            match c {
                '0'..='9' => out.extend(number(c as u32 - '0' as u32, 1, x, y, h)),
                '+' => {
                    out.push(IRect::new(x, y + h / 2 - t / 2, w, t));
                    out.push(IRect::new(x + w / 2 - t / 2, y + h / 4, t, h / 2));
                }
                '-' => out.push(IRect::new(x, y + h / 2 - t / 2, w, t)),
                '.' => out.push(IRect::new(x, y + h - t, t, t)),
                _ => {}
            }
            x += char_advance(c, h);
        }
        out
    }

    /// The four sides of the white edge.
    pub fn edges(w: u32, h: u32) -> [IRect; 4] {
        let (w, h) = (w as i32, h as i32);
        let t = EDGE.min(w).min(h);
        [
            IRect::new(0, 0, w, t),
            IRect::new(0, h - t, w, t),
            IRect::new(0, 0, t, h),
            IRect::new(w - t, 0, t, h),
        ]
    }

    /// The dial's middle and radius, pixels.
    fn dial(w: u32, h: u32) -> (f64, f64, f64) {
        let r = f64::from(w.min(h)) * RADIUS;
        (f64::from(w) / 2.0, f64::from(h) * CENTER_Y, r)
    }

    /// A stroke's thickness: a 120th of the radius, at least two pixels.
    fn stroke(r: f64) -> i32 {
        ((r / 120.0).round() as i32).max(2)
    }

    /// Squares `size` wide along the line from the middle at `turn`, from `from` to `to`
    /// (shares of the radius): a radial line of rectangles.
    fn radial(w: u32, h: u32, turn: f64, from: f64, to: f64, size: i32) -> Vec<IRect> {
        let (cx, cy, r) = dial(w, h);
        let (dx, dy) = ((turn * TAU).sin(), -(turn * TAU).cos());
        let len = (to - from) * r;
        let step = (f64::from(size) / 2.0).max(1.0);
        let n = (len / step).ceil() as i32;
        (0..=n)
            .map(|i| {
                let d = from * r + (f64::from(i) * step).min(len);
                let (x, y) = (cx + dx * d, cy + dy * d);
                IRect::new(
                    (x - f64::from(size) / 2.0).round() as i32,
                    (y - f64::from(size) / 2.0).round() as i32,
                    size,
                    size,
                )
            })
            .collect()
    }

    /// The flash: a disc in the dial's middle, as one-pixel rows.
    fn flash_rows(w: u32, h: u32) -> Vec<IRect> {
        let (cx, cy, r) = dial(w, h);
        let fr = r * FLASH_R;
        let n = fr.ceil() as i32;
        (-n..n)
            .filter_map(|dy| {
                // The row's middle, and the disc's half width there.
                let y = f64::from(dy) + 0.5;
                let half = (fr * fr - y * y).max(0.0).sqrt();
                let x0 = (cx - half).round() as i32;
                let x1 = (cx + half).round() as i32;
                (x1 > x0).then(|| IRect::new(x0, cy as i32 + dy, x1 - x0, 1))
            })
            .collect()
    }

    /// The hand's squares at `turn`.
    fn hand(w: u32, h: u32, turn: f64) -> Vec<IRect> {
        let size = stroke(dial(w, h).2) * 3;
        radial(w, h, turn, HAND.0, HAND.1, size)
    }

    /// Where the rate and missed-frames digits go: their top and height, and the left
    /// edges of the rate and the count.
    fn digits(w: u32, h: u32) -> (IRect, i32, i32) {
        let (cx, cy, r) = dial(w, h);
        let dh = ((r * DIGITS_H) as i32).max(10);
        let top = (cy + r * DIGITS_TOP) as i32;
        let dw = dh / 2 + dh / 4;
        // Three digits, a gap of two, four digits: centered under the dial.
        let total = 9 * dw;
        let left = cx as i32 - total / 2;
        let band = IRect::new(left, top, total, dh);
        (band, left, left + 5 * dw)
    }

    /// The dial: its ticks (tenths longest, then half tenths, then hundredths) and the
    /// tenths' labels, 0 … 9.
    fn dial_marks(w: u32, h: u32) -> Vec<IRect> {
        let t = stroke(dial(w, h).2);
        let mut out = Vec::new();
        for k in 0..TICKS {
            let turn = f64::from(k) / f64::from(TICKS);
            let (from, size) = if k % 10 == 0 {
                (TICK_IN[0], t * 2)
            } else if k % 5 == 0 {
                (TICK_IN[1], t * 3 / 2)
            } else {
                (TICK_IN[2], t)
            };
            out.extend(radial(w, h, turn, from, 1.0, size));
        }
        let (cx, cy, r) = dial(w, h);
        let lh = ((r * LABEL_H) as i32).max(8);
        for k in 0..10 {
            let a = f64::from(k) / 10.0 * TAU;
            let (x, y) = (cx + a.sin() * r * LABEL_AT, cy - a.cos() * r * LABEL_AT);
            out.extend(number(k, 1, x as i32 - lh / 4, y as i32 - lh / 2, lh));
        }
        out
    }

    /// How long after its vertical blank a frame drawn in a window shows, in refresh
    /// periods, at the screen's middle (where the flash is).
    ///
    /// Windows' compositor shows a window's drawing at the second refresh after it (two
    /// periods), and the picture is sent top to bottom (half a period more to reach the
    /// middle).
    pub const SHOWS_AFTER_PERIODS: f64 = 2.5;

    /// Of a sample: how early a moment may land and still count as that sample.
    const SAMPLE_TOLERANCE: f64 = 1e-6;

    /// The moment a frame drawn now is seen, as seconds since the pattern's clock
    /// started.
    ///
    /// `now` plus [`SHOWS_AFTER_PERIODS`] of the refresh `period` (seconds). The picture
    /// is drawn for that moment, so the flash is seen on the second, as the click is
    /// heard ([`click_value`]).
    pub fn seen_at(now: f64, period: f64) -> f64 {
        now + SHOWS_AFTER_PERIODS * period
    }

    /// The click's sample for an audio frame heard `t` seconds after the pattern's clock
    /// started: the click (`click`, at `rate` Hz) starts on the first frame of each
    /// whole second; silence otherwise.
    pub fn click_value(t: f64, click: &[f32], rate: u32) -> f32 {
        if t < 0.0 {
            return 0.0;
        }
        // A hair added: a sample's own moment, as floating point gives it, can land a
        // whisker before it.
        let i = ((t - t.floor()) * f64::from(rate) + SAMPLE_TOLERANCE) as usize;
        click.get(i).copied().unwrap_or(0.0)
    }

    /// Where frame `frame` is, `t` seconds in.
    pub fn layout(_frame: u64, t: f64, hz: u32, missed: u32, _w: u32, _h: u32) -> SyncFrame {
        SyncFrame {
            turn: t.fract(),
            hz,
            missed,
            flash: t.fract() < FLASH_SECS,
            ghost: None,
            offset: 0.0,
        }
    }

    /// What to draw to go from `prev` (or a fresh screen) to `now`.
    ///
    /// The old hand blacked out and the new one drawn, the flash on or off, and the
    /// digits redrawn when they changed. A fresh screen gets the edge and the dial too;
    /// nothing after touches them.
    pub fn fills(prev: Option<&SyncFrame>, now: &SyncFrame, w: u32, h: u32) -> Vec<Fill> {
        let (band, rate_left, missed_left) = digits(w, h);
        let mut out = Vec::new();
        let fill = |rect, rgb| Fill { rect, rgb };
        match prev {
            None => {
                out.push(fill(
                    IRect::new(EDGE, EDGE, w as i32 - 2 * EDGE, h as i32 - 2 * EDGE),
                    BLACK,
                ));
                out.extend(edges(w, h).map(|r| fill(r, WHITE)));
                out.extend(dial_marks(w, h).into_iter().map(|r| fill(r, WHITE)));
            }
            Some(p) => {
                out.extend(hand(w, h, p.turn).into_iter().map(|r| fill(r, BLACK)));
                // The ghost moved: the old one goes; the offset's likewise.
                if let Some(g) = p.ghost.filter(|g| Some(*g) != now.ghost) {
                    out.extend(hand(w, h, g).into_iter().map(|r| fill(r, BLACK)));
                }
                if p.offset != now.offset && p.offset != 0.0 {
                    out.extend(
                        hand(w, h, p.offset.rem_euclid(1.0))
                            .into_iter()
                            .map(|r| fill(r, BLACK)),
                    );
                }
                if p.flash && !now.flash {
                    out.extend(flash_rows(w, h).into_iter().map(|r| fill(r, BLACK)));
                }
            }
        }
        if now.flash {
            out.extend(flash_rows(w, h).into_iter().map(|r| fill(r, WHITE)));
        }
        // The ghosts each frame (the hand's erasing may cross them), under the hand.
        if now.offset != 0.0 {
            out.extend(
                hand(w, h, now.offset.rem_euclid(1.0))
                    .into_iter()
                    .map(|r| fill(r, GREEN)),
            );
        }
        if let Some(g) = now.ghost {
            out.extend(hand(w, h, g).into_iter().map(|r| fill(r, RED)));
        }
        out.extend(hand(w, h, now.turn).into_iter().map(|r| fill(r, WHITE)));
        // Their readings in the middle: the offset above, the ghost below (not while
        // the middle flashes; drawn again after).
        if !now.flash {
            let (above, below) = label_boxes(w, h);
            for (bx, text, rgb) in [
                (
                    above,
                    (now.offset != 0.0).then(|| reading_text(now.offset)),
                    GREEN,
                ),
                (below, now.ghost.map(|g| reading_text(reading(g))), RED),
            ] {
                out.push(fill(bx, BLACK));
                if let Some(text) = text {
                    out.extend(centered_text(&text, bx).into_iter().map(|r| fill(r, rgb)));
                }
            }
        }
        if prev.is_none_or(|p| (p.hz, p.missed) != (now.hz, now.missed)) {
            if prev.is_some() {
                out.push(fill(band, BLACK));
            }
            out.extend(number(now.hz, 3, rate_left, band.y, band.h).map(|r| fill(r, WHITE)));
            let color = if now.missed > 0 { AMBER } else { WHITE };
            out.extend(number(now.missed, 4, missed_left, band.y, band.h).map(|r| fill(r, color)));
        }
        out
    }

    /// Segments a–g of each digit: a top, b top right, c bottom right, d bottom,
    /// e bottom left, f top left, g middle.
    const SEGMENTS: [u8; 10] = [
        0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111,
        0b1111111, 0b1101111,
    ];

    /// `value` as `digits` seven-segment digits (the last ones if longer), from (x, y),
    /// `h` tall.
    fn number(value: u32, digits: usize, x: i32, y: i32, h: i32) -> impl Iterator<Item = IRect> {
        let text = format!("{value:0digits$}");
        let text: Vec<u8> = text
            .bytes()
            .skip(text.len().saturating_sub(digits))
            .collect();
        let w = h / 2;
        let t = (h / 10).max(2);
        text.into_iter().enumerate().flat_map(move |(i, b)| {
            let dx = x + i as i32 * (w + w / 2);
            let bits = SEGMENTS[usize::from(b - b'0')];
            let half = h / 2;
            let seg = [
                IRect::new(dx, y, w, t),
                IRect::new(dx + w - t, y, t, half),
                IRect::new(dx + w - t, y + half, t, h - half),
                IRect::new(dx, y + h - t, w, t),
                IRect::new(dx, y + half, t, h - half),
                IRect::new(dx, y, t, half),
                IRect::new(dx, y + half - t / 2, w, t),
            ];
            (0..7)
                .filter(move |s| bits & (1 << s) != 0)
                .map(move |s| seg[s])
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const SIZES: [(u32, u32); 3] = [(1920, 1080), (1080, 1920), (1280, 1024)];

        #[test]
        fn the_hand_turns_once_a_second_from_zero_at_the_top() {
            for (w, h) in SIZES {
                let (cx, cy, _) = dial(w, h);
                let tip = |t: f64| *hand(w, h, layout(0, t, 60, 0, w, h).turn).last().unwrap();
                let up = tip(3.0);
                assert!((f64::from(up.x + up.w / 2) - cx).abs() <= 2.0 && f64::from(up.y) < cy);
                let right = tip(3.25);
                assert!(
                    f64::from(right.x) > cx && (f64::from(right.y + right.h / 2) - cy).abs() <= 2.0
                );
                assert_eq!(tip(0.5), tip(7.5), "once a second");
            }
        }

        #[test]
        fn each_second_starts_with_the_flash() {
            assert!(layout(0, 3.01, 60, 0, 1920, 1080).flash);
            assert!(!layout(0, 3.07, 60, 0, 1920, 1080).flash);
            let on = layout(0, 3.01, 60, 0, 1920, 1080);
            let off = layout(0, 3.07, 60, 0, 1920, 1080);
            let disc = flash_rows(1920, 1080);
            let has =
                |fills: &[Fill], rgb| disc.iter().all(|&rect| fills.contains(&Fill { rect, rgb }));
            assert!(has(&fills(Some(&off), &on, 1920, 1080), WHITE));
            assert!(has(&fills(Some(&on), &off, 1920, 1080), BLACK));
            // A disc: as wide as it's tall, its middle row the widest.
            let tall = disc.len() as i32;
            let wide = disc.iter().map(|r| r.w).max().unwrap();
            assert!((tall - wide).abs() <= 2, "{tall} × {wide}");
            assert!(disc[0].w < wide / 2, "rounded at the top");
        }

        #[test]
        fn moving_the_hand_never_touches_the_dial_the_flash_or_the_edge() {
            for (w, h) in SIZES {
                let marks = dial_marks(w, h);
                let flash = flash_rows(w, h);
                let mut prev = layout(0, 0.0, 60, 0, w, h);
                for i in 1..200 {
                    let now = layout(i, f64::from(i as u32) * 0.0173, 60, 0, w, h);
                    for r in hand(w, h, now.turn) {
                        assert!(
                            r.x >= EDGE
                                && r.y >= EDGE
                                && r.right() <= w as i32 - EDGE
                                && r.bottom() <= h as i32 - EDGE
                        );
                        assert!(
                            flash.iter().all(|f| r.intersect(f).is_none()),
                            "{w}×{h}: hand over the flash"
                        );
                    }
                    for f in fills(Some(&prev), &now, w, h) {
                        if f.rgb == BLACK && !flash.contains(&f.rect) && f.rect != digits(w, h).0 {
                            assert!(
                                marks.iter().all(|m| m.intersect(&f.rect).is_none()),
                                "{w}×{h}: erasing the hand hits the dial"
                            );
                        }
                    }
                    prev = now;
                }
            }
        }

        #[test]
        fn the_click_starts_on_the_first_sample_of_each_second() {
            let click = [1.0, 0.5, 0.25];
            let rate = 48_000;
            let at = |s: f64| click_value(s, &click, rate);
            assert_eq!(at(3.0), 1.0);
            assert_eq!(
                at(3.0 + 0.5 / f64::from(rate)),
                1.0,
                "within its first sample"
            );
            assert_eq!(at(3.0 + 1.0 / f64::from(rate)), 0.5);
            assert_eq!(at(3.0 + 3.0 / f64::from(rate)), 0.0, "after it: silence");
            assert_eq!(at(3.0 - 0.5 / f64::from(rate)), 0.0, "just before: silence");
            assert_eq!(at(-0.2), 0.0);
            // The picture is drawn for when it's seen: 2.5 frames after now.
            assert!((seen_at(10.0, 1.0 / 60.0) - (10.0 + 2.5 / 60.0)).abs() < 1e-12);
            // A frame drawn just before its second is seen on it: the flash is in it.
            let t = seen_at(4.0 - 2.5 / 60.0, 1.0 / 60.0);
            assert!(layout(0, t, 60, 0, 1920, 1080).flash);
        }

        #[test]
        fn space_leaves_one_red_ghost_of_the_hand() {
            let (w, h) = (1920, 1080);
            let mut a = layout(0, 0.3, 60, 0, w, h);
            a.ghost = Some(0.25);
            let first = fills(None, &a, w, h);
            // The ghost's squares (its reading in the middle is red too).
            let ghost = hand(w, h, 0.25);
            let red = |f: &[Fill]| {
                f.iter()
                    .filter(|x| x.rgb == RED && ghost.contains(&x.rect))
                    .count()
            };
            assert_eq!(red(&first), ghost.len());
            // The next frame keeps it; a new press moves it, the old one erased.
            let mut b = layout(1, 0.31, 60, 0, w, h);
            b.ghost = a.ghost;
            assert_eq!(red(&fills(Some(&a), &b, w, h)), ghost.len());
            let mut c = layout(2, 0.32, 60, 0, w, h);
            c.ghost = Some(0.6);
            let moved = fills(Some(&b), &c, w, h);
            for r in hand(w, h, 0.25) {
                assert!(moved.contains(&Fill {
                    rect: r,
                    rgb: BLACK
                }));
            }
            for r in hand(w, h, 0.6) {
                assert!(moved.contains(&Fill { rect: r, rgb: RED }));
            }
            // The hand is drawn over the ghost.
            let moved_ghost = hand(w, h, 0.6);
            let last_red = moved
                .iter()
                .rposition(|f| f.rgb == RED && moved_ghost.contains(&f.rect))
                .unwrap();
            let first_hand = moved
                .iter()
                .position(|f| f.rgb == WHITE && hand(w, h, c.turn).contains(&f.rect))
                .unwrap();
            assert!(last_red < first_hand);
        }

        #[test]
        fn the_ghosts_show_their_readings() {
            assert!((reading(0.12) - 0.12).abs() < 1e-9);
            assert!(
                (reading(0.96) + 0.04).abs() < 1e-9,
                "before the second: early"
            );
            assert_eq!(reading_text(0.12), "+0.12");
            assert_eq!(reading_text(-0.04), "-0.04");
            let (w, h) = (1920, 1080);
            let mut m = layout(0, 0.3, 60, 0, w, h);
            m.ghost = Some(0.12);
            m.offset = -0.05;
            let f = fills(None, &m, w, h);
            let green: Vec<IRect> = f
                .iter()
                .filter(|x| x.rgb == GREEN)
                .map(|x| x.rect)
                .collect();
            // The offset's ghost at −0.05 (0.95 round), and its reading above the middle.
            for r in hand(w, h, 0.95) {
                assert!(green.contains(&r));
            }
            let (above, below) = label_boxes(w, h);
            assert!(green.iter().any(|r| above.contains(r.x, r.y)));
            assert!(
                f.iter()
                    .any(|x| x.rgb == RED && below.contains(x.rect.x, x.rect.y))
            );
            // Both boxes inside the flash, clear of the hand and each other.
            let flash = flash_rows(w, h);
            let disc_top = flash.first().unwrap().y;
            let disc_bottom = flash.last().unwrap().bottom();
            for b in [above, below] {
                assert!(b.y >= disc_top && b.bottom() <= disc_bottom, "{b:?}");
                for turn in [0.0, 0.25, 0.5, 0.75] {
                    assert!(hand(w, h, turn).iter().all(|r| r.intersect(&b).is_none()));
                }
            }
            assert!(above.intersect(&below).is_none());
            // No offset: no green.
            m.offset = 0.0;
            assert!(fills(None, &m, w, h).iter().all(|x| x.rgb != GREEN));
        }

        #[test]
        fn digits_draw_the_right_segments() {
            assert_eq!(number(8, 1, 0, 0, 40).count(), 7);
            assert_eq!(number(1, 1, 0, 0, 40).count(), 2);
            assert_eq!(number(144, 3, 0, 0, 40).count(), 10);
            assert_eq!(
                number(12345, 3, 0, 0, 40).count(),
                number(345, 3, 0, 0, 40).count()
            );
        }

        #[test]
        fn the_dial_is_in_the_middle_with_the_numbers_under_it() {
            for (w, h) in SIZES {
                let (cx, cy, r) = dial(w, h);
                assert_eq!((cx, cy), (f64::from(w) / 2.0, f64::from(h) / 2.0));
                let lowest_label = cy + r * (LABEL_AT + LABEL_H / 2.0);
                assert!(f64::from(digits(w, h).0.y) > lowest_label, "{w}×{h}");
            }
        }

        #[test]
        fn everything_fits_on_the_screen() {
            for (w, h) in SIZES {
                for f in fills(None, &layout(0, 0.3, 144, 1234, w, h), w, h) {
                    let r = f.rect;
                    assert!(
                        r.x >= 0 && r.y >= 0 && r.right() <= w as i32 && r.bottom() <= h as i32,
                        "{w}×{h}: {r:?}"
                    );
                }
            }
        }
    }
}

/// One step of a crossfade: `out` = `from` × (1 − `t`) + `to` × `t`, byte by byte
/// (BGRA or RGBA alike). `t` runs 0 → 1. Buffers of different sizes leave `out` as `to`.
pub fn crossfade(from: &[u8], to: &[u8], t: f32, out: &mut Vec<u8>) {
    out.clear();
    if from.len() != to.len() {
        out.extend_from_slice(to);
        return;
    }
    // In 1/256ths: whole-number maths, fast enough for a 4K screen many times a second.
    let k = (t.clamp(0.0, 1.0) * 256.0) as u32;
    out.extend(
        from.iter()
            .zip(to)
            .map(|(&a, &b)| ((u32::from(a) * (256 - k) + u32::from(b) * k) >> 8) as u8),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossfade_runs_from_one_to_the_other() {
        let (a, b) = ([0u8, 100, 255, 255], [200u8, 100, 55, 255]);
        let mut out = Vec::new();
        crossfade(&a, &b, 0.0, &mut out);
        assert_eq!(out, a);
        crossfade(&a, &b, 1.0, &mut out);
        assert_eq!(out, b);
        crossfade(&a, &b, 0.5, &mut out);
        assert_eq!(out, [100, 100, 155, 255]);
        crossfade(&a, &b[..2], 0.5, &mut out);
        assert_eq!(out, b[..2]);
    }

    #[test]
    fn find_mouse_arrow_is_in_the_pointers_colours_and_premultiplied() {
        let (w, h, buf) = find_mouse_arrow(95, crate::pointer::PointerColours::default());
        assert_eq!(buf.len(), (w * h * 4) as usize);
        assert!(h >= 95 && w < h);
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        let (pad, unit) = (ARROW_PAD, 5);
        // Inside the arrow's body: opaque black.
        assert_eq!(at(pad + 2 * unit, pad + 9 * unit), [0, 0, 0, 255]);
        // On its left edge: white.
        assert!(at(pad, pad + 8 * unit)[0] > 200);
        // Beyond its right side and the corners: clear.
        assert_eq!(at(w - 1, 0)[3], 0);
        assert_eq!(at(0, h - 1)[3], 0);
        assert!(
            buf.chunks(4)
                .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3])
        );
        // Another pointer's colours: its fill inside (BGRA), its edge on the side.
        let colours = crate::pointer::PointerColours {
            fill: [200, 30, 120],
            edge: [0, 0, 255],
        };
        let (w2, _, buf) = find_mouse_arrow(95, colours);
        let at = |x: u32, y: u32| {
            let i = ((y * w2 + x) * 4) as usize;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        assert_eq!(at(pad + 2 * unit, pad + 9 * unit), [120, 30, 200, 255]);
        let side = at(pad, pad + 8 * unit);
        assert!(side[0] > 200 && side[2] < 40);
    }

    fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    }

    #[test]
    fn solids() {
        let b = render(Pattern::Black, 4, 2);
        assert_eq!(px(&b, 4, 3, 1), [0, 0, 0, 255]); // BGRA
        let g = render(Pattern::Gray50, 4, 2);
        assert_eq!(px(&g, 4, 0, 0), [128, 128, 128, 255]);
    }

    #[test]
    fn smpte_bars_cover_the_screen_in_four_rows() {
        let bars = smpte_bars();
        let area: f64 = bars.iter().map(|b| b.w * b.h).sum();
        assert!((area - 1.0).abs() < 1e-9, "{area}");
        for row in [0.0, 7.0 / 12.0, 8.0 / 12.0, 9.0 / 12.0] {
            let width: f64 = bars
                .iter()
                .filter(|b| (b.y - row).abs() < 1e-9)
                .map(|b| b.w)
                .sum();
            assert!((width - 1.0).abs() < 1e-9, "row at {row}: {width}");
        }
        // 1920×1080: 40 % grey sides 240 px wide, then the 75 % bars; BGRA.
        let (w, h) = (1920u32, 1080u32);
        let p = render(Pattern::ColorBars, w, h);
        assert_eq!(px(&p, w, 100, 100), [102, 102, 102, 255]);
        assert_eq!(px(&p, w, 300, 100), [191, 191, 191, 255]); // 75 % white
        assert_eq!(px(&p, w, 1600, 100), [191, 0, 0, 255]); // 75 % blue
        assert_eq!(px(&p, w, 100, 680), [255, 255, 0, 255]); // 100 % cyan
        assert_eq!(px(&p, w, 1800, 780), [0, 0, 255, 255]); // 100 % red
        assert_eq!(px(&p, w, 100, 1000), [38, 38, 38, 255]); // 15 % grey
        // The ramp: dark at its left, light at its right.
        assert!(px(&p, w, 250, 780)[0] < 10 && px(&p, w, 1670, 780)[0] > 245);
    }

    #[test]
    fn checkerboard_squares_are_the_grids_and_named() {
        // 2400×1500 is the Grid's own shape: its squares are 100 px there.
        assert!((checker_side(2400, 1500) - 100.0).abs() < 1e-9);
        assert!((checker_side(1920, 1080) - 72.0).abs() < 1e-9);
        let (w, h) = (1920u32, 1080u32);
        let c = render(Pattern::Checkerboard, w, h);
        // The squares start at the top-left corner: A1 light, the next one along dark.
        let [lr, ..] = CHECKER_LIGHT;
        let [dr, ..] = CHECKER_DARK;
        assert_eq!(px(&c, w, 2, 2)[2], lr);
        assert_eq!(px(&c, w, 74, 2)[2], dr);
        assert_eq!(px(&c, w, 74, 74)[2], lr);
        // Some name was drawn (black) in a square's middle.
        assert!(c.chunks_exact(4).any(|p| p[..3] == [0, 0, 0]));
        assert_eq!(checker_name(0, 0), "A1");
        assert_eq!(checker_name(1, 11), "B12");
        assert_eq!(checker_name(26, 0), "AA1");
        // Every letter has segments.
        for ch in 'A'..='Z' {
            assert!(
                !seven_segment_text(&ch.to_string(), 50, 50, 20).is_empty(),
                "{ch}"
            );
        }
    }

    #[test]
    fn the_grid_edge_goes_behind() {
        // 4×3, black, with one gray pixel on the top edge.
        let mut px4 = vec![0u8; 4 * 3 * 4];
        px4[4..8].copy_from_slice(&[122, 122, 122, 255]);
        edge_behind(&mut px4, 4, 3, 1);
        assert_eq!(px(&px4, 4, 0, 0)[0], 255, "black edge turns white");
        assert_eq!(px(&px4, 4, 1, 0)[0], 122, "a line at the edge stays on top");
        assert_eq!(px(&px4, 4, 1, 1)[0], 0, "the middle is untouched");
        assert_eq!(px(&px4, 4, 3, 2)[0], 255);
    }

    #[test]
    fn grid_has_edges() {
        let g = render(Pattern::Grid, 160, 90);
        assert_eq!(px(&g, 160, 10, 10)[0], 255);
        assert_eq!(px(&g, 160, 15, 15)[0], 0);
        assert_eq!(px(&g, 160, 159, 89)[0], 255);
    }

    #[test]
    fn stepping_wraps() {
        let first = Pattern::ALL[0];
        let last = Pattern::ALL[Pattern::ALL.len() - 1];
        assert_eq!(first.step(false, &[]), last);
        assert_eq!(last.step(true, &[]), first);
        // Each one leads to the next in the picker's order.
        for pair in Pattern::ALL.windows(2) {
            assert_eq!(pair[0].step(true, &[]), pair[1]);
            assert_eq!(pair[1].step(false, &[]), pair[0]);
        }
        // Your own come after the built-in ones, in their order, then back to the first.
        assert_eq!(last.step(true, &[7, 12]), Pattern::Extra(7));
        assert_eq!(Pattern::Extra(7).step(true, &[7, 12]), Pattern::Extra(12));
        assert_eq!(Pattern::Extra(12).step(true, &[7, 12]), first);
        assert_eq!(first.step(false, &[7, 12]), Pattern::Extra(12));
        // Names and numbers.
        assert_eq!(Pattern::Extra(7).name(), "07");
        assert_eq!(Pattern::from_name("07"), Some(Pattern::Extra(7)));
        assert_eq!(
            Pattern::from_name("06"),
            None,
            "built-in ones aren't by number"
        );
        assert_eq!(Pattern::from_name("7"), None);
        assert_eq!(Pattern::from_name("+7"), None);
        assert_eq!(Pattern::from_number(42), Some(Pattern::Extra(42)));
        assert_eq!(Pattern::from_number(101), None);
    }

    #[test]
    fn numbers_are_unique_and_round_trip_whatever_the_order() {
        for p in Pattern::ALL {
            assert_eq!(Pattern::from_number(p.number()), Some(p), "{p:?}");
            assert_eq!(Pattern::from_name(&p.name()), Some(p), "{p:?}");
            assert!(
                !EXTRA_NUMBERS.contains(&p.number()),
                "{p:?} would take one of your own patterns' numbers"
            );
        }
        // The shipped files are named by these.
        assert_eq!(Pattern::Sync.number(), 0);
        assert_eq!(Pattern::Grid.number(), 1);
        assert_eq!(Pattern::Gray50.number(), 5);
        assert_eq!(Pattern::Checkerboard.number(), 6);
    }

    #[test]
    fn noise_frames_differ_and_repeat_exactly() {
        let (w, h) = (64u32, 32u32);
        let frame = |n| {
            let mut buf = vec![0u8; (w * h * 4) as usize];
            noise(&mut buf, noise_seed(n));
            buf
        };
        let (a, b) = (frame(1), frame(2));
        let differ = a
            .chunks_exact(4)
            .zip(b.chunks_exact(4))
            .filter(|(x, y)| x != y)
            .count();
        let px = (w * h) as usize;
        assert!(
            differ > px / 3 && differ < px * 2 / 3,
            "next frames share about half their dots by chance, not all: {differ} of {px}"
        );
        assert_eq!(frame(1), a, "a frame is the same each time it's drawn");
    }

    #[test]
    fn noise_is_black_and_white_about_half_each_and_opaque() {
        let (w, h) = (97, 53);
        let n = render(Pattern::Noise, w, h);
        assert_eq!(n.len(), (w * h * 4) as usize);
        let mut white = 0;
        for p in n.chunks_exact(4) {
            assert_eq!(p[3], 255, "opaque");
            assert!(p[..3] == [0, 0, 0] || p[..3] == [255, 255, 255], "{p:?}");
            if p[0] == 255 {
                white += 1;
            }
        }
        let share = f64::from(white) / f64::from(w * h);
        assert!((0.45..0.55).contains(&share), "{share:.3} white");
        assert_eq!(n, render(Pattern::Noise, w, h), "the same each time");
        // Not a repeating stripe: rows differ.
        let row = (w * 4) as usize;
        assert_ne!(n[..row], n[row..2 * row]);
    }

    #[test]
    fn old_names_read_as_today_s_patterns() {
        for gone in [
            "red",
            "green",
            "blue",
            "gradient",
            "gradient_vertical",
            "image",
        ] {
            assert_eq!(Pattern::from_name(gone), None, "{gone}");
        }
        for p in Pattern::ALL {
            assert_eq!(Pattern::from_name(&p.name()), Some(p));
        }
    }

    #[test]
    fn the_blend_ramp_runs_across_the_overlap_only() {
        let (w, h) = (100u32, 10u32);
        let mut pixels = render(Pattern::Checkerboard, w, h);
        let before = pixels.clone();
        // A side-by-side overlap 20 px wide: black at its left, white at its right.
        let band = crate::model::IRect::new(40, 0, 20, 10);
        blend_ramp(&mut pixels, w, band, true);
        assert_eq!(px(&pixels, w, 40, 5)[0], 0);
        assert_eq!(px(&pixels, w, 59, 5)[0], 255);
        let mid = px(&pixels, w, 50, 5)[0];
        assert!((100..160).contains(&mid), "{mid}: halfway grey");
        // Outside the band, the pattern as it was.
        for x in (0..40).chain(60..100) {
            assert_eq!(px(&pixels, w, x, 5), px(&before, w, x, 5));
        }
        // Stacked projectors: top to bottom.
        let mut tall = render(Pattern::Checkerboard, 10, 100);
        blend_ramp(
            &mut tall,
            10,
            crate::model::IRect::new(0, 40, 10, 20),
            false,
        );
        assert_eq!(px(&tall, 10, 5, 40)[0], 0);
        assert_eq!(px(&tall, 10, 5, 59)[0], 255);
    }

    #[test]
    fn image_fits() {
        // 2×1 picture: left red, right blue (RGBA).
        let src = [255, 0, 0, 255, 0, 0, 255, 255];
        // Fit into 4×4: scaled ×2 → 4×2 band in the middle rows.
        let f = compose_image(&src, 2, 1, 4, 4, ImageFit::Fit);
        assert_eq!(px(&f, 4, 0, 0), [0, 0, 0, 255]);
        assert_eq!(px(&f, 4, 0, 1), [0, 0, 255, 255]);
        assert_eq!(px(&f, 4, 3, 2), [255, 0, 0, 255]);
        // Cover: scaled ×4 → 8×4, cropped to the middle: left half red, right blue.
        let c = compose_image(&src, 2, 1, 4, 4, ImageFit::Cover);
        assert_eq!(px(&c, 4, 1, 0), [0, 0, 255, 255]);
        assert_eq!(px(&c, 4, 2, 3), [255, 0, 0, 255]);
        // Tile: repeats at 1:1, one copy centred (red at x 1, blue at x 2), the others
        // around it.
        let t = compose_image(&src, 2, 1, 4, 2, ImageFit::Tile);
        assert_eq!(px(&t, 4, 1, 1), [0, 0, 255, 255]);
        assert_eq!(px(&t, 4, 2, 1), [255, 0, 0, 255]);
        assert_eq!(px(&t, 4, 0, 0), [255, 0, 0, 255]);
        // Stretch: fills the screen either way.
        let st = compose_image(&src, 2, 1, 4, 4, ImageFit::Stretch);
        assert_eq!(px(&st, 4, 0, 3), [0, 0, 255, 255]);
        assert_eq!(px(&st, 4, 3, 0), [255, 0, 0, 255]);
        // Scaled: half size, Fit's band is half as wide, centred.
        let half = compose_image_scaled(&src, 2, 1, 8, 8, ImageFit::Fit, 0.5);
        assert_eq!(px(&half, 8, 0, 3), [0, 0, 0, 255], "letterboxed left");
        assert_eq!(px(&half, 8, 2, 3), [0, 0, 255, 255], "red from x 2");
        assert_eq!(px(&half, 8, 6, 3), [0, 0, 0, 255], "black again from x 6");
        // Short source: black, no panic.
        assert_eq!(
            px(&compose_image(&[1, 2], 2, 2, 2, 2, ImageFit::Fit), 2, 1, 1),
            [0, 0, 0, 255]
        );
    }

    #[test]
    fn an_offset_moves_the_picture() {
        // 1×1 white on a 4×4 screen, fitted (fills it); moved 2 right: the left half black.
        let white = [255u8, 255, 255, 255];
        let moved = compose_image_placed(
            &white,
            1,
            1,
            4,
            4,
            ImageFit::Stretch,
            1.0,
            (2, 0),
            [0, 0, 0],
        );
        assert_eq!(px(&moved, 4, 0, 0)[0], 0);
        assert_eq!(px(&moved, 4, 3, 0)[0], 255);
        let fitted =
            compose_image_placed(&white, 1, 1, 4, 4, ImageFit::Fit, 1.0, (0, -2), [0, 0, 0]);
        assert_eq!(
            px(&fitted, 4, 0, 3)[0],
            0,
            "moved up: the bottom rows black"
        );
        assert_eq!(px(&fitted, 4, 0, 0)[0], 255);
        assert_eq!(
            compose_image_placed(&white, 1, 1, 4, 4, ImageFit::Cover, 1.0, (0, 0), [0, 0, 0]),
            compose_image_scaled(&white, 1, 1, 4, 4, ImageFit::Cover, 1.0)
        );
        // On a white ground, what's uncovered is white (BGRA).
        let red = [255u8, 0, 0, 255];
        let on_white = compose_image_placed(
            &red,
            1,
            1,
            4,
            4,
            ImageFit::Fit,
            1.0,
            (0, -2),
            [255, 255, 255],
        );
        assert_eq!(px(&on_white, 4, 0, 3), [255, 255, 255, 255]);
        assert_eq!(
            px(&on_white, 4, 0, 0),
            [0, 0, 255, 255],
            "the picture itself"
        );
    }

    #[test]
    fn pictures_turn_clockwise() {
        // 2×1: A then B. A quarter turn: 1×2, A on top; a half turn: B then A.
        let src = [1u8, 1, 1, 1, 2, 2, 2, 2];
        let (q, w, h) = rotate_pixels(&src, 2, 1, 1);
        assert_eq!((w, h), (1, 2));
        assert_eq!((q[0], q[4]), (1, 2));
        let (half, w, h) = rotate_pixels(&src, 2, 1, 2);
        assert_eq!((w, h, half[0], half[4]), (2, 1, 2, 1));
        let (three, w, h) = rotate_pixels(&src, 2, 1, 3);
        assert_eq!((w, h, three[0], three[4]), (1, 2, 2, 1));
        assert_eq!(rotate_pixels(&src, 2, 1, 4).0, src);
    }

    #[test]
    fn pictures_turn_any_angle() {
        // Quarter turns are exact.
        let src = [1u8, 1, 1, 1, 2, 2, 2, 2];
        assert_eq!(rotate_any(&src, 2, 1, 90), rotate_pixels(&src, 2, 1, 1));
        // Mirrored, then turned.
        use crate::settings::MediaFlip;
        let (a, b) = ([1, 1, 1, 1], [2, 2, 2, 2]);
        let two_by_one = [a, b].concat();
        assert_eq!(
            flip_pixels(&two_by_one, 2, 1, MediaFlip::Horizontal),
            [b, a].concat()
        );
        assert_eq!(
            flip_pixels(&two_by_one, 1, 2, MediaFlip::Vertical),
            [b, a].concat()
        );
        assert_eq!(
            flip_pixels(&two_by_one, 2, 1, MediaFlip::Vertical),
            two_by_one
        );
        assert_eq!(flip_pixels(&two_by_one, 2, 1, MediaFlip::None), two_by_one);
        assert_eq!(
            orient(&two_by_one, 2, 1, 0, MediaFlip::Horizontal),
            ([b, a].concat(), 2, 1)
        );
        assert_eq!(
            orient(&src, 2, 1, 90, MediaFlip::None),
            rotate_any(&src, 2, 1, 90)
        );
        assert_eq!(rotate_any(&src, 2, 1, 450), rotate_pixels(&src, 2, 1, 1));
        // 45°: a 10×10 white square fills a box √2 wider, black in its corners and
        // white in the middle.
        let white = vec![255u8; 10 * 10 * 4];
        let (px, w, h) = rotate_any(&white, 10, 10, 45);
        assert_eq!((w, h), (15, 15));
        assert_eq!(px.len(), 15 * 15 * 4);
        assert_eq!(&px[0..4], &[0, 0, 0, 255], "the corner is black");
        let mid = ((7 * 15) + 7) * 4;
        assert_eq!(&px[mid..mid + 4], &[255, 255, 255, 255]);
        let (bw, bh) = rotated_box(16.0, 9.0, 30);
        assert!((bw - (16.0 * 0.866_025 + 9.0 * 0.5)).abs() < 1e-3);
        assert!((bh - (16.0 * 0.5 + 9.0 * 0.866_025)).abs() < 1e-3);
    }
}
