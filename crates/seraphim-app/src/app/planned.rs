//! Anticipated monitors (docs/proposals/anticipated-monitors.md): placed in the current
//! setup from the canvas ruler before they're connected, and taken over by a new monitor
//! that fits, silently when only one does, asked when more than one does.

use seraphim_core::model::{IRect, MonitorKey};
use seraphim_core::profiles::{self, ProfileDisplay};

use super::SeraphimApp;

/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

impl SeraphimApp {
    /// Queues an anticipated monitor at `rect` of the staged desktop, `size_mm` big if
    /// known: where nothing else is (touching the nearest monitor, as a drop), named by
    /// its diagonal.
    pub(super) fn plan_monitor(&mut self, rect: IRect, size_mm: Option<(f64, f64)>) {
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
        let staged_keys: Vec<MonitorKey> = self
            .staging
            .planned()
            .iter()
            .map(|d| d.key.clone())
            .collect();
        let key = profiles::planned_key(p.next_planned(&staged_keys));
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
        self.selected = Some(key);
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
            let (from, to) = (placeholder.id(), real.id());
            self.show.hand_over(&from, &to);
            if let Some(prefs) = self.settings.monitors.remove(&from) {
                self.settings.monitors.entry(to).or_insert(prefs);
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
}
