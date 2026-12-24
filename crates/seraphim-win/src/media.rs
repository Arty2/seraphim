//! Pictures and video frames decoded by Windows, so the media takes whatever it reads.
//!
//! WIC for pictures (PNG, JPEG, BMP, GIF, TIFF, ICO, and HEIC, AVIF, JPEG XL,
//! WebP and camera RAW when their codecs are installed), and Media Foundation's source
//! reader for one frame of a video (thumbnails, and the still a long-paused video leaves).
//!
//! A GIF's frames come as patches; `seraphim_core::animation` puts them together.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use seraphim_core::animation::{Disposal, Patch};
use seraphim_core::model::IRect;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatGif, GUID_WICPixelFormat32bppRGBA,
    IWICBitmapDecoder, IWICBitmapSource, IWICImagingFactory, IWICMetadataQueryReader,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSourceReader, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
    MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_SUBTYPE, MF_PD_DURATION,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR,
    MF_VERSION, MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL,
    MFMediaType_Video, MFSTARTUP_FULL, MFShutdown, MFStartup, MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::Variant::{VT_I8, VT_UI1, VT_UI2, VT_UI8};
use windows::core::{GUID, HSTRING, PCWSTR, w};

/// The longest side a picture is decoded at: an 8K screen's width. Bigger pictures
/// (50-megapixel camera RAW) are scaled down as they're read.
pub const MAX_SIDE: u32 = 7680;
/// Media Foundation's time unit: 100 ns.
const TICKS_PER_SEC: f64 = 10_000_000.0;
/// Frames read past a seek, at most, to reach the asked-for time (seeks land on the
/// key frame before it): about 10 s at 30 fps.
const MAX_FRAMES_PAST_SEEK: u32 = 300;
/// How far into a video its preview frame is taken: past titles and fades from black,
/// which the first frames often are.
const THUMB_AT: f64 = 0.1;
/// A GIF's delays are in hundredths of a second.
const GIF_DELAY_UNIT_MS: u32 = 10;
/// GIF89a's Graphic Control Extension disposal methods (section 23): 2 restores the
/// area to the background (see-through here), 3 restores what was there before; 0 and 1
/// leave the frame as drawn.
const GIF_DISPOSE_BACKGROUND: u8 = 2;
const GIF_DISPOSE_PREVIOUS: u8 = 3;

/// Why a file couldn't be decoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MediaError {
    /// Windows has no codec for it, or it's damaged (Windows' message).
    #[error("Windows can't read it: {0}")]
    Unreadable(String),
    /// A video with no picture in it.
    #[error("no video in it")]
    NoVideo,
    /// It claims a size too big to hold in memory.
    #[error("too big: {0}×{1}")]
    TooBig(u32, u32),
}

impl From<windows::core::Error> for MediaError {
    fn from(e: windows::core::Error) -> Self {
        Self::Unreadable(e.message())
    }
}

/// A decoded picture: RGBA, straight alpha.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// What a picture file holds.
#[derive(Debug)]
pub enum Decoded {
    /// One picture.
    Still(Picture),
    /// A GIF with more than one frame: its patches, to be put together, on a picture
    /// `width`×`height`.
    Gif {
        width: u32,
        height: u32,
        patches: Vec<Patch>,
    },
}

/// COM for this thread while it lives (uninitialised only if this started it).
pub(crate) struct Com(bool);

impl Com {
    pub(crate) fn start() -> Self {
        // SAFETY: plain call; a thread already in COM (any model) just keeps it.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
    }
}

/// Decodes a picture file through Windows (WIC).
///
/// A GIF with several frames comes back as its patches (unless `first_only`, for a preview); anything else as one picture, at
/// most [`MAX_SIDE`] on its longer side.
///
/// # Errors
///
/// When Windows has no codec for the file or can't read it.
pub fn decode(path: &Path, first_only: bool) -> Result<Decoded, MediaError> {
    let _com = Com::start();
    // SAFETY: plain COM calls on interfaces this function owns.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            &HSTRING::from(path.as_os_str()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frames = decoder.GetFrameCount()?;
        if !first_only && frames > 1 && decoder.GetContainerFormat()? == GUID_ContainerFormatGif {
            return gif(&factory, &decoder, frames);
        }
        let frame = decoder.GetFrame(0)?;
        let source: IWICBitmapSource = frame.into();
        Ok(Decoded::Still(pixels(&factory, &source, MAX_SIDE)?))
    }
}

/// A bitmap source as RGBA, scaled down to `max_side` if it's bigger.
///
/// # Safety
///
/// COM must be running on this thread.
unsafe fn pixels(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    max_side: u32,
) -> Result<Picture, MediaError> {
    // SAFETY: plain COM calls; the buffer is the size CopyPixels is told.
    unsafe {
        let (mut w, mut h) = (0u32, 0u32);
        source.GetSize(&mut w, &mut h)?;
        let mut source = source.clone();
        let k = f64::from(max_side) / f64::from(w.max(h).max(1));
        if k < 1.0 {
            let (sw, sh) = (
                ((f64::from(w) * k).round() as u32).max(1),
                ((f64::from(h) * k).round() as u32).max(1),
            );
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&source, sw, sh, WICBitmapInterpolationModeFant)?;
            source = scaler.into();
            (w, h) = (sw, sh);
        }
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let bytes = seraphim_core::animation::frame_bytes(w, h).ok_or(MediaError::TooBig(w, h))?;
        let mut rgba = vec![0u8; bytes];
        converter.CopyPixels(std::ptr::null(), w * 4, &mut rgba)?;
        Ok(Picture {
            width: w,
            height: h,
            rgba,
        })
    }
}

/// A GIF's frames, as patches with their place, delay and disposal.
///
/// # Safety
///
/// COM must be running on this thread.
unsafe fn gif(
    factory: &IWICImagingFactory,
    decoder: &IWICBitmapDecoder,
    frames: u32,
) -> Result<Decoded, MediaError> {
    // SAFETY: plain COM calls on interfaces this function owns.
    unsafe {
        let meta = decoder.GetMetadataQueryReader()?;
        let width = u32::from(read_u16(&meta, w!("/logscrdesc/Width")).unwrap_or(0));
        let height = u32::from(read_u16(&meta, w!("/logscrdesc/Height")).unwrap_or(0));
        let mut patches = Vec::new();
        let mut bytes = 0usize;
        for i in 0..frames {
            let frame = decoder.GetFrame(i)?;
            let m = frame.GetMetadataQueryReader()?;
            let at = |name| read_u16(&m, name).map_or(0, i32::from);
            let source: IWICBitmapSource = frame.into();
            // Patches are never scaled: they must line up with each other.
            let p = pixels(factory, &source, u32::MAX)?;
            bytes += p.rgba.len();
            if bytes > seraphim_core::animation::MAX_BYTES {
                break;
            }
            let disposal = match read_u8(&m, w!("/grctlext/Disposal")) {
                Some(GIF_DISPOSE_BACKGROUND) => Disposal::Background,
                Some(GIF_DISPOSE_PREVIOUS) => Disposal::Previous,
                _ => Disposal::Keep,
            };
            patches.push(Patch {
                rect: IRect::new(
                    at(w!("/imgdesc/Left")),
                    at(w!("/imgdesc/Top")),
                    p.width as i32,
                    p.height as i32,
                ),
                rgba: p.rgba,
                delay_ms: read_u16(&m, w!("/grctlext/Delay")).map_or(0, u32::from)
                    * GIF_DELAY_UNIT_MS,
                disposal,
            });
        }
        let (width, height) = if width == 0 || height == 0 {
            // No screen size stored: the first frame's.
            patches
                .first()
                .map_or((1, 1), |p| (p.rect.w as u32, p.rect.h as u32))
        } else {
            (width, height)
        };
        Ok(Decoded::Gif {
            width,
            height,
            patches,
        })
    }
}

/// A metadata value that's a 16-bit number.
///
/// # Safety
///
/// COM must be running on this thread.
unsafe fn read_u16(m: &IWICMetadataQueryReader, name: PCWSTR) -> Option<u16> {
    let mut v = PROPVARIANT::default();
    // SAFETY: plain COM call; the tag says which union member is live.
    unsafe {
        m.GetMetadataByName(name, &mut v).ok()?;
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt == VT_UI2).then_some(inner.Anonymous.uiVal)
    }
}

/// A metadata value that's an 8-bit number.
///
/// # Safety
///
/// COM must be running on this thread.
unsafe fn read_u8(m: &IWICMetadataQueryReader, name: PCWSTR) -> Option<u8> {
    let mut v = PROPVARIANT::default();
    // SAFETY: as in `read_u16`.
    unsafe {
        m.GetMetadataByName(name, &mut v).ok()?;
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt == VT_UI1).then_some(inner.Anonymous.bVal)
    }
}

/// Media Foundation for this call while it lives.
pub(crate) struct Mf(bool);

impl Mf {
    pub(crate) fn start() -> Self {
        // SAFETY: plain call, matched in Drop; it counts.
        Self(unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.is_ok())
    }
}

impl Drop for Mf {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the startup above.
            let _ = unsafe { MFShutdown() };
        }
    }
}

/// One frame of a video, decoded by Windows, at most `max_side` on its longer side:
/// the one at `at` seconds, or (`None`) a tenth of the way in, as a thumbnail.
///
/// # Errors
///
/// When Windows can't read the video (a codec extension missing, say) or it has no
/// picture.
pub fn video_frame(path: &Path, at: Option<f64>, max_side: u32) -> Result<Picture, MediaError> {
    let _com = Com::start();
    let _mf = Mf::start();
    // SAFETY: plain COM calls on interfaces this function owns; the locked buffer is
    // read within its length and unlocked.
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.ok_or(MediaError::NoVideo)?;
        // Colour conversion to RGB by Windows.
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs)?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let want = MFCreateMediaType()?;
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader
            .SetCurrentMediaType(stream, None, &want)
            .map_err(|_no_video_stream| MediaError::NoVideo)?;
        let secs = match at {
            Some(s) => s.max(0.0),
            None => duration(&reader).map_or(0.0, |d| d * THUMB_AT),
        };
        let target = (secs * TICKS_PER_SEC) as i64;
        if target > 0 {
            let mut pos = PROPVARIANT::default();
            let inner = &mut *pos.Anonymous.Anonymous;
            inner.vt = VT_I8;
            inner.Anonymous.hVal = target;
            let _ = reader.SetCurrentPosition(&GUID::zeroed(), &pos);
        }
        let mut last = None;
        for _ in 0..MAX_FRAMES_PAST_SEEK {
            let (mut flags, mut ts) = (0u32, 0i64);
            let mut sample = None;
            reader.ReadSample(
                stream,
                0,
                None,
                Some(&mut flags),
                Some(&mut ts),
                Some(&mut sample),
            )?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            let Some(sample) = sample else {
                continue;
            };
            last = Some(sample);
            if ts >= target {
                break;
            }
        }
        let sample = last.ok_or(MediaError::NoVideo)?;
        sample_picture(&reader, stream, &sample, max_side)
    }
}

/// A sample read from `reader`'s `stream` (RGB32) as a picture, at most `max_side`.
///
/// # Safety
///
/// COM and Media Foundation must be running on this thread.
unsafe fn sample_picture(
    reader: &IMFSourceReader,
    stream: u32,
    sample: &windows::Win32::Media::MediaFoundation::IMFSample,
    max_side: u32,
) -> Result<Picture, MediaError> {
    // SAFETY: plain COM calls; the locked buffer is read within its length and unlocked.
    unsafe {
        // The format as it is now: a decoder may change size or stride after it starts
        // (1080 becoming 1088, say).
        let ty = reader.GetCurrentMediaType(stream)?;
        let size = ty.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (w, h) = ((size >> 32) as u32, (size & 0xffff_ffff) as u32);
        if w == 0 || h == 0 {
            return Err(MediaError::NoVideo);
        }
        let stride = ty
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map_or((w * 4) as i32, |s| s as i32);
        let buffer = sample.ConvertToContiguousBuffer()?;
        let mut data = std::ptr::null_mut();
        let mut len = 0u32;
        buffer.Lock(&mut data, None, Some(&mut len))?;
        let bytes = std::slice::from_raw_parts(data, len as usize);
        let picture = bgrx_to_rgba(bytes, w, h, stride);
        let _ = buffer.Unlock();
        let picture = picture.ok_or(MediaError::NoVideo)?;
        // Decoders pad a frame to whole 16-pixel blocks (1080 becoming 1088); the part
        // meant to be seen is its display aperture, when the type gives one.
        let mut area = [0u8; 16];
        let picture = match ty.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None) {
            Ok(()) => crop_to_aperture(picture, &area),
            Err(_) => picture,
        };
        Ok(shrink(picture, max_side))
    }
}

/// A video read frame by frame, without sound, for a small picture that plays along
/// with the screen (the Show panel's). Lives on the thread that opened it.
pub struct VideoFrames {
    // Released before Media Foundation and COM are let go (fields drop in order).
    reader: IMFSourceReader,
    /// A camera's source (shut down when done); its frames come as they're sent, with
    /// no time to follow.
    camera: Option<windows::Win32::Media::MediaFoundation::IMFMediaSource>,
    /// When a camera's frame was last made a picture.
    camera_last: Option<std::time::Instant>,
    stream: u32,
    /// The last frame's time, seconds.
    at: Option<f64>,
    max_side: u32,
    _mf: Mf,
    _com: Com,
}

impl std::fmt::Debug for VideoFrames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoFrames")
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl VideoFrames {
    /// Whether it reads a camera (its frames come as sent: read them all, so none wait).
    pub fn is_camera(&self) -> bool {
        self.camera.is_some()
    }

    /// A camera's next frame (waits for it: a frame time or so). Every frame is read, so
    /// none queue up behind; only one in [`CAMERA_EVERY`] is turned into a picture.
    fn camera_frame(&mut self) -> Result<Option<Picture>, MediaError> {
        // SAFETY: plain COM calls on this thread's reader.
        unsafe {
            let mut flags = 0u32;
            let mut sample = None;
            self.reader.ReadSample(
                self.stream,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample),
            )?;
            // Taken over by its player, unplugged, or stopped: no more frames come.
            let ended =
                (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0).cast_unsigned();
            if flags & ended != 0 {
                return Err(MediaError::NoVideo);
            }
            let due = self.camera_last.is_none_or(|t| t.elapsed() >= CAMERA_EVERY);
            match sample {
                Some(sample) if due => {
                    self.camera_last = Some(std::time::Instant::now());
                    sample_picture(&self.reader, self.stream, &sample, self.max_side).map(Some)
                }
                _ => Ok(None),
            }
        }
    }
}

impl Drop for VideoFrames {
    fn drop(&mut self) {
        if let Some(src) = self.camera.take() {
            // SAFETY: plain COM call on this thread's source; the reader is let go after.
            let _ = unsafe { src.Shutdown() };
        }
    }
}

/// A camera's frames made pictures, at most one this often (about 15 a second).
const CAMERA_EVERY: std::time::Duration = std::time::Duration::from_millis(66);
/// Behind by more than this, seconds, a [`VideoFrames`] seeks instead of reading on.
const READ_ON_LIMIT: f64 = 2.0;
/// Ahead by less than this, seconds (a frame or two), the frame it has is still right.
const AHEAD_SLACK: f64 = 0.25;

impl VideoFrames {
    /// Opens `path` (a file, or a camera's source as `seraphim_core::video::camera_source`
    /// gives it), its frames at most `max_side` on their longer side.
    ///
    /// # Errors
    ///
    /// When Windows can't read it or it has no picture.
    pub fn open(path: &Path, max_side: u32) -> Result<Self, MediaError> {
        let com = Com::start();
        let mf = Mf::start();
        // SAFETY: COM and Media Foundation are up for this thread.
        unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.ok_or(MediaError::NoVideo)?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let camera = match seraphim_core::video::camera_of(&path.to_string_lossy()) {
                // Shared with the screen's player where Windows allows it (its Frame
                // Server); a camera only one app may use gives an error here.
                Some(name) => Some(camera_source(name).ok_or(MediaError::NoVideo)?),
                None => None,
            };
            let reader = match &camera {
                Some(src) => {
                    windows::Win32::Media::MediaFoundation::MFCreateSourceReaderFromMediaSource(
                        src, &attrs,
                    )
                }
                None => MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs),
            };
            let reader = match reader {
                Ok(r) => r,
                Err(e) => {
                    if let Some(src) = &camera {
                        let _ = src.Shutdown();
                    }
                    return Err(e.into());
                }
            };
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            // Only the picture: no sound decoded.
            let _ = reader.SetStreamSelection(
                windows::Win32::Media::MediaFoundation::MF_SOURCE_READER_ALL_STREAMS.0 as u32,
                false,
            );
            reader.SetStreamSelection(stream, true)?;
            let want = MFCreateMediaType()?;
            want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader
                .SetCurrentMediaType(stream, None, &want)
                .map_err(|_no_video_stream| MediaError::NoVideo)?;
            Ok(Self {
                reader,
                camera,
                camera_last: None,
                stream,
                at: None,
                max_side,
                _mf: mf,
                _com: com,
            })
        }
    }

    /// The frame at `secs`; `Ok(None)` when the one given last is still it, or past the
    /// end.
    ///
    /// # Errors
    ///
    /// When reading fails.
    pub fn frame_at(&mut self, secs: f64) -> Result<Option<Picture>, MediaError> {
        if self.camera.is_some() {
            return self.camera_frame();
        }
        let secs = secs.max(0.0);
        if let Some(at) = self.at
            && secs <= at + AHEAD_SLACK
            && secs >= at - AHEAD_SLACK
        {
            return Ok(None);
        }
        let read_on = self
            .at
            .is_some_and(|at| secs > at && secs - at < READ_ON_LIMIT);
        let target = (secs * TICKS_PER_SEC) as i64;
        // SAFETY: plain COM calls on this thread's reader.
        unsafe {
            if !read_on {
                let mut pos = PROPVARIANT::default();
                let inner = &mut *pos.Anonymous.Anonymous;
                inner.vt = VT_I8;
                inner.Anonymous.hVal = target;
                let _ = self.reader.SetCurrentPosition(&GUID::zeroed(), &pos);
            }
            let mut last = None;
            for _ in 0..MAX_FRAMES_PAST_SEEK {
                let (mut flags, mut ts) = (0u32, 0i64);
                let mut sample = None;
                self.reader.ReadSample(
                    self.stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut ts),
                    Some(&mut sample),
                )?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    // Past the end: read again from where it's asked next.
                    self.at = None;
                    break;
                }
                let Some(sample) = sample else {
                    continue;
                };
                self.at = Some(ts as f64 / TICKS_PER_SEC);
                last = Some(sample);
                if ts >= target {
                    break;
                }
            }
            match last {
                Some(sample) => {
                    sample_picture(&self.reader, self.stream, &sample, self.max_side).map(Some)
                }
                None => Ok(None),
            }
        }
    }
}

/// A video's length, seconds.
///
/// # Safety
///
/// COM and Media Foundation must be running on this thread.
unsafe fn duration(reader: &IMFSourceReader) -> Option<f64> {
    // SAFETY: plain COM call; the tag says which union member is live.
    unsafe {
        let v = reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()?;
        let inner = &*v.Anonymous.Anonymous;
        (inner.vt == VT_UI8).then(|| inner.Anonymous.uhVal as f64 / TICKS_PER_SEC)
    }
}

/// Media Foundation's RGB32 (blue, green, red, unused; rows `stride` apart, bottom-up
/// when it's negative) as RGBA.
fn bgrx_to_rgba(bytes: &[u8], w: u32, h: u32, stride: i32) -> Option<Picture> {
    let row = stride.unsigned_abs() as usize;
    // Not in u32, where a size the file made up could wrap round and pass.
    let line_len = (w as usize).checked_mul(4)?;
    if row < line_len || bytes.len() < row.checked_mul(h as usize)? {
        return None;
    }
    let mut rgba = Vec::with_capacity(line_len * h as usize);
    for y in 0..h as usize {
        let src_y = if stride < 0 { h as usize - 1 - y } else { y };
        let line = &bytes[src_y * row..src_y * row + line_len];
        for px in line.chunks_exact(4) {
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    Some(Picture {
        width: w,
        height: h,
        rgba,
    })
}

/// `p` cut to an `MFVideoArea` (as its 16 bytes: x and y offsets as a fraction and a
/// whole part, then width and height); left whole when the area doesn't fit in it.
fn crop_to_aperture(p: Picture, area: &[u8; 16]) -> Picture {
    let int = |at: usize| i32::from_le_bytes([area[at], area[at + 1], area[at + 2], area[at + 3]]);
    let whole = |at: usize| i16::from_le_bytes([area[at + 2], area[at + 3]]);
    let (x, y) = (i64::from(whole(0)), i64::from(whole(4)));
    let (w, h) = (i64::from(int(8)), i64::from(int(12)));
    let fits = x >= 0
        && y >= 0
        && w > 0
        && h > 0
        && x + w <= i64::from(p.width)
        && y + h <= i64::from(p.height);
    if !fits || (w, h) == (i64::from(p.width), i64::from(p.height)) {
        return p;
    }
    // In range by `fits`, so these can't wrap.
    let (x, y, w, h) = (x as u32, y as u32, w as u32, h as u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * p.width + x) * 4) as usize;
        rgba.extend_from_slice(&p.rgba[start..start + (w * 4) as usize]);
    }
    Picture {
        width: w,
        height: h,
        rgba,
    }
}

/// Scales a picture down (nearest neighbour; it's a thumbnail or a still) to at most
/// `max_side`.
fn shrink(p: Picture, max_side: u32) -> Picture {
    let k = f64::from(max_side) / f64::from(p.width.max(p.height).max(1));
    if k >= 1.0 {
        return p;
    }
    let (w, h) = (
        ((f64::from(p.width) * k) as u32).max(1),
        ((f64::from(p.height) * k) as u32).max(1),
    );
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let sy = (y * p.height / h).min(p.height - 1);
        for x in 0..w {
            let sx = (x * p.width / w).min(p.width - 1);
            let i = ((sy * p.width + sx) * 4) as usize;
            rgba.extend_from_slice(&p.rgba[i..i + 4]);
        }
    }
    Picture {
        width: w,
        height: h,
        rgba,
    }
}

/// A camera (video capture device) Windows has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Camera {
    /// Its name, as mpv opens it (`seraphim_core::video::camera_source`).
    pub name: String,
    /// The picture size it sends by default, pixels; `None` when it couldn't be asked
    /// (in use, or off for apps).
    pub native: Option<(u32, u32)>,
    /// The effects it offers; `None` when it couldn't be asked.
    pub effects: Option<seraphim_core::camera_effects::CameraEffects>,
}

/// The cameras Windows has, with their own picture sizes. Empty when there are none or
/// they can't be listed. Takes a moment (each camera is opened to ask its size): call it
/// off the UI thread.
pub fn cameras() -> Vec<Camera> {
    let _com = Com::start();
    let _mf = Mf::start();
    camera_devices()
        .into_iter()
        .map(|(name, device)| {
            let (native, effects) = ask(&device);
            Camera {
                name,
                native,
                effects,
            }
        })
        .collect()
}

/// The names of the cameras Windows has, without asking their sizes: quick enough for
/// the UI thread (no camera is opened). Empty when there are none or they can't be listed.
pub fn camera_names() -> Vec<String> {
    let _com = Com::start();
    let _mf = Mf::start();
    camera_devices().into_iter().map(|(name, _)| name).collect()
}

/// The size a camera sends by default (its first stream's current format), and the
/// effects it offers.
fn ask(
    device: &windows::Win32::Media::MediaFoundation::IMFActivate,
) -> (
    Option<(u32, u32)>,
    Option<seraphim_core::camera_effects::CameraEffects>,
) {
    use windows::Win32::Media::MediaFoundation::IMFMediaSource;
    // SAFETY: plain COM calls on a device Media Foundation listed, on this thread; the
    // source is shut down after (the device object stays listed).
    unsafe {
        let Ok(source) = device.ActivateObject::<IMFMediaSource>() else {
            return (None, None);
        };
        let size = (|| {
            let pd = source.CreatePresentationDescriptor().ok()?;
            let mut selected = windows::core::BOOL::default();
            let mut sd = None;
            pd.GetStreamDescriptorByIndex(0, &mut selected, &mut sd)
                .ok()?;
            let ty = sd?.GetMediaTypeHandler().ok()?.GetCurrentMediaType().ok()?;
            let size = ty.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
            let (w, h) = ((size >> 32) as u32, (size & 0xffff_ffff) as u32);
            (w > 0 && h > 0).then_some((w, h))
        })();
        let effects = crate::camera_effects::offered(&source);
        let _ = source.Shutdown();
        let _ = device.ShutdownObject();
        (size, Some(effects))
    }
}

/// The camera named `name` as a Media Foundation source, for Windows' own player (when
/// mpv isn't there). COM and Media Foundation must be up on this thread. `None` when
/// there's no such camera or it can't be opened (in use, or refused by privacy settings).
pub(crate) fn camera_source(
    name: &str,
) -> Option<windows::Win32::Media::MediaFoundation::IMFMediaSource> {
    let (_, device) = camera_devices().into_iter().find(|(n, _)| n == name)?;
    // SAFETY: a device Media Foundation listed, activated on this thread.
    let opened = unsafe { device.ActivateObject() };
    let mut told = NOT_OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    match opened {
        Ok(source) => {
            told.retain(|n| n != name);
            Some(source)
        }
        Err(e) => {
            if !told.iter().any(|n| n == name) {
                told.push(name.to_owned());
                tracing::warn!(error = %e, "camera didn't open");
            }
            None
        }
    }
}

/// The cameras that didn't open when last tried, by name: warned about once each until
/// they do, as they're tried again every few seconds.
static NOT_OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The video capture devices, by name. COM and Media Foundation must be up.
fn camera_devices() -> Vec<(String, windows::Win32::Media::MediaFoundation::IMFActivate)> {
    use windows::Win32::Media::MediaFoundation::{
        IMFActivate, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
        MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID, MFEnumDeviceSources,
    };
    use windows::Win32::System::Com::CoTaskMemFree;
    let mut found = Vec::new();
    // SAFETY: COM and Media Foundation are up for this thread; the device array and each
    // name are freed with CoTaskMemFree as the API asks, and every device is released
    // (or handed out, owned).
    unsafe {
        let mut attrs = None;
        if MFCreateAttributes(&mut attrs, 1).is_err() {
            return found;
        }
        let Some(attrs) = attrs else {
            return found;
        };
        if attrs
            .SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
            .is_err()
        {
            return found;
        }
        let mut devices: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        if MFEnumDeviceSources(&attrs, &mut devices, &mut count).is_err() || devices.is_null() {
            return found;
        }
        for i in 0..count as usize {
            // Taken out of the array, so it's released when dropped.
            let device = std::ptr::replace(devices.add(i), None);
            let Some(device) = device else {
                continue;
            };
            let mut name = windows::core::PWSTR::null();
            let mut len = 0u32;
            if device
                .GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut name, &mut len)
                .is_ok()
                && !name.is_null()
            {
                if let Ok(n) = name.to_string() {
                    found.push((n, device));
                }
                CoTaskMemFree(Some(name.0.cast()));
            }
        }
        CoTaskMemFree(Some(devices.cast()));
    };
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_smaller_than_it_says_is_refused() {
        // Four times this width wraps round to 4 in 32 bits.
        let w = u32::MAX / 4 + 2;
        assert!(bgrx_to_rgba(&[0; 4], w, 1, 4).is_none());
        assert!(bgrx_to_rgba(&[0; 7], 1, 2, 4).is_none());
        let p = bgrx_to_rgba(&[3, 2, 1, 0], 1, 1, 4).unwrap();
        assert_eq!(p.rgba, [1, 2, 3, 255]);
    }
}
