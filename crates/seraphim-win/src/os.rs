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
