//! Staged changes (PLAN.md §1 "Editing", §6 "Apply with keep-or-revert").
//!
//! The canvas and inspector edit a target [`Setup`]; [`Staging::changes`] diffs it
//! against what's connected for the Staged list and "Apply will change". Nothing here
//! touches Windows; applying lives in `seraphim-win` and is switched off until it has been
//! tested on real hardware.

use crate::layout::{normalize, snap_drop};
use crate::model::{IRect, Mode, Monitor, MonitorKey, Rotation};

/// What one monitor should become.
#[derive(Debug, Clone, PartialEq)]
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

impl MonitorSetup {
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
}

impl Change {
    pub fn key(&self) -> &MonitorKey {
        match self {
            Change::Position { key, .. }
            | Change::Primary { key }
            | Change::Mode { key, .. }
            | Change::Orientation { key, .. }
            | Change::Scale { key, .. }
            | Change::Hdr { key, .. }
            | Change::Mirror { key, .. } => key,
        }
    }

    /// Changes that reshape the tile (orientation, resolution).
    pub fn reshapes(&self) -> bool {
        matches!(self, Change::Mode { from, to, .. } if (from.width, from.height) != (to.width, to.height))
            || matches!(self, Change::Orientation { from, to, .. } if from.is_portrait() != to.is_portrait())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Staging {
    target: Vec<MonitorSetup>,
}

impl Staging {
    pub fn new(current: &[Monitor]) -> Self {
        Self {
            target: current
                .iter()
                .map(|m| MonitorSetup::from_monitor(m, current))
                .collect(),
        }
    }

    /// After a display change: monitors that went away lose their staged edits (their
    /// keys are returned for a notice); new ones join as they are; the rest keep theirs.
    /// `previous` is what was connected before the change.
    pub fn reconcile(&mut self, previous: &[Monitor], current: &[Monitor]) -> Vec<MonitorKey> {
        let before = self.changes(previous);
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
                Some(t) => t.number = m.number,
                None => self.target.push(MonitorSetup::from_monitor(m, current)),
            }
        }
        dropped
    }

    pub fn targets(&self) -> &[MonitorSetup] {
        &self.target
    }

    pub fn target(&self, key: &MonitorKey) -> Option<&MonitorSetup> {
        self.target.iter().find(|t| &t.key == key)
    }

    fn target_mut(&mut self, key: &MonitorKey) -> Option<&mut MonitorSetup> {
        self.target.iter_mut().find(|t| &t.key == key)
    }

    /// Everything that differs from `current`, monitor by monitor.
    pub fn changes(&self, current: &[Monitor]) -> Vec<Change> {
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
            if (t.rect.x, t.rect.y) != (now.rect.x, now.rect.y) && t.mirror_of.is_none() {
                out.push(Change::Position {
                    key: k(),
                    from: (now.rect.x, now.rect.y),
                    to: (t.rect.x, t.rect.y),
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
            if t.mode != expected {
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
            if let (Some(on), Some(was)) = (t.hdr, now.hdr) {
                if on != was {
                    out.push(Change::Hdr { key: k(), on });
                }
            }
        }
        out
    }

    pub fn is_empty(&self, current: &[Monitor]) -> bool {
        self.changes(current).is_empty()
    }

    /// Moves a monitor (already snapped by the canvas).
    pub fn set_position(&mut self, key: &MonitorKey, x: i32, y: i32) {
        if let Some(t) = self.target_mut(key) {
            t.rect.x = x;
            t.rect.y = y;
        }
    }

    pub fn set_primary(&mut self, key: &MonitorKey) {
        for t in &mut self.target {
            t.primary = &t.key == key;
        }
    }

    /// A new resolution / refresh rate, in desktop orientation.
    pub fn set_mode(&mut self, key: &MonitorKey, mode: Mode) {
        if let Some(t) = self.target_mut(key) {
            t.mode = mode;
            t.rect.w = mode.width as i32;
            t.rect.h = mode.height as i32;
        }
        self.resolve(key);
    }

    /// A new orientation; the tile (and mode) swap sides when portrait-ness changes.
    pub fn set_rotation(&mut self, key: &MonitorKey, rotation: Rotation) {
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
        self.resolve(key);
    }

    pub fn set_scale(&mut self, key: &MonitorKey, pct: u16) {
        if let Some(t) = self.target_mut(key) {
            t.scale_pct = Some(pct);
        }
    }

    pub fn set_hdr(&mut self, key: &MonitorKey, on: bool) {
        if let Some(t) = self.target_mut(key) {
            if t.hdr.is_some() {
                t.hdr = Some(on);
            }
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

    /// Reverts one change to what's connected now.
    pub fn revert(&mut self, change: &Change, current: &[Monitor]) {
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
            Change::Position { key, .. } => self.set_position(key, now.rect.x, now.rect.y),
            Change::Mirror { key, .. } => self.set_mirror(key, now.mirror_of),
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
        }
    }

    /// The target desktop with the primary at (0, 0), as it would be applied.
    pub fn normalized(&self) -> Vec<MonitorSetup> {
        let mut out = self.target.clone();
        let mut rects: Vec<IRect> = out.iter().map(|t| t.rect).collect();
        if let Some(p) = out.iter().position(|t| t.primary) {
            normalize(&mut rects, p);
        }
        for (t, r) in out.iter_mut().zip(rects) {
            t.rect = r;
        }
        out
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
        let me = self.target[i].rect;
        let fine = others.is_empty()
            || (!others.iter().any(|o| o.overlaps(&me))
                && others.iter().any(|o| crate::layout::touches(o, &me)));
        if !fine {
            self.target[i].rect = snap_drop(&others, me, 0).0;
        }
    }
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
            rect: IRect::new(x, 0, w, h),
            primary: x == 0,
            rotation: Rotation::Landscape,
            mode: Mode {
                width: w as u32,
                height: h as u32,
                refresh_mhz: 60_000,
            },
            scale_pct: Some(100),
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

    fn setup() -> Vec<Monitor> {
        vec![mon(1, 0, 1920, 1080), mon(2, 1920, 1920, 1080)]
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
    fn reconcile_drops_gone_monitors() {
        let cur = setup();
        let mut s = Staging::new(&cur);
        s.set_scale(&cur[1].key, 125);
        let dropped = s.reconcile(&cur, &cur[..1]);
        assert_eq!(dropped, vec![cur[1].key.clone()]);
        assert_eq!(s.targets().len(), 1);
        assert!(s.is_empty(&cur[..1]));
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
}
