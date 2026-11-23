//! Widget mode (mockups 10, 11): the monitors' live previews to scale in a small window
//! with no taskbar button. On hover, Interactive sits top-left, Pin and "exit widget
//! mode" top-right. With Interactive on, the previews work as on the canvas: hover
//! outlines a window, click focuses, drag moves (onto another tile: sends it there),
//! double-click maximizes. Drag the background to move the widget; double-click it or
//! use the tray icon to return to the full window. Previews run at Settings → Preview →
//! Widget Frame Rate.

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

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    CentralPanel::no_frame()
        .frame(Frame::new().fill(BG))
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
            bg.on_hover_text_at_pointer(app.i18n.t("widget-tip"));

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
            } else {
                let hovered = ui.rect_contains_pointer(rect);
                tiles(ui, app, &monitors, rect, hovered, out);
            }
            if ui.rect_contains_pointer(rect) {
                controls(ui, app, rect, out);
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
) {
    let world: Vec<RectF> = monitors.iter().map(|m| RectF::from(m.rect)).collect();
    let area = RectF::new(
        f64::from(rect.left()),
        f64::from(rect.top()),
        f64::from(rect.width()),
        f64::from(rect.height()),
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
        super::find_mouse::paint(ui, app, m, r);
        if interactive && app.previews.texture(&m.gdi_name).is_some() {
            super::canvas::interactive(ui, app, m, r, &map, out);
        }
        let p = ui.painter();
        p.rect_stroke(
            r,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::LINE2),
            StrokeKind::Outside,
        );
        // Number badge above the tile's left edge.
        let badge = Rect::from_min_size(pos2(r.left(), r.top() - BADGE - 4.0), vec2(BADGE, BADGE));
        p.rect_filled(
            badge,
            CornerRadius::ZERO,
            Color32::from_rgb(0x33, 0x33, 0x33),
        );
        p.rect_stroke(
            badge,
            CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4a, 0x4a)),
            StrokeKind::Inside,
        );
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            m.number.to_string(),
            egui::FontId::new(11.0, theme::semibold()),
            Color32::WHITE,
        );
        ui.interact(badge, Id::unique(("widget_badge", &m.key)), Sense::hover())
            .on_hover_text(crate::specs::title(m));
        let blacked = app.is_blacked_out(&m.gdi_name);
        if blacked {
            ui.painter()
                .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(170));
        }
        // The eye shows on hover, or always while it's on (mockup 10).
        if hovered || blacked {
            let eye = Rect::from_min_size(pos2(r.right() - BADGE, badge.top()), vec2(BADGE, BADGE));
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
    if interactive {
        super::canvas::window_drag_ghost(ui, &map);
    }
    // The capture side sizes frames to the tiles.
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(previews::TILE_PX_KEY), tile_px));
}

/// Hover controls over a dark gradient: Interactive (left), Pin and exit (right).
fn controls(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let band = Rect::from_min_size(rect.min, vec2(rect.width(), 44.0));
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
    let interactive_tip = t("interactive-tip");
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
    let pin_tip = t("sc-pin");
    place(
        ui,
        pos2(rect.right() - 2.0 * s - 12.0, rect.top() + 6.0),
        &mut |ui| {
            if Btn::icon(Icon::PinFilled)
                .on(app.settings.ui.pinned)
                .tip(&pin_tip)
                .show(ui)
                .clicked()
            {
                out.push(Command::TogglePin);
            }
        },
    );
    let exit_tip = t("widget-exit-tip");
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
                out.push(Command::WidgetMode);
            }
        },
    );
}
