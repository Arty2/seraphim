//! Custom window chrome (PLAN.md §5 "Custom chrome", mockups `.tb`): the toolbar doubles
//! as the title bar, plus resize edges and the changelog popover.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CursorIcon, Frame, Id, Layout, Panel, Rect, ResizeDirection, Sense, Ui,
    UiBuilder, Vec2, pos2, vec2,
};
use seraphim_core::settings::{PREVIEW_FPS, View};

use crate::app::{Command, SeraphimApp};
use crate::dialogs::settings::tip_with_keys;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, divider, menu_item, popup_frame};
use seraphim_core::keymap::Action;

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// Room the window buttons take at the toolbar's right end, with its margin.
const WINDOW_BUTTONS_W: f32 = 3.0 * (theme::BUTTON_H + 8.0) + 8.0;

pub fn toolbar(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    Panel::top("toolbar")
        .exact_size(theme::TOOLBAR_H)
        .resizable(false)
        .frame(Frame::new().fill(theme::BG2))
        .show(ui, |ui| toolbar_contents(ui, app, out));
}

fn toolbar_contents(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let rect = ui.max_rect();
    // Empty toolbar space is the title bar: drag to move, double-click to maximize.
    // Registered first so every button above it wins.
    let strip = ui.interact(rect, Id::unique("title_strip"), Sense::click_and_drag());
    if strip.drag_started() {
        out.push(Command::StartWindowDrag);
    }
    if strip.double_clicked() {
        out.push(Command::ToggleMaximize);
    }

    let t = |id: &str| app.i18n.t(id);
    let s = &app.settings.ui;
    let table = s.view == View::Tabular;

    // The window buttons keep the right end; the rest is the left group's.
    let right_w = WINDOW_BUTTONS_W;
    let left_rect = Rect::from_min_max(rect.min, pos2(rect.right() - right_w, rect.bottom()));
    let right_rect = Rect::from_min_max(pos2(rect.right() - right_w, rect.top()), rect.max);

    // Labels collapse to icons when the left group wouldn't fit beside the right one (it
    // would run under the window buttons): the width it took with labels is remembered,
    // so the labels come back once there's room again.
    let full_w_id = Id::unique(("toolbar_full_width", table));
    let full_w: Option<f32> = ui.ctx().data(|d| d.get_temp(full_w_id));
    let room = left_rect.width() - LOGO_INSET;
    let narrow = rect.width() < theme::NARROW_W || full_w.is_some_and(|w| w > room);
    let (view_icon, view_label) = if table {
        (Icon::TableSplit, t("view-tabular"))
    } else {
        (Icon::ContainerSoftware, t("view-graphical"))
    };
    // Compact, the view button still names the view it's in when that fits: the labelled
    // width less the other buttons' labels.
    let keep_view_label = narrow && {
        let label_w = |b: Btn<'_>| b.width(ui) - theme::BUTTON_H;
        let others = if table {
            label_w(Btn::new(Icon::Image, &t("preview")))
        } else {
            let fps = fps_label(app, s.fps, s.fps_adaptive);
            label_w(Btn::new(Icon::Image, &t("preview")))
                + label_w(Btn::new(Icon::Cursor1, &t("interactive")))
                + label_w(Btn::new(Icon::Video, &fps).chevron())
        };
        full_w.is_some_and(|w| w - others <= room)
    };

    let left = ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_rect.with_min_x(left_rect.min.x + LOGO_INSET))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            brand(ui, app, out);

            // As wide whichever view it names, so the buttons after it don't move.
            let view_w = [
                (Icon::TableSplit, t("view-tabular")),
                (Icon::ContainerSoftware, t("view-graphical")),
            ]
            .iter()
            .map(|(i, l)| Btn::new(*i, l).width(ui))
            .fold(0.0, f32::max);
            let view_btn = Btn::new(view_icon, &view_label);
            let view_btn = if narrow && !keep_view_label {
                view_btn
            } else {
                view_btn.min_width(view_w)
            };
            if view_btn
                .tip(&tip_with_keys(
                    app,
                    &t("view-switch-tip"),
                    Action::SwitchView,
                ))
                .icon_only(narrow && !keep_view_label)
                .show(ui)
                .clicked()
            {
                out.push(Command::ToggleView);
            }

            let preview_icon = if s.preview {
                Icon::Image
            } else {
                Icon::NoImage
            };
            let preview = t("preview");
            if Btn::new(preview_icon, &preview)
                .on(s.preview)
                .tip(&tip_with_keys(app, &t("preview-tip"), Action::Previews))
                .icon_only(narrow)
                .show(ui)
                .clicked()
            {
                out.push(Command::TogglePreview);
            }

            // The gear is the last button of the group; while this session has logged
            // problems, the warning sign takes its place (one button, not two).
            let settings_button = |ui: &mut Ui, out: &mut Vec<Command>| {
                if warning_button(ui, app, out) {
                    return;
                }
                // A real button, as the others in the bar.
                if Btn::icon(Icon::Settings)
                    .tip(&t("settings-tip"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::OpenSettings(true));
                }
            };
            if table {
                // Tabular │ Preview · ⚙: Interactive and the frame rate don't apply here, so they're hidden rather than greyed.
                ui.add_space(GEAR_SPACE);
                settings_button(ui, out);
                crate::views::usage::in_row(ui, app);
                return ui.min_rect().width();
            }

            let interactive = t("interactive");
            let r = Btn::new(Icon::Cursor1, &interactive)
                .on(s.interactive)
                .enabled(s.preview)
                .tip(&tip_with_keys(
                    app,
                    &t("interactive-tip"),
                    Action::Interactive,
                ))
                .icon_only(narrow)
                .show(ui);
            if r.clicked() {
                out.push(Command::ToggleInteractive);
            }

            // The rate the previews run at now (adaptive: what it measures), steadied.
            let shown = if s.preview {
                measured_fps(ui, app)
            } else {
                s.fps
            };
            let label = fps_label(app, shown, s.fps_adaptive);
            let fps_tip = t("fps-tip");
            let mut fps_btn = Btn::new(Icon::Video, &label)
                .enabled(s.preview)
                .tip(&fps_tip);
            fps_btn = if narrow {
                fps_btn.icon_only(true)
            } else {
                // As wide as its widest label: the measured rate doesn't move the row.
                let widest = fps_label(app, FPS_WIDEST, s.fps_adaptive);
                let w = Btn::new(Icon::Video, &widest).chevron().width(ui);
                fps_btn.chevron().min_width(w)
            };
            let r = fps_btn.show(ui);
            fps_menu(app, &r, out);

            ui.add_space(GEAR_SPACE);
            settings_button(ui, out);
            crate::views::usage::in_row(ui, app);
            ui.min_rect().width()
        },
    );
    // Remember the labelled width; if it ran past its room, the next frame goes compact.
    if !narrow {
        ui.ctx().data_mut(|d| d.insert_temp(full_w_id, left.inner));
        if left.inner > room {
            ui.ctx().request_repaint();
        }
    }

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(right_rect.with_max_x(right_rect.right() - 8.0))
            .layout(Layout::right_to_left(Align::Center)),
        |ui| window_controls(ui, app, out),
    );
}

/// ꙮ, the SERAPHIM wordmark and the version label (click for the changelog). ꙮ's centre
/// eye turns red while anything is Live ([`on_air`]).
fn brand(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    on_air(ui, app, out);
    ui.add_space(0.0);

    let mut job = LayoutJob::default();
    let font = theme::wordmark();
    job.append(
        "SERAPHIM",
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: theme::TEXT,
            extra_letter_spacing: font.size * 0.16,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let (wr, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    let wordmark_baseline = wr.min.y + crate::widgets::baseline(&galley);
    ui.painter().galley(wr.min, galley, theme::TEXT);

    // "•" after the version, in the accent, when a newer release is out; the changelog
    // says which. The version itself takes the colour it's painted with (hover).
    let mut job = LayoutJob::default();
    let format = |color| TextFormat {
        font_id: theme::mono_small(),
        color,
        ..Default::default()
    };
    job.append(
        &format!("v{}", seraphim_core::VERSION),
        0.0,
        format(Color32::PLACEHOLDER),
    );
    if app.update.is_some() {
        job.append(" •", 0.0, format(theme::accent()));
    }
    let g = ui.painter().layout_job(job);
    let (vr, resp) = ui.allocate_exact_size(g.size() + vec2(14.0, 6.0), Sense::click());
    // On the wordmark's baseline, not centred: the two fonts differ in size.
    let text = Rect::from_min_size(
        pos2(
            vr.center().x - g.size().x / 2.0,
            wordmark_baseline - crate::widgets::baseline(&g),
        ),
        g.size(),
    );
    // No background on hover: the text brightens, as a link does.
    let color = if resp.hovered() {
        theme::TEXT
    } else {
        theme::TEXT3
    };
    ui.painter().galley(text.min, g, color);
    let tip = match &app.update {
        Some(u) => app
            .i18n
            .t_args("update-available-tip", &[("tag", u.tag.clone().into())]),
        None => app.i18n.t("version-tip"),
    };
    let resp = resp
        .on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand);
    // Settings → About: the changelog, and the update when there is one.
    if resp.clicked() {
        // With the changelog unfolded.
        ui.ctx().data_mut(|d| {
            d.insert_temp(crate::dialogs::settings::changelog_open_id(), true);
        });
        out.push(Command::OpenSettingsAt(
            seraphim_core::settings::SettingsSection::About,
        ));
    }
    ui.add_space(10.0);
}

/// The ꙮ logo, as big as on the tiles' previews: its centre eye (with its ring) red while
/// any screen shows something (a pattern, media, the timer, a message, a mask or black),
/// so it's seen with the Show panel closed; then a click opens the Show panel on the
/// first of them. Otherwise all the text's colour, and not a button.
fn on_air(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let live: Vec<&seraphim_core::model::Monitor> = app
        .monitors()
        .iter()
        .filter(|m| !app.show.live(&m.key.id()).is_clear())
        .collect();
    let sense = if live.is_empty() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(LOGO), sense);
    let Some(first) = live.first() else {
        Icon::Seraphim.paint(ui, r, theme::TEXT);
        return;
    };
    // Brighter while hovered, as a link.
    let color = if resp.hovered() {
        theme::live().gamma_multiply(1.15)
    } else {
        theme::live()
    };
    // One eye for each screen that's live, from the centre out.
    for (gap, last_eye) in GAPS {
        gap.paint(
            ui,
            r,
            if last_eye < live.len() {
                color
            } else {
                theme::TEXT
            },
        );
    }
    for (i, eye) in EYES.iter().enumerate() {
        eye.paint(ui, r, if i < live.len() { color } else { theme::TEXT });
    }
    // The centre ring a little thicker, inwards (its outside still touches the gaps), so
    // the red reads at the logo's size.
    let unit = r.width() / LOGO_UNITS;
    ui.painter().circle_stroke(
        r.center(),
        (CENTRE_RING_INNER - CENTRE_RING_THICKEN / 2.0) * unit,
        egui::Stroke::new(CENTRE_RING_THICKEN * unit, color),
    );
    let resp = resp
        .on_hover_text(
            app.i18n
                .t_args("on-air-tip", &[("count", live.len().into())]),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        out.push(Command::OpenPatternWindow(Some(first.key.clone())));
    }
}

/// `seraphim.svg`'s view box side, and its centre ring's inner radius, in its units.
const LOGO_UNITS: f32 = 32.0;
const CENTRE_RING_INNER: f32 = 3.3;
/// How much the centre ring grows inwards while live, in the logo's units (its pupil,
/// of radius 1.6, keeps a gap of a unit round it).
const CENTRE_RING_THICKEN: f32 = 0.7;

/// The ꙮ's eyes, the centre first.
const EYES: [Icon; 7] = [
    Icon::SeraphimEye0,
    Icon::SeraphimEye1,
    Icon::SeraphimEye2,
    Icon::SeraphimEye3,
    Icon::SeraphimEye4,
    Icon::SeraphimEye5,
    Icon::SeraphimEye6,
];

/// The gaps between the ꙮ's rings, each with the last of [`EYES`] round it: red once
/// that eye is (`seraphim.svg`'s gaps, in order).
const GAPS: [(Icon, usize); 6] = [
    (Icon::SeraphimGap0, 2),
    (Icon::SeraphimGap1, 6),
    (Icon::SeraphimGap2, 3),
    (Icon::SeraphimGap3, 6),
    (Icon::SeraphimGap4, 4),
    (Icon::SeraphimGap5, 5),
];

/// The logo's side: the largest the ꙮ is drawn on a tile's preview.
const LOGO: f32 = 28.0;
/// From the window's left edge to the logo: centred over the soundboard's column below.
const LOGO_INSET: f32 = (crate::views::soundboard::WIDTH - LOGO) / 2.0;

/// "05 FPS", "30 FPS ~": at least two digits, so the label keeps its width as the rate
/// changes.
pub fn fps_label(app: &SeraphimApp, fps: u32, adaptive: bool) -> String {
    let id = if adaptive {
        "fps-adaptive-value"
    } else {
        "fps-value"
    };
    app.i18n.t_args(id, &[("fps", format!("{fps:02}").into())])
}

/// The widest an FPS label gets (three digits), for a button that keeps one width
/// whatever the rate.
pub const FPS_WIDEST: u32 = 888;

/// More room before the gear than between the other buttons, as it ends the group.
const GEAR_SPACE: f32 = 6.0;

/// How often the frame-rate button's measured rate may change, so it doesn't flicker.
const FPS_SHOWN_EVERY: f64 = 1.0;

/// The previews' measured frame rate, as the button shows it: read again once a second
/// at most.
fn measured_fps(ui: &Ui, app: &SeraphimApp) -> u32 {
    let id = Id::unique("fps_shown");
    let now = ui.input(|i| i.time);
    let kept: Option<(f64, u32)> = ui.ctx().data(|d| d.get_temp(id));
    match kept {
        Some((at, fps)) if now - at < FPS_SHOWN_EVERY => fps,
        _ => {
            let fps = u32::try_from(app.previews.fps())
                .unwrap_or(u32::MAX)
                .min(999);
            ui.ctx().data_mut(|d| d.insert_temp(id, (now, fps)));
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(FPS_SHOWN_EVERY));
            fps
        }
    }
}

/// The frame rates: 30 adaptive (the default) first, then each fixed rate.
fn fps_menu(app: &SeraphimApp, button: &egui::Response, out: &mut Vec<Command>) {
    let ui_state = &app.settings.ui;
    egui::Popup::menu(button)
        .frame(popup_frame())
        .align(egui::RectAlign::BOTTOM_START)
        .gap(4.0)
        .width(button.rect.width().max(150.0))
        .show(|ui| {
            ui.set_width(button.rect.width().max(150.0));
            let choices = std::iter::once((seraphim_core::settings::ADAPTIVE_FPS, true))
                .chain(PREVIEW_FPS.iter().map(|&f| (f, false)));
            for (fps, adaptive) in choices {
                // A line between Adaptive and the fixed rates.
                if !adaptive && fps == PREVIEW_FPS[0] {
                    ui.separator();
                }
                let selected = fps == ui_state.fps && adaptive == ui_state.fps_adaptive;
                if menu_item(ui, &fps_label(app, fps, adaptive), selected).clicked() {
                    out.push(Command::SetFps(fps, adaptive));
                    ui.close();
                }
            }
        });
}

/// Minimize · maximize/restore · close slot. The close slot is the widget button unless
/// Close Button = Quit, in which case it's a real × and the widget button sits left of a
/// divider. Laid out right to left.
fn window_controls(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let quiet = |icon| Btn::icon(icon).kind(Kind::Quiet);
    // Ctrl+Shift+click on the close or widget button quits, whatever it's set to do.
    let force_quit = ui.input(|i| i.modifiers.command && i.modifiers.shift);
    // While they're held the widget button shows what a click does then: an ×, Quit.
    let widget_icon = if force_quit {
        Icon::Close
    } else {
        Icon::ShrinkScreen
    };
    let widget_tip = |id: &str| {
        if force_quit {
            tip_with_keys(app, &t("quit"), Action::Quit)
        } else {
            tip_with_keys(app, &t(id), Action::WidgetMode)
        }
    };
    let widget_or_quit = |out: &mut Vec<Command>| {
        out.push(if force_quit {
            Command::Quit
        } else {
            Command::WidgetMode
        });
    };
    if app.close_quits() {
        if quiet(Icon::Close)
            .tip(&tip_with_keys(app, &t("quit"), Action::Quit))
            .show(ui)
            .clicked()
        {
            out.push(Command::Quit);
        }
    } else if quiet(widget_icon)
        .tip(&widget_tip("widget-mode-close-tip"))
        .show(ui)
        .clicked()
    {
        widget_or_quit(out);
    }
    let (icon, tip) = if app.maximized {
        (Icon::Copy, t("restore"))
    } else {
        (Icon::SquareOutline, t("maximize"))
    };
    // Snap Layouts: Windows is told where Maximize is, and then has its mouse messages.
    let (hovered, pressed) = seraphim_win::snap::looks();
    let max = quiet(icon).tip(&tip).looks(hovered, pressed).show(ui);
    let px = ui.ctx().pixels_per_point();
    let mut r = max.rect;
    // Not under a menu, a floating Show panel or a dialog's backdrop (they'd lose their
    // clicks there); and below the edge the window is resized by.
    let on_top = ui
        .ctx()
        .layer_id_at(r.center())
        .is_none_or(|l| l == ui.layer_id());
    if !app.maximized {
        r.min.y = r.min.y.max(RESIZE_EDGE);
    }
    seraphim_win::snap::set_maximize_rect(on_top.then(|| {
        [
            (r.left() * px).round() as i32,
            (r.top() * px).round() as i32,
            (r.right() * px).round() as i32,
            (r.bottom() * px).round() as i32,
        ]
    }));
    if max.clicked() || seraphim_win::snap::take_click() {
        out.push(Command::ToggleMaximize);
    }
    // Always a way out: no minimizing onto a blacked-out screen.
    let blocked = app.minimize_blocked();
    let min_tip = if blocked {
        t("minimize-blocked-tip")
    } else {
        t("minimize")
    };
    if quiet(Icon::Subtract)
        .tip(&min_tip)
        .enabled(!blocked)
        .show(ui)
        .clicked()
    {
        out.push(Command::Minimize);
    }
    if app.close_quits() {
        divider(ui);
        if quiet(widget_icon)
            .tip(&widget_tip("widget-mode"))
            .show(ui)
            .clicked()
        {
            widget_or_quit(out);
        }
    }
}

/// The bottom-right corner's resize zone, registered after the edges so it takes a drag
/// before what's under it. Nothing is drawn there: the cursor shows it.
fn resize_grip(ui: &mut Ui, r: Rect, out: &mut Vec<Command>) {
    let zone = Rect::from_min_max(r.right_bottom() - Vec2::splat(GRIP), r.right_bottom());
    let resp = ui.interact(zone, Id::unique("resize-grip"), Sense::drag());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeNorthWest);
    }
    if resp.drag_started() {
        out.push(Command::BeginResize(ResizeDirection::SouthEast));
    }
}

/// How far in from the window's edges it can be resized from.
const RESIZE_EDGE: f32 = 5.0;
/// The top-left, top-right and bottom-left corners' resize zones, square: about the
/// grip's size. The window buttons sit 8 points in, so the top-right zone reaches only
/// Close's rounded-off corner, outside the button as drawn.
const RESIZE_CORNER: f32 = 10.0;

/// The bottom-right resize zone's side.
const GRIP: f32 = 14.0;

/// Grab zones along the window edges and corners for resizing a borderless window:
/// nothing drawn, the cursor shows them.
pub fn resize_edges(ui: &mut Ui, out: &mut Vec<Command>) {
    const EDGE: f32 = RESIZE_EDGE;
    let r = ui.ctx().content_rect();
    use ResizeDirection as D;
    // Where zones overlap the one registered last takes the pointer: the edges first, the
    // four corners over their ends (each a diagonal resize, all the way into the corner),
    // and the bottom-right corner last.
    let edges = [
        (
            D::North,
            Rect::from_min_max(r.left_top(), pos2(r.right(), r.top() + EDGE)),
            CursorIcon::ResizeNorth,
        ),
        (
            D::South,
            Rect::from_min_max(pos2(r.left(), r.bottom() - EDGE), r.right_bottom()),
            CursorIcon::ResizeSouth,
        ),
        (
            D::West,
            Rect::from_min_max(r.left_top(), pos2(r.left() + EDGE, r.bottom())),
            CursorIcon::ResizeWest,
        ),
        (
            D::East,
            Rect::from_min_max(pos2(r.right() - EDGE, r.top()), r.right_bottom()),
            CursorIcon::ResizeEast,
        ),
    ];
    let corners = [
        (
            D::NorthWest,
            Rect::from_min_size(r.left_top(), Vec2::splat(RESIZE_CORNER)),
            CursorIcon::ResizeNorthWest,
        ),
        (
            D::NorthEast,
            Rect::from_min_size(
                pos2(r.right() - RESIZE_CORNER, r.top()),
                Vec2::splat(RESIZE_CORNER),
            ),
            CursorIcon::ResizeNorthEast,
        ),
        (
            D::SouthWest,
            Rect::from_min_size(
                pos2(r.left(), r.bottom() - RESIZE_CORNER),
                Vec2::splat(RESIZE_CORNER),
            ),
            CursorIcon::ResizeSouthWest,
        ),
    ];
    for (dir, zone, cursor) in edges.into_iter().chain(corners) {
        let resp = ui.interact(zone, Id::unique(("resize", dir as u8)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if resp.drag_started() {
            out.push(Command::BeginResize(dir));
        }
    }
    resize_grip(ui, r, out);
}

/// A newer release's button, in Check for Updates' place: Update (download and check
/// it), its progress, then Install and Restart. False, drawing nothing, when it can't be
/// installed from here (a development build, or no zip for this PC).
pub(crate) fn update_button(
    ui: &mut Ui,
    app: &SeraphimApp,
    u: &seraphim_core::update::Release,
    min_width: f32,
    out: &mut Vec<Command>,
) -> bool {
    use crate::app::updater::Updater;
    let t = |id: &str| app.i18n.t(id);
    if !(app.can_self_update() && u.zip.is_some()) {
        return false;
    }
    let (icon, label, kind, command) = match &app.updater {
        Updater::Idle => (
            Icon::Download,
            t("update-download"),
            Kind::Primary,
            Some(Command::DownloadUpdate),
        ),
        Updater::Downloading { done, total, .. } => {
            let label = if *total > 0 {
                app.i18n.t_args(
                    "update-downloading-pct",
                    &[("pct", (done * 100 / total).to_string().into())],
                )
            } else {
                t("update-downloading")
            };
            (Icon::Download, label, Kind::Normal, None)
        }
        Updater::Ready(tag) if *tag == u.tag => (
            Icon::Renew,
            t("update-install"),
            Kind::Primary,
            Some(Command::InstallUpdate),
        ),
        Updater::Ready(_) | Updater::Failed(..) => (
            Icon::Download,
            t("update-retry"),
            Kind::Normal,
            Some(Command::DownloadUpdate),
        ),
        Updater::HandingOver { .. } => (Icon::Renew, t("update-restarting"), Kind::Normal, None),
    };
    let enabled = command.is_some();
    if Btn::new(icon, &label)
        .kind(kind)
        .min_width(min_width)
        .enabled(enabled)
        .show(ui)
        .clicked()
        && let Some(c) = command
    {
        out.push(c);
    }
    true
}

/// What the updater has to say about a newer release, and in which colour: that it can't
/// be installed from here, that it's ready to install, or why it was refused.
pub(crate) fn update_said(
    app: &SeraphimApp,
    u: &seraphim_core::update::Release,
) -> Option<(String, Color32)> {
    use crate::app::updater::Updater;
    let t = |id: &str| app.i18n.t(id);
    match &app.updater {
        _ if !app.can_self_update() => None,
        _ if u.zip.is_none() => Some((t("update-manual"), theme::TEXT3)),
        Updater::Ready(tag) if *tag == u.tag => Some((t("update-ready"), theme::TEXT2)),
        Updater::Failed(id) => Some((t(id), theme::WARNING)),
        _ => None,
    }
}

/// Draws the changelog: each `## ` release heading, its `### ` tags and its bullets, the
/// bullets hanging in the margin so wrapped lines line up with the first.
pub(crate) fn render_changelog(ui: &mut Ui) {
    render_changelog_text(ui, CHANGELOG);
}

/// A release's heading as the changelog draws it: its version, then `· ` and its date in
/// small type; both in `color` when there's one, else the text's and the third text's.
pub(crate) fn changelog_heading(ui: &mut Ui, version: &str, date: &str, color: Option<Color32>) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let mut name =
            egui::RichText::new(version).font(egui::FontId::new(13.5, theme::semibold()));
        if let Some(c) = color {
            name = name.color(c);
        }
        ui.label(name);
        if !date.is_empty() {
            ui.label(
                egui::RichText::new(format!("· {date}"))
                    .font(theme::small())
                    .color(color.unwrap_or(theme::TEXT3)),
            );
        }
    });
}

/// Draws changelog text in `CHANGELOG.md`'s form (`## ` headings, `### ` tags, `- `
/// bullets); other lines are left out.
pub(crate) fn render_changelog_text(ui: &mut Ui, text: &str) {
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(h) = line.strip_prefix("## ") {
            let (version, rest) = h.split_once(" · ").unwrap_or((h, ""));
            changelog_heading(ui, version, rest, None);
        } else if let Some(tag) = line.strip_prefix("### ") {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tag.to_uppercase())
                    .font(egui::FontId::new(10.0, theme::semibold()))
                    .color(theme::TEXT3),
            );
        } else if let Some(item) = line.strip_prefix("- ") {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let font = egui::FontId::new(12.5, egui::FontFamily::Proportional);
                ui.add_sized(
                    vec2(16.0, font.size + 4.0),
                    egui::Label::new(
                        egui::RichText::new("•")
                            .font(font.clone())
                            .color(theme::TEXT3),
                    ),
                );
                ui.add(
                    egui::Label::new(egui::RichText::new(item).font(font).color(theme::TEXT2))
                        .wrap(),
                );
            });
        }
    }
}

/// The warning sign in the gear's place while this session has logged errors or
/// warnings: a signifier, and a shortcut to Settings → Debug, which lists them (the rest
/// of Settings is a click away there). Returns whether it showed.
fn warning_button(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) -> bool {
    let (errors, warnings) = crate::errors::counts();
    if errors + warnings == 0 {
        return false;
    }
    let size = egui::Vec2::splat(theme::BUTTON_H);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    // Drawn as the gear's button it stands in for.
    let radius = egui::CornerRadius::same(theme::BUTTON_RADIUS);
    ui.painter().rect_filled(
        rect,
        radius,
        if resp.hovered() {
            theme::HOVER
        } else {
            theme::BG3
        },
    );
    ui.painter().rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, theme::LINE),
        egui::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(18.0));
    // The gear with a solid warning triangle in its corner (O13).
    Icon::SettingsWarning.paint(ui, icon, theme::WARNING);
    let tip = app.i18n.t_args(
        "session-problems-tip",
        &[
            ("errors", errors.to_string().into()),
            ("warnings", warnings.to_string().into()),
        ],
    );
    if resp.on_hover_text(tip).clicked() {
        out.push(Command::OpenSettingsAt(
            seraphim_core::settings::SettingsSection::Debug,
        ));
    }
    true
}
