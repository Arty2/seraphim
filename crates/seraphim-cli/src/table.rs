//! `--format table`: the JSON replies laid out for people at a terminal.
//!
//! Built from the same JSON the default format prints, so both always say the same
//! thing. Not a contract: columns may change; scripts should read the JSON.

use std::fmt::Write as _;

use serde_json::Value;

use crate::Command;

/// The reply to `command` as text.
pub fn render(command: &Command, v: &Value) -> String {
    match command {
        Command::Monitors { .. } | Command::Watch => monitors(v),
        Command::WatchShow => show(v),
        Command::Profiles => profiles(v),
        Command::Stage(_) => stage(v),
        Command::Validate(_) => format!(
            "Profile {}: Windows would accept it ({} change(s)).\n",
            text(&v["profile"]),
            text(&v["changes"])
        ),
        Command::Edid(_) => edid(v),
        Command::Control {
            request: seraphim_core::control::Request::Cameras,
            ..
        } => cameras(v),
        Command::Control {
            request: seraphim_core::control::Request::State,
            ..
        } => state(v),
        Command::Control { .. } => told(v),
        Command::Projector(_) => projector(v),
        // A script, printed as it is (its own text, with its lines).
        Command::Completions => v["script"].as_str().unwrap_or_default().to_owned(),
        Command::Help | Command::Version => format!(
            "seraphim-cli for Seraphim {} (JSON contract version {})\n",
            text(&v["seraphim"]),
            text(&v["version"])
        ),
    }
}

/// `state`: a line for each screen with what it shows, then what else there is to tell.
fn state(v: &Value) -> String {
    let mut out = screens(v);
    let d = &v["data"];
    if let Some(n) = d["queued"].as_u64().filter(|n| *n > 0) {
        let _ = writeln!(out, "queued  {n}");
    }
    if !d["sounds"]["playing"].is_null() {
        let _ = writeln!(out, "sound  {}", text(&d["sounds"]["playing"]));
    }
    if d["music"]["playing"] == true {
        out.push_str("music  playing\n");
    }
    out
}

/// `watch show`: the screens at each change, then a blank line.
fn show(v: &Value) -> String {
    match v["event"].as_str() {
        Some("show") => {}
        Some("not_running") => return "Seraphim isn't running.\n".to_owned(),
        _ => return format!("error: {}\n", text(&v["message"])),
    }
    screens(v) + "\n"
}

/// A `state` reply's screens, one a line, and the Show panel's focus.
fn screens(v: &Value) -> String {
    let mut out = String::new();
    for list in ["screens", "virtual_screens"] {
        for s in v["data"][list].as_array().into_iter().flatten() {
            let mut on = Vec::new();
            if s["blackout"] == true {
                on.push("blackout".to_owned());
            }
            if s["clock"].is_object() {
                on.push(format!("timer {}", text(&s["clock"]["digits"])));
            }
            for x in ["media", "mask"] {
                if s[x] == true {
                    on.push(x.to_owned());
                }
            }
            if s["pattern"].is_string() {
                on.push(text(&s["pattern"]));
            }
            if on.is_empty() {
                on.push("—".to_owned());
            }
            let which = if s["number"].is_null() {
                &s["letter"]
            } else {
                &s["number"]
            };
            let _ = writeln!(out, "{}  {}", text(which), on.join(", "));
        }
    }
    let panel = &v["data"]["show_panel"];
    if panel["section"].is_string() {
        // The Show panel has a virtual screen's id: called by its letter, as its line is.
        let display = &panel["display"];
        let which = v["data"]["virtual_screens"]
            .as_array()
            .and_then(|all| all.iter().find(|s| &s["id"] == display))
            .map_or(display, |s| &s["letter"]);
        let (which, section) = (text(which), text(&panel["section"]));
        let _ = writeln!(out, "focus  {which} {section}");
    }
    out
}

/// What Seraphim answered, one `name  value` a line (`setting`, `update`), or that it's
/// done.
fn told(v: &Value) -> String {
    let Some(map) = v["data"].as_object() else {
        return "Done.\n".to_owned();
    };
    let wide = map.keys().map(String::len).max().unwrap_or(0);
    map.iter()
        .map(|(k, v)| format!("{k:wide$}  {}\n", flat(v)))
        .collect()
}

/// `cameras`: one name a line, the one in use marked.
fn cameras(v: &Value) -> String {
    let list = v["data"]["cameras"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    if list.is_empty() {
        return "No cameras.\n".to_owned();
    }
    let mut out = String::new();
    for c in list {
        let mark = if c["in_use"].as_bool() == Some(true) {
            "  (in use)"
        } else {
            ""
        };
        let _ = writeln!(out, "{}{mark}", text(&c["name"]));
    }
    out
}

/// An error reply as text.
pub fn error(v: &Value) -> String {
    // A projector command's error comes with what was said before it went wrong.
    let before = if v.get("transcript").is_some() {
        projector(v) + "\n"
    } else {
        String::new()
    };
    format!("{before}error: {}\n", text(&v["error"]["message"]))
}

/// `projector`: the conversation, then what it said about itself.
fn projector(v: &Value) -> String {
    let mut out = format!(
        "PJLink conversation with {}:{}\n",
        text(&v["projector"]["address"]),
        text(&v["projector"]["port"])
    );
    for e in v["transcript"].as_array().into_iter().flatten() {
        let arrow = match e["direction"].as_str() {
            Some("sent") => "->",
            Some("received") => "<-",
            _ => "  ",
        };
        let ms = e["ms"].as_u64().unwrap_or(0);
        out.push_str(&format!("{ms:>7} ms  {arrow}  {}\n", text(&e["text"])));
    }
    let info = v["info"].as_object().filter(|o| !o.is_empty());
    if let Some(info) = info {
        out.push_str("\nWhat it said\n");
        let width = info.keys().map(|k| k.chars().count()).max().unwrap_or(0);
        for (k, val) in info {
            let line = format!("  {:<width$}  {}", k.replace('_', " "), flat(val));
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    if let Some(states) = v["states"].as_array().filter(|s| !s.is_empty()) {
        out.push_str("\nPower\n");
        for s in states {
            out.push_str(&format!(
                "{:>5} s  {}\n",
                text(&s["seconds"]),
                text(&s["power"])
            ));
        }
    }
    if let Some(displays) = v["displays"].as_array() {
        out.push_str("\nConnected displays that could be it\n");
        if displays.is_empty() {
            out.push_str("  none (no Epson display connected, none with its serial)\n");
        } else {
            let rows: Vec<Vec<String>> = displays
                .iter()
                .map(|d| {
                    vec![
                        text(&d["number"]),
                        text(&d["model"]),
                        text(&d["edid_serial"]),
                        text(&d["edid_serial_number"]),
                        if d["matches"] == true { "yes" } else { "no" }.to_owned(),
                    ]
                })
                .collect();
            out.push_str(&columns(
                &[
                    "Display",
                    "Model",
                    "EDID serial",
                    "EDID serial no.",
                    "Matches",
                ],
                &rows,
            ));
        }
    }
    out
}

/// A decoded answer on one line: lists joined, objects as `key value` pairs.
fn flat(v: &Value) -> String {
    match v {
        Value::Array(a) => a.iter().map(flat).collect::<Vec<_>>().join(", "),
        Value::Object(o) => o
            .iter()
            .map(|(k, v)| format!("{k} {}", flat(v)))
            .collect::<Vec<_>>()
            .join(", "),
        other => text(other),
    }
}

/// A JSON value as plain text: strings without quotes, null as "—". Control characters
/// (escape sequences among them) show as "�": a name comes from a monitor's EDID or an
/// imported profile, and must not steer the terminal.
fn text(v: &Value) -> String {
    match v {
        Value::Null => "—".to_owned(),
        Value::String(s) => s
            .chars()
            .map(|c| if c.is_control() { '\u{FFFD}' } else { c })
            .collect(),
        Value::Bool(true) => "yes".to_owned(),
        Value::Bool(false) => "no".to_owned(),
        other => other.to_string(),
    }
}

/// Left-aligned columns, two spaces apart, with a header row.
fn columns(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = header.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count());
        }
    }
    let mut out = String::new();
    let mut line = |cells: &mut dyn Iterator<Item = &str>| {
        let mut l = String::new();
        for (i, (cell, w)) in cells.zip(&widths).enumerate() {
            if i > 0 {
                l.push_str("  ");
            }
            let _ = write!(l, "{cell:<w$}");
        }
        out.push_str(l.trim_end());
        out.push('\n');
    };
    line(&mut header.iter().copied());
    for row in rows {
        line(&mut row.iter().map(String::as_str));
    }
    out
}

fn monitors(v: &Value) -> String {
    let list = v["displays"].as_array().map_or(&[][..], Vec::as_slice);
    let with_ddc = list.iter().any(|m| m.get("ddc").is_some());
    let mut header = vec![
        "#", "Name", "Mode", "Position", "Scale", "Primary", "HDR", "Mirrors",
    ];
    if with_ddc {
        header.extend(["Bright", "Contrast", "Input"]);
    }
    let rows: Vec<Vec<String>> = list
        .iter()
        .map(|m| {
            let hz = m["mode"]["refresh_hz"].as_f64().unwrap_or(0.0);
            let mut row = vec![
                text(&m["number"]),
                text(&m["name"]),
                format!(
                    "{}×{} @ {}",
                    text(&m["mode"]["width"]),
                    text(&m["mode"]["height"]),
                    seraphim_core::model::format_hz((hz * 1000.0).round() as u32)
                ),
                format!("{}, {}", text(&m["rect"]["x"]), text(&m["rect"]["y"])),
                m["scale_pct"]
                    .as_u64()
                    .map_or_else(|| "—".to_owned(), seraphim_core::model::percent),
                text(&m["primary"]),
                if m["hdr_enabled"] == true {
                    "on".to_owned()
                } else if m["hdr_supported"] == true {
                    "off".to_owned()
                } else {
                    "—".to_owned()
                },
                text(&m["mirror_of"]),
            ];
            if with_ddc {
                let d = &m["ddc"];
                let pct = |k: &str| {
                    d[k].as_u64()
                        .map_or_else(|| "—".to_owned(), seraphim_core::model::percent)
                };
                row.extend([
                    pct("brightness_pct"),
                    pct("contrast_pct"),
                    d["input"]
                        .as_u64()
                        .map_or_else(|| "—".to_owned(), |i| format!("0x{i:02X}")),
                ]);
            }
            row
        })
        .collect();
    let mut out = String::new();
    if v["event"] == "error" {
        let _ = writeln!(out, "error: {}", text(&v["message"]));
        return out;
    }
    if v["event"] == "displays" {
        out.push_str("Displays:\n");
    }
    out.push_str(&columns(&header, &rows));
    out
}

fn profiles(v: &Value) -> String {
    let rows: Vec<Vec<String>> = v["profiles"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|p| {
            vec![
                text(&p["name"]),
                text(&p["displays"]),
                text(&p["connected"]),
                text(&p["missing"]),
                text(&p["differences"]),
                if p["current"].as_bool() == Some(true) {
                    "yes".to_owned()
                } else {
                    String::new()
                },
            ]
        })
        .collect();
    let mut out = columns(
        &[
            "Profile",
            "Displays",
            "Connected",
            "Missing",
            "Differ",
            "Current",
        ],
        &rows,
    );
    for u in v["unreadable"].as_array().map_or(&[][..], Vec::as_slice) {
        let _ = writeln!(out, "not read: {}", text(u));
    }
    out
}

fn stage(v: &Value) -> String {
    let changes = v["changes"].as_array().map_or(&[][..], Vec::as_slice);
    let mut out = format!(
        "Profile {}: {} change(s), {} of its display(s) missing.\n",
        text(&v["profile"]),
        changes.len(),
        text(&v["missing"])
    );
    let value = |x: &Value| match x {
        Value::Object(o) if o.contains_key("refresh_hz") => format!(
            "{}×{} @ {} Hz",
            text(&x["width"]),
            text(&x["height"]),
            text(&x["refresh_hz"])
        ),
        Value::Object(o) if o.contains_key("x") => {
            format!("{}, {}", text(&x["x"]), text(&x["y"]))
        }
        other => text(other),
    };
    let rows: Vec<Vec<String>> = changes
        .iter()
        .map(|c| {
            vec![
                text(&c["number"]),
                text(&c["kind"]),
                value(&c["from"]),
                value(&c["to"]),
            ]
        })
        .collect();
    if !rows.is_empty() {
        out.push_str(&columns(&["#", "Change", "From", "To"], &rows));
    }
    out
}

fn edid(v: &Value) -> String {
    let mut out = format!("Display {} ({})\n", text(&v["number"]), text(&v["id"]));
    if let Some(d) = v["decoded"].as_object() {
        for (k, x) in d {
            let _ = writeln!(out, "  {k}: {}", flat(x));
        }
    }
    if let Some(hex) = v["hex"].as_str() {
        out.push_str("  hex:\n");
        for chunk in hex.as_bytes().chunks(32) {
            let line = String::from_utf8_lossy(chunk);
            let _ = writeln!(out, "    {line}");
        }
    }
    out
}
