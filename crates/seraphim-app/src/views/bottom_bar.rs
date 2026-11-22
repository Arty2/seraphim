//! The bottom bar (mockup `.ab`): Identify · profile · Save on the left, status in the
//! middle, History · Discard · Staged · Apply on the right.

use egui::{Align, Frame, Layout, Margin, Panel, Ui};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, divider};

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    Panel::bottom("bottom_bar")
        .exact_size(theme::BOTTOM_BAR_H)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::BG2)
                .inner_margin(Margin::symmetric(12, 0)),
        )
        .show(ui, |ui| {
            let narrow = ui.max_rect().width() < theme::NARROW_W;
            let t = |id: &str| app.i18n.t(id);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let identify = Btn::new(Icon::DataReference, &t("identify"))
                    .tip(&t("identify-tip"))
                    .icon_only(narrow)
                    .enabled(!app.monitors().is_empty())
                    .show(ui);
                if identify.clicked() {
                    out.push(Command::Identify);
                }
                // Profiles and staging arrive in M5 and M3; the controls are here so the
                // layout is final, and stay disabled until then.
                // With no saved profiles: a greyed "Profile" placeholder and Save, with no
                // + and no dropdown arrow.
                Btn::new(Icon::Template, &t("profile-placeholder"))
                    .muted_label()
                    .min_width(if narrow { 170.0 } else { 220.0 })
                    .tip(&t("profile-tip"))
                    .enabled(false)
                    .show(ui);
                Btn::new(Icon::Save, &t("save"))
                    .tip(&t("save-tip"))
                    .icon_only(narrow)
                    .enabled(false)
                    .show(ui);
                divider(ui);
                if !narrow {
                    status(ui, app);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    Btn::new(Icon::Checkmark, &t("apply"))
                        .kind(Kind::Primary)
                        .enabled(false)
                        .show(ui);
                    Btn::new(Icon::ListChecked, &t("staged"))
                        .count(0)
                        .icon_only(narrow)
                        .enabled(false)
                        .show(ui);
                    Btn::new(Icon::RowDelete, &t("discard"))
                        .icon_only(narrow)
                        .enabled(false)
                        .show(ui);
                    Btn::icon(Icon::RecentlyViewed)
                        .tip(&t("history"))
                        .enabled(false)
                        .show(ui);
                });
            });
        });
}

/// Muted status text: profile state and how many displays are connected.
fn status(ui: &mut Ui, app: &SeraphimApp) {
    let count = app.monitors().len();
    let text = format!(
        "{} · {}",
        app.i18n.t("status-no-profiles"),
        app.i18n
            .t_args("status-displays", &[("count", count.into())])
    );
    let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SMALL), egui::Sense::hover());
    Icon::Checkmark.paint(ui, r, theme::TEXT3);
    ui.label(
        egui::RichText::new(text)
            .font(theme::body())
            .color(theme::TEXT3),
    );
}
