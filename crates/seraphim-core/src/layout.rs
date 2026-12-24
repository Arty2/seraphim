//! Canvas layout maths (PLAN.md §6 "Layout maths").
//!
//! - [`physical`]: monitors sized by their real millimetres, keeping the desktop's
//!   left/right and above/below relationships, never overlapping.
//! - [`fit`]: scales a set of world rectangles (pixels or mm) into the canvas, leaving a
//!   header band above and a specs band below each row of tiles.
//! - [`measured`]: a ruler line's length on the Physical canvas, in centimetres or inches.

use crate::model::IRect;
use crate::settings::MeasureUnits;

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

/// Room kept around the whole layout for labels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bands {
    /// Above the layout, for the top tiles' headers (badge, title).
    pub header: f64,
    /// Below the layout, for the bottom tiles' specs.
    pub footer: f64,
    /// Empty space around everything.
    pub margin: f64,
    /// Largest scale allowed, so one small monitor isn't blown up to fill the canvas.
    pub max_scale: f64,
}

/// Scales `world` rectangles into `area`, centred, keeping their relative places.
///
/// Monitors that touch on the desktop touch on the canvas (Windows
/// allows no gaps). The bands are kept once above and once below the whole layout; a
/// tile whose neighbour leaves no room for its labels puts them on another side or inside
/// (the canvas decides).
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

    let band = bands.header + bands.footer;

    let avail_w = (area.w - 2.0 * bands.margin).max(1.0);
    let avail_h = (area.h - 2.0 * bands.margin - band).max(1.0);
    let scale = (avail_w / w)
        .min(avail_h / h)
        .min(bands.max_scale)
        .max(1e-6);

    let content_w = w * scale;
    let content_h = h * scale + band;
    let ox = area.x + bands.margin + (avail_w - content_w) / 2.0;
    let oy = area.y + bands.margin + ((area.h - 2.0 * bands.margin) - content_h).max(0.0) / 2.0;

    let rects = world
        .iter()
        .map(|r| {
            RectF::new(
                ox + (r.x - min_x) * scale,
                oy + bands.header + (r.y - min_y) * scale,
                r.w * scale,
                r.h * scale,
            )
        })
        .collect();
    Fitted { rects, scale }
}

/// The size of an area that [`fit`] fills tightly with `world`.
///
/// `top` points more go above it (a band kept for buttons). As wide as `width` with the
/// height that follows, or (with `width` `None`) as tall as `height` with the width that
/// follows. Past `max_scale` the size stops growing. `None` for an empty world.
pub fn tight_size(
    world: &[RectF],
    bands: Bands,
    top: f64,
    width: Option<f64>,
    height: f64,
) -> Option<(f64, f64)> {
    let min_x = world.iter().map(|r| r.x).reduce(f64::min)?;
    let min_y = world.iter().map(|r| r.y).reduce(f64::min)?;
    let max_x = world.iter().map(RectF::right).reduce(f64::max)?;
    let max_y = world.iter().map(RectF::bottom).reduce(f64::max)?;
    let (w, h) = ((max_x - min_x).max(1e-6), (max_y - min_y).max(1e-6));
    let around_w = 2.0 * bands.margin;
    let around_h = top + 2.0 * bands.margin + bands.header + bands.footer;
    let scale = match width {
        Some(width) => (width - around_w) / w,
        None => (height - around_h) / h,
    }
    .clamp(1e-6, bands.max_scale);
    Some((around_w + w * scale, around_h + h * scale))
}

/// Whether some tile's header goes under it, needing room below the layout: one with
/// another tile above it and none below ([`label_slots`] puts it there).
pub fn header_goes_below(tiles: &[RectF]) -> bool {
    const EPS: f64 = 1e-6;
    let over = |a: &RectF, b: &RectF| {
        a.x < b.right() - EPS && a.right() > b.x + EPS && a.bottom() <= b.y + EPS
    };
    tiles
        .iter()
        .any(|t| tiles.iter().any(|o| over(o, t)) && !tiles.iter().any(|o| over(t, o)))
}

/// Where a tile's header or spec lines go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Above,
    Below,
    /// Beside the tile, level with its top.
    Right,
    Left,
    /// Over the tile's own top (header) or bottom (specs) edge.
    Inside,
}

/// Where one tile's labels go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Labels {
    pub header: Slot,
    pub specs: Slot,
}

/// The room a label takes outside tile `t` in `slot`: `h` tall and, beside the tile, `side`
/// wide, `after` further from where it would start (past a header there). `None` inside.
fn label_box(t: &RectF, slot: Slot, h: f64, side: f64, after: f64) -> Option<RectF> {
    match slot {
        Slot::Above => Some(RectF::new(t.x, t.y - after - h, t.w, h)),
        Slot::Below => Some(RectF::new(t.x, t.bottom() + after, t.w, h)),
        Slot::Right => Some(RectF::new(t.right(), t.y + after, side, h)),
        Slot::Left => Some(RectF::new(t.x - side, t.y + after, side, h)),
        Slot::Inside => None,
    }
}

/// How much two label boxes or tiles may overlap and still count as only touching.
const EPS: f64 = 1e-6;

/// Whether two rectangles overlap, not only touch.
fn overlap(a: &RectF, b: &RectF) -> bool {
    a.x < b.right() - EPS
        && b.x < a.right() - EPS
        && a.y < b.bottom() - EPS
        && b.y < a.bottom() - EPS
}

/// The free room on each side of a tile, up to the next tile or the area's edge.
struct Room {
    up: f64,
    down: f64,
    right: f64,
    left: f64,
}

/// The [`Room`] around tile `i`, for labels `labels_h` tall together.
fn room(tiles: &[RectF], i: usize, area: RectF, labels_h: f64) -> Room {
    let t = tiles[i];
    let others = || {
        tiles
            .iter()
            .enumerate()
            .filter(move |&(j, _)| j != i)
            .map(|(_, o)| o)
    };
    let across = |o: &RectF| o.x < t.right() - EPS && o.right() > t.x + EPS;
    // Side labels hang from the tile's top and can reach below a short tile: a
    // neighbour level with any of that strip is in the way.
    let side_bottom = t.bottom().max(t.y + labels_h);
    let beside = |o: &RectF| o.y < side_bottom - EPS && o.bottom() > t.y + EPS;
    Room {
        up: others()
            .filter(|o| across(o) && o.bottom() <= t.y + EPS)
            .map(|o| t.y - o.bottom())
            .fold(t.y - area.y, f64::min),
        down: others()
            .filter(|o| across(o) && o.y >= t.bottom() - EPS)
            .map(|o| o.y - t.bottom())
            .fold(area.bottom() - t.bottom(), f64::min),
        right: others()
            .filter(|o| beside(o) && o.x >= t.right() - EPS)
            .map(|o| o.x - t.right())
            .fold(area.right() - t.right(), f64::min),
        left: others()
            .filter(|o| beside(o) && o.right() <= t.x + EPS)
            .map(|o| t.x - o.right())
            .fold(t.x - area.x, f64::min),
    }
}

/// Places each tile's header and spec lines where its neighbours leave room.
///
/// The header is `head` tall and the spec lines `foot`; beside a tile either takes `side`
/// of width. Tiles touch, so each label tries, in order: its own side of the tile (header
/// above, specs below), the opposite one, the right, the left, and last inside the tile.
/// Specs never stack above a header; on a side they sit under the header when it's there
/// too and the tile is tall enough.
///
/// Labels don't overlap each other either: headers are placed before specs, and of each,
/// those with room on their own side first, whatever the tiles' order.
pub fn label_slots(tiles: &[RectF], area: RectF, head: f64, foot: f64, side: f64) -> Vec<Labels> {
    let rooms: Vec<Room> = (0..tiles.len())
        .map(|i| room(tiles, i, area, head + foot))
        .collect();
    let mut labels = vec![
        Labels {
            header: Slot::Inside,
            specs: Slot::Inside,
        };
        tiles.len()
    ];
    let mut taken: Vec<RectF> = Vec::with_capacity(2 * tiles.len());
    // Takes the first of `slots` no other label is in, or else leaves the label inside.
    let mut take = |t: &RectF, slots: &[(Slot, bool)], h: f64, header: Option<Slot>| {
        for &(slot, fits) in slots {
            let after = if header == Some(slot) { head } else { 0.0 };
            if let Some(b) = label_box(t, slot, h, side, after).filter(|_| fits)
                && !taken.iter().any(|o| overlap(o, &b))
            {
                taken.push(b);
                return slot;
            }
        }
        Slot::Inside
    };

    let mut order: Vec<usize> = (0..tiles.len()).collect();
    order.sort_by_key(|&i| rooms[i].up < head - EPS);
    for &i in &order {
        let r = &rooms[i];
        let slots = [
            (Slot::Above, r.up >= head - EPS),
            (Slot::Below, r.down >= head - EPS),
            (Slot::Right, r.right >= side - EPS),
            (Slot::Left, r.left >= side - EPS),
        ];
        labels[i].header = take(&tiles[i], &slots, head, None);
    }

    let below = |i: usize, header: Slot| {
        rooms[i].down - if header == Slot::Below { head } else { 0.0 } >= foot - EPS
    };
    order.sort_by_key(|&i| !below(i, labels[i].header));
    for &i in &order {
        let (r, header) = (&rooms[i], labels[i].header);
        // On a side shared with the header, the specs go under it: the tile must be
        // tall enough for both.
        let fits_beside = |s: Slot| header != s || tiles[i].h >= head + foot - EPS;
        let slots = [
            (Slot::Below, below(i, header)),
            (Slot::Above, header != Slot::Above && r.up >= foot - EPS),
            (
                Slot::Right,
                r.right >= side - EPS && fits_beside(Slot::Right),
            ),
            (Slot::Left, r.left >= side - EPS && fits_beside(Slot::Left)),
        ];
        labels[i].specs = take(&tiles[i], &slots, foot, Some(header));
    }
    labels
}

/// Where a window lands when sent from monitor `from` to monitor `to`.
///
/// Its size stays as it is (Windows rescales it for the other monitor's DPI itself), only
/// shrunk to fit when it's bigger than `to`. Its grab point (desktop px inside the window)
/// lands at `drop`, as a share of the window, and it's kept wholly on `to`.
pub fn send_window(
    window: IRect,
    grab: (i32, i32),
    drop: (i32, i32),
    _from: IRect,
    to: IRect,
) -> IRect {
    let (w, h) = (window.w.min(to.w).max(0), window.h.min(to.h).max(0));
    // The grab point keeps its place within the window, as a fraction.
    let fx = f64::from(grab.0 - window.x) / f64::from(window.w.max(1));
    let fy = f64::from(grab.1 - window.y) / f64::from(window.h.max(1));
    let x = drop.0 - (fx * f64::from(w)).round() as i32;
    let y = drop.1 - (fy * f64::from(h)).round() as i32;
    // `max` keeps the bounds ordered for a degenerate (empty) `to`, where `clamp` would panic.
    IRect::new(
        x.clamp(to.x, (to.right() - w).max(to.x)),
        y.clamp(to.y, (to.bottom() - h).max(to.y)),
        w,
        h,
    )
}

/// Where a window lands when brought from `from` to `to`, keeping its relative place.
///
/// That's [`send_window`] with its top-left corner as the grab point, dropped at the matching
/// spot on `to`.
pub fn bring_window(window: IRect, from: IRect, to: IRect) -> IRect {
    let fx = f64::from(window.x - from.x) / f64::from(from.w.max(1));
    let fy = f64::from(window.y - from.y) / f64::from(from.h.max(1));
    let drop = (
        to.x + (fx * f64::from(to.w)).round() as i32,
        to.y + (fy * f64::from(to.h)).round() as i32,
    );
    send_window(window, (window.x, window.y), drop, from, to)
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

/// An edge or centre of a dragged monitor in line with another's, for a canvas that isn't
/// drawn in desktop pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aligned {
    /// The other monitor's index.
    pub other: usize,
    /// Tops, middles or bottoms (`true`); lefts, middles or rights.
    pub horizontal: bool,
    /// Where along the dragged monitor: 0 its left or top, 0.5 its centre, 1 the far edge.
    pub mine: f32,
    /// The same along the other one.
    pub theirs: f32,
}

/// What [`guides_for`] finds, as edges and centres instead of desktop pixels.
pub fn aligned(others: &[IRect], r: &IRect) -> Vec<Aligned> {
    let at = |start: i32, len: i32| [(start, 0.0), (start + len, 1.0), (start + len / 2, 0.5)];
    let mut out = Vec::new();
    for (other, o) in others.iter().enumerate() {
        for (horizontal, mine, theirs) in [
            (false, at(r.x, r.w), at(o.x, o.w)),
            (true, at(r.y, r.h), at(o.y, o.h)),
        ] {
            for (a, mine) in mine {
                for (b, theirs) in theirs {
                    if a == b {
                        out.push(Aligned {
                            other,
                            horizontal,
                            mine,
                            theirs,
                        });
                    }
                }
            }
        }
    }
    out
}

/// The largest scale of the physical canvas, so an arrangement fits it as big as it does
/// in Pixels, where the largest is `per_px` (at least `least`).
pub fn physical_max_scale(rects: &[IRect], world: &[RectF], per_px: f64, least: f64) -> f64 {
    let left = rects.iter().map(|r| r.x).min();
    let right = rects.iter().map(IRect::right).max();
    let from = world.iter().map(|r| r.x).reduce(f64::min);
    let to = world.iter().map(RectF::right).reduce(f64::max);
    match (left, right, from, to) {
        (Some(l), Some(r), Some(a), Some(b)) if b - a > 0.0 => {
            (per_px * (f64::from(r) - f64::from(l)) / (b - a)).max(least)
        }
        _ => least,
    }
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

/// Where every monitor goes when monitor `i` changes size from `old` to `rects[i]`, its
/// top-left corner kept (a new resolution, orientation or scale).
///
/// Monitors that touched its right edge move by as much as that edge moved, and so do the
/// ones touching those in turn; the same for its bottom edge. Neighbours stay touching and
/// the arrangement keeps its shape, as Windows Settings reflows it. Resizing back moves
/// them back.
pub fn reflow(rects: &[IRect], i: usize, old: IRect) -> Vec<IRect> {
    let mut out = rects.to_vec();
    let Some(new) = rects.get(i).copied() else {
        return out;
    };
    let dx = new.right() - old.right();
    let dy = new.bottom() - old.bottom();
    // Before any move, so a monitor that's both right of and below the resized one moves
    // once in each direction, never twice in one.
    let right = chain(rects, i, old, Side::Right);
    let below = chain(rects, i, old, Side::Below);
    for j in right {
        out[j].x += dx;
    }
    for j in below {
        out[j].y += dy;
    }
    out
}

#[derive(Clone, Copy)]
enum Side {
    Right,
    Below,
}

/// The monitors reached from `from` (monitor `i`'s rectangle before the resize) by
/// touching one edge after another on `side`, by index, without `i`.
fn chain(rects: &[IRect], i: usize, from: IRect, side: Side) -> Vec<usize> {
    let next = |a: &IRect, b: &IRect| match side {
        Side::Right => b.x == a.right() && a.y.max(b.y) < a.bottom().min(b.bottom()),
        Side::Below => b.y == a.bottom() && a.x.max(b.x) < a.right().min(b.right()),
    };
    let mut found: Vec<usize> = Vec::with_capacity(rects.len());
    let mut frontier = vec![from];
    while let Some(a) = frontier.pop() {
        for (j, b) in rects.iter().enumerate() {
            if j != i && !found.contains(&j) && next(&a, b) {
                found.push(j);
                frontier.push(*b);
            }
        }
    }
    found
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

/// Lefts for boxes of `width` in one row between `lo` and `hi`, in the input's order.
///
/// Each is as near its preferred left as it can be without overlapping another (`gap`
/// apart). When they don't all fit, the ones that can't move further pile up at `lo`.
pub fn pack_row(prefs: &[f64], width: f64, gap: f64, lo: f64, hi: f64) -> Vec<f64> {
    let mut order: Vec<usize> = (0..prefs.len()).collect();
    order.sort_by(|&a, &b| prefs[a].total_cmp(&prefs[b]).then(a.cmp(&b)));
    let mut left = vec![0.0; prefs.len()];
    // Left to right: each at its preference, pushed right past the one before.
    let mut next = lo;
    for &i in &order {
        left[i] = prefs[i].max(next);
        next = left[i] + width + gap;
    }
    // Right to left: pulled back inside `hi`, and past the one after.
    let mut limit = hi - width;
    for &i in order.iter().rev() {
        left[i] = left[i].min(limit).max(lo);
        limit = left[i] - gap - width;
    }
    left
}

/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

/// A ruler line's length in `unit`, from its length in millimetres (the Physical canvas's
/// world units).
pub fn measured(mm: f64, unit: MeasureUnits) -> f64 {
    match unit {
        MeasureUnits::Centimeters => mm / 10.0,
        MeasureUnits::Inches => mm / MM_PER_INCH,
    }
}

/// How many dashes a line `len` long takes, how long each is and from one's start to the
/// next's: the first starts at one end, the last stops at the other. `None` for no line.
pub fn dashes(len: f32, dash: f32, gap: f32) -> Option<(usize, f32, f32)> {
    if len <= 0.0 {
        return None;
    }
    let n = ((len + gap) / (dash + gap)).round().max(1.0);
    let scale = len / (n * dash + (n - 1.0) * gap);
    Some((n as usize, dash * scale, (dash + gap) * scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_starts_and_ends_with_a_dash() {
        for len in [3.0, 10.0, 57.3, 354.0, 1920.5] {
            let (n, dash, step) = dashes(len, 6.0, 4.0).unwrap();
            let end = (n - 1) as f32 * step + dash;
            assert!((end - len).abs() < 0.01, "{len}: {end}");
        }
        assert_eq!(dashes(0.0, 6.0, 4.0), None);
    }

    #[test]
    fn a_row_of_boxes_never_overlaps_or_leaves_it() {
        let ok = |lefts: &[f64], w: f64, gap: f64, lo: f64, hi: f64| {
            let mut l = lefts.to_vec();
            l.sort_by(f64::total_cmp);
            l.windows(2).all(|p| p[1] - p[0] >= w + gap - 1e-9)
                && l.iter().all(|&x| x >= lo && x + w <= hi + 1e-9)
        };
        // Room for all: each stays where it wants.
        assert_eq!(
            pack_row(&[0.0, 500.0], 300.0, 10.0, 0.0, 1000.0),
            vec![0.0, 500.0]
        );
        // Two wanting the same spot: the second goes beside the first.
        assert_eq!(
            pack_row(&[100.0, 100.0], 300.0, 10.0, 0.0, 1000.0),
            vec![100.0, 410.0]
        );
        // Near the right edge: pushed back left, still apart (what clamping used to break).
        let l = pack_row(&[600.0, 650.0, 700.0], 300.0, 10.0, 0.0, 1000.0);
        assert!(ok(&l, 300.0, 10.0, 0.0, 1000.0), "{l:?}");
        assert_eq!(l, vec![80.0, 390.0, 700.0]);
        // Order of input is kept in the output, whatever the preferences' order.
        let l = pack_row(&[700.0, 0.0], 300.0, 10.0, 0.0, 1000.0);
        assert!(ok(&l, 300.0, 10.0, 0.0, 1000.0) && l[1] < l[0], "{l:?}");
    }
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

    /// A small 4K screen in cm is as wide as in Pixels.
    #[test]
    fn physical_fits_as_big_as_pixels() {
        let r = IRect::new(0, 0, 3840, 2160);
        let world = physical(&[(r, Some((600.0, 340.0)))]);
        let scale = physical_max_scale(&[r], &world, 0.3, 1.2);
        assert!((600.0 * scale - 3840.0 * 0.3).abs() < 1e-6);
        assert!((physical_max_scale(&[], &[], 0.3, 1.2) - 1.2).abs() < 1e-9);
    }

    #[test]
    fn aligned_names_the_edges_guides_are_drawn_at() {
        let others = [IRect::new(0, 0, 1920, 1080)];
        // Right of it, bottoms level.
        let got = aligned(&others, &IRect::new(1920, 360, 1280, 720));
        let edge = |horizontal, mine, theirs| Aligned {
            other: 0,
            horizontal,
            mine,
            theirs,
        };
        assert_eq!(got, [edge(false, 0.0, 1.0), edge(true, 1.0, 1.0)]);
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
    fn fit_keeps_monitors_touching() {
        // Two stacked monitors stay stacked: no band between them.
        let world = vec![
            RectF::new(0.0, 0.0, 100.0, 50.0),
            RectF::new(0.0, 50.0, 100.0, 50.0),
        ];
        let area = RectF::new(0.0, 0.0, 1000.0, 1000.0);
        let f = fit(&world, area, BANDS);
        assert_eq!(f.scale, 1.0);
        assert!((f.rects[1].y - f.rects[0].bottom()).abs() < 1e-9);
        // The bands are above and below the whole layout, inside the area.
        assert!(f.rects[0].y - BANDS.header >= area.y);
        assert!(f.rects[1].bottom() + BANDS.footer <= area.bottom());
        // Centred horizontally.
        assert!((f.rects[0].x - 450.0).abs() < 1e-9);
    }

    #[test]
    fn labels_move_where_there_is_room() {
        let area = RectF::new(0.0, 0.0, 1000.0, 1000.0);
        // Two stacked monitors: each keeps its labels on its free side, stacked.
        let stacked = vec![
            RectF::new(100.0, 100.0, 400.0, 200.0),
            RectF::new(100.0, 300.0, 400.0, 200.0),
        ];
        let l = label_slots(&stacked, area, 40.0, 40.0, 1e9);
        assert_eq!(
            l[0],
            Labels {
                header: Slot::Above,
                specs: Slot::Inside
            }
        );
        assert_eq!(
            l[1],
            Labels {
                header: Slot::Below,
                specs: Slot::Below
            }
        );
        // Hemmed in above and below: inside.
        let hemmed = vec![
            RectF::new(100.0, 0.0, 400.0, 100.0),
            RectF::new(100.0, 100.0, 400.0, 200.0),
            RectF::new(100.0, 300.0, 400.0, 700.0),
        ];
        let l = label_slots(&hemmed, area, 40.0, 40.0, 1e9);
        assert_eq!(
            l[1],
            Labels {
                header: Slot::Inside,
                specs: Slot::Inside
            }
        );
        // A lone monitor at the very top: header goes below, specs below it.
        let top = vec![RectF::new(100.0, 0.0, 400.0, 200.0)];
        let l = label_slots(&top, area, 40.0, 40.0, 1e9);
        assert_eq!(
            l[0],
            Labels {
                header: Slot::Below,
                specs: Slot::Below
            }
        );
        // Side by side, nothing above or below in the way.
        let side = vec![
            RectF::new(100.0, 100.0, 400.0, 200.0),
            RectF::new(500.0, 100.0, 400.0, 200.0),
        ];
        assert!(label_slots(&side, area, 40.0, 40.0, 1e9).iter().all(|l| *l
            == Labels {
                header: Slot::Above,
                specs: Slot::Below
            }));
    }

    #[test]
    fn labels_go_to_a_free_side_before_inside() {
        let area = RectF::new(0.0, 0.0, 1000.0, 1000.0);
        // Hemmed in above and below, free to the right: header and specs go right.
        let tiles = vec![
            RectF::new(100.0, 0.0, 400.0, 100.0),
            RectF::new(100.0, 100.0, 400.0, 200.0),
            RectF::new(100.0, 300.0, 400.0, 700.0),
        ];
        let l = label_slots(&tiles, area, 40.0, 40.0, 200.0);
        assert_eq!(
            l[1],
            Labels {
                header: Slot::Right,
                specs: Slot::Right
            }
        );
        // A neighbour on the right too: the left.
        let mut boxed = tiles.clone();
        boxed.push(RectF::new(500.0, 100.0, 400.0, 200.0));
        let l = label_slots(&boxed, area, 40.0, 40.0, 100.0);
        assert_eq!(l[1].header, Slot::Left);
        // Nowhere: inside.
        let l = label_slots(&boxed, area, 40.0, 40.0, 1000.0);
        assert_eq!(
            l[1],
            Labels {
                header: Slot::Inside,
                specs: Slot::Inside
            }
        );
    }

    #[test]
    fn side_labels_of_a_short_tile_avoid_a_neighbour_below_its_side() {
        let area = RectF::new(0.0, 0.0, 1000.0, 1000.0);
        // A 50-high tile hemmed above and below; a tile to its right starts just under its
        // bottom, where 80 px of side labels would reach.
        let tiles = vec![
            RectF::new(100.0, 0.0, 400.0, 100.0),
            RectF::new(100.0, 100.0, 400.0, 50.0),
            RectF::new(100.0, 150.0, 400.0, 850.0),
            RectF::new(500.0, 160.0, 400.0, 400.0),
        ];
        let l = label_slots(&tiles, area, 40.0, 40.0, 200.0);
        assert_ne!(l[1].header, Slot::Right);
        assert_ne!(l[1].specs, Slot::Right);
    }

    /// Where a label goes, as [`label_slots`] keeps it free.
    fn boxes(tiles: &[RectF], labels: &[Labels], head: f64, foot: f64, side: f64) -> Vec<RectF> {
        tiles
            .iter()
            .zip(labels)
            .flat_map(|(t, l)| {
                [
                    label_box(t, l.header, head, side, 0.0),
                    label_box(
                        t,
                        l.specs,
                        foot,
                        side,
                        if l.header == l.specs { head } else { 0.0 },
                    ),
                ]
            })
            .flatten()
            .collect()
    }

    #[test]
    fn side_labels_avoid_a_neighbours_labels() {
        // The demo's displays in pixels, in a window about 1300 points wide: the short
        // display 4 has no room for its specs below, and display 2's are at its right.
        let area = RectF::new(469.0, 87.0, 881.0, 557.0);
        let tiles = [
            RectF::new(650.0, 257.0, 341.0, 192.0),
            RectF::new(992.0, 289.0, 306.0, 128.0),
            RectF::new(522.0, 239.0, 127.0, 227.0),
            RectF::new(721.0, 450.0, 200.0, 133.0),
        ];
        let below = Labels {
            header: Slot::Above,
            specs: Slot::Below,
        };
        // Whichever display comes first, the one with its usual place keeps it.
        for order in [[0, 1, 2, 3], [3, 2, 1, 0]] {
            let l = label_slots(&order.map(|i| tiles[i]), area, 40.0, 47.0, 210.0);
            let of = |i: usize| l[order.iter().position(|&o| o == i).unwrap()];
            assert_eq!(of(1), below);
            assert_eq!(of(2), below);
            assert_eq!(
                of(3),
                Labels {
                    header: Slot::Below,
                    specs: Slot::Inside
                }
            );
        }
    }

    #[test]
    fn labels_in_a_gap_between_tiles_share_it_or_move() {
        // 60 between the two: the lower one's header fits, the upper one's specs don't too.
        let area = RectF::new(0.0, 0.0, 600.0, 1000.0);
        let tiles = [
            RectF::new(100.0, 100.0, 400.0, 200.0),
            RectF::new(100.0, 360.0, 400.0, 200.0),
        ];
        let l = label_slots(&tiles, area, 40.0, 47.0, 210.0);
        assert_eq!(l[1].header, Slot::Above);
        assert_eq!(l[0].specs, Slot::Inside);
    }

    proptest! {
        #[test]
        fn labels_never_overlap(world in desktop(), w in 300.0..1600.0f64, h in 300.0..1000.0f64) {
            let area = RectF::new(0.0, 0.0, w, h);
            let world: Vec<RectF> = world.into_iter().map(RectF::from).collect();
            let tiles = fit(&world, area, BANDS).rects;
            let l = label_slots(&tiles, area, 40.0, 47.0, 210.0);
            let b = boxes(&tiles, &l, 40.0, 47.0, 210.0);
            for (i, x) in b.iter().enumerate() {
                for y in &b[i + 1..] {
                    prop_assert!(!overlap(x, y), "{x:?} {y:?}");
                }
            }
        }
    }

    #[test]
    fn sending_to_an_empty_rectangle_doesnt_panic() {
        let w = IRect::new(0, 0, 800, 600);
        let r = send_window(
            w,
            (10, 10),
            (0, 0),
            IRect::new(0, 0, 1920, 1080),
            IRect::default(),
        );
        assert!(r.w >= 0 && r.h >= 0);
    }

    #[test]
    fn sending_a_window_keeps_its_size_and_stays_on_screen() {
        let big = IRect::new(0, 0, 3840, 2160);
        let small = IRect::new(3840, 0, 1920, 1080);
        // Grabbed at its middle, dropped in the small one's middle: same size.
        let w = IRect::new(960, 540, 800, 600);
        let r = send_window(w, (1360, 840), (4800, 540), big, small);
        assert_eq!((r.w, r.h), (800, 600), "same size");
        assert_eq!((r.x, r.y), (4400, 240), "grab point at the drop point");
        // Dropped at the far corner: pulled back onto the screen.
        let r = send_window(w, (1360, 840), (5759, 1079), big, small);
        assert!(r.right() <= small.right() && r.bottom() <= small.bottom());
        // Bigger than the target: shrunk to it.
        let huge = IRect::new(0, 0, 3840, 2160);
        let r = send_window(huge, (10, 10), (3900, 10), big, small);
        assert_eq!((r.w, r.h), (1920, 1080));
        assert_eq!((r.x, r.y), (small.x, small.y));
    }

    #[test]
    fn bringing_a_window_keeps_its_relative_place() {
        let from = IRect::new(0, 0, 2000, 1000);
        let to = IRect::new(-1000, 0, 1000, 500);
        let r = bring_window(IRect::new(500, 250, 400, 200), from, to);
        assert_eq!(r, IRect::new(-750, 125, 400, 200));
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
        /// Resizing any monitor in a row of them (side by side, any heights, tops
        /// staggered) keeps neighbours touching and none overlapping, and resizing it back
        /// puts everything back.
        #[test]
        // Tops within ±200 px and at least 480 px tall: neighbours always share an edge
        // segment, never just a corner.
        fn reflow_keeps_a_row_touching(specs in prop::collection::vec((640..4000i32, 480..2500i32, -200..200i32), 2..5), pick in 0..5usize, w in 640..4000i32, h in 480..2500i32) {
            let mut rects = Vec::new();
            let mut x = 0;
            for (rw, rh, y) in specs {
                rects.push(IRect::new(x, y, rw, rh));
                x += rw;
            }
            let i = pick % rects.len();
            let old = rects[i];
            let mut resized = rects.clone();
            resized[i] = IRect::new(old.x, old.y, w, h);
            let out = reflow(&resized, i, old);
            for k in 0..out.len() - 1 {
                prop_assert_eq!(out[k].right(), out[k + 1].x, "{:?}", out);
            }
            for a in 0..out.len() {
                for b in a + 1..out.len() {
                    prop_assert!(!out[a].overlaps(&out[b]), "{:?}", out);
                }
            }
            let mut back = out.clone();
            back[i] = old;
            prop_assert_eq!(reflow(&back, i, out[i]), rects);
        }
    }

    #[test]
    fn reflow_moves_the_monitor_below_too() {
        // A over B, C right of A.
        let rects = vec![
            IRect::new(0, 0, 1920, 1080),
            IRect::new(0, 1080, 1920, 1080),
            IRect::new(1920, 0, 1920, 1080),
        ];
        let old = rects[0];
        let mut resized = rects.clone();
        resized[0] = IRect::new(0, 0, 1080, 1920);
        let out = reflow(&resized, 0, old);
        assert_eq!(out[1], IRect::new(0, 1920, 1920, 1080));
        assert_eq!(out[2], IRect::new(1080, 0, 1920, 1080));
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
        fn fitted_tiles_stay_inside_and_apart(rects in desktop(), aw in 300.0..2000.0f64, ah in 300.0..1500.0f64) {
            let world: Vec<RectF> = rects.iter().copied().map(RectF::from).collect();
            let area = RectF::new(10.0, 20.0, aw, ah);
            let bands = Bands { max_scale: 10.0, ..BANDS };
            let f = fit(&world, area, bands);
            for t in &f.rects {
                prop_assert!(t.x >= area.x - 1e-6 && t.right() <= area.right() + 1e-6);
                // With the bands above and below everything.
                if ah > 2.0 * (bands.header + bands.footer) + 2.0 * bands.margin {
                    prop_assert!(t.y - bands.header >= area.y - 1e-6 && t.bottom() + bands.footer <= area.bottom() + 1e-6, "{t:?} in {area:?}");
                }
            }
            for i in 0..f.rects.len() {
                for j in i + 1..f.rects.len() {
                    prop_assert!(!f.rects[i].overlaps(&f.rects[j], 1e-6), "{:?} vs {:?}", f.rects[i], f.rects[j]);
                }
            }
        }
    }

    #[test]
    fn tight_size_keeps_the_layouts_shape() {
        let world = [
            RectF::new(0.0, 0.0, 1920.0, 1080.0),
            RectF::new(1920.0, 0.0, 1920.0, 1080.0),
        ];
        let bands = Bands {
            header: 24.0,
            footer: 0.0,
            margin: 12.0,
            max_scale: 0.3,
        };
        let (w, h) = tight_size(&world, bands, 44.0, Some(408.0), 0.0).unwrap();
        assert!((w - 408.0).abs() < 1e-9);
        // 384 points across for 3840 pixels: a tenth, so 108 tall, plus the bands.
        assert!((h - (44.0 + 24.0 + 24.0 + 108.0)).abs() < 1e-9);
        let (w2, h2) = tight_size(&world, bands, 44.0, None, h).unwrap();
        assert!((w2 - w).abs() < 1e-9 && (h2 - h).abs() < 1e-9);
        // The fitted tiles then fill it edge to edge (margins aside).
        let fitted = fit(&world, RectF::new(0.0, 44.0, w, h - 44.0), bands);
        assert!((fitted.rects[0].x - 12.0).abs() < 1e-9);
        assert!((fitted.rects[1].right() - (w - 12.0)).abs() < 1e-9);
        assert!(tight_size(&[], bands, 0.0, Some(10.0), 0.0).is_none());
    }

    #[test]
    fn a_header_goes_below_only_under_another_tile() {
        let tile = |x: f64, y: f64| RectF::new(x, y, 1920.0, 1080.0);
        assert!(!header_goes_below(&[tile(0.0, 0.0), tile(1920.0, 300.0)]));
        assert!(header_goes_below(&[tile(0.0, 0.0), tile(500.0, 1080.0)]));
        // Touching at a corner only: nothing is above it.
        assert!(!header_goes_below(&[tile(0.0, 0.0), tile(1920.0, 1080.0)]));
        // The room it asks for is where the header then goes, clear of the other tile.
        let world = [tile(0.0, 0.0), tile(0.0, 1080.0)];
        let bands = Bands {
            header: 24.0,
            footer: 24.0,
            margin: 12.0,
            max_scale: 1.0,
        };
        let (w, h) = tight_size(&world, bands, 0.0, Some(300.0), 0.0).unwrap();
        let area = RectF::new(0.0, 0.0, w, h);
        let slots = label_slots(&fit(&world, area, bands).rects, area, 24.0, 0.0, 72.0);
        assert_eq!(slots[0].header, Slot::Above);
        assert_eq!(slots[1].header, Slot::Below);
    }

    #[test]
    fn measured_in_centimetres_and_inches() {
        assert!((measured(254.0, MeasureUnits::Centimeters) - 25.4).abs() < 1e-9);
        assert!((measured(254.0, MeasureUnits::Inches) - 10.0).abs() < 1e-9);
    }
}
