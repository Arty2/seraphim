//! Audio output control (design/audio.md): the default playback device's volume and
//! mute, the list of outputs, switching the default output, and whether anything plays.
//!
//! Everything runs on one COM (MTA) worker thread. It polls every 200 ms and publishes a
//! new [`AudioState`] only when something changed, so external changes (media keys, the
//! Windows volume flyout, a headset plugged in) show up without stale values. Polling
//! instead of COM notification callbacks keeps this module free of hand-written COM
//! objects; the cost is up to 0.2 s of lag on external changes.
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
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl, IAudioSessionManager2,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor, eMultimedia,
    eRender,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantToGUID, PropVariantToStringAlloc, PropVariantToUInt32,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::core::{HSTRING, PWSTR};

const POLL: Duration = Duration::from_millis(200);
/// How often the output list is re-read (it changes rarely and costs more).
const LIST_EVERY: Duration = Duration::from_secs(2);

enum Cmd {
    Volume(f32),
    Mute(bool),
    Default(String),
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
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || worker(&rx, &shared, &on_change))?;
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
        self.send(Cmd::Volume(v.clamp(0.0, 1.0)));
    }

    pub fn set_mute(&self, muted: bool) {
        self.send(Cmd::Mute(muted));
    }

    /// Makes `id` the default output for every role.
    pub fn set_default(&self, id: &str) {
        self.send(Cmd::Default(id.to_owned()));
    }

    fn send(&self, cmd: Cmd) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(cmd);
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        // Closing the channel ends the worker's loop.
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
}

fn worker(rx: &Receiver<Cmd>, shared: &Published<Option<AudioState>>, on_change: &dyn Fn()) {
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
    let mut bound: Option<Bound> = None;
    let mut outputs = list_outputs(&enumerator);
    let mut listed = Instant::now();
    let mut published: Option<AudioState> = None;

    loop {
        match rx.recv_timeout(POLL) {
            Ok(cmd) => apply(cmd, bound.as_ref()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // Commands often come in bursts (dragging the slider); take them all at once.
        while let Ok(cmd) = rx.try_recv() {
            apply(cmd, bound.as_ref());
        }
        if listed.elapsed() >= LIST_EVERY {
            outputs = list_outputs(&enumerator);
            listed = Instant::now();
        }

        let default_id = default_id(&enumerator);
        if default_id.as_deref() != bound.as_ref().map(|b| b.id.as_str()) {
            bound = default_id.as_deref().and_then(|id| bind(&enumerator, id));
            // A new default often means a device was just plugged in.
            outputs = list_outputs(&enumerator);
            listed = Instant::now();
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
            state.playing = b.sessions.as_ref().is_some_and(any_session_active);
        }
        if published.as_ref() != Some(&state) {
            shared.publish(Some(state.clone()));
            published = Some(state);
            on_change();
        }
    }
}

fn apply(cmd: Cmd, bound: Option<&Bound>) {
    match cmd {
        Cmd::Volume(v) => {
            if let Some(b) = bound {
                // SAFETY: plain COM call; a null event context is allowed.
                if let Err(e) = unsafe { b.volume.SetMasterVolumeLevelScalar(v, std::ptr::null()) }
                {
                    tracing::warn!("audio: set volume: {e}");
                }
            }
        }
        Cmd::Mute(m) => {
            if let Some(b) = bound {
                // SAFETY: plain COM call; a null event context is allowed.
                if let Err(e) = unsafe { b.volume.SetMute(m, std::ptr::null()) } {
                    tracing::warn!("audio: set mute: {e}");
                }
            }
        }
        Cmd::Default(id) => set_default_endpoint(&id),
    }
}

fn default_id(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    // SAFETY: plain COM call; fails when there's no output at all.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }.ok()?;
    device_id(&device)
}

fn bind(enumerator: &IMMDeviceEnumerator, id: &str) -> Option<Bound> {
    // SAFETY: plain COM calls with a valid id string.
    unsafe {
        let device = enumerator.GetDevice(&HSTRING::from(id)).ok()?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let sessions: Option<IAudioSessionManager2> = device.Activate(CLSCTX_ALL, None).ok();
        tracing::info!("audio: default output {id}");
        Some(Bound {
            id: id.to_owned(),
            volume,
            sessions,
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
            if hr.is_err() {
                tracing::warn!("audio: SetDefaultEndpoint({id}, {role:?}) failed: {hr:?}");
            }
        }
        tracing::info!("audio: default output set to {id}");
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
