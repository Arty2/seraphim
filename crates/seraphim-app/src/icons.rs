//! Carbon icons and the ꙮ glyph, rasterised by egui_extras at the size and DPI they're
//! drawn at, and tinted at draw time (PLAN.md §7).

use egui::{Color32, ImageSource, Rect, Ui, load::Bytes};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

impl Icon {
    fn source(self) -> ImageSource<'static> {
        ImageSource::Bytes {
            uri: format!("bytes://icon/{}.svg", self.name()).into(),
            bytes: Bytes::Static(self.svg().as_bytes()),
        }
    }

    /// The square of `size` for an icon whose drawn glyph rests on `baseline`, its left
    /// edge at `at.x` (`at.y` is the baseline). Carbon draws its glyphs ending 4 of 32
    /// units above the box's bottom, so the box hangs that far below the baseline.
    pub fn on_baseline(at: egui::Pos2, size: f32) -> Rect {
        /// Carbon's 32-unit artboard leaves 4 units under its glyphs.
        const BOTTOM_PAD: f32 = 4.0 / 32.0;
        Rect::from_min_size(
            egui::pos2(at.x, at.y - size * (1.0 - BOTTOM_PAD)),
            egui::Vec2::splat(size),
        )
    }

    /// Paints the icon to fill `rect`, tinted `color`.
    ///
    /// Rasterised at exactly the drawn size in physical pixels, on whole pixels: drawing
    /// the SVG at its own 32 px size and scaling it down to 16–20 px blurs every edge.
    pub fn paint(self, ui: &Ui, rect: Rect, color: Color32) {
        use egui::emath::GuiRounding as _;
        let ppp = ui.ctx().pixels_per_point();
        let rect = rect.round_to_pixels(ppp);
        egui::Image::new(self.source())
            .fit_to_exact_size(rect.size())
            .tint(color)
            .paint_at(ui, rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_white_svgs() {
        for icon in [
            Icon::Close,
            Icon::ChevronDown,
            Icon::Cursor1,
            Icon::Seraphim,
        ] {
            let svg = icon.svg();
            assert!(svg.starts_with("<svg"), "{}", icon.name());
            assert!(svg.contains("fill=\"#ffffff\""), "{}", icon.name());
            assert!(!svg.contains("currentColor"), "{}", icon.name());
        }
        assert_eq!(Icon::Thumbnail2.name(), "thumbnail--2");
    }
}
