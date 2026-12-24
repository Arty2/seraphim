//! The Noise pattern's hiss: white noise through its own audio stream (WASAPI, shared
//! mode), one for every screen showing Noise.
//!
//! Each output window showing Noise holds a [`Hiss`]; the stream plays while any is
//! held and stops with the last. Nothing in it is timed: it's only kept full. When its
//! device goes (or there's none yet), it starts again on the current default one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVEFORMATEX, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

/// The stream's sample rate, Hz: Windows converts it to the device's own.
const RATE: u32 = 48_000;
/// Channels: different noise on each, as static sounds.
const CHANNELS: u16 = 2;
/// `WAVE_FORMAT_IEEE_FLOAT`: 32-bit float samples.
const FLOAT_FORMAT: u16 = 3;
/// The stream's buffer, in 100 ns: 100 ms, long enough that a busy moment never runs
/// it dry; nothing in it needs to be heard at an exact moment.
const BUFFER_100NS: i64 = 1_000_000;
/// How often the buffer is topped up: well inside the buffer.
const TOP_UP: Duration = Duration::from_millis(20);
/// The hiss rises from silence over this many samples (20 ms), so it doesn't start
/// with a pop.
const FADE_IN: u32 = RATE / 50;
/// How long after a stream ended (its device went) the next is tried.
const RETRY: Duration = Duration::from_secs(1);

/// The running stream and how many windows hold it.
struct Shared {
    holders: usize,
    stream: Option<Stream>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    holders: 0,
    stream: None,
});

/// One window's hold on the hiss: it plays while any is held. Dropping it lets go.
pub struct Hiss(());

impl std::fmt::Debug for Hiss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hiss").finish_non_exhaustive()
    }
}

impl Hiss {
    /// Holds the hiss, starting it if it isn't playing.
    pub fn hold() -> Self {
        let mut s = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        s.holders += 1;
        if s.stream.is_none() {
            s.stream = Stream::start();
        }
        Self(())
    }
}

impl Drop for Hiss {
    fn drop(&mut self) {
        let stream = {
            let mut s = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
            s.holders = s.holders.saturating_sub(1);
            if s.holders == 0 {
                s.stream.take()
            } else {
                None
            }
        };
        // Stopped outside the lock: it waits for the stream's thread.
        drop(stream);
    }
}

/// The stream's thread; dropping it stops it.
struct Stream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    /// `None` when the thread can't start; a stream that can't open is logged.
    fn start() -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("noise-hiss".into())
            .spawn(move || {
                let mut last = None;
                while let Err(e) = run(&flag) {
                    // Said once, not each second of a PC with no sound output.
                    if last.replace(e.code()) != Some(e.code()) {
                        tracing::warn!(error = %e, "noise pattern: the hiss stream ended");
                    }
                    let until = Instant::now() + RETRY;
                    while Instant::now() < until {
                        if flag.load(Ordering::SeqCst) {
                            return;
                        }
                        std::thread::sleep(TOP_UP);
                    }
                }
            })
            .ok()?;
        Some(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(stop: &AtomicBool) -> windows::core::Result<()> {
    // SAFETY: COM for this thread, released at its end.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let out = stream(stop);
    // SAFETY: matches the call above.
    unsafe { CoUninitialize() };
    out
}

fn stream(stop: &AtomicBool) -> windows::core::Result<()> {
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
    // Any start but 0 (xorshift's one dead state).
    let mut state = 0x9E37_79B9u32;
    let mut played = 0u32;
    let mut samples: Vec<f32> = Vec::new();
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
        let mut started = false;
        while !stop.load(Ordering::SeqCst) {
            let free = size - client.GetCurrentPadding()?;
            if free > 0 {
                let n = free as usize * usize::from(CHANNELS);
                samples.resize(n, 0.0);
                seraphim_core::sounds::hiss(&mut samples, &mut state);
                // The fade in, on each frame's channels alike.
                for (i, frame) in samples.chunks_exact_mut(usize::from(CHANNELS)).enumerate() {
                    let at = played.saturating_add(i as u32);
                    if at >= FADE_IN {
                        break;
                    }
                    let k = at as f32 / FADE_IN as f32;
                    frame.iter_mut().for_each(|v| *v *= k);
                }
                played = played.saturating_add(free);
                let buf = render.GetBuffer(free)?.cast::<f32>();
                std::ptr::copy_nonoverlapping(samples.as_ptr(), buf, n);
                render.ReleaseBuffer(free, 0)?;
            }
            if !started {
                client.Start()?;
                started = true;
            }
            std::thread::sleep(TOP_UP);
        }
        client.Stop()?;
    };
    Ok(())
}
