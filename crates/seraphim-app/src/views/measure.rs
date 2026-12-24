//! The canvas ruler: right-click (or double-click) one grid dot, then another, and a line between them shows
//! the distance. A straight line reads in Settings → Canvas → Measure In (centimetres or
//! inches) in Physical, in desktop pixels in Pixels. A diagonal also draws the rectangle it
//! spans, with its other diagonal: its length reads in inches (″) in both, and the rectangle's size sits under its
//! bottom-left corner (the resolution in Pixels, the Measure In size in Physical). Click its
//! display icon to plan a display there, its length or its size to type one, anywhere else
//! on it (the pointer is an X) to remove it. A line begun with a double click ends with a
//! click; one begun with a right click, with another, and a click drops it. Esc drops both.
//!
//! The lines are kept in egui's memory, in the canvas's world units (desktop pixels or
//! millimetres), so they stay with the monitors as the window resizes. They're never saved
//! and are cleared when the canvas switches between Pixels and Physical.

use egui::{Align2, Color32, Id, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::layout::{self, RectF};
use seraphim_core::model::IRect;
use seraphim_core::profiles::PLANNED_MAX_PX;
use seraphim_core::settings::{MeasureUnits, SIZE_MM};

use crate::app::{Command, SeraphimApp};
use crate::theme;

/// Radius of a line's end points: a little larger than a grid dot.
const END_R: f32 = 2.5;
/// How near, in points, the pointer must be to a line to pick it.
const PICK: f32 = 5.0;
/// The side of the X shown as the pointer where a click clears a line.
const CLEAR_X: f32 = 11.0;
/// Room around a length's text, cleared of the line behind it.
const LABEL_PAD: egui::Vec2 = egui::Vec2::new(4.0, 1.0);
/// A diagonal's rectangle: dash and gap, and how far its size sits below it.
const RECT_DASH: f32 = 4.0;
const RECT_GAP: f32 = 3.0;
const SIZE_DROP: f32 = 3.0;
/// A diagonal's monitor button: its side, and its gap to the length.
const PLAN_BOX: f32 = 20.0;
const PLAN_GAP: f32 = 2.0;
/// The narrowest a length's field is while typed in.
const EDIT_MIN_W: f32 = 56.0;
/// The fewest pixels a typed size has on a side: less is too small to click.
const MIN_PX: f64 = 100.0;
/// The narrowest a size's field is.
const EDIT_SIZE_MIN_W: f32 = 96.0;
/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

/// Seconds after a double click in which a further click still belongs to it.
const SETTLE: f64 = 0.4;

/// A point in world units.
type World = (f64, f64);

/// What the canvas keeps between frames.
#[derive(Clone, Default)]
struct Rulers {
    /// Whether the points are millimetres (Physical) rather than pixels.
    physical: bool,
    lines: Vec<[World; 2]>,
    /// The first point of a line being drawn.
    start: Option<Start>,
    /// When a click last ended a line: a double click that did doesn't begin another.
    ended: Option<f64>,
    editing: Option<Editing>,
    /// The click that ended typing a length isn't the start of a new line.
    swallow: bool,
}

/// The first point of a line being drawn.
#[derive(Clone, Copy)]
struct Start {
    at: World,
    /// Begun with a double click, at this time: a click ends it. Else with a right click.
    clicked: Option<f64>,
}

/// A line's length or size being typed.
#[derive(Clone)]
struct Editing {
    line: usize,
    part: Part,
    text: String,
    /// Whether its field has had the focus yet.
    focused: bool,
}

/// What can be typed over on a line.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Length,
    /// A diagonal's width and height.
    Size,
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
    /// Each monitor's world rectangle and its pixels per millimetre, if known: a
    /// diagonal's inches in Pixels.
    pub densities: &'a [(RectF, Option<f64>)],
    /// Each monitor's world rectangle and its rectangle on the staged desktop: where an
    /// anticipated monitor drawn in Physical goes in pixels.
    pub desktop: &'a [(RectF, IRect)],
}

impl Space<'_> {
    fn to_canvas(&self, w: World) -> Pos2 {
        self.origin + vec2(w.0 as f32, w.1 as f32) * self.scale
    }

    fn to_world(&self, p: Pos2) -> World {
        let v = (p - self.origin) / self.scale.max(1e-6);
        (f64::from(v.x), f64::from(v.y))
    }

    /// The anticipated monitor a diagonal from `a` to `b` stands for: its rectangle on the
    /// staged desktop and its size in mm if known. In Pixels it's the rectangle itself;
    /// in Physical it's Full HD (turned if tall), placed by the monitor nearest it.
    fn planned_rect(&self, a: World, b: World) -> Option<(IRect, Option<(f64, f64)>)> {
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        let (w, h) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        if !self.physical {
            let d = self.density_at(mid(a, b));
            let r = IRect::new(
                x.round() as i32,
                y.round() as i32,
                w.round() as i32,
                h.round() as i32,
            );
            return Some((r, Some((w / d, h / d))));
        }
        let (fw, fh) = seraphim_core::profiles::PLANNED_PHYSICAL_MODE;
        let (pw, ph) = if h > w { (fh, fw) } else { (fw, fh) };
        let centre = mid(a, b);
        let dist = |r: &RectF| (r.x + r.w / 2.0 - centre.0).hypot(r.y + r.h / 2.0 - centre.1);
        let (world, px) = self
            .desktop
            .iter()
            .min_by(|p, q| dist(&p.0).total_cmp(&dist(&q.0)))?;
        let per_mm = f64::from(px.w) / world.w.max(1e-9);
        let r = IRect::new(
            px.x + ((x - world.x) * per_mm).round() as i32,
            px.y + ((y - world.y) * per_mm).round() as i32,
            i32::try_from(pw).unwrap_or(i32::MAX),
            i32::try_from(ph).unwrap_or(i32::MAX),
        );
        Some((r, Some((w, h))))
    }

    /// The most a side can be, in world units.
    fn max_side(&self) -> f64 {
        if self.physical {
            *SIZE_MM.end()
        } else {
            f64::from(PLANNED_MAX_PX)
        }
    }

    /// The end of a line from `a` towards `b`, brought nearer so neither side of the
    /// rectangle it spans is longer than a display can be.
    fn fit(&self, a: World, b: World) -> World {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let longest = dx.abs().max(dy.abs());
        let k = (self.max_side() / longest.max(1e-9)).min(1.0);
        (a.0 + dx * k, a.1 + dy * k)
    }

    /// A line as drawn from `a` to `b`: a diagonal, which stands for a display, is no
    /// bigger than one can be; a straight one measures any distance.
    fn drawn(&self, a: World, b: World) -> [World; 2] {
        [a, if diagonal(a, b) { self.fit(a, b) } else { b }]
    }

    /// The end of a diagonal from `a` towards `b` once its size is typed, as `unit` reads
    /// in Physical and in pixels in Pixels: what a display can be, at most and at least.
    fn sized(&self, unit: MeasureUnits, a: World, b: World, (w, h): (f64, f64)) -> World {
        let (least, per) = match (self.physical, unit) {
            (false, _) => (MIN_PX, 1.0),
            (true, MeasureUnits::Centimeters) => (*SIZE_MM.start(), 10.0),
            (true, MeasureUnits::Inches) => (*SIZE_MM.start(), MM_PER_INCH),
        };
        let side = |v: f64| {
            let v = (v * per).clamp(least, self.max_side());
            if self.physical { v } else { v.round() }
        };
        (
            a.0 + side(w).copysign(b.0 - a.0),
            a.1 + side(h).copysign(b.1 - a.1),
        )
    }

    /// Pixels per millimetre of the monitor under `w`, else of any that has one, else
    /// 96 dpi.
    fn density_at(&self, w: World) -> f64 {
        let under = self
            .densities
            .iter()
            .find(|(r, _)| w.0 >= r.x && w.0 <= r.x + r.w && w.1 >= r.y && w.1 <= r.y + r.h)
            .and_then(|(_, d)| *d);
        under
            .or_else(|| self.densities.iter().find_map(|(_, d)| *d))
            .unwrap_or(1.0 / layout::MM_PER_PX_96DPI)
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
pub(crate) fn show(
    ui: &mut Ui,
    app: &SeraphimApp,
    bg: &Response,
    grid: f32,
    space: &Space,
    out: &mut Vec<Command>,
) {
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

    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if r.start.is_some() && escape {
        r.start = None;
    }
    // Right clicks draw, so a left click on the grid never starts a line by accident.
    // A double click means it: from then on clicks do, until the line ends.
    let now = ui.input(|i| i.time);
    let idle = !r.swallow && r.editing.is_none();
    let right = bg.secondary_clicked() && idle;
    let left = bg.clicked() && idle;
    if !ui.input(|i| i.pointer.any_down()) {
        r.swallow = false;
    }
    if (right || left)
        && let Some(p) = bg.interact_pointer_pos()
    {
        let at = snap(p, tile);
        let ends = |s: &Start| right || s.clicked.is_some();
        match r.start {
            Some(s) if ends(&s) && space.to_canvas(s.at).distance(at) >= 1.0 => {
                r.lines.push(space.drawn(s.at, space.to_world(at)));
                r.start = None;
                r.ended = left.then_some(now);
            }
            // The rest of the clicks that began it, on the same dot.
            Some(s) if left && s.clicked.is_some_and(|t| now - t < SETTLE) => {}
            Some(_) => r.start = None,
            None if right || (bg.double_clicked() && !recent(r.ended, now)) => {
                r.start = Some(Start {
                    at: space.to_world(at),
                    clicked: left.then_some(now),
                });
            }
            None => {}
        }
    }

    let pointer = ui.ctx().pointer_hover_pos();
    let unit = app.settings.canvas.measure_units;
    let mut remove = None;
    // (line, its new end), once a typed length or size is done.
    let mut resize: Option<(usize, World)> = None;
    let mut done_editing = false;
    let mut edit = None;
    for (i, &[a, b]) in r.lines.iter().enumerate() {
        let shape = Drawn::new(ui, app, space, a, b);
        // Its length or size typed in place: Enter or a click elsewhere sets it, Esc doesn't.
        if let Some(e) = r.editing.as_mut().filter(|e| e.line == i)
            && let Some(spot) = shape.spot(e.part)
        {
            shape.paint(ui, theme::TEXT, Some(e.part), None);
            let w = spot.width().max(match e.part {
                Part::Length => EDIT_MIN_W,
                Part::Size => EDIT_SIZE_MIN_W,
            });
            let at = Rect::from_center_size(spot.center(), vec2(w, spot.height() + 4.0));
            let field = ui.put(
                at,
                egui::TextEdit::singleline(&mut e.text)
                    .font(theme::small())
                    .align(egui::Align2::CENTER_CENTER)
                    .margin(vec2(2.0, 1.0)),
            );
            if !e.focused {
                field.request_focus();
                e.focused = true;
            } else if field.lost_focus() {
                done_editing = true;
                let end = match e.part {
                    Part::Length => parse_length(&e.text).map(|v| {
                        let (_, kind) = length(space, unit, a, b);
                        let len = to_world_len(space, kind, v, mid(a, b));
                        space.drawn(a, longer(a, b, len))[1]
                    }),
                    Part::Size => parse_size(&e.text).map(|s| space.sized(unit, a, b, s)),
                };
                resize = end.filter(|_| !escape).map(|end| (i, end));
            }
            continue;
        }
        // Over its length or its size: type a new one.
        let over = [Part::Length, Part::Size]
            .into_iter()
            .filter_map(|part| Some((part, shape.spot(part)?)))
            .find(|(_, spot)| pointer.is_some_and(|p| spot.contains(p)))
            .filter(|_| r.start.is_none() && r.editing.is_none());
        if let Some((part, spot)) = over {
            let tip = match part {
                Part::Length => "measure-edit-tip",
                Part::Size => "measure-edit-size-tip",
            };
            let id = Id::unique(("canvas ruler length", i, part == Part::Size));
            let resp = ui
                .interact(spot, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::Text)
                .on_hover_text(app.i18n.t(tip));
            if resp.clicked() {
                let text = match part {
                    Part::Length => {
                        let (v, kind) = length(space, unit, a, b);
                        number(v, kind)
                    }
                    Part::Size => {
                        let (w, h) = size(space, unit, a, b);
                        format!("{w} × {h}")
                    }
                };
                edit = Some(Editing {
                    line: i,
                    part,
                    text,
                    focused: false,
                });
            }
            let color = if resp.hovered() {
                theme::TEXT
            } else {
                theme::TEXT2
            };
            shape.paint(ui, color, None, None);
            continue;
        }
        // Over a diagonal's monitor button: an anticipated monitor where its rectangle is.
        if let Some(button) = shape.plan
            && r.start.is_none()
            && r.editing.is_none()
            && pointer.is_some_and(|p| button.contains(p))
        {
            let resp = ui
                .interact(button, Id::unique(("canvas ruler plan", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(app.i18n.t("measure-plan-tip"));
            if resp.clicked()
                && let Some((rect, size_mm)) = space.planned_rect(a, b)
            {
                out.push(Command::PlanMonitor { rect, size_mm });
                remove = Some(i);
            }
            let hover = if resp.hovered() {
                theme::TEXT
            } else {
                theme::TEXT2
            };
            shape.paint(ui, theme::TEXT2, None, Some(hover));
            continue;
        }
        let near = pointer.filter(|&p| r.start.is_none() && r.editing.is_none() && shape.picks(p));
        let mut hot = false;
        if let Some(p) = near {
            // Only where the pointer is, so the tiles under the rest of the line keep
            // their clicks.
            let hit = Rect::from_center_size(p, vec2(2.0 * PICK, 2.0 * PICK));
            let resp = ui
                .interact(hit, Id::unique(("canvas ruler", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::None);
            hot = resp.hovered();
            if hot {
                clear_cursor(ui, p);
            }
            if resp.clicked() {
                remove = Some(i);
            }
        }
        let color = if hot { theme::TEXT } else { theme::TEXT2 };
        shape.paint(ui, color, None, None);
    }
    if done_editing {
        r.editing = None;
        r.swallow = ui.input(|i| i.pointer.any_down());
    }
    if edit.is_some() {
        r.editing = edit;
    }
    if let Some((i, end)) = resize
        && let Some([_, b]) = r.lines.get_mut(i)
    {
        *b = end;
    }
    if let Some(i) = remove {
        r.lines.remove(i);
        r.editing = None;
    }

    if let Some(s) = r.start {
        match pointer.filter(|_| bg.hovered()) {
            Some(p) => {
                let [s, to] = space.drawn(s.at, space.to_world(snap(p, tile)));
                Drawn::new(ui, app, space, s, to).paint(ui, theme::TEXT3, None, None);
            }
            None => {
                ui.painter()
                    .circle_filled(space.to_canvas(s.at), END_R, theme::TEXT3);
            }
        }
    }
    if bg.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    ui.ctx().data_mut(|d| d.insert_temp(rulers_id(), r));
}

/// Whether a click at `then` is part of the same double click as one at `now`.
fn recent(then: Option<f64>, now: f64) -> bool {
    then.is_some_and(|t| now - t < SETTLE)
}

/// Whether the line from `a` to `b` is neither horizontal nor vertical.
fn diagonal(a: World, b: World) -> bool {
    const EPS: f64 = 1e-6;
    (b.0 - a.0).abs() > EPS && (b.1 - a.1).abs() > EPS
}

/// A line's length's unit as it reads.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Len {
    Px,
    Cm,
    In,
}

/// The middle of `a`–`b`.
fn mid(a: World, b: World) -> World {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

/// A line's length as it reads: a straight one in pixels (Pixels) or the Measure In unit
/// (Physical); a diagonal in inches either way, in Pixels by the density under it.
fn length(space: &Space, unit: MeasureUnits, a: World, b: World) -> (f64, Len) {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let kind = if diagonal(a, b) {
        Len::In
    } else if !space.physical {
        Len::Px
    } else {
        match unit {
            MeasureUnits::Centimeters => Len::Cm,
            MeasureUnits::Inches => Len::In,
        }
    };
    let mm = if space.physical {
        len
    } else {
        len / space.density_at(mid(a, b))
    };
    let v = match kind {
        Len::Px => len,
        Len::Cm => layout::measured(mm, MeasureUnits::Centimeters),
        Len::In => layout::measured(mm, MeasureUnits::Inches),
    };
    (v, kind)
}

/// A length typed as `kind`, in world units, for a line around `at`.
fn to_world_len(space: &Space, kind: Len, v: f64, at: World) -> f64 {
    let mm = match kind {
        Len::Px => {
            return if space.physical {
                v / space.density_at(at)
            } else {
                v
            };
        }
        Len::Cm => v * 10.0,
        Len::In => v * MM_PER_INCH,
    };
    if space.physical {
        mm
    } else {
        mm * space.density_at(at)
    }
}

/// The end of a line from `a` towards `b`, `len` long.
fn longer(a: World, b: World, len: f64) -> World {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let now = dx.hypot(dy).max(1e-9);
    (a.0 + dx / now * len, a.1 + dy / now * len)
}

/// The number alone, as it reads.
fn number(v: f64, kind: Len) -> String {
    match kind {
        Len::Px => format!("{v:.0}"),
        Len::Cm | Len::In => format!("{v:.1}"),
    }
}

/// A typed length: its number, with a comma or point for decimals and any unit after it
/// ignored. None unless it's above zero.
fn parse_length(text: &str) -> Option<f64> {
    let t: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    t.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0)
}

/// A typed size: two numbers with an x, X or × between them, spaces or not, and any unit
/// after them ignored.
fn parse_size(text: &str) -> Option<(f64, f64)> {
    let (w, h) = text.split_once(['x', 'X', '×', '*'])?;
    Some((parse_length(w)?, parse_length(h)?))
}

/// A diagonal's width and height as they read.
fn size(space: &Space, unit: MeasureUnits, a: World, b: World) -> (String, String) {
    let (w, h) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    if !space.physical {
        return (number(w, Len::Px), number(h, Len::Px));
    }
    let (kind, per) = match unit {
        MeasureUnits::Centimeters => (Len::Cm, 10.0),
        MeasureUnits::Inches => (Len::In, MM_PER_INCH),
    };
    (number(w / per, kind), number(h / per, kind))
}

/// What a line reads: its length, and a diagonal's rectangle size.
fn texts(app: &SeraphimApp, space: &Space, a: World, b: World) -> (String, Option<String>) {
    let unit = app.settings.canvas.measure_units;
    let (v, kind) = length(space, unit, a, b);
    let n = number(v, kind);
    let text = match kind {
        Len::Px => app.i18n.t_args("px-value", &[("px", n.into())]),
        Len::Cm => app.i18n.t_args("measure-cm", &[("n", n.into())]),
        Len::In => app.i18n.t_args("measure-inches", &[("n", n.into())]),
    };
    if !diagonal(a, b) {
        return (text, None);
    }
    let (w, h) = size(space, unit, a, b);
    let id = match (space.physical, unit) {
        (false, _) => "measure-size-px",
        (true, MeasureUnits::Centimeters) => "measure-size-cm",
        (true, MeasureUnits::Inches) => "measure-size-in",
    };
    let size = app.i18n.t_args(id, &[("w", w.into()), ("h", h.into())]);
    (text, Some(size))
}

/// One line as drawn: its ends, its length's patch, and a diagonal's rectangle and size.
struct Drawn {
    a: Pos2,
    b: Pos2,
    length: String,
    label: Rect,
    /// The rectangle a diagonal spans, its size text and where that sits.
    rect: Option<(Rect, String, Rect)>,
    /// A diagonal's monitor button, left of its length: an anticipated monitor there.
    plan: Option<Rect>,
}

impl Drawn {
    fn new(ui: &Ui, app: &SeraphimApp, space: &Space, a: World, b: World) -> Self {
        let (pa, pb) = (space.to_canvas(a), space.to_canvas(b));
        let (length, size) = texts(app, space, a, b);
        let measure = |t: &str| {
            ui.painter()
                .layout_no_wrap(t.to_owned(), theme::small(), theme::TEXT)
                .size()
        };
        let label = Rect::from_center_size(pa.lerp(pb, 0.5), measure(&length)).expand2(LABEL_PAD);
        let rect = size.map(|t| {
            let r = Rect::from_two_pos(pa, pb);
            // Under its bottom-left corner, outside it, as a tile's resolution.
            let at = Rect::from_min_size(pos2(r.left(), r.bottom() + SIZE_DROP), measure(&t));
            (r, t, at)
        });
        let plan = rect.as_ref().map(|_| {
            Rect::from_center_size(
                pos2(label.left() - PLAN_GAP - PLAN_BOX / 2.0, label.center().y),
                vec2(PLAN_BOX, PLAN_BOX),
            )
        });
        Self {
            a: pa,
            b: pb,
            length,
            label,
            rect,
            plan,
        }
    }

    /// Whether `p` is on the line or its dashed rectangle's edges (its length and its size
    /// are typed over).
    fn picks(&self, p: Pos2) -> bool {
        distance_to_segment(p, self.a, self.b) <= PICK
            || self
                .other()
                .is_some_and(|[a, b]| distance_to_segment(p, a, b) <= PICK)
            || self.rect.as_ref().is_some_and(|(r, ..)| on_edge(*r, p))
    }

    /// A diagonal's rectangle's other diagonal.
    fn other(&self) -> Option<[Pos2; 2]> {
        let (a, b) = (self.a, self.b);
        self.rect
            .is_some()
            .then(|| [pos2(a.x, b.y), pos2(b.x, a.y)])
    }

    /// Where `part` reads, with some room around it.
    fn spot(&self, part: Part) -> Option<Rect> {
        match part {
            Part::Length => Some(self.label),
            Part::Size => self.rect.as_ref().map(|(_, _, at)| at.expand2(LABEL_PAD)),
        }
    }

    /// Draws it in `color` (its monitor button in `plan_color` if given), but for the text
    /// of the part being `typed`.
    fn paint(&self, ui: &Ui, color: Color32, typed: Option<Part>, plan_color: Option<Color32>) {
        let p = ui.painter();
        if let Some((r, text, at)) = &self.rect {
            let c = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            p.extend(egui::Shape::dashed_line(
                &c,
                Stroke::new(1.0, theme::TEXT3),
                RECT_DASH,
                RECT_GAP,
            ));
            let size_color = if color == theme::TEXT {
                theme::TEXT
            } else {
                theme::TEXT3
            };
            if typed != Some(Part::Size) {
                p.text(at.min, Align2::LEFT_TOP, text, theme::small(), size_color);
            }
        }
        p.line_segment([self.a, self.b], Stroke::new(1.0, color));
        // No dots at its ends: it wasn't drawn.
        if let Some(other) = self.other() {
            p.line_segment(other, Stroke::new(1.0, color));
        }
        p.circle_filled(self.a, END_R, color);
        p.circle_filled(self.b, END_R, color);
        p.rect_filled(self.label, 2.0, theme::CANVAS);
        if let Some(b) = self.plan {
            p.rect_filled(b, 2.0, theme::CANVAS);
            crate::icons::Icon::Screen.paint(
                ui,
                Rect::from_center_size(b.center(), vec2(theme::ICON, theme::ICON)),
                plan_color.unwrap_or(color),
            );
        }
        if typed == Some(Part::Length) {
            return;
        }
        p.text(
            self.label.center(),
            Align2::CENTER_CENTER,
            &self.length,
            theme::small(),
            color,
        );
    }
}

/// Whether `p` is on one of `r`'s edges, near enough to pick.
fn on_edge(r: Rect, p: Pos2) -> bool {
    r.expand(PICK).contains(p) && !r.shrink(PICK).contains(p)
}

/// An X in place of the pointer (Windows has no such cursor): a click clears the line.
fn clear_cursor(ui: &Ui, at: Pos2) {
    let p = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        Id::unique("canvas ruler clear"),
    ));
    let arm = CLEAR_X / 2.0;
    // Dark under light, to show on any picture.
    for (w, color) in [(4.0, Color32::BLACK), (2.0, Color32::WHITE)] {
        for d in [vec2(arm, arm), vec2(arm, -arm)] {
            p.line_segment([at - d, at + d], Stroke::new(w, color));
        }
    }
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
    fn typed_lengths_take_comma_or_point_and_ignore_the_unit() {
        assert_eq!(parse_length("27.5″"), Some(27.5));
        assert_eq!(parse_length(" 12,4 cm"), Some(12.4));
        assert_eq!(parse_length("1920"), Some(1920.0));
        assert_eq!(parse_length("0"), None);
        assert_eq!(parse_length("cm"), None);
    }

    #[test]
    fn typed_sizes_take_any_x_with_or_without_spaces() {
        for text in ["1920x1080", "1920 X 1080", " 1920 × 1080 ", "1920* 1080 px"] {
            assert_eq!(parse_size(text), Some((1920.0, 1080.0)), "{text}");
        }
        assert_eq!(parse_size("59,8 x 33.6 cm"), Some((59.8, 33.6)));
        for text in ["1920", "1920x", "x1080", "0x1080"] {
            assert_eq!(parse_size(text), None, "{text}");
        }
    }

    #[test]
    fn sizes_stay_what_a_display_can_be() {
        let space = |physical| Space {
            scale: 1.0,
            origin: Pos2::ZERO,
            physical,
            densities: &[],
            desktop: &[],
        };
        let (a, b, cm) = ((100.0, 100.0), (300.0, 0.0), MeasureUnits::Centimeters);
        let px = space(false);
        // Towards where it was drawn, each side 8K at most.
        assert_eq!(px.sized(cm, a, b, (3840.0, 2160.0)), (3940.0, -2060.0));
        assert_eq!(px.sized(cm, a, b, (99_999.0, 1.0)), (7780.0, 0.0));
        let mm = space(true);
        assert_eq!(mm.sized(cm, a, b, (400.0, 5000.0)), (4100.0, -9900.0));
        // A diagonal keeps its shape; a straight line measures any distance.
        assert_eq!(
            px.drawn((0.0, 0.0), (15_360.0, 8640.0)),
            [(0.0, 0.0), (7680.0, 4320.0)]
        );
        assert_eq!(px.drawn((0.0, 0.0), (15_360.0, 0.0))[1], (15_360.0, 0.0));
        // So does one typed longer: a diagonal no bigger than a display, a straight line any.
        let typed = |b, len| px.drawn((0.0, 0.0), longer((0.0, 0.0), b, len))[1];
        assert_eq!(typed((100.0, 0.0), 20_000.0), (20_000.0, 0.0));
        assert!(typed((160.0, 90.0), 20_000.0).0 <= f64::from(PLANNED_MAX_PX));
    }

    #[test]
    fn only_slanted_lines_are_diagonal() {
        assert!(diagonal((0.0, 0.0), (10.0, 5.0)));
        assert!(!diagonal((0.0, 0.0), (10.0, 0.0)));
        assert!(!diagonal((3.0, 0.0), (3.0, 8.0)));
    }

    #[test]
    fn a_rectangle_is_picked_by_its_edges_only() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 60.0));
        assert!(on_edge(r, pos2(50.0, 2.0)));
        assert!(on_edge(r, pos2(103.0, 30.0)));
        assert!(!on_edge(r, pos2(50.0, 30.0)));
        assert!(!on_edge(r, pos2(110.0, 30.0)));
    }

    #[test]
    fn segment_distance_clamps_to_the_ends() {
        let (a, b) = (pos2(0.0, 0.0), pos2(10.0, 0.0));
        assert_eq!(distance_to_segment(pos2(5.0, 3.0), a, b), 3.0);
        assert_eq!(distance_to_segment(pos2(14.0, 3.0), a, b), 5.0);
    }
}
