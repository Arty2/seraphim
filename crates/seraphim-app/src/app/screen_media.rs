//! Each screen's own media: what it is, how it lies and how it plays.
//!
//! The Show panel's fields (`Settings::test_pattern`, `pattern_image`, `pattern_video`,
//! `video_paused`) are the media of the screen it works on. The other screens' media are
//! kept in `screen_media`, and the two are swapped when the panel moves to another screen
//! ([`SeraphimApp::media_target`]). A screen not kept there shows the panel's, as every
//! screen does with Sync Settings on.

use egui::Context;
use seraphim_core::settings::{IMAGE_SCALE, MEDIA_OFFSET, VIDEO_VOLUME};
use seraphim_core::subtitles::Subtitles;

use super::SeraphimApp;
use super::media::{MediaLook, PatternImage};

/// The displays' one media with Sync Settings on, in `screen_media` and `media_of`: no
/// screen's id. Virtual screens still have their own.
const SYNCED: &str = "*";

/// One screen's media, kept while the Show panel works on another.
#[derive(Clone)]
pub(super) struct ScreenMedia {
    /// As the recent list names it; empty for none.
    name: String,
    /// The picture; the one before it while `name`'s is decoded.
    pub(super) picture: Option<PatternImage>,
    /// The video, link or camera, when it is one.
    video: Option<String>,
    pub(super) look: MediaLook,
    looping: bool,
    muted: bool,
    volume_pct: u32,
    subtitles: Subtitles,
    paused: bool,
}

/// One thing about how a screen's video plays ([`SeraphimApp::change_playing`]).
#[derive(Debug, Clone, Copy)]
pub(super) enum Change {
    Loop(bool),
    Mute(bool),
}

impl ScreenMedia {
    /// Its picture hasn't been decoded yet.
    fn waits_for(&self, name: &str) -> bool {
        self.name == name
            && self.video.is_none()
            && self.picture.as_ref().is_none_or(|p| p.name != name)
    }
}

/// A screen's media, wherever it's kept ([`SeraphimApp::media_set`]).
pub(super) struct MediaSet<'a> {
    pub(super) name: &'a str,
    pub(super) picture: Option<&'a PatternImage>,
    pub(super) video: Option<&'a str>,
    pub(super) look: MediaLook,
    pub(super) looping: bool,
    pub(super) muted: bool,
    pub(super) volume_pct: u32,
    pub(super) subtitles: &'a Subtitles,
    pub(super) paused: bool,
}

impl MediaSet<'_> {
    /// As `seraphim.show.toml` keeps it.
    fn record(&self) -> seraphim_core::show::Media {
        seraphim_core::show::Media {
            path: self.name.to_owned(),
            fit: self.look.fit,
            looping: self.looping,
            muted: self.muted,
            position_secs: 0.0,
            paused: false,
            scale_pct: self.look.scale_pct,
            offset: self.look.offset,
            rotation_deg: self.look.rotation_deg,
            flip: self.look.flip,
            volume_pct: self.volume_pct,
            subtitles: self.subtitles.clone(),
        }
    }

    /// For `seraphim-cli state`.
    /// `camera`: the name of the camera, or of the device that shares, that it is.
    pub(super) fn info(&self, camera: Option<String>) -> serde_json::Value {
        let kind = match (self.video, self.picture) {
            (Some(_), _) => "video",
            (None, Some(i)) if i.animation.is_some() => "animation",
            (None, Some(_)) => "picture",
            (None, None) => "none",
        };
        serde_json::json!({
            "kind": kind,
            "fit": self.look.fit,
            "scale_pct": self.look.scale_pct,
            // From the centre, screen pixels right and down; turned clockwise.
            "position": [self.look.offset.0, self.look.offset.1],
            "rotation_deg": self.look.rotation_deg,
            "mirror": self.look.flip,
            // A video's.
            "loop": self.looping,
            "muted": self.muted,
            "volume_pct": self.volume_pct,
            // A track's number, or that it's a file (its name is personal).
            "subtitles": match self.subtitles {
                Subtitles::Off => "off".to_owned(),
                Subtitles::Track(n) => format!("track {n}"),
                Subtitles::File(_) => "file".to_owned(),
            },
            "video_paused": self.paused,
            // The camera the media is, by name; null for anything else.
            "camera": camera,
        })
    }
}

impl SeraphimApp {
    /// The screen whose media `id` shows: its own, or for a joined screen the pair's
    /// leading one (the pair shows one picture). With Sync Settings on the displays have
    /// one together.
    pub(super) fn media_owner(&self, id: &str) -> String {
        if self.settings.ui.sync_screens && !seraphim_core::remote::is_virtual(id) {
            return SYNCED.to_owned();
        }
        self.monitors()
            .iter()
            .find(|m| m.key.id() == id)
            .and_then(|m| self.span_of(&m.key))
            .map_or_else(|| id.to_owned(), |s| s.slices[0].0.id())
    }

    /// Whether screen `id` shows the media the Show panel's fields are.
    pub(super) fn shows_panel_media(&self, id: &str) -> bool {
        !self.screen_media.contains_key(&self.media_owner(id))
    }

    /// Screen `id`'s media.
    pub(super) fn media_set(&self, id: &str) -> MediaSet<'_> {
        if let Some(k) = self.screen_media.get(&self.media_owner(id)) {
            return MediaSet {
                name: &k.name,
                picture: k.picture.as_ref(),
                video: k.video.as_deref(),
                look: k.look,
                looping: k.looping,
                muted: k.muted,
                volume_pct: k.volume_pct,
                subtitles: &k.subtitles,
                paused: k.paused,
            };
        }
        self.panel_set()
    }

    /// The media screen `id` shows now (`live`: [`seraphim_core::show::Show::live`]): not
    /// what waits in Next.
    pub(super) fn shown_set<'a>(
        &'a self,
        id: &str,
        live: &'a seraphim_core::show::Screen,
    ) -> MediaSet<'a> {
        let (picture, video, look) = self.media_shown(id, live, true);
        MediaSet {
            name: video
                .or_else(|| picture.map(|p| p.name.as_str()))
                .unwrap_or_default(),
            picture,
            video,
            look,
            ..self.media_set(id)
        }
    }

    /// Whether any screen has media picked, the Show panel's or its own.
    pub(super) fn any_media_picked(&self) -> bool {
        !self.settings.test_pattern.image.is_empty() || !self.screen_media.is_empty()
    }

    /// The Show panel's media.
    pub(super) fn panel_set(&self) -> MediaSet<'_> {
        let tp = &self.settings.test_pattern;
        MediaSet {
            name: &tp.image,
            picture: self.pattern_image.as_ref(),
            video: self.pattern_video.as_deref(),
            look: MediaLook::of(tp),
            looping: tp.video_loop,
            muted: tp.video_muted,
            volume_pct: tp.video_volume_pct,
            subtitles: &tp.subtitles,
            paused: self.video_paused,
        }
    }

    /// A copy of the Show panel's media, to keep for a screen.
    fn panel_media(&self) -> ScreenMedia {
        let tp = &self.settings.test_pattern;
        ScreenMedia {
            name: tp.image.clone(),
            picture: self.pattern_image.clone(),
            video: self.pattern_video.clone(),
            look: MediaLook::of(tp),
            looping: tp.video_loop,
            muted: tp.video_muted,
            volume_pct: tp.video_volume_pct,
            subtitles: tp.subtitles.clone(),
            paused: self.video_paused,
        }
    }

    /// The output windows showing the Show panel's media.
    pub(super) fn shown_outputs(&self) -> impl Iterator<Item = &super::outputs::Output> {
        self.outputs.iter().filter_map(|(g, o)| {
            self.screen_id(g)
                .is_some_and(|id| self.shows_panel_media(&id))
                .then_some(o)
        })
    }

    /// Each frame: the Show panel's fields are the media of the screen it works on.
    pub(super) fn follow_media_target(&mut self, ctx: &Context) {
        if let Some(m) = self.pattern_target() {
            self.media_target(ctx, &m.gdi_name);
        }
    }

    /// Makes the Show panel's media fields those of the screen `gdi`, keeping what they
    /// were for the screen they belonged to. A screen with none of its own starts with
    /// them as they are. No screen changes.
    pub(super) fn media_target(&mut self, ctx: &Context, gdi: &str) {
        let Some(id) = self.screen_id(gdi).map(|id| self.media_owner(&id)) else {
            return;
        };
        if self.media_of.as_ref() == Some(&id) {
            return;
        }
        self.load_others_media(ctx);
        // Any other screen still showing these fields keeps them before they change.
        self.keep_others_media();
        let was = self.media_of.replace(id.clone());
        if let Some(was) = was {
            let kept = self.panel_media();
            self.screen_media.insert(was, kept);
        }
        if let Some(k) = self.screen_media.remove(&id) {
            self.take_into_panel(k);
        }
    }

    /// The Show panel's fields become `k`.
    fn take_into_panel(&mut self, k: ScreenMedia) {
        let tp = &mut self.settings.test_pattern;
        tp.fit = k.look.fit;
        tp.scale_pct = k.look.scale_pct;
        (tp.offset_x, tp.offset_y) = k.look.offset;
        tp.rotation_deg = k.look.rotation_deg;
        tp.flip = k.look.flip;
        tp.video_loop = k.looping;
        tp.video_muted = k.muted;
        tp.video_volume_pct = k.volume_pct;
        tp.subtitles = k.subtitles;
        self.media_slot = tp.slot_of(&k.name).unwrap_or(self.media_slot);
        tp.image = k.name;
        self.pattern_image = k.picture;
        self.pattern_video = k.video;
        self.video_paused = k.paused;
        self.media_note = None;
    }

    /// A copy of the media screen `id` shows.
    pub(super) fn media_copy(&self, id: &str) -> ScreenMedia {
        self.screen_media
            .get(&self.media_owner(id))
            .cloned()
            .unwrap_or_else(|| self.panel_media())
    }

    /// Makes `media` screen `id`'s own. Not with Sync Settings on: the displays share one.
    pub(super) fn give_media(&mut self, id: &str, media: ScreenMedia) {
        if self.settings.ui.sync_screens && !seraphim_core::remote::is_virtual(id) {
            return;
        }
        if self.media_of.as_deref() == Some(id) {
            self.take_into_panel(media);
        } else {
            self.screen_media.insert(id.to_owned(), media);
        }
    }

    /// Preview's waiting things thrown away, and every section Live: no screen changes
    /// ([`seraphim_core::show::Show::drop_previews`]).
    pub(super) fn drop_previews(&mut self, ctx: &Context) {
        self.keep_on_air_media();
        let was = self.show.screens.clone();
        self.show.drop_previews();
        for (id, was) in &was {
            self.take_media_back(ctx, id, was);
        }
    }

    /// Screen `id`'s Media section (`was` before) is Live again with what the screen showed
    /// all along: that's its media then, not what was picked for Next meanwhile.
    pub(super) fn take_media_back(
        &mut self,
        ctx: &Context,
        id: &str,
        was: &seraphim_core::show::Screen,
    ) {
        let now = self.show.screen(id);
        let Some(media) = now.media.filter(|_| was.staged.media && !now.staged.media) else {
            return;
        };
        if was.on_air.media.as_ref() != Some(&media) {
            return;
        }
        let Some(kept) = self.on_air_media.get(id).cloned() else {
            return;
        };
        let mut own = self.media_copy(id);
        own.look = kept.look;
        own.subtitles = kept.subtitles;
        let name = media.path;
        let mut decode = None;
        if !name.is_empty() && name != own.name && Self::media_name_ok(&name) {
            let plays =
                seraphim_core::video::is_video(&name) || seraphim_core::video::is_stream(&name);
            own.video = plays.then(|| name.clone());
            own.picture = kept.picture.filter(|p| p.name == name);
            decode = (!plays && own.picture.is_none()).then(|| name.clone());
            own.name = name;
        }
        // Another screen still showing the panel's fields keeps them.
        self.keep_others_media();
        let owner = self.media_owner(id);
        if self.media_of.as_ref() != Some(&owner) && self.screen_media.contains_key(&owner) {
            self.screen_media.insert(owner, own);
        } else {
            self.take_into_panel(own);
        }
        if let Some(name) = decode {
            let path = self.media_path(&name);
            self.media_workers.picture(ctx, name, path);
        }
    }

    /// Each joined pair's media kept for the following screen too, before the displays or
    /// the pairs change: on its own then, it goes on showing it, not what it had before.
    pub(super) fn share_pair_media(&mut self) {
        let pairs: Vec<(String, String)> = self
            .joins
            .iter()
            .filter_map(|j| seraphim_core::join::span(j, self.monitors()))
            .map(|s| (s.slices[0].0.id(), s.slices[1].0.id()))
            .collect();
        for (lead, follow) in pairs {
            let shown = self.media_copy(&lead);
            self.give_media(&follow, shown);
        }
    }

    /// The cameras, and the devices that share, that are some screen's media, or the Show
    /// panel's: their sources.
    pub(super) fn cameras_used(&self) -> Vec<&str> {
        std::iter::once(self.settings.test_pattern.image.as_str())
            .chain(
                self.show
                    .screens
                    .iter()
                    .filter(|(_, s)| s.media.is_some() || s.on_air.media.is_some())
                    .map(|(id, _)| self.media_set(id).name),
            )
            .filter(|s| seraphim_core::video::is_live(s))
            .collect()
    }

    /// Screens showing the Show panel's media, but for the one it works on, keep it as
    /// their own, so what changes next is that one's alone. Not before each screen has its saved media back ([`Self::load_others_media`]).
    pub(super) fn keep_others_media(&mut self) {
        if !self.show_restored {
            return;
        }
        let with_media: Vec<String> = self
            .show
            .screens
            .iter()
            .filter(|(_, s)| s.media.is_some() || s.on_air.media.is_some())
            .map(|(id, _)| self.media_owner(id))
            .collect();
        // The panel hasn't opened yet: the fields are the first screen's with media.
        if self.media_of.is_none() {
            self.media_of = with_media
                .iter()
                .find(|id| !self.screen_media.contains_key(*id))
                .cloned();
        }
        for id in with_media {
            if self.media_of.as_ref() != Some(&id) && !self.screen_media.contains_key(&id) {
                let kept = self.panel_media();
                self.screen_media.insert(id, kept);
            }
        }
    }

    /// After a restart, or when a screen comes back: the screens whose media in
    /// `seraphim.show.toml` isn't the Show panel's get their own again, their pictures
    /// decoded on workers.
    pub(super) fn load_others_media(&mut self, ctx: &Context) {
        self.load_saved_media(ctx, |_| true);
    }

    /// [`Self::load_others_media`] for the screens `whose` says yes to. With Sync Settings
    /// on, the virtual screens' and the displays' one, as the last edited has it.
    fn load_saved_media(&mut self, ctx: &Context, whose: impl Fn(&str) -> bool) {
        if self.is_demo() {
            return;
        }
        // With Sync Settings on, the displays' one is a connected display's: they match.
        let synced = self.settings.ui.sync_screens.then(|| {
            let has = |id: &String| self.show.screens.get(id).is_some_and(|s| s.media.is_some());
            let last = self.show.last_edited.clone();
            let mut here = self.monitors().iter().map(|m| m.key.id());
            let last = last.filter(|l| here.any(|id| id == *l) && has(l));
            last.or_else(|| self.monitors().iter().map(|m| m.key.id()).find(has))
        });
        let panel = self.panel_set().record();
        let own: Vec<(String, seraphim_core::show::Media)> = self
            .show
            .screens
            .iter()
            // With nothing waiting in Next, what the screen still shows.
            .filter_map(|(id, s)| {
                // (Unnamed there, it's the panel's.)
                let on_air = s.on_air.media.as_ref().filter(|m| !m.path.is_empty());
                let m = s.media.as_ref().or(on_air)?;
                Some((id.clone(), m.clone()))
            })
            // By whose it is: a joined pair's leading screen's, or the displays' together.
            .filter_map(|(id, m)| {
                let owner = self.media_owner(&id);
                let its = if owner == SYNCED {
                    synced.as_ref().and_then(Option::as_ref) == Some(&id)
                } else {
                    owner == id
                };
                (its && whose(&id)).then_some((owner, m))
            })
            .filter(|(owner, m)| {
                // The same file laid or played another way is a screen's own too, and so
                // is nothing picked; saved by a version without media per screen, those
                // are the panel's. (The show file can be edited by hand.)
                let own = if m.saved_per_screen() {
                    (m.path.is_empty() || Self::media_name_ok(&m.path)) && *m != panel
                } else {
                    Self::media_name_ok(&m.path) && m.path != panel.path
                };
                own && self.media_of.as_ref() != Some(owner)
                    && !self.screen_media.contains_key(owner)
            })
            .collect();
        for (id, m) in own {
            let is_video = seraphim_core::video::is_video(&m.path);
            let path = self.media_path(&m.path);
            // As the Show panel's ([`Self::load_pattern_image`]): a video whose file is
            // gone isn't played, and one that's here is checked to be a video inside.
            let file = is_video && path.is_file();
            let video = file || seraphim_core::video::is_stream(&m.path);
            if file {
                self.media_workers.check_video(ctx, m.path.clone(), path);
            } else if !is_video && !m.path.is_empty() {
                self.media_workers.picture(ctx, m.path.clone(), path);
            }
            let scale_pct = if m.saved_per_screen() {
                m.scale_pct.clamp(*IMAGE_SCALE.start(), *IMAGE_SCALE.end())
            } else {
                seraphim_core::show::Media::picked().scale_pct
            };
            let within = |v: i32| v.clamp(*MEDIA_OFFSET.start(), *MEDIA_OFFSET.end());
            self.screen_media.insert(
                id,
                ScreenMedia {
                    video: video.then(|| m.path.clone()),
                    name: m.path,
                    picture: None,
                    look: MediaLook {
                        fit: m.fit,
                        scale_pct,
                        offset: (within(m.offset.0), within(m.offset.1)),
                        rotation_deg: m.rotation_deg % 360,
                        flip: m.flip,
                    },
                    looping: m.looping,
                    muted: m.muted,
                    volume_pct: m.volume_pct.min(*VIDEO_VOLUME.end()),
                    subtitles: m.subtitles,
                    paused: false,
                },
            );
        }
    }

    /// Whether another screen's picture `name` is still to come.
    pub(super) fn others_wait_for(&self, name: &str) -> bool {
        self.screen_media.values().any(|k| k.waits_for(name))
    }

    /// A picture decoded: the other screens waiting for it show it.
    pub(super) fn give_others(&mut self, ctx: &Context, picture: &PatternImage) {
        for k in self.screen_media.values_mut() {
            if k.waits_for(&picture.name) {
                k.picture = Some(picture.clone());
            }
        }
        self.turn_pattern_image(ctx);
        self.reopen_patterns(ctx);
    }

    /// File `name` turned out unreadable, or not what its name says: the other screens it
    /// was picked for show nothing, as the Show panel's does, not the media before it.
    pub(super) fn others_unreadable(&mut self, ctx: &Context, name: &str) {
        let mut any = false;
        for k in self.screen_media.values_mut() {
            if k.waits_for(name) {
                k.picture = None;
                any = true;
            } else if k.video.as_deref() == Some(name) {
                k.video = None;
                any = true;
            }
        }
        if any {
            tracing::warn!("another screen's media not read");
            self.reopen_patterns(ctx);
        }
    }

    /// With Sync Settings on, a display that isn't connected keeps the media saved for it.
    pub(super) fn keeps_saved_media(&self, id: &str) -> bool {
        self.settings.ui.sync_screens
            && !seraphim_core::remote::is_virtual(id)
            && !self.monitors().iter().any(|m| m.key.id() == id)
    }

    /// Each screen's media written into the show as it is, for `seraphim.show.toml`. Not
    /// before the saved ones are read from it ([`Self::restore_show`]). A display that
    /// keeps its saved one ([`Self::keeps_saved_media`]) is written only when media was
    /// just put on it: what that is has no name there yet.
    pub(super) fn record_media(&mut self) {
        if !self.show_restored {
            return;
        }
        let ids: Vec<String> = self
            .show
            .screens
            .iter()
            .filter(|(id, s)| {
                s.media.as_ref().is_some_and(|m| {
                    *m == seraphim_core::show::Media::picked() || !self.keeps_saved_media(id)
                })
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            let now = self.media_set(&id).record();
            if let Some(s) = self.show.screens.get_mut(&id) {
                s.media = Some(now);
            }
        }
    }

    /// Changes how screen `id`'s video plays, on every screen showing it.
    pub(super) fn change_playing(&mut self, ctx: &Context, id: &str, to: Change) {
        let owner = self.media_owner(id);
        let tp = &mut self.settings.test_pattern;
        let (looping, muted) = match self.screen_media.get_mut(&owner) {
            Some(k) => (&mut k.looping, &mut k.muted),
            None => (&mut tp.video_loop, &mut tp.video_muted),
        };
        match to {
            Change::Loop(on) => *looping = on,
            Change::Mute(on) => *muted = on,
        }
        self.reopen_patterns(ctx);
    }

    /// Pauses or plays the Show panel's media, on every screen showing it.
    pub(super) fn pause_shown(&mut self, paused: bool) {
        self.video_paused = paused;
        for o in self.shown_outputs() {
            o.win.set_video_paused(paused);
        }
    }

    /// Notes that screen `gdi`'s media paused or plays (it ended, say).
    pub(super) fn note_paused(&mut self, gdi: &str, paused: bool) {
        let owner = self.screen_id(gdi).map(|id| self.media_owner(&id));
        match owner.and_then(|id| self.screen_media.get_mut(&id)) {
            Some(k) => k.paused = paused,
            None => self.video_paused = paused,
        }
    }

    /// Pauses or plays screen `gdi`'s media, wherever it shows.
    pub(super) fn pause_on(&mut self, ctx: &Context, gdi: &str, paused: bool) {
        let owner = self.screen_id(gdi).map(|id| self.media_owner(&id));
        let Some(owner) = owner.filter(|id| self.screen_media.contains_key(id)) else {
            self.pause_shown(paused);
            if !paused {
                self.resume_shown(ctx);
            }
            return;
        };
        self.note_paused(gdi, paused);
        let mut showing = Vec::new();
        // No output window of its own, but Stop fades it too.
        if super::virtuals::is_virtual_name(gdi) {
            showing.push(gdi.to_owned());
        }
        for (g, o) in &self.outputs {
            if self
                .screen_id(g)
                .is_some_and(|id| self.media_owner(&id) == owner)
            {
                o.win.set_video_paused(paused);
                showing.push(g.clone());
            }
        }
        if !paused {
            self.resume_on(ctx, &showing);
        }
    }

    /// Where screen `id`'s video plays, if it's one with an end.
    pub(super) fn played(
        &self,
        id: &str,
        paused: bool,
    ) -> Option<seraphim_core::remote::state::Played> {
        let (_, o) = self
            .outputs
            .iter()
            .find(|(g, _)| self.screen_id(g).as_deref() == Some(id))?;
        let ms = |secs: f64| (secs * 1000.0) as u64;
        Some(seraphim_core::remote::state::Played {
            length_ms: Some(ms(o.win.video_length()?)),
            at_ms: ms(o.win.video_position()?),
            since_ms: (!paused).then(super::remote::now_ms),
        })
    }

    /// Sends the video screen `gdi` plays to `secs` from its start, on every screen
    /// showing it and every one in sync with it; whether it plays one that can be.
    pub(super) fn seek_on(&mut self, gdi: &str, secs: f64) -> bool {
        if self.seek_together(gdi, secs, false) {
            return true;
        }
        let plays = |o: &super::Output| o.win.video_length().is_some();
        if !self.outputs.get(gdi).is_some_and(plays) {
            return false;
        }
        let owner = |g: &str| self.screen_id(g).map(|id| self.media_owner(&id));
        let this = owner(gdi);
        for (g, o) in &self.outputs {
            if owner(g) == this {
                o.win.seek_video(secs);
            }
        }
        true
    }

    /// Playing again after Stop: the screens showing the Show panel's media come back
    /// from its black.
    pub(super) fn resume_shown(&mut self, ctx: &Context) {
        let shown: Vec<String> = self
            .timer_screens()
            .into_iter()
            .filter(|(_, id)| self.shows_panel_media(id))
            .map(|(gdi, _)| gdi)
            .collect();
        self.resume_on(ctx, &shown);
    }

    /// Playing again on `screens` (by display name): each comes back from Stop's black,
    /// and one still fading to it keeps its media.
    fn resume_on(&mut self, ctx: &Context, screens: &[String]) {
        if let Some((_, stopping)) = &mut self.video_stopping {
            stopping.retain(|g| !screens.contains(g));
            if stopping.is_empty() {
                self.video_stopping = None;
            }
        }
        for g in screens {
            self.resume_after_stop(ctx, g);
        }
    }

    /// Screen `from`'s own media goes to `to` with its sections (a planned display's,
    /// taken over by a connected one).
    pub(super) fn hand_over_media(&mut self, from: &str, to: &str) {
        let own = self.screen_media.remove(from);
        if self.media_of.as_deref() == Some(from) {
            self.screen_media.remove(to);
            self.media_of = Some(to.to_owned());
        } else if let Some(own) = own {
            // The panel's fields were `to`'s: it takes the ones handed over next frame.
            if self.media_of.as_deref() == Some(to) {
                self.media_of = None;
            }
            self.screen_media.insert(to.to_owned(), own);
        }
    }

    /// With Sync Settings on, the last edited display that just left has one still here
    /// stand for it ([`seraphim_core::show::Show::last_edited_left`]).
    pub(super) fn sync_left(&mut self) {
        if !self.settings.ui.sync_screens {
            return;
        }
        let here: Vec<String> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.key.id())
            .collect();
        self.show.last_edited_left(&here);
    }

    /// With Sync Settings on, displays that just connected (or stopped being a duplicate)
    /// match the others.
    pub(super) fn sync_arrived(&mut self, arrived: &[seraphim_core::model::MonitorKey]) {
        if !self.settings.ui.sync_screens || arrived.is_empty() {
            return;
        }
        let (here, new): (Vec<_>, Vec<_>) = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .partition(|m| !arrived.contains(&m.key));
        let Some(from_id) = here.first().map(|m| m.key.id()) else {
            return;
        };
        let new: Vec<String> = new.iter().map(|m| m.key.id()).collect();
        let from = self.show.screen(&from_id);
        let held = self.on_air_media.get(&from_id).cloned();
        for id in new {
            self.show.update(&id, |s| s.take_sections(&from));
            if let Some(h) = &held {
                self.on_air_media.insert(id, h.clone());
            }
        }
    }

    /// Sync Settings on or off. On: every screen takes this one's sections at once. Not
    /// from a virtual screen, which stays its own (a speaker's timer).
    pub(super) fn set_sync_screens(&mut self, ctx: &Context, gdi: &str, on: bool) {
        if super::virtuals::is_virtual_name(gdi) {
            return;
        }
        // Its media in the panel's fields, before they become every screen's.
        self.media_target(ctx, gdi);
        // A virtual screen still sharing them keeps them.
        self.keep_others_media();
        self.settings.ui.sync_screens = on;
        self.media_of = self.screen_id(gdi).map(|id| self.media_owner(&id));
        if on {
            self.screen_media
                .retain(|id, _| seraphim_core::remote::is_virtual(id));
            self.sync_screens(ctx, gdi);
            self.pause_shown(self.video_paused);
        } else {
            // Each screen keeps what it shows as its own from here; one that's away, what
            // was saved for it.
            let here: Vec<String> = self.monitors().iter().map(|m| m.key.id()).collect();
            self.load_saved_media(ctx, |id| !here.iter().any(|h| h == id));
            self.keep_others_media();
        }
    }

    /// With Sync Settings on, every other connected screen takes screen `gdi`'s sections
    /// (what waits in Preview too). Blackouts and audience marks stay each screen's own.
    pub(super) fn sync_screens(&mut self, ctx: &Context, gdi: &str) {
        if !self.settings.ui.sync_screens || super::virtuals::is_virtual_name(gdi) {
            return;
        }
        let Some(from_id) = self.screen_id(gdi) else {
            return;
        };
        let from = self.show.screen(&from_id);
        let held = self.on_air_media.get(&from_id).cloned();
        let others: Vec<(String, String)> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none() && m.gdi_name != gdi)
            .map(|m| (m.key.id(), m.gdi_name.clone()))
            .collect();
        // Set up while it isn't connected (or a mirror): one that matches it from here,
        // as only a connected one is matched when Seraphim starts.
        let connected = self
            .monitors()
            .iter()
            .any(|m| m.mirror_of.is_none() && m.key.id() == from_id);
        let edited = match others.first() {
            Some((id, _)) if !connected => id.clone(),
            _ => from_id,
        };
        self.show.last_edited = Some(edited);
        for (id, g) in others {
            let before = self.show.live(&id);
            self.show.update(&id, |s| s.take_sections(&from));
            match &held {
                Some(h) => self.on_air_media.insert(id.clone(), h.clone()),
                None => self.on_air_media.remove(&id),
            };
            self.refresh_output(ctx, &g);
            let after = self.show.live(&id);
            self.bars_changed(&g, &before, &after);
            self.restack_if_changed(ctx, &before, &id);
            // As on the screen edited: media put back lifts Stop's black.
            if before.media.is_none() && after.media.is_some() {
                self.resume_after_stop(ctx, &g);
            }
        }
    }
}
