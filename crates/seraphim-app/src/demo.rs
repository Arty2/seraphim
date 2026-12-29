//! `seraphim --demo`: made-up monitors (`seraphim_core::demo`), audio and DDC/CI values,
//! and drawn desktops instead of live previews, so the whole UI can be seen without the
//! hardware. Nothing reads or changes the real displays, audio or shortcuts; settings go
//! to a throwaway folder.
//!
//! `--screenshots <dir>` also walks through the main views, saves a PNG of each from
//! inside the app (egui's screenshot command, no screen capture), and quits. With
//! `--scene <name>` (as `15-show-preview`) it saves only that one: the scenes before it
//! still set up what it shows, uncaptured. CI runs it for the README's picture.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use egui::{Color32, ColorImage, Context, TextureOptions};
use seraphim_core::demo::{OFF_AT_START, SPEAKER};
use seraphim_core::join::{Span, join_of, span};
use seraphim_core::model::{IRect, Monitor, MonitorKey, Rotation};
use seraphim_core::pjlink::Power;
use seraphim_core::remote::devices::Role;
use seraphim_core::settings::{CanvasUnits, InspectorTab, SettingsSection, View};
use seraphim_core::show::{ClockMode, Section};

use crate::app::remote::Ask;
use crate::app::virtuals::Edit;
use crate::app::{Command, SeraphimApp};

/// What `--demo` was asked for.
pub struct DemoRun {
    pub screenshots: Option<PathBuf>,
    /// `--scene <name>`: save only this scene.
    pub scene: Option<String>,
}

/// Puts the demo data in place, and starts the screenshot walk if asked.
pub fn load(app: &mut SeraphimApp, ctx: &Context) {
    let monitors = seraphim_core::demo::monitors();
    let audio = seraphim_core::demo::audio(&monitors);
    let ddc = seraphim_core::demo::ddc(&monitors).into_iter().collect();
    app.windows = windows(&monitors);
    app.joins = seraphim_core::demo::joins(&monitors);
    for m in &monitors {
        let prefs = app.settings.monitors.entry(m.key.id()).or_default();
        prefs.nickname.clone_from(&m.nickname);
    }
    app.set_demo_state(monitors, audio, ddc);
    app.open_show_at_start();
    app.show.virtual_screens = seraphim_core::demo::remote_screens(app.monitors()).into();
    app.remote.make_up(app.settings.remote.port);
    // The audience sees both projectors.
    let projectors = app.monitors().iter().filter(|m| matches!(m.number, 2 | 3));
    let projectors: Vec<String> = projectors.map(|m| m.key.id()).collect();
    for id in &projectors {
        app.show.set_audience(id, true);
    }
    let hall = seraphim_core::profiles::Profile::from_current(HALL, app.monitors());
    let mut hall = hall.with_joins(&app.joins);
    hall.displays
        .extend(seraphim_core::demo::backstage(app.monitors()));
    if app.store_profile(hall) {
        app.settings.ui.profile = HALL.to_owned();
    }
    load_media(app, ctx);
    speaker_timer(app, ctx);
    // One projector is off, with Power On on its tile; the screenshots start with it on.
    if let Some(key) = second_projector(app) {
        app.link_projector(&key, PROJECTOR_OFF_AT);
    }
    let shots = (app.startup.demo.as_ref()).is_some_and(|d| d.screenshots.is_some());
    let power = if shots { Power::On } else { Power::Standby };
    app.set_projector_status(PROJECTOR_OFF_AT, projector(power));
    redraw(app, ctx);
    let walk = app
        .startup
        .demo
        .as_ref()
        .and_then(|d| Some((d.screenshots.clone()?, d.scene.clone())));
    if let Some((dir, only)) = walk {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::error!("screenshots folder {}: {e}", dir.display());
        }
        if let Some(name) = only.as_deref()
            && !SCENES.iter().any(|(n, _)| *n == name)
        {
            tracing::error!("no scene called {name}; saving none");
        }
        app.shots = Some(Shots::new(dir, only));
    }
    tracing::info!("demo mode");
}

/// The setup the demo starts with: a display of it isn't connected.
const HALL: &str = "Hall";

/// What the demo's projectors say about themselves.
pub fn projector(power: Power) -> seraphim_core::projector::Status {
    seraphim_core::projector::Status {
        power: Some(power),
        heard: Some(std::time::Instant::now()),
        report: Some(seraphim_core::projector::Report {
            class: "2".into(),
            maker: "EPSON".into(),
            product: "EB-PU1008B".into(),
            name: "HALL".into(),
            serial: "20485".into(),
            hours: Some(1284),
            health: None,
        }),
        ..Default::default()
    }
}

/// The addresses the projectors are at: the left one, linked in the screenshots, and the
/// right one, off when the demo starts.
const PROJECTOR_AT: &str = "192.168.1.40";
const PROJECTOR_OFF_AT: &str = "192.168.1.41";

/// The key of the demo's first projector.
fn projector_key(app: &SeraphimApp) -> Option<MonitorKey> {
    app.monitors()
        .iter()
        .find(|m| seraphim_core::projector::may_be_epson(m))
        .map(|m| m.key.clone())
}

/// The key of the one that's off at the start.
fn second_projector(app: &SeraphimApp) -> Option<MonitorKey> {
    app.monitors()
        .iter()
        .find(|m| m.number == OFF_AT_START)
        .map(|m| m.key.clone())
}

/// The kinds of made-up windows, each drawn as that sort of app would look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Browser,
    CodeEditor,
    Slides,
    Explorer,
    MediaPlayer,
    Seraphim,
}

impl Kind {
    /// Those with windows, by which a window's handle says its kind ([`Kind::from_hwnd`]).
    ///
    /// Seraphim isn't one: its own window is marked on the primary monitor's tile
    /// ([`self_rect`]), as on a live preview.
    const ALL: [Kind; 5] = [
        Kind::Browser,
        Kind::MediaPlayer,
        Kind::Slides,
        Kind::CodeEditor,
        Kind::Explorer,
    ];

    fn title(self) -> &'static str {
        match self {
            Kind::Browser => "Rehearsal schedule - Browser",
            Kind::CodeEditor => "seraphim.show.toml - Code",
            Kind::Slides => "Opening night.pptx - PowerPoint",
            Kind::Explorer => "Show files - File Explorer",
            Kind::MediaPlayer => "Burrow.mp4 - Media Player",
            Kind::Seraphim => "Seraphim",
        }
    }

    fn exe(self) -> &'static str {
        match self {
            Kind::Browser => "msedge.exe",
            Kind::CodeEditor => "code.exe",
            Kind::Slides => "powerpnt.exe",
            Kind::Explorer => "explorer.exe",
            Kind::MediaPlayer => "microsoft.media.player.exe",
            Kind::Seraphim => "seraphim.exe",
        }
    }

    /// Its taskbar icon's colour.
    fn colour(self) -> [u8; 3] {
        match self {
            Kind::Browser => [0x1b, 0x9d, 0xe2],
            Kind::CodeEditor => [0x23, 0x7c, 0xc4],
            Kind::Slides => [0xc4, 0x3e, 0x1c],
            Kind::Explorer => [0xf6, 0xc3, 0x43],
            Kind::MediaPlayer => [0xf2, 0x6b, 0x3a],
            Kind::Seraphim => [0x2b, 0x2b, 0x2b],
        }
    }

    fn from_hwnd(hwnd: isize) -> Kind {
        Kind::ALL[(hwnd as usize / WINDOW_STRIDE) % Kind::ALL.len()]
    }
}

/// Where Seraphim's own window stands in demo mode: the middle of the primary monitor,
/// over its windows, so its tile shows the marker a live preview would.
pub fn self_rect(monitors: &[Monitor]) -> Option<IRect> {
    let m = monitors.iter().find(|m| m.primary)?;
    let r = m.rect;
    let (w, h) = (r.w * SELF_SHARE.0 / 100, r.h * SELF_SHARE.1 / 100);
    Some(IRect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h))
}

/// Seraphim's demo window, percent of the primary monitor's width and height.
const SELF_SHARE: (i32, i32) = (46, 56);

/// Made-up window handles carry their kind: handle / this, round the kinds.
const WINDOW_STRIDE: usize = 100;

/// The windows on monitor `number`, the front one first: each its kind, and its left, top,
/// right and bottom as shares of the screen.
///
/// The operator's has the video player, the code editor and File Explorer; the left projector the slides
/// and a browser, clear of the strip it shares with the right one, which has none.
fn windows_on(number: u32) -> &'static [(Kind, [f32; 4])] {
    match number {
        1 => &[
            (Kind::MediaPlayer, [0.50, 0.34, 0.96, 0.90]),
            (Kind::CodeEditor, [0.07, 0.24, 0.56, 0.88]),
            (Kind::Explorer, [0.40, 0.05, 0.86, 0.56]),
        ],
        2 => &[
            (Kind::Slides, [0.32, 0.20, 0.88, 0.86]),
            (Kind::Browser, [0.05, 0.08, 0.52, 0.72]),
        ],
        _ => &[],
    }
}

/// The drawn desktops' windows, as Interactive mode sees them (front ones first).
fn windows(monitors: &[Monitor]) -> Vec<seraphim_win::winlist::TopWindow> {
    let mut out = Vec::new();
    for m in monitors {
        for &(kind, [x0, y0, x1, y1]) in windows_on(m.number) {
            let k = Kind::ALL.iter().position(|a| *a == kind).unwrap_or(0);
            let r = &m.rect;
            let at = |share: f32, len: i32| (share * len as f32) as i32;
            out.push(seraphim_win::winlist::TopWindow {
                // Unique, and its kind recoverable ([`Kind::from_hwnd`]).
                hwnd: (k * WINDOW_STRIDE + m.number as usize) as isize,
                title: kind.title().to_owned(),
                rect: IRect::new(
                    r.x + at(x0, r.w),
                    r.y + at(y0, r.h),
                    at(x1 - x0, r.w),
                    at(y1 - y0, r.h),
                ),
                maximized: false,
                elevated: false,
                exe: kind.exe().to_owned(),
                topmost: false,
            });
        }
    }
    out
}

/// Whether made-up window `hwnd` fills the whole screen when maximized: the video player.
pub fn goes_full_screen(hwnd: isize) -> bool {
    Kind::from_hwnd(hwnd) == Kind::MediaPlayer
}

/// Where made-up window `hwnd` goes when maximized on `screen`: all of it but the taskbar
/// along the bottom, or for the video player all of it, full screen.
pub fn maximized_area(hwnd: isize, screen: IRect) -> IRect {
    if goes_full_screen(hwnd) {
        return screen;
    }
    // The taskbar is drawn TASKBAR_H tall on a desktop drawn DESKTOP_W wide.
    let bar = (TASKBAR_H as f32 * screen.w as f32 / DESKTOP_W as f32).round() as i32;
    IRect::new(screen.x, screen.y, screen.w, (screen.h - bar).max(1))
}

/// How wide each made-up desktop is drawn, pixels; its height follows the screen's shape.
const DESKTOP_W: i32 = 640;

/// Draws every made-up desktop again with its windows where they are now, after one was
/// moved, sent, brought here or focused: the previews then match the window outlines.
pub fn redraw(app: &mut SeraphimApp, ctx: &Context) {
    draw(app, ctx, false);
}

/// Shows the video player's next picture when it's due, and only draws the desktops it's
/// on again.
pub fn play(app: &mut SeraphimApp, ctx: &Context) {
    let playing = app.windows.iter().any(|w| goes_full_screen(w.hwnd));
    // The screenshots' film stands still, so each run saves the same.
    if !playing || app.shots.is_some() || app.video_paused {
        return;
    }
    let ms = ctx.input(|i| i.time * 1000.0) as u64;
    let next = (ms / FILM_MS) as usize % FILM_FRAMES;
    if next != app.demo_film {
        app.demo_film = next;
        draw(app, ctx, true);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(FILM_MS - ms % FILM_MS));
}

/// Draws the made-up desktops, or with `film_only` those the video player is on: a joined
/// pair's together, and the copies of it.
fn draw(app: &mut SeraphimApp, ctx: &Context, film_only: bool) {
    let monitors: Vec<Monitor> = app
        .monitors()
        .iter()
        .filter(|m| m.mirror_of.is_none())
        .cloned()
        .collect();
    let me = self_rect(&monitors);
    app.self_rect = me;
    let has_film = |r: IRect| {
        app.windows
            .iter()
            .any(|w| goes_full_screen(w.hwnd) && w.rect.overlaps(&r))
    };
    // What the audience sees: the joined projectors, or once split the left one alone.
    let hall = monitors.iter().find(|m| m.number == 2);
    let pair = hall.and_then(|m| span(join_of(&app.joins, &m.key)?, &monitors));
    let hall_film = match &pair {
        Some(p) => has_film(p.desktop),
        None => hall.is_some_and(|m| has_film(m.rect)),
    };
    let in_pair = |m: &Monitor| pair.as_ref().is_some_and(|p| p.slice(&m.key).is_some());
    let film = app.demo_film;
    let mut images: Vec<(&Monitor, ColorImage)> = Vec::with_capacity(monitors.len());
    for m in &monitors {
        let copies_hall = m.number == SPEAKER && hall.is_some();
        let due = has_film(m.rect) || (hall_film && (copies_hall || in_pair(m)));
        if !copies_hall && (!film_only || due) {
            images.push((m, desktop(m, &app.windows, film, None)));
        }
    }
    let at = |images: &[(&Monitor, ColorImage)], p: &Span, n: usize| {
        images.iter().position(|(m, _)| m.key == p.slices[n].0)
    };
    // Each joined pair with its desktop carried across: the following one moved over.
    for j in app.joins.iter().filter(|j| j.desktop) {
        if let Some(p) = span(j, &monitors)
            && let Some((lead, follow)) = at(&images, &p, 0).zip(at(&images, &p, 1))
            && let Some(shown) = moved_over(&p, &images[lead].1, &images[follow].1)
        {
            images[follow].1 = shown;
        }
    }
    let whole = match &pair {
        Some(p) => at(&images, p, 0)
            .zip(at(&images, p, 1))
            .map(|(a, b)| whole_picture(p, &images[a].1, &images[b].1)),
        None => images
            .iter()
            .find(|(o, _)| o.number == 2)
            .map(|(_, i)| i.clone()),
    };
    for m in monitors.iter().filter(|m| m.number == SPEAKER) {
        if film_only && !hall_film && !has_film(m.rect) {
            continue;
        }
        images.push((m, desktop(m, &app.windows, film, whole.as_ref())));
    }
    for (m, image) in images {
        // Light or dark under Seraphim's window there, so its marker stands out.
        if let Some(w) = me.and_then(|w| crate::previews::intersect(w, m.rect)) {
            app.previews
                .set_light_under_self(&m.gdi_name, light_under(&image, m, w));
        }
        let tex = ctx.load_texture(
            format!("demo {}", m.gdi_name),
            image,
            TextureOptions::LINEAR,
        );
        app.previews.set_still(&m.gdi_name, tex);
    }
}

/// `r`, in pixels of a screen `screen` wide, on its desktop drawn `drawn` wide.
fn drawn_rect(r: IRect, screen: i32, drawn: usize) -> [i32; 4] {
    let k = drawn as f32 / screen.max(1) as f32;
    [r.x, r.y, r.right(), r.bottom()].map(|v| (v as f32 * k).round() as i32)
}

/// Puts the part `from` of `src` on `to` at `at`; nothing goes past either's edges.
fn put(to: &mut ColorImage, at: [i32; 2], src: &ColorImage, from: [i32; 4]) {
    let inside = |v: i32, len: usize| usize::try_from(v).ok().filter(|v| *v < len);
    for y in from[1]..from[3] {
        for x in from[0]..from[2] {
            let (dx, dy) = (at[0] + x - from[0], at[1] + y - from[1]);
            if let Some((sx, sy)) = inside(x, src.size[0]).zip(inside(y, src.size[1]))
                && let Some((dx, dy)) = inside(dx, to.size[0]).zip(inside(dy, to.size[1]))
            {
                to.pixels[dy * to.size[0] + dx] = src.pixels[sy * src.size[0] + sx];
            }
        }
    }
}

/// The following screen of a pair as Overlap Desktop shows it
/// ([`Span::desktop_copies`]); `None` for a plain join.
fn moved_over(p: &Span, lead: &ColorImage, follow: &ColorImage) -> Option<ColorImage> {
    let [(strip, strip_to), (rest, rest_to)] = p.desktop_copies()?;
    let (lead_w, follow_w) = (p.slices[0].1.w, p.slices[1].1.w);
    let mut out = ColorImage::filled(follow.size, Color32::BLACK);
    for (src, from, to, w) in [
        (lead, strip, strip_to, lead_w),
        (follow, rest, rest_to, follow_w),
    ] {
        let from = drawn_rect(from, w, src.size[0]);
        let to = drawn_rect(to, follow_w, follow.size[0]);
        put(&mut out, [to[0], to[1]], src, from);
    }
    Some(out)
}

/// A pair's picture in one, from its two screens' (the following one's on top at the seam).
fn whole_picture(p: &Span, lead: &ColorImage, follow: &ColorImage) -> ColorImage {
    let w = p.slices[0].1.w;
    let [.., right, bottom] = drawn_rect(
        IRect::new(0, 0, p.width as i32, p.height as i32),
        w,
        lead.size[0],
    );
    let mut out = ColorImage::filled([right as usize, bottom as usize], Color32::BLACK);
    let at = drawn_rect(p.slices[1].1, w, lead.size[0]);
    let all = |i: &ColorImage| [0, 0, i.size[0] as i32, i.size[1] as i32];
    put(&mut out, [0, 0], lead, all(lead));
    put(&mut out, [at[0], at[1]], follow, all(follow));
    out
}

/// Whether a drawn desktop is light, on average, under `w` (desktop pixels).
fn light_under(img: &ColorImage, m: &Monitor, w: IRect) -> bool {
    let [iw, ih] = img.size;
    let sx = iw as f32 / m.rect.w.max(1) as f32;
    let sy = ih as f32 / m.rect.h.max(1) as f32;
    let x0 = ((w.x - m.rect.x) as f32 * sx) as usize;
    let y0 = ((w.y - m.rect.y) as f32 * sy) as usize;
    let x1 = (((w.right() - m.rect.x) as f32 * sx) as usize).min(iw);
    let y1 = (((w.bottom() - m.rect.y) as f32 * sy) as usize).min(ih);
    let (mut sum, mut n) = (0u64, 0u64);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.pixels[y * iw + x];
            sum += (u64::from(p.r()) * 3 + u64::from(p.g()) * 6 + u64::from(p.b())) / 10;
            n += 1;
        }
    }
    n > 0 && sum as f32 / n as f32 / f32::from(u8::MAX) > crate::previews::LIGHT_UNDER_SELF
}

/// Colours of the made-up desktops, after Windows 11's light theme.
mod win11 {
    /// The wallpaper, petrol blue: the same on every monitor, as Windows extends it.
    pub const WALLPAPER: [u8; 3] = [0x2d, 0x5f, 0x5d];
    /// The taskbar (Mica, light) and its top line.
    pub const TASKBAR: [u8; 3] = [0xee, 0xf1, 0xf6];
    pub const TASKBAR_LINE: [u8; 3] = [0xd4, 0xd8, 0xde];
    /// A window's frame, title bar (front and behind) and page.
    pub const FRAME: [u8; 3] = [0xa8, 0xad, 0xb4];
    pub const TITLE_FRONT: [u8; 3] = [0xf3, 0xf3, 0xf3];
    pub const TITLE_BACK: [u8; 3] = [0xe6, 0xe6, 0xe6];
    pub const PAGE: [u8; 3] = [0xff, 0xff, 0xff];
    /// Glyphs (caption buttons, text lines) and quieter ones.
    pub const INK: [u8; 3] = [0x1f, 0x1f, 0x1f];
    pub const INK_SOFT: [u8; 3] = [0x9a, 0x9a, 0x9a];
    /// Windows' accent blue.
    pub const ACCENT: [u8; 3] = [0x00, 0x67, 0xc0];
}

/// A made-up desktop's pixels, drawn in rectangles; everything outside is cut off.
struct Canvas {
    w: i32,
    h: i32,
    px: Vec<Color32>,
    /// While a window is drawn: its rectangle, which nothing it draws goes past.
    clip: Option<[i32; 4]>,
}

impl Canvas {
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
        let colour = Color32::from_rgb(c[0], c[1], c[2]);
        let [cx0, cy0, cx1, cy1] = self.clip.unwrap_or([0, 0, self.w, self.h]);
        let (x0, y0) = (x0.max(cx0).max(0), y0.max(cy0).max(0));
        let (x1, y1) = (x1.min(cx1).min(self.w), y1.min(cy1).min(self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                self.px[(y * self.w + x) as usize] = colour;
            }
        }
    }

    /// `img` as large as fits, in the middle, on black; each pixel the mean of those it
    /// covers.
    fn fit(&mut self, img: &ColorImage) {
        let [iw, ih] = img.size.map(|v| v.max(1) as i32);
        let k = (self.w as f32 / iw as f32).min(self.h as f32 / ih as f32);
        let (w, h) = ((iw as f32 * k) as i32, (ih as f32 * k) as i32);
        let (ox, oy) = ((self.w - w) / 2, (self.h - h) / 2);
        self.fill(0, 0, self.w, self.h, [0, 0, 0]);
        let span = |v: i32, to: i32, from: i32| {
            let start = v * from / to;
            start..((v + 1) * from / to).clamp(start + 1, from.max(start + 1))
        };
        for y in 0..h {
            for x in 0..w {
                let (mut sum, mut n) = ([0u32; 3], 0u32);
                for sy in span(y, h, ih) {
                    for sx in span(x, w, iw) {
                        let p = img.pixels[(sy * iw + sx) as usize];
                        for (s, v) in sum.iter_mut().zip([p.r(), p.g(), p.b()]) {
                            *s += u32::from(v);
                        }
                        n += 1;
                    }
                }
                let [r, g, b] = sum.map(|s| (s / n.max(1)) as u8);
                self.px[((oy + y) * self.w + ox + x) as usize] = Color32::from_rgb(r, g, b);
            }
        }
    }

    /// A 1 px outline.
    fn frame(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
        self.fill(x0, y0, x1, y0 + 1, c);
        self.fill(x0, y1 - 1, x1, y1, c);
        self.fill(x0, y0, x0 + 1, y1, c);
        self.fill(x1 - 1, y0, x1, y1, c);
    }

    /// A white glyph (an SVG icon drawn at `side`), tinted `c`, centred at (`cx`, `cy`).
    fn glyph(&mut self, svg: &str, cx: i32, cy: i32, side: u32, c: [u8; 3]) {
        let Ok(img) = egui_extras::image::load_svg_bytes_with_size(
            svg.as_bytes(),
            egui::SizeHint::Size {
                width: side,
                height: side,
                maintain_aspect_ratio: true,
            },
            &crate::media::svg_options(),
        ) else {
            return;
        };
        let [gw, gh] = img.size;
        let (ox, oy) = (cx - gw as i32 / 2, cy - gh as i32 / 2);
        for (i, p) in img.pixels.iter().enumerate() {
            let (x, y) = (ox + (i % gw) as i32, oy + (i / gw) as i32);
            if x < 0 || y < 0 || x >= self.w || y >= self.h {
                continue;
            }
            let a = u16::from(p.a());
            if a == 0 {
                continue;
            }
            let d = &mut self.px[(y * self.w + x) as usize];
            let mix = |under: u8, over: u8| {
                ((u16::from(under) * (255 - a) + u16::from(over) * a) / 255) as u8
            };
            *d = Color32::from_rgb(mix(d.r(), c[0]), mix(d.g(), c[1]), mix(d.b(), c[2]));
        }
    }
}

/// A made-up desktop after Windows 11: a solid wallpaper, its windows (`windows` is
/// front first, in desktop pixels), each drawn as its kind of app, and the taskbar. The
/// video player shows picture `film`. With `copy`, that picture fills it instead of the
/// wallpaper and the taskbar.
fn desktop(
    m: &Monitor,
    windows: &[seraphim_win::winlist::TopWindow],
    film: usize,
    copy: Option<&ColorImage>,
) -> ColorImage {
    let w = DESKTOP_W;
    let h = ((w as f32) * m.rect.h as f32 / m.rect.w.max(1) as f32)
        .round()
        .max(1.0) as i32;
    let mut c = Canvas {
        w,
        h,
        px: vec![Color32::BLACK; (w * h) as usize],
        clip: None,
    };
    match copy {
        Some(i) => c.fit(i),
        None => c.fill(0, 0, w, h, win11::WALLPAPER),
    }
    if m.primary {
        desktop_icons(&mut c);
    }
    // Windows, back one first. A window across two monitors is drawn on both, cut at
    // the edge.
    let r = m.rect;
    let to_px = |v: i32, o: i32, len: i32, size: i32| {
        ((v - o) as f32 / len.max(1) as f32 * size as f32).round() as i32
    };
    let here: Vec<(&seraphim_win::winlist::TopWindow, [i32; 4])> = windows
        .iter()
        .filter(|win| win.rect.overlaps(&r))
        .map(|win| {
            (
                win,
                [
                    to_px(win.rect.x, r.x, r.w, w),
                    to_px(win.rect.y, r.y, r.h, h),
                    to_px(win.rect.right(), r.x, r.w, w),
                    to_px(win.rect.bottom(), r.y, r.h, h),
                ],
            )
        })
        .collect();
    for (i, (win, [x0, y0, x1, y1])) in here.iter().enumerate().rev() {
        if *x1 < x0 + MIN_WINDOW.0 || *y1 < y0 + MIN_WINDOW.1 {
            continue;
        }
        // Whatever the app draws stays inside its frame, however small the window.
        c.clip = Some([*x0, *y0, *x1, *y1]);
        draw_window(
            &mut c,
            Kind::from_hwnd(win.hwnd),
            [*x0, *y0, *x1, *y1],
            i == 0,
            win.maximized,
            film,
        );
        c.clip = None;
    }
    let kinds_here: Vec<Kind> = here.iter().map(|(w, _)| Kind::from_hwnd(w.hwnd)).collect();
    // A full-screen video in front covers the taskbar.
    let full_screen = here
        .first()
        .is_some_and(|(w, _)| w.maximized && goes_full_screen(w.hwnd));
    if copy.is_none() && !full_screen {
        taskbar(&mut c, &kinds_here);
    }
    ColorImage::new([w as usize, h as usize], c.px)
}

/// The primary monitor's desktop icons, down the left: Recycle Bin, a folder, a
/// document, a picture and a video, each with its name under it.
fn desktop_icons(c: &mut Canvas) {
    const ICONS: [[u8; 3]; 5] = [
        [0xc8, 0xd0, 0xd8],
        [0xf6, 0xc3, 0x43],
        [0x23, 0x7c, 0xc4],
        [0x4c, 0xa8, 0x5a],
        [0xf2, 0x6b, 0x3a],
    ];
    let (x, mut y) = (10, 10);
    for (k, colour) in ICONS.into_iter().enumerate() {
        match k {
            // The bin: a lid and a body with ribs.
            0 => {
                c.fill(x + 2, y, x + 14, y + 2, colour);
                c.fill(x + 3, y + 3, x + 13, y + 14, colour);
                for rib in [6, 8, 10] {
                    c.fill(x + rib, y + 5, x + rib + 1, y + 12, [0x88, 0x92, 0x9c]);
                }
            }
            // The folder: a tab and its body.
            1 => {
                c.fill(x + 1, y + 2, x + 7, y + 4, colour);
                c.fill(x + 1, y + 4, x + 15, y + 14, colour);
            }
            // A page with lines, a picture with a hill, a film with sprocket holes.
            2 => {
                c.fill(x + 3, y, x + 13, y + 14, win11::PAGE);
                c.fill(x + 3, y, x + 13, y + 3, colour);
                for l in [5, 7, 9, 11] {
                    c.fill(x + 5, y + l, x + 11, y + l + 1, win11::INK_SOFT);
                }
            }
            3 => {
                c.fill(x + 1, y + 2, x + 15, y + 13, [0x9c, 0xc4, 0xe4]);
                c.fill(x + 1, y + 9, x + 15, y + 13, colour);
                c.fill(x + 10, y + 4, x + 13, y + 7, [0xff, 0xf2, 0xb0]);
            }
            _ => {
                c.fill(x + 1, y + 2, x + 15, y + 13, colour);
                for hole in [3, 7, 11] {
                    c.fill(x + hole, y + 3, x + hole + 2, y + 4, [0x30, 0x30, 0x30]);
                    c.fill(x + hole, y + 11, x + hole + 2, y + 12, [0x30, 0x30, 0x30]);
                }
            }
        }
        // Its name: a short light line, centred under it.
        c.fill(x - 1, y + 17, x + 17, y + 18, [0xf0, 0xf0, 0xf0]);
        y += DESKTOP_ICON_STEP;
    }
}

/// Fixed sizes on the 640 px drawing, whatever the monitor's shape (previews show it at a
/// few hundred pixels: details smaller than these vanish).
const TITLE_H: i32 = 12;
const TASKBAR_H: i32 = 18;
/// A window smaller than this (width, height) is left out: too small to read as one.
const MIN_WINDOW: (i32, i32) = (40, 30);
/// The desktop icons' spacing, top to top: an icon, its name, a gap.
const DESKTOP_ICON_STEP: i32 = 28;
/// The media player's controls under its picture: progress line and ▶.
const PLAYER_CONTROLS_H: i32 = 20;
/// Taskbar icons' side, and their spacing left edge to left edge.
const TASKBAR_ICON: i32 = 10;
const TASKBAR_STEP: i32 = 15;
/// The tray's clock, drawn as one block.
const TRAY_CLOCK_W: i32 = 16;

/// One window: frame, title bar with its caption buttons at the top right (minimize,
/// maximize, close), and the app's page. The video player shows picture `film`, and
/// nothing else when it's maximized.
fn draw_window(
    c: &mut Canvas,
    kind: Kind,
    [x0, y0, x1, y1]: [i32; 4],
    front: bool,
    maximized: bool,
    film: usize,
) {
    use win11::{FRAME, INK, INK_SOFT, PAGE, TITLE_BACK, TITLE_FRONT};
    if maximized && kind == Kind::MediaPlayer {
        c.fill(x0, y0, x1, y1, [0, 0, 0]);
        draw_film(c, [x0, y0, x1, y1], film);
        return;
    }
    c.fill(x0, y0, x1, y1, PAGE);
    let bar = if front { TITLE_FRONT } else { TITLE_BACK };
    let ink = if front { INK } else { INK_SOFT };
    c.fill(x0, y0, x1, y0 + TITLE_H, bar);
    // Caption buttons: — □ ×, each 10 px wide.
    let by = y0 + TITLE_H / 2;
    let close_x = x1 - 8;
    for d in -2..=2 {
        c.fill(close_x + d, by + d, close_x + d + 1, by + d + 1, ink);
        c.fill(close_x + d, by - d, close_x + d + 1, by - d + 1, ink);
    }
    let max_x = x1 - 18;
    c.frame(max_x - 2, by - 2, max_x + 3, by + 3, ink);
    let min_x = x1 - 28;
    c.fill(min_x - 2, by, min_x + 3, by + 1, ink);
    app_page(
        c,
        kind,
        [x0 + 1, y0 + TITLE_H, x1 - 1, y1 - 1],
        [x0, y0, x1],
        film,
    );
    // The app's icon at the title's left (the browser's tabs take that place).
    if kind != Kind::Browser {
        c.fill(x0 + 4, y0 + 3, x0 + 10, y0 + 9, kind.colour());
        // Its title, as a line.
        c.fill(x0 + 14, by, x0 + 14 + ((x1 - x0) / 3).min(46), by + 1, ink);
    }
    c.frame(x0, y0, x1, y1, FRAME);
}

/// What the app shows in `page`; `title` is the window's top edge (a browser's tabs),
/// `film` the video player's picture.
fn app_page(c: &mut Canvas, kind: Kind, page: [i32; 4], title: [i32; 3], film: usize) {
    match kind {
        Kind::Browser => browser(c, page, title),
        Kind::CodeEditor => code_editor(c, page),
        Kind::Slides => slides(c, page),
        Kind::Explorer => explorer(c, page),
        Kind::MediaPlayer => media_player(c, page, film),
        Kind::Seraphim => seraphim(c, page),
    }
}

/// Lines of "text": short bars of `colour`, `gap` px apart, their lengths from a fixed
/// pattern.
fn text_lines(c: &mut Canvas, x: i32, y0: i32, y1: i32, max_w: i32, gap: i32, colour: [u8; 3]) {
    const PATTERN: [i32; 9] = [90, 72, 85, 40, 0, 80, 66, 92, 30];
    let mut y = y0;
    let mut k = 0;
    while y + 1 < y1 {
        let len = PATTERN[k % PATTERN.len()] * max_w / 100;
        c.fill(x, y, x + len, y + 1, colour);
        y += gap;
        k += 1;
    }
}

/// Tabs in the title bar, an address bar, and a page with a banner, a picture and text.
fn browser(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4], [wx0, wy0, wx1]: [i32; 3]) {
    use win11::{ACCENT, INK_SOFT, PAGE, TITLE_BACK};
    // Tabs: the first one open (page-coloured, joined to the toolbar), two behind.
    let tab_w = ((wx1 - wx0 - 40) / 4).clamp(16, 60);
    for t in 0..3 {
        let tx = wx0 + 4 + t * (tab_w + 2);
        let colour = if t == 0 { PAGE } else { TITLE_BACK };
        c.fill(tx, wy0 + 3, tx + tab_w, wy0 + TITLE_H, colour);
        c.fill(tx + 3, wy0 + 6, tx + 7, wy0 + 10, Kind::Browser.colour());
        c.fill(tx + 9, wy0 + 7, tx + tab_w - 4, wy0 + 8, INK_SOFT);
    }
    // Toolbar with the address bar.
    c.fill(x0, y0, x1, y0 + 10, PAGE);
    c.fill(x0 + 20, y0 + 2, x1 - 20, y0 + 8, [0xf0, 0xf0, 0xf0]);
    c.fill(x0 + 24, y0 + 4, x0 + 24 + (x1 - x0) / 4, y0 + 5, INK_SOFT);
    c.fill(x0, y0 + 10, x1, y0 + 11, [0xe0, 0xe0, 0xe0]);
    // The page: banner, then a picture beside text.
    let top = y0 + 11;
    c.fill(x0, top, x1, top + 14, ACCENT);
    c.fill(x0 + 8, top + 5, x0 + 8 + (x1 - x0) / 3, top + 8, PAGE);
    let pic_w = (x1 - x0) / 3;
    c.fill(
        x0 + 8,
        top + 22,
        x0 + 8 + pic_w,
        (top + 22 + pic_w * 2 / 3).min(y1 - 4),
        [0x9c, 0xc4, 0xe4],
    );
    text_lines(
        c,
        x0 + 16 + pic_w,
        top + 24,
        y1 - 4,
        (x1 - x0) - pic_w - 30,
        5,
        INK_SOFT,
    );
}

/// A dark code editor: activity bar, file list, coloured lines of code, blue status bar.
fn code_editor(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    c.fill(x0, y0, x1, y1, [0x1e, 0x1e, 0x1e]);
    c.fill(x0, y0, x0 + 10, y1, [0x33, 0x33, 0x33]);
    let side = x0 + 10 + (x1 - x0) / 5;
    c.fill(x0 + 10, y0, side, y1, [0x25, 0x25, 0x26]);
    text_lines(
        c,
        x0 + 14,
        y0 + 6,
        y1 - 10,
        side - x0 - 18,
        6,
        [0x9d, 0x9d, 0x9d],
    );
    const COLOURS: [[u8; 3]; 5] = [
        [0x56, 0x9c, 0xd6],
        [0xce, 0x91, 0x78],
        [0x9c, 0xdc, 0xfe],
        [0xd4, 0xd4, 0xd4],
        [0x6a, 0x99, 0x55],
    ];
    const INDENT: [i32; 8] = [0, 6, 12, 12, 6, 12, 18, 0];
    let mut y = y0 + 6;
    let mut k = 0usize;
    while y + 1 < y1 - 10 {
        let x = side + 8 + INDENT[k % INDENT.len()];
        let len = (12 + (k * 37 % 50) as i32).min(x1 - x - 6);
        c.fill(x, y, x + len, y + 1, COLOURS[k % COLOURS.len()]);
        if k.is_multiple_of(3) {
            c.fill(
                x + len + 3,
                y,
                x + len + 3 + len / 2,
                y + 1,
                COLOURS[(k + 2) % COLOURS.len()],
            );
        }
        y += 5;
        k += 1;
    }
    c.fill(x0, y1 - 5, x1, y1, [0x00, 0x7a, 0xcc]);
}

/// PowerPoint: its red bar and ribbon, the slides' thumbnails down the left, and the open
/// slide: a dark one with a big title, a line under it and a picture.
fn slides(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    const BACK: [u8; 3] = [0xe6, 0xe6, 0xe6];
    let red = Kind::Slides.colour();
    c.fill(x0, y0, x1, y1, BACK);
    c.fill(x0, y0, x1, y0 + 4, red);
    c.fill(x0, y0 + 4, x1, y0 + 16, [0xf6, 0xf4, 0xf3]);
    for k in 0..9 {
        let x = x0 + 6 + k * 14;
        c.fill(
            x,
            y0 + 7,
            x + 7,
            y0 + 13,
            if k % 3 == 0 { red } else { [0xb8; 3] },
        );
    }
    // A slide `w` wide at `x`, `y`: 16:9, everything on it to scale.
    let slide = |c: &mut Canvas, x: i32, y: i32, w: i32, picture: bool| {
        let h = w * 9 / 16;
        let part = |v: i32| v * w / 100;
        let line = part(2).max(1);
        c.fill(x, y, x + w, y + h, [0x24, 0x1f, 0x3d]);
        c.fill(x, y + h - part(4), x + w, y + h, red);
        for (k, (top, len)) in [(12, 40), (20, 30)].into_iter().enumerate() {
            let ink = if k == 0 {
                win11::PAGE
            } else {
                [0xf2, 0xb1, 0x7a]
            };
            let thick = if k == 0 { part(5).max(1) } else { line };
            c.fill(
                x + part(8),
                y + part(top),
                x + part(8 + len),
                y + part(top) + thick,
                ink,
            );
        }
        for k in 0..3 {
            let top = y + part(28 + k * 6);
            c.fill(
                x + part(8),
                top,
                x + part(42 - k * 5),
                top + line,
                [0x9d, 0x97, 0xbd],
            );
        }
        if picture {
            let (l, t, r, b) = (x + part(56), y + part(12), x + part(92), y + part(44));
            c.fill(l, t, r, b, [0x5d, 0x8f, 0xc9]);
            c.fill(l, b - part(12), r, b, [0x3c, 0x6e, 0x47]);
            c.fill(
                r - part(12),
                t + part(5),
                r - part(6),
                t + part(11),
                [0xff, 0xe0, 0x82],
            );
        }
    };
    let (top, foot) = (y0 + 16, y1 - 6);
    let side = x0 + (x1 - x0) / 6;
    c.fill(x0, top, side, foot, [0xf3, 0xf3, 0xf3]);
    let thumb = side - x0 - 12;
    let step = thumb * 9 / 16 + 6;
    let mut y = top + 5;
    let mut k = 0;
    while thumb > 0 && y + step < foot {
        // The first is the one open.
        if k == 0 {
            c.fill(x0 + 5, y - 1, side - 5, y + step - 5, red);
        }
        slide(c, x0 + 6, y, thumb, k % 2 == 0);
        y += step;
        k += 1;
    }
    let (room_w, room_h) = (x1 - side - 16, foot - top - 16);
    let w = room_w.min(room_h * 16 / 9).max(0);
    let (x, y) = ((side + x1 - w) / 2, (top + foot - w * 9 / 16) / 2);
    slide(c, x, y, w, true);
    c.fill(x0, foot, x1, y1, [0xf3, 0xf3, 0xf3]);
    c.fill(x0 + 4, foot + 3, x0 + 24, foot + 4, win11::INK_SOFT);
}

/// A dark player: its film's picture `film`, then
/// a progress line and its button.
fn media_player(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4], film: usize) {
    c.fill(x0, y0, x1, y1, [0x10, 0x10, 0x10]);
    let controls = PLAYER_CONTROLS_H;
    draw_film(c, [x0 + 2, y0 + 2, x1 - 2, y1 - controls], film);
    let py = y1 - controls + 4;
    c.fill(x0 + 8, py, x1 - 8, py + 1, [0x55, 0x55, 0x55]);
    c.fill(
        x0 + 8,
        py,
        x0 + 8 + (x1 - x0 - 16) * (film as i32 + 1) / FILM_FRAMES as i32,
        py + 1,
        Kind::MediaPlayer.colour(),
    );
    // ▶: a triangle, each column a pixel shorter at both ends, to a point.
    let (cx, cy) = ((x0 + x1) / 2, py + 8);
    for d in 0..5 {
        c.fill(
            cx - 2 + d,
            cy - 4 + d,
            cx - 1 + d,
            cy + 5 - d,
            [0xee, 0xee, 0xee],
        );
    }
}

/// The video player's film: [`FILM_FRAMES`] pictures one under another, frames of Big
/// Buck Bunny (`assets/demo/README.md`: where from, and its licence).
const FILM: &[u8] = include_bytes!("../../../assets/demo/burrow.png");
const FILM_FRAMES: usize = 12;
/// The same film as a video file, for the media: any player plays it.
const FILM_FILE: &[u8] = include_bytes!("../../../assets/demo/burrow.mp4");
/// A still of the film, close up on the bunny's face, in the same few colours.
const FACE: &[u8] = include_bytes!("../../../assets/demo/face.png");
/// The picture of the bunny stretching, his arms wide.
const STRETCH: usize = 6;
/// How long each stays up, milliseconds: the film's own pace is about twice as fast.
const FILM_MS: u64 = 300;

fn decoded(bytes: &[u8]) -> Option<image::RgbImage> {
    image::load_from_memory(bytes)
        .inspect_err(|e| tracing::error!("demo picture: {e}"))
        .ok()
        .map(|i| i.to_rgb8())
}

/// The film's pictures, one under another.
fn film_pictures() -> Option<&'static image::RgbImage> {
    static PICTURES: std::sync::OnceLock<Option<image::RgbImage>> = std::sync::OnceLock::new();
    PICTURES.get_or_init(|| decoded(FILM)).as_ref()
}

/// Picture `film` of the film, for the canvas: no screen plays the demo's video.
pub fn film_texture(ctx: &Context, film: usize) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("demo film", film));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let pictures = film_pictures()?;
    let (cols, rows) = (pictures.width(), pictures.height() / FILM_FRAMES as u32);
    let top = (film % FILM_FRAMES) as u32 * rows;
    let one = image::imageops::crop_imm(pictures, 0, top, cols, rows).to_image();
    let size = [cols as usize, rows as usize];
    let image = ColorImage::from_rgb(size, one.as_raw());
    let t = ctx.load_texture("demo film", image, egui::TextureOptions::NEAREST);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// Picture `film` as large as fits [`x0`, `y0`, `x1`, `y1`], in the middle. Small, its
/// pixels are all one size, so the dithering stays even.
fn draw_film(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4], film: usize) {
    /// From this many drawing pixels each, one more or less isn't seen.
    const EVEN_BELOW: f32 = 5.0;
    let Some(pictures) = film_pictures() else {
        return;
    };
    let (cols, rows) = (pictures.width(), pictures.height() / FILM_FRAMES as u32);
    let (w, h) = ((x1 - x0) as f32, (y1 - y0) as f32);
    let mut k = (w / cols as f32).min(h / rows as f32);
    if (1.0..EVEN_BELOW).contains(&k) {
        k = k.floor();
    }
    if k <= 0.0 {
        return;
    }
    let (ox, oy) = (
        x0 as f32 + (w - cols as f32 * k) / 2.0,
        y0 as f32 + (h - rows as f32 * k) / 2.0,
    );
    let at = |o: f32, n: u32| (o + n as f32 * k).round() as i32;
    let top = (film % FILM_FRAMES) as u32 * rows;
    for row in 0..rows {
        for col in 0..cols {
            c.fill(
                at(ox, col),
                at(oy, row),
                at(ox, col + 1),
                at(oy, row + 1),
                pictures.get_pixel(col, top + row).0,
            );
        }
    }
}

/// Seraphim itself: its dark window, outlined, with ꙮ in the middle (as its own window
/// is marked on a live preview).
fn seraphim(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    c.fill(x0, y0, x1, y1, [0x1c, 0x1c, 0x1c]);
    c.frame(x0 + 3, y0 + 3, x1 - 3, y1 - 3, [0x70, 0x70, 0x70]);
    let side = ((x1 - x0).min(y1 - y0) / 2).clamp(12, 96) as u32;
    c.glyph(
        crate::icons::Icon::Seraphim.svg(),
        (x0 + x1) / 2,
        (y0 + y1) / 2,
        side,
        [0xd0, 0xd0, 0xd0],
    );
}

/// A file window: navigation pane, then folders and files in a grid.
fn explorer(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    c.fill(x0, y0, x1, y0 + 9, [0xf3, 0xf3, 0xf3]);
    c.fill(x0 + 30, y0 + 2, x1 - 40, y0 + 7, win11::PAGE);
    let nav = x0 + (x1 - x0) / 5;
    c.fill(x0, y0 + 9, nav, y1, [0xf7, 0xf7, 0xf7]);
    text_lines(
        c,
        x0 + 8,
        y0 + 14,
        y1 - 4,
        nav - x0 - 12,
        6,
        win11::INK_SOFT,
    );
    let mut y = y0 + 14;
    let mut k = 0;
    while y + 16 < y1 {
        let mut x = nav + 8;
        while x + 18 < x1 {
            let colour = if k % 4 == 3 {
                [0xd0, 0xd8, 0xe8]
            } else {
                Kind::Explorer.colour()
            };
            c.fill(x + 2, y, x + 16, y + 11, colour);
            c.fill(x + 2, y + 13, x + 16, y + 14, win11::INK_SOFT);
            x += 22;
            k += 1;
        }
        y += 20;
    }
}

/// Windows 11's taskbar: Start, search and the apps' icons in a group in the middle, each
/// its own small tile, a mark under the open ones; the tray's small icons and the clock at
/// the right.
fn taskbar(c: &mut Canvas, open_here: &[Kind]) {
    use win11::{ACCENT, INK, INK_SOFT, TASKBAR, TASKBAR_LINE};
    let (w, h) = (c.w, c.h);
    let top = h - TASKBAR_H;
    c.fill(0, top, w, h, TASKBAR);
    c.fill(0, top, w, top + 1, TASKBAR_LINE);
    let icon = TASKBAR_ICON;
    let step = TASKBAR_STEP;
    let apps = [
        Kind::Explorer,
        Kind::Browser,
        Kind::CodeEditor,
        Kind::Slides,
        Kind::MediaPlayer,
        Kind::Seraphim,
    ];
    let count = 2 + apps.len() as i32;
    let mut x = (w - count * step) / 2;
    let iy = top + (TASKBAR_H - icon) / 2;
    // Start: four blue squares.
    for (dx, dy) in [(0, 0), (6, 0), (0, 6), (6, 6)] {
        c.fill(x + dx, iy + dy, x + dx + 4, iy + dy + 4, ACCENT);
    }
    x += step;
    // Search: a small magnifier.
    c.frame(x + 1, iy + 1, x + 7, iy + 7, INK);
    c.fill(x + 7, iy + 7, x + 9, iy + 9, INK);
    x += step;
    for k in apps {
        c.fill(x, iy, x + icon, iy + icon, k.colour());
        if let Some(pos) = open_here.iter().position(|o| *o == k) {
            // The front window's app gets the longer accent mark.
            let (len, colour) = if pos == 0 { (6, ACCENT) } else { (3, INK_SOFT) };
            let mx = x + icon / 2 - len / 2;
            c.fill(mx, h - 3, mx + len, h - 2, colour);
        }
        x += step;
    }
    // The tray, abstract: three small marks for its icons and a block for the clock,
    // right-aligned with an even margin.
    let mid = top + TASKBAR_H / 2;
    let right = w - 6;
    c.fill(right - TRAY_CLOCK_W, mid - 3, right, mid + 3, INK_SOFT);
    for k in 0..3 {
        let x = right - TRAY_CLOCK_W - 8 - k * 8;
        c.fill(x - 4, mid - 2, x, mid + 2, INK_SOFT);
    }
}

/// What a scene asks the Show panel for that a person would scroll or right-click to:
/// read by the panel while [`SeraphimApp::demo_focus`] holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// That section scrolled to the top of the panel.
    Section(Section),
    /// The FTB button's menu open.
    BlackMenu,
}

/// The media the demo has, in the throwaway images folder: a picture and a video.
const PICTURE_NAME: &str = "Bunny.png";
const VIDEO_NAME: &str = "Burrow.mp4";
/// Its size: full HD, the most common screen, so Fit and Cover look as on one.
const PICTURE_SIZE: (u32, u32) = (1920, 1080);

/// Saves the demo's media in the images folder and puts it in the first places, the
/// picture chosen, as picking the files would.
fn load_media(app: &mut SeraphimApp, ctx: &Context) {
    let Some(face) = decoded(FACE) else { return };
    let (w, h) = PICTURE_SIZE;
    // Its pixels stay sharp.
    let large = image::imageops::resize(&face, w, h, image::imageops::FilterType::Nearest);
    let dir = app.startup.dirs.images();
    let saved = std::fs::create_dir_all(&dir)
        .and_then(|()| {
            large
                .save(dir.join(PICTURE_NAME))
                .map_err(std::io::Error::other)
        })
        .and_then(|()| std::fs::write(dir.join(VIDEO_NAME), FILM_FILE));
    if let Err(e) = saved {
        tracing::error!("demo media: {e}");
        return;
    }
    let places = &mut app.settings.test_pattern;
    places.put(0, PICTURE_NAME);
    places.put(1, VIDEO_NAME);
    app.dispatch(ctx, Command::UseRecentImage(PICTURE_NAME.into()));
}

/// The speaker's display's GDI name, which the Show panel scenes work on: the timer and
/// its message are for whoever is on stage.
fn speaker(app: &SeraphimApp) -> Option<String> {
    app.monitors()
        .iter()
        .find(|m| m.number == SPEAKER)
        .map(|m| m.gdi_name.clone())
}

/// A change to the speaker's screen.
fn on_speaker(app: &mut SeraphimApp, ctx: &Context, e: crate::app::ScreenEdit) {
    if let Some(g) = speaker(app) {
        app.dispatch(ctx, Command::Screen(g, e));
    }
}

/// The talk's countdown, on the speaker's display only.
fn speaker_timer(app: &mut SeraphimApp, ctx: &Context) {
    let clock = ClockMode::Minutes { secs: 15 * 60 };
    on_speaker(app, ctx, crate::app::ScreenEdit::Clock(Some(clock)));
    // On the screen, not waiting in Preview.
    on_speaker(app, ctx, crate::app::ScreenEdit::StageAll(false));
}

/// The screenshot walk: set up a view, let it settle, save it, next.
pub struct Shots {
    dir: PathBuf,
    /// `--scene`: the only one saved; the walk ends after it.
    only: Option<String>,
    scene: usize,
    frame: u32,
    /// 0 idle, 1 waiting for the picture, 2 saved.
    state: Arc<AtomicU8>,
    waited: u32,
}

/// The window's size for `--screenshots`, in points: wide enough that the canvas has
/// room beside the docked Show panel and the Inspector. CI's screen is set to 1920 × 1080
/// to hold it.
pub const SHOT_SIZE: [f32; 2] = [1600.0, 900.0];

/// Frames a scene that isn't saved gets: enough for its setup (one acts on frame 2).
const SKIP_FRAMES: u32 = 3;

/// Frames to let a scene settle (animations, popups, window resizes) before capturing.
const SETTLE: u32 = 24;

type Scene = (&'static str, fn(&mut SeraphimApp, &Context, u32));

const SCENES: &[Scene] = &[
    ("01-graphical", |app, _, _| {
        let ui = &mut app.settings.ui;
        ui.view = View::Graphical;
        ui.preview = true;
        ui.inspector = true;
        ui.inspector_tab = InspectorTab::Settings;
        ui.canvas_units = CanvasUnits::Pixels;
    }),
    ("02-interactive", |app, _, _| {
        app.settings.ui.interactive = true;
    }),
    ("03-physical", |app, _, _| {
        app.settings.ui.interactive = false;
        app.settings.ui.canvas_units = CanvasUnits::Physical;
    }),
    ("04-specs", |app, _, _| {
        app.settings.ui.canvas_units = CanvasUnits::Pixels;
        app.settings.ui.inspector_tab = InspectorTab::Specs;
    }),
    ("05-staged", |app, ctx, frame| {
        if frame != 0 {
            return;
        }
        app.settings.ui.inspector_tab = InspectorTab::Settings;
        let ms = app.monitors().to_vec();
        if let Some(speaker) = ms.iter().find(|m| m.number == SPEAKER) {
            app.selected = Some(speaker.key.clone());
            app.dispatch(
                ctx,
                Command::StageRotation(speaker.key.clone(), Rotation::Portrait),
            );
        }
        if let Some(main) = ms.iter().find(|m| m.primary) {
            let mode = seraphim_core::model::Mode {
                refresh_mhz: 120_000,
                ..main.mode
            };
            app.dispatch(ctx, Command::StageMode(main.key.clone(), mode));
        }
        app.dispatch(ctx, Command::OpenStaged(true));
    }),
    ("06-tabular", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::OpenStaged(false));
            app.settings.ui.view = View::Tabular;
        }
    }),
    ("07-settings", |app, ctx, frame| {
        if frame == 0 {
            app.settings.ui.view = View::Graphical;
            app.dispatch(ctx, Command::DiscardStaged);
            app.dispatch(ctx, Command::OpenSettingsAt(SettingsSection::Preview));
        }
    }),
    ("08-debug", |app, ctx, frame| {
        // Closed for a frame, so Settings reopens at Debug.
        if frame == 0 {
            app.dispatch(ctx, Command::OpenSettings(false));
        } else if frame == 2 {
            app.dispatch(ctx, Command::OpenSettingsAt(SettingsSection::Debug));
        }
    }),
    ("09-profiles", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::OpenSettings(false));
            app.dispatch(ctx, Command::SaveProfileAs("Desk — Docked".into()));
            app.dispatch(ctx, Command::SaveProfileAs("Presenting".into()));
            // Presenting differs from the setup (the main screen at a larger scale), so
            // "current" shows on Desk only.
            if let Some(mut p) = app
                .profiles
                .iter()
                .find(|p| p.name == "Presenting")
                .cloned()
                && let Some(d) = p.displays.first_mut()
            {
                d.scale_pct = Some(d.scale_pct.unwrap_or(100) + 25);
                app.store_profile(p);
            }
            app.settings.ui.profile = "Desk — Docked".into();
            app.dispatch(ctx, Command::OpenProfiles(true));
        }
    }),
    ("10-history", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::OpenProfiles(false));
            app.dispatch(ctx, Command::OpenHistory(true));
        }
    }),
    ("11-find-mouse", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::OpenHistory(false));
            // The Find My Mouse ring, as if Ctrl was tapped twice with the pointer on
            // display 1; started a second ago so it has finished growing in.
            let at = app.monitors().iter().find(|m| m.number == 1).map(|m| {
                (
                    m.rect.x + m.rect.w * 62 / 100,
                    m.rect.y + m.rect.h * 40 / 100,
                )
            });
            let then = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(1))
                .unwrap_or_else(std::time::Instant::now);
            app.mouse_ring = at.map(|p| seraphim_core::findmouse::Ring::new(p, then));
            app.settings.show_usage = true;
        }
    }),
    ("12-tabular-usage", |app, _, frame| {
        if frame == 0 {
            app.mouse_ring = None;
            app.settings.ui.view = View::Tabular;
            // The Inspector beside the table too.
            app.settings.ui.table_inspector = true;
        }
    }),
    ("13-find-mouse-settings", |app, ctx, frame| {
        if frame == 0 {
            app.settings.ui.view = View::Graphical;
            app.settings.show_usage = false;
            app.dispatch(ctx, Command::OpenSettingsAt(SettingsSection::Shortcuts));
        }
    }),
    ("14-patterns", |app, ctx, frame| {
        if frame != 0 {
            return;
        }
        app.dispatch(ctx, Command::OpenSettings(false));
        // The pattern window docked (a floating one is a window of its own, outside the
        // picture), on the speaker's display with a countdown, its message and the bells at zero.
        app.settings.sounds.bells_at_zero = true;
        let Some(m) = app.monitors().iter().find(|m| m.number == SPEAKER).cloned() else {
            return;
        };
        app.selected = Some(m.key.clone());
        app.dispatch(ctx, Command::OpenPatternWindow(Some(m.key.clone())));
        let edits = [
            crate::app::ScreenEdit::Clock(Some(seraphim_core::show::ClockMode::Minutes {
                secs: 15 * 60,
            })),
            crate::app::ScreenEdit::Message("Back in 15 minutes".into()),
        ];
        for e in edits {
            app.dispatch(ctx, Command::Screen(m.gdi_name.clone(), e));
        }
    }),
    ("15-show-preview", |app, ctx, frame| {
        if frame != 0 {
            return;
        }
        // Preview on (the scene before shows it off, the default). Every section set
        // and held in Preview: the countdown and message from the scene before, a
        // picture, a 4:3 mask and the Grid.
        app.settings.ui.show_preview = true;
        use crate::app::ScreenEdit;
        on_speaker(app, ctx, ScreenEdit::Media(true));
        on_speaker(
            app,
            ctx,
            ScreenEdit::Mask(Some(seraphim_core::show::Mask::Aspect { w: 4, h: 3 })),
        );
        if let Some(g) = speaker(app) {
            app.dispatch(
                ctx,
                Command::ShowPattern {
                    gdi_name: g,
                    pattern: Some(seraphim_core::patterns::Pattern::Grid),
                },
            );
        }
        on_speaker(app, ctx, ScreenEdit::StageAll(true));
    }),
    ("16-show-live", |app, ctx, frame| {
        if frame == 0 {
            on_speaker(app, ctx, crate::app::ScreenEdit::StageAll(false));
        }
    }),
    ("17-show-clock", |app, ctx, frame| {
        if frame == 0 {
            on_speaker(
                app,
                ctx,
                crate::app::ScreenEdit::Clock(Some(ClockMode::Clock)),
            );
        }
    }),
    ("18-show-stopwatch", |app, ctx, frame| {
        if frame == 0 {
            use crate::app::ScreenEdit;
            on_speaker(app, ctx, ScreenEdit::Clock(Some(ClockMode::Stopwatch)));
            on_speaker(app, ctx, ScreenEdit::StartPause);
        }
    }),
    ("19-show-media", |app, _, _| {
        app.demo_focus = Some(Focus::Section(Section::Media));
    }),
    ("20-show-masks", |app, _, _| {
        app.demo_focus = Some(Focus::Section(Section::Mask));
    }),
    ("21-show-black-menu", |app, _, _| {
        app.demo_focus = Some(Focus::BlackMenu);
    }),
    ("22-pattern-floating", |app, ctx, frame| {
        if frame == 0 {
            app.demo_focus = None;
            // A floating panel is a window of its own, outside the main window's
            // picture: drawn inside it instead, as where the system has no second
            // windows.
            ctx.set_embed_viewports(true);
            app.dispatch(ctx, Command::DockPatternWindow(false));
        }
    }),
    ("23-widget", |app, ctx, frame| {
        if frame == 0 {
            ctx.set_embed_viewports(false);
            app.dispatch(ctx, Command::OpenPatternWindow(None));
            // What the Show panel scenes set taken off, but for the countdown.
            for section in Section::ALL {
                on_speaker(app, ctx, crate::app::ScreenEdit::Clear(section));
            }
            speaker_timer(app, ctx);
            app.dispatch(ctx, Command::OpenSettings(false));
            // Display 2 blacked out, as in mockup 10 (no real overlay in demo mode).
            app.dispatch(ctx, Command::ToggleBlackout(r"\\.\DISPLAY2".into()));
            app.dispatch(ctx, Command::WidgetMode);
        }
    }),
    // Forty-character names, to check each place cuts them with "…" (and shows them in
    // full on hover): the canvas, the Inspector header, the profile menu and the Show
    // panel's title.
    ("24-long-names", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::WidgetMode);
            app.dispatch(ctx, Command::ToggleBlackout(r"\\.\DISPLAY2".into()));
            if let Some(key) = app
                .monitors()
                .iter()
                .find(|m| m.number == 2)
                .map(|m| m.key.clone())
            {
                app.dispatch(
                    ctx,
                    Command::SetNickname(
                        key.clone(),
                        "Conference Room Left Projector, Ceiling".into(),
                    ),
                );
                app.dispatch(ctx, Command::Select(key.clone()));
                app.dispatch(
                    ctx,
                    Command::SaveProfileAs("Main Hall — Evening Service With Choir".into()),
                );
                app.dispatch(ctx, Command::DockPatternWindow(true));
                app.dispatch(ctx, Command::OpenPatternWindow(Some(key)));
            }
        }
    }),
    // The PJLink tab: the fields, what went wrong, then linked, with its power button.
    ("25-pjlink-connect", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::OpenPatternWindow(None));
            app.settings.ui.inspector_tab = InspectorTab::PjLink;
            if let Some(key) = projector_key(app) {
                // Its short name again.
                app.dispatch(ctx, Command::SetNickname(key.clone(), "EPSON L".into()));
                app.dispatch(ctx, Command::Select(key));
            }
        }
    }),
    ("26-pjlink-linked", |app, _, frame| {
        if frame == 0
            && let Some(key) = projector_key(app)
        {
            app.link_projector(&key, PROJECTOR_AT);
            app.set_projector_status(PROJECTOR_AT, projector(Power::On));
        }
    }),
    ("27-projector-standby", |app, ctx, frame| {
        if frame == 0
            && let Some(key) = projector_key(app)
        {
            app.dispatch(
                ctx,
                Command::PowerProjector(key, seraphim_core::projector::Target::Standby),
            );
        }
    }),
    // The other projector, joined and off: its power button, the picture beside it fading
    // out over the overlap; then warming up.
    ("28-projector-off", |app, ctx, frame| {
        if frame == 0
            && let Some(key) = second_projector(app)
        {
            app.dispatch(ctx, Command::Confirmed(false));
            // With the display that isn't connected again.
            app.settings.ui.profile = HALL.into();
            app.set_projector_status(PROJECTOR_OFF_AT, projector(Power::Standby));
            app.dispatch(ctx, Command::Select(key));
        }
    }),
    ("29-projector-warming", |app, ctx, frame| {
        if frame == 0
            && let Some(key) = second_projector(app)
        {
            app.dispatch(
                ctx,
                Command::PowerProjector(key, seraphim_core::projector::Target::On),
            );
        }
    }),
    // The video player sent to the audience and maximized: full screen, across both
    // projectors, and on the copies, the speaker's with the countdown over it.
    ("30-video-across", |app, ctx, frame| {
        let Some(film) = app
            .windows
            .iter()
            .find(|w| goes_full_screen(w.hwnd))
            .map(|w| (w.hwnd, w.rect))
        else {
            return;
        };
        let Some(to) = app
            .monitors()
            .iter()
            .find(|m| m.number == 2)
            .map(|m| m.rect)
        else {
            return;
        };
        if frame == 0 {
            app.set_projector_status(PROJECTOR_OFF_AT, projector(Power::On));
            app.settings.ui.inspector = false;
            app.demo_film = STRETCH;
            app.dispatch(
                ctx,
                Command::MoveWindow {
                    hwnd: film.0,
                    dx: to.x + to.w / 2 - (film.1.x + film.1.w / 2),
                    dy: to.y + to.h / 2 - (film.1.y + film.1.h / 2),
                },
            );
        } else if frame == 1 {
            app.dispatch(ctx, Command::RunPreferred(film.0));
        }
    }),
    ("31-settings-general", |app, ctx, frame| {
        if frame == 0 {
            // Settings is a window of its own: drawn inside this one, as in scene 22.
            ctx.set_embed_viewports(true);
            app.dispatch(ctx, Command::OpenSettingsAt(SettingsSection::General));
        }
    }),
    // The joined pair's settings, Fade among them, with one projector off.
    ("32-joined-fade", |app, ctx, frame| {
        if frame == 0 {
            ctx.set_embed_viewports(false);
            app.dispatch(ctx, Command::OpenSettings(false));
            app.settings.ui.inspector = true;
            app.set_projector_status(PROJECTOR_OFF_AT, projector(Power::Standby));
            app.settings.ui.inspector_tab = InspectorTab::Settings;
            if let Some(key) = projector_key(app) {
                app.dispatch(ctx, Command::Select(key));
            }
        }
    }),
    // The Devices panel, with the demo's three devices.
    ("33-devices", |app, ctx, frame| {
        if frame == 0 {
            app.set_projector_status(PROJECTOR_OFF_AT, projector(Power::On));
            // Drawn in Seraphim's own window, to be in its picture.
            ctx.set_embed_viewports(true);
            app.dispatch(ctx, Command::OpenDevices(true));
        }
    }),
    // The first mirrors a display the audience sees, the second one it doesn't.
    ("34-devices-screens", |app, ctx, frame| {
        if frame == 0 {
            let devices = app.remote.status().map_or_else(Vec::new, |s| s.devices);
            for d in devices {
                app.dispatch(ctx, Command::Remote(Ask::Role(d.id, Role::Watch)));
            }
        } else if frame == 2 {
            let seen = second_projector(app).map(|k| k.id());
            let unseen = app.monitors().first().map(|m| m.key.id());
            let devices = app.remote.status().map_or_else(Vec::new, |s| s.devices);
            let numbers = devices
                .iter()
                .filter_map(|d| Some(app.show.virtual_screen(d.screen.as_deref()?)?.number));
            let numbers: Vec<u32> = numbers.collect();
            for (n, id) in numbers.into_iter().zip([seen, unseen]) {
                app.dispatch(ctx, Command::Virtual(Edit::Follow(n, id)));
            }
        }
    }),
    // The first disconnected: in the panel with its link broken, and off the canvas.
    ("35-devices-disconnected", |app, ctx, frame| {
        if frame == 0 {
            let devices = app.remote.status().map_or_else(Vec::new, |s| s.devices);
            if let Some(d) = devices.first() {
                app.dispatch(ctx, Command::Remote(Ask::Disconnect(d.id)));
            }
        }
    }),
    // Off: all there, grayed out.
    ("36-devices-off", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::Remote(Ask::On(false)));
        }
    }),
    // It couldn't start: the warning sign beside its title.
    ("37-devices-trouble", |app, _, frame| {
        if frame == 0 {
            app.remote.make_up_trouble();
        }
    }),
];

impl Shots {
    fn new(dir: PathBuf, only: Option<String>) -> Self {
        Self {
            dir,
            only,
            scene: 0,
            frame: 0,
            state: Arc::default(),
            waited: 0,
        }
    }

    /// One frame of the walk. Returns `true` when it's finished.
    pub fn step(&mut self, app: &mut SeraphimApp, ctx: &Context) -> bool {
        ctx.request_repaint();
        let Some(&(name, setup)) = SCENES.get(self.scene) else {
            tracing::info!("screenshots saved to {}", self.dir.display());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return true;
        };
        let saved = self.only.as_deref().is_none_or(|n| n == name);
        if !saved {
            if self.frame < SKIP_FRAMES {
                setup(app, ctx, self.frame);
                self.frame += 1;
            } else {
                self.next();
            }
            return false;
        }
        match self.state.load(Ordering::Acquire) {
            0 if self.frame < SETTLE => {
                setup(app, ctx, self.frame);
                self.frame += 1;
            }
            0 => {
                self.state.store(1, Ordering::Release);
                let path = self.dir.join(format!("{name}.png"));
                let state = std::sync::Arc::clone(&self.state);
                let repaint = ctx.clone();
                ctx.request_screenshot(move |image| {
                    let [w, h] = image.size;
                    if let Err(e) = image::save_buffer(
                        &path,
                        image.as_raw(),
                        w as u32,
                        h as u32,
                        image::ExtendedColorType::Rgba8,
                    ) {
                        tracing::error!("saving {}: {e}", path.display());
                    }
                    state.store(2, Ordering::Release);
                    repaint.request_repaint();
                });
            }
            1 => {
                // A screenshot that never arrives shouldn't hang CI.
                self.waited += 1;
                if self.waited > 600 {
                    tracing::error!("screenshot {name} never arrived; skipped");
                    self.next();
                }
            }
            _ => self.next(),
        }
        false
    }

    fn next(&mut self) {
        // With `--scene`, done once it's saved.
        let only = self.only.as_deref();
        self.scene = if only.is_some_and(|n| SCENES.get(self.scene).is_some_and(|s| s.0 == n)) {
            SCENES.len()
        } else {
            self.scene + 1
        };
        self.frame = 0;
        self.waited = 0;
        self.state.store(0, Ordering::Release);
    }
}
