//! The Graphical canvas (mockup `.canvas`): monitors drawn to scale on a dot grid, with the
//! Pixels / Physical switch in the bottom-left corner. Monitors arrive in M1.

use egui::{Align2, CentralPanel, Frame, Rect, Ui, pos2, vec2};
use seraphim_core::settings::CanvasUnits;

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::Btn;

const GRID: f32 = 16.0;

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    CentralPanel::no_frame()
        .frame(Frame::new().fill(theme::CANVAS))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            dot_grid(ui, rect);

            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                app.i18n.t("canvas-empty"),
                theme::body(),
                theme::TEXT3,
            );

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
        });
}

/// 1 px dots every 16 px (`radial-gradient(circle, #2c2c2c 1px, transparent 1px) 0 0/16px 16px`).
fn dot_grid(ui: &Ui, rect: Rect) {
    let p = ui.painter_at(rect);
    let mut y = rect.top() + GRID / 2.0;
    while y < rect.bottom() {
        let mut x = rect.left() + GRID / 2.0;
        while x < rect.right() {
            p.rect_filled(
                Rect::from_center_size(pos2(x, y), vec2(1.5, 1.5)),
                0.0,
                theme::CANVAS_DOT,
            );
            x += GRID;
        }
        y += GRID;
    }
}
