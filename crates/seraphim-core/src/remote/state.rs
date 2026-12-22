//! What a device is told about the show: enough to draw a screen itself, to the second.
//!
//! Never a path, a serial or a display's id, and to a Watch device only its own screen.

use serde::{Deserialize, Serialize};

use crate::show::{Clock, Mask, Screen, Section, Staged};

/// The format's version; the page is served by the same Seraphim, so they always agree.
pub const VERSION: u32 = 1;

/// What the media on a screen is: the first release draws none, only says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Picture,
    Video,
    Camera,
    Link,
}

/// A screen's layers, as drawn: bottom to top media, clock and message, mask, pattern.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Layers {
    pub clock: Option<Clock>,
    pub message: String,
    pub timer_white: bool,
    pub media: Option<MediaKind>,
    pub media_white: bool,
    pub mask: Option<Mask>,
    pub mask_white: bool,
    /// By its name in scripts (`color_bars`).
    pub pattern: Option<String>,
}

impl Layers {
    /// The layers of `s`'s own fields; `kind` says what its media is.
    pub fn of(s: &Screen, kind: impl FnOnce(&crate::show::Media) -> MediaKind) -> Self {
        Self {
            clock: s.clock.clone(),
            message: s.message.clone(),
            timer_white: s.timer_white,
            media: s.media.as_ref().map(kind),
            media_white: s.media_white,
            mask: s.mask,
            mask_white: s.mask_white,
            pattern: s.pattern.map(|p| p.name().into_owned()),
        }
    }
}

/// One screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenState {
    /// Its id in `seraphim.show.toml`, for the PC only: a display's holds its serial.
    #[serde(skip)]
    pub id: String,
    /// How a device names it: the display's number, or `V1` for a virtual screen.
    pub key: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub audience: bool,
    /// Black, whatever its layers are.
    pub blackout: bool,
    /// What the screen shows.
    pub live: Layers,
    /// Which sections are in Preview.
    pub staged: Staged,
    /// What the sections hold themselves: for one in Preview, what waits to go Live.
    pub own: Layers,
}

/// A soundboard button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundButton {
    /// Its number on the soundboard, from 1.
    pub number: usize,
    /// Its icon's name on the page: `ding`, `bells`, `announcement`, `playlist` or `sound`.
    pub icon: String,
    /// It has a sound to play.
    pub filled: bool,
    pub playing: bool,
    pub looping: bool,
}

/// The PC's sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Volume {
    pub percent: u8,
    pub muted: bool,
}

/// What happens by itself as a countdown ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CueState {
    pub heads_up: bool,
    pub times_up: bool,
    pub fade_out: bool,
}

/// The whole show, as a Control device gets it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    /// Local time less UTC on the PC, seconds, for the clock.
    pub utc_offset_secs: i32,
    /// The Show panel's Preview is on; off, everything is Live.
    pub preview_on: bool,
    /// The Show panel's Sync Settings is on: every display is set together.
    pub sync: bool,
    /// The panic button is on.
    pub panic: bool,
    pub cues: CueState,
    pub screens: Vec<ScreenState>,
    pub sounds: Vec<SoundButton>,
    pub music: bool,
    pub volume: Option<Volume>,
}

impl State {
    /// The screen a Watch device shows: the one chosen for it (`id`), if it's there; with
    /// none chosen, the audience's first, else the first of all.
    pub fn watched(&self, id: Option<&str>) -> Option<&ScreenState> {
        match id {
            Some(id) => self.screens.iter().find(|s| s.id == id),
            None => self
                .screens
                .iter()
                .find(|s| s.audience)
                .or_else(|| self.screens.first()),
        }
    }

    /// What a Watch device is sent: its screen as the audience sees it, and nothing of
    /// what waits in Preview, the other screens or the soundboard.
    #[must_use]
    pub fn for_watch(&self, id: Option<&str>) -> State {
        State {
            version: self.version,
            utc_offset_secs: self.utc_offset_secs,
            cues: self.cues,
            screens: self
                .watched(id)
                .map(|s| ScreenState {
                    name: String::new(),
                    staged: Staged::default(),
                    own: s.live.clone(),
                    ..s.clone()
                })
                .into_iter()
                .collect(),
            ..State::default()
        }
    }
}

impl ScreenState {
    /// `s` as a device is told of it; `key` is how the device names it.
    pub fn new(
        id: String,
        key: String,
        name: String,
        (width, height): (u32, u32),
        s: &Screen,
        kind: impl Fn(&crate::show::Media) -> MediaKind,
    ) -> Self {
        // Only what's in Preview differs from what shows; the page tells them apart by
        // `staged`.
        Self {
            id,
            key,
            name,
            width,
            height,
            audience: false,
            blackout: s.blackout,
            live: Layers::of(&s.live(), &kind),
            staged: s.staged,
            own: Layers::of(s, &kind),
        }
    }

    /// Whether anything waits in Preview.
    pub fn waiting(&self, section: Section) -> bool {
        self.staged.get(section)
            && match section {
                Section::Timer => self.own.clock.is_some() || !self.own.message.is_empty(),
                Section::Media => self.own.media.is_some(),
                Section::Mask => self.own.mask.is_some(),
                Section::Pattern => self.own.pattern.is_some(),
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::ClockMode;

    fn screen(id: &str, key: &str, s: &Screen) -> ScreenState {
        ScreenState::new(
            id.into(),
            key.into(),
            "Projector".into(),
            (1920, 1080),
            s,
            |_| MediaKind::Picture,
        )
    }

    fn state() -> State {
        let mut s = Screen {
            message: "Welcome".into(),
            ..Screen::default()
        };
        s.to_preview(Section::Timer);
        s.message = "Secret".into();
        s.clock = Some(Clock::new(ClockMode::Clock));
        let mut second = screen("EPS-2-SERIAL", "2", &s);
        second.audience = true;
        State {
            version: VERSION,
            preview_on: true,
            screens: vec![screen("DEL-1-SERIAL", "1", &Screen::default()), second],
            music: true,
            ..State::default()
        }
    }

    #[test]
    fn a_watch_device_gets_only_what_its_screen_shows() {
        let s = state();
        assert!(s.screens[1].waiting(Section::Timer));
        let json = serde_json::to_string(&s.for_watch(Some("EPS-2-SERIAL"))).unwrap();
        assert!(json.contains("Welcome"));
        for no in ["Secret", "SERIAL", "Projector", "\"key\":\"1\""] {
            assert!(!json.contains(no), "{no} in {json}");
        }
    }

    #[test]
    fn no_device_is_told_a_displays_id() {
        assert!(!serde_json::to_string(&state()).unwrap().contains("SERIAL"));
    }

    #[test]
    fn with_no_screen_chosen_it_watches_the_audiences() {
        let mut s = state();
        assert_eq!(s.watched(None).unwrap().key, "2");
        s.screens[1].audience = false;
        assert_eq!(s.watched(None).unwrap().key, "1");
        // Its display was unplugged: nothing, rather than another screen's show.
        assert_eq!(s.watched(Some("gone")), None);
        assert!(s.for_watch(Some("gone")).screens.is_empty());
    }
}
