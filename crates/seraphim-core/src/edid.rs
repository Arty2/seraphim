//! EDID decoding (PLAN.md §2): the base block, plus the CTA-861 extension's HDR static
//! metadata, colorimetry and HDMI Forum VRR range. Only what the Specs tab shows.
//!
//! Parsing is lenient: a bad checksum is reported, not fatal, because some monitors ship
//! with broken EDIDs and still show useful data.

use crate::model::Chromaticity;

const HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];
const BLOCK: usize = 128;

/// Why bytes aren't an EDID.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EdidError {
    #[error("EDID is {0} bytes; needs at least 128")]
    TooShort(usize),
    #[error("missing EDID header")]
    BadHeader,
}

/// What an EDID says about a monitor (base block and the extensions read).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edid {
    /// PNP id, e.g. `DEL`.
    pub manufacturer: String,
    pub product_code: u16,
    /// Numeric serial; `None` when zero.
    pub serial: Option<u32>,
    pub week: Option<u8>,
    pub year: Option<u16>,
    /// The year is a model year, not a manufacture date.
    pub is_model_year: bool,
    pub version: (u8, u8),
    pub digital: bool,
    /// Panel bit depth (EDID 1.4 digital input).
    pub bit_depth: Option<u8>,
    pub interface: Option<Interface>,
    /// Base block screen size, cm.
    pub size_cm: Option<(u8, u8)>,
    /// Image size from the preferred detailed timing, mm (more precise).
    pub image_size_mm: Option<(u16, u16)>,
    pub gamma: Option<f32>,
    pub chromaticity: Chromaticity,
    /// Display name descriptor (0xFC).
    pub name: Option<String>,
    /// Serial number string descriptor (0xFF).
    pub serial_str: Option<String>,
    pub preferred: Option<Timing>,
    pub range: Option<RangeLimits>,
    pub extension_count: u8,
    pub has_cta: bool,
    /// Whether the display takes audio (CTA-861 "basic audio" or an audio data block):
    /// `Some(false)` when its CTA extension says neither, `None` without one.
    pub audio: Option<bool>,
    pub has_displayid: bool,
    pub hdr: Option<HdrMetadata>,
    pub colorimetry: Colorimetry,
    /// Variable refresh range, Hz, from the HDMI Forum VSDB.
    pub vrr_hz: Option<(u16, u16)>,
    /// The CTA extension has an HDMI vendor block: this EDID is an HDMI input's.
    pub hdmi: bool,
    pub checksum_ok: bool,
}

/// The digital interface the base block declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interface {
    Dvi,
    HdmiA,
    HdmiB,
    Mddi,
    DisplayPort,
}

/// A video timing: size and refresh rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
    pub interlaced: bool,
}

/// The monitor's range limits descriptor (refresh and pixel clock bounds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeLimits {
    pub min_v_hz: u16,
    pub max_v_hz: u16,
    pub min_h_khz: u16,
    pub max_h_khz: u16,
    /// Max pixel clock, MHz (0 if not given).
    pub max_pixel_clock_mhz: u16,
}

/// CTA-861 HDR static metadata data block.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HdrMetadata {
    pub eotf_sdr: bool,
    pub eotf_hdr: bool,
    /// SMPTE ST 2084 (HDR10).
    pub eotf_pq: bool,
    pub eotf_hlg: bool,
    pub max_nits: Option<f32>,
    pub max_frame_avg_nits: Option<f32>,
    pub min_nits: Option<f32>,
}

/// Wide colour spaces the CTA-861 colorimetry block declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Colorimetry {
    pub bt2020_rgb: bool,
    pub bt2020_ycc: bool,
    pub dci_p3: bool,
}

impl Edid {
    /// Panel size in mm: the detailed timing's image size when plausible, else the base
    /// block's cm. `None` for projectors and TVs that leave both blank.
    pub fn size_mm(&self) -> Option<(f64, f64)> {
        let from_dtd = self
            .image_size_mm
            .filter(|&(w, h)| w >= 10 && h >= 10)
            .map(|(w, h)| (f64::from(w), f64::from(h)));
        let from_cm = self
            .size_cm
            .map(|(w, h)| (f64::from(w) * 10.0, f64::from(h) * 10.0));
        match (from_dtd, from_cm) {
            // Some EDIDs put an aspect ratio (16 × 9 mm) or a stale value in the DTD;
            // trust it only when it agrees with the cm size within 10 %.
            (Some(d), Some(c))
                if (d.0 - c.0).abs() / c.0 < 0.1 && (d.1 - c.1).abs() / c.1 < 0.1 =>
            {
                Some(d)
            }
            (Some(_), Some(c)) => Some(c),
            (d, c) => d.or(c),
        }
    }
}

/// Decodes an EDID: the base block and any CTA-861 and DisplayID extensions.
///
/// Damaged extensions are skipped rather than failing the whole EDID.
///
/// # Errors
/// [`EdidError`] when there's no full base block or it lacks the EDID header.
pub fn parse(bytes: &[u8]) -> Result<Edid, EdidError> {
    if bytes.len() < BLOCK {
        return Err(EdidError::TooShort(bytes.len()));
    }
    if bytes[..8] != HEADER {
        return Err(EdidError::BadHeader);
    }
    let b = &bytes[..BLOCK];
    let mut e = Edid {
        checksum_ok: checksum(b),
        manufacturer: pnp_id(u16::from_be_bytes([b[8], b[9]])),
        product_code: u16::from_le_bytes([b[10], b[11]]),
        serial: Some(u32::from_le_bytes([b[12], b[13], b[14], b[15]])).filter(|&s| s != 0),
        version: (b[18], b[19]),
        digital: b[20] & 0x80 != 0,
        extension_count: b[126],
        ..Default::default()
    };

    match b[16] {
        0 => {}
        0xFF => e.is_model_year = true,
        w @ 1..=54 => e.week = Some(w),
        _ => {}
    }
    if b[17] != 0 {
        e.year = Some(1990 + u16::from(b[17]));
    }

    if e.digital && e.version >= (1, 4) {
        e.bit_depth = match (b[20] >> 4) & 0x07 {
            1 => Some(6),
            2 => Some(8),
            3 => Some(10),
            4 => Some(12),
            5 => Some(14),
            6 => Some(16),
            _ => None,
        };
        e.interface = match b[20] & 0x0F {
            1 => Some(Interface::Dvi),
            2 => Some(Interface::HdmiA),
            3 => Some(Interface::HdmiB),
            4 => Some(Interface::Mddi),
            5 => Some(Interface::DisplayPort),
            _ => None,
        };
    }
    if b[21] != 0 && b[22] != 0 {
        e.size_cm = Some((b[21], b[22]));
    }
    if b[23] != 0xFF {
        e.gamma = Some((f32::from(b[23]) + 100.0) / 100.0);
    }
    e.chromaticity = chromaticity(b);

    for (i, d) in b[54..126].chunks_exact(18).enumerate() {
        if d[0] != 0 || d[1] != 0 {
            let t = detailed_timing(d);
            // The first detailed timing is the preferred (native) mode.
            if i == 0 {
                e.preferred = t.map(|(t, _)| t);
                e.image_size_mm = t.and_then(|(_, size)| size);
            }
            continue;
        }
        match d[3] {
            0xFC => e.name = Some(descriptor_text(d)),
            0xFF => e.serial_str = Some(descriptor_text(d)).filter(|s| !s.is_empty()),
            0xFD => e.range = Some(range_limits(d)),
            _ => {}
        }
    }

    for ext in bytes[BLOCK..]
        .chunks_exact(BLOCK)
        .take(usize::from(e.extension_count))
    {
        match ext[0] {
            0x02 => {
                e.has_cta = true;
                parse_cta(ext, &mut e);
            }
            0x70 => e.has_displayid = true,
            _ => {}
        }
    }
    Ok(e)
}

fn checksum(block: &[u8]) -> bool {
    block.iter().fold(0u8, |a, &x| a.wrapping_add(x)) == 0
}

/// Three 5-bit letters, 'A' = 1.
fn pnp_id(v: u16) -> String {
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

fn chromaticity(b: &[u8]) -> Chromaticity {
    let (lo1, lo2) = (b[25], b[26]);
    let v = |hi: u8, lo: u8| f32::from(u16::from(hi) << 2 | u16::from(lo & 0x03)) / 1024.0;
    Chromaticity {
        red: (v(b[27], lo1 >> 6), v(b[28], lo1 >> 4)),
        green: (v(b[29], lo1 >> 2), v(b[30], lo1)),
        blue: (v(b[31], lo2 >> 6), v(b[32], lo2 >> 4)),
        white: (v(b[33], lo2 >> 2), v(b[34], lo2)),
    }
}

/// An 18-byte detailed timing descriptor → timing and image size (mm).
fn detailed_timing(d: &[u8]) -> Option<(Timing, Option<(u16, u16)>)> {
    let clock_hz = u64::from(u16::from_le_bytes([d[0], d[1]])) * 10_000;
    let h_active = u32::from(d[2]) | u32::from(d[4] & 0xF0) << 4;
    let h_blank = u32::from(d[3]) | u32::from(d[4] & 0x0F) << 8;
    let v_active = u32::from(d[5]) | u32::from(d[7] & 0xF0) << 4;
    let v_blank = u32::from(d[6]) | u32::from(d[7] & 0x0F) << 8;
    let h_mm = u16::from(d[12]) | u16::from(d[14] & 0xF0) << 4;
    let v_mm = u16::from(d[13]) | u16::from(d[14] & 0x0F) << 8;
    let interlaced = d[17] & 0x80 != 0;
    let total = u64::from(h_active + h_blank) * u64::from(v_active + v_blank);
    if h_active == 0 || v_active == 0 || total == 0 {
        return None;
    }
    let refresh_mhz = (clock_hz * 1000 + total / 2) / total;
    let timing = Timing {
        width: h_active,
        // Interlaced timings give the field height.
        height: if interlaced { v_active * 2 } else { v_active },
        refresh_mhz: u32::try_from(refresh_mhz).unwrap_or(0),
        interlaced,
    };
    Some((timing, (h_mm != 0 && v_mm != 0).then_some((h_mm, v_mm))))
}

/// Text descriptor: up to 13 bytes, ended by 0x0A, padded with spaces.
fn descriptor_text(d: &[u8]) -> String {
    let raw = &d[5..18];
    let end = raw.iter().position(|&c| c == 0x0A).unwrap_or(raw.len());
    raw[..end]
        .iter()
        .map(|&c| {
            if c.is_ascii_graphic() || c == b' ' {
                char::from(c)
            } else {
                '?'
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn range_limits(d: &[u8]) -> RangeLimits {
    // EDID 1.4 offsets: byte 4 bits 1–0 add 255 to the vertical limits, bits 3–2 to the
    // horizontal ones (x1 = max only, x1x1 = both).
    let flags = d[4];
    let off = |add: bool| if add { 255u16 } else { 0 };
    let v_bits = flags & 0x03;
    let h_bits = (flags >> 2) & 0x03;
    RangeLimits {
        min_v_hz: u16::from(d[5]) + off(v_bits == 0x03),
        max_v_hz: u16::from(d[6]) + off(v_bits & 0x02 != 0),
        min_h_khz: u16::from(d[7]) + off(h_bits == 0x03),
        max_h_khz: u16::from(d[8]) + off(h_bits & 0x02 != 0),
        max_pixel_clock_mhz: u16::from(d[9]) * 10,
    }
}

/// CTA-861 extension: walks the data block collection.
fn parse_cta(ext: &[u8], e: &mut Edid) {
    let dtd_start = usize::from(ext[2]);
    if ext[1] < 3 || !(4..=127).contains(&dtd_start) {
        return;
    }
    // Byte 3 bit 6: basic audio support.
    let mut audio = ext[3] & 0x40 != 0;
    let mut i = 4;
    while i < dtd_start {
        let tag = ext[i] >> 5;
        let len = usize::from(ext[i] & 0x1F);
        let Some(payload) = ext.get(i + 1..i + 1 + len) else {
            break;
        };
        match tag {
            // An audio data block: the formats the display takes.
            1 if len >= 3 => audio = true,
            3 if len >= 3 => vendor_block(payload, e),
            7 if len >= 1 => match payload[0] {
                0x05 if len >= 2 => {
                    e.colorimetry.bt2020_rgb = payload[1] & 0x80 != 0;
                    e.colorimetry.bt2020_ycc = payload[1] & 0x40 != 0;
                    e.colorimetry.dci_p3 = payload.get(2).is_some_and(|b| b & 0x80 != 0);
                }
                0x06 if len >= 3 => e.hdr = Some(hdr_metadata(&payload[1..])),
                _ => {}
            },
            _ => {}
        }
        i += 1 + len;
    }
    e.audio = Some(audio);
}

/// IEEE OUIs of the HDMI vendor-specific data blocks (HDMI Licensing, HDMI Forum).
const HDMI_LLC_OUI: u32 = 0x000C03;
const HDMI_FORUM_OUI: u32 = 0xC45DD8;

fn vendor_block(p: &[u8], e: &mut Edid) {
    let oui = u32::from(p[0]) | u32::from(p[1]) << 8 | u32::from(p[2]) << 16;
    // HDMI Licensing (H14b VSDB) and HDMI Forum (HF-VSDB) blocks only appear on HDMI inputs.
    if oui == HDMI_LLC_OUI || oui == HDMI_FORUM_OUI {
        e.hdmi = true;
    }
    // HDMI Forum VSDB: block byte 9 holds VRRmin (bits 5–0) and VRRmax bits 9–8 (bits 7–6),
    // byte 10 VRRmax bits 7–0. Counting from the payload (after the header byte): 8 and 9.
    if oui == HDMI_FORUM_OUI && p.len() >= 10 {
        let min = u16::from(p[8] & 0x3F);
        let max = u16::from(p[8] >> 6) << 8 | u16::from(p[9]);
        if min > 0 && max > min {
            e.vrr_hz = Some((min, max));
        }
    }
}

fn hdr_metadata(p: &[u8]) -> HdrMetadata {
    let eotf = p[0];
    // p[1] is the static metadata descriptor bitmap; luminance codes follow.
    let max = p
        .get(2)
        .copied()
        .filter(|&c| c != 0)
        .map(|cv| 50.0 * 2f32.powf(f32::from(cv) / 32.0));
    let avg = p
        .get(3)
        .copied()
        .filter(|&c| c != 0)
        .map(|cv| 50.0 * 2f32.powf(f32::from(cv) / 32.0));
    let min = match (max, p.get(4)) {
        (Some(max), Some(&cv)) => Some(max * (f32::from(cv) / 255.0).powi(2) / 100.0),
        _ => None,
    };
    HdrMetadata {
        eotf_sdr: eotf & 0x01 != 0,
        eotf_hdr: eotf & 0x02 != 0,
        eotf_pq: eotf & 0x04 != 0,
        eotf_hlg: eotf & 0x08 != 0,
        max_nits: max,
        max_frame_avg_nits: avg,
        min_nits: min,
    }
}

/// EDID bytes as hex, 16 per line, for the Specs tab's raw view.
pub fn hex_dump(bytes: &[u8]) -> String {
    bytes
        .chunks(16)
        .map(|row| {
            row.iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
pub(crate) mod test_edid {
    //! Builds synthetic EDIDs with correct checksums.

    pub struct Builder {
        pub bytes: Vec<u8>,
    }

    impl Builder {
        /// A 27″ 3840×2160@60 DisplayPort monitor, EDID 1.4, 10-bit.
        pub fn dell() -> Self {
            let mut b = vec![0u8; 128];
            b[..8].copy_from_slice(&super::HEADER);
            // "DEL" = 4, 5, 12
            let id: u16 = (4 << 10) | (5 << 5) | 12;
            b[8..10].copy_from_slice(&id.to_be_bytes());
            b[10..12].copy_from_slice(&0xA1D2u16.to_le_bytes());
            b[12..16].copy_from_slice(&0x3337_334Cu32.to_le_bytes());
            b[16] = 14;
            b[17] = 33; // 2023
            b[18] = 1;
            b[19] = 4;
            b[20] = 0x80 | (3 << 4) | 5; // digital, 10-bit, DisplayPort
            b[21] = 60;
            b[22] = 34;
            b[23] = 120; // gamma 2.2
            // Chromaticity: sRGB-ish primaries (hi bits only).
            b[27..35].copy_from_slice(&[
                (0.64 * 1024.0 / 4.0) as u8,
                (0.33 * 1024.0 / 4.0) as u8,
                (0.30 * 1024.0 / 4.0) as u8,
                (0.60 * 1024.0 / 4.0) as u8,
                (0.15 * 1024.0 / 4.0) as u8,
                (0.06 * 1024.0 / 4.0) as u8,
                (0.3125 * 1024.0 / 4.0) as u8,
                (0.329 * 1024.0 / 4.0) as u8,
            ]);
            // DTD: 3840x2160 @ 60, CVT-RB: clock 533.25 MHz, h blank 160, v blank 62.
            let d = &mut b[54..72];
            let clock = 53325u16;
            d[0..2].copy_from_slice(&clock.to_le_bytes());
            d[2] = (3840 & 0xFF) as u8;
            d[3] = 160;
            d[4] = ((3840 >> 8) as u8) << 4;
            d[5] = (2160 & 0xFF) as u8;
            d[6] = 62;
            d[7] = ((2160 >> 8) as u8) << 4;
            d[12] = (597 & 0xFF) as u8;
            d[13] = (336 & 0xFF) as u8;
            d[14] = (((597 >> 8) as u8) << 4) | ((336 >> 8) as u8);
            // Range limits 24–60 Hz.
            let r = &mut b[72..90];
            r[3] = 0xFD;
            r[5] = 24;
            r[6] = 60;
            r[7] = 30;
            r[8] = 140;
            r[9] = 60;
            // Name.
            let n = &mut b[90..108];
            n[3] = 0xFC;
            n[5..18].copy_from_slice(b"DELL U2723QE\n");
            // Serial string.
            let s = &mut b[108..126];
            s[3] = 0xFF;
            s[5..18].copy_from_slice(b"7F2K3J3\n     ");
            Self { bytes: b }
        }

        /// Appends a CTA-861 block with the given data blocks.
        pub fn with_cta(mut self, blocks: &[&[u8]]) -> Self {
            let mut ext = vec![0u8; 128];
            ext[0] = 0x02;
            ext[1] = 3;
            let mut i = 4;
            for blk in blocks {
                ext[i..i + blk.len()].copy_from_slice(blk);
                i += blk.len();
            }
            ext[2] = i as u8;
            self.bytes[126] += 1;
            self.bytes.extend_from_slice(&ext);
            self
        }

        pub fn build(mut self) -> Vec<u8> {
            for block in self.bytes.chunks_exact_mut(128) {
                let sum = block[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
                block[127] = 0u8.wrapping_sub(sum);
            }
            self.bytes
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_edid::Builder;
    use super::*;

    #[test]
    fn base_block() {
        let e = parse(&Builder::dell().build()).unwrap();
        assert!(e.checksum_ok);
        assert_eq!(e.manufacturer, "DEL");
        assert_eq!(e.product_code, 0xA1D2);
        assert_eq!(e.serial, Some(0x3337_334C));
        assert_eq!((e.week, e.year), (Some(14), Some(2023)));
        assert_eq!(e.version, (1, 4));
        assert_eq!(e.bit_depth, Some(10));
        assert_eq!(e.interface, Some(Interface::DisplayPort));
        assert_eq!(e.size_cm, Some((60, 34)));
        assert_eq!(e.image_size_mm, Some((597, 336)));
        assert_eq!(e.size_mm(), Some((597.0, 336.0)));
        assert_eq!(e.gamma, Some(2.2));
        assert_eq!(e.name.as_deref(), Some("DELL U2723QE"));
        assert_eq!(e.serial_str.as_deref(), Some("7F2K3J3"));
        let p = e.preferred.unwrap();
        assert_eq!((p.width, p.height), (3840, 2160));
        assert!(
            (59_900..60_100).contains(&p.refresh_mhz),
            "{}",
            p.refresh_mhz
        );
        let r = e.range.unwrap();
        assert_eq!(
            (r.min_v_hz, r.max_v_hz, r.max_pixel_clock_mhz),
            (24, 60, 600)
        );
        assert!((e.chromaticity.red.0 - 0.64).abs() < 0.01);
        assert!(!e.has_cta);
        assert_eq!(e.hdr, None);
    }

    #[test]
    fn cta_hdr_colorimetry_vrr() {
        // HDR static metadata: SDR + PQ + HLG, max code 96 (400 nits), avg 0, min 26.
        let hdr: &[u8] = &[(7 << 5) | 6, 0x06, 0x0D, 0x01, 96, 0, 26];
        let colorimetry: &[u8] = &[(7 << 5) | 3, 0x05, 0xC0, 0x80];
        // HF-VSDB with VRR 48–144.
        let hf: &[u8] = &[(3 << 5) | 10, 0xD8, 0x5D, 0xC4, 1, 120, 0, 0, 0, 48, 144];
        let e = parse(&Builder::dell().with_cta(&[hdr, colorimetry, hf]).build()).unwrap();
        assert!(e.checksum_ok);
        assert!(e.has_cta);
        let h = e.hdr.unwrap();
        assert!(h.eotf_sdr && h.eotf_pq && h.eotf_hlg && !h.eotf_hdr);
        assert!((h.max_nits.unwrap() - 400.0).abs() < 0.5);
        assert_eq!(h.max_frame_avg_nits, None);
        assert!(
            (h.min_nits.unwrap() - 0.0416).abs() < 0.001,
            "{:?}",
            h.min_nits
        );
        assert!(e.colorimetry.bt2020_rgb && e.colorimetry.bt2020_ycc && e.colorimetry.dci_p3);
        assert_eq!(e.vrr_hz, Some((48, 144)));
        assert!(e.hdmi, "an HF-VSDB means an HDMI input");
        assert_eq!(e.audio, Some(false), "no basic audio, no audio data block");
    }

    #[test]
    fn hdmi_vendor_block_marks_an_hdmi_input() {
        // H14b VSDB: OUI 00-0C-03, physical address 1.0.0.0.
        let vsdb: &[u8] = &[(3 << 5) | 5, 0x03, 0x0C, 0x00, 0x10, 0x00];
        assert!(
            parse(&Builder::dell().with_cta(&[vsdb]).build())
                .unwrap()
                .hdmi
        );
        let adb: &[u8] = &[(1 << 5) | 3, 0x09, 0x07, 0x07];
        assert!(
            !parse(&Builder::dell().with_cta(&[adb]).build())
                .unwrap()
                .hdmi
        );
    }

    #[test]
    fn cta_audio() {
        // An audio data block: LPCM, 2 channels, 32/44.1/48 kHz, 16/20/24 bit.
        let adb: &[u8] = &[(1 << 5) | 3, 0x09, 0x07, 0x07];
        let e = parse(&Builder::dell().with_cta(&[adb]).build()).unwrap();
        assert_eq!(e.audio, Some(true));
        assert_eq!(
            parse(&Builder::dell().build()).unwrap().audio,
            None,
            "no CTA block"
        );
    }

    #[test]
    fn errors_and_damage() {
        assert_eq!(parse(&[0; 10]), Err(EdidError::TooShort(10)));
        assert_eq!(parse(&[1; 128]), Err(EdidError::BadHeader));
        let mut bytes = Builder::dell().build();
        bytes[40] ^= 0xFF;
        let e = parse(&bytes).unwrap();
        assert!(!e.checksum_ok);
        assert_eq!(e.manufacturer, "DEL");
        // Claims an extension that isn't there: ignored.
        let mut bytes = Builder::dell().build();
        bytes[126] = 3;
        parse(&bytes).unwrap();
    }

    #[test]
    fn dtd_size_must_agree_with_cm() {
        let mut e = parse(&Builder::dell().build()).unwrap();
        e.image_size_mm = Some((16, 9));
        assert_eq!(e.size_mm(), Some((600.0, 340.0)));
        // 16 × 9 is an aspect ratio, not a size.
        e.size_cm = None;
        assert_eq!(e.size_mm(), None);
        e.image_size_mm = Some((527, 296));
        assert_eq!(e.size_mm(), Some((527.0, 296.0)));
    }

    #[test]
    fn hex() {
        assert_eq!(hex_dump(&[0, 0xFF, 0x10]), "00 FF 10");
        assert_eq!(hex_dump(&[0; 17]).lines().count(), 2);
    }

    #[test]
    fn never_panics_on_garbage() {
        let base = Builder::dell().with_cta(&[&[0xFF, 1, 2, 3]]).build();
        for i in 0..base.len() {
            for v in [0u8, 0x1F, 0x7F, 0xFF] {
                let mut b = base.clone();
                b[i] = v;
                let _ = parse(&b);
            }
        }
    }
}
