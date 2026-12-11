//! Notices a data file deleted while Seraphim runs.
//!
//! `seraphim.show.toml` or `seraphim.conf.toml` deleted is taken as a reset to defaults. A thread of
//! its own looks once a second whether each file is there; the UI thread only reads what
//! it found. A file missing at one look only may be being replaced (an editor saving by
//! rename, a sync client): it counts as gone once it's missing at [`MISSES_TO_GO`] looks
//! in a row.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

/// How often the files are looked for: soon enough for an operator deleting one, and a
/// few cheap file-system calls a second at most.
pub const EVERY: Duration = Duration::from_secs(1);

/// Looks in a row a seen file must be missing at to count as gone.
///
/// One miss may be a program replacing the file (rename away, then the new one in), not
/// a delete; more only delays noticing a real delete, by [`EVERY`] each.
pub const MISSES_TO_GO: u8 = 2;

/// Whether one file was there and has gone: there, then missing at [`MISSES_TO_GO`]
/// looks in a row, counts once; missing from the start (a first run) never does until
/// the file has been seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Presence {
    seen: bool,
    misses: u8,
}

impl Presence {
    /// Starts from whether the file is there now.
    pub fn new(exists: bool) -> Self {
        Self {
            seen: exists,
            misses: 0,
        }
    }

    /// The next look: true when the file was seen and has now been missing at
    /// [`MISSES_TO_GO`] looks in a row.
    pub fn step(&mut self, exists: bool) -> bool {
        if exists {
            self.seen = true;
            self.misses = 0;
            return false;
        }
        if !self.seen {
            return false;
        }
        self.misses += 1;
        if self.misses < MISSES_TO_GO {
            return false;
        }
        *self = Self::new(false);
        true
    }
}

/// Watches some files on a thread of its own; [`Self::take_gone`] says which went.
pub struct FileWatch {
    gone: Arc<[AtomicBool]>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for FileWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileWatch").finish_non_exhaustive()
    }
}

impl FileWatch {
    /// Starts watching `paths`; `on_gone` runs on the watching thread when one goes (to
    /// wake the UI).
    ///
    /// # Errors
    ///
    /// When the thread can't be started.
    pub fn spawn(
        paths: Vec<PathBuf>,
        every: Duration,
        on_gone: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let gone: Arc<[AtomicBool]> = paths.iter().map(|_| AtomicBool::new(false)).collect();
        let stop = Arc::new(AtomicBool::new(false));
        let mut seen: Vec<Presence> = paths
            .iter()
            .map(|p| Presence::new(p.try_exists().unwrap_or(false)))
            .collect();
        let (gone_t, stop_t) = (Arc::clone(&gone), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("file watch".into())
            .spawn(move || {
                while !stop_t.load(Ordering::Relaxed) {
                    std::thread::park_timeout(every);
                    let mut any = false;
                    for ((p, s), g) in paths.iter().zip(&mut seen).zip(gone_t.iter()) {
                        // Only "not found" is gone: a look that fails otherwise (a
                        // network or synced folder away for a moment, access denied)
                        // says nothing, or the reset would save over the file later.
                        let Ok(exists) = p.try_exists() else {
                            continue;
                        };
                        if s.step(exists) {
                            g.store(true, Ordering::Relaxed);
                            any = true;
                        }
                    }
                    if any {
                        on_gone();
                    }
                }
            })?;
        Ok(Self {
            gone,
            stop,
            thread: Some(thread),
        })
    }

    /// Which of the paths (by their place in the list) went since the last call.
    pub fn take_gone(&self) -> Vec<usize> {
        self.gone
            .iter()
            .enumerate()
            .filter(|(_, g)| g.swap(false, Ordering::Relaxed))
            .map(|(i, _)| i)
            .collect()
    }
}

impl Drop for FileWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_counts_as_gone_once_after_it_was_seen() {
        // Missing at `n` looks in a row, from a file that was there: gone at the last.
        let missing =
            |p: &mut Presence| (0..MISSES_TO_GO).map(|_| p.step(false)).collect::<Vec<_>>();
        let gone_at_last: Vec<bool> = (1..=MISSES_TO_GO).map(|i| i == MISSES_TO_GO).collect();
        let mut first_run = Presence::new(false);
        assert!(!first_run.step(false), "never there: not gone");
        assert!(!first_run.step(true), "written");
        assert_eq!(missing(&mut first_run), gone_at_last, "deleted");
        assert!(!first_run.step(false), "once");
        let mut p = Presence::new(true);
        assert!(!p.step(true));
        assert_eq!(missing(&mut p), gone_at_last);
        assert!(!p.step(true), "written again");
    }

    #[test]
    fn a_file_missing_at_one_look_only_was_replaced_not_deleted() {
        let mut p = Presence::new(true);
        for _ in 0..3 {
            assert!(!p.step(false), "renamed away");
            assert!(!p.step(true), "the new one in");
        }
    }

    #[test]
    fn the_thread_reports_a_deleted_file() {
        let dir = std::env::temp_dir().join(format!("seraphim-fw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.json"), dir.join("b.conf"));
        std::fs::write(&a, "{}").unwrap();
        std::fs::write(&b, "").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let w = FileWatch::spawn(
            vec![a.clone(), b.clone()],
            Duration::from_millis(10),
            move || {
                let _ = tx.send(());
            },
        )
        .unwrap();
        assert!(w.take_gone().is_empty());
        std::fs::remove_file(&b).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).expect("woken");
        assert_eq!(w.take_gone(), [1]);
        assert!(w.take_gone().is_empty(), "taken");
        drop(w);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
