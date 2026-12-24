//! The panel's header: its title bar, then a grid of two equal columns: Blackout (the
//! panic button) and FTB over the Preview picture, over the Preview toggle and Preview;
//! Clear All over the Live picture, over Live. Each section's title row uses the same
//! columns.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};
use egui::{Align, Layout, Rect, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::show::{Screen, Section, Staged};

use super::{WIDTH, any_live, edit};
use crate::views::inspector::{BADGE_GAP, MARK_GAP};

/// The monitor it works on (number, mark, name) with ▾ to pick another, then Pin (the
/// floating panel stays on top), Dock / Float and Close at the far right while
/// floating (docked, the canvas's Show button and Esc close it). Floating, the rest of the line moves the window (it has no title
/// bar).
pub(super) fn title_bar(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let docked = app.patterns_docked();
    let on_top = app.pattern_window.as_ref().is_some_and(|w| w.on_top);
    let line = vec2(ui.available_width(), theme::BUTTON_H);
    // Floating in a window of its own: the line moves it, except where its buttons and
    // ▾ are (they're added after, so they take the pointer first).
    if !docked && !ui.ctx().embed_viewports() {
        let rect = Rect::from_min_size(ui.cursor().min, line);
        let grab = ui.interact(
            rect,
            egui::Id::unique("patterns-move-window"),
            egui::Sense::drag(),
        );
        // This window's own, not Seraphim's: sent here rather than as a Command.
        if grab.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        // As big as the panic button under it; the mark, the name and what it is laid
        // out round it as the Inspector lays them round its badge.
        let side = crate::views::inspector::HEADER_BADGE;
        // ▾, Pin and Dock, after the name.
        let buttons = 3.0;
        let title = crate::specs::title(m);
        let identity = app.virtual_of(&m.key).map_or_else(
            || {
                // Not connected: to nothing.
                if seraphim_core::profiles::stand_in_id(&m.gdi_name).is_some() {
                    crate::specs::identity(m, app.brand(m))
                } else {
                    crate::specs::subtitle(&app.i18n, m)
                }
            },
            |v| crate::views::virtual_screens::shown_by(app, v),
        );
        let title_font = theme::title();
        // Only as wide as the name (or what it is) needs, so ▾ follows it rather than
        // sitting with Pin and Dock, where it would read as a window control.
        let wanted = {
            let width = |text: &str, font: egui::FontId| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), font, theme::TEXT)
                    .size()
                    .x
            };
            (theme::ICON_SMALL + MARK_GAP + width(&title, title_font.clone()))
                .max(width(&identity, crate::views::inspector::sub_font()))
        };
        let name_w = (ui.available_width() - side - BADGE_GAP - buttons * (theme::BUTTON_H + 8.0))
            .max(40.0)
            .min(wanted.ceil());
        let (r, _) =
            ui.allocate_exact_size(vec2(side + BADGE_GAP + name_w, side), egui::Sense::hover());
        let badge = Rect::from_min_size(r.min, vec2(side, side));
        let font = crate::views::inspector::header_badge_font();
        let fill = egui::Color32::from_rgb(0x3a, 0x3a, 0x3a);
        let stroke = egui::Color32::from_rgb(0x4a, 0x4a, 0x4a);
        if let Some(v) = app.virtual_of(&m.key) {
            crate::widgets::letter_badge(ui, badge, &v.letter(), font, fill, stroke);
        } else {
            let joined = app.joined_left(&m.key);
            crate::widgets::number_badge(ui, badge, m.number, font, fill, stroke, joined);
        }
        let left = badge.right() + BADGE_GAP;
        // The ☐ / ★ just below the badge's top, the name's capitals centred on it.
        let marker = Rect::from_min_size(
            egui::pos2(left, badge.top() + crate::views::canvas::MARKER_DROP),
            egui::Vec2::splat(theme::ICON_SMALL),
        );
        crate::widgets::monitor_marker(
            ui,
            marker,
            m.primary,
            app.is_audience(&m.key),
            if m.primary { theme::TEXT } else { theme::TEXT3 },
        );
        let cap = title_font.size * crate::widgets::CAP_HEIGHT;
        let probe = ui
            .painter()
            .layout_no_wrap("0".into(), title_font.clone(), theme::TEXT);
        let title_top = marker.center().y - cap / 2.0 - (crate::widgets::baseline(&probe) - cap);
        let title_left = marker.right() + MARK_GAP;
        let tg =
            crate::widgets::truncated(ui, &title, title_font, theme::TEXT, r.right() - title_left);
        let title_rect = Rect::from_min_size(egui::pos2(title_left, title_top), tg.size());
        let elided = tg.elided;
        ui.painter().galley(title_rect.min, tg, theme::TEXT);
        // Cut short: the whole name on hover.
        if elided {
            ui.interact(
                title_rect,
                egui::Id::unique(("show_panel_title", &m.key)),
                egui::Sense::hover(),
            )
            .on_hover_text(&title);
        }
        // What it is and where it's connected, as under its tile's name, ending level with
        // the badge's bottom; whole on hover when it's cut short.
        let sg = crate::widgets::truncated(
            ui,
            &identity,
            crate::views::inspector::sub_font(),
            theme::TEXT3,
            r.right() - left,
        );
        let at = Rect::from_min_size(egui::pos2(left, badge.bottom() - sg.size().y), sg.size());
        let elided = sg.elided;
        ui.painter().galley(at.min, sg, theme::TEXT3);
        if elided {
            let id = egui::Id::unique(("show_panel_identity", &m.key));
            ui.interact(at, id, egui::Sense::hover())
                .on_hover_text(&identity);
        }
        // ▾: another monitor (it's selected, and the panel follows).
        let pick = Btn::icon(Icon::ChevronDown)
            .kind(Kind::Quiet)
            .tip(&t("show-panel-pick-tip"))
            .show(ui);
        crate::widgets::fit_menu(egui::Popup::menu(&pick).gap(4.0), |ui| {
            let gone = app.stand_ins();
            let virtuals = app.virtual_monitors(&[]);
            let rows = app
                .monitors()
                .iter()
                .filter(|o| o.mirror_of.is_none())
                .chain(gone.iter())
                .chain(virtuals.iter().map(|(_, m)| m));
            for other in rows {
                // A disconnected monitor has no number: its icon in the icon's place.
                let title = crate::specs::title(other);
                let (icon, label) = if let Some(v) = app.virtual_of(&other.key) {
                    (None, format!("{} · {title}", v.letter()))
                } else if other.number == 0 {
                    (Some(Icon::ScreenOff), title)
                } else {
                    (None, format!("{} · {title}", other.number))
                };
                if crate::widgets::menu_row(ui, icon, &label, None, true).clicked() {
                    out.push(Command::Select(other.key.clone()));
                    ui.close();
                }
            }
        });
        // Right to left: Dock / Float, Pin.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Dock beside the Inspector, or float in a window of its own. While
            // Ctrl+Shift are held an × that closes the panel, as the widget's exit is.
            let closes = ui.input(|i| i.modifiers.command && i.modifiers.shift);
            let (icon, tip) = if closes {
                (Icon::Close, t("close"))
            } else if docked {
                (Icon::Popup, t("pattern-float-tip"))
            } else {
                (Icon::PopIn, t("pattern-dock-tip"))
            };
            if Btn::icon(icon)
                .kind(Kind::Quiet)
                .on(docked && !closes)
                .tip(&tip)
                .show(ui)
                .clicked()
            {
                out.push(if closes {
                    Command::OpenPatternWindow(None)
                } else {
                    Command::DockPatternWindow(!docked)
                });
            }
            // Pin: the floating panel stays above other windows. Docked, it floats the
            // panel and pins it in one go.
            let pinned = on_top && !docked;
            let icon = if pinned { Icon::PinFilled } else { Icon::Pin };
            let tip = if docked {
                "pattern-pin-docked-tip"
            } else if pinned {
                "pattern-unpin-tip"
            } else {
                "pattern-pin-tip"
            };
            if Btn::icon(icon)
                .kind(Kind::Quiet)
                .on(pinned)
                .tip(&t(tip))
                .show(ui)
                .clicked()
            {
                if docked {
                    out.push(Command::DockPatternWindow(false));
                    out.push(Command::PinPatternWindow(true));
                } else {
                    out.push(Command::PinPatternWindow(!on_top));
                }
            }
        });
    });
}

/// The header's switch labels, at most.
const HEADER_TEXT: f32 = 12.5;
/// A section's switch labels, at most (its halves are half as wide).
const SECTION_TEXT: f32 = 12.0;
/// The sections' titles, to give every section's Preview half the same width.
const SECTION_TITLES: [&str; 4] = ["pw-clock", "pw-media", "pw-masks", "pw-patterns"];
/// Space kept after the widest section title, before Clear.
const TITLE_ROOM: f32 = 6.0;

/// The header's (and each section row's) column: half the content, less half the gap.
fn column(ui: &Ui) -> f32 {
    (WIDTH - ui.spacing().item_spacing.x) / 2.0
}

/// A switch beside a square button fills the rest of its column.
fn beside_button(ui: &Ui) -> f32 {
    column(ui) - theme::BUTTON_H - ui.spacing().item_spacing.x
}

/// Over the pictures, in their columns: Blackout (the panic button, as the canvas's) and
/// FTB, this screen's fade to black; Clear All, as wide as the Live picture.
///
/// FTB fades the screen to black; a double-click switches at once; a right-click blacks
/// out every other screen. Clear All empties every section, puts it in Preview and
/// throws away whatever waits there; Black stays. Dimmed when there's nothing to clear.
pub(super) fn action_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let black = app.is_blacked_out(&m.gdi_name);
    // Nothing set, nothing on the screen, the whites black, and every section where
    // Clear All would leave it (in Preview while Preview is on, else Live).
    let clear = s.staged == Staged::all(app.settings.ui.show_preview)
        && Section::ALL.iter().all(|x| !s.has(*x) && !s.on_air.has(*x))
        && !s.mask_white
        && !s.media_white
        && !s.timer_white;
    ui.horizontal(|ui| {
        crate::views::canvas::panic_button(ui, app, out);
        let w = beside_button(ui);
        // Its fill turns to the Live colour as the screen fades to black (and back as
        // it fades in), in the fade's time; at once after a double-click.
        let level = app.blackout_level(&m.gdi_name);
        if level > 0.0 && level < 1.0 {
            ui.ctx().request_repaint();
        }
        // The open eye while the screen shows, as the tiles' eye; crossed out once black.
        let icon = if black { Icon::ViewOff } else { Icon::View };
        let resp = Btn::new(icon, &t("show-ftb"))
            .blend(theme::live(), level)
            .min_width(w)
            .max_width(w)
            .tip(&t(if black {
                "show-black-on-tip"
            } else {
                "show-black-tip"
            }))
            .show(ui);
        // A click fades; a double-click switches at once, as on the canvas's tiles.
        match crate::widgets::single_or_double(ui, &resp) {
            Some(crate::widgets::Clicks::Single) => {
                out.push(Command::FadeBlackout(m.gdi_name.clone()));
            }
            Some(crate::widgets::Clicks::Double) => {
                out.push(Command::ToggleBlackout(m.gdi_name.clone()));
            }
            None => {}
        }
        // Right-click: every other screen to black, as the eye's.
        let held_open = app.demo_focus == Some(crate::demo::Focus::BlackMenu);
        crate::widgets::blackout_others_menu(&resp, app, &m.gdi_name, held_open, out);
        let tip = crate::dialogs::settings::tip_with_keys(
            app,
            &t(match (clear, app.settings.ui.show_preview) {
                (true, _) => "show-clear-all-none-tip",
                (false, true) => "show-clear-all-tip",
                (false, false) => "show-clear-all-direct-tip",
            }),
            seraphim_core::keymap::Action::ClearScreen,
        );
        let w = column(ui);
        if Btn::new(Icon::ResetAlt, &t("show-clear-all"))
            .enabled(!clear)
            .min_width(w)
            .max_width(w)
            .tip(&tip)
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::ClearAll);
        }
    });
}

/// Under the pictures, in their columns: the Preview toggle (split screen) and Preview;
/// Live, then Sync Settings (every screen set together).
///
/// Preview puts every section in Preview; Live puts them all Live, and clicked again puts
/// them all back in Preview. With Preview off, Preview is dimmed and does nothing, Live
/// is lit and does nothing: everything is Live. The toggle turning Preview off throws
/// away whatever waits in Preview (anywhere); its tip says so then.
pub(super) fn top_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let live = any_live(s);
    let preview = app.settings.ui.show_preview;
    let held = app.show.holds_in_preview();
    let set = Section::ALL.iter().any(|x| s.has(*x));
    let w = beside_button(ui);
    // The sections' switches' type size, so every Preview and Live label is the same
    // size; the header's halves are wider and keep their rings.
    let section_size = fit(ui, app, w / 2.0, SECTION_TEXT).size;
    let header_fit = fit(ui, app, w, section_size.min(HEADER_TEXT));
    let id = egui::Id::unique(("screen switch", m.gdi_name.as_str()));
    ui.horizontal(|ui| {
        let tip = match (preview, held) {
            (false, _) => "show-preview-on-tip",
            (true, true) => "show-preview-held-tip",
            (true, false) => "show-preview-off-tip",
        };
        if Btn::icon(Icon::SplitScreen)
            .on(preview)
            .tip(&t(tip))
            .show(ui)
            .clicked()
        {
            out.push(Command::SetShowPreview(!preview));
        }
        let tip = t(if preview {
            "show-stage-all-tip"
        } else {
            "show-preview-off-half-tip"
        });
        let r = ui
            .allocate_exact_size(vec2(w, theme::BUTTON_H), egui::Sense::hover())
            .0;
        if switch_half(
            ui,
            app,
            id.with(0),
            r,
            Half::Preview,
            preview && !live,
            preview,
            &tip,
            Corners::ButtonLeft,
            header_fit,
        ) {
            edit(out, m, ScreenEdit::StageAll(true));
        }
        let tip = t(match (preview, live) {
            (false, _) => "show-live-direct-tip",
            (true, true) => "show-live-off-tip",
            (true, false) => "show-live-all-tip",
        });
        let r = ui
            .allocate_exact_size(vec2(w, theme::BUTTON_H), egui::Sense::hover())
            .0;
        if switch_half(
            ui,
            app,
            id.with(1),
            r,
            Half::Live,
            live || !preview,
            preview && set,
            &tip,
            Corners::ButtonRight,
            // Lit, outlined in the Live colour.
            header_fit,
        ) {
            edit(out, m, ScreenEdit::StageAll(live));
        }
        let sync = app.settings.ui.sync_screens;
        // A virtual screen is never set with the others.
        let own = app.virtual_of(&m.key).is_some();
        if Btn::icon(Icon::SyncSettings)
            .on(sync && !own)
            .enabled(!own)
            .tip(&t(if sync {
                "show-sync-on-tip"
            } else {
                "show-sync-off-tip"
            }))
            .show(ui)
            .clicked()
        {
            out.push(Command::SyncScreens(m.gdi_name.clone(), !sync));
        }
    });
}

/// Preview and Live side by side, one per column, as the screen would show them: what it
/// would show with every section Live (over the desktop, as on its tile), and what Live
/// shows now. No labels: the outline's colour (accent, red) and the buttons under them
/// say which. With Preview off, the Preview picture is crossed out.
pub(super) fn composite(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let w = column(ui);
    let set = Section::ALL.iter().any(|x| s.has(*x));
    let any = any_live(s);
    let aspect = m.rect.h.max(1) as f32 / m.rect.w.max(1) as f32;
    let h = (w * aspect).min(w * COMPOSITE_TALLEST);
    let preview = app.settings.ui.show_preview;
    let everything = s.preview();
    let level = app.blackout_level(&m.gdi_name);
    if level > 0.0 && level < 1.0 {
        ui.ctx().request_repaint();
    }
    ui.horizontal(|ui| {
        for (screen, live) in [(&everything, false), (&s.live(), true)] {
            // A click does what the button under it does: Preview puts every section in
            // Preview; Live puts them all Live, or (all Live) back in Preview.
            let usable = preview && (!live || set);
            let sense = if usable {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let (r, resp) = ui.allocate_exact_size(vec2(w, h), sense);
            if usable {
                let tip = app.i18n.t(match (live, any) {
                    (false, _) => "show-stage-all-tip",
                    (true, true) => "show-live-off-tip",
                    (true, false) => "show-live-all-tip",
                });
                let resp = resp
                    .on_hover_text(tip)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    edit(out, m, ScreenEdit::StageAll(if live { any } else { true }));
                }
            }
            let p = ui.painter().with_clip_rect(r);
            p.rect_filled(r, egui::CornerRadius::ZERO, theme::BG);
            let color = if live {
                theme::live()
            } else if preview {
                theme::preview()
            } else {
                theme::TEXT3
            };
            if live || preview {
                if let Some(tex) = app.previews.texture(&m.gdi_name) {
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    p.image(tex.id(), r, uv, egui::Color32::WHITE);
                }
                crate::views::layers::paint_screen(ui, app, m, screen, r, live);
                // Black as the screen goes, in the fade's time.
                if live && level > 0.0 {
                    p.rect_filled(
                        r,
                        egui::CornerRadius::ZERO,
                        egui::Color32::from_black_alpha((255.0 * level).round() as u8),
                    );
                }
                // Where Seraphim's own windows sit: Preview outlines them, as the canvas
                // does; Live shows them as the audience sees them, outlined in white.
                // A virtual screen, or one that isn't connected, has no windows on it.
                let there = seraphim_core::profiles::stand_in_id(&m.gdi_name).is_none();
                if there && live {
                    own_windows_live(ui, &p, app, m, r);
                } else if there {
                    crate::views::canvas::self_marker(ui, app, m, r);
                }
            } else {
                // Preview off: crossed out, corner to corner.
                let stroke = egui::Stroke::new(1.0, color);
                p.line_segment([r.left_top(), r.right_bottom()], stroke);
                p.line_segment([r.right_top(), r.left_bottom()], stroke);
            }
            ui.painter().rect_stroke(
                r,
                egui::CornerRadius::ZERO,
                egui::Stroke::new(1.0, color),
                egui::StrokeKind::Outside,
            );
        }
    });
}

/// The composite pictures are never taller than this, times their width (a portrait
/// screen's would push the sections far down).
pub(super) const COMPOSITE_TALLEST: f32 = 0.75;

/// A section's title row: the title (white) on the left; on the right Clear (the section
/// back as it started, in Preview) and, right of it, its Preview | Live switch (one
/// element, two halves). The Live half is as wide as the header's Live button above it,
/// in the Live picture's column; the Preview half takes what the widest section title
/// leaves, at most half the old switch. Editing a section never changes the switch;
/// with nothing set, it can't go Live. With Preview off, the title and Clear only. Clear
/// is an icon, in the Preview colour while there's something to clear.
pub(super) fn section_head(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    section: Section,
    title: &str,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let staged = s.staged.get(section);
    let set = s.has(section);
    let show_preview = app.settings.ui.show_preview;
    let id = egui::Id::unique(("stage switch", m.gdi_name.as_str(), section as u8));
    ui.add_space(6.0);
    let sp = ui.spacing().item_spacing.x;
    let live_w = column(ui);
    // The Preview half: what's left beside the widest title, the same in every section.
    let title_size = theme::wordmark().size;
    let widest_title = SECTION_TITLES
        .iter()
        .map(|id| section_title(ui, &t(id), title_size).size().x)
        .fold(0.0, f32::max);
    // Never narrower than its label at the smallest size, with SECTION_EDGE either side:
    // the label stays inside its border.
    let preview_w = (WIDTH - live_w - theme::BUTTON_H - 2.0 * sp - widest_title - TITLE_ROOM)
        .min(beside_button(ui) / 2.0)
        .max(widest_switch_label(ui, app, SMALLEST) + 2.0 * SECTION_EDGE);
    let title_w = if show_preview {
        WIDTH - live_w - preview_w - theme::BUTTON_H - 2.0 * sp
    } else {
        column(ui)
    };
    // The titles all at one size, smaller when the widest wouldn't fit before Clear.
    let title_size = if widest_title + TITLE_ROOM > title_w {
        (title_size * ((title_w - TITLE_ROOM).max(0.0) / widest_title)).max(SMALLEST)
    } else {
        title_size
    };
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(title_w, theme::BUTTON_H), egui::Sense::hover());
        let g = section_title(ui, title, title_size);
        ui.painter().galley(
            egui::pos2(r.left(), r.center().y - g.size().y / 2.0),
            g,
            theme::TEXT3,
        );
        let enabled = set || s.on_screen(section) || (show_preview && !staged);
        // Clear: an icon, in the Preview colour while there's something to clear.
        let clear = || {
            Btn::icon(Icon::ResetAlt)
                .kind(Kind::Quiet)
                .enabled(enabled)
                .tint(enabled.then(theme::preview))
        };
        // Preview off: Clear alone, at the row's end.
        if !show_preview {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if clear().tip(&t("show-clear-section-tip")).show(ui).clicked() {
                    edit(out, m, ScreenEdit::Clear(section));
                }
            });
            return;
        }
        // Clear first, the switch to its right, flush with the Live picture's edge.
        if clear().tip(&t("show-clear-section-tip")).show(ui).clicked() {
            edit(out, m, ScreenEdit::Clear(section));
        }
        let (r, _) = ui.allocate_exact_size(
            vec2(preview_w + live_w, theme::BUTTON_H),
            egui::Sense::hover(),
        );
        let radius = egui::CornerRadius::same(theme::BUTTON_RADIUS);
        ui.painter().rect_stroke(
            r,
            radius,
            egui::Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
        let split = r.left() + preview_w;
        let left = Rect::from_min_max(r.min, egui::pos2(split, r.bottom()));
        // Both labels the size the narrower Preview half allows; the lit half outlined
        // only while the section has the focus.
        let focused = app.focus.on(&m.gdi_name) == Some(section);
        // The line between the halves, as the border; left out where a lit half's outline
        // takes that edge, or half a pixel of grey would show beside it.
        if !focused {
            let ppp = ui.ctx().pixels_per_point();
            let x = ((split * ppp).floor() + 0.5) / ppp;
            ui.painter().line_segment(
                [egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
                egui::Stroke::new(1.0, theme::LINE),
            );
        }
        let section_fit = Fit {
            outline: focused,
            ..fit(ui, app, left.width(), SECTION_TEXT)
        };
        let right = Rect::from_min_max(egui::pos2(split, r.top()), r.max);
        let live_tip = t(if set {
            "show-live-tip"
        } else {
            "show-live-empty-tip"
        });
        let stage_tip = t("show-stage-tip");
        if switch_half(
            ui,
            app,
            id.with(0),
            left,
            Half::Preview,
            staged,
            true,
            &stage_tip,
            Corners::Left,
            section_fit,
        ) && !staged
        {
            edit(out, m, ScreenEdit::Stage(section, true));
        }
        if switch_half(
            ui,
            app,
            id.with(1),
            right,
            Half::Live,
            !staged,
            set,
            &live_tip,
            Corners::Right,
            section_fit,
        ) && staged
        {
            edit(out, m, ScreenEdit::Stage(section, false));
        }
    });
    ui.add_space(6.0);
}

/// A switch half's label, in capitals: PREVIEW, LIVE.
fn switch_label(app: &SeraphimApp, id: &str) -> String {
    app.i18n.t(id).to_uppercase()
}

/// Which half of a Preview | Live switch.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Half {
    Preview,
    Live,
}

/// Which corners of a half are rounded: only the outer ones, the inner ones square.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Corners {
    Left,
    Right,
    /// The left of two buttons side by side, each with its own grey border: square
    /// where they face each other.
    ButtonLeft,
    /// The right half of two buttons side by side: no corner radius where they meet.
    ButtonRight,
}

/// One half of a Preview | Live switch in `r`, with no fill: lit, its label (and Live's
/// dot in a ring) take its colour ([`theme::preview`], [`theme::live`]), and it's
/// outlined in it when the [`Fit`] says. Not `usable`: dimmed and not clickable. Whether
/// it was clicked. Its label's size is the switch's [`Fit`], shared by both halves.
#[expect(
    clippy::too_many_arguments,
    reason = "one drawing call, its parts named"
)]
fn switch_half(
    ui: &mut Ui,
    app: &SeraphimApp,
    id: egui::Id,
    r: Rect,
    half: Half,
    lit: bool,
    usable: bool,
    tip: &str,
    corners: Corners,
    fit: Fit,
) -> bool {
    // Live carries the dot in a ring, as on air; Preview has no mark.
    let (icon, label, lit_color) = match half {
        Half::Preview => (None, "show-stage", theme::preview()),
        Half::Live => (Some(Icon::RadioButtonChecked), "show-live", theme::live()),
    };
    let br = theme::BUTTON_RADIUS;
    let radius = match corners {
        Corners::Left | Corners::ButtonLeft => egui::CornerRadius {
            nw: br,
            sw: br,
            ne: 0,
            se: 0,
        },
        Corners::Right | Corners::ButtonRight => egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: br,
            se: br,
        },
    };
    if matches!(corners, Corners::ButtonLeft | Corners::ButtonRight) {
        ui.painter().rect_stroke(
            r,
            radius,
            egui::Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
    }
    let sense = if usable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let mut resp = ui.interact(r, id, sense).on_hover_text(tip);
    if usable {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let color = if lit {
        lit_color
    } else if !usable {
        theme::TEXT3.gamma_multiply(DISABLED_ALPHA)
    } else if resp.hovered() {
        theme::TEXT2
    } else {
        theme::TEXT3
    };
    let p = ui.painter();
    if lit && fit.outline {
        p.rect_stroke(
            r,
            radius,
            egui::Stroke::new(SWITCH_STROKE, lit_color),
            egui::StrokeKind::Inside,
        );
    }
    let text = p.layout_no_wrap(
        switch_label(app, label),
        egui::FontId::new(fit.size, theme::semibold()),
        color,
    );
    // The label in the middle, the ring to its left where there's room for it on both
    // sides: the labels line up with those of the switches above and below.
    let ring = theme::ICON_SMALL + RING_GAP;
    let left = r.center().x - text.size().x / 2.0;
    if let Some(icon) = icon
        && 2.0 * (ring + SIDE_ROOM) + text.size().x <= r.width()
    {
        icon.paint(
            ui,
            Rect::from_center_size(
                egui::pos2(left - ring + theme::ICON_SMALL / 2.0, r.center().y),
                vec2(theme::ICON_SMALL, theme::ICON_SMALL),
            ),
            color,
        );
    }
    // Centered on what's drawn (the capitals), not the line's height.
    let ink = text.mesh_bounds.center().y;
    ui.painter()
        .galley(egui::pos2(left, r.center().y - ink), text, color);
    usable && resp.clicked()
}

/// Room between a switch half's edge and what it draws.
const SIDE_ROOM: f32 = 10.0;
/// Between a half's ring and its label.
const RING_GAP: f32 = 6.0;
/// The smallest a half's label gets to keep its room.
const SMALLEST: f32 = 10.5;
/// How much smaller a label gets at each try: half a point, fine enough that the label
/// keeps as much size as fits; smaller only takes more tries (once per width).
const SHRINK_STEP: f32 = 0.5;

/// How both halves of a switch draw their labels, the same for both: the type size; and
/// whether the lit half is outlined in its colour (the header's always, a section's
/// while it has the focus; else only its label is coloured).
#[derive(Clone, Copy)]
struct Fit {
    size: f32,
    outline: bool,
}

/// Room kept between a section's Next label and its half's edges, at the smallest size:
/// as much as the header's halves keep ([`SIDE_ROOM`]), so it doesn't look squeezed.
const SECTION_EDGE: f32 = SIDE_ROOM;

/// The wider of the Preview and Live labels at `size`.
fn widest_switch_label(ui: &Ui, app: &SeraphimApp, size: f32) -> f32 {
    ["show-stage", "show-live"]
        .iter()
        .map(|id| {
            ui.painter()
                .layout_no_wrap(
                    switch_label(app, id),
                    egui::FontId::new(size, theme::semibold()),
                    theme::TEXT,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max)
}

/// The fit for halves `w` wide, from `size` down: SIDE_ROOM either side of the longer
/// label, else the label smaller, down to SMALLEST. Outlined. Kept between frames: it
/// changes only with the width, the size or the language.
fn fit(ui: &Ui, app: &SeraphimApp, w: f32, size: f32) -> Fit {
    let labels = [
        switch_label(app, "show-stage"),
        switch_label(app, "show-live"),
    ];
    let key = egui::Id::unique(("switch fit", w.to_bits(), size.to_bits(), &labels));
    if let Some(fit) = ui.ctx().data(|d| d.get_temp::<Fit>(key)) {
        return fit;
    }
    let room = w - 2.0 * SIDE_ROOM;
    let mut size = size;
    while widest_switch_label(ui, app, size) > room && size > SMALLEST {
        size = (size - SHRINK_STEP).max(SMALLEST);
    }
    let fit = Fit {
        size,
        outline: true,
    };
    ui.ctx().data_mut(|d| d.insert_temp(key, fit));
    fit
}

/// The lit half's outline.
pub(super) const SWITCH_STROKE: f32 = 1.5;

/// How strongly a half shows when it can't be clicked.
pub(super) const DISABLED_ALPHA: f32 = 0.5;

/// A section's title at `size`: in capitals, as big as the SERAPHIM wordmark where it
/// fits, so it stands out from the controls under it.
fn section_title(ui: &Ui, text: &str, size: f32) -> std::sync::Arc<egui::Galley> {
    let font = egui::FontId::new(size, theme::semibold());
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        egui::TextFormat {
            font_id: font.clone(),
            color: theme::TEXT3,
            extra_letter_spacing: font.size * SECTION_TITLE_SPACING,
            ..Default::default()
        },
    );
    ui.painter().layout_job(job)
}

/// A section title's letters apart, as a share of its size (as the small capitals').
const SECTION_TITLE_SPACING: f32 = 0.07;

/// Seraphim's own windows (the main window, with ꙮ, and the floating Show panel) where
/// they cover `m`'s screen, on its Live picture `r`, as the audience sees them: hidden
/// from capture, the previews leave them out, so their ground fills their place; either
/// way outlined in white, set apart from the screen's own picture as on the canvas.
fn own_windows_live(ui: &Ui, p: &egui::Painter, app: &SeraphimApp, m: &Monitor, r: Rect) {
    let fill = app.settings.window.hide_from_capture;
    let sx = r.width() / m.rect.w.max(1) as f32;
    let sy = r.height() / m.rect.h.max(1) as f32;
    let shadow = egui::Color32::from_black_alpha(110);
    for (win, mark) in [(app.self_rect, true), (app.panel_rect, false)] {
        let Some(w) = win.and_then(|w| crate::previews::intersect(w, m.rect)) else {
            continue;
        };
        let mapped = Rect::from_min_size(
            egui::pos2(
                r.left() + (w.x - m.rect.x) as f32 * sx,
                r.top() + (w.y - m.rect.y) as f32 * sy,
            ),
            vec2(w.w as f32 * sx, w.h as f32 * sy),
        );
        if fill {
            p.rect_filled(mapped, egui::CornerRadius::ZERO, theme::BG2);
        }
        p.rect_stroke(
            mapped,
            egui::CornerRadius::ZERO,
            egui::Stroke::new(1.0, shadow),
            egui::StrokeKind::Outside,
        );
        p.rect_stroke(
            mapped,
            egui::CornerRadius::ZERO,
            egui::Stroke::new(1.0, egui::Color32::WHITE),
            egui::StrokeKind::Inside,
        );
        if mark && fill {
            let size = (mapped.width().min(mapped.height()) * 0.4).clamp(8.0, 28.0);
            let glyph = Rect::from_center_size(mapped.center(), vec2(size, size));
            Icon::Seraphim.paint(ui, glyph, egui::Color32::WHITE);
        }
    }
}
