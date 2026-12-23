//! Staged changes (PLAN.md §1 "Editing", §6 "Apply with keep-or-revert").
//!
//! The canvas and inspector edit a target [`MonitorSetup`] per monitor;
//! [`Staging::changes`] diffs it against what's connected for the Staged list and "Apply
//! will change". Nothing here touches Windows; applying lives in `seraphim-win` and is
//! switched off until it has been tested on real hardware.

use crate::layout::{normalize, snap_drop};
use crate::model::{IRect, Mode, Monitor, MonitorKey, Rotation, same_rate};
use crate::profiles::{Profile, ProfileDisplay, match_monitors};
use crate::settings::MatchBy;

/// What one monitor should become.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MonitorSetup {
    pub key: MonitorKey,
    pub number: u32,
    /// Desktop rectangle (size follows mode and rotation).
    pub rect: IRect,
    pub primary: bool,
    /// Mode in desktop orientation (portrait modes are tall).
    pub mode: Mode,
    pub rotation: Rotation,
    pub scale_pct: Option<u16>,
    /// `None` when the monitor can't do HDR.
    pub hdr: Option<bool>,
    pub mirror_of: Option<MonitorKey>,
}

/// One display's staged edits, lost to a disconnect ([`Staging::lost_to`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LostEdits {
    /// As it was connected.
    was: MonitorSetup,
    staged: MonitorSetup,
}

impl LostEdits {
    /// Whether what they need is connected: the display, and the one it's to duplicate.
    pub fn can_return(&self, current: &[Monitor]) -> bool {
        let here = |k: &MonitorKey| current.iter().any(|m| &m.key == k);
        here(&self.staged.key) && self.staged.mirror_of.as_ref().is_none_or(here)
    }
}

impl MonitorSetup {
    /// The setup a connected monitor has now (`all` resolves its mirror source).
    pub fn from_monitor(m: &Monitor, all: &[Monitor]) -> Self {
        Self {
            key: m.key.clone(),
            number: m.number,
            rect: m.rect,
            primary: m.primary,
            mode: m.mode,
            rotation: m.rotation,
            scale_pct: m.scale_pct,
            hdr: m.color.hdr_supported.then_some(m.color.hdr_enabled),
            mirror_of: m
                .mirror_of
                .and_then(|n| all.iter().find(|o| o.number == n && o.mirror_of.is_none()))
                .map(|o| o.key.clone()),
        }
    }
}

/// One staged change, for the Staged list. Removing it reverts just that.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Position {
        key: MonitorKey,
        from: (i32, i32),
        to: (i32, i32),
    },
    Primary {
        key: MonitorKey,
    },
    Mode {
        key: MonitorKey,
        from: Mode,
        to: Mode,
    },
    Orientation {
        key: MonitorKey,
        from: Rotation,
        to: Rotation,
    },
    Scale {
        key: MonitorKey,
        from: Option<u16>,
        to: Option<u16>,
    },
    Hdr {
        key: MonitorKey,
        on: bool,
    },
    Mirror {
        key: MonitorKey,
        of: Option<MonitorKey>,
    },
    /// A monitor of the current profile that isn't connected, to be taken out of it.
    Forget {
        key: MonitorKey,
    },
    /// A monitor of the current profile that isn't connected, moved this far from where
    /// the profile keeps it: Apply moves it there in the profile, for when it's back.
    Relocate {
        key: MonitorKey,
        by: (i32, i32),
    },
    /// An anticipated monitor (`key`, called `name`) to be added to the current profile.
    Plan {
        key: MonitorKey,
        name: String,
    },
    /// A connected monitor (`key`) taking over the current profile's anticipated
    /// `placeholder`.
    Match {
        key: MonitorKey,
        placeholder: MonitorKey,
    },
    /// Settings for a monitor of the current profile that isn't connected (its mode,
    /// orientation, scale, HDR, duplicate, primary): saved in the profile on Apply and
    /// applied once when it connects.
    Prepare {
        key: MonitorKey,
    },
}

impl Change {
    /// The monitor the change is for.
    pub fn key(&self) -> &MonitorKey {
        match self {
            Change::Position { key, .. }
            | Change::Primary { key }
            | Change::Mode { key, .. }
            | Change::Orientation { key, .. }
            | Change::Scale { key, .. }
            | Change::Hdr { key, .. }
            | Change::Mirror { key, .. }
            | Change::Forget { key }
            | Change::Relocate { key, .. }
            | Change::Plan { key, .. }
            | Change::Match { key, .. }
            | Change::Prepare { key } => key,
        }
    }

    /// Changes that reshape the tile (orientation, resolution).
    pub fn reshapes(&self) -> bool {
        matches!(self, Change::Mode { from, to, .. } if (from.width, from.height) != (to.width, to.height))
            || matches!(self, Change::Orientation { from, to, .. } if from.is_portrait() != to.is_portrait())
    }
}

/// The setup being edited: a target per connected monitor.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Staging {
    target: Vec<MonitorSetup>,
    /// Each monitor's mode, scale and offered scales now, to tell which scales a staged
    /// mode offers.
    now: Vec<NowScale>,
    /// Where each monitor was last put on purpose (dragged, nudged, moved along with a
    /// neighbour), as opposed to where overlap pushed it: a resize that frees that spot
    /// again puts it back.
    placed: Vec<(MonitorKey, (i32, i32))>,
    /// Earlier states, newest last, for Undo (only edits made through [`Staging::edit`]).
    undo: Vec<Snapshot>,
    /// States Undo went back from, newest last, for Redo; a new edit clears them.
    redo: Vec<Snapshot>,
    /// Monitors that aren't connected, to be taken out of the current profile on Apply.
    forgotten: Vec<MonitorKey>,
    /// Monitors that aren't connected, moved (this far from the profile's place for
    /// them) on the canvas: moved in the current profile on Apply.
    relocated: Vec<(MonitorKey, (i32, i32))>,
    /// Anticipated monitors to be added to the current profile on Apply, where it keeps
    /// its monitors.
    planned: Vec<ProfileDisplay>,
    /// (anticipated monitor of the current profile, the connected monitor taking it over),
    /// done in the profile on Apply.
    matched: Vec<(MonitorKey, MonitorKey)>,
    /// Monitors of the current profile that aren't connected, with settings changed for
    /// when they connect: written over the profile's entries on Apply.
    prepared: Vec<ProfileDisplay>,
    /// The setup a person picked, staged and not applied yet.
    picked: Option<String>,
}

/// One state of the staged setup, for Undo and Redo.
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    target: Vec<MonitorSetup>,
    placed: Vec<(MonitorKey, (i32, i32))>,
    forgotten: Vec<MonitorKey>,
    relocated: Vec<(MonitorKey, (i32, i32))>,
    planned: Vec<ProfileDisplay>,
    matched: Vec<(MonitorKey, MonitorKey)>,
    prepared: Vec<ProfileDisplay>,
    picked: Option<String>,
}

/// How many steps Undo keeps: far more than anyone clicks back through, and a few
/// hundred kilobytes at most.
const UNDO_STEPS: usize = 200;

/// A connected monitor's mode and scales, as Windows reports them now.
#[derive(Debug, Clone, PartialEq)]
struct NowScale {
    key: MonitorKey,
    mode: Mode,
    scale: Option<u16>,
    options: Vec<u16>,
}

impl Staging {
    /// Staging that matches what's connected: no changes yet.
    pub fn new(current: &[Monitor]) -> Self {
        Self {
            target: current
                .iter()
                .map(|m| MonitorSetup::from_monitor(m, current))
                .collect(),
            now: Self::now_scales(current),
            placed: current
                .iter()
                .map(|m| (m.key.clone(), (m.rect.x, m.rect.y)))
                .collect(),
            undo: Vec::new(),
            redo: Vec::new(),
            forgotten: Vec::new(),
            relocated: Vec::new(),
            planned: Vec::new(),
            matched: Vec::new(),
            prepared: Vec::new(),
            picked: None,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            target: self.target.clone(),
            placed: self.placed.clone(),
            forgotten: self.forgotten.clone(),
            relocated: self.relocated.clone(),
            planned: self.planned.clone(),
            matched: self.matched.clone(),
            prepared: self.prepared.clone(),
            picked: self.picked.clone(),
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.target = s.target;
        self.placed = s.placed;
        self.forgotten = s.forgotten;
        self.relocated = s.relocated;
        self.planned = s.planned;
        self.matched = s.matched;
        self.prepared = s.prepared;
        self.picked = s.picked;
    }

    /// Remembers the setup a person picked, which is staged, until [`Self::take_picked`].
    /// Undo and Redo go past it as past the rest.
    pub fn pick(&mut self, setup: &str) {
        self.picked = Some(setup.to_owned());
    }

    /// The setup picked, if it's still what's staged.
    pub fn picked(&self) -> Option<&str> {
        self.picked.as_deref()
    }

    /// Takes the setup picked: applied, or dropped. Undo doesn't bring it back.
    pub fn take_picked(&mut self) -> Option<String> {
        for s in self.undo.iter_mut().chain(&mut self.redo) {
            s.picked = None;
        }
        self.picked.take()
    }

    /// A setup got another name.
    pub fn rename_picked(&mut self, from: &str, to: &str) {
        let steps = self.undo.iter_mut().chain(&mut self.redo);
        for p in std::iter::once(&mut self.picked).chain(steps.map(|s| &mut s.picked)) {
            if p.as_deref() == Some(from) {
                *p = Some(to.to_owned());
            }
        }
    }

    /// Makes an edit (a drag, a new mode, Unstage, ...) one step for Undo: when `f`
    /// changes the staged setup, the setup from before goes on the Undo list and Redo is
    /// cleared.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.snapshot();
        let r = f(self);
        // Moved as a whole (one monitor dragged, then put back with the primary at 0, 0
        // when applied): nothing to undo.
        if normalized(&self.target) != normalized(&before.target)
            || self.forgotten != before.forgotten
            || self.relocated != before.relocated
            || self.planned != before.planned
            || self.matched != before.matched
            || self.prepared != before.prepared
        {
            self.undo.push(before);
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        r
    }

    /// Undoes the last edit. Returns false when there's none.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        let now = self.snapshot();
        self.redo.push(now);
        self.restore(prev);
        true
    }

    /// Does again what Undo undid. Returns false when there's nothing to redo.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let now = self.snapshot();
        self.undo.push(now);
        self.restore(next);
        true
    }

    /// Whether there's a staged edit to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there's an undone edit to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Drops every Undo and Redo step (when a monitor arrives or leaves: earlier steps
    /// would name screens that aren't there).
    pub fn forget_steps(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// Drops every staged edit, back to what's connected (Discard). As an edit, it can be
    /// undone.
    pub fn discard(&mut self, current: &[Monitor]) {
        self.edit(|s| {
            let fresh = Staging::new(current);
            s.target = fresh.target;
            s.now = fresh.now;
            s.placed = fresh.placed;
            s.forgotten.clear();
            s.relocated.clear();
            s.planned.clear();
            s.matched.clear();
            s.prepared.clear();
            s.picked = None;
        });
    }

    /// Stages adding an anticipated monitor to the current profile.
    pub fn plan(&mut self, d: ProfileDisplay) {
        self.planned.retain(|p| p.key != d.key);
        self.planned.push(d);
    }

    /// The anticipated monitors staged to be added, as the profile will keep them.
    pub fn planned(&self) -> &[ProfileDisplay] {
        &self.planned
    }

    /// Stages the connected monitor `real` taking over the anticipated `placeholder`.
    pub fn stage_match(&mut self, placeholder: &MonitorKey, real: &MonitorKey) {
        self.matched.retain(|(p, r)| p != placeholder && r != real);
        self.matched.push((placeholder.clone(), real.clone()));
    }

    /// The anticipated monitor a connected one is staged to take over, if any.
    pub fn matched_from(&self, real: &MonitorKey) -> Option<&MonitorKey> {
        self.matched.iter().find(|(_, r)| r == real).map(|(p, _)| p)
    }

    /// Whether an anticipated monitor is staged to be taken over.
    pub fn is_matched(&self, placeholder: &MonitorKey) -> bool {
        self.matched.iter().any(|(p, _)| p == placeholder)
    }

    /// Takes the staged anticipated monitors and matches off the list (Apply or Save
    /// carries them out), as [`Staging::take_forgotten`]; matches whose monitor isn't
    /// connected any more are left out.
    pub fn take_planned(
        &mut self,
        current: &[Monitor],
    ) -> (Vec<ProfileDisplay>, Vec<(MonitorKey, MonitorKey)>) {
        let planned = std::mem::take(&mut self.planned);
        let matched = std::mem::take(&mut self.matched);
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.planned
                .retain(|d| !planned.iter().any(|p| p.key == d.key));
            step.matched.retain(|m| !matched.contains(m));
        }
        let matched = matched
            .into_iter()
            .filter(|(_, r)| current.iter().any(|m| &m.key == r))
            .collect();
        (planned, matched)
    }

    /// Takes the match staged for `real` off the list, to be carried out at once: the
    /// anticipated monitor's key, and its entry when it was only staged to be added.
    pub fn take_match(
        &mut self,
        real: &MonitorKey,
    ) -> Option<(MonitorKey, Option<ProfileDisplay>)> {
        let key = self.matched_from(real)?.clone();
        self.matched.retain(|(p, _)| p != &key);
        self.relocated.retain(|(k, _)| k != &key);
        let planned =
            (self.planned.iter().position(|d| d.key == key)).map(|i| self.planned.remove(i));
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.planned.retain(|d| d.key != key);
            step.relocated.retain(|(k, _)| k != &key);
            step.matched.retain(|(p, _)| p != &key);
        }
        Some((key, planned))
    }

    /// Stages taking a monitor that isn't connected out of the current profile (a move
    /// staged for it goes: there's nothing left to move).
    pub fn forget(&mut self, key: &MonitorKey) {
        self.relocated.retain(|(k, _)| k != key);
        self.prepared.retain(|d| &d.key != key);
        // Only staged to be added: it's simply not added.
        if self.planned.iter().any(|d| &d.key == key) {
            self.planned.retain(|d| &d.key != key);
            return;
        }
        if !self.forgotten.contains(key) {
            self.forgotten.push(key.clone());
        }
    }

    /// Stages new settings for a monitor of the current profile that isn't connected:
    /// `edited` is the profile's entry (`original`) with them. One staged to be added is
    /// changed where it waits; back as the profile has it, nothing is left staged.
    pub fn prepare(&mut self, original: &ProfileDisplay, mut edited: ProfileDisplay) {
        if let Some(d) = self.planned.iter_mut().find(|d| d.key == edited.key) {
            edited.apply_on_connect = true;
            *d = edited;
            return;
        }
        self.prepared.retain(|d| d.key != edited.key);
        edited.apply_on_connect = original.apply_on_connect;
        if &edited != original {
            edited.apply_on_connect = true;
            self.prepared.push(edited);
        }
    }

    /// Queues settings taken off by [`Self::take_prepared`] again (they couldn't be saved).
    pub fn requeue_prepared(&mut self, d: ProfileDisplay) {
        self.prepared.retain(|p| p.key != d.key);
        self.prepared.push(d);
    }

    /// The settings staged for a monitor that isn't connected, if any.
    pub fn prepared_for(&self, key: &MonitorKey) -> Option<&ProfileDisplay> {
        self.prepared.iter().find(|d| &d.key == key)
    }

    /// Takes the settings staged for monitors that aren't connected off the list (Apply
    /// writes them in the profile), as [`Staging::take_relocated`]. Those of a monitor
    /// that connected meanwhile come too: they're applied to it then.
    pub fn take_prepared(&mut self) -> Vec<ProfileDisplay> {
        let all = std::mem::take(&mut self.prepared);
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.prepared
                .retain(|d| !all.iter().any(|a| a.key == d.key));
        }
        all
    }

    /// Stages a profile's settings for the connected monitor `m` (an entry saved while it
    /// wasn't connected, or one of a profile being loaded): its orientation, the nearest
    /// mode it offers, a scale it offers, HDR if it has it. Its place, duplicate and
    /// primary are left to the caller.
    fn stage_settings(&mut self, d: &ProfileDisplay, m: &Monitor) {
        let key = m.key.clone();
        self.change_rotation(&key, d.rotation, false);
        let rotated_ok =
            d.rotation.is_portrait() == self.target(&key).is_some_and(|t| t.rotation.is_portrait());
        let wanted = if rotated_ok {
            d.mode
        } else {
            Mode {
                width: d.mode.height,
                height: d.mode.width,
                ..d.mode
            }
        };
        // Only a mode it offers: a setting saved before it was seen may not be one.
        let mode = crate::model::nearest_mode(wanted, &m.modes).unwrap_or(wanted);
        self.change_mode(&key, mode, false);
        // Only a scale Windows offers this display at the staged resolution: Apply
        // can't set any other, so it would sit in the Staged list and never happen.
        if let Some(pct) = d.scale_pct
            && self.scale_choices(&key).contains(&pct)
        {
            self.set_scale(&key, pct);
        }
        if let Some(on) = d.hdr {
            self.set_hdr(&key, on);
        }
    }

    /// Stages the settings saved for `m` while it wasn't connected: as
    /// [`Self::stage_settings`], then duplicating `mirror_of` (a connected monitor) or
    /// extending, and the primary if it was to be. Kept clear of the others.
    pub fn stage_prepared(
        &mut self,
        d: &ProfileDisplay,
        m: &Monitor,
        mirror_of: Option<MonitorKey>,
    ) {
        self.stage_settings(d, m);
        let now = self.target(&m.key).and_then(|t| t.mirror_of.clone());
        if now != mirror_of && !self.stage_mirror(&m.key, mirror_of) {
            self.stage_mirror(&m.key, None);
        }
        if d.primary && self.target(&m.key).is_some_and(|t| t.mirror_of.is_none()) {
            self.set_primary(&m.key);
        }
        self.resolve(&m.key);
    }

    /// Stages moving a monitor that isn't connected by `dx`, `dy` more, in the current
    /// profile. Moved back where the profile has it, nothing is left staged.
    pub fn relocate(&mut self, key: &MonitorKey, dx: i32, dy: i32) {
        let by = self.relocated_by(key);
        let to = (by.0 + dx, by.1 + dy);
        self.relocated.retain(|(k, _)| k != key);
        if to != (0, 0) {
            self.relocated.push((key.clone(), to));
        }
    }

    /// How far a monitor that isn't connected is staged to move from where the current
    /// profile has it.
    pub fn relocated_by(&self, key: &MonitorKey) -> (i32, i32) {
        self.relocated
            .iter()
            .find(|(k, _)| k == key)
            .map_or((0, 0), |(_, by)| *by)
    }

    /// Takes the moves staged for monitors that aren't connected off the list (Apply
    /// carries them out in the profile), as [`Staging::take_forgotten`].
    pub fn take_relocated(&mut self, current: &[Monitor]) -> Vec<(MonitorKey, (i32, i32))> {
        let all = std::mem::take(&mut self.relocated);
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.relocated
                .retain(|(k, _)| !all.iter().any(|(a, _)| a == k));
        }
        all.into_iter()
            .filter(|(k, _)| !current.iter().any(|m| &m.key == k))
            .collect()
    }

    /// Whether `key` is staged to be taken out of the current profile.
    pub fn is_forgotten(&self, key: &MonitorKey) -> bool {
        self.forgotten.contains(key)
    }

    /// Takes the monitors staged to be forgotten off the list (Apply carries them out),
    /// those connected again left out. They leave the Undo and Redo steps too: done,
    /// Undo then Redo would queue them again for a profile that no longer has them.
    pub fn take_forgotten(&mut self, current: &[Monitor]) -> Vec<MonitorKey> {
        let all = std::mem::take(&mut self.forgotten);
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            step.forgotten.retain(|k| !all.contains(k));
        }
        all.into_iter()
            .filter(|k| !current.iter().any(|m| &m.key == k))
            .collect()
    }

    /// Takes every target's position as placed on purpose, after targets were replaced
    /// wholesale (a display change, Undo, a profile).
    fn sync_placed(&mut self) {
        self.placed = self
            .target
            .iter()
            .map(|t| (t.key.clone(), (t.rect.x, t.rect.y)))
            .collect();
    }

    fn remember_placed(&mut self, key: &MonitorKey, at: (i32, i32)) {
        match self.placed.iter_mut().find(|p| &p.0 == key) {
            Some(p) => p.1 = at,
            None => self.placed.push((key.clone(), at)),
        }
    }

    /// Each connected monitor's mode and scales as Windows reports them now.
    fn now_scales(current: &[Monitor]) -> Vec<NowScale> {
        current
            .iter()
            .map(|m| NowScale {
                key: m.key.clone(),
                mode: m.mode,
                scale: m.scale_pct,
                options: m.scale_options.clone(),
            })
            .collect()
    }

    /// The staged edits [`Self::reconcile`] is about to drop because a display went away:
    /// its own, and those of one staged to duplicate it.
    pub fn lost_to(&self, previous: &[Monitor], current: &[Monitor]) -> Vec<LostEdits> {
        let gone = |k: &MonitorKey| {
            previous.iter().any(|m| &m.key == k) && !current.iter().any(|m| &m.key == k)
        };
        let shift = self.shift(previous);
        previous
            .iter()
            .filter_map(|m| {
                let was = MonitorSetup::from_monitor(m, previous);
                let mut staged = self.target(&m.key)?.clone();
                staged.rect.x -= shift.0;
                staged.rect.y -= shift.1;
                staged.number = was.number;
                let lost = gone(&m.key)
                    || (staged.mirror_of != was.mirror_of
                        && staged.mirror_of.as_ref().is_some_and(gone));
                (lost && staged != was).then_some(LostEdits { was, staged })
            })
            .collect()
    }

    /// Stages `lost` again, once its display is back ([`LostEdits::can_return`]).
    ///
    /// Only what was edited; the rest stays as connected now. A new place only when it
    /// came back where it was, as it's a move from there.
    pub fn stage_again(&mut self, lost: &LostEdits, current: &[Monitor]) {
        let LostEdits { was, staged } = lost;
        let key = &staged.key;
        let Some(now) = current.iter().find(|m| &m.key == key) else {
            return;
        };
        if staged.rotation != was.rotation {
            self.change_rotation(key, staged.rotation, false);
        }
        if staged.mode != was.mode {
            self.change_mode(key, staged.mode, false);
        }
        if staged.scale_pct != was.scale_pct
            && let Some(pct) = staged.scale_pct
        {
            self.set_scale(key, pct);
        }
        if staged.hdr != was.hdr
            && let Some(on) = staged.hdr
        {
            self.set_hdr(key, on);
        }
        if staged.primary && !was.primary {
            self.set_primary(key);
        }
        if staged.mirror_of != was.mirror_of {
            self.stage_mirror(key, staged.mirror_of.clone());
        }
        let to = (staged.rect.x, staged.rect.y);
        if staged.mirror_of.is_none()
            && to != (was.rect.x, was.rect.y)
            && (now.rect.x, now.rect.y) == (was.rect.x, was.rect.y)
        {
            let shift = self.shift(current);
            let to = (to.0 + shift.0, to.1 + shift.1);
            self.remember_placed(key, to);
            if let Some(t) = self.target_mut(key) {
                (t.rect.x, t.rect.y) = to;
            }
            self.resolve(key);
        }
    }

    /// After a display change: monitors that went away lose their staged edits (their
    /// keys are returned for a notice); new ones join as they are; monitors with staged
    /// edits keep them, and the others take what's connected now (so a change made in
    /// Windows Settings doesn't show up as a staged change undoing it).
    /// `previous` is what was connected before the change.
    pub fn reconcile(&mut self, previous: &[Monitor], current: &[Monitor]) -> Vec<MonitorKey> {
        // The displays' own changes: what's staged for monitors that aren't connected isn't one of them.
        let before: Vec<Change> = self
            .changes(previous)
            .into_iter()
            .filter(|c| {
                !matches!(
                    c,
                    Change::Forget { .. }
                        | Change::Plan { .. }
                        | Change::Match { .. }
                        | Change::Prepare { .. }
                        | Change::Relocate { .. }
                )
            })
            .collect();
        // Connected again: nothing to take out of the profile, nor to move in it.
        self.forgotten
            .retain(|k| !current.iter().any(|m| &m.key == k));
        self.relocated
            .retain(|(k, _)| !current.iter().any(|m| &m.key == k));
        // A match needs its monitor connected.
        self.matched
            .retain(|(_, r)| current.iter().any(|m| &m.key == r));
        let edited: Vec<&MonitorKey> = before.iter().map(Change::key).collect();
        // Kept (edited) targets are in staging's own coordinates; the others are about to
        // take Windows' new ones (which move when Apply puts the primary at 0, 0). Move the
        // kept ones by the same amount: staging's offset from `previous`, then how far an
        // unedited monitor moved between `previous` and `current`.
        let staged_offset = self.shift(previous);
        let frame_move = previous
            .iter()
            .filter(|p| p.mirror_of.is_none() && !edited.contains(&&p.key))
            .filter_map(|p| {
                let c = current
                    .iter()
                    .find(|c| c.key == p.key && c.mirror_of.is_none())?;
                Some((p.primary, (c.rect.x - p.rect.x, c.rect.y - p.rect.y)))
            })
            .max_by_key(|(primary, _)| *primary)
            .map(|(_, d)| d);
        let staged_primary = before.iter().find_map(|c| match c {
            Change::Primary { key } => Some(key.clone()),
            _ => None,
        });
        let mut dropped: Vec<MonitorKey> = Vec::new();
        for c in &before {
            if !current.iter().any(|m| &m.key == c.key()) && !dropped.contains(c.key()) {
                dropped.push(c.key().clone());
            }
        }
        self.target
            .retain(|t| current.iter().any(|m| m.key == t.key));
        for m in current {
            match self.target.iter_mut().find(|t| t.key == m.key) {
                Some(t) if edited.contains(&&t.key) => {
                    t.number = m.number;
                    if let Some((dx, dy)) = frame_move {
                        t.rect.x += dx - staged_offset.0;
                        t.rect.y += dy - staged_offset.1;
                    }
                }
                Some(t) => *t = MonitorSetup::from_monitor(m, current),
                None => self.target.push(MonitorSetup::from_monitor(m, current)),
            }
        }
        // One primary: the staged one if it's still here, else Windows' own.
        match staged_primary.filter(|k| self.target(k).is_some()) {
            Some(k) => self.set_primary(&k),
            None => {
                if let Some(m) = current.iter().find(|m| m.primary) {
                    self.set_primary(&m.key.clone());
                }
            }
        }
        // A mirror whose source went away is extended by Windows now: start it over from
        // what's connected rather than keep a mirror of a monitor that isn't there.
        let keys: Vec<MonitorKey> = self.target.iter().map(|t| t.key.clone()).collect();
        for t in &mut self.target {
            if t.mirror_of.as_ref().is_some_and(|k| !keys.contains(k))
                && let Some(m) = current.iter().find(|m| m.key == t.key)
            {
                *t = MonitorSetup::from_monitor(m, current);
            }
        }
        self.flatten_mirrors();
        self.now = Self::now_scales(current);
        self.sync_placed();
        // The same monitors (an Apply, a mode change): Undo and Redo keep their steps,
        // moved as Windows moved its coordinates. A monitor that arrived or left: start
        // them over, as earlier states would name screens that aren't there.
        let keys = |ms: &[Monitor]| {
            let mut k: Vec<String> = ms.iter().map(|m| m.key.id()).collect();
            k.sort_unstable();
            k
        };
        if keys(previous) == keys(current) {
            let (dx, dy) = frame_move.unwrap_or((0, 0));
            for step in self.undo.iter_mut().chain(self.redo.iter_mut()) {
                for t in &mut step.target {
                    t.rect.x += dx;
                    t.rect.y += dy;
                    if let Some(m) = current.iter().find(|m| m.key == t.key) {
                        t.number = m.number;
                    }
                }
                for (_, at) in &mut step.placed {
                    at.0 += dx;
                    at.1 += dy;
                }
            }
        } else {
            self.forget_steps();
        }
        dropped
    }

    /// Takes over `old`'s Undo and Redo steps (a setup rebuilt for the same monitors,
    /// as demo mode's Apply does).
    pub fn keep_steps_from(&mut self, old: Staging) {
        self.undo = old.undo;
        self.redo = old.redo;
        self.picked = old.picked;
    }

    /// Keeps mirroring one level deep: a monitor whose source is itself mirroring follows
    /// it to that source (or extends, if that would be itself).
    fn flatten_mirrors(&mut self) {
        for i in 0..self.target.len() {
            let Some(src) = self.target[i].mirror_of.clone() else {
                continue;
            };
            let up = self.target(&src).and_then(|t| t.mirror_of.clone());
            if let Some(up) = up {
                let to = Some(up).filter(|u| u != &self.target[i].key);
                let key = self.target[i].key.clone();
                self.set_mirror(&key, to);
            }
        }
    }

    /// Every monitor's target setup.
    pub fn targets(&self) -> &[MonitorSetup] {
        &self.target
    }

    /// One monitor's target setup.
    pub fn target(&self, key: &MonitorKey) -> Option<&MonitorSetup> {
        self.target.iter().find(|t| &t.key == key)
    }

    fn target_mut(&mut self, key: &MonitorKey) -> Option<&mut MonitorSetup> {
        self.target.iter_mut().find(|t| &t.key == key)
    }

    /// Everything that differs from `current`, monitor by monitor.
    pub fn changes(&self, current: &[Monitor]) -> Vec<Change> {
        let shift = self.shift(current);
        let mut out = Vec::new();
        for m in current {
            let Some(t) = self.target(&m.key) else {
                continue;
            };
            let now = MonitorSetup::from_monitor(m, current);
            let k = || m.key.clone();
            if t.primary && !now.primary {
                out.push(Change::Primary { key: k() });
            }
            if t.mirror_of != now.mirror_of {
                out.push(Change::Mirror {
                    key: k(),
                    of: t.mirror_of.clone(),
                });
            }
            let to = (t.rect.x - shift.0, t.rect.y - shift.1);
            if to != (now.rect.x, now.rect.y) && t.mirror_of.is_none() {
                out.push(Change::Position {
                    key: k(),
                    from: (now.rect.x, now.rect.y),
                    to,
                });
            }
            if t.rotation != now.rotation {
                out.push(Change::Orientation {
                    key: k(),
                    from: now.rotation,
                    to: t.rotation,
                });
            }
            // A pure rotation swaps the mode too; don't list that twice.
            let rotated = |m: Mode| Mode {
                width: m.height,
                height: m.width,
                ..m
            };
            let expected = if t.rotation.is_portrait() != now.rotation.is_portrait() {
                rotated(now.mode)
            } else {
                now.mode
            };
            // The driver lists whole hertz; Windows reports the exact rate it set
            // (144 Hz → 143.98 Hz), which is the same mode.
            let same_mode = t.mode.width == expected.width
                && t.mode.height == expected.height
                && same_rate(t.mode.refresh_mhz, expected.refresh_mhz);
            if !same_mode {
                out.push(Change::Mode {
                    key: k(),
                    from: expected,
                    to: t.mode,
                });
            }
            if t.scale_pct != now.scale_pct {
                out.push(Change::Scale {
                    key: k(),
                    from: now.scale_pct,
                    to: t.scale_pct,
                });
            }
            if let (Some(on), Some(was)) = (t.hdr, now.hdr)
                && on != was
            {
                out.push(Change::Hdr { key: k(), on });
            }
        }
        // A monitor that's connected again has nothing to forget.
        out.extend(
            self.forgotten
                .iter()
                .filter(|k| !current.iter().any(|m| &m.key == *k))
                .map(|k| Change::Forget { key: k.clone() }),
        );
        out.extend(
            self.relocated
                .iter()
                .filter(|(k, _)| !current.iter().any(|m| &m.key == k))
                .map(|(k, by)| Change::Relocate {
                    key: k.clone(),
                    by: *by,
                }),
        );
        out.extend(
            self.prepared
                .iter()
                .map(|d| Change::Prepare { key: d.key.clone() }),
        );
        out.extend(self.planned.iter().map(|d| Change::Plan {
            key: d.key.clone(),
            name: d.name.clone(),
        }));
        out.extend(
            self.matched
                .iter()
                .filter(|(_, r)| current.iter().any(|m| &m.key == r))
                .map(|(p, r)| Change::Match {
                    key: r.clone(),
                    placeholder: p.clone(),
                }),
        );
        out
    }

    /// Windows only cares where monitors sit relative to each other, so positions are
    /// compared after the offset most monitors share (the current primary's on a tie):
    /// dragging one monitor lists just that one as moved.
    pub fn shift(&self, current: &[Monitor]) -> (i32, i32) {
        let mut counts: Vec<((i32, i32), usize, bool)> = Vec::new();
        for m in current.iter().filter(|m| m.mirror_of.is_none()) {
            let Some(t) = self.target(&m.key).filter(|t| t.mirror_of.is_none()) else {
                continue;
            };
            let d = (t.rect.x - m.rect.x, t.rect.y - m.rect.y);
            match counts.iter_mut().find(|c| c.0 == d) {
                Some(c) => {
                    c.1 += 1;
                    c.2 |= m.primary;
                }
                None => counts.push((d, 1, m.primary)),
            }
        }
        counts
            .iter()
            .max_by_key(|c| (c.1, c.2))
            .map_or((0, 0), |c| c.0)
    }

    /// Whether nothing differs from `current`.
    pub fn is_empty(&self, current: &[Monitor]) -> bool {
        self.changes(current).is_empty()
    }

    /// Moves a monitor (already snapped by the canvas); its mirrors go with it.
    pub fn set_position(&mut self, key: &MonitorKey, x: i32, y: i32) {
        self.remember_placed(key, (x, y));
        self.move_to(key, x, y);
    }

    /// Moves a monitor and its mirrors without taking it as placed on purpose.
    fn move_to(&mut self, key: &MonitorKey, x: i32, y: i32) {
        for t in &mut self.target {
            if &t.key == key || t.mirror_of.as_ref() == Some(key) {
                t.rect.x = x;
                t.rect.y = y;
            }
        }
    }

    /// Moves a monitor by arrow keys, staying in contact (PLAN.md §1 nudge).
    pub fn nudge(&mut self, key: &MonitorKey, dx: i32, dy: i32) {
        let Some(i) = self
            .target
            .iter()
            .position(|t| &t.key == key && t.mirror_of.is_none())
        else {
            return;
        };
        let others: Vec<IRect> = self
            .target
            .iter()
            .enumerate()
            .filter(|(j, t)| *j != i && t.mirror_of.is_none())
            .map(|(_, t)| t.rect)
            .collect();
        let r = crate::layout::nudge(&others, self.target[i].rect, dx, dy);
        self.set_position(key, r.x, r.y);
    }

    /// Rectangles of the other (non-mirroring) monitors, for snapping a drag of `key`.
    pub fn others(&self, key: &MonitorKey) -> Vec<IRect> {
        self.target
            .iter()
            .filter(|t| &t.key != key && t.mirror_of.is_none())
            .map(|t| t.rect)
            .collect()
    }

    /// Makes `key` the primary monitor (and no other).
    pub fn set_primary(&mut self, key: &MonitorKey) {
        for t in &mut self.target {
            t.primary = &t.key == key;
        }
    }

    /// A new resolution / refresh rate, in desktop orientation. A staged scale the new
    /// resolution doesn't offer is dropped (back to the scale now).
    pub fn set_mode(&mut self, key: &MonitorKey, mode: Mode) {
        self.change_mode(key, mode, true);
    }

    /// [`Self::set_mode`], with or without moving the neighbours along.
    fn change_mode(&mut self, key: &MonitorKey, mode: Mode, reflow: bool) {
        let old = self.target(key).map(|t| t.rect);
        if let Some(t) = self.target_mut(key) {
            t.mode = mode;
            t.rect.w = mode.width as i32;
            t.rect.h = mode.height as i32;
        }
        let choices = self.scale_choices(key);
        let now = self.now.iter().find(|n| &n.key == key).map(|n| n.scale);
        if let (Some(t), Some(now)) = (self.target_mut(key), now)
            && let Some(&largest) = choices.last()
            && t.scale_pct.is_some_and(|s| !choices.contains(&s))
        {
            // The scale now when the new resolution offers it, else its largest step.
            t.scale_pct = now.filter(|s| choices.contains(s)).or(Some(largest));
        }
        self.reshaped(key, old, reflow);
    }

    /// The scales `key` offers at its staged resolution (see
    /// [`crate::model::scale_options_for`]); empty when Windows offers no choice.
    pub fn scale_choices(&self, key: &MonitorKey) -> Vec<u16> {
        match (self.target(key), self.now.iter().find(|n| &n.key == key)) {
            (Some(t), Some(n)) => crate::model::scale_options_for(t.mode, n.mode, &n.options),
            _ => Vec::new(),
        }
    }

    /// A new orientation; the tile (and mode) swap sides when portrait-ness changes.
    pub fn set_rotation(&mut self, key: &MonitorKey, rotation: Rotation) {
        self.change_rotation(key, rotation, true);
    }

    /// [`Self::set_rotation`], with or without moving the neighbours along.
    fn change_rotation(&mut self, key: &MonitorKey, rotation: Rotation, reflow: bool) {
        let old = self.target(key).map(|t| t.rect);
        if let Some(t) = self.target_mut(key) {
            if t.rotation.is_portrait() != rotation.is_portrait() {
                t.mode = Mode {
                    width: t.mode.height,
                    height: t.mode.width,
                    ..t.mode
                };
                t.rect.w = t.mode.width as i32;
                t.rect.h = t.mode.height as i32;
            }
            t.rotation = rotation;
        }
        self.reshaped(key, old, reflow);
    }

    /// After `key`'s tile changed size from `old`: the monitors beside and below it move
    /// along (`reflow`), then it's put clear of the rest.
    fn reshaped(&mut self, key: &MonitorKey, old: Option<IRect>, reflow: bool) {
        let Some(old) = old else {
            return;
        };
        let is_free = |t: &MonitorSetup| t.mirror_of.is_none();
        let Some(i) = self
            .target
            .iter()
            .filter(|t| is_free(t))
            .position(|t| &t.key == key)
        else {
            return;
        };
        if reflow {
            let free: Vec<(MonitorKey, IRect)> = self
                .target
                .iter()
                .filter(|t| is_free(t))
                .map(|t| (t.key.clone(), t.rect))
                .collect();
            let rects: Vec<IRect> = free.iter().map(|f| f.1).collect();
            let moved = crate::layout::reflow(&rects, i, old);
            for ((k, before), after) in free.iter().zip(moved) {
                if (before.x, before.y) != (after.x, after.y) {
                    self.set_position(k, after.x, after.y);
                }
            }
        }
        self.resolve(key);
    }

    /// Sets the scale, in percent; one the staged resolution doesn't offer is ignored.
    pub fn set_scale(&mut self, key: &MonitorKey, pct: u16) {
        let choices = self.scale_choices(key);
        if !choices.is_empty() && !choices.contains(&pct) {
            return;
        }
        if let Some(t) = self.target_mut(key) {
            t.scale_pct = Some(pct);
        }
    }

    /// Turns HDR on or off, if the monitor supports it.
    pub fn set_hdr(&mut self, key: &MonitorKey, on: bool) {
        if let Some(t) = self.target_mut(key)
            && t.hdr.is_some()
        {
            t.hdr = Some(on);
        }
    }

    /// Mirrors `key` onto `of` (it takes the source's position), or extends it again
    /// (placed touching the others).
    pub fn set_mirror(&mut self, key: &MonitorKey, of: Option<MonitorKey>) {
        let source_rect = of.as_ref().and_then(|o| self.target(o)).map(|s| s.rect);
        if let Some(t) = self.target_mut(key) {
            t.mirror_of = of;
            if let Some(r) = source_rect {
                t.rect.x = r.x;
                t.rect.y = r.y;
            }
        }
        self.resolve(key);
    }

    /// Mirrors `key` onto `of`, or extends it, keeping mirrors one level deep: `of` must
    /// be another connected monitor that isn't mirroring, and anything that mirrored `key`
    /// follows it to the new source (or extends). Returns false, changing nothing, when
    /// the mirror isn't allowed.
    pub fn stage_mirror(&mut self, key: &MonitorKey, of: Option<MonitorKey>) -> bool {
        let ok = of
            .as_ref()
            .is_none_or(|o| o != key && self.target(o).is_some_and(|t| t.mirror_of.is_none()));
        if !ok {
            return false;
        }
        let followers: Vec<MonitorKey> = self
            .target
            .iter()
            .filter(|t| t.mirror_of.as_ref() == Some(key))
            .map(|t| t.key.clone())
            .collect();
        for f in followers {
            let to = of.clone().filter(|o| o != &f);
            self.set_mirror(&f, to);
        }
        self.set_mirror(key, of);
        true
    }

    /// Reverts one change to what's connected now.
    pub fn revert(&mut self, change: &Change, current: &[Monitor]) {
        if let Change::Forget { key } = change {
            self.forgotten.retain(|k| k != key);
            return;
        }
        if let Change::Relocate { key, .. } = change {
            self.relocated.retain(|(k, _)| k != key);
            return;
        }
        if let Change::Plan { key, .. } = change {
            self.planned.retain(|d| &d.key != key);
            self.relocated.retain(|(k, _)| k != key);
            return;
        }
        if let Change::Match { key, .. } = change {
            self.matched.retain(|(_, r)| r != key);
            return;
        }
        if let Change::Prepare { key } = change {
            self.prepared.retain(|d| &d.key != key);
            return;
        }
        let Some(m) = current.iter().find(|m| &m.key == change.key()) else {
            return;
        };
        let now = MonitorSetup::from_monitor(m, current);
        match change {
            Change::Primary { .. } => {
                for t in &mut self.target {
                    t.primary = current.iter().any(|c| c.key == t.key && c.primary);
                }
            }
            Change::Position { key, .. } => {
                let d = self.shift(current);
                self.set_position(key, now.rect.x + d.0, now.rect.y + d.1);
            }
            // Through the same rules as staging one, so it never makes a mirror of a mirror.
            Change::Mirror { key, .. } => {
                self.stage_mirror(key, now.mirror_of);
            }
            Change::Orientation { key, .. } => self.set_rotation(key, now.rotation),
            Change::Mode { key, from, .. } => self.set_mode(key, *from),
            Change::Scale { key, .. } => {
                if let Some(t) = self.target_mut(key) {
                    t.scale_pct = now.scale_pct;
                }
            }
            Change::Hdr { key, .. } => {
                if let Some(t) = self.target_mut(key) {
                    t.hdr = now.hdr;
                }
            }
            Change::Forget { .. }
            | Change::Relocate { .. }
            | Change::Plan { .. }
            | Change::Match { .. }
            | Change::Prepare { .. } => {}
        }
    }

    /// Stages a whole earlier setup (History → Undo) for the monitors still connected.
    /// Returns how many monitors in it aren't connected.
    pub fn stage_setup(&mut self, setup: &[MonitorSetup]) -> usize {
        let mut missing = 0;
        for s in setup {
            match self.target_mut(&s.key) {
                Some(t) => {
                    let number = t.number;
                    *t = s.clone();
                    t.number = number;
                }
                None => missing += 1,
            }
        }
        // The setup's primary wins over a connected monitor it didn't know about.
        if let Some(p) = setup
            .iter()
            .find(|s| s.primary && self.target(&s.key).is_some())
        {
            let key = p.key.clone();
            self.set_primary(&key);
        }
        // A source that isn't connected leaves its mirror extended.
        let keys: Vec<MonitorKey> = self.target.iter().map(|t| t.key.clone()).collect();
        for t in &mut self.target {
            if t.mirror_of.as_ref().is_some_and(|k| !keys.contains(k)) {
                t.mirror_of = None;
            }
        }
        if self.target.iter().filter(|t| t.primary).count() != 1 {
            let first = self.target.iter().position(|t| t.primary).unwrap_or(0);
            for (i, t) in self.target.iter_mut().enumerate() {
                t.primary = i == first;
            }
        }
        let keys: Vec<MonitorKey> = self.target.iter().map(|t| t.key.clone()).collect();
        for k in &keys {
            self.resolve(k);
        }
        self.sync_placed();
        missing
    }

    /// The monitors as they'd be with the staged settings, for drawing.
    pub fn overlay(&self, current: &[Monitor]) -> Vec<Monitor> {
        current
            .iter()
            .map(|m| {
                let mut v = m.clone();
                if let Some(t) = self.target(&m.key) {
                    v.rect = t.rect;
                    v.primary = t.primary;
                    v.mode = t.mode;
                    v.rotation = t.rotation;
                    v.scale_pct = t.scale_pct;
                    if let Some(on) = t.hdr {
                        v.color.hdr_enabled = on;
                    }
                    v.mirror_of = t
                        .mirror_of
                        .as_ref()
                        .and_then(|k| current.iter().find(|o| &o.key == k))
                        .map(|o| o.number);
                }
                v
            })
            .collect()
    }

    /// Where each screen staged to stop duplicating would sit once it extends.
    ///
    /// Until Apply such a screen still shows the desktop it copies, so its own number
    /// can't stand on a place of its own; Identify draws this map on it instead. One map
    /// per such screen, every map the same arrangement of all screens that would extend.
    pub fn extend_maps(&self, current: &[Monitor]) -> Vec<ExtendMap> {
        let staged = self.overlay(current);
        let screens: Vec<(u32, IRect)> = staged
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| (m.number, m.rect))
            .collect();
        current
            .iter()
            .zip(&staged)
            .filter(|(now, then)| now.mirror_of.is_some() && then.mirror_of.is_none())
            .map(|(now, _)| ExtendMap {
                own: now.number,
                screens: screens.clone(),
            })
            .collect()
    }

    /// Stages what a profile stores for the monitors it knows that are connected.
    /// Monitors it doesn't mention keep their staged settings, moved clear if the
    /// profile's layout lands on them. Returns how many profile displays are missing.
    pub fn stage_profile(&mut self, profile: &Profile, current: &[Monitor], by: MatchBy) -> usize {
        // Monitors staged to leave, move in, join or be taken over in the profile that was
        // current: not this one's (an anticipated monitor's key and place are its own).
        self.forgotten.clear();
        self.relocated.clear();
        self.planned.clear();
        self.matched.clear();
        self.prepared.clear();
        let m = match_monitors(profile, current, by);
        let key_of = |pi: usize| {
            m.pairs
                .iter()
                .find(|p| p.0 == pi)
                .map(|p| current[p.1].key.clone())
        };
        for &(pi, mi) in &m.pairs {
            let d = &profile.displays[pi];
            let key = current[mi].key.clone();
            // A mirror whose source isn't connected extends instead.
            let of = d.mirror_of.as_ref().and_then(|k| {
                profile
                    .displays
                    .iter()
                    .position(|x| &x.key == k)
                    .and_then(key_of)
            });
            if let Some(t) = self.target_mut(&key) {
                t.mirror_of = of;
            }
            // Positions come from the profile: nothing reflows.
            self.stage_settings(d, &current[mi]);
        }
        for &(pi, mi) in &m.pairs {
            let d = &profile.displays[pi];
            if let Some(t) = self.target_mut(&current[mi].key) {
                t.rect.x = d.x;
                t.rect.y = d.y;
                t.primary = d.primary;
            }
        }
        self.flatten_mirrors();
        // The profile's primary wins over a connected monitor it doesn't know.
        if let Some(&(_, mi)) = m.pairs.iter().find(|p| profile.displays[p.0].primary) {
            let key = current[mi].key.clone();
            self.set_primary(&key);
        }
        // Mirrors sit on their source.
        for i in 0..self.target.len() {
            if let Some(src) = self.target[i].mirror_of.clone()
                && let Some(r) = self.target(&src).map(|t| t.rect)
            {
                self.target[i].rect.x = r.x;
                self.target[i].rect.y = r.y;
            }
        }
        if !self.target.iter().any(|t| t.primary) {
            if let Some(t) = self.target.first_mut() {
                t.primary = true;
            }
        } else if self.target.iter().filter(|t| t.primary).count() > 1 {
            let first = self.target.iter().position(|t| t.primary);
            for (i, t) in self.target.iter_mut().enumerate() {
                t.primary = Some(i) == first;
            }
        }
        for &mi in &m.extra {
            let key = current[mi].key.clone();
            self.resolve(&key);
        }
        // A missing monitor leaves a gap: close it, so the desktop stays in one piece.
        if !m.missing.is_empty() {
            for &(_, mi) in &m.pairs {
                let key = current[mi].key.clone();
                self.resolve(&key);
            }
        }
        self.sync_placed();
        m.missing.len()
    }

    /// The target desktop with the primary at (0, 0), as it would be applied.
    pub fn normalized(&self) -> Vec<MonitorSetup> {
        normalized(&self.target)
    }

    /// After a reshape: keeps the monitor touching and out of the others' way.
    fn resolve(&mut self, key: &MonitorKey) {
        let Some(i) = self.target.iter().position(|t| &t.key == key) else {
            return;
        };
        if self.target[i].mirror_of.is_some() {
            return;
        }
        let others: Vec<IRect> = self
            .target
            .iter()
            .enumerate()
            .filter(|(j, t)| *j != i && t.mirror_of.is_none())
            .map(|(_, t)| t.rect)
            .collect();
        let fits = |r: &IRect| {
            others.is_empty()
                || (!others.iter().any(|o| o.overlaps(r))
                    && others.iter().any(|o| crate::layout::touches(o, r)))
        };
        let me = self.target[i].rect;
        let key = self.target[i].key.clone();
        // Where it was put on purpose, if that's free again (a rotation undone).
        let placed = self
            .placed
            .iter()
            .find(|p| p.0 == key)
            .map(|p| IRect::new(p.1.0, p.1.1, me.w, me.h))
            .filter(|r| (r.x, r.y) != (me.x, me.y) && fits(r));
        let to = match placed {
            Some(r) => Some(r),
            None if fits(&me) => None,
            None => Some(snap_drop(&others, me, 0).0),
        };
        // Through move_to, so its mirrors move with it.
        if let Some(r) = to {
            self.move_to(&key, r.x, r.y);
        }
    }
}

/// A screen staged to go from duplicating to extending, and the arrangement it joins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtendMap {
    /// The screen's number.
    pub own: u32,
    /// Every screen that would extend once applied (this one too): number and desktop
    /// rectangle, in physical pixels.
    pub screens: Vec<(u32, IRect)>,
}

/// `target` with its primary at (0, 0), as it would be applied.
fn normalized(target: &[MonitorSetup]) -> Vec<MonitorSetup> {
    let mut out = target.to_vec();
    let mut rects: Vec<IRect> = out.iter().map(|t| t.rect).collect();
    if let Some(p) = out.iter().position(|t| t.primary) {
        normalize(&mut rects, p);
    }
    for (t, r) in out.iter_mut().zip(rects) {
        t.rect = r;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ColorState, OutputTech, TargetRef};

    fn mon(n: u32, x: i32, w: i32, h: i32) -> Monitor {
        Monitor {
            key: MonitorKey::new("DEL", 1, Some(n), None, ""),
            number: n,
            gdi_name: String::new(),
            target: TargetRef {
                adapter_luid: 1,
                target_id: n,
                source_id: n,
            },
            friendly_name: String::new(),
            device_path: String::new(),
            container_id: None,
            adapter_name: None,
            output: OutputTech::DisplayPort,
            via_usb: None,
            rect: IRect::new(x, 0, w, h),
            primary: x == 0,
            rotation: Rotation::Landscape,
            mode: Mode {
                width: w as u32,
                height: h as u32,
                refresh_mhz: 60_000,
            },
            scale_pct: Some(100),
            scale_options: vec![100, 125, 150, 175],
            mirror_of: None,
            nickname: None,
            size_override_mm: None,
            modes: Vec::new(),
            color: ColorState {
                hdr_supported: true,
                ..ColorState::default()
            },
            edid_raw: None,
            edid: None,
        }
    }

    #[test]
    fn a_picked_setup_is_undone_and_redone_with_its_changes() {
        let mut s = Staging::new(&[]);
        let plan = |n| {
            let r = crate::model::IRect::new(0, 0, 1920, 1080);
            ProfileDisplay::planned(crate::profiles::planned_key(n), "A", r, None)
        };
        s.edit(|s| s.plan(plan(1)));
        s.pick("Hall");
        s.edit(|s| s.plan(plan(2)));
        assert!(s.undo());
        assert_eq!(s.picked(), Some("Hall"), "only what came after it");
        assert!(s.undo());
        assert_eq!(s.picked(), None);
        s.rename_picked("Hall", "Main Hall");
        assert!(s.redo());
        assert_eq!(s.picked(), Some("Main Hall"));
        assert_eq!(s.take_picked().as_deref(), Some("Main Hall"));
        assert!(s.undo() && s.redo());
        assert_eq!(s.picked(), None, "applied once");
    }

    #[test]
    fn moving_a_disconnected_monitor_is_a_queued_change() {
        let now = setup();
        let gone = mon(3, 3840, 1920, 1080).key;
        let mut s = Staging::new(&now);
        s.edit(|s| s.relocate(&gone, 100, -20));
        s.edit(|s| s.relocate(&gone, 10, 0));
        let moved = Change::Relocate {
            key: gone.clone(),
            by: (110, -20),
        };
        assert_eq!(s.changes(&now), vec![moved.clone()], "the moves add up");
        let fewer = vec![now[0].clone()];
        let mut other = s.clone();
        let dropped = other.reconcile(&now, &fewer);
        assert!(!dropped.contains(&gone), "still queued, so not dropped");
        assert_eq!(other.relocated_by(&gone), (110, -20));
        assert!(s.undo());
        assert_eq!(s.relocated_by(&gone), (100, -20), "one drag a step");
        assert!(s.redo());
        s.edit(|s| s.relocate(&gone, -110, 20));
        assert!(s.is_empty(&now), "back where the profile has it");
        s.edit(|s| s.relocate(&gone, 5, 5));
        s.revert(&s.changes(&now)[0].clone(), &now);
        assert!(s.is_empty(&now), "reverted from the Queue");
        s.edit(|s| s.relocate(&gone, 5, 5));
        s.edit(|s| s.forget(&gone));
        assert_eq!(s.changes(&now), vec![Change::Forget { key: gone.clone() }]);
        s.discard(&now);
        s.edit(|s| s.relocate(&gone, 5, 5));
        let back = [now.clone(), vec![mon(3, 3840, 1920, 1080)]].concat();
        assert!(s.is_empty(&back), "connected: it's moved as a monitor");
        s.reconcile(&now, &back);
        assert_eq!(s.relocated_by(&gone), (0, 0), "plugged back in: dropped");
        s.reconcile(&back, &now);
        s.edit(|s| s.relocate(&gone, 7, 0));
        assert_eq!(s.take_relocated(&now), vec![(gone.clone(), (7, 0))]);
        assert!(s.is_empty(&now), "Apply took it");
        assert!(s.undo());
        assert!(s.is_empty(&now), "gone from the steps too");
    }

    #[test]
    fn forgetting_a_disconnected_monitor_is_a_queued_change() {
        let now = setup();
        let gone = mon(3, 3840, 1920, 1080).key;
        let mut s = Staging::new(&now);
        s.edit(|s| s.forget(&gone));
        assert_eq!(s.changes(&now), vec![Change::Forget { key: gone.clone() }]);
        assert!(s.undo(), "one step to undo");
        assert!(s.is_empty(&now));
        assert!(s.redo());
        s.revert(&Change::Forget { key: gone.clone() }, &now);
        assert!(s.is_empty(&now), "reverted from the Queue");
        s.edit(|s| s.forget(&gone));
        s.discard(&now);
        assert!(s.is_empty(&now), "Discard drops it");
        s.edit(|s| s.forget(&gone));
        let back = [now.clone(), vec![mon(3, 3840, 1920, 1080)]].concat();
        assert!(s.is_empty(&back), "connected again: nothing to forget");
        assert!(s.take_forgotten(&back).is_empty());
        s.edit(|s| s.forget(&gone));
        // A display change keeps it, and doesn't count it as dropped.
        let mut moved = now.clone();
        moved[1].rect.x = 2000;
        assert!(s.reconcile(&now, &moved).is_empty(), "nothing dropped");
        assert!(s.is_forgotten(&gone));
        s.reconcile(&moved, &now);
        // Connected again: nothing to forget, even after it's unplugged again.
        let back = [now.clone(), vec![mon(3, 3840, 1920, 1080)]].concat();
        s.reconcile(&now, &back);
        s.reconcile(&back, &now);
        assert!(!s.is_forgotten(&gone), "its plugging back in dropped it");
        s.edit(|s| s.forget(&gone));
        // Another edit after it: its Undo step remembers the removal.
        s.edit(|s| s.set_primary(&now[1].key));
        assert_eq!(s.take_forgotten(&now), vec![gone]);
        assert!(
            !s.changes(&now)
                .iter()
                .any(|c| matches!(c, Change::Forget { .. })),
            "Apply took it"
        );
        // Undo after Apply doesn't queue it again.
        assert!(s.undo());
        assert!(s.is_empty(&now), "gone from the steps too");
    }

    fn setup() -> Vec<Monitor> {
        vec![mon(1, 0, 1920, 1080), mon(2, 1920, 1920, 1080)]
    }

    #[test]
    fn a_new_resolution_drops_a_scale_it_doesnt_offer() {
        let mut uhd = mon(1, 0, 3840, 2160);
        uhd.scale_pct = Some(150);
        uhd.scale_options = vec![100, 125, 150, 175, 200, 225, 250, 300, 350];
        let cur = vec![uhd];
        let k = cur[0].key.clone();
        let mut s = Staging::new(&cur);
        s.set_scale(&k, 250);
        let fhd = Mode {
            width: 1920,
            height: 1080,
            refresh_mhz: 60_000,
        };
        s.set_mode(&k, fhd);
        // 1080p stops at 175 %: the staged 250 % goes back to the scale now.
        assert_eq!(s.target(&k).unwrap().scale_pct, Some(150));
        assert_eq!(s.scale_choices(&k), vec![100, 125, 150, 175]);
        // And a scale it doesn't offer can't be staged at that resolution.
        s.set_scale(&k, 300);
        assert_eq!(s.target(&k).unwrap().scale_pct, Some(150));
        s.set_scale(&k, 175);
        assert_eq!(s.target(&k).unwrap().scale_pct, Some(175));
        // A scale it does offer stays through a mode change.
        s.set_mode(&k, cur[0].mode);
        assert_eq!(s.target(&k).unwrap().scale_pct, Some(175));
    }

    #[test]
    fn a_new_resolution_clamps_a_current_scale_it_doesnt_offer() {
        let mut uhd = mon(1, 0, 3840, 2160);
        uhd.scale_pct = Some(250);
        uhd.scale_options = vec![100, 125, 150, 175, 200, 225, 250, 300, 350];
        let cur = vec![uhd];
        let k = cur[0].key.clone();
        let mut s = Staging::new(&cur);
        s.set_mode(
            &k,
            Mode {
                width: 1920,
                height: 1080,
                refresh_mhz: 60_000,
            },
        );
        // 250 % is the scale now, but 1080p stops at 175 %.
        assert_eq!(s.target(&k).unwrap().scale_pct, Some(175));
    }

    #[test]
    fn a_monitor_that_connects_later_offers_its_scales() {
        let first = vec![mon(1, 0, 1920, 1080)];
        let mut s = Staging::new(&first);
        let mut second = mon(2, 1920, 1920, 1080);
        second.scale_pct = Some(100);
        second.scale_options = vec![100, 125, 150, 175];
        let both = vec![first[0].clone(), second];
        s.reconcile(&first, &both);
        assert_eq!(s.scale_choices(&both[1].key), vec![100, 125, 150, 175]);
    }

    #[test]
    fn fresh_staging_has_no_changes() {
        let cur = setup();
        assert!(Staging::new(&cur).is_empty(&cur));
    }

    #[test]
    fn rotation_reshapes_once_and_stays_touching() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        let k = cur[1].key.clone();
        s.set_rotation(&k, Rotation::Portrait);
        let t = s.target(&k).unwrap();
        assert_eq!((t.rect.w, t.rect.h), (1080, 1920));
        let changes = s.changes(&cur);
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert!(changes[0].reshapes());
        assert!(crate::layout::touches(&cur[0].rect, &t.rect));
    }

    #[test]
    fn applying_keeps_undo_and_redo() {
        let cur = setup();
        let k2 = cur[1].key.clone();
        let mut s = Staging::new(&cur);
        s.edit(|s| s.set_position(&k2, 1920, 300));
        assert!(s.can_undo());
        // Applied: Windows now has monitor 2 where it was staged.
        let mut applied = cur.clone();
        applied[1].rect.y = 300;
        s.reconcile(&cur, &applied);
        assert!(s.changes(&applied).is_empty(), "nothing left to apply");
        assert!(s.can_undo(), "the step survives the Apply");
        // Undo stages the setup from before: monitor 2 back where it was.
        assert!(s.undo());
        assert_eq!(s.target(&k2).unwrap().rect.y, 0);
        assert!(s.redo());
        assert_eq!(s.target(&k2).unwrap().rect.y, 300);
        // A monitor leaving starts the steps over.
        s.reconcile(&applied, &applied[..1]);
        assert!(!s.can_undo() && !s.can_redo());
    }

    #[test]
    fn undo_redo_step_through_edits() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        let start = s.targets().to_vec();
        s.edit(|s| s.set_rotation(&cur[1].key, Rotation::Portrait));
        let rotated = s.targets().to_vec();
        s.edit(|s| s.set_primary(&cur[1].key));
        // An edit that changes nothing is no step.
        s.edit(|s| s.set_primary(&cur[1].key));
        assert!(s.undo());
        assert_eq!(s.targets(), &*rotated);
        assert!(s.undo());
        assert_eq!(s.targets(), &*start);
        assert!(!s.undo(), "nothing more to undo");
        assert!(s.redo());
        assert_eq!(s.targets(), &*rotated);
        // A new edit drops what's left to redo.
        s.edit(|s| s.set_hdr(&cur[0].key, true));
        assert!(!s.can_redo());
        // Discard is a step too.
        s.discard(&cur);
        assert!(s.is_empty(&cur));
        assert!(s.undo());
        assert!(!s.is_empty(&cur));
    }

    #[test]
    fn loading_another_profile_drops_what_was_staged_for_the_last_one() {
        let now = setup();
        let mut s = Staging::new(&now);
        let placeholder = crate::profiles::planned_key(1);
        s.edit(|s| {
            s.plan(ProfileDisplay::planned(
                placeholder.clone(),
                "x",
                IRect::new(3840, 0, 1920, 1080),
                None,
            ));
            s.stage_match(&placeholder, &now[1].key);
        });
        assert!(!s.planned().is_empty() && s.is_matched(&placeholder));
        // Another profile's own `planned:1` must not be taken over by the last one's match.
        let other = Profile::from_current("Other", &now);
        s.edit(|s| s.stage_profile(&other, &now, MatchBy::ModelAndSerial));
        assert!(
            s.planned().is_empty(),
            "the last profile's plan isn't this one's"
        );
        assert!(!s.is_matched(&placeholder));
        assert_eq!(s.take_planned(&now), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_lone_monitor_dragged_away_is_no_step() {
        let mut one = mon(1, 0, 1920, 1080);
        one.primary = true;
        let cur = vec![one];
        let mut s = Staging::new(&cur);
        // Applied, it goes back to 0, 0: nothing changes, nothing to undo.
        s.edit(|s| s.set_position(&cur[0].key, 500, 300));
        assert!(!s.can_undo());
        assert!(s.is_empty(&cur));
    }

    proptest::proptest! {
        /// Any run of edits, undone all the way, gives back the start; redone all the
        /// way, gives back the end.
        #[test]
        fn undo_all_then_redo_all(ops in proptest::collection::vec((0..2usize, 0..4u8, -500..500i32), 1..12)) {
            let cur = setup();
            let mut s = Staging::new(&cur);
            let start = s.targets().to_vec();
            for (i, op, v) in ops {
                let key = cur[i].key.clone();
                s.edit(|s| match op {
                    0 => s.set_rotation(&key, if v > 0 { Rotation::Portrait } else { Rotation::Landscape }),
                    1 => s.set_primary(&key),
                    2 => s.set_position(&key, v * 4, v),
                    _ => s.nudge(&key, v.signum(), 0),
                });
            }
            let end = s.targets().to_vec();
            while s.undo() {}
            proptest::prop_assert_eq!(s.targets(), &*start);
            while s.redo() {}
            proptest::prop_assert_eq!(s.targets(), &*end);
        }
    }

    #[test]
    fn there_is_only_ever_one_primary() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        for m in cur.iter().chain(cur.iter().rev()) {
            s.set_primary(&m.key);
            let primaries: Vec<_> = s.targets().iter().filter(|t| t.primary).collect();
            assert_eq!(primaries.len(), 1);
            assert_eq!(primaries[0].key, m.key);
        }
    }

    #[test]
    fn rotating_there_and_back_puts_everything_back() {
        // The left monitor turns: its neighbour follows, and comes back with it.
        let cur = setup();
        let mut s = Staging::new(&cur);
        let before = s.targets().to_vec();
        let k = cur[0].key.clone();
        s.set_rotation(&k, Rotation::Portrait);
        let a = s.target(&k).unwrap().rect;
        let b = s.target(&cur[1].key).unwrap().rect;
        assert!(crate::layout::touches(&a, &b), "{a:?} {b:?}");
        s.set_rotation(&k, Rotation::Landscape);
        assert_eq!(s.targets(), &*before);
        assert!(s.is_empty(&cur), "{:?}", s.changes(&cur));
    }

    #[test]
    fn smaller_mode_keeps_the_neighbour_touching() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        let k = cur[0].key.clone();
        s.set_mode(
            &k,
            Mode {
                width: 1280,
                height: 720,
                refresh_mhz: 60_000,
            },
        );
        let a = s.target(&k).unwrap().rect;
        let b = s.target(&cur[1].key).unwrap().rect;
        assert_eq!(a.right(), b.x, "{a:?} {b:?}");
    }

    #[test]
    fn bigger_mode_pushes_out_of_overlap() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        let k = cur[0].key.clone();
        s.set_mode(
            &k,
            Mode {
                width: 3840,
                height: 2160,
                refresh_mhz: 60_000,
            },
        );
        let a = s.target(&k).unwrap().rect;
        let b = s.target(&cur[1].key).unwrap().rect;
        assert!(
            !a.overlaps(&b) && crate::layout::touches(&a, &b),
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn changes_and_revert() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        let k2 = cur[1].key.clone();
        s.set_primary(&k2);
        s.set_position(&k2, 1920, 300);
        s.set_scale(&k2, 150);
        s.set_hdr(&k2, true);
        let changes = s.changes(&cur);
        assert_eq!(changes.len(), 4, "{changes:?}");
        // Primary goes to (0,0) when normalised.
        let n = s.normalized();
        assert_eq!((n[1].rect.x, n[1].rect.y), (0, 0));
        assert_eq!((n[0].rect.x, n[0].rect.y), (-1920, -300));
        for c in changes {
            s.revert(&c, &cur);
        }
        assert!(s.is_empty(&cur));
    }

    #[test]
    fn moving_everything_together_is_no_change() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        s.set_position(&cur[0].key, 100, 50);
        s.set_position(&cur[1].key, 2020, 50);
        assert!(s.is_empty(&cur));
        s.set_position(&cur[1].key, 2020, 250);
        let changes = s.changes(&cur);
        assert!(
            matches!(&*changes, [Change::Position { key, to: (1920, 200), .. }] if key == &cur[1].key),
            "{changes:?}"
        );
        s.revert(&changes[0], &cur);
        assert!(s.is_empty(&cur));
    }

    #[test]
    fn undo_stages_an_earlier_setup() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        let before = s.targets().to_vec();
        s.set_rotation(&cur[1].key, Rotation::Portrait);
        s.set_primary(&cur[1].key);
        assert!(!s.is_empty(&cur));
        assert_eq!(s.stage_setup(&before), 0);
        assert!(s.is_empty(&cur), "{:?}", s.changes(&cur));
    }

    #[test]
    fn reconcile_extends_a_mirror_whose_source_left() {
        let mut cur = setup();
        cur[1].mirror_of = Some(1);
        cur[1].rect = cur[0].rect;
        let mut s = Staging::new(&cur);
        assert!(s.target(&cur[1].key).unwrap().mirror_of.is_some());
        let mut after = vec![cur[1].clone()];
        after[0].mirror_of = None;
        after[0].primary = true;
        s.reconcile(&cur, &after);
        assert_eq!(s.target(&after[0].key).unwrap().mirror_of, None);
        assert!(s.is_empty(&after), "{:?}", s.changes(&after));
    }

    #[test]
    fn whole_hertz_matches_the_exact_rate() {
        let mut cur = setup();
        cur[0].mode.refresh_mhz = 143_981;
        let mut s = Staging::new(&cur);
        s.set_mode(
            &cur[0].key,
            Mode {
                refresh_mhz: 144_000,
                ..cur[0].mode
            },
        );
        assert!(s.is_empty(&cur), "{:?}", s.changes(&cur));
    }

    #[test]
    fn reconcile_drops_gone_monitors() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        s.set_scale(&cur[1].key, 125);
        let dropped = s.reconcile(&cur, &cur[..1]);
        assert_eq!(dropped, vec![cur[1].key.clone()]);
        assert_eq!(s.targets().len(), 1);
        assert!(s.is_empty(&cur[..1]));
    }

    /// A cable knocked out and put back: what was staged is staged again.
    #[test]
    fn edits_lost_to_a_disconnect_are_staged_again() {
        let cur = setup();
        let (a, b) = (cur[0].key.clone(), cur[1].key.clone());
        let mut s = Staging::new(&cur);
        s.set_scale(&b, 125);
        s.set_rotation(&b, Rotation::Portrait);
        s.move_to(&b, 1920, 300);
        let before = s.changes(&cur);
        assert!(before.len() >= 3, "{before:?}");
        let lost = s.lost_to(&cur, &cur[..1]);
        assert_eq!(lost.len(), 1);
        s.reconcile(&cur, &cur[..1]);
        assert!(!lost[0].can_return(&cur[..1]));
        s.reconcile(&cur[..1], &cur);
        assert!(s.is_empty(&cur));
        assert!(lost[0].can_return(&cur));
        s.stage_again(&lost[0], &cur);
        assert_eq!(s.changes(&cur), before);

        // One staged to duplicate the display that left.
        let mut s = Staging::new(&cur);
        assert!(s.stage_mirror(&b, Some(a.clone())));
        let lost = s.lost_to(&cur, &cur[1..]);
        assert_eq!(lost.len(), 1);
        s.reconcile(&cur, &cur[1..]);
        assert!(!lost[0].can_return(&cur[1..]));
        s.reconcile(&cur[1..], &cur);
        s.stage_again(&lost[0], &cur);
        assert_eq!(s.target(&b).unwrap().mirror_of, Some(a));

        // Nothing staged, nothing lost.
        assert!(Staging::new(&cur).lost_to(&cur, &cur[..1]).is_empty());
    }

    /// The edits were applied before it came back: nothing is staged twice.
    #[test]
    fn edits_already_applied_are_not_staged_again() {
        let cur = setup();
        let b = cur[1].key.clone();
        let mut s = Staging::new(&cur);
        s.move_to(&b, 1920, 300);
        let lost = s.lost_to(&cur, &cur[..1]);
        s.reconcile(&cur, &cur[..1]);
        let mut back = cur.clone();
        back[1].rect.y = 300;
        s.reconcile(&cur[..1], &back);
        s.stage_again(&lost[0], &back);
        assert!(s.is_empty(&back), "{:?}", s.changes(&back));
    }

    #[test]
    fn staging_a_profile_then_matches_it() {
        let cur = setup();
        let mut target = cur.clone();
        target[1].rotation = Rotation::Portrait;
        target[1].mode = Mode {
            width: 1080,
            height: 1920,
            refresh_mhz: 60_000,
        };
        target[1].rect = IRect::new(-1080, -400, 1080, 1920);
        target[1].scale_pct = Some(125);
        let p = Profile::from_current("P", &target);
        let mut s = Staging::new(&cur);
        assert_eq!(s.stage_profile(&p, &cur, MatchBy::ModelAndSerial), 0);
        let t = s.target(&cur[1].key).unwrap();
        assert_eq!(t.rect, IRect::new(-1080, -400, 1080, 1920));
        // Scale is stored, so it's staged too.
        assert_eq!((t.rotation, t.scale_pct), (Rotation::Portrait, Some(125)));
        let kinds = s.changes(&cur).len();
        assert_eq!(kinds, 3, "{:?}", s.changes(&cur));
    }

    #[test]
    fn a_profile_scale_the_display_doesnt_offer_isnt_staged() {
        let cur = setup();
        let mut saved = cur.clone();
        saved[1].scale_pct = Some(300);
        let p = Profile::from_current("P", &saved);
        let mut s = Staging::new(&cur);
        s.stage_profile(&p, &cur, MatchBy::ModelAndSerial);
        assert_eq!(s.target(&cur[1].key).unwrap().scale_pct, cur[1].scale_pct);
        assert!(s.is_empty(&cur), "{:?}", s.changes(&cur));
    }

    #[test]
    fn mirroring_takes_source_position() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        s.set_mirror(&cur[1].key, Some(cur[0].key.clone()));
        assert_eq!(s.target(&cur[1].key).unwrap().rect.x, 0);
        let changes = s.changes(&cur);
        assert!(
            matches!(changes.as_slice(), [Change::Mirror { .. }]),
            "{changes:?}"
        );
    }

    #[test]
    fn a_profiles_primary_wins_over_an_unknown_monitor() {
        // A (primary now) isn't in the profile; the profile makes B primary.
        let cur = setup();
        let mut target = cur.clone();
        target[0].primary = false;
        target[1].primary = true;
        let p = Profile::from_current("P", &target[1..]);
        let mut s = Staging::new(&cur);
        s.stage_profile(&p, &cur, MatchBy::ModelAndSerial);
        assert!(s.target(&cur[1].key).unwrap().primary);
        assert!(!s.target(&cur[0].key).unwrap().primary);
    }

    #[test]
    fn an_undo_setups_primary_wins() {
        let cur = setup();
        let mut before: Vec<MonitorSetup> = cur[1..]
            .iter()
            .map(|m| MonitorSetup::from_monitor(m, &cur))
            .collect();
        before[0].primary = true;
        let mut s = Staging::new(&cur);
        s.stage_setup(&before);
        assert!(s.target(&cur[1].key).unwrap().primary);
        assert!(!s.target(&cur[0].key).unwrap().primary);
    }

    #[test]
    fn reverting_a_mirror_never_chains_mirrors() {
        // Now: 2 mirrors 1; 3 is extended.
        let mut cur = vec![
            mon(1, 0, 1920, 1080),
            mon(2, 0, 1920, 1080),
            mon(3, 1920, 1920, 1080),
        ];
        cur[1].mirror_of = Some(1);
        let (k1, k2, k3) = (cur[0].key.clone(), cur[1].key.clone(), cur[2].key.clone());
        let mut s = Staging::new(&cur);
        assert!(s.target(&k2).unwrap().mirror_of == Some(k1.clone()));
        // Stage 2 → extended, then 3 → mirror of 2.
        assert!(s.stage_mirror(&k2, None));
        assert!(s.stage_mirror(&k3, Some(k2.clone())));
        // Remove only 2's change: 2 mirrors 1 again, and 3 follows it to 1.
        let change = s
            .changes(&cur)
            .into_iter()
            .find(|c| matches!(c, Change::Mirror { key, .. } if key == &k2))
            .unwrap();
        s.revert(&change, &cur);
        for t in s.targets() {
            if let Some(src) = &t.mirror_of {
                assert!(
                    s.target(src).unwrap().mirror_of.is_none(),
                    "{:?} mirrors a mirror",
                    t.key
                );
            }
        }
        assert_eq!(s.target(&k2).unwrap().mirror_of, Some(k1.clone()));
        assert_eq!(s.target(&k3).unwrap().mirror_of, Some(k1));
    }

    #[test]
    fn no_mirror_onto_itself_or_a_mirror() {
        let cur = vec![
            mon(1, 0, 1920, 1080),
            mon(2, 1920, 1920, 1080),
            mon(3, 3840, 1920, 1080),
        ];
        let mut s = Staging::new(&cur);
        assert!(!s.stage_mirror(&cur[0].key, Some(cur[0].key.clone())));
        assert!(s.stage_mirror(&cur[1].key, Some(cur[0].key.clone())));
        assert!(!s.stage_mirror(&cur[2].key, Some(cur[1].key.clone())));
    }

    #[test]
    fn a_change_made_in_windows_is_not_staged_back() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        // The user stages a scale on 1, then rotates 2 in Windows Settings.
        s.set_scale(&cur[0].key, 125);
        let mut now = cur.clone();
        now[1].rotation = Rotation::Portrait;
        now[1].mode = Mode {
            width: 1080,
            height: 1920,
            refresh_mhz: 60_000,
        };
        now[1].rect = IRect::new(1920, 0, 1080, 1920);
        assert!(s.reconcile(&cur, &now).is_empty());
        let changes = s.changes(&now);
        assert!(
            matches!(changes.as_slice(), [Change::Scale { .. }]),
            "only the user's own edit stays: {changes:?}"
        );
    }

    #[test]
    fn a_profile_never_leaves_a_mirror_of_a_mirror() {
        // 3 is staged to mirror 1; the profile (knowing 1 and 2) makes 1 mirror 2.
        let cur = vec![
            mon(1, 0, 1920, 1080),
            mon(2, 1920, 1920, 1080),
            mon(3, 3840, 1920, 1080),
        ];
        let (k1, k2, k3) = (cur[0].key.clone(), cur[1].key.clone(), cur[2].key.clone());
        let mut target = cur[..2].to_vec();
        target[0].mirror_of = Some(2);
        target[0].rect = target[1].rect;
        target[0].primary = false;
        target[1].primary = true;
        let p = Profile::from_current("P", &target);
        let mut s = Staging::new(&cur);
        assert!(s.stage_mirror(&k3, Some(k1.clone())));
        s.stage_profile(&p, &cur, MatchBy::ModelAndSerial);
        assert_eq!(s.target(&k1).unwrap().mirror_of, Some(k2.clone()));
        assert_eq!(s.target(&k3).unwrap().mirror_of, Some(k2));
    }

    #[test]
    fn after_apply_nothing_is_left_staged() {
        // A (primary) | B. Drag A to the right of B: the change reads as B moving left.
        let cur = setup();
        let (a, b) = (cur[0].key.clone(), cur[1].key.clone());
        let mut s = Staging::new(&cur);
        s.set_position(&a, 3840, 0);
        assert!(!s.is_empty(&cur));
        // Applied: Windows keeps the primary at 0, 0 and puts B to its left.
        let mut now = cur.clone();
        now[1].rect.x = -1920;
        s.reconcile(&cur, &now);
        assert!(s.is_empty(&now), "{:?}", s.changes(&now));
        assert_eq!(s.target(&b).unwrap().rect.x, -1920);
    }

    #[test]
    fn a_missing_monitor_leaves_no_gap() {
        // Profile: A | B | C. Only A and C are connected.
        let all = vec![
            mon(1, 0, 1920, 1080),
            mon(2, 1920, 1920, 1080),
            mon(3, 3840, 1920, 1080),
        ];
        let p = Profile::from_current("P", &all);
        let mut cur = vec![all[0].clone(), all[2].clone()];
        cur[1].rect.x = 1920;
        let mut s = Staging::new(&cur);
        assert_eq!(s.stage_profile(&p, &cur, MatchBy::ModelAndSerial), 1);
        let (ra, rc) = (
            s.target(&cur[0].key).unwrap().rect,
            s.target(&cur[1].key).unwrap().rect,
        );
        assert!(crate::layout::touches(&ra, &rc), "{ra:?} {rc:?}");
        assert!(!ra.overlaps(&rc));
    }

    #[test]
    fn a_mirror_follows_its_source_when_pushed_aside() {
        // A | B, and C mirrors A. A gets wider and overlaps B, so it moves.
        let cur = vec![
            mon(1, 0, 1920, 1080),
            mon(2, 1920, 1920, 1080),
            mon(3, 4000, 1920, 1080),
        ];
        let (a, c) = (cur[0].key.clone(), cur[2].key.clone());
        let mut s = Staging::new(&cur);
        assert!(s.stage_mirror(&c, Some(a.clone())));
        s.set_mode(
            &a,
            Mode {
                width: 3840,
                height: 2160,
                refresh_mhz: 60_000,
            },
        );
        let (ra, rc) = (s.target(&a).unwrap().rect, s.target(&c).unwrap().rect);
        assert_eq!((rc.x, rc.y), (ra.x, ra.y), "the mirror sits on its source");
    }

    #[test]
    fn extend_maps_cover_only_screens_staged_from_duplicate_to_extend() {
        // Now: 2 duplicates 1; 3 is extended.
        let mut cur = vec![
            mon(1, 0, 1920, 1080),
            mon(2, 0, 1920, 1080),
            mon(3, 1920, 1920, 1080),
        ];
        cur[1].mirror_of = Some(1);
        let mut s = Staging::new(&cur);
        assert!(
            s.extend_maps(&cur).is_empty(),
            "nothing staged, nothing to map"
        );

        assert!(s.stage_mirror(&cur[1].key, None));
        let maps = s.extend_maps(&cur);
        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0].own, 2);
        let numbers: Vec<u32> = maps[0].screens.iter().map(|(n, _)| *n).collect();
        assert_eq!(numbers, vec![1, 2, 3]);
        // The map places screen 2 where it's staged, clear of the others.
        let rect = |n: u32| maps[0].screens.iter().find(|(m, _)| *m == n).unwrap().1;
        assert_eq!(rect(2), s.target(&cur[1].key).unwrap().rect);
        assert!(!rect(2).overlaps(&rect(1)) && !rect(2).overlaps(&rect(3)));
    }

    #[test]
    fn a_screen_staged_to_duplicate_gets_no_extend_map() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        assert!(s.stage_mirror(&cur[1].key, Some(cur[0].key.clone())));
        assert!(s.extend_maps(&cur).is_empty());
    }

    #[test]
    fn a_match_carried_out_at_once_doesnt_come_back_with_undo() {
        let now = [mon(1, 0, 1920, 1080)];
        let mut s = Staging::new(&now);
        let planned = ProfileDisplay::planned(
            crate::profiles::planned_key(1),
            "Projector",
            IRect::new(1920, 0, 1920, 1080),
            None,
        );
        let key = planned.key.clone();
        s.edit(|s| s.plan(planned.clone()));
        s.edit(|s| s.stage_match(&key, &now[0].key));
        s.edit(|s| s.relocate(&key, 10, 0));
        assert_eq!(s.take_match(&now[0].key), Some((key, Some(planned))));
        assert_eq!(s.take_match(&now[0].key), None);
        while s.undo() {
            assert!(s.is_empty(&now));
        }
        while s.redo() {
            assert!(s.is_empty(&now));
        }
    }

    #[test]
    fn anticipated_monitors_and_matches_are_queued_changes() {
        let now = vec![mon(1, 0, 1920, 1080)];
        let mut s = Staging::new(&now);
        let key = crate::profiles::planned_key(1);
        let d = ProfileDisplay::planned(
            key.clone(),
            "27″ Monitor",
            IRect::new(1920, 0, 1920, 1080),
            None,
        );
        s.edit(|s| s.plan(d.clone()));
        assert_eq!(
            s.changes(&now),
            vec![Change::Plan {
                key: key.clone(),
                name: "27″ Monitor".into()
            }]
        );
        assert!(s.undo());
        assert!(s.changes(&now).is_empty());
        assert!(s.redo());
        // Taken out before Apply: it simply isn't added.
        s.edit(|s| s.forget(&key));
        assert!(s.changes(&now).is_empty());

        s.edit(|s| s.stage_match(&key, &now[0].key));
        assert_eq!(s.matched_from(&now[0].key), Some(&key));
        assert!(s.is_matched(&key));
        let (planned, matched) = s.take_planned(&now);
        assert!(planned.is_empty());
        assert_eq!(matched, vec![(key.clone(), now[0].key.clone())]);
        assert!(s.changes(&now).is_empty());
        // Gone from Undo too: done, it isn't queued again.
        s.undo();
        assert!(!s.is_matched(&key));
    }

    #[test]
    fn settings_for_a_disconnected_monitor_are_queued_then_applied_when_it_connects() {
        let now = vec![mon(1, 0, 1920, 1080)];
        let mut s = Staging::new(&now);
        let gone = mon(2, 1920, 1920, 1080);
        let saved = crate::profiles::Profile::from_current("Desk", &[now[0].clone(), gone.clone()]);
        let original = saved.displays[1].clone();
        let mut edited = original.clone();
        edited.mode = Mode {
            width: 2560,
            height: 1440,
            refresh_mhz: 144_000,
        };
        edited.primary = true;
        s.edit(|s| s.prepare(&original, edited.clone()));
        assert_eq!(
            s.changes(&now),
            vec![Change::Prepare {
                key: gone.key.clone()
            }]
        );
        assert!(
            s.prepared_for(&gone.key)
                .is_some_and(|d| d.apply_on_connect)
        );
        // Set back as the profile has it: nothing queued.
        s.edit(|s| s.prepare(&original, original.clone()));
        assert!(s.changes(&now).is_empty());
        s.edit(|s| s.prepare(&original, edited.clone()));
        s.revert(
            &Change::Prepare {
                key: gone.key.clone(),
            },
            &now,
        );
        assert!(s.changes(&now).is_empty());
        s.edit(|s| s.prepare(&original, edited.clone()));
        assert_eq!(s.take_prepared().len(), 1);
        assert!(s.changes(&now).is_empty());

        // It connects, offering 1440p at 60 Hz only: that, and it's the primary.
        let mut back = gone.clone();
        back.modes = vec![
            Mode {
                width: 1920,
                height: 1080,
                refresh_mhz: 60_000,
            },
            Mode {
                width: 2560,
                height: 1440,
                refresh_mhz: 60_000,
            },
        ];
        let both = vec![now[0].clone(), back.clone()];
        let mut s = Staging::new(&both);
        s.stage_prepared(&edited, &back, None);
        let t = s.target(&back.key).expect("staged");
        assert_eq!(
            (t.mode.width, t.mode.height, t.mode.refresh_mhz),
            (2560, 1440, 60_000)
        );
        assert!(t.primary);
        assert!(!s.target(&now[0].key).expect("staged").primary);
        // Duplicating the other monitor.
        let mut s = Staging::new(&both);
        s.stage_prepared(&original, &back, Some(now[0].key.clone()));
        assert_eq!(
            s.target(&back.key).and_then(|t| t.mirror_of.clone()),
            Some(now[0].key.clone())
        );
    }
}
