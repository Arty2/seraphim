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
    /// The app's own folder (where `seraphim.exe` is): `sounds\` and `patterns\` go
    /// beside it, to be easy to find and switch.
    pub app: PathBuf,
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
                app: exe_dir.to_path_buf(),
                logs: root.join("logs"),
                root,
                portable: true,
            });
        }
        let root = roaming?.join("Seraphim");
        let logs = local.map_or_else(|| root.join("logs"), |l| l.join("Seraphim").join("logs"));
        Some(Self {
            root,
            app: exe_dir.to_path_buf(),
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

    /// The soundboard's sounds, numbered by button (`seraphim_core::sounds`): beside the
    /// app, or in the data folder when the app's folder can't be written to
    /// ([`Self::usable_folder`]).
    pub fn sounds(&self) -> PathBuf {
        self.usable_folder("sounds")
    }

    /// Where the user's sounds were kept before they moved beside the app.
    pub fn old_sounds(&self) -> PathBuf {
        self.root.join("sounds")
    }

    /// The patterns kept as files (`seraphim_core::pattern_files`), as [`Self::sounds`].
    pub fn patterns(&self) -> PathBuf {
        self.usable_folder("patterns")
    }

    /// Folder `name` beside the app when it's there or can be made and written to (the app
    /// unpacked anywhere); otherwise (under Program Files, say) the one in the data folder.
    pub fn usable_folder(&self, name: &str) -> PathBuf {
        let beside = self.app.join(name);
        let writable = std::fs::create_dir_all(&beside).is_ok() && {
            let probe = beside.join(".seraphim-write-check");
            let ok = std::fs::write(&probe, b"").is_ok();
            let _ = std::fs::remove_file(&probe);
            ok
        };
        if writable {
            beside
        } else {
            self.root.join(name)
        }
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
        // Sounds and patterns beside the app when its folder can be written to.
        assert_eq!(d.sounds(), tmp.join("sounds"));
        assert_eq!(d.patterns(), tmp.join("patterns"));
        assert_eq!(d.old_sounds(), tmp.join("data").join("sounds"));
        // Otherwise in the data folder.
        let blocked = DataDirs {
            app: tmp.join(PORTABLE_MARKER).join("not-a-folder"),
            ..d.clone()
        };
        assert_eq!(blocked.sounds(), tmp.join("data").join("sounds"));
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
