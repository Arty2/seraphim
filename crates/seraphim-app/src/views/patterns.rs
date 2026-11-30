//! The test-pattern swatch in the inspector header, and the pattern miniatures the
//! pattern window and the tiles draw (mockups 06i, 06j).
//!
//! The swatch is a sharp-cornered square: crossed by both diagonals when no pattern is
//! shown on that monitor, a miniature of the pattern (blue outline) while one is. A click
//! opens the pattern window for that monitor.

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{
    Color32, CornerRadius, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2,
};
use seraphim_core::model::Monitor;
use seraphim_core::patterns::{BARS, Pattern};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;

pub const SWATCH: f32 = 28.0;
/// The Motion swatch's loop: steps a second (enough to read as movement, little redraw
/// work), and steps in the loop (the lit cell walks across that many cells).
const MOTION_PREVIEW_FPS: f64 = 8.0;
/// The Outline corner squares' distance from the edges, as a share of their side: the
/// pattern's 16 px on a 108 px square (a 1080-line screen).
const OUTLINE_MARGIN_SHARE: f32 = 16.0 / 108.0;
const MOTION_PREVIEW_FRAMES: u64 = 8;

/// The swatch button; opens the picker.
pub fn swatch(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, rect: Rect, out: &mut Vec<Command>) {
    let active = app.pattern_on(&m.gdi_name);
    let resp = ui.interact(
        rect,
        egui::Id::unique(("pattern_swatch", &m.key)),
        Sense::click(),
    );
    paint_preview(
        ui,
        rect.shrink(2.0),
        active,
        app.pattern_image.as_ref().map(|i| &i.texture),
    );
    let border = if active.is_some() {
        theme::ACCENT
    } else if resp.hovered() {
        theme::TEXT2
    } else {
        theme::LINE2
    };
    ui.painter().rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let tip = match active {
        Some(p) => app.i18n.t_args(
            "pattern-on-tip",
            &[("name", app.i18n.t(p.text_id()).into())],
        ),
        None => app.i18n.t("pattern-tip"),
    };
    let resp = resp
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    // The pattern window, for this monitor.
    if resp.clicked() {
        out.push(Command::OpenPatternWindow(Some(m.key.clone())));
    }
}

/// A picker tile: preview above, name below.
pub(crate) fn tile(
    ui: &mut Ui,
    p: Option<Pattern>,
    label: &str,
    selected: bool,
    image: Option<&TextureHandle>,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(68.0, 62.0), Sense::click());
    let preview = Rect::from_min_size(r.min, vec2(68.0, 40.0));
    paint_preview(ui, preview, p, image);
    let border = if selected {
        theme::ACCENT
    } else if resp.hovered() {
        theme::TEXT2
    } else {
        theme::LINE2
    };
    ui.painter().rect_stroke(
        preview,
        CornerRadius::ZERO,
        Stroke::new(if selected { 2.0 } else { 1.0 }, border),
        StrokeKind::Outside,
    );
    let g = crate::widgets::truncated(
        ui,
        label,
        egui::FontId::proportional(11.0),
        theme::TEXT2,
        r.width(),
    );
    ui.painter().galley(
        pos2(r.center().x - g.size().x / 2.0, preview.bottom() + 5.0),
        g,
        theme::TEXT2,
    );
    resp
}

/// Where the pattern files' previews are kept (egui temp data, by pattern name), made by
/// the app when the files change.
pub const FILE_PREVIEWS_KEY: &str = "pattern_file_previews";

/// Draws a miniature of a pattern (or the crossed "none" square) in `r`: a pattern kept
/// as a file from its file, so a replaced one shows as it is.
pub fn paint_preview(ui: &Ui, r: Rect, p: Option<Pattern>, image: Option<&TextureHandle>) {
    let painter = ui.painter_at(r);
    let files: Option<std::sync::Arc<std::collections::HashMap<&'static str, TextureHandle>>> = ui
        .ctx()
        .data(|d| d.get_temp(egui::Id::unique(FILE_PREVIEWS_KEY)));
    if let Some(tex) = p.and_then(|p| files.as_ref()?.get(p.name()).cloned()) {
        painter.image(
            tex.id(),
            r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    let solid = |c: Color32| {
        painter.rect_filled(r, CornerRadius::ZERO, c);
    };
    match p {
        None => {
            solid(theme::BG);
            let s = Stroke::new(1.0, theme::TEXT3);
            painter.line_segment([r.left_top(), r.right_bottom()], s);
            painter.line_segment([r.right_top(), r.left_bottom()], s);
        }
        Some(Pattern::ColourBars) => {
            let w = r.width() / BARS.len() as f32;
            for (i, [cr, cg, cb]) in BARS.iter().enumerate() {
                let bar = Rect::from_min_size(
                    pos2(r.left() + i as f32 * w, r.top()),
                    vec2(w + 0.5, r.height()),
                );
                painter.rect_filled(bar, CornerRadius::ZERO, Color32::from_rgb(*cr, *cg, *cb));
            }
        }
        Some(Pattern::White) => solid(Color32::WHITE),
        Some(Pattern::Red) => solid(Color32::from_rgb(255, 0, 0)),
        Some(Pattern::Green) => solid(Color32::from_rgb(0, 255, 0)),
        Some(Pattern::Blue) => solid(Color32::from_rgb(0, 0, 255)),
        Some(Pattern::Grey50) => solid(Color32::from_gray(128)),
        Some(Pattern::Gradient) => {
            let mut mesh = Mesh::default();
            let v = |pos, c| Vertex {
                pos,
                uv: WHITE_UV,
                color: c,
            };
            mesh.vertices.extend([
                v(r.left_top(), Color32::BLACK),
                v(r.right_top(), Color32::WHITE),
                v(r.right_bottom(), Color32::WHITE),
                v(r.left_bottom(), Color32::BLACK),
            ]);
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(Shape::mesh(mesh));
        }
        Some(Pattern::GradientV) => {
            let mut mesh = Mesh::default();
            let v = |pos, c| Vertex {
                pos,
                uv: WHITE_UV,
                color: c,
            };
            mesh.vertices.extend([
                v(r.left_top(), Color32::BLACK),
                v(r.right_top(), Color32::BLACK),
                v(r.right_bottom(), Color32::WHITE),
                v(r.left_bottom(), Color32::WHITE),
            ]);
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(Shape::mesh(mesh));
        }
        Some(Pattern::Grid) => {
            solid(Color32::BLACK);
            let step = (r.width() / 8.0).max(3.0);
            let s = Stroke::new(1.0, Color32::WHITE);
            let mut x = r.left();
            while x <= r.right() {
                painter.vline(x, r.y_range(), s);
                x += step;
            }
            let mut y = r.top();
            while y <= r.bottom() {
                painter.hline(r.x_range(), y, s);
                y += step;
            }
        }
        Some(Pattern::BlendCheck) => {
            // A grid, the red crosshair, and the ramp an overlap gets, in the middle.
            solid(Color32::BLACK);
            let line = Stroke::new(1.0, Color32::from_gray(200));
            let step = (r.width() / 8.0).max(3.0);
            let mut x = r.left();
            while x <= r.right() {
                painter.vline(x, r.y_range(), line);
                x += step;
            }
            let mut y = r.top();
            while y <= r.bottom() {
                painter.hline(r.x_range(), y, line);
                y += step;
            }
            let ramp = Rect::from_center_size(r.center(), vec2(r.width() * 0.25, r.height()));
            let mut mesh = Mesh::default();
            let v = |pos, c| Vertex {
                pos,
                uv: WHITE_UV,
                color: c,
            };
            mesh.vertices.extend([
                v(ramp.left_top(), Color32::BLACK),
                v(ramp.right_top(), Color32::WHITE),
                v(ramp.right_bottom(), Color32::WHITE),
                v(ramp.left_bottom(), Color32::BLACK),
            ]);
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(Shape::mesh(mesh));
            let red = Stroke::new(1.5, Color32::from_rgb(255, 64, 64));
            painter.vline(r.center().x, r.y_range(), red);
            painter.hline(r.x_range(), r.center().y, red);
        }
        Some(Pattern::Outline) => {
            // The pattern scaled down (`seraphim_core::patterns::render`): the edge, both
            // diagonals, the circle touching the shorter sides, and a square in each corner.
            solid(Color32::BLACK);
            let s = Stroke::new(1.0, Color32::WHITE);
            painter.rect_stroke(r, CornerRadius::ZERO, s, StrokeKind::Inside);
            painter.line_segment([r.left_top(), r.right_bottom()], s);
            painter.line_segment([r.right_top(), r.left_bottom()], s);
            let short = r.width().min(r.height());
            painter.circle_stroke(r.center(), short / 2.0 - 0.5, s);
            let side = (short / 10.0).round().max(3.0);
            let margin = (side * OUTLINE_MARGIN_SHARE).round().max(1.0);
            for (x, y) in [
                (r.left() + margin, r.top() + margin),
                (r.right() - margin - side, r.top() + margin),
                (r.left() + margin, r.bottom() - margin - side),
                (r.right() - margin - side, r.bottom() - margin - side),
            ] {
                let sq = Rect::from_min_size(pos2(x, y), vec2(side, side));
                painter.rect_stroke(sq, CornerRadius::ZERO, s, StrokeKind::Inside);
            }
        }
        Some(Pattern::Motion) => {
            // A small loop, not the real thing: the edge, the lit ticker cell stepping
            // along and the bar sweeping across, a few times a second.
            let time = ui.input(|i| i.time);
            let frame = (time * MOTION_PREVIEW_FPS) as u64 % MOTION_PREVIEW_FRAMES;
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(
                    1.0 / MOTION_PREVIEW_FPS,
                ));
            solid(Color32::BLACK);
            painter.rect_stroke(
                r,
                CornerRadius::ZERO,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Inside,
            );
            let inner = r.shrink(3.0);
            let cells = MOTION_PREVIEW_FRAMES as f32;
            let cell = inner.width() / cells;
            let lit = Rect::from_min_size(
                pos2(
                    inner.left() + frame as f32 * cell,
                    inner.top() + inner.height() * 0.1,
                ),
                vec2((cell - 1.0).max(1.0), inner.height() * 0.15),
            );
            painter.rect_filled(lit, CornerRadius::ZERO, Color32::WHITE);
            let bar_w = (inner.width() / 16.0).max(2.0);
            let travel = inner.width() - bar_w;
            let bar = Rect::from_min_size(
                pos2(
                    inner.left() + travel * frame as f32 / (cells - 1.0),
                    inner.top() + inner.height() * 0.4,
                ),
                vec2(bar_w, inner.height() * 0.5),
            );
            painter.rect_filled(bar, CornerRadius::ZERO, Color32::WHITE);
        }
        Some(Pattern::Image) => match image {
            Some(tex) => {
                solid(Color32::BLACK);
                painter.image(
                    tex.id(),
                    r,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                solid(theme::BG);
                Icon::Image.paint(
                    ui,
                    Rect::from_center_size(r.center(), vec2(14.0, 14.0)),
                    theme::TEXT3,
                );
            }
        },
    }
}
