//! `seraphim-cli`: Seraphim without the window (PLAN.md §8, M9 step 1).
//!
//! Reads the connected monitors, the saved profiles and what loading a profile would
//! change, and prints JSON. It goes through the same `seraphim-core` code as the app
//! (matching, staging) and never changes anything: no display changes (`validate` only
//! asks Windows whether it *would* accept a setup), and no files written or renamed.
//!
//! The output is a contract for scripts and agents: every reply is one JSON object with
//! `"version": 2`; errors go to stderr as `{"version":2,"error":{"code":…,"message":…}}`
//! with the exit codes in [`CliError::exit_code`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use seraphim_core::ddc::DdcState;
use seraphim_core::edid::Edid;
use seraphim_core::model::{Link, Monitor, MonitorKey, OutputTech, TargetRef};
use seraphim_core::profiles::Profile;
use seraphim_core::settings::{MatchBy, Settings};
use seraphim_core::staging::{Change, MonitorSetup, Staging};
use serde::Serialize;
use serde_json::{Value, json};

pub mod projector;
pub mod table;

/// The JSON contract's version; bumped when a field changes meaning or goes away.
pub const VERSION: u32 = 2;

pub const USAGE: &str = "\
seraphim-cli: Seraphim's displays and setups as JSON. Changes nothing itself; the
control commands ask the running Seraphim to act, and start it in the tray (no window)
when it isn't running. One that only asks (state, screenshot), takes something away
(off, none, stop) or acts on what runs (pause, reset, lap, back) doesn't start it, as
nothing shows or plays: --start starts it anyway.

Usage: seraphim-cli [--demo] [--data <dir>] [--pretty] [--format json|table] [--start]
                    <command>

Commands:
  displays [--ddc]   Connected displays: ids, modes, positions, color, sizes; with --ddc
                     also brightness, contrast and input over DDC/CI (slow: seconds)
  watch              One line per display change (plug, unplug, mode), until stopped
  watch show         One line per change of the show (what `state` tells, but for running
                     digits: `ends_at` says when they reach zero), and one when Seraphim
                     isn't running; it doesn't start it
  profiles           Saved setups, how many of their displays are connected, how many
                     display settings differ, and whether one is the current setup
  queue <setup>      What loading the setup would change (the Queue)
  validate <setup>   Ask Windows whether it would accept that setup (changes nothing)
  edid <display>     A display's EDID (by id or display number): hex and decoded
  version            seraphim-cli's version (-V; plain with --format table); the
                     running app's: `state`
  completions powershell
                     Tab completion for PowerShell: add
                     `seraphim-cli completions powershell | Out-String | Invoke-Expression`
                     to your $PROFILE
  help               This text

Projector (PJLink, on the local network only; every line sent and received is in
`transcript`, the password never; --format table reads best at a terminal):
  projector <address> [probe]         What it says about itself: maker, model, name,
                                      power, errors, lamp hours, inputs; class 2's
                                      serial number, checked against the displays' EDID
  projector <address> status          Power, errors, lamp hours, A/V mute
  projector <address> on [--wait]     Switch on; --wait follows it until it's on
  projector <address> standby [--wait]
                                      To standby; --wait follows it until it's there
  projector <address> send <request>  One request as typed: \"%1POWR ?\", \"INPT 31\"
  <address> is 192.168.1.40, 192.168.1.40:4352 or a name. The password, when the
  projector asks for one: --password-stdin (the first line of input), else the
  SERAPHIM_PJLINK_PASSWORD environment variable, else asked for at the terminal.
  --timeout <s> waits longer for an answer (default 5).

Control (the running Seraphim acts; <display> is a number, a virtual screen's letter
(A), an id, all or audience):
  panic [on|off|toggle]               The panic button: the audience screens (all when none
                                      is marked) to black and the sound muted
  blackout <display> [on|off|toggle]
  blackout others <display> [on|off|toggle]
                                      Every screen but this one to black, or back
  pattern <display> <name|none>       grid, charuco, color_bars, sync, black, white, gray, noise,
                                      or 07 … 99: your own (assets\\patterns\\07_….svg)
  media <display> <1-4|off>           The media in place 1-4 of the Show panel on the
                                      screen, Live; off takes it off
  media <display> camera [<name>]     A camera as the media, Live; part of its name will
                                      do when only one camera has it (\"usb\"); no name:
                                      the only camera there is
  media <display> open <file|link>    A picture or video file, or a web link (mpv and
                                      yt-dlp), Live; it takes an empty media place, else
                                      the last one
  media <display> play | pause | loop | mute | white [on|off|toggle]
                  | volume <0-200> | fit <fit|cover|stretch|tile> | size <10-1000>
                  | seek <seconds|1:30> | position <x> <y> | position center
                  | rotate <-360-360> | mirror <horizontal|vertical|none>
                                      How that screen's media plays and lies (white: the
                                      ground round it; volume: the video's own; position:
                                      pixels right and down from the center; rotate:
                                      degrees clockwise)
  media <display> subtitles <file|track <n>|off>
                                      That screen's video's: a file (.srt, .ass, .ssa,
                                      .vtt) or a track in it (with mpv)
  mask <display> <shape|off>          Black bars round a shape (16:9, 2.39:1), Live
  mask <display> white [on|off|toggle]
                                      The bars white, or black
  cameras                             The cameras, devices that share theirs too, and the one in use
  audience <display> [on|off|toggle]
  timer <display> 15 | 7m30 | 18:30 | 0 | start 15m | to 18:30 | stopwatch | lap | clock
                  | set 15 | add 5m | sub 1m | pause | reset | message <text>
                  | white [on|off|toggle] | off
                                      (0: a stopwatch; lap: its lap; set: not started,
                                      pause starts it; white: its ground)
  clear <display> [timer|media|mask|pattern|all]
                                      Empty a section, or all of them (Clear Everything);
                                      a blackout stays
  cue <heads-up|times-up|fade-out> [on|off|toggle]
                                      What a countdown does by itself as it ends
  sound <n> [back|stop|loop [on|off|toggle]]
                                      Soundboard button n (1-99): play it (a playlist:
                                      the next entry), back, stop, Loop
  sound 0 [play|stop|shuffle]         The waiting music: on or off (as Ctrl+0), play or
                                      stop it, or a new piece (as holding button 0)
  sound stop all                      Stop every sound, the music too (Ctrl+Shift+0)
  volume <0-100>                      The PC's volume
  mute [on|off|toggle]                The PC's sound
  sync settings <display> [on|off|toggle]
                                      on: every display takes this one's timer, media,
                                      masks and patterns, and is set together with it
  sync videos <display> [on|off|toggle]
                                      on: displays whose videos are as long play them in
                                      sync, from where this one's is (with mpv)
  sync offset <seconds>               Move the Sync pattern's click (-0.5 to 0.5; -0.12:
                                      12 hundredths earlier)
  live <display> <timer|media|mask|pattern|all> [on|off|toggle]
                                      on: Live; off: in Preview (the screen keeps what it shows)
  live focused | clear focused        The section with the Show panel's focus (`focused`
                                      also takes a display's or a section's place)
  focus [<display>] <timer|media|mask|pattern|next|back|off> [--front]
                                      Move the Show panel's focus, opening the panel on
                                      that display if needed; no display: where it is.
                                      The keyboard stays where it was; --front brings
                                      Seraphim to the front with it. `state` and `watch
                                      show` tell the focus: `show_panel`
  preview [on|off|toggle]             The Show panel's Preview: off puts everything Live
                                      and throws away what waited in Preview
  profile load <name>                 Stage the setup in Seraphim (as Load Setup)
  profile save <name>                 Save the displays as they are as a setup, and make it
                                      the current one; over one of that name with --replace
  profile delete <name>               Delete the saved setup
  reset [queue|preview|blackouts]     A known start for a script: the Queue emptied,
                                      what waits in Preview thrown away, every blackout
                                      (the panic button's too) lifted; or only the one named
  state                               What every screen shows (layers, clock, media;
                                      sections in Preview: `preview`, those holding
                                      something: `waiting`), what the soundboard plays and
                                      loops, the music, the Sync offset, whether
                                      Preview is on (`preview_on`), how
                                      many display changes are queued (`queued`)
  screenshot <display> <file.png>     That screen as Seraphim draws it, to a new file
             [--replace]              (--replace: over a file already there)
  restart                             Seraphim saves, starts again and quits
  quit                                Seraphim quits (settings and the show saved; changes
                                      waiting in the Queue not applied)
  identify [on|off|toggle]            The big numbers on every screen (Identify)
  demo-display <number> on|off        In the demo only: disconnect a made-up display, or
                                      connect it again
  window show|hide|widget             The full window in front, into the tray, or the widget
  setting [<name> [<value>]]          Read every setting it takes, one, or set one:
                                      hide_from_capture, check_updates, start_with_windows,
                                      remember_geometry, widget_transparent,
                                      windows_follow, maximize_across (on|off),
                                      update_channel (stable|prerelease), fade_ms,
                                      keep_awake (on|off), timer_warning_min (0:
                                      automatic)
  brightness <display> <0-100>        Over DDC/CI, as the Inspector's sliders (displays
  contrast <display> <0-100>          that don't answer DDC/CI: failed)
  update check                        Ask GitHub for the newest release now: current,
                                      latest, newer (needs update checks on, in a release)
  update [--wait]                     The same; when newer, download it, check it,
                                      install it and restart into it (installing: true);
                                      --wait: return once the new version answers

Options:
  --demo        Made-up displays (as `seraphim.exe --demo`), no system access
  --data <dir>  Folder holding seraphim.conf.toml and profiles\\ (default: Seraphim's own)
  --pretty      Indented JSON
  --format      json (default) or table, for people at a terminal
  --start       A control command that only asks or takes something away starts
                Seraphim too (in the tray) when it isn't running
  --wait        update: wait (up to 5 minutes) until the new version answers
  --password-stdin, --timeout <s>
                projector (above); --wait also follows its on and standby
  --            Words only from here on, for one that starts with a dash:
                timer 1 message -- \"- 5 min left -\"

Exit codes: 0 ok, 2 usage, 3 not found, 4 failed, 5 Windows would refuse the setup.
A failed projector command prints its transcript with the error.";

/// Why a command failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// Bad arguments.
    Usage(String),
    /// No such profile or monitor.
    NotFound(String),
    /// Reading the system or files failed.
    Failed(String),
    /// `validate`: Windows wouldn't accept the setup.
    Invalid(String),
}

impl CliError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) => 2,
            Self::NotFound(_) => 3,
            Self::Failed(_) => 4,
            Self::Invalid(_) => 5,
        }
    }

    /// The error reply, for stderr.
    pub fn to_json(&self) -> Value {
        let (code, message) = match self {
            Self::Usage(m) => ("usage", m),
            Self::NotFound(m) => ("not_found", m),
            Self::Failed(m) => ("failed", m),
            Self::Invalid(m) => ("invalid", m),
        };
        json!({ "version": VERSION, "error": { "code": code, "message": message } })
    }
}

/// Why `validate` didn't say yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidateError {
    /// The system wouldn't accept the setup.
    Refused(String),
    /// The check itself failed (a display went away, the system couldn't be read).
    Failed(String),
}

/// Where the monitors come from, and who answers `validate`.
pub trait Source {
    /// The connected monitors.
    ///
    /// # Errors
    /// When the system can't be read; the message says why.
    fn monitors(&self) -> Result<Vec<Monitor>, String>;

    /// Asks the system whether it would accept `targets` (normalised, primary at 0, 0).
    ///
    /// # Errors
    /// [`ValidateError::Refused`] when it wouldn't, [`ValidateError::Failed`] when the
    /// check couldn't be made.
    fn validate(&self, targets: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError>;

    /// DDC/CI values (brightness, contrast, input) by monitor id; monitors that don't
    /// answer are left out. Slow: it talks to each monitor. None by default.
    fn ddc(&self, monitors: &[Monitor]) -> HashMap<String, DdcState> {
        let _ = monitors;
        HashMap::new()
    }

    /// Calls `report` with the monitors now, then after every display change, until it
    /// returns false (or forever). By default, a source that can't watch reports once.
    fn watch(&self, report: &mut dyn FnMut(Result<Vec<Monitor>, String>) -> bool) {
        report(self.monitors());
    }

    /// Sends one request line to the running Seraphim and returns its reply line; `None`
    /// when it isn't running. None by default (demo and other systems).
    fn control(&self, line: &str) -> Option<String> {
        let _ = line;
        None
    }

    /// Starts Seraphim in the tray (no window) when it isn't running, and waits until it
    /// takes requests. `Ok(true)`: started, ask again; `Ok(false)`: it's running but
    /// didn't answer, or there's nothing to start (demo and other systems): don't ask
    /// again, a request may have arrived already.
    ///
    /// # Errors
    /// When it couldn't be started, or didn't come up in time; the message says why.
    fn start(&self) -> Result<bool, String> {
        Ok(false)
    }

    /// Waits `d` between asks (`update --wait`); tests don't.
    fn pause(&self, d: std::time::Duration) {
        std::thread::sleep(d);
    }

    /// Whether [`Self::start`] can start Seraphim at all (not the demo's).
    fn can_start(&self) -> bool {
        false
    }
}

/// `--demo`: the app's made-up monitors; `validate` always agrees.
#[derive(Debug, Clone, Copy, Default)]
pub struct Demo;

impl Source for Demo {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        Ok(seraphim_core::demo::monitors())
    }

    fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
        Ok(())
    }

    fn ddc(&self, monitors: &[Monitor]) -> HashMap<String, DdcState> {
        seraphim_core::demo::ddc(monitors).into_iter().collect()
    }
}

/// How replies are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// One JSON object (or one per line for `watch`): the contract.
    #[default]
    Json,
    /// Aligned columns for people; not for parsing.
    Table,
}

/// Parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub demo: bool,
    pub data: Option<PathBuf>,
    pub pretty: bool,
    pub format: Format,
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    /// `ddc`: also read DDC/CI.
    Monitors {
        ddc: bool,
    },
    Watch,
    /// `watch show`: the running app's `state`, at each change.
    WatchShow,
    Profiles,
    Stage(String),
    Validate(String),
    Edid(String),
    /// Ask the running app to act (`panic`, `blackout`, `pattern`, `audience`, `timer`,
    /// `profile load`). `start`: start Seraphim for it when it isn't running, even for a
    /// request that only asks or takes something away.
    Control {
        request: seraphim_core::control::Request,
        start: bool,
        /// `update --wait`: return once the new version answers.
        wait: bool,
    },
    /// Talk PJLink to a projector (`projector::run`).
    Projector(projector::Args),
    /// `completions powershell`: the tab-completion script.
    Completions,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, CliError> {
        let mut demo = false;
        let mut data = None;
        let mut pretty = false;
        let mut format = Format::Json;
        let mut ddc = false;
        let mut replace = false;
        let mut front = false;
        let mut start = false;
        let mut password_stdin = false;
        let mut wait = false;
        let mut timeout = None;
        let mut words = Vec::new();
        let mut only_words = false;
        let mut it = args.into_iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                _ if only_words => words.push(a),
                "--" => only_words = true,
                "--demo" => demo = true,
                "--pretty" => pretty = true,
                "--ddc" => ddc = true,
                "--replace" => replace = true,
                "--front" => front = true,
                "--start" => start = true,
                "--password-stdin" => password_stdin = true,
                "--wait" => wait = true,
                "--timeout" => {
                    let secs = it
                        .next()
                        .and_then(|s| s.parse::<f64>().ok())
                        .filter(|s| (0.1..=600.0).contains(s))
                        .ok_or_else(|| {
                            CliError::Usage("--timeout needs seconds, 0.1 to 600".into())
                        })?;
                    timeout = Some(std::time::Duration::from_secs_f64(secs));
                }
                "--format" => {
                    format = match it.next().as_deref() {
                        Some("json") => Format::Json,
                        Some("table") => Format::Table,
                        _ => return Err(CliError::Usage("--format needs json or table".into())),
                    };
                }
                "--data" => {
                    let dir = it
                        .next()
                        .ok_or_else(|| CliError::Usage("--data needs a folder".into()))?;
                    data = Some(PathBuf::from(dir));
                }
                "-h" | "--help" => words = vec!["help".to_owned()],
                "-V" | "--version" => words = vec!["version".to_owned()],
                // A negative number (`sync offset -0.12`) is a word, not an option.
                s if s.starts_with('-') && s.parse::<f64>().is_err() => {
                    return Err(CliError::Usage(format!("unknown option {s}")));
                }
                _ => words.push(a),
            }
        }
        let arg = |w: &[String], what: &str| -> Result<String, CliError> {
            match w {
                [_, x] => Ok(x.clone()),
                _ => Err(CliError::Usage(format!("{} needs one {what}", w[0]))),
            }
        };
        let command = match words.first().map(String::as_str) {
            None | Some("help") => Command::Help,
            Some("version") => Command::Version,
            Some("displays") if words.len() == 1 => Command::Monitors { ddc },
            Some("watch") if words.len() == 1 => Command::Watch,
            Some("watch") if words[1..] == ["show"] => Command::WatchShow,
            Some("profiles") if words.len() == 1 => Command::Profiles,
            Some("queue") => Command::Stage(arg(&words, "profile name")?),
            Some("validate") => Command::Validate(arg(&words, "profile name")?),
            Some("edid") => Command::Edid(arg(&words, "display id or number")?),
            Some("projector") => Command::Projector(projector::Args::parse(
                &words[1..],
                password_stdin,
                wait,
                timeout,
            )?),
            Some("completions") => match arg(&words, "shell (powershell)")?.as_str() {
                "powershell" | "pwsh" => Command::Completions,
                other => {
                    return Err(CliError::Usage(format!(
                        "completions for {other}: only powershell"
                    )));
                }
            },
            Some(
                "panic" | "blackout" | "pattern" | "audience" | "timer" | "live" | "preview"
                | "profile" | "state" | "screenshot" | "sound" | "media" | "mask" | "sync"
                | "cameras" | "reset" | "restart" | "update" | "quit" | "identify" | "demo-display"
                | "window" | "setting" | "brightness" | "contrast" | "clear" | "cue" | "volume"
                | "mute" | "focus",
            ) => {
                let mut request = seraphim_core::control::parse(&words).map_err(CliError::Usage)?;
                // The app saves where it's told: a path from here, made whole.
                if let seraphim_core::control::Request::Screenshot {
                    path, replace: r, ..
                } = &mut request
                {
                    *path = absolute(path)?;
                    *r = replace;
                }
                if let seraphim_core::control::Request::MediaOpen { source, .. } = &mut request
                    && !seraphim_core::video::is_stream(source)
                {
                    *source = absolute(source)?;
                }
                if let seraphim_core::control::Request::MediaSet {
                    change:
                        seraphim_core::control::MediaChange::Subtitles(
                            seraphim_core::subtitles::Subtitles::File(file),
                        ),
                    ..
                } = &mut request
                {
                    *file = absolute(file)?;
                }
                if let seraphim_core::control::Request::ProfileSave { replace: r, .. } =
                    &mut request
                {
                    *r = replace;
                }
                if let seraphim_core::control::Request::Focus { front: f, .. } = &mut request {
                    *f = front;
                }
                Command::Control {
                    request,
                    start,
                    wait,
                }
            }
            Some("watch") => {
                return Err(CliError::Usage("watch takes nothing, or show".into()));
            }
            Some(w @ ("displays" | "profiles")) => {
                return Err(CliError::Usage(format!("{w} takes no arguments")));
            }
            Some(other) => {
                return Err(CliError::Usage(match did_you_mean(other) {
                    Some(near) => format!("unknown command {other} (did you mean {near}?)"),
                    None => format!("unknown command {other}"),
                }));
            }
        };
        if (password_stdin || timeout.is_some()) && !matches!(command, Command::Projector(_)) {
            return Err(CliError::Usage(
                "--password-stdin and --timeout go with projector".into(),
            ));
        }
        if ddc && !matches!(command, Command::Monitors { .. }) {
            return Err(CliError::Usage("--ddc goes with displays".into()));
        }
        if start && !matches!(command, Command::Control { .. }) {
            return Err(CliError::Usage(
                "--start goes with a control command".into(),
            ));
        }
        let is_screenshot = matches!(
            command,
            Command::Control {
                request: seraphim_core::control::Request::Screenshot { .. },
                ..
            }
        );
        let is_update = matches!(
            command,
            Command::Control {
                request: seraphim_core::control::Request::UpdateCheck { install: true },
                ..
            }
        );
        if wait && !is_update && !matches!(command, Command::Projector(_)) {
            return Err(CliError::Usage(
                "--wait goes with update, or projector on or standby".into(),
            ));
        }
        let is_focus = matches!(
            command,
            Command::Control {
                request: seraphim_core::control::Request::Focus { .. },
                ..
            }
        );
        if front && !is_focus {
            return Err(CliError::Usage("--front goes with focus".into()));
        }
        let is_save = matches!(
            command,
            Command::Control {
                request: seraphim_core::control::Request::ProfileSave { .. },
                ..
            }
        );
        if replace && !is_screenshot && !is_save {
            return Err(CliError::Usage(
                "--replace goes with screenshot or profile save".into(),
            ));
        }
        Ok(Self {
            demo,
            data,
            pretty,
            format,
            command,
        })
    }
}

/// Every command `seraphim-cli` takes, first word only.
pub const COMMANDS: &[&str] = &[
    "displays",
    "watch",
    "profiles",
    "queue",
    "validate",
    "edid",
    "projector",
    "version",
    "completions",
    "help",
    "panic",
    "blackout",
    "pattern",
    "media",
    "cameras",
    "mask",
    "audience",
    "timer",
    "clear",
    "cue",
    "sound",
    "volume",
    "mute",
    "sync",
    "live",
    "focus",
    "preview",
    "profile",
    "reset",
    "state",
    "screenshot",
    "restart",
    "quit",
    "identify",
    "demo-display",
    "window",
    "setting",
    "brightness",
    "contrast",
    "update",
];

/// The command `word` was most likely meant to be: the nearest by edits, at most two away
/// (and fewer than the word is long), or one it begins.
fn did_you_mean(word: &str) -> Option<&'static str> {
    let word = word.to_ascii_lowercase();
    if word.len() >= 3
        && let Some(c) = COMMANDS.iter().find(|c| c.starts_with(&word))
    {
        return Some(c);
    }
    COMMANDS
        .iter()
        .map(|c| (edits(&word, c), *c))
        .filter(|(d, _)| *d <= 2 && *d < word.len())
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

/// Levenshtein distance: insertions, deletions and substitutions to turn `a` into `b`.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// `path` from the current folder, if it isn't whole already.
fn absolute(path: &str) -> Result<String, CliError> {
    std::path::absolute(path)
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| CliError::Usage(format!("{path}: {e}")))
}

/// Sends a request to the running app and turns its answer into a reply or an error.
fn control(
    source: &dyn Source,
    request: &seraphim_core::control::Request,
    start: bool,
) -> Result<Value, CliError> {
    use seraphim_core::control::{Envelope, MediaChange, Reply, Request, VERSION as WIRE};
    use seraphim_core::subtitles::Subtitles;
    // Looked for here: a network folder that's away would hold Seraphim's window up.
    let file = match request {
        Request::MediaOpen { source, .. } if !seraphim_core::video::is_stream(source) => {
            Some(source)
        }
        Request::MediaSet {
            change: MediaChange::Subtitles(Subtitles::File(f)),
            ..
        } => Some(f),
        _ => None,
    };
    if let Some(f) = file.filter(|f| !std::path::Path::new(f).is_file()) {
        return Err(CliError::NotFound(format!("{f}: no such file")));
    }
    let line = serde_json::to_string(&Envelope {
        version: WIRE,
        request: request.clone(),
    })
    .map_err(|e| CliError::Failed(e.to_string()))?;
    let answer = match source.control(&line) {
        Some(answer) => answer,
        None if !start && !request.starts_seraphim() => {
            return Err(CliError::NotFound(if source.can_start() {
                "Seraphim isn't running (--start starts it)".into()
            } else {
                "Seraphim isn't running".into()
            }));
        }
        None => match source.start() {
            Ok(true) => source
                .control(&line)
                .ok_or_else(|| CliError::Failed("Seraphim started but didn't answer".into()))?,
            Ok(false) if source.can_start() => {
                return Err(CliError::Failed(
                    "Seraphim is running but didn't answer".into(),
                ));
            }
            Ok(false) => return Err(CliError::NotFound("Seraphim isn't running".into())),
            Err(e) => {
                return Err(CliError::NotFound(format!(
                    "Seraphim isn't running and couldn't be started: {e}"
                )));
            }
        },
    };
    let reply: Reply = serde_json::from_str(&answer)
        .map_err(|e| CliError::Failed(format!("unexpected answer: {e}")))?;
    match reply.error {
        None if reply.ok => Ok(match reply.data {
            Some(data) => json!({ "version": VERSION, "ok": true, "data": data }),
            None => json!({ "version": VERSION, "ok": true }),
        }),
        Some((code, why)) if code == "not_found" => Err(CliError::NotFound(why)),
        Some((_, why)) => Err(CliError::Failed(why)),
        None => Err(CliError::Failed("refused".into())),
    }
}

/// `completions powershell`: registers tab completion for `seraphim-cli` (commands,
/// their words, monitor numbers and profile names, asked of `seraphim-cli` itself).
pub const COMPLETIONS: &str = include_str!("completions.ps1");

/// How long `update --wait` waits for the new version, and how often it asks.
const WAIT_FOR_UPDATE: std::time::Duration = std::time::Duration::from_secs(300);
const WAIT_STEP: std::time::Duration = std::time::Duration::from_secs(2);

/// `update --wait`: asks the running app for its version until it is no older than
/// `latest` (the old one quits and the installer starts the new one; in between nothing
/// answers). A release's tag and the version it reports may differ only by a test
/// suffix (`v0.4.15-beta`, `v0.4.15`). The `update` reply comes back with
/// `"installed": true`. It ends early when the running one says its update failed.
fn wait_for(source: &dyn Source, latest: &str, mut reply: Value) -> Result<Value, CliError> {
    use seraphim_core::control::{Envelope, Request, VERSION as WIRE};
    let line = serde_json::to_string(&Envelope {
        version: WIRE,
        request: Request::State,
    })
    .map_err(|e| CliError::Failed(e.to_string()))?;
    // Counted in steps and in time: an ask the app is slow to answer takes time too.
    let deadline = std::time::Instant::now() + WAIT_FOR_UPDATE;
    let steps = WAIT_FOR_UPDATE.as_secs() / WAIT_STEP.as_secs();
    for _ in 0..steps {
        source.pause(WAIT_STEP);
        let state = source
            .control(&line)
            .and_then(|a| serde_json::from_str::<Value>(&a).ok())
            .unwrap_or_default();
        if let Some(running) = state["data"]["version"].as_str() {
            if !seraphim_core::update::is_newer(latest, running) {
                reply["data"]["installed"] = json!(true);
                return Ok(reply);
            }
            if state["data"]["update"]["step"] == "failed" {
                return Err(CliError::Failed(format!(
                    "the update to {latest} failed, and {running} still runs: Settings > About says why"
                )));
            }
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
    }
    Err(CliError::Failed(format!(
        "{latest} didn't answer within {} minutes",
        WAIT_FOR_UPDATE.as_secs() / 60
    )))
}

/// The `version` reply: the contract's version and Seraphim's.
pub fn version() -> Value {
    json!({ "version": VERSION, "seraphim": seraphim_core::VERSION })
}

/// Runs a command. `data` is the folder with `seraphim.conf.toml` and `profiles\`, if known.
pub fn run(command: &Command, source: &dyn Source, data: Option<&Path>) -> Result<Value, CliError> {
    let settings = data.map(read_settings).unwrap_or_default();
    match command {
        Command::Help | Command::Version => Ok(version()),
        Command::Monitors { ddc } => {
            let monitors = monitors(source, &settings)?;
            let ddc = ddc.then(|| source.ddc(&monitors));
            Ok(monitors_reply(&monitors, ddc.as_ref()))
        }
        Command::Watch | Command::WatchShow => Err(CliError::Usage(
            "watch streams replies: use the watch functions".into(),
        )),
        Command::Projector(_) => Err(CliError::Usage(
            "projector talks to the network: use projector::run".into(),
        )),
        Command::Profiles => {
            let monitors = monitors(source, &settings)?;
            let (profiles, unreadable) = read_profiles(data);
            let list: Vec<Value> = profiles
                .iter()
                .map(|p| {
                    let m = seraphim_core::profiles::match_monitors(
                        p,
                        &monitors,
                        settings.profiles.match_by,
                    );
                    // Joins live in the running app, not on disk: only the display
                    // settings are compared (the profile's own joins count as in effect).
                    let differences = seraphim_core::profiles::differences(
                        p,
                        &monitors,
                        &p.joins,
                        settings.profiles.match_by,
                    );
                    json!({
                        "name": p.name,
                        "displays": p.displays.len(),
                        "connected": m.pairs.len(),
                        "missing": m.missing.len(),
                        "differences": differences,
                        "current": m.missing.is_empty() && differences == 0,
                    })
                })
                .collect();
            Ok(json!({ "version": VERSION, "profiles": list, "unreadable": unreadable }))
        }
        Command::Stage(name) => {
            let monitors = monitors(source, &settings)?;
            let (staging, missing) = stage(name, &monitors, data, settings.profiles.match_by)?;
            let changes: Vec<ChangeOut> = staging
                .changes(&monitors)
                .iter()
                .map(|c| ChangeOut::new(c, &monitors))
                .collect();
            Ok(json!({
                "version": VERSION,
                "profile": name,
                "missing": missing,
                "changes": changes,
            }))
        }
        Command::Validate(name) => {
            let monitors = monitors(source, &settings)?;
            let (staging, _) = stage(name, &monitors, data, settings.profiles.match_by)?;
            let targets: Vec<(TargetRef, MonitorSetup)> = staging
                .normalized()
                .into_iter()
                .filter_map(|t| {
                    monitors
                        .iter()
                        .find(|m| m.key == t.key)
                        .map(|m| (m.target, t))
                })
                .collect();
            let changes = staging.changes(&monitors).len();
            source.validate(&targets).map_err(|e| match e {
                ValidateError::Refused(m) => CliError::Invalid(m),
                ValidateError::Failed(m) => CliError::Failed(m),
            })?;
            Ok(json!({
                "version": VERSION,
                "profile": name,
                "changes": changes,
                "valid": true,
            }))
        }
        Command::Control {
            request,
            start,
            wait,
        } => {
            let reply = control(source, request, *start)?;
            if *wait && reply["data"]["installing"] == true {
                let latest = reply["data"]["latest"].as_str().unwrap_or_default();
                return wait_for(source, latest, reply.clone());
            }
            Ok(reply)
        }
        Command::Completions => Ok(json!({ "version": VERSION, "script": COMPLETIONS })),
        Command::Edid(which) => {
            let monitors = monitors(source, &settings)?;
            let m = monitors
                .iter()
                .find(|m| m.key.id() == *which || m.number.to_string() == *which)
                .ok_or_else(|| CliError::NotFound(format!("no connected display {which}")))?;
            Ok(json!({
                "version": VERSION,
                "id": m.key.id(),
                "number": m.number,
                "hex": m.edid_raw.as_deref().map(hex),
                "decoded": m.edid.as_ref().map(EdidOut::new),
            }))
        }
    }
}

/// `watch`: a `monitors` reply now and after every display change that changes it.
///
/// Each goes to `emit` with `"event": "displays"`, or `"event": "error"` when the system
/// can't be read; until `emit` returns false.
pub fn watch(source: &dyn Source, data: Option<&Path>, emit: &mut dyn FnMut(Value) -> bool) {
    let settings = data.map(read_settings).unwrap_or_default();
    let mut last: Option<Value> = None;
    source.watch(&mut |report| {
        let v = match report {
            Ok(mut monitors) => {
                with_prefs(&mut monitors, &settings);
                let mut v = monitors_reply(&monitors, None);
                v["event"] = json!("displays");
                v
            }
            Err(e) => json!({ "version": VERSION, "event": "error", "message": e }),
        };
        // Windows also reports changes that leave the monitors as they were.
        if last.as_ref() == Some(&v) {
            return true;
        }
        last = Some(v.clone());
        emit(v)
    });
}

/// How often `watch show` asks: soon enough for a button's light, little work for the app.
const SHOW_STEP: std::time::Duration = std::time::Duration::from_millis(500);

/// `watch show`: the running app's `state` now and after every change of it.
///
/// Each goes to `emit` with `"event": "show"`; `"event": "not_running"` while Seraphim
/// doesn't run (it isn't started), `"event": "error"` when it answers with one; until
/// `emit` returns false.
pub fn watch_show(source: &dyn Source, emit: &mut dyn FnMut(Value) -> bool) {
    let mut last: Option<Value> = None;
    loop {
        let v = match control(source, &seraphim_core::control::Request::State, false) {
            Ok(mut v) => {
                v["event"] = json!("show");
                v
            }
            Err(CliError::NotFound(_)) => json!({ "version": VERSION, "event": "not_running" }),
            Err(e) => {
                json!({ "version": VERSION, "event": "error", "message": e.to_json()["error"]["message"] })
            }
        };
        let told = only_the_show(v.clone());
        if last.as_ref() != Some(&told) {
            last = Some(told);
            if !emit(v) {
                return;
            }
        }
        source.pause(SHOW_STEP);
    }
}

/// A `state` reply without what changes by itself, or with the show as it was: its clocks'
/// digits, and which app has the keyboard.
fn only_the_show(mut v: Value) -> Value {
    if let Some(panel) = v["data"]
        .get_mut("show_panel")
        .and_then(Value::as_object_mut)
    {
        panel.remove("keyboard");
    }
    for list in ["screens", "virtual_screens"] {
        let screens = v["data"].get_mut(list).and_then(Value::as_array_mut);
        for s in screens.into_iter().flatten() {
            if let Some(clock) = s.get_mut("clock").and_then(Value::as_object_mut) {
                clock.remove("digits");
            }
        }
    }
    v
}

/// The `monitors` reply, with DDC/CI values when read.
fn monitors_reply(monitors: &[Monitor], ddc: Option<&HashMap<String, DdcState>>) -> Value {
    let list: Vec<MonitorOut> = monitors
        .iter()
        .map(|m| {
            let mut out = MonitorOut::new(m);
            out.ddc = ddc.map(|d| d.get(&m.key.id()).map(DdcOut::new));
            out
        })
        .collect();
    json!({ "version": VERSION, "displays": list })
}

/// The monitors, with the user's nicknames and size overrides as in the app.
fn monitors(source: &dyn Source, settings: &Settings) -> Result<Vec<Monitor>, CliError> {
    let mut monitors = source.monitors().map_err(CliError::Failed)?;
    with_prefs(&mut monitors, settings);
    Ok(monitors)
}

fn with_prefs(monitors: &mut [Monitor], settings: &Settings) {
    // Keys as the app has them: monitors that once shared a serial keep their port.
    seraphim_core::model::remember_shared_serials(monitors, &mut settings.shared_serials());
    for m in monitors.iter_mut() {
        if let Some(p) = settings.monitors.get(&m.key.id()) {
            m.nickname.clone_from(&p.nickname);
            m.size_override_mm = p.size_mm;
        }
    }
}

/// `seraphim.conf.toml`, read only (a broken file is left alone, not moved aside).
fn read_settings(data: &Path) -> Settings {
    std::fs::read_to_string(data.join(seraphim_core::paths::SETTINGS_FILE))
        .ok()
        .and_then(|t| Settings::from_toml(&t).ok())
        .map(|(s, _)| s)
        .unwrap_or_default()
}

/// Every readable profile, sorted by name, and the files that weren't. Read only: unlike
/// `ProfileStore::load_all`, nothing is renamed.
fn read_profiles(data: Option<&Path>) -> (Vec<Profile>, Vec<String>) {
    let mut profiles = Vec::new();
    let mut unreadable = Vec::new();
    let Some(dir) = data.map(|d| d.join("profiles")) else {
        return (profiles, unreadable);
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return (profiles, unreadable);
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| Profile::from_toml(&t).map_err(|e| e.to_string()))
        {
            Ok(p) => profiles.push(p),
            Err(e) => unreadable.push(format!("{name}: {e}")),
        }
    }
    profiles.sort_by_key(|p| p.name.to_lowercase());
    (profiles, unreadable)
}

/// Stages profile `name` on the connected monitors; also returns how many of its
/// monitors aren't connected.
fn stage(
    name: &str,
    monitors: &[Monitor],
    data: Option<&Path>,
    by: MatchBy,
) -> Result<(Staging, usize), CliError> {
    let (profiles, _) = read_profiles(data);
    let profile = profiles
        .iter()
        .find(|p| p.name == name)
        .or_else(|| profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name)))
        .ok_or_else(|| CliError::NotFound(format!("no profile named {name:?}")))?;
    let mut staging = Staging::new(monitors);
    let missing = staging.stage_profile(profile, monitors, by);
    Ok((staging, missing))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Serialize)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Serialize)]
struct ModeOut {
    width: u32,
    height: u32,
    refresh_hz: f64,
}

impl From<seraphim_core::model::Mode> for ModeOut {
    fn from(m: seraphim_core::model::Mode) -> Self {
        Self {
            width: m.width,
            height: m.height,
            refresh_hz: f64::from(m.refresh_mhz) / 1000.0,
        }
    }
}

#[derive(Serialize)]
struct MonitorOut {
    /// Stable across reboots and ports: the key in seraphim.conf.toml and profiles.
    id: String,
    /// Windows' "Display N".
    number: u32,
    name: String,
    manufacturer: String,
    model: String,
    nickname: Option<String>,
    primary: bool,
    rect: Rect,
    mode: ModeOut,
    native: Option<ModeOut>,
    rotation_degrees: u16,
    scale_pct: Option<u16>,
    hdr_supported: bool,
    hdr_enabled: bool,
    /// Display number of the monitor this one mirrors.
    mirror_of: Option<u32>,
    output: &'static str,
    adapter: Option<String>,
    /// What sits between the computer and the monitor; null when nothing Windows can see.
    through: Option<ThroughOut>,
    size_mm: Option<(f64, f64)>,
    diagonal_in: Option<f64>,
    ppi: Option<f64>,
    /// With `--ddc`: the values, or null when the monitor didn't answer. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    ddc: Option<Option<DdcOut>>,
}

/// A dock or adapter between the computer and a monitor (`Monitor::link`).
#[derive(Serialize)]
struct ThroughOut {
    /// usb-graphics, usb-tunnel or converter
    kind: &'static str,
    /// USB graphics: the dock's or adapter's own name, when it reports one.
    #[serde(skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    /// Converter: the monitor input its EDID belongs to (the computer sends `output`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "display_input")]
    monitor_input: Option<&'static str>,
}

impl ThroughOut {
    fn new(link: &Link) -> Option<Self> {
        let (kind, device, monitor_input) = match link {
            Link::Direct => return None,
            Link::UsbGraphics { device } => ("usb-graphics", device.clone(), None),
            Link::UsbTunnel => ("usb-tunnel", None, None),
            Link::Converter { to, .. } => ("converter", None, Some(output_name(*to))),
        };
        Some(Self {
            kind,
            device,
            monitor_input,
        })
    }
}

/// DDC/CI values as read (percentages of the monitor's own range).
#[derive(Serialize)]
struct DdcOut {
    brightness_pct: Option<u8>,
    contrast_pct: Option<u8>,
    /// VCP 0x60 input source code.
    input: Option<u16>,
    mccs: Option<String>,
}

impl DdcOut {
    fn new(s: &DdcState) -> Self {
        Self {
            brightness_pct: s.brightness.map(seraphim_core::ddc::Vcp::percent),
            contrast_pct: s.contrast.map(seraphim_core::ddc::Vcp::percent),
            input: s.input,
            mccs: s.mccs.clone(),
        }
    }
}

impl MonitorOut {
    fn new(m: &Monitor) -> Self {
        let round1 = |v: f64| (v * 10.0).round() / 10.0;
        Self {
            id: m.key.id(),
            number: m.number,
            name: m.nickname.clone().unwrap_or_else(|| m.model()),
            manufacturer: m.manufacturer(),
            model: m.full_model(),
            nickname: m.nickname.clone(),
            primary: m.primary,
            rect: Rect {
                x: m.rect.x,
                y: m.rect.y,
                width: m.rect.w,
                height: m.rect.h,
            },
            mode: m.mode.into(),
            native: m.native_mode().map(Into::into),
            rotation_degrees: m.rotation.degrees(),
            scale_pct: m.scale_pct,
            hdr_supported: m.color.hdr_supported,
            hdr_enabled: m.color.hdr_enabled,
            mirror_of: m.mirror_of,
            output: output_name(m.output),
            adapter: m.adapter_name.clone(),
            through: ThroughOut::new(&m.link()),
            size_mm: m.size_mm().map(|(w, h)| (round1(w), round1(h))),
            diagonal_in: m.diagonal_in().map(round1),
            ppi: m.ppi().map(round1),
            ddc: None,
        }
    }
}

fn output_name(o: OutputTech) -> &'static str {
    match o {
        OutputTech::Vga => "vga",
        OutputTech::Dvi => "dvi",
        OutputTech::Hdmi => "hdmi",
        OutputTech::DisplayPort => "displayport",
        OutputTech::DisplayPortEmbedded => "edp",
        OutputTech::DisplayPortUsb => "usb-c",
        OutputTech::Internal => "internal",
        OutputTech::Miracast => "miracast",
        OutputTech::Indirect => "indirect",
        _ => "other",
    }
}

/// One entry of the Queue.
#[derive(Serialize)]
struct ChangeOut {
    /// position, primary, mode, orientation, scale, hdr, mirror
    kind: &'static str,
    #[serde(rename = "display")]
    monitor: String,
    number: Option<u32>,
    from: Value,
    to: Value,
}

impl ChangeOut {
    fn new(c: &Change, monitors: &[Monitor]) -> Self {
        let number = |k: &MonitorKey| monitors.iter().find(|m| &m.key == k).map(|m| m.number);
        let (kind, from, to) = match c {
            Change::Position { from, to, .. } => (
                "position",
                json!({ "x": from.0, "y": from.1 }),
                json!({ "x": to.0, "y": to.1 }),
            ),
            Change::Primary { .. } => ("primary", json!(false), json!(true)),
            Change::Mode { from, to, .. } => (
                "mode",
                serde_json::to_value(ModeOut::from(*from)).unwrap_or_default(),
                serde_json::to_value(ModeOut::from(*to)).unwrap_or_default(),
            ),
            Change::Orientation { from, to, .. } => {
                ("orientation", json!(from.degrees()), json!(to.degrees()))
            }
            Change::Scale { from, to, .. } => ("scale", json!(from), json!(to)),
            Change::Hdr { on, .. } => ("hdr", json!(!on), json!(on)),
            // Display numbers: the one it mirrors now, and after; null is extended.
            // Never in a profile's own changes (only the app's Queue has it).
            Change::Forget { .. } => ("forget", json!(null), json!(null)),
            Change::Relocate { by, .. } => {
                ("relocate", json!(null), json!({ "x": by.0, "y": by.1 }))
            }
            Change::Plan { name, .. } => ("plan", json!(null), json!(name)),
            Change::Match { placeholder, .. } => ("match", json!(placeholder.id()), json!(null)),
            Change::Prepare { .. } => ("prepare", json!(null), json!(null)),
            Change::Mirror { key, of } => (
                "mirror",
                json!(
                    monitors
                        .iter()
                        .find(|m| &m.key == key)
                        .and_then(|m| m.mirror_of)
                ),
                json!(of.as_ref().and_then(number)),
            ),
        };
        Self {
            kind,
            monitor: c.key().id(),
            number: number(c.key()),
            from,
            to,
        }
    }
}

#[derive(Serialize)]
struct EdidOut {
    manufacturer: String,
    product_code: u16,
    name: Option<String>,
    week: Option<u8>,
    year: Option<u16>,
    version: String,
    bit_depth: Option<u8>,
    size_cm: Option<(u8, u8)>,
    image_size_mm: Option<(u16, u16)>,
    preferred: Option<ModeOut>,
    vertical_hz: Option<(u16, u16)>,
    extensions: u8,
    cta: bool,
    displayid: bool,
    hdr_max_nits: Option<f32>,
    hdr_min_nits: Option<f32>,
    checksum_ok: bool,
}

impl EdidOut {
    fn new(e: &Edid) -> Self {
        Self {
            manufacturer: e.manufacturer.clone(),
            product_code: e.product_code,
            name: e.name.clone(),
            week: e.week,
            year: e.year,
            version: format!("{}.{}", e.version.0, e.version.1),
            bit_depth: e.bit_depth,
            size_cm: e.size_cm,
            image_size_mm: e.image_size_mm,
            preferred: e.preferred.map(|t| ModeOut {
                width: t.width,
                height: t.height,
                refresh_hz: f64::from(t.refresh_mhz) / 1000.0,
            }),
            vertical_hz: e.range.map(|r| (r.min_v_hz, r.max_v_hz)),
            extensions: e.extension_count,
            cta: e.has_cta,
            displayid: e.has_displayid,
            hdr_max_nits: e.hdr.as_ref().and_then(|h| h.max_nits),
            hdr_min_nits: e.hdr.as_ref().and_then(|h| h.min_nits),
            checksum_ok: e.checksum_ok,
        }
    }
}
