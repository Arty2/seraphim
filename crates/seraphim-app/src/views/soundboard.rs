//! The soundboard: a narrow bar down the window's right side, above the bottom bar. One
//! square button per sound (the bell, the three-tone chime, the three bells, then the
//! user's slots), each played once with a click or Ctrl+1 … Ctrl+9; a sound file dropped
//! on a slot loads it.
//! The playing one shows an equalizer. The volume menu sits at the bottom; the buttons
//! scroll above it when the window is short.

use egui::{Align2, CornerRadius, Frame, Id, Margin, Panel, Rect, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::sounds::{Sound, slots};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::popup_frame;

/// The bar's width, and its buttons' side.
pub const WIDTH: f32 = 52.0;
const BUTTON: f32 = 38.0;

/// Egui memory key where the bar leaves each slot's rectangle, for a dropped file.
pub const SLOT_RECTS_KEY: &str = "soundboard_slot_rects";

/// The volume control's height, at the bar's bottom.
const VOLUME_H: f32 = 30.0;
/// The volume menu's width and row height: just room for "100 %".
const MENU_W: f32 = 64.0;
const MENU_ROW_H: f32 = 26.0;

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    Panel::right("soundboard")
        .exact_size(WIDTH)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::BG2)
                .inner_margin(Margin::symmetric(((WIDTH - BUTTON) / 2.0) as i8, 10)),
        )
        .show(ui, |ui| {
            // The volume keeps the bottom; the buttons scroll above it when the window is
            // too short for all of them.
            let full = ui.max_rect();
            let buttons =
                Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - VOLUME_H - 6.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(buttons), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("soundboard_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| slots_column(ui, app, out));
            });
            let at = Rect::from_min_size(
                pos2(
                    full.center().x - (WIDTH - 8.0) / 2.0,
                    full.bottom() - VOLUME_H,
                ),
                vec2(WIDTH - 8.0, VOLUME_H),
            );
            volume(ui, app, at, out);
        });
}

/// One button per sound: no fill or outline, only a fill while hovered; an empty slot (and
/// every user slot while a file is dragged) shows a dashed outline only then.
fn slots_column(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let sounds = slots(&app.folders.sound_files);
    let playing = app.sound_playing();
    let time = ui.input(|i| i.time);
    let dragging = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let mut rects: Vec<(usize, Rect)> = Vec::with_capacity(sounds.len());
    for (i, sound) in sounds.iter().enumerate() {
        let (r, resp) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
        // Only the part in view takes a dropped file: a slot scrolled away doesn't.
        let shown = r.intersect(ui.clip_rect());
        if shown.is_positive() {
            rects.push((i, shown));
        }
        let on = playing == Some(i);
        let p = ui.painter();
        if resp.hovered() && sound.is_some() {
            p.rect_filled(r, CornerRadius::same(theme::BUTTON_RADIUS), theme::HOVER);
        }
        let custom = i >= seraphim_core::sounds::BUILT_IN;
        if dragging && custom {
            let pts = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            p.extend(egui::Shape::dashed_line(
                &pts,
                Stroke::new(1.0, theme::accent()),
                4.0,
                3.0,
            ));
        }
        let icon_rect = Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON));
        if on {
            super::audio::equalizer(ui.painter(), r.center(), theme::accent(), true, time);
        } else {
            let icon = match sound {
                Some(Sound::Bell) => Icon::Notification,
                Some(Sound::Chime) => Icon::Bullhorn,
                Some(Sound::ThreeBells) => Icon::NotificationNew,
                Some(Sound::File(_)) => Icon::DocumentAudio,
                None => Icon::AddAlt,
            };
            let color = if sound.is_some() {
                theme::TEXT
            } else {
                theme::TEXT3
            };
            icon.paint(ui, icon_rect, color);
        }
        // The key's digit in the corner.
        ui.painter().text(
            r.right_bottom() + vec2(-3.0, -2.0),
            Align2::RIGHT_BOTTOM,
            key_digit(i).to_string(),
            egui::FontId::proportional(9.0),
            theme::TEXT3,
        );
        let name = match sound {
            Some(Sound::Bell) => app.i18n.t("sound-bell"),
            Some(Sound::Chime) => app.i18n.t("sound-chime"),
            Some(Sound::ThreeBells) => app.i18n.t("sound-three-bells"),
            Some(Sound::File(n)) => seraphim_core::sounds::display_name(n).to_owned(),
            None => app.i18n.t("sound-empty"),
        };
        let tip = app.i18n.t_args(
            "sound-tip",
            &[("name", name.into()), ("n", key_digit(i).into())],
        );
        let resp = resp.on_hover_text(tip);
        if sound.is_some() && resp.clicked() {
            out.push(Command::PlaySound(i));
        }
        if sound.is_some() {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        ui.add_space(6.0);
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(SLOT_RECTS_KEY), rects));
    if playing.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// "80 %" in a fixed box (no fill or outline until hovered), with a narrow menu of
/// 100 % … 0 % in steps of 10.
fn volume(ui: &mut Ui, app: &SeraphimApp, at: Rect, out: &mut Vec<Command>) {
    let pct = app.settings.sounds.volume_pct;
    let resp = ui
        .interact(at, Id::unique("soundboard_volume"), Sense::click())
        .on_hover_text(app.i18n.t("sound-volume-tip"))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter()
            .rect_filled(at, CornerRadius::same(theme::BUTTON_RADIUS), theme::HOVER);
    }
    ui.painter().text(
        at.center(),
        Align2::CENTER_CENTER,
        format!("{pct} %"),
        theme::small(),
        theme::TEXT,
    );
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .align(egui::RectAlign::TOP_END)
        .gap(4.0)
        .width(MENU_W)
        .show(|ui| {
            ui.set_width(MENU_W);
            for step in (0..=10u32).rev().map(|s| s * 10) {
                let (r, item) = ui.allocate_exact_size(vec2(MENU_W, MENU_ROW_H), Sense::click());
                if item.hovered() {
                    ui.painter()
                        .rect_filled(r, CornerRadius::same(4), theme::HOVER);
                }
                let color = if step == pct {
                    theme::accent()
                } else {
                    theme::TEXT
                };
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    format!("{step} %"),
                    theme::body(),
                    color,
                );
                if item.clicked() {
                    out.push(Command::SetSoundVolume(step));
                    ui.close();
                }
            }
        });
}

/// The digit of button `i`'s key: 1 … 9, then 0 for the tenth (Ctrl+0).
fn key_digit(i: usize) -> usize {
    (i + 1) % 10
}
