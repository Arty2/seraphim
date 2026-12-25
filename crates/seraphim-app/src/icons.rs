//! Carbon icons and the ꙮ glyph, rasterised by egui_extras at the size and DPI they're
//! drawn at, and tinted at draw time (PLAN.md §7).

use std::collections::HashMap;

use egui::{Color32, ColorImage, Context, Id, Rect, TextureHandle, TextureOptions, Ui};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

impl Icon {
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
    /// Each size is drawn once and kept.
    pub fn paint(self, ui: &Ui, rect: Rect, color: Color32) {
        self.paint_mirrored(ui, rect, color, false);
    }

    /// As [`Self::paint`], turned left for right when `mirrored`.
    pub fn paint_mirrored(self, ui: &Ui, rect: Rect, color: Color32, mirrored: bool) {
        use egui::emath::GuiRounding as _;
        let ppp = ui.ctx().pixels_per_point();
        let rect = rect.round_to_pixels(ppp);
        let px = [
            (rect.width() * ppp).round().max(1.0) as u32,
            (rect.height() * ppp).round().max(1.0) as u32,
        ];
        let Some(tex) = self.texture(ui.ctx(), px) else {
            return;
        };
        let (left, right) = if mirrored { (1.0, 0.0) } else { (0.0, 1.0) };
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(right, 1.0)),
            color,
        );
    }

    /// The icon drawn white at `px`, from the cache or drawn now.
    fn texture(self, ctx: &Context, px: [u32; 2]) -> Option<TextureHandle> {
        let id = Id::unique("icon textures");
        let key = (self, px);
        // Looked up in place: `get_temp` would clone the whole cache.
        let cached = ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<IconCache>(id)
                .0
                .get(&key)
                .cloned()
        });
        if let Some(t) = cached {
            return Some(t);
        }
        let mut img = egui_extras::image::load_svg_bytes_with_size(
            self.svg().as_bytes(),
            egui::SizeHint::Size {
                width: px[0],
                height: px[1],
                maintain_aspect_ratio: true,
            },
            &crate::media::svg_options(),
        )
        .ok()?;
        guard_transparent(&mut img);
        let tex = ctx.load_texture(
            format!("icon {} {}x{}", self.name(), px[0], px[1]),
            img,
            TextureOptions::LINEAR,
        );
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<IconCache>(id)
                .0
                .insert(key, tex.clone());
        });
        Some(tex)
    }
}

/// Drawn icons by icon and size in pixels.
#[derive(Clone, Default)]
struct IconCache(HashMap<(Icon, [u32; 2]), TextureHandle>);

/// The texel fully transparent ones become (black, alpha 1 of 255: invisible).
const GUARD_TEXEL: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 1);

/// Makes every fully transparent texel almost so, before the image is uploaded.
///
/// Intel Iris Xe's DirectX 12 driver corrupts 4 × 4 blocks of a new texture whose texels
/// are all exactly (0, 0, 0, 0) when it's filled in one upload, as egui's are (it shows
/// as red or garbage blocks inside icons; gfx-rs/wgpu#10651, #3552). A texel of alpha
/// 1/255 can't be told from clear on screen, and no block is all zeros any more.
pub fn guard_transparent(img: &mut ColorImage) {
    for p in &mut img.pixels {
        if *p == Color32::TRANSPARENT {
            *p = GUARD_TEXEL;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_texel_is_left_all_zero() {
        let mut img = ColorImage::new([4, 4], vec![Color32::TRANSPARENT; 16]);
        img.pixels[5] = Color32::WHITE;
        guard_transparent(&mut img);
        assert!(img.pixels.iter().all(|p| *p != Color32::TRANSPARENT));
        assert_eq!(img.pixels[5], Color32::WHITE);
    }

    #[test]
    fn icons_are_white_svgs() {
        for icon in [
            Icon::Close,
            Icon::ChevronDown,
            Icon::Cursor1,
            Icon::Seraphim,
            Icon::SeraphimLive,
        ] {
            let svg = icon.svg();
            assert!(svg.starts_with("<svg"), "{}", icon.name());
            assert!(svg.contains("fill=\"#ffffff\""), "{}", icon.name());
            assert!(!svg.contains("currentColor"), "{}", icon.name());
        }
        assert_eq!(Icon::Thumbnail2.name(), "thumbnail--2");
    }
}
