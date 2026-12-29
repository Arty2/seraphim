//! The tray icon (PLAN.md §1 "Close button and tray"): always visible; left-click opens
//! Seraphim; the right-click menu has Open Seraphim, Toggle Widget, Minimize,
//! Settings… and Exit.
//!
//! Tray events arrive on another thread; they're queued here and the UI is woken so
//! [`Tray::poll`] sees them even while the window is hidden.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    /// Into widget mode, or back to the full window.
    Widget,
    Minimize,
    Settings,
    Exit,
}

pub use imp::Tray;

mod imp {
    use std::sync::mpsc::{Receiver, channel};

    /// The tray's ꙮ: the glyph in Seraphim's text colour (dark on a light taskbar), at
    /// the notification area's icon size in pixels.
    fn tray_glyph() -> Option<tray_icon::Icon> {
        let px = seraphim_win::os::tray_icon_px();
        use crate::icons::Icon;
        // Dark on light has its own glyph, with smaller holes.
        let (glyph, colour) = if seraphim_win::os::light_taskbar() {
            (Icon::SeraphimLight, "#1c1c1c")
        } else {
            (Icon::Seraphim, "#ffffff")
        };
        let svg = glyph.svg().replace("#ffffff", colour);
        let img = egui_extras::image::load_svg_bytes_with_size(
            svg.as_bytes(),
            egui::SizeHint::Size {
                width: px,
                height: px,
                maintain_aspect_ratio: true,
            },
            &crate::media::svg_options(),
        )
        .ok()?;
        let [w, h] = img.size;
        let rgba: Vec<u8> = img
            .pixels
            .iter()
            .flat_map(|c| c.to_srgba_unmultiplied())
            .collect();
        tray_icon::Icon::from_rgba(rgba, w as u32, h as u32).ok()
    }

    use anyhow::Context as _;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use super::TrayAction;
    use crate::i18n::I18n;

    const OPEN: &str = "open";
    const WIDGET: &str = "widget";
    const MINIMIZE: &str = "minimize";
    const SETTINGS: &str = "settings";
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
                &MenuItem::with_id(WIDGET, i18n.t("tray-widget"), true, None),
                &MenuItem::with_id(MINIMIZE, i18n.t("tray-minimize"), true, None),
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id(SETTINGS, i18n.t("tray-settings"), true, None),
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id(EXIT, i18n.t("tray-exit"), true, None),
            ])
            .context("building tray menu")?;

            // The ꙮ glyph alone, no background, drawn at the tray's own pixel size so it's
            // never scaled (and so never blurred); dark on a light taskbar. The exe's
            // icon and the PNG are fallbacks.
            let icon =
                match tray_glyph().map_or_else(|| tray_icon::Icon::from_resource(1, None), Ok) {
                    Ok(icon) => icon,
                    Err(_) => {
                        let png = crate::APP_ICON_PNG;
                        let data =
                            eframe::icon_data::from_png_bytes(png).context("decoding tray icon")?;
                        tray_icon::Icon::from_rgba(data.rgba, data.width, data.height)
                            .context("tray icon")?
                    }
                };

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
                    WIDGET => TrayAction::Widget,
                    MINIMIZE => TrayAction::Minimize,
                    SETTINGS => TrayAction::Settings,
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
