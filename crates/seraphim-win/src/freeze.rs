//! Freeze watch: a thread that pings Seraphim's window and, when it doesn't answer for
//! [`FREEZE_AFTER_MS`], takes the UI thread's stack and says so; then says again when it
//! answers.
//!
//! What the UI thread was doing comes from [`doing`], which the app calls as it goes.
//! Costs two sleeping threads (the watch and its stack walker) and a `WM_NULL` round
//! trip a second.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThreadId, GetCurrentThreadStackLimits, INFINITE, OpenThread,
    ResetEvent, ResumeThread, SetEvent, SuspendThread, THREAD_GET_CONTEXT,
    THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME, WaitForSingleObject,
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
        let mut stack = StackLimits { low: 0, high: 0 };
        // SAFETY: two writable usizes; this is the UI thread, whose stack is walked later.
        unsafe { GetCurrentThreadStackLimits(&mut stack.low, &mut stack.high) };
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        // Not joined on drop: a ping in flight waits for the UI thread, which is the one
        // dropping this, so joining would stall exit by up to the timeout.
        std::thread::Builder::new()
            .name("freeze-watch".into())
            .spawn(move || watch(window.0, ui_thread, stack, &stopping, &on_event))?;
        Ok(Self { stop })
    }
}

impl Drop for FreezeWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// The UI thread's stack, `low..high`: a walk never reads outside it.
#[derive(Debug, Clone, Copy)]
struct StackLimits {
    low: usize,
    high: usize,
}

impl StackLimits {
    /// Whether `len` bytes at `addr` are on this stack.
    #[cfg_attr(
        not(target_arch = "x86_64"),
        expect(dead_code, reason = "only the x86-64 stack walk reads the stack")
    )]
    fn holds(self, addr: u64, len: u64) -> bool {
        usize::try_from(addr).is_ok_and(|a| {
            a >= self.low
                && a.checked_add(len as usize)
                    .is_some_and(|end| end <= self.high)
        })
    }
}

fn watch(
    window: isize,
    ui_thread: u32,
    limits: StackLimits,
    stop: &AtomicBool,
    on_event: &dyn Fn(FreezeEvent),
) {
    let hwnd = HWND(window as *mut std::ffi::c_void);
    let unwinder = Unwinder::start(limits);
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
        // Exiting: the UI thread stopped pumping on purpose. A ping also fails when the
        // window is destroyed while it waits: that's the end of the window, not a freeze.
        // SAFETY: a plain query on a window handle.
        if stop.load(Ordering::SeqCst) || (!answered && !unsafe { IsWindow(Some(hwnd)) }.as_bool())
        {
            return;
        }
        match (answered, frozen_since) {
            (false, None) => {
                let now = Instant::now();
                let since = now
                    .checked_sub(Duration::from_millis(u64::from(FREEZE_AFTER_MS)))
                    .unwrap_or(now);
                frozen_since = Some(since);
                let doing = DOING.try_lock().map(|d| d.clone()).unwrap_or_default();
                let stack = unwinder
                    .as_ref()
                    .map(|u| u.stack(ui_thread))
                    .unwrap_or_default()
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

/// The UI thread is never kept suspended longer than this: the unwind tables have locks
/// of their own, and if the UI thread was stopped holding one, the walk would wait on it
/// forever. Past this, it's resumed and the report has no stack.
const UNWIND_TIMEOUT_MS: u32 = 500;

/// A stack walk handed to the unwinder thread.
struct Job {
    /// The suspended thread (owned by the job: the unwinder closes it).
    thread: isize,
    frames: Vec<usize>,
    /// A walk is under way, or one that timed out hasn't finished yet.
    busy: bool,
}

/// The unwinder: a thread started with the watch that walks the UI thread's stack while
/// the watch thread waits, so the wait can end.
struct Unwinder {
    wake: HANDLE,
    done: HANDLE,
    job: Arc<Mutex<Job>>,
}

// SAFETY: event handles are usable from any thread.
unsafe impl Send for Unwinder {}

impl Unwinder {
    fn start(limits: StackLimits) -> Option<Self> {
        // SAFETY: plain event creation; auto-reset, initially unset.
        let (wake, done) = unsafe {
            (
                CreateEventW(None, false, false, None).ok()?,
                CreateEventW(None, false, false, None).ok()?,
            )
        };
        let job = Arc::new(Mutex::new(Job {
            thread: 0,
            frames: Vec::with_capacity(MAX_FRAMES),
            busy: false,
        }));
        let worker_job = Arc::clone(&job);
        let (w, d) = (wake.0 as isize, done.0 as isize);
        std::thread::Builder::new()
            .name("freeze-unwind".into())
            .spawn(move || {
                let (wake, done) = (
                    HANDLE(w as *mut std::ffi::c_void),
                    HANDLE(d as *mut std::ffi::c_void),
                );
                loop {
                    // SAFETY: waiting on an event this watch owns.
                    unsafe { WaitForSingleObject(wake, INFINITE) };
                    let Ok(mut j) = worker_job.lock() else {
                        return;
                    };
                    let thread = HANDLE(j.thread as *mut std::ffi::c_void);
                    let mut frames = std::mem::take(&mut j.frames);
                    frames.clear();
                    // SAFETY: the watch suspended `thread` before waking this one (if it
                    // timed out since, the walk reads a running thread's stack within its
                    // limits and the result is thrown away).
                    unsafe { unwind(thread, limits, &mut frames) };
                    j.frames = frames;
                    j.busy = false;
                    // SAFETY: the job's handle, closed once.
                    let _ = unsafe { CloseHandle(thread) };
                    drop(j);
                    // SAFETY: an event this watch owns.
                    let _ = unsafe { SetEvent(done) };
                }
            })
            .ok()?;
        Some(Self { wake, done, job })
    }

    /// The UI thread's return addresses, innermost first; empty when the walk didn't finish
    /// in [`UNWIND_TIMEOUT_MS`] (or the last one still hasn't).
    fn stack(&self, thread_id: u32) -> Vec<usize> {
        let Ok(mut j) = self.job.try_lock() else {
            return Vec::new();
        };
        if j.busy {
            return Vec::new();
        }
        // SAFETY: the handle goes to the job, which closes it; the thread is resumed
        // whatever the walk does.
        unsafe {
            let Ok(h) = OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                false,
                thread_id,
            ) else {
                return Vec::new();
            };
            j.thread = h.0 as isize;
            j.busy = true;
            drop(j);
            let _ = ResetEvent(self.done);
            if SuspendThread(h) == u32::MAX {
                // Hand the handle over anyway: the unwinder closes it (its walk fails).
                let _ = SetEvent(self.wake);
                return Vec::new();
            }
            let _ = SetEvent(self.wake);
            let finished = WaitForSingleObject(self.done, UNWIND_TIMEOUT_MS) == WAIT_OBJECT_0;
            ResumeThread(h);
            if !finished {
                return Vec::new();
            }
        }
        self.job
            .lock()
            .map(|j| j.frames.clone())
            .unwrap_or_default()
    }
}

#[cfg(target_arch = "x86_64")]
/// Walks a suspended thread's stack with the unwind tables Windows keeps for every module.
///
/// Stops at the first frame whose stack pointer isn't on `limits` or doesn't move up the
/// stack: a wrong guess then ends the walk instead of reading memory that isn't there.
///
/// # Safety
/// `thread` is suspended and `limits` is its stack; `frames` has capacity for
/// [`MAX_FRAMES`].
unsafe fn unwind(
    thread: windows::Win32::Foundation::HANDLE,
    limits: StackLimits,
    frames: &mut Vec<usize>,
) {
    use windows::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind,
        UNW_FLAG_NHANDLER,
    };
    /// A stack slot on x86-64, the size of a return address.
    const SLOT: u64 = 8;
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
        let rsp = ctx.Rsp;
        if !rsp.is_multiple_of(SLOT) || !limits.holds(rsp, SLOT) {
            break;
        }
        let mut base = 0u64;
        // SAFETY: a lookup in the process's own unwind tables.
        let entry = unsafe { RtlLookupFunctionEntry(ctx.Rip, &mut base, None) };
        if entry.is_null() {
            // A leaf function: the return address is on top of the stack.
            // SAFETY: checked above to be on the suspended thread's stack.
            ctx.Rip = unsafe { *(rsp as *const u64) };
            ctx.Rsp = rsp + SLOT;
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
        // Each caller's frame is further up the stack; anything else is a lost walk.
        if ctx.Rsp <= rsp {
            break;
        }
    }
}

#[cfg(not(target_arch = "x86_64"))]
/// No stack on other architectures yet: the report says what the UI thread was doing.
///
/// # Safety
/// None needed; kept the same as the x86-64 version.
unsafe fn unwind(
    _thread: windows::Win32::Foundation::HANDLE,
    _limits: StackLimits,
    _frames: &mut Vec<usize>,
) {
}
