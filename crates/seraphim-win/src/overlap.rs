//! The overlapped desktop of a joined pair of projectors (`seraphim_core::join`).
//!
//! Windows puts the two projectors edge to edge; with an overlap, the projectors' own
//! edge blending expects the strip at the seam on both. Seraphim covers the following
//! projector (right or lower) with a window showing a live copy of the desktop shifted
//! by the overlap: the leading projector's last strip, then the following projector's
//! own desktop moved over, its far strip left out (the projectors give it up for the
//! blend). Apps run once, where Windows put them; only their picture is copied.
//!
//! Both screens are captured with Windows.Graphics.Capture at full size. Each new frame
//! is copied on the GPU into its place in one staging texture the size of the following
//! screen, read back, and painted into the window. The window is click-through, never
//! activated and excluded from capture, so it never copies itself; Seraphim's own windows
//! (patterns, clock, media) are excluded too and stay drawn above it.

use std::cell::RefCell;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use seraphim_core::model::IRect;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind,
    GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, InvalidateRect,
    MONITOR_DEFAULTTONULL, MonitorFromPoint, PAINTSTRUCT, SetDIBitsToDevice,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, LWA_ALPHA, MSG, PostMessageW,
    PostQuitMessage, RegisterClassExW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes,
    SetWindowDisplayAffinity, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{IInspectable, Interface, factory, w};

use crate::capture::{FORMAT, Gpu, lock};

/// Posted to the window when a new frame is in its picture.
const WM_FRAME: u32 = WM_APP + 11;

/// One joined pair's overlapped desktop: where the two screens are, and the copies to make
/// (`seraphim_core::join::Span::desktop_copies`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlapSpec {
    /// The leading screen (left or top), desktop pixels.
    pub lead: IRect,
    /// The following screen (right or lower), which shows the shifted copy.
    pub follow: IRect,
    /// (from, to): the leading screen's strip, in its own pixels, and where it goes on
    /// the following screen; then the same for the following screen's own desktop.
    pub copies: [(IRect, IRect); 2],
}

/// The live overlapped desktop on one projector; dropping it takes it down.
pub struct OverlapDesktop {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for OverlapDesktop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlapDesktop").finish_non_exhaustive()
    }
}

/// The following screen's picture, painted by its window and written by the capture
/// handlers (top-down BGRA).
struct Picture {
    pixels: Mutex<Vec<u8>>,
    width: u32,
    height: u32,
}

thread_local! {
    /// The window thread's picture, for its WM_PAINT.
    static PICTURE: RefCell<Option<Arc<Picture>>> = const { RefCell::new(None) };
}

impl OverlapDesktop {
    /// Starts capturing both screens and shows the shifted copy over the following one.
    ///
    /// # Errors
    /// When the thread, the window, the GPU device or either capture can't start.
    pub fn start(spec: OverlapSpec) -> std::io::Result<Self> {
        let (tx, rx) = channel::<Result<isize, String>>();
        let thread = std::thread::Builder::new()
            .name("overlap-desktop".into())
            .spawn(move || run(spec, &tx))?;
        match rx.recv() {
            Ok(Ok(hwnd)) => {
                tracing::info!("overlapped desktop started");
                Ok(Self {
                    hwnd,
                    thread: Some(thread),
                })
            }
            Ok(Err(why)) => {
                let _ = thread.join();
                Err(std::io::Error::other(why))
            }
            Err(_) => {
                let _ = thread.join();
                Err(std::io::Error::other("overlapped desktop thread ended"))
            }
        }
    }

    /// Its window, to stack it among the other overlays.
    pub fn hwnd(&self) -> crate::Hwnd {
        crate::Hwnd(self.hwnd)
    }
}

impl Drop for OverlapDesktop {
    fn drop(&mut self) {
        // SAFETY: posting to our own window; harmless if it's already gone.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut std::ffi::c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The window thread: the window, both captures, then its message loop until closed.
fn run(spec: OverlapSpec, started: &std::sync::mpsc::Sender<Result<isize, String>>) {
    // SAFETY: initialises WinRT for this thread only (the frame handlers run on the
    // thread pool).
    if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        let _ = started.send(Err(format!("RoInitialize: {e}")));
        return;
    }
    let gpu = match Gpu::new() {
        Ok(g) => Arc::new(g),
        Err(e) => {
            let _ = started.send(Err(format!("no D3D11 device: {e}")));
            return;
        }
    };
    let (w, h) = (spec.follow.w.max(1) as u32, spec.follow.h.max(1) as u32);
    let picture = Arc::new(Picture {
        pixels: Mutex::new(vec![0; (w * h * 4) as usize]),
        width: w,
        height: h,
    });
    PICTURE.with(|p| *p.borrow_mut() = Some(Arc::clone(&picture)));
    let Some(hwnd) = create_window(spec.follow) else {
        let _ = started.send(Err("window not created".into()));
        return;
    };
    match staging_texture(&gpu, w, h) {
        Ok(t) => *lock(&gpu.staging) = Some(t),
        Err(e) => {
            let _ = started.send(Err(format!("staging texture: {e}")));
            return;
        }
    }
    // The same one-time permission the previews ask for: without it Windows draws a
    // yellow border round each captured screen.
    let borderless =
        GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
            .and_then(|op| op.join())
            .map(|s| s == AppCapabilityAccessStatus::Allowed)
            .unwrap_or(false);
    let mut sessions = Vec::with_capacity(2);
    for (screen, copy) in [(spec.lead, spec.copies[0]), (spec.follow, spec.copies[1])] {
        let job = Job {
            gpu: Arc::clone(&gpu),
            picture: Arc::clone(&picture),
            hwnd: hwnd.0 as isize,
            from: copy.0,
            to: copy.1,
        };
        match start_capture(screen, borderless, job) {
            Ok(s) => sessions.push(s),
            Err(e) => {
                for (s, p) in &sessions {
                    close(s, p);
                }
                let _ = started.send(Err(format!("capture: {e}")));
                return;
            }
        }
    }
    let _ = started.send(Ok(hwnd.0 as isize));
    let mut msg = MSG::default();
    // SAFETY: this thread's message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    for (s, p) in &sessions {
        close(s, p);
    }
    PICTURE.with(|p| *p.borrow_mut() = None);
}

fn close(session: &GraphicsCaptureSession, pool: &Direct3D11CaptureFramePool) {
    let _ = session.Close();
    let _ = pool.Close();
}

/// What one screen's frames are copied into: its part of the following screen's picture.
struct Job {
    /// This desktop's own device, holding the staging texture the size of the picture.
    gpu: Arc<Gpu>,
    picture: Arc<Picture>,
    hwnd: isize,
    /// Where on the captured screen, in its own pixels.
    from: IRect,
    /// Where in the following screen's picture.
    to: IRect,
}

fn start_capture(
    screen: IRect,
    borderless: bool,
    job: Job,
) -> windows::core::Result<(GraphicsCaptureSession, Direct3D11CaptureFramePool)> {
    let center = POINT {
        x: screen.x + screen.w / 2,
        y: screen.y + screen.h / 2,
    };
    // SAFETY: plain Win32 call.
    let monitor = unsafe { MonitorFromPoint(center, MONITOR_DEFAULTTONULL) };
    if monitor.is_invalid() {
        return Err(windows::core::Error::empty());
    }
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    // SAFETY: a valid monitor handle.
    let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
    let size = item.Size()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&job.gpu.winrt, FORMAT, 2, size)?;
    let session = pool.CreateCaptureSession(&item)?;
    // The real pointer stays where Windows draws it; a copied one would show twice.
    let _ = session.SetIsCursorCaptureEnabled(false);
    if borderless {
        let _ = session.SetIsBorderRequired(false);
    }
    let job = Arc::new(job);
    pool.FrameArrived(
        &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
            let Some(pool) = pool.as_ref() else {
                return Ok(());
            };
            let frame = pool.TryGetNextFrame()?;
            let copied = copy_frame(&job, &frame);
            let _ = frame.Close();
            match copied {
                // SAFETY: posting to our own window; harmless if it's gone.
                Ok(()) => unsafe {
                    let _ = PostMessageW(
                        Some(HWND(job.hwnd as *mut std::ffi::c_void)),
                        WM_FRAME,
                        WPARAM(0),
                        LPARAM(0),
                    );
                },
                Err(e) => tracing::debug!(error = %e, "overlapped desktop: frame skipped"),
            }
            Ok(())
        }),
    )?;
    session.StartCapture()?;
    Ok((session, pool))
}

/// Copies a frame's part into place on the GPU, then reads that part back into the
/// picture.
fn copy_frame(
    job: &Job,
    frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
) -> windows::core::Result<()> {
    let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
    // SAFETY: the surface is a D3D11 texture on our device.
    let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: out-pointer to a desc.
    unsafe { texture.GetDesc(&mut desc) };
    // Clipped to the frame (a screen mid-resize) and to the picture.
    let (fw, fh) = (desc.Width as i32, desc.Height as i32);
    let (pw, ph) = (job.picture.width as i32, job.picture.height as i32);
    let w = job.from.w.min(fw - job.from.x).min(pw - job.to.x);
    let h = job.from.h.min(fh - job.from.y).min(ph - job.to.y);
    if w <= 0 || h <= 0 || job.from.x < 0 || job.from.y < 0 {
        return Ok(());
    }
    let src = D3D11_BOX {
        left: job.from.x as u32,
        top: job.from.y as u32,
        front: 0,
        right: (job.from.x + w) as u32,
        bottom: (job.from.y + h) as u32,
        back: 1,
    };
    let ctx = lock(&job.gpu.context);
    let staging_slot = lock(&job.gpu.staging);
    let Some(staging) = staging_slot.as_ref() else {
        return Ok(());
    };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: both textures are on our device, the box lies within the source, and the
    // destination point plus the box's size within the staging texture (clipped above);
    // the mapped memory is read only between Map and Unmap.
    unsafe {
        ctx.CopySubresourceRegion(
            staging,
            0,
            job.to.x as u32,
            job.to.y as u32,
            0,
            &texture,
            0,
            Some(&src),
        );
        ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let mut pixels = lock(&job.picture.pixels);
        let row = (w * 4) as usize;
        for y in 0..h {
            let line = (job.to.y + y) as usize;
            let from = mapped
                .pData
                .cast::<u8>()
                .add(line * mapped.RowPitch as usize + job.to.x as usize * 4);
            let at = (line * pw as usize + job.to.x as usize) * 4;
            std::ptr::copy_nonoverlapping(from, pixels[at..at + row].as_mut_ptr(), row);
        }
        drop(pixels);
        ctx.Unmap(staging, 0)
    };
    Ok(())
}

fn staging_texture(gpu: &Gpu, w: u32, h: u32) -> windows::core::Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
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
    // SAFETY: a valid desc and out-pointer.
    unsafe { gpu.device.CreateTexture2D(&desc, None, Some(&mut tex))? };
    tex.ok_or_else(windows::core::Error::empty)
}

fn create_window(rect: IRect) -> Option<HWND> {
    static REGISTER: std::sync::Once = std::sync::Once::new();
    // SAFETY: class registration and window creation on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        REGISTER.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: w!("SeraphimOverlapDesktop"),
                ..Default::default()
            };
            RegisterClassExW(&class);
        });
        let hwnd = CreateWindowExW(
            // Click-through (layered + transparent), never activated; Seraphim stacks it
            // under its other overlays.
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("SeraphimOverlapDesktop"),
            w!("Seraphim overlapped desktop"),
            WS_POPUP,
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .inspect_err(|e| tracing::error!("overlapped desktop window: {e}"))
        .ok()?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        // Never in a capture: above all, never in its own.
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(hwnd)
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_FRAME => {
            // SAFETY: our own window, on this thread.
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            LRESULT(0)
        }
        WM_PAINT => {
            // SAFETY: standard WM_PAINT; the picture's buffer is width × height × 4 and
            // held locked for the call.
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                PICTURE.with(|p| {
                    if let Some(p) = p.borrow().as_ref() {
                        let pixels = lock(&p.pixels);
                        let info = BITMAPINFO {
                            bmiHeader: BITMAPINFOHEADER {
                                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                                biWidth: p.width as i32,
                                biHeight: -(p.height as i32),
                                biPlanes: 1,
                                biBitCount: 32,
                                biCompression: BI_RGB.0,
                                ..Default::default()
                            },
                            ..Default::default()
                        };
                        SetDIBitsToDevice(
                            hdc,
                            0,
                            0,
                            p.width,
                            p.height,
                            0,
                            0,
                            0,
                            p.height,
                            pixels.as_ptr().cast(),
                            &info,
                            DIB_RGB_COLORS,
                        );
                    }
                });
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling (WM_CLOSE destroys the window).
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
