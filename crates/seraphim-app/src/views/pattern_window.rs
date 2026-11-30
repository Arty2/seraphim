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
/// Room for the scroll bar beside the content, so it never covers or clips it.
const SCROLL_GUTTER: f32 = 12.0;
/// The gap between the recent pictures under the current one.
const RECENT_GAP: f32 = 8.0;
/// How many recent pictures show under the current one, side by side.
const RECENT_SHOWN: usize = seraphim_core::settings::RECENT_IMAGES - 1;
/// A video's icon on the current media, which has no preview: big enough to read as its
/// picture.
const VIDEO_ICON: f32 = 28.0;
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
    let Some((m, title)) = target(app) else {
        out.push(Command::OpenPatternWindow(None));
        return;
    };
    egui::Panel::right("patterns_dock")
        .exact_size(WIDTH + 2.0 * PAD + SCROLL_GUTTER)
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
        .with_inner_size([WIDTH + 2.0 * PAD + SCROLL_GUTTER, 640.0])
        .with_min_inner_size([WIDTH + 2.0 * PAD + SCROLL_GUTTER, 240.0])
        .with_resizable(true)
        // Only close: the pane's own header has Dock (and Pin).
        .with_minimize_button(false)
        .with_maximize_button(false);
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
                (Icon::PopIn, app.i18n.t("pattern-dock-tip"))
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
            // The pin keeps this monitor while another is selected.
            let tip = if pinned {
                app.i18n.t("pattern-unpin-tip")
            } else {
                app.i18n.t("pattern-pin-tip")
            };
            let icon = if pinned { Icon::PinFilled } else { Icon::Pin };
            if Btn::icon(icon)
                .kind(Kind::Quiet)
                .on(pinned)
                .tip(&tip)
                .show(ui)
                .clicked()
            {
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
    // Room under the last row, so scrolled to the end it isn't cut by the pane's edge
    // (or the selected tile's outline, drawn outside it).
    ui.add_space(2.0 * PAD);
}

fn edit(out: &mut Vec<Command>, m: &Monitor, e: ScreenEdit) {
    out.push(Command::Screen(m.gdi_name.clone(), e));
}

/// The Timer: OFF, the typed length or time (`15` minutes, `1830` or `18:30` a time to
/// count to) and Set; Reset, Timer / Clock (showing which is on) and Start / Pause; then
/// what happens at the warning and at zero (Black, Warning, End Sound); the message.
fn clock_section(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-clock"));
    let clock = s.clock.as_ref();
    let mode = clock.map(|c| c.mode);
    let countdown = mode.filter(|m| *m != ClockMode::Clock);
    let gap = ui.spacing().item_spacing.x;
    let third = (WIDTH - 2.0 * gap) / 3.0;

    // The last countdown here, for Timer after Clock.
    let last_key = egui::Id::unique(("last countdown", m.gdi_name.as_str()));
    if let Some(c) = countdown {
        ui.data_mut(|d| d.insert_temp(last_key, c));
    }
    let last: ClockMode = ui
        .data(|d| d.get_temp(last_key))
        .unwrap_or(ClockMode::Minutes { secs: 15 * 60 });

    // OFF · typed length or time · Set (Enter sets it too).
    let key = egui::Id::unique(("typed countdown", m.gdi_name.as_str()));
    let mut typed: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let parsed = seraphim_core::show::parse_typed(&typed);
    ui.horizontal(|ui| {
        let off_w = 52.0;
        let set_w = 64.0;
        if Btn::text(&t("pw-off"))
            .on(clock.is_none())
            .min_width(off_w)
            .show(ui)
            .clicked()
            && clock.is_some()
        {
            edit(out, m, ScreenEdit::Clock(None));
        }
        let hint = countdown.map_or_else(|| t("pw-typed-hint"), typed_label);
        let resp = ui.add(
            crate::widgets::field(&mut typed)
                .hint_text(hint)
                .char_limit(TYPED_CHARS)
                .desired_width(WIDTH - off_w - set_w - 2.0 * gap),
        );
        let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let set = Btn::text(&t("pw-set"))
            .min_width(set_w)
            .enabled(parsed.is_some())
            .tip(&t("pw-set-tip"))
            .show(ui)
            .clicked();
        if (set || entered)
            && let Some(mode) = parsed
        {
            edit(out, m, ScreenEdit::Clock(Some(mode)));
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
        if Btn::new(Icon::Reset, &t("pw-reset"))
            .min_width(third)
            .enabled(countdown.is_some())
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::Reset);
        }
        let is_clock = mode == Some(ClockMode::Clock);
        let (icon, label, tip) = if is_clock {
            (Icon::Time, t("pw-mode-clock"), t("pw-mode-clock-tip"))
        } else {
            (Icon::Timer, t("pw-mode-timer"), t("pw-mode-timer-tip"))
        };
        if Btn::new(icon, &label)
            .on(clock.is_some())
            .min_width(third)
            .tip(&tip)
            .show(ui)
            .clicked()
        {
            // Off, or the clock: the last countdown here comes on; a countdown: the clock.
            let next = if is_clock || clock.is_none() {
                last
            } else {
                ClockMode::Clock
            };
            edit(out, m, ScreenEdit::Clock(Some(next)));
        }
        let running = clock.is_some_and(seraphim_core::show::Clock::running);
        let (icon, label) = if running {
            (Icon::Pause, t("pw-pause"))
        } else {
            (Icon::Play, t("pw-start"))
        };
        if Btn::new(icon, &label)
            .min_width(third)
            .enabled(countdown.is_some())
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::StartPause);
        }
    });

    // At the warning and at zero: one setting each for every countdown, off by default.
    let snd = &app.settings.sounds;
    ui.horizontal(|ui| {
        let toggles = [
            (
                snd.fade_at_zero,
                "pw-black",
                "pw-fade-on-tip",
                "pw-fade-off-tip",
            ),
            (
                snd.chime_at_warning,
                "pw-warning",
                "pw-chime-on-tip",
                "pw-chime-off-tip",
            ),
            (
                snd.bells_at_zero,
                "pw-end-sound",
                "pw-bells-on-tip",
                "pw-bells-off-tip",
            ),
        ];
        for (k, (on, label, on_tip, off_tip)) in toggles.into_iter().enumerate() {
            if Btn::text(&t(label))
                .on(on)
                .min_width(third)
                .tip(&t(if on { on_tip } else { off_tip }))
                .show(ui)
                .clicked()
            {
                out.push(match k {
                    0 => Command::SetFadeAtZero(!on),
                    1 => Command::SetChimeAtWarning(!on),
                    _ => Command::SetBellsAtZero(!on),
                });
            }
        }
    });
    if let Some(c) = clock {
        ui.add_space(4.0);
        message_row(ui, app, m, &c.message, out);
    }
    ui.add_space(6.0);
}

/// A countdown as it's typed: `15` (minutes) or `18:30` (the time it counts to).
fn typed_label(mode: ClockMode) -> String {
    match mode {
        ClockMode::Minutes { secs } => (secs / 60).to_string(),
        ClockMode::Until { minute_of_day } => {
            format!("{:02}:{:02}", minute_of_day / 60, minute_of_day % 60)
        }
        ClockMode::Clock => String::new(),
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
    let image = app.pattern_image.as_ref();
    let video = app.pattern_video.as_deref();
    let chosen = image.is_some() || video.is_some();
    let on = s.media.is_some();

    // The current one, as wide as the section.
    let (big, resp) = ui.allocate_exact_size(vec2(WIDTH, WIDTH * 9.0 / 16.0), egui::Sense::click());
    ui.painter()
        .rect_filled(big, egui::CornerRadius::ZERO, theme::BG);
    match image {
        Some(i) => {
            let tp = &app.settings.test_pattern;
            let scale = tp.scale_pct as f32 / 100.0;
            screen_image(ui, big, (m.rect.w, m.rect.h), &i.texture, tp.fit, scale);
        }
        None if video.is_some() => {
            let icon = Rect::from_center_size(big.center(), vec2(VIDEO_ICON, VIDEO_ICON));
            let glyph = if app.video_paused {
                Icon::Play
            } else {
                Icon::Video
            };
            glyph.paint(ui, icon, theme::TEXT2);
        }
        None => placeholder(ui, big),
    }
    frame(ui, big, on, resp.hovered() && chosen);
    if chosen {
        let resp = resp
            .on_hover_text(t(if on {
                "pw-media-hide-tip"
            } else {
                "pw-media-show-tip"
            }))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            edit(out, m, ScreenEdit::Media(!on));
        }
    }
    // Its name, and a picture's size.
    let name_line = match (image, video) {
        (Some(i), _) => format!(
            "{} · {} × {}",
            seraphim_core::show::short_name(&file_name(&i.name), VIDEO_NAME_CHARS),
            i.width,
            i.height
        ),
        (None, Some(v)) => seraphim_core::show::short_name(&file_name(v), VIDEO_NAME_CHARS),
        (None, None) => t("pw-media-none"),
    };
    ui.horizontal(|ui| {
        if Btn::text(&t("pw-off")).on(!on).show(ui).clicked() && on {
            edit(out, m, ScreenEdit::Media(false));
        }
        ui.label(
            RichText::new(name_line)
                .font(theme::small())
                .color(theme::TEXT2),
        );
    });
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
            if resp
                .on_hover_text(file_name(name))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                out.push(Command::UseRecentImage(name.clone()));
            }
        }
    });
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        if Btn::new(Icon::FolderAdd, &t("pattern-choose"))
            .show(ui)
            .clicked()
        {
            out.push(Command::ChoosePatternImage);
        }
        if Btn::icon(Icon::Folder)
            .tip(&t("pattern-reveal"))
            .enabled(chosen)
            .show(ui)
            .clicked()
        {
            out.push(Command::RevealMedia);
        }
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
        if Btn::icon(Icon::StopFilled)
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
        if Btn::icon(Icon::VolumeMute)
            .tip(&t("pw-mute-tip"))
            .on(is_video && tp.video_muted)
            .enabled(is_video)
            .show(ui)
            .clicked()
        {
            out.push(Command::SetVideoMuted(!tp.video_muted));
        }
        // The video's own volume, 0–200 % (above 100 boosts a quiet one); a change fades
        // over the Fade Time. As tall as the buttons.
        let mut vol = tp.video_volume_pct;
        let r = ui
            .add_enabled(
                is_video,
                egui::DragValue::new(&mut vol)
                    .range(seraphim_core::settings::VIDEO_VOLUME)
                    .speed(1.0)
                    .suffix(" %"),
            )
            .on_hover_text(t("pw-video-volume-tip"));
        if r.changed() {
            out.push(Command::SetVideoVolume(vol));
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
        // The picture's size on top of its fit, in percent: as tall as the buttons.
        let mut pct = app.settings.test_pattern.scale_pct;
        let r = ui
            .add_sized(
                vec2(ui.available_width().min(84.0), theme::BUTTON_H),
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
    ui.add_space(6.0);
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
    fit: ImageFit,
    scale: f32,
) {
    let (sw, sh) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let k = (r.width() / sw).min(r.height() / sh);
    let screen = Rect::from_center_size(r.center(), vec2(sw * k, sh * k));
    ui.painter()
        .rect_filled(screen, egui::CornerRadius::ZERO, egui::Color32::BLACK);
    let [w, h] = tex.size();
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let (x, y) = (screen.width() / w, screen.height() / h);
    let drawn = match fit {
        ImageFit::Stretch => screen.size(),
        ImageFit::Cover => vec2(w, h) * x.max(y),
        ImageFit::Fit | ImageFit::Tile => vec2(w, h) * x.min(y),
    } * scale;
    ui.painter().with_clip_rect(screen).image(
        tex.id(),
        Rect::from_center_size(screen.center(), drawn),
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// An empty place: the crossed "nothing" square's look.
fn placeholder(ui: &Ui, r: Rect) {
    super::patterns::paint_preview(ui, r, None, None);
}

/// A picture's outline: accent while it's on the screen, lighter while hovered.
fn frame(ui: &Ui, r: Rect, on: bool, hovered: bool) {
    let (width, color) = if on {
        (2.0, theme::ACCENT)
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
    let (sw, sh) = (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32);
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
            let label = aspect_label(w, h);
            let on = s.mask == Some(mask);
            let useful = mask.has_effect(sw, sh);
            let tip = if useful {
                String::new()
            } else {
                t("pw-mask-same-tip")
            };
            if Btn::text(&label)
                .on(on)
                .enabled(useful || on)
                .tip(&tip)
                .show(ui)
                .clicked()
            {
                edit(out, m, ScreenEdit::Mask((!on).then_some(mask)));
            }
        }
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
                .desired_width(72.0)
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
    });
    ui.add_space(6.0);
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
    let image = app.pattern_image.as_ref().map(|i| &i.texture);
    let patterns: Vec<Pattern> = Pattern::ALL
        .iter()
        .copied()
        .filter(|p| *p != Pattern::Image)
        .collect();
    // None first: takes the pattern away.
    let choices: Vec<Option<Pattern>> = std::iter::once(None)
        .chain(patterns.iter().copied().map(Some))
        .collect();
    egui::Grid::new("pattern_window_grid")
        .num_columns(4)
        .spacing(vec2(8.0, 8.0))
        .show(ui, |ui| {
            for (i, p) in choices.iter().enumerate() {
                let on = s.pattern == *p;
                let label = p.map_or_else(|| t("pattern-none"), |p| t(p.text_id()));
                if super::patterns::tile(ui, *p, &label, on, image).clicked() {
                    out.push(Command::ShowPattern {
                        gdi_name: m.gdi_name.clone(),
                        pattern: match p {
                            Some(p) if !on => Some(*p),
                            _ => None,
                        },
                    });
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
}
