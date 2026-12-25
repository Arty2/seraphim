//! Ctrl+K (or Ctrl+Shift+P): search Seraphim's actions by name and run one. Lists each action with its
//! keys, filtered as you type ([`seraphim_core::search`]); ↑ ↓ pick, Enter runs, Esc
//! closes. With nothing typed, the last few actions run from it come first (Settings →
//! History), each with × to forget it.

use egui::{
    Align, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, Modal, Sense, Stroke, TextEdit,
    Ui, vec2,
};
use seraphim_core::patterns::Pattern;

use crate::app::{Command, SeraphimApp};
use crate::dialogs::settings::SECTIONS;
use crate::icons::Icon;
use crate::theme;
use seraphim_core::keymap::Action;

/// One action: its name, its keys (empty for none) and what it does.
struct Entry {
    label: String,
    keys: String,
    cmd: Command,
}

/// Rows shown at once; typing narrows the rest down.
const ROWS: usize = 10;
const WIDTH: f32 = 520.0;
const ROW_H: f32 = 30.0;
/// The icons' column before the names, kept for rows without one so the names line up.
const ICON_COL: f32 = theme::ICON + 10.0;

/// What's typed and which row is picked, kept in egui memory while it's open.
#[derive(Clone, Default)]
struct State {
    query: String,
    pick: usize,
}

fn state_id() -> Id {
    Id::unique("action_search")
}

/// Shows the search while `app.palette_open`.
pub fn show(ui: &mut Ui, app: &SeraphimApp, out: &mut Vec<Command>) {
    let ctx = ui.ctx().clone();
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    let mut entries = entries(app);
    let mut found =
        seraphim_core::search::rank(&st.query, entries.iter().map(|e| e.label.as_str()));
    // Nothing typed: the recent actions first, newest first, then the rest as listed.
    let recent: Vec<usize> = if st.query.trim().is_empty() && app.settings.safety.remember_actions {
        app.settings
            .ui
            .recent_actions()
            .into_iter()
            .filter_map(|r| entries.iter().position(|e| e.label == r))
            .collect()
    } else {
        Vec::new()
    };
    if !recent.is_empty() {
        found.retain(|i| !recent.contains(i));
        found.splice(0..0, recent.iter().copied());
    }
    let mut forget: Option<usize> = None;
    // ↑ ↓ before the text field sees them.
    let (up, down, enter) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
            i.key_pressed(Key::Enter),
        )
    });
    if !found.is_empty() {
        if down {
            st.pick = (st.pick + 1) % found.len();
        }
        if up {
            st.pick = (st.pick + found.len() - 1) % found.len();
        }
    }
    st.pick = st.pick.min(found.len().saturating_sub(1));
    let mut run: Option<usize> = None;
    let modal = Modal::new(Id::unique("action_search_modal"))
        .backdrop_color(Color32::from_black_alpha(110))
        .frame(
            Frame::new()
                .fill(Color32::from_rgb(0x20, 0x20, 0x20))
                .stroke(Stroke::new(1.0, theme::LINE2))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10)),
        )
        .show(&ctx, |ui| {
            ui.set_width(WIDTH);
            let field = ui.add(
                TextEdit::singleline(&mut st.query)
                    .hint_text(app.i18n.t("palette-hint"))
                    .desired_width(f32::INFINITY)
                    .font(theme::body())
                    .margin(Margin::symmetric(8, 6)),
            );
            field.request_focus();
            if field.changed() {
                st.pick = 0;
            }
            ui.add_space(6.0);
            if found.is_empty() {
                ui.add_sized(
                    vec2(WIDTH, ROW_H),
                    egui::Label::new(
                        egui::RichText::new(app.i18n.t("palette-none")).color(theme::TEXT3),
                    ),
                );
                return;
            }
            // The picked row stays in the window of rows shown.
            let first = st.pick.saturating_sub(ROWS - 1);
            for (row, &i) in found.iter().enumerate().skip(first).take(ROWS) {
                let e = &entries[i];
                let (rect, resp) = ui.allocate_exact_size(vec2(WIDTH, ROW_H), Sense::click());
                if resp.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                    st.pick = row;
                }
                if row == st.pick {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), theme::HOVER);
                    let bar = egui::Rect::from_min_size(rect.min + vec2(0.0, 7.0), vec2(3.0, 16.0));
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), theme::accent());
                }
                let inner = rect.shrink2(vec2(12.0, 0.0));
                let is_recent = row < recent.len();
                let mut forgot = false;
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let (col, _) =
                            ui.allocate_exact_size(vec2(ICON_COL, ROW_H), Sense::hover());
                        if let Some(icon) = icon_of(app, &e.cmd) {
                            let at = egui::Rect::from_min_size(
                                egui::pos2(col.left(), col.center().y - theme::ICON / 2.0),
                                egui::Vec2::splat(theme::ICON),
                            );
                            icon.paint(ui, at, theme::TEXT2);
                        }
                        ui.label(egui::RichText::new(&e.label).font(theme::body()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // A recent one: × at the end forgets it (and doesn't run it).
                            if is_recent && forget_button(ui, app) {
                                forgot = true;
                            }
                            ui.label(egui::RichText::new(&e.keys).color(theme::TEXT3));
                        });
                    });
                });
                if forgot {
                    forget = Some(i);
                } else if resp.clicked() {
                    run = Some(i);
                }
                // A line under the recent ones, apart from the rest.
                if is_recent && row + 1 == recent.len() && found.len() > recent.len() {
                    let y = rect.bottom() + 1.0;
                    ui.painter()
                        .hline(rect.x_range(), y, Stroke::new(1.0, theme::LINE));
                    ui.add_space(3.0);
                }
            }
            if found.len() > first + ROWS {
                ui.label(
                    egui::RichText::new(app.i18n.t_args(
                        "palette-more",
                        &[("n", (found.len() - first - ROWS).into())],
                    ))
                    .color(theme::TEXT3),
                );
            }
        });
    if enter && run.is_none() {
        run = found.get(st.pick).copied();
    }
    if let Some(i) = forget {
        out.push(Command::ForgetAction(entries[i].label.clone()));
    } else if let Some(i) = run {
        out.push(Command::OpenPalette(false));
        let e = entries.swap_remove(i);
        out.push(Command::RememberAction(e.label));
        out.push(e.cmd);
        st = State::default();
    } else if modal.should_close() {
        out.push(Command::OpenPalette(false));
        st = State::default();
    }
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
}

/// A recent row's ×, smaller than a button so the row keeps its height: whether it
/// was clicked.
fn forget_button(ui: &mut Ui, app: &SeraphimApp) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let color = if resp.hovered() {
        ui.painter()
            .rect_filled(r, CornerRadius::same(4), theme::HOVER);
        theme::TEXT
    } else {
        theme::TEXT3
    };
    crate::icons::Icon::Close.paint(ui, r.shrink(4.0), color);
    resp.on_hover_text(app.i18n.t("palette-forget-tip"))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// The icon an action's button has elsewhere in the app, if it has one.
fn icon_of(app: &SeraphimApp, cmd: &Command) -> Option<Icon> {
    Some(match cmd {
        Command::Identify => Icon::DataReference,
        Command::Apply => Icon::Checkmark,
        Command::DiscardStaged => Icon::RowDelete,
        Command::Undo => Icon::Undo,
        Command::Redo => Icon::Redo,
        // The view it switches to.
        Command::ToggleView => match app.settings.ui.view {
            seraphim_core::settings::View::Graphical => Icon::TableSplit,
            seraphim_core::settings::View::Tabular => Icon::ContainerSoftware,
        },
        Command::TogglePreview => Icon::Image,
        Command::ToggleInteractive => Icon::Cursor1,
        // As its button: open, the icon that closes it.
        Command::ToggleInspector if app.settings.ui.inspector_open() => Icon::RightPanelClose,
        Command::ToggleInspector => Icon::RightPanelOpen,
        Command::OpenPatternWindow(_) => Icon::FitToScreen,
        Command::Panic => Icon::CubeView,
        Command::OpenProfiles(_) | Command::SelectProfile(_) => Icon::Template,
        Command::OpenSaveAs(_) => Icon::Save,
        Command::OpenSettings(_) => Icon::Settings,
        Command::OpenDevices(_) => Icon::Devices,
        Command::OpenSettingsAt(section) => SECTIONS
            .iter()
            .find(|(s, _, _)| s == section)
            .map_or(Icon::Settings, |&(_, icon, _)| icon),
        Command::WidgetMode => Icon::ShrinkScreen,
        Command::Quit => Icon::Close,
        Command::Restart => Icon::ResetAlt,
        Command::CheckUpdates => Icon::Renew,
        Command::UpdateAndRestart => Icon::UpdateNow,
        Command::ToggleBlackout(g) if app.is_blacked_out(g) => Icon::View,
        Command::ToggleBlackout(_) => Icon::ViewOff,
        // What it does: mutes, or brings the sound back.
        Command::SetMute(true) => Icon::VolumeMute,
        Command::SetMute(false) => Icon::VolumeUp,
        _ => return None,
    })
}

/// Every action the search offers, in the order an empty search lists them.
fn entries(app: &SeraphimApp) -> Vec<Entry> {
    let t = |id: &str| app.i18n.t(id);
    let keys = |a: Action| app.settings.shortcuts.text(a);
    let mut v = Vec::new();
    let mut add = |label: String, keys: String, cmd: Command| v.push(Entry { label, keys, cmd });
    add(t("sc-identify"), keys(Action::Identify), Command::Identify);
    if !app.read_only() {
        add(t("sc-apply"), keys(Action::Apply), Command::Apply);
        add(t("discard"), String::new(), Command::DiscardStaged);
        add(t("sc-undo"), keys(Action::Undo), Command::Undo);
        add(t("sc-redo"), keys(Action::Redo), Command::Redo);
    }
    if let Some(s) = app
        .audio_state
        .as_ref()
        .filter(|s| s.default_output().is_some())
    {
        add(t("sc-mute"), keys(Action::Mute), Command::SetMute(!s.muted));
    }
    add(t("sc-view"), keys(Action::SwitchView), Command::ToggleView);
    add(
        t("sc-preview"),
        keys(Action::Previews),
        Command::TogglePreview,
    );
    add(
        t("sc-interactive"),
        keys(Action::Interactive),
        Command::ToggleInteractive,
    );
    add(
        t("sc-inspector"),
        keys(Action::Inspector),
        Command::ToggleInspector,
    );
    add(
        t("sc-show-panel"),
        keys(Action::ShowPanel),
        Command::OpenPatternWindow(crate::views::canvas::show_toggle(app)),
    );
    add(t("sc-panic"), keys(Action::Panic), Command::Panic);
    add(
        t("manage-profiles-title"),
        String::new(),
        Command::OpenProfiles(true),
    );
    add(
        t("save-profile-as"),
        String::new(),
        Command::OpenSaveAs(true),
    );
    add(
        t("settings-title"),
        String::new(),
        Command::OpenSettings(true),
    );
    add(t("devices"), String::new(), Command::OpenDevices(true));
    add(
        t("sc-widget-toggle"),
        keys(Action::WidgetMode),
        Command::WidgetMode,
    );
    add(t("palette-restart"), String::new(), Command::Restart);
    // As Settings → About allows: a release, the demo aside, with update checks on.
    let checks = app.settings.window.check_updates
        && !app.is_demo()
        && app
            .settings
            .window
            .channel_for(seraphim_core::update::BuildKind::current())
            .is_some();
    if checks && !app.updater.busy() {
        add(t("check-updates"), String::new(), Command::CheckUpdates);
        if app.can_self_update() {
            add(
                t("palette-update-restart"),
                String::new(),
                Command::UpdateAndRestart,
            );
        }
    }
    add(t("quit"), keys(Action::Quit), Command::Quit);
    for p in &app.profiles {
        let label = app
            .i18n
            .t_args("palette-profile", &[("name", p.name.as_str().into())]);
        add(label, String::new(), Command::SelectProfile(p.name.clone()));
    }
    for m in app.monitors() {
        // The number in brackets, so it reads apart from the name ("[ 2 ] WIDE 34").
        let screen = format!("[ {} ] {}", m.number, crate::specs::title(m));
        let with = |id: &str| app.i18n.t_args(id, &[("screen", screen.as_str().into())]);
        let digit = if m.number <= 9 {
            m.number.to_string()
        } else {
            String::new()
        };
        add(
            with("palette-select"),
            digit,
            Command::Select(m.key.clone()),
        );
        let blackout = if app.is_blacked_out(&m.gdi_name) {
            "palette-bring-back"
        } else {
            "palette-blackout"
        };
        add(
            with(blackout),
            String::new(),
            Command::ToggleBlackout(m.gdi_name.clone()),
        );
        add(
            with("palette-show-panel"),
            String::new(),
            Command::OpenPatternWindow(Some(m.key.clone())),
        );
        for p in Pattern::ALL {
            let label = app.i18n.t_args(
                "palette-pattern",
                &[
                    ("pattern", t(p.text_id()).into()),
                    ("screen", screen.as_str().into()),
                ],
            );
            add(
                label,
                String::new(),
                Command::ShowPattern {
                    gdi_name: m.gdi_name.clone(),
                    pattern: Some(p),
                },
            );
        }
        add(
            with("palette-no-pattern"),
            String::new(),
            Command::ShowPattern {
                gdi_name: m.gdi_name.clone(),
                pattern: None,
            },
        );
    }
    for (section, _, id) in SECTIONS {
        let label = app
            .i18n
            .t_args("palette-settings", &[("section", t(id).into())]);
        add(label, String::new(), Command::OpenSettingsAt(section));
    }
    v
}
