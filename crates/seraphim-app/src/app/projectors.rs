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

/// The projectors, and what they last said.
#[derive(Debug)]
pub(super) struct Linked {
    /// `None` in demo mode, where nothing is sent.
    projectors: Option<Projectors>,
    /// By address.
    state: HashMap<String, Status>,
    seen: Revision,
    /// A display being connected: linked once its projector answers (by its number).
    connecting: Option<(MonitorKey, String, u64)>,
    /// A setup was loaded, its projectors to be switched on with Apply.
    waiting: Option<String>,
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
            connecting: None,
            waiting: None,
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

    /// What the projector at an address last said, or how trying it went.
    pub fn projector_status(&self, address: &str) -> Option<&Status> {
        self.linked.state.get(address)
    }

    /// The address being tried for this display.
    pub fn projector_connecting(&self, key: &MonitorKey) -> Option<&str> {
        self.linked
            .connecting
            .as_ref()
            .filter(|(k, ..)| k == key)
            .map(|(_, address, _)| address.as_str())
    }

    /// Whether the projector showing this display can go to standby: not the main display,
    /// nor the only one, which would leave nothing to work on.
    pub fn standby_allowed(&self, m: &Monitor) -> bool {
        let connected = self.monitors().iter().any(|c| c.key == m.key);
        !connected || (!m.primary && self.monitors().len() > 1)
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
                self.connect_projector(key, address.trim(), password);
            }
            Command::ForgetProjector(key) => self.forget_projector(&key),
            // Asked first, as for a display turned off over DDC/CI (Settings → Safety).
            Command::PowerProjector(key, Target::Standby)
                if self.settings.safety.confirm_disable =>
            {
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
        let Some(projectors) = &mut self.linked.projectors else {
            // The demo's projector takes any address and password.
            self.link_projector(&key, address);
            let status = crate::demo::projector(seraphim_core::pjlink::Power::On);
            self.linked.state.insert(address.to_owned(), status);
            return;
        };
        match projectors.connect(address, password) {
            Ok(ticket) => {
                self.linked.connecting = Some((key, address.to_owned(), ticket));
            }
            Err(e) => log(Err(e)),
        }
    }

    /// Remembers that this display is the projector at `address`.
    pub(crate) fn link_projector(&mut self, key: &MonitorKey, address: &str) {
        let prefs = self.settings.monitors.entry(key.id()).or_default();
        let old = prefs.projector.replace(address.to_owned());
        if let Some(old) = old.filter(|o| o != address) {
            self.let_go(&old);
        }
    }

    fn forget_projector(&mut self, key: &MonitorKey) {
        if let Some(old) = self
            .settings
            .monitors
            .get_mut(&key.id())
            .and_then(|p| p.projector.take())
        {
            self.let_go(&old);
        }
        self.settings.monitors.retain(|_, p| !p.is_empty());
    }

    /// Deletes an address's password, unless another display still is that projector.
    fn let_go(&mut self, address: &str) {
        let used =
            |p: &seraphim_core::settings::MonitorPrefs| p.projector.as_deref() == Some(address);
        if self.settings.monitors.values().any(used) {
            return;
        }
        self.linked.state.remove(address);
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
        if let Some(p) = &mut self.linked.projectors {
            log(p.power(&address, target));
        } else {
            let status = self.linked.state.entry(address).or_default();
            status.phase = Phase::Switching {
                target,
                since: std::time::Instant::now(),
            };
            status.failure = None;
        }
    }

    /// A setup was picked: its projectors go on with Apply, or now when there's nothing
    /// to apply. Not when a setup is only put back as a display connects: a projector
    /// left off on purpose stays off.
    pub(super) fn setup_picked(&mut self, name: &str) {
        self.linked.waiting = Some(name.to_owned());
        if self.staging.changes(self.monitors()).is_empty() {
            self.switch_on_waiting();
        }
    }

    /// The setup picked won't be applied.
    pub(super) fn setup_dropped(&mut self) {
        self.linked.waiting = None;
    }

    /// Switches on the projectors of the setup that was picked, if it's still waiting.
    pub(super) fn switch_on_waiting(&mut self) {
        let Some(name) = self.linked.waiting.take() else {
            return;
        };
        let keys = self
            .profiles
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.to_switch_on(self.monitors(), self.settings.profiles.match_by))
            .unwrap_or_default();
        for key in keys {
            let on = self
                .projector_address(&key)
                .and_then(|a| self.projector_status(a))
                .and_then(|s| {
                    s.switching()
                        .map(|(t, _)| t.power())
                        .or_else(|| s.power_now())
                })
                == Some(Target::On.power());
            if !on {
                self.power_projector(&key, Target::On);
            }
        }
    }

    /// Each frame: takes in what the projectors said, and asks the one whose Inspector is
    /// open how it is.
    pub(super) fn update_projectors(&mut self, ctx: &Context) {
        let seen = &mut self.linked.seen;
        if let Some(s) = self.linked.projectors.as_ref().and_then(|p| p.newer(seen)) {
            self.linked.state = s;
        }
        // Answered: linked to the display when the projector took the password.
        if let Some((key, address, ticket)) = self.linked.connecting.take() {
            match self.linked.state.get(&address) {
                Some(s) if s.answered >= ticket => {
                    if s.failure.is_none() {
                        self.link_projector(&key, &address);
                    }
                }
                _ => self.linked.connecting = Some((key, address, ticket)),
            }
        }
        let shown = self.settings.ui.inspector
            && self.widget.is_none()
            && !ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let address = self
            .selected
            .as_ref()
            .filter(|_| shown)
            .and_then(|k| self.projector_address(k))
            .map(str::to_owned);
        if let Some(p) = &mut self.linked.projectors {
            log(p.watch(address.as_deref()));
        } else {
            for s in self.linked.state.values_mut() {
                if let Some((target, since)) = s.switching()
                    && since.elapsed() >= DEMO_SWITCH
                {
                    *s = crate::demo::projector(target.power());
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
