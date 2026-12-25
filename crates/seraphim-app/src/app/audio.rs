//! The soundboard and the volume: playing, stopping and replacing sounds, its popups'
//! transport (Back, Play/Pause, Next) and loops, the sound files' lengths, mute fades and
//! the volume keys.

use std::borrow::Cow;
use std::time::Duration;

use egui::Context;
use seraphim_core::playlist::Entry;
use seraphim_core::settings::LoopMode;

use super::media::file_name_of;
use super::{Command, SeraphimApp};

/// How often the waiting music is looked at with no equalizer in sight.
const MUSIC_LOOK: Duration = Duration::from_millis(500);

impl SeraphimApp {
    /// The soundboard button whose sound plays now.
    pub fn sound_playing(&self) -> Option<usize> {
        self.sounds
            .as_ref()
            .and_then(seraphim_win::sound::Sounds::playing)
    }

    /// A soundboard button pressed, by a key or a click ([`seraphim_core::playlist::How`]).
    /// A sound plays from its start (Ctrl+Shift: stops); a playlist starts, goes on or
    /// back, and a click stops it ([`seraphim_core::playlist::press_by`]); a paused one
    /// plays on. A playlist that can't be read is noted on its button; nothing else stops.
    pub(super) fn press_sound(&mut self, i: usize, how: seraphim_core::playlist::How) {
        use seraphim_core::playlist::{self, How, Press};
        // Paused: a press plays on from there.
        if how != How::KeyBack && self.sound_paused() == Some(i) {
            if let Some(s) = &self.sounds {
                s.resume();
            }
            return;
        }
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
                seconds: None,
            }]
        };
        let at = self
            .sound_at
            .get(&i)
            .filter(|(f, _)| *f == file)
            .map_or(0, |(_, a)| *a);
        let playing = self.sound_playing() == Some(i);
        match playlist::press_by(&entries, is_list, at, playing, how) {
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
        let fade_in = seraphim_core::sounds::fades_in(slot, self.sound_length(entry));
        let Some(id) = self.sounds.as_ref().map(|s| {
            s.play(
                slot,
                entry.location.clone(),
                self.settings.sounds.volume_pct as f32 / 100.0,
                fade_in,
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

    /// The soundboard button whose sound is paused now, if any.
    pub fn sound_paused(&self) -> Option<usize> {
        self.sounds
            .as_ref()
            .and_then(seraphim_win::sound::Sounds::progress)
            .filter(|p| p.paused)
            .map(|p| p.slot)
    }

    /// Button `slot`'s tracks and where it is in them, for its popup; none for an empty
    /// button or a playlist that can't be read (yet).
    pub fn slot_list(&self, slot: usize) -> Option<SlotList<'_>> {
        let file = seraphim_core::sounds::slots(&self.folders.sound_files)
            .into_iter()
            .nth(slot)??;
        let (entries, playlist) = self.entries_of(&file)?;
        let now = self.sound_now.as_ref().filter(|n| n.slot == slot);
        let at = match now {
            Some(n) => n.at,
            None => self
                .sound_at
                .get(&slot)
                .filter(|(f, _)| *f == file)
                .map_or(0, |(_, a)| *a),
        }
        .min(entries.len().saturating_sub(1));
        let progress = self
            .sounds
            .as_ref()
            .and_then(seraphim_win::sound::Sounds::progress)
            .filter(|p| p.slot == slot && now.is_some_and(|n| n.id == p.id));
        Some(SlotList {
            file,
            entries,
            playlist,
            at,
            playing: self.sound_playing() == Some(slot),
            paused: progress.is_some_and(|p| p.paused),
            position: progress.map(|p| p.position),
            length: progress.and_then(|p| p.length),
        })
    }

    /// The tracks of a button's file: a playlist's entries (none while unread, or when it
    /// can't be read), or the sound itself. Whether it's a playlist.
    fn entries_of(&self, file: &str) -> Option<(Cow<'_, [Entry]>, bool)> {
        if seraphim_core::playlist::is_playlist(file) {
            let entries = self.folders.playlists.get(file)?.as_ref().ok()?;
            Some((Cow::Borrowed(entries.as_slice()), true))
        } else {
            let entry = Entry {
                location: self.folders.sound_path(file).to_string_lossy().into_owned(),
                title: None,
                seconds: None,
            };
            Some((Cow::Owned(vec![entry]), false))
        }
    }

    /// How long a track is, when known: from its playlist (`#EXTINF`), else read from the
    /// file ([`Self::sound_lengths_step`]). A stream has none.
    pub fn sound_length(&self, entry: &Entry) -> Option<Duration> {
        if entry.is_stream() {
            return None;
        }
        entry
            .seconds
            .map(|s| Duration::from_secs(u64::from(s)))
            .or_else(|| self.sound_lengths.get(&entry.location).copied().flatten())
    }

    /// Each frame: lengths read come in. When the sounds were listed again, the user's
    /// files are read afresh (one replaced under the same name may differ), off the UI
    /// thread: single files and playlists' entries without `#EXTINF` lengths.
    pub(super) fn sound_lengths_step(&mut self, ctx: &Context) {
        self.take_lengths();
        let revision = self.folders.sounds_revision;
        if self.sound_lengths_for == Some(revision) {
            return;
        }
        self.sound_lengths_for = Some(revision);
        self.sound_lengths.clear();
        let slots = seraphim_core::sounds::slots(&self.folders.sound_files);
        let mut want: Vec<String> = Vec::new();
        for file in slots.iter().skip(seraphim_core::sounds::BUILT_IN).flatten() {
            let Some((entries, _)) = self.entries_of(file) else {
                continue;
            };
            want.extend(
                entries
                    .iter()
                    .filter(|e| !e.is_stream() && e.seconds.is_none())
                    .map(|e| &e.location)
                    .filter(|l| {
                        !self.sound_lengths.contains_key(*l)
                            && !self.sound_lengths_asked.contains(*l)
                    })
                    .cloned(),
            );
        }
        self.read_lengths(ctx, want);
    }

    /// Takes the lengths read so far.
    pub(super) fn take_lengths(&mut self) {
        for (path, length) in self.sound_lengths_rx.try_iter().flatten() {
            self.sound_lengths_asked.remove(&path);
            self.sound_lengths.insert(path, length);
        }
    }

    /// Reads how long these files are, off the UI thread, for `sound_lengths`.
    pub(super) fn read_lengths(&mut self, ctx: &Context, mut want: Vec<String>) {
        want.sort_unstable();
        want.dedup();
        if want.is_empty() {
            return;
        }
        self.sound_lengths_asked.extend(want.iter().cloned());
        let tx = self.sound_lengths_tx.clone();
        let wake = ctx.clone();
        let paths = want.clone();
        let read = seraphim_win::sound::lengths(want.clone(), move |found| {
            let _ = tx.send(paths.into_iter().zip(found).collect());
            wake.request_repaint();
        });
        if let Err(e) = read {
            // Not read: unknown, so shown as long; not asked again.
            tracing::warn!(error = %e, "soundboard: sound lengths not read");
            for path in want {
                self.sound_lengths_asked.remove(&path);
                self.sound_lengths.insert(path, None);
            }
        }
    }

    /// A button's popup's Back, Play/Pause or Next. Back goes to the track before (on
    /// the first, or a single file: its start again); Next to the one after, if there's
    /// one; Play/Pause pauses, plays on, or starts where the button was.
    pub(super) fn sound_transport(&mut self, slot: usize, t: Transport) {
        let Some(list) = self.slot_list(slot) else {
            return;
        };
        let wrap = self.settings.sounds.loop_mode(slot) == LoopMode::All;
        let (before, after) =
            seraphim_core::playlist::neighbours(list.entries.len(), list.at, wrap && list.playlist);
        let (file, entries, at, playlist) =
            (list.file, list.entries.into_owned(), list.at, list.playlist);
        let (playing, paused) = (list.playing, list.paused);
        let t = match t {
            Transport::Pick(k) if k == at => Transport::PlayPause,
            t => t,
        };
        match t {
            Transport::Pick(k) => {
                if k < entries.len() {
                    self.play_entry(slot, file, entries, k, playlist);
                }
            }
            Transport::PlayPause => match &self.sounds {
                Some(s) if paused => s.resume(),
                Some(s) if playing => s.pause(),
                _ => self.play_entry(slot, file, entries, at, playlist),
            },
            Transport::Back => {
                self.play_entry(slot, file, entries, before.unwrap_or(at), playlist);
            }
            Transport::Next => {
                if let Some(k) = after {
                    self.play_entry(slot, file, entries, k, playlist);
                }
            }
        }
    }

    /// The waiting music's popup's Back: the piece before plays again, fading across;
    /// at the first piece, nothing.
    pub(super) fn music_back(&mut self) {
        if self.plays_sounds && self.music_pieces.back() {
            self.start_music();
        }
    }

    /// A piece clicked in the waiting music's popup: the one playing stops or plays
    /// again; another plays, fading across.
    pub(super) fn music_pick(&mut self, k: usize) {
        if !self.plays_sounds {
            return;
        }
        if k == self.music_pieces.all().1 {
            self.toggle_music();
        } else if self.music_pieces.pick(k, other_music_seed) {
            self.start_music();
        }
    }

    /// A seed typed in the waiting music's popup: that piece plays, fading across (or
    /// carries on, when it's the one playing).
    pub(super) fn music_seed(&mut self, seed: u64) {
        if !self.plays_sounds || (seed == self.music_pieces.now() && self.music_playing()) {
            return;
        }
        self.music_pieces.play_seed(seed, other_music_seed);
        self.start_music();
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
        self.start_music();
    }

    /// The waiting music goes on to the next piece ([`Self::music_pieces`]), fading
    /// across from the one playing (long press or Shift+click on button 0); played if it
    /// wasn't.
    pub(super) fn shuffle_music(&mut self) {
        if !self.plays_sounds {
            return;
        }
        self.music_pieces.forward(other_music_seed);
        self.start_music();
    }

    /// The current piece fades in; one playing fades out under it. Kept in the settings.
    fn start_music(&mut self) {
        let seed = self.music_pieces.now();
        let volume = self.settings.sounds.volume_pct as f32 / 100.0;
        if let Some(old) = self.music.take() {
            old.fade_out();
            self.music_leaving = Some(old);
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

    /// Tells the soundboard's player, when it changed, whether a sound is likely soon (a
    /// countdown's bell to come, the waiting music playing): it keeps the output awake.
    pub(super) fn sync_sound_expected(&mut self) {
        let likely = self.bells_ahead || self.music_playing();
        if self.sound_expected != likely
            && let Some(sounds) = &self.sounds
        {
            sounds.expect(likely);
            self.sound_expected = likely;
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
        self.sync_sound_expected();
        // Paused, a cue lets the music back up.
        let cue = self.sound_playing().is_some() && self.sound_paused().is_none();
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
            let unseen = self.hidden || ctx.input(|i| i.viewport().minimized == Some(true));
            ctx.request_repaint_after(if unseen {
                MUSIC_LOOK
            } else {
                crate::views::audio::EQUALIZER_FRAME
            });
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
                None => {
                    let mode = if slot >= seraphim_core::sounds::BUILT_IN {
                        self.settings.sounds.loop_mode(slot)
                    } else {
                        LoopMode::Off
                    };
                    match (mode, next.filter(|_| now.playlist)) {
                        // Looping its one track: that track again.
                        (LoopMode::One, _) => {
                            self.play_entry(slot, now.file, now.entries, now.at, now.playlist);
                        }
                        (_, Some(k)) => self.play_entry(slot, now.file, now.entries, k, true),
                        // Looping all: from the top again (a playlist from its first entry).
                        (LoopMode::All, None) => {
                            self.play_entry(slot, now.file, now.entries, 0, now.playlist);
                        }
                        // Played to its end: the next press starts it again from the top.
                        (LoopMode::Off, None) if now.playlist => {
                            self.sound_at.insert(slot, (now.file, 0));
                        }
                        (LoopMode::Off, None) => {}
                    }
                }
            }
        }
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
            tracing::info!(slot, "soundboard: still copying a sound; this one not put");
            self.sound_notes
                .insert(slot, self.i18n.t("sound-still-copying"));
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
            // Fading to another level: that one.
            if self.mute_after.is_none() {
                let now = std::time::Instant::now();
                let level = self
                    .ramping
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
            self.dispatch(ctx, Command::SetVolume(0.0));
            self.dispatch(ctx, Command::SetMute(false));
            self.dispatch(ctx, Command::RampVolume(to));
        }
        self.mute_fading_step = false;
    }

    /// Fades the volume to `to`, out of a mute too (from nothing, not from the level the
    /// mute kept).
    pub(super) fn fade_volume(&mut self, ctx: &Context, to: f32) {
        let muted = self.audio_state.as_ref().is_some_and(|s| s.muted);
        if muted && to > 0.0 && self.mute_after.is_none() {
            self.unmute_to = Some(to);
            self.fade_mute(ctx, false);
            return;
        }
        if self.mute_after.is_some() {
            // Still fading out: not muted yet, so it turns round from where it is.
            if let Some(s) = &mut self.audio_state {
                s.muted = false;
            }
        }
        self.dispatch(ctx, Command::RampVolume(to));
    }

    /// The PC's volume as devices are told it: while it fades, where it's going.
    pub(super) fn volume_told(&self) -> Option<seraphim_core::remote::state::Volume> {
        let a = self.audio_state.as_ref()?;
        let level = self
            .ramping
            .filter(|(until, _)| *until > std::time::Instant::now())
            .map_or(a.volume, |(_, to)| to);
        Some(seraphim_core::remote::state::Volume {
            percent: (level.clamp(0.0, 1.0) * 100.0).round() as u8,
            muted: a.muted,
        })
    }

    /// The sounds and music playing take the soundboard's volume as it's set now.
    pub(super) fn sound_volume_changed(&self) {
        let volume = self.settings.sounds.volume_pct as f32 / 100.0;
        if let Some(s) = &self.sounds {
            s.set_volume(volume);
        }
        for m in [&self.music, &self.music_leaving].into_iter().flatten() {
            m.set_volume(volume);
        }
    }

    /// Before the sound leaves this output, or Seraphim ends: what's still fading is there
    /// at once. Else a mute would stay part way down, or go on to the next output.
    pub(super) fn settle_sound(&mut self) {
        let mute = self.mute_after.take();
        let fading = self.ramping.take();
        let Some(a) = &self.audio else {
            return;
        };
        if let Some((_, level)) = mute {
            a.set_mute(true);
            a.set_volume(level);
        } else if let Some((until, to)) = fading
            && until > std::time::Instant::now()
        {
            a.set_volume(to);
        }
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
    /// keyboard alone). Otherwise Windows handles them as usual. The same hook takes
    /// Ctrl+Shift+0 (Stop All), which Windows may otherwise keep for itself.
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
        // Ctrl+Shift+0, which Windows' language hotkeys may keep from the window.
        if self
            .volume_keys
            .as_ref()
            .is_some_and(VolumeKeys::take_stop_all)
        {
            self.dispatch(ctx, Command::StopSounds);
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

/// A button's tracks and where it is in them ([`SeraphimApp::slot_list`]).
#[derive(Debug)]
pub struct SlotList<'a> {
    /// The button's file (a playlist, or the sound itself).
    pub file: String,
    /// Its tracks: a playlist's entries, or the one sound.
    pub entries: Cow<'a, [Entry]>,
    pub playlist: bool,
    /// The track playing, or last played (else the first).
    pub at: usize,
    /// Whether the button's sound plays now (paused too).
    pub playing: bool,
    pub paused: bool,
    /// How far the track playing has got.
    pub position: Option<Duration>,
    /// How long the track playing is, as its player tells.
    pub length: Option<Duration>,
}

/// A button's popup's transport buttons (its Stop is [`Command::StopSound`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Back,
    PlayPause,
    Next,
    /// A track's row clicked: that track plays (the one it's on: Play/Pause).
    Pick(usize),
}

/// Sound files' lengths read on a worker, by path ([`SeraphimApp::sound_lengths_step`]).
pub(super) type SoundLengths = Vec<(String, Option<Duration>)>;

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
