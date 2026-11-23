//! Seraphim watching its own CPU and memory use.
//!
//! A thread wakes every few seconds, reads the process's CPU time (`GetProcessTimes`)
//! and working set (`K32GetProcessMemoryInfo`), and keeps the latest [`Usage`].
//!
//! Three cheap system calls per wake; the UI is only woken when the readout would change
//! and someone shows it.
//!
//! Every reading is also logged at debug level (`RUST_LOG=seraphim_win::usage=debug`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use seraphim_core::usage::{Sample, Usage};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetCurrentProcess, GetProcessTimes,
};

struct Shared {
    latest: Mutex<Option<Usage>>,
    /// Wake the UI on a change (the readout is on screen).
    notify: AtomicBool,
}

pub struct UsageMonitor {
    shared: Arc<Shared>,
    /// Dropping it ends the thread's wait at once.
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl UsageMonitor {
    /// Starts sampling every `interval`. `on_change` runs on the sampling thread when the
    /// readout changes and [`set_notify`](Self::set_notify) is on.
    pub fn start(
        interval: Duration,
        on_change: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            latest: Mutex::new(None),
            notify: AtomicBool::new(false),
        });
        let (stop, rx) = mpsc::channel::<()>();
        let worker = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("usage".into())
            .spawn(move || run(interval, &rx, &worker, &on_change))?;
        Ok(Self {
            shared,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    /// The latest reading (none until the second sample).
    pub fn latest(&self) -> Option<Usage> {
        *self.shared.latest.lock().ok()?
    }

    pub fn set_notify(&self, on: bool) {
        self.shared.notify.store(on, Ordering::Relaxed);
    }
}

impl Drop for UsageMonitor {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(interval: Duration, stop: &mpsc::Receiver<()>, shared: &Shared, on_change: &dyn Fn()) {
    // SAFETY: a plain query with no pointers.
    let cpus = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1);
    let total_ram = total_ram();
    let Some(mut before) = sample(total_ram) else {
        tracing::warn!("usage: can't read this process's times");
        return;
    };
    let mut at = Instant::now();
    while let Err(mpsc::RecvTimeoutError::Timeout) = stop.recv_timeout(interval) {
        let Some(now) = sample(total_ram) else {
            continue;
        };
        let elapsed = at.elapsed();
        at = Instant::now();
        let Some(u) = Usage::between(&before, &now, elapsed, cpus) else {
            continue;
        };
        before = now;
        tracing::debug!(
            cpu_pct = u.cpu_pct,
            ram_pct = u.ram_pct,
            working_set_mb = u.working_set / (1 << 20),
            "usage"
        );
        let changed = {
            let Ok(mut latest) = shared.latest.lock() else {
                return;
            };
            let changed = latest.is_none_or(|l| l.reads_differently(&u));
            *latest = Some(u);
            changed
        };
        if changed && shared.notify.load(Ordering::Relaxed) {
            on_change();
        }
    }
}

fn total_ram() -> u64 {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: out-pointer to a MEMORYSTATUSEX with its length set.
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => m.ullTotalPhys,
        Err(_) => 0,
    }
}

fn sample(total_ram: u64) -> Option<Sample> {
    let ft = |f: FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: the pseudo-handle of this process and four out-pointers to FILETIMEs.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .ok()?;
    let mut mem = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: out-pointer to a PROCESS_MEMORY_COUNTERS of the size given.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut mem, mem.cb) };
    let working_set = if ok.as_bool() {
        mem.WorkingSetSize as u64
    } else {
        0
    };
    // FILETIME counts 100 ns units.
    Some(Sample {
        cpu_time: Duration::from_nanos((ft(kernel) + ft(user)).saturating_mul(100)),
        working_set,
        total_ram,
    })
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for UsageMonitor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsageMonitor").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run on Windows: `cargo test -p seraphim-win -- --ignored`.
    #[test]
    #[ignore = "needs Windows"]
    fn reads_this_process() {
        let total = total_ram();
        assert!(total > 0);
        let s = sample(total).unwrap();
        assert!(s.working_set > 0);
        let (tx, rx) = mpsc::channel();
        let m = UsageMonitor::start(Duration::from_millis(100), move || {
            let _ = tx.send(());
        })
        .unwrap();
        m.set_notify(true);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let u = m.latest().unwrap();
        println!("{}", u.label());
        assert!(u.ram_pct > 0.0);
    }
}
