//! A video file sent to a device that plays it itself: the part its browser asks for, in
//! pieces, for as long as the device's screen shows it.

use std::fs::Metadata;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use seraphim_core::remote::devices::DeviceId;
use seraphim_core::remote::videos::{Part, mime, part};

use crate::http::{Request, Response, write_head};
use crate::serve::{device, shown};
use crate::{Connection, Shared};

/// Where the videos are: their ids follow.
pub(crate) const VIDEO: &str = "/video/";
/// How much is read and sent at once, and how often the device is checked again.
const PIECE: usize = 256 * 1024;
/// How long one write may wait. A browser with enough in hand reads no more for a while
/// (a paused video, for as long as it's paused); past this the connection goes, and the
/// browser asks for the rest when it needs it.
const PATIENCE: Duration = Duration::from_secs(60);

/// The file of video `id`, for a device whose screens show it.
fn file(shared: &Shared, device: DeviceId, id: &str) -> Option<PathBuf> {
    let i = shared.lock();
    shown(&i, device)
        .filter(|show| show.plays(id))
        .and_then(|_| i.videos.get(id).cloned())
}

/// Tells one state of a file from another by its length and when it was changed: a browser
/// that has a part doesn't go on with a file put in its place.
fn tag(m: &Metadata) -> Option<String> {
    let changed = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("\"{:x}-{:x}\"", m.len(), changed.as_nanos()))
}

/// Answers a request for a video; whether the connection can take another.
///
/// # Errors
///
/// When the device goes, or the file ends early.
pub(crate) fn send(
    shared: &Shared,
    to: &mut Box<dyn Connection>,
    socket: &TcpStream,
    r: &Request,
) -> io::Result<bool> {
    let refuse = |to: &mut Box<dyn Connection>, status| {
        Response::status(status).write(to, r.keep).map(|()| r.keep)
    };
    let id = &r.path[VIDEO.len()..];
    let Some(who) = device(shared, r) else {
        return refuse(to, 401);
    };
    let Some(path) = file(shared, who, id) else {
        return refuse(to, 404);
    };
    let opened = std::fs::File::open(&path).and_then(|f| Ok((f.metadata()?, f)));
    let (mut file_, length, tag) = match opened {
        Ok((m, f)) if m.is_file() => (f, m.len(), tag(&m)),
        Ok(_) => return refuse(to, 404),
        Err(e) => {
            // The kind only: the message could name the file.
            if shared.says("video unread") {
                tracing::warn!(error = ?e.kind(), "remote: a video can't be read");
            }
            return refuse(to, 404);
        }
    };
    // The rest of another file isn't the rest of this one: it's sent whole.
    let same = r
        .header("if-range")
        .is_none_or(|t| Some(t) == tag.as_deref());
    let mut extra = vec![("Accept-Ranges", "bytes".to_owned())];
    extra.extend(tag.map(|t| ("ETag", t)));
    let (status, bytes) = match part(r.header("range").filter(|_| same), length) {
        Part::Whole => (200, 0..length),
        Part::Bytes(b) => {
            let of = format!("bytes {}-{}/{length}", b.start, b.end - 1);
            extra.push(("Content-Range", of));
            (206, b)
        }
        Part::Outside => {
            Response::status(416)
                .with("Content-Range", format!("bytes */{length}"))
                .write(to, r.keep)?;
            return Ok(r.keep);
        }
    };
    file_.seek(SeekFrom::Start(bytes.start))?;
    let mut left = bytes.end - bytes.start;
    let kind = mime(&path.to_string_lossy());
    write_head(to, status, kind, &extra, left, r.keep)?;
    socket.set_write_timeout(Some(PATIENCE))?;
    let mut piece = vec![0u8; PIECE];
    while left > 0 {
        // Taken off its screen, or disconnected: no more of it.
        if shared.stopping() || file(shared, who, id).is_none() {
            return Ok(false);
        }
        let n = usize::try_from(left).map_or(PIECE, |l| l.min(PIECE));
        file_.read_exact(&mut piece[..n])?;
        to.write_all(&piece[..n])?;
        left -= n as u64;
    }
    to.flush()?;
    socket.set_write_timeout(Some(crate::serve::SOCKET_WAIT))?;
    Ok(r.keep)
}
