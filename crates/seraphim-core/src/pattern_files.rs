//! Patterns as files, in the `assets\patterns\` folder beside the app.
//!
//! An SVG for each pattern that is a picture (Grid, Color Bars, White, Black, Gray
//! 50 %), numbered in the order ← → goes through them (`01_grid.svg`; only the number
//! counts, the rest of the name is free). They come in the release zip (made by
//! `tools/make-assets`); Seraphim draws from them, stretched to the screen unless the file
//! asks to keep its shape ([`stretches`]), so a pattern is switched by replacing its file
//! (keep the number), and one with no file shows black. Sync (00) and the Checkerboard (06) are
//! drawn to the screen's exact pixels and stay built in. Pure: tested here.

use crate::patterns::Pattern;

/// The patterns kept as files.
pub const FILE_PATTERNS: [Pattern; 5] = [
    Pattern::Grid,
    Pattern::ColorBars,
    Pattern::White,
    Pattern::Black,
    Pattern::Gray50,
];

/// The pattern's number, which its file is named by (Sync's 0 and Noise's have no file).
pub fn number(p: Pattern) -> usize {
    usize::from(p.number())
}

/// Whether a pattern is drawn from a file: the shipped pictures, and your own.
pub fn is_file_pattern(p: Pattern) -> bool {
    FILE_PATTERNS.contains(&p) || matches!(p, Pattern::Extra(_))
}

/// Whether an SVG is stretched to the screen.
///
/// Yes, unless its root asks to keep its shape (`preserveAspectRatio` other than `none`,
/// as the Grid's `xMidYMid meet`): then it's drawn at its own shape in the middle.
pub fn stretches(svg: &[u8]) -> bool {
    let text = String::from_utf8_lossy(&svg[..svg.len().min(crate::filetype::HEAD_LEN)]);
    let Some(root) = text
        .find("<svg")
        .and_then(|i| text[i..].find('>').map(|j| &text[i..i + j]))
    else {
        return true;
    };
    let Some(at) = root.find("preserveAspectRatio") else {
        return true;
    };
    // The value, however it's spaced and quoted.
    let rest = root[at + "preserveAspectRatio".len()..]
        .trim_start()
        .strip_prefix('=')
        .map(str::trim_start);
    let value = rest.and_then(|r| {
        let quote = r.chars().next().filter(|q| *q == '"' || *q == '\'')?;
        r[1..].split(quote).next()
    });
    value.is_none_or(|v| v.trim() == "none")
}

/// The shipped file name of a pattern kept as a file: its number, two digits, an
/// underscore and its name (`01_grid.svg`); `None` for one drawn by Seraphim.
pub fn file_name(p: Pattern) -> Option<String> {
    let name = match p {
        Pattern::Grid => "grid",
        Pattern::ColorBars => "color-bars",
        Pattern::White => "white",
        Pattern::Black => "black",
        Pattern::Gray50 => "gray-50",
        _ => return None,
    };
    Some(format!("{:02}_{name}.svg", number(p)))
}

/// The pattern a file in the folder is for, by the number its name starts with
/// ([`crate::sounds::leading_number`]; any name after it), if that pattern is kept as a
/// file and the file is an SVG.
pub fn pattern_of(file_name: &str) -> Option<Pattern> {
    let n = crate::sounds::leading_number(file_name)?;
    if !file_name.to_ascii_lowercase().ends_with(".svg") {
        return None;
    }
    let p = Pattern::from_number(u8::try_from(n).ok()?)?;
    is_file_pattern(p).then_some(p)
}

/// The file each pattern is drawn from, from the folder's file names: the first (by
/// name) numbered for it; the shipped pictures first, then your own by number.
pub fn files_by_pattern(files: &[String]) -> Vec<(Pattern, String)> {
    let mut sorted: Vec<&String> = files.iter().collect();
    sorted.sort();
    let mut out: Vec<(Pattern, String)> = Vec::new();
    for f in sorted {
        if let Some(p) = pattern_of(f)
            && !out.iter().any(|(q, _)| *q == p)
        {
            out.push((p, f.clone()));
        }
    }
    out.sort_by_key(|(p, _)| p.number());
    out
}

/// The name your own pattern's file gives it: what follows its number, without the
/// extension, dashes and underscores as spaces (`07_test-card.svg` → `test card`).
pub fn display_name(file_name: &str) -> String {
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let bare = stem.get(2..).unwrap_or("");
    bare.trim_start_matches(['_', '-', ' '])
        .replace(['_', '-'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The repository's `assets` folder, which the release zip ships as it is.
    fn shipped(folder: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .join(folder)
    }

    #[test]
    fn every_file_pattern_has_a_numbered_name_and_a_shipped_picture() {
        for p in FILE_PATTERNS {
            let name = file_name(p).unwrap();
            assert_eq!(pattern_of(&name), Some(p), "{name}");
            let svg = std::fs::read_to_string(shipped("patterns").join(&name))
                .unwrap_or_else(|e| panic!("{name} shipped: {e}"));
            assert!(svg.starts_with("<svg "));
            // The grid keeps its shape; the colors and bars fill the screen.
            assert_eq!(stretches(svg.as_bytes()), p != Pattern::Grid, "{name}");
        }
        assert_eq!(file_name(Pattern::Grid).as_deref(), Some("01_grid.svg"));
        assert_eq!(
            file_name(Pattern::ColorBars).as_deref(),
            Some("02_color-bars.svg")
        );
        assert_eq!(file_name(Pattern::Black).as_deref(), Some("04_black.svg"));
        assert_eq!(
            file_name(Pattern::Gray50).as_deref(),
            Some("05_gray-50.svg")
        );
        assert_eq!(number(Pattern::Sync), 0, "Sync first, number 00");
        // Drawn by Seraphim: no file.
        for p in [Pattern::Checkerboard, Pattern::Sync] {
            assert!(file_name(p).is_none());
        }
        // The shipped bars are the ones Seraphim measures against.
        let bars = std::fs::read_to_string(shipped("patterns").join("02_color-bars.svg")).unwrap();
        assert_eq!(
            bars.matches("<rect").count(),
            crate::patterns::smpte_bars().len()
        );
        assert!(bars.contains("url(#ramp)") && bars.contains("#bfbfbf"));
    }

    #[test]
    fn the_shipped_sounds_are_the_first_buttons() {
        let mut files: Vec<String> = std::fs::read_dir(shipped("sounds"))
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        files.sort();
        assert_eq!(
            files,
            ["01_ding.wav", "02_bells.wav", "03_announcement.wav"]
        );
        let slots = crate::sounds::slots(&files);
        assert_eq!(slots[crate::sounds::DING].as_deref(), Some("01_ding.wav"));
        assert_eq!(slots[crate::sounds::BELLS].as_deref(), Some("02_bells.wav"));
        for f in &files {
            let w = std::fs::read(shipped("sounds").join(f)).unwrap();
            assert_eq!(&w[..4], b"RIFF", "{f}");
            assert!(!f.contains(' '), "{f}: no spaces");
        }
    }

    #[test]
    fn an_svg_fills_the_screen_unless_it_asks_to_keep_its_shape() {
        assert!(stretches(b"<svg viewBox=\"0 0 10 10\"><rect/></svg>"));
        assert!(stretches(b"<svg preserveAspectRatio = 'none'>"));
        assert!(!stretches(
            b"<?xml?>\n<svg preserveAspectRatio=\"xMidYMid meet\">"
        ));
        assert!(!stretches(
            b"<svg preserveAspectRatio = \"xMidYMid slice\" >"
        ));
        // Not on the root: not asked.
        assert!(stretches(
            b"<svg><image preserveAspectRatio=\"xMidYMid\"/></svg>"
        ));
    }

    #[test]
    fn your_own_patterns_come_after_the_checkerboard() {
        let files: Vec<String> = [
            "12_logo.svg",
            "07_test-card.svg",
            "07_other.svg",
            "06_x.svg",
            "02_bars.svg",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(
            files_by_pattern(&files),
            vec![
                (Pattern::ColorBars, "02_bars.svg".to_owned()),
                (Pattern::Extra(7), "07_other.svg".to_owned()),
                (Pattern::Extra(12), "12_logo.svg".to_owned()),
            ]
        );
        assert!(is_file_pattern(Pattern::Extra(7)) && !is_file_pattern(Pattern::Checkerboard));
        assert_eq!(display_name("07_test-card.svg"), "test card");
        assert_eq!(display_name("12.svg"), "");
    }

    #[test]
    fn files_are_found_by_their_number() {
        let files: Vec<String> = [
            "03-snow.SVG",
            "03_white.svg",
            "06_outline.svg",
            "00_sync.svg",
            "01_grid.png",
            "05 gray.svg",
            "033.svg",
            "notes.txt",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        // Only the number counts; for two with one number the first by name; Sync (00)
        // and the Checkerboard (06) aren't file patterns; a PNG and a three-digit number aren't
        // taken.
        assert_eq!(
            files_by_pattern(&files),
            vec![
                (Pattern::White, "03-snow.SVG".to_owned()),
                (Pattern::Gray50, "05 gray.svg".to_owned()),
            ]
        );
        assert_eq!(pattern_of("3-white.svg"), None);
    }
}
