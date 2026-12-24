//! [`Projectors`] against a fake projector on a loopback socket, which can stay silent
//! and hang up while it warms up, as an EB-PU1008B does.

use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seraphim_core::pjlink::{Power, ProjectorError, digest};
use seraphim_core::projector::{
    Failure, Projectors, Secret, Status, Target, Timing, Vault, credential_name, may_be_epson,
};
use seraphim_core::published::Revision;

const PASSWORD: &str = "hall";
const RANDOM: &str = "498e4a67";

/// Passwords in memory.
#[derive(Clone, Default)]
struct Memory(Arc<Mutex<HashMap<String, String>>>);

impl Vault for Memory {
    fn load(&self, name: &str) -> io::Result<Option<Secret>> {
        Ok(self.0.lock().unwrap().get(name).cloned().map(Secret::new))
    }
    fn save(&self, name: &str, password: &Secret) -> io::Result<()> {
        let mut all = self.0.lock().unwrap();
        all.insert(name.to_owned(), password.expose().to_owned());
        Ok(())
    }
    fn forget(&self, name: &str) -> io::Result<()> {
        self.0.lock().unwrap().remove(name);
        Ok(())
    }
}

/// What the fake does with one `POWR` line; `Silent` answers nothing and hangs up, `Odd`
/// answers something else.
#[derive(Clone, Copy)]
enum Act {
    Say(&'static str),
    Silent,
    Odd,
}

/// What a fake was sent (`POWR` and `AVMT` lines only), in order.
type Heard = Arc<Mutex<Vec<String>>>;

/// A projector that answers each `POWR` line with the next of `script`, the last one over
/// and over. Returns its address and what it hears.
fn serve(password: bool, script: &[Act]) -> (String, Heard) {
    // A/V mute refused while busy the first time, as Epson's are.
    serve_busy(password, script, 1)
}

/// As [`serve`], refusing A/V mute the first `busy` times.
fn serve_busy(password: bool, script: &[Act], busy: usize) -> (String, Heard) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let heard = Heard::default();
    let log = Arc::clone(&heard);
    let mut script: VecDeque<Act> = script.iter().copied().collect();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let greeting = if password {
                format!("PJLINK 1 {RANDOM}\r")
            } else {
                "PJLINK 0\r".to_owned()
            };
            if stream.write_all(greeting.as_bytes()).is_err() {
                continue;
            }
            let mut lines = BufReader::new(stream.try_clone().unwrap());
            let mut first = true;
            loop {
                let mut line = Vec::new();
                if lines.read_until(b'\r', &mut line).unwrap_or(0) == 0 {
                    break;
                }
                let mut line = String::from_utf8(line).unwrap().trim_end().to_owned();
                if password && std::mem::take(&mut first) {
                    let Some(rest) = line.strip_prefix(&digest(RANDOM, PASSWORD)) else {
                        log.lock().unwrap().push("wrong password".into());
                        let _ = stream.write_all(b"PJLINK ERRA\r");
                        break;
                    };
                    line = rest.to_owned();
                }
                let (head, _) = line.split_once(' ').unwrap();
                let answer = match head {
                    "%1POWR" => {
                        log.lock().unwrap().push(line.clone());
                        let act = if script.len() > 1 {
                            script.pop_front().unwrap()
                        } else {
                            script[0]
                        };
                        match act {
                            Act::Say(s) => s,
                            Act::Silent => break,
                            Act::Odd => {
                                let _ = stream.write_all(b"what?\r");
                                break;
                            }
                        }
                    }
                    "%1AVMT" => {
                        let mut log = log.lock().unwrap();
                        log.push(line.clone());
                        let tries = log.iter().filter(|l| l.contains("AVMT")).count();
                        if tries <= busy { "ERR3" } else { "OK" }
                    }
                    "%1CLSS" => "2",
                    "%1INF1" => "EPSON",
                    "%1INF2" => "EPSON PU1008B/PU1008W",
                    "%1NAME" => "HALL",
                    "%1LAMP" => "290 1",
                    "%1ERST" => "000000",
                    "%2SNUM" => "XA0000001",
                    _ => "ERR1",
                };
                if stream
                    .write_all(format!("{head}={answer}\r").as_bytes())
                    .is_err()
                {
                    break;
                }
            }
        }
    });
    (address, heard)
}

fn quick() -> Timing {
    Timing {
        reply: Duration::from_secs(2),
        every: Duration::from_millis(10),
        poll: Duration::from_millis(20),
        limit: Duration::from_secs(10),
    }
}

fn projectors(vault: &Memory, timing: Timing) -> Projectors {
    Projectors::new(vault.clone(), timing, || {})
}

/// Waits until `done` holds of `address`'s status.
fn until(p: &Projectors, address: &str, done: impl Fn(&Status) -> bool) -> Status {
    let start = Instant::now();
    let mut last = Status::default();
    while start.elapsed() < Duration::from_secs(8) {
        // From the start each time: the newest state, whether it's news or not.
        if let Some(all) = p.newer(&mut Revision::default())
            && let Some(s) = all.get(address)
        {
            last = s.clone();
            if done(s) {
                return last;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("never got there: {last:?}");
}

fn settled(s: &Status) -> bool {
    s.switching().is_none()
}

/// A vault that has the password for `address`.
fn knowing(address: &str) -> Memory {
    let vault = Memory::default();
    vault
        .save(&credential_name(address), &Secret::new(PASSWORD.into()))
        .unwrap();
    vault
}

#[test]
fn connecting_reads_the_projector_and_stores_its_password() {
    let (address, _) = serve(true, &[Act::Say("1")]);
    let vault = Memory::default();
    let mut p = projectors(&vault, quick());
    let ticket = p.connect(&address, Secret::new(PASSWORD.into())).unwrap();
    let s = until(&p, &address, |s| s.answered == ticket);
    assert_eq!(s.failure, None);
    assert_eq!(s.power_now(), Some(Power::On));
    let r = s.report.unwrap();
    assert_eq!(r.title(), "EPSON PU1008B/PU1008W", "the maker once");
    assert_eq!((r.serial.as_str(), r.hours), ("XA0000001", Some(290)));
    assert!(
        vault
            .0
            .lock()
            .unwrap()
            .contains_key(&credential_name(&address))
    );

    p.forget(&address).unwrap();
    let start = Instant::now();
    while !vault.0.lock().unwrap().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(5), "still stored");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_refused_password_isnt_stored_and_keeps_the_one_that_works() {
    let (address, _) = serve(true, &[Act::Say("0")]);
    let vault = knowing(&address);
    let mut p = projectors(&vault, quick());
    let t = p.connect(&address, Secret::new("wrong".into())).unwrap();
    let s = until(&p, &address, |s| s.answered == t);
    assert_eq!(s.failure, Some(Failure::Refused));
    // Left empty: the stored one, which still works.
    let t = p.connect(&address, Secret::default()).unwrap();
    let s = until(&p, &address, |s| s.answered == t);
    assert_eq!(s.failure, None);
}

#[test]
fn no_password_is_stored_for_a_projector_that_asks_for_none() {
    let (address, _) = serve(false, &[Act::Say("0")]);
    let vault = Memory::default();
    let mut p = projectors(&vault, quick());
    let t = p
        .connect(&address, Secret::new("typed anyway".into()))
        .unwrap();
    assert_eq!(until(&p, &address, |s| s.answered == t).failure, None);
    assert!(vault.0.lock().unwrap().is_empty());
}

/// What the owner's EB-PU1008B did: OK, `ERR3` for a while, then silence, then warming up
/// on a new connection.
#[test]
fn switching_on_outlasts_errors_and_silence_while_it_warms_up() {
    use Act::{Say, Silent};
    let (address, heard) = serve(
        true,
        &[
            Say("OK"),
            Say("ERR3"),
            Say("ERR3"),
            Silent,
            Say("3"),
            Say("3"),
            Say("1"),
        ],
    );
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::On).unwrap();
    let s = until(&p, &address, |s| s.heard.is_some());
    assert!(s.switching().is_some(), "said to be switching all along");
    let s = until(&p, &address, settled);
    assert_eq!((s.power, s.failure), (Some(Power::On), None));
    let heard = heard.lock().unwrap();
    let orders = heard.iter().filter(|l| *l == "%1POWR 1").count();
    assert_eq!(orders, 1, "taken once, never sent again: {heard:?}");
}

#[test]
fn an_order_given_while_it_cools_down_is_repeated_until_taken() {
    use Act::Say;
    // `ERR3` to the order, 2 (cooling) to the look after it, then taken.
    let (address, heard) = serve(
        true,
        &[Say("ERR3"), Say("2"), Say("OK"), Say("3"), Say("1")],
    );
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::On).unwrap();
    let s = until(&p, &address, settled);
    assert_eq!((s.power, s.failure), (Some(Power::On), None));
    let heard = heard.lock().unwrap();
    assert_eq!(heard.iter().filter(|l| *l == "%1POWR 1").count(), 2);
}

#[test]
fn standby_right_after_on_is_what_counts() {
    use Act::Say;
    let (address, heard) = serve(true, &[Say("OK"), Say("3"), Say("3"), Say("0")]);
    let timing = Timing {
        every: Duration::from_millis(300),
        ..quick()
    };
    let mut p = projectors(&knowing(&address), timing);
    p.power(&address, Target::On).unwrap();
    until(&p, &address, |s| s.power == Some(Power::WarmingUp));
    p.power(&address, Target::Standby).unwrap();
    let s = until(&p, &address, settled);
    assert_eq!((s.power, s.failure), (Some(Power::Standby), None));
    assert!(heard.lock().unwrap().contains(&"%1POWR 0".to_owned()));
}

#[test]
fn failures_say_what_went_wrong() {
    use Act::Say;
    let vault = Memory::default();
    let mut p = projectors(&vault, quick());
    let mut failure = |address: &str| {
        p.power(address, Target::On).unwrap();
        until(&p, address, settled).failure
    };
    let nobody = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().to_string()
    };
    assert_eq!(failure(&nobody), Some(Failure::NoAnswer));
    assert_eq!(failure("8.8.8.8"), Some(Failure::NotLocal));
    let (locked, _) = serve(true, &[Say("OK")]);
    assert_eq!(failure(&locked), Some(Failure::NeedsPassword));
    let (broken, _) = serve(false, &[Say("ERR4")]);
    assert_eq!(
        failure(&broken),
        Some(Failure::Rejected(ProjectorError::ProjectorFailure))
    );
}

#[test]
fn one_that_never_gets_there_fails_after_the_limit() {
    use Act::Say;
    let (address, _) = serve(false, &[Say("OK"), Say("3")]);
    let timing = Timing {
        limit: Duration::from_millis(60),
        ..quick()
    };
    let mut p = projectors(&Memory::default(), timing);
    p.power(&address, Target::On).unwrap();
    let s = until(&p, &address, settled);
    assert_eq!(s.failure, Some(Failure::TookTooLong(Target::On)));
}

#[test]
fn a_watched_projector_is_asked_until_nobody_watches() {
    use Act::Say;
    let (address, heard) = serve(true, &[Say("0"), Say("1")]);
    let mut p = projectors(&knowing(&address), quick());
    p.watch(&[&address]).unwrap();
    until(&p, &address, |s| s.power == Some(Power::On));
    p.watch(&[]).unwrap();
    // One look may still be on its way.
    std::thread::sleep(Duration::from_millis(200));
    let then = heard.lock().unwrap().len();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(heard.lock().unwrap().len(), then);
}

#[test]
fn several_are_watched_and_each_let_go_of_alone() {
    use Act::Say;
    let (a, heard_a) = serve(true, &[Say("0")]);
    let (b, heard_b) = serve(true, &[Say("1")]);
    let vault = knowing(&a);
    vault
        .save(&credential_name(&b), &Secret::new(PASSWORD.into()))
        .unwrap();
    let mut p = projectors(&vault, quick());
    p.watch(&[&a, &b]).unwrap();
    until(&p, &a, |s| s.power == Some(Power::Standby));
    until(&p, &b, |s| s.power == Some(Power::On));
    p.watch(&[&b]).unwrap();
    // One look may still be on its way.
    std::thread::sleep(Duration::from_millis(200));
    let count = |h: &Arc<Mutex<Vec<String>>>| h.lock().unwrap().len();
    let (then_a, then_b) = (count(&heard_a), count(&heard_b));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(count(&heard_a), then_a);
    assert!(count(&heard_b) > then_b);
}

#[test]
fn a_watched_projector_isnt_asked_again_with_a_password_it_refused() {
    let (address, heard) = serve(true, &[Act::Say("0")]);
    let vault = Memory::default();
    vault
        .save(&credential_name(&address), &Secret::new("old".into()))
        .unwrap();
    let mut p = projectors(&vault, quick());
    p.watch(&[&address]).unwrap();
    until(&p, &address, |s| s.failure == Some(Failure::Refused));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(heard.lock().unwrap().len(), 1);
    // The window hidden and shown again.
    p.watch(&[]).unwrap();
    p.watch(&[&address]).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(heard.lock().unwrap().len(), 1);
}

#[test]
fn passwords_and_addresses_dont_leak() {
    assert_eq!(format!("{:?}", Secret::new(PASSWORD.into())), "Secret");
    let name = credential_name("192.168.1.40");
    assert!(!name.contains("192"));
    assert_ne!(name, credential_name("192.168.1.41"));
}

#[test]
fn an_epson_is_told_by_its_registered_maker_code() {
    let ms = seraphim_core::demo::monitors();
    let mut projector = ms.iter().find(|m| may_be_epson(m)).unwrap().clone();
    assert_eq!(
        projector.edid.as_ref().unwrap().name.as_deref(),
        Some("EB-PU1008B")
    );
    assert_eq!(projector.brand(), "Epson");
    assert_eq!(projector.manufacturer(), "Seiko Epson (SEC)");
    // A Samsung laptop panel has the same code, connected or not.
    use seraphim_core::model::OutputTech;
    projector.friendly_name = String::new();
    for output in [OutputTech::Internal, OutputTech::DisplayPortEmbedded] {
        projector.output = output;
        assert!(!may_be_epson(&projector));
    }
    projector.output = OutputTech::Other;
    assert!(may_be_epson(&projector));
    projector.gdi_name = format!("{}x", seraphim_core::profiles::STAND_IN);
    assert!(!may_be_epson(&projector));
    assert_eq!(projector.brand(), "SEC");
}

#[test]
fn its_picture_goes_off_and_back_trying_again_while_its_busy() {
    let (address, heard) = serve(true, &[Act::Say("1")]);
    let mut p = projectors(&knowing(&address), quick());
    p.mute(&address, true).unwrap();
    until(&p, &address, |s| s.muted == Some(true));
    p.mute(&address, false).unwrap();
    let s = until(&p, &address, |s| s.muted == Some(false));
    assert_eq!(s.failure, None);
    let heard = heard.lock().unwrap();
    let mutes: Vec<&String> = heard.iter().filter(|l| l.contains("AVMT")).collect();
    assert_eq!(mutes, ["%1AVMT 31", "%1AVMT 31", "%1AVMT 30"]);
}

#[test]
fn a_blackout_while_it_warms_up_waits_until_its_on() {
    use Act::Say;
    let (address, heard) = serve(
        true,
        &[Say("OK"), Say("3"), Say("3"), Say("3"), Say("3"), Say("1")],
    );
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::On).unwrap();
    p.mute(&address, true).unwrap();
    let s = until(&p, &address, |s| s.muted == Some(true));
    assert_eq!((s.power, s.failure), (Some(Power::On), None));
    let heard = heard.lock().unwrap();
    let first = heard.iter().position(|l| l.contains("AVMT")).unwrap();
    // The order and the five answers of the script.
    assert!(first >= 6, "only once it's on: {heard:?}");
}

#[test]
fn before_the_app_ends_every_picture_is_back() {
    let (address, _) = serve(true, &[Act::Say("1")]);
    let mut p = projectors(&knowing(&address), quick());
    p.mute(&address, true).unwrap();
    // At once, the first order perhaps still on its way.
    assert!(p.unmute_all(std::slice::from_ref(&address), Duration::from_secs(5)));
    // One that's gone doesn't hold it up.
    let gone = "127.0.0.1:9".to_owned();
    // Windows tries a closed port again for 2 s, where others refuse at once.
    let timing = Timing {
        reply: Duration::from_millis(200),
        ..quick()
    };
    let mut p = projectors(&knowing(&gone), timing);
    let start = Instant::now();
    assert!(!p.unmute_all(std::slice::from_ref(&gone), Duration::from_millis(50)));
    assert!(start.elapsed() < Duration::from_secs(2));
    // And it's said that its picture is still off.
    until(&p, &gone, |s| s.failure == Some(Failure::StillMuted));
}

#[test]
fn a_picture_is_brought_back_before_other_orders_and_forgetting() {
    let (address, heard) = serve(true, &[Act::Say("1")]);
    let vault = knowing(&address);
    let mut p = projectors(&vault, quick());
    p.mute(&address, true).unwrap();
    until(&p, &address, |s| s.muted == Some(true));
    // All at once: none of them drops it.
    p.mute(&address, false).unwrap();
    let t = p.connect(&address, Secret::new("wrong".into())).unwrap();
    until(&p, &address, |s| s.answered == t);
    p.forget(&address).unwrap();
    let start = Instant::now();
    while !vault.0.lock().unwrap().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(5), "still stored");
        std::thread::sleep(Duration::from_millis(2));
    }
    // With the password it had, already deleted.
    while !heard.lock().unwrap().contains(&"%1AVMT 30".to_owned()) {
        assert!(start.elapsed() < Duration::from_secs(5), "still off");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_password_tried_while_it_switches_doesnt_end_that() {
    use Act::Say;
    let (address, heard) = serve(
        true,
        &[
            Say("ERR3"),
            Say("0"),
            Say("ERR3"),
            Say("0"),
            Say("OK"),
            Say("3"),
            Say("1"),
        ],
    );
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::On).unwrap();
    let t = p.connect(&address, Secret::new("wrong".into())).unwrap();
    let s = until(&p, &address, |s| s.answered == t);
    assert_eq!(s.refused, Some(Failure::Refused));
    let s = until(&p, &address, settled);
    assert_eq!((s.power, s.failure), (Some(Power::On), None));
    assert!(heard.lock().unwrap().contains(&"wrong password".to_owned()));
}

#[test]
fn a_failed_order_is_still_said_after_a_look() {
    let (address, _) = serve(true, &[Act::Say("ERR4"), Act::Say("0")]);
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::On).unwrap();
    until(&p, &address, settled);
    p.watch(&[&address]).unwrap();
    let s = until(&p, &address, |s| s.report.is_some());
    assert_eq!(
        s.failure,
        Some(Failure::Rejected(ProjectorError::ProjectorFailure))
    );
}

#[test]
fn a_picture_is_brought_back_once_the_password_is_right_again() {
    let (address, heard) = serve(true, &[Act::Say("1")]);
    let vault = Memory::default();
    vault
        .save(&credential_name(&address), &Secret::new("old".into()))
        .unwrap();
    let mut p = projectors(&vault, quick());
    p.mute(&address, false).unwrap();
    until(&p, &address, |s| s.failure == Some(Failure::StillMuted));
    assert_eq!(*heard.lock().unwrap(), ["wrong password"], "asked once");
    p.connect(&address, Secret::new(PASSWORD.into())).unwrap();
    let s = until(&p, &address, |s| s.muted == Some(false));
    assert_eq!(s.failure, None);
}

#[test]
fn a_forgotten_password_goes_even_if_the_projector_is_silent() {
    // Answers nothing at all: its thread waits.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let vault = knowing(&address);
    let mut p = projectors(&vault, quick());
    p.watch(&[&address]).unwrap();
    p.forget(&address).unwrap();
    p.finish_forgetting(Duration::from_millis(50));
    assert!(vault.0.lock().unwrap().is_empty());
}

#[test]
fn on_while_its_warming_up_already_outlasts_its_silence() {
    use Act::{Say, Silent};
    let (address, _) = serve(
        true,
        &[
            Say("ERR3"),
            Say("3"),
            Silent,
            Silent,
            Silent,
            Silent,
            Say("1"),
        ],
    );
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::On).unwrap();
    let s = until(&p, &address, settled);
    assert_eq!((s.power, s.failure), (Some(Power::On), None));
}

/// Switched on by its remote just before: `ERR3`, then silent for a while.
#[test]
fn standby_while_it_warms_up_by_itself_outlasts_its_silence() {
    use Act::{Say, Silent};
    let script = [
        Say("ERR3"),
        Say("3"),
        Silent,
        Silent,
        Silent,
        Say("OK"),
        Say("2"),
        Say("0"),
    ];
    let (address, _) = serve(true, &script);
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::Standby).unwrap();
    let s = until(&p, &address, settled);
    assert_eq!((s.power, s.failure), (Some(Power::Standby), None));
}

#[test]
fn one_odd_answer_doesnt_end_a_switch_it_took() {
    use Act::{Odd, Say};
    let (address, _) = serve(true, &[Say("OK"), Say("3"), Odd, Say("3"), Say("1")]);
    let mut p = projectors(&knowing(&address), quick());
    p.power(&address, Target::On).unwrap();
    let s = until(&p, &address, settled);
    assert_eq!((s.power, s.failure), (Some(Power::On), None));
}

#[test]
fn the_same_order_twice_is_sent_once() {
    use Act::Say;
    let (address, heard) = serve(true, &[Say("OK"), Say("3"), Say("3"), Say("3"), Say("1")]);
    let mut p = projectors(&knowing(&address), quick());
    // Two displays of one projector.
    p.power(&address, Target::On).unwrap();
    p.power(&address, Target::On).unwrap();
    until(&p, &address, |s| s.power == Some(Power::On) && settled(s));
    let heard = heard.lock().unwrap();
    assert_eq!(heard.iter().filter(|l| *l == "%1POWR 1").count(), 1);
}

#[test]
fn a_blackout_is_still_muted_after_a_long_warm_up() {
    // Busy for more tries than are made one after the other.
    let (address, _) = serve_busy(true, &[Act::Say("3")], 9);
    let timing = Timing {
        limit: Duration::from_millis(60),
        ..quick()
    };
    let mut p = projectors(&knowing(&address), timing);
    p.mute(&address, true).unwrap();
    until(&p, &address, |s| s.muted == Some(true));
}
