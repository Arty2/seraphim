//! The media layer's picture or video: choosing, importing, loading and turning it, the
//! recent list and its previews, and files dropped on the app.

use crate::media::PICTURE_TYPES;
use egui::Context;
use seraphim_core::settings::MediaFlip;
use std::path::PathBuf;
use std::sync::mpsc::channel;

use super::SeraphimApp;

/// What a file dialog chose, for what.
#[derive(Debug)]
pub enum Picked {
    /// A sound for the soundboard's slot.
    Sound(usize, PathBuf),
    /// A picture or video for Media, for this screen (by display name) if any.
    Media(PathBuf, Option<String>),
    /// Subtitles for this video (its name in the recent list), if it's still the media.
    Subtitles(PathBuf, String),
    /// Setups to import.
    Profiles(PathBuf),
    /// The setups were exported there, or why not.
    Exported(PathBuf, std::io::Result<()>),
    /// The dialog closed (after what it chose, if anything).
    Closed,
}

/// How long after a camera's live picture ended it's tried again: the player starting on
/// the screen has the camera by then.
const LIVE_RETRY: std::time::Duration = std::time::Duration::from_secs(2);

/// How many halved copies a pattern file's preview has besides itself.
const PREVIEW_LEVELS: usize = 3;

impl SeraphimApp {
    /// What the folders' worker found: new sound files, or new pattern files, whose tile
    /// previews are made again and whose screens are drawn again.
    pub(super) fn watch_folders(&mut self, ctx: &Context) {
        self.folders.watch(ctx);
        let Some(images) = self.folders.take_scans() else {
            return;
        };
        self.remote.stills_changed = true;
        // ← → on the screens go through your own patterns too (those that can't be drawn
        // show black, as the built-in file patterns do).
        seraphim_win::pattern::set_extra_patterns(self.folders.extra_patterns());
        let previews: std::collections::HashMap<
            seraphim_core::patterns::Pattern,
            Vec<egui::TextureHandle>,
        > = images
            .into_iter()
            .map(|(p, mut img)| {
                crate::icons::guard_transparent(&mut img);
                // egui's wgpu renderer makes no mipmaps: halved copies, made here, so a
                // small tile draws from one near its size and the Grid's lines hold.
                let mut levels = Vec::new();
                let mut level = Some(img);
                while let Some(img) = level {
                    level = (levels.len() < PREVIEW_LEVELS)
                        .then(|| crate::folders::halved(&img))
                        .flatten();
                    levels.push(ctx.load_texture(
                        format!("pattern-file-{}-{}", p.name(), levels.len()),
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                (p, levels)
            })
            .collect();
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(crate::views::patterns::FILE_PREVIEWS_KEY),
                std::sync::Arc::new(previews),
            );
        });
        self.reopen_patterns(ctx);
        for o in self.outputs.values() {
            o.win.refresh();
        }
    }

    /// Loads the media from Settings the first time round.
    pub(super) fn load_media_once(&mut self, ctx: &Context) {
        if self.pattern_image.is_none()
            && !self.settings.test_pattern.image.is_empty()
            && !self.pattern_image_tried
        {
            self.pattern_image_tried = true;
            self.load_pattern_image(ctx);
        }
    }

    /// Loads `images\<name>` from Settings, if set: a video at once (the output windows
    /// play it), a picture on a worker ([`Self::media_done`] takes it). The picture shown
    /// stays until the new one is ready, so the change can crossfade.
    pub(super) fn load_pattern_image(&mut self, ctx: &Context) {
        let name = self.settings.test_pattern.image.clone();
        self.hold_media_shown(&name);
        let before = self.pattern_video.take();
        self.media_note = None;
        // A full path, or a file inside `images\` (from earlier versions).
        if !Self::media_name_ok(&name) {
            if !name.is_empty() {
                tracing::warn!("test pattern image setting isn't a file; ignored");
            }
            self.pattern_image = None;
            return;
        }
        let path = self.media_path(&name);
        if seraphim_core::video::is_video(&name) {
            self.pattern_image = None;
            // Played by mpv or Windows in the output windows; nothing to decode here. A
            // link or a camera isn't a file: mpv says if it can't open it.
            if path.is_file() || seraphim_core::video::is_stream(&name) {
                if before.as_deref() != Some(name.as_str()) {
                    // Another video: it plays, and may say once that it can't.
                    self.video_paused = false;
                    self.video_fail_told = false;
                    self.pause_shown(false);
                    self.resume_shown(ctx);
                }
                if path.is_file() && before.as_deref() != Some(name.as_str()) {
                    // Its contents, not only its name: a picture renamed .mp4 is taken
                    // away again when the worker finds it ([`Self::media_done`]).
                    self.media_workers
                        .check_video(ctx, name.clone(), path.clone());
                }
                self.pattern_video = Some(name);
            }
            return;
        }
        self.media_workers.picture(ctx, name, path);
    }

    /// Another picture or video picked (`now`): the Media sections take it, and what the
    /// screens whose Media waits in Next show keeps its name ([`Show::media_picked`]).
    ///
    /// [`Show::media_picked`]: seraphim_core::show::Show::media_picked
    fn hold_media_shown(&mut self, now: &str) {
        self.keep_on_air_media();
        let was = self
            .pattern_image
            .as_ref()
            .map(|i| i.name.clone())
            .or_else(|| self.pattern_video.clone());
        if let Some(was) = was.filter(|w| w != now) {
            let taking: std::collections::HashSet<String> = self
                .show
                .screens
                .keys()
                .filter(|id| self.shows_panel_media(id) && !self.keeps_saved_media(id))
                .cloned()
                .collect();
            self.show.media_picked(now, &was, |id| taking.contains(id));
        }
    }

    /// Each screen whose Media waits in Next while the screen still shows media keeps
    /// that media as it was when it went to Next: its picture, and how it lies (fit,
    /// scale, offset, turn), so what is picked and set for Next doesn't reach the screen
    /// until it goes Live. Taken before any command or edit, and dropped once the screen
    /// no longer holds it. Not before each screen has its saved media back.
    pub(super) fn keep_on_air_media(&mut self) {
        if !self.show_restored {
            return;
        }
        self.keep_others_media();
        let held: Vec<(String, seraphim_core::show::Media)> = self
            .show
            .screens
            .iter()
            .filter(|(_, s)| s.staged.media)
            .filter_map(|(id, s)| Some((id.clone(), s.on_air.media.clone()?)))
            .collect();
        self.on_air_media
            .retain(|id, _| held.iter().any(|(h, _)| h == id));
        for (id, media) in held {
            if self.on_air_media.contains_key(&id) {
                continue;
            }
            let set = self.media_set(&id);
            let current = media.path.is_empty() || media.path == set.name;
            let picture = set
                .picture
                .filter(|i| current && i.name == set.name)
                .cloned();
            let look = set.look;
            let subtitles = if current {
                set.subtitles.clone()
            } else {
                media.subtitles
            };
            self.on_air_media.insert(
                id,
                OnAirMedia {
                    picture,
                    look,
                    subtitles,
                },
            );
        }
    }

    /// What screen `id` shows of `screen`'s media (`on_air`: as the screen shows it,
    /// else as Next would put it there): the picture (`None` for a video, or one still
    /// loading), the video's name, and how it lies.
    pub fn media_shown<'a>(
        &'a self,
        id: &str,
        screen: &'a seraphim_core::show::Screen,
        on_air: bool,
    ) -> (Option<&'a PatternImage>, Option<&'a str>, MediaLook) {
        let set = self.media_set(id);
        let Some(media) = &screen.media else {
            return (None, None, set.look);
        };
        let current = media.path.is_empty() || media.path == set.name;
        let kept = on_air
            .then(|| self.on_air_media.get(id))
            .flatten()
            .filter(|_| self.show.screens.get(id).is_some_and(|s| s.staged.media));
        match kept {
            Some(k) => {
                // A name as the recent list takes them (the show file can be edited).
                let video_named = !current
                    && Self::media_name_ok(&media.path)
                    && (seraphim_core::video::is_video(&media.path)
                        || seraphim_core::video::is_stream(&media.path));
                // None kept (a show from before a restart names one not loaded now): the
                // picked picture, as before names were kept, rather than none at all.
                let picture = k
                    .picture
                    .as_ref()
                    .or_else(|| set.picture.filter(|_| !video_named));
                let video = if video_named {
                    Some(media.path.as_str())
                } else {
                    set.video
                };
                (picture, video.filter(|_| picture.is_none()), k.look)
            }
            None => (set.picture, set.video, set.look),
        }
    }

    /// Takes what the media workers finished: the chosen picture (shown at once on every
    /// screen with media), and recent files' previews.
    pub(super) fn media_done(&mut self, ctx: &Context) {
        for done in self.media_workers.done() {
            match done {
                crate::media::Done::Picture { name, decoded } => {
                    let decoded = match decoded {
                        Ok(d) if self.others_wait_for(&name) => {
                            let picture = picture_of(ctx, name.clone(), d);
                            self.give_others(ctx, &picture);
                            if name == self.settings.test_pattern.image {
                                self.media_note = None;
                                self.pattern_image = Some(picture);
                                self.turn_pattern_image(ctx);
                                self.reopen_patterns(ctx);
                            }
                            continue;
                        }
                        Ok(d) => Ok(d),
                        Err(e) => {
                            self.others_unreadable(ctx, &name);
                            Err(e)
                        }
                    };
                    if name != self.settings.test_pattern.image {
                        // Another was chosen meanwhile.
                        continue;
                    }
                    match decoded {
                        Ok(d) => {
                            self.media_note = None;
                            self.pattern_image = Some(picture_of(ctx, name, d));
                            self.turn_pattern_image(ctx);
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "test pattern image not read");
                            self.pattern_image = None;
                            let file = file_name_of(&name);
                            self.media_note =
                                Some(match e.downcast_ref::<crate::media::WrongContent>() {
                                    Some(w) => {
                                        crate::messages::wrong_media(&self.i18n, &file, false, w.0)
                                    }
                                    None => self.i18n.t_args(
                                        "media-unreadable",
                                        &[
                                            ("name", file.into()),
                                            ("error", e.root_cause().to_string().into()),
                                        ],
                                    ),
                                });
                        }
                    }
                    self.reopen_patterns(ctx);
                }
                crate::media::Done::VideoChecked {
                    name,
                    mismatch: Some(m),
                } if self.pattern_video.as_deref() == Some(name.as_str()) => {
                    tracing::warn!(error = %m, "the chosen video isn't a video inside");
                    self.media_note = Some(crate::messages::wrong_media(
                        &self.i18n,
                        &file_name_of(&name),
                        true,
                        m,
                    ));
                    self.pattern_video = None;
                    self.reopen_patterns(ctx);
                    self.others_unreadable(ctx, &name);
                }
                crate::media::Done::VideoChecked {
                    name,
                    mismatch: Some(_),
                } => self.others_unreadable(ctx, &name),
                crate::media::Done::VideoChecked { .. } => {}
                crate::media::Done::Beside { name, files } => self.beside = Some((name, files)),
                crate::media::Done::Thumb { name, image } => {
                    let tex = image.map(
                        |crate::media::Thumb {
                             image: mut i,
                             size,
                             still,
                         }| {
                            if let Some(still) = still {
                                self.remote.keep_still(&name, still);
                            }
                            crate::icons::guard_transparent(&mut i);
                            let tex = ctx.load_texture(
                                format!("recent {name}"),
                                i,
                                // Mipmaps: drawn far smaller in the recent row, still smooth.
                                egui::TextureOptions::LINEAR
                                    .with_mipmap_mode(Some(egui::TextureFilter::Linear)),
                            );
                            (tex, size)
                        },
                    );
                    self.recent_thumbs.insert(name, tex);
                }
            }
        }
    }

    /// A file dialog for the video's subtitles, open in the video's folder.
    pub(super) fn choose_subtitles(&mut self, ctx: &Context) {
        let video = self.settings.test_pattern.image.clone();
        let mut dialog = rfd::FileDialog::new().add_filter(
            self.i18n.t("filter-subtitles"),
            seraphim_core::subtitles::TYPES,
        );
        if let Some(folder) = self.media_path(&video).parent() {
            dialog = dialog.set_directory(folder);
        }
        let title = self.i18n.t("file-dialog-subtitles");
        self.pick_file(ctx, dialog, title, move |p| Picked::Subtitles(p, video));
    }

    pub(super) fn choose_pattern_image(&mut self, ctx: &Context) {
        let dialog = rfd::FileDialog::new()
            .add_filter(self.i18n.t("filter-media"), &media_types())
            .add_filter(self.i18n.t("filter-pictures"), PICTURE_TYPES)
            .add_filter(
                self.i18n.t("filter-videos"),
                seraphim_core::video::VIDEO_TYPES,
            );
        let title = self.i18n.t("file-dialog-media");
        // For the screen the panel works on now, whichever it's on once a file is picked.
        let on = self.pattern_target().map(|m| m.gdi_name);
        self.pick_file(ctx, dialog, title, move |p| Picked::Media(p, on));
    }

    /// Looks for mpv (and yt-dlp beside it) on a worker: it reads folders, PATH's among
    /// them, so the UI never waits. One look at a time; the answer arrives in
    /// [`Self::sync_video_player`].
    pub(super) fn look_for_mpv(&mut self, ctx: &Context) {
        if self.mpv_look.is_some() || self.is_demo() {
            return;
        }
        let (tx, rx) = channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("find-mpv".into())
            .spawn(move || {
                let mpv = seraphim_win::video::find_mpv();
                let ytdlp = seraphim_win::video::find_ytdlp(mpv.as_deref());
                let _ = tx.send((mpv, ytdlp));
                wake.request_repaint();
            });
        if spawned.is_ok() {
            self.mpv_look = Some(rx);
        }
    }

    /// [`Self::ask_file`] for a file that's there.
    pub(super) fn pick_file(
        &mut self,
        ctx: &Context,
        dialog: rfd::FileDialog,
        title: String,
        then: impl FnOnce(PathBuf) -> Picked + Send + 'static,
    ) {
        self.ask_file(ctx, dialog, title, rfd::FileDialog::pick_file, then);
    }

    /// Shows a file dialog on a worker, with no owner window, so the main window and the
    /// Show panel stay usable while it's open (an owned dialog would block both). It's
    /// kept above every window, a pinned Seraphim's too, and asking again brings it
    /// forward. What's chosen arrives in [`Self::take_picked`], by `then`, which runs on the
    /// worker too. One at a time.
    pub(super) fn ask_file(
        &mut self,
        ctx: &Context,
        dialog: rfd::FileDialog,
        title: String,
        ask: fn(rfd::FileDialog) -> Option<PathBuf>,
        then: impl FnOnce(PathBuf) -> Picked + Send + 'static,
    ) {
        if let Some((open, _)) = &self.picking {
            if let Some(h) = seraphim_win::shell::own_window(open) {
                seraphim_win::shell::bring_forward(h);
            }
            return;
        }
        /// Says the dialog closed however its thread ends (a panic included), so
        /// `picking` is never left on.
        struct Closed(std::sync::mpsc::Sender<Picked>, Context);
        impl Drop for Closed {
            fn drop(&mut self) {
                let _ = self.0.send(Picked::Closed);
                self.1.request_repaint();
            }
        }
        let closed = Closed(self.picked_tx.clone(), ctx.clone());
        let dialog = dialog.set_title(&title);
        let spawned = std::thread::Builder::new()
            .name("file-dialog".into())
            .spawn(move || {
                if let Some(path) = ask(dialog) {
                    let _ = closed.0.send(then(path));
                }
                drop(closed);
            });
        match spawned {
            Ok(_) => {
                self.picking = Some((title, false));
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(e) => tracing::warn!(error = %e, "file dialog not shown"),
        }
    }

    /// Takes what a file dialog chose; brings a dialog that just opened forward.
    pub(super) fn take_picked(&mut self, ctx: &Context) {
        if let Some((title, raised @ false)) = &mut self.picking {
            match seraphim_win::shell::own_window(title) {
                Some(h) => {
                    seraphim_win::shell::bring_forward(h);
                    *raised = true;
                }
                // Not up yet.
                None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        for picked in self.picked_rx.try_iter().collect::<Vec<_>>() {
            match picked {
                Picked::Sound(slot, path) => self.put_sound(ctx, slot, &path),
                Picked::Media(path, on) => self.import_media(ctx, path, None, on),
                Picked::Subtitles(path, video) => {
                    let path = path.to_string_lossy().into_owned();
                    if self.settings.test_pattern.image == video
                        && seraphim_core::subtitles::is_file(&path)
                    {
                        let s = seraphim_core::subtitles::Subtitles::File(path);
                        self.dispatch(ctx, super::Command::SetSubtitles(s));
                    }
                }
                Picked::Profiles(path) => self.read_profiles(ctx, path),
                Picked::Exported(path, written) => self.profiles_exported(&path, &written),
                Picked::Closed => self.picking = None,
            }
        }
    }

    /// Uses a picture or video where it is (nothing is copied), through the same path a
    /// finished import takes ([`Self::imported_media`]). `dropped`: it was dropped on the
    /// canvas, over this screen's tile if any. `on`: the screen it was chosen for.
    pub(super) fn import_media(
        &mut self,
        ctx: &Context,
        src: PathBuf,
        dropped: Option<Option<String>>,
        on: Option<String>,
    ) {
        let name = src.display().to_string();
        let _ = self.imports_tx.send(Imported { name, dropped, on });
        ctx.request_repaint();
    }

    /// Where a picture or video in the recent list is: a full path as chosen, or (from
    /// earlier versions) a file name in `images\`.
    pub fn media_path(&self, name: &str) -> PathBuf {
        let p = std::path::Path::new(name);
        if p.is_absolute() || seraphim_core::video::is_stream(name) {
            p.to_path_buf()
        } else {
            self.startup.dirs.images().join(name)
        }
    }

    /// Whether `name` is a usable entry of the recent list: a full path, or a plain file
    /// name (the setting comes from a hand-editable file).
    pub(super) fn media_name_ok(name: &str) -> bool {
        !name.is_empty()
            && (std::path::Path::new(name).is_absolute()
                || seraphim_core::video::is_stream(name)
                || !(name.contains(['/', '\\', ':']) || name.starts_with('.')))
    }

    /// Uses media chosen or dropped.
    pub(super) fn imported_media(&mut self, ctx: &Context) {
        for done in self.imports_rx.try_iter().collect::<Vec<_>>() {
            let on = done.dropped.as_ref().map_or(&done.on, |g| g);
            if let Some(g) = on {
                if self.screen_id(g).is_none() {
                    // Its screen left meanwhile: kept in a place, and not shown on
                    // whichever screen the panel works on now.
                    let tp = &mut self.settings.test_pattern;
                    if Self::media_name_ok(&done.name)
                        && let Some(slot) = tp.place_for_new(&done.name, &tp.image)
                    {
                        tp.put(slot, &done.name);
                    }
                    continue;
                }
                self.media_target(ctx, g);
            }
            if done.dropped.is_some() {
                // Dropped media takes an empty place (not the one playing), unless it's
                // in one already.
                if let Some(slot) = self
                    .settings
                    .test_pattern
                    .place_for_new(&done.name, &self.settings.test_pattern.image)
                {
                    self.media_slot = slot;
                }
                // Dropped media fills its screen (Cover), at its fitted size.
                self.settings.test_pattern.fit = seraphim_core::settings::ImageFit::Cover;
                self.settings.test_pattern.scale_pct = 100;
            }
            self.use_recent_image(ctx, &done.name);
            if let Some(Some(g)) = done.dropped {
                self.edit_screen(ctx, &g, |s| {
                    s.media = Some(seraphim_core::show::Media::picked());
                });
            }
        }
    }

    /// Turns the media picture as asked, once (not on every drawing).
    ///
    /// The turned copy is made on a worker (a big picture at an odd angle takes a while);
    /// the screens show it once it's ready ([`Self::turned_image`]). One worker at a
    /// time: angles asked for meanwhile (R dragged) wait, and the latest is turned next.
    pub(super) fn turn_pattern_image(&mut self, ctx: &Context) {
        let want = self.orientation();
        if want == (0, MediaFlip::None)
            && let Some(i) = self.pattern_image.as_mut()
        {
            i.turned = None;
        }
        if self.turning.is_some() {
            return;
        }
        let to_turn = |i: &PatternImage, want: Orientation| {
            want != (0, MediaFlip::None) && i.turned.as_ref().is_none_or(|t| t.0 != want)
        };
        // The Show panel's screen's first, then the others' (after a restart).
        let next = self
            .pattern_image
            .as_ref()
            .map(|i| (i, want))
            .into_iter()
            .chain(self.screen_media.values().filter_map(|k| {
                let look = k.look;
                Some((k.picture.as_ref()?, (look.rotation_deg % 360, look.flip)))
            }))
            .find(|(i, want)| to_turn(i, *want));
        let Some((i, want)) = next else {
            return;
        };
        let (rgba, w, h, name) = (
            std::sync::Arc::clone(&i.rgba),
            i.width,
            i.height,
            i.name.clone(),
        );
        let (tx, rx) = channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("turn-picture".into())
            .spawn(move || {
                let (px, tw, th) = seraphim_core::patterns::orient(&rgba, w, h, want.0, want.1);
                let _ = tx.send((name, want, std::sync::Arc::new(px), tw, th));
                wake.request_repaint();
            });
        match spawned {
            Ok(_) => self.turning = Some(rx),
            Err(e) => tracing::warn!(error = %e, "picture not turned"),
        }
    }

    /// The mirror the screens show the media with: none for a moving picture, whose
    /// frames aren't mirrored (or turned).
    pub fn media_flip(&self) -> MediaFlip {
        if self
            .pattern_image
            .as_ref()
            .is_some_and(|i| i.animation.is_some())
        {
            MediaFlip::None
        } else {
            self.settings.test_pattern.flip
        }
    }

    /// How the media is turned (degrees) and mirrored.
    pub(super) fn orientation(&self) -> Orientation {
        let t = &self.settings.test_pattern;
        (t.rotation_deg % 360, t.flip)
    }

    /// A turned copy made by [`Self::turn_pattern_image`]: used if it's still for the
    /// picture and angle chosen, and the screens drawn again.
    pub(super) fn turned_image(&mut self, ctx: &Context) {
        use std::sync::mpsc::TryRecvError;
        let done = match self
            .turning
            .as_ref()
            .map(std::sync::mpsc::Receiver::try_recv)
        {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(done)) => Some(done),
            // The worker ended without a picture: free to turn again.
            Some(Err(TryRecvError::Disconnected)) => None,
        };
        self.turning = None;
        let want = self.orientation();
        let mut used = false;
        if let Some((name, got, px, w, h)) = done {
            let current = self.pattern_image.as_mut().map(|i| (i, want));
            let others = self.screen_media.values_mut().filter_map(|k| {
                let want = (k.look.rotation_deg % 360, k.look.flip);
                Some((k.picture.as_mut()?, want))
            });
            for (i, want) in current.into_iter().chain(others) {
                if i.name == name && want == got {
                    i.turned = Some((got, std::sync::Arc::clone(&px), w, h));
                    used = true;
                }
            }
        }
        if used {
            self.reopen_patterns(ctx);
        }
        // Another picture or angle was asked for while this one turned: that one now.
        self.turn_pattern_image(ctx);
    }

    /// The Show panel's Media picture plays along with the screen: a silent copy of the
    /// video, read at the screen's position, while a screen plays it; a camera's own
    /// frames while it's the media. Only while the picture is in view (the panel open and
    /// the Media section scrolled into sight), to spare the processor; never a link.
    pub(super) fn sync_live_video(&mut self, ctx: &Context) {
        let frame = ctx.cumulative_frame_nr();
        let in_view = ctx
            .data(|d| d.get_temp::<u64>(crate::views::pattern_window::media_in_view_id()))
            .is_some_and(|at| frame.saturating_sub(at) <= 2);
        let name = self.pattern_video.clone().filter(|n| {
            self.settings.ui.video_preview
                && self.pattern_window.is_some()
                && in_view
                && (seraphim_core::video::camera_of(n).is_some()
                    || !seraphim_core::video::is_stream(n))
        });
        let camera = name
            .as_deref()
            .is_some_and(|n| seraphim_core::video::camera_of(n).is_some());
        // Waiting in Preview on the panel's screen: no screen plays it, so the copy plays
        // from the start by its own clock.
        let waiting = self
            .pattern_target()
            .map(|m| self.show.screen(&m.key.id()))
            .is_some_and(|s| s.media.is_some() && s.staged.media);
        // A file follows the screen that plays it; a camera has no time to follow.
        let screen_at = name
            .as_ref()
            .and_then(|_| self.shown_outputs().find_map(|o| o.win.video_position()));
        let own_clock = match (&name, screen_at, waiting) {
            (Some(n), None, true) if !camera => {
                let started = match &self.preview_started {
                    Some((was, at)) if was == n => *at,
                    _ => std::time::Instant::now(),
                };
                self.preview_started = Some((n.clone(), started));
                Some(started.elapsed().as_secs_f64())
            }
            _ => {
                self.preview_started = None;
                None
            }
        };
        let at = if camera {
            Some(0.0)
        } else {
            screen_at.or(own_clock)
        };
        let (Some(name), Some(at)) = (name, at) else {
            self.live_video = None;
            self.live_video_tex = None;
            self.live_seen = None;
            self.live_retry = None;
            return;
        };
        // Runs on from the last report while it plays (reports come 2–10 times a second).
        let now = std::time::Instant::now();
        let seen = match self.live_seen {
            Some((p, when)) if p == at => (p, when),
            _ => (at, now),
        };
        self.live_seen = Some(seen);
        let run_on = if self.video_paused {
            0.0
        } else {
            now.duration_since(seen.1).as_secs_f64().min(1.0)
        };
        let target = seen.0 + run_on;
        // A camera's reader that ended (the screen's player took the camera, or it was
        // unplugged) leaves no frozen frame behind: the screen's own picture shows
        // instead, and it's tried again.
        if camera
            && self
                .live_video
                .as_ref()
                .is_some_and(|l| l.name == name && l.ended())
        {
            self.live_video_tex = None;
            let again = *self.live_retry.get_or_insert(now + LIVE_RETRY);
            if now < again {
                ctx.request_repaint_after(again - now);
                return;
            }
            self.live_retry = None;
            self.live_video = None;
        }
        if self.live_video.as_ref().is_none_or(|l| l.name != name) {
            self.live_video_tex = None;
            self.live_video =
                crate::media::LiveVideo::start(ctx, name.clone(), self.media_path(&name), target);
        }
        let Some(live) = &self.live_video else {
            return;
        };
        live.follow(target);
        if let Some(img) = live.newest() {
            match &mut self.live_video_tex {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.live_video_tex =
                        Some(ctx.load_texture("live video", img, egui::TextureOptions::LINEAR));
                }
            }
        }
    }

    /// The cameras shown (on a screen, or in the Show panel) have the effects chosen;
    /// without any, or once one's not in use, it's left as Windows has it.
    pub(super) fn sync_camera_effects(&mut self) {
        let effects = seraphim_core::camera_effects::CameraEffects::parse(
            &self.settings.test_pattern.camera_effects,
        );
        // The Show panel's camera, and those connected screens show now: a camera only
        // saved for a display that's away, or waiting in Preview, isn't opened.
        let camera_name = |v: &str| seraphim_core::video::camera_of(v).map(str::to_owned);
        let mut cameras: Vec<String> = Vec::new();
        if !effects.is_empty() && !self.is_demo() {
            cameras.extend(
                self.pattern_video
                    .as_deref()
                    .filter(|_| self.live_video.is_some())
                    .and_then(camera_name),
            );
            // (A duplicate has no output window of its own.)
            let screens = self.monitors().iter().filter(|m| m.mirror_of.is_none());
            cameras.extend(screens.filter_map(|m| {
                let id = m.key.id();
                let live = self.show.live(&id);
                self.media_shown(&id, &live, true).1.and_then(camera_name)
            }));
        }
        self.camera_effects.retain(|k| cameras.contains(&k.camera));
        for name in cameras {
            match self.camera_effects.iter_mut().find(|k| k.camera == name) {
                Some(k) => k.set(effects),
                None => self
                    .camera_effects
                    .extend(seraphim_win::camera_effects::Keeper::start(name, effects)),
            }
        }
    }

    /// The Show panel's Media picture has a copy playing (or trying to).
    pub fn live_video_running(&self) -> bool {
        self.live_video.is_some()
    }

    /// What screen `id`'s output window plays when the media it shows (`screen`) is a
    /// video.
    pub(super) fn video_spec(
        &self,
        id: &str,
        screen: &seraphim_core::show::Screen,
    ) -> Option<seraphim_win::video::VideoSpec> {
        let (_, name, look) = self.media_shown(id, screen, true);
        let name = name?;
        // One that shares nothing now: black, until it does.
        let feed = match seraphim_core::video::device_of(name) {
            Some(key) => Some(self.remote.feed(key)?),
            None => None,
        };
        let set = self.media_set(id);
        let t = &self.settings.test_pattern;
        // Those picked for Next, or for another video there, wait with it.
        let subtitles = self
            .on_air_media
            .get(id)
            .map_or(set.subtitles, |k| &k.subtitles);
        Some(seraphim_win::video::VideoSpec {
            path: self.media_path(name),
            feed,
            fit: look.fit,
            scale: f64::from(look.scale_pct) / 100.0,
            looping: set.looping,
            muted: set.muted,
            volume_pct: set.volume_pct,
            fade_ms: t.fade_ms,
            offset: look.offset,
            rotation_deg: look.rotation_deg % 360,
            flip: look.flip,
            camera_size: seraphim_core::video::camera_of(name).and(t.camera_size()),
            // Set per screen as its output takes it.
            white: false,
            subtitles: subtitles.clone(),
            mpv: self.mpv.then(|| self.mpv_found.clone()).flatten(),
        })
    }

    /// Settings → Show → Video Player: looks for mpv again a moment after Settings opens
    /// (it may just have been put in place) and when the choice is opened, and follows the
    /// choice; playing videos move to the player that now applies.
    pub(super) fn sync_video_player(&mut self, ctx: &Context) {
        /// Long enough for Settings to have drawn its first frames.
        const AFTER_OPENING: std::time::Duration = std::time::Duration::from_millis(600);
        let before = self.mpv.then(|| self.mpv_found.clone()).flatten();
        if self.settings_open && !self.mpv_settings_seen {
            self.mpv_look_at = Some(std::time::Instant::now() + AFTER_OPENING);
            ctx.request_repaint_after(AFTER_OPENING);
        }
        self.mpv_settings_seen = self.settings_open;
        if self
            .mpv_look_at
            .is_some_and(|at| std::time::Instant::now() >= at)
        {
            self.mpv_look_at = None;
            if self.settings_open {
                self.look_for_mpv(ctx);
            }
        }
        match self
            .mpv_look
            .as_ref()
            .map(std::sync::mpsc::Receiver::try_recv)
        {
            Some(Ok((found, ytdlp))) => {
                self.mpv_look = None;
                if found != self.mpv_found {
                    tracing::info!(found = found.is_some(), "video: mpv looked for again");
                    self.mpv_found = found;
                }
                // yt-dlp on its own: it may turn up beside an mpv that stayed put.
                if ytdlp != self.ytdlp_exe {
                    tracing::info!(found = ytdlp.is_some(), "video: yt-dlp looked for again");
                    self.ytdlp = ytdlp.is_some();
                    self.ytdlp_exe = ytdlp;
                }
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => self.mpv_look = None,
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => {}
        }
        let choice = self.settings.test_pattern.video_player;
        self.mpv = seraphim_core::video::uses_mpv(choice, self.mpv_found.is_some());
        if self.mpv.then(|| self.mpv_found.clone()).flatten() != before {
            tracing::info!(mpv = self.mpv, ?choice, "video: player changed");
            self.reopen_patterns(ctx);
        }
    }

    /// Whether `name` can be used: a link or camera, or a file that's there.
    fn media_there(&self, name: &str) -> bool {
        Self::media_name_ok(name)
            && (self.media_path(name).is_file() || seraphim_core::video::is_stream(name))
    }

    /// Whether screen `gdi` can be given media `name`: it has it, or it's there to be
    /// used. Else what it has already would go Live instead.
    pub fn can_show(&self, gdi: &str, name: &str) -> bool {
        self.screen_id(gdi)
            .is_some_and(|id| self.media_set(&id).name == name)
            || self.media_there(name)
    }

    /// Uses a picture or video from the recent list, where it is.
    pub(super) fn use_recent_image(&mut self, ctx: &Context, name: &str) {
        if !self.media_there(name) {
            return;
        }
        // A video or a link wants mpv: if it isn't found, look again (it may have just been
        // put in place); the video moves to mpv if it turns up.
        if self.mpv_found.is_none()
            && (seraphim_core::video::is_video(name) || seraphim_core::video::is_stream(name))
        {
            self.look_for_mpv(ctx);
        }
        self.media_slot = self.settings.test_pattern.remember(name, self.media_slot);
        // Subtitles belong to their video.
        if self.settings.test_pattern.image != name {
            self.settings.test_pattern.subtitles = Default::default();
        }
        name.clone_into(&mut self.settings.test_pattern.image);
        self.load_pattern_image(ctx);
        self.reopen_patterns(ctx);
    }

    /// A small preview of a recent picture or video, made on a worker the first time it's
    /// asked for.
    pub fn recent_thumb(&self, name: &str) -> Option<&egui::TextureHandle> {
        self.recent_thumbs.get(name)?.as_ref().map(|(t, _)| t)
    }

    /// A recent picture's or video's size in pixels, once its preview is made.
    pub fn recent_size(&self, name: &str) -> Option<(u32, u32)> {
        let made = |name| self.recent_thumbs.get(name)?.as_ref().map(|(_, s)| *s);
        if let Some(key) = seraphim_core::video::device_of(name) {
            let format = self.remote.share(key)?.format;
            return Some(format.size_now(made(name)));
        }
        made(name)
    }

    pub(super) fn load_recent_thumbs(&mut self, ctx: &Context) {
        let open = self.pattern_window.is_some();
        if !open {
            self.recent_checked = false;
            // The remote's devices show them too.
            if !self.remote.is_on() {
                return;
            }
        }
        // Each time the pattern window opens, a worker looks for recent pictures and
        // videos deleted since (a file looked for on a sleeping drive or an offline share
        // can take seconds). Only a file missing from a folder that's there counts as
        // gone: an unplugged drive's pictures stay for when it's back. The one in use
        // stays, to say it's missing.
        if open && !std::mem::replace(&mut self.recent_checked, true) {
            let entries: Vec<(String, PathBuf)> = self
                .settings
                .test_pattern
                .recent()
                .into_iter()
                .filter(|n| *n != self.settings.test_pattern.image)
                .map(|n| (n.to_owned(), self.media_path(n)))
                .collect();
            let (tx, rx) = std::sync::mpsc::channel();
            let wake = ctx.clone();
            let spawned = std::thread::Builder::new()
                .name("recent-check".into())
                .spawn(move || {
                    let gone: Vec<String> = entries
                        .into_iter()
                        .filter(|(_, p)| {
                            p.parent().is_some_and(std::path::Path::is_dir) && !p.exists()
                        })
                        .map(|(n, _)| n)
                        .collect();
                    if !gone.is_empty() {
                        let _ = tx.send(gone);
                        wake.request_repaint();
                    }
                });
            match spawned {
                Ok(_) => self.recent_gone = Some(rx),
                Err(e) => tracing::warn!(error = %e, "recent pictures not checked"),
            }
        }
        if let Some(gone) = self.recent_gone.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.recent_gone = None;
            for name in gone {
                tracing::info!("a recent picture's file is gone; left out of the list");
                self.settings.test_pattern.forget(&name);
                self.recent_thumbs.remove(&name);
                self.thumbs_asked.remove(&name);
                self.remote.drop_still(&name);
            }
        }
        let missing: Vec<String> = self
            .settings
            .test_pattern
            .recent()
            .into_iter()
            .chain(self.remote_media())
            .filter(|n| !self.recent_thumbs.contains_key(*n) && !self.thumbs_asked.contains(*n))
            .map(str::to_owned)
            .collect();
        for name in missing {
            let path = self.media_path(&name);
            self.thumbs_asked.insert(name.clone());
            // A link has no frame to read here: its place shows a video icon.
            if seraphim_core::video::is_stream(&name) {
                continue;
            }
            self.media_workers
                .thumb(ctx, name, path, RECENT_THUMB.0, RECENT_THUMB.1);
        }
    }

    /// Pictures and videos dropped from Explorer: used where they are and shown as media
    /// on the monitor whose tile they were dropped on (else the selected one).
    pub(super) fn dropped_files(&mut self, ctx: &Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        let at = if files.is_empty() {
            None
        } else {
            file_drag_pos(ctx)
        };
        // Sound files go to the soundboard.
        if let Some(sound) = files.iter().map(|f| f.path().to_path_buf()).find(|p| {
            p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                let e = e.to_ascii_lowercase();
                seraphim_core::sounds::SOUND_TYPES.contains(&e.as_str())
                    || seraphim_core::playlist::PLAYLIST_TYPES.contains(&e.as_str())
            })
        }) {
            self.drop_sound(ctx, &sound, at);
            return;
        }
        let Some(path) = files
            .iter()
            .map(|f| f.path().to_path_buf())
            .find(|p| is_media_file(p))
        else {
            return;
        };
        // On the docked Show panel's Media section: the panel takes it (`DropMedia`).
        let on_panel: Option<egui::Rect> = ctx
            .data(|d| d.get_temp(crate::views::pattern_window::media_drop_id()))
            .filter(|_| self.patterns_docked());
        if on_panel.is_some_and(|r| at.is_some_and(|p| r.contains(p))) {
            return;
        }
        let tiles: Vec<(String, egui::Rect)> = ctx
            .data(|d| d.get_temp(egui::Id::unique(crate::views::canvas::TILE_RECTS_KEY)))
            .unwrap_or_default();
        let target = at
            .and_then(|p| {
                tiles
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(g, _)| g.clone())
            })
            .or_else(|| {
                let k = self.selected.as_ref()?;
                self.monitors()
                    .iter()
                    .find(|m| &m.key == k)
                    .map(|m| m.gdi_name.clone())
            });
        self.import_media(ctx, path, Some(target), None);
    }
}

/// A file's name from its full path (or the name itself).
pub(super) fn file_name_of(name: &str) -> String {
    std::path::Path::new(name)
        .file_name()
        .map_or_else(|| name.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// Recent pictures' and videos' previews, at most this size in px (their shape kept):
/// drawn small in the Show panel's recent row, and, for a video, as its large picture
/// too (the section's width, sharp at 200 %).
pub(super) const RECENT_THUMB: (u32, u32) = (720, 405);

/// The chosen picture's preview in the swatch and picker, longest side in pixels.
pub(super) const PREVIEW_SIDE: f64 = 136.0;

/// The media picture's copy for the tiles, px on its longer side: sharp on a large tile
/// at 200 %.
pub const SHARP_SIDE: f64 = 1600.0;

/// Where the pointer is, in this window's points, while a file is dragged in from
/// Explorer or dropped. The window gets no pointer moves during such a drag (and the
/// drop's own point isn't passed on), so egui's pointer is stale then: the cursor is
/// asked for instead.
pub fn file_drag_pos(ctx: &Context) -> Option<egui::Pos2> {
    let fallback = ctx.input(|i| i.pointer.hover_pos());
    let Some((x, y)) = seraphim_win::shell::cursor_pos() else {
        return fallback;
    };
    // egui gives the window's place in its points (zoom included), as everything else.
    let Some(inner) = ctx.input(|i| i.viewport().inner_rect) else {
        return fallback;
    };
    let ppp = ctx.pixels_per_point();
    Some(egui::pos2(
        x as f32 / ppp - inner.min.x,
        y as f32 / ppp - inner.min.y,
    ))
}

/// A turned copy of the media picture: its name, the turn and mirror, its pixels and size.
pub(super) type TurnedPicture = (String, Orientation, std::sync::Arc<Vec<u8>>, u32, u32);

/// The media's turn, degrees clockwise, and its mirror.
pub type Orientation = (u32, MediaFlip);

/// A recent file's preview, and the file's size in pixels.
pub(super) type RecentThumb = (egui::TextureHandle, (u32, u32));

/// Picture and video extensions together, for the Choose dialog.
pub(super) fn media_types() -> Vec<&'static str> {
    PICTURE_TYPES
        .iter()
        .chain(seraphim_core::video::VIDEO_TYPES)
        .copied()
        .collect()
}

/// Whether `path` is a picture or a video the media can show, by its extension.
pub fn is_media_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        let e = e.to_ascii_lowercase();
        PICTURE_TYPES.contains(&e.as_str())
            || seraphim_core::video::VIDEO_TYPES.contains(&e.as_str())
    })
}

/// A picture or video chosen or dropped, with what to do next.
pub(super) struct Imported {
    /// Its full path, as the recent list keeps it.
    name: String,
    /// Dropped on the canvas: shown on that screen (if one was under the pointer or
    /// selected). `None`: chosen in the dialog.
    dropped: Option<Option<String>>,
    /// Chosen in the dialog: the screen the Show panel was on when it opened.
    on: Option<String>,
}

/// How the media lies on a screen: Settings' fit, scale, offset and turn for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaLook {
    pub fit: seraphim_core::settings::ImageFit,
    pub scale_pct: u32,
    pub offset: (i32, i32),
    pub rotation_deg: u32,
    pub flip: MediaFlip,
}

impl MediaLook {
    pub fn of(tp: &seraphim_core::settings::TestPatternSettings) -> Self {
        Self {
            fit: tp.fit,
            scale_pct: tp.scale_pct,
            offset: (tp.offset_x, tp.offset_y),
            rotation_deg: tp.rotation_deg,
            flip: tp.flip,
        }
    }
}

/// Media a screen shows while its Media section waits in Next
/// ([`SeraphimApp::keep_on_air_media`]).
#[derive(Clone)]
pub struct OnAirMedia {
    /// Its picture as it was (turned as it was); `None`: a video, or none decoded then.
    pub picture: Option<PatternImage>,
    pub look: MediaLook,
    pub subtitles: seraphim_core::subtitles::Subtitles,
}

/// The decoded picture for the media layer.
#[derive(Clone)]
pub struct PatternImage {
    /// Its entry in the recent list: a full path, or a file name in `images\`.
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// RGBA pixels (the first frame of an animation).
    pub rgba: std::sync::Arc<Vec<u8>>,
    /// All its frames, when it moves (GIF, WebP, APNG).
    pub animation: Option<std::sync::Arc<seraphim_core::animation::Animation>>,
    /// When it was loaded: every screen's animation counts from here, so they agree.
    pub loaded_at: std::time::Instant,
    /// Small preview for the swatch and picker.
    pub texture: egui::TextureHandle,
    /// A larger copy (up to [`SHARP_SIDE`] px across) for the tiles and the Show panel.
    pub sharp: egui::TextureHandle,
    /// The still picture turned and mirrored as asked: the turn (degrees) and mirror,
    /// its pixels and size. `None` when it's as it is. A moving picture's frames aren't.
    pub turned: Option<(Orientation, std::sync::Arc<Vec<u8>>, u32, u32)>,
}

/// A decoded picture ready to show, with its small copies for the previews.
fn picture_of(ctx: &Context, name: String, d: crate::media::Decoded) -> PatternImage {
    let (w, h) = d.still.dimensions();
    // A small copy for previews in the swatch and picker.
    let k = (PREVIEW_SIDE / f64::from(w.max(h).max(1))).min(1.0);
    let thumb = image::imageops::thumbnail(
        &d.still,
        ((f64::from(w) * k).round() as u32).max(1),
        ((f64::from(h) * k).round() as u32).max(1),
    );
    let mut preview = egui::ColorImage::from_rgba_unmultiplied(
        [thumb.width() as usize, thumb.height() as usize],
        thumb.as_raw(),
    );
    crate::icons::guard_transparent(&mut preview);
    let texture = ctx.load_texture("pattern image", preview, egui::TextureOptions::LINEAR);
    // A larger copy for the tiles and the Show panel's picture, so
    // the picture itself shows there, sharp.
    let k = (SHARP_SIDE / f64::from(w.max(h).max(1))).min(1.0);
    let big = image::imageops::resize(
        &d.still,
        ((f64::from(w) * k).round() as u32).max(1),
        ((f64::from(h) * k).round() as u32).max(1),
        image::imageops::FilterType::Triangle,
    );
    let mut big_image = egui::ColorImage::from_rgba_unmultiplied(
        [big.width() as usize, big.height() as usize],
        big.as_raw(),
    );
    crate::icons::guard_transparent(&mut big_image);
    let sharp = ctx.load_texture(
        "pattern image sharp",
        big_image,
        egui::TextureOptions::LINEAR,
    );
    PatternImage {
        name,
        width: w,
        height: h,
        rgba: std::sync::Arc::new(d.still.into_raw()),
        animation: d.animation,
        loaded_at: std::time::Instant::now(),
        texture,
        sharp,
        turned: None,
    }
}
