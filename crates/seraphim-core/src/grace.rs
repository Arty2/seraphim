//! Displays that have just disconnected keep their place for a while.
//!
//! A cable knocked out by accident then doesn't rearrange the layout. Every disconnect and
//! reconnect is remembered with its time for the Debug report.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::model::{Monitor, MonitorKey, follow};

/// Changes kept for the Debug report: enough to show a flaky cable, small to copy.
const LOG_SIZE: usize = 50;

/// A disconnected display whose delay hasn't passed.
#[derive(Debug, Clone)]
struct Held {
    monitor: Monitor,
    until: Instant,
}

/// One display coming or going, without anything personal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Seconds since 1970, UTC.
    pub at: u64,
    pub connected: bool,
    /// Windows' display number.
    pub number: u32,
}

/// The displays held in place, and the log of disconnects and reconnects.
#[derive(Debug, Clone, Default)]
pub struct Grace {
    held: Vec<Held>,
    /// While any is held: how far each connected display is drawn from where Windows has
    /// it now, so it stays where it was too ([`Self::displaced`]).
    displaced: Vec<(MonitorKey, (i32, i32))>,
    log: VecDeque<Event>,
}

impl Grace {
    /// Takes a new reading of the displays: those gone since `previous` are held for
    /// `delay` (not at all when it's zero), and those back are let go.
    ///
    /// One whose key only gained or lost its port (an identical display arrived or left)
    /// is still here ([`follow`]).
    ///
    /// Held ones move with the others, so they stay beside them if Windows shifts the
    /// desktop (the primary leaving moves every remaining display).
    pub fn update(
        &mut self,
        previous: &[Monitor],
        current: &[Monitor],
        delay: Duration,
        now: Instant,
        unix_secs: u64,
    ) {
        let here = |list: &[Monitor], k: &MonitorKey| list.iter().any(|m| &m.key == k);
        // (Key before, key now.)
        let mut renamed: Vec<(&MonitorKey, &MonitorKey)> = Vec::new();
        // On the same output first: of two with one serial, the one still here must not be
        // taken for the one that left, whose place it may have now.
        for same_output in [true, false] {
            for p in previous.iter().filter(|p| !here(current, &p.key)) {
                if !renamed.iter().any(|(was, _)| *was == &p.key)
                    && let Some(c) = follow(p, current)
                    && (!same_output || c.gdi_name == p.gdi_name)
                    && !here(previous, &c.key)
                    && !renamed.iter().any(|(_, now)| *now == &c.key)
                {
                    renamed.push((&p.key, &c.key));
                }
            }
        }
        let now_called = |k: &MonitorKey| {
            let now = renamed.iter().find(|(was, _)| *was == k);
            now.map_or_else(|| k.clone(), |(_, now)| (*now).clone())
        };
        let came = |m: &&Monitor| {
            !here(previous, &m.key) && !renamed.iter().any(|(_, now)| *now == &m.key)
        };
        let left =
            |p: &&Monitor| !here(current, &p.key) && !renamed.iter().any(|(was, _)| *was == &p.key);
        for m in current.iter().filter(came) {
            self.note(unix_secs, true, m.number);
        }
        let shift = previous
            .iter()
            .filter(|p| p.mirror_of.is_none())
            .filter_map(|p| {
                let key = now_called(&p.key);
                let c = current
                    .iter()
                    .find(|c| c.key == key && c.mirror_of.is_none())?;
                Some((p.primary, (c.rect.x - p.rect.x, c.rect.y - p.rect.y)))
            })
            .max_by_key(|(primary, _)| *primary)
            .map_or((0, 0), |(_, d)| d);
        // Where each display was drawn, moved with the desktop.
        let drawn: Vec<(MonitorKey, (i32, i32))> = previous
            .iter()
            .map(|p| (now_called(&p.key), p.rect, self.displaced(&p.key)))
            .chain(
                self.held
                    .iter()
                    .map(|h| (h.monitor.key.clone(), h.monitor.rect, (0, 0))),
            )
            .map(|(k, r, (dx, dy))| (k, (r.x + dx + shift.0, r.y + dy + shift.1)))
            .collect();
        let displaced_before = std::mem::take(&mut self.displaced);
        self.held.retain(|h| !here(current, &h.monitor.key));
        for h in &mut self.held {
            h.monitor.rect.x += shift.0;
            h.monitor.rect.y += shift.1;
        }
        for p in previous.iter().filter(left) {
            self.note(unix_secs, false, p.number);
            // A duplicate shares its source's place: nothing of its own to keep.
            if delay.is_zero() || p.mirror_of.is_some() {
                continue;
            }
            let mut monitor = p.clone();
            let (dx, dy) = displaced_before
                .iter()
                .find(|(k, _)| k == &p.key)
                .map_or((0, 0), |(_, d)| *d);
            monitor.rect.x += dx + shift.0;
            monitor.rect.y += dy + shift.1;
            monitor.primary = false;
            self.held.push(Held {
                monitor,
                until: now + delay,
            });
        }
        if self.held.is_empty() {
            return;
        }
        self.displaced = current
            .iter()
            .filter(|c| c.mirror_of.is_none())
            .filter_map(|c| {
                let (_, (x, y)) = drawn.iter().find(|(k, _)| k == &c.key)?;
                Some((c.key.clone(), (x - c.rect.x, y - c.rect.y)))
            })
            .filter(|(_, d)| *d != (0, 0))
            .collect();
    }

    /// How far display `key` is drawn from where Windows has it now, pixels.
    ///
    /// Windows closes the gap a disconnected display leaves at once; the others stay where
    /// they were until it's let go, not over its place.
    pub fn displaced(&self, key: &MonitorKey) -> (i32, i32) {
        self.displaced
            .iter()
            .find(|(k, _)| k == key)
            .map_or((0, 0), |(_, d)| *d)
    }

    /// Lets go of those whose delay has passed; whether any were.
    pub fn release(&mut self, now: Instant) -> bool {
        let before = self.held.len();
        self.held.retain(|h| h.until > now);
        if self.held.is_empty() {
            self.displaced.clear();
        }
        self.held.len() != before
    }

    /// The displays held, each where it was.
    pub fn held(&self) -> impl ExactSizeIterator<Item = &Monitor> {
        self.held.iter().map(|h| &h.monitor)
    }

    /// When the next one is let go.
    pub fn next_release(&self) -> Option<Instant> {
        self.held.iter().map(|h| h.until).min()
    }

    /// The disconnects and reconnects, oldest first.
    pub fn log(&self) -> impl ExactSizeIterator<Item = &Event> {
        self.log.iter()
    }

    fn note(&mut self, at: u64, connected: bool, number: u32) {
        if self.log.len() == LOG_SIZE {
            self.log.pop_front();
        }
        self.log.push_back(Event {
            at,
            connected,
            number,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELAY: Duration = Duration::from_secs(3);

    fn gone_primary() -> (Vec<Monitor>, Vec<Monitor>) {
        let before = crate::demo::monitors();
        let mut after = before.clone();
        let gone = after
            .iter()
            .position(|m| m.primary)
            .expect("demo has a primary");
        after.remove(gone);
        // Windows moves the desktop so the new primary sits at 0, 0.
        for m in &mut after {
            m.rect.x += 100;
        }
        after[0].primary = true;
        (before, after)
    }

    #[test]
    fn holds_until_the_delay_passes_and_moves_with_the_rest() {
        let (before, after) = gone_primary();
        let gone = before.iter().find(|m| m.primary).expect("primary").clone();
        let now = Instant::now();
        let mut g = Grace::default();
        g.update(&before, &after, DELAY, now, 0);
        let held = g.held().next().expect("held");
        assert_eq!(held.key, gone.key);
        assert_eq!(held.rect.x, gone.rect.x + 100);
        assert!(!g.release(now + Duration::from_secs(2)));
        assert_eq!(g.next_release(), Some(now + DELAY));
        assert!(g.release(now + DELAY));
        assert_eq!(g.held().len(), 0);
    }

    /// Three side by side, the primary first; the middle one goes, and Windows moves the
    /// last beside the first.
    #[test]
    fn the_others_stay_put_when_windows_closes_the_gap() {
        let mut before: Vec<Monitor> = crate::demo::monitors().into_iter().take(3).collect();
        for (i, m) in before.iter_mut().enumerate() {
            m.rect = crate::model::IRect::new(i as i32 * 1920, 0, 1920, 1080);
            m.primary = i == 0;
            m.mirror_of = None;
        }
        let mut after = vec![before[0].clone(), before[2].clone()];
        after[1].rect.x = 1920;
        let now = Instant::now();
        let mut g = Grace::default();
        g.update(&before, &after, DELAY, now, 0);
        assert_eq!(g.held().next().map(|m| m.rect.x), Some(1920));
        assert_eq!(g.displaced(&after[0].key), (0, 0));
        assert_eq!(g.displaced(&after[1].key), (1920, 0));
        // Another reading meanwhile (a rate changed, say) keeps them there.
        g.update(&after, &after, DELAY, now, 1);
        assert_eq!(g.displaced(&after[1].key), (1920, 0));
        let mut let_go = g.clone();
        assert!(let_go.release(now + DELAY));
        assert_eq!(let_go.displaced(&after[1].key), (0, 0));
        // Back in time: each where Windows has it.
        g.update(&after, &before, DELAY, now, 2);
        assert_eq!(g.displaced(&after[1].key), (0, 0));
    }

    #[test]
    fn a_reconnect_lets_go_and_is_logged() {
        let (before, after) = gone_primary();
        let now = Instant::now();
        let mut g = Grace::default();
        g.update(&before, &after, DELAY, now, 10);
        g.update(&after, &before, DELAY, now + Duration::from_secs(1), 11);
        assert_eq!(g.held().len(), 0);
        let log: Vec<_> = g.log().map(|e| (e.at, e.connected)).collect();
        assert_eq!(log, [(10, false), (11, true)]);
    }

    #[test]
    fn an_identical_display_arriving_holds_nothing() {
        let before = crate::demo::monitors();
        let mut after = before.clone();
        // Both keys get their port added.
        let mut twin = after[0].clone();
        after[0].key.device_path = Some("port 1".into());
        twin.key.device_path = Some("port 2".into());
        twin.gdi_name = "twin".into();
        twin.number = 99;
        after.push(twin);
        let mut g = Grace::default();
        g.update(&before, &after, DELAY, Instant::now(), 0);
        assert_eq!(g.held().len(), 0);
        let log: Vec<_> = g.log().map(|e| (e.number, e.connected)).collect();
        assert_eq!(log, [(99, true)]);
    }

    /// Identical displays with one serial between them are told apart by port, until one
    /// is left.
    #[test]
    fn unplugging_one_of_two_identical_displays_holds_that_one() {
        let mut before: Vec<Monitor> = crate::demo::monitors().into_iter().take(3).collect();
        before[2].key = before[1].key.clone();
        for (i, m) in before.iter_mut().enumerate() {
            m.rect = crate::model::IRect::new(i as i32 * 1920, 0, 1920, 1080);
            m.primary = i == 0;
            m.mirror_of = None;
            m.device_path = format!("port {i}");
        }
        let shared = before[1].key.clone();
        crate::model::disambiguate_keys(&mut before);
        assert_ne!(before[1].key, before[2].key);
        for gone in [1, 2] {
            let mut after = before.clone();
            after.remove(gone);
            // The last beside the first, whichever it is.
            after[1].rect.x = 1920;
            after[1].key = shared.clone();
            let mut g = Grace::default();
            g.update(&before, &after, DELAY, Instant::now(), 0);
            let held: Vec<_> = g.held().map(|m| (m.number, m.rect.x)).collect();
            assert_eq!(held, [(before[gone].number, before[gone].rect.x)]);
            assert_eq!(g.log().next().map(|e| e.number), Some(before[gone].number));
            // The other stays where it was.
            let kept = before[3 - gone].rect.x;
            assert_eq!(g.displaced(&after[1].key), (kept - 1920, 0));
        }
    }

    #[test]
    fn no_delay_holds_nothing() {
        let (before, after) = gone_primary();
        let mut g = Grace::default();
        g.update(&before, &after, Duration::ZERO, Instant::now(), 0);
        assert_eq!(g.held().len(), 0);
        assert_eq!(g.log().len(), 1);
    }

    #[test]
    fn the_log_keeps_the_newest() {
        let (before, after) = gone_primary();
        let mut g = Grace::default();
        let now = Instant::now();
        for t in 0..LOG_SIZE as u64 + 4 {
            let (a, b) = if t % 2 == 0 {
                (&before, &after)
            } else {
                (&after, &before)
            };
            g.update(a, b, Duration::ZERO, now, t);
        }
        assert_eq!(g.log().len(), LOG_SIZE);
        assert_eq!(g.log().next().map(|e| e.at), Some(4));
    }
}
