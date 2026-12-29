//! Hand-painted controls matching the mockups' `.btn`, `.vd` and `.cnt` styles.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Galley, Margin, Rect, Response, Role, Sense,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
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
    /// Red fill: a destructive action waiting for its confirming click.
    Danger,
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
    /// The widest it gets: a longer label is cut with "…".
    max_width: f32,
    /// As wide as it's tall, its label in the middle.
    square: bool,
    muted_label: bool,
    /// Not available in this build: a dashed outline instead of a greyed-out button.
    unavailable: bool,
    /// A plain button with an accent outline while enabled (Apply).
    accent_outline: bool,
    /// Hovered or pressed as Windows reports it (the title bar's Maximize, whose mouse
    /// messages go to Snap Layouts instead of the UI).
    looks: (bool, bool),
    /// The icon turned left for right.
    mirrored: bool,
    /// The icon's and label's colour while enabled, in place of the kind's.
    tint: Option<Color32>,
    /// A plain button's fill and outline turned this far (0 to 1) toward a colour, the
    /// label white from halfway: FTB while the screen fades to black.
    blend: Option<(Color32, f32)>,
    /// A quiet button that shows hover by its icon alone, with no background.
    flat: bool,
}

impl<'a> Btn<'a> {
    pub fn new(icon: Icon, label: &'a str) -> Self {
        Self::base(Some(icon), Some(label))
    }

    pub fn icon(icon: Icon) -> Self {
        Self::base(Some(icon), None)
    }

    /// Text only (with an optional chevron), e.g. "65 %".
    pub fn text(label: &'a str) -> Self {
        Self::base(None, Some(label))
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
            max_width: f32::INFINITY,
            square: false,
            blend: None,
            flat: false,
            muted_label: false,
            accent_outline: false,
            unavailable: false,
            looks: (false, false),
            mirrored: false,
            tint: None,
        }
    }

    /// Colours the icon and label `tint` while it's enabled (a Show section's Clear in
    /// the Preview colour while there's something to clear).
    pub fn tint(mut self, tint: Option<Color32>) -> Self {
        self.tint = tint;
        self
    }

    /// The icon turned left for right: a two-way switch's other side (black / white),
    /// where the accent's "on" would read as one side being off.
    pub fn mirrored(mut self, mirrored: bool) -> Self {
        self.mirrored = mirrored;
        self
    }

    /// A plain button outlined in the accent while enabled: the main action of a row
    /// that otherwise looks like its neighbours (Apply).
    pub fn accent_outline(mut self) -> Self {
        self.accent_outline = true;
        self
    }

    /// Something this build doesn't do (Apply without the `apply` feature): not
    /// clickable, drawn with a dashed outline at full strength, so it doesn't look like
    /// a button that's only waiting for something.
    pub fn unavailable(mut self) -> Self {
        self.unavailable = true;
        self.enabled = false;
        self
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

    /// Draws it hovered and/or pressed whatever the UI's pointer says.
    pub fn looks(mut self, hovered: bool, pressed: bool) -> Self {
        self.looks = (hovered, pressed);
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

    /// Turns the outline and label `amount` (0 to 1) of the way to `color`, with no fill
    /// (a fade shown as it runs).
    pub fn blend(mut self, color: Color32, amount: f32) -> Self {
        self.blend = (amount > 0.0).then_some((color, amount.clamp(0.0, 1.0)));
        self
    }

    /// Hovered, only the icon and label brighten: no background (a quiet button).
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }

    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = w;
        self
    }

    /// The widest it gets: a longer label is cut with "…" ([`Self::label_cut`] says so).
    pub fn max_width(mut self, w: f32) -> Self {
        self.max_width = w;
        self
    }

    /// As wide as it's tall, as an icon-only one, with a short label ("px") in the middle.
    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// Whether [`Self::max_width`] cuts the label.
    pub fn label_cut(&self, ui: &Ui) -> bool {
        self.galleys(ui).0.is_some_and(|g| g.elided)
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

    /// The label and the count badge, laid out.
    fn galleys(&self, ui: &Ui) -> (Option<Arc<Galley>>, Option<Arc<Galley>>) {
        let font = if matches!(self.kind, Kind::Primary | Kind::Danger) {
            theme::button_strong()
        } else {
            theme::body()
        };
        // Room for the label within max_width: the rest of the button's parts first.
        let mut others = theme::BUTTON_PAD_X * 2.0;
        if self.icon.is_some() {
            others += theme::ICON + theme::BUTTON_GAP;
        }
        if self.chevron {
            others += theme::ICON_SMALL + theme::BUTTON_GAP;
        }
        let galley = self.label.map(|t| {
            if self.max_width.is_finite() {
                truncated(ui, t, font, Color32::PLACEHOLDER, self.max_width - others)
            } else {
                ui.painter()
                    .layout_no_wrap(t.to_owned(), font, Color32::PLACEHOLDER)
            }
        });
        let badge = self.count.map(|n| {
            ui.painter()
                .layout_no_wrap(n.to_string(), theme::label_caps(), Color32::WHITE)
        });
        (galley, badge)
    }

    /// How wide it will be when shown, for laying out a row before drawing it.
    pub fn width(&self, ui: &Ui) -> f32 {
        let (galley, badge) = self.galleys(ui);
        self.width_of(galley.as_ref(), badge.as_ref())
    }

    fn width_of(&self, galley: Option<&Arc<Galley>>, badge: Option<&Arc<Galley>>) -> f32 {
        let icon_only = galley.is_none() && !self.chevron && badge.is_none();
        let width = if icon_only || self.square {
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
        width.max(self.min_width)
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let (galley, badge) = self.galleys(ui);
        let size = vec2(
            self.width_of(galley.as_ref(), badge.as_ref()),
            theme::BUTTON_H,
        );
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
            focus_ring(ui, &response, rect);
        }
        // An empty tip shows nothing; a disabled button's tip still shows (it says why).
        if let Some(tip) = self.tip.filter(|t| !t.is_empty()) {
            response = response.on_hover_text(tip).on_disabled_hover_text(tip);
        }
        if self.enabled {
            response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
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
        let hovered = self.enabled && (response.hovered() || self.looks.0);
        let pressed = self.enabled && (response.is_pointer_button_down_on() || self.looks.1);
        let (mut fill, mut stroke, mut fg) = match (self.kind, self.on) {
            (Kind::Primary, _) => (theme::accent(), theme::accent(), Color32::WHITE),
            (Kind::Danger, _) => (theme::DANGER, theme::DANGER, Color32::WHITE),
            // A header button that's on: only its icon in the accent, no fill or outline.
            (Kind::Quiet, true) => (
                if hovered {
                    theme::BG3
                } else {
                    Color32::TRANSPARENT
                },
                Color32::TRANSPARENT,
                theme::accent(),
            ),
            (_, true) => (theme::accent_faint(), theme::accent(), theme::accent()),
            (Kind::Normal, false) => (
                if hovered { theme::HOVER } else { theme::BG3 },
                theme::LINE,
                theme::TEXT,
            ),
            (Kind::Quiet, false) => {
                if hovered {
                    let fill = if self.flat {
                        Color32::TRANSPARENT
                    } else {
                        theme::BG3
                    };
                    (fill, Color32::TRANSPARENT, theme::TEXT)
                } else {
                    (Color32::TRANSPARENT, Color32::TRANSPARENT, theme::TEXT2)
                }
            }
        };
        if let Some((to, t)) = self.blend {
            // Outline and label only, no fill, as the Panic and Blackout buttons' colour.
            fill = Color32::TRANSPARENT;
            stroke = mix(stroke, to, t);
            fg = mix(fg, to, t);
        }
        if matches!(self.kind, Kind::Primary | Kind::Danger) && hovered {
            fill = fill.gamma_multiply(0.9);
        }
        if self.accent_outline && self.enabled && !self.on {
            stroke = theme::accent();
        }
        if pressed {
            fill = fill.gamma_multiply(0.8);
        }
        if let Some(t) = self.tint {
            fg = t;
        }
        let mut chevron_color = theme::TEXT3;
        let mut label_color = if self.muted_label { theme::TEXT3 } else { fg };
        if self.unavailable {
            (fill, stroke, fg) = (Color32::TRANSPARENT, theme::TEXT3, theme::TEXT2);
            label_color = theme::TEXT2;
        } else if !self.enabled {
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
        if self.unavailable {
            dashed_outline(p, rect.shrink(0.5), Stroke::new(1.0, stroke), 4.0, 3.0);
        } else if stroke != Color32::TRANSPARENT {
            p.rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
        }
        // No focus ring on dropdowns: they keep focus after their menu closes, and the
        // ring reads as a stray outline.
        if response.has_focus() && !self.chevron {
            p.rect_stroke(
                rect.expand(2.0),
                radius,
                Stroke::new(1.0, theme::accent()),
                StrokeKind::Outside,
            );
        }

        let cy = rect.center().y;
        let icon_only = galley.is_none() && !self.chevron && badge.is_none();
        if icon_only {
            if let Some(icon) = self.icon {
                icon.paint_mirrored(
                    ui,
                    Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON)),
                    fg,
                    self.mirrored,
                );
            }
            return;
        }
        let mut x = rect.left() + theme::BUTTON_PAD_X;
        if let Some(icon) = self.icon {
            let r = Rect::from_min_size(pos2(x, cy - theme::ICON / 2.0), Vec2::splat(theme::ICON));
            icon.paint_mirrored(ui, r, fg, self.mirrored);
            x = r.right() + theme::BUTTON_GAP;
        }
        if let Some(g) = galley {
            let w = g.size().x;
            if self.square {
                x = rect.center().x - w / 2.0;
            }
            p.galley(cap_centred(ui, &g, x, cy), g, label_color);
            x += w + theme::BUTTON_GAP;
        }
        if let Some(b) = badge {
            // A circle up to two digits, a pill beyond.
            let bw = badge_width(b.size().x);
            let r = Rect::from_min_size(pos2(x, cy - BADGE_D / 2.0), vec2(bw, BADGE_D));
            p.rect_filled(
                r,
                CornerRadius::same((BADGE_D / 2.0) as u8),
                theme::faded(theme::accent(), if self.enabled { 1.0 } else { 0.35 }),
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

/// Where to draw a one-line `galley` so its capitals sit centred on `cy`.
///
/// Its left edge is at `x`, its top as [`cap_centred_top`] says, on a whole pixel so the
/// text stays crisp. Centring the line box instead puts labels visibly high: it makes
/// room for descenders below.
pub fn cap_centred(ui: &Ui, galley: &Galley, x: f32, cy: f32) -> egui::Pos2 {
    let size = galley
        .job
        .sections
        .first()
        .map_or(theme::body().size, |s| s.format.font_id.size);
    let ppp = ui.ctx().pixels_per_point();
    let top = cap_centred_top(galley, size, cy);
    pos2(x, (top * ppp).round() / ppp)
}

fn badge_width(text_w: f32) -> f32 {
    (text_w + 8.0).max(BADGE_D)
}

/// A count badge's height, and its width up to two digits: a circle, the same size
/// from 1 to 99.
const BADGE_D: f32 = 20.0;

/// A vertical divider between button groups (`.vd`).
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 24.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0, theme::LINE),
    );
}

/// A menu row (`.mi`): check mark column, label, highlight on hover.
pub fn menu_item(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), MENU_ITEM_H), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), theme::LINE);
    }
    if selected {
        let r = Rect::from_center_size(
            pos2(rect.left() + 19.0, rect.center().y),
            Vec2::splat(theme::ICON_SMALL),
        );
        Icon::Checkmark.paint(ui, r, theme::accent());
    }
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::body(), theme::TEXT);
    let at = cap_centred(ui, &g, rect.left() + 38.0, rect.center().y);
    ui.painter().galley(at, g, theme::TEXT);
    resp
}

/// A choice menu's rows ([`menu_item`]), scrolling where there are more than the window
/// has room for (a display can have dozens of resolutions), brought to the `current` one
/// as it opens. Returns the one picked.
fn choice_rows<T: PartialEq + Copy>(ui: &mut Ui, options: &[(T, String)], current: T) -> Option<T> {
    let mut picked = None;
    let ctx = ui.ctx().clone();
    // The frame it was last drawn in: not the one before, so it has just opened.
    let drawn = ui.scope_id().with("choice rows drawn");
    let frame = ctx.cumulative_frame_nr();
    let before = ctx.data_mut(|d| d.get_temp_mut_or_default::<u64>(drawn).to_owned());
    ctx.data_mut(|d| d.insert_temp(drawn, frame));
    let opened = frame.saturating_sub(before) > 1 || ui.is_sizing_pass();
    menu_scroll(ui, 0.0, |ui| {
        for (value, label) in options {
            let row = menu_item(ui, label, *value == current);
            if *value == current && opened {
                row.scroll_to_me(Some(egui::Align::Center));
            }
            if row.clicked() {
                picked = Some(*value);
                ui.close();
            }
        }
    });
    picked
}

/// Rows of a menu that may be more than the window has room for: they scroll then,
/// leaving `besides` points for what else the menu holds.
pub fn menu_scroll(ui: &mut Ui, besides: f32, add: impl FnOnce(&mut Ui)) {
    let room = ui.ctx().content_rect().height() - MENU_CLEAR - besides;
    egui::ScrollArea::vertical()
        .max_height(room.max(MENU_ITEM_H))
        .show(ui, add);
}

/// A [`menu_item`]'s height.
pub const MENU_ITEM_H: f32 = 34.0;
/// What a full menu leaves of the window's height: its own frame, and a margin round it.
const MENU_CLEAR: f32 = 48.0;

/// A choice menu's width: as wide as its widest item needs ([`menu_item`]), and at least
/// `at_least` (the dropdown it opens from), so it's never far wider than either.
pub fn choice_menu_width<'a>(
    ui: &Ui,
    labels: impl IntoIterator<Item = &'a str>,
    at_least: f32,
) -> f32 {
    let widest = labels
        .into_iter()
        .map(|l| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(l.to_owned(), theme::body(), theme::TEXT)
                    .size()
                    .x
            })
        })
        .fold(0.0, f32::max);
    (MENU_LABEL_X + widest + MENU_END_PAD + MENU_SLACK).max(at_least)
}

/// Right-click menus are as wide as their widest row needs, at least this: never a sliver.
pub const MENU_MIN_W: f32 = 140.0;
/// …and at most this: a long window title doesn't stretch one across the canvas (it's
/// shortened with …).
pub const MENU_MAX_W: f32 = 320.0;
/// Slack on a row's measured width, so the widest label isn't cut by the menu's
/// rounding to whole pixels.
const MENU_SLACK: f32 = 2.0;
/// A menu row's insides: the icon column before the label, the gap before a hint, and
/// the padding at the right end.
const MENU_LABEL_X: f32 = 38.0;
const MENU_HINT_GAP: f32 = 24.0;
const MENU_END_PAD: f32 = 12.0;

/// Starts a right-click menu at the width its rows asked for last time it was drawn
/// (menus are drawn every frame, and egui lays a new one out unseen first, so the width
/// is right by the time it shows).
pub fn menu_begin(ui: &mut Ui) {
    let key = ui.scope_id().with("menu width");
    let w = ui
        .ctx()
        .data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<f32>(key), 0.0));
    let w = if w > 0.0 { w } else { MENU_MIN_W };
    ui.set_width(w.clamp(MENU_MIN_W, MENU_MAX_W));
}

/// As [`menu_begin`], for a short menu: as wide as its widest row, however narrow.
pub fn menu_begin_fit(ui: &mut Ui) {
    let key = ui.scope_id().with("menu width");
    let w = ui
        .ctx()
        .data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<f32>(key), 0.0));
    if w > 0.0 {
        ui.set_width(w.min(MENU_MAX_W));
    }
}

/// Shows a menu of [`menu_row`]s as wide as its widest row, in the popup frame.
///
/// Every menu that doesn't set its own width goes through here: without a width, egui
/// lays a menu out at its default area width, far wider than its rows
/// (`scripts/gates.sh` checks).
pub fn fit_menu<R>(
    popup: egui::Popup<'_>,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    popup.frame(popup_frame()).show(|ui| {
        menu_begin_fit(ui);
        add(ui)
    })
}

/// The title of a menu's own window: the app's.
pub const MENU_TITLE: &str = "Seraphim";

/// A right-click menu on `resp`, as wide as its rows; with `own_window`, in a small
/// window of its own at the pointer. Returns whether it's open.
///
/// egui draws a menu inside the window it belongs to, so in the small widget one is cut
/// off at the widget's edges; a window of its own isn't. It closes when a row closes it
/// (`ui.close()`), with Esc, or when another window is clicked. Where the system gives
/// egui no windows of its own, it's an ordinary menu.
pub fn context_menu(resp: &Response, own_window: bool, add: impl FnOnce(&mut Ui)) -> bool {
    let ctx = resp.ctx.clone();
    if !own_window || ctx.embed_viewports() {
        return resp
            .context_menu(|ui| {
                menu_begin(ui);
                add(ui);
            })
            .is_some();
    }
    let key = resp.id.with("menu window");
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        // In points on the desktop: the window's own corner plus the pointer in it.
        let corner = ctx
            .input(|i| i.viewport().inner_rect.map(|r| r.min))
            .unwrap_or(egui::Pos2::ZERO);
        let open = MenuWindow {
            at: corner + p.to_vec2(),
            size: vec2(MENU_MIN_W, MENU_WINDOW_FIRST_H),
            focused: false,
        };
        ctx.data_mut(|d| d.insert_temp(key, open));
    }
    let Some(mut open) = ctx.data(|d| d.get_temp::<MenuWindow>(key)) else {
        return false;
    };
    let builder = egui::ViewportBuilder::default()
        .with_title(MENU_TITLE)
        .with_decorations(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_window_level(egui::WindowLevel::AlwaysOnTop)
        .with_position(open.at)
        .with_inner_size(open.size);
    let mut close = false;
    // egui may call the window's contents more than once a frame: drawn the first time.
    let mut add = Some(add);
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(key), builder, |ui, _| {
        let content = ui.max_rect();
        let size = ui
            .scope_builder(egui::UiBuilder::new().closable().max_rect(content), |ui| {
                let shown = popup_frame().show(ui, |ui| {
                    menu_begin_fit(ui);
                    if let Some(add) = add.take() {
                        add(ui);
                    }
                });
                close |= ui.should_close();
                shown.response.rect.size()
            })
            .inner;
        // Sized to the menu: taken up next frame.
        if (size - open.size).length() > 0.5 {
            open.size = size;
            ui.ctx().request_repaint();
        }
        let (focused, esc, asked) = ui.input(|i| {
            (
                i.viewport().focused,
                i.key_pressed(egui::Key::Escape),
                i.viewport().close_requested(),
            )
        });
        match focused {
            Some(true) => open.focused = true,
            // Another window clicked once it had the focus.
            Some(false) if open.focused => close = true,
            _ => {}
        }
        close |= esc || asked;
    });
    ctx.data_mut(|d| {
        if close {
            d.remove::<MenuWindow>(key);
        } else {
            d.insert_temp(key, open);
        }
    });
    !close
}

/// A right-click menu shown in a window of its own ([`context_menu`]).
#[derive(Debug, Clone, Copy)]
struct MenuWindow {
    /// Its top-left corner on the desktop, points.
    at: egui::Pos2,
    /// Its size, as the menu measured last frame.
    size: Vec2,
    /// It has had the focus: losing it now means another window was clicked.
    focused: bool,
}

/// A menu window's height before its menu has been measured, points: about two rows.
const MENU_WINDOW_FIRST_H: f32 = 80.0;

/// A row asks for `need` wide; the menu takes the widest next time ([`menu_begin`]).
fn menu_need(ui: &Ui, need: f32) {
    let key = ui.scope_id().with("menu width");
    ui.ctx().data_mut(|d| {
        let w = d.get_temp_mut_or_default::<f32>(key);
        *w = w.max(need);
    });
}

/// A thin line between groups in a menu.
pub fn menu_separator(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::LINE));
}

/// A menu row with an icon in the check column, the label, and a grey hint at the right
/// (a key such as "Alt+F4"). Greyed out and not clickable when `enabled` is false.
pub fn menu_row(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    hint: Option<&str>,
    enabled: bool,
) -> egui::Response {
    menu_row_tinted(ui, icon, label, hint, enabled, None)
}

/// A menu row whose icon and label take `tint` (a toggle that's on), else the usual
/// greys.
pub fn menu_row_tinted(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    hint: Option<&str>,
    enabled: bool,
    tint: Option<Color32>,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let text_w = |text: &str, font: egui::FontId| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(text.to_owned(), font, theme::TEXT)
                .size()
                .x
        })
    };
    let hint_w = hint.map_or(0.0, |h| MENU_HINT_GAP + text_w(h, theme::small()));
    menu_need(
        ui,
        MENU_LABEL_X + text_w(label, theme::body()) + hint_w + MENU_END_PAD + MENU_SLACK,
    );
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), sense);
    let a = if enabled { 1.0 } else { theme::DISABLED_ALPHA };
    if enabled && resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), theme::LINE);
    }
    if let Some(icon) = icon {
        let r = Rect::from_center_size(
            pos2(rect.left() + 19.0, rect.center().y),
            Vec2::splat(theme::ICON_SMALL),
        );
        icon.paint(ui, r, tint.unwrap_or(theme::TEXT2).gamma_multiply(a));
    }
    let text = tint.unwrap_or(theme::TEXT);
    // Shortened with … when the menu is at its widest and the label still doesn't fit.
    let room = (rect.width() - MENU_LABEL_X - hint_w - MENU_END_PAD).max(0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        theme::body(),
        text.gamma_multiply(a),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let at = cap_centred(ui, &galley, rect.left() + MENU_LABEL_X, rect.center().y);
    ui.painter().galley(at, galley, text.gamma_multiply(a));
    if let Some(h) = hint {
        ui.painter().text(
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            h,
            theme::small(),
            theme::TEXT3.gamma_multiply(a),
        );
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A menu row with a check box in front: the box picks this row (`checked`), the rest of
/// the row runs it. Returns (box clicked, row clicked).
pub fn menu_check_row(
    ui: &mut Ui,
    checked: bool,
    label: &str,
    check_tip: &str,
    enabled: bool,
) -> (bool, bool) {
    let row = menu_row(ui, None, label, None, enabled);
    let rect = row.rect;
    let check =
        Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(16.0));
    let check_resp = ui
        .interact(
            check.expand(4.0),
            row.id.with("check"),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_text(check_tip);
    let a = if enabled { 1.0 } else { theme::DISABLED_ALPHA };
    // Carbon's radio buttons (one choice of several): accent when chosen.
    let (icon, color) = if checked {
        (Icon::RadioButtonChecked, theme::accent())
    } else {
        (Icon::RadioButton, theme::TEXT3)
    };
    icon.paint(ui, check, color.gamma_multiply(a));
    let boxed = check_resp.clicked();
    (boxed, row.clicked() && !boxed && !check_resp.hovered())
}

pub fn popup_frame() -> Frame {
    Frame::new()
        .fill(theme::POPUP)
        .stroke(Stroke::new(1.0, theme::LINE2))
        .corner_radius(CornerRadius::same(theme::MENU_RADIUS))
        .inner_margin(Margin::same(6))
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(140),
        })
}

/// The Copy menu under a copy button: "Copy as Text" / "Copy as Markdown".
/// Returns `Some(markdown)` when one was picked.
pub fn copy_format_menu(button: &Response, text_label: &str, markdown_label: &str) -> Option<bool> {
    let mut picked = None;
    egui::Popup::menu(button)
        .frame(popup_frame())
        .gap(4.0)
        .show(|ui| {
            let w = choice_menu_width(ui, [text_label, markdown_label], 0.0);
            ui.set_min_width(w);
            ui.set_max_width(w);
            if menu_item(ui, text_label, false).clicked() {
                picked = Some(false);
                ui.close();
            }
            if menu_item(ui, markdown_label, false).clicked() {
                picked = Some(true);
                ui.close();
            }
        });
    picked
}

/// Text with a halo: drawn first in `halo` out to [`HALO_PX`] all round, fading as it
/// goes out (a soft edge, not a stepped one), then in `color`, so it stays readable over
/// whatever is behind it (a preview). `None`: plain text (nothing behind it to fight).
pub fn halo_galley(
    painter: &egui::Painter,
    pos: egui::Pos2,
    galley: Arc<Galley>,
    color: Color32,
    halo: Option<Color32>,
) {
    if let Some(halo) = halo {
        // Rings a pixel apart, 12 directions each, the inner ones solid and the outer
        // ones fainter: copies of the text, overlapping, so no gap shows between them.
        let px = 1.0 / painter.ctx().pixels_per_point().max(1.0);
        for ring in (1..=HALO_PX).rev() {
            let d = ring as f32 * px.max(0.5);
            let fade = 1.0 - (ring - 1) as f32 / HALO_PX as f32;
            let c = halo.gamma_multiply(fade);
            for k in 0..HALO_DIRECTIONS {
                let a = std::f32::consts::TAU * k as f32 / HALO_DIRECTIONS as f32;
                painter.galley_with_override_text_color(
                    pos + vec2(a.cos(), a.sin()) * d,
                    Arc::clone(&galley),
                    c,
                );
            }
        }
    }
    painter.galley(pos, galley, color);
}

/// How far the halo around text over a preview reaches, physical pixels: enough that
/// nothing behind shows through between the letters.
const HALO_PX: u32 = 3;
/// Copies of the text in each ring of the halo: enough for a round edge.
const HALO_DIRECTIONS: u32 = 12;

/// One line of text cut off with "…" to fit `max_width`.
pub fn truncated(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping {
        max_width: max_width.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

/// How long after a click a toggle's knob may slide (longer than egui's animation).
const TOGGLE_SLIDE_S: f64 = 0.5;

/// An on/off switch (`.tog`), 34 × 18.
pub fn toggle(ui: &mut Ui, on: bool, enabled: bool) -> Response {
    toggle_worded(ui, on, enabled, None)
}

/// [`toggle`], saying `on_word` instead of "On" when on ("On (Scheduled)").
pub fn toggle_worded(ui: &mut Ui, on: bool, enabled: bool, custom_on: Option<&str>) -> Response {
    let (on_word, off_word) = toggle_words(ui.ctx());
    toggle_saying(
        ui,
        on,
        enabled,
        custom_on.unwrap_or(&on_word),
        &off_word,
        None,
    )
}

/// [`toggle`], with words of its own for on and off.
pub fn toggle_saying(
    ui: &mut Ui,
    on: bool,
    enabled: bool,
    on_word: &str,
    off_word: &str,
    baseline_at: Option<f32>,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    // Its state in words left of the switch, as Windows Settings has it ("On", "Off");
    // as wide as the longer word, so the switch doesn't move. A click there toggles too.
    let a = if enabled { 1.0 } else { theme::DISABLED_ALPHA };
    let word = |w: &str| {
        ui.painter()
            .layout_no_wrap(w.to_owned(), theme::body(), theme::TEXT2.gamma_multiply(a))
    };
    let (g_on, g_off) = (word(on_word), word(off_word));
    let words_w = g_on.size().x.max(g_off.size().x);
    const WORD_GAP: f32 = 8.0;
    let (whole, resp) = ui.allocate_exact_size(vec2(words_w + WORD_GAP + 34.0, 18.0), sense);
    let rect = Rect::from_min_size(pos2(whole.right() - 34.0, whole.top()), vec2(34.0, 18.0));
    let g = if on { g_on } else { g_off };
    // On a title's line when there's one beside it, else centred on the switch.
    let top = baseline_at.map_or_else(
        || whole.center().y - g.size().y / 2.0,
        |line| line - baseline(&g),
    );
    ui.painter().galley(
        pos2(rect.left() - WORD_GAP - g.size().x, top),
        g,
        theme::TEXT2,
    );
    // The knob slides only just after a click. Its id is the widget's place in the
    // page's order, which shifts when something above opens (a folded part), and a
    // toggle would otherwise slide from another one's state.
    let clicked_at = resp.id.with("toggle_clicked_at");
    let now = ui.input(|i| i.time);
    if resp.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(clicked_at, now));
    }
    let recent = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(clicked_at))
        .is_some_and(|at| now - at < TOGGLE_SLIDE_S);
    let t = if recent {
        ui.ctx().animate_bool(resp.id, on)
    } else {
        ui.ctx().animate_bool_with_time(resp.id, on, 0.0)
    };
    let track = if on {
        theme::accent()
    } else {
        Color32::from_rgb(0x45, 0x45, 0x45)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), track.gamma_multiply(a));
    let knob = Color32::from_rgb(0xbb, 0xbb, 0xbb).lerp_to_gamma(Color32::WHITE, t);
    let x = egui::lerp(rect.left() + 9.0..=rect.right() - 9.0, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 7.0, knob.gamma_multiply(a));
    focus_ring(ui, &resp, rect);
    let enabled_ = enabled;
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled_, on, ""));
    resp
}

/// A dialog's buttons, right-aligned in Windows' order: the main action first, then the
/// others, Cancel or Close last (`[Save] [Don't Save] [Cancel]`). Returns their
/// responses in the order given.
pub fn dialog_buttons(ui: &mut Ui, buttons: Vec<Btn<'_>>) -> Vec<Response> {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        // Right to left: the last one first.
        let mut shown: Vec<Response> = buttons.into_iter().rev().map(|b| b.show(ui)).collect();
        shown.reverse();
        shown
    })
    .inner
}

/// Whether the keyboard moves the focus now (Tab was pressed since the last click): only
/// then is the focused control ringed, as in Windows.
fn keyboard_nav_id() -> egui::Id {
    egui::Id::unique("keyboard navigation")
}

/// Notes Tab (keyboard navigation starts) and clicks (it ends), once a frame.
pub fn track_keyboard_nav(ctx: &egui::Context) {
    let (tab, click) = ctx.input(|i| (i.key_pressed(egui::Key::Tab), i.pointer.any_pressed()));
    if tab || click {
        ctx.data_mut(|d| d.insert_temp(keyboard_nav_id(), tab && !click));
    }
}

/// How long a button that asks first waits for its second click.
const SURE_SECS: f64 = 3.0;

/// Whether the button of `key` was clicked once ([`ask_first`]) and waits for its second.
pub fn asks(ui: &Ui, key: egui::Id) -> bool {
    let now = ui.input(|i| i.time);
    ui.data(|d| d.get_temp::<f64>(key))
        .is_some_and(|at| now - at < SURE_SECS)
}

/// What a click on the button of `key` comes to: true for the second one, in time. The
/// first only has it ask, and a double-click counts as one.
pub fn ask_first(ui: &Ui, key: egui::Id, click: &Response) -> bool {
    if !click.clicked() {
        return false;
    }
    if !asks(ui, key) {
        let now = ui.input(|i| i.time);
        ui.data_mut(|d| d.insert_temp(key, now));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(SURE_SECS));
        return false;
    }
    if click.double_clicked() {
        return false;
    }
    ui.data_mut(|d| d.remove::<f64>(key));
    true
}

/// An icon as large as a button, with nothing around it: in the accent while `on`.
pub fn large_icon(ui: &mut Ui, icon: Icon, on: bool, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::BUTTON_H), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, tip));
    let color = if on {
        theme::accent()
    } else if response.hovered() {
        theme::TEXT
    } else {
        theme::TEXT3
    };
    icon.paint(ui, rect, color);
    focus_ring(ui, &response, rect);
    response
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The accent ring, 2 px outside a control that has the keyboard focus.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect) {
    let nav: bool = ui
        .ctx()
        .data(|d| d.get_temp(keyboard_nav_id()))
        .unwrap_or(false);
    if nav && response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(theme::BUTTON_RADIUS + 2),
            Stroke::new(2.0, theme::accent()),
            StrokeKind::Outside,
        );
    }
}

/// Where [`toggle`] finds its words ("On", "Off"), set once by [`set_toggle_words`].
fn toggle_words_id() -> egui::Id {
    egui::Id::unique("toggle words")
}

/// Gives [`toggle`] its words, in the UI's language.
pub fn set_toggle_words(ctx: &egui::Context, on: String, off: String) {
    ctx.data_mut(|d| d.insert_temp(toggle_words_id(), (on, off)));
}

fn toggle_words(ctx: &egui::Context) -> (String, String) {
    ctx.data(|d| d.get_temp(toggle_words_id()))
        .unwrap_or_else(|| ("On".to_owned(), "Off".to_owned()))
}

/// A dropdown (`.dd`): shows `current`'s label, opens a menu of `options`, returns the
/// newly picked value.
pub fn dropdown<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: T,
    options: &[(T, String)],
    width: f32,
) -> Option<T> {
    dropdown_strong(ui, current, options, width, false)
}

/// [`dropdown`], with the current value in semibold when `strong` (a native mode).
pub fn dropdown_strong<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: T,
    options: &[(T, String)],
    width: f32,
    strong: bool,
) -> Option<T> {
    dropdown_with(ui, current, options, width, strong).0
}

/// [`dropdown`], also saying whether it was clicked open this frame (to refresh what its
/// options say).
pub fn dropdown_opened<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: T,
    options: &[(T, String)],
    width: f32,
) -> (Option<T>, bool) {
    dropdown_with(ui, current, options, width, false)
}

fn dropdown_with<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: T,
    options: &[(T, String)],
    width: f32,
    strong: bool,
) -> (Option<T>, bool) {
    let label = options
        .iter()
        .find(|(v, _)| *v == current)
        .map_or("", |(_, l)| l.as_str());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() {
        theme::HOVER
    } else {
        theme::BG3
    };
    p.rect_filled(rect, CornerRadius::same(5), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, theme::LINE),
        StrokeKind::Inside,
    );
    let font = if strong {
        FontId::new(theme::body().size, theme::semibold())
    } else {
        theme::body()
    };
    let g = truncated(ui, label, font, theme::TEXT, width - 36.0);
    let at = cap_centred(ui, &g, rect.left() + VALUE_INSET, rect.center().y);
    p.galley(at, g, theme::TEXT);
    let chev = Rect::from_center_size(
        pos2(rect.right() - 13.0, rect.center().y),
        Vec2::splat(theme::ICON_SMALL),
    );
    Icon::ChevronDown.paint(ui, chev, theme::TEXT3);

    let was_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let mut picked = None;
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .gap(4.0)
        .show(|ui| {
            let w = choice_menu_width(ui, options.iter().map(|(_, l)| l.as_str()), width);
            ui.set_min_width(w);
            ui.set_max_width(w);
            picked = choice_rows(ui, options, current);
        });
    (
        picked.filter(|v| *v != current),
        resp.clicked() && !was_open,
    )
}

/// An editable table cell (mockup `.ed`): the value as text, accent when staged, with a
/// chevron on hover; a click opens a menu of `options`. Returns the newly picked value.
///
/// `width`: the whole column's width, so the chevrons line up down the column (at least
/// the label's); `strong` sets the label in semibold (a native mode).
pub fn cell_dropdown<T: PartialEq + Copy>(
    ui: &mut Ui,
    label: &str,
    current: T,
    options: &[(T, String)],
    changed: bool,
    width: f32,
    strong: bool,
) -> Option<T> {
    let font = if strong {
        FontId::new(12.5, theme::semibold())
    } else {
        FontId::proportional(12.5)
    };
    let color = if changed {
        theme::accent()
    } else {
        theme::TEXT
    };
    let g = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = vec2((g.size().x + 30.0).max(width), 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    if resp.hovered() || open {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), theme::HOVER);
    }
    let at = cap_centred(ui, &g, rect.left() + 7.0, rect.center().y);
    ui.painter().galley(at, g, color);
    let chev = Rect::from_center_size(
        pos2(rect.right() - 11.0, rect.center().y),
        Vec2::splat(12.0),
    );
    Icon::ChevronDown.paint(
        ui,
        chev,
        if resp.hovered() || open {
            theme::TEXT2
        } else {
            theme::TEXT3
        },
    );
    let mut picked = None;
    egui::Popup::menu(&resp)
        .frame(popup_frame())
        .gap(4.0)
        .show(|ui| {
            let w = choice_menu_width(ui, options.iter().map(|(_, l)| l.as_str()), rect.width());
            ui.set_min_width(w);
            ui.set_max_width(w);
            picked = choice_rows(ui, options, current);
        });
    picked.filter(|v| *v != current)
}

/// `resp`'s right-click menu: every screen but `gdi`'s to black, or back. As wide as its
/// rows need. `held_open`: shown without the click, at the button (the screenshot walk).
pub fn blackout_others_menu(
    resp: &Response,
    app: &crate::app::SeraphimApp,
    gdi: &str,
    held_open: bool,
    out: &mut Vec<crate::app::Command>,
) {
    let mut popup = egui::Popup::context_menu(resp);
    if held_open {
        popup = popup.open(true).at_position(resp.rect.center());
    }
    popup.frame(popup_frame()).show(|ui| {
        let (on_label, off_label) = (
            app.i18n.t("blackout-others"),
            app.i18n.t("blackout-others-off"),
        );
        let w = choice_menu_width(ui, [on_label.as_str(), off_label.as_str()], MENU_MIN_W);
        ui.set_min_width(w);
        ui.set_max_width(w);
        let others = app.others_than(gdi);
        let any_out = others.iter().any(|g| app.is_blacked_out(g));
        let all_out = !others.is_empty() && others.iter().all(|g| app.is_blacked_out(g));
        if menu_row(
            ui,
            Some(Icon::ViewOff),
            &on_label,
            None,
            !all_out && !app.task_manager,
        )
        .clicked()
        {
            out.push(crate::app::Command::BlackoutOthers(gdi.to_owned(), true));
            ui.close();
        }
        if menu_row(ui, Some(Icon::View), &off_label, None, any_out).clicked() {
            out.push(crate::app::Command::BlackoutOthers(gdi.to_owned(), false));
            ui.close();
        }
    });
}

/// The blackout eye (Carbon `view` / `view--off`): accent while the monitor is blacked
/// out. Shows "paused" while Task Manager hides blackouts.
pub fn blackout_eye(
    ui: &mut Ui,
    app: &crate::app::SeraphimApp,
    gdi: &str,
    rect: Rect,
    id: egui::Id,
    out: &mut Vec<crate::app::Command>,
) {
    let on = app.is_blacked_out(gdi);
    let paused = app.task_manager;
    // Senses drags too: egui hands a press held past its click time to a drag, and the
    // tile under the eye drags, which would end the long press before it's done.
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    // No background on hover: the eye itself lights; blacked out, in the Live red.
    let (icon, color) = if on {
        (Icon::ViewOff, theme::live())
    } else if resp.hovered() {
        (Icon::View, theme::TEXT)
    } else {
        (Icon::View, theme::TEXT3)
    };
    let s = EYE_ICON.min(rect.width());
    icon.paint(
        ui,
        Rect::from_center_size(rect.center(), Vec2::splat(s)),
        color,
    );
    let tip = match (on, paused) {
        (_, true) => app.i18n.t("blackout-paused-tip"),
        // Its shortcut (Ctrl+Shift+B) does the same over the tile.
        (true, false) => crate::dialogs::settings::tip_with_keys(
            app,
            &app.i18n.t("blackout-off-tip"),
            seraphim_core::keymap::Action::BlackoutTile,
        ),
        (false, false) => crate::dialogs::settings::tip_with_keys(
            app,
            &app.i18n.t("blackout-on-tip"),
            seraphim_core::keymap::Action::BlackoutTile,
        ),
    };
    let resp = resp.on_hover_text(tip);
    blackout_others_menu(&resp, app, gdi, false, out);
    if paused && !on {
        return;
    }
    // A click fades; a double-click switches at once.
    match single_or_double(ui, &resp) {
        Some(Clicks::Double) => {
            out.push(crate::app::Command::ToggleBlackout(gdi.to_owned()));
        }
        Some(Clicks::Single) => {
            out.push(crate::app::Command::FadeBlackout(gdi.to_owned()));
        }
        None => {}
    }
}

/// The blackout eye's icon: larger than the other small icons, as it's the one to find.
const EYE_ICON: f32 = 20.0;

pub use seraphim_core::clicks::Clicks;

/// One screen in a [`mini_layout`]: where it is on the desktop, whether it's outlined in
/// the accent, and whether it's missing (not connected: dashed, no fill).
#[derive(Debug, Clone, Copy)]
pub struct MiniScreen {
    pub rect: seraphim_core::model::IRect,
    pub lit: bool,
    pub missing: bool,
}

/// A missing screen's dashes in the small layout, points: short enough that a laptop
/// panel's few points of edge still show a break.
const MINI_DASH: f32 = 3.0;
const MINI_GAP: f32 = 2.0;

/// Screens laid out as on the desktop, scaled to fit `rect` and centred in it (Manage
/// Setups' list, the Tabular view's corner). Returns where each was drawn, in order.
pub fn mini_layout(ui: &Ui, screens: &[MiniScreen], rect: Rect) -> Vec<Rect> {
    let Some(all) = screens
        .iter()
        .map(|s| {
            Rect::from_min_size(
                pos2(s.rect.x as f32, s.rect.y as f32),
                vec2(s.rect.w as f32, s.rect.h as f32),
            )
        })
        .reduce(Rect::union)
    else {
        return Vec::new();
    };
    let s = (rect.width() / all.width().max(1.0)).min(rect.height() / all.height().max(1.0));
    let off = rect.center() - all.size() * s / 2.0;
    let radius = CornerRadius::same(2);
    screens
        .iter()
        .map(|d| {
            let r = Rect::from_min_size(
                off + (pos2(d.rect.x as f32, d.rect.y as f32) - all.min) * s,
                vec2(d.rect.w as f32, d.rect.h as f32) * s,
            )
            .shrink(0.5);
            let stroke = Stroke::new(
                1.0,
                if d.lit {
                    theme::accent()
                } else {
                    Color32::from_rgb(0x66, 0x66, 0x66)
                },
            );
            if d.missing {
                dashed_outline(ui.painter(), r, stroke, MINI_DASH, MINI_GAP);
            } else {
                ui.painter()
                    .rect_filled(r, radius, Color32::from_rgb(0x33, 0x33, 0x33));
                ui.painter()
                    .rect_stroke(r, radius, stroke, StrokeKind::Inside);
            }
            r
        })
        .collect()
}

/// `resp`'s click or double-click, never both: a single click is reported once the
/// double-click time has passed without a second, so a double-click doesn't also run the
/// single click's action first ([`seraphim_core::clicks::ClickTimer`]).
pub fn single_or_double(ui: &Ui, resp: &Response) -> Option<Clicks> {
    use seraphim_core::clicks::ClickTimer;
    let id = resp.id.with("pending_click");
    let now = ui.input(|i| i.time);
    let wait = ui.ctx().options(|o| o.input_options.max_double_click_delay);
    let mut timer: ClickTimer = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    let step = timer.step(now, resp.clicked(), resp.double_clicked(), wait);
    ui.ctx().data_mut(|d| {
        if timer.is_idle() {
            d.remove::<ClickTimer>(id);
        } else {
            d.insert_temp(id, timer);
        }
    });
    if let Some(due) = step.due_in {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(due.max(0.0)));
    }
    step.clicks
}

/// What a click on a monitor's mark asks for ([`mark_clicks`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkClick {
    /// Mark it as a screen the audience sees, or not.
    Audience,
    /// Make it the primary display.
    Primary,
}

/// A monitor mark's clicks: a click marks it as an audience screen (or not); a
/// double-click or a hold makes it the primary.
pub fn mark_clicks(ui: &Ui, resp: &Response, rect: Rect) -> Option<MarkClick> {
    let held_id = resp.id.with("mark_held");
    if long_press(ui, resp, rect) {
        ui.ctx().data_mut(|d| d.insert_temp(held_id, true));
        return Some(MarkClick::Primary);
    }
    // The release that ends a hold isn't also a click.
    if ui.input(|i| i.pointer.any_released())
        && ui
            .ctx()
            .data_mut(|d| d.remove_temp::<bool>(held_id))
            .is_some()
    {
        return None;
    }
    match single_or_double(ui, resp)? {
        Clicks::Single => Some(MarkClick::Audience),
        Clicks::Double => Some(MarkClick::Primary),
    }
}

/// The hint under a monitor mark's tooltip: a click marks it as an audience screen; a
/// double-click or a hold makes it the primary ([`mark_clicks`]).
pub fn audience_hold_tip(primary: bool, audience: bool) -> &'static str {
    match (primary, audience) {
        (true, true) => "audience-hold-primary-off-tip",
        (true, false) => "audience-hold-primary-tip",
        (false, true) => "audience-hold-off-tip",
        (false, false) => "audience-hold-tip",
    }
}

/// How long a press must last to count as a long press (a fade, not a click).
pub const LONG_PRESS: std::time::Duration = std::time::Duration::from_millis(600);

/// True once, when `resp` has been held down for [`LONG_PRESS`]; meanwhile a ring fills
/// around `rect` to show it's coming.
pub fn long_press(ui: &Ui, resp: &Response, rect: Rect) -> bool {
    let id = resp.id.with("long_press");
    let now = ui.input(|i| i.time);
    // Pressed on `rect` and still held over it, whichever widget egui gave the press to:
    // a press held past the click time goes to a drag widget underneath (a tile), which
    // would otherwise end the long press early.
    let down = resp.enabled()
        && ui.input(|i| {
            i.pointer.primary_down()
                && i.pointer.press_origin().is_some_and(|p| rect.contains(p))
                && i.pointer.hover_pos().is_some_and(|p| rect.contains(p))
        })
        && ui.ctx().layer_id_at(rect.center()) == Some(resp.layer_id);
    let mut timer: seraphim_core::clicks::HoldTimer =
        ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    let step = timer.step(now, down, LONG_PRESS.as_secs_f64());
    ui.ctx().data_mut(|d| {
        if timer.is_idle() {
            d.remove::<seraphim_core::clicks::HoldTimer>(id);
        } else {
            d.insert_temp(id, timer);
        }
    });
    if let Some(t) = step.progress {
        if t > 0.15 {
            // A ring drawn round as the press goes on.
            let c = rect.center();
            let r = rect.width().min(rect.height()) / 2.0 - 1.0;
            let steps = 32;
            let points: Vec<egui::Pos2> = (0..=((steps as f32 * t) as usize))
                .map(|k| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + k as f32 / steps as f32 * std::f32::consts::TAU;
                    egui::pos2(c.x + r * a.cos(), c.y + r * a.sin())
                })
                .collect();
            ui.painter()
                .add(egui::Shape::line(points, Stroke::new(2.0, theme::accent())));
        }
        ui.ctx().request_repaint();
    }
    step.fire
}

/// Uppercase section label (`h3`): 10.5 px semibold, letter-spaced, grey.
pub fn caps_heading(ui: &mut Ui, text: &str) -> Rect {
    let g = caps_galley(ui, text);
    ui.add_space(6.0);
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 6.0), Sense::hover());
    let at = pos2(rect.left(), rect.top());
    let drawn = Rect::from_min_size(at, g.size());
    ui.painter().galley(at, g, theme::TEXT3);
    drawn
}

/// The radius of the dot that says there's something to see: one size everywhere.
pub const NOTICE: f32 = 3.0;

/// That dot, in the colour of what it says.
pub fn notice(ui: &Ui, at: egui::Pos2, color: Color32) {
    ui.painter().circle_filled(at, NOTICE, color);
}

/// The dot on the top right corner of a bare icon button's icon, cut out of it.
pub fn notice_on(ui: &Ui, button: &Response, color: Color32) {
    const CUT: f32 = 1.5;
    let icon = Rect::from_center_size(button.rect.center(), Vec2::splat(theme::ICON));
    let at = icon.right_top() + vec2(-1.5, 1.5);
    // The button's own ground, as its fill is when hovered.
    let ground = if button.hovered() {
        theme::BG3
    } else {
        theme::BG2
    };
    ui.painter().circle_filled(at, NOTICE + CUT, ground);
    notice(ui, at, color);
}

/// A yellow warning sign just right of a title drawn at `title`; what's wrong shows when
/// hovered. Its response is to `sense`, for one that leads somewhere.
pub fn warning_mark(ui: &mut Ui, title: Rect, tip: &str, sense: Sense) -> Response {
    const GAP: f32 = 6.0;
    let r = Rect::from_center_size(
        pos2(
            title.right() + GAP + theme::ICON_SMALL / 2.0,
            title.center().y,
        ),
        vec2(theme::ICON_SMALL, theme::ICON_SMALL),
    );
    Icon::WarningAlt.paint(ui, r, theme::WARNING);
    ui.interact(r.expand(3.0), ui.scope_id().with(("warning", tip)), sense)
        .on_hover_text(tip)
}

/// `text` in the headings' capitals, spaced a little apart, laid out as [`caps_heading`]
/// draws it.
pub fn caps_galley(ui: &Ui, text: &str) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    let font = theme::label_caps();
    job.append(
        &text.to_uppercase(),
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: theme::TEXT3,
            extra_letter_spacing: font.size * 0.07,
            ..Default::default()
        },
    );
    ui.painter().layout_job(job)
}

/// Whether something set on a screen shows there (Live) or waits held on Stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveMark {
    /// Nothing set.
    None,
    /// On the screen: marked red, as Live and the audience are.
    Live,
    /// Held on Stage, not on the screen: marked with a dashed accent outline.
    Waiting,
}

/// Outlines `r` in dashes of about `dash` points, `gap` apart, that meet at its corners.
pub fn dashed_outline(p: &egui::Painter, r: Rect, stroke: Stroke, dash: f32, gap: f32) {
    for edge in [
        [r.left_top(), r.right_top()],
        [r.right_top(), r.right_bottom()],
        [r.left_bottom(), r.right_bottom()],
        [r.left_top(), r.left_bottom()],
    ] {
        dashed_edge(p, edge, stroke, dash, gap);
    }
}

/// One edge of such an outline: a whole dash at both of its ends, and what's between
/// stretched to fit.
pub fn dashed_edge(
    p: &egui::Painter,
    [a, b]: [egui::Pos2; 2],
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let Some((n, dash, step)) = seraphim_core::layout::dashes((b - a).length(), dash, gap) else {
        return;
    };
    let along = (b - a).normalized();
    for i in 0..n {
        let from = a + along * (i as f32 * step);
        // Lines are drawn on whole pixels, their last one left out: the corner's, here.
        let cap = if i + 1 == n { stroke.width / 2.0 } else { 0.0 };
        p.line_segment([from, from + along * (dash + cap)], stroke);
    }
}

/// Outlines `r` for what's chosen in a section: solid red while Live, dashed accent
/// while waiting on Stage, plain accent otherwise.
///
/// `radius` rounds the solid outlines, to follow a rounded button.
pub fn chosen_outline(ui: &Ui, r: Rect, mark: LiveMark, kind: StrokeKind, radius: u8) {
    let p = ui.painter();
    match mark {
        LiveMark::Live => {
            p.rect_stroke(
                r,
                CornerRadius::same(radius),
                Stroke::new(2.0, theme::live()),
                kind,
            );
        }
        LiveMark::Waiting => {
            // The dashes are the border itself: a dim line under them hides whatever
            // border was drawn before, so none shows between the dashes.
            p.rect_stroke(
                r,
                CornerRadius::same(radius),
                Stroke::new(2.0, theme::preview().gamma_multiply(WAITING_GAP_ALPHA)),
                kind,
            );
            let r = if kind == StrokeKind::Outside {
                r.expand(1.0)
            } else {
                r.shrink(1.0)
            };
            p.extend(egui::Shape::dashed_line(
                &rounded_path(r, f32::from(radius)),
                Stroke::new(2.0, theme::preview()),
                5.0,
                3.0,
            ));
        }
        LiveMark::None => {
            p.rect_stroke(
                r,
                CornerRadius::same(radius),
                Stroke::new(2.0, theme::accent()),
                kind,
            );
        }
    }
}

/// How strongly the dim line between a waiting border's dashes shows.
const WAITING_GAP_ALPHA: f32 = 0.3;

/// The points around `r` (closed), its corners rounded by `radius`.
fn rounded_path(r: Rect, radius: f32) -> Vec<egui::Pos2> {
    /// Points on each rounded corner.
    const STEPS: usize = 4;
    let radius = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    if radius <= 0.0 {
        return vec![
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
            r.left_top(),
        ];
    }
    // Each corner's center, and the angle its arc starts at (clockwise from the top left).
    let corners = [
        (
            pos2(r.left() + radius, r.top() + radius),
            std::f32::consts::PI,
        ),
        (
            pos2(r.right() - radius, r.top() + radius),
            1.5 * std::f32::consts::PI,
        ),
        (pos2(r.right() - radius, r.bottom() - radius), 0.0),
        (
            pos2(r.left() + radius, r.bottom() - radius),
            0.5 * std::f32::consts::PI,
        ),
    ];
    let mut pts = Vec::with_capacity(4 * (STEPS + 1) + 1);
    for (c, start) in corners {
        for i in 0..=STEPS {
            let a = start + std::f32::consts::FRAC_PI_2 * i as f32 / STEPS as f32;
            pts.push(pos2(c.x + radius * a.cos(), c.y + radius * a.sin()));
        }
    }
    pts.push(pts[0]);
    pts
}

/// A key/value row (`.row`): grey key on the left, value on the right, cut off with "…"
/// (full text on hover).
pub fn kv_row(ui: &mut Ui, key: &str, value: &str) -> Response {
    kv_row_at(ui, key, value, false, false, None)
}

/// Width of the value column in key–value rows and the inspector's dropdowns: values start
/// at the same x as the dropdowns' text.
pub const VALUE_W: f32 = 170.0;
/// Where text starts inside a dropdown (and so a plain value), from its left edge.
pub const VALUE_INSET: f32 = 9.0;

/// [`kv_row`] in the dropdowns' value column (left-aligned where their text starts), with
/// the value in semibold when `strong` (a native mode). For rows among dropdowns.
pub fn kv_row_strong(ui: &mut Ui, key: &str, value: &str, strong: bool) -> Response {
    kv_row_at(ui, key, value, strong, false, Some(VALUE_W))
}

/// [`kv_row_strong`] with the key in italics: the panel's native mode among the dropdowns.
pub fn kv_row_native(ui: &mut Ui, key: &str, value: &str) -> Response {
    kv_row_at(ui, key, value, true, true, Some(VALUE_W))
}

/// A key–value row: the value right-aligned in all the room after the key, or left-aligned
/// in a column `column` wide at the right.
fn kv_row_at(
    ui: &mut Ui,
    key: &str,
    value: &str,
    strong: bool,
    italic_key: bool,
    column: Option<f32>,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let mut job =
        egui::text::LayoutJob::simple_singleline(key.to_owned(), theme::body(), theme::TEXT2);
    if let Some(sec) = job.sections.first_mut() {
        sec.format.italics = italic_key;
    }
    let kg = ui.painter().layout_job(job);
    let key_w = kg.size().x;
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - kg.size().y / 2.0),
        kg,
        theme::TEXT2,
    );
    let font = if strong {
        FontId::new(theme::body().size, theme::semibold())
    } else {
        theme::body()
    };
    let color = if value == "—" {
        theme::TEXT3
    } else {
        theme::TEXT
    };
    let room_from = rect.left() + key_w + 16.0;
    let (vg, x) = match column {
        // Left-aligned in the value column; further right only for a long key.
        Some(w) => {
            let x = (rect.right() - w + VALUE_INSET).max(room_from);
            (truncated(ui, value, font, color, rect.right() - x), x)
        }
        // Right-aligned, using all the room after the key.
        None => {
            let g = truncated(ui, value, font, color, rect.right() - room_from);
            let x = rect.right() - g.size().x;
            (g, x)
        }
    };
    let elided = vg.elided;
    ui.painter()
        .galley(pos2(x, rect.center().y - vg.size().y / 2.0), vg, color);
    if elided {
        resp.on_hover_text(value)
    } else {
        resp
    }
}

/// The first line's baseline in a laid-out text, from its top: for lining up texts in
/// different fonts or sizes on one baseline.
pub fn baseline(galley: &egui::Galley) -> f32 {
    galley.rows.first().map_or(0.0, |r| {
        r.pos.y + r.row.glyphs.first().map_or(r.row.size.y * 0.8, |g| g.pos.y)
    })
}

/// Height of capitals and digits as a share of the font size (Segoe UI's cap height).
pub(crate) const CAP_HEIGHT: f32 = 0.7;

/// The y of a text's top so its capitals and digits are centred on `center_y`: by the
/// glyphs' own height, not the line box, which has room for accents and descenders.
pub fn cap_centred_top(galley: &egui::Galley, font_size: f32, center_y: f32) -> f32 {
    center_y + font_size * CAP_HEIGHT / 2.0 - baseline(galley)
}

/// `text` centred in `rect` by its capitals' height (numbers in a badge sit mid-box).
pub fn centred_text(ui: &Ui, rect: Rect, text: &str, font: FontId, color: Color32) {
    let size = font.size;
    let g = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let x = rect.center().x - g.size().x / 2.0;
    let y = cap_centred_top(&g, size, rect.center().y);
    ui.painter().galley(pos2(x, y), g, color);
}

/// A monitor's number in a square box (`.num`); 0, a disconnected monitor's or one's that's
/// off, shows an icon. `joined_left`: joined with the display on its left, so it
/// points there ([`paint_joined_tag`]).
pub fn number_badge(
    ui: &Ui,
    rect: Rect,
    number: u32,
    font: FontId,
    fill: Color32,
    stroke: Color32,
    joined_left: bool,
) {
    if joined_left {
        paint_joined_tag(ui, rect, fill, stroke);
    } else {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::ZERO, fill);
        p.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
    }
    if number == 0 {
        // The disconnected-screen icon.
        let side = (font.size * 1.2).min(rect.width());
        Icon::ScreenOff.paint(
            ui,
            Rect::from_center_size(rect.center(), Vec2::splat(side)),
            theme::GONE,
        );
    } else {
        centred_text(ui, rect, &number.to_string(), font, Color32::WHITE);
    }
}

/// A virtual screen's square: its bottom right corner cut off, so it's told apart from a
/// display's at a glance.
fn paint_remote_square(ui: &Ui, rect: Rect, fill: Color32, stroke: Color32) {
    /// The cut's size, as a share of the width.
    const CUT: f32 = 0.3;
    let cut = (rect.width() * CUT).round();
    // Half a pixel in, so the 1 px outline lands on whole pixels like the square's.
    let r = rect.shrink(0.5);
    let points = vec![
        r.left_top(),
        r.right_top(),
        pos2(r.right(), r.bottom() - cut),
        pos2(r.right() - cut, r.bottom()),
        r.left_bottom(),
    ];
    let stroke = Stroke::new(1.0, stroke);
    ui.painter()
        .add(egui::Shape::convex_polygon(points, fill, stroke));
}

/// How far the point of a [`paint_joined_tag`] stands out, as a share of its square's side.
pub const JOINED_POINT: f32 = 0.25;

/// The number square of a display joined to the one on its left: its left side comes to a
/// point halfway up, towards that one. The point stands out of `rect`, so the number keeps
/// its place.
fn paint_joined_tag(ui: &Ui, rect: Rect, fill: Color32, stroke: Color32) {
    // Half a pixel in, so the 1 px outline lands on whole pixels like the square's.
    let r = rect.shrink(0.5);
    let point = pos2(r.left() - rect.width() * JOINED_POINT, r.center().y);
    let points = vec![
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        point,
    ];
    let stroke = Stroke::new(1.0, stroke);
    ui.painter()
        .add(egui::Shape::convex_polygon(points, fill, stroke));
}

/// A virtual screen's square while no device shows it: the disconnected-screen icon.
pub fn remote_off_badge(ui: &Ui, rect: Rect, stroke: Color32, color: Color32) {
    /// The icon's share of a square too small for its usual size.
    const SHARE: f32 = 0.7;
    paint_remote_square(ui, rect, Color32::TRANSPARENT, stroke);
    let side = theme::ICON.min(rect.width() * SHARE);
    let icon = Rect::from_center_size(rect.center(), Vec2::splat(side));
    Icon::ScreenOff.paint(ui, icon, color);
}

/// The square of the devices that control the show, as a virtual screen's.
pub fn controller_badge(ui: &Ui, rect: Rect, fill: Color32, stroke: Color32) {
    paint_remote_square(ui, rect, fill, stroke);
    let icon = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON));
    Icon::UserSimulation.paint(ui, icon, theme::TEXT);
}

/// The square of a device that shares its camera or its screen.
pub fn sharer_badge(ui: &Ui, rect: Rect, icon: Icon, fill: Color32, stroke: Color32) {
    paint_remote_square(ui, rect, fill, stroke);
    let at = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON));
    icon.paint(ui, at, theme::TEXT);
}

/// A virtual screen's letter, in the place of a display's number.
pub fn letter_badge(ui: &Ui, rect: Rect, text: &str, font: FontId, fill: Color32, stroke: Color32) {
    paint_remote_square(ui, rect, fill, stroke);
    centred_text(ui, rect, text, font, Color32::WHITE);
}

/// A one-line text field as tall as a button ([`theme::BUTTON_H`]), its text centred, for
/// fields on the same row as buttons.
pub fn field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .min_size(vec2(0.0, theme::BUTTON_H))
        .align(egui::Align2::LEFT_CENTER)
}

/// A monitor's mark before its title: ★ for the primary, ☐ for the others; an audience
/// screen's is a red ring instead, with a disc inside it (the ★ for the primary).
/// `color` tints the ★ and ☐ (not an audience screen's red).
pub fn monitor_marker(ui: &Ui, rect: Rect, primary: bool, audience: bool, color: Color32) {
    if audience {
        /// The ring's line, and the gap left between it and the star's points.
        const RING: f32 = 1.5;
        const GAP: f32 = 1.0;
        /// Carbon's ★ in its 32-unit box: the points reach this far from the star's
        /// centre, which sits this far down (lower than the box's middle, as a star's
        /// two feet are closer to its centre than its top point).
        const STAR_RADIUS: f32 = 15.48 / 32.0;
        const STAR_CENTRE_Y: f32 = 17.48 / 32.0;
        let c = rect.center();
        let r = rect.width().min(rect.height()) / 2.0 - RING / 2.0;
        ui.painter()
            .circle_stroke(c, r, Stroke::new(RING, theme::DANGER));
        if primary {
            // As big as fits inside the ring with a small gap, its centre on the ring's.
            let side = (r - RING / 2.0 - GAP) / STAR_RADIUS;
            let star = Rect::from_min_size(
                egui::pos2(c.x - side / 2.0, c.y - side * STAR_CENTRE_Y),
                Vec2::splat(side),
            );
            Icon::StarFilled.paint(ui, star, theme::DANGER);
        } else {
            // A disc inside the ring, the same gap round it.
            ui.painter()
                .circle_filled(c, r - RING / 2.0 - GAP, theme::DANGER);
        }
    } else if primary {
        Icon::StarFilled.paint(ui, rect, color);
    } else {
        // A circle, as the audience mark's ring without its disk.
        let r = rect.width().min(rect.height()) / 2.0 - MARKER_RING / 2.0;
        ui.painter()
            .circle_stroke(rect.center(), r, Stroke::new(MARKER_RING, color));
    }
}

/// The plain monitor mark's line, as the audience ring's.
const MARKER_RING: f32 = 1.5;

/// A volume, `width` wide: drag the percentage left or right, or click to type it. Its new
/// value, when that changed it.
pub fn volume_field(
    ui: &mut Ui,
    pct: u32,
    range: std::ops::RangeInclusive<u32>,
    width: f32,
    tip: &str,
    label: &dyn Fn(u32) -> String,
) -> Option<u32> {
    // Exactly `width`: the field is put in its place, so a third digit (`100 %`) never
    // widens it, nor the row with it.
    let (at, _) = ui.allocate_exact_size(vec2(width, theme::BUTTON_H), Sense::hover());
    let mut v = pct;
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.x = width;
        ui.put(at, percent_field(&mut v, range, label))
    })
    .inner
    .on_hover_text(tip)
    .changed()
    .then_some(v)
}

/// A percentage to drag or type, shown as `label` gives it (`80 %`); typing takes the
/// first number in what's typed.
pub fn percent_field<'a>(
    v: &'a mut u32,
    range: std::ops::RangeInclusive<u32>,
    label: &'a dyn Fn(u32) -> String,
) -> egui::DragValue<'a> {
    egui::DragValue::new(v)
        .range(range)
        .speed(1.0)
        .custom_formatter(move |n, _| label(n.round().max(0.0) as u32))
        .custom_parser(|s| {
            let digits: String = s.trim().chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<f64>().ok()
        })
}

/// `a` turned `t` (0 to 1) of the way to `b`, channel by channel (premultiplied, as
/// `Color32` keeps them, so a see-through colour mixes right).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        ch(a.r(), b.r()),
        ch(a.g(), b.g()),
        ch(a.b(), b.b()),
        ch(a.a(), b.a()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A choice menu in a window `height` tall, drawn until it settles: how tall it is.
    fn menu_height(choices: u32, height: f32) -> f32 {
        let ctx = egui::Context::default();
        let options: Vec<(u32, String)> = (0..choices).map(|n| (n, n.to_string())).collect();
        let id = egui::Id::unique("menu");
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, height));
        let mut shown = 0.0;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(window),
                ..Default::default()
            };
            let mut frame = ctx.run_ui(input, |ui| {
                let popup = egui::Popup::new(
                    id,
                    ui.ctx().clone(),
                    egui::PopupAnchor::Position(pos2(20.0, height / 2.0)),
                    ui.layer_id(),
                );
                let menu = popup.open(true).show(|ui| {
                    ui.set_width(100.0);
                    choice_rows(ui, &options, 3)
                });
                shown = menu.map_or(0.0, |m| m.response.rect.height());
            });
            // Nothing draws it: the font's textures aren't uploaded.
            frame.textures_delta.clear();
        }
        shown
    }

    #[test]
    fn a_long_choice_menu_stays_in_the_window() {
        let window = 400.0;
        let long = menu_height(40, window);
        assert!(long <= window, "{long} in {window}");
        // It uses the room there is, and a short one is as tall as its rows.
        assert!(long > window / 2.0, "{long}");
        assert!(menu_height(3, window) >= 3.0 * MENU_ITEM_H);
    }
}
