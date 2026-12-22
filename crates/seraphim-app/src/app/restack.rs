//! Keeping overlays in order (blackouts over patterns over masks over the layers) and
//! above the taskbar.

use crate::views;
use egui::{Context, ViewportCommand};

use super::{SeraphimApp, window_level};

/// How often the pinned widget checks that nothing was put over it: soon enough to be
/// back before it's missed, rarely enough to cost nothing.
const PINNED_CHECK: std::time::Duration = std::time::Duration::from_millis(500);

impl SeraphimApp {
    /// Puts Seraphim and its overlays in order.
    ///
    /// Overlays (blackouts, masks, test patterns) are topmost, so they cover the taskbar
    /// too. Seraphim is topmost when it's the pinned widget, or while its window is on a
    /// screen an overlay covers: then it's put above them, so it's never hidden behind its
    /// own black. Otherwise the full window is a normal one.
    ///
    /// Among the overlays, what wins goes on top ([`overlay_layers`]): a blackout over
    /// everything, then a test pattern, then mask bars, then the clock and media.
    pub(super) fn restack(&mut self, ctx: &Context) {
        let covered = self.on_covered_screen();
        self.above_overlays = covered;
        let top = self.widget_pinned() || covered;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(window_level(top)));
        let me = self.hwnd;
        // The viewport command alone doesn't undo a topmost set directly below (winit
        // skips it when it thinks the level already is Normal), so a window kept on top
        // after a maximize and restore is taken off it here.
        if let Some(me) = self.hwnd
            && top != self.topmost_set
        {
            seraphim_win::shell::set_topmost(me, top);
            self.topmost_set = top;
        }
        let outputs: Vec<(Overlay, seraphim_win::Hwnd)> = self
            .outputs
            .iter()
            .map(|(g, o)| {
                let layer = if self.pattern_on(g).is_some() {
                    Overlay::Pattern
                } else {
                    Overlay::Layers
                };
                (layer, o.win.hwnd())
            })
            .collect();
        let masks = self
            .masks
            .values()
            .flatten()
            .map(|b| (Overlay::Mask, b.hwnd()));
        let blackouts = self
            .blackouts
            .values()
            .flatten()
            .map(|b| (Overlay::Blackout, b.hwnd()));
        let fading = self
            .fading_out
            .iter()
            .map(|(_, _, b, layer)| (*layer, b.hwnd()));
        // A picture fading out still covers its screen until it's gone.
        let closing = self
            .closing_outputs
            .iter()
            .map(|(_, _, o)| (Overlay::Pattern, o.win.hwnd()));
        let seams = self.seams.iter().map(|(_, s)| (Overlay::Seam, s.hwnd()));
        let desktops = self
            .overlapped
            .iter()
            .map(|(_, d)| (Overlay::Desktop, d.hwnd()));
        let overlays = overlay_layers(
            desktops
                .chain(outputs)
                .chain(closing)
                .chain(masks)
                .chain(seams)
                .chain(fading)
                .chain(blackouts),
        );
        // Each goes to the top of the band in turn: the last one ends highest.
        let any = !overlays.is_empty();
        for h in overlays {
            match me.filter(|_| top) {
                // Just under Seraphim, in the topmost band with it.
                Some(me) => seraphim_win::shell::place_below(h, me),
                None => seraphim_win::shell::set_topmost(h, true),
            }
        }
        // The floating Show panel goes above them all, the pinned widget too: it's never
        // covered.
        if (any || self.widget_pinned())
            && let Some(title) = views::pattern_window::window_title(ctx, self)
            && let Some(panel) = seraphim_win::shell::own_window(&title)
        {
            seraphim_win::shell::set_topmost(panel, true);
        }
    }

    /// Puts the overlays back over the taskbar, which raises itself when another window
    /// comes to the front. Checked about once a second while any overlay is up.
    pub(super) fn keep_overlays_up(&mut self, ctx: &Context) {
        if !self.overlays_up() || self.is_demo() {
            self.last_foreground = None;
            return;
        }
        let front = seraphim_win::shell::foreground();
        // A blackout over a pattern, mask or picture on screen: put back in order every
        // second too, not only when another window comes to the front, so whatever
        // raises one of them (Windows or the app showing in it) never leaves it over
        // the black for long.
        let under_black = !self.blackouts.is_empty()
            && (!self.outputs.is_empty() || self.masks.values().any(|v| !v.is_empty()));
        let due = self
            .last_restack
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
        if front != self.last_foreground || (under_black && due) {
            self.last_foreground = front;
            self.last_restack = Some(std::time::Instant::now());
            self.restack(ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    /// The pinned widget stays above every other window: when another app's window is
    /// made topmost over it, it goes back on top. Checked twice a second.
    pub(super) fn keep_pinned_on_top(&mut self, ctx: &Context) {
        if !self.widget_pinned() || self.is_demo() {
            return;
        }
        let Some(me) = self.hwnd else {
            return;
        };
        let due = self
            .pinned_checked
            .is_none_or(|t| t.elapsed() >= PINNED_CHECK);
        if due {
            self.pinned_checked = Some(std::time::Instant::now());
            if seraphim_win::shell::covered_by_others(me) {
                self.restack(ctx);
            }
        }
        ctx.request_repaint_after(PINNED_CHECK);
    }

    /// Whether Seraphim is the widget, kept above every other window.
    pub fn widget_pinned(&self) -> bool {
        self.settings.ui.pinned && self.widget.is_some()
    }

    /// The pinned widget, see-through again as the pointer leaves it, goes under the
    /// floating Show panel: clicked, it came above it, and the widget's tiles over the
    /// panel look as if the panel itself were see-through.
    pub(super) fn widget_under_panel(&self, ctx: &Context) {
        if self.widget_pinned()
            && !self.is_demo()
            && let Some(me) = self.hwnd
            && let Some(title) = views::pattern_window::window_title(ctx, self)
            && let Some(panel) = seraphim_win::shell::own_window(&title)
        {
            seraphim_win::shell::place_below(me, panel);
        }
    }

    /// Whether any overlay window is up on a screen (a blackout, mask, output, seam).
    pub fn overlays_up(&self) -> bool {
        !self.blackouts.is_empty()
            || self.masks.values().any(|v| !v.is_empty())
            || !self.outputs.is_empty()
            || !self.seams.is_empty()
            || !self.overlapped.is_empty()
            || !self.fading_out.is_empty()
            || !self.closing_outputs.is_empty()
    }

    /// Re-stacks after a screen's pattern or mask changed, so what wins stays on top. A
    /// new bar color doesn't: the bars are repainted where they are.
    pub(super) fn restack_if_changed(
        &mut self,
        ctx: &Context,
        before: &seraphim_core::show::Screen,
        id: &str,
    ) {
        let after = self.show.live(id);
        if after.pattern != before.pattern || after.mask != before.mask {
            self.restack(ctx);
        }
    }

    /// Whether Seraphim's window sits on a screen one of its overlays covers.
    pub(super) fn on_covered_screen(&self) -> bool {
        let Some(r) = self.self_rect.filter(|_| !self.is_demo()) else {
            return false;
        };
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        self.monitors().iter().any(|m| {
            self.overlay_on(&m.gdi_name)
                && (m.rect.x..m.rect.right()).contains(&cx)
                && (m.rect.y..m.rect.bottom()).contains(&cy)
        })
    }

    /// Whether any of Seraphim's overlay windows is up on screen `gdi` (a blackout, mask
    /// bars, a pattern or the layers' window), or still fading out there.
    pub(super) fn overlay_on(&self, gdi: &str) -> bool {
        self.blackouts.contains_key(gdi)
            || self.fading_out.iter().any(|(_, f, ..)| f == gdi)
            || self.masks.get(gdi).is_some_and(|v| !v.is_empty())
            || self.outputs.contains_key(gdi)
            || self.closing_outputs.iter().any(|(_, f, _)| f == gdi)
    }

    /// Whether the audience sees the real pointer at desktop pixel `p` on screen `gdi`:
    /// `None` with nothing of Seraphim's up there (nothing to tell). An output window
    /// (a pattern, or the clock and media) hides the pointer over it; blackouts and mask
    /// bars let it through, so it shows over them.
    pub fn pointer_seen(&self, gdi: &str, p: (i32, i32)) -> Option<bool> {
        if self.is_demo() || !self.overlay_on(gdi) {
            return None;
        }
        // Only blackouts or mask bars there: nothing hides it, and no need to look for
        // the window under it.
        let output_here =
            self.outputs.contains_key(gdi) || self.closing_outputs.iter().any(|(_, f, _)| f == gdi);
        if !output_here {
            return Some(true);
        }
        let under = seraphim_win::shell::window_at(p.0, p.1)?;
        let output = self
            .outputs
            .values()
            .map(|o| o.win.hwnd())
            .chain(self.closing_outputs.iter().map(|(_, _, o)| o.win.hwnd()))
            .any(|h| h == under);
        Some(!output)
    }

    /// Minimizing is off while the monitor Seraphim's window is on is blacked out.
    pub fn minimize_blocked(&self) -> bool {
        // In demo mode the window's place is made up (the marker on the primary tile).
        if self.is_demo() {
            return false;
        }
        let Some(r) = self.self_rect else {
            return false;
        };
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        self.monitors().iter().any(|m| {
            self.is_blacked_out(&m.gdi_name)
                && (m.rect.x..m.rect.right()).contains(&cx)
                && (m.rect.y..m.rect.bottom()).contains(&cy)
        })
    }

    /// Once a second: is Task Manager open? Blackouts hide while it is.
    pub(super) fn watch_task_manager(&mut self) {
        if self.blackouts.is_empty() && !self.task_manager {
            return;
        }
        let due = self
            .task_manager_checked
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
        if !due {
            return;
        }
        self.task_manager_checked = Some(std::time::Instant::now());
        let open = !self.is_demo() && seraphim_win::overlay::task_manager_open();
        if open != self.task_manager {
            self.task_manager = open;
            tracing::info!(
                "Task Manager {}: blackouts {}",
                if open { "open" } else { "closed" },
                if open { "hidden" } else { "back" }
            );
            for b in self.blackouts.values().flatten() {
                b.set_visible(!open);
            }
        }
    }
}

/// Seraphim's overlay windows, by what wins on a screen: later ones go above earlier ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Overlay {
    /// An overlapped desktop's shifted copy: the desktop itself, under all of Seraphim's
    /// own pictures.
    Desktop,
    /// An output window drawing the clock, timer or media (no pattern).
    Layers,
    /// Mask bars: over the picture, under a pattern.
    Mask,
    /// An output window showing a test pattern: over masks, clock and media.
    Pattern,
    /// A joined pair's seam line: over the picture, so it marks the seam on anything.
    Seam,
    /// A blackout: over everything.
    Blackout,
}

/// The overlays' windows in the order to raise them, lowest first (each raised to the top
/// in turn, the last ends highest).
pub(super) fn overlay_layers<H>(overlays: impl IntoIterator<Item = (Overlay, H)>) -> Vec<H> {
    let mut v: Vec<(Overlay, H)> = overlays.into_iter().collect();
    // Stable: windows of one kind keep their order.
    v.sort_by_key(|(layer, _)| *layer);
    v.into_iter().map(|(_, h)| h).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blackout_ends_on_top_then_a_pattern_then_masks() {
        // Handed over in the order the app keeps them; raised lowest first.
        let order = overlay_layers([
            (Overlay::Blackout, "black 1"),
            (Overlay::Pattern, "pattern 2"),
            (Overlay::Mask, "mask 1"),
            (Overlay::Layers, "clock 1"),
            (Overlay::Blackout, "black 2"),
            (Overlay::Seam, "seam 1"),
            (Overlay::Layers, "media 3"),
            (Overlay::Desktop, "desktop 2"),
        ]);
        assert_eq!(
            order,
            [
                "desktop 2",
                "clock 1",
                "media 3",
                "mask 1",
                "pattern 2",
                "seam 1",
                "black 1",
                "black 2"
            ]
        );
    }
}
