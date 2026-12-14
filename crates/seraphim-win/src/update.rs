//! The update check's and the updater's network requests.
//!
//! The check: `GET https://api.github.com/repos/{repo}/releases`, on its own thread,
//! turned off in Settings → About. The updater, only when the user asks for an update:
//! the release zip from its github.com URL (GitHub sends it on to its download host),
//! then GitHub's attestations for it. All through WinHTTP (Windows' own HTTP stack,
//! system proxy settings, TLS by Windows). No cookies, no identifiers: only the user
//! agent "Seraphim/<version>" that GitHub's API requires.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use seraphim_core::update::{Fetch, Refusal, Release, parse_releases, releases_path};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR};

/// GitHub's API.
const API: &str = "api.github.com";
/// Headers GitHub's API asks for.
const API_HEADERS: &str =
    "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
/// The most an API answer may be.
const API_MAX: usize = 4 << 20;
/// The most a release zip may be.
const ZIP_MAX: usize = 256 << 20;

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    /// The newest published release (maybe the one running).
    Latest(Release),
    /// No release yet (404), or none that counts.
    None,
    Failed(String),
}

/// A running update check. Dropping it stops the thread at once, before any further
/// request (turning the check off must not let one more go out).
pub struct UpdateCheck {
    rx: Receiver<Checked>,
    /// Never sent on: dropping it wakes the thread's wait with "disconnected".
    _stop: Sender<()>,
}

impl UpdateCheck {
    /// The answers that arrived since the last call.
    pub fn try_iter(&self) -> std::sync::mpsc::TryIter<'_, Checked> {
        self.rx.try_iter()
    }
}

/// Checks after `delay`, then every `every`, until the [`UpdateCheck`] is dropped. `wake`
/// runs after each answer. `prerelease`: test versions count too.
pub fn start(
    repo: &str,
    prerelease: bool,
    delay: Duration,
    every: Duration,
    wake: impl Fn() + Send + 'static,
) -> std::io::Result<UpdateCheck> {
    let (tx, rx) = channel();
    let (stop_tx, stop_rx) = channel::<()>();
    let path = releases_path(repo);
    // Waits `d`; false once the check was dropped (then no request is made).
    let wait = move |d: Duration| matches!(stop_rx.recv_timeout(d), Err(RecvTimeoutError::Timeout));
    std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || {
            if !wait(delay) {
                return;
            }
            loop {
                let result = match get(API, &path, API_HEADERS, API_MAX, &|_, _| ()) {
                    Ok((200, body)) => parse_releases(&String::from_utf8_lossy(&body), prerelease)
                        .map_or(Checked::None, Checked::Latest),
                    Ok((404, _)) => Checked::None,
                    Ok((status, _)) => Checked::Failed(format!("HTTP {status}")),
                    Err(e) => Checked::Failed(e),
                };
                if tx.send(result).is_err() {
                    return;
                }
                wake();
                if !wait(every) {
                    return;
                }
            }
        })?;
    Ok(UpdateCheck { rx, _stop: stop_tx })
}

/// What a running download reports.
#[derive(Debug)]
pub enum Downloading {
    /// Bytes so far, and of how many (0 while unknown).
    Progress(u64, u64),
    /// Staged (the tag), or refused and why.
    Done(Result<String, Refusal>),
}

/// A download of an update, checked and staged on its own thread (see
/// `seraphim_core::update::download`). Dropping it doesn't stop it; nothing is swapped in
/// until the user says so.
pub struct Download {
    rx: Receiver<Downloading>,
}

impl Download {
    /// What it reported since the last call.
    pub fn try_iter(&self) -> std::sync::mpsc::TryIter<'_, Downloading> {
        self.rx.try_iter()
    }
}

/// Downloads `release`'s zip, checks it and stages it in Seraphim's folder `app`. `wake`
/// runs after each report.
pub fn download(
    app: std::path::PathBuf,
    release: Release,
    wake: impl Fn() + Send + 'static,
) -> std::io::Result<Download> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("update-download".into())
        .spawn(move || {
            let progress = |done: u64, total: u64| {
                let _ = tx.send(Downloading::Progress(done, total));
                wake();
            };
            let result = seraphim_core::update::download(&app, &release, |f| fetch(f, &progress));
            let _ = tx.send(Downloading::Done(result));
            wake();
        })?;
    Ok(Download { rx })
}

/// One of the updater's requests: the body, or why not.
fn fetch(f: Fetch, progress: &dyn Fn(u64, u64)) -> Result<Vec<u8>, String> {
    let (host, path, headers, max) = match &f {
        Fetch::Zip(url) => {
            let (host, path) =
                seraphim_core::update::split_https(url).ok_or("not an https address")?;
            // Only from GitHub; it sends the file on from its download host.
            if host != "github.com" {
                return Err(format!("not a GitHub download ({host})"));
            }
            (host, path, "Accept: application/octet-stream\r\n", ZIP_MAX)
        }
        Fetch::Attestations(path) => (API, path.as_str(), API_HEADERS, API_MAX),
    };
    match get(host, path, headers, max, progress)? {
        (200, body) => Ok(body),
        (404, _) if matches!(f, Fetch::Attestations(_)) => Ok(br#"{"attestations":[]}"#.to_vec()),
        (status, _) => Err(format!("HTTP {status}")),
    }
}

/// One HTTPS GET: (status, body). Redirects are followed (WinHTTP's default, never from
/// HTTPS to HTTP); a body over `max` bytes is refused. `progress` gets the bytes so far
/// and the total (0 while unknown).
fn get(
    host: &str,
    path: &str,
    headers: &str,
    max: usize,
    progress: &dyn Fn(u64, u64),
) -> Result<(u32, Vec<u8>), String> {
    let agent = HSTRING::from(format!("Seraphim/{}", seraphim_core::VERSION));
    let host = HSTRING::from(host);
    let path = HSTRING::from(path);
    // SAFETY: WinHTTP handles are closed in reverse order before returning; buffers are
    // sized as passed.
    unsafe {
        let session = WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        let _ = WinHttpSetTimeouts(session, 10_000, 10_000, 15_000, 30_000);
        let connect = WinHttpConnect(session, &host, INTERNET_DEFAULT_HTTPS_PORT, 0);
        let request = if connect.is_null() {
            std::ptr::null_mut()
        } else {
            WinHttpOpenRequest(
                connect,
                &HSTRING::from("GET"),
                &path,
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        };
        let result = if request.is_null() {
            Err("couldn't open the request".to_owned())
        } else {
            exchange(request, headers, max, progress)
        };
        if !request.is_null() {
            let _ = WinHttpCloseHandle(request);
        }
        if !connect.is_null() {
            let _ = WinHttpCloseHandle(connect);
        }
        let _ = WinHttpCloseHandle(session);
        result
    }
}

/// A number from the answer's headers.
///
/// # Safety
/// `request` is an open WinHTTP request handle with its answer received.
unsafe fn header_number(request: *mut core::ffi::c_void, which: u32) -> Option<u32> {
    let mut value = 0u32;
    let mut len = size_of::<u32>() as u32;
    // SAFETY: guaranteed by the caller; the buffer is a u32, as passed.
    unsafe {
        WinHttpQueryHeaders(
            request,
            which | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut value).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    Some(value)
}

/// Sends the request and reads the answer.
///
/// # Safety
/// `request` is an open WinHTTP request handle.
unsafe fn exchange(
    request: *mut core::ffi::c_void,
    headers: &str,
    max: usize,
    progress: &dyn Fn(u64, u64),
) -> Result<(u32, Vec<u8>), String> {
    let headers: Vec<u16> = headers.encode_utf16().collect();
    // SAFETY: guaranteed by the caller; buffers are sized as passed.
    unsafe {
        WinHttpSendRequest(request, Some(&headers), None, 0, 0, 0).map_err(|e| e.to_string())?;
        WinHttpReceiveResponse(request, std::ptr::null_mut()).map_err(|e| e.to_string())?;
        let status =
            header_number(request, WINHTTP_QUERY_STATUS_CODE).ok_or("no status in the answer")?;
        let total = header_number(request, WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0);
        if total as usize > max {
            return Err("answer too large".into());
        }
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request, &mut available).map_err(|e| e.to_string())?;
            if available == 0 {
                break;
            }
            if body.len() + available as usize > max {
                return Err("answer too large".into());
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(
                request,
                body[start..].as_mut_ptr().cast(),
                available,
                &mut read,
            )
            .map_err(|e| e.to_string())?;
            body.truncate(start + read as usize);
            progress(body.len() as u64, u64::from(total));
        }
        Ok((status, body))
    }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for UpdateCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateCheck").finish_non_exhaustive()
    }
}

/// Opaque: it holds a channel from its thread.
impl std::fmt::Debug for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Download").finish_non_exhaustive()
    }
}
