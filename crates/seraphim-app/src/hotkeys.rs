//! Global shortcuts (Settings → Shortcuts → Global): they work while another app has
//! focus: widget mode, Identify, Find My Mouse, the panic eye, a blackout of the monitor
//! under the pointer, and the countdown's start / pause and reset.
//!
//! Key presses arrive on another thread; they're queued here and the UI is woken.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use seraphim_core::keymap::{Action, Keymap};
use seraphim_core::shortcut::{Key, Shortcut};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    /// Find My Mouse's shortcut.
    FindMouse,
    Identify,
    ToggleWidget,
    Panic,
    BlackoutHere,
    ClockStart,
    ClockReset,
    /// Screen n's Timer (n from 1): Seraphim forward, that screen's Show panel Timer
    /// focused.
    FocusTimer(u32),
}

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    ids: Arc<Mutex<Vec<(u32, HotkeyAction)>>>,
    rx: Receiver<HotkeyAction>,
    /// What's registered, to re-register only when Settings change.
    current: Option<Keymap>,
    /// The shortcuts that couldn't be registered (another app has them), for Settings'
    /// warning signs.
    failed: Vec<Shortcut>,
}

impl Hotkeys {
    pub fn new(ctx: &egui::Context) -> anyhow::Result<Self> {
        let manager = GlobalHotKeyManager::new()?;
        let ids: Arc<Mutex<Vec<(u32, HotkeyAction)>>> = Arc::default();
        let (tx, rx) = channel();
        let handler_ids = std::sync::Arc::clone(&ids);
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state != HotKeyState::Pressed {
                return;
            }
            let action = handler_ids
                .lock()
                .ok()
                .and_then(|ids| ids.iter().find(|(id, _)| *id == e.id).map(|(_, a)| *a));
            if let Some(a) = action {
                let _ = tx.send(a);
                ctx.request_repaint();
            }
        }));
        Ok(Self {
            manager,
            registered: Vec::new(),
            ids,
            rx,
            current: None,
            failed: Vec::new(),
        })
    }

    /// Registers the global shortcuts from Settings, replacing earlier ones if they
    /// changed. A shortcut another app already owns is logged and skipped. `paused`
    /// (Settings recording a key): none, so the keys pressed reach Settings rather than
    /// black out a screen; registered again after.
    pub fn sync(&mut self, keys: &Keymap, paused: bool) {
        if paused {
            if self.current.is_some() {
                let _ = self.manager.unregister_all(&self.registered);
                self.registered.clear();
                if let Ok(mut guard) = self.ids.lock() {
                    guard.clear();
                }
                // The warning signs stay as they were.
                self.current = None;
            }
            return;
        }
        if self.current.as_ref() == Some(keys) {
            return;
        }
        let _ = self.manager.unregister_all(&self.registered);
        self.registered.clear();
        self.failed.clear();
        let mut ids = Vec::new();
        // The keymap keeps its rules (no fixed key, none on two actions) when read and
        // when changed in Settings.
        let all = keys.iter().filter_map(|(a, k)| {
            let action = match a {
                Action::ToggleWidget => HotkeyAction::ToggleWidget,
                Action::Identify => HotkeyAction::Identify,
                Action::FindMouse => HotkeyAction::FindMouse,
                Action::Panic => HotkeyAction::Panic,
                Action::BlackoutHere => HotkeyAction::BlackoutHere,
                Action::ClockStart => HotkeyAction::ClockStart,
                Action::ClockReset => HotkeyAction::ClockReset,
                Action::FocusTimer(n) => HotkeyAction::FocusTimer(u32::from(n)),
                // In-app: egui's, while Seraphim has the keyboard.
                _ => return None,
            };
            Some((k, action))
        });
        for (shortcut, action) in all {
            let Some(hk) = to_hotkey(shortcut) else {
                tracing::warn!("global shortcut {shortcut} can't be registered");
                continue;
            };
            match self.manager.register(hk) {
                Ok(()) => {
                    ids.push((hk.id(), action));
                    self.registered.push(hk);
                }
                Err(e) => {
                    tracing::warn!("global shortcut {shortcut}: {e}");
                    self.failed.push(shortcut);
                }
            }
        }
        if let Ok(mut guard) = self.ids.lock() {
            *guard = ids;
        }
        self.current = Some(keys.clone());
    }

    /// Whether this shortcut couldn't be registered: another app already has it.
    pub fn clashes(&self, s: Shortcut) -> bool {
        self.failed.contains(&s)
    }

    pub fn poll(&self) -> Vec<HotkeyAction> {
        self.rx.try_iter().collect()
    }
}

/// `Ctrl+Shift+L` → a `global-hotkey` key.
fn to_hotkey(s: Shortcut) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    mods.set(Modifiers::CONTROL, s.ctrl);
    mods.set(Modifiers::SHIFT, s.shift);
    mods.set(Modifiers::ALT, s.alt);
    mods.set(Modifiers::META, s.win);
    let name = match s.key {
        Key::Letter(c) => format!("Key{c}"),
        Key::Digit(d) => format!("Digit{d}"),
        Key::F(n) => format!("F{n}"),
        Key::Enter => "Enter".into(),
        Key::Space => "Space".into(),
        Key::Tab => "Tab".into(),
        Key::Escape => "Escape".into(),
        Key::Left => "ArrowLeft".into(),
        Key::Right => "ArrowRight".into(),
        Key::Up => "ArrowUp".into(),
        Key::Down => "ArrowDown".into(),
    };
    let code: Code = name.parse().ok()?;
    Some(HotKey::new(Some(mods), code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_map_to_hotkeys() {
        let hk = to_hotkey("Ctrl+Shift+L".parse().unwrap()).unwrap();
        assert_eq!(
            hk,
            HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyL)
        );
        assert!(to_hotkey("Alt+F9".parse().unwrap()).is_some());
        assert!(to_hotkey("Ctrl+Left".parse().unwrap()).is_some());
        assert!(to_hotkey("Ctrl+7".parse().unwrap()).is_some());
    }
}
