//! Turns a [`Monitor`] into the labelled rows the inspector shows, so the same text feeds
//! the Settings tab, the Specs tab, the Copy button and the canvas spec lines.

use seraphim_core::edid::Edid;
use seraphim_core::gamut;
use seraphim_core::model::{
    ColorSpace, Link, Monitor, OutputTech, Rotation, aspect_label, format_hz,
};

use crate::i18n::I18n;

/// A titled group of key/value rows.
pub struct Section {
    /// The UI text id of the title, e.g. `sec-physical-size`.
    pub id: &'static str,
    pub title: String,
    pub rows: Vec<(String, String)>,
}

impl Section {
    fn new(i18n: &I18n, title_id: &'static str) -> Self {
        Self {
            id: title_id,
            title: i18n.t(title_id),
            rows: Vec::new(),
        }
    }
    fn row(&mut self, i18n: &I18n, key_id: &str, value: impl Into<String>) {
        self.rows.push((i18n.t(key_id), value.into()));
    }
}

/// Plain-text rendering, used by the Copy button.
pub fn to_text(heading: &str, sections: &[Section]) -> String {
    let mut out = format!("{heading}\n");
    for s in sections {
        out.push_str(&format!("\n{}\n", s.title.to_uppercase()));
        for (k, v) in &s.rows {
            out.push_str(&format!("{k}: {v}\n"));
        }
    }
    out
}

/// One monitor's Specs tab (and raw EDID) as plain text or Markdown, for the Copy menus.
pub fn export(i18n: &I18n, m: &Monitor, markdown: bool) -> String {
    let heading = format!("{} {} — {}", m.number, title(m), m.gdi_name);
    let sections = spec_sections(i18n, m);
    let mut out = if markdown {
        to_markdown(&heading, &sections)
    } else {
        to_text(&heading, &sections)
    };
    if let Some(raw) = &m.edid_raw {
        let hex = seraphim_core::edid::hex_dump(raw);
        let edid = edid_heading(i18n, m);
        if markdown {
            out.push_str(&format!("\n**{edid}**\n\n```\n{hex}\n```\n"));
        } else {
            out.push_str(&format!("\n{edid}\n{hex}\n"));
        }
    }
    out
}

/// The Settings tab's values as text or Markdown, for its Copy button: the mode, scale,
/// duplicate and HDR as staged (`m` is the staged monitor).
pub fn settings_export(i18n: &I18n, m: &Monitor, markdown: bool) -> String {
    let heading = format!("{} {} — {}", m.number, title(m), m.gdi_name);
    let mut s = Section::new(i18n, "tab-settings");
    s.row(
        i18n,
        "k-graphics-card",
        m.adapter_name.clone().unwrap_or_else(|| i18n.t("unknown")),
    );
    s.row(i18n, "k-output", output_label(i18n, m.output));
    let (w, h) = (m.mode.width, m.mode.height);
    let res = if m.is_native(m.rotation, w, h) {
        format!("{w} × {h} {}", crate::views::edit::NATIVE_MARK)
    } else {
        format!("{w} × {h}")
    };
    s.row(i18n, "k-resolution", res);
    if let Some(n) = m.native_mode() {
        s.row(
            i18n,
            "k-native-mode",
            format!("{} × {} @ {}", n.width, n.height, format_hz(n.refresh_mhz)),
        );
    }
    s.row(i18n, "k-refresh-rate", format_hz(m.mode.refresh_mhz));
    s.row(i18n, "k-orientation", orientation_label(i18n, m.rotation));
    s.row(
        i18n,
        "k-scale",
        m.scale_pct
            .map_or_else(|| i18n.t("unknown"), |p| format!("{p} %")),
    );
    s.row(
        i18n,
        "k-mirror",
        m.mirror_of
            .map_or_else(|| i18n.t("mirror-none"), |n| n.to_string()),
    );
    let hdr = if !m.color.hdr_supported {
        i18n.t("not-supported")
    } else if m.color.hdr_enabled {
        i18n.t("on")
    } else {
        i18n.t("off")
    };
    s.row(i18n, "k-hdr", hdr);
    if let Some(nits) = m.color.sdr_white_nits.filter(|_| m.color.hdr_enabled) {
        s.row(i18n, "k-sdr-brightness", format!("{nits:.0} nits"));
    }
    let sections = [s];
    if markdown {
        to_markdown(&heading, &sections)
    } else {
        to_text(&heading, &sections)
    }
}

/// The Inspector header's second line: the output, then the graphics card it's on
/// ("DisplayPort · Graphics Card"); the card left out when Windows doesn't name it.
pub fn connection_line(i18n: &I18n, m: &Monitor) -> String {
    // The port first, then the graphics card, as the tile's subtitle has them.
    let output = output_label(i18n, m.output);
    match &m.adapter_name {
        Some(card) => format!("{output} · {card}"),
        None => output,
    }
}

/// Markdown rendering: a heading, then a two-column table per section.
pub fn to_markdown(heading: &str, sections: &[Section]) -> String {
    let esc = |s: &str| s.replace('|', "\\|");
    let mut out = format!("### {}\n", esc(heading));
    for s in sections {
        out.push_str(&format!("\n**{}**\n\n| | |\n|---|---|\n", esc(&s.title)));
        for (k, v) in &s.rows {
            out.push_str(&format!("| {} | {} |\n", esc(k), esc(v)));
        }
    }
    out
}

pub fn output_label(i18n: &I18n, o: OutputTech) -> String {
    i18n.t(match o {
        OutputTech::Vga => "output-vga",
        OutputTech::Dvi => "output-dvi",
        OutputTech::Hdmi => "output-hdmi",
        OutputTech::DisplayPort => "output-displayport",
        OutputTech::DisplayPortEmbedded => "output-edp",
        OutputTech::DisplayPortUsb => "output-usb-c",
        OutputTech::Internal => "output-internal",
        OutputTech::Miracast => "output-miracast",
        OutputTech::Indirect => "output-indirect",
        OutputTech::Virtual => "output-virtual",
        OutputTech::Other => "output-other",
    })
}

/// What sits between the computer and the monitor, in words; `None` when nothing does.
pub fn link_label(i18n: &I18n, link: &Link) -> Option<String> {
    Some(match link {
        Link::Direct => return None,
        Link::UsbGraphics { device: Some(d) } => {
            i18n.t_args("link-usb-graphics-named", &[("device", d.as_str().into())])
        }
        Link::UsbGraphics { device: None } => i18n.t("link-usb-graphics"),
        Link::UsbTunnel => i18n.t("link-usb-tunnel"),
        Link::Converter { from, to } => i18n.t_args(
            "link-converter",
            &[
                ("from", output_label(i18n, *from).into()),
                ("to", output_label(i18n, *to).into()),
            ],
        ),
    })
}

pub fn orientation_label(i18n: &I18n, r: Rotation) -> String {
    i18n.t(match r {
        Rotation::Landscape => "orientation-landscape",
        Rotation::Portrait => "orientation-portrait",
        Rotation::LandscapeFlipped => "orientation-landscape-flipped",
        Rotation::PortraitFlipped => "orientation-portrait-flipped",
    })
}

/// "NVIDIA GeForce RTX 4070" → "RTX 4070" for the tight subtitle; full name elsewhere.
pub fn short_adapter(name: &str) -> String {
    let mut s = name.trim();
    for prefix in [
        "NVIDIA ",
        "GeForce ",
        "AMD ",
        "Radeon(TM) ",
        "Intel(R) ",
        "Intel ",
    ] {
        s = s.strip_prefix(prefix).unwrap_or(s);
    }
    s.replace("(R)", "").replace("(TM)", "").trim().to_owned()
}

/// `27″` from the diagonal.
pub fn inches(m: &Monitor) -> Option<String> {
    m.diagonal_in().map(inches_text)
}

/// A diagonal in inches as the specs write it: 27″, 23.8″.
pub fn inches_text(d: f64) -> String {
    format!("{}″", (d * 10.0).round() / 10.0).replace(".0″", "″")
}

/// The title: nickname, else model.
pub fn title(m: &Monitor) -> String {
    m.nickname.clone().unwrap_or_else(|| m.model())
}

/// What the monitor is, under its name in a header: `brand · size`; with a nickname,
/// the model first. The tile and the Inspector share it. `brand` as
/// [`crate::app::SeraphimApp::brand`] has it.
pub fn identity(m: &Monitor, brand: String) -> String {
    let mut parts = Vec::new();
    if m.nickname.is_some() {
        parts.push(m.model());
    }
    parts.push(brand);
    parts.extend(inches(m));
    // An anticipated monitor has no make.
    parts.retain(|p| !p.is_empty());
    parts.join(" · ")
}

/// Header subtitle: `brand · size · port · graphics card`; with a nickname, the model
/// comes first.
pub fn subtitle(i18n: &I18n, m: &Monitor) -> String {
    let mut parts = vec![identity(m, m.brand())];
    parts.push(output_label(i18n, m.output));
    parts.extend(m.adapter_name.as_deref().map(short_adapter));
    parts.join(" · ")
}

/// The two spec lines under a tile: mode, then colour.
pub fn tile_lines(i18n: &I18n, m: &Monitor) -> (String, String) {
    let mut l1 = vec![
        format!("{} × {}", m.mode.width, m.mode.height),
        format_hz(m.mode.refresh_mhz),
    ];
    l1.extend(m.scale_pct.map(seraphim_core::model::percent));
    let mut l2 = Vec::new();
    if m.rotation != Rotation::Landscape {
        l2.push(orientation_label(i18n, m.rotation));
    }
    l2.extend(bit_depth(m).map(|b| format!("{b}-bit")));
    l2.push(if m.color.hdr_enabled {
        "HDR".to_owned()
    } else {
        "SDR".to_owned()
    });
    (l1.join(" · "), l2.join(" · "))
}

/// Bits per channel: the link's, else the panel's from EDID.
fn bit_depth(m: &Monitor) -> Option<u8> {
    m.color
        .link_bpc
        .or_else(|| m.edid.as_ref().and_then(|e| e.bit_depth))
}

fn mode_text(w: u32, h: u32, mhz: u32) -> String {
    format!("{w} × {h} @ {}", format_hz(mhz))
}

/// Settings tab: Mode (duplicate, join), Display, Physical Size, Color (the connection is
/// in the Inspector's header, [`connection_line`]). The Inspector swaps the editable rows
/// for controls.
pub fn settings_sections(
    i18n: &I18n,
    m: &Monitor,
    all: &[Monitor],
    joins: &[seraphim_core::join::Join],
) -> Vec<Section> {
    let unknown = || i18n.t("unknown");
    let mut display = Section::new(i18n, "sec-display");
    display.row(
        i18n,
        "k-resolution",
        format!("{} × {}", m.mode.width, m.mode.height),
    );
    if let Some(n) = m.native_mode() {
        display.row(
            i18n,
            "k-native-mode",
            mode_text(n.width, n.height, n.refresh_mhz),
        );
    }
    display.row(i18n, "k-refresh-rate", format_hz(m.mode.refresh_mhz));
    display.row(i18n, "k-orientation", orientation_label(i18n, m.rotation));
    display.row(
        i18n,
        "k-scale",
        m.scale_pct.map_or_else(unknown, |s| format!("{s} %")),
    );
    let source = m
        .mirror_of
        .and_then(|n| all.iter().find(|o| o.number == n && o.mirror_of.is_none()));
    let mirror = source.map_or_else(
        || i18n.t("mirror-none"),
        |src| format!("{} · {}", src.number, title(src)),
    );
    let mut mode = Section::new(i18n, "sec-mode");
    mode.row(i18n, "k-mirror", mirror);
    let join = seraphim_core::join::join_of(joins, &m.key);
    let partner = join
        .and_then(|j| j.partner(&m.key))
        .and_then(|k| all.iter().find(|o| &o.key == k));
    mode.row(
        i18n,
        "k-join",
        partner.map_or_else(
            || i18n.t("mirror-none"),
            |o| format!("{} · {}", o.number, title(o)),
        ),
    );
    if let Some(span) = join.and_then(|j| seraphim_core::join::span(j, all))
        && span.overlap_px != 0
    {
        let key = if span.overlap_px > 0 {
            "k-overlap"
        } else {
            "k-gap"
        };
        mode.row(
            i18n,
            key,
            format!(
                "{} px · {:.1} %",
                span.overlap_px.abs(),
                span.overlap_pct().abs()
            ),
        );
    }

    let mut size = Section::new(i18n, "sec-physical-size");
    match m.native_size_mm() {
        Some((w, h)) => {
            size.row(
                i18n,
                "k-diagonal-in",
                format!("{:.1}", m.diagonal_in().unwrap_or(0.0)),
            );
            size.row(
                i18n,
                "k-width-height-cm",
                format!("{:.1} × {:.1}", w / 10.0, h / 10.0),
            );
        }
        None => size.row(i18n, "k-diagonal-in", i18n.t("not-reported")),
    }

    let mut color = Section::new(i18n, "sec-color");
    let hdr = if !m.color.hdr_supported {
        i18n.t("not-supported")
    } else if m.color.hdr_enabled {
        i18n.t("on")
    } else {
        i18n.t("off")
    };
    color.row(i18n, "k-hdr", hdr);
    if m.color.hdr_enabled
        && let Some(n) = m.color.sdr_white_nits
    {
        color.row(i18n, "k-sdr-brightness", format!("{n:.0} nits"));
    }
    vec![mode, display, size, color]
}

/// Specs tab: identity, panel, colour capability, connection and link.
pub fn spec_sections(i18n: &I18n, m: &Monitor) -> Vec<Section> {
    let nr = || i18n.t("not-reported");
    let e: Option<&Edid> = m.edid.as_ref();

    let mut id = Section::new(i18n, "sec-identity");
    id.row(i18n, "k-manufacturer", m.manufacturer());
    id.row(i18n, "k-model", m.full_model());
    id.row(i18n, "k-product-code", format!("0x{:04X}", m.key.product));
    let serial = m
        .key
        .serial_str
        .clone()
        .or_else(|| m.key.serial.map(|s| s.to_string()));
    id.row(i18n, "k-serial", serial.unwrap_or_else(nr));
    let made = e.and_then(|e| match (e.year, e.week, e.is_model_year) {
        (Some(y), _, true) => Some(i18n.t_args("model-year", &[("year", y.into())])),
        (Some(y), Some(w), false) => Some(i18n.t_args(
            "manufactured-week",
            &[("year", y.into()), ("week", w.into())],
        )),
        (Some(y), None, false) => Some(y.to_string()),
        _ => None,
    });
    id.row(i18n, "k-manufactured", made.unwrap_or_else(nr));

    let mut panel = Section::new(i18n, "sec-panel");
    // What the monitor reports (EDID), not a size set in the Inspector.
    let reported = m.edid_size_mm();
    let reported_diag = reported.map(|(w, h)| (w * w + h * h).sqrt() / 25.4);
    let size = match (reported_diag, reported) {
        (Some(d), Some((w, h))) => format!("{d:.1}″ · {w:.0} × {h:.0} mm"),
        _ => nr(),
    };
    panel.row(i18n, "k-size", size);
    let native = m.native_mode();
    let reported_ppi = reported_diag.filter(|d| *d > 0.0).map(|d| {
        let n = native.unwrap_or(m.mode);
        let (w, h) = (f64::from(n.width), f64::from(n.height));
        (w * w + h * h).sqrt() / d
    });
    let density = match (reported_ppi, native) {
        (Some(ppi), Some(n)) => format!("{ppi:.0} ppi · {}", aspect_label(n.width, n.height)),
        (Some(ppi), None) => format!("{ppi:.0} ppi"),
        (None, Some(n)) => aspect_label(n.width, n.height),
        (None, None) => nr(),
    };
    panel.row(i18n, "k-pixel-density", density);
    panel.row(
        i18n,
        "k-native-mode",
        native.map_or_else(nr, |n| mode_text(n.width, n.height, n.refresh_mhz)),
    );
    let mut range = e
        .and_then(|e| e.range)
        .map(|r| format!("{} – {} Hz", r.min_v_hz, r.max_v_hz));
    if let Some((lo, hi)) = e.and_then(|e| e.vrr_hz) {
        let vrr = i18n.t_args("vrr", &[("range", format!("{lo} – {hi} Hz").into())]);
        range = Some(range.map_or(vrr.clone(), |r| format!("{r} · {vrr}")));
    }
    panel.row(i18n, "k-refresh-range", range.unwrap_or_else(nr));

    let mut cap = Section::new(i18n, "sec-color-capability");
    let depth = match (m.color.link_bpc, m.color.encoding) {
        (Some(b), Some(enc)) => format!("{b} bpc · {}", enc.short()),
        (Some(b), None) => format!("{b} bpc"),
        _ => nr(),
    };
    cap.row(i18n, "k-bit-depth", depth);
    if let Some(b) = e.and_then(|e| e.bit_depth) {
        cap.row(i18n, "k-panel-bit-depth", format!("{b} bpc"));
    }
    let space = match m.color.color_space {
        Some(ColorSpace::Bt2020Pq) => "BT.2020 · PQ".to_owned(),
        Some(ColorSpace::Srgb) => "sRGB".to_owned(),
        Some(ColorSpace::Other) | None => nr(),
    };
    cap.row(i18n, "k-color-space", space);
    let hdr_meta = e.and_then(|e| e.hdr);
    let lum = match (m.color.min_nits, m.color.max_nits) {
        (Some(lo), Some(hi)) => Some((lo, hi)),
        _ => hdr_meta.and_then(|h| Some((h.min_nits.unwrap_or(0.0), h.max_nits?))),
    };
    cap.row(
        i18n,
        "k-luminance",
        lum.map_or_else(nr, |(lo, hi)| format!("{} – {hi:.0} nits", trim_nits(lo))),
    );
    let primaries = m.color.primaries.or_else(|| e.map(|e| e.chromaticity));
    let gamut = primaries
        .and_then(|p| gamut::summary(&p))
        .map(|(c, name)| format!("≈ {:.0} % {name}", c * 100.0));
    cap.row(i18n, "k-gamut", gamut.unwrap_or_else(nr));
    if let Some(h) = hdr_meta {
        let mut formats = Vec::new();
        if h.eotf_pq {
            formats.push("HDR10 (PQ)");
        }
        if h.eotf_hlg {
            formats.push("HLG");
        }
        if !formats.is_empty() {
            cap.row(i18n, "k-hdr-formats", formats.join(" · "));
        }
    }

    let mut conn = Section::new(i18n, "sec-connection");
    conn.row(i18n, "k-output", output_label(i18n, m.output));
    // An integrated screen has no input of its own to name.
    let integrated = matches!(
        m.output,
        OutputTech::Internal | OutputTech::DisplayPortEmbedded
    );
    if !integrated
        && let Some(input) = m
            .edid
            .as_ref()
            .and_then(seraphim_core::model::monitor_input)
    {
        conn.row(i18n, "k-monitor-input", output_label(i18n, input));
    }
    conn.row(
        i18n,
        "k-through",
        link_label(i18n, &m.link()).unwrap_or_else(|| i18n.t("link-direct")),
    );
    conn.row(i18n, "k-adapter", m.adapter_name.clone().unwrap_or_else(nr));
    conn.row(i18n, "k-device", m.gdi_name.clone());

    let mut link = Section::new(i18n, "sec-link");
    link.row(
        i18n,
        "k-color-format",
        m.color.encoding.map_or_else(nr, |e| e.label().to_owned()),
    );
    link.row(
        i18n,
        "k-bits-per-channel",
        m.color.link_bpc.map_or_else(nr, |b| b.to_string()),
    );
    // Windows has no public API for the DSC state.
    link.row(i18n, "k-dsc", nr());

    vec![id, panel, cap, conn, link]
}

/// "0.05", "0.4", "1" — luminance minimums span decades.
fn trim_nits(v: f32) -> String {
    if v >= 1.0 {
        format!("{v:.0}")
    } else if v >= 0.1 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}").trim_end_matches('0').to_owned()
    }
}

/// The Raw EDID heading.
pub fn edid_heading(i18n: &I18n, m: &Monitor) -> String {
    match (&m.edid_raw, &m.edid) {
        (Some(raw), Some(e)) => {
            let version = format!("{}.{}", e.version.0, e.version.1);
            let id = if e.has_cta {
                "raw-edid-cta"
            } else {
                "raw-edid"
            };
            i18n.t_args(
                id,
                &[("bytes", raw.len().into()), ("version", version.into())],
            )
        }
        _ => i18n.t("raw-edid-none"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown() {
        let s = Section {
            id: "x",
            title: "Panel".into(),
            rows: vec![("Size".into(), "27″ | 597 mm".into())],
        };
        let md = to_markdown("1 Dell", &[s]);
        assert_eq!(
            md,
            "### 1 Dell\n\n**Panel**\n\n| | |\n|---|---|\n| Size | 27″ \\| 597 mm |\n"
        );
    }

    #[test]
    fn adapter_names() {
        assert_eq!(short_adapter("NVIDIA GeForce RTX 4070"), "RTX 4070");
        assert_eq!(
            short_adapter("Intel(R) UHD Graphics 770"),
            "UHD Graphics 770"
        );
        assert_eq!(short_adapter("AMD Radeon(TM) RX 7900 XTX"), "RX 7900 XTX");
    }

    #[test]
    fn nits() {
        assert_eq!(trim_nits(0.05), "0.05");
        assert_eq!(trim_nits(0.4), "0.4");
        assert_eq!(trim_nits(600.0), "600");
    }
}
