//! A screen's layers drawn on its tile (canvas, widget): what the audience sees, since
//! capture leaves Seraphim's own overlays out of the previews. The pattern, or the media
//! (its picture) with the clock's digits and the mask's bars, from the same rules the
//! screen's own window draws with (`seraphim_core::show`).

use egui::{Color32, CornerRadius, Rect, Ui, pos2, vec2};
use seraphim_core::model::{IRect, Monitor};
use seraphim_core::show::Screen;

use crate::app::SeraphimApp;

/// Draws `m`'s layers over its preview in `r` (blackouts are dimmed by the caller).
pub fn paint(ui: &Ui, app: &SeraphimApp, m: &Monitor, r: Rect) {
    paint_screen(ui, app, m, &app.show.live(&m.key.id()), r, true);
}

/// Draws `screen`'s layers, as `m` would show them, in `r`: what's Live on a tile
/// (`on_air`), or what Live would show in the Show panel's preview.
pub fn paint_screen(
    ui: &Ui,
    app: &SeraphimApp,
    m: &Monitor,
    screen: &Screen,
    r: Rect,
    on_air: bool,
) {
    if screen.is_clear() {
        return;
    }
    let p = ui.painter().with_clip_rect(r);
    if let Some(pattern) = screen.pattern {
        super::patterns::paint_preview(ui, r, Some(pattern));
        return;
    }
    // The picture the layers are laid out on: a joined pair's, of which this tile shows
    // its own slice; else the screen's.
    let own = IRect::new(0, 0, m.rect.w.max(1), m.rect.h.max(1));
    let (w, h, slice) = match app.span_of(&m.key) {
        Some(s) => (s.width, s.height, s.slice(&m.key).unwrap_or(own)),
        None => (own.w as u32, own.h as u32, own),
    };
    let map = |ir: IRect| {
        let sx = r.width() / slice.w.max(1) as f32;
        let sy = r.height() / slice.h.max(1) as f32;
        Rect::from_min_size(
            pos2(
                r.left() + (ir.x - slice.x) as f32 * sx,
                r.top() + (ir.y - slice.y) as f32 * sy,
            ),
            vec2(ir.w as f32 * sx, ir.h as f32 * sy),
        )
    };
    // A video plays in the output window, which capture then includes: the preview
    // under this already shows it.
    // A virtual screen that follows a display has that one's, moved as far for its size.
    let id = m.key.id();
    let (picture, video, look) = app.media_shown(app.show.source(&id), screen, on_air);
    let (kx, ky) = app
        .virtual_of(&m.key)
        .and_then(|v| app.followed_size(v))
        .map_or((1.0, 1.0), |(w, h)| {
            let of = |own: i32, its: u32| own as f32 / its.max(1) as f32;
            (of(own.w, w), of(own.h, h))
        });
    let video = picture.is_none() && video.is_some();
    // The demo has no output windows: its video is drawn here.
    let film = (video && app.is_demo())
        .then(|| crate::demo::film_texture(ui.ctx(), app.demo_film))
        .flatten();
    let video = video && film.is_none();
    let [gr, gg, gb] = screen.background_rgb();
    let ground = Color32::from_rgb(gr, gg, gb);
    if (screen.media.is_some() || screen.clock.is_some() || !screen.message.is_empty()) && !video {
        p.rect_filled(r, CornerRadius::ZERO, ground);
    }
    let ink = |rgb| tint(screen.ink(rgb));
    let picture = match (&film, picture) {
        // A moving picture's frames aren't mirrored.
        (Some(film), _) => Some((film, false)),
        (None, Some(img)) => Some((&img.sharp, img.animation.is_none())),
        (None, None) => None,
    };
    if let Some((tex, mirrors)) = picture {
        // Laid on the whole picture (a joined pair's) with its fit and scale, as the
        // output window does; this tile shows its own slice of that.
        let [iw, ih] = tex.size();
        let size = super::canvas::media_size(
            (iw as f32, ih as f32),
            (w as f32, h as f32),
            look.fit,
            look.scale_pct as f32 / 100.0,
            look.rotation_deg,
        );
        let (sx, sy) = (
            r.width() / slice.w.max(1) as f32,
            r.height() / slice.h.max(1) as f32,
        );
        let (ox, oy) = (look.offset.0 as f32 * kx, look.offset.1 as f32 * ky);
        let center = pos2(
            r.left() + (w as f32 / 2.0 + ox - slice.x as f32) * sx,
            r.top() + (h as f32 / 2.0 + oy - slice.y as f32) * sy,
        );
        super::canvas::turned_image(
            &p,
            tex.id(),
            center,
            vec2(size.x * sx, size.y * sy),
            look.rotation_deg,
            if mirrors {
                look.flip
            } else {
                seraphim_core::settings::MediaFlip::None
            },
        );
    }
    if let Some(c) = &screen.clock {
        let area = screen
            .mask
            .map_or(IRect::new(0, 0, w as i32, h as i32), |mk| mk.visible(w, h));
        let face = c.face(seraphim_win::os::now());
        // Drawn at the tile's own pixels (the screen's size would be thousands of times
        // the work), then laid over the tile: glyphs, marks and message alike.
        let on_tile = map(area);
        let ppp = ui.ctx().pixels_per_point();
        let small = IRect::new(
            0,
            0,
            (on_tile.width() * ppp).round().max(1.0) as i32,
            (on_tile.height() * ppp).round().max(1.0) as i32,
        );
        let (tex, ink_box, digits, line) =
            clock_texture(ui.ctx(), &m.key.id(), &face, small, |rgb| screen.ink(rgb));
        let back = |ir: IRect| {
            Rect::from_min_size(
                on_tile.min + vec2(ir.x as f32 / ppp, ir.y as f32 / ppp),
                vec2(ir.w as f32 / ppp, ir.h as f32 / ppp),
            )
        };
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        if let Some(tex) = tex {
            p.image(tex.id(), back(ink_box), uv, Color32::WHITE);
        }
        // The cue marks above the digits, as on the screen.
        let cues = crate::app::marks::Cues {
            heads_up: app.settings.sounds.chime_at_warning,
            ending: app.settings.sounds.bells_at_zero,
        };
        let countdown = c.mode.counts_down();
        let marks = crate::app::marks::cue_icons(&face, countdown, cues);
        let at = seraphim_core::show::cue_marks(digits, small, marks.len());
        for (i, ((icon, [cr, cg, cb]), r)) in marks.into_iter().zip(at).enumerate() {
            // Over the one before: its silhouette in black first, hiding that one
            // there, as on the screen.
            if i > 0 {
                let grow = crate::app::marks::mark_grow((r.w as f32 / ppp) as i32);
                let g = grow as i32;
                let side = ((r.w.min(r.h) as f32 / ppp).round() as u32).max(1);
                if let Some(tex) = silhouette_texture(ui.ctx(), icon, side, grow) {
                    let gp = (g as f32 * ppp) as i32;
                    let at = back(IRect::new(r.x - gp, r.y - gp, r.w + 2 * gp, r.h + 2 * gp));
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    p.image(tex.id(), at, uv, ground);
                }
            }
            icon.paint(ui, back(r), ink([cr, cg, cb]));
        }
        if face.paused {
            message(
                ui,
                &p,
                &app.i18n.t("show-paused"),
                back(line),
                ink(face.band.rgb()),
            );
        } else if !screen.message.is_empty() {
            message(ui, &p, &screen.message, back(line), ink(face.band.rgb()));
        }
    } else if !screen.message.is_empty() {
        let area = screen
            .mask
            .map_or(IRect::new(0, 0, w as i32, h as i32), |mk| mk.visible(w, h));
        let line = seraphim_core::show::message_alone(area);
        message(
            ui,
            &p,
            &screen.message,
            map(line),
            ink(seraphim_core::show::MESSAGE_RGB),
        );
    }
    if let Some(mask) = screen.mask {
        let [mr, mg, mb] = screen.mask_rgb();
        for b in mask.bars(w, h) {
            p.rect_filled(map(b), CornerRadius::ZERO, Color32::from_rgb(mr, mg, mb));
        }
    }
}

/// How many clock pictures are kept per screen: its tile and the Show panel's preview.
const CLOCK_SIZES_KEPT: usize = 2;

/// One clock picture made for a tile: what it shows, the texture (none with nothing
/// drawn) and where it goes, and where its digits and message line are.
type ClockPicture = (String, Option<egui::TextureHandle>, IRect, IRect, IRect);

/// The clock drawn at `small` (a tile's own pixels) as a texture of just its ink (the
/// glyphs' box: no screen-sized see-through picture laid over the tile, which some GPUs
/// drew with a tint), where that box is, and where its digits and message line are.
///
/// Drawn again only when what it shows or its size changes. A screen keeps its last
/// [`CLOCK_SIZES_KEPT`] (its tile and the Show panel's preview), so a zoom leaves none
/// behind.
fn clock_texture(
    ctx: &egui::Context,
    screen: &str,
    face: &seraphim_core::show::Face,
    small: IRect,
    ink: impl Fn([u8; 3]) -> [u8; 3],
) -> (Option<egui::TextureHandle>, IRect, IRect, IRect) {
    let key = format!(
        "{}|{}|{}|{:?}|{:?}|{}|{}x{}",
        face.digits,
        face.plus,
        face.colon,
        face.band,
        ink(face.band.rgb()),
        face.laps.join(" "),
        small.w,
        small.h
    );
    let id = egui::Id::unique(("clock-tile", screen));
    let mut kept: Vec<ClockPicture> = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    if let Some(i) = kept.iter().position(|(k, ..)| *k == key) {
        let found = kept.remove(i);
        let out = (found.1.clone(), found.2, found.3, found.4);
        kept.insert(0, found);
        ctx.data_mut(|d| d.insert_temp(id, kept));
        return out;
    }
    let art = seraphim_core::show::clock_art(face, small).inked(ink);
    // The glyphs' box, inside the picture.
    let (mut x0, mut y0, mut x1, mut y1) = (small.w, small.h, 0, 0);
    for g in &art.glyphs {
        let r = g.mask.rect;
        x0 = x0.min(r.x.max(0));
        y0 = y0.min(r.y.max(0));
        x1 = x1.max(r.right().min(small.w));
        y1 = y1.max(r.bottom().min(small.h));
    }
    let ink = IRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0));
    let tex = (ink.w > 0 && ink.h > 0).then(|| {
        let (w, h) = (ink.w as usize, ink.h as usize);
        let mut px = vec![Color32::TRANSPARENT; w * h];
        for g in &art.glyphs {
            let r = g.mask.rect;
            let [cr, cg, cb] = g.rgb;
            for my in 0..r.h {
                for mx in 0..r.w {
                    let (x, y) = (r.x + mx - ink.x, r.y + my - ink.y);
                    let a = g.mask.alpha[(my * r.w + mx) as usize];
                    if a > 0 && (0..ink.w).contains(&x) && (0..ink.h).contains(&y) {
                        px[y as usize * w + x as usize] =
                            Color32::from_rgba_unmultiplied(cr, cg, cb, a);
                    }
                }
            }
        }
        let mut img = egui::ColorImage::new([w, h], px);
        // The clear texels round the digits: Iris Xe's driver turns all-clear blocks red.
        crate::icons::guard_transparent(&mut img);
        ctx.load_texture(
            format!("clock-tile-{screen}-{}x{}", small.w, small.h),
            img,
            egui::TextureOptions::LINEAR,
        )
    });
    kept.insert(0, (key, tex.clone(), ink, art.digits, art.message));
    kept.truncate(CLOCK_SIZES_KEPT);
    ctx.data_mut(|d| d.insert_temp(id, kept));
    (tex, ink, art.digits, art.message)
}

/// The clock's message on the tile, as the screen draws it: in the clock's colour, centred in its line at
/// most 80 % of the line's height, smaller when that's too wide.
fn message(ui: &Ui, p: &egui::Painter, text: &str, line: Rect, color: Color32) {
    let size = (line.height() * 0.8).max(1.0);
    let galley = |size: f32| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), color)
    };
    let mut g = galley(size);
    let room = line.width() * 0.95;
    if g.size().x > room {
        g = galley((size * room / g.size().x).max(1.0));
    }
    let at = line.center() - g.size() / 2.0;
    p.galley(at, g, color);
}

/// A screen's text colour as an egui colour.
fn tint([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A cue mark's silhouette ([`crate::app::marks::mark_silhouette`]) as a texture, made once per
/// icon and size.
fn silhouette_texture(
    ctx: &egui::Context,
    icon: crate::icons::Icon,
    side: u32,
    grow: u32,
) -> Option<egui::TextureHandle> {
    type Cache = std::collections::HashMap<(&'static str, u32, u32), egui::TextureHandle>;
    let id = egui::Id::unique("mark silhouettes");
    let key = (icon.name(), side, grow);
    if let Some(t) = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).get(&key).cloned()) {
        return Some(t);
    }
    let mut img = (*crate::app::marks::mark_silhouette(icon, side, grow)?).clone();
    crate::icons::guard_transparent(&mut img);
    let tex = ctx.load_texture(
        format!("mark silhouette {} {side} {grow}", icon.name()),
        img,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Cache>(id);
        // Old sizes' textures are let go (dropping a handle frees it).
        if cache.len() >= crate::app::marks::MARK_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, tex.clone());
    });
    Some(tex)
}
