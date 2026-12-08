//! Downloading web videos with yt-dlp into the recent media.

use egui::Context;
use std::path::PathBuf;

use super::SeraphimApp;

impl SeraphimApp {
    /// Starts downloading a link with yt-dlp, on a worker; it streams meanwhile.
    pub(super) fn download_link(&mut self, ctx: &Context, link: String) {
        let Some(exe) = self.ytdlp_exe.clone() else {
            return;
        };
        if self.settings.test_pattern.image != link {
            self.use_recent_image(ctx, &link);
        }
        if self.downloading.contains(&link) || self.is_demo() {
            return;
        }
        let dir = self.startup.dirs.images();
        let tx = self.downloads_tx.clone();
        let wake = ctx.clone();
        let job = link.clone();
        let spawned = std::thread::Builder::new()
            .name("download".into())
            .spawn(move || {
                let result = std::fs::create_dir_all(&dir)
                    .map_err(|e| seraphim_win::video::DownloadError::Start(e.to_string()))
                    .and_then(|()| seraphim_win::video::download(&exe, &job, &dir));
                let _ = tx.send(Downloaded { link: job, result });
                wake.request_repaint();
            });
        match spawned {
            Ok(_) => {
                tracing::info!("link download started");
                self.downloading.push(link);
            }
            Err(e) => tracing::warn!(error = %e, "link download not started"),
        }
    }

    /// Downloads that finished: the file joins the recent media (what plays doesn't
    /// change).
    pub(super) fn downloaded(&mut self, ctx: &Context) {
        for done in self.downloads_rx.try_iter().collect::<Vec<_>>() {
            self.downloading.retain(|l| *l != done.link);
            match done.result {
                Ok(path) => {
                    tracing::info!("link downloaded");
                    let images = self.startup.dirs.images();
                    let name = match path.strip_prefix(&images) {
                        Ok(rel) => rel.to_string_lossy().into_owned(),
                        Err(_) => path.to_string_lossy().into_owned(),
                    };
                    let current = self.settings.test_pattern.image.clone();
                    // What plays now stays first, if it was (a camera isn't in the list).
                    let first = self.settings.test_pattern.recent().first().copied()
                        == Some(current.as_str());
                    self.settings.test_pattern.remember(&name);
                    if first {
                        self.settings.test_pattern.remember(&current);
                    }
                    self.thumbs_asked.remove(&name);
                    ctx.request_repaint();
                }
                Err(e) => {
                    // yt-dlp's words can name the video: not logged.
                    tracing::warn!("link not downloaded");
                    self.media_note = Some(crate::messages::download_error(&self.i18n, &e));
                }
            }
        }
    }
}

/// A link's download, finished.
pub(super) struct Downloaded {
    link: String,
    result: Result<PathBuf, seraphim_win::video::DownloadError>,
}
