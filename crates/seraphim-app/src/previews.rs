//! Live previews on the UI side (docs/architecture.md, "Threads and state"): decides
//! what each monitor should be captured at, uploads what changed in each preview to an
//! egui texture once per UI frame, and remembers whether the area under Seraphim's own window is light or dark so its
//! marker can be drawn in a contrasting colour.

use std::collections::HashMap;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use seraphim_core::model::{IRect, Monitor};
use seraphim_core::pixels::Region;
use seraphim_win::capture::{Capture, Target};

/// Above this mean luminance (0–1) what's under Seraphim's window counts as light, and
/// its marker is drawn dark: a little past the middle, as mid-grey text on mid-grey reads
/// better light.
pub const LIGHT_UNDER_SELF: f32 = 0.55;

/// Egui memory key where the canvas leaves each tile's width in physical pixels.
pub const TILE_PX_KEY: &str = "preview_tile_px";
/// Thumbnail width in the Tabular view, physical px.
pub const THUMB_PX: u32 = 136;

pub struct Previews {
    capture: Option<Capture>,
    textures: HashMap<String, TextureHandle>,
    /// Per monitor: is the preview light where Seraphim's window is?
    light_under_self: HashMap<String, bool>,
    /// Where Seraphim's window was when `light_under_self` was last sampled.
    sampled_at: Option<IRect>,
    sent: Option<Vec<Target>>,
    /// When each preview last changed, for the adaptive frame rate.
    changed_at: HashMap<String, std::time::Instant>,
    /// When frames arrived over the last second, all previews together, for the FPS
    /// readout.
    frames: std::collections::VecDeque<std::time::Instant>,
}

impl Previews {
    pub fn new(ctx: &Context) -> Self {
        let repaint = ctx.clone();
        let capture = Capture::start(move || repaint.request_repaint())
            .inspect_err(|e| tracing::error!("capture thread: {e}"))
            .ok();
        Self {
            capture,
            textures: HashMap::new(),
            light_under_self: HashMap::new(),
            sampled_at: None,
            sent: None,
            changed_at: HashMap::new(),
            frames: std::collections::VecDeque::new(),
        }
    }

    /// No capture: pictures are put in with [`Previews::set_still`] (demo mode).
    pub fn still() -> Self {
        Self {
            capture: None,
            textures: HashMap::new(),
            light_under_self: HashMap::new(),
            sampled_at: None,
            sent: None,
            changed_at: HashMap::new(),
            frames: std::collections::VecDeque::new(),
        }
    }

    /// How long since `gdi_name`'s preview last changed (zero before its first frame).
    pub fn still_for(&self, gdi_name: &str) -> std::time::Duration {
        self.changed_at
            .get(gdi_name)
            .map_or(std::time::Duration::ZERO, std::time::Instant::elapsed)
    }

    /// Preview frames received over the last second, all monitors together: what the
    /// FPS readout shows.
    pub fn fps(&self) -> usize {
        let second = std::time::Duration::from_secs(1);
        self.frames.iter().filter(|t| t.elapsed() <= second).count()
    }

    pub fn set_still(&mut self, gdi_name: &str, texture: TextureHandle) {
        self.textures.insert(gdi_name.to_owned(), texture);
    }

    /// Takes out a picture put in with [`Previews::set_still`].
    pub fn drop_still(&mut self, gdi_name: &str) {
        self.textures.remove(gdi_name);
    }

    /// After a display change: every capture starts afresh (a monitor that came back is
    /// a new capture source); the textures stay until new frames replace them.
    pub fn displays_changed(&mut self) {
        if let Some(c) = &self.capture {
            c.restart();
            self.sent = None;
        }
    }

    /// Sends the wanted capture set if it changed.
    pub fn sync(&mut self, targets: Vec<Target>) {
        if self.sent.as_ref() == Some(&targets) {
            return;
        }
        if targets.is_empty() {
            self.textures.clear();
            self.light_under_self.clear();
        }
        let live: Vec<&str> = targets.iter().map(|t| t.gdi_name.as_str()).collect();
        self.textures.retain(|k, _| live.contains(&k.as_str()));
        if let Some(c) = &self.capture {
            c.set_targets(targets.clone());
        }
        self.sent = Some(targets);
    }

    /// Uploads what changed in each preview: only the changed parts when the texture is
    /// already there, the whole image otherwise.
    pub fn upload(&mut self, ctx: &Context, monitors: &[Monitor], self_rect: Option<IRect>) {
        let Some(capture) = &self.capture else { return };
        let self_moved = self_rect != self.sampled_at;
        self.sampled_at = self_rect;
        for m in monitors {
            let have = self.textures.get(&m.gdi_name).map(|t| {
                let [w, h] = t.size();
                (w as u32, h as u32)
            });
            let update = capture.take(&m.gdi_name, have);
            // When the preview changed, or Seraphim's window moved: left out of capture
            // (or covered by its marker), moving it over a still screen changes nothing
            // there.
            let size = update.as_ref().map(|u| (u.width, u.height)).or(have);
            if (update.is_some() || self_moved)
                && let Some((pw, ph)) = size
                && let Some(w) = self_rect.and_then(|w| intersect(w, m.rect))
            {
                // Sample the middle third of Seraphim's window, in preview pixels.
                let sx = |x: i32| {
                    ((x - m.rect.x).max(0) as u64 * u64::from(pw) / m.rect.w.max(1) as u64) as u32
                };
                let sy = |y: i32| {
                    ((y - m.rect.y).max(0) as u64 * u64::from(ph) / m.rect.h.max(1) as u64) as u32
                };
                let (x0, x1) = (sx(w.x + w.w / 3), sx(w.right() - w.w / 3));
                let (y0, y1) = (sy(w.y + w.h / 3), sy(w.bottom() - w.h / 3));
                if let Some(lum) =
                    capture.mean_luminance(&m.gdi_name, x0, y0, x1.max(x0 + 1), y1.max(y0 + 1))
                {
                    self.light_under_self
                        .insert(m.gdi_name.clone(), lum > LIGHT_UNDER_SELF);
                }
            }
            let Some(update) = update else {
                continue;
            };
            let now = std::time::Instant::now();
            self.changed_at.insert(m.gdi_name.clone(), now);
            self.frames.push_back(now);
            while self
                .frames
                .front()
                .is_some_and(|t| now.duration_since(*t) > std::time::Duration::from_secs(1))
            {
                self.frames.pop_front();
            }
            let whole = Region::full(update.width, update.height);
            for patch in update.patches {
                let r = patch.region;
                let image =
                    ColorImage::new([r.w as usize, r.h as usize], opaque_pixels(patch.rgba));
                match self.textures.get_mut(&m.gdi_name) {
                    Some(t) if r != whole => {
                        t.set_partial([r.x as usize, r.y as usize], image, TextureOptions::LINEAR);
                    }
                    Some(t) => t.set(image, TextureOptions::LINEAR),
                    None => {
                        let t = ctx.load_texture(
                            format!("preview {}", m.gdi_name),
                            image,
                            TextureOptions::LINEAR,
                        );
                        self.textures.insert(m.gdi_name.clone(), t);
                    }
                }
            }
        }
    }

    pub fn texture(&self, gdi_name: &str) -> Option<&TextureHandle> {
        self.textures.get(gdi_name)
    }

    /// Demo mode: what's under Seraphim's made-up window on a drawn desktop.
    pub fn set_light_under_self(&mut self, gdi_name: &str, light: bool) {
        self.light_under_self.insert(gdi_name.to_owned(), light);
    }

    pub fn light_under_self(&self, gdi_name: &str) -> bool {
        self.light_under_self
            .get(gdi_name)
            .copied()
            .unwrap_or(false)
    }

    /// For Settings → Debug.
    pub fn debug_summary(&self) -> String {
        let mut s = format!(
            "capture thread: {}\n",
            if self.capture.is_some() {
                "running"
            } else {
                "not started"
            }
        );
        match &self.sent {
            Some(ts) if !ts.is_empty() => {
                for t in ts {
                    let tex = self.textures.get(&t.gdi_name).map(|t| t.size());
                    s.push_str(&format!(
                        "{}: width {} px, every {} ms, cursor {}, texture {:?}\n",
                        t.gdi_name, t.width, t.interval_ms, t.cursor, tex
                    ));
                }
            }
            _ => s.push_str("no monitors being captured\n"),
        }
        s
    }
}

/// Opaque RGBA8 bytes as egui pixels, reusing the buffer when it can.
///
/// The capture thread makes every pixel opaque, so its bytes are already egui's
/// premultiplied `Color32`s. Only an unexpected buffer (not a whole number of pixels) is
/// copied.
fn opaque_pixels(rgba: Vec<u8>) -> Vec<egui::Color32> {
    bytemuck::allocation::try_cast_vec(rgba).unwrap_or_else(|(_, rgba)| {
        rgba.chunks_exact(4)
            .map(|p| egui::Color32::from_rgb(p[0], p[1], p[2]))
            .collect()
    })
}

/// Overlap of two rectangles, if any.
pub fn intersect(a: IRect, b: IRect) -> Option<IRect> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    (x1 > x0 && y1 > y0).then(|| IRect::new(x0, y0, x1 - x0, y1 - y0))
}
