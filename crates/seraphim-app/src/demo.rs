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

/// A made-up desktop: a gradient wallpaper, a couple of windows and a taskbar.
fn desktop(m: &Monitor) -> ColorImage {
    let w = 640usize;
    let h = ((w as f32) * m.rect.h as f32 / m.rect.w.max(1) as f32)
        .round()
        .max(1.0) as usize;
    let (a, b): ([u8; 3], [u8; 3]) = match m.number % 4 {
        1 => ([0x1f, 0x3b, 0x73], [0x6b, 0x3f, 0x8f]),
        2 => ([0x0f, 0x4c, 0x5c], [0x2a, 0x9d, 0x8f]),
        3 => ([0x5c, 0x2a, 0x1f], [0xd9, 0x8c, 0x3f]),
        _ => ([0x20, 0x20, 0x28], [0x4a, 0x55, 0x68]),
    };
    let mut px = vec![Color32::BLACK; w * h];
    for y in 0..h {
        for x in 0..w {
            let t = (x as f32 / w as f32 * 0.6 + y as f32 / h as f32 * 0.4).clamp(0.0, 1.0);
            let c = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) as u8;
            px[y * w + x] = Color32::from_rgb(c(0), c(1), c(2));
        }
    }
    let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32, color: Color32| {
        let (x0, x1) = ((x0 * w as f32) as usize, ((x1 * w as f32) as usize).min(w));
        let (y0, y1) = ((y0 * h as f32) as usize, ((y1 * h as f32) as usize).min(h));
        for y in y0..y1 {
            for x in x0..x1 {
                px[y * w + x] = color;
            }
        }
    };
    // Windows: body, then a title bar.
    let windows = window_fractions(m.rect.h > m.rect.w);
    for (i, &(x0, y0, x1, y1)) in windows.iter().enumerate() {
        let body = if i == 0 {
            Color32::from_rgb(0xf3, 0xf3, 0xf3)
        } else {
            Color32::from_rgb(0x2b, 0x2b, 0x2b)
        };
        rect(x0, y0, x1, y1, body);
        rect(x0, y0, x1, y0 + 0.05, Color32::from_rgb(0x20, 0x20, 0x20));
        // A few lines of "text".
        let line = if i == 0 {
            Color32::from_rgb(0xc8, 0xc8, 0xc8)
        } else {
            Color32::from_rgb(0x55, 0x55, 0x55)
        };
        let mut y = y0 + 0.10;
        while y + 0.02 < y1 - 0.04 {
            rect(x0 + 0.04, y, x1 - 0.12, y + 0.015, line);
            y += 0.05;
        }
    }
    rect(0.0, 0.95, 1.0, 1.0, Color32::from_rgb(0x1c, 0x1c, 0x1c));
    rect(0.47, 0.96, 0.53, 0.99, Color32::from_rgb(0x45, 0x89, 0xff));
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
