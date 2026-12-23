//! The Inspector's PJLink tab: connecting a display to the projector showing it, by its
//! address and password, then what the projector says about itself; and its power button
//! (design/mockups/projector-power.html).

use egui::{Color32, Id, RichText, Sense, Ui, pos2, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::pjlink::{ERROR_PARTS, Health, Power};
use seraphim_core::projector::{Failure, Phase, Secret, Status, Target, serial_matches};

use crate::app::{Command, SeraphimApp};
use crate::i18n::I18n;
use crate::icons::Icon;
use crate::theme;
use crate::views::inspector::edit_row;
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

/// The tab for `m`, connected or not.
pub fn show(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    caps_heading(ui, &t("sec-projector"));
    let key = Id::unique(("projector fields", &m.key));
    let typed: Option<Typed> = ui.data(|d| d.get_temp(key));
    let linked = app.projector_address(&m.key);
    match linked.filter(|_| !typed.as_ref().is_some_and(|t| t.changing)) {
        Some(address) => connected(ui, app, m, address, key, out),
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
    let tried: Option<String> = ui.data(|d| d.get_temp(tried_key));
    let refused = tried
        .as_deref()
        .filter(|_| trying.is_none())
        .and_then(|a| app.projector_status(a))
        .and_then(|s| s.refused.as_ref());
    // Said while the address is the one that was tried.
    let same = tried.as_deref() == Some(typed.address.trim().to_lowercase().as_str());
    let failure = refused.filter(|_| same);
    // Connected with the new address or password: back to what the projector says.
    if typed.changing && tried.is_some() && trying.is_none() && refused.is_none() {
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
    // In plain sight: only the operator sees Seraphim's window.
    let p = ui.add_sized(size, field(&mut typed.password).char_limit(PASSWORD_MAX));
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
        out.push(Command::CancelProjector(m.key.clone()));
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
        // Its answer may be there before the next frame.
        let address = typed.address.trim().to_lowercase();
        ui.data_mut(|d| d.insert_temp(tried_key, address));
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
    address: &str,
    key: Id,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let status = app.projector_status(address);
    power_state(ui, app, m, status, out);
    if let Some(r) = status.and_then(|s| s.report.as_ref()) {
        let title = r.title();
        if !title.is_empty() {
            kv_row(ui, &t("k-projector"), &title);
        }
        // Set in the projector itself; the nickname is Seraphim's.
        if !r.name.is_empty() {
            kv_row(ui, &t("k-projector-name"), &r.name);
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
fn hours_row(ui: &mut Ui, app: &SeraphimApp, hours: Option<u32>) {
    if let Some(h) = hours {
        kv_row(
            ui,
            &app.i18n.t("k-light-source"),
            &app.i18n
                .t_args("projector-hours", &[("n", h.to_string().into())]),
        );
    }
}

/// Where a projector that's switching is going, what went wrong, and On with Setup.
fn power_state(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    status: Option<&Status>,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    if let Some(text) = status.and_then(|s| progress(&app.i18n, s)) {
        kv_row(ui, &t("k-power"), &text);
    } else {
        let turn = turn(app, m, status);
        edit_row(ui, &t("k-power"), false, |ui| {
            if toggle(ui, turn.target == Target::Standby, turn.can)
                .on_hover_text(&turn.tip)
                .clicked()
            {
                out.push(Command::PowerProjector(m.key.clone(), turn.target));
            }
        });
    }
    if status.is_some_and(|s| s.muted == Some(true)) {
        kv_row(ui, &t("k-av-mute"), &t("power-on"));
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
    if let Some(f) = status
        .filter(|s| s.phase == Phase::Idle)
        .and_then(|s| s.failure.as_ref())
    {
        ui.add_space(4.0);
        message(ui, &failure_text(&app.i18n, f), theme::WARNING);
    }
}

/// What a click on a projector's power does.
struct Turn {
    target: Target,
    /// Not while it's switching, nor to standby when it shows the main display.
    can: bool,
    tip: String,
}

/// What a click does to the projector showing `m`: to standby while it's on, on while it's
/// off. One not heard from yet is on if Windows sees its display.
fn turn(app: &SeraphimApp, m: &Monitor, status: Option<&Status>) -> Turn {
    let on = match status.and_then(Status::switching) {
        Some((target, _)) => target == Target::On,
        None => match status.and_then(Status::power_now) {
            Some(p) => matches!(p, Power::On | Power::WarmingUp),
            None => app.monitors().iter().any(|c| c.key == m.key),
        },
    };
    let target = if on { Target::Standby } else { Target::On };
    let allowed = target == Target::On || app.standby_allowed(m);
    let progress = status.and_then(|s| progress(&app.i18n, s));
    Turn {
        target,
        can: cfg!(feature = "apply") && allowed && progress.is_none(),
        tip: progress.unwrap_or_else(|| {
            app.i18n.t(match target {
                Target::Standby if !allowed => "projector-standby-main-tip",
                Target::Standby => "projector-standby-tip",
                Target::On => "projector-power-on-tip",
            })
        }),
    }
}

/// Over a connected projector's number square: its power button in the number's place, red,
/// for standby (asked first).
pub(crate) fn standby_square(
    ui: &mut Ui,
    app: &SeraphimApp,
    badge: egui::Rect,
    m: &Monitor,
    out: &mut Vec<Command>,
) {
    let Some(address) = app.projector_address(&m.key) else {
        return;
    };
    let turn = turn(app, m, app.projector_status(address));
    if !turn.can {
        return;
    }
    let id = Id::unique(("projector standby", &m.key));
    let resp = ui
        .interact(badge, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(turn.tip);
    if resp.hovered() {
        let color = match turn.target {
            Target::Standby => theme::DANGER,
            Target::On => theme::WARNING,
        };
        ui.painter()
            .rect_filled(badge, egui::CornerRadius::ZERO, theme::BG3);
        ui.painter().rect_stroke(
            badge,
            egui::CornerRadius::ZERO,
            egui::Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
        let at = egui::Rect::from_center_size(badge.center(), egui::Vec2::splat(theme::ICON));
        Icon::Power.paint(ui, at, color);
    }
    if resp.clicked() {
        out.push(Command::PowerProjector(m.key.clone(), turn.target));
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
        Failure::StillMuted => "projector-still-muted",
        Failure::TookTooLong(Target::On) => "projector-slow-on",
        Failure::TookTooLong(Target::Standby) => "projector-slow-standby",
    })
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

/// Whether the widget has a projector's power button for `m`: linked, and off or on its
/// way. One that's `gone` counts as off.
pub(crate) fn offers_power_on(app: &SeraphimApp, m: &Monitor, gone: bool) -> bool {
    let Some(address) = app.projector_address(&m.key) else {
        return false;
    };
    gone || app.projector_status(address).is_some_and(|s| {
        s.switching().is_some()
            || s.power_now()
                .is_some_and(|p| !matches!(p, Power::On | Power::WarmingUp))
    })
}

/// The power button in a projector's number square, `badge`, while it's off: switches it on.
/// Yellow; a warning sign when something didn't work, with what.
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
    let resp = ui.interact(
        badge,
        Id::unique(("projector power", ui.scope_id(), key)),
        Sense::click(),
    );
    let busy = progress(&app.i18n, status);
    let (icon, color, tip) = if let Some(text) = busy.clone() {
        (Icon::Power, theme::WARNING, text)
    } else if let Some(f) = &status.failure {
        let why = failure_text(&app.i18n, f);
        let tip = format!("{why}\n{}", t("projector-power-on-tip"));
        (Icon::WarningAlt, theme::WARNING, tip)
    } else {
        let tip = if status.power_now() == Some(Power::On) {
            t("projector-on-unseen")
        } else {
            t("projector-power-on-tip")
        };
        (Icon::Power, theme::WARNING, tip)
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
