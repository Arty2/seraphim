//! Patterns as files, in the `assets\patterns\` folder beside the app.
//!
//! An SVG for each pattern that is a picture (Black, Gray 50 %, White, Color Bars),
//! numbered in the order ← → goes through them (`01_black.svg`; only the number
//! counts, the rest of the name is free). They come in the release
//! zip (made by `tools/make-assets`); Seraphim draws from them, stretched to the screen,
//! so a pattern is switched by replacing its file (keep the number), and one with no file
//! shows black. Grid, Outline and Motion are drawn to the screen's exact pixels and stay
//! built in. Pure: tested here.

use crate::patterns::Pattern;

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

/// The shipped file name of a pattern kept as a file: its number, two digits, an
/// underscore and its name (`01_black.svg`); `None` for one drawn by Seraphim.
pub fn file_name(p: Pattern) -> Option<String> {
    let name = match p {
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
            assert!(svg.starts_with("<svg ") && svg.contains("preserveAspectRatio=\"none\""));
        }
        assert_eq!(
            file_name(Pattern::ColorBars).as_deref(),
            Some("04_color-bars.svg")
        );
        assert_eq!(file_name(Pattern::Black).as_deref(), Some("01_black.svg"));
        assert_eq!(
            file_name(Pattern::Gray50).as_deref(),
            Some("02_gray-50.svg")
        );
        // Drawn by Seraphim: no file.
        for p in [Pattern::Grid, Pattern::Outline, Pattern::Motion] {
            assert!(file_name(p).is_none());
        }
        // The shipped bars are the ones Seraphim measures against.
        let bars = std::fs::read_to_string(shipped("patterns").join("04_color-bars.svg")).unwrap();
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
    fn files_are_found_by_their_number() {
        let files: Vec<String> = [
            "03-snow.SVG",
            "03_white.svg",
            "05_grid.svg",
            "01_black.png",
            "02 gray.svg",
            "033.svg",
            "notes.txt",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        // Only the number counts; for two with one number the first by name; Grid isn't a
        // file pattern; a PNG and a three-digit number aren't taken.
        assert_eq!(
            files_by_pattern(&files),
            vec![
                (Pattern::White, "03-snow.SVG".to_owned()),
                (Pattern::Gray50, "02 gray.svg".to_owned()),
            ]
        );
        assert_eq!(pattern_of("3-white.svg"), None);
    }
}
