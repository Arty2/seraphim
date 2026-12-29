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

/// Seconds since Windows started, sleep counted.
pub fn uptime_secs() -> u64 {
    // SAFETY: plain Win32 call.
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}

/// Whether process `pid` is still running (also when it's someone else's, and can't be
/// looked at).
pub fn process_running(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: plain Win32 call; the handle is closed below.
    match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        Ok(process) => {
            // SAFETY: a live process handle, closed once. Waiting 0 ms only asks.
            unsafe {
                let running = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
                let _ = CloseHandle(process);
                running
            }
        }
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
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

impl LocalTime {
    /// This time as if it were UTC, seconds since the Unix epoch.
    fn as_unix(self) -> i64 {
        const DAY: i64 = 86_400;
        // Days from the civil date, years counted from March so a leap day ends one.
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(self.day) - 1;
        /// From 0000-03-01 to 1970-01-01.
        const TO_EPOCH: i64 = 719_468;
        let days = year * 365 + year / 4 - year / 100 + year / 400 + of_year - TO_EPOCH;
        days * DAY
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
    }
}

/// Local time less UTC, seconds: negative west of Greenwich.
pub fn utc_offset(unix_secs: u64) -> i32 {
    let ahead = local_time(unix_secs).map(|t| t.as_unix() - unix_secs.cast_signed());
    ahead.and_then(|s| i32::try_from(s).ok()).unwrap_or(0)
}

/// Asks Windows not to turn the displays off or sleep by itself, or to do as it likes
/// again. From the UI thread: Windows forgets it when the thread that asked ends.
///
/// A closed lid, the power button and Sleep in the Start menu work as ever.
pub fn keep_awake(on: bool) {
    use windows::Win32::System::Power::{
        ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };
    let state = if on {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: plain call. It gives the state before, or 0 when it failed.
    if unsafe { SetThreadExecutionState(state) }.0 == 0 {
        tracing::warn!(on, "keep awake: Windows refused");
    }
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

/// The notification area's icon size in pixels at the system's DPI (16 at 100 %, 24 at
/// 150 %), so a tray icon can be drawn at exactly that size, never scaled.
pub fn tray_icon_px() -> u32 {
    use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
    // SAFETY: plain queries with no pointers.
    let px = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    u32::try_from(px).ok().filter(|p| *p > 0).unwrap_or(16)
}

/// Windows' accent color as apps on a dark background use it (the palette's second
/// lighter shade, Settings → Personalization → Colors), RGB; `None` when it can't be read.
pub fn accent_rgb() -> Option<[u8; 3]> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    use windows::core::w;
    /// Eight RGBA shades, lightest first; the second reads well on dark.
    const PALETTE_BYTES: usize = 32;
    const LIGHT_2: usize = 1;
    let mut palette = [0u8; PALETTE_BYTES];
    let mut size = PALETTE_BYTES as u32;
    // SAFETY: `palette` and `size` are valid for a read of up to 32 bytes.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(palette.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (r.is_ok() && size as usize == PALETTE_BYTES).then(|| {
        let i = LIGHT_2 * 4;
        [palette[i], palette[i + 1], palette[i + 2]]
    })
}

/// Settings → Accessibility → Text size, percent: 100 (also when it can't be read) to 225.
pub fn text_scale_percent() -> u32 {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `value` and `size` are valid for a DWORD read.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Accessibility"),
            w!("TextScaleFactor"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(&mut size),
        )
    };
    // The value is missing until the text size is first changed.
    if r.is_ok() {
        value.clamp(100, 225)
    } else {
        100
    }
}

/// PATH as saved now (the user's, then the system's), environment names expanded:
/// unlike this process's own PATH, it includes folders added since Seraphim started (an
/// install with winget or Scoop).
pub fn saved_path() -> Vec<std::path::PathBuf> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::core::{PCWSTR, w};
    let read = |key: HKEY, sub: PCWSTR| -> Option<String> {
        let mut size = 0u32;
        // SAFETY: a size query: no buffer, `size` valid for the write.
        unsafe {
            RegGetValueW(
                key,
                sub,
                w!("Path"),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&mut size),
            )
        }
        .ok()
        .ok()?;
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: `buf` holds `size` bytes; REG_EXPAND_SZ comes back expanded.
        unsafe {
            RegGetValueW(
                key,
                sub,
                w!("Path"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        }
        .ok()
        .ok()?;
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    };
    [
        read(HKEY_CURRENT_USER, w!("Environment")),
        read(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"),
        ),
    ]
    .into_iter()
    .flatten()
    .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
    .filter(|p| !p.as_os_str().is_empty())
    .collect()
}

/// Whether the taskbar is light (Settings → Personalization → Colors → Windows mode).
pub fn light_taskbar() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `value` and `size` are valid for a DWORD read.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(&mut size),
        )
    };
    r.is_ok() && value != 0
}

/// Whether this process has its console to itself: started by a double-click (Explorer
/// made a console for it, which closes when it ends), not from a terminal, whose shell
/// shares the console.
pub fn console_of_its_own() -> bool {
    let mut list = [0u32; 2];
    // SAFETY: the buffer outlives the call; it writes at most its length.
    let n = unsafe { windows::Win32::System::Console::GetConsoleProcessList(&mut list) };
    n == 1
}

#[cfg(test)]
mod tests {
    use super::LocalTime;

    #[test]
    fn a_local_time_counts_its_days() {
        let at = |year, month, day, hour, minute, second| {
            LocalTime {
                year,
                month,
                day,
                hour,
                minute,
                second,
            }
            .as_unix()
        };
        assert_eq!(at(1970, 1, 1, 0, 0, 0), 0);
        assert_eq!(at(2000, 2, 29, 0, 0, 0), 951_782_400);
        assert_eq!(at(2000, 3, 1, 0, 0, 0), 951_868_800);
        assert_eq!(at(2023, 11, 14, 22, 13, 20), 1_700_000_000);
        // Over New Year, five hours behind: the offset stays five hours.
        assert_eq!(
            at(2026, 12, 31, 21, 0, 0) - at(2027, 1, 1, 2, 0, 0),
            -5 * 3600
        );
    }
}
