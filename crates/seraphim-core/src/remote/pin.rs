//! The 4-digit PIN a device joins with, and how often it may be tried.

use std::collections::HashMap;
use std::net::IpAddr;

/// The PIN shown under Devices.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Pin(u16);

impl Pin {
    /// How many PINs there are.
    const COUNT: u64 = 10_000;

    /// The PIN these random bytes give.
    pub fn from_random(bytes: [u8; 8]) -> Self {
        // 2⁶⁴ over 10 000: the unevenness is far below anything that could be used.
        Self((u64::from_le_bytes(bytes) % Self::COUNT) as u16)
    }

    /// Whether this is what was typed: four digits, no more and no less.
    pub fn matches(self, typed: &str) -> bool {
        typed.len() == 4 && typed.bytes().all(|b| b.is_ascii_digit()) && typed == self.to_string()
    }
}

/// Its four digits, leading zeros too.
impl std::fmt::Display for Pin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}", self.0)
    }
}

/// Left out: a Debug can reach a log.
impl std::fmt::Debug for Pin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pin(…)")
    }
}

/// Wrong PINs one address may type before it waits.
const FREE_TRIES: u32 = 3;
/// The first wait, seconds; it doubles with each wrong PIN after.
const FIRST_WAIT_SECS: u64 = 60;
/// The longest wait, seconds: an hour.
const LONGEST_WAIT_SECS: u64 = 3600;
/// Wrong PINs from everywhere together in [`WINDOW_SECS`] before every address waits, so
/// many addresses don't get many times the tries: 10 000 PINs take hours at this rate.
const EVERYWHERE: u32 = 20;
/// The time [`EVERYWHERE`] is counted over, seconds.
const WINDOW_SECS: u64 = 60;
/// Addresses remembered at most; past it the ones done waiting are forgotten first.
const MAX_ADDRESSES: usize = 1024;

#[derive(Debug, Clone, Copy, Default)]
struct Tries {
    wrong: u32,
    /// No try before this.
    until: u64,
}

/// Wrong PINs, counted by address and altogether.
///
/// Times are seconds from any fixed moment that never goes back (not the wall clock).
#[derive(Debug, Default)]
pub struct Attempts {
    by_address: HashMap<IpAddr, Tries>,
    window_from: u64,
    window_wrong: u32,
}

impl Attempts {
    /// How long `from` must still wait before it may try, seconds; 0: it may now.
    pub fn wait(&self, from: IpAddr, now: u64) -> u64 {
        let own = self
            .by_address
            .get(&from)
            .map_or(0, |t| t.until.saturating_sub(now));
        let end = self.window_from + WINDOW_SECS;
        let all = if self.window_wrong >= EVERYWHERE {
            end.saturating_sub(now)
        } else {
            0
        };
        own.max(all)
    }

    /// A wrong PIN from `from`; returns how long it waits now, seconds.
    pub fn wrong(&mut self, from: IpAddr, now: u64) -> u64 {
        if now >= self.window_from + WINDOW_SECS {
            self.window_from = now;
            self.window_wrong = 0;
        }
        self.window_wrong += 1;
        if self.by_address.len() >= MAX_ADDRESSES && !self.by_address.contains_key(&from) {
            self.by_address.retain(|_, t| t.until > now);
        }
        let t = self.by_address.entry(from).or_default();
        t.wrong = t.wrong.saturating_add(1);
        if t.wrong >= FREE_TRIES {
            let doubled = FIRST_WAIT_SECS << (t.wrong - FREE_TRIES).min(10);
            t.until = now + doubled.min(LONGEST_WAIT_SECS);
        }
        self.wait(from, now)
    }

    /// The right PIN from `from`: its wrong ones are forgotten.
    pub fn right(&mut self, from: IpAddr) {
        self.by_address.remove(&from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(n: u8) -> IpAddr {
        IpAddr::from([192, 168, 1, n])
    }

    #[test]
    fn a_pin_is_four_digits_and_only_itself() {
        let p = Pin::from_random(42u64.to_le_bytes());
        assert_eq!(p.to_string(), "0042");
        assert!(p.matches("0042"));
        for no in ["42", "00042", "0043", "", "004x", " 042", "٠٠٤٢"] {
            assert!(!p.matches(no), "{no}");
        }
        assert!(!format!("{p:?}").contains("42"));
    }

    #[test]
    fn three_wrong_wait_a_minute_then_it_doubles() {
        let mut a = Attempts::default();
        assert_eq!(a.wrong(ip(1), 0), 0);
        assert_eq!(a.wrong(ip(1), 1), 0);
        assert_eq!(a.wrong(ip(1), 2), 60);
        assert_eq!(a.wait(ip(1), 32), 30);
        assert_eq!(a.wait(ip(2), 32), 0, "another device isn't held up");
        assert_eq!(a.wait(ip(1), 62), 0);
        assert_eq!(a.wrong(ip(1), 62), 120);
        let mut now = 200;
        for _ in 0..80 {
            now += a.wrong(ip(1), now);
        }
        assert_eq!(a.wrong(ip(1), now), LONGEST_WAIT_SECS);
        a.right(ip(1));
        assert_eq!(a.wait(ip(1), now), 0);
    }

    #[test]
    fn many_addresses_get_no_more_tries() {
        let mut a = Attempts::default();
        for n in 0..EVERYWHERE as u8 {
            assert_eq!(a.wait(ip(n), 5), 0);
            a.wrong(ip(n), 5);
        }
        assert!(a.wait(ip(200), 5) > 0);
        assert_eq!(a.wait(ip(200), 5 + WINDOW_SECS), 0);
        a.wrong(ip(200), 5 + WINDOW_SECS);
        assert_eq!(a.wait(ip(201), 5 + WINDOW_SECS), 0, "a new minute");
    }
}
