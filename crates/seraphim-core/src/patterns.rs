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
    /// White border, diagonals, a circle and corner squares on black, for geometry and
    /// overscan, with a red crosshair at the middle; on joined projectors with an overlap,
    /// a black-to-white ramp over it that both show ([`blend_ramp`]), to line them up.
    Outline,
    /// Moving: a frame ticker, a sweeping bar and the measured refresh rate and missed
    /// frames ([`motion`]).
    Motion,
}

impl Pattern {
    /// Every pattern, in the order ← → cycles through them.
    pub const ALL: [Pattern; 7] = [
        Pattern::Black,
        Pattern::Gray50,
        Pattern::White,
        Pattern::ColorBars,
        Pattern::Grid,
        Pattern::Outline,
        Pattern::Motion,
    ];

    /// UI text id of the name.
    pub const fn text_id(self) -> &'static str {
        match self {
            Pattern::ColorBars => "pattern-bars",
            Pattern::White => "pattern-white",
            Pattern::Black => "pattern-black",
            Pattern::Gray50 => "pattern-grey",
            Pattern::Grid => "pattern-grid",
            Pattern::Outline => "pattern-outline",
            Pattern::Motion => "pattern-motion",
        }
    }

    /// Its stable name, for files (`show.json`).
    pub const fn name(self) -> &'static str {
        match self {
            Pattern::ColorBars => "color_bars",
            Pattern::White => "white",
            Pattern::Black => "black",
            Pattern::Gray50 => "gray",
            Pattern::Grid => "grid",
            Pattern::Outline => "outline",
            Pattern::Motion => "motion",
        }
    }

    /// The pattern with this [`Pattern::name`]. Blend Check, from before it joined
    /// Outline, reads as Outline; the patterns since removed (Red, Green, Blue, the
    /// gradients, Image) as none.
    pub fn from_name(name: &str) -> Option<Pattern> {
        // Names from before: Blend Check joined Outline; British spellings.
        match name {
            "blend_check" => return Some(Pattern::Outline),
            "colour_bars" => return Some(Pattern::ColorBars),
            "grey" => return Some(Pattern::Gray50),
            _ => {}
        }
        Self::ALL.into_iter().find(|p| p.name() == name)
    }

    /// Position in [`Pattern::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// The next (or previous) pattern, wrapping.
    pub fn step(self, forward: bool) -> Pattern {
        let n = Self::ALL.len();
        let i = self.index();
        Self::ALL[if forward {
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

/// The Outline's crosshair colour.
pub const OUTLINE_CROSS: [u8; 3] = [255, 64, 64];

/// Renders a pattern as top-down BGRA (opaque).
pub fn render(p: Pattern, w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let mut buf = vec![0u8; w * h * 4];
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
        Pattern::Black => Box::new(solid([0, 0, 0])),
        Pattern::Gray50 => Box::new(solid([128, 128, 128])),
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
        // A shape check: the border and diagonals for overscan, and a circle that's round
        // and squares that are square only when the mode's pixels are (no stretching).
        Pattern::Outline => Box::new(move |x, y| {
            let edge = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            // Diagonals: distance from each line, in pixels, under 1.5.
            let (fx, fy, fw, fh) = (x as f64, y as f64, (w - 1) as f64, (h - 1) as f64);
            let len = (fw * fw + fh * fh).sqrt().max(1.0);
            let d1 = (fy * fw - fx * fh).abs() / len;
            let d2 = ((fh - fy) * fw - fx * fh).abs() / len;
            // The circle touches the shorter sides, less a margin.
            let (cx, cy) = (fw / 2.0, fh / 2.0);
            let r = fw.min(fh) / 2.0 - 8.0;
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let ring = (d - r).abs() < 1.5;
            // Squares in the corners, a tenth of the shorter side.
            let side = (fw.min(fh) / 10.0).round().max(4.0);
            let square = |ox: f64, oy: f64| {
                let (dx, dy) = (fx - ox, fy - oy);
                (0.0..=side).contains(&dx)
                    && (0.0..=side).contains(&dy)
                    && (dx < 2.0 || dy < 2.0 || dx > side - 2.0 || dy > side - 2.0)
            };
            let m = 16.0;
            let squares = square(m, m)
                || square(fw - m - side, m)
                || square(m, fh - m - side)
                || square(fw - m - side, fh - m - side);
            // The red crosshair through the middle: lines that must meet straight across
            // a seam.
            let cross = (fx - cx).abs() < 1.5 || (fy - cy).abs() < 1.5;
            if cross {
                OUTLINE_CROSS
            } else if edge || d1 < 1.5 || d2 < 1.5 || ring || squares {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            }
        }),
        // Black with the bar at rest in the middle: what the swatch shows; the window
        // animates it ([`motion`]).
        Pattern::Motion => {
            let m = motion::layout(0, motion::MIDDLE_SECS, 0, 0, w as u32, h as u32);
            let bar = m.bar;
            let edge = motion::EDGE;
            let (wi, hi) = (w as i32, h as i32);
            Box::new(move |x, y| {
                let (x, y) = (x as i32, y as i32);
                let on_edge = x < edge || y < edge || x >= wi - edge || y >= hi - edge;
                if on_edge || (x >= bar.x && x < bar.right() && y >= bar.y && y < bar.bottom()) {
                    [255, 255, 255]
                } else {
                    [0, 0, 0]
                }
            })
        }
    };
    for y in 0..h {
        for x in 0..w {
            put(x, y, pixel(x, y));
        }
    }
    buf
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
    compose_image_placed(src, sw, sh, w, h, fit, scale, (0, 0))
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

/// [`compose_image_scaled`], moved `offset` screen pixels (right, down) from the
/// centre; what's uncovered is black.
#[expect(
    clippy::too_many_arguments,
    reason = "a picture, its size, the screen's, and how it's placed: one call site per use"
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
) -> Vec<u8> {
    let (dx, dy) = (f64::from(offset.0), f64::from(offset.1));
    let scale = crate::video::clamp_scale(scale);
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let (sw, sh) = (sw.max(1) as usize, sh.max(1) as usize);
    let mut out = vec![0u8; w * h * 4];
    for px in out.chunks_exact_mut(4) {
        px[3] = 255;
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

/// Find My Mouse's on-screen ring in a `size`×`size` square: an accent circle with a
/// crosshair in its middle, on clear. Premultiplied BGRA.
pub fn find_mouse_ring(size: u32, rgb: [u8; 3]) -> Vec<u8> {
    let n = size.max(1) as usize;
    let mut out = vec![0u8; n * n * 4];
    let c = (n as f32 - 1.0) / 2.0;
    let thickness = (n as f32 * 0.04).max(2.5);
    let radius = c - thickness;
    // The crosshair: thinner lines through the middle, 45 % of the radius each way.
    let arm = radius * 0.45;
    let line = (thickness * 0.6).max(1.5);
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 - c, y as f32 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let ring = (thickness / 2.0 + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
            let bar = |along: f32, across: f32| {
                let inside = (arm + 0.5 - along.abs()).clamp(0.0, 1.0);
                inside * (line / 2.0 + 0.5 - across.abs()).clamp(0.0, 1.0)
            };
            let cross = bar(dx, dy).max(bar(dy, dx));
            let a = ring.max(cross);
            if a <= 0.0 {
                continue;
            }
            let i = (y * n + x) * 4;
            // Premultiplied.
            let pm = |v: u8| (f32::from(v) * a).round() as u8;
            out[i..i + 4].copy_from_slice(&[
                pm(rgb[2]),
                pm(rgb[1]),
                pm(rgb[0]),
                (a * 255.0).round() as u8,
            ]);
        }
    }
    out
}

/// Paints the Outline's black-to-white ramp over `band` of a `width`-wide picture.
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

/// The Motion pattern: what each frame draws, as rectangles.
///
/// Three bands on black inside a white edge: a ticker of [`motion::CELLS`] cells that
/// lights the next one each frame (a photo of the screen shows skipped or repeated frames
/// as gaps or doubles), a white bar sweeping across at a constant speed (stutter and blur
/// show), and seven-segment digits with the measured refresh rate (Hz) and the frames
/// missed so far. The edge shows whether the whole picture reaches the screen's sides
/// (overscan). Digits are drawn from rectangles: test patterns carry no text.
pub mod motion {
    use crate::model::IRect;

    /// Ticker cells across the screen.
    pub const CELLS: u64 = 60;
    /// One sweep of the bar across the screen, seconds.
    const SWEEP_SECS: f64 = 2.0;
    /// When the bar is halfway across (the still picture shows it there).
    pub const MIDDLE_SECS: f64 = SWEEP_SECS / 2.0;

    /// The bands' tops and heights, as shares of the screen's height: the ticker high up,
    /// the bar in the middle, the digits low down, with black between so each reads on
    /// its own. Changing them moves the bands; they mustn't overlap.
    const TICKER_BAND: (f64, f64) = (0.12, 0.14);
    const BAR_BAND: (f64, f64) = (0.36, 0.22);
    const DIGITS_BAND: (f64, f64) = (0.68, 0.2);

    /// Digit height as a share of the digits band (the rest is black above and below).
    const DIGIT_FILL: (i32, i32) = (4, 5);
    /// Left edges of the rate (3 digits) and missed count (4 digits), as shares of the
    /// width, percent: the rate on the left, the count from just past the middle.
    const RATE_LEFT_PCT: i32 = 10;
    const MISSED_LEFT_PCT: i32 = 55;
    /// Tallest digit, as a share of the width, percent: four digits (2.75 digit heights
    /// wide) then end inside the screen, and three don't reach the count, on any screen
    /// shape (portrait included). Raising it lets digits overlap on narrow screens.
    const DIGIT_MAX_H_PCT: i32 = 15;
    /// Bar width as a share of the screen's width (1/48th: thin enough to show blur,
    /// wide enough to see from across the room).
    const BAR_DIVISOR: i32 = 48;
    /// The white edge's thickness, pixels: as the Outline pattern's, so the two agree.
    pub const EDGE: i32 = 2;
    /// Black between the edge and the bands, pixels, so the bar never touches the edge.
    const EDGE_GAP: i32 = 8;

    /// One frame's moving parts.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Motion {
        /// The lit ticker cell.
        pub cell: IRect,
        /// The sweeping bar.
        pub bar: IRect,
        /// Shown in the digits: measured refresh rate, Hz, and missed frames.
        pub hz: u32,
        pub missed: u32,
        /// The start of a second: the bar's band flashes white while a click plays, so
        /// a delay between picture and sound shows.
        pub flash: bool,
    }

    /// How long the flash lasts at the start of each second: a few frames.
    pub const FLASH_SECS: f64 = 0.05;

    /// A rectangle to fill with a colour (RGB).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Fill {
        pub rect: IRect,
        pub rgb: [u8; 3],
    }

    const WHITE: [u8; 3] = [255, 255, 255];
    const BLACK: [u8; 3] = [0, 0, 0];
    /// Missed frames show amber, so they stand out from the rate.
    const AMBER: [u8; 3] = [241, 194, 27];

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

    /// The bands, from the screen's size: (ticker, bar, digits), each as wide as the
    /// screen inside the edge and its gap.
    fn bands(w: u32, h: u32) -> (IRect, IRect, IRect) {
        let (w, h) = (w as i32, h as i32);
        let inset = EDGE + EDGE_GAP;
        let band = |top: f64, height: f64| {
            IRect::new(
                inset,
                (f64::from(h) * top) as i32,
                (w - 2 * inset).max(1),
                (f64::from(h) * height).max(1.0) as i32,
            )
        };
        (
            band(TICKER_BAND.0, TICKER_BAND.1),
            band(BAR_BAND.0, BAR_BAND.1),
            band(DIGITS_BAND.0, DIGITS_BAND.1),
        )
    }

    /// Where frame `frame` (`t` seconds in) puts the ticker cell and the bar.
    pub fn layout(frame: u64, t: f64, hz: u32, missed: u32, w: u32, h: u32) -> Motion {
        let (ticker, bar_band, _) = bands(w, h);
        let cell_w = (ticker.w / CELLS as i32).max(1);
        let i = (frame % CELLS) as i32;
        let cell = IRect::new(
            ticker.x + i * cell_w + 1,
            ticker.y,
            (cell_w - 2).max(1),
            ticker.h,
        );
        let bar_w = (ticker.w / BAR_DIVISOR).max(4);
        let travel = f64::from((bar_band.w - bar_w).max(1));
        let phase = (t / SWEEP_SECS).fract();
        let bar = IRect::new(
            bar_band.x + (phase * travel) as i32,
            bar_band.y,
            bar_w,
            bar_band.h,
        );
        Motion {
            cell,
            bar,
            hz,
            missed,
            flash: t.fract() < FLASH_SECS,
        }
    }

    /// What to draw to go from `prev` (or a fresh screen) to `now`.
    ///
    /// The old cell and bar blacked out, the new ones white, and the digits redrawn when
    /// they changed. A fresh screen gets the edge too; nothing after touches it.
    pub fn fills(prev: Option<&Motion>, now: &Motion, w: u32, h: u32) -> Vec<Fill> {
        let (ticker, bar_band, digits) = bands(w, h);
        let mut out = Vec::new();
        match prev {
            None => {
                out.extend([ticker, bar_band, digits].map(|rect| Fill { rect, rgb: BLACK }));
                out.extend(edges(w, h).map(|rect| Fill { rect, rgb: WHITE }));
            }
            Some(p) => {
                out.push(Fill {
                    rect: p.cell,
                    rgb: BLACK,
                });
                // After a flash its whole band goes black again.
                out.push(Fill {
                    rect: if p.flash && !now.flash {
                        bar_band
                    } else {
                        p.bar
                    },
                    rgb: BLACK,
                });
            }
        }
        if now.flash {
            out.push(Fill {
                rect: bar_band,
                rgb: WHITE,
            });
        }
        out.push(Fill {
            rect: now.cell,
            rgb: WHITE,
        });
        out.push(Fill {
            rect: now.bar,
            rgb: WHITE,
        });
        if prev.is_none_or(|p| (p.hz, p.missed) != (now.hz, now.missed)) {
            if prev.is_some() {
                out.push(Fill {
                    rect: digits,
                    rgb: BLACK,
                });
            }
            let dh = (digits.h * DIGIT_FILL.0 / DIGIT_FILL.1)
                .min(w as i32 * DIGIT_MAX_H_PCT / 100)
                .max(10);
            let top = digits.y + (digits.h - dh) / 2;
            let left = w as i32 * RATE_LEFT_PCT / 100;
            let right = w as i32 * MISSED_LEFT_PCT / 100;
            out.extend(number(now.hz, 3, left, top, dh).map(|rect| Fill { rect, rgb: WHITE }));
            let colour = if now.missed > 0 { AMBER } else { WHITE };
            out.extend(
                number(now.missed, 4, right, top, dh).map(|rect| Fill { rect, rgb: colour }),
            );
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
            .rev()
            .take(digits)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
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

        #[test]
        fn the_edge_is_drawn_once_and_never_drawn_over() {
            let (w, h) = (1920, 1080);
            let inside = |r: &IRect| {
                r.x >= EDGE && r.y >= EDGE && r.right() <= w - EDGE && r.bottom() <= h - EDGE
            };
            let first = fills(
                None,
                &layout(0, 0.0, 60, 0, w as u32, h as u32),
                w as u32,
                h as u32,
            );
            let edge: Vec<IRect> = first
                .iter()
                .filter(|f| !inside(&f.rect))
                .map(|f| f.rect)
                .collect();
            assert_eq!(
                edge,
                edges(w as u32, h as u32),
                "only the edge reaches the sides"
            );
            assert!(
                first
                    .iter()
                    .filter(|f| !inside(&f.rect))
                    .all(|f| f.rgb == WHITE)
            );
            // Every later frame, the bar at either end included, stays inside.
            let mut prev = layout(0, 0.0, 60, 0, w as u32, h as u32);
            for i in 1..400 {
                let now = layout(
                    i,
                    f64::from(i as u32) * 0.0123,
                    60,
                    i as u32 % 3,
                    w as u32,
                    h as u32,
                );
                for f in fills(Some(&prev), &now, w as u32, h as u32) {
                    assert!(inside(&f.rect), "frame {i}: {:?} touches the edge", f.rect);
                }
                prev = now;
            }
        }

        #[test]
        fn the_ticker_steps_one_cell_per_frame_and_wraps() {
            let a = layout(0, 0.0, 60, 0, 1920, 1080);
            let b = layout(1, 0.0, 60, 0, 1920, 1080);
            let ticker = bands(1920, 1080).0;
            assert_eq!(b.cell.x - a.cell.x, ticker.w / CELLS as i32);
            assert_eq!(layout(CELLS, 0.0, 60, 0, 1920, 1080).cell, a.cell);
        }

        #[test]
        fn the_bar_sweeps_at_constant_speed_and_stays_on_screen() {
            let x = |t| layout(0, t, 60, 0, 1920, 1080).bar;
            let (a, b, c) = (x(0.25), x(0.5), x(0.75));
            // Equal steps, to the pixel the positions are rounded to.
            assert!(((b.x - a.x) - (c.x - b.x)).abs() <= 1, "constant speed");
            for i in 0..200 {
                let r = x(f64::from(i) * 0.013);
                assert!(r.x >= 0 && r.right() <= 1920, "{r:?}");
            }
        }

        #[test]
        fn each_second_starts_with_a_flash_of_the_bar_band() {
            let (_, band, _) = bands(1920, 1080);
            let on = layout(60, 3.01, 60, 0, 1920, 1080);
            let off = layout(64, 3.07, 60, 0, 1920, 1080);
            assert!(on.flash && !off.flash);
            let white = Fill {
                rect: band,
                rgb: WHITE,
            };
            assert!(fills(Some(&off), &on, 1920, 1080).contains(&white));
            // After it, the whole band goes black before the bar is drawn again.
            let after = fills(Some(&on), &off, 1920, 1080);
            assert!(after.contains(&Fill {
                rect: band,
                rgb: BLACK
            }));
            assert!(after.contains(&Fill {
                rect: off.bar,
                rgb: WHITE
            }));
        }

        #[test]
        fn the_still_picture_has_the_bar_in_the_middle() {
            let bar = layout(0, MIDDLE_SECS, 0, 0, 1920, 1080).bar;
            let centre = bar.x + bar.w / 2;
            assert!((centre - 960).abs() <= bar.w, "{bar:?}");
        }

        #[test]
        fn fills_clear_the_old_and_draw_the_new() {
            let a = layout(0, 0.5, 60, 0, 1920, 1080);
            let first = fills(None, &a, 1920, 1080);
            assert!(
                first.iter().filter(|f| f.rgb == BLACK).count() >= 3,
                "bands cleared"
            );
            let b = layout(1, 0.52, 60, 0, 1920, 1080);
            let next = fills(Some(&a), &b, 1920, 1080);
            assert!(next.contains(&Fill {
                rect: a.cell,
                rgb: BLACK
            }));
            assert!(next.contains(&Fill {
                rect: b.cell,
                rgb: WHITE
            }));
            assert!(next.contains(&Fill {
                rect: b.bar,
                rgb: WHITE
            }));
            // Same digits: not redrawn.
            assert_eq!(next.len(), 4);
            // A missed frame redraws the digits, amber.
            let c = Motion { missed: 1, ..b };
            assert!(
                fills(Some(&b), &c, 1920, 1080)
                    .iter()
                    .any(|f| f.rgb == AMBER)
            );
        }

        #[test]
        fn digits_stay_apart_and_on_screen_in_portrait() {
            for (w, h) in [(1080, 1920), (1920, 1080), (600, 2400)] {
                let m = Motion {
                    missed: 8888,
                    ..layout(0, 0.5, 888, 0, w, h)
                };
                let rects: Vec<IRect> = fills(None, &m, w, h)
                    .into_iter()
                    .filter(|f| f.rgb != BLACK && f.rect != m.cell && f.rect != m.bar)
                    .filter(|f| !edges(w, h).contains(&f.rect))
                    .map(|f| f.rect)
                    .collect();
                let (rate, missed): (Vec<IRect>, Vec<IRect>) = rects
                    .into_iter()
                    .partition(|r: &IRect| r.x < w as i32 * MISSED_LEFT_PCT / 100);
                let rate_right = rate.iter().map(|r| r.right()).max().unwrap();
                let missed_left = missed.iter().map(|r| r.x).min().unwrap();
                let missed_right = missed.iter().map(|r| r.right()).max().unwrap();
                assert!(rate_right < missed_left, "{w}×{h}: the numbers overlap");
                assert!(missed_right <= w as i32, "{w}×{h}: off the right edge");
            }
        }

        #[test]
        fn digits_draw_the_right_segments() {
            // "8" lights all seven, "1" two.
            assert_eq!(number(8, 1, 0, 0, 40).count(), 7);
            assert_eq!(number(1, 1, 0, 0, 40).count(), 2);
            // 144 Hz in three digits: 2 + 4 + 4 segments.
            assert_eq!(number(144, 3, 0, 0, 40).count(), 10);
            // Too long: the last digits.
            assert_eq!(
                number(12345, 3, 0, 0, 40).count(),
                number(345, 3, 0, 0, 40).count()
            );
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
    fn find_mouse_ring_is_premultiplied_and_hollow() {
        let size = 120;
        let buf = find_mouse_ring(size, [0x45, 0x89, 0xff]);
        assert_eq!(buf.len(), (size * size * 4) as usize);
        let at = |x: u32, y: u32| {
            let i = ((y * size + x) * 4) as usize;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        assert!(at(60, 60)[3] > 200, "the crosshair marks the middle");
        assert_eq!(at(85, 85)[3], 0, "between crosshair and circle is clear");
        assert_eq!(at(0, 0)[3], 0, "the corner is clear");
        // Every pixel's colour is at most its alpha (premultiplied).
        assert!(
            buf.chunks(4)
                .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3])
        );
        // Somewhere on the ring it's the accent, opaque.
        assert!(buf.chunks(4).any(|p| p[3] == 255 && p[0] > 200));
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
    fn outline_and_grid_have_edges() {
        let o = render(Pattern::Outline, 100, 50);
        assert_eq!(px(&o, 100, 0, 10)[0], 255);
        // The red crosshair through the middle.
        let [r, g, b] = OUTLINE_CROSS;
        assert_eq!(px(&o, 100, 50, 10), [b, g, r, 255]);
        assert_eq!(px(&o, 100, 30, 25), [b, g, r, 255]);
        assert_eq!(px(&o, 100, 40, 5)[0], 0);
        let g = render(Pattern::Grid, 160, 90);
        assert_eq!(px(&g, 160, 10, 10)[0], 255);
        assert_eq!(px(&g, 160, 15, 15)[0], 0);
        assert_eq!(px(&g, 160, 159, 89)[0], 255);
    }

    #[test]
    fn stepping_wraps() {
        let last = Pattern::ALL[Pattern::ALL.len() - 1];
        assert_eq!(Pattern::Black.step(false), last);
        assert_eq!(last.step(true), Pattern::Black);
        // Black, Gray 50 %, White, then Color Bars.
        assert_eq!(Pattern::Black.step(true), Pattern::Gray50);
        assert_eq!(Pattern::White.step(true), Pattern::ColorBars);
    }

    #[test]
    fn old_names_read_as_today_s_patterns() {
        assert_eq!(Pattern::from_name("blend_check"), Some(Pattern::Outline));
        assert_eq!(Pattern::from_name("colour_bars"), Some(Pattern::ColorBars));
        assert_eq!(Pattern::from_name("grey"), Some(Pattern::Gray50));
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
            assert_eq!(Pattern::from_name(p.name()), Some(p));
        }
    }

    #[test]
    fn the_blend_ramp_runs_across_the_overlap_only() {
        let (w, h) = (100u32, 10u32);
        let mut pixels = render(Pattern::Outline, w, h);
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
        let mut tall = render(Pattern::Outline, 10, 100);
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
        let moved = compose_image_placed(&white, 1, 1, 4, 4, ImageFit::Stretch, 1.0, (2, 0));
        assert_eq!(px(&moved, 4, 0, 0)[0], 0);
        assert_eq!(px(&moved, 4, 3, 0)[0], 255);
        let fitted = compose_image_placed(&white, 1, 1, 4, 4, ImageFit::Fit, 1.0, (0, -2));
        assert_eq!(
            px(&fitted, 4, 0, 3)[0],
            0,
            "moved up: the bottom rows black"
        );
        assert_eq!(px(&fitted, 4, 0, 0)[0], 255);
        assert_eq!(
            compose_image_placed(&white, 1, 1, 4, 4, ImageFit::Cover, 1.0, (0, 0)),
            compose_image_scaled(&white, 1, 1, 4, 4, ImageFit::Cover, 1.0)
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
}
