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
    // Neither needs the system or the data folder.
    match args.command {
        Command::Help => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Command::Version => return print(&seraphim_cli::version(), args.pretty),
        _ => {}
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
        Ok(v) => print(&v, args.pretty),
        Err(e) => fail(&e, args.pretty),
    }
}

/// Writes the reply. A reader that went away (`| head`) is fine; any other write error
/// (a full disk) is a failure, so a script never takes a cut-off reply for success.
fn print(v: &serde_json::Value, pretty: bool) -> ExitCode {
    let text = if pretty {
        serde_json::to_string_pretty(v)
    } else {
        serde_json::to_string(v)
    }
    .unwrap_or_default();
    match writeln!(std::io::stdout().lock(), "{text}") {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            fail(&CliError::Failed(format!("writing the reply: {e}")), pretty)
        }
        _ => ExitCode::SUCCESS,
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
    // Physical pixels and real scale factors, as in the app (which has a manifest).
    seraphim_win::shell::set_per_monitor_dpi_aware();
    Some(Box::new(windows::System))
}

#[cfg(not(windows))]
fn system() -> Option<Box<dyn Source>> {
    None
}

#[cfg(windows)]
mod windows {
    use seraphim_cli::ValidateError;
    use seraphim_core::model::{Monitor, TargetRef};
    use seraphim_core::staging::MonitorSetup;

    /// The real monitors, read the same way as the app (CCD, EDID, DXGI).
    pub struct System;

    impl seraphim_cli::Source for System {
        fn monitors(&self) -> Result<Vec<Monitor>, String> {
            seraphim_win::display::enumerate().map_err(|e| e.to_string())
        }

        fn validate(&self, targets: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
            use seraphim_win::apply::ApplyError;
            /// `SetDisplayConfig` results that mean the setup itself is the problem:
            /// ERROR_NOT_SUPPORTED (50), ERROR_INVALID_PARAMETER (87),
            /// ERROR_BAD_CONFIGURATION (1610). Others (ERROR_ACCESS_DENIED when not on the
            /// active console, ERROR_GEN_FAILURE…) mean the check didn't happen.
            const REFUSALS: [i32; 3] = [50, 87, 1610];
            seraphim_win::apply::validate(targets).map_err(|e| match e {
                ApplyError::Invalid(code) if REFUSALS.contains(&code) => {
                    ValidateError::Refused(e.to_string())
                }
                // The mirroring rules won't take this setup.
                ApplyError::Topology | ApplyError::CrossAdapter => {
                    ValidateError::Refused(e.to_string())
                }
                // The check didn't happen: worth retrying (or run on the console).
                ApplyError::Invalid(_)
                | ApplyError::Query(_)
                | ApplyError::Failed(_)
                | ApplyError::Missing => ValidateError::Failed(e.to_string()),
            })
        }
    }
}
