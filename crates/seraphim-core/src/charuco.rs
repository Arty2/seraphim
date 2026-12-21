//! The ChArUco pattern: a chessboard with an ArUco marker in each white square.
//!
//! Its squares are about the Grid's (whole pixels, all the same size, the board in the
//! middle of the screen), the top-left one black, as OpenCV's `CharucoBoard` draws
//! them; the markers are OpenCV's 4 × 4 ones ([`DICT_4X4_1000`]), numbered from the
//! board's [`Block`]'s first id in reading order. A camera finds the chessboard's
//! corners to sub-pixel accuracy, and each marker says which corner it is. No text.
//!
//! Each screen of an extended desktop gets its own block of ids ([`Block::of`]), so a
//! marker seen anywhere names its screen too.

mod dict;

pub use dict::DICT_4X4_1000;

use crate::model::IRect;

/// A marker's side, in modules: its 4 × 4 bits and the black border round them.
pub const MODULES: u32 = 6;
/// The marker's side as a share of its square's: OpenCV's usual ratio, leaving white
/// round it for the detector.
const MARKER_SHARE: f64 = 0.7;
/// The smallest square, pixels: a module of two pixels at least, to stay readable.
const MIN_SIDE: u32 = 18;

/// The marker ids a board may use: `count` of them from `first`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub first: u16,
    pub count: u16,
}

impl Block {
    /// Every id in the dictionary: a board on its own.
    pub const ALL: Block = Block {
        first: 0,
        count: DICT_4X4_1000.len() as u16,
    };

    /// The ids of screen `index` of `screens` side by side on an extended desktop: an
    /// equal share each, in order, so no two screens show the same marker.
    pub fn of(index: usize, screens: usize) -> Block {
        let screens = screens.max(1);
        let count = DICT_4X4_1000.len() / screens;
        let index = index.min(screens - 1);
        Block {
            first: (index * count) as u16,
            count: count as u16,
        }
    }
}

/// The board on a screen: `cols` × `rows` squares of `side` pixels from (`x`, `y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub cols: u32,
    pub rows: u32,
    pub side: u32,
    pub x: i32,
    pub y: i32,
    /// Pixels a marker's module: the marker is [`MODULES`] of them across.
    pub module: u32,
    /// The ids its markers use.
    pub block: Block,
}

impl Layout {
    /// The board on a `w` × `h` screen with the ids of `block`: the Grid's squares
    /// ([`crate::patterns::grid_side`]) in whole pixels, as many as fit, larger when
    /// the block hasn't enough markers for them.
    pub fn of(w: u32, h: u32, block: Block) -> Layout {
        let (w, h) = (w.max(1), h.max(1));
        let mut side = (crate::patterns::grid_side(w, h).round() as u32).max(MIN_SIDE);
        loop {
            let cols = (w / side).max(2);
            let rows = (h / side).max(2);
            let layout = Layout {
                cols,
                rows,
                side,
                x: (w as i32 - (cols * side) as i32) / 2,
                y: (h as i32 - (rows * side) as i32) / 2,
                module: ((f64::from(side) * MARKER_SHARE / f64::from(MODULES)).floor() as u32)
                    .max(1),
                block,
            };
            if layout.markers() <= u32::from(block.count) {
                return layout;
            }
            side += (side / 20).max(1);
        }
    }

    /// How many markers it has: one per white square.
    pub fn markers(&self) -> u32 {
        self.cols * self.rows / 2
    }

    /// Whether the square at `row`, `col` is black; the top-left one is.
    pub fn black(row: u32, col: u32) -> bool {
        (row + col).is_multiple_of(2)
    }

    /// The marker id in the white square at `row`, `col`: the block's first, counted in
    /// reading order over the white squares.
    pub fn id(&self, row: u32, col: u32) -> u16 {
        let k = (row * self.cols + col) / 2;
        self.block.first + k as u16
    }

    /// The marker's top-left corner in the square at `row`, `col`, pixels.
    pub fn marker_at(&self, row: u32, col: u32) -> (i32, i32) {
        let inset = (self.side - self.module * MODULES) as i32 / 2;
        (
            self.x + (col * self.side) as i32 + inset,
            self.y + (row * self.side) as i32 + inset,
        )
    }
}

/// The marker's bits, row by row: `true` is white. Its border is black round them.
pub fn bits(id: u16) -> [[bool; 4]; 4] {
    let v = DICT_4X4_1000[usize::from(id) % DICT_4X4_1000.len()];
    std::array::from_fn(|r| std::array::from_fn(|c| v & (1 << (15 - (r * 4 + c))) != 0))
}

/// The ChArUco pattern's pixels (RGB, top-down) on a `w` × `h` screen using `block`'s
/// ids: white round the board, black squares, a marker in each white one.
pub fn render(w: u32, h: u32, block: Block) -> Vec<[u8; 3]> {
    let (w, h) = (w.max(1), h.max(1));
    let mut px = vec![WHITE; (w * h) as usize];
    let l = Layout::of(w, h, block);
    let (side, m) = (l.side as i32, l.module as i32);
    for row in 0..l.rows {
        for col in 0..l.cols {
            let (sx, sy) = (l.x + col as i32 * side, l.y + row as i32 * side);
            if Layout::black(row, col) {
                fill(&mut px, w, IRect::new(sx, sy, side, side), BLACK);
                continue;
            }
            let (x, y) = l.marker_at(row, col);
            fill(
                &mut px,
                w,
                IRect::new(x, y, m * MODULES as i32, m * MODULES as i32),
                BLACK,
            );
            for (r, line) in bits(l.id(row, col)).iter().enumerate() {
                for (c, _) in line.iter().enumerate().filter(|(_, white)| **white) {
                    let at = IRect::new(x + (c as i32 + 1) * m, y + (r as i32 + 1) * m, m, m);
                    fill(&mut px, w, at, WHITE);
                }
            }
        }
    }
    px
}

const WHITE: [u8; 3] = [255; 3];
const BLACK: [u8; 3] = [0; 3];

/// Paints `r` (clipped to the picture) of a `w`-wide picture in `colour`.
fn fill(px: &mut [[u8; 3]], w: u32, r: IRect, colour: [u8; 3]) {
    let h = (px.len() / w as usize) as i32;
    for y in r.y.max(0)..r.bottom().min(h) {
        for x in r.x.max(0)..r.right().min(w as i32) {
            px[(y as u32 * w + x as u32) as usize] = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the marker whose top-left is at `x`, `y` (`m` pixels a module) from the
    /// picture, as a detector would once it has found the square: the border must be
    /// black, then the bits are looked up in every rotation.
    fn decode(px: &[[u8; 3]], w: u32, x: i32, y: i32, m: i32) -> Option<u16> {
        let at = |r: i32, c: i32| {
            let (cx, cy) = (x + c * m + m / 2, y + r * m + m / 2);
            px[(cy as u32 * w + cx as u32) as usize][0] > 127
        };
        let n = MODULES as i32;
        for i in 0..n {
            if at(0, i) || at(n - 1, i) || at(i, 0) || at(i, n - 1) {
                return None;
            }
        }
        let mut grid: [[bool; 4]; 4] =
            std::array::from_fn(|r| std::array::from_fn(|c| at(r as i32 + 1, c as i32 + 1)));
        let mut found = None;
        for _ in 0..4 {
            let v = grid
                .iter()
                .flatten()
                .fold(0u16, |v, &b| (v << 1) | u16::from(b));
            for (id, &d) in DICT_4X4_1000.iter().enumerate() {
                if d == v {
                    assert!(found.is_none(), "two markers read the same");
                    found = Some(id as u16);
                }
            }
            grid = std::array::from_fn(|r| std::array::from_fn(|c| grid[3 - c][r]));
        }
        found
    }

    #[test]
    fn every_marker_decodes_to_its_square_on_every_screen() {
        let screens = [
            (1920, 1080),
            (3840, 2160),
            (1080, 1920),
            (5120, 1440),
            (800, 600),
        ];
        let mut seen = std::collections::HashSet::new();
        for (i, &(w, h)) in screens.iter().enumerate() {
            // Side by side on one desktop: each its own block.
            let block = Block::of(i, screens.len());
            let px = render(w, h, block);
            let l = Layout::of(w, h, block);
            assert!(l.markers() <= u32::from(block.count), "{w}x{h}");
            for row in 0..l.rows {
                for col in (0..l.cols).filter(|&c| !Layout::black(row, c)) {
                    let (x, y) = l.marker_at(row, col);
                    let id = decode(&px, w, x, y, l.module as i32);
                    assert_eq!(id, Some(l.id(row, col)), "{w}x{h} {row},{col}");
                    assert!(seen.insert(id), "{id:?} on two screens");
                }
            }
        }
    }

    #[test]
    fn a_board_of_grid_squares_in_the_middle() {
        let l = Layout::of(1920, 1080, Block::ALL);
        // The Grid's 72 px squares there, whole, the board centred.
        assert_eq!((l.side, l.cols, l.rows), (72, 26, 15));
        assert_eq!((l.x, l.y), ((1920 - 26 * 72) / 2, 0));
        let px = render(1920, 1080, Block::ALL);
        // The top-left square is black, the one beside it white round its marker.
        let at = |x: i32, y: i32| px[(y as u32 * 1920 + x as u32) as usize];
        assert_eq!(at(l.x + 2, 2), BLACK);
        assert_eq!(at(l.x + 72 + 2, 2), WHITE);
        // A screen too tall or wide for its block: larger squares, never more markers.
        let small = Block::of(3, 4);
        let l = Layout::of(1080, 7680, small);
        assert!(l.markers() <= u32::from(small.count));
    }

    #[test]
    fn blocks_share_the_dictionary_without_overlap() {
        let blocks: Vec<Block> = (0..3).map(|i| Block::of(i, 3)).collect();
        for pair in blocks.windows(2) {
            assert_eq!(pair[0].first + pair[0].count, pair[1].first);
        }
        let last = blocks[2];
        assert!(usize::from(last.first + last.count) <= DICT_4X4_1000.len());
        assert_eq!(Block::of(0, 1), Block::ALL);
    }

    #[test]
    fn the_first_marker_is_opencvs() {
        // OpenCV's DICT_4X4_50 id 0: its rows read 1011 0101 0011 0010.
        let b = bits(0);
        assert_eq!(b[0], [true, false, true, true]);
        assert_eq!(b[3], [false, false, true, false]);
    }
}
