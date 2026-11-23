//! Canvas layout maths (PLAN.md §6 "Layout maths").
//!
//! - [`physical`]: monitors sized by their real millimetres, keeping the desktop's
//!   left/right and above/below relationships, never overlapping.
//! - [`fit`]: scales a set of world rectangles (pixels or mm) into the canvas, leaving a
//!   header band above and a specs band below each row of tiles.

use crate::model::IRect;

/// Fallback density when no monitor reports a size: 96 dpi.
pub const MM_PER_PX_96DPI: f64 = 25.4 / 96.0;

/// A rectangle in canvas units (floating point).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl RectF {
    /// A rectangle at `x`, `y` of size `w` × `h`.
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    /// The right edge.
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    /// The bottom edge.
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    /// Overlap with more than `eps` of area on both axes (touching doesn't count).
    pub fn overlaps(&self, o: &RectF, eps: f64) -> bool {
        self.x < o.right() - eps
            && o.x < self.right() - eps
            && self.y < o.bottom() - eps
            && o.y < self.bottom() - eps
    }
}

impl From<IRect> for RectF {
    fn from(r: IRect) -> Self {
        Self::new(
            f64::from(r.x),
            f64::from(r.y),
            f64::from(r.w),
            f64::from(r.h),
        )
    }
}

/// Lays monitors out by physical size, in mm.
///
/// Each monitor is `size_mm` big (or its pixel size at the median density of the others
/// when unknown). Positions keep the desktop's order on each axis: if A ends at or before
/// B starts horizontally in pixels, A ends at or before B starts in mm too. Because two
/// desktop monitors are always separated on at least one axis, the result never
/// overlaps. Only approximately to scale between rows.
pub fn physical(monitors: &[(IRect, Option<(f64, f64)>)]) -> Vec<RectF> {
    let mut densities: Vec<f64> = monitors
        .iter()
        .filter_map(|(r, mm)| mm.filter(|_| r.w > 0).map(|(w, _)| w / f64::from(r.w)))
        .collect();
    densities.sort_by(f64::total_cmp);
    let f = densities
        .get(densities.len() / 2)
        .copied()
        .unwrap_or(MM_PER_PX_96DPI);

    let sizes: Vec<(f64, f64)> = monitors
        .iter()
        .map(|(r, mm)| mm.unwrap_or((f64::from(r.w) * f, f64::from(r.h) * f)))
        .collect();
    let xs = axis(monitors, &sizes, f, |r| (r.x, r.right()), |s| s.0);
    let ys = axis(monitors, &sizes, f, |r| (r.y, r.bottom()), |s| s.1);
    (0..monitors.len())
        .map(|i| RectF::new(xs[i], ys[i], sizes[i].0, sizes[i].1))
        .collect()
}

/// Positions along one axis: right after every monitor that ends before this one starts,
/// or the pixel start × f when there's none. Windows desktops are contiguous, so pixel
/// gaps between non-neighbours are always filled by other monitors and are dropped here.
fn axis(
    monitors: &[(IRect, Option<(f64, f64)>)],
    sizes: &[(f64, f64)],
    f: f64,
    span: impl Fn(&IRect) -> (i32, i32),
    len: impl Fn(&(f64, f64)) -> f64,
) -> Vec<f64> {
    let mut order: Vec<usize> = (0..monitors.len()).collect();
    order.sort_by_key(|&i| span(&monitors[i].0).0);
    let mut pos = vec![0.0; monitors.len()];
    for (k, &i) in order.iter().enumerate() {
        let (start, _) = span(&monitors[i].0);
        // Placed after the monitors that end before it; only a monitor with none of
        // those uses its own pixel position, so touching monitors stay touching.
        pos[i] = order[..k]
            .iter()
            .filter(|&&j| span(&monitors[j].0).1 <= start)
            .map(|&j| pos[j] + len(&sizes[j]))
            .reduce(f64::max)
            .unwrap_or(f64::from(start) * f);
    }
    pos
}

/// Where each tile goes on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    /// The monitor (preview) rectangle of each tile, in canvas coordinates.
    pub rects: Vec<RectF>,
    /// Canvas units per world unit.
    pub scale: f64,
}

/// Bands added around each tile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bands {
    /// Header above each tile (badge, title).
    pub header: f64,
    /// Specs below each tile.
    pub footer: f64,
    /// Empty space around everything.
    pub margin: f64,
    /// Largest scale allowed, so one small monitor isn't blown up to fill the canvas.
    pub max_scale: f64,
}

/// Scales `world` rectangles into `area`, centred.
///
/// Monitors are grouped into rows by how many others sit wholly above them; each row
/// below the first is pushed down by one header + footer band so labels never collide.
pub fn fit(world: &[RectF], area: RectF, bands: Bands) -> Fitted {
    if world.is_empty() {
        return Fitted {
            rects: Vec::new(),
            scale: 1.0,
        };
    }
    let min_x = world.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let min_y = world.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let max_x = world
        .iter()
        .map(RectF::right)
        .fold(f64::NEG_INFINITY, f64::max);
    let max_y = world
        .iter()
        .map(RectF::bottom)
        .fold(f64::NEG_INFINITY, f64::max);
    let (w, h) = ((max_x - min_x).max(1e-6), (max_y - min_y).max(1e-6));

    let levels = row_levels(world);
    let rows = levels.iter().max().map_or(1, |m| m + 1) as f64;
    let band = bands.header + bands.footer;

    let avail_w = (area.w - 2.0 * bands.margin).max(1.0);
    let avail_h = (area.h - 2.0 * bands.margin - rows * band).max(1.0);
    let scale = (avail_w / w)
        .min(avail_h / h)
        .min(bands.max_scale)
        .max(1e-6);

    let content_w = w * scale;
    let content_h = h * scale + rows * band;
    let ox = area.x + bands.margin + (avail_w - content_w) / 2.0;
    let oy = area.y + bands.margin + ((area.h - 2.0 * bands.margin) - content_h).max(0.0) / 2.0;

    let rects = world
        .iter()
        .zip(&levels)
        .map(|(r, &level)| {
            let level = level as f64;
            RectF::new(
                ox + (r.x - min_x) * scale,
                oy + bands.header * (level + 1.0) + bands.footer * level + (r.y - min_y) * scale,
                r.w * scale,
                r.h * scale,
            )
        })
        .collect();
    Fitted { rects, scale }
}

/// For each rect, the length of the longest chain of rects wholly above it.
fn row_levels(world: &[RectF]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..world.len()).collect();
    order.sort_by(|&a, &b| world[a].y.total_cmp(&world[b].y));
    let mut level = vec![0usize; world.len()];
    for (k, &i) in order.iter().enumerate() {
        level[i] = order[..k]
            .iter()
            .filter(|&&j| world[j].bottom() <= world[i].y + 1e-6)
            .map(|&j| level[j] + 1)
            .max()
            .unwrap_or(0);
    }
    level
}

/// The monitor index under a canvas point.
pub fn hit(rects: &[RectF], x: f64, y: f64) -> Option<usize> {
    rects
        .iter()
        .position(|r| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
}

/// A drawn alignment guide, in desktop pixels: a vertical line at `x` (`horizontal ==
/// false`) or a horizontal line at `y`, spanning `from..to` on the other axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guide {
    pub horizontal: bool,
    pub at: i32,
    pub from: i32,
    pub to: i32,
}

/// Whether two rectangles share an edge segment longer than zero (side by side or
/// stacked, touching, not overlapping).
pub fn touches(a: &IRect, b: &IRect) -> bool {
    let v_overlap = a.y.max(b.y) < a.bottom().min(b.bottom());
    let h_overlap = a.x.max(b.x) < a.right().min(b.right());
    ((a.right() == b.x || b.right() == a.x) && v_overlap)
        || ((a.bottom() == b.y || b.bottom() == a.y) && h_overlap)
}

/// Where a dragged monitor lands (PLAN.md §6 "Layout maths"): touching at least one other
/// monitor along an edge, overlapping none, as near as possible to where it was dropped.
///
/// Within `threshold` px its edges and centre snap to the others' edges and centres; the
/// guides for those alignments come back for drawing.
///
/// `others` are the other monitors' rectangles; `proposed` is the dragged one.
pub fn snap_drop(others: &[IRect], proposed: IRect, threshold: i32) -> (IRect, Vec<Guide>) {
    if others.is_empty() {
        return (proposed, Vec::new());
    }
    let (w, h) = (proposed.w, proposed.h);
    let mut best: Option<(i64, IRect)> = None;
    for o in others {
        // Against each side of `o`, sliding along that side as far as contact allows.
        // (fixed coordinate, stacked vertically?): right of, left of, below, above `o`.
        let sides = [
            (o.right(), false),
            (o.x - w, false),
            (o.bottom(), true),
            (o.y - h, true),
        ];
        for (fixed, stacked) in sides {
            let candidate = if stacked {
                let x = proposed.x.clamp(o.x - w + 1, o.right() - 1);
                let x = snap_axis(x, w, others.iter().map(|r| (r.x, r.w)), threshold);
                IRect::new(x.clamp(o.x - w + 1, o.right() - 1), fixed, w, h)
            } else {
                let y = proposed.y.clamp(o.y - h + 1, o.bottom() - 1);
                let y = snap_axis(y, h, others.iter().map(|r| (r.y, r.h)), threshold);
                IRect::new(fixed, y.clamp(o.y - h + 1, o.bottom() - 1), w, h)
            };
            if others.iter().any(|r| r.overlaps(&candidate)) {
                continue;
            }
            let d = i64::from(candidate.x - proposed.x).pow(2)
                + i64::from(candidate.y - proposed.y).pow(2);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, candidate));
            }
        }
    }
    let placed = best.map_or(proposed, |(_, r)| r);
    (placed, guides_for(others, &placed))
}

/// Snaps a start coordinate so the span's start, end or centre lines up with another's
/// start, end or centre, when within `threshold`.
fn snap_axis(start: i32, len: i32, spans: impl Iterator<Item = (i32, i32)>, threshold: i32) -> i32 {
    let mut best = (threshold + 1, start);
    for (s, l) in spans {
        let targets = [s, s + l, s + l / 2];
        for t in targets {
            for (offset, anchor) in [(0, start), (len, start + len), (len / 2, start + len / 2)] {
                let d = (anchor - t).abs();
                if d < best.0 {
                    best = (d, t - offset);
                }
            }
        }
    }
    if best.0 <= threshold { best.1 } else { start }
}

/// Alignment guides where `r`'s edges or centre exactly line up with another's.
pub fn guides_for(others: &[IRect], r: &IRect) -> Vec<Guide> {
    let mut out = Vec::new();
    for o in others {
        let span_v = (r.y.min(o.y), r.bottom().max(o.bottom()));
        let span_h = (r.x.min(o.x), r.right().max(o.right()));
        for x in [r.x, r.right(), r.x + r.w / 2] {
            if [o.x, o.right(), o.x + o.w / 2].contains(&x) {
                out.push(Guide {
                    horizontal: false,
                    at: x,
                    from: span_v.0,
                    to: span_v.1,
                });
            }
        }
        for y in [r.y, r.bottom(), r.y + r.h / 2] {
            if [o.y, o.bottom(), o.y + o.h / 2].contains(&y) {
                out.push(Guide {
                    horizontal: true,
                    at: y,
                    from: span_h.0,
                    to: span_h.1,
                });
            }
        }
    }
    out.sort_by_key(|g| (g.horizontal, g.at, g.from));
    out.dedup();
    out
}

/// Arrow-key nudge: moves `r` by (dx, dy) if it still touches another monitor and
/// overlaps none afterwards; otherwise it stays put (PLAN.md §6: slide along the shared
/// edge).
pub fn nudge(others: &[IRect], r: IRect, dx: i32, dy: i32) -> IRect {
    let moved = IRect::new(r.x + dx, r.y + dy, r.w, r.h);
    let ok = others.is_empty()
        || (others.iter().any(|o| touches(o, &moved))
            && !others.iter().any(|o| o.overlaps(&moved)));
    if ok { moved } else { r }
}

/// Moves everything so the primary sits at (0, 0), as Windows requires.
pub fn normalize(rects: &mut [IRect], primary: usize) {
    let Some(p) = rects.get(primary).copied() else {
        return;
    };
    for r in rects.iter_mut() {
        r.x -= p.x;
        r.y -= p.y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const BANDS: Bands = Bands {
        header: 40.0,
        footer: 44.0,
        margin: 24.0,
        max_scale: 1.0,
    };

    fn three() -> Vec<IRect> {
        vec![
            IRect::new(-2560, 200, 2560, 1440),
            IRect::new(0, 0, 3840, 2160),
            IRect::new(3840, -100, 1080, 1920),
        ]
    }

    #[test]
    fn physical_keeps_touching_and_order() {
        let mons: Vec<_> = three()
            .into_iter()
            .zip([
                Some((597.0, 336.0)),
                Some((597.0, 336.0)),
                Some((299.0, 531.0)),
            ])
            .collect();
        let r = physical(&mons);
        // Same size panels, so 27" 1440p and 27" 4K come out the same size.
        assert_eq!((r[0].w, r[0].h), (r[1].w, r[1].h));
        assert!(
            (r[0].right() - r[1].x).abs() < 1e-9,
            "touching stays touching"
        );
        assert!((r[1].right() - r[2].x).abs() < 1e-9);
        assert!(r[0].x < r[1].x && r[1].x < r[2].x);
    }

    #[test]
    fn physical_unknown_sizes_use_median_density() {
        let mons = vec![
            (IRect::new(0, 0, 1920, 1080), Some((480.0, 270.0))),
            (IRect::new(1920, 0, 1920, 1080), None),
        ];
        let r = physical(&mons);
        assert!((r[1].w - 480.0).abs() < 1e-9);
        let none = physical(&[(IRect::new(0, 0, 96, 96), None)]);
        assert!((none[0].w - 25.4).abs() < 1e-9);
    }

    #[test]
    fn fit_rows_get_bands() {
        // Two stacked monitors: the lower one is pushed down by one band.
        let world = vec![
            RectF::new(0.0, 0.0, 100.0, 50.0),
            RectF::new(0.0, 50.0, 100.0, 50.0),
        ];
        let f = fit(&world, RectF::new(0.0, 0.0, 1000.0, 1000.0), BANDS);
        assert_eq!(f.scale, 1.0);
        let gap = f.rects[1].y - f.rects[0].bottom();
        assert!((gap - (BANDS.header + BANDS.footer)).abs() < 1e-9);
        // Centred horizontally.
        assert!((f.rects[0].x - 450.0).abs() < 1e-9);
    }

    #[test]
    fn hit_test() {
        let f = fit(
            &three().into_iter().map(RectF::from).collect::<Vec<_>>(),
            RectF::new(0.0, 0.0, 900.0, 500.0),
            BANDS,
        );
        let c = f.rects[1];
        assert_eq!(hit(&f.rects, c.x + 1.0, c.y + 1.0), Some(1));
        assert_eq!(hit(&f.rects, -5.0, -5.0), None);
    }

    /// A random valid desktop: each monitor attached to an edge of an earlier one.
    fn desktop() -> impl Strategy<Value = Vec<IRect>> {
        prop::collection::vec(
            (
                640..4000i32,
                480..2500i32,
                0..4u8,
                0..1000usize,
                -1500..1500i32,
            ),
            1..6,
        )
        .prop_map(|specs| {
            let mut out: Vec<IRect> = Vec::new();
            for (w, h, side, anchor, slide) in specs {
                let r = match out.get(anchor % out.len().max(1)) {
                    None => IRect::new(0, 0, w, h),
                    Some(a) => match side {
                        0 => IRect::new(a.right(), a.y + slide, w, h),
                        1 => IRect::new(a.x - w, a.y + slide, w, h),
                        2 => IRect::new(a.x + slide, a.bottom(), w, h),
                        _ => IRect::new(a.x + slide, a.y - h, w, h),
                    },
                };
                if !out.iter().any(|o| o.overlaps(&r)) {
                    out.push(r);
                }
            }
            out
        })
    }

    #[test]
    fn drop_snaps_and_touches() {
        let a = IRect::new(0, 0, 1920, 1080);
        // Dropped with a gap to the right and slightly lower: lands touching, aligned top.
        let (r, guides) = snap_drop(&[a], IRect::new(2000, 10, 1920, 1080), 16);
        assert_eq!(r, IRect::new(1920, 0, 1920, 1080));
        assert!(guides.iter().any(|g| g.horizontal && g.at == 0));
        // Dropped overlapping: pushed out to the nearest side.
        let (r, _) = snap_drop(&[a], IRect::new(1800, 500, 1920, 1080), 0);
        assert!(touches(&a, &r) && !a.overlaps(&r), "{r:?}");
        // Far away below: still ends up touching.
        let (r, _) = snap_drop(&[a], IRect::new(300, 5000, 800, 600), 0);
        assert_eq!((r.y, r.x), (1080, 300));
    }

    #[test]
    fn nudging_keeps_contact() {
        let a = IRect::new(0, 0, 1920, 1080);
        let b = IRect::new(1920, 0, 1920, 1080);
        assert_eq!(nudge(&[a], b, 0, 10), IRect::new(1920, 10, 1920, 1080));
        // Moving right would break contact; moving left would overlap.
        assert_eq!(nudge(&[a], b, 1, 0), b);
        assert_eq!(nudge(&[a], b, -1, 0), b);
        // Sliding off the end loses contact.
        assert_eq!(
            nudge(&[a], IRect::new(1920, 1079, 100, 100), 0, 1),
            IRect::new(1920, 1079, 100, 100)
        );
    }

    #[test]
    fn normalizing_moves_primary_to_origin() {
        let mut rs = vec![
            IRect::new(-1920, 100, 1920, 1080),
            IRect::new(0, 0, 2560, 1440),
        ];
        normalize(&mut rs, 0);
        assert_eq!((rs[0].x, rs[0].y), (0, 0));
        assert_eq!((rs[1].x, rs[1].y), (1920, -100));
    }

    proptest! {
        /// Wherever a monitor is dropped, it ends up touching one and overlapping none.
        #[test]
        fn drop_always_touches_never_overlaps(rects in desktop(), x in -6000..9000i32, y in -5000..6000i32, w in 640..4000i32, h in 480..2500i32, t in 0..40i32) {
            let (r, _) = snap_drop(&rects, IRect::new(x, y, w, h), t);
            prop_assert!(!rects.iter().any(|o| o.overlaps(&r)), "{r:?} overlaps");
            prop_assert!(rects.iter().any(|o| touches(o, &r)), "{r:?} touches none of {rects:?}");
        }

        #[test]
        fn physical_never_overlaps(rects in desktop(), sizes in prop::collection::vec(prop::option::of((200.0..900.0f64, 150.0..600.0f64)), 6)) {
            let mons: Vec<_> = rects.iter().copied().zip(sizes).collect();
            let out = physical(&mons);
            for i in 0..out.len() {
                for j in i + 1..out.len() {
                    prop_assert!(!out[i].overlaps(&out[j], 1e-6), "{:?} vs {:?}", out[i], out[j]);
                }
            }
        }

        #[test]
        fn fitted_tiles_with_bands_stay_inside_and_apart(rects in desktop(), aw in 300.0..2000.0f64, ah in 300.0..1500.0f64) {
            let world: Vec<RectF> = rects.iter().copied().map(RectF::from).collect();
            let area = RectF::new(10.0, 20.0, aw, ah);
            let bands = Bands { max_scale: 10.0, ..BANDS };
            let f = fit(&world, area, bands);
            let tiles: Vec<RectF> = f.rects.iter().map(|r| RectF::new(r.x, r.y - bands.header, r.w, r.h + bands.header + bands.footer)).collect();
            for t in &tiles {
                prop_assert!(t.x >= area.x - 1e-6 && t.right() <= area.right() + 1e-6);
                // Vertically the bands can exceed tiny canvases; only check when there's room.
                if ah > 6.0 * (bands.header + bands.footer) + 2.0 * bands.margin {
                    prop_assert!(t.y >= area.y - 1e-6 && t.bottom() <= area.bottom() + 1e-6, "{t:?} in {area:?}");
                }
            }
            for i in 0..tiles.len() {
                for j in i + 1..tiles.len() {
                    prop_assert!(!tiles[i].overlaps(&tiles[j], 1e-6), "{:?} vs {:?}", tiles[i], tiles[j]);
                }
            }
        }
    }
}
