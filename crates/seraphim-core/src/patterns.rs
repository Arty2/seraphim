//! Test patterns (PLAN.md §1 "Test patterns"), rendered on the CPU into BGRA pixels the
//! size of the monitor, and the cursor locator's ring.
//!
//! Pure functions so they're tested here; `seraphim-win` only puts the pixels on screen.

use crate::settings::ImageFit;

/// The patterns in picker order. ← → on the pattern window cycle through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pattern {
    ColourBars,
    White,
    Red,
    Green,
    Blue,
    Grey50,
    Gradient,
    Grid,
    /// White border and diagonals on black, for geometry and overscan.
    Outline,
    /// The chosen picture file.
    Image,
}

impl Pattern {
    /// Every pattern, in the order ← → cycles through them.
    pub const ALL: [Pattern; 10] = [
        Pattern::ColourBars,
        Pattern::White,
        Pattern::Red,
        Pattern::Green,
        Pattern::Blue,
        Pattern::Grey50,
        Pattern::Gradient,
        Pattern::Grid,
        Pattern::Outline,
        Pattern::Image,
    ];

    /// UI text id of the name.
    pub const fn text_id(self) -> &'static str {
        match self {
            Pattern::ColourBars => "pattern-bars",
            Pattern::White => "pattern-white",
            Pattern::Red => "pattern-red",
            Pattern::Green => "pattern-green",
            Pattern::Blue => "pattern-blue",
            Pattern::Grey50 => "pattern-grey",
            Pattern::Gradient => "pattern-gradient",
            Pattern::Grid => "pattern-grid",
            Pattern::Outline => "pattern-outline",
            Pattern::Image => "pattern-image",
        }
    }

    /// Position in [`Pattern::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// The next (or previous) pattern, wrapping; skips Image when there's no image.
    pub fn step(self, forward: bool, has_image: bool) -> Pattern {
        let n = Self::ALL.len();
        let mut i = self.index();
        loop {
            i = if forward {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            };
            let p = Self::ALL[i];
            if p != Pattern::Image || has_image {
                return p;
            }
        }
    }
}

/// SMPTE-style 75 % colour bars, left to right.
pub const BARS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [0, 0, 0],
];

/// Renders a pattern as top-down BGRA (opaque). `Image` renders black; use
/// [`compose_image`] for it.
pub fn render(p: Pattern, w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let mut buf = vec![0u8; w * h * 4];
    let mut put = |x: usize, y: usize, [r, g, b]: [u8; 3]| {
        let i = (y * w + x) * 4;
        buf[i..i + 4].copy_from_slice(&[b, g, r, 255]);
    };
    let solid = |c: [u8; 3]| move |_x: usize, _y: usize| c;
    let pixel: Box<dyn Fn(usize, usize) -> [u8; 3]> = match p {
        Pattern::ColourBars => Box::new(move |x, _| BARS[(x * BARS.len() / w).min(BARS.len() - 1)]),
        Pattern::White => Box::new(solid([255, 255, 255])),
        Pattern::Red => Box::new(solid([255, 0, 0])),
        Pattern::Green => Box::new(solid([0, 255, 0])),
        Pattern::Blue => Box::new(solid([0, 0, 255])),
        Pattern::Grey50 => Box::new(solid([128, 128, 128])),
        Pattern::Gradient => Box::new(move |x, _| {
            let v = (x * 255 / (w - 1).max(1)) as u8;
            [v, v, v]
        }),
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
        Pattern::Outline => Box::new(move |x, y| {
            let edge = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            // Diagonals: distance from each line, in pixels, under 1.5.
            let (fx, fy, fw, fh) = (x as f64, y as f64, (w - 1) as f64, (h - 1) as f64);
            let len = (fw * fw + fh * fh).sqrt().max(1.0);
            let d1 = (fy * fw - fx * fh).abs() / len;
            let d2 = ((fh - fy) * fw - fx * fh).abs() / len;
            if edge || d1 < 1.5 || d2 < 1.5 {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            }
        }),
        Pattern::Image => Box::new(solid([0, 0, 0])),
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
/// Tile repeats it at 1:1 from the top-left, Fit shows all of it (letterboxed), Cover fills
/// the screen (cropped). Nearest-neighbour sampling: patterns are for checking pixels.
pub fn compose_image(src: &[u8], sw: u32, sh: u32, w: u32, h: u32, fit: ImageFit) -> Vec<u8> {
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
            for y in 0..h {
                for x in 0..w {
                    copy(&mut out, x, y, x % sw, y % sh);
                }
            }
        }
        ImageFit::Fit | ImageFit::Cover => {
            let (sx, sy) = (w as f64 / sw as f64, h as f64 / sh as f64);
            let s = if fit == ImageFit::Fit {
                sx.min(sy)
            } else {
                sx.max(sy)
            };
            let (dw, dh) = (sw as f64 * s, sh as f64 * s);
            let (ox, oy) = ((w as f64 - dw) / 2.0, (h as f64 - dh) / 2.0);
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

/// The cursor locator's ring at time `t` (0.0–1.0) in a `size`×`size` square: a circle
/// growing from 20 % to 100 % of the square and fading out.
///
/// Premultiplied BGRA, for a per-pixel-alpha layered window. `rgb` is the ring colour.
pub fn locator_ring(size: u32, t: f32, rgb: [u8; 3]) -> Vec<u8> {
    let n = size.max(1) as usize;
    let mut out = vec![0u8; n * n * 4];
    let t = t.clamp(0.0, 1.0);
    let c = (n as f32 - 1.0) / 2.0;
    let radius = c * (0.2 + 0.8 * t);
    let thickness = (n as f32 * 0.035).max(2.0);
    let fade = 1.0 - t * t;
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            // Anti-aliased band around the radius.
            let cover = (thickness / 2.0 + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
            let a = cover * fade;
            if a <= 0.0 {
                continue;
            }
            let i = (y * n + x) * 4;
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

/// Find My Mouse's on-screen ring in a `size`×`size` square: a steady accent circle with
/// a dark halo so it shows on any background. Premultiplied BGRA.
pub fn find_mouse_ring(size: u32, rgb: [u8; 3]) -> Vec<u8> {
    let n = size.max(1) as usize;
    let mut out = vec![0u8; n * n * 4];
    let c = (n as f32 - 1.0) / 2.0;
    let thickness = (n as f32 * 0.04).max(2.5);
    let radius = c - thickness * 1.5;
    let halo = thickness * 2.2;
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            let band = |w: f32| (w / 2.0 + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
            let ring = band(thickness);
            let dark = band(halo) * 0.55;
            // Accent over the dark halo, premultiplied.
            let a = ring + dark * (1.0 - ring);
            if a <= 0.0 {
                continue;
            }
            let i = (y * n + x) * 4;
            let pm = |v: u8| (f32::from(v) * ring).round() as u8;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_mouse_ring_is_premultiplied_and_hollow() {
        let size = 120;
        let buf = find_mouse_ring(size, [0x45, 0x89, 0xff]);
        assert_eq!(buf.len(), (size * size * 4) as usize);
        let at = |x: u32, y: u32| {
            let i = ((y * size + x) * 4) as usize;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        assert_eq!(at(60, 60)[3], 0, "the middle is clear");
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
    fn solid_bars_gradient() {
        let b = render(Pattern::Red, 4, 2);
        assert_eq!(px(&b, 4, 3, 1), [0, 0, 255, 255]); // BGRA
        let bars = render(Pattern::ColourBars, 80, 1);
        assert_eq!(px(&bars, 80, 0, 0), [255, 255, 255, 255]);
        assert_eq!(px(&bars, 80, 79, 0), [0, 0, 0, 255]);
        assert_eq!(px(&bars, 80, 55, 0), [0, 0, 255, 255]); // sixth bar: red
        let g = render(Pattern::Gradient, 256, 1);
        assert_eq!(px(&g, 256, 0, 0)[0], 0);
        assert_eq!(px(&g, 256, 255, 0)[0], 255);
    }

    #[test]
    fn outline_and_grid_have_edges() {
        let o = render(Pattern::Outline, 100, 50);
        assert_eq!(px(&o, 100, 0, 25)[0], 255);
        assert_eq!(px(&o, 100, 50, 25)[0], 255, "centre is on both diagonals");
        assert_eq!(px(&o, 100, 50, 5)[0], 0);
        let g = render(Pattern::Grid, 160, 90);
        assert_eq!(px(&g, 160, 10, 10)[0], 255);
        assert_eq!(px(&g, 160, 15, 15)[0], 0);
        assert_eq!(px(&g, 160, 159, 89)[0], 255);
    }

    #[test]
    fn stepping_wraps_and_skips_missing_image() {
        assert_eq!(Pattern::ColourBars.step(false, false), Pattern::Outline);
        assert_eq!(Pattern::Outline.step(true, false), Pattern::ColourBars);
        assert_eq!(Pattern::Outline.step(true, true), Pattern::Image);
        assert_eq!(Pattern::Image.step(true, true), Pattern::ColourBars);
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
        // Tile: repeats at 1:1.
        let t = compose_image(&src, 2, 1, 4, 2, ImageFit::Tile);
        assert_eq!(px(&t, 4, 2, 1), [0, 0, 255, 255]);
        assert_eq!(px(&t, 4, 3, 1), [255, 0, 0, 255]);
        // Short source: black, no panic.
        assert_eq!(
            px(&compose_image(&[1, 2], 2, 2, 2, 2, ImageFit::Fit), 2, 1, 1),
            [0, 0, 0, 255]
        );
    }

    #[test]
    fn ring_grows_and_fades() {
        let early = locator_ring(101, 0.0, [69, 137, 255]);
        let late = locator_ring(101, 0.9, [69, 137, 255]);
        // At t=0 the ring is near the centre (radius 10), at 0.9 near the edge.
        assert!(px(&early, 101, 60, 50)[3] > 200);
        assert_eq!(px(&early, 101, 95, 50)[3], 0);
        assert!(px(&late, 101, 50 + 46, 50)[3] > 0);
        assert!(px(&late, 101, 50 + 46, 50)[3] < 255, "fading");
        assert!(
            locator_ring(101, 1.0, [255; 3]).iter().all(|&b| b == 0),
            "gone at the end"
        );
    }
}
