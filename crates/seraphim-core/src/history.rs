//! Undo history (PLAN.md §6 "History and undo"): each kept change pushes the setup from
//! before it; Undo re-applies that snapshot through the normal Apply and countdown.
//! The size comes from Settings → Safety.

use std::collections::VecDeque;

use crate::staging::MonitorSetup;

#[derive(Debug, Clone, PartialEq)]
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
}
