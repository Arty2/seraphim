//! The small readout of Seraphim's own use, two stacked lines ("CPU 3%" over
//! "RAM 330 MB"), off by default (Settings → Debug): in the toolbar right after the gear,
//! in both views, and in the widget after its frame rate. The frame rate is the toolbar's own button.

use egui::{Align, Align2, Id, Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::app::SeraphimApp;
use crate::theme;

/// The readout's two lines, or `None` when it's turned off or there's no reading yet.
fn lines(ui: &Ui, app: &SeraphimApp) -> Option<[std::sync::Arc<egui::Galley>; 2]> {
    if !app.settings.show_usage {
        return None;
    }
    let u = app.usage()?;
    let (cpu, _) = u.digits();
    let cpu = cpu.trim_start_matches('0').to_owned();
    let cpu = if cpu.is_empty() { "0".to_owned() } else { cpu };
    let line = |text: String| {
        ui.painter()
            .layout_no_wrap(text, theme::small(), theme::TEXT3)
    };
    Some([
        line(app.i18n.t_args("usage-cpu", &[("pct", cpu.into())])),
        line(
            app.i18n
                .t_args("usage-ram", &[("mb", u.megabytes().into())]),
        ),
    ])
}

/// Draws the readout with its `anchor` corner at `at`; lines line up on that side.
/// Nothing when it's turned off or there's no reading yet. Returns the rect it took.
pub fn readout(ui: &Ui, app: &SeraphimApp, at: Pos2, anchor: Align2) -> Option<Rect> {
    let lines = lines(ui, app)?;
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
        .on_hover_text(app.i18n.t("usage-tip"));
    Some(rect)
}

/// The readout in a toolbar row: as tall as the buttons, its two lines centered on them,
/// its width kept for the widest it reads, so the row doesn't shift as the numbers change.
pub fn in_row(ui: &mut Ui, app: &SeraphimApp) {
    if lines(ui, app).is_none() {
        return;
    }
    let widest = ui
        .painter()
        .layout_no_wrap(
            app.i18n.t_args("usage-ram", &[("mb", 8888.into())]),
            theme::small(),
            theme::TEXT3,
        )
        .size()
        .x;
    let (r, _) = ui.allocate_exact_size(vec2(widest, theme::BUTTON_H), Sense::hover());
    readout(ui, app, r.left_center(), Align2::LEFT_CENTER);
}
