//! Audio output control: the default playback device's volume and
//! mute, the list of outputs, switching the default output, and whether anything plays.
//!
//! Design notes: git history, `design/audio.md` at 7dfb656.
//!
//! Everything runs on one COM (MTA) worker thread, which sleeps until something happens.
//! Windows tells it about changes through two callbacks: the default output's volume and
//! mute (`IAudioEndpointVolumeCallback`), and outputs added, removed, switched or renamed
//! (`IMMNotificationClient`). The callbacks only post a message; the worker re-reads and
//! publishes a new [`AudioState`] when something changed, so media keys, the Windows
//! volume flyout and a headset plugged in show up at once.
//!
//! Whether anything is playing has no notification, so it's polled every 200 ms, and only
//! while the app says the activity equalizer could be on screen
//! ([`Audio::watch_activity`]). If Windows refuses a callback, the worker falls back to
//! polling everything at that rate.
//!
//! Setting the default output uses `IPolicyConfig`, an undocumented interface that
//! Windows' own sound settings use. It is declared here and only used for that one call.

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use seraphim_core::audio::{AudioOutput, AudioState, OutputKind};
use seraphim_core::published::{Published, Revision};
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_ContainerId, PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName,
    PKEY_DeviceInterface_FriendlyName,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl, IAudioSessionManager2,
    IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, MMDeviceEnumerator,
    PKEY_AudioEndpoint_FormFactor, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantToGUID, PropVariantToStringAlloc, PropVariantToUInt32,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::core::{HSTRING, PWSTR};

use callbacks::{DeviceEvents, VolumeEvents};

/// How often "is anything playing" is checked while it's watched, and everything is
/// re-read when Windows refused a change callback. Fast enough for the equalizer to
/// follow playback starting and stopping.
const POLL: Duration = Duration::from_millis(200);
/// Without device notifications, how often the output list is re-read (it changes rarely
/// and costs more than the volume).
const LIST_EVERY: Duration = Duration::from_secs(2);

/// Peak level below which the output counts as silent (about −60 dBFS): dither and
/// faint noise don't light the equalizer.
const SILENCE: f32 = 0.001;
/// How long the equalizer stays after sound stops: bridges the gaps between words or
/// notes, so it doesn't flicker, and no longer.
const HOLD: Duration = Duration::from_millis(400);

/// How often a volume fade takes a step: smooth to the ear, few calls.
const RAMP_STEP: Duration = Duration::from_millis(20);

/// A change the app asks for.
enum Action {
    Volume(f32),
    /// Fade the volume to the level over this many milliseconds.
    Ramp(f32, u32),
    Mute(bool),
    Default(String),
}

/// Messages to the worker: the app's commands, and Windows' change callbacks.
enum Cmd {
    Set(Action),
    /// Check whether anything plays (while the equalizer could be seen).
    WatchActivity(bool),
    /// The default output's volume or mute changed.
    VolumeChanged,
    /// An output was added, removed, switched on or off, renamed, or made the default.
    DevicesChanged,
    Stop,
}

/// Handle to the audio thread. Dropping it stops the thread.
pub struct Audio {
    tx: Option<Sender<Cmd>>,
    state: Arc<Published<Option<AudioState>>>,
    thread: Option<JoinHandle<()>>,
}

impl Audio {
    /// Starts the audio thread. `on_change` runs (on that thread) whenever the published
    /// state changes; use it to wake the UI.
    pub fn start(on_change: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let state: Arc<Published<Option<AudioState>>> = Arc::default();
        let shared = std::sync::Arc::clone(&state);
        let events = tx.clone();
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || worker(&rx, &events, &shared, &on_change))?;
        Ok(Self {
            tx: Some(tx),
            state,
            thread: Some(thread),
        })
    }

    /// The latest state if it changed since `seen` (which it updates). The inner `None`
    /// means audio isn't available.
    pub fn newer(&self, seen: &mut Revision) -> Option<Option<AudioState>> {
        self.state.newer(seen)
    }

    /// Sets the master volume (0.0–1.0) of the default output.
    pub fn set_volume(&self, v: f32) {
        self.send(Cmd::Set(Action::Volume(v.clamp(0.0, 1.0))));
    }

    /// Fades the master volume of the default output to `v` over `over_ms`, a step every
    /// 20 ms. Any later volume change stops the fade where it is.
    pub fn ramp_volume(&self, v: f32, over_ms: u32) {
        self.send(Cmd::Set(Action::Ramp(v.clamp(0.0, 1.0), over_ms)));
    }

    pub fn set_mute(&self, muted: bool) {
        self.send(Cmd::Set(Action::Mute(muted)));
    }

    /// Makes `id` the default output for every role.
    pub fn set_default(&self, id: &str) {
        self.send(Cmd::Set(Action::Default(id.to_owned())));
    }

    /// Whether to keep [`AudioState::playing`] current (polled; off: it stays false).
    /// Switch it on only while something shows it.
    pub fn watch_activity(&self, on: bool) {
        self.send(Cmd::WatchActivity(on));
    }

    fn send(&self, cmd: Cmd) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(cmd);
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        // Windows' callbacks hold senders too, so closing the channel isn't enough.
        self.send(Cmd::Stop);
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The default output's controls, re-bound when the default changes.
struct Bound {
    id: String,
    volume: IAudioEndpointVolume,
    sessions: Option<IAudioSessionManager2>,
    /// The output's peak level: sound now, unlike a session's state, which Windows keeps
    /// active for seconds after sound stops.
    meter: Option<IAudioMeterInformation>,
    /// Registered with `volume`; unregistered on drop.
    notify: Option<IAudioEndpointVolumeCallback>,
}

impl Drop for Bound {
    fn drop(&mut self) {
        if let Some(n) = &self.notify {
            // SAFETY: unregisters the callback registered on this interface in `bind`.
            let _ = unsafe { self.volume.UnregisterControlChangeNotify(n) };
        }
    }
}

/// Windows' change callbacks, as COM objects made by `#[implement]`.
mod callbacks {
    #![allow(
        clippy::as_pointer_underscore,
        reason = "in the code #[implement] generates"
    )]

    use std::sync::mpsc::Sender;

    use windows::Win32::Devices::FunctionDiscovery::{
        PKEY_Device_ContainerId, PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName,
        PKEY_DeviceInterface_FriendlyName,
    };
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::Endpoints::{
        IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
    };
    use windows::Win32::Media::Audio::{
        AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMNotificationClient,
        IMMNotificationClient_Impl, PKEY_AudioEndpoint_FormFactor, eMultimedia, eRender,
    };
    use windows::core::{PCWSTR, implement};

    use super::Cmd;

    /// Windows' callback for the default output's volume and mute. Runs on a Windows thread.
    #[implement(IAudioEndpointVolumeCallback)]
    pub(super) struct VolumeEvents(pub(super) Sender<Cmd>);

    impl IAudioEndpointVolumeCallback_Impl for VolumeEvents_Impl {
        fn OnNotify(
            &self,
            _data: *mut AUDIO_VOLUME_NOTIFICATION_DATA,
        ) -> windows::core::Result<()> {
            let _ = self.0.send(Cmd::VolumeChanged);
            Ok(())
        }
    }

    /// Windows' callback for outputs coming, going, switching and being renamed. Runs on a
    /// Windows thread, which mustn't call back into the enumerator, so it only posts.
    #[implement(IMMNotificationClient)]
    pub(super) struct DeviceEvents(pub(super) Sender<Cmd>);

    impl DeviceEvents_Impl {
        fn changed(&self) -> windows::core::Result<()> {
            let _ = self.0.send(Cmd::DevicesChanged);
            Ok(())
        }

        /// Reports a change, unless it's about a capture device (a microphone), which
        /// Seraphim doesn't show. Windows' endpoint ids start `{0.0.1.` for capture and
        /// `{0.0.0.` for playback; anything else counts.
        fn changed_unless_capture(&self, id: &PCWSTR) -> windows::core::Result<()> {
            // SAFETY: Windows passes a valid NUL-terminated id for the call's duration.
            let capture = !id.is_null()
                && unsafe { id.to_string() }.is_ok_and(|s| s.starts_with(CAPTURE_PREFIX));
            if capture { Ok(()) } else { self.changed() }
        }
    }

    /// How Windows' capture (recording) endpoint ids start.
    const CAPTURE_PREFIX: &str = "{0.0.1.";

    impl IMMNotificationClient_Impl for DeviceEvents_Impl {
        fn OnDeviceStateChanged(
            &self,
            pwstrdeviceid: &PCWSTR,
            _state: DEVICE_STATE,
        ) -> windows::core::Result<()> {
            self.changed_unless_capture(pwstrdeviceid)
        }

        fn OnDeviceAdded(&self, pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
            self.changed_unless_capture(pwstrdeviceid)
        }

        fn OnDeviceRemoved(&self, pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
            self.changed_unless_capture(pwstrdeviceid)
        }

        fn OnDefaultDeviceChanged(
            &self,
            flow: EDataFlow,
            role: ERole,
            _id: &PCWSTR,
        ) -> windows::core::Result<()> {
            // One call per role; the worker follows the multimedia default.
            if flow == eRender && role == eMultimedia {
                self.changed()
            } else {
                Ok(())
            }
        }

        fn OnPropertyValueChanged(
            &self,
            pwstrdeviceid: &PCWSTR,
            key: &PROPERTYKEY,
        ) -> windows::core::Result<()> {
            // Windows reports many properties, some often; only those `describe` reads count.
            if DESCRIBED.contains(key) {
                self.changed_unless_capture(pwstrdeviceid)
            } else {
                Ok(())
            }
        }
    }

    /// The endpoint properties `super::describe` reads.
    const DESCRIBED: [PROPERTYKEY; 5] = [
        PKEY_Device_FriendlyName,
        PKEY_Device_DeviceDesc,
        PKEY_DeviceInterface_FriendlyName,
        PKEY_AudioEndpoint_FormFactor,
        PKEY_Device_ContainerId,
    ];
}

fn worker(
    rx: &Receiver<Cmd>,
    events: &Sender<Cmd>,
    shared: &Published<Option<AudioState>>,
    on_change: &dyn Fn(),
) {
    // SAFETY: initialises COM for this thread only.
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        tracing::error!("audio: CoInitializeEx failed: {e}");
        return;
    }
    // SAFETY: standard COM creation.
    let enumerator: IMMDeviceEnumerator =
        match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(e) => e,
            Err(e) => {
                tracing::error!("audio: no device enumerator: {e}");
                return;
            }
        };
    let devices: IMMNotificationClient = DeviceEvents(events.clone()).into();
    // SAFETY: plain COM call; unregistered before this function returns.
    let devices = match unsafe { enumerator.RegisterEndpointNotificationCallback(&devices) } {
        Ok(()) => Some(devices),
        Err(e) => {
            tracing::warn!(error = %e, "audio: no device notifications; polling");
            None
        }
    };
    let mut bound: Option<Bound> = None;
    let mut outputs = Vec::new();
    let mut default_id = None;
    let mut published: Option<AudioState> = None;
    let mut watch_activity = false;
    // Everything is read on the first pass.
    let mut devices_changed = true;
    let mut listed: Option<Instant> = None;
    // When sound was last heard, for the equalizer's short hold.
    let mut last_sound: Option<Instant> = None;
    // A fade under way: the levels still to set, in order, and when the next one is due
    // (paced by the clock: each step's own volume notification wakes the loop early).
    let mut fading: std::collections::VecDeque<f32> = std::collections::VecDeque::new();
    let mut next_step = Instant::now();

    loop {
        // Polled only when there's something Windows won't report. Windows reports every
        // change only with both callbacks in place: device events, and volume events on a
        // bound default (no default at all is fine; one that couldn't be bound is retried
        // by polling).
        let notified = devices.is_some()
            && bound
                .as_ref()
                .map_or(default_id.is_none(), |b| b.notify.is_some());
        let first = if devices_changed {
            // Due a re-read (always on the first pass): don't wait.
            rx.try_recv().ok()
        } else if !fading.is_empty() {
            match rx.recv_timeout(next_step.saturating_duration_since(Instant::now())) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else if watch_activity || !notified {
            match rx.recv_timeout(POLL) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => break,
            }
        };
        // Commands and callbacks often come in bursts (dragging the slider, a device
        // plugged in); take them all at once.
        let mut stop = false;
        for cmd in first
            .into_iter()
            .chain(std::iter::from_fn(|| rx.try_recv().ok()))
        {
            match cmd {
                Cmd::Stop => stop = true,
                Cmd::WatchActivity(on) => watch_activity = on,
                Cmd::VolumeChanged => {}
                Cmd::DevicesChanged => devices_changed = true,
                Cmd::Set(Action::Ramp(to, over_ms)) => {
                    let from = bound
                        .as_ref()
                        // SAFETY: plain COM call on an interface owned by this thread.
                        .and_then(|b| unsafe { b.volume.GetMasterVolumeLevelScalar() }.ok())
                        .unwrap_or(to);
                    let steps = (RAMP_STEP.as_millis() as u32).max(1);
                    fading = seraphim_core::audio::ramp(from, to, over_ms, steps).into();
                    next_step = Instant::now();
                }
                Cmd::Set(action) => {
                    // Setting the volume directly stops a fade.
                    if matches!(action, Action::Volume(_)) {
                        fading.clear();
                    }
                    apply(action, bound.as_ref());
                }
            }
        }
        if !fading.is_empty() && Instant::now() >= next_step {
            if let Some(v) = fading.pop_front() {
                apply(Action::Volume(v), bound.as_ref());
            }
            next_step += RAMP_STEP;
        }
        if stop {
            break;
        }
        let list_due = devices.is_none() && listed.is_none_or(|t| t.elapsed() >= LIST_EVERY);
        if devices_changed || list_due {
            outputs = list_outputs(&enumerator);
            listed = Some(Instant::now());
        }
        if devices_changed || !notified {
            default_id = self::default_id(&enumerator);
            // After a device event, bind afresh even to the same id: an output that went
            // away and came back (a headset reconnecting) has new interfaces, and the old
            // ones' callbacks no longer fire.
            if default_id.as_deref() != bound.as_ref().map(|b| b.id.as_str()) {
                // A fade is the last output's, not the new one's.
                fading.clear();
            }
            if devices_changed || default_id.as_deref() != bound.as_ref().map(|b| b.id.as_str()) {
                drop(bound.take());
                bound = default_id
                    .as_deref()
                    .and_then(|id| bind(&enumerator, id, events));
                if !devices_changed {
                    // A new default often means a device was just plugged in.
                    outputs = list_outputs(&enumerator);
                    listed = Some(Instant::now());
                }
            }
            devices_changed = false;
        }

        let mut state = AudioState {
            outputs: outputs.clone(),
            default_id: default_id.clone(),
            ..Default::default()
        };
        if let Some(b) = &bound {
            // SAFETY: plain COM calls on interfaces owned by this thread.
            unsafe {
                state.volume = b.volume.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                state.muted = b.volume.GetMute().map(|m| m.as_bool()).unwrap_or(false)
            };
            let sounding = watch_activity
                && match &b.meter {
                    // SAFETY: plain COM call on an interface owned by this thread.
                    Some(m) => unsafe { m.GetPeakValue() }.is_ok_and(|peak| peak > SILENCE),
                    None => b.sessions.as_ref().is_some_and(any_session_active),
                };
            if sounding {
                last_sound = Some(Instant::now());
            }
            state.playing = watch_activity && last_sound.is_some_and(|t| t.elapsed() < HOLD);
        }
        if published.as_ref() != Some(&state) {
            shared.publish(Some(state.clone()));
            published = Some(state);
            on_change();
        }
    }

    // Callbacks out before the thread ends.
    drop(bound);
    if let Some(d) = &devices {
        // SAFETY: unregisters the callback registered above.
        let _ = unsafe { enumerator.UnregisterEndpointNotificationCallback(d) };
    }
}

fn apply(action: Action, bound: Option<&Bound>) {
    match action {
        Action::Volume(v) => {
            if let Some(b) = bound {
                // SAFETY: plain COM call; a null event context is allowed.
                if let Err(e) = unsafe { b.volume.SetMasterVolumeLevelScalar(v, std::ptr::null()) }
                {
                    tracing::warn!("audio: set volume: {e}");
                }
            }
        }
        Action::Mute(m) => {
            if let Some(b) = bound {
                // SAFETY: plain COM call; a null event context is allowed.
                if let Err(e) = unsafe { b.volume.SetMute(m, std::ptr::null()) } {
                    tracing::warn!("audio: set mute: {e}");
                }
            }
        }
        Action::Default(id) => set_default_endpoint(&id),
        // Handled by the worker, which spreads it over time.
        Action::Ramp(..) => {}
    }
}

fn default_id(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    // SAFETY: plain COM call; fails when there's no output at all.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }.ok()?;
    device_id(&device)
}

fn bind(enumerator: &IMMDeviceEnumerator, id: &str, events: &Sender<Cmd>) -> Option<Bound> {
    // SAFETY: plain COM calls with a valid id string; the callback is unregistered when
    // the `Bound` drops.
    unsafe {
        let device = enumerator.GetDevice(&HSTRING::from(id)).ok()?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let sessions: Option<IAudioSessionManager2> = device.Activate(CLSCTX_ALL, None).ok();
        let meter: Option<IAudioMeterInformation> = device.Activate(CLSCTX_ALL, None).ok();
        let notify: IAudioEndpointVolumeCallback = VolumeEvents(events.clone()).into();
        let notify = match volume.RegisterControlChangeNotify(&notify) {
            Ok(()) => Some(notify),
            Err(e) => {
                tracing::warn!(error = %e, "audio: no volume notifications; polling");
                None
            }
        };
        // Not the endpoint id: logs go into bug reports, and Settings → Debug leaves ids out.
        tracing::info!("audio: default output bound");
        Some(Bound {
            id: id.to_owned(),
            volume,
            sessions,
            meter,
            notify,
        })
    }
}

/// Is any audio session on the device playing? On/off only; no level metering.
fn any_session_active(m: &IAudioSessionManager2) -> bool {
    // SAFETY: plain COM calls on interfaces owned by this thread.
    unsafe {
        let Ok(list) = m.GetSessionEnumerator() else {
            return false;
        };
        let count = list.GetCount().unwrap_or(0);
        (0..count).any(|i| {
            list.GetSession(i)
                .and_then(|s: IAudioSessionControl| s.GetState())
                .is_ok_and(|state| state == AudioSessionStateActive)
        })
    }
}

fn list_outputs(enumerator: &IMMDeviceEnumerator) -> Vec<AudioOutput> {
    // SAFETY: plain COM calls on interfaces owned by this thread.
    let Ok(collection) = (unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) })
    else {
        return Vec::new();
    };
    // SAFETY: as above.
    let count = unsafe { collection.GetCount() }.unwrap_or(0);
    (0..count)
        // SAFETY: index within GetCount.
        .filter_map(|i| unsafe { collection.Item(i) }.ok())
        .filter_map(|d| describe(&d))
        .collect()
}

fn describe(device: &IMMDevice) -> Option<AudioOutput> {
    let id = device_id(device)?;
    // SAFETY: plain COM call.
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let get = |key: &PROPERTYKEY| -> Option<PROPVARIANT> {
        // SAFETY: plain COM call on a property store we own.
        unsafe { store.GetValue(key) }.ok()
    };
    let text = |key: &PROPERTYKEY| -> String {
        get(key)
            .and_then(|pv| {
                // SAFETY: `pv` is a valid PROPVARIANT; the returned buffer is freed below.
                let p = unsafe { PropVariantToStringAlloc(&pv) }.ok()?;
                Some(take_pwstr(p))
            })
            .unwrap_or_default()
    };
    let friendly = text(&PKEY_Device_FriendlyName);
    let name = text(&PKEY_Device_DeviceDesc);
    let adapter = text(&PKEY_DeviceInterface_FriendlyName);
    // SAFETY: valid PROPVARIANTs from the store.
    let form_factor =
        get(&PKEY_AudioEndpoint_FormFactor).and_then(|pv| unsafe { PropVariantToUInt32(&pv) }.ok());
    // SAFETY: as above.
    let container = get(&PKEY_Device_ContainerId)
        .and_then(|pv| unsafe { PropVariantToGUID(&pv) }.ok())
        .map(|g| g.to_u128());
    let kind = kind(form_factor, &friendly, &adapter);
    Some(AudioOutput {
        id,
        friendly,
        name,
        adapter,
        kind,
        container_id: container,
    })
}

/// `EndpointFormFactor`: 1 Speakers, 3 Headphones, 5 Headset, 9 DigitalAudioDisplayDevice.
/// Bluetooth has no form factor of its own; its endpoint names say so.
fn kind(form_factor: Option<u32>, friendly: &str, adapter: &str) -> OutputKind {
    let text = format!("{friendly} {adapter}").to_lowercase();
    if ["bluetooth", "hands-free", "a2dp"]
        .iter()
        .any(|w| text.contains(w))
    {
        return OutputKind::Bluetooth;
    }
    match form_factor {
        Some(9) => OutputKind::Display,
        Some(3 | 5) => OutputKind::Headphones,
        Some(1 | 2) => OutputKind::Speakers,
        _ => OutputKind::Other,
    }
}

fn device_id(device: &IMMDevice) -> Option<String> {
    // SAFETY: plain COM call; the string is freed in `take_pwstr`.
    let p = unsafe { device.GetId() }.ok()?;
    Some(take_pwstr(p))
}

/// Copies a CoTaskMem-allocated string and frees it.
fn take_pwstr(p: PWSTR) -> String {
    // SAFETY: `p` is a valid NUL-terminated string allocated with CoTaskMemAlloc.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

mod policy {
    //! The method names are Windows'.
    #![expect(non_snake_case, reason = "COM method names follow Windows' own")]
    use std::ffi::c_void;

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::ERole;
    use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia};
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

    /// Undocumented; vtable order from Windows' own sound settings. Only
    /// `SetDefaultEndpoint` is called; the others are declared to keep the slots right.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
        fn GetProcessingPeriod(
            &self,
            id: PCWSTR,
            default: i32,
            default_period: *mut i64,
            min_period: *mut i64,
        ) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn GetPropertyValue(
            &self,
            id: PCWSTR,
            key: *const PROPERTYKEY,
            value: *mut PROPVARIANT,
        ) -> HRESULT;
        fn SetPropertyValue(
            &self,
            id: PCWSTR,
            key: *const PROPERTYKEY,
            value: *const PROPVARIANT,
        ) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }

    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    pub(super) fn set_default_endpoint(id: &str) {
        // SAFETY: COM creation of the policy config object on this MTA thread.
        let policy: windows::core::Result<IPolicyConfig> =
            unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL) };
        let policy = match policy {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("audio: IPolicyConfig unavailable: {e}");
                return;
            }
        };
        let id_w = HSTRING::from(id);
        for role in [eConsole, eMultimedia, eCommunications] {
            // SAFETY: valid interface and NUL-terminated id for the duration of the call.
            let hr = unsafe { policy.SetDefaultEndpoint(PCWSTR(id_w.as_ptr()), role) };
            // Not the endpoint id: logs go into bug reports, and Settings → Debug leaves
            // ids out.
            if hr.is_err() {
                tracing::warn!(role = ?role, error = ?hr, "audio: SetDefaultEndpoint failed");
            }
        }
        tracing::info!("audio: default output set");
    }
}
use policy::set_default_endpoint;

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Audio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Audio").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(
            kind(Some(9), "DELL U2723QE (NVIDIA High Definition Audio)", ""),
            OutputKind::Display
        );
        assert_eq!(
            kind(Some(5), "Headset (USB Audio Device)", ""),
            OutputKind::Headphones
        );
        assert_eq!(
            kind(
                Some(3),
                "Headphones (WH-1000XM5)",
                "WH-1000XM5 Stereo Bluetooth"
            ),
            OutputKind::Bluetooth
        );
        assert_eq!(
            kind(Some(1), "Speakers (Realtek(R) Audio)", ""),
            OutputKind::Speakers
        );
        assert_eq!(kind(None, "", ""), OutputKind::Other);
    }

    /// Run on a Windows machine with `cargo test -p seraphim-win -- --ignored`.
    #[test]
    #[ignore = "needs audio devices"]
    fn reads_audio_state() {
        let (tx, rx) = channel();
        let audio = Audio::start(move || {
            let _ = tx.send(());
        })
        .unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let s = audio
            .newer(&mut Revision::default())
            .expect("a change was signalled, so a report is published")
            .expect("audio is available");
        println!("{s:#?}");
        assert!(s.default_output().is_some());
        assert!((0.0..=1.0).contains(&s.volume));
    }
}
