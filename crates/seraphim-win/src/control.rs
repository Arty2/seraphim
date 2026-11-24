//! The running app's control pipe: `\\.\pipe\Seraphim.<session>`, one JSON request line
//! in, one JSON reply line out (`seraphim_core::control`).
//!
//! Local only: remote clients are refused (`PIPE_REJECT_REMOTE_CLIENTS`), and the pipe's
//! default security lets only this user (and administrators) write to it. No network.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, GetLastError,
    HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, FlushFileBuffers, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::HSTRING;

/// The largest request or reply, bytes: far more than any command needs.
const MAX_MESSAGE: u32 = 64 * 1024;
/// How long a connected client has to send its request: the CLI writes at once.
const REQUEST_WAIT: std::time::Duration = std::time::Duration::from_millis(500);
/// How long the CLI waits for the app to take the pipe, ms.
const CONNECT_WAIT_MS: u32 = 2000;

/// This Windows session's pipe name (another user's Seraphim has its own); `demo` mode
/// has its own too, so a test run never reaches the real Seraphim, nor the other way.
fn pipe_name(demo: bool) -> HSTRING {
    let mut session = 0u32;
    // SAFETY: plain query; the out-pointer is valid for the call.
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    let suffix = if demo { ".demo" } else { "" };
    HSTRING::from(format!(r"\\.\pipe\Seraphim.{session}{suffix}"))
}

/// Serves requests on a thread of its own for the app's whole life: each line goes to
/// `handle`, whose answer goes back.
///
/// # Errors
///
/// When the thread can't be started.
pub fn serve(demo: bool, handle: impl Fn(&str) -> String + Send + 'static) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("control-pipe".into())
        .spawn(move || {
            let name = pipe_name(demo);
            // One instance for the app's life: disconnected after each request and
            // listened on again, so the pipe never goes away between two requests.
            // SAFETY: plain call; the handle lives until the process ends.
            let pipe = unsafe {
                CreateNamedPipeW(
                    &name,
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_MESSAGE
                        | PIPE_READMODE_MESSAGE
                        | PIPE_WAIT
                        | PIPE_REJECT_REMOTE_CLIENTS,
                    1,
                    MAX_MESSAGE,
                    MAX_MESSAGE,
                    0,
                    None,
                )
            };
            if pipe.is_invalid() {
                tracing::warn!("control pipe: not created; seraphim-cli can't reach the app");
                return;
            }
            loop {
                answer(pipe, &handle);
                // SAFETY: our pipe; ready for the next client.
                let _ = unsafe { DisconnectNamedPipe(pipe) };
            }
        })?;
    Ok(())
}

/// Waits for a client, reads its request, writes the answer.
fn answer(pipe: HANDLE, handle: &dyn Fn(&str) -> String) {
    // SAFETY: plain calls on our pipe; the buffers outlive them.
    unsafe {
        if let Err(e) = ConnectNamedPipe(pipe, None)
            && GetLastError() != ERROR_PIPE_CONNECTED
        {
            tracing::warn!(error = %e, "control pipe: connect");
            return;
        }
        // A client that connects and says nothing mustn't hold the only instance: wait
        // for its request a short while, then let the next one in.
        let until = std::time::Instant::now() + REQUEST_WAIT;
        loop {
            let mut ready = 0u32;
            if PeekNamedPipe(pipe, None, 0, None, Some(&mut ready), None).is_err() {
                return;
            }
            if ready > 0 {
                break;
            }
            if std::time::Instant::now() >= until {
                tracing::warn!("control pipe: a client sent nothing; let go");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut buf = vec![0u8; MAX_MESSAGE as usize];
        let mut read = 0u32;
        if ReadFile(pipe, Some(&mut buf), Some(&mut read), None).is_err() {
            return;
        }
        let line = String::from_utf8_lossy(&buf[..read as usize]);
        let reply = handle(line.trim());
        let _ = WriteFile(pipe, Some(reply.as_bytes()), None, None);
        let _ = FlushFileBuffers(pipe);
    }
}

/// Sends one request line to the running app and returns its reply line; `None` when
/// Seraphim isn't running (or doesn't answer). `demo`: the one started with `--demo`.
pub fn send(demo: bool, line: &str) -> Option<String> {
    let name = pipe_name(demo);
    let until =
        std::time::Instant::now() + std::time::Duration::from_millis(u64::from(CONNECT_WAIT_MS));
    // SAFETY: plain calls; the handle is closed before returning; buffers outlive calls.
    unsafe {
        // The pipe may be between two requests (busy): wait for it, a few times.
        let pipe = loop {
            let opened = CreateFileW(
                &name,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            );
            match opened {
                Ok(h) => break h,
                Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => {
                    if std::time::Instant::now() >= until {
                        return None;
                    }
                    let _ = WaitNamedPipeW(&name, 200);
                }
                // No pipe: Seraphim isn't running.
                Err(_) => return None,
            }
        };
        let ok = WriteFile(pipe, Some(line.as_bytes()), None, None).is_ok();
        let mut buf = vec![0u8; MAX_MESSAGE as usize];
        let mut read = 0u32;
        let got = ok && ReadFile(pipe, Some(&mut buf), Some(&mut read), None).is_ok();
        let _ = CloseHandle(pipe);
        got.then(|| String::from_utf8_lossy(&buf[..read as usize]).into_owned())
    }
}
