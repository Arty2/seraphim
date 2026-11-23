//! `seraphim --demo`: made-up monitors (`seraphim_core::demo`), audio and DDC/CI values,
//! and drawn desktops instead of live previews, so the whole UI can be seen without the
//! hardware. Nothing reads or changes the real displays, audio or shortcuts; settings go
//! to a throwaway folder.
//!
//! `--screenshots <dir>` also walks through the main views, saves a PNG of each from
//! inside the app (egui's screenshot command, no screen capture), and quits. CI runs it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use egui::{Color32, ColorImage, Context, TextureOptions};
use seraphim_core::model::{Monitor, Rotation};
use seraphim_core::settings::{CanvasUnits, InspectorTab, SettingsSection, View};

use crate::app::{Command, SeraphimApp};

/// What `--demo` was asked for.
pub struct DemoRun {
    pub screenshots: Option<PathBuf>,
}

/// Puts the demo data in place, and starts the screenshot walk if asked.
pub fn load(app: &mut SeraphimApp, ctx: &Context) {
    let monitors = seraphim_core::demo::monitors();
    let audio = seraphim_core::demo::audio(&monitors);
    let ddc = seraphim_core::demo::ddc(&monitors).into_iter().collect();
    for m in monitors.iter().filter(|m| m.mirror_of.is_none()) {
        let image = desktop(m);
        let tex = ctx.load_texture(
            format!("demo {}", m.gdi_name),
            image,
            TextureOptions::LINEAR,
        );
        app.previews.set_still(&m.gdi_name, tex);
    }
    app.windows = windows(&monitors);
    app.set_demo_state(monitors, audio, ddc);
    let dir = app
        .startup
        .demo
        .as_ref()
        .and_then(|d| d.screenshots.clone());
    if let Some(dir) = dir {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::error!("screenshots folder {}: {e}", dir.display());
        }
        app.shots = Some(Shots::new(dir));
    }
    tracing::info!("demo mode");
}

/// The drawn desktops' windows, as Interactive mode sees them (front ones first).
fn window_fractions(portrait: bool) -> [(f32, f32, f32, f32); 2] {
    if portrait {
        [(0.08, 0.06, 0.92, 0.48), (0.12, 0.54, 0.88, 0.88)]
    } else {
        [(0.06, 0.08, 0.58, 0.78), (0.46, 0.22, 0.94, 0.86)]
    }
}

fn windows(monitors: &[Monitor]) -> Vec<seraphim_win::winlist::TopWindow> {
    const TITLES: [[&str; 2]; 4] = [
        ["Notes", "Terminal"],
        ["Mail", "Music"],
        ["Documents", "Calendar"],
        ["Browser", "Chat"],
    ];
    let mut out = Vec::new();
    for m in monitors.iter().filter(|m| m.mirror_of.is_none()) {
        let fr = window_fractions(m.rect.h > m.rect.w);
        // The second window is drawn on top.
        for i in [1usize, 0] {
            let (x0, y0, x1, y1) = fr[i];
            let r = &m.rect;
            out.push(seraphim_win::winlist::TopWindow {
                hwnd: (m.number as isize) * 10 + i as isize,
                title: TITLES[(m.number as usize - 1) % 4][i].to_owned(),
                rect: seraphim_core::model::IRect::new(
                    r.x + (x0 * r.w as f32) as i32,
                    r.y + (y0 * r.h as f32) as i32,
                    ((x1 - x0) * r.w as f32) as i32,
                    ((y1 - y0) * r.h as f32) as i32,
                ),
                maximized: false,
                elevated: false,
            });
        }
    }
    out
}

/// Colours from the Tango palette (tango.freedesktop.org), which the made-up desktops
/// are drawn in: flat fills, 1 px dark outlines, no glossy gradients.
mod tango {
    pub const SKY_BLUE: [[u8; 3]; 3] = [[0x72, 0x9f, 0xcf], [0x34, 0x65, 0xa4], [0x20, 0x4a, 0x87]];
    pub const CHAMELEON: [[u8; 3]; 3] =
        [[0x8a, 0xe2, 0x34], [0x73, 0xd2, 0x16], [0x4e, 0x9a, 0x06]];
    pub const PLUM: [[u8; 3]; 3] = [[0xad, 0x7f, 0xa8], [0x75, 0x50, 0x7b], [0x5c, 0x35, 0x66]];
    pub const CHOCOLATE: [[u8; 3]; 3] =
        [[0xe9, 0xb9, 0x6e], [0xc1, 0x7d, 0x11], [0x8f, 0x59, 0x02]];
    /// Aluminium, light to dark: eeeeec, d3d7cf, babdb6, 888a85, 555753, 2e3436.
    pub const ALUMINIUM: [[u8; 3]; 6] = [
        [0xee, 0xee, 0xec],
        [0xd3, 0xd7, 0xcf],
        [0xba, 0xbd, 0xb6],
        [0x88, 0x8a, 0x85],
        [0x55, 0x57, 0x53],
        [0x2e, 0x34, 0x36],
    ];
}

/// A made-up desktop in the Tango style: a quiet wallpaper, two windows and a panel.
fn desktop(m: &Monitor) -> ColorImage {
    use tango::{ALUMINIUM, CHAMELEON, CHOCOLATE, PLUM, SKY_BLUE};
    let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    let w = 640usize;
    let h = ((w as f32) * m.rect.h as f32 / m.rect.w.max(1) as f32)
        .round()
        .max(1.0) as usize;
    // Each monitor its own colour: dark at the top to mid at the bottom.
    let (top, bottom) = match m.number % 4 {
        1 => (SKY_BLUE[2], SKY_BLUE[1]),
        2 => (CHAMELEON[2], [0x3e, 0x7a, 0x05]),
        3 => (CHOCOLATE[2], CHOCOLATE[1]),
        _ => (PLUM[2], PLUM[1]),
    };
    let mut px = vec![Color32::BLACK; w * h];
    for y in 0..h {
        let t = y as f32 / h as f32;
        let c =
            |i: usize| (f32::from(top[i]) + (f32::from(bottom[i]) - f32::from(top[i])) * t) as u8;
        let row = Color32::from_rgb(c(0), c(1), c(2));
        px[y * w..(y + 1) * w].fill(row);
    }
    let to_px = |x: f32, y: f32| ((x * w as f32) as usize, (y * h as f32) as usize);
    let mut fill = |x0: usize, y0: usize, x1: usize, y1: usize, color: Color32| {
        for y in y0..y1.min(h) {
            for x in x0..x1.min(w) {
                px[y * w + x] = color;
            }
        }
    };
    // Windows, back one first: outline, title bar (blue when in front), toolbar, page.
    let windows = window_fractions(m.rect.h > m.rect.w);
    // Fixed sizes on the 640 px drawing, whatever the monitor's shape (previews show it
    // at a few hundred pixels: details smaller than this vanish).
    let title_h = 16;
    let tool_h = 10;
    for (i, &(fx0, fy0, fx1, fy1)) in windows.iter().enumerate() {
        let front = i == 1;
        let (x0, y0) = to_px(fx0, fy0);
        let (x1, y1) = to_px(fx1, fy1);
        let title = if front {
            SKY_BLUE
        } else {
            [ALUMINIUM[2], ALUMINIUM[3], ALUMINIUM[4]]
        };
        fill(x0, y0, x1, y1, rgb(ALUMINIUM[5]));
        // Title bar with a lighter top edge, and its title as a light bar.
        fill(x0 + 1, y0 + 1, x1 - 1, y0 + title_h, rgb(title[1]));
        fill(x0 + 1, y0 + 1, x1 - 1, y0 + 2, rgb(title[0]));
        let text_w = ((x1 - x0) / 4).max(4);
        let mid = y0 + title_h / 2;
        fill(x0 + 8, mid - 2, x0 + 8 + text_w, mid + 2, rgb(ALUMINIUM[0]));
        // Close button: a square in the title bar's darker shade.
        let b = title_h - 6;
        fill(x1 - 3 - b, y0 + 3, x1 - 3, y0 + 3 + b, rgb(title[2]));
        // Toolbar strip with a dividing line, then the page.
        let ty = y0 + title_h;
        fill(x0 + 1, ty, x1 - 1, ty + tool_h, rgb(ALUMINIUM[1]));
        fill(
            x0 + 1,
            ty + tool_h,
            x1 - 1,
            ty + tool_h + 1,
            rgb(ALUMINIUM[2]),
        );
        let page_y = ty + tool_h + 1;
        fill(x0 + 1, page_y, x1 - 1, y1 - 1, rgb(ALUMINIUM[0]));
        // Paragraphs of "text": a darker heading, two full lines, a short one.
        let mut y = page_y + 10;
        let mut n = 0;
        while y + 4 < y1.saturating_sub(10) {
            let right = match n % 4 {
                0 => x0 + (x1 - x0) * 2 / 5,
                3 => x0 + (x1 - x0) * 3 / 5,
                _ => x1 - 12,
            };
            let shade = if n % 4 == 0 {
                ALUMINIUM[4]
            } else {
                ALUMINIUM[2]
            };
            fill(x0 + 10, y, right, y + 4, rgb(shade));
            y += if n % 4 == 3 { 18 } else { 10 };
            n += 1;
        }
    }
    // The panel: light, with a highlight on top and the active task in blue.
    let panel = 20;
    let py = h.saturating_sub(panel);
    fill(0, py, w, h, rgb(ALUMINIUM[1]));
    fill(0, py, w, py + 1, rgb(ALUMINIUM[3]));
    fill(0, py + 1, w, py + 2, rgb(ALUMINIUM[0]));
    let (bx0, _) = to_px(0.02, 0.0);
    let (bx1, _) = to_px(0.18, 0.0);
    fill(bx0, py + 3, bx1, h.saturating_sub(2), rgb(SKY_BLUE[1]));
    fill(bx0 + 1, py + 4, bx1 - 1, py + 5, rgb(SKY_BLUE[0]));
    let (cx0, _) = to_px(0.20, 0.0);
    let (cx1, _) = to_px(0.36, 0.0);
    fill(cx0, py + 3, cx1, h.saturating_sub(2), rgb(ALUMINIUM[2]));
    ColorImage::new([w, h], px)
}

/// The screenshot walk: set up a view, let it settle, save it, next.
pub struct Shots {
    dir: PathBuf,
    scene: usize,
    frame: u32,
    /// 0 idle, 1 waiting for the picture, 2 saved.
    state: Arc<AtomicU8>,
    waited: u32,
}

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
    ("14-widget", |app, ctx, frame| {
        if frame == 0 {
            app.dispatch(ctx, Command::OpenSettings(false));
            // Display 2 blacked out, as in mockup 10 (no real overlay in demo mode).
            app.dispatch(ctx, Command::ToggleBlackout(r"\\.\DISPLAY2".into()));
            app.dispatch(ctx, Command::WidgetMode);
        }
    }),
];

impl Shots {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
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
        self.scene += 1;
        self.frame = 0;
        self.waited = 0;
        self.state.store(0, Ordering::Release);
    }
}
