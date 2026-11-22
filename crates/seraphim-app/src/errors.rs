//! Keeps the app's latest warnings and errors in memory for Settings → Debug, so a bug
//! report carries them without anyone digging through log files. The report scrubs them
//! like everything else (no user names, serials or device ids).

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer};

const KEEP: usize = 50;

static RECENT: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static START: OnceLock<Instant> = OnceLock::new();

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

/// Oldest first.
pub fn recent() -> Vec<String> {
    RECENT
        .lock()
        .map(|r| r.iter().cloned().collect())
        .unwrap_or_default()
}
