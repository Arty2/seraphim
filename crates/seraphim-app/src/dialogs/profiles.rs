//! Manage Profiles (mockup 09) and the "Save Profile As" prompt.
//!
//! Manage Profiles: profiles on the left (mini layout, name, "3 displays · current"),
//! import / export below them; on the right the selected profile's name (rename on Enter),
//! Save (the current setup into it), Duplicate, Delete, whether its monitors are
//! connected, and its displays, each extended (where) or duplicating another. Footer:
//! Save as New Profile · Close · Load Profile.

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, Modal, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, pos2, vec2,
};
use seraphim_core::model::format_hz;
use seraphim_core::profiles::{Profile, match_monitors};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::{Btn, Kind, caps_heading};
use crate::{specs, theme};

const WIDTH: f32 = 820.0;
const MAX_HEIGHT: f32 = 540.0;
const LIST_W: f32 = 240.0;
const DIALOG_FILL: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let sel_id = Id::unique("profiles_selected");
    let mut selected: Option<String> = ctx.data(|d| d.get_temp(sel_id));
    if !selected
        .as_ref()
        .is_some_and(|s| app.profiles.iter().any(|p| &p.name == s))
    {
        selected = app
            .active_profile()
            .or(app.profiles.first())
            .map(|p| p.name.clone());
    }
    let height = MAX_HEIGHT
        .min(ctx.content_rect().height() - 40.0)
        .max(320.0);

    let modal = Modal::new(Id::unique("profiles_modal"))
        .backdrop_color(Color32::from_black_alpha(140))
        .frame(
            Frame::new()
                .fill(DIALOG_FILL)
                .stroke(Stroke::new(1.0, theme::LINE2))
                .corner_radius(CornerRadius::same(10)),
        )
        .show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::hover());
            let header = Rect::from_min_size(rect.min, vec2(WIDTH, 50.0));
            let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 56.0), rect.max);
            let list = Rect::from_min_max(
                pos2(rect.left(), header.bottom()),
                pos2(rect.left() + LIST_W, footer.top()),
            );
            let content = Rect::from_min_max(
                pos2(list.right(), header.bottom()),
                pos2(rect.right(), footer.top()),
            );
            let p = ui.painter();
            p.hline(
                rect.x_range(),
                header.bottom(),
                Stroke::new(1.0, theme::LINE),
            );
            p.hline(rect.x_range(), footer.top(), Stroke::new(1.0, theme::LINE));
            p.rect_filled(list, CornerRadius::ZERO, theme::BG);
            p.vline(list.right(), list.y_range(), Stroke::new(1.0, theme::LINE));

            dialog_header(ui, app, header, out);
            profile_list(ui, app, list, &mut selected, out);
            let profile = selected
                .as_ref()
                .and_then(|s| app.profiles.iter().find(|p| &p.name == s));
            ui.scope_builder(
                UiBuilder::new().max_rect(content.shrink2(vec2(22.0, 14.0))),
                |ui| match profile {
                    Some(p) => details(ui, app, p, out),
                    None => {
                        ui.label(RichText::new(app.i18n.t("no-profiles-yet")).color(theme::TEXT3));
                    }
                },
            );
            footer_row(ui, app, footer, profile, out);
        });
    if modal.should_close() {
        out.push(Command::OpenProfiles(false));
    }
    ctx.data_mut(|d| d.insert_temp(sel_id, selected));
}

fn dialog_header(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let icon = Rect::from_min_size(
        pos2(rect.left() + 18.0, rect.center().y - 9.0),
        vec2(18.0, 18.0),
    );
    Icon::Template.paint(ui, icon, theme::TEXT);
    ui.painter().text(
        pos2(icon.right() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        app.i18n.t("manage-profiles-title"),
        egui::FontId::new(14.5, theme::semibold()),
        theme::TEXT,
    );
    let close = Rect::from_min_size(
        pos2(rect.right() - 42.0, rect.center().y - 17.0),
        vec2(34.0, 34.0),
    );
    if ui
        .scope_builder(UiBuilder::new().max_rect(close), |ui| {
            Btn::icon(Icon::Close)
                .kind(Kind::Quiet)
                .tip(&app.i18n.t("close"))
                .show(ui)
                .clicked()
        })
        .inner
    {
        out.push(Command::OpenProfiles(false));
    }
}

fn profile_list(
    ui: &mut Ui,
    app: &SeraphimApp,
    rect: Rect,
    selected: &mut Option<String>,
    out: &mut Vec<Command>,
) {
    let by = app.settings.profiles.match_by;
    let monitors = app.monitors();
    let bottom = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 50.0), rect.max);
    let rows = Rect::from_min_max(rect.min, pos2(rect.right(), bottom.top()));
    ui.scope_builder(UiBuilder::new().max_rect(rows), |ui| {
        ScrollArea::vertical()
            .id_salt("profile_list")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for p in &app.profiles {
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
                    let on = selected.as_deref() == Some(p.name.as_str());
                    if on {
                        ui.painter().rect_filled(
                            r,
                            CornerRadius::ZERO,
                            Color32::from_rgb(0x2a, 0x2a, 0x2a),
                        );
                        ui.painter().rect_filled(
                            Rect::from_min_size(r.min, vec2(2.0, r.height())),
                            CornerRadius::ZERO,
                            theme::accent(),
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            r,
                            CornerRadius::ZERO,
                            Color32::from_rgb(0x24, 0x24, 0x24),
                        );
                    }
                    ui.painter().hline(
                        r.x_range(),
                        r.bottom() - 0.5,
                        Stroke::new(1.0, Color32::from_rgb(0x26, 0x26, 0x26)),
                    );
                    let thumb = Rect::from_min_size(
                        pos2(r.left() + 12.0, r.center().y - 15.0),
                        vec2(52.0, 30.0),
                    );
                    let matched = match_monitors(p, monitors, by);
                    mini_layout(ui, p, thumb, on, &matched.missing);
                    let left = thumb.right() + 10.0;
                    let w = r.right() - left - 8.0;
                    let name = crate::widgets::truncated(
                        ui,
                        &p.name,
                        egui::FontId::new(13.0, theme::semibold()),
                        theme::TEXT,
                        w,
                    );
                    ui.painter()
                        .galley(pos2(left, r.top() + 10.0), name, theme::TEXT);
                    let missing = matched.missing.len();
                    let desc = description(app, p, missing);
                    // A display missing: the disconnected icon before the line.
                    let mut at = pos2(left, r.top() + 29.0);
                    if missing > 0 {
                        let icon = Rect::from_min_size(at, egui::Vec2::splat(MISSING_ICON));
                        Icon::Unlink.paint(ui, icon, theme::TEXT3);
                        at.x += MISSING_ICON + 4.0;
                    }
                    let d = crate::widgets::truncated(
                        ui,
                        &desc,
                        theme::small(),
                        theme::TEXT3,
                        w - (at.x - left),
                    );
                    ui.painter().galley(at, d, theme::TEXT3);
                    if resp.clicked() {
                        *selected = Some(p.name.clone());
                    }
                }
            });
    });
    ui.painter().hline(
        bottom.x_range(),
        bottom.top(),
        Stroke::new(1.0, theme::LINE),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(bottom.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if Btn::new(Icon::DocumentImport, &app.i18n.t("import"))
                .show(ui)
                .clicked()
            {
                out.push(Command::ImportProfiles);
            }
            if Btn::new(Icon::DocumentExport, &app.i18n.t("export-all"))
                .enabled(!app.profiles.is_empty())
                .show(ui)
                .clicked()
            {
                out.push(Command::ExportProfiles);
            }
            // Save as New Profile takes the same width, below (`footer_row`).
            let w = ui.min_rect().width();
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::unique(IMPORT_ROW_W), w));
        },
    );
}

/// Where Import · Export All leave their width together, for Save as New Profile.
const IMPORT_ROW_W: &str = "profiles_import_row_w";

/// How long the armed Delete waits for its second click.
const DELETE_ARMED: std::time::Duration = std::time::Duration::from_secs(3);

/// Delete, in two clicks: the first turns it into a red "Click again to delete" for
/// [`DELETE_ARMED`], the second deletes. Profiles have no undo.
fn delete_button(ui: &mut Ui, app: &SeraphimApp, p: &Profile, out: &mut Vec<Command>) {
    let id = Id::unique(("profile_delete_armed", &p.name));
    let now = ui.input(|i| i.time);
    let armed_at: Option<f64> = ui.ctx().data(|d| d.get_temp(id));
    let armed = armed_at.is_some_and(|t| now - t < DELETE_ARMED.as_secs_f64());
    let label = if armed {
        app.i18n.t("delete-again")
    } else {
        app.i18n.t("delete")
    };
    let mut btn = Btn::new(Icon::TrashCan, &label);
    if armed {
        btn = btn.kind(Kind::Danger);
    }
    if btn.show(ui).clicked() {
        if armed {
            ui.ctx().data_mut(|d| d.remove::<f64>(id));
            out.push(Command::DeleteProfile(p.name.clone()));
        } else {
            ui.ctx().data_mut(|d| d.insert_temp(id, now));
        }
    }
    if armed {
        // Back to plain Delete when the time is up.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(200));
    }
}

/// The disconnected icon before a profile's line in the list, points: its small text's
/// height, so it sits level with it.
const MISSING_ICON: f32 = 12.0;

/// "3 displays · current", "1 display · 1 missing".
fn description(app: &SeraphimApp, p: &Profile, missing: usize) -> String {
    let mut s = app
        .i18n
        .t_args("profile-desc", &[("count", p.displays.len().into())]);
    if missing > 0 {
        s.push_str(&format!(
            " · {}",
            app.i18n
                .t_args("profile-desc-missing", &[("count", missing.into())])
        ));
    } else if app.profile_differences(p) == 0 {
        s.push_str(&format!(" · {}", app.i18n.t("profile-desc-current")));
    }
    s
}

/// A missing display's dashes in the small layout, points: short enough that a laptop
/// panel's few points of edge still show a break.
const MINI_DASH: f32 = 3.0;
const MINI_GAP: f32 = 2.0;

/// The profile's layout in a small box (`.mini-lay`); the primary outlined in accent.
/// The displays in `missing` (indices in `p.displays`, not connected) are dashed
/// outlines with no fill, as their placeholders on the canvas.
fn mini_layout(ui: &Ui, p: &Profile, rect: Rect, selected: bool, missing: &[usize]) {
    let Some((x0, y0, x1, y1)) = p.bounds() else {
        return;
    };
    let (w, h) = ((x1 - x0).max(1) as f32, (y1 - y0).max(1) as f32);
    let s = (rect.width() / w).min(rect.height() / h);
    let off = rect.center() - vec2(w * s, h * s) / 2.0;
    for (i, d) in p
        .displays
        .iter()
        .enumerate()
        .filter(|(_, d)| d.mirror_of.is_none())
    {
        let r = Rect::from_min_size(
            pos2(off.x + (d.x - x0) as f32 * s, off.y + (d.y - y0) as f32 * s),
            vec2(d.mode.width as f32 * s, d.mode.height as f32 * s),
        )
        .shrink(0.5);
        let stroke = if d.primary && selected {
            theme::accent()
        } else {
            Color32::from_rgb(0x66, 0x66, 0x66)
        };
        if missing.contains(&i) {
            let c = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            ui.painter().extend(egui::Shape::dashed_line(
                &c,
                Stroke::new(1.0, stroke),
                MINI_DASH,
                MINI_GAP,
            ));
            continue;
        }
        ui.painter().rect_filled(
            r,
            CornerRadius::same(2),
            Color32::from_rgb(0x33, 0x33, 0x33),
        );
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(2),
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
    }
}

fn details(ui: &mut Ui, app: &SeraphimApp, p: &Profile, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    ScrollArea::vertical()
        .id_salt("profile_details")
        .auto_shrink(false)
        .show(ui, |ui| {
            // Name (rename on Enter or when leaving the field), then Save, Duplicate and
            // Delete.
            {
                let buf_id = Id::unique(("profile_name", &p.name));
                let mut name: String = ui
                    .ctx()
                    .data(|d| d.get_temp(buf_id))
                    .unwrap_or_else(|| p.name.clone());
                let w = ui.available_width();
                let resp = ui.add_sized(
                    vec2(w, theme::BUTTON_H),
                    TextEdit::singleline(&mut name)
                        .font(egui::FontId::new(13.0, theme::semibold()))
                        .hint_text(t("profile-name")),
                );
                let commit = resp.lost_focus()
                    || ui.input(|i| i.key_pressed(Key::Enter)) && resp.has_focus();
                if commit {
                    // The Enter that ends the rename doesn't also press Load Profile.
                    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
                    if name.trim() != p.name {
                        out.push(Command::RenameProfile {
                            from: p.name.clone(),
                            to: name.clone(),
                        });
                    }
                    // Back to the profile's own name: a refused rename doesn't linger, and
                    // a later profile of this name doesn't inherit what was typed here.
                    ui.ctx().data_mut(|d| d.remove::<String>(buf_id));
                } else {
                    ui.ctx().data_mut(|d| d.insert_temp(buf_id, name));
                }
            };
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // The current setup into this profile.
                if Btn::new(Icon::Save, &t("save"))
                    .tip(&t("profile-save-tip"))
                    .enabled(!app.monitors().is_empty())
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::UpdateProfileFromCurrent(p.name.clone()));
                }
                if Btn::new(Icon::Copy, &t("duplicate")).show(ui).clicked() {
                    out.push(Command::DuplicateProfile(p.name.clone()));
                }
                if Btn::new(Icon::Add, &t("add-anticipated"))
                    .tip(&t("add-anticipated-tip"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::AddAnticipated(p.name.clone()));
                }
                delete_button(ui, app, p, out);
            });
            ui.add_space(10.0);

            let m = match_monitors(p, app.monitors(), app.settings.profiles.match_by);
            let (icon, text) = if m.missing.is_empty() {
                (
                    Icon::Checkmark,
                    app.i18n.t_args(
                        "profile-all-connected",
                        &[("count", p.displays.len().into())],
                    ),
                )
            } else {
                (
                    Icon::ScreenOff,
                    app.i18n
                        .t_args("profile-n-missing", &[("count", m.missing.len().into())]),
                )
            };
            ui.horizontal(|ui| {
                let (r, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SMALL), Sense::hover());
                icon.paint(ui, r, theme::TEXT2);
                ui.label(
                    RichText::new(text)
                        .font(egui::FontId::proportional(12.0))
                        .color(theme::TEXT2),
                );
                // Just the item: take what isn't connected out of the group.
                if !m.missing.is_empty()
                    && Btn::icon(Icon::ScreenOff)
                        .kind(Kind::Quiet)
                        .tip(&t("remove-not-connected-tip"))
                        .show(ui)
                        .clicked()
                {
                    out.push(Command::RemoveNotConnected(p.name.clone()));
                }
            });

            caps_heading(ui, &t("displays"));
            // Eight columns can be wider than the pane: they scroll across, not clipped.
            ScrollArea::horizontal()
                .id_salt("profile_displays_scroll")
                .show(ui, |ui| {
                    displays_table(ui, app, p, &m);
                    // Room under the last row for the scroll bar, which floats over
                    // what's at the bottom.
                    let bar = ui.spacing().scroll;
                    ui.add_space(bar.bar_width + bar.bar_inner_margin + bar.bar_outer_margin);
                });
        });
}

fn displays_table(ui: &mut Ui, app: &SeraphimApp, p: &Profile, m: &seraphim_core::profiles::Match) {
    let t = |id: &str| app.i18n.t(id);
    let monitors = app.monitors();
    let head = |ui: &mut Ui, s: &str| {
        ui.label(
            RichText::new(s.to_uppercase())
                .font(theme::label_caps())
                .color(theme::TEXT3),
        );
    };
    egui::Grid::new("profile_displays")
        .num_columns(8)
        .spacing(vec2(16.0, 8.0))
        .striped(false)
        .show(ui, |ui| {
            for h in [
                "#",
                &t("col-model"),
                &t("col-arrangement"),
                &t("col-resolution"),
                &t("col-scale"),
                &t("col-hdr"),
            ] {
                head(ui, h);
            }
            // Brightness and contrast: the table view's icons, named in their tips.
            for (icon, tip) in [
                (Icon::Light, t("col-brightness")),
                (Icon::Contrast, t("col-contrast")),
            ] {
                let (r, resp) =
                    ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SMALL), Sense::hover());
                icon.paint(ui, r, theme::TEXT3);
                resp.on_hover_text(tip);
            }
            ui.end_row();
            for (i, d) in p.displays.iter().enumerate() {
                let connected = m
                    .pairs
                    .iter()
                    .find(|(pi, _)| *pi == i)
                    .map(|(_, mi)| &monitors[*mi]);
                let cell = |ui: &mut Ui, s: String| {
                    ui.label(
                        RichText::new(s)
                            .font(egui::FontId::proportional(12.0))
                            .color(theme::TEXT),
                    );
                };
                // Its number, or the disconnected icon.
                match connected {
                    Some(c) => cell(ui, c.number.to_string()),
                    None => {
                        let (r, _) = ui.allocate_exact_size(
                            egui::Vec2::splat(theme::ICON_SMALL),
                            Sense::hover(),
                        );
                        Icon::Unlink.paint(ui, r, theme::TEXT3);
                    }
                }
                ui.horizontal(|ui| {
                    if d.primary {
                        let (r, _) =
                            ui.allocate_exact_size(egui::Vec2::splat(12.0), Sense::hover());
                        Icon::StarFilled.paint(ui, r, theme::TEXT);
                    }
                    let name = connected.map_or_else(|| d.name.clone(), specs::title);
                    ui.label(
                        RichText::new(name)
                            .font(egui::FontId::proportional(12.0))
                            .color(theme::TEXT),
                    );
                    if connected.is_none() {
                        ui.label(
                            RichText::new(t("not-connected"))
                                .font(theme::small())
                                .color(theme::TEXT3),
                        );
                    }
                });
                cell(ui, arrangement(app, p, d));
                cell(
                    ui,
                    format!(
                        "{}×{} @ {}",
                        d.mode.width,
                        d.mode.height,
                        format_hz(d.mode.refresh_mhz).trim_end_matches(" Hz")
                    ),
                );
                cell(
                    ui,
                    d.scale_pct
                        .map_or_else(|| "—".into(), seraphim_core::model::percent),
                );
                cell(
                    ui,
                    d.hdr
                        .map_or_else(|| "—".into(), |h| if h { t("on") } else { t("off") }),
                );
                for v in [d.brightness, d.contrast] {
                    cell(ui, v.map_or_else(|| "—".into(), |v| v.to_string()));
                }
                ui.end_row();
            }
        });
}

/// "Extend · 1920, 0", or "Duplicate of DELL U2720Q".
fn arrangement(
    app: &SeraphimApp,
    p: &Profile,
    d: &seraphim_core::profiles::ProfileDisplay,
) -> String {
    match &d.mirror_of {
        Some(of) => match p.displays.iter().find(|o| &o.key == of) {
            Some(o) => app
                .i18n
                .t_args("profile-duplicate-of", &[("name", o.name.clone().into())]),
            // Its source isn't in the profile: duplicating, of what unknown.
            None => app.i18n.t("profile-duplicate"),
        },
        // Strings, so Fluent doesn't group the digits (1,920).
        None => app.i18n.t_args(
            "profile-extend-at",
            &[("x", d.x.to_string().into()), ("y", d.y.to_string().into())],
        ),
    }
}

fn footer_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    rect: Rect,
    profile: Option<&Profile>,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    // With Import's padding on the left, and as wide as Import, the gap and Export All.
    let row_w: f32 = ui
        .ctx()
        .data(|d| d.get_temp(Id::unique(IMPORT_ROW_W)))
        .unwrap_or(0.0);
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            // The toolbar's Save As, with its name.
            if Btn::new(Icon::Add, &t("save-as-new"))
                .min_width(row_w)
                .enabled(!app.monitors().is_empty())
                .show(ui)
                .clicked()
            {
                out.push(Command::OpenSaveAs(true));
            }
            // Nothing to load when the setup already is the profile.
            // Brightness and contrast count here too: loading is how they come back.
            let current =
                profile.is_some_and(|p| app.profile_differences(p) == 0 && app.ddc_matches(p));
            let already = t("load-profile-current");
            let can_load = profile.is_some() && !current;
            let b = crate::widgets::dialog_buttons(
                ui,
                vec![
                    Btn::new(Icon::Checkmark, &t("load-profile"))
                        .kind(Kind::Primary)
                        .enabled(can_load)
                        .tip(if current { &already } else { "" }),
                    Btn::text(&t("close")),
                ],
            );
            // Enter loads (the main action), when no field takes it.
            // Not while a field or a button has the keyboard (Enter is theirs then).
            let enter = can_load
                && !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (b[0].clicked() || enter)
                && let Some(p) = profile
            {
                out.push(Command::SelectProfile(p.name.clone()));
                out.push(Command::OpenProfiles(false));
            }
            if b[1].clicked() {
                out.push(Command::OpenProfiles(false));
            }
        },
    );
}

/// The "Save Profile As" prompt: a name (prefilled with a free one), Cancel, Save.
pub fn save_as(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let buf_id = Id::unique("save_as_name");
    let mut name: String = ctx.data(|d| d.get_temp(buf_id)).unwrap_or_else(|| {
        let existing: Vec<&str> = app.profiles.iter().map(|p| p.name.as_str()).collect();
        seraphim_core::profiles::unique_name(&app.i18n.t("profile-placeholder"), &existing)
    });
    let t = |id: &str| app.i18n.t(id);
    let mut done = false;
    let modal = Modal::new(Id::unique("save_as_modal"))
        .backdrop_color(Color32::from_black_alpha(140))
        .frame(
            Frame::new()
                .fill(DIALOG_FILL)
                .stroke(Stroke::new(1.0, theme::LINE2))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18)),
        )
        .show(&ctx, |ui| {
            ui.set_width(360.0);
            ui.label(
                RichText::new(t("save-profile-as"))
                    .font(egui::FontId::new(14.5, theme::semibold())),
            );
            ui.add_space(12.0);
            let resp = ui.add_sized(
                vec2(360.0, theme::BUTTON_H),
                TextEdit::singleline(&mut name).hint_text(t("profile-name")),
            );
            if !resp.has_focus() && ui.memory(|m| m.focused().is_none()) {
                resp.request_focus();
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(14.0);
            let b = crate::widgets::dialog_buttons(
                ui,
                vec![
                    Btn::new(Icon::Save, &t("save"))
                        .kind(Kind::Primary)
                        .enabled(!name.trim().is_empty()),
                    Btn::text(&t("cancel")),
                ],
            );
            if (b[0].clicked() || enter) && !name.trim().is_empty() {
                out.push(Command::SaveProfileAs(name.trim().to_owned()));
                done = true;
            }
            if b[1].clicked() {
                out.push(Command::OpenSaveAs(false));
                done = true;
            }
        });
    if modal.should_close() {
        out.push(Command::OpenSaveAs(false));
        done = true;
    }
    ctx.data_mut(|d| {
        if done {
            d.remove::<String>(buf_id);
        } else {
            d.insert_temp(buf_id, name);
        }
    });
}
