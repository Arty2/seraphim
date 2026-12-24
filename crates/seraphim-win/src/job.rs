//! Programs Seraphim starts that must not outlive it: they end when its process does, a
//! crash included.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;
use std::sync::OnceLock;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::core::PCWSTR;

/// A Windows job object: when its last handle closes, Windows ends every process in it.
struct Job(OwnedHandle);

impl Job {
    fn new() -> windows::core::Result<Self> {
        let limits = {
            let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            l
        };
        // SAFETY: an unnamed job whose handle nothing else owns; `limits` is the structure
        // this information class takes, its size beside it.
        unsafe {
            let job = Self(OwnedHandle::from_raw_handle(
                CreateJobObjectW(None, PCWSTR::null())?.0,
            ));
            SetInformationJobObject(
                job.handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )?;
            Ok(job)
        }
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }

    fn take(&self, child: &Child) -> windows::core::Result<()> {
        // SAFETY: both handles are open for the call.
        unsafe { AssignProcessToJobObject(self.handle(), HANDLE(child.as_raw_handle())) }
    }
}

/// Ends `child`, and what it starts from now on, when Seraphim's process ends.
///
/// # Errors
///
/// When Windows refuses: the child then ends as it would without this.
pub(crate) fn end_with_seraphim(child: &Child) -> windows::core::Result<()> {
    /// Kept open for the process's life: Windows closes it, however the process ends.
    static JOB: OnceLock<Job> = OnceLock::new();
    let job = match JOB.get() {
        Some(j) => j,
        None => {
            let made = Job::new()?;
            JOB.get_or_init(|| made)
        }
    };
    job.take(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_child_ends_when_its_job_closes() {
        // Runs for about 30 s unless ended.
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let job = Job::new().unwrap();
        job.take(&child).unwrap();
        assert!(child.try_wait().unwrap().is_none(), "still running");
        drop(job);
        let until = Instant::now() + Duration::from_secs(10);
        let ended = loop {
            if child.try_wait().unwrap().is_some() {
                break true;
            }
            if Instant::now() >= until {
                break false;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let _ = child.kill();
        let _ = child.wait();
        assert!(ended);
    }
}
