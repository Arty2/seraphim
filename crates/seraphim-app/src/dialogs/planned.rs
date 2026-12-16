//! Match Displays: which anticipated monitor a new one is, when more than one of the
//! current setup's fits it (docs/proposals/anticipated-monitors.md). One that fits alone
//! is matched without asking.

use egui::{Color32, CornerRadius, Frame, Id, Margin, Modal, RichText, Sense, Stroke, Ui, vec2};
use seraphim_core::model::{Monitor, MonitorKey};
use seraphim_core::profiles::ProfileDisplay;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

/// Width of the dialog's content, in points.
const WIDTH: f32 = 380.0;
/// A row's padding round its checkbox and two lines.
const ROW_PAD: f32 = 10.0;
/// From the checkbox to the row's text.
const CHECK_GAP: f32 = 12.0;

/// Shows Match Displays while `app.planned_choice` is set.
pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let Some((real, fits)) = &app.planned_choice else {
        return;
    };
    let ctx = ui.ctx().clone();
    let t = |id: &str| app.i18n.t(id);
    let monitor = app.monitors().iter().find(|m| &m.key == real);
    let rows: Vec<(&MonitorKey, String, String)> = fits
        .iter()
        .map(|k| {
            let title = app.disconnected_title(k).unwrap_or_else(|| k.id());
            let details = app
                .active_profile()
                .into_iter()
                .flat_map(|p| p.displays.iter())
                .chain(app.staging.planned())
                .find(|d| &d.key == k)
                .map(|d| planned_details(d, &title))
                .unwrap_or_default();
            (k, title, details)
        })
        .collect();
    // One checked at a time; the best fit (the first) to start with.
    let pick_id = Id::unique(("planned_choice_pick", real));
    let mut pick: usize = ctx
        .data(|d| d.get_temp(pick_id))
        .unwrap_or(0usize)
        .min(rows.len().saturating_sub(1));
    let modal = Modal::new(Id::unique("planned_choice_modal"))
        .backdrop_color(Color32::from_black_alpha(140))
        .frame(
            Frame::new()
                .fill(Color32::from_rgb(0x20, 0x20, 0x20))
                .stroke(Stroke::new(1.0, theme::LINE2))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18)),
        )
        .show(&ctx, |ui| {
            ui.set_width(WIDTH);
            ui.label(
                RichText::new(t("planned-choice-title"))
                    .font(egui::FontId::new(14.5, theme::semibold())),
            );
            ui.add_space(12.0);
            // The screen that connected.
            Frame::new()
                .fill(theme::BG2)
                .stroke(Stroke::new(1.0, theme::LINE))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(ROW_PAD as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        Icon::Screen.paint(ui, r, theme::TEXT);
                        ui.add_space(CHECK_GAP - ui.spacing().item_spacing.x);
                        ui.vertical(|ui| {
                            let (title, details) = monitor.map_or_else(
                                || (real.id(), String::new()),
                                |m| (crate::specs::title(m), connected_details(m)),
                            );
                            ui.label(RichText::new(title).strong().color(theme::TEXT));
                            ui.label(RichText::new(details).small().color(theme::TEXT2));
                        });
                    });
                });
            ui.add_space(14.0);
            crate::widgets::caps_heading(ui, &t("planned-choice-label"));
            ui.add_space(6.0);
            for (i, (_, title, details)) in rows.iter().enumerate() {
                if choice_row(ui, i == pick, title, details) {
                    pick = i;
                }
            }
            ui.add_space(14.0);
            let b = crate::widgets::dialog_buttons(
                ui,
                vec![
                    Btn::text(&t("ok")).kind(Kind::Primary).min_width(80.0),
                    Btn::text(&t("cancel")),
                ],
            );
            if b[0].clicked()
                && let Some((k, _, _)) = rows.get(pick)
            {
                out.push(Command::MatchPlanned((*k).clone(), real.clone()));
            }
            if b[1].clicked() {
                out.push(Command::ClosePlannedChoice);
            }
        });
    ctx.data_mut(|d| d.insert_temp(pick_id, pick));
    if modal.should_close() {
        out.push(Command::ClosePlannedChoice);
    }
}

/// One anticipated monitor: a checkbox, its title, what's known of it. Whether it was
/// clicked.
fn choice_row(ui: &mut Ui, checked: bool, title: &str, details: &str) -> bool {
    let font = theme::body();
    let small = theme::small();
    let (font_h, small_h) = ui.fonts_mut(|x| (x.row_height(&font), x.row_height(&small)));
    let h = ROW_PAD * 2.0 + font_h + 2.0 + small_h;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if checked {
        p.rect(
            r,
            CornerRadius::same(6),
            theme::accent().gamma_multiply(0.07),
            Stroke::new(1.0, theme::accent().gamma_multiply(0.35)),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        p.rect_filled(r, CornerRadius::same(6), theme::BG2);
    }
    let check = egui::Rect::from_min_size(r.min + vec2(ROW_PAD, ROW_PAD + 1.0), vec2(16.0, 16.0));
    let (icon, color) = if checked {
        (Icon::CheckboxChecked, theme::accent())
    } else {
        (Icon::Checkbox, theme::TEXT2)
    };
    icon.paint(ui, check, color);
    let left = check.right() + CHECK_GAP;
    let width = r.right() - ROW_PAD - left;
    let tg = crate::widgets::truncated(ui, title, font.clone(), theme::TEXT, width);
    let top = r.top() + ROW_PAD;
    ui.painter().galley(egui::pos2(left, top), tg, theme::TEXT);
    let dg = crate::widgets::truncated(ui, details, small, theme::TEXT2, width);
    ui.painter()
        .galley(egui::pos2(left, top + font_h + 2.0), dg, theme::TEXT2);
    resp.clicked()
}

/// What's known of an anticipated monitor beside its `title`: its saved name (when the
/// title is a nickname), its make, its diagonal, its resolution.
fn planned_details(d: &ProfileDisplay, title: &str) -> String {
    let mut parts = Vec::new();
    if d.name != title {
        parts.push(d.name.clone());
    }
    parts.extend(seraphim_core::vendors::short_name(&d.key.pnp_id).map(str::to_owned));
    parts.extend(d.size_mm.map(|(w, h)| {
        crate::specs::inches_text(seraphim_core::layout::measured(
            w.hypot(h),
            seraphim_core::settings::MeasureUnits::Inches,
        ))
    }));
    parts.push(format!("{} × {}", d.mode.width, d.mode.height));
    parts.join(" · ")
}

/// The connected monitor's brand and model, diagonal and resolution.
fn connected_details(m: &Monitor) -> String {
    let mut parts = vec![format!("{} {}", m.brand(), m.model()).trim().to_owned()];
    parts.extend(crate::specs::inches(m));
    parts.push(format!("{} × {}", m.mode.width, m.mode.height));
    parts.retain(|p| !p.is_empty());
    parts.join(" · ")
}
