//! "Keep these display settings?" after Apply (PLAN.md §6): Keep, or Revert, which also
//! happens when the countdown runs out. Only built with the `apply` feature.

use egui::{Color32, CornerRadius, Frame, Id, Margin, Modal, RichText, Stroke, Ui};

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
            // As Windows' own: Keep Changes, then Revert, the default (Enter).
            let b = crate::widgets::dialog_buttons(
                ui,
                vec![
                    Btn::new(Icon::Checkmark, &t("keep")),
                    Btn::new(Icon::Undo, &t("revert")).kind(Kind::Primary),
                ],
            );
            if b[0].clicked() {
                out.push(Command::KeepApplied);
            }
            if b[1].clicked() {
                out.push(Command::RevertApplied);
            }
        });
    // Esc or Enter reverts, like Windows' own dialog: a new press, not the Ctrl+Enter that
    // applied still held.
    let none = egui::Modifiers::NONE;
    if ctx.input_mut(|i| {
        let (escape, enter) = (
            crate::app::press_once(i, none, egui::Key::Escape),
            crate::app::press_once(i, none, egui::Key::Enter),
        );
        escape || enter
    }) {
        out.push(Command::RevertApplied);
    }
}
