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
use seraphim_core::model::{Monitor, Rotation};
use seraphim_core::settings::{CanvasUnits, InspectorTab, SettingsSection, View};
use seraphim_core::show::{ClockMode, Section};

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
    app.set_demo_state(monitors, audio, ddc);
    app.open_show_at_start();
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

/// What the demo's projector says about itself.
pub fn projector(power: seraphim_core::pjlink::Power) -> seraphim_core::projector::Status {
    seraphim_core::projector::Status {
        power: Some(power),
        heard: Some(std::time::Instant::now()),
        report: Some(seraphim_core::projector::Report {
            class: "2".into(),
            maker: "EPSON".into(),
            product: "EB-DEMO".into(),
            name: "HALL".into(),
            serial: "20485".into(),
            hours: Some(1284),
            health: None,
        }),
        ..Default::default()
    }
}

/// The addresses the screenshots' projectors are at: the connected one, and the one off.
const PROJECTOR_AT: &str = "192.168.1.40";
const PROJECTOR_OFF_AT: &str = "192.168.1.41";

/// The demo's projector's key.
fn projector_key(app: &SeraphimApp) -> Option<seraphim_core::model::MonitorKey> {
    app.monitors()
        .iter()
        .find(|m| seraphim_core::projector::may_be_epson(m))
        .map(|m| m.key.clone())
}

/// The kinds of made-up windows, each drawn as that sort of app would look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Browser,
    CodeEditor,
    Spreadsheet,
    Notepad,
    MediaPlayer,
    Seraphim,
    Explorer,
}

impl Kind {
    /// The order windows are handed out in, two to a monitor, so neighbours differ.
    /// Seraphim isn't one: its own window is marked on the primary monitor's tile
    /// ([`self_rect`]), as on a live preview.
    const ALL: [Kind; 6] = [
        Kind::Browser,
        Kind::CodeEditor,
        Kind::Spreadsheet,
        Kind::MediaPlayer,
        Kind::Notepad,
        Kind::Explorer,
    ];

    fn title(self) -> &'static str {
        match self {
            Kind::Browser => "Rehearsal schedule - Browser",
            Kind::CodeEditor => "seraphim.show.toml - Code",
            Kind::Spreadsheet => "Cue list.xlsx - Excel",
            Kind::Notepad => "Notes.txt - Notepad",
            Kind::MediaPlayer => "Opening.mp4 - Media Player",
            Kind::Seraphim => "Seraphim",
            Kind::Explorer => "Show files - File Explorer",
        }
    }

    fn exe(self) -> &'static str {
        match self {
            Kind::Browser => "msedge.exe",
            Kind::CodeEditor => "code.exe",
            Kind::Spreadsheet => "excel.exe",
            Kind::Notepad => "notepad.exe",
            Kind::MediaPlayer => "microsoft.media.player.exe",
            Kind::Seraphim => "seraphim.exe",
            Kind::Explorer => "explorer.exe",
        }
    }

    /// Its taskbar icon's colour.
    fn colour(self) -> [u8; 3] {
        match self {
            Kind::Browser => [0x1b, 0x9d, 0xe2],
            Kind::CodeEditor => [0x23, 0x7c, 0xc4],
            Kind::Spreadsheet => [0x1d, 0x6f, 0x42],
            Kind::Notepad => [0x5b, 0xa3, 0xd8],
            Kind::MediaPlayer => [0xf2, 0x6b, 0x3a],
            Kind::Seraphim => [0x2b, 0x2b, 0x2b],
            Kind::Explorer => [0xf6, 0xc3, 0x43],
        }
    }

    fn from_hwnd(hwnd: isize) -> Kind {
        Kind::ALL[(hwnd as usize / WINDOW_STRIDE) % Kind::ALL.len()]
    }
}

/// Where Seraphim's own window stands in demo mode: the middle of the primary monitor,
/// over its windows, so its tile shows the marker a live preview would.
pub fn self_rect(monitors: &[Monitor]) -> Option<seraphim_core::model::IRect> {
    let m = monitors.iter().find(|m| m.primary)?;
    let r = m.rect;
    let (w, h) = (r.w * SELF_SHARE.0 / 100, r.h * SELF_SHARE.1 / 100);
    Some(seraphim_core::model::IRect::new(
        r.x + (r.w - w) / 2,
        r.y + (r.h - h) / 2,
        w,
        h,
    ))
}

/// Seraphim's demo window, percent of the primary monitor's width and height.
const SELF_SHARE: (i32, i32) = (46, 56);

/// Made-up window handles carry their kind: handle / this, round the kinds.
const WINDOW_STRIDE: usize = 100;

/// The drawn desktops' windows, as Interactive mode sees them (front ones first).
fn window_fractions(portrait: bool) -> [(f32, f32, f32, f32); 2] {
    if portrait {
        [(0.08, 0.06, 0.92, 0.48), (0.12, 0.54, 0.88, 0.88)]
    } else {
        [(0.06, 0.08, 0.58, 0.78), (0.46, 0.22, 0.94, 0.86)]
    }
}

fn windows(monitors: &[Monitor]) -> Vec<seraphim_win::winlist::TopWindow> {
    let mut out = Vec::new();
    let mut next = 0usize;
    for m in monitors.iter().filter(|m| m.mirror_of.is_none()) {
        let fr = window_fractions(m.rect.h > m.rect.w);
        let kinds = [next, next + 1];
        next += 2;
        // The second window is drawn on top.
        for i in [1usize, 0] {
            let (x0, y0, x1, y1) = fr[i];
            let r = &m.rect;
            let k = kinds[i] % Kind::ALL.len();
            let kind = Kind::ALL[k];
            // Round the kinds again: told apart by a number, as Windows' own copies are.
            let round = kinds[i] / Kind::ALL.len();
            let title = if round == 0 {
                kind.title().to_owned()
            } else {
                let (name, app_name) = kind.title().split_once(" - ").unwrap_or((kind.title(), ""));
                format!("{name} ({}) - {app_name}", round + 1)
            };
            out.push(seraphim_win::winlist::TopWindow {
                // Unique, and its kind recoverable ([`Kind::from_hwnd`]).
                hwnd: (kinds[i] * WINDOW_STRIDE + m.number as usize) as isize,
                title,
                rect: seraphim_core::model::IRect::new(
                    r.x + (x0 * r.w as f32) as i32,
                    r.y + (y0 * r.h as f32) as i32,
                    ((x1 - x0) * r.w as f32) as i32,
                    ((y1 - y0) * r.h as f32) as i32,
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

/// A screen's work area in demo mode: all of it but the taskbar along the bottom, where a
/// maximized made-up window goes.
pub fn work_area(screen: seraphim_core::model::IRect) -> seraphim_core::model::IRect {
    // The taskbar is drawn TASKBAR_H tall on a desktop drawn DESKTOP_W wide.
    let bar = (TASKBAR_H as f32 * screen.w as f32 / DESKTOP_W as f32).round() as i32;
    seraphim_core::model::IRect::new(screen.x, screen.y, screen.w, (screen.h - bar).max(1))
}

/// How wide each made-up desktop is drawn, pixels; its height follows the screen's shape.
const DESKTOP_W: i32 = 640;

/// Draws every made-up desktop again with its windows where they are now, after one was
/// moved, sent, brought here or focused: the previews then match the window outlines.
pub fn redraw(app: &mut SeraphimApp, ctx: &Context) {
    let monitors: Vec<Monitor> = app
        .monitors()
        .iter()
        .filter(|m| m.mirror_of.is_none())
        .cloned()
        .collect();
    let me = self_rect(&monitors);
    app.self_rect = me;
    for m in &monitors {
        let image = desktop(m, &app.windows);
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

/// Whether a drawn desktop is light, on average, under `w` (desktop pixels).
fn light_under(img: &ColorImage, m: &Monitor, w: seraphim_core::model::IRect) -> bool {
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
    /// Solid wallpapers, one per monitor so they're told apart.
    pub const WALLPAPERS: [[u8; 3]; 4] = [
        [0x1f, 0x4e, 0x79],
        [0x2d, 0x5f, 0x5d],
        [0x4a, 0x3f, 0x6b],
        [0x6b, 0x4a, 0x3a],
    ];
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
/// front first, in desktop pixels), each drawn as its kind of app, and the taskbar.
fn desktop(m: &Monitor, windows: &[seraphim_win::winlist::TopWindow]) -> ColorImage {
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
    let wall = win11::WALLPAPERS[(m.number as usize).saturating_sub(1) % 4];
    c.fill(0, 0, w, h, wall);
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
        );
        c.clip = None;
    }
    let kinds_here: Vec<Kind> = here.iter().map(|(w, _)| Kind::from_hwnd(w.hwnd)).collect();
    taskbar(&mut c, &kinds_here);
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
/// A spreadsheet cell, width and height.
const CELL: (i32, i32) = (18, 6);
/// Taskbar icons' side, and their spacing left edge to left edge.
const TASKBAR_ICON: i32 = 10;
const TASKBAR_STEP: i32 = 15;
/// The tray's clock, drawn as one block.
const TRAY_CLOCK_W: i32 = 16;

/// One window: frame, title bar with its caption buttons at the top right (minimize,
/// maximize, close), and the app's page.
fn draw_window(c: &mut Canvas, kind: Kind, [x0, y0, x1, y1]: [i32; 4], front: bool) {
    use win11::{FRAME, INK, INK_SOFT, PAGE, TITLE_BACK, TITLE_FRONT};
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
    );
    // The app's icon at the title's left (the browser's tabs take that place).
    if kind != Kind::Browser {
        c.fill(x0 + 4, y0 + 3, x0 + 10, y0 + 9, kind.colour());
        // Its title, as a line.
        c.fill(x0 + 14, by, x0 + 14 + ((x1 - x0) / 3).min(46), by + 1, ink);
    }
    c.frame(x0, y0, x1, y1, FRAME);
}

/// What the app shows in `page`; `title` is the window's top edge (a browser's tabs).
fn app_page(c: &mut Canvas, kind: Kind, page: [i32; 4], title: [i32; 3]) {
    match kind {
        Kind::Browser => browser(c, page, title),
        Kind::CodeEditor => code_editor(c, page),
        Kind::Spreadsheet => spreadsheet(c, page),
        Kind::Notepad => notepad(c, page),
        Kind::MediaPlayer => media_player(c, page),
        Kind::Seraphim => seraphim(c, page),
        Kind::Explorer => explorer(c, page),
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

/// A green ribbon, a formula bar, and a grid with headers, a few filled cells and a chart.
fn spreadsheet(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    let green = Kind::Spreadsheet.colour();
    c.fill(x0, y0, x1, y0 + 4, green);
    c.fill(x0, y0 + 4, x1, y0 + 14, [0xf3, 0xf3, 0xf3]);
    c.fill(x0, y0 + 14, x1, y0 + 20, win11::PAGE);
    c.frame(x0 + 2, y0 + 15, x1 - 2, y0 + 19, [0xd0, 0xd0, 0xd0]);
    let top = y0 + 21;
    let (cw, ch) = CELL;
    c.fill(x0, top, x1, top + ch, [0xe8, 0xe8, 0xe8]);
    c.fill(x0, top, x0 + 10, y1, [0xe8, 0xe8, 0xe8]);
    let mut x = x0 + 10;
    while x < x1 {
        c.fill(x, top, x + 1, y1, [0xd8, 0xd8, 0xd8]);
        x += cw;
    }
    let mut y = top + ch;
    let mut row = 0;
    while y < y1 {
        c.fill(x0, y, x1, y + 1, [0xd8, 0xd8, 0xd8]);
        // Text in the first columns, numbers to the right.
        if y + 3 < y1 {
            c.fill(
                x0 + 12,
                y + 3,
                x0 + 12 + 10 + row % 4 * 2,
                y + 4,
                win11::INK,
            );
            c.fill(
                x0 + 10 + cw * 2 + 6,
                y + 3,
                x0 + 10 + cw * 3 - 2,
                y + 4,
                win11::INK_SOFT,
            );
        }
        y += ch;
        row += 1;
    }
    // A header row highlighted, and a small bar chart over the cells.
    c.fill(
        x0 + 11,
        top + ch + 1,
        x0 + 10 + cw * 3,
        top + ch * 2,
        [0xc6, 0xef, 0xce],
    );
    let (chart_x, chart_y) = (x0 + 10 + cw * 4 + 4, top + ch * 2);
    if chart_x + 50 < x1 && chart_y + 34 < y1 {
        c.fill(chart_x, chart_y, chart_x + 50, chart_y + 34, win11::PAGE);
        c.frame(
            chart_x,
            chart_y,
            chart_x + 50,
            chart_y + 34,
            [0xc0, 0xc0, 0xc0],
        );
        for (k, bar) in [14, 22, 10, 26, 18].into_iter().enumerate() {
            let bx = chart_x + 5 + k as i32 * 9;
            c.fill(bx, chart_y + 30 - bar, bx + 6, chart_y + 30, green);
        }
    }
}

/// A plain page with a menu line and black text.
fn notepad(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    c.fill(x0, y0, x1, y0 + 8, [0xf9, 0xf9, 0xf9]);
    for k in 0..3 {
        c.fill(
            x0 + 4 + k * 14,
            y0 + 3,
            x0 + 14 + k * 14,
            y0 + 4,
            win11::INK_SOFT,
        );
    }
    c.fill(x0, y0 + 8, x1, y0 + 9, [0xe5, 0xe5, 0xe5]);
    text_lines(c, x0 + 5, y0 + 13, y1 - 8, x1 - x0 - 12, 5, win11::INK);
    c.fill(x0, y1 - 6, x1, y1, [0xf3, 0xf3, 0xf3]);
}

/// A dark player: a pixel-art picture (a green hill under a blue sky), then
/// a progress line and its button.
fn media_player(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    c.fill(x0, y0, x1, y1, [0x10, 0x10, 0x10]);
    let controls = PLAYER_CONTROLS_H;
    valley(c, [x0 + 2, y0 + 2, x1 - 2, y1 - controls]);
    let py = y1 - controls + 4;
    c.fill(x0 + 8, py, x1 - 8, py + 1, [0x55, 0x55, 0x55]);
    c.fill(
        x0 + 8,
        py,
        x0 + 8 + (x1 - x0 - 16) * 2 / 5,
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

/// The size of a "pixel" in the pixel-art picture, in drawing pixels.
const ART_PX: i32 = 3;

/// A rolling green hill under a blue sky in pixel art, as Windows XP's default wallpaper:
/// the sky from deep blue to pale at the horizon, one broad hill with a lighter crest and
/// grass darkening towards the bottom, the gradients dithered (ordered, 4 × 4), on a
/// coarse grid of [`ART_PX`].
fn valley(c: &mut Canvas, [x0, y0, x1, y1]: [i32; 4]) {
    const SKY: [[u8; 3]; 4] = [
        [0x1c, 0x5a, 0xc8],
        [0x3a, 0x7a, 0xd8],
        [0x5e, 0x9c, 0xe6],
        [0x8c, 0xc0, 0xf2],
    ];
    const CREST: [u8; 3] = [0x8c, 0xd0, 0x40];
    const GRASS: [[u8; 3]; 3] = [[0x6a, 0xb8, 0x2e], [0x4e, 0x9c, 0x22], [0x36, 0x80, 0x18]];
    let (w, h) = (x1 - x0, y1 - y0);
    if w < ART_PX * 4 || h < ART_PX * 4 {
        return;
    }
    let (cols, rows) = (w / ART_PX, h / ART_PX);
    // The hill's top in rows: one broad dome, highest left of centre, falling gently to
    // the right.
    let crest = |col: i32| {
        let t = col as f32 / cols as f32;
        (rows as f32 * (0.62 - 0.2 * (-((t - 0.38) / 0.42).powi(2)).exp())).round() as i32
    };
    let horizon = (0..cols).map(crest).max().unwrap_or(rows).max(1);
    // Ordered (Bayer 4 × 4) dithering: a smooth gradient through `palette` at `pos`
    // (0 at its first colour, 1 at its last), each art pixel taking the nearer of the two
    // colours around it by its place in the matrix, so the bands blend evenly.
    const BAYER: [[f32; 4]; 4] = [
        [0.0, 8.0, 2.0, 10.0],
        [12.0, 4.0, 14.0, 6.0],
        [3.0, 11.0, 1.0, 9.0],
        [15.0, 7.0, 13.0, 5.0],
    ];
    let dither = |palette: &[[u8; 3]], pos: f32, col: i32, row: i32| -> [u8; 3] {
        let last = palette.len() - 1;
        let at = pos.clamp(0.0, 1.0) * last as f32;
        let base = (at.floor() as usize).min(last);
        let threshold = (BAYER[(row & 3) as usize][(col & 3) as usize] + 0.5) / 16.0;
        let pick = if at - base as f32 > threshold {
            (base + 1).min(last)
        } else {
            base
        };
        palette[pick]
    };
    for col in 0..cols {
        let top = crest(col);
        for row in 0..rows {
            let colour = if row == top {
                CREST
            } else if row > top {
                // Grass darkening from the crest to the bottom.
                let depth = (row - top) as f32 / (rows - top).max(1) as f32;
                dither(&GRASS, depth, col, row)
            } else {
                // The sky from deep blue at the top to pale at the horizon (the hill's
                // lowest edge), level whatever the hill does.
                dither(&SKY, row as f32 / horizon as f32, col, row)
            };
            let (x, y) = (x0 + col * ART_PX, y0 + row * ART_PX);
            c.fill(x, y, (x + ART_PX).min(x1), (y + ART_PX).min(y1), colour);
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
        Kind::Spreadsheet,
        Kind::Notepad,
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

/// The picture the walk shows as media, in the throwaway images folder.
const PICTURE_NAME: &str = "demo-valley.png";
/// Its size: full HD, the most common screen, so Fit and Cover look as on one.
const PICTURE_SIZE: (i32, i32) = (1920, 1080);

/// Draws the valley ([`valley`]) as a picture, saves it in the images folder and makes it
/// the media, as picking a file would.
fn load_picture(app: &mut SeraphimApp, ctx: &Context) {
    let (w, h) = PICTURE_SIZE;
    let mut c = Canvas {
        w,
        h,
        px: vec![Color32::BLACK; (w * h) as usize],
        clip: None,
    };
    valley(&mut c, [0, 0, w, h]);
    let rgba: Vec<u8> = c.px.iter().flat_map(|p| p.to_array()).collect();
    let dir = app.startup.dirs.images();
    let saved = std::fs::create_dir_all(&dir).and_then(|()| {
        image::save_buffer(
            dir.join(PICTURE_NAME),
            &rgba,
            w as u32,
            h as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(std::io::Error::other)
    });
    match saved {
        Ok(()) => app.dispatch(ctx, Command::UseRecentImage(PICTURE_NAME.into())),
        Err(e) => tracing::error!("demo picture: {e}"),
    }
}

/// Display 1's GDI name, which the Show panel scenes work on.
fn display_1(app: &SeraphimApp) -> Option<String> {
    app.monitors()
        .iter()
        .find(|m| m.number == 1)
        .map(|m| m.gdi_name.clone())
}

/// A change to display 1's screen.
fn screen_1(app: &mut SeraphimApp, ctx: &Context, e: crate::app::ScreenEdit) {
    if let Some(g) = display_1(app) {
        app.dispatch(ctx, Command::Screen(g, e));
    }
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
        if let Some(portrait) = ms.iter().find(|m| m.number == 3) {
            app.selected = Some(portrait.key.clone());
            app.dispatch(
                ctx,
                Command::StageRotation(portrait.key.clone(), Rotation::Landscape),
            );
        }
        if let Some(wide) = ms.iter().find(|m| m.number == 2) {
            let mode = seraphim_core::model::Mode {
                refresh_mhz: 120_000,
                ..wide.mode
            };
            app.dispatch(ctx, Command::StageMode(wide.key.clone(), mode));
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
        // picture), on display 1 with a countdown, its message and the bells at zero.
        app.settings.sounds.bells_at_zero = true;
        let Some(m) = app.monitors().iter().find(|m| m.number == 1).cloned() else {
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
        load_picture(app, ctx);
        screen_1(app, ctx, ScreenEdit::Media(true));
        screen_1(
            app,
            ctx,
            ScreenEdit::Mask(Some(seraphim_core::show::Mask::Aspect { w: 4, h: 3 })),
        );
        if let Some(g) = display_1(app) {
            app.dispatch(
                ctx,
                Command::ShowPattern {
                    gdi_name: g,
                    pattern: Some(seraphim_core::patterns::Pattern::Grid),
                },
            );
        }
        screen_1(app, ctx, ScreenEdit::StageAll(true));
    }),
    ("16-show-live", |app, ctx, frame| {
        if frame == 0 {
            screen_1(app, ctx, crate::app::ScreenEdit::StageAll(false));
        }
    }),
    ("17-show-clock", |app, ctx, frame| {
        if frame == 0 {
            screen_1(
                app,
                ctx,
                crate::app::ScreenEdit::Clock(Some(ClockMode::Clock)),
            );
        }
    }),
    ("18-show-stopwatch", |app, ctx, frame| {
        if frame == 0 {
            use crate::app::ScreenEdit;
            screen_1(app, ctx, ScreenEdit::Clock(Some(ClockMode::Stopwatch)));
            screen_1(app, ctx, ScreenEdit::StartPause);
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
            // What the Show panel scenes set taken off, so display 1 is as in mockup 10.
            for section in Section::ALL {
                screen_1(app, ctx, crate::app::ScreenEdit::Clear(section));
            }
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
    // The PJLink tab: the fields, what went wrong, then linked, and its Power row.
    ("25-pjlink-connect", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::OpenPatternWindow(None));
            app.settings.ui.inspector_tab = InspectorTab::PjLink;
            if let Some(key) = projector_key(app) {
                app.dispatch(ctx, Command::Select(key));
            }
        }
    }),
    ("26-pjlink-linked", |app, _, frame| {
        if frame == 0
            && let Some(key) = projector_key(app)
        {
            app.link_projector(&key, PROJECTOR_AT);
            app.set_projector_status(PROJECTOR_AT, projector(seraphim_core::pjlink::Power::On));
        }
    }),
    ("27-projector-power", |app, _, _| {
        app.settings.ui.inspector_tab = InspectorTab::Settings;
    }),
    ("28-projector-standby", |app, ctx, frame| {
        if frame == 0
            && let Some(key) = projector_key(app)
        {
            app.dispatch(
                ctx,
                Command::PowerProjector(key, seraphim_core::projector::Target::Standby),
            );
        }
    }),
    // A setup's projector that's off: its power button, then warming up.
    ("29-projector-off", |app, ctx, frame| {
        if frame != 0 {
            return;
        }
        app.dispatch(ctx, Command::Confirmed(false));
        let Some(mut p) = app.active_profile().cloned() else {
            return;
        };
        let Some(d) = p.displays.iter().find(|d| d.key.pnp_id == "SEC").cloned() else {
            return;
        };
        let mut off = d;
        off.key.serial = Some(0x5006);
        off.name = "HALL-RIGHT".into();
        off.mirror_of = None;
        // Right of all the others.
        off.x = 7400;
        off.y = 0;
        off.power_on = true;
        let key = off.key.clone();
        p.displays.push(off);
        app.store_profile(p);
        app.link_projector(&key, PROJECTOR_OFF_AT);
        app.set_projector_status(
            PROJECTOR_OFF_AT,
            projector(seraphim_core::pjlink::Power::Standby),
        );
        app.settings.ui.inspector_tab = InspectorTab::PjLink;
        app.dispatch(ctx, Command::Select(key));
    }),
    ("30-projector-warming", |app, ctx, frame| {
        if frame == 0
            && let Some(key) = app.selected.clone()
        {
            app.dispatch(
                ctx,
                Command::PowerProjector(key, seraphim_core::projector::Target::On),
            );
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
