//! Why a screen duplicating another may not work as hoped, before it's applied: what
//! Windows' duplicate (CCD clone paths sharing one source) can't do. Pure, from what
//! each monitor reports.

use crate::model::Monitor;

/// One reason a duplicate may not work, or may look worse than either screen alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// One is behind a USB display adapter or dock (DisplayLink and the like), which
    /// often can't duplicate a screen on the graphics card.
    ThroughUsb,
    /// The two are on different graphics cards: Windows usually can't duplicate across
    /// them.
    OtherAdapter,
    /// Their refresh rates differ: both run at one rate, or one drops frames.
    Refresh,
    /// One has HDR on and the other not: one of them loses it, or shows it tone-mapped.
    Hdr,
    /// Their shapes differ: one picture is letterboxed or stretched on the other.
    Shape,
}

/// Refresh rates closer than this (mHz) are the same for a duplicate: 59.94 and 60 Hz
/// play together, 60 and 144 Hz don't.
const SAME_RATE_MHZ: u32 = 1_000;

/// Shapes closer than this (relative difference of width / height) look the same:
/// 16:9 and 16:10 differ by 10 %, a scaled 1920 × 1080 and 3840 × 2160 not at all.
const SAME_SHAPE: f64 = 0.01;

/// What may go wrong with `dup` duplicating `source`, in the order shown. Empty when
/// nothing known would.
pub fn problems(source: &Monitor, dup: &Monitor) -> Vec<Problem> {
    let mut out = Vec::new();
    // A USB display adapter is an adapter of its own: one warning, the USB one.
    let usb = source.via_usb.is_some() || dup.via_usb.is_some();
    if usb {
        out.push(Problem::ThroughUsb);
    } else if source.target.adapter_luid != dup.target.adapter_luid {
        out.push(Problem::OtherAdapter);
    }
    if source.mode.refresh_mhz.abs_diff(dup.mode.refresh_mhz) >= SAME_RATE_MHZ {
        out.push(Problem::Refresh);
    }
    if source.color.hdr_enabled != dup.color.hdr_enabled {
        out.push(Problem::Hdr);
    }
    let theirs = shape(source);
    if (theirs - shape(dup)).abs() / theirs > SAME_SHAPE {
        out.push(Problem::Shape);
    }
    out
}

/// Width over height of the screen's panel, as it's turned. The panel's own largest
/// mode, not the active one: a duplicate's active mode is its source's.
fn shape(m: &Monitor) -> f64 {
    let native = m
        .modes
        .iter()
        .max_by_key(|x| u64::from(x.width) * u64::from(x.height))
        .unwrap_or(&m.mode);
    let (a, b) = (native.width.max(1), native.height.max(1));
    let (long, short) = (f64::from(a.max(b)), f64::from(a.min(b)));
    if m.rotation.is_portrait() {
        short / long
    } else {
        long / short
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mode, Rotation};

    fn pair() -> (Monitor, Monitor) {
        let ms = crate::demo::monitors();
        let a = ms[0].clone();
        let mut b = ms[1].clone();
        b.target.adapter_luid = a.target.adapter_luid;
        b.via_usb = None;
        b.mode = a.mode;
        b.modes = a.modes.clone();
        b.rotation = a.rotation;
        b.color.hdr_enabled = a.color.hdr_enabled;
        (a, b)
    }

    #[test]
    fn alike_screens_on_one_card_have_none() {
        let (a, mut b) = pair();
        assert_eq!(problems(&a, &b), []);
        // 59.94 Hz with 60 Hz, and the same shape at another size, are fine.
        b.mode.refresh_mhz = a.mode.refresh_mhz - 60;
        b.modes = vec![Mode {
            width: a.mode.width * 2,
            height: a.mode.height * 2,
            ..a.mode
        }];
        b.modes.extend(a.modes.iter().copied());
        assert_eq!(problems(&a, &b), []);
    }

    #[test]
    fn each_difference_is_named() {
        let (a, mut b) = pair();
        b.target.adapter_luid ^= 1;
        b.mode.refresh_mhz = a.mode.refresh_mhz + 84_000;
        b.color.hdr_enabled = !a.color.hdr_enabled;
        // A 4:3 panel beside the 16:9 one, at the same active mode.
        b.modes = vec![Mode {
            width: 1600,
            height: 1200,
            ..a.mode
        }];
        assert_eq!(
            problems(&a, &b),
            [
                Problem::OtherAdapter,
                Problem::Refresh,
                Problem::Hdr,
                Problem::Shape
            ]
        );
    }

    #[test]
    fn a_usb_adapter_is_named_once() {
        let (a, mut b) = pair();
        b.target.adapter_luid ^= 1;
        b.via_usb = Some("dock".into());
        assert_eq!(problems(&a, &b), [Problem::ThroughUsb]);
    }

    #[test]
    fn a_turned_screen_has_the_other_shape() {
        let (a, mut b) = pair();
        b.rotation = if a.rotation.is_portrait() {
            Rotation::Landscape
        } else {
            Rotation::Portrait
        };
        assert_eq!(problems(&a, &b), [Problem::Shape]);
    }
}
