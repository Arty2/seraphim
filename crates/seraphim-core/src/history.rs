//! Undo history (PLAN.md §6 "History and undo"): each kept change pushes the setup from
//! before it; Undo re-applies that snapshot through the normal Apply and countdown.
//!
//! The size comes from Settings → History.
//!
//! A change applied but not kept yet is written here first ([`History::begin`]): if
//! Seraphim ends before the answer, the next start finds the setup to go back to.

use std::collections::VecDeque;
use std::io;
use std::path::Path;

use crate::staging::MonitorSetup;

/// `seraphim.history.toml`'s format version.
pub const SCHEMA_VERSION: u32 = 1;

/// One kept change: when, what, and the setup from before it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// Seconds since the Unix epoch.
    pub when: u64,
    /// "Display 2 → Portrait", for the History list.
    pub description: String,
    /// The setup before the change.
    pub before: Vec<MonitorSetup>,
}

/// Kept changes, newest first, up to a maximum.
#[derive(Debug, Clone, Default)]
pub struct History {
    entries: VecDeque<Entry>,
    /// Applied, waiting for Keep or Revert.
    unconfirmed: Option<Entry>,
    max: usize,
    /// Set when the file on disk must not be replaced (see `load`).
    read_only: bool,
}

impl History {
    /// An empty history keeping at most `max` entries.
    pub fn new(max: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            unconfirmed: None,
            max,
            read_only: false,
        }
    }

    /// Adds the newest entry, dropping the oldest beyond the limit (0 keeps none).
    pub fn push(&mut self, e: Entry) {
        if self.max == 0 {
            return;
        }
        self.entries.push_front(e);
        self.entries.truncate(self.max);
    }

    /// Notes a change about to be applied. Save before applying it. One still waiting
    /// couldn't be reverted: it stays in place, so its earlier setup goes into the list.
    pub fn begin(&mut self, e: Entry) {
        self.keep();
        self.unconfirmed = Some(e);
    }

    /// The change being applied was kept: it becomes the newest entry.
    pub fn keep(&mut self) {
        if let Some(e) = self.unconfirmed.take() {
            self.push(e);
        }
    }

    /// Takes the change that was never kept: reverted, not applied after all, or (at
    /// start) left by a run that ended before the answer.
    pub fn take_unconfirmed(&mut self) -> Option<Entry> {
        self.unconfirmed.take()
    }

    /// Takes the newest entry, for Undo.
    pub fn pop(&mut self) -> Option<Entry> {
        self.entries.pop_front()
    }

    /// Changes the limit, dropping the oldest entries beyond it.
    pub fn set_max(&mut self, max: usize) {
        self.max = max;
        self.entries.truncate(max);
    }

    /// Newest first.
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Forgets every entry (not a change still waiting for Keep or Revert).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Reads `seraphim.history.toml`. A missing file gives an empty history. A file that isn't
    /// valid, or that a newer Seraphim wrote, is renamed to `seraphim.history.toml.bad` first so
    /// nothing is lost; if that rename fails, the history isn't saved this session.
    pub fn load(path: &Path, max: usize) -> Loaded {
        let mut history = Self::new(max);
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Loaded {
                    history,
                    problem: None,
                };
            }
            Err(e) => {
                history.read_only = true;
                return Loaded {
                    history,
                    problem: Some(format!("unreadable ({e}); not saved this session")),
                };
            }
        };
        let why = match crate::tomlfile::from_str::<File>(&text) {
            Ok(f) if f.schema_version <= SCHEMA_VERSION => {
                history.unconfirmed = f.unconfirmed;
                history.entries = f.entries.into();
                history.entries.truncate(max);
                return Loaded {
                    history,
                    problem: None,
                };
            }
            Ok(f) => format!("from a newer Seraphim (schema {})", f.schema_version),
            Err(e) => format!("not valid ({e})"),
        };
        let bad = crate::settings::aside_path(path, "bad");
        let problem = match std::fs::rename(path, &bad) {
            Ok(()) => format!("{why}; moved to {}", bad.display()),
            Err(e) => {
                history.read_only = true;
                format!("{why}; couldn't move it aside ({e}); not saved this session")
            }
        };
        Loaded {
            history,
            problem: Some(problem),
        }
    }

    /// Writes `seraphim.history.toml` atomically, or removes it when empty. Does nothing when the
    /// file on disk couldn't be read or moved aside (see `load`).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if self.read_only {
            return Ok(());
        }
        if self.entries.is_empty() && self.unconfirmed.is_none() {
            return match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let file = FileRef {
            schema_version: SCHEMA_VERSION,
            unconfirmed: self.unconfirmed.as_ref(),
            entries: self.entries.iter().collect(),
        };
        let text = crate::tomlfile::to_string(&file).map_err(io::Error::other)?;
        crate::settings::write_atomic(path, text.as_bytes())
    }
}

/// What `History::load` found.
#[derive(Debug)]
pub struct Loaded {
    pub history: History,
    /// Why the file on disk wasn't used, for the log.
    pub problem: Option<String>,
}

/// `seraphim.history.toml` on disk.
#[derive(serde::Deserialize)]
struct File {
    schema_version: u32,
    #[serde(default)]
    unconfirmed: Option<Entry>,
    entries: Vec<Entry>,
}

#[derive(serde::Serialize)]
struct FileRef<'a> {
    schema_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    unconfirmed: Option<&'a Entry>,
    entries: Vec<&'a Entry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u64) -> Entry {
        Entry {
            when: n,
            description: n.to_string(),
            before: Vec::new(),
        }
    }

    #[test]
    fn keeps_the_newest_up_to_max() {
        let mut h = History::new(2);
        for n in 1..=3 {
            h.push(e(n));
        }
        assert_eq!(h.iter().map(|x| x.when).collect::<Vec<_>>(), vec![3, 2]);
        assert_eq!(h.pop().unwrap().when, 3);
        h.set_max(0);
        assert!(h.is_empty());
        h.push(e(9));
        assert!(h.is_empty(), "max 0 keeps nothing");
    }

    #[test]
    fn saves_and_loads() {
        let path =
            std::env::temp_dir().join(format!("seraphim-history-{}.toml", std::process::id()));
        let mut h = History::new(5);
        h.push(e(1));
        h.push(e(2));
        h.save(&path).unwrap();
        let back = History::load(&path, 1).history;
        assert_eq!(back.iter().map(|x| x.when).collect::<Vec<_>>(), vec![2]);
        h.clear();
        h.save(&path).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn an_unconfirmed_change_outlives_the_run() {
        let dir = temp("history-unconfirmed");
        let path = dir.join("seraphim.history.toml");
        // Even with a history that keeps nothing.
        let mut h = History::new(0);
        h.begin(e(7));
        h.clear();
        h.save(&path).unwrap();
        let mut back = History::load(&path, 0).history;
        assert!(back.is_empty(), "not in the list until it's kept");
        assert_eq!(back.take_unconfirmed(), Some(e(7)));
        back.save(&path).unwrap();
        assert!(!path.exists());

        let mut h = History::new(5);
        h.push(e(1));
        h.begin(e(2));
        h.keep();
        h.save(&path).unwrap();
        let mut back = History::load(&path, 5).history;
        assert_eq!(back.iter().map(|x| x.when).collect::<Vec<_>>(), vec![2, 1]);
        assert_eq!(back.take_unconfirmed(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_change_keeps_one_that_couldnt_be_reverted() {
        let mut h = History::new(5);
        h.begin(e(1));
        // Windows refused the revert, and another change is applied.
        h.begin(e(2));
        assert_eq!(h.take_unconfirmed(), Some(e(2)));
        assert_eq!(h.pop(), Some(e(1)), "the setup from before both");
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("seraphim-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_a_versioned_file() {
        let dir = temp("history-version");
        let path = dir.join("seraphim.history.toml");
        let mut h = History::new(5);
        h.push(e(1));
        h.save(&path).unwrap();
        let v: toml::Table = std::fs::read_to_string(&path).unwrap().parse().unwrap();
        assert_eq!(
            v["schema_version"].as_integer(),
            Some(i64::from(SCHEMA_VERSION))
        );
        assert_eq!(v["entries"][0]["when"].as_integer(), Some(1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn newer_or_broken_file_is_moved_aside_not_overwritten() {
        for (name, text) in [
            ("newer", "schema_version = 9\nentries = []\nmore = 1\n"),
            ("broken", "[{"),
        ] {
            let dir = temp(&format!("history-{name}"));
            let path = dir.join("seraphim.history.toml");
            std::fs::write(&path, text).unwrap();
            let loaded = History::load(&path, 5);
            assert!(loaded.history.is_empty());
            assert!(loaded.problem.is_some(), "{name}");
            let bad = dir.join("seraphim.history.toml.bad");
            assert_eq!(std::fs::read_to_string(&bad).unwrap(), text, "{name}");
            assert!(!path.exists());

            let mut h = loaded.history;
            h.push(e(1));
            h.save(&path).unwrap();
            assert!(path.exists(), "saving after the move is fine");
            assert_eq!(std::fs::read_to_string(&bad).unwrap(), text);
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
