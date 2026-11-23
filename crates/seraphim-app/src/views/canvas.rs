//! The Graphical canvas (mockup `.canvas`): monitors drawn to scale on a dot grid, each
//! with a header above (number, primary marker, title, subtitle) and spec lines below,
//! or everything inside the box when previews are off. Pixels / Physical sits in the
//! bottom-left corner. Each box shows the monitor's live preview while Preview is on.

use std::collections::HashMap;

use egui::emath::GuiRounding as _;
use egui::{
    Align2, CentralPanel, Color32, CornerRadius, Frame, Id, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use seraphim_core::layout::{self, Bands, RectF};
use seraphim_core::model::{IRect, Monitor, MonitorKey};
use seraphim_core::settings::CanvasUnits;

use crate::app::{Command, Displays, SeraphimApp};
use crate::icons::Icon;
use crate::widgets::{Btn, truncated};
use crate::{previews, specs, theme, views};

const GRID: f32 = 16.0;
const HEADER_H: f32 = 34.0;
const HEADER_GAP: f32 = 6.0;
const SPEC_LINE_H: f32 = 17.0;
const SPEC_GAP: f32 = 7.0;
/// Below this tile width the header collapses to the number badge (tooltip has the name).
const COMPACT_W: f32 = 110.0;
/// Fill of a monitor box while there's no live preview.
const BOX_FILL: egui::Color32 = egui::Color32::from_rgb(0x26, 0x26, 0x2a);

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
            if app.interactive_active() {
                interactive_hints(ui, app, rect);
            }
            units_button(ui, app, rect, out);
            super::usage::readout(
                ui,
                app,
                pos2(rect.right() - 12.0, rect.top() + 10.0),
                Align2::RIGHT_TOP,
            );
        });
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

fn tiles(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let current = app.monitors();
    // Tiles show the staged setup; what's connected now shows as BEFORE outlines.
    let staged = app.staging.overlay(current);
    let all: &[Monitor] = &staged;
    // Mirroring monitors get no tile of their own: their header floats above the
    // source's, joined by a cable (mockup 06e).
    let monitors: Vec<&Monitor> = all.iter().filter(|m| m.mirror_of.is_none()).collect();
    let preview = app.settings.ui.preview;
    let pixels = app.settings.ui.canvas_units == CanvasUnits::Pixels;
    // Monitors whose shape or place differs from now (Pixels only).
    let shift = app.staging.shift(current);
    let before: Vec<IRect> = if pixels {
        monitors
            .iter()
            .filter_map(|m| {
                let c = current
                    .iter()
                    .find(|c| c.key == m.key && c.mirror_of.is_none())?;
                let r = IRect::new(c.rect.x + shift.0, c.rect.y + shift.1, c.rect.w, c.rect.h);
                (r != m.rect).then_some(r)
            })
            .collect()
    } else {
        Vec::new()
    };
    let (world, max_scale) = match app.settings.ui.canvas_units {
        CanvasUnits::Pixels => (
            monitors
                .iter()
                .map(|m| RectF::from(m.rect))
                .chain(before.iter().map(|r| RectF::from(*r)))
                .collect::<Vec<_>>(),
            0.3,
        ),
        CanvasUnits::Physical => {
            let input: Vec<_> = monitors.iter().map(|m| (m.rect, m.size_mm())).collect();
            (layout::physical(&input), 1.2)
        }
    };
    let bands = if preview {
        Bands {
            header: f64::from(HEADER_H + HEADER_GAP),
            footer: f64::from(SPEC_GAP + 2.0 * SPEC_LINE_H + 6.0),
            margin: 28.0,
            max_scale,
        }
    } else {
        Bands {
            header: 0.0,
            footer: 0.0,
            margin: 28.0,
            max_scale,
        }
    };
    // Keep the bottom strip (Pixels / Physical, audio controls) clear, and room above
    // the tiles for floating mirror headers.
    let mirror_room = if all.iter().any(|m| m.mirror_of.is_some()) {
        MIRROR_RISE
    } else {
        0.0
    };
    let area = RectF::new(
        f64::from(rect.left()),
        f64::from(rect.top() + mirror_room),
        f64::from(rect.width()),
        f64::from(rect.height() - theme::BUTTON_H - 12.0 - mirror_room).max(1.0),
    );
    let fitted = layout::fit(&world, area, bands);
    let ppp = ui.pixels_per_point();
    let mut rects: Vec<Rect> = fitted
        .rects
        .iter()
        .map(|r| {
            Rect::from_min_size(pos2(r.x as f32, r.y as f32), vec2(r.w as f32, r.h as f32))
                .round_to_pixels(ppp)
        })
        .collect();
    let before_rects = rects.split_off(monitors.len());
    for r in &before_rects {
        before_outline(ui, *r, &app.i18n.t("before"));
    }
    let scale = fitted.scale as f32;
    // Dragging (Pixels only): the tile follows the pointer, snapped to touch the others.
    let mut guides: Vec<(Rect, layout::Guide)> = Vec::new();
    // A drag left over from a release this view didn't see (view switched mid-drag).
    if !ui.input(|i| i.pointer.any_down()) {
        ui.ctx().data_mut(|d| d.remove::<Drag>(drag_id()));
    }
    let drag: Option<Drag> = ui.ctx().data(|d| d.get_temp(drag_id()));
    if let Some(d) = &drag
        && let Some(i) = monitors.iter().position(|m| m.key == d.key)
    {
        let pointer = ui.ctx().pointer_latest_pos().unwrap_or(d.grab);
        let delta = (pointer - d.grab) / scale.max(1e-6);
        let proposed = IRect::new(
            d.start.x + delta.x.round() as i32,
            d.start.y + delta.y.round() as i32,
            d.start.w,
            d.start.h,
        );
        let others = app.staging.others(&d.key);
        let threshold = if app.settings.canvas.snap {
            (app.settings.canvas.snap_threshold_px as f32 / scale.max(1e-6)).round() as i32
        } else {
            0
        };
        let (live, _) = layout::snap_drop(&others, proposed, threshold);
        let r0 = rects[i];
        let moved = vec2(
            (live.x - d.start.x) as f32 * scale,
            (live.y - d.start.y) as f32 * scale,
        );
        rects[i] = r0.translate(moved).round_to_pixels(ppp);
        if app.settings.canvas.guides {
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
            rect.right() - 12.0 - theme::BUTTON_H,
            rect.bottom() - 12.0 - theme::BUTTON_H,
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
    let time = ui.input(|i| i.time);
    if let Some(s) = audio {
        views::audio::link(ui, s, output_tile.map(|(_, r)| r), mute, highlight, time);
        if output_tile.is_none() {
            let name = s
                .default_output()
                .map_or(String::new(), |o| o.friendly.clone());
            ui.interact(
                views::audio::badge_rect(mute),
                Id::unique("audio_badge"),
                Sense::hover(),
            )
            .on_hover_text(
                app.i18n
                    .t_args("external-output-tip", &[("name", name.into())]),
            );
        }
    }

    // Interactive mode: preview areas and the desktop rects they show (tiles whose staged
    // shape differs from now are left out: their picture is turned or stretched).
    let ia_map: Vec<(Rect, IRect)> = monitors
        .iter()
        .zip(&rects)
        .filter_map(|(m, r)| {
            let now = current.iter().find(|c| c.key == m.key)?;
            (now.rect.w == m.rect.w && now.rect.h == m.rect.h).then(|| (r.shrink(2.0), now.rect))
        })
        .collect();
    for (m, r) in monitors.iter().zip(&rects) {
        let resp = tile(ui, app, m, *r, preview, &ia_map, out);
        if pixels
            && resp.drag_started()
            && let Some(grab) = resp.interact_pointer_pos()
        {
            let d = Drag {
                key: m.key.clone(),
                start: m.rect,
                grab,
            };
            ui.ctx().data_mut(|x| x.insert_temp(drag_id(), d));
            out.push(Command::Select(m.key.clone()));
        }
        if resp.drag_stopped() {
            let drop: Option<(i32, i32)> = ui.ctx().data_mut(|x| {
                x.remove::<Drag>(drag_id());
                x.remove_temp(Id::unique("canvas_drop"))
            });
            if let Some((x, y)) = drop.filter(|&(x, y)| (x, y) != (m.rect.x, m.rect.y)) {
                out.push(Command::StageMove(m.key.clone(), x, y));
            }
        }
    }
    for (frame, g) in &guides {
        draw_guide(ui, *frame, g);
    }
    if app.interactive_active() {
        window_drag_ghost(ui, &ia_map);
    }
    for m in all.iter().filter(|m| m.mirror_of.is_some()) {
        if let Some(i) = monitors.iter().position(|t| Some(t.number) == m.mirror_of) {
            mirror_header(ui, app, m, rects[i], preview, rect, out);
        }
    }
    if let Some(s) = audio {
        if let Some((_, r)) = output_tile {
            views::audio::link_arrow(ui, r, highlight);
        }
        // Everything right of the Pixels / Physical button (about 120 px) is available.
        let row = Rect::from_min_max(pos2(rect.left() + 140.0, mute.top()), mute.max);
        views::audio::controls(ui, app, s, row, highlight, out);
    }
}

/// How far above the source's header a mirroring monitor's header floats.
const MIRROR_RISE: f32 = 84.0;
/// Padding between the collapsed tile's border and its header.
const MIRROR_PAD: Vec2 = vec2(10.0, 8.0);
/// How far left of the source's header it sits.
const MIRROR_SHIFT: f32 = 260.0;

/// A mirroring monitor as a tile collapsed to its full header (same box and border as a
/// preview tile, accent when selected), floating above-left of its source's header, with
/// an accent cable from under its badge into the left of the source's badge.
fn mirror_header(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    source: Rect,
    preview: bool,
    canvas: Rect,
    out: &mut Vec<Command>,
) {
    let source_header_top = if preview {
        source.top() - HEADER_GAP - HEADER_H
    } else {
        source.top() + 10.0
    };
    let source_badge = Rect::from_min_size(
        pos2(
            if preview {
                source.left()
            } else {
                source.left() + 12.0
            },
            source_header_top + HEADER_H / 2.0 - 15.0,
        ),
        vec2(30.0, 30.0),
    );
    // A tile collapsed to its header: the same box and border as a preview, with the
    // header inside it.
    let width = 320.0f32.min(canvas.width() - 24.0);
    let box_w = width + 2.0 * MIRROR_PAD.x;
    let box_h = HEADER_H + 2.0 * MIRROR_PAD.y;
    let left = (source_badge.left() - MIRROR_SHIFT)
        .clamp(canvas.left() + 12.0, canvas.right() - 12.0 - box_w);
    let top = (source_header_top - MIRROR_RISE).max(canvas.top() + 8.0);
    let tile = Rect::from_min_size(pos2(left, top), vec2(box_w, box_h));
    let rect = tile.shrink2(MIRROR_PAD);
    let selected = app.selected.as_ref() == Some(&m.key);
    let border = if selected {
        theme::ACCENT
    } else {
        theme::LINE2
    };
    ui.painter().rect_filled(tile, CornerRadius::ZERO, BOX_FILL);
    ui.painter().rect_stroke(
        tile,
        CornerRadius::ZERO,
        Stroke::new(2.0, border),
        StrokeKind::Inside,
    );
    let resp = ui.interact(tile, Id::unique(("mirror", &m.key)), Sense::click());
    if resp.clicked() {
        out.push(Command::Select(m.key.clone()));
    }
    header(ui, app, m, rect, selected, out);

    // The cable: straight down, one smooth elliptical corner, straight across.
    let badge = Rect::from_min_size(pos2(rect.left(), rect.center().y - 15.0), vec2(30.0, 30.0));
    // Leaves from the collapsed tile's bottom edge, under the badge.
    let start = pos2(badge.center().x, tile.bottom());
    let end = pos2(source_badge.left(), source_badge.center().y);
    let p = ui.painter();
    let stroke = Stroke::new(2.5, theme::ACCENT);
    if end.x - start.x > 8.0 && end.y - start.y > 8.0 {
        let rx = (end.x - start.x).min(24.0);
        let ry = (end.y - start.y).min(24.0);
        let mut pts = vec![start, pos2(start.x, end.y - ry)];
        for i in 1..=12 {
            let t = i as f32 / 12.0 * std::f32::consts::FRAC_PI_2;
            pts.push(pos2(start.x + rx - rx * t.cos(), end.y - ry + ry * t.sin()));
        }
        pts.push(end);
        p.add(egui::Shape::line(pts, stroke));
    } else {
        p.line_segment([start, end], stroke);
    }
    for c in [pos2(start.x, start.y + 3.0), pos2(end.x - 3.0, end.y)] {
        p.rect_filled(
            Rect::from_center_size(c, vec2(8.0, 8.0)),
            CornerRadius::same(1),
            theme::ACCENT,
        );
    }
}

fn tile(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    r: Rect,
    preview: bool,
    ia_map: &[(Rect, IRect)],
    out: &mut Vec<Command>,
) -> egui::Response {
    let selected = app.selected.as_ref() == Some(&m.key);
    let border = if selected {
        theme::ACCENT
    } else {
        theme::LINE2
    };
    let (line1, line2) = specs::tile_lines(&app.i18n, m);
    // The monitor as it is now (the tile shows the staged setup).
    let now = app.monitors().iter().find(|c| c.key == m.key).unwrap_or(m);
    let reshaped = now.mode != m.mode || now.rotation != m.rotation;

    let (header_rect, specs_top, hit) = if preview {
        let header = Rect::from_min_size(
            pos2(r.left(), r.top() - HEADER_GAP - HEADER_H),
            vec2(r.width(), HEADER_H),
        );
        let specs_top = r.bottom() + SPEC_GAP;
        let hit = header.union(r).union(Rect::from_min_size(
            pos2(r.left(), specs_top),
            vec2(r.width(), 2.0 * SPEC_LINE_H),
        ));
        (header, specs_top, hit)
    } else {
        let inner = r.shrink2(vec2(12.0, 10.0));
        let header = Rect::from_min_size(inner.min, vec2(inner.width(), HEADER_H));
        (header, header.bottom() + 8.0, r)
    };

    let p = ui.painter();
    p.rect_filled(r, CornerRadius::ZERO, BOX_FILL);
    let inner = r.shrink(2.0);
    // A staged rotation or resize reshapes the tile: then points on the screen don't map
    // straight onto it (the self marker and Find My Mouse ring skip it).
    let turns = ((m.rotation.degrees() + 360 - now.rotation.degrees()) / 90) % 4;
    let same_shape = turns == 0 && m.rect.w == now.rect.w && m.rect.h == now.rect.h;
    if let Some(tex) = app.previews.texture(&m.gdi_name).filter(|_| preview) {
        // A staged rotation turns the current picture into the new shape.
        rotated_image(p, tex.id(), inner, turns as usize);
        if same_shape {
            self_marker(ui, app, now, inner);
        }
    }
    // Blacked out: the preview still shows what's under the overlay, dimmed.
    if app.is_blacked_out(&m.gdi_name) {
        ui.painter()
            .rect_filled(inner, CornerRadius::ZERO, Color32::from_black_alpha(170));
    }
    let p = ui.painter();
    p.rect_stroke(
        r,
        CornerRadius::ZERO,
        Stroke::new(2.0, border),
        StrokeKind::Inside,
    );

    if same_shape {
        super::find_mouse::paint(ui, app, now, inner);
    }

    let sense = if app.settings.ui.canvas_units == CanvasUnits::Pixels {
        Sense::click_and_drag()
    } else {
        Sense::click()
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
    if preview && app.interactive_active() && app.previews.texture(&m.gdi_name).is_some() {
        interactive(ui, app, now, r.shrink(2.0), ia_map, out);
    }
    header(ui, app, m, header_rect, selected, out);
    // New values in the accent colour (PLAN.md §1 shape preview).
    let spec_color = if reshaped {
        theme::ACCENT
    } else {
        theme::TEXT2
    };

    // Spec lines, clipped to the box when drawn inside it.
    let clip = if preview {
        ui.clip_rect()
    } else {
        r.shrink(2.0)
    };
    let painter = ui.painter().with_clip_rect(clip);
    for (i, line) in [line1, line2].iter().enumerate() {
        let g = truncated(ui, line, theme::small(), spec_color, r.width() - 4.0);
        let pos = pos2(r.left() + 2.0, specs_top + i as f32 * SPEC_LINE_H);
        painter.galley(pos, g, spec_color);
    }
    resp
}

/// Number badge, primary marker, title and subtitle (mockup `.hd`).
fn header(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    rect: Rect,
    selected: bool,
    out: &mut Vec<Command>,
) {
    let p = ui.painter();
    let badge = Rect::from_min_size(pos2(rect.left(), rect.center().y - 15.0), vec2(30.0, 30.0));
    let (fill, stroke) = if selected {
        (theme::ACCENT, theme::ACCENT)
    } else {
        (
            egui::Color32::from_rgb(0x3a, 0x3a, 0x3a),
            egui::Color32::from_rgb(0x4a, 0x4a, 0x4a),
        )
    };
    p.rect_filled(badge, CornerRadius::ZERO, fill);
    p.rect_stroke(
        badge,
        CornerRadius::ZERO,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        m.number.to_string(),
        egui::FontId::new(16.0, theme::semibold()),
        Color32::WHITE,
    );

    // Blackout eye at the right, centred on the badge (kept in the compact header too).
    let eye = Rect::from_center_size(
        pos2(rect.right() - 12.0, badge.center().y),
        vec2(24.0, 24.0),
    );
    crate::widgets::blackout_eye(ui, app, &m.gdi_name, eye, Id::unique(("eye", &m.key)), out);

    let title = specs::title(m);
    let subtitle = specs::subtitle(&app.i18n, m);
    let badge_resp = ui.interact(badge, Id::unique(("badge", &m.key)), Sense::hover());
    if rect.width() < COMPACT_W {
        badge_resp.on_hover_text(format!("{title} · {subtitle}"));
        return;
    }

    let text_left = badge.right() + 9.0;
    let text_w = eye.left() - 6.0 - text_left;
    let marker = Rect::from_min_size(
        pos2(text_left, rect.top() + 2.0),
        vec2(theme::ICON_SMALL, theme::ICON_SMALL),
    );
    let (icon, color, tip) = if m.primary {
        (Icon::StarFilled, theme::TEXT, app.i18n.t("primary-tip"))
    } else {
        (Icon::Checkbox, theme::TEXT3, app.i18n.t("make-primary-tip"))
    };
    // ☐ stages this monitor as primary (mirrors can't be).
    let can_stage = !m.primary && m.mirror_of.is_none();
    let sense = if can_stage {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(marker, Id::unique(("marker", &m.key)), sense);
    let color = if can_stage && resp.hovered() {
        theme::TEXT
    } else {
        color
    };
    icon.paint(ui, marker, color);
    if resp.on_hover_text(tip).clicked() {
        out.push(Command::StagePrimary(m.key.clone()));
    }

    // "▪ MIRROR @ 2" after the title when other monitors mirror this one (as staged).
    let mirrors: Vec<String> = app
        .staging
        .targets()
        .iter()
        .filter(|t| t.mirror_of.as_ref() == Some(&m.key))
        .map(|t| t.number.to_string())
        .collect();
    let mirror_label = (!mirrors.is_empty()).then(|| {
        ui.painter().layout_no_wrap(
            app.i18n
                .t_args("mirror-at", &[("n", mirrors.join(", ").into())]),
            egui::FontId::new(10.5, theme::semibold()),
            theme::ACCENT,
        )
    });
    // Room for "▪ " and the label; the title gives way first.
    let label_w = mirror_label.as_ref().map_or(0.0, |g| g.size().x + 16.0);
    let title_w = text_w - theme::ICON_SMALL - 6.0;
    let tg = truncated(
        ui,
        &title,
        theme::title(),
        theme::TEXT,
        (title_w - label_w).max(title_w.min(40.0)),
    );
    let t_rect = Rect::from_min_size(pos2(marker.right() + 6.0, rect.top()), tg.size());
    let t_elided = tg.elided;
    ui.painter().galley(t_rect.min, tg, theme::TEXT);
    if let Some(g) = mirror_label {
        let p = ui.painter().with_clip_rect(Rect::from_min_max(
            pos2(t_rect.right(), rect.top()),
            pos2(rect.right(), rect.bottom()),
        ));
        let y = t_rect.center().y;
        let square = Rect::from_center_size(pos2(t_rect.right() + 7.0, y), vec2(4.0, 4.0));
        p.rect_filled(square, CornerRadius::ZERO, theme::TEXT3);
        let at = pos2(square.right() + 5.0, y - g.size().y / 2.0);
        let label_rect = Rect::from_min_size(at, g.size());
        p.galley(at, g, theme::ACCENT);
        ui.interact(
            label_rect,
            Id::unique(("mirror_label", &m.key)),
            Sense::hover(),
        )
        .on_hover_text(
            app.i18n
                .t_args("mirrored-on", &[("n", mirrors.join(", ").into())]),
        );
    }
    let sg = truncated(
        ui,
        &subtitle,
        egui::FontId::new(11.0, egui::FontFamily::Proportional),
        theme::TEXT3,
        text_w,
    );
    let s_rect = Rect::from_min_size(pos2(text_left, t_rect.bottom() + 1.0), sg.size());
    let s_elided = sg.elided;
    ui.painter().galley(s_rect.min, sg, theme::TEXT3);
    if t_elided {
        ui.interact(t_rect, Id::unique(("title", &m.key)), Sense::hover())
            .on_hover_text(&title);
    }
    if s_elided {
        ui.interact(s_rect, Id::unique(("subtitle", &m.key)), Sense::hover())
            .on_hover_text(&subtitle);
    }
}

/// The gestures, top-left of the canvas while Interactive mode is on (mockup 01).
fn interactive_hints(ui: &Ui, app: &SeraphimApp, rect: Rect) {
    for (i, id) in ["hint-drag", "hint-click", "hint-double-click"]
        .iter()
        .enumerate()
    {
        ui.painter().text(
            pos2(rect.left() + 14.0, rect.top() + 14.0 + i as f32 * 20.0),
            Align2::LEFT_TOP,
            app.i18n.t(id),
            theme::small(),
            theme::TEXT3,
        );
    }
}

fn units_button(ui: &mut Ui, app: &SeraphimApp, rect: Rect, out: &mut Vec<Command>) {
    let (icon, label) = match app.settings.ui.canvas_units {
        CanvasUnits::Pixels => (Icon::Thumbnail2, app.i18n.t("units-pixels")),
        CanvasUnits::Physical => (Icon::RulerAlt, app.i18n.t("units-physical")),
    };
    let corner = Rect::from_min_size(
        pos2(rect.left() + 12.0, rect.bottom() - 12.0 - theme::BUTTON_H),
        vec2(200.0, theme::BUTTON_H),
    );
    let clicked = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(corner)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                Btn::new(icon, &label)
                    .tip(&app.i18n.t("units-tip"))
                    .show(ui)
                    .clicked()
            },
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

fn contains(r: &IRect, (x, y): (i32, i32)) -> bool {
    (r.x..r.right()).contains(&x) && (r.y..r.bottom()).contains(&y)
}

/// Interactive mode over one preview (PLAN.md §1, mockup 01): hover outlines the window
/// under the pointer and names it, click focuses it, double-click maximizes or restores
/// it, drag moves it (to another monitor too).
fn interactive(
    ui: &mut Ui,
    app: &SeraphimApp,
    now: &Monitor,
    inner: Rect,
    map: &[(Rect, IRect)],
    out: &mut Vec<Command>,
) {
    if !map.iter().any(|(t, _)| *t == inner) {
        return;
    }
    let resp = ui.interact(
        inner,
        Id::unique(("interactive", &now.key)),
        Sense::click_and_drag(),
    );
    let drag: Option<WinDrag> = ui.ctx().data(|d| d.get_temp(win_drag_id()));
    if resp.drag_stopped() {
        if let Some(d) = drag {
            let (dx, dy) = (d.last.0 - d.grab.0, d.last.1 - d.grab.1);
            if dx != 0 || dy != 0 {
                out.push(Command::MoveWindow {
                    hwnd: d.hwnd,
                    dx,
                    dy,
                });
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
    if let Some(hl) = to_canvas(inner, now.rect, w.rect) {
        ui.painter().with_clip_rect(inner).rect_stroke(
            hl,
            CornerRadius::ZERO,
            Stroke::new(2.0, theme::ACCENT),
            StrokeKind::Inside,
        );
    }
    let tip = if w.elevated {
        app.i18n
            .t_args("window-admin-tip", &[("title", w.title.clone().into())])
    } else {
        w.title.clone()
    };
    let resp = resp.on_hover_text_at_pointer(tip);
    if resp.double_clicked() {
        out.push(Command::MaximizeWindow(w.hwnd));
    } else if resp.clicked() {
        out.push(Command::FocusWindow(w.hwnd));
    }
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

/// While a window is dragged: its outline at the new place, on every preview it touches.
fn window_drag_ghost(ui: &Ui, map: &[(Rect, IRect)]) {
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
            p.rect_filled(r, CornerRadius::ZERO, theme::ACCENT.gamma_multiply(0.18));
            p.rect_stroke(
                r,
                CornerRadius::ZERO,
                Stroke::new(2.0, theme::ACCENT),
                StrokeKind::Inside,
            );
        }
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    ui.ctx().data_mut(|x| x.insert_temp(win_drag_id(), d));
}

/// The current shape of a monitor whose staged shape or place differs: a dashed outline
/// with "PREVIOUS POSITION" in its middle.
fn before_outline(ui: &Ui, r: Rect, label: &str) {
    let p = ui.painter();
    let c = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    p.extend(egui::Shape::dashed_line(
        &c,
        Stroke::new(1.5, theme::TEXT3),
        6.0,
        4.0,
    ));
    // "PREVIOUS / POSITION", centred both ways (one line per word).
    let lines: Vec<&str> = label
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let line_h = 14.0;
    let total = line_h * lines.len() as f32;
    if r.height() < total + 8.0 || r.width() < 70.0 {
        return;
    }
    for (i, line) in lines.iter().enumerate() {
        p.text(
            pos2(
                r.center().x,
                r.center().y - total / 2.0 + line_h * (i as f32 + 0.5),
            ),
            Align2::CENTER_CENTER,
            *line,
            egui::FontId::new(10.5, theme::semibold()),
            theme::TEXT3,
        );
    }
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
        Stroke::new(1.0, theme::ACCENT),
        4.0,
        3.0,
    ));
}

/// The preview turned by quarter turns clockwise to fill `r` (a staged rotation).
fn rotated_image(p: &egui::Painter, tex: egui::TextureId, r: Rect, turns: usize) {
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
            let t = ctx.load_texture(
                "canvas dot tile",
                dot_tile(ppp),
                egui::TextureOptions::NEAREST_REPEAT,
            );
            ctx.data_mut(|d| d.insert_temp(id, (ppp, t.clone())));
            t
        }
    };
    // The tile is whole pixels (crisp dots), so it repeats every `n / ppp` points, within
    // half a pixel of GRID.
    let tile_pt = texture.size()[0] as f32 / ppp;
    let uv = Rect::from_min_size(egui::Pos2::ZERO, rect.size() / tile_pt);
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

/// Seraphim's own window, which capture leaves out, drawn as an outline with ꙮ in its
/// middle, in black or white depending on what's behind it.
fn self_marker(ui: &Ui, app: &SeraphimApp, m: &Monitor, r: Rect) {
    let Some(w) = app.self_rect.and_then(|w| previews::intersect(w, m.rect)) else {
        return;
    };
    let sx = r.width() / m.rect.w.max(1) as f32;
    let sy = r.height() / m.rect.h.max(1) as f32;
    let mapped = Rect::from_min_size(
        pos2(
            r.left() + (w.x - m.rect.x) as f32 * sx,
            r.top() + (w.y - m.rect.y) as f32 * sy,
        ),
        vec2(w.w as f32 * sx, w.h as f32 * sy),
    );
    let (fg, shadow) = if app.previews.light_under_self(&m.gdi_name) {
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
    let size = (mapped.width().min(mapped.height()) * 0.4).clamp(8.0, 28.0);
    let glyph = Rect::from_center_size(mapped.center(), vec2(size, size));
    Icon::Seraphim.paint(ui, glyph.translate(vec2(1.0, 1.0)), shadow);
    Icon::Seraphim.paint(ui, glyph, fg);
}

#[cfg(test)]
mod tests {
    use super::*;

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
