//! The test-pattern swatch in the inspector header, and the pattern miniatures the
//! pattern window and the tiles draw (mockups 06i, 06j).
//!
//! The swatch is a sharp-cornered square showing what the screen shows (no outline): a
//! miniature of its pattern or picture, or its timer's icon, large. With nothing on the
//! screen, two thin corners inside it and no fill, as in the canvas's Show button. A click opens the
//! Show panel for that monitor.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::patterns::Pattern;

use crate::app::video_sync::InSync;
use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::theme;

/// A timer's icon on the swatch, as a share of its side: large enough to read at a
/// glance (the mockup's 21 of 26 px).
const TIMER_ICON_SHARE: f32 = 0.8;
/// The blank swatch's corners: how far in from its edges, and how long each arm, as
/// shares of its side (the canvas's Show button's glyph, drawn at the square's size).
const BLANK_INSET: f32 = 0.2;
const BLANK_ARM: f32 = 0.25;
/// How often the Sync swatch is drawn again: its hand moves smoothly enough, with little
/// redraw.
const SYNC_PREVIEW_FPS: f64 = 20.0;
/// The swatch's size in points is scaled by this before asking the ChArUco board for its
/// squares, which it works out in whole pixels.
const CHARUCO_SWATCH_SCALE: f32 = 1000.0;
/// The Noise miniature's texture side, in texels: one per physical pixel, repeated past
/// it. Wider than most miniatures, so the repeat is rarely in view; each new frame
/// uploads its square (a megabyte at 512).
const NOISE_TEXTURE: usize = 512;

/// Where a swatch is drawn: each its own widget, as two sharing an id would leave the
/// canvas's under its tile.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum SwatchAt {
    Canvas,
    Table,
    Widget,
}

impl SwatchAt {
    /// Over a tile's preview: no fill of its own, so the preview shows through.
    fn on_preview(self) -> bool {
        matches!(self, Self::Canvas | Self::Widget)
    }
}

/// The swatch button; opens the picker.
pub fn swatch(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    rect: Rect,
    place: SwatchAt,
    out: &mut Vec<Command>,
) {
    let active = app.pattern_on(&m.gdi_name);
    let resp = ui.interact(
        rect,
        egui::Id::unique(("pattern_swatch", place, &m.key)),
        Sense::click(),
    );
    // What the screen shows: its pattern; else its picture (or a video's icon), or the
    // timer's icon (a clock's or stopwatch's); else the blank square.
    let live = app
        .screen_id(&m.gdi_name)
        .map(|id| app.show.live(&id))
        .unwrap_or_default();
    let inner = rect.shrink(2.0);
    let sync = app.in_sync(&m.gdi_name);
    let showing = if active.is_some() {
        paint_preview(ui, inner, active);
        true
    } else if live.media.is_some() {
        if !place.on_preview() {
            ui.painter()
                .rect_filled(inner, CornerRadius::ZERO, Color32::BLACK);
        }
        let picture = app
            .screen_id(&m.gdi_name)
            .and_then(|id| app.media_shown(&id, &live, true).0);
        match picture {
            Some(img) => {
                let [w, h] = img.texture.size();
                let fit = (inner.width() / w.max(1) as f32).min(inner.height() / h.max(1) as f32);
                let at = Rect::from_center_size(inner.center(), vec2(w as f32, h as f32) * fit);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(img.texture.id(), at, uv, Color32::WHITE);
            }
            None => {
                let (icon, tint) = match sync {
                    InSync::With(_) => (crate::icons::Icon::NetworkTimeProtocol, theme::accent()),
                    _ => (crate::icons::Icon::Video, theme::TEXT),
                };
                icon.paint(
                    ui,
                    Rect::from_center_size(
                        inner.center(),
                        vec2(theme::ICON_SMALL, theme::ICON_SMALL),
                    ),
                    tint,
                );
            }
        }
        true
    } else if live.clock.is_some() || !live.message.is_empty() {
        if !place.on_preview() {
            ui.painter()
                .rect_filled(inner, CornerRadius::ZERO, Color32::BLACK);
        }
        let icon = match live.clock.map(|c| c.mode) {
            Some(seraphim_core::show::ClockMode::Clock) => crate::icons::Icon::Time,
            Some(seraphim_core::show::ClockMode::Stopwatch) => crate::icons::Icon::AlarmAdd,
            _ => crate::icons::Icon::Timer,
        };
        let side = rect.width() * TIMER_ICON_SHARE;
        icon.paint(
            ui,
            Rect::from_center_size(inner.center(), vec2(side, side)),
            Color32::WHITE,
        );
        true
    } else {
        paint_blank(ui, inner);
        false
    };
    // A plain line (no Preview or Live colour) whenever it shows something, so its
    // picture doesn't run into the tile; blank, only while hovered, so it reads as a
    // button.
    if showing || resp.hovered() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::TEXT2),
            StrokeKind::Inside,
        );
    }
    let mut tip = match active {
        Some(p) => app.i18n.t_args(
            "pattern-on-tip",
            &[(
                "name",
                app.folders
                    .extra_label(p)
                    .unwrap_or_else(|| app.i18n.t(p.text_id()))
                    .into(),
            )],
        ),
        None if showing => app.i18n.t("show-square-tip"),
        None => app.i18n.t("pattern-tip"),
    };
    match &sync {
        InSync::No => {}
        InSync::With(displays) => {
            let displays: Vec<String> = displays.iter().map(u32::to_string).collect();
            let with = app.i18n.t_args(
                "sync-videos-with",
                &[("displays", displays.join(", ").into())],
            );
            tip = format!("{tip}\n{with}");
        }
        InSync::Not(why) => tip = format!("{tip}\n{}", app.i18n.t(why)),
    }
    // Something held in Preview for this screen: said in the tip.
    if let Some(what) = waiting_list(app, m) {
        tip = format!("{tip}\n{what}");
    }
    // Held: everything waiting in Preview on this screen goes (Live stays). The release
    // that ends the hold doesn't also open the panel.
    let held_id = resp.id.with("held_cleared");
    let waits = app
        .screen_id(&m.gdi_name)
        .is_some_and(|id| app.show.screen(&id).holds_in_preview());
    if waits && crate::widgets::long_press(ui, &resp, rect) {
        out.push(Command::Screen(
            m.gdi_name.clone(),
            ScreenEdit::ClearPreview,
        ));
        ui.ctx().data_mut(|d| d.insert_temp(held_id, true));
    }
    let resp = resp
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let after_hold = ui.input(|i| i.pointer.any_released())
        && ui
            .ctx()
            .data_mut(|d| d.remove_temp::<bool>(held_id))
            .is_some();
    // The pattern window, for this monitor.
    if resp.clicked() && !after_hold {
        out.push(Command::OpenPatternWindow(Some(m.key.clone())));
    }
}

/// "Waiting on Stage: Pattern, Media" for the sections of `m`'s screen held on Stage with
/// something in them; `None` when nothing waits.
pub fn waiting_list(app: &SeraphimApp, m: &Monitor) -> Option<String> {
    use seraphim_core::show::Section;
    let s = app.show.screen(&m.key.id());
    let names: Vec<String> = Section::ALL
        .into_iter()
        .filter(|x| s.staged.get(*x) && s.has(*x))
        .map(|x| {
            app.i18n.t(match x {
                Section::Timer => "pw-clock",
                Section::Media => "pw-media",
                Section::Mask => "pw-masks",
                Section::Pattern => "pw-patterns",
            })
        })
        .collect();
    (!names.is_empty()).then(|| {
        app.i18n
            .t_args("show-waiting-tip", &[("what", names.join(", ").into())])
    })
}

/// A picker tile: preview above, name below.
///
/// A pattern chosen shows whether it's on the screen or waiting (`mark`); OFF chosen is
/// plain accent.
/// Room under a pattern tile's picture for its name, px.
const TILE_LABEL_H: f32 = 22.0;
/// The speaker before a sounding pattern's name: as tall as the name's letters.
const TILE_SOUND_ICON: f32 = 12.0;
/// Between that speaker and the name.
const TILE_SOUND_GAP: f32 = 4.0;

pub(crate) fn tile(
    ui: &mut Ui,
    p: Option<Pattern>,
    label: &str,
    selected: bool,
    mark: crate::widgets::LiveMark,
    width: f32,
) -> egui::Response {
    let preview_h = width * 9.0 / 16.0;
    let (r, resp) = ui.allocate_exact_size(vec2(width, preview_h + TILE_LABEL_H), Sense::click());
    let preview = Rect::from_min_size(r.min, vec2(width, preview_h));
    paint_preview(ui, preview, p);
    if selected {
        let mark = if p.is_some() {
            mark
        } else {
            crate::widgets::LiveMark::None
        };
        // Inside: outside, the first column's outline is cut by the panel's edge.
        crate::widgets::chosen_outline(ui, preview, mark, StrokeKind::Inside, 0);
    } else {
        let border = if resp.hovered() {
            theme::TEXT2
        } else {
            theme::LINE2
        };
        ui.painter().rect_stroke(
            preview,
            CornerRadius::ZERO,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    }
    // A pattern with a sound has a speaker before its name, the two centred together.
    let speaker = p.is_some_and(Pattern::sounds);
    let lead = if speaker {
        TILE_SOUND_ICON + TILE_SOUND_GAP
    } else {
        0.0
    };
    let g = crate::widgets::truncated(
        ui,
        label,
        egui::FontId::proportional(11.0),
        theme::TEXT2,
        r.width() - lead,
    );
    let left = r.center().x - (lead + g.size().x) / 2.0;
    let top = preview.bottom() + 5.0;
    if speaker {
        crate::icons::Icon::VolumeUp.paint(
            ui,
            Rect::from_min_size(
                pos2(left, top + (g.size().y - TILE_SOUND_ICON) / 2.0),
                vec2(TILE_SOUND_ICON, TILE_SOUND_ICON),
            ),
            theme::TEXT2,
        );
    }
    ui.painter().galley(pos2(left + lead, top), g, theme::TEXT2);
    resp
}

/// The swatch with nothing on its screen: no fill (the canvas's, the Inspector's or the
/// table's ground shows through, so it all but disappears), with two thin right-angle
/// corners, top right and bottom left.
fn paint_blank(ui: &Ui, r: Rect) {
    let p = ui.painter_at(r);
    let ppp = ui.ctx().pixels_per_point();
    // One physical pixel, on the pixel grid's centres so it stays sharp.
    let s = Stroke::new(1.0 / ppp, theme::TEXT3);
    let snap = |v: f32| ((v * ppp).floor() + 0.5) / ppp;
    let (inset, arm) = (r.width() * BLANK_INSET, r.width() * BLANK_ARM);
    let (l, t) = (snap(r.left() + inset), snap(r.top() + inset));
    let (rt, b) = (snap(r.right() - inset), snap(r.bottom() - inset));
    p.line(vec![pos2(rt - arm, t), pos2(rt, t), pos2(rt, t + arm)], s);
    p.line(vec![pos2(l, b - arm), pos2(l, b), pos2(l + arm, b)], s);
}

/// Where the pattern files' previews are kept (egui temp data, by pattern name), made by
/// the app when the files change.
pub const FILE_PREVIEWS_KEY: &str = "pattern_file_previews";

/// Draws a miniature of a pattern (or the crossed "none" square) in `r`: a pattern kept
/// as a file from its file, so a replaced one shows as it is (black with no file).
pub fn paint_preview(ui: &Ui, r: Rect, p: Option<Pattern>) {
    let painter = ui.painter_at(r);
    type Previews = std::sync::Arc<std::collections::HashMap<Pattern, Vec<TextureHandle>>>;
    let files: Option<Previews> = ui
        .ctx()
        .data(|d| d.get_temp(egui::Id::unique(FILE_PREVIEWS_KEY)));
    // The smallest of its copies still as wide as the tile's pixels.
    let wide = r.width() * ui.pixels_per_point();
    let level = |levels: &Vec<TextureHandle>| {
        levels
            .iter()
            .rev()
            .find(|t| t.size()[0] as f32 >= wide)
            .or_else(|| levels.first())
            .cloned()
    };
    if let Some(tex) = p.and_then(|p| level(files.as_ref()?.get(&p)?)) {
        painter.image(
            tex.id(),
            r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    let solid = |c: Color32| {
        painter.rect_filled(r, CornerRadius::ZERO, c);
    };
    match p {
        // As thin as the tile's border, and its colour. The empty media places are drawn
        // the same.
        None => {
            solid(theme::BG);
            let s = Stroke::new(1.0, theme::LINE2);
            painter.line_segment([r.left_top(), r.right_bottom()], s);
            painter.line_segment([r.right_top(), r.left_bottom()], s);
        }
        // A pattern kept as a file, with no file to draw it from: black, as on screen.
        Some(
            Pattern::Grid
            | Pattern::ColorBars
            | Pattern::White
            | Pattern::Black
            | Pattern::Gray50
            | Pattern::Extra(_),
        ) => {
            solid(Color32::BLACK);
        }
        // Moving, at the screen's own scale: a dot a pixel, a new frame as often as the
        // screen draws one.
        Some(Pattern::Noise) => paint_noise(ui, &painter, r),
        Some(Pattern::Charuco) => {
            // The board as the screen has it (the same squares at this shape, scaled up
            // for their whole pixels): black squares, and a black square for each white
            // one's marker (its bits too small to show).
            use seraphim_core::charuco::{Block, Layout, MODULES};
            solid(Color32::WHITE);
            let k = CHARUCO_SWATCH_SCALE;
            let l = Layout::of((r.width() * k) as u32, (r.height() * k) as u32, Block::ALL);
            let p = painter.with_clip_rect(r);
            let side = l.side as f32 / k;
            let marker = (l.module * MODULES) as f32 / k;
            for row in 0..l.rows {
                for col in 0..l.cols {
                    let (at, size) = if Layout::black(row, col) {
                        let x = l.x as f32 + (col * l.side) as f32;
                        let y = l.y as f32 + (row * l.side) as f32;
                        ((x, y), side)
                    } else {
                        let (x, y) = l.marker_at(row, col);
                        ((x as f32, y as f32), marker)
                    };
                    let at = Rect::from_min_size(
                        pos2(r.left() + at.0 / k, r.top() + at.1 / k),
                        vec2(size, size),
                    );
                    p.rect_filled(at, CornerRadius::ZERO, Color32::BLACK);
                }
            }
        }
        Some(Pattern::Sync) => {
            // The dial with its hand turning once a second and the flash at 0, as on the
            // screen.
            let time = ui.input(|i| i.time);
            // Moving only while in view.
            if ui.is_rect_visible(r) {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(
                        1.0 / SYNC_PREVIEW_FPS,
                    ));
            }
            solid(Color32::BLACK);
            painter.rect_stroke(
                r,
                CornerRadius::ZERO,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Inside,
            );
            let c = r.center();
            let rad = r.width().min(r.height()) * 0.36;
            let turn = time.fract() as f32;
            if turn < seraphim_core::patterns::sync::FLASH_SECS as f32 * 2.0 {
                painter.circle_filled(c, rad * 0.3, Color32::WHITE);
            }
            painter.circle_stroke(c, rad, Stroke::new(1.0, Color32::WHITE));
            let a = turn * std::f32::consts::TAU;
            let dir = vec2(a.sin(), -a.cos());
            painter.line_segment(
                [c + dir * rad * 0.4, c + dir * rad * 0.85],
                Stroke::new(1.5, Color32::WHITE),
            );
        }
    }
}

/// Draws Noise in `r` as the screen shows it: black and white dots, one per physical
/// pixel, a new frame each [`seraphim_core::patterns::NOISE_FRAME`]. Every miniature
/// shares one texture, made again only when the frame changes, laid on the window's pixel
/// grid so neighbouring miniatures show different dots.
fn paint_noise(ui: &Ui, painter: &egui::Painter, r: Rect) {
    use seraphim_core::patterns::{NOISE_FRAME, noise, noise_seed};
    // Out of view (scrolled off, or under another panel): no frames made, no repaints.
    if !ui.is_rect_visible(r) {
        return;
    }
    let options = egui::TextureOptions {
        wrap_mode: egui::TextureWrapMode::Repeat,
        ..egui::TextureOptions::NEAREST
    };
    let ctx = ui.ctx();
    let frame = (ui.input(|i| i.time) / NOISE_FRAME.as_secs_f64()) as u64;
    let id = egui::Id::unique("noise preview");
    let kept: Option<(u64, TextureHandle)> = ctx.data(|d| d.get_temp(id));
    let tex = match kept {
        Some((drawn, tex)) if drawn == frame => tex,
        kept => {
            let mut px = vec![0u8; NOISE_TEXTURE * NOISE_TEXTURE * 4];
            noise(&mut px, noise_seed(frame));
            // Only black and white, opaque: the BGRA bytes read the same as RGBA.
            let img = egui::ColorImage::from_rgba_unmultiplied([NOISE_TEXTURE; 2], &px);
            let tex = match kept {
                Some((_, mut tex)) => {
                    tex.set(img, options);
                    tex
                }
                None => ctx.load_texture("noise preview", img, options),
            };
            ctx.data_mut(|d| d.insert_temp(id, (frame, tex.clone())));
            tex
        }
    };
    ctx.request_repaint_after(NOISE_FRAME);
    let texels = ctx.pixels_per_point() / NOISE_TEXTURE as f32;
    let uv = Rect::from_min_max(
        pos2(r.left() * texels, r.top() * texels),
        pos2(r.right() * texels, r.bottom() * texels),
    );
    painter.image(tex.id(), r, uv, Color32::WHITE);
}
