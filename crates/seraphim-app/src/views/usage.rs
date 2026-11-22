//! The small "CPU 0.4% · RAM 1.2%" readout of Seraphim's own use: top right of the
//! canvas, or at the left of the Tabular view's audio bar (off by default; Settings → Debug).

use egui::{Align2, Id, Pos2, Rect, Sense, Ui};

use crate::app::SeraphimApp;
use crate::theme;

/// Draws the readout with its `anchor` corner at `at`. Nothing when it's turned off or
/// there's no reading yet. Returns the rect it took.
pub fn readout(ui: &Ui, app: &SeraphimApp, at: Pos2, anchor: Align2) -> Option<Rect> {
    if !app.settings.show_usage {
        return None;
    }
    let u = app.usage()?;
    let g = ui
        .painter()
        .layout_no_wrap(u.label(), theme::small(), theme::TEXT3);
    let rect = anchor.anchor_size(at, g.size());
    ui.painter().galley(rect.min, g, theme::TEXT3);
    ui.interact(rect, Id::unique("usage_readout"), Sense::hover())
        .on_hover_text(format!(
            "{}\n{} MB",
            app.i18n.t("usage-tip"),
            u.working_set / (1 << 20)
        ));
    Some(rect)
}
