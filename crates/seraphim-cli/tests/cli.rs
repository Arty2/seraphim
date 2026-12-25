//! The CLI's JSON contract, with the demo monitors and a temporary data folder.

use std::path::{Path, PathBuf};
use std::process::Command as Process;

use seraphim_cli::{Args, CliError, Command, Demo, Source, ValidateError, run};
use seraphim_core::model::{Monitor, Rotation, TargetRef};
use seraphim_core::profiles::Profile;
use seraphim_core::staging::MonitorSetup;
use serde_json::Value;

/// A data folder with two profiles: "Desk" (the demo setup with display 1 turned to
/// portrait) and "Elsewhere" (monitors that aren't connected), plus a broken file.
fn data_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("seraphim-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let profiles = dir.join("profiles");
    std::fs::create_dir_all(&profiles).unwrap();
    let mut ms = seraphim_core::demo::monitors();
    let one = ms.iter_mut().find(|m| m.number == 1).unwrap();
    one.rotation = Rotation::Portrait;
    (one.mode.width, one.mode.height) = (one.mode.height, one.mode.width);
    (one.rect.w, one.rect.h) = (one.rect.h, one.rect.w);
    let desk = Profile::from_current("Desk", &ms);
    std::fs::write(profiles.join("desk.toml"), desk.to_toml()).unwrap();
    let mut away = ms.clone();
    for m in &mut away {
        m.key = seraphim_core::model::MonitorKey::new("XYZ", 1, Some(m.number + 900), None, "");
    }
    let away = Profile::from_current("Elsewhere", &away[..2]);
    std::fs::write(profiles.join("away.toml"), away.to_toml()).unwrap();
    std::fs::write(profiles.join("broken.toml"), "name = ").unwrap();
    dir
}

fn args(words: &[&str]) -> Result<Args, CliError> {
    Args::parse(words.iter().map(|s| (*s).to_owned()))
}

#[test]
fn displays_lists_the_demo_setup() {
    let v = run(&Command::Monitors { ddc: false }, &Demo, None).unwrap();
    assert_eq!(v["version"], 2);
    let list = v["displays"].as_array().unwrap();
    assert_eq!(list.len(), seraphim_core::demo::monitors().len());
    let primary: Vec<&Value> = list.iter().filter(|m| m["primary"] == true).collect();
    assert_eq!(primary.len(), 1, "exactly one primary");
    // Every monitor has a stable id and a positive mode.
    for m in list {
        assert!(m["id"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(m["mode"]["width"].as_u64().unwrap() > 0);
        assert!(m["mode"]["refresh_hz"].as_f64().unwrap() > 0.0);
    }
    // Neither projector is behind an adapter.
    for number in [2, 3] {
        let projector = list.iter().find(|m| m["number"] == number).unwrap();
        assert!(projector["through"].is_null(), "display {number}");
    }
    // One monitor hangs off a USB dock, by name; the primary is direct.
    assert!(list.iter().any(|m| {
        m["through"]["kind"] == "usb-graphics"
            && m["through"]["device"]
                .as_str()
                .is_some_and(|d| !d.is_empty())
    }));
    assert!(primary[0]["through"].is_null());
}

#[test]
fn displays_name_a_dongle() {
    /// The demo's displays, the left projector on a USB-C to HDMI dongle: the computer
    /// sends DisplayPort, and its EDID is its HDMI input's.
    struct Dongle;
    impl Source for Dongle {
        fn monitors(&self) -> Result<Vec<Monitor>, String> {
            let mut ms = seraphim_core::demo::monitors();
            let hdmi = ms.iter().find(|m| m.number == 3).unwrap().edid.clone();
            let left = ms.iter_mut().find(|m| m.number == 2).unwrap();
            left.output = seraphim_core::model::OutputTech::DisplayPortUsb;
            left.edid = hdmi;
            Ok(ms)
        }
        fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
            Ok(())
        }
    }
    let v = run(&Command::Monitors { ddc: false }, &Dongle, None).unwrap();
    let list = v["displays"].as_array().unwrap();
    let projector = list.iter().find(|m| m["number"] == 2).unwrap();
    assert_eq!(projector["through"]["kind"], "converter");
    assert_eq!(projector["through"]["display_input"], "hdmi");
}

#[test]
fn profiles_count_connected_and_missing() {
    let dir = data_dir("profiles");
    let v = run(&Command::Profiles, &Demo, Some(&dir)).unwrap();
    let list = v["profiles"].as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Desk", "Elsewhere"], "sorted by name");
    assert_eq!(list[0]["missing"], 0);
    // Display 1 in portrait: its orientation and its mode.
    assert_eq!(list[0]["differences"], 2);
    assert_eq!(list[0]["current"], false);
    assert_eq!(list[1]["current"], false);
    assert_eq!(list[1]["connected"], 0);
    assert_eq!(list[1]["missing"], 2);
    assert_eq!(v["unreadable"].as_array().unwrap().len(), 1);
    // Read only: nothing renamed or written.
    let files = std::fs::read_dir(dir.join("profiles")).unwrap().count();
    assert_eq!(files, 3);
}

#[test]
fn stage_shows_what_loading_would_change() {
    let dir = data_dir("stage");
    let v = run(&Command::Stage("desk".into()), &Demo, Some(&dir)).unwrap();
    assert_eq!(v["missing"], 0);
    let changes = v["changes"].as_array().unwrap();
    let turn = changes
        .iter()
        .find(|c| c["kind"] == "orientation")
        .expect("the portrait turn is staged");
    assert_eq!(
        (turn["number"].clone(), turn["to"].clone()),
        (1.into(), 90.into())
    );
    // Nothing for a profile that matches what's connected.
    let none = run(&Command::Stage("Elsewhere".into()), &Demo, Some(&dir)).unwrap();
    assert_eq!(none["missing"], 2);
    assert_eq!(none["changes"].as_array().unwrap().len(), 0);
    assert_eq!(
        run(&Command::Stage("Nope".into()), &Demo, Some(&dir)),
        Err(CliError::NotFound("no profile named \"Nope\"".into()))
    );
}

/// A system that refuses every setup.
struct Refusing;

impl Source for Refusing {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        Demo.monitors()
    }

    fn validate(&self, targets: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
        assert!(!targets.is_empty());
        assert!(
            targets
                .iter()
                .any(|(_, t)| t.primary && (t.rect.x, t.rect.y) == (0, 0)),
            "normalised: the primary at 0, 0"
        );
        Err(ValidateError::Refused("no".into()))
    }
}

#[test]
fn validate_reports_a_refusal_with_its_own_exit_code() {
    let dir = data_dir("validate");
    let ok = run(&Command::Validate("Desk".into()), &Demo, Some(&dir)).unwrap();
    assert_eq!(ok["valid"], true);
    let err = run(&Command::Validate("Desk".into()), &Refusing, Some(&dir)).unwrap_err();
    assert_eq!(err, CliError::Invalid("no".into()));
    assert_eq!(err.exit_code(), 5);
    assert_eq!(err.to_json()["error"]["code"], "invalid");
}

#[test]
fn edid_by_number_or_id() {
    let by_number = run(&Command::Edid("1".into()), &Demo, None).unwrap();
    let id = by_number["id"].as_str().unwrap().to_owned();
    let by_id = run(&Command::Edid(id), &Demo, None).unwrap();
    assert_eq!(by_number, by_id);
    assert!(
        by_number["hex"]
            .as_str()
            .is_some_and(|h| h.starts_with("00ffffffffffff00"))
    );
    assert_eq!(by_number["decoded"]["checksum_ok"], true);
    let missing = run(&Command::Edid("99".into()), &Demo, None).unwrap_err();
    assert_eq!(missing.exit_code(), 3);
}

#[test]
fn a_file_that_isnt_there_is_never_asked_for() {
    for words in [
        ["media", "2", "open", "no-such-film.mp4"],
        ["media", "2", "subtitles", "no-such-film.srt"],
    ] {
        let failed = run(&args(&words).unwrap().command, &Demo, None).unwrap_err();
        assert!(
            matches!(&failed, CliError::NotFound(why) if why.contains("no such file")),
            "{failed:?}"
        );
    }
}

#[test]
fn arguments() {
    let a = args(&["--demo", "--pretty", "queue", "Desk"]).unwrap();
    assert!(a.demo && a.pretty);
    assert_eq!(a.command, Command::Stage("Desk".into()));
    assert_eq!(
        args(&["--data", "x", "profiles"]).unwrap().data,
        Some(PathBuf::from("x"))
    );
    assert_eq!(args(&[]).unwrap().command, Command::Help);
    // A file's path is made whole, a link is left as it is.
    for (words, whole) in [
        (["media", "2", "open", "film.mp4"], true),
        (["media", "2", "open", "https://example.com/a"], false),
        (["media", "2", "subtitles", "film.srt"], true),
    ] {
        use seraphim_core::control::{MediaChange, Request};
        let Command::Control { request, .. } = args(&words).unwrap().command else {
            panic!("not a control command")
        };
        let path = match request {
            Request::MediaOpen { source, .. } => source,
            Request::MediaSet {
                change: MediaChange::Subtitles(seraphim_core::subtitles::Subtitles::File(f)),
                ..
            } => f,
            r => panic!("{r:?}"),
        };
        assert_eq!(std::path::Path::new(&path).is_absolute(), whole, "{path}");
        assert!(path.ends_with(words[3]));
    }
    // A negative number is a word, not an unknown option.
    assert!(matches!(
        args(&["sync", "offset", "-0.12"]).unwrap().command,
        Command::Control { .. }
    ));
    let Command::Control { request, .. } =
        args(&["focus", "2", "timer", "--front"]).unwrap().command
    else {
        panic!("not a control command")
    };
    assert!(matches!(
        request,
        seraphim_core::control::Request::Focus { front: true, .. }
    ));
    for bad in [
        &["stage"][..],
        &["live", "focused", "--front"],
        &["displays", "--front"],
        &["displays", "x"],
        &["--data"],
        &["--nope"],
        &["fly"],
    ] {
        let e = args(bad).unwrap_err();
        assert_eq!(e.exit_code(), 2, "{bad:?}");
    }
}

/// Every command the help lists under Control reaches the running app, so none is
/// turned away as unknown before it gets there.
#[test]
fn every_control_command_in_the_help_is_taken() {
    let control = seraphim_cli::USAGE
        .split_once("\nControl")
        .and_then(|(_, rest)| rest.split_once("\nOptions:"))
        .map(|(section, _)| section)
        .expect("the help has a Control section before Options");
    let commands: Vec<&str> = control
        .lines()
        .filter_map(|l| l.strip_prefix("  "))
        .filter(|l| !l.starts_with(' '))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|w| w.chars().all(|c| c.is_ascii_lowercase()))
        .collect();
    assert!(commands.contains(&"preview"), "{commands:?}");
    for command in commands {
        if let Err(CliError::Usage(message)) = args(&[command]) {
            assert!(
                !message.starts_with("unknown command"),
                "{command}: {message}"
            );
        }
    }
}

fn exe() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_seraphim-cli"))
}

#[test]
fn the_binary_prints_json_and_exits_with_the_codes() {
    let out = Process::new(exe())
        .args(["--demo", "displays"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["version"], 2);
    assert!(out.stderr.is_empty());

    let dir = data_dir("binary");
    let out = Process::new(exe())
        .args(["--demo", "--data"])
        .arg(&dir)
        .args(["queue", "Nope"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(out.stdout.is_empty());
    let e: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(e["error"]["code"], "not_found");

    let help = Process::new(exe()).arg("help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Exit codes"));
}

/// A system whose check can't be made (a display went away).
struct Flaky;

impl Source for Flaky {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        Demo.monitors()
    }

    fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
        Err(ValidateError::Failed(
            "a display is no longer connected".into(),
        ))
    }
}

#[test]
fn a_failed_check_is_not_a_refusal() {
    let dir = data_dir("flaky");
    let err = run(&Command::Validate("Desk".into()), &Flaky, Some(&dir)).unwrap_err();
    assert_eq!(err.exit_code(), 4, "retry, don't give up on the profile");
}

/// The demo's displays, with a projector duplicating display 1.
struct Mirrored;

impl Source for Mirrored {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        let mut ms = seraphim_core::demo::monitors();
        let one = ms.iter().find(|m| m.number == 1).unwrap().clone();
        let projector = ms.iter_mut().find(|m| m.number == 3).unwrap();
        projector.mirror_of = Some(one.number);
        projector.rect = one.rect;
        Ok(ms)
    }

    fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
        Ok(())
    }
}

#[test]
fn a_mirror_change_says_what_it_mirrored() {
    // A profile with the projector extended instead of mirroring display 1.
    let dir = data_dir("mirror");
    let p = Profile::from_current("Extended", &seraphim_core::demo::monitors());
    std::fs::write(dir.join("profiles").join("extended.toml"), p.to_toml()).unwrap();
    let v = run(&Command::Stage("Extended".into()), &Mirrored, Some(&dir)).unwrap();
    let m = v["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "mirror")
        .expect("the mirror change");
    assert_eq!(m["from"], 1, "mirrored display 1");
    assert_eq!(m["to"], Value::Null, "extended");
}

#[test]
fn version_needs_no_system() {
    let out = Process::new(exe()).arg("--version").output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["seraphim"], seraphim_core::VERSION);
}

#[test]
fn ddc_values_only_when_asked() {
    let plain = run(&Command::Monitors { ddc: false }, &Demo, None).unwrap();
    assert!(plain["displays"][0].get("ddc").is_none());
    let v = run(&Command::Monitors { ddc: true }, &Demo, None).unwrap();
    let list = v["displays"].as_array().unwrap();
    assert!(
        list.iter().all(|m| m.get("ddc").is_some()),
        "present for every monitor"
    );
    assert!(
        list.iter().any(|m| m["ddc"]["brightness_pct"]
            .as_u64()
            .is_some_and(|b| b <= 100)),
        "some demo monitor answers"
    );
}

#[test]
fn watch_reports_once_for_the_demo_and_skips_repeats() {
    /// Reports the same monitors three times, then a change.
    struct Repeats;
    impl Source for Repeats {
        fn monitors(&self) -> Result<Vec<Monitor>, String> {
            Demo.monitors()
        }
        fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
            Ok(())
        }
        fn watch(&self, report: &mut dyn FnMut(Result<Vec<Monitor>, String>) -> bool) {
            let ms = Demo.monitors().unwrap();
            for _ in 0..3 {
                if !report(Ok(ms.clone())) {
                    return;
                }
            }
            report(Ok(ms[..1].to_vec()));
        }
    }
    let mut lines = Vec::new();
    seraphim_cli::watch(&Demo, None, &mut |v| {
        lines.push(v);
        true
    });
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["event"], "displays");
    let mut lines = Vec::new();
    seraphim_cli::watch(&Repeats, None, &mut |v| {
        lines.push(v);
        true
    });
    assert_eq!(lines.len(), 2, "unchanged reports are skipped");
    assert_eq!(lines[1]["displays"].as_array().unwrap().len(), 1);
}

#[test]
fn watch_show_tells_changes_but_not_ticking_digits() {
    /// Answers `state` with each line in turn; an empty one: not running.
    struct Show(std::cell::Cell<usize>);
    fn state(digits: &str, ends_at: i64, black: bool) -> String {
        serde_json::json!({ "version": 1, "ok": true, "data": { "screens": [
            { "number": 1, "blackout": black, "media": true, "pattern": null,
              "clock": { "digits": digits, "ends_at": ends_at } }
        ], "virtual_screens": [],
           // Another app takes the keyboard and gives it back.
           "show_panel": { "display": 1, "section": "timer", "keyboard": digits != "4:58" } } })
        .to_string()
    }
    impl Source for Show {
        fn monitors(&self) -> Result<Vec<Monitor>, String> {
            unreachable!("only the app is asked")
        }
        fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
            unreachable!("only the app is asked")
        }
        fn control(&self, line: &str) -> Option<String> {
            assert!(line.contains(r#""command":"state""#), "{line}");
            let n = self.0.get();
            self.0.set(n + 1);
            match n {
                0 | 1 => None,
                2 => Some(state("4:59", 300, false)),
                3 => Some(state("4:58", 300, false)),
                // Five minutes more, then black.
                4 => Some(state("9:57", 600, false)),
                _ => Some(state("9:56", 600, true)),
            }
        }
        fn pause(&self, _: std::time::Duration) {}
    }
    let mut lines = Vec::new();
    seraphim_cli::watch_show(&Show(std::cell::Cell::new(0)), &mut |v| {
        lines.push(v);
        lines.len() < 4
    });
    let events: Vec<_> = lines.iter().map(|v| v["event"].as_str().unwrap()).collect();
    assert_eq!(events, ["not_running", "show", "show", "show"]);
    let digits = |n: usize| &lines[n]["data"]["screens"][0]["clock"]["digits"];
    assert_eq!(
        digits(1),
        "4:59",
        "the digits are told, but don't count as a change"
    );
    assert_eq!(digits(2), "9:57");
    let table = |v| seraphim_cli::table::render(&Command::WatchShow, v);
    assert_eq!(table(&lines[0]), "Seraphim isn't running.\n");
    assert_eq!(
        table(&lines[3]),
        "1  blackout, timer 9:56, media\nfocus  1 timer\n\n"
    );
}

#[test]
fn a_virtual_screen_has_one_name_in_the_show_table() {
    let v = serde_json::json!({ "event": "show", "data": {
        "screens": [],
        "virtual_screens": [{ "id": "V2", "letter": "B", "mask": true }],
        "show_panel": { "display": "V2", "section": "timer" } } });
    assert_eq!(
        seraphim_cli::table::render(&Command::WatchShow, &v),
        "B  mask\nfocus  B timer\n\n"
    );
}

#[test]
fn tables_for_people() {
    let v = run(&Command::Monitors { ddc: true }, &Demo, None).unwrap();
    let t = seraphim_cli::table::render(&Command::Monitors { ddc: true }, &v);
    let lines: Vec<&str> = t.lines().collect();
    assert!(lines[0].starts_with("#  Name"), "{t}");
    assert!(lines[0].contains("Bright"), "DDC columns");
    assert_eq!(lines.len(), 1 + v["displays"].as_array().unwrap().len());
    let dir = data_dir("table");
    let s = run(&Command::Stage("Desk".into()), &Demo, Some(&dir)).unwrap();
    let t = seraphim_cli::table::render(&Command::Stage("Desk".into()), &s);
    assert!(t.starts_with("Profile Desk:"), "{t}");
    assert!(t.contains("orientation"), "{t}");
    let e = CliError::NotFound("no profile".into()).to_json();
    assert_eq!(seraphim_cli::table::error(&e), "error: no profile\n");
}

#[test]
fn format_and_ddc_arguments() {
    let a = args(&["--format", "table", "displays", "--ddc"]).unwrap();
    assert_eq!(a.format, seraphim_cli::Format::Table);
    assert_eq!(a.command, Command::Monitors { ddc: true });
    assert_eq!(args(&["watch"]).unwrap().command, Command::Watch);
    assert_eq!(
        args(&["watch", "show"]).unwrap().command,
        Command::WatchShow
    );
    for bad in [
        &["--format", "xml", "displays"][..],
        &["--ddc", "profiles"],
        &["watch", "x"],
        &["watch", "show", "x"],
    ] {
        assert_eq!(args(bad).unwrap_err().exit_code(), 2, "{bad:?}");
    }
}

#[test]
fn the_binary_streams_watch_and_prints_tables() {
    let out = Process::new(exe())
        .args(["--demo", "watch"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 1, "one JSON line for the demo");
    let v: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(v["event"], "displays");
    let out = Process::new(exe())
        .args(["--demo", "--format", "table", "displays"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("#  Name"));
    let out = Process::new(exe())
        .args(["--demo", "--format", "table", "edid", "99"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("error: "));
}

/// Stands in for the running app: answers control requests as the app would.
struct FakeApp {
    /// The reply line to give, or none for "not running".
    reply: Option<&'static str>,
    sent: std::cell::RefCell<Vec<String>>,
}

impl Source for FakeApp {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        Ok(seraphim_core::demo::monitors())
    }

    fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
        Ok(())
    }

    fn control(&self, line: &str) -> Option<String> {
        self.sent.borrow_mut().push(line.to_owned());
        self.reply.map(str::to_owned)
    }
}

#[test]
fn control_commands_reach_the_app_and_map_its_answers() {
    let a = args(&["timer", "2", "start", "15m"]).unwrap();
    let app = FakeApp {
        reply: Some(r#"{"version":1,"ok":true}"#),
        sent: std::cell::RefCell::default(),
    };
    let v = run(&a.command, &app, None).unwrap();
    assert_eq!(v["ok"], true);
    let sent: Value = serde_json::from_str(&app.sent.borrow()[0]).unwrap();
    assert_eq!(sent["command"], "timer");
    assert_eq!(sent["version"], 1);

    let missing = FakeApp {
        reply: Some(r#"{"version":1,"ok":false,"error":["not_found","no display 9"]}"#),
        sent: std::cell::RefCell::default(),
    };
    let e = run(&args(&["blackout", "9"]).unwrap().command, &missing, None).unwrap_err();
    assert_eq!(e.exit_code(), 3);

    // Not running: not found, exit 3.
    let e = run(&args(&["blackout", "all"]).unwrap().command, &Demo, None).unwrap_err();
    assert_eq!(e, CliError::NotFound("Seraphim isn't running".into()));

    // Bad words: usage, exit 2.
    assert_eq!(
        args(&["timer", "1", "start", "soon"])
            .unwrap_err()
            .exit_code(),
        2
    );
    assert!(matches!(
        args(&["profile", "load", "Desk"]).unwrap().command,
        Command::Control { .. }
    ));
}

/// Not running until started: `start` answers as the Windows launcher would.
struct Sleeping {
    start: Result<bool, String>,
    up: std::cell::Cell<bool>,
    sent: std::cell::Cell<u32>,
}

impl Source for Sleeping {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        Ok(seraphim_core::demo::monitors())
    }

    fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
        Ok(())
    }

    fn control(&self, _: &str) -> Option<String> {
        self.sent.set(self.sent.get() + 1);
        self.up
            .get()
            .then(|| r#"{"version":1,"ok":true}"#.to_owned())
    }

    fn start(&self) -> Result<bool, String> {
        self.up.set(self.start == Ok(true));
        self.start.clone()
    }

    fn can_start(&self) -> bool {
        true
    }
}

/// A control command starts Seraphim when it isn't running, then asks again; one that
/// is running but didn't answer is never asked twice.
#[test]
fn control_commands_start_seraphim() {
    let panic = args(&["panic", "on"]).unwrap().command;
    let asleep = |start| Sleeping {
        start,
        up: std::cell::Cell::new(false),
        sent: std::cell::Cell::new(0),
    };

    let app = asleep(Ok(true));
    assert_eq!(run(&panic, &app, None).unwrap()["ok"], true);
    assert_eq!(app.sent.get(), 2);

    // Only asking, or taking something away, doesn't start it; --start does.
    let unstarted = CliError::NotFound("Seraphim isn't running (--start starts it)".into());
    for words in [&["state"][..], &["panic", "off"], &["sound", "stop", "all"]] {
        let app = asleep(Ok(true));
        let e = run(&args(words).unwrap().command, &app, None).unwrap_err();
        assert_eq!(e, unstarted, "{words:?}");
        assert!(!app.up.get());
        let mut with_start = words.to_vec();
        with_start.push("--start");
        let app = asleep(Ok(true));
        assert_eq!(
            run(&args(&with_start).unwrap().command, &app, None).unwrap()["ok"],
            true
        );
    }
    // --start goes with control commands only.
    assert_eq!(args(&["displays", "--start"]).unwrap_err().exit_code(), 2);

    let app = asleep(Ok(false));
    let e = run(&panic, &app, None).unwrap_err();
    assert_eq!(
        e,
        CliError::Failed("Seraphim is running but didn't answer".into())
    );
    assert_eq!(app.sent.get(), 1);

    let app = asleep(Err("seraphim.exe isn't beside seraphim-cli.exe".into()));
    let e = run(&panic, &app, None).unwrap_err();
    assert_eq!(e.exit_code(), 3);
    assert!(e.to_json().to_string().contains("couldn't be started"));
    assert_eq!(app.sent.get(), 1);
}

/// `state` passes the app's data through; `screenshot` sends a whole path, so the app
/// saves where the person running the CLI meant.
#[test]
fn state_and_screenshot() {
    let app = FakeApp {
        reply: Some(r#"{"version":1,"ok":true,"data":{"screens":[{"number":1}]}}"#),
        sent: std::cell::RefCell::default(),
    };
    let v = run(&args(&["state"]).unwrap().command, &app, None).unwrap();
    assert_eq!(v["data"]["screens"][0]["number"], 1);
    let sent: Value = serde_json::from_str(&app.sent.borrow()[0]).unwrap();
    assert_eq!(sent["command"], "state");

    let a = args(&["screenshot", "2", "shot.png"]).unwrap();
    let Command::Control {
        request: seraphim_core::control::Request::Screenshot { path, .. },
        ..
    } = &a.command
    else {
        panic!("not a screenshot request: {:?}", a.command);
    };
    let path = Path::new(path);
    assert!(path.is_absolute(), "{path:?} made whole");
    assert!(path.ends_with("shot.png"));

    // Not replacing unless asked; --replace anywhere on the line asks, and only there.
    let replace_of = |a: &[&str]| match args(a).unwrap().command {
        Command::Control {
            request: seraphim_core::control::Request::Screenshot { replace, .. },
            ..
        } => replace,
        other => panic!("not a screenshot request: {other:?}"),
    };
    assert!(!replace_of(&["screenshot", "2", "shot.png"]));
    assert!(replace_of(&["screenshot", "2", "shot.png", "--replace"]));
    assert!(replace_of(&["--replace", "screenshot", "2", "shot.png"]));
    assert_eq!(args(&["state", "--replace"]).unwrap_err().exit_code(), 2);
    let saves_over = |a: &[&str]| match args(a).unwrap().command {
        Command::Control {
            request: seraphim_core::control::Request::ProfileSave { name, replace },
            ..
        } => (name, replace),
        c => panic!("{c:?}"),
    };
    assert_eq!(
        saves_over(&["profile", "save", "Desk"]),
        ("Desk".into(), false)
    );
    assert_eq!(
        saves_over(&["profile", "save", "Desk", "--replace"]),
        ("Desk".into(), true)
    );
    for bad in [&["profile", "save", " "][..], &["profile", "delete"]] {
        assert_eq!(args(bad).unwrap_err().exit_code(), 2, "{bad:?}");
    }

    // Without a running app: not found, exit 3; a missing file name: usage, exit 2.
    let e = run(&args(&["state"]).unwrap().command, &Demo, None).unwrap_err();
    assert_eq!(e.exit_code(), 3);
    assert_eq!(args(&["screenshot", "2"]).unwrap_err().exit_code(), 2);
}

/// `media <monitor> camera <name>` sends the whole name (spaces and all); `cameras` asks
/// for the list, and its table marks the camera in use.
#[test]
fn cameras_by_name() {
    let app = FakeApp {
        reply: Some(r#"{"version":1,"ok":true}"#),
        sent: std::cell::RefCell::default(),
    };
    run(
        &args(&["media", "2", "camera", "OBS", "Virtual", "Camera"])
            .unwrap()
            .command,
        &app,
        None,
    )
    .unwrap();
    let sent: Value = serde_json::from_str(&app.sent.borrow()[0]).unwrap();
    assert_eq!(sent["command"], "camera");
    assert_eq!(sent["name"], "OBS Virtual Camera");
    // No name: the only camera (the app refuses when there are several).
    run(
        &args(&["media", "1", "camera"]).unwrap().command,
        &app,
        None,
    )
    .unwrap();
    let sent: Value = serde_json::from_str(&app.sent.borrow()[1]).unwrap();
    assert_eq!(sent["command"], "camera");
    assert!(sent.get("name").is_none());

    let listed = FakeApp {
        reply: Some(
            r#"{"version":1,"ok":true,"data":{"cameras":[{"name":"USB Camera","in_use":true},{"name":"Webcam","in_use":false}]}}"#,
        ),
        sent: std::cell::RefCell::default(),
    };
    let a = args(&["cameras"]).unwrap();
    let v = run(&a.command, &listed, None).unwrap();
    assert_eq!(v["data"]["cameras"][1]["name"], "Webcam");
    assert_eq!(
        seraphim_cli::table::render(&a.command, &v),
        "USB Camera  (in use)\nWebcam\n"
    );
    // Only asks: without a running app, not found (exit 3), Seraphim not started.
    let e = run(&a.command, &Demo, None).unwrap_err();
    assert_eq!(e.exit_code(), 3);
    // A camera that isn't there: the app's not found, exit 3.
    let missing = FakeApp {
        reply: Some(r#"{"version":1,"ok":false,"error":["not_found","no camera named hdmi"]}"#),
        sent: std::cell::RefCell::default(),
    };
    let e = run(
        &args(&["media", "1", "camera", "hdmi"]).unwrap().command,
        &missing,
        None,
    )
    .unwrap_err();
    assert_eq!(e.exit_code(), 3);
}

/// `reset` (all, or one part) is sent as asked and never starts Seraphim: with it
/// closed, nothing is left over to reset.
#[test]
fn reset_for_a_known_start() {
    let app = FakeApp {
        reply: Some(r#"{"version":1,"ok":true}"#),
        sent: std::cell::RefCell::default(),
    };
    run(&args(&["reset"]).unwrap().command, &app, None).unwrap();
    run(&args(&["reset", "blackouts"]).unwrap().command, &app, None).unwrap();
    let sent: Vec<Value> = app
        .sent
        .borrow()
        .iter()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(sent[0]["command"], "reset");
    assert!(sent[0].get("part").is_none());
    assert_eq!(sent[1]["part"], "blackouts");
    assert_eq!(args(&["reset", "screens"]).unwrap_err().exit_code(), 2);
    let e = run(&args(&["reset"]).unwrap().command, &Demo, None).unwrap_err();
    assert_eq!(e.exit_code(), 3);
}

/// Answers `update` with installing, then `state` with the old version until the
/// `answers`th ask, the new one after; never waits.
struct Updating {
    asked: std::cell::Cell<u32>,
    answers: u32,
    /// What `state` says of the update meanwhile.
    step: &'static str,
}

impl Source for Updating {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        Ok(seraphim_core::demo::monitors())
    }

    fn validate(&self, _: &[(TargetRef, MonitorSetup)]) -> Result<(), ValidateError> {
        Ok(())
    }

    fn control(&self, line: &str) -> Option<String> {
        if line.contains("update_check") {
            return Some(
                r#"{"version":1,"ok":true,"data":{"current":"v1.0.0","latest":"v1.1.0-beta","newer":true,"installing":true}}"#
                    .into(),
            );
        }
        let n = self.asked.get() + 1;
        self.asked.set(n);
        match n {
            // The old one quitting, the new one not up yet: nothing answers.
            2 => None,
            // A test release: the tag has a suffix the version it reports doesn't.
            n if n >= self.answers => {
                Some(r#"{"version":1,"ok":true,"data":{"version":"v1.1.0"}}"#.into())
            }
            _ => Some(format!(
                r#"{{"version":1,"ok":true,"data":{{"version":"v1.0.0","update":{{"step":"{}"}}}}}}"#,
                self.step
            )),
        }
    }

    fn pause(&self, _: std::time::Duration) {}
}

/// `update --wait` returns once the new version answers, or fails when it never does;
/// `--wait` goes with `update` only.
#[test]
fn update_waits_for_the_new_version() {
    let wait = args(&["update", "--wait"]).unwrap().command;
    let app = Updating {
        asked: std::cell::Cell::new(0),
        answers: 4,
        step: "downloading",
    };
    let v = run(&wait, &app, None).unwrap();
    assert_eq!(v["data"]["installed"], true);
    assert_eq!(app.asked.get(), 4);

    let never = Updating {
        asked: std::cell::Cell::new(0),
        answers: u32::MAX,
        step: "downloading",
    };
    assert_eq!(run(&wait, &never, None).unwrap_err().exit_code(), 4);

    // It says it failed: known at the first ask, not after five minutes.
    let failed = Updating {
        asked: std::cell::Cell::new(0),
        answers: u32::MAX,
        step: "failed",
    };
    let e = run(&wait, &failed, None).unwrap_err();
    assert_eq!((e.exit_code(), failed.asked.get()), (4, 1));

    // Without --wait: the reply as it came.
    let v = run(&args(&["update"]).unwrap().command, &app, None).unwrap();
    assert_eq!(v["data"].get("installed"), None);
    for bad in [&["update", "check", "--wait"][..], &["state", "--wait"]] {
        assert_eq!(args(bad).unwrap_err().exit_code(), 2, "{bad:?}");
    }
}

/// The new control commands parse here; a near miss says what was meant.
#[test]
fn new_commands_and_near_misses() {
    for ok in [
        &["quit"][..],
        &["identify", "toggle"],
        &["window", "widget"],
        &["setting"],
        &["setting", "fade_ms", "500"],
        &["brightness", "2", "40"],
        &["contrast", "all", "70%"],
        &["completions", "powershell"],
    ] {
        args(ok).unwrap_or_else(|e| panic!("{ok:?}: {e:?}"));
    }
    let near = |w: &str| match args(&[w]).unwrap_err() {
        CliError::Usage(m) => m,
        other => panic!("{other:?}"),
    };
    assert!(near("displys").contains("did you mean displays?"));
    assert!(near("screensh").contains("did you mean screenshot?"));
    assert!(near("brightnes").contains("did you mean brightness?"));
    assert!(near("projecter").contains("did you mean projector?"));
    assert_eq!(near("fly"), "unknown command fly");
    assert_eq!(args(&["completions", "bash"]).unwrap_err().exit_code(), 2);
    // Every command the help lists is one did-you-mean knows.
    for c in seraphim_cli::COMMANDS {
        assert!(
            seraphim_cli::USAGE.contains(&format!("\n  {c}")),
            "{c} in the help"
        );
    }
    // The script completes every command.
    for c in seraphim_cli::COMMANDS {
        assert!(
            seraphim_cli::COMPLETIONS.contains(&format!("'{c}'")),
            "{c} completes"
        );
    }
    // Every setting, in the help and completed.
    for s in seraphim_core::control::SETTINGS {
        assert!(seraphim_cli::USAGE.contains(s), "{s} in the help");
        assert!(
            seraphim_cli::COMPLETIONS.contains(&format!("'{s}'")),
            "{s} completes"
        );
    }
}

/// After `--` a word may start with a dash, or be an option's name.
#[test]
fn words_that_look_like_options() {
    let a = args(&[
        "--pretty",
        "timer",
        "1",
        "message",
        "--",
        "- break -",
        "--demo",
    ])
    .unwrap();
    assert!(a.pretty && !a.demo);
    let Command::Control { request, .. } = a.command else {
        panic!("not a control command")
    };
    let sent = serde_json::to_value(request).unwrap();
    assert_eq!(sent["timer"]["text"], "- break - --demo");
    args(&["timer", "1", "message", "- break -"]).unwrap_err();
}

/// What was asked for shows in a table too, not only that it's done.
#[test]
fn answers_as_tables() {
    let table = |words: &[&str], data: Value| {
        let v = serde_json::json!({ "version": 2, "ok": true, "data": data });
        seraphim_cli::table::render(&args(words).unwrap().command, &v)
    };
    let state = serde_json::json!({
        "screens": [{ "number": 1, "pattern": "grid" }, { "number": 2 }],
        "virtual_screens": [{ "id": "V1", "letter": "A", "blackout": true }],
        "sounds": { "playing": 3 }, "music": { "playing": true }, "queued": 2,
    });
    assert_eq!(
        table(&["state"], state),
        "1  grid\n2  —\nA  blackout\nqueued  2\nsound  3\nmusic  playing\n"
    );
    assert_eq!(
        table(
            &["update", "check"],
            serde_json::json!({ "latest": "v2", "newer": true })
        ),
        "latest  v2\nnewer   yes\n"
    );
    assert_eq!(
        table(
            &["setting", "fade_ms", "500"],
            serde_json::json!({ "fade_ms": 500 })
        ),
        "fade_ms  500\n"
    );
    let done = serde_json::json!({ "version": 2, "ok": true });
    let panic = args(&["panic"]).unwrap().command;
    assert_eq!(seraphim_cli::table::render(&panic, &done), "Done.\n");
}

/// A command that can't be read still answers in the format asked for.
#[test]
fn a_usage_error_keeps_the_format() {
    let said = |words: &[&str]| {
        let out = Process::new(exe()).args(words).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        String::from_utf8(out.stderr).unwrap()
    };
    assert_eq!(
        said(&["--format", "table", "fly"]),
        "error: unknown command fly\n"
    );
    serde_json::from_str::<Value>(&said(&["fly"])).unwrap();
}

/// A name with an escape sequence (from an EDID or an imported profile) never reaches
/// the terminal as one in a table.
#[test]
fn tables_never_print_control_characters() {
    let v = serde_json::json!({ "version": 1, "error": { "code": "x", "message": "bad\u{1b}]0;owned\u{7}name" } });
    let t = seraphim_cli::table::error(&v);
    assert!(!t.chars().any(|c| c.is_control() && c != '\n'), "{t:?}");
}

/// The Windows test script, which CI only parses.
const TEST_SCRIPT: &str = include_str!("../../../scripts/seraphim-demo-test.ps1");

/// One `@('word', …)` of the test script that starts with a command.
struct Call {
    /// The words, with a display for the script's own; `None` when one is worked out there.
    words: Option<Vec<String>>,
    command: String,
    /// The title of the check it's in.
    check: &'static str,
    /// In the list of what must be turned away.
    bad: bool,
}

fn calls_in_the_test_script() -> Vec<Call> {
    let (from, to) = {
        let from = TEST_SCRIPT.find("foreach ($bad in @(").expect("the list");
        let to = TEST_SCRIPT[from..].find(")) {").expect("its end") + from;
        (from, to)
    };
    let mut calls = Vec::new();
    for (at, _) in TEST_SCRIPT.match_indices("@('") {
        let Some(end) = TEST_SCRIPT[at..].find(')') else {
            continue;
        };
        let inside = &TEST_SCRIPT[at + 2..at + end];
        let words: Vec<&str> = inside.split(", ").collect();
        let plain = |w: &&str| w.trim_matches(['\'', '"']).to_owned();
        let command = words
            .iter()
            .map(plain)
            .find(|w| !w.starts_with("--") && w != "table" && w != "xml");
        // `$missing = @('a', 'b') | …`: a list of names, not a call.
        let list = TEST_SCRIPT[at + end + 1..].starts_with(" |");
        let Some(command) = command.filter(|_| !list) else {
            continue;
        };
        let known = seraphim_cli::COMMANDS.contains(&command.as_str());
        let bad = (from..to).contains(&at);
        let line = TEST_SCRIPT[..at].rfind('\n').map_or(0, |n| n + 1);
        let called = TEST_SCRIPT[line..at].contains("Invoke-Cli");
        if !(known || bad || called) {
            continue;
        }
        let whole = !inside.contains('(') && words.iter().all(|w| w.starts_with(['\'', '"']));
        let words = whole
            .then(|| {
                words
                    .iter()
                    .map(|w| plain(w).replace("$A", "1").replace("$B", "2"))
            })
            .map(Iterator::collect)
            .filter(|w: &Vec<String>| w.iter().all(|w| !w.contains('$')));
        let title = TEST_SCRIPT[..at].rfind("Check ").unwrap_or(0);
        let check = TEST_SCRIPT[title..].lines().next().unwrap_or_default();
        calls.push(Call {
            words,
            command,
            check,
            bad,
        });
    }
    calls
}

/// Every command is tried on Windows, and what the script types is what the CLI takes
/// (or, where the check says so, turns away).
#[test]
fn the_windows_test_script_tries_every_command() {
    let calls = calls_in_the_test_script();
    for c in seraphim_cli::COMMANDS {
        assert!(calls.iter().any(|x| x.command == *c), "{c} is never tried");
    }
    let mut read = 0;
    for call in &calls {
        let Some(words) = &call.words else { continue };
        read += 1;
        let refused = args(&words.iter().map(String::as_str).collect::<Vec<_>>()).is_err();
        let expected = call.bad
            || call.check.contains("exit 2")
            || call.check.contains("near miss")
            || call.check.contains("as a table is a plain line");
        assert!(!refused || expected, "{words:?} in {}", call.check);
        assert!(refused || !call.bad, "{words:?} is taken");
    }
    assert!(read > 100, "only {read} calls read");
}
