//! What the window menu on a tile preview can do to another app's window, and each app's
//! preferred action: the one a double-click runs, remembered per app.
//!
//! The actions are Windows' own (front, back, minimize, maximize, restore, close) and
//! keystrokes sent to the window, for apps that go full screen with a key (F11 in a
//! browser, Shift+F5 in PowerPoint, Ctrl+L in Acrobat). Nothing here talks to Windows:
//! `seraphim-win::winlist` carries them out.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::shortcut::{Shortcut, ShortcutError};

/// Keystrokes every app's menu offers, before the user's own: full screen in browsers
/// and most players (F11), slide show from the current slide in PowerPoint (Shift+F5),
/// full screen in Acrobat (Ctrl+L).
pub const BUILT_IN_KEYS: [&str; 3] = ["F11", "Shift+F5", "Ctrl+L"];

/// What a double-click on a window does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preferred {
    /// Maximize, or restore when it's maximized: Windows' own, for any app.
    #[default]
    MaximizeRestore,
    /// Send this keystroke to it.
    Keys(Shortcut),
}

impl fmt::Display for Preferred {
    /// As stored: `maximize`, or the keystroke (`Shift+F5`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Preferred::MaximizeRestore => f.write_str("maximize"),
            Preferred::Keys(k) => write!(f, "{k}"),
        }
    }
}

impl FromStr for Preferred {
    type Err = ShortcutError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.trim().eq_ignore_ascii_case("maximize") {
            Ok(Preferred::MaximizeRestore)
        } else {
            Shortcut::keystroke(s).map(Preferred::Keys)
        }
    }
}

/// Settings → Shortcuts → Window Menu, and what each app prefers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WindowActions {
    /// The preferred action per app, by executable file name in lower case
    /// (`powerpnt.exe`). Apps not here use [`Preferred::MaximizeRestore`].
    pub apps: BTreeMap<String, Preferred>,
    /// The user's own keystrokes, after [`BUILT_IN_KEYS`], as typed
    /// (`"F9, Ctrl+Alt+P"`); ones that don't parse are left out of the menu.
    pub custom: String,
    /// Also run a window's preferred action when it's sent to another monitor (dragged
    /// onto another tile): PowerPoint starts its slide show where it lands.
    pub run_on_send: bool,
}

impl WindowActions {
    /// What a double-click on `exe`'s window does.
    pub fn preferred(&self, exe: &str) -> Preferred {
        self.apps
            .get(&exe.to_ascii_lowercase())
            .copied()
            .unwrap_or_default()
    }

    /// Remembers `exe`'s preferred action; Maximize / Restore, the default, isn't stored.
    pub fn set_preferred(&mut self, exe: &str, action: Preferred) {
        let exe = exe.to_ascii_lowercase();
        if exe.is_empty() {
            return;
        }
        match action {
            Preferred::MaximizeRestore => {
                self.apps.remove(&exe);
            }
            keys @ Preferred::Keys(_) => {
                self.apps.insert(exe, keys);
            }
        }
    }

    /// The keystrokes the menu offers: the built-in ones, then the user's own, each once.
    pub fn keystrokes(&self) -> Vec<Shortcut> {
        let mut out: Vec<Shortcut> = Vec::with_capacity(BUILT_IN_KEYS.len() + 4);
        let typed = self.custom.split([',', ';']).map(str::trim);
        for k in BUILT_IN_KEYS
            .into_iter()
            .chain(typed)
            .filter_map(|s| Shortcut::keystroke(s).ok())
        {
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out
    }

    /// The user's keystrokes that don't parse, to point out in Settings.
    pub fn bad_custom(&self) -> Vec<String> {
        self.custom
            .split([',', ';'])
            .map(str::trim)
            .filter(|s| !s.is_empty() && Shortcut::keystroke(s).is_err())
            .map(str::to_owned)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_round_trips() {
        for s in ["maximize", "F11", "Shift+F5", "Ctrl+L"] {
            let p: Preferred = s.parse().unwrap();
            assert_eq!(p.to_string(), s);
        }
        "Hyper+X".parse::<Preferred>().unwrap_err();
    }

    #[test]
    fn remembered_per_app_case_blind() {
        let mut a = WindowActions::default();
        assert_eq!(a.preferred("POWERPNT.EXE"), Preferred::MaximizeRestore);
        let f5 = Preferred::Keys(Shortcut::keystroke("Shift+F5").unwrap());
        a.set_preferred("POWERPNT.EXE", f5);
        assert_eq!(a.preferred("powerpnt.exe"), f5);
        assert_eq!(a.preferred("chrome.exe"), Preferred::MaximizeRestore);
        // Back to the default: forgotten, not stored.
        a.set_preferred("PowerPnt.exe", Preferred::MaximizeRestore);
        assert!(a.apps.is_empty());
    }

    #[test]
    fn keystrokes_built_in_then_custom_once_each() {
        let a = WindowActions {
            custom: "F9, shift+f5 ; nonsense+key, Ctrl+Alt+P".into(),
            ..Default::default()
        };
        let names: Vec<String> = a.keystrokes().iter().map(ToString::to_string).collect();
        assert_eq!(names, ["F11", "Shift+F5", "Ctrl+L", "F9", "Ctrl+Alt+P"]);
        assert_eq!(a.bad_custom(), ["nonsense+key"]);
    }
}
