//! Devices, first in the toolbar: the remote's switch, its address, QR code and
//! PIN, and the devices that joined, each with what it may do
//! (docs/proposals/remote-control.md).

use egui::{Align, Color32, Id, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::model::MonitorKey;
use seraphim_core::remote::devices::{MAX_NAME_CHARS, Role};
use seraphim_core::remote::qr::{QUIET, Qr};
use seraphim_remote::DeviceView;

use crate::app::remote::{Ask, Status, Trouble};
use crate::app::virtuals::Edit;
use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

/// The popover's width, points (inside its frame).
const WIDTH: f32 = 328.0;
/// The QR code's side with its quiet zone, points: about 3 cm, read from a hand's
/// distance.
const QR: f32 = 132.0;
/// How tall the list of devices gets before it scrolls.
const LIST_MAX: f32 = 260.0;
/// The PIN's size: read across a room.
const PIN_SIZE: f32 = 26.0;
/// In the PIN's place while the server is off.
const NO_PIN: &str = "••••";
/// The dot that says the server is on.
const DOT: f32 = 3.0;

/// The popover's id, for the app to know it's open.
pub fn popup_id() -> Id {
    Id::unique("devices_popup")
}

/// Esc closes the panel, and does nothing else then: called before anything else reads the
/// keys. In a name being typed it's the field's.
pub fn escape_closes(ctx: &egui::Context) {
    if egui::Popup::is_id_open(ctx, popup_id())
        && !ctx.text_edit_focused()
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        egui::Popup::close_id(ctx, popup_id());
    }
}

/// The Devices button and its popover.
pub fn button(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let on = app.remote.is_on();
    let t = |id: &str| app.i18n.t(id);
    let resp = Btn::icon(Icon::Devices)
        .tip(&t(if on { "devices-on-tip" } else { "devices-tip" }))
        .show(ui);
    if on || app.remote.trouble().is_some() {
        let color = if on {
            theme::accent()
        } else {
            theme::WARNING_ORANGE
        };
        let at = resp.rect.right_top() + vec2(-6.0, 6.0);
        ui.painter().circle_filled(at, DOT, color);
    }
    egui::Popup::menu(&resp)
        .id(popup_id())
        .gap(4.0)
        .width(WIDTH)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(crate::widgets::popup_frame().inner_margin(12))
        .show(|ui| {
            ui.set_width(WIDTH);
            popover(ui, app, out);
        });
}

fn say(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::small()).color(color)).wrap());
}

fn popover(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let on = app.remote.is_on();
    ui.horizontal(|ui| {
        crate::widgets::caps_heading(ui, &t("devices"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if Btn::icon(Icon::Close)
                .kind(Kind::Quiet)
                .tip(&t("close"))
                .show(ui)
                .clicked()
            {
                ui.close();
            }
            if crate::widgets::toggle(ui, on, true)
                .on_hover_text(t("devices-switch-tip"))
                .clicked()
            {
                out.push(Command::Remote(Ask::On(!on)));
            }
        });
    });
    ui.add_space(4.0);
    match app.remote.trouble() {
        Some(Trouble::Port) => {
            let port = app.settings.remote.port;
            let text = app
                .i18n
                .t_args("devices-port", &[("port", port.to_string().into())]);
            say(ui, &text, theme::WARNING_ORANGE);
        }
        Some(Trouble::Other) => say(ui, &t("devices-failed"), theme::WARNING_ORANGE),
        None => {}
    }
    let status = app.remote.status();
    // Off, all of it is there, grayed out.
    ui.add_enabled_ui(status.is_some(), |ui| {
        join(ui, app, status.as_ref(), out);
        ui.add_space(8.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        let stroke = Stroke::new(1.0, theme::LINE);
        ui.painter().hline(line.x_range(), line.center().y, stroke);
        ui.add_space(4.0);
        let devices = status.as_ref().map_or(&[][..], |s| &s.devices);
        if !devices.is_empty() {
            egui::ScrollArea::vertical()
                .max_height(LIST_MAX)
                .show(ui, |ui| {
                    for d in devices {
                        device(ui, app, d, out);
                        ui.add_space(6.0);
                    }
                });
            ui.add_space(4.0);
        }
        // Set up in the Inspector, which opens on it.
        if Btn::new(Icon::Add, &t("virtual-add"))
            .min_width(ui.available_width())
            .tip(&t("virtual-add-tip"))
            .show(ui)
            .clicked()
        {
            out.push(Command::Virtual(Edit::Add));
            ui.close();
        }
        ui.add_space(4.0);
        let note = RichText::new(t("devices-certificate"))
            .font(theme::small())
            .color(theme::TEXT3);
        let note = ui.add(egui::Label::new(note).wrap());
        if let Some(s) = &status {
            note.on_hover_text(app.i18n.t_args(
                "devices-certificate-tip",
                &[("print", s.fingerprint.into())],
            ));
        }
    });
}

/// How a device gets in: the QR code, with the address and the PIN beside it. Without
/// `status` it's off: the code leads nowhere, and the PIN is dots.
fn join(ui: &mut Ui, app: &SeraphimApp, status: Option<&Status<'_>>, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let Some(address) = app.remote.address() else {
        say(ui, &t("devices-no-network"), theme::TEXT2);
        return;
    };
    let port = status.map_or(app.settings.remote.port, |s| s.port.into());
    let link = status.map_or_else(
        || format!("https://{address}:{port}/"),
        |s| format!("https://{address}:{port}/#{}", s.pin),
    );
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(QR, QR), Sense::hover());
        if let Some(code) = Qr::new(&link) {
            paint_qr(ui, r, &code);
        }
        ui.add_space(6.0);
        ui.vertical(|ui| {
            // Its capitals level with the top of the code's white edge.
            small_heading(ui, &t("devices-address"));
            for a in app.remote.addresses().iter().take(3) {
                let used = *a == address;
                let text = RichText::new(format!("{a}:{port}"))
                    .font(theme::mono_small())
                    .color(if used { theme::TEXT } else { theme::TEXT3 });
                let resp = ui.add(egui::Label::new(text).sense(Sense::click()));
                if !used
                    && resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(t("devices-address-tip"))
                        .clicked()
                {
                    out.push(Command::Remote(Ask::Address(*a)));
                }
            }
            if let Some(name) = app.remote.local_name() {
                let text = RichText::new(format!("{name}:{port}"))
                    .font(theme::mono_small())
                    .color(theme::TEXT3);
                ui.add(egui::Label::new(text).truncate());
            }
            ui.add_space(6.0);
            small_heading(ui, &t("devices-pin"));
            pin_row(ui, app, status, &link, out);
        });
    });
}

/// A small gray heading, with no space above its capitals.
fn small_heading(ui: &mut Ui, text: &str) {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::small(), theme::TEXT3);
    let above = crate::widgets::baseline(&g) - theme::small().size * crate::widgets::CAP_HEIGHT;
    let size = vec2(g.size().x, g.size().y - above);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .galley(r.min - vec2(0.0, above), g, theme::TEXT3);
}

/// The PIN, New PIN and Share, their middles on one line.
fn pin_row(
    ui: &mut Ui,
    app: &SeraphimApp,
    status: Option<&Status<'_>>,
    link: &str,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    ui.horizontal(|ui| {
        let pin = status.map_or_else(|| NO_PIN.to_owned(), |s| s.pin.to_string());
        let font = egui::FontId::monospace(PIN_SIZE);
        let g = ui.painter().layout_no_wrap(pin, font, theme::TEXT);
        let size = vec2(g.size().x, theme::BUTTON_H);
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        // By its digits, not its line, which has room under them.
        let middle = crate::widgets::baseline(&g) - PIN_SIZE * crate::widgets::CAP_HEIGHT / 2.0;
        let at = pos2(r.left(), r.center().y - middle);
        ui.painter().galley(at, g, theme::TEXT);
        if Btn::icon(Icon::Renew)
            .kind(Kind::Quiet)
            .tip(&t("devices-new-pin-tip"))
            .show(ui)
            .clicked()
        {
            out.push(Command::Remote(Ask::NewPin));
        }
        if Btn::icon(Icon::Share)
            .kind(Kind::Quiet)
            .tip(&t("devices-share-tip"))
            .show(ui)
            .clicked()
        {
            out.push(Command::CopyText(link.to_owned()));
        }
    });
}

/// The code on white, its squares on whole pixels, so none is thinner than the others.
fn paint_qr(ui: &Ui, r: Rect, code: &Qr) {
    let px = ui.ctx().pixels_per_point();
    let n = code.size() + 2 * QUIET;
    let square = (r.width() * px / n as f32).floor().max(1.0) / px;
    let side = square * n as f32;
    let at = |v: f32| (v * px).round() / px;
    // From the top left corner, which the text beside it lines up with.
    let corner = pos2(at(r.left()), at(r.top()));
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_size(corner, vec2(side, side)),
        0.0,
        Color32::WHITE,
    );
    // One mesh: separate shapes would be smoothed at their edges, leaving hairlines.
    let mut mesh = egui::Mesh::default();
    for y in 0..code.size() {
        for x in 0..code.size() {
            if code.is_dark(x, y) {
                let min = corner + vec2((x + QUIET) as f32, (y + QUIET) as f32) * square;
                mesh.add_colored_rect(
                    Rect::from_min_size(min, vec2(square, square)),
                    Color32::BLACK,
                );
            }
        }
    }
    p.add(mesh);
}

/// One device: its name, what it may do and, when it only watches, its screen.
fn device(ui: &mut Ui, app: &SeraphimApp, d: &DeviceView, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    ui.push_id(d.id, |ui| {
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(8.0, theme::BUTTON_H), Sense::hover());
            let color = if d.connected {
                theme::preview()
            } else {
                theme::LINE2
            };
            ui.painter().circle_filled(dot.center(), DOT, color);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Btn::icon(Icon::Close)
                    .kind(Kind::Quiet)
                    .tip(&t("devices-disconnect-tip"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::Remote(Ask::Disconnect(d.id)));
                }
                if Btn::icon(Icon::Flash)
                    .kind(Kind::Quiet)
                    .enabled(d.connected)
                    .tip(&t("devices-flash-tip"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::Remote(Ask::Flash(d.id)));
                }
                let key = Id::unique(("device name", d.id));
                let typed = crate::widgets::name_field(ui, key, &d.name, "", MAX_NAME_CHARS);
                if let Some(name) = typed.filter(|n| !n.trim().is_empty()) {
                    out.push(Command::Remote(Ask::Rename(d.id, name)));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0 + ui.spacing().item_spacing.x);
            for (role, label, tip) in [
                (Role::Watch, "devices-watch", "devices-watch-tip"),
                (Role::Control, "devices-control", "devices-control-tip"),
            ] {
                if Btn::text(&t(label))
                    .on(d.role == role)
                    .tip(&t(tip))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::Remote(Ask::Role(d.id, role)));
                }
            }
            if d.role == Role::Watch {
                screens(ui, app, d, out);
            }
        });
        if !d.connected {
            ui.horizontal(|ui| {
                ui.add_space(8.0 + ui.spacing().item_spacing.x);
                say(ui, &t("devices-away"), theme::TEXT3);
            });
        }
    });
}

/// The screens, as their numbers, the virtual ones last by their letters, for a Watch device to show one;
/// that one is marked. Those the audience doesn't see are there, but can't be chosen.
fn screens(ui: &mut Ui, app: &SeraphimApp, d: &DeviceView, out: &mut Vec<Command>) {
    let mut shown: Vec<_> = app
        .monitors()
        .iter()
        .filter(|m| m.mirror_of.is_none())
        .map(|m| (m.key.clone(), m.number.to_string(), crate::specs::title(m)))
        .collect();
    for (v, m) in app.virtual_monitors(&[]) {
        shown.push((v.key(), v.letter(), crate::specs::title(&m)));
    }
    let open = |k: &MonitorKey| app.show.is_open_to_devices(&k.id());
    let now = d.screen.clone().or_else(|| app.watched_by_default());
    for (key, number, title) in shown {
        let id = key.id();
        let open = open(&key);
        let tip = |id| app.i18n.t_args(id, &[("screen", title.clone().into())]);
        let choice = ui
            .add_enabled_ui(open, |ui| {
                let remote = app.virtual_of(&key).is_some();
                let on = open && now.as_ref() == Some(&id);
                crate::widgets::square_choice(ui, &number, remote, on)
            })
            .inner;
        if choice
            .on_hover_text(tip("devices-screen-tip"))
            .on_disabled_hover_text(tip("devices-screen-off-tip"))
            .clicked()
        {
            out.push(Command::Remote(Ask::Screen(d.id, id)));
        }
    }
}
