//! The waiting music (soundboard button 0), through its own audio stream (WASAPI,
//! shared mode), as the Sync click's ([`crate::sync_audio`]).
//!
//! Its own stream, so a cue on the soundboard plays over it rather than stopping it: the
//! music ducks under the cue instead ([`MusicStream::set_ducked`]). It fades in as it
//! starts and out when stopped ([`seraphim_core::music::level`]); the thread ends once
//! it's silent. A stream that can't open, or whose device goes, ends too, and says so in
//! the log.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use seraphim_core::music::level::Level;
use seraphim_core::music::{CHANNELS, SAMPLE_RATE, WaitingMusic};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVEFORMATEX, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

/// `WAVE_FORMAT_IEEE_FLOAT`: 32-bit float samples.
const FLOAT_FORMAT: u16 = 3;
/// The stream's buffer, in 100 ns: a fifth of a second, so a busy moment never runs it
/// dry (music needn't be quick to answer; a duck or a fade is a little late at most).
const BUFFER_100NS: i64 = 2_000_000;
/// How often the buffer is topped up.
const TOP_UP: Duration = Duration::from_millis(20);

/// What the app and the stream's thread share.
#[derive(Debug, Default)]
struct Shared {
    /// Stop at once (dropped), with no fade.
    stop: AtomicBool,
    /// Fade out, then end.
    fade_out: AtomicBool,
    ducked: AtomicBool,
    /// The soundboard's volume, 0–1, as `f32` bits.
    volume: AtomicU32,
    /// Cleared when the thread ends: faded out, stopped, or its stream failed.
    alive: AtomicBool,
}

/// The waiting music playing; dropping it stops it at once (use [`Self::fade_out`]
/// first for a fade).
pub struct MusicStream {
    shared: Arc<Shared>,
    seed: u64,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for MusicStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MusicStream")
            .field("seed", &self.seed)
            .finish_non_exhaustive()
    }
}

impl MusicStream {
    /// Starts the piece from `seed` at `volume` (0–1), fading in. `None` when the thread
    /// can't start; a stream that can't open is logged, and [`Self::is_alive`] turns
    /// false.
    pub fn start(seed: u64, volume: f32) -> Option<Self> {
        let shared = Arc::new(Shared {
            volume: AtomicU32::new(volume.clamp(0.0, 1.0).to_bits()),
            alive: AtomicBool::new(true),
            ..Shared::default()
        });
        let theirs = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("waiting-music".into())
            .spawn(move || {
                if let Err(e) = run(seed, &theirs) {
                    tracing::warn!(error = %e, "waiting music: the stream ended");
                }
                theirs.alive.store(false, Ordering::SeqCst);
            })
            .ok()?;
        tracing::info!(seed, "waiting music: started");
        Some(Self {
            shared,
            seed,
            thread: Some(thread),
        })
    }

    /// The piece's seed.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Fades out; the thread ends once it's silent.
    pub fn fade_out(&self) {
        self.shared.fade_out.store(true, Ordering::SeqCst);
    }

    /// Whether it plays and isn't on its way out: what the button shows.
    pub fn is_playing(&self) -> bool {
        self.is_alive() && !self.shared.fade_out.load(Ordering::SeqCst)
    }

    /// Whether its thread still runs (fading out included).
    pub fn is_alive(&self) -> bool {
        self.shared.alive.load(Ordering::SeqCst)
    }

    /// Down to 30 % under a cue (`true`), or back up.
    pub fn set_ducked(&self, ducked: bool) {
        self.shared.ducked.store(ducked, Ordering::Relaxed);
    }

    /// The soundboard's volume, 0–1.
    pub fn set_volume(&self, volume: f32) {
        self.shared
            .volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

impl Drop for MusicStream {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(seed: u64, shared: &Shared) -> windows::core::Result<()> {
    // SAFETY: COM for this thread, released at its end.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let out = stream(seed, shared);
    // SAFETY: matches the call above.
    unsafe { CoUninitialize() };
    out
}

fn stream(seed: u64, shared: &Shared) -> windows::core::Result<()> {
    let mut music = WaitingMusic::new(seed);
    let mut level = Level::new(f32::from_bits(shared.volume.load(Ordering::Relaxed)));
    let channels = CHANNELS as u16;
    let block = channels * 4;
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT_FORMAT,
        nChannels: channels,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: 32,
        cbSize: 0,
    };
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
        while !shared.stop.load(Ordering::SeqCst) && !level.is_done() {
            let free = size - client.GetCurrentPadding()?;
            if free > 0 {
                if shared.fade_out.load(Ordering::SeqCst) {
                    level.fade_out();
                }
                level.set_ducked(shared.ducked.load(Ordering::Relaxed));
                level.set_volume(f32::from_bits(shared.volume.load(Ordering::Relaxed)));
                samples.resize(free as usize * CHANNELS, 0.0);
                music.fill(&mut samples);
                level.apply(&mut samples);
                let buf = render.GetBuffer(free)?.cast::<f32>();
                std::ptr::copy_nonoverlapping(samples.as_ptr(), buf, samples.len());
                render.ReleaseBuffer(free, 0)?;
            }
            // Started once the buffer is full, so it doesn't run dry at once.
            if !started {
                client.Start()?;
                started = true;
            }
            std::thread::sleep(TOP_UP);
        }
        // What's in the buffer still plays out (the tail of the fade), then it stops.
        if level.is_done() {
            std::thread::sleep(Duration::from_millis(
                (BUFFER_100NS / 10_000).try_into().unwrap_or(200),
            ));
        }
        client.Stop()?;
    };
    tracing::info!(seed, "waiting music: stopped");
    Ok(())
}
