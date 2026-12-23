//! Keeps a DDC/CI read that can take Windows down from doing it twice.
//!
//! On a few monitors with a malformed capabilities string, asking for that string
//! blue-screens Windows (a bug in Windows itself; PowerToys issues 47556 and 47968). So:
//!
//! - monitors known for it are never opened over DDC/CI ([`KNOWN`]);
//! - round every other such read a small file names the model ([`Guard::begin`]). One left
//!   behind from before Windows last started means the PC went down during that read:
//!   DDC/CI is turned off for that model ([`recover`]) until the person turns it on again.
//!
//! The app and `seraphim-cli` each read in their own process, so each has its own file.

use std::collections::BTreeSet;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::model::MonitorKey;

/// The file listing what's turned off, in Seraphim's data folder.
pub const FILE: &str = "seraphim.ddc.toml";
/// What a read's file is called, before the process id and `.txt`.
const READING: &str = "ddc-reading-";
/// A note's last line: without it, it was cut short.
const END: &str = "end";
/// Seconds the clock and the uptime may disagree by. A PC that went down takes longer to
/// come back.
const SLACK: u64 = 3;

/// Monitors whose capabilities string is known to take Windows down, as [`model`] has
/// them.
pub const KNOWN: [&str; 2] = ["LTM2C02", "GSM7714"];

/// A monitor's make and model, `DEL-A1D2` written `DELA1D2`. The fault is the model's, so
/// a second one of the same model is kept from it too; and it names no single device.
pub fn model(key: &MonitorKey) -> String {
    format!("{}{:04X}", key.pnp_id, key.product)
}

/// Whether what Windows has at a place on the desktop now is the monitor meant.
///
/// `found` are the device paths of the monitors showing that part of the desktop, `own` is
/// the monitor's and `group` its own and its mirrors'. Anything else among them says no:
/// the displays changed since they were listed, and it may be one never to open.
pub fn same_place(found: &[String], own: &str, group: &[String]) -> bool {
    let has = |list: &[String], path: &str| list.iter().any(|p| p.eq_ignore_ascii_case(path));
    has(found, own) && found.iter().all(|p| has(group, p))
}

/// Why a monitor isn't used over DDC/CI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// One of [`KNOWN`].
    Known,
    /// The PC went down while this model was read.
    WentDown,
}

/// What DDC/CI is turned off for.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Off {
    /// Every monitor: which ones it was couldn't be told ([`Self::load`]).
    pub all: bool,
    /// Models, as [`model`] has them.
    pub models: BTreeSet<String>,
}

impl Off {
    /// Reads the file. One that can't be read turns everything off: it only exists after
    /// a crash, and a wrong guess is another one.
    pub fn load(file: &Path) -> Self {
        let everything = Self {
            all: true,
            models: BTreeSet::new(),
        };
        match std::fs::read_to_string(file) {
            Ok(t) => crate::tomlfile::from_str(&t).unwrap_or(everything),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(_) => everything,
        }
    }

    /// Writes the file.
    ///
    /// # Errors
    ///
    /// When it can't be written.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        let text = crate::tomlfile::to_string(self).map_err(io::Error::other)?;
        crate::settings::write_atomic(file, text.as_bytes())
    }

    /// Why `key` isn't used over DDC/CI, if it isn't.
    pub fn blocks(&self, key: &MonitorKey) -> Option<Blocked> {
        let model = model(key);
        if KNOWN.contains(&model.as_str()) {
            Some(Blocked::Known)
        } else {
            (self.all || self.models.contains(&model)).then_some(Blocked::WentDown)
        }
    }

    /// Uses `key`'s model again, until the PC goes down reading it once more. When
    /// everything was off, everything is used again.
    pub fn turn_on(&mut self, key: &MonitorKey) {
        self.all = false;
        self.models.remove(&model(key));
    }
}

/// The time and how long Windows has run, both in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub unix: u64,
    /// Sleep counted.
    pub uptime: u64,
}

impl Clock {
    /// Whether Windows started again between `then` and `self`.
    fn restarted_since(self, then: Self) -> bool {
        self.uptime < then.uptime
            || self.unix.saturating_sub(self.uptime) > then.unix.saturating_add(SLACK)
    }
}

/// Marks this process's reads. Clones are the same guard.
#[derive(Debug, Clone)]
pub struct Guard {
    file: PathBuf,
    pid: u32,
    /// Set by [`Self::close`]; held while the file is written or removed.
    closed: Arc<Mutex<bool>>,
}

impl Guard {
    /// A guard keeping its file in `dir`, for process `pid`.
    pub fn new(dir: &Path, pid: u32) -> Self {
        Self {
            file: dir.join(format!("{READING}{pid}.txt")),
            pid,
            closed: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        // A flag is whole whatever a panicking thread did.
        self.closed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that `model` is about to be read; dropping the result says it's over.
    ///
    /// # Errors
    ///
    /// When the note can't be on the disk before the read, or the guard is closed: then
    /// don't read.
    pub fn begin(&self, model: &str, now: Clock) -> io::Result<Reading<'_>> {
        let closed = self.lock();
        if *closed {
            return Err(io::Error::other("Seraphim is closing"));
        }
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written in place, not through a temporary file: a rename can still be undone
        // when Windows goes down, a flushed file can't. Cut short, it was never followed
        // by a read ([`Note::read`]).
        let note = format!("{} {} {}\n{model}\n{END}\n", now.unix, now.uptime, self.pid);
        let written = std::fs::File::create(&self.file).and_then(|mut f| {
            f.write_all(note.as_bytes())?;
            f.sync_all()
        });
        if let Err(e) = written {
            self.remove();
            return Err(e);
        }
        drop(closed);
        Ok(Reading { guard: self })
    }

    /// The process ends, or Windows does: a read still going on isn't one the PC went
    /// down in, and no other begins.
    pub fn close(&self) {
        let mut closed = self.lock();
        *closed = true;
        self.remove();
    }

    /// Removes this process's file, with the lock held.
    fn remove(&self) {
        // Emptied first and flushed: a removal alone can still be undone if the PC goes
        // down for another reason right after.
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&self.file) {
            let _ = f.set_len(0).and_then(|()| f.sync_all());
            drop(f);
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

/// A read in progress ([`Guard::begin`]).
#[derive(Debug)]
#[must_use = "dropping it says the read is over"]
pub struct Reading<'a> {
    guard: &'a Guard,
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        let _held = self.guard.lock();
        self.guard.remove();
    }
}

/// What a read's file says.
#[derive(Debug, PartialEq, Eq)]
enum Note {
    /// The read was over, or hadn't begun: a note is whole on the disk before it does.
    Nothing,
    Reading(Clock, String),
}

impl Note {
    fn read(text: &str) -> Self {
        let parse = || {
            let mut lines = text.strip_suffix('\n')?.lines();
            let mut head = lines.next()?.split_ascii_whitespace();
            let unix = head.next()?.parse().ok()?;
            let uptime = head.next()?.parse().ok()?;
            let model = lines.next()?.trim();
            (!model.is_empty() && lines.next()? == END)
                .then(|| Self::Reading(Clock { unix, uptime }, model.to_owned()))
        };
        parse().unwrap_or(Self::Nothing)
    }
}

/// What a start found ([`recover`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recovered {
    /// What's turned off now.
    pub off: Off,
    /// The PC went down during a read since the last start.
    pub went_down: bool,
    /// The choice couldn't be saved: it holds for this run, and the next start finds the
    /// same again.
    pub not_saved: bool,
}

/// Looks for reads the PC went down in, before any new one. `alive` says whether a
/// process is still running (another copy may be reading right now).
///
/// The choice is saved before the note is removed, so going down in between loses nothing.
pub fn recover(dir: &Path, now: Clock, alive: &dyn Fn(u32) -> bool) -> Recovered {
    let file = dir.join(FILE);
    let mut off = Off::load(&file);
    let mut found = off.clone();
    let mut done = Vec::new();
    let mut went_down = false;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix(READING)?.strip_suffix(".txt")?.parse().ok())
        else {
            continue;
        };
        let path = entry.path();
        // Bytes, not text: after a crash a file can hold anything.
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match Note::read(&String::from_utf8_lossy(&bytes)) {
            Note::Reading(then, model) if now.restarted_since(then) => {
                went_down = true;
                found.models.insert(model);
            }
            _ if alive(pid) => continue,
            // The process ended in the middle and Windows ran on.
            Note::Reading(..) | Note::Nothing => {}
        }
        done.push(path);
    }
    let mut not_saved = false;
    if found != off {
        off = found;
        not_saved = off.save(&file).is_err();
    }
    if !not_saved {
        for path in done {
            let _ = std::fs::remove_file(path);
        }
    }
    Recovered {
        off,
        went_down,
        not_saved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "DELA1D2";
    const BEFORE: Clock = Clock {
        unix: 10_000,
        uptime: 500,
    };
    /// Half a minute later, in the same Windows session.
    const SAME: Clock = Clock {
        unix: 10_030,
        uptime: 530,
    };
    /// Up again 40 seconds after going down.
    const RESTARTED: Clock = Clock {
        unix: 10_060,
        uptime: 20,
    };

    fn key(pnp: &str, product: u16) -> MonitorKey {
        MonitorKey::new(pnp, product, Some(7), None, "")
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("seraphim-guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The PC going down in the middle of a read: nothing after `begin` runs.
    fn go_down(d: &Path, pid: u32) {
        let guard = Guard::new(d, pid);
        std::mem::forget(guard.begin(MODEL, BEFORE).unwrap());
    }

    fn notes(d: &Path) -> usize {
        std::fs::read_dir(d)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_str().unwrap().starts_with(READING))
            .count()
    }

    #[test]
    fn a_finished_read_leaves_nothing() {
        let d = dir("finished");
        let guard = Guard::new(&d, 1);
        drop(guard.begin(MODEL, BEFORE).unwrap());
        assert_eq!(notes(&d), 0);
        assert_eq!(recover(&d, RESTARTED, &|_| false), Recovered::default());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn going_down_turns_the_model_off_until_turned_on() {
        let d = dir("down");
        go_down(&d, 1);
        // The pid is another program's by now: that changes nothing.
        let r = recover(&d, RESTARTED, &|_| true);
        assert!(r.went_down && !r.not_saved);
        assert_eq!(r.off.blocks(&key("DEL", 0xA1D2)), Some(Blocked::WentDown));
        assert_eq!(r.off.blocks(&key("DEL", 0xA1D3)), None);
        assert_eq!(notes(&d), 0);
        // It lasts, and is said once.
        let again = recover(&d, RESTARTED, &|_| false);
        assert!(!again.went_down);
        assert_eq!(again.off, r.off);

        let mut off = again.off;
        off.turn_on(&key("DEL", 0xA1D2));
        off.save(&d.join(FILE)).unwrap();
        assert_eq!(Off::load(&d.join(FILE)), Off::default());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_long_uptime_after_the_restart_still_counts() {
        // Seraphim started a day after the PC came back: longer up than before.
        let d = dir("later");
        go_down(&d, 1);
        let later = Clock {
            unix: 100_000,
            uptime: 89_960,
        };
        assert!(recover(&d, later, &|_| false).went_down);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ending_without_a_restart_isnt_a_crash() {
        let d = dir("ended");
        go_down(&d, 1);
        go_down(&d, 2);
        // 2 is still reading: its note stays.
        let r = recover(&d, SAME, &|pid| pid == 2);
        assert_eq!(r, Recovered::default());
        assert_eq!(notes(&d), 1);
        // A clean exit in the middle of a read, and then a restart.
        let guard = Guard::new(&d, 2);
        let reading = guard.begin(MODEL, BEFORE).unwrap();
        guard.clone().close();
        assert_eq!(notes(&d), 0);
        assert!(guard.begin(MODEL, SAME).is_err(), "no read after closing");
        drop(reading);
        assert_eq!(recover(&d, RESTARTED, &|_| false), Recovered::default());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_note_cut_short_is_no_read() {
        // Flushed whole before the read: one that isn't whole never got that far.
        let d = dir("cut");
        go_down(&d, 1);
        let whole = std::fs::read(d.join(format!("{READING}1.txt"))).unwrap();
        for n in 0..whole.len() {
            std::fs::write(d.join(format!("{READING}1.txt")), &whole[..n]).unwrap();
            let r = recover(&d, RESTARTED, &|_| false);
            assert_eq!(r, Recovered::default(), "{n} bytes");
            assert_eq!(notes(&d), 0);
        }
        std::fs::write(d.join(format!("{READING}5.txt")), [0u8, 0xFF, 0, 0]).unwrap();
        assert_eq!(recover(&d, RESTARTED, &|_| false), Recovered::default());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_choice_that_cant_be_saved_keeps_the_note() {
        let d = dir("unsaved");
        go_down(&d, 1);
        // A folder in the file's place: it can't be replaced.
        std::fs::create_dir_all(d.join(FILE).join("x")).unwrap();
        let r = recover(&d, RESTARTED, &|_| false);
        assert!(r.went_down && r.not_saved);
        assert!(r.off.blocks(&key("DEL", 0xA1D2)).is_some());
        assert_eq!(notes(&d), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_the_monitors_meant_are_opened() {
        let paths = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (a, b) = (r"\\?\DISPLAY#DELA1D2#1", r"\\?\DISPLAY#GSM7714#2");
        // Windows' two lists may differ in case.
        assert!(same_place(&paths(&[&a.to_lowercase()]), a, &paths(&[a])));
        assert!(same_place(&paths(&[b, a]), a, &paths(&[a, b])));
        // A mirror that's off since.
        assert!(same_place(&paths(&[a]), a, &paths(&[a, b])));
        // Another monitor there, alone or as a new mirror; or none.
        assert!(!same_place(&paths(&[b]), a, &paths(&[a])));
        assert!(!same_place(&paths(&[a, b]), a, &paths(&[a])));
        assert!(!same_place(&[], a, &paths(&[a])));
    }

    #[test]
    fn known_models_cant_be_turned_on() {
        let mut off = Off::default();
        for k in [key("LTM", 0x2C02), key("GSM", 0x7714)] {
            off.turn_on(&k);
            assert_eq!(off.blocks(&k), Some(Blocked::Known));
        }
    }

    #[test]
    fn a_broken_file_turns_everything_off() {
        let d = dir("broken");
        std::fs::write(d.join(FILE), "all = maybe").unwrap();
        assert!(Off::load(&d.join(FILE)).all);
        assert_eq!(Off::load(&d.join("none")), Off::default());
        let _ = std::fs::remove_dir_all(d);
    }
}
