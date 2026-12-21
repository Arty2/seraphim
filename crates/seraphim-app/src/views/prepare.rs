//! The Inspector's Settings for a monitor of the current setup that isn't connected (an
//! anticipated one too): its resolution, refresh rate, orientation, scale, duplicate,
//! HDR and primary, queued and saved in the setup on Apply, then applied once when it
//! connects at the nearest mode it offers (design/mockups/screen-settings.html).

use egui::Ui;
use seraphim_core::model::{Monitor, Rotation, format_hz, percent};
use seraphim_core::profiles::{
    COMMON_REFRESH_HZ, COMMON_RESOLUTIONS, COMMON_SCALES, ProfileDisplay,
};

use crate::app::{Command, SeraphimApp};
use crate::theme;
use crate::views::inspector::edit_row;
use crate::widgets::{VALUE_W, caps_heading, dropdown, toggle};

/// Shows the rows for `m`, a disconnected monitor's stand-in.
pub fn show(ui: &mut Ui, app: &SeraphimApp, m: &Monitor, out: &mut Vec<Command>) {
    let t = |id: &str| app.i18n.t(id);
    let Some((original, now)) = app.gone_entry(&m.key) else {
        return;
    };
    let can = !app.read_only();
    let stage = |out: &mut Vec<Command>, d: ProfileDisplay| {
        if can {
            out.push(Command::PrepareDisplay(Box::new(d)));
        }
    };
    ui.label(egui::RichText::new(t("prepare-note")).color(theme::TEXT3));
    ui.add_space(8.0);

    caps_heading(ui, &t("sec-display"));
    let portrait = now.rotation.is_portrait();
    let (w, h) = (now.mode.width, now.mode.height);
    // In desktop orientation, as the setup keeps the mode.
    let mut sizes: Vec<(u32, u32)> = COMMON_RESOLUTIONS
        .iter()
        .map(|&(a, b)| if portrait { (b, a) } else { (a, b) })
        .collect();
    if !sizes.contains(&(w, h)) {
        sizes.push((w, h));
    }
    sizes.sort_by_key(|&(a, b)| (u64::from(a) * u64::from(b), a));
    let sizes: Vec<((u32, u32), String)> = sizes
        .into_iter()
        .map(|(a, b)| ((a, b), format!("{a} × {b}")))
        .collect();
    edit_row(
        ui,
        &t("k-resolution"),
        (w, h) != (original.mode.width, original.mode.height),
        |ui| {
            ui.add_enabled_ui(can, |ui| {
                if let Some((a, b)) = dropdown(ui, (w, h), &sizes, VALUE_W) {
                    let mut d = now.clone();
                    d.mode.width = a;
                    d.mode.height = b;
                    stage(out, d);
                }
            });
        },
    );
    let mut rates: Vec<u32> = COMMON_REFRESH_HZ.iter().map(|hz| hz * 1000).collect();
    if !rates.contains(&now.mode.refresh_mhz) {
        rates.push(now.mode.refresh_mhz);
        rates.sort_unstable();
    }
    let rates: Vec<(u32, String)> = rates.into_iter().map(|r| (r, format_hz(r))).collect();
    edit_row(
        ui,
        &t("k-refresh-rate"),
        now.mode.refresh_mhz != original.mode.refresh_mhz,
        |ui| {
            ui.add_enabled_ui(can, |ui| {
                if let Some(r) = dropdown(ui, now.mode.refresh_mhz, &rates, VALUE_W) {
                    let mut d = now.clone();
                    d.mode.refresh_mhz = r;
                    stage(out, d);
                }
            });
        },
    );
    let rotations: Vec<(Rotation, String)> = [
        Rotation::Landscape,
        Rotation::Portrait,
        Rotation::LandscapeFlipped,
        Rotation::PortraitFlipped,
    ]
    .into_iter()
    .map(|r| (r, crate::specs::orientation_label(&app.i18n, r)))
    .collect();
    edit_row(
        ui,
        &t("k-orientation"),
        now.rotation != original.rotation,
        |ui| {
            ui.add_enabled_ui(can, |ui| {
                if let Some(r) = dropdown(ui, now.rotation, &rotations, VALUE_W) {
                    let mut d = now.clone();
                    // Turned a quarter: the mode turns with it, as the desktop's does.
                    if r.is_portrait() != d.rotation.is_portrait() {
                        std::mem::swap(&mut d.mode.width, &mut d.mode.height);
                    }
                    d.rotation = r;
                    stage(out, d);
                }
            });
        },
    );
    let scale = now.scale_pct.unwrap_or(COMMON_SCALES[0]);
    let mut scales: Vec<u16> = COMMON_SCALES.to_vec();
    if !scales.contains(&scale) {
        scales.push(scale);
        scales.sort_unstable();
    }
    let scales: Vec<(u16, String)> = scales.into_iter().map(|p| (p, percent(p))).collect();
    edit_row(
        ui,
        &t("k-scale"),
        now.scale_pct != original.scale_pct,
        |ui| {
            ui.add_enabled_ui(can, |ui| {
                if let Some(p) = dropdown(ui, scale, &scales, VALUE_W) {
                    let mut d = now.clone();
                    d.scale_pct = Some(p);
                    stage(out, d);
                }
            });
        },
    );
    ui.add_space(8.0);

    caps_heading(ui, &t("sec-mode"));
    // Duplicate: none (it extends), or another monitor of the setup that isn't a
    // duplicate itself, by its index in the list.
    let setup: Vec<ProfileDisplay> = app
        .active_profile()
        .into_iter()
        .flat_map(|p| p.displays.iter().cloned())
        .chain(app.staging.planned().iter().cloned())
        .collect();
    let mut sources: Vec<(Option<usize>, String)> = vec![(None, t("mirror-none"))];
    for (i, d) in setup.iter().enumerate() {
        let mirrors = app
            .staging
            .prepared_for(&d.key)
            .map_or(d.mirror_of.is_some(), |e| e.mirror_of.is_some());
        if d.key == now.key || mirrors {
            continue;
        }
        let label = match app.monitors().iter().find(|c| c.key == d.key) {
            Some(c) => format!("{} · {}", c.number, crate::specs::title(c)),
            None => app
                .disconnected_title(&d.key)
                .unwrap_or_else(|| d.name.clone()),
        };
        sources.push((Some(i), label));
    }
    let of = now
        .mirror_of
        .as_ref()
        .and_then(|k| setup.iter().position(|d| &d.key == k));
    edit_row(
        ui,
        &t("k-mirror"),
        now.mirror_of != original.mirror_of,
        |ui| {
            ui.add_enabled_ui(can, |ui| {
                if let Some(pick) = dropdown(ui, of, &sources, VALUE_W) {
                    let mut d = now.clone();
                    d.mirror_of = pick.and_then(|i| setup.get(i)).map(|s| s.key.clone());
                    stage(out, d);
                }
            });
        },
    );
    ui.add_space(8.0);

    caps_heading(ui, &t("sec-color"));
    // A known monitor without HDR: nothing to set. An anticipated one may have it.
    if now.hdr.is_none() && !now.planned {
        crate::widgets::kv_row(ui, &t("k-hdr"), &t("not-supported"));
    } else {
        let on = now.hdr.unwrap_or(false);
        edit_row(ui, &t("k-hdr"), now.hdr != original.hdr, |ui| {
            if toggle(ui, on, can).clicked() {
                let mut d = now.clone();
                d.hdr = Some(!on);
                stage(out, d);
            }
        });
    }
    ui.add_space(8.0);

    caps_heading(ui, &t("sec-role"));
    edit_row(ui, &t("k-primary"), now.primary != original.primary, |ui| {
        // On: it becomes the main display when it connects.
        let scheduled = t("prepare-primary-on");
        // A duplicate can't be the main display.
        let resp = crate::widgets::toggle_worded(
            ui,
            now.primary,
            can && now.mirror_of.is_none(),
            Some(&scheduled),
        )
        .on_hover_text(t("prepare-primary-tip"));
        if resp.clicked() {
            let mut d = now.clone();
            d.primary = !now.primary;
            stage(out, d);
        }
    });
    let audience = app.is_audience(&m.key);
    edit_row(ui, &t("k-audience"), false, |ui| {
        if toggle(ui, audience, true)
            .on_hover_text(t("audience-toggle-tip"))
            .clicked()
        {
            out.push(Command::ToggleAudience(m.key.clone()));
        }
    });
    ui.add_space(8.0);
}
