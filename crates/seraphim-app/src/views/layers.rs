//! A screen's layers drawn on its tile (canvas, widget): what the audience sees, since
//! capture leaves Seraphim's own overlays out of the previews. The pattern, or the media
//! (its picture) with the clock's digits and the mask's bars, from the same rules the
//! screen's own window draws with (`seraphim_core::show`).

use egui::{Color32, CornerRadius, Rect, Ui, pos2, vec2};
use seraphim_core::model::{IRect, Monitor};

use crate::app::SeraphimApp;

/// Draws `m`'s layers over its preview in `r` (blackouts are dimmed by the caller).
pub fn paint(ui: &Ui, app: &SeraphimApp, m: &Monitor, r: Rect) {
    let screen = app.show.screen(&m.key.id());
    if screen.is_clear() {
        return;
    }
    let p = ui.painter().with_clip_rect(r);
    if let Some(pattern) = screen.pattern {
        super::patterns::paint_preview(
            ui,
            r,
            Some(pattern),
            app.pattern_image.as_ref().map(|i| &i.texture),
        );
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
    if screen.media.is_some() || screen.clock.is_some() {
        p.rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
    }
    if screen.media.is_some()
        && let Some(img) = &app.pattern_image
    {
        // This tile's share of the picture (all of it when not joined).
        let uv = Rect::from_min_max(
            pos2(slice.x as f32 / w as f32, slice.y as f32 / h as f32),
            pos2(
                slice.right() as f32 / w as f32,
                slice.bottom() as f32 / h as f32,
            ),
        );
        p.image(img.texture.id(), r, uv, Color32::WHITE);
    }
    if let Some(c) = &screen.clock {
        let area = screen
            .mask
            .map_or(IRect::new(0, 0, w as i32, h as i32), |mk| mk.visible(w, h));
        let (fills, line) =
            seraphim_core::show::clock_fills(&c.face(seraphim_win::os::now()), area);
        for f in fills {
            let [cr, cg, cb] = f.rgb;
            p.rect_filled(
                map(f.rect),
                CornerRadius::ZERO,
                Color32::from_rgb(cr, cg, cb),
            );
        }
        if !c.message.is_empty() {
            message(ui, &p, &c.message, map(line));
        }
    }
    if let Some(mask) = screen.mask {
        for b in mask.bars(w, h) {
            p.rect_filled(map(b), CornerRadius::ZERO, Color32::BLACK);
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
