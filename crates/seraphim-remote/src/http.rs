//! The little of HTTP/1.1 the remote's page needs: requests read with hard limits,
//! responses written whole.

use std::io::{self, Read, Write};
use std::time::Instant;

/// The longest request line and headers, bytes. Browsers send well under 2 KB.
const MAX_HEAD: usize = 8 * 1024;
/// The most headers.
const MAX_HEADERS: usize = 64;
/// The longest body, bytes: a request is a line of JSON, its message at most
/// [`seraphim_core::remote::MAX_MESSAGE_CHARS`] characters.
pub(crate) const MAX_BODY: usize = 8 * 1024;

/// What a browser may ask with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
}

/// A request, read whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    pub method: Method,
    /// Without its query.
    pub path: String,
    /// Names in lower case.
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The connection stays open for another request.
    pub keep: bool,
}

/// Why no request came.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Bad {
    /// The other side closed, or said nothing in time: nothing to answer.
    #[error("closed")]
    Closed,
    /// Not a request this server takes; the status to answer with.
    #[error("refused with {0}")]
    Refused(u16),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl Request {
    /// A header's value, by its name in lower case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// A cookie's value.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?
            .split(';')
            .filter_map(|c| c.trim().split_once('='))
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v)
    }

    /// Whether it comes from the page itself: JSON, and from this very address when the
    /// browser says where from. Another site can't send that without asking first.
    pub fn is_from_page(&self) -> bool {
        self.is_own("application/json")
    }

    /// [`Self::is_from_page`], for a body of `kind`: one no form can send.
    pub fn is_own(&self, kind: &str) -> bool {
        let same = self
            .header("content-type")
            .is_some_and(|t| t.split(';').next().map(str::trim) == Some(kind));
        let own = match (self.header("origin"), self.header("host")) {
            (None, _) => true,
            (Some(o), Some(h)) => o.split_once("://").is_some_and(|(_, from)| from == h),
            (Some(_), None) => false,
        };
        same && own
    }

    /// Reads one request, all of it by `until`; `most` says how long a body may be, from what
    /// comes before it.
    pub fn read(
        from: &mut impl Read,
        rest: &mut Vec<u8>,
        until: Instant,
        most: impl FnOnce(&Self) -> usize,
    ) -> Result<Self, Bad> {
        let mut chunk = [0u8; 16 * 1024];
        let mut more = |buf: &mut Vec<u8>| -> Result<(), Bad> {
            // One byte at a time would otherwise keep a connection for ever.
            if Instant::now() >= until {
                return Err(Bad::Closed);
            }
            match from.read(&mut chunk) {
                Ok(0) => Err(Bad::Closed),
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    Ok(())
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(()),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    Err(Bad::Closed)
                }
                Err(e) => Err(e.into()),
            }
        };
        let head = loop {
            if let Some(at) = rest.windows(4).position(|w| w == b"\r\n\r\n") {
                break at;
            }
            if rest.len() > MAX_HEAD {
                return Err(Bad::Refused(431));
            }
            more(rest)?;
        };
        let (mut request, length) = parse_head(&rest[..head])?;
        if length > MAX_BODY && length > most(&request) {
            return Err(Bad::Refused(413));
        }
        let end = head + 4 + length;
        while rest.len() < end {
            more(rest)?;
        }
        request.body = rest[head + 4..end].to_vec();
        rest.drain(..end);
        Ok(request)
    }
}

/// The request line and headers, and the length of the body to come.
fn parse_head(head: &[u8]) -> Result<(Request, usize), Bad> {
    let bad = || Bad::Refused(400);
    let text = std::str::from_utf8(head).map_err(|_not_text| bad())?;
    let mut lines = text.split("\r\n");
    let mut line = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (line.next(), line.next(), line.next(), line.next())
    else {
        return Err(bad());
    };
    let method = match method {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => return Err(Bad::Refused(405)),
    };
    if !target.starts_with('/') {
        return Err(bad());
    }
    let latest = match version {
        "HTTP/1.1" => true,
        "HTTP/1.0" => false,
        _ => return Err(Bad::Refused(505)),
    };
    let mut headers = Vec::new();
    for l in lines {
        let (name, value) = l.split_once(':').ok_or_else(bad)?;
        // A space before the colon, or a folded line: two readers could disagree on it.
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(bad());
        }
        if headers.len() >= MAX_HEADERS {
            return Err(Bad::Refused(431));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let request = Request {
        method,
        path: target.split(['?', '#']).next().unwrap_or("/").to_owned(),
        headers,
        body: Vec::new(),
        keep: false,
    };
    if request.header("transfer-encoding").is_some() {
        return Err(Bad::Refused(411));
    }
    let mut lengths = request
        .headers
        .iter()
        .filter(|(n, _)| n == "content-length");
    let length = match (lengths.next(), lengths.next()) {
        (None, _) => 0,
        (Some((_, v)), None) if v.bytes().all(|b| b.is_ascii_digit()) => {
            v.parse::<usize>().map_err(|_too_long| bad())?
        }
        _ => return Err(bad()),
    };
    let close = request
        .header("connection")
        .is_some_and(|c| c.to_ascii_lowercase().contains("close"));
    Ok((
        Request {
            keep: latest && !close,
            ..request
        },
        length,
    ))
}

/// What only this page may do in the browser: its own scripts, styles and connections.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
    img-src 'self' data: blob:; media-src 'self' data: blob:; connect-src 'self'; manifest-src 'self'; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// An answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Response {
    pub status: u16,
    kind: &'static str,
    extra: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl Response {
    pub fn new(status: u16, kind: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            kind,
            extra: Vec::new(),
            body: body.into(),
        }
    }

    pub fn json(status: u16, body: &serde_json::Value) -> Self {
        Self::new(status, "application/json", body.to_string())
    }

    /// Only a status, with its number as the text.
    pub fn status(status: u16) -> Self {
        Self::new(status, "text/plain; charset=utf-8", status.to_string())
    }

    #[must_use]
    pub fn with(mut self, name: &'static str, value: String) -> Self {
        // A line end in a value would start a header of its own.
        debug_assert!(!value.contains(['\r', '\n']), "a header value of one line");
        self.extra.push((name, value));
        self
    }

    pub fn write(&self, to: &mut impl Write, keep: bool) -> io::Result<()> {
        let length = self.body.len() as u64;
        let mut bytes = whole_head(self.status, self.kind, &self.extra, length, keep).into_bytes();
        bytes.extend_from_slice(&self.body);
        to.write_all(&bytes)?;
        to.flush()
    }
}

/// The head of an answer whose body, `length` bytes, is written after it in pieces.
pub(crate) fn write_head(
    to: &mut impl Write,
    status: u16,
    kind: &str,
    extra: &[(&'static str, String)],
    length: u64,
    keep: bool,
) -> io::Result<()> {
    to.write_all(whole_head(status, kind, extra, length, keep).as_bytes())
}

fn whole_head(
    status: u16,
    kind: &str,
    extra: &[(&'static str, String)],
    length: u64,
    keep: bool,
) -> String {
    let mut out = head(status, kind);
    for (n, v) in extra {
        out.push_str(&format!("{n}: {v}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {length}\r\nConnection: {}\r\n\r\n",
        if keep { "keep-alive" } else { "close" }
    ));
    out
}

/// The head of an answer that goes on until its connection ends.
pub(crate) fn write_open_head(to: &mut impl Write, kind: &str) -> io::Result<()> {
    to.write_all(format!("{}Connection: close\r\n\r\n", head(200, kind)).as_bytes())
}

/// The start of a stream of events: one long answer, closed by its end.
pub(crate) fn write_events_head(to: &mut impl Write) -> io::Result<()> {
    let mut out = head(200, "text/event-stream");
    out.push_str("Connection: close\r\n\r\n");
    to.write_all(out.as_bytes())?;
    to.flush()
}

fn head(status: u16, kind: &str) -> String {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        206 => "Partial Content",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Error",
    };
    // Nothing is kept in a browser's own cache: the next Seraphim may serve another page here
    // (web/worker.js keeps the page for when none answers).
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nCache-Control: no-store\r\n\
         Content-Security-Policy: {POLICY}\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Gives its bytes a few at a time, as a network may.
    struct Drip<'a>(&'a [u8], usize);

    impl Read for Drip<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.1.min(self.0.len()).min(buf.len());
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    fn read(text: &str) -> Result<Request, Bad> {
        Request::read(
            &mut Drip(text.as_bytes(), 3),
            &mut Vec::new(),
            Instant::now() + Duration::from_secs(5),
            |_| MAX_BODY,
        )
    }

    fn refused(text: &str) -> u16 {
        match read(text) {
            Err(Bad::Refused(s)) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn reads_requests_one_after_another() {
        let two = "POST /do?x=1 HTTP/1.1\r\nHost: a\r\nCookie: x=1; seraphim=abc\r\n\
                   Content-Length: 2\r\n\r\n{}GET / HTTP/1.1\r\nConnection: close\r\n\r\n";
        let mut from = Drip(two.as_bytes(), 1000);
        let mut rest = Vec::new();
        let until = Instant::now() + Duration::from_secs(5);
        let a = Request::read(&mut from, &mut rest, until, |_| MAX_BODY).unwrap();
        assert_eq!((a.method, a.path.as_str()), (Method::Post, "/do"));
        assert_eq!(a.body, b"{}");
        assert_eq!(a.cookie("seraphim"), Some("abc"));
        assert_eq!(a.cookie("sera"), None);
        assert!(a.keep);
        let b = Request::read(&mut from, &mut rest, until, |_| MAX_BODY).unwrap();
        assert_eq!((b.method, b.keep), (Method::Get, false));
        assert!(matches!(
            Request::read(&mut from, &mut rest, until, |_| MAX_BODY),
            Err(Bad::Closed)
        ));
    }

    #[test]
    fn refuses_what_it_doesnt_take() {
        assert_eq!(refused("PUT / HTTP/1.1\r\n\r\n"), 405);
        assert_eq!(refused("GET http://x/ HTTP/1.1\r\n\r\n"), 400);
        assert_eq!(refused("GET / HTTP/2.0\r\n\r\n"), 505);
        assert_eq!(refused("GET /\r\n\r\n"), 400);
        assert_eq!(refused("GET / HTTP/1.1\r\nHost : a\r\n\r\n"), 400);
        assert_eq!(refused("GET / HTTP/1.1\r\n folded: a\r\n\r\n"), 400);
        for (length, status) in [("99999", 413), ("-1", 400), ("+1", 400), ("1, 1", 400)] {
            let text = format!("POST / HTTP/1.1\r\nContent-Length: {length}\r\n\r\n");
            assert_eq!(refused(&text), status, "{length}");
        }
        assert_eq!(
            refused("POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n"),
            400
        );
        assert_eq!(
            refused("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"),
            411
        );
        assert_eq!(
            refused(&format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MAX_HEAD))),
            431
        );
    }

    #[test]
    fn a_long_body_is_read_only_where_its_let() {
        let text = format!(
            "POST /long HTTP/1.1\r\nContent-Length: {0}\r\n\r\n{1}",
            MAX_BODY + 1,
            "a".repeat(MAX_BODY + 1)
        );
        let read = |most: usize| {
            let until = Instant::now() + Duration::from_secs(5);
            Request::read(
                &mut Drip(text.as_bytes(), 1000),
                &mut Vec::new(),
                until,
                |r| {
                    assert_eq!(r.path, "/long");
                    most
                },
            )
        };
        assert_eq!(read(MAX_BODY + 1).unwrap().body.len(), MAX_BODY + 1);
        assert!(matches!(read(MAX_BODY), Err(Bad::Refused(413))));
    }

    #[test]
    fn a_slow_request_is_given_up() {
        let r = Request::read(
            &mut Drip(b"GET / HTTP/1.1\r\n\r\n", 1),
            &mut Vec::new(),
            Instant::now(),
            |_| MAX_BODY,
        );
        assert!(matches!(r, Err(Bad::Closed)));
    }

    #[test]
    fn only_the_page_itself_may_post() {
        let from = |headers: &str| {
            read(&format!(
                "POST /do HTTP/1.1\r\nHost: 10.0.0.2:7420\r\n{headers}\r\n"
            ))
            .unwrap()
            .is_from_page()
        };
        assert!(from(
            "Content-Type: application/json\r\nOrigin: https://10.0.0.2:7420\r\n"
        ));
        assert!(from("Content-Type: application/json; charset=utf-8\r\n"));
        assert!(!from("Content-Type: text/plain\r\n"));
        assert!(!from(
            "Content-Type: application/json\r\nOrigin: https://evil.example\r\n"
        ));
        assert!(!from("Content-Type: application/json\r\nOrigin: null\r\n"));
    }
}
