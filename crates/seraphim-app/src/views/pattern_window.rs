//! The Show panel: what a screen shows, in four sections (Timer, Media, Masks,
//! Patterns), each in Preview or Live, under a header that stays put. Floating, it's a window of its own beside
//! Seraphim's (default); docked, a pane right of the canvas, beside the Inspector. It
//! works on the selected monitor (its title bar picks another); pinned, it stays on top.
//! It closes with × or Esc, and stays open while you work elsewhere.

use egui::{Align, Layout, Rect, RichText, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::patterns::Pattern;
use seraphim_core::settings::ImageFit;
use seraphim_core::show::{ClockMode, MASK_PRESETS, Mask, Screen, Section};

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, LiveMark, caps_heading, chosen_outline};

/// The content's width: four pattern tiles across. The panel is always this wide.
const WIDTH: f32 = 4.0 * 84.0;
/// The panel's width, with its padding and the scroll bar's gutter.
const PANEL_W: f32 = WIDTH + 2.0 * PAD + SCROLL_GUTTER;
/// Whether a section's content is on the screen, waiting on Stage, or not set.
fn mark_of(s: &Screen, section: Section) -> LiveMark {
    if !s.has(section) {
        LiveMark::None
    } else if s.staged.get(section) {
        LiveMark::Waiting
    } else {
        LiveMark::Live
    }
}

/// Draws one of the panel's sections.
type SectionFn = fn(&mut Ui, &SeraphimApp, &Monitor, &Screen, &mut Vec<Command>);

/// Padding around it.
const PAD: f32 = 14.0;
/// Room for the scroll bar beside the content, so it never covers or clips it.
const SCROLL_GUTTER: f32 = 12.0;
/// The gap between the recent pictures under the current one.
const RECENT_GAP: f32 = 8.0;
/// How many recent pictures show under the current one, side by side.
const RECENT_SHOWN: usize = seraphim_core::settings::RECENT_IMAGES - 1;
/// A video's icon on the current media, which has no preview: big enough to read as its
/// picture.
const VIDEO_ICON: f32 = 28.0;
/// How dark the disc behind a video's icon is, over its preview.
const VIDEO_ICON_BACK_ALPHA: u8 = 140;
/// A video's name under the Media heading, in characters before it's shortened (the
/// section's width in small type).
const VIDEO_NAME_CHARS: usize = 32;
/// The typed countdown's longest entry: four digits and a colon (`18:30`).
const TYPED_CHARS: usize = seraphim_core::show::TYPED_DIGITS + 1;

/// The monitor it works on, and its title: the number in brackets and the nickname (or
/// model), as `[ 2 ] Left Dell`.
fn target(app: &SeraphimApp) -> Option<(Monitor, String)> {
    let m = app.pattern_target().cloned()?;
    let title = app.i18n.t_args(
        "pattern-window-title",
        &[
            ("n", m.number.into()),
            ("name", crate::specs::title(&m).into()),
        ],
    );
    Some((m, title))
}

/// Docked: the pane right of the canvas. Call before the canvas, after the Inspector.
pub fn docked(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    if app.pattern_window.is_none() || !app.settings.ui.patterns_docked {
        return;
    }
    let Some((m, _)) = target(app) else {
        out.push(Command::OpenPatternWindow(None));
        return;
    };
    egui::Panel::right("patterns_dock")
        .exact_size(PANEL_W)
        .resizable(false)
        .frame(panel_frame())
        .show(ui, |ui| panel(ui, app, &m, "patterns_dock_scroll", out));
    escape_closes(ui, out);
}

/// Floating: a window of its own (where the system allows; otherwise egui draws it in
/// Seraphim's window, where it can't be dragged about).
pub fn floating(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    if app.pattern_window.is_none() || app.settings.ui.patterns_docked {
        return;
    }
    let Some((m, title)) = target(app) else {
        out.push(Command::OpenPatternWindow(None));
        return;
    };
    let builder = egui::ViewportBuilder::default()
        .with_title(&title)
        .with_inner_size([PANEL_W, 640.0])
        // Only the height changes.
        .with_min_inner_size([PANEL_W, 240.0])
        .with_max_inner_size([PANEL_W, f32::INFINITY])
        .with_resizable(true)
        // Only close: the pane's own header has Dock (and Pin).
        .with_minimize_button(false)
        .with_maximize_button(false)
        // Pinned, or while an overlay covers a screen: never under the overlays.
        .with_window_level(
            if app.pattern_window.as_ref().is_some_and(|w| w.on_top) || app.overlays_up() {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            },
        );
    ui.ctx().show_viewport_immediate(
        egui::ViewportId::from_hash_of("patterns"),
        builder,
        |ui, _| {
            egui::CentralPanel::default()
                .frame(panel_frame())
                .show(ui, |ui| panel(ui, app, &m, "patterns_float_scroll", out));
            if ui.input(|i| i.viewport().close_requested()) {
                out.push(Command::OpenPatternWindow(None));
            }
            escape_closes(ui, out);
        },
    );
}

/// The floating panel's window title, while it's open and floating.
pub fn window_title(app: &SeraphimApp) -> Option<String> {
    if app.pattern_window.is_none() || app.settings.ui.patterns_docked {
        return None;
    }
    target(app).map(|(_, title)| title)
}

/// The panel's frame: padded, except at the bottom, where the sections scroll to the
/// edge.
fn panel_frame() -> egui::Frame {
    let pad = PAD as i8;
    egui::Frame::new()
        .fill(theme::BG2)
        .inner_margin(egui::Margin {
            left: pad,
            right: pad,
            top: pad,
            bottom: 0,
        })
}

fn escape_closes(ui: &Ui, out: &mut Vec<Command>) {
    let esc =
        ui.input(|i| i.key_pressed(egui::Key::Escape)) && !ui.ctx().egui_wants_keyboard_input();
    if esc {
        out.push(Command::OpenPatternWindow(None));
    }
}

/// The panel: its header, which stays put (the title bar, Preview and Live side by side,
/// the Preview | Live switch and Black) and a line, over the four sections, which scroll
/// just under the line. With the pointer over it (and no field typed in), the timer keys
/// work on its monitor ([`timer_keys`]), Enter starts or pauses, and Shift+Space switches
/// the section under the pointer between Preview and Live (over the header: all of them).
fn panel(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, scroll_id: &str, out: &mut Vec<Command>) {
    if !ui.ctx().egui_wants_keyboard_input() && ui.ui_contains_pointer() {
        timer_keys(ui.ctx(), app, m, out);
        let has_clock = app.show.screen(&m.key.id()).clock.is_some();
        if has_clock && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            edit(out, m, ScreenEdit::StartPause);
        }
    }
    let screen = app.show.screen(&m.key.id());
    let head = ui
        .scope(|ui| {
            ui.set_max_width(WIDTH);
            title_bar(ui, app, m, out);
            ui.add_space(8.0);
            composite(ui, app, m, &screen);
            ui.add_space(8.0);
            top_row(ui, app, m, &screen, out);
            ui.add_space(8.0);
        })
        .response
        .rect;
    let shift_space = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Space);
    if !ui.ctx().egui_wants_keyboard_input()
        && ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| head.contains(p))
        && ui.input_mut(|i| i.consume_shortcut(&shift_space))
    {
        edit(out, m, ScreenEdit::StageAll(any_live(&screen)));
    }
    // The line under the header; the sections scroll right below it.
    // It runs edge to edge.
    let y = ui.cursor().top();
    ui.painter().hline(
        ui.max_rect().expand2(vec2(PAD, 0.0)).x_range(),
        y,
        egui::Stroke::new(1.0, theme::LINE),
    );
    ui.add_space(1.0);
    let gap = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = gap;
            ui.add_space(PAD);
            body(ui, app, m, &screen, out);
        });
}

/// Whether anything set on the screen is Live.
fn any_live(s: &Screen) -> bool {
    Section::ALL.iter().any(|x| s.has(*x) && !s.staged.get(*x))
}

/// The four sections, one under another.
fn body(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, screen: &Screen, out: &mut Vec<Command>) {
    ui.set_width(WIDTH);
    let sections: [(SectionFn, Section); 4] = [
        (clock_section, Section::Timer),
        (media_section, Section::Media),
        (mask_section, Section::Mask),
        (pattern_section, Section::Pattern),
    ];
    // Each section's area, for Shift+Space (Preview ↔ Live for the one under the pointer).
    let mut areas: Vec<(Rect, Section)> = Vec::new();
    for (section, which) in sections {
        let r = ui
            .scope(|ui| section(ui, app, m, screen, out))
            .response
            .rect;
        if app.demo_focus == Some(crate::demo::Focus::Section(which)) {
            ui.scroll_to_rect(r, Some(egui::Align::TOP));
        }
        areas.push((r, which));
    }
    let shift_space = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Space);
    if !ui.ctx().egui_wants_keyboard_input()
        && let Some(p) = ui.ctx().pointer_hover_pos()
        && let Some((_, which)) = areas.iter().find(|(r, _)| r.contains(p))
        && ui.input_mut(|i| i.consume_shortcut(&shift_space))
    {
        edit(
            out,
            m,
            ScreenEdit::Stage(*which, !screen.staged.get(*which)),
        );
    }
    // Room under the last row, so scrolled to the end it isn't cut by the pane's edge
    // (or the selected tile's outline, drawn outside it).
    ui.add_space(PAD);
}

/// The monitor it works on (number, mark, name) with ▾ to pick another, then Pin (the
/// floating panel stays on top), Dock / Float and, docked, Close (floating, the window's
/// own × closes it). All of it is centered on one line.
fn title_bar(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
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
        ui.label(
            RichText::new(crate::specs::title(m))
                .font(egui::FontId::new(13.5, theme::semibold()))
                .color(theme::TEXT),
        );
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
///
/// Live is lit while anything set is Live, Preview otherwise. Preview puts every section
/// in Preview; Live puts them all Live, and clicked again puts them all back in Preview.
/// Black fades the screen to black, as the panic eye does for the audience's screens.
fn top_row(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let live = any_live(s);
    let black = app.is_blacked_out(&m.gdi_name);
    ui.horizontal(|ui| {
        let w = WIDTH - theme::BUTTON_H - ui.spacing().item_spacing.x;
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
        match preview_live(ui, app, id, w, !live, set, &tips) {
            Some(true) => edit(out, m, ScreenEdit::StageAll(true)),
            Some(false) => edit(out, m, ScreenEdit::StageAll(live)),
            None => {}
        }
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
        // Right-click: every other screen to black, as the eye's.
        let held_open = app.demo_focus == Some(crate::demo::Focus::BlackMenu);
        crate::widgets::blackout_others_menu(&resp, app, &m.gdi_name, held_open, out);
    });
}

/// Preview and Live side by side, as the screen would show them: what Live shows now,
/// and what it would show with every section Live (over the desktop, as on its tile).
fn composite(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen) {
    let t = |id: &str| app.i18n.t(id);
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
        for (screen, live, label) in [
            (&everything, false, "show-stage"),
            (&s.live(), true, "show-live"),
        ] {
            ui.vertical(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
                let p = ui.painter().with_clip_rect(r);
                p.rect_filled(r, egui::CornerRadius::ZERO, theme::BG);
                if let Some(tex) = app.previews.texture(&m.gdi_name) {
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    p.image(tex.id(), r, uv, egui::Color32::WHITE);
                }
                super::layers::paint_screen(ui, app, m, screen, r);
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
                ui.label(RichText::new(t(label)).font(theme::small()).color(color));
            });
        }
    });
}

/// The composite pictures are never taller than this, times their width (a portrait
/// screen's would push the sections far down).
const COMPOSITE_TALLEST: f32 = 0.75;

/// A section's Preview | Live switch, and Reset right of it (the section back as it
/// started, in Preview). Editing a section never changes the switch; with nothing set,
/// it can't go Live.
fn stage_switch(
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
    ui.horizontal(|ui| {
        let w = WIDTH - theme::BUTTON_H - ui.spacing().item_spacing.x;
        if let Some(preview) = preview_live(ui, app, id, w, staged, set, &tips)
            && preview != staged
        {
            edit(out, m, ScreenEdit::Stage(section, preview));
        }
        if Btn::icon(Icon::ResetAlt)
            .kind(Kind::Quiet)
            .enabled(set || !staged)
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
fn preview_live(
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
const SWITCH_STROKE: f32 = 1.5;
/// How strongly Live shows when there's nothing to put Live.
const DISABLED_ALPHA: f32 = 0.5;

fn edit(out: &mut Vec<Command>, m: &Monitor, e: ScreenEdit) {
    out.push(Command::Screen(m.gdi_name.clone(), e));
}

/// The Timer: its Stage | Live switch; the typed length or time (`15` minutes, `1830` or
/// `18:30` a time to count to) and Set; Reset, Timer / Clock (showing which is on) and
/// Start / Pause; −1 +1 −5 +10 minutes; Heads Up, Time's Up and what happens at zero; the
/// message.
fn clock_section(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-clock"));
    stage_switch(ui, app, m, s, Section::Timer, out);
    let clock = s.clock.as_ref();
    let mode = clock.map(|c| c.mode);
    let countdown = mode.filter(|m| m.counts_down());
    // A countdown or a stopwatch: something to start, pause and reset.
    let timed = mode.is_some_and(|m| m != ClockMode::Clock);
    let gap = ui.spacing().item_spacing.x;
    let third = (WIDTH - 2.0 * gap) / 3.0;
    let quarter = (WIDTH - 3.0 * gap) / 4.0;

    // The last countdown here, for Timer after Clock.
    let last_key = last_countdown_id(&m.gdi_name);
    if let Some(c) = countdown {
        ui.data_mut(|d| d.insert_temp(last_key, c));
    }
    let last: ClockMode = ui
        .data(|d| d.get_temp(last_key))
        .unwrap_or(ClockMode::Minutes { secs: 15 * 60 });

    // Typed length or time · Set (Enter sets it too). Once set, the field shows the time
    // running (it can't be typed in) and Set is Clear, which takes the timer away and
    // empties the field for a new one.
    let key = egui::Id::unique(("typed countdown", m.gdi_name.as_str()));
    let mut typed: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let parsed = seraphim_core::show::parse_typed(&typed);
    ui.horizontal(|ui| {
        let set_w = 64.0;
        if let Some(c) = clock {
            let mut shown = c.face(seraphim_win::os::now()).digits;
            ui.add_enabled(
                false,
                crate::widgets::field(&mut shown).desired_width(WIDTH - set_w - gap),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
            // A running stopwatch: Lap (the time since the last, shown above its count);
            // otherwise Clear.
            let lapping = c.mode == ClockMode::Stopwatch && c.running();
            if lapping {
                if Btn::text(&t("pw-lap"))
                    .min_width(set_w)
                    .tip(&t("pw-lap-tip"))
                    .show(ui)
                    .clicked()
                {
                    edit(out, m, ScreenEdit::Lap);
                }
            } else if Btn::text(&t("pw-clear"))
                .min_width(set_w)
                .tip(&t("pw-clear-tip"))
                .show(ui)
                .clicked()
            {
                edit(out, m, ScreenEdit::Clock(None));
                typed.clear();
            }
            return;
        }
        let hint = t("pw-typed-hint");
        let resp = ui.add(
            crate::widgets::field(&mut typed)
                .hint_text(hint)
                .char_limit(TYPED_CHARS)
                .desired_width(WIDTH - set_w - gap),
        );
        // Insert (over the tile or the panel) brings the cursor here.
        let focus = focus_typed_id(&m.gdi_name);
        if ui
            .data_mut(|d| d.remove_temp::<bool>(focus))
            .unwrap_or(false)
        {
            resp.request_focus();
        }
        let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let set = Btn::text(&t("pw-set"))
            .min_width(set_w)
            .enabled(parsed.is_some())
            .tip(&t("pw-set-tip"))
            .show(ui);
        // A double-click on Set puts the Timer Live as well.
        let clicks = crate::widgets::single_or_double(ui, &set);
        if (clicks.is_some() || entered)
            && let Some(mode) = parsed
        {
            edit(out, m, ScreenEdit::Clock(Some(mode)));
            if clicks == Some(crate::widgets::Clicks::Double) {
                edit(out, m, ScreenEdit::Stage(Section::Timer, false));
            }
            typed.clear();
        }
    });
    if !typed.is_empty() && parsed.is_none() {
        ui.label(
            RichText::new(t("pw-typed-bad"))
                .font(theme::small())
                .color(theme::TEXT3),
        );
    }
    ui.data_mut(|d| d.insert_temp(key, typed));

    // Reset · Timer / Clock · Start / Pause.
    ui.horizontal(|ui| {
        if Btn::new(Icon::SkipBack, &t("pw-reset"))
            .min_width(third)
            .enabled(timed)
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::Reset);
        }
        let (icon, label, tip) = match mode {
            Some(ClockMode::Clock) => (Icon::Time, t("pw-mode-clock"), t("pw-mode-clock-tip")),
            Some(ClockMode::Stopwatch) => (Icon::AlarmAdd, t("pw-mode-up"), t("pw-mode-up-tip")),
            _ => (Icon::Timer, t("pw-mode-timer"), t("pw-mode-timer-tip")),
        };
        if Btn::new(icon, &label)
            .on(clock.is_some())
            .min_width(third)
            .tip(&tip)
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::Clock(Some(next_mode(mode, last))));
        }
        let running = clock.is_some_and(seraphim_core::show::Clock::running);
        let (icon, label) = if running {
            (Icon::Pause, t("pw-pause"))
        } else {
            (Icon::Play, t("pw-start"))
        };
        if Btn::new(icon, &label)
            .min_width(third)
            .enabled(timed)
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::StartPause);
        }
    });

    // −1 +1 −5 +10 minutes. With no timer yet, +1 and +10 make a countdown that long: a
    // quick way to one.
    ui.horizontal(|ui| {
        for (label, secs) in [("−1", -60_i64), ("+1", 60), ("−5", -300), ("+10", 600)] {
            let starts_one = clock.is_none() && secs > 0;
            if Btn::text(label)
                .min_width(quarter)
                .enabled(timed || starts_one)
                .tip(&app.i18n.t_args(
                    if secs > 0 {
                        "pw-more-tip"
                    } else {
                        "pw-less-tip"
                    },
                    &[("min", (secs.abs() / 60).into())],
                ))
                .show(ui)
                .clicked()
            {
                if starts_one {
                    edit(out, m, ScreenEdit::Clock(Some(ClockMode::Minutes { secs })));
                } else {
                    edit(out, m, ScreenEdit::Adjust(secs));
                }
            }
        }
    });

    // Heads Up (the bell at the warning) · Time's Up (the three bells at zero) · at zero,
    // Overtime (counts on) or Fade Out (to black). One setting each for every countdown.
    // A stopwatch has no zero: none of these apply to it.
    let snd = &app.settings.sounds;
    let cues = mode != Some(ClockMode::Stopwatch);
    ui.horizontal(|ui| {
        let heads_up = snd.chime_at_warning;
        if Btn::new(Icon::Notification, &t("pw-heads-up"))
            .on(heads_up)
            .enabled(cues)
            .min_width(third)
            .tip(&t(if heads_up {
                "pw-chime-on-tip"
            } else {
                "pw-chime-off-tip"
            }))
            .show(ui)
            .clicked()
        {
            out.push(Command::SetChimeAtWarning(!heads_up));
        }
        let ending = snd.bells_at_zero;
        if Btn::new(Icon::NotificationNew, &t("pw-times-up"))
            .on(ending)
            .enabled(cues)
            .min_width(third)
            .tip(&t(if ending {
                "pw-bells-on-tip"
            } else {
                "pw-bells-off-tip"
            }))
            .show(ui)
            .clicked()
        {
            out.push(Command::SetBellsAtZero(!ending));
        }
        let fade = snd.fade_at_zero;
        if Btn::new(
            if fade { Icon::Fade } else { Icon::Delay },
            &t(if fade { "pw-fade-out" } else { "pw-overtime" }),
        )
        .enabled(cues)
        .min_width(third)
        .tip(&t(if fade {
            "pw-fade-on-tip"
        } else {
            "pw-overtime-tip"
        }))
        .show(ui)
        .clicked()
        {
            out.push(Command::SetFadeAtZero(!fade));
        }
    });
    ui.add_space(4.0);
    message_row(ui, app, m, &s.message, out);
    ui.add_space(6.0);
}

/// Where the last countdown on a screen is kept (Timer after Clock comes back to it).
fn last_countdown_id(gdi: &str) -> egui::Id {
    egui::Id::unique(("last countdown", gdi))
}

/// Set by Insert: the Timer's field takes the keyboard on the next frame.
fn focus_typed_id(gdi: &str) -> egui::Id {
    egui::Id::unique(("focus typed countdown", gdi))
}

/// The timer's next mode, for its mode button and Home: the last countdown here (none
/// yet), then the clock, then the stopwatch, then the countdown again.
fn next_mode(now: Option<ClockMode>, last_countdown: ClockMode) -> ClockMode {
    match now {
        Some(m) if m.counts_down() => ClockMode::Clock,
        Some(ClockMode::Clock) => ClockMode::Stopwatch,
        _ => last_countdown,
    }
}

/// The timer keys for monitor `m`, over its tile or its Show panel: Insert puts the
/// cursor in the Timer's field (opening the panel), Page Up starts or pauses, Home
/// switches Timer → Clock → Stopwatch, Alt+0 takes its pattern away, Alt+1 … Alt+5 put recent media on it, End turns Time's Up on or off, Page Down Heads Up, and Delete
/// fades the screen to black (or back).
pub fn timer_keys(ctx: &egui::Context, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    use egui::{Key, Modifiers};
    let s = app.show.screen(&m.key.id());
    let clock = s.clock.as_ref();
    let none = Modifiers::NONE;
    let last: ClockMode = ctx
        .data(|d| d.get_temp(last_countdown_id(&m.gdi_name)))
        .unwrap_or(ClockMode::Minutes { secs: 15 * 60 });
    let snd = &app.settings.sounds;
    // The context stays locked inside `input_mut`: its memory is written after it.
    let insert = ctx.input_mut(|i| {
        let insert = i.consume_key(none, Key::Insert);
        if insert {
            out.push(Command::Select(m.key.clone()));
            if app.pattern_window.is_none() {
                out.push(Command::OpenPatternWindow(Some(m.key.clone())));
            }
        }
        if i.consume_key(none, Key::PageUp) && clock.is_some() {
            edit(out, m, ScreenEdit::StartPause);
        }
        if i.consume_key(none, Key::Home) {
            edit(
                out,
                m,
                ScreenEdit::Clock(Some(next_mode(clock.map(|c| c.mode), last))),
            );
        }
        if i.consume_key(none, Key::End) {
            out.push(Command::SetBellsAtZero(!snd.bells_at_zero));
        }
        if i.consume_key(none, Key::PageDown) {
            out.push(Command::SetChimeAtWarning(!snd.chime_at_warning));
        }
        if i.consume_key(none, Key::Delete) {
            out.push(Command::FadeBlackout(m.gdi_name.clone()));
        }
        // Alt+0: no pattern on this screen.
        if i.consume_key(Modifiers::ALT, Key::Num0) {
            out.push(Command::ShowPattern {
                gdi_name: m.gdi_name.clone(),
                pattern: None,
            });
        }
        // Alt+1 … Alt+5: the recent media (1 the one in use, then the ones before it) on
        // this screen, Live.
        let recent = app.settings.test_pattern.recent();
        let alt_keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
        for (k, key) in alt_keys.into_iter().enumerate() {
            if i.consume_key(Modifiers::ALT, key)
                && let Some(name) = recent.get(k)
            {
                if k > 0 {
                    out.push(Command::UseRecentImage((*name).to_owned()));
                }
                edit(out, m, ScreenEdit::Media(true));
                edit(out, m, ScreenEdit::Stage(Section::Media, false));
            }
        }
        insert
    });
    if insert {
        ctx.data_mut(|d| d.insert_temp(focus_typed_id(&m.gdi_name), true));
    }
}

/// The message under the numbers: typed, then sent with Enter or Send. The button reads
/// Hide while the message on the screen is what's typed, and takes it away.
fn message_row(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, shown: &str, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let key = egui::Id::unique(("clock message", m.gdi_name.as_str()));
    let mut typed: String = ui
        .data(|d| d.get_temp(key))
        .unwrap_or_else(|| shown.to_owned());
    let showing = !shown.is_empty() && typed.trim() == shown;
    ui.horizontal(|ui| {
        let button_w = 72.0;
        let resp = ui.add(
            crate::widgets::field(&mut typed)
                .hint_text(t("pw-message-hint"))
                .desired_width(WIDTH - button_w - ui.spacing().item_spacing.x),
        );
        let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let (label, tip) = if showing {
            (t("pw-message-hide"), t("pw-message-hide-tip"))
        } else {
            (t("pw-message-send"), t("pw-message-send-tip"))
        };
        let clicked = Btn::text(&label)
            .min_width(button_w)
            .enabled(showing || !typed.trim().is_empty())
            .tip(&tip)
            .show(ui)
            .clicked();
        if clicked && showing {
            edit(out, m, ScreenEdit::Message(String::new()));
            typed.clear();
        } else if (clicked || entered) && !typed.trim().is_empty() {
            edit(out, m, ScreenEdit::Message(typed.trim().to_owned()));
        }
    });
    ui.data_mut(|d| d.insert_temp(key, typed));
}

/// The chosen picture or video, large (click to show it on the screen) with its name
/// under it; the four chosen before it in a row below (click one to use it), empty places
/// shown as such; Choose…, Show in Folder, and Play, Loop and Mute (for videos); the fit.
fn media_section(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-media"));
    stage_switch(ui, app, m, s, Section::Media, out);
    let image = app.pattern_image.as_ref();
    let video = app.pattern_video.as_deref();
    let chosen = image.is_some() || video.is_some();
    let on = s.media.is_some();

    // File… · Show in Folder, above the stage.
    ui.horizontal(|ui| {
        let folder_w = theme::BUTTON_H;
        if Btn::new(Icon::FolderAdd, &t("pattern-choose"))
            .min_width(WIDTH - folder_w - ui.spacing().item_spacing.x)
            .show(ui)
            .clicked()
        {
            out.push(Command::ChoosePatternImage);
        }
        if Btn::icon(Icon::Folder)
            .tip(&t("pattern-reveal"))
            .enabled(chosen && !seraphim_core::video::is_stream(&app.settings.test_pattern.image))
            .show(ui)
            .clicked()
        {
            out.push(Command::RevealMedia);
        }
    });

    // The current one, as wide as the section.
    let (big, resp) = ui.allocate_exact_size(vec2(WIDTH, WIDTH * 9.0 / 16.0), egui::Sense::click());
    ui.painter()
        .rect_filled(big, egui::CornerRadius::ZERO, theme::BG);
    match image {
        Some(i) => {
            let tp = &app.settings.test_pattern;
            screen_image(ui, big, (m.rect.w, m.rect.h), &i.sharp, tp);
        }
        // A video (or a picture still loading): its preview frame, with the video's
        // mark over it.
        None if chosen => {
            let current = &app.settings.test_pattern.image;
            if let Some(tex) = app.recent_thumb(current) {
                fit_image(ui, big, tex);
            }
            if video.is_some() {
                let icon = Rect::from_center_size(big.center(), vec2(VIDEO_ICON, VIDEO_ICON));
                ui.painter().circle_filled(
                    icon.center(),
                    VIDEO_ICON * 0.8,
                    egui::Color32::from_black_alpha(VIDEO_ICON_BACK_ALPHA),
                );
                let glyph = if app.video_paused {
                    Icon::Play
                } else {
                    Icon::Video
                };
                glyph.paint(ui, icon, theme::TEXT);
            }
        }
        None => placeholder(ui, big),
    }
    if on {
        chosen_outline(
            ui,
            big,
            mark_of(s, Section::Media),
            egui::StrokeKind::Inside,
            0,
        );
    } else {
        frame(ui, big, false, resp.hovered() && chosen);
    }
    if chosen {
        let resp = resp
            .on_hover_text(t(if on {
                "pw-media-hide-tip"
            } else {
                "pw-media-show-tip"
            }))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        match crate::widgets::single_or_double(ui, &resp) {
            // A video on its screen: the middle plays and pauses it; otherwise the click
            // puts the picture on (or takes it off).
            Some(crate::widgets::Clicks::Single) => {
                if on && video.is_some() && !s.staged.media {
                    out.push(Command::ToggleVideoPause);
                } else {
                    edit(out, m, ScreenEdit::Media(!on));
                }
            }
            // A double-click puts it on and Live.
            Some(crate::widgets::Clicks::Double) => {
                if !on {
                    edit(out, m, ScreenEdit::Media(true));
                }
                edit(out, m, ScreenEdit::Stage(Section::Media, false));
            }
            None => {}
        }
    }
    // Its name, and its size on the right.
    let (name, size) = match (image, video) {
        (Some(i), _) => (file_name(&i.name), Some((i.width, i.height))),
        (None, Some(v)) => (file_name(v), app.recent_size(v)),
        (None, None) => (String::new(), None),
    };
    if chosen {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(seraphim_core::show::short_name(&name, VIDEO_NAME_CHARS))
                    .font(theme::small())
                    .color(theme::TEXT2),
            );
            if let Some((w, h)) = size {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{w} × {h}"))
                            .font(theme::small())
                            .color(theme::TEXT3),
                    );
                });
            }
        });
    }
    // Why the chosen file doesn't show: what's inside it instead.
    if let Some(note) = &app.media_note {
        ui.label(
            RichText::new(note)
                .font(theme::small())
                .color(theme::WARNING_ORANGE),
        );
    }
    ui.add_space(4.0);

    // The ones chosen before, newest first; empty places as placeholders.
    let recent: Vec<String> = app
        .settings
        .test_pattern
        .recent()
        .into_iter()
        .skip(1)
        .take(RECENT_SHOWN)
        .map(str::to_owned)
        .collect();
    let side = (WIDTH - RECENT_GAP * (RECENT_SHOWN - 1) as f32) / RECENT_SHOWN as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = RECENT_GAP;
        for k in 0..RECENT_SHOWN {
            let (r, resp) =
                ui.allocate_exact_size(vec2(side, side * 9.0 / 16.0), egui::Sense::click());
            ui.painter()
                .rect_filled(r, egui::CornerRadius::ZERO, theme::BG);
            let Some(name) = recent.get(k) else {
                placeholder(ui, r);
                frame(ui, r, false, false);
                continue;
            };
            match app.recent_thumb(name) {
                Some(tex) => fit_image(ui, r, tex),
                None if seraphim_core::video::is_video(name) => Icon::Video.paint(
                    ui,
                    Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON)),
                    theme::TEXT3,
                ),
                None => {}
            }
            frame(ui, r, false, resp.hovered());
            // Its name and size; a click uses it, a double-click uses it and puts it Live.
            let tip = match app.recent_size(name) {
                Some((w, h)) => format!("{}\n{w} × {h}", file_name(name)),
                None => file_name(name),
            };
            let resp = resp
                .on_hover_text(tip)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            match crate::widgets::single_or_double(ui, &resp) {
                Some(crate::widgets::Clicks::Single) => {
                    out.push(Command::UseRecentImage(name.clone()));
                }
                Some(crate::widgets::Clicks::Double) => {
                    out.push(Command::UseRecentImage(name.clone()));
                    if !on {
                        edit(out, m, ScreenEdit::Media(true));
                    }
                    edit(out, m, ScreenEdit::Stage(Section::Media, false));
                }
                None => {}
            }
        }
    });
    ui.add_space(6.0);
    camera_and_link(ui, app, m, out);

    ui.horizontal(|ui| {
        // Play / Pause, Loop and Mute are for videos; pictures have none.
        let tp = &app.settings.test_pattern;
        let is_video = video.is_some();
        // Pause only while a video plays on a screen; Play otherwise (disabled too).
        let playing = is_video && on && !app.video_paused;
        let (icon, tip) = if playing {
            (Icon::Pause, "pw-pause-tip")
        } else {
            (Icon::Play, "pw-play-tip")
        };
        if Btn::icon(icon)
            .tip(&t(tip))
            .enabled(is_video)
            .show(ui)
            .clicked()
        {
            if on {
                out.push(Command::ToggleVideoPause);
            } else {
                // Off the screen: Play puts it on, playing.
                if app.video_paused {
                    out.push(Command::ToggleVideoPause);
                }
                edit(out, m, ScreenEdit::Media(true));
            }
        }
        if Btn::icon(Icon::Stop)
            .tip(&t("pw-stop-tip"))
            .enabled(is_video && on)
            .show(ui)
            .clicked()
        {
            out.push(Command::StopVideo);
        }
        if Btn::icon(Icon::Repeat)
            .tip(&t("pw-loop-tip"))
            .on(is_video && tp.video_loop)
            .enabled(is_video)
            .show(ui)
            .clicked()
        {
            out.push(Command::SetVideoLoop(!tp.video_loop));
        }
        // The video's own volume, 0–200 % (above 100 boosts a quiet one); a change fades
        // over the Fade Time. Then Mute: red while muted, the moving levels while the
        // video plays with sound, as on the canvas.
        // As wide as the canvas's volume, at the row's right end with Mute.
        let mute_w = theme::BUTTON_H;
        let w = super::audio::VOLUME_W;
        let gap = ui.spacing().item_spacing.x;
        ui.add_space((ui.available_width() - w - mute_w - 2.0 * gap).max(0.0));
        let tip = t("pw-video-volume-tip");
        let picked = ui
            .add_enabled_ui(is_video, |ui| {
                crate::widgets::volume_combo(
                    ui,
                    tp.video_volume_pct,
                    seraphim_core::settings::VIDEO_VOLUME,
                    w,
                    &tip,
                    &|p| app.i18n.t_args("volume-value", &[("pct", p.into())]),
                )
            })
            .inner;
        if let Some(crate::widgets::VolumePick::Set(v) | crate::widgets::VolumePick::Preset(v)) =
            picked
        {
            out.push(Command::SetVideoVolume(v));
        }
        mute_button(ui, app, is_video, playing, out);
    });
    // The four fits across the whole row: the one chosen with its name, taking the room
    // the others (square, icon only) leave.
    ui.horizontal(|ui| {
        let fit = app.settings.test_pattern.fit;
        let fits = [
            (ImageFit::Tile, Icon::Grid, "fit-tile"),
            (ImageFit::Stretch, Icon::Maximize, "fit-stretch"),
            (ImageFit::Fit, Icon::CenterToFit, "fit-fit"),
            (ImageFit::Cover, Icon::FitToHeight, "fit-cover"),
        ];
        let gap = ui.spacing().item_spacing.x;
        let others = (fits.len() - 1) as f32;
        let chosen_w = WIDTH - others * (theme::BUTTON_H + gap);
        for (f, icon, id) in fits {
            let name = t(id);
            let btn = if fit == f {
                Btn::new(icon, &name).min_width(chosen_w)
            } else {
                Btn::icon(icon)
            };
            // A video can't be tiled.
            let usable = !(f == ImageFit::Tile && video.is_some());
            let tip = if usable {
                name.clone()
            } else {
                t("fit-tile-video-tip")
            };
            if btn
                .on(fit == f)
                .enabled(usable)
                .tip(&tip)
                .show(ui)
                .clicked()
                && fit != f
            {
                out.push(Command::SetImageFit(f));
            }
        }
    });
    // X, Y, R and the % size, on one row, centered on it. X / Y: moved from the centre,
    // screen pixels (double-click: centered); R: turned clockwise, any angle typed (Enter
    // or leaving the field applies it); %: the size on top of its fit (double-click:
    // 100 %).
    let line = vec2(WIDTH, theme::BUTTON_H);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        let tp = &app.settings.test_pattern;
        let gap = ui.spacing().item_spacing.x;
        let label = |ui: &mut Ui, text: &str| {
            ui.label(RichText::new(text).font(theme::small()).color(theme::TEXT2));
        };
        let (mut x, mut y) = (tp.offset_x, tp.offset_y);
        let field_w = 60.0;
        let mut changed = false;
        let mut centre = false;
        for (axis, v) in [("X", &mut x), ("Y", &mut y)] {
            label(ui, axis);
            let r = ui
                .add_sized(
                    vec2(field_w, theme::BUTTON_H),
                    egui::DragValue::new(v)
                        .range(seraphim_core::settings::MEDIA_OFFSET)
                        .speed(1.0)
                        .suffix(" px"),
                )
                .on_hover_text(t("pw-offset-tip"));
            changed |= r.changed();
            centre |= r.double_clicked();
        }
        if centre {
            out.push(Command::SetMediaOffset(0, 0));
        } else if changed {
            out.push(Command::SetMediaOffset(x, y));
        }
        label(ui, "R");
        let deg = tp.rotation_deg % 360;
        let key = egui::Id::unique(("media rotation", m.gdi_name.as_str()));
        let mut typed: String = ui
            .data(|d| d.get_temp(key))
            .unwrap_or_else(|| format!("{deg}°"));
        let resp = ui
            .add(
                crate::widgets::field(&mut typed)
                    .desired_width(ROTATION_W)
                    .align(egui::Align2::CENTER_CENTER),
            )
            .on_hover_text(t("pw-rotate-tip"));
        if resp.lost_focus() {
            // Only a new angle: the same one would reopen every screen's media for nothing.
            if let Some(v) = parse_degrees(&typed)
                && v != deg
            {
                out.push(Command::SetMediaRotation(v));
            }
            ui.data_mut(|d| d.remove::<String>(key));
        } else if resp.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, typed));
        }
        let mut pct = tp.scale_pct;
        let r = ui
            .add_sized(
                vec2((ui.available_width() - gap).max(48.0), theme::BUTTON_H),
                egui::DragValue::new(&mut pct)
                    .range(seraphim_core::settings::IMAGE_SCALE)
                    .speed(1.0)
                    .suffix(" %"),
            )
            .on_hover_text(t("pw-scale-tip"));
        if r.changed() {
            out.push(Command::SetImageScale(pct));
        }
        if r.double_clicked() {
            out.push(Command::SetImageScale(100));
        }
    });
    ui.add_space(6.0);
}

/// A camera as the media (No Camera first), and a web video by its link (YouTube and
/// others, through yt-dlp). Both play with mpv only: without it they're off, and say why.
fn camera_and_link(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let current = seraphim_core::video::camera_of(&app.settings.test_pattern.image);
    let label = current.map_or_else(|| t("pw-no-camera"), str::to_owned);
    let icon = if current.is_some() {
        Icon::Video
    } else {
        Icon::VideoOff
    };
    // The camera, and on its right the size it's asked for.
    let gap = ui.spacing().item_spacing.x;
    let (pick, size_pick) = ui
        .horizontal(|ui| {
            let pick = Btn::new(icon, &label)
                .chevron()
                .min_width(WIDTH - CAMERA_SIZE_W - gap)
                .enabled(app.mpv)
                .tip(&t(if app.mpv {
                    "pw-camera-tip"
                } else {
                    "pw-camera-mpv-tip"
                }))
                .show(ui);
            let size = app.settings.test_pattern.camera_size();
            let size_label =
                size.map_or_else(|| t("pw-camera-size-own"), |(w, h)| format!("{w} × {h}"));
            let size_pick = Btn::text(&size_label)
                .chevron()
                .min_width(CAMERA_SIZE_W)
                .enabled(app.mpv)
                .tip(&t("pw-camera-size-tip"))
                .show(ui);
            (pick, size_pick)
        })
        .inner;
    egui::Popup::menu(&size_pick)
        .frame(crate::widgets::popup_frame())
        .show(|ui| {
            let size = app.settings.test_pattern.camera_size();
            let own = t("pw-camera-size-own");
            let choices: Vec<(Option<(u32, u32)>, String)> = std::iter::once((None, own))
                .chain(
                    seraphim_core::settings::CAMERA_SIZES
                        .iter()
                        .map(|&(w, h)| (Some((w, h)), format!("{w} × {h}"))),
                )
                .collect();
            for (choice, label) in choices {
                let on = choice == size;
                if crate::widgets::menu_row(ui, None, &label, on.then_some("✓"), true).clicked() {
                    out.push(Command::SetCameraSize(choice));
                    ui.close();
                }
            }
        });
    if pick.clicked() {
        out.push(Command::ListCameras);
    }
    egui::Popup::menu(&pick)
        .frame(crate::widgets::popup_frame())
        .width(WIDTH)
        .show(|ui| {
            if crate::widgets::menu_row(ui, Some(Icon::VideoOff), &t("pw-no-camera"), None, true)
                .clicked()
            {
                out.push(Command::UseCamera(None));
                ui.close();
            }
            let listed = app.cameras.lock().ok().and_then(|l| l.clone());
            match listed {
                None => {
                    let _ =
                        crate::widgets::menu_row(ui, None, &t("pw-cameras-looking"), None, false);
                }
                Some(list) if list.is_empty() => {
                    let _ = crate::widgets::menu_row(ui, None, &t("pw-cameras-none"), None, false);
                }
                Some(list) => {
                    for device in list {
                        let on = current == Some(device.as_str());
                        if crate::widgets::menu_row(
                            ui,
                            Some(Icon::Video),
                            &device,
                            on.then_some("✓"),
                            true,
                        )
                        .clicked()
                        {
                            out.push(Command::UseCamera(Some(device.clone())));
                            ui.close();
                        }
                    }
                }
            }
        });
    // A link: pasted, then Enter.
    let key = egui::Id::unique(("media link", m.gdi_name.as_str()));
    let mut typed: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let can = app.mpv && app.ytdlp;
    let tip = t(match (app.mpv, app.ytdlp) {
        (false, _) => "pw-link-mpv-tip",
        (true, false) => "pw-link-ytdlp-tip",
        (true, true) => "pw-link-tip",
    });
    let gap = ui.spacing().item_spacing.x;
    let parsed = seraphim_core::video::parse_link(&typed);
    let (resp, download) = ui
        .horizontal(|ui| {
            let resp = ui
                .add_enabled(
                    can,
                    crate::widgets::field(&mut typed)
                        .hint_text(t("pw-link-hint"))
                        .desired_width(WIDTH - theme::BUTTON_H - gap),
                )
                .on_hover_text(tip)
                .on_disabled_hover_text(t(if app.mpv {
                    "pw-link-ytdlp-tip"
                } else {
                    "pw-link-mpv-tip"
                }));
            // Download: the typed link, or else the one playing now.
            let playing = Some(app.settings.test_pattern.image.as_str())
                .filter(|i| seraphim_core::video::parse_link(i).is_some());
            let target = parsed.clone().or_else(|| playing.map(str::to_owned));
            let busy = target.as_ref().is_some_and(|l| app.downloading.contains(l));
            let download = Btn::icon(Icon::Download)
                .enabled(can && target.is_some() && !busy)
                .tip(&t("pw-link-download-tip"))
                .show(ui)
                .clicked();
            (resp, download.then_some(target).flatten())
        })
        .inner;
    if let Some(link) = download {
        out.push(Command::DownloadLink(link));
        typed.clear();
    }
    if !app.downloading.is_empty() {
        ui.label(
            RichText::new(app.i18n.t_args(
                "pw-link-downloading",
                &[("count", (app.downloading.len() as i64).into())],
            ))
            .font(theme::small())
            .color(theme::TEXT3),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    }
    let bad = !typed.trim().is_empty() && parsed.is_none();
    if resp.lost_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter))
        && let Some(link) = seraphim_core::video::parse_link(&typed)
    {
        out.push(Command::UseLink(link));
        typed.clear();
    }
    if bad {
        ui.label(
            RichText::new(t("pw-link-bad"))
                .font(theme::small())
                .color(theme::TEXT3),
        );
    }
    ui.data_mut(|d| d.insert_temp(key, typed));
    ui.add_space(6.0);
}

/// Mute for the media's video, as on the canvas: the speaker, red and struck through
/// while muted, the moving levels while the video plays with sound.
fn mute_button(
    ui: &mut Ui,
    app: &SeraphimApp,
    enabled: bool,
    playing: bool,
    out: &mut Vec<Command>,
) {
    let muted = app.settings.test_pattern.video_muted;
    let (r, resp) =
        ui.allocate_exact_size(vec2(theme::BUTTON_H, theme::BUTTON_H), egui::Sense::click());
    let resp = resp.on_hover_text(app.i18n.t("pw-mute-tip"));
    let p = ui.painter();
    let radius = egui::CornerRadius::same(theme::BUTTON_RADIUS);
    let fill = if enabled && resp.hovered() {
        theme::HOVER
    } else {
        theme::BG3
    };
    p.rect_filled(r, radius, fill);
    p.rect_stroke(
        r,
        radius,
        egui::Stroke::new(1.0, theme::LINE),
        egui::StrokeKind::Inside,
    );
    let a = if enabled { 1.0 } else { theme::DISABLED_ALPHA };
    let icon = Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON));
    if muted {
        Icon::VolumeMute.paint(ui, icon, theme::DANGER.gamma_multiply(a));
    } else if enabled && playing {
        let time = ui.input(|i| i.time);
        super::audio::equalizer(ui.painter(), r.center(), theme::accent(), true, time);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    } else {
        Icon::VolumeUp.paint(ui, icon, theme::TEXT2.gamma_multiply(a));
    }
    if enabled
        && resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    {
        out.push(Command::SetVideoMuted(!muted));
    }
}

/// The file name of a recent entry (a full path, or a name in `images\`).
fn file_name(name: &str) -> String {
    std::path::Path::new(name)
        .file_name()
        .map_or_else(|| name.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// `tex` fitted inside `r`, centred, keeping its shape.
fn fit_image(ui: &Ui, r: Rect, tex: &egui::TextureHandle) {
    let [w, h] = tex.size();
    let k = (r.width() / w.max(1) as f32).min(r.height() / h.max(1) as f32);
    let at = Rect::from_center_size(r.center(), vec2(w as f32 * k, h as f32 * k));
    ui.painter().image(
        tex.id(),
        at,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// `tex` as screen `size` will show it, with its fit and scale: the screen's shape
/// fitted in `r` (black around), the picture laid on it and cut to it. Tile shows one
/// copy, fitted.
fn screen_image(
    ui: &Ui,
    r: Rect,
    size: (i32, i32),
    tex: &egui::TextureHandle,
    tp: &seraphim_core::settings::TestPatternSettings,
) {
    let offset = (tp.offset_x, tp.offset_y);
    let (sw, sh) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let k = (r.width() / sw).min(r.height() / sh);
    let screen = Rect::from_center_size(r.center(), vec2(sw * k, sh * k));
    ui.painter()
        .rect_filled(screen, egui::CornerRadius::ZERO, egui::Color32::BLACK);
    let [w, h] = tex.size();
    let drawn = super::canvas::media_size(
        (w as f32, h as f32),
        (screen.width(), screen.height()),
        tp.fit,
        tp.scale_pct as f32 / 100.0,
        tp.rotation_deg,
    );
    super::canvas::turned_image(
        &ui.painter().with_clip_rect(screen),
        tex.id(),
        screen.center() + vec2(offset.0 as f32, offset.1 as f32) * k,
        drawn,
        tp.rotation_deg,
    );
}

/// An empty place: the crossed "nothing" square's look.
fn placeholder(ui: &Ui, r: Rect) {
    super::patterns::paint_preview(ui, r, None);
}

/// A picture's outline: accent while it's on the screen, lighter while hovered.
fn frame(ui: &Ui, r: Rect, on: bool, hovered: bool) {
    let (width, color) = if on {
        (2.0, theme::accent())
    } else if hovered {
        (1.0, theme::TEXT2)
    } else {
        (1.0, theme::LINE2)
    };
    ui.painter().rect_stroke(
        r,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(width, color),
        egui::StrokeKind::Inside,
    );
}

/// Off, the mask presets and a shape of your own; a mask stays on with the clock, media
/// or a pattern. One of the screen's own shape would do nothing, so it's greyed out.
fn mask_section(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-masks"));
    stage_switch(ui, app, m, s, Section::Mask, out);
    let (sw, sh) = (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32);
    // The presets, each as wide as its label, a field for your own in the rest of the
    // row, then the bars' color (a square button); a lit preset, clicked, takes the mask
    // away, and a double-click puts it Live.
    let gap = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        for (w, h) in MASK_PRESETS {
            let mask = Mask::Aspect { w, h };
            let label = aspect_label(w, h);
            let on = s.mask == Some(mask);
            let useful = mask.has_effect(sw, sh);
            let tip = if useful {
                app.i18n.t_args(
                    "pw-mask-tip",
                    &[
                        ("shape", label.clone().into()),
                        ("what", t(mask_use(w, h)).into()),
                    ],
                )
            } else {
                t("pw-mask-same-tip")
            };
            let resp = Btn::text(&label)
                .on(on)
                .enabled(useful || on)
                .tip(&tip)
                .show(ui);
            // The chosen shape: red while Live, dashed while waiting on Stage.
            if on {
                chosen_outline(
                    ui,
                    resp.rect,
                    mark_of(s, Section::Mask),
                    egui::StrokeKind::Inside,
                    theme::BUTTON_RADIUS,
                );
            }
            match crate::widgets::single_or_double(ui, &resp) {
                Some(crate::widgets::Clicks::Single) => {
                    edit(out, m, ScreenEdit::Mask((!on).then_some(mask)));
                }
                Some(crate::widgets::Clicks::Double) => {
                    edit(out, m, ScreenEdit::Mask(Some(mask)));
                    edit(out, m, ScreenEdit::Stage(Section::Mask, false));
                }
                None => {}
            }
        }
        let each = (ui.available_width() - theme::BUTTON_H - gap).max(0.0);
        // A shape of your own, typed: applied with Enter.
        let key = egui::Id::unique(("custom mask", m.gdi_name.as_str()));
        let custom_on = match s.mask {
            Some(Mask::Aspect { w, h }) if !MASK_PRESETS.contains(&(w, h)) => Some((w, h)),
            _ => None,
        };
        let mut typed: String = ui
            .data(|d| d.get_temp(key))
            .unwrap_or_else(|| custom_on.map_or_else(String::new, |(w, h)| aspect_label(w, h)));
        let parsed = seraphim_core::show::parse_aspect(&typed);
        let bad = !typed.trim().is_empty() && parsed.is_none();
        let resp = ui.add(
            crate::widgets::field(&mut typed)
                .hint_text(t("pw-mask-custom-hint"))
                .desired_width(each)
                .text_color(if bad { theme::DANGER } else { theme::TEXT }),
        );
        let resp = resp.on_hover_text(t("pw-mask-custom-tip"));
        if resp.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && let Some((w, h)) = parsed
        {
            edit(out, m, ScreenEdit::Mask(Some(Mask::Aspect { w, h })));
        }
        ui.data_mut(|d| d.insert_temp(key, typed));
        // Black bars (the default) or white.
        let white = s.mask_white;
        if Btn::icon(Icon::Contrast)
            .on(white)
            .tip(&t(if white {
                "pw-mask-white-tip"
            } else {
                "pw-mask-black-tip"
            }))
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::MaskWhite(!white));
        }
    });
    ui.add_space(6.0);
}

/// The camera size button's width: room for `3840 × 2160` and its ▾.
const CAMERA_SIZE_W: f32 = 118.0;

/// The rotation field's width: room for `359°`.
const ROTATION_W: f32 = 48.0;

/// An angle typed in the rotation field (`45`, `45°`, `-90`) as degrees clockwise, 0–359.
fn parse_degrees(typed: &str) -> Option<u32> {
    let v: i64 = typed.trim().trim_end_matches('°').trim().parse().ok()?;
    u32::try_from(v.rem_euclid(360)).ok()
}

/// What a preset shape is used for, as a text id.
fn mask_use(w: u16, h: u16) -> &'static str {
    match (w, h) {
        (16, 9) => "pw-mask-use-16-9",
        (4, 3) => "pw-mask-use-4-3",
        (1, 1) => "pw-mask-use-1-1",
        _ => "pw-mask-use-wide",
    }
}

/// A shape as shown on its button: `16:9`, or `2.39:1` for a decimal one.
fn aspect_label(w: u16, h: u16) -> String {
    if h == 100 || h == 20 || h == 50 {
        let v = f64::from(w) / f64::from(h);
        format!("{}:1", (v * 100.0).round() / 100.0)
    } else {
        format!("{w}:{h}")
    }
}

/// The test patterns: click one to show it over everything, click it again to take it
/// away.
fn pattern_section(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-patterns"));
    stage_switch(ui, app, m, s, Section::Pattern, out);
    // None first: takes the pattern away.
    let choices: Vec<Option<Pattern>> = std::iter::once(None)
        .chain(Pattern::ALL.into_iter().map(Some))
        .chain(
            app.folders
                .extra_patterns()
                .into_iter()
                .map(|n| Some(Pattern::Extra(n))),
        )
        .collect();
    egui::Grid::new("pattern_window_grid")
        .num_columns(4)
        .spacing(vec2(8.0, 8.0))
        .show(ui, |ui| {
            for (i, p) in choices.iter().enumerate() {
                let on = s.pattern == *p;
                let label = p.map_or_else(
                    || t("pattern-none"),
                    |p| app.folders.extra_label(p).unwrap_or_else(|| t(p.text_id())),
                );
                let mut resp =
                    super::patterns::tile(ui, *p, &label, on, mark_of(s, Section::Pattern));
                // A pattern file that isn't an SVG: an orange outline, and why.
                if let Some((file, why)) = p.and_then(|p| app.folders.pattern_notes.get(&p)) {
                    let preview = Rect::from_min_size(resp.rect.min, vec2(resp.rect.width(), 40.0));
                    ui.painter().rect_stroke(
                        preview,
                        egui::CornerRadius::ZERO,
                        egui::Stroke::new(1.5, theme::WARNING_ORANGE),
                        egui::StrokeKind::Inside,
                    );
                    resp = resp.on_hover_text(crate::messages::not_svg(&app.i18n, file, *why));
                }
                // A click picks it (or takes it away); a double-click picks it and puts
                // Patterns Live.
                match crate::widgets::single_or_double(ui, &resp) {
                    Some(crate::widgets::Clicks::Single) => out.push(Command::ShowPattern {
                        gdi_name: m.gdi_name.clone(),
                        pattern: match p {
                            Some(p) if !on => Some(*p),
                            _ => None,
                        },
                    }),
                    Some(crate::widgets::Clicks::Double) => {
                        out.push(Command::ShowPattern {
                            gdi_name: m.gdi_name.clone(),
                            pattern: *p,
                        });
                        if p.is_some() {
                            edit(out, m, ScreenEdit::Stage(Section::Pattern, false));
                        }
                    }
                    None => {}
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::parse_degrees;

    #[test]
    fn typed_angles_wrap_into_a_turn() {
        assert_eq!(parse_degrees("45"), Some(45));
        assert_eq!(parse_degrees(" 90° "), Some(90));
        assert_eq!(parse_degrees("-90"), Some(270));
        assert_eq!(parse_degrees("720"), Some(0));
        assert_eq!(parse_degrees("abc"), None);
    }
}
