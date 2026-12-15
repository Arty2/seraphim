//! The Masks section: a shape or edges cut from the screen, in black or white.

use crate::app::{Command, ScreenEdit, SeraphimApp};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{Btn, chosen_outline};
use egui::Ui;
use seraphim_core::model::Monitor;
use seraphim_core::show::{MASK_PRESETS, Mask, Screen, Section};

use super::header::section_head;
use super::{edit, mark_of};

/// Off, the mask presets and a shape of your own; a mask stays on with the clock, media
/// or a pattern. One of the screen's own shape would do nothing, so it's greyed out.
pub(super) fn mask_section(
    ui: &mut Ui,
    app: &SeraphimApp,
    m: &Monitor,
    s: &Screen,
    out: &mut Vec<Command>,
) {
    let t = |id: &str| app.i18n.t(id);
    section_head(ui, app, m, s, Section::Mask, &t("pw-masks"), out);
    let (sw, sh) = (m.rect.w.max(1) as u32, m.rect.h.max(1) as u32);
    // The presets, each as wide as its label, a field for your own in the rest of the
    // row, then the bars' color (a square button); a lit preset, clicked, takes the mask
    // away, and a double-click puts it Live.
    let gap = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        for (w, h) in MASK_PRESETS {
            let mask = Mask::Aspect { w, h };
            let label = aspect_label(w, h);
            let on = s.mask == Some(mask);
            let useful = mask.has_effect(sw, sh);
            let tip = if useful {
                app.i18n.t_args(
                    "pw-mask-tip",
                    &[
                        ("shape", label.clone().into()),
                        ("what", t(mask_use(w, h)).into()),
                    ],
                )
            } else {
                t("pw-mask-same-tip")
            };
            let resp = Btn::text(&label)
                .on(on)
                .enabled(useful || on)
                .tip(&tip)
                .show(ui);
            // The chosen shape: red while Live, dashed while waiting on Stage.
            if on {
                chosen_outline(
                    ui,
                    resp.rect,
                    mark_of(s, Section::Mask),
                    egui::StrokeKind::Inside,
                    theme::BUTTON_RADIUS,
                );
            }
            match crate::widgets::single_or_double(ui, &resp) {
                Some(crate::widgets::Clicks::Single) => {
                    edit(out, m, ScreenEdit::Mask((!on).then_some(mask)));
                }
                Some(crate::widgets::Clicks::Double) => {
                    edit(out, m, ScreenEdit::Mask(Some(mask)));
                    edit(out, m, ScreenEdit::Stage(Section::Mask, false));
                }
                None => {}
            }
        }
        // A shape of your own, typed: applied with Enter. Room for `2.39:1`, no more.
        let each = CUSTOM_W.min((ui.available_width() - theme::BUTTON_H - gap).max(0.0));
        let key = egui::Id::unique(("custom mask", m.gdi_name.as_str()));
        let custom_on = match s.mask {
            Some(Mask::Aspect { w, h }) if !MASK_PRESETS.contains(&(w, h)) => Some((w, h)),
            _ => None,
        };
        let mut typed: String = ui
            .data(|d| d.get_temp(key))
            .unwrap_or_else(|| custom_on.map_or_else(String::new, |(w, h)| aspect_label(w, h)));
        let parsed = seraphim_core::show::parse_aspect(&typed);
        let bad = !typed.trim().is_empty() && parsed.is_none();
        // Exactly `each` wide: `desired_width` leaves out the field's margins, which
        // pushed the colour button past the section's right edge.
        let resp = ui.add_sized(
            egui::vec2(each, theme::BUTTON_H),
            crate::widgets::field(&mut typed)
                .hint_text(t("pw-mask-custom-hint"))
                .text_color(if bad { theme::DANGER } else { theme::TEXT }),
        );
        let resp = resp.on_hover_text(t("pw-mask-custom-tip"));
        if resp.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && let Some((w, h)) = parsed
        {
            edit(out, m, ScreenEdit::Mask(Some(Mask::Aspect { w, h })));
        }
        ui.data_mut(|d| d.insert_temp(key, typed));
        // Black bars (the default) or white, at the row's right end, under the video's
        // Mute.
        let white = s.mask_white;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if Btn::icon(Icon::ColorSwitch)
                .mirrored(white)
                .tip(&t(if white {
                    "pw-mask-white-tip"
                } else {
                    "pw-mask-black-tip"
                }))
                .show(ui)
                .clicked()
            {
                edit(out, m, ScreenEdit::MaskWhite(!white));
            }
        });
    });
    ui.add_space(6.0);
}

/// The custom shape's field: room for `2.39:1` typed.
const CUSTOM_W: f32 = 64.0;

/// What a preset shape is used for, as a text id.
pub(super) fn mask_use(w: u16, h: u16) -> &'static str {
    match (w, h) {
        (16, 9) => "pw-mask-use-16-9",
        (4, 3) => "pw-mask-use-4-3",
        (1, 1) => "pw-mask-use-1-1",
        _ => "pw-mask-use-wide",
    }
}

/// A shape as shown on its button: `16:9`, or `2.39:1` for a decimal one.
pub(super) fn aspect_label(w: u16, h: u16) -> String {
    if h == 100 || h == 20 || h == 50 {
        let v = f64::from(w) / f64::from(h);
        format!("{}:1", (v * 100.0).round() / 100.0)
    } else {
        format!("{w}:{h}")
    }
}
