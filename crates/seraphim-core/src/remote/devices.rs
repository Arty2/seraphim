//! The devices that joined: their role and their screen.
//!
//! `seraphim.devices.toml` holds the remembered ones, each with a SHA-256 hash of its
//! token, never the token: the file alone lets nobody in. The disconnected ones are in it
//! too, so that they stay out.

use std::io;
use std::net::IpAddr;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

/// `seraphim.devices.toml`'s format version.
pub const SCHEMA_VERSION: u32 = 1;

/// The most devices kept, connected or not.
pub const MAX_DEVICES: usize = 64;

/// The longest device name kept, characters.
pub const MAX_NAME_CHARS: usize = 40;

/// How long a device has to be gone before it makes room for a new one in a full list,
/// seconds: longer than a locked phone or a Wi-Fi drop.
pub const MAKES_ROOM_AFTER_SECS: i64 = 30 * 60;

/// What a device may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Shows one screen, full size.
    #[default]
    Watch,
    /// Sends its camera or its screen, for the PC to show as a camera.
    Share,
    /// Runs the show.
    Control,
}

/// Where the camera of a device that shares its screen is, with both on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
    /// Beside the screen, as large as it.
    Side,
}

/// How a device puts its screen and its camera together. Its page does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub place: Place,
    /// The camera large and the screen in its place; side by side, the camera at the left.
    pub swapped: bool,
    /// How far the camera is turned clockwise, in quarters, by itself too.
    pub turns: u8,
}

impl Layout {
    /// The camera turned a quarter further, and after the fourth as it was.
    #[must_use]
    pub fn turned(self) -> Self {
        Self {
            turns: (self.turns % 4 + 1) % 4,
            ..self
        }
    }
}

/// A device's name here while Seraphim runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(u32);

/// A session token's hash: what's kept of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenHash(String);

impl TokenHash {
    /// The hash of a token as the device sends it.
    pub fn of(token: &str) -> Self {
        use std::fmt::Write as _;
        let mut hex = String::with_capacity(64);
        for b in sha2::Sha256::digest(token.as_bytes()) {
            let _ = write!(hex, "{b:02x}");
        }
        Self(hex)
    }
}

/// Left out: it stands for the device's way in.
impl std::fmt::Debug for TokenHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TokenHash(…)")
    }
}

/// A device that joined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    /// Named on the PC ([`Devices::rename`]): the device can't change its name any more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    named_here: bool,
    #[serde(default)]
    pub role: Role,
    /// The screen it watches, by its id in `seraphim.show.toml`; none chosen yet: see
    /// [`super::state::State::watched`].
    #[serde(default)]
    pub screen: Option<String>,
    /// For when it shares its screen and its camera together.
    #[serde(default)]
    pub layout: Layout,
    /// A program that can only mirror a screen ([`only_mirrors`]): never Share or Control.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrors_only: bool,
    /// Whether it stands upright, taller than wide, if it said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portrait: Option<bool>,
    token: TokenHash,
    /// Unix seconds.
    pub first_seen: i64,
    pub last_seen: i64,
    /// Disconnected on the PC: neither it nor its address gets in, whatever PIN it has,
    /// until the PC lets it in again or forgets it.
    #[serde(skip)]
    blocked: bool,
    /// Where it was last. Saved only of a disconnected one, which is known by it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    address: Option<IpAddr>,
}

impl Device {
    pub fn is_blocked(&self) -> bool {
        self.blocked
    }

    /// Whether it may still change its own name ([`Devices::rename_itself`]).
    pub fn may_rename(&self) -> bool {
        !self.named_here
    }

    /// What the media that's this device goes by ([`crate::video::device_source`]): its own
    /// for as long as it's known, and nothing it gets in by.
    pub fn key(&self) -> &str {
        /// Enough that no two of the devices kept have the same.
        const CHARS: usize = 12;
        self.token.0.get(..CHARS).unwrap_or(&self.token.0)
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    schema_version: u32,
    /// Those that get in, without the PIN.
    #[serde(default)]
    devices: Vec<Device>,
    /// The disconnected ones. Apart, so a version that doesn't know of them lets none in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    disconnected: Vec<Device>,
}

/// Every device, connected or not, in the order they joined.
#[derive(Debug, Clone, Default)]
pub struct Devices {
    list: Vec<(DeviceId, Device)>,
    next: u32,
}

/// The devices as read, and whether the file may be saved over.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub devices: Devices,
    /// False when a file is there that couldn't be read or moved aside.
    pub writable: bool,
}

impl Devices {
    /// A device joins, and gets in without the PIN from now on. `None` when [`MAX_DEVICES`]
    /// are in and none can make room: never one that's `connected` or was disconnected.
    pub fn join(
        &mut self,
        name: &str,
        token: TokenHash,
        now: i64,
        connected: impl Fn(DeviceId) -> bool,
    ) -> Option<DeviceId> {
        if self.list.len() >= MAX_DEVICES {
            // The one that's been gone longest makes room.
            let oldest = self
                .list
                .iter()
                .enumerate()
                .filter(|(_, (id, d))| {
                    let away = now.saturating_sub(d.last_seen) >= MAKES_ROOM_AFTER_SECS;
                    away && !d.blocked && !connected(*id)
                })
                .min_by_key(|(_, (_, d))| d.last_seen)
                .map(|(i, _)| i)?;
            self.list.remove(oldest);
        }
        Some(self.push(Device {
            name: clean_name(name),
            named_here: false,
            role: Role::default(),
            screen: None,
            layout: Layout::default(),
            mirrors_only: false,
            portrait: None,
            token,
            first_seen: now,
            last_seen: now,
            blocked: false,
            address: None,
        }))
    }

    fn push(&mut self, d: Device) -> DeviceId {
        let id = DeviceId(self.next);
        self.next += 1;
        self.list.push((id, d));
        id
    }

    /// The device this token lets in: none for a disconnected one's.
    pub fn find(&self, token: &str) -> Option<DeviceId> {
        self.holder(token)
            .filter(|(_, d)| !d.blocked)
            .map(|(id, _)| id)
    }

    /// Whose token it is, let in or not.
    fn holder(&self, token: &str) -> Option<(DeviceId, &Device)> {
        let hash = TokenHash::of(token);
        self.iter().find(|(_, d)| d.token == hash)
    }

    /// Whether one that comes `from` this address with this token is kept out: it's a
    /// disconnected one, or at the address of one.
    pub fn keeps_out(&self, token: Option<&str>, from: IpAddr) -> bool {
        match token.and_then(|t| self.holder(t)) {
            Some((_, d)) => d.blocked,
            None => self
                .list
                .iter()
                .any(|(_, d)| d.blocked && d.address == Some(from)),
        }
    }

    /// The device with this token is at `from` now. Whether that has to be saved.
    pub fn seen_at(&mut self, token: &str, from: IpAddr) -> bool {
        let Some(id) = self.holder(token).map(|(id, _)| id) else {
            return false;
        };
        self.get_mut(id).is_some_and(|d| {
            let moved = d.address.replace(from) != Some(from);
            moved && d.blocked
        })
    }

    pub fn get(&self, id: DeviceId) -> Option<&Device> {
        self.list.iter().find(|(i, _)| *i == id).map(|(_, d)| d)
    }

    /// To change a device; its name goes through [`Devices::rename`].
    pub fn get_mut(&mut self, id: DeviceId) -> Option<&mut Device> {
        self.list.iter_mut().find(|(i, _)| *i == id).map(|(_, d)| d)
    }

    /// What the device may do from now on. Only one that mirrors keeps a screen, and one
    /// that [`Device::mirrors_only`] stays as it is.
    pub fn set_role(&mut self, id: DeviceId, role: Role) {
        if let Some(d) = self.get_mut(id) {
            if d.mirrors_only && role != Role::Watch {
                return;
            }
            d.role = role;
            if role != Role::Watch {
                d.screen = None;
            }
        }
    }

    /// The device only mirrors from now on. Whether that's news.
    pub fn set_mirrors_only(&mut self, id: DeviceId) -> bool {
        self.get_mut(id).is_some_and(|d| {
            d.role = Role::Watch;
            !std::mem::replace(&mut d.mirrors_only, true)
        })
    }

    /// Names a device on the PC. That name stays: the device can't change it.
    pub fn rename(&mut self, id: DeviceId, name: &str) {
        let name = clean_name(name);
        if let Some(d) = self.get_mut(id)
            && d.name != name
        {
            d.name = name;
            d.named_here = true;
        }
    }

    /// The device names itself. `false`, and nothing changes, once the PC named it.
    pub fn rename_itself(&mut self, id: DeviceId, name: &str) -> bool {
        let named = self.get_mut(id).filter(|d| d.may_rename());
        named.map(|d| d.name = clean_name(name)).is_some()
    }

    /// The device says whether it stands upright. `None` if that's no news, else whether it
    /// said so for the first time.
    pub fn stand(&mut self, id: DeviceId, portrait: bool) -> Option<bool> {
        let was = self.get_mut(id)?.portrait.replace(portrait);
        (was != Some(portrait)).then_some(was.is_none())
    }

    /// Ends its session and keeps it out, until [`Self::let_in`] or [`Self::forget`].
    /// Let in again it starts anew, with no screen and no Control.
    pub fn disconnect(&mut self, id: DeviceId) {
        if let Some(d) = self.get_mut(id) {
            d.blocked = true;
            d.role = Role::default();
            d.screen = None;
        }
    }

    /// Lets a disconnected device in again, without the PIN.
    pub fn let_in(&mut self, id: DeviceId, now: i64) {
        if let Some(d) = self.get_mut(id) {
            d.blocked = false;
            // Not the first to make room for another.
            d.last_seen = now;
        }
    }

    /// Ends its session and forgets it: it may join again with the PIN.
    pub fn forget(&mut self, id: DeviceId) {
        self.list.retain(|(i, _)| *i != id);
    }

    pub fn iter(&self) -> impl Iterator<Item = (DeviceId, &Device)> {
        self.list.iter().map(|(id, d)| (*id, d))
    }

    /// Reads `seraphim.devices.toml`; one that can't be understood is moved aside.
    pub fn load(path: &Path) -> Loaded {
        let empty = |writable| Loaded {
            devices: Devices::default(),
            writable,
        };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return empty(true),
            Err(_) => return empty(false),
        };
        match crate::tomlfile::from_str::<File>(&text) {
            Ok(f) if f.schema_version <= SCHEMA_VERSION => {
                let mut devices = Devices::default();
                // The disconnected ones first: none is let in for want of room.
                let out = f.disconnected.into_iter().map(|d| (true, d));
                let all = out.chain(f.devices.into_iter().map(|d| (false, d)));
                for (blocked, mut d) in all.take(MAX_DEVICES) {
                    d.blocked = blocked;
                    d.name = clean_name(&d.name);
                    devices.push(d);
                }
                Loaded {
                    devices,
                    writable: true,
                }
            }
            _ => empty(std::fs::rename(path, crate::settings::aside_path(path, "bad")).is_ok()),
        }
    }

    /// The devices as the file's text.
    ///
    /// # Errors
    ///
    /// When they can't be written as TOML.
    pub fn to_toml(&self) -> Result<String, crate::tomlfile::Error> {
        let which = |blocked| {
            let list = self.list.iter().map(|(_, d)| d);
            list.filter(move |d| d.blocked == blocked).cloned()
        };
        crate::tomlfile::to_string(&File {
            schema_version: SCHEMA_VERSION,
            devices: which(false)
                .map(|d| Device { address: None, ..d })
                .collect(),
            disconnected: which(true).collect(),
        })
    }
}

/// Whether a character shows nothing itself but may turn the text round it, or hide that two
/// names differ. The joiners inside an emoji and some scripts' words aren't among them.
fn is_hidden(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}'
    )
}

/// Joins letters or emoji; nothing by itself.
fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}')
}

/// A name fit to show and save: one line, no control or hidden characters, not too long.
fn clean_name(name: &str) -> String {
    if !says_something(name) {
        return "Device".to_owned();
    }
    let n: String = name
        .chars()
        .filter(|c| !is_hidden(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_NAME_CHARS)
        .collect();
    n.trim().to_owned()
}

/// Whether a name has anything to show: not only spaces, control and hidden characters.
pub fn says_something(name: &str) -> bool {
    name.chars()
        .filter(|c| !is_hidden(*c))
        .take(MAX_NAME_CHARS)
        .any(|c| !c.is_control() && !c.is_whitespace() && !is_joiner(c))
}

/// Whether a `User-Agent` is of a program that only mirrors: Ophanim, which draws a screen
/// on a wall and has no camera to share and no buttons to run the show with.
pub fn only_mirrors(agent: &str) -> bool {
    agent.starts_with("Ophanim/")
}

/// What to call a device at first, from its browser's `User-Agent`.
///
/// An iPad says it's a Mac unless asked for mobile pages, so it can come out as one.
pub fn name_from_agent(agent: &str) -> &'static str {
    let has = |s: &str| agent.contains(s);
    if has("iPhone") {
        "iPhone"
    } else if has("iPad") {
        "iPad"
    } else if has("TV") || has("Tizen") || has("Web0S") {
        "TV"
    } else if has("Android") {
        // Android's own rule: phones say Mobile, tablets don't.
        if has("Mobile") {
            "Android Phone"
        } else {
            "Android Tablet"
        }
    } else if has("CrOS") {
        "Chromebook"
    } else if has("Windows") {
        "Windows PC"
    } else if has("Macintosh") {
        "Mac"
    } else if has("Linux") {
        "Linux PC"
    } else {
        "Device"
    }
}

/// The browser a `User-Agent` is of, by its maker's name; `None` for one not known.
///
/// Most call themselves Chrome or Safari too, so theirs are looked for last.
pub fn browser_from_agent(agent: &str) -> Option<&'static str> {
    const NAMES: [(&str, &str); 11] = [
        ("Edg", "Edge"),
        ("OPR/", "Opera"),
        ("SamsungBrowser/", "Samsung Internet"),
        ("Vivaldi/", "Vivaldi"),
        ("DuckDuckGo/", "DuckDuckGo"),
        ("Firefox/", "Firefox"),
        ("FxiOS/", "Firefox"),
        ("CriOS/", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Chromium/", "Chromium"),
        ("Safari/", "Safari"),
    ];
    let known = NAMES.iter().find(|(mark, _)| agent.contains(mark));
    known.map(|(_, name)| *name)
}

/// Where a connected device is. Kept while it's connected and shown on the PC and on that
/// device only: never logged or told to another device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reached {
    pub browser: Option<&'static str>,
    pub address: IpAddr,
}

/// The browser and the address of `devices`, as one line each: the first's, and how many
/// more there are ("Chrome", "192.168.1.20 +2"). Empty when not known.
pub fn reached(devices: &[Reached]) -> (String, String) {
    let Some(first) = devices.first() else {
        return Default::default();
    };
    let mut address = first.address.to_string();
    if let more @ 1.. = devices.len() - 1 {
        address += &format!(" +{more}");
    }
    (first.browser.unwrap_or_default().to_owned(), address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_a_device_stands_is_news_once() {
        let mut devices = Devices::default();
        let id = (devices.join("Wall", TokenHash::of("t"), 0, |_| true)).unwrap();
        assert_eq!(devices.stand(id, true), Some(true));
        assert_eq!(devices.stand(id, true), None);
        assert_eq!(devices.stand(id, false), Some(false));
        let text = devices.to_toml().unwrap();
        assert!(text.contains("portrait = false"), "{text}");
    }

    #[test]
    fn a_device_that_only_mirrors_stays_so_and_only_a_mirror_keeps_a_screen() {
        let mut devices = Devices::default();
        let mut join = |name: &str| {
            let id = devices
                .join(name, TokenHash::of(name), 0, |_| false)
                .unwrap();
            devices.get_mut(id).unwrap().screen = Some("V1".into());
            id
        };
        let (phone, wall) = (join("Phone"), join("Ophanim"));
        assert!(only_mirrors("Ophanim/0.4.4") && !only_mirrors("Mozilla/5.0 Ophanim"));
        assert!(devices.set_mirrors_only(wall) && !devices.set_mirrors_only(wall));
        for role in [Role::Share, Role::Control] {
            devices.set_role(wall, role);
            devices.set_role(phone, role);
            assert_eq!(devices.get(wall).unwrap().role, Role::Watch);
            assert_eq!(devices.get(phone).unwrap().screen, None);
        }
        assert_eq!(devices.get(wall).unwrap().screen.as_deref(), Some("V1"));
        let dir = std::env::temp_dir().join(format!("seraphim-mirrors-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("seraphim.devices.toml");
        std::fs::write(&file, devices.to_toml().unwrap()).unwrap();
        let read = Devices::load(&file).devices;
        let flags: Vec<bool> = read.iter().map(|(_, d)| d.mirrors_only).collect();
        assert_eq!(flags, [false, true]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("seraphim-devices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn devices_come_back_and_no_token_is_saved() {
        let mut d = Devices::default();
        let a = d
            .join("iPad", TokenHash::of("token-a"), 100, |_| false)
            .unwrap();
        d.join("iPhone", TokenHash::of("token-b"), 100, |_| false)
            .unwrap();
        let dev = d.get_mut(a).unwrap();
        dev.role = Role::Control;
        dev.screen = Some("V1".into());
        let text = d.to_toml().unwrap();
        assert!(!text.contains("token-a"));
        let path = file("round.toml");
        crate::settings::write_atomic(&path, text.as_bytes()).unwrap();
        let back = Devices::load(&path);
        assert!(back.writable);
        let id = back.devices.find("token-a").unwrap();
        assert_eq!(back.devices.get(id), d.get(a));
        assert_eq!(back.devices.get(id).map(|d| d.role), Some(Role::Control));
        assert!(back.devices.find("token-b").is_some());
    }

    #[test]
    fn a_camera_turns_by_quarters_and_all_the_way_round() {
        let mut l = Layout::default();
        let mut seen = Vec::new();
        for _ in 0..5 {
            l = l.turned();
            seen.push(l.turns);
        }
        assert_eq!(seen, [1, 2, 3, 0, 1]);
        // From a file changed by hand.
        l.turns = u8::MAX;
        assert_eq!(l.turned().turns, 0);
    }

    #[test]
    fn a_device_that_shares_is_the_same_camera_after_a_restart() {
        let mut d = Devices::default();
        let a = d.join("Phone", TokenHash::of("a"), 0, |_| false).unwrap();
        let b = d.join("Laptop", TokenHash::of("b"), 0, |_| false).unwrap();
        d.get_mut(a).unwrap().role = Role::Share;
        let layout = Layout {
            place: Place::TopLeft,
            swapped: true,
            turns: 3,
        };
        d.get_mut(a).unwrap().layout = layout;
        assert!(d.rename_itself(b, "Notebook"));
        d.rename(a, "Stage phone");
        let path = file("shares.toml");
        crate::settings::write_atomic(&path, d.to_toml().unwrap().as_bytes()).unwrap();
        let back = Devices::load(&path).devices;
        let again = back.get(back.find("a").unwrap()).unwrap();
        // Which of them the PC named is kept too.
        assert!(!again.may_rename() && back.get(back.find("b").unwrap()).unwrap().may_rename());
        assert_eq!((again.role, again.layout), (Role::Share, layout));
        // The file of a version without it.
        let old = r#"name = "a"
token = "t"
first_seen = 0
last_seen = 0"#;
        let old: Device = toml::from_str(old).unwrap();
        assert_eq!(old.layout, Layout::default());
        assert!(old.may_rename());
        assert_eq!(again.key(), d.get(a).unwrap().key());
        assert_ne!(again.key(), d.get(b).unwrap().key());
        // It doesn't get anyone in.
        assert!(back.find(again.key()).is_none());
    }

    #[test]
    fn a_file_it_cant_read_is_moved_aside() {
        let path = file("newer.toml");
        std::fs::write(&path, "schema_version = 99\n").unwrap();
        let l = Devices::load(&path);
        assert!(l.writable && l.devices.iter().next().is_none());
        assert!(!path.exists() && path.with_file_name("newer.toml.bad").exists());
    }

    #[test]
    fn a_disconnected_device_stays_out_until_let_in() {
        let (tv, other): (IpAddr, IpAddr) = ([192, 0, 2, 7].into(), [192, 0, 2, 8].into());
        let mut d = Devices::default();
        let a = d.join("TV", TokenHash::of("t"), 0, |_| false).unwrap();
        assert!(!d.seen_at("t", tv));
        d.get_mut(a).unwrap().role = Role::Control;
        assert!(!d.keeps_out(Some("t"), tv) && !d.keeps_out(None, tv));
        d.disconnect(a);
        assert_eq!(d.find("t"), None);
        // Nor from elsewhere, nor another browser on it.
        assert!(d.keeps_out(Some("t"), other) && d.keeps_out(None, tv));
        assert!(d.keeps_out(Some("made up"), tv) && !d.keeps_out(None, other));
        // Over a restart too, with its address.
        let path = file("out.toml");
        std::fs::write(&path, d.to_toml().unwrap()).unwrap();
        let mut d = Devices::load(&path).devices;
        let (a, dev) = d.iter().next().unwrap();
        assert!(dev.is_blocked() && dev.role == Role::Watch);
        assert!(d.keeps_out(Some("t"), other) && d.keeps_out(None, tv));
        // It moved: its old address may be another's now.
        assert!(d.seen_at("t", other) && !d.seen_at("t", other));
        assert!(d.keeps_out(None, other) && !d.keeps_out(None, tv));
        d.let_in(a, 0);
        assert_eq!(d.find("t"), Some(a));
        assert!(!d.keeps_out(None, other));
    }

    #[test]
    fn one_already_in_stays_in_at_a_disconnected_ones_address() {
        let at: IpAddr = [192, 0, 2, 7].into();
        let mut d = Devices::default();
        let a = d.join("a", TokenHash::of("a"), 0, |_| false).unwrap();
        d.join("b", TokenHash::of("b"), 0, |_| false).unwrap();
        d.seen_at("a", at);
        d.disconnect(a);
        assert!(!d.keeps_out(Some("b"), at));
    }

    #[test]
    fn the_address_of_a_device_let_in_isnt_saved() {
        let mut d = Devices::default();
        d.join("a", TokenHash::of("a"), 0, |_| false).unwrap();
        d.seen_at("a", [192, 0, 2, 7].into());
        assert!(!d.to_toml().unwrap().contains("192.0.2.7"));
    }

    #[test]
    fn a_forgotten_device_may_join_again() {
        let mut d = Devices::default();
        let a = d.join("TV", TokenHash::of("t"), 0, |_| false).unwrap();
        d.disconnect(a);
        d.forget(a);
        assert_eq!(d.find("t"), None);
        assert!(!d.keeps_out(Some("t"), [192, 0, 2, 7].into()));
        // Its id isn't given to the next one.
        assert_ne!(d.join("TV", TokenHash::of("u"), 0, |_| false), Some(a));
    }

    #[test]
    fn a_full_list_takes_a_new_device_in_place_of_the_one_gone_longest() {
        let mut d = Devices::default();
        let out = d.join("out", TokenHash::of("out"), 0, |_| false).unwrap();
        d.disconnect(out);
        let here = d.join("here", TokenHash::of("here"), 1, |_| false).unwrap();
        for n in 2..MAX_DEVICES {
            let at = i64::try_from(n).unwrap();
            d.join("away", TokenHash::of(&n.to_string()), at, |_| false)
                .unwrap();
        }
        let new = |d: &mut Devices, now| d.join("new", TokenHash::of("new"), now, |id| id == here);
        // Not while all of them may only be locked phones.
        assert_eq!(new(&mut d, MAKES_ROOM_AFTER_SECS + 1), None);
        assert!(new(&mut d, MAKES_ROOM_AFTER_SECS + 2).is_some());
        // Neither the one that's here nor the one kept out, though both came before it.
        assert!(d.find("2").is_none() && d.find("3").is_some());
        assert!(d.find("here").is_some() && d.get(out).is_some());
        assert_eq!(d.iter().count(), MAX_DEVICES);
    }

    #[test]
    fn names_are_one_clean_line() {
        assert_eq!(clean_name(" a\nb\u{1b} "), "a b");
        assert_eq!(clean_name("\t"), "Device");
        // Nothing turns the text round, or makes a name look like another's.
        assert_eq!(clean_name("\u{202e}iPad\u{200b}"), "iPad");
        assert_eq!(clean_name("\u{200d}\u{feff}"), "Device");
        assert_eq!(clean_name("👩\u{200d}🚀"), "👩\u{200d}🚀");
        assert_eq!(clean_name(&"é".repeat(99)).chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn names_come_from_the_browser() {
        for (agent, name) in [
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)",
                "iPhone",
            ),
            (
                "Mozilla/5.0 (Linux; Android 15) Chrome/130 Mobile Safari",
                "Android Phone",
            ),
            (
                "Mozilla/5.0 (Linux; Android 15) Chrome/130 Safari",
                "Android Tablet",
            ),
            ("Mozilla/5.0 (SMART-TV; LINUX; Tizen 8.0)", "TV"),
            ("Mozilla/5.0 (Windows NT 10.0; Win64; x64)", "Windows PC"),
            ("curl/8", "Device"),
        ] {
            assert_eq!(name_from_agent(agent), name, "{agent}");
        }
    }

    #[test]
    fn a_browser_is_known_by_its_own_name() {
        let kit = "Mozilla/5.0 (X) AppleWebKit/537.36 (KHTML, like Gecko)";
        for (tail, name) in [
            ("Chrome/140.0.0.0 Safari/537.36", Some("Chrome")),
            ("Chrome/140.0.0.0 Safari/537.36 Edg/140.0", Some("Edge")),
            ("Chrome/140.0.0.0 Safari/537.36 OPR/120.0", Some("Opera")),
            (
                "SamsungBrowser/28.0 Chrome/130.0 Mobile Safari/537.36",
                Some("Samsung Internet"),
            ),
            ("Version/19.0 Mobile/15E148 Safari/604.1", Some("Safari")),
            ("CriOS/140.0 Mobile/15E148 Safari/604.1", Some("Chrome")),
            ("FxiOS/140.0 Mobile/15E148 Safari/605.1", Some("Firefox")),
            ("", None),
        ] {
            assert_eq!(browser_from_agent(&format!("{kit} {tail}")), name, "{tail}");
        }
        assert_eq!(
            browser_from_agent("Gecko/20100101 Firefox/140.0"),
            Some("Firefox")
        );
    }

    #[test]
    fn several_devices_say_the_first_and_how_many_more() {
        let at = |browser, last| Reached {
            browser,
            address: std::net::Ipv4Addr::new(192, 168, 1, last).into(),
        };
        let (one, two, three) = (at(Some("Chrome"), 20), at(None, 21), at(Some("Safari"), 22));
        assert_eq!(reached(&[]), (String::new(), String::new()));
        assert_eq!(reached(&[one]), ("Chrome".into(), "192.168.1.20".into()));
        assert_eq!(reached(&[one, two, three]).1, "192.168.1.20 +2");
        assert_eq!(reached(&[two]).0, "");
    }
}
