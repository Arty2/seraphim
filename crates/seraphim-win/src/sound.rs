//! The soundboard's player: a sound file or a stream, through Windows' Media Foundation.
//!
//! `MFPlay` decodes whatever Windows supports (WAV, MP3, WMA, AAC, FLAC; HTTP streams it
//! can open).
//!
//! One sound at a time: another starts at full level at once while the one before fades
//! out under it; a stop fades out. Every fade takes [`FADE_MS`]. A sound that ends, or
//! can't be played, is reported ([`Sounds::events`]), never stopping anything else. Its
//! own thread, which pumps messages (MFPlay works through them) and steps the fades.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Media::MediaFoundation::{
    IMFPMediaPlayer, MF_VERSION, MFP_MEDIAPLAYER_STATE_PLAYING, MFPCreateMediaPlayer,
    MFSTARTUP_FULL, MFShutdown, MFStartup,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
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

enum Cmd {
    Play {
        slot: usize,
        id: u64,
        source: String,
        volume: f32,
    },
    Volume(f32),
    Stop,
}

/// The player's thread. Dropping it stops the sound and the thread.
pub struct Sounds {
    tx: Sender<Cmd>,
    playing: Arc<AtomicUsize>,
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
        std::thread::Builder::new()
            .name("soundboard".into())
            .spawn(move || run(&rx, &shown, &told, &wake))?;
        Ok(Self {
            tx,
            playing,
            events,
            last_id: std::cell::Cell::new(0),
        })
    }

    /// Plays `source` (a file's path, or a stream's address) once for button `slot` at
    /// `volume` (0–1); one that plays already fades out while this one fades in. Its id,
    /// which its [`SoundEvent`]s carry.
    pub fn play(&self, slot: usize, source: String, volume: f32) -> u64 {
        let id = self.last_id.get() + 1;
        self.last_id.set(id);
        let _ = self.tx.send(Cmd::Play {
            slot,
            id,
            source,
            volume: volume.clamp(0.0, 1.0),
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
    started: Instant,
    /// How long it may take to start ([`START_LIMIT`], longer for a stream).
    limit: Duration,
    /// It reported playing at least once (before that, "stopped" means "not yet").
    began: bool,
    /// Its level now, and where it's going: (from, to, start, ms).
    fade: (f32, f32, Instant, u32),
    /// Fading out to be dropped.
    leaving: bool,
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
}

impl Drop for Voice {
    fn drop(&mut self) {
        // SAFETY: plain COM calls on a player owned by this thread.
        unsafe {
            let _ = self.player.Stop();
            let _ = self.player.Shutdown();
        }
    }
}

fn run(rx: &Receiver<Cmd>, playing: &AtomicUsize, told: &Sender<SoundEvent>, wake: &dyn Fn()) {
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
        let cmd = if voices.is_empty() {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        } else {
            match rx.recv_timeout(TICK) {
                Ok(c) => Some(c),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };
        match cmd {
            Some(Cmd::Play {
                slot,
                id,
                source,
                volume: v,
            }) => {
                glide_to(&mut volume, v);
                // Opened first: one that can't be leaves what plays alone.
                match open(&source) {
                    Ok(player) => {
                        for old in &mut voices {
                            old.leaving = true;
                            old.fade_to(0.0, FADE_MS);
                        }
                        // The new sound at full level at once, clear from its first
                        // moment; only the old one fades, under it.
                        let start = 1.0;
                        voices.push(Voice {
                            slot,
                            id,
                            player,
                            started: Instant::now(),
                            limit: if source.contains("://") {
                                STREAM_START_LIMIT
                            } else {
                                START_LIMIT
                            },
                            began: false,
                            fade: (start, 1.0, Instant::now(), 1),
                            leaving: false,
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
            Some(Cmd::Stop) => {
                for v in &mut voices {
                    v.leaving = true;
                    v.fade_to(0.0, FADE_MS);
                }
            }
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
        voices.retain_mut(|v| {
            let level = v.level();
            // SAFETY: plain COM calls on a player owned by this thread.
            let state = unsafe {
                let _ = v.player.SetVolume(level * board);
                v.player.GetState()
            };
            let now_playing = state
                .as_ref()
                .is_ok_and(|s| *s == MFP_MEDIAPLAYER_STATE_PLAYING);
            v.began |= now_playing;
            let ended = v.began && !now_playing;
            let never = !v.began && v.started.elapsed() > v.limit;
            let faded = v.leaving && level <= 0.001;
            if !v.leaving {
                let event = match (&state, ended, never) {
                    (Err(e), ..) => Some(SoundEvent::Failed {
                        slot: v.slot,
                        id: v.id,
                        why: Failure::Broke(e.message()),
                    }),
                    (_, true, _) => Some(SoundEvent::Ended {
                        slot: v.slot,
                        id: v.id,
                    }),
                    (_, _, true) => Some(SoundEvent::Failed {
                        slot: v.slot,
                        id: v.id,
                        why: Failure::NoStart,
                    }),
                    _ => None,
                };
                if let Some(e) = event {
                    let _ = told.send(e);
                    wake();
                    return false;
                }
            }
            !(ended || never || faded || state.is_err())
        });
        let now = voices
            .iter()
            .rev()
            .find(|v| !v.leaving)
            .map_or(NONE, |v| v.slot);
        if playing.swap(now, Ordering::Relaxed) != now {
            wake();
        }
    }
    drop(voices);
    // SAFETY: matches the startup above.
    unsafe {
        let _ = MFShutdown();
        CoUninitialize();
    }
}

/// A player for `source` (a file's path or a stream's address), starting at once
/// (silent until its level is set); why not when it can't be opened.
fn open(source: &str) -> Result<IMFPMediaPlayer, String> {
    let url = HSTRING::from(source);
    let mut player: Option<IMFPMediaPlayer> = None;
    // SAFETY: plain call; the out-pointer is valid for it.
    let made = unsafe {
        MFPCreateMediaPlayer(
            &url,
            true,
            Default::default(),
            None::<&windows::Win32::Media::MediaFoundation::IMFPMediaPlayerCallback>,
            None,
            Some(&mut player),
        )
    };
    match (made, player) {
        (Ok(()), Some(p)) => {
            // SAFETY: plain COM call; quiet until the first level is set.
            let _ = unsafe { p.SetVolume(0.0) };
            Ok(p)
        }
        (Err(e), _) => {
            tracing::warn!(error = %e, "soundboard: can't play a sound");
            Err(e.message())
        }
        // Created without an error, yet no player: as good as not opened.
        _ => Err(String::new()),
    }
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
