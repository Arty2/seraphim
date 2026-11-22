//! The inspector sidebar (mockup `.panel`): Settings and Specs tabs for the selected
//! monitor. Content arrives with monitors in M1.

use egui::{Align2, CornerRadius, Frame, Id, Panel, Rect, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::settings::InspectorTab;

use crate::app::{Command, SeraphimApp};
use crate::theme;

pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    Panel::right("inspector")
        .exact_size(theme::INSPECTOR_W)
        .resizable(false)
        .frame(Frame::new().fill(theme::BG2))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let tabs_top = rect.top() + 8.0;
            let tab_h = 32.0;
            let mut x = rect.left() + 8.0;
            for (tab, id) in [
                (InspectorTab::Settings, "tab-settings"),
                (InspectorTab::Specs, "tab-specs"),
            ] {
                let label = app.i18n.t(id);
                let g = ui
                    .painter()
                    .layout_no_wrap(label, theme::body(), theme::TEXT);
                let r = Rect::from_min_size(pos2(x, tabs_top), vec2(g.size().x + 20.0, tab_h));
                let resp = ui.interact(r, Id::unique(("inspector_tab", id)), Sense::click());
                let on = app.settings.ui.inspector_tab == tab;
                let color = if on || resp.hovered() {
                    theme::TEXT
                } else {
                    theme::TEXT3
                };
                ui.painter().galley(
                    Align2::CENTER_CENTER.anchor_size(r.center(), g.size()).min,
                    g,
                    color,
                );
                if on {
                    let underline =
                        Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.right_bottom());
                    ui.painter()
                        .rect_filled(underline, CornerRadius::ZERO, theme::ACCENT);
                }
                if resp.clicked() {
                    out.push(Command::SetInspectorTab(tab));
                }
                x = r.right();
            }
            let line_y = tabs_top + tab_h;
            ui.painter()
                .hline(rect.x_range(), line_y, Stroke::new(1.0, theme::LINE));
            ui.painter().text(
                pos2(rect.center().x, line_y + 40.0),
                Align2::CENTER_CENTER,
                app.i18n.t("inspector-empty"),
                theme::body(),
                theme::TEXT3,
            );
        });
}
