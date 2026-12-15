//! Widget mode (mockups 10, 11): the monitors' live previews to scale in a small window
//! with no taskbar button. On hover, Interactive sits top-left; Pin, Show (the Show
//! panel, floating beside it) and "exit widget mode" top-right, on a band kept clear of
//! the tiles. Each tile has its number, its Show square and, on hover, its eye; an
//! audience screen's tile has a red border. With Interactive on, the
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
use seraphim_core::layout::{self, Bands, RectF};
use seraphim_core::model::Monitor;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::Btn;
use crate::{previews, theme};

const BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
const BADGE: f32 = 20.0;
/// The band at the top the buttons show on while hovered, kept clear of the tiles.
pub const CONTROLS_H: f32 = 44.0;
/// Between the eye and the Show square on a tile's badge row, points.
const SQUARE_GAP: f32 = 4.0;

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
                let hovered = ui.rect_contains_pointer(rect);
                taken = tiles(ui, app, &monitors, rect, hovered, out);
            }
            // Kept while one of their menus is open (the frame rate's): the pointer on
            // its way into the menu is over the menu's own layer, not the widget's, and
            // without its button the menu would close.
            if ui.rect_contains_pointer(rect) || egui::Popup::is_any_open(ui.ctx()) {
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
        f64::from((rect.height() - CONTROLS_H).max(1.0)),
    );
    let bands = Bands {
        header: f64::from(BADGE + 4.0),
        footer: 0.0,
        margin: 12.0,
        max_scale: 0.3,
    };
    let fitted = layout::fit(&world, area, bands);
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
    // Interactive mode, as on the canvas: each preview and the desktop area it shows.
    let interactive = app.interactive_active() && app.widget.is_some();
    // The monitor the pointer is on: its number lit, as the selected one's on the canvas.
    let pointer = seraphim_win::shell::cursor_pos();
    // Kept up to date while the pointer moves between screens, previews still or not.
    ui.ctx().request_repaint_after(POINTER_CHECK);
    let map: Vec<(Rect, seraphim_core::model::IRect)> = monitors
        .iter()
        .zip(&rects)
        .map(|(m, r)| (*r, m.rect))
        .collect();
    for (m, &r) in monitors.iter().zip(&rects) {
        tile_px.insert(m.gdi_name.clone(), (r.width() * ppp).round() as u32);
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x26, 0x26, 0x2a));
        if let Some(tex) = app.previews.texture(&m.gdi_name) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(tex.id(), r, uv, Color32::WHITE);
        }
        // What the screen shows over its desktop, then the widget itself, outlined where
        // it sits, as the canvas shows the full window.
        super::layers::paint(ui, app, m, r);
        super::canvas::self_marker(ui, app, m, r);
        super::find_mouse::paint(ui, app, m, r);
        super::find_mouse::pointer(ui, app, m, r);
        if interactive && app.previews.texture(&m.gdi_name).is_some() {
            super::canvas::interactive(ui, app, m, r, &map, true, out);
        }
        // An audience screen's red (tally) border, as on the canvas.
        let audience = app.is_audience(&m.key);
        let border = if audience {
            Stroke::new(2.0, theme::DANGER)
        } else {
            Stroke::new(1.0, theme::LINE2)
        };
        // Inside the tile, so neighbours' borders sit side by side, not over each other.
        ui.painter()
            .rect_stroke(r, CornerRadius::ZERO, border, StrokeKind::Inside);
        // Number badge above the tile's left edge: lit (red for the audience's) on the
        // screen the pointer is on; an audience screen's outlined in red otherwise.
        let badge = Rect::from_min_size(pos2(r.left(), r.top() - BADGE - 4.0), vec2(BADGE, BADGE));
        let link = m.link();
        let active = pointer.is_some_and(|(x, y)| m.rect.contains(x, y));
        let blacked = app.is_blacked_out(&m.gdi_name);
        let (fill, stroke) = match (active, audience) {
            (true, true) => (theme::DANGER, theme::DANGER),
            (true, false) => (theme::accent(), theme::accent()),
            (false, _) if blacked => (Color32::BLACK, Color32::BLACK),
            (false, true) => (Color32::from_rgb(0x33, 0x33, 0x33), theme::DANGER),
            (false, false) => (
                Color32::from_rgb(0x33, 0x33, 0x33),
                Color32::from_rgb(0x4a, 0x4a, 0x4a),
            ),
        };
        crate::widgets::number_badge(
            ui,
            badge,
            m.number,
            egui::FontId::new(11.0, theme::semibold()),
            fill,
            stroke,
            link.is_dock_or_adapter(),
        );
        let tip = match crate::specs::link_label(&app.i18n, &link) {
            Some(t) => format!("{}\n{t}", crate::specs::title(m)),
            None => crate::specs::title(m),
        };
        ui.interact(badge, Id::unique(("widget_badge", &m.key)), Sense::hover())
            .on_hover_text(tip);
        if blacked {
            ui.painter()
                .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(170));
        }
        // At the right of the badge row: the Show square (what the screen shows; a click
        // opens the Show panel for it), where the tile is wide enough for the number, the
        // eye and it; then the eye, on hover or always while it's on (mockup 10).
        let mut right = r.right();
        if r.width() >= 3.0 * BADGE + 2.0 * SQUARE_GAP {
            let square = Rect::from_min_size(pos2(right - BADGE, badge.top()), vec2(BADGE, BADGE));
            super::patterns::swatch(ui, app, m, square, super::patterns::SwatchAt::Widget, out);
            right = square.left() - SQUARE_GAP;
        }
        // The eye's place is kept while it's hidden, so the name doesn't shift on hover.
        let eye = Rect::from_min_size(pos2(right - BADGE, badge.top()), vec2(BADGE, BADGE));
        if hovered || blacked {
            crate::widgets::blackout_eye(
                ui,
                app,
                &m.gdi_name,
                eye,
                Id::unique(("widget_eye", &m.key)),
                out,
            );
        }
        name_row(ui, m, badge, eye.left() - SQUARE_GAP, audience);
    }
    if interactive {
        super::canvas::window_drag_ghost(ui, &map);
    }
    // The capture side sizes frames to the tiles.
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(previews::TILE_PX_KEY), tile_px));
    // Each tile with its badge row above it: what has tips of its own.
    rects
        .iter()
        .map(|r| Rect::from_min_max(pos2(r.left(), r.top() - BADGE - 4.0), r.max))
        .collect()
}

/// How often the widget looks which screen the pointer is on, while nothing else
/// redraws it: soon enough to follow a move, rarely enough to cost nothing.
const POINTER_CHECK: std::time::Duration = std::time::Duration::from_millis(250);

/// Between the badge, the mark and the name.
const NAME_GAP: f32 = 5.0;

/// After the number, as on the canvas: the ★ (primary) or ○ mark, the audience's in
/// red, then the nickname (or the model), shortened with … to end before `right`.
fn name_row(ui: &Ui, m: &Monitor, badge: Rect, right: f32, audience: bool) {
    let marker = Rect::from_center_size(
        pos2(
            badge.right() + NAME_GAP + theme::ICON_SMALL / 2.0,
            badge.center().y,
        ),
        vec2(theme::ICON_SMALL, theme::ICON_SMALL),
    );
    if marker.right() > right {
        return;
    }
    let color = if m.primary { theme::TEXT } else { theme::TEXT3 };
    crate::widgets::monitor_marker(ui, marker, m.primary, audience, color);
    let left = marker.right() + NAME_GAP;
    if right - left < theme::ICON_SMALL {
        return;
    }
    let name = crate::specs::title(m);
    let g = crate::widgets::truncated(ui, &name, theme::small(), theme::TEXT2, right - left);
    let elided = g.elided;
    let top = crate::widgets::cap_centred_top(&g, theme::small().size, badge.center().y);
    let at = Rect::from_min_size(pos2(left, top), g.size());
    ui.painter().galley(at.min, g, theme::TEXT2);
    if elided {
        let _ = ui
            .interact(at, Id::unique(("widget_name", &m.key)), Sense::hover())
            .on_hover_text(name);
    }
}

/// Hover controls over a dark gradient: Interactive and the frame rate (left), the
/// readout, Pin and exit (right). No visible grip: the widget resizes from its edges and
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
    place(ui, rect.min + vec2(6.0, 6.0), &mut |ui| {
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
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(
            rect.min + vec2(12.0 + s, 6.0),
            vec2(90.0, s),
        )),
        |ui| {
            let r = Btn::text(&fps_label)
                .chevron()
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
                    let choices = std::iter::once((seraphim_core::settings::ADAPTIVE_FPS, true))
                        .chain(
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
        },
    );
    // Right to left: exit, Show, Pin, then Debug's readout (as on the canvas).
    super::usage::readout(
        ui,
        app,
        pos2(rect.right() - 3.0 * s - 26.0, rect.top() + 6.0 + s / 2.0),
        Align2::RIGHT_CENTER,
    );
    let pin_tip = t("sc-pin");
    place(
        ui,
        pos2(rect.right() - 3.0 * s - 18.0, rect.top() + 6.0),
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
    // Show: the Show panel, floating beside the widget.
    let show_tip = t("show-button-tip");
    place(
        ui,
        pos2(rect.right() - 2.0 * s - 12.0, rect.top() + 6.0),
        &mut |ui| {
            if Btn::icon(Icon::FitToScreen)
                .on(app.pattern_window.is_some())
                .tip(&show_tip)
                .show(ui)
                .clicked()
            {
                out.push(Command::OpenPatternWindow(super::canvas::show_toggle(app)));
            }
        },
    );
    let exit_tip = crate::dialogs::settings::tip_with_keys(
        app,
        &t("widget-exit-tip"),
        seraphim_core::keymap::Action::WidgetMode,
    );
    place(
        ui,
        pos2(rect.right() - s - 6.0, rect.top() + 6.0),
        &mut |ui| {
            if Btn::icon(Icon::ShrinkScreen)
                .on(true)
                .tip(&exit_tip)
                .show(ui)
                .clicked()
            {
                // Ctrl+Shift+click quits instead.
                let quit = ui.input(|i| i.modifiers.command && i.modifiers.shift);
                out.push(if quit {
                    Command::Quit
                } else {
                    Command::WidgetMode
                });
            }
        },
    );
}
