//! Freeze watch: a thread that pings Seraphim's window and, when it doesn't answer for
//! [`FREEZE_AFTER_MS`], takes the UI thread's stack and says so; then says again when it
//! answers.
//!
//! What the UI thread was doing comes from [`doing`], which the app calls as it goes.
//! Costs one sleeping thread and a `WM_NULL` round trip a second.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT,
    THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindow, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL,
};

use crate::Hwnd;

/// The window counts as frozen when it hasn't answered for this long: Windows' own
/// "Not Responding" threshold.
pub const FREEZE_AFTER_MS: u32 = 5000;
/// How often the window is pinged.
const PING_EVERY: Duration = Duration::from_secs(1);
/// Most stack frames kept.
const MAX_FRAMES: usize = 64;

/// What the UI thread is doing now, for a freeze report ("drawing", "Apply", …).
static DOING: Mutex<String> = Mutex::new(String::new());

/// Notes what the UI thread is doing; shown in a freeze report.
pub fn doing(what: &str) {
    if let Ok(mut d) = DOING.lock() {
        d.clear();
        d.push_str(what);
    }
}

/// What the watch saw.
#[derive(Debug, Clone)]
pub enum FreezeEvent {
    /// The window stopped answering: what the UI thread was doing and its stack
    /// (`module+0xoffset`, innermost first).
    Frozen { doing: String, stack: Vec<String> },
    /// It answers again, after this long frozen.
    Recovered { after: Duration },
}

/// The running watch. Dropping it stops the pings (the thread ends within a second).
pub struct FreezeWatch {
    stop: Arc<AtomicBool>,
}

impl std::fmt::Debug for FreezeWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FreezeWatch").finish_non_exhaustive()
    }
}

impl FreezeWatch {
    /// Watches `window`. Call on the UI thread (its stack is the one taken).
    ///
    /// # Errors
    /// When the thread can't start.
    pub fn start(
        window: Hwnd,
        on_event: impl Fn(FreezeEvent) + Send + 'static,
    ) -> std::io::Result<Self> {
        // SAFETY: a plain query.
        let ui_thread = unsafe { GetCurrentThreadId() };
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        // Not joined on drop: a ping in flight waits for the UI thread, which is the one
        // dropping this, so joining would stall exit by up to the timeout.
        std::thread::Builder::new()
            .name("freeze-watch".into())
            .spawn(move || watch(window.0, ui_thread, &stopping, &on_event))?;
        Ok(Self { stop })
    }
}

impl Drop for FreezeWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn watch(window: isize, ui_thread: u32, stop: &AtomicBool, on_event: &dyn Fn(FreezeEvent)) {
    let hwnd = HWND(window as *mut std::ffi::c_void);
    let mut frozen_since: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(PING_EVERY);
        // SAFETY: plain calls on a window handle; WM_NULL does nothing.
        let answered = unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return;
            }
            SendMessageTimeoutW(
                hwnd,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                FREEZE_AFTER_MS,
                None,
            )
            .0 != 0
        };
        // Exiting: the UI thread stopped pumping on purpose.
        if stop.load(Ordering::SeqCst) {
            return;
        }
        match (answered, frozen_since) {
            (false, None) => {
                let since = Instant::now() - Duration::from_millis(u64::from(FREEZE_AFTER_MS));
                frozen_since = Some(since);
                let doing = DOING.try_lock().map(|d| d.clone()).unwrap_or_default();
                let stack = ui_stack(ui_thread)
                    .into_iter()
                    .map(crate::crash::module_offset)
                    .collect();
                on_event(FreezeEvent::Frozen { doing, stack });
            }
            (true, Some(since)) => {
                frozen_since = None;
                on_event(FreezeEvent::Recovered {
                    after: since.elapsed(),
                });
            }
            _ => {}
        }
    }
}

/// The UI thread's return addresses, innermost first: suspended just long enough to read
/// its registers and unwind them (no allocation while it's suspended: it may hold the
/// heap lock). Empty where unwinding isn't supported.
fn ui_stack(thread_id: u32) -> Vec<usize> {
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    // SAFETY: the handle is closed below; the thread is resumed whatever happens.
    unsafe {
        let Ok(h) = OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
            false,
            thread_id,
        ) else {
            return frames;
        };
        if SuspendThread(h) != u32::MAX {
            unwind(h, &mut frames);
            ResumeThread(h);
        }
        let _ = CloseHandle(h);
    }
    frames
}

#[cfg(target_arch = "x86_64")]
/// Walks a suspended thread's stack with the unwind tables Windows keeps for every module.
///
/// # Safety
/// `thread` is suspended; `frames` has capacity for [`MAX_FRAMES`].
unsafe fn unwind(thread: windows::Win32::Foundation::HANDLE, frames: &mut Vec<usize>) {
    use windows::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind,
        UNW_FLAG_NHANDLER,
    };
    let mut ctx = CONTEXT {
        ContextFlags: CONTEXT_FULL_AMD64,
        ..Default::default()
    };
    // SAFETY: the thread is suspended; `ctx` is the aligned CONTEXT Windows expects.
    if unsafe { GetThreadContext(thread, &mut ctx) }.is_err() {
        return;
    }
    while frames.len() < MAX_FRAMES && ctx.Rip != 0 {
        frames.push(ctx.Rip as usize);
        let mut base = 0u64;
        // SAFETY: a lookup in the process's own unwind tables.
        let entry = unsafe { RtlLookupFunctionEntry(ctx.Rip, &mut base, None) };
        if entry.is_null() {
            // A leaf function: the return address is on top of the stack.
            if ctx.Rsp == 0 {
                break;
            }
            // SAFETY: the suspended thread's stack is this process's memory.
            ctx.Rip = unsafe { *(ctx.Rsp as *const u64) };
            ctx.Rsp += 8;
        } else {
            let mut handler_data = std::ptr::null_mut();
            let mut establisher = 0u64;
            // SAFETY: `entry` and `base` come from the lookup for this Rip.
            let _ = unsafe {
                RtlVirtualUnwind(
                    UNW_FLAG_NHANDLER,
                    base,
                    ctx.Rip,
                    entry,
                    &mut ctx,
                    &mut handler_data,
                    &mut establisher,
                    None,
                )
            };
        }
    }
}

#[cfg(not(target_arch = "x86_64"))]
/// No stack on other architectures yet: the report says what the UI thread was doing.
///
/// # Safety
/// None needed; kept the same as the x86-64 version.
unsafe fn unwind(_thread: windows::Win32::Foundation::HANDLE, _frames: &mut Vec<usize>) {}
