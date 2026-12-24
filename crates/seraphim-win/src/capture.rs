//! Live monitor previews (PLAN.md §5 "Live preview") with Windows.Graphics.Capture.
//!
//! One worker thread (MTA) owns the D3D11 device and the capture sessions. Each monitor
//! gets a free-threaded frame pool, so frames arrive on the thread pool; each frame is
//! copied into a mip-mapped texture, downscaled on the GPU with `GenerateMips`, read back
//! through one small staging texture and converted to RGBA8 into the monitor's [`Mirror`],
//! the latest preview image. Every screen is captured as 8-bit BGRA, HDR ones too:
//! Windows converts them, and previews don't need accurate colour.
//!
//! Only what changed is read back and handed on. Windows reports each frame's changed
//! rectangles (`DirtyRegionMode`); only those are copied from the GPU, converted, and given
//! to the UI to upload. Where Windows doesn't report them, after a resize, and every
//! [`FULL_EVERY`] as a safety net, the whole image is.
//!
//! Seraphim's own windows are excluded from capture with `WDA_EXCLUDEFROMCAPTURE`.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use seraphim_core::backoff::Backoff;
use seraphim_core::locks::lock;
use seraphim_core::model::IRect;
use seraphim_core::pixels::{self, Region};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind,
    GraphicsCaptureDirtyRegionMode, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_RESOURCE_MISC_GENERATE_MIPS, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Multithread, ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{IInspectable, Interface, factory};

/// What to capture for one monitor.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// `\\.\DISPLAY1`; also the slot key.
    pub gdi_name: String,
    /// Desktop rectangle, used to find the monitor and to notice layout changes.
    pub rect: IRect,
    /// Wanted width of the delivered image, px. The GPU picks the nearest mip at or above.
    pub width: u32,
    /// Minimum time between delivered frames.
    pub interval_ms: u32,
    pub cursor: bool,
}

/// How often the whole preview is read back even when Windows reports only parts changed:
/// a safety net in case a change report is ever lost. Rare enough to cost little (one full
/// read every 60 frames at 30 fps), often enough that a stale patch doesn't linger.
const FULL_EVERY: Duration = Duration::from_secs(2);

/// How far from its hot spot a cursor image may reach, px. Covers standard cursors up to
/// three times their normal size; larger accessibility cursors are fixed by the next full
/// read ([`FULL_EVERY`]).
const CURSOR_REACH: i32 = 96;

/// What changed in a preview since the UI last took it.
pub struct Update {
    /// The preview's width, px.
    pub width: u32,
    /// The preview's height, px.
    pub height: u32,
    /// One covering the whole image when all of it is new.
    pub patches: Vec<Patch>,
}

/// A changed part of a preview.
pub struct Patch {
    /// Where in the preview.
    pub region: Region,
    /// Its pixels: tightly packed, opaque RGBA8.
    pub rgba: Vec<u8>,
}

/// The latest preview image of one monitor, and what changed since the UI last took it.
#[derive(Default)]
struct Mirror {
    width: u32,
    height: u32,
    /// Tightly packed, opaque RGBA8.
    rgba: Vec<u8>,
    changed: Changed,
}

#[derive(Default)]
enum Changed {
    #[default]
    Nothing,
    Parts(Vec<Region>),
    All,
}

enum Msg {
    Targets(Vec<Target>),
    /// Close every session; the next targets start afresh.
    Restart,
    Stop,
}

type SharedMirror = Arc<Mutex<Mirror>>;
type Slots = Arc<Mutex<HashMap<String, SharedMirror>>>;
type OnFrame = Arc<dyn Fn() + Send + Sync>;

/// Handle to the capture thread. Dropping it stops every session.
pub struct Capture {
    tx: Sender<Msg>,
    slots: Slots,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// Starts the capture thread. `on_frame` runs (on a thread-pool thread) whenever a new
    /// frame is ready; use it to wake the UI.
    pub fn start(on_frame: impl Fn() + Send + Sync + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let slots: Slots = Arc::default();
        let worker_slots = std::sync::Arc::clone(&slots);
        let on_frame: OnFrame = Arc::new(on_frame);
        let thread = std::thread::Builder::new()
            .name("capture".into())
            .spawn(move || worker(&rx, &worker_slots, &on_frame))?;
        Ok(Self {
            tx,
            slots,
            thread: Some(thread),
        })
    }

    /// Replaces the set of monitors being captured. Empty stops everything.
    pub fn set_targets(&self, targets: Vec<Target>) {
        let _ = self.tx.send(Msg::Targets(targets));
    }

    /// Closes every session, so the next [`set_targets`](Self::set_targets) starts each
    /// afresh. Call after the displays changed: a monitor unplugged and plugged back in
    /// is a new capture source, and the old session would stay silent.
    pub fn restart(&self) {
        let _ = self.tx.send(Msg::Restart);
    }

    /// What changed in a monitor's preview since the last call, if anything.
    ///
    /// `have` is the size of the image the caller already holds: if it isn't this
    /// preview's (or there's none), the whole image comes back whether it changed or not.
    pub fn take(&self, gdi_name: &str, have: Option<(u32, u32)>) -> Option<Update> {
        let mirror = lock(&self.slots).get(gdi_name).cloned()?;
        let mut m = lock(&mirror);
        if m.width == 0 || m.height == 0 {
            return None;
        }
        let (w, h) = (m.width, m.height);
        let changed = std::mem::take(&mut m.changed);
        let regions = match changed {
            _ if have != Some((w, h)) => vec![Region::full(w, h)],
            Changed::Nothing => return None,
            Changed::All => vec![Region::full(w, h)],
            Changed::Parts(parts) => parts,
        };
        let patches = regions
            .into_iter()
            .map(|region| Patch {
                region,
                rgba: pixels::copy_region(&m.rgba, w, region),
            })
            .collect();
        Some(Update {
            width: w,
            height: h,
            patches,
        })
    }

    /// Mean luminance (0–1) of a monitor's latest preview inside a rectangle.
    ///
    /// The rectangle is in preview pixels, corners `x0, y0` and `x1, y1`; sampled on a
    /// coarse grid.
    pub fn mean_luminance(
        &self,
        gdi_name: &str,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
    ) -> Option<f32> {
        let mirror = lock(&self.slots).get(gdi_name).cloned()?;
        let m = lock(&mirror);
        (m.width > 0).then(|| pixels::mean_luminance(&m.rgba, m.width, m.height, x0, y0, x1, y1))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// How often the graphics device is looked at while previews run: its frames just stop when
/// the driver resets, and nothing says so. A query that costs next to nothing.
pub(crate) const DEVICE_CHECK: Duration = Duration::from_secs(1);

/// The waits between tries at a new graphics device after a driver reset: a crashed driver
/// is back in a second or two, an update takes a minute.
pub(crate) const fn device_backoff() -> Backoff {
    Backoff::new(Duration::from_secs(1), Duration::from_secs(15))
}

fn worker(rx: &Receiver<Msg>, slots: &Slots, on_frame: &OnFrame) {
    // SAFETY: initialises WinRT for this thread only.
    if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        tracing::error!("capture: RoInitialize failed: {e}");
        return;
    }
    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
        tracing::error!("capture: Windows.Graphics.Capture isn't supported here");
        return;
    }
    // Without this one-time permission Windows draws a yellow border around captured
    // screens; previews still work, so failure only costs the border.
    let borderless =
        GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
            .and_then(|op| op.join())
            .map(|s| s == AppCapabilityAccessStatus::Allowed)
            .unwrap_or(false);
    tracing::info!("capture ready (borderless: {borderless})");

    Previews {
        slots,
        on_frame,
        borderless,
        gpu: None,
        sessions: HashMap::new(),
        wanted: Vec::new(),
        backoff: device_backoff(),
        retry: Some(Instant::now()),
        told: false,
    }
    .run(rx);
}

/// The capture thread's own: the device, its sessions, and what to have back after a
/// driver reset.
struct Previews<'a> {
    slots: &'a Slots,
    on_frame: &'a OnFrame,
    borderless: bool,
    /// `None` until it could be made, and after a reset until it could again.
    gpu: Option<Arc<Gpu>>,
    sessions: HashMap<String, Session>,
    /// The latest targets.
    wanted: Vec<Target>,
    backoff: Backoff,
    /// Putting the previews back: when to try next. `None` when there's nothing to put back.
    retry: Option<Instant>,
    /// This recovery's failure is in the log as a warning: its next ones aren't.
    told: bool,
}

impl Previews<'_> {
    fn run(mut self, rx: &Receiver<Msg>) {
        self.recover();
        loop {
            let msg = match self.wait() {
                Some(wait) => rx.recv_timeout(wait),
                None => rx.recv().map_err(RecvTimeoutError::from),
            };
            // Before the message: it would only fail on a lost device.
            self.check_device();
            match msg {
                Ok(Msg::Targets(t)) => {
                    self.wanted = t;
                    // Right after a driver reset or a display change Windows may not let a
                    // screen be captured yet, and the app sends its targets only once.
                    if !self.start_missing() && self.retry.is_none() {
                        self.try_later();
                    }
                }
                Ok(Msg::Restart) => {
                    self.wanted.clear();
                    self.close_all();
                }
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.recover();
        }
        self.close_all();
    }

    /// How long to wait for a message; `None`: until one comes.
    fn wait(&self) -> Option<Duration> {
        match self.retry {
            // Nothing to show: nothing to put back until there is.
            _ if self.wanted.is_empty() => None,
            Some(at) => Some(at.saturating_duration_since(Instant::now())),
            None => Some(DEVICE_CHECK),
        }
    }

    /// Lets go of the device and its sessions once the driver has dropped it.
    fn check_device(&mut self) {
        let Some(why) = self.gpu.as_ref().and_then(|g| g.lost()) else {
            return;
        };
        tracing::warn!(error = %why, "capture: the graphics device is gone; making another");
        self.close_all();
        self.gpu = None;
        self.retry = Some(Instant::now());
    }

    /// When it's time: makes the device if there's none, and starts what's missing.
    fn recover(&mut self) {
        if self.retry.is_none_or(|at| Instant::now() < at) {
            return;
        }
        if self.gpu.is_none() {
            match Gpu::new() {
                Ok(g) => {
                    self.gpu = Some(Arc::new(g));
                    tracing::info!("capture: graphics device ready");
                }
                Err(e) if self.told => tracing::debug!(error = %e, "capture: no D3D11 device"),
                Err(e) => tracing::warn!(error = %e, "capture: no D3D11 device"),
            }
        }
        if self.gpu.is_some() && self.start_missing() {
            self.backoff.worked();
            self.retry = None;
            self.told = false;
        } else {
            self.try_later();
        }
    }

    /// Something didn't start, and the log says so: tries again after a while.
    fn try_later(&mut self) {
        self.retry = Some(Instant::now() + self.backoff.failed());
        self.told = true;
    }

    /// Has a session for each wanted target and no other; false when one didn't start.
    fn start_missing(&mut self) -> bool {
        let (wanted, slots) = (&self.wanted, self.slots);
        self.sessions.retain(|name, s| {
            let keep = wanted
                .iter()
                .any(|t| &t.gdi_name == name && t.rect == s.target.rect);
            if !keep {
                s.close();
                lock(slots).remove(name);
            }
            keep
        });
        let Some(gpu) = &self.gpu else {
            return wanted.is_empty();
        };
        let mut all = true;
        for t in wanted {
            if let Some(s) = self.sessions.get_mut(&t.gdi_name) {
                s.update(t);
                continue;
            }
            match Session::start(gpu, t, self.borderless, slots, Arc::clone(self.on_frame)) {
                Ok(s) => {
                    self.sessions.insert(t.gdi_name.clone(), s);
                }
                Err(e) => {
                    if self.told {
                        tracing::debug!("capture {}: {e}", t.gdi_name);
                    } else {
                        tracing::warn!("capture {}: {e}", t.gdi_name);
                    }
                    all = false;
                }
            }
        }
        all
    }

    fn close_all(&mut self) {
        for (name, s) in self.sessions.drain() {
            s.close();
            lock(self.slots).remove(&name);
        }
    }
}

/// The D3D11 device shared by all sessions. The immediate context is used from several
/// thread-pool threads, so it's behind a mutex and D3D's own multithread protection.
pub(crate) struct Gpu {
    pub(crate) device: ID3D11Device,
    pub(crate) context: Mutex<ID3D11DeviceContext>,
    pub(crate) winrt: IDirect3DDevice,
    /// The overlapped desktop's canvas and swap chain (`crate::overlap`), when this
    /// device is one's; the previews' devices leave it empty.
    pub(crate) overlap: Mutex<Option<crate::overlap::Surface>>,
}

// SAFETY: ID3D11Device is free-threaded; the immediate context is only used under
// `context`'s mutex (and D3D's multithread protection is on); the WinRT device is agile.
unsafe impl Send for Gpu {}
// SAFETY: as above.
unsafe impl Sync for Gpu {}

impl Gpu {
    pub(crate) fn new() -> windows::core::Result<Self> {
        let mut device = None;
        let mut context = None;
        // SAFETY: standard device creation with out-pointers to Options.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?
        };
        let device: ID3D11Device = device.ok_or_else(windows::core::Error::empty)?;
        let context: ID3D11DeviceContext = context.ok_or_else(windows::core::Error::empty)?;
        // SAFETY: plain COM calls on the device we just made.
        unsafe {
            let _ = context
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
        }
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: wraps our DXGI device for WinRT.
        let winrt: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        Ok(Self {
            device,
            context: Mutex::new(context),
            winrt,
            overlap: Mutex::new(None),
        })
    }

    /// Why the device is gone for good (the driver crashed, was reset or updated); `None`
    /// while it works. Another error of a call says nothing about the device.
    pub(crate) fn lost(&self) -> Option<windows::core::Error> {
        // SAFETY: a plain query on our device.
        unsafe { self.device.GetDeviceRemovedReason() }.err()
    }
}

struct Session {
    target: Target,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    processor: Arc<Mutex<Processor>>,
}

impl Session {
    fn start(
        gpu: &Arc<Gpu>,
        t: &Target,
        borderless: bool,
        slots: &Slots,
        on_frame: OnFrame,
    ) -> windows::core::Result<Self> {
        let center = POINT {
            x: t.rect.x + t.rect.w / 2,
            y: t.rect.y + t.rect.h / 2,
        };
        // SAFETY: plain Win32 call.
        let monitor = unsafe { MonitorFromPoint(center, MONITOR_DEFAULTTONULL) };
        if monitor.is_invalid() {
            return Err(windows::core::Error::empty());
        }
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: valid monitor handle.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&gpu.winrt, FORMAT, 2, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        // The optional settings below don't stop a preview if Windows refuses them.
        if let Err(e) = session.SetIsCursorCaptureEnabled(t.cursor) {
            tracing::debug!("capture {}: cursor setting: {e}", t.gdi_name);
        }
        if borderless && let Err(e) = session.SetIsBorderRequired(false) {
            tracing::debug!("capture {}: borderless: {e}", t.gdi_name);
        }
        // Windows paces frames itself and always delivers the latest one. Only if it
        // refuses does the handler drop frames that come too soon (which can leave the
        // preview one change behind on a screen that then goes still).
        let native_pacing = match session.SetMinUpdateInterval(interval(t.interval_ms)) {
            Ok(()) => true,
            Err(e) => {
                tracing::debug!(
                    "capture {}: update interval: {e}; pacing in-app",
                    t.gdi_name
                );
                false
            }
        };

        // Windows 11 24H2 reports each frame's changed rectangles; without that, every
        // frame is read back whole.
        let dirty_regions =
            match session.SetDirtyRegionMode(GraphicsCaptureDirtyRegionMode::ReportOnly) {
                Ok(()) => true,
                Err(e) => {
                    tracing::debug!(
                        monitor = %t.gdi_name,
                        error = %e,
                        "capture: no changed regions; full frames"
                    );
                    false
                }
            };

        let mirror = SharedMirror::default();
        lock(slots).insert(t.gdi_name.clone(), std::sync::Arc::clone(&mirror));
        let processor = Arc::new(Mutex::new(Processor::new(
            t,
            size,
            native_pacing,
            dirty_regions,
            mirror,
        )));
        let handler_proc = std::sync::Arc::clone(&processor);
        let handler_gpu = std::sync::Arc::clone(gpu);
        let name = t.gdi_name.clone();
        pool.FrameArrived(
            &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                let Some(pool) = pool.as_ref() else {
                    return Ok(());
                };
                let frame = pool.TryGetNextFrame()?;
                let delivered = lock(&handler_proc).on_frame(&handler_gpu, pool, &frame);
                let _ = frame.Close();
                match delivered {
                    Ok(true) => on_frame(),
                    Ok(false) => {}
                    Err(e) => tracing::debug!("capture {name}: frame failed: {e}"),
                }
                Ok(())
            }),
        )?;
        session.StartCapture()?;
        tracing::info!(
            monitor = %t.gdi_name,
            width = size.Width,
            height = size.Height,
            dirty_regions,
            "capture started"
        );
        Ok(Self {
            target: t.clone(),
            session,
            pool,
            processor,
        })
    }

    /// Applies settings that don't need a new session.
    fn update(&mut self, t: &Target) {
        if *t == self.target {
            return;
        }
        if t.cursor != self.target.cursor {
            let _ = self.session.SetIsCursorCaptureEnabled(t.cursor);
        }
        if t.interval_ms != self.target.interval_ms
            && self
                .session
                .SetMinUpdateInterval(interval(t.interval_ms))
                .is_err()
        {
            lock(&self.processor).native_pacing = false;
        }
        lock(&self.processor).retarget(t);
        self.target = t.clone();
    }

    fn close(&self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
        tracing::info!("capture {} stopped", self.target.gdi_name);
    }
}

/// Every screen is captured as 8-bit BGRA. On HDR screens Windows converts to SDR itself:
/// highlights may clip, which previews can live with, and it's half the data of FP16.
pub(crate) const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

fn interval(ms: u32) -> TimeSpan {
    TimeSpan {
        Duration: i64::from(ms) * 10_000,
    }
}

/// Per-session GPU resources, frame pacing and change tracking. Lives behind the
/// session's mutex.
struct Processor {
    width: u32,
    interval: Duration,
    /// Windows applies `interval` (`MinUpdateInterval`); otherwise frames are dropped here.
    native_pacing: bool,
    /// Windows reports changed rectangles (`DirtyRegionMode`).
    dirty_regions: bool,
    size: SizeInt32,
    last: Option<Instant>,
    /// When the whole image was last read back.
    last_full: Option<Instant>,
    /// Changed rectangles, in full-size pixels, not yet read back (frames dropped by
    /// in-app pacing add theirs here).
    pending: Vec<Region>,
    /// Everything is due to be read back.
    pending_all: bool,
    /// The cursor is drawn into frames.
    cursor: bool,
    /// The monitor's top-left on the desktop, to place the cursor in the frame.
    origin: (i32, i32),
    /// Where the cursor was drawn last, in frame pixels.
    last_cursor: Option<Region>,
    /// The cursor shape last seen, to notice a new shape in the same place.
    last_shape: isize,
    mips: Option<MipTexture>,
    staging: Option<(ID3D11Texture2D, (u32, u32), DXGI_FORMAT)>,
    mirror: SharedMirror,
}

/// Mip-mapped copy of the frame: texture, its SRV, (width, height, levels) and format.
type MipTexture = (
    ID3D11Texture2D,
    ID3D11ShaderResourceView,
    (u32, u32, u32),
    DXGI_FORMAT,
);

// SAFETY: a Processor's textures are created on the free-threaded device and only used
// while holding both the session's processor mutex and the device context mutex.
unsafe impl Send for Processor {}

impl Processor {
    fn new(
        t: &Target,
        size: SizeInt32,
        native_pacing: bool,
        dirty_regions: bool,
        mirror: SharedMirror,
    ) -> Self {
        let mut p = Self {
            width: t.width,
            interval: Duration::from_millis(u64::from(t.interval_ms)),
            native_pacing,
            dirty_regions,
            size,
            last: None,
            last_full: None,
            pending: Vec::new(),
            pending_all: true,
            cursor: t.cursor,
            origin: (t.rect.x, t.rect.y),
            last_cursor: None,
            last_shape: 0,
            mips: None,
            staging: None,
            mirror,
        };
        p.retarget(t);
        p
    }

    fn retarget(&mut self, t: &Target) {
        self.width = t.width.max(16);
        self.interval = Duration::from_millis(u64::from(t.interval_ms));
        if t.cursor != self.cursor {
            // Shown or hidden: redraw it all.
            self.cursor = t.cursor;
            self.pending_all = true;
        }
        self.origin = (t.rect.x, t.rect.y);
    }

    /// Notes the cursor's area as changed when it moved or changed shape, while it's shown.
    ///
    /// Windows may not count cursor drawing as a change on screen, so a moved cursor
    /// would smear and a new cursor shape wouldn't show. After a move the area covers the
    /// whole way from the last position, since the frame may have drawn the cursor
    /// anywhere between the two readings.
    fn track_cursor(&mut self, size: SizeInt32) {
        use windows::Win32::UI::WindowsAndMessaging::{CURSORINFO, GetCursorInfo};
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: out-pointer to a CURSORINFO with its size set.
        if unsafe { GetCursorInfo(&mut info) }.is_err() {
            return;
        }
        let p = info.ptScreenPos;
        let shape = info.hCursor.0 as isize;
        let (x, y) = (p.x - self.origin.0, p.y - self.origin.1);
        let now = Region::clipped(
            x - CURSOR_REACH,
            y - CURSOR_REACH,
            2 * CURSOR_REACH,
            2 * CURSOR_REACH,
            size.Width as u32,
            size.Height as u32,
        );
        // Neither moved nor changed shape: nothing to redraw.
        if now == self.last_cursor && shape == self.last_shape {
            return;
        }
        self.last_shape = shape;
        let area = match (self.last_cursor, now) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (a, b) => a.or(b),
        };
        if let Some(r) = area {
            pixels::add_region(&mut self.pending, r);
        }
        self.last_cursor = now;
    }

    /// Takes a frame; returns whether the preview changed.
    fn on_frame(
        &mut self,
        gpu: &Gpu,
        pool: &Direct3D11CaptureFramePool,
        frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
    ) -> windows::core::Result<bool> {
        let now = Instant::now();
        let content = frame.ContentSize()?;
        if content.Width <= 0 || content.Height <= 0 {
            return Ok(false);
        }
        if content != self.size {
            // Resolution changed: future frames need buffers of the new size.
            self.size = content;
            self.pending_all = true;
            pool.Recreate(&gpu.winrt, FORMAT, 2, content)?;
        }
        // What changed in this frame. Noted even for a frame dropped below, so the next
        // one read back includes it.
        if self.cursor && self.dirty_regions {
            self.track_cursor(content);
        }
        if self.dirty_regions && !self.pending_all {
            match changed_regions(frame, content) {
                Some(parts) => {
                    for r in parts {
                        pixels::add_region(&mut self.pending, r);
                    }
                }
                None => self.pending_all = true,
            }
        } else {
            self.pending_all = true;
        }
        if !self.native_pacing && self.last.is_some_and(|l| now - l < self.interval) {
            return Ok(false);
        }
        let full_due = self.last_full.is_none_or(|t| now - t >= FULL_EVERY);
        if !self.pending_all && !full_due && self.pending.is_empty() {
            // Nothing on screen changed (Windows still sends frames now and then). Not a
            // read-back, so it doesn't start a new pacing interval.
            return Ok(false);
        }
        self.last = Some(now);
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface is a D3D11 texture on our device.
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        self.read_back(
            gpu,
            &texture,
            content.Width as u32,
            content.Height as u32,
            full_due,
        )?;
        Ok(true)
    }

    /// Downscales `src` on the GPU and reads the changed parts (or all of it) back into
    /// the mirror.
    fn read_back(
        &mut self,
        gpu: &Gpu,
        src: &ID3D11Texture2D,
        w: u32,
        h: u32,
        full_due: bool,
    ) -> windows::core::Result<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: out-pointer to a desc.
        unsafe { src.GetDesc(&mut desc) };
        let format = desc.Format;
        // Right after a resolution change the content can outgrow this frame's buffer.
        let (w, h) = (w.min(desc.Width), h.min(desc.Height));
        let level = pixels::mip_level(w, self.width);
        let (mw, mh) = pixels::mip_size(w, h, level);
        let resized = {
            let m = lock(&self.mirror);
            (m.width, m.height) != (mw, mh)
        };
        let full = self.pending_all || full_due || resized;
        let regions: Vec<Region> = if full {
            vec![Region::full(mw, mh)]
        } else {
            let mut at_level = Vec::with_capacity(self.pending.len());
            for r in self
                .pending
                .iter()
                .filter_map(|r| r.at_level(level, mw, mh))
            {
                pixels::add_region(&mut at_level, r);
            }
            at_level
        };
        let src_box = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: w,
            bottom: h,
            back: 1,
        };
        let to_box = |r: Region| D3D11_BOX {
            left: r.x,
            top: r.y,
            front: 0,
            right: r.x + r.w,
            bottom: r.y + r.h,
            back: 1,
        };

        let staging = self.staging(gpu, mw, mh, format)?;
        let ctx = lock(&gpu.context);
        // SAFETY: all resources belong to `gpu.device`; the boxes lie inside the textures
        // (regions are clipped to the mip's size); the mapped pointer is read only between
        // Map and Unmap, within RowPitch × rows.
        unsafe {
            if level == 0 {
                for &r in &regions {
                    ctx.CopySubresourceRegion(&staging, 0, r.x, r.y, 0, src, 0, Some(&to_box(r)));
                }
            } else {
                let (mips, srv) = self.mips(gpu, w, h, level + 1, format)?;
                ctx.CopySubresourceRegion(&mips, 0, 0, 0, 0, src, 0, Some(&src_box));
                ctx.GenerateMips(&srv);
                for &r in &regions {
                    ctx.CopySubresourceRegion(
                        &staging,
                        0,
                        r.x,
                        r.y,
                        0,
                        &mips,
                        level,
                        Some(&to_box(r)),
                    );
                }
            }
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let pitch = mapped.RowPitch as usize;
            let data = std::slice::from_raw_parts(mapped.pData as *const u8, pitch * mh as usize);
            let mut m = lock(&self.mirror);
            if resized {
                m.width = mw;
                m.height = mh;
                m.rgba = vec![0; mw as usize * mh as usize * 4];
            }
            for &r in &regions {
                pixels::bgra8_region_into(data, pitch, r, &mut m.rgba, mw);
            }
            m.changed = match std::mem::take(&mut m.changed) {
                _ if full => Changed::All,
                Changed::All => Changed::All,
                Changed::Nothing => Changed::Parts(regions),
                Changed::Parts(mut parts) => {
                    for r in regions {
                        pixels::add_region(&mut parts, r);
                    }
                    Changed::Parts(parts)
                }
            };
            drop(m);
            ctx.Unmap(&staging, 0)
        };
        self.pending.clear();
        self.pending_all = false;
        if full {
            self.last_full = Some(Instant::now());
        }
        Ok(())
    }

    fn mips(
        &mut self,
        gpu: &Gpu,
        w: u32,
        h: u32,
        levels: u32,
        format: DXGI_FORMAT,
    ) -> windows::core::Result<(ID3D11Texture2D, ID3D11ShaderResourceView)> {
        if let Some((t, srv, key, f)) = &self.mips
            && *key == (w, h, levels)
            && *f == format
        {
            return Ok((t.clone(), srv.clone()));
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: levels,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        let mut tex = None;
        let mut srv = None;
        // SAFETY: valid desc and out-pointers.
        unsafe {
            gpu.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex_ref = tex.as_ref().ok_or_else(windows::core::Error::empty)?;
            gpu.device
                .CreateShaderResourceView(tex_ref, None, Some(&mut srv))?
        };
        let (tex, srv) = (
            tex.ok_or_else(windows::core::Error::empty)?,
            srv.ok_or_else(windows::core::Error::empty)?,
        );
        self.mips = Some((tex.clone(), srv.clone(), (w, h, levels), format));
        Ok((tex, srv))
    }

    fn staging(
        &mut self,
        gpu: &Gpu,
        w: u32,
        h: u32,
        format: DXGI_FORMAT,
    ) -> windows::core::Result<ID3D11Texture2D> {
        if let Some((t, size, f)) = &self.staging
            && *size == (w, h)
            && *f == format
        {
            return Ok(t.clone());
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut tex = None;
        // SAFETY: valid desc and out-pointer.
        unsafe { gpu.device.CreateTexture2D(&desc, None, Some(&mut tex))? };
        let tex = tex.ok_or_else(windows::core::Error::empty)?;
        self.staging = Some((tex.clone(), (w, h), format));
        Ok(tex)
    }
}

/// The changed parts of a frame, clipped to `size`; `None` if Windows didn't say.
fn changed_regions(
    frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
    size: SizeInt32,
) -> Option<Vec<Region>> {
    let list = frame.DirtyRegions().ok()?;
    let n = list.Size().ok()?;
    let (w, h) = (size.Width as u32, size.Height as u32);
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let r = list.GetAt(i).ok()?;
        if let Some(r) = Region::clipped(r.X, r.Y, r.Width, r.Height, w, h) {
            pixels::add_region(&mut out, r);
        }
    }
    Some(out)
}

/// The region only, not the pixels.
impl std::fmt::Debug for Patch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Patch")
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

/// Sizes and regions only, not the pixels.
impl std::fmt::Debug for Update {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Update")
            .field("width", &self.width)
            .field("height", &self.height)
            .field(
                "patches",
                &self.patches.iter().map(|p| p.region).collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Capture").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run on a Windows machine with `cargo test -p seraphim-win -- --ignored`.
    #[test]
    #[ignore = "needs real displays and a GPU"]
    fn captures_a_frame_from_every_display() {
        let monitors = crate::display::enumerate().unwrap();
        let (tx, rx) = channel();
        let capture = Capture::start(move || {
            let _ = tx.send(());
        })
        .unwrap();
        capture.set_targets(
            monitors
                .iter()
                .map(|m| Target {
                    gdi_name: m.gdi_name.clone(),
                    rect: m.rect,
                    width: 480,
                    interval_ms: 100,
                    cursor: false,
                })
                .collect(),
        );
        let mut seen = std::collections::HashSet::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while seen.len() < monitors.len() && Instant::now() < deadline {
            let _ = rx.recv_timeout(Duration::from_millis(200));
            for m in &monitors {
                if let Some(f) = capture.take(&m.gdi_name, None) {
                    // Nothing held yet, so the whole image comes back.
                    assert_eq!(f.patches.len(), 1);
                    assert_eq!(f.patches[0].rgba.len(), (f.width * f.height * 4) as usize);
                    assert!(
                        f.width >= 480 && f.width < 960 || f.width == m.rect.w as u32,
                        "{}",
                        f.width
                    );
                    seen.insert(m.gdi_name.clone());
                }
            }
        }
        assert_eq!(seen.len(), monitors.len(), "frames from {seen:?}");
    }
}
