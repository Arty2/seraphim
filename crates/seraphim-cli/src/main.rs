//! `seraphim-cli`: see `lib.rs` and `seraphim-cli help`.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use seraphim_cli::{Args, CliError, Command, Demo, Source, USAGE};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => return fail(&e, false),
    };
    if args.command == Command::Help {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let data = args.data.clone().or_else(|| default_data(args.demo));
    let source: Box<dyn Source> = if args.demo {
        Box::new(Demo)
    } else {
        match system() {
            Some(s) => s,
            None => {
                return fail(
                    &CliError::Usage(
                        "real monitors are only readable on Windows; use --demo".into(),
                    ),
                    args.pretty,
                );
            }
        }
    };
    match seraphim_cli::run(&args.command, source.as_ref(), data.as_deref()) {
        Ok(v) => {
            let text = if args.pretty {
                serde_json::to_string_pretty(&v)
            } else {
                serde_json::to_string(&v)
            }
            .unwrap_or_default();
            let mut out = std::io::stdout().lock();
            // A closed pipe (`| head`) isn't worth a panic.
            let _ = writeln!(out, "{text}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, args.pretty),
    }
}

fn fail(e: &CliError, pretty: bool) -> ExitCode {
    let v = e.to_json();
    let text = if pretty {
        serde_json::to_string_pretty(&v)
    } else {
        serde_json::to_string(&v)
    }
    .unwrap_or_default();
    let _ = writeln!(std::io::stderr().lock(), "{text}");
    ExitCode::from(e.exit_code() as u8)
}

/// Seraphim's own data folder (where the app keeps seraphim.conf and profiles), unless
/// running the demo, which has none.
fn default_data(demo: bool) -> Option<PathBuf> {
    if demo {
        return None;
    }
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    seraphim_core::paths::DataDirs::resolve(&exe_dir, roaming.as_deref(), local.as_deref())
        .map(|d| d.root)
}

#[cfg(windows)]
fn system() -> Option<Box<dyn Source>> {
    Some(Box::new(windows::System))
}

#[cfg(not(windows))]
fn system() -> Option<Box<dyn Source>> {
    None
}

#[cfg(windows)]
mod windows {
    use seraphim_core::model::{Monitor, TargetRef};
    use seraphim_core::staging::MonitorSetup;

    /// The real monitors, read the same way as the app (CCD, EDID, DXGI).
    pub struct System;

    impl seraphim_cli::Source for System {
        fn monitors(&self) -> Result<Vec<Monitor>, String> {
            seraphim_win::display::enumerate().map_err(|e| e.to_string())
        }

        fn validate(&self, targets: &[(TargetRef, MonitorSetup)]) -> Result<(), String> {
            seraphim_win::apply::validate(targets).map_err(|e| e.to_string())
        }
    }
}
