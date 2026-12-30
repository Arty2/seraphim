//! For which device each virtual screen is turned to portrait or landscape.
//!
//! It's turned for the device that shows it alone. When several do, it stays as it is, also
//! while one of them is away for a moment.

use std::collections::HashMap;

use super::devices::DeviceId;

/// A device, for [`Turns::settle`].
#[derive(Debug, Clone, Copy)]
pub struct Holder<'a> {
    pub id: DeviceId,
    /// The virtual screen it has, there or not.
    pub screen: Option<&'a str>,
    pub connected: bool,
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

    /// Somebody turned `screen` here, which `devices` have: it stays so until one of them is
    /// turned.
    pub fn chosen(&mut self, screen: &str, devices: impl IntoIterator<Item = DeviceId>) {
        self.held.remove(screen);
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
            let has = |o: &Holder<'_>| o.id != d.id && o.screen == Some(screen);
            if devices.iter().any(|o| o.connected && has(o)) {
                continue;
            }
            let before = self.held.get(screen).copied().filter(|id| *id != d.id);
            let is_away = |id: DeviceId| devices.iter().any(|o| o.id == id && has(o));
            let first = match (self.waiting.get(&d.id), before) {
                (Some(false), _) => false,
                // The other one comes back.
                (_, Some(before)) if is_away(before) => continue,
                (Some(true), _) | (None, Some(_)) => true,
                // As it was when Seraphim was closed.
                (None, None) => {
                    self.held.insert(screen.to_owned(), d.id);
                    continue;
                }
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
    fn two() -> [DeviceId; 2] {
        let mut devices = Devices::default();
        ["a", "b"].map(|n| devices.join(n, TokenHash::of(n), 0, |_| true).unwrap())
    }

    fn at(id: DeviceId, screen: &str, connected: bool, portrait: bool) -> Holder<'_> {
        Holder {
            id,
            screen: Some(screen),
            connected,
            portrait,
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
        let [a, b] = two();
        let mut turns = Turns::default();
        turns.given(a);
        let alone = [at(a, "V1", true, true)];
        assert_eq!(turns.settle(&alone), turn(true, true));
        assert_eq!(turns.settle(&alone), []);
        turns.given(b);
        let both = [at(a, "V1", true, true), at(b, "V1", true, false)];
        assert_eq!(turns.settle(&both), []);
        // Gone for a moment, the first one finds it as it was.
        let away = [at(a, "V1", false, true), at(b, "V1", true, false)];
        assert_eq!(turns.settle(&away), []);
        assert_eq!(turns.settle(&both), []);
        // With another screen it's gone for good.
        let moved = [at(a, "V2", true, true), at(b, "V1", true, false)];
        assert_eq!(turns.settle(&moved), turn(false, true));
    }

    #[test]
    fn a_turn_waits_until_the_device_is_there_and_alone() {
        let [a, b] = two();
        let mut turns = Turns::default();
        let both = [at(a, "V1", true, true), at(b, "V1", true, false)];
        turns.stood(a, false);
        // Given it again meanwhile, it was turned all the same.
        turns.stood(a, true);
        assert_eq!(turns.settle(&both), []);
        let neither = [at(a, "V1", false, true), at(b, "V1", false, false)];
        assert_eq!(turns.settle(&neither), []);
        // Another one that isn't there doesn't matter to one that was turned.
        let other_away = [at(a, "V1", true, true), at(b, "V1", false, false)];
        assert_eq!(turns.settle(&other_away), turn(true, false));
    }

    #[test]
    fn what_is_chosen_here_stays_until_a_device_is_turned() {
        let [a, b] = two();
        let mut turns = Turns::default();
        let alone = [at(a, "V1", true, true)];
        // It isn't turned anew when Seraphim starts.
        assert_eq!(turns.settle(&alone), []);
        turns.stood(a, false);
        turns.chosen("V1", [a, b]);
        assert_eq!(turns.settle(&alone), []);
        turns.stood(a, false);
        assert_eq!(turns.settle(&alone), turn(true, false));
    }
}
