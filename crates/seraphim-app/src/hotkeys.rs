//! Global shortcuts (Settings → Shortcuts → Global): they work while another app has
//! focus: widget mode, Identify, Find My Mouse, the panic eye, a blackout of the monitor
//! under the pointer, and the countdown's start / pause and reset.
//!
//! Key presses arrive on another thread; they're queued here and the UI is woken.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use seraphim_core::settings::ShortcutSettings;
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
    current: Option<ShortcutSettings>,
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

    /// Registers the shortcuts from Settings, replacing earlier ones if they changed.
    /// A shortcut another app already owns is logged and skipped.
    pub fn sync(&mut self, s: &ShortcutSettings) {
        if self.current.as_ref() == Some(s) {
            return;
        }
        let _ = self.manager.unregister_all(&self.registered);
        self.registered.clear();
        self.failed.clear();
        let mut ids = Vec::new();
        // The countdown's are unset until chosen (and need Ctrl, Alt or Win, as all do);
        // one on Seraphim's own window keys, or on another global shortcut's, is left out,
        // as Settings refuses it.
        let globals = [
            s.find_mouse,
            s.identify,
            s.toggle_widget,
            s.panic,
            s.blackout_here,
        ];
        let optional = |text: &str| {
            text.trim()
                .parse::<Shortcut>()
                .ok()
                .filter(|k| !k.is_in_app() && !globals.contains(k))
        };
        let focus = s
            .focus_timer
            .iter()
            .zip(1..)
            .filter_map(|(text, n)| optional(text).map(|k| (k, HotkeyAction::FocusTimer(n))));
        let all = [
            Some((s.find_mouse, HotkeyAction::FindMouse)),
            Some((s.identify, HotkeyAction::Identify)),
            Some((s.toggle_widget, HotkeyAction::ToggleWidget)),
            Some((s.panic, HotkeyAction::Panic)),
            Some((s.blackout_here, HotkeyAction::BlackoutHere)),
            optional(&s.clock_start).map(|k| (k, HotkeyAction::ClockStart)),
            optional(&s.clock_reset).map(|k| (k, HotkeyAction::ClockReset)),
        ];
        for (shortcut, action) in all.into_iter().flatten().chain(focus) {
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
        self.current = Some(s.clone());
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
