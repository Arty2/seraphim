//! CPU side of the preview pipeline (PLAN.md §5 "Live preview"): picking the mip level the
//! GPU downscales to, and turning the read-back texture into RGBA8 for egui.
//!
//! HDR screens are captured as scRGB FP16 and tone-mapped to SDR here, through a lookup
//! table so the per-pixel work is a few integer operations.

/// The mip level whose width is the smallest that's still at least `target` (so egui only
/// ever scales down a little). Level 0 is full size.
pub fn mip_level(width: u32, target: u32) -> u32 {
    let target = target.max(1);
    let mut k = 0;
    while k < 15 && (width >> (k + 1)) >= target {
        k += 1;
    }
    k
}

/// Size of mip `level` of a `width` × `height` texture (halved per level, at least 1).
pub fn mip_size(width: u32, height: u32, level: u32) -> (u32, u32) {
    ((width >> level).max(1), (height >> level).max(1))
}

/// BGRA8 rows (with `pitch` bytes per row) → tightly packed RGBA8, opaque.
///
/// Whole pixels as 32-bit words, so the compiler vectorises the loop. Rows missing from
/// `src` (a short buffer) stay transparent black.
pub fn bgra8_to_rgba8(src: &[u8], pitch: usize, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0u8; w * h * 4];
    if w == 0 || pitch == 0 {
        return out;
    }
    for (dst, row) in out.chunks_exact_mut(w * 4).zip(src.chunks(pitch)) {
        let Some(row) = row.get(..w * 4) else {
            break;
        };
        // Fixed-size pixels, so the loop has no bounds checks and vectorises.
        let (dst, _) = dst.as_chunks_mut::<4>();
        let (row, _) = row.as_chunks::<4>();
        for (d, s) in dst.iter_mut().zip(row) {
            // Little-endian B,G,R,A → R,G,B,255: swap the low and third bytes.
            let p = u32::from_le_bytes(*s);
            let q = (p & 0x0000_FF00) | ((p >> 16) & 0xFF) | ((p & 0xFF) << 16) | 0xFF00_0000;
            *d = q.to_le_bytes();
        }
    }
    out
}

/// Half-float bits → f32.
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x3FF);
    let f = match (exp, mant) {
        (0, 0) => sign,
        (0, m) => {
            // Subnormal: normalise.
            let mut e = 127 - 15 + 1;
            let mut m = m;
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x3FF) << 13)
        }
        (31, 0) => sign | 0x7F80_0000,
        (31, m) => sign | 0x7F80_0000 | (m << 13),
        (e, m) => sign | ((e + 127 - 15) << 23) | (m << 13),
    };
    f32::from_bits(f)
}

/// HDR → SDR for previews. scRGB is linear with 1.0 = 80 nits; SDR white (the user's
/// "SDR content brightness") maps to 1.0, and highlights above a knee roll off smoothly
/// towards it instead of clipping.
pub struct ToneMap {
    /// scRGB value → sRGB byte, over `0..=max`.
    lut: Vec<u8>,
    scale: f32,
    /// The same, indexed by a channel's raw half-float bits: one lookup per channel.
    by_half: Vec<u8>,
}

const LUT_SIZE: usize = 1 << 16;
const KNEE: f32 = 0.8;

impl ToneMap {
    /// A tone map for HDR content with the given SDR white and peak brightness.
    pub fn new(sdr_white_nits: f32, peak_nits: f32) -> Self {
        let white = (sdr_white_nits.max(1.0)) / 80.0;
        let max = (peak_nits.max(sdr_white_nits).max(80.0) / 80.0).max(white * 1.25);
        let scale = (LUT_SIZE - 1) as f32 / max;
        let lut = (0..LUT_SIZE)
            .map(|i| {
                let x = i as f32 / scale / white;
                let y = if x <= KNEE {
                    x
                } else {
                    KNEE + (1.0 - KNEE) * (1.0 - (-(x - KNEE) / (1.0 - KNEE)).exp())
                };
                (srgb_encode(y.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8
            })
            .collect();
        let mut tm = Self {
            lut,
            scale,
            by_half: Vec::new(),
        };
        tm.by_half = (0..=u16::MAX).map(|h| tm.map(f16_to_f32(h))).collect();
        tm
    }

    /// An scRGB channel value to an 8-bit sRGB one.
    pub fn map(&self, scrgb: f32) -> u8 {
        if scrgb.is_nan() || scrgb <= 0.0 {
            return 0;
        }
        let i = (scrgb * self.scale) as usize;
        self.lut[i.min(LUT_SIZE - 1)]
    }
}

fn srgb_encode(l: f32) -> f32 {
    if l <= 0.003_130_8 {
        12.92 * l
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

/// RGBA16F (scRGB) rows → tone-mapped RGBA8, opaque. Rows missing from `src` stay
/// transparent black.
pub fn rgba16f_to_rgba8(
    src: &[u8],
    pitch: usize,
    width: u32,
    height: u32,
    tm: &ToneMap,
) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0u8; w * h * 4];
    if w == 0 || pitch == 0 {
        return out;
    }
    let half = |b: [u8; 2]| tm.by_half[usize::from(u16::from_le_bytes(b))];
    for (dst, row) in out.chunks_exact_mut(w * 4).zip(src.chunks(pitch)) {
        let Some(row) = row.get(..w * 8) else {
            break;
        };
        let (dst, _) = dst.as_chunks_mut::<4>();
        let (row, _) = row.as_chunks::<8>();
        for (d, &[r0, r1, g0, g1, b0, b1, ..]) in dst.iter_mut().zip(row) {
            *d = [half([r0, r1]), half([g0, g1]), half([b0, b1]), 255];
        }
    }
    out
}

/// Mean relative luminance (0–1) of an RGBA8 image inside a pixel rectangle, sampled on a
/// coarse grid. Used to pick a contrasting colour for the self marker.
pub fn mean_luminance(
    rgba: &[u8],
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
) -> f32 {
    let (x1, y1) = (x1.min(width), y1.min(height));
    if x0 >= x1 || y0 >= y1 {
        return 0.5;
    }
    let (mut sum, mut n) = (0.0f32, 0u32);
    let step_x = ((x1 - x0) / 8).max(1);
    let step_y = ((y1 - y0) / 8).max(1);
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let i = ((y * width + x) * 4) as usize;
            if let Some(p) = rgba.get(i..i + 3) {
                sum += (0.2126 * f32::from(p[0])
                    + 0.7152 * f32::from(p[1])
                    + 0.0722 * f32::from(p[2]))
                    / 255.0;
                n += 1;
            }
            x += step_x;
        }
        y += step_y;
    }
    if n == 0 { 0.5 } else { sum / n as f32 }
}

/// Without the lookup table (thousands of entries).
impl std::fmt::Debug for ToneMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToneMap").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mips() {
        assert_eq!(mip_level(3840, 640), 2); // 960
        assert_eq!(mip_level(3840, 961), 1); // 1920
        assert_eq!(mip_level(3840, 4000), 0);
        assert_eq!(mip_level(100, 0), 6);
        assert_eq!(mip_size(3840, 2160, 2), (960, 540));
        assert_eq!(mip_size(3, 1, 4), (1, 1));
    }

    #[test]
    fn bgra_with_pitch() {
        // 2×2 image, rows padded to 12 bytes.
        let src = [
            1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 9, 9, 7, 8, 9, 0, 10, 11, 12, 0, 9, 9, 9, 9,
        ];
        assert_eq!(
            bgra8_to_rgba8(&src, 12, 2, 2),
            vec![3, 2, 1, 255, 6, 5, 4, 255, 9, 8, 7, 255, 12, 11, 10, 255]
        );
    }

    #[test]
    fn bgra_short_buffer_doesnt_panic() {
        // Two rows asked for, one and a half given.
        let src = [1, 2, 3, 0, 4, 5, 6, 0, 7, 8];
        let out = bgra8_to_rgba8(&src, 8, 2, 2);
        assert_eq!(out.len(), 16);
        assert_eq!(&out[..8], &[3, 2, 1, 255, 6, 5, 4, 255]);
        assert_eq!(&out[8..], &[0; 8]);
    }

    #[test]
    fn bgra_matches_a_plain_swizzle() {
        let (w, h, pitch) = (37usize, 5usize, 37 * 4 + 12);
        let src: Vec<u8> = (0..pitch * h).map(|i| (i * 31 % 251) as u8).collect();
        let out = bgra8_to_rgba8(&src, pitch, w as u32, h as u32);
        for y in 0..h {
            for x in 0..w {
                let s = &src[y * pitch + x * 4..][..4];
                let d = &out[(y * w + x) * 4..][..4];
                assert_eq!(d, [s[2], s[1], s[0], 255], "pixel ({x}, {y})");
            }
        }
    }

    #[test]
    fn half_floats() {
        assert_eq!(f16_to_f32(0x3C00), 1.0);
        assert_eq!(f16_to_f32(0xC000), -2.0);
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert_eq!(f16_to_f32(0x7BFF), 65504.0);
        assert!((f16_to_f32(0x0001) - 5.96e-8).abs() < 1e-9);
        assert!(f16_to_f32(0x7C00).is_infinite());
        assert!((f16_to_f32(0x3555) - 0.333).abs() < 1e-3);
    }

    #[test]
    fn tone_map_keeps_sdr_and_rolls_off_highlights() {
        let tm = ToneMap::new(200.0, 1000.0);
        let white = 200.0 / 80.0;
        assert_eq!(tm.map(0.0), 0);
        assert_eq!(tm.map(-1.0), 0);
        assert_eq!(tm.map(f32::NAN), 0);
        // Mid-grey SDR content stays where SDR would put it.
        let grey = tm.map(0.214 * white);
        assert!((126..=129).contains(&grey), "{grey}");
        // SDR white is near but below full, highlights approach 255 and never wrap.
        let w = tm.map(white);
        assert!((235..255).contains(&w), "{w}");
        assert!(tm.map(white * 4.0) > w);
        assert_eq!(tm.map(1e9), tm.map(1000.0 / 80.0));
        // Monotonic.
        let mut last = 0;
        for i in 0..2000 {
            let v = tm.map(i as f32 * 0.01);
            assert!(v >= last);
            last = v;
        }
    }

    #[test]
    fn rgba16f_conversion() {
        let tm = ToneMap::new(80.0, 80.0);
        // One pixel: R=1.0, G=0.0, B=1.0, A=1.0.
        let one = 0x3C00u16.to_le_bytes();
        let zero = 0u16.to_le_bytes();
        let src = [one, zero, one, one].concat();
        let out = rgba16f_to_rgba8(&src, 8, 1, 1, &tm);
        assert_eq!(out[1], 0);
        assert_eq!(out[3], 255);
        assert!(out[0] > 230 && out[0] == out[2]);
    }

    #[test]
    fn rgba16f_matches_the_float_tone_map_for_every_half() {
        let tm = ToneMap::new(240.0, 600.0);
        for bits in 0..=u16::MAX {
            let b = bits.to_le_bytes();
            let src = [b, b, b, 0x3C00u16.to_le_bytes()].concat();
            let out = rgba16f_to_rgba8(&src, 8, 1, 1, &tm);
            let want = tm.map(f16_to_f32(bits));
            assert_eq!(out, [want, want, want, 255], "half {bits:#06x}");
        }
    }

    #[test]
    fn luminance() {
        let white = vec![255u8; 4 * 4 * 4];
        assert!((mean_luminance(&white, 4, 4, 0, 0, 4, 4) - 1.0).abs() < 1e-3);
        let black = vec![0u8; 4 * 4 * 4];
        assert_eq!(mean_luminance(&black, 4, 4, 1, 1, 3, 3), 0.0);
        assert_eq!(mean_luminance(&black, 4, 4, 5, 5, 9, 9), 0.5);
    }
}
