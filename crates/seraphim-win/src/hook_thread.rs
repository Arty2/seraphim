//! The threads that own low-level input hooks: kept quick to answer.
//!
//! Windows hands every pointer move and key press to each low-level hook's thread and
//! waits for it before the pointer moves on. A hook thread that waits for a CPU (Seraphim
//! busy drawing, or throttled by Windows while it sits in the tray) makes the pointer
//! slow and choppy everywhere. These threads do almost nothing per event, so running them
//! first costs nothing else.

use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadInformation, SetThreadPriority,
    THREAD_POWER_THROTTLING_CURRENT_VERSION, THREAD_POWER_THROTTLING_EXECUTION_SPEED,
    THREAD_POWER_THROTTLING_STATE, THREAD_PRIORITY_TIME_CRITICAL, ThreadPowerThrottling,
};

/// Makes the calling thread, which owns a low-level hook, run before others and at full
/// speed: the highest priority of its class, and out of Windows' power throttling
/// (efficiency mode, the slow cores). Failures are logged and the thread runs as it was.
pub(crate) fn favour_current() {
    // SAFETY: a pseudo-handle to this thread, which needn't be closed.
    let thread = unsafe { GetCurrentThread() };
    // SAFETY: a valid thread handle and a priority constant.
    if let Err(e) = unsafe { SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL) } {
        tracing::warn!(error = %e, "hook thread: priority not raised");
    }
    // Execution speed in the control mask and not in the state: never throttled.
    let state = THREAD_POWER_THROTTLING_STATE {
        Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    // SAFETY: the struct outlives the call and its size is passed with it.
    if let Err(e) = unsafe {
        SetThreadInformation(
            thread,
            ThreadPowerThrottling,
            (&raw const state).cast(),
            size_of::<THREAD_POWER_THROTTLING_STATE>() as u32,
        )
    } {
        tracing::warn!(error = %e, "hook thread: power throttling not turned off");
    }
}
