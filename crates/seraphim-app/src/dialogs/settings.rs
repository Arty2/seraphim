//! The Settings window (PLAN.md §1 "Settings window", mockup screen 12): one scrolling
//! page; the left-hand list jumps to each section and follows the scroll. Footer: Reset
//! Defaults and "Changes save automatically". The last section, Debug, holds a read-only
//! report for development and bug reports, with a Copy button.
//!
//! The page edits a copy of the settings and sends it back as one command when anything
//! changed, so every control is a plain `&mut` binding.

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Modal, Rect, RichText,
    ScrollArea, Sense, Stroke, TextEdit, Ui, UiBuilder, pos2, vec2,
};
use seraphim_core::settings::{
    BackgroundPreview, CloseButton, MatchBy, NUDGE_STEPS, PreviewQuality, Settings, WIDGET_FPS,
};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::{Btn, Kind, caps_heading, dropdown, toggle};
use crate::{debug, theme};
use seraphim_core::settings::SettingsSection as Section;

const WIDTH: f32 = 820.0;
const MAX_HEIGHT: f32 = 560.0;
const HEADER_H: f32 = 50.0;
const FOOTER_H: f32 = 56.0;
const NAV_W: f32 = 200.0;
const CONTROL_W: f32 = 168.0;
const DIALOG_FILL: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
const ROW_LINE: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);

const SECTIONS: [(Section, Icon, &str); 8] = [
    (Section::Preview, Icon::Image, "nav-preview"),
    (Section::Canvas, Icon::ScreenMap, "nav-canvas"),
    (Section::Safety, Icon::Security, "nav-safety"),
    (Section::Window, Icon::Application, "nav-window"),
    (Section::Profiles, Icon::Folder, "nav-profiles"),
    (Section::Shortcuts, Icon::Keyboard, "nav-shortcuts"),
    (Section::About, Icon::Information, "nav-about"),
    (Section::Debug, Icon::Debug, "nav-debug"),
];

/// Per-frame state kept in egui memory: where each heading was, and a pending jump.
#[derive(Clone, Default)]
struct PageState {
    jump: Option<Section>,
    /// Heading tops relative to the scroll content, from the last frame.
    tops: Vec<(Section, f32)>,
    active: Option<Section>,
    /// After a jump, the section stays active until the page is scrolled away from the
    /// offset the jump landed on (a short last section can't reach the top by itself).
    pinned: Option<(Section, Option<f32>)>,
    /// Frame the window was last drawn, to notice it being reopened.
    last_frame: u64,
}

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let state_id = Id::unique("settings_page");
    let mut state: PageState = ctx.data(|d| d.get_temp(state_id)).unwrap_or_default();
    let mut s = app.settings.clone();
    // Opened (not drawn last frame): go back to the section looked at last time.
    let frame = ctx.cumulative_frame_nr();
    if state.last_frame + 1 < frame || state.last_frame == 0 {
        state.jump = Some(s.ui.settings_section);
    }
    state.last_frame = frame;
    let height = MAX_HEIGHT
        .min(ctx.content_rect().height() - 40.0)
        .max(300.0);

    let modal = Modal::new(Id::unique("settings_modal"))
        .backdrop_color(Color32::from_black_alpha(140))
        .frame(
            Frame::new()
                .fill(DIALOG_FILL)
                .stroke(Stroke::new(1.0, theme::LINE2))
                .corner_radius(CornerRadius::same(10)),
        )
        .show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::hover());
            let header = Rect::from_min_size(rect.min, vec2(WIDTH, HEADER_H));
            let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - FOOTER_H), rect.max);
            let body = Rect::from_min_max(
                pos2(rect.left(), header.bottom()),
                pos2(rect.right(), footer.top()),
            );
            let nav = Rect::from_min_size(body.min, vec2(NAV_W, body.height()));
            let content = Rect::from_min_max(pos2(nav.right(), body.top()), body.max);

            dialog_header(ui, app, header, out);
            ui.painter().hline(
                rect.x_range(),
                header.bottom(),
                Stroke::new(1.0, theme::LINE),
            );
            ui.painter()
                .hline(rect.x_range(), footer.top(), Stroke::new(1.0, theme::LINE));
            ui.painter().rect_filled(nav, CornerRadius::ZERO, theme::BG);
            ui.painter()
                .vline(nav.right(), nav.y_range(), Stroke::new(1.0, theme::LINE));

            nav_list(ui, app, nav, &mut state);
            ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
                page(ui, app, &mut s, &mut state, out)
            });
            dialog_footer(ui, app, footer, out);
        });

    if modal.should_close() {
        out.push(Command::OpenSettings(false));
    }
    // Reset Defaults replaces the settings; the page's edited copy is stale this frame.
    if s != app.settings && !out.contains(&Command::ResetSettings) {
        out.push(Command::UpdateSettings(Box::new(s)));
    }
    ctx.data_mut(|d| d.insert_temp(state_id, state));
}

fn dialog_header(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let icon = Rect::from_min_size(
        pos2(rect.left() + 18.0, rect.center().y - 9.0),
        vec2(18.0, 18.0),
    );
    Icon::Settings.paint(ui, icon, theme::TEXT);
    ui.painter().text(
        pos2(icon.right() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        app.i18n.t("settings-title"),
        egui::FontId::new(14.5, theme::semibold()),
        theme::TEXT,
    );
    let close = Rect::from_min_size(
        pos2(rect.right() - 8.0 - theme::BUTTON_H, rect.center().y - 17.0),
        vec2(34.0, 34.0),
    );
    let clicked = ui
        .scope_builder(UiBuilder::new().max_rect(close), |ui| {
            Btn::icon(Icon::Close)
                .kind(Kind::Quiet)
                .tip(&app.i18n.t("close"))
                .show(ui)
                .clicked()
        })
        .inner;
    if clicked {
        out.push(Command::OpenSettings(false));
    }
}

fn dialog_footer(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let inner = rect.shrink2(vec2(14.0, 0.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if Btn::new(Icon::Reset, &app.i18n.t("reset-defaults"))
                .show(ui)
                .clicked()
            {
                out.push(Command::ResetSettings);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(app.i18n.t("settings-saved"))
                        .font(egui::FontId::proportional(12.0))
                        .color(theme::TEXT3),
                );
            });
        },
    );
}

fn nav_list(ui: &mut Ui, app: &SeraphimApp, rect: Rect, state: &mut PageState) {
    let mut y = rect.top() + 8.0;
    for (section, icon, id) in SECTIONS {
        let r = Rect::from_min_size(pos2(rect.left() + 8.0, y), vec2(rect.width() - 16.0, 36.0));
        let resp = ui.interact(r, Id::unique(("settings_nav", id)), Sense::click());
        let on = state.active == Some(section);
        if on {
            ui.painter().rect_filled(
                r,
                CornerRadius::same(6),
                Color32::from_rgb(0x2e, 0x2e, 0x2e),
            );
            ui.painter().rect_filled(
                Rect::from_min_size(r.min, vec2(2.0, r.height())),
                CornerRadius::ZERO,
                theme::ACCENT,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(
                r,
                CornerRadius::same(6),
                Color32::from_rgb(0x26, 0x26, 0x26),
            );
        }
        let color = if on { Color32::WHITE } else { theme::TEXT2 };
        let ir = Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 7.0), vec2(14.0, 14.0));
        icon.paint(ui, ir, color);
        ui.painter().text(
            pos2(ir.right() + 10.0, r.center().y),
            Align2::LEFT_CENTER,
            app.i18n.t(id),
            theme::body(),
            color,
        );
        if resp.clicked() {
            state.jump = Some(section);
        }
        y = r.bottom();
    }
}

fn page(
    ui: &mut Ui,
    app: &SeraphimApp,
    s: &mut Settings,
    state: &mut PageState,
    out: &mut Vec<Command>,
) {
    let jump = state.jump.take();
    let mut tops = Vec::new();
    let output = ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 4,
                bottom: 24,
            })
            .show(ui, |ui| {
                let origin = ui.min_rect().top();
                let mut heading = |ui: &mut Ui, section: Section, id: &str| {
                    ui.add_space(14.0);
                    let resp = ui.label(
                        RichText::new(app.i18n.t(id))
                            .font(egui::FontId::new(15.0, theme::semibold()))
                            .color(theme::TEXT),
                    );
                    tops.push((section, resp.rect.top() - origin));
                    if jump == Some(section) {
                        resp.scroll_to_me_animation(
                            Some(Align::TOP),
                            egui::style::ScrollAnimation::none(),
                        );
                    }
                    ui.add_space(2.0);
                };
                let t = |id: &str| app.i18n.t(id);

                heading(ui, Section::Preview, "nav-preview");
                row(
                    ui,
                    &t("set-background"),
                    Some(&t("set-background-sub")),
                    |ui| {
                        let opts = [
                            (BackgroundPreview::KeepRate, t("bg-keep")),
                            (BackgroundPreview::DropTo1Fps, t("bg-drop")),
                            (BackgroundPreview::Pause, t("bg-pause")),
                        ];
                        if let Some(v) = dropdown(ui, s.preview.background, &opts, CONTROL_W) {
                            s.preview.background = v;
                        }
                    },
                );
                toggle_row(
                    ui,
                    &t("set-pause-hidden"),
                    None,
                    &mut s.preview.pause_when_hidden,
                );
                row(ui, &t("set-quality"), Some(&t("set-quality-sub")), |ui| {
                    let opts = [
                        (PreviewQuality::Low, t("quality-low")),
                        (PreviewQuality::Balanced, t("quality-balanced")),
                        (PreviewQuality::High, t("quality-high")),
                    ];
                    if let Some(v) = dropdown(ui, s.preview.quality, &opts, CONTROL_W) {
                        s.preview.quality = v;
                    }
                });
                toggle_row(ui, &t("set-show-cursor"), None, &mut s.preview.show_cursor);
                row(ui, &t("set-widget-fps"), None, |ui| {
                    let opts: Vec<_> = WIDGET_FPS
                        .iter()
                        .map(|&f| (f, app.i18n.t_args("fps-value", &[("fps", f.into())])))
                        .collect();
                    if let Some(v) = dropdown(ui, s.preview.widget_fps, &opts, CONTROL_W) {
                        s.preview.widget_fps = v;
                    }
                });

                heading(ui, Section::Canvas, "nav-canvas");
                toggle_row(
                    ui,
                    &t("set-snap"),
                    Some(&t("set-snap-sub")),
                    &mut s.canvas.snap,
                );
                toggle_row(ui, &t("set-guides"), None, &mut s.canvas.guides);
                row(ui, &t("set-nudge"), Some(&t("set-nudge-sub")), |ui| {
                    let opts: Vec<_> = NUDGE_STEPS
                        .iter()
                        .map(|&p| (p, app.i18n.t_args("px-value", &[("px", p.into())])))
                        .collect();
                    if let Some(v) = dropdown(ui, s.canvas.nudge_shift_px, &opts, CONTROL_W) {
                        s.canvas.nudge_shift_px = v;
                    }
                });

                heading(ui, Section::Safety, "nav-safety");
                row(
                    ui,
                    &t("set-countdown"),
                    Some(&t("set-countdown-sub")),
                    |ui| {
                        let opts: Vec<_> = [15u32, 20, 30, 45, 60, 90, 120]
                            .iter()
                            .map(|&x| (x, app.i18n.t_args("seconds-value", &[("s", x.into())])))
                            .collect();
                        if let Some(v) = dropdown(ui, s.safety.revert_seconds, &opts, CONTROL_W) {
                            s.safety.revert_seconds = v;
                        }
                    },
                );
                toggle_row(
                    ui,
                    &t("set-confirm-scale"),
                    Some(&t("set-confirm-scale-sub")),
                    &mut s.safety.confirm_scale,
                );
                toggle_row(
                    ui,
                    &t("set-confirm-disable"),
                    None,
                    &mut s.safety.confirm_disable,
                );
                row(ui, &t("set-history"), None, |ui| {
                    let mut opts: Vec<_> = [10u32, 25, 50, 100, 200, 500]
                        .iter()
                        .map(|&n| (n, app.i18n.t_args("history-last", &[("n", n.into())])))
                        .collect();
                    opts.insert(0, (0, t("history-off")));
                    if !opts.iter().any(|(v, _)| *v == s.safety.history_size) {
                        let n = s.safety.history_size;
                        opts.push((n, app.i18n.t_args("history-last", &[("n", n.into())])));
                    }
                    if let Some(v) = dropdown(ui, s.safety.history_size, &opts, CONTROL_W) {
                        s.safety.history_size = v;
                    }
                });
                toggle_row(
                    ui,
                    &t("set-clear-history"),
                    None,
                    &mut s.safety.clear_history_on_exit,
                );

                heading(ui, Section::Window, "nav-window");
                toggle_row(
                    ui,
                    &t("set-autostart"),
                    None,
                    &mut s.window.start_with_windows,
                );
                toggle_row(
                    ui,
                    &t("set-remember-geometry"),
                    None,
                    &mut s.window.remember_geometry,
                );
                row(ui, &t("set-close-button"), None, |ui| {
                    let opts = [
                        (CloseButton::WidgetMode, t("close-widget")),
                        (CloseButton::Quit, t("close-quit")),
                    ];
                    if let Some(v) = dropdown(ui, s.window.close_button, &opts, CONTROL_W) {
                        s.window.close_button = v;
                    }
                });

                heading(ui, Section::Profiles, "nav-profiles");
                let folder = app.startup.dirs.root.display().to_string();
                row(ui, &t("set-folder"), Some(&t("set-folder-sub")), |ui| {
                    let g = crate::widgets::truncated(
                        ui,
                        &folder,
                        egui::FontId::proportional(12.0),
                        theme::TEXT2,
                        236.0,
                    );
                    let (r, resp) = ui.allocate_exact_size(vec2(250.0, 30.0), Sense::hover());
                    ui.painter()
                        .rect_filled(r, CornerRadius::same(5), theme::BG3);
                    ui.painter().rect_stroke(
                        r,
                        CornerRadius::same(5),
                        Stroke::new(1.0, theme::LINE),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().galley(
                        pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0),
                        g,
                        theme::TEXT2,
                    );
                    resp.on_hover_text(&folder);
                });
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 44.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        // Profiles arrive in M5.
                        Btn::new(Icon::DocumentExport, &t("export-all"))
                            .enabled(false)
                            .show(ui);
                        Btn::new(Icon::DocumentImport, &t("import"))
                            .enabled(false)
                            .show(ui);
                        if Btn::new(Icon::FolderOpen, &t("open-folder"))
                            .show(ui)
                            .clicked()
                        {
                            let _ = std::fs::create_dir_all(&app.startup.dirs.root);
                            out.push(Command::Open(folder.clone()));
                        }
                    },
                );
                toggle_row(
                    ui,
                    &t("set-store-ddc"),
                    Some(&t("set-store-ddc-sub")),
                    &mut s.profiles.store_ddc,
                );
                toggle_row(
                    ui,
                    &t("set-store-input"),
                    Some(&t("set-store-ddc-sub")),
                    &mut s.profiles.store_input,
                );
                row(ui, &t("set-match-by"), None, |ui| {
                    let opts = [
                        (MatchBy::ModelAndSerial, t("match-model-serial")),
                        (MatchBy::ModelOnly, t("match-model")),
                    ];
                    if let Some(v) = dropdown(ui, s.profiles.match_by, &opts, CONTROL_W) {
                        s.profiles.match_by = v;
                    }
                });

                heading(ui, Section::Shortcuts, "nav-shortcuts");
                caps_heading(ui, &t("shortcuts-global"));
                key_row(
                    ui,
                    &t("sc-toggle-widget"),
                    &s.shortcuts.toggle_widget.to_string(),
                );
                key_row(ui, &t("sc-identify"), &s.shortcuts.identify.to_string());
                key_row(
                    ui,
                    &t("sc-cursor-locator"),
                    &s.shortcuts.cursor_locator.to_string(),
                );
                caps_heading(ui, &t("shortcuts-app"));
                for (id, keys) in [
                    ("sc-view", "Ctrl+T"),
                    ("sc-preview", "Ctrl+P"),
                    ("sc-interactive", "Ctrl+I"),
                    ("sc-inspector", "Ctrl+B"),
                    ("sc-pin", "Ctrl+Shift+P"),
                    ("sc-apply", "Ctrl+Enter"),
                    ("sc-undo", "Ctrl+Z"),
                ] {
                    key_row(ui, &t(id), keys);
                }

                heading(ui, Section::About, "nav-about");
                about(ui, app, out);

                heading(ui, Section::Debug, "nav-debug");
                debug_section(ui, app, out);
            });
    });

    // The active section is the last heading at or above the top of the visible area.
    let scroll_top = output.state.clamped_offset().y + 24.0;
    state.active = tops
        .iter()
        .rev()
        .find(|(_, top)| *top <= scroll_top)
        .or(tops.first())
        .map(|(s, _)| *s);
    // At the very bottom, the last section is active even if its heading can't reach the top.
    let max_scroll = (output.content_size.y - output.inner_rect.height()).max(0.0);
    if output.state.clamped_offset().y >= max_scroll - 1.0 && max_scroll > 0.0 {
        state.active = tops.last().map(|(s, _)| *s);
    }
    let offset = output.state.clamped_offset().y;
    if let Some(j) = jump {
        state.pinned = Some((j, None));
    }
    state.pinned = match state.pinned {
        // The frame after a jump: remember where it landed.
        Some((sec, None)) if jump.is_none() => Some((sec, Some(offset))),
        Some((_, Some(at))) if (offset - at).abs() > 0.5 => None,
        p => p,
    };
    if let Some((sec, _)) = state.pinned {
        state.active = Some(sec);
    }
    if let Some(a) = state.active {
        s.ui.settings_section = a;
    }
    state.tops = tops;
}

/// A settings row (`.dc .row`): label with optional grey subtitle, control on the right,
/// thin line below.
fn row(ui: &mut Ui, label: &str, sub: Option<&str>, control: impl FnOnce(&mut Ui)) {
    let h = if sub.is_some() { 48.0 } else { 40.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let label_y = if sub.is_some() {
        rect.center().y - 8.0
    } else {
        rect.center().y
    };
    p.text(
        pos2(rect.left(), label_y),
        Align2::LEFT_CENTER,
        label,
        theme::body(),
        theme::TEXT,
    );
    if let Some(sub) = sub {
        p.text(
            pos2(rect.left(), rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            sub,
            theme::small(),
            theme::TEXT3,
        );
    }
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, ROW_LINE),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
        control,
    );
}

fn toggle_row(ui: &mut Ui, label: &str, sub: Option<&str>, value: &mut bool) {
    row(ui, label, sub, |ui| {
        if toggle(ui, *value, true).clicked() {
            *value = !*value;
        }
    });
}

/// A shortcut shown as a key cap (shortcut editing is not built yet).
fn key_row(ui: &mut Ui, label: &str, keys: &str) {
    row(ui, label, None, |ui| {
        let g = ui.painter().layout_no_wrap(
            keys.to_owned(),
            egui::FontId::monospace(12.0),
            theme::TEXT,
        );
        let (r, _) = ui.allocate_exact_size(g.size() + vec2(16.0, 6.0), Sense::hover());
        ui.painter()
            .rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x2e, 0x2e, 0x2e));
        ui.painter().rect_stroke(
            r,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
        ui.painter().galley(r.min + vec2(8.0, 3.0), g, theme::TEXT);
    });
}

fn about(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
        Icon::Seraphim.paint(ui, r, theme::TEXT);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            let mut job = egui::text::LayoutJob::default();
            let font = egui::FontId::new(22.0, theme::light());
            job.append(
                "SERAPHIM",
                0.0,
                egui::TextFormat {
                    font_id: font,
                    color: theme::TEXT,
                    extra_letter_spacing: 22.0 * 0.14,
                    ..Default::default()
                },
            );
            ui.label(job);
            ui.label(
                RichText::new(format!("v{}", seraphim_core::VERSION))
                    .font(egui::FontId::monospace(12.0))
                    .color(theme::TEXT3),
            );
        });
    });
    ui.add_space(12.0);
    ui.label(
        RichText::new(format!("{}\n{}", t("app-tagline"), t("app-tagline-2"))).color(theme::TEXT2),
    );
    ui.add_space(10.0);
    let link = |ui: &mut Ui, icon: Icon, text: &str, color: Color32| -> egui::Response {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            icon.paint(ui, r, color);
            ui.add(egui::Label::new(RichText::new(text).color(color)).sense(Sense::click()))
        })
        .inner
    };
    if link(ui, Icon::Launch, "heracl.es/seraphim", theme::ACCENT)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.push(Command::Open("https://heracl.es/seraphim".into()));
    }
    if link(ui, Icon::Document, &t("about-changelog"), theme::TEXT2)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.push(Command::OpenSettings(false));
        out.push(Command::ToggleChangelog(true));
    }
    link(ui, Icon::Information, &t("about-licences"), theme::TEXT2);
    link(ui, Icon::Security, &t("about-offline"), theme::TEXT3);
    ui.add_space(14.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::LINE));
    ui.add_space(10.0);
    ui.label(
        RichText::new(t("about-credit"))
            .italics()
            .font(egui::FontId::proportional(12.0))
            .color(theme::TEXT3),
    );
}

/// Read-only debug report with a Copy button at the field's top right.
fn debug_section(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    ui.label(
        RichText::new(app.i18n.t("debug-sub"))
            .font(theme::small())
            .color(theme::TEXT3),
    );
    ui.add_space(8.0);
    let report = debug::report(app, ui.ctx());
    let field = Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x1a, 0x1a))
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin {
            left: 10,
            right: 44,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // A `&str` buffer makes the TextEdit read-only but still selectable.
            ui.add(
                TextEdit::multiline(&mut report.as_str())
                    .font(egui::FontId::monospace(11.0))
                    .text_color(theme::TEXT2)
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY)
                    .desired_rows(16),
            );
        });
    let corner = Rect::from_min_size(
        pos2(
            field.response.rect.right() - 6.0 - 34.0,
            field.response.rect.top() + 6.0,
        ),
        vec2(34.0, 34.0),
    );
    let clicked = ui
        .scope_builder(UiBuilder::new().max_rect(corner), |ui| {
            Btn::icon(Icon::Copy)
                .tip(&app.i18n.t("debug-copy-tip"))
                .show(ui)
                .clicked()
        })
        .inner;
    if clicked {
        out.push(Command::CopyText(report));
    }
}
