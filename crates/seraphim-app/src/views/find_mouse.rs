//! Find My Mouse: the ring on a monitor's preview where the pointer is. Drawn by the
//! canvas tiles, the widget and the Tabular thumbnails.

use egui::{Color32, Rect, Stroke, Ui, pos2};
use seraphim_core::model::Monitor;

use crate::app::SeraphimApp;
use crate::theme;

/// Draws the ring if the pointer is on `m` (the monitor as it is now; `r` is its preview).
pub fn paint(ui: &Ui, app: &SeraphimApp, m: &Monitor, r: Rect) {
    let Some(ring) = &app.mouse_ring else {
        return;
    };
    let (px, py) = ring.pos;
    if !m.rect.contains(px, py) {
        return;
    }
    let now = std::time::Instant::now();
    let alpha = ring.alpha(now);
    if alpha <= 0.0 {
        return;
    }
    let c = pos2(
        r.left() + (px - m.rect.x) as f32 / m.rect.w.max(1) as f32 * r.width(),
        r.top() + (py - m.rect.y) as f32 / m.rect.h.max(1) as f32 * r.height(),
    );
    let base = (r.width().min(r.height()) * 0.12).clamp(7.0, 22.0);
    let radius = base * ring.scale(now);
    let p = ui.painter().with_clip_rect(r);
    // A dark halo under the accent keeps the ring visible on any picture.
    p.circle_filled(c, radius, theme::ACCENT.gamma_multiply(0.18 * alpha));
    p.circle_stroke(
        c,
        radius,
        Stroke::new(5.0, Color32::from_black_alpha((140.0 * alpha) as u8)),
    );
    p.circle_stroke(
        c,
        radius,
        Stroke::new(2.5, theme::ACCENT.gamma_multiply(alpha)),
    );
    p.circle_filled(c, 2.0, theme::ACCENT.gamma_multiply(alpha));
}
