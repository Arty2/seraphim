//! One round of reading a monitor over DDC/CI: what to ask, what to ask again, and what
//! to keep when it doesn't answer.
//!
//! `seraphim_win::ddc` makes the calls ([`Reader`]); every decision is here, so it's
//! tested without a monitor.

use crate::ddc::{
    BRIGHTNESS_VCP, CONTRAST_VCP, Capabilities, DdcState, INPUT_VCP, POWER_ON, POWER_VCP, Vcp,
    parse_capabilities,
};

/// How many times something is asked before giving up on it.
pub const TRIES: u8 = 3;
/// How many rounds a value lasts without an answer, before it's shown as gone.
const KEPT_ROUNDS: u8 = 3;

/// Why a monitor gave no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The bus or the reply was garbled, or nothing came in time: worth asking again.
    Bus,
    /// It answered that it has no such control.
    Unsupported,
    /// Windows no longer knows this monitor: nothing else it's asked can work.
    Gone,
    Other,
}

impl Fault {
    /// Sorts the error code of a call into `dxva2`.
    pub fn from_code(code: u32) -> Self {
        match code {
            // ERROR_GRAPHICS_I2C_ERROR_TRANSMITTING_DATA, …_RECEIVING_DATA;
            // ERROR_GRAPHICS_DDCCI_INVALID_DATA; ERROR_GRAPHICS_MCA_INTERNAL_ERROR;
            // ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_COMMAND, …_LENGTH, …_CHECKSUM;
            // ERROR_GRAPHICS_DDCCI_CURRENT_CURRENT_VALUE_GREATER_THAN_MAXIMUM_VALUE;
            // ERROR_TIMEOUT.
            0xC026_2582 | 0xC026_2583 | 0xC026_2585 | 0xC026_2588 | 0xC026_2589 | 0xC026_258A
            | 0xC026_258B | 0xC026_25D8 | 1460 => Self::Bus,
            // ERROR_GRAPHICS_DDCCI_VCP_NOT_SUPPORTED.
            0xC026_2584 => Self::Unsupported,
            // ERROR_GRAPHICS_INVALID_PHYSICAL_MONITOR_HANDLE,
            // ERROR_GRAPHICS_MONITOR_NO_LONGER_EXISTS.
            0xC026_258C | 0xC026_258D => Self::Gone,
            _ => Self::Other,
        }
    }
}

/// The calls to one monitor.
pub trait Reader {
    /// Asks for one value.
    ///
    /// # Errors
    ///
    /// Why it gave none.
    fn vcp(&mut self, code: u8) -> Result<Vcp, Fault>;
    /// Asks for the capabilities string (slow: a second or more).
    fn capabilities(&mut self) -> Option<String>;
    /// Waits a moment before asking again.
    fn pause(&mut self);
}

/// Runs `call` up to `tries` times, while its fault is one that can pass. It's told
/// whether this is another try: then it waits a moment first.
///
/// # Errors
///
/// The last try's.
pub fn with_tries<T>(
    tries: u8,
    mut call: impl FnMut(bool) -> Result<T, Fault>,
) -> Result<T, Fault> {
    let mut answer = call(false);
    for _ in 1..tries {
        if !matches!(answer, Err(Fault::Bus)) {
            break;
        }
        answer = call(true);
    }
    answer
}

/// One control's last value.
#[derive(Debug, Default)]
struct Held {
    value: Option<Vcp>,
    /// Rounds in a row without an answer.
    missed: u8,
}

impl Held {
    /// Whether it answered lately, or hasn't had its chances yet: only then is it asked
    /// more than once a round. A monitor without DDC/CI would cost a second of tries
    /// every few seconds otherwise.
    fn tries(&self) -> u8 {
        if self.missed < KEPT_ROUNDS { TRIES } else { 1 }
    }

    fn miss(&mut self) {
        self.missed = self.missed.saturating_add(1);
        if self.missed >= KEPT_ROUNDS {
            self.value = None;
        }
    }
}

/// What came of asking for one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// It answered, with a value or that it has none.
    Answered,
    Missed,
    Gone,
}

/// What's remembered of one monitor between rounds.
#[derive(Debug, Default)]
pub struct Memory {
    brightness: Held,
    contrast: Held,
    input: Held,
    power: Held,
    /// Capabilities don't change while it's connected: read once.
    caps: Option<Capabilities>,
    /// How often the capabilities were asked for. Not without end: some monitors never
    /// answer, and each try risks what [`crate::ddc_guard`] is about.
    caps_tried: u8,
}

impl Memory {
    /// Asks `r` for everything worth asking, and gives what's known now.
    pub fn round(&mut self, r: &mut dyn Reader) -> DdcState {
        let mut order = [CONTRAST_VCP, INPUT_VCP, POWER_VCP];
        let first = self.ask(r, BRIGHTNESS_VCP);
        // One that doesn't answer for its brightness rarely answers at all: only what its
        // capabilities list is still asked, the power mode first (in standby it may be
        // all a monitor answers).
        if first == Asked::Missed {
            order = [POWER_VCP, CONTRAST_VCP, INPUT_VCP];
        }
        let mut go_on = first != Asked::Gone;
        for code in order {
            let wanted = first == Asked::Answered || self.lists(code);
            if !(go_on && wanted) {
                self.held(code).miss();
                continue;
            }
            match self.ask(r, code) {
                Asked::Gone => go_on = false,
                Asked::Missed if first == Asked::Missed => go_on = false,
                Asked::Missed | Asked::Answered => {}
            }
            // Asleep: it won't answer the rest.
            if first == Asked::Missed
                && code == POWER_VCP
                && self.power.value.is_some_and(|v| low(v) != POWER_ON)
            {
                go_on = false;
            }
        }
        if go_on && first == Asked::Answered && self.caps.is_none() && self.caps_tried < TRIES {
            self.caps_tried += 1;
            self.caps = r.capabilities().map(|t| parse_capabilities(&t));
        }
        self.state()
    }

    /// A value was sent: until the monitor says otherwise, it has it.
    pub fn sent(&mut self, code: u8, raw: u32) {
        if let BRIGHTNESS_VCP | CONTRAST_VCP | INPUT_VCP | POWER_VCP = code
            && let Some(v) = &mut self.held(code).value
        {
            v.current = raw;
        }
    }

    /// The monitors woke up: values missed while they slept don't count.
    pub fn woke(&mut self) {
        for code in [BRIGHTNESS_VCP, CONTRAST_VCP, INPUT_VCP, POWER_VCP] {
            self.held(code).missed = 0;
        }
    }

    fn held(&mut self, code: u8) -> &mut Held {
        match code {
            BRIGHTNESS_VCP => &mut self.brightness,
            CONTRAST_VCP => &mut self.contrast,
            INPUT_VCP => &mut self.input,
            _ => &mut self.power,
        }
    }

    /// Whether its capabilities, if they were read, list `code` (the power mode counts
    /// even unlisted: some monitors leave it out and answer it).
    fn lists(&self, code: u8) -> bool {
        self.caps
            .as_ref()
            .is_some_and(|c| code == POWER_VCP || c.vcp.contains(&code))
    }

    fn ask(&mut self, r: &mut dyn Reader, code: u8) -> Asked {
        // The input and the power mode are choices, not ranges: their maximum means
        // nothing. A range whose maximum is 0 can't be shown or set.
        let range = matches!(code, BRIGHTNESS_VCP | CONTRAST_VCP);
        let tries = self.held(code).tries();
        let answer = with_tries(tries, |again| {
            if again {
                r.pause();
            }
            r.vcp(code)
        });
        let held = self.held(code);
        match answer {
            Ok(v) => {
                held.value = (!range || v.max > 0).then_some(v);
                held.missed = 0;
                Asked::Answered
            }
            Err(Fault::Unsupported) => {
                held.value = None;
                held.missed = 0;
                Asked::Answered
            }
            Err(Fault::Bus | Fault::Other) => {
                held.miss();
                Asked::Missed
            }
            Err(Fault::Gone) => {
                held.miss();
                Asked::Gone
            }
        }
    }

    fn state(&self) -> DdcState {
        let caps = self.caps.clone().unwrap_or_default();
        DdcState {
            brightness: self.brightness.value,
            contrast: self.contrast.value,
            input: self.input.value.map(low),
            power: self.power.value.map(low),
            inputs: caps.inputs,
            power_modes: caps.power_modes,
            mccs: caps.mccs,
            model: caps.model,
        }
    }
}

/// A choice's value: its low byte (some monitors fill the high one with junk).
fn low(v: Vcp) -> u16 {
    (v.current & 0xFF) as u16
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const CAPS: &str = "(vcp(10 12 60(0F 11) D6(01 04))mccs_ver(2.2))";

    /// A stand-in monitor: its values, and faults to give first.
    #[derive(Default)]
    struct Fake {
        values: HashMap<u8, Vcp>,
        faults: HashMap<u8, Vec<Fault>>,
        caps: Option<&'static str>,
        asked: Vec<u8>,
        caps_asked: usize,
        pauses: usize,
    }

    impl Fake {
        fn working() -> Self {
            let v = |current, max| Vcp { current, max };
            Self {
                values: [
                    (0x10, v(70, 100)),
                    (0x12, v(50, 100)),
                    (0x60, v(0x0F0F, 0)),
                    (0xD6, v(1, 0)),
                ]
                .into(),
                caps: Some(CAPS),
                ..Self::default()
            }
        }
    }

    impl Reader for Fake {
        fn vcp(&mut self, code: u8) -> Result<Vcp, Fault> {
            self.asked.push(code);
            if let Some(f) = self.faults.get_mut(&code).and_then(Vec::pop) {
                return Err(f);
            }
            self.values.get(&code).copied().ok_or(Fault::Bus)
        }
        fn capabilities(&mut self) -> Option<String> {
            self.caps_asked += 1;
            self.caps.map(str::to_owned)
        }
        fn pause(&mut self) {
            self.pauses += 1;
        }
    }

    #[test]
    fn a_garbled_answer_is_asked_again() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        f.faults.insert(0x10, vec![Fault::Bus, Fault::Bus]);
        let s = m.round(&mut f);
        assert_eq!(s.brightness.map(Vcp::percent), Some(70));
        assert_eq!(f.pauses, 2);
        assert_eq!(s.input, Some(0x0F));
        assert_eq!(s.inputs, vec![0x0F, 0x11]);
        assert_eq!(f.caps_asked, 1);
        // Known from then on.
        m.round(&mut f);
        assert_eq!(f.caps_asked, 1);
    }

    #[test]
    fn capabilities_are_asked_three_times_at_most() {
        let mut m = Memory::default();
        let mut f = Fake {
            caps: None,
            ..Fake::working()
        };
        for _ in 0..10 {
            m.round(&mut f);
        }
        assert_eq!(f.caps_asked, 3);
    }

    #[test]
    fn a_missed_round_keeps_the_values_for_a_while() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        let known = m.round(&mut f);
        f.values.clear();
        assert_eq!(m.round(&mut f), known);
        assert_eq!(m.round(&mut f), known);
        let gone = m.round(&mut f);
        assert!(!gone.responds());
        // By now it's asked once a round, and only for what tells it's back.
        f.asked.clear();
        m.round(&mut f);
        assert_eq!(f.asked, vec![0x10, 0xD6]);
        f.values = Fake::working().values;
        assert_eq!(m.round(&mut f), known);
    }

    #[test]
    fn in_standby_only_the_power_mode_is_asked() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        m.round(&mut f);
        f.values = [(0xD6, Vcp { current: 2, max: 0 })].into();
        f.asked.clear();
        let s = m.round(&mut f);
        assert_eq!(s.power, Some(2));
        assert_eq!(f.asked, vec![0x10, 0x10, 0x10, 0xD6]);
    }

    #[test]
    fn the_rest_is_read_when_brightness_isnt_answered() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        m.round(&mut f);
        f.values.remove(&0x10);
        for _ in 0..4 {
            m.round(&mut f);
        }
        let s = m.round(&mut f);
        assert_eq!(s.brightness, None);
        assert_eq!(s.contrast.map(Vcp::percent), Some(50));
        assert_eq!(s.input, Some(0x0F));
    }

    #[test]
    fn no_brightness_control_isnt_silence() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        f.faults.insert(0x10, vec![Fault::Unsupported]);
        let s = m.round(&mut f);
        assert_eq!(s.brightness, None);
        assert_eq!(s.contrast.map(Vcp::percent), Some(50));
        assert_eq!(f.asked, vec![0x10, 0x12, 0x60, 0xD6]);
    }

    #[test]
    fn a_range_up_to_zero_is_left_out() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        f.values.insert(0x10, Vcp { current: 0, max: 0 });
        let s = m.round(&mut f);
        assert_eq!(s.brightness, None);
        assert!(s.contrast.is_some());
        // A choice's maximum means nothing.
        assert_eq!(s.power, Some(1));
    }

    #[test]
    fn a_monitor_thats_gone_isnt_asked_further() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        let known = m.round(&mut f);
        f.faults.insert(0x12, vec![Fault::Gone]);
        f.asked.clear();
        assert_eq!(m.round(&mut f), known);
        assert_eq!(f.asked, vec![0x10, 0x12]);
    }

    #[test]
    fn a_sent_value_holds_through_a_missed_answer() {
        let mut m = Memory::default();
        let mut f = Fake::working();
        m.round(&mut f);
        m.sent(0x10, 30);
        f.values.clear();
        assert_eq!(m.round(&mut f).brightness.map(Vcp::percent), Some(30));
        // Asked again from the start once the monitors wake.
        for _ in 0..4 {
            m.round(&mut f);
        }
        m.woke();
        f.asked.clear();
        m.round(&mut f);
        assert_eq!(f.asked.iter().filter(|c| **c == 0x10).count(), 3);
    }

    #[test]
    fn faults_by_windows_code() {
        assert_eq!(Fault::from_code(0xC026_258B), Fault::Bus);
        assert_eq!(Fault::from_code(1460), Fault::Bus);
        assert_eq!(Fault::from_code(0xC026_2584), Fault::Unsupported);
        assert_eq!(Fault::from_code(0xC026_258D), Fault::Gone);
        assert_eq!(Fault::from_code(5), Fault::Other);
    }
}
