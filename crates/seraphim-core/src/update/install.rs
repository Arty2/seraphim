//! Swaps a checked release's files in beside the running copy, and back.
//!
//! Seraphim's folder also holds the user's own things (`sounds\`, `patterns\`, a
//! portable `data\`, mpv), so an update replaces only the files the release zip holds.
//! Everything happens in `update\` inside that folder:
//!
//! - [`stage`] unpacks the zip into `update\next\` (and `update\next.txt` names it);
//! - [`swap`] moves each file it replaces into `update\previous\` and the new one into
//!   place, writing `update\swap.txt` first, the list of what moves; Windows lets a
//!   running exe be renamed, so this works while the old copy runs;
//! - the new copy, once it's up, calls [`confirm`]: `swap.txt` becomes
//!   `previous.txt`, which keeps the old files for [`rollback`];
//! - if it doesn't come up, [`undo`] puts every file back as it was, whatever point the
//!   swap reached (each step looks at what's there, so it can run again).

use std::io;
use std::path::{Path, PathBuf};

use super::unzip::File;
use crate::settings::write_atomic;

/// The folder inside Seraphim's folder that updates work in.
pub const DIR: &str = "update";
const NEXT: &str = "next";
const NEXT_TAG: &str = "next.txt";
const PREVIOUS: &str = "previous";
const SWAP: &str = "swap.txt";
const PREVIOUS_LIST: &str = "previous.txt";
/// Taken by whoever runs [`undo`] or [`confirm`] first: only one of them happens.
const UNDOING: &str = "undoing.txt";
/// The file every release has: a zip without it isn't one.
pub const APP_EXE: &str = "seraphim.exe";
/// The folder releases keep the checklist and the test scripts in, and what older ones
/// had beside the app instead: an update puts new files in place but removes none, so
/// [`confirm`] takes these away.
const TESTING: &str = "testing";
const MOVED_TO_TESTING: [&str; 3] = [
    "TESTING.md",
    "seraphim-demo-test.ps1",
    "seraphim-real-test.ps1",
];
const HEADER: &str = "seraphim update";
/// An undo that was begun this long ago isn't under way any more.
const UNDO_WAIT: std::time::Duration = std::time::Duration::from_mins(10);

/// Why an update couldn't be put in place.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// The zip has no `seraphim.exe` at its top.
    #[error("the zip holds no seraphim.exe")]
    NotARelease,
    /// Nothing staged, or no swap to finish or undo.
    #[error("no update staged")]
    NothingStaged,
    /// A file couldn't be written, moved or removed (Seraphim's folder read-only, a
    /// file in use).
    #[error(transparent)]
    Io(#[from] io::Error),
}

fn dir(app: &Path) -> PathBuf {
    app.join(DIR)
}

/// `rel` ("a/b.txt") under `root`.
fn under(root: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(root.to_path_buf(), |p, part| p.join(part))
}

/// Moves `from` to `to`, making `to`'s folder first.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(from, to)
}

fn remove_dir(path: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Removes a folder if it can: what's left of an update that no longer counts.
fn tidy(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
}

fn remove_file(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Writes a staged file and waits until it's on the disk: `update\next.txt`, written after
/// them all, says they're whole.
fn write_synced(path: &Path, data: &[u8]) -> io::Result<()> {
    use io::Write as _;
    let mut f = std::fs::File::create(path)?;
    f.write_all(data)?;
    f.sync_all()
}

/// Whether Seraphim's folder takes new files (an update needs it to).
pub fn writable(app: &Path) -> bool {
    let probe = dir(app).join("probe.tmp");
    let ok = std::fs::create_dir_all(dir(app)).is_ok() && std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Unpacks a checked release's `files` into `update\next\`, replacing anything staged
/// before; `tag` names it once every file is written.
pub fn stage(app: &Path, files: &[File], tag: &str, now: &str) -> Result<(), InstallError> {
    if !files.iter().any(|f| f.path.eq_ignore_ascii_case(APP_EXE)) {
        return Err(InstallError::NotARelease);
    }
    finish_undo(app, now)?;
    let next = dir(app).join(NEXT);
    remove_file(&dir(app).join(NEXT_TAG))?;
    remove_dir(&next)?;
    for f in files {
        let path = under(&next, &f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_synced(&path, &f.data)?;
    }
    write_atomic(&dir(app).join(NEXT_TAG), tag.as_bytes())?;
    Ok(())
}

/// The tag of a fully staged update, if there is one.
pub fn staged(app: &Path) -> Option<String> {
    let tag = std::fs::read_to_string(dir(app).join(NEXT_TAG)).ok()?;
    let tag = tag.trim();
    (!tag.is_empty() && dir(app).join(NEXT).is_dir()).then(|| tag.to_owned())
}

/// Every file under `root`, as relative paths ("a/b.txt"), sorted.
fn files_under(root: &Path) -> io::Result<Vec<String>> {
    fn walk(root: &Path, rel: &str, out: &mut Vec<String>) -> io::Result<()> {
        for entry in std::fs::read_dir(under(root, rel))? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_why| {
                io::Error::new(io::ErrorKind::InvalidData, "a file name isn't Unicode")
            })?;
            let path = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            if entry.file_type()?.is_dir() {
                walk(root, &path, out)?;
            } else {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, "", &mut out)?;
    out.sort();
    Ok(out)
}

/// What a swap moved: replaced files (the old one now in `previous\`) and added ones.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Journal {
    from: String,
    to: String,
    /// (replaced, path): replaced files have their old copy in `previous\`.
    files: Vec<(bool, String)>,
}

impl Journal {
    fn render(&self) -> String {
        let mut s = format!("{HEADER}\nfrom {}\nto {}\n", self.from, self.to);
        for (replaced, path) in &self.files {
            s.push_str(if *replaced { "= " } else { "+ " });
            s.push_str(path);
            s.push('\n');
        }
        s
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let from = lines.next()?.strip_prefix("from ")?.to_owned();
        let to = lines.next()?.strip_prefix("to ")?.to_owned();
        let files = lines
            .filter(|l| !l.is_empty())
            .map(|l| match l.split_at_checked(2)? {
                ("= ", p) => Some((true, p.to_owned())),
                ("+ ", p) => Some((false, p.to_owned())),
                _ => None,
            })
            .collect::<Option<_>>()?;
        Some(Self { from, to, files })
    }
}

/// Puts the staged files in place of the running copy's (`from`: its version).
///
/// What they replace is kept in `update\previous\`. Anything that fails is undone
/// before the error returns. Returns the version swapped in.
pub fn swap(app: &Path, from: &str) -> Result<String, InstallError> {
    // That drops what's staged: it's to be downloaded again.
    finish_undo(app, from)?;
    let to = staged(app).ok_or(InstallError::NothingStaged)?;
    let (next, previous) = (dir(app).join(NEXT), dir(app).join(PREVIOUS));
    // The last update's old files make way.
    remove_file(&dir(app).join(PREVIOUS_LIST))?;
    remove_dir(&previous)?;
    let files = files_under(&next)?
        .into_iter()
        .map(|p| (under(app, &p).is_file(), p))
        .collect();
    let journal = Journal {
        from: from.to_owned(),
        to: to.clone(),
        files,
    };
    // Written before anything moves, so an interrupted swap can be undone.
    write_atomic(&dir(app).join(SWAP), journal.render().as_bytes())?;
    let moved = journal.files.iter().try_for_each(|(replaced, p)| {
        if *replaced {
            move_file(&under(app, p), &under(&previous, p))?;
        }
        move_file(&under(&next, p), &under(app, p))
    });
    if let Err(e) = moved {
        let _ = undo(app);
        return Err(e.into());
    }
    Ok(to)
}

/// Puts back what a journal's swap moved, from wherever it got to.
fn put_back(app: &Path, journal: &Journal) -> io::Result<()> {
    let (next, previous) = (dir(app).join(NEXT), dir(app).join(PREVIOUS));
    for (replaced, p) in journal.files.iter().rev() {
        let (here, new, old) = (under(app, p), under(&next, p), under(&previous, p));
        if *replaced {
            if old.is_file() {
                if here.is_file() {
                    move_file(&here, &new)?;
                }
                move_file(&old, &here)?;
            }
        } else if here.is_file() && !new.is_file() {
            move_file(&here, &new)?;
        }
    }
    Ok(())
}

/// Undoes an unconfirmed swap: every file back as before it, and the staged update
/// dropped. `Ok(false)` if there was none to undo (the new copy confirmed it first).
pub fn undo(app: &Path) -> Result<bool, InstallError> {
    if !claim(app)? {
        return Ok(false);
    }
    let undoing = dir(app).join(UNDOING);
    let journal = std::fs::read_to_string(&undoing)?;
    let journal = Journal::parse(&journal).ok_or(InstallError::NothingStaged)?;
    put_back(app, &journal)?;
    remove_file(&dir(app).join(NEXT_TAG))?;
    remove_file(&undoing)?;
    // Every file is back; what's left is only tidied. A running exe moved into `next\`
    // (a rollback from inside the copy it takes out) can be renamed but not deleted: it
    // goes when the next update is staged.
    tidy(&dir(app).join(NEXT));
    tidy(&dir(app).join(PREVIOUS));
    Ok(true)
}

/// Finishes an undo that was cut short, if there is one: else the next update's would be taken
/// for it. `now` is the running version: one that's neither of the undo's was put here since,
/// and stays as it is.
fn finish_undo(app: &Path, now: &str) -> Result<(), InstallError> {
    let undoing = dir(app).join(UNDOING);
    let journal = match std::fs::read(&undoing) {
        Ok(journal) => Journal::parse(&String::from_utf8_lossy(&journal)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if journal.is_some_and(|j| [j.from, j.to].iter().any(|v| is_same_version(v, now))) {
        undo(app)?;
    } else {
        // What it had staged may be half gone.
        remove_file(&dir(app).join(NEXT_TAG))?;
        remove_file(&undoing)?;
    }
    Ok(())
}

/// `v0.4.8-beta` and `0.4.8` are: a build may only know its number.
fn is_same_version(a: &str, b: &str) -> bool {
    let number = |v: &str| {
        let v = v.trim_start_matches('v');
        v.split_once('-').map_or(v, |(number, _)| number).to_owned()
    };
    number(a) == number(b)
}

/// Whether an undo was left unfinished, and not by a copy that's still at it.
fn is_undo_left(app: &Path) -> bool {
    let written = std::fs::metadata(dir(app).join(UNDOING)).and_then(|m| m.modified());
    let age = written.ok().and_then(|at| at.elapsed().ok());
    age.is_some_and(|age| age > UNDO_WAIT)
}

/// Finishes a swap that was cut short, by a power cut say, so that old and new files don't
/// stay mixed. If the app itself wasn't swapped yet, everything goes back instead.
fn finish_swap(app: &Path) -> Result<(), InstallError> {
    let Ok(text) = std::fs::read_to_string(dir(app).join(SWAP)) else {
        return Ok(());
    };
    let Some(journal) = Journal::parse(&text) else {
        return Ok(());
    };
    let (next, previous) = (dir(app).join(NEXT), dir(app).join(PREVIOUS));
    let is_waiting = |p: &str| under(&next, p).is_file();
    if journal
        .files
        .iter()
        .any(|(_, p)| p.eq_ignore_ascii_case(APP_EXE) && is_waiting(p))
    {
        undo(app)?;
        return Ok(());
    }
    for (replaced, p) in journal.files.iter().filter(|(_, p)| is_waiting(p)) {
        let (here, old) = (under(app, p), under(&previous, p));
        if *replaced && here.is_file() && !old.is_file() {
            move_file(&here, &old)?;
        }
        move_file(&under(&next, p), &here)?;
    }
    Ok(())
}

/// Takes a waiting swap for [`undo`], so the new copy can no longer [`confirm`] it
/// (only one of them gets the journal). `Ok(false)` if it was confirmed already. An
/// undo cut short before is taken again.
pub fn claim(app: &Path) -> Result<bool, InstallError> {
    let undoing = dir(app).join(UNDOING);
    match std::fs::rename(dir(app).join(SWAP), &undoing) {
        Ok(()) => Ok(true),
        Err(_) if undoing.is_file() => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// The new copy is up: the swap stands, its old files kept for [`rollback`]. `Ok(None)`
/// if there was no swap waiting (or it was undone); else the version swapped in. `now` is the
/// running version.
pub fn confirm(app: &Path, now: &str) -> Result<Option<String>, InstallError> {
    if is_undo_left(app) && !swap_waiting(app) {
        finish_undo(app, now)?;
        return Ok(None);
    }
    finish_swap(app)?;
    let list = dir(app).join(PREVIOUS_LIST);
    match std::fs::rename(dir(app).join(SWAP), &list) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let journal = std::fs::read_to_string(&list)
        .ok()
        .and_then(|t| Journal::parse(&t));
    let to = journal.as_ref().map(|j| j.to.clone());
    // The swap stands whether or not they could be moved.
    if let Some(j) = journal {
        let _ = take_away_moved(app, j);
    }
    remove_file(&dir(app).join(NEXT_TAG))?;
    tidy(&dir(app).join(NEXT));
    Ok(to)
}

/// Moves the files the new release has in `testing\` instead into `update\previous\`,
/// listed there first as replaced ones, so [`rollback`] puts them back.
fn take_away_moved(app: &Path, mut journal: Journal) -> io::Result<()> {
    let gone: Vec<&str> = MOVED_TO_TESTING
        .into_iter()
        .filter(|name| {
            let new = format!("{TESTING}/{name}");
            journal.files.iter().any(|(_, p)| *p == new)
                && !journal.files.iter().any(|(_, p)| p == name)
                && under(app, name).is_file()
        })
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    journal
        .files
        .extend(gone.iter().map(|name| (true, (*name).to_owned())));
    write_atomic(&dir(app).join(PREVIOUS_LIST), journal.render().as_bytes())?;
    let previous = dir(app).join(PREVIOUS);
    gone.iter()
        .try_for_each(|name| move_file(&under(app, name), &under(&previous, name)))
}

/// A swap waiting for the new copy to start, if one is.
pub fn swap_waiting(app: &Path) -> bool {
    dir(app).join(SWAP).is_file()
}

/// The version a [`rollback`] would go back to, if the last update's files are kept.
pub fn previous_version(app: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir(app).join(PREVIOUS_LIST)).ok()?;
    Journal::parse(&text).map(|j| j.from)
}

/// Goes back to the version before the last update: its files in place again, the
/// update's own (the ones that replaced them, and ones it added) moved out. Returns
/// the version put back.
pub fn rollback(app: &Path) -> Result<String, InstallError> {
    let text = std::fs::read_to_string(dir(app).join(PREVIOUS_LIST))
        .map_err(|_why| InstallError::NothingStaged)?;
    let journal = Journal::parse(&text).ok_or(InstallError::NothingStaged)?;
    // As if that swap were never confirmed.
    tidy(&dir(app).join(NEXT));
    std::fs::rename(dir(app).join(PREVIOUS_LIST), dir(app).join(SWAP))?;
    undo(app)?;
    Ok(journal.from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh, empty folder for one test.
    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("seraphim-install-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file(path: &str, data: &str) -> File {
        File {
            path: path.to_owned(),
            data: data.as_bytes().to_vec(),
        }
    }

    fn read(app: &Path, rel: &str) -> Option<String> {
        std::fs::read_to_string(under(app, rel)).ok()
    }

    /// A running v1: its exe, a licence, and the user's own sound beside them.
    fn v1(name: &str) -> PathBuf {
        let app = temp(name);
        for (p, d) in [
            ("seraphim.exe", "v1 exe"),
            ("licenses/LICENSE.txt", "v1 licence"),
            ("assets/sounds/mine.wav", "the user's"),
        ] {
            std::fs::create_dir_all(under(&app, p).parent().unwrap()).unwrap();
            std::fs::write(under(&app, p), d).unwrap();
        }
        app
    }

    fn v2() -> Vec<File> {
        vec![
            file("seraphim.exe", "v2 exe"),
            file("licenses/LICENSE.txt", "v2 licence"),
            file("TESTING.md", "v2 only"),
        ]
    }

    #[test]
    fn a_zip_without_the_app_is_not_staged() {
        let app = v1("not-a-release");
        let r = stage(&app, &[file("README.txt", "hi")], "v2", "v1");
        assert!(matches!(r, Err(InstallError::NotARelease)));
        assert_eq!(staged(&app), None);
        assert!(matches!(swap(&app, "v1"), Err(InstallError::NothingStaged)));
    }

    #[test]
    fn swap_then_confirm_keeps_the_old_files_for_rollback() {
        let app = v1("swap");
        assert!(writable(&app));
        stage(&app, &v2(), "v2", "v1").unwrap();
        assert_eq!(staged(&app).as_deref(), Some("v2"));
        assert_eq!(swap(&app, "v1").unwrap(), "v2");
        assert!(swap_waiting(&app));
        assert_eq!(read(&app, "seraphim.exe").as_deref(), Some("v2 exe"));
        assert_eq!(read(&app, "TESTING.md").as_deref(), Some("v2 only"));
        assert_eq!(
            read(&app, "assets/sounds/mine.wav").as_deref(),
            Some("the user's")
        );
        assert_eq!(confirm(&app, "v2").unwrap().as_deref(), Some("v2"));
        assert!(!swap_waiting(&app));
        assert!(!undo(&app).unwrap(), "confirmed: nothing to undo");
        assert_eq!(previous_version(&app).as_deref(), Some("v1"));
        assert_eq!(staged(&app), None);

        // Rolled back: v1's files again, v2's own file gone, the user's untouched.
        assert_eq!(rollback(&app).unwrap(), "v1");
        assert_eq!(read(&app, "seraphim.exe").as_deref(), Some("v1 exe"));
        assert_eq!(
            read(&app, "licenses/LICENSE.txt").as_deref(),
            Some("v1 licence")
        );
        assert_eq!(read(&app, "TESTING.md"), None);
        assert_eq!(
            read(&app, "assets/sounds/mine.wav").as_deref(),
            Some("the user's")
        );
        assert_eq!(previous_version(&app), None);
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn an_unconfirmed_swap_is_undone() {
        let app = v1("undo");
        stage(&app, &v2(), "v2", "v1").unwrap();
        swap(&app, "v1").unwrap();
        assert!(undo(&app).unwrap());
        assert_eq!(
            confirm(&app, "v2").unwrap(),
            None,
            "undone: nothing to confirm"
        );
        assert_eq!(read(&app, "seraphim.exe").as_deref(), Some("v1 exe"));
        assert_eq!(
            read(&app, "licenses/LICENSE.txt").as_deref(),
            Some("v1 licence")
        );
        assert_eq!(read(&app, "TESTING.md"), None);
        assert_eq!(staged(&app), None);
        assert_eq!(previous_version(&app), None);
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn a_swap_cut_short_is_undone_from_where_it_stopped() {
        let app = v1("cut-short");
        stage(&app, &v2(), "v2", "v1").unwrap();
        swap(&app, "v1").unwrap();
        // As if it stopped with only the licence moved.
        let (next, previous) = (dir(&app).join(NEXT), dir(&app).join(PREVIOUS));
        for p in ["seraphim.exe", "TESTING.md"] {
            move_file(&under(&app, p), &under(&next, p)).unwrap();
        }
        move_file(
            &under(&previous, "seraphim.exe"),
            &under(&app, "seraphim.exe"),
        )
        .unwrap();
        assert_eq!(
            read(&app, "licenses/LICENSE.txt").as_deref(),
            Some("v2 licence")
        );
        assert!(undo(&app).unwrap());
        assert_eq!(read(&app, "seraphim.exe").as_deref(), Some("v1 exe"));
        assert_eq!(
            read(&app, "licenses/LICENSE.txt").as_deref(),
            Some("v1 licence")
        );
        assert_eq!(read(&app, "TESTING.md"), None);
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn files_that_moved_to_testing_leave_the_top_and_come_back() {
        let app = v1("moved");
        std::fs::write(app.join("TESTING.md"), "v1 list").unwrap();
        // Not in this release's folder: left alone.
        std::fs::write(app.join("seraphim-real-test.ps1"), "v1 script").unwrap();
        let v2 = [
            file("seraphim.exe", "v2 exe"),
            file("testing/TESTING.md", "v2 list"),
        ];
        stage(&app, &v2, "v2", "v1").unwrap();
        swap(&app, "v1").unwrap();
        assert_eq!(read(&app, "TESTING.md").as_deref(), Some("v1 list"));
        assert_eq!(confirm(&app, "v2").unwrap().as_deref(), Some("v2"));
        assert_eq!(read(&app, "TESTING.md"), None);
        assert_eq!(read(&app, "testing/TESTING.md").as_deref(), Some("v2 list"));
        assert!(read(&app, "seraphim-real-test.ps1").is_some());
        assert_eq!(rollback(&app).unwrap(), "v1");
        assert_eq!(read(&app, "TESTING.md").as_deref(), Some("v1 list"));
        assert_eq!(read(&app, "testing/TESTING.md"), None);
        assert_eq!(read(&app, "seraphim.exe").as_deref(), Some("v1 exe"));
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn a_swap_cut_short_is_finished_or_undone_at_the_next_start() {
        for is_app_new in [false, true] {
            let app = v1(if is_app_new { "finish" } else { "go-back" });
            stage(&app, &v2(), "v2", "v1").unwrap();
            swap(&app, "v1").unwrap();
            // As if the power went before these were moved.
            let (next, previous) = (dir(&app).join(NEXT), dir(&app).join(PREVIOUS));
            let exe = (!is_app_new).then_some(APP_EXE);
            for p in exe.into_iter().chain(["licenses/LICENSE.txt"]) {
                move_file(&under(&app, p), &under(&next, p)).unwrap();
                move_file(&under(&previous, p), &under(&app, p)).unwrap();
            }
            let (tag, now) = if is_app_new {
                (Some("v2"), "v2")
            } else {
                (None, "v1")
            };
            assert_eq!(confirm(&app, "v2").unwrap().as_deref(), tag);
            for (p, what) in [(APP_EXE, "exe"), ("licenses/LICENSE.txt", "licence")] {
                assert_eq!(read(&app, p), Some(format!("{now} {what}")));
            }
            if is_app_new {
                assert_eq!(rollback(&app).unwrap(), "v1");
                let licence = read(&app, "licenses/LICENSE.txt");
                assert_eq!(licence.as_deref(), Some("v1 licence"));
            }
            let _ = std::fs::remove_dir_all(app);
        }
    }

    #[test]
    fn an_undo_cut_short_doesnt_undo_the_next_update() {
        let app = v1("undo-left");
        stage(&app, &v2(), "v2", "v1").unwrap();
        swap(&app, "v1").unwrap();
        assert!(claim(&app).unwrap());
        // Nothing was put back yet, and it's tried again.
        stage(&app, &v2(), "v2", "v1").unwrap();
        assert_eq!(read(&app, APP_EXE).as_deref(), Some("v1 exe"));
        swap(&app, "v1").unwrap();
        assert_eq!(confirm(&app, "v2").unwrap().as_deref(), Some("v2"));
        assert!(!undo(&app).unwrap());
        assert_eq!(read(&app, APP_EXE).as_deref(), Some("v2 exe"));
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn a_left_undo_is_finished_at_the_next_start() {
        let app = v1("undo-at-start");
        stage(&app, &v2(), "v2", "v1").unwrap();
        swap(&app, "v1").unwrap();
        assert!(claim(&app).unwrap());
        // The copy that claimed it may still be at it.
        assert_eq!(confirm(&app, "v2").unwrap(), None);
        assert_eq!(read(&app, APP_EXE).as_deref(), Some("v2 exe"));
        let left = std::fs::File::options()
            .write(true)
            .open(dir(&app).join(UNDOING))
            .unwrap();
        let long_ago = std::time::SystemTime::now() - 2 * UNDO_WAIT;
        left.set_modified(long_ago).unwrap();
        drop(left);
        assert_eq!(confirm(&app, "v2").unwrap(), None);
        assert_eq!(read(&app, APP_EXE).as_deref(), Some("v1 exe"));
        assert!(!dir(&app).join(UNDOING).exists());
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn a_left_undo_of_another_version_or_unreadable_is_dropped() {
        for is_damaged in [false, true] {
            let app = v1(if is_damaged { "damaged" } else { "repaired" });
            stage(&app, &v2(), "v2", "v1").unwrap();
            swap(&app, "v1").unwrap();
            assert!(claim(&app).unwrap());
            if is_damaged {
                std::fs::write(dir(&app).join(UNDOING), "").unwrap();
            }
            // Unzipped over it by hand.
            std::fs::write(app.join(APP_EXE), "v3 exe").unwrap();
            stage(&app, &v2(), "v4", "v3").unwrap();
            assert_eq!(read(&app, APP_EXE).as_deref(), Some("v3 exe"));
            swap(&app, "v3").unwrap();
            assert_eq!(confirm(&app, "v4").unwrap().as_deref(), Some("v4"));
            let _ = std::fs::remove_dir_all(app);
        }
        assert!(is_same_version("v0.4.8-beta", "0.4.8"));
        assert!(!is_same_version("v0.4.8", "v0.4.9"));
    }

    #[test]
    fn a_claimed_swap_cant_be_confirmed() {
        let app = v1("claim");
        stage(&app, &v2(), "v2", "v1").unwrap();
        swap(&app, "v1").unwrap();
        assert!(claim(&app).unwrap());
        assert_eq!(
            confirm(&app, "v2").unwrap(),
            None,
            "the new copy came too late"
        );
        assert!(undo(&app).unwrap(), "the claimed undo carries on");
        assert_eq!(read(&app, "seraphim.exe").as_deref(), Some("v1 exe"));
        assert!(!claim(&app).unwrap(), "nothing left to claim");
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn the_journal_reads_back() {
        let j = Journal {
            from: "0.4.8".into(),
            to: "v0.4.9".into(),
            files: vec![(true, "seraphim.exe".into()), (false, "a b/c.txt".into())],
        };
        assert_eq!(Journal::parse(&j.render()), Some(j));
        assert_eq!(Journal::parse("something else"), None);
    }
}
