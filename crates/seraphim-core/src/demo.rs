//! Made-up monitors, audio and DDC/CI values for `seraphim --demo`: the whole UI can be
//! seen (and screenshotted in CI) without real hardware.
//!
//! The monitors carry synthetic EDIDs so the Specs tab has something to show. Fictional
//! models, fixed serials.

use crate::audio::{AudioOutput, AudioState, OutputKind};
use crate::ddc::{DdcState, Vcp};
use crate::edid;
use crate::model::{
    ColorEncoding, ColorState, IRect, Mode, Monitor, MonitorKey, OutputTech, Rotation, TargetRef,
    assign_mirrors,
};

/// The scales the demo monitors offer.
const SCALE_STEPS_DEMO: [u16; 5] = [100, 125, 150, 175, 200];

struct Spec {
    pnp: &'static str,
    product: u16,
    serial: u32,
    name: &'static str,
    year: u8,
    native: (u32, u32, u32),
    size_mm: (u32, u32),
    bpc: u8,
    output: OutputTech,
    /// The input the monitor's EDID belongs to (differs from `output` through an adapter).
    input: OutputTech,
    /// The USB dock it hangs off.
    via: Option<&'static str>,
}

/// A minimal EDID 1.4: identity, size, one detailed timing, name and range descriptors.
fn edid_for(s: &Spec) -> Vec<u8> {
    let mut b = vec![0u8; 128];
    b[..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
    let c = s.pnp.as_bytes();
    let id: u16 = (u16::from(c[0] - b'A' + 1) << 10)
        | (u16::from(c[1] - b'A' + 1) << 5)
        | u16::from(c[2] - b'A' + 1);
    b[8..10].copy_from_slice(&id.to_be_bytes());
    b[10..12].copy_from_slice(&s.product.to_le_bytes());
    b[12..16].copy_from_slice(&s.serial.to_le_bytes());
    b[16] = 20;
    b[17] = s.year;
    b[18] = 1;
    b[19] = 4;
    let depth = match s.bpc {
        6 => 1,
        8 => 2,
        10 => 3,
        12 => 4,
        _ => 0,
    };
    let iface = match s.input {
        OutputTech::Hdmi => 2,
        OutputTech::DisplayPort | OutputTech::DisplayPortEmbedded => 5,
        _ => 0,
    };
    b[20] = 0x80 | (depth << 4) | iface;
    b[21] = (s.size_mm.0 / 10) as u8;
    b[22] = (s.size_mm.1 / 10) as u8;
    b[23] = 120;
    b[27..35].copy_from_slice(&[163, 84, 76, 153, 38, 15, 80, 84]);
    // Detailed timing (CVT reduced-blanking-ish).
    let (w, h, hz) = s.native;
    let (hb, vb) = (160u32, 62u32);
    let clock = dtd_clock(w + hb, h + vb, hz);
    let d = &mut b[54..72];
    d[0..2].copy_from_slice(&clock.to_le_bytes());
    d[2] = (w & 0xFF) as u8;
    d[3] = (hb & 0xFF) as u8;
    d[4] = (((w >> 8) as u8) << 4) | ((hb >> 8) as u8);
    d[5] = (h & 0xFF) as u8;
    d[6] = (vb & 0xFF) as u8;
    d[7] = (((h >> 8) as u8) << 4) | ((vb >> 8) as u8);
    d[12] = (s.size_mm.0 & 0xFF) as u8;
    d[13] = (s.size_mm.1 & 0xFF) as u8;
    d[14] = (((s.size_mm.0 >> 8) as u8) << 4) | ((s.size_mm.1 >> 8) as u8);
    d[17] = 0x1A;
    // Range limits.
    let r = &mut b[72..90];
    r[3] = 0xFD;
    r[5] = 48;
    r[6] = hz.min(255) as u8;
    r[7] = 30;
    r[8] = 255;
    r[9] = 120;
    // Name.
    let n = &mut b[90..108];
    n[3] = 0xFC;
    let mut text = [b' '; 13];
    let name = s.name.as_bytes();
    let len = name.len().min(12);
    text[..len].copy_from_slice(&name[..len]);
    text[len] = b'\n';
    n[5..18].copy_from_slice(&text);
    // Unused descriptor.
    b[111] = 0x10;
    let sum = b[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    b[127] = 0u8.wrapping_sub(sum);
    b
}

fn monitor(
    s: &Spec,
    number: u32,
    rect: IRect,
    rotation: Rotation,
    hz: u32,
    scale: u16,
    hdr: (bool, bool),
) -> Monitor {
    let raw = edid_for(s);
    let parsed = edid::parse(&raw).ok();
    let (w, h, _) = s.native;
    let mut modes = Vec::new();
    for (mw, mh) in [(w, h), (w * 3 / 4, h * 3 / 4), (1920, 1080), (1280, 720)] {
        if mw > w {
            continue;
        }
        for r in [60, 75, 100, 120, 144, 165] {
            if r <= s.native.2
                && !modes.contains(&Mode {
                    width: mw,
                    height: mh,
                    refresh_mhz: r * 1000,
                })
            {
                modes.push(Mode {
                    width: mw,
                    height: mh,
                    refresh_mhz: r * 1000,
                });
            }
        }
    }
    Monitor {
        key: MonitorKey::new(s.pnp, s.product, Some(s.serial), None, ""),
        number,
        gdi_name: format!(r"\\.\DISPLAY{number}"),
        target: TargetRef {
            adapter_luid: 1,
            target_id: 100 + number,
            source_id: number - 1,
        },
        friendly_name: s.name.to_owned(),
        device_path: String::new(),
        container_id: Some(0x5EA0_0000_0000_0000_0000_0000_0000_0000 + u128::from(number)),
        adapter_name: Some(
            match s.output {
                OutputTech::Internal => "Integrated Graphics (demo)",
                OutputTech::Indirect => "USB Display Adapter (demo)",
                _ => "Graphics Card (demo)",
            }
            .to_owned(),
        ),
        output: s.output,
        via_usb: s.via.map(str::to_owned),
        rect,
        primary: rect.x == 0 && rect.y == 0,
        rotation,
        mode: Mode {
            width: rect.w as u32,
            height: rect.h as u32,
            refresh_mhz: hz,
        },
        scale_pct: Some(scale),
        scale_options: SCALE_STEPS_DEMO.to_vec(),
        mirror_of: None,
        nickname: None,
        size_override_mm: None,
        modes,
        color: ColorState {
            hdr_supported: hdr.0,
            hdr_enabled: hdr.1,
            wcg_supported: hdr.0,
            wcg_enabled: hdr.1,
            encoding: Some(ColorEncoding::Rgb),
            link_bpc: Some(if hdr.1 { 10 } else { s.bpc }),
            sdr_white_nits: hdr.1.then_some(240.0),
            max_nits: Some(if hdr.0 { 600.0 } else { 350.0 }),
            ..ColorState::default()
        },
        edid_raw: Some(raw),
        edid: parsed,
    }
}

/// Rates a monitor whose native rate is too fast for the base block's detailed timing puts
/// there instead, fastest first (as real ones do: 3440 × 1440 at 144 Hz needs about
/// 780 MHz, and the field holds at most 655.35).
const DTD_FALLBACK_HZ: [u32; 3] = [120, 100, 60];

/// A detailed timing's pixel clock, in its 10 kHz units, for `h_total` × `v_total` at
/// `hz`, or at the fastest of [`DTD_FALLBACK_HZ`] that fits its 16 bits.
fn dtd_clock(h_total: u32, v_total: u32, hz: u32) -> u16 {
    let at = |hz: u32| u64::from(h_total) * u64::from(v_total) * u64::from(hz) / 10_000;
    std::iter::once(hz)
        .chain(DTD_FALLBACK_HZ.into_iter().filter(|&r| r < hz))
        .find_map(|r| u16::try_from(at(r)).ok())
        .unwrap_or(u16::MAX)
}

/// Four monitors on one baseline: a portrait screen, the operator's landscape one (the
/// primary), and two projectors side by side on the right, for the audience.
pub fn monitors() -> Vec<Monitor> {
    let operator = Spec {
        pnp: "DEL",
        product: 0xD271,
        serial: 0x0000_1001,
        name: "DELL U27",
        year: 33,
        native: (2560, 1440, 144),
        size_mm: (597, 336),
        bpc: 10,
        output: OutputTech::DisplayPort,
        input: OutputTech::DisplayPort,
        via: None,
    };
    let portrait = Spec {
        pnp: "BNQ",
        product: 0x8270,
        serial: 0x0000_3003,
        name: "BenQ PD27",
        year: 31,
        native: (2560, 1440, 75),
        size_mm: (597, 336),
        bpc: 8,
        output: OutputTech::Indirect,
        input: OutputTech::DisplayPort,
        via: Some("USB-C Dock (demo)"),
    };
    let left = Spec {
        pnp: "SEC",
        product: 0x0A11,
        serial: 0x0000_5005,
        name: "EPSON HALL L",
        year: 30,
        native: (3840, 2160, 60),
        size_mm: (0, 0),
        bpc: 8,
        output: OutputTech::DisplayPortUsb,
        input: OutputTech::Hdmi,
        via: None,
    };
    let right = Spec {
        serial: 0x0000_5007,
        name: "EPSON HALL R",
        output: OutputTech::Hdmi,
        ..left
    };
    let mut list = vec![
        monitor(
            &operator,
            1,
            IRect::new(0, 0, 2560, 1440),
            Rotation::Landscape,
            143_973,
            100,
            (true, true),
        ),
        monitor(
            &left,
            2,
            IRect::new(2560, -720, 3840, 2160),
            Rotation::Landscape,
            60_000,
            150,
            (true, false),
        ),
        monitor(
            &portrait,
            3,
            IRect::new(-1440, -1120, 1440, 2560),
            Rotation::Portrait,
            74_973,
            100,
            (false, false),
        ),
        monitor(
            &right,
            4,
            IRect::new(6400, -720, 3840, 2160),
            Rotation::Landscape,
            60_000,
            150,
            (true, false),
        ),
    ];
    assign_mirrors(&mut list);
    list
}

/// Audio: the left projector's speakers are the output, plus the PC's and headphones.
pub fn audio(monitors: &[Monitor]) -> AudioState {
    let hall = monitors.iter().find(|m| m.number == 2);
    let output = |id: &str, name: &str, adapter: &str, kind, container| AudioOutput {
        id: id.to_owned(),
        friendly: format!("{name} ({adapter})"),
        name: name.to_owned(),
        adapter: adapter.to_owned(),
        kind,
        container_id: container,
    };
    AudioState {
        outputs: vec![
            output(
                "demo-hall",
                "EPSON HALL L",
                "Display Audio",
                OutputKind::Display,
                hall.and_then(|m| m.container_id),
            ),
            output(
                "demo-speakers",
                "Speakers",
                "Realtek(R) Audio",
                OutputKind::Speakers,
                None,
            ),
            output(
                "demo-headphones",
                "Headphones",
                "USB Audio",
                OutputKind::Headphones,
                None,
            ),
        ],
        default_id: Some("demo-hall".to_owned()),
        volume: 0.65,
        muted: false,
        playing: true,
    }
}

/// DDC/CI: the operator's monitors answer; the projectors don't.
pub fn ddc(monitors: &[Monitor]) -> Vec<(String, DdcState)> {
    let vcp = |current, max| Some(Vcp { current, max });
    monitors
        .iter()
        .map(|m| {
            let s = match m.number {
                1 => DdcState {
                    brightness: vcp(65, 100),
                    contrast: vcp(75, 100),
                    input: Some(0x0F),
                    inputs: vec![0x0F, 0x11, 0x1B],
                    power: Some(1),
                    power_modes: vec![1, 4, 5],
                    mccs: Some("2.2".into()),
                    model: Some("U27".into()),
                },
                3 => DdcState {
                    brightness: vcp(40, 100),
                    contrast: vcp(50, 100),
                    input: Some(0x0F),
                    inputs: vec![0x0F, 0x11],
                    power: None,
                    power_modes: Vec::new(),
                    mccs: Some("2.2".into()),
                    model: None,
                },
                _ => DdcState::default(),
            };
            (m.key.id(), s)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_monitors_are_sane() {
        let ms = monitors();
        assert_eq!(ms.iter().filter(|m| m.primary).count(), 1);
        // Left to right: portrait, the operator's, two projectors alike, on one baseline.
        let mut row: Vec<&Monitor> = ms.iter().collect();
        row.sort_by_key(|m| m.rect.x);
        assert_eq!(row[0].rotation, Rotation::Portrait);
        assert!(row[1].primary);
        let [left, right] = row[2..] else {
            panic!("two projectors");
        };
        assert!([left, right].map(crate::projector::may_be_epson) == [true; 2]);
        assert_eq!((left.rect.w, left.rect.h), (right.rect.w, right.rect.h));
        assert_ne!(left.key, right.key);
        assert!(row.iter().all(|m| m.rect.bottom() == left.rect.bottom()));
        assert!(ms.iter().all(|m| m.mirror_of.is_none()));
        for m in &ms {
            let e = m.edid.as_ref().expect("demo EDIDs parse");
            assert!(e.checksum_ok, "{}", m.full_model());
        }
        let rects: Vec<IRect> = ms
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.rect)
            .collect();
        for (i, a) in rects.iter().enumerate() {
            let others: Vec<&IRect> = rects
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, r)| r)
                .collect();
            assert!(others.iter().all(|o| !o.overlaps(a)), "{a:?} overlaps");
            assert!(
                others.iter().any(|o| crate::layout::touches(o, a)),
                "{a:?} floats"
            );
        }
        assert_eq!(
            audio(&ms).default_output().unwrap().kind,
            OutputKind::Display
        );
    }

    #[test]
    fn each_native_mode_is_a_rate_the_monitor_offers() {
        for m in monitors() {
            let e = m.edid.as_ref().expect("demo EDIDs parse");
            let t = e.preferred.expect("demo EDIDs have a native mode");
            let hz = t.refresh_mhz as f64 / 1000.0;
            let max = e.range.map_or(u16::MAX, |r| r.max_v_hz);
            assert!(
                (59.0..=f64::from(max) + 1.0).contains(&hz),
                "{}: native {hz:.2} Hz, up to {max} Hz",
                m.full_model()
            );
        }
    }

    #[test]
    fn a_clock_too_fast_for_the_descriptor_falls_back_to_a_slower_rate() {
        // 3440 × 1440 at 144 Hz with reduced blanking: about 779 MHz.
        let clock = dtd_clock(3600, 1502, 144);
        let hz = f64::from(clock) * 10_000.0 / (3600.0 * 1502.0);
        assert!((119.0..=121.0).contains(&hz), "{hz:.2} Hz");
        assert_eq!(
            dtd_clock(4000, 2222, 60),
            (4000 * 2222 * 60 / 10_000) as u16
        );
    }
}
