//! The test-pattern swatch in the inspector header and its picker (mockups 06i, 06j).
//!
//! The swatch is a sharp-cornered square: crossed by both diagonals when no pattern is
//! shown on that monitor, a miniature of the pattern (blue outline) while one is. The
//! picker lists None and the patterns; Image has Choose…, Folder, and Tile / Fit / Cover.

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{
    Align, Color32, CornerRadius, Layout, Rect, RectAlign, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, Ui, pos2, vec2,
};
use seraphim_core::model::Monitor;
use seraphim_core::patterns::{BARS, Pattern};
use seraphim_core::settings::ImageFit;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, popup_frame};

pub const SWATCH: f32 = 28.0;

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
    let resp = resp.on_hover_text(tip);
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .align(RectAlign::BOTTOM_END)
        .gap(6.0)
        .show(|ui| {
            picker(ui, app, m, active, out);
        });
}

fn picker(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    active: Option<Pattern>,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    ui.set_width(4.0 * 76.0);
    let image = app.pattern_image.as_ref();
    let choices: Vec<Option<Pattern>> = std::iter::once(None)
        .chain(
            Pattern::ALL
                .iter()
                .copied()
                .filter(|p| *p != Pattern::Image)
                .map(Some),
        )
        .collect();
    egui::Grid::new("pattern_grid")
        .num_columns(4)
        .spacing(vec2(8.0, 8.0))
        .show(ui, |ui| {
            for (i, choice) in choices.iter().enumerate() {
                let label = choice.map_or_else(|| t("pattern-none"), |p| t(p.text_id()));
                if tile(
                    ui,
                    *choice,
                    &label,
                    *choice == active,
                    image.map(|i| &i.texture),
                )
                .clicked()
                {
                    out.push(Command::ShowPattern {
                        gdi_name: m.gdi_name.clone(),
                        pattern: *choice,
                    });
                    ui.close();
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::LINE));
    ui.add_space(6.0);

    // Image: preview + name and size, then Choose… / Folder and the fit.
    ui.horizontal(|ui| {
        let resp = tile(
            ui,
            Some(Pattern::Image),
            &t("pattern-image"),
            active == Some(Pattern::Image),
            image.map(|i| &i.texture),
        );
        if resp.clicked() && image.is_some() {
            out.push(Command::ShowPattern {
                gdi_name: m.gdi_name.clone(),
                pattern: Some(Pattern::Image),
            });
            ui.close();
        }
        ui.vertical(|ui| {
            let info = image.map_or_else(
                || t("pattern-no-image"),
                |i| format!("{} · {} × {}", i.name, i.width, i.height),
            );
            ui.label(
                egui::RichText::new(info)
                    .font(theme::small())
                    .color(theme::TEXT2),
            );
            ui.horizontal(|ui| {
                if Btn::new(Icon::FolderAdd, &t("pattern-choose"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::ChoosePatternImage);
                }
                if Btn::icon(Icon::FolderMoveTo)
                    .tip(&t("pattern-folder"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::OpenImagesFolder);
                }
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let fit = app.settings.test_pattern.fit;
                for (f, icon, id) in [
                    (ImageFit::Tile, Icon::Grid, "fit-tile"),
                    (ImageFit::Fit, Icon::FitToScreen, "fit-fit"),
                    (ImageFit::Cover, Icon::FitToHeight, "fit-cover"),
                ] {
                    if Btn::new(icon, &t(id)).on(fit == f).show(ui).clicked() && fit != f {
                        out.push(Command::SetImageFit(f));
                    }
                }
            });
        });
    });
}

/// A picker tile: preview above, name below.
fn tile(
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

/// Draws a miniature of a pattern (or the crossed "none" square) in `r`.
pub fn paint_preview(ui: &Ui, r: Rect, p: Option<Pattern>, image: Option<&TextureHandle>) {
    let painter = ui.painter_at(r);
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
            solid(Color32::BLACK);
            let s = Stroke::new(1.0, Color32::WHITE);
            painter.rect_stroke(r, CornerRadius::ZERO, s, StrokeKind::Inside);
            painter.line_segment([r.left_top(), r.right_bottom()], s);
            painter.line_segment([r.right_top(), r.left_bottom()], s);
        }
        Some(Pattern::Motion) => {
            // The swatch: a ticker row with one cell lit, and the bar.
            solid(Color32::BLACK);
            let cell = r.width() / 8.0;
            let row = Rect::from_min_size(
                pos2(r.left() + 3.0 * cell, r.top() + r.height() * 0.15),
                vec2(cell - 1.0, r.height() * 0.15),
            );
            painter.rect_filled(row, CornerRadius::ZERO, Color32::WHITE);
            let bar = Rect::from_min_size(
                pos2(r.center().x - 1.5, r.top() + r.height() * 0.4),
                vec2(3.0, r.height() * 0.45),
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
