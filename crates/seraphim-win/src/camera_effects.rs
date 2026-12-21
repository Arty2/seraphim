//! Windows Studio Effects on a camera: which it offers, and turning them on and off.
//!
//! The effects belong to the camera's driver, not to one app's picture. So [`Keeper`]
//! opens the camera beside whatever plays it (mpv, Windows' player, the Show panel's
//! preview), sets them there, and puts back what it found when it's dropped.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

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

/// Keeps a camera's effects as chosen while it's in use.
///
/// Dropping it puts the camera's settings back as they were found.
#[derive(Debug)]
pub struct Keeper {
    /// The camera's name.
    pub camera: String,
    chosen: CameraEffects,
    tx: Sender<CameraEffects>,
}

impl Keeper {
    /// Starts on a thread of its own. `None` when the thread can't start.
    pub fn start(camera: String, chosen: CameraEffects) -> Option<Self> {
        let (tx, rx) = channel();
        let name = camera.clone();
        std::thread::Builder::new()
            .name("camera-effects".into())
            .spawn(move || keep(&name, chosen, &rx))
            .inspect_err(|e| tracing::warn!(error = %e, "camera effects thread"))
            .ok()?;
        Some(Self { camera, chosen, tx })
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
    let _com = crate::media::Com::start();
    let _mf = crate::media::Mf::start();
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
    // Each control the camera has, and how it was found.
    let controls: Vec<(i32, IMFExtendedCameraControl, u64)> = CONTROLS
        .into_iter()
        .filter_map(|p| {
            let c = control(&source, p)?;
            // SAFETY: plain COM call on this thread's control.
            let found = unsafe { c.GetFlags() };
            Some((p, c, found))
        })
        .collect();
    loop {
        for (property, c, found) in &controls {
            // An effect not chosen here stays as Windows has it.
            let want = chosen
                .iter()
                .map(flags)
                .find(|(p, _)| p == property)
                .map_or(*found, |(_, f)| f);
            set(c, want);
        }
        match rx.recv() {
            Ok(now) => chosen = now,
            Err(_dropped) => break,
        }
    }
    for (_, c, found) in &controls {
        set(c, *found);
    }
    drop(controls);
    // SAFETY: plain COM call on this thread's source, not used after.
    let _ = unsafe { source.Shutdown() };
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
