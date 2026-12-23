//! DDC/CI values (PLAN.md §5 "Monitor brightness / contrast / input").
//!
//! What a monitor reports for VCP 0x10 (brightness), 0x12 (contrast), 0x60 (input
//! source) and 0xD6 (power mode), and its capabilities string.

/// VCP code of the brightness.
pub const BRIGHTNESS_VCP: u8 = 0x10;
/// VCP code of the contrast.
pub const CONTRAST_VCP: u8 = 0x12;
/// VCP code of the input source.
pub const INPUT_VCP: u8 = 0x60;
/// VCP code of the power mode (MCCS 2.2): [`POWER_ON`], 2 standby, 3 suspend, 4 off
/// (DPM, which the monitor wakes from), 5 off as by its power button (it doesn't).
pub const POWER_VCP: u8 = 0xD6;
/// The power mode that's on.
pub const POWER_ON: u16 = 1;
/// The power modes Seraphim offers, in order: on, standby, suspend, off (DPM). Off as
/// by the power button (5) isn't: software can't bring the monitor back from it.
pub const POWER_MODES: [u16; 4] = [1, 2, 3, 4];

/// Fluent id for a power mode (VCP 0xD6 value).
pub fn power_name(v: u16) -> Option<&'static str> {
    Some(match v & 0xFF {
        1 => "power-on",
        2 => "power-standby",
        3 => "power-suspend",
        4 | 5 => "power-off",
        _ => return None,
    })
}

/// The power modes to offer a monitor.
///
/// `listed` is VCP 0xD6's values in its capabilities (empty when it listed none): those
/// of [`POWER_MODES`] it lists, On always; all of them when it listed none.
pub fn power_choices(listed: &[u16]) -> Vec<u16> {
    POWER_MODES
        .into_iter()
        .filter(|&v| listed.is_empty() || v == POWER_ON || listed.contains(&v))
        .collect()
}

/// The power mode one button switches to from `current`: on from any other mode, else the
/// lightest sleep the display lists (`listed` as in [`power_choices`]), if it lists one.
pub fn power_toggle(current: u16, listed: &[u16]) -> Option<u16> {
    // The high byte isn't part of the mode, as in `power_name`.
    if current & 0xFF != POWER_ON {
        return Some(POWER_ON);
    }
    power_choices(listed).into_iter().find(|&v| v != POWER_ON)
}

/// A continuous VCP value and its maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Vcp {
    pub current: u32,
    pub max: u32,
}

impl Vcp {
    /// 0–100, as monitors' own menus show it.
    pub fn percent(self) -> u8 {
        if self.max == 0 {
            return 0;
        }
        ((u64::from(self.current.min(self.max)) * 100 + u64::from(self.max) / 2)
            / u64::from(self.max)) as u8
    }

    /// The raw value for `pct` percent, rounded so it reads back as the same percent.
    /// `None` when the monitor gave no range: any percent of it would be 0, a black
    /// screen.
    pub fn raw(self, pct: u8) -> Option<u32> {
        let raw = (u64::from(pct.min(100)) * u64::from(self.max) + 50) / 100;
        (self.max > 0).then_some(u32::try_from(raw).unwrap_or(self.max))
    }
}

/// What a monitor answered over DDC/CI. `None` fields weren't answered.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DdcState {
    pub brightness: Option<Vcp>,
    pub contrast: Option<Vcp>,
    /// Current input source (VCP 0x60 value, low byte).
    pub input: Option<u16>,
    /// Inputs listed in the capabilities string.
    pub inputs: Vec<u16>,
    /// Current power mode (VCP 0xD6 value, low byte).
    pub power: Option<u16>,
    /// Power modes listed in the capabilities string.
    pub power_modes: Vec<u16>,
    /// MCCS version, "2.2".
    pub mccs: Option<String>,
    /// Model name from the capabilities string.
    pub model: Option<String>,
}

impl DdcState {
    /// Whether the monitor answered anything at all.
    pub fn responds(&self) -> bool {
        self.brightness.is_some()
            || self.contrast.is_some()
            || self.input.is_some()
            || self.power.is_some()
    }
}

/// The parts of a capabilities string Seraphim uses, e.g.
/// `(prot(monitor)type(lcd)model(U2723QE)cmds(01 02 03)vcp(02 10 12 60(0F 11 1B))mccs_ver(2.1))`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capabilities {
    pub model: Option<String>,
    pub mccs: Option<String>,
    /// VCP codes the monitor supports.
    pub vcp: Vec<u8>,
    /// Values listed for VCP 0x60 (input sources).
    pub inputs: Vec<u16>,
    /// Values listed for VCP 0xD6 (power modes).
    pub power_modes: Vec<u16>,
}

/// Reads a monitor's MCCS capabilities string; unknown parts are skipped.
pub fn parse_capabilities(s: &str) -> Capabilities {
    let mut caps = Capabilities {
        model: group(s, "model")
            .map(|m| m.trim().to_owned())
            .filter(|m| !m.is_empty()),
        mccs: group(s, "mccs_ver")
            .map(|m| m.trim().to_owned())
            .filter(|m| !m.is_empty()),
        ..Capabilities::default()
    };
    let Some(vcp) = group(s, "vcp") else {
        return caps;
    };
    // Tokens are hex codes, each optionally followed by "(values)".
    let bytes = vcp.as_bytes();
    let mut i = 0;
    let mut last: Option<u8> = None;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_hexdigit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            for code in hex_bytes(&vcp[start..i]) {
                caps.vcp.push(code);
                last = Some(code);
            }
        } else if c == b'(' {
            let close = matching(bytes, i).unwrap_or(bytes.len());
            let values = || -> Vec<u16> {
                vcp[i + 1..close.min(vcp.len())]
                    .split(|c: char| !c.is_ascii_hexdigit())
                    .flat_map(hex_bytes)
                    .map(u16::from)
                    .collect()
            };
            match last {
                Some(INPUT_VCP) => caps.inputs = values(),
                Some(POWER_VCP) => caps.power_modes = values(),
                _ => {}
            }
            i = close + 1;
        } else {
            i += 1;
        }
    }
    caps
}

/// The bytes of a run of hex digits: `10`, or several written without spaces (`101262`).
fn hex_bytes(run: &str) -> impl Iterator<Item = u8> + '_ {
    run.as_bytes()
        .chunks(2)
        .filter_map(|b| u8::from_str_radix(std::str::from_utf8(b).ok()?, 16).ok())
}

/// The contents of `name(...)` at the top level of a capabilities string, with nested
/// parentheses kept.
fn group<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let bytes = s.as_bytes();
    let mut from = 0;
    while let Some(pos) = s[from..].find(name) {
        let at = from + pos;
        let open = at + name.len();
        // A whole word: not "vcpname" matching "name", not "vcp" inside "vcpname(".
        let word_start = at == 0 || !bytes[at - 1].is_ascii_alphanumeric() && bytes[at - 1] != b'_';
        if word_start && bytes.get(open) == Some(&b'(') {
            // Some monitors cut the string short: take the rest.
            let close = matching(bytes, open).unwrap_or(s.len());
            return Some(&s[open + 1..close]);
        }
        from = at + name.len();
    }
    None
}

/// Index of the `)` matching the `(` at `open`.
fn matching(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Fluent id for an MCCS input source value (VCP 0x60), with its number if it has one:
/// 0x0F → ("input-displayport", 1).
pub fn input_name(v: u16) -> Option<(&'static str, u8)> {
    Some(match v & 0xFF {
        0x01 => ("input-vga", 1),
        0x02 => ("input-vga", 2),
        0x03 => ("input-dvi", 1),
        0x04 => ("input-dvi", 2),
        0x05 => ("input-composite", 1),
        0x06 => ("input-composite", 2),
        0x07 => ("input-svideo", 1),
        0x08 => ("input-svideo", 2),
        0x09 => ("input-tuner", 1),
        0x0A => ("input-tuner", 2),
        0x0B => ("input-tuner", 3),
        0x0C => ("input-component", 1),
        0x0D => ("input-component", 2),
        0x0E => ("input-component", 3),
        0x0F => ("input-displayport", 1),
        0x10 => ("input-displayport", 2),
        0x11 => ("input-hdmi", 1),
        0x12 => ("input-hdmi", 2),
        // Common vendor values outside MCCS 2.2.
        0x13 => ("input-hdmi", 3),
        0x1B => ("input-usb-c", 1),
        0x19 => ("input-usb-c", 1),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_capabilities_string() {
        let s = "(prot(monitor)type(LCD)model(U2723QE)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(05 08 0B 0C) 16 18 1A 52 60(1B 0F 11 ) AA(01 02) AC AE B2 B6 C6 C8 C9 D6(01 04 05) DC(00 03 05) DF E0 E1 E2(00 1D 01 02 04 0E 12 14 23 24 27) F0(0C) F1 F2 FD)mccs_ver(2.1)mswhql(1))";
        let c = parse_capabilities(s);
        assert_eq!(c.model.as_deref(), Some("U2723QE"));
        assert_eq!(c.mccs.as_deref(), Some("2.1"));
        assert_eq!(c.inputs, vec![0x1B, 0x0F, 0x11]);
        assert_eq!(c.power_modes, vec![1, 4, 5]);
        assert!(c.vcp.contains(&0x10) && c.vcp.contains(&0x12) && c.vcp.contains(&0x60));
        // Values in parentheses aren't codes.
        assert!(!c.vcp.contains(&0x0B));
    }

    #[test]
    fn power_choices_keep_on_and_never_the_hard_off() {
        assert_eq!(power_choices(&[]), vec![1, 2, 3, 4]);
        assert_eq!(power_choices(&[1, 4, 5]), vec![1, 4]);
        assert_eq!(power_choices(&[4]), vec![1, 4]);
        assert_eq!(power_name(5), Some("power-off"));
        assert_eq!(power_name(9), None);
    }

    #[test]
    fn power_toggles_between_on_and_the_lightest_sleep() {
        assert_eq!(power_toggle(1, &[]), Some(2));
        assert_eq!(power_toggle(1, &[1, 4, 5]), Some(4));
        // Only the hard off besides: software couldn't wake it, so no button.
        assert_eq!(power_toggle(1, &[1, 5]), None);
        assert_eq!(power_toggle(4, &[1, 4]), Some(1));
        assert_eq!(power_toggle(0x0101, &[1, 4]), Some(4));
    }

    #[test]
    fn tolerates_junk() {
        assert_eq!(parse_capabilities(""), Capabilities::default());
        let c = parse_capabilities("vcp(10 12 60(0F 11");
        assert_eq!(c.vcp, vec![0x10, 0x12, 0x60]);
        assert_eq!(c.inputs, vec![0x0F, 0x11]);
        assert!(parse_capabilities("((((").vcp.is_empty());
    }

    #[test]
    fn reads_codes_without_spaces() {
        // As some displays write them; taken in pairs, the codes and the values alike.
        let c = parse_capabilities("(vcp(021012 60(0F1112)D6(0104))mccs_ver(2.2))");
        assert_eq!(c.vcp, vec![0x02, 0x10, 0x12, 0x60, 0xD6]);
        assert_eq!(c.inputs, vec![0x0F, 0x11, 0x12]);
        assert_eq!(c.power_modes, vec![1, 4]);
    }

    #[test]
    fn a_percent_of_no_range_is_no_value() {
        // Sent as a raw value it would be 0: a black screen.
        assert_eq!(Vcp { current: 0, max: 0 }.raw(70), None);
        let v = Vcp {
            current: 0,
            max: 255,
        };
        assert_eq!(v.raw(100), Some(255));
        for pct in 0..=100 {
            let current = v.raw(pct).unwrap_or_default();
            assert_eq!(Vcp { current, ..v }.percent(), pct);
        }
        assert_eq!(v.raw(200), Some(255));
    }

    #[test]
    fn percent_rounds_and_clamps() {
        assert_eq!(
            Vcp {
                current: 50,
                max: 100
            }
            .percent(),
            50
        );
        assert_eq!(Vcp { current: 1, max: 3 }.percent(), 33);
        assert_eq!(
            Vcp {
                current: 200,
                max: 100
            }
            .percent(),
            100
        );
        assert_eq!(Vcp { current: 5, max: 0 }.percent(), 0);
        assert_eq!(input_name(0x0F), Some(("input-displayport", 1)));
        assert_eq!(input_name(0x0111), Some(("input-hdmi", 1)));
    }
}
