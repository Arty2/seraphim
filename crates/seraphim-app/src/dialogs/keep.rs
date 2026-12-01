//! "Keep these display settings?" after Apply (PLAN.md §6): Keep, or Revert, which also
//! happens when the countdown runs out. Only built with the `apply` feature.

use egui::{Align, Color32, CornerRadius, Frame, Id, Layout, Margin, Modal, RichText, Stroke, Ui};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let Some(p) = &app.pending else {
        return;
    };
    let ctx = ui.ctx().clone();
    let left = p
        .deadline
        .saturating_duration_since(std::time::Instant::now())
        .as_secs_f32()
        .ceil() as u32;
    let t = |id: &str| app.i18n.t(id);
    Modal::new(Id::unique("keep_modal"))
        .backdrop_color(Color32::from_black_alpha(140))
        .frame(
            Frame::new()
                .fill(Color32::from_rgb(0x20, 0x20, 0x20))
                .stroke(Stroke::new(1.0, theme::LINE2))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18)),
        )
        .show(&ctx, |ui| {
            ui.set_width(380.0);
            ui.label(
                RichText::new(t("keep-title")).font(egui::FontId::new(14.5, theme::semibold())),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    app.i18n
                        .t_args("keep-body", &[("seconds", left.to_string().into())]),
                )
                .font(theme::body())
                .color(theme::TEXT2),
            );
            ui.add_space(14.0);
            // Revert first, and the default (Enter); Keep Changes to its right.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Btn::new(Icon::Checkmark, &t("keep")).show(ui).clicked() {
                    out.push(Command::KeepApplied);
                }
                if Btn::new(Icon::Undo, &t("revert"))
                    .kind(Kind::Primary)
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::RevertApplied);
                }
            });
        });
    // Esc or Enter reverts, like Windows' own dialog.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)) {
        out.push(Command::RevertApplied);
    }
}
