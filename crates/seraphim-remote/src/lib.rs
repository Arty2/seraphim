//! The remote's server: Seraphim's show on a phone, tablet or TV on the local network.
//!
//! A page, a stream of the show's state, and requests from the devices the PC lets
//! control it (docs/proposals/remote-control.md). Plain `std` sockets, a thread for each
//! connection; TLS comes from whoever starts it ([`Secure`]: Windows' own, in
//! `seraphim-win`), so all of it runs and is tested on any system.
//!
//! The app owns the show. It hands over a [`State`] when something changed
//! ([`Server::publish`]) and carries out what comes back ([`Server::asks`]); nothing here
//! waits for the UI thread except the device that asked.

mod http;
mod live;
mod serve;
mod share;
mod thumbs;
mod video;
mod words;

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use seraphim_core::control::{Reply, Request};
use seraphim_core::remote::devices::{DeviceId, Devices, Layout, Reached, Role};
use seraphim_core::remote::live::Piece;
use seraphim_core::remote::picture::Picture;
use seraphim_core::remote::pin::{Attempts, Pin};
use seraphim_core::remote::state::State;

pub use share::{Film, ShareView};
pub use words::WORDS;

/// Connections at once: a page keeps one open for events and one or two for requests.
const MAX_CONNECTIONS: usize = 160;
/// Connections at once from one address, so one device can't take them all.
const MAX_FROM_ONE: usize = 16;
/// How often the log says the same thing of what any device can bring about: one that asks
/// again and again would fill the disk.
const SAY_AGAIN: Duration = Duration::from_secs(60);
/// How long a device waits for the app to carry out its request: a frame takes
/// milliseconds; this only covers a busy UI.
const REPLY_WAIT: Duration = Duration::from_secs(2);

/// A connection's bytes, in the clear once [`Secure`] has done its part.
pub trait Connection: Read + Write + Send {}
impl<T: Read + Write + Send> Connection for T {}

/// Makes a connection private.
pub trait Secure: Send + Sync {
    /// Does TLS' handshake as the server; the socket's own time limits apply.
    ///
    /// # Errors
    ///
    /// When the other side doesn't finish it.
    fn accept(&self, socket: TcpStream) -> io::Result<Box<dyn Connection>>;
}

/// Fills a slice with bytes nobody can guess: the PIN and the session tokens.
pub type Random = Box<dyn Fn(&mut [u8]) -> io::Result<()> + Send + Sync>;

/// A network the PC is on, as a device's Debug says it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Network {
    pub name: Option<String>,
    pub wifi: bool,
    /// Bits a second.
    pub speed: Option<u64>,
}

/// Tells which network the PC has an address on.
pub type FindNetwork = Box<dyn Fn(Ipv4Addr) -> Option<Network> + Send + Sync>;

/// How to start a [`Server`].
pub struct Config {
    /// The port to listen on; 0 picks a free one (tests).
    pub port: u16,
    /// Listens to this PC only (tests, the demo).
    pub local_only: bool,
    /// TLS. Without it the page is served in the clear: tests only.
    pub secure: Option<Arc<dyn Secure>>,
    pub random: Random,
    /// The devices that joined before.
    pub devices: Devices,
    /// The page's texts, by their [`WORDS`] ids.
    pub words: HashMap<String, String>,
    /// Asked on a connection's own thread, so it may take a moment.
    pub network: FindNetwork,
    /// Called from the server's threads when there's something to look at: a request, a
    /// device come or gone.
    pub wake: Box<dyn Fn() + Send + Sync>,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("port", &self.port)
            .field("local_only", &self.local_only)
            .finish_non_exhaustive()
    }
}

/// A device's request, for the app to carry out.
#[derive(Debug)]
pub struct Ask {
    pub device: DeviceId,
    /// Already checked ([`seraphim_core::remote::check`]).
    pub request: Request,
    /// When it came: past [`REPLY_WAIT`] the device was told it failed.
    since: Instant,
    reply: Sender<Reply>,
}

impl Ask {
    /// Answers the device.
    pub fn answer(self, reply: Reply) {
        // It may have given up waiting.
        let _ = self.reply.send(reply);
    }
}

/// A device, as Devices lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceView {
    pub id: DeviceId,
    pub name: String,
    pub role: Role,
    pub screen: Option<String>,
    /// It can't be given Share or Control.
    pub mirrors_only: bool,
    /// Whether it stands upright, if it said so.
    pub portrait: Option<bool>,
    /// Disconnected on the PC: kept out until it's let in again.
    pub blocked: bool,
    pub connected: bool,
    /// Unix seconds.
    pub last_seen: i64,
    /// While it's connected.
    pub reached: Option<Reached>,
    /// What media that's this device goes by ([`seraphim_core::remote::devices::Device::key`]).
    pub key: String,
    /// How it puts its screen and its camera together.
    pub layout: Layout,
    /// While it shares its camera or its screen.
    pub share: Option<ShareView>,
}

/// How a device was turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stood {
    pub portrait: bool,
    /// It never said before how it stands.
    pub first: bool,
}

struct Inner {
    state: Arc<State>,
    /// The stills the state names, by id.
    pictures: HashMap<String, Picture>,
    /// The videos' files, by the ids the state names them with.
    videos: HashMap<String, PathBuf>,
    /// Counts every change a device may have to hear of.
    revision: u64,
    devices: Devices,
    /// The devices to be saved changed since they last were.
    unsaved: bool,
    pin: Pin,
    attempts: Attempts,
    /// Event streams open, by device.
    streams: HashMap<DeviceId, usize>,
    /// Where the connected ones are.
    reached: HashMap<DeviceId, Reached>,
    /// The devices whose picture is on a display now.
    live_shares: HashSet<DeviceId>,
    /// How often each device was asked to flash.
    flashes: HashMap<DeviceId, u32>,
    /// Those that were turned.
    stood: HashMap<DeviceId, Stood>,
    /// Every open socket, to close them all when the server stops.
    sockets: HashMap<u64, (IpAddr, TcpStream)>,
    next_socket: u64,
}

struct Shared {
    inner: Mutex<Inner>,
    /// Something a device may have to hear of changed, or the server stops.
    changed: Condvar,
    stop: AtomicBool,
    secure: Option<Arc<dyn Secure>>,
    random: Random,
    words: String,
    network: FindNetwork,
    wake: Box<dyn Fn() + Send + Sync>,
    asks: Mutex<Sender<Ask>>,
    lives: live::Lives,
    thumbs: thumbs::Thumbs,
    shares: Arc<share::Shares>,
    started: Instant,
    /// What the log was told, and when ([`Shared::says`]).
    said: Mutex<HashMap<&'static str, Instant>>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A thread that panicked holding it left whole values behind: carry on.
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Changes what devices see, and tells them and the app.
    fn change<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> T {
        let out = {
            let mut i = self.lock();
            i.revision += 1;
            f(&mut i)
        };
        self.changed.notify_all();
        (self.wake)();
        out
    }

    /// Seconds since the server started, for the PIN's waits.
    fn uptime(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    /// Whether the log is to say `what` now: once in [`SAY_AGAIN`].
    fn says(&self, what: &'static str) -> bool {
        let mut said = self
            .said
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let due = said.get(what).is_none_or(|at| at.elapsed() >= SAY_AGAIN);
        if due {
            said.insert(what, Instant::now());
        }
        due
    }

    fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// The running server; it stops when dropped.
pub struct Server {
    shared: Arc<Shared>,
    asks: Receiver<Ask>,
    address: SocketAddr,
    listener: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl Server {
    /// Listens, with a new PIN.
    ///
    /// # Errors
    ///
    /// When the port is taken, there's no randomness or the thread can't start.
    pub fn start(config: Config) -> io::Result<Self> {
        let host = if config.local_only {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let listener = TcpListener::bind((host, config.port))?;
        let address = listener.local_addr()?;
        let pin = random_pin(&config.random)?;
        let (tx, rx) = channel();
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                state: Arc::new(State::default()),
                pictures: HashMap::new(),
                videos: HashMap::new(),
                revision: 0,
                devices: config.devices,
                unsaved: false,
                pin,
                attempts: Attempts::default(),
                streams: HashMap::new(),
                reached: HashMap::new(),
                live_shares: HashSet::new(),
                flashes: HashMap::new(),
                stood: HashMap::new(),
                sockets: HashMap::new(),
                next_socket: 0,
            }),
            changed: Condvar::new(),
            stop: AtomicBool::new(false),
            secure: config.secure,
            random: config.random,
            words: serde_json::to_string(&config.words).unwrap_or_else(|_| "{}".into()),
            network: config.network,
            wake: config.wake,
            asks: Mutex::new(tx),
            lives: live::Lives::default(),
            thumbs: thumbs::Thumbs::default(),
            shares: Arc::default(),
            started: Instant::now(),
            said: Mutex::default(),
        });
        let for_thread = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("remote".into())
            .spawn(move || listen(&listener, &for_thread))?;
        tracing::info!(port = address.port(), "remote: listening");
        Ok(Self {
            shared,
            asks: rx,
            address,
            listener: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// The show as it is now; devices hear of it when it differs from the last one.
    pub fn publish(&self, mut state: State) {
        state.seal();
        let mut i = self.shared.lock();
        state.settle(&i.state);
        if *i.state == state {
            return;
        }
        i.state = Arc::new(state);
        i.revision += 1;
        drop(i);
        self.shared.changed.notify_all();
    }

    /// The stills the states to come name; the ones before are gone.
    pub fn set_pictures(&self, pictures: impl IntoIterator<Item = Picture>) {
        self.shared.lock().pictures = pictures
            .into_iter()
            .map(|p| (p.id().to_owned(), p))
            .collect();
    }

    /// The files of the videos the states to come name, by their ids
    /// ([`seraphim_core::remote::videos::id`]). A device gets one only while a screen it
    /// is told of shows it.
    pub fn set_videos(&self, videos: HashMap<String, PathBuf>) {
        self.shared.lock().videos = videos;
    }

    /// The live pictures a device is watching, by the ids the state names them with: the
    /// app makes these, and no others.
    pub fn watched_live(&self) -> Vec<String> {
        self.shared.lives.watched()
    }

    /// The displays' small pictures devices asked for in the last [`THUMBS_WANTED_FOR`], by
    /// their live pictures' ids, and how many a second: the app makes these, and no others.
    pub fn watched_thumbs(&self) -> HashMap<String, u32> {
        self.shared.thumbs.watched()
    }

    /// Where the small pictures go, from the thread that makes them.
    pub fn thumbs(&self) -> ThumbsOut {
        ThumbsOut {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Where the pieces of live picture `id` go, from the thread that makes them: in place
    /// of any before.
    pub fn live(&self, id: &str) -> LiveOut {
        LiveOut {
            shared: Arc::clone(&self.shared),
            id: id.to_owned(),
            maker: self.shared.lives.make(id),
        }
    }

    /// What devices asked for since the last call, but for what they no longer wait for:
    /// told it failed, they may have asked again. Nor what one asked that has lost Control, or
    /// was disconnected, since.
    pub fn asks(&self) -> Vec<Ask> {
        let asked = self.asks.try_iter();
        let asked: Vec<Ask> = asked.filter(|a| a.since.elapsed() < REPLY_WAIT).collect();
        if asked.is_empty() {
            return asked;
        }
        let i = self.shared.lock();
        let controls = |id| i.devices.get(id).is_some_and(|d| d.role == Role::Control);
        asked.into_iter().filter(|a| controls(a.device)).collect()
    }

    /// The PIN a new device joins with.
    pub fn pin(&self) -> Pin {
        self.shared.lock().pin
    }

    /// Another PIN: the old one and its link stop working; devices already in stay in.
    ///
    /// # Errors
    ///
    /// When there's no randomness; the old one stays.
    pub fn new_pin(&self) -> io::Result<()> {
        let old = self.pin();
        // The same one again would look as if nothing happened.
        let pin = loop {
            let pin = random_pin(&self.shared.random)?;
            if pin != old {
                break pin;
            }
        };
        self.shared.change(|i| i.pin = pin);
        Ok(())
    }

    /// Ends every connection, so each device makes a new one: after the certificate changed,
    /// which it then has to accept again. They stay joined.
    pub fn cut_off(&self) {
        for (_, socket) in self.shared.lock().sockets.values() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }

    /// Every device, connected or not, in the order they joined.
    pub fn devices(&self) -> Vec<DeviceView> {
        let i = self.shared.lock();
        let streams = &i.streams;
        i.devices
            .iter()
            .map(|(id, d)| DeviceView {
                id,
                name: d.name.clone(),
                role: d.role,
                screen: d.screen.clone(),
                mirrors_only: d.mirrors_only,
                portrait: d.portrait,
                blocked: d.is_blocked(),
                connected: streams.contains_key(&id),
                last_seen: d.last_seen,
                reached: i.reached.get(&id).copied(),
                key: d.key().to_owned(),
                layout: d.layout,
                share: self.shared.shares.view(id),
            })
            .collect()
    }

    /// What the device may do from now on. What it shared ends with the role; its page goes
    /// over to the new one by itself.
    pub fn set_role(&self, id: DeviceId, role: Role) {
        self.shared.change(|i| {
            let before = i.devices.get(id).map(|d| d.role);
            i.devices.set_role(id, role);
            if i.devices.get(id).map(|d| d.role) != before {
                self.shared.shares.end(id);
            }
            i.unsaved = true;
        });
    }

    /// How the device puts its screen and its camera together: its page does so at once.
    pub fn set_layout(&self, id: DeviceId, layout: Layout) {
        self.edit(id, |d| d.layout = layout);
    }

    /// What device `id` shares, as a film for one player, from its newest picture on. None
    /// when it shares nothing.
    pub fn film(&self, id: DeviceId) -> Option<Film> {
        share::Shares::film(&self.shared.shares, id)
    }

    /// The devices whose picture is on a display: they're told so.
    pub fn set_live_shares(&self, live: HashSet<DeviceId>) {
        let mut i = self.shared.lock();
        if i.live_shares == live {
            return;
        }
        i.live_shares = live;
        i.revision += 1;
        drop(i);
        self.shared.changed.notify_all();
    }

    /// The screen a Watch device shows, by its id in `seraphim.show.toml`.
    pub fn set_screen(&self, id: DeviceId, screen: Option<String>) {
        self.edit(id, |d| d.screen = screen);
    }

    pub fn rename(&self, id: DeviceId, name: &str) {
        self.shared.change(|i| {
            i.devices.rename(id, name);
            i.unsaved = true;
        });
    }

    /// Ends the device's session at once, and keeps it and its address out.
    pub fn disconnect(&self, id: DeviceId) {
        self.shared.change(|i| {
            i.devices.disconnect(id);
            self.shared.shares.end(id);
            i.flashes.remove(&id);
            i.unsaved = true;
        });
    }

    /// Lets a disconnected device in again: its page notices by itself.
    pub fn let_in(&self, id: DeviceId) {
        self.shared.change(|i| {
            i.devices.let_in(id, unix_now());
            i.unsaved = true;
        });
    }

    /// Forgets a device: it may join again with the PIN.
    pub fn forget(&self, id: DeviceId) {
        self.shared.change(|i| {
            i.devices.forget(id);
            self.shared.shares.end(id);
            i.flashes.remove(&id);
            i.unsaved = true;
        });
    }

    /// The device flashes and beeps, with its letter and address, to tell which it is.
    pub fn flash(&self, id: DeviceId) {
        self.shared
            .change(|i| *i.flashes.entry(id).or_default() += 1);
    }

    /// The devices, when those to be saved changed since the last call.
    pub fn unsaved_devices(&self) -> Option<Devices> {
        let mut i = self.shared.lock();
        std::mem::take(&mut i.unsaved).then(|| i.devices.clone())
    }

    /// The devices that said how they stand, and that changed, since the last call.
    pub fn stood(&self) -> HashMap<DeviceId, Stood> {
        std::mem::take(&mut self.shared.lock().stood)
    }

    fn edit(&self, id: DeviceId, f: impl FnOnce(&mut seraphim_core::remote::devices::Device)) {
        self.shared.change(|i| {
            if let Some(d) = i.devices.get_mut(id) {
                f(d);
                i.unsaved = true;
            }
        });
    }
}

/// How long after a device last asked for a small picture it still counts as wanted.
pub const THUMBS_WANTED_FOR: Duration = thumbs::WANTED_FOR;

/// The displays' small pictures' way to the devices that want them.
pub struct ThumbsOut {
    shared: Arc<Shared>,
}

impl ThumbsOut {
    /// The newest one of the display whose live picture is `id`.
    pub fn put(&self, id: &str, picture: Picture) {
        self.shared.thumbs.put(id, picture);
    }
}

impl std::fmt::Debug for ThumbsOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThumbsOut").finish_non_exhaustive()
    }
}

/// One live picture's way to the devices watching it; dropped, it's over for them.
pub struct LiveOut {
    shared: Arc<Shared>,
    id: String,
    maker: u64,
}

impl LiveOut {
    /// The next piece.
    pub fn send(&self, piece: Piece) {
        self.shared.lives.add(&self.id, self.maker, piece);
    }
}

impl Drop for LiveOut {
    fn drop(&mut self) {
        self.shared.lives.over(&self.id, self.maker);
    }
}

impl std::fmt::Debug for LiveOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveOut").finish_non_exhaustive()
    }
}

impl Drop for Server {
    /// Every device is cut off, and the port is free again when this returns.
    fn drop(&mut self) {
        {
            // Under the lock the waiting threads look at it with: else one could look just
            // before, start waiting just after, and miss the word.
            let _held = self.shared.lock();
            self.shared.stop.store(true, Ordering::Relaxed)
        };
        self.shared.changed.notify_all();
        self.shared.lives.wake();
        self.shared.shares.end_all();
        for (_, socket) in self.shared.lock().sockets.values() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
        // The listener waits for a connection: this is the one that lets it go.
        let own = SocketAddr::from((Ipv4Addr::LOCALHOST, self.address.port()));
        if TcpStream::connect_timeout(&own, Duration::from_secs(1)).is_ok()
            && let Some(t) = self.listener.take()
        {
            let _ = t.join();
        }
        tracing::info!("remote: stopped");
    }
}

/// The pause after a connection couldn't be taken, so a listener that keeps failing (no
/// sockets left) doesn't spin.
const RETRY_AFTER_FAILURE: Duration = Duration::from_millis(200);

fn listen(listener: &TcpListener, shared: &Arc<Shared>) {
    loop {
        let taken = listener.accept();
        if shared.stopping() {
            return;
        }
        let (socket, from) = match taken {
            Ok(t) => t,
            Err(e) => {
                if shared.says("not taken") {
                    tracing::warn!(error = %e, "remote: a connection wasn't taken");
                }
                std::thread::sleep(RETRY_AFTER_FAILURE);
                continue;
            }
        };
        if !is_local(from.ip()) {
            if shared.says("outside") {
                tracing::warn!("remote: a connection from outside the local network, refused");
            }
            continue;
        }
        let Some(slot) = Slot::take(shared, from.ip(), &socket) else {
            tracing::debug!("remote: too many connections, or stopping; one let go");
            continue;
        };
        let spawned = std::thread::Builder::new()
            .name("remote-device".into())
            .spawn(move || serve::connection(&slot.shared, socket, from.ip()));
        if let Err(e) = spawned
            && shared.says("no thread")
        {
            tracing::warn!(error = %e, "remote: no thread for a connection");
        }
    }
}

/// Whether an address is on a local network, or this PC's own: no other gets an answer.
fn is_local(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        // The server listens on IPv4 only.
        IpAddr::V6(_) => false,
    }
}

/// A connection's place among the open ones, given back when it ends.
struct Slot {
    shared: Arc<Shared>,
    id: u64,
}

impl Slot {
    fn take(shared: &Arc<Shared>, from: IpAddr, socket: &TcpStream) -> Option<Self> {
        let copy = socket.try_clone().ok()?;
        let mut i = shared.lock();
        // The server's `drop` has cut the others off by now: this one would stay.
        if shared.stopping() {
            return None;
        }
        let same = i.sockets.values().filter(|(ip, _)| *ip == from).count();
        if i.sockets.len() >= MAX_CONNECTIONS || same >= MAX_FROM_ONE {
            return None;
        }
        let id = i.next_socket;
        i.next_socket += 1;
        i.sockets.insert(id, (from, copy));
        Some(Self {
            shared: Arc::clone(shared),
            id,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.shared.lock().sockets.remove(&self.id);
    }
}

fn random_pin(random: &Random) -> io::Result<Pin> {
    let mut bytes = [0u8; 8];
    random(&mut bytes)?;
    Ok(Pin::from_random(bytes))
}

fn since_epoch() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn unix_now() -> i64 {
    since_epoch().as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_local_network_is_answered() {
        for yes in [
            "127.0.0.1",
            "10.0.0.7",
            "172.20.1.1",
            "192.168.1.20",
            "169.254.3.4",
        ] {
            assert!(is_local(yes.parse().unwrap()), "{yes}");
        }
        for no in ["8.8.8.8", "172.32.0.1", "192.169.1.1", "100.64.0.1", "::1"] {
            assert!(!is_local(no.parse().unwrap()), "{no}");
        }
    }
}
