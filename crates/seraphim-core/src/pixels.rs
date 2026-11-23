//! CPU side of the preview pipeline (PLAN.md §5 "Live preview").
//!
//! Picks the mip level the GPU downscales to, tracks which parts of a preview changed,
//! and turns read-back BGRA8 pixels into RGBA8 for egui.
//!
//! Every screen, HDR ones included, is captured as 8-bit BGRA and converted by Windows:
//! previews don't need accurate colour, and this halves the data per pixel.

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

/// A rectangle of pixels in an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    /// Left edge, px.
    pub x: u32,
    /// Top edge, px.
    pub y: u32,
    /// Width, px.
    pub w: u32,
    /// Height, px.
    pub h: u32,
}

/// At most this many separate changed regions are tracked per preview.
///
/// More are merged into their bounding box. A few rectangles cover typical changes (a caret, a video, a
/// window); past that, one larger copy costs less than many small ones.
pub const MAX_REGIONS: usize = 8;

impl Region {
    /// The whole of a `w` × `h` image.
    pub fn full(w: u32, h: u32) -> Self {
        Self { x: 0, y: 0, w, h }
    }

    /// A signed rectangle (Windows' `RectInt32`) clipped to a `w` × `h` image.
    ///
    /// `None` if nothing of it is inside.
    pub fn clipped(x: i32, y: i32, rw: i32, rh: i32, w: u32, h: u32) -> Option<Self> {
        let x0 = i64::from(x).clamp(0, i64::from(w));
        let y0 = i64::from(y).clamp(0, i64::from(h));
        let x1 = (i64::from(x) + i64::from(rw)).clamp(0, i64::from(w));
        let y1 = (i64::from(y) + i64::from(rh)).clamp(0, i64::from(h));
        (x1 > x0 && y1 > y0).then(|| Self {
            x: x0 as u32,
            y: y0 as u32,
            w: (x1 - x0) as u32,
            h: (y1 - y0) as u32,
        })
    }

    fn right(self) -> u32 {
        self.x + self.w
    }

    fn bottom(self) -> u32 {
        self.y + self.h
    }

    fn contains(self, o: Self) -> bool {
        o.x >= self.x && o.y >= self.y && o.right() <= self.right() && o.bottom() <= self.bottom()
    }

    /// The smallest region covering both.
    pub fn union(self, o: Self) -> Self {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Self {
            x,
            y,
            w: self.right().max(o.right()) - x,
            h: self.bottom().max(o.bottom()) - y,
        }
    }

    /// The mip pixels this full-size region feeds into at `level` (`mw` × `mh` there).
    ///
    /// A mip pixel averages about a 2^level square. When a level in the chain has an odd
    /// size, the GPU's filter samples slightly off that grid (by under a pixel, plus its
    /// own footprint), and the last full-size columns or rows may feed the last mip pixel
    /// or none; so above level 0 the result grows by [`MIP_PAD`] pixels on every side,
    /// and a change at the far edge always reaches the edge pixel.
    pub fn at_level(self, level: u32, mw: u32, mh: u32) -> Option<Self> {
        let pad = if level == 0 { 0 } else { MIP_PAD };
        let up = |v: u32| v.div_ceil(1 << level);
        let x0 = (self.x >> level)
            .saturating_sub(pad)
            .min(mw.saturating_sub(1));
        let y0 = (self.y >> level)
            .saturating_sub(pad)
            .min(mh.saturating_sub(1));
        let (x1, y1) = (
            (up(self.right()) + pad).min(mw),
            (up(self.bottom()) + pad).min(mh),
        );
        (x1 > x0 && y1 > y0).then(|| Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    }
}

/// Extra mip pixels around a changed region above level 0: the filter's drift on odd sizes
/// (under one pixel) plus its footprint (one pixel). Smaller would leave stale edges.
pub const MIP_PAD: u32 = 2;

/// Adds `r` to a list of changed regions: skipped if one already covers it, replacing
/// those it covers, and merged into one bounding box past [`MAX_REGIONS`].
pub fn add_region(list: &mut Vec<Region>, r: Region) {
    if list.iter().any(|o| o.contains(r)) {
        return;
    }
    list.retain(|o| !r.contains(*o));
    list.push(r);
    if list.len() > MAX_REGIONS
        && let Some(all) = list.iter().copied().reduce(Region::union)
    {
        list.clear();
        list.push(all);
    }
}

/// Converts `region` of BGRA8 rows into the same place in an RGBA8 image.
///
/// `src` has `pitch` bytes per row; `dst` is tightly packed, opaque RGBA8, `dst_width`
/// pixels wide. Rows or pixels outside either buffer are left out.
pub fn bgra8_region_into(src: &[u8], pitch: usize, region: Region, dst: &mut [u8], dst_width: u32) {
    let (x, w) = (region.x as usize, region.w as usize);
    let dst_pitch = dst_width as usize * 4;
    if w == 0 || pitch == 0 || dst_pitch == 0 {
        return;
    }
    for row in region.y as usize..region.bottom() as usize {
        let (Some(s), Some(d)) = (
            src.get(row * pitch + x * 4..row * pitch + (x + w) * 4),
            dst.get_mut(row * dst_pitch + x * 4..row * dst_pitch + (x + w) * 4),
        ) else {
            break;
        };
        // Fixed-size pixels, so the loop has no bounds checks and vectorises.
        let (d, _) = d.as_chunks_mut::<4>();
        let (s, _) = s.as_chunks::<4>();
        for (d, s) in d.iter_mut().zip(s) {
            // Little-endian B,G,R,A → R,G,B,255: swap the low and third bytes.
            let p = u32::from_le_bytes(*s);
            let q = (p & 0x0000_FF00) | ((p >> 16) & 0xFF) | ((p & 0xFF) << 16) | 0xFF00_0000;
            *d = q.to_le_bytes();
        }
    }
}

/// Cuts `region` out of a tightly packed RGBA8 image `width` pixels wide.
///
/// The result is its own tightly packed image, for uploading just that part.
pub fn copy_region(rgba: &[u8], width: u32, region: Region) -> Vec<u8> {
    let pitch = width as usize * 4;
    let (x, w) = (region.x as usize * 4, region.w as usize * 4);
    let mut out = Vec::with_capacity(w * region.h as usize);
    for row in region.y as usize..region.bottom() as usize {
        if let Some(r) = rgba.get(row * pitch + x..row * pitch + x + w) {
            out.extend_from_slice(r);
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
    fn regions_clip_to_the_image() {
        assert_eq!(
            Region::clipped(-5, 2, 10, 3, 8, 8),
            Some(Region {
                x: 0,
                y: 2,
                w: 5,
                h: 3
            })
        );
        assert_eq!(
            Region::clipped(6, 6, 10, 10, 8, 8),
            Some(Region {
                x: 6,
                y: 6,
                w: 2,
                h: 2
            })
        );
        assert_eq!(Region::clipped(9, 0, 4, 4, 8, 8), None);
        assert_eq!(Region::clipped(0, 0, 0, 4, 8, 8), None);
        assert_eq!(Region::clipped(i32::MAX, 0, i32::MAX, 1, 8, 8), None);
    }

    #[test]
    fn a_region_covers_every_mip_pixel_it_feeds() {
        // Level 0 is exact.
        let r = Region {
            x: 5,
            y: 3,
            w: 2,
            h: 6,
        };
        assert_eq!(r.at_level(0, 100, 100), Some(r));
        // At level 2 a mip pixel averages about a 4×4 block: 5..7 feeds block 1 and 3..9
        // blocks 0..=2, plus the padding for the filter (clipped at 0).
        let p = MIP_PAD;
        assert_eq!(
            r.at_level(2, 100, 100),
            Some(Region {
                x: 0,
                y: 0,
                w: 2 + p,
                h: 3 + p
            })
        );
        // 1366 wide at level 2 is 341: the last two columns still reach the edge pixel.
        let edge = Region {
            x: 1364,
            y: 0,
            w: 2,
            h: 1,
        }
        .at_level(2, 341, 192);
        assert!(
            edge.is_some_and(|e| e.x + e.w == 341 && e.x <= 340),
            "{edge:?}"
        );
        // Always inside the mip, never empty.
        for x in [0, 7, 500, 1365] {
            let m = Region {
                x,
                y: 0,
                w: 1,
                h: 1,
            }
            .at_level(2, 341, 192);
            assert!(m.is_some_and(|m| m.x + m.w <= 341 && m.w > 0), "{x}: {m:?}");
        }
    }

    #[test]
    fn adding_regions_drops_covered_ones_and_caps_the_count() {
        let mut list = Vec::new();
        add_region(
            &mut list,
            Region {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
        );
        add_region(
            &mut list,
            Region {
                x: 1,
                y: 1,
                w: 2,
                h: 2,
            },
        );
        assert_eq!(list.len(), 1, "covered by the first");
        add_region(
            &mut list,
            Region {
                x: 0,
                y: 0,
                w: 8,
                h: 8,
            },
        );
        assert_eq!(
            list,
            vec![Region {
                x: 0,
                y: 0,
                w: 8,
                h: 8
            }],
            "covers the first"
        );

        let mut list = Vec::new();
        for i in 0..=MAX_REGIONS as u32 {
            add_region(
                &mut list,
                Region {
                    x: i * 10,
                    y: i,
                    w: 2,
                    h: 2,
                },
            );
        }
        let n = MAX_REGIONS as u32;
        assert_eq!(
            list,
            vec![Region {
                x: 0,
                y: 0,
                w: n * 10 + 2,
                h: n + 2
            }]
        );
    }

    #[test]
    fn bgra_region_lands_in_place() {
        // 3×2 source, rows padded to 16 bytes; convert the right two pixels of row 1.
        let mut src = vec![9u8; 32];
        src[16 + 4..16 + 12].copy_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        let mut dst = vec![0u8; 3 * 2 * 4];
        bgra8_region_into(
            &src,
            16,
            Region {
                x: 1,
                y: 1,
                w: 2,
                h: 1,
            },
            &mut dst,
            3,
        );
        assert_eq!(&dst[..12], &[0; 12], "row 0 untouched");
        assert_eq!(&dst[12..16], &[0; 4], "pixel (0, 1) untouched");
        assert_eq!(&dst[16..], &[3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn bgra_region_matches_a_plain_swizzle() {
        let (w, h, pitch) = (37usize, 5usize, 37 * 4 + 12);
        let src: Vec<u8> = (0..pitch * h).map(|i| (i * 31 % 251) as u8).collect();
        let mut out = vec![0u8; w * h * 4];
        bgra8_region_into(
            &src,
            pitch,
            Region::full(w as u32, h as u32),
            &mut out,
            w as u32,
        );
        for y in 0..h {
            for x in 0..w {
                let s = &src[y * pitch + x * 4..][..4];
                let d = &out[(y * w + x) * 4..][..4];
                assert_eq!(d, [s[2], s[1], s[0], 255], "pixel ({x}, {y})");
            }
        }
    }

    #[test]
    fn bgra_region_short_buffers_dont_panic() {
        let src = [1, 2, 3, 0, 4, 5];
        let mut dst = vec![0u8; 8];
        bgra8_region_into(&src, 8, Region::full(2, 2), &mut dst, 2);
        assert_eq!(
            dst,
            vec![0; 8],
            "the first row is incomplete, so nothing is written"
        );
        let mut small = vec![0u8; 4];
        bgra8_region_into(
            &[1, 2, 3, 0, 4, 5, 6, 0],
            8,
            Region::full(2, 1),
            &mut small,
            2,
        );
        assert_eq!(small, vec![0; 4]);
    }

    #[test]
    fn copy_region_cuts_out_the_rectangle() {
        let img: Vec<u8> = (0..3 * 3 * 4).map(|i| i as u8).collect();
        let part = copy_region(
            &img,
            3,
            Region {
                x: 1,
                y: 1,
                w: 2,
                h: 2,
            },
        );
        assert_eq!(part, [&img[16..24], &img[28..36]].concat());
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
