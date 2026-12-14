//! Click timing: a click told apart from a double-click, and a long press.
//!
//! Pure state machines fed the time (seconds) and what the pointer did each frame, so the
//! timing is tested without a UI or sleeping. The app keeps one per button.

/// A click told apart from a double-click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clicks {
    Single,
    Double,
}

/// How long past the double-click time a waiting single click may still act; later, it's
/// dropped (whatever it was for has moved on).
pub const CLICK_STALE_SECS: f64 = 0.5;

/// A click or a double-click, never both: a single click is reported once the
/// double-click time has passed without a second.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClickTimer {
    /// When a click came that may still become a double-click.
    pending: Option<f64>,
}

/// What a frame of [`ClickTimer::step`] found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClickStep {
    pub clicks: Option<Clicks>,
    /// Seconds until a waiting click is due: look again then.
    pub due_in: Option<f64>,
}

impl ClickTimer {
    /// One frame at `now`: whether the button was clicked or double-clicked in it, and
    /// the longest gap that still makes a double-click (`wait`).
    pub fn step(&mut self, now: f64, clicked: bool, double: bool, wait: f64) -> ClickStep {
        let none = ClickStep {
            clicks: None,
            due_in: None,
        };
        if double {
            self.pending = None;
            return ClickStep {
                clicks: Some(Clicks::Double),
                due_in: None,
            };
        }
        if clicked {
            self.pending = Some(now);
        }
        match self.pending {
            // Not looked at while it was due (the pointer went elsewhere): too late.
            Some(at) if now - at > wait + CLICK_STALE_SECS => {
                self.pending = None;
                none
            }
            Some(at) if now - at >= wait => {
                self.pending = None;
                ClickStep {
                    clicks: Some(Clicks::Single),
                    due_in: None,
                }
            }
            Some(at) => ClickStep {
                clicks: None,
                due_in: Some(wait - (now - at)),
            },
            None => none,
        }
    }

    /// Whether nothing waits (the timer can be dropped).
    pub fn is_idle(&self) -> bool {
        self.pending.is_none()
    }
}

/// A press held long enough to count as a long press, reported once per press.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HoldTimer {
    /// When the press started, and whether it already fired.
    press: Option<(f64, bool)>,
}

/// What a frame of [`HoldTimer::step`] found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoldStep {
    /// The press just became a long press.
    pub fire: bool,
    /// How far towards a long press, 0–1, while held and not yet fired (a ring fills).
    pub progress: Option<f32>,
}

impl HoldTimer {
    /// One frame at `now`: whether the pointer is down on the button, and how long a
    /// long press lasts (`need`, seconds).
    pub fn step(&mut self, now: f64, down: bool, need: f64) -> HoldStep {
        if !down {
            self.press = None;
            return HoldStep {
                fire: false,
                progress: None,
            };
        }
        let (start, fired) = self.press.unwrap_or((now, false));
        let held = now - start;
        let fire = !fired && held >= need;
        self.press = Some((start, fired || fire));
        HoldStep {
            fire,
            progress: (!fired && !fire).then(|| (held / need).clamp(0.0, 1.0) as f32),
        }
    }

    /// Whether no press is going on (the timer can be dropped).
    pub fn is_idle(&self) -> bool {
        self.press.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: f64 = 0.3;

    #[test]
    fn a_single_click_waits_out_the_double_click_time() {
        let mut c = ClickTimer::default();
        let s = c.step(1.0, true, false, WAIT);
        assert_eq!(s.clicks, None);
        assert!(s.due_in.is_some_and(|d| (d - WAIT).abs() < 1e-9));
        assert_eq!(c.step(1.2, false, false, WAIT).clicks, None);
        assert_eq!(c.step(1.3, false, false, WAIT).clicks, Some(Clicks::Single));
        assert!(c.is_idle(), "reported once");
        assert_eq!(c.step(1.4, false, false, WAIT).clicks, None);
    }

    #[test]
    fn a_double_click_is_never_also_a_single() {
        let mut c = ClickTimer::default();
        c.step(1.0, true, false, WAIT);
        // egui reports the second click as both a click and a double-click.
        assert_eq!(c.step(1.2, true, true, WAIT).clicks, Some(Clicks::Double));
        for t in [1.3, 1.6, 2.0] {
            assert_eq!(c.step(t, false, false, WAIT).clicks, None);
        }
    }

    #[test]
    fn a_click_looked_at_too_late_is_dropped() {
        let mut c = ClickTimer::default();
        c.step(1.0, true, false, WAIT);
        // No frame for this button until long after (the pointer went elsewhere).
        assert_eq!(
            c.step(1.0 + WAIT + CLICK_STALE_SECS + 0.1, false, false, WAIT)
                .clicks,
            None
        );
        assert!(c.is_idle());
    }

    #[test]
    fn a_hold_fires_once_after_the_time() {
        let need = 0.6;
        let mut h = HoldTimer::default();
        let s = h.step(1.0, true, need);
        assert!(!s.fire && s.progress == Some(0.0));
        let s = h.step(1.3, true, need);
        assert!(!s.fire && s.progress.is_some_and(|p| (p - 0.5).abs() < 1e-6));
        let s = h.step(1.6, true, need);
        assert!(s.fire && s.progress.is_none());
        assert!(!h.step(2.5, true, need).fire, "once per press");
        // Let go, then a short press: nothing.
        assert!(!h.step(2.6, false, need).fire);
        assert!(h.is_idle());
        h.step(3.0, true, need);
        assert!(!h.step(3.2, false, need).fire);
        // A new long press fires again.
        h.step(4.0, true, need);
        assert!(h.step(4.7, true, need).fire);
    }
}
