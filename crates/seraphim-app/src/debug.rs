//! The Settings → Debug report: everything useful for development and bug reports, as
//! plain text. Built from data already in memory; nothing here touches the network.

use std::fmt::Write as _;

use egui::Context;
use seraphim_core::edid::hex_dump;
use seraphim_core::model::Monitor;

use crate::app::{Displays, SeraphimApp};

pub fn report(app: &SeraphimApp, ctx: &Context) -> String {
    let mut s = String::new();
    let _ = write_report(&mut s, app, ctx);
    s
}

fn write_report(s: &mut String, app: &SeraphimApp, ctx: &Context) -> std::fmt::Result {
    let build = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    writeln!(
        s,
        "Seraphim {} ({build}, {})",
        seraphim_core::VERSION,
        std::env::consts::ARCH
    )?;
    writeln!(
        s,
        "Windows build {}",
        seraphim_win::os::windows_build().map_or_else(|| "unknown".into(), |b| b.to_string())
    )?;
    if let Ok(exe) = std::env::current_exe() {
        writeln!(s, "Exe: {}", exe.display())?;
    }

    let d = &app.startup.dirs;
    writeln!(s, "\n[Files]")?;
    writeln!(
        s,
        "Data folder: {} (portable: {})",
        d.root.display(),
        d.portable
    )?;
    writeln!(
        s,
        "Settings: {} — {}",
        app.settings_path().display(),
        app.startup.settings_load
    )?;
    for fix in &app.startup.settings_fixes {
        writeln!(s, "  fixed on load: {fix}")?;
    }
    writeln!(s, "Logs: {}", d.logs.display())?;

    writeln!(s, "\n[Window]")?;
    let (outer, ppp, native_ppp) = ctx.input(|i| {
        (
            i.viewport().outer_rect,
            i.pixels_per_point,
            i.viewport().native_pixels_per_point,
        )
    });
    if let Some(r) = outer {
        writeln!(
            s,
            "Outer rect: {:.0},{:.0} {:.0}×{:.0} (points)",
            r.min.x,
            r.min.y,
            r.width(),
            r.height()
        )?;
    }
    writeln!(s, "Pixels per point: {ppp} (native {native_ppp:?})")?;
    writeln!(s, "Maximized: {}", app.maximized)?;
    let u = &app.settings.ui;
    writeln!(
        s,
        "UI: view={:?} preview={} interactive={} fps={} inspector={} tab={:?} pinned={} units={:?}",
        u.view,
        u.preview,
        u.interactive,
        u.fps,
        u.inspector,
        u.inspector_tab,
        u.pinned,
        u.canvas_units
    )?;

    writeln!(s, "\n[Previews]")?;
    s.push_str(&app.previews.debug_summary());
    if let Some(r) = app.self_rect {
        writeln!(
            s,
            "Seraphim window (desktop px): {},{} {}×{}",
            r.x, r.y, r.w, r.h
        )?;
    }

    writeln!(s, "\n[Audio]")?;
    match &app.audio_state {
        None => writeln!(
            s,
            "No audio state (no output, or the audio thread didn't start)."
        )?,
        Some(a) => {
            writeln!(
                s,
                "Default: {:?} | volume {}% | muted {} | playing {}",
                a.default_id,
                a.percent(),
                a.muted,
                a.playing
            )?;
            for o in &a.outputs {
                let monitor =
                    seraphim_core::audio::monitor_for(o, app.monitors()).map(|m| m.number);
                writeln!(
                    s,
                    "  {:?} \"{}\" name \"{}\" adapter \"{}\" container {:?} → monitor {:?}\n    id {}",
                    o.kind,
                    o.friendly,
                    o.name,
                    o.adapter,
                    o.container_id.map(|c| format!("{c:032x}")),
                    monitor,
                    o.id
                )?;
            }
        }
    }

    writeln!(s, "\n[Displays]")?;
    match &app.displays {
        Displays::Reading => writeln!(s, "Still reading.")?,
        Displays::Failed(e) => writeln!(s, "Failed: {e}")?,
        Displays::Ready(monitors) => {
            writeln!(s, "{} active", monitors.len())?;
            for m in monitors {
                monitor(s, m)?;
            }
        }
    }
    writeln!(s, "\n[DDC/CI] (read-only)")?;
    if let Displays::Ready(monitors) = &app.displays {
        for m in monitors {
            match app.ddc_state.get(&m.key.id()) {
                None => writeln!(s, "  {} not read yet / no HMONITOR", m.number)?,
                Some(d) if !d.responds() => writeln!(s, "  {} no answer", m.number)?,
                Some(d) => writeln!(
                    s,
                    "  {} brightness {:?} contrast {:?} input {:?} inputs {:?} mccs {:?} model {:?}",
                    m.number, d.brightness, d.contrast, d.input, d.inputs, d.mccs, d.model
                )?,
            }
        }
    }
    writeln!(s, "  {} history entries", app.history.len())?;
    Ok(())
}

fn monitor(s: &mut String, m: &Monitor) -> std::fmt::Result {
    writeln!(
        s,
        "\n#{} {}{}",
        m.number,
        m.gdi_name,
        if m.primary { " (primary)" } else { "" }
    )?;
    writeln!(
        s,
        "  Name: {} | model {} | brand {} | friendly \"{}\"",
        m.full_model(),
        m.model(),
        m.brand(),
        m.friendly_name
    )?;
    writeln!(s, "  Key: {:?}", m.key)?;
    writeln!(
        s,
        "  Device path: {} | container {:?} | mirror of {:?}",
        m.device_path,
        m.container_id.map(|c| format!("{c:032x}")),
        m.mirror_of
    )?;
    writeln!(
        s,
        "  Target: adapter LUID {:#x}, target {}, source {} | adapter {}",
        m.target.adapter_luid,
        m.target.target_id,
        m.target.source_id,
        m.adapter_name.as_deref().unwrap_or("?")
    )?;
    writeln!(
        s,
        "  Output: {:?} | rotation {:?} ({}°)",
        m.output,
        m.rotation,
        m.rotation.degrees()
    )?;
    writeln!(
        s,
        "  Rect: {},{} {}×{}",
        m.rect.x, m.rect.y, m.rect.w, m.rect.h
    )?;
    writeln!(
        s,
        "  Mode: {}×{} @ {} mHz | scale {:?}%",
        m.mode.width, m.mode.height, m.mode.refresh_mhz, m.scale_pct
    )?;
    writeln!(
        s,
        "  Size: native {:?} mm, current {:?} mm, diagonal {:?} in, ppi {:?}",
        m.native_size_mm(),
        m.size_mm(),
        m.diagonal_in(),
        m.ppi()
    )?;
    writeln!(s, "  Color: {:?}", m.color)?;
    match (&m.edid, &m.edid_raw) {
        (Some(e), Some(raw)) => {
            writeln!(
                s,
                "  EDID: {} bytes, checksum {}",
                raw.len(),
                if e.checksum_ok { "ok" } else { "BAD" }
            )?;
            writeln!(s, "  EDID decoded: {e:?}")?;
            for line in hex_dump(raw).lines() {
                writeln!(s, "    {line}")?;
            }
        }
        (None, Some(raw)) => {
            writeln!(s, "  EDID: {} bytes, not decodable", raw.len())?;
            for line in hex_dump(raw).lines() {
                writeln!(s, "    {line}")?;
            }
        }
        _ => writeln!(s, "  EDID: none")?,
    }
    Ok(())
}
