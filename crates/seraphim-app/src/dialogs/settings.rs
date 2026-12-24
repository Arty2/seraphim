//! The Settings window (PLAN.md §1 "Settings window", mockup screen 12): one scrolling
//! page; the left-hand list jumps to each section and follows the scroll. Footer: Reset
//! Defaults and "Changes save automatically". The last section, Debug, holds a read-only
//! report for development and bug reports, with a Copy button.
//!
//! The page edits a copy of the settings and sends it back as one command when anything
//! changed, so every control is a plain `&mut` binding.

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Rect, RichText, ScrollArea,
    Sense, Stroke, TextEdit, Ui, UiBuilder, pos2, vec2,
};
use seraphim_core::settings::{
    Accent, BackgroundPreview, CloseButton, FindMouseCtrl, FindMouseScreen, MatchBy, MouseEdges,
    NUDGE_STEPS, PreviewCursor, PreviewOverlays, PreviewQuality, SHAKE_DISTANCES, Settings,
    WIDGET_FPS,
};

use seraphim_core::keymap::{Action, Keymap, MAX_KEYS, Refusal};
use seraphim_core::shortcut::Shortcut;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::{Btn, Kind, caps_heading, dropdown, toggle};
use crate::{debug, theme};
use seraphim_core::settings::SettingsSection as Section;

const WIDTH: f32 = 820.0;
const MAX_HEIGHT: f32 = 760.0;
const HEADER_H: f32 = 50.0;
const FOOTER_H: f32 = 56.0;
const NAV_W: f32 = 200.0;
const CONTROL_W: f32 = 168.0;
const DIALOG_FILL: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
const ROW_LINE: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);

/// In the order the page shows them: the app (About, General, Appearance), what's in
/// its window (Previews, Canvas, other apps' windows), the show and its history, saved
/// setups, the pointer, keys, and Debug.
pub(crate) const SECTIONS: [(Section, Icon, &str); 13] = [
    (Section::About, Icon::Information, "nav-about"),
    (Section::General, Icon::Settings, "nav-general"),
    (Section::Appearance, Icon::Contrast, "nav-appearance"),
    (Section::Preview, Icon::Image, "nav-preview"),
    (Section::Canvas, Icon::ScreenMap, "nav-canvas"),
    (Section::AppWindows, Icon::Application, "nav-app-windows"),
    (Section::Show, Icon::Events, "nav-show"),
    (Section::Remote, Icon::Devices, "nav-remote"),
    (Section::Safety, Icon::Security, "nav-safety"),
    (Section::Profiles, Icon::Folder, "nav-profiles"),
    (Section::Mouse, Icon::Cursor1, "nav-mouse"),
    (Section::Shortcuts, Icon::Keyboard, "nav-shortcuts"),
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
    /// Jumps made again after one landed short of its heading.
    settle: u8,
}

/// Where the dialog's window starts, in points, kept until it closes.
fn place_id() -> Id {
    Id::unique("settings-window-at")
}

/// Forgets where the dialog's window was, so it opens centred on Seraphim's next time.
pub fn forget_place(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<egui::Pos2>(place_id()));
}

/// The dialog's window centred on Seraphim's, chosen when it opens and kept so a drag
/// isn't undone. `None` where Seraphim's place isn't known (the demo): the system picks.
fn place(ctx: &egui::Context, app: &SeraphimApp, size: egui::Vec2) -> Option<egui::Pos2> {
    if let Some(at) = ctx.data(|d| d.get_temp::<egui::Pos2>(place_id())) {
        return Some(at);
    }
    let window = app.self_rect.filter(|_| !app.is_demo())?;
    let ppp = ctx
        .input(|i| i.viewport().native_pixels_per_point)
        .unwrap_or(1.0);
    let centre = egui::pos2(
        (window.x + window.w / 2) as f32 / ppp,
        (window.y + window.h / 2) as f32 / ppp,
    );
    let at = (centre - size / 2.0).max(egui::Pos2::ZERO);
    ctx.data_mut(|d| d.insert_temp(place_id(), at));
    Some(at)
}

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let state_id = Id::unique("settings_page");
    let mut state: PageState = ctx.data(|d| d.get_temp(state_id)).unwrap_or_default();
    let mut s = app.settings.clone();
    let height = MAX_HEIGHT
        .min(ctx.content_rect().height() - 40.0)
        .max(300.0);

    let recording_before = recording(&ctx).is_some();
    let searching_before = !search_text(&ctx).is_empty();
    let mut builder = egui::ViewportBuilder::default()
        .with_title(app.i18n.t("settings-title"))
        .with_inner_size([WIDTH, height])
        // The page is its own height; the window isn't resized.
        .with_resizable(false)
        // No title bar: the dialog's own header moves it and has Close.
        .with_decorations(false)
        .with_window_level(if app.overlays_up() {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        });
    // The same spot every frame, so a drag isn't undone.
    if let Some(at) = place(&ctx, app, vec2(WIDTH, height)) {
        builder = builder.with_position(at);
    }
    // Where the system can't give it a window of its own, egui draws one in Seraphim's.
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("settings_window"),
        builder,
        |ui, _| {
            let ctx = ui.ctx().clone();
            // Opened (not drawn last frame): go back to the section looked at last time. The
            // window's own frames are counted, not Seraphim's.
            let frame = ctx.cumulative_frame_nr();
            if state.last_frame + 1 < frame || state.last_frame == 0 {
                state.jump = Some(s.ui.settings_section);
            }
            state.last_frame = frame;
            egui::CentralPanel::default()
                .frame(Frame::new().fill(DIALOG_FILL))
                .show(ui, |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::hover());
                    let header = Rect::from_min_size(rect.min, vec2(WIDTH, HEADER_H));
                    let footer =
                        Rect::from_min_max(pos2(rect.left(), rect.bottom() - FOOTER_H), rect.max);
                    let body = Rect::from_min_max(
                        pos2(rect.left(), header.bottom()),
                        pos2(rect.right(), footer.top()),
                    );
                    let nav = Rect::from_min_size(body.min, vec2(NAV_W, body.height()));
                    let content = Rect::from_min_max(pos2(nav.right(), body.top()), body.max);

                    dialog_header(ui, app, header, out);
                    // The nav pane's fill first, then the lines over it: its top border shows as
                    // its bottom one does.
                    ui.painter().rect_filled(nav, CornerRadius::ZERO, theme::BG);
                    ui.painter().hline(
                        rect.x_range(),
                        header.bottom(),
                        Stroke::new(1.0, theme::LINE),
                    );
                    ui.painter()
                        .hline(rect.x_range(), footer.top(), Stroke::new(1.0, theme::LINE));
                    ui.painter()
                        .vline(nav.right(), nav.y_range(), Stroke::new(1.0, theme::LINE));

                    nav_list(ui, app, nav, &mut state);
                    reset_button(ui, app, nav, out);
                    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
                        page(ui, app, &mut s, &mut state, out)
                    });
                    dialog_footer(ui, app, footer);
                });
            // A window of its own has no edge without a title bar: a line round it.
            if !ctx.embed_viewports() {
                ui.painter().rect_stroke(
                    ctx.content_rect(),
                    0.0,
                    Stroke::new(1.0, theme::LINE2),
                    egui::StrokeKind::Inside,
                );
            }
            // Esc while recording a shortcut cancels the recording, not the window. (The flag is
            // read before this frame's keys cleared it.)
            // Esc while searching clears the search first, not the window.
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let close = esc || ctx.input(|i| i.viewport().close_requested());
            if close && !recording_before {
                if esc && searching_before {
                    ctx.data_mut(|d| d.insert_temp(search_id(), String::new()));
                } else {
                    out.push(Command::OpenSettings(false));
                }
            }
            // A recording whose row wasn't drawn this frame (another section, or a search that
            // hides it) ends: it would otherwise keep the global shortcuts paused, unseen.
            let pass = ctx.cumulative_pass_nr();
            if recording(&ctx).is_some()
                && ctx.data(|d| d.get_temp::<u64>(recording_seen_id())) != Some(pass)
            {
                ctx.data_mut(|d| {
                    d.remove::<(Action, usize)>(recording_id());
                    for a in Action::ALL {
                        d.remove::<String>(message_id(a));
                    }
                });
            }
            // Reset Defaults puts every shortcut back, and closing ends a recording: drop
            // recordings and their messages.
            if out.contains(&Command::ResetSettings) || out.contains(&Command::OpenSettings(false))
            {
                ctx.data_mut(|d| {
                    d.remove::<(Action, usize)>(recording_id());
                    for a in Action::ALL {
                        d.remove::<String>(message_id(a));
                    }
                });
            }
            // Reset Defaults replaces the settings; the page's edited copy is stale this frame.
            if s != app.settings && !out.contains(&Command::ResetSettings) {
                out.push(Command::UpdateSettings(Box::new(s.clone())));
            }
        },
    );
    ctx.data_mut(|d| d.insert_temp(state_id, state));
}

fn dialog_header(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    // In a window of its own the header moves it, anywhere the close button isn't (it's
    // added after, so it takes the pointer first). Dragged past Seraphim's window or off
    // it to another monitor, the dialog goes with it.
    if !ui.ctx().embed_viewports() {
        let grab = ui.interact(
            rect,
            Id::unique("settings-move-window"),
            egui::Sense::drag(),
        );
        if grab.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }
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

fn dialog_footer(ui: &mut Ui, app: &SeraphimApp, rect: Rect) {
    let inner = rect.shrink2(vec2(14.0, 0.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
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

/// Reset Defaults at the foot of the section list, as wide as it, with the same margin
/// left, right and below. It asks again: the first click turns it into "Click Again to
/// Reset" for a few seconds.
fn reset_button(ui: &mut Ui, app: &SeraphimApp, nav: Rect, out: &mut Vec<Command>) {
    const ASK_SECS: f64 = 4.0;
    let margin = 8.0;
    let r = Rect::from_min_max(
        pos2(nav.left() + margin, nav.bottom() - margin - theme::BUTTON_H),
        pos2(nav.right() - margin, nav.bottom() - margin),
    );
    let id = Id::unique("reset_defaults_asked");
    let now = ui.input(|i| i.time);
    let asked = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|t| now - t < ASK_SECS);
    let label = app.i18n.t(if asked {
        "reset-defaults-again"
    } else {
        "reset-defaults"
    });
    let clicked = ui
        .scope_builder(UiBuilder::new().max_rect(r), |ui| {
            Btn::new(Icon::Reset, &label)
                .kind(if asked { Kind::Danger } else { Kind::Normal })
                .min_width(r.width())
                .show(ui)
                .clicked()
        })
        .inner;
    if clicked {
        if asked {
            ui.ctx().data_mut(|d| d.remove::<f64>(id));
            out.push(Command::ResetSettings);
        } else {
            ui.ctx().data_mut(|d| d.insert_temp(id, now));
        }
    }
    if asked {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(ASK_SECS));
    }
}

/// The search field and the section list, scrolling above Reset Defaults when the window
/// is too short to show them all.
fn nav_list(ui: &mut Ui, app: &SeraphimApp, rect: Rect, state: &mut PageState) {
    /// Room kept under the list for Reset Defaults: its margin, height and the margin above.
    const FOOT: f32 = 8.0 + theme::BUTTON_H + 8.0;
    /// The search field's top margin, its height and the gap under it, as `nav_items` lays out.
    const HEAD: f32 = 10.0 + theme::BUTTON_H + 8.0;
    /// One section's row.
    const ROW: f32 = 36.0;
    let list = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - FOOT));
    ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
        ScrollArea::vertical()
            .id_salt("settings_nav_scroll")
            .auto_shrink(false)
            .show(ui, |ui| {
                let height = HEAD + ROW * SECTIONS.len() as f32;
                let (area, _) = ui.allocate_exact_size(vec2(list.width(), height), Sense::hover());
                nav_items(ui, app, area, state);
            });
    });
}

fn nav_items(ui: &mut Ui, app: &SeraphimApp, rect: Rect, state: &mut PageState) {
    // The search field first, above the sections.
    let field = Rect::from_min_size(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        vec2(rect.width() - 16.0, theme::BUTTON_H),
    );
    search_bar(ui, app, field);
    let mut y = field.bottom() + 8.0;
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
                theme::accent(),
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
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique("settings_hits"), 0u32));
    let output = ScrollArea::vertical()
        .id_salt("settings_page_scroll")
        .auto_shrink(false)
        .show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin {
                    left: 22,
                    right: 22,
                    top: 4,
                    bottom: 24,
                })
                .show(ui, |ui| {
                    let origin = ui.min_rect().top();
                    // Each section starts with a large title over a full-width line, so the
                    // sections stand apart in the one long page.
                    let searching = !search(ui).is_empty();
                    // A section's Reset (its own settings back to their defaults), asked for
                    // in a heading; done after the page, which holds the settings.
                    let mut reset: Option<Section> = None;
                    let mut heading = |ui: &mut Ui, section: Section, id: &str| {
                        if searching {
                            return;
                        }
                        ui.add_space(26.0);
                        let resp = ui
                            .horizontal(|ui| {
                                let title = ui.label(
                                    RichText::new(app.i18n.t(id))
                                        .font(egui::FontId::new(20.0, theme::semibold()))
                                        .color(theme::TEXT),
                                );
                                if !matches!(section, Section::About | Section::Debug) {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if section_reset(ui, app, section) {
                                            reset = Some(section);
                                        }
                                    });
                                }
                                title
                            })
                            .inner;
                        let (line, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
                        ui.painter().hline(
                            line.x_range(),
                            line.center().y,
                            Stroke::new(1.0, theme::LINE2),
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

                    heading(ui, Section::About, "nav-about");
                    if searching {
                        update_rows(ui, app, &mut s.window, out);
                    } else {
                        about(ui, app, &mut s.window, out);
                    }

                    heading(ui, Section::General, "nav-general");
                    toggle_row(
                        ui,
                        &t("set-autostart"),
                        Some(&t("set-autostart-sub")),
                        &mut s.window.start_with_windows,
                    );
                    toggle_row(
                        ui,
                        &t("set-remember-geometry"),
                        None,
                        &mut s.window.remember_geometry,
                    );
                    row(ui, &t("set-grace"), Some(&t("set-grace-sub")), |ui| {
                        let secs = |x: u32| match x {
                            0 => t("grace-off"),
                            x => app.i18n.t_args("seconds-value", &[("s", x.into())]),
                        };
                        let now = s.window.disconnect_grace_s;
                        let mut opts: Vec<_> = [0u32, 3, 5, 10].map(|x| (x, secs(x))).to_vec();
                        // A value set in the file (any in range) shows as itself.
                        if !opts.iter().any(|(v, _)| *v == now) {
                            opts.push((now, secs(now)));
                            opts.sort_by_key(|(v, _)| *v);
                        }
                        if let Some(v) = dropdown(ui, now, &opts, CONTROL_W) {
                            s.window.disconnect_grace_s = v;
                        }
                    });
                    toggle_row(
                        ui,
                        &t("set-hide-capture"),
                        Some(&t("set-hide-capture-sub")),
                        &mut s.window.hide_from_capture,
                    );
                    toggle_row(
                        ui,
                        &t("set-maximize-across"),
                        Some(&t("set-maximize-across-sub")),
                        &mut s.window.maximize_across,
                    );
                    // The close button: the widget (default) or a real ×.
                    let mut to_widget = s.window.close_button == CloseButton::WidgetMode;
                    toggle_row(ui, &t("set-close-widget"), None, &mut to_widget);
                    s.window.close_button = if to_widget {
                        CloseButton::WidgetMode
                    } else {
                        CloseButton::Quit
                    };
                    toggle_row(
                        ui,
                        &t("set-widget-transparent"),
                        Some(&t("set-widget-transparent-sub")),
                        &mut s.window.widget_transparent,
                    );
                    heading(ui, Section::Appearance, "nav-appearance");
                    row(ui, &t("set-accent"), Some(&t("set-accent-sub")), |ui| {
                        let opts = [
                            (Accent::Cyan, t("accent-cyan")),
                            (Accent::Windows, t("accent-windows")),
                            (Accent::Custom, t("accent-custom")),
                        ];
                        // Your own: its colour beside the list.
                        let custom = s.window.accent == Accent::Custom;
                        let w = if custom {
                            CONTROL_W - COLOR_W - ui.spacing().item_spacing.x
                        } else {
                            CONTROL_W
                        };
                        if custom {
                            color_button(ui, &mut s.window.accent_custom);
                        }
                        if let Some(v) = dropdown(ui, s.window.accent, &opts, w) {
                            s.window.accent = v;
                        }
                    });
                    // Preview, Live and On Top, each with Reset to its default.
                    use seraphim_core::settings::Rgb;
                    for (label, sub, value, default) in [
                        (
                            "set-preview-color",
                            "set-preview-color-sub",
                            &mut s.window.preview_color,
                            Rgb::PREVIEW_GREEN,
                        ),
                        (
                            "set-live-color",
                            "set-live-color-sub",
                            &mut s.window.live_color,
                            Rgb::LIVE_RED,
                        ),
                        (
                            "set-on-top-color",
                            "set-on-top-color-sub",
                            &mut s.window.on_top_color,
                            Rgb::ON_TOP_PURPLE,
                        ),
                    ] {
                        row(ui, &t(label), Some(&t(sub)), |ui| {
                            if Btn::icon(Icon::Reset)
                                .kind(Kind::Quiet)
                                .enabled(*value != default)
                                .tip(&t("color-reset-tip"))
                                .show(ui)
                                .clicked()
                            {
                                *value = default;
                            }
                            color_button(ui, value);
                        });
                    }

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
                    row(ui, &t("set-cursor"), Some(&t("set-cursor-sub")), |ui| {
                        let opts = [
                            (PreviewCursor::Larger, t("cursor-larger")),
                            (PreviewCursor::Actual, t("cursor-actual")),
                            (PreviewCursor::Off, t("cursor-off")),
                        ];
                        if let Some(v) = dropdown(ui, s.preview.cursor, &opts, CONTROL_W) {
                            s.preview.cursor = v;
                        }
                    });
                    row(ui, &t("set-overlays"), Some(&t("set-overlays-sub")), |ui| {
                        let opts = [
                            (PreviewOverlays::Translucent, t("overlays-translucent")),
                            (PreviewOverlays::Opaque, t("overlays-opaque")),
                        ];
                        if let Some(v) = dropdown(ui, s.preview.overlays, &opts, CONTROL_W) {
                            s.preview.overlays = v;
                        }
                    });
                    row(ui, &t("set-widget-fps"), None, |ui| {
                        // Adaptive first (the default), then the fixed rates.
                        let adaptive = seraphim_core::settings::ADAPTIVE_FPS;
                        let opts: Vec<_> = std::iter::once((
                            (adaptive, true),
                            crate::chrome::fps_label(app, adaptive, true),
                        ))
                        .chain(
                            WIDGET_FPS
                                .iter()
                                .map(|&f| ((f, false), crate::chrome::fps_label(app, f, false))),
                        )
                        .collect();
                        let now = (s.preview.widget_fps, s.preview.widget_fps_adaptive);
                        if let Some((f, a)) = dropdown(ui, now, &opts, CONTROL_W) {
                            s.preview.widget_fps = f;
                            s.preview.widget_fps_adaptive = a;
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
                    row(ui, &t("set-measure"), Some(&t("set-measure-sub")), |ui| {
                        use seraphim_core::settings::MeasureUnits;
                        let opts = [
                            (MeasureUnits::Centimeters, t("measure-unit-cm")),
                            (MeasureUnits::Inches, t("measure-unit-in")),
                        ];
                        if let Some(v) = dropdown(ui, s.canvas.measure_units, &opts, CONTROL_W) {
                            s.canvas.measure_units = v;
                        }
                    });

                    heading(ui, Section::AppWindows, "nav-app-windows");
                    let bad = s.window_actions.bad_custom();
                    let keys_sub = if bad.is_empty() {
                        t("window-keys-sub")
                    } else {
                        app.i18n
                            .t_args("window-keys-bad", &[("keys", bad.join(", ").into())])
                    };
                    row(ui, &t("window-keys"), Some(&keys_sub), |ui| {
                        ui.add(
                            crate::widgets::field(&mut s.window_actions.custom)
                                .hint_text("F9, Ctrl+Alt+P")
                                .desired_width(CONTROL_W),
                        );
                    });
                    toggle_row(
                        ui,
                        &t("window-run-on-send"),
                        Some(&t("window-run-on-send-sub")),
                        &mut s.window_actions.run_on_send,
                    );
                    window_apps(ui, app, &mut s.window_actions);
                    heading(ui, Section::Show, "nav-show");
                    row(ui, &t("set-fade"), Some(&t("set-fade-sub")), |ui| {
                        let opts: Vec<(u32, String)> = seraphim_core::settings::FADE_MS
                            .iter()
                            .map(|&ms| {
                                let secs = format!("{}", f64::from(ms) / 1000.0);
                                (ms, app.i18n.t_args("fade-secs", &[("s", secs.into())]))
                            })
                            .collect();
                        if let Some(v) = dropdown(ui, s.test_pattern.fade_ms, &opts, CONTROL_W) {
                            s.test_pattern.fade_ms = v;
                        }
                    });

                    let sub = t("set-timer-warning-sub");
                    row(ui, &t("set-timer-warning"), Some(&sub), |ui| {
                        let opts: Vec<(u32, String)> = seraphim_core::settings::TIMER_WARNING_MIN
                            .iter()
                            .map(|&min| {
                                let name = match min {
                                    0 => t("timer-warning-auto"),
                                    _ => {
                                        app.i18n.t_args("timer-warning-min", &[("min", min.into())])
                                    }
                                };
                                (min, name)
                            })
                            .collect();
                        if let Some(v) = dropdown(ui, s.show.timer_warning_min, &opts, CONTROL_W) {
                            s.show.timer_warning_min = v;
                        }
                    });
                    toggle_row(
                        ui,
                        &t("set-keep-awake"),
                        Some(&t("set-keep-awake-sub")),
                        &mut s.show.keep_awake,
                    );
                    toggle_row(
                        ui,
                        &t("set-warn-audience"),
                        Some(&t("set-warn-audience-sub")),
                        &mut s.safety.warn_audience_drop,
                    );
                    toggle_row(
                        ui,
                        &t("set-video-preview"),
                        Some(&t("set-video-preview-sub")),
                        &mut s.ui.video_preview,
                    );
                    video_player_rows(ui, app, &mut s.test_pattern.video_player, out);

                    heading(ui, Section::Remote, "nav-remote");
                    remote_rows(ui, app, s);
                    heading(ui, Section::Safety, "nav-safety");
                    row(
                        ui,
                        &t("set-countdown"),
                        Some(&t("set-countdown-sub")),
                        |ui| {
                            let secs =
                                |x: u32| app.i18n.t_args("seconds-value", &[("s", x.into())]);
                            let mut opts: Vec<_> =
                                [15u32, 30, 60].iter().map(|&x| (x, secs(x))).collect();
                            // A value set in the file (any in range) shows as itself.
                            let now = s.safety.revert_seconds;
                            if !opts.iter().any(|(v, _)| *v == now) {
                                opts.push((now, secs(now)));
                                opts.sort_by_key(|(v, _)| *v);
                            }
                            if let Some(v) = dropdown(ui, s.safety.revert_seconds, &opts, CONTROL_W)
                            {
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
                        &t("set-remember-actions"),
                        Some(&app.i18n.t_args(
                            "set-remember-actions-sub",
                            &[("n", seraphim_core::settings::RECENT_ACTIONS.into())],
                        )),
                        &mut s.safety.remember_actions,
                    );
                    // Off: the ones remembered go too.
                    if !s.safety.remember_actions {
                        s.ui.recent_actions.clear();
                    }
                    row(
                        ui,
                        &t("set-music-kept"),
                        Some(&t("set-music-kept-sub")),
                        |ui| {
                            let opts: Vec<_> = seraphim_core::settings::MUSIC_KEPT
                                .iter()
                                .map(|&n| (n, app.i18n.t_args("music-kept-n", &[("n", n.into())])))
                                .collect();
                            if let Some(v) = dropdown(ui, s.safety.music_kept, &opts, CONTROL_W) {
                                s.safety.music_kept = v;
                            }
                        },
                    );
                    toggle_row(
                        ui,
                        &t("set-clear-history"),
                        Some(&t("set-clear-history-sub")),
                        &mut s.safety.clear_history_on_exit,
                    );
                    heading(ui, Section::Profiles, "nav-profiles");
                    let folder = app.startup.dirs.profiles().display().to_string();
                    row(ui, &t("set-folder"), Some(&t("set-folder-sub")), |ui| {
                        folder_box(ui, &folder);
                    });
                    // The folder's buttons go with the Profiles section, not with a search.
                    if !searching {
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
                                // The same folder icon as Media's Show in Folder.
                                if Btn::new(Icon::Folder, &t("open-folder")).show(ui).clicked() {
                                    let _ = std::fs::create_dir_all(app.startup.dirs.profiles());
                                    out.push(Command::Open(folder.clone()));
                                }
                            },
                        );
                    }
                    row(ui, &t("set-match-by"), None, |ui| {
                        let opts = [
                            (MatchBy::ModelAndSerial, t("match-model-serial")),
                            (MatchBy::ModelOnly, t("match-model")),
                        ];
                        if let Some(v) = dropdown(ui, s.profiles.match_by, &opts, CONTROL_W) {
                            s.profiles.match_by = v;
                        }
                    });

                    heading(ui, Section::Mouse, "nav-mouse");
                    toggle_row(
                        ui,
                        &t("find-mouse"),
                        Some(&t("find-mouse-sub")),
                        &mut s.find_mouse.enabled,
                    );
                    if s.find_mouse.enabled {
                        toggle_row(
                            ui,
                            &t("find-mouse-shake"),
                            Some(&t("find-mouse-shake-sub")),
                            &mut s.find_mouse.shake,
                        );
                        if s.find_mouse.shake {
                            row(
                                ui,
                                &t("find-mouse-distance"),
                                Some(&t("find-mouse-distance-sub")),
                                |ui| {
                                    let opts: Vec<(u32, String)> = SHAKE_DISTANCES
                                        .iter()
                                        .map(|&px| {
                                            (
                                                px,
                                                app.i18n
                                                    .t_args("find-mouse-px", &[("px", px.into())]),
                                            )
                                        })
                                        .collect();
                                    if let Some(v) = dropdown(
                                        ui,
                                        s.find_mouse.shake_distance_px,
                                        &opts,
                                        CONTROL_W,
                                    ) {
                                        s.find_mouse.shake_distance_px = v;
                                    }
                                },
                            );
                        }
                        row(ui, &t("find-mouse-ctrl"), None, |ui| {
                            let opts = [
                                (FindMouseCtrl::Off, t("find-mouse-ctrl-off")),
                                (FindMouseCtrl::Left, t("find-mouse-left-ctrl")),
                                (FindMouseCtrl::Right, t("find-mouse-right-ctrl")),
                            ];
                            if let Some(v) =
                                dropdown(ui, s.find_mouse.double_ctrl, &opts, CONTROL_W)
                            {
                                s.find_mouse.double_ctrl = v;
                            }
                        });
                        row(
                            ui,
                            &t("find-mouse-screen"),
                            Some(&t("find-mouse-screen-sub")),
                            |ui| {
                                let opts = [
                                    (FindMouseScreen::Always, t("find-mouse-always")),
                                    (FindMouseScreen::WhenHidden, t("find-mouse-when-hidden")),
                                    (FindMouseScreen::Never, t("find-mouse-never")),
                                ];
                                if let Some(v) =
                                    dropdown(ui, s.find_mouse.on_screen, &opts, CONTROL_W)
                                {
                                    s.find_mouse.on_screen = v;
                                }
                            },
                        );
                    }

                    row(ui, &t("mouse-edges"), Some(&t("mouse-edges-sub")), |ui| {
                        let opts = [
                            (MouseEdges::Off, t("mouse-edges-off")),
                            (MouseEdges::Bridge, t("mouse-edges-bridge")),
                            (MouseEdges::Wrap, t("mouse-edges-wrap")),
                        ];
                        if let Some(v) = dropdown(ui, s.mouse_edges, &opts, CONTROL_W) {
                            s.mouse_edges = v;
                        }
                    });
                    heading(ui, Section::Shortcuts, "nav-shortcuts");
                    caps(ui, &t("shortcuts-global"));
                    for a in Action::globals().filter(|a| {
                        !matches!(
                            a,
                            Action::ClockStart | Action::ClockReset | Action::ClearScreen
                        )
                    }) {
                        keys_row(ui, app, &mut s.shortcuts, a, None);
                    }
                    caps(ui, &t("shortcuts-show"));
                    // The Show panel's: global, none by default.
                    for a in [Action::ClockStart, Action::ClockReset, Action::ClearScreen] {
                        keys_row(ui, app, &mut s.shortcuts, a, Some(&t("sc-clock-sub")));
                    }
                    caps(ui, &t("shortcuts-app"));
                    for a in Action::in_app() {
                        keys_row(ui, app, &mut s.shortcuts, a, None);
                    }
                    caps(ui, &t("shortcuts-fixed"));
                    for (id, keys) in FIXED_KEYS {
                        key_row(ui, &t(id), keys);
                    }

                    heading(ui, Section::Debug, "nav-debug");
                    toggle_row(
                        ui,
                        &t("debug-show-usage"),
                        Some(&t("debug-show-usage-sub")),
                        &mut s.show_usage,
                    );
                    if !searching {
                        debug_section(ui, app, out);
                    } else if ui
                        .ctx()
                        .data(|d| d.get_temp::<u32>(Id::unique("settings_hits")))
                        .unwrap_or(0)
                        == 0
                    {
                        ui.add_space(20.0);
                        ui.label(RichText::new(t("settings-search-none")).color(theme::TEXT3));
                    }
                    if let Some(section) = reset {
                        s.reset_section(section);
                    }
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
    // A jump can land before the page has its final heights (rows size themselves over
    // a frame or two), leaving the end of the section before in view: jump again until
    // the heading is at the top, a few frames at most.
    let landed_short = |sec: Section| {
        tops.iter()
            .find(|(s, _)| *s == sec)
            .is_some_and(|(_, top)| (top - offset).abs() > 1.0 && offset < max_scroll - 1.0)
    };
    state.pinned = match state.pinned {
        Some((sec, None)) if jump.is_none() && landed_short(sec) && state.settle < 4 => {
            state.settle += 1;
            state.jump = Some(sec);
            ui.ctx().request_repaint();
            Some((sec, None))
        }
        // The frame after a jump: remember where it landed.
        Some((sec, None)) if jump.is_none() => {
            state.settle = 0;
            Some((sec, Some(offset)))
        }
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

/// Where the search text lives in egui memory, for the rows to read.
fn search_id() -> Id {
    Id::unique("settings_search")
}

/// The search typed in the section list, trimmed and in lower case; empty when not searching.
fn search(ui: &Ui) -> String {
    search_text(ui.ctx())
}

/// [`search`], from the context.
fn search_text(ctx: &egui::Context) -> String {
    ctx.data(|d| d.get_temp::<String>(search_id()))
        .map(|q| q.trim().to_lowercase())
        .unwrap_or_default()
}

/// Whether a row titled `label` (with `sub`) shows for the search; counts the ones that do.
fn matches_search(ui: &Ui, label: &str, sub: Option<&str>) -> bool {
    let q = search(ui);
    if q.is_empty() {
        return true;
    }
    let hit =
        label.to_lowercase().contains(&q) || sub.is_some_and(|s| s.to_lowercase().contains(&q));
    if hit {
        ui.ctx().data_mut(|d| {
            *d.get_temp_mut_or_default::<u32>(Id::unique("settings_hits")) += 1;
        });
    }
    hit
}

/// A small heading inside a section, left out while searching.
fn caps(ui: &mut Ui, text: &str) {
    if search(ui).is_empty() {
        caps_heading(ui, text);
    }
}

/// The search field at the top of the section list, in `r`: finds settings by their
/// title or description. The magnifier sits inside it, and × clears it.
fn search_bar(ui: &mut Ui, app: &SeraphimApp, r: Rect) {
    let mut q: String = ui
        .ctx()
        .data(|d| d.get_temp(search_id()))
        .unwrap_or_default();
    let resp = ui.put(
        r,
        crate::widgets::field(&mut q)
            .hint_text(app.i18n.t("settings-search"))
            .margin(Margin {
                left: 28,
                right: 26,
                top: 4,
                bottom: 4,
            })
            .desired_width(r.width()),
    );
    let glass = Rect::from_center_size(pos2(r.left() + 15.0, r.center().y), vec2(14.0, 14.0));
    Icon::Search.paint(ui, glass, theme::TEXT3);
    if !q.is_empty() {
        let x = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(18.0, 18.0));
        let clear = ui
            .interact(x, Id::unique("settings_search_clear"), Sense::click())
            .on_hover_text(app.i18n.t("settings-search-clear"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if clear.hovered() {
            theme::TEXT
        } else {
            theme::TEXT3
        };
        Icon::Close.paint(ui, x.shrink(3.0), color);
        if clear.clicked() || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
            q.clear();
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(search_id(), q));
}

/// The apps the window menu knows: each one's executable and the keystroke a
/// double-click sends it (or `maximize`), with a box to add one and the presets to put
/// back.
fn window_apps(ui: &mut Ui, app: &SeraphimApp, a: &mut seraphim_core::winactions::WindowActions) {
    use seraphim_core::winactions::{Preferred, preset_note};
    let t = |id: &str| app.i18n.t(id);
    if !matches_search(ui, &t("window-apps"), Some(&t("window-apps-sub"))) {
        return;
    }
    // Folded until clicked, like the changelog; unfolded while searching, which found it.
    let open_id = Id::unique("window_apps_open");
    let open = ui.ctx().data(|d| d.get_temp(open_id)).unwrap_or(false) || !search(ui).is_empty();
    ui.add_space(8.0);
    let icon = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    if Btn::new(icon, &t("window-apps"))
        .kind(Kind::Quiet)
        .show(ui)
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(open_id, !open));
    }
    ui.label(
        RichText::new(t("window-apps-sub"))
            .font(theme::small())
            .color(theme::TEXT3),
    );
    if !open {
        ui.add_space(8.0);
        return;
    }
    ui.add_space(4.0);
    let mut remove = None;
    let mut set = None;
    // A table across the page: the app, its keystroke (room for `Ctrl+Shift+F11`), the
    // known app's note in the rest, Remove at the end; every other row shaded.
    let gap = 12.0;
    let width = ui.available_width();
    let exe_w = (width * APP_COLUMN_SHARE).max(120.0);
    let keys_w = (width * KEYS_COLUMN_SHARE).max(160.0);
    let note_w = (width - exe_w - keys_w - theme::BUTTON_H - 3.0 * gap).max(0.0);
    for (k, (exe, p)) in a.apps.iter().enumerate() {
        let (row, _) = ui.allocate_exact_size(vec2(width, theme::BUTTON_H + 4.0), Sense::hover());
        if k % 2 == 1 {
            ui.painter()
                .rect_filled(row, egui::CornerRadius::ZERO, ui.visuals().faint_bg_color);
        }
        let mut cells = ui.new_child(
            UiBuilder::new()
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let ui = &mut cells;
        ui.spacing_mut().item_spacing.x = gap;
        ui.add_sized(
            vec2(exe_w, theme::BUTTON_H),
            egui::Label::new(RichText::new(exe).font(egui::FontId::monospace(12.0))).truncate(),
        );
        let buf_id = Id::unique(("window_app_keys", exe.as_str()));
        let mut text: String = ui
            .ctx()
            .data(|d| d.get_temp(buf_id))
            .unwrap_or_else(|| p.to_string());
        let bad = text.parse::<Preferred>().is_err();
        let resp = ui.add_sized(
            vec2(keys_w, theme::BUTTON_H),
            crate::widgets::field(&mut text).text_color(if bad {
                theme::DANGER
            } else {
                theme::TEXT
            }),
        );
        if resp.changed()
            && let Ok(v) = text.parse::<Preferred>()
        {
            set = Some((exe.clone(), v));
        }
        if resp.has_focus() {
            ui.ctx().data_mut(|d| d.insert_temp(buf_id, text));
        } else {
            ui.ctx().data_mut(|d| d.remove::<String>(buf_id));
        }
        ui.add_sized(
            vec2(note_w, theme::BUTTON_H),
            egui::Label::new(
                RichText::new(preset_note(exe).unwrap_or(""))
                    .font(theme::small())
                    .color(theme::TEXT3),
            )
            .truncate(),
        );
        if Btn::icon(Icon::TrashCan)
            .kind(Kind::Quiet)
            .tip(&t("window-apps-remove"))
            .show(ui)
            .clicked()
        {
            remove = Some(exe.clone());
        }
    }
    if let Some(exe) = remove {
        a.apps.remove(&exe);
    }
    if let Some((exe, v)) = set {
        a.apps.insert(exe, v);
    }
    // A new app: its executable and keystroke.
    let new_id = Id::unique("window_app_new");
    let (mut exe, mut keys): (String, String) =
        ui.ctx().data(|d| d.get_temp(new_id)).unwrap_or_default();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.add_sized(
            vec2(exe_w, theme::BUTTON_H),
            crate::widgets::field(&mut exe).hint_text("app.exe"),
        );
        ui.add_sized(
            vec2(keys_w, theme::BUTTON_H),
            crate::widgets::field(&mut keys).hint_text("F11"),
        );
        let parsed = keys.parse::<Preferred>().ok();
        let ok = !exe.trim().is_empty() && parsed.is_some();
        if Btn::new(Icon::Add, &t("window-apps-add"))
            .enabled(ok)
            .show(ui)
            .clicked()
            && let Some(p) = parsed
        {
            a.apps.insert(exe.trim().to_ascii_lowercase(), p);
            exe.clear();
            keys.clear();
        }
        if Btn::new(Icon::Reset, &t("window-apps-presets"))
            .kind(Kind::Quiet)
            .tip(&t("window-apps-presets-tip"))
            .show(ui)
            .clicked()
        {
            a.add_presets();
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(new_id, (exe, keys)));
    ui.add_space(8.0);
}

/// Maximize Apps: the app's column and the keystroke's, as shares of the page's width.
const APP_COLUMN_SHARE: f32 = 0.28;
const KEYS_COLUMN_SHARE: f32 = 0.3;

/// A colour swatch's width in a settings row.
const COLOR_W: f32 = 48.0;

/// A colour swatch that opens egui's colour picker.
fn color_button(ui: &mut Ui, c: &mut seraphim_core::settings::Rgb) {
    let mut col = theme::rgb(*c);
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = egui::vec2(COLOR_W, theme::BUTTON_H);
        if egui::color_picker::color_edit_button_srgba(
            ui,
            &mut col,
            egui::color_picker::Alpha::Opaque,
        )
        .changed()
        {
            *c = seraphim_core::settings::Rgb([col.r(), col.g(), col.b()]);
        }
    });
}

/// A settings row (`.dc .row`): label with optional grey subtitle, control on the right,
/// thin line below.
fn row(ui: &mut Ui, label: &str, sub: Option<&str>, control: impl FnOnce(&mut Ui)) {
    row_tinted(ui, label, sub, theme::TEXT3, control);
}

/// A settings row whose line under the label is in `sub_color` (yellow for a warning).
fn row_tinted(
    ui: &mut Ui,
    label: &str,
    sub: Option<&str>,
    sub_color: Color32,
    control: impl FnOnce(&mut Ui),
) {
    if !matches_search(ui, label, sub) {
        return;
    }
    // The text wraps short of the control (its width from the last frame), so a long
    // line never runs under it; the row grows for a second line.
    let width_id = egui::Id::unique(("settings_row_control_w", label));
    let control_w: f32 = ui.data(|d| d.get_temp(width_id)).unwrap_or(CONTROL_W);
    let text_w = (ui.available_width() - control_w - ROW_TEXT_GAP).max(80.0);
    let wrapped = |text: &str, font: egui::FontId, color| {
        ui.painter().layout(text.to_owned(), font, color, text_w)
    };
    let label_g = wrapped(label, theme::body(), theme::TEXT);
    let sub_g = sub.map(|s| wrapped(s, theme::small(), sub_color));
    let text_h = label_g.size().y + sub_g.as_ref().map_or(0.0, |g| 2.0 + g.size().y);
    let h = (if sub.is_some() { 48.0_f32 } else { 40.0 }).max(text_h + 16.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let top = rect.center().y - text_h / 2.0;
    let sub_top = top + label_g.size().y + 2.0;
    p.galley(pos2(rect.left(), top), label_g, theme::TEXT);
    if let Some(g) = sub_g {
        p.galley(pos2(rect.left(), sub_top), g, sub_color);
    }
    // The line under it in the middle of the gap to the next row, so the label and the
    // control sit halfway between this line and the one above.
    let gap = ui.spacing().item_spacing.y;
    p.hline(
        rect.x_range(),
        (rect.bottom() + gap / 2.0).round() - 0.5,
        Stroke::new(1.0, ROW_LINE),
    );
    let used = ui
        .scope_builder(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
            control,
        )
        .response
        .rect;
    let w = (rect.right() - used.left()).max(0.0);
    if (w - control_w).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(width_id, w));
        ui.ctx().request_repaint();
    }
}

/// Space between a row's text and its control.
const ROW_TEXT_GAP: f32 = 16.0;

fn toggle_row(ui: &mut Ui, label: &str, sub: Option<&str>, value: &mut bool) {
    row(ui, label, sub, |ui| {
        if toggle(ui, *value, true).clicked() {
            *value = !*value;
        }
    });
}

/// A tooltip with an action's keys after it ("Undo  Ctrl+Z"), as Settings has them.
pub fn tip_with_keys(app: &SeraphimApp, tip: &str, a: Action) -> String {
    let keys = app.settings.shortcuts.text(a);
    if keys.is_empty() {
        tip.to_owned()
    } else {
        format!("{tip}  {keys}")
    }
}

/// Seraphim's own keys that can't be changed: ranges, plain keys, and the mouse.
const FIXED_KEYS: &[(&str, &str)] = &[
    ("sc-select", "Ctrl+Alt+1 … 9"),
    ("sc-timer-start", "Space / Enter"),
    ("sc-timer-reset", "Ctrl+Enter"),
    ("sc-timer-adjust", "↑ ↓ → ←"),
    ("sc-deselect", "Esc"),
    ("sc-widget-esc", "Esc Esc"),
    ("sc-quit-click", "Ctrl+Shift+Click"),
    ("sc-send-unasked", "Shift+Drop"),
    ("sc-sounds", "Ctrl+1 … Ctrl+9"),
    ("sc-music", "Ctrl+0"),
    ("sc-stop-sounds", "Ctrl+Shift+0"),
];

/// The text id of an action's row.
pub fn action_label(app: &SeraphimApp, a: Action) -> String {
    let id = match a {
        Action::ToggleWidget => "sc-toggle-widget",
        Action::Identify => "sc-identify",
        Action::FindMouse => "sc-find-mouse",
        Action::Panic => "sc-panic",
        Action::BlackoutHere => "sc-blackout-here",
        Action::ClockStart => "sc-clock-start",
        Action::ClockReset => "sc-clock-reset",
        Action::ClearScreen => "sc-clear-screen",
        Action::Palette => "sc-palette",
        Action::SwitchView => "sc-view",
        Action::Previews => "sc-preview",
        Action::Interactive => "sc-interactive",
        Action::Inspector => "sc-inspector",
        Action::ShowPanel => "sc-show-panel",
        Action::BlackoutTile => "sc-blackout-tile",
        Action::Apply => "sc-apply",
        Action::Undo => "sc-undo",
        Action::Redo => "sc-redo",
        Action::Mute => "sc-mute",
        Action::WidgetMode => "sc-widget-toggle",
        Action::Quit => "sc-quit",
    };
    app.i18n.t(id)
}

/// Which action's key is being recorded, and which of its keys (its count: a new one).
fn recording_id() -> Id {
    Id::unique("shortcut_recording")
}

/// The frame (pass) the recording row was last drawn in.
fn recording_seen_id() -> Id {
    Id::unique("shortcut_recording_seen")
}

pub fn recording(ctx: &egui::Context) -> Option<(Action, usize)> {
    ctx.data(|d| d.get_temp(recording_id()))
}

/// Why the last key pressed for this action wasn't taken.
fn message_id(a: Action) -> Id {
    Id::unique(("shortcut_message", a))
}

/// An action's keys on one row: + adds one, a click on a key changes it (Esc cancels),
/// its × (on hover) takes it away, ⚠ marks one another app already has, ↺ puts the
/// defaults back. Each needs Ctrl, Alt or Win and can't be another action's.
fn keys_row(ui: &mut Ui, app: &SeraphimApp, keys: &mut Keymap, a: Action, sub: Option<&str>) {
    let t = |id: &str| app.i18n.t(id);
    let ctx = ui.ctx().clone();
    let msg_id = message_id(a);
    let message: Option<String> = ctx.data(|d| d.get_temp(msg_id));
    let rec = recording(&ctx)
        .filter(|(r, _)| *r == a)
        .map(|(_, slot)| slot);
    let label = action_label(app, a);
    let list = keys.keys(a).to_vec();
    // Another app has one of the keys: say so under the label, in yellow.
    let clashes = a.is_global() && list.iter().any(|k| app.shortcut_clashes(*k));
    let clash_text = clashes.then(|| t("shortcut-clash-tip"));
    // A refusal or a clash shows in yellow; the description otherwise.
    let (line, line_color) = match (message.as_deref(), clash_text.as_deref()) {
        (Some(m), _) => (Some(m), theme::WARNING),
        (None, Some(c)) => (Some(c), theme::WARNING),
        (None, None) => (sub, theme::TEXT3),
    };
    let refused = message.is_some();
    // Whether the row was drawn (a search can hide it).
    let mut shown = false;
    row_tinted(ui, &label, line, line_color, |ui| {
        shown = true;
        let set_message = |m: Option<String>| {
            ctx.data_mut(|d| match m {
                Some(m) => {
                    d.insert_temp(msg_id, m);
                }
                None => d.remove::<String>(msg_id),
            });
        };
        let stop = || ctx.data_mut(|d| d.remove::<(Action, usize)>(recording_id()));
        // ↺ at the right end, while the keys aren't the defaults.
        if list != a.defaults() {
            // A default another action has now: yellow, and the tip says whose it is
            // (a reset takes it from there).
            let taken = a
                .defaults()
                .into_iter()
                .find_map(|d| keys.owner(d).filter(|o| *o != a).map(|o| (d, o)));
            let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
            let color = match (taken.is_some(), resp.hovered()) {
                (true, _) => theme::WARNING,
                (false, true) => theme::TEXT,
                (false, false) => theme::TEXT3,
            };
            Icon::Reset.paint(ui, r.shrink(4.0), color);
            let tip = match taken {
                Some((k, other)) => app.i18n.t_args(
                    "shortcut-reset-taken-tip",
                    &[
                        ("keys", k.to_string().into()),
                        ("action", action_label(app, other).into()),
                    ],
                ),
                None => t("shortcut-reset-tip"),
            };
            if resp.on_hover_text(tip).clicked() {
                keys.reset([a]);
                stop();
                set_message(None);
            }
            ui.add_space(6.0);
        }
        // Right to left: a new key being recorded, then the keys from the last.
        if rec == Some(list.len()) {
            key_cap(ui, &t("shortcut-press"), true, refused, false);
        }
        let removable = list.len() > 1 || a.can_be_empty();
        for (slot, k) in list.iter().enumerate().rev() {
            let recording = rec == Some(slot);
            let text = if recording {
                t("shortcut-press")
            } else {
                k.to_string()
            };
            // Another app has it: a yellow border, and ⚠ on its left.
            let clash = !recording && a.is_global() && app.shortcut_clashes(*k);
            let cap = key_cap(
                ui,
                &text,
                recording,
                clash || (recording && refused),
                removable && !recording,
            );
            if cap.remove {
                let mut l = list.clone();
                l.remove(slot);
                keys.set(a, l);
                stop();
                set_message(None);
            } else if cap.response.on_hover_text(t("shortcut-edit-tip")).clicked() {
                ctx.data_mut(|d| {
                    if recording {
                        d.remove::<(Action, usize)>(recording_id());
                    } else {
                        d.insert_temp(recording_id(), (a, slot));
                    }
                });
                set_message(None);
            }
            if clash {
                clash_sign(ui);
            }
            ui.add_space(4.0);
        }
        // + at the left, while there's room for another key.
        if list.len() < MAX_KEYS && rec != Some(list.len()) {
            let add = Btn::icon(Icon::Add)
                .kind(Kind::Quiet)
                .tip(&t("shortcut-add-tip"))
                .show(ui);
            if add.clicked() {
                ctx.data_mut(|d| d.insert_temp(recording_id(), (a, list.len())));
                set_message(None);
            }
        }
        let Some(slot) = rec else {
            return;
        };
        // The next key with modifiers becomes that key.
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *physical_key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, physical, mods)) = pressed else {
            return;
        };
        if key == egui::Key::Escape && !mods.any() {
            stop();
            set_message(None);
            return;
        }
        // Modifiers alone: wait for the key.
        let Some(k) = to_key(key).or_else(|| physical.and_then(to_key)) else {
            // Keep listening: the input stays open, in yellow, for another try.
            if !matches!(key, egui::Key::Escape) {
                set_message(Some(t("shortcut-bad-key")));
            } else {
                stop();
            }
            return;
        };
        let new = Shortcut {
            ctrl: mods.ctrl,
            shift: mods.shift,
            alt: mods.alt,
            // egui doesn't report the Windows key; Win+… shortcuts can be set in
            // seraphim.keys.toml.
            win: false,
            key: k,
        };
        if list.get(slot) == Some(&new) {
            stop();
            set_message(None);
            return;
        }
        // A refused key keeps the input open, in yellow, until another key or Esc.
        let msg = match keys.why_not(a, new) {
            None => {
                stop();
                let mut l = list.clone();
                if slot < l.len() {
                    l[slot] = new;
                } else {
                    l.push(new);
                }
                keys.set(a, l);
                None
            }
            Some(Refusal::NoModifier) => Some(t("shortcut-needs-modifier")),
            Some(Refusal::Fixed) => Some(
                app.i18n
                    .t_args("shortcut-fixed", &[("keys", new.to_string().into())]),
            ),
            Some(Refusal::Taken(other)) => Some(app.i18n.t_args(
                "shortcut-taken-by",
                &[
                    ("keys", new.to_string().into()),
                    ("action", action_label(app, other).into()),
                ],
            )),
        };
        set_message(msg);
    });
    // Still recording on a row that's on screen: keep it (see `show`).
    if shown && recording(&ctx).is_some_and(|(r, _)| r == a) {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(recording_seen_id(), pass));
    }
}

/// Settings → Remote.
fn remote_rows(ui: &mut Ui, app: &SeraphimApp, s: &mut Settings) {
    use seraphim_core::settings::{REMOTE_PORT, RemoteStart};
    let t = |id: &str| app.i18n.t(id);
    row(
        ui,
        &t("set-remote-start"),
        Some(&t("set-remote-start-sub")),
        |ui| {
            let opts = [
                (RemoteStart::LastState, t("remote-start-last")),
                (RemoteStart::Off, t("remote-start-off")),
                (RemoteStart::On, t("remote-start-on")),
            ];
            if let Some(v) = dropdown(ui, s.remote.at_start, &opts, CONTROL_W) {
                s.remote.at_start = v;
            }
        },
    );
    row(
        ui,
        &t("set-remote-port"),
        Some(&t("set-remote-port-sub")),
        |ui| {
            // Typed, not dragged: each port on the way would restart the server.
            ui.add(
                egui::DragValue::new(&mut s.remote.port)
                    .speed(0.0)
                    .range(REMOTE_PORT)
                    .update_while_editing(false),
            );
        },
    );
}

/// A section heading's Reset: its settings back to their defaults. It asks again: the
/// first click turns it red for a few seconds, the second resets. Whether to reset now.
fn section_reset(ui: &mut Ui, app: &SeraphimApp, section: Section) -> bool {
    const ASK_SECS: f64 = 4.0;
    let id = Id::unique(("reset_section_asked", section as u8));
    let now = ui.input(|i| i.time);
    let asked = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|t| now - t < ASK_SECS);
    let clicked = Btn::icon(Icon::Reset)
        .kind(if asked { Kind::Danger } else { Kind::Quiet })
        .tip(&app.i18n.t(if asked {
            "reset-section-again-tip"
        } else {
            "reset-section-tip"
        }))
        .show(ui)
        .clicked();
    if asked {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(ASK_SECS));
    }
    if !clicked {
        return false;
    }
    if asked {
        ui.ctx().data_mut(|d| d.remove::<f64>(id));
        true
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(id, now));
        false
    }
}

/// The yellow sign left of a global shortcut another app already has (it couldn't be
/// registered), with why in its tip.
fn clash_sign(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(theme::ICON_SMALL, theme::ICON_SMALL), Sense::hover());
    Icon::WarningAlt.paint(ui, r, theme::WARNING);
}

/// egui's key → a shortcut key (letters, digits, F-keys, Enter, Space, Tab, arrows).
pub fn to_key(k: egui::Key) -> Option<seraphim_core::shortcut::Key> {
    use egui::Key as E;
    use seraphim_core::shortcut::Key as K;
    let name = k.name();
    Some(match k {
        E::Enter => K::Enter,
        E::Space => K::Space,
        E::Tab => K::Tab,
        E::ArrowLeft => K::Left,
        E::ArrowRight => K::Right,
        E::ArrowUp => K::Up,
        E::ArrowDown => K::Down,
        _ if name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase() => {
            K::Letter(char::from(name.as_bytes()[0]))
        }
        _ if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() => {
            K::Digit(name.as_bytes()[0] - b'0')
        }
        _ => {
            let n: u8 = name.strip_prefix('F')?.parse().ok()?;
            if (1..=24).contains(&n) {
                K::F(n)
            } else {
                return None;
            }
        }
    })
}

/// A key cap's response, and whether its × was clicked.
struct Cap {
    response: egui::Response,
    remove: bool,
}

/// A shortcut drawn as a key cap: an accent border while recording, a warning one when
/// another app has the keys. A removable one has room on its right for a × shown on
/// hover.
/// The keys' size in a key cap.
const KEY_FONT: f32 = 12.0;

fn key_cap(ui: &mut Ui, keys: &str, active: bool, warn: bool, removable: bool) -> Cap {
    const X_W: f32 = 14.0;
    // Yellow wins: a refused or clashing key reads as a warning even while recording.
    let edge = if warn {
        theme::WARNING
    } else if active {
        theme::accent()
    } else {
        theme::LINE
    };
    let color = if active && !warn {
        theme::accent()
    } else {
        theme::TEXT
    };
    let g = ui
        .painter()
        .layout_no_wrap(keys.to_owned(), egui::FontId::monospace(KEY_FONT), color);
    let extra = if removable { X_W } else { 0.0 };
    // As tall as the + button beside it; the keys and × in its middle.
    let (r, resp) = ui.allocate_exact_size(
        vec2(g.size().x + 16.0 + extra, theme::BUTTON_H),
        Sense::click(),
    );
    let fill = if resp.hovered() {
        Color32::from_rgb(0x38, 0x38, 0x38)
    } else {
        Color32::from_rgb(0x2e, 0x2e, 0x2e)
    };
    ui.painter().rect_filled(r, CornerRadius::ZERO, fill);
    ui.painter().rect_stroke(
        r,
        CornerRadius::ZERO,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    // Centred on its capitals, not its line (the monospace font's line has more room
    // below them than above).
    let cap = KEY_FONT * crate::widgets::CAP_HEIGHT;
    let top = r.center().y - cap / 2.0 - (crate::widgets::baseline(&g) - cap);
    ui.painter()
        .galley(pos2(r.left() + 8.0, top.round()), g, color);
    let mut remove = false;
    if removable && resp.hovered() {
        let x = Rect::from_min_max(pos2(r.right() - X_W - 4.0, r.top()), r.right_bottom());
        let over = resp.hover_pos().is_some_and(|p| x.contains(p));
        // Carbon's ×, not the font's (which sits low): square in the cap's middle.
        Icon::Close.paint(
            ui,
            Rect::from_center_size(pos2(x.center().x, r.center().y), vec2(12.0, 12.0)),
            if over { theme::TEXT } else { theme::TEXT3 },
        );
        remove = over && resp.clicked();
    }
    Cap {
        response: resp,
        remove,
    }
}

/// A fixed shortcut shown as a key cap.
fn key_row(ui: &mut Ui, label: &str, keys: &str) {
    row(ui, label, None, |ui| {
        let g = ui.painter().layout_no_wrap(
            keys.to_owned(),
            egui::FontId::monospace(KEY_FONT),
            theme::TEXT,
        );
        // As tall as the editable keys' caps, the keys in its middle.
        let (r, _) =
            ui.allocate_exact_size(vec2(g.size().x + 16.0, theme::BUTTON_H), Sense::hover());
        ui.painter()
            .rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x2e, 0x2e, 0x2e));
        ui.painter().rect_stroke(
            r,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
        let cap = KEY_FONT * crate::widgets::CAP_HEIGHT;
        let top = r.center().y - cap / 2.0 - (crate::widgets::baseline(&g) - cap);
        ui.painter()
            .galley(pos2(r.left() + 8.0, top.round()), g, theme::TEXT);
    });
}

/// A folder's path in a read-only box, whole in its tip.
fn folder_box(ui: &mut Ui, folder: &str) {
    let g = crate::widgets::truncated(
        ui,
        folder,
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
    resp.on_hover_text(folder);
}

/// Settings → Show → Video Player, and where mpv is (or how to get it). The choice
/// says what it ends up as: Auto (mpv) or Auto (Windows), mpv (not found).
fn video_player_rows(
    ui: &mut Ui,
    app: &SeraphimApp,
    choice: &mut seraphim_core::settings::VideoPlayer,
    out: &mut Vec<Command>,
) {
    use seraphim_core::settings::VideoPlayer;
    use seraphim_core::video::MpvPlace;
    let t = |id: &str| app.i18n.t(id);
    let found = app.mpv_found.as_deref();
    let (sub, color) = match (*choice, found.is_some()) {
        (VideoPlayer::Windows, _) => (t("set-video-player-windows-sub"), theme::TEXT3),
        (VideoPlayer::Mpv, false) => (t("set-video-player-missing-sub"), theme::WARNING),
        (VideoPlayer::Auto, false) => (t("set-video-player-auto-windows-sub"), theme::TEXT3),
        (_, true) => (t("set-video-player-mpv-sub"), theme::TEXT3),
    };
    row_tinted(ui, &t("set-video-player"), Some(&sub), color, |ui| {
        let opts = [
            (
                VideoPlayer::Auto,
                t(if found.is_some() {
                    "video-player-auto-mpv"
                } else {
                    "video-player-auto-windows"
                }),
            ),
            (
                VideoPlayer::Mpv,
                t(if found.is_some() {
                    "video-player-mpv"
                } else {
                    "video-player-mpv-missing"
                }),
            ),
            (VideoPlayer::Windows, t("video-player-windows")),
        ];
        let (picked, opened) = crate::widgets::dropdown_opened(ui, *choice, &opts, CONTROL_W);
        if let Some(v) = picked {
            *choice = v;
        }
        // Opened: look for mpv again (on a worker), so the choices say what's there now.
        if opened {
            out.push(Command::LookForMpv);
        }
    });
    // Where it is: the folder, with Open Folder; or how to get it.
    let exe = std::env::current_exe().ok();
    let exe_dir = exe.as_deref().and_then(std::path::Path::parent);
    match found {
        Some(path) => {
            let place = match seraphim_core::video::mpv_place(path, exe_dir) {
                MpvPlace::Beside => t("mpv-place-beside"),
                MpvPlace::Folder(name) => app
                    .i18n
                    .t_args("mpv-place-folder", &[("folder", name.into())]),
                MpvPlace::Path => t("mpv-place-path"),
            };
            let folder = path
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            row(ui, &t("set-mpv"), Some(&place), |ui| {
                if Btn::new(Icon::Folder, &t("open-folder")).show(ui).clicked() {
                    out.push(Command::Open(folder.clone()));
                }
                folder_box(ui, &folder);
            });
        }
        None => {
            row(ui, &t("set-mpv"), Some(&t("mpv-place-none")), |ui| {
                if Btn::new(Icon::Launch, &t("mpv-get"))
                    .tip(&t("mpv-get-tip"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::Open("https://mpv.io/installation/".to_owned()));
                }
                if let Some(dir) = exe_dir {
                    let dir = dir.display().to_string();
                    if Btn::new(Icon::Folder, &t("open-folder")).show(ui).clicked() {
                        out.push(Command::Open(dir));
                    }
                }
            });
        }
    }
}

/// About's folders and update settings: the folder this copy runs from (where an
/// update goes) and the one its settings are kept in, then the automatic check and which
/// releases count.
fn update_rows(
    ui: &mut Ui,
    app: &SeraphimApp,
    w: &mut seraphim_core::settings::WindowSettings,
    out: &mut Vec<Command>,
) {
    use seraphim_core::settings::UpdateChannel;
    let t = |id: &str| app.i18n.t(id);
    // Where this copy runs from: the folder an update replaces.
    if let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.display().to_string()))
    {
        row(
            ui,
            &t("set-app-folder"),
            Some(&t("set-app-folder-sub")),
            |ui| {
                if Btn::new(Icon::Folder, &t("open-folder")).show(ui).clicked() {
                    out.push(Command::Open(folder.clone()));
                }
                folder_box(ui, &folder);
            },
        );
    }
    // Where the settings and profiles are kept.
    let config = app.startup.dirs.root.display().to_string();
    row(
        ui,
        &t("set-config-folder"),
        Some(&t("set-config-folder-sub")),
        |ui| {
            if Btn::new(Icon::Folder, &t("open-folder")).show(ui).clicked() {
                out.push(Command::Open(config.clone()));
            }
            folder_box(ui, &config);
        },
    );
    toggle_row(
        ui,
        &t("set-check-updates"),
        Some(&t("set-check-updates-sub")),
        &mut w.check_updates,
    );
    row(ui, &t("set-update-channel"), None, |ui| {
        // A development build has no channel: it never checks, and can't be set to.
        let Some(now) = w.channel_for(seraphim_core::update::BuildKind::current()) else {
            ui.add_enabled_ui(false, |ui| {
                let opts = [((), t("update-channel-development"))];
                let _ = dropdown(ui, (), &opts, CONTROL_W);
            });
            return;
        };
        let opts = [
            (UpdateChannel::Stable, t("update-channel-stable")),
            (UpdateChannel::PreRelease, t("update-channel-prerelease")),
        ];
        if let Some(v) = dropdown(ui, now, &opts, CONTROL_W) {
            w.update_channel = v;
            w.update_channel_picked = true;
        }
    });
    // The version the last update replaced, kept to go back to.
    if let Some(previous) = app
        .previous_version
        .as_ref()
        .filter(|_| app.can_self_update())
    {
        let failed = match app.updater {
            crate::app::updater::Updater::Failed(id) if id.starts_with("update-rollback") => {
                Some(t(id))
            }
            _ => None,
        };
        let sub = match &app.updated_to {
            _ if failed.is_some() => failed.clone().unwrap_or_default(),
            Some(now) => app.i18n.t_args(
                "set-previous-version-updated",
                &[("tag", now.clone().into())],
            ),
            None => t("set-previous-version-sub"),
        };
        let color = if failed.is_some() {
            theme::WARNING
        } else {
            theme::TEXT3
        };
        row_tinted(ui, &t("set-previous-version"), Some(&sub), color, |ui| {
            let label = app
                .i18n
                .t_args("update-go-back", &[("version", previous.clone().into())]);
            if Btn::new(Icon::Undo, &label)
                .min_width(UPDATE_BUTTON_W)
                .enabled(!app.updater.busy())
                .tip(&t("update-go-back-tip"))
                .show(ui)
                .clicked()
            {
                out.push(Command::RollbackUpdate);
            }
        });
    }
}

fn about(
    ui: &mut Ui,
    app: &SeraphimApp,
    w: &mut seraphim_core::settings::WindowSettings,
    out: &mut Vec<Command>,
) {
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
    if link(ui, Icon::Launch, "heracl.es/seraphim", theme::accent())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.push(Command::Open("https://heracl.es/seraphim".into()));
    }
    link(ui, Icon::Information, &t("about-licences"), theme::TEXT2);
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
    ui.add_space(6.0);
    // Updates, just above Check for Updates.
    update_rows(ui, app, w, out);
    ui.add_space(8.0);
    // The Changelog, folded until clicked (unfolded when there's an update, whose notes
    // it shows first); on its line, at the right, Check for Updates, which becomes Update
    // when there's one, with the release's page beside it.
    let open_id = changelog_open_id();
    let open: bool = ui
        .ctx()
        .data(|d| d.get_temp(open_id))
        .unwrap_or(app.update.is_some());
    ui.horizontal(|ui| {
        let icon = if open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let resp = Btn::new(icon, &t("about-changelog"))
            .kind(Kind::Quiet)
            .tip(&t(if open {
                "changelog-hide"
            } else {
                "changelog-show"
            }))
            .show(ui);
        if resp.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(open_id, !open));
            // Unfolded, its line is brought up to the page's top, the changelog under it.
            if !open {
                resp.scroll_to_me(Some(Align::TOP));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(u) = &app.update
                && Btn::icon(Icon::Launch)
                    .tip(&t("update-page-tip"))
                    .show(ui)
                    .clicked()
            {
                out.push(Command::Open(u.url.clone()));
            }
            let updating = app
                .update
                .as_ref()
                .is_some_and(|u| crate::chrome::update_button(ui, app, u, UPDATE_BUTTON_W, out));
            if !updating {
                check_updates_button(ui, app, out);
            }
            if let Some(u) = &app.update {
                ui.label(
                    RichText::new(
                        app.i18n
                            .t_args("update-available", &[("tag", u.tag.clone().into())]),
                    )
                    .color(theme::accent()),
                );
            } else if app.update_status == "no published release" {
                // Nothing published (or the repository isn't public): said, so the
                // button doesn't just go back to how it was.
                ui.label(RichText::new(t("update-none-published")).color(theme::TEXT3));
            } else if app.update_status.starts_with("failed") {
                ui.label(RichText::new(t("update-failed")).color(theme::TEXT3));
            }
        });
    });
    // What the updater has to say (ready to install, refused), under the row.
    if let Some((text, color)) = app
        .update
        .as_ref()
        .and_then(|u| crate::chrome::update_said(app, u))
    {
        ui.add_space(4.0);
        ui.label(RichText::new(text).font(theme::small()).color(color));
    }
    if open {
        ui.add_space(4.0);
        Frame::new()
            .fill(theme::BG2)
            .stroke(Stroke::new(1.0, theme::LINE))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("about_changelog")
                    .max_height(CHANGELOG_H)
                    // Low on the scrolling page, egui would shrink it to what's left of
                    // the page's view (down to 64 px): it keeps its height, the page scrolls.
                    .min_scrolled_height(CHANGELOG_H)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // The update's notes first, its version and day in the accent.
                        if let Some(u) = &app.update {
                            crate::chrome::changelog_heading(
                                ui,
                                &u.tag,
                                &u.published,
                                Some(theme::accent()),
                            );
                            crate::chrome::render_changelog_text(ui, u.changelog());
                            ui.add_space(4.0);
                        }
                        crate::chrome::render_changelog(ui);
                    });
            });
    }
}

/// Check for Updates: Checking… while it runs (the button keeps its width), Up to Date
/// with a check mark when there's nothing newer.
fn check_updates_button(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    // A development build never checks: the button says so instead of doing nothing.
    let dev = app
        .settings
        .window
        .channel_for(seraphim_core::update::BuildKind::current())
        .is_none();
    let can = app.settings.window.check_updates && !dev;
    let tip = if dev {
        t("check-updates-dev-tip")
    } else if can {
        t("check-updates-tip")
    } else {
        t("check-updates-off-tip")
    };
    let checking = app.update.is_none() && app.update_status == "checking";
    let current = app.update.is_none() && app.update_status.contains("up to date");
    let (icon, label) = if checking {
        (Icon::Renew, t("update-checking"))
    } else if current {
        (Icon::Checkmark, t("update-up-to-date"))
    } else {
        (Icon::Renew, t("check-updates"))
    };
    if Btn::new(icon, &label)
        .min_width(UPDATE_BUTTON_W)
        .enabled(can && !checking)
        .tip(&tip)
        .show(ui)
        .clicked()
    {
        out.push(Command::CheckUpdates);
    }
}

/// The changelog's height, unfolded: several releases; it scrolls for the rest.
const CHANGELOG_H: f32 = 780.0;

/// Whether Settings → About's changelog is unfolded (the version in the title bar opens
/// Settings with it unfolded).
pub fn changelog_open_id() -> Id {
    Id::unique("about_changelog_open")
}

/// Check for Updates keeps this width whatever it says (Checking…, Up to Date).
const UPDATE_BUTTON_W: f32 = 170.0;

/// Read-only debug report, with a labelled Copy button above it (outside the text, which
/// would otherwise take the click for selecting) that says Copied for a moment after.
fn debug_section(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    ui.label(
        RichText::new(app.i18n.t("debug-sub"))
            .font(theme::small())
            .color(theme::TEXT3),
    );
    ui.add_space(8.0);
    let report = debug::report(app, ui.ctx());
    if copy_button(ui, app, "debug_report_copied") {
        out.push(Command::CopyText(report.clone()));
    }
    ui.add_space(4.0);
    Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x1a, 0x1a))
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // A `&str` buffer makes the TextEdit read-only but still selectable.
            let shown = TextEdit::multiline(&mut report.as_str())
                .font(egui::FontId::monospace(11.0))
                .text_color(theme::TEXT2)
                .frame(egui::Frame::NONE)
                .desired_width(f32::INFINITY)
                .desired_rows(16)
                .show(ui);
            // Right-click: Copy the selection (all of it with nothing selected), Select All.
            let selected = shown
                .cursor_range
                .filter(|r| !r.is_empty())
                .map(|r| r.slice_str(&report).to_owned());
            crate::widgets::fit_menu(egui::Popup::context_menu(&shown.response), |ui| {
                if crate::widgets::menu_row(ui, None, &app.i18n.t("copy"), Some("Ctrl+C"), true)
                    .clicked()
                {
                    out.push(Command::CopyText(
                        selected.clone().unwrap_or_else(|| report.clone()),
                    ));
                    ui.close();
                }
                if crate::widgets::menu_row(
                    ui,
                    None,
                    &app.i18n.t("select-all"),
                    Some("Ctrl+A"),
                    true,
                )
                .clicked()
                {
                    let mut state = shown.state.clone();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(report.chars().count()),
                        )));
                    state.store(ui.ctx(), shown.response.id);
                    ui.close();
                }
            });
        });
}

/// How long a Copy button says Copied after a click, seconds.
const COPIED_SECS: f64 = 1.5;

/// A right-aligned Copy button that shows a check mark and "Copied" for
/// [`COPIED_SECS`] after a click; `id` keeps each button's moment apart. Returns whether
/// it was clicked.
fn copy_button(ui: &mut Ui, app: &SeraphimApp, id: &str) -> bool {
    let key = egui::Id::unique(id);
    let now = ui.input(|i| i.time);
    let since: Option<f64> = ui.ctx().data(|d| d.get_temp(key));
    let copied = since.is_some_and(|t| now - t < COPIED_SECS);
    let label = if copied {
        app.i18n.t("copied")
    } else {
        app.i18n.t("copy")
    };
    let icon = if copied { Icon::Checkmark } else { Icon::Copy };
    let clicked = ui
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            Btn::new(icon, &label)
                .tip(&app.i18n.t("debug-copy-tip"))
                .show(ui)
                .clicked()
        })
        .inner;
    if clicked {
        ui.ctx().data_mut(|d| d.insert_temp(key, now));
    }
    if copied {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_SECS));
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::FIXED_KEYS;

    #[test]
    fn every_fixed_shortcut_has_a_name_and_its_own_keys() {
        let ftl = include_str!("../../../../assets/i18n/en/seraphim.ftl");
        let mut seen = std::collections::HashSet::new();
        for (id, keys) in FIXED_KEYS {
            assert!(
                ftl.lines().any(|l| l.starts_with(&format!("{id} = "))),
                "{id} has no string"
            );
            assert!(seen.insert(*keys), "{keys} is taken twice");
        }
    }
}
