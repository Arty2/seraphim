//! `seraphim-cli projector`: talks PJLink to a projector on the local network and shows
//! every line of the conversation, for setting one up and finding out why it doesn't
//! answer.
//!
//! Unlike the rest of the CLI this reaches outside the PC: a TCP connection to the address
//! given, only when it is on the local network ([`seraphim_core::pjlink::is_local`]). `on`
//! and `standby` change the projector; `probe`, `status` and a query sent with `send` only
//! ask. The password is never printed, and the digest that stands for it is left out of
//! the transcript.

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use seraphim_core::model::Monitor;
use seraphim_core::pjlink::{
    self, Direction, ERROR_PARTS, Greeting, Power, Reply, Request, Session, Transcript,
};
use serde_json::{Map, Value, json};

use crate::{CliError, VERSION};

/// How long to wait to connect, and for each reply, unless `--timeout` says otherwise.
/// Projectors answer within a second; a few more cover one busy warming up.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

/// How long `--wait` follows a projector warming up or cooling down. Epson's laser
/// models take well under a minute; lamp projectors up to about two.
pub const WAIT_LIMIT: Duration = Duration::from_secs(180);

/// How often `--wait` asks for the power state.
const WAIT_EVERY: Duration = Duration::from_secs(2);

/// The environment variable read for the password when `--password-stdin` isn't given.
pub const PASSWORD_ENV: &str = "SERAPHIM_PJLINK_PASSWORD";

/// What to do with the projector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Every query worth asking: identity, power, errors, lamps, inputs; class 2's too.
    Probe,
    /// Power, errors, lamp hours, A/V mute, input.
    Status,
    /// Switch on (`POWR 1`).
    On,
    /// To standby (`POWR 0`).
    Standby,
    /// One request as typed: `%1POWR ?`, `INPT 31`.
    Send(Request),
}

impl Action {
    fn name(&self) -> &'static str {
        match self {
            Self::Probe => "probe",
            Self::Status => "status",
            Self::On => "on",
            Self::Standby => "standby",
            Self::Send(_) => "send",
        }
    }
}

/// `projector <address> [<action>]` and its options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// As given: `192.168.1.40`, `192.168.1.40:4352`, `[fe80::1]:4352`, `hall-proj`.
    pub address: String,
    pub action: Action,
    /// Read the password from the first line of standard input.
    pub password_stdin: bool,
    /// After `on` or `standby`, follow the power state until it gets there.
    pub wait: bool,
    /// How long `wait` follows it; [`WAIT_LIMIT`] from the command line.
    pub wait_limit: Duration,
    pub timeout: Duration,
}

impl Args {
    /// Reads the words after `projector`.
    ///
    /// # Errors
    /// [`CliError::Usage`] when they don't make a projector command.
    pub fn parse(
        words: &[String],
        password_stdin: bool,
        wait: bool,
        timeout: Option<Duration>,
    ) -> Result<Self, CliError> {
        let usage = |m: &str| CliError::Usage(m.to_owned());
        let address = words
            .first()
            .ok_or_else(|| usage("projector needs an address (like 192.168.1.40)"))?
            .clone();
        let rest: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let action = match rest.as_slice() {
            [] | ["probe"] => Action::Probe,
            ["status"] => Action::Status,
            ["on"] => Action::On,
            ["standby" | "off"] => Action::Standby,
            ["send", request @ ..] if !request.is_empty() => {
                Action::Send(Request::parse(&request.join(" ")).map_err(|e| usage(&e.to_string()))?)
            }
            ["send"] => return Err(usage("send needs a request, like \"%1POWR ?\"")),
            [other, ..] => {
                return Err(usage(&format!(
                    "unknown projector action {other} (probe, status, on, standby, send)"
                )));
            }
        };
        if wait && !matches!(action, Action::On | Action::Standby) {
            return Err(usage("--wait goes with projector on or standby"));
        }
        Ok(Self {
            address,
            action,
            password_stdin,
            wait,
            wait_limit: WAIT_LIMIT,
            timeout: timeout.unwrap_or(DEFAULT_TIMEOUT),
        })
    }
}

/// The addresses to try for `address`, all on the local network.
///
/// # Errors
/// [`CliError::Usage`] when it can't be read or resolved, or isn't on the local network.
pub fn resolve(address: &str) -> Result<Vec<SocketAddr>, CliError> {
    let with_port = if address.parse::<SocketAddr>().is_ok() {
        address.to_owned()
    } else if let Ok(ip) = address.parse::<std::net::IpAddr>() {
        SocketAddr::new(ip, pjlink::PORT).to_string()
    } else if address
        .rsplit_once(':')
        .is_some_and(|(h, p)| !h.contains(':') && p.parse::<u16>().is_ok())
    {
        address.to_owned()
    } else {
        format!("{address}:{}", pjlink::PORT)
    };
    let all: Vec<SocketAddr> = with_port
        .to_socket_addrs()
        .map_err(|e| CliError::Usage(format!("{address}: {e}")))?
        .collect();
    let local: Vec<SocketAddr> = all
        .iter()
        .copied()
        .filter(|a| pjlink::is_local(a.ip()))
        .collect();
    if local.is_empty() {
        return Err(CliError::Usage(if all.is_empty() {
            format!("{address} doesn't resolve to an address")
        } else {
            format!(
                "{address} isn't on the local network ({}): projectors are only reached on private addresses",
                all[0].ip()
            )
        }));
    }
    Ok(local)
}

/// Where the password comes from, asked only when the projector wants one.
pub trait Password {
    /// The password, or `None` when there's none to give.
    fn get(&mut self) -> Option<String>;
    /// Whether getting it may take a person's time (a prompt): the connection is made
    /// again afterwards, as projectors drop an idle one.
    fn is_prompt(&self) -> bool {
        false
    }
}

/// A password already known (tests, `--password-stdin`, the environment).
#[derive(Debug, Clone)]
pub struct Given(pub Option<String>);

impl Password for Given {
    fn get(&mut self) -> Option<String> {
        self.0.clone()
    }
}

/// Runs `args` against the projector. `monitors`, when known, are checked against the
/// projector's serial number (does this address belong to a connected display?).
///
/// # Errors
/// The error, and the reply so far with its transcript, to print with it.
pub fn run(
    args: &Args,
    password: &mut dyn Password,
    monitors: Option<&[Monitor]>,
) -> Result<Value, (CliError, Value)> {
    let addrs = resolve(&args.address).map_err(|e| (e, Value::Null))?;
    let mut out = Out::new(args);
    let result = act(args, &addrs, password, &mut out);
    if let Some(ms) = monitors {
        out.match_displays(ms);
    }
    let reply = out.finish(&addrs[0]);
    match result {
        Ok(()) => Ok(reply),
        Err(e) => Err((e, reply)),
    }
}

/// The reply being built: what was asked and answered, and the transcript.
struct Out {
    action: &'static str,
    transcript: Transcript,
    replies: Vec<Value>,
    info: Map<String, Value>,
    auth: Option<&'static str>,
    power: Option<Power>,
    states: Vec<Value>,
    displays: Option<Vec<Value>>,
}

impl Out {
    fn new(args: &Args) -> Self {
        Self {
            action: args.action.name(),
            transcript: Transcript::new(),
            replies: Vec::new(),
            info: Map::new(),
            auth: None,
            power: None,
            states: Vec::new(),
            displays: None,
        }
    }

    fn note(&mut self, text: impl Into<String>) {
        self.transcript.push(Direction::Note, text);
    }

    fn finish(self, addr: &SocketAddr) -> Value {
        let transcript: Vec<Value> = self
            .transcript
            .entries()
            .iter()
            .map(|e| {
                json!({
                    "ms": e.at.as_millis() as u64,
                    "direction": e.direction.name(),
                    "text": e.text,
                })
            })
            .collect();
        json!({
            "version": VERSION,
            "projector": { "address": addr.ip().to_string(), "port": addr.port() },
            "action": self.action,
            "auth": self.auth,
            "info": self.info,
            "power": self.power.map(Power::name),
            "states": self.states,
            "displays": self.displays,
            "replies": self.replies,
            "transcript": transcript,
        })
    }

    /// Lists the connected displays that could be this projector (Epson's, or any whose
    /// serial is the projector's), and whether each serial matches.
    fn match_displays(&mut self, monitors: &[Monitor]) {
        let serial = self
            .info
            .get("serial")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let list: Vec<Value> = monitors
            .iter()
            .filter_map(|m| {
                let edid_str = m.edid.as_ref().and_then(|e| e.serial_str.clone()).or_else(|| m.key.serial_str.clone());
                let edid_num = m.edid.as_ref().and_then(|e| e.serial).or(m.key.serial);
                let matches = serial.as_deref().is_some_and(|s| serial_matches(s, edid_str.as_deref(), edid_num));
                (matches || m.key.pnp_id == "EPS").then(|| {
                    json!({
                        "number": m.number,
                        "id": m.key.id(),
                        "model": m.edid.as_ref().and_then(|e| e.name.clone()).unwrap_or_else(|| m.friendly_name.clone()),
                        "edid_serial": edid_str,
                        "edid_serial_number": edid_num,
                        "matches": matches,
                    })
                })
            })
            .collect();
        self.displays = Some(list);
    }
}

/// Whether the serial a projector reports is the one its EDID carries, as text or as the
/// number (decimal or hex), ignoring case and spaces.
pub fn serial_matches(projector: &str, edid_str: Option<&str>, edid_num: Option<u32>) -> bool {
    let norm = |s: &str| s.trim().to_ascii_uppercase();
    let p = norm(projector);
    if p.is_empty() {
        return false;
    }
    edid_str.is_some_and(|s| norm(s) == p)
        || edid_num
            .is_some_and(|n| p == n.to_string() || p == format!("{n:X}") || p == format!("{n:08X}"))
}

/// Connects to the first address that answers.
fn connect(addrs: &[SocketAddr], timeout: Duration, out: &mut Out) -> Result<TcpStream, CliError> {
    let mut last = None;
    for a in addrs {
        out.note(format!("connecting to {a}"));
        let t = Instant::now();
        match TcpStream::connect_timeout(a, timeout) {
            Ok(s) => {
                out.note(format!("connected in {} ms", t.elapsed().as_millis()));
                s.set_read_timeout(Some(timeout))
                    .map_err(|e| CliError::Failed(e.to_string()))?;
                s.set_write_timeout(Some(timeout))
                    .map_err(|e| CliError::Failed(e.to_string()))?;
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) => {
                out.note(format!("no connection: {e}"));
                last = Some((a, e));
            }
        }
    }
    let (a, e) = last.expect("resolve returns at least one address");
    Err(CliError::Failed(format!(
        "no PJLink answer at {a}: {e}. Is the projector on this network, with PJLink on and its \
         standby mode keeping the network up (Epson: Standby Mode, Communication On)?"
    )))
}

/// Opens a session: connects, reads the greeting and gives the password if asked.
fn open(
    args: &Args,
    addrs: &[SocketAddr],
    password: &mut dyn Password,
    known: &mut Option<String>,
    out: &mut Out,
) -> Result<Session<TcpStream>, CliError> {
    let stream = connect(addrs, args.timeout, out)?;
    let transcript = std::mem::take(&mut out.transcript);
    let mut session = match Session::open_with(stream, transcript) {
        Ok(s) => s,
        Err((e, t)) => {
            out.transcript = t;
            return Err(failed(&e, out));
        }
    };
    match session.greeting().clone() {
        Greeting::Open => {
            out.auth = Some("none");
            session.note("no password set on the projector");
        }
        Greeting::Challenge(_) => {
            out.auth = Some("password");
            if known.is_none() {
                let prompt = password.is_prompt();
                *known = password.get();
                if known.is_some() && prompt {
                    // The prompt may have taken longer than the projector waits.
                    session.note("password typed; connecting again for a fresh greeting");
                    out.transcript = session.into_transcript();
                    return open(args, addrs, password, known, out);
                }
            }
            match known {
                Some(p) => {
                    session
                        .authenticate(p)
                        .map_err(|e| CliError::Usage(e.to_string()))?;
                    session.note("password given: the first request carries its digest");
                }
                None => {
                    session.note("the projector asks for a password; none given");
                    out.transcript = session.into_transcript();
                    return Err(CliError::Failed(format!(
                        "the projector asks for its PJLink password: give it with --password-stdin \
                         or the {PASSWORD_ENV} environment variable"
                    )));
                }
            }
        }
    }
    Ok(session)
}

/// The error for a failure in the conversation, noted in the transcript.
fn failed(e: &pjlink::Error, out: &mut Out) -> CliError {
    out.note(format!("error: {e}"));
    CliError::Failed(message(e))
}

/// What to tell a person about a failure in the conversation.
fn message(e: &pjlink::Error) -> String {
    match e {
        pjlink::Error::AuthRefused => {
            "the projector refused the password (PJLINK ERRA): check its PJLink password".into()
        }
        pjlink::Error::Io(io)
            if matches!(
                io.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            "the projector didn't answer in time (--timeout gives it longer)".into()
        }
        other => other.to_string(),
    }
}

/// Asks one request, records it in `replies`, and returns its reply.
fn ask(
    session: &mut Session<TcpStream>,
    request: &Request,
    out: &mut Out,
) -> Result<Reply, CliError> {
    match session.ask(request) {
        Ok(reply) => {
            let (value, error) = match &reply {
                Reply::Ok => (json!("OK"), Value::Null),
                Reply::Value(v) => (json!(v), Value::Null),
                Reply::Error(e) => (
                    Value::Null,
                    json!({ "code": e.code(), "meaning": e.meaning() }),
                ),
            };
            if let Reply::Error(e) = &reply {
                session.note(format!("{}: {}", e.code(), e.meaning()));
            }
            out.replies
                .push(json!({ "request": request.line(), "reply": value, "error": error }));
            Ok(reply)
        }
        Err(e) => {
            // The transcript lives in the session until it ends; the note goes there.
            session.note(format!("error: {e}"));
            Err(CliError::Failed(message(&e)))
        }
    }
}

/// The queries `probe` makes, by class, and the `info` key each answer goes under.
const PROBE_1: [(&str, &str); 11] = [
    ("CLSS", "class"),
    ("INF1", "manufacturer"),
    ("INF2", "product"),
    ("INFO", "other"),
    ("NAME", "name"),
    ("POWR", "power"),
    ("ERST", "errors"),
    ("LAMP", "lamps"),
    ("INST", "inputs"),
    ("INPT", "input"),
    ("AVMT", "av_mute"),
];
const PROBE_2: [(&str, &str); 6] = [
    ("SNUM", "serial"),
    ("SVER", "software"),
    ("RLMP", "lamp_model"),
    ("RFIL", "filter_model"),
    ("FILT", "filter_hours"),
    ("IRES", "input_resolution"),
];
const STATUS: [(&str, &str); 4] = [
    ("POWR", "power"),
    ("ERST", "errors"),
    ("LAMP", "lamps"),
    ("AVMT", "av_mute"),
];

fn act(
    args: &Args,
    addrs: &[SocketAddr],
    password: &mut dyn Password,
    out: &mut Out,
) -> Result<(), CliError> {
    let mut known = None;
    let mut session = open(args, addrs, password, &mut known, out)?;
    let r = converse(args, addrs, password, &mut known, &mut session, out);
    // The session holds the whole transcript, unless connecting again failed and left it
    // in `out`.
    let t = session.into_transcript();
    if !t.entries().is_empty() {
        out.transcript = t;
    }
    out.note("connection closed");
    r
}

fn converse(
    args: &Args,
    addrs: &[SocketAddr],
    password: &mut dyn Password,
    known: &mut Option<String>,
    session: &mut Session<TcpStream>,
    out: &mut Out,
) -> Result<(), CliError> {
    match &args.action {
        Action::Probe => {
            query_all(session, 1, &PROBE_1, out)?;
            if out
                .info
                .get("class")
                .and_then(Value::as_str)
                .is_some_and(|c| c >= "2")
            {
                query_all(session, 2, &PROBE_2, out)?;
            } else {
                session.note("class 1 only: no serial number, software version or filter queries");
            }
            Ok(())
        }
        Action::Status => query_all(session, 1, &STATUS, out),
        Action::Send(r) => {
            if let Reply::Value(v) = ask(session, r, out)? {
                store(out, &r.command, &r.command.to_ascii_lowercase(), &v);
            }
            Ok(())
        }
        Action::On | Action::Standby => {
            let on = args.action == Action::On;
            let r = Request {
                class: 1,
                command: "POWR".into(),
                param: if on { "1" } else { "0" }.into(),
            };
            match ask(session, &r, out)? {
                Reply::Ok => {}
                Reply::Error(e) => {
                    return Err(CliError::Failed(format!(
                        "the projector answered {}: {}",
                        e.code(),
                        e.meaning()
                    )));
                }
                Reply::Value(v) => {
                    return Err(CliError::Failed(format!("unexpected answer {v:?}")));
                }
            }
            let target = if on { Power::On } else { Power::Standby };
            follow(args, addrs, password, known, session, target, out)
        }
    }
}

/// Asks each query, storing answers under their keys; a projector's error (it doesn't
/// know one) doesn't stop the rest.
fn query_all(
    session: &mut Session<TcpStream>,
    class: u8,
    queries: &[(&str, &str)],
    out: &mut Out,
) -> Result<(), CliError> {
    for (command, key) in queries {
        if let Reply::Value(v) = ask(session, &Request::query(class, command), out)? {
            store(out, command, key, &v);
        }
    }
    Ok(())
}

/// Puts an answer in `info`, decoded where its form is known.
fn store(out: &mut Out, command: &str, key: &str, v: &str) {
    let value = match command {
        "POWR" => match Power::parse(v) {
            Some(p) => {
                out.power = Some(p);
                json!(p.name())
            }
            None => json!(v),
        },
        "ERST" => pjlink::parse_error_status(v).map_or_else(
            || json!(v),
            |h| {
                Value::Object(
                    ERROR_PARTS
                        .iter()
                        .zip(h)
                        .map(|(part, h)| ((*part).to_owned(), json!(h.name())))
                        .collect(),
                )
            },
        ),
        "LAMP" => pjlink::parse_lamps(v).map_or_else(
            || json!(v),
            |ls| {
                Value::Array(
                    ls.iter()
                        .map(|l| json!({ "hours": l.hours, "on": l.on }))
                        .collect(),
                )
            },
        ),
        "INST" => Value::Array(
            v.split(' ')
                .filter(|s| !s.is_empty())
                .map(|s| json!(s))
                .collect(),
        ),
        "AVMT" => json!(match v {
            "11" => "video muted",
            "21" => "audio muted",
            "31" => "video and audio muted",
            "30" => "off",
            other => other,
        }),
        _ => json!(v),
    };
    out.info.insert(key.to_owned(), value);
}

/// After `POWR 1` or `0`: one look at the state, or with `--wait`, a look every
/// [`WAIT_EVERY`] until it reaches `target` (connecting again if the projector hangs up).
/// The projector took the request already: without `--wait`, one that doesn't answer the
/// look is only noted.
fn follow(
    args: &Args,
    addrs: &[SocketAddr],
    password: &mut dyn Password,
    known: &mut Option<String>,
    session: &mut Session<TcpStream>,
    target: Power,
    out: &mut Out,
) -> Result<(), CliError> {
    let start = Instant::now();
    let mut last = None;
    let too_long = || {
        (start.elapsed() >= args.wait_limit).then(|| {
            CliError::Failed(format!(
                "still not {} after {} s",
                target.name(),
                args.wait_limit.as_secs()
            ))
        })
    };
    loop {
        let state = match ask(session, &Request::query(1, "POWR"), out) {
            Ok(Reply::Value(v)) => Power::parse(&v),
            Ok(_) => None,
            Err(_) if args.wait => {
                // Some projectors drop the connection while switching, and refuse a new
                // one for a while: tried until the limit, asked no more often than one
                // that answers. The new lines go after the old ones.
                out.transcript = session.take_transcript();
                *session = loop {
                    if let Some(e) = too_long() {
                        return Err(e);
                    }
                    std::thread::sleep(WAIT_EVERY);
                    out.note("connecting again");
                    match open(args, addrs, password, known, out) {
                        Ok(s) => break s,
                        // What it asks for can't be given: waiting won't change that.
                        Err(e @ CliError::Usage(_)) => return Err(e),
                        Err(_) => {}
                    }
                };
                continue;
            }
            // Noted by `ask`.
            Err(_) => return Ok(()),
        };
        if let Some(p) = state {
            out.power = Some(p);
            if last != Some(p) {
                out.states
                    .push(json!({ "seconds": start.elapsed().as_secs(), "power": p.name() }));
                last = Some(p);
            }
            if p == target || !args.wait {
                return Ok(());
            }
        }
        if !args.wait {
            return Ok(());
        }
        if let Some(e) = too_long() {
            return Err(e);
        }
        std::thread::sleep(WAIT_EVERY);
    }
}

/// The reply with its error, for stderr: `{"version":1,"error":{…},…the reply}`.
pub fn error_reply(e: &CliError, partial: &Value) -> Value {
    let mut v = e.to_json();
    if let (Value::Object(o), Value::Object(p)) = (&mut v, partial) {
        for (k, val) in p {
            if k != "version" {
                o.insert(k.clone(), val.clone());
            }
        }
    }
    v
}
