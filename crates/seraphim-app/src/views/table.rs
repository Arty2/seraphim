//! The Tabular view (mockups 03, 13e, 13h): one row per monitor, one column per spec,
//! with the Audio bar above the bottom bar. The last row adds a planned display. Over the
//! table's bottom corners: how the displays are laid out (a click selects one and brings its
//! row into view, a double-click goes to the canvas) and the Inspector's toggle. The current
//! profile's monitors that aren't
//! connected follow, dimmed, with what's known of them: a dashed square with the button
//! that takes them out of the profile where the number goes, and their screen's eye and
//! Show square, set up for when they're back. Rows show the staged setup; resolution,
//! refresh, orientation, HDR, mirror and primary cells stage edits. Thumbnails are live at
//! 1 fps; brightness and
//! contrast fill in with DDC/CI in M4; the blackout column arrives with blackout in M6.

use egui::{
    Align, Align2, CentralPanel, Color32, CornerRadius, Frame, Layout, Rect, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use egui_extras::{Column, TableBuilder, TableRow};
use seraphim_core::model::{Monitor, MonitorKey, format_hz};

use crate::app::{Command, Displays, SeraphimApp};
use crate::icons::Icon;
use crate::{specs, theme, views};

/// Row and header heights: compact rows, room for a thumbnail and a dropdown.
const ROW_H: f32 = 44.0;
const HEADER_H: f32 = 34.0;
/// The number column.
const NUMBER_COL: f32 = 40.0;
/// The thumbnail column, and the largest thumbnail in it.
const THUMB_COL: f32 = 72.0;
const THUMB_MAX: egui::Vec2 = egui::vec2(52.0, 30.0);
const SELECTED_ROW: Color32 = Color32::from_rgb(0x22, 0x28, 0x31);

/// A column header: text, an icon, or the copy-all button.
enum Head {
    Text(String),
    Icon(Icon, String),
    /// The last column's title, with the copy-all button at its right end.
    TextAndCopyAll(String),
    Blank,
}

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let audio = app
        .audio_state
        .as_ref()
        .filter(|s| s.default_output().is_some());
    views::audio::bar(ui, app, audio, out);
    CentralPanel::no_frame()
        .frame(Frame::new().fill(theme::BG))
        .show(ui, |ui| {
            let area = ui.max_rect();
            let message = match &app.displays {
                Displays::Reading => Some(app.i18n.t("canvas-reading")),
                Displays::Failed(e) => Some(
                    app.i18n
                        .t_args("canvas-error", &[("error", e.clone().into())]),
                ),
                Displays::Ready(m) if m.is_empty() => Some(app.i18n.t("canvas-none")),
                Displays::Ready(_) => None,
            };
            if let Some(text) = message {
                ui.painter().text(
                    ui.max_rect().center(),
                    Align2::CENTER_CENTER,
                    text,
                    theme::body(),
                    theme::TEXT3,
                );
                inspector_corner(ui, app, area, out);
                return;
            }
            // Sideways scrolling when the columns don't fit (the table doesn't scroll by
            // itself: its own scroll area would clip the rows to the window's width).
            egui::ScrollArea::both()
                .id_salt("table_sideways")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    table(ui, app, out);
                    add_row(ui, app, out);
                    // Scrolled to the end, no row stays under the corners.
                    ui.add_space(LAYOUT.y + 2.0 * CORNER_BOTTOM);
                });
            layout_corner(ui, app, area, out);
            inspector_corner(ui, app, area, out);
        });
}

/// The small layout's box over the table's bottom left, points: room for three screens side
/// by side with their numbers, and beside it for the Inspector's toggle in the narrowest
/// table (`CANVAS_MIN` in `app/min_size.rs`).
const LAYOUT: egui::Vec2 = egui::vec2(188.0, 94.0);
/// Its padding round the screens.
const LAYOUT_PAD: f32 = 9.0;
/// The smallest screen in it that gets its number, points: the number's own size.
const LAYOUT_NUMBER_MIN: egui::Vec2 = egui::vec2(12.0, 12.0);
/// How far what floats over the table's bottom corners sits above the Audio bar.
const CORNER_BOTTOM: f32 = views::canvas::CORNER;

/// Egui memory key of the display whose row is to be scrolled into view ([`reveal`]).
const REVEAL_KEY: &str = "table_reveal";

/// Scrolls the table to `key`'s row when it's next drawn.
pub fn reveal(ctx: &egui::Context, key: &MonitorKey) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(REVEAL_KEY), key.clone()));
    ctx.request_repaint();
}

/// The Inspector's toggle over the table's bottom right, above the Audio bar's Mute.
fn inspector_corner(ui: &mut Ui, app: &SeraphimApp, area: Rect, out: &mut Vec<Command>) {
    let at = Rect::from_min_size(
        area.right_bottom()
            - vec2(
                f32::from(views::audio::BAR_MARGIN) + theme::BUTTON_H,
                CORNER_BOTTOM + theme::BUTTON_H,
            ),
        egui::Vec2::splat(theme::BUTTON_H),
    );
    // Solid under it: a lit button is see-through, and rows pass below.
    ui.painter()
        .rect_filled(at, CornerRadius::same(theme::BUTTON_RADIUS), theme::BG);
    views::canvas::inspector_button(ui, app, at, out);
}

/// How the displays are laid out, over the table's bottom left: the selected one in the
/// accent, those not connected dashed. A click selects a display and brings its row into
/// view; a double-click goes to the canvas, where they can be moved.
fn layout_corner(ui: &mut Ui, app: &SeraphimApp, area: Rect, out: &mut Vec<Command>) {
    let displays = app.staged_rects();
    if displays.is_empty() {
        return;
    }
    let at = Rect::from_min_size(
        pos2(
            area.left() + f32::from(views::audio::BAR_MARGIN),
            area.bottom() - CORNER_BOTTOM - LAYOUT.y,
        ),
        LAYOUT,
    );
    let radius = CornerRadius::same(theme::BUTTON_RADIUS);
    ui.painter().rect_filled(at, radius, theme::BG);
    ui.painter().rect_stroke(
        at,
        radius,
        Stroke::new(1.0, theme::LINE),
        StrokeKind::Inside,
    );
    // The whole box takes clicks, so none reach the rows under it.
    let id = egui::Id::unique("table_layout");
    let whole = ui
        .interact(at, id, Sense::click())
        .on_hover_text(app.i18n.t("table-layout-tip"));
    let mut to_canvas = whole.double_clicked();
    let screens: Vec<crate::widgets::MiniScreen> = displays
        .iter()
        .map(|(key, rect, connected)| crate::widgets::MiniScreen {
            rect: *rect,
            lit: app.selected.as_ref() == Some(key),
            missing: !connected,
        })
        .collect();
    let drawn = crate::widgets::mini_layout(ui, &screens, at.shrink(LAYOUT_PAD));
    for ((key, _, _), (r, screen)) in displays.iter().zip(drawn.into_iter().zip(&screens)) {
        let resp = ui
            .interact(r, id.with(key), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if screen.lit {
            ui.painter().rect_filled(
                r,
                CornerRadius::same(2),
                theme::accent().gamma_multiply(0.2),
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(
                r,
                CornerRadius::same(2),
                Color32::from_white_alpha(HOVER_ALPHA),
            );
        }
        let monitor = app.monitors().iter().find(|m| &m.key == key);
        if let Some(m) = monitor
            && r.width() >= LAYOUT_NUMBER_MIN.x
            && r.height() >= LAYOUT_NUMBER_MIN.y
        {
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                m.number,
                egui::FontId::new(11.0, theme::semibold()),
                if screen.lit {
                    theme::accent()
                } else {
                    theme::TEXT2
                },
            );
        }
        let name = match monitor {
            Some(m) => format!("{} · {}", m.number, specs::title(m)),
            None => app.disconnected_title(key).unwrap_or_default(),
        };
        let resp = resp.on_hover_text(format!("{name}\n{}", app.i18n.t("table-layout-tip")));
        if resp.clicked() {
            out.push(Command::Select(key.clone()));
            reveal(ui.ctx(), key);
        }
        to_canvas |= resp.double_clicked();
    }
    if to_canvas {
        out.push(Command::ToggleView);
        // To move displays there, its Inspector has to be open: closed, it's read-only.
        if !app.settings.ui.inspector {
            out.push(Command::ToggleInspector);
        }
    }
}

/// How much a display in the small layout lightens under the pointer (of 255).
const HOVER_ALPHA: u8 = 16;

/// The table's last row: + where the numbers are, adding a planned display to the current
/// setup (with none, today's displays are saved as one first).
fn add_row(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    // As wide as the rows above, at least what's in view.
    let w = ui.min_rect().width().max(ui.clip_rect().width());
    let (r, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
    let hot = resp.hovered();
    if hot {
        ui.painter()
            .rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x24, 0x24, 0x24));
    }
    let color = if hot { theme::TEXT } else { theme::TEXT2 };
    let badge = Rect::from_center_size(
        pos2(r.left() + NUMBER_COL / 2.0, r.center().y),
        egui::Vec2::splat(26.0),
    );
    views::canvas::dashed_rect(ui, badge, theme::TEXT3);
    Icon::Add.paint(
        ui,
        Rect::from_center_size(badge.center(), egui::Vec2::splat(16.0)),
        color,
    );
    ui.painter().text(
        pos2(r.left() + NUMBER_COL + 7.0, r.center().y),
        Align2::LEFT_CENTER,
        app.i18n.t("add-planned"),
        theme::body(),
        color,
    );
    if resp
        .on_hover_text(app.i18n.t("add-planned-tip"))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.push(Command::AddPlanned);
    }
}

fn table(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| Head::Text(app.i18n.t(id));
    let monitors = app.monitors();
    // Rows show the staged setup; edits stage more.
    let staged = app.staging.overlay(monitors);
    let time = ui.input(|i| i.time);
    ui.style_mut().visuals.selection.bg_fill = SELECTED_ROW;
    ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x24, 0x24, 0x24);
    ui.spacing_mut().item_spacing.x = 0.0;
    // Each row's edit fields, built once per frame for both the widths and the cells.
    let fields: Vec<Option<views::edit::Fields>> = monitors
        .iter()
        .zip(&staged)
        .map(|(n, m)| {
            app.staging
                .target(&m.key)
                .map(|t| views::edit::fields(app, n, t))
        })
        .collect();
    let widths = column_widths(ui, app, &staged, &fields);
    // The profile's monitors that aren't connected, after the others.
    let gone = app.stand_ins();
    // Rows in the clicked column's order (ID order until one is clicked; not saved).
    let sort_id = egui::Id::unique("table_sort");
    let sort: Option<(usize, bool)> = ui.data(|d| d.get_temp(sort_id)).flatten();
    let mut order: Vec<usize> = (0..monitors.len()).collect();
    order.sort_by_key(|&i| monitors[i].number);
    if let Some((col, ascending)) = sort {
        order.sort_by(|&a, &b| {
            // By what's set now, not what's queued: a row doesn't jump while it's edited.
            let o = sort_key(&monitors[a], col).cmp(&sort_key(&monitors[b], col));
            if ascending { o } else { o.reverse() }
        });
    }
    // A display picked in the small layout, or just added: its row into view, above the
    // corners. Worked out from its place: a row out of view isn't drawn, so can't ask.
    let reveal_id = egui::Id::unique(REVEAL_KEY);
    if let Some(key) = ui.data(|d| d.get_temp::<MonitorKey>(reveal_id)) {
        ui.data_mut(|d| d.remove::<MonitorKey>(reveal_id));
        let row = order
            .iter()
            .position(|&i| monitors[i].key == key)
            .or_else(|| {
                let i = gone.iter().position(|m| m.key == key)?;
                Some(monitors.len() + i)
            });
        if let Some(row) = row {
            let step = ROW_H + ui.spacing().item_spacing.y;
            let top = ui.cursor().top() + HEADER_H + row as f32 * step;
            // Only down or up: the columns stay where they are.
            let x = ui.clip_rect().x_range();
            let bottom = top + ROW_H + LAYOUT.y + 2.0 * CORNER_BOTTOM;
            ui.scroll_to_rect(Rect::from_x_y_ranges(x, top..=bottom), None);
        }
    }
    let mut clicked_sort = None;

    let headers = [
        // The number first, then the mark (primary and audience, as on the canvas), the
        // preview, the blackout eye and the square of what the screen shows.
        Head::Text(app.i18n.t("col-id")),
        Head::Icon(Icon::Events, app.i18n.t("col-audience")),
        Head::Icon(Icon::Image, app.i18n.t("preview")),
        Head::Blank,
        Head::Blank,
        t("col-name"),
        t("col-mirror"),
        t("col-model"),
        t("col-brand"),
        t("col-size"),
        t("col-resolution"),
        t("col-refresh"),
        t("col-scale"),
        t("col-orientation"),
        t("col-hdr"),
        t("col-bit-depth"),
        Head::Icon(Icon::Light, app.i18n.t("col-brightness")),
        Head::Icon(Icon::Contrast, app.i18n.t("col-contrast")),
        t("col-port"),
        t("col-graphics-card"),
        Head::TextAndCopyAll(app.i18n.t("col-sound")),
    ];
    let mut builder = TableBuilder::new(ui)
        .vscroll(false)
        .striped(false)
        .sense(Sense::click())
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::exact(NUMBER_COL))
        .column(Column::exact(30.0))
        .column(Column::exact(THUMB_COL))
        .column(Column::exact(34.0))
        .column(Column::exact(38.0));
    for i in 5..headers.len() - 1 {
        builder = builder.column(match i {
            // The name gets the room; the model (often the name again) less.
            NAME_COL => Column::auto().at_least(NAME_MIN).clip(true),
            MODEL_COL => Column::auto().at_least(36.0).at_most(MODEL_MAX).clip(true),
            _ => Column::auto().at_least(36.0).clip(true),
        });
    }
    // Clipped: its header's Copy All fills the column, and an unclipped remainder column
    // keeps the widest its cells ever were, so it grew a little on every repaint (a
    // sideways scroll bar that lengthened as the mouse moved).
    builder = builder.column(Column::remainder().at_least(56.0).clip(true));

    builder
        .header(HEADER_H, |mut row| {
            for (i, h) in headers.iter().enumerate() {
                row.col(|ui| {
                    let arrow = sortable(i).then(|| sort.filter(|(c, _)| *c == i).map(|(_, a)| a));
                    if header_cell(ui, app, h, arrow, out) {
                        clicked_sort = Some(i);
                    }
                });
            }
        })
        .body(|body| {
            body.rows(ROW_H, monitors.len() + gone.len(), |mut row| {
                if let Some(m) = row.index().checked_sub(monitors.len()).map(|i| &gone[i]) {
                    row.set_selected(app.selected.as_ref() == Some(&m.key));
                    let edit = RowEdit {
                        fields: None,
                        widths: &widths,
                    };
                    cells(&mut row, app, m, m, edit, time, out);
                    if row.response().clicked() {
                        out.push(Command::Select(m.key.clone()));
                    }
                    return;
                }
                let i = order[row.index()];
                let now = &monitors[i];
                let m = &staged[i];
                row.set_selected(app.selected.as_ref() == Some(&m.key));
                let f = fields[i].as_ref();
                let edit = RowEdit {
                    fields: f,
                    widths: &widths,
                };
                cells(&mut row, app, now, m, edit, time, out);
                if row.response().clicked() {
                    out.push(Command::Select(m.key.clone()));
                }
            });
        });
    // A click on a header sorts by it; again, the other way round.
    if let Some(col) = clicked_sort {
        let next = match sort {
            Some((c, ascending)) if c == col => Some((col, !ascending)),
            _ => Some((col, true)),
        };
        ui.data_mut(|d| d.insert_temp(sort_id, next));
    }
}

/// The Name and Model columns (by place among the headers).
const NAME_COL: usize = 5;
const MODEL_COL: usize = 7;
const NAME_MIN: f32 = 150.0;
const MODEL_MAX: f32 = 120.0;

/// The columns a click can sort by.
fn sortable(col: usize) -> bool {
    matches!(col, 0 | NAME_COL | MODEL_COL | 8 | 10 | 11 | 12 | 19)
}

/// What a row sorts by in column `col`: a number, else lowercase text.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Number(u64),
    Text(String),
}

fn sort_key(m: &Monitor, col: usize) -> SortKey {
    let text = |s: String| SortKey::Text(s.to_lowercase());
    match col {
        NAME_COL => text(crate::specs::title(m)),
        MODEL_COL => text(m.model()),
        8 => text(m.brand()),
        10 => SortKey::Number(u64::from(m.mode.width) * u64::from(m.mode.height)),
        11 => SortKey::Number(u64::from(m.mode.refresh_mhz)),
        12 => SortKey::Number(u64::from(m.scale_pct.unwrap_or(0))),
        19 => text(m.adapter_name.clone().unwrap_or_default()),
        _ => SortKey::Number(u64::from(m.number)),
    }
}

/// A header cell. `sort` is `Some` for a column a click sorts by, holding the direction
/// when the rows are sorted by it (true: ascending). Returns whether it was clicked to
/// sort.
fn header_cell(
    ui: &mut Ui,
    app: &SeraphimApp,
    h: &Head,
    sort: Option<Option<bool>>,
    out: &mut Vec<Command>,
) -> bool {
    let mut clicked = false;
    ui.add_space(7.0);
    match h {
        Head::Text(s) => {
            let arrow = match sort.flatten() {
                Some(true) => " ▲",
                Some(false) => " ▼",
                None => "",
            };
            let color = if sort.flatten().is_some() {
                theme::TEXT
            } else {
                theme::TEXT3
            };
            let label = egui::Label::new(
                egui::RichText::new(format!("{s}{arrow}"))
                    .font(egui::FontId::proportional(12.5))
                    .color(color),
            )
            .selectable(false);
            if sort.is_some() {
                let resp = ui
                    .add(label.sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(app.i18n.t("sort-tip"));
                clicked = resp.clicked();
            } else {
                ui.add(label);
            }
        }
        Head::Icon(icon, tip) => {
            let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            icon.paint(ui, r, theme::TEXT3);
            resp.on_hover_text(tip);
        }
        Head::TextAndCopyAll(text) => {
            ui.label(
                egui::RichText::new(text)
                    .font(egui::FontId::proportional(12.5))
                    .color(theme::TEXT3),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                copy_all(ui, app, out);
            });
        }
        Head::Blank => {}
    }
    ui.add_space(7.0);
    clicked
}

/// Copies every monitor's specs (Text or Markdown).
fn copy_all(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let color = if resp.hovered() {
        theme::TEXT
    } else {
        theme::TEXT3
    };
    Icon::Copy.paint(
        ui,
        Rect::from_center_size(r.center(), vec2(16.0, 16.0)),
        color,
    );
    let resp = resp.on_hover_text(app.i18n.t("copy-all-tip"));
    if let Some(markdown) = crate::widgets::copy_format_menu(
        &resp,
        &app.i18n.t("copy-as-text"),
        &app.i18n.t("copy-as-markdown"),
    ) {
        out.push(Command::CopyText(all_specs(app, markdown)));
    }
}

/// Every monitor's specs, for the copy-all button.
fn all_specs(app: &SeraphimApp, markdown: bool) -> String {
    app.monitors()
        .iter()
        .map(|m| specs::export(&app.i18n, m, markdown))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// One width per editable column: its widest label in any row (plus the chevron), so
/// the chevrons line up down the column.
struct Widths {
    resolution: f32,
    scale: f32,
    refresh: f32,
    rotation: f32,
    hdr: f32,
    mirror: f32,
}

fn column_widths(
    ui: &Ui,
    app: &SeraphimApp,
    staged: &[Monitor],
    fields: &[Option<views::edit::Fields>],
) -> Widths {
    let w = |text: &str, strong: bool| {
        let family = if strong {
            theme::semibold()
        } else {
            egui::FontFamily::Proportional
        };
        ui.painter()
            .layout_no_wrap(
                text.to_owned(),
                egui::FontId::new(12.5, family),
                theme::TEXT,
            )
            .size()
            .x
            + 30.0
    };
    let mut out = Widths {
        resolution: 0.0,
        scale: 0.0,
        refresh: 0.0,
        rotation: 0.0,
        hdr: 0.0,
        mirror: 0.0,
    };
    for (m, f) in staged.iter().zip(fields) {
        let Some(f) = f else {
            continue;
        };
        let native = m.is_native(m.rotation, m.mode.width, m.mode.height);
        out.resolution = out
            .resolution
            .max(w(&format!("{} × {}", m.mode.width, m.mode.height), native));
        out.refresh = out.refresh.max(w(f.refresh.label(), false));
        for p in &m.scale_options {
            out.scale = out.scale.max(w(&seraphim_core::model::percent(p), false));
        }
        out.rotation = out.rotation.max(w(f.rotation.label(), false));
        out.hdr = out
            .hdr
            .max(w(&app.i18n.t("on"), false))
            .max(w(&app.i18n.t("off"), false));
        let mirror = m
            .mirror_of
            .map_or_else(|| "—".to_owned(), |n| n.to_string());
        out.mirror = out.mirror.max(w(&mirror, false));
    }
    out
}

/// The name cell: the title and, after it, the text--wrap button that edits it in place
/// (no box, an accent underline; Enter keeps it, Esc cancels, empty goes back to the
/// model), as in the Inspector's header.
fn name_cell(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    // Its own: shared, the Inspector's field beside it and this one would take the focus
    // from each other.
    let edit_id = egui::Id::unique(("table nickname_edit", &m.key));
    let editing: Option<String> = ui.ctx().data(|d| d.get_temp(edit_id));
    let font = egui::FontId::new(14.0, theme::semibold());
    ui.add_space(7.0);
    if let Some(mut buf) = editing {
        let w = (ui.available_width() - 14.0).max(60.0);
        let resp = ui.add(
            egui::TextEdit::singleline(&mut buf)
                .font(font)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .desired_width(w)
                .hint_text(app.i18n.t("nickname-hint"))
                .char_limit(seraphim_core::settings::NICKNAME_MAX),
        );
        ui.painter().hline(
            resp.rect.x_range(),
            resp.rect.bottom(),
            Stroke::new(1.0, theme::accent()),
        );
        if !resp.has_focus() && !resp.lost_focus() {
            resp.request_focus();
        }
        let (enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if esc {
            ui.ctx().data_mut(|d| d.remove::<String>(edit_id));
        } else if enter || resp.lost_focus() {
            out.push(Command::SetNickname(m.key.clone(), buf));
            ui.ctx().data_mut(|d| d.remove::<String>(edit_id));
        } else {
            ui.ctx().data_mut(|d| d.insert_temp(edit_id, buf));
        }
        return;
    }
    let room = (ui.available_width() - 30.0).max(40.0);
    let g = crate::widgets::truncated(ui, &specs::title(m), font, theme::TEXT, room);
    let (tr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(tr.min, g, theme::TEXT);
    ui.add_space(5.0);
    let (nb, resp) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::click());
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
        let current = m.nickname.clone().unwrap_or_default();
        ui.ctx().data_mut(|d| d.insert_temp(edit_id, current));
    }
    ui.add_space(7.0);
}

/// A row's edit fields (when it's staged) and the editable columns' widths.
struct RowEdit<'a> {
    fields: Option<&'a views::edit::Fields>,
    widths: &'a Widths,
}

/// `now` is the monitor as connected; `m` as staged.
fn cells(
    row: &mut TableRow<'_, '_>,
    app: &SeraphimApp,
    now: &Monitor,
    m: &Monitor,
    edit: RowEdit<'_>,
    time: f64,
    out: &mut Vec<Command>,
) {
    let RowEdit { fields, widths } = edit;
    use crate::widgets::cell_dropdown;
    // A stand-in for a profile's monitor that isn't connected.
    let gone = seraphim_core::profiles::stand_in_id(&m.gdi_name).is_some();
    let target = app.staging.target(&m.key);
    let fields = fields.filter(|_| target.is_some());
    let i18n = &app.i18n;
    let selected = app.selected.as_ref() == Some(&m.key);
    let dash = "—";
    let cell_text = |ui: &mut Ui, s: &str, color: Color32, strong: bool| {
        // Nothing reported: the dash is always the dim grey.
        let color = if s == dash { theme::TEXT3 } else { color };
        let family = if strong {
            theme::semibold()
        } else {
            egui::FontFamily::Proportional
        };
        ui.add_space(7.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(s)
                    .font(egui::FontId::new(12.5, family))
                    .color(color),
            )
            .truncate(),
        );
        ui.add_space(7.0);
    };
    let text = |ui: &mut Ui, s: &str, color: Color32| cell_text(ui, s, color, false);
    let dim = theme::TEXT3;
    let normal = theme::TEXT;

    // The number, in its box, as on the canvas (the accent when selected). Not connected:
    // the button that takes it out of the setup, alone.
    row.col(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(40.0, ui.available_height()), Sense::click());
        let badge = Rect::from_center_size(r.center(), vec2(26.0, 26.0));
        if gone {
            // The Remove from Setup icon alone, in the role's colour while selected;
            // read-only, the empty square's border instead.
            let color = match (selected, app.is_audience(&m.key)) {
                (true, true) => theme::DANGER,
                (true, false) => theme::accent(),
                (false, _) => theme::TEXT2,
            };
            if app.read_only() {
                ui.painter().rect_stroke(
                    badge,
                    egui::CornerRadius::ZERO,
                    egui::Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4a, 0x4a)),
                    egui::StrokeKind::Inside,
                );
            } else {
                super::canvas::forget_button(
                    ui,
                    app,
                    badge,
                    egui::Id::unique(("table forget", &m.key)),
                    &m.key,
                    color,
                    out,
                );
            }
            if resp.clicked() {
                out.push(Command::Select(m.key.clone()));
            }
            return;
        }
        let (fill, stroke) = if selected {
            (theme::accent(), theme::accent())
        } else {
            (
                Color32::from_rgb(0x3a, 0x3a, 0x3a),
                Color32::from_rgb(0x4a, 0x4a, 0x4a),
            )
        };
        crate::widgets::number_badge(
            ui,
            badge,
            m.number,
            egui::FontId::new(13.0, theme::semibold()),
            fill,
            stroke,
            false,
        );
        if resp.clicked() {
            out.push(Command::Select(m.key.clone()));
        }
    });
    // The mark, centered, as on the canvas: a circle, a disk in a circle for the
    // audience, the star for the primary. Double-click: audience on or off; hold: make
    // it the primary.
    row.col(|ui| {
        let (r, resp) =
            ui.allocate_exact_size(vec2(30.0, ui.available_height()), Sense::click_and_drag());
        let marker = Rect::from_center_size(r.center(), egui::Vec2::splat(theme::ICON_SMALL));
        let audience = app.is_audience(&m.key);
        let can_stage = !gone && !m.primary && m.mirror_of.is_none() && !app.read_only();
        let changed = m.primary != now.primary;
        let color = if m.primary && changed {
            theme::accent()
        } else if m.primary || (resp.hovered() && can_stage) {
            normal
        } else {
            dim
        };
        crate::widgets::monitor_marker(ui, marker, m.primary, audience, color);
        let clicks = crate::widgets::mark_clicks(ui, &resp, marker.expand(3.0));
        let tip = format!(
            "{}\n{}",
            i18n.t(if m.primary {
                "primary-tip"
            } else {
                "make-primary-tip"
            }),
            i18n.t(crate::widgets::audience_hold_tip(m.primary, audience))
        );
        let _ = resp
            .on_hover_text(tip)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        match clicks {
            Some(crate::widgets::MarkClick::Audience) => {
                out.push(Command::ToggleAudience(m.key.clone()));
            }
            Some(crate::widgets::MarkClick::Primary) if can_stage => {
                out.push(Command::StagePrimary(m.key.clone()));
            }
            _ => {}
        }
    });
    row.col(|ui| thumbnail(ui, app, m, gone));
    // The blackout eye, then the square showing what the screen shows (click: the Show
    // panel), as on the canvas.
    row.col(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(34.0, ui.available_height()), Sense::hover());
        // A duplicate has neither: its source's are its own.
        if app.is_duplicate(m) {
            return;
        }
        let eye = Rect::from_center_size(r.center(), vec2(26.0, 26.0));
        crate::widgets::blackout_eye(
            ui,
            app,
            &m.gdi_name,
            eye,
            egui::Id::unique(("table_eye", &m.key)),
            out,
        );
    });
    row.col(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(38.0, ui.available_height()), Sense::hover());
        if app.is_duplicate(m) {
            return;
        }
        let square = Rect::from_center_size(r.center(), vec2(26.0, 26.0));
        super::patterns::swatch(ui, app, m, square, super::patterns::SwatchAt::Table, out);
    });
    // Name: the nickname, else the model; edited in place as in the Inspector's header.
    row.col(|ui| name_cell(ui, app, m, out));
    let mirror_text = m.mirror_of.map_or_else(|| dash.into(), |n| n.to_string());
    row.col(|ui| match (&fields, target) {
        (Some(f), Some(_)) => {
            ui.add_space(2.0);
            if let Some(pick) = cell_dropdown(
                ui,
                &mirror_text,
                f.mirror.value,
                &f.mirror.options,
                f.mirror.changed,
                widths.mirror,
                false,
            ) {
                out.push(views::edit::stage_mirror(f, now, pick));
            }
        }
        _ => text(
            ui,
            &mirror_text,
            if m.mirror_of.is_some() {
                theme::accent()
            } else {
                dim
            },
        ),
    });
    row.col(|ui| {
        ui.add_space(7.0);
        let g = ui
            .painter()
            .layout_no_wrap(m.model(), egui::FontId::proportional(12.5), dim);
        let (tr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        let baseline = tr.top() + crate::widgets::baseline(&g);
        ui.painter().galley(tr.min, g, dim);
        ui.add_space(4.0);
        // The icon's glyph rests on the model's baseline.
        let (slot, _) = ui.allocate_exact_size(egui::Vec2::splat(14.0), Sense::hover());
        let r = Icon::on_baseline(egui::pos2(slot.left(), baseline), 12.0);
        // The click target is the drawn icon (a little larger), not the row slot.
        let resp = ui.interact(
            r.expand(2.0),
            egui::Id::unique(("table_spec_search", &m.key)),
            Sense::click(),
        );
        Icon::Launch.paint(ui, r, if resp.hovered() { normal } else { dim });
        if resp.on_hover_text(i18n.t("spec-search-tip")).clicked() {
            out.push(Command::Open(m.spec_search_url()));
        }
        ui.add_space(7.0);
    });
    row.col(|ui| text(ui, &m.brand(), dim));
    row.col(|ui| text(ui, &specs::inches(m).unwrap_or_else(|| dash.into()), dim));
    let res_text = format!("{} × {}", m.mode.width, m.mode.height);
    // The panel's native resolution in semibold.
    let native = m.is_native(m.rotation, m.mode.width, m.mode.height);
    row.col(|ui| match (&fields, target) {
        (Some(f), Some(t)) => {
            ui.add_space(2.0);
            if let Some(r) = cell_dropdown(
                ui,
                &res_text,
                f.resolution.value,
                &f.resolution.options,
                f.resolution.changed,
                widths.resolution,
                native,
            ) {
                out.push(views::edit::stage_resolution(now, t, r));
            }
        }
        _ => cell_text(ui, &res_text, normal, native),
    });
    row.col(|ui| match (&fields, target) {
        (Some(f), Some(t)) => {
            ui.add_space(2.0);
            if let Some(r) = cell_dropdown(
                ui,
                f.refresh.label(),
                f.refresh.value,
                &f.refresh.options,
                f.refresh.changed,
                widths.refresh,
                false,
            ) {
                out.push(views::edit::stage_refresh(now, t, r));
            }
        }
        _ => text(ui, &format_hz(m.mode.refresh_mhz), normal),
    });
    // Scale: the steps Windows offers this display, staged like the other cells.
    let scale_text = m
        .scale_pct
        .map_or_else(|| dash.into(), seraphim_core::model::percent);
    let choices = app.staging.scale_choices(&m.key);
    row.col(|ui| match (target, m.scale_pct) {
        (Some(_), Some(current)) if !choices.is_empty() => {
            ui.add_space(2.0);
            let options: Vec<(u16, String)> = choices
                .iter()
                .map(|&p| (p, seraphim_core::model::percent(p)))
                .collect();
            if let Some(p) = cell_dropdown(
                ui,
                &scale_text,
                current,
                &options,
                m.scale_pct != now.scale_pct,
                widths.scale,
                false,
            ) {
                out.push(Command::StageScale(m.key.clone(), p));
            }
        }
        _ => text(ui, &scale_text, normal),
    });
    row.col(|ui| match &fields {
        Some(f) => {
            ui.add_space(2.0);
            if let Some(r) = cell_dropdown(
                ui,
                f.rotation.label(),
                f.rotation.value,
                &f.rotation.options,
                f.rotation.changed,
                widths.rotation,
                false,
            ) {
                out.push(Command::StageRotation(m.key.clone(), r));
            }
        }
        None => text(ui, &specs::orientation_label(i18n, m.rotation), normal),
    });
    let hdr = if !m.color.hdr_supported {
        dash.to_owned()
    } else if m.color.hdr_enabled {
        i18n.t("on")
    } else {
        i18n.t("off")
    };
    row.col(|ui| match target.and_then(|t| t.hdr) {
        Some(on) => {
            ui.add_space(2.0);
            let opts = [(true, i18n.t("on")), (false, i18n.t("off"))];
            if let Some(v) = cell_dropdown(
                ui,
                &hdr,
                on,
                &opts,
                on != now.color.hdr_enabled,
                widths.hdr,
                false,
            ) {
                out.push(Command::StageHdr(m.key.clone(), v));
            }
        }
        None => text(ui, &hdr, normal),
    });
    let bits = m
        .color
        .link_bpc
        .or_else(|| m.edid.as_ref().and_then(|e| e.bit_depth));
    row.col(|ui| {
        text(
            ui,
            &bits.map_or_else(
                || dash.into(),
                |b| i18n.t_args("bits-value", &[("n", b.into())]),
            ),
            normal,
        )
    });
    // DDC/CI brightness and contrast (read-only until M4).
    let ddc = app.ddc_of(now);
    for v in [ddc.and_then(|d| d.brightness), ddc.and_then(|d| d.contrast)] {
        row.col(|ui| match v {
            Some(v) => text(ui, &v.percent().to_string(), normal),
            None => text(ui, dash, dim),
        });
    }
    row.col(|ui| {
        if gone {
            text(ui, &i18n.t("canvas-disconnected"), dim);
        } else {
            text(ui, &specs::output_label(i18n, m.output), dim);
        }
    });
    row.col(|ui| {
        text(
            ui,
            &m.adapter_name
                .as_deref()
                .map(specs::short_adapter)
                .unwrap_or_else(|| dash.into()),
            dim,
        )
    });
    row.col(|ui| {
        if let Some(state) = &app.audio_state
            && !gone
        {
            views::audio::sound_cell(ui, app, state, m, time);
        }
    });
}

/// The monitor's live thumbnail (1 fps), or an empty box in its shape; not connected
/// (`gone`), a dashed outline in its shape.
fn thumbnail(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, gone: bool) {
    let (cell, _) = ui.allocate_exact_size(vec2(THUMB_COL, ui.available_height()), Sense::hover());
    let max = THUMB_MAX;
    let aspect = m.mode.width.max(1) as f32 / m.mode.height.max(1) as f32;
    let size = if aspect >= max.x / max.y {
        vec2(max.x, max.x / aspect)
    } else {
        vec2(max.y * aspect, max.y)
    };
    let r = Rect::from_center_size(cell.center(), size);
    if gone {
        super::canvas::dashed_rect(ui, r, theme::TEXT3);
        return;
    }
    ui.painter()
        .rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x26, 0x26, 0x2a));
    if let Some(tex) = app
        .previews
        .texture(&m.gdi_name)
        .filter(|_| app.settings.ui.preview)
    {
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter().image(tex.id(), r, uv, Color32::WHITE);
    }
    // The ring maps the pointer on the monitor as it is now; a staged rotation or
    // resolution reshapes the thumbnail, so then there's no ring here (a move doesn't).
    let now = app.monitors().iter().find(|c| {
        c.key == m.key && c.rect.w == m.rect.w && c.rect.h == m.rect.h && c.rotation == m.rotation
    });
    if let Some(now) = now {
        // What the screen shows over its desktop, as on the canvas (see-through or
        // solid by Settings), and Seraphim's own window covered.
        let mut layers = ui.new_child(egui::UiBuilder::new().max_rect(r));
        if app.settings.preview.overlays == seraphim_core::settings::PreviewOverlays::Translucent {
            layers.multiply_opacity(super::canvas::TRANSLUCENT_OVERLAYS);
        }
        super::layers::paint(&layers, app, now, r);
        super::canvas::self_marker(ui, app, now, r);
    }
    // Blacked out: dimmed, as the tile is.
    if app.is_blacked_out(&m.gdi_name) {
        ui.painter()
            .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(170));
    }
    // The pointers above everything the screen shows, the blackout's dimming too.
    if let Some(now) = now {
        super::find_mouse::paint(ui, app, now, r);
        super::find_mouse::pointer(ui, app, now, r);
    }
    ui.painter().rect_stroke(
        r,
        CornerRadius::ZERO,
        Stroke::new(1.0, theme::LINE2),
        StrokeKind::Inside,
    );
}
