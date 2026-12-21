//! The effects a camera can put on its own picture (Windows Studio Effects).

/// One effect, done by the camera's driver on the computer's NPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraEffect {
    /// The background blurred for privacy.
    BackgroundBlur,
    /// The background softly out of focus, as a portrait lens does.
    PortraitBlur,
    /// The eyes turned to the camera.
    EyeContact,
    /// The picture follows the person.
    AutoFraming,
}

impl CameraEffect {
    /// Every effect, in the menu's order.
    pub const ALL: [Self; 4] = [
        Self::BackgroundBlur,
        Self::PortraitBlur,
        Self::EyeContact,
        Self::AutoFraming,
    ];

    /// Its name in `seraphim.conf.toml`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::BackgroundBlur => "background_blur",
            Self::PortraitBlur => "portrait_blur",
            Self::EyeContact => "eye_contact",
            Self::AutoFraming => "auto_framing",
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of effects: those a camera offers, or those chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CameraEffects(u8);

impl CameraEffects {
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn has(self, e: CameraEffect) -> bool {
        self.0 & e.bit() != 0
    }

    /// With `e` too.
    #[must_use]
    pub const fn with(self, e: CameraEffect) -> Self {
        Self(self.0 | e.bit())
    }

    /// Those in `other` too.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// `e` turned on or off. The two blurs are one control of the camera's: turning one
    /// on turns the other off.
    #[must_use]
    pub const fn toggled(self, e: CameraEffect) -> Self {
        if self.has(e) {
            return Self(self.0 & !e.bit());
        }
        let other = match e {
            CameraEffect::BackgroundBlur => CameraEffect::PortraitBlur.bit(),
            CameraEffect::PortraitBlur => CameraEffect::BackgroundBlur.bit(),
            _ => 0,
        };
        Self(self.0 & !other | e.bit())
    }

    pub fn iter(self) -> impl Iterator<Item = CameraEffect> {
        CameraEffect::ALL.into_iter().filter(move |e| self.has(*e))
    }

    /// Reads a saved list (`background_blur, eye_contact`); unknown names are left out.
    pub fn parse(text: &str) -> Self {
        text.split(',')
            .filter_map(|n| CameraEffect::ALL.into_iter().find(|e| e.name() == n.trim()))
            .fold(Self::default(), |set, e| {
                if set.has(e) { set } else { set.toggled(e) }
            })
    }
}

impl std::fmt::Display for CameraEffects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, e) in self.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            f.write_str(e.name())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_reads_back() {
        // Every set reachable from the menu.
        let mut seen = vec![CameraEffects::default()];
        let mut i = 0;
        while i < seen.len() {
            for e in CameraEffect::ALL {
                let next = seen[i].toggled(e);
                if !seen.contains(&next) {
                    seen.push(next);
                }
            }
            i += 1;
        }
        for set in seen {
            assert_eq!(CameraEffects::parse(&set.to_string()), set);
            assert!(
                !(set.has(CameraEffect::BackgroundBlur) && set.has(CameraEffect::PortraitBlur))
            );
        }
    }

    #[test]
    fn unknown_names_are_left_out() {
        let set = CameraEffects::parse("sparkles, eye_contact,,");
        assert_eq!(set.iter().collect::<Vec<_>>(), [CameraEffect::EyeContact]);
    }

    #[test]
    fn one_blur_replaces_the_other_and_keeps_the_rest() {
        let set = CameraEffects::parse("background_blur, eye_contact");
        assert_eq!(
            set.toggled(CameraEffect::PortraitBlur).to_string(),
            "portrait_blur, eye_contact"
        );
    }
}
