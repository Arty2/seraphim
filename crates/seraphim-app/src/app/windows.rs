//! Other apps' windows: the list for Interactive mode, and moving windows between
//! monitors.

use seraphim_core::model::IRect;
use seraphim_core::settings::View;

use super::SeraphimApp;

/// How long a window that may go full screen is kept behind Seraphim: apps take a moment
/// after the key (a browser animates into full screen; PowerPoint opens its slide show).
const KEEP_BEHIND: std::time::Duration = std::time::Duration::from_millis(1500);
/// How often it's put back behind meanwhile: often enough that it's never seen over
/// Seraphim for more than a blink.
const KEEP_BEHIND_STEP: std::time::Duration = std::time::Duration::from_millis(100);

impl SeraphimApp {
    /// Read-only: the Graphical view with the Inspector closed. Monitors can't be picked
    /// or moved, and staging (Staged, Apply, Undo, History) is out of sight; windows on
    /// the previews still work, as in the widget.
    pub fn read_only(&self) -> bool {
        self.settings.ui.view == View::Graphical && !self.settings.ui.inspector
    }

    /// The program file name of a window in the list (empty if it's gone or unknown).
    pub(super) fn window_exe(&self, hwnd: isize) -> String {
        self.windows
            .iter()
            .find(|w| w.hwnd == hwnd)
            .map(|w| w.exe.clone())
            .unwrap_or_default()
    }

    /// Minimizes or restores every window on the monitor at `on` (by where its middle is;
    /// for restoring, where it was before it was minimized).
    pub(super) fn all_windows_on(&mut self, on: IRect, cmd: seraphim_win::winlist::WindowCommand) {
        use seraphim_win::winlist::WindowCommand;
        let centre_on = |r: &IRect| on.contains(r.x + r.w / 2, r.y + r.h / 2);
        if self.is_demo() {
            if cmd == WindowCommand::Minimize {
                self.windows.retain(|w| !centre_on(&w.rect));
                self.demo_redraw = true;
            }
            return;
        }
        let windows = if cmd == WindowCommand::Restore {
            seraphim_win::winlist::minimized_windows()
        } else {
            seraphim_win::winlist::top_windows()
        };
        for w in windows.iter().filter(|w| !w.elevated && centre_on(&w.rect)) {
            seraphim_win::winlist::run(w.hwnd, cmd);
        }
        self.windows_at = None;
    }

    /// After a window command that can make `hwnd` fill its screen (maximize, a
    /// keystroke such as F11, borderless, its double-click action): on Seraphim's own
    /// screen, the window is kept behind Seraphim for a moment, as the app may go full
    /// screen a little after the key, so it doesn't cover Seraphim.
    pub(super) fn guard_behind(&mut self, hwnd: isize, cmd: seraphim_win::winlist::WindowCommand) {
        use seraphim_win::winlist::WindowCommand;
        let fills = matches!(
            cmd,
            WindowCommand::Maximize | WindowCommand::Keys(_) | WindowCommand::Borderless
        );
        if !fills || self.is_demo() || self.hidden {
            return;
        }
        let (Some(me), Some(w)) = (
            self.self_rect,
            self.windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.rect),
        ) else {
            return;
        };
        let screens: Vec<IRect> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.rect)
            .collect();
        if seraphim_core::winactions::keep_behind(&screens, &w, &me, self.maximized) {
            self.keep_behind = Some((hwnd, std::time::Instant::now() + KEEP_BEHIND));
        }
    }

    /// Keeps the window [`Self::guard_behind`] chose just behind Seraphim until its time
    /// is up. It keeps the keyboard, so its keys still work.
    pub(super) fn keep_behind_tick(&mut self, ctx: &egui::Context) {
        let Some((hwnd, until)) = self.keep_behind else {
            return;
        };
        if std::time::Instant::now() >= until {
            self.keep_behind = None;
            return;
        }
        if let Some(me) = self.hwnd {
            seraphim_win::shell::place_below(seraphim_win::Hwnd(hwnd), me);
        }
        ctx.request_repaint_after(KEEP_BEHIND_STEP);
    }

    /// Demo mode: a window command on the made-up windows.
    pub(super) fn demo_window(&mut self, hwnd: isize, cmd: seraphim_win::winlist::WindowCommand) {
        use seraphim_win::winlist::WindowCommand;
        let Some(i) = self.windows.iter().position(|w| w.hwnd == hwnd) else {
            return;
        };
        // A double-click on a maximized window restores it, as Windows' own does.
        let cmd = match cmd {
            WindowCommand::Maximize if self.windows[i].maximized => WindowCommand::Restore,
            c => c,
        };
        match cmd {
            WindowCommand::BringToFront | WindowCommand::Keys(_) => {}
            WindowCommand::SendToBack => {
                let w = self.windows.remove(i);
                self.windows.push(w);
                self.demo_redraw = true;
                return;
            }
            WindowCommand::Minimize | WindowCommand::Close => {
                self.windows.remove(i);
                self.demo_restore.remove(&hwnd);
                self.demo_redraw = true;
                return;
            }
            WindowCommand::Borderless => {
                self.windows[i].borderless = !self.windows[i].borderless;
            }
            WindowCommand::OnTop(on) => self.windows[i].topmost = on,
            WindowCommand::Maximize => {
                let w = &self.windows[i];
                let centre = (w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2);
                let screen = self
                    .monitors()
                    .iter()
                    .filter(|m| m.mirror_of.is_none())
                    .find(|m| m.rect.contains(centre.0, centre.1))
                    .map(|m| m.rect);
                if let Some(screen) = screen {
                    self.demo_restore.insert(hwnd, self.windows[i].rect);
                    self.windows[i].rect = crate::demo::work_area(screen);
                    self.windows[i].maximized = true;
                }
            }
            WindowCommand::Restore => {
                if let Some(r) = self.demo_restore.remove(&hwnd) {
                    self.windows[i].rect = r;
                }
                self.windows[i].maximized = false;
            }
        }
        // Whatever was done to it, it's in front now (as Windows activates it).
        let w = self.windows.remove(i);
        self.windows.insert(0, w);
        self.demo_redraw = true;
    }

    /// Moves every window on the other monitors to `to`, each at its relative place and
    /// share of the screen (maximized ones maximized there). Windows that run as
    /// administrator can't be moved and are left.
    pub(super) fn bring_windows_here(&mut self, to: IRect) {
        let windows = if self.is_demo() {
            self.windows.clone()
        } else {
            seraphim_win::winlist::top_windows()
        };
        let screens: Vec<IRect> = self
            .monitors()
            .iter()
            .filter(|m| m.mirror_of.is_none())
            .map(|m| m.rect)
            .collect();
        let mut moves = Vec::new();
        for w in windows.iter().filter(|w| !w.elevated) {
            let centre = (w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2);
            let Some(from) = screens
                .iter()
                .copied()
                .find(|r| r.contains(centre.0, centre.1))
            else {
                continue;
            };
            // Already there (on either screen of a joined pair too).
            if from == to || to.contains(centre.0, centre.1) {
                continue;
            }
            moves.push((
                w.hwnd,
                seraphim_core::layout::bring_window(w.rect, from, to),
            ));
        }
        tracing::info!(moved = moves.len(), "windows brought to one monitor");
        if self.is_demo() {
            for (hwnd, rect) in moves {
                if let Some(d) = self.windows.iter_mut().find(|d| d.hwnd == hwnd) {
                    d.rect = rect;
                }
            }
            self.demo_redraw = true;
        } else {
            seraphim_win::winlist::move_all(moves, true, None);
        }
        self.windows_at = None;
    }

    /// Interactive mode is on and has previews to work on (Graphical view, not the widget).
    pub fn interactive_active(&self) -> bool {
        let ui = &self.settings.ui;
        // The widget is all previews (they run even with Preview off); otherwise the
        // Graphical view's previews.
        ui.interactive && (self.widget.is_some() || (ui.preview && ui.view == View::Graphical))
    }

    /// Re-reads other apps' windows every 250 ms while Interactive mode is on.
    pub(super) fn refresh_windows(&mut self) {
        if !self.interactive_active() || self.is_demo() {
            return;
        }
        let due = self
            .windows_at
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(250));
        if due {
            self.windows = seraphim_win::winlist::top_windows();
            self.windows_at = Some(std::time::Instant::now());
        }
    }
}
