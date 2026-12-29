//! 1. Generates `icons.rs` in OUT_DIR: an `Icon` enum with one variant per SVG in
//!    `assets/icons/carbon/` plus the ꙮ glyph, each recoloured to white so it can be tinted
//!    at draw time.
//! 2. On Windows, embeds the app icon, manifest (per-monitor-v2 DPI) and version info.
//! 3. Copies the shipped sounds and patterns (`assets/sounds`, `assets/patterns`) beside
//!    the built exe, where missing, so a local build plays and draws them as a release
//!    does.
//! 4. Links the exe so that its libraries come only from System32.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = manifest_dir.join("../../assets");
    generate_icons(&assets);
    embed_windows_resources(&manifest_dir, &assets);
    copy_shipped_assets(&assets);
    link_to_system_libraries_only();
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

/// How far the exe's folder is above OUT_DIR (`<profile>/build/<crate>-<hash>/out`).
const OUT_DIR_DEPTH: usize = 3;

/// Copies `assets/sounds` and `assets/patterns` into `assets/` beside the exe, leaving
/// files already there (a changed one is kept for trying out).
fn copy_shipped_assets(assets: &Path) {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let Some(exe_dir) = out.ancestors().nth(OUT_DIR_DEPTH) else {
        return;
    };
    for folder in ["sounds", "patterns"] {
        let from = assets.join(folder);
        println!("cargo:rerun-if-changed={}", from.display());
        let to = exe_dir.join("assets").join(folder);
        let Ok(entries) = fs::read_dir(&from) else {
            continue;
        };
        if fs::create_dir_all(&to).is_err() {
            continue;
        }
        for e in entries.flatten() {
            let dest = to.join(e.file_name());
            if e.path().is_file() && !dest.exists() {
                let _ = fs::copy(e.path(), dest);
            }
        }
    }
}

fn generate_icons(assets: &Path) {
    let carbon = assets.join("icons/carbon");
    println!("cargo:rerun-if-changed={}", carbon.display());
    let mut files: Vec<(String, PathBuf)> = fs::read_dir(&carbon)
        .expect("assets/icons/carbon exists")
        .filter_map(|e| {
            let path = e.ok()?.path();
            let stem = path.file_stem()?.to_str()?.to_owned();
            (path.extension()? == "svg").then_some((stem, path))
        })
        .collect();
    files.sort();
    let read = |path: &Path| {
        fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let mut files: Vec<(String, String)> = files
        .into_iter()
        .map(|(name, path)| (name, read(&path)))
        .collect();
    // The ꙮ glyph, its form while something is live, and its form for a light ground.
    for name in ["seraphim", "seraphim-live", "seraphim-light"] {
        let glyph = assets.join(format!("icon/{name}.svg"));
        println!("cargo:rerun-if-changed={}", glyph.display());
        files.push((name.into(), read(&glyph)));
    }

    let mut variants = String::new();
    let mut names = String::new();
    let mut svgs = String::new();
    for (name, svg) in &files {
        let ident = to_ident(name);
        // Paint everything white; the app tints it. Carbon SVGs have no fill (black by
        // default); the glyph uses currentColor.
        let svg = if svg.contains("fill=\"currentColor\"") {
            svg.replace("fill=\"currentColor\"", "fill=\"#ffffff\"")
        } else {
            svg.replacen("<svg ", "<svg fill=\"#ffffff\" ", 1)
        };
        writeln!(variants, "    {ident},").unwrap();
        writeln!(names, "            Icon::{ident} => {name:?},").unwrap();
        writeln!(svgs, "            Icon::{ident} => {svg:?},").unwrap();
    }

    let code = format!(
        "/// Every icon the UI can draw: the IBM Carbon set in `assets/icons/carbon/` and the ꙮ glyph.\n\
         #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\n\
         #[allow(dead_code, reason = \"not every icon is drawn in every build\")]\n\
         pub enum Icon {{\n{variants}}}\n\n\
         impl Icon {{\n\
         \x20   /// File name without `.svg`.\n\
         \x20   pub const fn name(self) -> &'static str {{\n        match self {{\n{names}        }}\n    }}\n\n\
         \x20   /// The SVG, recoloured white for tinting.\n\
         \x20   pub const fn svg(self) -> &'static str {{\n        match self {{\n{svgs}        }}\n    }}\n\
         }}\n"
    );
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("icons.rs"),
        code,
    )
    .unwrap();
}

/// `chevron--down` → `ChevronDown`, `cursor--1` → `Cursor1`.
fn to_ident(name: &str) -> String {
    name.split(['-', '_'])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// English (United States), the language of the version info's strings.
const LANGUAGE_EN_US: u16 = 0x0409;

fn embed_windows_resources(manifest_dir: &Path, assets: &Path) {
    let manifest = manifest_dir.join("seraphim.manifest");
    let ico = assets.join("icon/seraphim.ico");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed={}", ico.display());
    // Resources are compiled with rc.exe, so only when building on Windows for Windows.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !cfg!(windows) {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // FileVersion and ProductVersion come from the package version by default.
    res.set_icon(ico.to_str().unwrap())
        .set_manifest_file(manifest.to_str().unwrap())
        .set_language(LANGUAGE_EN_US)
        .set("FileDescription", "Seraphim")
        .set("ProductName", "Seraphim")
        .set("InternalName", "seraphim")
        .set("OriginalFilename", "seraphim.exe")
        .set(
            "LegalCopyright",
            "Copyright (C) 2026 Heracles Papatheodorou. GNU GPL v3.",
        );
    res.compile().expect("embedding Windows resources");
}
