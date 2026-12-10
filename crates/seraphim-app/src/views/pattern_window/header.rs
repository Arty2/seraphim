//! The panel's header: its title bar, the Preview and Live pictures, and the
//! Preview | Live switch with Black.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};
use egui::{Align, Layout, Rect, RichText, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::show::{Screen, Section};

use super::{WIDTH, any_live, edit};

/// The monitor it works on (number, mark, name) with ▾ to pick another, then Pin (the
/// floating panel stays on top), Dock / Float and, docked, Close (floating, the window's
/// own × closes it). All of it is centered on one line.
pub(super) fn title_bar(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let docked = app.settings.ui.patterns_docked;
    let on_top = app.pattern_window.as_ref().is_some_and(|w| w.on_top);
    let line = vec2(ui.available_width(), theme::BUTTON_H);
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
        const BUTTONS_W: f32 = 204.0;
        let room = (ui.available_width() - BUTTONS_W).max(40.0);
        ui.scope(|ui| {
            ui.set_max_width(room);
            ui.add(
                egui::Label::new(
                    RichText::new(crate::specs::title(m))
                        .font(egui::FontId::new(13.5, theme::semibold()))
                        .color(theme::TEXT),
                )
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
            if docked
                && Btn::icon(Icon::Close)
                    .kind(Kind::Quiet)
                    .tip(&t("close"))
                    .show(ui)
                    .clicked()
            {
                out.push(Command::OpenPatternWindow(None));
            }
            // Preview: set up out of sight, then put Live. Off, every change goes Live.
            let preview = app.settings.ui.show_preview;
            let held = app.show.holds_in_preview();
            let tip = if !preview {
                "show-preview-on-tip"
            } else if held {
                "show-preview-held-tip"
            } else {
                "show-preview-off-tip"
            };
            if Btn::icon(Icon::RadioButton)
                .kind(Kind::Quiet)
                .on(preview)
                .enabled(!preview || !held)
                .tip(&t(tip))
                .show(ui)
                .clicked()
            {
                out.push(Command::SetShowPreview(!preview));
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
        });
    });
}

/// The whole screen's Preview | Live switch, and Black (a square button) right of it.
/// With Preview off, only Black, where it always is.
///
/// Live is lit while anything set is Live, Preview otherwise. Preview puts every section
/// in Preview; Live puts them all Live, and clicked again puts them all back in Preview.
/// Black fades the screen to black, as the panic eye does for the audience's screens.
pub(super) fn top_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let live = any_live(s);
    let black = app.is_blacked_out(&m.gdi_name);
    let preview = app.settings.ui.show_preview;
    ui.horizontal(|ui| {
        let w = WIDTH - theme::BUTTON_H - ui.spacing().item_spacing.x;
        if !preview {
            // Every change is Live: no switch, Black on the right.
            ui.add_space(w);
        }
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
        if preview {
            match preview_live(ui, app, id, w, !live, set, &tips) {
                Some(true) => edit(out, m, ScreenEdit::StageAll(true)),
                Some(false) => edit(out, m, ScreenEdit::StageAll(live)),
                None => {}
            }
        }
        // On: solid red, as the audio row's Mute when muted.
        let resp = Btn::icon(Icon::ViewOff)
            .kind(if black { Kind::Danger } else { Kind::Normal })
            .tip(&t(if black {
                "show-black-on-tip"
            } else {
                "show-black-tip"
            }))
            .show(ui);
        if resp.clicked() {
            out.push(Command::FadeBlackout(m.gdi_name.clone()));
        }
        // Right-click: every other screen to black, as the eye's.
        let held_open = app.demo_focus == Some(crate::demo::Focus::BlackMenu);
        crate::widgets::blackout_others_menu(&resp, app, &m.gdi_name, held_open, out);
    });
}

/// Preview and Live side by side, as the screen would show them: what Live shows now,
/// and what it would show with every section Live (over the desktop, as on its tile).
/// No labels: the outline's colour (accent, red) and the switch under them say which.
/// With Preview off, Live alone, centered, as tall as the pair would be.
pub(super) fn composite(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen) {
    let gap = ui.spacing().item_spacing.x;
    let half = (WIDTH - gap) / 2.0;
    let aspect = m.rect.h.max(1) as f32 / m.rect.w.max(1) as f32;
    let h = (half * aspect).min(half * COMPOSITE_TALLEST);
    let preview = app.settings.ui.show_preview;
    // Live alone keeps the pair's height (the header doesn't grow), at the screen's own
    // shape: narrower than half for a tall screen, never wider.
    let w = if preview { half } else { h / aspect };
    let everything = Screen {
        staged: seraphim_core::show::Staged::default(),
        ..s.clone()
    };
    let black = app.is_blacked_out(&m.gdi_name);
    let live_now = s.live();
    let pictures: &[(&Screen, bool)] = if preview {
        &[(&everything, false), (&live_now, true)]
    } else {
        &[(&live_now, true)]
    };
    ui.horizontal(|ui| {
        if !preview {
            ui.add_space((WIDTH - w) / 2.0);
        }
        for &(screen, live) in pictures {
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

/// A section's Preview | Live switch, and Reset right of it (the section back as it
/// started, in Preview). Editing a section never changes the switch; with nothing set,
/// it can't go Live. With Preview off, only Reset.
pub(super) fn stage_switch(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    section: Section,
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
    let show_preview = app.settings.ui.show_preview;
    ui.horizontal(|ui| {
        let w = WIDTH - theme::BUTTON_H - ui.spacing().item_spacing.x;
        if !show_preview {
            // Every change is Live: Reset alone, where it always is.
            ui.add_space(w);
        } else if let Some(preview) = preview_live(ui, app, id, w, staged, set, &tips)
            && preview != staged
        {
            edit(out, m, ScreenEdit::Stage(section, preview));
        }
        if Btn::icon(Icon::ResetAlt)
            .kind(Kind::Quiet)
            .enabled(set || (show_preview && !staged))
            .tip(&t("show-reset-section-tip"))
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::Clear(section));
        }
    });
    ui.add_space(6.0);
}

/// A Preview | Live switch `w` wide, with no fill: the lit half is outlined all round in
/// its color (the accent for Preview, the audience red for Live), and its ring and label
/// take that color. Which half was clicked: `Some(true)` for Preview.
pub(super) fn preview_live(
    ui: &mut Ui,
    app: &SeraphimApp,
    id: egui::Id,
    w: f32,
    preview_on: bool,
    live_ok: bool,
    tips: &[String; 2],
) -> Option<bool> {
    let t = |id: &str| app.i18n.t(id);
    let (r, _) = ui.allocate_exact_size(vec2(w, theme::BUTTON_H), egui::Sense::hover());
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
