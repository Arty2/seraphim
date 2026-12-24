//! Masks, blackouts and the panic button: the strips and black covers over screens.

use egui::Context;
use seraphim_core::model::{IRect, Monitor};

use super::SeraphimApp;
use super::restack::Overlay;

impl SeraphimApp {
    /// Puts a screen's mask bars up, moves them, or takes them down; with `fade`, the old
    /// bars fade out as the new ones fade in.
    pub(super) fn refresh_masks(&mut self, gdi_name: &str, fade: bool) {
        let ms = if fade && !self.is_demo() {
            self.settings.test_pattern.fade_ms
        } else {
            0
        };
        let old = self.masks.remove(gdi_name).unwrap_or_default();
        if ms > 0 {
            let till = std::time::Instant::now() + std::time::Duration::from_millis(u64::from(ms));
            for b in old {
                b.fade(0, ms);
                self.fading_out
                    .push((till, gdi_name.to_owned(), b, Overlay::Mask));
            }
        }
        let Some(m) = self
            .monitors()
            .iter()
            .find(|m| m.gdi_name == gdi_name)
            .cloned()
        else {
            return;
        };
        let live = self.show.live(&m.key.id());
        let Some(mask) = live.mask else {
            return;
        };
        if self.is_demo() {
            return;
        }
        // Bars for the screen's picture: a joined pair's, cut to this screen's slice.
        let (size, slice) = match self.span_of(&m.key) {
            Some(span) => (
                (span.width, span.height),
                span.slice(&m.key)
                    .unwrap_or(IRect::new(0, 0, m.rect.w, m.rect.h)),
            ),
            None => (
                (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32),
                IRect::new(0, 0, m.rect.w, m.rect.h),
            ),
        };
        let bars: Vec<seraphim_win::overlay::Blackout> = mask
            .bars(size.0, size.1)
            .into_iter()
            .filter_map(|b| b.intersect(&slice))
            .filter_map(|b| {
                let r = IRect::new(m.rect.x + b.x - slice.x, m.rect.y + b.y - slice.y, b.w, b.h);
                let opacity = if ms > 0 { 0 } else { 255 };
                seraphim_win::overlay::Blackout::open_colored(r, opacity, live.mask_white)
                    .inspect(|b| {
                        if ms > 0 {
                            b.fade(255, ms);
                        }
                    })
                    .inspect_err(
                        |e| tracing::error!(error = %e, screen = gdi_name, "mask bars not opened"),
                    )
                    .ok()
            })
            .collect();
        self.masks.insert(gdi_name.to_owned(), bars);
    }

    /// Bars changed color only: each bar repainted where it is. A new window would open
    /// on top of everything until the next restack, and flash there.
    pub(super) fn bars_changed(
        &mut self,
        gdi_name: &str,
        before: &seraphim_core::show::Screen,
        after: &seraphim_core::show::Screen,
    ) {
        if after.mask != before.mask {
            self.refresh_masks(gdi_name, true);
        } else if after.mask_white != before.mask_white
            && let Some(bars) = self.masks.get(gdi_name)
        {
            for b in bars {
                b.set_white(after.mask_white);
            }
        }
    }

    /// Blackout on or off for one monitor (mirrors share their source's screen).
    pub(super) fn toggle_blackout(&mut self, ctx: &Context, gdi: String) {
        if self.flip_disconnected_blackout(&gdi) {
            return;
        }
        // At once: no fade for FTB to show.
        self.black_fades.remove(&gdi);
        if self.blackouts.remove(&gdi).is_some() {
            self.black_lifted(&gdi);
            tracing::info!("blackout off: {gdi}");
        } else if self.task_manager {
            tracing::info!("blackout refused while Task Manager is open");
            return;
        } else {
            let Some(rect) = self
                .monitors()
                .iter()
                .find(|m| m.gdi_name == gdi)
                .map(|m| m.rect)
            else {
                return;
            };
            if self.is_demo() {
                tracing::info!(screen = %gdi, demo = true, "blackout on");
                self.blackouts.insert(gdi.clone(), None);
            } else {
                match seraphim_win::overlay::Blackout::open(rect) {
                    Ok(b) => {
                        tracing::info!("blackout on: {gdi}");
                        self.blackouts.insert(gdi.clone(), Some(b));
                    }
                    Err(e) => {
                        tracing::error!("blackout on {gdi}: {e}");
                        return;
                    }
                }
            }
        }
        if let Some(id) = self.screen_id(&gdi) {
            let on = self.blackouts.contains_key(&gdi);
            self.show.update(&id, |s| s.blackout = on);
        }
        self.restack(ctx);
    }

    /// Fades a monitor to black, or back (a long press on its eye).
    pub(super) fn fade_blackout(&mut self, ctx: &Context, gdi: String) {
        if self.flip_disconnected_blackout(&gdi) {
            return;
        }
        let ms = self.settings.test_pattern.fade_ms;
        let till = std::time::Instant::now() + std::time::Duration::from_millis(u64::from(ms));
        if let Some(b) = self.blackouts.remove(&gdi) {
            self.black_lifted(&gdi);
            if let Some(b) = b {
                b.fade(0, ms);
                self.fading_out
                    .push((till, gdi.clone(), b, Overlay::Blackout));
            }
            tracing::info!(screen = %gdi, "blackout fading off");
        } else {
            if self.task_manager {
                return;
            }
            let Some(rect) = self
                .monitors()
                .iter()
                .find(|m| m.gdi_name == gdi)
                .map(|m| m.rect)
            else {
                return;
            };
            if self.is_demo() {
                self.blackouts.insert(gdi.clone(), None);
            } else {
                match seraphim_win::overlay::Blackout::open_at(rect, 0) {
                    Ok(b) => {
                        b.fade(255, ms);
                        tracing::info!(screen = %gdi, "blackout fading on");
                        self.blackouts.insert(gdi.clone(), Some(b));
                    }
                    Err(e) => {
                        tracing::error!(screen = %gdi, error = %e, "blackout not opened");
                        return;
                    }
                }
            }
        }
        let on = self.blackouts.contains_key(&gdi);
        self.black_fades
            .insert(gdi.clone(), (std::time::Instant::now(), ms, on));
        if let Some(id) = self.screen_id(&gdi) {
            self.show.update(&id, |s| s.blackout = on);
        }
        self.restack(ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(ms) + 50));
    }

    /// How black the screen is, 0 to 1: part way while a fade runs, else 0 or 1. A switch
    /// at once (a double-click) since the fade started ends it.
    pub fn blackout_level(&self, gdi: &str) -> f32 {
        let on = self.is_blacked_out(gdi);
        let to = |on: bool| if on { 1.0 } else { 0.0 };
        match self.black_fades.get(gdi) {
            Some(&(start, ms, to_black)) if to_black == on && ms > 0 => {
                let t = (start.elapsed().as_secs_f32() * 1000.0 / ms as f32).min(1.0);
                if on { t } else { 1.0 - t }
            }
            _ => to(on),
        }
    }

    /// Blacks out the audience screens, or every screen when none is marked, and mutes the
    /// sound (Windows' mute, as the audio row's button); the screens all back if they're
    /// all out already, and the sound too if this muted it (the panic button, top left of
    /// the canvas). `fade`: screens and sound fade out or in instead of at once.
    pub(super) fn panic(&mut self, ctx: &Context, fade: bool) {
        self.panic_screens(ctx, fade, true);
    }

    /// As [`Self::panic`]; the sound muted with the screens (and back with them) only
    /// when `sound`.
    pub(super) fn panic_screens(&mut self, ctx: &Context, fade: bool, sound: bool) {
        let targets = self.panic_targets();
        let all_out = targets.iter().all(|g| self.is_blacked_out(g));
        let muted = self.audio_state.as_ref().is_some_and(|s| s.muted);
        let mute = if !sound {
            None
        } else if all_out {
            // Back: unmuted only if the panic muted it.
            std::mem::take(&mut self.panic_muted).then_some(false)
        } else {
            // Still set when the screens came back some other way, the sound still muted
            // by the last panic: this one brings it back too.
            self.panic_muted = self.panic_muted || !muted;
            (!muted).then_some(true)
        };
        if let Some(m) = mute {
            self.dispatch(
                ctx,
                if fade {
                    super::Command::FadeMute(m)
                } else {
                    super::Command::SetMute(m)
                },
            );
        }
        for g in targets {
            if all_out == self.is_blacked_out(&g) {
                if fade {
                    self.fade_blackout(ctx, g);
                } else {
                    self.toggle_blackout(ctx, g);
                }
            }
        }
    }

    /// The panic button's screens, by display name: the audience's, or every display when
    /// none is marked, and the virtual screens the audience sees (a speaker's timer stays).
    fn panic_targets(&self) -> Vec<String> {
        let screens: Vec<&Monitor> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .collect();
        let seen = |m: &&Monitor| self.show.is_audience(&m.key.id());
        let any = screens.iter().any(seen);
        screens
            .iter()
            .filter(|m| !any || seen(m))
            .map(|m| m.gdi_name.clone())
            .chain(
                self.own_virtuals()
                    .filter(|(_, id)| self.show.is_audience(id))
                    .map(|(gdi, _)| gdi),
            )
            .collect()
    }

    /// Whether the panic button's screens (the audience's, or all) are all blacked out.
    pub fn panic_on(&self) -> bool {
        let targets = self.panic_targets();
        !targets.is_empty() && targets.iter().all(|g| self.is_blacked_out(g))
    }

    /// A screen that isn't connected (a stand-in's display name) or a virtual one: its
    /// blackout is only kept, for when it's back or for the devices that show it. Returns whether `gdi` was one.
    fn flip_disconnected_blackout(&mut self, gdi: &str) -> bool {
        let Some(id) = seraphim_core::profiles::stand_in_id(gdi) else {
            return false;
        };
        self.show.update(id, |s| s.blackout = !s.blackout);
        if !self.show.screen(id).blackout {
            self.black_lifted(gdi);
        }
        true
    }

    /// Screen `gdi`'s black is gone, whatever lifted it: one of your own put up later
    /// isn't Stop's, for Play to lift.
    fn black_lifted(&mut self, gdi: &str) {
        self.stop_blackouts.retain(|g| g != gdi);
    }

    pub fn is_blacked_out(&self, gdi: &str) -> bool {
        // A screen that isn't connected: black when it comes back.
        if let Some(id) = seraphim_core::profiles::stand_in_id(gdi) {
            return self.show.screen(id).blackout;
        }
        self.blackouts.contains_key(gdi)
    }
}
