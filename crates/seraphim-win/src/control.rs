//! The running app's control pipe: `\\.\pipe\Seraphim.<session>`, one JSON request line
//! in, one JSON reply line out (`seraphim_core::control`).
//!
//! Local only: remote clients are refused (`PIPE_REJECT_REMOTE_CLIENTS`), and the pipe's
//! default security lets only this user (and administrators) write to it. No network.
//! The app takes the name only as its first instance (`FILE_FLAG_FIRST_PIPE_INSTANCE`), so
//! it never shares it with a pipe someone else made first; and the CLI talks only to a
//! pipe served by a process of its own user, so another user's process holding the name
//! never gets its requests nor answers for Seraphim.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ,
    GENERIC_WRITE, GetLastError, HANDLE,
};
use windows::Win32::Security::{EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_SHARE_NONE, FlushFileBuffers, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::IO::CancelSynchronousIo;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
    PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_WAIT, PeekNamedPipe,
    WaitNamedPipeW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    OpenThread, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_TERMINATE,
};
use windows::core::HSTRING;

/// The largest request or reply, bytes: far more than any command needs.
const MAX_MESSAGE: u32 = 64 * 1024;
/// The largest reply the CLI reads, bytes: a cap, so a confused pipe can't fill memory.
const MAX_REPLY: usize = 16 * 1024 * 1024;
/// How long a connected client has to send its request: the CLI writes at once.
const REQUEST_WAIT: std::time::Duration = std::time::Duration::from_millis(500);
/// How long a client has to read its reply: the CLI reads at once. Under
/// [`CONNECT_WAIT_MS`], so the next client is still waiting when this one is let go.
const REPLY_WAIT: std::time::Duration = std::time::Duration::from_millis(1000);
/// How long between tries at ending a wait that's over [`REPLY_WAIT`].
const CANCEL_EVERY: std::time::Duration = std::time::Duration::from_millis(50);
/// How long the CLI waits for the app to take the pipe, ms.
const CONNECT_WAIT_MS: u32 = 2000;
/// The pause after the pipe failed to take a client, before listening again: keeps a
/// pipe that keeps failing from spinning a core and flooding the log.
const RETRY_AFTER_FAILURE: std::time::Duration = std::time::Duration::from_millis(500);
/// How long the pipe is tried for before the log says seraphim-cli can't reach the app:
/// after an update the copy being replaced holds it until it quits, well within this.
const CREATE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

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
    serve_at(pipe_name(demo), handle)
}

/// [`serve`] on the pipe `name`.
fn serve_at(
    name: HSTRING,
    handle: impl Fn(&str) -> String + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("control-pipe".into())
        .spawn(move || {
            // One instance for the app's life: disconnected after each request and
            // listened on again, so the pipe never goes away between two requests. Another
            // copy may still hold the name (the one an update replaces, while it quits):
            // tried again until it's free.
            let started = std::time::Instant::now();
            let mut warned = false;
            let pipe = loop {
                if let Some(pipe) = create(&name) {
                    if warned {
                        tracing::info!("control pipe: created; seraphim-cli reaches the app");
                    }
                    break pipe;
                }
                if !warned && started.elapsed() >= CREATE_PATIENCE {
                    tracing::warn!("control pipe: not created; seraphim-cli can't reach the app");
                    warned = true;
                }
                std::thread::sleep(RETRY_AFTER_FAILURE);
            };
            loop {
                let connected = answer(pipe, &handle);
                // SAFETY: our pipe; ready for the next client.
                let _ = unsafe { DisconnectNamedPipe(pipe) };
                if !connected {
                    std::thread::sleep(RETRY_AFTER_FAILURE);
                }
            }
        })?;
    Ok(())
}

/// Creates the pipe's one instance; `None` while another process holds the name.
fn create(name: &HSTRING) -> Option<HANDLE> {
    // SAFETY: plain call; the handle lives until the process ends.
    let pipe = unsafe {
        CreateNamedPipeW(
            name,
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            MAX_MESSAGE,
            MAX_MESSAGE,
            0,
            None,
        )
    };
    (!pipe.is_invalid()).then_some(pipe)
}

/// Waits for a client, reads its request, writes the answer. False when no client could
/// be taken (the pipe failed).
fn answer(pipe: HANDLE, handle: &dyn Fn(&str) -> String) -> bool {
    // SAFETY: plain calls on our pipe; the buffers outlive them.
    unsafe {
        if let Err(e) = ConnectNamedPipe(pipe, None)
            && GetLastError() != ERROR_PIPE_CONNECTED
        {
            tracing::warn!(error = %e, "control pipe: connect");
            return false;
        }
        // A client that connects and says nothing mustn't hold the only instance: wait
        // for its request a short while, then let the next one in.
        let until = std::time::Instant::now() + REQUEST_WAIT;
        loop {
            let mut ready = 0u32;
            if PeekNamedPipe(pipe, None, 0, None, Some(&mut ready), None).is_err() {
                return true;
            }
            if ready > 0 {
                break;
            }
            if std::time::Instant::now() >= until {
                tracing::warn!("control pipe: a client sent nothing; let go");
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let mut buf = vec![0u8; MAX_MESSAGE as usize];
        let mut read = 0u32;
        if ReadFile(pipe, Some(&mut buf), Some(&mut read), None).is_err() {
            return true;
        }
        let line = String::from_utf8_lossy(&buf[..read as usize]);
        let reply = handle(line.trim());
        // Both wait for the client to read: the write once the pipe's buffer is full, the
        // flush always.
        let in_time = within(REPLY_WAIT, || {
            if WriteFile(pipe, Some(reply.as_bytes()), None, None).is_ok() {
                // Fails when the client has closed its end, which is as good.
                let _ = FlushFileBuffers(pipe);
            }
        });
        if !in_time {
            tracing::warn!("control pipe: a client didn't read its reply; let go");
        }
    }
    true
}

/// Runs `io`, waits on this thread's files and pipes, and has Windows cancel it once it has
/// taken `limit`: the call it's in then fails. False when it was cut short or not run.
fn within(limit: std::time::Duration, io: impl FnOnce()) -> bool {
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    // SAFETY: a handle to this thread, closed below once nobody uses it any more.
    let Ok(me) = (unsafe { OpenThread(THREAD_TERMINATE, false, GetCurrentThreadId()) }) else {
        return false;
    };
    let thread = me.0 as isize;
    let cut = std::sync::atomic::AtomicBool::new(false);
    let ran = std::thread::scope(|s| {
        let (ended, rx) = channel::<()>();
        let cut = &cut;
        let limiter = std::thread::Builder::new()
            .name("control-pipe-limit".into())
            .spawn_scoped(s, move || {
                let mut wait = limit;
                // Again and again: a cancel between two calls finds nothing to end.
                while rx.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
                    cut.store(true, Ordering::Relaxed);
                    // SAFETY: the handle outlives this thread (the scope waits for it), and
                    // until then its thread does nothing but `io`.
                    let _ = unsafe { CancelSynchronousIo(HANDLE(thread as *mut std::ffi::c_void)) };
                    wait = CANCEL_EVERY;
                }
            });
        if let Err(e) = limiter {
            // Without the limit this client could hold the only pipe for ever.
            tracing::warn!(error = %e, "control pipe: no thread to limit a reply");
            return false;
        }
        io();
        drop(ended);
        true
    });
    // SAFETY: our handle, used by nobody now.
    let _ = unsafe { CloseHandle(me) };
    ran && !cut.load(Ordering::Relaxed)
}

/// Whether a Seraphim (`demo`: the one started with `--demo`) serves the pipe now. The
/// pipe stays up between requests, so only a missing one means it isn't running.
pub fn serving(demo: bool) -> bool {
    let name = pipe_name(demo);
    // SAFETY: plain calls on a name that outlives them.
    unsafe { WaitNamedPipeW(&name, 1).as_bool() || GetLastError() != ERROR_FILE_NOT_FOUND }
}

/// Whether the pipe `file` is open on is served by a process of this user.
pub(crate) fn pipe_served_by_this_user(file: &std::fs::File) -> bool {
    use std::os::windows::io::AsRawHandle as _;
    served_by_this_user(HANDLE(file.as_raw_handle()))
}

/// Whether the process serving `pipe` runs as this process's user (another user may
/// have made a pipe of the same name first).
fn served_by_this_user(pipe: HANDLE) -> bool {
    let mut pid = 0u32;
    // SAFETY: plain query on a handle we hold; the out-pointer is valid for the call.
    if unsafe { GetNamedPipeServerProcessId(pipe, &mut pid) }.is_err() {
        return false;
    }
    // SAFETY: the handle is closed before returning.
    let Ok(server) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        // Another user's process can't be opened by this one.
        return false;
    };
    let theirs = process_user(server);
    // SAFETY: our handle.
    let _ = unsafe { CloseHandle(server) };
    // SAFETY: the current process's pseudo handle needs no closing.
    let ours = process_user(unsafe { GetCurrentProcess() });
    match (theirs, ours) {
        // SAFETY: both point into buffers alive here, each holding a TOKEN_USER.
        (Some(a), Some(b)) => unsafe {
            let a = &*a.as_ptr().cast::<TOKEN_USER>();
            let b = &*b.as_ptr().cast::<TOKEN_USER>();
            EqualSid(a.User.Sid, b.User.Sid).is_ok()
        },
        _ => false,
    }
}

/// A process's token user (a `TOKEN_USER` and the SID it points into), in a buffer
/// aligned for it.
fn process_user(process: HANDLE) -> Option<Vec<u64>> {
    // SAFETY: the token is closed before returning; the buffer outlives the calls.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok.then_some(buf)
    }
}

/// Sends one request line to the running app and returns its reply line; `None` when
/// Seraphim isn't running (or doesn't answer). `demo`: the one started with `--demo`.
pub fn send(demo: bool, line: &str) -> Option<String> {
    send_to(&pipe_name(demo), line)
}

/// [`send`] to the pipe `name`.
fn send_to(name: &HSTRING, line: &str) -> Option<String> {
    let until =
        std::time::Instant::now() + std::time::Duration::from_millis(u64::from(CONNECT_WAIT_MS));
    // SAFETY: plain calls; the handle is closed before returning; buffers outlive calls.
    unsafe {
        // The pipe may be between two requests (busy): wait for it, a few times.
        let pipe = loop {
            let opened = CreateFileW(
                name,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                // Whoever serves the pipe may see who asks, not act as them.
                SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            );
            match opened {
                Ok(h) => break h,
                Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => {
                    if std::time::Instant::now() >= until {
                        return None;
                    }
                    let _ = WaitNamedPipeW(name, 200);
                }
                // No pipe: Seraphim isn't running.
                Err(_) => return None,
            }
        };
        // Held by a process of another user: not Seraphim's to talk to.
        if !served_by_this_user(pipe) {
            let _ = CloseHandle(pipe);
            return None;
        }
        let ok = WriteFile(pipe, Some(line.as_bytes()), None, None).is_ok();
        // The reply may come in more than one read (a long `state`): read until the app
        // lets the pipe go after writing it.
        let mut reply = Vec::new();
        let mut buf = vec![0u8; MAX_MESSAGE as usize];
        while ok && reply.len() < MAX_REPLY {
            let mut read = 0u32;
            if ReadFile(pipe, Some(&mut buf), Some(&mut read), None).is_err() || read == 0 {
                break;
            }
            reply.extend_from_slice(&buf[..read as usize]);
        }
        let _ = CloseHandle(pipe);
        (!reply.is_empty()).then(|| String::from_utf8_lossy(&reply).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::time::{Duration, Instant};

    /// A pipe of the test's own, answering each line with `reply` and the line.
    fn serve_test(name: &str, reply: &'static str) -> HSTRING {
        let name = HSTRING::from(format!(
            r"\\.\pipe\Seraphim.test.{}.{name}",
            std::process::id()
        ));
        serve_at(name.clone(), move |line| format!("{reply}{line}")).unwrap();
        name
    }

    /// Asks until the pipe is up and free, for a slow test machine.
    fn ask(name: &HSTRING, line: &str) -> Option<String> {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            match send_to(name, line) {
                None if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                answer => return answer,
            }
        }
    }

    /// A client that sends a request and keeps the pipe open without reading.
    fn silent(name: &HSTRING) -> std::fs::File {
        let until = Instant::now() + Duration::from_secs(10);
        let mut client = loop {
            // Busy for a moment after each request.
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(name.to_string())
            {
                Ok(f) => break f,
                Err(e) if Instant::now() >= until => panic!("the pipe didn't open: {e}"),
                Err(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        client.write_all(b"silent").unwrap();
        client
    }

    #[test]
    fn a_client_that_never_reads_its_reply_is_let_go() {
        let name = serve_test("silent", "re: ");
        assert_eq!(ask(&name, "one").as_deref(), Some("re: one"));
        let mut client = silent(&name);
        assert_eq!(ask(&name, "two").as_deref(), Some("re: two"));
        assert!(
            matches!(client.read(&mut [0u8; 16]), Ok(0) | Err(_)),
            "the first client was cut off"
        );
    }

    #[test]
    fn a_long_reply_nobody_reads_is_let_go_too() {
        // Longer than the pipe's buffer, so the write itself waits.
        let long: &'static str = "x".repeat(4 * MAX_MESSAGE as usize).leak();
        let name = serve_test("long", long);
        assert_eq!(ask(&name, "one").map(|r| r.len()), Some(long.len() + 3));
        let _client = silent(&name);
        assert_eq!(ask(&name, "two").map(|r| r.len()), Some(long.len() + 3));
    }
}
