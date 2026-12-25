//! Audio controls: volume · output dropdown ·
//! mute, in the canvas's bottom-right corner or the Table view's Audio bar. On the
//! canvas, the output is linked to its monitor by an S-curve, or shown as a round badge
//! with an activity equalizer when it's another device.
//!
//! Design notes: git history, `design/audio.md` at 7dfb656.
//!
//! Everything applies live; Windows stays the source of truth.

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Panel, Pos2, Rect, RectAlign, Response,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use seraphim_core::audio::{self, AudioOutput, AudioState, OutputKind};
use seraphim_core::model::Monitor;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::{popup_frame, truncated};
use crate::{specs, theme};

/// The volume's width: fits "100 %", so the row doesn't shift
/// as the number changes.
pub(crate) const VOLUME_W: f32 = 70.0;
const OUTPUT_MAX_W: f32 = 190.0;
/// Neutral grey of an unselected link (`.acurve path`).
const LINK_GREY: Color32 = Color32::from_rgb(0x6a, 0x6a, 0x6a);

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
            // Right to left: mute, the volume, the output (left to right: the output,
            // the volume, mute). Mute and unmute fade.
            let warn = to_speakerless(app, state);
            // Off at the projector, it comes back with the blackout, not from here.
            if mute_button(ui, app, state, warn).clicked() && !app.projector_silences_sound() {
                out.push(Command::FadeMute(!state.is_silenced()));
            }
            // Narrow canvas: the volume goes first, then the output, so the row never
            // runs past its rectangle (into the Pixels / Physical button).
            let gap = theme::BUTTON_GAP;
            let with_output = theme::BUTTON_H + gap + OUTPUT_MAX_W;
            let with_volume = with_output + gap + VOLUME_W;
            if rect.width() >= with_volume {
                volume_field(ui, app, state, out);
            }
            if rect.width() >= with_output {
                output_dropdown(ui, app, state, out);
            }
        },
    );
    Placed {
        left: row.response.rect.left(),
    }
}

/// The mute button, showing the sound's state: solid red with the muted speaker when
/// muted (or at 0 %, or the output is a projector in A/V mute), the equalizer while something plays, the speaker otherwise.
fn mute_button(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, warn: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(theme::BUTTON_H), Sense::click());
    let at_projector = app.projector_silences_sound();
    let silenced = state.is_silenced() || at_projector;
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
    let tip = if at_projector {
        app.i18n.t("projector-silent-tip")
    } else if silenced {
        app.i18n.t("unmute-tip")
    } else {
        app.i18n.t("mute-tip")
    };
    let tip = if warn {
        format!("{tip}\n{}", app.i18n.t("speakerless-tip"))
    } else {
        tip
    };
    let resp = resp.on_hover_text(tip);
    if at_projector {
        resp
    } else {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// The volume: drag it or type it. Mute sits right next to it, where its cable starts.
fn volume_field(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, out: &mut Vec<Command>) {
    let pct = if state.is_silenced() {
        0
    } else {
        u32::from(state.percent())
    };
    let set = crate::widgets::volume_field(
        ui,
        pct,
        0..=100,
        VOLUME_W,
        &app.i18n.t("volume-tip"),
        &|p| app.i18n.t_args("volume-value", &[("pct", p.into())]),
    );
    let Some(v) = set else {
        return;
    };
    if state.muted && v > 0 {
        out.push(Command::SetMute(false));
    }
    out.push(Command::SetVolume(v as f32 / 100.0));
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
            crate::widgets::menu_scroll(ui, 0.0, |ui| {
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

/// What the arrow takes at the right of a header under the tile, which keeps clear of it.
pub const ARROW_ROOM: f32 = 26.0;

/// Where the link's arrow points, on `tile`'s bottom edge near its right end: with the
/// header under the tile (`header_below`), in the [`ARROW_ROOM`] beside that.
pub fn arrow_tip(tile: Rect, header_below: bool) -> Pos2 {
    let inset = if header_below {
        ARROW_ROOM / 2.0
    } else {
        (tile.width() * 0.1).clamp(14.0, 56.0)
    };
    pos2(tile.right() - inset, tile.bottom() + 2.0)
}

/// The link from the mute button to the output monitor's tile, at `tip`: up from the
/// button, level under the tiles' labels and straight up to the tile, with smooth corners;
/// [`link_arrow`] adds the arrowhead on top afterwards. Only a monitor output gets one:
/// any other device has no cable.
/// `warn`: the output is a monitor without speakers; the cable is the warning colour.
pub fn link(ui: &Ui, silenced: bool, tip: Pos2, mute: Rect, selected: bool, warn: bool) {
    let from = pos2(mute.center().x, mute.top());
    if from.y <= tip.y + 10.0 {
        return;
    }
    let points = s_curve(tip, from);
    let stroke = link_stroke(selected, warn);
    if silenced {
        ui.painter()
            .extend(Shape::dashed_line(&points, stroke, 5.0, 5.0));
    } else {
        ui.painter().add(Shape::line(points, stroke));
    }
}

/// How far above the mute button the link runs level, points.
pub const LINK_RISE: f32 = 48.0;

/// Down from `a`, across [`LINK_RISE`] above `b`, and down into it, with smooth corners.
fn s_curve(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let mid = b.y - LINK_RISE.min((b.y - a.y) / 2.0);
    let dx = b.x - a.x;
    if dx.abs() < 2.0 {
        return vec![a, b];
    }
    let size = LINK_RISE
        .min(dx.abs() / 2.0)
        .min(mid - a.y)
        .min(b.y - mid)
        .max(0.0);
    let across = vec2(dx.signum(), 0.0);
    let mut pts = vec![a];
    smooth_corner(&mut pts, pos2(a.x, mid), Vec2::UP, across, size);
    smooth_corner(&mut pts, pos2(b.x, mid), -across, Vec2::DOWN, size);
    pts.push(b);
    pts
}

/// Adds the corner at `at` to `pts`, taking `size` of each side: from the one towards `from`
/// to the one towards `to` (unit vectors, square to each other). The continuous corner of
/// Apple's devices: it bends more and more towards its middle, where a circle's arc would
/// start to turn at once.
fn smooth_corner(pts: &mut Vec<Pos2>, at: Pos2, from: Vec2, to: Vec2, size: f32) {
    /// How much of each side it takes, for a radius of 1.
    const EXTENT: f32 = 1.528_665;
    /// Its three cubic curves for a radius of 1, as distances from the corner along the
    /// side it comes from and the one it leaves by.
    const CURVES: [[(f32, f32); 4]; 3] = [
        [
            (EXTENT, 0.0),
            (1.088_493, 0.0),
            (0.868_407, 0.0),
            (0.631_494, 0.074_911),
        ],
        [
            (0.631_494, 0.074_911),
            (0.372_824, 0.169_060),
            (0.169_060, 0.372_824),
            (0.074_911, 0.631_494),
        ],
        [
            (0.074_911, 0.631_494),
            (0.0, 0.868_407),
            (0.0, 1.088_493),
            (0.0, EXTENT),
        ],
    ];
    const STEPS: u8 = 10;
    let r = size / EXTENT;
    for curve in CURVES {
        let curve = egui::epaint::CubicBezierShape::from_points_stroke(
            curve.map(|(back, on)| at + r * (back * from + on * to)),
            false,
            Color32::TRANSPARENT,
            Stroke::NONE,
        );
        pts.extend((0..=STEPS).map(|i| curve.sample(f32::from(i) / f32::from(STEPS))));
    }
}

/// The link's line: the warning colour, the accent while its display is selected, else
/// grey.
fn link_stroke(selected: bool, warn: bool) -> Stroke {
    match (warn, selected) {
        (true, _) => Stroke::new(2.5, theme::WARNING_ORANGE),
        (false, true) => Stroke::new(2.5, theme::accent()),
        (false, false) => Stroke::new(2.0, LINK_GREY),
    }
}

/// The open arrowhead where the link meets the output monitor's tile, drawn above the
/// tiles.
pub fn link_arrow(ui: &Ui, tip: Pos2, selected: bool, warn: bool) {
    /// Half its width, and its height, points.
    const HALF: f32 = 6.5;
    const HEIGHT: f32 = 7.5;
    ui.painter().add(Shape::line(
        vec![tip + vec2(-HALF, HEIGHT), tip, tip + vec2(HALF, HEIGHT)],
        link_stroke(selected, warn),
    ));
}

/// How often the moving bars are drawn again while something plays: smooth enough for
/// decoration, half the redraws of 30 fps.
pub const EQUALIZER_FRAME: std::time::Duration = std::time::Duration::from_millis(66);

/// Six thin bars growing and shrinking from their middle while something plays, a wave
/// passing across them left to right; flat dots when silent. Decorative, not real
/// levels: one sine per bar.
pub fn equalizer(p: &egui::Painter, center: Pos2, color: Color32, playing: bool, time: f64) {
    equalizer_sized(p, center, color, playing, time, 1.0);
}

/// [`equalizer`] at half its size, moving: a popup's row marker for the track playing.
pub fn equalizer_small(p: &egui::Painter, center: Pos2, color: Color32, time: f64) {
    /// Half the bars' size: about the width of a row's 11 px marker.
    const HALF: f32 = 0.5;
    equalizer_sized(p, center, color, true, time, HALF);
}

/// [`equalizer`] at `scale` of its size.
fn equalizer_sized(
    p: &egui::Painter,
    center: Pos2,
    color: Color32,
    playing: bool,
    time: f64,
    scale: f32,
) {
    /// Bars, their width and the gap between them: 23 px across.
    const BARS: usize = 6;
    /// The tallest a bar gets, px; the shortest is [`LOW`] of it.
    const MAX: f32 = 18.0;
    const LOW: f32 = 0.3;
    let (w, gap, max) = (2.0 * scale, 2.2 * scale, MAX * scale);
    /// One wave's time, seconds, and how far behind its left neighbour each bar is
    /// (a share of the wave): the ripple moves left to right.
    const PERIOD: f64 = 1.1;
    const STEP: f64 = 0.14;
    let total = BARS as f32 * w + (BARS - 1) as f32 * gap;
    for i in 0..BARS {
        let h = if playing {
            let s = ((time / PERIOD - i as f64 * STEP) * std::f64::consts::TAU).sin() * 0.5 + 0.5;
            max * (LOW + (1.0 - LOW) * s as f32)
        } else {
            w
        };
        let x = center.x - total / 2.0 + i as f32 * (w + gap) + w / 2.0;
        p.rect_filled(
            Rect::from_center_size(pos2(x, center.y), vec2(w, h)),
            CornerRadius::same(1),
            color,
        );
    }
}

/// "AUDIO" in caps, ending 12 px left of `right`, centred on `center_y`; left out when it
/// would start left of `min_left`.
pub fn label(ui: &Ui, app: &SeraphimApp, right: f32, min_left: f32, center_y: f32) {
    let g = ui.painter().layout_no_wrap(
        app.i18n.t("audio").to_uppercase(),
        theme::label_caps(),
        theme::TEXT3,
    );
    let x = right - 12.0 - g.size().x;
    if x < min_left {
        return;
    }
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

/// The Tabular view's Audio bar, above the bottom bar: the panic button at its left (none
/// while there's no monitor), at its right the sound's controls when Windows has an output.
pub fn bar(ui: &mut Ui, app: &SeraphimApp, state: Option<&AudioState>, out: &mut Vec<Command>) {
    Panel::bottom("audio_bar")
        .exact_size(52.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::BG2)
                .inner_margin(Margin::symmetric(BAR_MARGIN, 0)),
        )
        .show(ui, |ui| {
            let mut rect = ui.max_rect();
            if !app.monitors().is_empty() {
                let at = Rect::from_min_size(
                    pos2(rect.left(), rect.center().y - theme::BUTTON_H / 2.0),
                    Vec2::splat(theme::BUTTON_H),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
                    super::canvas::panic_button(ui, app, out);
                });
                rect.min.x = at.right() + theme::BUTTON_GAP;
            }
            if let Some(state) = state {
                let placed = controls(ui, app, state, rect, out);
                label(ui, app, placed.left, rect.left(), rect.center().y);
            }
        });
}

/// The Audio bar's padding at each end, points: what floats over the table's bottom corners
/// lines up with its first and last buttons.
pub const BAR_MARGIN: i8 = 12;

/// The Sound cell for one monitor in the Table view.
pub fn sound_cell(ui: &mut Ui, app: &SeraphimApp, state: &AudioState, m: &Monitor, time: f64) {
    // As tall as the row, so its icon sits centered on it.
    let (r, resp) = ui.allocate_exact_size(vec2(44.0, ui.available_height()), Sense::hover());
    let monitors = std::slice::from_ref(m);
    let is_output = state
        .default_output()
        .is_some_and(|o| audio::monitor_for(o, monitors).is_some());
    if is_output {
        if state.muted || app.projector_silences_sound() {
            Icon::VolumeMute.paint(
                ui,
                Rect::from_center_size(r.center(), Vec2::splat(16.0)),
                theme::accent(),
            );
        } else if state.playing {
            equalizer(ui.painter(), r.center(), theme::accent(), true, time);
        } else {
            // No sound: the plain icon, as the mute button has it.
            Icon::VolumeUp.paint(
                ui,
                Rect::from_center_size(r.center(), Vec2::splat(16.0)),
                theme::accent(),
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
