//! Display profiles (PLAN.md §6 "Profiles"): saved setups, matched to the connected
//! monitors by EDID identity.
//!
//! - One TOML file per profile in `profiles\`, with a `schema_version`.
//! - Matching by "Model + Serial" (default) or "Model Only" (Settings → Profiles).
//! - Monitors in a profile that aren't connected show as "N missing"; loading applies
//!   what matches.
//! - Import / export: a single-file bundle of several profiles.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ddc::{BRIGHTNESS_VCP, CONTRAST_VCP};
use crate::join::Join;
use crate::model::{IRect, Mode, Monitor, MonitorKey, Rotation};
use crate::settings::{MatchBy, write_atomic};

/// Profile files' format version.
pub const PROFILE_SCHEMA: u32 = 2;

/// One monitor as a profile remembers it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileDisplay {
    pub key: MonitorKey,
    /// Name to show when the monitor isn't connected (nickname or model).
    pub name: String,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub primary: bool,
    pub mode: Mode,
    #[serde(default)]
    pub rotation: Rotation,
    #[serde(default)]
    pub scale_pct: Option<u16>,
    #[serde(default)]
    pub hdr: Option<bool>,
    #[serde(default)]
    pub sdr_white_nits: Option<f32>,
    #[serde(default)]
    pub brightness: Option<u8>,
    #[serde(default)]
    pub contrast: Option<u8>,
    #[serde(default)]
    pub input: Option<u16>,
    /// Key of the monitor this one mirrors, if it's in a clone group.
    #[serde(default)]
    pub mirror_of: Option<MonitorKey>,
    /// An anticipated monitor: placed in the setup before it was ever connected, with a
    /// [`planned_key`]. Never paired by make, model or port; [`planned_fits`] says which
    /// new monitor can take it over.
    #[serde(default, skip_serializing_if = "is_false")]
    pub planned: bool,
    /// An anticipated monitor's physical size (width, height in millimetres), if it was
    /// drawn in Physical or its density was known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_mm: Option<(f64, f64)>,
    /// Its settings were set while it wasn't connected: applied once when it connects
    /// (its resolution the nearest it offers), then this goes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub apply_on_connect: bool,
    /// A projector: loading the profile switches it on over PJLink, on a PC that has its
    /// address and password.
    #[serde(default, skip_serializing_if = "is_false")]
    pub power_on: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// An anticipated monitor's key's device path starts with this (no real one does).
pub const PLANNED: &str = "planned:";

/// The key of the `n`th anticipated monitor: no make, model or serial.
pub fn planned_key(n: u32) -> MonitorKey {
    MonitorKey {
        pnp_id: String::new(),
        product: 0,
        serial: None,
        serial_str: None,
        device_path: Some(format!("{PLANNED}{n}")),
    }
}

/// The number of an anticipated monitor's key, if it's one.
pub fn planned_number(key: &MonitorKey) -> Option<u32> {
    key.device_path
        .as_deref()?
        .strip_prefix(PLANNED)?
        .parse()
        .ok()
}

/// The refresh rate an anticipated monitor is given (60 Hz), in millihertz.
const PLANNED_REFRESH_MHZ: u32 = 60_000;

/// Full HD, the resolution of an anticipated monitor drawn in Physical until it's
/// matched (turned for a portrait one).
pub const PLANNED_PHYSICAL_MODE: (u32, u32) = (1920, 1080);

/// The most pixels a planned display has on a side: 8K's width.
pub const PLANNED_MAX_PX: u32 = 7680;

/// The diagonal, inches, of a planned display added in the Table view.
pub const PLANNED_DIAGONAL_IN: f64 = 24.0;

/// Where a planned display added without a place goes: Full HD, to the right of `others`,
/// its top level with the rightmost one's.
pub fn planned_beside(others: &[IRect]) -> IRect {
    let (w, h) = PLANNED_PHYSICAL_MODE;
    let (x, y) = others
        .iter()
        .max_by_key(|r| r.x + r.w)
        .map_or((0, 0), |r| (r.x + r.w, r.y));
    IRect::new(
        x,
        y,
        i32::try_from(w).unwrap_or(i32::MAX),
        i32::try_from(h).unwrap_or(i32::MAX),
    )
}

/// A screen's width and height in millimetres from its diagonal (inches) and its shape
/// (width over height).
pub fn size_from_diagonal(diagonal_in: f64, aspect: f64) -> (f64, f64) {
    let w = diagonal_in * 25.4 / (1.0 + 1.0 / (aspect * aspect)).sqrt();
    (w, w / aspect)
}

/// Whether two sizes are within this share of each other (a monitor's reported size is
/// rounded).
const SIZE_TOLERANCE: f64 = 0.05;

/// Whether a connected monitor that no setup knows can be the anticipated `d`: the same
/// resolution (either way round), or, both sizes known, the same diagonal and shape
/// within 5 %.
pub fn planned_fits(d: &ProfileDisplay, m: &Monitor) -> bool {
    if !d.planned {
        return false;
    }
    let (w, h) = (m.mode.width, m.mode.height);
    let (dw, dh) = (d.mode.width, d.mode.height);
    if (w, h) == (dw, dh) || (w, h) == (dh, dw) {
        return true;
    }
    let (Some((aw, ah)), Some((bw, bh))) = (d.size_mm, m.size_mm()) else {
        return false;
    };
    let near = |a: f64, b: f64| a > 0.0 && b > 0.0 && (a - b).abs() / a.max(b) <= SIZE_TOLERANCE;
    let shape = |w: f64, h: f64| w.max(h) / w.min(h).max(1e-9);
    near(aw.hypot(ah), bw.hypot(bh)) && near(shape(aw, ah), shape(bw, bh))
}

/// Resolutions offered for a monitor that isn't connected (landscape; turned for a
/// portrait one), besides its own.
pub const COMMON_RESOLUTIONS: [(u32, u32); 12] = [
    (1280, 720),
    (1280, 1024),
    (1366, 768),
    (1600, 900),
    (1920, 1080),
    (1920, 1200),
    (2560, 1080),
    (2560, 1440),
    (2560, 1600),
    (3440, 1440),
    (3840, 2160),
    (5120, 2880),
];

/// Refresh rates (Hz) offered for a monitor that isn't connected, besides its own.
pub const COMMON_REFRESH_HZ: [u32; 11] = [24, 30, 50, 60, 75, 100, 120, 144, 165, 240, 360];

/// Scales (%) offered for a monitor that isn't connected; when it connects, one it
/// doesn't offer is left as it is.
pub const COMMON_SCALES: [u16; 9] = [100, 125, 150, 175, 200, 225, 250, 300, 350];

/// Words in an anticipated monitor's name that say nothing of which monitor it is.
const GENERIC_WORDS: [&str; 8] = [
    "monitor", "display", "screen", "the", "my", "new", "inch", "inches",
];

/// A name cue's word shorter than this must equal a monitor's word ("LG"); one this
/// long may start it or be started by it ("U2723" for "U2723QE").
const CUE_PREFIX_MIN: usize = 3;

/// Lowercase letter-and-digit words, generic and bare short numbers ("27″") left out.
fn cue_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 2 && !GENERIC_WORDS.contains(&w.as_str()))
        .filter(|w| w.chars().count() >= CUE_PREFIX_MIN || !w.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

/// Whether `cue`, an anticipated monitor's name or nickname, loosely names `m`: one of
/// its words is the brand, the maker or (the start of) a word of the model.
pub fn name_cue(cue: &str, m: &Monitor) -> bool {
    let theirs = cue_words(&format!(
        "{} {} {} {}",
        m.brand(),
        m.manufacturer(),
        m.full_model(),
        m.friendly_name
    ));
    cue_words(cue).iter().any(|w| {
        theirs.iter().any(|t| {
            t == w
                || (w.chars().count() >= CUE_PREFIX_MIN
                    && t.chars().count() >= CUE_PREFIX_MIN
                    && (t.starts_with(w.as_str()) || w.starts_with(t.as_str())))
        })
    })
}

/// Which anticipated monitors (each with its nickname) a new monitor can be.
///
/// Those whose name or nickname names it ([`name_cue`]), whatever their size; with
/// none, those it fits ([`planned_fits`]).
pub fn planned_for(m: &Monitor, planned: &[(&ProfileDisplay, Option<&str>)]) -> Vec<MonitorKey> {
    let named: Vec<MonitorKey> = planned
        .iter()
        .filter(|(d, nick)| {
            d.planned && (name_cue(&d.name, m) || nick.is_some_and(|n| name_cue(n, m)))
        })
        .map(|(d, _)| d.key.clone())
        .collect();
    if !named.is_empty() {
        return named;
    }
    planned
        .iter()
        .filter(|(d, _)| planned_fits(d, m))
        .map(|(d, _)| d.key.clone())
        .collect()
}

/// The display name of a stand-in for a profile's monitor that isn't connected starts
/// with this (no real one does: they're `\\.\DISPLAYn`); the screen's show id follows.
pub const STAND_IN: &str = "disconnected:";

/// The show id of a stand-in's display name ([`ProfileDisplay::stand_in`]).
pub fn stand_in_id(gdi_name: &str) -> Option<&str> {
    gdi_name.strip_prefix(STAND_IN)
}

impl ProfileDisplay {
    /// An anticipated monitor called `name`, at `rect` (the setup's coordinates; its size
    /// is the resolution), `size_mm` if known.
    pub fn planned(key: MonitorKey, name: &str, rect: IRect, size_mm: Option<(f64, f64)>) -> Self {
        Self {
            key,
            name: name.to_owned(),
            x: rect.x,
            y: rect.y,
            primary: false,
            mode: Mode {
                width: u32::try_from(rect.w.max(1)).unwrap_or(1),
                height: u32::try_from(rect.h.max(1)).unwrap_or(1),
                refresh_mhz: PLANNED_REFRESH_MHZ,
            },
            rotation: Rotation::default(),
            scale_pct: None,
            hdr: None,
            sdr_white_nits: None,
            brightness: None,
            contrast: None,
            input: None,
            mirror_of: None,
            planned: true,
            size_mm,
            apply_on_connect: false,
            power_on: false,
        }
    }

    /// A monitor standing in for this one while it isn't connected, at `rect`: the Show
    /// panel and the blackout eye set up its screen for when it's back. Its display name
    /// is [`STAND_IN`] and its show id, so nothing finds it on the desktop; its number 0.
    pub fn stand_in(&self, rect: crate::model::IRect) -> Monitor {
        use crate::model::{ColorState, OutputTech, TargetRef};
        Monitor {
            key: self.key.clone(),
            number: 0,
            gdi_name: format!("{STAND_IN}{}", self.key.id()),
            target: TargetRef::default(),
            friendly_name: self.name.clone(),
            device_path: String::new(),
            container_id: None,
            adapter_name: None,
            output: OutputTech::Other,
            via_usb: None,
            rect,
            primary: self.primary,
            rotation: self.rotation,
            mode: self.mode,
            scale_pct: self.scale_pct,
            scale_options: Vec::new(),
            mirror_of: None,
            nickname: Some(self.name.clone()),
            // An anticipated monitor's size, as drawn; others' is in the prefs.
            size_override_mm: self.size_mm,
            modes: Vec::new(),
            color: ColorState::default(),
            edid_raw: None,
            edid: None,
        }
    }
}

/// A saved display setup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub schema_version: u32,
    pub name: String,
    /// Every setting is stored: a version-1 file's `stored` choice is read and ignored.
    pub displays: Vec<ProfileDisplay>,
    /// Monitors joined into one screen ([`crate::join`]), by their keys. Loading the
    /// profile sets them at once: joins are Seraphim's own, nothing to apply.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joins: Vec<Join>,
}

/// Why a profile file couldn't be read.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("not a Seraphim profile: {0}")]
    Format(#[from] crate::tomlfile::Error),
    #[error("made by a newer Seraphim (schema {0}); update Seraphim to read it")]
    Newer(u32),
    #[error("{0}")]
    Io(#[from] io::Error),
}

impl Profile {
    /// A profile of the current setup.
    pub fn from_current(name: &str, monitors: &[Monitor]) -> Self {
        let displays = monitors
            .iter()
            .map(|m| ProfileDisplay {
                key: m.key.clone(),
                name: m.nickname.clone().unwrap_or_else(|| m.model()),
                x: m.rect.x,
                y: m.rect.y,
                primary: m.primary,
                mode: m.mode,
                rotation: m.rotation,
                scale_pct: m.scale_pct,
                hdr: m.color.hdr_supported.then_some(m.color.hdr_enabled),
                sdr_white_nits: m.color.sdr_white_nits,
                // DDC/CI values arrive in M4.
                brightness: None,
                contrast: None,
                input: None,
                mirror_of: m
                    .mirror_of
                    .and_then(|n| {
                        monitors
                            .iter()
                            .find(|o| o.number == n && o.mirror_of.is_none())
                    })
                    .map(|o| o.key.clone()),
                planned: false,
                size_mm: None,
                apply_on_connect: false,
                power_on: false,
            })
            .collect();
        Self {
            schema_version: PROFILE_SCHEMA,
            name: name.to_owned(),
            displays,
            joins: Vec::new(),
        }
    }

    /// The same profile, also keeping `previous`'s monitors that aren't connected (its
    /// anticipated ones among them) where it had them: saving over a setup doesn't drop
    /// them; Remove from Setup does.
    pub fn keeping_disconnected(
        mut self,
        previous: &Profile,
        monitors: &[Monitor],
        by: MatchBy,
    ) -> Self {
        let m = match_monitors(previous, monitors, by);
        let (dx, dy) = previous.offset(monitors, by);
        let planned = (0..previous.displays.len()).filter(|&i| previous.displays[i].planned);
        for i in m.missing.into_iter().chain(planned) {
            let mut d = previous.displays[i].clone();
            if self.displays.iter().any(|o| o.key == d.key) {
                continue;
            }
            d.x += dx;
            d.y += dy;
            self.displays.push(d);
        }
        self
    }

    /// The same profile, its displays switched on with it where `previous` has them so: a
    /// choice, not something read from the monitors.
    pub fn keeping_power_on(
        mut self,
        previous: &Profile,
        monitors: &[Monitor],
        by: MatchBy,
    ) -> Self {
        for key in previous.to_switch_on(monitors, by) {
            if let Some(d) = self.displays.iter_mut().find(|d| d.key == key) {
                d.power_on = true;
            }
        }
        self
    }

    /// The same profile, with the brightness, contrast and input that `previous` has for its
    /// displays, for those that don't tell theirs now.
    pub fn keeping_ddc(mut self, previous: &Profile, monitors: &[Monitor], by: MatchBy) -> Self {
        for (was, now) in match_monitors(previous, monitors, by).pairs {
            let (was, key) = (&previous.displays[was], &monitors[now].key);
            if let Some(d) = self.displays.iter_mut().find(|d| d.key == *key) {
                d.brightness = d.brightness.or(was.brightness);
                d.contrast = d.contrast.or(was.contrast);
                d.input = d.input.or(was.input);
            }
        }
        self
    }

    /// The displays to switch on with the profile: a connected one by its key now, one
    /// that isn't by the key the profile has.
    pub fn to_switch_on(&self, monitors: &[Monitor], by: MatchBy) -> Vec<MonitorKey> {
        let m = match_monitors(self, monitors, by);
        self.displays
            .iter()
            .enumerate()
            .filter(|(_, d)| d.power_on)
            .map(|(i, d)| {
                m.pairs
                    .iter()
                    .find(|&&(pi, _)| pi == i)
                    .map_or_else(|| d.key.clone(), |&(_, mi)| monitors[mi].key.clone())
            })
            .collect()
    }

    /// The same profile, storing `joins`.
    pub fn with_joins(mut self, joins: &[Join]) -> Self {
        self.joins = joins.to_vec();
        self
    }

    /// The profile's joins for the connected monitors: each pair's keys swapped for the
    /// connected monitors they match, and pairs with a monitor missing left out.
    pub fn joins_for(&self, monitors: &[Monitor], by: MatchBy) -> Vec<Join> {
        let m = match_monitors(self, monitors, by);
        let connected = |k: &MonitorKey| {
            let pi = self.displays.iter().position(|d| &d.key == k)?;
            let &(_, mi) = m.pairs.iter().find(|&&(p, _)| p == pi)?;
            Some(monitors[mi].key.clone())
        };
        self.joins
            .iter()
            .filter_map(|j| {
                Some(Join {
                    a: connected(&j.a)?,
                    b: connected(&j.b)?,
                    ..j.clone()
                })
            })
            .collect()
    }

    /// The brightness (VCP 0x10) and contrast (0x12) the profile saved, in percent, for
    /// each connected monitor it matches: what loading it sets over DDC/CI. The input
    /// source is saved but never switched (the monitor would leave this PC).
    pub fn ddc_for(&self, monitors: &[Monitor], by: MatchBy) -> Vec<(MonitorKey, u8, u8)> {
        let m = match_monitors(self, monitors, by);
        let mut out = Vec::new();
        for &(pi, mi) in &m.pairs {
            let d = &self.displays[pi];
            let key = &monitors[mi].key;
            for (code, pct) in [(BRIGHTNESS_VCP, d.brightness), (CONTRAST_VCP, d.contrast)] {
                if let Some(pct) = pct {
                    out.push((key.clone(), code, pct.min(100)));
                }
            }
        }
        out
    }

    /// The profile as its file's TOML.
    pub fn to_toml(&self) -> String {
        crate::tomlfile::to_string(self).expect("profiles always serialise")
    }

    /// Reads a profile file's TOML.
    ///
    /// # Errors
    /// [`ProfileError::Format`] when it isn't a profile, [`ProfileError::Newer`] when a
    /// newer Seraphim wrote it.
    pub fn from_toml(text: &str) -> Result<Self, ProfileError> {
        let p: Profile = crate::tomlfile::from_str(text)?;
        if p.schema_version > PROFILE_SCHEMA {
            return Err(ProfileError::Newer(p.schema_version));
        }
        Ok(p)
    }

    /// Bounding box of the stored layout, for the mini layout thumbnail.
    pub fn bounds(&self) -> Option<(i32, i32, i32, i32)> {
        let rects: Vec<(i32, i32, i32, i32)> = self
            .displays
            .iter()
            .filter(|d| d.mirror_of.is_none())
            .map(|d| {
                (
                    d.x,
                    d.y,
                    d.x + d.mode.width as i32,
                    d.y + d.mode.height as i32,
                )
            })
            .collect();
        let x0 = rects.iter().map(|r| r.0).min()?;
        let y0 = rects.iter().map(|r| r.1).min()?;
        let x1 = rects.iter().map(|r| r.2).max()?;
        let y1 = rects.iter().map(|r| r.3).max()?;
        Some((x0, y0, x1, y1))
    }
}

impl Profile {
    /// How far the connected monitors of the profile have moved from where it keeps them,
    /// by the primary if it's one of them, else the first: the profile's displays that
    /// aren't connected move as far (undocked, the laptop becomes the primary at 0, 0).
    pub fn offset(&self, monitors: &[Monitor], by: MatchBy) -> (i32, i32) {
        let m = match_monitors(self, monitors, by);
        let anchor = m
            .pairs
            .iter()
            .find(|&&(_, mi)| monitors[mi].primary)
            .or_else(|| m.pairs.first());
        anchor.map_or((0, 0), |&(pi, mi)| {
            let d = &self.displays[pi];
            (monitors[mi].rect.x - d.x, monitors[mi].rect.y - d.y)
        })
    }

    /// Takes out the displays no connected monitor matches, anticipated ones too. Returns
    /// how many went.
    pub fn remove_not_connected(&mut self, monitors: &[Monitor], by: MatchBy) -> usize {
        let m = match_monitors(self, monitors, by);
        let gone: Vec<MonitorKey> = m
            .missing
            .iter()
            .map(|&i| self.displays[i].key.clone())
            .chain(
                self.displays
                    .iter()
                    .filter(|d| d.planned)
                    .map(|d| d.key.clone()),
            )
            .collect();
        self.displays.retain(|d| !gone.contains(&d.key));
        // A connected one that duplicated one of them extends.
        for d in &mut self.displays {
            d.mirror_of.take_if(|k| gone.contains(k));
        }
        self.joins
            .retain(|j| !gone.contains(&j.a) && !gone.contains(&j.b));
        gone.len()
    }

    /// The anticipated monitors' next free number.
    pub fn next_planned(&self, also: &[MonitorKey]) -> u32 {
        self.displays
            .iter()
            .map(|d| &d.key)
            .chain(also)
            .filter_map(planned_number)
            .max()
            .map_or(1, |n| n + 1)
    }

    /// The profile's duplicates with no connected monitor: they have no place of their own.
    pub fn disconnected_duplicates(
        &self,
        monitors: &[Monitor],
        by: MatchBy,
    ) -> Vec<&ProfileDisplay> {
        match_monitors(self, monitors, by)
            .missing
            .into_iter()
            .map(|i| &self.displays[i])
            .filter(|d| d.mirror_of.is_some())
            .collect()
    }

    /// The number of the connected display `d`, one of this profile's, duplicates.
    pub fn source_of(&self, d: &ProfileDisplay, monitors: &[Monitor], by: MatchBy) -> Option<u32> {
        mirror_source(self, &match_monitors(self, monitors, by), monitors, d)
    }

    /// Gives the profile's `old` display the key it has now, wherever the profile names it:
    /// matched by its model or after a change of port, it had another. One that has the key
    /// already takes `old` in exchange, so no two end up with the same.
    pub fn rekey(&mut self, old: &MonitorKey, new: &MonitorKey) {
        let keys = self
            .displays
            .iter_mut()
            .flat_map(|d| std::iter::once(&mut d.key).chain(d.mirror_of.as_mut()))
            .chain(self.joins.iter_mut().flat_map(|j| [&mut j.a, &mut j.b]));
        for k in keys {
            if k == old {
                *k = new.clone();
            } else if k == new {
                *k = old.clone();
            }
        }
    }

    /// The profile's displays with no connected monitor, each where the profile has it
    /// beside the ones still connected: its saved place, moved as far as a connected
    /// monitor of the profile has moved since (undocked, the laptop becomes the primary
    /// at 0, 0). A mirror shares its source's place, so it has none.
    pub fn disconnected<'a>(
        &'a self,
        monitors: &[Monitor],
        by: MatchBy,
    ) -> Vec<(&'a ProfileDisplay, IRect)> {
        let m = match_monitors(self, monitors, by);
        let (dx, dy) = self.offset(monitors, by);
        let planned = (0..self.displays.len()).filter(|&i| self.displays[i].planned);
        m.missing
            .into_iter()
            .chain(planned)
            .map(|i| &self.displays[i])
            .filter(|d| d.mirror_of.is_none())
            .map(|d| {
                let r = IRect::new(
                    d.x + dx,
                    d.y + dy,
                    i32::try_from(d.mode.width).unwrap_or(i32::MAX),
                    i32::try_from(d.mode.height).unwrap_or(i32::MAX),
                );
                (d, r)
            })
            .collect()
    }
}

/// How a profile's monitors pair up with the connected ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Match {
    /// (index in `profile.displays`, index in the monitor list)
    pub pairs: Vec<(usize, usize)>,
    /// Profile displays with no connected monitor (anticipated ones aren't counted: they
    /// were never connected).
    pub missing: Vec<usize>,
    /// Connected monitors the profile doesn't mention.
    pub extra: Vec<usize>,
}

/// Pairs profile displays with connected monitors.
///
/// "Model and Serial" goes by the serial first, so a monitor is found whichever port it's
/// on: the exact key (same serial, and the same port for identical monitors sharing a
/// serial), then the same make, model and serial on any port. A monitor without a serial
/// pairs by its port, or else by model when it's the only one of its model left unpaired
/// on both sides (so it's still found after moving to another port). "Model Only" pairs
/// identical models in display-number order.
pub fn match_monitors(profile: &Profile, monitors: &[Monitor], by: MatchBy) -> Match {
    let mut used = vec![false; monitors.len()];
    // Anticipated monitors pair with nothing here: only `planned_fits` takes them over.
    let mut paired: Vec<bool> = profile.displays.iter().map(|d| d.planned).collect();
    let mut m = Match::default();
    let mut pass = |same: &dyn Fn(&MonitorKey, &MonitorKey) -> bool| {
        for (pi, d) in profile.displays.iter().enumerate() {
            if paired[pi] {
                continue;
            }
            let found = (0..monitors.len()).find(|&i| !used[i] && same(&d.key, &monitors[i].key));
            if let Some(i) = found {
                used[i] = true;
                paired[pi] = true;
                m.pairs.push((pi, i));
            }
        }
    };
    match by {
        MatchBy::ModelAndSerial => {
            pass(&|a, b| a == b);
            pass(&MonitorKey::same_serial);
        }
        MatchBy::ModelOnly => pass(&MonitorKey::same_model),
    }
    if by == MatchBy::ModelAndSerial {
        // Serial-less monitors that moved port: only when the pairing is unambiguous.
        let left: Vec<usize> = (0..profile.displays.len())
            .filter(|&p| !paired[p])
            .collect();
        for pi in left {
            let d = &profile.displays[pi].key;
            if d.has_serial() {
                continue;
            }
            let candidates: Vec<usize> = (0..monitors.len())
                .filter(|&i| {
                    !used[i] && !monitors[i].key.has_serial() && monitors[i].key.same_model(d)
                })
                .collect();
            let rivals = (0..profile.displays.len())
                .filter(|&p| {
                    !paired[p]
                        && !profile.displays[p].key.has_serial()
                        && profile.displays[p].key.same_model(d)
                })
                .count();
            if let [i] = candidates[..]
                && rivals == 1
            {
                used[i] = true;
                paired[pi] = true;
                m.pairs.push((pi, i));
            }
        }
    }
    m.pairs.sort_unstable();
    m.missing = (0..profile.displays.len())
        .filter(|&p| !paired[p])
        .collect();
    m.extra = (0..monitors.len()).filter(|&i| !used[i]).collect();
    m
}

/// One way the connected setup differs from a profile, by display number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difference {
    Position(u32),
    Primary(u32),
    Duplicate(u32),
    /// Resolution or refresh rate.
    Mode(u32),
    Orientation(u32),
    Scale(u32),
    Hdr(u32),
    /// A connected monitor the profile doesn't have.
    NotInProfile(u32),
    /// A join only one side has, or with another overlap, seam or desktop setting.
    Join(u32, u32),
}

/// How many settings the connected setup differs from the profile in: the length of
/// [`difference_list`]. The one rule for "matches the profile" ([`matches_current`]).
pub fn differences(profile: &Profile, monitors: &[Monitor], joins: &[Join], by: MatchBy) -> usize {
    difference_list(profile, monitors, joins, by).len()
}

/// What differs between the connected setup and the profile.
///
/// Per matched monitor: position, primary, Duplicate, mode, orientation, scale and HDR;
/// each connected monitor the profile doesn't have; and the joins (`joins`: the ones set
/// now). Missing monitors aren't listed (they're reported on their own).
pub fn difference_list(
    profile: &Profile,
    monitors: &[Monitor],
    joins: &[Join],
    by: MatchBy,
) -> Vec<Difference> {
    let mut v = display_differences(profile, monitors, by);
    v.extend(join_differences(profile, joins, monitors, by));
    v
}

/// The profile's display settings the connected monitors differ in.
fn display_differences(profile: &Profile, monitors: &[Monitor], by: MatchBy) -> Vec<Difference> {
    let m = match_monitors(profile, monitors, by);
    let mut v = Vec::new();
    for &(pi, mi) in &m.pairs {
        let d = &profile.displays[pi];
        let mon = &monitors[mi];
        let n = mon.number;
        let checks = [
            (
                (d.x, d.y) != (mon.rect.x, mon.rect.y),
                Difference::Position(n),
            ),
            (d.primary != mon.primary, Difference::Primary(n)),
            // Duplicate: the screen it mirrors, as loading would stage it (a mirror whose
            // source isn't connected extends).
            (
                mirror_source(profile, &m, monitors, d) != mon.mirror_of,
                Difference::Duplicate(n),
            ),
            (
                d.mode.width != mon.mode.width
                    || d.mode.height != mon.mode.height
                    || !crate::model::same_rate(d.mode.refresh_mhz, mon.mode.refresh_mhz),
                Difference::Mode(n),
            ),
            (d.rotation != mon.rotation, Difference::Orientation(n)),
            // Only a scale Windows offers the display: loading stages no other, so it
            // would never match after loading.
            (
                d.scale_pct
                    .is_some_and(|p| Some(p) != mon.scale_pct && mon.scale_options.contains(&p)),
                Difference::Scale(n),
            ),
            (
                // Only where there's HDR (another port may have none): loading can't set it.
                d.hdr
                    .is_some_and(|h| mon.color.hdr_supported && h != mon.color.hdr_enabled),
                Difference::Hdr(n),
            ),
        ];
        v.extend(checks.into_iter().filter(|c| c.0).map(|c| c.1));
    }
    v.extend(
        m.extra
            .iter()
            .map(|&i| Difference::NotInProfile(monitors[i].number)),
    );
    v
}

/// The display number a profile display mirrors on the connected setup: its source's
/// connected monitor, `None` when it extends or its source isn't connected.
fn mirror_source(
    profile: &Profile,
    m: &Match,
    monitors: &[Monitor],
    d: &ProfileDisplay,
) -> Option<u32> {
    let k = d.mirror_of.as_ref()?;
    let pi = profile.displays.iter().position(|x| &x.key == k)?;
    let &(_, mi) = m.pairs.iter().find(|p| p.0 == pi)?;
    Some(monitors[mi].number)
}

/// The joins that differ between the profile (for the connected monitors) and `joins`:
/// each pair only one side has, or that both have with another setting.
fn join_differences(
    profile: &Profile,
    joins: &[Join],
    monitors: &[Monitor],
    by: MatchBy,
) -> Vec<Difference> {
    let saved = profile.joins_for(monitors, by);
    let same_pair = |x: &Join, y: &Join| (x.a == y.a && x.b == y.b) || (x.a == y.b && x.b == y.a);
    let differs = |x: &Join, from: &[Join]| {
        !from.iter().any(|y| {
            same_pair(x, y)
                && x.overlap_px == y.overlap_px
                && x.seam == y.seam
                && x.desktop == y.desktop
                && x.fade == y.fade
        })
    };
    let number = |k: &MonitorKey| {
        monitors
            .iter()
            .find(|m| &m.key == k)
            .map_or(0, |m| m.number)
    };
    let pair = |j: &Join| Difference::Join(number(&j.a), number(&j.b));
    let changed_or_new = joins.iter().filter(|j| differs(j, &saved)).map(pair);
    let gone = saved
        .iter()
        .filter(|s| !joins.iter().any(|j| same_pair(j, s)))
        .map(pair);
    changed_or_new.chain(gone).collect()
}

/// Whether the connected setup already is this profile (for "Matches profile" and
/// "current"): every monitor matched, and no [`differences`].
pub fn matches_current(
    profile: &Profile,
    monitors: &[Monitor],
    joins: &[Join],
    by: MatchBy,
) -> bool {
    match_monitors(profile, monitors, by).missing.is_empty()
        && differences(profile, monitors, joins, by) == 0
}

/// "Name", or "Name 2", "Name 3"… so it doesn't clash with `existing` (case-insensitive).
pub fn unique_name(base: &str, existing: &[&str]) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "Setup" } else { base };
    let taken = |n: &str| existing.iter().any(|e| e.eq_ignore_ascii_case(n));
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !taken(n))
        .expect("unbounded")
}

/// File name for a profile, safe on Windows and unique per exact name.
///
/// Its name in lowercase with anything unusual dropped, then a short hash of the exact
/// name, so names that slug alike ("Work", "Work!") get their own files and reserved
/// Windows names ("CON", "NUL") are never a whole file name.
pub fn file_name(name: &str) -> String {
    let name = name.trim();
    let mut slug = String::new();
    for c in name.chars() {
        if slug.chars().count() >= 40 {
            break;
        }
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else if (c == ' ' || c == '-' || c == '_') && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    // FNV-1a: stable across builds and platforms (unlike `DefaultHasher`).
    let hash = name.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let slug = if slug.is_empty() { "profile" } else { slug };
    format!("{slug}-{hash:08x}.toml")
}

/// A bundle of profiles for Import / Export.
#[derive(Debug, Serialize, Deserialize)]
struct Bundle {
    schema_version: u32,
    profiles: Vec<Profile>,
}

/// Several profiles in one file, for Export.
pub fn export_bundle(profiles: &[Profile]) -> String {
    crate::tomlfile::to_string(&Bundle {
        schema_version: PROFILE_SCHEMA,
        profiles: profiles.to_vec(),
    })
    .expect("profiles always serialise")
}

/// Reads a bundle, or a single profile file.
pub fn import(text: &str) -> Result<Vec<Profile>, ProfileError> {
    if let Ok(b) = crate::tomlfile::from_str::<Bundle>(text) {
        if b.schema_version > PROFILE_SCHEMA {
            return Err(ProfileError::Newer(b.schema_version));
        }
        // Each profile carries its own version too.
        if let Some(v) = b
            .profiles
            .iter()
            .map(|p| p.schema_version)
            .find(|&v| v > PROFILE_SCHEMA)
        {
            return Err(ProfileError::Newer(v));
        }
        return Ok(b.profiles);
    }
    Profile::from_toml(text).map(|p| vec![p])
}

/// The `profiles\` folder.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    pub dir: PathBuf,
}

impl ProfileStore {
    /// The store in folder `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Every readable profile, sorted by name, and a message per file that wasn't.
    pub fn load_all(&self) -> (Vec<Profile>, Vec<String>) {
        let mut profiles = Vec::new();
        let mut errors = Vec::new();
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return (profiles, errors);
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            match fs::read_to_string(&path)
                .map_err(ProfileError::from)
                .and_then(|t| Profile::from_toml(&t))
            {
                Ok(p) => {
                    // A file under another name (copied in by hand, older build) moves to
                    // the one Save and Delete use, unless that's taken.
                    let canonical = self.path_for(&p.name);
                    if path != canonical {
                        // Another file already holds this name: one profile per name, so
                        // this copy is left alone and reported (Delete would only remove
                        // the other, and this one would come back).
                        if canonical.exists() {
                            errors.push(format!(
                                "{}: a profile named \"{}\" is already in {}; not loaded",
                                path.display(),
                                p.name,
                                canonical.display()
                            ));
                            continue;
                        }
                        if let Err(e) = fs::rename(&path, &canonical) {
                            errors.push(format!("{}: not renamed: {e}", path.display()));
                        }
                    }
                    profiles.push(p);
                }
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        profiles.sort_by_key(|p| p.name.to_lowercase());
        (profiles, errors)
    }

    /// The file a profile named `name` is saved in.
    pub fn path_for(&self, name: &str) -> PathBuf {
        self.dir.join(file_name(name))
    }

    /// Writes the profile atomically. Refuses to replace a file under that name that
    /// isn't a profile this version reads (a newer Seraphim's, or a broken one): it wasn't
    /// loaded, so the user couldn't have meant to overwrite it.
    pub fn save(&self, p: &Profile) -> io::Result<()> {
        let path = self.path_for(&p.name);
        match fs::read_to_string(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(text) => {
                if let Err(e) = Profile::from_toml(&text) {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!(
                            "{} is in the way and can't be read ({e}); move it or pick another name",
                            path.display()
                        ),
                    ));
                }
            }
        }
        write_atomic(&path, p.to_toml().as_bytes())
    }

    /// Deletes the profile's file; a missing one is fine.
    ///
    /// # Errors
    /// When the file exists but can't be removed.
    pub fn delete(&self, name: &str) -> io::Result<()> {
        match fs::remove_file(self.path_for(name)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }

    /// Saves `p` under its (new) name and removes the file of `old_name`.
    pub fn rename(&self, old_name: &str, p: &Profile) -> io::Result<()> {
        self.save(p)?;
        if file_name(old_name) != file_name(&p.name) {
            self.delete(old_name)?;
        }
        Ok(())
    }

    /// Whether `dir` is a folder.
    pub fn exists(dir: &Path) -> bool {
        dir.is_dir()
    }
}

/// Gives the anticipated monitors of an imported file's `profiles` free numbers.
///
/// Only where one of the `others` has the number for another monitor, or it's in `taken` with
/// no profile: what's set for a number is that one's. One that several of the file's profiles have stays one.
pub fn renumber_planned(profiles: &mut [Profile], others: &[Profile], taken: &[MonitorKey]) {
    let displays = |all: &[Profile], key: &MonitorKey| -> Vec<_> {
        (all.iter().flat_map(|p| &p.displays))
            .filter(|d| d.key == *key)
            .map(|d| (d.name.clone(), d.mode, d.size_mm))
            .collect()
    };
    let mut keys: Vec<MonitorKey> = Vec::new();
    for d in profiles.iter().flat_map(|p| &p.displays) {
        if d.planned && !keys.contains(&d.key) {
            keys.push(d.key.clone());
        }
    }
    let highest = (profiles.iter().chain(others))
        .flat_map(|p| &p.displays)
        .map(|d| &d.key)
        .chain(taken)
        .filter_map(planned_number)
        .max();
    let mut free = highest.map_or(1, |n| n + 1);
    for key in keys {
        let here = displays(others, &key);
        let is_other = if here.is_empty() {
            taken.contains(&key)
        } else {
            // The same one, if the file is from this PC.
            !displays(profiles, &key).iter().any(|d| here.contains(d))
        };
        if is_other {
            for p in &mut *profiles {
                p.rekey(&key, &planned_key(free));
            }
            free += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ColorState, OutputTech, TargetRef};

    fn mon(number: u32, serial: u32, x: i32, primary: bool) -> Monitor {
        Monitor {
            key: MonitorKey::new("DEL", 0xA1D2, Some(serial), None, ""),
            number,
            gdi_name: format!(r"\\.\DISPLAY{number}"),
            target: TargetRef::default(),
            friendly_name: "DELL U2723QE".into(),
            device_path: String::new(),
            container_id: None,
            adapter_name: None,
            output: OutputTech::DisplayPort,
            via_usb: None,
            rect: IRect::new(x, 0, 3840, 2160),
            primary,
            rotation: Rotation::Landscape,
            mode: Mode {
                width: 3840,
                height: 2160,
                refresh_mhz: 60_000,
            },
            scale_pct: Some(150),
            scale_options: vec![100, 125, 150, 175],
            mirror_of: None,
            nickname: None,
            size_override_mm: None,
            modes: Vec::new(),
            color: ColorState::default(),
            edid_raw: None,
            edid: None,
        }
    }

    #[test]
    fn a_rekeyed_display_is_renamed_everywhere_and_duplicates_are_found() {
        let (old, new) = (planned_key(1), planned_key(2));
        let r = IRect::new(0, 0, 1920, 1080);
        let mut p = Profile::from_current("Hall", &[]);
        p.displays
            .push(ProfileDisplay::planned(old.clone(), "A", r, None));
        let mut b = ProfileDisplay::planned(planned_key(3), "B", r, None);
        b.planned = false;
        b.mirror_of = Some(old.clone());
        p.displays.push(b);
        p.rekey(&old, &new);
        assert_eq!(p.displays[0].key, new);
        assert_eq!(p.displays[1].mirror_of, Some(new));
        let duplicates = p.disconnected_duplicates(&[], MatchBy::default());
        assert_eq!(duplicates.len(), 1);
        assert_eq!(duplicates[0].name, "B");
    }

    #[test]
    fn a_duplicate_finds_its_source_by_model() {
        let ms = crate::demo::monitors();
        let mut p = Profile::from_current("Hall", &ms);
        let d = crate::demo::backstage(&ms).expect("a speaker's display");
        // The setup was saved with another of the same model.
        let mut old = ms[3].key.clone();
        old.serial = Some(1);
        p.rekey(&ms[3].key, &old);
        let d = ProfileDisplay {
            mirror_of: Some(old),
            ..d
        };
        p.displays.push(d.clone());
        assert_eq!(p.source_of(&d, &ms, MatchBy::ModelOnly), Some(4));
    }

    #[test]
    fn two_displays_matched_crosswise_swap_their_keys() {
        let (a, b) = (planned_key(1), planned_key(2));
        let r = IRect::new(0, 0, 1920, 1080);
        let mut p = Profile::from_current("Hall", &[]);
        for (k, name) in [(&a, "A"), (&b, "B")] {
            p.displays
                .push(ProfileDisplay::planned(k.clone(), name, r, None));
        }
        p.joins.push(crate::join::Join::new(a.clone(), b.clone()));
        p.rekey(&a, &b);
        assert_eq!((&p.displays[0].key, &p.displays[1].key), (&b, &a));
        assert_eq!((&p.joins[0].a, &p.joins[0].b), (&b, &a));
    }

    #[test]
    fn a_24_inch_full_hd_screen_is_about_531_by_299_mm() {
        let (w, h) = size_from_diagonal(24.0, 16.0 / 9.0);
        assert!((w - 531.3).abs() < 0.1 && (h - 298.9).abs() < 0.1);
    }

    #[test]
    fn a_planned_display_goes_beside_the_rightmost_one() {
        // The rightmost isn't the last, nor level with the others.
        let others = [
            IRect::new(3840, 360, 3440, 1440),
            IRect::new(0, 0, 3840, 2160),
        ];
        let at = planned_beside(&others);
        assert!(others.iter().any(|o| crate::layout::touches(o, &at)));
        assert_eq!((at.x, at.y), (others[0].right(), others[0].y));
        assert_eq!(planned_beside(&[]).x, 0, "alone, at the origin");
    }

    #[test]
    fn removing_not_connected_keeps_what_is_connected() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let mut p = Profile::from_current("Desk", &ms);
        let at = planned_beside(&[ms[0].rect, ms[1].rect]);
        let key = planned_key(p.next_planned(&[]));
        p.displays.push(ProfileDisplay::planned(
            key,
            "24″ Display",
            at,
            Some((531.0, 299.0)),
        ));
        assert_eq!(p.remove_not_connected(&ms[..1], MatchBy::ModelAndSerial), 2);
        assert_eq!(p.displays.len(), 1);
        assert_eq!(p.displays[0].key, ms[0].key);
    }

    #[test]
    fn a_connected_duplicate_stays_when_its_source_is_removed() {
        let mut ms = vec![mon(1, 10, 0, true), mon(2, 20, 0, false)];
        ms[1].mirror_of = Some(1);
        let mut p = Profile::from_current("Desk", &ms);
        assert!(p.displays[1].mirror_of.is_some());
        // The source is away: its duplicate extends.
        ms[1].mirror_of = None;
        assert_eq!(p.remove_not_connected(&ms[1..], MatchBy::ModelAndSerial), 1);
        assert_eq!(p.displays.len(), 1);
        assert_eq!(p.displays[0].key, ms[1].key);
        assert_eq!(p.displays[0].mirror_of, None);
    }

    #[test]
    fn hdr_the_display_no_longer_offers_is_no_difference() {
        let mut ms = vec![mon(1, 10, 0, true)];
        ms[0].color.hdr_supported = true;
        ms[0].color.hdr_enabled = true;
        let p = Profile::from_current("Desk", &ms);
        ms[0].color.hdr_supported = false;
        ms[0].color.hdr_enabled = false;
        assert_eq!(differences(&p, &ms, &[], MatchBy::ModelAndSerial), 0);
    }

    #[test]
    fn a_disconnected_display_keeps_its_saved_place() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let p = Profile::from_current("Desk", &ms);
        let by = MatchBy::ModelAndSerial;
        assert!(p.disconnected(&ms, by).is_empty(), "all connected");
        let gone = p.disconnected(&ms[..1], by);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].0.key, ms[1].key);
        assert_eq!(gone[0].1, ms[1].rect, "where it was when saved");
    }

    #[test]
    fn a_disconnected_display_keeps_its_place_beside_one_that_moved() {
        // Docked: the external monitor primary at 0, 0, the laptop panel to its right.
        let docked = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let p = Profile::from_current("Desk", &docked);
        // Undocked: the panel alone, now the primary at 0, 0.
        let mut laptop = docked[1].clone();
        laptop.rect.x = 0;
        laptop.primary = true;
        let gone = p.disconnected(&[laptop], MatchBy::ModelAndSerial);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].1.x, -3840, "still left of the panel, not over it");
    }

    #[test]
    fn a_disconnected_mirror_has_no_place_of_its_own() {
        let mut ms = vec![mon(1, 10, 0, true), mon(2, 20, 0, false)];
        ms[1].mirror_of = Some(1);
        let p = Profile::from_current("Desk", &ms);
        assert!(p.displays[1].mirror_of.is_some(), "saved as a mirror");
        assert!(p.disconnected(&ms[..1], MatchBy::ModelAndSerial).is_empty());
    }

    #[test]
    fn each_difference_is_named_by_its_display() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let p = Profile::from_current("Desk", &ms);
        let by = MatchBy::ModelAndSerial;
        assert!(difference_list(&p, &ms, &[], by).is_empty());
        let mut now = ms.clone();
        now[1].rect.x = 4000;
        now[1].mode.width = 2560;
        now[1].rotation = Rotation::Portrait;
        now[0].scale_pct = Some(125);
        now[0].color.hdr_supported = true;
        now[0].color.hdr_enabled = true;
        let mut p_hdr = p.clone();
        p_hdr.displays[0].hdr = Some(false);
        let mut extra = mon(3, 30, 8000, false);
        extra.key = MonitorKey::new("SAM", 0x0101, Some(30), None, "");
        now.push(extra);
        assert_eq!(
            difference_list(&p_hdr, &now, &[], by),
            vec![
                Difference::Scale(1),
                Difference::Hdr(1),
                Difference::Position(2),
                Difference::Mode(2),
                Difference::Orientation(2),
                Difference::NotInProfile(3),
            ]
        );
        assert_eq!(
            differences(&p_hdr, &now, &[], by),
            6,
            "the count is the list's length"
        );
    }

    #[test]
    fn ddc_values_go_to_the_monitors_they_match() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let mut p = Profile::from_current("Desk", &ms);
        p.displays[0].brightness = Some(65);
        p.displays[0].contrast = Some(75);
        p.displays[1].contrast = Some(120);
        p.displays[1].input = Some(0x0F);
        let by = MatchBy::ModelAndSerial;
        assert_eq!(
            p.ddc_for(&ms, by),
            vec![
                (ms[0].key.clone(), 0x10, 65),
                (ms[0].key.clone(), 0x12, 75),
                (ms[1].key.clone(), 0x12, 100),
            ],
            "brightness and contrast only, capped at 100; the input isn't switched"
        );
        // A monitor that isn't connected gets nothing.
        assert_eq!(
            p.ddc_for(&ms[1..], by),
            vec![(ms[1].key.clone(), 0x12, 100)]
        );
    }

    #[test]
    fn joins_round_trip_and_count_as_differences() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let mut join = Join::new(ms[0].key.clone(), ms[1].key.clone());
        join.overlap_px = 384;
        join.seam = true;
        join.desktop = true;
        let p = Profile::from_current("Wall", &ms).with_joins(std::slice::from_ref(&join));
        let back = Profile::from_toml(&p.to_toml()).unwrap();
        assert_eq!(back, p, "joins written and read back");
        // A profile without joins writes no `joins` and reads back empty.
        let plain = Profile::from_current("Desk", &ms);
        assert!(!plain.to_toml().contains("joins"));
        assert!(
            Profile::from_toml(&plain.to_toml())
                .unwrap()
                .joins
                .is_empty()
        );

        let by = MatchBy::ModelAndSerial;
        assert_eq!(p.joins_for(&ms, by), vec![join.clone()]);
        assert!(join_differences(&p, std::slice::from_ref(&join), &ms, by).is_empty());
        // The same pair made from the other side is the same join.
        let flipped = Join {
            a: join.b.clone(),
            b: join.a.clone(),
            ..join.clone()
        };
        assert_eq!(join_differences(&p, &[flipped], &ms, by).len(), 0);
        // Split, another overlap, or a join the profile doesn't have: one each.
        assert_eq!(
            join_differences(&p, &[], &ms, by),
            vec![Difference::Join(1, 2)],
            "named by the pair's display numbers"
        );
        let wider = Join {
            overlap_px: 400,
            ..join.clone()
        };
        assert_eq!(join_differences(&p, &[wider], &ms, by).len(), 1);
        let flat = Join {
            desktop: false,
            ..join.clone()
        };
        assert_eq!(join_differences(&p, &[flat], &ms, by).len(), 1);
        let hard = Join {
            fade: false,
            ..join.clone()
        };
        assert_eq!(join_differences(&p, &[hard], &ms, by).len(), 1);
        // One saved before Fade was there has it on.
        let mut old: toml::Table = p.to_toml().parse().unwrap();
        old["joins"][0].as_table_mut().unwrap().remove("fade");
        assert_eq!(Profile::from_toml(&old.to_string()).unwrap(), p);
        assert_eq!(join_differences(&plain, &[join], &ms, by).len(), 1);
        // A monitor of the pair missing: the profile's join isn't counted.
        assert!(p.joins_for(&ms[..1], by).is_empty());
        assert_eq!(join_differences(&p, &[], &ms[..1], by).len(), 0);
    }

    #[test]
    fn round_trip_and_match_current() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let p = Profile::from_current("Desk — Docked", &ms);
        let back = Profile::from_toml(&p.to_toml()).unwrap();
        assert_eq!(back, p);
        assert!(matches_current(&p, &ms, &[], MatchBy::ModelAndSerial));

        let mut moved = ms.clone();
        moved[1].rect.x = -3840;
        assert!(!matches_current(&p, &moved, &[], MatchBy::ModelAndSerial));
    }

    #[test]
    fn reads_a_version_1_file_with_its_stored_choice_and_audience() {
        let ms = vec![mon(1, 10, 0, true)];
        let p = Profile::from_current("Old", &ms);
        let old = p
            .to_toml()
            .replace("\"schema_version\": 2", "\"schema_version\": 1")
            .replacen(
                "\"displays\"",
                "\"stored\": { \"layout\": false }, \"audience\": [], \"displays\"",
                1,
            );
        let back = Profile::from_toml(&old).unwrap();
        assert_eq!(back.displays, p.displays);
        assert!(!back.to_toml().contains("stored") && !back.to_toml().contains("audience"));
    }

    #[test]
    fn matching_modes_and_missing() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let p = Profile::from_current("A", &ms);
        // Different serials: same model.
        let other = vec![mon(1, 11, 0, true)];
        let strict = match_monitors(&p, &other, MatchBy::ModelAndSerial);
        assert_eq!(
            (strict.pairs.len(), strict.missing.len(), strict.extra.len()),
            (0, 2, 1)
        );
        let loose = match_monitors(&p, &other, MatchBy::ModelOnly);
        assert_eq!(loose.pairs, vec![(0, 0)]);
        assert_eq!(loose.missing, vec![1]);
        assert!(loose.extra.is_empty());
    }

    fn with_key(mut m: Monitor, key: MonitorKey) -> Monitor {
        m.key = key;
        m
    }

    #[test]
    fn serial_matches_on_any_port() {
        // Identical monitors sharing a placeholder serial were told apart by port when
        // the profile was saved; one of them now sits on another port.
        let saved = vec![
            with_key(
                mon(1, 0, 0, true),
                MonitorKey {
                    device_path: Some("a#1".into()),
                    ..mon(1, 7, 0, true).key
                },
            ),
            with_key(
                mon(2, 0, 3840, false),
                MonitorKey::new("GSM", 5, None, Some("X9".into()), ""),
            ),
        ];
        let p = Profile::from_current("A", &saved);
        let now = vec![
            with_key(
                mon(1, 0, 0, true),
                MonitorKey::new("GSM", 5, None, Some("X9".into()), ""),
            ),
            with_key(
                mon(2, 0, 3840, false),
                MonitorKey::new("DEL", 0xA1D2, Some(7), None, ""),
            ),
        ];
        let m = match_monitors(&p, &now, MatchBy::ModelAndSerial);
        assert_eq!(
            m.pairs,
            vec![(0, 1), (1, 0)],
            "by serial, whatever the port or order"
        );
        assert!(m.missing.is_empty() && m.extra.is_empty());
    }

    #[test]
    fn exact_port_wins_between_identical_serials() {
        let key = |path: &str| MonitorKey {
            device_path: Some(path.into()),
            ..MonitorKey::new("DEL", 1, Some(0x0101_0101), None, "")
        };
        let saved = vec![
            with_key(mon(1, 0, 0, true), key("a#1")),
            with_key(mon(2, 0, 3840, false), key("a#2")),
        ];
        let p = Profile::from_current("A", &saved);
        let now = vec![
            with_key(mon(1, 0, 0, true), key("a#2")),
            with_key(mon(2, 0, 3840, false), key("a#1")),
        ];
        let m = match_monitors(&p, &now, MatchBy::ModelAndSerial);
        assert_eq!(m.pairs, vec![(0, 1), (1, 0)]);
    }

    #[test]
    fn serial_less_monitor_found_after_moving_port_only_if_unambiguous() {
        let k = |path: &str| MonitorKey::new("AUS", 3, None, None, path);
        let saved = vec![with_key(mon(1, 0, 0, true), k("port#1"))];
        let p = Profile::from_current("A", &saved);
        let moved = vec![with_key(mon(1, 0, 0, true), k("port#2"))];
        assert_eq!(
            match_monitors(&p, &moved, MatchBy::ModelAndSerial).pairs,
            vec![(0, 0)]
        );
        // Two of that model connected: which one is it? Neither.
        let two = vec![
            with_key(mon(1, 0, 0, true), k("port#2")),
            with_key(mon(2, 0, 3840, false), k("port#3")),
        ];
        let m = match_monitors(&p, &two, MatchBy::ModelAndSerial);
        assert!(m.pairs.is_empty());
        assert_eq!(m.missing, vec![0]);
    }

    #[test]
    fn differences_count_each_changed_setting() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let p = Profile::from_current("A", &ms);
        assert_eq!(differences(&p, &ms, &[], MatchBy::ModelAndSerial), 0);
        let mut now = ms.clone();
        now[1].rect.x = 4000; // moved
        now[1].rotation = Rotation::Portrait; // turned
        now.push(mon(3, 30, -3840, false)); // a monitor the profile doesn't know
        assert_eq!(differences(&p, &now, &[], MatchBy::ModelAndSerial), 3);
        assert!(!matches_current(&p, &now, &[], MatchBy::ModelAndSerial));
    }

    #[test]
    fn duplicate_counts_as_a_difference() {
        let ms = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let extended = Profile::from_current("Extended", &ms);
        let mut mirrored = ms.clone();
        mirrored[1].mirror_of = Some(1);
        mirrored[1].rect.x = 0;
        let duplicate = Profile::from_current("Duplicate", &mirrored);
        let by = MatchBy::ModelAndSerial;
        assert_eq!(differences(&duplicate, &mirrored, &[], by), 0);
        // Only Duplicate differs: 2 mirrors 1 in the profile, extends now (same place).
        let mut beside = mirrored.clone();
        beside[1].mirror_of = None;
        assert_eq!(differences(&duplicate, &beside, &[], by), 1);
        assert!(!matches_current(&duplicate, &beside, &[], by));
        assert_eq!(differences(&extended, &mirrored, &[], by), 2); // and it moved
        // A source that isn't connected: loading extends, so extending matches.
        let alone = vec![beside[1].clone()];
        assert_eq!(differences(&duplicate, &alone, &[], by), 0);
    }

    #[test]
    fn names_and_files() {
        assert_eq!(unique_name("Desk", &["desk", "Desk 2"]), "Desk 3");
        assert_eq!(unique_name("  ", &[]), "Setup");
        assert!(file_name("Desk — Docked").starts_with("desk-docked-"));
        assert!(file_name("***").starts_with("profile-"));
        assert!(file_name("CON").starts_with("con-"));
        // Names that slug alike still get their own files.
        assert_ne!(file_name("Work"), file_name("Work!"));
        assert_eq!(file_name("Work"), file_name(" Work "));
    }

    #[test]
    fn bundles_and_newer_schema() {
        let ms = vec![mon(1, 10, 0, true)];
        let a = Profile::from_current("A", &ms);
        let mut moved = ms.clone();
        moved[0].rect.x = 10;
        let b = Profile::from_current("B", &moved);
        let bundle = export_bundle(&[a.clone(), b.clone()]);
        assert_eq!(import(&bundle).unwrap(), vec![a.clone(), b]);
        assert_eq!(import(&a.to_toml()).unwrap(), vec![a.clone()]);
        let newer = a
            .to_toml()
            .replace("schema_version = 2", "schema_version = 9");
        assert!(matches!(import(&newer), Err(ProfileError::Newer(9))));
        import("not toml =").unwrap_err();
    }

    #[test]
    fn store_save_rename_delete() {
        let dir = std::env::temp_dir().join(format!("seraphim-profiles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = ProfileStore::new(&dir);
        let ms = vec![mon(1, 10, 0, true)];
        let mut p = Profile::from_current("Desk", &ms);
        store.save(&p).unwrap();
        fs::write(dir.join("broken.toml"), "{").unwrap();
        let (all, errors) = store.load_all();
        assert_eq!(all.len(), 1);
        assert_eq!(errors.len(), 1);
        p.name = "Office".into();
        store.rename("Desk", &p).unwrap();
        assert!(!store.path_for("Desk").exists());
        assert!(store.path_for("Office").exists());
        // A hand-copied file moves to its canonical name on load.
        fs::rename(store.path_for("Office"), dir.join("copied.toml")).unwrap();
        let (all, _) = store.load_all();
        assert_eq!(all.len(), 1);
        assert!(store.path_for("Office").exists() && !dir.join("copied.toml").exists());
        store.delete("Office").unwrap();
        store.delete("Office").unwrap();
        assert!(!store.path_for("Office").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_never_replaces_a_file_it_cant_read() {
        let dir = std::env::temp_dir().join(format!("seraphim-newer-p-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = ProfileStore::new(&dir);
        let ms = vec![mon(1, 10, 0, true)];
        let p = Profile::from_current("Desk", &ms);
        let newer = p
            .to_toml()
            .replace("schema_version = 2", "schema_version = 9");
        fs::create_dir_all(&dir).unwrap();
        fs::write(store.path_for("Desk"), &newer).unwrap();

        let (all, errors) = store.load_all();
        assert!(
            all.is_empty() && errors.len() == 1,
            "the newer file isn't loaded"
        );
        let err = store.save(&p).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(store.path_for("Desk")).unwrap(), newer);

        // A readable profile under the name is replaced as usual.
        fs::remove_file(store.path_for("Desk")).unwrap();
        store.save(&p).unwrap();
        store.save(&p).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fractional_refresh_rate_still_matches() {
        // Saved at the listed 144 Hz; Windows reports the exact 143.981 Hz.
        let mut ms = vec![mon(1, 10, 0, true)];
        ms[0].mode.refresh_mhz = 144_000;
        let p = Profile::from_current("P", &ms);
        let mut now = ms.clone();
        now[0].mode.refresh_mhz = 143_981;
        assert!(matches_current(&p, &now, &[], MatchBy::ModelAndSerial));
        now[0].mode.refresh_mhz = 75_000;
        assert!(!matches_current(&p, &now, &[], MatchBy::ModelAndSerial));
    }

    #[test]
    fn two_files_with_one_name_load_once() {
        let dir = std::env::temp_dir().join(format!("seraphim-dupe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = ProfileStore::new(&dir);
        let p = Profile::from_current("Work", &[mon(1, 10, 0, true)]);
        store.save(&p).unwrap();
        fs::write(dir.join("work-copy.toml"), p.to_toml()).unwrap();
        let (all, errors) = store.load_all();
        assert_eq!(all.len(), 1, "one profile per name");
        assert_eq!(errors.len(), 1);
        assert!(
            dir.join("work-copy.toml").exists(),
            "the copy is left alone"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scale_counts() {
        let ms = vec![mon(1, 10, 0, true)];
        let p = Profile::from_current("P", &ms);
        let mut now = ms.clone();
        now[0].scale_pct = Some(125);
        assert!(!matches_current(&p, &now, &[], MatchBy::ModelAndSerial));
        assert_eq!(differences(&p, &now, &[], MatchBy::ModelAndSerial), 1);
        // A stored scale the display doesn't offer can't be staged: it doesn't count.
        let mut saved = ms.clone();
        saved[0].scale_pct = Some(300);
        let p = Profile::from_current("R", &saved);
        assert!(matches_current(&p, &ms, &[], MatchBy::ModelAndSerial));
    }

    #[test]
    fn an_anticipated_monitor_pairs_with_nothing_and_is_drawn_disconnected() {
        let ms = vec![mon(1, 10, 0, true)];
        let mut p = Profile::from_current("Desk", &ms);
        let n = p.next_planned(&[]);
        assert_eq!(n, 1);
        p.displays.push(ProfileDisplay::planned(
            planned_key(n),
            "27″ Monitor",
            IRect::new(3840, 0, 3840, 2160),
            None,
        ));
        // Same make and model as a connected one would be, by its empty key: never paired.
        let m = match_monitors(&p, &ms, MatchBy::ModelOnly);
        assert_eq!(m.pairs, vec![(0, 0)]);
        assert!(m.missing.is_empty(), "never connected: not missing");
        let gone = p.disconnected(&ms, MatchBy::ModelAndSerial);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].1, IRect::new(3840, 0, 3840, 2160));
        assert_eq!(p.next_planned(&[planned_key(4)]), 5);
        assert_eq!(planned_number(&planned_key(7)), Some(7));
        assert_eq!(planned_number(&ms[0].key), None);
    }

    #[test]
    fn a_new_monitor_fits_by_resolution_or_size() {
        let mut d =
            ProfileDisplay::planned(planned_key(1), "x", IRect::new(0, 0, 2160, 3840), None);
        let m = mon(2, 20, 0, false);
        assert!(planned_fits(&d, &m), "the same resolution turned");
        d.mode.width = 1920;
        d.mode.height = 1080;
        assert!(!planned_fits(&d, &m));
        // The monitor reports no size in this test: by size only when both are known.
        d.size_mm = Some((597.0, 336.0));
        assert!(!planned_fits(&d, &m));
        let mut sized = m.clone();
        sized.size_override_mm = Some((600.0, 335.0));
        assert!(planned_fits(&d, &sized), "within 5 % in diagonal and shape");
        sized.size_override_mm = Some((700.0, 335.0));
        assert!(!planned_fits(&d, &sized));
        d.planned = false;
        assert!(!planned_fits(&d, &m), "only anticipated ones");
    }

    #[test]
    fn a_name_or_nickname_picks_the_anticipated_monitor_before_its_size() {
        let m = mon(2, 20, 0, false); // DELL U2723QE, 3840 × 2160
        assert!(name_cue("Dell", &m));
        assert!(
            name_cue("the u2723 on the arm", &m),
            "the start of the model"
        );
        assert!(!name_cue("27″ Monitor", &m), "a size isn't a name");
        assert!(!name_cue("LG UltraFine", &m));
        let fhd = |n, name: &str| {
            ProfileDisplay::planned(planned_key(n), name, IRect::new(0, 0, 1920, 1080), None)
        };
        let uhd = |n, name: &str| {
            ProfileDisplay::planned(planned_key(n), name, IRect::new(0, 0, 3840, 2160), None)
        };
        // By size alone: the 4K one.
        let (a, b) = (fhd(1, "24″ Monitor"), uhd(2, "27″ Monitor"));
        assert_eq!(
            planned_for(&m, &[(&a, None), (&b, None)]),
            vec![planned_key(2)]
        );
        // A nickname that names it wins over a better size.
        assert_eq!(
            planned_for(&m, &[(&a, Some("Dell")), (&b, None)]),
            vec![planned_key(1)]
        );
        // Two that name it: asked.
        let c = fhd(3, "Dell left");
        assert_eq!(planned_for(&m, &[(&a, Some("Dell")), (&c, None)]).len(), 2);
    }

    #[test]
    fn saving_over_a_setup_keeps_its_disconnected_and_anticipated_monitors() {
        let both = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let mut p = Profile::from_current("Desk", &both);
        p.displays.push(ProfileDisplay::planned(
            planned_key(1),
            "x",
            IRect::new(7680, 0, 1920, 1080),
            Some((597.0, 336.0)),
        ));
        p.displays[1].apply_on_connect = true;
        let one = vec![mon(1, 10, 0, true)];
        let saved = Profile::from_current("Desk", &one).keeping_disconnected(
            &p,
            &one,
            MatchBy::ModelAndSerial,
        );
        assert_eq!(saved.displays.len(), 3);
        assert!(saved.displays[2].planned);
        // Round trip: the anticipated fields are kept, absent ones read as false / none.
        let back = Profile::from_toml(&saved.to_toml()).expect("reads back");
        assert_eq!(back, saved);
        assert!(!back.displays[0].planned);
        assert_eq!(back.displays[2].size_mm, Some((597.0, 336.0)));
        assert!(
            back.displays[1].apply_on_connect,
            "settings waiting for it are kept"
        );
        assert!(!back.displays[0].apply_on_connect);
    }

    #[test]
    fn what_a_display_doesnt_tell_stays_when_its_saved_again() {
        let by = MatchBy::ModelAndSerial;
        let both = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let mut was = Profile::from_current("Hall", &both);
        was.displays[0].contrast = Some(70);
        was.displays[1].brightness = Some(40);
        let mut now = Profile::from_current("Hall", &both);
        now.displays[0].contrast = Some(50);
        let now = now.keeping_ddc(&was, &both, by);
        assert_eq!(now.displays[0].contrast, Some(50));
        assert_eq!(now.displays[1].brightness, Some(40));
    }

    #[test]
    fn an_imported_planned_display_takes_no_other_ones_number() {
        let planned = |n, name: &str| {
            let at = IRect::new(0, 0, 1920, 1080);
            ProfileDisplay::planned(planned_key(n), name, at, None)
        };
        let hall = |displays| Profile {
            displays,
            ..Profile::from_current("Hall", &[])
        };
        let here = [hall(vec![planned(1, "Balcony")])];
        let taken = [planned_key(1), planned_key(4)];
        let mut p = hall(vec![
            planned(1, "Stage"),
            planned(4, "Side"),
            planned(3, "Bar"),
        ]);
        p.displays[2].mirror_of = Some(planned_key(1));
        // One that another of the file's profiles has stays one.
        let mut file = [p, hall(vec![planned(1, "Stage")])];
        renumber_planned(&mut file, &here, &taken);
        let [p, other] = file;
        assert_eq!(planned_number(&other.displays[0].key), Some(5));
        let keys: Vec<_> = p.displays.iter().map(|d| planned_number(&d.key)).collect();
        assert_eq!(keys, [Some(5), Some(6), Some(3)]);
        assert_eq!(p.displays[2].mirror_of, Some(planned_key(5)));
        // One from this PC is the same display still.
        let mut same = here.clone();
        renumber_planned(&mut same, &here, &taken);
        assert_eq!(same, here);
    }

    #[test]
    fn a_projector_switched_on_with_a_setup_stays_so_when_its_saved_again() {
        let by = MatchBy::ModelAndSerial;
        let both = vec![mon(1, 10, 0, true), mon(2, 20, 3840, false)];
        let mut p = Profile::from_current("Hall", &both);
        assert_eq!(p.to_switch_on(&both, by), vec![]);
        p.displays[1].power_on = true;
        assert_eq!(Profile::from_toml(&p.to_toml()).expect("reads back"), p);
        // Off (not connected) and on.
        let one = vec![mon(1, 10, 0, true)];
        assert_eq!(p.to_switch_on(&one, by), vec![both[1].key.clone()]);
        assert_eq!(p.to_switch_on(&both, by), vec![both[1].key.clone()]);
        // Saved while it's on.
        let saved = Profile::from_current("Hall", &both).keeping_power_on(&p, &both, by);
        assert!(saved.displays[1].power_on);
        assert!(!saved.displays[0].power_on);
    }
}
