//! Virtual screens: screens with no display behind them, A, B…, shown on the remote's
//! Watch devices (docs/proposals/virtual-screens.md).
//!
//! In the app one stands as a [`Monitor`] whose key ([`VirtualScreen::key`]) and display
//! name nothing on the desktop has, as a disconnected display's stand-in: its layers are
//! kept in the show under its id, and no window opens for it. It's never the main display:
//! Windows doesn't know of it.

use serde::{Deserialize, Serialize};

use crate::model::{ColorState, IRect, Mode, Monitor, MonitorKey, OutputTech, Rotation, TargetRef};
use crate::settings::{ImageFit, ScreenResolution};

/// A virtual screen's key's device path starts with this (no real one does).
const VIRTUAL: &str = "virtual:";
const REFRESH_MHZ: u32 = 60_000;
/// The most there can be.
const MOST: u32 = 16;
/// Longest name, in characters.
pub const MAX_NAME_CHARS: usize = 40;

/// Who chose how a virtual screen stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnedBy {
    #[default]
    Nobody,
    /// The device that shows it: another one turns it anew.
    Device,
    /// Somebody here, also back to landscape: it stays until its device is turned.
    Person,
}

impl TurnedBy {
    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde wants a reference")]
    fn is_nobody(&self) -> bool {
        *self == Self::Nobody
    }
}

/// One virtual screen, as saved in `seraphim.show.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct VirtualScreen {
    /// Its number, from 1: people see its [`letter`].
    pub number: u32,
    /// The user's name for it ("Lectern"); empty for none.
    pub name: String,
    /// How it stands, as a display's in Windows: upright, the devices that show it lying on
    /// their side turn its picture ([`Rotation::degrees`]).
    pub rotation: Rotation,
    #[serde(skip_serializing_if = "TurnedBy::is_nobody")]
    pub turned_by: TurnedBy,
    /// The display it's a live copy of, by its id in the show; `None` for a show of its
    /// own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    /// `None` until it's chosen: [`Self::resolution`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<ScreenResolution>,
    /// How its picture fills a device of another shape, and the desktop it duplicates fills
    /// it. Never Tile.
    pub fit: ImageFit,
}

/// [`VirtualScreen`] as it's read: up to v0.5.12 it was upright or not (`portrait`), with
/// quarter turns of the picture (`turned_deg`) beside.
#[derive(Deserialize)]
struct Saved {
    number: u32,
    #[serde(default)]
    name: String,
    rotation: Option<Rotation>,
    #[serde(default)]
    turned_by: TurnedBy,
    #[serde(default)]
    portrait: bool,
    #[serde(default)]
    turned_deg: u32,
    follows: Option<String>,
    resolution: Option<ScreenResolution>,
    #[serde(default = "whole")]
    fit: ImageFit,
}

impl From<Saved> for VirtualScreen {
    fn from(s: Saved) -> Self {
        let flipped = s.turned_deg % 360 >= 180;
        let before = match (s.portrait, flipped) {
            (false, false) => Rotation::Landscape,
            (true, false) => Rotation::Portrait,
            (false, true) => Rotation::LandscapeFlipped,
            (true, true) => Rotation::PortraitFlipped,
        };
        Self {
            number: s.number,
            name: s.name,
            rotation: s.rotation.unwrap_or(before),
            turned_by: s.turned_by,
            follows: s.follows,
            resolution: s.resolution,
            fit: s.fit,
        }
    }
}

/// Every virtual screen's fit at first: all of it, with bars.
fn whole() -> ImageFit {
    ImageFit::Fit
}

impl Default for VirtualScreen {
    fn default() -> Self {
        Self {
            number: 0,
            name: String::new(),
            turned_by: TurnedBy::Nobody,
            rotation: Rotation::default(),
            follows: None,
            resolution: None,
            fit: whole(),
        }
    }
}

/// `V` and its number: its id in the show's file, `state` and the devices' protocol.
/// People see its [`letter`].
pub fn id(number: u32) -> String {
    format!("V{number}")
}

/// How it's called, in the place of a display's number: A for the first.
pub fn letter(number: u32) -> char {
    char::from_u32(u32::from('A') + number.clamp(1, MOST) - 1).unwrap_or('A')
}

/// The id of the virtual screen called `letter`, in either case; `None` when it can't be one.
pub fn id_of_letter(letter: &str) -> Option<String> {
    let mut chars = letter.chars();
    let c = chars.next().filter(|_| chars.next().is_none())?;
    (1..=MOST)
        .find(|n| self::letter(*n) == c.to_ascii_uppercase())
        .map(id)
}

/// The letter of the virtual screen with this id (`V1`: `A`); `None` for any other id.
pub fn letter_of_id(screen: &str) -> Option<char> {
    (1..=MOST).find(|n| id(*n) == screen).map(letter)
}

/// The number of a virtual screen's key, if it's one.
pub fn number_of(key: &MonitorKey) -> Option<u32> {
    key.device_path
        .as_deref()?
        .strip_prefix(VIRTUAL)?
        .parse()
        .ok()
}

impl VirtualScreen {
    pub fn id(&self) -> String {
        id(self.number)
    }

    /// Its [`letter`], as text.
    pub fn letter(&self) -> String {
        letter(self.number).to_string()
    }

    /// Its key in the app: no make, model or serial.
    pub fn key(&self) -> MonitorKey {
        MonitorKey {
            pnp_id: String::new(),
            product: 0,
            serial: None,
            serial_str: None,
            device_path: Some(format!("{VIRTUAL}{}", self.number)),
        }
    }

    /// The one chosen. Else 1080p with a show of its own, which devices draw sharp anyway,
    /// and 720p for a copy, whose desktop is sent as video: 1080p takes twice as much.
    pub fn resolution(&self) -> ScreenResolution {
        self.resolution.unwrap_or(if self.follows.is_some() {
            ScreenResolution::P720
        } else {
            ScreenResolution::P1080
        })
    }

    /// Width and height, pixels: 16:9.
    pub fn size(&self) -> (i32, i32) {
        self.size_at(self.resolution())
    }

    /// How large the canvas draws it, in the displays' pixels: the same at any resolution,
    /// so its labels keep their room.
    pub fn tile(&self) -> (i32, i32) {
        self.size_at(ScreenResolution::P1080)
    }

    /// Its size at a resolution, as it stands.
    pub fn size_at(&self, at: ScreenResolution) -> (i32, i32) {
        let (long, short) = at.sides();
        let (long, short) = (long.cast_signed(), short.cast_signed());
        if self.rotation.is_portrait() {
            (short, long)
        } else {
            (long, short)
        }
    }

    /// It as a display at `at` (its top left corner), called `unnamed` when it has no
    /// name. Its number is 0, as a disconnected display's.
    pub fn monitor(&self, at: (i32, i32), unnamed: &str) -> Monitor {
        let (w, h) = self.size();
        Monitor {
            key: self.key(),
            number: 0,
            gdi_name: format!("{}{}", crate::profiles::STAND_IN, self.id()),
            target: TargetRef::default(),
            friendly_name: unnamed.to_owned(),
            device_path: String::new(),
            container_id: None,
            adapter_name: None,
            output: OutputTech::Other,
            via_usb: None,
            rect: IRect::new(at.0, at.1, w, h),
            primary: false,
            rotation: Rotation::default(),
            mode: Mode {
                width: w.unsigned_abs(),
                height: h.unsigned_abs(),
                refresh_mhz: REFRESH_MHZ,
            },
            scale_pct: None,
            scale_options: Vec::new(),
            mirror_of: None,
            nickname: (!self.name.is_empty()).then(|| self.name.clone()),
            size_override_mm: None,
            modes: Vec::new(),
            color: ColorState::default(),
            edid_raw: None,
            edid: None,
        }
    }
}

/// The lowest number none of `screens` has; `None` when there are as many as can be.
pub fn next_number(screens: &[VirtualScreen]) -> Option<u32> {
    (1..=MOST).find(|n| screens.iter().all(|s| s.number != *n))
}

/// What's read from a file made usable: numbers in range and each once, in order; none
/// follows another virtual screen; never tiled.
pub fn tidy(screens: &mut Vec<VirtualScreen>) {
    screens.sort_by_key(|s| s.number);
    screens.dedup_by_key(|s| s.number);
    screens.retain(|s| (1..=MOST).contains(&s.number));
    for s in screens {
        s.name = s.name.trim().chars().take(MAX_NAME_CHARS).collect();
        if s.follows.as_deref().is_some_and(crate::remote::is_virtual) {
            s.follows = None;
        }
        if s.fit == ImageFit::Tile {
            s.fit = whole();
        }
    }
}

/// Where the canvas has virtual screens of these sizes: one under the other from the
/// `displays`' top, right of those level with them, with a gap all round.
pub fn beside(displays: &[IRect], sizes: &[(i32, i32)]) -> Vec<IRect> {
    /// Room for the labels between.
    const GAP: i32 = 480;
    /// Between two of them, both one's size and the next's header.
    const UNDER: i32 = 600;
    let mut top = displays.iter().map(|r| r.y).min().unwrap_or(0);
    let bottom = top + sizes.iter().map(|&(_, h)| h + UNDER).sum::<i32>();
    let left = displays
        .iter()
        .filter(|r| r.y < bottom)
        .map(|r| r.x + r.w)
        .max()
        .map_or(0, |right| right + GAP);
    sizes
        .iter()
        .map(|&(w, h)| {
            let r = IRect::new(left, top, w, h);
            top += h + UNDER;
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(number: u32) -> VirtualScreen {
        VirtualScreen {
            number,
            ..Default::default()
        }
    }

    #[test]
    fn its_key_display_name_and_show_id_agree() {
        let s = VirtualScreen {
            name: "Lectern".into(),
            rotation: Rotation::Portrait,
            ..v(12)
        };
        assert_eq!(s.key().id(), "V12");
        assert!(crate::remote::is_virtual(&s.key().id()));
        assert_eq!(number_of(&s.key()), Some(12));
        let m = s.monitor((5, 6), "Screen L");
        assert_eq!(crate::profiles::stand_in_id(&m.gdi_name), Some("V12"));
        assert_eq!(m.rect, IRect::new(5, 6, 1080, 1920));
        assert_eq!(m.nickname.as_deref(), Some("Lectern"));
        assert_eq!(v(1).monitor((0, 0), "Screen L").nickname, None);
        assert_eq!(number_of(&crate::profiles::planned_key(1)), None);
    }

    #[test]
    fn each_has_a_letter_that_names_it() {
        assert_eq!((v(1).letter(), v(2).letter()), ("A".into(), "B".into()));
        for n in 1..=MOST {
            let l = v(n).letter();
            assert_eq!(id_of_letter(&l), Some(id(n)));
            assert_eq!(id_of_letter(&l.to_lowercase()), Some(id(n)));
        }
        for no in ["", "Z", "AB", "1"] {
            assert_eq!(id_of_letter(no), None, "{no}");
        }
    }

    #[test]
    fn a_new_one_takes_the_lowest_free_number() {
        assert_eq!(next_number(&[]), Some(1));
        assert_eq!(next_number(&[v(1), v(3)]), Some(2));
        let all: Vec<_> = (1..=MOST).map(v).collect();
        assert_eq!(next_number(&all), None);
    }

    #[test]
    fn a_hand_edited_list_is_made_usable() {
        let mut list = vec![
            VirtualScreen {
                follows: Some("V1".into()),
                ..v(2)
            },
            v(0),
            v(2),
            v(1000),
            VirtualScreen {
                follows: Some("DEL-1".into()),
                name: format!(" {}", "x".repeat(200)),
                fit: ImageFit::Tile,
                ..v(1)
            },
        ];
        tidy(&mut list);
        assert_eq!(list.iter().map(|s| s.number).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(list[0].follows.as_deref(), Some("DEL-1"));
        assert_eq!(list[0].name.chars().count(), MAX_NAME_CHARS);
        assert_eq!(list[1].follows, None);
        assert_eq!(list[0].fit, ImageFit::Fit);
    }

    #[test]
    fn a_copy_is_720p_until_1080p_is_chosen() {
        let own = v(1);
        assert_eq!(own.size(), (1920, 1080));
        let mut copy = VirtualScreen {
            follows: Some("DEL-1".into()),
            rotation: Rotation::Portrait,
            ..v(2)
        };
        assert_eq!(copy.size(), (720, 1280));
        assert_eq!(copy.tile(), (1080, 1920));
        copy.resolution = Some(ScreenResolution::P1080);
        assert_eq!(copy.size(), (1080, 1920));
    }

    #[test]
    fn how_it_stands_is_kept_and_read_from_older_files() {
        for r in [
            Rotation::Landscape,
            Rotation::Portrait,
            Rotation::LandscapeFlipped,
            Rotation::PortraitFlipped,
        ] {
            let s = VirtualScreen {
                rotation: r,
                ..v(1)
            };
            let text = toml::to_string(&s).unwrap();
            assert_eq!(toml::from_str::<VirtualScreen>(&text).unwrap(), s);
        }
        let old = |portrait: bool, turned: u32| {
            let text = format!("number = 1\nportrait = {portrait}\nturned_deg = {turned}");
            toml::from_str::<VirtualScreen>(&text).unwrap().rotation
        };
        assert_eq!(old(false, 0), Rotation::Landscape);
        assert_eq!(old(false, 180), Rotation::LandscapeFlipped);
        assert_eq!(old(true, 0), Rotation::Portrait);
        assert_eq!(old(true, 90), Rotation::Portrait);
        assert_eq!(old(true, 270), Rotation::PortraitFlipped);
    }

    #[test]
    fn they_stand_right_of_the_displays_and_touch_nothing() {
        let displays = [
            IRect::new(-1920, 100, 1920, 1080),
            IRect::new(0, 0, 2560, 1440),
        ];
        let r = beside(&displays, &[v(1).size(), v(2).size()]);
        assert_eq!(r[0].y, 0);
        assert!(r[0].x > 2560);
        assert_eq!(r[1].x, r[0].x);
        assert!(r[1].y > r[0].y + r[0].h);
        // One low enough that its labels have room leaves them where they'd be without it.
        let low = IRect::new(2560, 1700, 1280, 800);
        let with_low = [displays[0], displays[1], low];
        assert_eq!(beside(&with_low, &[v(1).size()])[0], r[0]);
        assert!(beside(&with_low, &[v(1).size(), v(2).size()])[0].x > low.right());
        assert_eq!(
            beside(&[], &[(1920, 1080)])[0],
            IRect::new(0, 0, 1920, 1080)
        );
    }
}
