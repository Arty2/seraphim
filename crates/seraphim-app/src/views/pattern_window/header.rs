//! The panel's header: its title bar (with Black), the Preview and Live pictures, and
//! the whole screen's Preview | Live switch; and each section's heading row.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};
use egui::{Align, Layout, Rect, RichText, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::show::{Screen, Section};

use super::{WIDTH, any_live, edit};

/// The monitor it works on (number, mark, name) with ▾ to pick another, then Black,
/// Pin (the floating panel stays on top) and Dock / Float, on one line. Docked in the
/// Tabular view or floating, Close too; docked in the Graphical view, the canvas's Show
/// button and Esc close it. Floating, the rest of the line moves the window (it has no
/// title bar).
pub(super) fn title_bar(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let docked = app.settings.ui.patterns_docked;
    let on_top = app.pattern_window.as_ref().is_some_and(|w| w.on_top);
    // Only the Tabular view lacks the canvas's Show button to close a docked panel with.
    let close = !docked || app.settings.ui.view == seraphim_core::settings::View::Tabular;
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
        let (badge, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
        crate::widgets::number_badge(
            ui,
            badge,
            m.number,
            egui::FontId::new(13.0, theme::semibold()),
            egui::Color32::from_rgb(0x3a, 0x3a, 0x3a),
            egui::Color32::from_rgb(0x4a, 0x4a, 0x4a),
            false,
        );
        let (mark, _) = ui.allocate_exact_size(vec2(theme::ICON_SMALL, 24.0), egui::Sense::hover());
        crate::widgets::monitor_marker(
            ui,
            Rect::from_center_size(mark.center(), vec2(theme::ICON_SMALL, theme::ICON_SMALL)),
            m.primary,
            app.is_audience(&m.key),
            if m.primary { theme::TEXT } else { theme::TEXT3 },
        );
        // A long name is cut with "…" (whole on hover), leaving room for ▾ and the
        // buttons on the right.
        let buttons = if close { 5.0 } else { 4.0 };
        let room = (ui.available_width() - buttons * (theme::BUTTON_H + 8.0)).max(40.0);
        ui.scope(|ui| {
            ui.set_max_width(room);
            ui.add(
                egui::Label::new(
                    RichText::new(crate::specs::title(m))
                        .font(egui::FontId::new(13.5, theme::semibold()))
                        .color(theme::TEXT),
                )
                // Not selectable: a drag on it moves the floating window.
                .selectable(false)
                .truncate(),
            );
        });
        // ▾: another monitor (it's selected, and the panel follows).
        let pick = Btn::icon(Icon::ChevronDown)
            .kind(Kind::Quiet)
            .tip(&t("show-panel-pick-tip"))
            .show(ui);
        egui::Popup::menu(&pick)
            .frame(crate::widgets::popup_frame())
            .show(|ui| {
                for other in app.monitors().iter().filter(|o| o.mirror_of.is_none()) {
                    let label = format!("{} · {}", other.number, crate::specs::title(other));
                    if crate::widgets::menu_row(ui, None, &label, None, true).clicked() {
                        out.push(Command::Select(other.key.clone()));
                        ui.close();
                    }
                }
            });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if close
                && Btn::icon(Icon::Close)
                    .kind(Kind::Quiet)
                    .tip(&t("close"))
                    .show(ui)
                    .clicked()
            {
                out.push(Command::OpenPatternWindow(None));
            }
            // Dock beside the Inspector, or float in a window of its own.
            let (icon, tip) = if docked {
                (Icon::Popup, t("pattern-float-tip"))
            } else {
                (Icon::PopIn, t("pattern-dock-tip"))
            };
            if Btn::icon(icon)
                .kind(Kind::Quiet)
                .on(docked)
                .tip(&tip)
                .show(ui)
                .clicked()
            {
                out.push(Command::DockPatternWindow(!docked));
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
            black_button(ui, app, m, out);
        });
    });
}

/// Black: fades the screen to black, as the panic eye does for the audience's screens;
/// right-click blacks out every other screen.
fn black_button(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let black = app.is_blacked_out(&m.gdi_name);
    let resp = Btn::icon(Icon::ViewOff)
        .on(black)
        .tip(&t(if black {
            "show-black-on-tip"
        } else {
            "show-black-tip"
        }))
        .show(ui);
    if resp.clicked() {
        out.push(Command::FadeBlackout(m.gdi_name.clone()));
    }
    let held_open = app.demo_focus == Some(crate::demo::Focus::BlackMenu);
    crate::widgets::blackout_others_menu(&resp, app, &m.gdi_name, held_open, out);
}

/// The whole screen's Preview | Live switch, full width.
///
/// Live is lit while anything set is Live, Preview otherwise. Preview puts every section
/// in Preview; Live puts them all Live, and clicked again puts them all back in Preview.
pub(super) fn top_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let live = any_live(s);
    let tips = [
        t("show-stage-all-tip"),
        t(if live {
            "show-live-off-tip"
        } else {
            "show-live-all-tip"
        }),
    ];
    let id = egui::Id::unique(("screen switch", m.gdi_name.as_str()));
    let set = Section::ALL.iter().any(|x| s.has(*x));
    match preview_live(ui, app, id, vec2(WIDTH, theme::BUTTON_H), !live, set, &tips) {
        Some(true) => edit(out, m, ScreenEdit::StageAll(true)),
        Some(false) => edit(out, m, ScreenEdit::StageAll(live)),
        None => {}
    }
}

/// Preview and Live side by side, as the screen would show them: what Live shows now,
/// and what it would show with every section Live (over the desktop, as on its tile).
/// No labels: the outline's colour (accent, red) and the switch under them say which.
pub(super) fn composite(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen) {
    let gap = ui.spacing().item_spacing.x;
    let w = (WIDTH - gap) / 2.0;
    let aspect = m.rect.h.max(1) as f32 / m.rect.w.max(1) as f32;
    let h = (w * aspect).min(w * COMPOSITE_TALLEST);
    let everything = Screen {
        staged: seraphim_core::show::Staged::default(),
        ..s.clone()
    };
    let black = app.is_blacked_out(&m.gdi_name);
    ui.horizontal(|ui| {
        for (screen, live) in [(&everything, false), (&s.live(), true)] {
            ui.vertical(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
                let p = ui.painter().with_clip_rect(r);
                p.rect_filled(r, egui::CornerRadius::ZERO, theme::BG);
                if let Some(tex) = app.previews.texture(&m.gdi_name) {
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    p.image(tex.id(), r, uv, egui::Color32::WHITE);
                }
                crate::views::layers::paint_screen(ui, app, m, screen, r);
                if live && black {
                    p.rect_filled(r, egui::CornerRadius::ZERO, egui::Color32::BLACK);
                }
                let color = if live {
                    theme::LIVE_RED
                } else {
                    theme::accent()
                };
                ui.painter().rect_stroke(
                    r,
                    egui::CornerRadius::ZERO,
                    egui::Stroke::new(1.0, color),
                    egui::StrokeKind::Outside,
                );
            });
        }
    });
}

/// The composite pictures are never taller than this, times their width (a portrait
/// screen's would push the sections far down).
pub(super) const COMPOSITE_TALLEST: f32 = 0.75;

/// A section's heading row: its name on the left, then its Preview | Live switch and
/// Reset (the section back as it started, in Preview) on the right. Editing a section
/// never changes the switch; with nothing set, it can't go Live.
pub(super) fn section_heading(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    section: Section,
    name: &str,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let staged = s.staged.get(section);
    let set = s.has(section);
    let id = egui::Id::unique(("stage switch", m.gdi_name.as_str(), section as u8));
    let tips = [
        t("show-stage-tip"),
        t(if set {
            "show-live-tip"
        } else {
            "show-live-empty-tip"
        }),
    ];
    ui.add_space(6.0);
    let line = vec2(WIDTH, theme::BUTTON_H);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        crate::widgets::caps_label(ui, name);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if Btn::icon(Icon::Reset)
                .kind(Kind::Quiet)
                .enabled(set || !staged)
                .tip(&t("show-reset-section-tip"))
                .show(ui)
                .clicked()
            {
                edit(out, m, ScreenEdit::Clear(section));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // Pushed right: the switch ends where Reset begins.
                let gap = ui.available_width() - SECTION_SWITCH_W;
                ui.add_space(gap.max(0.0));
                if let Some(preview) = preview_live(
                    ui,
                    app,
                    id,
                    vec2(SECTION_SWITCH_W, SECTION_SWITCH_H),
                    staged,
                    set,
                    &tips,
                ) && preview != staged
                {
                    edit(out, m, ScreenEdit::Stage(section, preview));
                }
            });
        });
    });
    ui.add_space(6.0);
}

/// A section's switch, narrower and lower than the whole screen's, so the section's
/// name fits left of it (the mockup's 176 × 30).
const SECTION_SWITCH_W: f32 = 176.0;
const SECTION_SWITCH_H: f32 = 30.0;

/// A Preview | Live switch of `size`, with no fill: the lit half is outlined all round in
/// its color (the accent for Preview, the audience red for Live), and its ring and label
/// take that color. Which half was clicked: `Some(true)` for Preview.
pub(super) fn preview_live(
    ui: &mut Ui,
    app: &SeraphimApp,
    id: egui::Id,
    size: egui::Vec2,
    preview_on: bool,
    live_ok: bool,
    tips: &[String; 2],
) -> Option<bool> {
    let t = |id: &str| app.i18n.t(id);
    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let radius = egui::CornerRadius::same(theme::BUTTON_RADIUS);
    ui.painter().rect_stroke(
        r,
        radius,
        egui::Stroke::new(1.0, theme::LINE),
        egui::StrokeKind::Inside,
    );
    let halves = [
        (
            Rect::from_min_max(r.min, egui::pos2(r.center().x, r.bottom())),
            true,
            Icon::RadioButton,
            "show-stage",
            theme::accent(),
        ),
        (
            Rect::from_min_max(egui::pos2(r.center().x, r.top()), r.max),
            false,
            Icon::RadioButtonChecked,
            "show-live",
            theme::LIVE_RED,
        ),
    ];
    let mut clicked = None;
    for (k, (half, preview, icon, label, lit)) in halves.into_iter().enumerate() {
        let on = preview_on == preview;
        // Live with nothing to show: shown, but it can't be clicked.
        let usable = preview || live_ok;
        let sense = if usable {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let mut resp = ui.interact(half, id.with(k), sense).on_hover_text(&tips[k]);
        if usable {
            resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        let color = if on {
            lit
        } else if !usable {
            theme::TEXT3.gamma_multiply(DISABLED_ALPHA)
        } else if resp.hovered() {
            theme::TEXT2
        } else {
            theme::TEXT3
        };
        let p = ui.painter();
        if on {
            p.rect_stroke(
                half,
                radius,
                egui::Stroke::new(SWITCH_STROKE, lit),
                egui::StrokeKind::Inside,
            );
        }
        let text = p.layout_no_wrap(t(label), egui::FontId::new(12.5, theme::semibold()), color);
        let tw = theme::ICON_SMALL + 6.0 + text.size().x;
        let left = half.center().x - tw / 2.0;
        // The ring and the label on one line, centered together.
        icon.paint(
            ui,
            Rect::from_center_size(
                egui::pos2(left + theme::ICON_SMALL / 2.0, half.center().y),
                vec2(theme::ICON_SMALL, theme::ICON_SMALL),
            ),
            color,
        );
        // Centered on what's drawn (the capitals), not the line's height.
        let ink = text.mesh_bounds.center().y;
        ui.painter().galley(
            egui::pos2(left + theme::ICON_SMALL + 6.0, half.center().y - ink),
            text,
            color,
        );
        if resp.clicked() {
            clicked = Some(preview);
        }
    }
    clicked
}

/// The lit half's outline.
pub(super) const SWITCH_STROKE: f32 = 1.5;

/// How strongly Live shows when there's nothing to put Live.
pub(super) const DISABLED_ALPHA: f32 = 0.5;
