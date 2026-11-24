//! Adaptive preview frame rate: a still screen is captured less often.
//!
//! Capture reports which parts of a screen changed; a screen where nothing has changed
//! for a while drops its rate step by step, and goes back to the full rate at the first
//! change. The steps are few, so the capture set isn't resent every frame.

use std::time::Duration;

/// How long a screen stays at its full rate after its last change: covers pauses in
/// typing or scrolling.
const FULL_FOR: Duration = Duration::from_secs(1);
/// The slowest a still screen is captured, ms (4 fps): a change still shows within a
/// quarter of a second, and that first change brings the full rate back.
pub const STILL_INTERVAL_MS: u32 = 250;

/// The capture interval for a screen last changed `still_for` ago, when its full rate is
/// one frame every `base_ms`.
///
/// Full rate for a second after a change, then the interval doubles each further second
/// up to [`STILL_INTERVAL_MS`] (never faster than `base_ms`, so a slow setting stays slow).
pub fn adaptive_interval(base_ms: u32, still_for: Duration) -> u32 {
    let Some(extra) = still_for.checked_sub(FULL_FOR) else {
        return base_ms;
    };
    let doublings = (extra.as_secs() + 1).min(8) as u32;
    base_ms
        .saturating_mul(1 << doublings)
        .min(STILL_INTERVAL_MS)
        .max(base_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_rate_right_after_a_change() {
        assert_eq!(adaptive_interval(33, Duration::ZERO), 33);
        assert_eq!(adaptive_interval(33, Duration::from_millis(900)), 33);
    }

    #[test]
    fn slows_step_by_step_then_holds() {
        let at = |s: u64| adaptive_interval(33, Duration::from_secs(s));
        let steps: Vec<u32> = (1..8).map(at).collect();
        assert!(steps.windows(2).all(|w| w[1] >= w[0]), "{steps:?}");
        assert!(at(1) > 33);
        assert_eq!(at(10), STILL_INTERVAL_MS);
        assert_eq!(at(3600), STILL_INTERVAL_MS);
    }

    #[test]
    fn never_faster_than_the_setting() {
        assert_eq!(adaptive_interval(1000, Duration::from_secs(30)), 1000);
    }
}
