//! Made-up monitors, audio and DDC/CI values for `seraphim --demo`: the whole UI can be
//! seen (and screenshotted in CI) without real hardware.
//!
//! The monitors carry synthetic EDIDs so the Specs tab has something to show. Fictional
//! models, fixed serials.

use std::net::{IpAddr, Ipv4Addr};

use crate::audio::{AudioOutput, AudioState, OutputKind};
use crate::ddc::{DdcState, Vcp};
use crate::edid;
use crate::join::Join;
use crate::model::{
    ColorEncoding, ColorState, IRect, Mode, Monitor, MonitorKey, OutputTech, Rotation, TargetRef,
    assign_mirrors,
};
use crate::remote::devices::Reached;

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
        primary: number == 1,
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

/// The speaker's display, by its number: the timer goes on it, over a copy of what the
/// audience sees.
pub const SPEAKER: u32 = 4;
/// The display backstage: the setup has it duplicate the speaker's, but it isn't connected.
pub fn backstage(monitors: &[Monitor]) -> Option<crate::profiles::ProfileDisplay> {
    let source = monitors.iter().find(|m| m.number == SPEAKER)?;
    let mut d = crate::profiles::ProfileDisplay::planned(
        MonitorKey::new("GSM", 0x5B55, Some(0x0000_7001), None, ""),
        "BACKSTAGE",
        source.rect,
        // 24 inches.
        Some((531.0, 299.0)),
    );
    d.planned = false;
    d.mirror_of = Some(source.key.clone());
    Some(d)
}
/// The projector that's off when the demo starts, to be switched on over PJLink.
pub const OFF_AT_START: u32 = 3;

/// The remote screens, with no display behind them: the foyer's follows the projectors, and
/// a tablet, with no device on it yet, the speaker's.
pub fn remote_screens(monitors: &[Monitor]) -> [crate::virtuals::VirtualScreen; 2] {
    let screen = |number, name: &str, of: u32| crate::virtuals::VirtualScreen {
        number,
        name: name.to_owned(),
        follows: (monitors.iter())
            .find(|m| m.number == of)
            .map(|m| m.key.id()),
        resolution: Some(crate::settings::ScreenResolution::P1080),
        ..Default::default()
    };
    [screen(FOYER, "FOYER", 2), screen(2, "TABLET", SPEAKER)]
}

/// The device that controls the show.
pub const CONTROLLER: &str = "REMOTE";

/// The device that shows the foyer's screen.
pub const WATCHER: &str = "Foyer TV";

/// The device that shares its screen, with its camera over it.
pub const SHARER: &str = "Stage Laptop";

/// Where that is.
pub const SHARING: Reached = Reached {
    browser: Some("Chrome"),
    address: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 43)),
};

/// Where the device that controls the show is.
pub const CONTROLLING: Reached = Reached {
    browser: Some("Safari"),
    address: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 42)),
};

/// Where the one that shows the foyer's is.
pub const WATCHING: Reached = Reached {
    browser: Some("Chrome"),
    address: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 41)),
};

/// The foyer's number: the remote screen that a device shows.
pub const FOYER: u32 = 1;

/// The strip both projectors show at the seam, pixels: with two pictures
/// [`PROJECTOR_W`] wide it leaves one 3840 wide, each getting 96 of it (2.5 %) extra.
const BLEND_PX: i32 = 192;
/// The picture sent to each projector, pixels.
const PROJECTOR_W: i32 = 2016;
const PROJECTOR_H: i32 = 1200;
/// What the operator's and the speaker's run at: both are full HD, but the canvas draws
/// pixels, and they'd look as big as the projectors.
const DESK: (i32, i32) = (1600, 900);

/// The operator's monitor (the primary), two projectors and the speaker's.
///
/// The projectors, side by side for the audience, are joined by [`joins`]. Under them stand
/// the operator's, and at its right the speaker's. With
/// [`backstage`] and [`remote_screens`], every kind of screen is there.
///
/// Each has a nickname that says what it's for.
pub fn monitors() -> Vec<Monitor> {
    let operator = Spec {
        pnp: "DEL",
        product: 0xD271,
        serial: 0x0000_1001,
        name: "DELL U21",
        year: 33,
        native: (1920, 1080, 144),
        // 21 inches.
        size_mm: (465, 262),
        bpc: 10,
        output: OutputTech::DisplayPort,
        input: OutputTech::DisplayPort,
        via: None,
    };
    let left = Spec {
        pnp: "SEC",
        product: 0x0A11,
        serial: 0x0000_5005,
        name: "EB-PU1008B",
        year: 30,
        native: (PROJECTOR_W as u32, PROJECTOR_H as u32, 60),
        // The picture on the wall: 100 inches.
        size_mm: (2183, 1299),
        bpc: 8,
        output: OutputTech::DisplayPort,
        input: OutputTech::DisplayPort,
        via: None,
    };
    let right = Spec {
        serial: 0x0000_5007,
        output: OutputTech::Hdmi,
        input: OutputTech::Hdmi,
        ..left
    };
    let speaker = Spec {
        pnp: "BNQ",
        product: 0x8240,
        serial: 0x0000_3003,
        name: "BenQ PD32",
        year: 31,
        native: (1920, 1080, 75),
        // 32 inches.
        size_mm: (708, 398),
        bpc: 8,
        output: OutputTech::Indirect,
        input: OutputTech::DisplayPort,
        via: Some("USB-C Dock (demo)"),
    };
    let (desk_w, desk_h) = DESK;
    // Under the middle of the picture the two projectors make.
    let picture_w = 2 * PROJECTOR_W - BLEND_PX;
    let left_x = desk_w - picture_w / 2;
    let hall = IRect::new(left_x, -PROJECTOR_H, PROJECTOR_W, PROJECTOR_H);
    let stage = IRect::new(desk_w, 0, desk_w, desk_h);
    let projector = |s: &Spec, number: u32, x: i32| {
        monitor(
            s,
            number,
            IRect { x, ..hall },
            Rotation::Landscape,
            60_000,
            100,
            (true, false),
        )
    };
    let mut list = vec![
        monitor(
            &operator,
            1,
            IRect::new(0, 0, desk_w, desk_h),
            Rotation::Landscape,
            143_973,
            100,
            (true, true),
        ),
        projector(&left, 2, hall.x),
        projector(&right, 3, hall.right()),
        monitor(
            &speaker,
            SPEAKER,
            stage,
            Rotation::Landscape,
            74_973,
            100,
            (false, false),
        ),
    ];
    let names = ["OPERATOR", "EPSON L", "EPSON R", "CONFIDENCE"];
    for (m, name) in list.iter_mut().zip(names) {
        m.nickname = Some(name.to_owned());
    }
    assign_mirrors(&mut list);
    list
}

/// The two projectors joined into one screen, blending over [`BLEND_PX`], the desktop too.
pub fn joins(monitors: &[Monitor]) -> Vec<Join> {
    let key = |n: u32| {
        monitors
            .iter()
            .find(|m| m.number == n)
            .map(|m| m.key.clone())
    };
    let Some((left, right)) = key(2).zip(key(3)) else {
        return Vec::new();
    };
    vec![Join {
        overlap_px: BLEND_PX,
        desktop: true,
        ..Join::new(left, right)
    }]
}

/// Audio: the operator's display is the output; the left projector, the PC's speakers and
/// headphones are the others.
pub fn audio(monitors: &[Monitor]) -> AudioState {
    let container = |n: u32| {
        let m = monitors.iter().find(|m| m.number == n);
        m.and_then(|m| m.container_id)
    };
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
                "demo-control",
                "DELL U21",
                "Display Audio",
                OutputKind::Display,
                container(1),
            ),
            output(
                "demo-hall",
                "EB-PU1008B",
                "Display Audio",
                OutputKind::Display,
                container(2),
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
        default_id: Some("demo-control".to_owned()),
        volume: 0.65,
        muted: false,
        playing: true,
    }
}

/// DDC/CI: the operator's and the speaker's monitors answer; the projectors don't.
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
                    model: Some("U21".into()),
                },
                SPEAKER => DdcState {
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
        let [operator, left, right, speaker] = &*ms else {
            panic!("four monitors");
        };
        assert!(operator.primary);
        assert!([left, right].map(crate::projector::may_be_epson) == [true; 2]);
        assert_eq!((left.rect.w, left.rect.h), (right.rect.w, right.rect.h));
        assert_ne!(left.key, right.key);
        assert_eq!(speaker.number, SPEAKER);
        // Under the pair, whose picture is as wide as the two of them.
        assert_eq!(operator.rect.y, left.rect.bottom());
        assert_eq!(speaker.rect.x, operator.rect.right());
        let picture = left.rect.x + right.rect.right() - BLEND_PX;
        assert_eq!(operator.rect.x + speaker.rect.right(), picture);
        let [foyer, tablet] = remote_screens(&ms);
        assert_eq!(foyer.follows, Some(left.key.id()));
        assert_eq!(tablet.follows, Some(speaker.key.id()));
        let duplicates = backstage(&ms).and_then(|d| d.mirror_of);
        assert_eq!(duplicates.as_ref(), Some(&speaker.key));
        // Neither projector is behind an adapter.
        assert!([left, right].iter().all(|m| !m.link().is_indirect()));
        let inches =
            [operator, left, right, speaker].map(|m| m.diagonal_in().expect("a size").round());
        assert_eq!(inches, [21.0, 100.0, 100.0, 32.0]);
        // One picture across the two: as wide as a 4K signal, 2.5 % of it extra on each.
        let [join] = &*joins(&ms) else {
            panic!("one pair");
        };
        let span = crate::join::span(join, &ms).expect("they touch");
        assert_eq!((span.width, span.height), (3840, 1200));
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
