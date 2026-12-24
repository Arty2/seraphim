//! Virtual screens: their tiles on the canvas, and their settings, in the Inspector and
//! under Devices in the Show panel (docs/proposals/virtual-screens.md).

use egui::{Align, Align2, Color32, CornerRadius, Id, Layout, Rect, Sense, Ui, pos2, vec2};
use seraphim_core::model::{Monitor, Rotation};
use seraphim_core::remote::devices::{Reached, Role, reached};
use seraphim_core::settings::ScreenResolution;
use seraphim_core::virtuals::{MAX_NAME_CHARS, VirtualScreen};

use super::canvas::{BADGE, EYE_GAP, EYE_MARGIN, HEADER_GAP, HEADER_H, MARKER_DROP, SPEC_GAP};
use super::inspector::edit_row;
use crate::app::virtuals::Edit;
use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, VALUE_W, dropdown};

/// The letter's side on a tile, as a display's number square.
const NUMBER: f32 = 30.0;
/// How tall their list under Devices gets before it scrolls: two of them.
const LIST_MAX: f32 = 300.0;

/// "Duplicate of 2" (the display's name when it isn't connected); `None` with a show of
/// its own.
fn relation(app: &SeraphimApp, v: &VirtualScreen) -> Option<String> {
    v.follows.as_ref()?;
    let n = app.followed(v).map_or_else(
        || app.i18n.t("canvas-disconnected"),
        |m| {
            if m.number == 0 {
                crate::specs::title(&m)
            } else {
                m.number.to_string()
            }
        },
    );
    Some(app.i18n.t_args("mirror-of", &[("n", n.into())]))
}

/// Where the devices that show it are. In the demo, one shows the foyer's.
fn watching(app: &SeraphimApp, v: &VirtualScreen) -> Vec<Reached> {
    if app.is_demo() {
        let foyer = v.number == seraphim_core::demo::FOYER;
        return foyer
            .then_some(seraphim_core::demo::WATCHING)
            .into_iter()
            .collect();
    }
    let id = v.id();
    let default = app.watched_by_default();
    app.remote.status().map_or_else(Vec::new, |s| {
        s.devices
            .iter()
            .filter(|d| {
                let screen = d.screen.as_ref().or(default.as_ref());
                d.connected && d.role == Role::Watch && screen == Some(&id)
            })
            .filter_map(|d| d.reached)
            .collect()
    })
}

/// The connected devices that control the show, by name. The demo has one.
pub(super) fn controllers(app: &SeraphimApp) -> Vec<(String, Reached)> {
    use seraphim_core::demo::{CONTROLLER, CONTROLLING};
    if app.is_demo() {
        return vec![(CONTROLLER.to_owned(), CONTROLLING)];
    }
    app.remote.status().map_or_else(Vec::new, |s| {
        s.devices
            .into_iter()
            .filter(|d| d.connected && d.role == Role::Control)
            .filter_map(|d| Some((d.name, d.reached?)))
            .collect()
    })
}

/// "Chrome · 192.168.1.20": in the place of a display's model and connection.
pub(super) fn reached_line(devices: &[Reached]) -> String {
    let (browser, address) = reached(devices);
    joined([browser, address])
}

/// [`reached_line`] of the devices that show it.
pub(super) fn shown_by(app: &SeraphimApp, v: &VirtualScreen) -> String {
    reached_line(&watching(app, v))
}

/// The ones of `parts` that say something, on one line.
fn joined(parts: impl IntoIterator<Item = String>) -> String {
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(" · ")
}

/// Its size, and how many devices show it.
fn spec(app: &SeraphimApp, v: &VirtualScreen) -> String {
    let watching = watching(app, v).len();
    let size = size_label(v.size());
    if watching == 0 {
        return size;
    }
    let watching = app
        .i18n
        .t_args("virtual-watching", &[("count", watching.into())]);
    format!("{size} · {watching}")
}

fn size_label((w, h): (i32, i32)) -> String {
    format!("{w} × {h}")
}

/// Whether it's marked as one the audience sees: with a display's show, as that display.
fn audience(app: &SeraphimApp, v: &VirtualScreen) -> bool {
    app.show.is_audience(app.show.source(&v.id()))
}

/// Its outline's and its square's colour.
fn border(app: &SeraphimApp, v: &VirtualScreen, gone: bool) -> Color32 {
    if audience(app, v) {
        theme::DANGER
    } else if app.selected.as_ref() == Some(&v.key()) {
        theme::accent()
    } else if gone {
        theme::GONE
    } else {
        theme::LINE2
    }
}

/// A virtual screen on the canvas: as a display's tile, with a letter for its number.
/// It shows what a Watch device draws; with none on it, it's drawn as a disconnected
/// display. The panic button and FTB work on it when it has a
/// show of its own.
pub(super) fn tile(
    ui: &mut Ui,
    app: &SeraphimApp,
    r: Rect,
    v: &VirtualScreen,
    m: &Monitor,
    out: &mut Vec<Command>,
) {
    let preview = app.settings.ui.preview;
    let own = v.follows.is_none();
    let head = if preview {
        Rect::from_min_size(
            pos2(r.left(), r.top() - HEADER_GAP - HEADER_H),
            vec2(r.width(), HEADER_H),
        )
    } else {
        let inner = r.shrink2(vec2(12.0, 10.0));
        Rect::from_min_size(inner.min, vec2(inner.width(), HEADER_H))
    };
    let whole = ui.interact(
        r.union(head),
        Id::unique(("virtual tile", v.number)),
        Sense::click(),
    );
    if own && whole.double_clicked() {
        out.push(Command::ToggleAudience(m.key.clone()));
    } else if whole.clicked() {
        out.push(Command::Select(m.key.clone()));
    }
    let audience = app.is_audience(&m.key);
    whole.on_hover_text(app.i18n.t(if !own {
        "virtual-follows-tip"
    } else if audience {
        "audience-on-tip"
    } else {
        "audience-tip"
    }));
    let gone = watching(app, v).is_empty();
    if preview && !gone {
        let p = ui.painter().with_clip_rect(ui.clip_rect());
        p.rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
        if !app.virtual_black(v) {
            let live = app.show.live(app.show.source(&v.id()));
            super::layers::paint_screen(ui, app, m, &live, r, true);
        }
    }
    let color = border(app, v, gone);
    if gone {
        let word = app.i18n.t("canvas-disconnected");
        super::canvas::outline_word(ui, r, &word, false, color);
    } else {
        ui.painter().rect_stroke(
            r,
            CornerRadius::ZERO,
            egui::Stroke::new(super::canvas::TILE_BORDER, color),
            egui::StrokeKind::Middle,
        );
    }
    let right = if own {
        controls(ui, app, m, head, out)
    } else {
        head.right()
    };
    header(
        ui,
        app,
        v,
        m,
        Rect::from_min_max(head.min, pos2(right - 6.0, head.bottom())),
        gone,
        out,
    );
    let at = if preview {
        pos2(r.left() + 2.0, r.bottom() + SPEC_GAP)
    } else {
        pos2(head.left(), head.bottom() + 8.0)
    };
    ui.painter().with_clip_rect(ui.clip_rect()).text(
        at,
        Align2::LEFT_TOP,
        spec(app, v),
        theme::small(),
        if gone { theme::GONE } else { theme::TEXT3 },
    );
}

/// The Show square and the eye at the right of a tile's header, as a display's; returns
/// where they start.
fn controls(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    head: Rect,
    out: &mut Vec<Command>,
) -> f32 {
    let (square, eye) = super::canvas::header_controls(head.width());
    let mut right = head.right() - EYE_MARGIN;
    let at = |right: f32| {
        Rect::from_center_size(
            pos2(right - BADGE / 2.0, head.center().y),
            vec2(BADGE, BADGE),
        )
    };
    if square {
        let r = at(right);
        super::patterns::swatch(ui, app, m, r, super::patterns::SwatchAt::Canvas, out);
        right = r.left() - EYE_GAP;
    }
    if eye {
        let r = at(right);
        let id = Id::unique(("virtual eye", &m.key));
        crate::widgets::blackout_eye(ui, app, &m.gdi_name, r, id, out);
        right = r.left();
    }
    right
}

/// One that duplicates a display, by that display's tile: its box and header, as a
/// duplicate display's.
pub(super) fn card(
    ui: &mut Ui,
    app: &SeraphimApp,
    v: &VirtualScreen,
    r: Rect,
    head: Rect,
    out: &mut Vec<Command>,
) {
    let m = v.monitor((0, 0), &app.i18n.t("virtual-screen"));
    let gone = watching(app, v).is_empty();
    let id = Id::unique(("virtual duplicate", v.number));
    let resp = ui.interact(r, id, Sense::click());
    if resp.clicked() && !app.read_only() {
        out.push(Command::Select(m.key.clone()));
    }
    resp.on_hover_text(app.i18n.t("virtual-follows-tip"));
    let color = border(app, v, gone);
    if gone {
        super::canvas::dashed_rect(ui, r, color);
    } else {
        ui.painter()
            .rect_filled(r, CornerRadius::ZERO, super::canvas::BOX_FILL);
        ui.painter().rect_stroke(
            r,
            CornerRadius::ZERO,
            egui::Stroke::new(super::canvas::TILE_BORDER, color),
            egui::StrokeKind::Inside,
        );
    }
    header(ui, app, v, &m, head, gone, out);
}

/// A tile's square with its letter, or while it's `gone` the disconnected icon, which
/// removes it; its mark, its name and where the devices showing it are.
fn header(
    ui: &mut Ui,
    app: &SeraphimApp,
    v: &VirtualScreen,
    m: &Monitor,
    head: Rect,
    gone: bool,
    out: &mut Vec<Command>,
) {
    let badge = Rect::from_min_size(
        pos2(head.left(), head.center().y - NUMBER / 2.0),
        vec2(NUMBER, NUMBER),
    );
    let audience = audience(app, v);
    if gone {
        off_square(ui, app, v, badge, "tile", out);
    } else {
        let selected = app.selected.as_ref() == Some(&m.key);
        let (fill, stroke) = if selected {
            let color = border(app, v, gone);
            (color, color)
        } else if app.virtual_black(v) {
            (Color32::BLACK, Color32::BLACK)
        } else {
            (theme::BG3, theme::LINE2)
        };
        crate::widgets::letter_badge(ui, badge, &v.letter(), theme::title(), fill, stroke);
    }
    let left = badge.right() + 9.0;
    let w = head.right() - left;
    if w < 30.0 {
        return;
    }
    let mark = Rect::from_min_size(
        pos2(left, badge.top() + MARKER_DROP),
        vec2(theme::ICON_SMALL, theme::ICON_SMALL),
    );
    let (color, title_color) = if gone {
        (theme::GONE, theme::GONE)
    } else {
        (theme::TEXT3, theme::TEXT)
    };
    if v.follows.is_none() {
        // As a display's, but it can't be the main one.
        let id = Id::unique(("virtual mark", v.number));
        let resp = ui.interact(mark, id, Sense::click());
        if resp.clicked() {
            out.push(Command::ToggleAudience(m.key.clone()));
        }
        let color = if resp.hovered() { theme::TEXT } else { color };
        crate::widgets::monitor_marker(ui, mark, false, audience, color);
        let tip = if audience {
            "audience-on-tip"
        } else {
            "audience-tip"
        };
        resp.on_hover_text(app.i18n.t(tip))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
    } else {
        crate::widgets::monitor_marker(ui, mark, false, audience, color);
    }
    // The name's capitals centred on the mark, and what's under it level with the square's
    // bottom, as in a display's.
    let name_left = mark.right() + 6.0;
    let font = theme::title();
    let cap = font.size * crate::widgets::CAP_HEIGHT;
    let name = crate::specs::title(m);
    let title = crate::widgets::truncated(ui, &name, font, title_color, head.right() - name_left);
    let top = mark.center().y - cap / 2.0 - (crate::widgets::baseline(&title) - cap);
    let what = joined([relation(app, v).unwrap_or_default(), shown_by(app, v)]);
    let font = crate::views::inspector::sub_font();
    let under = crate::widgets::truncated(ui, &what, font, color, w);
    let p = ui.painter();
    p.galley(pos2(name_left, top), title, title_color);
    p.galley(pos2(left, badge.bottom() - under.size().y), under, color);
}

/// The square of one no device shows, with the disconnected icon in it: a click removes
/// the virtual screen. `place` tells the canvas's from the Inspector's.
fn off_square(
    ui: &mut Ui,
    app: &SeraphimApp,
    v: &VirtualScreen,
    badge: Rect,
    place: &str,
    out: &mut Vec<Command>,
) {
    let stroke = border(app, v, true);
    if app.read_only() {
        crate::widgets::remote_off_badge(ui, badge, stroke, theme::GONE);
        return;
    }
    let id = Id::unique(("remove virtual", place, v.number));
    let resp = ui.interact(badge, id, Sense::click());
    let icon = if resp.hovered() {
        theme::TEXT
    } else {
        theme::GONE
    };
    crate::widgets::remote_off_badge(ui, badge, stroke, icon);
    if resp.clicked() {
        out.push(Command::Virtual(Edit::Remove(v.number)));
    }
    resp.on_hover_text(app.i18n.t("virtual-remove-tip"))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// Whose show it has, as a display's Mode: its own, or a duplicate of a display's.
fn mode_rows(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    let i18n = &app.i18n;
    let none = || (0usize, i18n.t("mirror-none"));
    let mut ids: Vec<String> = Vec::new();
    let mut options = vec![none()];
    let connected = app.monitors().iter().filter(|m| m.mirror_of.is_none());
    for m in connected {
        ids.push(m.key.id());
        let label = format!("{} · {}", m.number, crate::specs::title(m));
        options.push((ids.len(), label));
    }
    // One that isn't connected, or a duplicate itself, stays listed while it's the one.
    if let Some(id) = v.follows.as_ref().filter(|id| !ids.contains(id)) {
        ids.push(id.clone());
        let label = app.followed(v).map_or_else(
            || i18n.t("canvas-disconnected"),
            |m| crate::specs::title(&m),
        );
        options.push((ids.len(), label));
    }
    let now = (v.follows.as_ref())
        .and_then(|id| ids.iter().position(|i| i == id))
        .map_or(0, |i| i + 1);
    edit_row(ui, &i18n.t("k-mirror"), false, |ui| {
        if let Some(pick) = dropdown(ui, now, &options, VALUE_W) {
            let id = pick.checked_sub(1).and_then(|i| ids.get(i).cloned());
            out.push(Command::Virtual(Edit::Follow(v.number, id)));
        }
    });
    // It touches no display, so it can't be joined with one.
    edit_row(ui, &i18n.t("k-join"), false, |ui| {
        ui.add_enabled_ui(false, |ui| dropdown(ui, 0, &[none()], VALUE_W));
    });
}

/// Its resolution, how it stands, and how it fills a device.
fn layout_rows(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    let i18n = &app.i18n;
    let n = v.number;
    let sizes =
        [ScreenResolution::P1080, ScreenResolution::P720].map(|r| (r, size_label(v.size_at(r))));
    edit_row(ui, &i18n.t("k-resolution"), false, |ui| {
        let picked = ui.scope(|ui| dropdown(ui, v.resolution(), &sizes, VALUE_W));
        if let Some(r) = picked.inner {
            out.push(Command::Virtual(Edit::Resolution(n, r)));
        }
        picked
            .response
            .on_hover_text(i18n.t("virtual-resolution-tip"));
    });
    let stands = [
        Rotation::Landscape,
        Rotation::Portrait,
        Rotation::LandscapeFlipped,
        Rotation::PortraitFlipped,
    ]
    .map(|r| (r, crate::specs::orientation_label(i18n, r)));
    edit_row(ui, &i18n.t("k-orientation"), false, |ui| {
        if let Some(r) = dropdown(ui, v.rotation, &stands, VALUE_W) {
            out.push(Command::Virtual(Edit::Rotation(n, r)));
        }
    });
    let fits = super::pattern_window::FITS.map(|(f, _, label)| (f, i18n.t(label)));
    edit_row(ui, &i18n.t("virtual-fit"), false, |ui| {
        let picked = ui.scope(|ui| dropdown(ui, v.fit, &fits, VALUE_W));
        if let Some(f) = picked.inner {
            out.push(Command::Virtual(Edit::Fit(n, f)));
        }
        picked.response.on_hover_text(i18n.t("virtual-fit-tip"));
    });
}

fn remove_button(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    if Btn::icon(Icon::TrashCan)
        .kind(Kind::Quiet)
        .tip(&app.i18n.t("virtual-remove-tip"))
        .show(ui)
        .clicked()
    {
        out.push(Command::Virtual(Edit::Remove(v.number)));
    }
}

/// One virtual screen under Devices: its letter (a click opens the Show panel on it), name
/// and removal, and its settings.
fn settings(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let n = v.number;
    ui.push_id(("virtual screen", n), |ui| {
        ui.horizontal(|ui| {
            let open = app.selected.as_ref() == Some(&v.key());
            if crate::widgets::square_choice(ui, &v.letter(), true, open)
                .on_hover_text(t("virtual-open-tip"))
                .clicked()
            {
                out.push(Command::Select(v.key()));
                out.push(Command::OpenPatternWindow(Some(v.key())));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                remove_button(ui, app, v, out);
                let key = Id::unique(("virtual name", n));
                let hint = t("virtual-screen");
                if let Some(name) =
                    crate::widgets::name_field(ui, key, &v.name, &hint, MAX_NAME_CHARS)
                {
                    out.push(Command::Virtual(Edit::Name(n, name)));
                }
            });
        });
        mode_rows(ui, app, v, out);
        layout_rows(ui, app, v, out);
    });
}

/// All of them, and a button for another: under Devices.
pub fn list(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    crate::widgets::caps_heading(ui, &app.i18n.t("virtual-screens"));
    egui::ScrollArea::vertical()
        .id_salt("virtual screens")
        .max_height(LIST_MAX)
        .show(ui, |ui| {
            for v in &app.show.virtual_screens {
                settings(ui, app, v, out);
                ui.add_space(8.0);
            }
        });
    if Btn::text(&app.i18n.t("virtual-add"))
        .tip(&app.i18n.t("virtual-add-tip"))
        .show(ui)
        .clicked()
    {
        out.push(Command::Virtual(Edit::Add));
    }
}

/// The Inspector's header on one, as a display's: its square, mark and name, the browser
/// and the address of the device showing it in the place of the model and the connection,
/// and what it duplicates. Its power button's place has the removal.
fn inspector_header(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    use super::inspector::{
        BADGE_GAP, HEADER_BADGE, HEADER_H, HEADER_INSET, RELATION_GAP, RELATION_H,
    };
    let m = v.monitor((0, 0), &app.i18n.t("virtual-screen"));
    let devices = watching(app, v);
    let gone = devices.is_empty();
    let relation = relation(app, v);
    let height = HEADER_H + relation.as_ref().map_or(0.0, |_| RELATION_H);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let line = rect.bottom();
    ui.painter()
        .hline(rect.x_range(), line, egui::Stroke::new(1.0, theme::LINE));
    let rect = rect.shrink2(vec2(HEADER_INSET, 0.0));
    let side = HEADER_BADGE;
    let badge = Rect::from_min_size(pos2(rect.left(), rect.top() + 14.0), vec2(side, side));
    if gone {
        off_square(ui, app, v, badge, "inspector", out);
    } else {
        let font = super::inspector::header_badge_font();
        let color = border(app, v, gone);
        crate::widgets::letter_badge(ui, badge, &v.letter(), font, color, color);
    }
    let bin = Rect::from_min_size(pos2(rect.right() - side, badge.top()), vec2(side, side));
    let at = egui::UiBuilder::new().max_rect(bin);
    ui.scope_builder(at, |ui| remove_button(ui, app, v, out));
    let end = bin.left() - 8.0;
    let audience = audience(app, v);
    let renamed = super::inspector::name_in_place(ui, app, &m, audience, gone, badge, end);
    if let Some(name) = renamed {
        out.push(Command::Virtual(Edit::Name(v.number, name)));
    }
    let (browser, address) = reached(&devices);
    let address = if gone {
        app.i18n.t("inspector-disconnected")
    } else {
        address
    };
    let font = super::inspector::sub_font;
    let color = if gone { theme::GONE } else { theme::TEXT3 };
    let left = badge.right() + BADGE_GAP;
    let browser = crate::widgets::truncated(ui, &browser, font(), color, end - left);
    let address = crate::widgets::truncated(ui, &address, font(), color, rect.width());
    let p = ui.painter();
    p.galley(
        pos2(left, badge.bottom() - browser.size().y),
        browser,
        color,
    );
    let top = badge.bottom() + 8.0;
    let under = top + address.size().y + RELATION_GAP;
    p.galley(pos2(badge.left(), top), address, color);
    if let Some(what) = relation {
        let g = crate::widgets::truncated(ui, &what, font(), theme::accent(), rect.width());
        ui.painter()
            .galley(pos2(badge.left(), under), g, theme::accent());
    }
}

/// The Inspector on a virtual screen: a display's, without what Windows keeps of one.
pub fn inspector(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    inspector_header(ui, app, v, out);
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Frame::new().inner_margin(14).show(ui, |ui| {
                crate::widgets::caps_heading(ui, &t("sec-mode"));
                mode_rows(ui, app, v, out);
                ui.add_space(8.0);
                // One that duplicates a display has that one's mark.
                if v.follows.is_none() {
                    crate::widgets::caps_heading(ui, &t("sec-role"));
                    super::inspector::audience_row(ui, app, &v.key(), out);
                    ui.add_space(8.0);
                }
                crate::widgets::caps_heading(ui, &t("sec-display"));
                layout_rows(ui, app, v, out);
            });
        });
}
