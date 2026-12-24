//! The displays' live pictures for devices (`seraphim_win::live`): each is captured only
//! while a device watches it, and only while nothing of the show covers its desktop.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use seraphim_core::model::IRect;
use seraphim_core::remote::live::Writer;
use seraphim_core::settings::ScreenResolution;
use seraphim_remote::Server;
use seraphim_win::live::LiveDisplay;

/// How long after one failed it's tried again.
const RETRY: Duration = Duration::from_secs(10);

/// A display that may be sent: its name in Windows, where it is, and how large it's sent.
pub(super) type Source = (String, IRect, ScreenResolution);

/// The ones being sent, by the ids the state names them with.
#[derive(Default)]
pub(super) struct Lives {
    on: HashMap<String, (Source, LiveDisplay)>,
    failed: HashMap<String, Instant>,
}

impl Lives {
    /// The displays changed: every capture starts again, as one of a display that was away
    /// may stay silent though it's back where it was.
    pub(super) fn displays_changed(&mut self) {
        self.on.clear();
        self.failed.clear();
    }

    /// Starts and stops them, as devices come and go and displays change. `sources`: the
    /// displays whose desktops may be sent now.
    pub(super) fn tick(&mut self, server: &Server, sources: &HashMap<String, Source>) {
        for (id, (_, d)) in &self.on {
            if d.failed() {
                self.failed.insert(id.clone(), Instant::now());
            }
        }
        self.failed.retain(|_, at| at.elapsed() < RETRY);
        let watched = server.watched_live();
        self.on.retain(|id, (source, d)| {
            !d.failed() && watched.contains(id) && sources.get(id) == Some(source)
        });
        for id in watched {
            if self.on.contains_key(&id) || self.failed.contains_key(&id) {
                continue;
            }
            let Some(source) = sources.get(&id) else {
                continue;
            };
            let out = server.live(&id);
            let mut writer: Option<Writer> = None;
            let (name, rect, most) = source.clone();
            let started = LiveDisplay::start(name, rect, most, move |encoded, size| {
                let w = writer.get_or_insert_with(|| Writer::new(size));
                if let Some(piece) = w.picture(encoded) {
                    out.send(piece);
                }
            });
            match started {
                Ok(d) => {
                    self.on.insert(id, (source.clone(), d));
                }
                Err(e) => {
                    tracing::error!(error = %e, "live picture not started");
                    self.failed.insert(id, Instant::now());
                }
            }
        }
    }
}
