//! Widget mode (mockups 10, 11): the monitors' live previews to scale in a small window
//! with no taskbar button. On hover, Show (the Show panel, floating beside it) and
//! Interactive sit top-left; Pin and "exit widget mode" top-right, on a band kept clear
//! of the tiles. Each tile has its number, its Show square and, on hover, its eye, above
//! it or where its neighbours leave room; one that's off has Power On in its middle.
//! Under the tiles, the virtual screens and the disconnected duplicates, by square and name. An audience screen's tile has a red border. With Interactive on, the
//! previews work as on the canvas: hover outlines a window, click focuses, drag moves
//! (onto another tile: sends it there), double-click maximizes. Drag the background to
//! move the widget; double-click it or use the tray icon to return to the full window.
//! Previews run at Settings → Previews → Widget Frame Rate.

use std::collections::HashMap;

use egui::emath::GuiRounding as _;
use egui::{
    Align2, CentralPanel, Color32, CornerRadius, Frame, Id, Rect, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use seraphim_core::layout::{self, Bands, RectF, Slot};
use seraphim_core::model::Monitor;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::Btn;
use crate::{previews, theme};

const BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
/// Behind a tile's picture, until there's one.
const BOX_FILL: Color32 = Color32::from_rgb(0x26, 0x26, 0x2a);
const BADGE: f32 = 20.0;
/// The band at the top the buttons show on while hovered, kept clear of the tiles.
pub const CONTROLS_H: f32 = 44.0;
/// Between the eye and the Show square on a tile's badge row, points.
const SQUARE_GAP: f32 = 4.0;
/// Between a tile and its badge row, points.
const ROW_GAP: f32 = 4.0;
/// All round the tiles, points.
const MARGIN: f32 = 12.0;
/// Between a square and the name beside it, under the tiles.
const CHIP_NAME_GAP: f32 = 6.0;
/// Between two of the screens under the tiles, points.
const CHIP_GAP: f32 = 8.0;
/// The widest one of them is.
const CHIP_MAX: f32 = 130.0;
/// A connected screen's number square.
pub(super) const BADGE_FILL: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// A badge row with room for the number, the eye and the Show square.
const ROW_W: f32 = SQUARES_W + POINT;
/// The three squares of a badge row, side by side.
const SQUARES_W: f32 = 3.0 * BADGE + 2.0 * SQUARE_GAP;
/// Room for the point of a joined display's number, left of its square.
const POINT: f32 = BADGE * crate::widgets::JOINED_POINT;

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    // See-through until hovered, where the setting asks (Settings → Interactive).
    let fill = if app.widget_see_through() {
        Color32::TRANSPARENT
    } else {
        BG
    };
    CentralPanel::no_frame()
        .frame(Frame::new().fill(fill))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            // Moving and leaving: the background takes drags and double-clicks; tiles and
            // buttons drawn after it get the pointer first.
            let bg = ui.interact(rect, Id::unique("widget_bg"), Sense::click_and_drag());
            if bg.drag_started() {
                out.push(Command::StartWindowDrag);
            }
            if bg.double_clicked() {
                out.push(Command::WidgetMode);
            }

            let monitors: Vec<&Monitor> = app
                .monitors()
                .iter()
                .filter(|m| m.mirror_of.is_none())
                .collect();
            if monitors.is_empty() {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    app.i18n.t("canvas-reading"),
                    theme::small(),
                    theme::TEXT3,
                );
            }
            let mut taken = Vec::new();
            if !monitors.is_empty() {
                let hovered = hovered(ui, app, rect);
                // The profile's monitors that aren't connected, after the others.
                let gone = app.stand_ins();
                let all: Vec<&Monitor> = monitors.iter().copied().chain(&gone).collect();
                taken = tiles(ui, app, &all, rect, hovered, out);
                taken.extend(chips(ui, app, rect, out));
            }
            // Kept while one of their menus is open (the frame rate's): the pointer on
            // its way into the menu is over the menu's own layer, not the widget's, and
            // without its button the menu would close.
            if hovered(ui, app, rect) || egui::Popup::is_any_open(ui.ctx()) {
                controls(ui, app, rect, out);
                taken.push(Rect::from_min_size(
                    rect.min,
                    vec2(rect.width(), CONTROLS_H),
                ));
            }
            // "Drag to move it" only over the empty background: over the buttons and
            // tiles their own tips show.
            let pointer = ui.ctx().pointer_hover_pos();
            if pointer.is_some_and(|p| !taken.iter().any(|r| r.contains(p))) {
                bg.on_hover_text_at_pointer(app.i18n.t("widget-tip"));
            }
        });
}

/// Whether the pointer is over the widget; on its frame too, where egui has lost it.
fn hovered(ui: &Ui, app: &SeraphimApp, rect: Rect) -> bool {
    ui.rect_contains_pointer(rect)
        || (app.widget_hovered() && ui.ctx().pointer_hover_pos().is_none())
}

/// Room round the tiles: their badge rows above (and below, where a tile under another
/// has its own there), a margin all round. As large as the widget is made: it keeps the
/// monitors' shape ([`aspect`]), so they fill it.
fn bands(world: &[RectF]) -> Bands {
    let row = f64::from(BADGE + ROW_GAP);
    Bands {
        header: row,
        footer: if layout::header_goes_below(world) {
            row
        } else {
            0.0
        },
        margin: f64::from(MARGIN),
        max_scale: 1.0,
    }
}

/// The monitors the widget shows, on the desktop: the connected ones, then the current
/// profile's disconnected ones where it has them.
fn world(app: &SeraphimApp) -> Vec<RectF> {
    app.monitors()
        .iter()
        .filter(|m| m.mirror_of.is_none())
        .map(|m| RectF::from(m.rect))
        .chain(
            super::canvas::disconnected(app, (0, 0))
                .into_iter()
                .map(|(_, r)| RectF::from(r)),
        )
        .collect()
}

/// The widget's size, `width` points wide, that fits its monitors tightly.
pub fn tight(app: &SeraphimApp, width: f32) -> Option<egui::Vec2> {
    let world = world(app);
    layout::tight_size(
        &world,
        bands(&world),
        f64::from(CONTROLS_H + chips_h(app)),
        Some(f64::from(width)),
        0.0,
    )
    .map(|(w, h)| vec2(w as f32, h as f32))
}

/// The widget's shape for resizing, in physical pixels (`ppp` a point): the monitors'
/// width over height, and what goes round them.
pub fn aspect(app: &SeraphimApp, ppp: f32) -> Option<seraphim_win::snap::Aspect> {
    let world = world(app);
    let w = world.iter().map(|r| r.right()).reduce(f64::max)?
        - world.iter().map(|r| r.x).reduce(f64::min)?;
    let h = world.iter().map(|r| r.bottom()).reduce(f64::max)?
        - world.iter().map(|r| r.y).reduce(f64::min)?;
    let ratio = w / h.max(1e-6);
    let ppp = f64::from(ppp);
    let bands = bands(&world);
    Some(seraphim_win::snap::Aspect {
        ratio,
        extra_w: 2.0 * bands.margin * ppp,
        extra_h: (f64::from(CONTROLS_H + chips_h(app))
            + 2.0 * bands.margin
            + bands.header
            + bands.footer)
            * ppp,
    })
}

fn tiles(
    ui: &mut Ui,
    app: &SeraphimApp,
    monitors: &[&Monitor],
    rect: Rect,
    hovered: bool,
    out: &mut Vec<Command>,
) -> Vec<Rect> {
    let world: Vec<RectF> = monitors.iter().map(|m| RectF::from(m.rect)).collect();
    // The widget under the buttons' band: they show only while hovered, but never over
    // a tile or its badge row.
    let area = RectF::new(
        f64::from(rect.left()),
        f64::from(rect.top() + CONTROLS_H),
        f64::from(rect.width()),
        f64::from((rect.height() - CONTROLS_H - chips_h(app)).max(1.0)),
    );
    let fitted = layout::fit(&world, area, bands(&world));
    // Tiles touch: a badge row that would fall on a neighbour goes below its tile, beside
    // it, or last inside it, as the canvas's headers do.
    let slots = layout::label_slots(
        &fitted.rects,
        area,
        f64::from(BADGE + ROW_GAP),
        0.0,
        f64::from(ROW_W + ROW_GAP),
    );
    let ppp = ui.pixels_per_point();
    let mut tile_px: HashMap<String, u32> = HashMap::new();
    let rects: Vec<Rect> = fitted
        .rects
        .iter()
        .map(|r| {
            Rect::from_min_size(pos2(r.x as f32, r.y as f32), vec2(r.w as f32, r.h as f32))
                .round_to_pixels(ppp)
        })
        .collect();
    let rows: Vec<Rect> = rects
        .iter()
        .zip(&slots)
        .map(|(r, l)| row_at(*r, l.header))
        .collect();
    // Interactive mode, as on the canvas: each preview and the desktop area it shows.
    let interactive = app.interactive_active() && app.widget.is_some();
    let map: Vec<(Rect, seraphim_core::model::IRect)> = monitors
        .iter()
        .zip(&rects)
        .map(|(m, r)| (*r, app.previewed_rect(m)))
        .collect();
    // By their places, the disconnected ones too: a projector in standby may be one.
    let with_gone: Vec<Monitor> = monitors.iter().map(|m| (*m).clone()).collect();
    for (((m, &r), &row), slot) in monitors.iter().zip(&rects).zip(&rows).zip(&slots) {
        let inside = slot.header == Slot::Inside;
        if seraphim_core::profiles::stand_in_id(&m.gdi_name).is_some() {
            gone_tile(ui, app, m, r, out);
            power_on(ui, app, m, clear_of(r, row, inside), true, out);
            badge_row(ui, app, m, row, false, hovered, out);
            continue;
        }
        tile_px.insert(m.gdi_name.clone(), (r.width() * ppp).round() as u32);
        let p = ui.painter();
        // One that's off shows nothing, not even a box.
        let off = app.is_off(m);
        let tex = app.previews.texture(&m.gdi_name).filter(|_| !off);
        let fade = super::canvas::seam_fade(app, &with_gone, m, r, BG);
        // See-through, there's no color behind to fade into: the picture itself goes. The
        // layers drawn over it can't: with any, all of it fades into the widget's own color.
        let see_through = app.widget_see_through() && !has_layers(app, m);
        if let Some(fade) = fade.as_ref().filter(|_| see_through) {
            p.add(super::canvas::faded_out(
                tex.map(|t| t.id()),
                BOX_FILL,
                r,
                fade,
            ));
        } else if !off {
            p.rect_filled(r, CornerRadius::ZERO, BOX_FILL);
            if let Some(tex) = tex {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                p.image(tex.id(), r, uv, Color32::WHITE);
            }
        }
        // What the screen shows over its desktop, then the widget itself, outlined where
        // it sits, as the canvas shows the full window.
        if !off {
            super::layers::paint(ui, app, m, r);
            super::canvas::self_marker(ui, app, m, r);
            super::find_mouse::paint(ui, app, m, r);
            super::find_mouse::pointer(ui, app, m, r);
        }
        if interactive && !off && app.previews.texture(&m.gdi_name).is_some() {
            super::canvas::interactive(ui, app, m, r, &map, true, out);
        }
        let level = app.blackout_level(&m.gdi_name);
        if level > 0.0 && !off {
            if level < 1.0 {
                ui.ctx().request_repaint();
            }
            let dim =
                Color32::from_black_alpha((super::canvas::BLACKOUT_DIM * level).round() as u8);
            if let Some(fade) = fade.as_ref().filter(|_| see_through) {
                ui.painter()
                    .add(super::canvas::faded_out(None, dim, r, fade));
            } else {
                ui.painter().rect_filled(r, CornerRadius::ZERO, dim);
            }
        }
        if let Some(fade) = fade.filter(|_| !see_through) {
            ui.painter().add(egui::Shape::mesh(fade));
        }
        power_on(ui, app, m, clear_of(r, row, inside), false, out);
        // An audience screen's red (tally) border. Inside the tile: tiles touch, and
        // outside it would run over the neighbour's.
        let border = if app.is_audience(&m.key) {
            Stroke::new(2.0, theme::DANGER)
        } else {
            Stroke::new(1.0, theme::LINE2)
        };
        if off {
            // As a disconnected one's.
            super::canvas::dashed_rect(ui, r.shrink(0.5), super::canvas::gone_color(app, m));
        } else {
            ui.painter()
                .rect_stroke(r, CornerRadius::ZERO, border, StrokeKind::Inside);
        }
        badge_row(ui, app, m, row, inside && !off, hovered, out);
    }
    if interactive {
        super::canvas::window_drag_ghost(ui, &map);
    }
    // The capture side sizes frames to the tiles.
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(previews::TILE_PX_KEY), tile_px));
    // Each tile and its badge row: what has tips of its own.
    rects.iter().chain(&rows).copied().collect()
}

/// How many screens stand under the tiles.
fn chip_count(app: &SeraphimApp) -> usize {
    app.show.virtual_screens.len() + super::canvas::gone_duplicates(app).count()
}

/// The height of the row under the tiles, with its margin; 0 without one.
fn chips_h(app: &SeraphimApp) -> f32 {
    if chip_count(app) == 0 {
        0.0
    } else {
        BADGE + MARGIN
    }
}

/// The screens with no tile, in a row at the bottom: the virtual ones and the duplicates
/// that aren't connected. Returns where each is.
fn chips(ui: &Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) -> Vec<Rect> {
    let n = chip_count(app);
    if n == 0 {
        return Vec::new();
    }
    let row = rect.shrink(MARGIN);
    let step = ((row.width() + CHIP_GAP) / n as f32).min(CHIP_MAX + CHIP_GAP);
    let at = |i: usize| {
        let min = pos2(row.left() + step * i as f32, row.bottom() - BADGE);
        Rect::from_min_size(min, vec2((step - CHIP_GAP).max(BADGE), BADGE))
    };
    for (i, v) in app.show.virtual_screens.iter().enumerate() {
        super::virtual_screens::chip(ui, app, v, at(i), out);
    }
    let first = app.show.virtual_screens.len();
    for (i, d) in super::canvas::gone_duplicates(app).enumerate() {
        let mut m = d.stand_in(seraphim_core::model::IRect::default());
        let prefs = app.settings.monitors.get(&d.key.id());
        m.nickname = prefs.and_then(|p| p.nickname.clone());
        let badge = chip(ui, &m, at(first + i), true, out);
        let stroke = super::canvas::gone_color(app, &m);
        crate::widgets::number_badge(ui, badge, 0, badge_font(), BADGE_FILL, stroke, false);
    }
    (0..n).map(at).collect()
}

/// The name of a screen under the tiles, in `r`, and where its square goes. A click
/// selects it.
pub(super) fn chip(ui: &Ui, m: &Monitor, r: Rect, gone: bool, out: &mut Vec<Command>) -> Rect {
    let badge = Rect::from_min_size(r.min, vec2(BADGE, BADGE));
    let title = crate::specs::title(m);
    let left = badge.right() + CHIP_NAME_GAP;
    let width = r.right() - left;
    if width >= BADGE {
        let color = if gone { theme::GONE } else { theme::TEXT };
        let g = crate::widgets::truncated(ui, &title, theme::small(), color, width);
        let cap = theme::small().size * crate::widgets::CAP_HEIGHT;
        let top = badge.center().y + cap / 2.0 - crate::widgets::baseline(&g);
        ui.painter().galley(pos2(left, top), g, color);
    }
    let resp = ui
        .interact(r, Id::unique(("widget chip", &m.key)), Sense::click())
        .on_hover_text(title);
    if resp.clicked() {
        out.push(Command::Select(m.key.clone()));
    }
    badge
}

/// The font of the number in a tile's square.
pub(super) fn badge_font() -> egui::FontId {
    egui::FontId::new(11.0, theme::semibold())
}

/// Whether [`super::layers::paint`] draws anything on `m`'s tile (a blackout isn't its).
fn has_layers(app: &SeraphimApp, m: &Monitor) -> bool {
    let mut live = app.show.live(&m.key.id());
    live.blackout = false;
    !live.is_clear()
}

/// Where the badge row of the tile `r` is, in its slot.
fn row_at(r: Rect, slot: Slot) -> Rect {
    let (min, w) = match slot {
        Slot::Above => (pos2(r.left(), r.top() - ROW_GAP - BADGE), r.width()),
        Slot::Below => (pos2(r.left(), r.bottom() + ROW_GAP), r.width()),
        Slot::Right => (pos2(r.right() + ROW_GAP, r.top()), ROW_W),
        Slot::Left => (pos2(r.left() - ROW_GAP - ROW_W, r.top()), ROW_W),
        Slot::Inside => (r.min + vec2(ROW_GAP, ROW_GAP), r.width() - 2.0 * ROW_GAP),
    };
    Rect::from_min_size(min, vec2(w.max(BADGE), BADGE))
}

/// The tile `r` less its badge row, when that's `inside` it.
fn clear_of(r: Rect, row: Rect, inside: bool) -> Rect {
    if inside {
        Rect::from_min_max(pos2(r.left(), row.bottom().min(r.bottom())), r.max)
    } else {
        r
    }
}

/// How wide clicks are taken round Power On: wider than its label.
const POWER_W: f32 = 140.0;
/// How long after a click there more are taken, seconds: as long as a double-click.
const POWER_HOLD: f64 = 0.6;

/// Power On in the middle of `room`, the tile of a display that's off, or how long a
/// projector has been on its way. Nothing where that has no room.
pub(super) fn power_on(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    room: Rect,
    gone: bool,
    out: &mut Vec<Command>,
) {
    // As tall as on the canvas, or as the room there is.
    let height = room.size().min_elem().min(super::canvas::BADGE);
    if height < BADGE {
        return;
    }
    let button = super::power::PowerButton::waking(app, m, gone);
    let id = Id::unique(("widget_power", &m.key));
    let held = id.with("held");
    let now = ui.input(|i| i.time);
    let clicked: Option<f64> = ui.data(|d| d.get_temp(held));
    // A double-click's second click, with the button gone or busy by then: not the
    // background's, which would leave the widget.
    if button.is_some() || clicked.is_some_and(|at| now - at < POWER_HOLD) {
        let at = Rect::from_center_size(room.center(), vec2(POWER_W, height));
        ui.interact(at.intersect(room), held, Sense::click());
    }
    let Some(button) = button else {
        return;
    };
    let before = out.len();
    button.show_centred(ui, room, height, id, out);
    if out.len() > before {
        ui.data_mut(|d| d.insert_temp(held, now));
    }
}

/// A tile's badge row: its number at the left; at
/// the right the Show square (what the screen shows; a click opens the Show panel for
/// it), where there's room for all three, and the eye, on hover or always while it's on
/// (mockup 10). `over_picture`: on a dark band, readable over the preview.
fn badge_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    row: Rect,
    over_picture: bool,
    hovered: bool,
    out: &mut Vec<Command>,
) {
    if over_picture {
        ui.painter()
            .rect_filled(row, CornerRadius::ZERO, Color32::from_black_alpha(150));
    }
    let mut row = row;
    if app.joined_left(&m.key) {
        // Its point stays in the row: left of it may be another tile's square.
        row.min.x += POINT;
    }
    let badge = Rect::from_min_size(row.min, vec2(BADGE, BADGE));
    number(ui, app, m, badge);
    if app.is_duplicate(m) {
        return;
    }
    let mut right = row.right();
    if row.width() >= SQUARES_W {
        let square = Rect::from_min_size(pos2(right - BADGE, row.top()), vec2(BADGE, BADGE));
        super::patterns::swatch(ui, app, m, square, super::patterns::SwatchAt::Widget, out);
        right = square.left() - SQUARE_GAP;
    }
    if hovered || app.is_blacked_out(&m.gdi_name) {
        let eye = Rect::from_min_size(pos2(right - BADGE, row.top()), vec2(BADGE, BADGE));
        crate::widgets::blackout_eye(
            ui,
            app,
            &m.gdi_name,
            eye,
            Id::unique(("widget_eye", &m.key)),
            out,
        );
    }
}

/// The number square, in `badge`; the screen-off mark for a display that isn't connected.
fn number(ui: &Ui, app: &SeraphimApp, m: &Monitor, badge: Rect) {
    let gone = seraphim_core::profiles::stand_in_id(&m.gdi_name).is_some();
    let link = m.link();
    crate::widgets::number_badge(
        ui,
        badge,
        // One that's off is as good as not connected.
        if app.is_off(m) { 0 } else { m.number },
        badge_font(),
        BADGE_FILL,
        if gone || app.is_off(m) {
            super::canvas::gone_color(app, m)
        } else {
            Color32::from_rgb(0x4a, 0x4a, 0x4a)
        },
        app.joined_left(&m.key),
    );
    if gone {
        return;
    }
    let tip = match crate::specs::link_label(&app.i18n, &link) {
        Some(t) => format!("{}\n{t}", crate::specs::title(m)),
        None => crate::specs::title(m),
    };
    ui.interact(badge, Id::unique(("widget_badge", &m.key)), Sense::hover())
        .on_hover_text(tip);
}

/// A disconnected monitor's tile: a dashed outline with nothing in it, yellow while a projector is on its way on. Its
/// badge row is drawn after it, as every tile's.
fn gone_tile(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, r: Rect, out: &mut Vec<Command>) {
    let warming = app
        .projector_address(&m.key)
        .and_then(|a| app.projector_status(a))
        .is_some_and(|s| s.switching().is_some());
    let color = if warming {
        theme::WARNING
    } else if app.is_audience(&m.key) {
        theme::DANGER
    } else if app.selected.as_ref() == Some(&m.key) {
        theme::accent()
    } else {
        theme::TEXT3
    };
    // Its 1-point line half in: inside the tile, as the others' borders.
    super::canvas::dashed_rect(ui, r.shrink(0.5), color);
    let resp = ui
        .interact(r, Id::unique(("widget_gone", &m.key)), Sense::click())
        .on_hover_text(format!(
            "{}\n{}",
            crate::specs::title(m),
            app.i18n.t("inspector-disconnected")
        ));
    if resp.clicked() {
        out.push(Command::Select(m.key.clone()));
    }
}

/// Hover controls over a dark gradient: Show, Interactive, the frame rate and the
/// readout (left), Pin and exit (right). No visible grip: the widget resizes from its edges and
/// corners, as the full window does.
fn controls(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let band = Rect::from_min_size(rect.min, vec2(rect.width(), CONTROLS_H));
    let mut mesh = egui::Mesh::default();
    let top = Color32::from_black_alpha(230);
    let clear = Color32::TRANSPARENT;
    mesh.colored_vertex(band.left_top(), top);
    mesh.colored_vertex(band.right_top(), top);
    mesh.colored_vertex(band.right_bottom(), clear);
    mesh.colored_vertex(band.left_bottom(), clear);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));

    let s = theme::BUTTON_H;
    let place = |ui: &mut Ui, at: egui::Pos2, f: &mut dyn FnMut(&mut Ui)| {
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(s, s))),
            |ui| f(ui),
        );
    };
    let interactive_tip = crate::dialogs::settings::tip_with_keys(
        app,
        &t("interactive-tip"),
        seraphim_core::keymap::Action::Interactive,
    );
    // Show: the Show panel, floating beside the widget. Docked (in the full window), it
    // isn't shown here: off, and a click floats it.
    let show_tip = t("show-button-tip");
    let floating = app.pattern_window.as_ref().is_some_and(|w| !w.docked);
    place(ui, rect.min + vec2(6.0, 6.0), &mut |ui| {
        if Btn::icon(Icon::FitToScreen)
            .on(floating)
            .tip(&show_tip)
            .show(ui)
            .clicked()
        {
            out.push(if app.patterns_docked() {
                Command::DockPatternWindow(false)
            } else {
                Command::OpenPatternWindow(super::canvas::show_toggle(app))
            });
        }
    });
    place(ui, rect.min + vec2(12.0 + s, 6.0), &mut |ui| {
        if Btn::icon(Icon::Cursor1)
            .on(app.settings.ui.interactive)
            .tip(&interactive_tip)
            .show(ui)
            .clicked()
        {
            out.push(Command::ToggleInteractive);
        }
    });
    // The widget's own frame rate (Settings → Previews → Widget Frame Rate).
    let fps = app.settings.preview.widget_fps;
    let adaptive = app.settings.preview.widget_fps_adaptive;
    let fps_label = crate::chrome::fps_label(app, fps, adaptive);
    let fps_right = ui
        .scope_builder(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(
                rect.min + vec2(18.0 + 2.0 * s, 6.0),
                vec2(90.0, s),
            )),
            |ui| {
                // Its rates are set ones, two digits at most.
                let widest = crate::chrome::fps_label(app, 88, adaptive);
                let w = Btn::text(&widest).chevron().width(ui);
                let r = Btn::text(&fps_label)
                    .chevron()
                    .min_width(w)
                    .tip(&t("widget-fps-tip"))
                    .show(ui);
                egui::Popup::menu(&r)
                    .frame(crate::widgets::popup_frame())
                    .align(egui::RectAlign::BOTTOM_START)
                    .gap(4.0)
                    .width(r.rect.width())
                    .show(|ui| {
                        ui.set_width(r.rect.width());
                        // Adaptive (the default), a line, then the fixed rates, as the toolbar.
                        let choices =
                            std::iter::once((seraphim_core::settings::ADAPTIVE_FPS, true)).chain(
                                seraphim_core::settings::WIDGET_FPS
                                    .iter()
                                    .map(|&f| (f, false)),
                            );
                        for (f, adapts) in choices {
                            if !adapts && f == seraphim_core::settings::WIDGET_FPS[0] {
                                ui.separator();
                            }
                            let label = crate::chrome::fps_label(app, f, adapts);
                            let chosen = f == fps && adapts == adaptive;
                            if crate::widgets::menu_item(ui, &label, chosen).clicked() {
                                out.push(Command::SetWidgetFps(f, adapts));
                                ui.close();
                            }
                        }
                    });
                r.rect.right()
            },
        )
        .inner;
    // Debug's readout right after the frame rate, its lines lined up on the left.
    super::usage::readout(
        ui,
        app,
        pos2(fps_right + 8.0, rect.top() + 6.0 + s / 2.0),
        Align2::LEFT_CENTER,
    );
    // Right to left: exit, Pin.
    let pin_tip = t("sc-pin");
    place(
        ui,
        pos2(rect.right() - 2.0 * s - 12.0, rect.top() + 6.0),
        &mut |ui| {
            if Btn::icon(Icon::Pin)
                .on(app.settings.ui.pinned)
                .tip(&pin_tip)
                .show(ui)
                .clicked()
            {
                out.push(Command::TogglePin);
            }
        },
    );
    // Ctrl+Shift+click quits instead: while they're held, the button shows an ×.
    let quit = ui.input(|i| i.modifiers.command && i.modifiers.shift);
    let (exit_icon, exit_tip) = if quit {
        (
            Icon::Close,
            crate::dialogs::settings::tip_with_keys(
                app,
                &t("quit"),
                seraphim_core::keymap::Action::Quit,
            ),
        )
    } else {
        (
            Icon::ShrinkScreen,
            crate::dialogs::settings::tip_with_keys(
                app,
                &t("widget-exit-tip"),
                seraphim_core::keymap::Action::WidgetMode,
            ),
        )
    };
    place(
        ui,
        pos2(rect.right() - s - 6.0, rect.top() + 6.0),
        &mut |ui| {
            if Btn::icon(exit_icon)
                .on(!quit)
                .tip(&exit_tip)
                .show(ui)
                .clicked()
            {
                out.push(if quit {
                    Command::Quit
                } else {
                    Command::WidgetMode
                });
            }
        },
    );
}
