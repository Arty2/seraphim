//! The soundboard: a narrow bar down the window's right side, above the bottom bar.
//!
//! First button 0, the waiting music (made as it plays, endless: a click or Ctrl+0 on
//! and off). Then one square button per sound (the ding, the bells, the announcement,
//! then the user's slots), each played once with a click or Ctrl+1 … Ctrl+9 (Ctrl+Shift:
//! stop; Ctrl+Shift+0 stops all, the music too); a playlist plays its entries, the key
//! going to the next, Ctrl+Shift back.
//! A sound or playlist file dropped on a slot loads it.
//! The playing one shows an equalizer. The Inspector's toggle sits at the top (Graphical
//! view only), with a short line under it; the volume menu at the bottom; the buttons
//! scroll between them when the window is short.

use egui::{Align2, CornerRadius, Frame, Id, Margin, Panel, Rect, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::sounds::{ANNOUNCEMENT, BELLS, DING, slots};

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

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    Panel::right("soundboard")
        .exact_size(WIDTH)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::BG2)
                // No side margins: everything is centred on the bar's own width, so it
                // sits in the middle of what shows between its line and the window's edge.
                .inner_margin(Margin::symmetric(0, 10)),
        )
        .show(ui, |ui| {
            // The volume keeps the bottom; the buttons scroll above it when the window is
            // too short for all of them.
            let full = ui.max_rect();
            let mut top = full.top();
            if app.settings.ui.view == seraphim_core::settings::View::Graphical {
                top = inspector_toggle(ui, app, full, out);
            }
            let buttons = Rect::from_min_max(
                pos2(full.left(), top),
                pos2(full.right(), full.bottom() - VOLUME_H - 6.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(buttons), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("soundboard_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            slots_column(ui, app, out);
                        });
                    });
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

/// The Inspector's toggle, centred at the top of the bar, and a short line under it.
/// Where the buttons below may start.
fn inspector_toggle(ui: &mut Ui, app: &SeraphimApp, full: Rect, out: &mut Vec<Command>) -> f32 {
    let on = app.settings.ui.inspector;
    let at = Rect::from_center_size(
        pos2(full.center().x, full.top() + theme::BUTTON_H / 2.0),
        vec2(theme::BUTTON_H, theme::BUTTON_H),
    );
    let r = ui
        .scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
            crate::widgets::Btn::icon(Icon::RightPanelOpen)
                .kind(if on {
                    crate::widgets::Kind::Normal
                } else {
                    crate::widgets::Kind::Quiet
                })
                .on(on)
                .tip(&app.i18n.t("inspector-tip"))
                .show(ui)
        })
        .inner;
    if r.clicked() {
        out.push(Command::ToggleInspector);
    }
    let y = at.bottom() + TOGGLE_LINE_GAP;
    ui.painter().hline(
        egui::Rangef::new(
            full.center().x - TOGGLE_LINE_W / 2.0,
            full.center().x + TOGGLE_LINE_W / 2.0,
        ),
        y,
        Stroke::new(1.0, theme::LINE),
    );
    y + TOGGLE_LINE_GAP
}

/// The line under the Inspector's toggle: its length (a short rule, well inside the
/// buttons' width) and the space above and below it.
const TOGGLE_LINE_W: f32 = 18.0;
const TOGGLE_LINE_GAP: f32 = 6.0;

/// One button per sound: no fill or outline, only a fill while hovered; an empty slot (and
/// every user slot while a file is dragged) shows a dashed outline only then.
fn slots_column(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let sounds = slots(&app.folders.sound_files);
    let playing = app.sound_playing();
    let time = ui.input(|i| i.time);
    let dragging = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let ctrl = ui.input(|i| i.modifiers.command);
    let mut rects: Vec<(usize, Rect)> = Vec::with_capacity(sounds.len());
    music_button(ui, app, time, ctrl, out);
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
        let looping = sound.is_some()
            && i >= seraphim_core::sounds::BUILT_IN
            && app.settings.sounds.looping(i);
        let icon_rect = Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON));
        // Looping: a circle round the icon, dimmed; in the accent while it plays.
        if looping {
            let color = if on { theme::accent() } else { theme::TEXT3 };
            ui.painter()
                .circle_stroke(r.center(), LOOP_RING, Stroke::new(1.5, color));
        }
        if on {
            // Playing: the moving bars in the accent; a circle round them when looping.
            super::audio::equalizer(ui.painter(), r.center(), theme::accent(), true, time);
        } else {
            let icon = match (sound, i) {
                (None, _) => Icon::AddAlt,
                (Some(_), DING) => Icon::Notification,
                (Some(_), BELLS) => Icon::NotificationNew,
                (Some(_), ANNOUNCEMENT) => Icon::Bullhorn,
                (Some(f), _) if seraphim_core::playlist::is_playlist(f) => Icon::Music,
                (Some(_), _) => Icon::DocumentAudio,
            };
            let color = if sound.is_some() {
                theme::TEXT
            } else {
                theme::TEXT3
            };
            icon.paint(ui, icon_rect, color);
        }
        // The key's digit close to the icon, while Ctrl is held (the first nine).
        if ctrl && i < seraphim_core::sounds::KEYED_SLOTS {
            ui.painter().text(
                icon_rect.right_bottom() + vec2(3.0, 2.0),
                Align2::LEFT_BOTTOM,
                key_digit(i).to_string(),
                egui::FontId::proportional(9.0),
                theme::TEXT2,
            );
        }
        let name = match sound {
            Some(n) => seraphim_core::sounds::display_name(n).to_owned(),
            None => app.i18n.t("sound-empty"),
        };
        let list = sound
            .as_deref()
            .is_some_and(seraphim_core::playlist::is_playlist);
        let mut tip = match (i < seraphim_core::sounds::KEYED_SLOTS, list) {
            (true, true) => app.i18n.t_args(
                "sound-playlist-tip",
                &[("name", name.into()), ("n", key_digit(i).into())],
            ),
            (true, false) => app.i18n.t_args(
                "sound-tip",
                &[("name", name.into()), ("n", key_digit(i).into())],
            ),
            (false, _) => name,
        };
        if looping {
            tip.push('\n');
            tip.push_str(&app.i18n.t("sound-looping"));
        }
        if sound.is_some() && custom {
            tip.push('\n');
            tip.push_str(&app.i18n.t("sound-loop-tip"));
        }
        if let Some(entry) = app.sound_entry(i) {
            tip.push('\n');
            tip.push_str(
                &app.i18n
                    .t_args("sound-now", &[("entry", entry.to_owned().into())]),
            );
        }
        if app.sounds_copying.contains(&i) {
            tip.push('\n');
            tip.push_str(&app.i18n.t("sound-copying"));
        }
        // A problem it had: an orange outline, and why in its tip.
        if let Some(note) = app.sound_notes.get(&i) {
            ui.painter().rect_stroke(
                r.shrink(1.0),
                CornerRadius::same(theme::BUTTON_RADIUS),
                Stroke::new(1.5, theme::WARNING_ORANGE),
                egui::StrokeKind::Inside,
            );
            tip.push('\n');
            tip.push_str(note);
        }
        let resp = resp
            .on_hover_text(tip)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        // Long press or Shift+click: Loop on or off (the user's own sounds); else a sound
        // plays, an empty slot asks for a file.
        let own = sound.is_some() && custom;
        let held = if own { long_press(ui, &resp) } else { Held::No };
        if held == Held::Long {
            out.push(Command::SetLooping(i, !looping));
        } else if held == Held::No && resp.clicked() {
            out.push(if sound.is_some() {
                Command::PlaySound(i)
            } else {
                Command::ChooseSound(i)
            });
        }
        // Right-click: Play, Loop, Stop and Replace…, with their keys.
        if sound.is_some() {
            slot_menu(&resp, app, i, looping, on, list, out);
        }
        ui.add_space(6.0);
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(SLOT_RECTS_KEY), rects));
    if playing.is_some() {
        ui.ctx()
            .request_repaint_after(crate::views::audio::EQUALIZER_FRAME);
    }
}

/// Button 0, the waiting music: on and off with a click or Ctrl+0, the equalizer while
/// it plays. Nothing can be put on it (it isn't among the slots a file drops on).
fn music_button(ui: &mut Ui, app: &SeraphimApp, time: f64, ctrl: bool, out: &mut Vec<Command>) {
    let (r, resp) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
    let on = app.music_playing();
    if resp.hovered() {
        ui.painter()
            .rect_filled(r, CornerRadius::same(theme::BUTTON_RADIUS), theme::HOVER);
    }
    let icon_rect = Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON));
    // No looping circle: that marks a sound set to loop, and the music always does.
    if on {
        super::audio::equalizer(ui.painter(), r.center(), theme::accent(), true, time);
    } else {
        Icon::PartitionAuto.paint(ui, icon_rect, theme::TEXT);
    }
    if ctrl {
        ui.painter().text(
            icon_rect.right_bottom() + vec2(3.0, 2.0),
            Align2::LEFT_BOTTOM,
            "0",
            egui::FontId::proportional(9.0),
            theme::TEXT2,
        );
    }
    let mut tip = app.i18n.t("music-tip");
    if let Some(seed) = app.music_seed {
        tip.push('\n');
        tip.push_str(
            &app.i18n
                .t_args("music-seed", &[("seed", seed.to_string().into())]),
        );
    }
    if let Some(note) = &app.music_note {
        ui.painter().rect_stroke(
            r.shrink(1.0),
            CornerRadius::same(theme::BUTTON_RADIUS),
            Stroke::new(1.5, theme::WARNING_ORANGE),
            egui::StrokeKind::Inside,
        );
        tip.push('\n');
        tip.push_str(note);
    }
    let resp = resp
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    // Long press or Shift+click: a new piece; a click, on or off.
    let held = long_press(ui, &resp);
    if held == Held::Long {
        out.push(Command::ShuffleMusic);
    } else if held == Held::No && resp.clicked() {
        out.push(Command::ToggleMusic);
    }
    // Right-click: Play and Stop on Ctrl+0; Loop greyed out and ticked (it never ends);
    // New Piece in its place as what a long press does; no Replace….
    let t = |id: &str| app.i18n.t(id);
    egui::Popup::context_menu(&resp)
        .frame(popup_frame())
        .show(|ui| {
            use crate::widgets::{menu_row, menu_row_tinted};
            if menu_row(ui, None, &t("sound-menu-play"), Some("Ctrl+0"), !on).clicked() {
                out.push(Command::PlayMusic);
                ui.close();
            }
            let _ = menu_row_tinted(
                ui,
                Some(Icon::Checkmark),
                &t("sound-menu-loop"),
                None,
                false,
                None,
            );
            if menu_row(
                ui,
                None,
                &t("music-menu-shuffle"),
                Some("Shift+click"),
                true,
            )
            .clicked()
            {
                out.push(Command::ShuffleMusic);
                ui.close();
            }
            if menu_row(ui, None, &t("sound-menu-stop"), Some("Ctrl+0"), on).clicked() {
                out.push(Command::StopMusic);
                ui.close();
            }
        });
    ui.add_space(6.0);
}

/// The soundboard's volume, with no box of its own: drag it or type it, double-click for
/// 100 %, right-click for the presets (0, 25, 50, 75, 100 %), as the canvas's combo.
fn volume(ui: &mut Ui, app: &SeraphimApp, at: Rect, out: &mut Vec<Command>) {
    let pct = app.settings.sounds.volume_pct;
    let mut v = pct;
    let tip = app.i18n.t("sound-volume-tip");
    let label = |p: u32| app.i18n.t_args("volume-value", &[("pct", p.into())]);
    // Its width fixed: the field doesn't grow as the value gets a digit, nor while typed.
    let resp = ui
        .scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
            ui.set_clip_rect(at.intersect(ui.clip_rect()));
            ui.spacing_mut().interact_size.x = at.width();
            // No box of its own, like the sound buttons above it: a fill only while
            // hovered (and the field while typed in).
            let idle = &mut ui.visuals_mut().widgets.inactive;
            idle.bg_fill = egui::Color32::TRANSPARENT;
            idle.weak_bg_fill = egui::Color32::TRANSPARENT;
            idle.bg_stroke = Stroke::NONE;
            ui.add_sized(
                at.size(),
                crate::widgets::percent_field(&mut v, 0..=100, &label),
            )
        })
        .inner
        .on_hover_text(&tip);
    if resp.double_clicked() {
        out.push(Command::SetSoundVolume(100));
    } else if resp.changed() {
        out.push(Command::SetSoundVolume(v));
    }
    egui::Popup::context_menu(&resp)
        .frame(popup_frame())
        .show(|ui| {
            let w = crate::widgets::choice_menu_width(ui, [label(100).as_str()], MENU_W);
            ui.set_min_width(w);
            ui.set_max_width(w);
            for p in crate::widgets::VOLUME_PRESETS {
                if crate::widgets::menu_item(ui, &label(p), p == pct).clicked() {
                    out.push(Command::SetSoundVolume(p));
                    ui.close();
                }
            }
        });
}

/// A sound button's right-click menu: Play, Loop (ticked when on), Stop and Replace…,
/// each with its key where it has one (the first nine buttons).
fn slot_menu(
    resp: &egui::Response,
    app: &SeraphimApp,
    i: usize,
    looping: bool,
    playing: bool,
    list: bool,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let keyed = i < seraphim_core::sounds::KEYED_SLOTS;
    let play_key = keyed.then(|| format!("Ctrl+{}", key_digit(i)));
    // A playlist's Ctrl+Shift goes back an entry rather than stopping.
    let stop_key = (keyed && !list).then(|| format!("Ctrl+Shift+{}", key_digit(i)));
    egui::Popup::context_menu(resp)
        .frame(popup_frame())
        .show(|ui| {
            use crate::widgets::{menu_row, menu_row_tinted};
            if menu_row(ui, None, &t("sound-menu-play"), play_key.as_deref(), true).clicked() {
                out.push(Command::PlaySound(i));
                ui.close();
            }
            // The built-in sounds (the ding, the bells the countdown rings, the
            // announcement) neither loop nor get replaced here, as dropping skips them.
            let own = i >= seraphim_core::sounds::BUILT_IN;
            let tick = looping.then_some(Icon::Checkmark);
            let tint = looping.then(theme::accent);
            let loop_key = own.then_some("Shift+click");
            if menu_row_tinted(ui, tick, &t("sound-menu-loop"), loop_key, own, tint).clicked() {
                out.push(Command::SetLooping(i, !looping));
                ui.close();
            }
            if menu_row(
                ui,
                None,
                &t("sound-menu-stop"),
                stop_key.as_deref(),
                playing,
            )
            .clicked()
            {
                out.push(Command::StopSound(i));
                ui.close();
            }
            if menu_row(ui, None, &t("sound-menu-replace"), None, own).clicked() {
                out.push(Command::ChooseSound(i));
                ui.close();
            }
        });
}

/// How long a button is held for its long press (Loop; on button 0 a new piece), seconds:
/// past a quick click, under egui's longest click (0.8 s).
const LONG_PRESS_S: f64 = 0.5;

/// What a button's press did this frame, beyond a click.
#[derive(PartialEq)]
enum Held {
    /// Nothing: a click is a click.
    No,
    /// Its long press (held [`LONG_PRESS_S`]) or Shift+click, now.
    Long,
    /// Let go after a long press: that's not a click.
    Done,
}

/// Whether this button was held for its long press, or Shift+clicked, this frame.
fn long_press(ui: &Ui, resp: &egui::Response) -> Held {
    let id = resp.id.with("long-press");
    let ctx = ui.ctx();
    let fired = ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    let (now, start, down, shift) = ui.input(|i| {
        (
            i.time,
            i.pointer.press_start_time(),
            i.pointer.primary_down(),
            i.modifiers.shift,
        )
    });
    if fired {
        if down {
            return Held::Done;
        }
        // Let go: the long press is over, and the click that ends it is swallowed.
        ctx.data_mut(|d| d.remove::<bool>(id));
        return Held::Done;
    }
    if resp.clicked() && shift {
        return Held::Long;
    }
    if !(down && resp.is_pointer_button_down_on()) {
        return Held::No;
    }
    let held = start.map_or(0.0, |s| now - s);
    if held >= LONG_PRESS_S {
        ctx.data_mut(|d| d.insert_temp(id, true));
        return Held::Long;
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(LONG_PRESS_S - held));
    Held::No
}

/// The circle round a looping button's icon (or its moving bars), radius.
const LOOP_RING: f32 = 16.0;

/// The digit of button `i`'s key: 1 … 9.
fn key_digit(i: usize) -> usize {
    i + 1
}
