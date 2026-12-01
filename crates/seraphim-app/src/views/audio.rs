//! Audio controls (design/audio.md): volume slider · volume dropdown · output dropdown ·
//! mute, in the canvas's bottom-right corner or the Tabular view's Audio bar. On the
//! canvas, the output is linked to its monitor by an S-curve, or shown as a round badge
//! with an activity equalizer when it's another device.
//!
//! Everything applies live; Windows stays the source of truth.

use std::f32::consts::TAU;

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Panel, Pos2, Rect, RectAlign, Response,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use seraphim_core::audio::{self, AudioOutput, AudioState, OutputKind};
use seraphim_core::model::Monitor;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::{Btn, menu_item, popup_frame, truncated};
use crate::{specs, theme};

const SLIDER_W: f32 = 90.0;
/// The volume menu button's width: fits "100 %" and its chevron, so the row doesn't shift
/// as the number changes.
const VOLUME_W: f32 = 92.0;
const OUTPUT_MAX_W: f32 = 190.0;
/// Neutral grey of an unselected link (`.acurve path`).
const LINK_GREY: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);
const ARROW_GREY: Color32 = Color32::from_rgb(0x6a, 0x6a, 0x6a);

/// Where the controls ended up.
pub struct Placed {
    /// Left edge of the whole row.
    pub left: f32,
}

/// Lays out the controls right-aligned in `rect` (one button row high).
pub fn controls(
    ui: &mut Ui,
    app: &SeraphimApp,
    state: &AudioState,
    rect: Rect,
    out: &mut Vec<Command>,
) -> Placed {
    let row = ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = theme::BUTTON_GAP;
            // Right to left: mute, output, volume, slider.
            let warn = to_speakerless(app, state);
            if mute_button(ui, app, state, warn).clicked() {
                let (volume, muted) = state.toggle_mute();
                if let Some(v) = volume {
                    out.push(Command::SetVolume(v));
                }
                out.push(Command::SetMute(muted));
            }

            // Narrow canvas: drop the slider first, then the volume menu, so the row
            // never runs into the Pixels / Physical button.
            let room = rect.width();
            output_dropdown(ui, app, state, out);
            if room >= 330.0 {
                volume_dropdown(ui, app, state, out);
            }
            if room >= 450.0
                && let Some(v) = slider(ui, state.volume, state.muted, &app.i18n.t("volume-tip"))
            {
                // Moving the volume while muted unmutes, as Windows' own slider does.
                if state.muted {
                    out.push(Command::SetMute(false));
                }
                out.push(Command::SetVolume(v));
            }
        },
    );
    Placed {
        left: row.response.rect.left(),
    }
}

/// The mute button, showing the sound's state: solid red with the muted speaker when
/// muted (or at 0 %), the equalizer while something plays, the speaker otherwise.
fn mute_button(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, warn: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(theme::BUTTON_H), Sense::click());
    let silenced = state.is_silenced();
    let hovered = resp.hovered();
    let radius = CornerRadius::same(theme::BUTTON_RADIUS);
    let p = ui.painter();
    if silenced {
        let fill = if hovered {
            theme::DANGER.gamma_multiply(0.9)
        } else {
            theme::DANGER
        };
        p.rect_filled(rect, radius, fill);
    } else {
        p.rect_filled(
            rect,
            radius,
            if hovered { theme::HOVER } else { theme::BG3 },
        );
        p.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, theme::LINE),
            StrokeKind::Inside,
        );
    }
    let fg = if silenced {
        Color32::WHITE
    } else if warn {
        theme::WARNING_ORANGE
    } else {
        theme::TEXT
    };
    if silenced {
        Icon::VolumeMute.paint(
            ui,
            Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON)),
            fg,
        );
    } else if state.playing {
        let time = ui.input(|i| i.time);
        equalizer(ui.painter(), rect.center(), fg, true, time);
    } else {
        Icon::VolumeUp.paint(
            ui,
            Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON)),
            fg,
        );
    }
    let tip = if silenced {
        app.i18n.t("unmute-tip")
    } else {
        app.i18n.t("mute-tip")
    };
    let tip = if warn {
        format!("{tip}\n{}", app.i18n.t("speakerless-tip"))
    } else {
        tip
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

/// The volume slider (`.vsl`): drag or click to set; ← → / ↑ ↓ step 1 %, Shift 10 %.
/// Dimmed while muted, and still works then (the caller unmutes).
fn slider(ui: &mut Ui, volume: f32, dimmed: bool, tip: &str) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(SLIDER_W + 12.0, theme::BUTTON_H),
        Sense::click_and_drag(),
    );
    let track = Rect::from_center_size(rect.center(), vec2(SLIDER_W, 4.0));
    let a = if dimmed { theme::DISABLED_ALPHA } else { 1.0 };
    let p = ui.painter();
    p.rect_filled(
        track,
        CornerRadius::same(2),
        Color32::from_rgb(0x45, 0x45, 0x45).gamma_multiply(a),
    );
    let x = track.left() + track.width() * volume.clamp(0.0, 1.0);
    p.rect_filled(
        Rect::from_min_max(track.min, pos2(x, track.bottom())),
        CornerRadius::same(2),
        theme::accent().gamma_multiply(a),
    );
    p.circle_filled(
        pos2(x, track.center().y),
        7.0,
        Color32::from_rgb(0xe8, 0xe8, 0xe8).gamma_multiply(a),
    );
    let resp = resp.on_hover_text(tip);
    if resp.clicked() || resp.drag_started() {
        resp.request_focus();
    }
    if let Some(pos) = resp
        .interact_pointer_pos()
        .filter(|_| resp.dragged() || resp.clicked())
    {
        let v = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        return Some((v * 100.0).round() / 100.0);
    }
    if resp.has_focus() {
        keyboard_step(ui, resp.id, volume)
    } else {
        None
    }
}

/// Arrow keys on a focused volume control. Locks the arrows to the widget, or egui
/// would move keyboard focus to the neighbouring widget instead.
fn keyboard_step(ui: &Ui, id: egui::Id, volume: f32) -> Option<f32> {
    use egui::Key;
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
    ui.input(|i| {
        let big = i.modifiers.shift;
        if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp) {
            Some(audio::step(volume, true, big))
        } else if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown) {
            Some(audio::step(volume, false, big))
        } else {
            None
        }
    })
}

/// "65 %" with a menu of 100 % … 0 % in 10 % steps, opening upwards.
fn volume_dropdown(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, out: &mut Vec<Command>) {
    let pct = state.percent();
    let label = app.i18n.t_args("volume-value", &[("pct", pct.into())]);
    let resp = Btn::text(&label)
        .chevron()
        .min_width(VOLUME_W)
        .tip(&app.i18n.t("volume-tip"))
        .show(ui);
    if resp.has_focus()
        && let Some(v) = keyboard_step(ui, resp.id, state.volume)
    {
        out.push(Command::SetVolume(v));
    }
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .align(RectAlign::TOP_END)
        .gap(4.0)
        .width(resp.rect.width())
        .show(|ui| {
            ui.set_width(resp.rect.width());
            for step in (0..=10u8).rev().map(|s| s * 10) {
                let label = app.i18n.t_args("volume-value", &[("pct", step.into())]);
                if menu_item(ui, &label, step == pct).clicked() {
                    // A fade, not a jump; and choosing a level while muted unmutes.
                    if state.muted && step > 0 {
                        out.push(Command::SetMute(false));
                    }
                    out.push(Command::RampVolume(f32::from(step) / 100.0));
                    ui.close();
                }
            }
        });
}

/// The output dropdown: the default output's icon and name; the menu groups monitors and
/// other devices, opening upwards and right-aligned.
fn output_dropdown(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, out: &mut Vec<Command>) {
    let monitors = app.monitors();
    let current = state.default_output();
    let (icon, label) = current.map_or((Icon::VolumeUp, String::new()), |o| {
        (kind_icon(o.kind), output_title(o, monitors))
    });
    let resp = output_button(ui, icon, &label, &app.i18n.t("output-tip"));

    // As wide as the longest name or line under it, at least the button's width.
    let names: Vec<String> = state
        .outputs
        .iter()
        .flat_map(|o| [output_title(o, monitors), output_subtitle(app, o, monitors)])
        .collect();
    let width =
        crate::widgets::choice_menu_width(ui, names.iter().map(String::as_str), resp.rect.width());
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .align(RectAlign::TOP_END)
        .gap(4.0)
        .width(width)
        .show(|ui| {
            ui.set_width(width);
            let (mons, others): (Vec<&AudioOutput>, Vec<&AudioOutput>) = state
                .outputs
                .iter()
                .partition(|o| audio::monitor_for(o, monitors).is_some());
            for (heading, group) in [
                (app.i18n.t("out-monitors"), mons),
                (app.i18n.t("out-others"), others),
            ] {
                if group.is_empty() {
                    continue;
                }
                menu_heading(ui, &heading);
                for o in group {
                    let selected = state.default_id.as_deref() == Some(o.id.as_str());
                    let sub = output_subtitle(app, o, monitors);
                    if output_item(
                        ui,
                        kind_icon(o.kind),
                        &output_title(o, monitors),
                        &sub,
                        selected,
                    )
                    .clicked()
                    {
                        if !selected {
                            out.push(Command::SetOutput(o.id.clone()));
                        }
                        ui.close();
                    }
                }
            }
        });
}

fn output_button(ui: &mut Ui, icon: Icon, label: &str, tip: &str) -> Response {
    let text_max = OUTPUT_MAX_W
        - 2.0 * theme::BUTTON_PAD_X
        - theme::ICON
        - theme::ICON_SMALL
        - 2.0 * theme::BUTTON_GAP;
    let g = truncated(ui, label, theme::body(), theme::TEXT, text_max);
    // Always the same width, so switching outputs doesn't move the row.
    let (rect, resp) = ui.allocate_exact_size(vec2(OUTPUT_MAX_W, theme::BUTTON_H), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() {
        theme::HOVER
    } else {
        theme::BG3
    };
    let radius = CornerRadius::same(theme::BUTTON_RADIUS);
    p.rect_filled(rect, radius, fill);
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, theme::LINE),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + theme::BUTTON_PAD_X;
    icon.paint(
        ui,
        Rect::from_min_size(
            pos2(x, rect.center().y - theme::ICON / 2.0),
            Vec2::splat(theme::ICON),
        ),
        theme::TEXT,
    );
    x += theme::ICON + theme::BUTTON_GAP;
    let elided = g.elided;
    ui.painter()
        .galley(pos2(x, rect.center().y - g.size().y / 2.0), g, theme::TEXT);
    let chev = Rect::from_center_size(
        pos2(rect.right() - theme::BUTTON_PAD_X - 7.0, rect.center().y),
        Vec2::splat(theme::ICON_SMALL),
    );
    Icon::ChevronDown.paint(ui, chev, theme::TEXT3);
    if elided {
        resp.on_hover_text(label)
    } else {
        resp.on_hover_text(tip)
    }
}

fn menu_heading(ui: &mut Ui, text: &str) {
    let g = ui.painter().layout_no_wrap(
        text.to_uppercase(),
        egui::FontId::new(10.0, theme::semibold()),
        theme::TEXT3,
    );
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    ui.painter().galley(
        pos2(r.left() + 8.0, r.bottom() - g.size().y - 4.0),
        g,
        theme::TEXT3,
    );
}

/// A two-line menu row: check · icon · title over a grey subtitle.
fn output_item(ui: &mut Ui, icon: Icon, title: &str, sub: &str, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    if resp.hovered() || selected {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            if resp.hovered() {
                theme::LINE
            } else {
                Color32::from_rgb(0x30, 0x30, 0x30)
            },
        );
    }
    if selected {
        Icon::Checkmark.paint(
            ui,
            Rect::from_center_size(
                pos2(rect.left() + 14.0, rect.center().y),
                Vec2::splat(theme::ICON_SMALL),
            ),
            theme::accent(),
        );
    }
    let ir = Rect::from_center_size(pos2(rect.left() + 38.0, rect.center().y), Vec2::splat(16.0));
    icon.paint(ui, ir, theme::accent());
    let left = ir.right() + 12.0;
    let w = rect.right() - left - 8.0;
    let tg = truncated(ui, title, theme::body(), theme::TEXT, w);
    let sg = truncated(ui, sub, egui::FontId::proportional(11.0), theme::TEXT3, w);
    ui.painter()
        .galley(pos2(left, rect.top() + 5.0), tg, theme::TEXT);
    ui.painter()
        .galley(pos2(left, rect.top() + 23.0), sg, theme::TEXT3);
    resp
}

fn kind_icon(k: OutputKind) -> Icon {
    match k {
        OutputKind::Display => Icon::Screen,
        OutputKind::Speakers => Icon::AudioConsole,
        OutputKind::Headphones => Icon::Headphones,
        OutputKind::Bluetooth => Icon::Bluetooth,
        OutputKind::Other => Icon::VolumeUp,
    }
}

/// "1 · Left Dell" for a monitor; the device's own name otherwise.
fn output_title(o: &AudioOutput, monitors: &[Monitor]) -> String {
    if let Some(m) = audio::monitor_for(o, monitors) {
        return format!("{} · {}", m.number, specs::title(m));
    }
    match o.kind {
        // Bluetooth endpoints describe themselves as "Headphones"; the device name is
        // what people recognise.
        OutputKind::Bluetooth if !o.adapter.is_empty() => strip_bt(&o.adapter),
        _ if !o.name.is_empty() => o.name.clone(),
        _ => o.friendly.clone(),
    }
}

fn output_subtitle(app: &SeraphimApp, o: &AudioOutput, monitors: &[Monitor]) -> String {
    if let Some(m) = audio::monitor_for(o, monitors) {
        return format!(
            "{} · {}",
            app.i18n.t("monitor-speakers"),
            specs::output_label(&app.i18n, m.output)
        );
    }
    match o.kind {
        OutputKind::Bluetooth => app.i18n.t("bluetooth"),
        _ => o.adapter.clone(),
    }
}

/// "WH-1000XM5 Stereo Bluetooth" → "WH-1000XM5".
fn strip_bt(s: &str) -> String {
    let mut out = s.trim();
    for suffix in [
        " Hands-Free AG Audio",
        " Hands-Free",
        " Bluetooth",
        " Stereo",
    ] {
        out = out.strip_suffix(suffix).unwrap_or(out).trim();
    }
    out.to_owned()
}

/// The link from the output monitor's tile to the mute button: an S-curve, drawn behind
/// the tiles; [`link_arrow`] adds the arrowhead on top afterwards. Only a monitor output
/// gets one: any other device has no cable.
/// `warn`: the output is a monitor without speakers; the cable is the warning colour.
pub fn link(ui: &Ui, state: &AudioState, tile: Rect, mute: Rect, selected: bool, warn: bool) {
    let p = ui.painter();
    let top = pos2(mute.center().x, mute.top());
    let start = dot_pos(tile);
    if top.y <= start.y + 10.0 {
        return;
    }
    let stroke = match (warn, selected) {
        (true, _) => Stroke::new(2.5, theme::WARNING_ORANGE),
        (false, true) => Stroke::new(2.5, theme::accent()),
        (false, false) => Stroke::new(2.0, LINK_GREY),
    };
    draw_path(p, s_curve(start, top), stroke, state.is_silenced());
}

/// The closed arrowhead where the S-curve meets the output monitor's tile, drawn above
/// the tiles.
pub fn link_arrow(ui: &Ui, tile: Rect, selected: bool, warn: bool) {
    let color = match (warn, selected) {
        (true, _) => theme::WARNING_ORANGE,
        (false, true) => theme::accent(),
        (false, false) => ARROW_GREY,
    };
    ui.painter().add(Shape::convex_polygon(
        arrowhead(dot_pos(tile), 0.0),
        color,
        Stroke::NONE,
    ));
}

/// A closed arrowhead pointing up into the tile, its tip on the tile's bottom edge;
/// `grow` enlarges it evenly (for the halo).
fn arrowhead(tip: Pos2, grow: f32) -> Vec<Pos2> {
    const W: f32 = 12.0;
    const H: f32 = 10.0;
    vec![
        pos2(tip.x, tip.y - grow),
        pos2(tip.x + W / 2.0 + grow, tip.y + H + grow * 0.6),
        pos2(tip.x - W / 2.0 - grow, tip.y + H + grow * 0.6),
    ]
}

/// Just in from the tile's bottom-right corner.
fn dot_pos(tile: Rect) -> Pos2 {
    let inset = (tile.width() * 0.1).clamp(14.0, 56.0);
    pos2(tile.right() - inset, tile.bottom())
}

fn draw_path(p: &egui::Painter, pts: Vec<Pos2>, stroke: Stroke, dashed: bool) {
    if dashed {
        p.extend(Shape::dashed_line(&pts, stroke, 5.0, 5.0));
    } else {
        p.add(Shape::line(pts, stroke));
    }
}

/// Down from `a`, across, and down into `b`, with rounded corners.
pub(crate) fn s_curve(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let mid = a.y + (b.y - a.y) * 0.55;
    let dx = b.x - a.x;
    if dx.abs() < 2.0 {
        return vec![a, b];
    }
    let r = 36.0f32
        .min(dx.abs() / 2.0)
        .min(mid - a.y)
        .min(b.y - mid)
        .max(0.0);
    let sx = dx.signum();
    let mut pts = vec![a];
    arc(&mut pts, pos2(a.x + sx * r, mid - r), r, sx, true);
    arc(&mut pts, pos2(b.x - sx * r, mid + r), r, sx, false);
    pts.push(b);
    pts
}

/// Quarter circle around `c`. First corner turns from going down to going sideways;
/// the second from sideways to down.
fn arc(pts: &mut Vec<Pos2>, c: Pos2, r: f32, sx: f32, first: bool) {
    const N: usize = 10;
    for i in 0..=N {
        let t = i as f32 / N as f32 * TAU / 4.0;
        let (x, y) = if first {
            (c.x - sx * r * t.cos(), c.y + r * t.sin())
        } else {
            (c.x + sx * r * t.sin(), c.y - r * t.cos())
        };
        pts.push(pos2(x, y));
    }
}

/// Four bars growing and shrinking from their middle while something plays; flat dots
/// when silent. Decorative: not real levels.
pub fn equalizer(p: &egui::Painter, center: Pos2, color: Color32, playing: bool, time: f64) {
    const W: f32 = 3.5;
    const GAP: f32 = 3.0;
    const MAX: f32 = 18.0;
    const PERIODS: [f64; 4] = [0.7, 1.1, 0.8, 1.0];
    const PHASES: [f64; 4] = [0.0, 0.3, 0.5, 0.15];
    let total = 4.0 * W + 3.0 * GAP;
    for (i, (period, phase)) in PERIODS.iter().zip(PHASES).enumerate() {
        let h = if playing {
            let s = ((time / period + phase) * std::f64::consts::TAU).sin() * 0.5 + 0.5;
            MAX * (0.35 + 0.65 * s as f32)
        } else {
            W
        };
        let x = center.x - total / 2.0 + i as f32 * (W + GAP) + W / 2.0;
        p.rect_filled(
            Rect::from_center_size(pos2(x, center.y), vec2(W, h)),
            CornerRadius::same(1),
            color,
        );
    }
}

/// "AUDIO" in caps, ending 12 px left of `right`, centred on `center_y`.
pub fn label(ui: &Ui, app: &SeraphimApp, right: f32, center_y: f32) {
    let g = ui.painter().layout_no_wrap(
        app.i18n.t("audio").to_uppercase(),
        theme::label_caps(),
        theme::TEXT3,
    );
    let x = right - 12.0 - g.size().x;
    ui.painter()
        .galley(pos2(x, center_y - g.size().y / 2.0), g, theme::TEXT3);
}

/// Whether sound goes to a monitor that says it takes no audio (no speakers): the link
/// and the mute button turn the warning colour.
pub fn to_speakerless(app: &SeraphimApp, state: &AudioState) -> bool {
    state
        .default_output()
        .and_then(|o| seraphim_core::audio::monitor_for(o, app.monitors()))
        .is_some_and(seraphim_core::audio::takes_no_audio)
}

/// The Tabular view's Audio bar, above the bottom bar.
pub fn bar(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, out: &mut Vec<Command>) {
    Panel::bottom("audio_bar")
        .exact_size(52.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::BG2)
                .inner_margin(Margin::symmetric(12, 0)),
        )
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let placed = controls(ui, app, state, rect, out);
            label(ui, app, placed.left, rect.center().y);
        });
}

/// The Sound cell for one monitor in the Tabular view.
pub fn sound_cell(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, m: &Monitor, time: f64) {
    let (r, resp) = ui.allocate_exact_size(vec2(44.0, 64.0), Sense::hover());
    let monitors = std::slice::from_ref(m);
    let is_output = state
        .default_output()
        .is_some_and(|o| audio::monitor_for(o, monitors).is_some());
    if is_output {
        if state.muted {
            Icon::VolumeMute.paint(
                ui,
                Rect::from_center_size(r.center(), Vec2::splat(16.0)),
                theme::accent(),
            );
        } else {
            equalizer(
                ui.painter(),
                r.center(),
                theme::accent(),
                state.playing,
                time,
            );
        }
        resp.on_hover_text(app.i18n.t("monitor-output-tip"));
    } else if audio::monitor_has_output(m, &state.outputs) {
        Icon::VolumeMute.paint(
            ui,
            Rect::from_center_size(r.center(), Vec2::splat(16.0)),
            theme::TEXT3,
        );
        resp.on_hover_text(app.i18n.t("monitor-has-speakers-tip"));
    }
}
