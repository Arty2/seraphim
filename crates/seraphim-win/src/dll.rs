//! Windows' own libraries, loaded from System32 before anything asks for them by name.
//!
//! The exe's linked libraries come only from System32 (`/DEPENDENTLOADFLAG` in the build
//! scripts), but wgpu, winit and muda load some while running, by a bare name, which
//! Windows looks for beside the exe first. A name already loaded isn't looked for again.

use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCWSTR, w};

/// The libraries the dependencies load by a bare name. Look for `DynLib::new` and
/// `LoadLibrary` in wgpu-hal's `dx12`, winit and muda when updating them.
const BY_NAME: [PCWSTR; 6] = [
    w!("d3d12.dll"),
    w!("dxgi.dll"),
    w!("dcomp.dll"),
    w!("d3dcompiler_47.dll"),
    w!("uxtheme.dll"),
    w!("shcore.dll"),
];

/// Loads them from System32, for the process's life. Call it first in `main`.
///
/// # Errors
///
/// The first that Windows couldn't load; the others are loaded all the same.
pub fn load_from_system32() -> windows::core::Result<()> {
    let mut result = Ok(());
    for name in BY_NAME {
        // SAFETY: `name` is a constant, NUL-terminated string, and the file is Windows'
        // own. The handle is never freed, so the library stays loaded.
        let loaded = unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if let Err(e) = loaded {
            result = result.and(Err(e));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;

    #[test]
    fn a_bare_name_gives_the_one_in_system32() {
        load_from_system32().unwrap();
        let mut buffer = [0u16; 260];
        // SAFETY: the buffer is ours, and its length goes with it.
        let len = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
        let system = String::from_utf16_lossy(&buffer[..len]).to_ascii_lowercase();
        for name in BY_NAME {
            // SAFETY: as above; the module stays loaded.
            let len = unsafe {
                let module = GetModuleHandleW(name).unwrap();
                GetModuleFileNameW(Some(module), &mut buffer)
            } as usize;
            let path = String::from_utf16_lossy(&buffer[..len]).to_ascii_lowercase();
            assert!(path.starts_with(&system), "{path}");
        }
    }
}
