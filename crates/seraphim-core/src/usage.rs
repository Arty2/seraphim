//! Seraphim's own resource use: CPU % from two samples of the process's CPU time, and
//! RAM % from its working set. Pure maths; the sampling lives in `seraphim-win/usage.rs`.

use std::time::Duration;

/// One reading of the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// Kernel + user CPU time used so far, all threads.
    pub cpu_time: Duration,
    /// Physical memory in use by the process (working set), bytes.
    pub working_set: u64,
    /// Physical memory of the PC, bytes.
    pub total_ram: u64,
}

/// What the readout shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    /// Share of the whole CPU (all logical processors), 0–100.
    pub cpu_pct: f32,
    /// Share of the PC's physical memory, 0–100.
    pub ram_pct: f32,
    pub working_set: u64,
}

impl Usage {
    /// From two samples `elapsed` apart on a PC with `cpus` logical processors. `None`
    /// when no time passed or the samples are out of order.
    pub fn between(before: &Sample, after: &Sample, elapsed: Duration, cpus: u32) -> Option<Self> {
        let busy = after.cpu_time.checked_sub(before.cpu_time)?;
        let wall = elapsed.as_secs_f64() * f64::from(cpus.max(1));
        if wall <= 0.0 {
            return None;
        }
        let cpu_pct = (busy.as_secs_f64() / wall * 100.0).clamp(0.0, 100.0) as f32;
        let ram_pct = if after.total_ram == 0 {
            0.0
        } else {
            (after.working_set as f64 / after.total_ram as f64 * 100.0).clamp(0.0, 100.0) as f32
        };
        Some(Self {
            cpu_pct,
            ram_pct,
            working_set: after.working_set,
        })
    }

    /// For the Debug report and log: "CPU 0.4 % · RAM 1.2 %".
    pub fn label(&self) -> String {
        format!("CPU {:.1} % · RAM {:.1} %", self.cpu_pct, self.ram_pct)
    }

    /// The on-screen readout's numbers: always two digits ("03", "12"), so it never
    /// changes width. Rounded, and 99 at most.
    pub fn digits(&self) -> (String, String) {
        (two_digits(self.cpu_pct), two_digits(self.ram_pct))
    }

    /// The memory in use, in whole megabytes, as the toolbar shows it ("RAM 330 MB").
    pub fn megabytes(&self) -> u64 {
        self.working_set / (1 << 20)
    }

    /// Whether `other` would read differently on screen, so the UI only repaints for a
    /// change.
    pub fn reads_differently(&self, other: &Self) -> bool {
        self.digits() != other.digits() || self.megabytes() != other.megabytes()
    }
}

fn two_digits(v: f32) -> String {
    format!("{:02}", v.round().clamp(0.0, 99.0) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(cpu_ms: u64, ws: u64) -> Sample {
        Sample {
            cpu_time: Duration::from_millis(cpu_ms),
            working_set: ws,
            total_ram: 16 << 30,
        }
    }

    #[test]
    fn cpu_is_a_share_of_all_processors() {
        // 200 ms of CPU in 1 s on 8 processors = 2.5 %.
        let u = Usage::between(&s(1000, 0), &s(1200, 0), Duration::from_secs(1), 8).unwrap();
        assert!((u.cpu_pct - 2.5).abs() < 1e-4, "{}", u.cpu_pct);
        // Never above 100 % (rounding between clocks).
        let u = Usage::between(&s(0, 0), &s(9000, 0), Duration::from_secs(1), 8).unwrap();
        assert_eq!(u.cpu_pct, 100.0);
    }

    #[test]
    fn ram_is_a_share_of_physical_memory() {
        let u = Usage::between(&s(0, 0), &s(0, 160 << 20), Duration::from_secs(1), 4).unwrap();
        assert!((u.ram_pct - 0.9765625).abs() < 1e-4);
        assert_eq!(u.label(), "CPU 0.0 % · RAM 1.0 %");
        assert_eq!(u.digits(), ("00".into(), "01".into()));
        assert_eq!(u.megabytes(), 160);
    }

    #[test]
    fn bad_samples_give_nothing() {
        assert!(Usage::between(&s(100, 0), &s(50, 0), Duration::from_secs(1), 4).is_none());
        assert!(Usage::between(&s(0, 0), &s(50, 0), Duration::ZERO, 4).is_none());
    }

    #[test]
    fn labels() {
        let u = |c, r| Usage {
            cpu_pct: c,
            ram_pct: r,
            working_set: 0,
        };
        assert_eq!(u(0.43, 12.6).digits(), ("00".into(), "13".into()));
        assert_eq!(u(7.5, 100.0).digits(), ("08".into(), "99".into()));
        assert!(!u(0.41, 1.0).reads_differently(&u(0.44, 1.0)));
        assert!(u(0.4, 1.0).reads_differently(&u(0.6, 1.0)));
    }
}
