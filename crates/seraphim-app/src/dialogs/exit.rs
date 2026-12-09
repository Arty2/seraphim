//! "Save before quitting?" when the setup has unsaved changes against the active profile
//! (or nothing is saved yet): Save, Quit without saving, or Cancel.

use egui::{Color32, CornerRadius, Frame, Id, Margin, Modal, RichText, Stroke, Ui};

use crate::app::{Command, ExitChoice, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

/// Shows the prompt while `app.exit_prompt` is set.
pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let t = |id: &str| app.i18n.t(id);
    let body = match app.unsaved() {
        Some((name, count)) => app.i18n.t_args(
            "exit-body-changes",
            &[("count", count.into()), ("name", name.into())],
        ),
        None => t("exit-body-setup"),
    };
    Modal::new(Id::unique("exit_modal"))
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
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(
                    egui::Vec2::splat(theme::ICON_SMALL),
                    egui::Sense::hover(),
                );
                Icon::WarningAlt.paint(ui, r, theme::WARNING);
                ui.label(
                    RichText::new(t("exit-title")).font(egui::FontId::new(14.5, theme::semibold())),
                );
            });
            ui.add_space(8.0);
            ui.label(RichText::new(body).font(theme::body()).color(theme::TEXT2));
            ui.add_space(14.0);
            let b = crate::widgets::dialog_buttons(
                ui,
                vec![
                    Btn::new(Icon::Save, &t("save")).kind(Kind::Primary),
                    Btn::text(&t("exit-discard")),
                    Btn::text(&t("cancel")),
                ],
            );
            if b[0].clicked() {
                out.push(Command::Exit(ExitChoice::Save));
            }
            if b[1].clicked() {
                out.push(Command::Exit(ExitChoice::Discard));
            }
            if b[2].clicked() {
                out.push(Command::Exit(ExitChoice::Cancel));
            }
        });
    // Esc cancels; Enter saves (the main action).
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        out.push(Command::Exit(ExitChoice::Cancel));
    } else if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        out.push(Command::Exit(ExitChoice::Save));
    }
}
