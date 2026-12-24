//! Crash reports for Windows exceptions nothing handled.
//!
//! An access violation in a driver or a bad call into Windows: an unhandled-exception
//! filter writes a report to the logs folder, then lets Windows end the process as usual.
//!
//! Rust panics are reported by the app's panic hook; both use [`write`].

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use seraphim_core::crash::{Report, exception_name, file_name, render};
use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, SetEvent, Sleep, TerminateProcess,
    WaitForSingleObject,
};
use windows::core::PCWSTR;

/// `EXCEPTION_CONTINUE_SEARCH`: let Windows go on (it ends the process).
const CONTINUE_SEARCH: i32 = 0;
/// `EXCEPTION_ACCESS_VIOLATION`, whose details say read / write / execute and where.
const ACCESS_VIOLATION: u32 = 0xC000_0005;
/// An access violation's first detail: what the faulting instruction was doing.
const AV_READ: usize = 0;
const AV_WRITE: usize = 1;
/// Data execution prevention: running code from memory that isn't code.
const AV_EXECUTE: usize = 8;
/// `MAX_PATH`: long enough for a module's path.
const MODULE_PATH_LEN: usize = 260;
/// The filter writes its report within this long, or the watchdog ends the process: a
/// fault inside the heap or loader lock would otherwise hang it on screen forever.
const FILTER_TIMEOUT_MS: u32 = 5000;

static SETUP: OnceLock<(PathBuf, String)> = OnceLock::new();
/// Set by the first exception: a fault while reporting one isn't reported again.
static REPORTING: AtomicBool = AtomicBool::new(false);
/// The filter finished: the watchdog leaves Windows' own crash handling alone (it writes
/// the event-log record the next start may read).
static FILTER_DONE: AtomicBool = AtomicBool::new(false);
/// The exception code the watchdog ends the process with.
static FAULT_CODE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The event the filter sets to start the watchdog's countdown (a `HANDLE`); 0 when
/// there's no watchdog.
static WATCHDOG_EVENT: AtomicIsize = AtomicIsize::new(0);

/// Starts reporting unhandled exceptions to `dir` (the logs folder).
pub fn install(dir: PathBuf, version: &str) {
    if SETUP.set((dir, version.to_owned())).is_err() {
        return;
    }
    // The watchdog's thread starts now and waits: one started by the filter would itself
    // wait for the loader lock the faulting thread may hold, and never count down.
    // SAFETY: an unnamed manual-reset event, kept open for the life of the process.
    if let Ok(event) = unsafe { CreateEventW(None, true, false, PCWSTR::null()) } {
        let handle = event.0 as isize;
        let started = std::thread::Builder::new()
            .name("crash-watchdog".into())
            .spawn(move || watchdog(handle));
        if started.is_ok() {
            WATCHDOG_EVENT.store(handle, Ordering::SeqCst);
        }
        // A thread of its own, so a call that hangs holds up neither the filter nor the
        // watchdog; the event stays set, so both hear it.
        let _ = std::thread::Builder::new()
            .name("crash-cursor".into())
            .spawn(move || {
                // SAFETY: the event stays open for the life of the process.
                let _ = unsafe {
                    WaitForSingleObject(HANDLE(handle as *mut std::ffi::c_void), INFINITE)
                };
                crate::pattern::show_cursor_after_crash();
            });
    }
    // SAFETY: installs a process-wide callback; `filter` only reads what it's given.
    unsafe { SetUnhandledExceptionFilter(Some(filter)) };
}

/// The address seraphim.exe is loaded at.
pub fn exe_base() -> usize {
    // SAFETY: a plain query for the process's own module.
    unsafe { GetModuleHandleW(None) }.map_or(0, |h| h.0 as usize)
}

/// Writes a report to `dir`, named for the time now; returns its path.
///
/// # Errors
/// When the file can't be written.
pub fn write(dir: &Path, report: &Report) -> std::io::Result<PathBuf> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    save(dir, secs, &render(report))
}

/// Writes `text` as a report named for `unix_secs` (`-2`, `-3`… after the time when
/// reports share a second); returns its path.
///
/// # Errors
/// When the file can't be written.
pub fn save(dir: &Path, unix_secs: u64, text: &str) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    std::fs::create_dir_all(dir)?;
    let base = file_name(unix_secs);
    let stem = base.trim_end_matches(".txt");
    for n in 1..100 {
        let name = if n == 1 {
            base.clone()
        } else {
            format!("{stem}-{n}.txt")
        };
        let path = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(text.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("too many reports this second"))
}

/// Most events read back from the log at once.
const EVENT_BATCH: usize = 16;
/// How long to wait for the event log, ms.
const EVENT_TIMEOUT_MS: u32 = 2000;

/// Windows' records of crashes and hangs since `unix_secs`, as XML, newest first.
///
/// From the Application log ("Application Error" 1000, "Application Hang" 1002), which
/// needs no administrator rights to read.
pub fn windows_records_since(unix_secs: u64) -> Vec<String> {
    use windows::Win32::System::EventLog::{
        EVT_HANDLE, EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection,
        EvtRender, EvtRenderEventXml,
    };
    use windows::core::HSTRING;
    let query = HSTRING::from(format!(
        "*[System[(Provider[@Name='Application Error'] or Provider[@Name='Application Hang']) \
         and (EventID=1000 or EventID=1002) and TimeCreated[@SystemTime>='{}']]]",
        seraphim_core::crash::iso_utc(unix_secs)
    ));
    let mut out = Vec::new();
    // SAFETY: handles are closed before returning; buffers outlive the calls.
    unsafe {
        let Ok(results) = EvtQuery(
            None,
            &HSTRING::from("Application"),
            &query,
            EvtQueryChannelPath.0 | EvtQueryReverseDirection.0,
        ) else {
            return out;
        };
        let mut events = [0isize; EVENT_BATCH];
        let mut got = 0u32;
        if EvtNext(results, &mut events, EVENT_TIMEOUT_MS, 0, &mut got).is_ok() {
            for &e in &events[..got as usize] {
                let event = EVT_HANDLE(e);
                let mut used = 0u32;
                let mut count = 0u32;
                // First call: how big a buffer the XML needs.
                let _ = EvtRender(
                    None,
                    event,
                    EvtRenderEventXml.0,
                    0,
                    None,
                    &mut used,
                    &mut count,
                );
                let mut buf = vec![0u16; (used as usize).div_ceil(2)];
                if EvtRender(
                    None,
                    event,
                    EvtRenderEventXml.0,
                    (buf.len() * 2) as u32,
                    Some(buf.as_mut_ptr().cast()),
                    &mut used,
                    &mut count,
                )
                .is_ok()
                {
                    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    out.push(String::from_utf16_lossy(&buf[..n]));
                }
                let _ = EvtClose(event);
            }
        }
        let _ = EvtClose(results);
    }
    out
}

/// `module+0xoffset` for a code address, e.g. `nvwgf2umx.dll+0x1a2b3c`.
pub(crate) fn module_offset(addr: usize) -> String {
    let mut module = HMODULE::default();
    // SAFETY: FROM_ADDRESS takes the address in place of a name; UNCHANGED_REFCOUNT
    // leaves nothing to release.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(addr as *const u16),
            &mut module,
        )
    };
    if found.is_err() {
        return format!("{addr:#x} (no module)");
    }
    let mut buf = [0u16; MODULE_PATH_LEN];
    // SAFETY: `buf` is a writable buffer; the handle came from the call above.
    let n = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    let path = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    let name = path.rsplit('\\').next().unwrap_or("?");
    format!("{name}+{:#x}", addr.wrapping_sub(module.0 as usize))
}

unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
    let Some((dir, version)) = SETUP.get() else {
        return CONTINUE_SEARCH;
    };
    // SAFETY: Windows passes valid exception pointers to the filter.
    let Some(record) =
        (unsafe { info.as_ref() }).and_then(|i| unsafe { i.ExceptionRecord.as_ref() })
    else {
        return CONTINUE_SEARCH;
    };
    let code = record.ExceptionCode.0 as u32;
    if REPORTING.swap(true, Ordering::SeqCst) {
        return CONTINUE_SEARCH;
    }
    FAULT_CODE.store(code, Ordering::SeqCst);
    let event = WATCHDOG_EVENT.load(Ordering::SeqCst);
    if event != 0 {
        // SAFETY: the event `install` made, open for the life of the process.
        let _ = unsafe { SetEvent(HANDLE(event as *mut std::ffi::c_void)) };
    }
    let mut what = format!("{} ({code:#010x})", exception_name(code));
    if code == ACCESS_VIOLATION && record.NumberParameters >= 2 {
        let op = match record.ExceptionInformation[0] {
            AV_READ => "reading",
            AV_WRITE => "writing",
            AV_EXECUTE => "executing",
            _ => "at",
        };
        what.push_str(&format!(" {op} {:#x}", record.ExceptionInformation[1]));
    }
    // Captured now, named later: naming the frames can mean loading the .pdb, which may
    // take longer than the watchdog allows, so the report is written first without them.
    let backtrace = std::backtrace::Backtrace::force_capture();
    let mut report = Report {
        kind: "exception",
        what,
        at: module_offset(record.ExceptionAddress as usize),
        thread: std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_owned(),
        version: version.clone(),
        windows_build: crate::os::windows_build(),
        exe_base: exe_base(),
        backtrace: "None: Seraphim was ended while reading it.".into(),
    };
    if let Ok(path) = write(dir, &report) {
        report.backtrace = backtrace.to_string();
        let _ = std::fs::write(path, render(&report));
    }
    // The "crash-cursor" thread has most likely done it; the process ends soon after this.
    crate::pattern::show_cursor_after_crash();
    FILTER_DONE.store(true, Ordering::SeqCst);
    CONTINUE_SEARCH
}

/// Waits for the filter to start, then ends the process if it hasn't finished in
/// [`FILTER_TIMEOUT_MS`] (stuck on a lock the faulting thread held).
fn watchdog(event: isize) {
    // SAFETY: the event stays open for the life of the process; ending our own process is
    // what would happen next anyway.
    unsafe {
        let _ = WaitForSingleObject(HANDLE(event as *mut std::ffi::c_void), INFINITE);
        Sleep(FILTER_TIMEOUT_MS);
        if FILTER_DONE.load(Ordering::SeqCst) {
            return;
        }
        let _ = TerminateProcess(GetCurrentProcess(), FAULT_CODE.load(Ordering::SeqCst));
    }
}
