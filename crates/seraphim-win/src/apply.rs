//! Applying a staged setup, with a snapshot to restore (PLAN.md §6).
//!
//! Snapshot what's active, build the target from it, `SDC_VALIDATE`, apply, and restore
//! the snapshot on Revert or when the countdown runs out. Windows only remembers the new
//! setup once it's kept ([`save`]).
//!
//! The app only calls this when built with its `apply` feature (on by default). Mirroring changes are applied by rebuilding the
//! clone groups (shared sources) from the staged setup.

use seraphim_core::model::{IRect, Rotation, TargetRef};
use seraphim_core::staging::MonitorSetup;
use windows::Win32::Devices::Display::*;
use windows::Win32::Graphics::Gdi::DISPLAYCONFIG_PATH_MODE_IDX_INVALID;

use crate::display::{
    DisplayError, advanced_color, exact_rates, luid_i64, query_config, scale_at, scale_range,
    source_name,
};

/// What was active before applying, to put back on Revert.
pub struct Snapshot {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
    /// HDR on or off per target that supports it: `SetDisplayConfig` doesn't restore it.
    hdr: Vec<(windows::Win32::Foundation::LUID, u32, bool)>,
    /// Each source's scale step (relative to recommended), to put back the same way.
    scale: Vec<(windows::Win32::Foundation::LUID, u32, i32)>,
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Query(#[from] DisplayError),
    #[error("Windows can't use this setup (error {0})")]
    Invalid(i32),
    #[error("Windows couldn't apply the setup (error {0})")]
    Failed(i32),
    #[error("Windows couldn't save the setup (error {0})")]
    NotSaved(i32),
    #[error("a display is no longer connected")]
    Missing,
    #[error("this mirroring setup isn't possible (mirror of a mirror, or no free source)")]
    Topology,
    #[error("Windows can't mirror across two graphics cards")]
    CrossAdapter,
}

pub fn snapshot() -> Result<Snapshot, ApplyError> {
    let (paths, modes) = query_config()?;
    let hdr = paths
        .iter()
        .filter_map(|p| {
            let t = &p.targetInfo;
            let c = advanced_color(t.adapterId, t.id);
            c.hdr_supported
                .then_some((t.adapterId, t.id, c.hdr_enabled))
        })
        .collect();
    let scale = paths
        .iter()
        .filter_map(|p| {
            let s = &p.sourceInfo;
            scale_range(s.adapterId, s.id).map(|r| (s.adapterId, s.id, r.cur_rel))
        })
        .collect();
    Ok(Snapshot {
        paths,
        modes,
        hdr,
        scale,
    })
}

/// Puts a snapshot back: topology and modes, then HDR and scale, which are put back even
/// when Windows refuses the first two.
pub fn restore(s: &Snapshot) -> Result<(), ApplyError> {
    let modes = set(
        &s.paths,
        &s.modes,
        SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE,
    )
    .map_err(ApplyError::Failed);
    for &(adapter, id, on) in &s.hdr {
        if advanced_color(adapter, id).hdr_enabled != on {
            set_hdr(adapter, id, on);
        }
    }
    for &(adapter, id, rel) in &s.scale {
        if scale_range(adapter, id).is_some_and(|r| r.cur_rel != rel) {
            set_scale(adapter, id, rel);
        }
    }
    modes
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

/// Has Windows remember the active topology and modes, once what [`apply`] did is kept.
///
/// # Errors
///
/// When the active setup can't be read, or Windows doesn't take it.
pub fn save() -> Result<(), ApplyError> {
    let (paths, modes) = query_config()?;
    set(
        &paths,
        &modes,
        SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE,
    )
    .map_err(ApplyError::NotSaved)
}

/// Applies the setup (topology and modes, then HDR and scale).
///
/// The topology and modes aren't in Windows' database until [`save`]: ended before that,
/// a restart brings the earlier ones back. HDR and scale Windows remembers at once.
pub fn apply(targets: &[(TargetRef, MonitorSetup)]) -> Result<(), ApplyError> {
    // Each monitor's scale before Apply: a new resolution can come with a new scale, and
    // only a scale the user staged (one that differs from this) is set afterwards.
    let before = scales_now();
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
        SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES,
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
        // Scale is per source, in steps relative to the recommended one.
        let s = &path.sourceInfo;
        let was = before
            .iter()
            .find(|(luid, id, _)| *luid == luid_i64(t.adapterId) && *id == t.id)
            .map(|&(_, _, pct)| pct);
        if let Some(target) = setup.scale_pct
            && was != Some(target)
            && let Some(r) = scale_range(s.adapterId, s.id)
            // From the range, which Windows updates with the mode, not the monitor's
            // DPI, which can still be the old mode's just after the change.
            && let Some(current) = seraphim_core::model::scale_in_range(r)
            && target != current
        {
            match seraphim_core::model::scale_relative(target, current, r) {
                Some(rel) => set_scale(s.adapterId, s.id, rel),
                None => tracing::warn!(target, "scale not offered for this display; left as is"),
            }
        }
    }
    Ok(())
}

/// Every active target's scale now, as (adapter LUID, target id, percent).
fn scales_now() -> Vec<(i64, u32, u16)> {
    let Ok((paths, modes)) = query_config() else {
        return Vec::new();
    };
    paths
        .iter()
        .filter_map(|p| {
            // SAFETY: without QDC_VIRTUAL_MODE_AWARE the union holds a plain mode index.
            let idx = unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
            let m = modes
                .get(idx)
                .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)?;
            // SAFETY: infoType says the union holds a source mode.
            let sm = unsafe { m.Anonymous.sourceMode };
            let rect = IRect::new(
                sm.position.x,
                sm.position.y,
                sm.width as i32,
                sm.height as i32,
            );
            let t = &p.targetInfo;
            Some((luid_i64(t.adapterId), t.id, scale_at(rect)?))
        })
        .collect()
}

/// `DISPLAYCONFIG_SOURCE_DPI_SCALE_SET` (undocumented; Windows' own Settings uses it).
#[repr(C)]
struct DpiScaleSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    scale_rel: i32,
}

/// Its device-info type: -4.
const SET_DPI_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-4);

fn set_scale(adapter: windows::Win32::Foundation::LUID, id: u32, rel: i32) {
    let packet = DpiScaleSet {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: SET_DPI_SCALE,
            size: size_of::<DpiScaleSet>() as u32,
            adapterId: adapter,
            id,
        },
        scale_rel: rel,
    };
    // SAFETY: a pointer to the whole packet, which starts with a header whose type and
    // size match it.
    let r = unsafe { DisplayConfigSetDeviceInfo((&raw const packet).cast()) };
    if r != 0 {
        tracing::warn!(error = r, source = id, "setting the scale failed");
    }
}

/// The exact rate for a target: its current one if unchanged, else the display's own
/// exact rate for the staged one (the driver lists 59.94 Hz as "59"), else the staged rate
/// as given. Read before the path's source is reassigned.
fn refresh_rate(path: &DISPLAYCONFIG_PATH_INFO, setup: &MonitorSetup) -> DISPLAYCONFIG_RATIONAL {
    let now = &path.targetInfo.refreshRate;
    let current = Some((now.Numerator, now.Denominator));
    let staged = setup.mode.refresh_mhz;
    let pick = |exact: &[(u32, u32)]| seraphim_core::model::pick_rate(staged, current, exact);
    let picked = pick(&[]).or_else(|| {
        let name = source_name(path.sourceInfo.adapterId, path.sourceInfo.id)?;
        pick(&exact_rates(&name, setup.mode.width, setup.mode.height))
    });
    let (n, d) = picked.unwrap_or((staged, 1000));
    DISPLAYCONFIG_RATIONAL {
        Numerator: n,
        Denominator: d,
    }
}

fn find<'a>(
    targets: &'a [(TargetRef, MonitorSetup)],
    t: &DISPLAYCONFIG_PATH_TARGET_INFO,
) -> Option<&'a (TargetRef, MonitorSetup)> {
    targets
        .iter()
        .find(|(r, _)| r.adapter_luid == luid_i64(t.adapterId) && r.target_id == t.id)
}

/// The active configuration with clone groups, positions, modes and rotations as staged.
///
/// Every staged source (a monitor that isn't mirroring) gets a desktop source of its own:
/// its current one where it's free, else the lowest unused id on its graphics card (a
/// mirror being extended again). Mirrors take their source's. Source modes are rebuilt
/// from that; target modes are left to Windows (`SDC_ALLOW_CHANGES`).
fn build(
    targets: &[(TargetRef, MonitorSetup)],
) -> Result<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>), ApplyError> {
    let (mut paths, modes) = query_config()?;
    let mut setups: Vec<&MonitorSetup> = Vec::with_capacity(paths.len());
    for path in &paths {
        let Some((_, setup)) = find(targets, &path.targetInfo) else {
            return Err(ApplyError::Missing);
        };
        setups.push(setup);
    }
    // Each mirror's source must be a connected monitor that isn't mirroring, on the same
    // graphics card.
    let mut source_of: Vec<Option<usize>> = vec![None; paths.len()];
    for (i, s) in setups.iter().enumerate() {
        let Some(k) = &s.mirror_of else { continue };
        let Some(j) = setups.iter().position(|t| &t.key == k) else {
            return Err(ApplyError::Missing);
        };
        if setups[j].mirror_of.is_some() || j == i {
            return Err(ApplyError::Topology);
        }
        if luid_i64(paths[j].sourceInfo.adapterId) != luid_i64(paths[i].sourceInfo.adapterId) {
            return Err(ApplyError::CrossAdapter);
        }
        source_of[i] = Some(j);
    }

    // Source ids: keep each source's own where nobody took it yet.
    let mut used: Vec<(i64, u32)> = Vec::new();
    let mut new_id: Vec<u32> = paths.iter().map(|p| p.sourceInfo.id).collect();
    for i in (0..paths.len()).filter(|&i| source_of[i].is_none()) {
        let adapter = luid_i64(paths[i].sourceInfo.adapterId);
        let mut id = paths[i].sourceInfo.id;
        if used.contains(&(adapter, id)) {
            id = (0..64)
                .find(|c| {
                    !used.contains(&(adapter, *c))
                        && !paths.iter().any(|p| {
                            luid_i64(p.sourceInfo.adapterId) == adapter && p.sourceInfo.id == *c
                        })
                })
                .ok_or(ApplyError::Topology)?;
        }
        used.push((adapter, id));
        new_id[i] = id;
    }

    // One source mode per staged source, from its current mode (pixel format etc.).
    let mut out_modes: Vec<DISPLAYCONFIG_MODE_INFO> = Vec::new();
    let mut mode_of: Vec<u32> = vec![DISPLAYCONFIG_PATH_MODE_IDX_INVALID; paths.len()];
    for i in (0..paths.len()).filter(|&i| source_of[i].is_none()) {
        // SAFETY: without QDC_VIRTUAL_MODE_AWARE the union holds a plain mode index.
        let idx = unsafe { paths[i].sourceInfo.Anonymous.modeInfoIdx } as usize;
        let Some(mut mode) = modes
            .get(idx)
            .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
            .copied()
        else {
            return Err(ApplyError::Missing);
        };
        let s = setups[i];
        mode.id = new_id[i];
        // SAFETY: infoType says the union holds a source mode.
        let sm = unsafe { &mut mode.Anonymous.sourceMode };
        sm.width = s.mode.width;
        sm.height = s.mode.height;
        sm.position.x = s.rect.x;
        sm.position.y = s.rect.y;
        mode_of[i] = out_modes.len() as u32;
        out_modes.push(mode);
    }
    for i in 0..paths.len() {
        if let Some(j) = source_of[i] {
            new_id[i] = new_id[j];
            mode_of[i] = mode_of[j];
        }
    }

    for (i, path) in paths.iter_mut().enumerate() {
        let setup = setups[i];
        // Looks the display up by its current source, so before that's reassigned.
        let rate = refresh_rate(path, setup);
        path.sourceInfo.id = new_id[i];
        path.sourceInfo.Anonymous.modeInfoIdx = mode_of[i];
        path.targetInfo.rotation = rotation(setup.rotation);
        path.targetInfo.refreshRate = rate;
        // Let Windows pick the signal timing for the new refresh rate and size.
        path.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
    }
    Ok((paths, out_modes))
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
    // SAFETY: a pointer to the whole packet, which starts with a header whose type and
    // size match it.
    let r = unsafe { DisplayConfigSetDeviceInfo((&raw const packet).cast()) };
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

/// Opaque: it holds system handles, threads or large tables.
impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot").finish_non_exhaustive()
    }
}
