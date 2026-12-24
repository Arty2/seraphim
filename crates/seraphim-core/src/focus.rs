//! The Show panel's focus: the section its keys act on, moved by the pointer and by
//! `seraphim-cli focus`, whichever came last.
//!
//! A pointer at rest doesn't take back a focus the command moved; leaving the section
//! doesn't end one either. A focus the pointer made goes when it leaves.

use serde::{Deserialize, Serialize};

use crate::show::Section;

/// A focus passing over sections on its way is told only once it rests this long, ms.
const RESTS_MS: u64 = 150;

/// Where `focus` moves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusTo {
    Section(Section),
    /// The section below; from the last, or from none, the first.
    Next,
    /// The section above; from the first, or from none, the last.
    Back,
    /// None has it.
    Off,
}

/// Which section has the focus.
#[derive(Debug, Clone, Default)]
pub struct Focus {
    /// The screen the panel works on, while it's open.
    panel: Option<String>,
    section: Option<Section>,
    /// The command moved it here: it stays until the pointer enters another section.
    by_command: bool,
    /// The section the pointer was last seen in.
    pointer: Option<Section>,
    /// Counts the command's moves, for the panel to scroll there once.
    moves: u64,
    /// Since when, and what was told before, for a focus on its way.
    since_ms: u64,
    told: Option<Section>,
}

impl Focus {
    /// The section with the focus on screen `gdi`, as the panel shows it.
    pub fn on(&self, gdi: &str) -> Option<Section> {
        self.section.filter(|_| self.panel.as_deref() == Some(gdi))
    }

    /// The panel's screen and the section with the focus.
    pub fn now(&self) -> Option<(&str, Section)> {
        Some((self.panel.as_deref()?, self.section?))
    }

    /// Whether the panel's keys come before the main window's own (Ctrl+Enter is Apply
    /// there): only with the pointer in the sections, not for a focus the command moved
    /// while the person works elsewhere.
    pub fn takes_keys(&self) -> bool {
        self.pointer.is_some() && self.now().is_some()
    }

    /// The section to tell scripts at `now_ms`: a moment's rest counts, passing doesn't.
    pub fn told(&self, now_ms: u64) -> Option<Section> {
        let rests = self.by_command || now_ms.saturating_sub(self.since_ms) >= RESTS_MS;
        if rests { self.section } else { self.told }
    }

    /// Changes at each [`Self::go`] to a section.
    pub fn moves(&self) -> u64 {
        self.moves
    }

    /// The screen the open panel works on (its display name), or none. On another screen
    /// the section under the pointer keeps the focus; the command's was for the one before.
    pub fn panel(&mut self, gdi: Option<&str>) {
        if self.panel.as_deref() == gdi {
            return;
        }
        let closed = self.panel.is_none() || gdi.is_none();
        self.panel = gdi.map(str::to_owned);
        if closed || self.by_command {
            let pointer = self.pointer.filter(|_| !closed);
            *self = Self {
                panel: self.panel.take(),
                pointer,
                section: pointer,
                moves: self.moves,
                ..Self::default()
            };
        }
    }

    /// Whether the pointer in section `over` of the panel's screen would change
    /// anything ([`Self::pointer`]).
    pub fn is_new(&self, over: Option<Section>) -> bool {
        self.pointer != over
    }

    /// The pointer moved (or the panel scrolled under it, by the person): it's in section
    /// `over` now. Not to be called for one at rest.
    pub fn pointer(&mut self, over: Option<Section>, now_ms: u64) {
        if !self.is_new(over) || self.panel.is_none() {
            return;
        }
        self.pointer = over;
        if over.is_some() || !self.by_command {
            self.set(over, now_ms);
            self.by_command = false;
        }
    }

    /// The command moves it.
    pub fn go(&mut self, to: FocusTo, now_ms: u64) {
        let step = |by: usize, first: usize| {
            let all = Section::ALL;
            let at = self
                .section
                .and_then(|s| all.iter().position(|x| *x == s))
                .map_or(first, |i| (i + by) % all.len());
            all[at]
        };
        let to = match to {
            FocusTo::Section(s) => Some(s),
            FocusTo::Next => Some(step(1, 0)),
            FocusTo::Back => Some(step(Section::ALL.len() - 1, Section::ALL.len() - 1)),
            FocusTo::Off => None,
        };
        self.set(to, now_ms);
        self.by_command = to.is_some();
        if to.is_none() {
            // Off is told at once, as a section the command moves it to is.
            self.told = None;
        }
        self.moves += u64::from(to.is_some());
    }

    fn set(&mut self, to: Option<Section>, now_ms: u64) {
        if self.section != to {
            self.told = self.told(now_ms);
            self.section = to;
            self.since_ms = now_ms;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Section::{Mask, Media, Pattern, Timer};

    fn open() -> Focus {
        let mut f = Focus::default();
        f.panel(Some("D1"));
        f
    }

    #[test]
    fn it_follows_the_pointer_and_leaves_with_it() {
        let mut f = open();
        f.pointer(Some(Timer), 0);
        assert_eq!(f.on("D1"), Some(Timer));
        assert_eq!(f.on("D2"), None);
        f.pointer(None, 10);
        assert_eq!(f.now(), None);
    }

    #[test]
    fn a_pointer_that_stays_doesnt_take_it_back() {
        let mut f = open();
        f.pointer(Some(Timer), 0);
        f.go(FocusTo::Section(Media), 1);
        f.pointer(Some(Timer), 2);
        assert_eq!(f.on("D1"), Some(Media), "still in the Timer");
        assert!(f.takes_keys());
        f.pointer(None, 3);
        assert_eq!(f.on("D1"), Some(Media), "left the panel");
        assert!(!f.takes_keys(), "Ctrl+Enter on the canvas is Apply's");
        f.pointer(Some(Mask), 4);
        assert_eq!(f.on("D1"), Some(Mask), "entered another");
        f.pointer(None, 5);
        assert_eq!(f.on("D1"), None);
    }

    #[test]
    fn next_and_back_go_round() {
        let mut f = open();
        f.go(FocusTo::Next, 0);
        assert_eq!(f.on("D1"), Some(Timer));
        f.go(FocusTo::Back, 0);
        assert_eq!(f.on("D1"), Some(Pattern));
        f.go(FocusTo::Next, 0);
        assert_eq!(f.on("D1"), Some(Timer));
        let moves = f.moves();
        f.go(FocusTo::Off, 0);
        assert_eq!((f.on("D1"), f.moves()), (None, moves));
        f.go(FocusTo::Back, 0);
        assert_eq!(f.on("D1"), Some(Pattern));
    }

    #[test]
    fn another_screen_or_a_closed_panel_ends_it() {
        let mut f = open();
        f.go(FocusTo::Section(Mask), 0);
        f.panel(Some("D1"));
        assert_eq!(f.on("D1"), Some(Mask));
        f.panel(Some("D2"));
        assert_eq!(f.on("D2"), None);
        // The pointer lies where it lay: its section, on whichever screen.
        f.pointer(Some(Media), 0);
        f.panel(Some("D1"));
        assert_eq!(f.on("D1"), Some(Media));
        f.go(FocusTo::Section(Mask), 0);
        f.panel(Some("D2"));
        assert_eq!(f.on("D2"), Some(Media));
        f.go(FocusTo::Section(Mask), 0);
        f.panel(None);
        assert_eq!(f.now(), None);
        f.pointer(Some(Timer), 0);
        assert_eq!(f.now(), None, "no panel to be over");
    }

    #[test]
    fn only_one_at_rest_is_told() {
        let mut f = open();
        f.pointer(Some(Timer), 1000);
        assert_eq!(f.told(1100), None);
        assert_eq!(f.told(1150), Some(Timer));
        // Passing over Media to Masks: the Timer until it rests.
        f.pointer(Some(Media), 2000);
        f.pointer(Some(Mask), 2100);
        assert_eq!(f.told(2200), Some(Timer));
        assert_eq!(f.told(2250), Some(Mask));
        // The command's at once.
        f.go(FocusTo::Section(Pattern), 3000);
        assert_eq!(f.told(3000), Some(Pattern));
        f.go(FocusTo::Off, 4000);
        assert_eq!(f.told(4010), None);
    }
}
