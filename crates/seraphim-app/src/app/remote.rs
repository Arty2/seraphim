//! The show on other devices: starts and stops the remote's server (`seraphim-remote`),
//! tells it what the screens show and carries out what devices ask, as `seraphim-cli`'s
//! requests (docs/proposals/remote-control.md).

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use egui::Context;
use seraphim_core::control::Reply;
use seraphim_core::model::{IRect, MonitorKey};
use seraphim_core::remote::Refused;
use seraphim_core::remote::devices::{Device, DeviceId, Devices, Layout, Reached, Role, TokenHash};
use seraphim_core::remote::picture::Picture;
use seraphim_core::remote::pin::Pin;
use seraphim_core::remote::share::{Codec, Format, Sends};
use seraphim_core::remote::state::{
    CueState, MediaKind, MediaState, PatternChoice, Place, ScreenState, SoundButton, State, Tell,
    VERSION,
};
use seraphim_core::remote::videos::{self, Counted, Playing};
use seraphim_core::settings::ScreenResolution;
use seraphim_remote::{DeviceView, Server, ShareView, Stood};
use seraphim_win::live::{Part, Source};

use super::SeraphimApp;

/// What a virtual screen, or a device, shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shows {
    /// A show of its own.
    Own,
    /// A display, by its id in the show.
    Display(String),
    /// A virtual screen that's there, by its id.
    Virtual(String),
}

/// What Devices asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// The server on, or off.
    On(bool),
    NewPin,
    /// Which of the PC's addresses the link and the QR code hold.
    Address(Ipv4Addr),
    Role(DeviceId, Role),
    /// How it puts its screen and its camera together.
    Layout(DeviceId, Layout),
    /// What a device that only mirrors shows.
    Show(DeviceId, Shows),
    Rename(DeviceId, String),
    /// It flashes and beeps, and shows its letter and address.
    Reveal(DeviceId),
    /// Out, and kept out until it's let in again or forgotten.
    Disconnect(DeviceId),
    LetIn(DeviceId),
    Forget(DeviceId),
}

/// The certificate's name in Windows' certificate store and key storage.
const CERTIFICATE: &str = "Seraphim Remote";
/// How long the server tries for its port at the start: an update's old copy holds it
/// until it's gone.
const PORT_TRIES: u32 = 20;
const PORT_TRY_EVERY: Duration = Duration::from_millis(250);
/// How often the PC's addresses are read again while Devices is open.
const ADDRESSES_EVERY: Duration = Duration::from_secs(5);
/// How long after the devices' file couldn't be saved it's tried again.
const SAVE_RETRY: Duration = Duration::from_secs(5);

/// Why it isn't on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Another program has the port.
    Port,
    /// The certificate, Schannel or the system said no; the log has it.
    Other,
}

/// The demo's devices, with no server behind them: nothing listens until Devices is switched
/// off and on again.
struct MadeUp {
    devices: Devices,
    reached: HashMap<DeviceId, Reached>,
    pin: Pin,
    fingerprint: String,
}

impl MadeUp {
    fn new() -> Self {
        use seraphim_core::demo::{
            CONTROLLER, CONTROLLING, FOYER, SHARER, SHARING, WATCHER, WATCHING,
        };
        let foyer = seraphim_core::virtuals::id(FOYER);
        let mut devices = Devices::default();
        let mut reached = HashMap::new();
        for (name, role, screen, at) in [
            (WATCHER, Role::Watch, Some(foyer), WATCHING),
            (SHARER, Role::Share, None, SHARING),
            (CONTROLLER, Role::Control, None, CONTROLLING),
        ] {
            let Some(id) = devices.join(name, TokenHash::of(name), 0, |_| true) else {
                continue;
            };
            reached.insert(id, at);
            if let Some(d) = devices.get_mut(id) {
                d.role = role;
                d.screen = screen;
            }
        }
        Self {
            devices,
            reached,
            pin: Pin::from_random([0; 8]),
            // Made up, as long as a real one.
            fingerprint: "87:C0:9F:4A:E4:B3:16:90:79:0F:F7:A9:DE:3F:D3:DE:\
                          69:FB:CE:67:BF:69:AC:6E:F3:5A:4A:B6:E8:74:A0:1B"
                .to_owned(),
        }
    }

    fn status(&self) -> Status<'_> {
        let view = |(id, d): (DeviceId, &Device)| DeviceView {
            id,
            name: d.name.clone(),
            role: d.role,
            screen: d.screen.clone(),
            mirrors_only: d.mirrors_only,
            portrait: d.portrait,
            blocked: d.is_blocked(),
            connected: !d.is_blocked(),
            last_seen: d.last_seen,
            reached: self.reached.get(&id).copied().filter(|_| !d.is_blocked()),
            key: d.key().to_owned(),
            layout: d.layout,
            share: (d.role == Role::Share && !d.is_blocked()).then_some(ShareView {
                run: 1,
                format: Format {
                    codec: Codec::H264,
                    width: 1920,
                    height: 1080,
                    sound: false,
                },
                sends: Some(Sends::Both),
                lost: false,
                still: None,
            }),
        };
        Status {
            pin: self.pin,
            fingerprint: &self.fingerprint,
            devices: self.devices.iter().map(view).collect(),
            port: seraphim_core::remote::DEFAULT_PORT,
        }
    }

    fn ask(&mut self, ask: Ask) {
        match ask {
            Ask::Role(id, role) => self.devices.set_role(id, role),
            Ask::Layout(id, layout) => {
                if let Some(d) = self.devices.get_mut(id) {
                    d.layout = layout;
                }
            }
            Ask::Rename(id, name) => self.devices.rename(id, &name),
            Ask::Disconnect(id) => self.devices.disconnect(id),
            Ask::LetIn(id) => self.devices.let_in(id, 0),
            Ask::Forget(id) => self.devices.forget(id),
            Ask::NewPin => {
                let mut bytes = [0; 8];
                if seraphim_win::tls::random(&mut bytes).is_ok() {
                    self.pin = Pin::from_random(bytes);
                    // As a new certificate would: another one.
                    let mut pairs: Vec<&str> = self.fingerprint.split(':').collect();
                    pairs.rotate_left(1);
                    self.fingerprint = pairs.join(":");
                }
            }
            Ask::Reveal(_) | Ask::On(_) | Ask::Address(_) | Ask::Show(..) => {}
        }
    }
}

struct Running {
    server: Server,
    tls: Arc<Tls>,
    fingerprint: String,
    /// While a new certificate is made: its fingerprint, or none if it couldn't be.
    renewing: Option<Receiver<Option<String>>>,
}

#[derive(Default)]
enum Step {
    #[default]
    Off,
    Starting(Receiver<Result<Running, Trouble>>),
    On(Box<Running>),
}

/// How a device that's given a screen stands: in landscape, if it doesn't say.
fn at_first(portrait: Option<bool>) -> Stood {
    Stood {
        portrait: portrait.unwrap_or(false),
        first: true,
    }
}

fn connected(devices: &[DeviceView]) -> HashSet<DeviceId> {
    let there = devices.iter().filter(|d| d.connected);
    there.map(|d| d.id).collect()
}

/// The remote, in the app.
#[derive(Default)]
pub struct Remote {
    step: Step,
    /// In the demo, until it's switched off.
    made_up: Option<MadeUp>,
    trouble: Option<Trouble>,
    /// The devices, while the server is off too.
    devices: Devices,
    /// `seraphim.devices.toml` may be saved over.
    writable: bool,
    /// The last save failed: when to try again. A device disconnected since is still in
    /// the file, and would get in after a restart.
    save_again: Option<Instant>,
    /// The port asked for, to start again when Settings changes it.
    port: u32,
    addresses: Vec<Ipv4Addr>,
    addresses_read: Option<Instant>,
    /// The address chosen in Devices, while the PC has it.
    chosen: Option<Ipv4Addr>,
    /// The media's stills, by its name in the recent list.
    stills: HashMap<String, Picture>,
    /// They, or the patterns', changed since the server had them.
    pub(super) stills_changed: bool,
    /// Random, for the videos' ids; another each time the server starts.
    salt: [u8; 16],
    /// Where the videos play on the virtual screens with a show of their own, by the
    /// screens' ids: nothing on the PC plays them.
    counted: HashMap<String, Counted>,
    /// The displays' live pictures being sent.
    lives: super::live::Lives,
    /// What the devices that share are at ([`super::shares`]).
    pub(super) shares: super::shares::Shares,
    /// And their small ones, for the layout on devices in control.
    thumbs: super::thumbs::Thumbs,
    /// Those given an empty screen for want of a display for the audience: it duplicates the
    /// first there is.
    waiting: HashSet<DeviceId>,
    /// How those stand whose screen others show too: it's turned once they're alone with it.
    sharing: HashMap<DeviceId, Stood>,
}

/// What Devices shows of a server that's on.
pub struct Status<'a> {
    pub pin: Pin,
    pub fingerprint: &'a str,
    pub devices: Vec<DeviceView>,
    pub port: u16,
}

/// Windows' TLS, for the server.
struct Tls(seraphim_win::tls::Acceptor);

impl seraphim_remote::Secure for Tls {
    fn accept(&self, socket: TcpStream) -> std::io::Result<Box<dyn seraphim_remote::Connection>> {
        Ok(Box::new(self.0.accept(socket)?))
    }
}

/// The PC's name on the local network, as its own mDNS answers to it.
fn local_name() -> Option<String> {
    let name = std::env::var("COMPUTERNAME").ok()?.to_lowercase();
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '-';
    (!name.is_empty() && name.chars().all(fits)).then(|| format!("{name}.local"))
}

/// The names the certificate is for, besides the PC's addresses.
fn certificate_names() -> Vec<String> {
    let mut names: Vec<String> = local_name().into_iter().collect();
    names.push("localhost".into());
    names
}

/// Makes another certificate, on a thread of its own, as that takes a moment.
fn renew(tls: Arc<Tls>, ctx: &Context) -> Option<Receiver<Option<String>>> {
    let (tx, rx) = channel();
    let wake = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("remote-certificate".into())
        .spawn(move || {
            let addresses = seraphim_win::network::local_addresses();
            let made = tls.0.renew(CERTIFICATE, &certificate_names(), &addresses);
            let made = made.map_err(|e| {
                tracing::error!(error = %e, "remote: no new certificate");
            });
            let _ = tx.send(made.ok().map(|()| tls.0.fingerprint()));
            wake.request_repaint();
        });
    spawned
        .map_err(|e| tracing::error!(error = %e, "remote: no thread for a certificate"))
        .ok()
        .map(|_| rx)
}

/// Starts the server: on a thread of its own, as making the certificate takes a moment.
fn start(mut config: seraphim_remote::Config) -> Result<Running, Trouble> {
    let addresses = seraphim_win::network::local_addresses();
    let tls = seraphim_win::tls::Acceptor::new(CERTIFICATE, &certificate_names(), &addresses)
        .map_err(|e| {
            tracing::error!(error = %e, "remote: no certificate");
            Trouble::Other
        })?;
    let fingerprint = tls.fingerprint();
    let tls = Arc::new(Tls(tls));
    config.secure = Some(Arc::<Tls>::clone(&tls));
    match Server::start(config) {
        Ok(server) => Ok(Running {
            server,
            tls,
            fingerprint,
            renewing: None,
        }),
        Err(e) => {
            tracing::error!(error = %e, "remote: not started");
            Err(match e.kind() {
                std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => {
                    Trouble::Port
                }
                _ => Trouble::Other,
            })
        }
    }
}

/// Waits for the port to be free, a few seconds at most.
fn wait_for_port(port: u16) {
    for _ in 0..PORT_TRIES {
        match std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                std::thread::sleep(PORT_TRY_EVERY);
            }
            _ => return,
        }
    }
}

impl Remote {
    pub(super) fn keep_still(&mut self, name: &str, still: Picture) {
        self.stills.insert(name.to_owned(), still);
        self.stills_changed = true;
    }

    pub(super) fn displays_changed(&mut self) {
        self.lives.displays_changed();
        self.thumbs.displays_changed();
    }

    /// Virtual screen `id` was turned here: it stays so until a device that shows it is turned.
    pub(super) fn forget_turns(&mut self, id: &str) {
        let devices = self.status().map_or_else(Vec::new, |s| s.devices);
        for d in devices.iter().filter(|d| d.screen.as_deref() == Some(id)) {
            self.sharing.remove(&d.id);
        }
    }

    /// Takes the virtual screens that are `gone` from the devices that had them, there or
    /// not: the next with the letter isn't for them.
    pub(super) fn forget_screens(&mut self, gone: impl Fn(&str) -> bool) {
        let had = |s: &Option<String>| {
            let s = s.as_deref();
            s.is_some_and(|s| seraphim_core::remote::is_virtual(s) && gone(s))
        };
        if let Some(status) = self.status() {
            for d in status.devices.iter().filter(|d| had(&d.screen)) {
                self.set_screen(d.id, None);
            }
            return;
        }
        let ids: Vec<DeviceId> = (self.devices.iter())
            .filter(|(_, d)| had(&d.screen))
            .map(|(id, _)| id)
            .collect();
        for id in &ids {
            if let Some(d) = self.devices.get_mut(*id) {
                d.screen = None;
            }
        }
        if !ids.is_empty() {
            self.save_again = Some(Instant::now());
        }
    }

    /// Gives device `id` a screen, or none.
    fn set_screen(&mut self, id: DeviceId, screen: Option<String>) {
        if let Some(m) = &mut self.made_up {
            if let Some(d) = m.devices.get_mut(id) {
                d.screen = screen;
            }
        } else if let Step::On(r) = &self.step {
            r.server.set_screen(id, screen);
        }
    }

    /// What device `id` shares, for one player.
    pub(super) fn film(&self, id: DeviceId) -> Option<seraphim_remote::Film> {
        match &self.step {
            Step::On(r) => r.server.film(id),
            _ => None,
        }
    }

    /// The devices whose picture a display has.
    pub(super) fn tell_live(&self, live: HashSet<DeviceId>) {
        if let Step::On(r) = &self.step {
            r.server.set_live_shares(live);
        }
    }

    pub(super) fn drop_still(&mut self, name: &str) {
        self.stills_changed |= self.stills.remove(name).is_some();
    }

    /// The id of media `name`'s still, once it's made.
    fn still_of(&self, name: &str) -> Option<String> {
        self.stills.get(name).map(|p| p.id().to_owned())
    }

    /// What devices call the video file `name`; none for anything else.
    fn video_id(&self, name: &str) -> Option<String> {
        (media_kind(name) == MediaKind::Video && SeraphimApp::media_name_ok(name))
            .then(|| videos::id(&self.salt, name))
    }

    /// Switched on (listening, or about to).
    pub fn is_on(&self) -> bool {
        self.made_up.is_some() || !matches!(self.step, Step::Off)
    }

    /// Whether any device is connected now.
    pub fn has_connected(&self) -> bool {
        self.status()
            .is_some_and(|s| s.devices.iter().any(|d| d.connected && !d.blocked))
    }

    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble
    }

    /// The demo's Devices, as if its port was taken.
    pub fn make_up_trouble(&mut self) {
        self.trouble = Some(Trouble::Port);
    }

    /// The demo's devices, in the place of real ones; `port` as Settings has it.
    pub fn make_up(&mut self, port: u32) {
        self.port = port;
        self.made_up = Some(MadeUp::new());
    }

    /// The server's own, once it listens.
    pub fn status(&self) -> Option<Status<'_>> {
        if let Some(m) = &self.made_up {
            return Some(m.status());
        }
        let Step::On(r) = &self.step else {
            return None;
        };
        Some(Status {
            pin: r.server.pin(),
            fingerprint: &r.fingerprint,
            devices: r.server.devices(),
            port: r.server.port(),
        })
    }

    /// The PC's addresses, the likeliest first.
    pub fn addresses(&self) -> &[Ipv4Addr] {
        &self.addresses
    }

    /// The address the link holds.
    pub fn address(&self) -> Option<Ipv4Addr> {
        self.chosen
            .filter(|c| self.addresses.contains(c))
            .or_else(|| self.addresses.first().copied())
    }

    /// How many devices joined and how many are connected, for the debug report.
    pub fn counts(&self) -> (usize, usize) {
        let connected = match &self.step {
            Step::On(r) => r.server.devices().iter().filter(|d| d.connected).count(),
            _ => 0,
        };
        (self.devices.iter().count(), connected)
    }
}

impl SeraphimApp {
    /// Reads the devices that joined and starts the server if Settings → Remote says so.
    pub(super) fn start_remote(&mut self, ctx: &Context) {
        let loaded = Devices::load(&self.startup.dirs.devices_file());
        self.remote.devices = loaded.devices;
        self.remote.writable = loaded.writable;
        if !loaded.writable {
            tracing::warn!("remote: the devices' file can't be read; it's left as it is");
        }
        // At Start may say otherwise than how it was left: Last State goes by how it is now.
        self.settings.remote.on = self.settings.remote.starts();
        if self.settings.remote.on {
            self.remote_on(ctx);
        }
    }

    fn remote_on(&mut self, ctx: &Context) {
        if self.remote.is_on() {
            return;
        }
        let port = self.settings.remote.port;
        self.remote.port = port;
        self.remote.trouble = None;
        let wake = ctx.clone();
        let config = seraphim_remote::Config {
            port: u16::try_from(port).unwrap_or(seraphim_core::remote::DEFAULT_PORT),
            local_only: false,
            secure: None,
            random: Box::new(seraphim_win::tls::random),
            devices: self.remote.devices.clone(),
            words: seraphim_remote::WORDS
                .iter()
                .map(|id| ((*id).to_owned(), self.i18n.t(id)))
                .collect(),
            network: Box::new(|at| {
                seraphim_win::network::at(at).map(|n| seraphim_remote::Network {
                    name: n.name,
                    wifi: n.wifi,
                    speed: n.speed,
                })
            }),
            wake: Box::new(move || wake.request_repaint()),
        };
        let (tx, rx) = channel();
        let wake = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("remote-start".into())
            .spawn(move || {
                wait_for_port(config.port);
                // Switched off meanwhile: the server stops as it's dropped here.
                let _ = tx.send(start(config));
                wake.request_repaint();
            });
        match spawned {
            Ok(_) => self.remote.step = Step::Starting(rx),
            Err(e) => {
                tracing::error!(error = %e, "remote: no thread to start it");
                self.remote.trouble = Some(Trouble::Other);
            }
        }
    }

    /// The server stops; every device is cut off, and comes back by itself with the next one.
    pub(super) fn stop_remote(&mut self) {
        // A save that failed is tried once more now, as Seraphim may be quitting.
        self.remote.save_again = self.remote.save_again.map(|_| Instant::now());
        self.save_devices();
        self.remote.step = Step::Off;
        self.remote.made_up = None;
    }

    /// One frame's part: a server that's started, what devices ask, and what they see.
    pub(super) fn remote_tick(&mut self, ctx: &Context) {
        if let Step::Starting(rx) = &self.remote.step {
            match rx.try_recv() {
                Ok(Ok(r)) => {
                    if let Err(e) = seraphim_win::tls::random(&mut self.remote.salt) {
                        tracing::warn!(error = %e, "remote: no random numbers for the videos' ids");
                    }
                    self.remote.step = Step::On(Box::new(r));
                    self.remote.stills_changed = true;
                }
                Ok(Err(why)) => {
                    self.remote.step = Step::Off;
                    self.remote.trouble = Some(why);
                }
                Err(TryRecvError::Disconnected) => {
                    self.remote.step = Step::Off;
                    self.remote.trouble = Some(Trouble::Other);
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Step::On(r) = &mut self.remote.step
            && let Some(rx) = &r.renewing
        {
            match rx.try_recv() {
                Ok(made) => {
                    r.renewing = None;
                    if let Some(print) = made {
                        r.fingerprint = print;
                        r.server.cut_off();
                    }
                }
                Err(TryRecvError::Disconnected) => r.renewing = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.devices_open {
            self.remote_seen(ctx);
        }
        // Another port in Settings: on again there (a failed one is tried again too).
        if self.settings.remote.port != self.remote.port
            && (self.remote.is_on() || self.remote.trouble.is_some())
        {
            self.stop_remote();
            self.remote_on(ctx);
        }
        // As seraphim-cli's requests: not before the displays are known.
        if matches!(self.displays, super::Displays::Reading) {
            return;
        }
        self.give_screens();
        self.save_devices();
        if let Some(at) = self.remote.save_again {
            ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
        }
        // With the server off too, so a video paused meanwhile keeps its place.
        self.count_videos(ctx);
        let Step::On(r) = &self.remote.step else {
            self.remote.lives = super::live::Lives::default();
            self.remote.thumbs = super::thumbs::Thumbs::default();
            return;
        };
        for ask in r.server.asks() {
            tracing::info!(
                command = crate::freeze::command_name(&ask.request),
                "remote: request"
            );
            // The server went by the state it had: a screen may have been closed to devices since.
            let reply = if self.remote_state().is_shut_to(&ask.request) {
                Reply::failed(Refused::Shut.to_string())
            } else {
                self.control_from_device(ctx, ask.request.clone())
            };
            ask.answer(reply);
        }
        // What they asked for may have changed what plays.
        self.count_videos(ctx);
        let state = self.remote_state();
        if let Step::On(r) = &self.remote.step {
            // Before the state that names them.
            if std::mem::take(&mut self.remote.stills_changed) {
                let media = self.remote.stills.values();
                r.server
                    .set_pictures(media.chain(self.folders.stills.values()).cloned());
            }
            r.server.set_videos(self.remote_videos());
            let sources = self.live_sources(&state);
            r.server.publish(state);
            if self.remote.lives.tick(&r.server, &sources) {
                ctx.request_repaint_after(super::live::LINGER);
            }
            if self.remote.thumbs.tick(&r.server, &sources) {
                ctx.request_repaint_after(seraphim_remote::THUMBS_WANTED_FOR);
            }
        }
    }

    /// Saves the devices when they changed, or when the last save failed.
    fn save_devices(&mut self) {
        let changed = match &self.remote.step {
            Step::On(r) => r.server.unsaved_devices(),
            _ => None,
        };
        if let Some(devices) = changed {
            self.remote.devices = devices;
        } else if self.remote.save_again.is_none_or(|at| Instant::now() < at) {
            return;
        }
        self.remote.save_again = None;
        // Handed over to an update: the file is the new copy's now.
        if !self.remote.writable || self.is_demo() || self.handed_over {
            return;
        }
        let saved = self
            .remote
            .devices
            .to_toml()
            .map_err(std::io::Error::other)
            .and_then(|text| {
                seraphim_core::settings::write_atomic(
                    &self.startup.dirs.devices_file(),
                    text.as_bytes(),
                )
            });
        if let Err(e) = saved {
            tracing::error!(error = %e, "saving seraphim.devices.toml");
            self.remote.save_again = Some(Instant::now() + SAVE_RETRY);
        }
    }

    /// A virtual screen that duplicates the half of a joined pair the audience no longer
    /// sees goes over to the other half, which it does: it shows the pair either way.
    fn follow_seen_halves(&mut self) {
        let moves = self.show.virtual_screens.iter().filter_map(|v| {
            let id = v
                .follows
                .as_deref()
                .filter(|id| !self.show.is_audience(id))?;
            let half = self.followed_as(id);
            self.show.is_audience(&half).then_some((v.number, half))
        });
        for (n, half) in moves.collect::<Vec<_>>() {
            self.edit_virtual(super::virtuals::Edit::Follow(n, Some(half)));
        }
    }

    /// Gives each device that only mirrors a virtual screen of its own as it connects.
    fn give_screens(&mut self) {
        self.follow_seen_halves();
        // The show's file may have been deleted, or changed, while Seraphim was closed.
        let show = &self.show;
        self.remote
            .forget_screens(|id| show.virtual_screen(id).is_none());
        let Some(devices) = self.remote.status().map(|s| s.devices) else {
            return;
        };
        let mirrors = |d: &DeviceView| d.connected && !d.blocked && d.role == Role::Watch;
        if !devices.iter().any(mirrors) {
            return;
        }
        // What a device sees at first.
        let displays = self.monitors().iter().filter(|m| m.mirror_of.is_none());
        let display = displays
            .map(|m| m.key.id())
            .find(|id| self.show.is_audience(id));
        if let Some(display) = &display {
            let waiting = std::mem::take(&mut self.remote.waiting);
            let waiting: Vec<u32> = devices
                .iter()
                .filter(|d| waiting.contains(&d.id))
                .filter_map(|d| self.show.virtual_screen(d.screen.as_deref()?))
                .filter(|v| v.follows.is_none() && self.show.is_untouched(v))
                .map(|v| v.number)
                .collect();
            for n in waiting {
                self.edit_virtual(super::virtuals::Edit::Follow(n, Some(display.clone())));
            }
        }
        // By device: the screens change as they're given.
        let mut has: Vec<(DeviceId, Option<String>)> =
            devices.iter().map(|d| (d.id, d.screen.clone())).collect();
        let there = connected(&devices);
        for (i, d) in devices.iter().enumerate().filter(|(_, d)| mirrors(d)) {
            let others = has.iter().filter(|(id, _)| *id != d.id);
            let kept: Vec<String> = others.filter_map(|(_, s)| s.clone()).collect();
            let mut screen =
                self.show
                    .screen_for_device(d.screen.as_deref(), &kept, display.as_deref());
            if screen.is_none() && d.mirrors_only {
                // Not left without a screen: an empty one until there's a display.
                screen = self.show.add_virtual_of(None);
                self.remote.waiting.insert(d.id);
            }
            if screen != d.screen {
                self.demo_redraw = true;
                self.remote.set_screen(d.id, screen.clone());
                has[i].1 = screen;
                self.stand_as(&has, &there, d.id, at_first(d.portrait));
            }
        }
        // Those that were turned since.
        let stood = match &self.remote.step {
            Step::On(r) => r.server.stood(),
            _ => return,
        };
        let mut news = std::mem::take(&mut self.remote.sharing);
        for (id, Stood { portrait, first }) in stood {
            // Turned before too, it isn't the first time.
            let first = first && news.get(&id).is_none_or(|was| was.first);
            news.insert(id, Stood { portrait, first });
        }
        for (id, stood) in news {
            self.stand_as(&has, &there, id, stood);
        }
    }

    /// Turns the virtual screen of device `id` as that `stood`, unless others show it too:
    /// `has` is who has which, and `there` who's connected.
    fn stand_as(
        &mut self,
        has: &[(DeviceId, Option<String>)],
        there: &HashSet<DeviceId>,
        id: DeviceId,
        stood: Stood,
    ) {
        let its = has.iter().find(|(i, _)| *i == id);
        self.remote.sharing.remove(&id);
        let Some(screen) = its.and_then(|(_, s)| s.as_ref()) else {
            return;
        };
        let shared = has
            .iter()
            .any(|(i, s)| *i != id && s.as_ref() == Some(screen) && there.contains(i));
        if shared {
            self.remote.sharing.insert(id, stood);
        } else if self.show.stand(screen, stood.portrait, stood.first) {
            self.demo_redraw = true;
        }
    }

    /// Device `id` shows `what` from now on.
    fn device_shows(&mut self, id: DeviceId, what: &Shows) {
        self.demo_redraw = true;
        let screen = match what {
            Shows::Virtual(screen) => Some(screen.clone()),
            Shows::Own => self.show.add_virtual_of(None),
            // With no room for one more, the display itself.
            Shows::Display(display) => {
                (self.show.add_virtual_of(Some(display))).or_else(|| Some(display.clone()))
            }
        };
        if screen.is_some() {
            self.remote.waiting.remove(&id);
            self.leave_screen(id);
            self.remote.set_screen(id, screen);
            let devices = self.remote.status().map_or_else(Vec::new, |s| s.devices);
            let portrait = devices.iter().find(|d| d.id == id).and_then(|d| d.portrait);
            let there = connected(&devices);
            let has: Vec<_> = devices.into_iter().map(|d| (d.id, d.screen)).collect();
            self.stand_as(&has, &there, id, at_first(portrait));
        }
    }

    /// Device `id` leaves its screen: its virtual screen goes too, unless it was set up.
    fn leave_screen(&mut self, id: DeviceId) {
        let devices = self.remote.status().map_or_else(Vec::new, |s| s.devices);
        let Some(screen) = devices
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| d.screen.clone())
        else {
            return;
        };
        let shared = devices
            .iter()
            .any(|d| d.id != id && d.screen.as_ref() == Some(&screen));
        let untouched = (self.show.virtual_screen(&screen))
            .filter(|v| !shared && self.show.is_untouched(v))
            .map(|v| v.number);
        if let Some(n) = untouched {
            self.edit_virtual(super::virtuals::Edit::Remove(n));
        }
    }

    /// The show as devices are told of it.
    fn remote_state(&self) -> State {
        use seraphim_core::sounds::{ANNOUNCEMENT, BELLS, DING, slots};
        let mut screens: Vec<ScreenState> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| {
                let id = m.key.id();
                let mut s = ScreenState::new(
                    id.clone(),
                    m.number.to_string(),
                    crate::specs::title(m),
                    (m.rect.w.unsigned_abs(), m.rect.h.unsigned_abs()),
                    &self.show.screen(&id),
                    &Told { app: self, id: &id },
                );
                s.at = Some((m.rect.x, m.rect.y));
                s.audience = self.show.is_audience(&id);
                s.blackout = self.is_blacked_out(&m.gdi_name);
                s.open = self.show.is_open_to_devices(&id);
                s.desktop = self.desktop_id(&s);
                s
            })
            .collect();
        for (v, m) in self.virtual_monitors(&[]) {
            let id = v.id();
            let source = self.show.source(&id);
            let mut s = ScreenState::new(
                id.clone(),
                id.clone(),
                crate::specs::title(&m),
                (m.rect.w.unsigned_abs(), m.rect.h.unsigned_abs()),
                &self.show.screen(source),
                &Told {
                    app: self,
                    id: source,
                },
            );
            s.copy_of = self.followed_size(v);
            s.fit = v.fit;
            s.turned_deg = u32::from(v.rotation.degrees());
            s.audience = self.show.is_audience(source);
            s.blackout = self.virtual_black(v);
            s.open = self.show.is_open_to_devices(&id);
            s.desktop = self.desktop_id(&s);
            screens.push(s);
        }
        let playing = self.sound_playing();
        let sounds = slots(&self.folders.sound_files)
            .iter()
            .enumerate()
            .map(|(i, file)| SoundButton {
                number: i + 1,
                icon: match i {
                    DING => "ding",
                    BELLS => "bells",
                    ANNOUNCEMENT => "announcement",
                    _ if file
                        .as_deref()
                        .is_some_and(seraphim_core::playlist::is_playlist) =>
                    {
                        "playlist"
                    }
                    _ => "sound",
                }
                .into(),
                filled: file.is_some(),
                playing: playing == Some(i),
                looping: self.settings.sounds.looping(i),
            })
            .collect();
        let cues = &self.settings.sounds;
        State {
            version: VERSION,
            utc_offset_secs: seraphim_win::os::utc_offset(now_ms() / 1000),
            preview_on: self.settings.ui.show_preview,
            sync: self.settings.ui.sync_screens,
            panic: self.panic_on(),
            cues: CueState {
                heads_up: cues.chime_at_warning,
                times_up: cues.bells_at_zero,
                fade_out: cues.fade_at_zero,
            },
            screens,
            places: self.remote_places(),
            patterns: self.remote_patterns(),
            sounds,
            music: self.music_playing(),
            volume: self.volume_told(),
            colors: seraphim_core::remote::state::Colors {
                accent: rgb_text(crate::theme::accent()),
                next: rgb_text(crate::theme::preview()),
                live: rgb_text(crate::theme::live()),
            },
        }
    }

    /// The Media section's places.
    fn remote_places(&self) -> Vec<Option<Place>> {
        let place = |name: &str| {
            let kind = media_kind(name);
            Place {
                kind,
                name: match kind {
                    // Its address could hold a key.
                    MediaKind::Link => String::new(),
                    MediaKind::Camera => self.live_name(name).unwrap_or_default(),
                    MediaKind::Picture | MediaKind::Video => std::path::Path::new(name)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                },
                picture: self.remote.still_of(name),
            }
        };
        let slots = self.settings.test_pattern.slots();
        slots.iter().map(|s| s.map(place)).collect()
    }

    fn remote_patterns(&self) -> Vec<PatternChoice> {
        use seraphim_core::patterns::Pattern;
        Pattern::ALL
            .into_iter()
            .chain(
                self.folders
                    .extra_patterns()
                    .into_iter()
                    .map(Pattern::Extra),
            )
            .map(|p| PatternChoice {
                name: p.name().into_owned(),
                label: self.folders.extra_label(p),
                picture: self.pattern_still(p),
            })
            .collect()
    }

    fn pattern_still(&self, p: seraphim_core::patterns::Pattern) -> Option<String> {
        self.folders.stills.get(&p).map(|s| s.id().to_owned())
    }

    /// While the remote is on, the media any screen has, for its still.
    pub(super) fn remote_media(&self) -> impl Iterator<Item = &str> {
        let on = self.remote.is_on();
        self.show
            .screens
            .iter()
            .filter(move |(_, s)| on && (s.media.is_some() || s.on_air.media.is_some()))
            .map(|(id, _)| self.media_set(id).name)
            .filter(|n| Self::media_name_ok(n) && media_kind(n) != MediaKind::Camera)
    }

    /// What devices call the desktop that screen `s` shows, while the audience sees it and
    /// nothing covers it.
    fn desktop_id(&self, s: &ScreenState) -> Option<String> {
        // The demo's displays aren't there; what is, is the PC's own.
        if self.is_demo() || !s.audience || !s.shows_desktop() {
            return None;
        }
        let source = self.live_source(&s.id)?;
        // Each size is a film of its own, and each set of displays; screens that share both
        // share it.
        let size = match source.most {
            ScreenResolution::P720 => "",
            ScreenResolution::P1080 => " 1080p",
        };
        let of = |p: &Part| {
            let m = self.monitors().iter().find(|m| m.gdi_name == p.gdi_name)?;
            Some(m.key.id())
        };
        let parts: Vec<String> = source.parts.iter().filter_map(of).collect();
        let what = format!("desktop {}{size}", parts.join(" + "));
        // A half alone isn't that display alone.
        let what = match source.parts.as_slice() {
            [p] if (p.at.w.unsigned_abs(), p.at.h.unsigned_abs()) != source.size => {
                format!("{what} of {:?} in {:?}", p.at, source.size)
            }
            _ => what,
        };
        Some(videos::id(&self.remote.salt, &what))
    }

    /// The displays whose desktops screen `id` shows: its own, or the one a virtual screen
    /// duplicates, with the one that's joined to. A joined one the audience doesn't see, or
    /// that's black, is left out.
    fn live_source(&self, id: &str) -> Option<Source> {
        let source = self.show.source(id);
        let m = self.monitors().iter().find(|m| m.key.id() == source)?;
        let most = self.sent_at(id);
        let span = (self.span_of(&m.key)).filter(|_| seraphim_core::remote::is_virtual(id));
        let Some(span) = span else {
            let (w, h) = (m.rect.w, m.rect.h);
            return Some(Source {
                parts: vec![Part {
                    gdi_name: m.gdi_name.clone(),
                    rect: m.rect,
                    at: IRect::new(0, 0, w, h),
                }],
                size: (w.unsigned_abs(), h.unsigned_abs()),
                most,
            });
        };
        let carried = seraphim_core::join::join_of(&self.joins, &m.key).is_some_and(|j| j.desktop);
        let part = |(key, at): (MonitorKey, IRect)| {
            let o = self.monitors().iter().find(|o| o.key == key)?;
            let seen = self.show.is_audience(&key.id()) && !self.is_blacked_out(&o.gdi_name);
            (key == m.key || seen).then(|| Part {
                gdi_name: o.gdi_name.clone(),
                rect: o.rect,
                at,
            })
        };
        let places = span.desktop_places(carried);
        Some(Source {
            parts: places.into_iter().filter_map(part).collect(),
            size: (span.width, span.height),
            most,
        })
    }

    /// How large the desktop is sent for screen `id`: a virtual one's resolution.
    fn sent_at(&self, id: &str) -> ScreenResolution {
        self.show
            .virtual_screen(id)
            .map_or(ScreenResolution::P720, |v| v.resolution())
    }

    /// The displays whose desktops `state` says devices may have.
    fn live_sources(&self, state: &State) -> HashMap<String, Source> {
        let told = state.screens.iter();
        told.filter_map(|s| Some((s.desktop.clone()?, self.live_source(&s.id)?)))
            .collect()
    }

    /// Whether what screen `id` shows plays: not a display's that isn't connected.
    fn plays_media(&self, id: &str) -> bool {
        self.timer_screens().iter().any(|(_, s)| s == id)
    }

    /// The files of the videos the screens show, for the devices that play them.
    fn remote_videos(&self) -> HashMap<String, std::path::PathBuf> {
        self.timer_screens()
            .into_iter()
            .filter_map(|(_, id)| {
                let live = self.show.screen(&id).live();
                let name = live
                    .media
                    .as_ref()
                    .map(|_| self.told_media(&id, &live, true).0)?;
                Some((self.remote.video_id(name)?, self.media_path(name)))
            })
            .collect()
    }

    /// Goes on counting where the virtual screens' own videos are.
    fn count_videos(&mut self, ctx: &Context) {
        let now = now_ms();
        let shown: Vec<(String, String, String, Playing)> = self
            .own_virtuals()
            .filter_map(|(gdi, id)| {
                let live = self.show.screen(&id).live();
                live.media.as_ref()?;
                let (name, set) = self.told_media(&id, &live, true);
                let length = self.sound_lengths.get(&self.length_path(name)).copied();
                let how = Playing {
                    paused: set.paused,
                    looping: set.looping,
                    length_ms: length
                        .flatten()
                        .and_then(|l| u64::try_from(l.as_millis()).ok()),
                };
                (media_kind(name) == MediaKind::Video).then(|| (gdi, id, name.to_owned(), how))
            })
            .collect();
        // Read again each time it starts: a file replaced under the same name may be longer
        // or shorter. The length known until then holds meanwhile.
        let unread = shown
            .iter()
            .filter_map(|(_, id, name, how)| {
                let path = self.length_path(name);
                let starts = Counted::starts(self.remote.counted.get(id), name, *how);
                let unknown = !self.sound_lengths.contains_key(&path);
                ((starts || unknown) && !self.sound_lengths_asked.contains(&path)).then_some(path)
            })
            .collect();
        self.read_lengths(ctx, unread);
        let mut before = std::mem::take(&mut self.remote.counted);
        let mut ended = Vec::new();
        self.remote.counted = shown
            .into_iter()
            .map(|(gdi, id, name, how)| {
                let c = Counted::follow(before.remove(&id), &name, how, now);
                match c.left_ms(now) {
                    Some(0) => ended.push(gdi),
                    Some(left) => ctx.request_repaint_after(Duration::from_millis(left)),
                    None => {}
                }
                (id, c)
            })
            .collect();
        // As on a display: shown as paused, so Play starts it over.
        for gdi in ended {
            self.note_paused(&gdi, true);
        }
    }

    /// Media `name`'s file, as `sound_lengths` has it.
    fn length_path(&self, name: &str) -> String {
        self.media_path(name).to_string_lossy().into_owned()
    }

    /// Sends the video on virtual screen `id` to `at_ms`; whether one plays there.
    pub(super) fn seek_counted(&mut self, id: &str, at_ms: u32) -> bool {
        let c = self.remote.counted.get_mut(id);
        c.map(|c| c.seek(at_ms.into(), now_ms())).is_some()
    }

    /// The media screen `id` has (`on_air`: shows, `s` being what's live), and its name in
    /// the recent list.
    fn told_media<'a>(
        &'a self,
        id: &str,
        s: &'a seraphim_core::show::Screen,
        on_air: bool,
    ) -> (&'a str, super::screen_media::MediaSet<'a>) {
        let set = if on_air {
            self.shown_set(id, s)
        } else {
            self.media_set(id)
        };
        // Its picture is still being decoded: named all the same.
        let name = match set.name {
            "" => self.media_set(id).name,
            n => n,
        };
        (name, set)
    }

    /// The PC's addresses read again, while Devices is open: it may have joined another
    /// network.
    fn remote_seen(&mut self, ctx: &Context) {
        let r = &mut self.remote;
        if r.addresses_read
            .is_none_or(|t| t.elapsed() >= ADDRESSES_EVERY)
        {
            r.addresses = if self.startup.demo.is_some() {
                vec![Ipv4Addr::new(192, 168, 1, 20)]
            } else {
                seraphim_win::network::local_addresses()
            };
            r.addresses_read = Some(Instant::now());
        }
        ctx.request_repaint_after(ADDRESSES_EVERY);
    }

    pub(super) fn remote_ask(&mut self, ctx: &Context, ask: Ask) {
        match ask {
            Ask::On(on) => {
                self.settings.remote.on = on;
                if on {
                    self.remote_on(ctx);
                } else {
                    self.stop_remote();
                    self.remote.trouble = None;
                }
                return;
            }
            Ask::Show(id, what) => {
                self.device_shows(id, &what);
                return;
            }
            Ask::Address(a) => {
                self.remote.chosen = Some(a);
                return;
            }
            _ => {}
        }
        if let Ask::Role(id, Role::Control | Role::Share) | Ask::Disconnect(id) | Ask::Forget(id) =
            &ask
        {
            self.leave_screen(*id);
        }
        if let Some(m) = &mut self.remote.made_up {
            m.ask(ask);
            return;
        }
        let Step::On(r) = &mut self.remote.step else {
            return;
        };
        let server = &r.server;
        match ask {
            // With a new certificate; not again while one is being made.
            Ask::NewPin if r.renewing.is_none() => match server.new_pin() {
                Ok(()) => r.renewing = renew(Arc::clone(&r.tls), ctx),
                Err(e) => tracing::error!(error = %e, "remote: no new PIN"),
            },
            Ask::NewPin => {}
            Ask::Role(id, role) => server.set_role(id, role),
            Ask::Layout(id, layout) => server.set_layout(id, layout),
            // Done above.
            Ask::Show(..) => {}
            Ask::Rename(id, name) => server.rename(id, &name),
            Ask::Reveal(id) => server.flash(id),
            Ask::Disconnect(id) => server.disconnect(id),
            Ask::LetIn(id) => server.let_in(id),
            Ask::Forget(id) => server.forget(id),
            Ask::On(_) | Ask::Address(_) => {}
        }
    }
}

fn rgb_text(c: egui::Color32) -> String {
    seraphim_core::settings::Rgb([c.r(), c.g(), c.b()]).to_string()
}

/// Milliseconds since 1970.
pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// What kind of media the recent list's `name` is.
fn media_kind(name: &str) -> MediaKind {
    if seraphim_core::video::is_live(name) {
        MediaKind::Camera
    } else if seraphim_core::video::is_stream(name) {
        MediaKind::Link
    } else if seraphim_core::video::is_video(name) {
        MediaKind::Video
    } else {
        MediaKind::Picture
    }
}

/// What the app tells devices of the media and patterns on screen `id`.
struct Told<'a> {
    app: &'a SeraphimApp,
    id: &'a str,
}

impl Tell for Told<'_> {
    fn media(&self, s: &seraphim_core::show::Screen, on_air: bool) -> MediaState {
        let (name, set) = self.app.told_media(self.id, s, on_air);
        let decoded = set.picture.filter(|p| p.name == name);
        let tp = &self.app.settings.test_pattern;
        MediaState {
            kind: media_kind(name),
            picture: self.app.remote.still_of(name),
            // Only one that plays: a virtual screen may follow a display that's away.
            video: (on_air && self.app.plays_media(self.id))
                .then(|| self.app.remote.video_id(name))
                .flatten(),
            size: self
                .app
                .recent_size(name)
                .or_else(|| decoded.map(|p| (p.width, p.height))),
            fit: set.look.fit,
            size_pct: set.look.scale_pct,
            offset: set.look.offset,
            rotation_deg: set.look.rotation_deg,
            flip: set.look.flip,
            place: tp.slot_of(name).map(|i| i + 1),
            paused: set.paused,
            looping: set.looping,
            muted: set.muted,
            volume_pct: set.volume_pct,
            // What waits in Next isn't playing, whatever the screen plays meanwhile.
            played: (on_air || !s.staged.media)
                .then(|| match self.app.remote.counted.get(self.id) {
                    Some(c) => Some(c.played()),
                    None => self.app.played(self.id, set.paused),
                })
                .flatten(),
        }
    }

    fn pattern(&self, p: seraphim_core::patterns::Pattern) -> Option<String> {
        self.app.pattern_still(p)
    }
}
