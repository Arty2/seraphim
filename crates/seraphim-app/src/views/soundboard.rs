//! The soundboard: a narrow bar down the window's right side, above the bottom bar. One
//! square button per sound (the bell, the three-tone chime, then the user's slots), each
//! played once with a click or Ctrl+1 … Ctrl+9; a sound file dropped on a slot loads it.
//! The playing one shows an equalizer and an accent outline. The volume menu sits at the
//! bottom.

use egui::{
    Align2, CornerRadius, Frame, Id, Margin, Panel, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use seraphim_core::sounds::{Sound, slots};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, menu_item, popup_frame};

/// The bar's width, and its buttons' side.
const WIDTH: f32 = 52.0;
const BUTTON: f32 = 38.0;

/// Egui memory key where the bar leaves each slot's rectangle, for a dropped file.
pub const SLOT_RECTS_KEY: &str = "soundboard_slot_rects";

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
            let sounds = slots(&app.settings.sounds.custom);
            let playing = app.sound_playing();
            let time = ui.input(|i| i.time);
            let dragging = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            let mut rects: Vec<(usize, Rect)> = Vec::with_capacity(sounds.len());
            for (i, sound) in sounds.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
                rects.push((i, r));
                let on = playing == Some(i);
                let p = ui.painter();
                let fill = if resp.hovered() {
                    theme::HOVER
                } else {
                    theme::BG3
                };
                p.rect_filled(r, CornerRadius::same(theme::BUTTON_RADIUS), fill);
                let custom = i >= 2;
                // An empty slot (and every slot while a file is dragged) shows it takes one.
                if sound.is_none() || (dragging && custom) {
                    let pts = [
                        r.left_top(),
                        r.right_top(),
                        r.right_bottom(),
                        r.left_bottom(),
                        r.left_top(),
                    ];
                    p.extend(egui::Shape::dashed_line(
                        &pts,
                        Stroke::new(
                            1.0,
                            if dragging {
                                theme::ACCENT
                            } else {
                                theme::LINE2
                            },
                        ),
                        4.0,
                        3.0,
                    ));
                } else {
                    p.rect_stroke(
                        r,
                        CornerRadius::same(theme::BUTTON_RADIUS),
                        Stroke::new(
                            if on { 2.0 } else { 1.0 },
                            if on { theme::ACCENT } else { theme::LINE },
                        ),
                        StrokeKind::Inside,
                    );
                }
                let icon_rect = Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON));
                if on {
                    super::audio::equalizer(ui.painter(), r.center(), theme::ACCENT, true, time);
                } else {
                    let icon = match sound {
                        Some(Sound::Bell) => Icon::Notification,
                        Some(Sound::Chime) => Icon::Bullhorn,
                        Some(Sound::File(_)) => Icon::Music,
                        None => Icon::MusicAdd,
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
                    (i + 1).to_string(),
                    egui::FontId::proportional(9.0),
                    theme::TEXT3,
                );
                let name = match sound {
                    Some(Sound::Bell) => app.i18n.t("sound-bell"),
                    Some(Sound::Chime) => app.i18n.t("sound-chime"),
                    Some(Sound::File(n)) => n.clone(),
                    None => app.i18n.t("sound-empty"),
                };
                let tip = app
                    .i18n
                    .t_args("sound-tip", &[("name", name.into()), ("n", (i + 1).into())]);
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
            // The volume, at the bottom.
            let bottom = ui.max_rect().bottom();
            let at = Rect::from_min_size(
                pos2(ui.max_rect().left() - 6.0, bottom - theme::BUTTON_H),
                vec2(WIDTH - 2.0, theme::BUTTON_H),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
                volume(ui, app, out)
            });
        });
}

/// "80 %", with a menu of 100 % … 0 % in steps of 10.
fn volume(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let pct = app.settings.sounds.volume_pct;
    let label = format!("{pct}%");
    let resp = Btn::text(&label)
        .min_width(WIDTH - 2.0)
        .tip(&app.i18n.t("sound-volume-tip"))
        .show(ui);
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .align(egui::RectAlign::TOP_END)
        .gap(4.0)
        .width(90.0)
        .show(|ui| {
            ui.set_width(90.0);
            for step in (0..=10u32).rev().map(|s| s * 10) {
                if menu_item(ui, &format!("{step} %"), step == pct).clicked() {
                    out.push(Command::SetSoundVolume(step));
                    ui.close();
                }
            }
        });
}
