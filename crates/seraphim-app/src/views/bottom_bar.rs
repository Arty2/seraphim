//! The bottom bar (mockup `.ab`): Identify under the soundboard, then profile · Save · +,
//! status in the middle, History · Undo · Redo · Queue · Discard · Apply on the right.
//! With the Inspector closed: only Identify and the status.

use crate::dialogs::settings::tip_with_keys;
use egui::{Align, Frame, Layout, Margin, Panel, Ui};
use seraphim_core::keymap::Action;

use seraphim_core::model::MonitorKey;
use seraphim_core::staging::Change;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, menu_item, popup_frame};

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    Panel::bottom("bottom_bar")
        .exact_size(theme::BOTTOM_BAR_H)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::BG2)
                .inner_margin(Margin::symmetric(MARGIN_X as i8, 0)),
        )
        .show(ui, |ui| {
            let t = |id: &str| app.i18n.t(id);
            let changes = if app.read_only() {
                Vec::new()
            } else {
                app.staging.changes(app.monitors())
            };
            // Queue · Discard · Apply over the Inspector, as wide as it and level with its
            // edges (as drawn last frame); History · Undo · Redo just left of it; Identify
            // under the soundboard, centred on its column.
            let over = app.settings.ui.inspector_open();
            let inspector = over
                .then(|| crate::views::inspector::last_rect(ui.ctx()))
                .flatten()
                .filter(|r| r.left() > ui.max_rect().left());
            let labels = Labels::new(app);
            let fit = Fit::choose(ui, app, &labels, &changes, inspector);
            let column = soundboard_column(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let on = app.identifying();
                // Centred under the soundboard, as a child of its own: placed there
                // without moving the row's cursor, which then starts past the column.
                let mut at = ui.new_child(egui::UiBuilder::new().max_rect(
                    egui::Rect::from_center_size(
                        column.center(),
                        egui::Vec2::splat(theme::BUTTON_H),
                    ),
                ));
                let identify = Btn::icon(Icon::DataReference)
                    .on(on)
                    .tip(&tip_with_keys(
                        app,
                        &t(if on {
                            "identify-off-tip"
                        } else {
                            "identify-tip"
                        }),
                        Action::Identify,
                    ))
                    .enabled(!app.monitors().is_empty())
                    .show(&mut at);
                if identify.clicked() {
                    out.push(Command::Identify);
                }
                ui.add_space((column.right() + MARGIN_X - ui.cursor().left()).max(0.0));
                // The status takes the room left between the left and right groups (cut
                // off with … when short), so it's drawn after the right group.
                let status_here = |ui: &mut Ui| {
                    if fit.status() {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add_space(STATUS_PAD);
                            status(ui, app);
                        });
                    }
                };

                // Inspector closed: only Identify and the status.
                if app.read_only() {
                    status_here(ui);
                    return;
                }
                profile_controls(ui, app, &labels, fit, out);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Level with the Inspector's right edge when over it (no item spacing
                    // comes between a space and the next button).
                    let mut right = ui.max_rect().right();
                    if let Some(r) = inspector {
                        let gap = (right - r.right()).max(0.0);
                        ui.add_space(gap);
                        right -= gap;
                    }
                    let over =
                        inspector.map(|r| over_inspector(ui, app, &labels, &changes, r, right));
                    let (queue_w, apply_w) = (over.map(|o| o.queue), over.map(|o| o.apply));
                    let discard_icon = fit.discard_icon() || over.is_some_and(|o| o.discard_icon);
                    // Laid out right to left: Apply, Discard, Queue.
                    if apply_button(&labels, &changes, apply_w).show(ui).clicked() {
                        out.push(Command::Apply);
                    }
                    if discard_button(&labels, &changes, discard_icon)
                        .show(ui)
                        .clicked()
                    {
                        out.push(Command::DiscardStaged);
                    }
                    let staged = queue_button(ui, &labels, app, &changes, queue_w, fit).show(ui);
                    if staged.clicked() {
                        out.push(Command::OpenStaged(!app.staged_open));
                    }
                    staged_list(ui, app, &changes, &staged, out);
                    if inspector.is_some() {
                        ui.add_space(INSPECTOR_GAP);
                    }
                    // History · Undo · Redo, left to right. Staged edits first, then applied
                    // changes.
                    if Btn::icon(Icon::Redo)
                        .tip(&tip_with_keys(app, &t("redo-step-tip"), Action::Redo))
                        .enabled(app.staging.can_redo())
                        .show(ui)
                        .clicked()
                    {
                        out.push(Command::Redo);
                    }
                    let can_undo = app.staging.can_undo() || !app.history.is_empty();
                    if Btn::icon(Icon::Undo)
                        .tip(&tip_with_keys(app, &t("undo-step-tip"), Action::Undo))
                        .enabled(can_undo)
                        .show(ui)
                        .clicked()
                    {
                        out.push(Command::Undo);
                    }
                    // Off with nothing in the history (but closable while open).
                    let history = Btn::icon(Icon::RecentlyViewed)
                        .tip(&t("history"))
                        .on(app.history_open)
                        .enabled(!app.history.is_empty() || app.history_open)
                        .show(ui);
                    if history.clicked() {
                        out.push(Command::OpenHistory(!app.history_open));
                    }
                    history_list(ui, app, &history, out);
                    status_here(ui);
                });
            });
        });
}

/// Queue · Discard · Apply over the Inspector.
#[derive(Debug, Clone, Copy)]
struct OverInspector {
    /// Queue's width: room for a two-digit count always, and half of what's left over.
    queue: f32,
    /// Apply's width: its own, and the other half of what's left over.
    apply: f32,
    /// Discard without its label: only when the three wouldn't fit with it.
    discard_icon: bool,
}

/// Discard keeps its label when Queue (with room for its count) and Apply leave room
/// for it; what's left over widens Queue and Apply alike, so the three span from the
/// Inspector's content (its left padding in) to `right`, where Apply ends.
fn over_inspector(
    ui: &Ui,
    app: &SeraphimApp,
    l: &Labels,
    changes: &[Change],
    inspector: egui::Rect,
    right: f32,
) -> OverInspector {
    let sp = ui.spacing().item_spacing.x;
    // From the Inspector's content edge (its left padding in) to where Apply ends.
    let left = inspector.left() + crate::views::inspector::HEADER_INSET;
    let room = right - left - 2.0 * sp;
    let queue = queue_room(ui, l, app, Fit(0));
    let apply = apply_button(l, changes, None).width(ui);
    let labelled = discard_button(l, changes, false).width(ui);
    let discard_icon = queue + apply + labelled > room;
    let discard = if discard_icon {
        theme::BUTTON_H
    } else {
        labelled
    };
    let extra = (room - queue - apply - discard) / 2.0;
    OverInspector {
        queue: queue + extra,
        apply: apply + extra,
        discard_icon,
    }
}

/// Queue's width with a two-digit count, so the count coming or growing doesn't move
/// the bar.
fn queue_room(ui: &Ui, l: &Labels, app: &SeraphimApp, fit: Fit) -> f32 {
    Btn::new(Icon::ListChecked, &l.staged)
        .count(QUEUE_COUNT_ROOM)
        .icon_only(fit.queue_icon())
        .on(app.staged_open)
        .width(ui)
}

/// The count [`queue_room`] keeps room for: two digits.
const QUEUE_COUNT_ROOM: usize = 88;

/// How far the bar is cut down to fit the window, one step at a time: Save's label goes
/// first, then the profile menu narrows, then Discard's and Queue's
/// labels go, and last the status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fit(u8);

impl Fit {
    /// The most cut down it gets.
    const LAST: u8 = 5;

    fn save_icon(self) -> bool {
        self.0 >= 1
    }
    fn profile_w(self) -> f32 {
        if self.0 >= 2 {
            PROFILE_NARROW_W
        } else {
            PROFILE_W
        }
    }
    fn discard_icon(self) -> bool {
        self.0 >= 3
    }
    fn queue_icon(self) -> bool {
        self.0 >= 4
    }
    fn status(self) -> bool {
        self.0 < 5
    }

    /// The least cut-down step at which everything fits the bar's width, with room for
    /// at least [`STATUS_MIN`] of the status.
    fn choose(
        ui: &Ui,
        app: &SeraphimApp,
        l: &Labels,
        changes: &[Change],
        inspector: Option<egui::Rect>,
    ) -> Fit {
        let sp = ui.spacing().item_spacing.x;
        let room = ui.max_rect().width();
        // Identify, under the soundboard's column, and the margin past it.
        let identify = soundboard_column(ui).right() + MARGIN_X - ui.max_rect().left();
        (0..=Self::LAST)
            .map(Fit)
            .find(|&fit| {
                let profile = Btn::new(Icon::Template, &l.profile)
                    .min_width(fit.profile_w())
                    .max_width(PROFILE_W)
                    .chevron()
                    .width(ui);
                let save = Btn::new(Icon::Save, &l.save)
                    .icon_only(fit.save_icon())
                    .width(ui);
                let add = if app.profiles.is_empty() {
                    0.0
                } else {
                    theme::BUTTON_H + sp
                };
                let left = if app.read_only() {
                    identify
                } else {
                    identify + profile + sp + save + add
                };
                let right = if app.read_only() {
                    0.0
                } else {
                    // From the Inspector's left edge (or Queue's) to the bar's right end:
                    // Queue · Discard · Apply.
                    let ends = match inspector {
                        Some(r) => ui.max_rect().right() - r.left() + INSPECTOR_GAP,
                        None => {
                            queue_button(ui, l, app, changes, None, fit).width(ui)
                                + sp
                                + discard_button(l, changes, fit.discard_icon()).width(ui)
                                + sp
                                + apply_button(l, changes, None).width(ui)
                        }
                    };
                    // History · Undo · Redo.
                    ends + sp + 3.0 * (theme::BUTTON_H + sp)
                };
                let status = if fit.status() {
                    sp + STATUS_PAD + STATUS_MIN
                } else {
                    0.0
                };
                left + sp + right + status <= room
            })
            .unwrap_or(Fit(Self::LAST))
    }
}

/// The bar's words, made once a frame, for measuring and then drawing its buttons.
struct Labels {
    save: String,
    profile: String,
    apply: String,
    apply_tip: String,
    staged: String,
    staged_tip: String,
    discard: String,
    discard_tip: String,
}

impl Labels {
    fn new(app: &SeraphimApp) -> Self {
        let t = |id: &str| app.i18n.t(id);
        Self {
            save: t("save"),
            profile: profile_label(app),
            apply: t("apply"),
            apply_tip: if cfg!(feature = "apply") {
                tip_with_keys(app, &t("apply-tip"), Action::Apply)
            } else {
                t("apply-off-tip")
            },
            staged: t("staged"),
            staged_tip: t("staged-tip"),
            discard: t("discard"),
            discard_tip: t("discard-tip"),
        }
    }
}

/// Apply: its width over the Inspector ([`over_inspector`]). Off in builds without the
/// `apply` feature.
fn apply_button<'a>(l: &'a Labels, changes: &[Change], share: Option<f32>) -> Btn<'a> {
    let mut apply = Btn::new(Icon::Checkmark, &l.apply).tip(&l.apply_tip);
    if let Some(w) = share {
        apply = apply.min_width(w);
    }
    // Not built in: a dashed outline, unlike "nothing to apply yet".
    // Like its neighbours, with an accent outline while there's something to apply.
    if cfg!(feature = "apply") {
        apply.accent_outline().enabled(!changes.is_empty())
    } else {
        apply.unavailable()
    }
}

/// Queue, with the number of changes: its width over the Inspector ([`over_inspector`]),
/// else room for a two-digit count ([`queue_room`]).
fn queue_button<'a>(
    ui: &Ui,
    l: &'a Labels,
    app: &SeraphimApp,
    changes: &[Change],
    share: Option<f32>,
    fit: Fit,
) -> Btn<'a> {
    let fit = if share.is_some() { Fit(0) } else { fit };
    Btn::new(Icon::ListChecked, &l.staged)
        .count(changes.len())
        .icon_only(fit.queue_icon())
        .min_width(share.unwrap_or_else(|| queue_room(ui, l, app, fit)))
        .on(app.staged_open)
        .tip(&l.staged_tip)
        .enabled(!changes.is_empty() || app.staged_open)
}

/// Discard, between Queue and Apply; `icon_only` when the bar or the Inspector is short
/// of room ([`Fit`], [`over_inspector`]).
fn discard_button<'a>(l: &'a Labels, changes: &[Change], icon_only: bool) -> Btn<'a> {
    Btn::new(Icon::RowDelete, &l.discard)
        .icon_only(icon_only)
        .tip(&l.discard_tip)
        .enabled(!changes.is_empty())
}

/// The profile button's label: the active profile, or what to do without one.
fn profile_label(app: &SeraphimApp) -> String {
    match app.active_profile() {
        Some(p) => p.name.clone(),
        None if app.profiles.is_empty() => app.i18n.t("manage-profiles-title"),
        None => app.i18n.t("profile-placeholder"),
    }
}

/// The profile menu's width, which also caps a long name (cut with …); when the bar is
/// short of room a shorter name lets it shrink to the narrow width.
const PROFILE_W: f32 = 180.0;
const PROFILE_NARROW_W: f32 = 130.0;
/// The least of the status worth showing (it's cut with … below its full width).
const STATUS_MIN: f32 = 140.0;
/// Space before the status.
const STATUS_PAD: f32 = 8.0;

/// The bar's own padding at each end.
const MARGIN_X: f32 = 12.0;
/// Between Undo · Redo and Queue · Discard · Apply over the Inspector.
const INSPECTOR_GAP: f32 = 16.0;

/// The soundboard's column, at the window's left edge (past the bar's margin): Identify
/// is centred under it.
fn soundboard_column(ui: &Ui) -> egui::Rect {
    let window_left = ui.max_rect().left() - MARGIN_X;
    egui::Rect::from_x_y_ranges(
        window_left..=window_left + crate::views::soundboard::WIDTH,
        ui.max_rect().y_range(),
    )
}

/// Profile button (dropdown of profiles + Manage Profiles…), Save, and + (Save As).
/// The button always has its arrow and opens the menu, so Manage Profiles… is always one
/// click away; with no saved profiles it shows a greyed "Profile" placeholder and the menu
/// says so.
fn profile_controls(ui: &mut Ui, app: &SeraphimApp, l: &Labels, fit: Fit, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let active = app.active_profile();
    // A long name is cut to the menu's width; the tip then gives it whole.
    let full_tip = format!("{}\n{}", l.profile, t("profile-tip"));
    let tip = t("profile-tip");
    let mut btn = Btn::new(Icon::Template, &l.profile)
        .min_width(fit.profile_w())
        .max_width(PROFILE_W)
        .chevron();
    btn = if btn.label_cut(ui) {
        btn.tip(&full_tip)
    } else {
        btn.tip(&tip)
    };
    if active.is_none() {
        btn = btn.muted_label();
    }
    let resp = btn.show(ui);
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .align(egui::RectAlign::TOP_START)
        .gap(4.0)
        .width(resp.rect.width())
        .show(|ui| {
            ui.set_width(resp.rect.width());
            if app.profiles.is_empty() {
                ui.label(
                    egui::RichText::new(t("no-profiles-menu"))
                        .font(theme::body())
                        .color(theme::TEXT3),
                );
            }
            // Many setups scroll, with room for the line and Manage Profiles… under them.
            crate::widgets::menu_scroll(ui, 9.0 + crate::widgets::MENU_ITEM_H, |ui| {
                for p in &app.profiles {
                    let on = active.is_some_and(|a| a.name == p.name);
                    if menu_item(ui, &p.name, on).clicked() {
                        out.push(Command::SelectProfile(p.name.clone()));
                        ui.close();
                    }
                }
            });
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

    if Btn::new(Icon::Save, &l.save)
        .tip(&t("save-tip"))
        .icon_only(fit.save_icon())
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

/// Muted status: how the current setup relates to the active profile. Unsaved changes,
/// a profile's monitor not connected, or nothing saved at all show as a warning.
fn status(ui: &mut Ui, app: &SeraphimApp) {
    use seraphim_core::profiles::match_monitors;
    let by = app.settings.profiles.match_by;
    let monitors = app.monitors();
    let mut tip = None;
    let (icon, text) = match app.active_profile() {
        // Nothing to save until there are monitors.
        None if app.profiles.is_empty() && !monitors.is_empty() => {
            (Icon::WarningAlt, app.i18n.t("status-unsaved-setup"))
        }
        None => (
            Icon::Information,
            app.i18n
                .t_args("status-displays", &[("count", monitors.len().into())]),
        ),
        Some(p) => {
            let missing = match_monitors(p, monitors, by).missing.len();
            let changed = app.profile_differences(p);
            if missing == 0 && changed == 0 {
                (Icon::Checkmark, app.i18n.t("status-matches-profile"))
            } else if missing > 0 {
                (
                    Icon::WarningAlt,
                    app.i18n.t_args(
                        "status-profile-missing",
                        &[("count", missing.into()), ("name", p.name.clone().into())],
                    ),
                )
            } else {
                let lines = app.profile_difference_lines(p);
                tip = Some(format!(
                    "{}\n{}",
                    app.i18n
                        .t_args("diff-title", &[("name", p.name.clone().into())]),
                    lines.join("\n")
                ));
                (
                    Icon::WarningAlt,
                    app.i18n.t_args(
                        "status-unsaved-changes",
                        &[("count", changed.into()), ("name", p.name.clone().into())],
                    ),
                )
            }
        }
    };
    let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SMALL), egui::Sense::hover());
    let tint = if icon == Icon::WarningAlt {
        theme::WARNING
    } else {
        theme::TEXT3
    };
    icon.paint(ui, r, tint);
    let label = ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(theme::body())
                .color(theme::TEXT3),
        )
        .truncate(),
    );
    if let Some(tip) = tip {
        label.on_hover_text(tip);
    }
}

/// The Staged popover above its button: one row per change with × to remove it.
fn staged_list(
    ui: &mut Ui,
    app: &SeraphimApp,
    changes: &[Change],
    button: &egui::Response,
    out: &mut Vec<Command>,
) {
    if !app.staged_open {
        return;
    }
    let shown = egui::Popup::from_response(button)
        .open(true)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .frame(popup_frame())
        .align(egui::RectAlign::TOP_END)
        .gap(6.0)
        .show(|ui| {
            // As wide as its longest line needs (text, its padding and the × slot), within
            // limits, rather than a fixed wide box.
            let text_w = |text: &str| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), theme::body(), theme::TEXT)
                    .size()
                    .x
            };
            let widest = changes
                .iter()
                .map(|c| text_w(&change_label(app, c)) + 56.0)
                .chain([
                    text_w(&app.i18n.t("apply-will-change")) + 16.0,
                    text_w(&app.i18n.t("staged-empty")) + 16.0,
                ])
                .fold(0.0_f32, f32::max);
            ui.set_width(widest.clamp(STAGED_MIN_W, STAGED_MAX_W));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(app.i18n.t("apply-will-change"))
                        .font(theme::body())
                        .color(theme::TEXT2),
                );
            });
            ui.add_space(4.0);
            #[cfg(feature = "apply")]
            if let Some(e) = &app.apply_error {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(e)
                            .font(theme::body())
                            .color(egui::Color32::from_rgb(0xff, 0x99, 0xa4)),
                    );
                });
            }
            if changes.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(app.i18n.t("staged-empty"))
                            .font(theme::body())
                            .color(theme::TEXT3),
                    );
                });
            }
            for c in changes {
                let (rect, row) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 30.0),
                    egui::Sense::click(),
                );
                // A click on the row selects its monitor (the × below takes its own).
                if row.hovered() {
                    ui.painter()
                        .rect_filled(rect, egui::CornerRadius::same(4), theme::HOVER);
                }
                if row.clicked() && app.monitors().iter().any(|m| &m.key == c.key()) {
                    out.push(Command::Select(c.key().clone()));
                }
                let text = change_label(app, c);
                let g = crate::widgets::truncated(
                    ui,
                    &text,
                    theme::body(),
                    theme::TEXT,
                    rect.width() - 48.0,
                );
                ui.painter().galley(
                    egui::pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0),
                    g,
                    theme::TEXT,
                );
                let x = egui::Rect::from_center_size(
                    egui::pos2(rect.right() - 16.0, rect.center().y),
                    egui::Vec2::splat(24.0),
                );
                let resp = ui
                    .interact(
                        x,
                        ui.scope_id().with(("unstage", c.key(), text.as_str())),
                        egui::Sense::click(),
                    )
                    .on_hover_text(app.i18n.t("unstage-tip"));
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(x, egui::CornerRadius::same(4), theme::LINE);
                }
                let icon =
                    egui::Rect::from_center_size(x.center(), egui::Vec2::splat(theme::ICON_SMALL));
                Icon::Close.paint(ui, icon, theme::TEXT2);
                if resp.clicked() {
                    out.push(Command::Unstage(c.clone()));
                }
            }
            ui.add_space(4.0);
        });
    // A click anywhere outside the list and its button closes it.
    let popup = shown.map(|r| r.response.rect);
    let clicked_outside = ui.input(|i| {
        i.pointer.any_click()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !button.rect.contains(p) && popup.is_none_or(|r| !r.contains(p)))
    });
    if clicked_outside {
        out.push(Command::OpenStaged(false));
    }
}

/// The Staged list's narrowest and widest: enough for its heading, and no wider than a
/// long change needs before it's cut with "…".
const STAGED_MIN_W: f32 = 200.0;
const STAGED_MAX_W: f32 = 460.0;

/// "2 PD27 → Portrait": the number and name, and what changes.
pub fn change_label(app: &SeraphimApp, c: &Change) -> String {
    use seraphim_core::model::format_hz;
    let i18n = &app.i18n;
    let monitors = app.monitors();
    let name = |k: &MonitorKey| {
        match monitors.iter().find(|m| &m.key == k) {
            Some(m) => format!("{} {}", m.number, crate::specs::title(m)),
            // Not connected: its nickname, else the name the current setup keeps for it
            // (or will).
            None => app.disconnected_title(k).unwrap_or_else(|| k.id()),
        }
    };
    let n = name(c.key());
    let arg = |id: &str, args: &[(&str, String)]| {
        let mut all: Vec<(&str, fluent_bundle::FluentValue)> = vec![("n", n.clone().into())];
        all.extend(args.iter().map(|(k, v)| (*k, v.clone().into())));
        i18n.t_args(id, &all)
    };
    match c {
        Change::Position { to, .. } => arg(
            "staged-position",
            &[("x", to.0.to_string()), ("y", to.1.to_string())],
        ),
        Change::Primary { .. } => arg("staged-primary", &[]),
        Change::Mode { to, .. } => arg(
            "staged-mode",
            &[(
                "mode",
                format!(
                    "{} × {} @ {}",
                    to.width,
                    to.height,
                    format_hz(to.refresh_mhz)
                ),
            )],
        ),
        Change::Orientation { to, .. } => arg(
            "staged-orientation",
            &[("orientation", crate::specs::orientation_label(i18n, *to))],
        ),
        Change::Scale { to, .. } => arg(
            "staged-scale",
            &[("scale", to.map_or_else(String::new, |s| s.to_string()))],
        ),
        Change::Hdr { on: true, .. } => arg("staged-hdr-on", &[]),
        Change::Hdr { on: false, .. } => arg("staged-hdr-off", &[]),
        Change::Mirror { of: Some(of), .. } => arg("staged-mirror", &[("of", name(of))]),
        Change::Mirror { of: None, .. } => arg("staged-extend", &[]),
        Change::Relocate { .. } => arg(
            "staged-relocate",
            &[(
                "profile",
                app.active_profile()
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
            )],
        ),
        Change::Plan { name: planned, .. } => arg(
            "staged-plan",
            &[
                ("planned", planned.clone()),
                (
                    "profile",
                    app.active_profile()
                        .map(|p| p.name.clone())
                        .unwrap_or_default(),
                ),
            ],
        ),
        Change::Match { placeholder, .. } => arg("staged-match", &[("planned", name(placeholder))]),
        Change::Prepare { .. } => arg("staged-prepare", &[]),
        Change::Forget { .. } => arg(
            "staged-forget",
            &[(
                "profile",
                app.active_profile()
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
            )],
        ),
    }
}

/// A line across the History list with a small caps label: where staged changes start,
/// and where each applied group of changes starts, with its time.
fn history_divider(ui: &mut Ui, label: &str) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
    let g = ui
        .painter()
        .layout_no_wrap(label.to_uppercase(), theme::label_caps(), theme::TEXT3);
    let text_x = rect.left() + 8.0;
    let y = rect.center().y;
    let after = text_x + g.size().x + 8.0;
    ui.painter()
        .galley(egui::pos2(text_x, y - g.size().y / 2.0), g, theme::TEXT3);
    ui.painter().hline(
        after..=rect.right() - 4.0,
        y,
        egui::Stroke::new(1.0, theme::LINE),
    );
}

/// The History popover's list is this tall at most, points; more of it scrolls (it keeps
/// up to [`seraphim_core::settings::HISTORY_SIZE`] changes).
const HISTORY_SHOWN_H: f32 = 420.0;

/// The History popover: applied changes, newest first, each with Undo (which stages the
/// setup from before it).
fn history_list(ui: &mut Ui, app: &SeraphimApp, button: &egui::Response, out: &mut Vec<Command>) {
    if !app.history_open {
        return;
    }
    let t = |id: &str| app.i18n.t(id);
    let today = seraphim_win::os::local_time(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    );
    let shown = egui::Popup::from_response(button)
        .open(true)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .frame(popup_frame())
        .align(egui::RectAlign::TOP_START)
        .gap(6.0)
        .show(|ui| {
            ui.set_width(400.0);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(t("history"))
                        .font(egui::FontId::new(13.0, theme::semibold()))
                        .color(theme::TEXT),
                );
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .max_height(HISTORY_SHOWN_H.min(ui.ctx().content_rect().height() / 2.0))
                .show(ui, |ui| {
                    // Not applied yet: what's staged now, above the applied changes.
                    let staged = app.staging.changes(app.monitors());
                    if !staged.is_empty() {
                        history_divider(ui, &t("history-not-applied"));
                        for c in &staged {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 26.0),
                                egui::Sense::hover(),
                            );
                            let g = crate::widgets::truncated(
                                ui,
                                &change_label(app, c),
                                theme::body(),
                                theme::TEXT2,
                                rect.width() - 16.0,
                            );
                            ui.painter().galley(
                                egui::pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0),
                                g,
                                theme::TEXT2,
                            );
                        }
                    }
                    if app.history.is_empty() && staged.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(t("history-empty"))
                                        .font(theme::body())
                                        .color(theme::TEXT3),
                                )
                                .wrap(),
                            );
                        });
                    }
                    for (i, e) in app.history.iter().enumerate() {
                        let when =
                            seraphim_win::os::local_time(e.when).map_or_else(String::new, |lt| {
                                let same_day = today.is_some_and(|d| {
                                    (d.year, d.month, d.day) == (lt.year, lt.month, lt.day)
                                });
                                if same_day {
                                    format!("{:02}:{:02}", lt.hour, lt.minute)
                                } else {
                                    format!("{}-{:02}-{:02}", lt.year, lt.month, lt.day)
                                }
                            });
                        // Each apply starts with a divider saying when it happened.
                        history_divider(
                            ui,
                            &app.i18n
                                .t_args("history-applied-at", &[("when", when.into())]),
                        );
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 32.0),
                            egui::Sense::hover(),
                        );
                        let undo_w = 74.0;
                        let g = crate::widgets::truncated(
                            ui,
                            &e.description,
                            theme::body(),
                            theme::TEXT,
                            rect.width() - 24.0 - undo_w,
                        );
                        ui.painter().galley(
                            egui::pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0),
                            g,
                            theme::TEXT,
                        );
                        let undo = egui::Rect::from_min_size(
                            egui::pos2(rect.right() - undo_w - 4.0, rect.center().y - 13.0),
                            egui::vec2(undo_w, 26.0),
                        );
                        let label = t("undo");
                        let tip = t("undo-tip");
                        let clicked = ui
                            .scope_builder(egui::UiBuilder::new().max_rect(undo), |ui| {
                                Btn::new(Icon::Undo, &label).tip(&tip).show(ui).clicked()
                            })
                            .inner;
                        if clicked {
                            out.push(Command::UndoHistory(i));
                        }
                    }
                });
            ui.add_space(4.0);
        });
    let popup = shown.map(|r| r.response.rect);
    let clicked_outside = ui.input(|i| {
        i.pointer.any_click()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !button.rect.contains(p) && popup.is_none_or(|r| !r.contains(p)))
    });
    if clicked_outside {
        out.push(Command::OpenHistory(false));
    }
}
