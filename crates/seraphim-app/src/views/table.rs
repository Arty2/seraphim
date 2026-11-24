//! The Tabular view (mockups 03, 13e, 13h): one row per monitor, one column per spec,
//! with the Audio bar above the bottom bar. Rows show the staged setup; resolution,
//! refresh, orientation, HDR, mirror and primary cells stage edits. Thumbnails are live at
//! 1 fps; brightness and
//! contrast fill in with DDC/CI in M4; the blackout column arrives with blackout in M6.

use egui::{
    Align, Align2, CentralPanel, Color32, CornerRadius, Frame, Layout, Rect, Sense, Stroke,
    StrokeKind, Ui, vec2,
};
use egui_extras::{Column, TableBuilder, TableRow};
use seraphim_core::model::{Monitor, format_hz};

use crate::app::{Command, Displays, SeraphimApp};
use crate::icons::Icon;
use crate::{specs, theme, views};

/// Row and header heights: compact rows, room for a thumbnail and a dropdown.
const ROW_H: f32 = 44.0;
const HEADER_H: f32 = 34.0;
/// The thumbnail column, and the largest thumbnail in it.
const THUMB_COL: f32 = 72.0;
const THUMB_MAX: egui::Vec2 = egui::vec2(52.0, 30.0);
const SELECTED_ROW: Color32 = Color32::from_rgb(0x22, 0x28, 0x31);

/// A column header: text, an icon, or the copy-all button.
enum Head {
    Text(String),
    Icon(Icon, String),
    /// The last column's title, with the copy-all button at its right end.
    TextAndCopyAll(String),
    Blank,
}

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let audio = app
        .audio_state
        .as_ref()
        .filter(|s| s.default_output().is_some());
    if let Some(state) = audio {
        views::audio::bar(ui, app, state, out);
    }
    CentralPanel::no_frame()
        .frame(Frame::new().fill(theme::BG))
        .show(ui, |ui| {
            // Without an audio bar (no sound output), the usage readout sits bottom left.
            let usage_at = audio
                .is_none()
                .then(|| ui.max_rect().left_bottom() + egui::vec2(12.0, -10.0));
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
            if let Some(at) = usage_at {
                views::usage::readout(ui, app, at, Align2::LEFT_BOTTOM);
            }
        });
}

fn table(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| Head::Text(app.i18n.t(id));
    let monitors = app.monitors();
    // Rows show the staged setup; edits stage more.
    let staged = app.staging.overlay(monitors);
    let time = ui.input(|i| i.time);
    ui.style_mut().visuals.selection.bg_fill = SELECTED_ROW;
    ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x24, 0x24, 0x24);
    ui.spacing_mut().item_spacing.x = 0.0;
    // Each row's edit fields, built once per frame for both the widths and the cells.
    let fields: Vec<Option<views::edit::Fields>> = monitors
        .iter()
        .zip(&staged)
        .map(|(n, m)| {
            app.staging
                .target(&m.key)
                .map(|t| views::edit::fields(app, n, t))
        })
        .collect();
    let widths = column_widths(ui, app, &staged, &fields);

    let headers = [
        // Blackout first, then the audience marks (a people icon), then the previews
        // column (the toolbar's Preview icon).
        Head::Blank,
        Head::Icon(Icon::Events, app.i18n.t("col-audience")),
        Head::Icon(Icon::Image, app.i18n.t("preview")),
        Head::Text(app.i18n.t("col-id")),
        Head::Blank,
        t("col-name"),
        t("col-mirror"),
        t("col-model"),
        t("col-brand"),
        t("col-size"),
        t("col-resolution"),
        t("col-refresh"),
        t("col-scale"),
        t("col-orientation"),
        t("col-hdr"),
        t("col-bit-depth"),
        Head::Icon(Icon::Light, app.i18n.t("col-brightness")),
        Head::Icon(Icon::Contrast, app.i18n.t("col-contrast")),
        t("col-port"),
        t("col-graphics-card"),
        Head::TextAndCopyAll(app.i18n.t("col-sound")),
    ];
    let mut builder = TableBuilder::new(ui)
        .striped(false)
        .sense(Sense::click())
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::exact(34.0))
        .column(Column::exact(34.0))
        .column(Column::exact(THUMB_COL))
        .column(Column::exact(32.0))
        .column(Column::exact(30.0));
    for _ in 5..headers.len() - 1 {
        builder = builder.column(Column::auto().at_least(36.0).clip(true));
    }
    builder = builder.column(Column::remainder().at_least(56.0));

    builder
        .header(HEADER_H, |mut row| {
            for h in &headers {
                row.col(|ui| header_cell(ui, app, h, out));
            }
        })
        .body(|body| {
            body.rows(ROW_H, monitors.len(), |mut row| {
                let now = &monitors[row.index()];
                let m = &staged[row.index()];
                row.set_selected(app.selected.as_ref() == Some(&m.key));
                let f = fields[row.index()].as_ref();
                let edit = RowEdit {
                    fields: f,
                    widths: &widths,
                };
                cells(&mut row, app, now, m, edit, time, out);
                if row.response().clicked() {
                    out.push(Command::Select(m.key.clone()));
                }
            });
        });
}

fn header_cell(ui: &mut Ui, app: &SeraphimApp, h: &Head, out: &mut Vec<Command>) {
    ui.add_space(7.0);
    match h {
        Head::Text(s) => {
            ui.label(
                egui::RichText::new(s)
                    .font(egui::FontId::proportional(12.5))
                    .color(theme::TEXT3),
            );
        }
        Head::Icon(icon, tip) => {
            let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            icon.paint(ui, r, theme::TEXT3);
            resp.on_hover_text(tip);
        }
        Head::TextAndCopyAll(text) => {
            ui.label(
                egui::RichText::new(text)
                    .font(egui::FontId::proportional(12.5))
                    .color(theme::TEXT3),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                copy_all(ui, app, out);
            });
        }
        Head::Blank => {}
    }
    ui.add_space(7.0);
}

/// Copies every monitor's specs (Text or Markdown).
fn copy_all(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let color = if resp.hovered() {
        theme::TEXT
    } else {
        theme::TEXT3
    };
    Icon::Copy.paint(
        ui,
        Rect::from_center_size(r.center(), vec2(16.0, 16.0)),
        color,
    );
    let resp = resp.on_hover_text(app.i18n.t("copy-all-tip"));
    if let Some(markdown) = crate::widgets::copy_format_menu(
        &resp,
        &app.i18n.t("copy-as-text"),
        &app.i18n.t("copy-as-markdown"),
    ) {
        out.push(Command::CopyText(all_specs(app, markdown)));
    }
}

/// Every monitor's specs, for the copy-all button.
fn all_specs(app: &SeraphimApp, markdown: bool) -> String {
    app.monitors()
        .iter()
        .map(|m| specs::export(&app.i18n, m, markdown))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// One width per editable column: its widest label in any row (plus the chevron), so
/// the chevrons line up down the column.
struct Widths {
    resolution: f32,
    scale: f32,
    refresh: f32,
    rotation: f32,
    hdr: f32,
    mirror: f32,
}

fn column_widths(
    ui: &Ui,
    app: &SeraphimApp,
    staged: &[Monitor],
    fields: &[Option<views::edit::Fields>],
) -> Widths {
    let w = |text: &str, strong: bool| {
        let family = if strong {
            theme::semibold()
        } else {
            egui::FontFamily::Proportional
        };
        ui.painter()
            .layout_no_wrap(
                text.to_owned(),
                egui::FontId::new(12.5, family),
                theme::TEXT,
            )
            .size()
            .x
            + 30.0
    };
    let mut out = Widths {
        resolution: 0.0,
        scale: 0.0,
        refresh: 0.0,
        rotation: 0.0,
        hdr: 0.0,
        mirror: 0.0,
    };
    for (m, f) in staged.iter().zip(fields) {
        let Some(f) = f else {
            continue;
        };
        let native = m.is_native(m.rotation, m.mode.width, m.mode.height);
        out.resolution = out
            .resolution
            .max(w(&format!("{} × {}", m.mode.width, m.mode.height), native));
        out.refresh = out.refresh.max(w(f.refresh.label(), false));
        for p in &m.scale_options {
            out.scale = out.scale.max(w(&format!("{p}%"), false));
        }
        out.rotation = out.rotation.max(w(f.rotation.label(), false));
        out.hdr = out
            .hdr
            .max(w(&app.i18n.t("on"), false))
            .max(w(&app.i18n.t("off"), false));
        let mirror = m
            .mirror_of
            .map_or_else(|| "—".to_owned(), |n| n.to_string());
        out.mirror = out.mirror.max(w(&mirror, false));
    }
    out
}

/// A row's edit fields (when it's staged) and the editable columns' widths.
struct RowEdit<'a> {
    fields: Option<&'a views::edit::Fields>,
    widths: &'a Widths,
}

/// `now` is the monitor as connected; `m` as staged.
fn cells(
    row: &mut TableRow<'_, '_>,
    app: &SeraphimApp,
    now: &Monitor,
    m: &Monitor,
    edit: RowEdit<'_>,
    time: f64,
    out: &mut Vec<Command>,
) {
    let RowEdit { fields, widths } = edit;
    use crate::widgets::cell_dropdown;
    let target = app.staging.target(&m.key);
    let fields = fields.filter(|_| target.is_some());
    let i18n = &app.i18n;
    let selected = app.selected.as_ref() == Some(&m.key);
    let dash = "—";
    let cell_text = |ui: &mut Ui, s: &str, color: Color32, strong: bool| {
        // Nothing reported: the dash is always the dim grey.
        let color = if s == dash { theme::TEXT3 } else { color };
        let family = if strong {
            theme::semibold()
        } else {
            egui::FontFamily::Proportional
        };
        ui.add_space(7.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(s)
                    .font(egui::FontId::new(12.5, family))
                    .color(color),
            )
            .truncate(),
        );
        ui.add_space(7.0);
    };
    let text = |ui: &mut Ui, s: &str, color: Color32| cell_text(ui, s, color, false);
    let dim = theme::TEXT3;
    let normal = theme::TEXT;

    // Blackout eye (PLAN.md "Blackout in the Tabular view"), first.
    row.col(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(34.0, ui.available_height()), Sense::hover());
        let eye = Rect::from_center_size(r.center(), vec2(26.0, 26.0));
        crate::widgets::blackout_eye(
            ui,
            app,
            &m.gdi_name,
            eye,
            egui::Id::unique(("table_eye", &m.key)),
            out,
        );
    });
    // The audience mark: red when the audience sees this screen; click to change.
    row.col(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(34.0, ui.available_height()), Sense::click());
        let on = app.is_audience(&m.key);
        let color = if on {
            theme::DANGER
        } else if resp.hovered() {
            theme::TEXT2
        } else {
            theme::LINE2
        };
        Icon::Events.paint(
            ui,
            Rect::from_center_size(r.center(), vec2(16.0, 16.0)),
            color,
        );
        let tip = if on {
            app.i18n.t("audience-on-tip")
        } else {
            app.i18n.t("audience-tip")
        };
        if resp
            .on_hover_text(tip)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            out.push(Command::ToggleAudience(m.key.clone()));
        }
    });
    row.col(|ui| thumbnail(ui, app, m));
    row.col(|ui| {
        text(
            ui,
            &m.number.to_string(),
            if selected { theme::ACCENT } else { normal },
        )
    });
    row.col(|ui| {
        // ☐ stages "make primary" (not on a mirroring monitor).
        let can_stage = !m.primary && m.mirror_of.is_none();
        let sense = if can_stage {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (r, resp) = ui.allocate_exact_size(vec2(30.0, ui.available_height()), sense);
        let ir = Rect::from_center_size(r.center(), egui::Vec2::splat(theme::ICON_SMALL));
        let changed = m.primary != now.primary;
        if m.primary {
            let c = if changed { theme::ACCENT } else { normal };
            Icon::StarFilled.paint(ui, ir, c);
            resp.on_hover_text(i18n.t("primary-tip"));
        } else {
            Icon::Checkbox.paint(
                ui,
                ir,
                if resp.hovered() && can_stage {
                    normal
                } else {
                    dim
                },
            );
            if can_stage && resp.on_hover_text(i18n.t("make-primary-tip")).clicked() {
                out.push(Command::StagePrimary(m.key.clone()));
            }
        }
    });
    // Name: nickname (M5b), else model.
    row.col(|ui| text(ui, &specs::title(m), normal));
    let mirror_text = m.mirror_of.map_or_else(|| dash.into(), |n| n.to_string());
    row.col(|ui| match (&fields, target) {
        (Some(f), Some(_)) => {
            ui.add_space(2.0);
            if let Some(pick) = cell_dropdown(
                ui,
                &mirror_text,
                f.mirror.value,
                &f.mirror.options,
                f.mirror.changed,
                widths.mirror,
                false,
            ) {
                out.push(views::edit::stage_mirror(f, now, pick));
            }
        }
        _ => text(
            ui,
            &mirror_text,
            if m.mirror_of.is_some() {
                theme::ACCENT
            } else {
                dim
            },
        ),
    });
    row.col(|ui| {
        ui.add_space(7.0);
        let g = ui
            .painter()
            .layout_no_wrap(m.model(), egui::FontId::proportional(12.5), dim);
        let (tr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        let baseline = tr.top() + crate::widgets::baseline(&g);
        ui.painter().galley(tr.min, g, dim);
        ui.add_space(4.0);
        // The icon's glyph rests on the model's baseline.
        let (slot, _) = ui.allocate_exact_size(egui::Vec2::splat(14.0), Sense::hover());
        let r = Icon::on_baseline(egui::pos2(slot.left(), baseline), 12.0);
        // The click target is the drawn icon (a little larger), not the row slot.
        let resp = ui.interact(
            r.expand(2.0),
            egui::Id::unique(("table_spec_search", &m.key)),
            Sense::click(),
        );
        Icon::Launch.paint(ui, r, if resp.hovered() { normal } else { dim });
        if resp.on_hover_text(i18n.t("spec-search-tip")).clicked() {
            out.push(Command::Open(m.spec_search_url()));
        }
        ui.add_space(7.0);
    });
    row.col(|ui| text(ui, &m.brand(), dim));
    row.col(|ui| text(ui, &specs::inches(m).unwrap_or_else(|| dash.into()), dim));
    let res_text = format!("{} × {}", m.mode.width, m.mode.height);
    // The panel's native resolution in semibold.
    let native = m.is_native(m.rotation, m.mode.width, m.mode.height);
    row.col(|ui| match (&fields, target) {
        (Some(f), Some(t)) => {
            ui.add_space(2.0);
            if let Some(r) = cell_dropdown(
                ui,
                &res_text,
                f.resolution.value,
                &f.resolution.options,
                f.resolution.changed,
                widths.resolution,
                native,
            ) {
                out.push(views::edit::stage_resolution(now, t, r));
            }
        }
        _ => cell_text(ui, &res_text, normal, native),
    });
    row.col(|ui| match (&fields, target) {
        (Some(f), Some(t)) => {
            ui.add_space(2.0);
            if let Some(r) = cell_dropdown(
                ui,
                f.refresh.label(),
                f.refresh.value,
                &f.refresh.options,
                f.refresh.changed,
                widths.refresh,
                false,
            ) {
                out.push(views::edit::stage_refresh(now, t, r));
            }
        }
        _ => text(ui, &format_hz(m.mode.refresh_mhz), normal),
    });
    // Scale: the steps Windows offers this display, staged like the other cells.
    let scale_text = m.scale_pct.map_or_else(|| dash.into(), |s| format!("{s}%"));
    let choices = app.staging.scale_choices(&m.key);
    row.col(|ui| match (target, m.scale_pct) {
        (Some(_), Some(current)) if !choices.is_empty() => {
            ui.add_space(2.0);
            let options: Vec<(u16, String)> =
                choices.iter().map(|&p| (p, format!("{p}%"))).collect();
            if let Some(p) = cell_dropdown(
                ui,
                &scale_text,
                current,
                &options,
                m.scale_pct != now.scale_pct,
                widths.scale,
                false,
            ) {
                out.push(Command::StageScale(m.key.clone(), p));
            }
        }
        _ => text(ui, &scale_text, normal),
    });
    row.col(|ui| match &fields {
        Some(f) => {
            ui.add_space(2.0);
            if let Some(r) = cell_dropdown(
                ui,
                f.rotation.label(),
                f.rotation.value,
                &f.rotation.options,
                f.rotation.changed,
                widths.rotation,
                false,
            ) {
                out.push(Command::StageRotation(m.key.clone(), r));
            }
        }
        None => text(ui, &specs::orientation_label(i18n, m.rotation), normal),
    });
    let hdr = if !m.color.hdr_supported {
        dash.to_owned()
    } else if m.color.hdr_enabled {
        i18n.t("on")
    } else {
        i18n.t("off")
    };
    row.col(|ui| match target.and_then(|t| t.hdr) {
        Some(on) => {
            ui.add_space(2.0);
            let opts = [(true, i18n.t("on")), (false, i18n.t("off"))];
            if let Some(v) = cell_dropdown(
                ui,
                &hdr,
                on,
                &opts,
                on != now.color.hdr_enabled,
                widths.hdr,
                false,
            ) {
                out.push(Command::StageHdr(m.key.clone(), v));
            }
        }
        None => text(ui, &hdr, normal),
    });
    let bits = m
        .color
        .link_bpc
        .or_else(|| m.edid.as_ref().and_then(|e| e.bit_depth));
    row.col(|ui| {
        text(
            ui,
            &bits.map_or_else(
                || dash.into(),
                |b| i18n.t_args("bits-value", &[("n", b.into())]),
            ),
            normal,
        )
    });
    // DDC/CI brightness and contrast (read-only until M4).
    let ddc = app.ddc_of(now);
    for v in [ddc.and_then(|d| d.brightness), ddc.and_then(|d| d.contrast)] {
        row.col(|ui| match v {
            Some(v) => text(ui, &v.percent().to_string(), normal),
            None => text(ui, dash, dim),
        });
    }
    row.col(|ui| text(ui, &specs::output_label(i18n, m.output), dim));
    row.col(|ui| {
        text(
            ui,
            &m.adapter_name
                .as_deref()
                .map(specs::short_adapter)
                .unwrap_or_else(|| dash.into()),
            dim,
        )
    });
    row.col(|ui| {
        if let Some(state) = &app.audio_state {
            views::audio::sound_cell(ui, app, state, m, time);
        }
    });
}

/// The monitor's live thumbnail (1 fps), or an empty box in its shape.
fn thumbnail(ui: &mut Ui, app: &SeraphimApp, m: &Monitor) {
    let (cell, _) = ui.allocate_exact_size(vec2(THUMB_COL, ui.available_height()), Sense::hover());
    let max = THUMB_MAX;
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
    // The ring maps the pointer on the monitor as it is now; a staged rotation or
    // resolution reshapes the thumbnail, so then there's no ring here (a move doesn't).
    if let Some(now) = app.monitors().iter().find(|c| {
        c.key == m.key && c.rect.w == m.rect.w && c.rect.h == m.rect.h && c.rotation == m.rotation
    }) {
        super::find_mouse::paint(ui, app, now, r);
    }
    ui.painter().rect_stroke(
        r,
        CornerRadius::ZERO,
        Stroke::new(1.0, theme::LINE2),
        StrokeKind::Inside,
    );
}
