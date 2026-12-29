//! Virtual screens: their tiles on the canvas, and their settings, in the Inspector and
//! under Devices in the Show panel (docs/proposals/virtual-screens.md).

use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Ui, pos2, vec2};
use seraphim_core::model::{Monitor, Rotation};
use seraphim_core::remote::devices::{Reached, Role, reached};
use seraphim_core::settings::ScreenResolution;
use seraphim_core::virtuals::VirtualScreen;

use super::canvas::{BADGE, EYE_GAP, EYE_MARGIN, HEADER_GAP, HEADER_H, MARKER_DROP, SPEC_GAP};
use super::inspector::edit_row;
use crate::app::remote::Shows;
use crate::app::virtuals::Edit;
use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, VALUE_W, dropdown};

/// The letter's side on a tile, as a display's number square.
const NUMBER: f32 = 30.0;

/// "Duplicate of 2" (the display's name when it isn't connected); `None` with a show of
/// its own.
fn relation(app: &SeraphimApp, v: &VirtualScreen) -> Option<String> {
    v.follows.as_ref()?;
    let n = app.followed(v).map_or_else(
        || app.i18n.t("canvas-disconnected"),
        |m| {
            if m.number == 0 {
                crate::specs::title(&m)
            } else if let Some((a, b)) = app.joined_pair(&m) {
                format!("{} + {}", a.number, b.number)
            } else {
                m.number.to_string()
            }
        },
    );
    Some(app.i18n.t_args("mirror-of", &[("n", n.into())]))
}

/// The connected devices on a virtual screen: those that show it, or with none, those
/// that had it and now share their camera or screen.
#[derive(Default)]
struct On {
    names: Vec<String>,
    at: Vec<Reached>,
    sharing: bool,
}

/// Who is on it: nobody shows it while it duplicates a display the audience doesn't see,
/// as they don't get it.
fn on(app: &SeraphimApp, v: &VirtualScreen) -> On {
    let id = v.id();
    let Some(status) = app.remote.status() else {
        return On::default();
    };
    let of = |role: Role| {
        let mut found = On {
            sharing: role == Role::Share,
            ..On::default()
        };
        let here = status.devices.iter().filter(|d| {
            d.connected && !d.blocked && d.role == role && d.screen.as_ref() == Some(&id)
        });
        for d in here {
            if let Some(at) = d.reached {
                found.names.push(d.name.clone());
                found.at.push(at);
            }
        }
        found
    };
    let watch = if app.show.is_open_to_devices(&id) {
        of(Role::Watch)
    } else {
        On::default()
    };
    if watch.at.is_empty() {
        of(Role::Share)
    } else {
        watch
    }
}

/// A connected device with no screen on the canvas: one that controls the show, or one
/// that shares.
pub(super) struct Loose {
    pub name: String,
    pub at: Reached,
    /// Shares its camera or screen; else it controls.
    pub shares: bool,
}

/// Those devices, controls first.
pub(super) fn loose(app: &SeraphimApp) -> Vec<Loose> {
    let Some(status) = app.remote.status() else {
        return Vec::new();
    };
    let mut all: Vec<Loose> = status
        .devices
        .into_iter()
        .filter(|d| d.connected && !d.blocked)
        .filter(|d| {
            let placed = d
                .screen
                .as_ref()
                .is_some_and(|id| app.show.virtual_screen(id).is_some());
            d.role == Role::Control || (d.role == Role::Share && !placed)
        })
        .filter_map(|d| {
            Some(Loose {
                shares: d.role == Role::Share,
                at: d.reached?,
                name: d.name,
            })
        })
        .collect();
    all.sort_by_key(|d| d.shares);
    all
}

/// "Chrome · 192.168.1.20": in the place of a display's model and connection.
pub(super) fn reached_line(devices: &[Reached]) -> String {
    let (browser, address) = reached(devices);
    joined([browser, address])
}

/// The nicknames and address of the devices on it.
pub(super) fn shown_by(app: &SeraphimApp, v: &VirtualScreen) -> String {
    let on = on(app, v);
    let (_, address) = reached(&on.at);
    joined([on.names.join(", "), address])
}

/// The ones of `parts` that say something, on one line.
fn joined(parts: impl IntoIterator<Item = String>) -> String {
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(" · ")
}

/// Its size, and how many devices show it.
fn spec(app: &SeraphimApp, v: &VirtualScreen) -> String {
    let on = on(app, v);
    let watching = if on.sharing { 0 } else { on.at.len() };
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
    let here = on(app, v);
    let gone = here.at.is_empty();
    let sharing = here.sharing && !gone;
    if preview && !gone && !sharing {
        let p = ui.painter().with_clip_rect(ui.clip_rect());
        p.rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
        if !app.virtual_black(v) {
            let live = app.show.live(app.show.source(&v.id()));
            super::layers::paint_screen(ui, app, m, &live, r, true);
        }
    }
    let color = border(app, v, gone);
    if gone || sharing {
        let word = app.i18n.t(if gone {
            "canvas-disconnected"
        } else {
            "canvas-sharing"
        });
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
    let m = v.monitor((0, 0), &app.virtual_name(v));
    let gone = on(app, v).at.is_empty();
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

/// One under the widget's tiles: its square and name. A click selects it.
pub(super) fn chip(ui: &Ui, app: &SeraphimApp, v: &VirtualScreen, r: Rect, out: &mut Vec<Command>) {
    let m = v.monitor((0, 0), &app.virtual_name(v));
    let gone = on(app, v).at.is_empty();
    let color = border(app, v, gone);
    let badge = super::widget::chip(ui, &m, r, gone, out);
    if gone {
        crate::widgets::remote_off_badge(ui, badge, color, theme::GONE);
    } else {
        let (font, fill) = (super::widget::badge_font(), super::widget::BADGE_FILL);
        crate::widgets::letter_badge(ui, badge, &v.letter(), font, fill, color);
    }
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
    // Whose picture it has is in the Inspector.
    let what = if gone {
        app.i18n.t("canvas-disconnected")
    } else {
        shown_by(app, v)
    };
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

/// What it shows, in a menu: a show of its own, or a display's. `more` go after those, and
/// `now` is the one marked, if there's one.
pub(super) fn shows_menu(
    ui: &mut Ui,
    app: &SeraphimApp,
    now: Option<&Shows>,
    more: Vec<(Shows, String)>,
) -> Option<Shows> {
    let i18n = &app.i18n;
    // Not None: it shows its own picture, as a virtual screen.
    let mut all = vec![(Shows::Own, i18n.t("virtual-screen"))];
    let displays = app.followable().into_iter();
    all.extend(displays.map(|(id, label)| (Shows::Display(id), label)));
    // Either half of a joined pair is the pair.
    let now = now.map(|n| match n {
        Shows::Display(id) => Shows::Display(app.followed_as(id)),
        other => other.clone(),
    });
    // One that isn't connected, or a duplicate itself, stays listed while it's the one.
    if let Some(Shows::Display(id)) = now.as_ref().filter(|n| !all.iter().any(|(s, _)| s == *n)) {
        let label = app.display_with(id).map_or_else(
            || i18n.t("canvas-disconnected"),
            |m| crate::specs::title(&m),
        );
        all.push((Shows::Display(id.clone()), label));
    }
    all.extend(more);
    let at = now.and_then(|n| all.iter().position(|(s, _)| *s == n));
    let mut options: Vec<(Option<usize>, String)> = Vec::new();
    if at.is_none() {
        options.push((None, i18n.t("mirror-none")));
    }
    let labels = all.iter().enumerate();
    options.extend(labels.map(|(i, (_, label))| (Some(i), label.clone())));
    let pick = dropdown(ui, at, &options, VALUE_W)??;
    Some(all.swap_remove(pick).0)
}

/// What `v` shows.
pub(super) fn shows(v: &VirtualScreen) -> Shows {
    v.follows.clone().map_or(Shows::Own, Shows::Display)
}

/// The change that makes virtual screen `number` show `what`; none to another virtual one.
pub(super) fn show_on(number: u32, what: Shows) -> Option<Command> {
    let follows = match what {
        Shows::Own => None,
        Shows::Display(id) => Some(id),
        Shows::Virtual(_) => return None,
    };
    Some(Command::Virtual(Edit::Follow(number, follows)))
}

/// A display's Mode, on a virtual screen.
fn mode_rows(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    let i18n = &app.i18n;
    edit_row(ui, &i18n.t("k-mirror"), false, |ui| {
        let pick = shows_menu(ui, app, Some(&shows(v)), Vec::new());
        out.extend(pick.and_then(|what| show_on(v.number, what)));
    });
    // It touches no display, so it can't be joined with one.
    edit_row(ui, &i18n.t("k-join"), false, |ui| {
        ui.add_enabled_ui(false, |ui| {
            dropdown(ui, 0, &[(0, i18n.t("mirror-none"))], VALUE_W)
        });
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

/// The Inspector's header on one, as a display's: its square, mark and name, the browser
/// and the address of the device showing it in the place of the model and the connection,
/// and what it duplicates. Its power button's place has the removal.
fn inspector_header(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    use super::inspector::{
        BADGE_GAP, HEADER_BADGE, HEADER_H, HEADER_INSET, RELATION_GAP, RELATION_H,
    };
    let m = v.monitor((0, 0), &app.virtual_name(v));
    let here = on(app, v);
    let gone = here.at.is_empty();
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
    // Not `scope_builder`: what comes after would start under the button, in the header.
    remove_button(&mut ui.new_child(at), app, v, out);
    let end = bin.left() - 8.0;
    let audience = audience(app, v);
    let renamed = super::inspector::name_in_place(ui, app, &m, audience, gone, badge, end);
    if let Some(name) = renamed {
        out.push(Command::Virtual(Edit::Name(v.number, name)));
    }
    let (browser, address) = reached(&here.at);
    let browser = joined([here.names.join(", "), browser]);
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
