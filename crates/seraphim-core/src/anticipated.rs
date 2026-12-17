//! Anticipated monitors: displays a group expects but that aren't connected, made up by
//! the user with a size, so a layout can be planned before the hardware is here.
//!
//! One is a [`ProfileDisplay`] marked `anticipated`, with a key of no real make
//! ([`key`]). Its physical size is kept with the other monitors' preferences. When a real
//! monitor takes its place, [`Profile::match_anticipated`] gives the display the real
//! monitor's key and details.

use crate::model::{Mode, Monitor, MonitorKey, Rotation};
use crate::profiles::{Profile, ProfileDisplay, match_monitors};
use crate::settings::MatchBy;

/// The resolutions an anticipated monitor's shape is fitted to, small to large: the usual
/// ones from 800 × 600 up.
pub const RESOLUTIONS: &[(u32, u32)] = &[
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1280, 800),
    (1280, 1024),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (1920, 1200),
    (2560, 1080),
    (2560, 1440),
    (2560, 1600),
    (3440, 1440),
    (3840, 1600),
    (3840, 2160),
    (5120, 1440),
    (5120, 2880),
    (7680, 4320),
];

/// What a new anticipated monitor starts as: Full HD.
pub const DEFAULT_RESOLUTION: (u32, u32) = (1920, 1080);
/// And its diagonal, inches.
pub const DEFAULT_DIAGONAL_IN: f64 = 24.0;
/// Its refresh rate, millihertz.
pub const REFRESH_MHZ: u32 = 60_000;

/// Prefix of a default name; the diagonal follows, then [`INCH`].
const NAME_PREFIX: &str = "Anticipated ";
/// The inch sign closing a default name.
const INCH: char = '″';

/// The resolution in [`RESOLUTIONS`] whose shape is closest to `aspect` (width over
/// height); of equally close ones, the nearest Full HD in pixels.
pub fn fit_resolution(aspect: f64) -> (u32, u32) {
    let full_hd = f64::from(DEFAULT_RESOLUTION.0) * f64::from(DEFAULT_RESOLUTION.1);
    let score = |&(w, h): &(u32, u32)| {
        let shape = (f64::from(w) / f64::from(h) / aspect).ln().abs();
        let size = (f64::from(w) * f64::from(h) / full_hd).ln().abs();
        // Shape first (to a hundredth of a log step), then size.
        ((shape * 100.0).round(), size)
    };
    RESOLUTIONS
        .iter()
        .copied()
        .min_by(|a, b| {
            let (sa, sb) = (score(a), score(b));
            sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(DEFAULT_RESOLUTION)
}

/// The name an anticipated monitor has until it's nicknamed, with its diagonal.
pub fn default_name(diagonal_in: f64) -> String {
    format!("{NAME_PREFIX}{diagonal_in:.1}{INCH}")
}

/// Whether `name` is one [`default_name`] made, so a new size may rewrite it.
pub fn is_default_name(name: &str) -> bool {
    name.strip_prefix(NAME_PREFIX)
        .and_then(|rest| rest.strip_suffix(INCH))
        .is_some_and(|n| n.parse::<f64>().is_ok())
}

/// The key of the `n`th anticipated monitor: no real make or serial.
pub fn key(n: u32) -> MonitorKey {
    MonitorKey {
        pnp_id: "ANT".into(),
        product: 0,
        serial: None,
        serial_str: Some(format!("{n:04}")),
        device_path: None,
    }
}

/// Whether `key` is an anticipated monitor's ([`key`]).
pub fn is_anticipated_key(key: &MonitorKey) -> bool {
    key.pnp_id == "ANT" && key.product == 0
}

/// A size in mm of the given diagonal and shape.
pub fn size_mm(diagonal_in: f64, aspect: f64) -> (f64, f64) {
    let w = diagonal_in * 25.4 / (1.0 + 1.0 / (aspect * aspect)).sqrt();
    (w, w / aspect)
}

impl Profile {
    /// Adds an anticipated monitor of `diagonal_in` inches at Full HD, to the right of the
    /// displays already here. Returns its key.
    pub fn add_anticipated(&mut self, diagonal_in: f64) -> MonitorKey {
        let n = (1..)
            .find(|&n| !self.displays.iter().any(|d| d.key == key(n)))
            .unwrap_or(1);
        let (right, top) = self.bounds().map_or((0, 0), |(_, y0, x1, _)| (x1, y0));
        let (w, h) = DEFAULT_RESOLUTION;
        let key = key(n);
        self.displays.push(ProfileDisplay {
            key: key.clone(),
            name: default_name(diagonal_in),
            x: right,
            y: top,
            primary: false,
            mode: Mode {
                width: w,
                height: h,
                refresh_mhz: REFRESH_MHZ,
            },
            rotation: Rotation::default(),
            scale_pct: None,
            hdr: None,
            sdr_white_nits: None,
            brightness: None,
            contrast: None,
            input: None,
            mirror_of: None,
            anticipated: true,
            matched: false,
        });
        key
    }

    /// Changes an anticipated monitor to the resolution fitting a screen of `size_mm`
    /// (width, height), and its default name to the new diagonal. Returns whether `key`
    /// is an anticipated monitor here.
    pub fn resize_anticipated(&mut self, key: &MonitorKey, size_mm: (f64, f64)) -> bool {
        let Some(d) = self
            .displays
            .iter_mut()
            .find(|d| &d.key == key && d.anticipated)
        else {
            return false;
        };
        let (w, h) = fit_resolution(size_mm.0 / size_mm.1.max(f64::EPSILON));
        d.mode.width = w;
        d.mode.height = h;
        if is_default_name(&d.name) {
            d.name = default_name((size_mm.0 * size_mm.0 + size_mm.1 * size_mm.1).sqrt() / 25.4);
        }
        true
    }

    /// Sets an anticipated monitor's resolution by hand.
    pub fn set_anticipated_resolution(&mut self, key: &MonitorKey, (w, h): (u32, u32)) {
        if let Some(d) = self
            .displays
            .iter_mut()
            .find(|d| &d.key == key && d.anticipated)
        {
            d.mode.width = w;
            d.mode.height = h;
        }
    }

    /// Matches the anticipated monitor `key` with the connected `real` one: the display
    /// takes its key, name and settings, keeping its place in the layout. Returns whether
    /// there was such an anticipated monitor, and `real` wasn't already in the group.
    pub fn match_anticipated(&mut self, key: &MonitorKey, real: &Monitor) -> bool {
        if self.displays.iter().any(|d| d.key == real.key) {
            return false;
        }
        let Some(d) = self
            .displays
            .iter_mut()
            .find(|d| &d.key == key && d.anticipated)
        else {
            return false;
        };
        d.key = real.key.clone();
        d.name = real.nickname.clone().unwrap_or_else(|| real.model());
        d.mode = real.mode;
        d.rotation = real.rotation;
        d.scale_pct = real.scale_pct;
        d.hdr = real.color.hdr_supported.then_some(real.color.hdr_enabled);
        d.sdr_white_nits = real.color.sdr_white_nits;
        d.anticipated = false;
        d.matched = true;
        // Mirrors of it follow its key.
        for o in &mut self.displays {
            if o.mirror_of.as_ref() == Some(key) {
                o.mirror_of = Some(real.key.clone());
            }
        }
        true
    }

    /// Takes out the displays no connected monitor matches, anticipated ones too. Returns
    /// how many went.
    pub fn remove_not_connected(&mut self, monitors: &[Monitor], by: MatchBy) -> usize {
        let m = match_monitors(self, monitors, by);
        let gone: Vec<MonitorKey> = m
            .missing
            .iter()
            .map(|&i| self.displays[i].key.clone())
            .collect();
        self.displays.retain(|d| !gone.contains(&d.key));
        self.joins
            .retain(|j| !gone.contains(&j.a) && !gone.contains(&j.b));
        gone.len()
    }

    /// Whether the display for `key` was matched with a real monitor that was anticipated.
    pub fn is_matched(&self, key: &MonitorKey) -> bool {
        self.displays.iter().any(|d| &d.key == key && d.matched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Profile {
        Profile {
            schema_version: crate::profiles::PROFILE_SCHEMA,
            name: "g".into(),
            displays: Vec::new(),
            joins: Vec::new(),
        }
    }

    #[test]
    fn shapes_fit_the_nearest_listed_resolution() {
        assert_eq!(fit_resolution(16.0 / 9.0), (1920, 1080));
        assert_eq!(fit_resolution(4.0 / 3.0), (1024, 768));
        assert_eq!(fit_resolution(21.0 / 9.0), (2560, 1080));
        assert_eq!(fit_resolution(16.0 / 10.0), (1920, 1200));
    }

    #[test]
    fn a_new_one_is_full_hd_beside_the_others_and_unique() {
        let mut p = empty();
        let a = p.add_anticipated(27.0);
        let b = p.add_anticipated(24.0);
        assert_ne!(a, b);
        assert!(is_anticipated_key(&a));
        assert_eq!(
            (p.displays[0].mode.width, p.displays[0].mode.height),
            (1920, 1080)
        );
        assert_eq!(p.displays[1].x, 1920);
        assert_eq!(p.displays[0].name, "Anticipated 27.0″");
    }

    #[test]
    fn resizing_follows_the_shape_and_rewrites_only_a_default_name() {
        let mut p = empty();
        let a = p.add_anticipated(24.0);
        let (w, h) = size_mm(34.0, 21.0 / 9.0);
        assert!(p.resize_anticipated(&a, (w, h)));
        assert_eq!(
            (p.displays[0].mode.width, p.displays[0].mode.height),
            (2560, 1080)
        );
        assert_eq!(p.displays[0].name, "Anticipated 34.0″");
        p.displays[0].name = "Projector".into();
        p.resize_anticipated(&a, size_mm(30.0, 16.0 / 9.0));
        assert_eq!(p.displays[0].name, "Projector");
        assert!(!p.resize_anticipated(&key(99), (500.0, 300.0)));
    }

    #[test]
    fn default_names_are_told_from_chosen_ones() {
        assert!(is_default_name(&default_name(27.5)));
        assert!(!is_default_name("Anticipated projector"));
        assert!(!is_default_name("Desk"));
    }
}
