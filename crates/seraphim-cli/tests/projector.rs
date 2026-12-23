//! `projector` against a fake PJLink projector on a loopback socket.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::time::Duration;

use seraphim_cli::projector::{self, Action, Args, Given};
use seraphim_cli::{CliError, Command};
use serde_json::Value;

/// The specification's example password; its digest for random 498e4a67 is known.
const PASSWORD: &str = "JBMIAProjectorLink";
const RANDOM: &str = "498e4a67";

/// How a fake projector behaves.
#[derive(Clone, Copy)]
struct Fake {
    password: bool,
    class: u8,
    /// `POWR ?` answers warming up this many times before on.
    warming: usize,
}

/// Starts a fake projector; it serves `connections` connections, then stops. Returns
/// its address.
fn serve(fake: Fake, connections: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let mut warming = fake.warming;
        let mut power = "0";
        for stream in listener.incoming().take(connections) {
            let mut stream = stream.unwrap();
            let greeting = if fake.password {
                format!("PJLINK 1 {RANDOM}\r")
            } else {
                "PJLINK 0\r".to_owned()
            };
            stream.write_all(greeting.as_bytes()).unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = true;
            loop {
                let mut buf = Vec::new();
                if reader.read_until(b'\r', &mut buf).unwrap_or(0) == 0 {
                    break;
                }
                let mut line = String::from_utf8(buf).unwrap();
                line.pop();
                if fake.password && first {
                    let want = seraphim_core::pjlink::digest(RANDOM, PASSWORD);
                    match line.strip_prefix(&want) {
                        Some(rest) => line = rest.to_owned(),
                        None => {
                            stream.write_all(b"PJLINK ERRA\r").unwrap();
                            break;
                        }
                    }
                }
                first = false;
                let (head, param) = line.split_once(' ').unwrap();
                let answer = match (head, param) {
                    ("%1POWR", "?") if warming > 0 && power == "1" => {
                        warming -= 1;
                        "3".to_owned()
                    }
                    ("%1POWR", "?") => power.to_owned(),
                    ("%1POWR", p @ ("0" | "1")) => {
                        power = if p == "1" { "1" } else { "0" };
                        "OK".to_owned()
                    }
                    ("%1CLSS", "?") => fake.class.to_string(),
                    ("%1INF1", "?") => "EPSON".into(),
                    ("%1INF2", "?") => "EB-PU1008B".into(),
                    ("%1NAME", "?") => "HALL-LEFT".into(),
                    ("%1ERST", "?") => "000000".into(),
                    ("%1LAMP", "?") => "1284 0".into(),
                    ("%1INST", "?") => "31 32 33".into(),
                    ("%1INPT", "?") => "31".into(),
                    ("%1AVMT", "?") => "30".into(),
                    ("%2SNUM", "?") if fake.class == 2 => "X5JK0100123".into(),
                    _ => "ERR1".into(),
                };
                let cmd = head;
                stream
                    .write_all(format!("{cmd}={answer}\r").as_bytes())
                    .unwrap();
            }
        }
    });
    addr
}

fn args(address: &str, action: Action, wait: bool) -> Args {
    Args {
        address: address.to_owned(),
        action,
        password_stdin: false,
        wait,
        wait_limit: projector::WAIT_LIMIT,
        timeout: Duration::from_secs(5),
    }
}

fn transcript(v: &Value) -> Vec<String> {
    v["transcript"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            format!(
                "{} {}",
                e["direction"].as_str().unwrap(),
                e["text"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn probe_reads_a_class_2_projector_behind_a_password() {
    let addr = serve(
        Fake {
            password: true,
            class: 2,
            warming: 0,
        },
        1,
    );
    let v = projector::run(
        &args(&addr, Action::Probe, false),
        &mut Given(Some(PASSWORD.into())),
        None,
    )
    .unwrap();
    assert_eq!(v["version"], seraphim_cli::VERSION);
    assert_eq!(v["auth"], "password");
    assert_eq!(v["info"]["manufacturer"], "EPSON");
    assert_eq!(v["info"]["product"], "EB-PU1008B");
    assert_eq!(v["info"]["serial"], "X5JK0100123");
    assert_eq!(v["info"]["errors"]["lamp"], "ok");
    assert_eq!(v["info"]["lamps"][0]["hours"], 1284);
    assert_eq!(v["power"], "standby");
    // A query the projector doesn't know is reported, and doesn't stop the rest.
    let svers: Vec<&Value> = v["replies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["request"] == "%2SVER ?")
        .collect();
    assert_eq!(svers[0]["error"]["code"], "ERR1");
    // Neither the password nor its digest is in the reply.
    let text = v.to_string();
    assert!(!text.contains(PASSWORD));
    assert!(!text.contains(&seraphim_core::pjlink::digest(RANDOM, PASSWORD)));
    let lines = transcript(&v);
    assert!(lines.contains(&"received PJLINK 1 498e4a67".to_owned()));
    assert!(lines.contains(&"sent [md5 digest]%1CLSS ?".to_owned()));
}

#[test]
fn a_class_1_projector_is_asked_class_1_queries_only() {
    let addr = serve(
        Fake {
            password: false,
            class: 1,
            warming: 0,
        },
        1,
    );
    let v = projector::run(&args(&addr, Action::Probe, false), &mut Given(None), None).unwrap();
    assert_eq!(v["auth"], "none");
    assert!(!transcript(&v).iter().any(|l| l.contains("%2")));
}

#[test]
fn a_missing_or_wrong_password_fails_with_its_transcript() {
    let addr = serve(
        Fake {
            password: true,
            class: 1,
            warming: 0,
        },
        2,
    );
    let (e, partial) =
        projector::run(&args(&addr, Action::Status, false), &mut Given(None), None).unwrap_err();
    assert!(matches!(&e, CliError::Failed(m) if m.contains("password")));
    assert!(transcript(&partial)[2].contains("PJLINK 1"));

    let (e, partial) = projector::run(
        &args(&addr, Action::Status, false),
        &mut Given(Some("wrong".into())),
        None,
    )
    .unwrap_err();
    assert!(matches!(&e, CliError::Failed(m) if m.contains("refused the password")));
    assert!(transcript(&partial).contains(&"received PJLINK ERRA".to_owned()));
    // The error reply carries the transcript alongside the error.
    let full = projector::error_reply(&e, &partial);
    assert_eq!(full["error"]["code"], "failed");
    assert!(full["transcript"].is_array());
}

#[test]
fn on_with_wait_follows_the_warm_up() {
    let addr = serve(
        Fake {
            password: false,
            class: 1,
            warming: 1,
        },
        1,
    );
    let v = projector::run(&args(&addr, Action::On, true), &mut Given(None), None).unwrap();
    assert_eq!(v["power"], "on");
    let states: Vec<&str> = v["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["power"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["warming_up", "on"]);
}

#[test]
fn a_projector_that_keeps_hanging_up_runs_into_the_wait_limit() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    // Says OK to `on`, then hangs up on every question about the power.
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            stream.write_all(b"PJLINK 0\r").unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = Vec::new();
            while reader.read_until(b'\r', &mut line).unwrap_or(0) > 0 && line == b"%1POWR 1\r" {
                stream.write_all(b"%1POWR=OK\r").unwrap();
                line.clear();
            }
        }
    });
    let mut a = args(&addr, Action::On, true);
    a.wait_limit = Duration::from_secs(1);
    let (e, partial) = projector::run(&a, &mut Given(None), None).unwrap_err();
    assert!(matches!(&e, CliError::Failed(m) if m.contains("still not on")));
    assert!(transcript(&partial).contains(&"note connecting again".to_owned()));
}

/// A projector that says OK to `on` and then hangs up; what each connection after that
/// does is `later`'s: `true` serves it (the power is on), `false` drops it before the
/// greeting.
fn hangs_up_after_on(later: Vec<bool>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let mut stream = stream.unwrap();
            if n > 0 && !later.get(n - 1).copied().unwrap_or(false) {
                continue;
            }
            stream.write_all(b"PJLINK 0\r").unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = Vec::new();
            let (asked, answer): (&[u8], &[u8]) = if n == 0 {
                (b"%1POWR 1\r", b"%1POWR=OK\r")
            } else {
                (b"%1POWR ?\r", b"%1POWR=1\r")
            };
            while reader.read_until(b'\r', &mut line).unwrap_or(0) > 0 && line == asked {
                stream.write_all(answer).unwrap();
                line.clear();
            }
        }
    });
    addr
}

#[test]
fn a_wait_goes_on_when_connecting_again_fails_at_first() {
    let addr = hangs_up_after_on(vec![false, true]);
    let v = projector::run(&args(&addr, Action::On, true), &mut Given(None), None).unwrap();
    assert_eq!(v["power"], "on");
    let lines = transcript(&v);
    let again = lines.iter().filter(|l| *l == "note connecting again");
    assert_eq!(again.count(), 2);
    assert!(lines.contains(&"sent %1POWR 1".to_owned()), "{lines:?}");
}

#[test]
fn on_succeeds_when_only_the_look_after_it_fails() {
    let addr = hangs_up_after_on(Vec::new());
    let v = projector::run(&args(&addr, Action::On, false), &mut Given(None), None).unwrap();
    assert_eq!(v["replies"][0]["reply"], "OK");
    assert_eq!(v["power"], Value::Null);
}

#[test]
fn nothing_answering_is_a_failure_that_says_where() {
    // A port that was just free: nothing listens there.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (e, partial) = projector::run(
        &args(&format!("127.0.0.1:{port}"), Action::Probe, false),
        &mut Given(None),
        None,
    )
    .unwrap_err();
    assert!(matches!(&e, CliError::Failed(m) if m.contains("no PJLink answer")));
    assert!(transcript(&partial)[0].starts_with("note connecting to"));
}

#[test]
fn addresses_off_the_local_network_are_refused() {
    let (e, _) = projector::run(
        &args("8.8.8.8", Action::Probe, false),
        &mut Given(None),
        None,
    )
    .unwrap_err();
    assert!(matches!(&e, CliError::Usage(m) if m.contains("local network")));
    assert_eq!(projector::resolve("192.168.1.40").unwrap()[0].port(), 4352);
    assert_eq!(
        projector::resolve("192.168.1.40:4353").unwrap()[0].port(),
        4353
    );
    assert_eq!(
        projector::resolve("[fe80::1]:4352").unwrap()[0].port(),
        4352
    );
}

#[test]
fn the_command_line_is_read() {
    let parse = |w: &[&str]| seraphim_cli::Args::parse(w.iter().map(|s| (*s).to_owned()));
    let a = parse(&[
        "projector",
        "192.168.1.40",
        "on",
        "--wait",
        "--password-stdin",
    ])
    .unwrap();
    let Command::Projector(p) = a.command else {
        panic!("not projector")
    };
    assert_eq!(p.action, Action::On);
    assert!(p.wait && p.password_stdin);
    let a = parse(&["projector", "192.168.1.40", "send", "%2SNUM", "?"]).unwrap();
    let Command::Projector(p) = a.command else {
        panic!("not projector")
    };
    assert!(matches!(p.action, Action::Send(r) if r.line() == "%2SNUM ?"));
    for bad in [
        &["projector"][..],
        &["projector", "192.168.1.40", "dance"],
        &["projector", "192.168.1.40", "status", "--wait"],
        &["projector", "192.168.1.40", "send", "POWR"],
        &["displays", "--wait"],
        &["projector", "192.168.1.40", "--timeout", "0"],
    ] {
        assert!(matches!(parse(bad), Err(CliError::Usage(_))), "{bad:?}");
    }
}

#[test]
fn serials_match_as_text_or_number() {
    assert!(projector::serial_matches(
        "x5jk0100123",
        Some("X5JK0100123"),
        None
    ));
    assert!(projector::serial_matches("20485", None, Some(20485)));
    assert!(projector::serial_matches("00005005", None, Some(0x5005)));
    assert!(!projector::serial_matches("", Some(""), None));
    assert!(!projector::serial_matches(
        "X5JK0100123",
        Some("X5JK0100124"),
        Some(1)
    ));
}

#[test]
fn the_demo_projector_is_listed_against_the_serial() {
    let addr = serve(
        Fake {
            password: false,
            class: 2,
            warming: 0,
        },
        1,
    );
    let ms = seraphim_core::demo::monitors();
    let v = projector::run(
        &args(&addr, Action::Probe, false),
        &mut Given(None),
        Some(&ms),
    )
    .unwrap();
    let displays = v["displays"].as_array().unwrap();
    assert_eq!(displays.len(), 1, "the demo's one Epson");
    assert_eq!(displays[0]["matches"], false);
    let table =
        seraphim_cli::table::render(&Command::Projector(args(&addr, Action::Probe, false)), &v);
    assert!(table.contains("->  %1CLSS ?"));
    assert!(table.contains("Matches"));
}
