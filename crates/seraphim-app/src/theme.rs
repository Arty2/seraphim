//! Design tokens from the old mockups' styles (PLAN.md §7) and the egui style built
//! from them. Change colours and sizes here, nowhere else.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, Style, Visuals};
use seraphim_core::settings::Rgb;

// Backgrounds
pub const BG: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1c);
pub const BG2: Color32 = Color32::from_rgb(0x23, 0x23, 0x23);
pub const BG3: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
/// Canvas behind the monitors, and its dot grid.
pub const CANVAS: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
pub const CANVAS_DOT: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
/// Menus and popovers.
pub const POPUP: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
pub const HOVER: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);

// Lines
pub const LINE: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
pub const LINE2: Color32 = Color32::from_rgb(0x44, 0x44, 0x44);

// Text
pub const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xe4);
pub const TEXT2: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
/// Dim text (hints, subtitles): 4.5:1 on the window and panel backgrounds (WCAG AA).
pub const TEXT3: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);
/// Everything drawn of a display that isn't connected or is off: its outline, its number's
/// square, the icon in it and its labels.
pub const GONE: Color32 = TEXT3;

/// Seraphim's own accent: Carbon Cyan 40 (the default kept with the settings).
pub const CYAN: Color32 = rgb(Rgb::CYAN);

/// A colour as Settings keeps it, to draw with.
pub const fn rgb(c: Rgb) -> Color32 {
    let [r, g, b] = c.0;
    Color32::from_rgb(r, g, b)
}

/// The accent now, packed RGB: [`CYAN`], or Windows' own when Settings asks for it.
static ACCENT_RGB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x33b1ff);

/// The only color: selection, active toggles, queued values, primary button, focus.
/// Cyan, or Windows' accent ([`set_accent`]).
pub fn accent() -> Color32 {
    unpack(ACCENT_RGB.load(std::sync::atomic::Ordering::Relaxed))
}

/// Sets the accent; [`apply`] then rebuilds the style with it.
pub fn set_accent(c: Color32) {
    ACCENT_RGB.store(pack(c), std::sync::atomic::Ordering::Relaxed);
}

/// The Preview colour now, packed RGB ([`PREVIEW_GREEN`] unless Settings says otherwise).
static PREVIEW_RGB: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(pack(PREVIEW_GREEN));
/// The Live colour now, packed RGB ([`LIVE_RED`] unless Settings says otherwise).
static LIVE_RGB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(pack(LIVE_RED));

/// What waits in Preview: its switch, picture and outlines. Green by default, as vision
/// mixers mark Preview; Settings → Appearance → Preview Color.
pub fn preview() -> Color32 {
    unpack(PREVIEW_RGB.load(std::sync::atomic::Ordering::Relaxed))
}

/// What's Live (on the screen): its switch, picture and outlines, the Live dot. Red by
/// default, as vision mixers mark Program; Settings → Appearance → Live Color.
pub fn live() -> Color32 {
    unpack(LIVE_RGB.load(std::sync::atomic::Ordering::Relaxed))
}

/// Sets the Preview and Live colours.
pub fn set_show_colors(preview: Color32, live: Color32) {
    PREVIEW_RGB.store(pack(preview), std::sync::atomic::Ordering::Relaxed);
    LIVE_RGB.store(pack(live), std::sync::atomic::Ordering::Relaxed);
}

/// The On Top colour now, packed RGB.
static ON_TOP_RGB: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(pack(rgb(Rgb::ON_TOP_PURPLE)));

/// Windows kept on top of the others: their outline in the previews, the menu item
/// while on. Purple by default; Settings → Appearance → On Top Color.
pub fn on_top() -> Color32 {
    unpack(ON_TOP_RGB.load(std::sync::atomic::Ordering::Relaxed))
}

/// Sets the On Top colour.
pub fn set_on_top_color(c: Color32) {
    ON_TOP_RGB.store(pack(c), std::sync::atomic::Ordering::Relaxed);
}

const fn pack(c: Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32
}

fn unpack(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
/// Destructive actions waiting for confirmation (Carbon's red 60).
pub const DANGER: Color32 = Color32::from_rgb(0xda, 0x1e, 0x28);
/// Live by default: what the screen shows, as the audience red, light to read on dark.
pub const LIVE_RED: Color32 = rgb(Rgb::LIVE_RED);
/// Preview by default: Carbon's Green 40, light to read on dark.
pub const PREVIEW_GREEN: Color32 = rgb(Rgb::PREVIEW_GREEN);
/// Sound sent to a monitor without speakers (Carbon's orange 40).
pub const WARNING_ORANGE: Color32 = Color32::from_rgb(0xff, 0x83, 0x2b);
/// Warnings: unsaved changes, session problems.
pub const WARNING: Color32 = Color32::from_rgb(0xf1, 0xc2, 0x1b);
/// Fill of an active toggle: the accent at 10 %.
pub fn accent_faint() -> Color32 {
    accent().linear_multiply(0.1)
}

// Sizes (logical px)
pub const TOOLBAR_H: f32 = 50.0;
/// As tall as the toolbar: the two bars match.
pub const BOTTOM_BAR_H: f32 = TOOLBAR_H;
pub const INSPECTOR_W: f32 = 310.0;
pub const BUTTON_H: f32 = 34.0;
/// A tooltip's padding inside its frame in the Show panel, points: roomier than a
/// menu's (`menu_margin`), so wrapped lines don't run to the edge.
pub const TOOLTIP_MARGIN: i8 = 10;
pub const BUTTON_PAD_X: f32 = 12.0;
pub const BUTTON_GAP: f32 = 8.0;
pub const BUTTON_RADIUS: u8 = 6;
pub const ICON: f32 = 18.0;
pub const ICON_SMALL: f32 = 14.0;
pub const MENU_RADIUS: u8 = 8;
/// Below this window width, toolbar and bottom-bar labels collapse to icons.
pub const NARROW_W: f32 = 980.0;
/// Opacity of disabled controls.
pub const DISABLED_ALPHA: f32 = 0.35;

// Type
pub fn body() -> FontId {
    FontId::new(13.0, FontFamily::Proportional)
}
pub fn small() -> FontId {
    FontId::new(11.5, FontFamily::Proportional)
}
/// Uppercase section labels (`.lab`, table headers, `h3`).
pub fn label_caps() -> FontId {
    FontId::new(10.5, semibold())
}
/// Monitor titles.
pub fn title() -> FontId {
    FontId::new(14.0, semibold())
}
/// Primary button label.
pub fn button_strong() -> FontId {
    FontId::new(13.0, semibold())
}
pub fn mono_small() -> FontId {
    FontId::new(11.5, FontFamily::Monospace)
}
pub fn wordmark() -> FontId {
    FontId::new(15.0, light())
}

pub fn semibold() -> FontFamily {
    FontFamily::Name(crate::fonts::SEMIBOLD.into())
}
pub fn light() -> FontFamily {
    FontFamily::Name(crate::fonts::LIGHT.into())
}

/// Multiplies a colour's alpha, for disabled controls.
pub fn faded(c: Color32, alpha: f32) -> Color32 {
    c.gamma_multiply(alpha)
}

/// The egui style for built-in widgets (menus, tooltips, scroll bars, text edits).
/// Most of Seraphim's chrome is painted by hand in `widgets.rs`.
pub fn apply(ctx: &egui::Context) {
    ctx.all_styles_mut(|style: &mut Style| {
        let mut v = Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.window_fill = POPUP;
        v.window_stroke = Stroke::new(1.0, LINE2);
        v.window_corner_radius = CornerRadius::same(MENU_RADIUS);
        // Tooltips are square (PLAN.md §7); egui draws them with the menu radius.
        v.menu_corner_radius = CornerRadius::ZERO;
        v.extreme_bg_color = BG;
        v.faint_bg_color = BG2;
        v.selection.bg_fill = accent().gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, accent());
        v.hyperlink_color = accent();
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(BUTTON_RADIUS);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
        v.widgets.inactive.weak_bg_fill = BG3;
        v.widgets.inactive.bg_fill = BG3;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_fill = HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, LINE2);
        v.widgets.active.weak_bg_fill = HOVER;
        v.widgets.active.bg_stroke = Stroke::new(1.0, accent());
        style.visuals = v;
        // Labels are for reading, not selecting (warnings, values); text that's meant to
        // be copied has its own Copy button or a read-only text box.
        style.interaction.selectable_labels = false;

        style.text_styles.insert(egui::TextStyle::Body, body());
        style.text_styles.insert(egui::TextStyle::Button, body());
        style.text_styles.insert(egui::TextStyle::Small, small());
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, mono_small());
        style.spacing.item_spacing = egui::vec2(BUTTON_GAP, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.spacing.menu_margin = egui::Margin::same(6);
        style.interaction.tooltip_delay = 0.4;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(c: Color32) -> f64 {
        let lin = |v: u8| {
            let x = f64::from(v) / 255.0;
            if x <= 0.040_45 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable_on_its_backgrounds() {
        // Body text (4.5:1) on the window, the panels and the canvas.
        for bg in [BG, BG2, CANVAS] {
            for fg in [TEXT, TEXT2, TEXT3, CYAN, LIVE_RED, PREVIEW_GREEN] {
                assert!(contrast(fg, bg) >= 4.5, "{fg:?} on {bg:?}");
            }
        }
        // On raised surfaces (menus, headers, hover) the dim text is the large-text and
        // icon bar (3:1); the rest stay at 4.5:1.
        for bg in [BG3, POPUP, HOVER] {
            for fg in [TEXT, TEXT2, CYAN, LIVE_RED, PREVIEW_GREEN] {
                assert!(contrast(fg, bg) >= 4.5, "{fg:?} on {bg:?}");
            }
            assert!(contrast(TEXT3, bg) >= 3.0, "TEXT3 on {bg:?}");
        }
    }
}
