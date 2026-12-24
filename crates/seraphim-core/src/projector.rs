//! Projectors on the local network, switched on and off over PJLink ([`crate::pjlink`]).
//!
//! [`Projectors`] keeps one thread per address, so a projector that doesn't answer holds up
//! neither the UI nor the others. Orders go in ([`Projectors::connect`],
//! [`Projectors::power`]), and what each projector last said comes out
//! ([`Projectors::newer`]). Nothing is sent to a projector unless asked: an order, or
//! [`Projectors::watch`] while its state is on screen.
//!
//! Switching follows how projectors behave on the way: they answer `ERR3` or nothing at
//! all for a while, and drop the connection (an EB-PU1008B does both, warming up for about
//! a minute). Once the order is taken, only [`Timing::limit`] passing means it failed.
//!
//! Passwords are kept by a [`Vault`] (Windows Credential Manager in the app), read when
//! connecting and overwritten after.

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::model::Monitor;
use crate::pjlink::{
    self, Greeting, Health, Power, ProjectorError, Reply, Request, Session, parse_error_status,
    parse_lamps,
};
use crate::profiles::stand_in_id;
use crate::published::{Published, Revision};

/// Why an address can't be used.
#[derive(Debug, thiserror::Error)]
pub enum AddressError {
    /// The name couldn't be looked up, or isn't an address.
    #[error("{0}")]
    Lookup(#[from] io::Error),
    /// The name has no address.
    #[error("doesn't resolve to an address")]
    Nothing,
    /// Only public addresses: projectors are reached on the local network alone.
    #[error("isn't on the local network ({0}): projectors are only reached on private addresses")]
    NotLocal(IpAddr),
}

/// The local addresses of `192.168.1.40`, `192.168.1.40:4352` or a name, on PJLink's port
/// unless it gives another. Looks names up, which can take seconds.
///
/// # Errors
/// [`AddressError`] when there's none on the local network ([`pjlink::is_local`]).
pub fn resolve(address: &str) -> Result<Vec<SocketAddr>, AddressError> {
    let with_port = if address.parse::<SocketAddr>().is_ok() {
        address.to_owned()
    } else if let Ok(ip) = address.parse::<IpAddr>() {
        SocketAddr::new(ip, pjlink::PORT).to_string()
    } else if address
        .rsplit_once(':')
        .is_some_and(|(h, p)| !h.contains(':') && p.parse::<u16>().is_ok())
    {
        address.to_owned()
    } else {
        format!("{address}:{}", pjlink::PORT)
    };
    let all: Vec<SocketAddr> = with_port.to_socket_addrs()?.collect();
    let local: Vec<SocketAddr> = all
        .iter()
        .copied()
        .filter(|a| pjlink::is_local(a.ip()))
        .collect();
    match all.first() {
        None => Err(AddressError::Nothing),
        Some(a) if local.is_empty() => Err(AddressError::NotLocal(a.ip())),
        Some(_) => Ok(local),
    }
}

/// Whether the serial a projector reports is the one its EDID carries, as text or as the
/// number (decimal or hex), ignoring case and spaces.
pub fn serial_matches(projector: &str, edid_str: Option<&str>, edid_num: Option<u32>) -> bool {
    let norm = |s: &str| s.trim().to_ascii_uppercase();
    let p = norm(projector);
    if p.is_empty() {
        return false;
    }
    edid_str.is_some_and(|s| norm(s) == p)
        || edid_num
            .is_some_and(|n| p == n.to_string() || p == format!("{n:X}") || p == format!("{n:08X}"))
}

/// Seiko Epson's maker code in EDID (the UEFI Forum's PNP ID registry).
pub const EPSON_PNP: &str = "SEC";

/// Whether a display is an Epson by its EDID, so likely a projector.
///
/// Samsung's laptop panels carry the same maker code: one built in never counts, nor one
/// that isn't connected, unless it's named as Epson's are.
pub fn may_be_epson(m: &Monitor) -> bool {
    m.key.pnp_id == EPSON_PNP
        && !m.output.is_internal()
        && (stand_in_id(&m.gdi_name).is_none() || m.friendly_name.to_lowercase().contains("epson"))
}

/// The name a projector's password is stored under: a hash of its address, so the list of
/// stored credentials doesn't say where the projector is.
pub fn credential_name(address: &str) -> String {
    use sha2::{Digest, Sha256};
    /// Bytes of the hash kept: plenty to tell a few projectors apart.
    const KEPT: usize = 8;
    let hash = Sha256::digest(address.trim().to_ascii_lowercase().as_bytes());
    let hex: String = hash.iter().take(KEPT).map(|b| format!("{b:02x}")).collect();
    format!("Seraphim projector {hex}")
}

/// A password: never shown by `Debug`, overwritten when dropped.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: String) -> Self {
        Self(text)
    }

    /// The password itself.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.fill(0);
        // Keeps the overwriting from being optimised away.
        std::hint::black_box(&bytes);
    }
}

/// Where passwords are kept, under [`credential_name`]s. Called on worker threads; logs
/// its own errors.
pub trait Vault: Send + Sync {
    /// The password stored under `name`, if there's one.
    ///
    /// # Errors
    /// When the store can't be read.
    fn load(&self, name: &str) -> io::Result<Option<Secret>>;
    /// Stores a password, replacing the one there.
    ///
    /// # Errors
    /// When the store can't be written.
    fn save(&self, name: &str, password: &Secret) -> io::Result<()>;
    /// Deletes a password; none there is fine.
    ///
    /// # Errors
    /// When the store can't be changed.
    fn forget(&self, name: &str) -> io::Result<()>;
}

/// What to switch a projector to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    On,
    Standby,
}

impl Target {
    /// The state that says it got there.
    pub fn power(self) -> Power {
        match self {
            Self::On => Power::On,
            Self::Standby => Power::Standby,
        }
    }

    fn request(self) -> Request {
        Request {
            class: 1,
            command: "POWR".into(),
            param: match self {
                Self::On => "1",
                Self::Standby => "0",
            }
            .into(),
        }
    }
}

/// Why the last thing asked of a projector didn't work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The address isn't one, or can't be found.
    BadAddress,
    /// The address isn't on the local network.
    NotLocal,
    /// Nothing answered: off the network, or with PJLink off.
    NoAnswer,
    /// Something answered, but not PJLink.
    NotPjlink,
    /// It asks for a password, and there's none stored.
    NeedsPassword,
    /// It refused the password.
    Refused,
    /// The password can't be a PJLink one ([`pjlink::check_password`]).
    BadPassword,
    /// The password couldn't be read from, or stored in, the [`Vault`].
    Vault,
    /// It answered a power order with an error.
    Rejected(ProjectorError),
    /// It took the order, and still wasn't there after [`Timing::limit`].
    TookTooLong(Target),
    /// Its picture couldn't be turned back on after a blackout.
    StillMuted,
}

impl Failure {
    /// Whether the projector answers and lets Seraphim in all the same: only an order
    /// failed.
    pub fn is_of_order(&self) -> bool {
        matches!(
            self,
            Self::Rejected(_) | Self::TookTooLong(_) | Self::StillMuted
        )
    }
}

impl From<pjlink::Error> for Failure {
    fn from(e: pjlink::Error) -> Self {
        match e {
            pjlink::Error::Io(_) | pjlink::Error::Closed => Self::NoAnswer,
            pjlink::Error::NeedsPassword => Self::NeedsPassword,
            pjlink::Error::AuthRefused => Self::Refused,
            pjlink::Error::BadRequest(_) => Self::BadPassword,
            pjlink::Error::NotPjlink(_) | pjlink::Error::TooLong | pjlink::Error::BadReply(_) => {
                Self::NotPjlink
            }
        }
    }
}

/// What a projector says it is, and how it's doing. Empty where it didn't say.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub class: String,
    pub maker: String,
    pub product: String,
    /// The name given to it in its own menu.
    pub name: String,
    /// Class 2 projectors only.
    pub serial: String,
    /// Hours of its light source (the most used lamp's).
    pub hours: Option<u32>,
    /// Fan, lamp, temperature, cover, filter, other ([`pjlink::ERROR_PARTS`]).
    pub health: Option<[Health; 6]>,
}

impl Report {
    /// Maker and product, the maker once when the product starts with it.
    pub fn title(&self) -> String {
        let starts = self
            .product
            .get(..self.maker.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(&self.maker));
        if starts || self.maker.is_empty() {
            self.product.clone()
        } else {
            format!("{} {}", self.maker, self.product).trim().to_owned()
        }
    }
}

/// What a projector's thread is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    /// Trying an address and password.
    Connecting,
    /// On its way to a state, since the order.
    Switching { target: Target, since: Instant },
}

/// How long [`Status::power_now`] trusts the last answer.
const FRESH: Duration = Duration::from_secs(60);

/// What's known of one projector.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub phase: Phase,
    pub report: Option<Report>,
    /// The last power state it gave; [`Self::power_now`] for whether it still counts.
    pub power: Option<Power>,
    /// When it gave it.
    pub heard: Option<Instant>,
    /// Why the last thing asked failed; `None` once something works.
    pub failure: Option<Failure>,
    /// Whether its picture and sound are off (A/V mute), as Seraphim last switched them;
    /// `None` before that, while switching, and on one that has no such thing.
    pub muted: Option<bool>,
    /// The last [`Projectors::connect`] that's been answered, by its number.
    pub answered: u64,
    /// Why that one failed, if it did.
    pub refused: Option<Failure>,
}

impl Status {
    /// The power state, if the projector gave it lately: it can be switched by its remote.
    pub fn power_now(&self) -> Option<Power> {
        self.power
            .filter(|_| self.heard.is_some_and(|t| t.elapsed() < FRESH))
    }

    /// Where it's being switched to, and since when.
    pub fn switching(&self) -> Option<(Target, Instant)> {
        match self.phase {
            Phase::Switching { target, since } => Some((target, since)),
            Phase::Idle | Phase::Connecting => None,
        }
    }
}

/// How long to wait for projectors.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// To connect, and for each reply.
    pub reply: Duration,
    /// Between looks at one that's switching.
    pub every: Duration,
    /// Between looks at one being watched.
    pub poll: Duration,
    /// How long switching may take before it counts as failed.
    pub limit: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            // A projector on the network answers in milliseconds; a first connection
            // whose packet is lost takes 3 s more.
            reply: Duration::from_secs(5),
            every: Duration::from_secs(2),
            poll: Duration::from_secs(5),
            // An EB-PU1008B warms up in about a minute; as `seraphim-cli`'s `--wait`.
            limit: Duration::from_secs(180),
        }
    }
}

enum Msg {
    Connect { password: Secret, ticket: u64 },
    Power(Target),
    Mute(bool),
    Watch(bool),
    Forget,
}

/// What the threads and [`Projectors`] share.
struct Shared {
    states: Mutex<HashMap<String, Status>>,
    published: Published<HashMap<String, Status>>,
    vault: Box<dyn Vault>,
    wake: Box<dyn Fn() + Send + Sync>,
    timing: Timing,
    /// The addresses still being forgotten: their pictures brought back, their passwords
    /// deleted.
    forgetting: Mutex<Vec<String>>,
}

impl Shared {
    /// Deletes a forgotten projector's password.
    fn forget(&self, address: &str) {
        // The vault logs what it can't do; the address goes either way.
        let _ = self.vault.forget(&credential_name(address));
    }

    /// A projector is forgotten, and its picture back as far as it goes.
    fn forgotten(&self, address: &str) {
        self.forgetting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|a| a != address);
    }

    /// Changes one projector's status, and tells the UI if that made a difference.
    fn update(&self, address: &str, change: impl FnOnce(&mut Status)) {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        change(states.entry(address.to_owned()).or_default());
        let news = self.published.publish_if_changed(states.clone());
        drop(states);
        if news {
            (self.wake)();
        }
    }
}

/// The projectors Seraphim talks to, by address.
pub struct Projectors {
    shared: Arc<Shared>,
    threads: HashMap<String, Sender<Msg>>,
    tickets: u64,
    watched: Vec<String>,
}

impl fmt::Debug for Projectors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Projectors").finish_non_exhaustive()
    }
}

impl Projectors {
    /// No projectors yet, and no threads. `wake` runs when there's news, on any thread.
    pub fn new(
        vault: impl Vault + 'static,
        timing: Timing,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                states: Mutex::default(),
                published: Published::default(),
                vault: Box::new(vault),
                wake: Box::new(wake),
                timing,
                forgetting: Mutex::default(),
            }),
            threads: HashMap::new(),
            tickets: 0,
            watched: Vec::new(),
        }
    }

    /// Tries `address` with `password` (empty: the one stored for it, if any), and stores
    /// the password once the projector has taken it. [`Status::answered`] is the number
    /// returned when that's done; [`Status::failure`] says how it went.
    ///
    /// # Errors
    /// When its thread can't start.
    pub fn connect(&mut self, address: &str, password: Secret) -> io::Result<u64> {
        self.tickets += 1;
        let ticket = self.tickets;
        // Before it's sent: the thread may be done with it at once.
        let thread = self.thread(address)?;
        self.shared.update(address, |s| {
            if s.switching().is_none() {
                s.phase = Phase::Connecting;
            }
            s.failure = None;
        });
        send(&thread, Msg::Connect { password, ticket })?;
        Ok(ticket)
    }

    /// Switches a projector, with its stored password.
    ///
    /// # Errors
    /// When its thread can't start.
    pub fn power(&mut self, address: &str, target: Target) -> io::Result<()> {
        // Shown at once: projectors take a while to say so themselves. Before it's sent, as
        // the thread may be done with it at once.
        let thread = self.thread(address)?;
        self.shared.update(address, |s| {
            s.phase = Phase::Switching {
                target,
                since: Instant::now(),
            };
            s.failure = None;
            // Switching ends it.
            s.muted = None;
        });
        send(&thread, Msg::Power(target))
    }

    /// Turns a projector's picture and sound off, the lamp staying on (A/V mute: a shutter
    /// where it has one), or back. One that can't is left as it is.
    ///
    /// # Errors
    /// When its thread can't start.
    pub fn mute(&mut self, address: &str, on: bool) -> io::Result<()> {
        let thread = self.thread(address)?;
        self.shared.update(address, |s| s.muted = None);
        send(&thread, Msg::Mute(on))
    }

    /// Turns these projectors' pictures back on, waiting `limit` at most: before the app
    /// ends. Returns whether they all answered.
    pub fn unmute_all(&mut self, addresses: &[String], limit: Duration) -> bool {
        let until = Instant::now() + limit;
        for a in addresses {
            if self.mute(a, false).is_err() {
                return false;
            }
        }
        loop {
            let done = {
                let states = self
                    .shared
                    .states
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                addresses
                    .iter()
                    .all(|a| states.get(a).is_some_and(|s| s.muted == Some(false)))
            };
            if done || Instant::now() >= until {
                return done;
            }
            std::thread::sleep(UNMUTE_LOOK);
        }
    }

    /// Asks these projectors how they are every few seconds, and no others. Cheap to repeat.
    ///
    /// # Errors
    /// When its thread can't start.
    pub fn watch(&mut self, addresses: &[&str]) -> io::Result<()> {
        while let Some(i) = (self.watched.iter()).position(|w| !addresses.contains(&w.as_str())) {
            let old = self.watched.swap_remove(i);
            send(&self.thread(&old)?, Msg::Watch(false))?;
        }
        for &new in addresses {
            if !self.watched.iter().any(|w| w == new) {
                send(&self.thread(new)?, Msg::Watch(true))?;
                self.watched.push(new.to_owned());
            }
        }
        Ok(())
    }

    /// Deletes a projector's stored password and what's known of it.
    ///
    /// # Errors
    /// When its thread can't start.
    pub fn forget(&mut self, address: &str) -> io::Result<()> {
        let thread = self.thread(address)?;
        if let Some(i) = self.watched.iter().position(|w| w == address) {
            self.watched.swap_remove(i);
            send(&thread, Msg::Watch(false))?;
        }
        self.shared.update(address, |s| *s = Status::default());
        self.shared
            .forgetting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(address.to_owned());
        send(&thread, Msg::Forget)
    }

    /// Before the app ends: waits `limit` at most for the projectors being forgotten, whose
    /// pictures may have to come back, then deletes the passwords still there.
    pub fn finish_forgetting(&self, limit: Duration) {
        let left = || {
            self.shared
                .forgetting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        };
        let until = Instant::now() + limit;
        while !left().is_empty() && Instant::now() < until {
            std::thread::sleep(UNMUTE_LOOK);
        }
        for address in left() {
            self.shared.forget(&address);
        }
    }

    /// Every projector's status, by address, if any changed since `seen` (which it
    /// updates).
    pub fn newer(&self, seen: &mut Revision) -> Option<HashMap<String, Status>> {
        self.shared.published.newer(seen)
    }

    /// The address's thread, started the first time.
    fn thread(&mut self, address: &str) -> io::Result<Sender<Msg>> {
        if let Some(tx) = self.threads.get(address) {
            return Ok(tx.clone());
        }
        let (tx, rx) = channel();
        let worker = Worker {
            address: address.to_owned(),
            shared: Arc::clone(&self.shared),
            rx,
            watched: false,
            next: None,
            mute: None,
            owed: false,
            kept: None,
        };
        std::thread::Builder::new()
            .name("projector".into())
            .spawn(move || worker.run())?;
        self.threads.insert(address.to_owned(), tx.clone());
        Ok(tx)
    }
}

fn send(thread: &Sender<Msg>, msg: Msg) -> io::Result<()> {
    thread
        .send(msg)
        .map_err(|_gone| io::Error::other("the projector's thread has ended"))
}

/// One projector's thread.
struct Worker {
    address: String,
    shared: Arc<Shared>,
    rx: Receiver<Msg>,
    watched: bool,
    /// An order that came while switching, to carry out next.
    next: Option<Msg>,
    /// A/V mute still to be taken by the projector, which may be busy.
    mute: Option<Muting>,
    /// Its picture is to be brought back, but it refuses the password: once it takes one.
    owed: bool,
    /// The password already deleted, for one last order.
    kept: Option<Option<Secret>>,
}

/// An A/V mute being tried.
#[derive(Clone, Copy)]
struct Muting {
    on: bool,
    tries: u32,
}

/// How often A/V mute is tried on a projector that's busy or silent, before that counts as
/// failed. It's tried until it's done, or no longer asked for, less often.
const MUTE_TRIES: u32 = 5;

/// How often a password may be refused while a switch that was taken is followed: it worked
/// for the order, but some projectors lock out who keeps trying.
const REFUSED_WHILE_SWITCHING: u32 = 3;

/// Between looks at whether every projector's picture is back, before the app ends.
const UNMUTE_LOOK: Duration = Duration::from_millis(10);

/// Why waiting ended.
enum Waited {
    /// The time passed.
    Time,
    /// Something else to do, now in [`Worker::next`].
    Order,
    /// [`Projectors`] is gone.
    Ended,
}

impl Worker {
    fn run(mut self) {
        // Asked again only after an order when it refused the password: some projectors
        // lock out who keeps trying. Letting go of it and watching it again is no order.
        let mut poll = true;
        loop {
            let msg = match self.next.take() {
                Some(m) => m,
                None => {
                    self.try_mute();
                    let looks = (self.watched && poll).then_some(self.shared.timing.poll);
                    let trying = self.mute.is_some_and(|m| m.tries < MUTE_TRIES);
                    let wait = match self.mute {
                        Some(_) if trying => Some(self.shared.timing.every),
                        // Silent for long: tried on, less often.
                        Some(_) => Some(looks.unwrap_or(self.shared.timing.limit / 6)),
                        None => looks,
                    };
                    let got = match wait {
                        Some(t) => self.rx.recv_timeout(t),
                        None => self
                            .rx
                            .recv()
                            .map_err(|_gone| RecvTimeoutError::Disconnected),
                    };
                    match got {
                        Ok(m) => m,
                        Err(RecvTimeoutError::Timeout) => {
                            if looks.is_some() && !trying {
                                poll = self.look();
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            };
            match msg {
                Msg::Watch(on) => {
                    self.watched = on;
                    if on && (poll || !self.refused()) {
                        poll = self.look();
                    }
                }
                Msg::Connect { password, ticket } => {
                    // One typed wrong says nothing of the one stored.
                    let typed = !password.is_empty();
                    poll = self.connect(password, ticket) || typed;
                }
                Msg::Power(target) => {
                    if matches!(self.switch(target), Waited::Ended) {
                        return;
                    }
                    poll = true;
                }
                Msg::Mute(on) => self.set_mute(on),
                Msg::Forget => {
                    // At once, whatever the projector does; its picture still takes it.
                    self.kept = self.stored().ok();
                    self.shared.forget(&self.address);
                    while self.mute.is_some_and(|m| !m.on && m.tries < MUTE_TRIES) {
                        self.try_mute();
                        if self.mute.is_some() {
                            std::thread::sleep(self.shared.timing.every);
                        }
                    }
                    self.mute = None;
                    self.kept = None;
                    self.shared.forgotten(&self.address);
                    self.update(|s| *s = Status::default());
                }
            }
        }
    }

    fn update(&self, change: impl FnOnce(&mut Status)) {
        self.shared.update(&self.address, change);
    }

    /// Whether it refused the stored password when last asked.
    fn refused(&self) -> bool {
        let states = self.shared.states.lock();
        let states = states.unwrap_or_else(PoisonError::into_inner);
        let failure = states.get(&self.address).and_then(|s| s.failure.as_ref());
        failure == Some(&Failure::Refused)
    }

    /// The stored password.
    fn stored(&self) -> Result<Option<Secret>, Failure> {
        if let Some(kept) = &self.kept {
            return Ok(kept.clone());
        }
        self.shared
            .vault
            .load(&credential_name(&self.address))
            .map_err(|_logged| Failure::Vault)
    }

    /// Opens a session, ready to be asked.
    fn open(&self, password: Option<&Secret>) -> Result<Session<TcpStream>, Failure> {
        let addrs = resolve(&self.address).map_err(|e| match e {
            AddressError::NotLocal(_) => Failure::NotLocal,
            AddressError::Lookup(_) | AddressError::Nothing => Failure::BadAddress,
        })?;
        let timeout = self.shared.timing.reply;
        let stream = addrs
            .iter()
            .find_map(|a| TcpStream::connect_timeout(a, timeout).ok())
            .ok_or(Failure::NoAnswer)?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|_unsupported| Failure::NoAnswer)?;
        let _ = stream.set_nodelay(true);
        let mut session = Session::open(stream)?;
        if let Some(p) = password.filter(|_| *session.greeting() != Greeting::Open) {
            session.authenticate(p.expose())?;
        }
        Ok(session)
    }

    /// Asks the power state; `None` when it can't say right now.
    fn ask_power(session: &mut Session<TcpStream>) -> Result<Option<Power>, Failure> {
        Ok(match session.ask(&Request::query(1, "POWR"))? {
            Reply::Value(v) => Power::parse(&v),
            Reply::Ok | Reply::Error(_) => None,
        })
    }

    /// Asks everything a [`Report`] has, and the power state.
    fn read(session: &mut Session<TcpStream>) -> Result<(Option<Power>, Report), Failure> {
        // First: it carries the password, so a wrong one shows here.
        let power = Self::ask_power(session)?;
        let mut ask = |class: u8, command: &str| -> Result<String, Failure> {
            Ok(match session.ask(&Request::query(class, command))? {
                Reply::Value(v) => v,
                Reply::Ok | Reply::Error(_) => String::new(),
            })
        };
        let class = ask(1, "CLSS")?;
        let report = Report {
            maker: ask(1, "INF1")?,
            product: ask(1, "INF2")?,
            name: ask(1, "NAME")?,
            hours: parse_lamps(&ask(1, "LAMP")?).and_then(|l| l.iter().map(|l| l.hours).max()),
            health: parse_error_status(&ask(1, "ERST")?),
            serial: if class.as_str() >= "2" {
                ask(2, "SNUM")?
            } else {
                String::new()
            },
            class,
        };
        Ok((power, report))
    }

    fn heard(s: &mut Status, power: Option<Power>) {
        if power.is_some() {
            s.power = power;
            s.heard = Some(Instant::now());
        }
    }

    /// Asks the projector how it is; whether to go on asking.
    fn look(&self) -> bool {
        let found = self
            .stored()
            .and_then(|p| self.open(p.as_ref()))
            .and_then(|mut s| Self::read(&mut s));
        let go_on = !matches!(found, Err(Failure::Refused | Failure::NeedsPassword));
        self.update(|s| match found {
            Ok((power, report)) => {
                Self::heard(s, power);
                s.report = Some(report);
                // An answer doesn't make up for an order that failed.
                s.failure = s.failure.take().filter(|f| match f {
                    Failure::Rejected(_) | Failure::StillMuted => true,
                    Failure::TookTooLong(t) => power != Some(t.power()),
                    _ => false,
                });
            }
            Err(e) => s.failure = Some(e),
        });
        go_on
    }

    /// Tries a password, storing it once taken; whether to go on asking how it is.
    fn connect(&mut self, password: Secret, ticket: u64) -> bool {
        let name = credential_name(&self.address);
        let typed = !password.is_empty();
        let tried = (|| {
            let password = if typed {
                Some(password)
            } else {
                self.stored()?
            };
            let mut session = self.open(password.as_ref())?;
            let found = Self::read(&mut session)?;
            // Only one the projector asked for is worth keeping.
            if let Some(p) = password.filter(|_| typed && *session.greeting() != Greeting::Open) {
                self.shared
                    .vault
                    .save(&name, &p)
                    .map_err(|_logged| Failure::Vault)?;
            }
            Ok(found)
        })();
        let ok = tried.is_ok();
        self.update(|s| {
            // Tried while it's switching, which goes on.
            if s.switching().is_none() {
                s.phase = Phase::Idle;
            }
            s.answered = ticket;
            s.refused = tried.as_ref().err().cloned();
            match tried {
                Ok((power, report)) => {
                    Self::heard(s, power);
                    s.report = Some(report);
                    s.failure = None;
                }
                Err(e) => s.failure = Some(e),
            }
        });
        if ok && self.owed {
            self.set_mute(false);
        }
        ok
    }

    fn set_mute(&mut self, on: bool) {
        self.owed = false;
        self.mute = Some(Muting { on, tries: 0 });
    }

    /// One try at the A/V mute asked for, if any; it stays asked for while the projector is
    /// busy or silent, for as long as that may help.
    fn try_mute(&mut self) {
        let Some(mut muting) = self.mute.take() else {
            return;
        };
        let on = muting.on;
        muting.tries += 1;
        // Both, as Epson's projectors take no `11` (the picture alone).
        let request = Request {
            class: 1,
            command: "AVMT".into(),
            param: if on { "31" } else { "30" }.into(),
        };
        let reply = self
            .stored()
            .and_then(|p| self.open(p.as_ref()))
            .and_then(|mut s| {
                let reply = s.ask(&request)?;
                // Refused in standby too, where there's no picture to bring back.
                let off = matches!(reply, Reply::Error(ProjectorError::UnavailableTime))
                    && matches!(
                        Self::ask_power(&mut s)?,
                        Some(Power::Standby | Power::Cooling)
                    );
                Ok((reply, off))
            });
        let muted = match reply {
            Ok((Reply::Ok | Reply::Value(_), _)) => on,
            // Its picture is as it was: it has no A/V mute, or is off.
            Ok((Reply::Error(ProjectorError::Undefined | ProjectorError::OutOfParameter), _)) => {
                false
            }
            Ok((_, true)) => {
                // Switched on by its remote during the blackout, it's still to be muted.
                if on {
                    muting.tries = MUTE_TRIES;
                    self.mute = Some(muting);
                }
                false
            }
            other => {
                // A name may not be found while the network comes up.
                let busy = matches!(other, Ok(_) | Err(Failure::NoAnswer | Failure::BadAddress));
                let failed = !busy || muting.tries >= MUTE_TRIES;
                if failed && !on {
                    self.update(|s| s.failure = Some(Failure::StillMuted));
                }
                // Warming up takes longer than the first tries, and the blackout may last.
                if busy {
                    self.mute = Some(muting);
                }
                self.owed = !busy && !on;
                return;
            }
        };
        self.update(|s| {
            s.muted = Some(muted);
            if s.failure == Some(Failure::StillMuted) {
                s.failure = None;
            }
        });
    }

    /// Switches the projector and follows it there.
    fn switch(&mut self, mut target: Target) -> Waited {
        loop {
            let (failure, waited) = self.follow(target);
            // Another power order on the way: that one instead.
            if let Some(Msg::Power(other)) = self.next {
                self.next = None;
                target = other;
                continue;
            }
            self.update(|s| {
                s.phase = Phase::Idle;
                s.failure = failure;
            });
            return waited;
        }
    }

    /// Sends the order and looks until the projector gets there, another order comes, or
    /// it fails.
    fn follow(&mut self, target: Target) -> (Option<Failure>, Waited) {
        /// Connections lost before the order is taken: one may be bad luck.
        const LOST_BEFORE: u32 = 1;
        let since = Instant::now();
        self.update(|s| {
            s.phase = Phase::Switching { target, since };
            s.failure = None;
        });
        let mut session: Option<Session<TcpStream>> = None;
        let mut taken = false;
        // It has said something: it's there, however busy.
        let mut answered = false;
        let (mut lost, mut refused) = (0, 0);
        loop {
            let step = (|| {
                let s = match &mut session {
                    Some(s) => s,
                    None => session.insert(self.open(self.stored()?.as_ref())?),
                };
                if !taken {
                    match s.ask(&target.request())? {
                        // ERR3: it's busy with the last order; asked again.
                        Reply::Error(ProjectorError::UnavailableTime) => {}
                        Reply::Error(e) => return Err(Failure::Rejected(e)),
                        Reply::Ok | Reply::Value(_) => taken = true,
                    }
                }
                Self::ask_power(s)
            })();
            match step {
                Ok(power) => {
                    answered = true;
                    refused = 0;
                    self.update(|s| Self::heard(s, power));
                    if power == Some(target.power()) {
                        return (None, Waited::Time);
                    }
                    // On its way already, by its remote or an order before this one.
                    taken |= matches!(
                        (target, power),
                        (Target::On, Some(Power::WarmingUp))
                            | (Target::Standby, Some(Power::Cooling))
                    );
                }
                // Silent or hung up on the way: connected again.
                Err(Failure::NoAnswer | Failure::BadAddress)
                    if taken || answered || lost < LOST_BEFORE =>
                {
                    session = None;
                    lost += 1;
                }
                // Once it took the order, only the time says it failed: a look that goes
                // wrong is made again.
                Err(Failure::NotPjlink | Failure::Vault) if taken => session = None,
                Err(Failure::Refused | Failure::NeedsPassword)
                    if taken && refused < REFUSED_WHILE_SWITCHING =>
                {
                    session = None;
                    refused += 1;
                }
                Err(e) => return (Some(e), Waited::Time),
            }
            if since.elapsed() >= self.shared.timing.limit {
                let failure = if !taken && session.is_none() {
                    Failure::NoAnswer
                } else {
                    Failure::TookTooLong(target)
                };
                return (Some(failure), Waited::Time);
            }
            match self.wait() {
                Waited::Time => {}
                Waited::Order => match self.next.take() {
                    // The picture's turn comes once it has got there.
                    Some(Msg::Mute(on)) => self.set_mute(on),
                    // On its way there already.
                    Some(Msg::Power(same)) if same == target => {}
                    // Maybe a new password, which the next connection uses.
                    Some(Msg::Connect { password, ticket }) => {
                        // Closed first: a projector may take one connection at a time.
                        session = None;
                        self.connect(password, ticket);
                    }
                    other => {
                        self.next = other;
                        return (None, Waited::Order);
                    }
                },
                Waited::Ended => return (None, Waited::Ended),
            }
        }
    }

    /// Waits between two looks, or until there's another order.
    fn wait(&mut self) -> Waited {
        let until = Instant::now() + self.shared.timing.every;
        loop {
            match self
                .rx
                .recv_timeout(until.saturating_duration_since(Instant::now()))
            {
                Ok(Msg::Watch(on)) => self.watched = on,
                Ok(m) => {
                    self.next = Some(m);
                    return Waited::Order;
                }
                Err(RecvTimeoutError::Timeout) => return Waited::Time,
                Err(RecvTimeoutError::Disconnected) => return Waited::Ended,
            }
        }
    }
}
