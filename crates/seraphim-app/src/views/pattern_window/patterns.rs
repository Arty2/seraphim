//! The Patterns section: the test patterns as tiles.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::theme;
use egui::{Rect, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::patterns::Pattern;
use seraphim_core::show::{Screen, Section};

use super::header::section_head;
use super::{edit, mark_of};

/// Pattern tiles across the section.
const COLUMNS: usize = 4;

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
    section_head(ui, app, m, s, Section::Pattern, &t("pw-patterns"), out);
    // No "none" tile: the section's Clear takes the pattern away, as does clicking the
    // chosen one again.
    let choices: Vec<Pattern> = Pattern::ALL
        .into_iter()
        .chain(app.folders.extra_patterns().into_iter().map(Pattern::Extra))
        .collect();
    // Four across, the section's width, as the media's recent tiles.
    let gap = super::media::RECENT_GAP;
    let side = (super::WIDTH - gap * (COLUMNS - 1) as f32) / COLUMNS as f32;
    egui::Grid::new("pattern_window_grid")
        .num_columns(COLUMNS)
        .spacing(vec2(gap, 8.0))
        .show(ui, |ui| {
            for (i, p) in choices.iter().enumerate() {
                let p = *p;
                let on = s.pattern == Some(p);
                let label = app.folders.extra_label(p).unwrap_or_else(|| t(p.text_id()));
                let mut resp = crate::views::patterns::tile(
                    ui,
                    Some(p),
                    &label,
                    on,
                    mark_of(s, Section::Pattern),
                    side,
                );
                // A pattern file that isn't an SVG: an orange outline, and why.
                if let Some((file, why)) = app.folders.pattern_notes.get(&p) {
                    let preview = Rect::from_min_size(
                        resp.rect.min,
                        vec2(resp.rect.width(), resp.rect.width() * 9.0 / 16.0),
                    );
                    ui.painter().rect_stroke(
                        preview,
                        egui::CornerRadius::ZERO,
                        egui::Stroke::new(1.5, theme::WARNING_ORANGE),
                        egui::StrokeKind::Inside,
                    );
                    resp = resp.on_hover_text(crate::messages::not_svg(&app.i18n, file, *why));
                }
                // A click picks it (or takes it away, chosen); a double-click picks it and
                // puts Patterns Live.
                match crate::widgets::single_or_double(ui, &resp) {
                    Some(crate::widgets::Clicks::Single) => out.push(Command::ShowPattern {
                        gdi_name: m.gdi_name.clone(),
                        pattern: (!on).then_some(p),
                    }),
                    Some(crate::widgets::Clicks::Double) => {
                        out.push(Command::ShowPattern {
                            gdi_name: m.gdi_name.clone(),
                            pattern: Some(p),
                        });
                        edit(out, m, ScreenEdit::Stage(Section::Pattern, false));
                    }
                    None => {}
                }
                if i % COLUMNS == COLUMNS - 1 {
                    ui.end_row();
                }
            }
        });
}
