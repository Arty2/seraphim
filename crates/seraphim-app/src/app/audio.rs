//! The soundboard and the volume: playing, stopping and replacing sounds, mute fades and
//! the volume keys.

use egui::Context;

use super::media::file_name_of;
use super::{Command, SeraphimApp};

impl SeraphimApp {
    /// The soundboard button whose sound plays now.
    pub fn sound_playing(&self) -> Option<usize> {
        self.sounds
            .as_ref()
            .and_then(seraphim_win::sound::Sounds::playing)
    }

    /// A soundboard button pressed: a click or Ctrl+digit (`back` false), Ctrl+Shift+digit
    /// (`back` true). A sound plays from its start (back: stops); a playlist starts, goes
    /// on or back ([`seraphim_core::playlist::press`]). A playlist that can't be read is
    /// noted on its button; nothing else stops.
    pub(super) fn press_sound(&mut self, i: usize, back: bool) {
        use seraphim_core::playlist::{self, Entry, Press};
        let Some(Some(file)) = seraphim_core::sounds::slots(&self.folders.sound_files)
            .into_iter()
            .nth(i)
        else {
            return;
        };
        let path = self.folders.sound_path(&file);
        let is_list = playlist::is_playlist(&file);
        let name = seraphim_core::sounds::display_name(&file).to_owned();
        let entries = if is_list {
            // Read by the folders' worker; not yet (just dropped): nothing for now.
            let Some(read) = self.folders.playlists.get(&file) else {
                return;
            };
            match read {
                Ok(e) => e.clone(),
                Err(problem) => {
                    use crate::folders::PlaylistProblem;
                    let why = match problem {
                        PlaylistProblem::Bad(playlist::PlaylistError::NotText) => self
                            .i18n
                            .t_args("sound-playlist-not-text", &[("name", name.into())]),
                        PlaylistProblem::Bad(playlist::PlaylistError::Empty) => self
                            .i18n
                            .t_args("sound-playlist-empty", &[("name", name.into())]),
                        PlaylistProblem::Unread(e) => self.i18n.t_args(
                            "sound-playlist-unread",
                            &[("name", name.into()), ("error", e.clone().into())],
                        ),
                    };
                    tracing::warn!(slot = i, ?problem, "soundboard: a playlist can't be read");
                    self.sound_notes.insert(i, why);
                    return;
                }
            }
        } else {
            vec![Entry {
                location: path.to_string_lossy().into_owned(),
                title: None,
            }]
        };
        let at = self
            .sound_at
            .get(&i)
            .filter(|(f, _)| *f == file)
            .map_or(0, |(_, a)| *a);
        let playing = self.sound_playing() == Some(i);
        match playlist::press(&entries, is_list, at, playing, back) {
            Press::Play(k) => self.play_entry(i, file, entries, k, is_list),
            Press::Stop if playing => self.stop_sound(),
            Press::Stop => {}
        }
    }

    /// Plays entry `k` of button `slot`'s `entries` (its file `file`).
    pub(super) fn play_entry(
        &mut self,
        slot: usize,
        file: String,
        entries: Vec<seraphim_core::playlist::Entry>,
        k: usize,
        playlist: bool,
    ) {
        let Some(entry) = entries.get(k) else {
            return;
        };
        self.sound_notes.remove(&slot);
        let Some(id) = self.sounds.as_ref().map(|s| {
            s.play(
                slot,
                entry.location.clone(),
                self.settings.sounds.volume_pct as f32 / 100.0,
            )
        }) else {
            return;
        };
        self.sound_at.insert(slot, (file.clone(), k));
        self.sound_now = Some(NowPlaying {
            slot,
            id,
            file,
            entries,
            at: k,
            playlist,
        });
    }

    /// Fades out whatever the soundboard plays, over a second (the waiting music over
    /// its own two).
    pub(super) fn stop_sounds(&mut self) {
        if let Some(s) = &self.sounds {
            s.stop();
        }
        self.sound_now = None;
        self.stop_music();
    }

    /// Fades out the soundboard's sound (not the music), as a button's own Stop does.
    pub(super) fn stop_sound(&mut self) {
        if let Some(s) = &self.sounds {
            s.stop();
        }
        self.sound_now = None;
    }

    /// Whether the waiting music (button 0) plays, not on its way out.
    pub fn music_playing(&self) -> bool {
        self.music
            .as_ref()
            .is_some_and(seraphim_win::music_stream::MusicStream::is_playing)
    }

    /// The waiting music plays its piece, fading in (`--music-seed`'s, the one kept in
    /// the settings, or a new one the first time), unless it plays already.
    pub(super) fn play_music(&mut self) {
        if self.music_playing() || !self.plays_sounds {
            return;
        }
        let seed = self.music_seed.unwrap_or_else(new_music_seed);
        self.start_music(seed);
    }

    /// The waiting music changes to the next piece ([`Self::music_next`]), fading
    /// across from the one playing (long press or Shift+click on button 0); played if it
    /// wasn't. Another next is picked.
    pub(super) fn shuffle_music(&mut self) {
        if !self.plays_sounds {
            return;
        }
        let seed = self.music_next;
        self.music_next = other_music_seed(seed);
        self.start_music(seed);
    }

    /// Piece `seed` fades in; one playing fades out under it, and is kept as the piece.
    fn start_music(&mut self, seed: u64) {
        let volume = self.settings.sounds.volume_pct as f32 / 100.0;
        if let Some(old) = self.music.take() {
            old.fade_out();
            self.music_leaving = Some(old);
        }
        if self.music_seed != Some(seed) {
            self.music_previous = self.music_seed;
        }
        self.music_seed = Some(seed);
        if self.music_next == seed {
            self.music_next = other_music_seed(seed);
        }
        if let Ok(kept) = u32::try_from(seed) {
            self.settings.sounds.music_seed = kept;
        }
        self.music = seraphim_win::music_stream::MusicStream::start(seed, volume);
        self.music_note = self.music.is_none().then(|| self.i18n.t("music-failed"));
    }

    /// The waiting music fades out.
    pub(super) fn stop_music(&mut self) {
        if let Some(m) = self.music.take() {
            m.fade_out();
            // A piece already fading out under this one stops now: one tail at a time.
            self.music_leaving = Some(m);
        }
    }

    /// Ctrl+0: the waiting music on, or off.
    pub(super) fn toggle_music(&mut self) {
        if self.music_playing() {
            self.stop_music();
        } else {
            self.play_music();
        }
    }

    /// Each frame: the music ducks while a cue plays on the soundboard; a piece that
    /// faded out, or whose stream ended (its device went), is let go.
    pub(super) fn music_step(&mut self, ctx: &Context) {
        let cue = self.sound_playing().is_some();
        for m in [&self.music, &self.music_leaving].into_iter().flatten() {
            m.set_ducked(cue);
        }
        if self.music_leaving.as_ref().is_some_and(|m| !m.is_alive()) {
            self.music_leaving = None;
        }
        if self.music.as_ref().is_some_and(|m| !m.is_alive()) {
            self.music = None;
            self.music_note = Some(self.i18n.t("music-failed"));
        }
        if self.music.is_some() || self.music_leaving.is_some() {
            // The button's equalizer moves, and the end of a fade is noticed.
            ctx.request_repaint_after(crate::views::audio::EQUALIZER_FRAME);
        }
    }

    /// What the soundboard's player reported: a playlist goes on to its next entry when
    /// one ends; a stream that stopped, or a sound that couldn't play, is noted on its
    /// button (never a dialog: the show goes on).
    pub(super) fn sound_events(&mut self) {
        let Some(events) = self
            .sounds
            .as_ref()
            .map(seraphim_win::sound::Sounds::events)
        else {
            return;
        };
        use seraphim_win::sound::{Failure, SoundEvent};
        for ev in events {
            let (slot, id, failed) = match ev {
                SoundEvent::Ended { slot, id } => (slot, id, None),
                SoundEvent::Failed { slot, id, why } => (slot, id, Some(why)),
            };
            // Only news of what plays now: a sound since replaced or restarted is done.
            let Some(now) = self.sound_now.take_if(|n| n.slot == slot && n.id == id) else {
                continue;
            };
            let entry = &now.entries[now.at];
            let label = entry.label().to_owned();
            let next = seraphim_core::playlist::after_end(&now.entries, now.at);
            match failed {
                Some(why) => {
                    tracing::warn!(slot, ?why, "soundboard: a sound couldn't play");
                    let note = match why {
                        Failure::NoStart => self
                            .i18n
                            .t_args("sound-no-start", &[("name", label.into())]),
                        Failure::Open(e) | Failure::Broke(e) => self.i18n.t_args(
                            "sound-failed",
                            &[("name", label.into()), ("error", e.into())],
                        ),
                    };
                    self.sound_notes.insert(slot, note);
                    // The next press tries the entry after, so one bad entry doesn't
                    // block the rest.
                    if now.playlist {
                        self.sound_at.insert(slot, (now.file, next.unwrap_or(0)));
                    }
                }
                // An address that played to its end: on to the next entry if there's
                // one; else a stream that stopped (a live one ends only when cut off).
                None if entry.is_stream() && !(now.playlist && next.is_some()) => {
                    tracing::info!(slot, "soundboard: a stream stopped");
                    let note = self
                        .i18n
                        .t_args("sound-stream-stopped", &[("name", label.into())]);
                    self.sound_notes.insert(slot, note);
                }
                None => match next.filter(|_| now.playlist) {
                    Some(k) => self.play_entry(slot, now.file, now.entries, k, true),
                    // Looping: from the top again (a playlist from its first entry).
                    None if slot >= seraphim_core::sounds::BUILT_IN
                        && self.settings.sounds.looping(slot) =>
                    {
                        self.play_entry(slot, now.file, now.entries, 0, now.playlist);
                    }
                    // Played to its end: the next press starts it again from the top.
                    None if now.playlist => {
                        self.sound_at.insert(slot, (now.file, 0));
                    }
                    None => {}
                },
            }
        }
    }

    /// The label of what button `slot` plays now from its playlist, if it does.
    pub fn sound_entry(&self, slot: usize) -> Option<&str> {
        self.sound_now
            .as_ref()
            .filter(|n| n.slot == slot && n.playlist)
            .map(|n| n.entries[n.at].label())
    }

    /// A sound file dropped on the soundboard: put on the user button it was dropped on
    /// (or the first free one), numbered for it ([`Self::put_sound`]).
    pub(super) fn drop_sound(
        &mut self,
        ctx: &Context,
        path: &std::path::Path,
        at: Option<egui::Pos2>,
    ) {
        use seraphim_core::sounds::{BUILT_IN, slots};
        let rects: Vec<(usize, egui::Rect)> = ctx
            .data(|d| d.get_temp(egui::Id::unique(crate::views::soundboard::SLOT_RECTS_KEY)))
            .unwrap_or_default();
        let on = at
            .and_then(|p| rects.iter().find(|(_, r)| r.contains(p)))
            .map(|(i, _)| *i)
            .filter(|i| *i >= BUILT_IN);
        let free = || {
            slots(&self.folders.sound_files)
                .iter()
                .enumerate()
                .skip(BUILT_IN)
                .find(|(i, s)| s.is_none() && !self.sounds_copying.contains(i))
                .map(|(i, _)| i)
        };
        let Some(slot) = on.or_else(free) else {
            tracing::info!("soundboard: no free slot for a dropped sound");
            return;
        };
        self.put_sound(ctx, slot, path);
    }

    /// Copies a sound or playlist onto button `slot`, into your own sounds folder, on a
    /// worker (a big file would hold the window up): [`Self::sounds_put`] takes the
    /// result.
    pub(super) fn put_sound(&mut self, ctx: &Context, slot: usize, path: &std::path::Path) {
        if self.sounds_copying.contains(&slot) {
            // One copy at a time per button: two would each move the other's file aside.
            tracing::info!("soundboard: button {slot} is still copying a sound");
            return;
        }
        let own = self.folders.own_sounds_dir.clone();
        let shipped = self.folders.sounds_dir.clone();
        let from = path.to_path_buf();
        let tx = self.sound_puts_tx.clone();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("copy-sound".into())
            .spawn(move || {
                let done = crate::folders::copy_sound(own.as_deref(), &shipped, slot, &from);
                let _ = tx.send((slot, from, done));
                wake.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.sounds_copying.insert(slot);
            }
            Err(e) => {
                tracing::warn!(error = %e, "soundboard: sound not copied");
                let err = crate::folders::PutError::Unwritable(e, self.folders.sounds_dir.clone());
                self.sound_put(slot, path, Err(err));
            }
        }
    }

    /// Sounds copied by [`Self::put_sound`]: the buttons listed again, or why not on the
    /// button.
    pub(super) fn sounds_put(&mut self) {
        for (slot, path, done) in self.sound_puts_rx.try_iter().collect::<Vec<_>>() {
            self.sounds_copying.remove(&slot);
            self.sound_put(slot, &path, done);
        }
    }

    /// One sound put on button `slot`, or why not, on the button.
    fn sound_put(
        &mut self,
        slot: usize,
        path: &std::path::Path,
        done: Result<(), crate::folders::PutError>,
    ) {
        match done {
            Ok(()) => {
                self.folders.sounds_changed();
                self.sound_notes.remove(&slot);
            }
            Err(err) => {
                let name = file_name_of(&path.to_string_lossy());
                let note = match err {
                    crate::folders::PutError::Unread(e) => {
                        tracing::warn!(error = %e, file = %crate::redact::path(path), "soundboard: a sound can't be read");
                        self.i18n.t_args(
                            "sound-not-read",
                            &[("name", name.into()), ("error", e.to_string().into())],
                        )
                    }
                    crate::folders::PutError::Unwritable(e, folder) => {
                        tracing::error!(error = %e, file = %crate::redact::path(path), "soundboard: copying a sound");
                        self.i18n.t_args(
                            "sound-not-saved",
                            &[
                                ("name", name.into()),
                                ("folder", folder.display().to_string().into()),
                                ("error", e.to_string().into()),
                            ],
                        )
                    }
                };
                self.sound_notes.insert(slot, note);
            }
        }
    }

    /// Mute fades the sound out over the Fade Time and then mutes, keeping the level for
    /// later (Windows keeps it too, under the mute); unmute fades in from nothing to it.
    pub(super) fn fade_mute(&mut self, ctx: &Context, mute: bool) {
        let Some(s) = &self.audio_state else {
            return;
        };
        let fade = std::time::Duration::from_millis(u64::from(self.settings.test_pattern.fade_ms));
        self.mute_fading_step = true;
        if mute {
            // Already fading out: the level to come back to stays the one from before.
            // Fading in from an unmute: the level it was going to.
            if self.mute_after.is_none() {
                let now = std::time::Instant::now();
                let level = self
                    .unmuting
                    .take()
                    .filter(|(until, _)| *until > now)
                    .map_or(s.volume, |(_, to)| to);
                self.unmute_to = Some(level);
                self.mute_after = Some((std::time::Instant::now() + fade, level));
                if let Some(s) = &mut self.audio_state {
                    // Shown as 0 % at once.
                    s.muted = true;
                }
                self.dispatch(ctx, Command::RampVolume(0.0));
            }
        } else {
            let to = self
                .mute_after
                .take()
                .map(|(_, level)| level)
                .or(self.unmute_to.take())
                .filter(|v| *v > 0.0)
                .or_else(|| (s.volume > 0.0).then_some(s.volume))
                .unwrap_or(seraphim_core::audio::UNMUTE_VOLUME);
            self.unmute_to = None;
            self.unmuting = Some((std::time::Instant::now() + fade, to));
            self.dispatch(ctx, Command::SetVolume(0.0));
            self.dispatch(ctx, Command::SetMute(false));
            self.dispatch(ctx, Command::RampVolume(to));
        }
        self.mute_fading_step = false;
    }

    /// The end of a mute's fade: muted, and the level put back under the mute.
    pub(super) fn finish_mute(&mut self, ctx: &Context) {
        let Some((at, level)) = self.mute_after else {
            return;
        };
        let now = std::time::Instant::now();
        if now < at {
            ctx.request_repaint_after(at - now);
            return;
        }
        self.mute_after = None;
        self.mute_fading_step = true;
        self.dispatch(ctx, Command::SetMute(true));
        self.dispatch(ctx, Command::SetVolume(level));
        self.mute_fading_step = false;
    }

    /// The keyboard's volume keys move Seraphim's volume, in its own steps, while its
    /// window has focus and there's an output (not in demo mode, which leaves the real
    /// keyboard alone). Otherwise Windows handles them as usual.
    pub(super) fn volume_keys(&mut self, ctx: &Context) {
        use seraphim_win::volume_keys::VolumeKeys;
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let want = focused
            && !self.hidden
            && !self.is_demo()
            && !self.volume_keys_failed
            && self
                .audio_state
                .as_ref()
                .is_some_and(|s| s.default_output().is_some());
        match (want, self.volume_keys.is_some(), self.hwnd) {
            (true, false, Some(h)) => {
                let repaint = ctx.clone();
                match VolumeKeys::start(h, move || repaint.request_repaint()) {
                    Ok(k) => self.volume_keys = Some(k),
                    Err(e) => {
                        tracing::warn!(error = %e, "volume keys: hook not installed");
                        self.volume_keys_failed = true;
                    }
                }
            }
            // Kept while a swallowed key is held, so Windows never gets half a press.
            (false, true, _) if !self.volume_keys.as_ref().is_some_and(VolumeKeys::holding) => {
                self.volume_keys = None;
            }
            _ => {}
        }
        // Keys the hook swallowed are taken only with somewhere to apply them.
        if self.audio_state.is_none() {
            return;
        }
        let keys = self
            .volume_keys
            .as_ref()
            .map(VolumeKeys::take)
            .unwrap_or_default();
        for key in keys {
            let Some(s) = &self.audio_state else {
                continue;
            };
            let (volume, muted) = seraphim_core::audio::press(s.volume, s.muted, key);
            // SetVolume and SetMute update `audio_state` at once, so a burst of presses
            // (a held key) steps on from each other.
            if volume != s.volume {
                self.dispatch(ctx, Command::SetVolume(volume));
            }
            if self.audio_state.as_ref().is_some_and(|s| s.muted != muted) {
                self.dispatch(ctx, Command::SetMute(muted));
            }
        }
    }
}

/// What the soundboard plays now.
#[derive(Debug)]
pub(super) struct NowPlaying {
    slot: usize,
    /// The player's id for it ([`seraphim_win::sound::Sounds::play`]).
    id: u64,
    /// The button's file (a playlist, or the sound itself).
    file: String,
    entries: Vec<seraphim_core::playlist::Entry>,
    at: usize,
    playlist: bool,
}

/// A sound copied onto a soundboard button on a worker: the button, the file, and how
/// it went ([`SeraphimApp::put_sound`]).
pub(super) type SoundPut = (
    usize,
    std::path::PathBuf,
    Result<(), crate::folders::PutError>,
);

/// A new piece's seed that isn't `not` (the one playing, or about to).
pub(super) fn other_music_seed(not: u64) -> u64 {
    loop {
        let seed = new_music_seed();
        if seed != not {
            return seed;
        }
    }
}

/// A new piece's seed: up to six digits, easy to read out and type back
/// (`--music-seed`), never 0 (the settings' "none yet").
fn new_music_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    /// Seeds run from 1 to this.
    const SEEDS: u64 = seraphim_core::settings::MUSIC_SEED_MAX as u64;
    // The standard library's random keys, fresh each call: no extra crate for a dice roll.
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    h.write_u32(nanos);
    h.finish() % SEEDS + 1
}
