//! Real EDIDs (tests/edid/README.md) against values from `edid-decode`, an independent
//! decoder, so a bug the parser shares with our own fixtures can't hide.

use seraphim_core::edid::{self, Edid};

fn load(name: &str) -> (Vec<u8>, Edid) {
    let path = format!("{}/tests/edid/{name}.bin", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let e = edid::parse(&bytes).unwrap_or_else(|err| panic!("{name}: {err}"));
    (bytes, e)
}

/// What `edid-decode` says about one file.
struct Expect {
    file: &'static str,
    manufacturer: &'static str,
    product: u16,
    name: Option<&'static str>,
    week_year: (u8, u16),
    size_cm: (u8, u8),
    image_mm: (u16, u16),
    preferred: (u32, u32, u32),
    vertical_hz: (u16, u16),
    bit_depth: Option<u8>,
    extensions: u8,
    displayid: bool,
    /// Max and min desired content luminance (cd/m²), when there's HDR metadata.
    hdr: Option<(f32, f32)>,
    bt2020_rgb: bool,
}

const CORPUS: &[Expect] = &[
    Expect {
        file: "pg27uqr",
        manufacturer: "AUS",
        product: 10059,
        name: Some("PG27UQR"),
        week_year: (26, 2023),
        size_cm: (60, 34),
        image_mm: (596, 335),
        preferred: (3840, 2160, 59_997),
        vertical_hz: (48, 160),
        bit_depth: Some(10),
        extensions: 2,
        displayid: true,
        hdr: Some((702.501, 0.043)),
        bt2020_rgb: true,
    },
    Expect {
        file: "xg27acmg",
        manufacturer: "AUS",
        product: 7006,
        name: Some("XG27ACMG"),
        week_year: (39, 2024),
        size_cm: (60, 34),
        image_mm: (597, 336),
        preferred: (2560, 1440, 59_951),
        vertical_hz: (48, 270),
        bit_depth: Some(10),
        extensions: 2,
        displayid: true,
        hdr: Some((400.0, 0.0)),
        bt2020_rgb: true,
    },
    Expect {
        file: "pa278qv",
        manufacturer: "AUS",
        product: 9984,
        name: Some("PA278QV"),
        week_year: (24, 2023),
        size_cm: (60, 34),
        image_mm: (597, 336),
        preferred: (2560, 1440, 59_951),
        vertical_hz: (48, 75),
        bit_depth: Some(8),
        extensions: 1,
        displayid: false,
        hdr: None,
        bt2020_rgb: false,
    },
    Expect {
        file: "b156han10",
        manufacturer: "AUO",
        product: 1166,
        name: None,
        week_year: (44, 2019),
        size_cm: (34, 19),
        image_mm: (344, 193),
        preferred: (1920, 1080, 240_000),
        vertical_hz: (60, 240),
        bit_depth: Some(10),
        extensions: 1,
        displayid: false,
        hdr: Some((496.743, 0.099)),
        bt2020_rgb: true,
    },
    Expect {
        file: "aoc24g2",
        manufacturer: "AOC",
        product: 9218,
        name: Some("24G2WG3-"),
        week_year: (13, 2022),
        size_cm: (52, 29),
        image_mm: (521, 293),
        preferred: (1920, 1080, 60_000),
        vertical_hz: (48, 144),
        bit_depth: None,
        extensions: 1,
        displayid: false,
        hdr: None,
        bt2020_rgb: false,
    },
];

#[test]
fn corpus_matches_edid_decode() {
    for x in CORPUS {
        let (_, e) = load(x.file);
        let f = x.file;
        assert!(e.checksum_ok, "{f}: checksum");
        assert_eq!(e.manufacturer, x.manufacturer, "{f}: manufacturer");
        assert_eq!(e.product_code, x.product, "{f}: product code");
        assert_eq!(e.name.as_deref(), x.name, "{f}: name");
        assert_eq!(
            (e.week, e.year),
            (Some(x.week_year.0), Some(x.week_year.1)),
            "{f}: date"
        );
        assert_eq!(e.size_cm, Some(x.size_cm), "{f}: size cm");
        assert_eq!(e.image_size_mm, Some(x.image_mm), "{f}: image mm");
        let p = e
            .preferred
            .unwrap_or_else(|| panic!("{f}: no preferred timing"));
        assert_eq!(
            (p.width, p.height),
            (x.preferred.0, x.preferred.1),
            "{f}: preferred"
        );
        assert!(
            p.refresh_mhz.abs_diff(x.preferred.2) <= 1,
            "{f}: refresh {} mHz, expected {}",
            p.refresh_mhz,
            x.preferred.2
        );
        let r = e.range.unwrap_or_else(|| panic!("{f}: no range limits"));
        assert_eq!(
            (r.min_v_hz, r.max_v_hz),
            x.vertical_hz,
            "{f}: vertical range"
        );
        assert_eq!(e.bit_depth, x.bit_depth, "{f}: bit depth");
        assert_eq!(
            e.gamma.map(|g| (g * 100.0).round()),
            Some(220.0),
            "{f}: gamma"
        );
        assert_eq!(e.extension_count, x.extensions, "{f}: extensions");
        assert!(e.has_cta, "{f}: CTA-861 block");
        assert_eq!(e.has_displayid, x.displayid, "{f}: DisplayID");
        assert_eq!(e.colorimetry.bt2020_rgb, x.bt2020_rgb, "{f}: BT.2020 RGB");
        match (x.hdr, &e.hdr) {
            (None, None) => {}
            (Some((max, min)), Some(h)) => {
                assert!(h.eotf_sdr && h.eotf_pq && !h.eotf_hlg, "{f}: EOTFs {h:?}");
                let close =
                    |a: Option<f32>, b: f32, tol: f32| a.is_some_and(|a| (a - b).abs() <= tol);
                assert!(
                    close(h.max_nits, max, 0.01),
                    "{f}: max {:?} vs {max}",
                    h.max_nits
                );
                assert!(
                    close(h.min_nits, min, 0.001),
                    "{f}: min {:?} vs {min}",
                    h.min_nits
                );
            }
            (want, got) => panic!("{f}: HDR expected {want:?}, got {got:?}"),
        }
    }
}

#[test]
fn corpus_is_anonymous() {
    for x in CORPUS {
        let (bytes, e) = load(x.file);
        assert_eq!(&bytes[12..16], &[0, 0, 0, 0], "{}: numeric serial", x.file);
        assert_eq!(e.serial, None, "{}", x.file);
        assert!(
            e.serial_str.as_deref().is_none_or(|s| s == "SERIAL"),
            "{}: serial descriptor {:?}",
            x.file,
            e.serial_str
        );
    }
}

#[test]
fn corpus_survives_damage() {
    // Every truncation and a flipped byte anywhere: errors, never panics.
    for x in CORPUS {
        let (bytes, _) = load(x.file);
        for n in 0..bytes.len() {
            let _ = edid::parse(&bytes[..n]);
        }
        for i in 0..bytes.len() {
            let mut b = bytes.clone();
            b[i] ^= 0xA5;
            let _ = edid::parse(&b);
        }
    }
}
