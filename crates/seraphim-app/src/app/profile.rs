//! Profiles: saving, loading, importing and exporting them, and asking before quitting
//! with unsaved changes.

use egui::{Context, ViewportCommand};
use seraphim_core::profiles;
use seraphim_core::profiles::{Profile, ProfileDisplay};

use super::media::Picked;
use super::{Displays, SeraphimApp, apply_prefs};

impl SeraphimApp {
    /// The profile picked in the bottom bar, if it still exists.
    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.name == self.settings.ui.profile)
    }

    /// How the connected setup differs from `p`: its displays and joins.
    /// The one count the bottom bar's status, Manage Profiles' "current" and the exit
    /// prompt all use.
    pub fn profile_differences(&self, p: &Profile) -> usize {
        profiles::differences(
            p,
            self.monitors(),
            &self.joins,
            self.settings.profiles.match_by,
        )
    }

    /// Whether the connected monitors' brightness and contrast are what `p` saved (a
    /// monitor that doesn't answer over DDC/CI counts as matching, nothing to set, unless
    /// a loaded setup's value still waits for it).
    pub fn ddc_matches(&self, p: &Profile) -> bool {
        let by = self.settings.profiles.match_by;
        let now = std::time::Instant::now();
        p.ddc_for(self.monitors(), by)
            .iter()
            .all(|(key, code, pct)| {
                match self.ddc_state.get(&key.id()).and_then(|s| s.range(*code)) {
                    Some(v) => v.percent() == *pct,
                    None => !self.ddc_waiting.holds(key, *code, now),
                }
            })
    }

    /// What differs between the connected setup and `p`, one line each ("2 WIDE 34:
    /// resolution"), for the bottom bar status's tip.
    pub fn profile_difference_lines(&self, p: &Profile) -> Vec<String> {
        use seraphim_core::profiles::Difference as D;
        let screen = |n: u32| {
            self.monitors().iter().find(|m| m.number == n).map_or_else(
                || n.to_string(),
                |m| format!("{n} {}", crate::specs::title(m)),
            )
        };
        let line = |id: &str, n: u32| self.i18n.t_args(id, &[("screen", screen(n).into())]);
        profiles::difference_list(
            p,
            self.monitors(),
            &self.joins,
            self.settings.profiles.match_by,
        )
        .into_iter()
        .map(|d| match d {
            D::Position(n) => line("diff-position", n),
            D::Primary(n) => line("diff-primary", n),
            D::Duplicate(n) => line("diff-duplicate", n),
            D::Mode(n) => line("diff-mode", n),
            D::Orientation(n) => line("diff-orientation", n),
            D::Scale(n) => line("diff-scale", n),
            D::Hdr(n) => line("diff-hdr", n),
            D::NotInProfile(n) => line("diff-not-in-profile", n),
            D::Join(a, b) => self.i18n.t_args(
                "diff-join",
                &[("a", screen(a).into()), ("b", screen(b).into())],
            ),
        })
        .collect()
    }

    /// Saves the current setup as `name` and makes it the active profile.
    /// Returns whether it saved.
    pub(super) fn save_profile(&mut self, name: &str) -> bool {
        let saved = self.try_save_profile(name);
        if let Err(e) = &saved {
            self.profile_error("profile-save-failed", name, e);
        }
        saved.is_ok()
    }

    /// As [`Self::save_profile`], the error left to the caller: `seraphim-cli` is told it,
    /// with no message on the screen for a script to wait on.
    pub(super) fn try_save_profile(&mut self, name: &str) -> std::io::Result<()> {
        let mut p = Profile::from_current(name, self.monitors()).with_joins(&self.joins);
        // Saved over the current setup: its monitors that aren't connected (anticipated
        // ones too) stay, but for those staged to leave it; what's staged for them is
        // saved as Apply would.
        let by = self.settings.profiles.match_by;
        let mut handed = Vec::new();
        // What was taken off the staging, put back if the save fails.
        let mut taken = None;
        let mut carried = None;
        if let Some(prev) = self.active_profile().filter(|a| a.name == name) {
            let mut prev = prev.clone();
            let monitors = self.monitors().to_vec();
            let t = self.take_for_setup();
            prev.displays.extend(t.planned.iter().cloned());
            Self::carry_out(&mut prev, &t, &monitors);
            p = p.keeping_disconnected(&prev, &monitors, by);
            handed.clone_from(&t.matched);
            taken = Some(t);
            carried = Some(prev);
        }
        // Which projectors it switches on is kept too, whichever setup is current.
        // One just taken over from a planned display included.
        let prev = carried
            .as_ref()
            .or_else(|| self.profiles.iter().find(|a| a.name == name));
        if let Some(prev) = prev {
            p = p.keeping_power_on(prev, self.monitors(), by).keeping_ddc(
                prev,
                self.monitors(),
                by,
            );
        }
        // DDC/CI values the monitors answered with.
        for d in &mut p.displays {
            if let Some(s) = self.ddc_state.get(&d.key.id()).filter(|s| s.responds()) {
                let percent = seraphim_core::ddc::Vcp::percent;
                d.brightness = s.brightness.map(percent).or(d.brightness);
                d.contrast = s.contrast.map(percent).or(d.contrast);
                d.input = s.input.or(d.input);
            }
        }
        let saved = self.try_store_profile(p);
        if saved.is_ok() {
            self.settings.ui.profile = name.to_owned();
            self.hand_over_matched(&handed);
            for key in taken.iter().flat_map(|t| &t.forgotten) {
                self.drop_planned(key);
            }
        } else if let Some(t) = taken {
            self.restage(t);
        }
        saved
    }

    /// Takes off the staging what's staged for the current setup's monitors that aren't
    /// connected (Apply or Save writes it in the setup).
    fn take_for_setup(&mut self) -> ForSetup {
        let monitors = self.monitors().to_vec();
        let (planned, matched) = self.staging.take_planned(&monitors);
        ForSetup {
            forgotten: self.staging.take_forgotten(&monitors),
            moves: self.staging.take_relocated(&monitors),
            planned,
            matched,
            prepared: self.staging.take_prepared(),
        }
    }

    /// Stages again what was taken off the staging for a setup that couldn't be saved.
    fn restage(&mut self, t: ForSetup) {
        for k in &t.forgotten {
            self.staging.forget(k);
        }
        for (k, (dx, dy)) in &t.moves {
            self.staging.relocate(k, *dx, *dy);
        }
        for d in t.planned {
            self.staging.plan(d);
        }
        for (placeholder, real) in &t.matched {
            self.staging.stage_match(placeholder, real);
        }
        for d in t.prepared {
            self.staging.requeue_prepared(d);
        }
    }

    /// Quits without asking again.
    pub(super) fn quit_now(&mut self, ctx: &Context) {
        self.quit_confirmed = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// What isn't saved, for the exit prompt: the active profile's name and how many of
    /// its settings differ, or `None` when no profile is saved at all. Only asked when
    /// [`needs_save`](Self::needs_save).
    pub fn unsaved(&self) -> Option<(String, usize)> {
        let p = self.active_profile()?;
        Some((p.name.clone(), self.profile_differences(p)))
    }

    /// Whether quitting should ask to save: nothing is saved yet and something would be
    /// lost (staged changes, joins), or the active profile's monitors are all here and
    /// something differs. Never in demo mode.
    pub(super) fn needs_save(&self) -> bool {
        if self.is_demo() || self.monitors().is_empty() {
            return false;
        }
        // No profile saved yet: only when there's something to lose (changes staged but
        // not applied, or monitors joined), not every time Seraphim closes.
        if self.profiles.is_empty() {
            return !self.staging.changes(self.monitors()).is_empty() || !self.joins.is_empty();
        }
        let by = self.settings.profiles.match_by;
        self.active_profile().is_some_and(|p| {
            seraphim_core::profiles::match_monitors(p, self.monitors(), by)
                .missing
                .is_empty()
                && self.profile_differences(p) > 0
        })
    }

    /// Takes the monitors staged to be forgotten out of the current profile, moves those
    /// staged to move in it, and saves it (Apply). Left staged if it can't be saved.
    pub(super) fn forget_staged(&mut self) {
        let monitors = self.monitors().to_vec();
        let t = self.take_for_setup();
        if t.is_empty() {
            return;
        }
        let Some(mut p) = self.active_profile().cloned() else {
            return;
        };
        p.displays.extend(t.planned.iter().cloned());
        Self::carry_out(&mut p, &t, &monitors);
        tracing::info!(
            forgotten = t.forgotten.len(),
            moved = t.moves.len(),
            planned = t.planned.len(),
            matched = t.matched.len(),
            prepared = t.prepared.len(),
            "disconnected monitors changed in the profile"
        );
        if self.store_profile(p) {
            self.hand_over_matched(&t.matched);
            for key in &t.forgotten {
                self.drop_planned(key);
            }
        } else {
            self.restage(t);
        }
    }

    /// Carries out at once, in the current setup, the match staged for `real`, a connected
    /// monitor taking over an anticipated one. Whether there was one and it's saved.
    pub(super) fn settle_match(&mut self, real: &seraphim_core::model::MonitorKey) -> bool {
        let Some(mut p) = self.active_profile().cloned() else {
            return false;
        };
        let Some((placeholder, planned)) = self.staging.take_match(real) else {
            return false;
        };
        let t = ForSetup {
            planned: planned.into_iter().collect(),
            matched: vec![(placeholder, real.clone())],
            ..ForSetup::default()
        };
        p.displays.extend(t.planned.iter().cloned());
        Self::carry_out(&mut p, &t, self.monitors());
        if !self.store_profile(p) {
            self.restage(t);
            return false;
        }
        self.hand_over_matched(&t.matched);
        true
    }

    /// Carries out in `p` what's staged for its monitors that aren't connected: takes out
    /// the forgotten ones, writes the settings prepared for them, moves those to move
    /// (with their mirrors), and turns each matched anticipated monitor into the
    /// connected one taking it over, where it was.
    fn carry_out(p: &mut Profile, t: &ForSetup, monitors: &[seraphim_core::model::Monitor]) {
        p.displays.retain(|d| !t.forgotten.contains(&d.key));
        for e in &t.prepared {
            // To be the main display when it connects: the setup's only disconnected
            // one. The connected main display stays so until then (Load Setup keeps
            // it), and the setup's one is settled when it connects.
            if e.primary {
                for d in &mut p.displays {
                    if !monitors.iter().any(|m| m.key == d.key) {
                        d.primary = false;
                    }
                }
            }
            if let Some(d) = p.displays.iter_mut().find(|d| d.key == e.key) {
                // Its place is the setup's (moves follow), and whether it's switched on.
                *d = ProfileDisplay {
                    x: d.x,
                    y: d.y,
                    power_on: d.power_on,
                    ..e.clone()
                };
            }
        }
        for (key, (dx, dy)) in &t.moves {
            // Its mirrors sit where it does.
            for d in p
                .displays
                .iter_mut()
                .filter(|d| &d.key == key || d.mirror_of.as_ref() == Some(key))
            {
                d.x += dx;
                d.y += dy;
            }
        }
        for (placeholder, real) in &t.matched {
            let Some(m) = monitors.iter().find(|m| &m.key == real) else {
                continue;
            };
            // Already in the profile under its own key (saved since): the placeholder goes.
            if p.displays.iter().any(|d| &d.key == real) {
                p.displays.retain(|d| &d.key != placeholder);
                // Its duplicates are that one's.
                for d in &mut p.displays {
                    if d.mirror_of.as_ref() == Some(placeholder) {
                        d.mirror_of = Some(real.clone()).filter(|k| *k != d.key);
                    }
                }
                continue;
            }
            p.rekey(placeholder, real);
            if let Some(d) = p.displays.iter_mut().find(|d| &d.key == real) {
                d.name = m.nickname.clone().unwrap_or_else(|| m.model());
                // Settings set for it beforehand are applied once it's saved (it's
                // connected); else it keeps what it has.
                if !d.apply_on_connect {
                    d.mode = m.mode;
                    d.rotation = m.rotation;
                }
                d.planned = false;
                d.size_mm = None;
            }
        }
    }

    /// Changes the active group with `edit`, saving it when `edit` says it changed
    /// something. Returns whether it did and the group saved.
    pub(super) fn edit_active_profile(&mut self, edit: impl FnOnce(&mut Profile) -> bool) -> bool {
        let Some(mut p) = self.active_profile().cloned() else {
            return false;
        };
        edit(&mut p) && self.store_profile(p)
    }

    /// Writes a profile and puts it in the list (replacing one of the same name). If the
    /// write fails the list is left alone and the user is told. Returns whether it saved.
    pub(crate) fn store_profile(&mut self, p: Profile) -> bool {
        let name = p.name.clone();
        let stored = self.try_store_profile(p);
        if let Err(e) = &stored {
            self.profile_error("profile-save-failed", &name, e);
        }
        stored.is_ok()
    }

    fn try_store_profile(&mut self, p: Profile) -> std::io::Result<()> {
        self.profile_store.save(&p)?;
        self.profiles.retain(|o| o.name != p.name);
        self.profiles.push(p);
        self.sort_profiles();
        Ok(())
    }

    /// Deletes the saved profile `name`. Only what's gone from disk leaves the list.
    pub(super) fn delete_profile(&mut self, name: &str) -> std::io::Result<()> {
        self.profile_store.delete(name)?;
        let gone = self.profiles.iter().find(|p| p.name == name).cloned();
        self.profiles.retain(|p| p.name != name);
        if self.settings.ui.profile == name {
            self.settings.ui.profile.clear();
        }
        for d in gone.into_iter().flat_map(|p| p.displays) {
            self.drop_planned(&d.key);
        }
        Ok(())
    }

    /// Logs a profile file error and shows it.
    /// `title` is the Fluent id of what failed: "profile-save-failed" or
    /// "profile-delete-failed".
    pub(super) fn profile_error(&self, title: &str, name: &str, e: &std::io::Error) {
        tracing::error!(error = %e, "{title}");
        seraphim_win::shell::tell(
            self.i18n.t_args(title, &[("name", name.to_owned().into())]),
            crate::messages::profile_save_error(&self.i18n, e),
        );
    }

    /// The saved profile `name` means, as `queue` finds it: as typed, else whatever its
    /// capitals.
    pub(super) fn profile_named(&self, name: &str) -> Option<String> {
        let mut all = self.profiles.iter().map(|p| &p.name);
        all.clone()
            .find(|n| *n == name)
            .or_else(|| all.find(|n| n.eq_ignore_ascii_case(name)))
            .cloned()
    }

    pub(super) fn sort_profiles(&mut self) {
        self.profiles.sort_by_key(|p| p.name.to_lowercase());
    }

    /// Puts the active profile back when one of its monitors connects: staged, and in
    /// builds with Apply applied at once, without the keep-or-revert countdown (Undo in
    /// History takes it back). Skipped when the user has staged edits of their own, so
    /// those aren't overwritten, and while a countdown is running.
    pub(super) fn restore_active_profile(&mut self, arrived: &[seraphim_core::model::MonitorKey]) {
        if arrived.is_empty() || self.is_demo() {
            return;
        }
        let Some(p) = self.active_profile() else {
            return;
        };
        let by = self.settings.profiles.match_by;
        let monitors = self.monitors();
        let ours = seraphim_core::profiles::match_monitors(p, monitors, by)
            .pairs
            .iter()
            .any(|&(_, mi)| arrived.contains(&monitors[mi].key));
        if !ours {
            return;
        }
        let name = p.name.clone();
        if !self.staging.changes(monitors).is_empty() {
            tracing::info!(
                "a monitor of the active profile connected; staged edits kept, profile not restored"
            );
            return;
        }
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            return;
        }
        tracing::info!("a monitor of the active profile connected: restoring the profile");
        self.load_profile(&name);
        #[cfg(feature = "apply")]
        self.apply_staged(false);
    }

    /// Stages the profile's settings for the connected monitors it knows (Apply then
    /// applies them, once applying is switched on).
    pub(super) fn load_profile(&mut self, name: &str) {
        let Some(p) = self.profiles.iter().find(|p| p.name == name) else {
            return;
        };
        let monitors = match &self.displays {
            Displays::Ready(m) => m.as_slice(),
            _ => &[],
        };
        let by = self.settings.profiles.match_by;
        let missing = self.staging.edit(|s| s.stage_profile(p, monitors, by));
        // Joins are Seraphim's own: in effect at once, nothing to apply. Audience marks
        // stay with the show.
        let joins = p.joins_for(monitors, by);
        tracing::info!(
            changes = self.staging.changes(monitors).len(),
            missing,
            "profile staged"
        );
        // Brightness and contrast aren't display settings Apply sets: like joins, they
        // take effect at once, or as soon as the display answers (one that just connected
        // hasn't yet).
        #[cfg(feature = "apply")]
        {
            let values = p.ddc_for(monitors, by);
            self.ddc_waiting.load(values, std::time::Instant::now());
            self.set_waiting_ddc();
        };
        self.staged_profile = Some(name.to_owned());
        self.set_joins(joins);
    }

    /// Sets what the loaded setup saved on the displays that have answered.
    #[cfg(feature = "apply")]
    pub(super) fn set_waiting_ddc(&mut self) {
        let now = std::time::Instant::now();
        for (key, code, pct) in self.ddc_waiting.ready(&self.ddc_state, now) {
            self.set_ddc(&key, code, pct);
        }
    }

    /// Sets a monitor's brightness (VCP 0x10) or contrast (0x12), in percent, over
    /// DDC/CI. Only a value the monitor reported can be set (its maximum is needed).
    #[cfg(feature = "apply")]
    pub(super) fn set_ddc(&mut self, key: &seraphim_core::model::MonitorKey, code: u8, pct: u8) {
        let id = key.id();
        let Some(state) = self.ddc_state.get_mut(&id) else {
            return;
        };
        let vcp = match code {
            0x10 => state.brightness.as_mut(),
            _ => state.contrast.as_mut(),
        };
        if let Some(v) = vcp {
            let Some(raw) = v.raw(pct) else {
                return;
            };
            // Shown at once; the next reading confirms it.
            v.current = raw;
            if let Some(d) = &self.ddc {
                d.set(&id, code, raw);
            }
        }
    }

    /// Sets a monitor's input (VCP 0x60) or power mode (0xD6) over DDC/CI, shown at once
    /// (the next reading confirms it).
    #[cfg(feature = "apply")]
    pub(super) fn set_ddc_choice(
        &mut self,
        key: &seraphim_core::model::MonitorKey,
        code: u8,
        value: u16,
    ) {
        let id = key.id();
        let Some(state) = self.ddc_state.get_mut(&id) else {
            return;
        };
        if code == seraphim_core::ddc::INPUT_VCP {
            state.input = Some(value);
        } else {
            state.power = Some(value);
        }
        tracing::info!(code, value, "DDC/CI: switching a monitor's input or power");
        if let Some(d) = &self.ddc {
            d.set(&id, code, u32::from(value));
        }
    }

    /// Asks for a profiles file; [`Self::read_profiles`] reads it.
    pub(super) fn import_profiles(&mut self, ctx: &Context) {
        if self.profile_import.is_some() {
            return;
        }
        let dialog = rfd::FileDialog::new().add_filter(self.i18n.t("filter-profiles"), &["toml"]);
        let title = self.i18n.t("file-dialog-import");
        self.pick_file(ctx, dialog, title, Picked::Profiles);
    }

    /// Reads and checks a profiles file on a worker (a network drive can take a while):
    /// [`Self::profiles_imported`] stores what it finds.
    pub(super) fn read_profiles(&mut self, ctx: &Context, path: std::path::PathBuf) {
        if self.profile_import.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let wake = ctx.clone();
        let from = path.clone();
        let spawned = std::thread::Builder::new()
            .name("import-profiles".into())
            .spawn(move || {
                let read = std::fs::read_to_string(&from)
                    .map_err(profiles::ProfileError::from)
                    .and_then(|t| profiles::import(&t));
                let _ = tx.send((from, read));
                wake.request_repaint();
            });
        match spawned {
            Ok(_) => self.profile_import = Some(rx),
            Err(e) => self.store_imported(&path, Err(profiles::ProfileError::from(e))),
        }
    }

    /// Profiles read by [`Self::read_profiles`]'s worker, once it's done.
    pub(super) fn profiles_imported(&mut self) {
        let Some(rx) = &self.profile_import else {
            return;
        };
        match rx.try_recv() {
            Ok((path, read)) => {
                self.profile_import = None;
                self.store_imported(&path, read);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.profile_import = None,
        }
    }

    /// Stores imported profiles under free names, or says why the file couldn't be read.
    fn store_imported(
        &mut self,
        path: &std::path::Path,
        read: Result<Vec<Profile>, profiles::ProfileError>,
    ) {
        match read {
            Ok(mut list) => {
                profiles::renumber_planned(&mut list, &self.profiles, &self.planned_keys());
                for mut p in list {
                    let existing: Vec<&str> =
                        self.profiles.iter().map(|p| p.name.as_str()).collect();
                    p.name = profiles::unique_name(&p.name, &existing);
                    self.store_profile(p);
                }
            }
            Err(e) => {
                tracing::error!("importing {}: {e}", crate::redact::path(path));
                seraphim_win::shell::tell(
                    self.i18n.t("import"),
                    crate::messages::profile_error(&self.i18n, &e),
                );
            }
        }
    }

    /// Asks where to, then writes every profile there, both on the file dialog's worker.
    pub(super) fn export_profiles(&mut self, ctx: &Context) {
        if self.profiles.is_empty() {
            return;
        }
        let dialog = rfd::FileDialog::new()
            .add_filter(self.i18n.t("filter-profiles"), &["toml"])
            .set_file_name("seraphim-profiles.toml");
        let title = self.i18n.t("file-dialog-export");
        let bundle = profiles::export_bundle(&self.profiles);
        self.ask_file(
            ctx,
            dialog,
            title,
            rfd::FileDialog::save_file,
            move |path| {
                let written = seraphim_core::settings::write_atomic(&path, bundle.as_bytes());
                Picked::Exported(path, written)
            },
        );
    }

    /// Says when the profiles couldn't be written.
    pub(super) fn profiles_exported(&self, path: &std::path::Path, written: &std::io::Result<()>) {
        if let Err(e) = written {
            tracing::error!("exporting to {}: {e}", crate::redact::path(path));
            seraphim_win::shell::tell(self.i18n.t("export-failed"), e.to_string());
        }
    }

    /// Puts nicknames and size overrides from the settings onto the monitor list.
    pub(super) fn reapply_prefs(&mut self) {
        if let Displays::Ready(monitors) = &mut self.displays {
            apply_prefs(&self.settings, monitors);
        }
    }
}

/// What's staged for the current setup's monitors that aren't connected, taken off the
/// staging to be written in the setup (Apply, Save).
#[derive(Default)]
pub(super) struct ForSetup {
    forgotten: Vec<seraphim_core::model::MonitorKey>,
    moves: Vec<(seraphim_core::model::MonitorKey, (i32, i32))>,
    planned: Vec<ProfileDisplay>,
    matched: Vec<(
        seraphim_core::model::MonitorKey,
        seraphim_core::model::MonitorKey,
    )>,
    prepared: Vec<ProfileDisplay>,
}

impl ForSetup {
    /// Whether nothing was staged.
    fn is_empty(&self) -> bool {
        self.forgotten.is_empty()
            && self.moves.is_empty()
            && self.planned.is_empty()
            && self.matched.is_empty()
            && self.prepared.is_empty()
    }
}
