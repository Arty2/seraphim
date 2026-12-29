//! The devices that share their camera or their screen, as media: picked as cameras are,
//! played by mpv as they send it ([`seraphim_win::video::Feed`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use egui::Context;
use seraphim_core::remote::devices::Role;
use seraphim_core::video::{camera_of, camera_source, device_of, device_source};
use seraphim_remote::{DeviceView, ShareView};

use super::SeraphimApp;
use super::remote::Remote;

/// While a device shares, how often it's looked at whether its link is lost: nothing else
/// would tell, as nothing comes then.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// What was last seen of them, to do something only when it changes.
#[derive(Default)]
pub(super) struct Shares {
    /// Which film each device that shares is at, by its key.
    runs: HashMap<String, u64>,
    /// The display each device's sound comes from, by its source.
    heard: HashMap<String, String>,
    /// The small picture each device's preview was made of.
    stills: HashMap<String, String>,
}

struct Film(seraphim_remote::Film);

impl seraphim_win::video::Film for Film {
    fn read(&mut self, wait: Duration) -> Option<Vec<u8>> {
        self.0.read(wait)
    }

    fn end_secs(&self) -> f64 {
        self.0.end_secs()
    }

    fn afresh(&self) -> Box<dyn seraphim_win::video::Film> {
        Box::new(Self(self.0.afresh()))
    }
}

impl Remote {
    fn device_with(&self, key: &str) -> Option<DeviceView> {
        let devices = self.status()?.devices;
        devices.into_iter().find(|d| d.key == key)
    }

    /// What the device with `key` shares now.
    pub(super) fn share(&self, key: &str) -> Option<ShareView> {
        self.device_with(key)?.share
    }

    /// The same, for mpv.
    pub(super) fn feed(&self, key: &str) -> Option<seraphim_win::video::Feed> {
        let film = self.film(self.device_with(key)?.id)?;
        Some(seraphim_win::video::Feed {
            run: film.run(),
            film: Arc::new(Film(film)),
        })
    }
}

/// How what a device shares is doing, for the Show panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sharing {
    /// Its pictures come.
    Comes,
    /// It shares nothing yet, or no more.
    Not,
    /// Nothing has come for a while: the last picture stands still.
    Lost,
}

impl SeraphimApp {
    /// The connected devices that may share, whether they do yet or not.
    pub fn sharers(&self) -> Vec<DeviceView> {
        let devices = self.remote.status().map_or_else(Vec::new, |s| s.devices);
        devices
            .into_iter()
            .filter(|d| d.connected && !d.blocked && d.role == Role::Share)
            .collect()
    }

    /// What a camera or a device is called; none for other media.
    pub fn live_name(&self, source: &str) -> Option<String> {
        if let Some(name) = camera_of(source) {
            return Some(name.to_owned());
        }
        let device = self.remote.device_with(device_of(source)?);
        Some(device.map_or_else(|| self.i18n.t("devices-unknown"), |d| d.name))
    }

    /// How the device that `source` is does; none when it's something else.
    pub fn sharing(&self, source: &str) -> Option<Sharing> {
        let share = self.remote.share(device_of(source)?);
        Some(share.map_or(Sharing::Not, |s| {
            if s.lost {
                Sharing::Lost
            } else {
                Sharing::Comes
            }
        }))
    }

    /// The cameras Windows has and the devices that may share, by name, with their sources.
    pub(super) fn cameras_there(&self) -> Vec<(String, String)> {
        let cameras = seraphim_win::media::camera_names().into_iter();
        let cameras = cameras.map(|name| {
            let source = camera_source(&name);
            (name, source)
        });
        let devices = self.sharers().into_iter();
        cameras
            .chain(devices.map(|d| (d.name, device_source(&d.key))))
            .collect()
    }

    /// Whether another display already has the sound of the device that `source` is: heard
    /// from each, it would echo.
    pub(super) fn heard_elsewhere(&self, gdi: &str, source: &str) -> bool {
        let heard = &self.remote.shares.heard;
        heard.get(source).is_some_and(|at| at != gdi)
    }

    /// Each frame: what devices share starts and ends on the displays that have it, its
    /// preview follows, and each device is told whether it's on one.
    pub(super) fn follow_shares(&mut self, ctx: &Context) {
        let devices = self.remote.status().map_or_else(Vec::new, |s| s.devices);
        let sharing = devices
            .iter()
            .filter_map(|d| Some((d, d.share.as_ref()?)))
            .collect::<Vec<_>>();
        let runs: HashMap<String, u64> = (sharing.iter())
            .map(|(d, s)| (d.key.clone(), s.run))
            .collect();
        // Of the displays that have the same one, the first that isn't muted.
        let mut heard: HashMap<String, String> = HashMap::new();
        let mut muted: HashMap<String, String> = HashMap::new();
        for m in self.monitors().iter().filter(|m| m.mirror_of.is_none()) {
            if let Some(on) = self.video_on(&m.gdi_name)
                && device_of(&on).is_some()
            {
                let id = self.screen_id(&m.gdi_name);
                let silent = id.is_some_and(|id| self.media_set(&id).muted);
                let list = if silent { &mut muted } else { &mut heard };
                list.entry(on).or_insert_with(|| m.gdi_name.clone());
            }
        }
        for (on, gdi) in muted {
            heard.entry(on).or_insert(gdi);
        }
        let live: HashSet<_> = devices
            .iter()
            .filter(|d| heard.contains_key(&device_source(&d.key)))
            .map(|d| d.id)
            .collect();
        self.remote.tell_live(live);
        for (d, s) in &sharing {
            let Some(still) = &s.still else { continue };
            let before = &mut self.remote.shares.stills;
            if before.get(&d.key).map(String::as_str) != Some(still.id()) {
                before.insert(d.key.clone(), still.id().to_owned());
                self.media_workers
                    .shared(ctx, device_source(&d.key), still.clone());
            }
        }
        // One that stopped leaves no picture behind (nor one that was still being decoded).
        self.recent_thumbs
            .retain(|name, _| device_of(name).is_none_or(|key| runs.contains_key(key)));
        self.remote
            .shares
            .stills
            .retain(|key, _| runs.contains_key(key));
        if !sharing.is_empty() {
            ctx.request_repaint_after(LOOK_EVERY);
        }
        let shares = &mut self.remote.shares;
        if shares.runs != runs || shares.heard != heard {
            shares.runs = runs;
            shares.heard = heard;
            self.reopen_patterns(ctx);
        }
    }
}
