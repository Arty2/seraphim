//! The Timer section: a clock, countdown or stopwatch, its keys, and the message.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::Btn;
use egui::{RichText, Ui};
use seraphim_core::keymap::Action;
use seraphim_core::model::Monitor;
use seraphim_core::show::{ClockMode, Screen, Section};

use super::header::section_head;
use super::{WIDTH, edit};

/// The typed countdown's longest entry: a length with units (`100m30s`).
pub(super) const TYPED_CHARS: usize = 7;

/// The Timer: its Stage | Live switch; the typed length or time (`15` minutes, `1830` or
/// `18:30` a time to count to) and Set; Reset, Timer / Clock (showing which is on) and
/// Start / Pause; −1 +1 −5 +10 minutes; Heads Up, Time's Up and what happens at zero; the
/// message.
pub(super) fn clock_section(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    section_head(ui, app, m, s, Section::Timer, &t("pw-clock"), out);
    let clock = s.clock.as_ref();
    let mode = clock.map(|c| c.mode);
    let countdown = mode.filter(|m| m.counts_down());
    // A countdown or a stopwatch: something to start, pause and reset.
    let timed = mode.is_some_and(|m| m != ClockMode::Clock);
    let gap = ui.spacing().item_spacing.x;
    let third = (WIDTH - 2.0 * gap) / 3.0;
    let quarter = (WIDTH - 3.0 * gap) / 4.0;

    // The last countdown here, for Timer after Clock.
    let last_key = last_countdown_id(&m.gdi_name);
    if let Some(c) = countdown {
        ui.data_mut(|d| d.insert_temp(last_key, c));
    }
    let last: ClockMode = ui
        .data(|d| d.get_temp(last_key))
        .unwrap_or(ClockMode::DEFAULT_COUNTDOWN);

    // Typed length or time · Set (Enter sets and starts it) · black / white. Once set,
    // the field shows the time running (it can't be typed in) and Set is Clear, which
    // takes the timer away and empties the field for a new one.
    let key = egui::Id::unique(("typed countdown", m.gdi_name.as_str()));
    let mut typed: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let parsed = seraphim_core::show::parse_typed(&typed);
    let (set_label, clear_label) = (t("pw-set"), t("pw-clear"));
    // The timer's ground beside Set: black (the default) or white, its ink then black.
    let ground = |ui: &mut Ui, out: &mut Vec<Command>| {
        let white = s.timer_white;
        if Btn::icon(Icon::ColorSwitch)
            .mirrored(white)
            .tip(&t(if white {
                "pw-timer-white-tip"
            } else {
                "pw-timer-black-tip"
            }))
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::TimerWhite(!white));
        }
    };
    let set_btn = || Btn::new(Icon::PromptSession, &set_label);
    let clear_btn = || Btn::new(Icon::UpdateNow, &clear_label);
    ui.horizontal(|ui| {
        // Set and Clear take each other's place: as wide as the wider.
        let set_w = set_btn().width(ui).max(clear_btn().width(ui));
        let field_w = WIDTH - set_w - theme::BUTTON_H - 2.0 * gap;
        if let Some(c) = clock {
            let mut shown = c.face(seraphim_win::os::now()).digits;
            ui.add_enabled(
                false,
                crate::widgets::field(&mut shown).desired_width(field_w),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
            if clear_btn()
                .min_width(set_w)
                .tip(&t("pw-clear-tip"))
                .show(ui)
                .clicked()
            {
                edit(out, m, ScreenEdit::Clock(None));
                typed.clear();
            }
            ground(ui, out);
            return;
        }
        let hint = t("pw-typed-hint");
        // Enter is read with the field's focus as the frame began: the field gives the
        // focus up on Enter.
        let field_id = egui::Id::unique(("typed countdown field", m.gdi_name.as_str()));
        let enter = ui.memory(|mem| mem.has_focus(field_id))
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let resp = ui.add(
            crate::widgets::field(&mut typed)
                .id(field_id)
                .hint_text(hint)
                .char_limit(TYPED_CHARS)
                .desired_width(field_w),
        );
        // Insert (over the tile or the panel) brings the cursor here.
        let focus = focus_typed_id(&m.gdi_name);
        if ui
            .data_mut(|d| d.remove_temp::<bool>(focus))
            .unwrap_or(false)
        {
            resp.request_focus();
        }
        let entered = enter || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        let set = set_btn()
            .min_width(set_w)
            .enabled(parsed.is_some())
            .tip(&t("pw-set-tip"))
            .show(ui);
        ground(ui, out);
        // A double-click on Set puts the Timer Live as well.
        let clicks = crate::widgets::single_or_double(ui, &set);
        if (clicks.is_some() || entered)
            && let Some(mode) = parsed
        {
            edit(out, m, ScreenEdit::Clock(Some(mode)));
            if clicks == Some(crate::widgets::Clicks::Double) {
                edit(out, m, ScreenEdit::Stage(Section::Timer, false));
            }
            // Set with Enter: it starts too (the clock runs at once anyway).
            if entered && mode != ClockMode::Clock {
                edit(out, m, ScreenEdit::StartPause);
            }
            typed.clear();
        }
    });
    if !typed.is_empty() && parsed.is_none() {
        ui.label(
            RichText::new(t("pw-typed-bad"))
                .font(theme::small())
                .color(theme::TEXT3),
        );
    }
    ui.data_mut(|d| d.insert_temp(key, typed));

    // Reset · Timer / Clock · Start / Pause.
    ui.horizontal(|ui| {
        // Each button's tip names its key: the keys sit as the buttons do (Home over the
        // mode, Page Up over Start; End under it for Time's Up).
        if Btn::new(Icon::SkipBack, &t("pw-reset"))
            .min_width(third)
            .enabled(timed)
            .tip(&keyed(
                &t("pw-reset-tip"),
                &with_global(app, "Ctrl+Enter", Action::ClockReset),
            ))
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::Reset);
        }
        let (icon, label, tip) = match mode {
            Some(ClockMode::Clock) => (Icon::Time, t("pw-mode-clock"), t("pw-mode-clock-tip")),
            Some(ClockMode::Stopwatch) => (Icon::AlarmAdd, t("pw-mode-up"), t("pw-mode-up-tip")),
            _ => (Icon::Timer, t("pw-mode-timer"), t("pw-mode-timer-tip")),
        };
        if Btn::new(icon, &label)
            .on(clock.is_some())
            .min_width(third)
            .tip(&keyed(&tip, "Home"))
            .show(ui)
            .clicked()
        {
            edit(out, m, ScreenEdit::Clock(Some(next_mode(mode, last))));
        }
        let running = clock.is_some_and(seraphim_core::show::Clock::running);
        // Start (or Lap) takes the room left, ending on the grid's right edge however
        // wide the mode's name made the button before it.
        let last = ui.available_width().min(third);
        if running && mode == Some(ClockMode::Stopwatch) {
            // A running stopwatch: Lap (the time since the last, shown above its count).
            // Space pauses it.
            if Btn::new(Icon::Flag, &t("pw-lap"))
                .min_width(last)
                .max_width(last)
                .tip(&t("pw-lap-tip"))
                .show(ui)
                .clicked()
            {
                edit(out, m, ScreenEdit::Lap);
            }
        } else {
            let (icon, label) = if running {
                (Icon::Pause, t("pw-pause"))
            } else {
                (Icon::Play, t("pw-start"))
            };
            // With no timer set, Start makes the default countdown, running.
            if Btn::new(icon, &label)
                .min_width(last)
                .max_width(last)
                .enabled(timed || clock.is_none())
                .tip(&keyed(
                    &if clock.is_none() {
                        app.i18n.t_args(
                            "pw-start-new-tip",
                            &[(
                                "min",
                                (seraphim_core::show::DEFAULT_COUNTDOWN_SECS / 60).into(),
                            )],
                        )
                    } else {
                        t("pw-start-tip")
                    },
                    // With no timer, Space stays with the video (it pauses it).
                    &with_global(
                        app,
                        if clock.is_none() {
                            "Page Up"
                        } else {
                            "Page Up · Space · Enter"
                        },
                        Action::ClockStart,
                    ),
                ))
                .show(ui)
                .clicked()
            {
                edit(out, m, ScreenEdit::StartPause);
            }
        }
    });

    // −1 +1 −5 +10 minutes. With no timer yet, +1 and +10 make a countdown that long: a
    // quick way to one. A stopwatch can't be moved.
    let stopwatch = mode == Some(ClockMode::Stopwatch);
    ui.horizontal(|ui| {
        for (label, secs, key) in [
            ("−1", -60_i64, "−"),
            ("+1", 60, "+"),
            ("−5", -300, "/"),
            ("+10", 600, "*"),
        ] {
            let starts_one = clock.is_none() && secs > 0;
            // Taking off: only while more than that is left (−1 off at 1:00, −5 at 5:00).
            let fits =
                secs > 0 || clock.is_some_and(|c| c.can_take_off(-secs, seraphim_win::os::now()));
            let tip = if stopwatch {
                app.i18n.t("pw-adjust-stopwatch-tip")
            } else {
                app.i18n.t_args(
                    if secs > 0 {
                        "pw-more-tip"
                    } else {
                        "pw-less-tip"
                    },
                    &[("min", (secs.abs() / 60).into())],
                )
            };
            let tip = keyed(&tip, key);
            if Btn::text(label)
                .min_width(quarter)
                .enabled(((timed && !stopwatch) || starts_one) && fits)
                .tip(&tip)
                .show(ui)
                .clicked()
            {
                if starts_one {
                    edit(out, m, ScreenEdit::Clock(Some(ClockMode::Minutes { secs })));
                } else {
                    edit(out, m, ScreenEdit::Adjust(secs));
                }
            }
        }
    });

    // Heads Up (the bell at the warning) · Time's Up (the three bells at zero) · at zero,
    // Overtime (counts on) or Fade Out (to black). One setting each for every countdown.
    // The clock and a stopwatch have no zero: none of these apply to them. With no timer
    // yet they stay on, set for the next countdown.
    let snd = &app.settings.sounds;
    let cues = !matches!(mode, Some(ClockMode::Clock | ClockMode::Stopwatch));
    ui.horizontal(|ui| {
        let heads_up = snd.chime_at_warning;
        if Btn::new(Icon::Notification, &t("pw-heads-up"))
            .on(heads_up)
            .enabled(cues)
            .min_width(third)
            .tip(&keyed(
                &t(if heads_up {
                    "pw-chime-on-tip"
                } else {
                    "pw-chime-off-tip"
                }),
                "Page Down",
            ))
            .show(ui)
            .clicked()
        {
            out.push(Command::SetChimeAtWarning(!heads_up));
        }
        let ending = snd.bells_at_zero;
        if Btn::new(Icon::NotificationNew, &t("pw-times-up"))
            .on(ending)
            .enabled(cues)
            .min_width(third)
            .tip(&keyed(
                &t(if ending {
                    "pw-bells-on-tip"
                } else {
                    "pw-bells-off-tip"
                }),
                "End",
            ))
            .show(ui)
            .clicked()
        {
            out.push(Command::SetBellsAtZero(!ending));
        }
        let fade = snd.fade_at_zero;
        if Btn::new(
            if fade { Icon::Fade } else { Icon::Delay },
            &t(if fade { "pw-fade-out" } else { "pw-overtime" }),
        )
        .enabled(cues)
        .min_width(third)
        .tip(&t(if fade {
            "pw-fade-on-tip"
        } else {
            "pw-overtime-tip"
        }))
        .show(ui)
        .clicked()
        {
            out.push(Command::SetFadeAtZero(!fade));
        }
    });
    ui.add_space(4.0);
    message_row(ui, app, m, &s.message, out);
    ui.add_space(6.0);
}

/// Where the last countdown on a screen is kept (Timer after Clock comes back to it).
pub(crate) fn last_countdown_id(gdi: &str) -> egui::Id {
    egui::Id::unique(("last countdown", gdi))
}

/// Set by Insert: the Timer's field takes the keyboard on the next frame.
pub(super) fn focus_typed_id(gdi: &str) -> egui::Id {
    egui::Id::unique(("focus typed countdown", gdi))
}

/// A tip with its key after it: `Start the countdown (Page Up)`.
fn keyed(tip: &str, key: &str) -> String {
    format!("{tip} ({key})")
}

/// The panel's own keys, then the global shortcut set for the same action in Settings
/// (none by default), so a key set there shows too.
fn with_global(app: &SeraphimApp, own: &str, a: Action) -> String {
    let global = app.settings.shortcuts.text(a);
    if global.is_empty() {
        own.to_owned()
    } else {
        format!("{own} · {global}")
    }
}

/// The timer's next mode, for its mode button and Home: the last countdown here (none
/// yet), then the clock, then the stopwatch, then the countdown again.
pub(crate) fn next_mode(now: Option<ClockMode>, last_countdown: ClockMode) -> ClockMode {
    match now {
        Some(m) if m.counts_down() => ClockMode::Clock,
        Some(ClockMode::Clock) => ClockMode::Stopwatch,
        _ => last_countdown,
    }
}

/// The timer keys for monitor `m`, over its tile or its Show panel: Insert puts the
/// cursor in the Timer's field (opening the panel), Page Up or Space starts or pauses
/// (a running stopwatch's button is Lap, so this is how it pauses), Ctrl+Enter resets,
/// Home switches Timer → Clock → Stopwatch, Alt+0 takes its pattern away, Alt+1 … Alt+4
/// put the media in that place on it, End turns Time's Up on or off, Page Down Heads Up, and Delete
/// fades the screen to black (or back).
pub fn timer_keys(ctx: &egui::Context, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    use crate::app::press_once;
    use egui::{Key, Modifiers};
    let s = app.show.screen(&m.key.id());
    let clock = s.clock.as_ref();
    let none = Modifiers::NONE;
    let last: ClockMode = ctx
        .data(|d| d.get_temp(last_countdown_id(&m.gdi_name)))
        .unwrap_or(ClockMode::DEFAULT_COUNTDOWN);
    let snd = &app.settings.sounds;
    // The context stays locked inside `input_mut`: its memory is written after it.
    let insert = ctx.input_mut(|i| {
        let insert = press_once(i, none, Key::Insert);
        if insert {
            out.push(Command::Select(m.key.clone()));
            if app.pattern_window.is_none() {
                out.push(Command::OpenPatternWindow(Some(m.key.clone())));
            }
        }
        // Exactly Space: Shift+Space switches Preview and Live (and egui ignores Shift here).
        let space = clock.is_some() && i.modifiers.is_none() && press_once(i, none, Key::Space);
        if press_once(i, none, Key::PageUp) || space {
            edit(out, m, ScreenEdit::StartPause);
        }
        if clock.is_some() && press_once(i, Modifiers::CTRL, Key::Enter) {
            edit(out, m, ScreenEdit::Reset);
        }
        if press_once(i, none, Key::Home) {
            edit(
                out,
                m,
                ScreenEdit::Clock(Some(next_mode(clock.map(|c| c.mode), last))),
            );
        }
        if press_once(i, none, Key::End) {
            out.push(Command::SetBellsAtZero(!snd.bells_at_zero));
        }
        if press_once(i, none, Key::PageDown) {
            out.push(Command::SetChimeAtWarning(!snd.chime_at_warning));
        }
        if press_once(i, none, Key::Delete) {
            out.push(Command::FadeBlackout(m.gdi_name.clone()));
        }
        // Alt+0: no pattern on this screen.
        if press_once(i, Modifiers::ALT, Key::Num0) {
            out.push(Command::ShowPattern {
                gdi_name: m.gdi_name.clone(),
                pattern: None,
            });
        }
        // Alt+1 … Alt+4: the media in that place on this screen, Live.
        let slots = app.settings.test_pattern.slots();
        let alt_keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4];
        for (k, key) in alt_keys.into_iter().enumerate() {
            if press_once(i, Modifiers::ALT, key)
                && let Some(name) = slots.get(k).copied().flatten()
                && app.can_show(&m.gdi_name, name)
            {
                out.push(Command::UseRecentOn(m.gdi_name.clone(), name.to_owned()));
                edit(out, m, ScreenEdit::Media(true));
                edit(out, m, ScreenEdit::Stage(Section::Media, false));
            }
        }
        insert
    });
    if insert {
        ctx.data_mut(|d| d.insert_temp(focus_typed_id(&m.gdi_name), true));
    }
}

/// The message under the numbers: typed, then sent with Enter or Send. The button reads
/// Hide while the message on the screen is what's typed, and takes it away.
pub(super) fn message_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    shown: &str,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let key = egui::Id::unique(("clock message", m.gdi_name.as_str()));
    let mut typed: String = ui
        .data(|d| d.get_temp(key))
        .unwrap_or_else(|| shown.to_owned());
    // Changed elsewhere (a remote device, the command line, Clear): the field follows,
    // unless something else is being typed in it.
    let seen: String = ui
        .data_mut(|d| {
            d.get_temp_mut_or_default::<Option<String>>(key)
                .replace(shown.to_owned())
        })
        .unwrap_or_default();
    if seen != shown && (typed.trim().is_empty() || typed.trim() == seen) {
        shown.clone_into(&mut typed);
    }
    let showing = !shown.is_empty() && typed.trim() == shown;
    let earlier = app.settings.test_pattern.recent_messages();
    let (label, tip) = if showing {
        (t("pw-message-hide"), t("pw-message-hide-tip"))
    } else {
        (t("pw-message-send"), t("pw-message-send-tip"))
    };
    let list_tip = t("pw-message-earlier-tip");
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        // Both buttons measured, so the row ends where the panel's grid does.
        let send = Btn::new(
            if showing {
                Icon::NotSent
            } else {
                Icon::SendAlt
            },
            &label,
        )
        .min_width(72.0)
        .enabled(showing || !typed.trim().is_empty())
        .tip(&tip);
        // ▾ beside the field: the messages sent before (a click fills the field).
        let list = (!earlier.is_empty()).then(|| Btn::icon(Icon::ChevronDown).tip(&list_tip));
        let list_w = list.as_ref().map_or(0.0, |b| b.width(ui) + gap);
        // Enter is read with the field's focus as the frame began: the field gives the
        // focus up on Enter.
        let field_id = egui::Id::unique(("clock message field", m.gdi_name.as_str()));
        let enter = ui.memory(|mem| mem.has_focus(field_id))
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let resp = ui.add(
            crate::widgets::field(&mut typed)
                .id(field_id)
                .hint_text(t("pw-message-hint"))
                .desired_width(WIDTH - send.width(ui) - gap - list_w),
        );
        if let Some(list) = list {
            let list = list.show(ui);
            egui::Popup::menu(&list)
                .frame(crate::widgets::popup_frame())
                .align(egui::RectAlign::BOTTOM_END)
                .gap(4.0)
                .width(WIDTH)
                .show(|ui| {
                    ui.set_width(WIDTH);
                    for m in &earlier {
                        if crate::widgets::menu_item(ui, m, typed.trim() == *m).clicked() {
                            typed = (*m).to_owned();
                        }
                    }
                });
        }
        let entered = enter || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        let clicked = send.show(ui).clicked();
        if clicked && showing {
            edit(out, m, ScreenEdit::Message(String::new()));
            typed.clear();
        } else if (clicked || entered) && !typed.trim().is_empty() {
            edit(out, m, ScreenEdit::Message(typed.trim().to_owned()));
        }
    });
    ui.data_mut(|d| d.insert_temp(key, typed));
}
