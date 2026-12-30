//! For which device each virtual screen is turned to portrait or landscape.
//!
//! It's turned for the device that shows it alone. When several do, it stays as it is, also
//! while one of them is away for less than [`AWAY_SECS`].

use std::collections::HashMap;

use super::devices::DeviceId;

/// A device that's gone longer no longer shows its screen: a restart or a Wi-Fi drop is
/// shorter.
pub const AWAY_SECS: i64 = 60;

/// A device, for [`Turns::settle`].
#[derive(Debug, Clone, Copy)]
pub struct Holder<'a> {
    pub id: DeviceId,
    /// The virtual screen it has, there or not.
    pub screen: Option<&'a str>,
    pub connected: bool,
    /// Connected less than [`AWAY_SECS`] ago, or now.
    pub is_near: bool,
    pub portrait: bool,
}

/// A screen to turn now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub screen: String,
    pub portrait: bool,
    /// The device was only given the screen, not turned: one that was set up stays.
    pub first: bool,
}

#[derive(Debug, Default)]
pub struct Turns {
    /// Those whose screen is still to be turned, and whether they only were given it.
    waiting: HashMap<DeviceId, bool>,
    /// The device each screen was last turned for.
    held: HashMap<String, DeviceId>,
}

impl Turns {
    /// The device has another screen from now on.
    pub fn given(&mut self, id: DeviceId) {
        self.waiting.insert(id, true);
    }

    /// The device was turned, or said for the `first` time how it stands.
    pub fn stood(&mut self, id: DeviceId, first: bool) {
        *self.waiting.entry(id).or_insert(true) &= first;
    }

    /// Somebody turned the screen here that these `devices` have: it stays so until one of
    /// them is turned.
    pub fn chosen(&mut self, devices: impl IntoIterator<Item = DeviceId>) {
        for id in devices {
            self.waiting.remove(&id);
        }
    }

    /// What's to be turned, with all the `devices` that are known.
    pub fn settle(&mut self, devices: &[Holder<'_>]) -> Vec<Turn> {
        self.waiting
            .retain(|id, _| devices.iter().any(|d| d.id == *id));
        let mut turns = Vec::new();
        for d in devices.iter().filter(|d| d.connected) {
            let Some(screen) = d.screen else {
                continue;
            };
            let shares = |o: &Holder<'_>| o.id != d.id && o.is_near && o.screen == Some(screen);
            if devices.iter().any(shares) {
                continue;
            }
            let is_held = self.held.get(screen) == Some(&d.id);
            let first = match self.waiting.get(&d.id) {
                None if is_held => continue,
                Some(first) => *first,
                None => true,
            };
            self.waiting.remove(&d.id);
            self.held.insert(screen.to_owned(), d.id);
            turns.push(Turn {
                screen: screen.to_owned(),
                portrait: d.portrait,
                first,
            });
        }
        turns
    }
}

#[cfg(test)]
mod tests {
    use super::super::devices::{Devices, TokenHash};
    use super::*;

    /// A monitor in portrait and a phone.
    fn two() -> (Holder<'static>, Holder<'static>) {
        let mut devices = Devices::default();
        let [a, b] = ["a", "b"].map(|n| devices.join(n, TokenHash::of(n), 0, |_| true).unwrap());
        (at(a, "V1", true), at(b, "V1", false))
    }

    fn at(id: DeviceId, screen: &str, portrait: bool) -> Holder<'_> {
        Holder {
            id,
            screen: Some(screen),
            connected: true,
            is_near: true,
            portrait,
        }
    }

    /// Not connected, and for how long.
    fn away(holder: Holder<'_>, is_near: bool) -> Holder<'_> {
        Holder {
            connected: false,
            is_near,
            ..holder
        }
    }

    fn turn(portrait: bool, first: bool) -> Vec<Turn> {
        let screen = "V1".to_owned();
        vec![Turn {
            screen,
            portrait,
            first,
        }]
    }

    #[test]
    fn a_screen_is_turned_for_the_device_that_is_alone_with_it() {
        let (a, b) = two();
        let mut turns = Turns::default();
        turns.given(a.id);
        assert_eq!(turns.settle(&[a]), turn(true, true));
        assert_eq!(turns.settle(&[a]), []);
        turns.given(b.id);
        assert_eq!(turns.settle(&[a, b]), []);
        // Gone for a moment, the first one finds it as it was.
        assert_eq!(turns.settle(&[away(a, true), b]), []);
        assert_eq!(turns.settle(&[a, b]), []);
        // Gone for good, or with another screen, it doesn't count.
        assert_eq!(turns.settle(&[away(a, false), b]), turn(false, true));
        assert_eq!(turns.settle(&[a, b]), []);
        let moved = at(b.id, "V2", false);
        assert_eq!(turns.settle(&[a, moved])[0], turn(true, true)[0]);
    }

    #[test]
    fn a_turn_waits_until_the_device_is_there_and_alone() {
        let (a, b) = two();
        let mut turns = Turns::default();
        turns.stood(a.id, false);
        // Said again meanwhile, it was turned all the same.
        turns.stood(a.id, true);
        assert_eq!(turns.settle(&[a, b]), []);
        assert_eq!(turns.settle(&[a, away(b, true)]), []);
        assert_eq!(turns.settle(&[away(a, false), away(b, false)]), []);
        assert_eq!(turns.settle(&[a, away(b, false)]), turn(true, false));
    }

    #[test]
    fn what_is_chosen_here_drops_a_turn_that_waits() {
        let (a, b) = two();
        let mut turns = Turns::default();
        turns.stood(a.id, false);
        turns.chosen([a.id, b.id]);
        // As one that's given it, which leaves what a person chose.
        assert_eq!(turns.settle(&[a]), turn(true, true));
        turns.stood(a.id, false);
        assert_eq!(turns.settle(&[a]), turn(true, false));
    }
}
