//! The overlapped desktop of a joined pair of projectors (`seraphim_core::join`).
//!
//! Windows puts the two projectors edge to edge; with an overlap, the projectors' own
//! edge blending expects the strip at the seam on both. Seraphim covers the following
//! projector (right or lower) with a window showing a live copy of the desktop shifted
//! by the overlap: the leading projector's last strip, then the following projector's
//! own desktop moved over, its far strip left out (the projectors give it up for the
//! blend). Apps run once, where Windows put them; only their picture is copied.
//!
//! All on the GPU: both screens are captured with Windows.Graphics.Capture at full size;
//! each new frame's part is copied into a canvas texture the size of the following
//! screen, the canvas into a DirectComposition swap chain, and presented. Nothing is read
//! back to the CPU. The window is click-through, never activated and excluded from
//! capture, so it never copies itself; Seraphim's own windows (patterns, clock, media)
//! are excluded too and stay drawn above it.

use std::sync::Arc;
use std::sync::mpsc::channel;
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
    D3D11_BOX, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, LWA_ALPHA, MSG, PostMessageW,
    PostQuitMessage, RegisterClassExW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes,
    SetWindowDisplayAffinity, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WM_CLOSE, WM_DESTROY,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{IInspectable, Interface, factory, w};

use crate::capture::{FORMAT, Gpu, lock};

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

/// What the frames are drawn into, kept by the desktop's own [`Gpu`] (used only under its
/// context's lock): the whole picture, kept between frames as each screen updates only
/// its part, and the swap chain the window shows.
pub(crate) struct Surface {
    canvas: ID3D11Texture2D,
    swap_chain: IDXGISwapChain1,
}

impl OverlapDesktop {
    /// Starts capturing both screens and shows the shifted copy over the following one.
    ///
    /// # Errors
    /// When the thread, the window, the GPU device, the swap chain or either capture
    /// can't start.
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

/// The composition objects showing the swap chain in the window, kept alive on the
/// window's thread for as long as it shows.
struct Composition {
    _device: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

/// The window thread: the window, its swap chain, both captures, then its message loop
/// until closed.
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
    let Some(hwnd) = create_window(spec.follow) else {
        let _ = started.send(Err("window not created".into()));
        return;
    };
    let (w, h) = (spec.follow.w.max(1) as u32, spec.follow.h.max(1) as u32);
    let _composition = match show_swap_chain(&gpu, hwnd, w, h) {
        Ok(c) => c,
        Err(e) => {
            let _ = started.send(Err(format!("swap chain: {e}")));
            return;
        }
    };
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
            from: copy.0,
            to: copy.1,
            size: (w, h),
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
    *lock(&gpu.overlap) = None;
}

/// Makes the canvas and the swap chain, shows the swap chain in `hwnd` through
/// DirectComposition, and presents the (black) canvas once.
fn show_swap_chain(gpu: &Gpu, hwnd: HWND, w: u32, h: u32) -> windows::core::Result<Composition> {
    let dxgi: IDXGIDevice = gpu.device.cast()?;
    // SAFETY: plain COM calls on our device and its adapter; the descs are valid for the
    // calls and the out-pointer is an Option.
    unsafe {
        let adapter: IDXGIAdapter = dxgi.GetAdapter()?;
        let factory: IDXGIFactory2 = adapter.GetParent()?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            // Opaque: the copy covers the screen.
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        let swap_chain = factory.CreateSwapChainForComposition(&gpu.device, &desc, None)?;
        let canvas_desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: 0,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut canvas = None;
        gpu.device
            .CreateTexture2D(&canvas_desc, None, Some(&mut canvas))?;
        let canvas = canvas.ok_or_else(windows::core::Error::empty)?;
        let device: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
        let target = device.CreateTargetForHwnd(hwnd, true)?;
        let visual = device.CreateVisual()?;
        visual.SetContent(&swap_chain)?;
        target.SetRoot(&visual)?;
        device.Commit()?;
        let surface = Surface { canvas, swap_chain };
        present(gpu, &surface)?;
        *lock(&gpu.overlap) = Some(surface);
        Ok(Composition {
            _device: device,
            _target: target,
            _visual: visual,
        })
    }
}

/// Copies the canvas into the swap chain's back buffer and shows it.
fn present(gpu: &Gpu, s: &Surface) -> windows::core::Result<()> {
    let ctx = lock(&gpu.context);
    // SAFETY: plain COM calls on our own device's objects, under the context's lock.
    unsafe {
        let back: ID3D11Texture2D = s.swap_chain.GetBuffer(0)?;
        ctx.CopyResource(&back, &s.canvas);
        // Not waiting for the vertical blank: DirectComposition shows it on the next one
        // anyway, and a wait here would hold the other screen's frames back.
        s.swap_chain.Present(0, DXGI_PRESENT(0)).ok()
    }
}

fn close(session: &GraphicsCaptureSession, pool: &Direct3D11CaptureFramePool) {
    let _ = session.Close();
    let _ = pool.Close();
}

/// What one screen's frames are copied into: its part of the following screen's picture.
struct Job {
    /// This desktop's own device, holding its [`Surface`].
    gpu: Arc<Gpu>,
    /// Where on the captured screen, in its own pixels.
    from: IRect,
    /// Where in the following screen's picture.
    to: IRect,
    /// The picture's size, pixels.
    size: (u32, u32),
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
            if let Err(e) = copied {
                tracing::debug!(error = %e, "overlapped desktop: frame skipped");
            }
            Ok(())
        }),
    )?;
    session.StartCapture()?;
    Ok((session, pool))
}

/// Copies a frame's part into place in the canvas and presents the canvas: all on the
/// GPU.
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
    let (pw, ph) = (job.size.0 as i32, job.size.1 as i32);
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
    let surface = lock(&job.gpu.overlap);
    let Some(s) = surface.as_ref() else {
        return Ok(());
    };
    {
        let ctx = lock(&job.gpu.context);
        // SAFETY: both textures are on our device, the same format; the box lies within
        // the frame and lands within the canvas (clipped above).
        unsafe {
            ctx.CopySubresourceRegion(
                &s.canvas,
                0,
                job.to.x as u32,
                job.to.y as u32,
                0,
                &texture,
                0,
                Some(&src),
            );
        }
    }
    present(&job.gpu, s)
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
            // Click-through (layered + transparent), never activated, no GDI surface of
            // its own (DirectComposition draws it); Seraphim stacks it under its other
            // overlays.
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_NOREDIRECTIONBITMAP,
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
        .inspect_err(|e| tracing::error!(error = %e, "overlapped desktop window"))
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
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling (painting is DirectComposition's; WM_CLOSE destroys).
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
