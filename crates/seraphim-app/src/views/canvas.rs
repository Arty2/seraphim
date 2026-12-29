//! The Graphical canvas (mockup `.canvas`): monitors drawn to scale on a dot grid,
//! touching as they do on the desktop, each with a header (number, primary marker, title,
//! subtitle) and spec lines above, below or inside the tile, wherever its neighbours
//! leave room (inside when previews are off). The panic button sits in the
//! bottom-left corner, Pixels / Physical top left, the Inspector's
//! toggle top right (by the Inspector). Each box
//! shows the monitor's live preview while Preview is on.

use std::collections::HashMap;

use egui::emath::GuiRounding as _;
use egui::{
    Align2, CentralPanel, Color32, CornerRadius, Frame, Id, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use seraphim_core::layout::{self, Bands, Labels, RectF, Slot};
use seraphim_core::model::{IRect, Monitor, MonitorKey};
use seraphim_core::remote::devices::Reached;
use seraphim_core::settings::{CanvasUnits, MeasureUnits};
use seraphim_core::virtuals::VirtualScreen;

use crate::app::{Command, Displays, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::{Btn, truncated};
use crate::{previews, specs, theme, views};

const GRID: f32 = 16.0;
pub(super) const HEADER_H: f32 = 34.0;
pub(super) const HEADER_GAP: f32 = 6.0;
const SPEC_LINE_H: f32 = 17.0;
pub(super) const SPEC_GAP: f32 = 7.0;
/// Below this tile width the header collapses to the number badge (tooltip has the name).
const COMPACT_W: f32 = 110.0;
/// Fill of a monitor box while there's no live preview.
pub(super) const BOX_FILL: egui::Color32 = egui::Color32::from_rgb(0x26, 0x26, 0x2a);

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    CentralPanel::no_frame()
        .frame(Frame::new().fill(theme::CANVAS))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            dot_grid(ui, rect);

            let message = match &app.displays {
                Displays::Reading => Some(app.i18n.t("canvas-reading")),
                Displays::Failed(e) => Some(
                    app.i18n
                        .t_args("canvas-error", &[("error", e.clone().into())]),
                ),
                Displays::Ready(m) if m.is_empty() => Some(app.i18n.t("canvas-none")),
                Displays::Ready(_) => None,
            };
            match message {
                Some(text) => {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        text,
                        theme::body(),
                        theme::TEXT3,
                    );
                }
                None => tiles(ui, app, rect, out),
            }
            interactive_hints(ui, app, rect);
            panic_corner(ui, app, rect, out);
            inspector_toggle(ui, app, rect, out);
            units_button(ui, app, rect, out);
        });
}

/// Egui memory key where the canvas leaves each tile's rectangle, by display name.
pub const TILE_RECTS_KEY: &str = "canvas_tile_rects";

/// How far the canvas's corner buttons sit in from its sides and bottom: as far as the
/// Inspector's content from its sides.
pub const CORNER: f32 = crate::views::inspector::HEADER_INSET;
/// How far its top corner buttons sit down from its top: as the Inspector's number
/// square and the soundboard's first button.
const CORNER_TOP: f32 = CORNER;

/// The Inspector's toggle, top right of the canvas (by the Inspector).
fn inspector_toggle(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let at = Rect::from_min_size(
        pos2(
            rect.right() - CORNER - theme::BUTTON_H,
            rect.top() + CORNER_TOP,
        ),
        vec2(theme::BUTTON_H, theme::BUTTON_H),
    );
    inspector_button(ui, app, at, out);
}

/// The Inspector's toggle at `at`, lit while it's open (the canvas's top right, the
/// table's bottom right).
pub(super) fn inspector_button(ui: &mut Ui, app: &SeraphimApp, at: Rect, out: &mut Vec<Command>) {
    let on = app.settings.ui.inspector_open();
    let tip = crate::dialogs::settings::tip_with_keys(
        app,
        &app.i18n.t("inspector-tip"),
        seraphim_core::keymap::Action::Inspector,
    );
    let clicked = ui
        .scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
            // Open: the icon that closes it.
            Btn::icon(if on {
                Icon::RightPanelClose
            } else {
                Icon::RightPanelOpen
            })
            .on(on)
            .tip(&tip)
            .show(ui)
            .clicked()
        })
        .inner;
    if clicked {
        out.push(Command::ToggleInspector);
    }
}

/// The panic button, bottom left of the canvas (none while there's no monitor).
fn panic_corner(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    if app.monitors().is_empty() {
        return;
    }
    let at = Rect::from_min_size(
        pos2(
            rect.left() + CORNER,
            rect.bottom() - CORNER - theme::BUTTON_H,
        ),
        vec2(theme::BUTTON_H, theme::BUTTON_H),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
        panic_button(ui, app, out);
    });
}

/// The Show panel's toggle where `ui` places it (the soundboard's top): opens the panel for the selected monitor (or the primary when
/// none is selected); lit while it's open.
pub(crate) fn show_button(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let open = app.pattern_window.is_some();
    let r = Btn::icon(Icon::FitToScreen)
        .on(open)
        .tip(&app.i18n.t("show-button-tip"))
        .show(ui);
    if r.clicked() {
        out.push(Command::OpenPatternWindow(show_toggle(app)));
    }
}

/// The panic button where `ui` places it (the canvas's bottom-left corner, the Show
/// panel's top row, the Tabular view's Audio bar): the warning hexagon, solid red while on. A click fades the audience screens
/// (or every screen) to black and mutes the sound; a double-click switches at once; with
/// Shift, the screens only.
pub(crate) fn panic_button(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let any_audience = app.monitors().iter().any(|m| app.is_audience(&m.key));
    let on = app.panic_on();
    let tip = crate::dialogs::settings::tip_with_keys(
        app,
        &app.i18n.t(match (on, any_audience) {
            (true, _) => "panic-off-tip",
            (false, true) => "panic-audience-tip",
            (false, false) => "panic-all-tip",
        }),
        seraphim_core::keymap::Action::Panic,
    );
    // On: solid red, as the audio row's Mute when muted.
    let kind = if on {
        crate::widgets::Kind::Danger
    } else {
        crate::widgets::Kind::Normal
    };
    let resp = crate::widgets::Btn::icon(Icon::CubeView)
        .kind(kind)
        .tip(&tip)
        .show(ui);
    // A click fades; a double-click switches at once. With Shift, the screens only:
    // the sound stays as it is (Shift as it was at the click, as the single click is
    // told later).
    use crate::widgets::Clicks;
    let shift_id = resp.id.with("shift");
    if resp.clicked() {
        let shift = ui.input(|i| i.modifiers.shift);
        ui.ctx().data_mut(|d| d.insert_temp(shift_id, shift));
    }
    let shift = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(shift_id))
        .unwrap_or(false);
    match (crate::widgets::single_or_double(ui, &resp), shift) {
        (Some(Clicks::Double), false) => out.push(Command::Panic),
        (Some(Clicks::Single), false) => out.push(Command::FadePanic),
        (Some(Clicks::Double), true) => out.push(Command::PanicScreens(false)),
        (Some(Clicks::Single), true) => out.push(Command::PanicScreens(true)),
        (None, _) => {}
    }
}

/// What the Show button opens: nothing while the panel is open (it closes), else the
/// panel for the selected monitor, or the primary when none is selected.
pub(crate) fn show_toggle(app: &SeraphimApp) -> Option<MonitorKey> {
    if app.pattern_window.is_some() {
        return None;
    }
    app.selected.clone().or_else(|| {
        app.monitors()
            .iter()
            .find(|m| m.primary)
            .map(|m| m.key.clone())
    })
}

/// A tile being dragged on the Pixels canvas: where it started (desktop px) and where
/// the pointer grabbed it.
#[derive(Clone)]
struct Drag {
    key: MonitorKey,
    start: IRect,
    grab: egui::Pos2,
}

fn drag_id() -> Id {
    Id::unique("canvas_drag")
}

/// A disconnected monitor's outline being dragged.
fn gone_drag_id() -> Id {
    Id::unique("canvas_gone_drag")
}

/// How near, in desktop pixels, a dragged monitor snaps to another's edge (0: off).
fn snap_threshold(app: &SeraphimApp, scale: f32) -> i32 {
    if app.settings.canvas.snap {
        (app.settings.canvas.snap_threshold_px as f32 / scale.max(1e-6)).round() as i32
    } else {
        0
    }
}

/// The number of the connected display that `d`, one of the current profile's, duplicates.
fn source_number(app: &SeraphimApp, d: &seraphim_core::profiles::ProfileDisplay) -> Option<u32> {
    app.active_profile()?
        .source_of(d, app.monitors(), app.settings.profiles.match_by)
}

/// The number of the display a disconnected one, by its key, duplicates.
pub(super) fn gone_source(app: &SeraphimApp, key: &MonitorKey) -> Option<u32> {
    let d = (app.active_profile()?.displays.iter()).find(|d| &d.key == key)?;
    source_number(app, d)
}

/// The current profile's duplicates that aren't connected and have no outline of their own:
/// a projector has one ([`disconnected`]).
pub(super) fn gone_duplicates(
    app: &SeraphimApp,
) -> impl Iterator<Item = &seraphim_core::profiles::ProfileDisplay> {
    app.active_profile()
        .into_iter()
        .flat_map(|p| p.disconnected_duplicates(app.monitors(), app.settings.profiles.match_by))
        .filter(|d| app.projector_address(&d.key).is_none())
        .filter(|d| !app.staging.is_forgotten(&d.key) && !app.staging.is_matched(&d.key))
}

/// The current profile's monitors that aren't connected, where it has them beside the
/// connected ones, in the staged setup's coordinates (`shift`: the staged setup's offset
/// from now). Those staged to leave it are gone already; those staged to move in it are
/// where they're going.
pub(crate) fn disconnected(
    app: &SeraphimApp,
    shift: (i32, i32),
) -> Vec<(&seraphim_core::profiles::ProfileDisplay, IRect)> {
    let Some(p) = app.active_profile() else {
        return Vec::new();
    };
    let by = app.settings.profiles.match_by;
    // Anticipated monitors staged to be added sit where the profile will keep them.
    let (ox, oy) = p.offset(app.monitors(), by);
    let staged = app.staging.planned().iter().map(|d| {
        let r = IRect::new(
            d.x + ox,
            d.y + oy,
            i32::try_from(d.mode.width).unwrap_or(i32::MAX),
            i32::try_from(d.mode.height).unwrap_or(i32::MAX),
        );
        (d, r)
    });
    let mut all = p.disconnected(app.monitors(), by);
    // A duplicate has no place of its own. One that's a projector is shown even so, right of
    // everything, for its power button.
    let duplicates = p.disconnected_duplicates(app.monitors(), by);
    for d in duplicates {
        if app.projector_address(&d.key).is_none() {
            continue;
        }
        let rects = || {
            let here = app.monitors().iter().map(|m| m.rect);
            here.chain(all.iter().map(|(_, r)| *r))
        };
        let right = rects().map(|r| r.x + r.w).max().unwrap_or(0);
        let top = rects().map(|r| r.y).min().unwrap_or(0);
        let w = i32::try_from(d.mode.width).unwrap_or(i32::MAX);
        let h = i32::try_from(d.mode.height).unwrap_or(i32::MAX);
        all.push((d, IRect::new(right, top, w, h)));
    }
    all.into_iter()
        .chain(staged)
        // Taken out, or taken over by a monitor now connected: no outline.
        .filter(|(d, _)| !app.staging.is_forgotten(&d.key) && !app.staging.is_matched(&d.key))
        .map(|(d, r)| {
            let moved = app.staging.relocated_by(&d.key);
            // Settings staged for when it connects: its new resolution's size.
            let (d, w, h) = match app.staging.prepared_for(&d.key) {
                Some(e) => (
                    e,
                    i32::try_from(e.mode.width).unwrap_or(r.w),
                    i32::try_from(e.mode.height).unwrap_or(r.h),
                ),
                None => (d, r.w, r.h),
            };
            (
                d,
                IRect::new(r.x + shift.0 + moved.0, r.y + shift.1 + moved.1, w, h),
            )
        })
        .collect()
}

fn tiles(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    // The ruler's clicks on the empty grid: first, so every tile wins over it.
    let ruler_bg = views::measure::background(ui, rect);
    let current = app.monitors();
    // Tiles show the staged setup; what's connected now shows as BEFORE outlines.
    let staged = app.staging.overlay(current);
    let all: &[Monitor] = &staged;
    // Mirroring monitors get no tile of their own: their header floats above the
    // source's, or stands under its labels.
    let monitors: Vec<&Monitor> = all.iter().filter(|m| m.mirror_of.is_none()).collect();
    // (source tile index, index in `all`) of each duplicate whose source has a tile.
    let duplicates: Vec<(usize, usize)> = all
        .iter()
        .enumerate()
        .filter_map(|(di, d)| {
            let n = d.mirror_of?;
            Some((monitors.iter().position(|t| t.number == n)?, di))
        })
        .collect();
    // As those, the setup's duplicates that aren't connected (a projector has an outline).
    let gone_duplicates: Vec<(usize, &seraphim_core::profiles::ProfileDisplay)> =
        gone_duplicates(app)
            .filter_map(|d| {
                let source = source_number(app, d)?;
                Some((monitors.iter().position(|t| t.number == source)?, d))
            })
            .collect();
    let preview = app.settings.ui.preview;
    let pixels = app.settings.ui.canvas_units == CanvasUnits::Pixels;
    // Monitors whose shape or place differs from now (Pixels only).
    let shift = app.staging.shift(current);
    // Where each moved monitor is now, and which monitor it is (its outline is labelled).
    let (before, before_of): (Vec<IRect>, Vec<&Monitor>) = if pixels {
        monitors
            .iter()
            .filter_map(|m| {
                let c = current
                    .iter()
                    .find(|c| c.key == m.key && c.mirror_of.is_none())?;
                let r = IRect::new(c.rect.x + shift.0, c.rect.y + shift.1, c.rect.w, c.rect.h);
                (r != m.rect).then_some((r, *m))
            })
            .unzip()
    } else {
        (Vec::new(), Vec::new())
    };
    // Joined pairs: the following screen drawn its gap away from the leading one, or
    // over it by the overlap, to scale (the desktop has them touching).
    let joined_shift = |m: &Monitor| -> (f64, f64) {
        app.joins
            .iter()
            .filter_map(|j| seraphim_core::join::span(j, all))
            .find(|s| s.slices[1].0 == m.key)
            .map_or((0.0, 0.0), |s| {
                let d = -f64::from(s.overlap_px);
                match s.axis {
                    seraphim_core::join::Axis::Across => (d, 0.0),
                    seraphim_core::join::Axis::Down => (0.0, d),
                }
            })
    };
    // The current profile's monitors that aren't connected, where it has them beside the
    // connected ones, in the staged setup's coordinates as the BEFORE outlines. In
    // Physical units they're placed by that order, at the size their pixels would be at
    // the others' density (a profile keeps no physical size). Those staged to leave it
    // are gone already; those staged to move in it are where they're going.
    let mut gone = disconnected(app, shift);
    // Those just gone show where they were until the delay passes: not here too, found as
    // the profile finds them (their port or serial may differ from what it saved).
    if let Some(p) = app.active_profile().filter(|_| app.grace.held().len() > 0) {
        let with_held: Vec<Monitor> = current.iter().chain(app.grace.held()).cloned().collect();
        let by = app.settings.profiles.match_by;
        let found = seraphim_core::profiles::match_monitors(p, &with_held, by);
        gone.retain(|(d, _)| {
            !found
                .pairs
                .iter()
                .any(|&(i, m)| m >= current.len() && p.displays[i].key == d.key)
        });
    }
    // The only monitor left (with others of the profile disconnected) moves against
    // them: what's staged is the others moving the other way.
    let alone = monitors.len() == 1 && !gone.is_empty();
    // Just disconnected, each still where it was.
    let held: Vec<&Monitor> = app.grace.held().collect();
    let held_at: Vec<IRect> = held
        .iter()
        .map(|m| IRect::new(m.rect.x + shift.0, m.rect.y + shift.1, m.rect.w, m.rect.h))
        .collect();
    // The others stay where they were beside it, though Windows has closed the gap.
    let kept_shift = |m: &Monitor| app.grace.displaced(&m.key);
    // The virtual screens, right of them all.
    let displays: Vec<IRect> = monitors
        .iter()
        .map(|m| {
            let (kx, ky) = kept_shift(m);
            IRect::new(m.rect.x + kx, m.rect.y + ky, m.rect.w, m.rect.h)
        })
        .chain(gone.iter().map(|(_, r)| *r))
        .chain(held_at.iter().copied())
        .collect();
    // One that duplicates a display with a tile stands by it, as Windows' duplicates do.
    let duplicated = |v: &VirtualScreen| {
        let id = v.follows.as_deref()?;
        let source = all.iter().find(|m| m.key.id() == id)?;
        let tile = source.mirror_of.unwrap_or(source.number);
        monitors.iter().position(|t| t.number == tile)
    };
    let virtual_duplicates: Vec<(usize, &VirtualScreen)> = (app.show.virtual_screens.iter())
        .filter_map(|v| Some((duplicated(v)?, v)))
        .collect();
    let virtuals = app.virtual_monitors_where(&displays, |v| duplicated(v).is_none());
    let virtual_tiles: Vec<IRect> = virtuals
        .iter()
        .map(|(v, m)| IRect::new(m.rect.x, m.rect.y, v.tile().0, v.tile().1))
        .collect();
    let (world, max_scale) = match app.settings.ui.canvas_units {
        CanvasUnits::Pixels => (
            monitors
                .iter()
                .map(|m| {
                    let (dx, dy) = joined_shift(m);
                    let (kx, ky) = kept_shift(m);
                    let r = RectF::from(m.rect);
                    RectF::new(r.x + dx + f64::from(kx), r.y + dy + f64::from(ky), r.w, r.h)
                })
                .chain(before.iter().map(|r| RectF::from(*r)))
                .chain(gone.iter().map(|(_, r)| RectF::from(*r)))
                .chain(held_at.iter().map(|r| RectF::from(*r)))
                .chain(virtual_tiles.iter().map(|r| RectF::from(*r)))
                .collect::<Vec<_>>(),
            0.3,
        ),
        CanvasUnits::Physical => {
            // The placeholders after the monitors, as `rects` is split below.
            let input: Vec<_> = monitors
                .iter()
                .map(|m| {
                    let (kx, ky) = kept_shift(m);
                    let r = IRect::new(m.rect.x + kx, m.rect.y + ky, m.rect.w, m.rect.h);
                    (r, m.size_mm())
                })
                // An anticipated monitor drawn in Physical keeps its size.
                .chain(gone.iter().map(|(d, r)| (*r, d.size_mm)))
                .chain(held_at.iter().zip(&held).map(|(r, m)| (*r, m.size_mm())))
                .chain(virtual_tiles.iter().map(|r| (*r, None)))
                .collect();
            let mut world = layout::physical(&input);
            let desktop: Vec<IRect> = input.iter().map(|(r, _)| *r).collect();
            let max_scale = layout::physical_max_scale(&desktop, &world, 0.3, 1.2);
            space_out(&mut world, virtuals.len());
            // Duplicates at their own physical size, from their source's top-left corner.
            for d in &duplicates {
                let src = world[d.0];
                let (w, h) = all[d.1].size_mm().unwrap_or((src.w, src.h));
                world.push(RectF::new(src.x, src.y, w, h));
            }
            (world, max_scale)
        }
    };
    // The same room for labels whether previews are on or not (then they sit inside the
    // tiles), so switching previews leaves the monitors exactly where they were.
    let bands = Bands {
        header: f64::from(HEADER_H + HEADER_GAP),
        footer: f64::from(SPEC_GAP + 2.0 * SPEC_LINE_H + 6.0),
        margin: 28.0,
        max_scale,
    };
    // Keep the bottom strip (the panic button, audio controls) clear, and room above
    // the tiles for floating mirror headers, or under them for those whose source has a
    // tile right above it: its labels are at its bottom.
    let sources = || {
        let gone = gone_duplicates.iter().map(|&(si, _)| si);
        let virtuals = virtual_duplicates.iter().map(|&(si, _)| si);
        (duplicates.iter().map(|&(si, _)| si))
            .chain(gone)
            .chain(virtuals)
    };
    // The devices that control the show, or share with no screen of their own, have a
    // card like those, under the main display.
    let loose = views::virtual_screens::loose(app);
    let main = (monitors.iter().position(|m| m.primary)).filter(|_| !loose.is_empty());
    let is_under = |si: usize| {
        let r = &world[si];
        world.iter().enumerate().any(|(j, o)| {
            j != si && (o.bottom() - r.y).abs() < 1.0 && o.x < r.right() && r.x < o.right()
        })
    };
    let room = |needed: bool, height: f32| if needed { height } else { 0.0 };
    let above = room(sources().any(|si| !is_under(si)), MIRROR_RISE);
    let area = |below: f32| {
        RectF::new(
            f64::from(rect.left()),
            f64::from(rect.top() + above),
            f64::from(rect.width()),
            f64::from(rect.height() - theme::BUTTON_H - 12.0 - above - below).max(1.0),
        )
    };
    let mut fitted = layout::fit(&world, area(0.0), bands);
    // Only when they'd be out of it: it moves every tile up.
    let bottom = area(0.0).bottom() - f64::from(MIRROR_DROP) - bands.footer;
    let mut under = sources().filter(|&si| is_under(si)).chain(main);
    if under.any(|si| fitted.rects[si].bottom() > bottom) {
        fitted = layout::fit(&world, area(MIRROR_DROP), bands);
    }
    let ppp = ui.pixels_per_point();
    let mut rects: Vec<Rect> = fitted
        .rects
        .iter()
        .map(|r| {
            Rect::from_min_size(pos2(r.x as f32, r.y as f32), vec2(r.w as f32, r.h as f32))
                .round_to_pixels(ppp)
        })
        .collect();
    let shown = monitors.len() + before.len() + gone.len();
    let duplicate_rects = rects.split_off(shown + held.len() + virtuals.len());
    let virtual_rects = rects.split_off(shown + held.len());
    let held_rects = rects.split_off(shown);
    let mut gone_rects = rects.split_off(monitors.len() + before.len());
    let before_rects = rects.split_off(monitors.len());
    let scale = fitted.scale as f32;
    // The canvas point of the world's origin, for the ruler.
    let origin = match (world.first(), fitted.rects.first()) {
        (Some(w), Some(f)) => pos2(
            (f.x - w.x * fitted.scale) as f32,
            (f.y - w.y * fitted.scale) as f32,
        ),
        _ => rect.min,
    };
    // Canvas points per desktop pixel of the `i`th rectangle in `world`: the scale in
    // Pixels; in Physical, the scale over that monitor's pixels per mm (a drag there
    // moves it by as many pixels as it covers mm, then the layout reorders).
    let px_scale = |i: usize, px_w: i32| -> f32 {
        match world.get(i) {
            Some(w) if !pixels && w.w > 0.0 && px_w > 0 => {
                (f64::from(scale) * w.w / f64::from(px_w)) as f32
            }
            _ => scale,
        }
    };
    // Dragging a disconnected one: it follows the pointer, snapped to touch the monitors
    // and the other disconnected ones.
    let mut guides: Vec<(Rect, layout::Guide)> = Vec::new();
    // In Physical the others aren't where their pixels say: the aligned edges themselves,
    // the dragged tile's and the other's.
    let mut edge_guides: Vec<(Rect, Rect, layout::Aligned)> = Vec::new();
    if !ui.input(|i| i.pointer.any_down()) {
        ui.ctx().data_mut(|d| d.remove::<Drag>(gone_drag_id()));
    }
    let gone_drag: Option<Drag> = ui.ctx().data(|d| d.get_temp(gone_drag_id()));
    if let Some(d) = &gone_drag
        && let Some(i) = gone.iter().position(|(g, _)| g.key == d.key)
    {
        let scale = px_scale(monitors.len() + before.len() + i, d.start.w);
        let pointer = ui.ctx().pointer_latest_pos().unwrap_or(d.grab);
        let delta = (pointer - d.grab) / scale.max(1e-6);
        let proposed = IRect::new(
            d.start.x + delta.x.round() as i32,
            d.start.y + delta.y.round() as i32,
            d.start.w,
            d.start.h,
        );
        let others: Vec<IRect> = monitors
            .iter()
            .map(|m| m.rect)
            .chain(gone.iter().filter(|(g, _)| g.key != d.key).map(|(_, r)| *r))
            .collect();
        let threshold = snap_threshold(app, scale);
        let (live, _) = layout::snap_drop(&others, proposed, threshold);
        let r0 = gone_rects[i];
        gone_rects[i] = r0
            .translate(vec2(
                (live.x - d.start.x) as f32 * scale,
                (live.y - d.start.y) as f32 * scale,
            ))
            .round_to_pixels(ppp);
        if !pixels && app.settings.canvas.guides {
            let tiles: Vec<Rect> = rects
                .iter()
                .copied()
                .chain(
                    gone_rects
                        .iter()
                        .enumerate()
                        .filter(|(k, _)| *k != i)
                        .map(|(_, r)| *r),
                )
                .collect();
            edge_guides = layout::aligned(&others, &live)
                .into_iter()
                .filter_map(|a| Some((gone_rects[i], *tiles.get(a.other)?, a)))
                .collect();
        }
        if pixels && app.settings.canvas.guides {
            let frame = Rect::from_min_size(
                r0.min - vec2(d.start.x as f32 * scale, d.start.y as f32 * scale),
                vec2(scale, scale),
            );
            guides = layout::guides_for(&others, &live)
                .into_iter()
                .map(|g| (frame, g))
                .collect();
        }
        ui.ctx()
            .data_mut(|m| m.insert_temp(Id::unique("canvas_gone_drop"), (live.x, live.y)));
    }
    for (r, (d, at)) in gone_rects.iter().zip(&gone) {
        let resp = disconnected_outline(ui, app, *r, d, *at, out);
        if let Some(resp) = resp {
            if resp.drag_started()
                && let Some(grab) = resp.interact_pointer_pos()
            {
                let drag = Drag {
                    key: d.key.clone(),
                    start: *at,
                    grab,
                };
                ui.ctx().data_mut(|x| {
                    x.insert_temp(gone_drag_id(), drag);
                    // One left by a drag whose release this view didn't see.
                    x.remove::<(i32, i32)>(Id::unique("canvas_gone_drop"));
                });
            }
            if resp.drag_stopped() {
                let drop: Option<(i32, i32)> = ui.ctx().data_mut(|x| {
                    x.remove::<Drag>(gone_drag_id());
                    x.remove_temp(Id::unique("canvas_gone_drop"))
                });
                if let Some((x, y)) = drop.filter(|&(x, y)| (x, y) != (at.x, at.y)) {
                    out.push(Command::RelocateDisconnected(vec![(
                        d.key.clone(),
                        x - at.x,
                        y - at.y,
                    )]));
                }
            }
        }
    }
    for (r, (v, m)) in virtual_rects.iter().zip(&virtuals) {
        views::virtual_screens::tile(ui, app, *r, v, m, out);
    }
    for (r, m) in before_rects.iter().zip(&before_of) {
        before_outline(ui, *r, &app.i18n.t("before"), false, m);
    }
    for (r, m) in held_rects.iter().zip(&held) {
        before_outline(ui, *r, &app.i18n.t("canvas-disconnected"), true, m);
    }
    // Dragging: the tile follows the pointer, snapped to touch the others.
    // A drag left over from a release this view didn't see (view switched mid-drag).
    if !ui.input(|i| i.pointer.any_down()) {
        ui.ctx().data_mut(|d| d.remove::<Drag>(drag_id()));
    }
    // Labels are placed by the layout before any drag, so they don't jump while dragging.
    let undragged = rects.clone();
    let drag: Option<Drag> = ui.ctx().data(|d| d.get_temp(drag_id()));
    if let Some(d) = &drag
        && let Some(i) = monitors.iter().position(|m| m.key == d.key)
    {
        let scale = px_scale(i, d.start.w);
        let pointer = ui.ctx().pointer_latest_pos().unwrap_or(d.grab);
        let delta = (pointer - d.grab) / scale.max(1e-6);
        let proposed = IRect::new(
            d.start.x + delta.x.round() as i32,
            d.start.y + delta.y.round() as i32,
            d.start.w,
            d.start.h,
        );
        let mut others = app.staging.others(&d.key);
        if alone {
            others.extend(gone.iter().map(|(_, r)| *r));
        }
        let threshold = snap_threshold(app, scale);
        let (live, _) = layout::snap_drop(&others, proposed, threshold);
        let r0 = rects[i];
        let moved = vec2(
            (live.x - d.start.x) as f32 * scale,
            (live.y - d.start.y) as f32 * scale,
        );
        rects[i] = r0.translate(moved).round_to_pixels(ppp);
        if !pixels && app.settings.canvas.guides {
            // Each other monitor's tile, by where it is on the desktop.
            let tiles: Vec<(IRect, Rect)> = monitors
                .iter()
                .zip(&rects)
                .filter(|(m, _)| m.key != d.key)
                .map(|(m, r)| (m.rect, *r))
                .chain(
                    gone.iter()
                        .map(|(_, at)| *at)
                        .zip(gone_rects.iter().copied()),
                )
                .collect();
            edge_guides = layout::aligned(&others, &live)
                .into_iter()
                .filter_map(|a| {
                    let at = others.get(a.other)?;
                    let tile = tiles.iter().find(|(r, _)| r == at)?.1;
                    Some((rects[i], tile, a))
                })
                .collect();
        }
        if pixels && app.settings.canvas.guides {
            // Desktop → canvas through the dragged tile's own frame.
            let frame = Rect::from_min_size(
                r0.min - vec2(d.start.x as f32 * scale, d.start.y as f32 * scale),
                vec2(scale, scale),
            );
            guides = layout::guides_for(&others, &live)
                .into_iter()
                .map(|g| (frame, g))
                .collect();
        }
        ui.ctx()
            .data_mut(|m| m.insert_temp(Id::unique("canvas_drop"), (live.x, live.y)));
    }
    // Tell the capture side how big each tile is, in physical pixels.
    let tile_px: HashMap<String, u32> = monitors
        .iter()
        .zip(&rects)
        .map(|(m, r)| (m.gdi_name.clone(), (r.width() * ppp).round() as u32))
        .collect();
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(previews::TILE_PX_KEY), tile_px));

    // Audio: the link goes behind the tiles, its arrowhead and the controls on top.
    let audio = app
        .audio_state
        .as_ref()
        .filter(|s| s.default_output().is_some());
    let mute = Rect::from_min_size(
        pos2(
            rect.right() - CORNER - theme::BUTTON_H,
            rect.bottom() - CORNER - theme::BUTTON_H,
        ),
        vec2(theme::BUTTON_H, theme::BUTTON_H),
    );
    let output_tile = audio.and_then(|s| {
        let o = s.default_output()?;
        let m = seraphim_core::audio::monitor_for(o, all)?;
        // A mirroring monitor's sound comes from the tile it mirrors.
        let shown = m.mirror_of.unwrap_or(m.number);
        monitors
            .iter()
            .position(|t| t.number == shown)
            .map(|i| (i, rects[i]))
    });
    let highlight =
        output_tile.is_some_and(|(i, _)| app.selected.as_ref() == Some(&monitors[i].key));
    let warn = audio.is_some_and(|s| views::audio::to_speakerless(app, s));
    // The tiles as their labels see them: where a joined pair overlaps, the leading one ends
    // where the following one starts, so their headers stand side by side.
    let label_rects = |tiles: &[Rect]| -> Vec<Rect> {
        let mut out = tiles.to_vec();
        let at = |k: &MonitorKey| monitors.iter().position(|m| &m.key == k);
        for span in app
            .joins
            .iter()
            .filter_map(|j| seraphim_core::join::span(j, all))
            .filter(|s| s.overlap_px > 0)
        {
            let Some((lead, follow)) = at(&span.slices[0].0).zip(at(&span.slices[1].0)) else {
                continue;
            };
            let (end, next) = (out[lead].max, tiles[follow].min);
            match span.axis {
                seraphim_core::join::Axis::Across if next.x > out[lead].left() => {
                    out[lead].max.x = end.x.min(next.x);
                }
                seraphim_core::join::Axis::Down if next.y > out[lead].top() => {
                    out[lead].max.y = end.y.min(next.y);
                }
                _ => {}
            }
        }
        out
    };
    // Where each tile's labels go: tiles touch, so above / below / inside by what's free.
    let labels: Vec<Labels> = if preview {
        let as_f = |r: &Rect| {
            RectF::new(
                f64::from(r.left()),
                f64::from(r.top()),
                f64::from(r.width()),
                f64::from(r.height()),
            )
        };
        // The outlines beside them take room too (their labels aren't placed here).
        let tiles: Vec<RectF> = label_rects(&undragged)
            .iter()
            .chain(&gone_rects)
            .chain(&held_rects)
            .chain(&virtual_rects)
            .map(as_f)
            .collect();
        let label_area = Rect::from_min_max(
            rect.min,
            pos2(rect.right(), rect.bottom() - theme::BUTTON_H - 12.0),
        );
        layout::label_slots(
            &tiles,
            as_f(&label_area),
            f64::from(HEADER_H + HEADER_GAP),
            f64::from(FOOTER_H),
            f64::from(SIDE_W + SIDE_GAP),
        )
    } else {
        vec![
            Labels {
                header: Slot::Inside,
                specs: Slot::Inside,
            };
            monitors.len()
        ]
    };
    let mut placed: Vec<Placed> = label_rects(&rects)
        .iter()
        .zip(&labels)
        .map(|(r, l)| place_labels(*r, *l, preview))
        .collect();
    // With the disconnected ones where they'd be: a projector in standby is one of them.
    // One that just left still counts, and the others as they stood beside it.
    let at_place = |m: &Monitor, rect: IRect| Monitor { rect, ..m.clone() };
    let with_gone: Vec<Monitor> = all
        .iter()
        .map(|m| {
            let (kx, ky) = kept_shift(m);
            let r = m.rect;
            at_place(m, IRect::new(r.x + kx, r.y + ky, r.w, r.h))
        })
        .chain(held.iter().zip(&held_at).map(|(m, r)| at_place(m, *r)))
        .chain(gone.iter().map(|(d, at)| d.stand_in(*at)))
        .collect();
    for ((m, r), at) in monitors.iter().zip(&rects).zip(&mut placed) {
        at.picture = r.shrink(TILE_INSET);
        if let Some([a, b]) = seam_edge(app, all, m, *r) {
            at.picture = at.picture.union(Rect::from_two_pos(a, b).intersect(
                // Only out to the shared edge, not into the corners.
                if a.x == b.x {
                    r.shrink2(vec2(0.0, TILE_INSET))
                } else {
                    r.shrink2(vec2(TILE_INSET, 0.0))
                },
            ));
        }
        at.fade = (seam_fade(app, &with_gone, m, at.picture, theme::CANVAS)).filter(|_| preview);
    }
    let arrow = output_tile.map(|(i, r)| {
        let below = preview && labels[i].header == Slot::Below;
        if below {
            placed[i].header.max.x -= views::audio::ARROW_ROOM;
        }
        views::audio::arrow_tip(r, below)
    });
    if let (Some(s), Some(tip)) = (audio, arrow) {
        let silenced = s.is_silenced() || app.projector_silences_sound();
        views::audio::link(ui, silenced, tip, mute, highlight, warn);
    }
    // Duplicate monitors' floating headers, each by its source's labels, in one row: they narrow when there are too
    // many for full width, and move aside (left or right) so none overlaps another.
    // Right of the units button, which is as high as a box over the topmost tiles.
    let lo = rect.left() + CORNER + theme::BUTTON_H + FLOAT_GAP;
    let hi = rect.right() - FLOAT_MARGIN;
    let n = sources().count() as f32;
    // No wider than the narrowest source tile, so a duplicate box matches the tile it
    // duplicates rather than overhanging it.
    let narrowest = sources()
        .map(|si| rects[si].width())
        .fold(f32::INFINITY, f32::min);
    let box_w = ((hi - lo - FLOAT_GAP * (n - 1.0)) / n.max(1.0))
        .min(narrowest)
        // Never narrower than the number badge (a tiny window): then they may overlap.
        .clamp(BADGE + 2.0 * MIRROR_PAD.x, FLOAT_W + 2.0 * MIRROR_PAD.x);
    let prefs: Vec<f64> = sources().map(|si| f64::from(rects[si].left())).collect();
    let lefts = layout::pack_row(
        &prefs,
        f64::from(box_w),
        f64::from(FLOAT_GAP),
        f64::from(lo),
        f64::from(hi),
    );
    // Clear of the tiles, the outlines, and the audio row with its link.
    let floating_area = Rect::from_min_max(
        rect.min,
        pos2(rect.right(), mute.top() - views::audio::LINK_RISE),
    )
    .shrink(FLOAT_GAP);
    let mut in_the_way: Vec<Rect> = rects
        .iter()
        .chain(&gone_rects)
        .chain(&held_rects)
        .chain(&virtual_rects)
        .copied()
        .collect();
    let mut boxes = sources().zip(&lefts).map(|(si, &left)| {
        self::floating(
            &placed,
            si,
            left as f32,
            box_w,
            &floating_area,
            &in_the_way,
            false,
        )
    });
    let floating: Vec<(&Monitor, Floating)> = duplicates
        .iter()
        .map(|&(_, di)| &all[di])
        .zip(boxes.by_ref())
        .collect();
    let gone_floating: Vec<_> = (gone_duplicates.iter().map(|&(_, d)| d))
        .zip(boxes.by_ref())
        .collect();
    let virtual_floating: Vec<_> = (virtual_duplicates.iter().map(|&(_, v)| v))
        .zip(boxes)
        .collect();
    let cards = floating.iter().map(|(_, f)| f.tile);
    let gone_cards = gone_floating.iter().map(|(_, f)| f.tile);
    let virtual_cards = virtual_floating.iter().map(|(_, f)| f.tile);
    in_the_way.extend(cards.chain(gone_cards).chain(virtual_cards));
    let controller_card = main.map(|i| {
        // Beside the sound's link, when that comes up here.
        let w = (rects[i].width() - views::audio::ARROW_ROOM)
            .clamp(BADGE + 2.0 * MIRROR_PAD.x, FLOAT_W + 2.0 * MIRROR_PAD.x);
        let left = rects[i].left().max(lo);
        self::floating(&placed, i, left, w, &floating_area, &in_the_way, true)
    });

    // Interactive mode: preview areas and the desktop rects they show (tiles whose staged
    // shape differs from now are left out: their picture is turned or stretched).
    let ia_map: Vec<(Rect, IRect)> = monitors
        .iter()
        .zip(&rects)
        .filter_map(|(m, r)| {
            let now = current.iter().find(|c| c.key == m.key)?;
            (now.rect.w == m.rect.w && now.rect.h == m.rect.h)
                .then(|| (r.shrink(2.0), app.previewed_rect(now)))
        })
        .collect();
    // Where each tile is, for a picture dropped from Explorer.
    // On a virtual screen's: that screen, or the display it follows.
    let dropped_on: Vec<(Rect, String)> = virtual_rects
        .iter()
        .zip(&virtuals)
        .filter_map(|(r, (_, m))| Some((*r, app.virtual_target(&m.key)?.gdi_name)))
        .collect();
    let tile_rects: Vec<(String, Rect)> = monitors
        .iter()
        .zip(&rects)
        .map(|(m, r)| (m.gdi_name.clone(), *r))
        .chain(dropped_on.iter().map(|(r, g)| (g.clone(), *r)))
        .collect();
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::unique(TILE_RECTS_KEY), tile_rects));
    // A picture or video dragged in from Explorer: every tile is a place to drop it, the one under
    // the pointer most of all.
    let dragging_file = ui.ctx().input(|i| {
        i.raw.hovered_files.iter().any(|f| {
            f.path
                .as_deref()
                .is_some_and(crate::app::media::is_media_file)
        })
    });
    let pointer = if dragging_file {
        // No pointer events come during the drag: keep drawing so the highlight follows.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
        crate::app::media::file_drag_pos(ui.ctx())
    } else {
        ui.ctx().pointer_latest_pos()
    };
    if dragging_file {
        for (r, _) in &dropped_on {
            drop_hint(ui, app, *r, pointer);
        }
    }
    // The selected tile last: drawn over the others where they overlap, and so first to
    // take the pointer there (egui hands it to the last widget under it).
    let mut tiles: Vec<_> = monitors.iter().zip(&rects).zip(&placed).collect();
    // One that's off goes under its joined partner, whose picture fades out over it.
    tiles.sort_by_key(|((m, _), _)| (!app.is_off(m), app.selected.as_ref() == Some(&m.key)));
    for ((m, r), at) in tiles {
        let resp = tile(ui, app, m, *r, at, &ia_map, out);
        tile_border(ui, app, all, m, *r);
        let has_picture = preview && app.previews.texture(&m.gdi_name).is_some();
        let room = at.clear_of_labels(r.shrink(TILE_INSET), preview, has_picture);
        views::widget::power_on(ui, app, m, room, false, out);
        if dragging_file {
            drop_hint(ui, app, *r, pointer);
        }
        if resp.drag_started()
            && let Some(grab) = resp.interact_pointer_pos()
        {
            let d = Drag {
                key: m.key.clone(),
                start: m.rect,
                grab,
            };
            ui.ctx().data_mut(|x| {
                x.insert_temp(drag_id(), d);
                // As for a disconnected one's.
                x.remove::<(i32, i32)>(Id::unique("canvas_drop"));
            });
            out.push(Command::Select(m.key.clone()));
        }
        if resp.drag_stopped() {
            let drop: Option<(i32, i32)> = ui.ctx().data_mut(|x| {
                x.remove::<Drag>(drag_id());
                x.remove_temp(Id::unique("canvas_drop"))
            });
            if let Some((x, y)) = drop.filter(|&(x, y)| (x, y) != (m.rect.x, m.rect.y)) {
                if alone {
                    // Windows keeps the only monitor where it is: the others move instead.
                    let (dx, dy) = (x - m.rect.x, y - m.rect.y);
                    out.push(Command::RelocateDisconnected(
                        gone.iter()
                            .map(|(g, _)| (g.key.clone(), -dx, -dy))
                            .collect(),
                    ));
                } else {
                    out.push(Command::StageMove(m.key.clone(), x, y));
                }
            }
        }
    }
    for (frame, g) in &guides {
        draw_guide(ui, *frame, g);
    }
    for (mine, theirs, a) in &edge_guides {
        draw_edge_guide(ui, *mine, *theirs, a);
    }
    // Joined pairs that overlap, or with Seam Line on: a dashed seam where their tiles
    // meet, over both pictures. With an overlap in Pixels the tiles
    // lie over each other by it, so their edges are its two; in Physical they touch, so
    // its other edge is drawn inside each.
    for (m, r) in monitors.iter().zip(&rects) {
        if !seraphim_core::join::join_of(&app.joins, &m.key)
            .is_some_and(|j| j.seam || j.overlap_px > 0)
        {
            continue;
        }
        let Some([a, b]) = seam_edge(app, all, m, *r) else {
            continue;
        };
        let color = border_color(app, m);
        seam(ui, [a, b], color);
        let strip = app
            .join_span(all, &m.key)
            .and_then(|s| s.blended_strip(&m.key));
        if let Some((o, leads)) = strip.filter(|_| !pixels) {
            let sign = if leads { -1.0 } else { 1.0 };
            let into = if a.x == b.x {
                vec2(o.w as f32 * r.width() / m.rect.w.max(1) as f32, 0.0)
            } else {
                vec2(0.0, o.h as f32 * r.height() / m.rect.h.max(1) as f32)
            };
            seam(ui, [a + into * sign, b + into * sign], color);
        }
    }
    if app.interactive_active() {
        window_drag_ghost(ui, &ia_map);
    }
    // Duplicates in Physical units: their real size, outlined over their source.
    for r in &duplicate_rects {
        dashed_rect(ui, *r, theme::accent().gamma_multiply(0.8));
    }
    // The selected tile's border once more, over its neighbours' borders, seams and
    // outlines (under the duplicates' headers).
    if let Some(i) = monitors
        .iter()
        .position(|m| app.selected.as_ref() == Some(&m.key))
    {
        tile_border(ui, app, all, monitors[i], rects[i]);
    }
    for (m, f) in &floating {
        floating_header(ui, app, m, f, out);
    }
    if let Some(f) = &controller_card {
        controller_header(ui, app, &loose, f);
    }
    for (d, f) in &gone_floating {
        gone_floating_header(ui, app, d, f, out);
    }
    for (v, f) in &virtual_floating {
        views::virtual_screens::card(ui, app, v, f.tile, f.header, out);
    }
    if let Some(s) = audio {
        if let Some(tip) = arrow {
            views::audio::link_arrow(ui, tip, highlight, warn);
        }
        // Everything right of the panic button is available,
        // less room for the AUDIO label.
        let row = Rect::from_min_max(pos2(rect.left() + AUDIO_ROW_LEFT, mute.top()), mute.max);
        let at = views::audio::controls(ui, app, s, row, out);
        views::audio::label(ui, app, at.left, rect.left() + UNITS_ROOM, row.center().y);
    }
    // Each monitor's pixels per mm, for a diagonal's inches in Pixels.
    let densities: Vec<(RectF, Option<f64>)> = monitors
        .iter()
        .zip(&world)
        .map(|(m, w)| {
            let d = m
                .size_mm()
                .filter(|(mm, _)| *mm > 0.0)
                .map(|(mm, _)| f64::from(m.rect.w) / mm);
            (*w, d)
        })
        .collect();
    // Each monitor's world and staged desktop rectangles, for an anticipated monitor
    // drawn in Physical.
    let desktop: Vec<(RectF, IRect)> = monitors
        .iter()
        .zip(&world)
        .map(|(m, w)| (*w, m.rect))
        .collect();
    let space = views::measure::Space {
        scale,
        origin,
        physical: !pixels,
        densities: &densities,
        desktop: &desktop,
    };
    views::measure::show(ui, app, &ruler_bg, GRID, &space, out);
}

/// A tile's border width, solid or dashed: as thin as the monitor number box's outline.
pub(super) const TILE_BORDER: f32 = 1.0;

/// A tile's border, on its edge, half in and half out: where two tiles touch, their
/// borders lie on the same line, one border between them, not two side by side.
///
/// An audience screen's is red (tally), selected or not (its number square shows the
/// selection then); a blacked-out one's black; the selected one's the accent.
///
/// The edge a joined one shares with its partner is left out (its seam is drawn there
/// after, when it shows); all of it is dashed when it's off, as a disconnected one's. `all`
/// as staged.
fn tile_border(ui: &Ui, app: &SeraphimApp, all: &[Monitor], m: &Monitor, r: Rect) {
    let color = border_color(app, m);
    let shared = seam_edge(app, all, m, r);
    let off = app.is_off(m);
    for edge in [
        [r.left_top(), r.right_top()],
        [r.right_top(), r.right_bottom()],
        [r.left_bottom(), r.right_bottom()],
        [r.left_top(), r.left_bottom()],
    ] {
        if shared == Some(edge) {
            continue;
        }
        if off {
            seam(ui, edge, color);
        } else {
            ui.painter()
                .line_segment(edge, Stroke::new(TILE_BORDER, color));
        }
    }
}

/// The edge of `m`'s tile `r` that it shares with the display it's joined with, from its
/// top or left end.
fn seam_edge(app: &SeraphimApp, all: &[Monitor], m: &Monitor, r: Rect) -> Option<[egui::Pos2; 2]> {
    use seraphim_core::join::Axis;
    let s = app.join_span(all, &m.key)?;
    let leads = s.slices[0].0 == m.key;
    Some(match (s.axis, leads) {
        (Axis::Across, true) => [r.right_top(), r.right_bottom()],
        (Axis::Across, false) => [r.left_top(), r.left_bottom()],
        (Axis::Down, true) => [r.left_bottom(), r.right_bottom()],
        (Axis::Down, false) => [r.left_top(), r.right_top()],
    })
}

/// What goes over the picture of a joined display (in `r`) whose partner is off: it fades
/// out over the overlap into `to`, the color behind the tiles, as a projector that blends
/// its edge shows it. With both
/// on, the two fades add up to an even picture, and it's `None`. `all`: the displays by
/// their places, those that aren't connected too.
pub(crate) fn seam_fade(
    app: &SeraphimApp,
    all: &[Monitor],
    m: &Monitor,
    r: Rect,
    to: Color32,
) -> Option<egui::Mesh> {
    use seraphim_core::join::{Axis, join_of, span};
    let off = |k: &MonitorKey| match app.monitors().iter().find(|c| &c.key == k) {
        Some(c) => app.is_off(c),
        None => true,
    };
    let j = join_of(&app.joins, &m.key).filter(|j| j.fade)?;
    if off(&m.key) || !j.partner(&m.key).is_some_and(off) {
        return None;
    }
    let s = span(j, all)?;
    let (axis, (strip, dark_last)) = (s.axis, s.blended_strip(&m.key)?);
    let at = |x: i32, y: i32| {
        r.min
            + vec2(
                x as f32 * r.width() / m.rect.w.max(1) as f32,
                y as f32 * r.height() / m.rect.h.max(1) as f32,
            )
    };
    let ends = if dark_last {
        [Color32::TRANSPARENT, to]
    } else {
        [to, Color32::TRANSPARENT]
    };
    let (x0, y0, x1, y1) = (strip.x, strip.y, strip.right(), strip.bottom());
    // Each corner, and which end of the fade it's at.
    let mut mesh = egui::Mesh::default();
    for (x, y, right, down) in [
        (x0, y0, 0, 0),
        (x1, y0, 1, 0),
        (x1, y1, 1, 1),
        (x0, y1, 0, 1),
    ] {
        let end = match axis {
            Axis::Across => right,
            Axis::Down => down,
        };
        mesh.colored_vertex(at(x, y), ends[end]);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Some(mesh)
}

/// A joined display's picture in `r` (with none, `fill`), its own opacity going where
/// `fade` ([`seam_fade`]) covers it: for a widget with nothing behind it to fade into.
pub(crate) fn faded_out(
    tex: Option<egui::TextureId>,
    fill: Color32,
    r: Rect,
    fade: &egui::Mesh,
) -> egui::Mesh {
    let strip = fade.calc_bounds();
    // The strip is along one edge of the tile: the rest is on the side with more room.
    let [left, top] = [strip.left() - r.left(), strip.top() - r.top()];
    let [right, bottom] = [r.right() - strip.right(), r.bottom() - strip.bottom()];
    let mut rest = r;
    if left.max(right) >= top.max(bottom) {
        if left >= right {
            rest.max.x = strip.left();
        } else {
            rest.min.x = strip.right();
        }
    } else if top >= bottom {
        rest.max.y = strip.top();
    } else {
        rest.min.y = strip.bottom();
    }
    let color = tex.map_or(fill, |_| Color32::WHITE);
    let mut mesh = tex.map_or_else(egui::Mesh::default, egui::Mesh::with_texture);
    let corners = [
        rest.left_top(),
        rest.right_top(),
        rest.right_bottom(),
        rest.left_bottom(),
    ];
    let covered = fade.vertices.iter().map(|v| (v.pos, v.color.a()));
    for (pos, over) in corners.into_iter().map(|c| (c, 0)).chain(covered) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: tex.map_or(egui::epaint::WHITE_UV, |_| {
                ((pos - r.min) / r.size()).to_pos2()
            }),
            color: color.gamma_multiply_u8(u8::MAX - over),
        });
    }
    for first in [0, 4] {
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    mesh
}

/// The colour of a tile's border ([`tile_border`]).
fn border_color(app: &SeraphimApp, m: &Monitor) -> Color32 {
    let audience = app.is_audience(&m.key);
    let black = app.is_blacked_out(&m.gdi_name);
    if audience && !black {
        theme::DANGER
    } else if app.selected.as_ref() == Some(&m.key) {
        theme::accent()
    } else if app.is_off(m) {
        gone_color(app, m)
    } else if black {
        Color32::BLACK
    } else {
        theme::LINE2
    }
}

/// The dashed outline's colour of a display that's off: the accent while it's selected, red
/// for one the audience sees.
pub(super) fn gone_color(app: &SeraphimApp, m: &Monitor) -> Color32 {
    if app.is_audience(&m.key) {
        theme::DANGER
    } else if app.selected.as_ref() == Some(&m.key) {
        theme::accent()
    } else {
        theme::GONE
    }
}

/// How much of a screen's own picture (pattern, clock, media, mask) a translucent tile
/// shows over the windows behind it.
pub(crate) const TRANSLUCENT_OVERLAYS: f32 = 0.6;

/// A tile as a place to drop the file being dragged in, brighter with it over the tile.
fn drop_hint(ui: &Ui, app: &SeraphimApp, r: Rect, pointer: Option<egui::Pos2>) {
    let here = pointer.is_some_and(|p| r.contains(p));
    if here {
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::ZERO, theme::accent().gamma_multiply(0.25));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            app.i18n.t("drop-here"),
            theme::body(),
            Color32::WHITE,
        );
    }
    let color = theme::accent();
    dashed_rect(
        ui,
        r.shrink(3.0),
        if here {
            color
        } else {
            color.gamma_multiply(0.5)
        },
    );
    ui.ctx().request_repaint();
}

/// Where the canvas's audio row may start, from the canvas's left: right of the
/// panic button and the AUDIO label before the controls.
const AUDIO_ROW_LEFT: f32 = 200.0;
/// What the panic button takes from the canvas's left (its margin, its
/// width, and a gap): the AUDIO label stays right of it.
const UNITS_ROOM: f32 = 136.0;
/// How dark a blacked-out screen's preview is (of 255): what's under it still shows.
pub(crate) const BLACKOUT_DIM: f32 = 170.0;
/// The dark band behind labels drawn over a preview: dark enough for TEXT2 on any picture.
const LABEL_BACKDROP: Color32 = Color32::from_black_alpha(170);
/// The tile's own fill laid over the preview of a duplicate staged to extend: the picture
/// it still copies fades back (about a third shows), so the tile reads as not applied yet
/// and stays apart from a blackout's black. Lower alpha shows more of the picture.
const STAGED_EXTEND_DIM: Color32 = Color32::from_rgba_premultiplied(
    BOX_FILL.r() * 2 / 3,
    BOX_FILL.g() * 2 / 3,
    BOX_FILL.b() * 2 / 3,
    170,
);
/// An unselected tile's number square.
pub(super) const NUMBER_FILL: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
pub(super) const NUMBER_STROKE: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
/// The number badge's side (mockup `.hd .n`).
pub(crate) const BADGE: f32 = 30.0;
/// The number's size in the badge, sized to fill `BADGE` (mockup `.hd .n`); the Show
/// panel's header uses it too, so the two read alike.
pub(crate) const BADGE_FONT: f32 = 16.0;
/// Space between the screen's square and the header's right end.
pub(super) const EYE_MARGIN: f32 = 6.0;
/// Space between the blackout eye and the screen's square.
pub(super) const EYE_GAP: f32 = 2.0;

/// Width of labels placed beside a tile (no room above or below), and their gap from it.
const SIDE_W: f32 = 200.0;
const SIDE_GAP: f32 = 10.0;

/// Height kept for the two spec lines under (or over) a tile.
const FOOTER_H: f32 = SPEC_GAP + 2.0 * SPEC_LINE_H + 6.0;

/// Between a tile's edge and its preview.
const TILE_INSET: f32 = 2.0;

/// Where a tile's header, spec lines and preview are drawn.
struct Placed {
    header: Rect,
    /// Top of the first spec line, and its left edge.
    specs: egui::Pos2,
    /// Width the spec lines may take.
    specs_w: f32,
    /// Labels drawn over the preview (they get a dark backdrop).
    header_inside: bool,
    specs_inside: bool,
    /// Where the preview goes: a little in from the border, but up to the edge a joined
    /// display shares with its partner, so the two pictures meet under the dashed seam.
    picture: Rect,
    /// What goes over the preview, under the labels, while its joined partner is off
    /// ([`seam_fade`]).
    fade: Option<egui::Mesh>,
}

impl Placed {
    /// The part of the tile's `inner` area that no label is written on, for Power On.
    fn clear_of_labels(&self, inner: Rect, preview: bool, has_picture: bool) -> Rect {
        /// Between a label and what's beside it.
        const GAP: f32 = 8.0;
        let specs_bottom = self.specs.y + 2.0 * SPEC_LINE_H;
        let mut room = inner;
        if !preview {
            // The box holds everything, the specs under the header.
            room.min.y = (specs_bottom + GAP).min(room.max.y);
            return room;
        }
        if self.header_inside {
            room.min.y = (self.header.bottom() + GAP).min(room.max.y);
        }
        // With a picture they only show on hover.
        if self.specs_inside && !has_picture {
            room.max.y = (self.specs.y - GAP).max(room.min.y);
        }
        room
    }
}

fn place_labels(r: Rect, l: Labels, preview: bool) -> Placed {
    let head = HEADER_H + HEADER_GAP;
    let lines = 2.0 * SPEC_LINE_H;
    let inner = r.shrink2(vec2(12.0, 10.0));
    let right_x = r.right() + SIDE_GAP;
    let left_x = r.left() - SIDE_GAP - SIDE_W;
    let header = match l.header {
        Slot::Above => {
            Rect::from_min_size(pos2(r.left(), r.top() - head), vec2(r.width(), HEADER_H))
        }
        Slot::Below => Rect::from_min_size(
            pos2(r.left(), r.bottom() + HEADER_GAP),
            vec2(r.width(), HEADER_H),
        ),
        Slot::Right => Rect::from_min_size(pos2(right_x, r.top()), vec2(SIDE_W, HEADER_H)),
        Slot::Left => Rect::from_min_size(pos2(left_x, r.top()), vec2(SIDE_W, HEADER_H)),
        Slot::Inside => Rect::from_min_size(inner.min, vec2(inner.width(), HEADER_H)),
    };
    // On a side shared with the header, the specs go under it.
    let under_header = |s: Slot| if l.header == s { head } else { 0.0 };
    let specs_w = match l.specs {
        Slot::Right | Slot::Left => SIDE_W,
        Slot::Inside => inner.width(),
        Slot::Above | Slot::Below => r.width() - 4.0,
    };
    let specs = match l.specs {
        Slot::Right => pos2(right_x + 2.0, r.top() + under_header(Slot::Right)),
        Slot::Left => pos2(left_x + 2.0, r.top() + under_header(Slot::Left)),
        Slot::Below => pos2(
            r.left() + 2.0,
            r.bottom() + SPEC_GAP + if l.header == Slot::Below { head } else { 0.0 },
        ),
        Slot::Above => pos2(
            r.left() + 2.0,
            r.top() - if l.header == Slot::Above { head } else { 0.0 } - SPEC_GAP - lines,
        ),
        // Without a preview the box holds everything, specs under the header.
        Slot::Inside if !preview => pos2(inner.left(), header.bottom() + 8.0),
        Slot::Inside => pos2(inner.left(), inner.bottom() - lines),
    };
    Placed {
        header,
        specs,
        specs_w,
        header_inside: preview && l.header == Slot::Inside,
        specs_inside: preview && l.specs == Slot::Inside,
        picture: r.shrink(TILE_INSET),
        fade: None,
    }
}

/// Identify in demo mode, drawn on the tile as the real one is on the screen: an accent
/// border and the number in a square at the top left.
fn identify_mark(ui: &Ui, m: &Monitor, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    p.rect_stroke(
        r,
        CornerRadius::ZERO,
        Stroke::new(4.0, theme::accent()),
        StrokeKind::Inside,
    );
    let side = (r.height() * 0.3).clamp(18.0, 64.0);
    let sq = Rect::from_min_size(r.min + vec2(side * 0.25, side * 0.25), vec2(side, side));
    p.rect_filled(sq, CornerRadius::ZERO, theme::accent());
    p.text(
        sq.center(),
        egui::Align2::CENTER_CENTER,
        m.number.to_string(),
        egui::FontId::new(side * 0.6, theme::semibold()),
        Color32::WHITE,
    );
}

/// The dashes of tiles' borders, and the gaps between them, about.
const DASH: f32 = 6.0;
const DASH_GAP: f32 = 4.0;

/// A seam line on a joined tile: its border's colour and width, in dashes.
fn seam(ui: &Ui, line: [egui::Pos2; 2], color: Color32) {
    let stroke = Stroke::new(TILE_BORDER, color);
    crate::widgets::dashed_edge(ui.painter(), line, stroke, DASH, DASH_GAP);
}

/// A rectangle outlined in dashes.
pub(crate) fn dashed_rect(ui: &Ui, r: Rect, color: Color32) {
    let stroke = Stroke::new(TILE_BORDER, color);
    crate::widgets::dashed_outline(ui.painter(), r, stroke, DASH, DASH_GAP);
}

/// Sets the last `n` of `world`, the virtual screens, right of the rest and one under the
/// other, as `virtuals::beside` does in pixels: in Physical they'd close up, with no room
/// for their labels.
fn space_out(world: &mut [RectF], n: usize) {
    /// The room between, as a share of the displays' width.
    const GAP: f64 = 0.12;
    let (displays, virtuals) = world.split_at_mut(world.len() - n);
    let edge = |f: fn(f64, f64) -> f64, of: fn(&RectF) -> f64| displays.iter().map(of).reduce(f);
    let (Some(left), Some(right), Some(top)) = (
        edge(f64::min, |r| r.x),
        edge(f64::max, |r| r.x + r.w),
        edge(f64::min, |r| r.y),
    ) else {
        return;
    };
    let gap = (right - left) * GAP;
    let mut y = top;
    for r in virtuals {
        (r.x, r.y) = (right + gap, y);
        y += r.h + gap;
    }
}

/// Room kept above the tiles for a duplicate's floating header.
const MIRROR_RISE: f32 = 64.0;
/// Room kept for it under the tiles: the header its source has there, itself, and the sound's
/// link.
const MIRROR_DROP: f32 = 146.0;
/// Padding between the collapsed tile's border and its header.
const MIRROR_PAD: Vec2 = vec2(10.0, 8.0);

/// A duplicate monitor's floating header: a tile collapsed to its full header, by its
/// source's labels.
struct Floating {
    /// The collapsed tile (box and border).
    tile: Rect,
    /// The header inside it.
    header: Rect,
}

/// A duplicate's floating box at `left`, `box_w` wide (from `layout::pack_row`): just above
/// the tile and labels of the monitor it copies (`tiles[source]`, `placed[source]`), or else
/// just under them, whichever is in `area` and clear of `tiles` and of every other label.
/// With room for neither, at the top of `area`, or under the first of `tiles` it can be. `under_first`: the other way round,
/// and moved aside where others have the place.
fn floating(
    placed: &[Placed],
    source: usize,
    left: f32,
    box_w: f32,
    area: &Rect,
    tiles: &[Rect],
    under_first: bool,
) -> Floating {
    let own = &placed[source];
    let size = vec2(box_w, HEADER_H + 2.0 * MIRROR_PAD.y);
    let specs = |p: &Placed| Rect::from_min_size(p.specs, vec2(p.specs_w, 2.0 * SPEC_LINE_H));
    // With previews off the labels are inside the tile.
    let whole = tiles[source].union(own.header).union(specs(own));
    let at = |top: f32| Rect::from_min_size(pos2(left, top), size);
    let free = |b: &Rect| {
        area.y_range().contains(b.top())
            && area.y_range().contains(b.bottom())
            && !tiles.iter().any(|t| t.intersects(b.expand(2.0)))
            && !placed
                .iter()
                .any(|p| p.header.intersects(*b) || specs(p).intersects(*b))
    };
    let mut places = [
        at(whole.top() - FLOAT_DROP - size.y),
        at(whole.bottom() + FLOAT_DROP),
    ];
    if under_first {
        places.reverse();
    }
    // Placed last, it makes way for the duplicates' row: to a side of what's there, the
    // nearest first.
    let mut beside: Vec<Rect> = Vec::new();
    if under_first {
        for p in &places {
            let row = tiles.iter().filter(|t| t.y_range().intersects(p.y_range()));
            beside.extend(
                row.flat_map(|t| [t.left() - box_w - FLOAT_GAP, t.right() + FLOAT_GAP])
                    .filter(|l| area.left() <= *l && l + box_w <= area.right())
                    .map(|l| Rect::from_min_size(pos2(l, p.top()), size)),
            );
        }
        beside.sort_by(|a, b| {
            let from = |r: &Rect| r.center().distance(tiles[source].center());
            from(a).total_cmp(&from(b))
        });
    }
    let tile = places
        .into_iter()
        .chain(beside)
        .chain([at(area.top())])
        .chain(tiles.iter().map(|t| at(t.bottom() + FLOAT_DROP)))
        .find(free)
        .unwrap_or_else(|| at(area.top()));
    Floating {
        tile,
        header: tile.shrink2(MIRROR_PAD),
    }
}

/// Between a duplicate's box and its source's labels.
const FLOAT_DROP: f32 = 6.0;

/// A floating duplicate header's width, when there's room: about a tile header's.
const FLOAT_W: f32 = 320.0;
/// Floating boxes keep this far from the canvas's right side.
const FLOAT_MARGIN: f32 = 12.0;
/// Space between two floating duplicate boxes side by side.
const FLOAT_GAP: f32 = 8.0;

/// The duplicate's collapsed tile and header, drawn over the tiles.
fn floating_header(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    f: &Floating,
    out: &mut Vec<Command>,
) {
    let selected = app.selected.as_ref() == Some(&m.key);
    // An audience screen's red (tally) border, as on the tiles.
    let audience = app.is_audience(&m.key);
    let border = if audience {
        theme::DANGER
    } else if selected {
        theme::accent()
    } else {
        theme::LINE2
    };
    ui.painter()
        .rect_filled(f.tile, CornerRadius::ZERO, BOX_FILL);
    ui.painter().rect_stroke(
        f.tile,
        CornerRadius::ZERO,
        Stroke::new(TILE_BORDER, border),
        StrokeKind::Inside,
    );
    let resp = ui.interact(f.tile, Id::unique(("mirror", &m.key)), Sense::click());
    if resp.clicked() && !app.read_only() {
        out.push(Command::Select(m.key.clone()));
    }
    header(ui, app, m, f.header, selected, None, out);
}

/// The connected devices with no screen: their names, and where they are.
fn controller_header(
    ui: &Ui,
    app: &SeraphimApp,
    devices: &[views::virtual_screens::Loose],
    f: &Floating,
) {
    let p = ui.painter();
    p.rect_filled(f.tile, CornerRadius::ZERO, BOX_FILL);
    p.rect_stroke(
        f.tile,
        CornerRadius::ZERO,
        Stroke::new(TILE_BORDER, theme::LINE2),
        StrokeKind::Inside,
    );
    let names: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
    let names = names.join(", ");
    let at: Vec<Reached> = devices.iter().map(|d| d.at).collect();
    let mut what = views::virtual_screens::reached_line(&at);
    // Controls come first: the first one shares only when all do.
    let sharing = devices.first().is_some_and(|d| d.shares);
    let tip = if sharing {
        what = format!("{} · {what}", app.i18n.t("canvas-sharing"));
        "devices-share-role-tip"
    } else {
        "devices-control-tip"
    };
    let tip = format!("{names}\n{}", app.i18n.t(tip));
    ui.interact(f.tile, Id::unique("controllers"), Sense::hover())
        .on_hover_text(tip);
    let badge = Rect::from_min_size(
        pos2(f.header.left(), f.header.center().y - 15.0),
        vec2(30.0, 30.0),
    );
    if sharing {
        crate::widgets::sharer_badge(ui, badge, Icon::Video, theme::BG3, theme::LINE2);
    } else {
        crate::widgets::controller_badge(ui, badge, theme::BG3, theme::LINE2);
    }
    let left = badge.right() + 9.0;
    let w = f.header.right() - left;
    if w < 20.0 {
        return;
    }
    let title = truncated(ui, &names, theme::title(), theme::TEXT, w);
    let under = truncated(ui, &what, theme::small(), theme::TEXT3, w);
    let title_h = title.size().y;
    let top = f.header.center().y - (title_h + under.size().y) / 2.0;
    ui.painter().galley(pos2(left, top), title, theme::TEXT);
    ui.painter()
        .galley(pos2(left, top + title_h), under, theme::TEXT3);
}

/// As [`floating_header`], a duplicate of the setup's that isn't connected: see-through and
/// dashed, as its outline would be.
fn gone_floating_header(
    ui: &mut Ui,
    app: &SeraphimApp,
    d: &seraphim_core::profiles::ProfileDisplay,
    f: &Floating,
    out: &mut Vec<Command>,
) {
    let resp = ui.interact(f.tile, Id::unique(("gone mirror", &d.key)), Sense::click());
    if resp.clicked() {
        out.push(Command::Select(d.key.clone()));
    }
    let color = if app.is_audience(&d.key) {
        theme::DANGER
    } else if app.selected.as_ref() == Some(&d.key) {
        theme::accent()
    } else {
        theme::GONE
    };
    dashed_rect(ui, f.tile, color);
    disconnected_header(ui, app, f.header, f.header.right(), d, out);
}

fn tile(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    r: Rect,
    at: &Placed,
    ia_map: &[(Rect, IRect)],
    out: &mut Vec<Command>,
) -> egui::Response {
    let preview = app.settings.ui.preview;
    let selected = app.selected.as_ref() == Some(&m.key);
    let (line1, line2) = specs::tile_lines(&app.i18n, m);
    // The monitor as it is now (the tile shows the staged setup).
    let now = app.monitors().iter().find(|c| c.key == m.key).unwrap_or(m);
    let reshaped = now.mode != m.mode || now.rotation != m.rotation;

    let header_rect = at.header;
    let specs_rect = Rect::from_min_size(at.specs, vec2(at.specs_w, 2.0 * SPEC_LINE_H));
    let hit = r.union(header_rect).union(specs_rect);

    let p = ui.painter();
    // One that's off shows nothing: no box, no desktop, nothing over it.
    let off = app.is_off(now);
    if !off {
        p.rect_filled(r, CornerRadius::ZERO, BOX_FILL);
    }
    let inner = r.shrink(2.0);
    // A staged rotation or resize reshapes the tile: then points on the screen don't map
    // straight onto it (the self marker and Find My Mouse ring skip it).
    let turns = ((m.rotation.degrees() + 360 - now.rotation.degrees()) / 90) % 4;
    // A duplicate staged to extend still shows the screen it copies until Apply: its
    // preview is dimmed, and points on it don't map to its own desktop yet.
    let unmirrored = now.mirror_of.is_some() && m.mirror_of.is_none();
    let same_shape = !unmirrored && turns == 0 && m.rect.w == now.rect.w && m.rect.h == now.rect.h;
    if let Some(tex) = app
        .previews
        .texture(&m.gdi_name)
        .filter(|_| preview && !off)
    {
        // A staged rotation turns the current picture into the new shape.
        rotated_image(p, tex.id(), at.picture, turns as usize);
        if same_shape {
            self_marker(ui, app, now, inner);
        }
    }
    // What the screen shows over its desktop (clock, mask, pattern), which capture
    // leaves out of the preview.
    if same_shape && !off {
        // See-through by default (Settings → Previews), so the windows behind show, as a
        // blackout does.
        let mut layers = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        if app.settings.preview.overlays == seraphim_core::settings::PreviewOverlays::Translucent {
            layers.multiply_opacity(TRANSLUCENT_OVERLAYS);
        }
        super::layers::paint(&layers, app, now, inner);
    }
    // Blacked out: the preview still shows what's under the overlay, dimmed, in step
    // with the screen's fade.
    let level = app.blackout_level(&m.gdi_name);
    if off {
        // Nothing to dim.
    } else if level > 0.0 {
        if level < 1.0 {
            ui.ctx().request_repaint();
        }
        ui.painter().rect_filled(
            inner,
            CornerRadius::ZERO,
            Color32::from_black_alpha((BLACKOUT_DIM * level).round() as u8),
        );
    } else if unmirrored {
        ui.painter()
            .rect_filled(inner, CornerRadius::ZERO, STAGED_EXTEND_DIM);
    }
    // Over the dimming, which would darken the canvas's color it fades into; under the
    // labels, which may be inside the tile.
    if let Some(fade) = &at.fade {
        ui.painter().add(egui::Shape::mesh(fade.clone()));
    }
    // Labels drawn over the preview get a dark band behind them, to stay readable. One
    // that's off has no preview.
    let backdrop = LABEL_BACKDROP;
    if at.header_inside && !off {
        let band = Rect::from_min_max(inner.min, pos2(inner.right(), header_rect.bottom() + 8.0));
        ui.painter()
            .rect_filled(band.intersect(inner), CornerRadius::ZERO, backdrop);
    }
    // The specs aren't written over a picture (they show on hover): no band then.
    let has_picture = preview && app.previews.texture(&m.gdi_name).is_some();
    if at.specs_inside && !has_picture && !off {
        let band = Rect::from_min_max(pos2(inner.left(), specs_rect.top() - 6.0), inner.max);
        ui.painter()
            .rect_filled(band.intersect(inner), CornerRadius::ZERO, backdrop);
    }
    if same_shape && !off {
        super::find_mouse::paint(ui, app, now, inner);
        super::find_mouse::pointer(ui, app, now, inner);
    }
    if app.identify_demo && !off {
        identify_mark(ui, m, inner);
    }

    // Read-only (Inspector closed): monitors can't be picked or moved; windows still can.
    let sense = if app.read_only() {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let resp = ui.interact(hit, Id::unique(("tile", &m.key)), sense);
    if resp.clicked() {
        out.push(Command::Select(m.key.clone()));
    }
    if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if resp.hovered() && sense.senses_drag() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    // Interactive mode takes the preview area (added after, so it gets the pointer there);
    // the header and specs still drag the monitor.
    let resp = if preview
        && !unmirrored
        && !off
        && app.interactive_active()
        && app.previews.texture(&m.gdi_name).is_some()
    {
        interactive(ui, app, now, r.shrink(2.0), ia_map, false, out);
        // Labels inside the tile sit over the preview: they keep moving the monitor, as
        // labels outside do.
        let mut resp = resp;
        for (inside, band, salt) in [
            (at.header_inside, header_rect, "tile_header"),
            (at.specs_inside, specs_rect, "tile_specs"),
        ] {
            if inside {
                resp = resp.union(ui.interact(band, Id::unique((salt, &m.key)), sense));
            }
        }
        resp
    } else {
        resp
    };
    let header_halo = (preview && at.header_inside && app.previews.texture(&m.gdi_name).is_some())
        .then_some(theme::CANVAS);
    header(ui, app, m, header_rect, selected, header_halo, out);
    // New values in the accent colour (PLAN.md §1 shape preview).
    let spec_color = if reshaped {
        theme::accent()
    } else {
        theme::TEXT2
    };

    // Spec lines, clipped to the box when drawn inside it. Never over a picture: with no
    // room round the tile for them, they show when the pointer is over it.
    if has_picture && at.specs_inside {
        return resp.on_hover_text(format!("{line1}\n{line2}"));
    }
    let inside = !preview || at.specs_inside;
    let clip = if inside {
        r.shrink(2.0)
    } else {
        ui.clip_rect()
    };
    let painter = ui.painter().with_clip_rect(clip);
    let width = at.specs_w;
    for (i, line) in [line1, line2].iter().enumerate() {
        let g = truncated(ui, line, theme::small(), spec_color, width);
        let pos = pos2(at.specs.x, at.specs.y + i as f32 * SPEC_LINE_H);
        crate::widgets::halo_galley(&painter, pos, g, spec_color, None);
    }
    resp
}

/// Which of the header's square and eye fit beside the number on a tile `width` wide:
/// the number keeps clear of them (with a small gap), the square going first.
pub(super) fn header_controls(width: f32) -> (bool, bool) {
    // The number, the gap, the eye, and the margin at the edge; the square beside the eye.
    let eye_only = BADGE + HEADER_CLEAR + BADGE + EYE_MARGIN;
    let both = eye_only + EYE_GAP + BADGE;
    (width >= both, width >= eye_only)
}

/// The least room between the number and the eye or square beside it.
const HEADER_CLEAR: f32 = 4.0;

/// Number badge, primary marker, title and subtitle (mockup `.hd`); the text with a
/// `halo` when it's over a picture.
fn header(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    rect: Rect,
    selected: bool,
    halo: Option<Color32>,
    out: &mut Vec<Command>,
) {
    let badge = Rect::from_min_size(pos2(rect.left(), rect.center().y - 15.0), vec2(30.0, 30.0));
    // Selected: the accent, or red for an audience screen, as its border stays.
    let (fill, stroke) = if app.is_off(m) {
        (Color32::TRANSPARENT, gone_color(app, m))
    } else if selected && app.is_audience(&m.key) {
        (theme::DANGER, theme::DANGER)
    } else if selected {
        (theme::accent(), theme::accent())
    } else if app.is_blacked_out(&m.gdi_name) {
        (Color32::BLACK, Color32::BLACK)
    } else {
        (NUMBER_FILL, NUMBER_STROKE)
    };
    let link = m.link();
    crate::widgets::number_badge(
        ui,
        badge,
        // One that's off is as good as not connected: the icon (its number is in the
        // Inspector).
        if app.is_off(m) { 0 } else { m.number },
        egui::FontId::new(BADGE_FONT, theme::semibold()),
        fill,
        stroke,
        app.joined_left(&m.key),
    );
    // Taken over from an anticipated monitor, until saved: a small accent dot on the
    // number's corner.
    if let Some(name) = app.matched_name(&m.key) {
        let what = app.i18n.t_args("planned-matched", &[("name", name.into())]);
        let dot = Rect::from_center_size(badge.right_top() + vec2(-1.0, 1.0), vec2(9.0, 9.0));
        ui.painter()
            .circle_filled(dot.center(), 4.0, theme::accent());
        ui.painter()
            .circle_stroke(dot.center(), 4.0, Stroke::new(1.5, theme::CANVAS));
        let _ = ui
            .interact(dot, Id::unique(("matched", &m.key)), Sense::hover())
            .on_hover_text(what);
    }

    // At the right, centered on the badge's line (kept in the compact header too): the
    // blackout eye, then the square showing what's on the screen (as big as the badge;
    // a click opens the Show panel), kept in from the edge so it doesn't touch a
    // neighbor's header. The number always shows: on a tile too narrow for all three,
    // the square goes first, then the eye (both are in the Inspector too).
    // A duplicate has neither: its source's are its own.
    let (show_square, show_eye) = if app.is_duplicate(m) {
        (false, false)
    } else {
        header_controls(rect.width())
    };
    let mut right = rect.right() - EYE_MARGIN;
    if show_square {
        let square = Rect::from_center_size(
            pos2(right - BADGE / 2.0, badge.center().y),
            vec2(BADGE, BADGE),
        );
        super::patterns::swatch(ui, app, m, square, super::patterns::SwatchAt::Canvas, out);
        right = square.left() - EYE_GAP;
    }
    if show_eye {
        let eye = Rect::from_center_size(
            pos2(right - BADGE / 2.0, badge.center().y),
            vec2(BADGE, BADGE),
        );
        crate::widgets::blackout_eye(ui, app, &m.gdi_name, eye, Id::unique(("eye", &m.key)), out);
        right = eye.left();
    }

    let title = specs::title(m);
    let subtitle = specs::subtitle(&app.i18n, m);
    let badge_resp = ui.interact(badge, Id::unique(("badge", &m.key)), Sense::click());
    // Right-click the number: the Windows menu for this monitor. Double-click: make it
    // the primary, as its mark does.
    badge_resp.context_menu(|ui| windows_menu(ui, app, m, out));
    // A click selects it, as its title does.
    if badge_resp.clicked() && !app.read_only() {
        out.push(Command::Select(m.key.clone()));
    }
    if badge_resp.double_clicked() && !m.primary && m.mirror_of.is_none() && !app.read_only() {
        out.push(Command::StagePrimary(m.key.clone()));
    }
    let audience = app.is_audience(&m.key);
    let badge_resp = badge_resp.on_hover_text(if audience {
        app.i18n.t("audience-on-tip")
    } else {
        app.i18n.t("audience-tip")
    });
    let through = specs::link_label(&app.i18n, &link);
    if rect.width() < COMPACT_W {
        let tip = match &through {
            Some(t) => format!("{title} · {subtitle}\n{t}"),
            None => format!("{title} · {subtitle}"),
        };
        badge_resp.on_hover_text(tip);
        return;
    }
    if let Some(t) = through {
        badge_resp.on_hover_text(t);
    }

    let text_left = badge.right() + 9.0;
    let text_w = right - 6.0 - text_left;
    // The ☐ / ★ level with the badge's top, as in the Inspector; the title's capitals
    // centered on it. The subtitle ends level with the badge's bottom.
    let marker = Rect::from_min_size(
        pos2(text_left, badge.top() + MARKER_DROP),
        vec2(theme::ICON_SMALL, theme::ICON_SMALL),
    );
    let probe = ui
        .painter()
        .layout_no_wrap("0".into(), theme::title(), theme::TEXT);
    let cap = theme::title().size * crate::widgets::CAP_HEIGHT;
    let title_top = marker.center().y - cap / 2.0 - (crate::widgets::baseline(&probe) - cap);
    let (color, tip) = if m.primary {
        (theme::TEXT, app.i18n.t("primary-tip"))
    } else {
        (theme::TEXT3, app.i18n.t("make-primary-tip"))
    };
    let tip = format!(
        "{tip}\n{}",
        app.i18n
            .t(crate::widgets::audience_hold_tip(m.primary, audience))
    );
    // The mark: a click marks the screen as one the audience sees, or not; double-clicked
    // or held, it stages this monitor as the primary (mirrors can't be).
    let can_stage = !m.primary && m.mirror_of.is_none() && !app.read_only();
    let resp = ui.interact(
        marker,
        Id::unique(("marker", &m.key)),
        Sense::click_and_drag(),
    );
    let color = if can_stage && resp.hovered() {
        theme::TEXT
    } else {
        color
    };
    crate::widgets::monitor_marker(ui, marker, m.primary, audience, color);
    let clicks = crate::widgets::mark_clicks(ui, &resp, marker.expand(3.0));
    // It's clicked (double-clicked, held): the hand says so.
    let _ = resp
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    match clicks {
        Some(crate::widgets::MarkClick::Audience) => {
            out.push(Command::ToggleAudience(m.key.clone()));
        }
        Some(crate::widgets::MarkClick::Primary) if can_stage => {
            out.push(Command::StagePrimary(m.key.clone()));
        }
        _ => {}
    }

    let title_w = text_w - theme::ICON_SMALL - 6.0;
    let tg = truncated(ui, &title, theme::title(), theme::TEXT, title_w);
    let t_rect = Rect::from_min_size(pos2(marker.right() + 6.0, title_top), tg.size());
    let t_elided = tg.elided;
    crate::widgets::halo_galley(ui.painter(), t_rect.min, tg, theme::TEXT, halo);
    let sg = truncated(
        ui,
        &subtitle,
        egui::FontId::new(11.0, egui::FontFamily::Proportional),
        theme::TEXT3,
        text_w,
    );
    // The subtitle ends level with the badge's bottom (descenders included), never below.
    let s_top = badge.bottom() - sg.size().y;
    let s_rect = Rect::from_min_size(pos2(text_left, s_top), sg.size());
    let s_elided = sg.elided;
    crate::widgets::halo_galley(ui.painter(), s_rect.min, sg, theme::TEXT3, halo);
    // Right-click the title or subtitle: the same Windows menu as the number. A left
    // click still selects the monitor (the tile under it doesn't get it), and a drag
    // still goes to the tile (these sense clicks only).
    let t_resp = ui.interact(t_rect, Id::unique(("title", &m.key)), Sense::click());
    let s_resp = ui.interact(s_rect, Id::unique(("subtitle", &m.key)), Sense::click());
    for (resp, elided, text) in [(t_resp, t_elided, &title), (s_resp, s_elided, &subtitle)] {
        if resp.clicked() && !app.read_only() {
            out.push(Command::Select(m.key.clone()));
        }
        resp.context_menu(|ui| windows_menu(ui, app, m, out));
        if elided {
            resp.on_hover_text(text);
        }
    }
}

/// How long the Interactive tip shows (seconds: brief, as it sits mid-canvas), and the
/// last part of it spent fading out.
const HINT_SHOW: f64 = 3.0;
const HINT_FADE: f64 = 1.0;

/// The gestures in one line, at the top middle of the canvas, for a few seconds after Interactive
/// mode is switched on (again); then it fades out until the next time.
fn interactive_hints(ui: &Ui, app: &SeraphimApp, rect: Rect) {
    let id = Id::unique("interactive_hint");
    let now = ui.input(|i| i.time);
    let active = app.interactive_active();
    // (was active on the last frame drawn, when it became active)
    let (was, since): (bool, f64) = ui.ctx().data(|d| d.get_temp(id)).unwrap_or((false, now));
    let since = if active && !was { now } else { since };
    ui.ctx().data_mut(|d| d.insert_temp(id, (active, since)));
    let age = now - since;
    if !active || age >= HINT_SHOW {
        return;
    }
    let alpha = ((HINT_SHOW - age) / HINT_FADE).clamp(0.0, 1.0) as f32;
    // At the top middle of the canvas, level with the corners' buttons (Pixels / Physical,
    // the Inspector's), on a dark pill readable over any preview.
    let g = ui
        .painter()
        .layout_no_wrap(app.i18n.t("hint-interactive"), theme::body(), theme::TEXT);
    let top = pos2(
        rect.center().x,
        rect.top() + CORNER_TOP + theme::BUTTON_H / 2.0,
    );
    let pill = Rect::from_center_size(top, g.size() + vec2(28.0, 14.0));
    ui.painter().rect_filled(
        pill,
        CornerRadius::same(theme::MENU_RADIUS),
        LABEL_BACKDROP.gamma_multiply(alpha),
    );
    ui.painter().galley(
        pill.center() - g.size() / 2.0,
        g,
        theme::TEXT.gamma_multiply(alpha),
    );
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(50));
}

/// Pixels / Physical, top left: the unit it measures in (px, cm or in); the tip names
/// both and which is on.
fn units_button(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    // The unit it measures in, as text: px, or Measure In's cm or in.
    let (short, label) = match app.settings.ui.canvas_units {
        CanvasUnits::Pixels => (app.i18n.t("units-px-short"), app.i18n.t("units-pixels")),
        CanvasUnits::Physical => (
            app.i18n.t(match app.settings.canvas.measure_units {
                MeasureUnits::Centimeters => "units-cm-short",
                MeasureUnits::Inches => "units-in-short",
            }),
            app.i18n.t("units-physical"),
        ),
    };
    let tip = format!("{label}\n{}", app.i18n.t("units-tip"));
    let corner = Rect::from_min_size(
        rect.min + vec2(CORNER, CORNER_TOP),
        vec2(theme::BUTTON_H, theme::BUTTON_H),
    );
    let clicked = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(corner)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| Btn::text(&short).square().tip(&tip).show(ui).clicked(),
        )
        .inner;
    if clicked {
        out.push(Command::ToggleUnits);
    }
}

/// A window being dragged in Interactive mode.
#[derive(Clone)]
struct WinDrag {
    hwnd: isize,
    /// Desktop point grabbed, and the window's bounds then.
    grab: (i32, i32),
    rect: IRect,
    /// The pointer's last desktop point over a preview.
    last: (i32, i32),
}

fn win_drag_id() -> Id {
    Id::unique("interactive_drag")
}

/// A canvas point over a preview → desktop pixels.
fn to_desktop(map: &[(Rect, IRect)], p: egui::Pos2) -> Option<(i32, i32)> {
    map.iter().find(|(t, _)| t.contains(p)).map(|(t, m)| {
        (
            m.x + ((p.x - t.left()) / t.width() * m.w as f32) as i32,
            m.y + ((p.y - t.top()) / t.height() * m.h as f32) as i32,
        )
    })
}

/// The part of desktop rect `r` on monitor `m`, drawn in preview `t`.
fn to_canvas(t: Rect, m: IRect, r: IRect) -> Option<Rect> {
    let v = previews::intersect(r, m)?;
    let (sx, sy) = (
        t.width() / m.w.max(1) as f32,
        t.height() / m.h.max(1) as f32,
    );
    Some(Rect::from_min_size(
        pos2(
            t.left() + (v.x - m.x) as f32 * sx,
            t.top() + (v.y - m.y) as f32 * sy,
        ),
        vec2(v.w as f32 * sx, v.h as f32 * sy),
    ))
}

/// An Interactive right-click's menu: the desktop point it landed on (Move Pointer Here),
/// and the window there, if any (its own menu below).
type PointerMenu = ((i32, i32), Option<isize>);

fn contains(r: &IRect, (x, y): (i32, i32)) -> bool {
    (r.x..r.right()).contains(&x) && (r.y..r.bottom()).contains(&y)
}

/// Interactive mode over one preview (PLAN.md §1, mockup 01): hover outlines the window
/// under the pointer and names it, click focuses it, double-click maximizes or restores
/// it, drag moves it (to another monitor too), right-click offers Move Pointer Here and
/// the window's menu.
pub(crate) fn interactive(
    ui: &mut Ui,
    app: &SeraphimApp,
    now: &Monitor,
    inner: Rect,
    map: &[(Rect, IRect)],
    empty_passes: bool,
    out: &mut Vec<Command>,
) {
    if !map.iter().any(|(t, _)| *t == inner) {
        return;
    }
    // Windows kept on top: a thin line in the On Top colour round each, on this tile
    // (hovered, the outline below is thicker).
    if let Some((_, screen)) = map.iter().find(|(t, _)| *t == inner) {
        for w in app.windows.iter().filter(|w| w.topmost) {
            if let Some(r) = to_canvas(inner, *screen, w.rect) {
                ui.painter().with_clip_rect(inner).rect_stroke(
                    r,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, theme::on_top()),
                    StrokeKind::Inside,
                );
            }
        }
    }
    // `empty_passes`: away from any window, a drag is left to what's under it (the
    // widget moves), unless a window drag is under way; clicks still come here, for
    // Move Pointer Here, and a double-click there does the widget's own (back to the
    // full window).
    let desktop_only = empty_passes
        && ui
            .ctx()
            .data(|d| d.get_temp::<WinDrag>(win_drag_id()))
            .is_none()
        && !ui
            .ctx()
            .pointer_hover_pos()
            .filter(|p| inner.contains(*p))
            .and_then(|p| to_desktop(map, p))
            .is_some_and(|at| app.windows.iter().any(|w| contains(&w.rect, at)));
    let resp = ui.interact(
        inner,
        Id::unique(("interactive", &now.key)),
        if desktop_only {
            Sense::click()
        } else {
            Sense::click_and_drag()
        },
    );
    if desktop_only && resp.double_clicked() {
        out.push(Command::WidgetMode);
    }
    // A click brings the window under it forward (once it's clearly not a double-click);
    // a double-click runs that window's double-click action without bringing it forward.
    // The pointer stays where it is: on a screen the audience sees it would show.
    let clicked_id = Id::unique(("clicked_window", &now.key));
    let at = resp.interact_pointer_pos().and_then(|p| to_desktop(map, p));
    // The window under a point on the desktop.
    let under = |at: (i32, i32)| {
        app.windows
            .iter()
            .find(|w| contains(&w.rect, at))
            .map(|w| w.hwnd)
    };
    if resp.clicked()
        && let Some(h) = at.and_then(under)
    {
        ui.ctx().data_mut(|d| d.insert_temp(clicked_id, h));
    }
    match crate::widgets::single_or_double(ui, &resp) {
        Some(crate::widgets::Clicks::Double) => {
            ui.ctx().data_mut(|d| d.remove::<isize>(clicked_id));
            if let Some(h) = at.and_then(under) {
                out.push(Command::RunPreferred(h));
            }
        }
        Some(crate::widgets::Clicks::Single) => {
            if let Some(h) = ui.ctx().data_mut(|d| d.remove_temp::<isize>(clicked_id)) {
                out.push(Command::FocusWindow(h));
            }
        }
        None => {}
    }
    // Right-click: Move Pointer Here, then the menu of the window there, if any (for the
    // spot and window at the click; the pointer then moves onto the menu).
    let menu_id = Id::unique(("window_menu", &now.key));
    if resp.secondary_clicked()
        && let Some(at) = at
    {
        let hit: PointerMenu = (at, under(at));
        ui.ctx().data_mut(|d| d.insert_temp(menu_id, hit));
    }
    if let Some((spot, hwnd)) = ui.ctx().data(|d| d.get_temp::<PointerMenu>(menu_id)) {
        // In the widget, in a window of its own: the widget is too small to hold it.
        let shown = crate::widgets::context_menu(&resp, empty_passes, |ui| {
            if crate::widgets::menu_row(
                ui,
                Some(Icon::Cursor1),
                &app.i18n.t("pointer-here"),
                None,
                !app.is_demo(),
            )
            .on_hover_text(app.i18n.t("pointer-here-tip"))
            .clicked()
            {
                out.push(Command::MovePointer(spot.0, spot.1));
                ui.close();
            }
            if let Some(w) = hwnd.and_then(|h| app.windows.iter().find(|w| w.hwnd == h)) {
                crate::widgets::menu_separator(ui);
                window_menu(ui, app, w, out);
            }
        });
        if !shown {
            ui.ctx().data_mut(|d| d.remove::<PointerMenu>(menu_id));
        }
    }
    let drag: Option<WinDrag> = ui.ctx().data(|d| d.get_temp(win_drag_id()));
    if resp.drag_stopped() {
        if let Some(d) = drag {
            let (dx, dy) = (d.last.0 - d.grab.0, d.last.1 - d.grab.1);
            // The monitor grabbed on and the one dropped on: another monitor sends the
            // window there, sized for it; the same one just moves it.
            let screen = |p: (i32, i32)| map.iter().map(|(_, m)| *m).find(|m| contains(m, p));
            match (screen(d.grab), screen(d.last)) {
                // Shift held at the drop: no question, even onto an audience screen.
                (Some(from), Some(to)) if from != to => out.push(Command::SendWindow {
                    hwnd: d.hwnd,
                    rect: seraphim_core::layout::send_window(d.rect, d.grab, d.last, from, to),
                    unasked: ui.input(|i| i.modifiers.shift),
                }),
                _ if dx != 0 || dy != 0 => out.push(Command::MoveWindow {
                    hwnd: d.hwnd,
                    dx,
                    dy,
                }),
                _ => {}
            }
        }
        ui.ctx().data_mut(|d| d.remove::<WinDrag>(win_drag_id()));
        return;
    }
    if drag.is_some() {
        return;
    }
    let Some(p) = resp.hover_pos() else { return };
    let Some(at) = to_desktop(map, p) else { return };
    let Some(w) = app.windows.iter().find(|w| contains(&w.rect, at)) else {
        return;
    };
    // Outlined on every preview it's on (a window across two monitors, on both). One
    // kept on top: in its colour, as its menu item.
    let colour = if w.topmost {
        theme::on_top()
    } else {
        theme::accent()
    };
    for (tile, screen) in map {
        if let Some(hl) = to_canvas(*tile, *screen, w.rect) {
            ui.painter().with_clip_rect(*tile).rect_stroke(
                hl,
                CornerRadius::ZERO,
                Stroke::new(2.0, colour),
                StrokeKind::Inside,
            );
        }
    }
    let tip = if w.elevated {
        app.i18n
            .t_args("window-admin-tip", &[("title", w.title.clone().into())])
    } else {
        w.title.clone()
    };
    let resp = resp.on_hover_text_at_pointer(tip);
    if resp.drag_started() {
        let d = WinDrag {
            hwnd: w.hwnd,
            grab: at,
            rect: w.rect,
            last: at,
        };
        ui.ctx().data_mut(|x| x.insert_temp(win_drag_id(), d));
    }
}

/// A window's menu: front / back, Always on Top; Maximize (or Restore) and the
/// full-screen keystrokes that fit this app, each with a box to make it what a
/// double-click does for it; then Minimize and Close.
fn window_menu(
    ui: &mut Ui,
    app: &SeraphimApp,
    w: &seraphim_win::winlist::TopWindow,
    out: &mut Vec<Command>,
) {
    use crate::widgets::{menu_check_row, menu_row, menu_separator};
    use seraphim_core::winactions::Preferred;
    use seraphim_win::winlist::WindowCommand;
    let t = |id: &str| app.i18n.t(id);
    let act = |ui: &mut Ui, out: &mut Vec<Command>, cmd: WindowCommand| {
        out.push(Command::Window(w.hwnd, cmd));
        ui.close();
    };
    if menu_row(ui, Some(Icon::ArrowUp), &t("win-front"), None, true).clicked() {
        act(ui, out, WindowCommand::BringToFront);
    }
    if menu_row(ui, Some(Icon::ArrowDown), &t("win-back"), None, true).clicked() {
        act(ui, out, WindowCommand::SendToBack);
    }
    // Always on Top: the pin, filled and in the On Top colour while on.
    let pin = if w.topmost {
        Icon::PinFilled
    } else {
        Icon::Pin
    };
    let tint = w.topmost.then(theme::on_top);
    if crate::widgets::menu_row_tinted(ui, Some(pin), &t("win-on-top"), None, !w.elevated, tint)
        .clicked()
    {
        act(ui, out, WindowCommand::OnTop(!w.topmost));
    }
    menu_separator(ui);
    // Keystrokes reach only apps that don't run as administrator.
    let can_type = !w.elevated && !w.exe.is_empty();
    let preferred = app.settings.window_actions.preferred(&w.exe);
    let check_tip = t("win-preferred-tip");
    // Maximize, or Restore while it's maximized: what a click does now.
    let (pick, run) = menu_check_row(
        ui,
        preferred == Preferred::MaximizeRestore,
        &t(if w.maximized {
            "win-restore"
        } else {
            "win-maximize"
        }),
        &check_tip,
        !w.exe.is_empty(),
    );
    if pick {
        out.push(Command::SetPreferred(
            w.exe.clone(),
            Preferred::MaximizeRestore,
        ));
    }
    if run {
        let cmd = if w.maximized {
            WindowCommand::Restore
        } else {
            WindowCommand::Maximize
        };
        act(ui, out, cmd);
    }
    for k in app.settings.window_actions.keystrokes(&w.exe) {
        let (pick, run) = menu_check_row(
            ui,
            preferred == Preferred::Keys(k),
            &app.i18n
                .t_args("win-send-keys", &[("keys", k.to_string().into())]),
            &check_tip,
            can_type,
        );
        if pick {
            out.push(Command::SetPreferred(w.exe.clone(), Preferred::Keys(k)));
        }
        if run {
            act(ui, out, WindowCommand::Keys(k));
        }
    }
    menu_separator(ui);
    if menu_row(ui, Some(Icon::Subtract), &t("win-minimize"), None, true).clicked() {
        act(ui, out, WindowCommand::Minimize);
    }
    if menu_row(ui, Some(Icon::Close), &t("win-close"), Some("Alt+F4"), true).clicked() {
        act(ui, out, WindowCommand::Close);
    }
}

/// What the Windows menu holds over its windows, at most: four rows and the separator.
const WINDOWS_MENU_TOP: f32 = 4.0 * crate::widgets::MENU_ITEM_H + 9.0;

/// The monitor number's Windows menu: bring every window here, minimize or restore the
/// ones on this monitor, then this monitor's windows to jump to.
fn windows_menu(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    use crate::widgets::{menu_begin, menu_row, menu_separator};
    let t = |id: &str| app.i18n.t(id);
    menu_begin(ui);
    if menu_row(
        ui,
        Some(Icon::FolderMoveTo),
        &t("bring-windows-here"),
        None,
        true,
    )
    .clicked()
    {
        out.push(Command::BringWindowsHere(app.screen_area(m)));
        ui.close();
    }
    if menu_row(ui, Some(Icon::Subtract), &t("minimize-all"), None, true).clicked() {
        out.push(Command::MinimizeAll(app.screen_area(m)));
        ui.close();
    }
    if menu_row(ui, Some(Icon::Popup), &t("restore-all"), None, true).clicked() {
        out.push(Command::RestoreAll(app.screen_area(m)));
        ui.close();
    }
    if app.demo_can_unplug(&m.key)
        && menu_row(ui, Some(Icon::ScreenOff), &t("demo-disconnect"), None, true).clicked()
    {
        out.push(Command::DemoConnect(m.key.clone(), false));
        ui.close();
    }
    let here: Vec<&seraphim_win::winlist::TopWindow> = app
        .windows
        .iter()
        .filter(|w| {
            m.rect
                .contains(w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2)
        })
        .collect();
    if here.is_empty() {
        return;
    }
    menu_separator(ui);
    // Titles longer than the menu's widest are shortened by the row, with …
    crate::widgets::menu_scroll(ui, WINDOWS_MENU_TOP, |ui| {
        for w in here {
            if menu_row(ui, Some(Icon::Application), &w.title, None, !w.elevated).clicked() {
                out.push(Command::FocusWindow(w.hwnd));
                ui.close();
            }
        }
    });
}

/// While a window is dragged: its outline at the new place, on every preview it touches.
pub(crate) fn window_drag_ghost(ui: &Ui, map: &[(Rect, IRect)]) {
    let Some(mut d) = ui.ctx().data(|x| x.get_temp::<WinDrag>(win_drag_id())) else {
        return;
    };
    if !ui.input(|i| i.pointer.any_down()) {
        ui.ctx().data_mut(|x| x.remove::<WinDrag>(win_drag_id()));
        return;
    }
    if let Some(at) = ui
        .ctx()
        .pointer_latest_pos()
        .and_then(|p| to_desktop(map, p))
    {
        d.last = at;
    }
    let moved = IRect::new(
        d.rect.x + d.last.0 - d.grab.0,
        d.rect.y + d.last.1 - d.grab.1,
        d.rect.w,
        d.rect.h,
    );
    for (t, m) in map {
        if let Some(r) = to_canvas(*t, *m, moved) {
            let p = ui.painter().with_clip_rect(*t);
            p.rect_filled(r, CornerRadius::ZERO, theme::accent().gamma_multiply(0.18));
            p.rect_stroke(
                r,
                CornerRadius::ZERO,
                Stroke::new(2.0, theme::accent()),
                StrokeKind::Inside,
            );
        }
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    ui.ctx().data_mut(|x| x.insert_temp(win_drag_id(), d));
}

/// The current shape of a monitor whose staged shape or place differs: a sparsely dotted
/// outline (a disconnected monitor's is dashed) with "MOVED" in its middle, and in its
/// corner the monitor's number, its name, and its model and size under them (as its
/// tile's header, greyed).
fn before_outline(ui: &Ui, r: Rect, label: &str, dashed: bool, m: &Monitor) {
    let p = ui.painter();
    outline_word(ui, r, label, !dashed, theme::TEXT3);
    let word_h = 14.0;
    if r.height() < word_h + 8.0 || r.width() < 70.0 {
        return;
    }
    // Which monitor it is, when there's room above the word.
    let badge = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(22.0, 22.0));
    if r.height() >= word_h + 2.0 * (badge.height() + 12.0) {
        crate::widgets::number_badge(
            ui,
            badge,
            m.number,
            egui::FontId::new(12.0, theme::semibold()),
            // As an unselected tile's number.
            NUMBER_FILL,
            NUMBER_STROKE,
            false,
        );
        let text_left = badge.right() + 7.0;
        let text_w = r.right() - 8.0 - text_left;
        if text_w > 30.0 {
            let name = truncated(ui, &specs::title(m), theme::body(), theme::TEXT3, text_w);
            let name_h = name.size().y;
            p.galley(pos2(text_left, badge.top() - 2.0), name, theme::TEXT3);
            // The model (when a nickname took its place) and the size.
            let under: Vec<String> = m
                .nickname
                .is_some()
                .then(|| m.model())
                .into_iter()
                .chain(specs::inches(m))
                .collect();
            if !under.is_empty() {
                let g = truncated(ui, &under.join(" · "), theme::small(), theme::TEXT3, text_w);
                p.galley(pos2(text_left, badge.top() - 2.0 + name_h), g, theme::TEXT3);
            }
        }
    }
}

/// A monitor of the current profile that isn't connected, where the profile has it: a
/// dashed outline with "DISCONNECTED" in its middle, under the tiles, and above it a
/// header as a tile's, without a number: its role mark, its nickname (or model), then
/// the model (when nicknamed) and brand. A click selects it (the Inspector shows what's
/// known of it), but its settings can't be changed; it can be dragged by its outline,
/// header or resolution, to stage moving it in the profile, and its number square takes it
/// out of the profile. Neither while the Queue is hidden (the Inspector closed). A linked
/// projector has Power On in the outline's middle. The drag's response, when it can be
/// dragged.
fn disconnected_outline(
    ui: &mut Ui,
    app: &SeraphimApp,
    r: Rect,
    d: &seraphim_core::profiles::ProfileDisplay,
    at: IRect,
    out: &mut Vec<Command>,
) -> Option<egui::Response> {
    let editable = !app.read_only();
    // Drag to move it; double-click to mark it as a screen the audience sees, or not, as
    // a tile's number.
    let drags = editable;
    let audience = app.is_audience(&d.key);
    let mut tip = app.i18n.t(if audience {
        "audience-on-tip"
    } else {
        "audience-tip"
    });
    if drags {
        tip = format!("{}\n{tip}", app.i18n.t("canvas-disconnected-move-tip"));
    }
    // As a tile's header: the Show square and the eye at the right, for its screen when
    // it's back (a stand-in takes the commands: they set up its saved show).
    let m = d.stand_in(at);
    // Above the outline, as a tile's with previews on; inside it with them off, as every
    // tile's then.
    let preview = app.settings.ui.preview;
    let head = if preview {
        Rect::from_min_size(
            pos2(r.left(), r.top() - HEADER_GAP - HEADER_H),
            vec2(r.width(), HEADER_H),
        )
    } else {
        let inner = r.shrink2(vec2(12.0, 10.0));
        Rect::from_min_size(inner.min, vec2(inner.width(), HEADER_H))
    };
    // As a tile's specs, under it (or under the header inside it): only its resolution
    // (the rest waits for the monitor).
    let spec_at = if preview {
        pos2(r.left() + 2.0, r.bottom() + SPEC_GAP)
    } else {
        pos2(head.left(), head.bottom() + 8.0)
    };
    let footer = Rect::from_min_size(spec_at, vec2(r.width() - 2.0, SPEC_LINE_H));
    // The outline, its header and its resolution line take the drag (the header's
    // controls, made after, keep their clicks).
    let whole = ui.interact(
        r.union(head).union(footer),
        Id::unique(("move disconnected", &d.key)),
        if drags {
            Sense::click_and_drag()
        } else {
            Sense::click()
        },
    );
    if whole.double_clicked() {
        out.push(Command::ToggleAudience(d.key.clone()));
    } else if whole.clicked() || whole.drag_started() {
        out.push(Command::Select(d.key.clone()));
    }
    if app.demo_unplugged(&d.key) {
        whole.context_menu(|ui| {
            crate::widgets::menu_begin(ui);
            let label = app.i18n.t("demo-connect");
            if crate::widgets::menu_row(ui, Some(Icon::Screen), &label, None, true).clicked() {
                out.push(Command::DemoConnect(d.key.clone(), true));
                ui.close();
            }
        });
    }
    let whole = whole.on_hover_text(tip);
    let resp = drags.then(|| whole.on_hover_cursor(egui::CursorIcon::Grab));
    let line_y = head.center().y;
    let (show_square, show_eye) = if app.is_duplicate(&m) {
        (false, false)
    } else {
        header_controls(head.width())
    };
    let mut right = head.right() - EYE_MARGIN;
    if show_square {
        let square = Rect::from_center_size(pos2(right - BADGE / 2.0, line_y), vec2(BADGE, BADGE));
        super::patterns::swatch(ui, app, &m, square, super::patterns::SwatchAt::Canvas, out);
        right = square.left() - EYE_GAP;
    }
    if show_eye {
        let eye = Rect::from_center_size(pos2(right - BADGE / 2.0, line_y), vec2(BADGE, BADGE));
        crate::widgets::blackout_eye(
            ui,
            app,
            &m.gdi_name,
            eye,
            Id::unique(("disconnected eye", &d.key)),
            out,
        );
        right = eye.left();
    }
    // A projector on its way on: how long it's been, in place of the word.
    let warming = app
        .projector_address(&d.key)
        .and_then(|a| app.projector_status(a))
        .and_then(|s| super::projector::progress(&app.i18n, s));
    // A screen the audience sees: red (tally), dashed all the same; selected, the
    // accent (as a tile's border).
    let color = if warming.is_some() {
        theme::WARNING
    } else if app.is_audience(&d.key) {
        theme::DANGER
    } else if app.selected.as_ref() == Some(&d.key) {
        theme::accent()
    } else {
        theme::GONE
    };
    // In its middle: that; or a projector's Power On; else the word.
    let power = super::power::PowerButton::disconnected(app, &d.key);
    // Below the header and the resolution when they're inside it: a click meant for the
    // header's controls mustn't switch the projector on.
    let room = if preview {
        r
    } else {
        Rect::from_min_max(pos2(r.left(), footer.bottom().min(r.bottom())), r.max)
    };
    let power_id = Id::unique(("canvas power", &d.key));
    match (warming, power) {
        (Some(w), _) => {
            outline_word(ui, r, &w.to_uppercase(), false, color);
            // Where Power On was: it takes a double-click's second click, which would
            // otherwise reach the outline and flip the audience mark.
            let at = Rect::from_center_size(room.center(), vec2(WARMING_W, BADGE));
            ui.interact(at.intersect(room), power_id, Sense::click());
        }
        (None, Some(power)) => {
            outline(ui, r, false, color);
            power.show_centred(ui, room, BADGE, power_id, out);
        }
        (None, None) => {
            outline_word(ui, r, &app.i18n.t("canvas-disconnected"), false, color);
        }
    }
    disconnected_header(ui, app, head, right, d, out);
    ui.painter().with_clip_rect(ui.clip_rect()).text(
        spec_at,
        Align2::LEFT_TOP,
        format!("{} × {}", d.mode.width, d.mode.height),
        theme::small(),
        theme::GONE,
    );
    resp
}

/// The header of a disconnected monitor's outline, in `head` up to `right`: as a
/// tile's, in the muted colour, with the Remove from Setup button in its number square
/// (bordered as the outline is) and the role mark before its name.
fn disconnected_header(
    ui: &mut Ui,
    app: &SeraphimApp,
    head: Rect,
    right: f32,
    d: &seraphim_core::profiles::ProfileDisplay,
    out: &mut Vec<Command>,
) {
    let id = d.key.id();
    let nickname = app
        .settings
        .monitors
        .get(&id)
        .and_then(|p| p.nickname.clone());
    // Epson's maker code is on Samsung's laptop panels too: said of a linked projector.
    let epson = d.key.pnp_id == seraphim_core::projector::EPSON_PNP
        && app.projector_address(&d.key).is_some();
    let brand = if epson {
        "Epson".to_owned()
    } else {
        seraphim_core::vendors::short_name(&d.key.pnp_id)
            .map_or_else(|| d.key.pnp_id.clone(), str::to_owned)
    };
    // The profile keeps the name it had when saved: the nickname then, or the model.
    let (title, model) = match nickname {
        Some(n) if n != d.name => (n, Some(d.name.clone())),
        Some(n) => (n, None),
        None => (d.name.clone(), None),
    };
    let under: Vec<String> = model.into_iter().chain([brand]).collect();
    let header = Rect::from_min_max(head.min, pos2(right - 6.0, head.bottom()));
    // As a tile's number badge: its border as the outline's.
    let badge = Rect::from_min_size(
        pos2(header.left(), header.center().y - 15.0),
        vec2(30.0, 30.0),
    );
    let audience = app.is_audience(&d.key);
    let stroke = if audience {
        theme::DANGER
    } else if app.selected.as_ref() == Some(&d.key) {
        theme::accent()
    } else {
        theme::GONE
    };
    ui.painter().rect_stroke(
        badge,
        CornerRadius::ZERO,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    // In it, the button that takes it out of the setup.
    if app.read_only() {
        let at = Rect::from_center_size(badge.center(), Vec2::splat(theme::ICON));
        Icon::ScreenOff.paint(ui, at, theme::GONE);
    } else {
        let id = Id::unique(("forget display", &d.key));
        forget_button(ui, app, badge, id, &d.key, theme::GONE, out);
    }
    let band = Rect::from_min_max(pos2(badge.right() + 9.0, header.top()), header.max);
    let w = band.width();
    if w < 30.0 {
        return;
    }
    // The role mark, as a tile's: double-clicked, it marks the screen as one the
    // audience sees, or not.
    let marker = Rect::from_min_size(
        pos2(band.left(), badge.top() + MARKER_DROP),
        vec2(theme::ICON_SMALL, theme::ICON_SMALL),
    );
    let resp = ui
        .interact(marker, Id::unique(("gone marker", &d.key)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let color = if resp.hovered() {
        theme::TEXT
    } else {
        theme::GONE
    };
    crate::widgets::monitor_marker(ui, marker, false, audience, color);
    match crate::widgets::mark_clicks(ui, &resp, marker.expand(3.0)) {
        Some(crate::widgets::MarkClick::Audience) => {
            out.push(Command::ToggleAudience(d.key.clone()));
        }
        Some(crate::widgets::MarkClick::Primary) if !app.read_only() => {
            out.push(Command::StagePrimary(d.key.clone()));
        }
        _ => {}
    }
    resp.on_hover_text(app.i18n.t(if audience {
        "audience-on-tip"
    } else {
        "audience-tip"
    }));
    // As a connected one's: the name's capitals centred on the mark, and what's under it
    // from the mark's left, level with the square's bottom.
    let title_left = marker.right() + 6.0;
    let font = theme::title();
    let cap = font.size * crate::widgets::CAP_HEIGHT;
    let title = truncated(ui, &title, font, theme::GONE, band.right() - title_left);
    let top = marker.center().y - cap / 2.0 - (crate::widgets::baseline(&title) - cap);
    let font = crate::views::inspector::sub_font();
    let under = truncated(ui, &under.join(" · "), font, theme::GONE, w);
    let p = ui.painter().with_clip_rect(band);
    p.galley(pos2(title_left, top), title, theme::GONE);
    let at = pos2(band.left(), badge.bottom() - under.size().y);
    p.galley(at, under, theme::GONE);
}

/// The Remove from Setup button in `at` (`id` its own in each place), in `color`:
/// stages taking a disconnected monitor out of the current profile. No background, as
/// the eye over a tile.
pub(crate) fn forget_button(
    ui: &mut Ui,
    app: &SeraphimApp,
    at: Rect,
    id: Id,
    key: &MonitorKey,
    color: Color32,
    out: &mut Vec<Command>,
) {
    let square = Rect::from_center_size(at.center(), vec2(BADGE, BADGE));
    let resp = ui
        .interact(square, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let color = if resp.hovered() { theme::TEXT } else { color };
    Icon::ScreenOff.paint(ui, square.shrink((BADGE - theme::ICON) / 2.0), color);
    if resp.clicked() {
        out.push(Command::ForgetDisplay(key.clone()));
    }
    resp.on_hover_text(app.i18n.t("canvas-forget-tip"));
}

/// How wide a click is taken over a projector warming up: wider than Power On was.
const WARMING_W: f32 = 140.0;

/// A dashed (or `dotted`) outline with `word` in its middle, where it has room, in `color`.
pub(super) fn outline_word(ui: &Ui, r: Rect, word: &str, dotted: bool, color: Color32) {
    outline(ui, r, dotted, color);
    if r.width() < 70.0 || r.height() < 24.0 {
        return;
    }
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        word,
        egui::FontId::new(10.5, theme::semibold()),
        color,
    );
}

/// A dashed (or `dotted`) outline.
fn outline(ui: &Ui, r: Rect, dotted: bool, color: Color32) {
    if !dotted {
        dashed_rect(ui, r, color);
        return;
    }
    let c = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    let dots = egui::Shape::dotted_line(&c, color, MOVED_DOT_GAP, 1.0);
    ui.painter().extend(dots);
}

/// Points between a MOVED outline's dots: sparse, against DISCONNECTED's dashes.
const MOVED_DOT_GAP: f32 = 7.0;

/// An alignment guide in Physical: the aligned edges of both tiles, joined where the
/// canvas doesn't draw them in line.
fn draw_edge_guide(ui: &Ui, mine: Rect, theirs: Rect, a: &layout::Aligned) {
    let edge = |r: Rect, at: f32| {
        if a.horizontal {
            let y = r.top() + r.height() * at;
            [pos2(r.left(), y), pos2(r.right(), y)]
        } else {
            let x = r.left() + r.width() * at;
            [pos2(x, r.top()), pos2(x, r.bottom())]
        }
    };
    let (m, t) = (edge(mine, a.mine), edge(theirs, a.theirs));
    // From the far end of one to the far end of the other, through their near ends.
    let mine_first = if a.horizontal {
        mine.center().x <= theirs.center().x
    } else {
        mine.center().y <= theirs.center().y
    };
    let line = if mine_first {
        [m[0], m[1], t[0], t[1]]
    } else {
        [t[0], t[1], m[0], m[1]]
    };
    ui.painter().extend(egui::Shape::dashed_line(
        &line,
        Stroke::new(1.0, theme::accent()),
        4.0,
        3.0,
    ));
}

/// An alignment guide while dragging: a dashed accent line across the aligned edges.
fn draw_guide(ui: &Ui, frame: Rect, g: &layout::Guide) {
    let map = |x: i32, y: i32| {
        pos2(
            frame.left() + x as f32 * frame.width(),
            frame.top() + y as f32 * frame.height(),
        )
    };
    let (a, b) = if g.horizontal {
        (map(g.from, g.at), map(g.to, g.at))
    } else {
        (map(g.at, g.from), map(g.at, g.to))
    };
    ui.painter().extend(egui::Shape::dashed_line(
        &[a, b],
        Stroke::new(1.0, theme::accent()),
        4.0,
        3.0,
    ));
}

/// The preview turned by quarter turns clockwise to fill `r` (a staged rotation).
pub(crate) fn rotated_image(p: &egui::Painter, tex: egui::TextureId, r: Rect, turns: usize) {
    let uv = [
        pos2(0.0, 0.0),
        pos2(1.0, 0.0),
        pos2(1.0, 1.0),
        pos2(0.0, 1.0),
    ];
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ];
    let mut mesh = egui::Mesh::with_texture(tex);
    for (i, c) in corners.iter().enumerate() {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *c,
            uv: uv[(i + 4 - turns % 4) % 4],
            color: Color32::WHITE,
        });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    p.add(egui::Shape::mesh(mesh));
}

/// A picture `size` big (as it is, not turned) turned `deg` clockwise about `center`.
pub(crate) fn turned_image(
    p: &egui::Painter,
    tex: egui::TextureId,
    center: egui::Pos2,
    size: Vec2,
    deg: u32,
    flip: seraphim_core::settings::MediaFlip,
) {
    let a = (deg % 360) as f32 * std::f32::consts::PI / 180.0;
    let rot = egui::emath::Rot2::from_angle(a);
    let half = size / 2.0;
    let corners = [
        vec2(-half.x, -half.y),
        vec2(half.x, -half.y),
        vec2(half.x, half.y),
        vec2(-half.x, half.y),
    ];
    // Mirrored by reading the picture from its other side.
    let (left, right) = match flip {
        seraphim_core::settings::MediaFlip::Horizontal => (1.0, 0.0),
        _ => (0.0, 1.0),
    };
    let (t, b) = match flip {
        seraphim_core::settings::MediaFlip::Vertical => (1.0, 0.0),
        _ => (0.0, 1.0),
    };
    let uv = [pos2(left, t), pos2(right, t), pos2(right, b), pos2(left, b)];
    let mut mesh = egui::Mesh::with_texture(tex);
    for (c, uv) in corners.iter().zip(uv) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + rot * *c,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    p.add(egui::Shape::mesh(mesh));
}

/// The size a picture `iw`×`ih` is drawn at on a `w`×`h` screen, as it is (not turned):
/// turned `deg`, its box is fitted as `fit` says, then scaled by `scale`.
pub(crate) fn media_size(
    (iw, ih): (f32, f32),
    (w, h): (f32, f32),
    fit: seraphim_core::settings::ImageFit,
    scale: f32,
    deg: u32,
) -> Vec2 {
    use seraphim_core::settings::ImageFit;
    let (iw, ih) = (iw.max(1.0), ih.max(1.0));
    let (bw, bh) = seraphim_core::patterns::rotated_box(f64::from(iw), f64::from(ih), deg);
    let (fx, fy) = (w / bw.max(1.0) as f32, h / bh.max(1.0) as f32);
    let (kx, ky) = match fit {
        // The turned box is stretched to the screen: each of the picture's own sides
        // takes the scale of the screen axis it ends up along (its sides swap nearer a
        // quarter turn; exact at quarter turns).
        ImageFit::Stretch if (45..135).contains(&(deg % 180)) => (fy, fx),
        ImageFit::Stretch => (fx, fy),
        ImageFit::Cover => (fx.max(fy), fx.max(fy)),
        ImageFit::Fit | ImageFit::Tile => (fx.min(fy), fx.min(fy)),
    };
    vec2(iw * kx, ih * ky) * scale
}

/// The ☐ / ★ mark's top below the number badge's, as in the Inspector's header.
pub(crate) const MARKER_DROP: f32 = 2.0;

/// Side of a canvas grid dot, in points.
const DOT: f32 = 1.5;

/// 1 px dots every 16 px (`radial-gradient(circle, #2c2c2c 1px, transparent 1px) 0 0/16px 16px`).
///
/// One quad with a repeating tile, so the grid costs the same at any window size; the tile
/// is made once per pixel density and kept in egui's memory. The spacing is rounded to
/// whole pixels, so every dot looks the same at fractional scales and zoom.
fn dot_grid(ui: &Ui, rect: Rect) {
    let ctx = ui.ctx();
    let ppp = ctx.pixels_per_point();
    let id = Id::unique("canvas dot tile");
    let cached = ctx.data(|d| d.get_temp::<(f32, egui::TextureHandle)>(id));
    let texture = match cached {
        Some((at, t)) if at == ppp => t,
        _ => {
            let mut tile = dot_tile(ppp);
            crate::icons::guard_transparent(&mut tile);
            let t = ctx.load_texture(
                "canvas dot tile",
                tile,
                egui::TextureOptions::NEAREST_REPEAT,
            );
            ctx.data_mut(|d| d.insert_temp(id, (ppp, t.clone())));
            t
        }
    };
    // The tile is whole pixels (crisp dots), so it repeats every `n / ppp` points, within
    // half a pixel of GRID. On whole physical pixels, and counted from the window's
    // corner: every screen pixel then samples the middle of one texel, never the edge
    // between two, where nearest sampling flickers as the window moves.
    let rect = rect.round_to_pixels(ppp);
    let tile_pt = texture.size()[0] as f32 / ppp;
    let uv = Rect::from_min_max(
        (rect.min.to_vec2() / tile_pt).to_pos2(),
        (rect.max.to_vec2() / tile_pt).to_pos2(),
    );
    ui.painter_at(rect)
        .image(texture.id(), rect, uv, Color32::WHITE);
}

/// One grid cell at `ppp` physical pixels per point: a `DOT`-point square in the middle,
/// edges antialiased by how much of each pixel it covers, on transparent.
fn dot_tile(ppp: f32) -> egui::ColorImage {
    let n = (GRID * ppp).round().max(1.0) as usize;
    let (lo, hi) = (
        n as f32 / 2.0 - DOT * ppp / 2.0,
        n as f32 / 2.0 + DOT * ppp / 2.0,
    );
    // How much of pixel `i` (covering i..i+1) lies inside lo..hi.
    let cover = |i: usize| (hi.min(i as f32 + 1.0) - lo.max(i as f32)).clamp(0.0, 1.0);
    let pixels = (0..n * n)
        .map(|k| {
            let a = cover(k % n) * cover(k / n);
            theme::CANVAS_DOT.gamma_multiply(a)
        })
        .collect();
    egui::ColorImage::new([n, n], pixels)
}

/// Seraphim's own window drawn as an outline with ꙮ in its middle, without a fill, and
/// the floating Show panel's as an outline: black or white to stand out from what the
/// preview shows there. (Captured, the preview shows the window itself there.)
pub(crate) fn self_marker(ui: &Ui, app: &SeraphimApp, m: &Monitor, r: Rect) {
    let light = app.previews.light_under_self(&m.gdi_name);
    let (fg, shadow) = if light {
        (
            Color32::from_black_alpha(220),
            Color32::from_white_alpha(90),
        )
    } else {
        (
            Color32::from_white_alpha(230),
            Color32::from_black_alpha(110),
        )
    };
    let p = ui.painter().with_clip_rect(r);
    let sx = r.width() / m.rect.w.max(1) as f32;
    let sy = r.height() / m.rect.h.max(1) as f32;
    for (win, mark) in [(app.self_rect, true), (app.panel_rect, false)] {
        let Some(w) = win.and_then(|w| previews::intersect(w, m.rect)) else {
            continue;
        };
        let mapped = Rect::from_min_size(
            pos2(
                r.left() + (w.x - m.rect.x) as f32 * sx,
                r.top() + (w.y - m.rect.y) as f32 * sy,
            ),
            vec2(w.w as f32 * sx, w.h as f32 * sy),
        );
        p.rect_stroke(
            mapped,
            CornerRadius::ZERO,
            Stroke::new(1.0, shadow),
            StrokeKind::Outside,
        );
        p.rect_stroke(
            mapped,
            CornerRadius::ZERO,
            Stroke::new(1.0, fg),
            StrokeKind::Inside,
        );
        if mark {
            let size = (mapped.width().min(mapped.height()) * 0.4).clamp(8.0, 28.0);
            let glyph = Rect::from_center_size(mapped.center(), vec2(size, size));
            Icon::Seraphim.paint(ui, glyph.translate(vec2(1.0, 1.0)), shadow);
            Icon::Seraphim.paint(ui, glyph, fg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The square goes before the eye, and the number is never under either.
    #[test]
    fn narrow_headers_keep_the_number() {
        assert_eq!(header_controls(400.0), (true, true));
        let (sq, eye) = header_controls(BADGE * 3.0 + 4.0);
        assert!(!sq && eye, "room for the eye only");
        assert_eq!(header_controls(BADGE * 2.0), (false, false));
        for w in [40.0_f32, 70.0, 80.0, 100.0, 120.0] {
            let (sq, eye) = header_controls(w);
            let used = BADGE
                + if eye {
                    HEADER_CLEAR + BADGE + EYE_MARGIN
                } else {
                    0.0
                }
                + if sq { EYE_GAP + BADGE } else { 0.0 };
            assert!(used <= w || !eye, "{w}: number covered");
        }
    }

    /// The tile holds one dot of `DOT` points, centred, at any pixel density.
    #[test]
    fn dot_tile_is_one_centred_dot() {
        for ppp in [1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 3.0] {
            let tile = dot_tile(ppp);
            let n = tile.size[0];
            assert_eq!(tile.size, [n, n], "square tile at {ppp}");
            assert!(
                (n as f32 - GRID * ppp).abs() <= 0.5,
                "dots {n} px apart at {ppp}, want about {GRID} points"
            );
            let alpha = |x: usize, y: usize| f32::from(tile.pixels[y * n + x].a()) / 255.0;
            let area: f32 = (0..n * n).map(|k| alpha(k % n, k / n)).sum();
            let want = (DOT * ppp).powi(2);
            assert!(
                (area - want).abs() < 0.1 * want,
                "dot area at {ppp}: {area} px², want {want}"
            );
            for y in 0..n {
                for x in 0..n {
                    let mirrored = alpha(n - 1 - x, n - 1 - y);
                    assert!(
                        (alpha(x, y) - mirrored).abs() < 0.01,
                        "dot off centre at {ppp} ({x}, {y})"
                    );
                }
            }
        }
    }
}
