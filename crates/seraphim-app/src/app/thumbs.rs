//! The displays' small pictures for the layout on devices in control
//! (`seraphim_remote`, `/thumb/`): captured as the previews are, on a thread of their own,
//! and only while a device shows them.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use seraphim_core::pixels::Region;
use seraphim_core::remote::picture::{Format, Picture};
use seraphim_remote::{Server, ThumbsOut};
use seraphim_win::capture::{Capture, Patch, Target};
use seraphim_win::live::Source;

/// How wide they are at least, px: a tile on a tablet is about this many of its own pixels.
const WIDTH: u32 = 320;
/// JPEG quality, of 100: text isn't read at this size, and each is about 10 KB.
const QUALITY: u8 = 60;
/// How long after the thread couldn't start it's tried again.
const RETRY: Duration = Duration::from_secs(10);

enum Msg {
    /// A capture has something new.
    Frame,
    /// What to capture, by the ids devices ask with.
    Want(Vec<(String, Target)>),
    Stop,
}

/// Handle to the thread; dropped, it stops, and every capture with it.
struct Worker(Sender<Msg>, JoinHandle<()>);

impl Drop for Worker {
    fn drop(&mut self) {
        // Not waited for: closing the captures takes a moment.
        let _ = self.0.send(Msg::Stop);
    }
}

#[derive(Default)]
pub(super) struct Thumbs {
    worker: Option<Worker>,
    sent: Vec<(String, Target)>,
    failed: Option<Instant>,
}

impl Thumbs {
    /// The displays changed: every capture starts again, as one of a display that was away
    /// may stay silent though it's back where it was.
    pub(super) fn displays_changed(&mut self) {
        *self = Self::default();
    }

    /// Starts and stops them, as devices ask for them or no longer do. `sources`: the
    /// displays whose desktops may be sent now. Whether any is captured, to look again when
    /// no device may want it any more.
    pub(super) fn tick(&mut self, server: &Server, sources: &HashMap<String, Source>) -> bool {
        let wanted = server.watched_thumbs();
        let mut targets: Vec<(String, Target)> = wanted
            .into_iter()
            .filter_map(|(id, fps)| {
                // A display's own, never two joined ones: the layout has a tile for each.
                let [part] = sources.get(&id)?.parts.as_slice() else {
                    return None;
                };
                let target = Target {
                    gdi_name: part.gdi_name.clone(),
                    rect: part.rect,
                    width: WIDTH,
                    interval_ms: 1000 / fps.max(1),
                    cursor: false,
                };
                Some((id, target))
            })
            .collect();
        if targets.is_empty() {
            self.worker = None;
            self.sent.clear();
            return false;
        }
        targets.sort_by(|a, b| a.0.cmp(&b.0));
        // It ends by itself only when it can't capture.
        if self.worker.as_ref().is_some_and(|w| w.1.is_finished()) {
            self.worker = None;
            self.failed = Some(Instant::now());
        }
        if self.worker.is_none() && self.failed.is_none_or(|at| at.elapsed() >= RETRY) {
            self.worker = start(server.thumbs())
                .inspect_err(|e| tracing::error!(error = %e, "small pictures not started"))
                .ok();
            self.failed = self.worker.is_none().then(Instant::now);
            self.sent.clear();
        }
        if let Some(w) = self.worker.as_ref().filter(|_| self.sent != targets) {
            let _ = w.0.send(Msg::Want(targets.clone()));
            self.sent = targets;
        }
        true
    }
}

fn start(out: ThumbsOut) -> std::io::Result<Worker> {
    let (tx, rx) = channel();
    let frame = tx.clone();
    let thread = std::thread::Builder::new()
        .name("thumbs".into())
        .spawn(move || {
            let capture = Capture::start(move || {
                let _ = frame.send(Msg::Frame);
            });
            match capture {
                Ok(c) => run(&rx, &c, &out),
                Err(e) => tracing::error!(error = %e, "small pictures not captured"),
            }
        })?;
    Ok(Worker(tx, thread))
}

/// A display's picture so far: only what changed comes from the capture.
#[derive(Default)]
struct Image {
    size: (u32, u32),
    rgb: Vec<u8>,
}

fn run(rx: &Receiver<Msg>, capture: &Capture, out: &ThumbsOut) {
    let mut wanted: Vec<(String, Target)> = Vec::new();
    let mut images: HashMap<String, Image> = HashMap::new();
    while let Ok(msg) = rx.recv() {
        match msg {
            Msg::Stop => return,
            Msg::Want(targets) => {
                capture.set_targets(targets.iter().map(|(_, t)| t.clone()).collect());
                images.retain(|id, _| targets.iter().any(|(t, _)| t == id));
                wanted = targets;
            }
            Msg::Frame => {
                for (id, target) in &wanted {
                    let image = images.entry(id.clone()).or_default();
                    let have = (!image.rgb.is_empty()).then_some(image.size);
                    let Some(update) = capture.take(&target.gdi_name, have) else {
                        continue;
                    };
                    image.resize((update.width, update.height));
                    for p in &update.patches {
                        image.patch(p);
                    }
                    match image.jpeg() {
                        Ok(p) => out.put(id, p),
                        Err(e) => tracing::warn!(error = %e, "a small picture not made"),
                    }
                }
            }
        }
    }
}

impl Image {
    fn resize(&mut self, size: (u32, u32)) {
        if self.size != size {
            self.size = size;
            self.rgb = vec![0; size.0 as usize * size.1 as usize * 3];
        }
    }

    fn patch(&mut self, p: &Patch) {
        let Region { x, y, w, .. } = p.region;
        let (x, y, w) = (x as usize, y as usize, w as usize);
        let across = self.size.0 as usize;
        for (i, row) in p.rgba.chunks_exact((w * 4).max(1)).enumerate() {
            let from = ((y + i) * across + x) * 3;
            let Some(to) = self.rgb.get_mut(from..from + w * 3) else {
                return;
            };
            for (to, px) in to.chunks_exact_mut(3).zip(row.chunks_exact(4)) {
                to.copy_from_slice(&px[..3]);
            }
        }
    }

    fn jpeg(&self) -> image::ImageResult<Picture> {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, QUALITY).encode(
            &self.rgb,
            self.size.0,
            self.size.1,
            image::ExtendedColorType::Rgb8,
        )?;
        Ok(Picture::new(Format::Jpeg, bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_lands_in_its_place() {
        let mut i = Image::default();
        i.resize((3, 2));
        i.patch(&Patch {
            region: Region {
                x: 1,
                y: 1,
                w: 2,
                h: 1,
            },
            rgba: vec![1, 2, 3, 255, 4, 5, 6, 255],
        });
        assert_eq!(i.rgb[..12], [0; 12]);
        assert_eq!(i.rgb[12..], [1, 2, 3, 4, 5, 6]);
        assert!(!i.jpeg().unwrap().bytes.is_empty());
    }
}
