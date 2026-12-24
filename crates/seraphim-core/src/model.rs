//! What Seraphim knows about each connected monitor (docs/architecture.md; PLAN.md §1 for scope).
//!
//! `seraphim-win` fills these in from CCD, the registry (EDID) and DXGI; the UI only reads
//! them. Everything here is plain data plus derived values (titles, sizes, densities).

use crate::edid::{Edid, Interface};
use crate::vendors;

/// Stable identity of a physical monitor, from its EDID.
///
/// Survives reboots and port changes. Two identical monitors without serial numbers fall
/// back to the device path.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct MonitorKey {
    /// Three-letter PNP manufacturer id, e.g. `DEL`.
    pub pnp_id: String,
    pub product: u16,
    pub serial: Option<u32>,
    pub serial_str: Option<String>,
    /// Only set when neither serial is present.
    pub device_path: Option<String>,
}

impl MonitorKey {
    /// A stable text id, used as the key for per-monitor preferences in `seraphim.conf.toml`.
    ///
    /// `DEL-A1D2-7F2K3J3`, or with the numeric serial, or the device path as a last
    /// resort. Two identical monitors reporting the same serial (see [`disambiguate_keys`])
    /// add a short hash of their port: `DEL-A1D2-7F2K3J3-1A2B3C4D`.
    /// A virtual screen's is its short name, `V1`.
    pub fn id(&self) -> String {
        if let Some(n) = crate::virtuals::number_of(self) {
            return crate::virtuals::id(n);
        }
        let serial = self
            .serial_str
            .clone()
            .or_else(|| self.serial.map(|s| format!("{s:08X}")));
        let tail = match (serial, &self.device_path) {
            (Some(s), Some(path)) => format!("{s}-{:08X}", fnv1a(path)),
            (Some(s), None) => s,
            (None, path) => path.clone().unwrap_or_default(),
        };
        let tail: String = tail
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{}-{:04X}-{tail}", self.pnp_id, self.product)
    }

    /// Whether the EDID gave a serial number (numeric or text).
    pub fn has_serial(&self) -> bool {
        self.serial.is_some() || self.serial_str.is_some()
    }

    /// Same make and model.
    pub fn same_model(&self, o: &Self) -> bool {
        self.pnp_id == o.pnp_id && self.product == o.product
    }

    /// The same physical monitor by make, model and serial, whatever port each was seen
    /// on. Never true for monitors without a serial.
    pub fn same_serial(&self, o: &Self) -> bool {
        self.same_model(o)
            && self.has_serial()
            && self.serial == o.serial
            && self.serial_str == o.serial_str
    }

    /// The id identical monitors sharing this key's serial have without their port, if
    /// this key was told apart by port ([`disambiguate_keys`]).
    pub fn shared_id(&self) -> Option<String> {
        (self.has_serial() && self.device_path.is_some()).then(|| {
            Self {
                device_path: None,
                ..self.clone()
            }
            .id()
        })
    }

    /// Builds a key from EDID identity, keeping `device_path` only when there's no serial.
    pub fn new(
        pnp_id: &str,
        product: u16,
        serial: Option<u32>,
        serial_str: Option<String>,
        device_path: &str,
    ) -> Self {
        let has_serial = serial.is_some() || serial_str.is_some();
        Self {
            pnp_id: pnp_id.to_owned(),
            product,
            serial,
            serial_str,
            device_path: (!has_serial).then(|| device_path.to_ascii_lowercase()),
        }
    }
}

/// The monitor in `now` that `was` is, after a display change, whatever its number.
///
/// The same key; else, its key having gained or lost its port (an identical monitor
/// arrived or left), the one of the same make, model and serial, the one on the same
/// output or at the same place first. `None` when it's gone.
pub fn follow<'a>(was: &Monitor, now: &'a [Monitor]) -> Option<&'a Monitor> {
    if let Some(m) = now.iter().find(|m| m.key == was.key) {
        return Some(m);
    }
    let same: Vec<&Monitor> = now.iter().filter(|m| m.key.same_serial(&was.key)).collect();
    same.iter()
        .find(|m| m.gdi_name == was.gdi_name)
        .or_else(|| {
            same.iter()
                .find(|m| (m.rect.x, m.rect.y) == (was.rect.x, was.rect.y))
        })
        .or(same.first())
        .copied()
}

/// The keys before and now of the monitors whose key only gained or lost its port.
///
/// Each of `now` is one monitor's only: one with the serial of another still here is gone,
/// though [`follow`] would find the other.
pub fn renamed<'a>(
    previous: &'a [Monitor],
    now: &'a [Monitor],
) -> Vec<(&'a MonitorKey, &'a MonitorKey)> {
    let here = |list: &[Monitor], k: &MonitorKey| list.iter().any(|m| &m.key == k);
    let mut renamed: Vec<(&MonitorKey, &MonitorKey)> = Vec::new();
    // On the same output first: of two with one serial, the one still here must not be
    // taken for the one that left, whose place it may have now.
    for same_output in [true, false] {
        for p in previous.iter().filter(|p| !here(now, &p.key)) {
            if !renamed.iter().any(|(was, _)| *was == &p.key)
                && let Some(c) = follow(p, now)
                && (!same_output || c.gdi_name == p.gdi_name)
                && !here(previous, &c.key)
                && !renamed.iter().any(|(_, now)| *now == &c.key)
            {
                renamed.push((&p.key, &c.key));
            }
        }
    }
    renamed
}

/// FNV-1a, 32-bit: a short, stable hash for ids (not for security).
fn fnv1a(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// Makes keys unique among the connected monitors.
///
/// Identical monitors can report the same serial, often a placeholder like `0x01010101`
/// or `"0"`. Their keys would then be equal, and per-monitor settings, staging and profile
/// matching would mix them up; each such key gets its port (device path) added, as keys
/// without any serial have.
pub fn disambiguate_keys(monitors: &mut [Monitor]) {
    let clashing: Vec<bool> = monitors
        .iter()
        .enumerate()
        .map(|(i, m)| {
            m.key.has_serial()
                && monitors
                    .iter()
                    .enumerate()
                    .any(|(j, o)| i != j && o.key == m.key && o.device_path != m.device_path)
        })
        .collect();
    for (m, clash) in monitors.iter_mut().zip(clashing) {
        if clash {
            m.key.device_path = Some(m.device_path.to_ascii_lowercase());
        }
    }
}

/// Keeps monitors that once shared a serial told apart by port, even one alone.
///
/// So their keys and ids (and with them nicknames, staging and profiles) don't
/// change as the other comes and goes.
///
/// `shared` holds the port-less ids ([`MonitorKey::shared_id`]) seen shared; ones seen
/// now are added.
pub fn remember_shared_serials(
    monitors: &mut [Monitor],
    shared: &mut std::collections::BTreeSet<String>,
) {
    shared.extend(monitors.iter().filter_map(|m| m.key.shared_id()));
    for m in monitors.iter_mut() {
        if m.key.has_serial() && m.key.device_path.is_none() && shared.contains(&m.key.id()) {
            m.key.device_path = Some(m.device_path.to_ascii_lowercase());
        }
    }
}

/// Windows' display scale steps, percent (Settings → Display → Scale).
pub const SCALE_STEPS: [u16; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

/// A monitor's scale range as Windows reports it: steps relative to its recommended scale
/// (`DISPLAYCONFIG_SOURCE_DPI_SCALE_GET`: smallest, current, largest).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScaleRange {
    pub min_rel: i32,
    pub cur_rel: i32,
    pub max_rel: i32,
}

/// Index of the recommended scale in [`SCALE_STEPS`], from the current scale and range.
fn recommended_step(current: u16, r: ScaleRange) -> Option<i32> {
    let cur = SCALE_STEPS.iter().position(|&s| s == current)? as i32;
    Some(cur - r.cur_rel)
}

/// The scales a monitor offers, from its current scale and range; empty if the current
/// scale isn't one of Windows' steps.
pub fn scale_options(current: u16, r: ScaleRange) -> Vec<u16> {
    let Some(rec) = recommended_step(current, r) else {
        return Vec::new();
    };
    (rec + r.min_rel..=rec + r.max_rel)
        .filter_map(|i| {
            usize::try_from(i)
                .ok()
                .and_then(|i| SCALE_STEPS.get(i).copied())
        })
        .collect()
}

/// The relative step to ask Windows for to get `target` (`DPI_SCALE_SET`), or `None` when
/// it's outside the range or not a step.
pub fn scale_relative(target: u16, current: u16, r: ScaleRange) -> Option<i32> {
    let rec = recommended_step(current, r)?;
    let t = SCALE_STEPS.iter().position(|&s| s == target)? as i32;
    let rel = t - rec;
    (r.min_rel..=r.max_rel).contains(&rel).then_some(rel)
}

/// Windows keeps the scaled desktop at least this big (long side, short side): a scale
/// that would leave less isn't offered. Matches its lists: 1366 × 768 stops at 125 %,
/// 1920 × 1080 at 175 %, 2560 × 1440 at 225 %, 3840 × 2160 at 350 %.
const MIN_SCALED: (u32, u32) = (1024, 600);

/// The scales Windows is expected to offer at `mode`.
///
/// Given what it offers at `now_mode` (`now_options`): the same list at the same size;
/// at another size, every step up to the largest that keeps the desktop at least
/// [`MIN_SCALED`]. Empty when Windows offers no choice now (a custom scale).
pub fn scale_options_for(mode: Mode, now_mode: Mode, now_options: &[u16]) -> Vec<u16> {
    let sides = |m: Mode| (m.width.max(m.height), m.width.min(m.height));
    // Rotating doesn't change the scaled desktop's size: compare the sides, not width / height.
    if now_options.is_empty() || sides(mode) == sides(now_mode) {
        return now_options.to_vec();
    }
    let (long, short) = sides(mode);
    SCALE_STEPS
        .iter()
        .copied()
        .filter(|&s| {
            long * 100 / u32::from(s) >= MIN_SCALED.0 && short * 100 / u32::from(s) >= MIN_SCALED.1
        })
        .collect()
}

/// The current scale from the range alone.
///
/// Windows' lowest step is always 100 %, so the current one is `cur_rel - min_rel` steps
/// above it. Used right after a mode change, when the monitor's DPI may not have caught
/// up with the new range yet.
pub fn scale_in_range(r: ScaleRange) -> Option<u16> {
    usize::try_from(r.cur_rel - r.min_rel)
        .ok()
        .and_then(|i| SCALE_STEPS.get(i).copied())
}

/// A rectangle in desktop pixels. `x`, `y` can be negative (left of / above the primary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct IRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl IRect {
    /// A rectangle at `x`, `y` of size `w` × `h`.
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    /// The right edge (exclusive).
    pub const fn right(&self) -> i32 {
        self.x + self.w
    }
    /// The bottom edge (exclusive).
    pub const fn bottom(&self) -> i32 {
        self.y + self.h
    }
    /// Whether the point is inside.
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    /// Whether the two share any area (touching edges don't count).
    pub fn overlaps(&self, o: &IRect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    /// The area both share, if any.
    pub fn intersect(&self, o: &IRect) -> Option<IRect> {
        self.overlaps(o).then(|| {
            let (x, y) = (self.x.max(o.x), self.y.max(o.y));
            IRect::new(
                x,
                y,
                self.right().min(o.right()) - x,
                self.bottom().min(o.bottom()) - y,
            )
        })
    }
}

/// `DISPLAYCONFIG_ROTATION`, the four orientations Windows supports.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
/// Display orientation, as Windows names it.
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    #[default]
    Landscape,
    Portrait,
    LandscapeFlipped,
    PortraitFlipped,
}

impl Rotation {
    /// Clockwise rotation in degrees.
    pub const fn degrees(self) -> u16 {
        match self {
            Rotation::Landscape => 0,
            Rotation::Portrait => 90,
            Rotation::LandscapeFlipped => 180,
            Rotation::PortraitFlipped => 270,
        }
    }
    /// Whether the panel's native width runs vertically.
    pub const fn is_portrait(self) -> bool {
        matches!(self, Rotation::Portrait | Rotation::PortraitFlipped)
    }
}

/// The connector, from `DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputTech {
    Vga,
    Dvi,
    Hdmi,
    DisplayPort,
    /// eDP: a laptop panel.
    DisplayPortEmbedded,
    /// DisplayPort over USB-C / Thunderbolt.
    DisplayPortUsb,
    /// Other built-in panels (LVDS, internal).
    Internal,
    Miracast,
    /// Indirect display drivers: DisplayLink and other USB adapters.
    Indirect,
    /// Virtual displays (IddCx virtual monitors, remote sessions).
    Virtual,
    Other,
}

impl OutputTech {
    /// A built-in panel (laptop screen).
    pub const fn is_internal(self) -> bool {
        matches!(self, OutputTech::DisplayPortEmbedded | OutputTech::Internal)
    }
}

/// How a monitor reaches the computer, as far as Windows can tell. A passive cable or
/// a DisplayPort hub that changes nothing in the signal looks [`Link::Direct`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Straight from the graphics card, or nothing Windows can see in between.
    Direct,
    /// USB graphics (DisplayLink and the like): a dock or a USB display adapter.
    /// `device` is the name the USB device reports, when Windows has one.
    UsbGraphics { device: Option<String> },
    /// DisplayPort carried over USB4 / Thunderbolt: a dock, a hub or a USB-C cable.
    UsbTunnel,
    /// The computer sends `from` but the monitor's EDID belongs to a `to` input: an
    /// adapter or a dock port that converts.
    Converter { from: OutputTech, to: OutputTech },
}

impl Link {
    /// Not [`Link::Direct`]: something sits between the computer and the monitor.
    pub fn is_indirect(&self) -> bool {
        *self != Link::Direct
    }
}

/// The input a monitor's EDID belongs to: its declared interface (EDID 1.4), else an
/// HDMI vendor block in an EDID too old to declare one. `None` when it doesn't say.
pub fn monitor_input(e: &Edid) -> Option<OutputTech> {
    match e.interface {
        Some(Interface::HdmiA | Interface::HdmiB) => Some(OutputTech::Hdmi),
        Some(Interface::DisplayPort) => Some(OutputTech::DisplayPort),
        Some(Interface::Dvi) => Some(OutputTech::Dvi),
        // A 1.4 EDID that leaves the interface undefined may be any input's.
        _ if e.hdmi && e.version < (1, 4) => Some(OutputTech::Hdmi),
        _ => None,
    }
}

/// The signal family of a graphics-card output (USB-C DisplayPort is DisplayPort).
fn sent_as(o: OutputTech) -> Option<OutputTech> {
    match o {
        OutputTech::Hdmi | OutputTech::Dvi | OutputTech::DisplayPort => Some(o),
        OutputTech::DisplayPortUsb => Some(OutputTech::DisplayPort),
        _ => None,
    }
}

/// How a monitor with output `output`, EDID `edid` and USB ancestor `via_usb` is
/// connected. A conversion is reported before a USB4 tunnel (a USB-C to HDMI dongle says
/// more than "USB-C").
pub fn link(output: OutputTech, edid: Option<&Edid>, via_usb: Option<&str>) -> Link {
    // Indirect displays without a USB device are virtual ones (streaming, remote).
    if let Some(d) = via_usb {
        return Link::UsbGraphics {
            device: (!d.is_empty()).then(|| d.to_owned()),
        };
    }
    let input = edid.and_then(monitor_input);
    if let (Some(from), Some(to)) = (sent_as(output), input)
        && from != to
    {
        return Link::Converter { from: output, to };
    }
    if output == OutputTech::DisplayPortUsb {
        return Link::UsbTunnel;
    }
    Link::Direct
}

/// A display mode as Windows reports it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
/// A display mode: size in pixels and the exact refresh rate in mHz.
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// Refresh rate in millihertz (59 940 = 59.94 Hz).
    pub refresh_mhz: u32,
}

/// A shape counts as the same within this share (1 %): 16:9 and 1366 × 768 alike.
const SAME_SHAPE: u64 = 100;

/// The mode of `modes` nearest `wanted` (`None` with no modes listed).
///
/// For a setting saved before the screen was seen, or on another screen: the same one;
/// else the same resolution at the nearest refresh rate; else the nearest resolution of
/// the same shape, then of any shape. A listed mode turned the other way counts too,
/// returned in `wanted`'s orientation.
pub fn nearest_mode(wanted: Mode, modes: &[Mode]) -> Option<Mode> {
    let area = |m: &Mode| u64::from(m.width) * u64::from(m.height);
    let same_shape = |a: &Mode, b: &Mode| {
        let (x, y) = (
            u64::from(a.width) * u64::from(b.height),
            u64::from(a.height) * u64::from(b.width),
        );
        x.abs_diff(y) * SAME_SHAPE <= x.max(y)
    };
    modes
        .iter()
        .flat_map(|m| {
            [
                *m,
                Mode {
                    width: m.height,
                    height: m.width,
                    ..*m
                },
            ]
        })
        .filter(|m| m.width > 0 && m.height > 0)
        .min_by_key(|m| {
            (
                (m.width, m.height) != (wanted.width, wanted.height),
                !same_shape(m, &wanted),
                area(m).abs_diff(area(&wanted)),
                m.refresh_mhz.abs_diff(wanted.refresh_mhz),
                // A tie: the faster rate.
                std::cmp::Reverse(m.refresh_mhz),
            )
        })
}

impl Mode {
    /// The refresh rate in hertz.
    pub fn refresh_hz(&self) -> f64 {
        f64::from(self.refresh_mhz) / 1000.0
    }
}

/// Formats a refresh rate: whole numbers without decimals ("60 Hz"), others with two
/// A percentage as Seraphim writes it: always a space before the sign (`150 %`).
pub fn percent(n: impl std::fmt::Display) -> String {
    format!("{n} %")
}

/// ("59.94 Hz"). Rates within 0.01 Hz of a whole number round to it.
pub fn format_hz(mhz: u32) -> String {
    let hz = f64::from(mhz) / 1000.0;
    if (hz - hz.round()).abs() < 0.01 {
        format!("{} Hz", hz.round() as u32)
    } else {
        format!("{hz:.2} Hz")
    }
}

/// `DISPLAYCONFIG_COLOR_ENCODING`: the signal's pixel encoding on the cable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorEncoding {
    Rgb,
    YCbCr444,
    YCbCr422,
    YCbCr420,
    Intensity,
}

impl ColorEncoding {
    /// How the encoding is shown ("RGB 4:4:4", "YCbCr 4:2:2"…).
    pub const fn label(self) -> &'static str {
        match self {
            ColorEncoding::Rgb => "RGB 4:4:4",
            ColorEncoding::YCbCr444 => "YCbCr 4:4:4",
            ColorEncoding::YCbCr422 => "YCbCr 4:2:2",
            ColorEncoding::YCbCr420 => "YCbCr 4:2:0",
            ColorEncoding::Intensity => "Intensity",
        }
    }
    /// Short form for "10 bpc · RGB".
    pub const fn short(self) -> &'static str {
        match self {
            ColorEncoding::Rgb => "RGB",
            ColorEncoding::YCbCr444 | ColorEncoding::YCbCr422 | ColorEncoding::YCbCr420 => "YCbCr",
            ColorEncoding::Intensity => "Intensity",
        }
    }
}

/// The output's colour space as DXGI reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorSpace {
    /// sRGB / BT.709 primaries, gamma 2.2.
    Srgb,
    /// BT.2020 primaries, SMPTE ST 2084 (PQ): HDR10.
    Bt2020Pq,
    Other,
}

/// CIE 1931 xy chromaticity of a panel's primaries and white point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Chromaticity {
    pub red: (f32, f32),
    pub green: (f32, f32),
    pub blue: (f32, f32),
    pub white: (f32, f32),
}

/// Colour state: what Windows has switched on, and what the panel can do.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColorState {
    pub hdr_supported: bool,
    pub hdr_enabled: bool,
    pub wcg_supported: bool,
    pub wcg_enabled: bool,
    /// Pixel encoding on the link.
    pub encoding: Option<ColorEncoding>,
    /// Bits per colour channel on the link.
    pub link_bpc: Option<u8>,
    /// SDR content brightness in HDR mode, in nits.
    pub sdr_white_nits: Option<f32>,
    /// From `IDXGIOutput6::GetDesc1`.
    pub color_space: Option<ColorSpace>,
    pub min_nits: Option<f32>,
    pub max_nits: Option<f32>,
    pub max_full_frame_nits: Option<f32>,
    pub primaries: Option<Chromaticity>,
}

/// Volatile CCD reference to a path's target; changes with ports and reboots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TargetRef {
    pub adapter_luid: i64,
    pub target_id: u32,
    pub source_id: u32,
}

/// Everything Seraphim knows about one connected monitor.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub key: MonitorKey,
    /// Windows' display number: `\\.\DISPLAY1` → 1.
    pub number: u32,
    /// GDI device name, `\\.\DISPLAY1`.
    pub gdi_name: String,
    pub target: TargetRef,
    /// Friendly name from CCD (`monitorFriendlyDeviceName`), often the EDID name.
    pub friendly_name: String,
    /// `\\?\DISPLAY#…` interface path of the monitor device.
    pub device_path: String,
    /// Device container (PnP), shared with the monitor's display-audio endpoint.
    pub container_id: Option<u128>,
    /// "NVIDIA GeForce RTX 4070".
    pub adapter_name: Option<String>,
    pub output: OutputTech,
    /// The USB device (dock or display adapter) the monitor hangs off, by the name it
    /// reports (empty when it has none); `None` when it isn't on USB.
    pub via_usb: Option<String>,
    /// Desktop rectangle in physical pixels.
    pub rect: IRect,
    pub primary: bool,
    pub rotation: Rotation,
    /// Active mode: source size × target refresh.
    pub mode: Mode,
    /// Effective scale in percent (100, 125, 150 …).
    pub scale_pct: Option<u16>,
    /// The scales Windows offers for this monitor, smallest first; empty when it didn't
    /// say ([`scale_options`]).
    pub scale_options: Vec<u16>,
    /// Display number of the monitor this one mirrors (clone paths sharing a source).
    pub mirror_of: Option<u32>,
    /// The user's name for it ("Left Dell"), from `seraphim.conf.toml`; shown instead of the model.
    pub nickname: Option<String>,
    /// The user's physical size in mm (native orientation), overriding EDID. Only changes
    /// how Seraphim draws it.
    pub size_override_mm: Option<(f64, f64)>,
    /// Modes the driver offers, in the panel's native orientation (refresh in whole
    /// hertz, as `EnumDisplaySettingsEx` reports them). Empty when unknown.
    pub modes: Vec<Mode>,
    pub color: ColorState,
    /// Raw EDID as read from the registry.
    pub edid_raw: Option<Vec<u8>>,
    pub edid: Option<Edid>,
}

impl Monitor {
    /// The number of the display whose picture this one shows: its source's, for a
    /// duplicate, else its own.
    pub fn shown_number(&self) -> u32 {
        self.mirror_of.unwrap_or(self.number)
    }

    /// How the monitor is connected (see [`link`]).
    pub fn link(&self) -> Link {
        link(self.output, self.edid.as_ref(), self.via_usb.as_deref())
    }

    /// Short brand name: "Dell".
    pub fn brand(&self) -> String {
        if crate::projector::may_be_epson(self) {
            return "Epson".into();
        }
        vendors::short_name(&self.key.pnp_id).map_or_else(|| self.key.pnp_id.clone(), str::to_owned)
    }

    /// Full manufacturer: "Dell Inc. (DEL)".
    pub fn manufacturer(&self) -> String {
        if crate::projector::may_be_epson(self) {
            return format!("Seiko Epson ({})", self.key.pnp_id);
        }
        match vendors::long_name(&self.key.pnp_id) {
            Some(name) => format!("{name} ({})", self.key.pnp_id),
            None => self.key.pnp_id.clone(),
        }
    }

    /// The name the monitor gives itself: EDID name, else CCD friendly name, else the
    /// product code.
    pub fn full_model(&self) -> String {
        self.edid
            .as_ref()
            .and_then(|e| e.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| Some(self.friendly_name.clone()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| format!("{} {:04X}", self.key.pnp_id, self.key.product))
    }

    /// Model without the brand prefix: "DELL U2723QE" → "U2723QE".
    pub fn model(&self) -> String {
        let full = self.full_model();
        let brand = self.brand();
        let mut candidates = vec![brand.as_str(), self.key.pnp_id.as_str()];
        if let Some(long) = vendors::long_name(&self.key.pnp_id) {
            candidates.push(long);
        }
        for prefix in candidates {
            // `get` because a localised friendly name may not break at `prefix.len()`.
            if full.len() > prefix.len() + 1
                && full
                    .get(..prefix.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
                && full.as_bytes()[prefix.len()] == b' '
            {
                return full[prefix.len() + 1..].trim().to_owned();
            }
        }
        full
    }

    /// Panel size in mm, in the panel's native (unrotated) orientation: the user's
    /// override, else EDID.
    pub fn native_size_mm(&self) -> Option<(f64, f64)> {
        self.size_override_mm.or_else(|| self.edid_size_mm())
    }

    /// The size EDID reports, ignoring any override (the placeholder in the inspector).
    pub fn edid_size_mm(&self) -> Option<(f64, f64)> {
        self.edid.as_ref().and_then(Edid::size_mm)
    }

    /// Size in mm as the monitor currently stands (swapped when rotated to portrait).
    pub fn size_mm(&self) -> Option<(f64, f64)> {
        self.native_size_mm().map(|(w, h)| {
            if self.rotation.is_portrait() {
                (h, w)
            } else {
                (w, h)
            }
        })
    }

    /// Screen diagonal in inches, from the physical size.
    pub fn diagonal_in(&self) -> Option<f64> {
        self.native_size_mm()
            .map(|(w, h)| (w * w + h * h).sqrt() / 25.4)
    }

    /// The panel's pixels per inch along the diagonal: from its native resolution (a 4K
    /// panel running at 1080p is still a 4K panel), else the active mode.
    pub fn ppi(&self) -> Option<f64> {
        let d = self.diagonal_in()?;
        let native = self.native_mode().unwrap_or(self.mode);
        let (w, h) = (f64::from(native.width), f64::from(native.height));
        Some((w * w + h * h).sqrt() / d)
    }

    /// Native mode: EDID preferred timing.
    pub fn native_mode(&self) -> Option<Mode> {
        self.edid.as_ref().and_then(|e| e.preferred).map(|t| Mode {
            width: t.width,
            height: t.height,
            refresh_mhz: t.refresh_mhz,
        })
    }

    /// Supported modes as they'd be with `rotation`, plus the active mode (its exact
    /// fractional rate replaces the whole-hertz one the driver lists).
    pub fn modes_for(&self, rotation: Rotation) -> Vec<Mode> {
        let swap = |m: Mode| Mode {
            width: m.height,
            height: m.width,
            ..m
        };
        let mut out: Vec<Mode> = self
            .modes
            .iter()
            .map(|&m| if rotation.is_portrait() { swap(m) } else { m })
            .collect();
        let current = if rotation.is_portrait() == self.rotation.is_portrait() {
            self.mode
        } else {
            swap(self.mode)
        };
        out.retain(|m| {
            !(m.width == current.width
                && m.height == current.height
                && same_rate(m.refresh_mhz, current.refresh_mhz))
        });
        out.push(current);
        out.sort_by(|a, b| {
            (
                u64::from(b.width) * u64::from(b.height),
                b.width,
                b.refresh_mhz,
            )
                .cmp(&(
                    u64::from(a.width) * u64::from(a.height),
                    a.width,
                    a.refresh_mhz,
                ))
        });
        out.dedup();
        out
    }

    /// Distinct resolutions for `rotation`, largest first.
    pub fn resolutions(&self, rotation: Rotation) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for m in self.modes_for(rotation) {
            if !out.contains(&(m.width, m.height)) {
                out.push((m.width, m.height));
            }
        }
        out
    }

    /// Refresh rates (mHz) offered at a resolution, highest first.
    pub fn refresh_rates(&self, rotation: Rotation, width: u32, height: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self
            .modes_for(rotation)
            .into_iter()
            .filter(|m| m.width == width && m.height == height)
            .map(|m| m.refresh_mhz)
            .collect();
        out.sort_unstable_by(|a, b| b.cmp(a));
        out.dedup();
        out
    }

    /// Whether `(width, height)` is the panel's native resolution with `rotation`.
    pub fn is_native(&self, rotation: Rotation, width: u32, height: u32) -> bool {
        self.native_mode().is_some_and(|n| {
            let (w, h) = if rotation.is_portrait() {
                (n.height, n.width)
            } else {
                (n.width, n.height)
            };
            (w, h) == (width, height)
        })
    }

    /// Search query for the spec link: brand + model + "specifications".
    pub fn spec_search_url(&self) -> String {
        let q = format!("{} {} specifications", self.brand(), self.model());
        let encoded: String = q
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                b' ' => "+".to_owned(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        format!("https://duckduckgo.com/?q={encoded}")
    }
}

/// Whether two refresh rates (mHz) name the same mode.
///
/// Windows reports exact rates (143 981 mHz); the driver's mode list has whole hertz,
/// floored for the NTSC-style rates (59.94 Hz is listed as 59, and is a different mode
/// from 60) and otherwise the nearest (143.98 Hz is listed as 144). So rates are the same
/// if their whole hertz are, or if they're within 0.1 Hz and neither is an NTSC rate.
pub fn same_rate(a_mhz: u32, b_mhz: u32) -> bool {
    a_mhz / 1000 == b_mhz / 1000
        || (a_mhz.abs_diff(b_mhz) < 100 && !is_ntsc_rate(a_mhz) && !is_ntsc_rate(b_mhz))
}

/// The exact refresh rate (numerator, denominator in Hz) to ask Windows for.
///
/// `staged_mhz` is what the user picked, often a whole-hertz rate from the driver's list
/// (59 000 for 59.94 Hz). `current` is the target's rate now: kept when it's the same, so
/// an unchanged rate is never disturbed. Otherwise the display's own exact rates
/// (`exact`, from its mode list) are searched for the nearest one that is the same rate.
/// `None` when none is: the caller falls back to `staged_mhz` / 1000.
pub fn pick_rate(
    staged_mhz: u32,
    current: Option<(u32, u32)>,
    exact: &[(u32, u32)],
) -> Option<(u32, u32)> {
    let mhz = |(n, d): (u32, u32)| {
        (d > 0).then(|| u32::try_from(u64::from(n) * 1000 / u64::from(d)).unwrap_or(u32::MAX))
    };
    if let Some(c) = current
        && mhz(c).is_some_and(|m| same_rate(m, staged_mhz))
    {
        return Some(c);
    }
    exact
        .iter()
        .filter_map(|&r| Some((r, mhz(r)?)))
        .filter(|&(_, m)| same_rate(m, staged_mhz))
        .min_by_key(|&(_, m)| m.abs_diff(staged_mhz))
        .map(|(r, _)| r)
}

/// A rate of N × 1000/1001 Hz (23.976, 29.97, 59.94, 119.88…), within 5 mHz.
fn is_ntsc_rate(mhz: u32) -> bool {
    let n = (u64::from(mhz) * 1001 + 500_000) / 1_000_000;
    n > 0 && (n * 1_000_000 / 1001).abs_diff(u64::from(mhz)) <= 5
}

/// Marks clone groups (paths that share one source).
///
/// The first target of a group is the source; the others get `mirror_of` = its number.
/// Cloned targets share the source's GDI name and so its number; each mirror gets the next
/// unused number instead, so every badge is distinct (Windows' own Settings numbering isn't
/// available through CCD). Expects `monitors` sorted by number, then target id.
pub fn assign_mirrors(monitors: &mut [Monitor]) {
    let mut used: Vec<u32> = Vec::new();
    let mut sources: Vec<((i64, u32), u32)> = Vec::new();
    let mut pending = Vec::new();
    for (i, m) in monitors.iter_mut().enumerate() {
        let group = (m.target.adapter_luid, m.target.source_id);
        match sources.iter().find(|(g, _)| *g == group) {
            Some(&(_, source_number)) => {
                m.mirror_of = Some(source_number);
                // Clones share the source's position, so a mirror of the primary
                // display would otherwise claim to be primary too.
                m.primary = false;
                pending.push(i);
            }
            None => {
                m.mirror_of = None;
                sources.push((group, m.number));
                used.push(m.number);
            }
        }
    }
    for i in pending {
        let mut n = monitors[i].number;
        while used.contains(&n) {
            n += 1;
        }
        used.push(n);
        monitors[i].number = n;
    }
}

/// Reduces `w:h` to a common aspect ratio label: 16:9, 16:10, 21:9, 32:9, 4:3, 5:4, 3:2.
pub fn aspect_label(w: u32, h: u32) -> String {
    if w == 0 || h == 0 {
        return String::new();
    }
    let (long, short, portrait) = if w >= h { (w, h, false) } else { (h, w, true) };
    let r = f64::from(long) / f64::from(short);
    const KNOWN: &[(f64, u32, u32)] = &[
        (16.0 / 9.0, 16, 9),
        (16.0 / 10.0, 16, 10),
        (64.0 / 27.0, 21, 9),
        (43.0 / 18.0, 21, 9),
        (12.0 / 5.0, 21, 9),
        (32.0 / 9.0, 32, 9),
        (4.0 / 3.0, 4, 3),
        (5.0 / 4.0, 5, 4),
        (3.0 / 2.0, 3, 2),
        (1.0, 1, 1),
    ];
    let best = KNOWN
        .iter()
        .min_by(|a, b| (a.0 - r).abs().total_cmp(&(b.0 - r).abs()))
        .expect("non-empty");
    let (a, b) = if (best.0 - r).abs() / r < 0.02 {
        (best.1, best.2)
    } else {
        let g = gcd(long, short);
        (long / g, short / g)
    };
    if portrait {
        format!("{b}:{a}")
    } else {
        format!("{a}:{b}")
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_mode_falls_back_to_the_nearest_the_screen_offers() {
        let mode = |width, height, hz: u32| Mode {
            width,
            height,
            refresh_mhz: hz * 1000,
        };
        let modes = [
            mode(3840, 2160, 60),
            mode(3840, 2160, 30),
            mode(2560, 1440, 60),
            mode(1920, 1080, 60),
            mode(1920, 1080, 144),
            mode(1280, 1024, 75),
        ];
        assert_eq!(
            nearest_mode(mode(1920, 1080, 144), &modes),
            Some(mode(1920, 1080, 144))
        );
        assert_eq!(
            nearest_mode(mode(1920, 1080, 120), &modes),
            Some(mode(1920, 1080, 144))
        );
        assert_eq!(
            nearest_mode(mode(3200, 1800, 60), &modes),
            Some(mode(2560, 1440, 60)),
            "the nearest 16:9"
        );
        assert_eq!(
            nearest_mode(mode(1080, 1920, 60), &modes),
            Some(mode(1080, 1920, 60)),
            "turned: in the orientation asked for"
        );
        assert_eq!(
            nearest_mode(mode(1280, 800, 60), &modes),
            Some(mode(1280, 1024, 75)),
            "no 16:10: the nearest in size"
        );
        assert_eq!(nearest_mode(mode(1920, 1080, 60), &[]), None);
    }

    #[test]
    fn a_monitor_is_followed_by_identity_not_number() {
        let demo = crate::demo::monitors();
        let mut a = demo[0].clone();
        a.key = MonitorKey::new("DEL", 0xA1D2, None, Some("7F2K3J3".into()), "port-a");
        a.gdi_name = "DISPLAY1".into();
        a.number = 1;
        let mut other = demo[1].clone();
        other.number = 2;
        // Renumbered: the same key, another number.
        let mut a2 = a.clone();
        a2.number = 2;
        other.number = 1;
        let both = [other.clone(), a2];
        assert_eq!(follow(&a, &both).map(|m| m.number), Some(2));
        // An identical monitor arrived: both keys gained their port.
        let mut twin = a.clone();
        twin.key.device_path = Some("port-b".into());
        twin.gdi_name = "DISPLAY2".into();
        twin.rect.x += 5000;
        let mut a3 = a.clone();
        a3.key.device_path = Some("port-a".into());
        a3.number = 3;
        let twins = [twin, a3];
        assert_eq!(follow(&a, &twins).map(|m| m.number), Some(3));
        assert!(follow(&a, &[other]).is_none(), "gone");
    }

    #[test]
    fn intersections_are_the_shared_area() {
        let a = IRect::new(0, 0, 100, 50);
        assert_eq!(
            a.intersect(&IRect::new(80, 20, 50, 50)),
            Some(IRect::new(80, 20, 20, 30))
        );
        assert_eq!(a.intersect(&a), Some(a));
        assert_eq!(a.intersect(&IRect::new(100, 0, 10, 10)), None, "touching");
    }

    #[test]
    fn link_tells_docks_and_adapters() {
        use crate::edid::Interface;
        let hdmi_input = Edid {
            interface: Some(Interface::HdmiA),
            ..Edid::default()
        };
        let dp_input = Edid {
            interface: Some(Interface::DisplayPort),
            ..Edid::default()
        };
        let hdmi_13 = Edid {
            hdmi: true,
            ..Edid::default()
        };
        let dp = OutputTech::DisplayPort;
        assert_eq!(link(dp, Some(&dp_input), None), Link::Direct);
        assert_eq!(link(OutputTech::Hdmi, Some(&hdmi_13), None), Link::Direct);
        // No EDID, or one that doesn't say: nothing to compare.
        assert_eq!(link(dp, None, None), Link::Direct);
        assert_eq!(link(dp, Some(&Edid::default()), None), Link::Direct);
        let dongle = Link::Converter {
            from: dp,
            to: OutputTech::Hdmi,
        };
        assert_eq!(link(dp, Some(&hdmi_input), None), dongle);
        assert_eq!(link(dp, Some(&hdmi_13), None), dongle);
        // USB-C to HDMI says more than "USB-C".
        assert_eq!(
            link(OutputTech::DisplayPortUsb, Some(&hdmi_input), None),
            Link::Converter {
                from: OutputTech::DisplayPortUsb,
                to: OutputTech::Hdmi
            }
        );
        assert_eq!(
            link(OutputTech::DisplayPortUsb, Some(&dp_input), None),
            Link::UsbTunnel
        );
        assert_eq!(
            link(OutputTech::Indirect, Some(&hdmi_input), Some("Dock")),
            Link::UsbGraphics {
                device: Some("Dock".into())
            }
        );
        assert_eq!(
            link(OutputTech::Indirect, None, Some("")),
            Link::UsbGraphics { device: None }
        );
        // A virtual display: indirect, but not on USB.
        assert_eq!(link(OutputTech::Indirect, None, None), Link::Direct);
        // Built-in panels and wireless displays aren't compared.
        assert_eq!(
            link(OutputTech::DisplayPortEmbedded, Some(&hdmi_input), None),
            Link::Direct
        );
        let vague_14 = Edid {
            version: (1, 4),
            hdmi: true,
            ..Edid::default()
        };
        assert_eq!(link(dp, Some(&vague_14), None), Link::Direct);
        assert!(!Link::Direct.is_indirect() && Link::UsbTunnel.is_indirect());
    }

    #[test]
    fn hz_formatting() {
        assert_eq!(format_hz(60_000), "60 Hz");
        assert_eq!(format_hz(59_996), "60 Hz");
        assert_eq!(format_hz(59_940), "59.94 Hz");
        assert_eq!(format_hz(143_912), "143.91 Hz");
    }

    #[test]
    fn aspect_labels() {
        assert_eq!(aspect_label(3840, 2160), "16:9");
        assert_eq!(aspect_label(1920, 1200), "16:10");
        assert_eq!(aspect_label(3440, 1440), "21:9");
        assert_eq!(aspect_label(2560, 1080), "21:9");
        assert_eq!(aspect_label(5120, 1440), "32:9");
        assert_eq!(aspect_label(1080, 1920), "9:16");
        assert_eq!(aspect_label(1280, 1024), "5:4");
        assert_eq!(aspect_label(2256, 1504), "3:2");
    }

    fn bare(number: u32, source_id: u32, target_id: u32) -> Monitor {
        Monitor {
            key: MonitorKey::new("DEL", 1, Some(target_id), None, ""),
            number,
            gdi_name: String::new(),
            target: TargetRef {
                adapter_luid: 5,
                target_id,
                source_id,
            },
            friendly_name: String::new(),
            device_path: String::new(),
            container_id: None,
            adapter_name: None,
            output: OutputTech::Hdmi,
            via_usb: None,
            rect: IRect::default(),
            primary: false,
            rotation: Rotation::Landscape,
            mode: Mode::default(),
            scale_pct: None,
            scale_options: Vec::new(),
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
    fn model_of_a_localised_name_doesnt_panic() {
        let mut m = bare(1, 0, 10);
        // "Generic PnP Monitor" in Chinese: "DEL"/"Dell" end mid-character.
        m.friendly_name = "通用即插即用监视器".into();
        assert_eq!(m.model(), "通用即插即用监视器");
        m.friendly_name = "DELL U2723QE".into();
        assert_eq!(m.model(), "U2723QE");
    }

    #[test]
    fn mode_lists() {
        let mut m = bare(1, 0, 10);
        let mode = |width, height, hz: u32| Mode {
            width,
            height,
            refresh_mhz: hz * 1000,
        };
        m.modes = vec![
            mode(1920, 1080, 60),
            mode(1920, 1080, 144),
            mode(2560, 1440, 59),
            mode(2560, 1440, 144),
        ];
        m.mode = Mode {
            width: 2560,
            height: 1440,
            refresh_mhz: 59_940,
        };
        assert_eq!(
            m.resolutions(Rotation::Landscape),
            vec![(2560, 1440), (1920, 1080)]
        );
        assert_eq!(
            m.refresh_rates(Rotation::Landscape, 2560, 1440),
            vec![144_000, 59_940]
        );
        assert_eq!(
            m.resolutions(Rotation::Portrait),
            vec![(1440, 2560), (1080, 1920)]
        );
        m.rotation = Rotation::Portrait;
        m.mode = Mode {
            width: 1440,
            height: 2560,
            refresh_mhz: 59_940,
        };
        assert_eq!(
            m.refresh_rates(Rotation::Landscape, 2560, 1440),
            vec![144_000, 59_940]
        );
    }

    #[test]
    fn mirrors_get_their_own_numbers() {
        // Displays 1 and 2 extended; a third target clones source 0 (display 1).
        let mut ms = vec![bare(1, 0, 10), bare(1, 0, 12), bare(2, 1, 11)];
        ms[0].primary = true;
        ms[1].primary = true;
        assign_mirrors(&mut ms);
        assert!(ms[0].primary && !ms[1].primary);
        assert_eq!(ms[0].mirror_of, None);
        assert_eq!((ms[1].number, ms[1].mirror_of), (3, Some(1)));
        assert_eq!(ms[2].mirror_of, None);
        assert_eq!(ms[2].number, 2);
    }

    #[test]
    fn key_ids() {
        assert_eq!(
            MonitorKey::new("DEL", 0xA1D2, None, Some("7F2K3J3".into()), "").id(),
            "DEL-A1D2-7F2K3J3"
        );
        assert_eq!(
            MonitorKey::new("GSM", 1, Some(0x1234), None, "").id(),
            "GSM-0001-00001234"
        );
        assert_eq!(
            MonitorKey::new("AUS", 2, None, None, r"\\?\DISPLAY#X").id(),
            "AUS-0002-____display_x"
        );
    }

    #[test]
    fn identical_serials_are_told_apart_by_port() {
        let mut ms = vec![bare(1, 0, 10), bare(2, 1, 11), bare(3, 2, 12)];
        for (m, path) in ms.iter_mut().zip([r"\\?\A#1", r"\\?\A#2", r"\\?\B#1"]) {
            m.key = MonitorKey::new("DEL", 1, Some(0x0101_0101), None, path);
            m.device_path = path.to_owned();
        }
        ms[2].key.product = 2;
        disambiguate_keys(&mut ms);
        assert_ne!(ms[0].key, ms[1].key);
        assert_ne!(ms[0].key.id(), ms[1].key.id());
        assert!(ms[0].key.same_serial(&ms[1].key), "still the same serial");
        assert_eq!(
            ms[2].key.device_path, None,
            "a different model isn't touched"
        );
        assert_eq!(ms[2].key.id(), "DEL-0002-01010101");
    }

    #[test]
    fn a_shared_serial_stays_told_apart_when_alone() {
        let mut both = vec![bare(1, 0, 10), bare(2, 1, 11)];
        for (m, path) in both.iter_mut().zip(["a#1", "a#2"]) {
            m.key = MonitorKey::new("DEL", 1, Some(7), None, path);
            m.device_path = path.to_owned();
        }
        disambiguate_keys(&mut both);
        let mut shared = std::collections::BTreeSet::new();
        remember_shared_serials(&mut both, &mut shared);
        assert_eq!(shared.len(), 1);
        // Later only the first is connected: same key and id as with its twin.
        let mut alone = vec![bare(1, 0, 10)];
        alone[0].key = MonitorKey::new("DEL", 1, Some(7), None, "a#1");
        alone[0].device_path = "a#1".into();
        disambiguate_keys(&mut alone);
        remember_shared_serials(&mut alone, &mut shared);
        assert_eq!(alone[0].key, both[0].key);
        assert_eq!(alone[0].key.id(), both[0].key.id());
        // A monitor that never shared its serial is left alone.
        let mut other = vec![bare(3, 2, 12)];
        remember_shared_serials(&mut other, &mut shared);
        assert_eq!(other[0].key.device_path, None);
    }

    #[test]
    fn scales_offered_at_another_resolution() {
        let mode = |w, h| Mode {
            width: w,
            height: h,
            refresh_mhz: 60_000,
        };
        let now = [100, 125, 150, 175, 200, 225, 250, 300, 350];
        let uhd = mode(3840, 2160);
        // Same size: what Windows says now.
        assert_eq!(scale_options_for(uhd, uhd, &now), now.to_vec());
        assert_eq!(
            scale_options_for(mode(1920, 1080), uhd, &now),
            vec![100, 125, 150, 175]
        );
        assert_eq!(
            scale_options_for(mode(1366, 768), uhd, &now),
            vec![100, 125]
        );
        assert_eq!(
            *scale_options_for(mode(2560, 1440), uhd, &now)
                .last()
                .unwrap(),
            225
        );
        // Portrait counts the same.
        assert_eq!(
            scale_options_for(mode(1080, 1920), uhd, &now),
            vec![100, 125, 150, 175]
        );
        // A custom scale: no choice at any size.
        assert!(scale_options_for(mode(1920, 1080), uhd, &[]).is_empty());
    }

    #[test]
    fn scale_from_the_range_alone() {
        // 4K at 27": recommended 150 % (two steps up from 100 %), now at 125 %.
        let r = ScaleRange {
            min_rel: -2,
            cur_rel: -1,
            max_rel: 4,
        };
        assert_eq!(scale_in_range(r), Some(125));
        assert_eq!(scale_relative(175, scale_in_range(r).unwrap(), r), Some(1));
        let odd = ScaleRange {
            min_rel: 2,
            cur_rel: 0,
            max_rel: 3,
        };
        assert_eq!(scale_in_range(odd), None);
    }

    #[test]
    fn scale_steps_relative_to_the_recommended_one() {
        // At 150 %, which is the recommended one; Windows allows 100 % to 175 %.
        let r = ScaleRange {
            min_rel: -2,
            cur_rel: 0,
            max_rel: 1,
        };
        assert_eq!(scale_options(150, r), vec![100, 125, 150, 175]);
        assert_eq!(scale_relative(100, 150, r), Some(-2));
        assert_eq!(scale_relative(175, 150, r), Some(1));
        assert_eq!(scale_relative(200, 150, r), None, "beyond the range");
        assert_eq!(scale_relative(130, 150, r), None, "not a step");
        // At 125 % with 150 % recommended.
        let r = ScaleRange {
            min_rel: -2,
            cur_rel: -1,
            max_rel: 2,
        };
        assert_eq!(scale_options(125, r), vec![100, 125, 150, 175, 200]);
        assert_eq!(scale_relative(150, 125, r), Some(0));
        // A custom scale: no options.
        assert!(scale_options(110, r).is_empty());
    }

    #[test]
    fn same_serial_needs_a_serial() {
        let a = MonitorKey::new("DEL", 1, None, None, "p1");
        let b = MonitorKey::new("DEL", 1, None, None, "p1");
        assert!(!a.same_serial(&b));
        let c = MonitorKey::new("DEL", 1, None, Some("X".into()), "");
        let d = MonitorKey::new("DEL", 2, None, Some("X".into()), "");
        assert!(c.same_serial(&c.clone()));
        assert!(!c.same_serial(&d), "another model");
    }

    #[test]
    fn key_keeps_path_only_without_serial() {
        let k = MonitorKey::new("DEL", 0xA1D2, Some(7), None, r"\\?\DISPLAY#DEL41B5");
        assert_eq!(k.device_path, None);
        let k = MonitorKey::new("DEL", 0xA1D2, None, None, r"\\?\DISPLAY#DEL41B5");
        assert_eq!(k.device_path.as_deref(), Some(r"\\?\display#del41b5"));
    }

    #[test]
    fn rates_that_name_the_same_mode() {
        assert!(
            same_rate(143_981, 144_000),
            "the driver lists 143.98 Hz as 144"
        );
        assert!(same_rate(59_940, 59_000), "and 59.94 Hz as 59");
        assert!(
            !same_rate(59_940, 60_000),
            "59.94 and 60 Hz are different modes"
        );
        assert!(!same_rate(23_976, 24_000));
        assert!(!same_rate(119_880, 120_000));
        assert!(same_rate(59_997, 60_000), "jitter on a 60 Hz mode");
        assert!(same_rate(60_001, 60_000));
        assert!(!same_rate(75_000, 60_000));
    }

    #[test]
    fn a_59_94_monitor_can_still_pick_60() {
        let mut m = bare(1, 0, 10);
        m.mode = Mode {
            width: 1920,
            height: 1080,
            refresh_mhz: 59_940,
        };
        m.modes = [60_000, 59_000]
            .into_iter()
            .map(|r| Mode {
                refresh_mhz: r,
                ..m.mode
            })
            .collect();
        let rates = m.refresh_rates(Rotation::Landscape, 1920, 1080);
        assert!(rates.contains(&60_000), "{rates:?}");
        assert!(
            rates.contains(&59_940) && !rates.contains(&59_000),
            "{rates:?}"
        );
    }

    #[test]
    fn picking_the_exact_rate_to_apply() {
        let ntsc = (60_000, 1001);
        let sixty = (60, 1);
        let exact = [sixty, ntsc, (144_000, 1001), (143_981, 1000)];
        // The listed 59 Hz is 59.94; the listed 60 is 60.
        assert_eq!(pick_rate(59_000, None, &exact), Some(ntsc));
        assert_eq!(pick_rate(60_000, None, &exact), Some(sixty));
        // Listed 144 Hz is the 143.981 Hz mode, not 143.856 (NTSC 144).
        assert_eq!(pick_rate(144_000, None, &exact), Some((143_981, 1000)));
        // An unchanged rate keeps Windows' own fraction.
        assert_eq!(
            pick_rate(59_940, Some((59_940_059, 1_000_000)), &exact),
            Some((59_940_059, 1_000_000))
        );
        // Nothing matching: the caller falls back.
        assert_eq!(pick_rate(75_000, Some(sixty), &exact), None);
        assert_eq!(pick_rate(60_000, Some((0, 0)), &[]), None);
    }
}
