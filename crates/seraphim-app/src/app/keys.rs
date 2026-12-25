//! Keyboard shortcuts in the app, Esc twice, and widget mode.

use egui::{Context, ViewportCommand};
use seraphim_core::keymap::Action;
use seraphim_core::resizing::Resizing;
use seraphim_core::settings::{CanvasUnits, View};
use seraphim_core::shortcut::Shortcut;

use super::{Command, ScreenEdit, SeraphimApp, WidgetRestore};

/// Takes a press of one of `keys` from this frame's input: exactly those modifiers
/// (Ctrl+Z isn't taken by Ctrl+Shift+Z). By the key typed, or, when that's no letter
/// or digit (Shift+1 typing `!`, a Greek letter), by the key's place. A key held down
/// counts once (a toggle would flicker); its repeats are taken too.
pub fn take(i: &mut egui::InputState, keys: &[Shortcut]) -> bool {
    take_held(i, keys, false)
}

/// Takes the presses of `key` with `mods` from this frame's input, as egui's `consume_key`;
/// whether one was a new press, not a key held down.
pub fn press_once(i: &mut egui::InputState, mods: egui::Modifiers, key: egui::Key) -> bool {
    let mut hit = false;
    i.events.retain(|e| {
        let egui::Event::Key {
            key: k,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = e
        else {
            return true;
        };
        let matched = *k == key && modifiers.matches_logically(mods);
        hit |= matched && !repeat;
        !matched
    });
    hit
}

/// [`take`], with the repeats of a key held down counted when `repeats`.
fn take_held(i: &mut egui::InputState, keys: &[Shortcut], repeats: bool) -> bool {
    let mut hit = false;
    i.events.retain(|e| {
        let egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat,
            modifiers,
        } = e
        else {
            return true;
        };
        let typed = crate::dialogs::settings::to_key(*key);
        let at = typed.or_else(|| physical_key.and_then(crate::dialogs::settings::to_key));
        let matched = keys.iter().any(|k| {
            !k.win
                && Some(k.key) == at
                && k.ctrl == modifiers.ctrl
                && k.shift == modifiers.shift
                && k.alt == modifiers.alt
        });
        hit |= matched && (repeats || !repeat);
        !matched
    });
    hit
}

impl SeraphimApp {
    /// Esc pressed twice in quick succession, with nothing else to close: between the
    /// widget and the full window.
    pub(super) fn escape_twice(&mut self, ctx: &Context, out: &mut Vec<Command>) {
        /// As quick as a double-click.
        const WITHIN: std::time::Duration = std::time::Duration::from_millis(500);
        if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        // Esc turns Identify off first.
        if self.identifying() && !ctx.text_edit_focused() {
            self.last_escape = None;
            out.push(Command::Identify);
            return;
        }
        // The first Esc closes whatever is open; only Esc with nothing open counts.
        let busy = self.settings_open
            || self.profiles_open
            || self.palette_open
            || self.save_as_open
            || self.exit_prompt
            || self.staged_open
            || self.history_open
            || self.confirm.is_some()
            || self.patterns_docked()
            // Drawn in Seraphim's own window, it reads the same Esc.
            || (self.devices_open && ctx.embed_viewports())
            || crate::views::sound_popup::is_sticky_open(ctx)
            // A focused button or tab (the Inspector, the Show panel) doesn't use Esc; only
            // a field being typed in does.
            || ctx.text_edit_focused();
        if busy {
            self.last_escape = None;
            return;
        }
        let now = std::time::Instant::now();
        // The first Esc also clears the selection; it still counts towards the pair.
        if self.selected.is_some() {
            out.push(Command::Deselect);
        }
        if self.last_escape.is_some_and(|t| now - t <= WITHIN) {
            self.last_escape = None;
            out.push(Command::WidgetMode);
        } else {
            self.last_escape = Some(now);
        }
    }

    /// In-app shortcuts (Settings → Shortcuts → In Seraphim).
    pub(super) fn shortcuts(&self, ctx: &Context, out: &mut Vec<Command>) {
        use egui::{Key, Modifiers};
        // A modal dialog (exit prompt, keep-or-revert countdown) takes the keyboard: the
        // shortcuts would stage or apply behind it.
        #[cfg(feature = "apply")]
        let countdown = self.pending.is_some();
        #[cfg(not(feature = "apply"))]
        let countdown = false;
        // In widget mode the full window's shortcuts would act on things out of sight.
        if self.settings_open
            || self.profiles_open
            || self.palette_open
            || self.save_as_open
            || self.exit_prompt
            || countdown
            || self.widget.is_some()
        {
            return;
        }
        let keys = &self.settings.shortcuts;
        let ctrl = Modifiers::COMMAND;
        // Over a monitor's tile: Ctrl+Shift+B (as Settings has it) blacks out that screen; over one with a clock or
        // countdown, Space or Enter starts / pauses it, Ctrl+Enter resets it, and the
        // arrows add or take off time (↑ +10 min, ↓ −5, → +1, ← −1). They win over the
        // keys' other uses (Apply, nudging) while the pointer is there.
        let mut timer_keys = false;
        if !ctx.egui_wants_keyboard_input()
            && let Some(g) = self.hovered_screen(ctx)
        {
            if ctx.input_mut(|i| take(i, keys.keys(Action::BlackoutTile))) {
                out.push(Command::ToggleBlackout(g.clone()));
            }
            // Digits typed for another tile are dropped when the pointer moves on (the
            // Show panel's own, for its screen, too: the pointer is on a tile now).
            if self.typed.as_ref().is_some_and(|(t, _)| *t != g) {
                out.push(Command::Typed(None));
            }
            // Digits typed over a tile: a countdown; the numpad's + − * / adjust it.
            self.typed_keys(ctx, &g, out);
            let none = Modifiers::NONE;
            // Insert, Page Up, Home, End, Page Down, Delete (the Show panel's keys).
            if let Some(m) = self.monitors().iter().find(|m| m.gdi_name == g) {
                crate::views::pattern_window::timer::timer_keys(ctx, self, m, out);
            }
            let has_clock = self
                .screen_id(&g)
                .is_some_and(|id| self.show.screen(&id).clock.is_some());
            if has_clock {
                timer_keys = true;
                ctx.input_mut(|i| {
                    let mut edit = |e| out.push(Command::Screen(g.clone(), e));
                    if press_once(i, ctrl, Key::Enter) {
                        edit(ScreenEdit::Reset);
                    }
                    // Both looked for: neither is left for another use.
                    let (space, enter) = (
                        press_once(i, none, Key::Space),
                        press_once(i, none, Key::Enter),
                    );
                    if space || enter {
                        edit(ScreenEdit::StartPause);
                    }
                    for (key, mins) in [
                        (Key::ArrowUp, 10),
                        (Key::ArrowDown, -5),
                        (Key::ArrowRight, 1),
                        (Key::ArrowLeft, -1),
                    ] {
                        if i.consume_key(none, key) {
                            edit(ScreenEdit::Adjust(mins * 60));
                        }
                    }
                });
            }
        } else {
            // Off the tiles, digits typed there are dropped (no surprise countdown later),
            // unless the Show panel took them for its screen's Timer this frame or the last.
            let panel = ctx.data(|d| d.get_temp::<(String, u64)>(typing_id()));
            let frame = ctx.cumulative_frame_nr();
            let panel_typing = panel.is_some_and(|(g, at)| {
                frame.saturating_sub(at) <= 1 && self.typed.as_ref().is_some_and(|(t, _)| *t == g)
            });
            if self.typed.is_some() && !panel_typing {
                out.push(Command::Typed(None));
            }
        }
        // Ctrl+Alt+1 … 9 select that monitor, as a click on its badge does (plain digits
        // type a countdown over a tile or the Show panel). By the physical key: with
        // AltGr layouts the key reported can be the character typed.
        if !ctx.egui_wants_keyboard_input() {
            let picks: Vec<(Key, Modifiers, usize)> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Key {
                            key,
                            physical_key,
                            pressed: true,
                            modifiers,
                            ..
                        } if modifiers.ctrl && modifiers.alt && !modifiers.shift => {
                            let at = physical_key.unwrap_or(*key);
                            let n = DIGIT_KEYS.iter().position(|d| *d == at)?;
                            Some((*key, *modifiers, n))
                        }
                        _ => None,
                    })
                    .collect()
            });
            for (key, mods, n) in picks {
                ctx.input_mut(|i| i.consume_key(mods, key));
                if let Some(m) = self.monitors().iter().find(|m| m.number == n as u32) {
                    out.push(Command::Select(m.key.clone()));
                }
            }
        }
        let table = [
            (Action::SwitchView, Command::ToggleView),
            (Action::Previews, Command::TogglePreview),
            (Action::Interactive, Command::ToggleInteractive),
            (Action::Inspector, Command::ToggleInspector),
            (
                Action::ShowPanel,
                Command::OpenPatternWindow(crate::views::canvas::show_toggle(self)),
            ),
            (Action::Palette, Command::OpenPalette(true)),
        ];
        ctx.input_mut(|i| {
            for (a, cmd) in table {
                if take(i, keys.keys(a)) {
                    out.push(cmd);
                }
            }
        });
        // Mute, as the audio row's button: only with an output to mute.
        if let Some(s) = &self.audio_state
            && s.default_output().is_some()
            && ctx.input_mut(|i| take(i, keys.keys(Action::Mute)))
        {
            out.push(Command::SetMute(!s.muted));
        }
        // Apply's and Undo's keys belong to a text field while one is being typed in,
        // and there's no staging while read-only.
        // With the pointer in the Show panel's sections, Ctrl+Enter is the focused one's
        // (Live).
        if !ctx.egui_wants_keyboard_input() && !self.read_only() {
            // A floating panel's section too, with the keyboard here.
            let section = self.focus.takes_keys();
            if section
                && !self.patterns_docked()
                && let Some(m) = self.pattern_target()
            {
                crate::views::pattern_window::section_keys(ctx, self, &m, out);
            }
            ctx.input_mut(|i| {
                for (a, cmd) in [
                    (Action::Apply, Command::Apply),
                    (Action::Redo, Command::Redo),
                    (Action::Undo, Command::Undo),
                ] {
                    if section && a == Action::Apply {
                        continue;
                    }
                    // Held, Undo and Redo go on step by step.
                    if take_held(i, keys.keys(a), a != Action::Apply) {
                        out.push(cmd);
                    }
                }
            });
        }
        // Arrow keys nudge the selected monitor on the Pixels canvas (Shift: the
        // Settings → Canvas step), unless a text field has the keyboard.
        let ui = &self.settings.ui;
        if ui.view == View::Graphical
            && ui.canvas_units == CanvasUnits::Pixels
            && !ctx.egui_wants_keyboard_input()
            && self.selected.is_some()
            && !self.read_only()
            && !timer_keys
        {
            let step = self.settings.canvas.nudge_shift_px as i32;
            ctx.input(|i| {
                let n = if i.modifiers.shift { step } else { 1 };
                for (key, d) in [
                    (Key::ArrowLeft, (-n, 0)),
                    (Key::ArrowRight, (n, 0)),
                    (Key::ArrowUp, (0, -n)),
                    (Key::ArrowDown, (0, n)),
                ] {
                    if i.key_pressed(key) {
                        out.push(Command::Nudge(d.0, d.1));
                    }
                }
            });
        }
        if self.staged_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::OpenStaged(false));
        }
        if self.history_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::OpenHistory(false));
        }
    }

    /// Widget mode (PLAN.md §1): previews only, no taskbar button, small; where the widget
    /// was last time, else the window keeps its bottom-right corner where it was.
    pub(super) fn enter_widget(&mut self, ctx: &Context) {
        // The widget has no Keep dialog: while one counts down, stay in the full window.
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            return;
        }
        let outer = ctx.input(|i| i.viewport().outer_rect);
        let Some(outer) = outer else {
            return;
        };
        // A docked Show panel has nowhere to go in the widget: it floats instead.
        let show_docked = self.patterns_docked();
        if let Some(w) = &mut self.pattern_window {
            w.docked = false;
        }
        self.widget = Some(WidgetRestore {
            rect: outer,
            maximized: self.maximized,
            show_docked,
        });
        self.staged_open = false;
        self.history_open = false;
        if self.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        let size = self.widget_size;
        self.widget_resizing = Some(Resizing::to(size.x));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(WIDGET_MIN));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        let at = self.widget_pos.unwrap_or(outer.max - size);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
        if let Some(h) = self.hwnd {
            seraphim_win::shell::set_taskbar_button(h, false);
        }
        self.restack(ctx);
        tracing::info!("widget mode");
    }

    pub(super) fn exit_widget(&mut self, ctx: &Context) {
        let Some(w) = self.widget.take() else {
            return;
        };
        // The full window takes any shape.
        seraphim_win::snap::set_aspect(None);
        // And has its border and shadow.
        if let Some(h) = self.hwnd {
            seraphim_win::shell::set_frame_shown(h, true);
        }
        self.widget_framed = None;
        // Left before it took its size: what it reports is still the full window's.
        if self.widget_resizing.take().is_none()
            && let Some(r) = ctx.input(|i| i.viewport().inner_rect)
        {
            self.widget_size = r.size();
        }
        if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
            self.widget_pos = Some(r.min);
        }
        // The full window's own smallest size, set again on the next frame.
        self.min_size = None;
        self.returning_to = Some(w.rect.size());
        if w.show_docked
            && let Some(panel) = &mut self.pattern_window
        {
            panel.docked = true;
        }
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(crate::MIN_SIZE.into()));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(w.rect.min));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(w.rect.size()));
        if w.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        if let Some(h) = self.hwnd {
            seraphim_win::shell::set_taskbar_button(h, true);
        }
        self.restack(ctx);
        tracing::info!("full window");
    }

    /// Keys for the Timer of screen `g`, over its tile or its Show panel (or with that
    /// Timer focused): digits typed make a countdown (`15`: minutes; `1830`: until 18:30),
    /// set with Enter and started with the next; Backspace takes one back, Esc drops them.
    /// The numpad's + − * / add a minute, take one off, add ten, take five off (as the
    /// Timer's buttons), while a countdown is set.
    pub(crate) fn typed_keys(&self, ctx: &Context, g: &str, out: &mut Vec<Command>) {
        use egui::{Key, Modifiers};
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let none = Modifiers::NONE;
        let counts_down = self
            .screen_id(g)
            .and_then(|id| self.show.screen(&id).clock)
            .is_some_and(|c| c.mode.counts_down());
        if counts_down {
            ctx.input_mut(|i| {
                let mut adjust = |mins: i64| {
                    out.push(Command::Screen(g.to_owned(), ScreenEdit::Adjust(mins * 60)));
                };
                for (key, mins) in [(Key::Plus, 1), (Key::Minus, -1), (Key::Slash, -5)] {
                    if i.consume_key(none, key) {
                        adjust(mins);
                    }
                }
                // egui has no key for `*`: the numpad's comes as typed text.
                let before = i.events.len();
                i.events
                    .retain(|e| !matches!(e, egui::Event::Text(t) if t == "*"));
                for _ in i.events.len()..before {
                    adjust(10);
                }
            });
        }
        let typed = ctx.input_mut(|i| {
            let mut digits = match &self.typed {
                Some((on, d)) if *on == *g => d.clone(),
                _ => String::new(),
            };
            // Not with Alt held: Alt+0 … Alt+4 are the screen's pattern and media keys
            // (`timer_keys`), and a plain-digit match would take them.
            for (n, key) in DIGIT_KEYS.iter().enumerate() {
                if !i.modifiers.alt
                    && i.consume_key(none, *key)
                    && digits.len() < seraphim_core::show::TYPED_DIGITS
                {
                    digits.push(char::from(b'0' + n as u8));
                }
            }
            if !digits.is_empty() {
                if i.consume_key(none, Key::Backspace) {
                    digits.pop();
                }
                if i.consume_key(none, Key::Escape) {
                    digits.clear();
                }
                if i.consume_key(none, Key::Enter) {
                    if let Some(mode) = seraphim_core::show::parse_typed(&digits) {
                        // Set; Enter again (over the tile) starts it.
                        out.push(Command::Screen(g.to_owned(), ScreenEdit::Clock(Some(mode))));
                    }
                    digits.clear();
                }
            }
            digits
        });
        if typed.is_empty() {
            // Only this screen's: another's (its tile, or a focused Timer) keeps its own.
            if self.typed.as_ref().is_some_and(|(t, _)| t == g) {
                out.push(Command::Typed(None));
            }
        } else {
            let hint = match seraphim_core::show::parse_typed(&typed) {
                Some(seraphim_core::show::ClockMode::Until { .. }) => self.i18n.t_args(
                    "typed-until",
                    &[("time", format!("{}:{}", &typed[..2], &typed[2..]).into())],
                ),
                Some(seraphim_core::show::ClockMode::Stopwatch) => self.i18n.t("typed-stopwatch"),
                Some(_) => self
                    .i18n
                    .t_args("typed-minutes", &[("n", typed.clone().into())]),
                None => self
                    .i18n
                    .t_args("typed-bad", &[("typed", typed.clone().into())]),
            };
            egui::Tooltip::always_open(
                ctx.clone(),
                egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("typed countdown")),
                egui::Id::unique("typed countdown tip"),
                egui::PopupAnchor::Pointer,
            )
            .show(|ui| ui.label(hint));
            if self.typed.as_ref() != Some(&(g.to_owned(), typed.clone())) {
                out.push(Command::Typed(Some((g.to_owned(), typed))));
            }
        }
    }
}

/// Where the Show panel says it took typed digits for a screen's Timer: its display name
/// and the frame.
pub(crate) fn typing_id() -> egui::Id {
    egui::Id::unique("show panel typing")
}

/// The smallest widget, in points: its buttons (Interactive, frame rate, readout, Pin,
/// exit) fit in one row, with room for previews under them.
pub(super) const WIDGET_MIN: egui::Vec2 = egui::vec2(300.0, 140.0);

/// The digit keys, 0 to 9, for typed countdowns.
pub(super) const DIGIT_KEYS: [egui::Key; 10] = [
    egui::Key::Num0,
    egui::Key::Num1,
    egui::Key::Num2,
    egui::Key::Num3,
    egui::Key::Num4,
    egui::Key::Num5,
    egui::Key::Num6,
    egui::Key::Num7,
    egui::Key::Num8,
    egui::Key::Num9,
];
