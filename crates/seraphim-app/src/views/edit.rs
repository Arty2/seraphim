//! Choices for the staged settings, shared by the inspector's dropdowns and the Tabular
//! view's editable cells, so both offer the same values and stage the same commands.

use seraphim_core::model::{Mode, Monitor, MonitorKey, Rotation, format_hz};
use seraphim_core::staging::MonitorSetup;

use crate::app::{Command, SeraphimApp};
use crate::specs;

/// One editable field: the staged value, the choices, and whether it differs from now.
pub struct Choice<T> {
    pub value: T,
    pub options: Vec<(T, String)>,
    pub changed: bool,
}

impl<T: PartialEq> Choice<T> {
    /// The staged value's label.
    pub fn label(&self) -> &str {
        self.options
            .iter()
            .find(|(v, _)| *v == self.value)
            .map_or("", |(_, l)| l.as_str())
    }
}

/// Each field's staged value against what's connected now.
pub struct Fields {
    pub resolution: Choice<(u32, u32)>,
    pub refresh: Choice<u32>,
    pub rotation: Choice<Rotation>,
    /// Index into `mirror_keys`, or `None` for "None".
    pub mirror: Choice<Option<usize>>,
    mirror_keys: Vec<MonitorKey>,
}

/// `m` is the monitor as connected now; `t` its staged setup.
pub fn fields(app: &SeraphimApp, m: &Monitor, t: &MonitorSetup) -> Fields {
    let i18n = &app.i18n;
    let res = (t.mode.width, t.mode.height);
    let resolutions = m
        .resolutions(t.rotation)
        .into_iter()
        .map(|(w, h)| ((w, h), resolution_label(m, t.rotation, w, h)))
        .collect();
    // The native rate, at the native resolution, gets an asterisk as the resolution does.
    let native_rate = m
        .native_mode()
        .filter(|_| m.is_native(t.rotation, res.0, res.1))
        .map(|n| n.refresh_mhz);
    let rate_label = |r: u32| {
        if native_rate.is_some_and(|n| seraphim_core::model::same_rate(n, r)) {
            format!("{} {NATIVE_MARK}", format_hz(r))
        } else {
            format_hz(r)
        }
    };
    let mut rates: Vec<(u32, String)> = m
        .refresh_rates(t.rotation, res.0, res.1)
        .into_iter()
        .map(|r| (r, rate_label(r)))
        .collect();
    // Windows reports the exact rate (143 980 mHz); the driver lists whole hertz (144):
    // the current value is the listed rate that's the same, or the exact one if none is.
    let rate = rates
        .iter()
        .map(|&(r, _)| r)
        .find(|&r| seraphim_core::model::same_rate(r, t.mode.refresh_mhz))
        .unwrap_or_else(|| {
            rates.push((t.mode.refresh_mhz, rate_label(t.mode.refresh_mhz)));
            t.mode.refresh_mhz
        });
    let rotations = [
        Rotation::Landscape,
        Rotation::Portrait,
        Rotation::LandscapeFlipped,
        Rotation::PortraitFlipped,
    ]
    .into_iter()
    .map(|r| (r, specs::orientation_label(i18n, r)))
    .collect();

    // Mirror onto any other monitor that isn't itself mirroring (as staged).
    let sources: Vec<&Monitor> = app
        .monitors()
        .iter()
        .filter(|o| {
            o.key != m.key
                && app
                    .staging
                    .target(&o.key)
                    .is_some_and(|ot| ot.mirror_of.is_none())
        })
        .collect();
    let mirror_ix = t
        .mirror_of
        .as_ref()
        .and_then(|k| sources.iter().position(|o| &o.key == k));
    let mut mirrors = vec![(None, i18n.t("mirror-none"))];
    mirrors.extend(
        sources
            .iter()
            .enumerate()
            .map(|(i, o)| (Some(i), format!("{} · {}", o.number, specs::title(o)))),
    );
    let now_mirror = m
        .mirror_of
        .and_then(|n| {
            app.monitors()
                .iter()
                .find(|o| o.number == n && o.mirror_of.is_none())
        })
        .map(|o| o.key.clone());
    let now_res = if t.rotation.is_portrait() == m.rotation.is_portrait() {
        (m.mode.width, m.mode.height)
    } else {
        (m.mode.height, m.mode.width)
    };

    Fields {
        resolution: Choice {
            value: res,
            options: resolutions,
            changed: res != now_res,
        },
        refresh: Choice {
            value: rate,
            options: rates,
            changed: !seraphim_core::model::same_rate(t.mode.refresh_mhz, m.mode.refresh_mhz),
        },
        rotation: Choice {
            value: t.rotation,
            options: rotations,
            changed: t.rotation != m.rotation,
        },
        mirror: Choice {
            value: mirror_ix,
            options: mirrors,
            changed: t.mirror_of != now_mirror,
        },
        mirror_keys: sources.iter().map(|o| o.key.clone()).collect(),
    }
}

/// "2560 × 1440", with an asterisk for the panel's native resolution.
pub fn resolution_label(m: &Monitor, r: Rotation, w: u32, h: u32) -> String {
    if m.is_native(r, w, h) {
        format!("{w} × {h} {NATIVE_MARK}")
    } else {
        format!("{w} × {h}")
    }
}

/// After the native resolution and refresh rate in their menus.
pub const NATIVE_MARK: &str = "*";

/// A new resolution keeps the refresh rate when it's offered there, else takes the highest.
pub fn stage_resolution(m: &Monitor, t: &MonitorSetup, (w, h): (u32, u32)) -> Command {
    let rates = m.refresh_rates(t.rotation, w, h);
    let rate = rates
        .iter()
        .copied()
        .find(|&r| seraphim_core::model::same_rate(r, t.mode.refresh_mhz))
        .or(rates.first().copied())
        .unwrap_or(t.mode.refresh_mhz);
    Command::StageMode(
        m.key.clone(),
        Mode {
            width: w,
            height: h,
            refresh_mhz: rate,
        },
    )
}

pub fn stage_refresh(m: &Monitor, t: &MonitorSetup, mhz: u32) -> Command {
    Command::StageMode(
        m.key.clone(),
        Mode {
            refresh_mhz: mhz,
            ..t.mode
        },
    )
}

pub fn stage_mirror(f: &Fields, m: &Monitor, pick: Option<usize>) -> Command {
    Command::StageMirror(m.key.clone(), pick.map(|i| f.mirror_keys[i].clone()))
}
