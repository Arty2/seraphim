//! The `assets\sounds\` and `assets\patterns\` folders beside the app
//! (`DataDirs::sounds`, `DataDirs::patterns`), shipped filled in the release zip, looked
//! at every couple of seconds, so a file put in, replaced or removed there shows at once.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, SystemTime};

use seraphim_core::pattern_files;
use seraphim_core::patterns::Pattern;
use seraphim_core::remote::picture::Picture;
use seraphim_core::sounds;

/// How often the folders are looked at again.
pub const RESCAN: Duration = Duration::from_secs(2);
/// Where a replaced file goes, inside its folder (a sound replaced by a dropped one, a
/// pattern file of an earlier numbering): kept, never deleted.
pub const REPLACED: &str = "replaced";

/// The patterns' SVG files, read in, by pattern.
pub type Svgs = Arc<HashMap<Pattern, Arc<Vec<u8>>>>;

/// A folder's files as last seen: name, size and time, to tell a change.
type Listing = Vec<(String, u64, Option<SystemTime>)>;

/// A pattern file that isn't an SVG: its name, and what its contents are instead.
pub type PatternNotes = HashMap<Pattern, (String, seraphim_core::filetype::Mismatch)>;

/// The patterns as read: their SVGs, tile previews, the files that aren't SVGs, every
/// file's name and the remote's stills.
type PatternScan = (
    Svgs,
    Vec<(Pattern, egui::ColorImage)>,
    PatternNotes,
    HashMap<Pattern, String>,
    HashMap<Pattern, Picture>,
);

/// Why a playlist in the sounds folder can't be played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistProblem {
    /// It isn't a playlist inside, or lists nothing.
    Bad(seraphim_core::playlist::PlaylistError),
    /// It couldn't be read: the system's message.
    Unread(String),
}

/// The sounds folder's playlists, read, by file name.
pub type Playlists = HashMap<String, Result<Vec<seraphim_core::playlist::Entry>, PlaylistProblem>>;

/// What the folders' worker found changed: the sound files and their playlists, and the
/// patterns (`None`: they didn't change).
type Scan = (Vec<(String, bool)>, Playlists, Option<PatternScan>);

/// The sounds and patterns folders and what was last seen in them.
#[derive(Debug)]
pub struct Folders {
    /// Where the soundboard's shipped files are (`assets\sounds\` beside the app).
    pub sounds_dir: PathBuf,
    /// Where your own sounds go (`%APPDATA%\Seraphim\assets\sounds\`); `None` when it's
    /// the same folder (the demo's).
    pub own_sounds_dir: Option<PathBuf>,
    /// Which of [`Self::sound_files`] are your own (in [`Self::own_sounds_dir`]).
    own_sounds: std::collections::HashSet<String>,
    /// Where the patterns' numbered SVG files are.
    pub patterns_dir: PathBuf,
    /// The soundboard's file names, yours in the place of the shipped ones
    /// (`seraphim_core::sounds::merged`, then `slots`).
    pub sound_files: Vec<String>,
    /// Its playlists, read by the worker (never on the UI thread: one may be on a slow
    /// share).
    pub playlists: Playlists,
    /// Counts up each time the sounds or playlists are listed again, so what's worked
    /// out from them is redone only then.
    pub sounds_revision: u64,
    /// The patterns drawn from files.
    pub svgs: Svgs,
    /// Pattern files whose contents aren't an SVG (they show black), for the Show panel.
    pub pattern_notes: PatternNotes,
    /// Each pattern's file name, by pattern (your own are named by theirs).
    pub pattern_files: HashMap<Pattern, String>,
    /// Each pattern as the remote's devices show it.
    pub stills: HashMap<Pattern, Picture>,
    /// The worker that looks at the folders ([`Self::watch`]), once started.
    scans: Option<Receiver<Scan>>,
}

impl Folders {
    /// Your own patterns, by number, in order: every one with a file, those that can't be
    /// drawn too (they show black, with why on their tile).
    pub fn extra_patterns(&self) -> Vec<u8> {
        let mut n: Vec<u8> = self
            .pattern_files
            .keys()
            .filter_map(|p| match p {
                Pattern::Extra(n) => Some(*n),
                _ => None,
            })
            .collect();
        n.sort_unstable();
        n
    }

    /// A pattern's name as the Show panel shows it: your own by its file (`07 test
    /// card`); `None` for a built-in one (named by its text id).
    pub fn extra_label(&self, p: Pattern) -> Option<String> {
        let Pattern::Extra(n) = p else {
            return None;
        };
        let name = self
            .pattern_files
            .get(&p)
            .map(|f| pattern_files::display_name(f))
            .unwrap_or_default();
        Some(if name.is_empty() {
            format!("{n:02}")
        } else {
            name
        })
    }

    /// Finds the folders: `assets\sounds\` and `assets\patterns\` beside the app, as
    /// the release zip ships them (nothing is written there). In demo mode they're the
    /// demo's own temporary copies. The patterns are read by the worker
    /// ([`Self::watch`]).
    pub fn open(dirs: &seraphim_core::paths::DataDirs) -> Self {
        let sounds_dir = dirs.sounds();
        let own_sounds_dir = Some(dirs.own_sounds()).filter(|d| *d != sounds_dir);
        let patterns_dir = dirs.patterns();
        let merged = merged_sounds(&sounds_dir, own_sounds_dir.as_deref());
        tracing::info!(sounds = merged.len(), "sounds and patterns folders set up");
        Self {
            own_sounds: merged
                .iter()
                .filter(|(_, own)| *own)
                .map(|(n, _)| n.clone())
                .collect(),
            sound_files: merged.into_iter().map(|(n, _)| n).collect(),
            own_sounds_dir,
            playlists: HashMap::new(),
            svgs: Arc::new(HashMap::new()),
            pattern_notes: HashMap::new(),
            pattern_files: HashMap::new(),
            sounds_revision: 0,
            stills: HashMap::new(),
            scans: None,
            sounds_dir,
            patterns_dir,
        }
    }

    /// Starts the worker that looks at both folders every [`RESCAN`] (at once the first
    /// time) and reads the pattern files when they change; `ctx` is woken when it finds a
    /// change. Off the UI thread: a slow drive or a large SVG never stalls the window.
    pub fn watch(&mut self, ctx: &egui::Context) {
        if self.scans.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (sounds_dir, patterns_dir) = (self.sounds_dir.clone(), self.patterns_dir.clone());
        let own_dir = self.own_sounds_dir.clone();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("folders".into())
            .spawn(move || {
                let mut sounds_seen: Option<(Listing, Listing)> = None;
                let mut patterns_seen: Option<Listing> = None;
                loop {
                    let sounds = (
                        listing(&sounds_dir),
                        own_dir.as_deref().map(listing).unwrap_or_default(),
                    );
                    let patterns = read_patterns(&patterns_dir, &mut patterns_seen);
                    if sounds_seen.as_ref() != Some(&sounds) || patterns.is_some() {
                        let files = merged_sounds(&sounds_dir, own_dir.as_deref());
                        let playlists = read_playlists(&sounds_dir, own_dir.as_deref(), &files);
                        sounds_seen = Some(sounds);
                        if tx.send((files, playlists, patterns)).is_err() {
                            return;
                        }
                        wake.request_repaint();
                    }
                    std::thread::sleep(RESCAN);
                }
            });
        match spawned {
            Ok(_) => self.scans = Some(rx),
            Err(e) => tracing::warn!(error = %e, "sounds and patterns folders not watched"),
        }
    }

    /// Takes the worker's news. The new tile previews when the patterns changed.
    pub fn take_scans(&mut self) -> Option<Vec<(Pattern, egui::ColorImage)>> {
        let mut previews = None;
        for (sounds, playlists, patterns) in self.scans.as_ref()?.try_iter().collect::<Vec<_>>() {
            self.own_sounds = sounds
                .iter()
                .filter(|(_, own)| *own)
                .map(|(n, _)| n.clone())
                .collect();
            self.sound_files = sounds.into_iter().map(|(n, _)| n).collect();
            self.playlists = playlists;
            self.sounds_revision += 1;
            if let Some((svgs, p, notes, files, stills)) = patterns {
                self.stills = stills;
                self.svgs = svgs;
                self.pattern_notes = notes;
                self.pattern_files = files;
                previews = Some(p);
            }
        }
        previews
    }

    /// Where the soundboard file `name` is: your own folder or the shipped one.
    pub fn sound_path(&self, name: &str) -> PathBuf {
        match &self.own_sounds_dir {
            Some(own) if self.own_sounds.contains(name) => own.join(name),
            _ => self.sounds_dir.join(name),
        }
    }

    /// Lists the sound folders again after a sound was put on a button
    /// ([`copy_sound`]).
    pub fn sounds_changed(&mut self) {
        let merged = merged_sounds(&self.sounds_dir, self.own_sounds_dir.as_deref());
        self.own_sounds = merged
            .iter()
            .filter(|(_, own)| *own)
            .map(|(n, _)| n.clone())
            .collect();
        self.sound_files = merged.into_iter().map(|(n, _)| n).collect();
        self.sounds_revision += 1;
    }
}

/// Copies a dropped or chosen sound or playlist onto button `slot` (0-based), under the
/// button's number (a playlist's entries made full paths). Only files: run it on a
/// worker, then [`Folders::sounds_changed`].
///
/// Into your own folder (`own`) first, where it takes the place of the shipped one;
/// where that can't be written, beside the app (`shipped`). What the button played
/// before from the same folder moves to its `replaced\`.
///
/// # Errors
///
/// When the file can't be read, or no folder can take it.
pub fn copy_sound(
    own: Option<&Path>,
    shipped: &Path,
    slot: usize,
    from: &Path,
) -> Result<(), PutError> {
    let name = from
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut bytes = std::fs::read(from).map_err(PutError::Unread)?;
    // A playlist's entries made full paths: the copy isn't where the original was.
    if seraphim_core::playlist::is_playlist(&name)
        && let Some(folder) = from.parent()
        && let Ok(entries) = seraphim_core::playlist::parse_m3u(&bytes, folder)
    {
        bytes = seraphim_core::playlist::written(&entries).into_bytes();
    }
    let numbered = sounds::numbered(slot, &name);
    let mut last = None;
    for dir in own.into_iter().chain([shipped]) {
        match put_in(dir, slot, from, &numbered, &bytes) {
            Ok(()) => return Ok(()),
            Err(e) => {
                tracing::warn!(error = %e, "soundboard: a sound folder can't be written to");
                // Your own folder still has a file for this button: one put beside the
                // app wouldn't play (yours comes first), so stop here.
                let own_has_one =
                    own == Some(dir) && names(dir).iter().any(|f| sounds::slot_of(f) == Some(slot));
                last = Some(PutError::Unwritable(e, dir.to_path_buf()));
                if own_has_one {
                    break;
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| {
        PutError::Unwritable(
            std::io::Error::other("no sounds folder"),
            shipped.to_path_buf(),
        )
    }))
}

/// Why a sound couldn't be put on a button ([`Folders::put_sound`]).
#[derive(Debug)]
pub enum PutError {
    /// The dropped or chosen file couldn't be read.
    Unread(std::io::Error),
    /// The folder couldn't be written to.
    Unwritable(std::io::Error, PathBuf),
}

/// Copies a sound (`bytes`, from `from`) into `dir` as `numbered`, for button `slot`;
/// what the button played from `dir` before moves to its `replaced\`.
fn put_in(
    dir: &Path,
    slot: usize,
    from: &Path,
    numbered: &str,
    bytes: &[u8],
) -> std::io::Result<()> {
    let to = dir.join(numbered);
    if from == to {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let mut moved = Vec::new();
    let put = move_aside(dir, slot, &mut moved)
        .and_then(|()| seraphim_core::settings::write_atomic(&to, bytes));
    if put.is_err() {
        // The button keeps what it had.
        for (was, kept) in moved {
            let _ = std::fs::rename(kept, was);
        }
    }
    put
}

/// Moves what the button `slot` plays from `dir` to its `replaced\`, and notes in `moved` what
/// went where.
fn move_aside(dir: &Path, slot: usize, moved: &mut Vec<(PathBuf, PathBuf)>) -> std::io::Result<()> {
    let aside = dir.join(REPLACED);
    for old in names(dir)
        .into_iter()
        .filter(|f| sounds::slot_of(f) == Some(slot))
    {
        std::fs::create_dir_all(&aside)?;
        let kept = sounds::free_name(&old, |n| aside.join(n).exists())
            .ok_or_else(|| std::io::Error::other("no free name in replaced"))?;
        let (was, kept) = (dir.join(&old), aside.join(kept));
        std::fs::rename(&was, &kept)?;
        moved.push((was, kept));
    }
    Ok(())
}

/// The soundboard's files: the shipped ones in `shipped`, with your own in `own` taking
/// their buttons. `(name, own)`.
fn merged_sounds(shipped: &Path, own: Option<&Path>) -> Vec<(String, bool)> {
    sounds::merged(&names(shipped), &own.map(names).unwrap_or_default())
}

/// Reads the pattern files and makes their previews, when the folder's listing differs
/// from `seen` (then updated); `None` when nothing changed. A file that can't be read is
/// tried again next time (often one still being written, or held by a scanner); one that
/// can't be drawn is left out, and its pattern shows black.
fn read_patterns(dir: &Path, seen: &mut Option<Listing>) -> Option<PatternScan> {
    let now = listing(dir);
    if seen.as_ref() == Some(&now) {
        return None;
    }
    let files: Vec<String> = now.iter().map(|(n, ..)| n.clone()).collect();
    let mut unread = false;
    let mut previews = Vec::new();
    let mut notes = PatternNotes::new();
    let by_pattern = pattern_files::files_by_pattern(&files);
    let names: HashMap<Pattern, String> = by_pattern.iter().cloned().collect();
    let svgs: HashMap<Pattern, Arc<Vec<u8>>> = by_pattern
        .into_iter()
        .filter_map(|(p, name)| {
            let bytes = std::fs::read(dir.join(&name))
                .inspect_err(|e| {
                    unread = true;
                    tracing::warn!(error = %e, file = %name, "pattern file not read");
                })
                .ok()?;
            // Its contents, not only its name: a picture or a web page named .svg isn't
            // drawn.
            if let Err(m) = seraphim_core::filetype::check(
                &bytes[..bytes.len().min(seraphim_core::filetype::HEAD_LEN)],
                seraphim_core::filetype::Kind::Drawing,
            ) {
                tracing::warn!(file = %name, ?m, "pattern file isn't an SVG");
                notes.insert(p, (name, m));
                return None;
            }
            let Some(img) = preview(&bytes, PREVIEW.0, PREVIEW.1) else {
                tracing::warn!(file = %name, "pattern file isn't an SVG Seraphim can draw");
                return None;
            };
            previews.push((p, img));
            Some((p, Arc::new(bytes)))
        })
        .collect();
    *seen = (!unread).then_some(now);
    tracing::info!(patterns = svgs.len(), "pattern files read");
    let stills = stills(&previews);
    Some((Arc::new(svgs), previews, notes, names, stills))
}

/// The patterns for the remote's devices: from the files' previews, the others as
/// Seraphim draws them.
fn stills(previews: &[(Pattern, egui::ColorImage)]) -> HashMap<Pattern, Picture> {
    let (w, h) = PREVIEW;
    let from_files = previews.iter().filter_map(|(p, img)| {
        let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        let [w, h] = img.size.map(|s| u32::try_from(s).unwrap_or(0));
        Some((*p, crate::media::still(&rgba, w, h, true)?))
    });
    let drawn = Pattern::ALL
        .into_iter()
        .filter(|p| pattern_files::file_name(*p).is_none())
        .filter_map(|p| {
            let mut px = seraphim_core::patterns::render(p, w, h);
            for c in px.chunks_exact_mut(4) {
                c.swap(0, 2);
            }
            Some((p, crate::media::still(&px, w, h, true)?))
        });
    from_files.chain(drawn).collect()
}

/// A pattern file's tile preview, pixels: about a large canvas tile's own pixels, so a
/// tile scales it down (from the nearest of its halved copies) rather than up. Smaller,
/// the Grid's fine lines were stretched into blocks.
const PREVIEW: (u32, u32) = (480, 270);

/// The playlists among the soundboard's `files`, read, each from its own folder (yours,
/// or the shipped one), its entries relative to that folder.
fn read_playlists(shipped: &Path, own: Option<&Path>, files: &[(String, bool)]) -> Playlists {
    files
        .iter()
        .filter(|(f, _)| seraphim_core::playlist::is_playlist(f))
        .map(|(f, is_own)| {
            let dir = own.filter(|_| *is_own).unwrap_or(shipped);
            let read = std::fs::read(dir.join(f))
                .map_err(|e| PlaylistProblem::Unread(e.to_string()))
                .and_then(|b| {
                    seraphim_core::playlist::parse_m3u(&b, dir).map_err(PlaylistProblem::Bad)
                });
            (f.clone(), read)
        })
        .collect()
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
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &crate::media::svg_options()).ok()?;
    let (w, h) = (w.max(1), h.max(1));
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    let (sx, sy) = (w as f32 / size.width(), h as f32 / size.height());
    // Stretched to the screen, or at its own shape in the middle (its drawing carries on
    // past its edges, as a grid's does), as the file asks.
    let transform = if seraphim_core::pattern_files::stretches(svg) {
        tiny_skia::Transform::from_scale(sx, sy)
    } else {
        let s = sx.min(sy);
        tiny_skia::Transform::from_row(
            s,
            0.0,
            0.0,
            s,
            (w as f32 - size.width() * s) / 2.0,
            (h as f32 - size.height() * s) / 2.0,
        )
    };
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    // Premultiplied RGBA over black, as top-down BGRA.
    Some(
        pixmap
            .pixels()
            .iter()
            .flat_map(|p| [p.blue(), p.green(), p.red(), 255])
            .collect(),
    )
}

/// `img` at half its size, each pixel the mean of four. None when it's too small to halve.
pub fn halved(img: &egui::ColorImage) -> Option<egui::ColorImage> {
    let [w, h] = img.size;
    let (hw, hh) = (w / 2, h / 2);
    if hw < 2 || hh < 2 {
        return None;
    }
    let mut out = Vec::with_capacity(hw * hh);
    for y in 0..hh {
        for x in 0..hw {
            let at = |dx: usize, dy: usize| img.pixels[(2 * y + dy) * w + 2 * x + dx];
            let quad = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            let mean = |c: fn(&egui::Color32) -> u8| {
                let sum: u32 = quad.iter().map(|p| u32::from(c(p))).sum();
                u8::try_from((sum + 2) / 4).unwrap_or(u8::MAX)
            };
            out.push(egui::Color32::from_rgba_premultiplied(
                mean(egui::Color32::r),
                mean(egui::Color32::g),
                mean(egui::Color32::b),
                mean(egui::Color32::a),
            ));
        }
    }
    Some(egui::ColorImage::new([hw, hh], out))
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
