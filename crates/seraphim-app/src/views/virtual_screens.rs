//! Virtual screens: their tiles on the canvas, and their settings, in the Inspector and
//! under Devices in the Show panel (docs/proposals/virtual-screens.md).

use egui::{Align, Align2, Color32, CornerRadius, Id, Layout, Rect, Sense, Ui, pos2, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::remote::devices::Role;
use seraphim_core::settings::ScreenResolution;
use seraphim_core::virtuals::{MAX_NAME_CHARS, VirtualScreen};

use super::canvas::{BADGE, EYE_GAP, EYE_MARGIN, HEADER_GAP, HEADER_H, MARKER_DROP, SPEC_GAP};
use crate::app::virtuals::Edit;
use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

/// The letter's side on a tile, as a display's number square.
const NUMBER: f32 = 30.0;
/// How tall their list under Devices gets before it scrolls: two of them.
const LIST_MAX: f32 = 300.0;

/// Whose show it has: "Own Show", or "Follows 2" (the display's name when it isn't
/// connected).
fn shows(app: &SeraphimApp, v: &VirtualScreen) -> String {
    if v.follows.is_none() {
        return app.i18n.t("virtual-own");
    }
    let screen = app.followed(v).map_or_else(
        || app.i18n.t("canvas-disconnected"),
        |m| {
            if m.number == 0 {
                crate::specs::title(&m)
            } else {
                m.number.to_string()
            }
        },
    );
    app.i18n
        .t_args("virtual-follows", &[("screen", screen.into())])
}

/// How many devices show it. In the demo, one does the foyer's.
fn watching(app: &SeraphimApp, v: &VirtualScreen) -> usize {
    if app.is_demo() && v.number == seraphim_core::demo::FOYER {
        return 1;
    }
    let id = v.id();
    let default = app.watched_by_default();
    app.remote.status().map_or(0, |s| {
        s.devices
            .iter()
            .filter(|d| {
                let screen = d.screen.as_ref().or(default.as_ref());
                d.connected && d.role == Role::Watch && screen == Some(&id)
            })
            .count()
    })
}

/// The names of the connected devices that control the show. The demo has one.
pub(super) fn controllers(app: &SeraphimApp) -> Vec<String> {
    if app.is_demo() {
        return vec![seraphim_core::demo::CONTROLLER.to_owned()];
    }
    app.remote.status().map_or_else(Vec::new, |s| {
        s.devices
            .into_iter()
            .filter(|d| d.connected && d.role == Role::Control)
            .map(|d| d.name)
            .collect()
    })
}

/// Its size, and how many devices show it.
fn spec(app: &SeraphimApp, v: &VirtualScreen) -> String {
    let (w, h) = v.size();
    let watching = watching(app, v);
    let size = format!("{w} × {h}");
    if watching == 0 {
        return size;
    }
    let watching = app
        .i18n
        .t_args("virtual-watching", &[("count", watching.into())]);
    format!("{size} · {watching}")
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
    let gone = watching(app, v) == 0;
    if preview && !gone {
        let p = ui.painter().with_clip_rect(ui.clip_rect());
        p.rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
        // The demo draws the desktop it copies; what a device would show of a real one's
        // isn't captured here.
        if !app.virtual_black(v) {
            if let Some(tex) = app.previews.texture(&m.gdi_name).filter(|_| !own) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                p.image(tex.id(), r, uv, Color32::WHITE);
            }
            let live = app.show.live(app.show.source(&v.id()));
            super::layers::paint_screen(ui, app, m, &live, r, true);
        }
    }
    let selected = app.selected.as_ref() == Some(&m.key);
    let color = if audience {
        theme::DANGER
    } else if selected {
        theme::accent()
    } else if gone {
        theme::TEXT3
    } else {
        theme::LINE2
    };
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
        if selected { color } else { theme::LINE2 },
        gone,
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
        theme::TEXT3,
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

/// A tile's letter (the disconnected icon while it's `gone`), mark, name and whose show it
/// has.
fn header(
    ui: &Ui,
    app: &SeraphimApp,
    v: &VirtualScreen,
    m: &Monitor,
    head: Rect,
    border: Color32,
    gone: bool,
) {
    let badge = Rect::from_min_size(
        pos2(head.left(), head.center().y - NUMBER / 2.0),
        vec2(NUMBER, NUMBER),
    );
    if gone {
        crate::widgets::remote_off_badge(ui, badge, border);
    } else {
        crate::widgets::letter_badge(ui, badge, &v.letter(), theme::title(), theme::BG3, border);
    }
    let mut left = badge.right() + 9.0;
    if v.follows.is_none() {
        let mark = Rect::from_min_size(
            pos2(left, badge.top() + MARKER_DROP),
            vec2(theme::ICON_SMALL, theme::ICON_SMALL),
        );
        let audience = app.is_audience(&m.key);
        crate::widgets::monitor_marker(ui, mark, false, audience, theme::TEXT3);
        left = mark.right() + 6.0;
    }
    let text = Rect::from_min_max(pos2(left, head.top()), head.max);
    let w = text.width();
    if w < 20.0 {
        return;
    }
    let name = crate::specs::title(m);
    let title = crate::widgets::truncated(ui, &name, theme::title(), theme::TEXT, w);
    let under = crate::widgets::truncated(ui, &shows(app, v), theme::small(), theme::TEXT3, w);
    let title_h = title.size().y;
    let top = text.center().y - (title_h + under.size().y) / 2.0;
    let p = ui.painter().with_clip_rect(text);
    p.galley(pos2(left, top), title, theme::TEXT);
    p.galley(pos2(left, top + title_h), under, theme::TEXT3);
}

/// One virtual screen's settings: its letter (a click opens the Show panel on it), name
/// and removal; whose show it has; its shape and turn; its resolution and fit.
pub fn settings(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let n = v.number;
    let edit = |out: &mut Vec<Command>, e: Edit| out.push(Command::Virtual(e));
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
                if Btn::icon(Icon::TrashCan)
                    .kind(Kind::Quiet)
                    .tip(&t("virtual-remove-tip"))
                    .show(ui)
                    .clicked()
                {
                    edit(out, Edit::Remove(n));
                }
                let key = Id::unique(("virtual name", n));
                let hint = t("virtual-screen");
                if let Some(name) =
                    crate::widgets::name_field(ui, key, &v.name, &hint, MAX_NAME_CHARS)
                {
                    edit(out, Edit::Name(n, name));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            if Btn::text(&t("virtual-own"))
                .on(v.follows.is_none())
                .tip(&t("virtual-own-tip"))
                .show(ui)
                .clicked()
            {
                edit(out, Edit::Follow(n, None));
            }
            for m in app.monitors().iter().filter(|m| m.mirror_of.is_none()) {
                let id = m.key.id();
                let on = v.follows.as_ref() == Some(&id);
                let tip = app.i18n.t_args(
                    "virtual-follow-tip",
                    &[("screen", crate::specs::title(m).into())],
                );
                if crate::widgets::square_choice(ui, &m.number.to_string(), false, on)
                    .on_hover_text(tip)
                    .clicked()
                {
                    edit(out, Edit::Follow(n, Some(id)));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (portrait, label) in [(false, "virtual-landscape"), (true, "virtual-portrait")] {
                if Btn::text(&t(label))
                    .on(v.portrait == portrait)
                    .show(ui)
                    .clicked()
                {
                    edit(out, Edit::Portrait(n, portrait));
                }
            }
            let turned = format!("{}°", v.turned_deg);
            if Btn::new(Icon::RotateClockwise, &turned)
                .on(v.turned_deg != 0)
                .tip(&t("virtual-turn-tip"))
                .show(ui)
                .clicked()
            {
                edit(out, Edit::Turn(n));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (r, label) in [
                (ScreenResolution::P720, "720p"),
                (ScreenResolution::P1080, "1080p"),
            ] {
                if Btn::text(label)
                    .on(v.resolution() == r)
                    .tip(&t("virtual-resolution-tip"))
                    .show(ui)
                    .clicked()
                {
                    edit(out, Edit::Resolution(n, r));
                }
            }
            for (f, icon, label) in super::pattern_window::FITS {
                let name = t(label);
                let tip = app
                    .i18n
                    .t_args("virtual-fit-tip", &[("fit", name.as_str().into())]);
                let btn = if v.fit == f {
                    Btn::new(icon, &name)
                } else {
                    Btn::icon(icon)
                };
                if btn.on(v.fit == f).tip(&tip).show(ui).clicked() {
                    edit(out, Edit::Fit(n, f));
                }
            }
        });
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

/// The Inspector on a virtual screen.
pub fn inspector(ui: &mut Ui, app: &SeraphimApp, v: &VirtualScreen, out: &mut Vec<Command>) {
    egui::Frame::new().inner_margin(14).show(ui, |ui| {
        crate::widgets::caps_heading(ui, &app.i18n.t("virtual-screen"));
        settings(ui, app, v, out);
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(app.i18n.t("virtual-note"))
                    .font(theme::small())
                    .color(theme::TEXT2),
            )
            .wrap(),
        );
    });
}
