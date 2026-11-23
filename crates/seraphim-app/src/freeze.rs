//! Freeze reports: when Seraphim's window stops answering for 5 s, a crash report of
//! kind "freeze" says what the UI thread was doing and where it was stuck; when it
//! answers again, the report says after how long. See `seraphim_win::freeze`.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;

use seraphim_core::crash::Report;
use seraphim_win::Hwnd;
use seraphim_win::freeze::{FREEZE_AFTER_MS, FreezeEvent, FreezeWatch};

/// Starts watching `window` (call on the UI thread); reports go to `logs`.
pub fn watch(window: Hwnd, logs: PathBuf) -> Option<FreezeWatch> {
    let written: Mutex<Option<PathBuf>> = Mutex::new(None);
    let started = FreezeWatch::start(window, move |event| match event {
        FreezeEvent::Frozen { doing, stack } => {
            let doing = if doing.is_empty() {
                "nothing noted".to_owned()
            } else {
                doing
            };
            tracing::error!(doing = %doing, "the window stopped responding");
            let report = Report {
                kind: "freeze",
                what: format!(
                    "the window stopped responding for {} s while {doing}",
                    FREEZE_AFTER_MS / 1000
                ),
                at: stack.first().cloned().unwrap_or_else(|| "unknown".into()),
                thread: "main".into(),
                version: seraphim_core::VERSION.to_owned(),
                windows_build: seraphim_win::os::windows_build(),
                exe_base: seraphim_win::crash::exe_base(),
                backtrace: stack
                    .iter()
                    .enumerate()
                    .map(|(i, f)| format!("{i:4}: {f}\n"))
                    .collect(),
            };
            let path = seraphim_win::crash::write(&logs, &report).ok();
            if let Ok(mut w) = written.lock() {
                *w = path;
            }
        }
        FreezeEvent::Recovered { after } => {
            let secs = after.as_secs_f64();
            tracing::warn!(secs, "the window responds again");
            let path = written.lock().ok().and_then(|mut w| w.take());
            if let Some(path) = path
                && let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(path)
            {
                let _ = writeln!(f, "\nRecovered after {secs:.1} s.");
            }
        }
    });
    match started {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::warn!(error = %e, "freeze watch not started");
            None
        }
    }
}

/// A command's name for a freeze report: its variant only (its fields can hold monitor
/// ids or window titles).
pub fn command_name(cmd: &impl std::fmt::Debug) -> String {
    let full = format!("{cmd:?}");
    full.split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    #[derive(Debug)]
    #[expect(dead_code, reason = "only formatted with Debug")]
    enum Cmd {
        Select(String),
        Move { dx: i32 },
        Quit,
    }

    #[test]
    fn only_the_variant_name() {
        assert_eq!(
            super::command_name(&Cmd::Select("DEL-SERIAL".into())),
            "Select"
        );
        assert_eq!(super::command_name(&Cmd::Move { dx: 3 }), "Move");
        assert_eq!(super::command_name(&Cmd::Quit), "Quit");
    }
}
