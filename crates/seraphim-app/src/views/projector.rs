//! The Inspector's PJLink tab: connecting a display to the projector showing it, by its
//! address and password, then what the projector says about itself; and its Power row,
//! which the Settings tab has too (design/mockups/projector-power.html).

use egui::{Color32, Id, RichText, Sense, Ui, pos2, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::pjlink::{ERROR_PARTS, Health, Power};
use seraphim_core::projector::{Failure, Phase, Secret, Status, Target, serial_matches};

use crate::app::{Command, SeraphimApp};
use crate::i18n::I18n;
use crate::icons::Icon;
use crate::theme;
use crate::views::inspector::{choice_row, edit_row};
use crate::widgets::{Btn, Kind, caps_heading, field, kv_row, toggle};

/// The most an address field takes: the longest DNS name.
const ADDRESS_MAX: usize = 253;
/// PJLink's longest password.
const PASSWORD_MAX: usize = 32;
/// How long Forget waits for its second click.
const FORGET_SECS: f64 = 3.0;

/// The green of a projector that answers.
pub(crate) const LINKED: Color32 = theme::PREVIEW_GREEN;

/// What's typed in a display's fields, until it's connected.
#[derive(Clone, Default)]
struct Typed {
    address: String,
    password: String,
    /// Shown for a linked projector too, after Change….
    changing: bool,
}

/// The tab for `m`; `gone` when it isn't connected.
pub fn show(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, gone: bool, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("sec-projector"));
    let key = Id::unique(("projector fields", &m.key));
    let typed: Option<Typed> = ui.data(|d| d.get_temp(key));
    let linked = app.projector_address(&m.key);
    match linked.filter(|_| !typed.as_ref().is_some_and(|t| t.changing)) {
        Some(address) => connected(ui, app, m, gone, address, key, out),
        None => fields(ui, app, m, linked, typed.unwrap_or_default(), key, out),
    }
}

/// Address, password and Connect, with why it didn't work.
fn fields(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    linked: Option<&str>,
    mut typed: Typed,
    key: Id,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let trying = app.projector_connecting(&m.key);
    // The address that was tried last here, for what came of it.
    let tried_key = key.with("tried");
    if let Some(a) = trying {
        ui.data_mut(|d| d.insert_temp(tried_key, a.to_owned()));
    }
    let tried: Option<String> = ui.data(|d| d.get_temp(tried_key));
    let failure = tried
        .as_deref()
        .filter(|a| trying.is_none() && *a == typed.address.trim())
        .and_then(|a| app.projector_status(a))
        .and_then(|s| s.failure.as_ref());
    // Connected with the new address or password: back to what the projector says.
    if typed.changing && tried.is_some() && trying.is_none() && failure.is_none() {
        ui.data_mut(|d| {
            d.remove::<Typed>(key);
            d.remove::<String>(tried_key);
        });
        ui.ctx().request_repaint();
        return;
    }

    let label = |ui: &mut Ui, text: String| {
        ui.add_space(4.0);
        ui.label(RichText::new(text).color(theme::TEXT2));
    };
    label(ui, t("k-address"));
    let size = vec2(ui.available_width(), theme::BUTTON_H);
    let a = ui.add_sized(
        size,
        field(&mut typed.address)
            .hint_text(t("projector-address-hint"))
            .char_limit(ADDRESS_MAX),
    );
    label(ui, t("k-pjlink-password"));
    let p = ui
        .horizontal(|ui| {
            // Shown while the eye is held (as of the last frame).
            let eye_key = key.with("eye");
            let seen = ui.data(|d| d.get_temp(eye_key)).unwrap_or(false);
            let w = size.x - theme::BUTTON_H - ui.spacing().item_spacing.x;
            let p = ui.add_sized(
                vec2(w, theme::BUTTON_H),
                field(&mut typed.password)
                    .password(!seen)
                    .char_limit(PASSWORD_MAX),
            );
            let held = Btn::icon(Icon::View)
                .kind(Kind::Quiet)
                .flat()
                .tip(&t("projector-show-password"))
                .show(ui)
                .is_pointer_button_down_on();
            ui.data_mut(|d| d.insert_temp(eye_key, held));
            p
        })
        .inner;
    let enter = (a.lost_focus() || p.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(10.0);
    let ready = trying.is_none() && !typed.address.trim().is_empty();
    let go = t(if trying.is_some() {
        "projector-connecting"
    } else {
        "projector-connect"
    });
    let mut cancelled = false;
    let connect = ui
        .horizontal(|ui| {
            let b = Btn::text(&go).kind(Kind::Primary).enabled(ready).show(ui);
            if linked.is_some() && Btn::text(&t("cancel")).show(ui).clicked() {
                cancelled = true;
            }
            b
        })
        .inner;
    if cancelled {
        ui.data_mut(|d| {
            d.remove::<Typed>(key);
            d.remove::<String>(tried_key);
        });
        clear_undo(ui, p.id);
        return;
    }
    if ready && (enter || connect.clicked()) {
        // Leaves the fields for good: nothing keeps the password but Credential Manager.
        let password = Secret::new(std::mem::take(&mut typed.password));
        clear_undo(ui, p.id);
        out.push(Command::ConnectProjector(
            m.key.clone(),
            typed.address.trim().to_owned(),
            password,
        ));
    }
    if let Some(f) = failure {
        ui.add_space(8.0);
        message(ui, &failure_text(&app.i18n, f), theme::WARNING);
    }
    ui.add_space(10.0);
    note(ui, &t("projector-setup-hint"));
    ui.add_space(6.0);
    note(ui, &t("projector-password-note"));
    ui.data_mut(|d| d.insert_temp(key, typed));
}

/// A text field keeps what was typed for Undo: forgotten with the password.
fn clear_undo(ui: &Ui, field: Id) {
    egui::text_edit::TextEditState::default().store(ui.ctx(), field);
}

/// What the projector says about itself, its power, and Change… and Forget.
fn connected(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    gone: bool,
    address: &str,
    key: Id,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let status = app.projector_status(address);
    if let Some(r) = status.and_then(|s| s.report.as_ref()) {
        for (k, v) in [
            ("k-projector", r.title()),
            ("k-projector-name", r.name.clone()),
        ] {
            if !v.is_empty() {
                kv_row(ui, &t(k), &v);
            }
        }
        if !r.serial.is_empty() {
            let edid = m.edid.as_ref();
            let same = serial_matches(
                &r.serial,
                edid.and_then(|e| e.serial_str.as_deref())
                    .or(m.key.serial_str.as_deref()),
                edid.and_then(|e| e.serial).or(m.key.serial),
            );
            let row = kv_row(ui, &t("k-serial"), &r.serial);
            if same {
                row.on_hover_text(t("projector-serial-matches"));
            }
        }
    }
    kv_row(ui, &t("k-address"), address);
    if let Some(r) = status.and_then(|s| s.report.as_ref()) {
        if !r.class.is_empty() {
            kv_row(
                ui,
                &t("k-protocol"),
                &app.i18n
                    .t_args("projector-class", &[("n", r.class.clone().into())]),
            );
        }
        hours_row(ui, app, r.hours);
        if let Some(h) = r.health {
            for (part, state) in ERROR_PARTS.iter().zip(h) {
                if state != Health::Ok {
                    kv_row(ui, &t(part_id(part)), &t(health_id(state)));
                }
            }
        }
    }
    ui.add_space(8.0);
    // A connected one has these in its Settings tab too.
    caps_heading(ui, &t("k-power"));
    power_rows(ui, app, m, out);
    if gone && status.is_some_and(|s| s.power_now() == Some(Power::On)) {
        ui.add_space(4.0);
        note(ui, &t("projector-on-unseen"));
    }
    ui.add_space(12.0);
    let forget_key = key.with("forget");
    let now = ui.input(|i| i.time);
    let sure = ui
        .data(|d| d.get_temp::<f64>(forget_key))
        .is_some_and(|at| now - at < FORGET_SECS);
    ui.horizontal(|ui| {
        if Btn::text(&t("projector-change")).show(ui).clicked() {
            let typed = Typed {
                address: address.to_owned(),
                password: String::new(),
                changing: true,
            };
            ui.data_mut(|d| {
                d.insert_temp(key, typed);
                d.remove::<String>(key.with("tried"));
            });
        }
        let (text, kind) = if sure {
            ("projector-forget-sure", Kind::Danger)
        } else {
            ("projector-forget", Kind::Normal)
        };
        if Btn::text(&t(text))
            .kind(kind)
            .tip(&t("projector-forget-tip"))
            .show(ui)
            .clicked()
        {
            if sure {
                out.push(Command::ForgetProjector(m.key.clone()));
                ui.data_mut(|d| {
                    d.remove::<f64>(forget_key);
                    d.remove::<Typed>(key);
                });
            } else {
                ui.data_mut(|d| d.insert_temp(forget_key, now));
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(FORGET_SECS));
            }
        }
    });
}

/// The light source's hours, when the projector said.
pub(crate) fn hours_row(ui: &mut Ui, app: &SeraphimApp, hours: Option<u32>) {
    if let Some(h) = hours {
        kv_row(
            ui,
            &app.i18n.t("k-light-source"),
            &app.i18n
                .t_args("projector-hours", &[("n", h.to_string().into())]),
        );
    }
}

/// The linked projector's Power dropdown (or where it's going, and for how long), what
/// went wrong, and Switch On with This Setup.
pub(crate) fn power_rows(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let Some(address) = app.projector_address(&m.key) else {
        return;
    };
    let empty = Status::default();
    let status = app.projector_status(address).unwrap_or(&empty);
    let now = status.power_now();
    let label = t("k-power");
    if let Some(text) = progress(&app.i18n, status) {
        kv_row(ui, &label, &text);
    } else if !cfg!(feature = "apply") {
        kv_row(ui, &label, &now.map_or("—".to_owned(), |p| t(power_id(p))));
    } else if now == Some(Power::On) && !app.standby_allowed(m) {
        kv_row(ui, &label, &t("power-on")).on_hover_text(t("projector-standby-main-tip"));
    } else {
        /// The dropdown's values: DDC/CI's have no meaning here.
        const ON: u16 = 1;
        const STANDBY: u16 = 0;
        const UNKNOWN: u16 = 2;
        let mut options = vec![(ON, t("power-on")), (STANDBY, t("power-standby"))];
        if !app.standby_allowed(m) {
            options.pop();
        }
        let current = match now {
            Some(Power::On | Power::WarmingUp) => ON,
            Some(Power::Standby | Power::Cooling) => STANDBY,
            None => UNKNOWN,
        };
        if !options.iter().any(|(v, _)| *v == current) {
            options.insert(0, (current, now.map_or("—".to_owned(), |p| t(power_id(p)))));
        }
        match choice_row(ui, &label, current, &options, &t("projector-power-tip")) {
            Some(ON) => out.push(Command::PowerProjector(m.key.clone(), Target::On)),
            Some(STANDBY) => out.push(Command::PowerProjector(m.key.clone(), Target::Standby)),
            _ => {}
        }
    }
    if let Some(f) = status
        .failure
        .as_ref()
        .filter(|_| status.phase == Phase::Idle)
    {
        ui.add_space(4.0);
        message(ui, &failure_text(&app.i18n, f), theme::WARNING);
        ui.add_space(4.0);
    }
    if let Some(on) = app.switched_on_with_setup(&m.key) {
        let can = !app.read_only();
        edit_row(ui, &t("k-switch-on-with-setup"), false, |ui| {
            if toggle(ui, on, can)
                .on_hover_text(t("switch-on-with-setup-tip"))
                .clicked()
            {
                out.push(Command::SwitchOnWithSetup(m.key.clone(), !on));
            }
        });
    }
}

/// "Warming up… 0:23" while a projector is on its way.
pub(crate) fn progress(i18n: &I18n, status: &Status) -> Option<String> {
    let (target, since) = status.switching()?;
    let s = since.elapsed().as_secs();
    let id = match target {
        Target::On => "projector-warming",
        Target::Standby => "projector-cooling",
    };
    Some(i18n.t_args(id, &[("time", format!("{}:{:02}", s / 60, s % 60).into())]))
}

fn power_id(p: Power) -> &'static str {
    match p {
        Power::On | Power::WarmingUp => "power-on",
        Power::Standby | Power::Cooling => "power-standby",
    }
}

fn part_id(part: &str) -> &'static str {
    match part {
        "fan" => "projector-part-fan",
        "lamp" => "k-light-source",
        "temperature" => "projector-part-temperature",
        "cover" => "projector-part-cover",
        "filter" => "projector-part-filter",
        _ => "projector-part-other",
    }
}

fn health_id(h: Health) -> &'static str {
    match h {
        Health::Ok => "projector-health-ok",
        Health::Warning => "projector-health-warning",
        Health::Error => "projector-health-error",
    }
}

/// What went wrong, and what to try.
pub(crate) fn failure_text(i18n: &I18n, f: &Failure) -> String {
    i18n.t(match f {
        Failure::BadAddress => "projector-bad-address",
        Failure::NotLocal => "projector-not-local",
        Failure::NoAnswer => "projector-no-answer",
        Failure::NotPjlink => "projector-not-pjlink",
        Failure::NeedsPassword => "projector-needs-password",
        Failure::Refused => "projector-refused",
        Failure::BadPassword => "projector-bad-password",
        Failure::Vault => "projector-vault",
        Failure::Rejected(_) => "projector-rejected",
        Failure::TookTooLong(Target::On) => "projector-slow-on",
        Failure::TookTooLong(Target::Standby) => "projector-slow-standby",
    })
}

/// A small muted paragraph.
fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::small()).color(theme::TEXT3)).wrap());
}

/// A warning sign and a small paragraph beside it.
fn message(ui: &mut Ui, text: &str, color: Color32) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SMALL), Sense::hover());
        Icon::WarningAlt.paint(ui, r, color);
        ui.add(
            egui::Label::new(RichText::new(text).font(theme::small()).color(theme::TEXT2)).wrap(),
        );
    });
}

/// The power button in a disconnected projector's number square, `badge`: switches it on.
/// Yellow while it warms up; a warning sign when it didn't work, a click trying again.
pub(crate) fn power_square(
    ui: &mut Ui,
    app: &SeraphimApp,
    badge: egui::Rect,
    key: &seraphim_core::model::MonitorKey,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let Some(address) = app.projector_address(key) else {
        return;
    };
    let empty = Status::default();
    let status = app.projector_status(address).unwrap_or(&empty);
    let resp = ui.interact(badge, Id::unique(("projector power", key)), Sense::click());
    let busy = progress(&app.i18n, status);
    let (icon, color, tip) = if let Some(text) = busy.clone() {
        (Icon::Power, theme::WARNING, text)
    } else if let Some(f) = &status.failure {
        let why = failure_text(&app.i18n, f);
        let tip = format!("{why}\n{}", t("projector-try-again"));
        (Icon::WarningAlt, theme::WARNING, tip)
    } else {
        let tip = if status.power_now() == Some(Power::On) {
            t("projector-on-unseen")
        } else {
            t("projector-power-on-tip")
        };
        (Icon::Power, theme::TEXT2, tip)
    };
    let color = if resp.hovered() && busy.is_none() {
        theme::TEXT
    } else {
        color
    };
    let c = badge.center();
    let half = theme::ICON / 2.0;
    icon.paint(
        ui,
        egui::Rect::from_min_max(pos2(c.x - half, c.y - half), pos2(c.x + half, c.y + half)),
        color,
    );
    let resp = resp.on_hover_text(tip);
    if busy.is_none()
        && resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    {
        out.push(Command::PowerProjector(key.clone(), Target::On));
    }
}
