//! Patterns as files, in the `patterns\` folder beside the app.
//!
//! An SVG for each pattern that is a picture (Black, Gray 50 %, White, Color Bars),
//! numbered in the order ← → goes through them (`01 Black.svg`). Seraphim writes
//! the ones missing and draws from the files, stretched to the screen, so a pattern is
//! switched by replacing its file (keep the number). Grid, Outline and Motion are drawn
//! to the screen's exact pixels and stay built in. Pure: tested here.

use crate::patterns::{BarFill, Pattern, smpte_bars};

/// The patterns kept as files.
pub const FILE_PATTERNS: [Pattern; 4] = [
    Pattern::ColorBars,
    Pattern::White,
    Pattern::Black,
    Pattern::Gray50,
];

/// The pattern's number: its place in ← → order, from 1.
pub fn number(p: Pattern) -> usize {
    p.index() + 1
}

/// The default file name of a pattern kept as a file: its number, two digits, and its
/// name (`01 Black.svg`); `None` for one drawn by Seraphim.
pub fn file_name(p: Pattern) -> Option<String> {
    let name = match p {
        Pattern::ColorBars => "Color Bars",
        Pattern::White => "White",
        Pattern::Black => "Black",
        Pattern::Gray50 => "Gray 50",
        _ => return None,
    };
    Some(format!("{:02} {name}.svg", number(p)))
}

/// The pattern a file in the folder is for, by the number in front of its name (two
/// digits, a space; any name after it), if that pattern is kept as a file and the file
/// is an SVG.
pub fn pattern_of(file_name: &str) -> Option<Pattern> {
    let (num, rest) = file_name.split_at_checked(2)?;
    if !num.bytes().all(|b| b.is_ascii_digit())
        || !rest.starts_with(' ')
        || !file_name.to_ascii_lowercase().ends_with(".svg")
    {
        return None;
    }
    let n: usize = num.parse().ok()?;
    FILE_PATTERNS.into_iter().find(|p| number(*p) == n)
}

/// The file each pattern is drawn from, from the folder's file names: the first (by
/// name) numbered for it.
pub fn files_by_pattern(files: &[String]) -> Vec<(Pattern, String)> {
    let mut sorted: Vec<&String> = files.iter().collect();
    sorted.sort();
    FILE_PATTERNS
        .into_iter()
        .filter_map(|p| {
            let f = sorted.iter().find(|f| pattern_of(f) == Some(p))?;
            Some((p, (*f).clone()))
        })
        .collect()
}

/// The SVG Seraphim writes for a pattern kept as a file: the same picture it draws
/// itself, made to stretch to any screen (`preserveAspectRatio="none"`).
pub fn default_svg(p: Pattern) -> Option<String> {
    let body = match p {
        Pattern::ColorBars => bars_svg(),
        Pattern::White => solid([255, 255, 255]),
        Pattern::Black => solid([0, 0, 0]),
        Pattern::Gray50 => solid([128, 128, 128]),
        _ => return None,
    };
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {VIEW_W} {VIEW_H}\" \
         preserveAspectRatio=\"none\" shape-rendering=\"crispEdges\">\n{body}</svg>\n"
    ))
}

/// The files' drawing size: a 1080p screen's, so the numbers read as pixels there.
const VIEW_W: f64 = 1920.0;
const VIEW_H: f64 = 1080.0;

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn solid(rgb: [u8; 3]) -> String {
    format!(
        "  <rect width=\"{VIEW_W}\" height=\"{VIEW_H}\" fill=\"{}\"/>\n",
        hex(rgb)
    )
}

/// The SMPTE RP 219 bars ([`smpte_bars`]) as rectangles; the ramp as a gradient.
fn bars_svg() -> String {
    let mut out = String::from(
        "  <!-- SMPTE RP 219 HD colour bars, full-range RGB -->\n  <defs><linearGradient id=\"ramp\">\
         <stop offset=\"0\" stop-color=\"#000\"/><stop offset=\"1\" stop-color=\"#fff\"/>\
         </linearGradient></defs>\n",
    );
    let n = |v: f64| {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    for b in smpte_bars() {
        let fill = match b.fill {
            BarFill::Solid(rgb) => hex(rgb),
            BarFill::Ramp => "url(#ramp)".to_owned(),
        };
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{fill}\"/>\n",
            n(b.x * VIEW_W),
            n(b.y * VIEW_H),
            n(b.w * VIEW_W),
            n(b.h * VIEW_H),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_pattern_has_a_numbered_name_and_a_picture() {
        for p in FILE_PATTERNS {
            let name = file_name(p).unwrap();
            assert_eq!(pattern_of(&name), Some(p), "{name}");
            let svg = default_svg(p).unwrap();
            assert!(svg.starts_with("<svg ") && svg.contains("preserveAspectRatio=\"none\""));
        }
        assert_eq!(
            file_name(Pattern::ColorBars).as_deref(),
            Some("04 Color Bars.svg")
        );
        assert_eq!(file_name(Pattern::Black).as_deref(), Some("01 Black.svg"));
        assert_eq!(
            file_name(Pattern::Gray50).as_deref(),
            Some("02 Gray 50.svg")
        );
        // Drawn by Seraphim: no file.
        for p in [Pattern::Grid, Pattern::Outline, Pattern::Motion] {
            assert!(file_name(p).is_none() && default_svg(p).is_none());
        }
        let bars = default_svg(Pattern::ColorBars).unwrap();
        assert_eq!(bars.matches("<rect").count(), smpte_bars().len());
        assert!(bars.contains("url(#ramp)") && bars.contains("#bfbfbf"));
    }

    #[test]
    fn files_are_found_by_their_number() {
        let files: Vec<String> = [
            "03 Snow.SVG",
            "03 White.svg",
            "05 Grid.svg",
            "01 black.png",
            "notes.txt",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        // The first by name; Grid isn't a file pattern; a PNG isn't taken.
        assert_eq!(
            files_by_pattern(&files),
            vec![(Pattern::White, "03 Snow.SVG".to_owned())]
        );
        assert_eq!(pattern_of("3 White.svg"), None);
    }
}
