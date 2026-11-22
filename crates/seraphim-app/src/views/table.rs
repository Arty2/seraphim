//! The Tabular view (mockup `table.t`): one row per monitor, one column per spec.
//! Rows arrive in M1.

use egui::{Align2, CentralPanel, Frame, Stroke, Ui, pos2};

use crate::app::{Command, SeraphimApp};
use crate::theme;

/// Column header ids, after the thumbnail, number, primary marker and blackout columns.
const COLUMNS: &[&str] = &[
    "col-model",
    "col-brand",
    "col-size",
    "col-resolution",
    "col-refresh",
    "col-scale",
    "col-orientation",
    "col-hdr",
    "col-bit-depth",
    "col-brightness",
    "col-contrast",
    "col-port",
    "col-graphics-card",
];

pub fn show(ui: &mut Ui, app: &SeraphimApp, _out: &mut Vec<Command>) {
    CentralPanel::no_frame()
        .frame(Frame::new().fill(theme::BG))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let p = ui.painter_at(rect);
            let header_h = 36.0;
            // Thumbnail and # come first.
            let mut x = rect.left() + 10.0 + 96.0 + 30.0;
            for id in COLUMNS {
                let r = p.text(
                    pos2(x, rect.top() + header_h / 2.0),
                    Align2::LEFT_CENTER,
                    app.i18n.t(id).to_uppercase(),
                    theme::label_caps(),
                    theme::TEXT3,
                );
                x = r.right() + 20.0;
            }
            p.hline(
                rect.x_range(),
                rect.top() + header_h,
                Stroke::new(1.0, theme::LINE),
            );
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                app.i18n.t("canvas-empty"),
                theme::body(),
                theme::TEXT3,
            );
        });
}
