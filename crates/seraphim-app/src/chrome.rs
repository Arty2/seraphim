//! Custom window chrome (PLAN.md §5 "Custom chrome", mockups `.tb`): the toolbar doubles
//! as the title bar, plus resize edges and the changelog popover.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Order, Panel, Rect,
    ResizeDirection, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2,
};
use seraphim_core::settings::{PREVIEW_FPS, View};

use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, Kind, divider, menu_item, popup_frame};

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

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

    // The right group always matches the inspector's width, so its toggle never moves.
    let right_w = theme::INSPECTOR_W + 1.0;
    let left_rect = Rect::from_min_max(rect.min, pos2(rect.right() - right_w, rect.bottom()));
    let right_rect = Rect::from_min_max(pos2(rect.right() - right_w, rect.top()), rect.max);

    // Labels collapse to icons when the left group wouldn't fit beside the right one (it
    // would run under the window buttons): the width it took with labels is remembered,
    // so the labels come back once there's room again.
    let full_w_id = Id::unique(("toolbar_full_width", table));
    let full_w: Option<f32> = ui.ctx().data(|d| d.get_temp(full_w_id));
    let room = left_rect.width() - 14.0;
    let narrow = rect.width() < theme::NARROW_W || full_w.is_some_and(|w| w > room);

    let left = ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_rect.with_min_x(left_rect.min.x + 14.0))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            brand(ui, app, out);

            let (view_icon, view_label) = if table {
                (Icon::TableSplit, t("view-tabular"))
            } else {
                (Icon::ContainerSoftware, t("view-graphical"))
            };
            if Btn::new(view_icon, &view_label)
                .tip(&t("view-switch-tip"))
                .icon_only(narrow)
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
                .tip(&t("preview-tip"))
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
                if Btn::icon(Icon::Settings)
                    .kind(Kind::Quiet)
                    .tip(&t("settings-tip"))
                    .show(ui)
                    .clicked()
                {
                    out.push(Command::OpenSettings(true));
                }
            };
            if table {
                // Tabular │ Preview · ⚙: Interactive, frame rate and the inspector toggle
                // don't apply here, so they're hidden rather than greyed.
                settings_button(ui, out);
                return ui.min_rect().width();
            }

            let interactive = t("interactive");
            let r = Btn::new(Icon::Cursor1, &interactive)
                .on(s.interactive)
                .enabled(s.preview)
                .tip(&t("interactive-tip"))
                .icon_only(narrow)
                .show(ui);
            if r.clicked() {
                out.push(Command::ToggleInteractive);
            }

            let fps_label = fps_label(app, s.fps, s.fps_adaptive);
            let fps_tip = t("fps-tip");
            let mut fps_btn = Btn::new(Icon::Video, &fps_label)
                .enabled(s.preview)
                .tip(&fps_tip);
            fps_btn = if narrow {
                fps_btn.icon_only(true)
            } else {
                fps_btn.chevron()
            };
            let r = fps_btn.show(ui);
            fps_menu(app, &r, out);

            settings_button(ui, out);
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
            .max_rect(right_rect.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if !table {
                let r = Btn::icon(Icon::RightPanelOpen)
                    .kind(if s.inspector {
                        Kind::Normal
                    } else {
                        Kind::Quiet
                    })
                    .on(s.inspector)
                    .tip(&t("inspector-tip"))
                    .show(ui);
                if r.clicked() {
                    out.push(Command::ToggleInspector);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                window_controls(ui, app, out)
            });
        },
    );
}

/// ꙮ, the SERAPHIM wordmark and the version label (click for the changelog).
fn brand(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
    Icon::Seraphim.paint(ui, r, theme::TEXT);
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

    // "•" after the version when a newer release is out; the changelog says which.
    let version = if app.update.is_some() {
        format!("v{} •", seraphim_core::VERSION)
    } else {
        format!("v{}", seraphim_core::VERSION)
    };
    let g = ui
        .painter()
        .layout_no_wrap(version, theme::mono_small(), theme::TEXT3);
    let (vr, resp) = ui.allocate_exact_size(g.size() + vec2(14.0, 6.0), Sense::click());
    let open = app.changelog_open;
    // On the wordmark's baseline, not centred: the two fonts differ in size.
    let text = Rect::from_min_size(
        pos2(
            vr.center().x - g.size().x / 2.0,
            wordmark_baseline - crate::widgets::baseline(&g),
        ),
        g.size(),
    );
    if open || resp.hovered() {
        ui.painter().rect_filled(
            text.expand2(vec2(7.0, 3.0)),
            CornerRadius::same(5),
            theme::HOVER,
        );
    }
    let color = if open || resp.hovered() {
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
    if resp.clicked() {
        out.push(Command::ToggleChangelog(!open));
    }
    ui.memory_mut(|m| m.data.insert_temp(Id::unique("version_rect"), vr));
    ui.add_space(10.0);
}

fn fps_label(app: &SeraphimApp, fps: u32, adaptive: bool) -> String {
    let id = if adaptive {
        "fps-adaptive-value"
    } else {
        "fps-value"
    };
    app.i18n.t_args(id, &[("fps", fps.into())])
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
            let choices = std::iter::once((ADAPTIVE_FPS, true))
                .chain(PREVIEW_FPS.iter().map(|&f| (f, false)));
            for (fps, adaptive) in choices {
                let selected = fps == ui_state.fps && adaptive == ui_state.fps_adaptive;
                if menu_item(ui, &fps_label(app, fps, adaptive), selected).clicked() {
                    out.push(Command::SetFps(fps, adaptive));
                    ui.close();
                }
            }
        });
}

/// The adaptive choice's full rate: smooth when something moves; still screens slow
/// down on their own.
const ADAPTIVE_FPS: u32 = 30;

/// Minimize · maximize/restore · close slot. The close slot is the widget button unless
/// Close Button = Quit, in which case it's a real × and the widget button sits left of a
/// divider. Laid out right to left.
fn window_controls(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let quiet = |icon| Btn::icon(icon).kind(Kind::Quiet);
    if app.close_quits() {
        if quiet(Icon::Close).tip(&t("quit")).show(ui).clicked() {
            out.push(Command::Quit);
        }
    } else if quiet(Icon::ShrinkScreen)
        .tip(&t("widget-mode-close-tip"))
        .show(ui)
        .clicked()
    {
        out.push(Command::WidgetMode);
    }
    let (icon, tip) = if app.maximized {
        (Icon::Copy, t("restore"))
    } else {
        (Icon::SquareOutline, t("maximize"))
    };
    if quiet(icon).tip(&tip).show(ui).clicked() {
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
        if quiet(Icon::ShrinkScreen)
            .tip(&t("widget-mode"))
            .show(ui)
            .clicked()
        {
            out.push(Command::WidgetMode);
        }
    }
}

/// Invisible grab zones along the window edges for resizing a borderless window.
pub fn resize_edges(ui: &mut Ui, out: &mut Vec<Command>) {
    const EDGE: f32 = 5.0;
    const CORNER: f32 = 12.0;
    let r = ui.ctx().content_rect();
    use ResizeDirection as D;
    let zones = [
        (
            D::NorthWest,
            Rect::from_min_size(r.left_top(), Vec2::splat(CORNER)),
            CursorIcon::ResizeNorthWest,
        ),
        (
            D::NorthEast,
            Rect::from_min_size(pos2(r.right() - CORNER, r.top()), Vec2::splat(CORNER)),
            CursorIcon::ResizeNorthEast,
        ),
        (
            D::SouthWest,
            Rect::from_min_size(pos2(r.left(), r.bottom() - CORNER), Vec2::splat(CORNER)),
            CursorIcon::ResizeSouthWest,
        ),
        (
            D::SouthEast,
            Rect::from_min_size(r.right_bottom() - Vec2::splat(CORNER), Vec2::splat(CORNER)),
            CursorIcon::ResizeSouthEast,
        ),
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
    for (dir, zone, cursor) in zones {
        let resp = ui.interact(zone, Id::unique(("resize", dir as u8)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if resp.drag_started() {
            out.push(Command::BeginResize(dir));
        }
    }
}

/// A newer release: its tag and notes, and a Download button to its GitHub page.
fn update_notice(
    ui: &mut Ui,
    app: &SeraphimApp,
    u: &seraphim_core::update::Release,
    out: &mut Vec<Command>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(
                app.i18n
                    .t_args("update-available", &[("tag", u.tag.clone().into())]),
            )
            .font(egui::FontId::new(13.5, theme::semibold()))
            .color(theme::ACCENT),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if Btn::new(Icon::Launch, &app.i18n.t("update-download"))
                .kind(Kind::Primary)
                .show(ui)
                .clicked()
            {
                out.push(Command::Open(u.url.clone()));
            }
        });
    });
    let notes: String = u.notes.lines().take(12).collect::<Vec<_>>().join("\n");
    if !notes.trim().is_empty() {
        ui.label(
            egui::RichText::new(notes)
                .font(theme::small())
                .color(theme::TEXT2),
        );
    }
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::LINE));
    ui.add_space(6.0);
}

/// The "what's new" popover under the version label (mockup `.clog`): the newest release
/// from `CHANGELOG.md`.
pub fn changelog(ui: &Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx();
    let anchor: Option<Rect> = ctx.memory(|m| m.data.get_temp(Id::unique("version_rect")));
    let pos = anchor.map_or(pos2(92.0, 46.0), |r| {
        pos2(r.left() - 8.0, theme::TOOLBAR_H - 4.0)
    });
    let area = egui::Area::new(Id::unique("changelog"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            popup_frame()
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(388.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if let Some(u) = &app.update {
                        update_notice(ui, app, u, out);
                    }
                    render_latest_release(ui);
                    ui.add_space(6.0);
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                    ui.painter()
                        .hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::LINE));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(app.i18n.t("changelog-older"))
                                .font(theme::body())
                                .color(theme::TEXT3),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (r, _) = ui.allocate_exact_size(
                                Vec2::splat(theme::ICON_SMALL),
                                Sense::hover(),
                            );
                            Icon::ChevronRight.paint(ui, r, theme::TEXT3);
                        });
                    });
                });
        });
    // Close on a click anywhere else (the version label toggles it itself).
    let clicked_elsewhere = ctx.input(|i| i.pointer.any_click())
        && !area.response.contains_pointer()
        && !anchor.is_some_and(|r| ctx.pointer_latest_pos().is_some_and(|p| r.contains(p)));
    if clicked_elsewhere {
        out.push(Command::ToggleChangelog(false));
    }
}

/// Draws the first `## ` section of the changelog: version heading, `### ` tags, bullets.
fn render_latest_release(ui: &mut Ui) {
    let mut in_release = false;
    for line in CHANGELOG.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            if in_release {
                break;
            }
            in_release = true;
            let (version, rest) = h.split_once(" · ").unwrap_or((h, ""));
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(version).font(egui::FontId::new(13.5, theme::semibold())),
                );
                if !rest.is_empty() {
                    ui.label(
                        egui::RichText::new(format!("· {rest}"))
                            .font(theme::small())
                            .color(theme::TEXT3),
                    );
                }
            });
        } else if !in_release {
            continue;
        } else if let Some(tag) = line.strip_prefix("### ") {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tag.to_uppercase())
                    .font(egui::FontId::new(10.0, theme::semibold()))
                    .color(theme::TEXT3),
            );
        } else if let Some(item) = line.strip_prefix("- ") {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("•  {item}"))
                        .font(egui::FontId::new(12.5, egui::FontFamily::Proportional))
                        .color(theme::TEXT2),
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
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(5), theme::HOVER);
    }
    let icon = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(18.0));
    Icon::WarningAlt.paint(ui, icon, theme::WARNING);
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
