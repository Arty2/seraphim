//! What Settings and Devices share: a window of its own without a title bar, whose header
//! moves it, over Seraphim's or off it to another display.

use egui::{Align, Align2, Color32, Id, Layout, Rect, Stroke, Ui, UiBuilder, pos2, vec2};

use crate::app::SeraphimApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind};

pub const HEADER_H: f32 = 50.0;
/// The header title's size, points.
pub const TITLE_SIZE: f32 = 14.5;
pub const FILL: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);

/// Where window `name` starts, in points, kept until it closes.
fn place_id(name: &str) -> Id {
    Id::unique((name, "window at"))
}

/// Forgets where window `name` was, so it opens centred on Seraphim's next time.
pub fn forget_place(ctx: &egui::Context, name: &str) {
    ctx.data_mut(|d| d.remove::<egui::Pos2>(place_id(name)));
}

/// The window centred on Seraphim's, chosen when it opens and kept so a drag isn't undone.
/// `None` where Seraphim's place isn't known (the demo): the system picks.
fn place(
    ctx: &egui::Context,
    app: &SeraphimApp,
    name: &str,
    size: egui::Vec2,
) -> Option<egui::Pos2> {
    if let Some(at) = ctx.data(|d| d.get_temp::<egui::Pos2>(place_id(name))) {
        return Some(at);
    }
    let window = app.self_rect.filter(|_| !app.is_demo())?;
    let ppp = ctx.pixels_per_point();
    let window = Rect::from_min_size(
        pos2(window.x as f32, window.y as f32) / ppp,
        vec2(window.w as f32, window.h as f32) / ppp,
    );
    // Never past Seraphim's corner, where there may be no display. It may be left of or above
    // the main one: less than 0.
    let at = (window.center() - size / 2.0).max(window.min);
    ctx.data_mut(|d| d.insert_temp(place_id(name), at));
    Some(at)
}

/// Window `name`, of `size`: it isn't resized by hand.
pub fn builder(
    ctx: &egui::Context,
    app: &SeraphimApp,
    name: &str,
    title: &str,
    size: egui::Vec2,
) -> egui::ViewportBuilder {
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_resizable(false)
        // No title bar: the header moves it and has Close.
        .with_decorations(false)
        .with_window_level(if app.overlays_up() {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        });
    // The same spot every frame, so a drag isn't undone.
    match place(ctx, app, name, size) {
        Some(at) => builder.with_position(at),
        None => builder,
    }
}

/// Draws the window. Where the system can't give it one of its own, egui draws it in
/// Seraphim's: its frame takes the window's ground then, with no edge of another colour.
pub fn show(
    ctx: &egui::Context,
    id: egui::ViewportId,
    builder: egui::ViewportBuilder,
    mut contents: impl FnMut(&mut Ui),
) {
    let style = ctx.embed_viewports().then(|| ctx.global_style());
    if style.is_some() {
        ctx.global_style_mut(|s| {
            s.visuals.window_fill = FILL;
            s.spacing.window_margin = egui::Margin::ZERO;
        });
    }
    ctx.show_viewport_immediate(id, builder, |ui, _| contents(ui));
    if let Some(style) = style {
        ctx.set_global_style(style);
    }
}

/// The header: the icon and the title, what `beside` puts right of the title drawn there,
/// then `extra` right to left before Close, all their middles on one line. Returns whether
/// Close was clicked.
pub fn header(
    ui: &mut Ui,
    app: &SeraphimApp,
    rect: Rect,
    icon: Icon,
    title: &str,
    beside: impl FnOnce(&mut Ui, Rect),
    extra: impl FnOnce(&mut Ui),
) -> bool {
    // In a window of its own the header moves it, anywhere the controls aren't (they're
    // added after, so they take the pointer first). Dragged past Seraphim's window or off
    // it to another display, it goes with the pointer.
    if !ui.ctx().embed_viewports() {
        let id = Id::unique((title, "moves the window"));
        let grab = ui.interact(rect, id, egui::Sense::drag());
        if grab.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }
    let at = Rect::from_min_size(
        pos2(rect.left() + 18.0, rect.center().y - 9.0),
        vec2(18.0, 18.0),
    );
    icon.paint(ui, at, theme::TEXT);
    let drawn = ui.painter().text(
        pos2(at.right() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        egui::FontId::new(TITLE_SIZE, theme::semibold()),
        theme::TEXT,
    );
    beside(ui, drawn);
    let controls = rect.with_max_x(rect.right() - 8.0);
    let row = UiBuilder::new()
        .max_rect(controls)
        .layout(Layout::right_to_left(Align::Center));
    ui.scope_builder(row, |ui| {
        let close = Btn::icon(Icon::Close)
            .kind(Kind::Quiet)
            .tip(&app.i18n.t("close"))
            .show(ui)
            .clicked();
        extra(ui);
        close
    })
    .inner
}

/// The line round a window of its own, which has no edge without a title bar.
pub fn edge(ui: &Ui) {
    if !ui.ctx().embed_viewports() {
        // Not along the top: a frameless window has Windows's own line there, and a second
        // one under it reads as a double border.
        let r = ui.ctx().content_rect().shrink(0.5);
        let stroke = Stroke::new(1.0, theme::LINE2);
        let p = ui.painter();
        p.vline(r.left(), r.y_range(), stroke);
        p.vline(r.right(), r.y_range(), stroke);
        p.hline(r.x_range(), r.bottom(), stroke);
    }
}
