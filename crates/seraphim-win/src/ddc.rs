//! DDC/CI reads on a worker thread (PLAN.md §5): brightness (VCP 0x10), contrast (0x12),
//! input (0x60), power mode (0xD6) and the capabilities string, through `dxva2`.
//!
//! Monitors answer slowly (tens of milliseconds per value, a second or more for
//! capabilities), so nothing here runs on the UI thread. Values are re-read every few
//! seconds, since they can change from the monitor's own buttons.
//!
//! Brightness, contrast, the input and the power mode can also be set ([`Ddc::set`]): writes are collected and sent
//! at most ten times a second per value, so dragging a slider doesn't flood the monitor.
//! The app only sets them in builds with its `apply` feature.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use seraphim_core::ddc::{DdcState, Vcp, parse_capabilities};
use seraphim_core::published::{Published, Revision};
use windows::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR, SetVCPFeature,
};
use windows::Win32::Foundation::{HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};

/// How often values are re-read.
const POLL: Duration = Duration::from_secs(8);
/// Writes go out at most this often: about ten a second, what monitors keep up with.
const WRITE_EVERY: Duration = Duration::from_millis(100);

/// The worker's messages.
enum Msg {
    Targets(Vec<DdcTarget>),
    /// Set VCP `code` of monitor `id` to `value` (raw, 0–its maximum).
    Set {
        id: String,
        code: u8,
        value: u32,
    },
}

/// One monitor to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdcTarget {
    /// `MonitorKey::id()`, the key results come back under.
    pub id: String,
    /// A point inside the monitor's desktop area, to find its `HMONITOR`.
    pub point: (i32, i32),
    /// Which physical monitor of that `HMONITOR` this is: 0, or a mirror's place in its
    /// clone group (Windows doesn't say which is which; this is a best guess).
    pub index: usize,
}

pub struct Ddc {
    targets: Sender<Msg>,
    state: Arc<Published<HashMap<String, DdcState>>>,
}

impl Ddc {
    /// Starts the worker; `wake` runs when new values arrive.
    pub fn start(wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let state: Arc<Published<HashMap<String, DdcState>>> = Arc::default();
        let shared = std::sync::Arc::clone(&state);
        std::thread::Builder::new()
            .name("ddc".into())
            .spawn(move || run(&rx, &shared, &wake))?;
        Ok(Self { targets: tx, state })
    }

    /// The monitors to read (after each display change). Reads them at once.
    pub fn watch(&self, targets: Vec<DdcTarget>) {
        let _ = self.targets.send(Msg::Targets(targets));
    }

    /// Sets VCP `code` (0x10 brightness, 0x12 contrast, 0x60 input, 0xD6 power mode) of
    /// monitor `id` to `value`, raw (0 to the maximum the monitor reported, or the input's
    /// or mode's value). Sent soon, at most ten times a second.
    pub fn set(&self, id: &str, code: u8, value: u32) {
        let _ = self.targets.send(Msg::Set {
            id: id.to_owned(),
            code,
            value,
        });
    }

    /// The latest values, by monitor id, if they changed since `seen` (which it updates).
    pub fn newer(&self, seen: &mut Revision) -> Option<HashMap<String, DdcState>> {
        self.state.newer(seen)
    }
}

/// What to read for each monitor. Mirrors share an `HMONITOR`; their place in the clone
/// group (by target id) picks the physical monitor.
pub fn targets_for(monitors: &[seraphim_core::model::Monitor]) -> Vec<DdcTarget> {
    monitors
        .iter()
        .map(|m| {
            let mut group: Vec<&seraphim_core::model::Monitor> = monitors
                .iter()
                .filter(|o| o.gdi_name == m.gdi_name)
                .collect();
            group.sort_by_key(|o| o.target.target_id);
            DdcTarget {
                id: m.key.id(),
                point: (m.rect.x + m.rect.w / 2, m.rect.y + m.rect.h / 2),
                index: group.iter().position(|o| o.key == m.key).unwrap_or(0),
            }
        })
        .collect()
}

/// Reads every target once, here and now (slow: a second or more per monitor), by
/// monitor id. Monitors that don't answer are left out.
pub fn read_now(targets: &[DdcTarget]) -> HashMap<String, DdcState> {
    let mut caps = HashMap::new();
    targets
        .iter()
        .filter_map(|t| Some((t.id.clone(), read(t, &mut caps)?)))
        .collect()
}

fn run(rx: &Receiver<Msg>, state: &Published<HashMap<String, DdcState>>, wake: &dyn Fn()) {
    use std::time::Instant;
    let mut targets: Vec<DdcTarget> = Vec::new();
    // Capabilities don't change while connected; read them once per monitor.
    let mut caps: HashMap<String, seraphim_core::ddc::Capabilities> = HashMap::new();
    // Writes waiting to go out: the newest value per monitor and code.
    let mut pending: HashMap<(String, u8), u32> = HashMap::new();
    let mut last_write: Option<Instant> = None;
    // When values were last read; the first pass reads at once.
    let mut last_read: Option<Instant> = None;
    // Read again once writes settle, so the shown values follow the monitor.
    let mut read_after_writes = false;
    loop {
        let now = Instant::now();
        let next_write = (!pending.is_empty()).then(|| last_write.map_or(now, |t| t + WRITE_EVERY));
        let mut next_read = last_read.map_or(now, |t| t + POLL);
        if read_after_writes && let Some(t) = last_write {
            next_read = next_read.min(t + 5 * WRITE_EVERY);
        }
        let next = next_write.map_or(next_read, |w| w.min(next_read));
        let wait = next.saturating_duration_since(now);
        let first = match rx.recv_timeout(wait) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut new_targets = None;
        for m in first
            .into_iter()
            .chain(std::iter::from_fn(|| rx.try_recv().ok()))
        {
            match m {
                Msg::Targets(t) => new_targets = Some(t),
                Msg::Set { id, code, value } => {
                    pending.insert((id, code), value);
                }
            }
        }
        if let Some(t) = new_targets {
            // Only the newest list matters; read it at once.
            caps.retain(|id, _| t.iter().any(|x| &x.id == id));
            targets = t;
            last_read = None;
        }
        // Writes go out at most every WRITE_EVERY, the newest value of each.
        let now = Instant::now();
        if !pending.is_empty() && last_write.is_none_or(|t| now >= t + WRITE_EVERY) {
            for ((id, code), value) in pending.drain() {
                if let Some(t) = targets.iter().find(|t| t.id == id) {
                    write(t, code, value);
                }
            }
            last_write = Some(now);
            read_after_writes = true;
            continue;
        }
        // Reads: on schedule, or once a burst of writes is over (not between writes:
        // reading every monitor is slow, and a value read mid-drag would jump back).
        let settled = read_after_writes
            && pending.is_empty()
            && last_write.is_some_and(|t| now >= t + 5 * WRITE_EVERY);
        let due = last_read.is_none_or(|t| now >= t + POLL) || settled;
        if !due || !pending.is_empty() {
            continue;
        }
        read_after_writes = false;
        last_read = Some(now);
        let mut fresh = HashMap::new();
        for t in &targets {
            if let Some(s) = read(t, &mut caps) {
                fresh.insert(t.id.clone(), s);
            }
        }
        if state.publish_if_changed(fresh) {
            wake();
        }
    }
}

fn read(
    t: &DdcTarget,
    caps: &mut HashMap<String, seraphim_core::ddc::Capabilities>,
) -> Option<DdcState> {
    let hmon = {
        let p = POINT {
            x: t.point.0,
            y: t.point.1,
        };
        // SAFETY: plain Win32 call.
        unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONULL) }
    };
    if hmon.is_invalid() {
        return None;
    }
    let mut n = 0u32;
    // SAFETY: out-pointer to a u32.
    unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut n) }.ok()?;
    if n == 0 || t.index >= n as usize {
        return None;
    }
    let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
    // SAFETY: the slice holds `n` entries, as reported.
    unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut list) }.ok()?;
    let handle = list[t.index].hPhysicalMonitor;

    let mut s = DdcState {
        brightness: vcp(handle, 0x10),
        ..DdcState::default()
    };
    // A monitor that doesn't answer brightness rarely answers anything: don't spend
    // seconds of timeouts on the rest.
    let low = |v: Vcp| (v.current & 0xFF) as u16;
    if s.brightness.is_some() {
        s.contrast = vcp(handle, 0x12);
        s.input = vcp(handle, seraphim_core::ddc::INPUT_VCP).map(low);
        s.power = vcp(handle, seraphim_core::ddc::POWER_VCP).map(low);
        // Kept only once read: monitors often miss the first capabilities request, and an
        // empty result cached here would hide the inputs until the monitor reconnects.
        if !caps.contains_key(&t.id)
            && let Some(text) = capabilities(handle)
        {
            caps.insert(t.id.clone(), parse_capabilities(&text));
        }
        if let Some(c) = caps.get(&t.id) {
            s.inputs.clone_from(&c.inputs);
            s.power_modes.clone_from(&c.power_modes);
            s.mccs.clone_from(&c.mccs);
            s.model.clone_from(&c.model);
        }
    } else if let Some(c) = caps.get(&t.id) {
        // In standby a monitor that answered before may answer only its power mode:
        // asked only of those (their capabilities were read), so others cost no more
        // timeouts.
        s.power = vcp(handle, seraphim_core::ddc::POWER_VCP).map(low);
        s.power_modes.clone_from(&c.power_modes);
    }
    // SAFETY: the handles came from GetPhysicalMonitorsFromHMONITOR.
    let _ = unsafe { DestroyPhysicalMonitors(&list) };
    Some(s)
}

/// Sets one VCP value on a monitor.
fn write(t: &DdcTarget, code: u8, value: u32) {
    let hmon = {
        let p = POINT {
            x: t.point.0,
            y: t.point.1,
        };
        // SAFETY: plain Win32 call.
        unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONULL) }
    };
    if hmon.is_invalid() {
        return;
    }
    let mut n = 0u32;
    // SAFETY: out-pointer to a u32.
    if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut n) }.is_err()
        || t.index >= n as usize
    {
        return;
    }
    let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
    // SAFETY: the slice holds `n` entries, as reported.
    if unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut list) }.is_err() {
        return;
    }
    // SAFETY: a live physical monitor handle; destroyed right after.
    unsafe {
        if SetVCPFeature(list[t.index].hPhysicalMonitor, code, value) == 0 {
            tracing::warn!(code, "DDC/CI: the monitor didn't take a new value");
        }
        let _ = DestroyPhysicalMonitors(&list);
    }
}

fn vcp(handle: HANDLE, code: u8) -> Option<Vcp> {
    let (mut current, mut max) = (0u32, 0u32);
    // SAFETY: out-pointers to u32s; the handle is a live physical monitor.
    let ok = unsafe {
        GetVCPFeatureAndVCPFeatureReply(handle, code, None, &mut current, Some(&mut max))
    };
    (ok != 0).then_some(Vcp { current, max })
}

fn capabilities(handle: HANDLE) -> Option<String> {
    let mut len = 0u32;
    // SAFETY: out-pointer to a u32.
    if unsafe { GetCapabilitiesStringLength(handle, &mut len) } == 0 || len == 0 || len > 65_536 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: the buffer holds `len` bytes, as passed.
    if unsafe { CapabilitiesRequestAndCapabilitiesReply(handle, &mut buf) } == 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..end]).into_owned())
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Ddc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ddc").finish_non_exhaustive()
    }
}
