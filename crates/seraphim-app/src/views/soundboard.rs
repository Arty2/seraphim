//! The soundboard: a narrow bar down the window's left side, above the bottom bar, with
//! the Show panel docked beside it: the show's things on the left, the Inspector's on
//! the right.
//!
//! First button 0, the waiting music (made as it plays, endless: a click or Ctrl+0 on
//! and off). Then one round button per sound (the ding, the bells, the announcement,
//! then the user's slots), each played once with a click or Ctrl+1 … Ctrl+9 (Ctrl+Shift:
//! stop; Ctrl+Shift+0 stops all, the music too); a playlist plays its entries, the key
//! going to the next, Ctrl+Shift back; a click stops a playing one, a double-click goes
//! to its next entry.
//! A sound or playlist file dropped on a slot loads it.
//! The playing one shows an equalizer. Hovering the music or one of your own sounds, or
//! right-clicking it, opens its popup ([`super::sound_popup`]): its tracks, transport,
//! Loop and Replace; the others show a tip. The Show panel's toggle sits at the top (the
//! Tabular view, which has no canvas corner for it, adds the panic button under it), with
//! an em dash under them; Stop and the volume at the bottom, the volume level with the
//! canvas's audio row; the buttons scroll between them when the window is short.

use egui::{Align2, Frame, Id, Margin, Panel, Rect, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::sounds::{ANNOUNCEMENT, BELLS, DING, slots};

use super::sound_popup::Subject;
use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::popup_frame;

/// The bar's width, and its buttons' side.
pub const WIDTH: f32 = 52.0;
const BUTTON: f32 = 38.0;

/// Egui memory key where the bar leaves each slot's rectangle, for a dropped file.
pub const SLOT_RECTS_KEY: &str = "soundboard_slot_rects";

/// The bar's padding above and below, points: its first button level with the canvas's
/// top corner buttons.
const MARGIN_Y: i8 = 14;
/// The volume control's width, the buttons' own, and its height, at the bar's bottom.
const VOLUME_W: f32 = BUTTON;
const VOLUME_H: f32 = 30.0;
/// Room kept round the volume field for its hover and focus outline, points: egui draws
/// a field's stroke and its hover growth just outside the field's own rect.
const OUTLINE_ROOM: f32 = 3.0;
/// The volume menu's width and row height: just room for "100 %".
const MENU_W: f32 = 64.0;

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    Panel::left("soundboard")
        .exact_size(WIDTH)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::BG2)
                // No side margins: everything is centred on the bar's own width, so it
                // sits in the middle of what shows between its line and the window's edge.
                .inner_margin(Margin::symmetric(0, MARGIN_Y)),
        )
        .show(ui, |ui| {
            // The volume keeps the bottom; the buttons scroll above it when the window is
            // too short for all of them.
            let full = ui.max_rect();
            let top = top_buttons(ui, app, full, out);
            // Level with the canvas's audio row: centred as its buttons are, up from the
            // bottom both share.
            let bottom = full.bottom() + f32::from(MARGIN_Y);
            let at = Rect::from_center_size(
                pos2(
                    full.center().x,
                    bottom - super::canvas::CORNER - theme::BUTTON_H / 2.0,
                ),
                vec2(VOLUME_W, VOLUME_H),
            );
            let stop = Rect::from_center_size(
                pos2(full.center().x, at.top() - BUTTON / 2.0),
                vec2(BUTTON, BUTTON),
            );
            let buttons =
                Rect::from_min_max(pos2(full.left(), top), pos2(full.right(), stop.top() - 6.0));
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
            stop_button(ui, app, stop, out);
            volume(ui, app, at, out);
        });
    super::sound_popup::show(ui.ctx(), app, out);
}

/// The Show panel's toggle, centred at the top of the bar (in the Tabular view, which has
/// no canvas, the panic button under it), and an em dash under them. Where the buttons
/// below may start.
fn top_buttons(ui: &mut Ui, app: &SeraphimApp, full: Rect, out: &mut Vec<Command>) -> f32 {
    let mut at = Rect::from_center_size(
        pos2(full.center().x, full.top() + theme::BUTTON_H / 2.0),
        vec2(theme::BUTTON_H, theme::BUTTON_H),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
        super::canvas::show_button(ui, app, out);
    });
    if app.settings.ui.view == seraphim_core::settings::View::Tabular && !app.monitors().is_empty()
    {
        at = at.translate(vec2(0.0, theme::BUTTON_H + 6.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
            super::canvas::panic_button(ui, app, out);
        });
    }
    // An em dash, semibold in the line's colour: a short mark, a little heavier than
    // a hairline.
    // Centred where the line was, so the buttons below don't move (a dash sits about
    // mid-row in its font).
    let y = at.bottom() + TOGGLE_DASH_GAP;
    ui.painter().text(
        pos2(full.center().x, y),
        Align2::CENTER_CENTER,
        "\u{2014}",
        egui::FontId::new(TOGGLE_DASH_SIZE, theme::semibold()),
        theme::LINE,
    );
    y + TOGGLE_DASH_GAP
}

/// The em dash under the top buttons: its size, points (an em dash is about as
/// wide as its size: the short rule's length), and the space above and below its middle.
const TOGGLE_DASH_SIZE: f32 = 18.0;
const TOGGLE_DASH_GAP: f32 = 6.0;

/// One round button per sound: no fill or outline, only a fill while hovered; an empty slot (and
/// every user slot while a file is dragged) shows a dashed outline only then.
fn slots_column(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let sounds = slots(&app.folders.sound_files);
    let playing = app.sound_playing();
    let paused = app.sound_paused();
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
            p.circle_filled(r.center(), BUTTON / 2.0, theme::HOVER);
        }
        let custom = i >= seraphim_core::sounds::BUILT_IN;
        if dragging && custom {
            let pts = circle_points(r.center(), BUTTON / 2.0 - 0.5);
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
            // Playing: the moving bars in the accent (still while paused); a circle round
            // them when looping.
            let moving = paused != Some(i);
            super::audio::equalizer(ui.painter(), r.center(), theme::accent(), moving, time);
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
        let own = sound.is_some() && custom;
        let list = sound
            .as_deref()
            .is_some_and(seraphim_core::playlist::is_playlist);
        // A problem it had: an orange outline (why, in its popup or tip).
        if app.sound_notes.contains_key(&i) {
            ui.painter().circle_stroke(
                r.center(),
                BUTTON / 2.0 - 1.0,
                Stroke::new(1.5, theme::WARNING_ORANGE),
            );
        }
        let resp = if sound.is_some() && !dragging {
            // A sound: the popup, in place of a tip.
            super::sound_popup::track(ui, &resp, Subject::Sound(i));
            resp
        } else {
            super::sound_popup::forget(ui.ctx(), Subject::Sound(i));
            resp.on_hover_text(cue_tip(app, i, sound.as_deref()))
        }
        .on_hover_cursor(egui::CursorIcon::PointingHand);
        // Long press or Shift+click: Loop on or off (the user's own sounds); else a sound
        // plays, an empty slot asks for a file.
        let held = if own { long_press(ui, &resp) } else { Held::No };
        if held == Held::Long {
            out.push(Command::SetLooping(i, !looping));
        } else if held == Held::No && list {
            // A playlist: a click stops it (once no second click came), a double-click
            // goes to the next entry; stopped, either starts it.
            match crate::widgets::single_or_double(ui, &resp) {
                Some(crate::widgets::Clicks::Single) => out.push(Command::ClickSound(i, false)),
                Some(crate::widgets::Clicks::Double) => out.push(Command::ClickSound(i, true)),
                None => {}
            }
        } else if held == Held::No && resp.clicked() {
            out.push(if sound.is_some() {
                Command::PlaySound(i)
            } else {
                Command::ChooseSound(i)
            });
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
            .circle_filled(r.center(), BUTTON / 2.0, theme::HOVER);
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
    if app.music_note.is_some() {
        ui.painter().circle_stroke(
            r.center(),
            BUTTON / 2.0 - 1.0,
            Stroke::new(1.5, theme::WARNING_ORANGE),
        );
    }
    // Its popup, in place of a tip: its pieces and transport.
    super::sound_popup::track(ui, &resp, Subject::Music);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    // Long press or Shift+click: a new piece; a click, on or off.
    let held = long_press(ui, &resp);
    if held == Held::Long {
        out.push(Command::ShuffleMusic);
    } else if held == Held::No && resp.clicked() {
        out.push(Command::ToggleMusic);
    }
    ui.add_space(6.0);
}

/// Stops every sound, the waiting music too; dimmed while none plays.
fn stop_button(ui: &mut Ui, app: &SeraphimApp, r: Rect, out: &mut Vec<Command>) {
    let resp = ui.interact(r, ui.scope_id().with("soundboard stop"), Sense::click());
    if resp.hovered() {
        ui.painter()
            .circle_filled(r.center(), BUTTON / 2.0, theme::HOVER);
    }
    let plays = app.music_playing() || app.sound_playing().is_some();
    Icon::StopOutline.paint(
        ui,
        Rect::from_center_size(r.center(), vec2(theme::ICON, theme::ICON)),
        if plays { theme::TEXT } else { theme::TEXT3 },
    );
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(app.i18n.t("sound-stop-tip"));
    if resp.clicked() {
        out.push(Command::StopSounds);
    }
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
            // Clipped a little outside it, so its hover and focus outline (drawn just
            // outside the field) isn't cut off.
            ui.set_clip_rect(at.expand(OUTLINE_ROOM).intersect(ui.clip_rect()));
            ui.spacing_mut().interact_size.x = at.width();
            // `100 %` in the buttons' width.
            ui.spacing_mut().button_padding.x = 2.0;
            // No box of its own, like the sound buttons above it: a fill only while
            // hovered (and the field while typed in).
            let idle = &mut ui.visuals_mut().widgets.inactive;
            idle.bg_fill = egui::Color32::TRANSPARENT;
            idle.weak_bg_fill = egui::Color32::TRANSPARENT;
            idle.bg_stroke = Stroke::NONE;
            // The small type, so `100 %` fits the bar; `put` keeps it to exactly `at`, so
            // a third digit never widens it (and the bar with it).
            ui.style_mut().override_font_id = Some(theme::small());
            ui.put(at, crate::widgets::percent_field(&mut v, 0..=100, &label))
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

/// The tip of a button without a popup: an empty slot's, or a built-in cue's (its name,
/// its keys, a problem it had).
fn cue_tip(app: &SeraphimApp, i: usize, sound: Option<&str>) -> String {
    let Some(file) = sound else {
        return app.i18n.t("sound-empty");
    };
    let name = seraphim_core::sounds::display_name(file).to_owned();
    let mut tip = if i < seraphim_core::sounds::KEYED_SLOTS {
        app.i18n.t_args(
            "sound-tip",
            &[("name", name.into()), ("n", key_digit(i).into())],
        )
    } else {
        name
    };
    if app.sounds_copying.contains(&i) {
        tip.push('\n');
        tip.push_str(&app.i18n.t("sound-copying"));
    }
    if let Some(note) = app.sound_notes.get(&i) {
        tip.push('\n');
        tip.push_str(note);
    }
    tip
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

/// Points round a circle, closed, for a dashed outline (egui dashes only paths).
fn circle_points(center: egui::Pos2, radius: f32) -> Vec<egui::Pos2> {
    // Enough that the segments read as a curve at a button's size.
    const STEPS: usize = 48;
    (0..=STEPS)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / STEPS as f32;
            center + radius * vec2(a.cos(), a.sin())
        })
        .collect()
}

/// The digit of button `i`'s key: 1 … 9.
fn key_digit(i: usize) -> usize {
    i + 1
}
