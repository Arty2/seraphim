//! The small readout of Seraphim's own use, three lines ("CPU 03%", "RAM 12%" and the
//! previews' frames per second, "FPS 30"): top
//! right of the canvas, or at the left of the Tabular view's audio bar (off by default;
//! Settings → Debug).

use egui::{Align, Align2, Id, Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::app::SeraphimApp;
use crate::theme;

/// Draws the readout with its `anchor` corner at `at`; lines line up on that side.
/// Nothing when it's turned off or there's no reading yet. Returns the rect it took.
pub fn readout(ui: &Ui, app: &SeraphimApp, at: Pos2, anchor: Align2) -> Option<Rect> {
    if !app.settings.show_usage {
        return None;
    }
    let u = app.usage()?;
    let (cpu, ram) = u.digits();
    let line = |id: &str, pct: String| {
        ui.painter().layout_no_wrap(
            app.i18n.t_args(id, &[("pct", pct.into())]),
            theme::small(),
            theme::TEXT3,
        )
    };
    let fps = format!("{:02}", app.previews.fps().min(99));
    let lines = [
        line("usage-cpu", cpu),
        line("usage-ram", ram),
        line("usage-fps", fps),
    ];
    let width = lines.iter().map(|g| g.size().x).fold(0.0, f32::max);
    let height: f32 = lines.iter().map(|g| g.size().y).sum();
    let rect = anchor.anchor_size(at, vec2(width, height));
    let mut y = rect.top();
    for g in lines {
        let x = match anchor.x() {
            Align::Max => rect.right() - g.size().x,
            Align::Center => rect.center().x - g.size().x / 2.0,
            Align::Min => rect.left(),
        };
        let h = g.size().y;
        ui.painter().galley(pos2(x, y), g, theme::TEXT3);
        y += h;
    }
    ui.interact(rect, Id::unique("usage_readout"), Sense::hover())
        .on_hover_text(format!(
            "{}\n{}",
            app.i18n.t("usage-tip"),
            app.i18n
                .t_args("usage-mb", &[("mb", (u.working_set / (1 << 20)).into())])
        ));
    Some(rect)
}
