//! A QR code for the address under Devices (ISO/IEC 18004), black and white squares.
//!
//! Bytes only, error correction M (15 %), versions 1 to 6: up to 106 characters, far
//! more than an address and a PIN take.

/// Versions 1 to 6 at level M: (blocks, data bytes in each, correction bytes in each).
/// Every block of these versions is the same length.
const BLOCKS: [(usize, usize, usize); 6] = [
    (1, 16, 10),
    (1, 28, 16),
    (1, 44, 26),
    (2, 32, 18),
    (2, 43, 24),
    (4, 27, 16),
];

/// The quiet zone the standard asks for round the code, squares.
pub const QUIET: usize = 4;

/// A QR code's squares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Qr {
    size: usize,
    dark: Vec<bool>,
}

impl Qr {
    /// The code for `text`; `None` when it's too long.
    pub fn new(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        // Four bits of mode and eight of length come first.
        let version = BLOCKS
            .iter()
            .position(|(blocks, data, _)| bytes.len() + 2 <= blocks * data)?
            + 1;
        let (blocks, data, correction) = BLOCKS[version - 1];
        let words = interleave(&codewords(bytes, blocks * data), data, correction);
        let mut best: Option<(u32, Self)> = None;
        for mask in 0..8 {
            let qr = Self::draw(version, &words, mask);
            let score = qr.penalty();
            if best.as_ref().is_none_or(|(s, _)| score < *s) {
                best = Some((score, qr));
            }
        }
        best.map(|(_, qr)| qr)
    }

    /// Squares on a side, without the [`QUIET`] zone.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Whether the square at column `x`, row `y` is dark; none outside is.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.dark[y * self.size + x]
    }

    fn draw(version: usize, words: &[u8], mask: u8) -> Self {
        let size = 17 + 4 * version;
        let mut dark = vec![false; size * size];
        // The squares that carry no data.
        let mut fixed = vec![false; size * size];
        let mut set = |x: usize, y: usize, on: bool| {
            dark[y * size + x] = on;
            fixed[y * size + x] = true;
        };
        // Timing, between the finders.
        for i in 0..size {
            set(6, i, i % 2 == 0);
            set(i, 6, i % 2 == 0);
        }
        // Finders in three corners, with their light border.
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            for y in (cy.max(4) - 4)..=(cy + 4).min(size - 1) {
                for x in (cx.max(4) - 4)..=(cx + 4).min(size - 1) {
                    let ring = x.abs_diff(cx).max(y.abs_diff(cy));
                    set(x, y, ring != 2 && ring != 4);
                }
            }
        }
        // One alignment pattern, in the fourth corner, from version 2.
        if version >= 2 {
            let c = size - 7;
            for y in c - 2..=c + 2 {
                for x in c - 2..=c + 2 {
                    set(x, y, x.abs_diff(c).max(y.abs_diff(c)) != 1);
                }
            }
        }
        // Which mask, and the level: twice, by the finders.
        let format = format_bits(mask);
        let bit = |i: usize| (format >> i) & 1 == 1;
        for i in 0..15 {
            let (x, y) = match i {
                0..=5 => (8, i),
                6 => (8, 7),
                7 => (8, 8),
                8 => (7, 8),
                _ => (14 - i, 8),
            };
            set(x, y, bit(i));
            let (x, y) = if i < 8 {
                (size - 1 - i, 8)
            } else {
                (8, size - 15 + i)
            };
            set(x, y, bit(i));
        }
        set(8, size - 8, true);

        // The data, in columns of two from the right, up and down in turn.
        let mut bits = words
            .iter()
            .flat_map(|w| (0..8).rev().map(move |i| (w >> i) & 1 == 1));
        let mut right = size - 1;
        let mut up = true;
        loop {
            for step in 0..size {
                let y = if up { size - 1 - step } else { step };
                for x in [right, right - 1] {
                    let i = y * size + x;
                    if !fixed[i] {
                        // Past the last word: the few squares left over are light.
                        dark[i] = bits.next().unwrap_or(false) ^ masked(mask, x, y);
                    }
                }
            }
            up = !up;
            // The timing column is skipped.
            right = match right {
                8 => 5,
                1 => break,
                r => r - 2,
            };
        }
        Self { size, dark }
    }

    /// The standard's four rules for a pattern that's hard to read; lower is better.
    fn penalty(&self) -> u32 {
        let n = self.size;
        let mut score = 0;
        let row = |a: usize, b: usize, across: bool| {
            if across {
                self.is_dark(b, a)
            } else {
                self.is_dark(a, b)
            }
        };
        const FINDER: [bool; 11] = [
            true, false, true, true, true, false, true, false, false, false, false,
        ];
        for across in [true, false] {
            for a in 0..n {
                let line: Vec<bool> = (0..n).map(|b| row(a, b, across)).collect();
                for run in line.chunk_by(|p, q| p == q) {
                    if run.len() >= 5 {
                        score += run.len() as u32 - 2;
                    }
                }
                for w in line.windows(FINDER.len()) {
                    if w.iter().eq(FINDER.iter()) || w.iter().rev().eq(FINDER.iter()) {
                        score += 40;
                    }
                }
            }
        }
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let c = self.is_dark(x, y);
                if [(1, 0), (0, 1), (1, 1)]
                    .iter()
                    .all(|(dx, dy)| self.is_dark(x + dx, y + dy) == c)
                {
                    score += 3;
                }
            }
        }
        let dark = self.dark.iter().filter(|d| **d).count();
        let twentieths = (dark * 20).abs_diff(n * n * 10) / (n * n);
        score + 10 * twentieths as u32
    }
}

/// The text as data bytes: byte mode, its length, the bytes, then padding to `total`.
fn codewords(text: &[u8], total: usize) -> Vec<u8> {
    let mut nibbles = vec![0b0100, text.len() as u8 >> 4, text.len() as u8 & 15];
    nibbles.extend(text.iter().flat_map(|b| [b >> 4, b & 15]));
    // The end mark, which also fills the last byte.
    nibbles.push(0);
    let mut out: Vec<u8> = nibbles
        .chunks_exact(2)
        .map(|p| (p[0] << 4) | p[1])
        .collect();
    out.extend([0xEC, 0x11].into_iter().cycle().take(total - out.len()));
    out
}

/// The data split into blocks of `data` bytes, each with `correction` bytes added, all
/// taken a byte at a time from each block.
fn interleave(words: &[u8], data: usize, correction: usize) -> Vec<u8> {
    let blocks: Vec<&[u8]> = words.chunks_exact(data).collect();
    let checks: Vec<Vec<u8>> = blocks.iter().map(|b| remainder(b, correction)).collect();
    let mut out = Vec::with_capacity(words.len() + checks.len() * correction);
    for i in 0..data {
        out.extend(blocks.iter().map(|b| b[i]));
    }
    for i in 0..correction {
        out.extend(checks.iter().map(|c| c[i]));
    }
    out
}

/// Product in the field of 256 the standard uses (x⁸ + x⁴ + x³ + x² + 1).
fn times(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut p) = (u16::from(a), b, 0u16);
    while b > 0 {
        if b & 1 == 1 {
            p ^= a;
        }
        a <<= 1;
        if a & 0x100 != 0 {
            a ^= 0x11D;
        }
        b >>= 1;
    }
    p as u8
}

/// The Reed–Solomon correction bytes of a block.
fn remainder(block: &[u8], degree: usize) -> Vec<u8> {
    // The generator (x − 1)(x − 2)(x − 4)…, its leading 1 left out.
    let mut generator = vec![0u8; degree];
    generator[degree - 1] = 1;
    let mut root = 1;
    for _ in 0..degree {
        for j in 0..degree {
            let next = generator.get(j + 1).copied().unwrap_or(0);
            generator[j] = times(generator[j], root) ^ next;
        }
        root = times(root, 2);
    }
    let mut rest = vec![0u8; degree];
    for b in block {
        let factor = b ^ rest[0];
        rest.rotate_left(1);
        rest[degree - 1] = 0;
        for (r, g) in rest.iter_mut().zip(&generator) {
            *r ^= times(*g, factor);
        }
    }
    rest
}

/// Level M and the mask, with their own correction bits.
fn format_bits(mask: u8) -> u32 {
    // Level M is 00.
    let data = u32::from(mask);
    let mut rest = data;
    for _ in 0..10 {
        rest = (rest << 1) ^ ((rest >> 9) * 0x537);
    }
    ((data << 10) | rest) ^ 0x5412
}

/// Whether mask pattern `mask` turns the square at `x`, `y` over.
fn masked(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => (x / 3 + y / 2).is_multiple_of(2),
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3).is_multiple_of(2),
        _ => ((x + y) % 2 + x * y % 3).is_multiple_of(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As OpenCV's detector read it back (so did a code of each other version).
    const ADDRESS: &str = "\
#######..#.#..#....##.#######
#.....#.##..##...####.#.....#
#.###.#...##...#..##..#.###.#
#.###.#...####..#..##.#.###.#
#.###.#.#....#..#..##.#.###.#
#.....#...###.###..#..#.....#
#######.#.#.#.#.#.#.#.#######
..........##...#.#...........
#.#.#.#..####...####....#..#.
#....#.###...#.####...##.#..#
####.####..##.###.#.#.#...###
..#..#.#.###.##.##.#....#..#.
####.##.#..##.##.##...#..#.##
#..###.#....#.##......##.#..#
.#...######..#...#..###..#.##
..##.#...##.#..#.##..###.#.#.
#..#.##.#.#.....###...##.#.##
.....#..#..#.#.###....##.##.#
#..#.##..#..#.#####.#..##..##
.#.###.#.###.##.###.##.###.#.
#.#.#.###.##..###########....
........#..##.##.####...#.###
#######...#..#.....##.#.##.##
#.....#.....#...##.##...##..#
#.###.#.#.##.....##.#####..#.
#.###.#..##.#.....#..#..#.#..
#.###.#.###...#...#.#...##..#
#.....#...#.####.#..#.#..#.#.
#######.##.#.##..##.#...##.##";

    #[test]
    fn the_address_comes_out_as_a_code_phones_read() {
        let qr = Qr::new("https://192.168.1.20:7420/#4817").unwrap();
        let drawn: Vec<String> = (0..qr.size())
            .map(|y| {
                (0..qr.size())
                    .map(|x| if qr.is_dark(x, y) { '#' } else { '.' })
                    .collect()
            })
            .collect();
        assert_eq!(drawn.join("\n"), ADDRESS);
    }

    #[test]
    fn every_length_up_to_the_largest_fits_a_code() {
        for n in 0..=106 {
            let qr = Qr::new(&"x".repeat(n)).unwrap();
            assert!(qr.size() <= 41, "{n}");
            assert!(!qr.is_dark(qr.size(), 0), "light outside");
        }
        assert_eq!(Qr::new(&"x".repeat(107)), None);
    }

    /// A block and its correction bytes divide by the generator: every root gives 0.
    #[test]
    fn correction_bytes_check_out() {
        for (_, data, degree) in BLOCKS {
            let block: Vec<u8> = (0..data).map(|i| (i * 37 + 11) as u8).collect();
            let rest = remainder(&block, degree);
            let mut root = 1;
            for _ in 0..degree {
                let sum = block
                    .iter()
                    .chain(&rest)
                    .fold(0, |acc, b| times(acc, root) ^ b);
                assert_eq!(sum, 0);
                root = times(root, 2);
            }
        }
    }
}
