//! Play in Sync: displays whose videos are as long play them together.
//!
//! Every frame the videos mpv plays are put in groups by their length, and each group has
//! a [`Clock`] its players keep with by themselves ([`seraphim_core::video_sync`]). What
//! changes one member (its button, a key on its display, a device, the command line) is
//! seen here as a member that differs from its group's clock, and goes to the others.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Instant;

use egui::Context;
use seraphim_core::show::Section;
use seraphim_core::video_sync::{Clock, Track, groups};

use super::screen_media::Change;
use super::{Command, ScreenEdit, SeraphimApp};

/// A group made this soon after its video began starts it over, together, seconds.
const JUST_BEGUN: f64 = 2.0;

/// The videos in sync, and what's remembered between frames.
#[derive(Default)]
pub(super) struct VideoSync {
    groups: Vec<Group>,
    /// The display Play in Sync was turned on from: the others go to its place, and its
    /// sound is the one kept.
    lead: Option<String>,
    /// Whose sound was looked at when they joined, by media owner and name: one unmuted
    /// since stays so. Personal (names): never in logs.
    heard: HashSet<(String, String)>,
    /// The displays Stop stopped together, for Play to bring back together.
    stopped: BTreeSet<String>,
}

struct Group {
    /// Its displays, by display name, and which of their videos it is
    /// ([`seraphim_win::video::Told::playing`]).
    members: BTreeMap<String, u32>,
    clock: Clock,
}

/// A display's video that could be in a group.
struct Playing {
    gdi: String,
    id: String,
    playing: u32,
    track: Track,
    at: (f64, Instant),
}

/// Whether a display's video is in sync.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InSync {
    /// Play in Sync is off, or the display shows no video.
    No,
    /// With the displays of these numbers.
    With(Vec<u32>),
    /// It could be but isn't: why, as a text's id.
    Not(&'static str),
}

impl SeraphimApp {
    /// Play in Sync on or off, from display `gdi`.
    pub(super) fn set_sync_videos(&mut self, ctx: &Context, gdi: &str, on: bool) {
        self.settings.ui.sync_videos = on;
        self.video_sync.lead = Some(gdi.to_owned());
        ctx.request_repaint();
    }

    /// Each frame: the groups as they are now, and every member with its group.
    pub(super) fn sync_videos(&mut self, ctx: &Context) {
        let before: BTreeSet<String> = self
            .video_sync
            .groups
            .iter()
            .flat_map(|g| g.members.keys().cloned())
            .collect();
        if self.settings.ui.sync_videos {
            self.play_stopped(ctx);
            self.regroup(ctx);
        } else if !before.is_empty() {
            self.video_sync = VideoSync::default();
        }
        for gdi in before {
            if self.group_of(&gdi).is_none()
                && let Some(o) = self.outputs.get(&gdi)
            {
                o.win.follow_video(None);
            }
        }
    }

    fn group_of(&self, gdi: &str) -> Option<&Group> {
        self.video_sync
            .groups
            .iter()
            .find(|g| g.members.contains_key(gdi))
    }

    fn regroup(&mut self, ctx: &Context) {
        let now = Instant::now();
        let here = self.videos_playing();
        let tracks: Vec<Track> = here.iter().map(|p| p.track).collect();
        let mut old = std::mem::take(&mut self.video_sync.groups);
        for places in groups(&tracks) {
            let members: Vec<&Playing> = places.into_iter().map(|i| &here[i]).collect();
            // Goes on as the group most of its members were in.
            let stay = |g: &Group| {
                let is = |p: &&&Playing| g.members.get(&p.gdi) == Some(&p.playing);
                members.iter().filter(is).count()
            };
            let was = (0..old.len())
                .max_by_key(|i| stay(&old[*i]))
                .filter(|i| stay(&old[*i]) > 0)
                .map(|i| old.swap_remove(i));
            let group = self.keep_together(ctx, &members, was, now);
            self.video_sync.groups.push(group);
        }
    }

    /// The videos that could be in a group: the one to go by first, then as the displays
    /// are numbered.
    fn videos_playing(&self) -> Vec<Playing> {
        let mut here: Vec<Playing> = self
            .monitors()
            .iter()
            .filter_map(|m| {
                let told = self.outputs.get(&m.gdi_name)?.win.video_told()?;
                Some(Playing {
                    gdi: m.gdi_name.clone(),
                    id: m.key.id(),
                    playing: told.playing,
                    track: told.track?,
                    at: told.at?,
                })
            })
            .collect();
        here.sort_by_key(|p| self.video_sync.lead.as_ref() != Some(&p.gdi));
        here
    }

    /// Brings `members` together: `was` going on, with what changed one of its members for
    /// all; or a new group, from where its first member is.
    fn keep_together(
        &mut self,
        ctx: &Context,
        members: &[&Playing],
        was: Option<Group>,
        now: Instant,
    ) -> Group {
        let length = members
            .iter()
            .map(|p| p.track.secs)
            .fold(f64::INFINITY, f64::min);
        let told = was.as_ref().map(|g| g.clock);
        let stayed = |p: &Playing| {
            was.as_ref()
                .is_some_and(|g| g.members.get(&p.gdi) == Some(&p.playing))
        };
        let mut clock = match told {
            Some(mut c) => {
                c.set_length(length, now);
                c
            }
            None => self.clock_from(members[0], length, now),
        };
        for p in members.iter().filter(|p| stayed(p)) {
            let set = self.media_set(&p.id);
            if set.looping != clock.looping() {
                clock.set_looping(set.looping, now);
            }
            if set.paused != clock.paused() {
                // One got to its end, the others a picture later: they're all there.
                let left = clock.length() - clock.position(now);
                if set.paused && !clock.looping() && left < 2.0 * p.track.frame() {
                    clock.end();
                } else {
                    clock.set_paused(set.paused, now);
                }
            }
        }
        for p in members {
            let set = self.media_set(&p.id);
            let (paused, looping) = (set.paused, set.looping);
            if paused != clock.paused() {
                self.pause_on(ctx, &p.gdi, clock.paused());
            }
            if looping != clock.looping() {
                self.change_playing(ctx, &p.id, Change::Loop(clock.looping()));
            }
        }
        if !members.iter().all(|p| stayed(p)) {
            self.one_sound(ctx, members);
        }
        clock.set_heard(members.iter().any(|p| {
            let set = self.media_set(&p.id);
            !set.muted && set.volume_pct > 0
        }));
        for p in members {
            if (told != Some(clock) || !stayed(p))
                && let Some(o) = self.outputs.get(&p.gdi)
            {
                o.win.follow_video(Some(clock));
            }
        }
        Group {
            members: members.iter().map(|p| (p.gdi.clone(), p.playing)).collect(),
            clock,
        }
    }

    /// A clock that goes on from where `p` is; from the start if it has only just begun.
    fn clock_from(&self, p: &Playing, length: f64, now: Instant) -> Clock {
        let set = self.media_set(&p.id);
        let (at, when) = p.at;
        let on = if set.paused {
            0.0
        } else {
            now.saturating_duration_since(when).as_secs_f64()
        };
        let at = at + on;
        let mut clock = Clock::new(at, length, set.looping, set.paused, now);
        if !set.paused && at < JUST_BEGUN {
            clock.seek(0.0, now);
        }
        clock
    }

    /// Of the members with the same video, only one is heard: the first (the display Play
    /// in Sync was turned on from), else the first that has sound. One already looked at
    /// stays as it is.
    fn one_sound(&mut self, ctx: &Context, members: &[&Playing]) {
        let mut heard: BTreeMap<String, String> = BTreeMap::new();
        for p in members {
            let (name, muted) = {
                let set = self.media_set(&p.id);
                (set.name.to_owned(), set.muted)
            };
            let owner = self.media_owner(&p.id);
            let new = self.video_sync.heard.insert((owner.clone(), name.clone()));
            if muted {
                continue;
            }
            let first = heard.entry(name).or_insert_with(|| owner.clone());
            if *first != owner && new {
                self.change_playing(ctx, &p.id, Change::Mute(true));
            }
        }
    }

    /// The displays whose videos play with those on `gdis`, but for these themselves.
    pub(super) fn in_sync_with(&self, gdis: &[String]) -> Vec<String> {
        self.video_sync
            .groups
            .iter()
            .filter(|g| gdis.iter().any(|d| g.members.contains_key(d)))
            .flat_map(|g| g.members.keys())
            .filter(|g| !gdis.contains(g))
            .cloned()
            .collect()
    }

    /// Stop stops `gdis`, videos in sync among them: Play on one brings them all back.
    pub(super) fn note_stopped(&mut self, gdis: &[String]) {
        self.video_sync.stopped = gdis
            .iter()
            .filter(|g| self.group_of(g).is_some())
            .cloned()
            .collect();
    }

    /// One of the displays stopped together plays again: so do the others.
    fn play_stopped(&mut self, ctx: &Context) {
        if self.video_sync.stopped.is_empty() || self.video_stopping.is_some() {
            return;
        }
        let shows = |app: &Self, gdi: &str| {
            app.screen_id(gdi).is_some_and(|id| {
                let live = app.show.live(&id);
                live.media.is_some() && app.media_set(&id).video.is_some()
            })
        };
        if !self.video_sync.stopped.iter().any(|g| shows(self, g)) {
            return;
        }
        for gdi in std::mem::take(&mut self.video_sync.stopped) {
            let has_video = self
                .screen_id(&gdi)
                .is_some_and(|id| self.media_set(&id).video.is_some());
            if !has_video || shows(self, &gdi) {
                continue;
            }
            self.pause_on(ctx, &gdi, false);
            let edit = |e| Command::Screen(gdi.clone(), e);
            self.dispatch(ctx, edit(ScreenEdit::Media(true)));
            self.dispatch(ctx, edit(ScreenEdit::Stage(Section::Media, false)));
        }
    }

    /// Sends the group `gdi` is in to `secs`, or by `secs` from where it is; whether it's
    /// in one.
    pub(super) fn seek_together(&mut self, gdi: &str, secs: f64, by: bool) -> bool {
        let now = Instant::now();
        let Some(g) = self
            .video_sync
            .groups
            .iter_mut()
            .find(|g| g.members.contains_key(gdi))
        else {
            return false;
        };
        let from = if by { g.clock.position(now) } else { 0.0 };
        g.clock.seek(from + secs, now);
        for member in g.members.keys() {
            if let Some(o) = self.outputs.get(member) {
                o.win.follow_video(Some(g.clock));
            }
        }
        true
    }

    /// The subtitle tracks in the video display `gdi` plays, once mpv plays it.
    pub fn subtitles_in(&self, gdi: &str) -> Vec<seraphim_core::subtitles::InVideo> {
        self.outputs
            .get(gdi)
            .and_then(|o| o.win.video_told())
            .map(|t| t.subtitles)
            .unwrap_or_default()
    }

    /// Whether display `gdi`'s video is in sync, for its show square.
    pub fn in_sync(&self, gdi: &str) -> InSync {
        if !self.settings.ui.sync_videos {
            return InSync::No;
        }
        if let Some(g) = self.group_of(gdi) {
            let mut with: Vec<u32> = self
                .monitors()
                .iter()
                .filter(|m| m.gdi_name != gdi && g.members.contains_key(&m.gdi_name))
                .map(|m| m.number)
                .collect();
            with.sort_unstable();
            return InSync::With(with);
        }
        let shown = self.screen_id(gdi).and_then(|id| {
            let live = self.show.live(&id);
            live.media.as_ref()?;
            self.media_shown(&id, &live, true).1.map(str::to_owned)
        });
        let Some(name) = shown.filter(|_| self.outputs.contains_key(gdi)) else {
            return InSync::No;
        };
        InSync::Not(if seraphim_core::video::is_stream(&name) {
            "sync-videos-not-file"
        } else if !self.mpv {
            "sync-videos-no-mpv"
        } else {
            "sync-videos-alone"
        })
    }
}
