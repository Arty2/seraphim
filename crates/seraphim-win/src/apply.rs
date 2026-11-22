//! Applying a staged setup (PLAN.md §6 "Apply with keep-or-revert"): snapshot what's
//! active, build the target from it, `SDC_VALIDATE`, apply, and restore the snapshot on
//! Revert or when the countdown runs out.
//!
//! The app only calls this when built with its `apply` feature, which is off until this
//! has been tested on real hardware. Changing mirroring (topology) isn't supported yet.

use seraphim_core::model::{Rotation, TargetRef};
use seraphim_core::staging::MonitorSetup;
use windows::Win32::Devices::Display::*;
use windows::Win32::Graphics::Gdi::DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

use crate::display::{DisplayError, luid_i64, query_config};

/// What was active before applying, to put back on Revert.
pub struct Snapshot {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Query(#[from] DisplayError),
    #[error("Windows can't use this setup (error {0})")]
    Invalid(i32),
    #[error("Windows couldn't apply the setup (error {0})")]
    Failed(i32),
    #[error("a display is no longer connected")]
    Missing,
    #[error("changing mirroring isn't supported yet")]
    Topology,
}

pub fn snapshot() -> Result<Snapshot, ApplyError> {
    let (paths, modes) = query_config()?;
    Ok(Snapshot { paths, modes })
}

/// Puts a snapshot back.
pub fn restore(s: &Snapshot) -> Result<(), ApplyError> {
    set(
        &s.paths,
        &s.modes,
        SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE,
    )
    .map_err(ApplyError::Failed)
}

/// Asks Windows whether it would accept the setup, without changing anything.
/// `targets` pairs each monitor's CCD target with its staged setup, normalised so the
/// primary is at (0, 0).
pub fn validate(targets: &[(TargetRef, MonitorSetup)]) -> Result<(), ApplyError> {
    let (paths, modes) = build(targets)?;
    set(
        &paths,
        &modes,
        SDC_VALIDATE | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES,
    )
    .map_err(ApplyError::Invalid)
}

/// Applies the setup (topology and modes, then HDR).
pub fn apply(targets: &[(TargetRef, MonitorSetup)]) -> Result<(), ApplyError> {
    let (paths, modes) = build(targets)?;
    set(
        &paths,
        &modes,
        SDC_VALIDATE | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES,
    )
    .map_err(ApplyError::Invalid)?;
    set(
        &paths,
        &modes,
        SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE,
    )
    .map_err(ApplyError::Failed)?;
    for path in &paths {
        let t = &path.targetInfo;
        let Some((_, setup)) = find(targets, t) else {
            continue;
        };
        if let Some(on) = setup.hdr {
            set_hdr(t.adapterId, t.id, on);
        }
    }
    Ok(())
}

fn find<'a>(
    targets: &'a [(TargetRef, MonitorSetup)],
    t: &DISPLAYCONFIG_PATH_TARGET_INFO,
) -> Option<&'a (TargetRef, MonitorSetup)> {
    targets
        .iter()
        .find(|(r, _)| r.adapter_luid == luid_i64(t.adapterId) && r.target_id == t.id)
}

/// The active configuration with positions, modes and rotations replaced.
fn build(
    targets: &[(TargetRef, MonitorSetup)],
) -> Result<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>), ApplyError> {
    let (mut paths, mut modes) = query_config()?;
    let source_of =
        |p: &DISPLAYCONFIG_PATH_INFO| (luid_i64(p.sourceInfo.adapterId), p.sourceInfo.id);
    // Clone groups as they are now must stay as staged: same members, one source each.
    let mut setups: Vec<&MonitorSetup> = Vec::with_capacity(paths.len());
    for path in &paths {
        let Some((_, setup)) = find(targets, &path.targetInfo) else {
            return Err(ApplyError::Missing);
        };
        setups.push(setup);
    }
    for (i, path) in paths.iter().enumerate() {
        let group: Vec<usize> = (0..paths.len())
            .filter(|&j| source_of(&paths[j]) == source_of(path))
            .collect();
        let sources = group
            .iter()
            .filter(|&&j| setups[j].mirror_of.is_none())
            .count();
        let inside = setups[i]
            .mirror_of
            .as_ref()
            .is_none_or(|k| group.iter().any(|&j| &setups[j].key == k));
        if sources != 1 || !inside {
            return Err(ApplyError::Topology);
        }
    }
    for (path, setup) in paths.iter_mut().zip(&setups) {
        path.targetInfo.rotation = rotation(setup.rotation);
        path.targetInfo.refreshRate = DISPLAYCONFIG_RATIONAL {
            Numerator: setup.mode.refresh_mhz,
            Denominator: 1000,
        };
        // Let Windows pick the signal timing for the new refresh rate and size.
        path.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
        // The group's source sets the shared desktop size and position.
        if setup.mirror_of.is_some() {
            continue;
        }
        // SAFETY: without QDC_VIRTUAL_MODE_AWARE the union holds a plain mode index.
        let idx = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
        let Some(mode) = modes
            .get_mut(idx)
            .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
        else {
            return Err(ApplyError::Missing);
        };
        // SAFETY: infoType says the union holds a source mode.
        let sm = unsafe { &mut mode.Anonymous.sourceMode };
        sm.width = setup.mode.width;
        sm.height = setup.mode.height;
        sm.position.x = setup.rect.x;
        sm.position.y = setup.rect.y;
    }
    // Target modes are no longer referenced; drop them so Windows doesn't see stale ones.
    let mut remap = vec![u32::MAX; modes.len()];
    let mut kept = Vec::new();
    for (i, m) in modes.iter().enumerate() {
        if m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            remap[i] = kept.len() as u32;
            kept.push(*m);
        }
    }
    for path in &mut paths {
        // SAFETY: as above.
        let idx = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
        path.sourceInfo.Anonymous.modeInfoIdx = remap
            .get(idx)
            .copied()
            .unwrap_or(DISPLAYCONFIG_PATH_MODE_IDX_INVALID);
    }
    Ok((paths, kept))
}

fn set(
    paths: &[DISPLAYCONFIG_PATH_INFO],
    modes: &[DISPLAYCONFIG_MODE_INFO],
    flags: SET_DISPLAY_CONFIG_FLAGS,
) -> Result<(), i32> {
    // SAFETY: both slices are valid for the call.
    let r = unsafe { SetDisplayConfig(Some(paths), Some(modes), flags) };
    if r == 0 { Ok(()) } else { Err(r) }
}

fn set_hdr(adapter: windows::Win32::Foundation::LUID, id: u32, on: bool) {
    let mut packet = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
            size: size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32,
            adapterId: adapter,
            id,
        },
        ..Default::default()
    };
    packet.Anonymous.value = u32::from(on);
    // SAFETY: the packet starts with a header whose type and size match it.
    let r = unsafe { DisplayConfigSetDeviceInfo(&packet.header) };
    if r != 0 {
        tracing::warn!("setting HDR {on} on target {id}: error {r}");
    }
}

fn rotation(r: Rotation) -> DISPLAYCONFIG_ROTATION {
    match r {
        Rotation::Landscape => DISPLAYCONFIG_ROTATION_IDENTITY,
        Rotation::Portrait => DISPLAYCONFIG_ROTATION_ROTATE90,
        Rotation::LandscapeFlipped => DISPLAYCONFIG_ROTATION_ROTATE180,
        Rotation::PortraitFlipped => DISPLAYCONFIG_ROTATION_ROTATE270,
    }
}
