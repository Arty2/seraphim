//! Top-level state and command dispatch (PLAN.md §4).
//!
//! Views never change state directly: they return [`Command`]s, which [`SeraphimApp`]
//! applies after the frame is laid out. Settings are written to disk whenever they change.

use std::path::PathBuf;

use egui::{Context, Ui, ViewportCommand, WindowLevel};
use seraphim_core::settings::{
    CanvasUnits, CloseButton, InspectorTab, Settings, View, WindowGeometry,
};
use seraphim_win::Hwnd;

use crate::i18n::I18n;
use crate::tray::{Tray, TrayAction};
use crate::{chrome, theme, views};

/// Everything the UI can ask for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    ToggleView,
    TogglePreview,
    ToggleInteractive,
    SetFps(u32),
    ToggleInspector,
    SetInspectorTab(InspectorTab),
    ToggleUnits,
    TogglePin,
    ToggleChangelog(bool),
    StartWindowDrag,
    BeginResize(egui::ResizeDirection),
    Minimize,
    ToggleMaximize,
    /// The widget button. Widget mode arrives in M6; until then this hides to the tray.
    WidgetMode,
    ShowWindow,
    Quit,
}

pub struct SeraphimApp {
    pub settings: Settings,
    /// What's on disk, to notice changes.
    saved: Settings,
    settings_path: PathBuf,
    pub i18n: I18n,
    tray: Option<Tray>,
    pub changelog_open: bool,
    /// Last known window placement, written to settings on exit only (not while dragging).
    live_geometry: Option<WindowGeometry>,
    pub maximized: bool,
    hidden: bool,
}

impl SeraphimApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        settings_path: PathBuf,
        i18n: I18n,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        egui_extras::install_image_loaders(ctx);
        crate::fonts::install(ctx);
        theme::apply(ctx);

        if let Some(hwnd) = hwnd_of(cc) {
            seraphim_win::shell::round_corners(hwnd);
            // Seraphim's windows are never in its own previews (PLAN.md §1).
            seraphim_win::shell::exclude_from_capture(hwnd);
        }

        let tray = match Tray::new(ctx, &i18n) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!("no tray icon: {e:#}");
                None
            }
        };

        let live_geometry = settings.window.geometry;
        // `saved` is what was read, so a first run or an update writes the file at once.
        let saved = settings.clone();
        let mut settings = settings;
        settings.last_seen_version = seraphim_core::VERSION.to_owned();
        Self {
            saved,
            settings,
            settings_path,
            i18n,
            tray,
            changelog_open: false,
            live_geometry,
            maximized: false,
            hidden: false,
        }
    }

    pub fn dispatch(&mut self, ctx: &Context, cmd: Command) {
        let ui = &mut self.settings.ui;
        match cmd {
            Command::ToggleView => {
                ui.view = match ui.view {
                    View::Graphical => View::Tabular,
                    View::Tabular => View::Graphical,
                }
            }
            Command::TogglePreview => ui.preview = !ui.preview,
            Command::ToggleInteractive => {
                if ui.preview && ui.view == View::Graphical {
                    ui.interactive = !ui.interactive;
                }
            }
            Command::SetFps(fps) => ui.fps = fps,
            Command::ToggleInspector => {
                if ui.view == View::Graphical {
                    ui.inspector = !ui.inspector;
                }
            }
            Command::SetInspectorTab(tab) => ui.inspector_tab = tab,
            Command::ToggleUnits => {
                ui.canvas_units = match ui.canvas_units {
                    CanvasUnits::Pixels => CanvasUnits::Physical,
                    CanvasUnits::Physical => CanvasUnits::Pixels,
                }
            }
            Command::TogglePin => {
                ui.pinned = !ui.pinned;
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(window_level(ui.pinned)));
            }
            Command::ToggleChangelog(open) => self.changelog_open = open,
            Command::StartWindowDrag => ctx.send_viewport_cmd(ViewportCommand::StartDrag),
            Command::BeginResize(dir) => ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir)),
            Command::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            Command::ToggleMaximize => {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!self.maximized))
            }
            Command::WidgetMode => {
                if self.tray.is_some() {
                    self.hidden = true;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                } else {
                    // Without a tray there'd be no way back.
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            }
            Command::ShowWindow => {
                self.hidden = false;
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            Command::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    /// In-app shortcuts (Settings → Shortcuts → In Seraphim).
    fn shortcuts(&self, ctx: &Context, out: &mut Vec<Command>) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let ctrl = Modifiers::COMMAND;
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let table = [
            // Ctrl+Shift+P before Ctrl+P, so the shorter one doesn't swallow it.
            (ctrl_shift, Key::P, Command::TogglePin),
            (ctrl, Key::T, Command::ToggleView),
            (ctrl, Key::P, Command::TogglePreview),
            (ctrl, Key::I, Command::ToggleInteractive),
            (ctrl, Key::B, Command::ToggleInspector),
        ];
        ctx.input_mut(|i| {
            for (mods, key, cmd) in table {
                if i.consume_shortcut(&KeyboardShortcut::new(mods, key)) {
                    out.push(cmd);
                }
            }
        });
        if self.changelog_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::ToggleChangelog(false));
        }
    }

    fn track_window(&mut self, ctx: &Context) {
        let (outer, maximized, minimized) = ctx.input(|i| {
            (
                i.viewport().outer_rect,
                i.viewport().maximized,
                i.viewport().minimized,
            )
        });
        self.maximized = maximized.unwrap_or(false);
        if self.hidden || minimized == Some(true) {
            return;
        }
        if let Some(r) = outer {
            let keep_size = self.maximized.then_some(self.live_geometry).flatten();
            self.live_geometry = Some(match keep_size {
                // While maximized, remember the restored size and only flag `maximized`.
                Some(g) => WindowGeometry {
                    maximized: true,
                    ..g
                },
                None => WindowGeometry {
                    x: r.min.x.round() as i32,
                    y: r.min.y.round() as i32,
                    width: r.width().round().max(1.0) as u32,
                    height: r.height().round().max(1.0) as u32,
                    maximized: self.maximized,
                },
            });
        }
    }

    /// Writes `seraphim.conf` if anything changed this frame.
    fn persist(&mut self) {
        if self.settings == self.saved {
            return;
        }
        match self.settings.save(&self.settings_path) {
            Ok(()) => tracing::debug!("saved {}", self.settings_path.display()),
            Err(e) => tracing::error!("couldn't save {}: {e}", self.settings_path.display()),
        }
        // Don't retry every frame on failure; the next change tries again.
        self.saved = self.settings.clone();
    }
}

impl eframe::App for SeraphimApp {
    /// Runs every frame, and also while the window is hidden in the tray.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let actions = self.tray.as_ref().map(Tray::poll).unwrap_or_default();
        for action in actions {
            let cmd = match action {
                TrayAction::Open => Command::ShowWindow,
                TrayAction::Exit => Command::Quit,
            };
            self.dispatch(ctx, cmd);
        }
        self.track_window(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut cmds = Vec::new();
        self.shortcuts(&ctx, &mut cmds);

        chrome::toolbar(ui, self, &mut cmds);
        views::bottom_bar::show(ui, self, &mut cmds);
        match self.settings.ui.view {
            View::Graphical => {
                if self.settings.ui.inspector {
                    views::inspector::show(ui, self, &mut cmds);
                }
                views::canvas::show(ui, self, &mut cmds);
            }
            View::Tabular => views::table::show(ui, self, &mut cmds),
        }
        if self.changelog_open {
            chrome::changelog(ui, self, &mut cmds);
        }
        if !self.maximized {
            chrome::resize_edges(ui, &mut cmds);
            chrome::window_border(ui);
        }

        for cmd in cmds {
            self.dispatch(&ctx, cmd);
        }
        self.persist();
    }

    fn on_exit(&mut self) {
        self.settings.window.geometry = if self.settings.window.remember_geometry {
            self.live_geometry
        } else {
            None
        };
        self.persist();
        tracing::info!("exit");
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG.to_normalized_gamma_f32()
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

impl SeraphimApp {
    /// Whether the far-right button is a real × (Close Button = Quit).
    pub fn close_quits(&self) -> bool {
        self.settings.window.close_button == CloseButton::Quit
    }
}

pub fn window_level(pinned: bool) -> WindowLevel {
    if pinned {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}

fn hwnd_of(cc: &eframe::CreationContext<'_>) -> Option<Hwnd> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(Hwnd(h.hwnd.get())),
        _ => None,
    }
}
