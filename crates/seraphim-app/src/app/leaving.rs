//! Windows leave a display that disconnects, and come back with it: tells whoever moves
//! them (`seraphim_win::leaving`; in the demo, the made-up windows here) which displays
//! went and came. The demo's displays disconnect by hand.

use std::time::{Duration, Instant};

use egui::Context;
use seraphim_core::leaving::{Keeper, Placed};
use seraphim_core::model::{IRect, Monitor, MonitorKey, follow};
use seraphim_win::leaving::WindowKeeper;

use super::SeraphimApp;

#[derive(Default)]
pub(super) struct Leaving {
    /// While the setting is on, outside the demo.
    keeper: Option<WindowKeeper>,
    /// It couldn't be started: not tried every frame.
    failed: bool,
    demo: Keeper,
    /// The displays that went, as they were.
    gone: Vec<Monitor>,
    /// The demo's displays disconnected by hand.
    unplugged: Vec<Monitor>,
    /// The demo's displays as they are after that, for the next frame to read.
    pub(super) demo_report: Option<Vec<Monitor>>,
}

/// A made-up window, as [`Keeper`] takes them.
fn placed(w: &seraphim_win::winlist::TopWindow) -> Placed {
    Placed {
        hwnd: w.hwnd,
        rect: w.rect,
        normal: w.rect,
        maximized: w.maximized,
        minimized: false,
    }
}

impl SeraphimApp {
    /// Before the displays become `now`: those that went, and those back.
    pub(super) fn windows_follow(&mut self, now: &[Monitor]) {
        if !self.settings.window.windows_follow {
            self.leaving.gone.clear();
            return;
        }
        let had: Vec<Monitor> = (self.monitors().iter())
            .filter(|m| m.mirror_of.is_none())
            .cloned()
            .collect();
        let went: Vec<Monitor> = had
            .iter()
            .filter(|m| follow(m, now).is_none())
            .cloned()
            .collect();
        let wait = Duration::from_secs(u64::from(self.settings.window.disconnect_grace_s));
        if !went.is_empty() {
            let rects: Vec<(String, IRect)> = went.iter().map(|m| (m.key.id(), m.rect)).collect();
            if self.is_demo() {
                let windows = self.windows.iter().map(placed).collect();
                let screens = had.iter().map(|m| m.rect).collect();
                self.leaving.demo.seen(screens, windows);
                self.leaving.demo.left(&rects, Instant::now() + wait);
            } else if let Some(k) = &self.leaving.keeper {
                k.left(rects, wait);
            }
            let ids: Vec<String> = went.iter().map(|m| m.key.id()).collect();
            self.leaving.gone.retain(|g| !ids.contains(&g.key.id()));
            self.leaving.gone.extend(went);
        }
        let mut back = Vec::new();
        self.leaving.gone.retain(|was| {
            let here = follow(was, now).filter(|m| m.mirror_of.is_none());
            back.extend(here.map(|m| (was.key.id(), m.rect)));
            here.is_none()
        });
        for (id, screen) in back {
            if self.is_demo() {
                self.leaving.demo.back(&id, screen, Instant::now());
            } else if let Some(k) = &self.leaving.keeper {
                k.back(id, screen);
            }
        }
    }

    /// Every frame: watches the windows while the setting is on, and moves the demo's
    /// when it's time.
    pub(super) fn windows_follow_tick(&mut self, ctx: &Context) {
        if self.is_demo() {
            self.demo_windows_follow(ctx);
            return;
        }
        let on = self.settings.window.windows_follow;
        if !on {
            self.leaving.keeper = None;
            self.leaving.failed = false;
        } else if self.leaving.keeper.is_none() && !self.leaving.failed {
            match WindowKeeper::start() {
                Ok(k) => self.leaving.keeper = Some(k),
                Err(e) => {
                    tracing::warn!(error = %e, "windows won't leave a disconnected display");
                    self.leaving.failed = true;
                }
            }
        }
    }

    fn demo_windows_follow(&mut self, ctx: &Context) {
        let Some(at) = self.leaving.demo.next_due() else {
            return;
        };
        let now = Instant::now();
        if at > now {
            ctx.request_repaint_after(at - now);
            return;
        }
        let Some(main) = self.monitors().iter().find(|m| m.primary).map(|m| m.rect) else {
            return;
        };
        let windows: Vec<Placed> = self.windows.iter().map(placed).collect();
        let moves = self.leaving.demo.due(now, main, &windows);
        let screens: Vec<IRect> = self.monitors().iter().map(|m| m.rect).collect();
        for m in &moves {
            let Some(w) = self.windows.iter_mut().find(|w| w.hwnd == m.hwnd) else {
                continue;
            };
            w.maximized = m.maximized;
            w.rect = m.rect;
            let middle = (m.rect.x + m.rect.w / 2, m.rect.y + m.rect.h / 2);
            let screen = screens.iter().find(|s| s.contains(middle.0, middle.1));
            if let Some(screen) = screen.filter(|_| m.maximized) {
                w.rect = crate::demo::maximized_area(m.hwnd, *screen);
            }
        }
        let windows: Vec<Placed> = self.windows.iter().map(placed).collect();
        self.leaving.demo.moved(&moves, &windows);
        self.demo_redraw = true;
        ctx.request_repaint();
    }

    /// Whether `key` is a display of the demo's disconnected by hand.
    pub fn demo_unplugged(&self, key: &MonitorKey) -> bool {
        self.leaving.unplugged.iter().any(|m| &m.key == key)
    }

    /// The demo's display `number`, disconnected or not.
    pub(super) fn demo_display(&self, number: u32) -> Option<MonitorKey> {
        let all = self.monitors().iter().chain(&self.leaving.unplugged);
        let found = all.into_iter().find(|m| m.number == number)?;
        Some(found.key.clone())
    }

    /// Whether the demo's display `key` may be disconnected: another is the main one, and
    /// none duplicates it.
    pub fn demo_can_unplug(&self, key: &MonitorKey) -> bool {
        let Some(m) = self.monitors().iter().find(|m| &m.key == key) else {
            return false;
        };
        let copied = |o: &Monitor| o.mirror_of == Some(m.number);
        self.is_demo() && !m.primary && !self.monitors().iter().any(copied)
    }

    /// Disconnects the demo's display `key`, or connects it again.
    pub(super) fn demo_connect(&mut self, ctx: &Context, key: &MonitorKey, on: bool) {
        let mut now = self.monitors().to_vec();
        if on {
            let Some(i) = (self.leaving.unplugged.iter()).position(|m| &m.key == key) else {
                return;
            };
            now.push(self.leaving.unplugged.remove(i));
            now.sort_by_key(|m| m.number);
        } else {
            if !self.demo_can_unplug(key) {
                return;
            }
            let Some(i) = now.iter().position(|m| &m.key == key) else {
                return;
            };
            self.leaving.unplugged.push(now.remove(i));
        }
        self.leaving.demo_report = Some(now);
        self.demo_redraw = true;
        ctx.request_repaint();
    }
}
