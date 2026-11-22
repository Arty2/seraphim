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

    /// Paints the icon to fill `rect`, tinted `color`.
    pub fn paint(self, ui: &Ui, rect: Rect, color: Color32) {
        egui::Image::new(self.source())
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
