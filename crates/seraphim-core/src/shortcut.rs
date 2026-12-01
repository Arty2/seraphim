//! Keyboard shortcuts as stored in `seraphim.conf` (e.g. `"Ctrl+Shift+W"`).

use std::fmt;
use std::str::FromStr;

/// A key with modifiers. At least one modifier is required, because these are also used
/// as global shortcuts and a bare key would steal input from every other app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub key: Key,
}

/// The keys a shortcut can end in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// `A`–`Z`
    Letter(char),
    /// `0`–`9`
    Digit(u8),
    /// `F1`–`F24`
    F(u8),
    Enter,
    Space,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
}

/// Why text isn't a shortcut Seraphim accepts.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShortcutError {
    #[error("empty shortcut")]
    Empty,
    #[error("unknown key or modifier `{0}`")]
    Unknown(String),
    #[error("a shortcut needs at least one of Ctrl, Alt or Win")]
    NoModifier,
    #[error("modifier `{0}` given twice")]
    Repeated(String),
}

impl Shortcut {
    /// Ctrl+Shift+`key`.
    pub const fn ctrl_shift(key: Key) -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            win: false,
            key,
        }
    }
}

impl Shortcut {
    /// A keystroke to send to another app (the window menu's F11, Shift+F5, ...): like a
    /// shortcut, but a bare key or Shift+key is fine, since it's only sent, never taken
    /// from every app.
    ///
    /// # Errors
    ///
    /// As [`FromStr`], except that no modifier is needed.
    pub fn keystroke(s: &str) -> Result<Self, ShortcutError> {
        parse(s, false)
    }
}

impl Shortcut {
    /// Whether it's one of Seraphim's own keys in its window.
    ///
    /// Views, Undo, Apply, widget mode, quit, the soundboard's Ctrl+digits: a global
    /// shortcut on one would take it from the window.
    pub fn is_in_app(&self) -> bool {
        if !self.ctrl || self.alt || self.win {
            return false;
        }
        matches!(
            (self.shift, self.key),
            (
                false,
                Key::Letter('T' | 'P' | 'I' | 'J' | 'B' | 'Z' | 'Y' | 'W')
            ) | (false, Key::Enter | Key::Digit(_))
                | (true, Key::Letter('Z' | 'W') | Key::Digit(_))
        )
    }
}

impl FromStr for Shortcut {
    type Err = ShortcutError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse(s, true)
    }
}

/// `s` as modifiers and a key; `needs_modifier`: Ctrl, Alt or Win must be among them.
fn parse(s: &str, needs_modifier: bool) -> Result<Shortcut, ShortcutError> {
    let parts: Vec<&str> = s.split('+').map(str::trim).collect();
    let Some((last, mods)) = parts.split_last() else {
        return Err(ShortcutError::Empty);
    };
    if last.is_empty() {
        return Err(ShortcutError::Empty);
    }
    let (mut ctrl, mut shift, mut alt, mut win) = (false, false, false, false);
    for m in mods {
        let flag = match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => &mut ctrl,
            "shift" => &mut shift,
            "alt" => &mut alt,
            "win" | "super" | "meta" => &mut win,
            _ => return Err(ShortcutError::Unknown((*m).to_owned())),
        };
        if *flag {
            return Err(ShortcutError::Repeated((*m).to_owned()));
        }
        *flag = true;
    }
    // Shift alone is not enough: Shift+letter is just typing a capital.
    if needs_modifier && !(ctrl || alt || win) {
        return Err(ShortcutError::NoModifier);
    }
    let key = last.parse()?;
    Ok(Shortcut {
        ctrl,
        shift,
        alt,
        win,
        key,
    })
}

impl FromStr for Key {
    type Err = ShortcutError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let unknown = || ShortcutError::Unknown(s.to_owned());
        let mut chars = s.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return match c {
                'a'..='z' | 'A'..='Z' => Ok(Key::Letter(c.to_ascii_uppercase())),
                '0'..='9' => Ok(Key::Digit(c as u8 - b'0')),
                _ => Err(unknown()),
            };
        }
        let lower = s.to_ascii_lowercase();
        if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
            return if (1..=24).contains(&n) {
                Ok(Key::F(n))
            } else {
                Err(unknown())
            };
        }
        Ok(match lower.as_str() {
            "enter" | "return" => Key::Enter,
            "space" => Key::Space,
            "tab" => Key::Tab,
            "esc" | "escape" => Key::Escape,
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            _ => return Err(unknown()),
        })
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Letter(c) => write!(f, "{c}"),
            Key::Digit(d) => write!(f, "{d}"),
            Key::F(n) => write!(f, "F{n}"),
            Key::Enter => f.write_str("Enter"),
            Key::Space => f.write_str("Space"),
            Key::Tab => f.write_str("Tab"),
            Key::Escape => f.write_str("Esc"),
            Key::Left => f.write_str("Left"),
            Key::Right => f.write_str("Right"),
            Key::Up => f.write_str("Up"),
            Key::Down => f.write_str("Down"),
        }
    }
}

impl fmt::Display for Shortcut {
    /// Canonical form, in the order Windows uses: `Ctrl+Shift+Alt+Win+Key`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
            (self.win, "Win"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_canonicalises() {
        let s: Shortcut = "shift + ctrl + w".parse().unwrap();
        assert_eq!(s, Shortcut::ctrl_shift(Key::Letter('W')));
        assert_eq!(s.to_string(), "Ctrl+Shift+W");
        assert_eq!("Alt+F4".parse::<Shortcut>().unwrap().to_string(), "Alt+F4");
        assert_eq!("Ctrl+Enter".parse::<Shortcut>().unwrap().key, Key::Enter);
    }

    #[test]
    fn seraphims_own_keys_are_known() {
        for k in [
            "Ctrl+W",
            "Ctrl+Shift+W",
            "Ctrl+1",
            "Ctrl+0",
            "Ctrl+Shift+3",
            "Ctrl+Z",
            "Ctrl+Enter",
        ] {
            assert!(k.parse::<Shortcut>().unwrap().is_in_app(), "{k}");
        }
        for k in ["Ctrl+Alt+W", "Ctrl+Shift+I", "Ctrl+Shift+L", "Alt+1"] {
            assert!(!k.parse::<Shortcut>().unwrap().is_in_app(), "{k}");
        }
    }

    #[test]
    fn keystrokes_need_no_modifier() {
        assert_eq!(Shortcut::keystroke("F11").unwrap().to_string(), "F11");
        assert_eq!(
            Shortcut::keystroke("shift+f5").unwrap().to_string(),
            "Shift+F5"
        );
        assert_eq!(Shortcut::keystroke(""), Err(ShortcutError::Empty));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!("".parse::<Shortcut>(), Err(ShortcutError::Empty));
        assert_eq!("Ctrl+".parse::<Shortcut>(), Err(ShortcutError::Empty));
        assert_eq!("W".parse::<Shortcut>(), Err(ShortcutError::NoModifier));
        assert_eq!(
            "Shift+W".parse::<Shortcut>(),
            Err(ShortcutError::NoModifier)
        );
        assert!(matches!(
            "Ctrl+Ctrl+W".parse::<Shortcut>(),
            Err(ShortcutError::Repeated(_))
        ));
        assert!(matches!(
            "Hyper+W".parse::<Shortcut>(),
            Err(ShortcutError::Unknown(_))
        ));
        assert!(matches!(
            "Ctrl+F25".parse::<Shortcut>(),
            Err(ShortcutError::Unknown(_))
        ));
        assert!(matches!(
            "Ctrl+é".parse::<Shortcut>(),
            Err(ShortcutError::Unknown(_))
        ));
    }
}
