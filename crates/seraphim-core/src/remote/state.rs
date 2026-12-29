//! What a device is told about the show: enough to draw a screen itself, to the second.
//!
//! Never a path, a serial or a display's id, and to a Watch device only its own screen.

use serde::{Deserialize, Serialize};

use crate::control::Request;
use crate::settings::{ImageFit, MediaFlip};
use crate::show::{Clock, Mask, Screen, Section, Staged};

/// The format's version; 0 before the app has told of the show.
///
/// The page always agrees, as the same Seraphim serves it. Other readers may be older or
/// newer: docs/devices-protocol.md says what a new version means.
pub const VERSION: u32 = 1;

/// What the media on a screen is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Picture,
    Video,
    Camera,
    Link,
}

/// A screen's media: which picture stands for it, how it lies and how it plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaState {
    pub kind: MediaKind,
    /// The still to draw it with ([`super::picture::Picture::id`]); none for a link or a
    /// camera, or until it's made.
    pub picture: Option<String>,
    /// The file a device plays it from itself ([`super::videos::id`]), for a video on the
    /// screen; none for anything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
    /// The media's own size, pixels; none until it's known.
    pub size: Option<(u32, u32)>,
    pub fit: ImageFit,
    pub size_pct: u32,
    /// Moved from the centre, screen pixels.
    pub offset: (i32, i32),
    pub rotation_deg: u32,
    pub flip: MediaFlip,
    /// Its place in the Show panel, 1 to 4.
    pub place: Option<usize>,
    pub paused: bool,
    pub looping: bool,
    pub muted: bool,
    pub volume_pct: u32,
    /// Where it plays; none for a picture, a camera, a live stream, or while no screen
    /// plays it.
    pub played: Option<Played>,
}

/// Where a video plays, told so that it needn't be told again while it simply plays on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Played {
    /// None when only the file itself says ([`super::videos::Counted`]).
    pub length_ms: Option<u64>,
    pub at_ms: u64,
    /// When it was at `at_ms`, by the PC's clock (ms since 1970); none while it's paused.
    pub since_ms: Option<u64>,
}

impl Played {
    /// Whether this is only `before` played on: about where it would be by now.
    ///
    /// The players tell their position up to half a second late, never early: a place
    /// further on than expected is the better one, and devices play by it.
    fn goes_on(&self, before: &Self, looping: bool) -> bool {
        /// Further ahead than this, the place told before was a late one.
        const AHEAD_MS: u64 = 100;
        const NEAR_MS: u64 = 1000;
        let (Some(now), Some(then)) = (self.since_ms, before.since_ms) else {
            return self == before;
        };
        if self.length_ms != before.length_ms {
            return false;
        }
        let mut due = before.at_ms.saturating_add(now.saturating_sub(then));
        // Round the end of a loop, just before and just after are close too.
        let round = self.length_ms.filter(|l| looping && *l > 0);
        if let Some(length) = round {
            due %= length;
        }
        let near = |ahead: u64, behind: u64| ahead <= AHEAD_MS || behind <= NEAR_MS;
        match round {
            Some(length) => {
                let ahead = (self.at_ms % length + length - due) % length;
                near(ahead, length - ahead)
            }
            None if self.at_ms >= due => self.at_ms - due <= AHEAD_MS,
            None => due - self.at_ms <= NEAR_MS,
        }
    }
}

/// One of the Media section's places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub kind: MediaKind,
    /// The file's name without its folder; empty for a link.
    pub name: String,
    pub picture: Option<String>,
}

/// A pattern to choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternChoice {
    /// Its name in scripts (`color_bars`, `07`).
    pub name: String,
    /// Your own's, from its file; none for the built-in ones, which the page names.
    pub label: Option<String>,
    pub picture: Option<String>,
}

/// A screen's layers, as drawn: bottom to top media, clock and message, mask, pattern.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Layers {
    pub clock: Option<Clock>,
    pub message: String,
    pub timer_white: bool,
    pub media: Option<MediaState>,
    pub media_white: bool,
    pub mask: Option<Mask>,
    pub mask_white: bool,
    /// By its name in scripts (`color_bars`).
    pub pattern: Option<String>,
    /// The still to draw it with.
    pub pattern_picture: Option<String>,
}

impl Layers {
    /// The layers of `s`'s own fields, with what `tell` knows of its media and pattern.
    fn of(s: &Screen, tell: &impl Tell, on_air: bool) -> Self {
        Self {
            clock: s.clock.clone(),
            message: s.message.clone(),
            timer_white: s.timer_white,
            media: s.media.is_some().then(|| tell.media(s, on_air)),
            media_white: s.media_white,
            mask: s.mask,
            mask_white: s.mask_white,
            pattern: s.pattern.map(|p| p.name().into_owned()),
            pattern_picture: s.pattern.and_then(|p| tell.pattern(p)),
        }
    }
}

/// What the app knows of a screen's media and patterns that its [`Screen`] doesn't say.
pub trait Tell {
    /// The media of `s`, which has some; `on_air`: as the screen shows it, else as it
    /// would go Live.
    fn media(&self, s: &Screen, on_air: bool) -> MediaState;
    /// The still for a pattern.
    fn pattern(&self, p: crate::patterns::Pattern) -> Option<String>;
}

fn whole() -> ImageFit {
    ImageFit::Fit
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls it with a reference"
)]
fn is_whole(f: &ImageFit) -> bool {
    *f == whole()
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls it with a reference"
)]
fn is_upright(deg: &u32) -> bool {
    *deg == 0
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
    /// Where its top left corner is on the PC's desktop, for a display: devices in control
    /// draw the layout by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<(i32, i32)>,
    /// The size of the display it's a copy of, for a virtual screen that follows one: the
    /// media is moved, and tiled, in that one's pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_of: Option<(u32, u32)>,
    /// How its picture fills a device of another shape, and its desktop fills it: a virtual
    /// screen's; `fit` when it isn't told.
    #[serde(default = "whole", skip_serializing_if = "is_whole")]
    pub fit: ImageFit,
    /// How a virtual screen stands, clockwise: 90 or 270 is upright, its longer side too. A
    /// device lying on its side turns the picture by it.
    #[serde(default, skip_serializing_if = "is_upright")]
    pub turned_deg: u32,
    pub audience: bool,
    /// A device may choose it, or be given it to show ([`crate::show::Show::is_open_to_devices`]).
    pub open: bool,
    /// Its live picture ([`State::streams`]), while nothing covers the desktop there; none
    /// for one devices can't have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop: Option<String>,
    /// The device's window is on the display it would show live, which would show itself
    /// ([`State::hold_back`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shows_itself: bool,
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

/// Seraphim's colors as Settings has them, `#rrggbb`: what's Live is the same red here
/// and there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub accent: String,
    /// What waits in Preview.
    pub next: String,
    pub live: String,
}

impl Default for Colors {
    fn default() -> Self {
        use crate::settings::Rgb;
        Self {
            accent: Rgb::CYAN.to_string(),
            next: Rgb::PREVIEW_GREEN.to_string(),
            live: Rgb::LIVE_RED.to_string(),
        }
    }
}

/// The whole show, as a Control device gets it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    /// Local time less UTC on the PC, seconds, for the clock and Debug's dates.
    pub utc_offset_secs: i32,
    /// The Show panel's Preview is on; off, everything is Live.
    pub preview_on: bool,
    /// The Show panel's Sync Settings is on: every display is set together.
    pub sync: bool,
    /// The panic button is on.
    pub panic: bool,
    pub cues: CueState,
    pub screens: Vec<ScreenState>,
    /// The Media section's places, left to right.
    pub places: Vec<Option<Place>>,
    pub patterns: Vec<PatternChoice>,
    pub sounds: Vec<SoundButton>,
    pub music: bool,
    pub volume: Option<Volume>,
    pub colors: Colors,
}

impl State {
    /// Keeps each video's place as `before` told it while it only plays on, so a state
    /// where nothing else happened equals the one before.
    pub fn settle(&mut self, before: &Self) {
        for s in &mut self.screens {
            let Some(old) = before.screens.iter().find(|b| b.key == s.key) else {
                continue;
            };
            for (new, old) in [(&mut s.live, &old.live), (&mut s.own, &old.own)] {
                let (Some(new), Some(old)) = (&mut new.media, &old.media) else {
                    continue;
                };
                if let (Some(n), Some(o)) = (new.played, old.played)
                    && n.goes_on(&o, new.looping)
                {
                    new.played = Some(o);
                }
            }
        }
    }

    /// The screen a Watch device shows: the one chosen for it (`id`), if it's there; with
    /// none chosen, the audience's first. Never one that isn't open to devices.
    pub fn watched(&self, id: Option<&str>) -> Option<&ScreenState> {
        let mut open = self.screens.iter().filter(|s| s.open);
        match id {
            Some(id) => open.find(|s| s.id == id),
            None => open.find(|s| s.audience),
        }
    }

    /// Nothing of what a screen shows or holds is told, unless devices may use it: only
    /// that it's there.
    pub fn seal(&mut self) {
        for s in self.screens.iter_mut().filter(|s| !s.open) {
            s.desktop = None;
            s.blackout = false;
            s.staged = Staged::default();
            s.live = Layers::default();
            s.own = Layers::default();
        }
    }

    /// Whether `r`, from a device, is about a screen devices may not use: the one it
    /// names, or any that turning Sync Settings on or off, or the panic button with no
    /// display marked for the audience, would change.
    pub fn is_shut_to(&self, r: &Request) -> bool {
        let all = match r {
            Request::SyncScreens { .. } | Request::SyncVideos { .. } => true,
            Request::Panic { .. } => {
                let display = |s: &ScreenState| !super::is_virtual(&s.key);
                !self.screens.iter().any(|s| s.audience && display(s))
            }
            _ => false,
        };
        let named = super::screen_of(r);
        self.screens
            .iter()
            .any(|s| !s.open && (all || named.as_deref() == Some(&*s.key)))
    }

    /// Takes the live pictures `ids` out: they'd show the window that shows them, over and
    /// over.
    pub fn hold_back(&mut self, ids: &std::collections::HashSet<String>) {
        for s in &mut self.screens {
            if s.desktop.as_ref().is_some_and(|d| ids.contains(d)) {
                s.desktop = None;
                s.shows_itself = true;
            }
        }
    }

    /// Whether a device sent this state may have the live picture `id`.
    pub fn streams(&self, id: &str) -> bool {
        self.screens
            .iter()
            .any(|s| s.desktop.as_deref() == Some(id))
    }

    /// What a Watch device is sent: its screen as the audience sees it, and nothing of
    /// what waits in Preview, the other screens or the soundboard.
    #[must_use]
    pub fn for_watch(&self, id: Option<&str>) -> State {
        State {
            version: self.version,
            utc_offset_secs: self.utc_offset_secs,
            // Its video goes silent then, as the PC does.
            panic: self.panic,
            cues: self.cues,
            colors: self.colors.clone(),
            screens: self
                .watched(id)
                .map(|s| ScreenState {
                    name: String::new(),
                    at: None,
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

impl State {
    /// Whether a device sent this state may play the video `id`: a screen shows it now.
    pub fn plays(&self, id: &str) -> bool {
        let video = |s: &ScreenState| s.live.media.as_ref()?.video.clone();
        self.screens.iter().any(|s| video(s).as_deref() == Some(id))
    }

    /// Whether a device sent this state may have the picture `id`.
    pub fn draws(&self, id: &str) -> bool {
        let is = |p: &Option<String>| p.as_deref() == Some(id);
        let layers =
            |l: &Layers| is(&l.pattern_picture) || l.media.as_ref().is_some_and(|m| is(&m.picture));
        self.screens
            .iter()
            .any(|s| layers(&s.live) || layers(&s.own))
            || self.places.iter().flatten().any(|p| is(&p.picture))
            || self.patterns.iter().any(|p| is(&p.picture))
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
        tell: &impl Tell,
    ) -> Self {
        // Only what's in Preview differs from what shows; the page tells them apart by
        // `staged`.
        Self {
            id,
            key,
            name,
            width,
            height,
            at: None,
            copy_of: None,
            fit: whole(),
            turned_deg: 0,
            audience: false,
            open: false,
            desktop: None,
            shows_itself: false,
            blackout: s.blackout,
            live: Layers::of(&s.live(), tell, true),
            staged: s.staged,
            own: Layers::of(s, tell, false),
        }
    }

    /// Whether the desktop is what's to be seen on it, but for a mask's bars.
    pub fn shows_desktop(&self) -> bool {
        let l = &self.live;
        let covered = self.blackout
            || l.clock.is_some()
            || !l.message.is_empty()
            || l.media.is_some()
            || l.pattern.is_some();
        !covered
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

    #[test]
    fn a_fit_and_a_turn_are_told_only_when_there_are_some() {
        let s = screen("a", "V1", &Screen::default());
        let told = serde_json::to_value(&s).unwrap();
        assert!(told.get("fit").is_none() && told.get("turned_deg").is_none());
        let s = ScreenState {
            fit: ImageFit::Cover,
            turned_deg: 90,
            ..s
        };
        let told = serde_json::to_value(&s).unwrap();
        assert_eq!(
            (&told["fit"], &told["turned_deg"]),
            (&"cover".into(), &90.into())
        );
        assert_eq!(told["width"], 1920);
        let back: ScreenState = serde_json::from_value(told).unwrap();
        assert_eq!((back.fit, back.turned_deg), (s.fit, s.turned_deg));
    }

    fn screen(id: &str, key: &str, s: &Screen) -> ScreenState {
        ScreenState::new(
            id.into(),
            key.into(),
            "Projector".into(),
            (1920, 1080),
            s,
            &Stills,
        )
    }

    /// Media drawn with `live` or `next`, a pattern with its own name.
    struct Stills;
    impl Tell for Stills {
        fn media(&self, _: &Screen, on_air: bool) -> MediaState {
            MediaState {
                kind: MediaKind::Picture,
                picture: Some(if on_air { "live" } else { "next" }.into()),
                video: Some(if on_air { "live" } else { "next" }.into()),
                size: Some((400, 300)),
                fit: ImageFit::Fit,
                size_pct: 100,
                offset: (0, 0),
                rotation_deg: 0,
                flip: MediaFlip::None,
                place: Some(1),
                paused: false,
                looping: false,
                muted: false,
                volume_pct: 100,
                played: None,
            }
        }
        fn pattern(&self, p: crate::patterns::Pattern) -> Option<String> {
            Some(p.name().into_owned())
        }
    }

    #[test]
    fn a_video_playing_on_is_no_news() {
        let at = |at_ms, since_ms| Played {
            length_ms: Some(60_000),
            at_ms,
            since_ms,
        };
        let told = at(10_000, Some(0));
        for (now, looping, on) in [
            (at(14_400, Some(5_000)), false, true),
            (at(15_080, Some(5_000)), false, true),
            // Told late before: this is where it really is.
            (at(15_400, Some(5_000)), false, false),
            (at(15_400, Some(5_000)), true, false),
            (at(15_000, Some(5_000)), true, true),
            // A seek, a pause, another video.
            (at(30_000, Some(5_000)), false, false),
            (at(15_000, None), false, false),
            (
                Played {
                    length_ms: Some(61_000),
                    ..at(15_000, Some(5_000))
                },
                false,
                false,
            ),
            // Round again: at 0:01 after 51 s, or still just before its end.
            (at(600, Some(51_000)), true, true),
            (at(59_800, Some(50_300)), true, true),
            (at(600, Some(51_000)), false, false),
        ] {
            assert_eq!(now.goes_on(&told, looping), on, "{now:?} {looping}");
        }
        assert!(at(5, None).goes_on(&at(5, None), false));
        assert!(!at(900, None).goes_on(&at(5, None), false));
    }

    #[test]
    fn settling_keeps_the_place_already_told() {
        let with = |at_ms, since_ms| {
            let mut s = state();
            let mut m = Stills.media(&Screen::default(), true);
            m.played = Some(Played {
                length_ms: Some(60_000),
                at_ms,
                since_ms: Some(since_ms),
            });
            s.screens[0].live.media = Some(m.clone());
            s.screens[0].own.media = Some(m);
            s
        };
        let before = with(0, 1_000);
        let mut on = with(4_700, 6_000);
        on.settle(&before);
        assert_eq!(on, before);
        let mut jumped = with(30_000, 6_000);
        jumped.settle(&before);
        assert_eq!(jumped, with(30_000, 6_000));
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
        second.open = true;
        second.at = Some((1920, 0));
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
        for no in ["Secret", "SERIAL", "Projector", "\"key\":\"1\"", "\"at\""] {
            assert!(!json.contains(no), "{no} in {json}");
        }
    }

    #[test]
    fn a_watch_device_gets_only_its_screens_pictures() {
        let mut s = Screen {
            media: Some(crate::show::Media::picked()),
            ..Screen::default()
        };
        s.to_preview(Section::Media);
        s.media = Some(crate::show::Media::picked());
        let other = Screen {
            pattern: Some(crate::patterns::Pattern::Grid),
            ..Screen::default()
        };
        let all = State {
            screens: vec![
                ScreenState {
                    open: true,
                    ..screen("a", "1", &s)
                },
                screen("b", "2", &other),
            ],
            places: vec![
                None,
                Some(Place {
                    kind: MediaKind::Picture,
                    name: "b.png".into(),
                    picture: Some("place".into()),
                }),
            ],
            ..State::default()
        };
        for id in ["live", "next", "grid", "place"] {
            assert!(all.draws(id), "{id}");
        }
        let watch = all.for_watch(Some("a"));
        assert!(watch.draws("live"));
        // What waits in Next isn't played on any device, a Control one either.
        assert!(watch.plays("live") && all.plays("live"));
        assert!(!watch.plays("next") && !all.plays("next") && !all.plays(""));
        for id in ["next", "grid", "place", ""] {
            assert!(!watch.draws(id), "{id}");
        }
    }

    #[test]
    fn a_window_isnt_shown_the_display_its_on() {
        let mut one = screen("a", "1", &Screen::default());
        one.desktop = Some("one".into());
        let mut two = screen("b", "2", &Screen::default());
        two.desktop = Some("two".into());
        let mut s = State {
            screens: vec![one, two],
            ..State::default()
        };
        s.hold_back(&["one".to_owned()].into());
        assert!(!s.streams("one") && s.streams("two"));
        assert!(s.screens[0].shows_itself && !s.screens[1].shows_itself);
    }

    #[test]
    fn the_desktop_shows_only_where_nothing_covers_it() {
        let shows = |s: Screen| screen("a", "1", &s).shows_desktop();
        assert!(shows(Screen::default()));
        assert!(shows(Screen {
            mask: Some(Mask::Aspect { w: 4, h: 3 }),
            ..Screen::default()
        }));
        assert!(!shows(Screen {
            blackout: true,
            ..Screen::default()
        }));
        assert!(!shows(Screen {
            message: "Welcome".into(),
            ..Screen::default()
        }));
        let mut s = state();
        s.screens[1].desktop = Some("abc".into());
        assert!(s.for_watch(None).streams("abc"));
        assert!(!s.for_watch(Some("gone")).streams("abc"));
    }

    #[test]
    fn no_device_is_told_a_displays_id() {
        assert!(!serde_json::to_string(&state()).unwrap().contains("SERIAL"));
    }

    #[test]
    fn with_no_screen_chosen_it_watches_the_audiences() {
        let mut s = state();
        assert_eq!(s.watched(None).unwrap().key, "2");
        // Not the first display, which the audience doesn't see: chosen for it or not.
        s.screens[1].open = false;
        s.screens[1].audience = false;
        assert_eq!(s.watched(None), None);
        assert_eq!(s.watched(Some("DEL-1-SERIAL")), None);
        // A virtual screen is open though the audience doesn't see it: it may have notes for
        // the speaker, so only by choice.
        s.screens[0].open = true;
        assert_eq!(s.watched(None), None);
        assert_eq!(s.watched(Some("DEL-1-SERIAL")).unwrap().key, "1");
        // Its display was unplugged: nothing, rather than another screen's show.
        assert_eq!(s.watched(Some("gone")), None);
        assert!(s.for_watch(Some("gone")).screens.is_empty());
    }

    #[test]
    fn a_shut_screen_tells_nothing_and_isnt_set_through_another() {
        let shown = Screen {
            message: "Secret".into(),
            blackout: true,
            ..Screen::default()
        };
        let mut state = State {
            screens: vec![screen("a", "1", &shown), screen("b", "2", &shown)],
            ..State::default()
        };
        state.screens[1].open = true;
        state.seal();
        assert!(!state.screens[0].blackout);
        assert_eq!(state.screens[0].live, Layers::default());
        assert_eq!(state.screens[0].own, Layers::default());
        assert_eq!(state.screens[1].live.message, "Secret");

        let shut = |words: &str| {
            let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
            state.is_shut_to(&crate::control::parse(&words).unwrap())
        };
        assert!(shut("clear 1") && shut("sync settings 2 on"));
        assert!(shut("panic"), "no display marked: it's for all");
        state.screens[1].key = "V1".into();
        state.screens[1].audience = true;
        let panic = crate::control::parse(&["panic".to_owned()]).unwrap();
        assert!(state.is_shut_to(&panic), "only a virtual screen marked");
        state.screens[1].key = "2".into();
        state.screens[1].audience = false;
        let shut = |words: &str| {
            let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
            state.is_shut_to(&crate::control::parse(&words).unwrap())
        };
        assert!(!shut("clear 2") && !shut("volume 30") && !shut("blackout others 2"));
        state.screens[1].audience = true;
        assert!(!state.is_shut_to(&panic));
        state.screens[0].open = true;
        let sync = ["sync", "settings", "2", "on"].map(str::to_owned);
        assert!(!state.is_shut_to(&crate::control::parse(&sync).unwrap()));
    }
}
