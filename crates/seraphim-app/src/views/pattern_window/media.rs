//! The Media section: a picture, video, camera or link, how it fits, where it sits and
//! how it's turned, and the recent list.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, caps_heading, chosen_outline};
use egui::{Align, Layout, Rect, RichText, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::settings::ImageFit;
use seraphim_core::show::{Screen, Section};

use super::header::stage_switch;
use super::{WIDTH, edit, fit_image, frame, mark_of, placeholder, screen_image};

/// The gap between the recent pictures under the current one.
pub(super) const RECENT_GAP: f32 = 8.0;

/// How many recent pictures show under the current one, side by side.
pub(super) const RECENT_SHOWN: usize = seraphim_core::settings::RECENT_IMAGES - 1;

/// A video's icon on the current media, which has no preview: big enough to read as its
/// picture.
pub(super) const VIDEO_ICON: f32 = 28.0;

/// How dark the disc behind a video's icon is, over its preview.
pub(super) const VIDEO_ICON_BACK_ALPHA: u8 = 140;

/// A video's name under the Media heading, in characters before it's shortened (the
/// section's width in small type).
pub(super) const VIDEO_NAME_CHARS: usize = 32;

/// The chosen picture or video, large (click to show it on the screen) with its name
/// under it; the four chosen before it in a row below (click one to use it), empty places
/// shown as such; Choose…, Show in Folder, and Play, Loop and Mute (for videos); the fit.
pub(super) fn media_section(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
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
        let w = crate::views::audio::VOLUME_W;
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
pub(super) fn camera_and_link(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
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
pub(super) fn mute_button(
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
        crate::views::audio::equalizer(ui.painter(), r.center(), theme::accent(), true, time);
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
pub(super) fn file_name(name: &str) -> String {
    std::path::Path::new(name)
        .file_name()
        .map_or_else(|| name.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// The camera size button's width: room for `3840 × 2160` and its ▾.
pub(super) const CAMERA_SIZE_W: f32 = 118.0;

/// The rotation field's width: room for `359°`.
pub(super) const ROTATION_W: f32 = 48.0;

/// An angle typed in the rotation field (`45`, `45°`, `-90`) as degrees clockwise, 0–359.
pub(super) fn parse_degrees(typed: &str) -> Option<u32> {
    let v: i64 = typed.trim().trim_end_matches('°').trim().parse().ok()?;
    u32::try_from(v.rem_euclid(360)).ok()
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
