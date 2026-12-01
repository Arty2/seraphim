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
use seraphim_core::patterns::{BarFill, Pattern};

use crate::app::{Command, SeraphimApp};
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
    // What the screen shows: its pattern; else its picture (or a video's icon), or the
    // timer's icon; else the crossed square.
    let live = app
        .screen_id(&m.gdi_name)
        .map(|id| app.show.live(&id))
        .unwrap_or_default();
    let inner = rect.shrink(2.0);
    let showing = if active.is_some() {
        paint_preview(ui, inner, active);
        true
    } else if live.media.is_some() {
        ui.painter()
            .rect_filled(inner, CornerRadius::ZERO, Color32::BLACK);
        match &app.pattern_image {
            Some(img) => {
                let [w, h] = img.texture.size();
                let fit = (inner.width() / w.max(1) as f32).min(inner.height() / h.max(1) as f32);
                let at = Rect::from_center_size(inner.center(), vec2(w as f32, h as f32) * fit);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(img.texture.id(), at, uv, Color32::WHITE);
            }
            None => crate::icons::Icon::Video.paint(
                ui,
                Rect::from_center_size(inner.center(), vec2(theme::ICON_SMALL, theme::ICON_SMALL)),
                theme::TEXT,
            ),
        }
        true
    } else if live.clock.is_some() || !live.message.is_empty() {
        ui.painter()
            .rect_filled(inner, CornerRadius::ZERO, Color32::BLACK);
        crate::icons::Icon::Timer.paint(
            ui,
            Rect::from_center_size(inner.center(), vec2(theme::ICON_SMALL, theme::ICON_SMALL)),
            theme::TEXT,
        );
        true
    } else {
        paint_preview(ui, inner, None);
        false
    };
    let border = if showing {
        theme::accent()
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
    let mut tip = match active {
        Some(p) => app.i18n.t_args(
            "pattern-on-tip",
            &[("name", app.i18n.t(p.text_id()).into())],
        ),
        None if showing => app.i18n.t("show-square-tip"),
        None => app.i18n.t("pattern-tip"),
    };
    // Something held on Stage for this screen: a dashed accent outline, and what.
    if let Some(what) = waiting_list(app, m) {
        crate::widgets::chosen_outline(
            ui,
            rect,
            crate::widgets::LiveMark::Waiting,
            StrokeKind::Outside,
            0,
        );
        tip = format!("{tip}\n{what}");
    }
    let resp = resp
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    // The pattern window, for this monitor.
    if resp.clicked() {
        out.push(Command::OpenPatternWindow(Some(m.key.clone())));
    }
}

/// "Waiting on Stage: Pattern, Media" for the sections of `m`'s screen held on Stage with
/// something in them; `None` when nothing waits.
pub fn waiting_list(app: &SeraphimApp, m: &Monitor) -> Option<String> {
    use seraphim_core::show::Section;
    let s = app.show.screen(&m.key.id());
    let names: Vec<String> = Section::ALL
        .into_iter()
        .filter(|x| s.staged.get(*x) && s.has(*x))
        .map(|x| {
            app.i18n.t(match x {
                Section::Timer => "pw-clock",
                Section::Media => "pw-media",
                Section::Mask => "pw-masks",
                Section::Pattern => "pw-patterns",
            })
        })
        .collect();
    (!names.is_empty()).then(|| {
        app.i18n
            .t_args("show-waiting-tip", &[("what", names.join(", ").into())])
    })
}

/// A picker tile: preview above, name below.
///
/// A pattern chosen shows whether it's on the screen or waiting (`mark`); OFF chosen is
/// plain accent.
pub(crate) fn tile(
    ui: &mut Ui,
    p: Option<Pattern>,
    label: &str,
    selected: bool,
    mark: crate::widgets::LiveMark,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(68.0, 62.0), Sense::click());
    let preview = Rect::from_min_size(r.min, vec2(68.0, 40.0));
    paint_preview(ui, preview, p);
    if selected {
        let mark = if p.is_some() {
            mark
        } else {
            crate::widgets::LiveMark::None
        };
        crate::widgets::chosen_outline(ui, preview, mark, StrokeKind::Outside, 0);
    } else {
        let border = if resp.hovered() {
            theme::TEXT2
        } else {
            theme::LINE2
        };
        ui.painter().rect_stroke(
            preview,
            CornerRadius::ZERO,
            Stroke::new(1.0, border),
            StrokeKind::Outside,
        );
    }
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
pub fn paint_preview(ui: &Ui, r: Rect, p: Option<Pattern>) {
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
        Some(Pattern::ColorBars) => {
            // The SMPTE bars, from the same layout the screen is drawn from.
            for b in seraphim_core::patterns::smpte_bars() {
                let part = Rect::from_min_size(
                    pos2(
                        r.left() + b.x as f32 * r.width(),
                        r.top() + b.y as f32 * r.height(),
                    ),
                    vec2(b.w as f32 * r.width() + 0.5, b.h as f32 * r.height() + 0.5),
                );
                match b.fill {
                    BarFill::Solid([cr, cg, cb]) => {
                        painter.rect_filled(
                            part,
                            CornerRadius::ZERO,
                            Color32::from_rgb(cr, cg, cb),
                        );
                    }
                    BarFill::Ramp => {
                        let mut mesh = Mesh::default();
                        let v = |pos, c| Vertex {
                            pos,
                            uv: WHITE_UV,
                            color: c,
                        };
                        mesh.vertices.extend([
                            v(part.left_top(), Color32::BLACK),
                            v(part.right_top(), Color32::WHITE),
                            v(part.right_bottom(), Color32::WHITE),
                            v(part.left_bottom(), Color32::BLACK),
                        ]);
                        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                        painter.add(Shape::mesh(mesh));
                    }
                }
            }
        }
        Some(Pattern::White) => solid(Color32::WHITE),
        Some(Pattern::Black) => solid(Color32::BLACK),
        Some(Pattern::Gray50) => solid(Color32::from_gray(128)),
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
            // The red crosshair through the middle.
            let [cr, cg, cb] = seraphim_core::patterns::OUTLINE_CROSS;
            let red = Stroke::new(1.5, Color32::from_rgb(cr, cg, cb));
            painter.vline(r.center().x, r.y_range(), red);
            painter.hline(r.x_range(), r.center().y, red);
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
    }
}
