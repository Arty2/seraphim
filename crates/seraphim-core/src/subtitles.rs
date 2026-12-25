//! A video's subtitles: which are shown, the files beside it, and the tracks inside it.
//! Pure: tested here.

use serde::{Deserialize, Serialize};

/// Subtitle files a video takes, by extension: text ones mpv reads by themselves.
pub const TYPES: &[&str] = &["srt", "ass", "ssa", "vtt"];

/// The most tracks a menu lists.
const TRACKS_MOST: usize = 64;
/// The longest track name kept, characters.
const NAME_CHARS: usize = 60;
/// Before a track's number, saved.
const TRACK: &str = "track:";

/// What's shown over a video.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Subtitles {
    #[default]
    Off,
    /// A track in the video, by its number (from 1).
    Track(u32),
    /// A file, its full path. Personal: never in Debug or logs.
    File(String),
}

impl std::fmt::Debug for Subtitles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Off => f.write_str("Off"),
            Self::Track(n) => write!(f, "Track({n})"),
            Self::File(_) => f.write_str("File(…)"),
        }
    }
}

/// As saved: empty, `track:2`, or a full path. What's none of these is `Off` (the files
/// can be edited by hand).
impl From<String> for Subtitles {
    fn from(s: String) -> Self {
        if let Some(n) = s.strip_prefix(TRACK) {
            return n
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .map_or(Self::Off, Self::Track);
        }
        if is_file(&s) {
            Self::File(s)
        } else {
            Self::Off
        }
    }
}

impl From<Subtitles> for String {
    fn from(s: Subtitles) -> Self {
        match s {
            Subtitles::Off => Self::new(),
            Subtitles::Track(n) => format!("{TRACK}{n}"),
            Subtitles::File(p) => p,
        }
    }
}

/// Whether `path` is a full path to a subtitle file, by its name: never a link, which mpv
/// would open too.
pub fn is_file(path: &str) -> bool {
    has_type(path) && std::path::Path::new(path).is_absolute()
}

/// Whether `name` ends as a subtitle file's does.
pub fn has_type(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| TYPES.iter().any(|t| t.eq_ignore_ascii_case(e)))
}

/// Of the files `names` in the folder of the video `video` (a file name), its subtitles:
/// `film.srt`, `film.el.srt`, but not `film2.srt`. In order.
pub fn beside(video: &str, names: impl IntoIterator<Item = String>) -> Vec<String> {
    let stem = video
        .rsplit_once('.')
        .map_or(video, |(s, _)| s)
        .to_lowercase();
    let mut found: Vec<String> = names
        .into_iter()
        .filter(|n| {
            has_type(n)
                && n.to_lowercase()
                    .strip_prefix(&stem)
                    .is_some_and(|rest| rest.starts_with('.'))
        })
        .collect();
    found.sort_by_cached_key(|n| n.to_lowercase());
    found
}

/// A subtitle track in a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InVideo {
    /// Its number, from 1.
    pub number: u32,
    /// Its title, or its language's code; empty when it has neither.
    pub name: String,
}

/// The subtitle tracks in mpv's answer to `track-list`; files added to it aren't in it.
pub fn in_video(line: &str) -> Vec<InVideo> {
    let answer: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
    let text = |t: &serde_json::Value, key: &str| {
        t.get(key)
            .and_then(serde_json::Value::as_str)
            .map(|s| s.chars().filter(|c| !c.is_control()).take(NAME_CHARS))
            .map(|s| s.collect::<String>().trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let Some(tracks) = answer.get("data").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    tracks
        .iter()
        .filter(|t| {
            t.get("type").and_then(serde_json::Value::as_str) == Some("sub")
                && t.get("external").and_then(serde_json::Value::as_bool) != Some(true)
        })
        .filter_map(|t| {
            let number = t.get("id").and_then(serde_json::Value::as_u64)?;
            Some(InVideo {
                number: u32::try_from(number).ok()?,
                name: match (text(t, "title"), text(t, "lang")) {
                    (Some(title), Some(lang)) => format!("{title} ({lang})"),
                    (title, lang) => title.or(lang).unwrap_or_default(),
                },
            })
        })
        .take(TRACKS_MOST)
        .collect()
}

/// What mpv is started with to show `s`.
pub fn mpv_arg(s: &Subtitles) -> String {
    match s {
        Subtitles::Off => "--sid=no".into(),
        Subtitles::Track(n) => format!("--sid={n}"),
        // Shown before any track in the video.
        Subtitles::File(p) => format!("--sub-file={p}"),
    }
}

/// The line that has a playing mpv show `s` instead.
pub fn mpv_line(s: &Subtitles) -> String {
    match s {
        Subtitles::Off => crate::video::mpv_set("sid", "no".into()),
        Subtitles::Track(n) => crate::video::mpv_set("sid", (*n).into()),
        Subtitles::File(p) => {
            crate::video::mpv_command(&["sub-add".into(), p.as_str().into(), "select".into()])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full path, on the system the tests run on.
    fn full(name: &str) -> String {
        let p = std::env::temp_dir().join(name);
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn saved_as_text_and_read_back() {
        for s in [
            Subtitles::Off,
            Subtitles::Track(2),
            Subtitles::File(full("film.el.srt")),
        ] {
            assert_eq!(Subtitles::from(String::from(s.clone())), s);
        }
        for bad in [
            "track:0",
            "track:x",
            "film.srt",
            "https://example.com/a.srt",
            &full("a.exe"),
        ] {
            assert_eq!(Subtitles::from(bad.to_owned()), Subtitles::Off, "{bad}");
        }
    }

    #[test]
    fn a_path_is_never_in_debug() {
        let s = format!("{:?}", Subtitles::File(full("secret.srt")));
        assert_eq!(s, "File(…)");
    }

    #[test]
    fn the_files_beside_a_video() {
        let names = [
            "Film.EN.srt",
            "film.srt",
            "film2.srt",
            "film.el.ass",
            "film.mp4",
            "other.srt",
            "film.srt.exe",
        ];
        assert_eq!(
            beside("film.mp4", names.map(str::to_owned)),
            ["film.el.ass", "Film.EN.srt", "film.srt"]
        );
    }

    #[test]
    fn the_tracks_in_a_video() {
        let line = r#"{"data":[{"id":1,"type":"video"},
            {"id":1,"type":"sub","title":"Greek","lang":"ell","external":false},
            {"id":2,"type":"sub","lang":"eng"},{"id":3,"type":"sub"},
            {"id":4,"type":"sub","title":"C:\\x.srt","external":true}],"error":"success"}"#;
        let found: Vec<(u32, String)> = in_video(line)
            .into_iter()
            .map(|t| (t.number, t.name))
            .collect();
        let of = |n, name: &str| (n, name.to_owned());
        assert_eq!(found, [of(1, "Greek (ell)"), of(2, "eng"), of(3, "")]);
        assert!(in_video("nonsense").is_empty());
    }

    #[test]
    fn mpv_shows_only_what_was_chosen() {
        assert_eq!(mpv_arg(&Subtitles::Off), "--sid=no");
        assert_eq!(mpv_arg(&Subtitles::Track(2)), "--sid=2");
        let file = Subtitles::File("/a/b.srt".into());
        assert_eq!(mpv_arg(&file), "--sub-file=/a/b.srt");
        assert!(mpv_line(&file).contains(r#"["sub-add","/a/b.srt","select"]"#));
        assert!(mpv_line(&Subtitles::Off).contains(r#""sid","no""#));
    }
}
