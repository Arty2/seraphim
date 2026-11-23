//! Keeps the app's latest warnings and errors in memory for Settings → Debug, so a bug
//! report carries them without anyone digging through log files. The report scrubs them
//! like everything else (no user names, serials or device ids).

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer};

const KEEP: usize = 50;

static RECENT: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static START: OnceLock<Instant> = OnceLock::new();
static ERRORS: AtomicUsize = AtomicUsize::new(0);
static WARNINGS: AtomicUsize = AtomicUsize::new(0);

/// A tracing layer recording WARN and ERROR events.
pub struct Recent;

impl Recent {
    pub fn layer() -> Self {
        START.get_or_init(Instant::now);
        Self
    }
}

impl<S: Subscriber> Layer<S> for Recent {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let level = *event.metadata().level();
        if level > Level::WARN {
            return;
        }
        if level == Level::ERROR {
            ERRORS.fetch_add(1, Ordering::Relaxed);
        } else {
            WARNINGS.fetch_add(1, Ordering::Relaxed);
        }
        let mut text = Text(String::new());
        event.record(&mut text);
        let secs = START.get().map_or(0.0, |s| s.elapsed().as_secs_f64());
        let line = format!(
            "+{secs:.1}s {level} {}: {}",
            event.metadata().target(),
            text.0.trim()
        );
        if let Ok(mut r) = RECENT.lock() {
            if r.len() == KEEP {
                r.pop_front();
            }
            r.push_back(line);
        }
    }
}

/// The message plus any other fields, `key=value`.
struct Text(String);

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?} ");
        } else {
            let _ = write!(self.0, "{}={value:?} ", field.name());
        }
    }
}

static LAST_CRASH: Mutex<Option<String>> = Mutex::new(None);

/// The report of a crash since the last start, for the Debug report.
pub fn set_last_crash(report: String) {
    if let Ok(mut c) = LAST_CRASH.lock() {
        *c = Some(report);
    }
}

/// The crash report announced at this start, if any.
pub fn last_crash() -> Option<String> {
    LAST_CRASH.lock().ok()?.clone()
}

/// Oldest first.
pub fn recent() -> Vec<String> {
    RECENT
        .lock()
        .map(|r| r.iter().cloned().collect())
        .unwrap_or_default()
}

/// Errors and warnings logged this session: (errors, warnings).
pub fn counts() -> (usize, usize) {
    (
        ERRORS.load(Ordering::Relaxed),
        WARNINGS.load(Ordering::Relaxed),
    )
}
