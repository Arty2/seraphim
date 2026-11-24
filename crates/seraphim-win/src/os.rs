//! Windows version check.

use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

/// Windows 11 24H2 is build 26100; 25H2 shares that base (PLAN.md §11.4).
pub const MIN_BUILD: u32 = 26100;

/// The running Windows build number, e.g. 26100.
pub fn windows_build() -> Option<u32> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid, correctly sized OSVERSIONINFOW. RtlGetVersion is used
    // instead of GetVersionEx because it isn't subject to manifest-based version lies.
    let status = unsafe { RtlGetVersion(&mut info) };
    status.is_ok().then_some(info.dwBuildNumber)
}

/// Whether this Windows is new enough.
pub fn is_supported() -> bool {
    windows_build().is_some_and(|b| b >= MIN_BUILD)
}

/// A moment in local time, for labels like the History list's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// Seconds since the Unix epoch → local time (the current time-zone rules).
pub fn local_time(unix_secs: u64) -> Option<LocalTime> {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // FILETIME counts 100 ns intervals since 1601-01-01.
    let ticks = unix_secs
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)?;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: valid in/out pointers to plain structs.
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?
    };
    Some(LocalTime {
        year: local.wYear,
        month: local.wMonth,
        day: local.wDay,
        hour: local.wHour,
        minute: local.wMinute,
        second: local.wSecond,
    })
}

/// The time now, for the clock layer: Unix seconds and seconds since local midnight.
pub fn now() -> seraphim_core::show::Now {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let local_secs = local_time(unix).map_or((unix % 86_400) as u32, |t| {
        u32::from(t.hour) * 3600 + u32::from(t.minute) * 60 + u32::from(t.second)
    });
    seraphim_core::show::Now {
        unix: unix as i64,
        local_secs,
    }
}

/// Where the mouse pointer is, desktop pixels.
pub fn cursor_pos() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT::default();
    // SAFETY: plain query; the out-pointer is valid for the call.
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}
