//! The cue icons and silhouettes drawn on tiles over a screen's preview.

use seraphim_core::model::IRect;

/// Which countdown cues are on: Heads Up (the bell when it turns orange) and Time's Up (the three
/// bells at zero).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cues {
    /// The bell at the warning is on.
    pub heads_up: bool,
    /// The three bells at zero are on.
    pub ending: bool,
}

/// The marks above a countdown's digits: the bell while its warning is still to
/// come, the bells while its Time's Up is (orange once warned); none for the clock or in
/// overtime.
pub fn cue_icons(
    face: &seraphim_core::show::Face,
    countdown: bool,
    cues: Cues,
) -> Vec<(crate::icons::Icon, [u8; 3])> {
    if !countdown || face.band == seraphim_core::show::Band::Over {
        return Vec::new();
    }
    let mut out = Vec::new();
    // The digits' own colors: white, orange once warned, yellow while paused.
    let white = if face.paused {
        seraphim_core::show::YELLOW
    } else {
        seraphim_core::show::Band::Normal.rgb()
    };
    if cues.heads_up && !face.warned {
        out.push((crate::icons::Icon::Notification, white));
    }
    if cues.ending {
        let rgb = if face.warned && !face.paused {
            seraphim_core::show::Band::Warning.rgb()
        } else {
            white
        };
        out.push((crate::icons::Icon::NotificationNew, rgb));
    }
    out
}

/// A Carbon icon drawn `side` pixels square, made once per icon and size: the countdown's
/// marks are drawn again every second, on every screen with one.
pub(super) fn icon_pixels(
    icon: crate::icons::Icon,
    side: u32,
) -> Option<std::sync::Arc<egui::ColorImage>> {
    type Cache = std::collections::HashMap<(&'static str, u32), std::sync::Arc<egui::ColorImage>>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Cache>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(img) = seraphim_core::locks::lock(cache).get(&(icon.name(), side)) {
        return Some(std::sync::Arc::clone(img));
    }
    let img = std::sync::Arc::new(
        egui_extras::image::load_svg_bytes_with_size(
            icon.svg().as_bytes(),
            egui::SizeHint::Size {
                width: side,
                height: side,
                maintain_aspect_ratio: true,
            },
            &crate::media::svg_options(),
        )
        .ok()?,
    );
    let mut cache = seraphim_core::locks::lock(cache);
    if cache.len() >= MARK_CACHE_MAX {
        cache.clear();
    }
    cache.insert((icon.name(), side), std::sync::Arc::clone(&img));
    Some(img)
}

/// A cue mark's silhouette, `side` square plus `grow` all round: the icon with its
/// insides filled (everything the outside can't reach through gaps in its lines), grown
/// by `grow` pixels. Drawn in black before the mark over another, so the one behind
/// doesn't show through it. Made once per icon and size.
pub fn mark_silhouette(
    icon: crate::icons::Icon,
    side: u32,
    grow: u32,
) -> Option<std::sync::Arc<egui::ColorImage>> {
    type Cache =
        std::collections::HashMap<(&'static str, u32, u32), std::sync::Arc<egui::ColorImage>>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Cache>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(img) = seraphim_core::locks::lock(cache).get(&(icon.name(), side, grow)) {
        return Some(std::sync::Arc::clone(img));
    }
    let img = icon_pixels(icon, side)?;
    let [iw, ih] = img.size;
    let g = grow as usize;
    let (w, h) = (iw + 2 * g, ih + 2 * g);
    // Inked pixels, on a canvas with room to grow.
    let mut ink = vec![false; w * h];
    for y in 0..ih {
        for x in 0..iw {
            ink[(y + g) * w + x + g] = img.pixels[y * iw + x].a() >= SILHOUETTE_INK;
        }
    }
    // The outside: everything reached from the edges without crossing ink.
    let mut outside = vec![false; w * h];
    let mut todo: Vec<usize> = (0..w)
        .flat_map(|x| [x, (h - 1) * w + x])
        .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]))
        .filter(|&i| !ink[i])
        .collect();
    while let Some(i) = todo.pop() {
        if outside[i] || ink[i] {
            continue;
        }
        outside[i] = true;
        let (x, y) = (i % w, i / w);
        if x > 0 {
            todo.push(i - 1);
        }
        if x + 1 < w {
            todo.push(i + 1);
        }
        if y > 0 {
            todo.push(i - w);
        }
        if y + 1 < h {
            todo.push(i + w);
        }
    }
    // Inside, grown by `grow`.
    let inside = |x: usize, y: usize| !outside[y * w + x];
    let gi = grow as i64;
    let mut out = egui::ColorImage::filled([w, h], egui::Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            let near = (-gi..=gi).any(|dy| {
                (-gi..=gi).any(|dx| {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    nx >= 0
                        && ny >= 0
                        && (nx as usize) < w
                        && (ny as usize) < h
                        && dx * dx + dy * dy <= gi * gi
                        && inside(nx as usize, ny as usize)
                })
            });
            if near {
                out.pixels[y * w + x] = egui::Color32::WHITE;
            }
        }
    }
    let out = std::sync::Arc::new(out);
    let mut cache = seraphim_core::locks::lock(cache);
    // Sizes come and go (a mask dragged changes the clock's): only the latest few kept.
    if cache.len() >= MARK_CACHE_MAX {
        cache.clear();
    }
    cache.insert((icon.name(), side, grow), std::sync::Arc::clone(&out));
    Some(out)
}

/// The most cue-mark pictures (or silhouettes) kept at once, each a size of one icon.
pub const MARK_CACHE_MAX: usize = 8;

/// Ink in an icon's picture: alpha from here up counts as its lines.
pub(super) const SILHOUETTE_INK: u8 = 96;

/// How far a cue mark's silhouette reaches past its lines, pixels: its side's 1/16th.
pub fn mark_grow(side: i32) -> u32 {
    u32::try_from((side / 16).max(1)).unwrap_or(1)
}

/// Draws a Carbon icon in `rgb` into a top-down BGRA picture, inside `r`.
pub(super) fn paint_icon(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    icon: crate::icons::Icon,
    r: IRect,
    rgb: [u8; 3],
) {
    let side = r.w.min(r.h).max(1) as u32;
    if let Some(img) = icon_pixels(icon, side) {
        paint_alpha(pixels, w, h, &img, r.x, r.y, rgb);
    }
}

/// Draws a picture's alpha in `rgb` into a top-down BGRA picture, its corner at `x0`, `y0`.
pub(super) fn paint_alpha(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    img: &egui::ColorImage,
    x0: i32,
    y0: i32,
    rgb: [u8; 3],
) {
    let r = IRect::new(x0, y0, 0, 0);
    let [iw, ih] = img.size;
    for y in 0..ih {
        for x in 0..iw {
            let (px, py) = (r.x + x as i32, r.y + y as i32);
            if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                continue;
            }
            let a = u32::from(img.pixels[y * iw + x].a());
            if a == 0 {
                continue;
            }
            let i = (py as usize * w as usize + px as usize) * 4;
            for (k, c) in [rgb[2], rgb[1], rgb[0]].into_iter().enumerate() {
                let d = u32::from(pixels[i + k]);
                pixels[i + k] = ((u32::from(c) * a + d * (255 - a)) / 255) as u8;
            }
        }
    }
}
