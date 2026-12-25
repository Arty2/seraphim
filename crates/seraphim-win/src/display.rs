//! Reads every active display and what it reports (PLAN.md §5).
//!
//! CCD paths and modes, target names, EDID from the registry, adapter names and output
//! colour info from DXGI, effective scale from `GetDpiForMonitor`.

use std::collections::HashMap;

use seraphim_core::edid;
use seraphim_core::model::{
    Chromaticity, ColorEncoding, ColorSpace, ColorState, IRect, Mode, Monitor, MonitorKey,
    OutputTech, Rotation, TargetRef,
};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LUID, POINT};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_OUTPUT_DESC1, IDXGIAdapter1, IDXGIFactory1, IDXGIFactory4,
    IDXGIOutput6,
};
use windows::Win32::Graphics::Gdi::{
    DISPLAYCONFIG_COLOR_ENCODING_INTENSITY, DISPLAYCONFIG_COLOR_ENCODING_RGB,
    DISPLAYCONFIG_COLOR_ENCODING_YCBCR420, DISPLAYCONFIG_COLOR_ENCODING_YCBCR422,
    DISPLAYCONFIG_COLOR_ENCODING_YCBCR444, HMONITOR, MONITOR_DEFAULTTONULL, MonitorFromPoint,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::{HSTRING, Interface};

#[derive(Debug, thiserror::Error)]
pub enum DisplayError {
    #[error("QueryDisplayConfig failed: {0:?}")]
    Query(windows::Win32::Foundation::WIN32_ERROR),
}

/// Every active display, sorted by Windows' display number.
pub fn enumerate() -> Result<Vec<Monitor>, DisplayError> {
    let (paths, modes) = query_config()?;
    let dxgi = Dxgi::new();
    let mut out = Vec::new();
    for path in &paths {
        match read_path(path, &modes, &dxgi) {
            Some(m) => out.push(m),
            None => tracing::debug!("skipped a path without a source mode"),
        }
    }
    out.sort_by_key(|m| (m.number, m.target.target_id));
    seraphim_core::model::assign_mirrors(&mut out);
    // Identical monitors sharing a (placeholder) serial get their port in the key.
    seraphim_core::model::disambiguate_keys(&mut out);
    Ok(out)
}

/// `QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS)`, retrying if the topology changes between
/// sizing and reading.
pub(crate) fn query_config()
-> Result<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>), DisplayError> {
    for _ in 0..5 {
        let (mut np, mut nm) = (0u32, 0u32);
        // SAFETY: out-pointers to two u32s.
        let r = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) };
        if r != ERROR_SUCCESS {
            return Err(DisplayError::Query(r));
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        // SAFETY: the buffers hold `np` and `nm` elements, as passed.
        let r = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut np,
                paths.as_mut_ptr(),
                &mut nm,
                modes.as_mut_ptr(),
                None,
            )
        };
        if r == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if r != ERROR_SUCCESS {
            return Err(DisplayError::Query(r));
        }
        paths.truncate(np as usize);
        modes.truncate(nm as usize);
        return Ok((paths, modes));
    }
    Err(DisplayError::Query(ERROR_INSUFFICIENT_BUFFER))
}

pub(crate) fn luid_i64(l: LUID) -> i64 {
    (i64::from(l.HighPart) << 32) | i64::from(l.LowPart)
}

pub(crate) fn wide(s: &[u16]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

fn read_path(
    path: &DISPLAYCONFIG_PATH_INFO,
    modes: &[DISPLAYCONFIG_MODE_INFO],
    dxgi: &Dxgi,
) -> Option<Monitor> {
    let src = &path.sourceInfo;
    let tgt = &path.targetInfo;
    // SAFETY: without QDC_VIRTUAL_MODE_AWARE the union holds plain mode indices.
    let (src_idx, tgt_idx) = unsafe { (src.Anonymous.modeInfoIdx, tgt.Anonymous.modeInfoIdx) };

    let source_mode = modes
        .get(src_idx as usize)
        .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
        // SAFETY: infoType says the union holds a source mode.
        .map(|m| unsafe { m.Anonymous.sourceMode })?;
    let target_vsync = modes
        .get(tgt_idx as usize)
        .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET)
        // SAFETY: infoType says the union holds a target mode.
        .map(|m| unsafe { m.Anonymous.targetMode.targetVideoSignalInfo.vSyncFreq });
    let refresh = target_vsync
        .filter(|r| r.Denominator != 0)
        .unwrap_or(tgt.refreshRate);
    let refresh_mhz = if refresh.Denominator == 0 {
        0
    } else {
        (u64::from(refresh.Numerator) * 1000 / u64::from(refresh.Denominator)) as u32
    };

    let gdi_name = source_name(src.adapterId, src.id).unwrap_or_default();
    let number = gdi_name
        .trim_start_matches(r"\\.\DISPLAY")
        .parse()
        .unwrap_or(0);
    let target_name = target_name(tgt.adapterId, tgt.id);
    let (friendly_name, device_path, ccd_ids) = match &target_name {
        Some(t) => (
            wide(&t.monitorFriendlyDeviceName),
            wide(&t.monitorDevicePath),
            // SAFETY: reading the bitfield union as its plain u32 value.
            (unsafe { t.flags.Anonymous.value } & 0x4 != 0)
                .then_some((t.edidManufactureId, t.edidProductCodeId)),
        ),
        None => (String::new(), String::new(), None),
    };

    let edid_raw = read_edid(&device_path);
    let edid = edid_raw.as_deref().and_then(|b| match edid::parse(b) {
        Ok(e) => Some(e),
        Err(err) => {
            tracing::warn!("{gdi_name}: EDID unreadable: {err}");
            None
        }
    });

    let key = match &edid {
        Some(e) => MonitorKey::new(
            &e.manufacturer,
            e.product_code,
            e.serial,
            e.serial_str.clone(),
            &device_path,
        ),
        None => {
            let (pnp, product) =
                ccd_ids.map_or_else(|| ("???".to_owned(), 0), |(m, p)| (pnp_from_ccd(m), p));
            MonitorKey::new(&pnp, product, None, None, &device_path)
        }
    };

    let p = source_mode.position;
    let rect = IRect::new(
        p.x,
        p.y,
        source_mode.width as i32,
        source_mode.height as i32,
    );
    let output = dxgi.output(&gdi_name);
    let hmonitor = output
        .as_ref()
        .map(|o| o.Monitor)
        .unwrap_or_else(|| monitor_at(rect));
    let mut color = advanced_color(tgt.adapterId, tgt.id);
    color.sdr_white_nits = sdr_white_nits(tgt.adapterId, tgt.id);
    if let Some(o) = &output {
        apply_dxgi_color(o, &mut color);
    }

    let modes = supported_modes(&gdi_name);
    Some(Monitor {
        key,
        number,
        gdi_name,
        target: TargetRef {
            adapter_luid: luid_i64(tgt.adapterId),
            target_id: tgt.id,
            source_id: src.id,
        },
        friendly_name,
        container_id: container_id(&device_path),
        via_usb: usb_ancestor(&device_path),
        device_path,
        adapter_name: dxgi.adapter_name(tgt.adapterId),
        output: if is_miracast(tgt.adapterId, tgt.id) {
            OutputTech::Miracast
        } else {
            output_tech(tgt.outputTechnology)
        },
        rect,
        primary: p.x == 0 && p.y == 0,
        rotation: rotation(tgt.rotation),
        mode: Mode {
            width: source_mode.width,
            height: source_mode.height,
            refresh_mhz,
        },
        scale_pct: scale_pct(hmonitor),
        scale_options: scale_pct(hmonitor)
            .zip(scale_range(src.adapterId, src.id))
            .map(|(cur, r)| seraphim_core::model::scale_options(cur, r))
            .unwrap_or_default(),
        mirror_of: None,
        nickname: None,
        size_override_mm: None,
        modes,
        color,
        edid_raw,
        edid,
    })
}

/// Modes the driver offers for a source, in the panel's native orientation: 32-bit,
/// progressive, deduplicated. Read-only (`EnumDisplaySettingsEx`).
fn supported_modes(gdi_name: &str) -> Vec<Mode> {
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, DM_INTERLACED, DMDO_90, DMDO_270, EDS_ROTATEDMODE, ENUM_DISPLAY_SETTINGS_MODE,
        EnumDisplaySettingsExW,
    };
    if gdi_name.is_empty() {
        return Vec::new();
    }
    let name = HSTRING::from(gdi_name);
    let mut out: Vec<Mode> = Vec::new();
    for i in 0..4096u32 {
        let mut dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: `dm` is a properly sized DEVMODEW; the name outlives the call.
        let ok = unsafe {
            EnumDisplaySettingsExW(
                &name,
                ENUM_DISPLAY_SETTINGS_MODE(i),
                &mut dm,
                EDS_ROTATEDMODE,
            )
        };
        if !ok.as_bool() {
            break;
        }
        // SAFETY: display devices fill the display variants of both unions.
        let (orientation, flags) = unsafe {
            (
                dm.Anonymous1.Anonymous2.dmDisplayOrientation,
                dm.Anonymous2.dmDisplayFlags,
            )
        };
        if dm.dmBitsPerPel < 32 || flags & DM_INTERLACED.0 != 0 || dm.dmDisplayFrequency <= 1 {
            continue;
        }
        let (width, height) = if orientation == DMDO_90 || orientation == DMDO_270 {
            (dm.dmPelsHeight, dm.dmPelsWidth)
        } else {
            (dm.dmPelsWidth, dm.dmPelsHeight)
        };
        let mode = Mode {
            width,
            height,
            refresh_mhz: dm.dmDisplayFrequency * 1000,
        };
        if !out.contains(&mode) {
            out.push(mode);
        }
    }
    out
}

/// The CCD id is EDID bytes 8–9 read little-endian; swap back before decoding.
fn pnp_from_ccd(raw: u16) -> String {
    let v = raw.swap_bytes();
    [(v >> 10) & 0x1F, (v >> 5) & 0x1F, v & 0x1F]
        .iter()
        .map(|&c| {
            if (1..=26).contains(&c) {
                char::from(b'A' + c as u8 - 1)
            } else {
                '?'
            }
        })
        .collect()
}

fn header<T>(
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    adapter: LUID,
    id: u32,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    }
}

/// `DisplayConfigGetDeviceInfo` on a packet whose first field is the header.
///
/// # Safety
/// `T` must be a `#[repr(C)]` DISPLAYCONFIG_* packet that starts with
/// `DISPLAYCONFIG_DEVICE_INFO_HEADER`, with the header's type and size matching `T`.
unsafe fn device_info<T>(packet: &mut T) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe { DisplayConfigGetDeviceInfo((packet as *mut T).cast()) == 0 }
}

/// The exact refresh rates (numerator, denominator in Hz) the display on GDI device
/// `gdi_name` offers at `width` × `height` (either orientation), from DXGI's mode list.
/// Empty when DXGI can't tell.
pub(crate) fn exact_rates(gdi_name: &str, width: u32, height: u32) -> Vec<(u32, u32)> {
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_DESC};
    use windows::Win32::Graphics::Dxgi::{DXGI_ENUM_MODES, IDXGIOutput};
    let mut out = Vec::new();
    // SAFETY: plain COM calls; the mode buffer is sized from the first call's count.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return out;
        };
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let mut j = 0;
            while let Ok(output) = adapter.EnumOutputs(j) {
                j += 1;
                let output: IDXGIOutput = output;
                if !output
                    .GetDesc()
                    .is_ok_and(|d| wide(&d.DeviceName) == gdi_name)
                {
                    continue;
                }
                let mut n = 0u32;
                let flags = DXGI_ENUM_MODES(0);
                if output
                    .GetDisplayModeList(DXGI_FORMAT_B8G8R8A8_UNORM, flags, &mut n, None)
                    .is_err()
                    || n == 0
                {
                    return out;
                }
                let mut modes = vec![DXGI_MODE_DESC::default(); n as usize];
                if output
                    .GetDisplayModeList(
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        flags,
                        &mut n,
                        Some(modes.as_mut_ptr()),
                    )
                    .is_err()
                {
                    return out;
                }
                modes.truncate(n as usize);
                for m in modes {
                    let size_fits = (m.Width, m.Height) == (width, height)
                        || (m.Height, m.Width) == (width, height);
                    let r = (m.RefreshRate.Numerator, m.RefreshRate.Denominator);
                    if size_fits && r.1 > 0 && !out.contains(&r) {
                        out.push(r);
                    }
                }
                return out;
            }
        }
    }
    out
}

pub(crate) fn source_name(adapter: LUID, id: u32) -> Option<String> {
    let mut p = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            adapter,
            id,
        ),
        ..Default::default()
    };
    // SAFETY: packet type and size match.
    unsafe { device_info(&mut p) }.then(|| wide(&p.viewGdiDeviceName))
}

fn target_name(adapter: LUID, id: u32) -> Option<DISPLAYCONFIG_TARGET_DEVICE_NAME> {
    let mut p = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            adapter,
            id,
        ),
        ..Default::default()
    };
    // SAFETY: packet type and size match.
    unsafe { device_info(&mut p) }.then_some(p)
}

/// Whether the target is a wireless display. Its path may name another output instead: the
/// one the receiver says it's connected by, HDMI for one plugged into a TV.
fn is_miracast(adapter: LUID, id: u32) -> bool {
    let mut p = DISPLAYCONFIG_TARGET_BASE_TYPE {
        header: header::<DISPLAYCONFIG_TARGET_BASE_TYPE>(
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_BASE_TYPE,
            adapter,
            id,
        ),
        ..Default::default()
    };
    // SAFETY: packet type and size match.
    let told = unsafe { device_info(&mut p) };
    told && p.baseOutputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST
}

/// `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2` (Windows 11 24H2 SDK), declared here because
/// the `windows` crate doesn't have it yet.
#[repr(C)]
#[derive(Default)]
struct AdvancedColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    /// Bitfield: 0 advancedColorSupported, 1 advancedColorActive, 3 limitedByPolicy,
    /// 4 highDynamicRangeSupported, 5 highDynamicRangeUserEnabled, 6 wideColorSupported,
    /// 7 wideColorUserEnabled.
    value: u32,
    color_encoding: i32,
    bits_per_color_channel: u32,
    /// 0 SDR, 1 WCG, 2 HDR.
    active_color_mode: i32,
}

const GET_ADVANCED_COLOR_INFO_2: DISPLAYCONFIG_DEVICE_INFO_TYPE =
    DISPLAYCONFIG_DEVICE_INFO_TYPE(15);

pub(crate) fn advanced_color(adapter: LUID, id: u32) -> ColorState {
    let mut p = AdvancedColorInfo2 {
        header: header::<AdvancedColorInfo2>(GET_ADVANCED_COLOR_INFO_2, adapter, id),
        ..Default::default()
    };
    // SAFETY: repr(C) packet starting with the header; type and size match.
    if unsafe { device_info(&mut p) } {
        let bit = |n: u32| p.value & (1 << n) != 0;
        return ColorState {
            hdr_supported: bit(4),
            hdr_enabled: p.active_color_mode == 2,
            wcg_supported: bit(6),
            wcg_enabled: p.active_color_mode == 1,
            encoding: encoding(p.color_encoding),
            link_bpc: u8::try_from(p.bits_per_color_channel)
                .ok()
                .filter(|&b| b > 0),
            ..Default::default()
        };
    }
    // Older packet: HDR only.
    let mut p = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            adapter,
            id,
        ),
        ..Default::default()
    };
    // SAFETY: packet type and size match.
    if unsafe { device_info(&mut p) } {
        // SAFETY: reading the bitfield union as its plain u32 value.
        let v = unsafe { p.Anonymous.value };
        return ColorState {
            hdr_supported: v & 1 != 0,
            hdr_enabled: v & 2 != 0,
            encoding: encoding(p.colorEncoding.0),
            link_bpc: u8::try_from(p.bitsPerColorChannel).ok().filter(|&b| b > 0),
            ..Default::default()
        };
    }
    ColorState::default()
}

fn encoding(v: i32) -> Option<ColorEncoding> {
    Some(match v {
        x if x == DISPLAYCONFIG_COLOR_ENCODING_RGB.0 => ColorEncoding::Rgb,
        x if x == DISPLAYCONFIG_COLOR_ENCODING_YCBCR444.0 => ColorEncoding::YCbCr444,
        x if x == DISPLAYCONFIG_COLOR_ENCODING_YCBCR422.0 => ColorEncoding::YCbCr422,
        x if x == DISPLAYCONFIG_COLOR_ENCODING_YCBCR420.0 => ColorEncoding::YCbCr420,
        x if x == DISPLAYCONFIG_COLOR_ENCODING_INTENSITY.0 => ColorEncoding::Intensity,
        _ => return None,
    })
}

/// SDR white level in HDR mode: the value is in thousandths of 80 nits.
fn sdr_white_nits(adapter: LUID, id: u32) -> Option<f32> {
    let mut p = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: header::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            adapter,
            id,
        ),
        ..Default::default()
    };
    // SAFETY: packet type and size match.
    (unsafe { device_info(&mut p) } && p.SDRWhiteLevel > 0)
        .then(|| p.SDRWhiteLevel as f32 / 1000.0 * 80.0)
}

fn apply_dxgi_color(o: &DXGI_OUTPUT_DESC1, c: &mut ColorState) {
    c.color_space = Some(match o.ColorSpace {
        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 => ColorSpace::Srgb,
        DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 => ColorSpace::Bt2020Pq,
        _ => ColorSpace::Other,
    });
    let nits = |v: f32| (v > 0.0 && v.is_finite()).then_some(v);
    c.min_nits = nits(o.MinLuminance);
    c.max_nits = nits(o.MaxLuminance);
    c.max_full_frame_nits = nits(o.MaxFullFrameLuminance);
    let xy = |p: [f32; 2]| (p[0], p[1]);
    if o.RedPrimary[0] > 0.0 {
        c.primaries = Some(Chromaticity {
            red: xy(o.RedPrimary),
            green: xy(o.GreenPrimary),
            blue: xy(o.BluePrimary),
            white: xy(o.WhitePoint),
        });
    }
}

/// Device instance id of a monitor interface path:
/// `\\?\DISPLAY#DEL41B5#5&2d5c1f2&0&UID4353#{…}` → `DISPLAY\DEL41B5\5&2d5c1f2&0&UID4353`.
fn instance_id(device_path: &str) -> Option<String> {
    let parts: Vec<&str> = device_path.trim_start_matches(r"\\?\").split('#').collect();
    let [class, hardware, instance, ..] = parts.as_slice() else {
        return None;
    };
    Some(format!(r"{class}\{hardware}\{instance}"))
}

/// The monitor device's PnP container. Windows puts the monitor's HDMI/DisplayPort audio
/// endpoint in the same container, which is how audio outputs are matched to monitors.
pub(crate) fn container_id(device_path: &str) -> Option<u128> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_DevNode_PropertyW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
    };
    use windows::Win32::Devices::Properties::{DEVPKEY_Device_ContainerId, DEVPROPTYPE};
    let id = HSTRING::from(instance_id(device_path)?);
    let mut devinst = 0u32;
    // SAFETY: out-pointer to a u32 and a valid NUL-terminated id.
    if unsafe { CM_Locate_DevNodeW(&mut devinst, &id, CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
        return None;
    }
    let mut kind = DEVPROPTYPE::default();
    let mut buf = [0u8; 16];
    let mut size = buf.len() as u32;
    // SAFETY: `buf` holds `size` bytes; a container id is a 16-byte GUID.
    let r = unsafe {
        CM_Get_DevNode_PropertyW(
            devinst,
            &DEVPKEY_Device_ContainerId,
            &mut kind,
            Some(buf.as_mut_ptr()),
            &mut size,
            0,
        )
    };
    (r == CR_SUCCESS && size == 16).then(|| guid_bytes_to_u128(&buf))
}

/// How far up the device tree to look for a USB device: monitor → display adapter →
/// USB function → USB device is three steps; docks add a hub or two.
const USB_SEARCH_DEPTH: usize = 8;

/// The name of the USB device a monitor hangs off (a DisplayLink dock or USB display
/// adapter), as the device itself reports it (empty without one). `None` for monitors
/// on a graphics card,
/// which have no USB ancestor (USB4 / Thunderbolt monitors hang off the graphics card).
fn usb_ancestor(device_path: &str) -> Option<String> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_IDW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
    };
    let id = HSTRING::from(instance_id(device_path)?);
    let mut node = 0u32;
    // SAFETY: out-pointer to a u32 and a valid NUL-terminated id.
    if unsafe { CM_Locate_DevNodeW(&mut node, &id, CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
        return None;
    }
    for _ in 0..USB_SEARCH_DEPTH {
        let mut parent = 0u32;
        // SAFETY: out-pointer to a u32; `node` came from the configuration manager.
        if unsafe { CM_Get_Parent(&mut parent, node, 0) } != CR_SUCCESS {
            return None;
        }
        node = parent;
        let mut buf = [0u16; 256];
        // SAFETY: `buf` is a writable buffer; the id is NUL-terminated within it.
        if unsafe { CM_Get_Device_IDW(node, &mut buf, 0) } != CR_SUCCESS {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let id = String::from_utf16_lossy(&buf[..n]).to_ascii_uppercase();
        // A whole USB device, not one of its interfaces (`&MI_nn`), which only names the
        // function ("USB Display Device").
        if id.starts_with(r"USB\VID_") && !id.contains("&MI_") {
            return Some(usb_name(node).unwrap_or_default());
        }
        // A graphics card, or the top of the tree: not on USB.
        if ["PCI\\", "ACPI\\", "HTREE\\"]
            .iter()
            .any(|p| id.starts_with(p))
        {
            return None;
        }
    }
    None
}

/// The product name a USB device reports (its bus-reported description), else its
/// description in Device Manager.
fn usb_name(node: u32) -> Option<String> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_DevNode_PropertyW, CR_SUCCESS,
    };
    use windows::Win32::Devices::Properties::{
        DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_DeviceDesc, DEVPROPTYPE,
    };
    for key in [
        &DEVPKEY_Device_BusReportedDeviceDesc,
        &DEVPKEY_Device_DeviceDesc,
    ] {
        let mut kind = DEVPROPTYPE::default();
        let mut buf = [0u16; 256];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: `buf` holds `size` bytes; string properties are UTF-16 with a NUL.
        let r = unsafe {
            CM_Get_DevNode_PropertyW(
                node,
                key,
                &mut kind,
                Some(buf.as_mut_ptr().cast()),
                &mut size,
                0,
            )
        };
        if r != CR_SUCCESS {
            continue;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let name = String::from_utf16_lossy(&buf[..n]).trim().to_owned();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

/// GUID in memory layout (little-endian first three fields) → its u128 value.
pub(crate) fn guid_bytes_to_u128(b: &[u8; 16]) -> u128 {
    let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let d2 = u16::from_le_bytes([b[4], b[5]]);
    let d3 = u16::from_le_bytes([b[6], b[7]]);
    let mut d4 = [0u8; 8];
    d4.copy_from_slice(&b[8..16]);
    windows::core::GUID::from_values(d1, d2, d3, d4).to_u128()
}

/// Reads the monitor's EDID from
/// `HKLM\SYSTEM\CurrentControlSet\Enum\<instance id>\Device Parameters\EDID`.
fn read_edid(device_path: &str) -> Option<Vec<u8>> {
    let id = instance_id(device_path)?;
    let subkey = HSTRING::from(format!(
        r"SYSTEM\CurrentControlSet\Enum\{id}\Device Parameters"
    ));
    let value = HSTRING::from("EDID");
    let mut size = 0u32;
    // SAFETY: size query with no buffer.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &subkey,
            &value,
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut size),
        )
    };
    if r != ERROR_SUCCESS || size == 0 {
        // Not whose: the path is the monitor's device id.
        tracing::debug!(code = r.0, "a monitor has no EDID");
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: `buf` holds `size` bytes, as passed.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &subkey,
            &value,
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (r == ERROR_SUCCESS).then(|| {
        buf.truncate(size as usize);
        buf
    })
}

fn monitor_at(r: IRect) -> HMONITOR {
    let p = POINT {
        x: r.x + r.w / 2,
        y: r.y + r.h / 2,
    };
    // SAFETY: plain Win32 call.
    unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONULL) }
}

/// `DISPLAYCONFIG_SOURCE_DPI_SCALE_GET` (undocumented; Windows' own Settings uses it):
/// a source's scale steps relative to its recommended one. Declared here because the
/// `windows` crate doesn't have it.
#[repr(C)]
#[derive(Default)]
struct DpiScaleGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min_rel: i32,
    cur_rel: i32,
    max_rel: i32,
}

/// Its device-info type: -3.
const GET_DPI_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-3);

/// A source's scale range, or `None` when Windows won't say.
pub(crate) fn scale_range(
    adapter: LUID,
    source_id: u32,
) -> Option<seraphim_core::model::ScaleRange> {
    let mut p = DpiScaleGet {
        header: header::<DpiScaleGet>(GET_DPI_SCALE, adapter, source_id),
        ..Default::default()
    };
    // SAFETY: packet type and size match.
    unsafe { device_info(&mut p) }.then_some(seraphim_core::model::ScaleRange {
        min_rel: p.min_rel,
        cur_rel: p.cur_rel,
        max_rel: p.max_rel,
    })
}

/// The effective scale of the monitor showing desktop rectangle `r`, percent.
pub(crate) fn scale_at(r: IRect) -> Option<u16> {
    scale_pct(monitor_at(r))
}

/// Effective scale: effective DPI / 96. The process is per-monitor-v2 aware, so this is
/// the real value the user picked in Settings.
fn scale_pct(m: HMONITOR) -> Option<u16> {
    if m.is_invalid() {
        return None;
    }
    let (mut x, mut y) = (0u32, 0u32);
    // SAFETY: valid monitor handle and out-pointers.
    unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.ok()?;
    u16::try_from((x * 100 + 48) / 96).ok()
}

fn rotation(r: DISPLAYCONFIG_ROTATION) -> Rotation {
    match r {
        DISPLAYCONFIG_ROTATION_ROTATE90 => Rotation::Portrait,
        DISPLAYCONFIG_ROTATION_ROTATE180 => Rotation::LandscapeFlipped,
        DISPLAYCONFIG_ROTATION_ROTATE270 => Rotation::PortraitFlipped,
        _ => Rotation::Landscape,
    }
}

fn output_tech(t: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> OutputTech {
    match t {
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 => OutputTech::Vga,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI => OutputTech::Dvi,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI => OutputTech::Hdmi,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL => OutputTech::DisplayPort,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED => OutputTech::DisplayPortEmbedded,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_USB_TUNNEL => OutputTech::DisplayPortUsb,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS => {
            OutputTech::Internal
        }
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST => OutputTech::Miracast,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED => OutputTech::Indirect,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL => OutputTech::Virtual,
        _ => OutputTech::Other,
    }
}

/// DXGI adapters and outputs, read once per enumeration.
struct Dxgi {
    adapters: HashMap<i64, String>,
    /// GDI device name → output description.
    outputs: HashMap<String, DXGI_OUTPUT_DESC1>,
}

impl Dxgi {
    fn new() -> Self {
        let mut d = Self {
            adapters: HashMap::new(),
            outputs: HashMap::new(),
        };
        // SAFETY: COM factory creation; DXGI needs no CoInitialize.
        let factory: windows::core::Result<IDXGIFactory1> = unsafe { CreateDXGIFactory1() };
        let Ok(factory) = factory else {
            tracing::warn!("DXGI unavailable: no adapter names or colour info");
            return d;
        };
        // Outputs can hang off a different adapter than the CCD path on hybrid GPUs, so
        // collect every output of every adapter.
        for i in 0.. {
            // SAFETY: plain COM call; fails with DXGI_ERROR_NOT_FOUND past the end.
            let Ok(adapter): windows::core::Result<IDXGIAdapter1> =
                (unsafe { factory.EnumAdapters1(i) })
            else {
                break;
            };
            // SAFETY: plain COM call.
            if let Ok(desc) = unsafe { adapter.GetDesc1() } {
                d.adapters
                    .insert(luid_i64(desc.AdapterLuid), wide(&desc.Description));
            }
            for j in 0.. {
                // SAFETY: plain COM call; fails past the end.
                let Ok(output) = (unsafe { adapter.EnumOutputs(j) }) else {
                    break;
                };
                let Ok(o6) = output.cast::<IDXGIOutput6>() else {
                    continue;
                };
                // SAFETY: plain COM call.
                if let Ok(desc) = unsafe { o6.GetDesc1() } {
                    d.outputs.insert(wide(&desc.DeviceName), desc);
                }
            }
        }
        d
    }

    fn adapter_name(&self, luid: LUID) -> Option<String> {
        if let Some(n) = self.adapters.get(&luid_i64(luid)) {
            return Some(n.clone());
        }
        // Not enumerated (e.g. a display-only adapter listed under another): ask by LUID.
        // SAFETY: COM factory creation and lookup.
        let factory: IDXGIFactory4 = unsafe { CreateDXGIFactory1() }.ok()?;
        // SAFETY: plain COM call.
        let adapter: IDXGIAdapter1 = unsafe { factory.EnumAdapterByLuid(luid) }.ok()?;
        // SAFETY: plain COM call.
        unsafe { adapter.GetDesc1() }
            .ok()
            .map(|d| wide(&d.Description))
    }

    fn output(&self, gdi_name: &str) -> Option<DXGI_OUTPUT_DESC1> {
        self.outputs.get(gdi_name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_ids_and_guids() {
        let p = r"\\?\DISPLAY#DEL41B5#5&2d5c1f2&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert_eq!(
            instance_id(p).as_deref(),
            Some(r"DISPLAY\DEL41B5\5&2d5c1f2&0&UID4353")
        );
        assert_eq!(instance_id("nonsense"), None);
        let g = windows::core::GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c);
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&g.data1.to_le_bytes());
        bytes[4..6].copy_from_slice(&g.data2.to_le_bytes());
        bytes[6..8].copy_from_slice(&g.data3.to_le_bytes());
        bytes[8..].copy_from_slice(&g.data4);
        assert_eq!(
            guid_bytes_to_u128(&bytes),
            0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c
        );
    }

    #[test]
    fn ccd_pnp_ids() {
        // "DEL" in EDID bytes 8–9 is 0x10AC; CCD reports it byte-swapped.
        assert_eq!(pnp_from_ccd(0xAC10), "DEL");
    }

    /// Run on a Windows machine with `cargo test -p seraphim-win -- --ignored`.
    #[test]
    #[ignore = "needs real displays"]
    fn enumerates_displays() {
        let monitors = enumerate().unwrap();
        assert!(!monitors.is_empty());
        assert_eq!(monitors.iter().filter(|m| m.primary).count(), 1);
        for m in &monitors {
            println!("{m:#?}");
        }
    }
}
