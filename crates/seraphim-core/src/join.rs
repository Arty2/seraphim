//! Two monitors joined into one screen, as far as Seraphim is concerned.
//!
//! Windows has no public way for an app to make two displays one (that's the graphics
//! driver's NVIDIA Mosaic or AMD Eyefinity), so a join lives only in Seraphim: windows
//! maximize across the pair, and patterns, pictures, clocks and masks are drawn once for
//! the pair's size and split between the two screens. The two must touch along a whole
//! edge: side by side with the same height, or stacked with the same width.
//!
//! Two projectors that blend their edges in hardware each show the same strip of picture
//! at the shared edge: the **overlap**. The joined picture is then narrower than the two
//! screens side by side, and the strip is drawn on both. Windows keeps its arrangement
//! (displays can't overlap there); the overlap is only in how Seraphim splits its picture.
//!
//! The opposite, for monitors with frames (bezels), is a **gap**: the strip of picture that
//! would lie behind the two frames is left out, so the picture carries on straight across
//! them. The joined picture is then wider than the two screens. One signed value holds
//! either: positive an overlap, negative a gap.

use serde::{Deserialize, Serialize};

use crate::model::{IRect, Monitor, MonitorKey};

/// A joined pair, by the two monitors' keys (`a` left of or above `b` when made).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Join {
    pub a: MonitorKey,
    pub b: MonitorKey,
    /// Positive: pixels both screens show at their shared edge (projector edge blending).
    /// Negative: pixels of picture left out between them, behind the monitors' frames
    /// (bezel compensation). 0 for a plain join.
    #[serde(default)]
    pub overlap_px: i32,
    /// Show a dashed line at the seam, on the screens themselves and on the canvas, which
    /// shows an overlap's anyway. Off by default: on projectors the audience would see it.
    #[serde(default)]
    pub seam: bool,
    /// The desktop too: the following screen (right or lower) shows a live copy of the
    /// desktop shifted by the overlap or gap, so apps and the desktop carry across the
    /// seam like Seraphim's own pictures (an overlap's strip repeated, a gap's left out).
    /// Its far strip is then unseen (an overlap) or black (a gap). Off by default.
    #[serde(default)]
    pub desktop: bool,
    /// On the canvas, while one of the two is off: the other's picture fades out over the
    /// overlap, as the projectors' own edge blending has it. Only drawn there.
    #[serde(default = "on")]
    pub fade: bool,
}

/// What a join saved before it had the setting gets.
fn on() -> bool {
    true
}

impl Join {
    /// A plain join of `a` and `b`, no overlap, no seam line.
    pub fn new(a: MonitorKey, b: MonitorKey) -> Self {
        Self {
            a,
            b,
            overlap_px: 0,
            seam: false,
            desktop: false,
            fade: true,
        }
    }

    /// Whether this join has `key` as one of its two monitors.
    pub fn has(&self, key: &MonitorKey) -> bool {
        &self.a == key || &self.b == key
    }

    /// The other monitor of the pair.
    pub fn partner(&self, key: &MonitorKey) -> Option<&MonitorKey> {
        if &self.a == key {
            Some(&self.b)
        } else if &self.b == key {
            Some(&self.a)
        } else {
            None
        }
    }
}

/// How a pair sits: side by side, or one above the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Side by side, sharing a vertical edge.
    Across,
    /// Stacked, sharing a horizontal edge.
    Down,
}

/// How two monitors can be joined: which way, and which comes first (left or top).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub axis: Axis,
    /// `true` when the first monitor given is the left (or top) one.
    pub first_leads: bool,
}

/// Whether `a` and `b` can be joined, and how: they touch along a whole edge (side by side
/// with the same top and height, or stacked with the same left and width), and neither
/// duplicates another screen.
pub fn can_join(a: &Monitor, b: &Monitor) -> Option<Fit> {
    if a.key == b.key || a.mirror_of.is_some() || b.mirror_of.is_some() {
        return None;
    }
    let (ra, rb) = (a.rect, b.rect);
    let across = ra.y == rb.y && ra.h == rb.h;
    let down = ra.x == rb.x && ra.w == rb.w;
    if across && ra.right() == rb.x {
        Some(Fit {
            axis: Axis::Across,
            first_leads: true,
        })
    } else if across && rb.right() == ra.x {
        Some(Fit {
            axis: Axis::Across,
            first_leads: false,
        })
    } else if down && ra.bottom() == rb.y {
        Some(Fit {
            axis: Axis::Down,
            first_leads: true,
        })
    } else if down && rb.bottom() == ra.y {
        Some(Fit {
            axis: Axis::Down,
            first_leads: false,
        })
    } else {
        None
    }
}

/// The joined screen: its picture's size and the part each monitor shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub axis: Axis,
    /// The joined picture's size, pixels: the two screens less the overlap, or plus the
    /// gap.
    pub width: u32,
    pub height: u32,
    /// The overlap (positive) or gap (negative) actually used, capped either way at
    /// [`max_overlap`].
    pub overlap_px: i32,
    /// Each monitor and the part of the joined picture it shows (in the picture's
    /// pixels), the leading one (left or top) first.
    pub slices: [(MonitorKey, IRect); 2],
    /// The two monitors' rectangles together, on the desktop (no overlap: Windows has
    /// none): where a window maximized across the pair goes.
    pub desktop: IRect,
}

impl Span {
    /// The part of the joined picture `key` shows.
    pub fn slice(&self, key: &MonitorKey) -> Option<IRect> {
        self.slices.iter().find(|(k, _)| k == key).map(|(_, r)| *r)
    }

    /// Where the seam is in the joined picture: the overlap strip (both screens show
    /// it), the gap (neither does), or a line one pixel wide (tall) at the shared edge.
    pub fn seam(&self) -> IRect {
        let lead = self.slices[0].1;
        let o = self.overlap_px;
        let (start, len) = match self.axis {
            Axis::Across => (lead.right(), self.height as i32),
            Axis::Down => (lead.bottom(), self.width as i32),
        };
        let (from, width) = if o > 0 {
            (start - o, o)
        } else if o < 0 {
            (start, -o)
        } else {
            (start - 1, 1)
        };
        match self.axis {
            Axis::Across => IRect::new(from, 0, width, len),
            Axis::Down => IRect::new(0, from, len, width),
        }
    }

    /// The overlap's strip on `key`'s screen, in its own pixels, where its picture fades
    /// out when the pair is blended, and whether it's darkest at the strip's far end
    /// (right or bottom: the leading screen). `None` without an overlap.
    pub fn blended_strip(&self, key: &MonitorKey) -> Option<(IRect, bool)> {
        let o = self.overlap_px;
        let leads = &self.slices[0].0 == key;
        let r = self.slice(key).filter(|_| o > 0)?;
        let from = |len: i32| if leads { len - o } else { 0 };
        let strip = match self.axis {
            Axis::Across => IRect::new(from(r.w), 0, o, r.h),
            Axis::Down => IRect::new(0, from(r.h), r.w, o),
        };
        Some((strip, leads))
    }

    /// Where the seam lines go on each screen, in its own pixels (from its top-left
    /// corner), `thickness` pixels each, the leading screen first.
    ///
    /// Without an overlap (a plain join or a gap), one line on each screen at the edge
    /// they share. With one, the overlap has two edges (where the other screen's picture
    /// starts, and where this one's ends) and both screens show the strip, so each gets
    /// two lines: its own edge and, inside it, the far edge of the overlap.
    pub fn seam_lines(&self, thickness: i32) -> [(MonitorKey, Vec<IRect>); 2] {
        let [(lead_key, lead), (follow_key, follow)] = &self.slices;
        let o = self.overlap_px.max(0);
        let t = thickness.max(1);
        // Along the axis: where each line starts on the leading and the following screen.
        let (lead_len, follow_len) = match self.axis {
            Axis::Across => (lead.w, follow.w),
            Axis::Down => (lead.h, follow.h),
        };
        let (on_lead, on_follow): (Vec<i32>, Vec<i32>) = if o == 0 {
            (vec![lead_len - t], vec![0])
        } else {
            (
                vec![lead_len - o, lead_len - t],
                vec![0, (o - t).min(follow_len - t)],
            )
        };
        let line = |at: i32, size: &IRect| match self.axis {
            Axis::Across => IRect::new(at, 0, t, size.h),
            Axis::Down => IRect::new(0, at, size.w, t),
        };
        [
            (
                lead_key.clone(),
                on_lead.into_iter().map(|at| line(at, lead)).collect(),
            ),
            (
                follow_key.clone(),
                on_follow.into_iter().map(|at| line(at, follow)).collect(),
            ),
        ]
    }

    /// Where each screen's own desktop lies in the joined picture, the leading one first: on
    /// its slice, or, while the desktop is `carried` across the seam ([`Join::desktop`]), one
    /// right after the other, as Windows has them. Some may lie outside the picture.
    pub fn desktop_places(&self, carried: bool) -> [(MonitorKey, IRect); 2] {
        let [lead, (follow_key, slice)] = self.slices.clone();
        let mut follow = slice;
        if carried {
            match self.axis {
                Axis::Across => follow.x = lead.1.right(),
                Axis::Down => follow.y = lead.1.bottom(),
            }
        }
        [lead, (follow_key, follow)]
    }

    /// What the following screen's shifted desktop copies ([`Join::desktop`]).
    ///
    /// (where on the leading screen, where on the following one) for the leading
    /// screen's last strip, then the same for the following screen's own desktop, each
    /// in that screen's own pixels and placed in the following screen's. With a gap the
    /// first is empty (nothing repeats) and the second starts the gap's width in (that
    /// strip lies behind the frames), leaving the far strip black. `None` for a plain
    /// join.
    pub fn desktop_copies(&self) -> Option<[(IRect, IRect); 2]> {
        let o = self.overlap_px;
        let (lead, follow) = (self.slices[0].1, self.slices[1].1);
        if o < 0 {
            let g = -o;
            let none = IRect::new(0, 0, 0, 0);
            return Some(match self.axis {
                Axis::Across => [
                    (none, none),
                    (
                        IRect::new(g, 0, follow.w - g, follow.h),
                        IRect::new(0, 0, follow.w - g, follow.h),
                    ),
                ],
                Axis::Down => [
                    (none, none),
                    (
                        IRect::new(0, g, follow.w, follow.h - g),
                        IRect::new(0, 0, follow.w, follow.h - g),
                    ),
                ],
            });
        }
        if o == 0 {
            return None;
        }
        Some(match self.axis {
            Axis::Across => [
                (
                    IRect::new(lead.w - o, 0, o, lead.h),
                    IRect::new(0, 0, o, follow.h),
                ),
                (
                    IRect::new(0, 0, follow.w - o, follow.h),
                    IRect::new(o, 0, follow.w - o, follow.h),
                ),
            ],
            Axis::Down => [
                (
                    IRect::new(0, lead.h - o, lead.w, o),
                    IRect::new(0, 0, follow.w, o),
                ),
                (
                    IRect::new(0, 0, follow.w, follow.h - o),
                    IRect::new(0, o, follow.w, follow.h - o),
                ),
            ],
        })
    }

    /// The overlap (positive) or gap (negative) as a share of the two screens together,
    /// percent (Inspector).
    pub fn overlap_pct(&self) -> f64 {
        let along = match self.axis {
            Axis::Across => self.width,
            Axis::Down => self.height,
        };
        let whole = along as i32 + self.overlap_px;
        if whole <= 0 {
            0.0
        } else {
            f64::from(self.overlap_px) * 100.0 / f64::from(whole)
        }
    }
}

/// The largest overlap (or gap) two screens can have: half the narrower one along the
/// axis. A larger overlap would show one screen's whole picture on the other; real
/// frames are far narrower than that.
pub fn max_overlap(a: &Monitor, b: &Monitor, axis: Axis) -> u32 {
    let len = |m: &Monitor| match axis {
        Axis::Across => m.rect.w,
        Axis::Down => m.rect.h,
    };
    (len(a).min(len(b)).max(0) / 2) as u32
}

/// Pixels for an overlap or gap given as a percent of the two screens together (the
/// Inspector's % fields), rounded.
pub fn overlap_from_pct(a: &Monitor, b: &Monitor, axis: Axis, pct: f64) -> u32 {
    let whole = match axis {
        Axis::Across => a.rect.w + b.rect.w,
        Axis::Down => a.rect.h + b.rect.h,
    };
    (f64::from(whole.max(0)) * pct.clamp(0.0, 100.0) / 100.0).round() as u32
}

/// The joined screen for `join`, from the connected monitors; `None` when either monitor
/// is missing or they no longer touch as a join needs.
pub fn span(join: &Join, monitors: &[Monitor]) -> Option<Span> {
    let a = monitors.iter().find(|m| m.key == join.a)?;
    let b = monitors.iter().find(|m| m.key == join.b)?;
    let fit = can_join(a, b)?;
    let (lead, follow) = if fit.first_leads { (a, b) } else { (b, a) };
    let max = max_overlap(a, b, fit.axis) as i32;
    let o = join.overlap_px.clamp(-max, max);
    let (lw, lh) = (lead.rect.w, lead.rect.h);
    let (fw, fh) = (follow.rect.w, follow.rect.h);
    let (width, height, follow_at) = match fit.axis {
        Axis::Across => (lw + fw - o, lh, IRect::new(lw - o, 0, fw, fh)),
        Axis::Down => (lw, lh + fh - o, IRect::new(0, lh - o, fw, fh)),
    };
    let desktop = IRect::new(
        lead.rect.x,
        lead.rect.y,
        follow.rect.right() - lead.rect.x,
        follow.rect.bottom() - lead.rect.y,
    );
    Some(Span {
        axis: fit.axis,
        width: width.max(1) as u32,
        height: height.max(1) as u32,
        overlap_px: o,
        slices: [
            (lead.key.clone(), IRect::new(0, 0, lw, lh)),
            (follow.key.clone(), follow_at),
        ],
        desktop,
    })
}

/// Where a window "maximized" across a joined pair goes.
///
/// The two screens' work areas (`work`, each screen less its taskbar) side by side, as
/// tall (or wide, stacked) as both allow, so it covers neither taskbar.
pub fn work_area(axis: Axis, work: [IRect; 2]) -> IRect {
    let [a, b] = work;
    match axis {
        Axis::Across => {
            let (left, right) = (a.x.min(b.x), a.right().max(b.right()));
            let (top, bottom) = (a.y.max(b.y), a.bottom().min(b.bottom()));
            IRect::new(left, top, right - left, (bottom - top).max(1))
        }
        Axis::Down => {
            let (top, bottom) = (a.y.min(b.y), a.bottom().max(b.bottom()));
            let (left, right) = (a.x.max(b.x), a.right().min(b.right()));
            IRect::new(left, top, (right - left).max(1), bottom - top)
        }
    }
}

/// A joined pair as apps' own maximize sees it: Windows fills one of its screens, and
/// Seraphim takes the window on across both ([`Self::across`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaximizeArea {
    /// The two screens, each with its work area (the screen less its taskbar).
    pub screens: [(IRect, IRect); 2],
    /// What a window maximized across the pair covers.
    pub area: IRect,
    /// The other screens, which a maximized window's frame mustn't spill onto.
    pub others: Vec<IRect>,
}

/// The widest invisible frame a maximized window hangs past its screen's edges, pixels:
/// 8 at 100 %, growing with the scale. More than this isn't a frame.
const FRAME_MAX: i32 = 48;

impl MaximizeArea {
    /// Whether a window at `r` is on the pair, by where its middle is.
    pub fn holds(&self, r: IRect) -> bool {
        self.screen_of(r).is_some()
    }

    fn screen_of(&self, r: IRect) -> Option<&(IRect, IRect)> {
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        self.screens.iter().find(|(s, _)| s.contains(cx, cy))
    }

    /// Which of the two screens a maximized window at `r` fills by itself (0 the left or
    /// upper one), or `None` when it's across both, or elsewhere.
    pub fn half_of(&self, r: IRect) -> Option<usize> {
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        let near = |a: i32, b: i32| (a - b).abs() <= 2 * FRAME_MAX;
        self.screens
            .iter()
            .position(|(s, w)| s.contains(cx, cy) && near(r.w, w.w) && near(r.h, w.h))
    }

    /// Where a window Windows just maximized at `r` goes to cover the pair.
    ///
    /// Its frame hangs past the new edges as it did past the old ones, except onto another
    /// screen. `None` when it isn't on the pair, or is full screen (over the taskbar) and
    /// not maximized.
    pub fn across(&self, r: IRect) -> Option<IRect> {
        let (screen, work) = self.screen_of(r)?;
        if r == *screen && screen != work {
            return None;
        }
        // One across already hangs past the pair, not past the screen its middle is on.
        let near = |a: i32, b: i32| (a - b).abs() <= FRAME_MAX;
        let covers = near(r.x, self.area.x)
            && near(r.y, self.area.y)
            && near(r.right(), self.area.right())
            && near(r.bottom(), self.area.bottom());
        let work = if covers { &self.area } else { work };
        let frame = |past: i32| if past <= FRAME_MAX { past.max(0) } else { 0 };
        let a = self.area;
        let free = |strip: IRect| !self.others.iter().any(|o| o.overlaps(&strip));
        let keep = |past: i32, strip: fn(IRect, i32) -> IRect| {
            let past = frame(past);
            if past > 0 && free(strip(a, past)) {
                past
            } else {
                0
            }
        };
        let left = keep(work.x - r.x, |a, p| IRect::new(a.x - p, a.y, p, a.h));
        let top = keep(work.y - r.y, |a, p| IRect::new(a.x, a.y - p, a.w, p));
        let right = keep(r.right() - work.right(), |a, p| {
            IRect::new(a.right(), a.y, p, a.h)
        });
        let bottom = keep(r.bottom() - work.bottom(), |a, p| {
            IRect::new(a.x, a.bottom(), a.w, p)
        });
        Some(IRect::new(
            a.x - left,
            a.y - top,
            a.w + left + right,
            a.h + top + bottom,
        ))
    }
}

/// The join `key` belongs to, if any.
pub fn join_of<'a>(joins: &'a [Join], key: &MonitorKey) -> Option<&'a Join> {
    joins.iter().find(|j| j.has(key))
}

/// Cuts the part `slice` of a picture `width` pixels wide (top-down, 4 bytes a pixel) into
/// a picture of its own; pixels outside the picture are black.
pub fn crop(pixels: &[u8], width: u32, height: u32, slice: IRect) -> Vec<u8> {
    let (sw, sh) = (slice.w.max(0) as usize, slice.h.max(0) as usize);
    let mut out = vec![0u8; sw * sh * 4];
    out.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    let (w, h) = (width as i32, height as i32);
    for y in 0..slice.h.max(0) {
        let sy = slice.y + y;
        if !(0..h).contains(&sy) {
            continue;
        }
        let x0 = slice.x.max(0);
        let x1 = slice.right().min(w);
        if x0 >= x1 {
            continue;
        }
        let src = (sy as usize * w as usize + x0 as usize) * 4;
        let len = (x1 - x0) as usize * 4;
        let dst = (y as usize * sw + (x0 - slice.x) as usize) * 4;
        out[dst..dst + len].copy_from_slice(&pixels[src..src + len]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ColorState, Mode, OutputTech, Rotation, TargetRef};

    #[test]
    fn the_desktops_lie_in_the_joined_picture() {
        let (a, b) = (mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1920, 1080));
        let mut join = Join::new(a.key.clone(), b.key.clone());
        join.overlap_px = 200;
        let whole = span(&join, &[a, b]).unwrap();
        assert_eq!((whole.width, whole.height), (3640, 1080));
        let at = |carried| whole.desktop_places(carried).map(|(_, r)| r.x);
        // Over each other as the projectors blend them, or carried on.
        assert_eq!(at(false), [0, 1720]);
        assert_eq!(at(true), [0, 1920]);
    }

    fn mon(n: u32, x: i32, y: i32, w: i32, h: i32) -> Monitor {
        Monitor {
            key: MonitorKey::new("SEC", 1, Some(n), None, ""),
            number: n,
            gdi_name: format!("\\\\.\\DISPLAY{n}"),
            target: TargetRef {
                adapter_luid: 1,
                target_id: n,
                source_id: n,
            },
            friendly_name: String::new(),
            device_path: String::new(),
            container_id: None,
            adapter_name: None,
            output: OutputTech::Hdmi,
            via_usb: None,
            rect: IRect::new(x, y, w, h),
            primary: n == 1,
            rotation: Rotation::Landscape,
            mode: Mode {
                width: w as u32,
                height: h as u32,
                refresh_mhz: 60_000,
            },
            scale_pct: Some(100),
            scale_options: vec![100],
            mirror_of: None,
            nickname: None,
            size_override_mm: None,
            modes: Vec::new(),
            color: ColorState::default(),
            edid_raw: None,
            edid: None,
        }
    }

    #[test]
    fn only_screens_sharing_a_whole_edge_join() {
        let left = mon(1, 0, 0, 1920, 1080);
        let right = mon(2, 1920, 0, 1920, 1080);
        let fit = can_join(&left, &right).unwrap();
        assert_eq!(fit.axis, Axis::Across);
        assert!(fit.first_leads);
        assert!(
            !can_join(&right, &left).unwrap().first_leads,
            "either order"
        );
        // Stacked, same width.
        let below = mon(3, 0, 1080, 1920, 1080);
        assert_eq!(can_join(&left, &below).unwrap().axis, Axis::Down);
        // A gap, an offset, another height, itself, a duplicate: no.
        assert!(can_join(&left, &mon(4, 1930, 0, 1920, 1080)).is_none());
        assert!(can_join(&left, &mon(4, 1920, 200, 1920, 1080)).is_none());
        assert!(can_join(&left, &mon(4, 1920, 0, 2560, 1440)).is_none());
        assert!(can_join(&left, &left).is_none());
        let mut dup = right.clone();
        dup.mirror_of = Some(1);
        assert!(can_join(&left, &dup).is_none());
    }

    #[test]
    fn a_span_is_both_screens_less_the_overlap() {
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1920, 1080)];
        // Made from the right one: the left still leads.
        let mut j = Join::new(ms[1].key.clone(), ms[0].key.clone());
        let plain = span(&j, &ms).unwrap();
        assert_eq!((plain.width, plain.height), (3840, 1080));
        assert_eq!(plain.slices[0].0, ms[0].key);
        assert_eq!(
            plain.slice(&ms[1].key),
            Some(IRect::new(1920, 0, 1920, 1080))
        );
        assert_eq!(plain.desktop, IRect::new(0, 0, 3840, 1080));
        assert_eq!(plain.overlap_pct(), 0.0);

        // 384 px blended: 10 % of the pair; the right screen starts 384 px earlier, so
        // the strip shows on both.
        j.overlap_px = 384;
        let blend = span(&j, &ms).unwrap();
        assert_eq!(blend.width, 3840 - 384);
        assert_eq!(
            blend.slice(&ms[1].key),
            Some(IRect::new(1536, 0, 1920, 1080))
        );
        assert!((blend.overlap_pct() - 10.0).abs() < 1e-9);
        let left = blend.slice(&ms[0].key).unwrap();
        let right = blend.slice(&ms[1].key).unwrap();
        assert_eq!(left.right() - right.x, 384, "the strip both show");
        assert_eq!(blend.seam(), IRect::new(1536, 0, 384, 1080));
        // The desktop rectangle doesn't shrink: Windows has no overlap.
        assert_eq!(blend.desktop, plain.desktop);
    }

    #[test]
    fn a_blended_pair_fades_towards_each_others_edge() {
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        assert_eq!(span(&j, &ms).unwrap().blended_strip(&ms[0].key), None);
        j.overlap_px = 384;
        let s = span(&j, &ms).unwrap();
        let strip = |x| IRect::new(x, 0, 384, 1080);
        assert_eq!(s.blended_strip(&ms[0].key), Some((strip(1536), true)));
        assert_eq!(s.blended_strip(&ms[1].key), Some((strip(0), false)));
        // A gap has nothing to blend.
        j.overlap_px = -40;
        assert_eq!(span(&j, &ms).unwrap().blended_strip(&ms[0].key), None);
        // One above the other: the lower one's strip is along its top.
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 0, 1080, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        j.overlap_px = 100;
        let s = span(&j, &ms).unwrap();
        assert_eq!(
            s.blended_strip(&ms[1].key),
            Some((IRect::new(0, 0, 1920, 100), false))
        );
    }

    #[test]
    fn an_overlap_has_two_seams_on_each_screen() {
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        // No overlap: one line each, at the shared edge.
        let [(a, on_a), (b, on_b)] = span(&j, &ms).unwrap().seam_lines(3);
        assert_eq!((a, b), (ms[0].key.clone(), ms[1].key.clone()));
        assert_eq!(on_a, [IRect::new(1917, 0, 3, 1080)]);
        assert_eq!(on_b, [IRect::new(0, 0, 3, 1080)]);
        // 384 px blended: the left screen marks where the right one's picture starts
        // (384 px in from its edge) and its own edge; the right screen its own edge and
        // where the left one's picture ends.
        j.overlap_px = 384;
        let [(_, on_a), (_, on_b)] = span(&j, &ms).unwrap().seam_lines(3);
        assert_eq!(
            on_a,
            [IRect::new(1536, 0, 3, 1080), IRect::new(1917, 0, 3, 1080)]
        );
        assert_eq!(
            on_b,
            [IRect::new(0, 0, 3, 1080), IRect::new(381, 0, 3, 1080)]
        );
        // The same picture under each pair of lines: the overlap seen from both sides.
        let s = span(&j, &ms).unwrap();
        let (la, lb) = (s.slices[0].1, s.slices[1].1);
        assert_eq!(
            la.x + on_a[0].x,
            lb.x + on_b[0].x,
            "where the right picture starts"
        );
        assert_eq!(
            la.x + on_a[1].right(),
            lb.x + on_b[1].right(),
            "where the left one ends"
        );
        // Stacked: horizontal lines.
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 0, 1080, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        j.overlap_px = 100;
        let [(_, on_a), (_, on_b)] = span(&j, &ms).unwrap().seam_lines(2);
        assert_eq!(
            on_a,
            [IRect::new(0, 980, 1920, 2), IRect::new(0, 1078, 1920, 2)]
        );
        assert_eq!(
            on_b,
            [IRect::new(0, 0, 1920, 2), IRect::new(0, 98, 1920, 2)]
        );
    }

    #[test]
    fn the_overlap_is_capped_at_half_the_narrower_screen() {
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1280, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        j.overlap_px = 5000;
        let s = span(&j, &ms).unwrap();
        assert_eq!(s.overlap_px, 640);
        j.overlap_px = -5000;
        assert_eq!(span(&j, &ms).unwrap().overlap_px, -640, "a gap too");
        assert_eq!(max_overlap(&ms[0], &ms[1], Axis::Across), 640);
        assert_eq!(overlap_from_pct(&ms[0], &ms[1], Axis::Across, 10.0), 320);
    }

    #[test]
    fn stacked_screens_span_downwards() {
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 0, 1080, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        j.overlap_px = 100;
        let s = span(&j, &ms).unwrap();
        assert_eq!((s.width, s.height), (1920, 2060));
        assert_eq!(s.slice(&ms[1].key), Some(IRect::new(0, 980, 1920, 1080)));
        assert_eq!(s.seam(), IRect::new(0, 980, 1920, 100));
    }

    #[test]
    fn a_join_that_no_longer_fits_has_no_span() {
        let mut ms = vec![mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1920, 1080)];
        let j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        ms[1].rect.y = 100;
        assert!(span(&j, &ms).is_none(), "moved apart");
        assert!(span(&j, &ms[..1]).is_none(), "unplugged");
    }

    #[test]
    fn crop_cuts_a_slice_and_blacks_out_what_is_off_the_picture() {
        // A 4×2 picture whose pixels count up.
        let pixels: Vec<u8> = (0..8u8).flat_map(|i| [i, i, i, 255]).collect();
        let part = crop(&pixels, 4, 2, IRect::new(2, 0, 2, 2));
        assert_eq!(
            part.chunks(4).map(|p| p[0]).collect::<Vec<_>>(),
            [2, 3, 6, 7]
        );
        let off = crop(&pixels, 4, 2, IRect::new(3, 1, 2, 2));
        assert_eq!(
            off.chunks(4).map(|p| p[0]).collect::<Vec<_>>(),
            [7, 0, 0, 0]
        );
        assert!(off.chunks(4).all(|p| p[3] == 255), "opaque");
    }

    #[test]
    fn a_spanned_window_covers_neither_taskbar() {
        // The taskbar (40 px) on the left screen only: the window is the right screen's
        // full height less those 40 px, across both.
        let work = [
            IRect::new(0, 0, 1920, 1040),
            IRect::new(1920, 0, 1920, 1080),
        ];
        assert_eq!(work_area(Axis::Across, work), IRect::new(0, 0, 3840, 1040));
        let stacked = [
            IRect::new(0, 0, 1920, 1080),
            IRect::new(60, 1080, 1860, 1040),
        ];
        assert_eq!(
            work_area(Axis::Down, stacked),
            IRect::new(60, 0, 1860, 2120)
        );
    }

    #[test]
    fn the_shifted_desktop_repeats_the_overlap_and_drops_the_far_strip() {
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        assert!(
            span(&j, &ms).unwrap().desktop_copies().is_none(),
            "no overlap"
        );
        j.overlap_px = 384;
        let [(strip_from, strip_to), (own_from, own_to)] =
            span(&j, &ms).unwrap().desktop_copies().unwrap();
        // The left screen's last 384 px, at the start of the right one...
        assert_eq!(strip_from, IRect::new(1536, 0, 384, 1080));
        assert_eq!(strip_to, IRect::new(0, 0, 384, 1080));
        // ...then the right screen's own desktop, moved over; its last 384 px unseen.
        assert_eq!(own_from, IRect::new(0, 0, 1536, 1080));
        assert_eq!(own_to, IRect::new(384, 0, 1536, 1080));
        assert_eq!(strip_to.right(), own_to.x, "edge to edge");
        assert_eq!(own_to.right(), 1920, "the whole screen covered");
        // Stacked: downwards.
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 0, 1080, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        j.overlap_px = 100;
        let [(a, b), (c, d)] = span(&j, &ms).unwrap().desktop_copies().unwrap();
        assert_eq!(
            (a, b),
            (IRect::new(0, 980, 1920, 100), IRect::new(0, 0, 1920, 100))
        );
        assert_eq!(
            (c, d),
            (IRect::new(0, 0, 1920, 980), IRect::new(0, 100, 1920, 980))
        );
    }

    #[test]
    fn a_gap_leaves_out_the_picture_behind_the_frames() {
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 1920, 0, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        // 40 px of picture behind the two frames.
        j.overlap_px = -40;
        let s = span(&j, &ms).unwrap();
        assert_eq!(
            (s.width, s.height),
            (3880, 1080),
            "wider than the two screens"
        );
        assert_eq!(s.slice(&ms[1].key), Some(IRect::new(1960, 0, 1920, 1080)));
        assert_eq!(
            s.seam(),
            IRect::new(1920, 0, 40, 1080),
            "the strip neither shows"
        );
        assert!(
            (s.overlap_pct() + 40.0 * 100.0 / 3840.0).abs() < 1e-9,
            "negative"
        );
        // One seam line each, at the edges.
        let [(_, on_a), (_, on_b)] = s.seam_lines(3);
        assert_eq!(on_a, [IRect::new(1917, 0, 3, 1080)]);
        assert_eq!(on_b, [IRect::new(0, 0, 3, 1080)]);
        // The desktop: nothing repeated; the right screen's desktop starts 40 px in, its
        // last 40 px black.
        let [(lead_from, _), (from, to)] = s.desktop_copies().unwrap();
        assert_eq!(lead_from.w, 0);
        assert_eq!(from, IRect::new(40, 0, 1880, 1080));
        assert_eq!(to, IRect::new(0, 0, 1880, 1080));
        // Stacked monitors: downwards.
        let ms = [mon(1, 0, 0, 1920, 1080), mon(2, 0, 1080, 1920, 1080)];
        let mut j = Join::new(ms[0].key.clone(), ms[1].key.clone());
        j.overlap_px = -30;
        let s = span(&j, &ms).unwrap();
        assert_eq!((s.width, s.height), (1920, 2190));
        assert_eq!(s.slice(&ms[1].key), Some(IRect::new(0, 1110, 1920, 1080)));
    }

    #[test]
    fn a_maximized_window_goes_across_the_pair() {
        let (left, right) = (
            IRect::new(1920, 0, 1920, 1080),
            IRect::new(3840, 0, 1920, 1080),
        );
        let bar = |r: IRect| IRect::new(r.x, r.y, r.w, r.h - 48);
        let pair = MaximizeArea {
            screens: [(left, bar(left)), (right, bar(right))],
            area: IRect::new(1920, 0, 3840, 1032),
            others: vec![IRect::new(0, 0, 1920, 1080)],
        };
        // Its 8 px frame hangs over every edge but the one another screen is at.
        let across = IRect::new(1920, -8, 3848, 1048);
        for r in [left, right] {
            let maximized = IRect::new(r.x - 8, -8, 1936, 1048);
            assert_eq!(pair.across(maximized), Some(across));
            assert_eq!(pair.across(across), Some(across), "across already");
        }
        // An app that draws its own frame: exactly the area.
        assert_eq!(pair.across(bar(left)), Some(pair.area));
        // Full screen over the taskbar, or on another screen: left alone.
        assert_eq!(pair.across(left), None);
        assert_eq!(pair.across(IRect::new(-8, -8, 1936, 1048)), None);
        // What's across already is still on the pair, and on neither half alone.
        assert!(pair.holds(across));
        assert_eq!(pair.half_of(across), None);
        assert_eq!(pair.half_of(IRect::new(1912, -8, 1936, 1048)), Some(0));
        assert_eq!(pair.half_of(bar(right)), Some(1));
        assert_eq!(pair.half_of(IRect::new(-8, -8, 1936, 1048)), None);
    }

    #[test]
    fn partners_find_each_other() {
        let (a, b) = (mon(1, 0, 0, 10, 10).key, mon(2, 10, 0, 10, 10).key);
        let j = Join::new(a.clone(), b.clone());
        assert_eq!(j.partner(&a), Some(&b));
        assert_eq!(j.partner(&b), Some(&a));
        let c = mon(3, 0, 0, 10, 10).key;
        assert_eq!(j.partner(&c), None);
        let joins = [j];
        assert!(join_of(&joins, &b).is_some());
        assert!(join_of(&joins, &c).is_none());
    }
}
