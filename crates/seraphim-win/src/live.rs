//! A display's live picture for other devices.
//!
//! What's on it beneath Seraphim's own windows, captured as the previews are (`crate::capture`) and encoded as H.264 by
//! Windows' own encoder (Media Foundation).
//!
//! One thread per display. It encodes [`FPS`] pictures a second whether or not anything
//! changed, so the film goes on without a gap; a still picture costs little. The encoder is
//! the one that runs on the processor: it's on every Windows 11 but the N editions, and
//! answers at once.

use std::cell::Cell;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use seraphim_core::model::IRect;
use seraphim_core::remote::live::{FPS, KEY_EVERY, Nv12, Whole, fitted, scaled};
use seraphim_core::settings::ScreenResolution;
use windows::Win32::Media::MediaFoundation::{
    CLSID_MSH264EncoderMFT, CODECAPI_AVEncMPVGOPSize, CODECAPI_AVLowLatencyMode, ICodecAPI,
    IMFMediaType, IMFSample, IMFTransform, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_MT_AVG_BITRATE,
    MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MPEG_SEQUENCE_HEADER, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX, MFCreateMediaType, MFCreateMemoryBuffer,
    MFCreateSample, MFMediaType_Video, MFNominalRange_16_235, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER, MFVideoFormat_H264,
    MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoTransferMatrix_BT709,
    eAVEncH264VProfile_Base,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{Interface, Result};

use crate::capture::{Capture, Target};
use crate::media::{Com, Mf};

/// Media Foundation's clock, ticks a second.
const TICKS: i64 = 10_000_000;
/// How long the first picture may take: past this the capture has failed.
const FIRST_WITHIN: Duration = Duration::from_secs(5);
/// How long joined displays wait for each other's first picture; then one goes without.
const TOGETHER_WITHIN: Duration = Duration::from_secs(1);

/// What's sent: a display, or the ones joined into one picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The later ones lie beneath the earlier.
    pub parts: Vec<Part>,
    /// The whole picture's size, pixels.
    pub size: (u32, u32),
    /// How large it's sent at most.
    pub most: ScreenResolution,
}

impl Source {
    /// Whether one display is all of the picture.
    fn is_one(&self) -> bool {
        let whole = |p: &Part| (p.at.w.unsigned_abs(), p.at.h.unsigned_abs()) == self.size;
        matches!(&*self.parts, [p] if whole(p))
    }
}

/// A display in a [`Source`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub gdi_name: String,
    /// Where it is on the desktop.
    pub rect: IRect,
    /// Where it lies in the whole picture.
    pub at: IRect,
}

/// A display being sent; dropped, it stops by itself a moment later: ending a capture can
/// take longer than the UI may wait.
pub struct LiveDisplay {
    stop: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}

impl std::fmt::Debug for LiveDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveDisplay").finish_non_exhaustive()
    }
}

impl LiveDisplay {
    /// Starts sending `source`: `picture` gets each encoded one (H.264, Annex B) with its
    /// size, on a thread of its own.
    ///
    /// # Errors
    ///
    /// When there's no thread for it. What fails later is told by [`Self::failed`].
    pub fn start(
        source: Source,
        picture: impl FnMut(&[u8], (u32, u32)) + Send + 'static,
    ) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        let (stop_, failed_) = (Arc::clone(&stop), Arc::clone(&failed));
        std::thread::Builder::new()
            .name("live-display".into())
            .spawn(move || {
                if let Err(e) = run(&source, &stop_, picture) {
                    tracing::warn!(error = %e, "live picture stopped");
                    failed_.store(true, Ordering::Relaxed);
                }
            })?;
        Ok(Self { stop, failed })
    }

    /// It ended by itself: no capture, or no encoder.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}

impl Drop for LiveDisplay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The display as last captured.
#[derive(Default)]
struct Seen {
    size: (u32, u32),
    rgba: Vec<u8>,
}

impl Seen {
    /// Takes what changed; whether anything did.
    fn update(&mut self, capture: &Capture, gdi_name: &str) -> bool {
        let have = (!self.rgba.is_empty()).then_some(self.size);
        let Some(u) = capture.take(gdi_name, have) else {
            return false;
        };
        let size = (u.width, u.height);
        if size != self.size || self.rgba.is_empty() {
            self.size = size;
            self.rgba = vec![0; size.0 as usize * size.1 as usize * 4];
        }
        let stride = size.0 as usize * 4;
        for p in &u.patches {
            let (x, w) = (p.region.x as usize * 4, p.region.w as usize * 4);
            for (row, from) in p.rgba.chunks_exact(w.max(1)).enumerate() {
                let at = (p.region.y as usize + row) * stride + x;
                if let Some(to) = self.rgba.get_mut(at..at + w) {
                    to.copy_from_slice(from);
                }
            }
        }
        true
    }
}

fn run(
    source: &Source,
    stop: &AtomicBool,
    mut picture: impl FnMut(&[u8], (u32, u32)),
) -> std::io::Result<()> {
    let _com = Com::start();
    let _mf = Mf::start();
    let size = fitted(source.size.0, source.size.1, source.most);
    let encoder = Encoder::new(size, source.most.bitrate()).map_err(std::io::Error::other)?;
    let capture = Capture::start(|| ())?;
    let mut parts: Vec<_> = (source.parts.iter())
        .map(|p| (p, scaled(p.at, source.size, size), Seen::default()))
        .collect();
    let targets = parts.iter().map(|(p, at, _)| Target {
        gdi_name: p.gdi_name.clone(),
        rect: p.rect,
        width: at.w.unsigned_abs(),
        interval_ms: 1000 / FPS,
        cursor: true,
    });
    capture.set_targets(targets.collect());
    let mut whole = Whole::default();
    let mut nv12 = Nv12::default();
    let mut frame = Vec::new();
    let began = Instant::now();
    let step = Duration::from_secs(1) / FPS;
    let mut due = Instant::now();
    let mut count = 0i64;
    while !stop.load(Ordering::Relaxed) {
        let mut changed = false;
        for (p, _, seen) in &mut parts {
            changed |= seen.update(&capture, &p.gdi_name);
        }
        let late = frame.is_empty() && began.elapsed() > TOGETHER_WITHIN;
        let here = parts.iter().filter(|(_, _, seen)| !seen.rgba.is_empty());
        let here = here.count();
        match &*parts {
            _ if here == 0 || !(changed || late) => {}
            [(_, _, seen)] if source.is_one() => {
                nv12.convert(&seen.rgba, seen.size, size, &mut frame);
            }
            parts if here == parts.len() || late || !frame.is_empty() => {
                whole.clear(size);
                for (_, at, seen) in parts.iter().rev() {
                    whole.put(size, &seen.rgba, seen.size, *at);
                }
                nv12.convert(&whole.rgba, size, size, &mut frame);
            }
            _ => {}
        }
        if !frame.is_empty() {
            for encoded in encoder
                .encode(&frame, count)
                .map_err(std::io::Error::other)?
            {
                picture(&encoded, size);
            }
            count += 1;
        } else if began.elapsed() > FIRST_WITHIN {
            return Err(std::io::Error::other("no picture of the display"));
        }
        due += step;
        let now = Instant::now();
        match due.checked_duration_since(now) {
            Some(left) => std::thread::sleep(left),
            // Behind: pictures are left out, not made up for in a burst.
            None => due = now,
        }
    }
    Ok(())
}

/// Windows' H.264 encoder, one picture in, one out.
struct Encoder {
    transform: IMFTransform,
    /// The most an encoded picture takes, bytes.
    room: u32,
    /// Its description (sequence and picture parameters), until it has been given.
    header: Cell<Vec<u8>>,
}

/// Two numbers as Media Foundation packs them.
fn pair(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

fn video_type(size: (u32, u32), format: &windows::core::GUID) -> Result<IMFMediaType> {
    // SAFETY: plain COM calls on a type this function owns.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, format)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(FPS, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    }
}

impl Encoder {
    fn new(size: (u32, u32), bitrate: u32) -> Result<Self> {
        // SAFETY: COM is started on this thread; plain calls on the encoder made here.
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)?;
            // Set before the types, as the encoder reads them then. Without either it
            // still works, later or with starts further apart.
            if let Ok(codec) = transform.cast::<ICodecAPI>() {
                for (what, value) in [
                    (&CODECAPI_AVLowLatencyMode, VARIANT::from(true)),
                    (&CODECAPI_AVEncMPVGOPSize, VARIANT::from(KEY_EVERY)),
                ] {
                    if let Err(e) = codec.SetValue(what, &value) {
                        tracing::debug!(error = %e, "live picture: an encoder setting refused");
                    }
                }
            }
            let out = video_type(size, &MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
            // Every device plays it, and its pictures come in the order they show.
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32)?;
            transform.SetOutputType(0, &out, 0)?;
            transform.SetInputType(0, &video_type(size, &MFVideoFormat_NV12)?, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            // At least a picture's own bytes, should it say less.
            let raw = size.0 * size.1 * 3 / 2;
            let room = transform.GetOutputStreamInfo(0)?.cbSize.max(raw);
            Ok(Self {
                header: Cell::new(header(&transform).unwrap_or_default()),
                transform,
                room,
            })
        }
    }

    /// Encodes picture `number`; what's ready, usually the same one.
    fn encode(&self, nv12: &[u8], number: i64) -> Result<Vec<Vec<u8>>> {
        let sample = sample_of(nv12.len() as u32, Some(nv12))?;
        let step = TICKS / i64::from(FPS);
        // SAFETY: plain calls on our own sample and encoder.
        unsafe {
            sample.SetSampleTime(number * step)?;
            sample.SetSampleDuration(step)?;
            self.transform.ProcessInput(0, &sample, 0)?;
        };
        let mut out = Vec::new();
        while let Some(encoded) = self.next()? {
            // Its description goes before the first picture, should that not have it.
            let mut whole = self.header.take();
            whole.extend(encoded);
            out.push(whole);
        }
        Ok(out)
    }

    fn next(&self) -> Result<Option<Vec<u8>>> {
        let sample = sample_of(self.room, None)?;
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(Some(sample.clone())),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0;
        // SAFETY: one buffer for the encoder's one stream, holding a sample of ours with
        // room for a picture.
        let done = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        let [b] = buffers;
        drop(ManuallyDrop::into_inner(b.pSample));
        drop(ManuallyDrop::into_inner(b.pEvents));
        match done {
            Ok(()) => bytes_of(&sample).map(Some),
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// The encoder's description of what it makes, when it says it apart from the pictures.
fn header(transform: &IMFTransform) -> Option<Vec<u8>> {
    // SAFETY: plain calls; the slice is as long as asked for.
    unsafe {
        let made = transform.GetOutputCurrentType(0).ok()?;
        let length = made.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).ok()?;
        let mut bytes = vec![0; length as usize];
        made.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut bytes, None)
            .ok()?;
        Some(bytes)
    }
}

/// A sample with one buffer of `room` bytes, holding `bytes` when there are some.
fn sample_of(room: u32, bytes: Option<&[u8]>) -> Result<IMFSample> {
    // SAFETY: the buffer is locked for the copy, which stays within the length asked for.
    unsafe {
        let buffer = MFCreateMemoryBuffer(room)?;
        if let Some(bytes) = bytes {
            let mut to = std::ptr::null_mut();
            let mut most = 0;
            buffer.Lock(&mut to, Some(&mut most), None)?;
            let n = bytes.len().min(most as usize);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, n);
            buffer.Unlock()?;
            buffer.SetCurrentLength(n as u32)?;
        }
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        Ok(sample)
    }
}

fn bytes_of(sample: &IMFSample) -> Result<Vec<u8>> {
    // SAFETY: the buffer is read while locked, within the length it says.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let mut from = std::ptr::null_mut();
        let mut length = 0;
        buffer.Lock(&mut from, None, Some(&mut length))?;
        let bytes = std::slice::from_raw_parts(from, length as usize).to_vec();
        buffer.Unlock()?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seraphim_core::remote::live::Writer;

    /// Runs in Windows CI, whose Server edition may lack the encoder.
    #[test]
    fn windows_encodes_what_the_writer_writes() {
        let _com = Com::start();
        let _mf = Mf::start();
        let size = (640, 360);
        let Ok(encoder) = Encoder::new(size, ScreenResolution::P720.bitrate()) else {
            eprintln!("no H.264 encoder here");
            return;
        };
        // The largest it's asked for, and on its side.
        let most = ScreenResolution::P1080;
        let (long, short) = most.sides();
        for size in [(long, short), (short, long)] {
            Encoder::new(size, most.bitrate()).unwrap();
        }
        let mut writer = Writer::new(size);
        let mut nv12 = Nv12::default();
        let mut pieces = Vec::new();
        let mut frame = Vec::new();
        for n in 0..i64::from(KEY_EVERY) + 10 {
            let rgba = [n as u8, 90, 200, 255].repeat(640 * 360);
            nv12.convert(&rgba, size, size, &mut frame);
            for encoded in encoder.encode(&frame, n).unwrap() {
                pieces.extend(writer.picture(&encoded));
            }
        }
        assert!(pieces.len() > KEY_EVERY as usize, "{}", pieces.len());
        let start = pieces[0].start.as_ref().unwrap();
        assert!(start.codec.starts_with("avc1.42"), "{}", start.codec);
        assert!(pieces.iter().filter(|p| p.key).count() >= 2);
    }
}
