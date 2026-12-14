//! Audio output state: the default playback device, its volume and mute,
//! whether anything is playing, and which outputs belong to which monitor.
//!
//! Design notes: git history, `design/audio.md` at 7dfb656.
//!
//! Windows stays the source of truth: nothing here is stored in settings or profiles.

use crate::model::Monitor;

/// What kind of device an output is; picks its icon and group in the output menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputKind {
    /// HDMI / DisplayPort audio (a monitor's speakers).
    Display,
    Speakers,
    Headphones,
    Bluetooth,
    Other,
}

/// One sound output (render endpoint) Windows offers.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioOutput {
    /// Endpoint id (`{0.0.0.00000000}.{guid}`), for setting it as default.
    pub id: String,
    /// Full friendly name, e.g. "Speakers (Realtek(R) Audio)".
    pub friendly: String,
    /// Endpoint description, e.g. "Speakers", "Headset".
    pub name: String,
    /// The audio device it belongs to, e.g. "Realtek(R) Audio".
    pub adapter: String,
    pub kind: OutputKind,
    /// Device container: shared by a monitor and its HDMI/DP audio endpoint.
    pub container_id: Option<u128>,
}

/// The volume unmuting sets when it was at 0 %: quiet, but audible.
pub const UNMUTE_VOLUME: f32 = 0.10;

/// The sound outputs and the default one's volume and mute.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioState {
    pub outputs: Vec<AudioOutput>,
    /// Endpoint id of the default (multimedia) output.
    pub default_id: Option<String>,
    /// Master volume, 0.0–1.0.
    pub volume: f32,
    pub muted: bool,
    /// Any session on the default output is active (playing). On/off only, no levels.
    pub playing: bool,
}

impl AudioState {
    /// The output Windows plays to by default, if any.
    pub fn default_output(&self) -> Option<&AudioOutput> {
        let id = self.default_id.as_ref()?;
        self.outputs.iter().find(|o| &o.id == id)
    }

    /// Muted, or at 0 %, which sounds the same: both show as muted.
    pub fn is_silenced(&self) -> bool {
        self.muted || self.percent() == 0
    }

    /// What the mute button does: unmute (and from 0 %, up to [`UNMUTE_VOLUME`], so it's
    /// never unmuted but silent), or mute. As (volume to set, mute to set).
    pub fn toggle_mute(&self) -> (Option<f32>, bool) {
        if self.is_silenced() {
            let volume = (self.percent() == 0).then_some(UNMUTE_VOLUME);
            (volume, false)
        } else {
            (None, true)
        }
    }

    /// Volume as a whole percentage.
    pub fn percent(&self) -> u8 {
        (self.volume.clamp(0.0, 1.0) * 100.0).round() as u8
    }
}

/// The container Windows gives every built-in device of the PC itself.
///
/// `{00000000-0000-0000-FFFF-FFFFFFFFFFFF}`: a laptop's panel and its speakers share it
/// without the speakers being the panel's, so it never counts as a match.
pub const SYSTEM_CONTAINER: u128 = 0x0000_0000_0000_0000_ffff_ffff_ffff_ffff;

/// The monitor an output plays through, if it's a monitor's speakers.
///
/// Matched by device container (Windows groups a monitor and its display-audio endpoint
/// in one container); failing that, a display-audio endpoint whose name contains the
/// monitor's EDID name.
pub fn monitor_for<'a>(output: &AudioOutput, monitors: &'a [Monitor]) -> Option<&'a Monitor> {
    if let Some(c) = output.container_id.filter(|&c| c != SYSTEM_CONTAINER)
        && let Some(m) = monitors.iter().find(|m| m.container_id == Some(c))
    {
        return Some(m);
    }
    if output.kind != OutputKind::Display {
        return None;
    }
    let haystack = format!("{} {}", output.friendly, output.name).to_lowercase();
    monitors.iter().find(|m| {
        let name = m.full_model().to_lowercase();
        let model = m.model().to_lowercase();
        (!name.is_empty() && haystack.contains(&name))
            || (model.len() >= 4 && haystack.contains(&model))
    })
}

/// Whether a monitor says it takes no audio (its EDID has no audio support), so sound sent
/// to it likely goes nowhere. Unknown (no CTA extension) isn't counted.
pub fn takes_no_audio(m: &Monitor) -> bool {
    m.edid.as_ref().and_then(|e| e.audio) == Some(false)
}

/// Whether a monitor has an audio output of its own (its speakers).
pub fn monitor_has_output(m: &Monitor, outputs: &[AudioOutput]) -> bool {
    outputs
        .iter()
        .any(|o| monitor_for(o, std::slice::from_ref(m)).is_some())
}

/// Volume steps for keyboard control: 1 %, or 10 % with Shift.
pub fn step(volume: f32, up: bool, big: bool) -> f32 {
    let pct = (volume * 100.0).round() as i32;
    let d = if big { 10 } else { 1 };
    let next = if up { pct + d } else { pct - d };
    (next.clamp(0, 100) as f32) / 100.0
}

/// A keyboard volume key (Volume Up, Volume Down, Mute).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKey {
    /// Volume Up; `big` with Shift held.
    Up { big: bool },
    /// Volume Down; `big` with Shift held.
    Down { big: bool },
    /// Mute: toggles mute.
    Mute,
}

/// How long a requested volume or mute wins over the audio thread's reports that don't
/// show it yet. The thread applies a request within milliseconds; this only has to outlast
/// reports already on their way, and stays short so a refused change shows soon.
const REQUEST_GRACE: std::time::Duration = std::time::Duration::from_millis(1000);

/// Volume and mute the app asked for that the audio thread hasn't reported back yet.
///
/// Reports made before the thread took a request still carry the old value; without
/// this, a held volume key or a dragged slider would jump back and step from it.
#[derive(Debug, Default, Clone)]
pub struct Requested {
    volume: Option<(f32, std::time::Instant)>,
    muted: Option<(bool, std::time::Instant)>,
    /// The output (endpoint id) the requests were for.
    output: Option<String>,
}

impl Requested {
    /// Notes a requested volume for `output` (its endpoint id) at `now`.
    pub fn volume(&mut self, v: f32, output: Option<&str>, now: std::time::Instant) {
        self.for_output(output);
        self.volume = Some((v, now));
    }

    /// Notes a requested mute for `output` (its endpoint id) at `now`.
    pub fn muted(&mut self, m: bool, output: Option<&str>, now: std::time::Instant) {
        self.for_output(output);
        self.muted = Some((m, now));
    }

    /// Forgets requests for another output.
    fn for_output(&mut self, output: Option<&str>) {
        if self.output.as_deref() != output {
            *self = Self {
                output: output.map(str::to_owned),
                ..Self::default()
            };
        }
    }

    /// Forgets every request (the output changed).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Puts unconfirmed requests into `report`, and forgets those it confirms or that
    /// are older than the grace period.
    /// Requests for another output than the report's (the default changed) are dropped.
    pub fn reconcile(&mut self, report: &mut AudioState, now: std::time::Instant) {
        /// Volume scalars come back from Windows with float rounding.
        const SAME: f32 = 0.005;
        if report.default_id != self.output {
            self.clear();
            return;
        }
        if let Some((v, at)) = self.volume {
            if (report.volume - v).abs() < SAME || now.duration_since(at) >= REQUEST_GRACE {
                self.volume = None;
            } else {
                report.volume = v;
            }
        }
        if let Some((m, at)) = self.muted {
            if report.muted == m || now.duration_since(at) >= REQUEST_GRACE {
                self.muted = None;
            } else {
                report.muted = m;
            }
        }
    }
}

/// The volume and mute after `key`, from `volume` and `muted`.
///
/// Up and Down move in [`step`]s and unmute, as Windows' own handling of the keys does;
/// Mute toggles like the mute button ([`AudioState::toggle_mute`]: unmuting at 0 % goes
/// to [`UNMUTE_VOLUME`]).
pub fn press(volume: f32, muted: bool, key: VolumeKey) -> (f32, bool) {
    match key {
        VolumeKey::Up { big } => (step(volume, true, big), false),
        VolumeKey::Down { big } => (step(volume, false, big), false),
        VolumeKey::Mute => {
            let now = AudioState {
                volume,
                muted,
                ..AudioState::default()
            };
            let (v, m) = now.toggle_mute();
            (v.unwrap_or(volume), m)
        }
    }
}

/// The volume levels of a fade from `from` to `to`, one per `step_ms` over `over_ms`.
///
/// Eased in and out (smoothstep), so it starts and ends gently. Ends on `to` exactly;
/// empty when there's nothing to fade.
pub fn ramp(from: f32, to: f32, over_ms: u32, step_ms: u32) -> Vec<f32> {
    let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
    if (from - to).abs() < f32::EPSILON {
        return Vec::new();
    }
    let n = (over_ms / step_ms.max(1)).max(1);
    (1..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let eased = t * t * (3.0 - 2.0 * t);
            from + (to - from) * eased
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edid::{self, test_edid::Builder};
    use crate::model::{IRect, Mode, MonitorKey, OutputTech, Rotation, TargetRef};

    #[test]
    fn unmuting_from_zero_turns_it_up() {
        let mut s = AudioState {
            volume: 0.0,
            ..Default::default()
        };
        assert!(s.is_silenced(), "0 % counts as muted");
        assert_eq!(s.toggle_mute(), (Some(UNMUTE_VOLUME), false));
        s.muted = true;
        assert_eq!(s.toggle_mute(), (Some(UNMUTE_VOLUME), false));
        s.volume = 0.4;
        assert_eq!(s.toggle_mute(), (None, false), "keeps a volume it had");
        s.muted = false;
        assert_eq!(s.toggle_mute(), (None, true));
    }

    #[test]
    fn ramp_eases_and_lands_on_the_target() {
        let up = ramp(0.2, 0.8, 1000, 20);
        assert_eq!(up.len(), 50);
        assert!(up.windows(2).all(|w| w[1] >= w[0]), "only rises");
        assert!((up[up.len() - 1] - 0.8).abs() < 1e-6);
        // Gentle at both ends: the first and last steps are the smallest.
        let steps: Vec<f32> = std::iter::once(0.2)
            .chain(up.iter().copied())
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| w[1] - w[0])
            .collect();
        let mid = steps[steps.len() / 2];
        assert!(steps[0] < mid && steps[steps.len() - 1] < mid);
        let down = ramp(0.8, 0.0, 400, 20);
        assert!((down[down.len() - 1]).abs() < 1e-6);
        assert!(ramp(0.5, 0.5, 1000, 20).is_empty());
    }

    fn monitor(container: Option<u128>) -> Monitor {
        let raw = Builder::dell().build();
        let e = edid::parse(&raw).unwrap();
        Monitor {
            key: MonitorKey::new("DEL", 0xA1D2, Some(1), None, "p"),
            number: 1,
            gdi_name: r"\\.\DISPLAY1".into(),
            target: TargetRef::default(),
            friendly_name: "DELL U2723QE".into(),
            device_path: "p".into(),
            container_id: container,
            adapter_name: None,
            output: OutputTech::DisplayPort,
            via_usb: None,
            rect: IRect::new(0, 0, 3840, 2160),
            primary: true,
            rotation: Rotation::Landscape,
            mode: Mode {
                width: 3840,
                height: 2160,
                refresh_mhz: 60_000,
            },
            scale_pct: Some(150),
            scale_options: Vec::new(),
            mirror_of: None,
            nickname: None,
            size_override_mm: None,
            modes: Vec::new(),
            color: Default::default(),
            edid_raw: Some(raw),
            edid: Some(e),
        }
    }

    fn output(kind: OutputKind, friendly: &str, container: Option<u128>) -> AudioOutput {
        AudioOutput {
            id: friendly.into(),
            friendly: friendly.into(),
            name: friendly.into(),
            adapter: String::new(),
            kind,
            container_id: container,
        }
    }

    #[test]
    fn matches_by_container_then_name() {
        let ms = [monitor(Some(7))];
        assert!(monitor_for(&output(OutputKind::Speakers, "Anything", Some(7)), &ms).is_some());
        let by_name = output(
            OutputKind::Display,
            "DELL U2723QE (NVIDIA High Definition Audio)",
            None,
        );
        assert!(monitor_for(&by_name, &ms).is_some());
        // Only display-audio endpoints are matched by name.
        let speakers = output(OutputKind::Speakers, "DELL U2723QE speakers", None);
        assert!(monitor_for(&speakers, &ms).is_none());
        assert!(monitor_for(&output(OutputKind::Display, "LG HDR 4K", Some(9)), &ms).is_none());
        assert!(monitor_has_output(&ms[0], &[by_name]));
        // A laptop: panel and Realtek speakers both in the PC's own container.
        let laptop = [monitor(Some(SYSTEM_CONTAINER))];
        let speakers = output(
            OutputKind::Speakers,
            "Speakers (Realtek(R) Audio)",
            Some(SYSTEM_CONTAINER),
        );
        assert!(monitor_for(&speakers, &laptop).is_none());
    }

    #[test]
    fn steps() {
        assert_eq!(step(0.65, true, false), 0.66);
        assert_eq!(step(0.65, false, true), 0.55);
        assert_eq!(step(0.99, true, true), 1.0);
        assert_eq!(step(0.03, false, true), 0.0);
    }

    #[test]
    fn default_and_percent() {
        let s = AudioState {
            outputs: vec![output(OutputKind::Headphones, "Headset", None)],
            default_id: Some("Headset".into()),
            volume: 0.654,
            ..Default::default()
        };
        assert_eq!(s.default_output().unwrap().kind, OutputKind::Headphones);
        assert_eq!(s.percent(), 65);
    }

    #[test]
    fn volume_keys_step_and_unmute_like_windows() {
        assert_eq!(
            press(0.5, false, VolumeKey::Up { big: false }),
            (0.51, false)
        );
        assert_eq!(
            press(0.5, false, VolumeKey::Down { big: true }),
            (0.4, false)
        );
        assert_eq!(
            press(0.5, true, VolumeKey::Up { big: false }),
            (0.51, false),
            "a volume key unmutes"
        );
        assert_eq!(press(1.0, false, VolumeKey::Up { big: true }), (1.0, false));
        assert_eq!(
            press(0.0, false, VolumeKey::Down { big: false }),
            (0.0, false)
        );
    }

    #[test]
    fn mute_key_toggles_and_keeps_the_volume() {
        assert_eq!(press(0.3, false, VolumeKey::Mute), (0.3, true));
        assert_eq!(press(0.3, true, VolumeKey::Mute), (0.3, false));
        assert_eq!(press(0.0, true, VolumeKey::Mute), (UNMUTE_VOLUME, false));
    }

    #[test]
    fn stale_reports_dont_undo_requests() {
        let t0 = std::time::Instant::now();
        let mut req = Requested::default();
        req.volume(0.53, None, t0);
        req.muted(true, None, t0);
        let mut report = AudioState {
            volume: 0.52,
            muted: false,
            ..Default::default()
        };
        req.reconcile(&mut report, t0 + std::time::Duration::from_millis(30));
        assert_eq!(
            (report.volume, report.muted),
            (0.53, true),
            "old report overridden"
        );

        // Windows confirms (with float rounding): the request is done, later reports win.
        let mut confirmed = AudioState {
            volume: 0.53 - 0.001,
            muted: true,
            ..Default::default()
        };
        req.reconcile(&mut confirmed, t0 + std::time::Duration::from_millis(60));
        let mut external = AudioState {
            volume: 0.2,
            muted: false,
            ..Default::default()
        };
        req.reconcile(&mut external, t0 + std::time::Duration::from_millis(90));
        assert_eq!(
            (external.volume, external.muted),
            (0.2, false),
            "media keys elsewhere"
        );
    }

    #[test]
    fn a_refused_request_gives_way() {
        let t0 = std::time::Instant::now();
        let mut req = Requested::default();
        req.volume(0.9, None, t0);
        let mut report = AudioState {
            volume: 0.4,
            ..Default::default()
        };
        req.reconcile(&mut report, t0 + REQUEST_GRACE);
        assert_eq!(report.volume, 0.4);
    }

    #[test]
    fn requests_dont_follow_the_default_to_another_output() {
        let t0 = std::time::Instant::now();
        let mut req = Requested::default();
        req.volume(0.8, Some("speakers"), t0);
        let mut headset = AudioState {
            volume: 0.2,
            default_id: Some("headset".into()),
            ..Default::default()
        };
        req.reconcile(&mut headset, t0 + std::time::Duration::from_millis(30));
        assert_eq!(
            headset.volume, 0.2,
            "the speakers' request isn't the headset's"
        );
        // And it's gone, even if the speakers come back.
        let mut speakers = AudioState {
            volume: 0.5,
            default_id: Some("speakers".into()),
            ..Default::default()
        };
        req.reconcile(&mut speakers, t0 + std::time::Duration::from_millis(60));
        assert_eq!(speakers.volume, 0.5);
    }
}
