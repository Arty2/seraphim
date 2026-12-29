//! Devices, before Settings in the toolbar, a window as Settings is: the remote's switch, its address, QR code and
//! PIN, and the devices that joined, each with what it may do
//! (docs/proposals/remote-control.md).

use egui::{Align, Color32, Id, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::remote::devices::{MAX_NAME_CHARS, Place, Role};
use seraphim_core::remote::qr::{QUIET, Qr};
use seraphim_core::remote::share::Sends;
use seraphim_core::settings::SettingsSection;
use seraphim_core::virtuals::VirtualScreen;
use seraphim_remote::DeviceView;

use super::inspector::edit_row;
use super::virtual_screens::{show_on, shows, shows_menu};
use crate::app::remote::{Ask, Shows, Status, Trouble};
use crate::app::{Command, SeraphimApp};
use crate::dialogs::window;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

/// How wide what's in the window is, points.
const WIDTH: f32 = 328.0;
/// The QR code's side, with its quiet zone, points, until the address and PIN beside it
/// have been measured: it's as tall as they are.
const QR: f32 = 104.0;
/// How tall the list of devices gets before it scrolls.
const LIST_MAX: f32 = 340.0;
/// Between a device and the next.
const DEVICE_GAP: f32 = 10.0;
/// Above and under a line, besides the room between two rows.
const DIVIDER_ROOM: f32 = 6.0;
/// How many roles a device's row has: Mirror, Share and Control.
const ROLES: f32 = 3.0;
/// The fingerprint's bytes on one line: a quarter of SHA-256's, as half don't fit [`WIDTH`].
const PRINT_BYTES: usize = 8;
/// Above the first device: how far its header's buttons reach over its square.
const HEADROOM: f32 = theme::BUTTON_H / 2.0 - super::canvas::MARKER_DROP - theme::ICON_SMALL / 2.0;
/// The PIN's size: read across a room.
const PIN_SIZE: f32 = 26.0;
/// In the PIN's place while the server is off.
const NO_PIN: &str = "••••";

/// The window's name, for its place, and what of it is kept in egui's memory.
const WINDOW: &str = "devices";
/// Room left and right of what's in it, and under it.
const PAD: f32 = 18.0;
/// Its height before it has been measured, points: about two devices.
const FIRST_H: f32 = 480.0;

pub fn window_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("devices_window")
}

/// While it isn't open: it opens centred on Seraphim's window next time.
pub fn closed(ctx: &egui::Context) {
    window::forget_place(ctx, WINDOW);
}

/// Whether the window is pinned above others, kept while Seraphim runs.
fn pinned_id() -> Id {
    Id::unique("devices window pinned")
}

/// The window: moved by its header, as Settings is, and as tall as what's in it.
pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let height_id = Id::unique("devices window height");
    let height = ctx
        .data(|d| d.get_temp::<f32>(height_id))
        .unwrap_or(FIRST_H);
    let title = app.i18n.t("devices");
    let size = vec2(WIDTH + 2.0 * PAD, height);
    let pinned = ctx
        .data(|d| d.get_temp::<bool>(pinned_id()))
        .unwrap_or(false);
    let mut builder = window::builder(&ctx, app, WINDOW, &title, size);
    // Pinned, it stays above other windows.
    if pinned {
        builder = builder.with_window_level(egui::WindowLevel::AlwaysOnTop);
    }
    // Tips are drawn in this window and cut off at its edge: none wider than what's in it.
    let tooltip_width = ctx.global_style().spacing.tooltip_width;
    ctx.global_style_mut(|s| s.spacing.tooltip_width = WIDTH - PAD);
    window::show(&ctx, window_id(), builder, |ui| {
        // An open menu closes by the same Esc.
        let menu = egui::Popup::is_any_open(ui.ctx());
        let panel = egui::CentralPanel::default().frame(egui::Frame::new().fill(window::FILL));
        let needs = panel.show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let header = Rect::from_min_size(rect.min, vec2(rect.width(), window::HEADER_H));
            let mut switched = false;
            let on = app.remote.is_on();
            let trouble = |ui: &mut Ui, title| trouble_mark(ui, app, title, out);
            let mut pin = pinned;
            // The title's baseline, for the switch's word beside it.
            let g = ui.painter().layout_no_wrap(
                title.clone(),
                egui::FontId::new(window::TITLE_SIZE, theme::semibold()),
                theme::TEXT,
            );
            let line = header.center().y - g.size().y / 2.0 + crate::widgets::baseline(&g);
            if window::header(ui, app, header, Icon::Devices, &title, trouble, |ui| {
                let (icon, tip) = if pinned {
                    (Icon::PinFilled, "devices-unpin-tip")
                } else {
                    (Icon::Pin, "devices-pin-tip")
                };
                let button = Btn::icon(icon).kind(Kind::Quiet).on(pinned);
                if button.tip(&app.i18n.t(tip)).show(ui).clicked() {
                    pin = !pinned;
                }
                // Off takes a second click: it drops every device.
                let sure = Id::unique("devices off");
                let asks = on && crate::widgets::asks(ui, sure);
                let word = app.i18n.t(if asks {
                    "devices-off-sure"
                } else {
                    "devices-enabled"
                });
                let off = app.i18n.t("devices-disabled");
                let click = crate::widgets::toggle_saying(ui, on, true, &word, &off, Some(line))
                    .on_hover_text(app.i18n.t("devices-switch-tip"));
                switched = if on {
                    crate::widgets::ask_first(ui, sure, &click)
                } else {
                    click.clicked()
                };
            }) {
                out.push(Command::OpenDevices(false));
            }
            if pin != pinned {
                ui.data_mut(|d| d.insert_temp(pinned_id(), pin));
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            if switched {
                out.push(Command::Remote(Ask::On(!on)));
            }
            let line = Stroke::new(1.0, theme::LINE);
            ui.painter().hline(rect.x_range(), header.bottom(), line);
            let body = Rect::from_min_size(
                pos2(rect.left() + PAD, header.bottom() + PAD),
                vec2(WIDTH, f32::INFINITY),
            );
            let body = egui::UiBuilder::new().max_rect(body);
            let end = ui
                .scope_builder(body, |ui| {
                    contents(ui, app, out);
                    ui.min_rect().bottom()
                })
                .inner;
            (end + PAD - rect.top()).ceil()
        });
        // Taken up next frame.
        if needs.inner != height {
            ui.ctx().data_mut(|d| d.insert_temp(height_id, needs.inner));
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
        window::edge(ui);
        // A name being typed takes its own Esc.
        let (esc, asked) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.viewport().close_requested(),
            )
        });
        if (esc && !menu) || asked {
            out.push(Command::OpenDevices(false));
        }
    });
    ctx.global_style_mut(|s| s.spacing.tooltip_width = tooltip_width);
}

/// The warning sign right of the title when Devices couldn't start: its tip says why, and a
/// click opens Settings → Debug, which lists what went wrong.
fn trouble_mark(ui: &mut Ui, app: &SeraphimApp, title: Rect, out: &mut Vec<Command>) {
    let tip = match app.remote.trouble() {
        Some(Trouble::Port) => {
            let port = app.settings.remote.port.to_string();
            app.i18n.t_args("devices-port", &[("port", port.into())])
        }
        Some(Trouble::Other) => app.i18n.t("devices-failed"),
        None => return,
    };
    let mark = crate::widgets::warning_mark(ui, title, &tip, Sense::click());
    if mark
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        out.push(Command::OpenSettingsAt(SettingsSection::Debug));
    }
}

/// The Devices button, which opens the window: in the accent while Devices is on, with a
/// dot while a device is connected, or a yellow one when it couldn't start.
pub fn button(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let on = app.remote.is_on();
    let t = |id: &str| app.i18n.t(id);
    let resp = Btn::icon(Icon::Devices)
        .kind(Kind::Quiet)
        .on(on)
        .tip(&t(if on { "devices-on-tip" } else { "devices-tip" }))
        .show(ui);
    if app.remote.trouble().is_some() {
        crate::widgets::notice_on(ui, &resp, theme::WARNING);
    } else if app.remote.has_connected() {
        crate::widgets::notice_on(ui, &resp, theme::accent());
    }
    if resp.clicked() {
        out.push(Command::OpenDevices(true));
    }
}

fn say(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::small()).color(color)).wrap());
}

/// Small text on one line: smaller still rather than wrapped, when it's too wide.
fn one_line(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let mut font = theme::small();
    let wide = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x;
    font.size *= (ui.available_width() / wide).min(1.0);
    let text = RichText::new(text).font(font).color(color);
    ui.add(egui::Label::new(text).extend())
}

fn contents(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let status = app.remote.status();
    // Off, all of it is there, grayed out.
    ui.add_enabled_ui(status.is_some(), |ui| {
        join(ui, app, status.as_ref(), out);
        divider(ui);
        let devices = status.as_ref().map_or(&[][..], |s| &s.devices);
        if !devices.is_empty() {
            egui::ScrollArea::vertical()
                .max_height(LIST_MAX)
                .show(ui, |ui| {
                    // A header's buttons stand higher than its square: the list's top
                    // would cut them off.
                    ui.add_space(HEADROOM);
                    for (i, d) in devices.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(DEVICE_GAP);
                        }
                        device(ui, app, d, devices, out);
                    }
                });
            divider(ui);
        }
        one_line(ui, &t("devices-certificate"), theme::TEXT3)
            .on_hover_text(t("devices-certificate-tip"));
        // What a browser or an app that asks shows, to compare: at the button beside the PIN.
        if certificate_shown(ui)
            && let Some(print) = status
                .as_ref()
                .map(|s| s.fingerprint)
                .filter(|p| !p.is_empty())
        {
            divider(ui);
            let print = RichText::new(fingerprint_lines(print))
                .font(theme::mono_small())
                .color(theme::TEXT2);
            ui.add(egui::Label::new(print).selectable(true));
        }
    });
}

/// Whether the fingerprint is shown, kept while Seraphim runs.
fn certificate_id() -> Id {
    Id::unique("devices certificate shown")
}

fn certificate_shown(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp(certificate_id())).unwrap_or(false)
}

/// A certificate's fingerprint (`87:C0:…`) on lines of [`PRINT_BYTES`] bytes.
fn fingerprint_lines(print: &str) -> String {
    let bytes: Vec<&str> = print.split(':').collect();
    let lines: Vec<String> = bytes.chunks(PRINT_BYTES).map(|c| c.join(":")).collect();
    lines.join(":\n")
}

/// A line across the window between its parts, with room above and under it.
fn divider(ui: &mut Ui) {
    ui.add_space(DIVIDER_ROOM);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    let stroke = Stroke::new(1.0, theme::LINE);
    let across = line.x_range().expand(PAD);
    ui.painter().hline(across, line.center().y, stroke);
    ui.add_space(DIVIDER_ROOM);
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
        // As long as with a PIN, so the code is as large.
        || format!("https://{address}:{port}/#----"),
        |s| format!("https://{address}:{port}/#{}", s.pin),
    );
    ui.horizontal_top(|ui| {
        let height_id = Id::unique("devices address height");
        let height = ui.ctx().data(|d| d.get_temp::<f32>(height_id));
        if let Some(code) = Qr::new(&link) {
            let side = height.unwrap_or(QR);
            let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
            paint_qr(ui, r, &code);
        }
        ui.add_space(6.0);
        let column = ui.vertical(|ui| {
            let top = ui.cursor().top();
            small_heading(ui, &t("devices-address"));
            for a in app.remote.addresses().iter().take(3) {
                let used = *a == address;
                let text = RichText::new(format!("{a}:{port}"))
                    .font(theme::mono_small())
                    .color(if used { theme::TEXT } else { theme::TEXT3 });
                if used {
                    // Copy at the right edge, over the PIN's buttons under it.
                    ui.horizontal(|ui| {
                        ui.label(text);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if Btn::icon(Icon::Copy)
                                .kind(Kind::Quiet)
                                .tip(&t("devices-copy-address-tip"))
                                .show(ui)
                                .clicked()
                            {
                                // With the PIN on a line of its own, hidden here or not.
                                let pin = status.map(|s| format!("\n{}", s.pin));
                                let pin = pin.unwrap_or_default();
                                out.push(Command::CopyText(format!("https://{a}:{port}{pin}")));
                            }
                        });
                    });
                } else if ui
                    .add(egui::Label::new(text).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t("devices-address-tip"))
                    .clicked()
                {
                    out.push(Command::Remote(Ask::Address(*a)));
                }
            }
            ui.add_space(6.0);
            small_heading(ui, &t("devices-pin"));
            pin_row(ui, app, status, out);
            ui.min_rect().bottom() - top
        });
        if height != Some(column.inner) {
            ui.ctx()
                .data_mut(|d| d.insert_temp(height_id, column.inner));
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    });
}

/// A small heading in capitals, with no space above them.
fn small_heading(ui: &mut Ui, text: &str) {
    let g = crate::widgets::caps_galley(ui, text);
    let above =
        crate::widgets::baseline(&g) - theme::label_caps().size * crate::widgets::CAP_HEIGHT;
    let size = vec2(g.size().x, g.size().y - above);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .galley(r.min - vec2(0.0, above), g, theme::TEXT3);
}

/// The PIN, and at the right, over the devices' own buttons, the certificate, New PIN and the eye.
fn pin_row(ui: &mut Ui, app: &SeraphimApp, status: Option<&Status<'_>>, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    ui.horizontal(|ui| {
        let real = status.map(|s| s.pin.to_string());
        // With a device in, the PIN is shown only when asked for; a new one hides again.
        let taken = status.is_some_and(|s| s.devices.iter().any(|d| d.connected));
        let shown_id = Id::unique("devices pin shown");
        let shown = ui.data(|d| d.get_temp::<String>(shown_id));
        let hidden = taken && (shown.is_none() || shown != real);
        let pin = real
            .clone()
            .filter(|_| !hidden)
            .unwrap_or_else(|| NO_PIN.to_owned());
        let font = egui::FontId::monospace(PIN_SIZE);
        let g = ui.painter().layout_no_wrap(pin, font, theme::TEXT);
        let size = vec2(g.size().x, theme::BUTTON_H);
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        // By its digits, not its line, which has room under them.
        let middle = crate::widgets::baseline(&g) - PIN_SIZE * crate::widgets::CAP_HEIGHT / 2.0;
        let at = pos2(r.left(), r.center().y - middle);
        ui.painter().galley(at, g, theme::TEXT);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if taken {
                let (icon, tip) = if hidden {
                    (Icon::View, "devices-show-pin-tip")
                } else {
                    (Icon::ViewOff, "devices-hide-pin-tip")
                };
                if Btn::icon(icon)
                    .kind(Kind::Quiet)
                    .tip(&t(tip))
                    .show(ui)
                    .clicked()
                {
                    // The PIN shown, not just that it is: a new one starts hidden.
                    let show = real.clone().filter(|_| hidden);
                    ui.data_mut(|d| {
                        d.remove::<String>(shown_id);
                        if let Some(pin) = show {
                            d.insert_temp(shown_id, pin);
                        }
                    });
                }
            }
            if Btn::icon(Icon::Renew)
                .kind(Kind::Quiet)
                .tip(&t("devices-new-pin-tip"))
                .show(ui)
                .clicked()
            {
                out.push(Command::Remote(Ask::NewPin));
            }
            let shown = certificate_shown(ui);
            let tip = if shown {
                "devices-hide-certificate-tip"
            } else {
                "devices-show-certificate-tip"
            };
            let button = Btn::icon(Icon::CertificateCheck).kind(Kind::Quiet);
            if button.on(shown).tip(&t(tip)).show(ui).clicked() {
                ui.data_mut(|d| d.insert_temp(certificate_id(), !shown));
                ui.ctx().request_repaint();
            }
        });
    });
}

/// The code on white, filling `r`: its squares are whole pixels, so none is thinner than
/// the others, and what that leaves over is white round them.
fn paint_qr(ui: &Ui, r: Rect, code: &Qr) {
    let px = ui.ctx().pixels_per_point();
    let side = r.width();
    let n = code.size() + 2 * QUIET;
    let square = (side * px / n as f32).floor().max(1.0) / px;
    let at = |v: f32| (v * px).round() / px;
    let corner = pos2(at(r.left()), at(r.top()));
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_size(corner, vec2(side, side)),
        0.0,
        Color32::WHITE,
    );
    let spare = ((side - square * n as f32) / 2.0 * px).floor().max(0.0) / px;
    let inner = corner + vec2(spare, spare);
    // One mesh: separate shapes would be smoothed at their edges, leaving hairlines.
    let mut mesh = egui::Mesh::default();
    for y in 0..code.size() {
        for x in 0..code.size() {
            if code.is_dark(x, y) {
                let min = inner + vec2((x + QUIET) as f32, (y + QUIET) as f32) * square;
                mesh.add_colored_rect(
                    Rect::from_min_size(min, vec2(square, square)),
                    Color32::BLACK,
                );
            }
        }
    }
    p.add(mesh);
}

/// One device: its header, what it mirrors, as in the Inspector's Mode, and whether it
/// controls the show instead. One that was disconnected is its header alone. `all`: every
/// device.
fn device(
    ui: &mut Ui,
    app: &SeraphimApp,
    d: &DeviceView,
    all: &[DeviceView],
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    ui.push_id(d.id, |ui| {
        header(ui, app, d, out);
        if d.blocked {
            return;
        }
        role_row(ui, app, d, out);
        match d.role {
            Role::Watch => {
                edit_row(ui, &t("devices-screen"), false, |ui| {
                    let menu = ui.scope(|ui| mirror_menu(ui, app, d, all, out));
                    menu.response.on_hover_text(t("devices-screen-tip"));
                });
            }
            Role::Share => {
                edit_row(ui, &t("devices-shares"), false, |ui| {
                    turn_button(ui, app, d, out);
                    share_state(ui, app, d);
                });
            }
            Role::Control => {}
        }
        // Kept while the link is lost: it's likely back.
        if sends(d) == Some(Sends::Both) {
            layout_row(ui, app, d, out);
        }
    });
}

/// Turns the camera a quarter clockwise, while the device sends it, by itself or with its
/// screen.
fn turn_button(ui: &mut Ui, app: &SeraphimApp, d: &DeviceView, out: &mut Vec<Command>) {
    if !matches!(sends(d), Some(Sends::Camera | Sends::Both)) {
        return;
    }
    let degrees = u32::from(d.layout.turns % 4) * 90;
    let tip = (app.i18n).t_args("devices-turn-tip", &[("degrees", degrees.into())]);
    let button = Btn::icon(Icon::RotateClockwise).on(degrees != 0).tip(&tip);
    if button.show(ui).clicked() {
        out.push(Command::Remote(Ask::Layout(d.id, d.layout.turned())));
    }
}

/// Where the camera is while the device sends its screen too, and which of them is large:
/// a picture of each, the camera's place filled.
fn layout_row(ui: &mut Ui, app: &SeraphimApp, d: &DeviceView, out: &mut Vec<Command>) {
    let places = [
        (
            Place::TopLeft,
            Icon::InsetTopLeft,
            "devices-camera-top-left",
        ),
        (
            Place::TopRight,
            Icon::InsetTopRight,
            "devices-camera-top-right",
        ),
        (
            Place::BottomLeft,
            Icon::InsetBottomLeft,
            "devices-camera-bottom-left",
        ),
        (
            Place::BottomRight,
            Icon::InsetBottomRight,
            "devices-camera-bottom-right",
        ),
        (Place::Side, Icon::InsetSide, "devices-camera-side"),
    ];
    let mut now = d.layout;
    ui.horizontal(|ui| {
        // As far apart as fills the row, with Swap at its end.
        let n = places.len() as f32;
        let gap = (ui.available_width() - theme::BUTTON_H * (n + 1.0)) / n;
        ui.spacing_mut().item_spacing.x = gap;
        for (place, icon, tip) in places {
            let on = d.layout.place == place;
            if crate::widgets::large_icon(ui, icon, on, &app.i18n.t(tip)).clicked() {
                now.place = place;
            }
        }
        let tip = app.i18n.t("devices-swap-tip");
        let swap = Btn::icon(Icon::Compare).on(d.layout.swapped).tip(&tip);
        if swap.show(ui).clicked() {
            now.swapped = !d.layout.swapped;
        }
    });
    if now != d.layout {
        out.push(Command::Remote(Ask::Layout(d.id, now)));
    }
}

/// What the device is for: one of three, side by side. Control is red, and asks first.
fn role_row(ui: &mut Ui, app: &SeraphimApp, d: &DeviceView, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let sure_key = Id::unique(("device control", d.id));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let w = (ui.available_width() - gap * (ROLES - 1.0)) / ROLES;
        for (role, icon, label, tip) in [
            (
                Role::Watch,
                Icon::Sight,
                "devices-mirror",
                "devices-mirror-tip",
            ),
            (
                Role::Share,
                Icon::VoiceActivate,
                "devices-share",
                "devices-share-role-tip",
            ),
        ] {
            let on = d.role == role;
            let (label, tip) = (t(label), t(tip));
            let can = role == Role::Watch || !d.mirrors_only;
            let tip = if can { tip } else { t("devices-mirrors-only") };
            let button = Btn::new(icon, &label).min_width(w).max_width(w);
            let click = ui.add_enabled_ui(can, |ui| button.on(on).tip(&tip).show(ui));
            if click.inner.clicked() && !on {
                out.push(Command::Remote(Ask::Role(d.id, role)));
            }
        }
        let mirrors_only = t("devices-mirrors-only");
        let on = d.role == Role::Control;
        let asks = !on && crate::widgets::asks(ui, sure_key);
        let label = t(if asks {
            "devices-control-sure"
        } else {
            "devices-control"
        });
        let button = Btn::new(Icon::UserSimulation, &label)
            .min_width(w)
            .max_width(w);
        let button = if asks {
            button.kind(Kind::Danger)
        } else if on {
            button.blend(theme::LIVE_RED, 1.0)
        } else {
            button.tint(Some(theme::LIVE_RED))
        };
        let button = if d.mirrors_only {
            button.tip(&mirrors_only)
        } else {
            button
        };
        let click = ui
            .add_enabled_ui(!d.mirrors_only, |ui| button.show(ui))
            .inner;
        if !on && crate::widgets::ask_first(ui, sure_key, &click) {
            out.push(Command::Remote(Ask::Role(d.id, Role::Control)));
        }
    });
}

/// What device `d` sends now: none while it shares nothing.
fn sends(d: &DeviceView) -> Option<Sends> {
    d.share.as_ref()?.sends
}

/// What comes from a device that may share, and how large, or why nothing does.
fn share_state(ui: &mut Ui, app: &SeraphimApp, d: &DeviceView) {
    let (text, color) = match &d.share {
        None => (app.i18n.t("devices-shares-not"), theme::TEXT3),
        Some(s) if s.lost => (app.i18n.t("devices-shares-lost"), theme::WARNING_ORANGE),
        Some(s) => {
            let now = app.recent_size(&seraphim_core::video::device_source(&d.key));
            let (w, h) = now.unwrap_or_else(|| s.format.size_now(None));
            let size = format!("{w} × {h}");
            let what = s.sends.map(|sends| match sends {
                Sends::Camera => "devices-sends-camera",
                Sends::Screen => "devices-sends-screen",
                Sends::Both => "devices-sends-both",
            });
            let text = what.map_or_else(
                || size.clone(),
                |what| format!("{} · {size}", app.i18n.t(what)),
            );
            (text, theme::TEXT)
        }
    };
    ui.label(RichText::new(text).font(theme::body()).color(color))
        .on_hover_text(app.i18n.t("devices-shares-tip"));
}

/// What device `d` mirrors: what its virtual screen shows, or one that another device has
/// too, or that none has, by its letter.
fn mirror_menu(
    ui: &mut Ui,
    app: &SeraphimApp,
    d: &DeviceView,
    all: &[DeviceView],
    out: &mut Vec<Command>,
) {
    let screen = d.screen.as_deref();
    let shared = all
        .iter()
        .any(|o| o.id != d.id && o.screen.as_deref() == screen);
    let virtual_one = screen.and_then(|id| app.show.virtual_screen(id));
    // Its own: a pick changes that screen, not which one the device has.
    let own = virtual_one.filter(|_| !shared);
    let now = match virtual_one {
        Some(v) if own.is_none() && v.follows.is_none() => Some(Shows::Virtual(v.id())),
        Some(v) => Some(shows(v)),
        None => screen.map(|id| Shows::Display(id.to_owned())),
    };
    let more = app.virtual_monitors(&[]);
    let more = more
        .iter()
        .filter(|(v, _)| v.follows.is_none() && own.is_none_or(|own| own.number != v.number))
        .map(|(v, m)| {
            let label = format!("{} · {}", v.letter(), crate::specs::title(m));
            (Shows::Virtual(v.id()), label)
        });
    let Some(pick) = shows_menu(ui, app, now.as_ref(), more.collect()) else {
        return;
    };
    let change = own.and_then(|own| show_on(own.number, pick.clone()));
    out.push(change.unwrap_or(Command::Remote(Ask::Show(d.id, pick))));
}

/// A device's header, as a tile's: the letter of its virtual screen, or a remote control's
/// square, or what it shares, its name, and its browser and address. At the right Reveal, and the link that
/// says it may connect; while it's away Forget instead, and once disconnected the link broken.
fn header(ui: &mut Ui, app: &SeraphimApp, d: &DeviceView, out: &mut Vec<Command>) {
    use super::inspector::{BADGE_GAP, HEADER_BADGE, Name, header_badge_font, sub_font};
    let t = |id: &str| app.i18n.t(id);
    let size = vec2(ui.available_width(), HEADER_BADGE);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let badge = Rect::from_min_size(rect.min, egui::Vec2::splat(HEADER_BADGE));
    let (fill, stroke) = (super::canvas::NUMBER_FILL, super::canvas::NUMBER_STROKE);
    // Only what's open to devices gets there.
    let controls = d.role == Role::Control;
    let screen = (d.screen.as_deref()).filter(|id| app.show.is_open_to_devices(id));
    let shares = d.role == Role::Share;
    let shut = !controls && !shares && screen.is_none();
    let gone = !d.connected || d.blocked || shut;
    if gone {
        crate::widgets::remote_off_badge(ui, badge, theme::GONE, theme::GONE);
    } else if controls {
        crate::widgets::controller_badge(ui, badge, fill, stroke);
    } else if shares {
        let icon = match sends(d) {
            Some(Sends::Screen | Sends::Both) => Icon::Screen,
            Some(Sends::Camera) | None => Icon::Video,
        };
        crate::widgets::sharer_badge(ui, badge, icon, fill, stroke);
    } else {
        let id = screen.unwrap_or_default();
        // A display's number, when there was no room for a virtual screen.
        let sign = app.show.virtual_screen(id).map_or_else(
            || (app.display_with(id)).map_or_else(String::new, |m| m.number.to_string()),
            VirtualScreen::letter,
        );
        crate::widgets::letter_badge(ui, badge, &sign, header_badge_font(), fill, stroke);
    }

    // On the name's line, as the Inspector's power button.
    let middle = badge.top() + super::canvas::MARKER_DROP + theme::ICON_SMALL / 2.0;
    let line = Rect::from_x_y_ranges(
        rect.x_range(),
        egui::Rangef::point(middle).expand(theme::BUTTON_H / 2.0),
    );
    let row = egui::UiBuilder::new()
        .max_rect(line)
        .layout(Layout::right_to_left(Align::Center));
    let mut buttons = ui.new_child(row);
    let quiet = |icon| Btn::icon(icon).kind(Kind::Quiet);
    let link = if d.blocked {
        (Icon::Unlink, "devices-let-in-tip", Ask::LetIn(d.id))
    } else {
        (Icon::Link, "devices-disconnect-tip", Ask::Disconnect(d.id))
    };
    let away = d.blocked || !d.connected;
    let other = if away {
        (Icon::TrashCan, "devices-forget-tip", Ask::Forget(d.id))
    } else {
        (Icon::Flash, "devices-reveal-tip", Ask::Reveal(d.id))
    };
    // Blocked: the broken link is on, as a switch would be.
    for ((icon, tip, ask), on) in [(link, d.blocked), (other, false)] {
        let tip = t(tip);
        let button = quiet(icon).on(on).tip(&tip);
        if button.show(&mut buttons).clicked() {
            out.push(Command::Remote(ask));
        }
    }
    let right = buttons.min_rect().left() - BADGE_GAP;

    let left = badge.right() + BADGE_GAP;
    let name = Name {
        id: Id::unique(("device name", d.id)),
        shown: &d.name,
        typed: &d.name,
        hint: "",
        most: MAX_NAME_CHARS,
        color: if gone { theme::GONE } else { theme::TEXT },
    };
    let typed = super::inspector::typed_over(ui, app, &name, pos2(left, middle), right);
    if let Some(name) = typed.filter(|n| !n.trim().is_empty()) {
        out.push(Command::Remote(Ask::Rename(d.id, name)));
    }
    let (under, color) = if d.connected && !d.blocked && shut {
        (t("devices-shut"), theme::GONE)
    } else if gone {
        (t("inspector-disconnected"), theme::GONE)
    } else {
        let at = super::virtual_screens::reached_line(d.reached.as_slice());
        (at, theme::TEXT3)
    };
    let g = crate::widgets::truncated(ui, &under, sub_font(), color, right - left);
    let at = pos2(left, badge.bottom() - g.size().y);
    if d.connected && shut {
        let r = Rect::from_min_size(at, g.size());
        ui.interact(r, Id::unique(("device shut", d.id)), Sense::hover())
            .on_hover_text(t("devices-shut-tip"));
    }
    ui.painter().galley(at, g, color);
}
