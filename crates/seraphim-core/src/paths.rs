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
pub const SETTINGS_FILE: &str = "seraphim.conf.toml";

/// Where Seraphim keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDirs {
    /// Holds `seraphim.conf.toml`, `profiles\` and `images\`.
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

    /// `seraphim.conf.toml`.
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
        self.root.join("seraphim.history.toml")
    }

    /// The displays DDC/CI is turned off for ([`crate::ddc_guard`]).
    pub fn ddc_file(&self) -> PathBuf {
        self.root.join(crate::ddc_guard::FILE)
    }

    /// The soundboard's sounds, numbered by button (`seraphim_core::sounds`), in
    /// `assets\sounds\` beside the app, as the release zip has them.
    pub fn sounds(&self) -> PathBuf {
        self.app.join("assets").join("sounds")
    }

    /// Your own sounds: dropped or chosen on the soundboard, kept with your settings
    /// (`%APPDATA%\Seraphim\assets\sounds\`, or `data\assets\sounds\` when portable).
    /// For each button, one here takes the place of the shipped one ([`Self::sounds`]).
    pub fn own_sounds(&self) -> PathBuf {
        self.root.join("assets").join("sounds")
    }

    /// The patterns kept as files (`seraphim_core::pattern_files`), in
    /// `assets\patterns\` beside the app, as the release zip has them.
    pub fn patterns(&self) -> PathBuf {
        self.app.join("assets").join("patterns")
    }

    /// What each screen shows (clock, mask, pattern, blackout) and the audience marks.
    pub fn show_file(&self) -> PathBuf {
        self.root.join("seraphim.show.toml")
    }

    /// The devices that joined the remote.
    pub fn devices_file(&self) -> PathBuf {
        self.root.join("seraphim.devices.toml")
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
            roaming.join("Seraphim").join("seraphim.conf.toml")
        );
        assert_eq!(d.logs, local.join("Seraphim").join("logs"));
        // Your own sounds with your settings, in %APPDATA%.
        assert_eq!(
            d.own_sounds(),
            roaming.join("Seraphim").join("assets").join("sounds")
        );
        assert_eq!(DataDirs::resolve(&tmp, None, Some(local)), None);

        std::fs::write(tmp.join(PORTABLE_MARKER), "").unwrap();
        let d = DataDirs::resolve(&tmp, None, None).unwrap();
        assert!(d.portable);
        assert_eq!(d.profiles(), tmp.join("data").join("profiles"));
        assert_eq!(d.logs, tmp.join("data").join("logs"));
        // Sounds and patterns in `assets` beside the app, as the zip has them.
        assert_eq!(d.sounds(), tmp.join("assets").join("sounds"));
        assert_eq!(d.patterns(), tmp.join("assets").join("patterns"));
        assert_eq!(
            d.own_sounds(),
            tmp.join("data").join("assets").join("sounds")
        );
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
