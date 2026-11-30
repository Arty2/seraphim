//! Patterns as files, in the `patterns\` folder beside the app.
//!
//! An SVG for each pattern that is a picture (the colour bars, the plain colours, the
//! gradients), numbered in the order ← → goes through them (`01 Colour Bars.svg`).
//! Seraphim writes the ones missing
//! and draws from the files, stretched to the screen, so a pattern is switched by
//! replacing its file (keep the number). Grid, Outline, Motion and Blend Check are drawn
//! to the screen's exact pixels and stay built in. Pure: tested here.

use crate::patterns::{BARS, Pattern};

/// The patterns kept as files.
pub const FILE_PATTERNS: [Pattern; 8] = [
    Pattern::ColourBars,
    Pattern::White,
    Pattern::Red,
    Pattern::Green,
    Pattern::Blue,
    Pattern::Grey50,
    Pattern::Gradient,
    Pattern::GradientV,
];

/// The pattern's number: its place in ← → order, from 1.
pub fn number(p: Pattern) -> usize {
    p.index() + 1
}

/// The default file name of a pattern kept as a file: its number, two digits, and its
/// name (`01 Colour Bars.svg`); `None` for one drawn by Seraphim.
pub fn file_name(p: Pattern) -> Option<String> {
    let name = match p {
        Pattern::ColourBars => "Colour Bars",
        Pattern::White => "White",
        Pattern::Red => "Red",
        Pattern::Green => "Green",
        Pattern::Blue => "Blue",
        Pattern::Grey50 => "Grey 50",
        Pattern::Gradient => "Gradient",
        Pattern::GradientV => "Gradient Vertical",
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

/// The SVG Seraphim writes for a pattern kept as a file: the same picture it drew
/// itself, made to stretch to any screen (`preserveAspectRatio="none"`).
pub fn default_svg(p: Pattern) -> Option<String> {
    let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
    let body = match p {
        Pattern::ColourBars => BARS
            .iter()
            .enumerate()
            .map(|(i, c)| {
                format!(
                    "  <rect x=\"{i}\" y=\"0\" width=\"1\" height=\"1\" fill=\"{}\"/>\n",
                    hex(*c)
                )
            })
            .collect::<String>(),
        Pattern::White => solid([255, 255, 255]),
        Pattern::Red => solid([255, 0, 0]),
        Pattern::Green => solid([0, 255, 0]),
        Pattern::Blue => solid([0, 0, 255]),
        Pattern::Grey50 => solid([128, 128, 128]),
        Pattern::Gradient => gradient("1", "0"),
        Pattern::GradientV => gradient("0", "1"),
        _ => return None,
    };
    let width = if p == Pattern::ColourBars {
        BARS.len()
    } else {
        1
    };
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} 1\" \
         preserveAspectRatio=\"none\" shape-rendering=\"crispEdges\">\n{body}</svg>\n"
    ))
}

fn solid([r, g, b]: [u8; 3]) -> String {
    format!("  <rect width=\"1\" height=\"1\" fill=\"#{r:02x}{g:02x}{b:02x}\"/>\n")
}

/// Black to white, along x (`x2` = 1) or y (`y2` = 1).
fn gradient(x2: &str, y2: &str) -> String {
    format!(
        "  <defs><linearGradient id=\"g\" x2=\"{x2}\" y2=\"{y2}\">\
         <stop offset=\"0\" stop-color=\"#000\"/><stop offset=\"1\" stop-color=\"#fff\"/>\
         </linearGradient></defs>\n  <rect width=\"1\" height=\"1\" fill=\"url(#g)\"/>\n"
    )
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
            file_name(Pattern::ColourBars).as_deref(),
            Some("01 Colour Bars.svg")
        );
        assert_eq!(
            file_name(Pattern::GradientV).as_deref(),
            Some("08 Gradient Vertical.svg")
        );
        // Drawn by Seraphim: no file.
        for p in [
            Pattern::Grid,
            Pattern::Outline,
            Pattern::Motion,
            Pattern::BlendCheck,
            Pattern::Image,
        ] {
            assert!(file_name(p).is_none() && default_svg(p).is_none());
        }
        assert_eq!(
            default_svg(Pattern::ColourBars)
                .unwrap()
                .matches("<rect")
                .count(),
            BARS.len()
        );
    }

    #[test]
    fn files_are_found_by_their_number() {
        let files: Vec<String> = [
            "02 Snow.SVG",
            "02 White.svg",
            "09 Grid.svg",
            "01 bars.png",
            "notes.txt",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        // The first by name; Grid isn't a file pattern; a PNG isn't taken.
        assert_eq!(
            files_by_pattern(&files),
            vec![(Pattern::White, "02 Snow.SVG".to_owned())]
        );
        assert_eq!(pattern_of("2 White.svg"), None);
    }
}
