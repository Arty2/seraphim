//! Which displays the DDC/CI worker reads, and which it's kept from
//! (`seraphim_core::ddc_guard`).

use std::path::Path;

use egui::Context;
use seraphim_core::ddc::DdcState;
use seraphim_core::ddc_guard::{Blocked, Off};
use seraphim_core::model::{Monitor, MonitorKey};
use seraphim_win::ddc::Ddc;

use super::SeraphimApp;

/// Starts the worker, first turning DDC/CI off for the displays the PC went down
/// reading since the last start. `dir` is the data folder.
pub(super) fn start(ctx: &Context, dir: &Path) -> (Option<Ddc>, Off) {
    let found = seraphim_win::ddc::recover(dir);
    if found.went_down {
        tracing::error!(
            "Windows went down while Seraphim read a display's settings last time: DDC/CI \
             is off for it (Inspector, Hardware)"
        );
    }
    if found.not_saved {
        tracing::error!("couldn't save which displays DDC/CI is off for: off for this run");
    }
    let repaint = ctx.clone();
    let ddc = Ddc::start(seraphim_win::ddc::guard(dir), move || {
        repaint.request_repaint();
    })
    .inspect_err(|e| tracing::error!("DDC/CI thread: {e}"))
    .ok();
    (ddc, found.off)
}

impl SeraphimApp {
    /// Tells the worker which monitors to read.
    pub(super) fn watch_ddc(&self, monitors: &[Monitor]) {
        if let Some(ddc) = &self.ddc {
            ddc.watch(seraphim_win::ddc::targets_for(monitors, &self.ddc_off));
        }
    }

    /// The monitor's DDC/CI values, if it answered.
    pub fn ddc_of(&self, m: &Monitor) -> Option<&DdcState> {
        self.ddc_state.get(&m.key.id()).filter(|s| s.responds())
    }

    /// Why the monitor isn't used over DDC/CI, if it isn't.
    pub fn ddc_blocked(&self, m: &Monitor) -> Option<Blocked> {
        self.ddc_off.blocks(&m.key)
    }

    /// Uses DDC/CI again on `key`'s model, until the PC goes down reading it once more.
    pub(super) fn turn_on_ddc(&mut self, key: &MonitorKey) {
        self.ddc_off.turn_on(key);
        if let Err(e) = self.ddc_off.save(&self.startup.dirs.ddc_file()) {
            tracing::error!("saving which displays DDC/CI is off for: {e}");
        }
        self.watch_ddc(self.monitors());
    }
}
