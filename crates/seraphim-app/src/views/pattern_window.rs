//! The pattern window: what a screen shows, in four sections (Clock / Timer, Media,
//! Masks, Patterns). Floating, it's a window of its own beside Seraphim's (default);
//! docked, a pane right of the canvas, beside the Inspector. Its title names the monitor
//! it works on, which follows the selected monitor unless pinned. It closes with × or
//! Esc, and stays open while you work elsewhere.

use egui::{Align, Layout, Rect, RichText, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::patterns::Pattern;
use seraphim_core::settings::ImageFit;
use seraphim_core::show::{ClockMode, MASK_PRESETS, Mask, Screen};

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, caps_heading};

/// The content's width: four pattern tiles across.
const WIDTH: f32 = 4.0 * 76.0;
/// Padding around it.
const PAD: f32 = 14.0;
/// A video's icon on its media tile, which has no preview: big enough to read as the
/// tile's picture, with a plate of [`VIDEO_PLATE`] around it so it stands off the tile.
const VIDEO_ICON: f32 = 28.0;
const VIDEO_PLATE: f32 = 6.0;
/// A video's name under the Media heading, in characters before it's shortened (the
/// section's width in small type).
const VIDEO_NAME_CHARS: usize = 32;
/// The typed countdown's longest entry: four digits and a colon (`18:30`).
const TYPED_CHARS: usize = seraphim_core::show::TYPED_DIGITS + 1;

/// The monitor it works on, and its title ("Patterns · 2 · Left Dell").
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
    let Some((m, title)) = target(app) else {
        out.push(Command::OpenPatternWindow(None));
        return;
    };
    egui::Panel::right("patterns_dock")
        .exact_size(WIDTH + 2.0 * PAD)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(theme::BG2)
                .inner_margin(egui::Margin::same(PAD as i8)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("patterns_dock_scroll")
                .auto_shrink(false)
                .show(ui, |ui| body(ui, app, &m, Some(&title), out));
        });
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
        .with_inner_size([WIDTH + 2.0 * PAD, 640.0])
        .with_min_inner_size([WIDTH + 2.0 * PAD, 240.0])
        .with_resizable(true);
    ui.ctx().show_viewport_immediate(
        egui::ViewportId::from_hash_of("patterns"),
        builder,
        |ui, class| {
            let embedded = class == egui::ViewportClass::EmbeddedWindow;
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(theme::BG2)
                        .inner_margin(egui::Margin::same(PAD as i8)),
                )
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("patterns_float_scroll")
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            body(ui, app, &m, embedded.then_some(title.as_str()), out)
                        });
                });
            if ui.input(|i| i.viewport().close_requested()) {
                out.push(Command::OpenPatternWindow(None));
            }
            escape_closes(ui, out);
        },
    );
}

fn escape_closes(ui: &Ui, out: &mut Vec<Command>) {
    let esc =
        ui.input(|i| i.key_pressed(egui::Key::Escape)) && !ui.ctx().egui_wants_keyboard_input();
    if esc {
        out.push(Command::OpenPatternWindow(None));
    }
}

/// The header (title when Seraphim draws it, pin, dock, close) and the four sections.
fn body(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, title: Option<&str>, out: &mut Vec<Command>) {
    ui.set_width(WIDTH);
    let pinned = app
        .pattern_window
        .as_ref()
        .is_some_and(|w| w.pinned_to.is_some());
    let docked = app.settings.ui.patterns_docked;
    ui.horizontal(|ui| {
        if let Some(t) = title {
            ui.label(
                RichText::new(t)
                    .font(egui::FontId::new(13.5, theme::semibold()))
                    .color(theme::TEXT),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if title.is_some()
                && Btn::icon(Icon::Close)
                    .kind(Kind::Quiet)
                    .tip(&app.i18n.t("close"))
                    .show(ui)
                    .clicked()
            {
                out.push(Command::OpenPatternWindow(None));
            }
            // Dock beside the Inspector, or float in a window of its own.
            let (icon, tip) = if docked {
                (Icon::Popup, app.i18n.t("pattern-float-tip"))
            } else {
                (Icon::RightPanelOpen, app.i18n.t("pattern-dock-tip"))
            };
            if Btn::icon(icon).on(docked).tip(&tip).show(ui).clicked() {
                out.push(Command::DockPatternWindow(!docked));
            }
            // The pin keeps this monitor while another is selected.
            let tip = if pinned {
                app.i18n.t("pattern-unpin-tip")
            } else {
                app.i18n.t("pattern-pin-tip")
            };
            let icon = if pinned { Icon::PinFilled } else { Icon::Pin };
            if Btn::icon(icon).on(pinned).tip(&tip).show(ui).clicked() {
                out.push(Command::PinPatternWindow(!pinned));
            }
        });
    });
    ui.add_space(4.0);
    let screen = app.show.screen(&m.key.id());
    clock_section(ui, app, m, &screen, out);
    media_section(ui, app, m, &screen, out);
    mask_section(ui, app, m, &screen, out);
    pattern_section(ui, app, m, &screen, out);
}

fn edit(out: &mut Vec<Command>, m: &Monitor, e: ScreenEdit) {
    out.push(Command::Screen(m.gdi_name.clone(), e));
}

/// Off · Clock · Countdown · Until, its length or time, Start / Pause, Reset, message.
fn clock_section(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-clock"));
    let mode = s.clock.as_ref().map(|c| c.mode);
    ui.horizontal_wrapped(|ui| {
        let options: [(Option<ClockMode>, &str); 4] = [
            (None, "pw-off"),
            (Some(ClockMode::Clock), "pw-clock-time"),
            (Some(ClockMode::Minutes { secs: 15 * 60 }), "pw-countdown"),
            (
                Some(ClockMode::Until {
                    minute_of_day: 24 * 60,
                }),
                "pw-until",
            ),
        ];
        for (choice, id) in options {
            // The same kind (a countdown of any length is "Countdown").
            let on = match (mode, choice) {
                (Some(a), Some(b)) => std::mem::discriminant(&a) == std::mem::discriminant(&b),
                (None, None) => true,
                _ => false,
            };
            if Btn::text(&t(id)).on(on).show(ui).clicked() && !on {
                edit(out, m, ScreenEdit::Clock(choice));
            }
        }
    });
    // Or type it: `15` (minutes) or `1830` (until 18:30), then Enter to start.
    let key = egui::Id::unique(("typed countdown", m.gdi_name.as_str()));
    let mut typed: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let resp = ui.add(
        egui::TextEdit::singleline(&mut typed)
            .hint_text(t("pw-typed-hint"))
            .char_limit(TYPED_CHARS)
            .desired_width(WIDTH),
    );
    if resp.lost_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter))
        && let Some(mode) = seraphim_core::show::parse_typed(&typed)
    {
        edit(out, m, ScreenEdit::Go(mode));
        typed.clear();
    }
    let bad = !typed.is_empty() && seraphim_core::show::parse_typed(&typed).is_none();
    if bad {
        ui.label(
            RichText::new(t("pw-typed-bad"))
                .font(theme::small())
                .color(theme::TEXT3),
        );
    }
    ui.data_mut(|d| d.insert_temp(key, typed));
    let Some(clock) = &s.clock else {
        return;
    };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        match clock.mode {
            ClockMode::Clock => {}
            ClockMode::Minutes { secs } => {
                let mut minutes = (secs / 60) as u32;
                ui.label(RichText::new(t("pw-minutes")).color(theme::TEXT2));
                if ui
                    .add(egui::DragValue::new(&mut minutes).range(1..=999))
                    .changed()
                {
                    edit(
                        out,
                        m,
                        ScreenEdit::Clock(Some(ClockMode::Minutes {
                            secs: i64::from(minutes) * 60,
                        })),
                    );
                }
            }
            ClockMode::Until { minute_of_day } => {
                let (mut h, mut min) = (minute_of_day / 60, minute_of_day % 60);
                ui.label(RichText::new(t("pw-at")).color(theme::TEXT2));
                let a = ui.add(egui::DragValue::new(&mut h).range(0..=24));
                ui.label(":");
                let b = ui.add(egui::DragValue::new(&mut min).range(0..=59));
                if a.changed() || b.changed() {
                    let minute_of_day = (h * 60 + min).min(24 * 60);
                    edit(
                        out,
                        m,
                        ScreenEdit::Clock(Some(ClockMode::Until { minute_of_day })),
                    );
                }
            }
        }
        if clock.mode != ClockMode::Clock {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Btn::icon(Icon::Reset)
                    .tip(&t("pw-reset"))
                    .show(ui)
                    .clicked()
                {
                    edit(out, m, ScreenEdit::Reset);
                }
                let (icon, tip) = if clock.running() {
                    (Icon::Pause, t("pw-pause"))
                } else {
                    (Icon::Play, t("pw-start"))
                };
                if Btn::icon(icon).tip(&tip).show(ui).clicked() {
                    edit(out, m, ScreenEdit::StartPause);
                }
            });
        }
    });
    ui.add_space(4.0);
    let mut message = clock.message.clone();
    let resp = ui.add(
        egui::TextEdit::singleline(&mut message)
            .hint_text(t("pw-message-hint"))
            .desired_width(WIDTH),
    );
    if resp.changed() {
        edit(out, m, ScreenEdit::Message(message));
    }
    ui.add_space(6.0);
}

/// The chosen picture: its preview (click to show it on the screen), name, Choose…,
/// Folder, Loop and Mute (for videos), and the fit.
fn media_section(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-media"));
    let image = app.pattern_image.as_ref();
    let video = app.pattern_video.as_deref();
    let on = s.media.is_some();
    ui.horizontal(|ui| {
        let label = image
            .map(|i| i.name.as_str())
            .or(video)
            .map_or_else(String::new, |n| seraphim_core::show::short_name(n, 14));
        let resp = super::patterns::tile(
            ui,
            Some(Pattern::Image),
            &label,
            on,
            image.map(|i| &i.texture),
        );
        if video.is_some() {
            // A video has no preview here: its icon, with Play / Pause over it.
            let r = resp.rect;
            let icon = Rect::from_center_size(r.center(), vec2(VIDEO_ICON, VIDEO_ICON));
            ui.painter().rect_filled(
                icon.expand(VIDEO_PLATE),
                f32::from(theme::BUTTON_RADIUS),
                theme::BG,
            );
            let glyph = if app.video_paused {
                Icon::Play
            } else {
                Icon::Video
            };
            glyph.paint(ui, icon, theme::TEXT2);
        }
        if resp.clicked() && (image.is_some() || video.is_some()) {
            edit(out, m, ScreenEdit::Media(!on));
        }
        ui.vertical(|ui| {
            if let Some(name) = video {
                ui.label(
                    RichText::new(seraphim_core::show::short_name(name, VIDEO_NAME_CHARS))
                        .font(theme::small())
                        .color(theme::TEXT2),
                );
            }
            if let Some(i) = image {
                ui.label(
                    RichText::new(format!(
                        "{} · {} × {}",
                        seraphim_core::show::short_name(&i.name, 26),
                        i.width,
                        i.height
                    ))
                    .font(theme::small())
                    .color(theme::TEXT2),
                );
            }
            ui.horizontal(|ui| {
                if Btn::new(Icon::FolderAdd, &t("pattern-choose"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::ChoosePatternImage);
                }
                if Btn::icon(Icon::FolderMoveTo)
                    .tip(&t("pattern-folder"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::OpenImagesFolder);
                }
                // Play / Pause, Loop and Mute are for videos; pictures have none.
                let tp = &app.settings.test_pattern;
                let is_video = video.is_some();
                let (icon, tip) = if app.video_paused {
                    (Icon::Play, "pw-play-tip")
                } else {
                    (Icon::Pause, "pw-pause-tip")
                };
                if Btn::icon(icon)
                    .tip(&t(tip))
                    .enabled(is_video)
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::ToggleVideoPause);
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
                if Btn::icon(Icon::VolumeMute)
                    .tip(&t("pw-mute-tip"))
                    .on(is_video && tp.video_muted)
                    .enabled(is_video)
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::SetVideoMuted(!tp.video_muted));
                }
            });
            ui.horizontal(|ui| {
                let fit = app.settings.test_pattern.fit;
                for (f, icon, id) in [
                    (ImageFit::Tile, Icon::Grid, "fit-tile"),
                    (ImageFit::Stretch, Icon::Maximize, "fit-stretch"),
                    (ImageFit::Fit, Icon::FitToScreen, "fit-fit"),
                    (ImageFit::Cover, Icon::FitToHeight, "fit-cover"),
                ] {
                    if Btn::icon(icon).on(fit == f).tip(&t(id)).show(ui).clicked() && fit != f {
                        out.push(Command::SetImageFit(f));
                    }
                }
                // The picture's size on top of its fit: numbers only, in percent.
                let mut pct = app.settings.test_pattern.scale_pct;
                let r = ui
                    .add(
                        egui::DragValue::new(&mut pct)
                            .range(seraphim_core::settings::IMAGE_SCALE)
                            .speed(1.0)
                            .suffix(" %"),
                    )
                    .on_hover_text(t("pw-scale-tip"));
                if r.changed() {
                    out.push(Command::SetImageScale(pct));
                }
            });
        });
    });
    // The pictures chosen before (the newest is the one above): click to use one.
    let recent: Vec<String> = app
        .settings
        .test_pattern
        .recent()
        .into_iter()
        .skip(1)
        .map(str::to_owned)
        .collect();
    if !recent.is_empty() {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for name in recent {
                let (r, resp) = ui.allocate_exact_size(vec2(68.0, 40.0), egui::Sense::click());
                match app.recent_thumb(&name) {
                    Some(tex) => {
                        ui.painter().image(
                            tex.id(),
                            r,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    None => {
                        ui.painter()
                            .rect_filled(r, egui::CornerRadius::ZERO, theme::BG);
                        if seraphim_core::video::is_video(&name) {
                            Icon::Video.paint(
                                ui,
                                Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON)),
                                theme::TEXT3,
                            );
                        }
                    }
                }
                let border = if resp.hovered() {
                    theme::TEXT2
                } else {
                    theme::LINE2
                };
                ui.painter().rect_stroke(
                    r,
                    egui::CornerRadius::ZERO,
                    egui::Stroke::new(1.0, border),
                    egui::StrokeKind::Outside,
                );
                if resp
                    .on_hover_text(&name)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    out.push(Command::UseRecentImage(name));
                }
            }
        });
    }
    ui.add_space(6.0);
}

/// Off and the mask presets; a mask stays on with the clock, media or a pattern.
fn mask_section(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-masks"));
    ui.horizontal_wrapped(|ui| {
        if Btn::text(&t("pw-off"))
            .on(s.mask.is_none())
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::Mask(None));
        }
        for (w, h) in MASK_PRESETS {
            let mask = Mask::Aspect { w, h };
            let label = if (w, h) == (239, 100) {
                "2.39:1".to_owned()
            } else {
                format!("{w}:{h}")
            };
            let on = s.mask == Some(mask);
            if Btn::text(&label).on(on).show(ui).clicked() {
                edit(out, m, ScreenEdit::Mask((!on).then_some(mask)));
            }
        }
    });
    ui.add_space(6.0);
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
    let image = app.pattern_image.as_ref().map(|i| &i.texture);
    let patterns: Vec<Pattern> = Pattern::ALL
        .iter()
        .copied()
        .filter(|p| *p != Pattern::Image)
        .collect();
    egui::Grid::new("pattern_window_grid")
        .num_columns(4)
        .spacing(vec2(8.0, 8.0))
        .show(ui, |ui| {
            for (i, p) in patterns.iter().enumerate() {
                let on = s.pattern == Some(*p);
                if super::patterns::tile(ui, Some(*p), &t(p.text_id()), on, image).clicked() {
                    out.push(Command::ShowPattern {
                        gdi_name: m.gdi_name.clone(),
                        pattern: (!on).then_some(*p),
                    });
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
}
