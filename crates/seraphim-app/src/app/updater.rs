//! The updater: download when asked, then install and restart into the new copy.
//!
//! Downloading checks and stages the release on a worker (`seraphim_win::update::download`).
//! Installing hands over: everything saved, the single-instance lock given up, the
//! release's files swapped in (`update::install::swap`), the new `seraphim.exe` started.
//! The new copy confirms the swap once it's up and this one quits; if it exits or
//! doesn't confirm in [`HANDOVER_WAIT`], the swap is undone and this copy carries on.

use std::time::{Duration, Instant};

use egui::{Context, ViewportCommand};
use seraphim_core::update::{Refusal, attest, install, unzip};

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
    /// Refused or failed: the Fluent id of why, and a detail (an error's text) if any.
    Failed(&'static str, String),
    /// The new copy is starting; this one quits once it confirms.
    HandingOver {
        child: std::process::Child,
        since: Instant,
    },
}

impl Updater {
    /// Whether it's working: downloading, or handing over to the new copy.
    pub fn busy(&self) -> bool {
        matches!(
            self,
            Updater::Downloading { .. } | Updater::HandingOver { .. }
        )
    }
}

/// The Fluent id saying why a download was refused, and the detail.
fn refusal_text(r: &Refusal) -> (&'static str, String) {
    match r {
        Refusal::NoZip => ("update-refused-no-zip", String::new()),
        Refusal::Network(e) => ("update-refused-network", e.clone()),
        Refusal::Hash => ("update-refused-hash", String::new()),
        Refusal::Attestation(a) => (
            match a {
                attest::Refused::Missing => "update-refused-no-attestation",
                attest::Refused::OtherBuilder => "update-refused-other-builder",
                attest::Refused::OtherFile => "update-refused-other-file",
                attest::Refused::Unreadable
                | attest::Refused::NotFulcio
                | attest::Refused::BadSignature
                | attest::Refused::NotLogged => "update-refused-attestation",
            },
            format!("{a:?}"),
        ),
        Refusal::Zip(z) => (
            match z {
                unzip::ZipError::Truncated => "update-refused-truncated",
                unzip::ZipError::Unsupported
                | unzip::ZipError::BadPath
                | unzip::ZipError::Corrupt
                | unzip::ZipError::TooLarge => "update-refused-zip",
            },
            format!("{z:?}"),
        ),
        Refusal::Install(e) => ("update-refused-folder", e.to_string()),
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
            self.updater = Updater::Failed("update-refused-folder", String::new());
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
            Err(e) => self.updater = Updater::Failed("update-refused-network", e.to_string()),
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
                    tracing::info!("update: {tag} checked and staged");
                    self.updater = Updater::Ready(tag);
                }
                Some(Err(r)) => {
                    let (id, detail) = refusal_text(&r);
                    tracing::warn!("update refused: {id} {detail}");
                    self.updater = Updater::Failed(id, detail);
                }
                None => {}
            }
        }
        self.watch_handover(ctx);
    }

    /// Install and Restart: saves, swaps the staged release in and starts it.
    pub(super) fn install_update(&mut self, ctx: &Context) {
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
            self.updater = Updater::Failed("update-swap-failed", e.to_string());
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
                self.updater = Updater::Failed("update-did-not-start", e.to_string());
            }
        }
    }

    /// While the new copy starts: quit once it confirms; undo if it exits or takes too
    /// long.
    fn watch_handover(&mut self, ctx: &Context) {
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
        if exited.is_none() && late {
            let _ = child.kill();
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
                self.updater = Updater::Failed("update-did-not-start", String::new());
                self.dispatch(ctx, super::Command::ShowWindow);
            }
            Err(e) => {
                tracing::error!(error = %e, "update: undo failed");
                self.relock(ctx);
                self.updater = Updater::Failed("update-undo-failed", e.to_string());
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
                tracing::info!("update: rolled back to {version}");
                match std::process::Command::new(app.join(install::APP_EXE)).spawn() {
                    Ok(_) => {
                        self.handed_over = true;
                        self.quit_now(ctx);
                    }
                    Err(e) => {
                        // Its files are back: the next start is that version.
                        self.relock(ctx);
                        self.updater = Updater::Failed("update-rollback-restart", e.to_string());
                    }
                }
            }
            Err(e) => {
                self.relock(ctx);
                self.updater = Updater::Failed("update-rollback-failed", e.to_string());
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
        match install::confirm(&app) {
            Ok(Some(tag)) => {
                tracing::info!("update: now running {tag}");
                self.updated_to = Some(tag);
            }
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "update: couldn't confirm"),
        }
        self.previous_version = install::previous_version(&app);
    }

    /// Saves what quitting saves, before another copy starts and reads it; after a
    /// handover, quitting writes nothing more (the new copy may have rewritten the files).
    fn save_for_handover(&mut self) {
        #[cfg(feature = "apply")]
        if self.pending.is_some() {
            self.revert_applied();
        }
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
