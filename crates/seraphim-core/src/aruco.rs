//! The ArUco pattern: OpenCV's 4 × 4 ArUco markers tiled over the screen.
//!
//! Each is in a cell the size of the Grid's squares and named under it (A1, A2 … B1), so
//! a camera or projection-mapping tool finds the screen's corners and cells, and a
//! person a spot.
//!
//! A marker's id is its cell's place, `row * cols + col`, in [`dict::DICT_4X4_1000`]
//! (OpenCV's `DICT_4X4_1000`; ids below 50 are also `DICT_4X4_50`'s).

mod dict;

pub use dict::DICT_4X4_1000;

use crate::model::IRect;

/// A marker's side, in modules: its 4 × 4 bits and the black border round them.
pub const MODULES: u32 = 6;
/// The marker's side as a share of its cell's shorter side; the rest is white round
/// it (the quiet zone a detector needs) and its name.
const MARKER_SHARE: f64 = 0.6;
/// The name's height under the marker, as a share of the cell's shorter side.
const LABEL_SHARE: f64 = 0.16;

/// How the screen is cut into cells: `cols` × `rows`, each `cell_w` × `cell_h` pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub cols: u32,
    pub rows: u32,
    pub cell_w: f64,
    pub cell_h: f64,
}

impl Layout {
    /// The cells of a `w` × `h` screen: about the Grid's squares
    /// ([`crate::patterns::grid_side`]), as many whole ones as fit across and down,
    /// stretched a little to fill it exactly, so the corner markers sit in the screen's
    /// corners. Larger when the screen would need more than the dictionary's markers.
    pub fn of(w: u32, h: u32) -> Layout {
        let (wf, hf) = (f64::from(w.max(1)), f64::from(h.max(1)));
        let mut side = crate::patterns::grid_side(w, h);
        loop {
            let cols = ((wf / side).round() as u32).max(1);
            let rows = ((hf / side).round() as u32).max(1);
            if (cols * rows) as usize <= DICT_4X4_1000.len() {
                return Layout {
                    cols,
                    rows,
                    cell_w: wf / f64::from(cols),
                    cell_h: hf / f64::from(rows),
                };
            }
            side *= 1.05;
        }
    }

    /// The marker id in the cell at `row`, `col`.
    pub fn id(&self, row: u32, col: u32) -> u16 {
        (row * self.cols + col) as u16
    }

    /// The cell's marker, whole pixels (`module` pixels a module): its left, top and
    /// module size.
    pub fn marker(&self, row: u32, col: u32) -> (i32, i32, i32) {
        let u = self.cell_w.min(self.cell_h);
        // Whole pixels a module, so each one is sharp.
        let module = ((u * MARKER_SHARE / f64::from(MODULES)).floor() as i32).max(1);
        let side = module * MODULES as i32;
        let label = self.label_h();
        let gap = module;
        let x0 = f64::from(col) * self.cell_w;
        let y0 = f64::from(row) * self.cell_h;
        let x = (x0 + (self.cell_w - f64::from(side)) / 2.0).round() as i32;
        let y = (y0 + (self.cell_h - f64::from(side + gap + label)) / 2.0).round() as i32;
        (x, y, module)
    }

    /// The name's height under each marker, pixels.
    fn label_h(&self) -> i32 {
        ((self.cell_w.min(self.cell_h) * LABEL_SHARE).round() as i32).max(5)
    }
}

/// The marker's bits, row by row: `true` is white. Its border is black round them.
pub fn bits(id: u16) -> [[bool; 4]; 4] {
    let v = DICT_4X4_1000[usize::from(id) % DICT_4X4_1000.len()];
    std::array::from_fn(|r| std::array::from_fn(|c| v & (1 << (15 - (r * 4 + c))) != 0))
}

/// The ArUco pattern's pixels (RGB, top-down): white, a marker in each cell with its
/// name under it in black seven-segment letters.
pub fn render(w: u32, h: u32) -> Vec<[u8; 3]> {
    let (w, h) = (w.max(1), h.max(1));
    let mut px = vec![WHITE; (w * h) as usize];
    let layout = Layout::of(w, h);
    let label = layout.label_h();
    for row in 0..layout.rows {
        for col in 0..layout.cols {
            let (x, y, m) = layout.marker(row, col);
            let side = m * MODULES as i32;
            fill(&mut px, w, IRect::new(x, y, side, side), BLACK);
            for (r, line) in bits(layout.id(row, col)).iter().enumerate() {
                for (c, _) in line.iter().enumerate().filter(|(_, white)| **white) {
                    let at = IRect::new(x + (c as i32 + 1) * m, y + (r as i32 + 1) * m, m, m);
                    fill(&mut px, w, at, WHITE);
                }
            }
            let name = crate::patterns::cell_name(row, col);
            let (mid_x, mid_y) = (x + side / 2, y + side + m + label / 2);
            for r in crate::patterns::seven_segment_text(&name, mid_x, mid_y, label) {
                fill(&mut px, w, r, BLACK);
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
    /// picture, as a camera's detector would once it has found the square: the border
    /// must be black, then the bits are looked up in every rotation.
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
    fn every_marker_decodes_to_its_cell() {
        for (w, h) in [
            (1920, 1080),
            (3840, 2160),
            (1080, 1920),
            (5120, 1440),
            (800, 600),
        ] {
            let px = render(w, h);
            let layout = Layout::of(w, h);
            assert!((layout.cols * layout.rows) as usize <= DICT_4X4_1000.len());
            for row in 0..layout.rows {
                for col in 0..layout.cols {
                    let (x, y, m) = layout.marker(row, col);
                    assert_eq!(
                        decode(&px, w, x, y, m),
                        Some(layout.id(row, col)),
                        "{w}x{h} {}",
                        crate::patterns::cell_name(row, col)
                    );
                }
            }
        }
    }

    #[test]
    fn cells_are_the_grids_squares_filling_the_screen() {
        let l = Layout::of(1920, 1080);
        // The Grid's 72 px squares there, as many whole ones as fit.
        assert_eq!((l.cols, l.rows), (27, 15));
        assert!((l.cell_w - 1920.0 / 27.0).abs() < 1e-9 && (l.cell_h - 72.0).abs() < 1e-9);
        // The corner markers are in the corners: inside the screen, near its sides.
        let (x, y, m) = l.marker(l.rows - 1, l.cols - 1);
        let side = m * MODULES as i32;
        assert!(x + side < 1920 && x + side > 1920 - 72);
        assert!(y + side < 1080 && y + side > 1080 - 72);
        // A very tall or wide screen: never more cells than markers.
        let l = Layout::of(1080, 7680);
        assert!((l.cols * l.rows) as usize <= DICT_4X4_1000.len());
    }

    #[test]
    fn the_first_marker_is_opencvs() {
        // OpenCV's DICT_4X4_50 id 0: its rows read 1011 0101 0011 0010.
        let b = bits(0);
        assert_eq!(b[0], [true, false, true, true]);
        assert_eq!(b[3], [false, false, true, false]);
    }
}
