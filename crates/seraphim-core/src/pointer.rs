//! The colours of the user's pointer, read from its picture, so the arrows Seraphim
//! draws for it (the previews' pointer, Find My Mouse) look like the real one.

/// A pointer's two colours: its body and the outline round it, as RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerColours {
    /// The colour inside the outline.
    pub fill: [u8; 3],
    /// The outline's colour.
    pub edge: [u8; 3],
}

impl Default for PointerColours {
    /// Black inside a white outline: seen on any picture, and what's drawn when the
    /// pointer's own colours can't be read (an inverting pointer, a one-colour one).
    fn default() -> Self {
        Self {
            fill: [0, 0, 0],
            edge: [255, 255, 255],
        }
    }
}

/// One pixel of a pointer's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorPixel {
    /// The screen shows through.
    Clear,
    /// Drawn in this RGB colour.
    Colour([u8; 3]),
    /// The screen under it, inverted (a monochrome pointer's XOR pixel).
    Invert,
}

impl CursorPixel {
    /// A pixel of a 32-bit pointer picture, straight (not premultiplied) BGRA. Mostly
    /// see-through pixels (the antialiased rim) count as clear.
    pub fn from_bgra(p: [u8; 4]) -> Self {
        if p[3] >= OPAQUE {
            Self::Colour([p[2], p[1], p[0]])
        } else {
            Self::Clear
        }
    }

    /// A pixel of a monochrome pointer from its AND and XOR planes' bits.
    pub fn from_masks(and: bool, xor: bool) -> Self {
        match (and, xor) {
            (false, false) => Self::Colour([0, 0, 0]),
            (false, true) => Self::Colour([255, 255, 255]),
            (true, false) => Self::Clear,
            (true, true) => Self::Invert,
        }
    }
}

/// The alpha from which a pixel counts as drawn: past the antialiased rim's blend.
const OPAQUE: u8 = 200;

/// Reads a pointer's fill and outline colours from its picture, `w` pixels a row.
///
/// The outline is the most common colour among the drawn pixels touching a clear one
/// (or the picture's border); the fill, the most common colour further in that isn't
/// the outline's, so an outline two or more pixels thick still reads right. `None`
/// when the picture has no such two colours, or either is the inverted screen.
pub fn colours_of(pixels: &[CursorPixel], w: usize) -> Option<PointerColours> {
    if w == 0 || pixels.is_empty() || !pixels.len().is_multiple_of(w) {
        return None;
    }
    let h = pixels.len() / w;
    let drawn = |x: usize, y: usize| !matches!(pixels[y * w + x], CursorPixel::Clear);
    let on_rim = |x: usize, y: usize| {
        x == 0
            || y == 0
            || x + 1 == w
            || y + 1 == h
            || !drawn(x - 1, y)
            || !drawn(x + 1, y)
            || !drawn(x, y - 1)
            || !drawn(x, y + 1)
    };
    let mut rim = Vec::new();
    let mut inside = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if drawn(x, y) {
                let p = pixels[y * w + x];
                if on_rim(x, y) { &mut rim } else { &mut inside }.push(p);
            }
        }
    }
    let edge = most_common(&rim)?;
    let fill = most_common(
        &inside
            .into_iter()
            .filter(|&p| p != edge)
            .collect::<Vec<_>>(),
    )?;
    match (fill, edge) {
        (CursorPixel::Colour(fill), CursorPixel::Colour(edge)) => {
            Some(PointerColours { fill, edge })
        }
        _ => None,
    }
}

/// The value seen most often (the first of a tie), or `None` for none.
fn most_common(of: &[CursorPixel]) -> Option<CursorPixel> {
    let mut counts: Vec<(CursorPixel, usize)> = Vec::new();
    for &p in of {
        match counts.iter_mut().find(|(q, _)| *q == p) {
            Some((_, n)) => *n += 1,
            None => counts.push((p, 1)),
        }
    }
    counts
        .into_iter()
        .rev()
        .max_by_key(|&(_, n)| n)
        .map(|(p, _)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pointer drawn from rows of characters: `.` clear, `#` the edge colour, `o` the
    /// fill colour, `~` inverted.
    fn picture(rows: &[&str], edge: [u8; 3], fill: [u8; 3]) -> (Vec<CursorPixel>, usize) {
        let w = rows[0].len();
        let px = rows
            .iter()
            .flat_map(|r| r.chars())
            .map(|c| match c {
                '#' => CursorPixel::Colour(edge),
                'o' => CursorPixel::Colour(fill),
                '~' => CursorPixel::Invert,
                _ => CursorPixel::Clear,
            })
            .collect();
        (px, w)
    }

    const ARROW_1PX: &[&str] = &[
        "#......", "##.....", "#o#....", "#oo#...", "#ooo#..", "#oooo#.", "#ooooo#", "#oo####",
        "#o#....", "##.....",
    ];

    #[test]
    fn reads_the_windows_default_white_arrow() {
        let (px, w) = picture(ARROW_1PX, [0, 0, 0], [255, 255, 255]);
        assert_eq!(
            colours_of(&px, w),
            Some(PointerColours {
                fill: [255, 255, 255],
                edge: [0, 0, 0]
            })
        );
    }

    #[test]
    fn reads_a_custom_coloured_pointer() {
        let (px, w) = picture(ARROW_1PX, [255, 255, 255], [200, 30, 120]);
        let c = colours_of(&px, w).expect("two colours");
        assert_eq!((c.fill, c.edge), ([200, 30, 120], [255, 255, 255]));
    }

    #[test]
    fn a_thick_outline_is_still_the_outline() {
        let rows = [
            "##........",
            "###.......",
            "####......",
            "##o##.....",
            "##oo##....",
            "##ooo##...",
            "##oooo##..",
            "##ooooo##.",
            "##oooooo##",
            "##oooooo##",
            "##########",
        ];
        let (px, w) = picture(&rows, [10, 10, 10], [250, 250, 0]);
        let c = colours_of(&px, w).expect("two colours");
        assert_eq!((c.fill, c.edge), ([250, 250, 0], [10, 10, 10]));
    }

    #[test]
    fn an_inverting_or_one_colour_pointer_has_none() {
        let inverted: Vec<&str> = ARROW_1PX
            .iter()
            .map(|r| if r.contains('o') { "#~~~~~#" } else { *r })
            .collect();
        let (px, w) = picture(&inverted, [0, 0, 0], [0, 0, 0]);
        assert_eq!(colours_of(&px, w), None);
        let (px, w) = picture(ARROW_1PX, [9, 9, 9], [9, 9, 9]);
        assert_eq!(colours_of(&px, w), None);
        // Find My Mouse's blank pointer: all clear.
        assert_eq!(colours_of(&[CursorPixel::Clear; 64], 8), None);
        assert_eq!(colours_of(&[], 8), None);
        assert_eq!(colours_of(&[CursorPixel::Clear; 7], 2), None);
    }

    #[test]
    fn monochrome_planes_and_alpha_map_to_pixels() {
        assert_eq!(
            CursorPixel::from_masks(false, false),
            CursorPixel::Colour([0, 0, 0])
        );
        assert_eq!(
            CursorPixel::from_masks(false, true),
            CursorPixel::Colour([255, 255, 255])
        );
        assert_eq!(CursorPixel::from_masks(true, false), CursorPixel::Clear);
        assert_eq!(CursorPixel::from_masks(true, true), CursorPixel::Invert);
        assert_eq!(
            CursorPixel::from_bgra([1, 2, 3, 255]),
            CursorPixel::Colour([3, 2, 1])
        );
        assert_eq!(CursorPixel::from_bgra([1, 2, 3, 40]), CursorPixel::Clear);
    }
}
