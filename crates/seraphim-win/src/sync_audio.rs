//! The Sync pattern's click, through its own audio stream (WASAPI, shared mode).
//!
//! The stream plays all the time the pattern shows, silence but for the click. Each
//! click goes into the stream at the sample the sound device says will be heard on the
//! second (`IAudioClock`: which sample plays at which moment of the system's precise
//! clock), so it sounds on the second as the flash is seen on it, to within a sample.
//! What the device and the speakers add after that is what the pattern measures. A
//! stream that ends (its device unplugged or no longer the default) says so
//! ([`SyncClick::is_alive`]), for a new one on the current device.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioClock, IAudioRenderClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

/// The stream's sample rate, Hz: Windows converts it to the device's own.
const RATE: u32 = 48_000;
/// Channels: the same click on both.
const CHANNELS: u16 = 2;
/// `WAVE_FORMAT_IEEE_FLOAT`: 32-bit float samples.
const FLOAT_FORMAT: u16 = 3;
/// The stream's buffer, in 100 ns: short, so a click written now is near, but long
/// enough that a busy moment never runs it dry.
const BUFFER_100NS: i64 = 400_000;
/// How often the buffer is topped up.
const TOP_UP: Duration = Duration::from_millis(4);
/// 100 ns steps in a second.
const TICKS_PER_SEC: f64 = 10_000_000.0;

/// How far the click is moved from the second, milliseconds (earlier when negative):
/// [`set_offset_ms`]. Read by the stream each time it tops up.
static OFFSET_MS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Moves the click from the second by `ms` (earlier when negative), at once.
pub fn set_offset_ms(ms: i32) {
    OFFSET_MS.store(ms, Ordering::SeqCst);
}

/// How far the click is moved now, milliseconds.
pub fn offset_ms() -> i32 {
    OFFSET_MS.load(Ordering::SeqCst)
}

/// The system's precise clock now, in 100 ns steps: the clock `IAudioClock` reports in.
pub fn now_100ns() -> u64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut count, mut freq) = (0i64, 0i64);
    // SAFETY: plain calls with valid out-pointers.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut freq);
    }
    (count as f64 * TICKS_PER_SEC / freq.max(1) as f64) as u64
}

/// The click stream; dropping it stops it.
pub struct SyncClick {
    stop: Arc<AtomicBool>,
    /// Cleared when the stream ends by itself.
    alive: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for SyncClick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncClick").finish_non_exhaustive()
    }
}

impl SyncClick {
    /// Starts clicking on every whole second after `epoch` ([`now_100ns`]'s clock).
    /// `None` when the thread can't start; a stream that can't open is logged.
    pub fn start(epoch: u64) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let (flag, living) = (Arc::clone(&stop), Arc::clone(&alive));
        let thread = std::thread::Builder::new()
            .name("sync-click".into())
            .spawn(move || {
                if let Err(e) = run(epoch, &flag) {
                    tracing::warn!(error = %e, "sync pattern: the click stream ended");
                }
                living.store(false, Ordering::SeqCst);
            })
            .ok()?;
        Some(Self {
            stop,
            alive,
            thread: Some(thread),
        })
    }

    /// Whether the stream still plays: `false` once it ended by itself (its device went).
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }
}

impl Drop for SyncClick {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(epoch: u64, stop: &AtomicBool) -> windows::core::Result<()> {
    // SAFETY: COM for this thread, released at its end.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let out = stream(epoch, stop);
    // SAFETY: matches the call above.
    unsafe { CoUninitialize() };
    out
}

fn stream(epoch: u64, stop: &AtomicBool) -> windows::core::Result<()> {
    let click = seraphim_core::sounds::click(RATE);
    let block = CHANNELS * 4;
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT_FORMAT,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    // SAFETY: plain COM calls; the format outlives Initialize, and each buffer is
    // written only within the frames GetBuffer gave.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER_100NS,
            0,
            &format,
            None,
        )?;
        let size = client.GetBufferSize()?;
        let render: IAudioRenderClient = client.GetService()?;
        let clock: IAudioClock = client.GetService()?;
        let freq = clock.GetFrequency()? as f64;
        // Silence to start with; the clock runs once the stream does.
        let buf = render.GetBuffer(size)?;
        std::ptr::write_bytes(buf, 0, size as usize * usize::from(block));
        render.ReleaseBuffer(size, 0)?;
        let mut written = u64::from(size);
        client.Start()?;
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(TOP_UP);
            let free = size - client.GetCurrentPadding()?;
            if free == 0 {
                continue;
            }
            // Which sample was heard when: the stream's first sample (number 0) is heard
            // `first` seconds after the epoch, and each after it 1/RATE later.
            let (mut pos, mut qpc) = (0u64, 0u64);
            clock.GetPosition(&mut pos, Some(&mut qpc))?;
            // Moved by the offset: a click due at the second plays `offset` later.
            let offset = f64::from(offset_ms()) / 1000.0;
            let first = (qpc as f64 - epoch as f64) / TICKS_PER_SEC - pos as f64 / freq - offset;
            let buf = render.GetBuffer(free)?.cast::<f32>();
            for i in 0..free as usize {
                let t = first + (written + i as u64) as f64 / f64::from(RATE);
                let v = seraphim_core::patterns::sync::click_value(t, &click, RATE);
                for c in 0..usize::from(CHANNELS) {
                    *buf.add(i * usize::from(CHANNELS) + c) = v;
                }
            }
            render.ReleaseBuffer(free, 0)?;
            written += u64::from(free);
        }
        client.Stop()?;
    };
    Ok(())
}
