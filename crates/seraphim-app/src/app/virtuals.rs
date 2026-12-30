//! Virtual screens in the app: where they stand on the canvas, whose show each has, and
//! their settings (`seraphim_core::virtuals`, docs/proposals/virtual-screens.md).

use seraphim_core::model::{IRect, Monitor, MonitorKey, Rotation};
use seraphim_core::profiles::STAND_IN;
use seraphim_core::settings::{ImageFit, ScreenResolution};
use seraphim_core::virtuals::{self, VirtualScreen};

use super::SeraphimApp;

/// A change to the virtual screens; each by its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Name(u32, String),
    Rotation(u32, Rotation),
    Resolution(u32, ScreenResolution),
    Fit(u32, ImageFit),
    /// A live copy of the display with this id in the show, or a show of its own.
    Follow(u32, Option<String>),
    Remove(u32),
}

/// Whether this display name is a virtual screen's.
pub(super) fn is_virtual_name(gdi: &str) -> bool {
    seraphim_core::profiles::stand_in_id(gdi).is_some_and(seraphim_core::remote::is_virtual)
}

impl SeraphimApp {
    /// What a virtual screen is called until it's renamed: by its letter.
    pub fn virtual_name(&self, v: &VirtualScreen) -> String {
        self.i18n
            .t_args("virtual-name", &[("letter", v.letter().into())])
    }

    /// The virtual screens as displays, right of `displays`: where the canvas has each, at
    /// [`VirtualScreen::tile`]'s size there.
    pub fn virtual_monitors(&self, displays: &[IRect]) -> Vec<(&VirtualScreen, Monitor)> {
        self.virtual_monitors_where(displays, |_| true)
    }

    /// As [`Self::virtual_monitors`], those that are `wanted` only.
    pub fn virtual_monitors_where(
        &self,
        displays: &[IRect],
        wanted: impl Fn(&VirtualScreen) -> bool,
    ) -> Vec<(&VirtualScreen, Monitor)> {
        let all = self.show.virtual_screens.iter().filter(|v| wanted(v));
        let all: Vec<_> = all.collect();
        let sizes: Vec<_> = all.iter().map(|v| v.tile()).collect();
        virtuals::beside(displays, &sizes)
            .into_iter()
            .zip(all)
            .map(|(r, v)| (v, v.monitor((r.x, r.y), &self.virtual_name(v))))
            .collect()
    }

    /// The virtual screens with a show of their own, by display name and show id: what
    /// acts on every screen, or its timer, acts on them too.
    pub(super) fn own_virtuals(&self) -> impl Iterator<Item = (String, String)> {
        self.show
            .virtual_screens
            .iter()
            .filter(|v| v.follows.is_none())
            .map(|v| (format!("{STAND_IN}{}", v.id()), v.id()))
    }

    /// Every screen with a show of its own (its timer, its media), by display name and show id.
    pub(super) fn timer_screens(&self) -> Vec<(String, String)> {
        self.monitors()
            .iter()
            .map(|m| (m.gdi_name.clone(), m.key.id()))
            .chain(self.own_virtuals())
            .collect()
    }

    /// The virtual screen with this key.
    pub fn virtual_of(&self, key: &MonitorKey) -> Option<&VirtualScreen> {
        let number = virtuals::number_of(key)?;
        self.show
            .virtual_screens
            .iter()
            .find(|v| v.number == number)
    }

    /// The display a virtual screen follows, connected or not.
    pub fn followed(&self, v: &VirtualScreen) -> Option<Monitor> {
        self.display_with(v.follows.as_deref()?)
    }

    /// The size of what a virtual screen follows: a display, or the joined pair it's in.
    pub fn followed_size(&self, v: &VirtualScreen) -> Option<(u32, u32)> {
        let m = self.followed(v)?;
        Some(self.span_of(&m.key).map_or_else(
            || (m.rect.w.unsigned_abs(), m.rect.h.unsigned_abs()),
            |s| (s.width, s.height),
        ))
    }

    /// The displays there are to duplicate, by the id to follow and how they're called: a
    /// joined pair is one, by the half the audience sees.
    pub fn followable(&self) -> Vec<(String, String)> {
        let all = self.monitors().iter().filter(|m| m.mirror_of.is_none());
        all.filter_map(|m| {
            let label = |m: &Monitor| (m.number.to_string(), crate::specs::title(m));
            let Some((lead, follow)) = self.joined_pair(m) else {
                let (number, name) = label(m);
                return Some((m.key.id(), format!("{number} · {name}")));
            };
            if lead.key != m.key {
                return None;
            }
            let ((a, name_a), (b, name_b)) = (label(lead), label(follow));
            Some((
                self.followed_as(&m.key.id()),
                format!("{a} + {b} · {name_a} + {name_b}"),
            ))
        })
        .collect()
    }

    /// The id [`Self::followable`] has for display `id`: a joined pair's, for either half.
    pub fn followed_as(&self, id: &str) -> String {
        let m = self.monitors().iter().find(|m| m.key.id() == id);
        let Some((lead, follow)) = m.and_then(|m| self.joined_pair(m)) else {
            return id.to_owned();
        };
        let seen = |m: &Monitor| self.show.is_audience(&m.key.id());
        let one = if !seen(lead) && seen(follow) {
            follow
        } else {
            lead
        };
        one.key.id()
    }

    /// The joined pair `m` is in, the left or top one first.
    pub fn joined_pair(&self, m: &Monitor) -> Option<(&Monitor, &Monitor)> {
        let span = self.span_of(&m.key)?;
        let [a, b] = span.slices.map(|(key, _)| key);
        let find = |key: &MonitorKey| self.monitors().iter().find(|m| m.key == *key);
        Some((find(&a)?, find(&b)?))
    }

    /// The display with this id in the show, connected or not.
    pub fn display_with(&self, id: &str) -> Option<Monitor> {
        self.monitors()
            .iter()
            .find(|m| m.key.id() == id)
            .cloned()
            .or_else(|| self.stand_ins().into_iter().find(|m| m.key.id() == id))
    }

    /// Where the Show panel works for virtual screen `key`: on it, or on the display it
    /// follows, whose show it has.
    pub fn virtual_target(&self, key: &MonitorKey) -> Option<Monitor> {
        let v = self.virtual_of(key)?;
        if v.follows.is_some() {
            return self.followed(v);
        }
        Some(v.monitor((0, 0), &self.virtual_name(v)))
    }

    /// Whether virtual screen `v` is black: with the display it follows, or by itself.
    pub fn virtual_black(&self, v: &VirtualScreen) -> bool {
        match v.follows.as_deref() {
            Some(id) => self
                .monitors()
                .iter()
                .find(|m| m.key.id() == id)
                .map_or_else(
                    || self.show.screen(id).blackout,
                    |m| self.is_blacked_out(&m.gdi_name),
                ),
            None => self.show.screen(&v.id()).blackout,
        }
    }

    /// Drops the media, a Stop still fading and the devices of virtual screens no longer in
    /// the show: the next one with the number starts with nothing of theirs.
    pub(super) fn forget_gone_virtuals(&mut self) {
        let show = &self.show;
        let kept =
            |id: &str| !seraphim_core::remote::is_virtual(id) || show.virtual_screen(id).is_some();
        let kept_name = |gdi: &String| seraphim_core::profiles::stand_in_id(gdi).is_none_or(kept);
        self.screen_media.retain(|id, _| kept(id));
        self.on_air_media.retain(|id, _| kept(id));
        self.media_of = self.media_of.take().filter(|id| kept(id));
        self.remote.forget_screens(|id| !kept(id));
        self.stop_blackouts.retain(kept_name);
        if let Some((_, stopping)) = &mut self.video_stopping {
            stopping.retain(kept_name);
        }
    }

    pub(super) fn edit_virtual(&mut self, edit: Edit) {
        self.demo_redraw = true;
        let find = |list: &mut Vec<VirtualScreen>, n: u32, f: &dyn Fn(&mut VirtualScreen)| {
            if let Some(v) = list.iter_mut().find(|v| v.number == n) {
                f(v);
            }
        };
        if let Edit::Rotation(n, _) = &edit {
            self.remote.forget_turns(&virtuals::id(*n));
        }
        let list = &mut self.show.virtual_screens;
        match edit {
            Edit::Name(n, name) => find(list, n, &|v| name.trim().clone_into(&mut v.name)),
            Edit::Rotation(n, r) => find(list, n, &|v| {
                v.rotation = r;
                v.turned_by = virtuals::TurnedBy::Person;
            }),
            Edit::Resolution(n, r) => find(list, n, &|v| v.resolution = Some(r)),
            Edit::Fit(n, f) => find(list, n, &|v| v.fit = f),
            Edit::Follow(n, id) => {
                find(list, n, &|v| v.follows.clone_from(&id));
                if id.is_some() {
                    // The audience's mark is the followed display's.
                    self.show.set_audience(&virtuals::id(n), false);
                }
            }
            Edit::Remove(n) => {
                self.show.remove_virtual(n);
                self.forget_gone_virtuals();
                let gone = |k: &MonitorKey| virtuals::number_of(k) == Some(n);
                if self.selected.as_ref().is_some_and(gone) {
                    self.selected = None;
                }
                let first = self.monitors().first().map(|m| m.key.clone());
                if let Some(w) = &mut self.pattern_window
                    && w.last.as_ref().is_some_and(gone)
                {
                    w.last = first;
                }
            }
        }
    }
}
