//! Each screen's output window: what it draws (pattern, media, clock, message), redrawn
//! when that changes, and the clocks' ticks.

use egui::Context;
use seraphim_core::model::{IRect, MonitorKey};

use super::SeraphimApp;
use super::marks::{Cues, cue_icons, mark_grow, mark_silhouette, paint_alpha, paint_icon};

impl SeraphimApp {
    /// The test pattern showing on a monitor, if any.
    pub fn pattern_on(&self, gdi_name: &str) -> Option<seraphim_core::patterns::Pattern> {
        self.screen_id(gdi_name)
            .and_then(|id| self.show.live(&id).pattern)
    }

    /// Shows a test pattern on a monitor (or none), over its other layers.
    pub(super) fn show_pattern(
        &mut self,
        ctx: &Context,
        gdi_name: String,
        pattern: Option<seraphim_core::patterns::Pattern>,
    ) {
        let Some(id) = self.screen_id(&gdi_name) else {
            return;
        };
        let before = self.show.live(&id);
        // No pattern: off the screen, even while the section waits in Next.
        self.show.update(&id, |s| match pattern {
            Some(_) => s.pattern = pattern,
            None => s.switch_off(seraphim_core::show::Section::Pattern),
        });
        self.refresh_output(ctx, &gdi_name);
        self.restack_if_changed(ctx, &before, &id);
        self.mirror_to_partner(ctx, &gdi_name);
        self.sync_screens(ctx, &gdi_name);
    }

    /// What monitor `key`'s output window draws for `screen`: its layers and the chosen
    /// picture, and, when it's joined, which part of the pair's picture is its own.
    pub(super) fn output_state(
        &self,
        screen: &seraphim_core::show::Screen,
        key: &MonitorKey,
    ) -> OutputState {
        let span = self.span_of(key).and_then(|s| {
            Some(SpanCut {
                width: s.width,
                height: s.height,
                slice: s.slice(key)?,
                overlap: (s.overlap_px > 0)
                    .then(|| (s.seam(), s.axis == seraphim_core::join::Axis::Across)),
            })
        });
        // Turned as asked (made once, in `turn_pattern_image`); a screen whose Media waits
        // in Next keeps the picture it shows, laid as it was.
        let (picture, _, look) = self.media_shown(&key.id(), screen, true);
        let image = picture.map(|i| match &i.turned {
            Some((_, rgba, w, h)) => (std::sync::Arc::clone(rgba), *w, *h),
            None => (std::sync::Arc::clone(&i.rgba), i.width, i.height),
        });
        let animation =
            picture.and_then(|i| Some((std::sync::Arc::clone(i.animation.as_ref()?), i.loaded_at)));
        OutputState {
            screen: screen.clone(),
            image,
            animation,
            fit: look.fit,
            scale: f64::from(look.scale_pct) / 100.0,
            offset: look.offset,
            span,
            markers: self.marker_block(key),
            svgs: std::sync::Arc::clone(&self.folders.svgs),
            cues: Cues {
                heads_up: self.settings.sounds.chime_at_warning,
                ending: self.settings.sounds.bells_at_zero,
            },
            paused_label: self.i18n.t("show-paused"),
        }
    }

    /// The ChArUco markers screen `key`'s board uses: an equal share of the dictionary
    /// for each screen of the extended desktop, left to right, so no marker shows on two.
    /// A duplicate shows its source's; a joined pair, its leading screen's.
    pub(super) fn marker_block(&self, key: &MonitorKey) -> seraphim_core::charuco::Block {
        let monitors = self.monitors();
        let mut screens: Vec<&seraphim_core::model::Monitor> =
            monitors.iter().filter(|m| m.mirror_of.is_none()).collect();
        screens.sort_by_key(|m| (m.rect.x, m.rect.y));
        let lead = self
            .span_of(key)
            .map_or_else(|| key.clone(), |s| s.slices[0].0.clone());
        let source = monitors.iter().find(|m| m.key == lead).map(|m| {
            m.mirror_of
                .and_then(|n| {
                    monitors
                        .iter()
                        .find(|s| s.number == n && s.mirror_of.is_none())
                })
                .unwrap_or(m)
        });
        let index = source
            .and_then(|s| screens.iter().position(|m| m.key == s.key))
            .unwrap_or(0);
        seraphim_core::charuco::Block::of(index, screens.len())
    }

    /// A timer key pressed on a screen showing its timer, with the keyboard there: what
    /// the key does over the screen's tile (← −1 min, → +1, ↑ +10, ↓ −5).
    fn timer_key(&mut self, ctx: &Context, gdi: String, k: seraphim_win::pattern::TimerKey) {
        use super::{Command, ScreenEdit};
        use seraphim_core::show::ClockMode;
        use seraphim_win::pattern::TimerKey;
        let Some(id) = self.screen_id(&gdi) else {
            return;
        };
        let clock = self.show.live(&id).clock;
        let snd = &self.settings.sounds;
        // On the clock the screen shows, not one that waits in Next.
        let on_screen = |edit| ScreenEdit::OnScreen(Box::new(edit));
        let cmd = match k {
            TimerKey::StartPause => Command::Screen(gdi, on_screen(ScreenEdit::StartPause)),
            TimerKey::Reset => Command::Screen(gdi, on_screen(ScreenEdit::Reset)),
            TimerKey::Adjust(secs) => Command::Screen(gdi, on_screen(ScreenEdit::Adjust(secs))),
            TimerKey::Mode => {
                let last: ClockMode = ctx
                    .data(|d| {
                        d.get_temp(crate::views::pattern_window::timer::last_countdown_id(&gdi))
                    })
                    .unwrap_or(ClockMode::DEFAULT_COUNTDOWN);
                let next = crate::views::pattern_window::timer::next_mode(
                    clock.as_ref().map(|c| c.mode),
                    last,
                );
                Command::Screen(gdi, on_screen(ScreenEdit::Clock(Some(next))))
            }
            TimerKey::Bells => Command::SetBellsAtZero(!snd.bells_at_zero),
            TimerKey::Chime => Command::SetChimeAtWarning(!snd.chime_at_warning),
            TimerKey::Black => Command::FadeBlackout(gdi),
        };
        self.dispatch(ctx, cmd);
    }

    /// Opens, updates or closes a screen's output window to match its layers.
    pub(super) fn refresh_output(&mut self, ctx: &Context, gdi_name: &str) {
        let Some(id) = self.screen_id(gdi_name) else {
            return;
        };
        let screen = self.show.live(&id);
        if !screen.takes_input() || self.is_demo() {
            // Dropping the handle closes the window; a pattern, picture, timer or message
            // taken away fades out first, over the Fade Time.
            if let Some(o) = self.outputs.remove(gdi_name) {
                let showed = {
                    let s = seraphim_core::locks::lock(&o.shared);
                    s.screen.pattern.is_some()
                        || s.screen.media.is_some()
                        || s.screen.clock.is_some()
                        || !s.screen.message.is_empty()
                };
                let ms = self.settings.test_pattern.fade_ms;
                if showed && ms > 0 && !self.is_demo() {
                    o.win.retire();
                    o.win.fade_window(0, ms);
                    let until =
                        std::time::Instant::now() + std::time::Duration::from_millis(u64::from(ms));
                    self.closing_outputs.push((until, gdi_name.to_owned(), o));
                    // Still on its screen while it fades: Seraphim stays above it.
                    self.restack(ctx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(ms)));
                }
            }
            return;
        }
        let Some(key) = self
            .monitors()
            .iter()
            .find(|m| m.gdi_name == gdi_name)
            .map(|m| m.key.clone())
        else {
            return;
        };
        let state = self.output_state(&screen, &key);
        let video = self.video_spec(&id, &screen).map(|mut v| {
            // Media White shows round a video as round a picture.
            v.white = state.screen.media_white;
            v.muted |= self.silenced(gdi_name)
                || self.heard_elsewhere(gdi_name, &v.path.to_string_lossy());
            v
        });
        let as_media = screen.media.is_some();
        let fade_ms = self.settings.test_pattern.fade_ms;
        let paused = self.media_set(&id).paused;
        let path = video.as_ref().map(|v| v.path.clone());
        if let Some(o) = self.outputs.get_mut(gdi_name) {
            // A new pattern or picture crossfades, as does the timer or message coming or
            // going (Preview ↔ Live); a ticking clock just changes.
            let fade;
            {
                let mut s = seraphim_core::locks::lock(&o.shared);
                // A new picture only fades where it shows.
                let shows_picture = state.screen.media.is_some();
                fade = s.screen.pattern != state.screen.pattern
                    || s.screen.media.is_some() != state.screen.media.is_some()
                    || s.screen.clock.is_some() != state.screen.clock.is_some()
                    || s.screen.message.is_empty() != state.screen.message.is_empty()
                    || (shows_picture && !same_picture(&s, &state));
                *s = state
            };
            o.win
                .set_faded(screen.pattern, if fade { fade_ms } else { 0 });
            // Another video starts paused or playing as its media is, not as the one before
            // it here was.
            if path.is_some() && path != o.video {
                o.win.set_video_paused(paused);
            }
            o.video = path;
            o.win.set_video(video, as_media);
            return;
        }
        // A window closed on this monitor (dropped handles join their thread) has already
        // queued its Closed event; take it now, or it would close the new window.
        self.pattern_events(ctx);
        let Some(m) = self.monitors().iter().find(|m| m.gdi_name == gdi_name) else {
            return;
        };
        let shared = std::sync::Arc::new(std::sync::Mutex::new(state));
        let reader = std::sync::Arc::clone(&shared);
        let render: seraphim_win::pattern::Render = std::sync::Arc::new(move |p, w, h| {
            // A copy drawn from (its pictures are shared), so the lock isn't held while a
            // pattern file is drawn and the UI thread can update the state meanwhile.
            let st = seraphim_core::locks::lock(&reader).clone();
            render_screen(&st, p, w, h)
        });
        let wake = ctx.clone();
        match seraphim_win::pattern::PatternWindow::open(
            gdi_name.to_owned(),
            m.rect,
            screen.pattern,
            render,
            self.pattern_tx.clone(),
            std::sync::Arc::new(move || wake.request_repaint()),
            // Whatever it shows fades in, as a change crossfades.
            fade_ms,
        ) {
            Ok(win) => {
                win.set_video(video, as_media);
                if paused {
                    win.set_video_paused(true);
                }
                self.outputs.insert(
                    gdi_name.to_owned(),
                    Output {
                        win,
                        shared,
                        video: path,
                    },
                );
                self.restack(ctx);
            }
            Err(e) => tracing::error!(error = %e, screen = gdi_name, "output window not opened"),
        }
    }

    /// The PC and its displays don't sleep while a screen shows something.
    pub(super) fn keep_awake_tick(&mut self) {
        let on = self.settings.show.keep_awake
            && self
                .timer_screens()
                .iter()
                .any(|(_, id)| self.show.screen(id).shows_something());
        if on != self.awake {
            self.awake = on;
            seraphim_win::os::keep_awake(on);
        }
    }

    /// Clocks tick: each output window with a clock is drawn again once a second.
    pub(super) fn tick_clocks(&mut self, ctx: &Context) {
        let now = seraphim_win::os::now();
        // A countdown on a connected or virtual screen just turned orange or reached zero: the
        // bell (Heads Up), the three bells and the fade to black, each if asked for.
        let from = self.bells_checked.replace(now.unix).unwrap_or(now.unix);
        if from < now.unix {
            // A bell that would come late (the UI thread waited on a file dialog) is left
            // out; the fade still happens (`Clock::cues`).
            let mut warned = false;
            let mut ring_zero = false;
            let mut zero: Vec<String> = Vec::new();
            for (gdi, id) in self.timer_screens() {
                if let Some(c) = self.show.live(&id).clock {
                    let cues = c.cues(from, now.unix);
                    warned |= cues.heads_up;
                    ring_zero |= cues.bells;
                    if cues.zero {
                        zero.push(gdi);
                    }
                }
            }
            let s = &self.settings.sounds;
            let (chime, bells, fade) = (s.chime_at_warning, s.bells_at_zero, s.fade_at_zero);
            // A bell to come: the sound output is kept awake, so it's heard from its start.
            self.bells_ahead = (chime || bells)
                && self.timer_screens().iter().any(|(_, id)| {
                    self.show
                        .live(id)
                        .clock
                        .is_some_and(|c| c.zero_ahead(now.unix))
                });
            self.sync_sound_expected();
            if warned && chime {
                // Heads Up: the single bell.
                self.press_sound(
                    seraphim_core::sounds::DING,
                    seraphim_core::playlist::How::Key,
                );
            }
            if ring_zero && bells {
                self.press_sound(
                    seraphim_core::sounds::BELLS,
                    seraphim_core::playlist::How::Key,
                );
            }
            if fade {
                for g in zero {
                    // No overtime: the count stops at 0:00 (paused there) as the screen
                    // fades to black.
                    if let Some(id) = self.screen_id(&g) {
                        self.show.update(&id, |s| {
                            if let Some(c) = s.shown_clock_mut() {
                                c.paused_at = c.ends_at;
                            }
                        });
                        self.refresh_output(ctx, &g);
                    }
                    if !self.is_blacked_out(&g) {
                        self.fade_blackout(ctx, g);
                    }
                }
            }
        }
        // The longest overtime on any screen in the main window's title (the taskbar).
        let overtime = self
            .timer_screens()
            .iter()
            .filter_map(|(_, id)| self.show.live(id).clock?.overtime(now))
            .max();
        let title = seraphim_core::show::main_title(&self.i18n.t("app-name"), overtime);
        if title != self.main_title {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::Title(title.clone()),
            );
            self.main_title = title;
        }
        // The output windows tick their clocks themselves (`render_whole`'s next_in).
        let any = self
            .outputs
            .values()
            .any(|o| seraphim_core::locks::lock(&o.shared).screen.clock.is_some());
        // A virtual screen's has a tile too, and its cues are the PC's to give.
        let on_tiles = self.timer_screens().iter().any(|(_, id)| {
            let s = self.show.screen(id);
            s.clock.is_some() || s.on_air.clock.is_some()
        });
        if any || on_tiles {
            // The next second, on the screens and on the tiles.
            ctx.request_repaint_after(CLOCK_TICK);
        }
    }

    /// Stop: every screen showing the Show panel's media fades to black over the Fade Time (staying
    /// black), and once it's black the media comes off it ([`Self::finish_video_stop`]).
    pub(super) fn stop_video(&mut self, ctx: &Context) {
        // Another screen's Stop still fading ends with this one's.
        let earlier = self.video_stopping.take().map_or_else(Vec::new, |(_, s)| s);
        let mut screens: Vec<String> = self
            .timer_screens()
            .into_iter()
            // Only where the media shows: one held on Stage isn't on the screen.
            .filter(|(_, id)| self.shows_panel_media(id) && self.show.live(id).media.is_some())
            .map(|(gdi, _)| gdi)
            .collect();
        if screens.is_empty() {
            // Nothing to fade: paused now, while the panel is still on the screen meant.
            self.pause_shown(true);
        }
        // Those in sync with them stop too.
        screens.extend(self.in_sync_with(&screens));
        self.note_stopped(&screens);
        for g in &screens {
            if !self.is_blacked_out(g) {
                self.fade_blackout(ctx, g.clone());
                self.stop_blackouts.push(g.clone());
            }
        }
        for g in earlier {
            if !screens.contains(&g) {
                screens.push(g);
            }
        }
        let ms = u64::from(self.settings.test_pattern.fade_ms);
        let at = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        self.video_stopping = Some((at, screens));
        ctx.request_repaint_after(std::time::Duration::from_millis(ms));
    }

    /// The second half of Stop: once the fade to black is done, the media comes off the
    /// screens behind it and their video is paused for next time (the Show panel may be
    /// on another screen by now, whose video plays on).
    pub(super) fn finish_video_stop(&mut self, ctx: &Context) {
        let Some((at, _)) = &self.video_stopping else {
            return;
        };
        let now = std::time::Instant::now();
        if now < *at {
            ctx.request_repaint_after(*at - now);
            return;
        }
        let Some((_, screens)) = self.video_stopping.take() else {
            return;
        };
        for g in screens {
            // Disconnected during the fade: nothing of its to pause.
            if self.screen_id(&g).is_none() {
                continue;
            }
            self.edit_screen(ctx, &g, |s| {
                s.take_off_screen(seraphim_core::show::Section::Media);
            });
            self.pause_on(ctx, &g, true);
        }
    }

    /// Playing again after Stop: screen `gdi_name`, if Stop faded it to black, fades back
    /// (a blackout of your own stays).
    pub(super) fn resume_after_stop(&mut self, ctx: &Context, gdi_name: &str) {
        let before = self.stop_blackouts.len();
        self.stop_blackouts.retain(|g| g != gdi_name);
        if self.stop_blackouts.len() != before && self.is_blacked_out(gdi_name) {
            self.fade_blackout(ctx, gdi_name.to_owned());
        }
    }

    /// A joined screen's partner takes its layers (pattern, media, clock and message,
    /// mask): the pair
    /// shows one picture. Blackouts and audience marks stay each screen's own.
    pub(super) fn mirror_to_partner(&mut self, ctx: &Context, gdi_name: &str) {
        let Some(m) = self.monitors().iter().find(|m| m.gdi_name == gdi_name) else {
            return;
        };
        let key = m.key.clone();
        if self.span_of(&key).is_none() {
            return;
        }
        let Some(partner) = seraphim_core::join::join_of(&self.joins, &key)
            .and_then(|j| j.partner(&key))
            .and_then(|k| self.monitors().iter().find(|o| &o.key == k))
            .map(|o| (o.key.id(), o.gdi_name.clone()))
        else {
            return;
        };
        let (pid, pgdi) = partner;
        let from = self.show.screen(&key.id());
        let before = self.show.live(&pid);
        self.show.update(&pid, |p| p.take_sections(&from));
        self.refresh_output(ctx, &pgdi);
        let after = self.show.live(&pid);
        self.bars_changed(&pgdi, &before, &after);
        self.restack_if_changed(ctx, &before, &pid);
    }

    /// No picture is chosen any more (settings reset): open patterns stop showing the
    /// old one.
    pub(super) fn forget_picture(&mut self, ctx: &Context) {
        self.screen_media.clear();
        self.media_of = None;
        self.on_air_media.clear();
        self.pattern_image = None;
        self.pattern_image_tried = false;
        self.pattern_video = None;
        self.video_paused = false;
        self.video_fail_told = false;
        self.reopen_patterns(ctx);
    }

    /// Open output windows pick up a new picture or fit.
    pub(super) fn reopen_patterns(&mut self, ctx: &Context) {
        let open: Vec<String> = self.outputs.keys().cloned().collect();
        for g in open {
            self.refresh_output(ctx, &g);
        }
    }

    /// Takes the output windows' news: ← → changed the pattern; Esc (or Alt+F4) closed
    /// the window, which clears what it showed (pattern, media, clock, message).
    pub(super) fn pattern_events(&mut self, ctx: &Context) {
        // Said once, however many screens couldn't play it.
        let mut video_failed = false;
        for e in self.pattern_rx.try_iter().collect::<Vec<_>>() {
            match e {
                seraphim_win::pattern::PatternEvent::Changed(g, p) => {
                    if let Some(id) = self.screen_id(&g) {
                        self.show.update(&id, |s| s.set_shown_pattern(p));
                        self.mirror_to_partner(ctx, &g);
                        self.sync_screens(ctx, &g);
                    }
                }
                seraphim_win::pattern::PatternEvent::VideoPaused(g, paused) => {
                    // Space on a screen pauses or plays its media (every screen's, with
                    // Sync Settings on).
                    self.pause_on(ctx, &g, paused);
                }
                seraphim_win::pattern::PatternEvent::Restack => self.restack(ctx),
                seraphim_win::pattern::PatternEvent::SyncOffset(ms) => {
                    self.settings.test_pattern.sync_offset_ms = ms;
                }
                seraphim_win::pattern::PatternEvent::VideoEnded(g) => {
                    // Shown as paused, so Play starts it over; screens still playing it
                    // carry on (Play leaves them playing).
                    self.note_paused(&g, true);
                }
                seraphim_win::pattern::PatternEvent::VideoSeek(g, delta) => {
                    self.seek_together(&g, delta, true);
                }
                seraphim_win::pattern::PatternEvent::VideoFailed(g, why) => {
                    tracing::warn!(screen = g, error = %why, "video not played");
                    video_failed = true;
                }
                seraphim_win::pattern::PatternEvent::TimerKey(g, k) => {
                    self.timer_key(ctx, g, k);
                }
                seraphim_win::pattern::PatternEvent::Closed(g) => {
                    self.outputs.remove(&g);
                    if let Some(id) = self.screen_id(&g) {
                        self.show
                            .update(&id, seraphim_core::show::Screen::window_closed);
                        self.mirror_to_partner(ctx, &g);
                        self.sync_screens(ctx, &g);
                    }
                }
            }
        }
        if video_failed && !self.video_fail_told {
            self.video_fail_told = true;
            seraphim_win::shell::tell(
                self.i18n.t("video-failed"),
                self.i18n.t("video-failed-detail"),
            );
        }
    }

    /// After a display change: each screen's output window and mask bars over its area now;
    /// those of screens that left go.
    pub(super) fn relayer_screens(&mut self, ctx: &Context) {
        // Staged steps start over after a display change (`Staging::reconcile`).
        self.undo_into_history = 0;
        let here: Vec<String> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.gdi_name.clone())
            .collect();
        // A screen that's back has its own media again.
        self.load_others_media(ctx);
        self.masks.retain(|g, _| here.contains(g));
        self.outputs.retain(|g, _| here.contains(g));
        for g in here {
            // A screen that's back, black when it left or set to be while away.
            if !self.blackouts.contains_key(&g)
                && self
                    .screen_id(&g)
                    .is_some_and(|id| self.show.screen(&id).blackout)
            {
                self.toggle_blackout(ctx, g.clone());
            }
            // One whose display changed was closed as the change came, and is opened again
            // here. The others stay, or their videos would start over; Windows may have
            // moved them meanwhile.
            if let Some(o) = self.outputs.get(&g)
                && let Some(m) = self.monitors().iter().find(|m| m.gdi_name == g)
            {
                o.win.put_back(m.rect);
            }
            self.refresh_output(ctx, &g);
            self.refresh_masks(&g, false);
        }
        self.refresh_seams();
        // The captures start over: a display change can end them even where nothing moved.
        self.overlapped.clear();
        self.refresh_overlapped();
        self.refresh_maximize_across();
        self.restack(ctx);
    }
}

/// How often the UI wakes while a clock shows: four times a second, so the second's
/// change is never more than a quarter of a second late on the tiles.
pub(super) const CLOCK_TICK: std::time::Duration = std::time::Duration::from_millis(250);

/// A screen's output window and what it draws from.
pub(super) struct Output {
    pub(super) win: seraphim_win::pattern::PatternWindow,
    shared: std::sync::Arc<std::sync::Mutex<OutputState>>,
    /// The video last given to it.
    video: Option<std::path::PathBuf>,
}

/// What an output window draws: the screen's layers and the picture for its media.
#[derive(Clone)]
pub(super) struct OutputState {
    screen: seraphim_core::show::Screen,
    image: Option<(std::sync::Arc<Vec<u8>>, u32, u32)>,
    /// The picture's frames when it moves, and when it started.
    animation: Option<(
        std::sync::Arc<seraphim_core::animation::Animation>,
        std::time::Instant,
    )>,
    fit: seraphim_core::settings::ImageFit,
    /// The picture's scale, 1.0 as fitted.
    scale: f64,
    /// The picture moved from the centre, screen pixels.
    offset: (i32, i32),
    /// For a joined screen: the pair's picture and the part this screen shows.
    span: Option<SpanCut>,
    /// The ChArUco markers this screen's board uses: its own among the extended desktop's.
    markers: seraphim_core::charuco::Block,
    /// The patterns drawn from files (`patterns\` beside the app).
    svgs: crate::folders::Svgs,
    /// The countdown's cues, marked above its digits.
    cues: Cues,
    /// PAUSED, shown under a paused countdown.
    paused_label: String,
}

/// A joined screen's share of the pair's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SpanCut {
    /// The pair's picture, pixels.
    width: u32,
    height: u32,
    /// This screen's part of it.
    slice: IRect,
    /// The overlap both screens show (projector edge blending), in the pair's picture,
    /// and whether the pair is side by side (else stacked).
    overlap: Option<(IRect, bool)>,
}

/// Whether two output states show the same picture (the same decoded pixels).
pub(super) fn same_picture(a: &OutputState, b: &OutputState) -> bool {
    match (&a.image, &b.image) {
        (Some((x, ..)), Some((y, ..))) => {
            std::sync::Arc::ptr_eq(x, y) && a.fit == b.fit && a.offset == b.offset
        }
        (None, None) => true,
        _ => false,
    }
}

/// An output window's picture at `w`×`h`: for a joined screen, its part of the pair's
/// picture ([`render_whole`] at the pair's size, cut to this screen's slice, the overlap
/// shown on both); otherwise [`render_whole`] itself.
pub(super) fn render_screen(
    st: &OutputState,
    p: Option<seraphim_core::patterns::Pattern>,
    w: u32,
    h: u32,
) -> seraphim_win::pattern::Frame {
    let Some(cut) = st.span else {
        return render_whole(st, p, w, h);
    };
    let mut whole = render_whole(st, p, cut.width, cut.height);
    if p == Some(seraphim_core::patterns::Pattern::Charuco)
        && let Some((band, across)) = cut.overlap
    {
        seraphim_core::patterns::blend_ramp(&mut whole.pixels, cut.width, band, across);
    }
    let (dx, dy) = (cut.slice.x, cut.slice.y);
    let shift = |r: IRect| IRect::new(r.x - dx, r.y - dy, r.w, r.h);
    seraphim_win::pattern::Frame {
        pixels: seraphim_core::join::crop(&whole.pixels, cut.width, cut.height, cut.slice),
        text: whole.text.map(|t| seraphim_win::pattern::Text {
            rect: shift(t.rect),
            ..t
        }),
        clock: whole
            .clock
            .into_iter()
            .map(|f| seraphim_core::show::Fill {
                rect: shift(f.rect),
                ..f
            })
            .collect(),
        next_in: whole.next_in,
    }
}

/// Noise's frames drawn so far, on every screen: each draw takes the next.
static NOISE_FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A screen's whole picture at `w`×`h`: the pattern `p` the window shows (it can change
/// it with ← →), else the media, clock and mask, with the clock's message.
pub(super) fn render_whole(
    st: &OutputState,
    p: Option<seraphim_core::patterns::Pattern>,
    w: u32,
    h: u32,
) -> seraphim_win::pattern::Frame {
    use seraphim_core::patterns::{Pattern, compose_image_placed};
    // Noise moves: a new frame each time, drawn again after NOISE_FRAME.
    if p == Some(Pattern::Noise) {
        let (w, h) = (w.max(1), h.max(1));
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let n = NOISE_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        seraphim_core::patterns::noise(&mut pixels, seraphim_core::patterns::noise_seed(n));
        return seraphim_win::pattern::Frame {
            pixels,
            text: None,
            clock: Vec::new(),
            next_in: Some(seraphim_core::patterns::NOISE_FRAME),
        };
    }
    // ChArUco with this screen's own markers (a joined pair's board is the pair's).
    if p == Some(Pattern::Charuco) {
        let rgb = seraphim_core::charuco::render(w, h, st.markers);
        return seraphim_win::pattern::Frame {
            pixels: rgb.iter().flat_map(|&[r, g, b]| [b, g, r, 255]).collect(),
            text: None,
            clock: Vec::new(),
            next_in: None,
        };
    }
    let mut screen = st.screen.clone();
    screen.pattern = p;
    screen.blackout = false;
    // A moving picture: the frame for now, and when the next one is due.
    let (frame, next_in) = match &st.animation {
        Some((a, start)) => {
            let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            let (i, next) = seraphim_core::animation::frame_at(&a.delays_ms, ms);
            (
                a.frames.get(i).map(|f| (f.as_slice(), a.width, a.height)),
                Some(std::time::Duration::from_millis(u64::from(next))),
            )
        }
        None => (None, None),
    };
    let picture = frame.or_else(|| {
        st.image
            .as_ref()
            .map(|(rgba, iw, ih)| (rgba.as_slice(), *iw, *ih))
    });
    // A pattern from its file covers everything else, as a built-in one does; one kept
    // as a file with no file (or one that can't be drawn) is black.
    if let Some(pixels) = p
        .filter(|p| seraphim_core::pattern_files::is_file_pattern(*p))
        .map(|p| {
            st.svgs
                .get(&p)
                .and_then(|svg| crate::folders::render_svg(svg, w, h))
                .map(|mut px| {
                    // The Grid: a thin white line round the screen's edge, behind it.
                    if p == Pattern::Grid {
                        seraphim_core::patterns::edge_behind(
                            &mut px,
                            w,
                            h,
                            seraphim_core::patterns::GRID_EDGE,
                        );
                    }
                    px
                })
                .unwrap_or_else(|| seraphim_core::patterns::render(Pattern::Black, w, h))
        })
    {
        return seraphim_win::pattern::Frame {
            pixels,
            text: None,
            clock: Vec::new(),
            next_in: None,
        };
    }
    let shows_media = screen.media.is_some() && picture.is_some();
    let media = screen.media.as_ref().and(picture).map(|(rgba, iw, ih)| {
        compose_image_placed(
            rgba,
            iw,
            ih,
            w,
            h,
            st.fit,
            st.scale,
            st.offset,
            screen.background_rgb(),
        )
    });
    let now = seraphim_win::os::now();
    let mut pixels = seraphim_core::show::compose(&screen, w, h, media, now)
        .unwrap_or_else(|| seraphim_core::patterns::render(Pattern::Black, w, h));
    let (text, clock) = match (&screen.clock, p) {
        (None, None) if !screen.message.is_empty() => {
            let area = screen
                .mask
                .map_or(IRect::new(0, 0, w as i32, h as i32), |m| m.visible(w, h));
            let text = seraphim_win::pattern::Text {
                text: screen.message.clone(),
                rect: seraphim_core::show::message_alone(area),
                rgb: screen.ink(seraphim_core::show::MESSAGE_RGB),
            };
            (Some(text), Vec::new())
        }
        (Some(c), None) => {
            let area = screen
                .mask
                .map_or(IRect::new(0, 0, w as i32, h as i32), |m| m.visible(w, h));
            let face = c.face(now);
            let art = seraphim_core::show::clock_art(&face, area).inked(|rgb| screen.ink(rgb));
            let rect = art.message;
            // Paused: PAUSED in yellow where the message goes; else the message.
            let text = if face.paused {
                Some(seraphim_win::pattern::Text {
                    text: st.paused_label.clone(),
                    rect,
                    rgb: seraphim_core::show::YELLOW,
                })
            } else {
                (!screen.message.is_empty()).then(|| seraphim_win::pattern::Text {
                    text: screen.message.clone(),
                    rect,
                    rgb: screen.ink(face.band.rgb()),
                })
            };
            let countdown = c.mode.counts_down();
            let marks = cue_icons(&face, countdown, st.cues);
            let at = seraphim_core::show::cue_marks(art.digits, area, marks.len());
            for (i, ((icon, rgb), r)) in marks.into_iter().zip(at).enumerate() {
                // A mark over the one before hides it there: its silhouette in the ground's
                // color
                // first, a little larger, then the mark.
                if i > 0 {
                    let grow = mark_grow(r.w);
                    let side = r.w.min(r.h).max(1) as u32;
                    if let Some(sil) = mark_silhouette(icon, side, grow) {
                        let g = grow as i32;
                        let ground = screen.background_rgb();
                        paint_alpha(&mut pixels, w, h, &sil, r.x - g, r.y - g, ground);
                    }
                }
                paint_icon(&mut pixels, w, h, icon, r, screen.ink(rgb));
            }
            (text, art.fills())
        }
        _ => (None, Vec::new()),
    };
    // A clock draws its next second itself, on the window's own thread: it keeps
    // counting while the UI thread waits (a file dialog, a window being dragged).
    let subsec_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_millis());
    seraphim_win::pattern::Frame {
        pixels,
        text,
        clock,
        next_in: seraphim_core::show::next_frame_in(
            next_in.filter(|_| shows_media),
            screen.clock.is_some(),
            p.is_some(),
            seraphim_core::show::to_next_second(subsec_ms),
        ),
    }
}
