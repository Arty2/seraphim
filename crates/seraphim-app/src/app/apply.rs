//! Applying the staged setup, keep-or-revert, and the history of applied changes.

use egui::Context;

#[cfg(feature = "apply")]
use super::Pending;
use super::{Displays, SeraphimApp};

impl SeraphimApp {
    /// Demo mode's Apply: the staged setup becomes the made-up monitors' own, each one's
    /// windows moved and sized along with it.
    pub(super) fn demo_apply(&mut self, ctx: &Context) {
        let current = self.monitors().to_vec();
        let applied = self.staging.overlay(&current);
        for w in &mut self.windows {
            let centre = (w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2);
            let Some((from, to)) = current
                .iter()
                .zip(&applied)
                .find(|(c, _)| c.mirror_of.is_none() && c.rect.contains(centre.0, centre.1))
                .map(|(c, a)| (c.rect, a.rect))
            else {
                continue;
            };
            if from != to {
                w.rect = if w.maximized {
                    // Its place before maximizing goes along, so Restore still finds it.
                    if let Some(r) = self.demo_restore.get_mut(&w.hwnd) {
                        *r = seraphim_core::layout::bring_window(*r, from, to);
                    }
                    crate::demo::maximized_area(w.hwnd, to)
                } else {
                    seraphim_core::layout::bring_window(w.rect, from, to)
                };
            }
        }
        tracing::info!("demo: staged setup applied to the made-up monitors");
        // Undo and Redo keep their steps, as after a real Apply.
        let old = std::mem::take(&mut self.staging);
        self.staging = seraphim_core::staging::Staging::new(&applied);
        self.staging.keep_steps_from(old);
        self.displays = Displays::Ready(applied);
        crate::demo::redraw(self, ctx);
    }

    /// Applies the staged setup and starts the keep-or-revert countdown.
    #[cfg(feature = "apply")]
    /// Applies the staged changes. With `countdown`, the keep-or-revert dialog follows;
    /// without (a profile restored when its monitor connects), the change is kept and
    /// goes into History at once, so Undo can still take it back. Whether the displays are
    /// as staged now; not when Windows refused, or an earlier change waits to be kept.
    pub(super) fn apply_staged(&mut self, countdown: bool) -> bool {
        if self.is_demo() {
            tracing::info!("demo: Apply skipped (the monitors are made up)");
            return false;
        }
        let monitors = self.monitors().to_vec();
        let changes = self.staging.changes(&monitors);
        if self.pending.is_some() {
            return false;
        }
        if changes.is_empty() {
            return true;
        }
        let targets: Vec<_> = self
            .staging
            .normalized()
            .into_iter()
            .filter_map(|t| {
                monitors
                    .iter()
                    .find(|m| m.key == t.key)
                    .map(|m| (m.target, t))
            })
            .collect();
        let mut begun = false;
        let result = seraphim_win::apply::snapshot().and_then(|snapshot| {
            // On disk before anything changes, for the next start to find if this run ends
            // before the answer.
            self.history.begin(seraphim_core::history::Entry {
                when: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
                description: self.staged_description(&changes),
                before: seraphim_core::staging::Staging::new(&monitors)
                    .targets()
                    .to_vec(),
            });
            begun = true;
            self.save_history();
            seraphim_win::apply::apply(&targets).map(|()| snapshot)
        });
        match result {
            Ok(snapshot) => {
                tracing::info!(changes = changes.len(), countdown, "applied");
                let secs = u64::from(self.settings.safety.revert_seconds.max(5));
                self.pending = Some(Pending {
                    snapshot,
                    applied: self.staging.targets().to_vec(),
                    deadline: std::time::Instant::now() + std::time::Duration::from_secs(secs),
                });
                self.apply_error = None;
                self.staged_open = false;
                if !countdown {
                    self.keep_applied();
                }
                true
            }
            Err(e) => {
                tracing::error!("apply: {e}");
                // Only this attempt's: one a refused revert left there still counts.
                if begun {
                    self.history.take_unconfirmed();
                    self.save_history();
                }
                self.apply_error = Some(crate::messages::apply_error(&self.i18n, &e));
                false
            }
        }
    }

    /// Keeps the applied change: Windows remembers it, and it goes into History.
    #[cfg(feature = "apply")]
    pub(super) fn keep_applied(&mut self) {
        if self.pending.take().is_some() {
            if let Err(e) = seraphim_win::apply::save() {
                tracing::error!("keep: {e}");
                self.apply_error = Some(crate::messages::apply_error(&self.i18n, &e));
            }
            self.history
                .set_max(self.settings.safety.history_size as usize);
            self.history.keep();
            self.save_history();
            self.staged_profile = None;
        }
    }

    #[cfg(feature = "apply")]
    pub(super) fn revert_applied(&mut self) {
        if let Some(p) = self.pending.take() {
            // Staged again once Windows reports the old setup back (the display change
            // that follows the revert would otherwise leave nothing staged).
            self.restage = Some(p.applied.clone());
            match seraphim_win::apply::restore(&p.snapshot) {
                Ok(()) => {
                    tracing::info!("reverted; the applied changes stay staged");
                    self.history.take_unconfirmed();
                    self.save_history();
                }
                // Left unconfirmed on disk: the next start offers the earlier setup.
                Err(e) => {
                    tracing::error!("revert: {e}");
                    self.apply_error = Some(crate::messages::apply_error(&self.i18n, &e));
                }
            }
        }
    }

    /// At start: a change the last run applied but ended before Keep or Revert. If it's
    /// still in place, the setup from before it is staged, and listed in History, so Apply
    /// puts it back.
    #[cfg(feature = "apply")]
    pub(super) fn offer_interrupted(&mut self) {
        if self.is_demo() {
            return;
        }
        let Some(e) = self.history.take_unconfirmed() else {
            return;
        };
        let missing = self.staging.edit(|s| s.stage_setup(&e.before));
        let changes = self.staging.changes(self.monitors()).len();
        tracing::warn!(
            changes,
            missing,
            "the last run ended before an applied change was kept"
        );
        if changes > 0 {
            self.history.push(e);
            self.apply_error = Some(self.i18n.t("apply-interrupted"));
            self.staged_open = true;
        }
        self.save_history();
    }

    pub(super) fn save_history(&self) {
        if let Err(e) = self.history.save(&self.startup.dirs.history_file()) {
            tracing::error!("saving history: {e}");
        }
    }

    /// "2 PD27 → Portrait", "2 PD27 → Portrait · +2 more" or "Loaded profile “Desk”".
    #[cfg(feature = "apply")]
    pub(super) fn staged_description(&self, changes: &[seraphim_core::staging::Change]) -> String {
        if let Some(name) = &self.staged_profile {
            return self
                .i18n
                .t_args("history-profile", &[("name", name.clone().into())]);
        }
        let first = changes
            .first()
            .map(|c| crate::views::bottom_bar::change_label(self, c))
            .unwrap_or_default();
        if changes.len() > 1 {
            self.i18n.t_args(
                "history-more",
                &[
                    ("first", first.into()),
                    ("count", (changes.len() - 1).to_string().into()),
                ],
            )
        } else {
            first
        }
    }
}
