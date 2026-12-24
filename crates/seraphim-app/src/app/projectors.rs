//! Projectors over PJLink (docs/proposals/projector-power.md): which display is which
//! projector, connecting to one, and switching it on and to standby.
//!
//! A display is linked to a projector by address (`MonitorPrefs::projector`), once that
//! projector has taken the password. Any display can be: a projector behind a switcher
//! doesn't say what it is in its EDID.

use std::collections::HashMap;

use egui::Context;
use seraphim_core::model::{Monitor, MonitorKey};
use seraphim_core::projector::{Phase, Projectors, Secret, Status, Target, Timing};
use seraphim_core::published::Revision;
use seraphim_win::credentials::CredentialManager;

use super::{Command, Confirm, SeraphimApp};

/// How long the demo's made-up projector takes to switch.
const DEMO_SWITCH: std::time::Duration = std::time::Duration::from_secs(6);

/// How long quitting waits for the projectors' pictures to be back.
const UNMUTE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The projectors, and what they last said.
#[derive(Debug)]
pub(super) struct Linked {
    /// `None` in demo mode, where nothing is sent.
    projectors: Option<Projectors>,
    /// By address.
    state: HashMap<String, Status>,
    seen: Revision,
    connecting: Vec<Connecting>,
    /// Addresses no display has any more, kept while another one tries them.
    leaving: Vec<String>,
    /// What each projector's picture was last told, by address: off, or back on.
    mutes: HashMap<String, bool>,
}

/// A display being connected: linked once its projector answers.
#[derive(Debug)]
struct Connecting {
    key: MonitorKey,
    address: String,
    /// The try's number.
    ticket: u64,
    /// Not to be linked any more, whatever the answer.
    cancelled: bool,
}

impl Linked {
    pub(super) fn new(ctx: &Context, demo: bool) -> Self {
        let repaint = ctx.clone();
        Self {
            projectors: (!demo).then(|| {
                Projectors::new(CredentialManager, Timing::default(), move || {
                    repaint.request_repaint();
                })
            }),
            state: HashMap::new(),
            seen: Revision::default(),
            connecting: Vec::new(),
            leaving: Vec::new(),
            mutes: HashMap::new(),
        }
    }
}

/// Logs what couldn't be started; without the address, which is the user's.
fn log(result: std::io::Result<()>) {
    if let Err(e) = result {
        tracing::error!("projector: {e}");
    }
}

impl SeraphimApp {
    /// The address of the projector this display is, if it's linked to one.
    pub fn projector_address(&self, key: &MonitorKey) -> Option<&str> {
        self.settings.monitors.get(&key.id())?.projector.as_deref()
    }

    /// A display's short brand name. Epson's maker code is on Samsung's laptop panels too,
    /// so on one that isn't connected it's said once it's linked to a projector.
    pub fn brand(&self, m: &Monitor) -> String {
        let epson = m.key.pnp_id == seraphim_core::projector::EPSON_PNP
            && self.projector_address(&m.key).is_some();
        if epson { "Epson".into() } else { m.brand() }
    }

    /// What the projector at an address last said, or how trying it went.
    pub fn projector_status(&self, address: &str) -> Option<&Status> {
        self.linked.state.get(address)
    }

    /// Whether the sound output is a projector whose sound is off with its picture (A/V
    /// mute): silent whatever Windows' own mute says.
    pub fn projector_silences_sound(&self) -> bool {
        self.audio_state
            .as_ref()
            .and_then(|s| s.default_output())
            .and_then(|o| seraphim_core::audio::monitor_for(o, self.monitors()))
            .and_then(|m| self.projector_address(&m.key))
            .and_then(|a| self.projector_status(a))
            .is_some_and(|s| s.muted == Some(true))
    }

    /// The address being tried for this display.
    pub fn projector_connecting(&self, key: &MonitorKey) -> Option<&str> {
        self.linked
            .connecting
            .iter()
            .find(|c| &c.key == key && !c.cancelled)
            .map(|c| c.address.as_str())
    }

    /// Whether this display (with every other its projector shows) can go to standby: not
    /// when it's the main one, unless one that stays on duplicates it, nor when it's the
    /// last, which would leave nothing to work on.
    pub fn standby_allowed(&self, m: &Monitor) -> bool {
        let address = self.projector_address(&m.key);
        let (off, left): (Vec<&Monitor>, Vec<&Monitor>) = self.monitors().iter().partition(|c| {
            c.key == m.key || (address.is_some() && self.projector_address(&c.key) == address)
        });
        // Windows has either of a duplicated pair as the source, and that one as primary.
        let still_seen = |p: &Monitor| (left.iter()).any(|l| l.shown_number() == p.shown_number());
        off.is_empty()
            || (!left.is_empty() && off.iter().filter(|m| m.primary).all(|p| still_seen(p)))
    }

    /// Whether the current setup switches this display on with it; `None` when it isn't
    /// in the setup.
    pub fn switched_on_with_setup(&self, key: &MonitorKey) -> Option<bool> {
        let p = self.active_profile()?;
        self.setup_entry(p, key).map(|i| p.displays[i].power_on)
    }

    /// Which of the setup's displays this one is.
    fn setup_entry(&self, p: &seraphim_core::profiles::Profile, key: &MonitorKey) -> Option<usize> {
        let monitors = self.monitors();
        seraphim_core::profiles::match_monitors(p, monitors, self.settings.profiles.match_by)
            .pairs
            .iter()
            .find(|&&(_, mi)| &monitors[mi].key == key)
            .map(|&(pi, _)| pi)
            .or_else(|| p.displays.iter().position(|d| &d.key == key))
    }

    /// Carries out the commands about projectors.
    pub(super) fn projector_command(&mut self, command: Command) {
        match command {
            Command::ConnectProjector(key, address, password) => {
                // One spelling of a name, whichever way it's typed.
                self.connect_projector(key, &address.trim().to_lowercase(), password);
            }
            Command::CancelProjector(key) => self.cancel_connecting(&key),
            Command::ForgetProjector(key) => self.forget_projector(&key),
            // Always asked first: it takes minutes to undo.
            Command::PowerProjector(key, Target::Standby) => {
                self.confirm = Some(Confirm::ProjectorStandby(key));
            }
            Command::PowerProjector(key, target) => self.power_projector(&key, target),
            Command::SwitchOnWithSetup(key, on) => {
                let Some(i) = self
                    .active_profile()
                    .and_then(|p| self.setup_entry(p, &key))
                else {
                    return;
                };
                self.edit_active_profile(|p| {
                    p.displays.get_mut(i).is_some_and(|d| {
                        let changed = d.power_on != on;
                        d.power_on = on;
                        changed
                    })
                });
            }
            _ => {}
        }
    }

    fn connect_projector(&mut self, key: MonitorKey, address: &str, password: Secret) {
        if address.is_empty() {
            return;
        }
        self.cancel_connecting(&key);
        let Some(projectors) = &mut self.linked.projectors else {
            // The demo's projector takes any address and password.
            self.link_projector(&key, address);
            let status = crate::demo::projector(seraphim_core::pjlink::Power::On);
            self.linked.state.insert(address.to_owned(), status);
            return;
        };
        match projectors.connect(address, password) {
            Ok(ticket) => {
                self.linked.connecting.push(Connecting {
                    key,
                    address: address.to_owned(),
                    ticket,
                    cancelled: false,
                });
            }
            Err(e) => log(Err(e)),
        }
    }

    /// The display being connected has another key now: its projector goes to that one.
    pub(super) fn rekey_connecting(&mut self, from: &MonitorKey, to: &MonitorKey) {
        for c in self.linked.connecting.iter_mut().filter(|c| &c.key == from) {
            c.key = to.clone();
        }
    }

    fn cancel_connecting(&mut self, key: &MonitorKey) {
        for c in &mut self.linked.connecting {
            c.cancelled |= &c.key == key;
        }
    }

    /// Links the displays whose projectors took the password.
    fn take_answers(&mut self) {
        let state = &self.linked.state;
        let (mut done, still): (Vec<_>, Vec<_>) = std::mem::take(&mut self.linked.connecting)
            .into_iter()
            .partition(|c| {
                state
                    .get(&c.address)
                    .is_some_and(|s| s.answered >= c.ticket)
            });
        self.linked.connecting = still;
        // The cancelled last: another try may have linked the same projector.
        done.sort_by_key(|c| c.cancelled);
        for c in done {
            let took = self
                .projector_status(&c.address)
                .is_some_and(|s| s.refused.is_none());
            if took && !c.cancelled {
                self.link_projector(&c.key, &c.address);
            } else if took
                && !self
                    .linked
                    .connecting
                    .iter()
                    .any(|o| o.address == c.address)
            {
                // Its password was stored all the same.
                self.let_go(&c.address);
            } else if self.linked.leaving.contains(&c.address) {
                self.let_go(&c.address);
            }
        }
    }

    /// A projector no longer this display's has nothing to turn its picture back on.
    fn unmute_before_unlinking(&mut self, key: &MonitorKey) {
        if let Some(address) = self.projector_address(key).map(str::to_owned)
            && self.muted_with_blackout(&address)
        {
            self.mute_projector(&address, false);
        }
    }

    /// Remembers that this display is the projector at `address`.
    pub(crate) fn link_projector(&mut self, key: &MonitorKey, address: &str) {
        if self.projector_address(key).is_some_and(|a| a != address) {
            self.unmute_before_unlinking(key);
        }
        let prefs = self.settings.monitors.entry(key.id()).or_default();
        let old = prefs.projector.replace(address.to_owned());
        if old.as_deref() != Some(address) {
            prefs.projector_muted = false;
        }
        if let Some(old) = old.filter(|o| o != address) {
            self.let_go(&old);
        }
        self.rekey_in_setup(key);
    }

    /// The current setup's entry for this display gets its key, by which its projector is
    /// found once it's off.
    fn rekey_in_setup(&mut self, key: &MonitorKey) {
        let Some(old) = self
            .active_profile()
            .and_then(|p| Some(p.displays[self.setup_entry(p, key)?].key.clone()))
            .filter(|old| old != key)
        else {
            return;
        };
        self.edit_active_profile(|p| {
            p.rekey(&old, key);
            true
        });
    }

    /// The displays read now: one whose key gained its port, as an identical one arrived,
    /// is still the projector it was.
    pub(super) fn follow_projectors(&mut self, now: &[Monitor]) {
        let moved: Vec<(MonitorKey, MonitorKey)> = self
            .monitors()
            .iter()
            .filter(|was| self.projector_address(&was.key).is_some())
            .filter_map(|was| {
                let m = seraphim_core::model::follow(was, now)?;
                // Not another one with the same serial that was there already.
                let new = !self.monitors().iter().any(|o| o.key == m.key);
                new.then(|| (was.key.clone(), m.key.clone()))
            })
            .collect();
        // One being connected too.
        let connecting: Vec<_> = (self.linked.connecting.iter())
            .filter_map(|c| {
                let was = self.monitors().iter().find(|was| was.key == c.key)?;
                let m = seraphim_core::model::follow(was, now)?;
                Some((c.key.clone(), m.key.clone()))
            })
            .collect();
        for (from, to) in connecting {
            self.rekey_connecting(&from, &to);
        }
        for (from, to) in moved {
            // The setups too: once it's off, it's found by the key they have.
            let has = |p: &&seraphim_core::profiles::Profile| {
                p.displays.iter().any(|d| d.key == from) && !p.displays.iter().any(|d| d.key == to)
            };
            let setups: Vec<_> = self.profiles.iter().filter(has).cloned().collect();
            for mut p in setups {
                p.rekey(&from, &to);
                self.store_profile(p);
            }
            let Some(p) = self.settings.monitors.get_mut(&from.id()) else {
                continue;
            };
            let projector = seraphim_core::settings::MonitorPrefs {
                projector: p.projector.take(),
                projector_muted: std::mem::take(&mut p.projector_muted),
                ..Default::default()
            };
            let to = self.settings.monitors.entry(to.id()).or_default();
            if let Some(unused) = to.take_projector(projector) {
                self.let_go(&unused);
            }
        }
    }

    /// Every projector let go, with its picture back on and its password deleted: before the
    /// settings that name them go.
    pub(super) fn forget_projectors(&mut self) {
        for address in std::mem::take(&mut self.linked.connecting) {
            self.linked.connecting.push(Connecting {
                cancelled: true,
                ..address
            });
        }
        let mut gone = Vec::new();
        for p in self.settings.monitors.values_mut() {
            let muted = std::mem::take(&mut p.projector_muted);
            gone.extend(p.projector.take().map(|a| (a, muted)));
        }
        for (address, muted) in gone {
            if muted {
                self.mute_projector(&address, false);
            }
            self.let_go(&address);
        }
    }

    pub(super) fn forget_projector(&mut self, key: &MonitorKey) {
        self.cancel_connecting(key);
        self.unmute_before_unlinking(key);
        let old = self.settings.monitors.get_mut(&key.id()).and_then(|p| {
            p.projector_muted = false;
            p.projector.take()
        });
        if let Some(old) = old {
            self.let_go(&old);
        }
        self.settings.monitors.retain(|_, p| !p.is_empty());
    }

    /// A projector's picture goes off once its screen is all black (a fade at its end), and
    /// back on as soon as the blackout starts to go. Follows the blackouts themselves, so
    /// whatever sets one does it: the eye, FTB, panic, a phone, `seraphim-cli`.
    fn mute_with_blackouts(&mut self) {
        if !cfg!(feature = "apply") {
            return;
        }
        // By address: dark when every connected display it shows is. One turned off that
        // shows no display any more is turned back on: it may show something else.
        let mut dark: HashMap<String, bool> = HashMap::new();
        let mut flagged: Vec<String> = Vec::new();
        for p in self.settings.monitors.values_mut() {
            let Some(a) = p.projector.as_deref().filter(|_| p.projector_muted) else {
                continue;
            };
            let back = self.linked.state.get(a).and_then(|s| s.muted) == Some(false);
            if back && self.linked.mutes.get(a) == Some(&false) {
                p.projector_muted = false;
            } else {
                flagged.push(a.to_owned());
            }
        }
        for m in self.monitors() {
            if let Some(a) = self.projector_address(&m.key) {
                let black = !self.task_manager
                    && self.is_blacked_out(&m.gdi_name)
                    && self.blackout_level(&m.gdi_name) >= 1.0;
                let all = dark.entry(a.to_owned()).or_insert(true);
                *all = *all && black;
            }
        }
        for a in &flagged {
            dark.entry(a.clone()).or_insert(false);
        }
        self.linked.mutes.retain(|a, _| dark.contains_key(a));
        for (address, on) in dark {
            let told = self.linked.mutes.get(&address) == Some(&on);
            if !told && (on || flagged.contains(&address)) {
                self.mute_projector(&address, on);
            }
        }
    }

    /// Whether Seraphim turned this projector's picture off with a blackout.
    fn muted_with_blackout(&self, address: &str) -> bool {
        self.settings
            .monitors
            .values()
            .any(|p| p.projector_muted && p.projector.as_deref() == Some(address))
    }

    fn mute_projector(&mut self, address: &str, on: bool) {
        tracing::info!(on, "A/V mute, with the blackout");
        self.linked.mutes.insert(address.to_owned(), on);
        // Until the projector says it's back on, this one still has to be.
        for p in self.settings.monitors.values_mut().filter(|_| on) {
            if p.projector.as_deref() == Some(address) {
                p.projector_muted = true;
            }
        }
        if let Some(p) = &mut self.linked.projectors {
            log(p.mute(address, on));
        } else if let Some(s) = self.linked.state.get_mut(address) {
            s.muted = Some(on);
        }
    }

    /// Before Seraphim ends, and its blackouts with it: the pictures back on. One that
    /// doesn't answer in time is tried again by the next run. Handed over to an updated
    /// copy, they're that one's, which may have its blackouts back already.
    pub(super) fn unmute_projectors(&mut self) {
        let handed_over = self.handed_over;
        let mut muted: Vec<String> = self
            .settings
            .monitors
            .values()
            .filter(|p| p.projector_muted)
            .filter_map(|p| p.projector.clone())
            .collect();
        muted.sort();
        muted.dedup();
        let Some(projectors) = self.linked.projectors.as_mut() else {
            return;
        };
        projectors.finish_forgetting(UNMUTE_WAIT);
        if muted.is_empty() || handed_over {
            return;
        }
        if projectors.unmute_all(&muted, UNMUTE_WAIT) {
            for p in self.settings.monitors.values_mut() {
                p.projector_muted = false;
            }
        } else {
            tracing::warn!("a projector's picture may still be off (A/V mute)");
        }
    }

    /// Deletes an address's password, unless another display still is that projector.
    pub(super) fn let_go(&mut self, address: &str) {
        let used =
            |p: &seraphim_core::settings::MonitorPrefs| p.projector.as_deref() == Some(address);
        self.linked.leaving.retain(|a| a != address);
        if self.settings.monitors.values().any(used) {
            return;
        }
        let mut tried = self.linked.connecting.iter().filter(|c| !c.cancelled);
        if tried.any(|c| c.address == address) {
            self.linked.leaving.push(address.to_owned());
            return;
        }
        self.linked.state.remove(address);
        self.linked.mutes.remove(address);
        if let Some(p) = &mut self.linked.projectors {
            log(p.forget(address));
        }
    }

    /// Switches a linked projector (in builds with Apply).
    pub(super) fn power_projector(&mut self, key: &MonitorKey, target: Target) {
        if !cfg!(feature = "apply") {
            return;
        }
        let Some(address) = self.projector_address(key).map(str::to_owned) else {
            return;
        };
        tracing::info!(?target, "switching a projector");
        if target == Target::Standby {
            self.keep_in_setup(key);
        }
        // Switching ends A/V mute: told again if the blackout is still there.
        self.linked.mutes.remove(&address);
        if let Some(p) = &mut self.linked.projectors {
            log(p.power(&address, target));
        } else {
            let status = self.linked.state.entry(address).or_default();
            status.phase = Phase::Switching {
                target,
                since: std::time::Instant::now(),
            };
            status.failure = None;
            status.muted = None;
        }
    }

    /// Windows drops a projector in standby: in the current setup, it keeps its place on
    /// the canvas, with the button that switches it back on. With no setup, today's
    /// displays are saved as one.
    fn keep_in_setup(&mut self, key: &MonitorKey) {
        self.save_setup_if_none();
        // Taking over a planned display, still in the Queue: done now, as the match goes
        // with the display.
        if self.settle_match(key) {
            return;
        }
        let Some(p) = self.active_profile() else {
            return;
        };
        if self.setup_entry(p, key).is_some() {
            self.rekey_in_setup(key);
            return;
        }
        let monitors = self.monitors();
        let (dx, dy) = p.offset(monitors, self.settings.profiles.match_by);
        let today = seraphim_core::profiles::Profile::from_current(&p.name, monitors);
        let Some(mut d) = today.displays.into_iter().find(|d| &d.key == key) else {
            return;
        };
        d.x -= dx;
        d.y -= dy;
        // Its source as the setup has it.
        let source = d
            .mirror_of
            .as_ref()
            .and_then(|k| self.setup_entry(p, k))
            .map(|i| p.displays[i].key.clone());
        d.mirror_of = source.or(d.mirror_of);
        self.edit_active_profile(|p| {
            p.displays.push(d);
            true
        });
    }

    /// A setup was picked: its projectors go on with Apply, or now when there's nothing
    /// to apply. Not when a setup is only put back as a display connects: a projector
    /// left off on purpose stays off.
    pub(super) fn setup_picked(&mut self, name: &str) {
        self.staging.pick(name);
        if self.staging.changes(self.monitors()).is_empty() {
            self.switch_on_waiting();
        }
    }

    /// Switches on the projectors of the setup that was picked, if it's still waiting.
    pub(super) fn switch_on_waiting(&mut self) {
        let Some(name) = self.staging.take_picked() else {
            return;
        };
        let keys = self
            .profiles
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.to_switch_on(self.monitors(), self.settings.profiles.match_by))
            .unwrap_or_default();
        // One projector may show more than one of them.
        let mut told: Vec<String> = Vec::new();
        for key in keys {
            let Some(address) = self.projector_address(&key).map(str::to_owned) else {
                continue;
            };
            if told.contains(&address) {
                continue;
            }
            let on = self.projector_status(&address).and_then(|s| {
                s.switching()
                    .map(|(t, _)| t.power())
                    .or_else(|| s.power_now())
            }) == Some(Target::On.power());
            if !on {
                self.power_projector(&key, Target::On);
            }
            told.push(address);
        }
    }

    /// Each frame: takes in what the projectors said, and asks those on screen (the
    /// Inspector's, the canvas's, the widget's) how they are.
    pub(super) fn update_projectors(&mut self, ctx: &Context) {
        let seen = &mut self.linked.seen;
        if let Some(s) = self.linked.projectors.as_ref().and_then(|p| p.newer(seen)) {
            self.linked.state = s;
        }
        self.take_answers();
        // Every change of the setup picked was taken back by hand.
        if self.staging.picked().is_some() && self.staging.changes(self.monitors()).is_empty() {
            self.staging.take_picked();
        }
        self.mute_with_blackouts();
        let visible = !self.hidden && !ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        // The widget and the canvas say which connected ones are off; the Inspector, how its
        // own is.
        let canvas = self.settings.ui.view == seraphim_core::settings::View::Graphical;
        let keys: Vec<&MonitorKey> = if !visible {
            Vec::new()
        } else if self.widget.is_some() {
            let tiles = self.monitors().iter().filter(|m| m.mirror_of.is_none());
            tiles.map(|m| &m.key).collect()
        } else {
            let open = self.settings.ui.inspector_open();
            let tiles = self.monitors().iter().filter(|m| m.mirror_of.is_none());
            let own = self.selected.iter().filter(|_| open);
            // The selected one may be in twice: it's asked once all the same.
            (tiles.filter(|_| canvas).map(|m| &m.key))
                .chain(own)
                .collect()
        };
        let watched: Vec<String> = (keys.into_iter())
            .filter_map(|k| self.projector_address(k).map(str::to_owned))
            .collect();
        if let Some(p) = &mut self.linked.projectors {
            let watched: Vec<&str> = watched.iter().map(String::as_str).collect();
            log(p.watch(&watched));
        } else {
            for s in self.linked.state.values_mut() {
                if let Some((target, since)) = s.switching()
                    && since.elapsed() >= DEMO_SWITCH
                {
                    *s = crate::demo::projector(target.power());
                } else if s.power.is_some() {
                    // Still there: what it said doesn't get old.
                    s.heard = Some(std::time::Instant::now());
                }
            }
        }
        // The seconds shown beside one that's switching.
        if self.linked.state.values().any(|s| s.switching().is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Demo mode: what a linked projector says.
    pub(crate) fn set_projector_status(&mut self, address: &str, status: Status) {
        self.linked.state.insert(address.to_owned(), status);
    }
}
