//! Find My Mouse: the ring on a monitor's preview where the pointer is. Drawn by the
//! canvas tiles, the widget and the Tabular thumbnails.

use egui::{Rect, Stroke, Ui, pos2};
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
    // Just the locating circle, and a crosshair on the pointer's spot.
    let stroke = Stroke::new(2.5, theme::accent().gamma_multiply(alpha));
    p.circle_stroke(c, radius, stroke);
    let arm = (radius * 0.45).max(4.0);
    let thin = Stroke::new(1.5, theme::accent().gamma_multiply(alpha));
    p.line_segment([pos2(c.x - arm, c.y), pos2(c.x + arm, c.y)], thin);
    p.line_segment([pos2(c.x, c.y - arm), pos2(c.x, c.y + arm)], thin);
}

/// The pointer over `m`'s preview `r` (the monitor as it is now), when Settings → Previews
/// → Pointer in Previews is Larger: an arrow as big as it is over a window, wherever
/// the real pointer is on that screen. (Actual: the capture draws it; Off: neither.)
pub fn pointer(ui: &Ui, app: &SeraphimApp, m: &Monitor, r: Rect) {
    if app.settings.preview.cursor != seraphim_core::settings::PreviewCursor::Larger
        || !app.settings.ui.preview
        || app.is_demo()
    {
        return;
    }
    let Some((px, py)) = seraphim_win::shell::cursor_pos() else {
        return;
    };
    if !m.rect.contains(px, py) {
        return;
    }
    let tip = pos2(
        r.left() + (px - m.rect.x) as f32 / m.rect.w.max(1) as f32 * r.width(),
        r.top() + (py - m.rect.y) as f32 / m.rect.h.max(1) as f32 * r.height(),
    );
    // Windows' arrow, in its own 12 × 19 grid, its tip at the pointer's spot.
    let unit = POINTER_H / 19.0;
    let arrow: Vec<egui::Pos2> = [
        (0.0, 0.0),
        (0.0, 16.0),
        (4.0, 12.5),
        (7.0, 19.0),
        (9.5, 18.0),
        (6.5, 11.5),
        (11.5, 11.5),
    ]
    .iter()
    .map(|&(x, y)| pos2(tip.x + x * unit, tip.y + y * unit))
    .collect();
    let p = ui.painter().with_clip_rect(r);
    // Filled in convex pieces (the arrow has a notch): two triangles and the tail.
    for piece in [[0, 1, 2].as_slice(), &[0, 2, 6], &[2, 3, 4, 5]] {
        p.add(egui::Shape::convex_polygon(
            piece.iter().map(|&i| arrow[i]).collect(),
            egui::Color32::WHITE,
            Stroke::NONE,
        ));
    }
    p.add(egui::Shape::closed_line(
        arrow,
        Stroke::new(1.0, egui::Color32::BLACK),
    ));
    // While it moves, drawn again soon to follow it; still, the previews' own frames
    // are enough to see it start moving.
    let id = egui::Id::unique("drawn pointer");
    let before: Option<(i32, i32)> = ui.ctx().data(|d| d.get_temp(id));
    if before != Some((px, py)) {
        ui.ctx().data_mut(|d| d.insert_temp(id, (px, py)));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(POINTER_REDRAW_MS));
    }
}

/// The drawn pointer's height, points: about Windows' own at 100 %.
const POINTER_H: f32 = 18.0;
/// How often the drawn pointer follows the real one, while over a preview's screen.
const POINTER_REDRAW_MS: u64 = 33;
