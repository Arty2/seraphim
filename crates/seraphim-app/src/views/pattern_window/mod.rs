//! The Show panel: what a screen shows, in four sections (Timer, Media, Masks,
//! Patterns), each in Preview or Live, under a header that stays put. Opened from the
//! full window it's docked, a pane left of the canvas beside the soundboard; from the
//! widget it floats, a window of its own beside it; Dock / Float switches while it's
//! open. It works on the selected monitor (its title bar picks another); pinned, it
//! stays on top.
//! Floating, it has no title bar: its header's title row moves it, and its × closes it.
//! It closes with Esc, the canvas's Show button or, floating, its own ×; it stays
//! open while you work elsewhere.

use egui::{Rect, Ui, vec2};
use seraphim_core::model::Monitor;
use seraphim_core::settings::ImageFit;
use seraphim_core::show::{Screen, Section};

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::LiveMark;

mod header;
mod masks;
mod media;
mod patterns;
pub mod timer;

use header::{action_row, composite, title_bar, top_row};
use masks::mask_section;
use media::media_section;
use patterns::pattern_section;
use timer::{clock_section, timer_keys};

/// The content's width: four pattern tiles across. The panel is always this wide.
const WIDTH: f32 = 4.0 * 84.0;

/// How a picture may fill a screen, in the order they're shown (Tile is the media's only).
pub(super) const FITS: [(ImageFit, Icon, &str); 3] = [
    (ImageFit::Fit, Icon::CenterToFit, "fit-fit"),
    (ImageFit::Cover, Icon::FitToHeight, "fit-cover"),
    (ImageFit::Stretch, Icon::Maximize, "fit-stretch"),
];

/// The panel's width, with its padding. The sections' scroll bar floats in the right
/// padding, so everything lines up on both sides.
const PANEL_W: f32 = WIDTH + 2.0 * PAD;

/// The floating panel's tallest, points: taller than any screen, and finite. winit turns
/// a window's largest size into whole pixels for Windows (`ptMaxTrackSize`, an `i32`);
/// an infinite height came out as -1, and the first drag of an edge shrank the panel to
/// a sliver that couldn't be clicked.
const MAX_FLOAT_H: f32 = 8192.0;
/// The floating panel's height when it opens, points: most of a 1080p screen at 150 %.
const FLOAT_H: f32 = 640.0;

/// Docked, egui's line between the panel and the canvas takes a point of its width too.
pub(crate) const DOCKED_W: f32 = PANEL_W + 1.0;

/// Whether a section's content is waiting in Preview, on the screen, or not set.
fn mark_of(s: &Screen, section: Section) -> LiveMark {
    if s.staged.get(section) && s.has(section) {
        LiveMark::Waiting
    } else if s.on_screen(section) {
        // Live, or in Preview with nothing waiting: the screen shows its own.
        LiveMark::Live
    } else {
        LiveMark::None
    }
}

/// Draws one of the panel's sections.
type SectionFn = fn(&mut Ui, &SeraphimApp, &Monitor, &Screen, &mut Vec<Command>);

/// Padding around it.
pub(crate) const PAD: f32 = 14.0;

/// The monitor it works on, and its title: the number as a keycap and the nickname (or
/// model), as `2⃣ Left Dell`.
fn target(app: &SeraphimApp) -> Option<(Monitor, String)> {
    let m = app.pattern_target()?;
    let title = app.i18n.t_args(
        "pattern-window-title",
        &[
            ("n", seraphim_core::show::keycap(m.number).into()),
            ("name", crate::specs::title(&m).into()),
        ],
    );
    Some((m, title))
}

/// Where the floating panel's last title is kept, to find its window by.
fn title_id() -> egui::Id {
    egui::Id::unique("pattern window title")
}

/// Where the floating panel's last window level is kept, to log its changes.
fn level_id() -> egui::Id {
    egui::Id::unique("pattern window level")
}

/// Docked: the pane left of the canvas, beside the soundboard. Call before the canvas.
pub fn docked(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    if !app.patterns_docked() {
        return;
    }
    let Some((m, _)) = target(app) else {
        out.push(Command::OpenPatternWindow(None));
        return;
    };
    let shown = egui::Panel::left("patterns_dock")
        .exact_size(DOCKED_W)
        .resizable(false)
        .frame(panel_frame())
        .show(ui, |ui| panel(ui, app, &m, "patterns_dock_scroll", out));
    // Where it is on the desktop (points): undocked, it floats right there.
    if let Some(window) = ui.ctx().input(|i| i.viewport().inner_rect) {
        let at = window.min + shown.response.rect.min.to_vec2();
        ui.ctx().data_mut(|d| d.insert_temp(docked_at_id(), at));
    }
    escape_closes(ui, out);
}

/// Where the docked panel's top-left corner was last drawn, on the desktop (points).
fn docked_at_id() -> egui::Id {
    egui::Id::unique("show-panel-docked-at")
}

/// Where the person last moved the floating panel to, this session (points).
fn moved_to_id() -> egui::Id {
    egui::Id::unique("show-panel-moved-to")
}

/// The floating panel's own window.
pub fn floating_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("patterns")
}

/// Floating: a window of its own (where the system allows; otherwise egui draws it in
/// Seraphim's window, where it can't be dragged about).
pub fn floating(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    if app.pattern_window.is_none() || app.patterns_docked() {
        // Docked or closed: the next float finds its place afresh.
        ui.ctx().data_mut(|d| d.remove::<egui::Pos2>(float_at_id()));
        return;
    }
    let Some((m, title)) = target(app) else {
        out.push(Command::OpenPatternWindow(None));
        return;
    };
    ui.ctx()
        .data_mut(|d| d.insert_temp(title_id(), title.clone()));
    // Pinned, or while an overlay covers a screen: never under the overlays. Nor under the
    // pinned widget, which would show over it, see-through.
    let on_top = app.pattern_window.as_ref().is_some_and(|w| w.on_top)
        || app.overlays_up()
        || app.widget_pinned();
    let was = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_insert_with(level_id(), || None)
            .replace(on_top)
    });
    if was != Some(on_top) {
        tracing::info!(on_top, "Show panel's window level");
    }
    let mut builder = egui::ViewportBuilder::default()
        .with_title(&title)
        .with_inner_size([PANEL_W, FLOAT_H])
        // Only the height changes.
        .with_min_inner_size([PANEL_W, 240.0])
        .with_max_inner_size([PANEL_W, MAX_FLOAT_H])
        .with_resizable(true)
        // No title bar: the panel's own header moves it and has Close, Dock and Pin. The
        // title names it on the taskbar. Without the running time: Windows paints a window
        // again when its title changes, and this one flashed each second.
        .with_decorations(false)
        // `seraphim-cli focus` opens it without taking the keyboard.
        .with_active(app.pattern_window.as_ref().is_none_or(|w| !w.quiet))
        .with_window_level(if on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        });
    // Each time it starts floating: on the monitor the main window is on, beside it. The
    // same spot every frame after, so a drag isn't undone.
    if let Some(at) = float_at(ui.ctx(), app) {
        builder = builder.with_position(at);
    }
    // Where the system can't give it a window of its own, egui draws one in Seraphim's,
    // in its own window colours: its frame and title bar take the panel's, so the
    // panel is one ground from edge to edge. Put back after.
    let ctx = ui.ctx().clone();
    let style = ctx.embed_viewports().then(|| ctx.global_style());
    if style.is_some() {
        ctx.global_style_mut(|s| {
            s.visuals.window_fill = theme::BG2;
            s.visuals.widgets.open.weak_bg_fill = theme::BG2;
        });
    }
    ui.ctx()
        .show_viewport_immediate(floating_id(), builder, |ui, _| {
            egui::CentralPanel::default()
                .frame(panel_frame())
                .show(ui, |ui| panel(ui, app, &m, "patterns_float_scroll", out));
            // Its top and bottom edges make a window of its own taller or shorter. No line
            // round it: Windows draws one, and at the top, where its line is above the
            // picture and not over it, there were two.
            if !ui.ctx().embed_viewports() {
                height_edges(ui);
                snap_to_side(ui, app);
            }
            if ui.input(|i| i.viewport().close_requested()) {
                out.push(Command::OpenPatternWindow(None));
            }
            // Moved away from where it was put: that's its place the next time it floats.
            let placed = ui.ctx().data(|d| d.get_temp::<egui::Pos2>(float_at_id()));
            if let (Some(now), Some(placed)) =
                (ui.input(|i| i.viewport().outer_rect.map(|r| r.min)), placed)
                && (now - placed).length() > 1.0
            {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(moved_to_id(), now);
                    d.insert_temp(float_at_id(), now);
                });
            }
            escape_closes(ui, out);
        });
    if let Some(style) = style {
        ctx.set_global_style(style);
    }
}

/// Where the floating panel's spot is kept while it floats (egui temp data, points).
fn float_at_id() -> egui::Id {
    egui::Id::unique("show-panel-float-at")
}

/// The floating panel's spot, chosen when it starts floating and kept until it docks or
/// closes: where the person last moved it, else where it was docked, else beside the
/// window ([`seraphim_core::placement::float_panel`]). `None` where the main window's
/// place isn't known (the demo).
fn float_at(ctx: &egui::Context, app: &SeraphimApp) -> Option<egui::Pos2> {
    if let Some(at) = ctx.data(|d| d.get_temp::<egui::Pos2>(float_at_id())) {
        return Some(at);
    }
    let ppp = ctx
        .input(|i| i.viewport().native_pixels_per_point)
        .unwrap_or(1.0);
    let screens: Vec<_> = app
        .monitors()
        .iter()
        .filter(|m| m.mirror_of.is_none())
        .map(|m| m.rect)
        .collect();
    // Its header's middle, by which it's moved, is on a display that's connected now.
    let reachable = |at: &egui::Pos2| {
        let grip = (*at + vec2(PANEL_W / 2.0, PAD + theme::BUTTON_H / 2.0)) * ppp;
        app.is_demo()
            || screens
                .iter()
                .any(|r| r.contains(grip.x.round() as i32, grip.y.round() as i32))
    };
    // Where the person last put it; else, undocked from the full window, where it was
    // docked; else beside the window (the widget).
    let at = ctx
        .data(|d| d.get_temp::<egui::Pos2>(moved_to_id()))
        .filter(reachable)
        .or_else(|| {
            (app.widget.is_none())
                .then(|| ctx.data(|d| d.get_temp::<egui::Pos2>(docked_at_id())))
                .flatten()
                .filter(reachable)
        });
    if let Some(at) = at {
        ctx.data_mut(|d| d.insert_temp(float_at_id(), at));
        return Some(at);
    }
    let window = app.self_rect.filter(|_| !app.is_demo())?;
    let panel = (
        (PANEL_W * ppp).round() as i32,
        (FLOAT_H * ppp).round() as i32,
    );
    let (x, y) = seraphim_core::placement::float_panel(&screens, &window, panel);
    let at = egui::pos2(x as f32 / ppp, y as f32 / ppp);
    ctx.data_mut(|d| d.insert_temp(float_at_id(), at));
    Some(at)
}

/// Let go against a side of its monitor, the floating panel takes the monitor's full
/// height there (less the taskbar), at its own width
/// ([`seraphim_core::placement::snap_to_side`]).
fn snap_to_side(ui: &Ui, app: &SeraphimApp) {
    if ui.input(|i| i.pointer.any_down()) {
        return;
    }
    let Some(now) = app.panel_rect else {
        return;
    };
    let Some(work) = seraphim_win::winlist::work_area(now) else {
        return;
    };
    let ppp = ui
        .input(|i| i.viewport().native_pixels_per_point)
        .unwrap_or(1.0);
    // Its own width, not what Windows' Snap may have made it.
    let width = (PANEL_W * ppp).round() as i32;
    let Some(to) = seraphim_core::placement::snap_to_side(&work, &now, width) else {
        return;
    };
    ui.ctx()
        .send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
            to.x as f32 / ppp,
            to.y as f32 / ppp,
        )));
    ui.ctx()
        .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            PANEL_W,
            to.h as f32 / ppp,
        )));
}

/// The floating panel's top and bottom edges: dragged, it gets taller or shorter (its
/// width is fixed).
fn height_edges(ui: &mut Ui) {
    /// How far in from the edge a drag resizes, in points.
    const EDGE: f32 = 5.0;
    let r = ui.ctx().content_rect();
    let zones = [
        (
            egui::ResizeDirection::North,
            Rect::from_min_max(r.left_top(), egui::pos2(r.right(), r.top() + EDGE)),
            egui::CursorIcon::ResizeNorth,
        ),
        (
            egui::ResizeDirection::South,
            Rect::from_min_max(egui::pos2(r.left(), r.bottom() - EDGE), r.right_bottom()),
            egui::CursorIcon::ResizeSouth,
        ),
    ];
    for (dir, zone, cursor) in zones {
        let id = egui::Id::unique(("patterns-resize", dir as u8));
        let resp = ui.interact(zone, id, egui::Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        // This window's own, not Seraphim's: sent here rather than as a Command, which
        // the main window carries out.
        if resp.drag_started() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }
}

/// The floating panel's window title as last given to it, while it's open and floating.
/// (It carries a running timer, so it's read back rather than worked out again.)
pub fn window_title(ctx: &egui::Context, app: &SeraphimApp) -> Option<String> {
    if app.pattern_window.is_none() || app.patterns_docked() {
        return None;
    }
    ctx.data(|d| d.get_temp(title_id()))
}

/// The panel's frame: padded, except at the bottom, where the sections scroll to the
/// edge.
fn panel_frame() -> egui::Frame {
    let pad = PAD as i8;
    egui::Frame::new()
        .fill(theme::BG2)
        .inner_margin(egui::Margin {
            left: pad,
            right: pad,
            top: pad,
            bottom: 0,
        })
}

fn escape_closes(ui: &Ui, out: &mut Vec<Command>) {
    let esc =
        ui.input(|i| i.key_pressed(egui::Key::Escape)) && !ui.ctx().egui_wants_keyboard_input();
    if esc {
        out.push(Command::Deselect);
        out.push(Command::OpenPatternWindow(None));
    }
}

/// The panel: its header, which stays put (the title bar; Blackout, FTB and Clear All;
/// the Preview and Live pictures side by side, over the Preview toggle with Preview, and
/// Live) and a line, over the four sections, which scroll just under the line. With the pointer over it (and no field typed in), the timer keys
/// work on its monitor ([`timer_keys`]), Enter starts or pauses, and Shift+Space switches
/// the section with the focus between Preview and Live (over the header: all of them).
fn panel(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, scroll_id: &str, out: &mut Vec<Command>) {
    // Tooltips here wrap at the content's width, so they stay inside the panel (a window
    // of its own, or the main window's left side) with its padding clear on each side,
    // and get more room inside. egui reads both from the global style while it shows a
    // tooltip, so they're set for the panel and put back after.
    let ctx = ui.ctx().clone();
    let before = ctx.global_style();
    ctx.global_style_mut(|s| {
        s.spacing.tooltip_width = WIDTH;
        s.spacing.menu_margin = egui::Margin::same(theme::TOOLTIP_MARGIN);
    });
    panel_contents(ui, app, m, scroll_id, out);
    ctx.global_style_mut(|s| {
        s.spacing.tooltip_width = before.spacing.tooltip_width;
        s.spacing.menu_margin = before.spacing.menu_margin;
    });
}

fn panel_contents(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    scroll_id: &str,
    out: &mut Vec<Command>,
) {
    // Not while a field or a focused button has the keyboard. With the pointer over the
    // panel, the Timer's keys work on its screen: digits typed make a countdown, the
    // numpad adjusts it, and the timer keys.
    let free = !ui.ctx().egui_wants_keyboard_input();
    if free && has_keys(app) {
        section_keys(ui.ctx(), app, m, out);
    }
    if free && ui.ui_contains_pointer() {
        app.typed_keys(ui.ctx(), &m.gdi_name, out);
        let frame = ui.ctx().cumulative_frame_nr();
        ui.ctx().data_mut(|d| {
            d.insert_temp(crate::app::typing_id(), (m.gdi_name.clone(), frame));
        });
        // Space over the Media section plays its video (then pauses and plays it).
        let over_media = ui
            .ctx()
            .data(|d| d.get_temp::<Rect>(media_area_id()))
            .zip(ui.ctx().pointer_hover_pos())
            .is_some_and(|(r, p)| r.contains(p));
        if over_media
            && app.pattern_video.is_some()
            && ui.input_mut(|i| crate::app::press_once(i, egui::Modifiers::NONE, egui::Key::Space))
        {
            media::play_pause(app, m, &app.show.screen(&m.key.id()), out);
        }
        timer_keys(ui.ctx(), app, m, out);
    }
    // Enter over the panel starts or pauses its timer.
    let clock = app.show.screen(&m.key.id()).clock;
    if free
        && ui.ui_contains_pointer()
        && clock.is_some()
        && ui.input_mut(|i| crate::app::press_once(i, egui::Modifiers::NONE, egui::Key::Enter))
    {
        edit(out, m, ScreenEdit::StartPause);
    }
    // Alt+Enter over the panel is its Clear Everything.
    if free
        && ui.ui_contains_pointer()
        && ui.input_mut(|i| crate::app::press_once(i, egui::Modifiers::ALT, egui::Key::Enter))
    {
        edit(out, m, ScreenEdit::ClearAll);
    }
    let screen = app.show.screen(&m.key.id());
    let head = ui
        .scope(|ui| {
            ui.set_max_width(WIDTH);
            title_bar(ui, app, m, out);
            ui.add_space(8.0);
            action_row(ui, app, m, &screen, out);
            ui.add_space(8.0);
            composite(ui, app, m, &screen, out);
            ui.add_space(8.0);
            top_row(ui, app, m, &screen, out);
            ui.add_space(8.0);
        })
        .response
        .rect;
    let shift_space = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Space);
    if !ui.ctx().egui_wants_keyboard_input()
        && ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| head.contains(p))
        && ui.input_mut(|i| i.consume_shortcut(&shift_space))
    {
        edit(out, m, ScreenEdit::StageAll(any_live(&screen)));
    }
    // The line under the header; the sections scroll right below it.
    // It runs edge to edge.
    let y = ui.cursor().top();
    ui.painter().hline(
        ui.max_rect().expand2(vec2(PAD, 0.0)).x_range(),
        y,
        egui::Stroke::new(1.0, theme::LINE),
    );
    ui.add_space(1.0);
    let gap = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    // The scroll area reaches into the right padding, where its floating bar is drawn,
    // clear of the sections.
    // A child the panel doesn't grow to hold: counted as content, the padding it reaches
    // into would push the docked panel's edge right, under the canvas.
    let r = ui.available_rect_before_wrap();
    let wide = Rect::from_min_max(r.min, egui::pos2(r.max.x + PAD, r.max.y));
    let mut scroll = ui.new_child(egui::UiBuilder::new().max_rect(wide));
    scroll.set_clip_rect(wide.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink(false)
        .show(&mut scroll, |ui| {
            // The sections keep to the grid: a row ending where the room ends (Start,
            // Mute, the bars' black / white) would otherwise end in the padding.
            ui.set_max_width(r.width());
            ui.spacing_mut().item_spacing.y = gap;
            ui.add_space(PAD);
            body(ui, app, m, &screen, out);
        });
    ui.advance_cursor_after_rect(r);
}

/// Whether anything set on the screen is Live.
fn any_live(s: &Screen) -> bool {
    Section::ALL.iter().any(|x| s.has(*x) && !s.staged.get(*x))
}

/// The four sections, one under another.
fn body(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, screen: &Screen, out: &mut Vec<Command>) {
    ui.set_width(WIDTH);
    let sections: [(SectionFn, Section); 4] = [
        (clock_section, Section::Timer),
        (media_section, Section::Media),
        (mask_section, Section::Mask),
        (pattern_section, Section::Pattern),
    ];
    // Each section's area.
    let mut areas: Vec<(Rect, Section)> = Vec::new();
    // `seraphim-cli focus` moved the focus: scrolled there, once.
    let moves_id = egui::Id::unique("show panel focus moves seen");
    let asked = ui.ctx().data_mut(|d| {
        let seen = d.get_temp_mut_or_default::<u64>(moves_id);
        std::mem::replace(seen, app.focus.moves()) != app.focus.moves()
    });
    for (n, (section, which)) in sections.into_iter().enumerate() {
        // A line between two sections (the section's head adds its own space under it).
        if n > 0 {
            ui.add_space(8.0);
            let y = ui.cursor().top();
            // Edge to edge, as the line under the header (under the floating scroll bar).
            let x = egui::Rangef::new(ui.max_rect().left() - PAD, ui.max_rect().right() + PAD);
            let clip = Rect::from_x_y_ranges(x, ui.clip_rect().y_range());
            // Set, not `with_clip_rect`, which keeps to the scroll area: its left end is cut.
            let mut line = ui.painter().clone();
            line.set_clip_rect(clip);
            line.hline(x, y, egui::Stroke::new(1.0, theme::LINE));
            ui.add_space(2.0);
        }
        let r = ui
            .scope(|ui| section(ui, app, m, screen, out))
            .response
            .rect;
        if app.demo_focus == Some(crate::demo::Focus::Section(which))
            || (asked && app.focus.on(&m.gdi_name) == Some(which))
        {
            ui.scroll_to_rect(r, Some(egui::Align::TOP));
        }
        areas.push((r, which));
    }
    // A picture or video dropped on the Media section: into this screen's Preview media.
    if let Some((media, _)) = areas.iter().find(|(_, s)| *s == Section::Media) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(media_area_id(), *media));
        if app.patterns_docked() {
            // Docked, the drop also reaches the main window's own handling: it leaves
            // this one alone.
            ui.ctx()
                .data_mut(|d| d.insert_temp(media_drop_id(), *media));
        }
        let dropped = ui.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| crate::app::media::is_media_file(p))
        });
        if let Some(path) = dropped
            && crate::app::media::file_drag_pos(ui.ctx()).is_some_and(|p| media.contains(p))
        {
            out.push(Command::DropMedia(m.gdi_name.clone(), path));
        }
    }
    // The section the pointer enters gets the focus: its switch outlined, and Ctrl+Enter,
    // Ctrl+Shift+Enter ([`section_keys`]) and Shift+Space for it.
    let over = ui
        .ctx()
        .pointer_hover_pos()
        .and_then(|p| areas.iter().find(|(r, _)| r.contains(p)))
        .map(|(_, which)| *which);
    // Only when it moves, or the wheel moves the sections under it: a pointer at rest
    // doesn't take the focus back from `seraphim-cli focus`, which scrolls here itself.
    let moved = ui.input(|i| {
        i.pointer.hover_pos().is_none()
            || i.pointer.delta() != egui::Vec2::ZERO
            || i.smooth_scroll_delta() != egui::Vec2::ZERO
    });
    if moved && app.focus.is_new(over) {
        out.push(Command::PointerInSection(over));
    }
    let shift_space = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Space);
    if !ui.ctx().egui_wants_keyboard_input()
        && has_keys(app)
        && let Some(which) = app.focus.on(&m.gdi_name)
        && ui.input_mut(|i| i.consume_shortcut(&shift_space))
    {
        edit(out, m, ScreenEdit::Stage(which, !screen.staged.get(which)));
    }
    // Room under the last row, so scrolled to the end it isn't cut by the pane's edge
    // (or the selected tile's outline, drawn outside it).
    ui.add_space(PAD);
}

/// Whether the focused section's keys are the panel's: docked, they'd be the main window's
/// too, so the pointer tells whose they are.
fn has_keys(app: &SeraphimApp) -> bool {
    !app.patterns_docked() || app.focus.takes_keys()
}

/// The focused section's keys: Ctrl+Enter puts it Live (when it has something),
/// Ctrl+Shift+Enter in Preview. Before the Timer's keys, whose Ctrl+Enter resets it.
pub(crate) fn section_keys(
    ctx: &egui::Context,
    app: &SeraphimApp,
    m: &Monitor,
    out: &mut Vec<Command>,
) {
    let s = app.show.screen(&m.key.id());
    let Some(which) = app.focus.on(&m.gdi_name) else {
        return;
    };
    let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
    let (preview, live) = ctx.input_mut(|i| {
        let preview = i.consume_key(ctrl_shift, egui::Key::Enter);
        // Exactly Ctrl: egui would take Ctrl+Shift for it too.
        let live = !preview
            && !i.modifiers.shift
            && i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter);
        (preview, live)
    });
    if preview {
        edit(out, m, ScreenEdit::Stage(which, true));
    } else if live && s.has(which) {
        edit(out, m, ScreenEdit::Stage(which, false));
    }
}

/// The Media section's area last drawn, for Space over it.
fn media_area_id() -> egui::Id {
    egui::Id::unique("show panel media area")
}

/// The frame the Media section's picture was last drawn in view: its copy of a video or
/// camera plays only then ([`SeraphimApp::sync_live_video`]).
pub fn media_in_view_id() -> egui::Id {
    egui::Id::unique("show panel media in view")
}

/// The docked panel's Media section, where a dropped file goes to its screen.
pub fn media_drop_id() -> egui::Id {
    egui::Id::unique("show panel media drop")
}

fn edit(out: &mut Vec<Command>, m: &Monitor, e: ScreenEdit) {
    out.push(Command::Screen(m.gdi_name.clone(), e));
}

/// `tex` fitted inside `r`, centred, keeping its shape.
fn fit_image(ui: &Ui, r: Rect, tex: &egui::TextureHandle) {
    let [w, h] = tex.size();
    let k = (r.width() / w.max(1) as f32).min(r.height() / h.max(1) as f32);
    let at = Rect::from_center_size(r.center(), vec2(w as f32 * k, h as f32 * k));
    ui.painter().image(
        tex.id(),
        at,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// `tex` as screen `size` will show it, with its fit and scale: the screen's shape
/// fitted in `r` (black around), the picture laid on it and cut to it. Tile shows one
/// copy, fitted.
fn screen_image(
    ui: &Ui,
    r: Rect,
    size: (i32, i32),
    tex: &egui::TextureHandle,
    tp: &seraphim_core::settings::TestPatternSettings,
    flip: seraphim_core::settings::MediaFlip,
    ground: egui::Color32,
) {
    let offset = (tp.offset_x, tp.offset_y);
    let (sw, sh) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let k = (r.width() / sw).min(r.height() / sh);
    let screen = Rect::from_center_size(r.center(), vec2(sw * k, sh * k));
    ui.painter()
        .rect_filled(screen, egui::CornerRadius::ZERO, ground);
    let [w, h] = tex.size();
    let drawn = super::canvas::media_size(
        (w as f32, h as f32),
        (screen.width(), screen.height()),
        tp.fit,
        tp.scale_pct as f32 / 100.0,
        tp.rotation_deg,
    );
    super::canvas::turned_image(
        &ui.painter().with_clip_rect(screen),
        tex.id(),
        screen.center() + vec2(offset.0 as f32, offset.1 as f32) * k,
        drawn,
        tp.rotation_deg,
        flip,
    );
}

/// The ground round a picture or video on its screen: black, or white when the Media
/// section's black / white says so.
fn media_ground(s: &Screen) -> egui::Color32 {
    if s.media_white {
        egui::Color32::WHITE
    } else {
        egui::Color32::BLACK
    }
}

/// An empty place: the crossed "nothing" square's look.
fn placeholder(ui: &Ui, r: Rect) {
    super::patterns::paint_preview(ui, r, None);
}

/// A picture's outline: accent while it's on the screen, lighter while hovered.
fn frame(ui: &Ui, r: Rect, on: bool, hovered: bool) {
    let (width, color) = if on {
        (2.0, theme::accent())
    } else if hovered {
        (1.0, theme::TEXT2)
    } else {
        (1.0, theme::LINE2)
    };
    ui.painter().rect_stroke(
        r,
        egui::CornerRadius::ZERO,
        egui::Stroke::new(width, color),
        egui::StrokeKind::Inside,
    );
}
