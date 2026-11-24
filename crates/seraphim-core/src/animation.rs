//! Animated pictures (GIF, WebP, APNG) as media: the frames put together into whole
//! pictures, and which one shows when.
//!
//! Windows (WIC) gives a GIF's frames as patches with a place, a delay and what happens
//! to them afterwards (`seraphim-win::media`); this puts them together the way browsers
//! do. WebP and APNG arrive already whole (`image` crate). Pure: tested here.

use crate::model::IRect;

/// A delay this short or shorter is taken as [`SLOW_DELAY_MS`], as browsers do: old GIFs
/// say 0 or 1 meaning "as fast as you like", which would otherwise spin.
pub const FAST_DELAY_MS: u32 = 10;
/// What a too-short delay becomes, ms.
pub const SLOW_DELAY_MS: u32 = 100;
/// The most memory an animation's whole frames may take; frames past it are left out
/// (a long, big GIF plays its first part). About 30 s of a 1080p GIF at 10 fps.
pub const MAX_BYTES: usize = 256 * 1024 * 1024;

/// What happens to a frame's area before the next one is drawn (GIF's disposal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Disposal {
    /// Left as drawn.
    #[default]
    Keep,
    /// Cleared to see-through.
    Background,
    /// Put back as it was before this frame.
    Previous,
}

/// One frame as the file stores it: a patch of the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    /// Where it goes on the picture.
    pub rect: IRect,
    /// `rect.w`×`rect.h` RGBA, straight alpha.
    pub rgba: Vec<u8>,
    /// How long it shows, ms (as stored).
    pub delay_ms: u32,
    pub disposal: Disposal,
}

/// An animation's whole frames, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    pub width: u32,
    pub height: u32,
    /// Each `width`×`height` RGBA; see-through pixels are black and see-through.
    pub frames: Vec<Vec<u8>>,
    /// How long each frame shows, ms (never [`FAST_DELAY_MS`] or less).
    pub delays_ms: Vec<u32>,
}

/// A stored delay as it's played.
pub fn played_delay(ms: u32) -> u32 {
    if ms <= FAST_DELAY_MS {
        SLOW_DELAY_MS
    } else {
        ms
    }
}

/// The bytes a `w`×`h` RGBA frame takes, if it's within [`MAX_BYTES`] (a file can
/// claim any size; nothing that big is allocated).
pub fn frame_bytes(w: u32, h: u32) -> Option<usize> {
    (w as usize)
        .checked_mul(h as usize)?
        .checked_mul(4)
        .filter(|b| *b <= MAX_BYTES)
}

/// Puts a GIF's patches together into whole `w`×`h` frames. A picture claiming more
/// than [`MAX_BYTES`] for one frame gives none.
pub fn compose(w: u32, h: u32, patches: &[Patch]) -> Animation {
    let (w, h) = (w.max(1), h.max(1));
    let Some(size) = frame_bytes(w, h) else {
        return Animation {
            width: w,
            height: h,
            frames: Vec::new(),
            delays_ms: Vec::new(),
        };
    };
    let mut canvas = vec![0u8; size];
    let mut frames = Vec::new();
    let mut delays = Vec::new();
    for p in patches {
        if (frames.len() + 1) * size > MAX_BYTES && !frames.is_empty() {
            break;
        }
        let before = (p.disposal == Disposal::Previous).then(|| canvas.clone());
        draw(&mut canvas, w, h, p);
        frames.push(canvas.clone());
        delays.push(played_delay(p.delay_ms));
        match p.disposal {
            Disposal::Keep => {}
            Disposal::Background => clear(&mut canvas, w, h, p.rect),
            Disposal::Previous => {
                if let Some(b) = before {
                    canvas = b;
                }
            }
        }
    }
    Animation {
        width: w,
        height: h,
        frames,
        delays_ms: delays,
    }
}

/// The part of `r` on a `w`×`h` picture, as pixel ranges.
fn clip(r: IRect, w: u32, h: u32) -> (std::ops::Range<i32>, std::ops::Range<i32>) {
    let xs = r.x.max(0)..(r.x + r.w).min(w as i32);
    let ys = r.y.max(0)..(r.y + r.h).min(h as i32);
    (xs, ys)
}

/// Draws a patch over the canvas: opaque pixels replace, part-transparent ones blend,
/// see-through ones leave what's there.
fn draw(canvas: &mut [u8], w: u32, h: u32, p: &Patch) {
    let need = (p.rect.w.max(0) as usize)
        .checked_mul(p.rect.h.max(0) as usize)
        .and_then(|n| n.checked_mul(4));
    if need.is_none_or(|n| p.rgba.len() < n) {
        return;
    }
    let (xs, ys) = clip(p.rect, w, h);
    for y in ys {
        for x in xs.clone() {
            let s = ((y - p.rect.y) as usize * p.rect.w as usize + (x - p.rect.x) as usize) * 4;
            let d = (y as usize * w as usize + x as usize) * 4;
            let a = u32::from(p.rgba[s + 3]);
            if a == 0 {
                continue;
            }
            for c in 0..3 {
                let over = u32::from(p.rgba[s + c]) * a;
                let under = u32::from(canvas[d + c]) * (255 - a);
                canvas[d + c] = ((over + under) / 255) as u8;
            }
            canvas[d + 3] = (a + u32::from(canvas[d + 3]) * (255 - a) / 255) as u8;
        }
    }
}

fn clear(canvas: &mut [u8], w: u32, h: u32, r: IRect) {
    let (xs, ys) = clip(r, w, h);
    for y in ys {
        for x in xs.clone() {
            let d = (y as usize * w as usize + x as usize) * 4;
            canvas[d..d + 4].fill(0);
        }
    }
}

/// Which frame shows `elapsed_ms` after the start (looping), and how many ms until the
/// next one.
pub fn frame_at(delays_ms: &[u32], elapsed_ms: u64) -> (usize, u32) {
    let total: u64 = delays_ms.iter().map(|d| u64::from(*d)).sum();
    if total == 0 {
        return (0, SLOW_DELAY_MS);
    }
    let mut t = elapsed_ms % total;
    for (i, d) in delays_ms.iter().enumerate() {
        let d64 = u64::from(*d);
        if t < d64 {
            return (i, (d64 - t) as u32);
        }
        t -= d64;
    }
    (0, delays_ms[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4], disposal: Disposal) -> Patch {
        Patch {
            rect: IRect::new(x, y, w, h),
            rgba: rgba.repeat((w * h) as usize),
            delay_ms: 50,
            disposal,
        }
    }

    fn px(a: &Animation, f: usize, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * a.width + x) * 4) as usize;
        a.frames[f][i..i + 4].try_into().unwrap()
    }

    #[test]
    fn patches_build_on_each_other_and_dispose() {
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let a = compose(
            4,
            4,
            &[
                patch(0, 0, 4, 4, red, Disposal::Keep),
                patch(1, 1, 2, 2, blue, Disposal::Background),
                patch(3, 3, 1, 1, blue, Disposal::Previous),
                patch(0, 0, 1, 1, [0, 0, 0, 0], Disposal::Keep),
            ],
        );
        assert_eq!(a.frames.len(), 4);
        assert_eq!(px(&a, 0, 1, 1), red);
        assert_eq!(px(&a, 1, 1, 1), blue, "drawn over");
        assert_eq!(px(&a, 1, 0, 0), red, "kept around it");
        assert_eq!(px(&a, 2, 1, 1), [0, 0, 0, 0], "cleared after frame 1");
        assert_eq!(px(&a, 2, 3, 3), blue);
        assert_eq!(px(&a, 3, 3, 3), red, "frame 2 put back");
        assert_eq!(px(&a, 3, 0, 0), red, "see-through leaves what's there");
    }

    #[test]
    fn patches_outside_are_clipped() {
        let a = compose(2, 2, &[patch(-1, 1, 4, 4, [9, 9, 9, 255], Disposal::Keep)]);
        assert_eq!(px(&a, 0, 0, 1), [9, 9, 9, 255]);
        assert_eq!(px(&a, 0, 0, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn delays_and_timing() {
        assert_eq!(played_delay(0), SLOW_DELAY_MS);
        assert_eq!(played_delay(10), SLOW_DELAY_MS);
        assert_eq!(played_delay(40), 40);
        let d = [100, 50, 200];
        assert_eq!(frame_at(&d, 0), (0, 100));
        assert_eq!(frame_at(&d, 120), (1, 30));
        assert_eq!(frame_at(&d, 349), (2, 1));
        assert_eq!(frame_at(&d, 350), (0, 100), "loops");
        assert_eq!(frame_at(&[], 5), (0, SLOW_DELAY_MS));
    }

    #[test]
    fn huge_claimed_sizes_give_nothing() {
        assert_eq!(frame_bytes(65535, 65535), None);
        assert_eq!(frame_bytes(u32::MAX, u32::MAX), None);
        assert_eq!(frame_bytes(2, 2), Some(16));
        let a = compose(
            65535,
            65535,
            &[patch(0, 0, 1, 1, [1, 1, 1, 255], Disposal::Keep)],
        );
        assert!(a.frames.is_empty());
    }

    #[test]
    fn memory_is_capped() {
        let side = 2048;
        let big = patch(0, 0, 1, 1, [1, 1, 1, 255], Disposal::Keep);
        let many = vec![big; 100];
        let a = compose(side, side, &many);
        assert!(a.frames.len() < 100);
        assert!(a.frames.len() * (side * side * 4) as usize <= MAX_BYTES);
    }
}
