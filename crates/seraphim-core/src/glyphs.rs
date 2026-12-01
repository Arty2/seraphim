//! Text drawn from a font's outlines, for the timer's digits.
//!
//! The timer uses the UI's font, handed over by the app ([`use_timer_font`]): Segoe UI
//! Bold from Windows. No font is bundled. The outlines are read with `skrifa` (which egui
//! reads its fonts with too) and filled here with an anti-aliasing rasterizer (coverage
//! accumulated per pixel, as `font-rs` does), so the same digits come out on every
//! screen, in a screenshot and in a tile.

use crate::model::IRect;

/// The font the timer was given ([`use_timer_font`]).
static GIVEN: std::sync::OnceLock<&'static [u8]> = std::sync::OnceLock::new();

/// Draws the timer in this font (a TrueType or OpenType file's bytes). Call before the
/// first timer is drawn; `false` when it isn't a font or one was already given.
pub fn use_timer_font(bytes: &'static [u8]) -> bool {
    Font::parse(bytes).is_some() && GIVEN.set(bytes).is_ok()
}

/// The timer's font, parsed once; `None` until one is given (no timer is drawn then).
pub fn timer_font() -> Option<&'static Font<'static>> {
    static FONT: std::sync::OnceLock<Option<Font<'static>>> = std::sync::OnceLock::new();
    GIVEN.get()?;
    FONT.get_or_init(|| GIVEN.get().and_then(|b| Font::parse(b)))
        .as_ref()
}

/// For tests: gives the timer a bold system font (Segoe UI Bold on Windows, DejaVu Sans
/// Bold on Linux). `false` when there's none, and the test that needs it is skipped.
#[cfg(test)]
pub(crate) fn test_font() -> bool {
    const CANDIDATES: [&str; 2] = [
        r"C:\Windows\Fonts\segoeuib.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ];
    if GIVEN.get().is_none()
        && let Some(bytes) = CANDIDATES.iter().find_map(|p| std::fs::read(p).ok())
    {
        let _ = use_timer_font(Box::leak(bytes.into_boxed_slice()));
    }
    let ok = timer_font().is_some();
    if !ok {
        eprintln!("no system font for the timer: skipped");
    }
    ok
}

/// A glyph's coverage in a rectangle of a picture: 0 (none) … 255 (all), row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    pub rect: IRect,
    pub alpha: Vec<u8>,
}

/// From this coverage on, a pixel counts as inside: for drawing a mask as solid
/// rectangles ([`Mask::runs`]), where there's no blending.
pub const SOLID_FROM: u8 = 128;

impl Mask {
    /// The mask as one-pixel-tall rectangles where it's at least half covered: for a
    /// surface that can't blend (the clock over a video).
    pub fn runs(&self) -> Vec<IRect> {
        let w = self.rect.w.max(0) as usize;
        let mut out = Vec::new();
        for (row, line) in self.alpha.chunks_exact(w.max(1)).enumerate() {
            let mut start = None;
            for (x, a) in line.iter().copied().chain([0]).enumerate() {
                match (start, a >= SOLID_FROM) {
                    (None, true) => start = Some(x),
                    (Some(s), false) => {
                        out.push(IRect::new(
                            self.rect.x + s as i32,
                            self.rect.y + row as i32,
                            (x - s) as i32,
                            1,
                        ));
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// Blends `rgb` through the mask onto a top-down BGRA picture `w` × `h`.
    pub fn blend(&self, buf: &mut [u8], w: u32, h: u32, rgb: [u8; 3]) {
        let (w, h) = (w as i32, h as i32);
        let mw = self.rect.w;
        for my in 0..self.rect.h {
            let y = self.rect.y + my;
            if !(0..h).contains(&y) {
                continue;
            }
            for mx in 0..mw {
                let x = self.rect.x + mx;
                let a = u32::from(self.alpha[(my * mw + mx) as usize]);
                if a == 0 || !(0..w).contains(&x) {
                    continue;
                }
                let i = ((y * w + x) * 4) as usize;
                for (c, v) in [rgb[2], rgb[1], rgb[0]].into_iter().enumerate() {
                    let under = u32::from(buf[i + c]);
                    buf[i + c] = ((u32::from(v) * a + under * (255 - a) + 127) / 255) as u8;
                }
                buf[i + 3] = 255;
            }
        }
    }
}

/// A font, parsed.
pub struct Font<'a> {
    font: skrifa::FontRef<'a>,
}

/// A glyph of a [`Font`].
pub type GlyphId = skrifa::GlyphId;

impl std::fmt::Debug for Font<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Font").finish_non_exhaustive()
    }
}

/// A glyph's box, in font units (y up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x_min: f32,
    pub y_min: f32,
    pub x_max: f32,
    pub y_max: f32,
}

impl<'a> Font<'a> {
    /// The font in `data`; `None` when it isn't one (or has no outlines).
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        use skrifa::MetadataProvider;
        let font = skrifa::FontRef::new(data).ok()?;
        // No outline for a zero: a bitmap or color-only font, nothing to fill.
        font.outline_glyphs().get(font.charmap().map('0')?)?;
        Some(Self { font })
    }

    fn metrics(&self) -> skrifa::metrics::Metrics {
        use skrifa::MetadataProvider;
        self.font.metrics(
            skrifa::instance::Size::unscaled(),
            skrifa::instance::LocationRef::default(),
        )
    }

    fn glyph_metrics(&self) -> skrifa::metrics::GlyphMetrics<'a> {
        use skrifa::MetadataProvider;
        self.font.glyph_metrics(
            skrifa::instance::Size::unscaled(),
            skrifa::instance::LocationRef::default(),
        )
    }

    /// Font units per em.
    pub fn units_per_em(&self) -> f32 {
        f32::from(self.metrics().units_per_em)
    }

    /// The height of a capital (and of a figure), font units.
    pub fn cap_height(&self) -> f32 {
        self.metrics()
            .cap_height
            .filter(|h| *h > 0.0)
            .unwrap_or(self.units_per_em() * 0.7)
    }

    /// The glyph for a character.
    pub fn glyph(&self, c: char) -> Option<GlyphId> {
        use skrifa::MetadataProvider;
        self.font.charmap().map(c)
    }

    /// How far the glyph moves the pen, font units.
    pub fn advance(&self, g: GlyphId) -> f32 {
        self.glyph_metrics().advance_width(g).unwrap_or(0.0)
    }

    /// The glyph's ink box, font units; `None` for an empty one.
    pub fn bounds(&self, g: GlyphId) -> Option<Bounds> {
        let b = self.glyph_metrics().bounds(g)?;
        (b.x_max > b.x_min && b.y_max > b.y_min).then_some(Bounds {
            x_min: b.x_min,
            y_min: b.y_min,
            x_max: b.x_max,
            y_max: b.y_max,
        })
    }

    /// The glyph filled at `scale` pixels per font unit, its origin (pen position on the
    /// baseline) at (`x`, `y`) in the picture. `None` for an empty glyph.
    pub fn render(&self, g: GlyphId, scale: f32, x: f32, y: f32) -> Option<Mask> {
        use skrifa::MetadataProvider;
        let b = self.bounds(g)?;
        let left = (x + b.x_min * scale).floor() as i32 - 1;
        let top = (y - b.y_max * scale).floor() as i32 - 1;
        let right = (x + b.x_max * scale).ceil() as i32 + 1;
        let bottom = (y - b.y_min * scale).ceil() as i32 + 1;
        let (w, h) = ((right - left).max(1), (bottom - top).max(1));
        let mut r = Raster::new(w as usize, h as usize);
        let mut path = Path {
            raster: &mut r,
            scale,
            ox: x - left as f32,
            oy: y - top as f32,
            start: (0.0, 0.0),
            at: (0.0, 0.0),
        };
        let outline = self.font.outline_glyphs().get(g)?;
        outline
            .draw(
                skrifa::outline::DrawSettings::unhinted(
                    skrifa::instance::Size::unscaled(),
                    skrifa::instance::LocationRef::default(),
                ),
                &mut path,
            )
            .ok()?;
        Some(Mask {
            rect: IRect::new(left, top, w, h),
            alpha: r.coverage(),
        })
    }
}

/// Straight pieces a curve is cut into, per pixel of its length (at least two).
const CURVE_STEPS_PER_PX: f32 = 0.5;

/// Feeds a glyph's outline, scaled and flipped (font y is up), into the raster.
struct Path<'r> {
    raster: &'r mut Raster,
    scale: f32,
    ox: f32,
    oy: f32,
    start: (f32, f32),
    at: (f32, f32),
}

impl Path<'_> {
    fn pt(&self, x: f32, y: f32) -> (f32, f32) {
        (self.ox + x * self.scale, self.oy - y * self.scale)
    }

    fn to(&mut self, p: (f32, f32)) {
        self.raster.line(self.at, p);
        self.at = p;
    }

    fn steps(&self, pts: &[(f32, f32)]) -> usize {
        let len: f32 = pts
            .windows(2)
            .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
            .sum();
        ((len * CURVE_STEPS_PER_PX).ceil() as usize).clamp(2, 64)
    }
}

impl skrifa::outline::OutlinePen for Path<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.start = p;
        self.at = p;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.to(p);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (self.at, self.pt(cx0, cy0), self.pt(x, y));
        let n = self.steps(&[p0, p1, p2]);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let q = (
                u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
            );
            self.to(q);
        }
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (p0, p1, p2, p3) = (self.at, self.pt(cx0, cy0), self.pt(cx1, cy1), self.pt(x, y));
        let n = self.steps(&[p0, p1, p2, p3]);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let q = (
                a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
                a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
            );
            self.to(q);
        }
    }

    fn close(&mut self) {
        let s = self.start;
        self.to(s);
    }
}

/// Signed coverage accumulated per pixel: each edge adds its area to the cells it
/// crosses; a running sum along the rows then gives each pixel's coverage.
struct Raster {
    w: usize,
    h: usize,
    acc: Vec<f32>,
}

impl Raster {
    fn new(w: usize, h: usize) -> Self {
        // Room past the last cell: an edge at the right adds to the one after it.
        Self {
            w,
            h,
            acc: vec![0.0; w * h + w + 4],
        }
    }

    fn line(&mut self, p0: (f32, f32), p1: (f32, f32)) {
        if (p0.1 - p1.1).abs() <= f32::EPSILON {
            return;
        }
        let (dir, p0, p1) = if p0.1 < p1.1 {
            (1.0, p0, p1)
        } else {
            (-1.0, p1, p0)
        };
        let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
        let clamp_x = |x: f32| x.clamp(0.0, (self.w - 1) as f32);
        let mut x = p0.0;
        let y_start = p0.1.max(0.0);
        if p0.1 < 0.0 {
            x -= p0.1 * dxdy;
        }
        let y_end = (p1.1.ceil().max(0.0) as usize).min(self.h);
        for y in (y_start as usize)..y_end {
            let row = y * self.w;
            let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
            let x_next = x + dxdy * dy;
            let d = dy * dir;
            let (x0, x1) = if x < x_next {
                (clamp_x(x), clamp_x(x_next))
            } else {
                (clamp_x(x_next), clamp_x(x))
            };
            let x0_floor = x0.floor();
            let x0i = x0_floor as usize;
            let x1_ceil = x1.ceil();
            let x1i = x1_ceil as usize;
            if x1i <= x0i + 1 {
                let xm = 0.5 * (x0 + x1) - x0_floor;
                self.acc[row + x0i] += d - d * xm;
                self.acc[row + x0i + 1] += d * xm;
            } else {
                let s = (x1 - x0).recip();
                let x0f = x0 - x0_floor;
                let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
                let x1f = x1 - x1_ceil + 1.0;
                let am = 0.5 * s * x1f * x1f;
                self.acc[row + x0i] += d * a0;
                if x1i == x0i + 2 {
                    self.acc[row + x0i + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - x0f);
                    self.acc[row + x0i + 1] += d * (a1 - a0);
                    for xi in x0i + 2..x1i - 1 {
                        self.acc[row + xi] += d * s;
                    }
                    let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                    self.acc[row + x1i - 1] += d * (1.0 - a2 - am);
                }
                self.acc[row + x1i] += d * am;
            }
            x = x_next;
        }
    }

    /// Each pixel's coverage, 0 … 255.
    fn coverage(&self) -> Vec<u8> {
        let mut sum = 0.0;
        self.acc[..self.w * self.h]
            .iter()
            .map(|a| {
                sum += a;
                (sum.abs().min(1.0) * 255.0).round() as u8
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glyph_fills_its_inside_and_leaves_its_counter() {
        if !test_font() {
            return;
        }
        let f = timer_font().unwrap();
        let zero = f.glyph('0').unwrap();
        let scale = 100.0 / f.cap_height();
        let m = f.render(zero, scale, 10.0, 110.0).unwrap();
        let at = |x: i32, y: i32| m.alpha[((y - m.rect.y) * m.rect.w + (x - m.rect.x)) as usize];
        let b = f.bounds(zero).unwrap();
        let mid_y = 110 - (50.0) as i32;
        // The left stroke is ink, the middle (the counter) is empty, outside is empty.
        let left = 10 + (b.x_min * scale) as i32 + 3;
        let middle = 10 + ((b.x_min + b.x_max) / 2.0 * scale) as i32;
        assert_eq!(at(left, mid_y), 255);
        assert_eq!(at(middle, mid_y), 0);
        assert_eq!(at(m.rect.x, m.rect.y), 0);
        // Edges are blended: some pixels in between.
        assert!(m.alpha.iter().any(|a| (1..255).contains(a)));
        assert!(!m.runs().is_empty());
    }
}
