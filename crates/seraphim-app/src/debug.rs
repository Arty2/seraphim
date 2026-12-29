//! The Settings → Debug report: what's useful for bug reports, as plain text — system
//! specs, the connected monitors, settings that matter and the app's recent warnings and
//! errors. Built from data already in memory; nothing here touches the network.
//!
//! Nothing personal or identifying goes in: no user or computer names (paths start
//! `%USERPROFILE%`), no monitor serial numbers (blanked in the EDID too), device paths,
//! container or endpoint ids, Bluetooth device names, window positions, memory addresses
//! or handles. The finished text is scrubbed once more for anything that slipped through.

use std::fmt::Write as _;

use egui::Context;
use seraphim_core::edid::hex_dump;
use seraphim_core::model::Monitor;

use crate::app::{Displays, SeraphimApp};

pub fn report(app: &SeraphimApp, ctx: &Context) -> String {
    let mut s = String::new();
    let _ = write_report(&mut s, app, ctx);
    scrub(&s, &secrets(app))
}

/// Strings that mustn't appear in the report, with what replaces them.
fn secrets(app: &SeraphimApp) -> Vec<(String, String)> {
    let mut out = environment_secrets(|var| std::env::var(var).ok());
    for m in app.monitors() {
        let k = &m.key;
        // A very short serial ("1") would blank ordinary text; the id below still hides it.
        if let Some(sn) = k.serial_str.as_ref().filter(|s| s.chars().count() >= 4) {
            out.push((sn.clone(), "<serial>".into()));
        }
        if let Some(n) = k.serial {
            out.push((format!("{n:08X}"), "<serial>".into()));
            // A short decimal (many monitors report 1) would blank ordinary numbers.
            if n >= 100_000 {
                out.push((n.to_string(), "<serial>".into()));
            }
        }
        out.push((k.id(), format!("{}-{:04X}-<serial>", k.pnp_id, k.product)));
        if !m.device_path.is_empty() {
            out.push((m.device_path.clone(), "<device path>".into()));
        }
    }
    if let Some(a) = &app.audio_state {
        for o in &a.outputs {
            out.push((o.id.clone(), "<endpoint id>".into()));
        }
    }
    longest_first(&mut out);
    out
}

/// Sorts `secrets` so a path is replaced before a name inside it, and drops empty ones.
fn longest_first(secrets: &mut Vec<(String, String)>) {
    secrets.retain(|(v, _)| !v.trim().is_empty());
    secrets.sort_by_key(|(v, _)| std::cmp::Reverse(v.len()));
}

/// The user's folders, their names and the computer's, from the environment (`var`).
fn environment_secrets(var: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, label) in [
        ("USERPROFILE", "%USERPROFILE%"),
        ("LOCALAPPDATA", "%LOCALAPPDATA%"),
        ("APPDATA", "%APPDATA%"),
    ] {
        if let Some(v) = var(name) {
            out.push((v, label.to_owned()));
        }
    }
    let user = var("USERNAME");
    // The user folder's own name, which needn't be the user name: an account renamed, or
    // made from an e-mail address or in a domain.
    let folder = var("USERPROFILE")
        .and_then(|p| Some(p.trim_end_matches('\\').rsplit('\\').next()?.to_owned()))
        .filter(|f| user.as_ref().is_none_or(|u| !u.eq_ignore_ascii_case(f)));
    for (value, label) in [
        (user, "<user>"),
        (folder, "<user>"),
        (var("COMPUTERNAME"), "<computer>"),
    ] {
        // Very short names would blank ordinary words.
        if let Some(v) = value.filter(|v| v.chars().count() >= 3) {
            out.push((v, label.to_owned()));
        }
    }
    out
}

/// Replaces every `secret` in `text`, ignoring ASCII case.
fn scrub(text: &str, secrets: &[(String, String)]) -> String {
    let mut out = text.to_owned();
    for (secret, with) in secrets {
        let needle = secret.to_ascii_lowercase();
        let mut result = String::with_capacity(out.len());
        let lower = out.to_ascii_lowercase();
        let mut last = 0;
        for (i, _) in lower.match_indices(&needle) {
            result.push_str(&out[last..i]);
            result.push_str(with);
            last = i + needle.len();
        }
        result.push_str(&out[last..]);
        out = result;
    }
    out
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
    writeln!(
        s,
        "CPU threads: {}",
        std::thread::available_parallelism().map_or(0, |n| n.get())
    )?;

    // What went wrong first, under the version and build: what a bug report needs most.
    writeln!(s, "\n[Recent warnings and errors]")?;
    let recent = crate::errors::recent();
    if recent.is_empty() {
        writeln!(s, "None.")?;
    }
    for line in recent {
        writeln!(s, "{line}")?;
    }

    let seed = app.music_pieces.now();
    let (joined, connected) = app.remote.counts();
    writeln!(s, "\n[Remote]")?;
    writeln!(
        s,
        "On: {}, port {}, devices: {joined} joined, {connected} connected",
        app.remote.is_on(),
        app.settings.remote.port
    )?;

    writeln!(s, "\n[Waiting music]")?;
    writeln!(
        s,
        "Seed {seed}{} (--music-seed {seed} plays it again)",
        if app.music_playing() { ", playing" } else { "" }
    )?;
    writeln!(s, "\n[Display connections]")?;
    if app.grace.log().len() == 0 {
        writeln!(s, "No disconnects since start.")?;
    }
    for e in app.grace.log() {
        writeln!(
            s,
            "{} display {} {}",
            seraphim_core::crash::iso_utc(e.at),
            e.number,
            if e.connected {
                "connected"
            } else {
                "disconnected"
            }
        )?;
    }
    if let Some(crash) = crate::errors::last_crash() {
        writeln!(s, "\n[Crash before this start]")?;
        // The exception filter and Windows' record don't pass through `redact`.
        write!(s, "{}", crate::redact::text(&crash))?;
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
        // Size only: where the window sits says nothing useful.
        writeln!(s, "Size: {:.0}×{:.0} (points)", r.width(), r.height())?;
    }
    writeln!(s, "Pixels per point: {ppp} (native {native_ppp:?})")?;
    writeln!(s, "Windows text size: {} %", app.text_scale)?;
    writeln!(
        s,
        "Maximized: {} | widget mode: {}",
        app.maximized,
        app.widget.is_some()
    )?;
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

    if let Some(u) = app.usage() {
        writeln!(
            s,
            "Own use: {} ({} MB working set)",
            u.label(),
            u.working_set / (1 << 20)
        )?;
    }

    writeln!(s, "\n[Previews]")?;
    s.push_str(&app.previews.debug_summary());

    writeln!(s, "\n[Audio]")?;
    match &app.audio_state {
        None => writeln!(
            s,
            "No audio state (no output, or the audio thread didn't start)."
        )?,
        Some(a) => {
            writeln!(
                s,
                "Volume {}% | muted {} | playing {}",
                a.percent(),
                a.muted,
                // Only checked while the equalizer is on screen.
                if app.activity_watched() {
                    if a.playing { "true" } else { "false" }
                } else {
                    "not checked"
                }
            )?;
            for o in &a.outputs {
                let monitor =
                    seraphim_core::audio::monitor_for(o, app.monitors()).map(|m| m.number);
                let default = a.default_id.as_deref() == Some(o.id.as_str());
                // Bluetooth devices are often named after their owner ("Jane's AirPods").
                let adapter = if o.kind == seraphim_core::audio::OutputKind::Bluetooth {
                    "<bluetooth device>"
                } else {
                    o.adapter.as_str()
                };
                writeln!(
                    s,
                    "  {:?}{} \"{}\" on \"{}\" | has container {} → monitor {:?}",
                    o.kind,
                    if default { " (default)" } else { "" },
                    o.name,
                    adapter,
                    o.container_id.is_some(),
                    monitor,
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
            if let Some(why) = app.ddc_blocked(m) {
                writeln!(s, "  {} turned off: {why:?}", m.number)?;
                continue;
            }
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
    // How many, never where they are.
    let projectors = app
        .settings
        .monitors
        .values()
        .filter(|p| p.projector.is_some())
        .count();
    writeln!(s, "projectors over PJLink: {projectors}")?;
    // Where mpv is, by kind only (its path can hold the user's name).
    let place = app.mpv_found.as_deref().map(|p| {
        let exe = std::env::current_exe().ok();
        match seraphim_core::video::mpv_place(p, exe.as_deref().and_then(std::path::Path::parent)) {
            seraphim_core::video::MpvPlace::Beside => "beside Seraphim".to_owned(),
            seraphim_core::video::MpvPlace::Folder(_) => "in a folder beside Seraphim's".to_owned(),
            seraphim_core::video::MpvPlace::Path => "on PATH".to_owned(),
        }
    });
    writeln!(
        s,
        "\n[Video player] chosen {:?} | mpv {} | playing with {} | yt-dlp {}",
        app.settings.test_pattern.video_player,
        place.as_deref().unwrap_or("not found"),
        if app.mpv { "mpv" } else { "Windows" },
        if app.ytdlp { "found" } else { "not found" },
    )?;
    writeln!(
        s,
        "\n[Update check] {} | {}",
        if app.settings.window.check_updates {
            "on"
        } else {
            "off"
        },
        app.update_status
    )?;

    writeln!(s, "\n[Editing]")?;
    writeln!(
        s,
        "{} staged change(s) | {} history entries | {} profile(s) | apply built in: {}",
        app.staging.changes(app.monitors()).len(),
        app.history.len(),
        app.profiles.len(),
        cfg!(feature = "apply")
    )?;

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
    let k = &m.key;
    writeln!(
        s,
        "  Identity: {} {:04X} | serial {} | keyed by device path {} | has container {} | mirror of {:?}",
        k.pnp_id,
        k.product,
        if k.serial.is_some() || k.serial_str.is_some() {
            "present (hidden)"
        } else {
            "none"
        },
        k.device_path.is_some(),
        m.container_id.is_some(),
        m.mirror_of
    )?;
    writeln!(
        s,
        "  Target {}, source {} | adapter {} | {} supported modes",
        m.target.target_id,
        m.target.source_id,
        m.adapter_name.as_deref().unwrap_or("?"),
        m.modes.len()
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
                "  EDID: {} bytes, checksum {} (serial bytes blanked below)",
                raw.len(),
                if e.checksum_ok { "ok" } else { "BAD" }
            )?;
            let mut e = e.clone();
            e.serial = None;
            e.serial_str = None;
            writeln!(s, "  EDID decoded: {e:?}")?;
            for line in hex_dump(&blank_serials(raw)).lines() {
                writeln!(s, "    {line}")?;
            }
        }
        (None, Some(raw)) => {
            writeln!(s, "  EDID: {} bytes, not decodable", raw.len())?;
            for line in hex_dump(&blank_serials(raw)).lines() {
                writeln!(s, "    {line}")?;
            }
        }
        _ => writeln!(s, "  EDID: none")?,
    }
    Ok(())
}

/// The EDID with its serial number (bytes 12–15) and serial-string descriptor (tag 0xFF)
/// zeroed. The checksum no longer matches; that's expected.
fn blank_serials(raw: &[u8]) -> Vec<u8> {
    let mut b = raw.to_vec();
    if b.len() >= 16 {
        b[12..16].fill(0);
    }
    for off in [54usize, 72, 90, 108] {
        if b.len() >= off + 18 && b[off..off + 3] == [0, 0, 0] && b[off + 3] == 0xFF {
            b[off + 5..off + 18].fill(0x20);
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_secrets_case_insensitively() {
        let secrets = vec![
            (r"C:\Users\Jane".to_owned(), "%USERPROFILE%".to_owned()),
            ("Jane".to_owned(), "<user>".to_owned()),
            ("7F2K3J3".to_owned(), "<serial>".to_owned()),
        ];
        let text = r"log at c:\users\jane\x; JANE said 7f2k3j3";
        assert_eq!(
            scrub(text, &secrets),
            r"log at %USERPROFILE%\x; <user> said <serial>"
        );
    }

    /// `text` scrubbed for a user `user` whose folder is `profile`.
    fn scrubbed(user: &str, profile: &str, text: &str) -> String {
        let mut secrets = environment_secrets(|var| match var {
            "USERNAME" => Some(user.to_owned()),
            "USERPROFILE" => Some(profile.to_owned()),
            _ => None,
        });
        longest_first(&mut secrets);
        scrub(text, &secrets)
    }

    #[test]
    fn a_user_folder_named_otherwise_is_scrubbed_too() {
        let text = r"C:\Users\janed\a D:\Backup\JANED\b by Jane Doe";
        assert_eq!(
            scrubbed("Jane Doe", r"C:\Users\janed", text),
            r"%USERPROFILE%\a D:\Backup\<user>\b by <user>"
        );
        // The user name inside the folder's: the longer goes first, whole.
        assert_eq!(
            scrubbed("jane", r"C:\Users\jane.CORP\", r"D:\jane.corp\x, jane"),
            r"D:\<user>\x, <user>"
        );
    }

    #[test]
    fn a_user_folder_named_as_the_user_is_scrubbed_once() {
        assert_eq!(scrubbed("User", r"C:\Users\user", "by User"), "by <user>");
    }

    #[test]
    fn blanks_edid_serials() {
        let mut raw = vec![0u8; 128];
        raw[12..16].copy_from_slice(&[1, 2, 3, 4]);
        raw[72..77].copy_from_slice(&[0, 0, 0, 0xFF, 0]);
        raw[77..84].copy_from_slice(b"7F2K3J3");
        let b = blank_serials(&raw);
        assert_eq!(&b[12..16], &[0, 0, 0, 0]);
        assert!(!b.windows(7).any(|w| w == b"7F2K3J3"));
    }
}
