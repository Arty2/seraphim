//! `seraphim-cli`: see `lib.rs` and `seraphim-cli help`.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use seraphim_cli::{Args, CliError, Command, Format, Source, USAGE};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        // Not read as a whole: what it asks of the format still counts.
        Err(e) => {
            let words: Vec<String> = std::env::args().skip(1).collect();
            let table = words.windows(2).any(|w| w == ["--format", "table"]);
            return fail(
                &e,
                Out {
                    pretty: words.iter().any(|w| w == "--pretty"),
                    format: if table { Format::Table } else { Format::Json },
                },
            );
        }
    };
    let out = Out {
        pretty: args.pretty,
        format: args.format,
    };
    // Neither needs the system or the data folder.
    match args.command {
        Command::Help => {
            println!("{USAGE}");
            wait_if_double_clicked();
            return ExitCode::SUCCESS;
        }
        Command::Version => return print(&args.command, &seraphim_cli::version(), out),
        // A script to run, not a reply: printed as it is.
        Command::Completions => {
            print!("{}", seraphim_cli::COMPLETIONS);
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    if let Command::Projector(p) = &args.command {
        return projector(&args.command, p, args.demo, out);
    }
    let data = args.data.clone().or_else(|| default_data(args.demo));
    let source: Box<dyn Source> = if args.demo {
        demo_source()
    } else {
        match system() {
            Some(s) => s,
            None => {
                return fail(
                    &CliError::Usage(
                        "real displays are only readable on Windows; use --demo".into(),
                    ),
                    out,
                );
            }
        }
    };
    if matches!(args.command, Command::Watch | Command::WatchShow) {
        // One reply per line (JSON lines), flushed as it comes; ends when stdout closes.
        let mut result = ExitCode::SUCCESS;
        let mut emit = |v| match write(
            &args.command,
            &v,
            Out {
                pretty: false,
                ..out
            },
        ) {
            Ok(()) => true,
            Err(code) => {
                result = code;
                false
            }
        };
        if args.command == Command::WatchShow {
            seraphim_cli::watch_show(source.as_ref(), &mut emit);
        } else {
            seraphim_cli::watch(source.as_ref(), data.as_deref(), &mut emit);
        }
        return result;
    }
    match seraphim_cli::run(&args.command, source.as_ref(), data.as_deref()) {
        Ok(v) => print(&args.command, &v, out),
        Err(e) => fail(&e, out),
    }
}

/// Opened by a double-click, the console would close with the help unread: it stays
/// until Enter. From a terminal (or with input or output redirected) it never waits.
fn wait_if_double_clicked() {
    use std::io::IsTerminal as _;
    #[cfg(windows)]
    let own = seraphim_win::os::console_of_its_own();
    #[cfg(not(windows))]
    let own = false;
    if own && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        println!("\nseraphim-cli runs from a terminal (PowerShell, Command Prompt).");
        print!("Press Enter to close.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

/// How to print: JSON (indented or not) or a table.
#[derive(Clone, Copy, Default)]
struct Out {
    pretty: bool,
    format: Format,
}

fn text(command: &Command, v: &serde_json::Value, out: Out) -> String {
    match out.format {
        Format::Table => seraphim_cli::table::render(command, v),
        Format::Json if out.pretty => serde_json::to_string_pretty(v).unwrap_or_default() + "\n",
        Format::Json => serde_json::to_string(v).unwrap_or_default() + "\n",
    }
}

fn print(command: &Command, v: &serde_json::Value, out: Out) -> ExitCode {
    write(command, v, out).err().unwrap_or(ExitCode::SUCCESS)
}

/// Writes one reply and flushes. A reader that went away (`| head`) ends quietly; any
/// other write error (a full disk) is a failure, so a script never takes a cut-off reply
/// for success.
fn write(command: &Command, v: &serde_json::Value, out: Out) -> Result<(), ExitCode> {
    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(text(command, v, out).as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Err(ExitCode::SUCCESS),
        Err(e) => Err(fail(
            &CliError::Failed(format!("writing the reply: {e}")),
            out,
        )),
    }
}

fn fail(e: &CliError, out: Out) -> ExitCode {
    let v = e.to_json();
    let text = match out.format {
        Format::Table => seraphim_cli::table::error(&v),
        Format::Json if out.pretty => serde_json::to_string_pretty(&v).unwrap_or_default() + "\n",
        Format::Json => serde_json::to_string(&v).unwrap_or_default() + "\n",
    };
    let _ = std::io::stderr().lock().write_all(text.as_bytes());
    ExitCode::from(e.exit_code() as u8)
}

/// `projector`: talks to the projector, with the connected displays (when they can be
/// read) to match its serial number against.
fn projector(
    command: &Command,
    p: &seraphim_cli::projector::Args,
    demo: bool,
    out: Out,
) -> ExitCode {
    let source = if demo { Some(demo_source()) } else { system() };
    let monitors = source.and_then(|s| s.monitors().ok());
    let mut password = PasswordSource {
        stdin: p.password_stdin,
    };
    match seraphim_cli::projector::run(p, &mut password, monitors.as_deref()) {
        Ok(v) => print(command, &v, out),
        Err((e, partial)) if partial.is_null() => fail(&e, out),
        Err((e, partial)) => {
            let v = seraphim_cli::projector::error_reply(&e, &partial);
            let text = match out.format {
                Format::Table => seraphim_cli::table::error(&v),
                Format::Json if out.pretty => {
                    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
                }
                Format::Json => serde_json::to_string(&v).unwrap_or_default() + "\n",
            };
            let _ = std::io::stderr().lock().write_all(text.as_bytes());
            ExitCode::from(e.exit_code() as u8)
        }
    }
}

/// The projector's password: the first line of standard input with `--password-stdin`,
/// else the environment variable, else asked for at the console (Windows, echo off).
struct PasswordSource {
    stdin: bool,
}

impl PasswordSource {
    fn interactive(&self) -> bool {
        use std::io::IsTerminal as _;
        !self.stdin
            && std::env::var_os(seraphim_cli::projector::PASSWORD_ENV).is_none()
            && std::io::stdin().is_terminal()
    }
}

impl seraphim_cli::projector::Password for PasswordSource {
    fn get(&mut self) -> Option<String> {
        if self.stdin {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).ok()?;
            let line = line.trim_end_matches(['\r', '\n']).to_owned();
            return (!line.is_empty()).then_some(line);
        }
        if let Some(p) = std::env::var_os(seraphim_cli::projector::PASSWORD_ENV) {
            return p.into_string().ok().filter(|p| !p.is_empty());
        }
        if self.interactive() {
            return prompt_hidden();
        }
        None
    }

    fn is_prompt(&self) -> bool {
        self.interactive()
    }
}

#[cfg(windows)]
fn prompt_hidden() -> Option<String> {
    seraphim_win::console::read_hidden("PJLink password: ")
        .ok()
        .filter(|p| !p.is_empty())
}

/// Elsewhere there's no way here to turn echo off: no prompt, rather than show it.
#[cfg(not(windows))]
fn prompt_hidden() -> Option<String> {
    None
}

/// Seraphim's own data folder (where the app keeps seraphim.conf.toml and profiles), unless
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

/// `--demo`: the made-up monitors; on Windows control commands go to the Seraphim started
/// with `--demo` (its own pipe), never to the real one.
#[cfg(windows)]
fn demo_source() -> Box<dyn Source> {
    Box::new(windows::DemoApp)
}

#[cfg(not(windows))]
fn demo_source() -> Box<dyn Source> {
    Box::new(seraphim_cli::Demo)
}

#[cfg(windows)]
mod windows {
    use std::collections::HashMap;

    use seraphim_cli::ValidateError;
    use seraphim_core::ddc::DdcState;
    use seraphim_core::model::{Monitor, TargetRef};
    use seraphim_core::staging::MonitorSetup;

    /// The made-up monitors, with control commands sent to `seraphim.exe --demo`.
    pub struct DemoApp;

    impl seraphim_cli::Source for DemoApp {
        fn monitors(&self) -> Result<Vec<Monitor>, String> {
            seraphim_cli::Demo.monitors()
        }

        fn ddc(&self, monitors: &[Monitor]) -> HashMap<String, DdcState> {
            seraphim_cli::Demo.ddc(monitors)
        }

        fn validate(&self, targets: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
            seraphim_cli::Demo.validate(targets)
        }

        fn control(&self, line: &str) -> Option<String> {
            seraphim_win::control::send(true, line)
        }
    }

    /// How long a started Seraphim may take to serve the pipe.
    const START_WAIT: std::time::Duration = std::time::Duration::from_secs(30);
    /// How often a starting Seraphim is looked for: quick to notice, a cheap check.
    const START_POLL: std::time::Duration = std::time::Duration::from_millis(100);

    /// The real monitors, read the same way as the app (CCD, EDID, DXGI).
    pub struct System;

    impl seraphim_cli::Source for System {
        fn monitors(&self) -> Result<Vec<Monitor>, String> {
            seraphim_win::display::enumerate().map_err(|e| e.to_string())
        }

        fn ddc(&self, monitors: &[Monitor]) -> HashMap<String, DdcState> {
            use seraphim_win::ddc;
            // Nowhere to note what's being read, or what's turned off: not read.
            let Some(dir) = super::default_data(false) else {
                return HashMap::new();
            };
            let off = ddc::recover(&dir).off;
            ddc::read_now(&ddc::targets_for(monitors, &off), &ddc::guard(&dir))
        }

        fn control(&self, line: &str) -> Option<String> {
            seraphim_win::control::send(false, line)
        }

        fn can_start(&self) -> bool {
            true
        }

        /// `seraphim.exe --tray` from beside this program: in the tray, no window. Waits
        /// until it serves the pipe (it may take some seconds to start).
        fn start(&self) -> Result<bool, String> {
            use std::os::windows::process::CommandExt as _;
            use std::process::{Command, Stdio};
            if seraphim_win::control::serving(false) {
                return Ok(false);
            }
            let exe = std::env::current_exe()
                .map_err(|e| e.to_string())?
                .with_file_name("seraphim.exe");
            if !exe.is_file() {
                return Err(format!("{} isn't there", exe.display()));
            }
            // Its own process, not tied to this console: it stays when the CLI ends.
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            let mut child = Command::new(&exe)
                .arg("--tray")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
                .spawn()
                .map_err(|e| format!("{}: {e}", exe.display()))?;
            let until = std::time::Instant::now() + START_WAIT;
            loop {
                if seraphim_win::control::serving(false) {
                    return Ok(true);
                }
                // Quit already: another copy was starting too (it may serve soon), or
                // it failed (its log says why).
                if let Ok(Some(status)) = child.try_wait()
                    && !status.success()
                {
                    return Err(format!("it quit ({status}); see its log"));
                }
                if std::time::Instant::now() >= until {
                    return Err(format!("not up after {} s", START_WAIT.as_secs()));
                }
                std::thread::sleep(START_POLL);
            }
        }

        /// The app's display watcher: a report now, then one per settled display change.
        fn watch(&self, report: &mut dyn FnMut(Result<Vec<Monitor>, String>) -> bool) {
            let (tx, rx) = std::sync::mpsc::channel();
            let watcher = seraphim_win::watcher::Watcher::start(
                move |r| {
                    let _ = tx.send(r);
                },
                |_displays_on| {},
            );
            let _watcher = match watcher {
                Ok(w) => w,
                Err(e) => {
                    report(Err(e.to_string()));
                    return;
                }
            };
            while let Ok(r) = rx.recv() {
                if !report(r) {
                    return;
                }
            }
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
                | ApplyError::NotSaved(_)
                | ApplyError::Missing => ValidateError::Failed(e.to_string()),
            })
        }
    }
}
