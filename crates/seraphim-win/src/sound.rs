//! The soundboard's player: plays a sound file once through Windows' Media Foundation
//! (`MFPlay`), which decodes whatever Windows supports (WAV, MP3, WMA, AAC, FLAC).
//!
//! One sound at a time: starting another while one plays fades the old one out and the
//! new one in. Its own thread, which pumps messages (MFPlay works through them) and steps
//! the fades.

use std::path::PathBuf;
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
/// How long a sound may take to start before it's given up (an unreadable file).
const START_LIMIT: Duration = Duration::from_secs(5);
/// No sound playing (the published slot).
const NONE: usize = usize::MAX;

enum Cmd {
    Play {
        slot: usize,
        path: PathBuf,
        volume: f32,
        fade_ms: u32,
    },
    Volume(f32),
    Stop,
}

/// The player's thread. Dropping it stops the sound and the thread.
pub struct Sounds {
    tx: Sender<Cmd>,
    playing: Arc<AtomicUsize>,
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
        let playing = Arc::new(AtomicUsize::new(NONE));
        let shown = Arc::clone(&playing);
        std::thread::Builder::new()
            .name("soundboard".into())
            .spawn(move || run(&rx, &shown, &wake))?;
        Ok(Self { tx, playing })
    }

    /// Plays `path` once for button `slot` at `volume` (0–1); one that plays already fades
    /// out over `fade_ms` while this one fades in.
    pub fn play(&self, slot: usize, path: PathBuf, volume: f32, fade_ms: u32) {
        let _ = self.tx.send(Cmd::Play {
            slot,
            path,
            volume: volume.clamp(0.0, 1.0),
            fade_ms,
        });
    }

    /// The buttons' volume (0–1), for what plays now too.
    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(Cmd::Volume(volume.clamp(0.0, 1.0)));
    }

    /// Stops what plays (fading it out quickly).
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
    player: IMFPMediaPlayer,
    started: Instant,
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

fn run(rx: &Receiver<Cmd>, playing: &AtomicUsize, wake: &dyn Fn()) {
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
    let mut volume = 1.0f32;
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
                path,
                volume: v,
                fade_ms,
            }) => {
                volume = v;
                for old in &mut voices {
                    old.leaving = true;
                    old.fade_to(0.0, fade_ms);
                }
                let fading_in = !voices.is_empty();
                if let Some(player) = open(&path) {
                    let start = if fading_in { 0.0 } else { 1.0 };
                    voices.push(Voice {
                        slot,
                        player,
                        started: Instant::now(),
                        began: false,
                        fade: (
                            start,
                            1.0,
                            Instant::now(),
                            if fading_in { fade_ms } else { 1 },
                        ),
                        leaving: false,
                    });
                }
            }
            Some(Cmd::Volume(v)) => volume = v,
            Some(Cmd::Stop) => {
                for v in &mut voices {
                    v.leaving = true;
                    v.fade_to(0.0, 150);
                }
            }
            None => {}
        }
        pump();
        // Levels, and the end of each sound.
        voices.retain_mut(|v| {
            let level = v.level();
            // SAFETY: plain COM calls on a player owned by this thread.
            let state = unsafe {
                let _ = v.player.SetVolume(level * volume);
                v.player.GetState()
            };
            let now_playing = state.is_ok_and(|s| s == MFP_MEDIAPLAYER_STATE_PLAYING);
            v.began |= now_playing;
            let ended = v.began && !now_playing;
            let never = !v.began && v.started.elapsed() > START_LIMIT;
            let faded = v.leaving && level <= 0.001;
            !(ended || never || faded)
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

/// A player for `path`, starting at once (silent until its level is set).
fn open(path: &std::path::Path) -> Option<IMFPMediaPlayer> {
    let url = HSTRING::from(path.as_os_str());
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
            Some(p)
        }
        (Err(e), _) => {
            tracing::warn!(error = %e, "soundboard: can't play a sound file");
            None
        }
        _ => None,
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
