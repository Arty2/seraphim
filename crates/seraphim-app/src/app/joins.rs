//! Joined monitors: one screen across a pair, its overlap or gap, seam lines and the
//! desktop copy.

use egui::Context;
use seraphim_core::model::{IRect, Monitor, MonitorKey};

use super::SeraphimApp;

impl SeraphimApp {
    /// Joins `key` with `with` (splitting either from any other join first), or splits it.
    pub(super) fn set_join(&mut self, ctx: &Context, key: &MonitorKey, with: Option<MonitorKey>) {
        let monitors = self.monitors();
        let fits = with.as_ref().is_some_and(|w| {
            let find = |k: &MonitorKey| monitors.iter().find(|m| &m.key == k);
            find(key)
                .zip(find(w))
                .is_some_and(|(a, b)| seraphim_core::join::can_join(a, b).is_some())
        });
        if with.is_some() && !fits {
            return;
        }
        let before: Vec<MonitorKey> = self
            .joins
            .iter()
            .filter(|j| j.has(key) || with.as_ref().is_some_and(|w| j.has(w)))
            .flat_map(|j| [j.a.clone(), j.b.clone()])
            .collect();
        // A pair shows its leading screen's media: each screen's is kept as it shows it
        // now, for when the pair (or its leading screen) is another.
        let shown = self.media_copy(&key.id());
        let split: Vec<_> = before
            .iter()
            .map(|k| (k.id(), self.media_copy(&k.id())))
            .collect();
        self.joins
            .retain(|j| !j.has(key) && !with.as_ref().is_some_and(|w| j.has(w)));
        for (id, media) in split {
            self.give_media(&id, media);
        }
        if let Some(w) = with {
            tracing::info!("joined two monitors");
            self.joins
                .push(seraphim_core::join::Join::new(key.clone(), w));
            // The pair shows what this one shows, whichever of the two leads.
            let leading = self.media_owner(&key.id());
            self.give_media(&leading, shown);
            if let Some(g) = self
                .monitors()
                .iter()
                .find(|m| &m.key == key)
                .map(|m| m.gdi_name.clone())
            {
                self.mirror_to_partner(ctx, &g);
            }
        } else {
            tracing::info!("split a joined pair");
        }
        for k in before {
            self.joins_changed(ctx, &k);
        }
        self.joins_changed(ctx, key);
    }

    /// Maximize and Restore for a window on a joined pair: it spans both screens' work
    /// areas (Windows' own maximize covers one), and goes back to where it was. Returns
    /// whether it handled `cmd` (otherwise it's an ordinary window command).
    pub(super) fn span_window(
        &mut self,
        hwnd: isize,
        cmd: seraphim_win::winlist::WindowCommand,
    ) -> bool {
        use seraphim_win::winlist::WindowCommand;
        let Some(rect) = self.windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.rect) else {
            return false;
        };
        // Windows' own maximize goes across by itself ([`Self::refresh_maximize_across`]),
        // and the app's own Restore takes it back.
        if self.maximize_across.is_some() && !self.spanned.contains_key(&hwnd) {
            return false;
        }
        let back = |app: &mut Self, to: IRect, maximized: bool| {
            if app.is_demo() {
                if let Some(i) = app.windows.iter().position(|w| w.hwnd == hwnd) {
                    // In front, as Windows brings it.
                    let mut w = app.windows.remove(i);
                    w.rect = to;
                    w.maximized = maximized;
                    app.windows.insert(0, w);
                }
                app.demo_redraw = true;
            } else {
                seraphim_win::winlist::place(hwnd, to);
            }
        };
        match cmd {
            // Spanned already: Maximize (a double-click) puts it back, as for a
            // maximized window.
            WindowCommand::Maximize | WindowCommand::Restore
                if self.spanned.contains_key(&hwnd) =>
            {
                let before = self.spanned.remove(&hwnd).unwrap_or(rect);
                back(self, before, false);
                true
            }
            WindowCommand::Maximize => {
                let Some(area) = self.joined_work_area(hwnd, rect) else {
                    return false;
                };
                // Its place before, the restored one if Windows had it maximized.
                self.spanned.insert(hwnd, rect);
                tracing::info!("window spanned across a joined pair");
                back(self, area, true);
                true
            }
            _ => false,
        }
    }

    /// Where window `hwnd`, now at `rect`, goes to fill the joined pair its middle is on.
    fn joined_work_area(&self, hwnd: isize, rect: IRect) -> Option<IRect> {
        let (cx, cy) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
        let m = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .find(|m| m.rect.contains(cx, cy))?;
        let span = self.span_of(&m.key)?;
        let demo = self.is_demo();
        self.pair_area(&span, |r| {
            if demo {
                crate::demo::maximized_area(hwnd, r)
            } else {
                seraphim_win::winlist::work_area(r).unwrap_or(r)
            }
        })
    }

    /// The area a window covering the pair `span` gets, from each screen's `work` area.
    fn pair_area(
        &self,
        span: &seraphim_core::join::Span,
        work: impl Fn(IRect) -> IRect,
    ) -> Option<IRect> {
        let lead = &span.slices[0].0;
        let of = |k: &MonitorKey| {
            let m = self.monitors().iter().find(|o| &o.key == k)?;
            Some(work(m.rect))
        };
        let a = of(lead)?;
        let b = of(&span.slices[1].0)?;
        let mut area = seraphim_core::join::work_area(span.axis, [a, b]);
        // With the desktop shifted for an overlap, the following screen's far strip isn't
        // seen: a window spanning the pair stops short of it. (For a gap, what's hidden
        // lies behind the frames, at the seam, and the desktop reaches the far edge.)
        let shifted = seraphim_core::join::join_of(&self.joins, lead).is_some_and(|j| j.desktop);
        if shifted && span.overlap_px > 0 {
            let o = span.overlap_px;
            match span.axis {
                seraphim_core::join::Axis::Across => area.w = (area.w - o).max(1),
                seraphim_core::join::Axis::Down => area.h = (area.h - o).max(1),
            }
        }
        Some(area)
    }

    /// Starts, changes or stops watching for apps' own maximize on a joined pair, to match
    /// the joins, the displays, their taskbars and Settings → General.
    pub(super) fn refresh_maximize_across(&mut self) {
        let on = self.settings.window.maximize_across;
        self.maximize_across_set = on;
        let mut pairs = Vec::new();
        if on && !self.is_demo() {
            let work = |r: IRect| seraphim_win::winlist::work_area(r).unwrap_or(r);
            for j in &self.joins {
                let Some(span) = seraphim_core::join::span(j, self.monitors()) else {
                    continue;
                };
                let Some(area) = self.pair_area(&span, work) else {
                    continue;
                };
                let rects = |mine: bool| {
                    self.monitors()
                        .iter()
                        .filter(move |m| m.mirror_of.is_none() && j.has(&m.key) == mine)
                        .map(|m| m.rect)
                };
                let two: Vec<_> = rects(true).map(|r| (r, work(r))).collect();
                let Ok(screens) = two.try_into() else {
                    continue;
                };
                pairs.push(seraphim_core::join::MaximizeArea {
                    screens,
                    area,
                    others: rects(false).collect(),
                });
            }
        }
        if self
            .maximize_across
            .as_ref()
            .is_some_and(|(p, _)| *p == pairs)
        {
            return;
        }
        if let Some((_, w)) = self.maximize_across.take() {
            self.maximize_left = w.stop();
        }
        if !on {
            self.maximize_left.clear();
        }
        if pairs.is_empty() {
            return;
        }
        match seraphim_win::maximize::MaximizeAcross::start(
            pairs.clone(),
            self.maximize_left.clone(),
        ) {
            Ok(w) => self.maximize_across = Some((pairs, w)),
            Err(e) => tracing::error!(error = %e, "maximize across joined displays not started"),
        }
    }

    /// The part of the desktop `m`'s preview shows: the monitor's own. The demo draws a joined
    /// pair as its screens show it, the following one's moved over by the overlap.
    pub fn previewed_rect(&self, m: &Monitor) -> IRect {
        let moved = self
            .span_of(&m.key)
            .filter(|s| self.is_demo() && s.slices[1].0 == m.key)
            .filter(|_| {
                seraphim_core::join::join_of(&self.joins, &m.key).is_some_and(|j| j.desktop)
            });
        let Some(span) = moved else {
            return m.rect;
        };
        let (dx, dy) = match span.axis {
            seraphim_core::join::Axis::Across => (span.overlap_px, 0),
            seraphim_core::join::Axis::Down => (0, span.overlap_px),
        };
        IRect::new(m.rect.x - dx, m.rect.y - dy, m.rect.w, m.rect.h)
    }

    /// The area the monitor menu's Bring All Windows Here, Minimize All and Restore All
    /// work on: the joined pair's, or the monitor's own.
    pub fn screen_area(&self, m: &Monitor) -> IRect {
        self.span_of(&m.key).map_or(m.rect, |s| s.desktop)
    }

    /// Puts `joins` in place (a profile loaded, or at start).
    pub(super) fn set_joins(&mut self, joins: Vec<seraphim_core::join::Join>) {
        self.share_pair_media();
        self.joins = joins;
        self.relayer = true;
        self.demo_redraw = true;
    }

    /// After a join changed around `key`: its screens (and its partner's) are drawn
    /// again, their mask bars put back, and the overlays re-stacked.
    pub(super) fn joins_changed(&mut self, ctx: &Context, key: &MonitorKey) {
        let mut keys = vec![key.clone()];
        keys.extend(
            seraphim_core::join::join_of(&self.joins, key)
                .and_then(|j| j.partner(key))
                .cloned(),
        );
        let gdis: Vec<String> = self
            .monitors()
            .iter()
            .filter(|m| keys.contains(&m.key))
            .map(|m| m.gdi_name.clone())
            .collect();
        for g in gdis {
            self.refresh_output(ctx, &g);
            // The pair's video pauses or plays on both, whatever each did before.
            if let (Some(o), Some(id)) = (self.outputs.get(&g), self.screen_id(&g)) {
                o.win.set_video_paused(self.media_set(&id).paused);
            }
            self.refresh_masks(&g, false);
        }
        self.refresh_seams();
        self.refresh_overlapped();
        self.refresh_maximize_across();
        self.demo_redraw = true;
        self.restack(ctx);
    }

    /// Starts the overlapped desktops joined pairs ask for (and stops the rest): on each
    /// pair with an overlap and Overlap Desktop on, a live, shifted copy of the desktop
    /// over the following screen ([`seraphim_win::overlap`]).
    pub(super) fn refresh_overlapped(&mut self) {
        if self.is_demo() {
            self.overlapped.clear();
            return;
        }
        let mut specs = Vec::new();
        for j in self.joins.iter().filter(|j| j.desktop) {
            let Some(span) = seraphim_core::join::span(j, self.monitors()) else {
                continue;
            };
            let Some(copies) = span.desktop_copies() else {
                continue;
            };
            let rect =
                |k: &MonitorKey| self.monitors().iter().find(|m| &m.key == k).map(|m| m.rect);
            if let (Some(lead), Some(follow)) = (rect(&span.slices[0].0), rect(&span.slices[1].0)) {
                specs.push(seraphim_win::overlap::OverlapSpec {
                    lead,
                    follow,
                    copies,
                });
            }
        }
        // Those whose place hasn't changed keep running (starting one takes a moment on
        // this thread, and the projector flickers); the rest stop first, as a new one
        // mustn't capture while an old one still shows.
        self.overlapped.retain(|(spec, _)| specs.contains(spec));
        let running: Vec<_> = self.overlapped.iter().map(|(spec, _)| *spec).collect();
        for spec in specs.into_iter().filter(|s| !running.contains(s)) {
            match seraphim_win::overlap::OverlapDesktop::start(spec) {
                Ok(d) => self.overlapped.push((spec, d)),
                Err(e) => tracing::error!(error = %e, "overlapped desktop not started"),
            }
        }
    }

    /// Puts up the seam lines joined pairs ask for (and takes down the rest): on each
    /// screen, a strip along the edge it shares with its partner, and with an overlap a
    /// second one at the overlap's far edge ([`seraphim_core::join::Span::seam_lines`]).
    pub(super) fn refresh_seams(&mut self) {
        /// The strip's thickness, pixels: plain to see, thin enough to hide little.
        const SEAM_PX: i32 = 3;
        if self.is_demo() {
            self.seams.clear();
            return;
        }
        let mut want: Vec<(String, IRect)> = Vec::new();
        for j in self.joins.iter().filter(|j| j.seam) {
            let Some(span) = seraphim_core::join::span(j, self.monitors()) else {
                continue;
            };
            // One line per screen, or two with an overlap (its two edges, on both).
            for (key, lines) in span.seam_lines(SEAM_PX) {
                let Some(m) = self.monitors().iter().find(|m| m.key == key) else {
                    continue;
                };
                for l in lines {
                    want.push((
                        m.gdi_name.clone(),
                        IRect::new(m.rect.x + l.x, m.rect.y + l.y, l.w, l.h),
                    ));
                }
            }
        }
        self.seams.clear();
        for (g, r) in want {
            match seraphim_win::overlay::SeamLine::open(r) {
                Ok(line) => self.seams.push((g, line)),
                Err(e) => tracing::error!(error = %e, screen = g, "seam line not shown"),
            }
        }
    }

    /// The joined pair `key` belongs to, as it lies now (`None` when not joined, or the
    /// pair doesn't touch or isn't all connected).
    pub fn span_of(&self, key: &MonitorKey) -> Option<seraphim_core::join::Span> {
        self.join_span(self.monitors(), key)
    }

    /// Whether a connected display is known to be off, or on its way: in standby over PJLink
    /// or DDC/CI. The canvas and the widget show Power On there, and no picture.
    pub fn is_off(&self, m: &Monitor) -> bool {
        crate::views::power::PowerButton::waking(self, m, false).is_some()
    }

    /// Whether `key` is joined with the display on its left, as staged.
    pub fn joined_left(&self, key: &MonitorKey) -> bool {
        use seraphim_core::join::{Axis, join_of};
        // Most aren't joined: no copy of the setup for them.
        join_of(&self.joins, key).is_some()
            && self
                .join_span(&self.staging.overlay(self.monitors()), key)
                .is_some_and(|s| s.axis == Axis::Across && s.slices[1].0 == *key)
    }

    /// That pair as it lies in `monitors` (the staged setup, say).
    pub fn join_span(
        &self,
        monitors: &[Monitor],
        key: &MonitorKey,
    ) -> Option<seraphim_core::join::Span> {
        let j = seraphim_core::join::join_of(&self.joins, key)?;
        seraphim_core::join::span(j, monitors)
    }
}
