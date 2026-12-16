//! Which anticipated monitor a new one is, when more than one of the current setup's fits
//! it (docs/proposals/anticipated-monitors.md). One that fits alone is matched without
//! asking.

use egui::{Color32, CornerRadius, Frame, Id, Margin, Modal, RichText, Stroke, Ui};
use seraphim_core::model::MonitorKey;

use crate::app::{Command, SeraphimApp};
use crate::theme;
use crate::widgets::Btn;

/// Width of the question's box, in points.
const WIDTH: f32 = 360.0;

/// Shows the question while `app.planned_choice` is set.
pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let Some((real, fits)) = &app.planned_choice else {
        return;
    };
    let ctx = ui.ctx().clone();
    let t = |id: &str| app.i18n.t(id);
    let monitor = app
        .monitors()
        .iter()
        .find(|m| &m.key == real)
        .map_or_else(|| real.id(), crate::specs::title);
    let names: Vec<(&MonitorKey, String)> = fits
        .iter()
        .map(|k| {
            let name = app
                .active_profile()
                .into_iter()
                .flat_map(|p| p.displays.iter())
                .chain(app.staging.planned())
                .find(|d| &d.key == k)
                .map_or_else(|| k.id(), |d| d.name.clone());
            (k, name)
        })
        .collect();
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
                RichText::new(app.i18n.t_args(
                    "planned-choice-title",
                    &[("monitor", monitor.clone().into())],
                ))
                .font(egui::FontId::new(14.5, theme::semibold())),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(t("planned-choice-body")).color(theme::TEXT2));
            ui.add_space(12.0);
            for (k, name) in &names {
                if Btn::text(name).min_width(WIDTH).show(ui).clicked() {
                    out.push(Command::MatchPlanned((*k).clone(), real.clone()));
                }
                ui.add_space(4.0);
            }
            ui.add_space(8.0);
            let b = crate::widgets::dialog_buttons(ui, vec![Btn::text(&t("planned-choice-none"))]);
            if b[0].clicked() {
                out.push(Command::ClosePlannedChoice);
            }
        });
    if modal.should_close() {
        out.push(Command::ClosePlannedChoice);
    }
}
