//! The `sounds\` and `patterns\` folders beside the app (`DataDirs::sounds`,
//! `DataDirs::patterns`): set up once (the built-in sounds and default patterns written
//! where missing, sounds from older settings moved in, numbered), then looked at every
//! couple of seconds, so a file put in, replaced or removed there shows at once.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use seraphim_core::pattern_files;
use seraphim_core::patterns::Pattern;
use seraphim_core::sounds;

/// How often the folders are looked at again.
const RESCAN: Duration = Duration::from_secs(2);
/// Where a replaced file goes, inside its folder (a sound replaced by a dropped one, a
/// pattern file of an earlier numbering): kept, never deleted.
pub const REPLACED: &str = "replaced";

/// The patterns' SVG files, read in, by pattern.
pub type Svgs = Arc<HashMap<Pattern, Arc<Vec<u8>>>>;

/// A folder's files as last seen: name, size and time, to tell a change.
type Listing = Vec<(String, u64, Option<SystemTime>)>;

pub struct Folders {
    pub sounds_dir: PathBuf,
    pub patterns_dir: PathBuf,
    /// The sounds folder's file names (the soundboard: `seraphim_core::sounds::slots`).
    pub sound_files: Vec<String>,
    /// The patterns drawn from files.
    pub svgs: Svgs,
    patterns_seen: Listing,
    scanned: Instant,
}

impl Folders {
    /// Finds the folders and sets them up. `legacy` is the old settings' list of the
    /// user's sounds (kept in `old_sounds`): they're moved in, numbered by their button.
    /// In demo mode the folders are the demo's own temporary ones.
    pub fn open(dirs: &seraphim_core::paths::DataDirs, legacy: &str) -> Self {
        let sounds_dir = dirs.sounds();
        let patterns_dir = dirs.patterns();
        let listed = names(&sounds_dir);
        for (slot, name) in sounds::legacy_slots(legacy) {
            if listed.iter().any(|f| sounds::slot_of(f) == Some(slot)) {
                continue;
            }
            let from = dirs.old_sounds().join(&name);
            let to = sounds_dir.join(sounds::numbered(slot, &name));
            if let Err(e) = std::fs::copy(&from, &to) {
                tracing::warn!(error = %e, slot, "soundboard: an older sound not moved in");
            }
        }
        write_built_in_sounds(&sounds_dir);
        set_aside_retired_patterns(&patterns_dir);
        write_default_patterns(&patterns_dir);
        let mut f = Self {
            sound_files: names(&sounds_dir),
            svgs: Arc::new(HashMap::new()),
            patterns_seen: Vec::new(),
            scanned: Instant::now(),
            sounds_dir,
            patterns_dir,
        };
        f.reload_patterns();
        tracing::info!(
            sounds = f.sound_files.len(),
            patterns = f.svgs.len(),
            "sounds and patterns folders read"
        );
        f
    }

    /// Looks at the folders again when it's time. True when the patterns changed (open
    /// windows showing them are to be drawn again).
    pub fn rescan(&mut self) -> bool {
        if self.scanned.elapsed() < RESCAN {
            return false;
        }
        self.scanned = Instant::now();
        self.sound_files = names(&self.sounds_dir);
        self.reload_patterns()
    }

    /// Reads the pattern files when their listing changed. True when it did.
    fn reload_patterns(&mut self) -> bool {
        let seen = listing(&self.patterns_dir);
        if seen == self.patterns_seen {
            return false;
        }
        let files: Vec<String> = seen.iter().map(|(n, ..)| n.clone()).collect();
        self.patterns_seen = seen;
        let svgs: HashMap<Pattern, Arc<Vec<u8>>> = pattern_files::files_by_pattern(&files)
            .into_iter()
            .filter_map(|(p, name)| {
                let bytes = std::fs::read(self.patterns_dir.join(&name))
                    .inspect_err(
                        |e| tracing::warn!(error = %e, file = %name, "pattern file not read"),
                    )
                    .ok()?;
                // One that can't be drawn is left out: the pattern is drawn built in.
                if render_svg(&bytes, 4, 4).is_none() {
                    tracing::warn!(file = %name, "pattern file isn't an SVG Seraphim can draw");
                    return None;
                }
                Some((p, Arc::new(bytes)))
            })
            .collect();
        self.svgs = Arc::new(svgs);
        true
    }

    /// Puts a dropped sound on button `slot` (0-based): copied in under the button's
    /// number; what that button played before moves to `replaced\`.
    pub fn put_sound(&mut self, slot: usize, from: &Path) -> std::io::Result<()> {
        let name = from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let to = self.sounds_dir.join(sounds::numbered(slot, &name));
        if from == to {
            return Ok(());
        }
        let bytes = std::fs::read(from)?;
        let aside = self.sounds_dir.join(REPLACED);
        for old in names(&self.sounds_dir)
            .into_iter()
            .filter(|f| sounds::slot_of(f) == Some(slot))
        {
            std::fs::create_dir_all(&aside)?;
            let kept = sounds::free_name(&old, |n| aside.join(n).exists())
                .ok_or_else(|| std::io::Error::other("no free name in replaced"))?;
            std::fs::rename(self.sounds_dir.join(&old), aside.join(kept))?;
        }
        seraphim_core::settings::write_atomic(&to, &bytes)?;
        self.sound_files = names(&self.sounds_dir);
        Ok(())
    }
}

/// The built-in sounds, each written when its button has no file.
fn write_built_in_sounds(dir: &Path) {
    let listed = names(dir);
    for slot in 0..sounds::BUILT_IN {
        let Some(sound) = sounds::built_in(slot) else {
            continue;
        };
        if listed.iter().any(|f| sounds::slot_of(f) == Some(slot)) {
            continue;
        }
        if let Some(wav) = sound.built_in_wav()
            && let Err(e) =
                seraphim_core::settings::write_atomic(&dir.join(sound.file_name()), &wav)
        {
            tracing::error!(error = %e, slot, "soundboard: writing a built-in sound");
        }
    }
}

/// Default files of an earlier numbering moved to `replaced\` (their numbers mean other
/// patterns now), so the current defaults are written in their place.
fn set_aside_retired_patterns(dir: &Path) {
    let aside = dir.join(REPLACED);
    for name in names(dir) {
        let content = std::fs::read_to_string(dir.join(&name)).unwrap_or_default();
        if !pattern_files::retired(&name, &content) {
            continue;
        }
        let moved = std::fs::create_dir_all(&aside).and_then(|()| {
            let kept = sounds::free_name(&name, |n| aside.join(n).exists())
                .ok_or_else(|| std::io::Error::other("no free name in replaced"))?;
            std::fs::rename(dir.join(&name), aside.join(kept))
        });
        if let Err(e) = moved {
            tracing::warn!(error = %e, file = %name, "an earlier pattern file not set aside");
        }
    }
}

/// The default pattern files, each written when its pattern has no file.
fn write_default_patterns(dir: &Path) {
    let listed = names(dir);
    let have: Vec<Pattern> = pattern_files::files_by_pattern(&listed)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    for p in pattern_files::FILE_PATTERNS {
        if have.contains(&p) {
            continue;
        }
        if let (Some(name), Some(svg)) =
            (pattern_files::file_name(p), pattern_files::default_svg(p))
            && let Err(e) = seraphim_core::settings::write_atomic(&dir.join(name), svg.as_bytes())
        {
            tracing::error!(error = %e, pattern = p.name(), "writing a default pattern file");
        }
    }
}

/// The files (not folders) in `dir`, by name.
fn names(dir: &Path) -> Vec<String> {
    listing(dir).into_iter().map(|(n, ..)| n).collect()
}

fn listing(dir: &Path) -> Listing {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Listing = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((
                e.file_name().to_string_lossy().into_owned(),
                meta.len(),
                meta.modified().ok(),
            ))
        })
        .collect();
    out.sort();
    out
}

/// An SVG drawn stretched to `w`×`h`, as top-down BGRA over black (the patterns'
/// format); `None` when it can't be read.
pub fn render_svg(svg: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let drawn = egui_extras::image::load_svg_bytes_with_size(
        svg,
        egui::SizeHint::Size {
            width: w.max(1),
            height: h.max(1),
            maintain_aspect_ratio: false,
        },
        &resvg::usvg::Options::default(),
    )
    .ok()?;
    let [dw, dh] = drawn.size;
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let d = (y * w + x) * 4;
            out[d + 3] = 255;
            if x >= dw || y >= dh {
                continue;
            }
            // Premultiplied: the colour over black as it is.
            let c = drawn.pixels[y * dw + x];
            out[d] = c.b();
            out[d + 1] = c.g();
            out[d + 2] = c.r();
        }
    }
    Some(out)
}

/// A pattern file drawn small, for its tile in the pattern window.
pub fn preview(svg: &[u8], w: u32, h: u32) -> Option<egui::ColorImage> {
    let bgra = render_svg(svg, w, h)?;
    let rgba: Vec<u8> = bgra
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0], 255])
        .collect();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        &rgba,
    ))
}
