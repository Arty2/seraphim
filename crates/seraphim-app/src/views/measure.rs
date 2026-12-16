//! The canvas ruler: click one grid dot, then another, and a line between them shows the
//! distance in Settings → Canvas → Measure In. Click a line to remove it.
//!
//! The lines are kept in egui's memory, in the canvas's world units (desktop pixels or
//! millimetres), so they stay with the monitors as the window resizes. They're never saved
//! and are cleared when the canvas switches between Pixels and Physical.

use egui::{Align2, Color32, Id, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::layout::{self, RectF};
use seraphim_core::settings::MeasureUnits;

use crate::app::SeraphimApp;
use crate::theme;

/// Radius of a line's end points: a little larger than a grid dot.
const END_R: f32 = 2.5;
/// How near, in points, the pointer must be to a line to pick it.
const PICK: f32 = 5.0;
/// Room around a length's text, cleared of the line behind it.
const LABEL_PAD: egui::Vec2 = egui::Vec2::new(4.0, 1.0);

/// A point in world units.
type World = (f64, f64);

/// What the canvas keeps between frames.
#[derive(Clone, Default)]
struct Rulers {
    /// Whether the points are millimetres (Physical) rather than pixels.
    physical: bool,
    lines: Vec<[World; 2]>,
    /// The first point of a line being drawn.
    start: Option<World>,
}

fn rulers_id() -> Id {
    Id::unique("canvas rulers")
}

/// How the canvas maps its world (pixels or millimetres) onto the screen.
pub(crate) struct Space<'a> {
    /// Canvas points per world unit.
    pub scale: f32,
    /// The canvas point of the world's origin.
    pub origin: Pos2,
    /// The world is millimetres (Physical), not desktop pixels.
    pub physical: bool,
    /// Each monitor's world rectangle and its pixels per millimetre, if known.
    pub densities: &'a [(RectF, Option<f64>)],
}

impl Space<'_> {
    fn to_canvas(&self, w: World) -> Pos2 {
        self.origin + vec2(w.0 as f32, w.1 as f32) * self.scale
    }

    fn to_world(&self, p: Pos2) -> World {
        let v = (p - self.origin) / self.scale.max(1e-6);
        (f64::from(v.x), f64::from(v.y))
    }

    /// Pixels per millimetre of the monitor under `w`, else of any that has one.
    fn density_at(&self, w: World) -> f64 {
        let under = self
            .densities
            .iter()
            .find(|(r, _)| w.0 >= r.x && w.0 <= r.x + r.w && w.1 >= r.y && w.1 <= r.y + r.h)
            .and_then(|(_, d)| *d);
        under
            .or_else(|| self.densities.iter().find_map(|(_, d)| *d))
            .unwrap_or(0.0)
    }
}

/// The empty canvas's click target. Register it before the tiles, so they get their
/// own clicks.
pub(crate) fn background(ui: &mut Ui, rect: Rect) -> Response {
    ui.interact(rect, Id::unique("canvas ruler background"), Sense::click())
}

/// The grid dot nearest `p`: the dots sit mid-cell on a `tile`-point grid counted from
/// the window's corner, as the canvas draws them.
fn snap(p: Pos2, tile: f32) -> Pos2 {
    let s = |v: f32| ((v / tile - 0.5).round() + 0.5) * tile;
    pos2(s(p.x), s(p.y))
}

/// Takes clicks on the empty canvas and draws the lines, over the tiles.
pub(crate) fn show(ui: &mut Ui, app: &SeraphimApp, bg: &Response, grid: f32, space: &Space) {
    let mut r: Rulers = ui
        .ctx()
        .data(|d| d.get_temp(rulers_id()))
        .unwrap_or_default();
    if r.physical != space.physical {
        r = Rulers {
            physical: space.physical,
            ..Rulers::default()
        };
    }
    let ppp = ui.pixels_per_point();
    // Dots repeat every whole number of pixels (see the canvas's dot grid).
    let tile = (grid * ppp).round().max(1.0) / ppp;
    let unit = app.settings.canvas.measure_units;

    if r.start.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        r.start = None;
    }
    if bg.clicked()
        && let Some(p) = bg.interact_pointer_pos()
    {
        let at = snap(p, tile);
        match r.start.take() {
            Some(s) if space.to_canvas(s).distance(at) >= 1.0 => {
                r.lines.push([s, space.to_world(at)]);
            }
            Some(_) => {}
            None => r.start = Some(space.to_world(at)),
        }
    }
    if bg.secondary_clicked() {
        r.start = None;
    }

    let pointer = ui.ctx().pointer_hover_pos();
    let mut remove = None;
    for (i, &[a, b]) in r.lines.iter().enumerate() {
        let (pa, pb) = (space.to_canvas(a), space.to_canvas(b));
        let label = label_rect(ui, app, space, a, b, unit);
        let near = pointer.filter(|&p| {
            r.start.is_none() && (distance_to_segment(p, pa, pb) <= PICK || label.contains(p))
        });
        let mut hot = false;
        if let Some(p) = near {
            // Only where the pointer is, so the tiles under the rest of the line keep
            // their clicks.
            let hit = Rect::from_center_size(p, vec2(2.0 * PICK, 2.0 * PICK)).union(label);
            let resp = ui
                .interact(hit, Id::unique(("canvas ruler", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            hot = resp.hovered();
            if resp.clicked() {
                remove = Some(i);
            }
        }
        let color = if hot { theme::TEXT } else { theme::TEXT2 };
        line(ui, app, space, a, b, unit, color);
    }
    if let Some(i) = remove {
        r.lines.remove(i);
    }

    if let Some(s) = r.start {
        let ps = space.to_canvas(s);
        match pointer.filter(|_| bg.hovered()) {
            Some(p) => {
                let to = space.to_world(snap(p, tile));
                line(ui, app, space, s, to, unit, theme::TEXT3);
            }
            None => {
                ui.painter().circle_filled(ps, END_R, theme::TEXT3);
            }
        }
    }
    if bg.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    ui.ctx().data_mut(|d| d.insert_temp(rulers_id(), r));
}

/// The length's text, as it reads in `unit`.
fn length_text(app: &SeraphimApp, space: &Space, a: World, b: World, unit: MeasureUnits) -> String {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let v = layout::measured(len, space.physical, space.density_at(mid), unit);
    match unit {
        MeasureUnits::Centimeters => app
            .i18n
            .t_args("measure-cm", &[("n", format!("{v:.1}").into())]),
        MeasureUnits::Inches => app
            .i18n
            .t_args("measure-in", &[("n", format!("{v:.2}").into())]),
        MeasureUnits::Pixels => app
            .i18n
            .t_args("px-value", &[("px", format!("{v:.0}").into())]),
    }
}

/// Where a line's length sits: in its middle, with room cleared around it.
fn label_rect(
    ui: &Ui,
    app: &SeraphimApp,
    space: &Space,
    a: World,
    b: World,
    unit: MeasureUnits,
) -> Rect {
    let text = length_text(app, space, a, b, unit);
    let g = ui
        .painter()
        .layout_no_wrap(text, theme::small(), theme::TEXT);
    let mid = space.to_canvas(a).lerp(space.to_canvas(b), 0.5);
    Rect::from_center_size(mid, g.size()).expand2(LABEL_PAD)
}

/// One line: its end points, and its length in the middle over a cleared patch.
fn line(
    ui: &Ui,
    app: &SeraphimApp,
    space: &Space,
    a: World,
    b: World,
    unit: MeasureUnits,
    color: Color32,
) {
    let p = ui.painter();
    let (pa, pb) = (space.to_canvas(a), space.to_canvas(b));
    p.line_segment([pa, pb], Stroke::new(1.0, color));
    p.circle_filled(pa, END_R, color);
    p.circle_filled(pb, END_R, color);
    let label = label_rect(ui, app, space, a, b, unit);
    p.rect_filled(label, 2.0, theme::CANVAS);
    p.text(
        label.center(),
        Align2::CENTER_CENTER,
        length_text(app, space, a, b, unit),
        theme::small(),
        color,
    );
}

/// How far `p` is from the segment `a`–`b`.
fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 {
        ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + ab * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_the_middle_of_grid_cells() {
        assert_eq!(snap(pos2(3.0, 30.0), 16.0), pos2(8.0, 24.0));
        assert_eq!(snap(pos2(17.0, 39.0), 16.0), pos2(24.0, 40.0));
    }

    #[test]
    fn segment_distance_clamps_to_the_ends() {
        let (a, b) = (pos2(0.0, 0.0), pos2(10.0, 0.0));
        assert_eq!(distance_to_segment(pos2(5.0, 3.0), a, b), 3.0);
        assert_eq!(distance_to_segment(pos2(14.0, 3.0), a, b), 5.0);
    }
}
