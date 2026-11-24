//! Second confirmations for changes that would show on an audience screen: a window
//! dropped onto one (Settings → Safety, off by default), and a staged change that would
//! flash or move one (in builds with Apply).

use egui::{Align, Color32, CornerRadius, Frame, Id, Layout, Margin, Modal, RichText, Stroke, Ui};

use crate::app::{Command, Confirm, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

/// Shows the question while `app.confirm` is set.
pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let Some(confirm) = &app.confirm else {
        return;
    };
    let ctx = ui.ctx().clone();
    let t = |id: &str| app.i18n.t(id);
    let (title, body, go) = match confirm {
        Confirm::Send { .. } => (
            t("confirm-send-title"),
            t("confirm-send-body"),
            t("confirm-send"),
        ),
        #[cfg(feature = "apply")]
        Confirm::Apply => (
            t("confirm-apply-title"),
            t("confirm-apply-body"),
            t("apply"),
        ),
    };
    let modal = Modal::new(Id::unique("confirm_modal"))
        .backdrop_color(Color32::from_black_alpha(140))
        .frame(
            Frame::new()
                .fill(Color32::from_rgb(0x20, 0x20, 0x20))
                .stroke(Stroke::new(1.0, theme::LINE2))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18)),
        )
        .show(&ctx, |ui| {
            ui.set_width(360.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(
                    egui::Vec2::splat(theme::ICON_SMALL),
                    egui::Sense::hover(),
                );
                Icon::Events.paint(ui, r, theme::DANGER);
                ui.label(RichText::new(title).font(egui::FontId::new(14.5, theme::semibold())));
            });
            ui.add_space(8.0);
            ui.label(RichText::new(body).color(theme::TEXT2));
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Btn::text(&go).kind(Kind::Danger).show(ui).clicked() {
                    out.push(Command::Confirmed(true));
                }
                if Btn::text(&t("cancel")).show(ui).clicked() {
                    out.push(Command::Confirmed(false));
                }
            });
        });
    if modal.should_close() {
        out.push(Command::Confirmed(false));
    }
}
