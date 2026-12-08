//! Profiles: saving, loading, importing and exporting them, and asking before quitting
//! with unsaved changes.

use egui::{Context, ViewportCommand};
use seraphim_core::profiles;
use seraphim_core::profiles::{Profile, Stored};

use super::{Displays, SeraphimApp, apply_prefs};

impl SeraphimApp {
    /// The profile picked in the bottom bar, if it still exists.
    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.name == self.settings.ui.profile)
    }

    /// How the connected setup differs from `p`: its displays, joins and audience marks.
    /// The one count the bottom bar's status and Manage Profiles' "current" both use.
    pub fn profile_differences(&self, p: &Profile) -> usize {
        use seraphim_core::profiles::{audience_differences, differences, join_differences};
        let by = self.settings.profiles.match_by;
        let monitors = self.monitors();
        differences(p, monitors, by)
            + join_differences(p, &self.joins, monitors, by)
            + audience_differences(p, &self.audience_keys(), monitors, by)
    }

    /// Saves the current setup as `name` (keeping that profile's stored-settings choice)
    /// and makes it the active profile.
    /// Returns whether it saved.
    pub(super) fn save_profile(&mut self, name: &str) -> bool {
        let stored = self.profiles.iter().find(|p| p.name == name).map_or_else(
            || {
                Stored::new_profile(
                    self.settings.profiles.store_ddc,
                    self.settings.profiles.store_input,
                )
            },
            |p| p.stored,
        );
        // Which screens the audience sees goes with the setup.
        let audience = self.audience_keys();
        let mut p = Profile::from_current(name, self.monitors(), stored)
            .with_joins(&self.joins)
            .with_audience(&audience);
        // DDC/CI values the monitors answered with.
        for d in &mut p.displays {
            if let Some(s) = self.ddc_state.get(&d.key.id()).filter(|s| s.responds()) {
                d.brightness = s.brightness.map(seraphim_core::ddc::Vcp::percent);
                d.contrast = s.contrast.map(seraphim_core::ddc::Vcp::percent);
                d.input = s.input;
            }
        }
        let saved = self.store_profile(p);
        if saved {
            self.settings.ui.profile = name.to_owned();
        }
        saved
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
        let by = self.settings.profiles.match_by;
        let n = seraphim_core::profiles::differences(p, self.monitors(), by)
            + seraphim_core::profiles::join_differences(p, &self.joins, self.monitors(), by)
            + seraphim_core::profiles::audience_differences(
                p,
                &self.audience_keys(),
                self.monitors(),
                by,
            );
        Some((p.name.clone(), n))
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
                && seraphim_core::profiles::differences(p, self.monitors(), by)
                    + seraphim_core::profiles::join_differences(p, &self.joins, self.monitors(), by)
                    + seraphim_core::profiles::audience_differences(
                        p,
                        &self.audience_keys(),
                        self.monitors(),
                        by,
                    )
                    > 0
        })
    }

    /// Writes a profile and puts it in the list (replacing one of the same name). If the
    /// write fails the list is left alone and the user is told. Returns whether it saved.
    pub(super) fn store_profile(&mut self, p: Profile) -> bool {
        if let Err(e) = self.profile_store.save(&p) {
            self.profile_error("profile-save-failed", &p.name, &e);
            return false;
        }
        self.profiles.retain(|o| o.name != p.name);
        self.profiles.push(p);
        self.sort_profiles();
        true
    }

    /// Logs a profile file error and shows it.
    /// `title` is the Fluent id of what failed: "profile-save-failed" or
    /// "profile-delete-failed".
    pub(super) fn profile_error(&self, title: &str, name: &str, e: &std::io::Error) {
        tracing::error!(error = %e, "{title}");
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(self.i18n.t_args(title, &[("name", name.to_owned().into())]))
            .set_description(crate::messages::profile_save_error(&self.i18n, e))
            .show();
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
        // Joins and audience marks are Seraphim's own: in effect at once, nothing to
        // apply.
        let joins = p.joins_for(monitors, by);
        let marked = p.audience_for(monitors, by);
        let audience: Vec<(String, bool)> = monitors
            .iter()
            .map(|m| (m.key.id(), marked.contains(&m.key)))
            .collect();
        tracing::info!(
            "profile {name} staged: {} change(s), {missing} display(s) missing",
            self.staging.changes(monitors).len()
        );
        self.staged_profile = Some(name.to_owned());
        self.set_joins(joins);
        for (id, on) in audience {
            self.show.set_audience(&id, on);
        }
    }

    pub(super) fn import_profiles(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(self.i18n.t("filter-profiles"), &["json"])
            .pick_file()
        else {
            return;
        };
        let imported = std::fs::read_to_string(&path)
            .map_err(profiles::ProfileError::from)
            .and_then(|t| profiles::import(&t));
        match imported {
            Ok(list) => {
                for mut p in list {
                    let existing: Vec<&str> =
                        self.profiles.iter().map(|p| p.name.as_str()).collect();
                    p.name = profiles::unique_name(&p.name, &existing);
                    self.store_profile(p);
                }
            }
            Err(e) => {
                tracing::error!("importing {}: {e}", crate::redact::path(&path));
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Error)
                    .set_title(self.i18n.t("import"))
                    .set_description(crate::messages::profile_error(&self.i18n, &e))
                    .show();
            }
        }
    }

    pub(super) fn export_profiles(&mut self) {
        if self.profiles.is_empty() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter(self.i18n.t("filter-profiles"), &["json"])
            .set_file_name("seraphim-profiles.json")
            .save_file()
        else {
            return;
        };
        let bundle = profiles::export_bundle(&self.profiles);
        if let Err(e) = seraphim_core::settings::write_atomic(&path, bundle.as_bytes()) {
            tracing::error!("exporting to {}: {e}", crate::redact::path(&path));
        }
    }

    /// Puts nicknames and size overrides from the settings onto the monitor list.
    pub(super) fn reapply_prefs(&mut self) {
        if let Displays::Ready(monitors) = &mut self.displays {
            apply_prefs(&self.settings, monitors);
        }
    }
}
