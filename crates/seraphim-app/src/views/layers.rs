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
    let (w, h) = (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32);
    let map = |ir: IRect| {
        let sx = r.width() / w as f32;
        let sy = r.height() / h as f32;
        Rect::from_min_size(
            pos2(r.left() + ir.x as f32 * sx, r.top() + ir.y as f32 * sy),
            vec2(ir.w as f32 * sx, ir.h as f32 * sy),
        )
    };
    if screen.media.is_some() || screen.clock.is_some() {
        p.rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
    }
    if screen.media.is_some()
        && let Some(img) = &app.pattern_image
    {
        p.image(
            img.texture.id(),
            r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    if let Some(c) = &screen.clock {
        let area = screen
            .mask
            .map_or(IRect::new(0, 0, w as i32, h as i32), |mk| mk.visible(w, h));
        let (fills, _) = seraphim_core::show::clock_fills(&c.face(seraphim_win::os::now()), area);
        for f in fills {
            let [cr, cg, cb] = f.rgb;
            p.rect_filled(
                map(f.rect),
                CornerRadius::ZERO,
                Color32::from_rgb(cr, cg, cb),
            );
        }
    }
    if let Some(mask) = screen.mask {
        for b in mask.bars(w, h) {
            p.rect_filled(map(b), CornerRadius::ZERO, Color32::BLACK);
        }
    }
}
