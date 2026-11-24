//! Where Seraphim keeps its files (PLAN.md §11.3).
//!
//! - Normal: settings and profiles in `%APPDATA%\Seraphim`, logs in
//!   `%LOCALAPPDATA%\Seraphim\logs`.
//! - Portable: if a file named `portable` sits next to `seraphim.exe`, everything goes in a
//!   `data\` folder beside the exe instead.

use std::path::{Path, PathBuf};

/// Name of the marker file that switches on portable mode.
pub const PORTABLE_MARKER: &str = "portable";
/// Name of the settings file.
pub const SETTINGS_FILE: &str = "seraphim.conf";

/// Where Seraphim keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDirs {
    /// Holds `seraphim.conf`, `profiles\` and `images\`.
    pub root: PathBuf,
    /// Rolling log files.
    pub logs: PathBuf,
    pub portable: bool,
}

impl DataDirs {
    /// Works out the data folders.
    ///
    /// `exe_dir` is the folder holding the executable; `roaming` and `local` are the
    /// per-user application-data folders (`%APPDATA%` and `%LOCALAPPDATA%` on Windows).
    /// Returns `None` only if portable mode is off and the user folders are unknown.
    pub fn resolve(exe_dir: &Path, roaming: Option<&Path>, local: Option<&Path>) -> Option<Self> {
        if exe_dir.join(PORTABLE_MARKER).is_file() {
            let root = exe_dir.join("data");
            return Some(Self {
                logs: root.join("logs"),
                root,
                portable: true,
            });
        }
        let root = roaming?.join("Seraphim");
        let logs = local.map_or_else(|| root.join("logs"), |l| l.join("Seraphim").join("logs"));
        Some(Self {
            root,
            logs,
            portable: false,
        })
    }

    /// `seraphim.conf`.
    pub fn settings_file(&self) -> PathBuf {
        self.root.join(SETTINGS_FILE)
    }

    /// The `profiles\` folder.
    pub fn profiles(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// The `images\` folder (test pattern pictures).
    pub fn images(&self) -> PathBuf {
        self.root.join("images")
    }

    /// Applied changes kept for Undo.
    pub fn history_file(&self) -> PathBuf {
        self.root.join("history.json")
    }

    /// The soundboard's sounds: the built-in ones (written on first use) and the user's.
    pub fn sounds(&self) -> PathBuf {
        self.root.join("sounds")
    }

    /// What each screen shows (clock, mask, pattern, blackout) and the audience marks.
    pub fn show_file(&self) -> PathBuf {
        self.root.join("show.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_and_portable() {
        let tmp = std::env::temp_dir().join(format!("seraphim-paths-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let roaming = Path::new("/r");
        let local = Path::new("/l");

        let d = DataDirs::resolve(&tmp, Some(roaming), Some(local)).unwrap();
        assert!(!d.portable);
        assert_eq!(
            d.settings_file(),
            roaming.join("Seraphim").join("seraphim.conf")
        );
        assert_eq!(d.logs, local.join("Seraphim").join("logs"));
        assert_eq!(DataDirs::resolve(&tmp, None, Some(local)), None);

        std::fs::write(tmp.join(PORTABLE_MARKER), "").unwrap();
        let d = DataDirs::resolve(&tmp, None, None).unwrap();
        assert!(d.portable);
        assert_eq!(d.profiles(), tmp.join("data").join("profiles"));
        assert_eq!(d.logs, tmp.join("data").join("logs"));
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
