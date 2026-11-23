//! Crash reports for Windows exceptions nothing handled.
//!
//! An access violation in a driver or a bad call into Windows: an unhandled-exception
//! filter writes a report to the logs folder, then lets Windows end the process as usual.
//!
//! Rust panics are reported by the app's panic hook; both use [`write`].

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use seraphim_core::crash::{Report, exception_name, file_name, render};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW,
};
use windows::core::PCWSTR;

/// `EXCEPTION_CONTINUE_SEARCH`: let Windows go on (it ends the process).
const CONTINUE_SEARCH: i32 = 0;
/// `EXCEPTION_ACCESS_VIOLATION`, whose details say read / write / execute and where.
const ACCESS_VIOLATION: u32 = 0xC000_0005;

static SETUP: OnceLock<(PathBuf, String)> = OnceLock::new();
/// Set by the first report: a crash while reporting a crash isn't reported again.
static REPORTING: AtomicBool = AtomicBool::new(false);

/// Starts reporting unhandled exceptions to `dir` (the logs folder).
pub fn install(dir: PathBuf, version: &str) {
    let _ = SETUP.set((dir, version.to_owned()));
    // SAFETY: installs a process-wide callback; `filter` only reads what it's given.
    unsafe { SetUnhandledExceptionFilter(Some(filter)) };
}

/// The address seraphim.exe is loaded at.
pub fn exe_base() -> usize {
    // SAFETY: a plain query for the process's own module.
    unsafe { GetModuleHandleW(None) }.map_or(0, |h| h.0 as usize)
}

/// Writes a report to `dir`, named for the time; returns its path. Only the first report
/// of a run is written (one crash often brings others down with it).
///
/// # Errors
/// When the file can't be written, or a report was already written this run.
pub fn write(dir: &Path, report: &Report) -> std::io::Result<PathBuf> {
    if REPORTING.swap(true, Ordering::SeqCst) {
        return Err(std::io::Error::other("already reported"));
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = dir.join(file_name(secs));
    std::fs::create_dir_all(dir)?;
    std::fs::write(&path, render(report))?;
    Ok(path)
}

/// `module+0xoffset` for a code address, e.g. `nvwgf2umx.dll+0x1a2b3c`.
fn module_offset(addr: usize) -> String {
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
    let mut buf = [0u16; 260];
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
    let mut what = format!("{} ({code:#010x})", exception_name(code));
    if code == ACCESS_VIOLATION && record.NumberParameters >= 2 {
        let op = match record.ExceptionInformation[0] {
            0 => "reading",
            1 => "writing",
            8 => "executing",
            _ => "at",
        };
        what.push_str(&format!(" {op} {:#x}", record.ExceptionInformation[1]));
    }
    let report = Report {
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
        backtrace: std::backtrace::Backtrace::force_capture().to_string(),
    };
    let _ = write(dir, &report);
    CONTINUE_SEARCH
}
