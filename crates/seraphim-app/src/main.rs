//! Seraphim: see every connected monitor live, with what each one reports about itself.
//! Windows 11 24H2 or later only.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod chrome;
mod fonts;
mod i18n;
mod icons;
mod theme;
mod tray;
mod views;
mod widgets;

use std::path::PathBuf;

use anyhow::Context as _;
use seraphim_core::paths::DataDirs;
use seraphim_core::settings::{LoadOutcome, Settings};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

/// ꙮ app icon for the window and tray. The exe icon comes from `seraphim.ico` (build.rs).
pub const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/seraphim-256.png");

/// Default window size: the mockups' frame.
const DEFAULT_SIZE: [f32; 2] = [1176.0, 716.0];
const MIN_SIZE: [f32; 2] = [640.0, 420.0];

fn main() {
    let dirs = data_dirs();
    let _log_guard = dirs.as_ref().and_then(|d| init_logging(&d.logs));
    tracing::info!("Seraphim {} starting", seraphim_core::VERSION);

    let i18n = i18n::I18n::english();
    if !seraphim_win::os::is_supported() {
        let build = seraphim_win::os::windows_build().unwrap_or(0);
        tracing::error!("unsupported Windows build {build}");
        seraphim_win::shell::error_box(
            &i18n.t("unsupported-windows-title"),
            &i18n.t_args("unsupported-windows", &[("build", build.into())]),
        );
        std::process::exit(1);
    }

    if let Err(e) = run(dirs, i18n) {
        tracing::error!("{e:#}");
        seraphim_win::shell::error_box("Seraphim", &format!("{e:#}"));
        std::process::exit(1);
    }
}

fn run(dirs: Option<DataDirs>, i18n: i18n::I18n) -> anyhow::Result<()> {
    let dirs = dirs.context("couldn't find the user's application data folder")?;
    tracing::info!(
        "data folder {} (portable: {})",
        dirs.root.display(),
        dirs.portable
    );
    let settings_path = dirs.settings_file();
    let settings = load_settings(&settings_path);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(i18n.t("app-name"))
        .with_app_id("seraphim")
        .with_decorations(false)
        .with_min_inner_size(MIN_SIZE)
        .with_inner_size(DEFAULT_SIZE)
        .with_window_level(app::window_level(settings.ui.pinned));
    match eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => tracing::warn!("app icon: {e}"),
    }
    if let (true, Some(g)) = (settings.window.remember_geometry, settings.window.geometry) {
        viewport = viewport
            .with_inner_size([g.width as f32, g.height as f32])
            .with_maximized(g.maximized);
        if seraphim_win::shell::is_on_screen(g.x, g.y, g.width) {
            viewport = viewport.with_position([g.x as f32, g.y as f32]);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Seraphim",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::SeraphimApp::new(
                cc,
                settings,
                settings_path,
                i18n,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("couldn't open the window: {e}"))
}

fn data_dirs() -> Option<DataDirs> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let base = directories::BaseDirs::new();
    // On Windows: config_dir = %APPDATA% (Roaming), data_local_dir = %LOCALAPPDATA%.
    let roaming = base.as_ref().map(|b| b.config_dir().to_path_buf());
    let local = base.as_ref().map(|b| b.data_local_dir().to_path_buf());
    DataDirs::resolve(&exe_dir, roaming.as_deref(), local.as_deref())
}

fn load_settings(path: &std::path::Path) -> Settings {
    let loaded = Settings::load(path);
    match &loaded.outcome {
        LoadOutcome::Loaded => tracing::info!("settings loaded from {}", path.display()),
        LoadOutcome::Missing => tracing::info!("no settings file yet; using defaults"),
        LoadOutcome::Unreadable(e) => {
            tracing::warn!("couldn't read {}: {e}; using defaults", path.display())
        }
        LoadOutcome::Corrupt { error, backup } => tracing::warn!(
            "{} isn't valid TOML ({error}); moved to {}; using defaults",
            path.display(),
            backup.as_ref().map_or_else(
                || "nowhere (rename failed)".into(),
                |b| b.display().to_string()
            ),
        ),
    }
    for fix in &loaded.fixes {
        tracing::warn!("settings: {fix}");
    }
    loaded.settings
}

/// Rolling daily log files (keeps a week), plus stderr in debug builds. Panics are logged.
fn init_logging(dir: &PathBuf) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn"));
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("couldn't create {}: {e}", dir.display());
    }
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("seraphim")
        .filename_suffix("log")
        .max_log_files(7)
        .build(dir);
    let (file_layer, guard) = match appender {
        Ok(a) => {
            let (writer, guard) = tracing_appender::non_blocking(a);
            (
                Some(
                    tracing_subscriber::fmt::layer()
                        .with_ansi(false)
                        .with_writer(writer),
                ),
                Some(guard),
            )
        }
        Err(e) => {
            eprintln!("logging to {} failed: {e}", dir.display());
            (None, None)
        }
    };
    let stderr_layer = cfg!(debug_assertions)
        .then(|| tracing_subscriber::fmt::layer().with_writer(std::io::stderr));
    tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stderr_layer)
        .init();

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        default_hook(info);
    }));
    guard
}
