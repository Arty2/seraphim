//! A day's log that can't grow without end: past its most, the rest of the day is left out.

use std::io::{self, Write};
use std::time::{SystemTime, UNIX_EPOCH};

/// The most one day's log may hold, bytes: some hundred thousand lines, where a usual day
/// has a few hundred. With a week kept, all of them stay under 70 MB.
pub const DAY_MOST: u64 = 10 * 1024 * 1024;

const DAY_SECS: u64 = 86_400;
/// The last line of a full log.
const FULL: &[u8] = b"The log is full for today: something repeats. It goes on tomorrow.\n";

/// Passes on up to `most` bytes a day (UTC, as the daily files are named) to a daily log.
#[derive(Debug)]
pub struct Capped<W> {
    inner: W,
    most: u64,
    day: u64,
    written: u64,
    /// Its last line is written.
    full: bool,
}

impl<W: Write> Capped<W> {
    /// `already`: what today's log holds from an earlier run.
    pub fn new(inner: W, already: u64, most: u64) -> Self {
        Self {
            inner,
            most,
            day: today(),
            written: already,
            full: false,
        }
    }

    fn write_on(&mut self, day: u64, line: &[u8]) -> io::Result<()> {
        if day != self.day {
            (self.day, self.written, self.full) = (day, 0, false);
        }
        if self.full {
            return Ok(());
        }
        let after = self.written.saturating_add(line.len() as u64);
        if after > self.most {
            self.full = true;
            return self.inner.write_all(FULL);
        }
        self.inner.write_all(line)?;
        self.written = after;
        Ok(())
    }
}

impl<W: Write> Write for Capped<W> {
    /// All of `buf`, a line, or none of it.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_on(today(), buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn today() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs() / DAY_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(c: &Capped<Vec<u8>>) -> &str {
        std::str::from_utf8(&c.inner).unwrap()
    }

    #[test]
    fn a_full_log_says_so_once_and_goes_on_the_next_day() {
        let full = std::str::from_utf8(FULL).unwrap();
        let mut c = Capped::new(Vec::new(), 0, 10);
        let day = c.day;
        for line in ["one\n", "two\n", "three\n", "4\n"] {
            c.write_on(day, line.as_bytes()).unwrap();
        }
        assert_eq!(text(&c), format!("one\ntwo\n{full}"));
        c.write_on(day + 1, b"five\n").unwrap();
        assert_eq!(text(&c), format!("one\ntwo\n{full}five\n"));
    }

    #[test]
    fn a_restart_counts_what_the_day_has_already() {
        let mut c = Capped::new(Vec::new(), 8, 10);
        c.write_all(b"1\n").unwrap();
        c.write_all(b"2\n").unwrap();
        assert!(text(&c).starts_with("1\nThe log is full"));
    }
}
