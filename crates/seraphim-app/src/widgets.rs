//! Hand-painted controls matching the mockups' `.btn`, `.vd` and `.cnt` styles.

use egui::{
    Align2, Color32, CornerRadius, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

use crate::icons::Icon;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Grey fill and outline (`.btn`).
    Normal,
    /// No fill or outline until hovered (`.btn.q`), for window controls and settings.
    Quiet,
    /// Accent fill (`.btn.pri`): Apply, Keep.
    Primary,
}

/// A toolbar or bottom-bar button: optional icon, optional label, optional count badge
/// and dropdown chevron. Icon-only buttons are 34 × 34.
#[must_use]
pub struct Btn<'a> {
    icon: Option<Icon>,
    label: Option<&'a str>,
    kind: Kind,
    on: bool,
    enabled: bool,
    chevron: bool,
    count: Option<usize>,
    tip: Option<&'a str>,
    min_width: f32,
    muted_label: bool,
}

impl<'a> Btn<'a> {
    pub fn new(icon: Icon, label: &'a str) -> Self {
        Self::base(Some(icon), Some(label))
    }

    pub fn icon(icon: Icon) -> Self {
        Self::base(Some(icon), None)
    }

    fn base(icon: Option<Icon>, label: Option<&'a str>) -> Self {
        Self {
            icon,
            label,
            kind: Kind::Normal,
            on: false,
            enabled: true,
            chevron: false,
            count: None,
            tip: None,
            min_width: 0.0,
            muted_label: false,
        }
    }

    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// Active toggle: accent outline, faint accent fill, accent icon and text.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Adds a dropdown chevron at the right.
    pub fn chevron(mut self) -> Self {
        self.chevron = true;
        self
    }

    /// A count badge after the label (hidden when zero).
    pub fn count(mut self, n: usize) -> Self {
        self.count = (n > 0).then_some(n);
        self
    }

    pub fn tip(mut self, tip: &'a str) -> Self {
        self.tip = Some(tip);
        self
    }

    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = w;
        self
    }

    /// Draws the label in the placeholder grey (e.g. "Profile" with no profiles saved).
    pub fn muted_label(mut self) -> Self {
        self.muted_label = true;
        self
    }

    /// Hides the label (narrow window); the label becomes the tooltip if there is none.
    pub fn icon_only(mut self, icon_only: bool) -> Self {
        if icon_only && self.icon.is_some() {
            self.tip = self.tip.or(self.label);
            self.label = None;
        }
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let font = if self.kind == Kind::Primary {
            theme::button_strong()
        } else {
            theme::body()
        };
        let galley = self.label.map(|t| {
            ui.painter()
                .layout_no_wrap(t.to_owned(), font, Color32::PLACEHOLDER)
        });
        let badge = self.count.map(|n| {
            ui.painter()
                .layout_no_wrap(n.to_string(), theme::label_caps(), Color32::WHITE)
        });

        let icon_only = galley.is_none() && !self.chevron && badge.is_none();
        let width = if icon_only {
            theme::BUTTON_H
        } else {
            let mut w = theme::BUTTON_PAD_X * 2.0;
            let mut parts = 0;
            if self.icon.is_some() {
                w += theme::ICON;
                parts += 1;
            }
            if let Some(g) = &galley {
                w += g.size().x;
                parts += 1;
            }
            if let Some(b) = &badge {
                w += badge_width(b.size().x);
                parts += 1;
            }
            if self.chevron {
                w += theme::ICON_SMALL;
                parts += 1;
            }
            w + theme::BUTTON_GAP * (parts - 1).max(0) as f32
        };
        let size = vec2(width.max(self.min_width), theme::BUTTON_H);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, mut response) = ui.allocate_exact_size(size, sense);

        let accessible = self.label.or(self.tip).unwrap_or_default().to_owned();
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &accessible));

        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, &response, galley, badge);
        }
        if let Some(tip) = self.tip {
            response = response.on_hover_text(tip);
        }
        response
    }

    fn paint(
        &self,
        ui: &Ui,
        rect: Rect,
        response: &Response,
        galley: Option<std::sync::Arc<egui::Galley>>,
        badge: Option<std::sync::Arc<egui::Galley>>,
    ) {
        let hovered = self.enabled && response.hovered();
        let pressed = self.enabled && response.is_pointer_button_down_on();
        let (mut fill, mut stroke, mut fg) = match (self.kind, self.on) {
            (Kind::Primary, _) => (theme::ACCENT, theme::ACCENT, Color32::WHITE),
            (_, true) => (theme::ACCENT_FAINT, theme::ACCENT, theme::ACCENT),
            (Kind::Normal, false) => (
                if hovered { theme::HOVER } else { theme::BG3 },
                theme::LINE,
                theme::TEXT,
            ),
            (Kind::Quiet, false) => {
                if hovered {
                    (theme::BG3, Color32::TRANSPARENT, theme::TEXT)
                } else {
                    (Color32::TRANSPARENT, Color32::TRANSPARENT, theme::TEXT2)
                }
            }
        };
        if self.kind == Kind::Primary && hovered {
            fill = fill.gamma_multiply(0.9);
        }
        if pressed {
            fill = fill.gamma_multiply(0.8);
        }
        let mut chevron_color = theme::TEXT3;
        let mut label_color = if self.muted_label { theme::TEXT3 } else { fg };
        if !self.enabled {
            let a = theme::DISABLED_ALPHA;
            (fill, stroke, fg) = (
                fill.gamma_multiply(a),
                stroke.gamma_multiply(a),
                fg.gamma_multiply(a),
            );
            chevron_color = chevron_color.gamma_multiply(a);
            label_color = label_color.gamma_multiply(a);
        }

        let p = ui.painter();
        let radius = CornerRadius::same(theme::BUTTON_RADIUS);
        p.rect_filled(rect, radius, fill);
        if stroke != Color32::TRANSPARENT {
            p.rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
        }
        if response.has_focus() {
            p.rect_stroke(
                rect.expand(2.0),
                radius,
                Stroke::new(1.0, theme::ACCENT),
                StrokeKind::Outside,
            );
        }

        let cy = rect.center().y;
        let icon_only = galley.is_none() && !self.chevron && badge.is_none();
        if icon_only {
            if let Some(icon) = self.icon {
                icon.paint(
                    ui,
                    Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON)),
                    fg,
                );
            }
            return;
        }
        let mut x = rect.left() + theme::BUTTON_PAD_X;
        if let Some(icon) = self.icon {
            let r = Rect::from_min_size(pos2(x, cy - theme::ICON / 2.0), Vec2::splat(theme::ICON));
            icon.paint(ui, r, fg);
            x = r.right() + theme::BUTTON_GAP;
        }
        if let Some(g) = galley {
            let w = g.size().x;
            p.galley(pos2(x, cy - g.size().y / 2.0), g, label_color);
            x += w + theme::BUTTON_GAP;
        }
        if let Some(b) = badge {
            let bw = badge_width(b.size().x);
            let r = Rect::from_min_size(pos2(x, cy - 9.0), vec2(bw, 18.0));
            p.rect_filled(
                r,
                CornerRadius::same(9),
                theme::faded(theme::ACCENT, if self.enabled { 1.0 } else { 0.35 }),
            );
            p.galley(
                Align2::CENTER_CENTER.anchor_size(r.center(), b.size()).min,
                b,
                Color32::WHITE,
            );
        }
        if self.chevron {
            let r = Rect::from_center_size(
                pos2(
                    rect.right() - theme::BUTTON_PAD_X - theme::ICON_SMALL / 2.0,
                    cy,
                ),
                Vec2::splat(theme::ICON_SMALL),
            );
            Icon::ChevronDown.paint(ui, r, chevron_color);
        }
    }
}

fn badge_width(text_w: f32) -> f32 {
    (text_w + 10.0).max(18.0)
}

/// A vertical divider between button groups (`.vd`).
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 24.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0, theme::LINE),
    );
}
