//! Undo history (PLAN.md §6 "History and undo"): each kept change pushes the setup from
//! before it; Undo re-applies that snapshot through the normal Apply and countdown.
//! The size comes from Settings → Safety.

use std::collections::VecDeque;
use std::io;
use std::path::Path;

use crate::staging::MonitorSetup;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// Seconds since the Unix epoch.
    pub when: u64,
    /// "Display 2 → Portrait", for the History list.
    pub description: String,
    /// The setup before the change.
    pub before: Vec<MonitorSetup>,
}

#[derive(Debug, Clone, Default)]
pub struct History {
    entries: VecDeque<Entry>,
    max: usize,
}

impl History {
    pub fn new(max: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            max,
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

    /// Takes the newest entry, for Undo.
    pub fn pop(&mut self) -> Option<Entry> {
        self.entries.pop_front()
    }

    pub fn set_max(&mut self, max: usize) {
        self.max = max;
        self.entries.truncate(max);
    }

    /// Newest first.
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Reads `history.json`; a missing or unreadable file gives an empty history (it's
    /// only a convenience, never worth failing over).
    pub fn load(path: &Path, max: usize) -> Self {
        let mut h = Self::new(max);
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(list) = serde_json::from_str::<Vec<Entry>>(&text) {
                h.entries = list.into();
                h.entries.truncate(max);
            }
        }
        h
    }

    /// Writes `history.json` atomically, or removes it when empty.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if self.entries.is_empty() {
            return match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let list: Vec<&Entry> = self.entries.iter().collect();
        let text = serde_json::to_string_pretty(&list).map_err(io::Error::other)?;
        crate::settings::write_atomic(path, text.as_bytes())
    }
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
            std::env::temp_dir().join(format!("seraphim-history-{}.json", std::process::id()));
        let mut h = History::new(5);
        h.push(e(1));
        h.push(e(2));
        h.save(&path).unwrap();
        let back = History::load(&path, 1);
        assert_eq!(back.iter().map(|x| x.when).collect::<Vec<_>>(), vec![2]);
        h.clear();
        h.save(&path).unwrap();
        assert!(!path.exists());
    }
}
