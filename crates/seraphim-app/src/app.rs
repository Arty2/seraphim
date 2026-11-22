//! Top-level state and command dispatch (PLAN.md §4).
//!
//! Views never change state directly: they return [`Command`]s, which [`SeraphimApp`]
//! applies after the frame is laid out. Settings are written to disk whenever they change.
//! Display information arrives from the watcher thread over a channel.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use egui::{Context, Ui, ViewportCommand, WindowLevel};
use seraphim_core::model::{IRect, Monitor, MonitorKey};
use seraphim_core::paths::DataDirs;
use seraphim_core::settings::{
    BackgroundPreview, CanvasUnits, CloseButton, InspectorTab, PreviewQuality, Settings, View,
    WindowGeometry,
};
use seraphim_win::Hwnd;
use seraphim_win::capture::Target;
use seraphim_win::watcher::{Report, Watcher};

use crate::i18n::I18n;
use crate::previews::{self, Previews};
use crate::tray::{Tray, TrayAction};
use crate::{chrome, dialogs, theme, views};

/// Everything the UI can ask for.
#[derive(Debug, Clone, PartialEq)]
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
    Select(MonitorKey),
    Identify,
    /// Opens a URL or folder with the shell.
    Open(String),
    CopyText(String),
    OpenSettings(bool),
    /// The Settings window edits a copy; this replaces the live settings.
    UpdateSettings(Box<Settings>),
    /// Settings → Reset Defaults: everything except remembered toolbar and window state.
    ResetSettings,
    /// Master volume of the default output, 0.0–1.0 (live).
    SetVolume(f32),
    SetMute(bool),
    /// Makes this audio endpoint the default output.
    SetOutput(String),
}

/// Facts from startup, shown in Settings → Debug.
pub struct Startup {
    pub dirs: DataDirs,
    /// How `seraphim.conf` was read.
    pub settings_load: String,
    /// Values fixed while reading it.
    pub settings_fixes: Vec<String>,
}

/// What the display watcher last said.
pub enum Displays {
    /// Before the first report.
    Reading,
    Ready(Vec<Monitor>),
    Failed(String),
}

pub struct SeraphimApp {
    pub settings: Settings,
    /// What's on disk, to notice changes.
    saved: Settings,
    settings_path: PathBuf,
    pub startup: Startup,
    pub i18n: I18n,
    tray: Option<Tray>,
    pub changelog_open: bool,
    pub settings_open: bool,
    /// Last known window placement, written to settings on exit only (not while dragging).
    live_geometry: Option<WindowGeometry>,
    pub maximized: bool,
    hidden: bool,
    pub displays: Displays,
    pub selected: Option<MonitorKey>,
    /// Kept alive for its thread; dropped on exit.
    _watcher: Option<Watcher>,
    reports: Receiver<Report>,
    hwnd: Option<Hwnd>,
    /// Seraphim's main window in desktop pixels, for the marker in previews.
    pub self_rect: Option<IRect>,
    pub previews: Previews,
    audio: Option<seraphim_win::audio::Audio>,
    /// Latest audio state from Windows; `None` when there's no output or no audio thread.
    pub audio_state: Option<seraphim_core::audio::AudioState>,
    /// The last state taken from the audio thread, so optimistic local changes (a slider
    /// drag) aren't overwritten by the thread's previous report.
    audio_seen: Option<seraphim_core::audio::AudioState>,
}

impl SeraphimApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        settings_path: PathBuf,
        startup: Startup,
        i18n: I18n,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        egui_extras::install_image_loaders(ctx);
        crate::fonts::install(ctx);
        theme::apply(ctx);

        let hwnd = hwnd_of(cc);
        if let Some(hwnd) = hwnd {
            seraphim_win::shell::round_corners(hwnd);
            // Seraphim's windows are never in its own previews (PLAN.md §1).
            seraphim_win::shell::exclude_from_capture(hwnd);
        }

        let tray = Tray::new(ctx, &i18n)
            .inspect_err(|e| tracing::warn!("no tray icon: {e:#}"))
            .ok();

        let (tx, reports) = channel();
        let repaint = ctx.clone();
        let watcher = Watcher::start(move |report| {
            let _ = tx.send(report);
            repaint.request_repaint();
        })
        .inspect_err(|e| tracing::error!("display watcher: {e}"))
        .ok();

        if settings.window.start_with_windows {
            // Refresh the Run entry in case the exe moved (PLAN.md §11.3).
            seraphim_win::shell::set_autostart(true);
        }

        let live_geometry = settings.window.geometry;
        // `saved` is what was read, so a first run or an update writes the file at once.
        let saved = settings.clone();
        let mut settings = settings;
        settings.last_seen_version = seraphim_core::VERSION.to_owned();
        Self {
            saved,
            settings,
            settings_path,
            startup,
            i18n,
            tray,
            changelog_open: false,
            settings_open: false,
            live_geometry,
            maximized: false,
            hidden: false,
            displays: if watcher.is_some() {
                Displays::Reading
            } else {
                Displays::Failed("display watcher didn't start".into())
            },
            selected: None,
            _watcher: watcher,
            reports,
            hwnd,
            self_rect: None,
            previews: Previews::new(ctx),
            audio: {
                let repaint = ctx.clone();
                seraphim_win::audio::Audio::start(move || repaint.request_repaint())
                    .inspect_err(|e| tracing::error!("audio thread: {e}"))
                    .ok()
            },
            audio_state: None,
            audio_seen: None,
        }
    }

    pub fn monitors(&self) -> &[Monitor] {
        match &self.displays {
            Displays::Ready(m) => m,
            _ => &[],
        }
    }

    pub fn selected_monitor(&self) -> Option<&Monitor> {
        let key = self.selected.as_ref()?;
        self.monitors().iter().find(|m| &m.key == key)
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
            Command::Select(key) => self.selected = Some(key),
            Command::Identify => {
                let monitors = self.monitors();
                let labels = monitors
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let scale = m.scale_pct.unwrap_or(100);
                        // Mirrored screens show the same desktop: put their boxes side
                        // by side instead of on top of each other.
                        let before =
                            monitors[..i].iter().filter(|o| o.rect == m.rect).count() as i32;
                        let step = 220 * i32::from(scale) / 100;
                        let mut rect = m.rect;
                        rect.x += before * step;
                        seraphim_win::overlay::Label {
                            number: m.number,
                            rect,
                            scale_pct: scale,
                        }
                    })
                    .collect();
                seraphim_win::overlay::identify(labels);
            }
            Command::Open(target) => seraphim_win::shell::open(&target),
            Command::CopyText(text) => ctx.copy_text(text),
            Command::OpenSettings(open) => {
                self.settings_open = open;
                self.changelog_open = false;
            }
            Command::UpdateSettings(new) => {
                if new.window.start_with_windows != self.settings.window.start_with_windows {
                    seraphim_win::shell::set_autostart(new.window.start_with_windows);
                }
                self.settings = *new;
            }
            Command::SetVolume(v) => {
                if let Some(a) = &self.audio {
                    a.set_volume(v);
                }
                // Show it at once; the audio thread confirms within 0.2 s.
                if let Some(s) = &mut self.audio_state {
                    s.volume = v;
                }
            }
            Command::SetMute(m) => {
                if let Some(a) = &self.audio {
                    a.set_mute(m);
                }
                if let Some(s) = &mut self.audio_state {
                    s.muted = m;
                }
            }
            Command::SetOutput(id) => {
                if let Some(a) = &self.audio {
                    a.set_default(&id);
                }
            }
            Command::ResetSettings => {
                let keep_ui = self.settings.ui.clone();
                let keep_version = self.settings.last_seen_version.clone();
                if self.settings.window.start_with_windows {
                    seraphim_win::shell::set_autostart(false);
                }
                self.settings = Settings {
                    ui: keep_ui,
                    last_seen_version: keep_version,
                    ..Settings::default()
                };
                tracing::info!("settings reset to defaults");
            }
        }
    }

    /// In-app shortcuts (Settings → Shortcuts → In Seraphim).
    fn shortcuts(&self, ctx: &Context, out: &mut Vec<Command>) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        if self.settings_open {
            return;
        }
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

    /// Takes the newest display report and keeps the selection valid.
    fn poll_displays(&mut self) {
        let Some(report) = self.reports.try_iter().last() else {
            return;
        };
        match report {
            Ok(monitors) => {
                // Settings broadcasts arrive often and usually change nothing.
                if matches!(&self.displays, Displays::Ready(prev) if *prev == monitors) {
                    return;
                }
                tracing::info!(
                    "{} display(s): {}",
                    monitors.len(),
                    monitors
                        .iter()
                        .map(|m| format!("{} {}", m.gdi_name, m.full_model()))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                let still_there = self
                    .selected
                    .as_ref()
                    .is_some_and(|k| monitors.iter().any(|m| &m.key == k));
                if !still_there {
                    self.selected = monitors
                        .iter()
                        .find(|m| m.primary)
                        .or(monitors.first())
                        .map(|m| m.key.clone());
                }
                self.displays = Displays::Ready(monitors);
            }
            Err(e) => {
                tracing::error!("reading displays: {e}");
                self.displays = Displays::Failed(e);
            }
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

    /// What to capture this frame (PLAN.md §1 "Previews"): nothing when previews are off
    /// or paused; 1 fps thumbnails in the Tabular view; otherwise the toolbar's rate at
    /// the tiles' size, slowed down in the background as Settings → Preview says.
    fn preview_targets(&self, ctx: &Context) -> Vec<Target> {
        let s = &self.settings;
        if !s.ui.preview {
            return Vec::new();
        }
        let (minimized, focused, occluded) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.minimized.unwrap_or(false),
                v.focused.unwrap_or(true),
                v.occluded.unwrap_or(false),
            )
        });
        if (self.hidden || minimized) && s.preview.pause_when_hidden {
            return Vec::new();
        }
        let background = !focused || occluded || self.hidden || minimized;
        let mut interval_ms = match s.ui.view {
            View::Tabular => 1000,
            View::Graphical => 1000 / s.ui.fps.max(1),
        };
        if background {
            match s.preview.background {
                BackgroundPreview::KeepRate => {}
                BackgroundPreview::DropTo1Fps => interval_ms = interval_ms.max(1000),
                BackgroundPreview::Pause => return Vec::new(),
            }
        }
        let tile_px: std::collections::HashMap<String, u32> = ctx
            .data(|d| d.get_temp(egui::Id::unique(previews::TILE_PX_KEY)))
            .unwrap_or_default();
        let quality = match s.preview.quality {
            PreviewQuality::Low => 0.5,
            PreviewQuality::Balanced => 1.0,
            PreviewQuality::High => 1.5,
        };
        let mut seen = std::collections::HashSet::new();
        self.monitors()
            .iter()
            // Mirrors share their source's screen (and GDI name): capture it once.
            .filter(|m| seen.insert(m.gdi_name.clone()))
            .map(|m| {
                let width = match s.ui.view {
                    View::Tabular => previews::THUMB_PX,
                    // Rounded so resizing the window doesn't resend targets every frame.
                    View::Graphical => {
                        let px = tile_px.get(&m.gdi_name).copied().unwrap_or(640) as f32 * quality;
                        ((px / 64.0).ceil() as u32).max(1) * 64
                    }
                };
                Target {
                    gdi_name: m.gdi_name.clone(),
                    rect: m.rect,
                    hdr: m.color.hdr_enabled,
                    sdr_white_nits: m.color.sdr_white_nits.unwrap_or(200.0),
                    peak_nits: m.color.max_nits.unwrap_or(1000.0),
                    width,
                    interval_ms,
                    cursor: s.preview.show_cursor,
                }
            })
            .collect()
    }

    /// Whether an animated equalizer is on screen: the canvas badge (output isn't a
    /// monitor) or the Tabular Sound cell (output is a monitor, not muted).
    fn equalizer_visible(&self, ctx: &Context) -> bool {
        let Some(s) = &self.audio_state else {
            return false;
        };
        let Some(output) = s.default_output() else {
            return false;
        };
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if !s.playing || self.hidden || minimized {
            return false;
        }
        let on_monitor = seraphim_core::audio::monitor_for(output, self.monitors()).is_some();
        match self.settings.ui.view {
            View::Graphical => !on_monitor,
            View::Tabular => on_monitor && !s.muted,
        }
    }

    pub fn settings_path(&self) -> &std::path::Path {
        &self.settings_path
    }

    /// Whether the far-right button is a real × (Close Button = Quit).
    pub fn close_quits(&self) -> bool {
        self.settings.window.close_button == CloseButton::Quit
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
        self.poll_displays();
        self.track_window(ctx);
        if let Some(a) = &self.audio {
            let s = a.state();
            if s != self.audio_seen {
                self.audio_state.clone_from(&s);
                self.audio_seen = s;
            }
        }
        if self.equalizer_visible(ctx) {
            // The activity equalizer animates.
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        self.self_rect = if self.hidden {
            None
        } else {
            self.hwnd.and_then(seraphim_win::shell::frame_bounds)
        };
        let targets = self.preview_targets(ctx);
        self.previews.sync(targets);
        // Field borrows (not `self.monitors()`), so `previews` can be borrowed mutably.
        let monitors = match &self.displays {
            Displays::Ready(m) => m.as_slice(),
            _ => &[],
        };
        self.previews.upload(ctx, monitors, self.self_rect);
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
        if self.settings_open {
            dialogs::settings::show(ui, self, &mut cmds);
        }
        if !self.maximized {
            chrome::resize_edges(ui, &mut cmds);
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
