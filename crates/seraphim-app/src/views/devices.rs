//! Devices, first in the toolbar, a window as Settings is: the remote's switch, its address, QR code and
//! PIN, and the devices that joined, each with what it may do
//! (docs/proposals/remote-control.md).

use egui::{Align, Color32, Id, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use seraphim_core::model::{Monitor, MonitorKey};
use seraphim_core::remote::devices::{MAX_NAME_CHARS, Role};
use seraphim_core::remote::qr::{QUIET, Qr};
use seraphim_remote::DeviceView;

use crate::app::remote::{Ask, Status, Trouble};
use crate::app::virtuals::Edit;
use crate::app::{Command, SeraphimApp};
use crate::dialogs::window;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, JOINED_POINT, Kind, Square};

/// How wide what's in the window is, points.
const WIDTH: f32 = 328.0;
/// The QR code's side with its quiet zone, points: about 3 cm, read from a hand's
/// distance.
const QR: f32 = 132.0;
/// How tall the list of devices gets before it scrolls.
const LIST_MAX: f32 = 260.0;
/// Between a device and the next.
const DEVICE_GAP: f32 = 10.0;
/// The PIN's size: read across a room.
const PIN_SIZE: f32 = 26.0;
/// In the PIN's place while the server is off.
const NO_PIN: &str = "••••";
/// The dot that says the server is on.
const DOT: f32 = 3.0;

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

/// The window: moved by its header, as Settings is, and as tall as what's in it.
pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let height_id = Id::unique("devices window height");
    let height = ctx
        .data(|d| d.get_temp::<f32>(height_id))
        .unwrap_or(FIRST_H);
    let title = app.i18n.t("devices");
    let size = vec2(WIDTH + 2.0 * PAD, height);
    let builder = window::builder(&ctx, app, WINDOW, &title, size);
    ctx.show_viewport_immediate(window_id(), builder, |ui, _| {
        let panel = egui::CentralPanel::default().frame(egui::Frame::new().fill(window::FILL));
        let needs = panel.show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let header = Rect::from_min_size(rect.min, vec2(rect.width(), window::HEADER_H));
            let mut switched = false;
            let on = app.remote.is_on();
            if window::header(ui, app, header, Icon::Devices, &title, |ui| {
                switched = switch(ui, app, on);
            }) {
                out.push(Command::OpenDevices(false));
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
        if esc || asked {
            out.push(Command::OpenDevices(false));
        }
    });
}

/// The switch, which says Error when Devices couldn't start: its tip says why. Returns
/// whether it was clicked.
fn switch(ui: &mut Ui, app: &SeraphimApp, on: bool) -> bool {
    let t = |id: &str| app.i18n.t(id);
    let (off, tip) = match app.remote.trouble() {
        Some(Trouble::Port) => {
            let port = app.settings.remote.port.to_string();
            let tip = app.i18n.t_args("devices-port", &[("port", port.into())]);
            ("devices-error", tip)
        }
        Some(Trouble::Other) => ("devices-error", t("devices-failed")),
        None => ("devices-disabled", t("devices-switch-tip")),
    };
    crate::widgets::toggle_saying(ui, on, true, &t("devices-enabled"), &t(off))
        .on_hover_text(tip)
        .clicked()
}

/// The Devices button, which opens the window.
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
    if resp.clicked() {
        out.push(Command::OpenDevices(true));
    }
}

fn say(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::small()).color(color)).wrap());
}

fn contents(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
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
            let choices = choices(app);
            egui::ScrollArea::vertical()
                .max_height(LIST_MAX)
                .show(ui, |ui| {
                    for d in devices {
                        device(ui, app, d, &choices, out);
                        ui.add_space(DEVICE_GAP);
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
        }
        ui.add_space(4.0);
        let note = RichText::new(t("devices-certificate"))
            .font(theme::small())
            .color(theme::TEXT3);
        let note = ui.add(egui::Label::new(note).truncate());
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

/// A screen a device may mirror.
struct Choice {
    id: String,
    /// Its number, or a virtual screen's letter.
    sign: String,
    title: String,
    what: Square,
    open: bool,
}

/// The displays, then the virtual screens.
fn choices(app: &SeraphimApp) -> Vec<Choice> {
    let choice = |key: &MonitorKey, sign, m: &Monitor, what| Choice {
        id: key.id(),
        sign,
        title: crate::specs::title(m),
        what,
        open: app.show.is_open_to_devices(&key.id()),
    };
    let displays = app.monitors().iter().filter(|m| m.mirror_of.is_none());
    let mut all: Vec<Choice> = displays
        .map(|m| {
            let what = if app.joined_left(&m.key) {
                Square::Joined
            } else {
                Square::Display
            };
            choice(&m.key, m.number.to_string(), m, what)
        })
        .collect();
    let virtuals = app.virtual_monitors(&[]);
    all.extend((virtuals.iter()).map(|(v, m)| choice(&v.key(), v.letter(), m, Square::Virtual)));
    all
}

/// One device: its header, what's wrong with its screen, what it may do and, when it only
/// mirrors, its screen.
fn device(
    ui: &mut Ui,
    app: &SeraphimApp,
    d: &DeviceView,
    choices: &[Choice],
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    let mirrors = d.role == Role::Watch;
    let id = d.screen.clone().or_else(|| app.watched_by_default());
    let named = choices.iter().find(|c| Some(&c.id) == id.as_ref());
    let now = named.filter(|c| c.open);
    ui.push_id(d.id, |ui| {
        header(ui, app, d, now, out);
        // Only of one that was chosen: with none open to devices, the squares' tips say why.
        if mirrors && d.screen.is_some() && now.is_none() {
            let why = if named.is_some() {
                "devices-screen-shut"
            } else {
                "devices-screen-gone"
            };
            say(ui, &t(why), theme::WARNING_ORANGE);
        }
        ui.horizontal_wrapped(|ui| {
            for (role, label, tip) in [
                (Role::Watch, "devices-mirror", "devices-mirror-tip"),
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
            if mirrors {
                screens(ui, app, d, choices, now, out);
            }
        });
    });
}

/// A device's header, as a tile's: the square of what it shows (`now`), or a remote
/// control's, its name, and its browser and address. At the right, Flash and Disconnect.
fn header(
    ui: &mut Ui,
    app: &SeraphimApp,
    d: &DeviceView,
    now: Option<&Choice>,
    out: &mut Vec<Command>,
) {
    use super::inspector::{BADGE_GAP, HEADER_BADGE, Name, header_badge_font, sub_font};
    let t = |id: &str| app.i18n.t(id);
    let size = vec2(ui.available_width(), HEADER_BADGE);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let badge = Rect::from_min_size(
        rect.min + vec2(HEADER_BADGE * JOINED_POINT, 0.0),
        vec2(HEADER_BADGE, HEADER_BADGE),
    );
    let (fill, stroke) = (super::canvas::NUMBER_FILL, super::canvas::NUMBER_STROKE);
    let empty = |stroke, icon| {
        let square = Stroke::new(1.0, stroke);
        (ui.painter()).rect_stroke(badge, 0.0, square, egui::StrokeKind::Inside);
        let at = Rect::from_center_size(badge.center(), egui::Vec2::splat(theme::ICON));
        Icon::ScreenOff.paint(ui, at, icon);
    };
    match now {
        _ if !d.connected => empty(theme::GONE, theme::GONE),
        _ if d.role == Role::Control => {
            crate::widgets::controller_badge(ui, badge, fill, stroke);
        }
        None => empty(theme::WARNING_ORANGE, theme::WARNING_ORANGE),
        Some(c) => {
            let font = header_badge_font();
            crate::widgets::square_badge(ui, badge, &c.sign, c.what, font, fill, stroke);
            ui.interact(badge, Id::unique(("device shows", d.id)), Sense::hover())
                .on_hover_text(&c.title);
        }
    }

    let row = egui::UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::right_to_left(Align::Center));
    let mut buttons = ui.new_child(row);
    let quiet = |icon| Btn::icon(icon).kind(Kind::Quiet);
    if quiet(Icon::ErrorOutline)
        .tip(&t("devices-disconnect-tip"))
        .show(&mut buttons)
        .clicked()
    {
        out.push(Command::Remote(Ask::Disconnect(d.id)));
    }
    if quiet(Icon::Flash)
        .enabled(d.connected)
        .tip(&t("devices-flash-tip"))
        .show(&mut buttons)
        .clicked()
    {
        out.push(Command::Remote(Ask::Flash(d.id)));
    }
    let right = buttons.min_rect().left() - BADGE_GAP;

    let left = badge.right() + BADGE_GAP;
    let middle = badge.top() + super::canvas::MARKER_DROP + theme::ICON_SMALL / 2.0;
    let name = Name {
        id: Id::unique(("device name", d.id)),
        shown: &d.name,
        typed: &d.name,
        hint: "",
        most: MAX_NAME_CHARS,
        color: if d.connected {
            theme::TEXT
        } else {
            theme::GONE
        },
    };
    let typed = super::inspector::typed_over(ui, app, &name, pos2(left, middle), right);
    if let Some(name) = typed.filter(|n| !n.trim().is_empty()) {
        out.push(Command::Remote(Ask::Rename(d.id, name)));
    }
    let (under, color) = if d.connected {
        let at = super::virtual_screens::reached_line(d.reached.as_slice());
        (at, theme::TEXT3)
    } else {
        (t("devices-away"), theme::GONE)
    };
    let g = crate::widgets::truncated(ui, &under, sub_font(), color, right - left);
    let at = pos2(left, badge.bottom() - g.size().y);
    ui.painter().galley(at, g, color);
}

/// The screens, as their numbers, the virtual ones last by their letters, for a device to
/// mirror one; `now` is marked. Those the audience doesn't see are there, but can't be chosen.
fn screens(
    ui: &mut Ui,
    app: &SeraphimApp,
    d: &DeviceView,
    choices: &[Choice],
    now: Option<&Choice>,
    out: &mut Vec<Command>,
) {
    for c in choices {
        let tip = if c.open {
            "devices-screen-tip"
        } else {
            "devices-screen-off-tip"
        };
        let tip = (app.i18n).t_args(tip, &[("screen", c.title.clone().into())]);
        let on = now.is_some_and(|n| n.id == c.id);
        if crate::widgets::square_choice(ui, &c.sign, c.what, on, c.open)
            .on_hover_text(tip)
            .clicked()
        {
            out.push(Command::Remote(Ask::Screen(d.id, c.id.clone())));
        }
    }
}
