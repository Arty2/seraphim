//! A screen's layers drawn on its tile (canvas, widget): what the audience sees, since
//! capture leaves Seraphim's own overlays out of the previews. The pattern, or the media
//! (its picture) with the clock's digits and the mask's bars, from the same rules the
//! screen's own window draws with (`seraphim_core::show`).

use egui::{Color32, CornerRadius, Rect, Ui, pos2, vec2};
use seraphim_core::model::{IRect, Monitor};
use seraphim_core::settings::ImageFit;
use seraphim_core::show::Screen;

use crate::app::SeraphimApp;

/// Draws `m`'s layers over its preview in `r` (blackouts are dimmed by the caller).
pub fn paint(ui: &Ui, app: &SeraphimApp, m: &Monitor, r: Rect) {
    paint_screen(ui, app, m, &app.show.live(&m.key.id()), r);
}

/// Draws `screen`'s layers, as `m` would show them, in `r`: what's Live on a tile, or
/// what Live would show in the Show panel's preview.
pub fn paint_screen(ui: &Ui, app: &SeraphimApp, m: &Monitor, screen: &Screen, r: Rect) {
    if screen.is_clear() {
        return;
    }
    let p = ui.painter().with_clip_rect(r);
    if let Some(pattern) = screen.pattern {
        super::patterns::paint_preview(ui, r, Some(pattern));
        return;
    }
    // The picture the layers are laid out on: a joined pair's, of which this tile shows
    // its own slice; else the screen's.
    let own = IRect::new(0, 0, m.rect.w.max(1), m.rect.h.max(1));
    let (w, h, slice) = match app.span_of(&m.key) {
        Some(s) => (s.width, s.height, s.slice(&m.key).unwrap_or(own)),
        None => (own.w as u32, own.h as u32, own),
    };
    let map = |ir: IRect| {
        let sx = r.width() / slice.w.max(1) as f32;
        let sy = r.height() / slice.h.max(1) as f32;
        Rect::from_min_size(
            pos2(
                r.left() + (ir.x - slice.x) as f32 * sx,
                r.top() + (ir.y - slice.y) as f32 * sy,
            ),
            vec2(ir.w as f32 * sx, ir.h as f32 * sy),
        )
    };
    // A video plays in the output window, which capture then includes: the preview
    // under this already shows it.
    let video =
        screen.media.is_some() && app.pattern_image.is_none() && app.pattern_video.is_some();
    if (screen.media.is_some() || screen.clock.is_some() || !screen.message.is_empty()) && !video {
        p.rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
    }
    if screen.media.is_some()
        && let Some(img) = &app.pattern_image
    {
        // Laid on the whole picture (a joined pair's) with its fit and scale, as the
        // output window does; this tile shows its own slice of that.
        let tp = &app.settings.test_pattern;
        let [iw, ih] = img.sharp.size();
        // Turned a quarter: its sides swap.
        let turns = (tp.rotation_deg / 90) as usize;
        let (iw, ih) = if turns % 2 == 1 { (ih, iw) } else { (iw, ih) };
        let (iw, ih) = (iw.max(1) as f32, ih.max(1) as f32);
        let (fx, fy) = (w as f32 / iw, h as f32 / ih);
        let size = match tp.fit {
            ImageFit::Stretch => vec2(w as f32, h as f32),
            ImageFit::Cover => vec2(iw, ih) * fx.max(fy),
            ImageFit::Fit | ImageFit::Tile => vec2(iw, ih) * fx.min(fy),
        } * (tp.scale_pct as f32 / 100.0);
        let (sx, sy) = (
            r.width() / slice.w.max(1) as f32,
            r.height() / slice.h.max(1) as f32,
        );
        let (ox, oy) = (tp.offset_x as f32, tp.offset_y as f32);
        let min = pos2(
            r.left() + ((w as f32 - size.x) / 2.0 + ox - slice.x as f32) * sx,
            r.top() + ((h as f32 - size.y) / 2.0 + oy - slice.y as f32) * sy,
        );
        let at = Rect::from_min_size(min, vec2(size.x * sx, size.y * sy));
        super::canvas::rotated_image(&p, img.sharp.id(), at, turns);
    }
    if let Some(c) = &screen.clock {
        let area = screen
            .mask
            .map_or(IRect::new(0, 0, w as i32, h as i32), |mk| mk.visible(w, h));
        let face = c.face(seraphim_win::os::now());
        let (fills, line) = seraphim_core::show::clock_fills(&face, area);
        // Each segment as one shape (its outline), not the screen's pixel rows: a tile
        // is small, and that's a few dozen shapes rather than thousands of rows.
        let (pieces, _) = seraphim_core::show::clock_pieces(&face, area);
        let point = |(x, y): (i32, i32)| {
            let at = map(IRect::new(x, y, 0, 0));
            at.min
        };
        for (piece, [cr, cg, cb]) in pieces {
            let outline: Vec<egui::Pos2> = piece.outline().into_iter().map(point).collect();
            p.add(egui::Shape::convex_polygon(
                outline,
                Color32::from_rgb(cr, cg, cb),
                egui::Stroke::NONE,
            ));
        }
        // The cue marks above the digits, as on the screen.
        let cues = crate::app::Cues {
            heads_up: app.settings.sounds.chime_at_warning,
            ending: app.settings.sounds.bells_at_zero,
        };
        let countdown = c.mode != seraphim_core::show::ClockMode::Clock;
        let marks = crate::app::cue_icons(&face, countdown, cues);
        let at = seraphim_core::show::cue_marks(&fills, area, marks.len());
        for (i, ((icon, [cr, cg, cb]), r)) in marks.into_iter().zip(at).enumerate() {
            // Over the one before: its silhouette in black first, hiding that one
            // there, as on the screen.
            if i > 0 {
                let grow = crate::app::mark_grow(r.w);
                let g = grow as i32;
                let side = r.w.min(r.h).max(1) as u32;
                if let Some(tex) = silhouette_texture(ui.ctx(), icon, side, grow) {
                    let at = map(IRect::new(r.x - g, r.y - g, r.w + 2 * g, r.h + 2 * g));
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    p.image(tex.id(), at, uv, Color32::BLACK);
                }
            }
            icon.paint(ui, map(r), Color32::from_rgb(cr, cg, cb));
        }
        if face.paused {
            message(ui, &p, &app.i18n.t("show-paused"), map(line));
        } else if !screen.message.is_empty() {
            message(ui, &p, &screen.message, map(line));
        }
    } else if !screen.message.is_empty() {
        let area = screen
            .mask
            .map_or(IRect::new(0, 0, w as i32, h as i32), |mk| mk.visible(w, h));
        let line = seraphim_core::show::message_alone(area);
        message(ui, &p, &screen.message, map(line));
    }
    if let Some(mask) = screen.mask {
        let [mr, mg, mb] = screen.mask_rgb();
        for b in mask.bars(w, h) {
            p.rect_filled(map(b), CornerRadius::ZERO, Color32::from_rgb(mr, mg, mb));
        }
    }
}

/// The clock's message on the tile, as the screen draws it: grey, centred in its line at
/// most 80 % of the line's height, smaller when that's too wide.
fn message(ui: &Ui, p: &egui::Painter, text: &str, line: Rect) {
    let size = (line.height() * 0.8).max(1.0);
    let galley = |size: f32| {
        ui.painter().layout_no_wrap(
            text.to_owned(),
            egui::FontId::proportional(size),
            MESSAGE_GREY,
        )
    };
    let mut g = galley(size);
    let room = line.width() * 0.95;
    if g.size().x > room {
        g = galley((size * room / g.size().x).max(1.0));
    }
    let at = line.center() - g.size() / 2.0;
    p.galley(at, g, MESSAGE_GREY);
}

/// The message's grey, as the screen draws it.
const MESSAGE_GREY: Color32 = {
    let [r, g, b] = seraphim_core::show::MESSAGE_RGB;
    Color32::from_rgb(r, g, b)
};

/// A cue mark's silhouette ([`crate::app::mark_silhouette`]) as a texture, made once per
/// icon and size.
fn silhouette_texture(
    ctx: &egui::Context,
    icon: crate::icons::Icon,
    side: u32,
    grow: u32,
) -> Option<egui::TextureHandle> {
    type Cache = std::collections::HashMap<(&'static str, u32, u32), egui::TextureHandle>;
    let id = egui::Id::unique("mark silhouettes");
    let key = (icon.name(), side, grow);
    if let Some(t) = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).get(&key).cloned()) {
        return Some(t);
    }
    let img = crate::app::mark_silhouette(icon, side, grow)?;
    let tex = ctx.load_texture(
        format!("mark silhouette {} {side} {grow}", icon.name()),
        (*img).clone(),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Cache>(id);
        // Old sizes' textures are let go (dropping a handle frees it).
        if cache.len() >= crate::app::MARK_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, tex.clone());
    });
    Some(tex)
}
