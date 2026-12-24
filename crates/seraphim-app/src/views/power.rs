//! Standby / Power On: the icon alone in the Inspector's header; as a label and its icon in place of
//! DISCONNECTED on a projector's outline (design/mockups/power-label.html), and in the
//! widget, over the tile of a display that's off. Over PJLink
//! for a display linked to its projector, else over DDC/CI.

use egui::{Color32, Id, Rect, Sense, Ui, pos2, vec2};
use seraphim_core::ddc::{POWER_ON, POWER_VCP, is_asleep, power_toggle};
use seraphim_core::model::{Monitor, MonitorKey};
use seraphim_core::pjlink::Power;
use seraphim_core::projector::{Status, Target};

use super::projector::{elapsed, failure_text, progress, turn};
use crate::app::{Command, SeraphimApp};
use crate::icons::Icon;
use crate::theme;

/// Between the label and its icon.
const GAP: f32 = 7.0;

/// The button as it is now: what it says, and what a click does.
pub(crate) struct PowerButton {
    label: String,
    icon: Icon,
    color: Color32,
    hover: Color32,
    tip: String,
    now: Now,
    /// The label is how long it's been switching.
    timed: bool,
    /// `None`: it can't be clicked now.
    command: Option<Command>,
}

/// What the display is doing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Now {
    On,
    Off,
    WarmingUp,
    CoolingDown,
    /// It hasn't said lately.
    Unknown,
}

impl Now {
    fn of(status: Option<&Status>) -> Self {
        match status.and_then(Status::power_now) {
            Some(Power::On) => Self::On,
            Some(Power::Standby) => Self::Off,
            Some(Power::WarmingUp) => Self::WarmingUp,
            Some(Power::Cooling) => Self::CoolingDown,
            None => Self::Unknown,
        }
    }
}

impl PowerButton {
    /// For a connected display; `None` when it has no power control.
    pub(crate) fn connected(app: &SeraphimApp, m: &Monitor) -> Option<Self> {
        let Some(address) = app.projector_address(&m.key) else {
            return Self::over_ddc(app, m);
        };
        let status = app.projector_status(address);
        if let Some(busy) = status.and_then(|s| Self::switching(app, s)) {
            return Some(busy);
        }
        let turn = turn(app, m, status);
        let command = turn
            .can
            .then(|| Command::PowerProjector(m.key.clone(), turn.target));
        Some(Self {
            now: Now::of(status),
            ..Self::new(app, turn.target == Target::On, turn.tip, command)
        })
    }

    /// For a display that isn't connected: only a linked projector can be woken then.
    pub(crate) fn disconnected(app: &SeraphimApp, key: &MonitorKey) -> Option<Self> {
        let address = app.projector_address(key)?;
        let status = app.projector_status(address);
        if let Some(busy) = status.and_then(|s| Self::switching(app, s)) {
            return Some(busy);
        }
        let on_tip = app.i18n.t("projector-power-on-tip");
        let failure = status.and_then(|s| s.failure.as_ref());
        let tip = if let Some(f) = failure {
            format!("{}\n{on_tip}", failure_text(&app.i18n, f))
        } else if status.and_then(Status::power_now) == Some(Power::On) {
            app.i18n.t("projector-on-unseen")
        } else {
            on_tip
        };
        let command = Command::PowerProjector(key.clone(), Target::On);
        let mut button = Self::new(app, true, tip, Some(command));
        button.now = Now::of(status);
        if failure.is_some() {
            button.icon = Icon::WarningAlt;
        }
        Some(button)
    }

    /// For the widget: only to wake a display, `gone` (not connected) or not; `None` while
    /// it's on, or can't be woken. Standby's question has no room there.
    pub(crate) fn waking(app: &SeraphimApp, m: &Monitor, gone: bool) -> Option<Self> {
        if gone {
            return Self::disconnected(app, &m.key);
        }
        let Some(address) = app.projector_address(&m.key) else {
            let asleep = app.ddc_of(m)?.power.is_some_and(is_asleep);
            return asleep.then(|| Self::over_ddc(app, m)).flatten();
        };
        // One not heard from lately is on, as Windows sees its display: a picture that may
        // be showing isn't dimmed over an old answer. The widget and
        // the canvas keep asking.
        let status = app.projector_status(address)?;
        let off = status
            .power_now()
            .is_some_and(|p| !matches!(p, Power::On | Power::WarmingUp));
        (off || status.switching().is_some())
            .then(|| Self::disconnected(app, &m.key))
            .flatten()
    }

    /// Over DDC/CI, for a display that says its power mode.
    fn over_ddc(app: &SeraphimApp, m: &Monitor) -> Option<Self> {
        if !cfg!(feature = "apply") || app.ddc_blocked(m).is_some() {
            return None;
        }
        let d = app.ddc_of(m)?;
        let to = power_toggle(d.power?, &d.power_modes)?;
        let wakes = to == POWER_ON;
        // As for a projector: with the main display dark, nothing's left to wake it with.
        let allowed = wakes || app.standby_allowed(m);
        let tip = app.i18n.t(match (wakes, allowed) {
            (true, _) => "ddc-power-on-tip",
            (false, true) => "ddc-standby-tip",
            (false, false) => "projector-standby-main-tip",
        });
        let command = allowed.then(|| Command::SetDdcChoice(m.key.clone(), POWER_VCP, to));
        Some(Self::new(app, wakes, tip, command))
    }

    fn new(app: &SeraphimApp, wakes: bool, tip: String, command: Option<Command>) -> Self {
        let (id, color, hover) = if wakes {
            ("power-on-button", theme::WARNING, theme::TEXT)
        } else {
            ("power-standby", theme::TEXT, theme::DANGER)
        };
        Self {
            label: app.i18n.t(id),
            icon: Icon::Power,
            color: if command.is_some() {
                color
            } else {
                theme::TEXT3
            },
            hover,
            tip,
            now: if wakes { Now::Off } else { Now::On },
            timed: false,
            command,
        }
    }

    /// A projector on its way: the time since the click, and no click until it's done.
    fn switching(app: &SeraphimApp, status: &Status) -> Option<Self> {
        Some(Self {
            label: elapsed(status)?,
            icon: Icon::Power,
            color: theme::WARNING,
            hover: theme::WARNING,
            tip: progress(&app.i18n, status)?,
            now: match status.switching()?.0 {
                Target::On => Now::WarmingUp,
                Target::Standby => Now::CoolingDown,
            },
            timed: true,
            command: None,
        })
    }

    /// Draws its icon alone, ending at `right`, centred on `y`, in the colour of what the
    /// display is doing: Live while it's on, Preview while it warms up (with how long it
    /// has), white while it's off, grey while it hasn't said. Its label is in the tip. Where it starts.
    pub(crate) fn show_right(
        mut self,
        ui: &Ui,
        right: f32,
        y: f32,
        id: Id,
        out: &mut Vec<Command>,
    ) -> f32 {
        self.color = match self.now {
            // What went wrong last, as on the tile.
            _ if self.icon == Icon::WarningAlt => theme::WARNING,
            Now::On => theme::live(),
            Now::WarmingUp => theme::preview(),
            Now::Off | Now::CoolingDown => theme::TEXT,
            Now::Unknown => theme::TEXT3,
        };
        self.hover = self.color.gamma_multiply(HOVER_DIM);
        if !self.timed {
            self.tip = format!("{}\n{}", self.label, self.tip);
        }
        let label = self.timed.then(|| self.layout(ui));
        let left = right - label.as_ref().map_or(theme::ICON, width);
        self.paint(ui, label, pos2(left, y), super::canvas::BADGE, id, out);
        left
    }

    /// Draws it in the middle of `r`, `height` tall: the icon alone where the label has no
    /// room, nothing where a square that tall has none either.
    pub(crate) fn show_centred(
        self,
        ui: &Ui,
        r: Rect,
        height: f32,
        id: Id,
        out: &mut Vec<Command>,
    ) {
        if r.width() < height || r.height() < height {
            return;
        }
        let label = Some(self.layout(ui)).filter(|g| width(g) + 2.0 * GAP <= r.width());
        let w = label.as_ref().map_or(theme::ICON, width);
        let at = pos2(r.center().x - w / 2.0, r.center().y);
        self.paint(ui, label, at, height, id, out);
    }

    fn layout(&self, ui: &Ui) -> std::sync::Arc<egui::Galley> {
        // Coloured when painted, as the pointer may be over it.
        ui.painter()
            .layout_no_wrap(self.label.clone(), font(), Color32::PLACEHOLDER)
    }

    /// `at`: its left end, on the centreline of both the label's capitals and the icon; clicks
    /// are taken `height` tall.
    fn paint(
        self,
        ui: &Ui,
        label: Option<std::sync::Arc<egui::Galley>>,
        at: egui::Pos2,
        height: f32,
        id: Id,
        out: &mut Vec<Command>,
    ) {
        let w = label.as_ref().map_or(theme::ICON, width);
        let area = Rect::from_min_size(pos2(at.x, at.y - height / 2.0), vec2(w, height));
        let sense = if self.command.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(area, id, sense).on_hover_text(self.tip);
        let color = if self.command.is_some() && resp.hovered() {
            self.hover
        } else {
            self.color
        };
        if let Some(g) = label {
            let top = crate::widgets::cap_centred_top(&g, font().size, at.y);
            ui.painter().galley(pos2(at.x, top), g, color);
        }
        let icon = Rect::from_center_size(
            pos2(area.right() - theme::ICON / 2.0, at.y),
            egui::Vec2::splat(theme::ICON),
        );
        self.icon.paint(ui, icon, color);
        if let Some(command) = self.command
            && resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            out.push(command);
        }
    }
}

/// The icon alone is dimmed this much under the pointer: its colour says the state.
const HOVER_DIM: f32 = 0.75;

/// The label's font: the body's size, as strong as a title.
fn font() -> egui::FontId {
    egui::FontId::new(theme::body().size, theme::semibold())
}

/// The label, its gap and the icon.
fn width(label: &std::sync::Arc<egui::Galley>) -> f32 {
    label.size().x + GAP + theme::ICON
}
