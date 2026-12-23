//! PJLink, the projector control protocol published by JBMIA (classes 1 and 2).
//!
//! A projector listens on TCP [`PORT`]. On connecting it sends a greeting: `PJLINK 0`
//! (no password) or `PJLINK 1 <random>` (password set). Each request is one line,
//! `%<class><COMMAND> <parameter>` ended by a carriage return, and the projector answers
//! one line, `%<class><COMMAND>=<answer>`. With a password, the first request on a
//! connection starts with the MD5 of the greeting's random value and the password, in
//! lower-case hex ([`digest`]); the password itself is never sent. A wrong digest is
//! answered `PJLINK ERRA`.
//!
//! [`Session`] runs that conversation over any `Read + Write` (a `TcpStream`, or a fake
//! projector in tests) and keeps a [`Transcript`] of every line, with the digest left out,
//! for diagnosing a projector that doesn't do what it's told.

use std::fmt;
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// The TCP port PJLink projectors listen on (the specification's, for every class).
pub const PORT: u16 = 4352;

/// The longest line read: the specification caps a reply at 136 bytes with its CR; the
/// slack keeps a talkative projector's line whole without letting a stray stream run on.
const MAX_LINE: usize = 512;

/// The longest parameter a request may carry: 128 bytes (the specification's limit).
const MAX_PARAM: usize = 128;

/// What stands in the transcript for the digest, which an onlooker could test
/// passwords against.
pub const DIGEST_SHOWN: &str = "[md5 digest]";

/// Why talking to a projector failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Connecting, reading or writing failed (refused, timed out, reset).
    #[error("{0}")]
    Io(#[from] io::Error),
    /// The projector closed the connection before a whole line.
    #[error("the projector closed the connection")]
    Closed,
    /// A line longer than any PJLink line.
    #[error("a line longer than {MAX_LINE} bytes: not PJLink")]
    TooLong,
    /// The first line wasn't a PJLink greeting.
    #[error("not a PJLink greeting: {0:?}")]
    NotPjlink(String),
    /// The projector asks for a password and none was given.
    #[error("the projector asks for a password")]
    NeedsPassword,
    /// The projector refused the password (`PJLINK ERRA`).
    #[error("the projector refused the password")]
    AuthRefused,
    /// A reply that doesn't answer the request.
    #[error("unexpected reply: {0:?}")]
    BadReply(String),
    /// A request that isn't well formed (command, parameter or password).
    #[error("{0}")]
    BadRequest(String),
}

/// The greeting a projector sends when the connection opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Greeting {
    /// `PJLINK 0`: no password.
    Open,
    /// `PJLINK 1 <random>`: requests need the [`digest`] of this value and the password.
    Challenge(String),
}

/// Reads a greeting line (without its CR).
///
/// # Errors
/// [`Error::NotPjlink`] for anything else; [`Error::AuthRefused`] for `PJLINK ERRA`,
/// which some projectors send at once to a client they've locked out.
pub fn parse_greeting(line: &str) -> Result<Greeting, Error> {
    let mut words = line.split(' ');
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some("PJLINK"), Some("0"), None, None) => Ok(Greeting::Open),
        (Some("PJLINK"), Some("1"), Some(r), None) if !r.is_empty() => {
            Ok(Greeting::Challenge(r.to_owned()))
        }
        (Some("PJLINK"), Some("ERRA"), None, None) => Err(Error::AuthRefused),
        _ => Err(Error::NotPjlink(line.to_owned())),
    }
}

/// The answer to a challenge: MD5 of `random` then `password`, 32 lower-case hex digits.
pub fn digest(random: &str, password: &str) -> String {
    use md5::{Digest, Md5};
    let mut h = Md5::new();
    h.update(random.as_bytes());
    h.update(password.as_bytes());
    h.finalize()
        .iter()
        .fold(String::with_capacity(32), |mut s, b| {
            s.push_str(&format!("{b:02x}"));
            s
        })
}

/// Checks a password can be sent: not empty, no line breaks, at most 32 bytes (PJLink's
/// limit; projectors take letters and digits, some also `@`).
///
/// # Errors
/// [`Error::BadRequest`] saying what's wrong (never the password itself).
pub fn check_password(password: &str) -> Result<(), Error> {
    if password.is_empty() {
        return Err(Error::BadRequest("the password is empty".into()));
    }
    if password.len() > 32 {
        return Err(Error::BadRequest(
            "the password is longer than PJLink's 32 characters".into(),
        ));
    }
    if password.chars().any(char::is_control) {
        return Err(Error::BadRequest(
            "the password has a line break or control character".into(),
        ));
    }
    Ok(())
}

/// One request: class (1 or 2), a four-letter command and its parameter (`?` asks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub class: u8,
    pub command: String,
    pub param: String,
}

impl Request {
    /// A query: `%<class><command> ?`.
    pub fn query(class: u8, command: &str) -> Self {
        Self {
            class,
            command: command.to_owned(),
            param: "?".to_owned(),
        }
    }

    /// Reads `%1POWR ?`, `POWR ?` (class 1) or `%2SNUM ?`, as typed by a person.
    ///
    /// # Errors
    /// [`Error::BadRequest`] when it isn't a well-formed request.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let text = text.trim();
        let (class, rest) = match text.strip_prefix('%') {
            Some(r) => {
                let c = r.chars().next().and_then(|c| c.to_digit(10));
                match c {
                    Some(c @ 1..=2) => (c as u8, &r[1..]),
                    _ => {
                        return Err(Error::BadRequest("the class after % must be 1 or 2".into()));
                    }
                }
            }
            None => (1, text),
        };
        let (command, param) = rest.split_once(' ').unwrap_or((rest, ""));
        let r = Self {
            class,
            command: command.to_ascii_uppercase(),
            param: param.to_owned(),
        };
        r.check()?;
        Ok(r)
    }

    /// Checks the command is four letters or digits and the parameter fits on a line.
    fn check(&self) -> Result<(), Error> {
        if !(1..=2).contains(&self.class) {
            return Err(Error::BadRequest("the class must be 1 or 2".into()));
        }
        if self.command.len() != 4 || !self.command.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(Error::BadRequest(format!(
                "{:?} isn't a PJLink command (four letters, like POWR)",
                self.command
            )));
        }
        if self.param.is_empty() {
            return Err(Error::BadRequest(format!(
                "{} needs a parameter (? to ask)",
                self.command
            )));
        }
        if self.param.len() > MAX_PARAM || self.param.chars().any(char::is_control) {
            return Err(Error::BadRequest(
                "the parameter is too long or has a control character".into(),
            ));
        }
        Ok(())
    }

    /// The line as sent, without its CR: `%1POWR ?`.
    pub fn line(&self) -> String {
        format!("%{}{} {}", self.class, self.command, self.param)
    }
}

impl fmt::Display for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.line())
    }
}

/// The error codes a projector answers with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectorError {
    /// `ERR1`: it doesn't know the command.
    Undefined,
    /// `ERR2`: the parameter is out of range.
    OutOfParameter,
    /// `ERR3`: not now (warming up, cooling down, or in standby for some commands).
    UnavailableTime,
    /// `ERR4`: the projector itself has failed.
    ProjectorFailure,
}

impl ProjectorError {
    /// The code on the wire: `ERR1` … `ERR4`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Undefined => "ERR1",
            Self::OutOfParameter => "ERR2",
            Self::UnavailableTime => "ERR3",
            Self::ProjectorFailure => "ERR4",
        }
    }

    /// What it means, in a few words.
    pub fn meaning(self) -> &'static str {
        match self {
            Self::Undefined => "command not supported",
            Self::OutOfParameter => "parameter out of range",
            Self::UnavailableTime => "unavailable now (warming up, cooling down or in standby)",
            Self::ProjectorFailure => "projector failure",
        }
    }
}

/// A projector's answer to one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// `=OK`: a setting was taken.
    Ok,
    /// The answer to a query (may be empty: a projector with no name).
    Value(String),
    /// `=ERR1` … `=ERR4`.
    Error(ProjectorError),
}

/// Reads the reply to `request` (a line without its CR).
///
/// # Errors
/// [`Error::AuthRefused`] for `PJLINK ERRA`; [`Error::BadReply`] for a line that doesn't
/// answer this request.
pub fn parse_reply(request: &Request, line: &str) -> Result<Reply, Error> {
    if line == "PJLINK ERRA" {
        return Err(Error::AuthRefused);
    }
    let head = format!("%{}{}=", request.class, request.command);
    // Replies name the command as sent; some projectors answer in another case.
    let answer = line
        .get(..head.len())
        .filter(|h| h.eq_ignore_ascii_case(&head))
        .map(|_| &line[head.len()..])
        .ok_or_else(|| Error::BadReply(line.to_owned()))?;
    Ok(match answer {
        "OK" => Reply::Ok,
        "ERR1" => Reply::Error(ProjectorError::Undefined),
        "ERR2" => Reply::Error(ProjectorError::OutOfParameter),
        "ERR3" => Reply::Error(ProjectorError::UnavailableTime),
        "ERR4" => Reply::Error(ProjectorError::ProjectorFailure),
        v => Reply::Value(v.to_owned()),
    })
}

/// The power state `POWR ?` reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    /// `0`: standby (off, network still on).
    Standby,
    /// `1`: on.
    On,
    /// `2`: cooling down on its way to standby.
    Cooling,
    /// `3`: warming up on its way to on.
    WarmingUp,
}

impl Power {
    /// Reads `POWR`'s answer.
    pub fn parse(v: &str) -> Option<Self> {
        Some(match v {
            "0" => Self::Standby,
            "1" => Self::On,
            "2" => Self::Cooling,
            "3" => Self::WarmingUp,
            _ => return None,
        })
    }

    /// A stable lower-case name: `standby`, `on`, `cooling`, `warming_up`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Standby => "standby",
            Self::On => "on",
            Self::Cooling => "cooling",
            Self::WarmingUp => "warming_up",
        }
    }
}

/// How one part is doing, in `ERST ?`'s answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ok,
    Warning,
    Error,
}

impl Health {
    /// A stable lower-case name: `ok`, `warning`, `error`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// The parts `ERST ?` reports on, in its answer's order.
pub const ERROR_PARTS: [&str; 6] = ["fan", "lamp", "temperature", "cover", "filter", "other"];

/// Reads `ERST ?`'s six digits (0 ok, 1 warning, 2 error), in [`ERROR_PARTS`]' order.
pub fn parse_error_status(v: &str) -> Option<[Health; 6]> {
    let b = v.as_bytes();
    if b.len() != 6 {
        return None;
    }
    let mut out = [Health::Ok; 6];
    for (o, c) in out.iter_mut().zip(b) {
        *o = match c {
            b'0' => Health::Ok,
            b'1' => Health::Warning,
            b'2' => Health::Error,
            _ => return None,
        };
    }
    Some(out)
}

/// One lamp (or light source) in `LAMP ?`'s answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lamp {
    /// Hours it has been lit.
    pub hours: u32,
    pub on: bool,
}

/// Reads `LAMP ?`'s answer: pairs of hours and on (1) or off (0).
pub fn parse_lamps(v: &str) -> Option<Vec<Lamp>> {
    let words: Vec<&str> = v.split(' ').collect();
    if words.is_empty() || !words.len().is_multiple_of(2) {
        return None;
    }
    words
        .chunks(2)
        .map(|p| {
            Some(Lamp {
                hours: p[0].parse().ok()?,
                on: match p[1] {
                    "1" => true,
                    "0" => false,
                    _ => return None,
                },
            })
        })
        .collect()
}

/// Whether an address is on the local network: private (RFC 1918), link-local, loopback,
/// or an IPv6 unique-local address. Projector control is only sent to these.
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.is_loopback()
                // fc00::/7, unique local.
                || (first & 0xfe00) == 0xfc00
                // fe80::/10, link local.
                || (first & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(|v4| is_local(IpAddr::V4(v4)))
        }
    }
}

/// Which way a transcript line went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// To the projector.
    Sent,
    /// From the projector.
    Received,
    /// Not on the wire: what happened (connected, closed, an error).
    Note,
}

impl Direction {
    /// A stable lower-case name: `sent`, `received`, `note`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Received => "received",
            Self::Note => "note",
        }
    }
}

/// One line of a [`Transcript`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Since the transcript started.
    pub at: Duration,
    pub direction: Direction,
    /// The line without its CR; bytes outside printable ASCII as `\xNN`, the digest as
    /// [`DIGEST_SHOWN`].
    pub text: String,
}

/// Every line sent and received, in order, with when.
#[derive(Debug, Clone)]
pub struct Transcript {
    start: Instant,
    entries: Vec<Entry>,
}

impl Default for Transcript {
    fn default() -> Self {
        Self::new()
    }
}

impl Transcript {
    /// An empty transcript; times count from now.
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            entries: Vec::new(),
        }
    }

    /// Adds a line.
    pub fn push(&mut self, direction: Direction, text: impl Into<String>) {
        self.entries.push(Entry {
            at: self.start.elapsed(),
            direction,
            text: text.into(),
        });
    }

    /// The lines so far.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

/// Bytes as text: printable ASCII as is, anything else as `\xNN`.
fn shown(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len());
    for &b in bytes {
        if (0x20..0x7f).contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("\\x{b:02X}"));
        }
    }
    s
}

/// One connection to a projector: its greeting read, then requests one at a time.
#[derive(Debug)]
pub struct Session<T> {
    stream: T,
    greeting: Greeting,
    /// The digest to send before the next request, until one has been sent.
    pending_digest: Option<String>,
    /// Whether a request has gone out: the digest goes only with the first.
    sent_any: bool,
    transcript: Transcript,
}

impl<T: Read + Write> Session<T> {
    /// Reads the projector's greeting from a fresh connection, into `transcript`.
    ///
    /// # Errors
    /// When the greeting doesn't come or isn't PJLink; the transcript is lost with the
    /// session, so callers keep their own when they need it ([`Self::open_with`]).
    pub fn open(stream: T) -> Result<Self, Error> {
        Self::open_with(stream, Transcript::new()).map_err(|(e, _)| e)
    }

    /// [`Self::open`], continuing `transcript`, which comes back with the error.
    ///
    /// # Errors
    /// As [`Self::open`], with the transcript so far.
    pub fn open_with(
        mut stream: T,
        mut transcript: Transcript,
    ) -> Result<Self, (Error, Transcript)> {
        let line = match read_line(&mut stream) {
            Ok(l) => l,
            Err(e) => return Err((e, transcript)),
        };
        transcript.push(Direction::Received, shown(&line));
        let text = String::from_utf8_lossy(&line).into_owned();
        match parse_greeting(&text) {
            Ok(greeting) => Ok(Self {
                stream,
                greeting,
                pending_digest: None,
                sent_any: false,
                transcript,
            }),
            Err(e) => Err((e, transcript)),
        }
    }

    /// What the projector said when the connection opened.
    pub fn greeting(&self) -> &Greeting {
        &self.greeting
    }

    /// Gives the password for a projector that asked for one (ignored when it didn't).
    ///
    /// # Errors
    /// [`Error::BadRequest`] when the password can't be sent ([`check_password`]).
    pub fn authenticate(&mut self, password: &str) -> Result<(), Error> {
        check_password(password)?;
        if let Greeting::Challenge(random) = &self.greeting {
            self.pending_digest = Some(digest(random, password));
        }
        Ok(())
    }

    /// Sends a request and reads its reply.
    ///
    /// # Errors
    /// [`Error::NeedsPassword`] before sending when the projector asked for a password and
    /// none was given; [`Error::AuthRefused`] when it refused the one given; otherwise
    /// I/O and malformed replies.
    pub fn ask(&mut self, request: &Request) -> Result<Reply, Error> {
        request.check()?;
        let digest = match (&self.greeting, self.pending_digest.take()) {
            (Greeting::Challenge(_), Some(d)) => Some(d),
            (Greeting::Challenge(_), None) if !self.sent_any => {
                return Err(Error::NeedsPassword);
            }
            _ => None,
        };
        let line = request.line();
        let shown_line = match &digest {
            Some(_) => format!("{DIGEST_SHOWN}{line}"),
            None => line.clone(),
        };
        let mut wire = digest.unwrap_or_default();
        wire.push_str(&line);
        wire.push('\r');
        self.transcript.push(Direction::Sent, shown_line);
        self.sent_any = true;
        self.stream.write_all(wire.as_bytes())?;
        self.stream.flush()?;
        let reply = read_line(&mut self.stream)?;
        self.transcript.push(Direction::Received, shown(&reply));
        parse_reply(request, &String::from_utf8_lossy(&reply))
    }

    /// Adds a note (not on the wire) to the transcript.
    pub fn note(&mut self, text: impl Into<String>) {
        self.transcript.push(Direction::Note, text);
    }

    /// Every line so far.
    pub fn transcript(&self) -> &Transcript {
        &self.transcript
    }

    /// Takes the transcript out, leaving an empty one (before connecting again).
    pub fn take_transcript(&mut self) -> Transcript {
        std::mem::take(&mut self.transcript)
    }

    /// Ends the session, keeping its transcript.
    pub fn into_transcript(self) -> Transcript {
        self.transcript
    }
}

/// Reads up to a CR (a LF before or after it is dropped), without the CR.
fn read_line(r: &mut impl Read) -> Result<Vec<u8>, Error> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match r.read(&mut byte) {
            Ok(0) => return Err(Error::Closed),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
        match byte[0] {
            b'\r' => return Ok(line),
            b'\n' => {}
            b => {
                if line.len() >= MAX_LINE {
                    return Err(Error::TooLong);
                }
                line.push(b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A projector that answers from a script: `input` is what it sends, `output` what
    /// it was sent.
    struct Fake {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Fake {
        fn new(says: &str) -> Self {
            Self {
                input: io::Cursor::new(says.as_bytes().to_vec()),
                output: Vec::new(),
            }
        }
        fn sent(&self) -> String {
            String::from_utf8(self.output.clone()).unwrap()
        }
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.input.read(buf)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_digest_matches_the_specifications_example() {
        // PJLink specification, "Authentication procedure": random 498e4a67, password
        // JBMIAProjectorLink.
        assert_eq!(
            digest("498e4a67", "JBMIAProjectorLink"),
            "5d8409bc1c3fa39749434aa3a5c38682"
        );
    }

    #[test]
    fn greetings_are_read() {
        assert_eq!(parse_greeting("PJLINK 0").unwrap(), Greeting::Open);
        assert_eq!(
            parse_greeting("PJLINK 1 498e4a67").unwrap(),
            Greeting::Challenge("498e4a67".into())
        );
        assert!(matches!(
            parse_greeting("PJLINK ERRA"),
            Err(Error::AuthRefused)
        ));
        assert!(matches!(
            parse_greeting("HTTP/1.1 400"),
            Err(Error::NotPjlink(_))
        ));
        assert!(matches!(
            parse_greeting("PJLINK 1"),
            Err(Error::NotPjlink(_))
        ));
    }

    #[test]
    fn requests_are_read_as_people_type_them() {
        let r = Request::parse("%2snum ?").unwrap();
        assert_eq!(r.line(), "%2SNUM ?");
        assert_eq!(Request::parse("POWR 1").unwrap().line(), "%1POWR 1");
        for bad in ["%3POWR ?", "POW ?", "POWR", "%1PO-R ?", "%1POWR a\rb"] {
            assert!(Request::parse(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn replies_are_matched_to_their_request() {
        let q = Request::query(1, "POWR");
        assert_eq!(
            parse_reply(&q, "%1POWR=1").unwrap(),
            Reply::Value("1".into())
        );
        assert_eq!(parse_reply(&q, "%1powr=OK").unwrap(), Reply::Ok);
        assert_eq!(
            parse_reply(&q, "%1POWR=ERR3").unwrap(),
            Reply::Error(ProjectorError::UnavailableTime)
        );
        assert_eq!(
            parse_reply(&Request::query(1, "NAME"), "%1NAME=").unwrap(),
            Reply::Value(String::new())
        );
        assert!(matches!(
            parse_reply(&q, "PJLINK ERRA"),
            Err(Error::AuthRefused)
        ));
        assert!(matches!(
            parse_reply(&q, "%1INPT=31"),
            Err(Error::BadReply(_))
        ));
        assert!(matches!(
            parse_reply(&q, "%2POWR=1"),
            Err(Error::BadReply(_))
        ));
    }

    #[test]
    fn answers_are_decoded() {
        assert_eq!(Power::parse("3"), Some(Power::WarmingUp));
        assert_eq!(Power::parse("4"), None);
        let e = parse_error_status("020001").unwrap();
        assert_eq!(e[1], Health::Error);
        assert_eq!(e[5], Health::Warning);
        assert_eq!(parse_error_status("0200"), None);
        assert_eq!(
            parse_lamps("1284 1 20 0").unwrap(),
            vec![
                Lamp {
                    hours: 1284,
                    on: true
                },
                Lamp {
                    hours: 20,
                    on: false
                }
            ]
        );
        assert_eq!(parse_lamps("1284"), None);
        assert_eq!(parse_lamps("x 1"), None);
    }

    #[test]
    fn only_local_addresses_count_as_local() {
        for local in [
            "192.168.1.40",
            "10.0.0.2",
            "172.16.5.1",
            "169.254.3.3",
            "127.0.0.1",
            "fd12::1",
            "fe80::1",
            "::ffff:192.168.0.9",
        ] {
            assert!(is_local(local.parse().unwrap()), "{local}");
        }
        for public in ["8.8.8.8", "172.32.0.1", "2001:db8::1", "::ffff:1.1.1.1"] {
            assert!(!is_local(public.parse().unwrap()), "{public}");
        }
    }

    #[test]
    fn an_open_projector_gets_plain_requests() {
        let mut s = Session::open(Fake::new("PJLINK 0\r%1POWR=0\r%1POWR=OK\r")).unwrap();
        assert_eq!(s.greeting(), &Greeting::Open);
        assert_eq!(
            s.ask(&Request::query(1, "POWR")).unwrap(),
            Reply::Value("0".into())
        );
        assert_eq!(
            s.ask(&Request::parse("POWR 1").unwrap()).unwrap(),
            Reply::Ok
        );
        assert_eq!(s.stream.sent(), "%1POWR ?\r%1POWR 1\r");
    }

    #[test]
    fn the_digest_goes_with_the_first_request_only_and_never_into_the_transcript() {
        let mut s = Session::open(Fake::new("PJLINK 1 498e4a67\r%1POWR=1\r%1NAME=HALL\r")).unwrap();
        assert!(matches!(
            s.ask(&Request::query(1, "POWR")),
            Err(Error::NeedsPassword)
        ));
        s.authenticate("JBMIAProjectorLink").unwrap();
        s.ask(&Request::query(1, "POWR")).unwrap();
        s.ask(&Request::query(1, "NAME")).unwrap();
        assert_eq!(
            s.stream.sent(),
            "5d8409bc1c3fa39749434aa3a5c38682%1POWR ?\r%1NAME ?\r"
        );
        let lines: Vec<String> = s
            .transcript()
            .entries()
            .iter()
            .map(|e| e.text.clone())
            .collect();
        assert_eq!(
            lines,
            [
                "PJLINK 1 498e4a67",
                "[md5 digest]%1POWR ?",
                "%1POWR=1",
                "%1NAME ?",
                "%1NAME=HALL"
            ]
        );
        assert!(!lines.iter().any(|l| l.contains("5d8409bc")));
    }

    #[test]
    fn a_refused_password_is_said_so() {
        let mut s = Session::open(Fake::new("PJLINK 1 00112233\rPJLINK ERRA\r")).unwrap();
        s.authenticate("wrong").unwrap();
        assert!(matches!(
            s.ask(&Request::query(1, "POWR")),
            Err(Error::AuthRefused)
        ));
    }

    #[test]
    fn odd_bytes_and_cut_lines_are_shown_not_trusted() {
        let mut s = Session::open(Fake::new("PJLINK 0\r%1NAME=Café\r%1POWR=")).unwrap();
        s.ask(&Request::query(1, "NAME")).unwrap();
        assert_eq!(s.transcript().entries()[2].text, "%1NAME=Caf\\xC3\\xA9");
        assert!(matches!(
            s.ask(&Request::query(1, "POWR")),
            Err(Error::Closed)
        ));
        let long = format!("PJLINK 0\r%1NAME={}\r", "x".repeat(MAX_LINE));
        let mut s = Session::open(Fake::new(&long)).unwrap();
        assert!(matches!(
            s.ask(&Request::query(1, "NAME")),
            Err(Error::TooLong)
        ));
    }

    #[test]
    fn a_wrong_greeting_keeps_the_transcript() {
        let Err((e, t)) = Session::open_with(Fake::new("SSH-2.0-OpenSSH\r"), Transcript::new())
        else {
            panic!("not PJLink, but opened");
        };
        assert!(matches!(e, Error::NotPjlink(_)));
        assert_eq!(t.entries()[0].text, "SSH-2.0-OpenSSH");
    }

    #[test]
    fn passwords_are_checked_before_sending() {
        assert!(check_password("").is_err());
        assert!(check_password(&"a".repeat(33)).is_err());
        assert!(check_password("a\rb").is_err());
        check_password("Hall@2026").unwrap();
    }
}
