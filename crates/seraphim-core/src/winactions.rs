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

use crate::model::IRect;
use crate::shortcut::{Shortcut, ShortcutError};

/// Keystrokes every app's menu offers, before the user's own.
///
/// Full screen in browsers and most players (F11). Others (Shift+F5 in PowerPoint,
/// Ctrl+L in Acrobat) show only for the app that has them ([`PRESETS`], or Settings).
pub const BUILT_IN_KEYS: [&str; 1] = ["F11"];

/// Apps whose full-screen or presenting keystroke is known.
///
/// Executable, its keystroke, and what the app is. They're what [`WindowActions::default`] starts with; Settings →
/// Canvas → Window Menu edits the list and can put these back.
pub const PRESETS: [(&str, &str, &str); 18] = [
    ("acrord32.exe", "Ctrl+L", "Adobe Acrobat Reader"),
    ("chrome.exe", "F11", "Google Chrome"),
    ("deckcraft.exe", "F5", "ArtCraft DeckCraft"),
    ("desktopeditors.exe", "Ctrl+F5", "ONLYOFFICE (Presentation)"),
    ("firefox.exe", "F11", "Mozilla Firefox"),
    ("i_view32.exe", "Enter", "IrfanView (32-bit)"),
    ("i_view64.exe", "Enter", "IrfanView"),
    (
        "microsoft.media.player.exe",
        "F11",
        "Windows 11 Media Player",
    ),
    (
        "microsoft.photos.exe",
        "F11",
        "Windows Photos (earlier Windows 11)",
    ),
    ("mpv.exe", "F", "mpv"),
    ("msedge.exe", "F11", "Microsoft Edge"),
    ("pdfcraft.exe", "Ctrl+L", "ArtCraft PdfCraft"),
    ("photos.exe", "F11", "Windows 11 Photos"),
    ("powerpnt.exe", "Shift+F5", "Microsoft PowerPoint"),
    ("soffice.bin", "Ctrl+Shift+J", "LibreOffice (Writer/Calc)"),
    ("sumatrapdf.exe", "Ctrl+L", "SumatraPDF"),
    ("vivaldi.exe", "F11", "Vivaldi"),
    ("vlc.exe", "F", "VLC Media Player"),
];

/// What a preset app is (`"Microsoft PowerPoint"`), for Settings; `None` for others.
pub fn preset_note(exe: &str) -> Option<&'static str> {
    PRESETS
        .iter()
        .find(|(e, _, _)| e.eq_ignore_ascii_case(exe))
        .map(|(_, _, note)| *note)
}

/// The [`PRESETS`] as preferred actions.
pub fn preset_apps() -> BTreeMap<String, Preferred> {
    PRESETS
        .iter()
        .filter_map(|(exe, keys, _)| {
            Shortcut::keystroke(keys)
                .ok()
                .map(|k| ((*exe).to_owned(), Preferred::Keys(k)))
        })
        .collect()
}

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

/// Settings → Canvas → Window Menu, and what each app prefers.
#[derive(Debug, Clone, PartialEq)]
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

impl Default for WindowActions {
    /// The [`PRESETS`], no keystrokes of the user's own, nothing run on send.
    fn default() -> Self {
        Self {
            apps: preset_apps(),
            custom: String::new(),
            run_on_send: false,
        }
    }
}

impl WindowActions {
    /// Adds the [`PRESETS`] for apps not already in the list, keeping the user's own.
    pub fn add_presets(&mut self) {
        for (exe, p) in preset_apps() {
            self.apps.entry(exe).or_insert(p);
        }
    }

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

    /// The keystrokes the menu offers for `exe`'s window: its own preferred one first,
    /// then the built-in ones, then the user's own, each once.
    pub fn keystrokes(&self, exe: &str) -> Vec<Shortcut> {
        let mut out: Vec<Shortcut> = Vec::with_capacity(BUILT_IN_KEYS.len() + 5);
        if let Preferred::Keys(k) = self.preferred(exe) {
            out.push(k);
        }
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

/// Whether a window that went full screen should be kept behind Seraphim.
///
/// Yes when it's on the screen Seraphim's window is on (by the middle of each) and
/// Seraphim isn't maximized there (behind a maximized Seraphim it couldn't be seen).
pub fn keep_behind(screens: &[IRect], window: &IRect, seraphim: &IRect, maximized: bool) -> bool {
    let middle = |r: &IRect| (r.x + r.w / 2, r.y + r.h / 2);
    let (wx, wy) = middle(window);
    let (sx, sy) = middle(seraphim);
    !maximized
        && screens
            .iter()
            .any(|s| s.contains(wx, wy) && s.contains(sx, sy))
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
    fn presets_all_parse_and_are_lower_case() {
        let apps = preset_apps();
        assert_eq!(apps.len(), PRESETS.len());
        assert!(apps.keys().all(|e| *e == e.to_ascii_lowercase()));
        let a = WindowActions::default();
        assert_eq!(a.preferred("POWERPNT.EXE").to_string(), "Shift+F5");
        assert_eq!(a.preferred("mpv.exe").to_string(), "F");
        assert_eq!(preset_note("VLC.exe"), Some("VLC Media Player"));
    }

    #[test]
    fn add_presets_keeps_the_users_choice() {
        let mut a = WindowActions {
            apps: BTreeMap::new(),
            ..Default::default()
        };
        a.set_preferred(
            "chrome.exe",
            Preferred::Keys(Shortcut::keystroke("F9").unwrap()),
        );
        a.add_presets();
        assert_eq!(a.preferred("chrome.exe").to_string(), "F9");
        assert_eq!(a.preferred("firefox.exe").to_string(), "F11");
    }

    #[test]
    fn remembered_per_app_case_blind() {
        let mut a = WindowActions {
            apps: BTreeMap::new(),
            ..Default::default()
        };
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
        let names: Vec<String> = a
            .keystrokes("unknown.exe")
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(names, ["F11", "F9", "Shift+F5", "Ctrl+Alt+P"]);
        // An app's own keystroke comes first.
        let names: Vec<String> = a
            .keystrokes("mpv.exe")
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(names[0], "F");
        // A preset's keystroke only for its app.
        let names: Vec<String> = WindowActions::default()
            .keystrokes("acrord32.exe")
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(names, ["Ctrl+L", "F11"]);
        assert_eq!(a.bad_custom(), ["nonsense+key"]);
    }

    #[test]
    fn only_a_window_on_seraphims_screen_is_kept_behind() {
        let left = IRect::new(0, 0, 1920, 1080);
        let right = IRect::new(1920, 0, 2560, 1440);
        let screens = [left, right];
        let seraphim = IRect::new(200, 100, 1200, 800);
        assert!(keep_behind(&screens, &left, &seraphim, false));
        assert!(
            !keep_behind(&screens, &right, &seraphim, false),
            "another screen"
        );
        assert!(
            !keep_behind(&screens, &left, &seraphim, true),
            "Seraphim maximized: the window stays in front"
        );
        // By the middle: a window mostly on the right screen isn't on Seraphim's.
        let spilling = IRect::new(1500, 0, 1500, 1000);
        assert!(!keep_behind(&screens, &spilling, &seraphim, false));
    }
}
