//! The soundboard's player: a sound file or a stream, through Windows' Media Foundation.
//!
//! `MFPlay` decodes whatever Windows supports (WAV, MP3, WMA, AAC, FLAC; HTTP streams it
//! can open).
//!
//! One sound at a time: another starts (fading in, or a cue at full level at once) while
//! the one before fades out under it; a stop fades out. Every fade takes [`FADE_MS`]. What plays can be paused
//! and resumed, and tells how far it has got ([`Sounds::progress`]). A sound that ends, or
//! can't be played, is reported ([`Sounds::events`]), never stopping anything else. Its
//! own thread, which pumps messages (MFPlay works through them) and steps the fades.
//!
//! A sound is heard whole: while one is likely, a silent stream keeps the output awake
//! ([`seraphim_core::output_wake`]), and one asked for while the output was quiet waits
//! for it to wake; one that ends plays out what's still on its way to the output before
//! it's shut.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seraphim_core::output_wake::OutputWake;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
    eConsole, eRender,
};
use windows::Win32::Media::MediaFoundation::{
    IMFMediaSource, IMFPMediaPlayer, MF_E_UNSUPPORTED_BYTESTREAM_TYPE, MF_OBJECT_INVALID,
    MF_PD_DURATION, MF_RESOLUTION_CONTENT_DOES_NOT_HAVE_TO_MATCH_EXTENSION_OR_MIME_TYPE,
    MF_RESOLUTION_MEDIASOURCE, MF_RESOLUTION_READ, MF_SOURCE_READER_MEDIASOURCE, MF_VERSION,
    MFCreateSourceReaderFromURL, MFCreateSourceResolver, MFP_MEDIAPLAYER_STATE_PLAYING,
    MFP_POSITIONTYPE_100NS, MFPCreateMediaPlayer, MFSTARTUP_FULL, MFShutdown, MFStartup,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToUInt64};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};
use windows::core::HSTRING;

/// How often the thread wakes while something plays: fades step and the end is noticed.
const TICK: Duration = Duration::from_millis(20);
/// How long a file may take to start before it's given up (an unreadable file).
const START_LIMIT: Duration = Duration::from_secs(5);
/// How long a stream may take to start: it connects and buffers first.
const STREAM_START_LIMIT: Duration = Duration::from_secs(20);
/// Every fade, in and out, and every stop: one second.
pub const FADE_MS: u32 = 1000;
/// How long a sound that ended is kept before it's shut: Windows says it ended once the
/// last of it is sent on, and shutting it at once could drop what's still buffered on
/// the way to the output.
const TAIL: Duration = Duration::from_millis(500);
/// How often the thread wakes while only the silent stream is open: well within
/// [`SILENCE_BUFFER_100NS`], so the stream never runs dry.
const SILENCE_TICK: Duration = Duration::from_millis(100);
/// The silent stream's buffer, in 100 ns: three tenths of a second.
const SILENCE_BUFFER_100NS: i64 = 3_000_000;
/// After the silent stream couldn't open (no output, or it went), how long before it's
/// tried again.
const SILENCE_RETRY: Duration = Duration::from_secs(5);
/// `WAVE_FORMAT_IEEE_FLOAT`: 32-bit float samples, as Windows mixes them.
const FLOAT_FORMAT: u16 = 3;
/// The silent stream's channels: stereo, which every output takes (Windows converts it).
const SILENCE_CHANNELS: u16 = 2;
/// The silent stream's sample rate: Windows converts it to the output's own.
const SILENCE_RATE: u32 = 48_000;

/// What happened to a sound, for the soundboard to show or act on. `id` is the one
/// [`Sounds::play`] gave it, so news of a sound since replaced is told apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundEvent {
    /// The sound came to its end by itself (not stopped or replaced).
    Ended { slot: usize, id: u64 },
    /// The sound couldn't be played, or stopped with an error.
    Failed { slot: usize, id: u64, why: Failure },
}

/// Why a sound failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// Windows couldn't open it: its own message.
    #[error("couldn't be opened: {0}")]
    Open(String),
    /// It opened but never started playing in time.
    #[error("didn't start")]
    NoStart,
    /// It stopped with an error: Windows' message.
    #[error("stopped with an error: {0}")]
    Broke(String),
}
/// No sound playing (the published slot).
const NONE: usize = usize::MAX;
/// Media Foundation counts time in 100-nanosecond units: this many to a millisecond.
const UNITS_PER_MS: u64 = 10_000;

/// How far the sound playing now has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Its button.
    pub slot: usize,
    /// The id [`Sounds::play`] gave it.
    pub id: u64,
    /// How far in.
    pub position: Duration,
    /// How long it is; none for a stream, or before it's known.
    pub length: Option<Duration>,
    /// Paused ([`Sounds::pause`]).
    pub paused: bool,
}

enum Cmd {
    Play {
        slot: usize,
        id: u64,
        source: String,
        volume: f32,
        fade_in: bool,
    },
    Volume(f32),
    Stop,
    Pause,
    Resume,
    Expect(bool),
}

/// The player's thread. Dropping it stops the sound and the thread.
pub struct Sounds {
    tx: Sender<Cmd>,
    playing: Arc<AtomicUsize>,
    progress: Arc<Mutex<Option<Progress>>>,
    events: Receiver<SoundEvent>,
    /// The last id [`Self::play`] gave.
    last_id: std::cell::Cell<u64>,
}

impl std::fmt::Debug for Sounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sounds").finish_non_exhaustive()
    }
}

impl Sounds {
    /// Starts the thread; `wake` runs when a sound starts or ends.
    ///
    /// # Errors
    ///
    /// When the thread can't be started.
    pub fn start(wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let (told, events) = channel();
        let playing = Arc::new(AtomicUsize::new(NONE));
        let shown = Arc::clone(&playing);
        let progress = Arc::new(Mutex::new(None));
        let far = Arc::clone(&progress);
        std::thread::Builder::new()
            .name("soundboard".into())
            .spawn(move || run(&rx, &shown, &far, &told, &wake))?;
        Ok(Self {
            tx,
            playing,
            progress,
            events,
            last_id: std::cell::Cell::new(0),
        })
    }

    /// Plays `source` (a file's path, or a stream's address) once for button `slot` at
    /// `volume` (0–1), fading in (`fade_in`) or at full level from its first moment (a
    /// cue); one that plays already fades out under it. Its id, which its [`SoundEvent`]s
    /// carry.
    pub fn play(&self, slot: usize, source: String, volume: f32, fade_in: bool) -> u64 {
        let id = self.last_id.get() + 1;
        self.last_id.set(id);
        let _ = self.tx.send(Cmd::Play {
            slot,
            id,
            source,
            volume: volume.clamp(0.0, 1.0),
            fade_in,
        });
        id
    }

    /// What happened since last asked: sounds that ended or failed.
    pub fn events(&self) -> Vec<SoundEvent> {
        self.events.try_iter().collect()
    }

    /// The buttons' volume (0–1), for what plays now too.
    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(Cmd::Volume(volume.clamp(0.0, 1.0)));
    }

    /// Stops what plays, fading it out over [`FADE_MS`].
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }

    /// Pauses what plays, where it is (no fade).
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }

    /// Plays on what was paused.
    pub fn resume(&self) {
        let _ = self.tx.send(Cmd::Resume);
    }

    /// Whether a sound is likely soon, so the output is kept awake for it.
    ///
    /// A countdown that will ring its bells, the waiting music playing: a sound then is
    /// heard from its start.
    pub fn expect(&self, likely: bool) {
        let _ = self.tx.send(Cmd::Expect(likely));
    }

    /// How far what plays now has got, if anything plays (or is paused).
    pub fn progress(&self) -> Option<Progress> {
        *seraphim_core::locks::lock(&self.progress)
    }

    /// The button whose sound plays now, if any.
    pub fn playing(&self) -> Option<usize> {
        let s = self.playing.load(Ordering::Relaxed);
        (s != NONE).then_some(s)
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

/// One sound playing (or starting), with its fade.
struct Voice {
    slot: usize,
    id: u64,
    player: IMFPMediaPlayer,
    /// The media source it plays when it was opened by its contents: the player doesn't
    /// shut down a source it was handed, so this does, after it.
    source: Option<IMFMediaSource>,
    /// When it was told to play, or will be ([`Self::start_at`]).
    started: Instant,
    /// Waiting for the output to wake: it starts then.
    start_at: Option<Instant>,
    /// It ended by itself then: kept for [`TAIL`] so what's buffered still plays.
    ended_at: Option<Instant>,
    /// How long it may take to start ([`START_LIMIT`], longer for a stream).
    limit: Duration,
    /// It reported playing at least once since it was told to (before that, "stopped" means
    /// "not yet").
    began: bool,
    /// Its level now, and where it's going: (from, to, start, ms).
    fade: (f32, f32, Instant, u32),
    /// Fading out to be dropped.
    leaving: bool,
    /// Paused: not playing, yet not at its end.
    paused: bool,
}

impl Voice {
    fn level(&self) -> f32 {
        let (from, to, at, ms) = self.fade;
        let t = (at.elapsed().as_millis() as f32 / ms.max(1) as f32).min(1.0);
        from + (to - from) * t
    }

    fn fade_to(&mut self, to: f32, ms: u32) {
        self.fade = (self.level(), to, Instant::now(), ms);
    }

    /// Steps it one tick: its level, its start when due, its end. False once it's done
    /// with (faded out, ended and played out, never started, or broken).
    fn step(
        &mut self,
        board: f32,
        now: Instant,
        told: &Sender<SoundEvent>,
        wake: &dyn Fn(),
    ) -> bool {
        if let Some(at) = self.ended_at {
            return now.saturating_duration_since(at) < TAIL;
        }
        if let Some(at) = self.start_at {
            // Replaced or stopped before it started: nothing to fade.
            if self.leaving {
                return false;
            }
            if self.paused || now < at {
                return true;
            }
            self.start_at = None;
            self.started = now;
            // SAFETY: plain COM call on a player owned by this thread.
            let _ = unsafe { self.player.Play() };
        }
        let level = self.level();
        // SAFETY: plain COM calls on a player owned by this thread.
        let state = unsafe {
            let _ = self.player.SetVolume(level * board);
            self.player.GetState()
        };
        let now_playing = state
            .as_ref()
            .is_ok_and(|s| *s == MFP_MEDIAPLAYER_STATE_PLAYING);
        self.began |= now_playing;
        let ended = self.began && !now_playing && !self.paused;
        let never = !self.began && !self.paused && self.started.elapsed() > self.limit;
        let faded = self.leaving && level <= 0.001;
        if !self.leaving {
            let event = match (&state, ended, never) {
                (Err(e), ..) => Some(SoundEvent::Failed {
                    slot: self.slot,
                    id: self.id,
                    why: Failure::Broke(e.message()),
                }),
                (_, true, _) => Some(SoundEvent::Ended {
                    slot: self.slot,
                    id: self.id,
                }),
                (_, _, true) => Some(SoundEvent::Failed {
                    slot: self.slot,
                    id: self.id,
                    why: Failure::NoStart,
                }),
                _ => None,
            };
            if let Some(e) = event {
                let _ = told.send(e);
                wake();
            }
        }
        if ended && !faded && state.is_ok() {
            self.leaving = true;
            self.ended_at = Some(now);
            return true;
        }
        !(ended || never || faded || state.is_err())
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        // SAFETY: plain COM calls on a player owned by this thread.
        unsafe {
            let _ = self.player.Stop();
            let _ = self.player.Shutdown();
            if let Some(source) = &self.source {
                let _ = source.Shutdown();
            }
        }
    }
}

/// A silent stream on the default output, keeping it awake while it's open.
struct Silence {
    client: IAudioClient,
    render: IAudioRenderClient,
    size: u32,
}

impl Silence {
    /// Opens and starts it on the output Windows plays sounds on.
    fn open() -> windows::core::Result<Self> {
        // Four bytes a sample.
        let block = SILENCE_CHANNELS * 4;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT_FORMAT,
            nChannels: SILENCE_CHANNELS,
            nSamplesPerSec: SILENCE_RATE,
            nAvgBytesPerSec: SILENCE_RATE * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        // SAFETY: plain COM calls; the format outlives Initialize.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            // The role Media Foundation's audio renderer plays the sounds on.
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                SILENCE_BUFFER_100NS,
                0,
                &format,
                None,
            )?;
            let size = client.GetBufferSize()?;
            let render: IAudioRenderClient = client.GetService()?;
            let silence = Self {
                client,
                render,
                size,
            };
            // Filled before it starts, so it doesn't run dry at once.
            silence.top_up()?;
            silence.client.Start()?;
            Ok(silence)
        }
    }

    /// Fills what's free of its buffer with silence.
    fn top_up(&self) -> windows::core::Result<()> {
        // SAFETY: plain COM calls; the buffer is only marked silent, never written.
        unsafe {
            let free = self.size - self.client.GetCurrentPadding()?;
            if free > 0 {
                let _ = self.render.GetBuffer(free)?;
                self.render
                    .ReleaseBuffer(free, AUDCLNT_BUFFERFLAGS_SILENT.0.cast_unsigned())?;
            }
        }
        Ok(())
    }
}

impl Drop for Silence {
    fn drop(&mut self) {
        // SAFETY: plain COM call on a client owned by this thread.
        let _ = unsafe { self.client.Stop() };
    }
}

/// The silent stream, open while [`OutputWake`] wants it.
#[derive(Default)]
struct Awake {
    stream: Option<Silence>,
    /// When it last failed to open or broke: not tried again for [`SILENCE_RETRY`].
    failed_at: Option<Instant>,
}

impl Awake {
    fn is_open(&self) -> bool {
        self.stream.is_some()
    }

    /// Opens, tops up or closes the stream as `wake` wants, and tells it.
    fn keep(&mut self, wake: &mut OutputWake, now: Instant) {
        if !wake.wanted(now) {
            self.stream = None;
        } else if let Some(s) = &self.stream {
            if let Err(e) = s.top_up() {
                // The output went (unplugged, or another became the default).
                tracing::info!(error = %e, "soundboard: the silent stream ended");
                self.stream = None;
                self.failed_at = Some(now);
            }
        } else if self
            .failed_at
            .is_none_or(|at| now.saturating_duration_since(at) >= SILENCE_RETRY)
        {
            match Silence::open() {
                Ok(s) => {
                    self.stream = Some(s);
                    self.failed_at = None;
                }
                Err(e) => {
                    tracing::info!(error = %e, "soundboard: no silent stream to wake the output");
                    self.failed_at = Some(now);
                }
            }
        }
        wake.set_open(self.stream.is_some(), now);
    }
}

fn run(
    rx: &Receiver<Cmd>,
    playing: &AtomicUsize,
    progress: &Mutex<Option<Progress>>,
    told: &Sender<SoundEvent>,
    wake: &dyn Fn(),
) {
    // SAFETY: COM and Media Foundation for this thread, shut down at its end.
    let ok = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok()
            && MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok()
    };
    if !ok {
        tracing::warn!("soundboard: Media Foundation didn't start");
        return;
    }
    let mut voices: Vec<Voice> = Vec::new();
    let mut output = OutputWake::default();
    let mut awake = Awake::default();
    // The buttons' volume: gliding from one value to the next (`from`, `to`, since).
    let mut volume = (1.0f32, 1.0f32, Instant::now());
    let glide_to = |volume: &mut (f32, f32, Instant), to: f32| {
        let now = seraphim_core::music::level::glide(
            volume.0,
            volume.1,
            volume.2.elapsed().as_secs_f32(),
        );
        *volume = (now, to, Instant::now());
    };
    loop {
        let wait = if !voices.is_empty() {
            Some(TICK)
        } else if awake.is_open() {
            Some(SILENCE_TICK)
        } else if output.wanted(Instant::now()) {
            // Wanted but it couldn't open: tried again in a while.
            Some(SILENCE_RETRY)
        } else {
            None
        };
        let cmd = match wait {
            None => match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            },
            Some(tick) => match rx.recv_timeout(tick) {
                Ok(c) => Some(c),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            },
        };
        match cmd {
            Some(Cmd::Play {
                slot,
                id,
                source,
                volume: v,
                fade_in,
            }) => {
                glide_to(&mut volume, v);
                // The output woken first; the sound waits for it if it was quiet. (A sound
                // that can't be opened has woken it for nothing; opening one first would
                // start it before the output is awake.)
                let now = Instant::now();
                output.sounding(now);
                awake.keep(&mut output, now);
                let lead = output.lead(now);
                // Opened first: one that can't be leaves what plays alone.
                match open(&source, lead.is_zero()) {
                    Ok(Opened {
                        player,
                        source: media,
                        started,
                    }) => {
                        for old in &mut voices {
                            old.leaving = true;
                            old.fade_to(0.0, FADE_MS);
                        }
                        // A cue at full level at once, clear from its first moment;
                        // anything else fades in (from when it starts). The old one
                        // fades out under it.
                        let (from, ms) = if fade_in { (0.0, FADE_MS) } else { (1.0, 1) };
                        voices.push(Voice {
                            slot,
                            id,
                            player,
                            source: media,
                            started: now + lead,
                            // Not started yet: when the output is awake (or at once).
                            start_at: (!started).then_some(now + lead),
                            ended_at: None,
                            limit: if source.contains("://") {
                                STREAM_START_LIMIT
                            } else {
                                START_LIMIT
                            },
                            began: false,
                            fade: (from, 1.0, now + lead, ms),
                            leaving: false,
                            paused: false,
                        });
                    }
                    Err(error) => {
                        let _ = told.send(SoundEvent::Failed {
                            slot,
                            id,
                            why: Failure::Open(error),
                        });
                        wake();
                    }
                }
            }
            Some(Cmd::Volume(v)) => glide_to(&mut volume, v),
            Some(Cmd::Pause) => {
                for v in voices.iter_mut().filter(|v| !v.leaving && !v.paused) {
                    // One still waiting for the output just doesn't start yet.
                    // SAFETY: plain COM call on a player owned by this thread.
                    v.paused = v.start_at.is_some() || unsafe { v.player.Pause() }.is_ok();
                }
                wake();
            }
            Some(Cmd::Resume) => {
                // A long pause lets the silent stream close and the output go quiet: woken
                // first, and the sound waits for it as a new one does.
                let now = Instant::now();
                let lead = if voices.iter().any(|v| v.paused && !v.leaving) {
                    output.sounding(now);
                    awake.keep(&mut output, now);
                    output.lead(now)
                } else {
                    Duration::ZERO
                };
                // Only the sound playing: one replaced while paused stays silent as it goes.
                for v in voices.iter_mut().filter(|v| v.paused && !v.leaving) {
                    if v.start_at.is_none() {
                        if lead.is_zero() {
                            // SAFETY: plain COM call on a player owned by this thread.
                            let _ = unsafe { v.player.Play() };
                        } else {
                            // Played on by `step` once the output is awake.
                            v.start_at = Some(now + lead);
                        }
                    }
                    v.paused = false;
                    // Windows takes a moment to play on, and until then says it's paused:
                    // not its end, so it counts as one that has yet to start.
                    v.began = false;
                    v.started = now + lead;
                }
                wake();
            }
            Some(Cmd::Stop) => {
                for v in &mut voices {
                    v.leaving = true;
                    v.fade_to(0.0, FADE_MS);
                }
            }
            Some(Cmd::Expect(likely)) => output.set_expecting(likely),
            None => {}
        }
        pump();
        // Levels, and the end of each sound.
        // The buttons' volume this tick, on its glide.
        let board = seraphim_core::music::level::glide(
            volume.0,
            volume.1,
            volume.2.elapsed().as_secs_f32(),
        );
        let now = Instant::now();
        voices.retain_mut(|v| v.step(board, now, told, wake));
        let current = voices.iter().rev().find(|v| !v.leaving);
        // The output stays awake while a sound plays (not paused: an open stream keeps
        // Windows from sleeping), and a while after.
        if current.is_some_and(|v| !v.paused) {
            output.sounding(now);
        }
        awake.keep(&mut output, now);
        let now = current.map_or(NONE, |v| v.slot);
        *seraphim_core::locks::lock(progress) = current.map(|v| Progress {
            slot: v.slot,
            id: v.id,
            position: position(&v.player).unwrap_or_default(),
            length: length(&v.player),
            paused: v.paused,
        });
        if playing.swap(now, Ordering::Relaxed) != now {
            wake();
        }
    }
    drop(voices);
    drop(awake);
    // SAFETY: matches the startup above.
    unsafe {
        let _ = MFShutdown();
        CoUninitialize();
    }
}

/// A sound opened: its player, the media source it was handed (opened by its contents),
/// and whether it was started.
struct Opened {
    player: IMFPMediaPlayer,
    source: Option<IMFMediaSource>,
    started: bool,
}

/// A player for `source` (a file's path or a stream's address), starting at once when
/// `start` (silent until its level is set), else when told to; why not when it can't be
/// opened. One opened by its contents is never started here: its item is set
/// asynchronously, so it's started on a later step.
fn open(source: &str, start: bool) -> Result<Opened, String> {
    let url = HSTRING::from(source);
    let mut player: Option<IMFPMediaPlayer> = None;
    // SAFETY: plain call; the out-pointer is valid for it.
    let made = unsafe {
        MFPCreateMediaPlayer(
            &url,
            start,
            Default::default(),
            None::<&windows::Win32::Media::MediaFoundation::IMFPMediaPlayerCallback>,
            None,
            Some(&mut player),
        )
    };
    let made = match (made, player) {
        (Ok(()), Some(p)) => Ok(Opened {
            player: p,
            source: None,
            started: start,
        }),
        // A file whose contents aren't what its name says (an `.m4a` that holds WebM):
        // opened again by its contents.
        (Err(e), _) if e.code() == MF_E_UNSUPPORTED_BYTESTREAM_TYPE && !source.contains("://") => {
            open_by_contents(&url).map_err(|again| {
                tracing::warn!(error = %e, again = %again, kind = %extension(source), "soundboard: can't play a sound");
                again
            })
        }
        (Err(e), _) => {
            tracing::warn!(error = %e, kind = %extension(source), "soundboard: can't play a sound");
            Err(e)
        }
        // Created without an error, yet no player: as good as not opened.
        (Ok(()), None) => Err(windows::core::Error::empty()),
    };
    match made {
        Ok(o) => {
            // SAFETY: plain COM call; quiet until the first level is set.
            let _ = unsafe { o.player.SetVolume(0.0) };
            Ok(o)
        }
        Err(e) => Err(e.message()),
    }
}

/// A file's extension, for the log (never its name or folder): what kind it said it was.
fn extension(source: &str) -> String {
    std::path::Path::new(source)
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// A player for the file at `url`, opened by what it holds rather than its extension;
/// not started.
fn open_by_contents(url: &HSTRING) -> windows::core::Result<Opened> {
    use windows::core::Interface as _;
    // The source first: one that can't be made leaves no player behind.
    // SAFETY: plain Media Foundation calls; the out-pointers are valid for them.
    let source: IMFMediaSource = unsafe {
        let resolver = MFCreateSourceResolver()?;
        let mut kind = MF_OBJECT_INVALID;
        let mut made: Option<windows::core::IUnknown> = None;
        resolver.CreateObjectFromURL(
            url,
            (MF_RESOLUTION_MEDIASOURCE
                | MF_RESOLUTION_READ
                | MF_RESOLUTION_CONTENT_DOES_NOT_HAVE_TO_MATCH_EXTENSION_OR_MIME_TYPE)
                .0
                .cast_unsigned(),
            None,
            &mut kind,
            &mut made,
        )?;
        made.ok_or_else(windows::core::Error::empty)?.cast()?
    };
    let mut player: Option<IMFPMediaPlayer> = None;
    // SAFETY: plain Media Foundation calls; the out-pointers are valid for them, and the
    // source lives as long as the voice that keeps it.
    let set = unsafe {
        MFPCreateMediaPlayer(
            windows::core::PCWSTR::null(),
            false,
            Default::default(),
            None::<&windows::Win32::Media::MediaFoundation::IMFPMediaPlayerCallback>,
            None,
            Some(&mut player),
        )
        .and_then(|()| player.clone().ok_or_else(windows::core::Error::empty))
        .and_then(|p| {
            let mut item = None;
            p.CreateMediaItemFromObject(&source, true, 0, Some(&mut item))?;
            p.SetMediaItem(&item.ok_or_else(windows::core::Error::empty)?)?;
            Ok(p)
        })
    };
    match set {
        Ok(player) => Ok(Opened {
            player,
            source: Some(source),
            started: false,
        }),
        Err(e) => {
            // SAFETY: plain COM calls on objects this function made.
            unsafe {
                if let Some(p) = &player {
                    let _ = p.Shutdown();
                }
                let _ = source.Shutdown();
            }
            Err(e)
        }
    }
}

/// A time Media Foundation gives (in 100 ns units), when it gives one.
fn time(value: windows::core::Result<PROPVARIANT>) -> Option<Duration> {
    let value = value.ok()?;
    // SAFETY: reads a PROPVARIANT this function owns.
    let units = unsafe { PropVariantToUInt64(&value) }.ok()?;
    Some(Duration::from_millis(units / UNITS_PER_MS))
}

/// How far `player` has got.
fn position(player: &IMFPMediaPlayer) -> Option<Duration> {
    // SAFETY: plain COM call on a player owned by this thread.
    time(unsafe { player.GetPosition(&MFP_POSITIONTYPE_100NS) })
}

/// How long what `player` plays is; none for a live stream (no length, or zero).
fn length(player: &IMFPMediaPlayer) -> Option<Duration> {
    // SAFETY: plain COM call on a player owned by this thread.
    time(unsafe { player.GetDuration(&MFP_POSITIONTYPE_100NS) }).filter(|d| !d.is_zero())
}

/// How long the sound file at `path` is, read from its header without playing it; none
/// when it can't be read. Blocks while the file opens: call it off the UI thread, on a
/// thread with COM and Media Foundation started ([`lengths`] does that).
fn file_length(path: &str) -> Option<Duration> {
    let url = HSTRING::from(path);
    // SAFETY: plain Media Foundation calls; the reader lives for this function.
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&url, None).ok()?;
        // The constant is a negative stream index, passed bit for bit as Windows wants.
        let source = MF_SOURCE_READER_MEDIASOURCE.0.cast_unsigned();
        time(reader.GetPresentationAttribute(source, &MF_PD_DURATION)).filter(|d| !d.is_zero())
    }
}

/// How long each of these sound files is (none for one that can't be read), read on a
/// thread of its own; `done` gets them all, in order, when it's through.
///
/// # Errors
///
/// When the thread can't be started.
pub fn lengths(
    paths: Vec<String>,
    done: impl FnOnce(Vec<Option<Duration>>) + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("sound-lengths".into())
        .spawn(move || {
            // SAFETY: COM and Media Foundation for this thread, shut down at its end.
            let ok = unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok()
                    && MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok()
            };
            let found = paths
                .iter()
                .map(|p| if ok { file_length(p) } else { None })
                .collect();
            if ok {
                // SAFETY: matches the startup above.
                unsafe {
                    let _ = MFShutdown();
                    CoUninitialize();
                }
            }
            done(found);
        })?;
    Ok(())
}

/// Handles this thread's window messages (MFPlay's own, for opening and playing).
fn pump() {
    let mut msg = MSG::default();
    // SAFETY: standard message handling on this thread.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use windows::Win32::Media::Audio::{AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoTaskMemFree};

    use super::*;

    /// How much shorter than its file a sound may sound in the recording, seconds: its
    /// last fade dips under `HEARD` a little early, and the recording's own blocks.
    const SHORTER_BY: f64 = 0.15;

    /// Records what the default output plays (loopback) until `stop`: its samples,
    /// channels and rate.
    fn record(stop: &AtomicBool) -> windows::core::Result<(Vec<f32>, usize, u32)> {
        // SAFETY: COM for this thread, released after.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        let out = record_on(stop);
        // SAFETY: matches the call above.
        unsafe { CoUninitialize() };
        out
    }

    fn record_on(stop: &AtomicBool) -> windows::core::Result<(Vec<f32>, usize, u32)> {
        let mut samples = Vec::new();
        // SAFETY: plain COM calls; each buffer is read only within the frames it gave,
        // and the mix format is freed once.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let mix = client.GetMixFormat()?;
            let (channels, rate, bits) = (
                usize::from((*mix).nChannels),
                (*mix).nSamplesPerSec,
                (*mix).wBitsPerSample,
            );
            let made = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                2_000_000,
                0,
                mix,
                None,
            );
            CoTaskMemFree(Some(mix.cast()));
            made?;
            assert_eq!(bits, 32, "Windows mixes in 32-bit float");
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
                while capture.GetNextPacketSize()? > 0 {
                    let mut data = std::ptr::null_mut();
                    let (mut frames, mut flags) = (0u32, 0u32);
                    capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let n = frames as usize * channels;
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0.cast_unsigned() != 0 || data.is_null() {
                        samples.resize(samples.len() + n, 0.0);
                    } else {
                        samples
                            .extend_from_slice(std::slice::from_raw_parts(data.cast::<f32>(), n));
                    }
                    capture.ReleaseBuffer(frames)?;
                }
            }
            client.Stop()?;
            Ok((samples, channels, rate))
        }
    }

    #[test]
    #[ignore = "needs a sound output, and plays the shipped sounds aloud"]
    fn the_shipped_sounds_play_whole() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .expect("assets/sounds is in the repository")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "wav"))
            .collect();
        files.sort();
        assert!(!files.is_empty());
        let sounds = Sounds::start(|| {}).expect("the soundboard's thread starts");
        for (slot, file) in files.iter().enumerate() {
            let path = file.to_string_lossy().into_owned();
            let stop = Arc::new(AtomicBool::new(false));
            let recording = {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || record(&stop))
            };
            // The recorder is listening before the sound starts.
            std::thread::sleep(Duration::from_millis(300));
            let id = sounds.play(slot, path.clone(), 1.0, false);
            let until = Instant::now() + Duration::from_secs(15);
            let mut ended = false;
            while !ended && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
                for e in sounds.events() {
                    match e {
                        SoundEvent::Ended { id: i, .. } if i == id => ended = true,
                        SoundEvent::Failed { id: i, why, .. } if i == id => {
                            panic!("{path}: {why}")
                        }
                        _ => {}
                    }
                }
            }
            assert!(ended, "{path}: never ended");
            // Its tail plays out, then a little more.
            std::thread::sleep(TAIL + Duration::from_millis(300));
            stop.store(true, Ordering::SeqCst);
            let (samples, channels, rate) = recording
                .join()
                .expect("the recorder doesn't panic")
                .expect("the output can be recorded");
            let (start, end) = seraphim_core::sounds::audible_span(&samples, channels, rate)
                .unwrap_or_else(|| panic!("{path}: nothing heard (is the output muted?)"));
            let heard = end - start;
            let length = file_length(&path)
                .expect("its length is read")
                .as_secs_f64();
            assert!(
                heard >= length - SHORTER_BY,
                "{path}: heard for {heard:.3} s of {length:.3} s"
            );
        }
    }
}
