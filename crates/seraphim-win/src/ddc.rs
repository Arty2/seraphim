//! DDC/CI reads on a worker thread (PLAN.md §5): brightness (VCP 0x10), contrast (0x12),
//! input (0x60) and the capabilities string, through `dxva2`.
//!
//! Monitors answer slowly (tens of milliseconds per value, a second or more for
//! capabilities), so nothing here runs on the UI thread. Values are re-read every few
//! seconds, since they can change from the monitor's own buttons.
//!
//! Read-only: nothing here calls `SetVCPFeature`. Writing comes with M4.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use seraphim_core::ddc::{DdcState, Vcp, parse_capabilities};
use windows::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};

/// How often values are re-read.
const POLL: Duration = Duration::from_secs(8);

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
    targets: Sender<Vec<DdcTarget>>,
    state: Arc<Mutex<HashMap<String, DdcState>>>,
}

impl Ddc {
    /// Starts the worker; `wake` runs when new values arrive.
    pub fn start(wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let state: Arc<Mutex<HashMap<String, DdcState>>> = Arc::default();
        let shared = std::sync::Arc::clone(&state);
        std::thread::Builder::new()
            .name("ddc".into())
            .spawn(move || run(&rx, &shared, &wake))?;
        Ok(Self { targets: tx, state })
    }

    /// The monitors to read (after each display change). Reads them at once.
    pub fn watch(&self, targets: Vec<DdcTarget>) {
        let _ = self.targets.send(targets);
    }

    /// The latest values, by monitor id.
    pub fn state(&self) -> HashMap<String, DdcState> {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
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

fn run(rx: &Receiver<Vec<DdcTarget>>, state: &Mutex<HashMap<String, DdcState>>, wake: &dyn Fn()) {
    let mut targets: Vec<DdcTarget> = Vec::new();
    // Capabilities don't change while connected; read them once per monitor.
    let mut caps: HashMap<String, seraphim_core::ddc::Capabilities> = HashMap::new();
    loop {
        match rx.recv_timeout(POLL) {
            Ok(mut t) => {
                // Only the newest list matters.
                while let Ok(newer) = rx.try_recv() {
                    t = newer;
                }
                caps.retain(|id, _| t.iter().any(|x| &x.id == id));
                targets = t;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let mut fresh = HashMap::new();
        for t in &targets {
            if let Some(s) = read(t, &mut caps) {
                fresh.insert(t.id.clone(), s);
            }
        }
        let changed = state.lock().is_ok_and(|mut s| {
            let changed = *s != fresh;
            *s = fresh;
            changed
        });
        if changed {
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
    if s.brightness.is_some() {
        s.contrast = vcp(handle, 0x12);
        s.input = vcp(handle, 0x60).map(|v| (v.current & 0xFF) as u16);
        // Kept only once read: monitors often miss the first capabilities request, and an
        // empty result cached here would hide the inputs until the monitor reconnects.
        if !caps.contains_key(&t.id)
            && let Some(text) = capabilities(handle)
        {
            caps.insert(t.id.clone(), parse_capabilities(&text));
        }
        if let Some(c) = caps.get(&t.id) {
            s.inputs.clone_from(&c.inputs);
            s.mccs.clone_from(&c.mccs);
            s.model.clone_from(&c.model);
        }
    }
    // SAFETY: the handles came from GetPhysicalMonitorsFromHMONITOR.
    let _ = unsafe { DestroyPhysicalMonitors(&list) };
    Some(s)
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
