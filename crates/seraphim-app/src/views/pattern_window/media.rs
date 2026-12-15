//! The Media section: a picture, video, camera or link, how it fits, where it sits and
//! how it's turned, and the recent list.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, chosen_outline};
use egui::{Align, Layout, Rect, RichText, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::settings::ImageFit;
use seraphim_core::show::{Screen, Section};

use super::header::section_head;
use super::{WIDTH, edit, fit_image, frame, mark_of, media_ground, placeholder, screen_image};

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
    section_head(ui, app, m, s, Section::Media, &t("pw-media"), out);
    let image = app.pattern_image.as_ref();
    let video = app.pattern_video.as_deref();
    let chosen = image.is_some() || video.is_some();
    let on = s.media.is_some();

    // The current one, as wide as the section.
    let (big, resp) = ui.allocate_exact_size(vec2(WIDTH, WIDTH * 9.0 / 16.0), egui::Sense::click());
    came_into_view(ui, app, big, out);
    ui.painter()
        .rect_filled(big, egui::CornerRadius::ZERO, theme::BG);
    match image {
        Some(i) => {
            let tp = &app.settings.test_pattern;
            screen_image(ui, big, (m.rect.w, m.rect.h), &i.sharp, tp, media_ground(s));
        }
        // A video (or a picture still loading): its preview frame, with the video's
        // mark over it.
        None if chosen => {
            let current = &app.settings.test_pattern.image;
            let camera = seraphim_core::video::camera_of(current).is_some();
            let shown = on && !s.staged.media;
            // In view, its copy plays (Settings → Show); asked for on the next frame.
            if ui.is_rect_visible(big) {
                let frame = ui.ctx().cumulative_frame_nr();
                let before = ui.ctx().data_mut(|d| {
                    let before = d.get_temp::<u64>(super::media_in_view_id());
                    d.insert_temp(super::media_in_view_id(), frame);
                    before.unwrap_or_default()
                });
                // Just come into view: one more frame, so the copy starts now.
                if app.settings.ui.video_preview
                    && !app.live_video_running()
                    && frame.saturating_sub(before) > 2
                {
                    ui.ctx().request_repaint();
                }
            }
            // A file plays along while its screen plays it, or while it waits in Preview
            // (by its own clock); a camera always shows. A camera that can't be opened
            // twice: the screen's own picture, while on it.
            let live = app
                .live_video_tex
                .as_ref()
                .filter(|_| camera || on)
                .or_else(|| {
                    (camera && shown)
                        .then(|| app.previews.texture(&m.gdi_name))
                        .flatten()
                });
            if let Some(tex) = live.or_else(|| app.recent_thumb(current)) {
                ui.painter()
                    .rect_filled(big, egui::CornerRadius::ZERO, media_ground(s));
                fit_image(ui, big, tex);
            }
            // Over a playing picture, the mark only while the pointer is on it.
            if video.is_some() && (live.is_none() || resp.hovered()) {
                let icon = Rect::from_center_size(big.center(), vec2(VIDEO_ICON, VIDEO_ICON));
                ui.painter().circle_filled(
                    icon.center(),
                    VIDEO_ICON * 0.8,
                    egui::Color32::from_black_alpha(VIDEO_ICON_BACK_ALPHA),
                );
                // What a click does: Pause while it plays on its screen, else Play.
                let glyph = if on && !s.staged.media && !app.video_paused {
                    Icon::Pause
                } else {
                    Icon::Play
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
                // On the ground its screen would show it on (black or white).
                Some(tex) => {
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::ZERO, media_ground(s));
                    fit_image(ui, r, tex);
                }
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
    // Choose… · Show in Folder, above the camera and the link.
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

    camera_and_link(ui, app, m, s, out);

    // The rows below share four columns, so their fields and buttons line up: Play over
    // X, Stop and Loop over Y, the volume over S, Mute and the R field ending together.
    let gap = ui.spacing().item_spacing.x;
    let cell = (WIDTH - 3.0 * gap) / 4.0;
    ui.horizontal(|ui| {
        // Play / Pause, Loop and Mute are for videos; pictures have none.
        let tp = &app.settings.test_pattern;
        let is_video = video.is_some();
        // Pause only while a video plays on a screen; Play otherwise (disabled too).
        let playing = is_video && on && !app.video_paused;
        // A camera has nothing to pause: it freezes on the frame it shows.
        let camera = seraphim_core::video::camera_of(&tp.image).is_some();
        let (icon, label, tip) = match (playing, camera) {
            (true, true) => (Icon::Pause, "pw-freeze", "pw-freeze-tip"),
            (true, false) => (Icon::Pause, "pw-pause", "pw-pause-tip"),
            _ => (Icon::Play, "pw-play", "pw-play-tip"),
        };
        // Play / Pause with its name, as wide as X below (or the longest of its words, so
        // it doesn't change width between them); Stop and Loop over Y.
        let widest = ["pw-play", "pw-pause", "pw-freeze"]
            .into_iter()
            .map(|id| Btn::new(Icon::Pause, &t(id)).width(ui))
            .fold(cell, f32::max);
        if Btn::new(icon, &t(label))
            .min_width(widest)
            .tip(&t(tip))
            .enabled(is_video)
            .show(ui)
            .clicked()
        {
            play_pause(app, m, s, out);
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
        // video plays with sound, as on the canvas. The volume and Mute fill the last two
        // columns (under R and S), Mute ending the row.
        // Laid out from the right edge: Mute, then the volume left of it, narrower when
        // Play's label is wide, so it keeps a gap from Loop.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            mute_button(ui, app, is_video, playing, out);
            let w = (2.0 * cell - theme::BUTTON_H).min(ui.available_width() - gap);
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
            if let Some(
                crate::widgets::VolumePick::Set(v) | crate::widgets::VolumePick::Preset(v),
            ) = picked
            {
                out.push(Command::SetVideoVolume(v));
            }
        });
    });
    // The four fits across the row: the one chosen with its name, taking the room the
    // others (square, icon only) and the ground's black / white leave.
    ui.horizontal(|ui| {
        let fit = app.settings.test_pattern.fit;
        let fits = [
            (ImageFit::Fit, Icon::CenterToFit, "fit-fit"),
            (ImageFit::Cover, Icon::FitToHeight, "fit-cover"),
            (ImageFit::Stretch, Icon::Maximize, "fit-stretch"),
            (ImageFit::Tile, Icon::Grid, "fit-tile"),
        ];
        let gap = ui.spacing().item_spacing.x;
        // The fits not chosen, and the ground's color at the end.
        let others = fits.len() as f32;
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
        // Black round the picture (the default) or white, as the mask's bars.
        let white = s.media_white;
        if Btn::icon(Icon::Contrast)
            .mirrored(white)
            .tip(&t(if white {
                "pw-media-white-tip"
            } else {
                "pw-media-black-tip"
            }))
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::MediaWhite(!white));
        }
    });
    // X, Y, S and R, on one row. X / Y: moved from the centre, screen pixels (double-click:
    // centered); S: the size on top of its fit, % (double-click: 100 %); R: turned
    // clockwise, degrees (double-click: 0°). Each is dragged or typed. Stretch shows R
    // alone.
    let stretch = app.settings.test_pattern.fit == ImageFit::Stretch;
    let line = vec2(WIDTH, theme::BUTTON_H);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        let tp = &app.settings.test_pattern;
        let (mut x, mut y) = (tp.offset_x, tp.offset_y);
        // Each letter and its field fill one column.
        let letter_w = 10.0;
        let field_w = cell - letter_w - gap;
        let label = |ui: &mut Ui, text: &str| {
            ui.add_sized(
                vec2(letter_w, theme::BUTTON_H),
                egui::Label::new(RichText::new(text).font(theme::small()).color(theme::TEXT2)),
            );
        };
        // Stretched, the picture fills the screen exactly: where and how big don't apply.
        if !stretch {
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
            label(ui, "S");
            let mut pct = tp.scale_pct;
            let r = ui
                .add_sized(
                    vec2(field_w, theme::BUTTON_H),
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
        }
        // R, last: the same drag-or-type field as the size, in degrees. A drag shows the
        // angle as it goes and applies it when let go: each new angle reopens the media.
        label(ui, "R");
        let deg = i64::from(tp.rotation_deg % 360);
        let key = egui::Id::unique(("media rotation", m.gdi_name.as_str()));
        let mut v: i64 = ui.data(|d| d.get_temp(key)).unwrap_or(deg);
        // Videos turn only with mpv: Windows' own player can't, so without it R is off
        // for a video (a picture turns either way).
        let turns = app.mpv || video.is_none();
        let r = ui
            .add_enabled_ui(turns, |ui| {
                ui.add_sized(
                    vec2(field_w, theme::BUTTON_H),
                    egui::DragValue::new(&mut v)
                        .range(ROTATION_TYPED)
                        .speed(1.0)
                        .suffix("°"),
                )
            })
            .inner
            .on_hover_text(t("pw-rotate-tip"))
            .on_disabled_hover_text(t("pw-rotate-mpv-tip"));
        let turn = |v: i64| u32::try_from(v.rem_euclid(360)).unwrap_or(0);
        if r.double_clicked() {
            ui.data_mut(|d| d.remove::<i64>(key));
            if deg != 0 {
                out.push(Command::SetMediaRotation(0));
            }
        } else if r.dragged() {
            ui.data_mut(|d| d.insert_temp(key, v));
        } else if r.drag_stopped() || r.changed() {
            ui.data_mut(|d| d.remove::<i64>(key));
            // Only a new angle: the same one would reopen every screen's media for nothing.
            if i64::from(turn(v)) != deg {
                out.push(Command::SetMediaRotation(turn(v)));
            }
        }
    });
    ui.add_space(6.0);
}

/// Play / Pause (its button, and Space over the section): on the screen, it pauses or
/// plays; off it, Play puts it on, playing.
pub(super) fn play_pause(app: &SeraphimApp, m: &Monitor, s: &Screen, out: &mut Vec<Command>) {
    if s.media.is_some() {
        out.push(Command::ToggleVideoPause);
    } else {
        if app.video_paused {
            out.push(Command::ToggleVideoPause);
        }
        edit(out, m, ScreenEdit::Media(true));
    }
}

/// A camera as the media (No Camera first), and a web video by its link (YouTube and
/// others, through yt-dlp). A link plays with mpv only; a camera with mpv or, without it,
/// Windows' own player (at the camera's own size). A camera picked while Media is in
/// Preview waits there at once, so it shows without Play.
pub(super) fn camera_and_link(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let in_preview = app.settings.ui.show_preview && s.staged.media;
    let use_camera = |out: &mut Vec<Command>, device: Option<String>| {
        let picked = device.is_some();
        out.push(Command::UseCamera(device));
        if picked && in_preview {
            edit(out, m, ScreenEdit::Media(true));
        }
    };
    let current = seraphim_core::video::camera_of(&app.settings.test_pattern.image);
    let label = current.map_or_else(|| t("pw-no-camera"), str::to_owned);
    let icon = if current.is_some() {
        Icon::Video
    } else {
        Icon::VideoOff
    };
    // With only one camera (once they're listed), a click turns it on or off: no list.
    let listed = app.cameras.lock().ok().and_then(|l| l.clone());
    let single = listed
        .as_ref()
        .filter(|l| l.len() == 1)
        .and_then(|l| l.first())
        .map(|c| c.name.clone());
    // The camera, and on its right the size it's asked for.
    let gap = ui.spacing().item_spacing.x;
    let (pick, size_pick) = ui
        .horizontal(|ui| {
            let tip = t(if single.is_some() {
                "pw-camera-toggle-tip"
            } else {
                "pw-camera-tip"
            });
            let mut pick = Btn::new(icon, &label)
                .min_width(WIDTH - CAMERA_SIZE_W - gap)
                .tip(&tip);
            if single.is_none() {
                pick = pick.chevron();
            }
            let pick = pick.show(ui);
            let size = app.settings.test_pattern.camera_size();
            // Without mpv the camera sends its own size: Native, nothing to pick.
            let size_label = match size.filter(|_| app.mpv) {
                Some((w, h)) => format!("{w} × {h}"),
                None => t("pw-camera-size-own"),
            };
            let size_pick = Btn::text(&size_label)
                .chevron()
                .min_width(CAMERA_SIZE_W)
                .enabled(app.mpv)
                .tip(&t(if app.mpv {
                    "pw-camera-size-tip"
                } else if app.mpv_found.is_some() {
                    "pw-mpv-off-tip"
                } else {
                    "pw-camera-size-mpv-tip"
                }))
                .show(ui);
            (pick, size_pick)
        })
        .inner;
    // The current camera's own size, once the cameras are listed: marked * in the menu.
    let native = current.and_then(|name| {
        app.cameras
            .lock()
            .ok()?
            .as_ref()?
            .iter()
            .find(|c| c.name == name)?
            .native
    });
    if size_pick.clicked() && current.is_some() && native.is_none() {
        out.push(Command::ListCameras);
    }
    crate::widgets::fit_menu(egui::Popup::menu(&size_pick).gap(4.0), |ui| {
        let size = app.settings.test_pattern.camera_size();
        // The sizes offered, largest first, with the camera's own among them.
        let mut sizes = seraphim_core::settings::CAMERA_SIZES.to_vec();
        if let Some(n) = native
            && !sizes.contains(&n)
        {
            sizes.push(n);
            sizes.sort_by_key(|&(w, h)| std::cmp::Reverse(u64::from(w) * u64::from(h)));
        }
        let choices: Vec<(Option<(u32, u32)>, String)> =
            std::iter::once((None, t("pw-camera-size-own")))
                .chain(sizes.into_iter().map(|(w, h)| {
                    let star = if native == Some((w, h)) { " *" } else { "" };
                    (Some((w, h)), format!("{w} × {h}{star}"))
                }))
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
        // Listed again each time, so a camera plugged in since shows (and ends the toggle).
        out.push(Command::ListCameras);
        if let Some(name) = &single {
            let on = current == Some(name.as_str());
            use_camera(out, (!on).then(|| name.clone()));
        }
    }
    if single.is_some() {
        return link_row(ui, app, m, out);
    }
    crate::widgets::fit_menu(egui::Popup::menu(&pick).gap(4.0), |ui| {
        if crate::widgets::menu_row(ui, Some(Icon::VideoOff), &t("pw-no-camera"), None, true)
            .clicked()
        {
            out.push(Command::UseCamera(None));
            ui.close();
        }
        match listed {
            None => {
                let _ = crate::widgets::menu_row(ui, None, &t("pw-cameras-looking"), None, false);
            }
            Some(list) if list.is_empty() => {
                let _ = crate::widgets::menu_row(ui, None, &t("pw-cameras-none"), None, false);
            }
            Some(list) => {
                for device in list.into_iter().map(|c| c.name) {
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
                        use_camera(out, Some(device.clone()));
                        ui.close();
                    }
                }
            }
        }
    });
    link_row(ui, app, m, out);
}

/// A link: pasted, then Enter.
/// Media's picture just came into view (scrolled to, or the panel opened) without mpv
/// found: look for it, so links and camera sizes open up if it was put in place since.
/// Kept per window (the panel docked or floating), each counting its own frames.
fn came_into_view(ui: &Ui, app: &SeraphimApp, r: egui::Rect, out: &mut Vec<Command>) {
    let ctx = ui.ctx();
    let seen_id = egui::Id::unique(("media_seen_frame", ctx.viewport_id()));
    if !ui.is_rect_visible(r) {
        ui.data_mut(|d| d.remove::<u64>(seen_id));
        return;
    }
    let frame_nr = ctx.cumulative_frame_nr();
    let last: Option<u64> = ui.data(|d| d.get_temp(seen_id));
    ui.data_mut(|d| d.insert_temp(seen_id, frame_nr));
    // Drawn last frame too (or twice this frame): still in view.
    let still = last.is_some_and(|l| l == frame_nr || l + 1 == frame_nr);
    if app.mpv_found.is_none() && !still {
        out.push(Command::LookForMpv);
    }
}

fn link_row(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let key = egui::Id::unique(("media link", m.gdi_name.as_str()));
    let mut typed: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let can = app.mpv && app.ytdlp;
    // mpv installed but Windows' player chosen, or not installed.
    let no_mpv = if app.mpv_found.is_some() {
        "pw-mpv-off-tip"
    } else {
        "pw-link-mpv-tip"
    };
    let tip = t(match (app.mpv, app.ytdlp) {
        (false, _) => no_mpv,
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
                .on_disabled_hover_text(t(if app.mpv { "pw-link-ytdlp-tip" } else { no_mpv }));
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
            .request_repaint_after(crate::views::audio::EQUALIZER_FRAME);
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

/// The angles the rotation field takes (typed or dragged), wrapped into a turn after:
/// `-90` is 270°.
const ROTATION_TYPED: std::ops::RangeInclusive<i64> = -359..=719;
