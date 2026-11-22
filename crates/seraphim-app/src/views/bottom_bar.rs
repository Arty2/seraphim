//! The bottom bar (mockup `.ab`): Identify · profile · Save · + on the left, status in
//! the middle, History · Discard · Staged · Apply on the right.

use egui::{Align, Frame, Layout, Margin, Panel, Ui};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, divider, menu_item, popup_frame};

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
                profile_controls(ui, app, narrow, out);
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

/// Profile button (dropdown of profiles + Manage Profiles…), Save, and + (Save As).
/// With no saved profiles: a greyed "Profile" placeholder and Save, no + and no arrow;
/// the arrow only appears with more than one profile.
fn profile_controls(ui: &mut Ui, app: &SeraphimApp, narrow: bool, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let active = app.active_profile();
    let label = active.map_or_else(|| t("profile-placeholder"), |p| p.name.clone());
    let tip = t("profile-tip");
    let mut btn = Btn::new(Icon::Template, &label)
        .min_width(if narrow { 170.0 } else { 220.0 })
        .tip(&tip)
        .enabled(!app.profiles.is_empty());
    if active.is_none() {
        btn = btn.muted_label();
    }
    if app.profiles.len() > 1 {
        btn = btn.chevron();
    }
    let resp = btn.show(ui);
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .align(egui::RectAlign::TOP_START)
        .gap(4.0)
        .show(|ui| {
            ui.set_min_width(240.0);
            for p in &app.profiles {
                let on = active.is_some_and(|a| a.name == p.name);
                if menu_item(ui, &p.name, on).clicked() {
                    out.push(Command::SelectProfile(p.name.clone()));
                    ui.close();
                }
            }
            let (r, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 9.0), egui::Sense::hover());
            ui.painter().hline(
                r.x_range(),
                r.center().y,
                egui::Stroke::new(1.0, theme::LINE),
            );
            if menu_item(ui, &t("manage-profiles"), false).clicked() {
                out.push(Command::OpenProfiles(true));
                ui.close();
            }
        });

    if Btn::new(Icon::Save, &t("save"))
        .tip(&t("save-tip"))
        .icon_only(narrow)
        .enabled(!app.monitors().is_empty())
        .show(ui)
        .clicked()
    {
        out.push(Command::SaveProfile);
    }
    if !app.profiles.is_empty()
        && Btn::icon(Icon::Add)
            .tip(&t("save-as-tip"))
            .enabled(!app.monitors().is_empty())
            .show(ui)
            .clicked()
    {
        out.push(Command::OpenSaveAs(true));
    }
}

/// Muted status: how the current setup relates to the active profile.
fn status(ui: &mut Ui, app: &SeraphimApp) {
    use seraphim_core::profiles::{match_monitors, matches_current};
    let by = app.settings.profiles.match_by;
    let monitors = app.monitors();
    let (icon, text) = match app.active_profile() {
        None if app.profiles.is_empty() => (Icon::Checkmark, app.i18n.t("status-no-profiles")),
        None => (
            Icon::Information,
            app.i18n
                .t_args("status-displays", &[("count", monitors.len().into())]),
        ),
        Some(p) => {
            let missing = match_monitors(p, monitors, by).missing.len();
            if matches_current(p, monitors, by) {
                (Icon::Checkmark, app.i18n.t("status-matches-profile"))
            } else if missing > 0 {
                (
                    Icon::Information,
                    app.i18n.t_args(
                        "status-profile-missing",
                        &[("count", missing.into()), ("name", p.name.clone().into())],
                    ),
                )
            } else {
                (
                    Icon::Information,
                    app.i18n.t_args(
                        "status-differs-from-profile",
                        &[("name", p.name.clone().into())],
                    ),
                )
            }
        }
    };
    let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SMALL), egui::Sense::hover());
    icon.paint(ui, r, theme::TEXT3);
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(theme::body())
                .color(theme::TEXT3),
        )
        .truncate(),
    );
}
