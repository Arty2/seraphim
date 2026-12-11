//! The update check's one network request.
//!
//! `GET https://api.github.com/repos/{repo}/releases` through WinHTTP (Windows' own
//! HTTP stack, system proxy settings, TLS by Windows). No cookies, no identifiers: only the
//! user agent "Seraphim/<version>" that GitHub's API requires. Runs on its own thread; the
//! app turns it off in Settings → About.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use seraphim_core::update::{Release, parse_releases, releases_path};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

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
                let result = match get(&path) {
                    Ok((200, body)) => {
                        parse_releases(&body, prerelease).map_or(Checked::None, Checked::Latest)
                    }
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

/// One HTTPS GET to api.github.com: (status, body). Bodies over 1 MB are refused.
fn get(path: &str) -> Result<(u32, String), String> {
    let agent = HSTRING::from(format!("Seraphim/{}", seraphim_core::VERSION));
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
        let _ = WinHttpSetTimeouts(session, 10_000, 10_000, 10_000, 15_000);
        let connect = WinHttpConnect(
            session,
            w!("api.github.com"),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        );
        let request = if connect.is_null() {
            std::ptr::null_mut()
        } else {
            WinHttpOpenRequest(
                connect,
                w!("GET"),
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
            exchange(request)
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

/// Sends the request and reads the answer.
///
/// # Safety
/// `request` is an open WinHTTP request handle.
unsafe fn exchange(request: *mut core::ffi::c_void) -> Result<(u32, String), String> {
    let headers: Vec<u16> =
        "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
            .encode_utf16()
            .collect();
    // SAFETY: guaranteed by the caller; buffers are sized as passed.
    unsafe {
        WinHttpSendRequest(request, Some(&headers), None, 0, 0, 0).map_err(|e| e.to_string())?;
        WinHttpReceiveResponse(request, std::ptr::null_mut()).map_err(|e| e.to_string())?;
        let mut status = 0u32;
        let mut len = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|e| e.to_string())?;
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request, &mut available).map_err(|e| e.to_string())?;
            if available == 0 {
                break;
            }
            if body.len() + available as usize > 1 << 20 {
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
        }
        Ok((status, String::from_utf8_lossy(&body).into_owned()))
    }
}

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for UpdateCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateCheck").finish_non_exhaustive()
    }
}
