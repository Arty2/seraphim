//! Anticipated monitors (docs/proposals/anticipated-monitors.md): placed in the current
//! setup from the canvas ruler before they're connected, and taken over by a new monitor
//! that fits, silently when only one does, asked when more than one does.

use std::collections::btree_map::Entry;

use seraphim_core::model::{IRect, MonitorKey};
use seraphim_core::profiles::{self, ProfileDisplay};

use super::SeraphimApp;

/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

impl SeraphimApp {
    /// Queues an anticipated monitor at `rect` of the staged desktop, `size_mm` big if
    /// known: where nothing else is (touching the nearest monitor, as a drop), named by
    /// its diagonal. With no setup current, today's displays are saved as one first, to
    /// hold it; the canvas's Inspector opens, as it's where the new display is set up (and
    /// closed, the canvas is read-only). The table's stays as it is: its row is there.
    pub(super) fn plan_monitor(&mut self, rect: IRect, size_mm: Option<(f64, f64)>) {
        if self.settings.ui.view == seraphim_core::settings::View::Graphical {
            self.settings.ui.inspector = true;
        }
        let size_mm = size_mm.map(seraphim_core::settings::fit_size_mm);
        self.save_setup_if_none();
        let Some(p) = self.active_profile() else {
            return;
        };
        let monitors = self.monitors();
        let by = self.settings.profiles.match_by;
        let shift = self.staging.shift(monitors);
        let staged = self.staging.overlay(monitors);
        let others: Vec<IRect> = staged
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.rect)
            .chain(
                crate::views::canvas::disconnected(self, shift)
                    .into_iter()
                    .map(|(_, r)| r),
            )
            .collect();
        let (at, _) = seraphim_core::layout::snap_drop(&others, rect, 0);
        // From the staged desktop to where the profile keeps its monitors.
        let (ox, oy) = p.offset(monitors, by);
        let in_profile = IRect::new(at.x - shift.0 - ox, at.y - shift.1 - oy, at.w, at.h);
        let key = profiles::planned_key(p.next_planned(&self.planned_keys()));
        let name = match size_mm {
            Some((w, h)) => {
                let inches = w.hypot(h) / MM_PER_INCH;
                self.i18n
                    .t_args("planned-name", &[("n", format!("{inches:.0}").into())])
            }
            None => self.i18n.t("planned-name-plain"),
        };
        tracing::info!(w = at.w, h = at.h, "anticipated monitor queued");
        let d = ProfileDisplay::planned(key.clone(), &name, in_profile, size_mm);
        self.staging.edit(|s| s.plan(d));
        self.planned_now.push(key.clone());
        self.selected = Some(key);
    }

    /// Queues a planned display (24″ Full HD) at the right of the others, selects it and
    /// brings its row into view (the Table view's last row).
    pub(super) fn add_planned(&mut self, ctx: &egui::Context) {
        let (w, h) = profiles::PLANNED_PHYSICAL_MODE;
        let size = profiles::size_from_diagonal(
            profiles::PLANNED_DIAGONAL_IN,
            f64::from(w) / f64::from(h),
        );
        let others: Vec<IRect> = self.staged_rects().into_iter().map(|(_, r, _)| r).collect();
        let before = self.staging.planned().len();
        self.plan_monitor(profiles::planned_beside(&others), Some(size));
        if self.staging.planned().len() > before
            && let Some(k) = &self.selected
        {
            crate::views::table::reveal(ctx, k);
        }
    }

    /// Every display with a place of its own on the staged desktop, where it is there, and
    /// whether it's connected: the connected ones (duplicates have no place), then the
    /// current setup's others, planned ones too.
    pub fn staged_rects(&self) -> Vec<(MonitorKey, IRect, bool)> {
        let monitors = self.monitors();
        self.staging
            .overlay(monitors)
            .into_iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| (m.key, m.rect, true))
            .chain(
                crate::views::canvas::disconnected(self, self.staging.shift(monitors))
                    .into_iter()
                    .filter(|(d, _)| d.mirror_of.is_none())
                    .map(|(d, r)| (d.key.clone(), r, false)),
            )
            .collect()
    }

    /// Saves today's displays as a setup when none is current.
    pub(super) fn save_setup_if_none(&mut self) {
        if self.active_profile().is_none() {
            let existing: Vec<&str> = self.profiles.iter().map(|p| p.name.as_str()).collect();
            let name = profiles::unique_name(&self.i18n.t("profile-placeholder"), &existing);
            self.save_profile(&name);
        }
    }

    /// After a planned display was taken out of a setup: what was set for it goes, its
    /// projector's password included, unless another setup has it too (copied from the
    /// first).
    pub(super) fn drop_planned(&mut self, key: &MonitorKey) {
        let mut kept =
            (self.profiles.iter().flat_map(|p| &p.displays)).chain(self.staging.planned());
        if profiles::planned_number(key).is_none() || kept.any(|d| &d.key == key) {
            return;
        }
        self.forget_projector(key);
        self.settings.monitors.remove(&key.id());
    }

    /// On exit: the displays planned in this run that no setup got, taken back or never
    /// applied, go with what was set for them, a projector's password too. Until then Undo
    /// may bring them back.
    pub(super) fn drop_unsaved_planned(&mut self) {
        for key in std::mem::take(&mut self.planned_now) {
            let kept = (self.profiles.iter())
                .flat_map(|p| &p.displays)
                .any(|d| d.key == key);
            if !kept && self.settings.monitors.contains_key(&key.id()) {
                self.forget_projector(&key);
                self.settings.monitors.remove(&key.id());
            }
        }
    }

    /// Every planned display's key, in any setup, staged, or only remembered: what's set
    /// for one (a nickname, a projector) is kept by its key, so a new one takes none of
    /// these.
    pub(super) fn planned_keys(&self) -> Vec<MonitorKey> {
        // A key's id ends in its number.
        let any = profiles::planned_key(0).id();
        let stem = any.trim_end_matches('0');
        let remembered = (self.settings.monitors.keys())
            .filter_map(|id| id.strip_prefix(stem)?.parse().ok())
            .map(profiles::planned_key);
        self.profiles
            .iter()
            .flat_map(|p| &p.displays)
            .chain(self.staging.planned())
            .filter(|d| d.planned)
            .map(|d| d.key.clone())
            .chain(remembered)
            .collect()
    }

    /// Queues `real` taking over the anticipated `placeholder`, and moving where it is.
    pub(super) fn match_planned(&mut self, placeholder: &MonitorKey, real: &MonitorKey) {
        let shift = self.staging.shift(self.monitors());
        let at = crate::views::canvas::disconnected(self, shift)
            .into_iter()
            .find(|(d, _)| &d.key == placeholder)
            .map(|(_, r)| (r.x, r.y));
        tracing::info!("a new monitor takes over an anticipated one");
        self.staging.edit(|s| {
            s.stage_match(placeholder, real);
            if let Some((x, y)) = at {
                s.set_position(real, x, y);
            }
        });
    }

    /// Tries each newly connected monitor that the current setup doesn't know
    /// against its anticipated monitors, once while it's connected: one that fits is
    /// matched silently; more than one, and the person is asked.
    pub(super) fn check_planned(&mut self) {
        let monitors = self.monitors().to_vec();
        // Gone again: tried afresh when it's back.
        self.planned_seen
            .retain(|k| monitors.iter().any(|m| &m.key == k));
        if self.planned_choice.is_some() || self.read_only() {
            return;
        }
        let Some(p) = self.active_profile() else {
            return;
        };
        let by = self.settings.profiles.match_by;
        let candidates: Vec<&ProfileDisplay> = p
            .displays
            .iter()
            .chain(self.staging.planned())
            .filter(|d| d.planned && !self.staging.is_matched(&d.key))
            .collect();
        if candidates.is_empty() {
            return;
        }
        let m = profiles::match_monitors(p, &monitors, by);
        let new: Vec<usize> = m
            .extra
            .into_iter()
            .filter(|&i| {
                let k = &monitors[i].key;
                monitors[i].mirror_of.is_none()
                    && !self.planned_seen.contains(k)
                    && self.staging.matched_from(k).is_none()
            })
            .collect();
        let Some(&i) = new.first() else {
            return;
        };
        let real = monitors[i].key.clone();
        // Its nickname is a cue too: a brand or model known before the details.
        let cued: Vec<(&ProfileDisplay, Option<&str>)> = candidates
            .iter()
            .map(|d| {
                let nick = self.settings.monitors.get(&d.key.id());
                (*d, nick.and_then(|p| p.nickname.as_deref()))
            })
            .collect();
        let fits = profiles::planned_for(&monitors[i], &cued);
        self.planned_seen.push(real.clone());
        match fits.as_slice() {
            [] => {}
            [one] => {
                let one = one.clone();
                self.match_planned(&one, &real);
            }
            _ => self.planned_choice = Some((real, fits)),
        }
    }

    /// Once matches are saved in the profile: each connected monitor gets what was set up
    /// for the anticipated one it took over (its Show layers, audience mark, nickname).
    pub(super) fn hand_over_matched(&mut self, matched: &[(MonitorKey, MonitorKey)]) {
        if matched.is_empty() {
            return;
        }
        for (placeholder, real) in matched {
            self.rekey_connecting(placeholder, real);
            let (from, to) = (placeholder.id(), real.id());
            // With Sync Settings on, what was set up for the anticipated one gives way to
            // what the others have, but for its blackout.
            let other = self
                .monitors()
                .iter()
                .find(|m| m.mirror_of.is_none() && !matched.iter().any(|(_, r)| r == &m.key))
                .map(|m| m.key.id())
                .filter(|_| self.settings.ui.sync_screens);
            if let Some(other) = other {
                let synced = self.show.screen(&other);
                self.show.update(&from, |s| s.take_sections(&synced));
            }
            // As the sections: `to` keeps its own when it has any.
            if !self.show.screens.contains_key(&to) {
                self.hand_over_media(&from, &to);
            }
            // With Sync Settings on, `to` may have layers only because it matched the others:
            // the blackout set for the anticipated one is still its own to have.
            let black = self.settings.ui.sync_screens && self.show.screen(&from).blackout;
            self.show.hand_over(&from, &to);
            if black {
                self.show.update(&to, |s| s.blackout = true);
            }
            if let Some(prefs) = self.settings.monitors.remove(&from) {
                match self.settings.monitors.entry(to) {
                    Entry::Vacant(e) => {
                        e.insert(prefs);
                    }
                    Entry::Occupied(mut e) => {
                        if let Some(unused) = e.get_mut().take_projector(prefs) {
                            self.let_go(&unused);
                        }
                    }
                }
            }
        }
        self.save_show(None);
    }

    /// The anticipated monitor `real` is staged to take over, by its name.
    pub fn matched_name(&self, real: &MonitorKey) -> Option<String> {
        let placeholder = self.staging.matched_from(real)?.clone();
        self.disconnected_title(&placeholder)
    }

    /// A monitor of the current setup that isn't connected (an anticipated one too), as
    /// its tile titles it: its nickname, else the name the setup keeps for it.
    pub fn disconnected_title(&self, key: &MonitorKey) -> Option<String> {
        if let Some(nick) = self
            .settings
            .monitors
            .get(&key.id())
            .and_then(|p| p.nickname.clone())
        {
            return Some(nick);
        }
        self.active_profile()
            .into_iter()
            .flat_map(|p| p.displays.iter())
            .chain(self.staging.planned())
            .find(|d| &d.key == key)
            .map(|d| d.name.clone())
    }

    /// A monitor of the current setup that isn't connected (an anticipated one staged
    /// to be added too): its entry as the setup has it, and as staged now.
    pub fn gone_entry(&self, key: &MonitorKey) -> Option<(ProfileDisplay, ProfileDisplay)> {
        if let Some(d) = self.staging.planned().iter().find(|d| &d.key == key) {
            return Some((d.clone(), d.clone()));
        }
        let d = self
            .active_profile()?
            .displays
            .iter()
            .find(|d| &d.key == key)?
            .clone();
        let now = self
            .staging
            .prepared_for(key)
            .cloned()
            // Changed at once, not staged: the setup's own.
            .map(|now| ProfileDisplay {
                power_on: d.power_on,
                ..now
            })
            .unwrap_or_else(|| d.clone());
        Some((d, now))
    }

    /// Stages `edited` as the settings of a monitor of the current setup that isn't
    /// connected (one Undo step).
    pub(super) fn prepare_display(&mut self, mut edited: ProfileDisplay) {
        if self.read_only() {
            return;
        }
        // A duplicate can't be the main display.
        if edited.mirror_of.is_some() {
            edited.primary = false;
        }
        let Some((original, _)) = self.gone_entry(&edited.key) else {
            return;
        };
        self.staging.edit(|s| s.prepare(&original, edited));
    }

    /// Stages the settings the current setup saved for its monitors while they weren't
    /// connected, once each connects (its resolution the nearest it offers), and the
    /// setup forgets them. Whether to apply them now: only when nothing else waited in
    /// the Queue, so nothing the user staged is applied with them.
    pub(super) fn stage_prepared_on_connect(&mut self) -> bool {
        let monitors = self.monitors().to_vec();
        self.prepared_seen
            .retain(|k| monitors.iter().any(|m| &m.key == k));
        if self.read_only() || self.planned_choice.is_some() {
            return false;
        }
        // An Apply's keep-or-revert countdown runs: after it (an Apply now would be
        // skipped, and a revert would stage what it applied over these).
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            return false;
        }
        let Some(p) = self.active_profile().cloned() else {
            return false;
        };
        let by = self.settings.profiles.match_by;
        let m = profiles::match_monitors(&p, &monitors, by);
        let due: Vec<(usize, usize)> = m
            .pairs
            .iter()
            .copied()
            .filter(|&(pi, mi)| {
                p.displays[pi].apply_on_connect && !self.prepared_seen.contains(&monitors[mi].key)
            })
            .collect();
        if due.is_empty() {
            return false;
        }
        let was_empty = self.staging.changes(&monitors).is_empty();
        // The monitor a setup's entry is, if connected.
        let connected = |k: &MonitorKey| {
            let pi = p.displays.iter().position(|d| &d.key == k)?;
            m.pairs
                .iter()
                .find(|(a, _)| *a == pi)
                .map(|&(_, mi)| monitors[mi].key.clone())
        };
        self.staging.edit(|s| {
            for &(pi, mi) in &due {
                let d = &p.displays[pi];
                let of = d.mirror_of.as_ref().and_then(connected);
                s.stage_prepared(d, &monitors[mi], of);
            }
        });
        let mut done = p.clone();
        for &(pi, mi) in &due {
            // The main display now: the setup's only one.
            if done.displays[pi].primary && done.displays[pi].mirror_of.is_none() {
                for d in &mut done.displays {
                    d.primary = false;
                }
                done.displays[pi].primary = true;
            }
            done.displays[pi].apply_on_connect = false;
            self.prepared_seen.push(monitors[mi].key.clone());
        }
        tracing::info!(
            monitors = due.len(),
            apply = was_empty,
            "settings saved for disconnected monitors staged"
        );
        let _ = self.store_profile(done);
        was_empty
    }
}
