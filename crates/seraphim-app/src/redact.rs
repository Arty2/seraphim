//! Paths in the log without the user's name in them.
//!
//! `C:\Users\Ann\AppData\Roaming\Seraphim\seraphim.conf.toml` is logged as
//! `%APPDATA%\Seraphim\seraphim.conf.toml`: the log files end up in bug reports, so they carry
//! no user or folder names (AGENTS.md, "Logs").

use std::path::Path;

/// The environment folders replaced, most specific first.
const FOLDERS: [&str; 4] = ["LOCALAPPDATA", "APPDATA", "TEMP", "USERPROFILE"];

/// `text` with the user's own folders replaced by their `%VARIABLE%` names.
pub fn text(text: &str) -> String {
    let mut out = text.to_owned();
    for var in FOLDERS {
        if let Some(dir) = std::env::var_os(var).map(|d| d.to_string_lossy().into_owned())
            && dir.len() > 3
        {
            out = out.replace(&dir, &format!("%{var}%"));
        }
    }
    out
}

/// A path for the log.
pub fn path(p: &Path) -> String {
    text(&p.display().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn user_folders_are_replaced() {
        let Some(appdata) = std::env::var_os("APPDATA") else {
            return;
        };
        let p = std::path::Path::new(&appdata)
            .join("Seraphim")
            .join("seraphim.conf.toml");
        let shown = super::path(&p);
        assert!(shown.starts_with("%APPDATA%"), "{shown}");
        assert!(!shown.contains(&*appdata.to_string_lossy()));
    }
}
