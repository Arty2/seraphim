//! A value a worker thread publishes and the UI thread copies only when it has changed.
//!
//! The UI runs every frame; cloning a worker's whole state each time (a map of monitors, a
//! list of audio devices) costs more than checking a counter.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Which publication of a [`Published`] value a reader has already seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Revision(u64);

/// A value shared between one writer and its readers, with a revision counter.
///
/// The value starts at revision 0, the same as [`Revision::default`], so readers only see
/// what is published later.
#[derive(Debug, Default)]
pub struct Published<T> {
    value: Mutex<T>,
    revision: AtomicU64,
}

impl<T> Published<T> {
    /// A shared value starting at `value`, at revision 0.
    pub fn new(value: T) -> Self {
        Self {
            value: Mutex::new(value),
            revision: AtomicU64::new(0),
        }
    }

    /// Replaces the value, as a new revision even if it's equal.
    pub fn publish(&self, value: T) {
        let mut current = self.lock();
        *current = value;
        // Bumped under the lock, so a reader that sees this revision also sees the value.
        self.revision.fetch_add(1, Ordering::Release);
    }

    /// Replaces the value if it differs from the current one; returns whether it did.
    pub fn publish_if_changed(&self, value: T) -> bool
    where
        T: PartialEq,
    {
        let mut current = self.lock();
        if *current == value {
            return false;
        }
        *current = value;
        // Bumped under the lock, so a reader that sees this revision also sees the value.
        self.revision.fetch_add(1, Ordering::Release);
        true
    }

    /// A copy of the value if it was published after `seen`, which it then updates.
    pub fn newer(&self, seen: &mut Revision) -> Option<T>
    where
        T: Clone,
    {
        if self.revision.load(Ordering::Acquire) == seen.0 {
            return None;
        }
        let current = self.lock();
        *seen = Revision(self.revision.load(Ordering::Acquire));
        Some(current.clone())
    }

    /// The value, even if a writer panicked while holding it (it's replaced whole, so it
    /// is never half-written).
    fn lock(&self) -> MutexGuard<'_, T> {
        self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_see_each_change_once() {
        let p = Published::new(0);
        let mut seen = Revision::default();
        assert_eq!(p.newer(&mut seen), None, "the starting value isn't news");
        assert!(p.publish_if_changed(5));
        assert_eq!(p.newer(&mut seen), Some(5));
        assert_eq!(p.newer(&mut seen), None, "already seen");
    }

    #[test]
    fn publish_always_counts() {
        let p = Published::new(3);
        let mut seen = Revision::default();
        p.publish(3);
        assert_eq!(p.newer(&mut seen), Some(3));
    }

    #[test]
    fn an_equal_value_is_not_a_change() {
        let p = Published::new(vec![1, 2]);
        let mut seen = Revision::default();
        assert!(!p.publish_if_changed(vec![1, 2]));
        assert_eq!(p.newer(&mut seen), None);
    }

    #[test]
    fn a_late_reader_gets_only_the_latest() {
        let p = Published::new(0);
        assert!(p.publish_if_changed(1));
        assert!(p.publish_if_changed(2));
        let mut seen = Revision::default();
        assert_eq!(p.newer(&mut seen), Some(2));
        assert_eq!(p.newer(&mut seen), None);
    }

    #[test]
    fn readers_track_their_own_revision() {
        let p = Published::new(0);
        let (mut a, mut b) = (Revision::default(), Revision::default());
        assert!(p.publish_if_changed(1));
        assert_eq!(p.newer(&mut a), Some(1));
        assert_eq!(p.newer(&mut b), Some(1));
    }

    #[test]
    fn works_across_threads() {
        let p = std::sync::Arc::new(Published::new(0));
        let writer = std::sync::Arc::clone(&p);
        std::thread::spawn(move || {
            for v in 1..=100 {
                writer.publish_if_changed(v);
            }
        })
        .join()
        .expect("writer thread panicked");
        let mut seen = Revision::default();
        assert_eq!(p.newer(&mut seen), Some(100));
    }
}
