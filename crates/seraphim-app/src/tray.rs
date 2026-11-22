//! The tray icon (PLAN.md §1 "Close button and tray"): always visible; left-click opens
//! Seraphim; the right-click menu has Open Seraphim and Exit.
//!
//! Tray events arrive on another thread; they're queued here and the UI is woken so
//! [`Tray::poll`] sees them even while the window is hidden.

#[cfg(not(windows))]
use crate::i18n::I18n;

// Only constructed by the Windows tray.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Exit,
}

#[cfg(windows)]
pub use imp::Tray;

#[cfg(windows)]
mod imp {
    use std::sync::mpsc::{Receiver, channel};

    use anyhow::Context as _;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use super::TrayAction;
    use crate::i18n::I18n;

    const OPEN: &str = "open";
    const EXIT: &str = "exit";

    pub struct Tray {
        _icon: TrayIcon,
        rx: Receiver<TrayAction>,
    }

    impl Tray {
        pub fn new(ctx: &egui::Context, i18n: &I18n) -> anyhow::Result<Self> {
            let menu = Menu::new();
            menu.append_items(&[
                &MenuItem::with_id(OPEN, i18n.t("tray-open"), true, None),
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id(EXIT, i18n.t("tray-exit"), true, None),
            ])
            .context("building tray menu")?;

            let png = crate::APP_ICON_PNG;
            let data = eframe::icon_data::from_png_bytes(png).context("decoding tray icon")?;
            let icon = tray_icon::Icon::from_rgba(data.rgba, data.width, data.height)
                .context("tray icon")?;

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip(i18n.t("tray-tip"))
                .with_icon(icon)
                .build()
                .context("creating tray icon")?;

            let (tx, rx) = channel();
            let (tx2, ctx2) = (tx.clone(), ctx.clone());
            let ctx = ctx.clone();
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = e
                {
                    let _ = tx.send(TrayAction::Open);
                    ctx.request_repaint();
                }
            }));
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                let action = match e.id().0.as_str() {
                    OPEN => TrayAction::Open,
                    EXIT => TrayAction::Exit,
                    _ => return,
                };
                let _ = tx2.send(action);
                ctx2.request_repaint();
            }));
            Ok(Self { _icon: tray, rx })
        }

        pub fn poll(&self) -> Vec<TrayAction> {
            self.rx.try_iter().collect()
        }
    }
}

/// Off Windows there's no tray; the widget button minimizes instead.
#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn new(_ctx: &egui::Context, _i18n: &I18n) -> anyhow::Result<Self> {
        anyhow::bail!("the tray icon is only built on Windows")
    }

    pub fn poll(&self) -> Vec<TrayAction> {
        Vec::new()
    }
}
