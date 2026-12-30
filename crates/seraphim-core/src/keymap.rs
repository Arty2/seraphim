//! The global shortcuts: which keys do which action, several per action.
//!
//! Kept in a file of their own, `seraphim.keys.toml` beside `seraphim.conf.toml`, so they can be
//! copied to another PC alone. Each action is listed by name with its keys:
//!
//! ```toml
//! [shortcuts]
//! identify = ["Ctrl+Shift+I", "Ctrl+Alt+F12"]
//! clock_start = []
//! ```
//!
//! An action this version doesn't know (renamed or dropped in a later one) is ignored
//! and gone at the next save. An action left out, or whose keys can't be read, has its
//! default keys. An empty list means no keys.

use std::path::Path;

use toml::{Table, Value};

use crate::settings::Fix;
use crate::shortcut::{Key, Shortcut};

/// The shortcuts' own file, beside `seraphim.conf.toml`.
pub const FILE: &str = "seraphim.keys.toml";

/// The most keys one action can have.
pub const MAX_KEYS: usize = 3;

/// What a shortcut does: a global one works in every app, an in-app one while
/// Seraphim's window has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    ToggleWidget,
    Identify,
    FindMouse,
    /// The panic button: black out the audience screens (or all), or bring them back.
    Panic,
    /// Black out the monitor under the pointer, or bring it back.
    BlackoutHere,
    /// Start or pause the countdown on the Show panel's monitor.
    ClockStart,
    /// Reset that countdown.
    ClockReset,
    /// Clear the Show panel's screen: every section emptied and in Preview (Clear All).
    ClearScreen,
    /// In-app: the action search.
    Palette,
    /// In-app: the picture view or the table.
    SwitchView,
    /// In-app: live previews on or off.
    Previews,
    /// In-app: using screens through their previews, on or off.
    Interactive,
    /// In-app: the inspector on or off.
    Inspector,
    /// In-app: the Show panel open (on the selected monitor, or the primary) or closed.
    ShowPanel,
    /// In-app, over a monitor's tile: black it out, or bring it back.
    BlackoutTile,
    /// In-app: apply the queued changes.
    Apply,
    Undo,
    Redo,
    /// In-app: the sound output muted, or not (the audio row's Mute).
    Mute,
    /// In-app: the widget and back.
    WidgetMode,
    /// In-app: quit, asking first if something isn't saved.
    Quit,
}

impl Action {
    /// Every action, in the order Settings lists them and in which a key two of them
    /// share is kept by the first: the global ones (which every app loses) first.
    pub const ALL: [Action; 21] = [
        Action::ToggleWidget,
        Action::Identify,
        Action::FindMouse,
        Action::Panic,
        Action::BlackoutHere,
        Action::ClockStart,
        Action::ClockReset,
        Action::ClearScreen,
        Action::Palette,
        Action::SwitchView,
        Action::Previews,
        Action::Interactive,
        Action::Inspector,
        Action::ShowPanel,
        Action::BlackoutTile,
        Action::Apply,
        Action::Undo,
        Action::Redo,
        Action::Mute,
        Action::WidgetMode,
        Action::Quit,
    ];

    /// The global actions, as Settings lists them.
    pub fn globals() -> impl Iterator<Item = Action> {
        Self::ALL.into_iter().filter(|a| a.is_global())
    }

    /// The in-app actions, as Settings lists them.
    pub fn in_app() -> impl Iterator<Item = Action> {
        Self::ALL.into_iter().filter(|a| !a.is_global())
    }

    /// Whether its keys work in every app (registered with Windows), not only in
    /// Seraphim's window.
    pub fn is_global(self) -> bool {
        self < Action::Palette
    }

    /// Its name in the file.
    pub fn name(self) -> String {
        match self {
            Action::ToggleWidget => "toggle_widget".into(),
            Action::Identify => "identify".into(),
            Action::FindMouse => "find_mouse".into(),
            Action::Panic => "panic".into(),
            Action::BlackoutHere => "blackout_here".into(),
            Action::ClockStart => "clock_start".into(),
            Action::ClockReset => "clock_reset".into(),
            Action::ClearScreen => "clear_screen".into(),
            Action::Palette => "search_actions".into(),
            Action::SwitchView => "switch_view".into(),
            Action::Previews => "previews".into(),
            Action::Interactive => "interactive".into(),
            Action::Inspector => "inspector".into(),
            Action::ShowPanel => "show_panel".into(),
            Action::BlackoutTile => "blackout_tile".into(),
            Action::Apply => "apply".into(),
            Action::Undo => "undo".into(),
            Action::Redo => "redo".into(),
            Action::Mute => "mute".into(),
            Action::WidgetMode => "widget_mode".into(),
            Action::Quit => "quit".into(),
        }
    }

    /// The action a name in the file stands for, in its table.
    pub fn from_name(name: &str, global: bool) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|a| a.is_global() == global && a.name() == name)
    }

    /// Its keys out of the box.
    ///
    /// The global ones are Ctrl+Alt+Shift with a letter: browsers, Office, Teams, Zoom
    /// and OBS don't use those. The Show panel's have none, and neither has Find My
    /// Mouse (double Ctrl finds it). Ctrl+Alt alone is AltGr on
    /// many layouts, where a global Ctrl+Alt+key would take a character from every app.
    pub fn defaults(self) -> Vec<Shortcut> {
        let hyper = |c| Shortcut {
            ctrl: true,
            shift: true,
            alt: true,
            win: false,
            key: Key::Letter(c),
        };
        let ctrl = |key| Shortcut {
            ctrl: true,
            shift: false,
            alt: false,
            win: false,
            key,
        };
        match self {
            Action::ToggleWidget => vec![hyper('W')],
            Action::Identify => vec![hyper('I')],
            Action::Panic => vec![hyper('B')],
            Action::BlackoutHere => vec![hyper('K')],
            Action::FindMouse | Action::ClockStart | Action::ClockReset | Action::ClearScreen => {
                Vec::new()
            }
            Action::Palette => vec![
                ctrl(Key::Letter('K')),
                Shortcut::ctrl_shift(Key::Letter('P')),
            ],
            Action::SwitchView => vec![ctrl(Key::Letter('T'))],
            Action::Previews => vec![ctrl(Key::Letter('P'))],
            Action::Interactive => vec![ctrl(Key::Letter('I'))],
            Action::Inspector => vec![ctrl(Key::Letter('J'))],
            Action::ShowPanel => vec![ctrl(Key::Letter('B'))],
            Action::BlackoutTile => vec![Shortcut::ctrl_shift(Key::Letter('B'))],
            Action::Apply => vec![ctrl(Key::Enter)],
            Action::Undo => vec![ctrl(Key::Letter('Z'))],
            Action::Redo => vec![
                ctrl(Key::Letter('Y')),
                Shortcut::ctrl_shift(Key::Letter('Z')),
            ],
            // Beside the soundboard's Ctrl+Shift+0 (stop every sound).
            Action::Mute => vec![Shortcut {
                key: Key::Digit(0),
                ..hyper('M')
            }],
            Action::WidgetMode => vec![ctrl(Key::Letter('W'))],
            Action::Quit => vec![Shortcut::ctrl_shift(Key::Letter('W'))],
        }
    }

    /// Whether it can have no keys at all: not the widget's, the way back to the full
    /// window, nor the in-app ones without a button.
    pub fn can_be_empty(self) -> bool {
        !matches!(
            self,
            Action::ToggleWidget | Action::WidgetMode | Action::Quit
        )
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|a| *a == self).unwrap_or(0)
    }
}

/// Whether `k` is one of Seraphim's fixed keys, which `a` can't have.
///
/// They are Ctrl with a digit (the soundboard, Ctrl+Alt+digit selecting a monitor;
/// Ctrl+Shift+Alt+digit is free) and, for a global action, Ctrl+Enter (a Timer's reset).
pub fn is_fixed(k: Shortcut, a: Action) -> bool {
    if !k.ctrl || k.win {
        return false;
    }
    match k.key {
        // Ctrl+Alt+digit: in the app it selects a monitor; a global action may still
        // take it (the person's choice: Ctrl+Alt is AltGr on many layouts).
        Key::Digit(_) => !(k.alt && (k.shift || a.is_global())),
        Key::Enter => a.is_global() && !k.alt && !k.shift,
        _ => false,
    }
}

/// The keys of every action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    /// One list per action, in [`Action::ALL`]'s order.
    keys: Vec<Vec<Shortcut>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            keys: Action::ALL.iter().map(|a| a.defaults()).collect(),
        }
    }
}

/// Actions an older Seraphim had that are gone: read without a warning, and left out at
/// the next save: the Screen 1 to 5 Timer shortcuts.
const RETIRED_ACTIONS: &[&str] = &[
    "focus_timer_1",
    "focus_timer_2",
    "focus_timer_3",
    "focus_timer_4",
    "focus_timer_5",
];

/// Keys `seraphim.conf.toml` had for these up to this version, all defaults then: moved to
/// the new defaults, which other apps don't use (Ctrl+Shift+I opens a browser's
/// developer tools, Ctrl+Shift+L is Excel's filter, Ctrl+Alt+W is AltGr+W).
const OLD_DEFAULTS: [(Action, &str); 4] = [
    (Action::ToggleWidget, "Ctrl+Shift+W"),
    (Action::ToggleWidget, "Ctrl+Alt+W"),
    (Action::Identify, "Ctrl+Shift+I"),
    (Action::FindMouse, "Ctrl+Shift+L"),
];

impl Keymap {
    /// An action's keys, first the main one.
    pub fn keys(&self, a: Action) -> &[Shortcut] {
        &self.keys[a.index()]
    }

    /// An action's first key, as shown in tips and the action search.
    pub fn first(&self, a: Action) -> Option<Shortcut> {
        self.keys(a).first().copied()
    }

    /// An action's keys as text, `Ctrl+Y / Ctrl+Shift+Z`; empty for none.
    pub fn text(&self, a: Action) -> String {
        let keys: Vec<String> = self.keys(a).iter().map(ToString::to_string).collect();
        keys.join(" / ")
    }

    /// Changes an action's keys. Settings checks them first ([`Keymap::why_not`]).
    pub fn set(&mut self, a: Action, keys: Vec<Shortcut>) {
        self.keys[a.index()] = keys;
    }

    /// Every action's keys, in order.
    pub fn iter(&self) -> impl Iterator<Item = (Action, Shortcut)> + '_ {
        Action::ALL
            .into_iter()
            .zip(&self.keys)
            .flat_map(|(a, keys)| keys.iter().map(move |k| (a, *k)))
    }

    /// The action that has these keys.
    pub fn owner(&self, k: Shortcut) -> Option<Action> {
        self.iter().find(|(_, o)| *o == k).map(|(a, _)| a)
    }

    /// Why `a` can't have `k` (besides the keys it has now): it needs Ctrl, Alt or Win;
    /// it's fixed; or another action (or `a` itself) has it already.
    pub fn why_not(&self, a: Action, k: Shortcut) -> Option<Refusal> {
        if !(k.ctrl || k.alt || k.win) {
            Some(Refusal::NoModifier)
        } else if is_fixed(k, a) {
            Some(Refusal::Fixed)
        } else {
            self.owner(k).map(Refusal::Taken)
        }
    }

    /// Puts these actions' keys back to their defaults. Another action that has one of
    /// them loses it.
    pub fn reset(&mut self, actions: impl IntoIterator<Item = Action>) {
        let actions: Vec<Action> = actions.into_iter().collect();
        for &a in &actions {
            let keys = a.defaults();
            for (b, list) in Action::ALL.into_iter().zip(&mut self.keys) {
                if !actions.contains(&b) {
                    list.retain(|k| !keys.contains(k));
                }
            }
            self.keys[a.index()] = keys;
        }
    }

    /// Keeps the rules: no fixed key, no key on two actions (the first in
    /// [`Action::ALL`] keeps it), at most [`MAX_KEYS`] each. An action whose keys all
    /// went this way gets its defaults back, if they're free.
    pub fn tidy(&mut self, fixes: &mut Vec<Fix>) {
        let mut taken: Vec<Shortcut> = Vec::new();
        for a in Action::ALL {
            let before = std::mem::take(&mut self.keys[a.index()]);
            let mut kept: Vec<Shortcut> = Vec::new();
            for k in &before {
                let why = if !(k.ctrl || k.alt || k.win) {
                    Some("without Ctrl, Alt or Win")
                } else if is_fixed(*k, a) {
                    Some("one of Seraphim's fixed keys")
                } else if taken.contains(k) || kept.contains(k) {
                    Some("another action's keys")
                } else if kept.len() >= MAX_KEYS {
                    Some("one key too many")
                } else {
                    None
                };
                match why {
                    Some(why) => fixes.push(Fix::new(
                        format!("shortcuts.{}", a.name()),
                        format!("{k} was {why}; left out"),
                    )),
                    None => kept.push(*k),
                }
            }
            if kept.is_empty() && !before.is_empty() {
                kept = a
                    .defaults()
                    .into_iter()
                    .filter(|d| !taken.contains(d))
                    .collect();
            }
            taken.extend(&kept);
            self.keys[a.index()] = kept;
        }
    }

    /// Reads one table: each action's list of keys (or, as `seraphim.conf.toml` had them,
    /// one key as a string; empty for none) into `self`. Unknown actions are left out,
    /// unreadable keys too; an action with no key readable keeps its defaults.
    fn read_table(&mut self, table: &Table, global: bool, at: &str, fixes: &mut Vec<Fix>) {
        for (name, value) in table {
            let at = format!("{at}.{name}");
            let Some(a) = Action::from_name(name, global) else {
                if RETIRED_ACTIONS.contains(&name.as_str()) {
                    continue;
                }
                fixes.push(Fix::new(at, "an action this version doesn't know; ignored"));
                continue;
            };
            let texts: Vec<&str> = match value {
                Value::String(s) if s.trim().is_empty() => Vec::new(),
                Value::String(s) => vec![s.as_str()],
                Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
                _ => {
                    fixes.push(Fix::new(at, "not a list of keys; its defaults"));
                    continue;
                }
            };
            let read: Vec<Shortcut> = texts
                .iter()
                .filter_map(|t| match t.trim().parse::<Shortcut>() {
                    Ok(k) => Some(k),
                    Err(e) => {
                        fixes.push(Fix::new(at.clone(), format!("`{t}`: {e}; left out")));
                        None
                    }
                })
                .collect();
            // Listed but none readable: its defaults, as if left out.
            if read.is_empty() && !texts.is_empty() {
                continue;
            }
            self.keys[a.index()] = read;
        }
    }

    /// Reads the `[shortcuts]` section `seraphim.conf.toml` had up to this version: one key
    /// per global action. Its old defaults become the new ones.
    pub fn from_settings_section(table: &Table, fixes: &mut Vec<Fix>) -> Self {
        let mut map = Self::default();
        map.read_table(table, true, "shortcuts", fixes);
        for (a, old) in OLD_DEFAULTS {
            if old
                .parse::<Shortcut>()
                .is_ok_and(|old| map.keys(a) == [old])
            {
                map.set(a, a.defaults());
            }
        }
        map.tidy(fixes);
        map
    }

    /// Reads `seraphim.keys.toml`'s text. Fails only if it isn't TOML at all.
    ///
    /// # Errors
    ///
    /// When the text isn't TOML.
    pub fn from_toml(text: &str) -> Result<(Self, Vec<Fix>), toml::de::Error> {
        let table: Table = text.parse()?;
        let mut fixes = Vec::new();
        let mut map = Self::default();
        for (key, value) in &table {
            let global = match key.as_str() {
                "global" => true,
                "in_app" => false,
                "version" => continue,
                _ => {
                    fixes.push(Fix::new(key.clone(), "unknown key; ignored"));
                    continue;
                }
            };
            match value {
                Value::Table(t) => map.read_table(t, global, key, &mut fixes),
                _ => fixes.push(Fix::new(key.clone(), "not a table; defaults")),
            }
        }
        // A file from before the Show panel had keys: Ctrl+B, then the tile's blackout
        // default, is the Show panel's now, and the blackout moves to its new default.
        let listed = |name: &str| {
            table
                .get("in_app")
                .and_then(Value::as_table)
                .is_some_and(|t| t.contains_key(name))
        };
        let old_blackout: Shortcut = Shortcut {
            ctrl: true,
            shift: false,
            alt: false,
            win: false,
            key: Key::Letter('B'),
        };
        if !listed(&Action::ShowPanel.name()) && map.keys(Action::BlackoutTile) == [old_blackout] {
            map.set(Action::BlackoutTile, Action::BlackoutTile.defaults());
        }
        map.tidy(&mut fixes);
        Ok((map, fixes))
    }

    /// `seraphim.keys.toml`'s text: every action, with its keys.
    pub fn to_toml(&self) -> String {
        let mut table = Table::new();
        table.insert("version".into(), Value::Integer(1));
        for (name, global) in [("global", true), ("in_app", false)] {
            let mut keys = Table::new();
            for a in Action::ALL.into_iter().filter(|a| a.is_global() == global) {
                let list = self.keys(a).iter().map(|k| Value::String(k.to_string()));
                keys.insert(a.name(), Value::Array(list.collect()));
            }
            table.insert(name.into(), Value::Table(keys));
        }
        let body = toml::to_string(&table).unwrap_or_default();
        format!(
            "# Seraphim's shortcuts. Copy this file to another PC to take them along.\n\
             # Each action has a list of keys; [] is none. An action this version doesn't\n\
             # know is ignored; one left out, or whose keys can't be read, has its defaults.\n\n{body}"
        )
    }

    /// Reads the file at `path`: `Ok(None)` when it isn't there. A file that isn't TOML is
    /// moved aside to `<name>.bad`: [`LoadError::Aside`], saying so (the keys
    /// `seraphim.conf.toml` had, or the defaults, are used instead).
    ///
    /// # Errors
    ///
    /// When the file isn't TOML, or can't be read or moved aside: then it's not to be written.
    pub fn load(path: &Path) -> Result<Option<(Self, Vec<Fix>)>, LoadError> {
        use std::io::ErrorKind::{InvalidData, NotFound};
        let read = match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == NotFound => return Ok(None),
            // Not UTF-8 (saved by an ANSI editor, say): as broken as bad TOML.
            Err(e) if e.kind() == InvalidData => Err(e.to_string()),
            Err(e) => return Err(LoadError::Unreadable(e.to_string())),
        };
        read.map(Some).map_err(|e| {
            match std::fs::rename(path, crate::settings::aside_path(path, "bad")) {
                Ok(()) => LoadError::Aside(Fix::new(
                    FILE,
                    format!("not TOML ({e}); moved aside to .bad"),
                )),
                Err(e) => LoadError::Unreadable(e.to_string()),
            }
        })
    }

    /// Writes the file at `path` atomically.
    ///
    /// # Errors
    ///
    /// When it can't be written.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::settings::write_atomic(path, self.to_toml().as_bytes())
    }
}

/// Why `seraphim.keys.toml` wasn't read.
#[derive(Debug)]
pub enum LoadError {
    /// It isn't TOML, and is moved aside.
    Aside(Fix),
    /// It's still there, with what the user has in it.
    Unreadable(String),
}

/// Why an action can't have a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Neither Ctrl, Alt nor Win.
    NoModifier,
    /// One of Seraphim's fixed keys.
    Fixed,
    /// This action has it.
    Taken(Action),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (Keymap, Vec<Fix>) {
        Keymap::from_toml(text).unwrap()
    }

    fn keys(m: &Keymap, a: Action) -> Vec<String> {
        m.keys(a).iter().map(ToString::to_string).collect()
    }

    fn k(s: &str) -> Shortcut {
        s.parse().unwrap()
    }

    #[test]
    fn retired_actions_are_dropped_quietly() {
        let (back, fixes) = read("[global]\nfocus_timer_1 = [\"Ctrl+Alt+Shift+1\"]\nwobble = []\n");
        assert_eq!(fixes.len(), 1, "only the action never known: {fixes:?}");
        assert!(!back.to_toml().contains("focus_timer"));
    }

    #[test]
    fn defaults_are_tidy() {
        let mut m = Keymap::default();
        let mut fixes = Vec::new();
        m.tidy(&mut fixes);
        assert!(fixes.is_empty(), "{fixes:?}");
        assert_eq!(m, Keymap::default());
        assert_eq!(m.text(Action::Redo), "Ctrl+Y / Ctrl+Shift+Z");
    }

    #[test]
    fn round_trips_several_keys() {
        let mut m = Keymap::default();
        m.set(
            Action::Identify,
            vec![k("Ctrl+Alt+Shift+I"), k("Ctrl+Alt+F12")],
        );
        m.set(
            Action::Inspector,
            vec![k("Ctrl+Shift+J"), k("Ctrl+Alt+F11")],
        );
        m.set(Action::ClearScreen, vec![k("Ctrl+Alt+Shift+X")]);
        let (back, fixes) = read(&m.to_toml());
        assert!(fixes.is_empty(), "{fixes:?}");
        assert_eq!(back, m);
        assert!(m.to_toml().contains("clear_screen"));
        assert!(Action::ClearScreen.is_global() && Action::ClearScreen.defaults().is_empty());
        // F12 alone has no modifier: left out, so the defaults.
        let (back, fixes) = read("[in_app]\ninspector = [\"F12\"]\n");
        assert_eq!(back.keys(Action::Inspector), Action::Inspector.defaults());
        assert_eq!(fixes.len(), 1, "{fixes:?}");
    }

    #[test]
    fn unknown_actions_are_ignored_and_missing_ones_default() {
        let (m, fixes) = read(
            "version = 2\n[global]\nidentify = [\"Ctrl+Alt+F12\"]\nopen_remote = [\"Ctrl+Alt+R\"]\n[in_app]\nzoom = [\"Ctrl+Q\"]\n",
        );
        assert_eq!(keys(&m, Action::Identify), ["Ctrl+Alt+F12"]);
        assert_eq!(m.keys(Action::Panic), Action::Panic.defaults());
        assert_eq!(m.keys(Action::Undo), Action::Undo.defaults());
        assert!(fixes.iter().any(|f| f.key == "global.open_remote"));
        assert!(fixes.iter().any(|f| f.key == "in_app.zoom"));
        let saved = m.to_toml();
        assert!(!saved.contains("open_remote") && !saved.contains("zoom"));
        // A name from the other table is unknown there.
        let (m, _) = read("[in_app]\nidentify = [\"Ctrl+Alt+F12\"]\n");
        assert_eq!(m.keys(Action::Identify), Action::Identify.defaults());
    }

    #[test]
    fn unreadable_keys_give_the_defaults() {
        let (m, _) = read("[global]\npanic = [\"Ctrl+Nope\"]\nidentify = 5\n");
        assert_eq!(m.keys(Action::Panic), Action::Panic.defaults());
        assert_eq!(m.keys(Action::Identify), Action::Identify.defaults());
        // One readable among them: that one.
        let (m, _) = read("[global]\nfind_mouse = [\"Ctrl+Nope\", \"Ctrl+Alt+M\"]\n");
        assert_eq!(keys(&m, Action::FindMouse), ["Ctrl+Alt+M"]);
    }

    #[test]
    fn ctrl_b_moves_from_the_tile_blackout_to_the_show_panel() {
        // A file from before the Show panel had keys, with the old default.
        let (m, fixes) = read("[in_app]\nblackout_tile = [\"Ctrl+B\"]\ninspector = [\"Ctrl+J\"]\n");
        assert!(fixes.is_empty(), "{fixes:?}");
        assert_eq!(keys(&m, Action::ShowPanel), ["Ctrl+B"]);
        assert_eq!(keys(&m, Action::BlackoutTile), ["Ctrl+Shift+B"]);
        // Once the Show panel is in the file, Ctrl+B on the blackout is the person's.
        let (m, _) =
            read("[in_app]\nblackout_tile = [\"Ctrl+B\"]\nshow_panel = [\"Ctrl+Alt+S\"]\n");
        assert_eq!(keys(&m, Action::BlackoutTile), ["Ctrl+B"]);
        assert_eq!(keys(&m, Action::ShowPanel), ["Ctrl+Alt+S"]);
        // Another key the person gave the blackout stays.
        let (m, _) = read("[in_app]\nblackout_tile = [\"Ctrl+Alt+B\"]\n");
        assert_eq!(keys(&m, Action::BlackoutTile), ["Ctrl+Alt+B"]);
        assert_eq!(keys(&m, Action::ShowPanel), ["Ctrl+B"]);
    }

    #[test]
    fn the_action_search_has_two_keys() {
        assert_eq!(
            Keymap::default().text(Action::Palette),
            "Ctrl+K / Ctrl+Shift+P"
        );
    }

    #[test]
    fn an_empty_list_is_none() {
        let (m, _) = read("[global]\nidentify = []\n");
        assert!(m.keys(Action::Identify).is_empty());
    }

    #[test]
    fn a_key_on_two_actions_stays_with_the_first() {
        let (m, fixes) = read(
            "[global]\nfind_mouse = [\"Ctrl+Alt+1\", \"Ctrl+Alt+F1\"]\nclock_start = [\"Ctrl+Alt+1\"]\nclock_reset = [\"Ctrl+Alt+F1\"]\n",
        );
        assert_eq!(keys(&m, Action::FindMouse), ["Ctrl+Alt+1", "Ctrl+Alt+F1"]);
        assert!(
            m.keys(Action::ClockStart).is_empty() && m.keys(Action::ClockReset).is_empty(),
            "their only keys were taken"
        );
        assert!(!fixes.is_empty());
        // One whose keys were all taken gets its default back.
        let (m, _) = read("[global]\nidentify = [\"Ctrl+Alt+Shift+W\"]\n");
        assert_eq!(m.keys(Action::Identify), Action::Identify.defaults());
        // A global key wins over an in-app one, which gets its default back.
        let (m, _) = read("[global]\nidentify = [\"Ctrl+T\"]\n");
        assert_eq!(keys(&m, Action::Identify), ["Ctrl+T"]);
        assert!(
            m.keys(Action::SwitchView).is_empty(),
            "Ctrl+T was its default"
        );
    }

    #[test]
    fn fixed_keys_and_too_many_are_left_out() {
        let (m, _) = read(
            "[global]\nidentify = [\"Ctrl+5\", \"Ctrl+Enter\", \"Ctrl+Alt+F1\", \"Ctrl+Alt+F2\", \"Ctrl+Alt+F3\", \"Ctrl+Alt+F4\"]\n",
        );
        assert_eq!(
            keys(&m, Action::Identify),
            ["Ctrl+Alt+F1", "Ctrl+Alt+F2", "Ctrl+Alt+F3"]
        );
        // In the app, Ctrl+Enter can be Apply's; Ctrl+Alt+digit selects a monitor.
        assert!(!is_fixed(k("Ctrl+Enter"), Action::Apply));
        assert!(is_fixed(k("Ctrl+Alt+3"), Action::Apply));
        assert!(!is_fixed(k("Ctrl+Alt+3"), Action::ClockStart));
        assert!(is_fixed(k("Ctrl+Shift+3"), Action::ClockStart));
        assert!(!is_fixed(k("Ctrl+Shift+Alt+0"), Action::Mute));
        assert!(is_fixed(k("Ctrl+Alt+0"), Action::Mute));
    }

    #[test]
    fn reads_the_old_section_and_moves_its_defaults() {
        let mut fixes = Vec::new();
        let table: Table = "toggle_widget = \"Ctrl+Alt+W\"\nidentify = \"Ctrl+Shift+I\"\nfind_mouse = \"Ctrl+Shift+L\"\npanic = \"Ctrl+Alt+F9\"\nclock_start = \"\"\nclock_reset = \"Ctrl+Alt+R\"\n"
            .parse()
            .unwrap();
        let m = Keymap::from_settings_section(&table, &mut fixes);
        assert_eq!(keys(&m, Action::ToggleWidget), ["Ctrl+Shift+Alt+W"]);
        assert_eq!(keys(&m, Action::Identify), ["Ctrl+Shift+Alt+I"]);
        assert!(m.keys(Action::FindMouse).is_empty());
        assert_eq!(keys(&m, Action::Panic), ["Ctrl+Alt+F9"]);
        assert!(m.keys(Action::ClockStart).is_empty());
        assert_eq!(keys(&m, Action::ClockReset), ["Ctrl+Alt+R"]);
        assert!(fixes.is_empty(), "{fixes:?}");
    }

    #[test]
    fn a_reset_wins_over_a_clash() {
        let mut m = Keymap::default();
        m.set(Action::Identify, vec![k("Ctrl+Alt+F9")]);
        m.set(
            Action::ClockStart,
            vec![k("Ctrl+Alt+Shift+I"), k("Ctrl+Alt+S")],
        );
        m.reset([Action::Identify]);
        assert_eq!(m.keys(Action::Identify), Action::Identify.defaults());
        assert_eq!(keys(&m, Action::ClockStart), ["Ctrl+Alt+S"]);
        // A later action's reset wins too.
        m.set(Action::Identify, vec![k("Ctrl+K")]);
        m.reset([Action::Palette]);
        assert!(m.keys(Action::Identify).is_empty());
    }

    #[test]
    fn why_not() {
        let m = Keymap::default();
        assert_eq!(
            m.why_not(Action::Identify, k("Ctrl+T")),
            Some(Refusal::Taken(Action::SwitchView))
        );
        assert_eq!(m.why_not(Action::Undo, k("Ctrl+4")), Some(Refusal::Fixed));
        assert_eq!(m.why_not(Action::Undo, k("Ctrl+Alt+F4")), None);
    }

    #[test]
    fn names_read_back() {
        for a in Action::ALL {
            assert_eq!(Action::from_name(&a.name(), a.is_global()), Some(a));
        }
    }
}
