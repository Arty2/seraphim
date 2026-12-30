//! Seraphim: see every connected monitor live, with what each one reports about itself.
//! Windows 11 24H2 or later only.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod chrome;
mod debug;
mod demo;
mod dialogs;
mod errors;
mod folders;
mod fonts;
mod freeze;
mod hotkeys;
mod i18n;
mod icons;
mod media;
mod messages;
mod previews;
mod redact;
mod specs;
mod theme;
mod tray;
mod views;
mod widgets;

use std::path::PathBuf;

use anyhow::Context as _;
use seraphim_core::logcap::{self, Capped};
use seraphim_core::paths::DataDirs;
use seraphim_core::settings::{LoadOutcome, Settings};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

/// ꙮ app icon for the window and tray. The exe icon comes from `seraphim.ico` (build.rs).
pub const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/seraphim-256.png");
/// The window's icon on a light taskbar, as it's set at start: dark ꙮ.
const APP_ICON_LIGHT_PNG: &[u8] = include_bytes!("../../../assets/icon/seraphim-light-256.png");

/// Default window size: the mockups' frame.
const DEFAULT_SIZE: [f32; 2] = [1176.0, 716.0];
pub const MIN_SIZE: [f32; 2] = [640.0, 420.0];

fn main() {
    // Before anything can load a library by its name.
    let libraries = seraphim_win::dll::load_from_system32();
    // `--demo`: made-up monitors in a throwaway settings folder; `--screenshots <dir>`
    // (implies --demo) saves a PNG of each main view there and quits; with `--scene
    // <name>`, only that one.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let screenshots = args
        .iter()
        .position(|a| a == "--screenshots")
        .and_then(|i| args.get(i + 1))
        // `--screenshots --demo` names no folder: don't save into one called "--demo".
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from);
    // `--scene <name>`: save only that one.
    let scene = args
        .iter()
        .position(|a| a == "--scene")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .cloned();
    let demo = (screenshots.is_some() || args.iter().any(|a| a == "--demo"))
        .then_some(demo::DemoRun { screenshots, scene });
    let dirs = if demo.is_some() {
        demo_dirs()
    } else {
        data_dirs()
    };
    let _log_guard = dirs.as_ref().and_then(|d| init_logging(&d.logs));
    tracing::info!("Seraphim {} starting", seraphim_core::VERSION);
    if let Err(e) = libraries {
        tracing::warn!(error = %e, "a library of Windows' wasn't loaded from System32");
    }
    // Before any screen draws a timer.
    fonts::install_timer();
    if let Some(d) = &dirs {
        seraphim_win::crash::install(d.logs.clone(), seraphim_core::VERSION);
    }

    let i18n = i18n::I18n::english();
    // The demo touches no display APIs, so it runs anywhere (CI's Windows Server too).
    if demo.is_none() && !seraphim_win::os::is_supported() {
        let build = seraphim_win::os::windows_build().unwrap_or(0);
        tracing::error!("unsupported Windows build {build}");
        seraphim_win::shell::error_box(
            &i18n.t("unsupported-windows-title"),
            &i18n.t_args("unsupported-windows", &[("build", build.into())]),
        );
        std::process::exit(1);
    }

    // One Seraphim at a time: a second launch brings the first forward and quits (a
    // second `--tray` start, as Start with Windows or seraphim-cli make, just quits). The
    // demo runs on its own data, so it may run beside the real one.
    let instance = if demo.is_some() {
        None
    } else {
        let come_forward = !std::env::args().any(|a| a == "--tray");
        match seraphim_win::instance::SingleInstance::acquire(come_forward) {
            Ok(Some(i)) => Some(i),
            Ok(None) => {
                tracing::info!("already running; left it as it is or asked it forward");
                return;
            }
            Err(e) => {
                tracing::warn!("single-instance check failed, carrying on: {e}");
                None
            }
        }
    };

    // The demo's data folder is a fresh temporary one: nothing to look back on.
    let logs = dirs
        .as_ref()
        .filter(|_| demo.is_none())
        .map(|d| d.logs.clone());
    if let Some(logs) = &logs {
        let unclean = check_last_run(logs);
        announce_crashes(logs, unclean);
    }
    let result = run(dirs, i18n, demo, instance);
    // Perhaps in the middle of a DDC/CI read: the PC didn't go down in it.
    seraphim_win::ddc::leave();
    // A clean exit, however it went: the next start doesn't look for a crash. Only this
    // run's marker: after an update's handover it's the new copy's.
    if let Some(logs) = &logs {
        let marker = logs.join(seraphim_core::crash::RUNNING);
        let mine = std::fs::read_to_string(&marker).ok().is_none_or(|t| {
            seraphim_core::crash::running_pid(&t).is_none_or(|p| p == std::process::id())
        });
        if mine {
            let _ = std::fs::remove_file(marker);
        }
    }
    if let Err(e) = result {
        tracing::error!("{e:#}");
        seraphim_win::shell::error_box("Seraphim", &format!("{e:#}"));
        std::process::exit(1);
    }
}

/// Whether the last run ended some other way than a clean exit (returned), and if so,
/// why: a run that crashed in a way it couldn't report itself (stack overflow, fail-fast,
/// a hang Windows ended) gets a report from Windows' own record. Then marks this run as
/// running.
fn check_last_run(logs: &std::path::Path) -> bool {
    use seraphim_core::crash;
    let marker = logs.join(crash::RUNNING);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let last = std::fs::read_to_string(&marker).ok();
    let unclean = last.is_some();
    if let Some((since, pid)) = last
        .as_deref()
        .and_then(|t| Some((crash::running_since(t)?, crash::running_pid(t))))
    {
        let names: Vec<String> = std::fs::read_dir(logs)
            .map(|es| {
                es.filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        // Seraphim's own exception report, or a freeze it never recovered from, written
        // during that run (a panic report can be from a background thread the run
        // survived, and a recovered freeze from before however it ended: neither counts).
        let first = crash::file_name(since);
        let reported = crash::unseen(&names).iter().any(|n| {
            crash::written_order(n).0 >= crash::written_order(&first).0
                && std::fs::read_to_string(logs.join(n)).is_ok_and(|t| {
                    let s = crash::summary(&t);
                    s.starts_with("exception") || (s.starts_with("freeze") && !crash::recovered(&t))
                })
        });
        if !reported {
            let exe = std::env::current_exe()
                .ok()
                .and_then(|p| p.file_name()?.to_str().map(str::to_owned))
                .unwrap_or_else(|| "seraphim.exe".into());
            let record = seraphim_win::crash::windows_records_since(since)
                .iter()
                .filter_map(|x| crash::parse_event(x))
                // That run's process: not another copy (the demo) that crashed meanwhile.
                .find(|r| {
                    r.app.eq_ignore_ascii_case(&exe)
                        && (r.pid.is_none() || pid.is_none() || r.pid == pid)
                });
            match record {
                Some(r) => {
                    let report = crash::from_windows(
                        &r,
                        seraphim_core::VERSION,
                        seraphim_win::os::windows_build(),
                    );
                    let _ = seraphim_win::crash::save(logs, now, &crash::render(&report));
                }
                None => tracing::warn!(
                    "Seraphim didn't close normally last time, and Windows recorded no \
                     crash: Windows shut down, it was ended from Task Manager, or the PC \
                     lost power"
                ),
            }
        }
    }
    let text = crash::running_text(now, std::process::id());
    if let Err(e) = std::fs::create_dir_all(logs).and_then(|()| std::fs::write(&marker, text)) {
        tracing::warn!(error = %e, "couldn't write the running marker");
    }
    unclean
}

fn run(
    dirs: Option<DataDirs>,
    i18n: i18n::I18n,
    demo: Option<demo::DemoRun>,
    instance: Option<seraphim_win::instance::SingleInstance>,
) -> anyhow::Result<()> {
    // Shown in the error box if starting fails.
    let no_window = i18n.t("err-no-window");
    let dirs = dirs.with_context(|| i18n.t("err-no-data-folder"))?;
    tracing::info!(
        "data folder {} (portable: {})",
        redact::path(&dirs.root),
        dirs.portable
    );
    let settings_path = dirs.settings_file();
    let (settings, settings_load, settings_fixes, settings_writable, keys_writable) =
        load_settings(&settings_path);
    // The Sync pattern's click, moved as last set.
    seraphim_win::sync_audio::set_offset_ms(settings.test_pattern.sync_offset_ms);
    // `--tray` (Start with Windows): the window starts hidden, Seraphim in the tray.
    let in_tray = demo.is_none() && std::env::args().any(|a| a == "--tray");
    let startup = app::Startup {
        in_tray,
        dirs,
        settings_load,
        settings_fixes,
        settings_writable,
        keys_writable,
        demo,
        instance,
        transparent: settings.window.widget_transparent,
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(i18n.t("app-name"))
        .with_app_id("seraphim")
        .with_decorations(false)
        .with_min_inner_size(MIN_SIZE)
        .with_inner_size(DEFAULT_SIZE)
        // The full window is never on top; only the pinned widget is.
        .with_window_level(app::window_level(false))
        .with_visible(!in_tray)
        // For the widget's see-through background (Settings → Interactive), as set at start.
        .with_transparent(startup.transparent);
    let icon = if seraphim_win::os::light_taskbar() {
        APP_ICON_LIGHT_PNG
    } else {
        APP_ICON_PNG
    };
    match eframe::icon_data::from_png_bytes(icon) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => tracing::warn!("app icon: {e}"),
    }
    let mut restored_position = false;
    if let (true, Some(g)) = (settings.window.remember_geometry, settings.window.geometry) {
        viewport = viewport
            .with_inner_size([g.width as f32, g.height as f32])
            .with_maximized(g.maximized);
        // The saved position is in points, the check in desktop pixels; close enough to
        // catch a window left on a monitor that's gone.
        if seraphim_win::shell::is_on_screen(g.x, g.y, g.width) {
            viewport = viewport.with_position([g.x as f32, g.y as f32]);
            restored_position = true;
        }
    }

    // The screenshots' size, whatever was saved: room for the canvas beside the docked
    // Show panel and the Inspector.
    if startup
        .demo
        .as_ref()
        .is_some_and(|d| d.screenshots.is_some())
    {
        viewport = viewport
            .with_inner_size(demo::SHOT_SIZE)
            .with_maximized(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        // eframe's centring overrides any position, so only centre when none was restored.
        centered: !restored_position,
        wgpu_options: gpu_options(startup.transparent),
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
                startup,
                i18n,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{no_window} ({e})"))
}

/// The renderer: DirectX 12 only, on the power-saving GPU.
///
/// eframe's default starts Vulkan, DirectX 12 and OpenGL to pick one, loading every GPU
/// vendor's Vulkan driver (tens of MB) for nothing; every GPU Windows 11 runs on has
/// DirectX 12. It also asks for the high-performance GPU, which on a laptop wakes the
/// discrete GPU and its power draw for a few rectangles. wgpu's own environment variables
/// (`WGPU_BACKEND`, `WGPU_POWER_PREF`) still override both, for troubleshooting.
///
/// A see-through window (`transparent`) presents through a DirectComposition visual: a
/// swapchain made straight from the window has no alpha on DirectX 12, so the background
/// would stay opaque (and egui warns for each window). `WGPU_DX12_PRESENTATION_SYSTEM`
/// still overrides it.
///
/// Shaders are compiled with Windows' own compiler: left to itself, wgpu first looks for
/// `dxcompiler.dll`, which Windows doesn't have, so one planted beside the exe would run.
/// `WGPU_DX12_COMPILER` still overrides it.
fn gpu_options(transparent: bool) -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew, wgpu};
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12);
    setup.power_preference =
        wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
    let dx12 = &mut setup.instance_descriptor.backend_options.dx12;
    dx12.shader_compiler = wgpu::Dx12Compiler::from_env().unwrap_or(wgpu::Dx12Compiler::Fxc);
    if transparent {
        dx12.presentation_system =
            wgpu::Dx12SwapchainKind::from_env().unwrap_or(wgpu::Dx12SwapchainKind::DxgiFromVisual);
    }
    WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

/// A fresh folder under %TEMP% for a demo run, so the user's own settings, profiles and
/// history are neither read nor touched.
///
/// The shipped sounds and patterns are copied in from beside the app, so the demo has
/// them and a sound dropped on its soundboard stays in the copy.
fn demo_dirs() -> Option<DataDirs> {
    // Windows gives a process's number again once it has ended; the time is new each run.
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let root = std::env::temp_dir().join(format!("seraphim-demo-{started}-{}", std::process::id()));
    let dirs = DataDirs {
        logs: root.join("logs"),
        app: root.clone(),
        root,
        portable: false,
    };
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|e| Some(e.parent()?.to_path_buf()))
    {
        let shipped = DataDirs {
            app: exe_dir,
            ..dirs.clone()
        };
        copy_files(&shipped.sounds(), &dirs.sounds());
        copy_files(&shipped.patterns(), &dirs.patterns());
    }
    Some(dirs)
}

/// Copies the files (not folders) in `from` into `to`, made if missing. Best effort: a
/// file that can't be copied is left out (its button or pattern shows empty).
fn copy_files(from: &std::path::Path, to: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    if std::fs::create_dir_all(to).is_err() {
        return;
    }
    for e in entries.flatten() {
        if e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::copy(e.path(), to.join(e.file_name()));
        }
    }
}

fn data_dirs() -> Option<DataDirs> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let base = directories::BaseDirs::new();
    // On Windows: config_dir = %APPDATA% (Roaming), data_local_dir = %LOCALAPPDATA%.
    let roaming = base.as_ref().map(|b| b.config_dir().to_path_buf());
    let local = base.as_ref().map(|b| b.data_local_dir().to_path_buf());
    DataDirs::resolve(&exe_dir, roaming.as_deref(), local.as_deref())
}

/// Loads `seraphim.conf.toml`, logging what happened. Returns the settings, a one-line
/// summary and the fixes (for Settings → Debug), and whether saving over the file is safe.
fn load_settings(path: &std::path::Path) -> (Settings, String, Vec<String>, bool, bool) {
    let loaded = Settings::load(path);
    let writable = loaded.outcome.may_overwrite();
    let summary = match &loaded.outcome {
        LoadOutcome::Loaded => "loaded".to_owned(),
        LoadOutcome::Missing => "not found; defaults".to_owned(),
        LoadOutcome::Unreadable(e) => format!("unreadable ({e}); defaults"),
        LoadOutcome::Corrupt { error, backup } => format!(
            "not valid TOML ({error}); moved to {}; defaults",
            backup.as_ref().map_or_else(
                || "nowhere (rename failed)".into(),
                |b| b.display().to_string()
            ),
        ),
        LoadOutcome::Newer { version, backup } => match backup {
            Some(b) => format!(
                "from a newer Seraphim (schema {version}); copied to {}",
                b.display()
            ),
            None => format!("from a newer Seraphim (schema {version}); couldn't copy it aside"),
        },
    };
    let summary = if writable {
        summary
    } else {
        format!("{summary}; changes kept for this session only")
    };
    match &loaded.outcome {
        LoadOutcome::Loaded | LoadOutcome::Missing => {
            tracing::info!(
                "settings {}: {}",
                redact::path(path),
                redact::text(&summary)
            );
        }
        // Worth the toolbar's warning sign: the user's settings were replaced.
        _ => tracing::warn!(
            "settings {}: {}",
            redact::path(path),
            redact::text(&summary)
        ),
    }
    let fixes: Vec<String> = loaded.fixes.iter().map(ToString::to_string).collect();
    for fix in &fixes {
        tracing::warn!("settings: {fix}");
    }
    let may_write_keys = loaded.may_write_keys;
    (loaded.settings, summary, fixes, writable, may_write_keys)
}

/// How much the newest daily log holds: today's, once the appender has opened it.
fn newest_log_len(dir: &std::path::Path) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let logs = entries.filter(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        name.starts_with("seraphim.") && name.ends_with(".log")
    });
    // Named by date: the last by name is the newest.
    let newest = logs.max_by_key(std::fs::DirEntry::file_name);
    newest
        .and_then(|e| e.metadata().ok())
        .map_or(0, |m| m.len())
}

/// Rolling daily log files (keeps a week, each up to [`logcap::DAY_MOST`]), plus stderr in
/// debug builds. Panics are logged.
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
            let (writer, guard) = tracing_appender::non_blocking(Capped::new(
                a,
                newest_log_len(dir),
                logcap::DAY_MOST,
            ));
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
        .with(errors::Recent::layer())
        .init();

    let default_hook = std::panic::take_hook();
    let logs = dir.clone();
    std::panic::set_hook(Box::new(move |info| {
        // First: the pointer may be hidden for Find My Mouse, and this may be the end.
        seraphim_win::pattern::show_cursor_after_crash();
        tracing::error!(panic = %redact::text(&info.to_string()), "panic");
        // Written straight to its own file: the log's writer may not get to flush.
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let report = seraphim_core::crash::Report {
            kind: "panic",
            what: redact::text(&what),
            at: info
                .location()
                .map_or_else(|| "unknown".into(), ToString::to_string),
            thread: std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_owned(),
            version: seraphim_core::VERSION.to_owned(),
            windows_build: seraphim_win::os::windows_build(),
            exe_base: seraphim_win::crash::exe_base(),
            backtrace: redact::text(&std::backtrace::Backtrace::force_capture().to_string()),
        };
        if let Ok(path) = seraphim_win::crash::write(&logs, &report) {
            tracing::error!(report = %redact::path(&path), "crash report written");
        }
        default_hook(info);
    }));
    guard
}

/// Reports from crashes since the last start: each is logged once, as an error when the
/// last run didn't close normally (`unclean`) and as a warning when it survived (both
/// show under the toolbar's warning sign), the newest is kept for the Debug report, and
/// old ones are deleted.
fn announce_crashes(logs: &std::path::Path, unclean: bool) {
    use seraphim_core::crash;
    let Ok(entries) = std::fs::read_dir(logs) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    for old in crash::to_prune(&names) {
        let _ = std::fs::remove_file(logs.join(old));
    }
    for name in crash::unseen(&names) {
        let path = logs.join(&name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        // A run that still closed normally survived it (a background thread's panic).
        let summary = redact::text(crash::summary(&text));
        let froze = summary.starts_with("freeze");
        if froze && unclean && !crash::recovered(&text) {
            tracing::error!(report = %name, summary = %summary, "Seraphim froze and was closed last time");
        } else if froze {
            tracing::warn!(report = %name, summary = %summary, "Seraphim froze for a while last time");
        } else if unclean {
            tracing::error!(report = %name, summary = %summary, "Seraphim crashed last time");
        } else {
            tracing::warn!(
                report = %name,
                summary = %summary,
                "part of Seraphim failed last time; it kept running"
            );
        }
        errors::set_last_crash(text);
        let _ = std::fs::rename(&path, logs.join(crash::seen_name(&name)));
    }
}
