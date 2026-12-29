//! The media's pictures, decoded off the UI thread: the chosen one (still or animated),
//! and the small previews of recent pictures and videos.
//!
//! Windows decodes them (`seraphim_win::media`: WIC for pictures, Media Foundation for a
//! video's frame). Animated WebP and PNG, which WIC shows as stills, come from the
//! `image` crate; SVG is drawn by resvg; and the `image` crate reads what Windows can't.

use seraphim_core::remote::picture::Picture;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use seraphim_core::animation::Animation;

/// Picture files the media takes, by extension: what Windows reads (some only with
/// their Store codec installed), animated WebP and PNG, and SVG.
pub const PICTURE_TYPES: &[&str] = &[
    "png", "apng", "jpg", "jpeg", "jpe", "jfif", "bmp", "dib", "gif", "tif", "tiff", "ico", "webp",
    "heic", "heif", "avif", "jxl", "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "svg",
];

/// The largest side an SVG is drawn at: big enough for a 4K screen without scaling up.
const SVG_SIDE: u32 = 3840;

/// A decoded picture: its first (or only) frame, and all of them when it moves.
#[derive(Debug)]
pub struct Decoded {
    pub still: image::RgbaImage,
    pub animation: Option<Arc<Animation>>,
}

/// What a worker finished.
#[derive(Debug)]
pub enum Done {
    /// The chosen picture, by file name in `images\`.
    Picture {
        name: String,
        decoded: anyhow::Result<Decoded>,
    },
    /// A chosen video checked ([`Workers::check_video`]): what it is inside instead, if
    /// it isn't a video.
    VideoChecked {
        name: String,
        mismatch: Option<seraphim_core::filetype::Mismatch>,
    },
    /// The subtitle files beside the video `name` ([`Workers::beside`]): full paths.
    Beside { name: String, files: Vec<String> },
    /// A preview of a recent file (`None`: unreadable), by file name.
    Thumb { name: String, image: Option<Thumb> },
}

/// A recent file's preview.
#[derive(Debug)]
pub struct Thumb {
    pub image: egui::ColorImage,
    /// The file's own size, pixels.
    pub size: (u32, u32),
    /// The same preview, for the remote's devices.
    pub still: Option<Picture>,
}

/// A small picture (RGBA) as the remote's devices get it: a JPEG for one that's opaque,
/// else, or with `sharp` (thin lines), a PNG.
pub fn still(rgba: &[u8], width: u32, height: u32, sharp: bool) -> Option<Picture> {
    use image::ImageEncoder as _;
    use seraphim_core::remote::picture::Format;
    const JPEG_QUALITY: u8 = 80;
    // The encoders panic on a length that doesn't match.
    if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return None;
    }
    let mut out = Vec::new();
    let opaque = rgba.chunks_exact(4).all(|p| p[3] == u8::MAX);
    let (format, made) = if opaque && !sharp {
        let rgb: Vec<u8> = rgba
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let to = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY);
        let made = to.write_image(&rgb, width, height, image::ExtendedColorType::Rgb8);
        (Format::Jpeg, made)
    } else {
        let to = image::codecs::png::PngEncoder::new(&mut out);
        let made = to.write_image(rgba, width, height, image::ExtendedColorType::Rgba8);
        (Format::Png, made)
    };
    made.inspect_err(|e| tracing::warn!(error = %e, "remote: a still wasn't made"))
        .ok()?;
    Some(Picture::new(format, out))
}

/// A preview to make: name, path, size.
type ThumbJob = (String, PathBuf, u32, u32);

/// Decoding runs here, off the UI thread: the chosen picture on a thread of its own,
/// previews one after another on a single thread. Results come back through
/// [`Workers::done`]. A decoder that panics gives an error, not a missing answer.
#[derive(Debug)]
pub struct Workers {
    tx: Sender<Done>,
    rx: Receiver<Done>,
    /// The preview thread's queue, once it's started.
    thumbs: std::sync::Mutex<Option<Sender<ThumbJob>>>,
}

impl Default for Workers {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            thumbs: std::sync::Mutex::new(None),
        }
    }
}

impl Workers {
    /// Decodes the picture `name` at `path`.
    pub fn picture(&self, ctx: &egui::Context, name: String, path: PathBuf) {
        let tx = self.tx.clone();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("media-decode".into())
            .spawn(move || {
                let decoded = std::panic::catch_unwind(|| decode(&path, false))
                    .unwrap_or_else(|_panic| Err(anyhow::anyhow!("the decoder failed")));
                let _ = tx.send(Done::Picture { name, decoded });
                wake.request_repaint();
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "media decoding not started");
        }
    }

    /// Checks that the video `name` at `path` is a video inside (its first bytes), on a
    /// worker: a file on a slow share never stalls the window.
    pub fn check_video(&self, ctx: &egui::Context, name: String, path: PathBuf) {
        let tx = self.tx.clone();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("media-check".into())
            .spawn(move || {
                let mismatch = seraphim_core::filetype::read_head(&path)
                    .ok()
                    .and_then(|h| {
                        seraphim_core::filetype::check(&h, seraphim_core::filetype::Kind::Video)
                            .err()
                    });
                let _ = tx.send(Done::VideoChecked { name, mismatch });
                wake.request_repaint();
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "video check not started");
        }
    }

    /// Looks for the subtitle files beside the video `name` at `path`.
    pub fn beside(&self, ctx: &egui::Context, name: String, path: PathBuf) {
        let tx = self.tx.clone();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("media-subtitles".into())
            .spawn(move || {
                let files = files_beside(&path).unwrap_or_default();
                let _ = tx.send(Done::Beside { name, files });
                wake.request_repaint();
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "subtitles not looked for");
        }
    }

    /// Makes a `w`×`h` preview of the picture or video `name` at `path` (its first
    /// frame), queued behind the others.
    pub fn thumb(&self, ctx: &egui::Context, name: String, path: PathBuf, w: u32, h: u32) {
        let mut q = seraphim_core::locks::lock(&self.thumbs);
        if q.is_none() {
            let (jobs, rx) = channel::<ThumbJob>();
            let tx = self.tx.clone();
            let wake = ctx.clone();
            let spawned = std::thread::Builder::new()
                .name("media-thumbs".into())
                .spawn(move || {
                    for (name, path, w, h) in rx {
                        let image = std::panic::catch_unwind(|| thumb(&path, w, h)).unwrap_or(None);
                        let _ = tx.send(Done::Thumb { name, image });
                        wake.request_repaint();
                    }
                });
            match spawned {
                Ok(_) => *q = Some(jobs),
                Err(e) => {
                    tracing::error!(error = %e, "previews not started");
                    return;
                }
            }
        }
        if let Some(jobs) = q.as_ref() {
            let _ = jobs.send((name, path, w, h));
        }
    }

    /// Decodes the small `picture` that the device `name` shares, as its preview.
    pub fn shared(&self, ctx: &egui::Context, name: String, picture: Picture) {
        let tx = self.tx.clone();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("media-shared".into())
            .spawn(move || {
                let image = std::panic::catch_unwind(|| shared(&picture)).unwrap_or(None);
                // One that can't be read leaves the one before.
                if image.is_some() {
                    let _ = tx.send(Done::Thumb { name, image });
                    wake.request_repaint();
                }
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "a device's picture not decoded");
        }
    }

    /// What has finished since the last call.
    pub fn done(&self) -> Vec<Done> {
        self.rx.try_iter().collect()
    }
}

/// The subtitle files in the folder of the video at `path` that have its name.
fn files_beside(path: &Path) -> Option<Vec<String>> {
    let folder = path.parent().filter(|p| p.is_absolute())?;
    let names = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok());
    let found = seraphim_core::subtitles::beside(&path.file_name()?.to_string_lossy(), names);
    let full = |n: String| folder.join(n).to_string_lossy().into_owned();
    Some(found.into_iter().map(full).collect())
}

/// A file whose contents aren't a picture, whatever its name says.
#[derive(Debug, Clone, Copy)]
pub struct WrongContent(pub seraphim_core::filetype::Mismatch);

impl std::fmt::Display for WrongContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "not a picture: {:?}", self.0)
    }
}

impl std::error::Error for WrongContent {}

/// Decodes a picture file.
///
/// Its first bytes are checked first ([`seraphim_core::filetype`]): a file that isn't a
/// picture inside fails with [`WrongContent`], before any decoder sees it.
///
/// # Errors
///
/// When it isn't a picture, or nothing can read it; the message is for the log.
pub fn decode(path: &Path, first_only: bool) -> anyhow::Result<Decoded> {
    let head = seraphim_core::filetype::read_head(path)?;
    if let Err(m) = seraphim_core::filetype::check(&head, seraphim_core::filetype::Kind::Picture) {
        return Err(WrongContent(m).into());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if ext == "svg" {
        return svg(path).map(|still| Decoded {
            still,
            animation: None,
        });
    }
    // WIC shows animated WebP and PNG as their first frame: those come from `image`.
    if !first_only
        && matches!(ext.as_str(), "webp" | "png" | "apng")
        && let Some(a) = animated(path)
    {
        return Ok(a);
    }
    match seraphim_win::media::decode(path, first_only) {
        Ok(seraphim_win::media::Decoded::Still(p)) => {
            let still = image::RgbaImage::from_raw(p.width, p.height, flatten(p.rgba))
                .ok_or_else(|| anyhow::anyhow!("picture size"))?;
            Ok(Decoded {
                still,
                animation: None,
            })
        }
        Ok(seraphim_win::media::Decoded::Gif {
            width,
            height,
            patches,
        }) => {
            let mut a = seraphim_core::animation::compose(width, height, &patches);
            for f in &mut a.frames {
                *f = flatten(std::mem::take(f));
            }
            from_animation(a)
        }
        Err(windows) => {
            // What Windows can't read, the `image` crate may.
            let i = image::open(path).map_err(|e| anyhow::Error::new(windows).context(e))?;
            Ok(Decoded {
                still: image::RgbaImage::from_raw(
                    i.width(),
                    i.height(),
                    flatten(i.to_rgba8().into_raw()),
                )
                .unwrap_or_default(),
                animation: None,
            })
        }
    }
}

fn from_animation(a: Animation) -> anyhow::Result<Decoded> {
    let first = a
        .frames
        .first()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("no frames (or too big)"))?;
    let still = image::RgbaImage::from_raw(a.width, a.height, first)
        .ok_or_else(|| anyhow::anyhow!("frame size"))?;
    Ok(Decoded {
        still,
        animation: (a.frames.len() > 1).then(|| Arc::new(a)),
    })
}

/// An animated WebP or PNG through the `image` crate; `None` when it doesn't move (or
/// can't be read that way).
fn animated(path: &Path) -> Option<Decoded> {
    use image::AnimationDecoder;
    let file = || std::fs::File::open(path).ok().map(std::io::BufReader::new);
    let frames: image::Frames<'static> = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("webp") => {
            let d = image::codecs::webp::WebPDecoder::new(file()?).ok()?;
            if !d.has_animation() {
                return None;
            }
            d.into_frames()
        }
        _ => {
            let d = image::codecs::png::PngDecoder::new(file()?).ok()?;
            if !d.is_apng().ok()? {
                return None;
            }
            d.apng().ok()?.into_frames()
        }
    };
    let mut a = Animation {
        width: 0,
        height: 0,
        frames: Vec::new(),
        delays_ms: Vec::new(),
    };
    // Decoded one at a time, up to the memory cap: frames past it are never decoded.
    let mut bytes = 0usize;
    for f in frames {
        let Ok(f) = f else { break };
        let (w, h) = f.buffer().dimensions();
        let size = seraphim_core::animation::frame_bytes(w, h)?;
        if a.frames.is_empty() {
            (a.width, a.height) = (w, h);
        } else if bytes + size > seraphim_core::animation::MAX_BYTES
            || (w, h) != (a.width, a.height)
        {
            break;
        }
        bytes += size;
        let (n, d) = f.delay().numer_denom_ms();
        a.delays_ms
            .push(seraphim_core::animation::played_delay(n / d.max(1)));
        a.frames.push(flatten(f.into_buffer().into_raw()));
    }
    from_animation(a).ok()
}

/// How every SVG is read: pictures it embeds (`data:`) are drawn, but no file or share it
/// names is opened. An SVG is data from anywhere (a pattern, a picture); an
/// `<image href="\\server\share\x.png">` would otherwise make Windows sign in to that
/// server as the user, and any local file could be pulled into the picture.
pub fn svg_options() -> resvg::usvg::Options<'static> {
    let mut o = resvg::usvg::Options::default();
    o.image_href_resolver.resolve_string = Box::new(|_, _| None);
    o
}

/// An SVG drawn at up to [`SVG_SIDE`].
fn svg(path: &Path) -> anyhow::Result<image::RgbaImage> {
    let bytes = std::fs::read(path)?;
    let drawn = egui_extras::image::load_svg_bytes_with_size(
        &bytes,
        egui::SizeHint::Size {
            width: SVG_SIDE,
            height: SVG_SIDE,
            maintain_aspect_ratio: true,
        },
        &crate::media::svg_options(),
    )
    .map_err(anyhow::Error::msg)?;
    let [w, h] = drawn.size;
    let rgba: Vec<u8> = drawn
        .pixels
        .iter()
        .flat_map(|c| c.to_srgba_unmultiplied())
        .collect();
    image::RgbaImage::from_raw(w as u32, h as u32, flatten(rgba))
        .ok_or_else(|| anyhow::anyhow!("SVG size"))
}

/// See-through parts put over black (the screen behind media is black), leaving an
/// opaque picture: colours darkened by their transparency, so what a file hides in clear
/// pixels never shows, and previews look as the screen does.
fn flatten(mut rgba: Vec<u8>) -> Vec<u8> {
    for px in rgba.chunks_exact_mut(4) {
        let a = u16::from(px[3]);
        if a < 255 {
            for c in &mut px[..3] {
                *c = (u16::from(*c) * a / 255) as u8;
            }
            px[3] = 255;
        }
    }
    rgba
}

/// A device's own picture: no larger than it should be, whatever it says it is.
fn shared(picture: &Picture) -> Option<Thumb> {
    const MAX_SIDE: u32 = 1024;
    let bytes = std::io::Cursor::new(&*picture.bytes);
    let mut reader = image::ImageReader::with_format(bytes, image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    let size = img.dimensions();
    Some(Thumb {
        image: egui::ColorImage::from_rgba_unmultiplied(
            [size.0 as usize, size.1 as usize],
            img.as_raw(),
        ),
        size,
        still: None,
    })
}

/// A preview of a picture or a video (a frame a tenth of the way in) within `w`×`h`,
/// its shape kept.
fn thumb(path: &Path, w: u32, h: u32) -> Option<Thumb> {
    let name = path.to_string_lossy();
    let img = if seraphim_core::video::is_video(&name) {
        // The whole frame, for the video's own size; made small below.
        let p = seraphim_win::media::video_frame(path, None, u32::MAX).ok()?;
        image::RgbaImage::from_raw(p.width, p.height, p.rgba)?
    } else {
        decode(path, true).ok()?.still
    };
    let size = img.dimensions();
    let k = (f64::from(w) / f64::from(size.0.max(1)))
        .min(f64::from(h) / f64::from(size.1.max(1)))
        .min(1.0);
    let t = image::imageops::thumbnail(
        &img,
        ((f64::from(size.0) * k).round() as u32).max(1),
        ((f64::from(size.1) * k).round() as u32).max(1),
    );
    Some(Thumb {
        image: egui::ColorImage::from_rgba_unmultiplied(
            [t.width() as usize, t.height() as usize],
            t.as_raw(),
        ),
        size,
        still: still(t.as_raw(), t.width(), t.height(), false),
    })
}

/// A silent second copy of the playing video, read frame by frame on its own thread at
/// the screen's position, for the Show panel's Media picture. Dropping it ends the
/// thread.
#[derive(Debug)]
pub struct LiveVideo {
    /// The file it reads.
    pub name: String,
    /// Where the screen plays, seconds (an `f64`'s bits).
    target: Arc<std::sync::atomic::AtomicU64>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    frames: Receiver<egui::ColorImage>,
    /// The thread ended: the source couldn't be opened, or stopped sending.
    ended: Arc<std::sync::atomic::AtomicBool>,
}

/// How often the live picture takes a new frame: smooth enough for a small picture,
/// light on the processor.
const LIVE_FRAME_MS: u64 = 66;
/// Its longer side, pixels: the panel's picture at 2× and some.
const LIVE_SIDE: u32 = 720;

/// Says a [`LiveVideo`]'s thread ended, however it does.
struct OnEnd(Arc<std::sync::atomic::AtomicBool>, egui::Context);

impl Drop for OnEnd {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
        self.1.request_repaint();
    }
}

impl LiveVideo {
    /// Starts reading `path` from `at` seconds. `None` when the thread can't start.
    pub fn start(ctx: &egui::Context, name: String, path: PathBuf, at: f64) -> Option<Self> {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        let target = Arc::new(AtomicU64::new(at.to_bits()));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, frames) = channel();
        let (target_here, stop_here, wake) = (Arc::clone(&target), Arc::clone(&stop), ctx.clone());
        let ended = Arc::new(AtomicBool::new(false));
        let on_end = OnEnd(Arc::clone(&ended), ctx.clone());
        std::thread::Builder::new()
            .name("live-video".into())
            .spawn(move || {
                let _on_end = on_end;
                let mut reader = match seraphim_win::media::VideoFrames::open(&path, LIVE_SIDE) {
                    Ok(r) => r,
                    Err(e) => {
                        tracing::info!(error = %e, "live video preview not read");
                        return;
                    }
                };
                while !stop_here.load(Ordering::Relaxed) {
                    let at = f64::from_bits(target_here.load(Ordering::Relaxed));
                    match reader.frame_at(at) {
                        Ok(Some(p)) => {
                            let mut img = egui::ColorImage::from_rgba_unmultiplied(
                                [p.width as usize, p.height as usize],
                                &p.rgba,
                            );
                            crate::icons::guard_transparent(&mut img);
                            if tx.send(img).is_err() {
                                return;
                            }
                            wake.request_repaint();
                        }
                        Ok(None) => {}
                        Err(e) => {
                            tracing::info!(error = %e, "live video preview stopped");
                            return;
                        }
                    }
                    // A camera waits for its own frames; a file is read at its pace.
                    if !reader.is_camera() {
                        std::thread::sleep(std::time::Duration::from_millis(LIVE_FRAME_MS));
                    }
                }
            })
            .inspect_err(|e| tracing::warn!(error = %e, "live video thread"))
            .ok()?;
        Some(Self {
            name,
            target,
            stop,
            frames,
            ended,
        })
    }

    /// Where the screen plays now, seconds.
    pub fn follow(&self, at: f64) {
        self.target
            .store(at.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }

    /// No more frames come: the source couldn't be opened, or stopped sending.
    pub fn ended(&self) -> bool {
        self.ended.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The newest frame read, if any came since last asked.
    pub fn newest(&self) -> Option<egui::ColorImage> {
        self.frames.try_iter().last()
    }
}

impl Drop for LiveVideo {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_still_is_a_jpeg_unless_its_see_through_or_sharp() {
        use seraphim_core::remote::picture::Format;
        let opaque = [200, 100, 50, 255].repeat(16 * 8);
        let mut clear = opaque.clone();
        clear[3] = 0;
        for (px, sharp, format) in [
            (&opaque, false, Format::Jpeg),
            (&opaque, true, Format::Png),
            (&clear, false, Format::Png),
        ] {
            let p = super::still(px, 16, 8, sharp).unwrap();
            assert_eq!(p.format, format);
            let back = image::load_from_memory(&p.bytes).unwrap();
            assert_eq!((back.width(), back.height()), (16, 8));
        }
        assert!(
            super::still(&opaque, 16, 9, true).is_none(),
            "too few pixels"
        );
    }
}
