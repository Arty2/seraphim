//! The Tabular view (mockup `table.t`): one row per monitor, one column per spec.
//! Thumbnails are live at 1 fps; brightness and contrast fill in with DDC/CI in
//! M4; the blackout column arrives with blackout in M6.

use egui::{
    Align, Align2, CentralPanel, Color32, CornerRadius, Frame, Layout, Rect, Sense, Stroke,
    StrokeKind, Ui, vec2,
};
use egui_extras::{Column, TableBuilder};
use seraphim_core::model::{Monitor, format_hz};

use crate::app::{Command, Displays, SeraphimApp};
use crate::icons::Icon;
use crate::{specs, theme};

const ROW_H: f32 = 64.0;
const HEADER_H: f32 = 40.0;
const SELECTED_ROW: Color32 = Color32::from_rgb(0x22, 0x28, 0x31);

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    CentralPanel::no_frame()
        .frame(Frame::new().fill(theme::BG))
        .show(ui, |ui| {
            let message = match &app.displays {
                Displays::Reading => Some(app.i18n.t("canvas-reading")),
                Displays::Failed(e) => Some(
                    app.i18n
                        .t_args("canvas-error", &[("error", e.clone().into())]),
                ),
                Displays::Ready(m) if m.is_empty() => Some(app.i18n.t("canvas-none")),
                Displays::Ready(_) => None,
            };
            if let Some(text) = message {
                ui.painter().text(
                    ui.max_rect().center(),
                    Align2::CENTER_CENTER,
                    text,
                    theme::body(),
                    theme::TEXT3,
                );
                return;
            }
            table(ui, app, out);
        });
}

fn table(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id).to_uppercase();
    let monitors = app.monitors();
    ui.style_mut().visuals.selection.bg_fill = SELECTED_ROW;
    ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x24, 0x24, 0x24);
    ui.spacing_mut().item_spacing.x = 0.0;

    let headers = [
        String::new(),
        "#".to_owned(),
        String::new(),
        t("col-model"),
        t("col-brand"),
        t("col-size"),
        t("col-resolution"),
        t("col-refresh"),
        t("col-scale"),
        t("col-orientation"),
        t("col-hdr"),
        t("col-bit-depth"),
        t("col-brightness"),
        t("col-contrast"),
        t("col-port"),
        t("col-graphics-card"),
    ];
    let mut builder = TableBuilder::new(ui)
        .striped(false)
        .sense(Sense::click())
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::exact(86.0))
        .column(Column::exact(32.0))
        .column(Column::exact(30.0));
    for _ in 3..headers.len() - 1 {
        builder = builder.column(Column::auto().at_least(48.0).clip(true));
    }
    builder = builder.column(Column::remainder().at_least(80.0).clip(true));

    builder
        .header(HEADER_H, |mut row| {
            for h in &headers {
                row.col(|ui| {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(h)
                            .font(theme::label_caps())
                            .color(theme::TEXT3),
                    );
                    ui.add_space(10.0);
                });
            }
        })
        .body(|body| {
            body.rows(ROW_H, monitors.len(), |mut row| {
                let m = &monitors[row.index()];
                row.set_selected(app.selected.as_ref() == Some(&m.key));
                cells(&mut row, app, m, out);
                if row.response().clicked() {
                    out.push(Command::Select(m.key.clone()));
                }
            });
        });
}

fn cells(
    row: &mut egui_extras::TableRow<'_, '_>,
    app: &SeraphimApp,
    m: &Monitor,
    out: &mut Vec<Command>,
) {
    let i18n = &app.i18n;
    let selected = app.selected.as_ref() == Some(&m.key);
    let text = |ui: &mut Ui, s: &str, color: Color32| {
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(s)
                    .font(egui::FontId::proportional(12.5))
                    .color(color),
            )
            .truncate(),
        );
        ui.add_space(10.0);
    };
    row.col(|ui| thumbnail(ui, app, m));
    row.col(|ui| {
        text(
            ui,
            &m.number.to_string(),
            if selected { theme::ACCENT } else { theme::TEXT },
        )
    });
    row.col(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(30.0, ROW_H), Sense::hover());
        let ir = Rect::from_center_size(r.center(), egui::Vec2::splat(theme::ICON_SMALL));
        if m.primary {
            Icon::StarFilled.paint(ui, ir, theme::TEXT);
            resp.on_hover_text(i18n.t("primary-tip"));
        } else {
            Icon::Checkbox.paint(ui, ir, theme::TEXT3);
        }
    });
    row.col(|ui| {
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(specs::title(m))
                .font(egui::FontId::proportional(12.5))
                .color(theme::TEXT),
        );
        ui.add_space(4.0);
        let (r, resp) = ui.allocate_exact_size(egui::Vec2::splat(16.0), Sense::click());
        Icon::Launch.paint(
            ui,
            r.shrink(2.0),
            if resp.hovered() {
                theme::TEXT
            } else {
                theme::TEXT3
            },
        );
        if resp.on_hover_text(i18n.t("spec-search-tip")).clicked() {
            out.push(Command::Open(m.spec_search_url()));
        }
        ui.add_space(10.0);
    });
    let dim = theme::TEXT3;
    let normal = theme::TEXT;
    row.col(|ui| text(ui, &m.brand(), dim));
    row.col(|ui| text(ui, &specs::inches(m).unwrap_or_else(|| "—".into()), dim));
    row.col(|ui| text(ui, &format!("{} × {}", m.mode.width, m.mode.height), normal));
    row.col(|ui| text(ui, &format_hz(m.mode.refresh_mhz), normal));
    row.col(|ui| {
        text(
            ui,
            &m.scale_pct.map_or_else(|| "—".into(), |s| format!("{s}%")),
            normal,
        )
    });
    row.col(|ui| text(ui, &specs::orientation_label(i18n, m.rotation), normal));
    let hdr = if !m.color.hdr_supported {
        "—".to_owned()
    } else if m.color.hdr_enabled {
        i18n.t("on")
    } else {
        i18n.t("off")
    };
    row.col(|ui| text(ui, &hdr, normal));
    let bits = m
        .color
        .link_bpc
        .or_else(|| m.edid.as_ref().and_then(|e| e.bit_depth));
    row.col(|ui| {
        text(
            ui,
            &bits.map_or_else(|| "—".into(), |b| format!("{b}-bit")),
            normal,
        )
    });
    // DDC/CI arrives in M4.
    row.col(|ui| text(ui, "—", dim));
    row.col(|ui| text(ui, "—", dim));
    row.col(|ui| text(ui, &specs::output_label(i18n, m.output), dim));
    row.col(|ui| {
        text(
            ui,
            &m.adapter_name
                .as_deref()
                .map(specs::short_adapter)
                .unwrap_or_else(|| "—".into()),
            dim,
        )
    });
}

/// The monitor's live thumbnail (1 fps), or an empty box in its shape.
fn thumbnail(ui: &mut Ui, app: &SeraphimApp, m: &Monitor) {
    let (cell, _) = ui.allocate_exact_size(vec2(86.0, ROW_H), Sense::hover());
    let max = vec2(68.0, 40.0);
    let aspect = m.mode.width.max(1) as f32 / m.mode.height.max(1) as f32;
    let size = if aspect >= max.x / max.y {
        vec2(max.x, max.x / aspect)
    } else {
        vec2(max.y * aspect, max.y)
    };
    let r = Rect::from_center_size(cell.center(), size);
    ui.painter()
        .rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x26, 0x26, 0x2a));
    if let Some(tex) = app
        .previews
        .texture(&m.gdi_name)
        .filter(|_| app.settings.ui.preview)
    {
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter().image(tex.id(), r, uv, Color32::WHITE);
    }
    ui.painter().rect_stroke(
        r,
        CornerRadius::ZERO,
        Stroke::new(1.0, theme::LINE2),
        StrokeKind::Inside,
    );
}
