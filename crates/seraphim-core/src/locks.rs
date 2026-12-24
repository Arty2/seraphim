//! Taking a lock another thread may have panicked with: one way for the whole app.

use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};

/// Takes the lock, also after a thread panicked while holding it.
///
/// The values behind Seraphim's locks are replaced whole or stay usable half-changed, so
/// carrying on beats skipping the work without a word.
pub fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the lock if no thread holds it now, also after one panicked with it.
pub fn try_lock<T: ?Sized>(m: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    match m.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_outlives_a_panic_while_held() {
        let m = Mutex::new(1);
        std::thread::scope(|s| {
            let held = s.spawn(|| {
                let _held = m.lock().unwrap();
                panic!("on purpose");
            });
            assert!(held.join().is_err());
        });
        assert!(m.is_poisoned());
        *lock(&m) += 1;
        assert_eq!(try_lock(&m).map(|v| *v), Some(2));
        let _held = lock(&m);
        assert!(try_lock(&m).is_none(), "held now");
    }
}
