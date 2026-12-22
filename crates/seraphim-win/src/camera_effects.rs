//! Windows Studio Effects on a camera: which it offers, and turning them on and off.
//!
//! The effects belong to the camera's driver, not to one app's picture. So [`Keeper`]
//! opens the camera beside whatever plays it (mpv, Windows' player, the Show panel's
//! preview), sets them there, and puts back what it found when it's dropped.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use seraphim_core::camera_effects::{CameraEffect, CameraEffects};
use windows::Win32::Media::KernelStreaming::{
    KSCAMERA_EXTENDEDPROP_BACKGROUNDSEGMENTATION_BLUR as BLUR,
    KSCAMERA_EXTENDEDPROP_BACKGROUNDSEGMENTATION_SHALLOWFOCUS as SHALLOW,
    KSCAMERA_EXTENDEDPROP_DIGITALWINDOW_AUTOFACEFRAMING as FRAMING,
    KSCAMERA_EXTENDEDPROP_EYEGAZECORRECTION_ON as EYES,
    KSPROPERTY_CAMERACONTROL_EXTENDED_BACKGROUNDSEGMENTATION as BACKGROUND,
    KSPROPERTY_CAMERACONTROL_EXTENDED_DIGITALWINDOW as WINDOW,
    KSPROPERTY_CAMERACONTROL_EXTENDED_EYEGAZECORRECTION as GAZE,
};
use windows::Win32::Media::MediaFoundation::{
    IMFExtendedCameraControl, IMFExtendedCameraController, IMFGetService, IMFMediaSource,
};
use windows::core::{GUID, Interface};

/// The whole camera rather than one of its streams (`MF_CAPTURE_ENGINE_MEDIASOURCE`).
const WHOLE_CAMERA: u32 = 0xffff_ffff;
/// A camera that couldn't be opened (its player is starting, say) is tried again after this.
const RETRY: Duration = Duration::from_secs(2);
/// How often a camera kept open is looked for: one unplugged has to be opened again once
/// it's back.
const CHECK: Duration = Duration::from_secs(5);

/// The driver's three controls, by property id.
const CONTROLS: [i32; 3] = [BACKGROUND.0, GAZE.0, WINDOW.0];

/// The camera's control for `property`; `None` when it doesn't have it.
fn control(source: &IMFMediaSource, property: i32) -> Option<IMFExtendedCameraControl> {
    // SAFETY: plain COM calls on a source this thread opened.
    unsafe {
        let services: IMFGetService = source.cast().ok()?;
        let all: IMFExtendedCameraController = services.GetService(&GUID::zeroed()).ok()?;
        all.GetExtendedCameraControl(WHOLE_CAMERA, property.cast_unsigned())
            .ok()
    }
}

/// The flags that turn `e` on, in its control ([`CONTROLS`]).
const fn flags(e: CameraEffect) -> (i32, u64) {
    match e {
        CameraEffect::BackgroundBlur => (BACKGROUND.0, BLUR),
        CameraEffect::PortraitBlur => (BACKGROUND.0, BLUR | SHALLOW),
        CameraEffect::EyeContact => (GAZE.0, EYES),
        CameraEffect::AutoFraming => (WINDOW.0, FRAMING),
    }
}

/// The effects an opened camera offers.
pub(crate) fn offered(source: &IMFMediaSource) -> CameraEffects {
    let capabilities = CONTROLS.map(|p| {
        // SAFETY: plain COM call on this thread's control.
        let caps = control(source, p).map_or(0, |c| unsafe { c.GetCapabilities() });
        (p, caps)
    });
    CameraEffect::ALL
        .into_iter()
        .filter(|&e| {
            let (property, want) = flags(e);
            capabilities
                .iter()
                .any(|&(p, caps)| p == property && caps & want == want)
        })
        .fold(CameraEffects::default(), CameraEffects::with)
}

/// The cameras a [`Keeper`] has, by name, and word that one is let go.
static KEPT: (Mutex<Vec<String>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

/// One [`Keeper`] at a time has a camera: the next waits until the one before has put
/// back what it found, or it would take that one's effects for the camera's own.
struct Turn<'a>(&'a str);

impl<'a> Turn<'a> {
    fn wait(camera: &'a str) -> Self {
        let kept = KEPT.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = KEPT
            .1
            .wait_while(kept, |k| k.iter().any(|c| c == camera))
            .unwrap_or_else(PoisonError::into_inner);
        kept.push(camera.to_owned());
        Self(camera)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut kept = KEPT.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|c| c != self.0);
        KEPT.1.notify_all();
    }
}

/// Keeps a camera's effects as chosen while it's in use.
///
/// Dropping it puts the camera's settings back as they were found.
#[derive(Debug)]
pub struct Keeper {
    /// The camera's name.
    pub camera: String,
    chosen: CameraEffects,
    tx: Sender<CameraEffects>,
    /// Disconnected once the thread has put the camera's settings back.
    ended: Receiver<()>,
}

impl Keeper {
    /// Starts on a thread of its own. `None` when the thread can't start.
    pub fn start(camera: String, chosen: CameraEffects) -> Option<Self> {
        let (tx, rx) = channel();
        let (on_end, ended) = channel::<()>();
        let name = camera.clone();
        std::thread::Builder::new()
            .name("camera-effects".into())
            .spawn(move || {
                let _on_end = on_end;
                keep(&name, chosen, &rx);
            })
            .inspect_err(|e| tracing::warn!(error = %e, "camera effects thread"))
            .ok()?;
        Some(Self {
            camera,
            chosen,
            tx,
            ended,
        })
    }

    /// Puts the cameras' settings back and waits for them, at most `wait` in all (before
    /// the app exits, which would end the threads first).
    pub fn finish(keepers: Vec<Self>, wait: Duration) {
        let until = Instant::now() + wait;
        // Every one told to end first, so they do it at the same time.
        let ending: Vec<Receiver<()>> = keepers.into_iter().map(|k| k.ended).collect();
        for ended in ending {
            let left = until.saturating_duration_since(Instant::now());
            if ended.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
                tracing::warn!("camera effects not put back in time");
            }
        }
    }

    /// Changes the effects, if these are others.
    pub fn set(&mut self, chosen: CameraEffects) {
        if self.chosen != chosen {
            self.chosen = chosen;
            // An ended thread has nothing left to set.
            let _ = self.tx.send(chosen);
        }
    }
}

/// The [`Keeper`]'s thread, until it's dropped.
fn keep(name: &str, mut chosen: CameraEffects, rx: &Receiver<CameraEffects>) {
    let _turn = Turn::wait(name);
    // What came while waiting for the turn.
    loop {
        match rx.try_recv() {
            Ok(now) => chosen = now,
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => return,
        }
    }
    let _com = crate::media::Com::start();
    let _mf = crate::media::Mf::start();
    // How each control was found the first time, put back at the end.
    let mut found: Vec<(i32, u64)> = Vec::with_capacity(CONTROLS.len());
    // Once more each time the camera is unplugged and comes back.
    loop {
        let source = loop {
            if let Some(s) = crate::media::camera_source(name) {
                break s;
            }
            match rx.recv_timeout(RETRY) {
                Ok(now) => chosen = now,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        // The controls the camera has.
        let controls: Vec<(i32, IMFExtendedCameraControl)> = CONTROLS
            .into_iter()
            .filter_map(|p| Some((p, control(&source, p)?)))
            .collect();
        for (p, c) in &controls {
            if !found.iter().any(|(f, _)| f == p) {
                // SAFETY: plain COM call on this thread's control.
                found.push((*p, unsafe { c.GetFlags() }));
            }
        }
        let set_all = |chosen: CameraEffects| {
            for (property, c) in &controls {
                // An effect not chosen here stays as Windows has it.
                let want = chosen
                    .iter()
                    .map(flags)
                    .chain(found.iter().copied())
                    .find(|(p, _)| p == property);
                if let Some((_, want)) = want {
                    set(c, want);
                }
            }
        };
        set_all(chosen);
        let unplugged = loop {
            match rx.recv_timeout(CHECK) {
                Ok(now) => {
                    chosen = now;
                    set_all(chosen);
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !crate::media::camera_names().iter().any(|n| n == name) {
                        break true;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break false,
            }
        };
        if !unplugged {
            // Nothing chosen: each as it was found.
            set_all(CameraEffects::default());
        }
        drop(controls);
        // SAFETY: plain COM call on this thread's source, not used after.
        let _ = unsafe { source.Shutdown() };
        if !unplugged {
            return;
        }
    }
}

/// Sets a control's flags, if they're others.
fn set(c: &IMFExtendedCameraControl, flags: u64) {
    // SAFETY: plain COM calls on this thread's control.
    let done = unsafe {
        if c.GetFlags() == flags {
            return;
        }
        c.SetFlags(flags).and_then(|()| c.CommitSettings())
    };
    if let Err(e) = done {
        tracing::warn!(error = %e, "camera effect not set");
    }
}
