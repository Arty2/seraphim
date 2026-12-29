//! On Windows, embeds the icon and version info shown in the exe's Properties → Details:
//! the product, a description, and the file and product version (the workspace version,
//! the same as seraphim.exe's). Links the exe so that its libraries come only from System32.

use std::env;
use std::path::PathBuf;

/// English (United States), the language of the version info's strings.
const LANGUAGE_EN_US: u16 = 0x0409;

fn main() {
    link_to_system_libraries_only();
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("set by Cargo"));
    let ico = manifest_dir.join("../../assets/icon/seraphim.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    // Resources are compiled with rc.exe, so only when building on Windows for Windows.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !cfg!(windows) {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // FileVersion and ProductVersion come from the package version by default.
    res.set_icon(ico.to_str().expect("the icon's path is UTF-8"))
        .set_language(LANGUAGE_EN_US)
        .set("FileDescription", "Seraphim command line")
        .set("ProductName", "Seraphim")
        .set("InternalName", "seraphim-cli")
        .set("OriginalFilename", "seraphim-cli.exe")
        .set(
            "LegalCopyright",
            "Copyright (C) 2026 Heracles Papatheodorou. GNU GPL v3.",
        );
    res.compile().expect("embedding Windows resources");
}

/// Has Windows look for the libraries the exe is linked to only in System32, not beside
/// the exe first, where a planted one would run (a download's folder holds anything).
///
/// `0x800` is `LOAD_LIBRARY_SEARCH_SYSTEM32`. CI checks that the built exe has it
/// (`scripts/check-load-flag.py`), as a linker may ignore an option in silence.
fn link_to_system_libraries_only() {
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
