//! DDC/CI reads on a worker thread (PLAN.md §5): brightness (VCP 0x10), contrast (0x12),
//! input (0x60), power mode (0xD6) and the capabilities string, through `dxva2`.
//!
//! Monitors answer slowly (tens of milliseconds per value, a second or more for
//! capabilities), so nothing here runs on the UI thread. Values are re-read every few
//! seconds, since they can change from the monitor's own buttons, but not while Windows
//! has the monitors off. What to ask, ask again and keep is `seraphim_core::ddc_read`'s.
//!
//! On a few monitors the capabilities read takes Windows down: it goes through
//! `seraphim_core::ddc_guard`, and blocked monitors are never opened ([`targets_for`]).
//!
//! Brightness, contrast, the input and the power mode can also be set ([`Ddc::set`]):
//! writes are collected and sent at most ten times a second per value, so dragging a
//! slider doesn't flood the monitor.
//! The app only sets them in builds with its `apply` feature.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use seraphim_core::ddc::{DdcState, Vcp};
use seraphim_core::ddc_guard::{self, Clock, Guard, Off, Recovered};
use seraphim_core::ddc_read::{Fault, Memory, Reader, TRIES, with_tries};
use seraphim_core::published::{Published, Revision};
use windows::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR, SetVCPFeature,
};
use windows::Win32::Foundation::{GetLastError, HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{
    DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW, HMONITOR,
    MONITOR_DEFAULTTONULL, MONITORINFOEXW, MonitorFromPoint,
};
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;
use windows::core::{BOOL, PCWSTR};

/// How often values are re-read.
const POLL: Duration = Duration::from_secs(8);
/// Writes go out at most this often: about ten a second, what monitors keep up with.
const WRITE_EVERY: Duration = Duration::from_millis(100);
/// How long after the last write values are read again.
const SETTLE: Duration = Duration::from_millis(500);
/// How long after a garbled answer a monitor is asked again.
const BETWEEN_TRIES: Duration = Duration::from_millis(100);
/// How long after the monitors wake they're read: they answer nothing at first.
const AFTER_WAKE: Duration = Duration::from_secs(2);

/// How long a value waits for its monitor to be where it was listed: while the layout
/// changes it isn't, until the new list comes.
const WRITE_PATIENCE: Duration = Duration::from_secs(5);

/// The worker's messages.
enum Msg {
    Targets(Vec<DdcTarget>),
    /// Set VCP `code` of monitor `id` to `value` (raw, 0–its maximum).
    Set {
        id: String,
        code: u8,
        value: u32,
    },
    /// Windows turned the monitors on, or off.
    DisplaysOn(bool),
}

/// One monitor to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdcTarget {
    /// `MonitorKey::id()`, the key results come back under.
    pub id: String,
    /// Its make and model, for the guard ([`ddc_guard::model`]).
    pub model: String,
    /// A point inside the monitor's desktop area, to find its `HMONITOR`.
    pub point: (i32, i32),
    /// Which physical monitor of that `HMONITOR` this is: 0, or a mirror's place in its
    /// clone group (Windows doesn't say which is which; this is a best guess).
    pub index: usize,
    /// Its device path: it's opened only while it's still the one at `point`.
    pub path: String,
    /// The device paths of its clone group, its own included.
    pub group: Vec<String>,
}

pub struct Ddc {
    targets: Sender<Msg>,
    state: Arc<Published<HashMap<String, DdcState>>>,
}

impl Ddc {
    /// Starts the worker; `wake` runs when new values arrive. After [`recover`].
    pub fn start(guard: Guard, wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let state: Arc<Published<HashMap<String, DdcState>>> = Arc::default();
        let shared = std::sync::Arc::clone(&state);
        std::thread::Builder::new()
            .name("ddc".into())
            .spawn(move || run(&rx, &shared, &guard, &wake))?;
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

    /// Tells the worker, from any thread, that Windows turned the monitors on or off.
    pub fn power_listener(&self) -> impl Fn(bool) + Send + 'static {
        let tx = self.targets.clone();
        move |on| {
            let _ = tx.send(Msg::DisplaysOn(on));
        }
    }

    /// The latest values, by monitor id, if they changed since `seen` (which it updates).
    pub fn newer(&self, seen: &mut Revision) -> Option<HashMap<String, DdcState>> {
        self.state.newer(seen)
    }
}

/// What to read for each monitor. Mirrors share an `HMONITOR`; their place in the clone
/// group (by target id) picks the physical monitor.
///
/// Left out: what `off` blocks, and what mirrors it: which of an `HMONITOR`'s physical
/// monitors is which is a guess, and a wrong one would open the blocked monitor.
pub fn targets_for(monitors: &[seraphim_core::model::Monitor], off: &Off) -> Vec<DdcTarget> {
    monitors
        .iter()
        .filter_map(|m| {
            let mut group: Vec<&seraphim_core::model::Monitor> = monitors
                .iter()
                .filter(|o| o.gdi_name == m.gdi_name)
                .collect();
            if group.iter().any(|o| off.blocks(&o.key).is_some()) {
                return None;
            }
            group.sort_by_key(|o| o.target.target_id);
            Some(DdcTarget {
                id: m.key.id(),
                model: ddc_guard::model(&m.key),
                point: (m.rect.x + m.rect.w / 2, m.rect.y + m.rect.h / 2),
                index: group.iter().position(|o| o.key == m.key).unwrap_or(0),
                path: m.device_path.clone(),
                group: group.iter().map(|o| o.device_path.clone()).collect(),
            })
        })
        .collect()
}

/// Looks for a read the PC went down in, once per process and before any other call here
/// ([`ddc_guard::recover`]). `dir` is Seraphim's data folder.
pub fn recover(dir: &Path) -> Recovered {
    ddc_guard::recover(dir, clock(), &crate::os::process_running)
}

/// This process's guard, for [`leave`].
static GUARD: OnceLock<Guard> = OnceLock::new();

/// This process's guard, its file in `dir` (the first call's).
pub fn guard(dir: &Path) -> Guard {
    GUARD
        .get_or_init(|| Guard::new(dir, std::process::id()))
        .clone()
}

/// The process is about to end, or Windows to shut down: a read still going on isn't one
/// the PC went down in. From any thread; nothing's read guarded after it.
pub fn leave() {
    if let Some(g) = GUARD.get() {
        g.close();
    }
}

/// Ctrl+C, the console window closing or a shutdown: [`leave`], then what Windows does.
unsafe extern "system" fn on_console_end(_event: u32) -> BOOL {
    leave();
    BOOL(0)
}

/// Reads every target once, here and now (slow: a second or more per monitor), by
/// monitor id. Monitors that don't answer are left out. For a console program: Ctrl+C in
/// the middle leaves no note behind.
pub fn read_now(targets: &[DdcTarget], guard: &Guard) -> HashMap<String, DdcState> {
    // SAFETY: a function that lives as long as the program, safe on any thread.
    if let Err(e) = unsafe { SetConsoleCtrlHandler(Some(on_console_end), true) } {
        tracing::warn!("DDC/CI: Ctrl+C not handled: {e}");
    }
    targets
        .iter()
        .filter_map(|t| Some((t.id.clone(), read(t, &mut Memory::default(), guard)?)))
        .collect()
}

fn clock() -> Clock {
    Clock {
        unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        uptime: crate::os::uptime_secs(),
    }
}

fn run(
    rx: &Receiver<Msg>,
    state: &Published<HashMap<String, DdcState>>,
    guard: &Guard,
    wake: &dyn Fn(),
) {
    use std::time::Instant;
    let mut targets: Vec<DdcTarget> = Vec::new();
    let mut memory: HashMap<String, Memory> = HashMap::new();
    // Writes waiting to go out: the newest value per monitor and code, and since when.
    let mut pending: HashMap<(String, u8), (u32, Instant)> = HashMap::new();
    let mut last_write: Option<Instant> = None;
    let mut next_poll = Instant::now();
    // Read again once writes settle, so the shown values follow the monitor.
    let mut read_after_writes = false;
    // Whether Windows has the monitors on; asleep, they're left alone.
    let mut on = true;
    loop {
        let now = Instant::now();
        let mut next = match last_write {
            _ if !on => now + POLL,
            Some(t) if read_after_writes => t + SETTLE,
            _ => next_poll,
        };
        if !pending.is_empty() {
            next = next.min(last_write.map_or(now, |t| t + WRITE_EVERY));
        }
        let first = match rx.recv_timeout(next.saturating_duration_since(now)) {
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
                    pending.insert((id, code), (value, Instant::now()));
                }
                // Told once at the start too: already on is nothing new.
                Msg::DisplaysOn(now_on) => {
                    if now_on && !on {
                        next_poll = Instant::now() + AFTER_WAKE;
                        memory.values_mut().for_each(Memory::woke);
                    }
                    on = now_on;
                }
            }
        }
        if let Some(t) = new_targets {
            // Only the newest list matters; read it at once.
            memory.retain(|id, _| t.iter().any(|x| &x.id == id));
            targets = t;
            next_poll = Instant::now();
        }
        // Writes go out at most every WRITE_EVERY, the newest value of each.
        let now = Instant::now();
        if !pending.is_empty() && last_write.is_none_or(|t| now >= t + WRITE_EVERY) {
            for ((id, code), (value, since)) in std::mem::take(&mut pending) {
                let Some(t) = targets.iter().find(|t| t.id == id) else {
                    continue;
                };
                match write(t, code, value) {
                    Written::Taken => {
                        if let Some(m) = memory.get_mut(&id) {
                            m.sent(code, value);
                        }
                    }
                    Written::NotThere if since.elapsed() < WRITE_PATIENCE => {
                        pending.insert((id, code), (value, since));
                    }
                    Written::NotThere => {
                        tracing::warn!(code, "DDC/CI: a new value's monitor wasn't found");
                    }
                    Written::Refused => {}
                }
            }
            last_write = Some(Instant::now());
            read_after_writes = true;
            continue;
        }
        // Reads: on schedule, or once a burst of writes is over (not between writes:
        // reading every monitor is slow, and a value read mid-drag would jump back).
        let due = match last_write {
            Some(t) if read_after_writes => now >= t + SETTLE,
            _ => now >= next_poll,
        };
        if !on || !due || !pending.is_empty() {
            continue;
        }
        let after_writes = std::mem::take(&mut read_after_writes);
        let mut fresh = HashMap::new();
        for t in &targets {
            let m = memory.entry(t.id.clone()).or_default();
            if let Some(s) = read(t, m, guard) {
                fresh.insert(t.id.clone(), s);
            }
        }
        next_poll = Instant::now() + POLL;
        // After a write the app shows the new value already: when the monitor didn't
        // take it, what's read is the same as before, and still news.
        if after_writes {
            state.publish(fresh);
            wake();
        } else if state.publish_if_changed(fresh) {
            wake();
        }
    }
}

/// The device paths of the monitors showing `hmon`'s part of the desktop now. Asks
/// Windows only, not the monitors.
fn paths_at(hmon: HMONITOR) -> Vec<String> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: a MONITORINFOEXW starts with its MONITORINFO, and cbSize says it's the
    // larger one.
    if !unsafe { GetMonitorInfoW(hmon, (&raw mut info).cast()) }.as_bool() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0.. {
        let mut device = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: szDevice is a nul-terminated name, alive for the call; the
        // out-pointer's cb is set.
        let more = unsafe {
            EnumDisplayDevicesW(
                PCWSTR(info.szDevice.as_ptr()),
                i,
                &mut device,
                EDD_GET_DEVICE_INTERFACE_NAME,
            )
        };
        if !more.as_bool() {
            break;
        }
        if device.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) {
            out.push(crate::display::wide(&device.DeviceID));
        }
    }
    out
}

/// The physical monitors behind an `HMONITOR`, let go when dropped.
struct Physical(Vec<PHYSICAL_MONITOR>);

impl Physical {
    /// Those at a target's place, if it's still there ([`ddc_guard::same_place`]).
    fn of(t: &DdcTarget) -> Option<Self> {
        let p = POINT {
            x: t.point.0,
            y: t.point.1,
        };
        // SAFETY: plain Win32 call.
        let hmon = unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONULL) };
        if hmon.is_invalid() || !ddc_guard::same_place(&paths_at(hmon), &t.path, &t.group) {
            return None;
        }
        let mut n = 0u32;
        // SAFETY: out-pointer to a u32.
        unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut n) }.ok()?;
        if t.index >= n as usize {
            return None;
        }
        let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
        // SAFETY: the slice holds `n` entries, as reported.
        unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut list) }.ok()?;
        Some(Self(list))
    }

    fn handle(&self, index: usize) -> Option<HANDLE> {
        self.0.get(index).map(|p| p.hPhysicalMonitor)
    }
}

impl Drop for Physical {
    fn drop(&mut self) {
        // SAFETY: the handles came from GetPhysicalMonitorsFromHMONITOR and are let go
        // once, here.
        let _ = unsafe { DestroyPhysicalMonitors(&self.0) };
    }
}

/// The calls to one monitor.
struct Calls<'a> {
    handle: HANDLE,
    model: &'a str,
    guard: &'a Guard,
}

impl Reader for Calls<'_> {
    fn vcp(&mut self, code: u8) -> Result<Vcp, Fault> {
        let (mut current, mut max) = (0u32, 0u32);
        // SAFETY: out-pointers to u32s; the handle is a live physical monitor.
        let ok = unsafe {
            GetVCPFeatureAndVCPFeatureReply(self.handle, code, None, &mut current, Some(&mut max))
        };
        if ok == 0 {
            return Err(last_fault());
        }
        Ok(Vcp { current, max })
    }

    fn capabilities(&mut self) -> Option<String> {
        // Both calls inside the guard: the first already asks the monitor.
        let _reading = self
            .guard
            .begin(self.model, clock())
            .inspect_err(|e| {
                tracing::warn!("DDC/CI: capabilities not read, their guard can't be written: {e}");
            })
            .ok()?;
        let mut len = 0u32;
        // SAFETY: out-pointer to a u32; the handle is a live physical monitor.
        if unsafe { GetCapabilitiesStringLength(self.handle, &mut len) } == 0
            || len == 0
            || len > 65_536
        {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        // SAFETY: the buffer holds `len` bytes, as passed.
        if unsafe { CapabilitiesRequestAndCapabilitiesReply(self.handle, &mut buf) } == 0 {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }

    fn pause(&mut self) {
        std::thread::sleep(BETWEEN_TRIES);
    }
}

/// Why the `dxva2` call just before failed.
fn last_fault() -> Fault {
    // SAFETY: reads this thread's last error.
    Fault::from_code(unsafe { GetLastError() }.0)
}

fn read(t: &DdcTarget, memory: &mut Memory, guard: &Guard) -> Option<DdcState> {
    let physical = Physical::of(t)?;
    let mut calls = Calls {
        handle: physical.handle(t.index)?,
        model: &t.model,
        guard,
    };
    Some(memory.round(&mut calls))
}

/// What came of a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    Taken,
    Refused,
    /// The monitor isn't where it was listed, or left it: it took nothing.
    NotThere,
}

/// Sets one VCP value on a monitor.
fn write(t: &DdcTarget, code: u8, value: u32) -> Written {
    let Some(physical) = Physical::of(t) else {
        return Written::NotThere;
    };
    let Some(handle) = physical.handle(t.index) else {
        return Written::NotThere;
    };
    let sent = with_tries(TRIES, |again| {
        if again {
            std::thread::sleep(BETWEEN_TRIES);
        }
        // SAFETY: a live physical monitor handle, kept by `physical`.
        if unsafe { SetVCPFeature(handle, code, value) } == 0 {
            return Err(last_fault());
        }
        Ok(())
    });
    // The layout changed under the write: tried again where the monitor is then.
    if sent == Err(Fault::Gone) {
        return Written::NotThere;
    }
    if let Err(why) = sent {
        tracing::warn!(code, ?why, "DDC/CI: the monitor didn't take a new value");
        return Written::Refused;
    }
    Written::Taken
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Ddc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ddc").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' two lists must name the monitors alike, or none would be opened. Asks
    /// nothing over DDC/CI.
    #[test]
    #[ignore = "needs real displays"]
    fn every_listed_display_is_found_at_its_place() {
        let monitors = crate::display::enumerate().expect("the displays are listed");
        for t in targets_for(&monitors, &Off::default()) {
            let p = POINT {
                x: t.point.0,
                y: t.point.1,
            };
            // SAFETY: plain Win32 call.
            let found = paths_at(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONULL) });
            assert!(
                ddc_guard::same_place(&found, &t.path, &t.group),
                "{found:?} isn't {}",
                t.path
            );
        }
    }
}
