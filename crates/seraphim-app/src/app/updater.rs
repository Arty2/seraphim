//! The updater: download when asked, then install and restart into the new copy.
//!
//! Downloading checks and stages the release on a worker (`seraphim_win::update::download`).
//! Installing hands over: everything saved, the single-instance lock given up, the
//! release's files swapped in (`update::install::swap`), the new `seraphim.exe` started.
//! The new copy confirms the swap once it's up and this one quits; if it exits or
//! doesn't confirm in [`HANDOVER_WAIT`], the swap is undone and this copy carries on.

use std::time::{Duration, Instant};

use egui::{Context, ViewportCommand};
use seraphim_core::update::install;

use super::SeraphimApp;

/// How long the new copy has to come up before the update is undone.
const HANDOVER_WAIT: Duration = Duration::from_secs(60);

/// Where the updater is.
#[derive(Debug, Default)]
pub enum Updater {
    #[default]
    Idle,
    /// Downloading and checking: bytes so far, of how many (0 while unknown).
    Downloading {
        job: seraphim_win::update::Download,
        done: u64,
        total: u64,
    },
    /// Checked and staged: this tag, waiting for Install and Restart.
    Ready(String),
    /// Refused or failed: the Fluent id of why (the detail went to the log).
    Failed(&'static str),
    /// The new copy is starting; this one quits once it confirms.
    HandingOver {
        child: std::process::Child,
        since: Instant,
    },
}

impl Updater {
    /// Failed for the reason `id` (a Fluent id), with `detail` logged.
    fn failed(id: &'static str, detail: &dyn std::fmt::Display) -> Self {
        tracing::warn!(reason = id, detail = %detail, "update failed");
        Updater::Failed(id)
    }

    /// Whether it's working: downloading, or handing over to the new copy.
    pub fn busy(&self) -> bool {
        matches!(
            self,
            Updater::Downloading { .. } | Updater::HandingOver { .. }
        )
    }
}

impl SeraphimApp {
    /// Whether this copy can update itself at all: a release build, not the demo.
    pub(crate) fn can_self_update(&self) -> bool {
        seraphim_core::update::BuildKind::current() != seraphim_core::update::BuildKind::Development
            && !self.is_demo()
    }

    /// Downloads, checks and stages the newer release the check found.
    pub(super) fn download_update(&mut self, ctx: &Context) {
        if self.updater.busy() || !self.can_self_update() {
            return;
        }
        let Some(release) = self.update.clone() else {
            return;
        };
        let app = self.startup.dirs.app.clone();
        if !install::writable(&app) {
            self.updater = Updater::failed("update-refused-folder", &"");
            return;
        }
        let wake = ctx.clone();
        match seraphim_win::update::download(app, release, move || wake.request_repaint()) {
            Ok(job) => {
                tracing::info!("update: downloading");
                self.updater = Updater::Downloading {
                    job,
                    done: 0,
                    total: 0,
                };
            }
            Err(e) => self.updater = Updater::failed("update-refused-network", &e),
        }
    }

    /// Takes the download's reports, and watches a handover.
    pub(super) fn poll_updater(&mut self, ctx: &Context) {
        if let Updater::Downloading { job, done, total } = &mut self.updater {
            let mut finished = None;
            for report in job.try_iter() {
                match report {
                    seraphim_win::update::Downloading::Progress(d, t) => (*done, *total) = (d, t),
                    seraphim_win::update::Downloading::Done(r) => finished = Some(r),
                }
            }
            match finished {
                Some(Ok(tag)) => {
                    tracing::info!(tag, "update: checked and staged");
                    self.updater = Updater::Ready(tag);
                    // Update and Restart: on to the install.
                    if self.update_then_restart {
                        self.install_update(ctx);
                    }
                }
                Some(Err(r)) => {
                    self.update_then_restart = false;
                    self.updater = Updater::failed(crate::messages::update_refusal(&r), &r);
                }
                None => {}
            }
        }
        self.watch_handover(ctx);
    }

    /// Update and Restart: installs what's staged, downloads the newer release the check
    /// found, or checks first; each step carries on to the next (`update_checked`,
    /// `poll_updater`) and ends in the restart, or where it fails or nothing is newer.
    pub(super) fn update_and_restart(&mut self, ctx: &Context) {
        if !self.can_self_update() || self.updater.busy() {
            return;
        }
        self.update_then_restart = true;
        if matches!(self.updater, Updater::Ready(_)) {
            self.install_update(ctx);
        } else if self.update.is_some() {
            self.download_and_restart(ctx);
        } else {
            self.dispatch(ctx, super::Command::CheckUpdates);
            // The check didn't start (turned off): nothing to carry on.
            if self.update_status != "checking" {
                self.update_then_restart = false;
            }
        }
    }

    /// The update check answered: seraphim-cli's waiting `update` requests get their
    /// answer, and Update and Restart goes on to the download (or ends: nothing newer).
    pub(super) fn update_checked(&mut self, ctx: &Context) {
        use seraphim_core::control::Reply;
        let failed = self
            .update_status
            .strip_prefix("failed: ")
            .map(str::to_owned);
        let latest = self.update.as_ref().map(|u| u.tag.clone()).or_else(|| {
            // "latest v0.4.14 (up to date)"
            self.update_status
                .strip_prefix("latest ")
                .and_then(|s| s.split(' ').next())
                .map(str::to_owned)
        });
        let newer = self.update.is_some();
        for waiter in std::mem::take(&mut self.update_waiters) {
            let reply = match &failed {
                Some(e) => Reply::failed(format!("update check failed: {e}")),
                None => Reply::with(serde_json::json!({
                    "current": format!("v{}", seraphim_core::VERSION),
                    "latest": latest,
                    "newer": newer,
                    "installing": waiter.install && newer,
                })),
            };
            // One told already that Seraphim didn't answer (a slow network) isn't followed by
            // a restart nobody expects.
            let told = waiter.reply_to.send(reply).is_ok();
            if told && waiter.install && newer {
                self.update_then_restart = true;
            }
        }
        if !self.update_then_restart {
            return;
        }
        if !newer {
            self.update_then_restart = false;
        } else if matches!(self.updater, Updater::Ready(_)) {
            self.install_update(ctx);
        } else if !self.updater.busy() {
            self.download_and_restart(ctx);
        }
    }

    /// Update and Restart's download. Refused at once, nothing carries on: a later
    /// download of its own mustn't restart Seraphim.
    fn download_and_restart(&mut self, ctx: &Context) {
        self.download_update(ctx);
        if !self.updater.busy() {
            self.update_then_restart = false;
        }
    }

    /// Restart: saves what quitting saves, starts a new copy (with the same arguments,
    /// but shown even if this one started in the tray) and quits once it's started.
    pub(super) fn restart(&mut self, ctx: &Context) {
        if self.updater.busy() {
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => {
                tracing::warn!(error = %e, "restart: where am I?");
                return;
            }
        };
        let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--tray").collect();
        self.save_for_handover();
        // The new copy takes the lock; this one gives it up first.
        self.startup.instance = None;
        self.running_marker(false);
        match std::process::Command::new(exe).args(args).spawn() {
            Ok(_) => {
                tracing::info!("restart: started a new copy; quitting");
                self.handed_over = true;
                self.quit_now(ctx);
            }
            Err(e) => {
                tracing::warn!(error = %e, "restart: the new copy didn't start");
                // The demo holds no lock.
                if self.is_demo() {
                    self.running_marker(true);
                } else {
                    self.relock(ctx);
                }
            }
        }
    }

    /// Install and Restart: saves, swaps the staged release in and starts it.
    pub(super) fn install_update(&mut self, ctx: &Context) {
        self.update_then_restart = false;
        if !matches!(self.updater, Updater::Ready(_)) || !self.can_self_update() {
            return;
        }
        let app = self.startup.dirs.app.clone();
        self.save_for_handover();
        // The new copy takes the lock; this one gives it up first.
        self.startup.instance = None;
        self.running_marker(false);
        if let Err(e) = install::swap(&app, seraphim_core::VERSION) {
            tracing::warn!(error = %e, "update: swap failed, undone");
            self.relock(ctx);
            self.updater = Updater::failed("update-swap-failed", &e);
            return;
        }
        match std::process::Command::new(app.join(install::APP_EXE)).spawn() {
            Ok(child) => {
                tracing::info!("update: started the new copy, waiting for it");
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                self.updater = Updater::HandingOver {
                    child,
                    since: Instant::now(),
                };
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            Err(e) => {
                tracing::warn!(error = %e, "update: the new copy didn't start");
                let _ = install::undo(&app);
                self.relock(ctx);
                self.updater = Updater::failed("update-did-not-start", &e);
            }
        }
    }

    /// While the new copy starts: quit once it confirms; undo if it exits or takes too
    /// long.
    fn watch_handover(&mut self, ctx: &Context) {
        // Handed over already: quitting, once.
        if self.handed_over {
            return;
        }
        let Updater::HandingOver { child, since } = &mut self.updater else {
            return;
        };
        let app = self.startup.dirs.app.clone();
        let exited = child.try_wait().ok().flatten();
        let late = since.elapsed() >= HANDOVER_WAIT;
        if install::swap_waiting(&app) && exited.is_none() && !late {
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        // Too late: the swap is taken back before the new copy is stopped, so it can't
        // confirm in between; then it's stopped, and gone, before its files move.
        if exited.is_none() && late && matches!(install::claim(&app), Ok(true)) {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Undo only takes an unconfirmed swap: if the new copy confirmed first, it stands.
        match install::undo(&app) {
            Ok(false) => {
                tracing::info!("update: the new copy is up; quitting");
                self.handed_over = true;
                self.quit_now(ctx);
            }
            Ok(true) => {
                tracing::warn!(?exited, "update: the new copy didn't come up; undone");
                self.relock(ctx);
                self.updater = Updater::failed("update-did-not-start", &"");
                self.dispatch(ctx, super::Command::ShowWindow);
            }
            Err(e) => {
                tracing::error!(error = %e, "update: undo failed");
                self.relock(ctx);
                self.updater = Updater::failed("update-undo-failed", &e);
                self.dispatch(ctx, super::Command::ShowWindow);
            }
        }
    }

    /// Goes back to the version the last update replaced, and restarts into it.
    pub(super) fn rollback_update(&mut self, ctx: &Context) {
        if self.updater.busy() || !self.can_self_update() {
            return;
        }
        let app = self.startup.dirs.app.clone();
        self.save_for_handover();
        self.startup.instance = None;
        self.running_marker(false);
        match install::rollback(&app) {
            Ok(version) => {
                tracing::info!(version, "update: rolled back");
                match std::process::Command::new(app.join(install::APP_EXE)).spawn() {
                    Ok(_) => {
                        self.handed_over = true;
                        self.quit_now(ctx);
                    }
                    Err(e) => {
                        // Its files are back: the next start is that version.
                        self.relock(ctx);
                        self.updater = Updater::failed("update-rollback-restart", &e);
                    }
                }
            }
            Err(e) => {
                self.relock(ctx);
                self.updater = Updater::failed("update-rollback-failed", &e);
            }
        }
    }

    /// The new copy, once up: confirms the swap that started it (the old copy is
    /// waiting for this). Once, on the first frame.
    pub(super) fn confirm_update(&mut self) {
        if std::mem::replace(&mut self.update_confirmed, true) || self.is_demo() {
            return;
        }
        let app = self.startup.dirs.app.clone();
        match install::confirm(&app, seraphim_core::VERSION) {
            Ok(Some(tag)) => {
                tracing::info!(tag, "update: now running it");
                self.updated_to = Some(tag);
            }
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "update: couldn't confirm"),
        }
        self.previous_version = install::previous_version(&app);
    }

    /// Saves what quitting saves, before another copy starts and reads it; after a
    /// handover, quitting writes nothing more (the new copy may have rewritten the files).
    /// The global shortcuts are let go, for the new copy to take (taken again on the next
    /// frame if the handover doesn't happen).
    fn save_for_handover(&mut self) {
        if let Some(h) = &mut self.hotkeys {
            h.sync(&self.settings.shortcuts, true);
        }
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            self.revert_applied();
        }
        self.keep_geometry();
        self.persist(None);
        self.save_show(None);
    }

    /// Seraphim's running marker (a start that finds it looks for a crash): taken away
    /// for a handover, which is a clean exit, and put back if it doesn't happen.
    fn running_marker(&self, on: bool) {
        let marker = self.startup.dirs.logs.join(seraphim_core::crash::RUNNING);
        if on {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let text = seraphim_core::crash::running_text(now, std::process::id());
            let _ = std::fs::write(marker, text);
        } else {
            let _ = std::fs::remove_file(marker);
        }
    }

    /// Takes the single-instance lock back after a handover that didn't happen, and
    /// marks this copy running again.
    fn relock(&mut self, ctx: &Context) {
        self.running_marker(true);
        match seraphim_win::instance::SingleInstance::acquire(false) {
            Ok(Some(mut instance)) => {
                let flag = std::sync::Arc::clone(&self.show_requested);
                let repaint = ctx.clone();
                let listening = instance.listen(move || {
                    flag.store(true, std::sync::atomic::Ordering::Relaxed);
                    repaint.request_repaint();
                });
                if listening.is_ok() {
                    self.startup.instance = Some(instance);
                }
            }
            Ok(None) => tracing::warn!("update: another copy holds the lock"),
            Err(e) => tracing::warn!(error = %e, "update: lock not taken back"),
        }
    }
}
