//! The Patterns section: the test patterns as tiles.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::theme;
use crate::widgets::caps_heading;
use egui::{Rect, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::patterns::Pattern;
use seraphim_core::show::{Screen, Section};

use super::header::stage_switch;
use super::{edit, mark_of};

/// The test patterns: click one to show it over everything, click it again to take it
/// away.
pub(super) fn pattern_section(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("pw-patterns"));
    stage_switch(ui, app, m, s, Section::Pattern, out);
    // None first: takes the pattern away.
    let choices: Vec<Option<Pattern>> = std::iter::once(None)
        .chain(Pattern::ALL.into_iter().map(Some))
        .chain(
            app.folders
                .extra_patterns()
                .into_iter()
                .map(|n| Some(Pattern::Extra(n))),
        )
        .collect();
    egui::Grid::new("pattern_window_grid")
        .num_columns(4)
        .spacing(vec2(8.0, 8.0))
        .show(ui, |ui| {
            for (i, p) in choices.iter().enumerate() {
                let on = s.pattern == *p;
                let label = p.map_or_else(
                    || t("pattern-none"),
                    |p| app.folders.extra_label(p).unwrap_or_else(|| t(p.text_id())),
                );
                let mut resp =
                    crate::views::patterns::tile(ui, *p, &label, on, mark_of(s, Section::Pattern));
                // A pattern file that isn't an SVG: an orange outline, and why.
                if let Some((file, why)) = p.and_then(|p| app.folders.pattern_notes.get(&p)) {
                    let preview = Rect::from_min_size(resp.rect.min, vec2(resp.rect.width(), 40.0));
                    ui.painter().rect_stroke(
                        preview,
                        egui::CornerRadius::ZERO,
                        egui::Stroke::new(1.5, theme::WARNING_ORANGE),
                        egui::StrokeKind::Inside,
                    );
                    resp = resp.on_hover_text(crate::messages::not_svg(&app.i18n, file, *why));
                }
                // A click picks it (or takes it away); a double-click picks it and puts
                // Patterns Live.
                match crate::widgets::single_or_double(ui, &resp) {
                    Some(crate::widgets::Clicks::Single) => out.push(Command::ShowPattern {
                        gdi_name: m.gdi_name.clone(),
                        pattern: match p {
                            Some(p) if !on => Some(*p),
                            _ => None,
                        },
                    }),
                    Some(crate::widgets::Clicks::Double) => {
                        out.push(Command::ShowPattern {
                            gdi_name: m.gdi_name.clone(),
                            pattern: *p,
                        });
                        if p.is_some() {
                            edit(out, m, ScreenEdit::Stage(Section::Pattern, false));
                        }
                    }
                    None => {}
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
}
