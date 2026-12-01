//! Fonts (PLAN.md §7): Segoe UI Variable and Cascadia Mono / Consolas from
//! `C:\Windows\Fonts`, loaded at startup. Where a font is missing, egui's built-in fonts
//! take its place.

use std::path::Path;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// Family name for semibold text (titles, primary buttons, section labels).
pub const SEMIBOLD: &str = "semibold";
/// Family name for the light wordmark.
pub const LIGHT: &str = "light";

const FONTS_DIR: &str = r"C:\Windows\Fonts";

/// Candidate files per family, best first.
const BODY: &[&str] = &["SegUIVar.ttf", "segoeui.ttf"];
const BODY_SEMIBOLD: &[&str] = &["seguisb.ttf", "SegUIVar.ttf", "segoeui.ttf"];
const BODY_LIGHT: &[&str] = &[
    "segoeuisl.ttf",
    "segoeuil.ttf",
    "SegUIVar.ttf",
    "segoeui.ttf",
];
const MONO: &[&str] = &["CascadiaMono.ttf", "consola.ttf"];
/// The timer's digits on the screens: the UI's own fonts, bold first.
const TIMER: &[&str] = &["segoeuib.ttf", "seguisb.ttf", "SegUIVar.ttf", "segoeui.ttf"];

/// Hands the UI's font, bold, to the timer ([`seraphim_core::glyphs::use_timer_font`])
/// before any screen draws one: Segoe UI Bold, else the other Segoe UI files, else egui's
/// built-in font (as the UI falls back to it). No font is bundled.
pub fn install_timer() {
    let read = TIMER.iter().find_map(|file| {
        let bytes = std::fs::read(Path::new(FONTS_DIR).join(file)).ok()?;
        let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        seraphim_core::glyphs::use_timer_font(bytes).then_some(*file)
    });
    match read {
        Some(file) => tracing::debug!("timer font {file}"),
        None => {
            let builtin = FontDefinitions::default()
                .font_data
                .into_values()
                .next()
                .map(|d| -> &'static [u8] {
                    Box::leak((*d.font).as_ref().to_vec().into_boxed_slice())
                });
            let ok = builtin.is_some_and(seraphim_core::glyphs::use_timer_font);
            tracing::warn!(builtin = ok, "Segoe UI not found for the timer");
        }
    }
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    // egui's own fonts stay at the end of each list as fallback (and for symbols like ★).
    let default_prop = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = defs
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let mut family = |family: FontFamily, candidates: &[&str], fallback: &[String]| {
        let mut list = Vec::new();
        if let Some((name, data)) = load_first(candidates) {
            defs.font_data
                .entry(name.clone())
                .or_insert_with(|| Arc::new(data));
            list.push(name);
        }
        list.extend(fallback.iter().cloned());
        defs.families.insert(family, list);
    };
    family(FontFamily::Proportional, BODY, &default_prop);
    family(
        FontFamily::Name(SEMIBOLD.into()),
        BODY_SEMIBOLD,
        &default_prop,
    );
    family(FontFamily::Name(LIGHT.into()), BODY_LIGHT, &default_prop);
    family(FontFamily::Monospace, MONO, &default_mono);
    ctx.set_fonts(defs);
}

fn load_first(candidates: &[&str]) -> Option<(String, FontData)> {
    candidates.iter().find_map(|file| {
        let path = Path::new(FONTS_DIR).join(file);
        let bytes = std::fs::read(&path).ok()?;
        tracing::debug!("font {}", path.display());
        Some(((*file).to_owned(), FontData::from_owned(bytes)))
    })
}
