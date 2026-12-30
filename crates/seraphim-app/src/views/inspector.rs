//! The inspector sidebar (mockup `.panel`): the selected monitor's header, then the
//! Settings, Specs and PJLink tabs. Read-only in M1; the Settings tab's values become dropdowns
//! when editing arrives in M3. Specs has a Copy button and the raw EDID.

use egui::{
    Align2, CornerRadius, Frame, Id, Margin, Panel, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};
use seraphim_core::edid::hex_dump;
use seraphim_core::model::Monitor;
use seraphim_core::projector::Failure;
use seraphim_core::settings::InspectorTab;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::views::power::PowerButton;
use crate::widgets::{
    Btn, Kind, caps_heading, dropdown, kv_row, kv_row_native, kv_row_strong, truncated,
    warning_mark,
};
use crate::{specs, theme};

/// Where the Inspector was drawn last frame (screen points), for the bottom bar's Queue
/// and Apply, which line up with its edges.
pub fn last_rect(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp(Id::unique(RECT_KEY)))
}

const RECT_KEY: &str = "inspector_rect";

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let shown = Panel::right("inspector")
        .exact_size(theme::INSPECTOR_W)
        .resizable(false)
        .frame(Frame::new().fill(theme::BG2))
        .show(ui, |ui| {
            // Laid out in a child that can't widen the panel: a right panel wider than
            // its size keeps its right edge and moves left over the canvas (egui), so
            // anything too wide is cut off here instead.
            let area = ui.max_rect();
            let mut inner = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(area)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            inner.shrink_clip_rect(area);
            contents(&mut inner, app, out);
            ui.allocate_rect(area, Sense::hover());
        });
    let rect = shown.response.rect;
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(RECT_KEY), rect));
}

/// The Inspector's header, tabs and sections.
fn contents(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    if let Some(v) = app.selected.as_ref().and_then(|k| app.virtual_of(k)) {
        crate::views::virtual_screens::inspector(ui, app, v, out);
        return;
    }
    // A profile's monitor that isn't connected: what's known of it, its settings not
    // to be changed until it's back.
    let stand_in = app.selected_stand_in();
    let gone = stand_in.is_some();
    let Some(m) = app.selected_monitor().or(stand_in.as_ref()) else {
        let rect = ui.max_rect();
        ui.painter().text(
            pos2(rect.center().x, rect.top() + 60.0),
            Align2::CENTER_CENTER,
            app.i18n.t("inspector-empty"),
            theme::body(),
            theme::TEXT3,
        );
        return;
    };
    header(ui, app, m, gone, out);
    tabs(ui, app, m, out);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 4,
                bottom: 14,
            })
            .show(ui, |ui| {
                if app.settings.ui.inspector_tab == InspectorTab::PjLink {
                    crate::views::projector::show(ui, app, m, out);
                    return;
                }
                if gone && app.settings.ui.inspector_tab == InspectorTab::Settings {
                    crate::views::prepare::show(ui, app, m, out);
                    ui.add_space(8.0);
                    caps_heading(ui, &app.i18n.t("sec-physical-size"));
                    physical_size(ui, app, m, out);
                    if seraphim_core::profiles::planned_number(&m.key).is_some() {
                        ui.add_space(8.0);
                        match_with(ui, app, m, out);
                    }
                    return;
                }
                // Not connected, its Specs: what's known of it.
                if gone {
                    for s in &specs::spec_sections(&app.i18n, m) {
                        caps_heading(ui, &s.title);
                        for (k, v) in &s.rows {
                            kv_row(ui, k, v);
                        }
                        ui.add_space(8.0);
                    }
                    return;
                }
                let sections = match app.settings.ui.inspector_tab {
                    InspectorTab::Settings => {
                        specs::settings_sections(&app.i18n, m, app.monitors(), &app.joins)
                    }
                    InspectorTab::Specs | InspectorTab::PjLink => {
                        specs::spec_sections(&app.i18n, m)
                    }
                };
                for s in &sections {
                    let title = caps_heading(ui, &s.title);
                    let editing = app.settings.ui.inspector_tab == InspectorTab::Settings;
                    if s.id == "sec-physical-size" {
                        physical_size(ui, app, m, out);
                    } else if editing && s.id == "sec-mode" {
                        // Duplicate and Join first, then the monitor's role.
                        mode_rows(ui, app, m, out);
                        ui.add_space(8.0);
                        role_rows(ui, app, m, false, out);
                    } else if editing && s.id == "sec-display" {
                        display_editor(ui, app, m, out);
                    } else if editing && s.id == "sec-color" {
                        if let Some(note) = ycbcr_note(app, m) {
                            warning_mark(ui, title, &note, Sense::hover());
                        }
                        for (i, (k, v)) in s.rows.iter().enumerate() {
                            if i == 0 && m.color.hdr_supported {
                                hdr_row(ui, app, m, k, out);
                            } else {
                                kv_row(ui, k, v);
                            }
                        }
                    } else {
                        for (k, v) in &s.rows {
                            kv_row(ui, k, v);
                        }
                    }
                    ui.add_space(8.0);
                }
                if app.settings.ui.inspector_tab == InspectorTab::Settings {
                    monitor_hardware(ui, app, m, out);
                }
                if app.settings.ui.inspector_tab == InspectorTab::Specs {
                    raw_edid(ui, app, m, out);
                }
            });
    });
}

/// Number badge · marker + title · subtitle + spec-search link (mockup `.ph`). A monitor
/// that isn't connected (`gone`) has no number: its square's border, in it the button that
/// takes it out of the profile, and DISCONNECTED under it. At the right, Standby / Power On.
fn header(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, gone: bool, out: &mut Vec<Command>) {
    let relation = relation(app, m, gone);
    let height = HEADER_H + relation.as_ref().map_or(0.0, |_| RELATION_H);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let rect = rect.shrink2(vec2(HEADER_INSET, 0.0));
    let badge_side = HEADER_BADGE;
    let badge = Rect::from_min_size(
        pos2(rect.left(), rect.top() + 14.0),
        vec2(badge_side, badge_side),
    );
    if gone {
        // No number: the square's border, in the role's colour (it's selected).
        let stroke = if app.is_audience(&m.key) {
            theme::DANGER
        } else {
            theme::accent()
        };
        ui.painter().rect_stroke(
            badge,
            egui::CornerRadius::ZERO,
            Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );
        // In its place the disconnected-screen icon, which takes it out of the setup.
        if app.read_only() {
            let at = Rect::from_center_size(badge.center(), egui::Vec2::splat(theme::ICON));
            Icon::ScreenOff.paint(ui, at, theme::GONE);
        } else {
            crate::views::canvas::forget_button(
                ui,
                app,
                badge,
                Id::unique(("inspector forget", &m.key)),
                &m.key,
                theme::GONE,
                out,
            );
        }
    } else {
        number_square(ui, app, m, badge);
    }
    // Level with the nickname.
    let line = badge.top() + crate::views::canvas::MARKER_DROP + theme::ICON_SMALL / 2.0;
    let power = if gone {
        PowerButton::disconnected(app, &m.key)
    } else {
        PowerButton::connected(app, m)
    };
    let power_left = power.map_or(rect.right(), |p| {
        let id = Id::unique(("inspector power", &m.key));
        p.show_right(ui, rect.right(), line, id, out)
    });
    let left = badge.right() + BADGE_GAP;
    let width = power_left - 8.0 - left;
    let audience = app.is_audience(&m.key);
    if let Some(name) = name_in_place(ui, app, m, audience, gone, badge, power_left - 8.0) {
        out.push(Command::SetNickname(m.key.clone(), name));
    }

    // What it is, as under the tile's name; the port and card are on line two.
    let sub = specs::identity(m, app.brand(m));
    let sg = truncated(ui, &sub, sub_font(), theme::TEXT3, width - 20.0);
    // Ends level with the badge's bottom, never below it.
    let sub_rect = Rect::from_min_size(pos2(left, badge.bottom() - sg.size().y), sg.size());
    let baseline = sg
        .rows
        .first()
        .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
        .map_or(sub_rect.bottom() - 3.0, |y| sub_rect.top() + y);
    ui.painter().galley(sub_rect.min, sg, theme::TEXT3);
    // Centred on the subtitle's capitals.
    let link = Rect::from_center_size(
        pos2(
            sub_rect.right() + 11.0,
            baseline - sub_font().size * crate::widgets::CAP_HEIGHT / 2.0,
        ),
        vec2(12.0, 12.0),
    );
    let resp = ui.interact(link.expand(2.0), Id::unique("spec_search"), Sense::click());
    Icon::Launch.paint(
        ui,
        link,
        if resp.hovered() {
            theme::TEXT
        } else {
            theme::TEXT3
        },
    );
    if resp
        .on_hover_text(app.i18n.t("spec-search-tip"))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.push(Command::Open(m.spec_search_url()));
    }

    // Under the badge: the port, then the graphics card (they can't be changed here),
    // cut with … when the panel is narrow, in full on hover.
    // Taken over from an anticipated monitor, until saved: "● Matched from …" in the
    // accent, where DISCONNECTED was (the port and card on hover).
    let matched = (!gone).then(|| app.matched_name(&m.key)).flatten();
    let conn = if gone {
        app.i18n.t("inspector-disconnected")
    } else if let Some(name) = &matched {
        app.i18n
            .t_args("planned-matched", &[("name", name.clone().into())])
    } else {
        specs::connection_line(&app.i18n, m)
    };
    let conn_color = if matched.is_some() {
        theme::accent()
    } else {
        theme::TEXT3
    };
    let mut conn_left = badge.left();
    if matched.is_some() {
        let line_y = badge.bottom() + 8.0 + sub_font().size * 0.65;
        ui.painter().circle_filled(
            pos2(badge.left() + MATCHED_DOT, line_y),
            MATCHED_DOT,
            theme::accent(),
        );
        conn_left = badge.left() + MATCHED_DOT * 2.0 + 6.0;
    }
    let conn_w = rect.right() - conn_left;
    let font = sub_font();
    let full_w = ui
        .painter()
        .layout_no_wrap(conn.clone(), font.clone(), conn_color)
        .size()
        .x;
    let cut = full_w > conn_w;
    let cg = truncated(ui, &conn, font, conn_color, conn_w);
    let conn_rect = Rect::from_min_size(pos2(conn_left, badge.bottom() + 8.0), cg.size());
    ui.painter().galley(conn_rect.min, cg, conn_color);
    let hover = ui.interact(
        conn_rect,
        Id::unique(("inspector_conn", &m.key)),
        Sense::hover(),
    );
    if matched.is_some() {
        hover.on_hover_text(specs::connection_line(&app.i18n, m));
    } else if cut {
        hover.on_hover_text(conn);
    }
    // Whose picture it has, or which one it makes one screen with.
    if let Some(what) = &relation {
        let g = truncated(ui, what, sub_font(), theme::accent(), rect.width());
        let at = pos2(badge.left(), conn_rect.bottom() + RELATION_GAP);
        ui.painter().galley(at, g, theme::accent());
    }
}

/// The mark and the name beside a header's number square, and the button that changes the
/// name in place; the new name once it's typed. `right`: where the row ends. A virtual
/// screen's header has it too.
pub(super) fn name_in_place(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    audience: bool,
    gone: bool,
    badge: Rect,
    right: f32,
) -> Option<String> {
    let left = badge.right() + BADGE_GAP;
    // As the tile's header: the ☐ / ★ just below the badge's top, the title's capitals
    // centred on it, in the same font.
    let marker = Rect::from_min_size(
        pos2(left, badge.top() + crate::views::canvas::MARKER_DROP),
        egui::Vec2::splat(theme::ICON_SMALL),
    );
    let color = if m.primary { theme::TEXT } else { theme::TEXT3 };
    crate::widgets::monitor_marker(ui, marker, m.primary, audience, color);
    let name = Name {
        id: egui::Id::unique(("nickname", &m.key)),
        shown: &specs::title(m),
        typed: m.nickname.as_deref().unwrap_or_default(),
        hint: &app.i18n.t("nickname-hint"),
        most: seraphim_core::settings::NICKNAME_MAX,
        color: if gone { theme::GONE } else { theme::TEXT },
    };
    let from = pos2(marker.right() + MARK_GAP, marker.center().y);
    typed_over(ui, app, &name, from, right)
}

/// A name in a header, that [`typed_over`] changes.
pub(super) struct Name<'a> {
    pub id: egui::Id,
    /// As it reads, and what typing starts from.
    pub shown: &'a str,
    pub typed: &'a str,
    /// In the field while it's empty.
    pub hint: &'a str,
    /// The most characters it may have.
    pub most: usize,
    pub color: egui::Color32,
}

/// A header's name from `from`, its left and the middle of its capitals, and the button that
/// changes it in place; the new one once it's typed, if it's another. `right`: where the row ends.
pub(super) fn typed_over(
    ui: &mut Ui,
    app: &SeraphimApp,
    name: &Name<'_>,
    from: egui::Pos2,
    right: f32,
) -> Option<String> {
    /// The button's side, its middle from the name's end, and the room both take.
    const BUTTON: f32 = 14.0;
    const BUTTON_AT: f32 = 13.0;
    const BUTTON_ROOM: f32 = 20.0;
    /// Kept clear after the field.
    const FIELD_CLEAR: f32 = 10.0;
    let title_font = theme::title();
    let cap = title_font.size * crate::widgets::CAP_HEIGHT;
    let mut renamed = None;
    let edit_id = name.id.with("edit");
    // What's typed, and what it was at first: the name may change meanwhile.
    let editing: Option<(String, String)> = ui.ctx().data(|d| d.get_temp(edit_id));
    let probe = ui
        .painter()
        .layout_no_wrap("0".into(), title_font.clone(), theme::TEXT);
    let title_top = from.y - cap / 2.0 - (crate::widgets::baseline(&probe) - cap);
    let line_h = probe.size().y;
    if let Some((mut buf, was)) = editing {
        // Edited in place: the same font, at the title's place, with no box around it.
        // Enter saves (empty, a display's goes back to the model), Esc cancels.
        let r = Rect::from_min_size(
            pos2(from.x, title_top),
            vec2(right - from.x - FIELD_CLEAR, line_h),
        );
        // A child Ui, so the header's height stays as allocated: `put` would move
        // the cursor back up to the box's bottom and the tabs over the subtitle.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        let resp = child.add_sized(
            r.size(),
            egui::TextEdit::singleline(&mut buf)
                .font(title_font)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .hint_text(name.hint)
                .char_limit(name.most),
        );
        // An underline shows it's being edited.
        ui.painter()
            .hline(r.x_range(), r.bottom(), Stroke::new(1.0, theme::accent()));
        if !resp.has_focus() && !resp.lost_focus() {
            resp.request_focus();
        }
        // Esc is taken here: the window the name is in would close by it too.
        let (enter, esc) = ui.input_mut(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if esc {
            ui.ctx().data_mut(|d| d.remove::<(String, String)>(edit_id));
        } else if enter || resp.lost_focus() {
            renamed = (buf != was).then_some(buf);
            ui.ctx().data_mut(|d| d.remove::<(String, String)>(edit_id));
        } else {
            ui.ctx().data_mut(|d| d.insert_temp(edit_id, (buf, was)));
        }
    } else {
        let tg = truncated(
            ui,
            name.shown,
            title_font,
            name.color,
            right - from.x - BUTTON_ROOM,
        );
        let title_rect = Rect::from_min_size(pos2(from.x, title_top), tg.size());
        let elided = tg.elided;
        ui.painter().galley(title_rect.min, tg, name.color);
        // Cut short: the whole name on hover.
        if elided {
            ui.interact(title_rect, name.id.with("whole"), Sense::hover())
                .on_hover_text(name.shown);
        }
        // Nickname button (Carbon text--wrap) right after the title, centred on its
        // capitals (as the marker is).
        let nb = Rect::from_center_size(
            pos2(title_rect.right() + BUTTON_AT, from.y),
            egui::Vec2::splat(BUTTON),
        );
        let resp = ui.interact(nb.expand(3.0), name.id.with("button"), Sense::click());
        Icon::TextWrap.paint(
            ui,
            nb,
            if resp.hovered() {
                theme::TEXT
            } else {
                theme::TEXT3
            },
        );
        if resp
            .on_hover_text(app.i18n.t("nickname-tip"))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            let current = name.typed.to_owned();
            let editing = (current.clone(), current);
            ui.ctx().data_mut(|d| d.insert_temp(edit_id, editing));
        }
    }
    renamed
}

/// Between the connection's line and the one that says what a display duplicates.
pub(super) const RELATION_GAP: f32 = 2.0;
/// The header's extra height for that line.
pub(super) const RELATION_H: f32 = 16.0;

/// "Duplicate of 2" or "Joined with 3"; `None` for a display on its own.
fn relation(app: &SeraphimApp, m: &Monitor, gone: bool) -> Option<String> {
    let says = |id: &str, n: u32| app.i18n.t_args(id, &[("n", n.into())]);
    let source = if gone {
        crate::views::canvas::gone_source(app, &m.key)
    } else {
        m.mirror_of
    };
    if let Some(n) = source {
        return Some(says("mirror-of", n));
    }
    let with = seraphim_core::join::join_of(&app.joins, &m.key)?.partner(&m.key)?;
    let with = app.monitors().iter().find(|o| &o.key == with)?;
    Some(says("joined-with", with.number))
}

/// A connected monitor's number badge, with the link's tip.
fn number_square(ui: &Ui, app: &SeraphimApp, m: &Monitor, badge: Rect) {
    let link = m.link();
    crate::widgets::number_badge(
        ui,
        badge,
        m.number,
        header_badge_font(),
        theme::accent(),
        theme::accent(),
        app.joined_left(&m.key),
    );
    if let Some(t) = crate::specs::link_label(&app.i18n, &link) {
        ui.interact(
            badge,
            egui::Id::unique(("inspector_badge", &m.key)),
            Sense::hover(),
        )
        .on_hover_text(t);
    }
}

/// The number square in the Inspector's and the Show panel's headers: as big as a
/// button, so the name and what it is have room between them.
pub(crate) const HEADER_BADGE: f32 = theme::BUTTON_H;

/// The number's font in a [`HEADER_BADGE`]: the tiles' badge font, scaled to its side.
pub(crate) fn header_badge_font() -> egui::FontId {
    egui::FontId::new(
        crate::views::canvas::BADGE_FONT * HEADER_BADGE / crate::views::canvas::BADGE,
        theme::semibold(),
    )
}

/// The header's small lines, as the tile's subtitle.
pub(crate) fn sub_font() -> egui::FontId {
    egui::FontId::proportional(11.0)
}

/// The header's height: the badge row and the connection line under it.
pub(super) const HEADER_H: f32 = 80.0;

/// Settings · Specs · PJLink (with a link after it while a projector lets Seraphim in), and Copy
/// on the first two, the projector's power button on the third.
fn tabs(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    // The first tab's label starts level with the header's number badge (its padding
    // reaches left of it).
    let mut x = row.left() + HEADER_INSET - TAB_PAD;
    for (tab, id) in [
        (InspectorTab::Settings, "tab-settings"),
        (InspectorTab::Specs, "tab-specs"),
        (InspectorTab::PjLink, "tab-pjlink"),
    ] {
        let g = ui
            .painter()
            .layout_no_wrap(app.i18n.t(id), theme::body(), theme::TEXT);
        // It answered, and took the password if it asks for one.
        let linked = tab == InspectorTab::PjLink
            && app
                .projector_address(&m.key)
                .and_then(|a| app.projector_status(a))
                .is_some_and(|s| {
                    s.report.is_some() && s.failure.as_ref().is_none_or(Failure::is_of_order)
                });
        let icon_w = if linked {
            theme::ICON_SMALL + TAB_ICON_GAP
        } else {
            0.0
        };
        let r = Rect::from_min_max(
            pos2(x, row.top()),
            pos2(x + g.size().x + icon_w + 2.0 * TAB_PAD, row.bottom()),
        );
        let resp = ui.interact(r, Id::unique(("inspector_tab", id)), Sense::click());
        let on = app.settings.ui.inspector_tab == tab;
        let color = if on || resp.hovered() {
            theme::TEXT
        } else {
            theme::TEXT3
        };
        ui.painter().galley(
            Align2::LEFT_CENTER
                .anchor_size(pos2(r.left() + TAB_PAD, r.center().y), g.size())
                .min,
            g,
            color,
        );
        if linked {
            let side = theme::ICON_SMALL;
            Icon::Link.paint(
                ui,
                Rect::from_min_size(
                    pos2(r.right() - TAB_PAD - side, r.center().y - side / 2.0),
                    egui::Vec2::splat(side),
                ),
                color,
            );
        }
        if on {
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.right_bottom()),
                CornerRadius::ZERO,
                theme::accent(),
            );
        }
        if resp.clicked() {
            out.push(Command::SetInspectorTab(tab));
        }
        x = r.right();
    }
    ui.painter()
        .hline(row.x_range(), row.bottom(), Stroke::new(1.0, theme::LINE));

    // On the PJLink tab, what the projector says: nothing to copy until it's connected.
    let tab = app.settings.ui.inspector_tab;
    let projector = (tab == InspectorTab::PjLink)
        .then(|| super::projector::export(app, m))
        .flatten();
    if tab != InspectorTab::PjLink || projector.is_some() {
        // Copy: the specs, or the settings as they're staged; an icon, as three tabs leave
        // no room for its word.
        let copy = app.i18n.t("copy");
        let tip = app.i18n.t(match tab {
            InspectorTab::Settings => "copy-settings-tip",
            InspectorTab::Specs => "copy-specs-tip",
            InspectorTab::PjLink => "copy-projector-tip",
        });
        // Its icon right under the header's power icon.
        let icon_x = row.right() - HEADER_INSET - theme::ICON / 2.0;
        let r = Rect::from_center_size(
            pos2(icon_x, row.top() + 20.0),
            egui::Vec2::splat(theme::BUTTON_H),
        );
        // Copies as Markdown in one click: a quiet button, no menu of formats. A check
        // mark and Copied for a moment after.
        let copied_key = Id::unique("inspector_copied");
        let now = ui.input(|i| i.time);
        let copied = ui
            .ctx()
            .data(|d| d.get_temp::<f64>(copied_key))
            .is_some_and(|t| now - t < COPIED_SECS);
        let (icon, copy) = if copied {
            (Icon::Checkmark, app.i18n.t("copied"))
        } else {
            (Icon::Copy, copy)
        };
        if copied {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_SECS));
        }
        let resp = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(r)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    Btn::new(icon, &copy)
                        .kind(crate::widgets::Kind::Quiet)
                        .flat()
                        .icon_only(true)
                        .tip(&tip)
                        .show(ui)
                },
            )
            .inner;
        if resp.clicked() {
            let text = match (tab, projector) {
                (_, Some(text)) => text,
                (InspectorTab::Settings, _) => {
                    // Overlaid with every monitor, so a duplicate finds its source.
                    let staged = app.staging.overlay(app.monitors());
                    let shown = staged.iter().find(|s| s.key == m.key).unwrap_or(m);
                    specs::settings_export(&app.i18n, shown, true)
                }
                _ => specs::export(&app.i18n, m, true),
            };
            out.push(Command::CopyText(text));
            ui.ctx().data_mut(|d| d.insert_temp(copied_key, now));
        }
    }
}

/// The matched line's dot's radius, as the number square's.
const MATCHED_DOT: f32 = 4.0;

/// The header's space from the panel's sides (the badge's left edge).
pub(crate) const HEADER_INSET: f32 = 14.0;
/// From the number square to the mark and what it is, and from the mark to the name:
/// the Show panel's header uses the same.
pub(crate) const BADGE_GAP: f32 = 10.0;
pub(crate) const MARK_GAP: f32 = 6.0;
/// A tab's padding either side of its label.
const TAB_PAD: f32 = 10.0;

/// Between the PJLink tab's label and its link icon.
const TAB_ICON_GAP: f32 = 5.0;

/// How long Copy says Copied, with a check mark, after a click.
const COPIED_SECS: f64 = 1.5;

/// Collapsible raw EDID hex with its own copy icon (mockup `.coll` + `.hex`).
fn raw_edid(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let id = Id::unique("raw_edid_open");
    let open = ui
        .memory(|mem| mem.data.get_temp::<bool>(id))
        .unwrap_or(false);
    let Some(raw) = &m.edid_raw else {
        kv_row(ui, &app.i18n.t("raw-edid-none"), "");
        return;
    };
    let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let chev = Rect::from_min_size(
        pos2(row.left(), row.center().y - 7.0),
        egui::Vec2::splat(14.0),
    );
    (if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    })
    .paint(ui, chev, theme::TEXT2);
    let heading = specs::edid_heading(&app.i18n, m);
    let g = truncated(
        ui,
        &heading,
        theme::body(),
        theme::TEXT2,
        row.width() - 60.0,
    );
    ui.painter().galley(
        pos2(chev.right() + 6.0, row.center().y - g.size().y / 2.0),
        g,
        theme::TEXT2,
    );
    let hex = hex_dump(raw);
    let copy_rect =
        Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 1.0), vec2(28.0, 26.0));
    let copy_clicked = ui
        .scope_builder(egui::UiBuilder::new().max_rect(copy_rect), |ui| {
            Btn::icon(Icon::Copy)
                .kind(Kind::Quiet)
                .flat()
                .tip(&app.i18n.t("copy"))
                .show(ui)
                .clicked()
        })
        .inner;
    if copy_clicked {
        out.push(Command::CopyText(hex.clone()));
    } else if resp.clicked() {
        ui.memory_mut(|mem| mem.data.insert_temp(id, !open));
    }
    if open {
        Frame::new()
            .fill(egui::Color32::from_rgb(0x1a, 0x1a, 0x1a))
            .stroke(Stroke::new(1.0, theme::LINE))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(hex)
                        .font(egui::FontId::monospace(11.0))
                        .color(theme::TEXT2),
                );
            });
    }
}

/// Physical Size (PLAN.md §1): diagonal in inches and width × height in cm, linked by
/// the panel's aspect ratio. Grey values are the EDID estimate; editing stores an override
/// that only changes how Seraphim draws the monitor. The reset icon goes back to EDID.
fn physical_size(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let overridden = m.size_override_mm.is_some();
    // Native orientation, so it doesn't swap when the monitor is rotated. With no size at
    // all, assume 96 dpi from the native mode so there's something to edit.
    let (w_mm, h_mm) = m.native_size_mm().unwrap_or_else(|| {
        let n = m.native_mode().unwrap_or(m.mode);
        let f = seraphim_core::layout::MM_PER_PX_96DPI;
        (f64::from(n.width) * f, f64::from(n.height) * f)
    });
    let aspect = if h_mm > 0.0 { w_mm / h_mm } else { 16.0 / 9.0 };
    let color = if overridden {
        theme::TEXT
    } else {
        theme::TEXT3
    };
    // Some(None) = back to EDID; Some(Some(size)) = new override.
    let mut change: Option<Option<(f64, f64)>> = None;

    // Each field takes what the size range allows (inches across, or cm per side).
    let (lo, hi) = (
        *seraphim_core::settings::SIZE_MM.start(),
        *seraphim_core::settings::SIZE_MM.end(),
    );
    let diag_range = (lo / 25.4)..=(hi * (1.0 + 1.0 / (aspect * aspect)).sqrt() / 25.4);
    let cm_range = (lo / 10.0)..=(hi / 10.0);
    let drag = |ui: &mut Ui, v: &mut f64, range: &std::ops::RangeInclusive<f64>| {
        ui.visuals_mut().override_text_color = Some(color);
        ui.add_sized(
            vec2(58.0, 24.0),
            egui::DragValue::new(v)
                .speed(0.1)
                .fixed_decimals(1)
                .range(range.clone()),
        )
        .changed()
    };
    let row = |ui: &mut Ui, label: &str| {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        ui.painter().text(
            pos2(r.left(), r.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::body(),
            theme::TEXT2,
        );
        r
    };
    let right = |r: Rect| {
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(egui::Layout::right_to_left(egui::Align::Center))
    };

    let r = row(ui, &t("k-diagonal-in"));
    ui.scope_builder(right(r), |ui| {
        // Right to left: the field, then (left of it) the reset to the reported size.
        let mut diag = (w_mm * w_mm + h_mm * h_mm).sqrt() / 25.4;
        if drag(ui, &mut diag, &diag_range) {
            // Same aspect ratio: w = d / √(1 + 1/a²), h = w / a.
            let w = diag * 25.4 / (1.0 + 1.0 / (aspect * aspect)).sqrt();
            change = Some(Some((w, w / aspect)));
        }
        if overridden {
            ui.add_space(4.0);
            let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            Icon::Reset.paint(
                ui,
                r.shrink(2.0),
                if resp.hovered() {
                    theme::TEXT
                } else {
                    theme::TEXT3
                },
            );
            if resp.on_hover_text(t("size-reset-tip")).clicked() {
                change = Some(None);
            }
        }
    });
    let r = row(ui, &t("k-width-height-cm"));
    ui.scope_builder(right(r), |ui| {
        let (mut w_cm, mut h_cm) = (w_mm / 10.0, h_mm / 10.0);
        if drag(ui, &mut h_cm, &cm_range) {
            change = Some(Some((h_cm * 10.0 * aspect, h_cm * 10.0)));
        }
        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        Icon::Link.paint(ui, r.shrink(2.0), theme::TEXT3);
        if drag(ui, &mut w_cm, &cm_range) {
            change = Some(Some((w_cm * 10.0, w_cm * 10.0 / aspect)));
        }
    });
    if let Some(size) = change {
        out.push(Command::SetPhysicalSize(m.key.clone(), size));
    }
}

/// The signal is YCbCr: often sent in the limited range (16–235), the usual cause of
/// washed-out projectors. Windows doesn't say whether RGB is sent limited, so an RGB
/// signal gets no note.
fn ycbcr_note(app: &SeraphimApp, m: &Monitor) -> Option<String> {
    use seraphim_core::model::ColorEncoding;
    matches!(
        m.color.encoding,
        Some(ColorEncoding::YCbCr444 | ColorEncoding::YCbCr422 | ColorEncoding::YCbCr420)
    )
    .then(|| app.i18n.t("color-ycbcr-note"))
}

/// [`edit_row`] for a connected monitor `m`: on one matched with a planned one, a staged
/// setting gets the matched line's dot after its label too.
fn staged_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    key: &str,
    changed: bool,
    add: impl FnOnce(&mut Ui),
) -> Rect {
    let label = edit_row(ui, key, changed, add);
    if changed && app.staging.matched_from(&m.key).is_some() {
        ui.painter().circle_filled(
            pos2(label.right() + 5.0 + MATCHED_DOT, label.center().y),
            MATCHED_DOT,
            theme::accent(),
        );
    }
    label
}

/// A settings row with a control at the right; the label turns accent when staged.
/// Where its label was drawn.
pub(crate) fn edit_row(ui: &mut Ui, key: &str, changed: bool, add: impl FnOnce(&mut Ui)) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let color = if changed {
        theme::accent()
    } else {
        theme::TEXT2
    };
    let label = ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        key,
        theme::body(),
        color,
    );
    let control = Rect::from_min_max(pos2(rect.left() + 110.0, rect.top()), rect.max);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(control)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
        add,
    );
    label
}

/// Mode: Duplicate (staged, applied with Apply) and Join With (Seraphim's own, at once),
/// then, for a joined pair, its Overlap, Fade and Seam Line.
fn mode_rows(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    use crate::views::edit;
    use seraphim_core::join;
    let i18n = &app.i18n;
    let Some(t) = app.staging.target(&m.key) else {
        return;
    };
    const W: f32 = crate::widgets::VALUE_W;
    let f = edit::fields(app, m, t);
    let label = staged_row(ui, app, m, &i18n.t("k-mirror"), f.mirror.changed, |ui| {
        if let Some(pick) = dropdown(ui, f.mirror.value, &f.mirror.options, W) {
            out.push(edit::stage_mirror(&f, m, pick));
        }
    });
    // What may go wrong with the duplicate picked (staged or applied), before Apply: a
    // warning sign by Duplicate, each problem a paragraph of its tooltip.
    if let Some(source) = t
        .mirror_of
        .as_ref()
        .and_then(|k| app.monitors().iter().find(|o| &o.key == k))
    {
        use seraphim_core::duplicate::Problem;
        let problems: Vec<String> = seraphim_core::duplicate::problems(source, m)
            .into_iter()
            .map(|p| {
                i18n.t(match p {
                    Problem::OtherAdapter => "dup-other-adapter",
                    Problem::ThroughUsb => "dup-through-usb",
                    Problem::Refresh => "dup-refresh",
                    Problem::Hdr => "dup-hdr",
                    Problem::Shape => "dup-shape",
                })
            })
            .collect();
        if !problems.is_empty() {
            warning_mark(ui, label, &problems.join("\n\n"), Sense::hover());
        }
    }
    // Join With: None, and the monitors that touch this one along a whole edge (by their
    // display numbers, as Duplicate lists them).
    let partner = join::join_of(&app.joins, &m.key)
        .and_then(|j| j.partner(&m.key))
        .and_then(|k| app.monitors().iter().find(|o| &o.key == k));
    let mut options: Vec<(Option<u32>, String)> = vec![(None, i18n.t("mirror-none"))];
    options.extend(
        app.monitors()
            .iter()
            .filter(|o| join::can_join(m, o).is_some())
            .map(|o| {
                (
                    Some(o.number),
                    format!("{} · {}", o.number, specs::title(o)),
                )
            }),
    );
    // A partner that no longer touches stays listed, so the join can still be split.
    if let Some(o) = partner
        && !options.iter().any(|(n, _)| *n == Some(o.number))
    {
        options.push((
            Some(o.number),
            format!("{} · {}", o.number, specs::title(o)),
        ));
    }
    let tip = if options.len() > 1 {
        i18n.t("join-tip")
    } else {
        i18n.t("join-none-tip")
    };
    edit_row(ui, &i18n.t("k-join"), false, |ui| {
        ui.add_enabled_ui(options.len() > 1, |ui| {
            if let Some(pick) = dropdown(ui, partner.map(|o| o.number), &options, W) {
                let with = pick.and_then(|n| {
                    app.monitors()
                        .iter()
                        .find(|o| o.number == n && o.mirror_of.is_none())
                        .map(|o| o.key.clone())
                });
                out.push(Command::Join(m.key.clone(), with));
            }
        })
        .response
        .on_hover_text(tip);
    });
    let (Some(span), Some(other)) = (app.span_of(&m.key), partner) else {
        return;
    };
    // Overlap (projectors that blend) or Gap (monitors' frames): pixels, or a percentage
    // of the two screens together. One value, so setting one clears the other.
    let max = join::max_overlap(m, other, span.axis);
    let o = span.overlap_px;
    let pct = span.overlap_pct();
    for (key, tip, amount, share, sign) in [
        ("k-overlap", "overlap-tip", o.max(0), pct.max(0.0), 1),
        ("k-gap", "gap-tip", (-o).max(0), (-pct).max(0.0), -1),
    ] {
        edit_row(ui, &i18n.t(key), false, |ui| {
            let mut pct = share;
            let pct_resp = ui
                .add_sized(
                    vec2(72.0, 28.0),
                    egui::DragValue::new(&mut pct)
                        .range(0.0..=50.0)
                        .speed(0.1)
                        .fixed_decimals(1)
                        .suffix(" %"),
                )
                .on_hover_text(i18n.t(tip));
            if pct_resp.changed() {
                let px = join::overlap_from_pct(m, other, span.axis, pct).min(max) as i32;
                out.push(Command::SetOverlap(m.key.clone(), sign * px));
            }
            let mut px = amount as u32;
            let px_resp = ui
                .add_sized(
                    vec2(84.0, 28.0),
                    egui::DragValue::new(&mut px)
                        .range(0..=max)
                        .speed(1.0)
                        .suffix(" px"),
                )
                .on_hover_text(i18n.t(tip));
            if px_resp.changed() {
                out.push(Command::SetOverlap(m.key.clone(), sign * px as i32));
            }
        });
    }
    // With an overlap or a gap: the desktop too (a shifted copy on the following screen).
    if o != 0 {
        let on = join::join_of(&app.joins, &m.key).is_some_and(|j| j.desktop);
        edit_row(ui, &i18n.t("k-desktop-overlap"), false, |ui| {
            let resp =
                crate::widgets::toggle(ui, on, true).on_hover_text(i18n.t("desktop-overlap-tip"));
            if resp.clicked() {
                out.push(Command::SetDesktopOverlap(m.key.clone(), !on));
            }
        });
    }
    if o > 0 {
        let on = join::join_of(&app.joins, &m.key).is_some_and(|j| j.fade);
        edit_row(ui, &i18n.t("k-seam-fade"), false, |ui| {
            let resp = crate::widgets::toggle(ui, on, true).on_hover_text(i18n.t("seam-fade-tip"));
            if resp.clicked() {
                out.push(Command::SetSeamFade(m.key.clone(), !on));
            }
        });
    }
    let seam = join::join_of(&app.joins, &m.key).is_some_and(|j| j.seam);
    edit_row(ui, &i18n.t("k-seam"), false, |ui| {
        let resp = crate::widgets::toggle(ui, seam, true).on_hover_text(i18n.t("seam-tip"));
        if resp.clicked() {
            out.push(Command::SetSeam(m.key.clone(), !seam));
        }
    });
}

/// A planned display's Match With: the connected displays the setup doesn't have yet,
/// one of which takes its place (in the Queue until Apply).
fn match_with(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    const W: f32 = crate::widgets::VALUE_W;
    let i18n = &app.i18n;
    let by = app.settings.profiles.match_by;
    let free: Vec<(seraphim_core::model::MonitorKey, String)> = app
        .active_profile()
        .map(|p| {
            seraphim_core::profiles::match_monitors(p, app.monitors(), by)
                .extra
                .iter()
                .map(|&i| &app.monitors()[i])
                .filter(|c| c.mirror_of.is_none() && app.staging.matched_from(&c.key).is_none())
                .map(|c| (c.key.clone(), format!("{} · {}", c.number, specs::title(c))))
                .collect()
        })
        .unwrap_or_default();
    if free.is_empty() || app.read_only() {
        kv_row(ui, &i18n.t("k-match"), &i18n.t("match-none"));
        return;
    }
    // Index 0 is the prompt; the displays follow it.
    let mut options = vec![(0usize, i18n.t("match-pick"))];
    options.extend(
        free.iter()
            .enumerate()
            .map(|(i, (_, l))| (i + 1, l.clone())),
    );
    edit_row(ui, &i18n.t("k-match"), false, |ui| {
        if let Some(i) = dropdown(ui, 0usize, &options, W)
            && let Some((real, _)) = i.checked_sub(1).and_then(|i| free.get(i))
        {
            out.push(Command::MatchPlanned(m.key.clone(), real.clone()));
        }
    });
}

/// Display section with dropdowns that stage changes (PLAN.md §1 Editing): resolution,
/// refresh rate, orientation, scale.
fn display_editor(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    use crate::views::edit;
    use seraphim_core::model::format_hz;
    let i18n = &app.i18n;
    let Some(t) = app.staging.target(&m.key) else {
        return;
    };
    const W: f32 = crate::widgets::VALUE_W;
    let f = edit::fields(app, m, t);

    // The staged resolution in semibold when it's the panel's native one.
    let (w, h) = f.resolution.value;
    let native = m.is_native(t.rotation, w, h);
    staged_row(
        ui,
        app,
        m,
        &i18n.t("k-resolution"),
        f.resolution.changed,
        |ui| {
            if let Some(r) = crate::widgets::dropdown_strong(
                ui,
                f.resolution.value,
                &f.resolution.options,
                W,
                native,
            ) {
                out.push(edit::stage_resolution(m, t, r));
            }
        },
    );
    staged_row(
        ui,
        app,
        m,
        &i18n.t("k-refresh-rate"),
        f.refresh.changed,
        |ui| {
            if let Some(r) = dropdown(ui, f.refresh.value, &f.refresh.options, W) {
                out.push(edit::stage_refresh(m, t, r));
            }
        },
    );
    if let Some(n) = m.native_mode() {
        kv_row_native(
            ui,
            // Marked as the dropdowns mark the native resolution and rate.
            &format!("{} {}", edit::NATIVE_MARK, i18n.t("k-native-mode")),
            &format!("{} × {} @ {}", n.width, n.height, format_hz(n.refresh_mhz)),
        );
    }
    staged_row(
        ui,
        app,
        m,
        &i18n.t("k-orientation"),
        f.rotation.changed,
        |ui| {
            if let Some(r) = dropdown(ui, f.rotation.value, &f.rotation.options, W) {
                out.push(Command::StageRotation(m.key.clone(), r));
            }
        },
    );
    // Scale: a dropdown of the steps Windows offers this display at the staged
    // resolution; just the value when it didn't say (or the scale is a custom one).
    let staged_scale = t.scale_pct.or(m.scale_pct);
    let choices = app.staging.scale_choices(&m.key);
    match staged_scale.filter(|_| !choices.is_empty()) {
        Some(current) => {
            let options: Vec<(u16, String)> = choices
                .iter()
                .map(|&p| (p, seraphim_core::model::percent(p)))
                .collect();
            staged_row(
                ui,
                app,
                m,
                &i18n.t("k-scale"),
                t.scale_pct != m.scale_pct,
                |ui| {
                    if let Some(p) = dropdown(ui, current, &options, W) {
                        out.push(Command::StageScale(m.key.clone(), p));
                    }
                },
            );
        }
        None => {
            kv_row_strong(
                ui,
                &i18n.t("k-scale"),
                &m.scale_pct
                    .map_or_else(|| i18n.t("unknown"), seraphim_core::model::percent),
                false,
            )
            .on_hover_text(i18n.t("scale-fixed-tip"));
        }
    }
}

/// Primary Display and Audience Screen, as toggles: what the ★ / ☐ before the title and
/// its long press or double-click do, here in plain sight. A monitor that isn't connected
/// (`gone`) can't be made the primary.
fn role_rows(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, gone: bool, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("sec-role"));
    // Primary, as staged: switched on here (one monitor always is; a duplicate can't
    // be). Switched off, the primary passes to the other monitor when there are just
    // two; with more, another is made primary instead.
    let primary = app.staging.target(&m.key).map_or(m.primary, |s| s.primary);
    let others: Vec<&seraphim_core::staging::MonitorSetup> = app
        .staging
        .targets()
        .iter()
        .filter(|o| o.key != m.key && o.mirror_of.is_none())
        .collect();
    let hand_over = (primary && others.len() == 1).then(|| others[0].key.clone());
    let can =
        (!primary || hand_over.is_some()) && m.mirror_of.is_none() && !gone && !app.read_only();
    staged_row(ui, app, m, &t("k-primary"), primary != m.primary, |ui| {
        let resp = crate::widgets::toggle(ui, primary, can).on_hover_text(t(
            match (primary, hand_over.is_some()) {
                (true, true) => "primary-toggle-pass-tip",
                (true, false) => "primary-toggle-on-tip",
                (false, _) => "primary-toggle-tip",
            },
        ));
        if can && resp.clicked() {
            out.push(Command::StagePrimary(
                hand_over.unwrap_or_else(|| m.key.clone()),
            ));
        }
    });
    audience_row(ui, app, &m.key, out);
    ui.add_space(8.0);
}

/// Whether the audience sees this screen.
pub(super) fn audience_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    key: &seraphim_core::model::MonitorKey,
    out: &mut Vec<Command>,
) {
    let audience = app.is_audience(key);
    edit_row(ui, &app.i18n.t("k-audience"), false, |ui| {
        let resp = crate::widgets::toggle(ui, audience, true)
            .on_hover_text(app.i18n.t("audience-toggle-tip"));
        if resp.clicked() {
            out.push(Command::ToggleAudience(key.clone()));
        }
    });
}

/// HDR on/off, staged.
fn hdr_row(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, label: &str, out: &mut Vec<Command>) {
    let Some(on) = app.staging.target(&m.key).and_then(|t| t.hdr) else {
        // Windows' "HDR video" (Stream HDR Video) is something else: HDR video played,
        // turned into SDR on a screen that can't show HDR.
        kv_row(ui, label, &app.i18n.t("not-supported"))
            .on_hover_text(app.i18n.t("hdr-not-supported-tip"));
        return;
    };
    staged_row(ui, app, m, label, on != m.color.hdr_enabled, |ui| {
        if crate::widgets::toggle(ui, on, true).clicked() {
            out.push(Command::StageHdr(m.key.clone(), !on));
        }
    });
}

/// Monitor section: brightness, contrast and input over DDC/CI. Brightness and contrast
/// can be dragged in builds with Apply; elsewhere they're read-only.
fn monitor_hardware(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let i18n = &app.i18n;
    caps_heading(ui, &i18n.t("sec-monitor-hw"));
    if let Some(why) = app.ddc_blocked(m) {
        ddc_off(ui, app, m, why, out);
        ui.add_space(8.0);
        return;
    }
    let Some(d) = app.ddc_of(m) else {
        kv_row(ui, &i18n.t("k-ddc"), &i18n.t("ddc-none")).on_hover_text(i18n.t("ddc-none-tip"));
        ui.add_space(8.0);
        return;
    };
    let writable = cfg!(feature = "apply");
    let tip = if writable {
        i18n.t("ddc-write-tip")
    } else {
        i18n.t("ddc-readonly-tip")
    };
    for (key, code, v) in [
        ("k-brightness", 0x10u8, d.brightness),
        ("k-contrast", 0x12u8, d.contrast),
    ] {
        let label = i18n.t(key);
        match v {
            Some(v) => {
                if let Some(pct) = meter_row(ui, &label, v.percent(), &tip, writable) {
                    #[cfg(feature = "apply")]
                    out.push(Command::SetDdc(m.key.clone(), code, pct));
                    #[cfg(not(feature = "apply"))]
                    let _ = (code, pct, &out);
                }
            }
            None => {
                kv_row(ui, &label, "—");
            }
        }
    }
    // The input: a choice of those the monitor lists (switched over DDC/CI), else what
    // it says it's on.
    let input = d
        .input
        .map_or_else(|| "—".to_owned(), |v| input_label(i18n, v));
    match d.input.filter(|_| writable && d.inputs.len() > 1) {
        Some(current) => {
            let mut options: Vec<(u16, String)> = d
                .inputs
                .iter()
                .map(|&v| (v, input_label(i18n, v)))
                .collect();
            if !d.inputs.contains(&current) {
                options.insert(0, (current, input));
            }
            if let Some(v) = choice_row(
                ui,
                &i18n.t("k-input"),
                current,
                &options,
                &i18n.t("input-tip"),
            ) {
                out.push(Command::SetDdcChoice(
                    m.key.clone(),
                    seraphim_core::ddc::INPUT_VCP,
                    v,
                ));
            }
        }
        None => {
            let resp = kv_row(ui, &i18n.t("k-input"), &input);
            if !d.inputs.is_empty() {
                let list: Vec<String> = d.inputs.iter().map(|&v| input_label(i18n, v)).collect();
                resp.on_hover_text(i18n.t_args("inputs-tip", &[("list", list.join(", ").into())]));
            }
        }
    }
    // The power mode: On, Standby, Suspend, Off (those the monitor lists).
    if let Some(current) = d.power.filter(|_| app.projector_address(&m.key).is_none()) {
        let label = |v: u16| {
            seraphim_core::ddc::power_name(v).map_or_else(|| format!("0x{v:02X}"), |id| i18n.t(id))
        };
        if writable {
            let mut options: Vec<(u16, String)> = seraphim_core::ddc::power_choices(&d.power_modes)
                .into_iter()
                .map(|v| (v, label(v)))
                .collect();
            if !options.iter().any(|(v, _)| *v == current) {
                options.push((current, label(current)));
            }
            if let Some(v) = choice_row(
                ui,
                &i18n.t("k-power"),
                current,
                &options,
                &i18n.t("power-tip"),
            ) {
                out.push(Command::SetDdcChoice(
                    m.key.clone(),
                    seraphim_core::ddc::POWER_VCP,
                    v,
                ));
            }
        } else {
            kv_row(ui, &i18n.t("k-power"), &label(current));
        }
    }
    ui.add_space(8.0);
}

/// DDC/CI turned off for this display: why, and turning it on again where that can help.
fn ddc_off(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    why: seraphim_core::ddc_guard::Blocked,
    out: &mut Vec<Command>,
) {
    use seraphim_core::ddc_guard::Blocked;
    let i18n = &app.i18n;
    kv_row(ui, &i18n.t("k-ddc"), &i18n.t("ddc-off"));
    let text = i18n.t(match why {
        Blocked::Known => "ddc-off-known",
        Blocked::WentDown => "ddc-off-went-down",
    });
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(theme::small())
                .color(theme::TEXT3),
        )
        .wrap(),
    );
    if why == Blocked::WentDown {
        ui.add_space(6.0);
        if Btn::text(&i18n.t("ddc-turn-on")).show(ui).clicked() {
            out.push(Command::TurnOnDdc(m.key.clone()));
        }
    }
}

/// A row with a label and a dropdown of `options` at its right, as the display editor's;
/// returns the value newly picked.
fn choice_row(
    ui: &mut Ui,
    key: &str,
    current: u16,
    options: &[(u16, String)],
    tip: &str,
) -> Option<u16> {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        key,
        theme::body(),
        theme::TEXT2,
    );
    resp.on_hover_text(tip);
    let at = Rect::from_min_max(pos2(rect.left() + CHOICE_X, rect.top()), rect.max);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(at)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    crate::widgets::dropdown(&mut child, current, options, at.width())
}

/// Where a [`choice_row`]'s dropdown starts, from the row's left: as the meters' bars.
const CHOICE_X: f32 = 110.0;

/// "DisplayPort 1", or the raw value for unknown inputs.
pub fn input_label(i18n: &crate::i18n::I18n, v: u16) -> String {
    match seraphim_core::ddc::input_name(v) {
        Some((id, n)) => format!("{} {n}", i18n.t(id)),
        None => format!("0x{v:02X}"),
    }
}

/// A level: label, a thin bar and the percentage. `writable`: dragging or clicking the
/// bar sets it, returning the new percentage.
fn meter_row(ui: &mut Ui, key: &str, pct: u8, tip: &str, writable: bool) -> Option<u8> {
    let sense = if writable {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), sense);
    let p = ui.painter();
    p.text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        key,
        theme::body(),
        theme::TEXT2,
    );
    p.text(
        pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        seraphim_core::model::percent(pct),
        theme::body(),
        theme::TEXT,
    );
    let bar = Rect::from_min_max(
        pos2(rect.left() + 110.0, rect.center().y - 2.0),
        pos2(rect.right() - 48.0, rect.center().y + 2.0),
    );
    if bar.width() > 10.0 {
        p.rect_filled(bar, CornerRadius::same(2), theme::LINE2);
        let fill = Rect::from_min_size(
            bar.min,
            vec2(bar.width() * f32::from(pct) / 100.0, bar.height()),
        );
        let color = if writable {
            theme::accent()
        } else {
            theme::TEXT3
        };
        p.rect_filled(fill, CornerRadius::same(2), color);
    }
    let resp = resp.on_hover_text(tip);
    if !writable || bar.width() <= 10.0 {
        return None;
    }
    let pos = resp
        .interact_pointer_pos()
        .filter(|_| resp.dragged() || resp.clicked())?;
    let v = ((pos.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
    let new = (v * 100.0).round() as u8;
    (new != pct).then_some(new)
}
