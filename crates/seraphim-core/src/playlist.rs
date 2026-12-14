//! Playlists on the soundboard: an M3U file (`.m3u`, `.m3u8`) on a button plays its
//! entries, files or streams, one after another.
//!
//! Its key (Ctrl+digit, or a click) starts it, and while it plays goes to the next entry;
//! Ctrl+Shift+digit goes back one (a stream: stops). A stream with nothing after it
//! starts again. Pure: tested here.
//!
//! An entry's `#EXTINF` length is kept, so the soundboard can show it before the entry
//! has played.

use std::path::Path;

/// Playlist files a button takes, by extension.
pub const PLAYLIST_TYPES: &[&str] = &["m3u", "m3u8"];

/// Whether `file_name` is a playlist, by its extension.
pub fn is_playlist(file_name: &str) -> bool {
    file_name
        .rsplit_once('.')
        .is_some_and(|(_, e)| PLAYLIST_TYPES.contains(&e.to_ascii_lowercase().as_str()))
}

/// One entry: a file's full path, or a stream's address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub location: String,
    /// Its title from the playlist (`#EXTINF`), if it has one.
    pub title: Option<String>,
    /// Its length in seconds from the playlist (`#EXTINF`), if it gives one (`-1`, a
    /// stream's or an unknown length, is none).
    pub seconds: Option<u32>,
}

impl Entry {
    /// A stream (an address like `https://…`), not a file.
    pub fn is_stream(&self) -> bool {
        scheme(&self.location).is_some()
    }

    /// What a button shows for it: its title, else its file name or address.
    pub fn label(&self) -> &str {
        if let Some(t) = &self.title {
            return t;
        }
        if self.is_stream() {
            return &self.location;
        }
        self.location
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&self.location)
    }
}

/// Why a playlist can't be played.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaylistError {
    /// Not a text file (a binary file named `.m3u`).
    #[error("not a text file")]
    NotText,
    /// Text, but no entries in it.
    #[error("no entries")]
    Empty,
}

/// The address scheme at the start of `s` (`https` in `https://…`), if it has one: two
/// letters or more, so a drive letter (`C:\…`) isn't taken for one.
fn scheme(s: &str) -> Option<&str> {
    let (head, _) = s.split_once("://")?;
    (head.len() >= 2
        && head
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)))
    .then_some(head)
}

/// The entries of an M3U playlist's bytes, files relative to `folder` (the playlist's
/// own) made full paths.
///
/// Reads plain and extended M3U: `#EXTINF:<seconds>,<title>` gives the next entry its
/// title, other `#` lines are skipped, `file:///` addresses become paths. UTF-8 (an
/// `.m3u8`, or a byte-order mark), else Windows' Western code page as older players
/// write it.
///
/// # Errors
///
/// [`PlaylistError::NotText`] for a binary file, [`PlaylistError::Empty`] for one with
/// no entries.
pub fn parse_m3u(bytes: &[u8], folder: &Path) -> Result<Vec<Entry>, PlaylistError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.contains(&0) {
        return Err(PlaylistError::NotText);
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.to_owned(),
        Err(_) => bytes.iter().map(|&b| cp1252(b)).collect(),
    };
    let mut out = Vec::new();
    let mut title = None;
    let mut seconds = None;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            let (length, name) = info.split_once(',').unwrap_or((info, ""));
            title = Some(name.trim().to_owned()).filter(|t| !t.is_empty());
            // The length may carry attributes after it (`123 tvg-id="…"`).
            seconds = length
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n > 0.0)
                .map(|n| n.round().min(f64::from(u32::MAX)) as u32);
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let location = match scheme(line) {
            Some(s) if s.eq_ignore_ascii_case("file") => file_url_path(&line[s.len() + 3..]),
            Some(_) => line.to_owned(),
            None if is_absolute(line) => line.to_owned(),
            None => folder.join(line).to_string_lossy().into_owned(),
        };
        out.push(Entry {
            location,
            title: title.take(),
            seconds: seconds.take(),
        });
    }
    if out.is_empty() {
        Err(PlaylistError::Empty)
    } else {
        Ok(out)
    }
}

/// Windows' Western code page (1252), as older players write playlists: Latin-1, but
/// with curly quotes, dashes, € and others in 0x80–0x9F.
fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

/// A full Windows path (`D:\…`, `\\server\…`), whatever system reads it.
fn is_absolute(s: &str) -> bool {
    let b = s.as_bytes();
    let drive =
        b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    drive || s.starts_with('\\') || Path::new(s).is_absolute()
}

/// A playlist written out again with every entry a full path or an address.
///
/// For a copy kept elsewhere than the original (the sounds folder), where entries
/// relative to the original's folder would be lost. UTF-8 with a byte-order mark, read as such by
/// [`parse_m3u`] whatever its extension.
pub fn written(entries: &[Entry]) -> String {
    let mut out = String::from("\u{feff}#EXTM3U\r\n");
    for e in entries {
        if e.title.is_some() || e.seconds.is_some() {
            let length = e.seconds.map_or_else(|| "-1".to_owned(), |s| s.to_string());
            let title = e.title.as_deref().unwrap_or_default();
            out.push_str(&format!("#EXTINF:{length},{title}\r\n"));
        }
        out.push_str(&e.location);
        out.push_str("\r\n");
    }
    out
}

/// The path a `file://` address names, from what follows `file://`: `/C:/x.mp3` (a
/// local path), `localhost/C:/x.mp3` (the same) or `server/share/x.mp3` (a network
/// path, `\\server\share\x.mp3`).
fn file_url_path(rest: &str) -> String {
    let rest = percent_decoded(rest).replace('/', "\\");
    if let Some(local) = rest.strip_prefix('\\') {
        return local.trim_start_matches('\\').to_owned();
    }
    match rest.split_once('\\') {
        Some((host, path)) if host.eq_ignore_ascii_case("localhost") => path.to_owned(),
        _ => format!("\\\\{rest}"),
    }
}

/// `%20` and the like in a `file:///` address, decoded.
fn percent_decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (
                b.get(i + 1).and_then(|c| hex(*c)),
                b.get(i + 2).and_then(|c| hex(*c)),
            )
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a button's key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Play this entry (a single file: entry 0) from its start.
    Play(usize),
    /// Fade out what plays.
    Stop,
}

/// What pressing a button does: Ctrl+digit or a click (`back` false), Ctrl+Shift+digit
/// (`back` true).
///
/// `entries` is the button's playlist (one entry for a single sound file, `playlist`
/// false); `at` the entry playing, or last played; `playing` whether the button's sound
/// plays now.
///
/// - A single file: forward plays it from the start; back stops it.
/// - A playlist, forward: starts at `at` when nothing plays, else the next entry (after
///   the last, the first; a stream with nothing after it starts again).
/// - A playlist, back: a stream stops; a file goes to the entry before.
pub fn press(entries: &[Entry], playlist: bool, at: usize, playing: bool, back: bool) -> Press {
    let n = entries.len();
    if n == 0 {
        return Press::Stop;
    }
    let at = at.min(n - 1);
    if !playlist {
        return if back { Press::Stop } else { Press::Play(0) };
    }
    let stream = entries[at].is_stream();
    match (back, playing) {
        (false, false) => Press::Play(at),
        (false, true) => Press::Play((at + 1) % n),
        (true, _) if stream => Press::Stop,
        (true, false) => Press::Play(at),
        (true, true) => Press::Play((at + n - 1) % n),
    }
}

/// How a soundboard button was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Ctrl+digit.
    Key,
    /// Ctrl+Shift+digit.
    KeyBack,
    /// A click (reported once no second click followed, for a playlist).
    Click,
    /// A double-click.
    DoubleClick,
}

/// What a press does, by how it came ([`press`] for the keys).
///
/// A click on a playing playlist stops it and a double-click goes to the next entry; on a
/// stopped one, either starts it. A single file plays from its start on any click.
pub fn press_by(entries: &[Entry], playlist: bool, at: usize, playing: bool, how: How) -> Press {
    match how {
        How::Key => press(entries, playlist, at, playing, false),
        How::KeyBack => press(entries, playlist, at, playing, true),
        How::Click if playlist && playing && !entries.is_empty() => Press::Stop,
        How::Click | How::DoubleClick => press(entries, playlist, at, playing, false),
    }
}

/// What follows when entry `at` of a playlist ends by itself: the next entry, or `None`
/// after the last (the playlist stops there).
pub fn after_end(entries: &[Entry], at: usize) -> Option<usize> {
    (at + 1 < entries.len()).then_some(at + 1)
}

/// The tracks before and after entry `at` of `n`, as a player's Back and Next go: none
/// past either end, unless `wrap` (a playlist looping all of it) goes round. A single
/// track has neither.
pub fn neighbours(n: usize, at: usize, wrap: bool) -> (Option<usize>, Option<usize>) {
    if n < 2 {
        return (None, None);
    }
    let at = at.min(n - 1);
    let before = match at {
        0 if wrap => Some(n - 1),
        0 => None,
        _ => Some(at - 1),
    };
    let after = match at + 1 {
        k if k < n => Some(k),
        _ if wrap => Some(0),
        _ => None,
    };
    (before, after)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> &'static Path {
        Path::new(r"C:\Seraphim\assets\sounds")
    }

    #[test]
    fn extended_m3u_with_files_streams_and_titles() {
        let text = "\u{feff}#EXTM3U\r\n#EXTINF:123,Overture\r\nmusic\\01 overture.mp3\r\n\r\n# a note\r\nhttps://radio.example.com/live\r\n#EXTINF:-1,\r\nD:\\Show\\walk-in.flac\r\nfile:///E:/Cues/bow%20music.wav\r\n";
        let e = parse_m3u(text.as_bytes(), folder()).unwrap();
        assert_eq!(e.len(), 4);
        assert_eq!(
            Path::new(&e[0].location),
            folder().join("music\\01 overture.mp3")
        );
        assert_eq!(e[0].label(), "Overture");
        assert_eq!(e[0].seconds, Some(123));
        assert_eq!(e[2].seconds, None, "-1 is no length");
        assert!(e[1].is_stream() && !e[0].is_stream());
        assert_eq!(e[1].label(), "https://radio.example.com/live");
        assert_eq!(e[2].location, "D:\\Show\\walk-in.flac");
        assert_eq!(e[2].title, None, "an empty title is none");
        assert_eq!(e[2].label(), "walk-in.flac");
        assert_eq!(e[3].location, "E:\\Cues\\bow music.wav");
        assert!(!e[3].is_stream(), "a file address is a file");
        // Written out again, read back the same from anywhere.
        let again = parse_m3u(written(&e).as_bytes(), Path::new(r"X:\\elsewhere")).unwrap();
        assert_eq!(again, e);
    }

    #[test]
    fn malformed_playlists_are_told_apart() {
        assert_eq!(parse_m3u(b"", folder()), Err(PlaylistError::Empty));
        assert_eq!(
            parse_m3u(b"#EXTM3U\n# only notes\n", folder()),
            Err(PlaylistError::Empty)
        );
        assert_eq!(
            parse_m3u(b"ID3\x03\x00\x00binary", folder()),
            Err(PlaylistError::NotText)
        );
        // Older players' Western code page: read, not refused, its 0x80–0x9F too.
        let e = parse_m3u(b"caf\xe9.mp3\nDon\x92t \x96 stop.mp3\n", folder()).unwrap();
        assert!(e[0].location.ends_with("café.mp3"));
        assert!(
            e[1].location.ends_with("Don’t – stop.mp3"),
            "{}",
            e[1].location
        );
        // File addresses: local, localhost and a network share.
        let e = parse_m3u(
            b"file:///C:/x.mp3\nfile://localhost/D:/y.mp3\nfile://nas/cues/intro.mp3\n",
            folder(),
        )
        .unwrap();
        assert_eq!(e[0].location, "C:\\x.mp3");
        assert_eq!(e[1].location, "D:\\y.mp3");
        assert_eq!(e[2].location, "\\\\nas\\cues\\intro.mp3");
        assert!(is_playlist("05_walk-in.M3U8") && !is_playlist("05_walk-in.mp3"));
    }

    #[test]
    fn keys_go_forward_back_and_stop() {
        let files: Vec<Entry> = ["a.mp3", "b.mp3", "c.mp3"]
            .iter()
            .map(|l| Entry {
                location: (*l).into(),
                title: None,
                seconds: None,
            })
            .collect();
        // A single file: play from the start; back stops.
        assert_eq!(press(&files[..1], false, 0, true, false), Press::Play(0));
        assert_eq!(press(&files[..1], false, 0, true, true), Press::Stop);
        // A playlist: starts where it was, then next, wrapping; back goes before.
        assert_eq!(press(&files, true, 1, false, false), Press::Play(1));
        assert_eq!(press(&files, true, 1, true, false), Press::Play(2));
        assert_eq!(press(&files, true, 2, true, false), Press::Play(0));
        assert_eq!(press(&files, true, 0, true, true), Press::Play(2));
        assert_eq!(after_end(&files, 1), Some(2));
        assert_eq!(after_end(&files, 2), None);
        // Streams: next stream, or the same one again; back stops.
        let streams: Vec<Entry> = ["https://a.example/live", "http://b.example/live"]
            .iter()
            .map(|l| Entry {
                location: (*l).into(),
                title: None,
                seconds: None,
            })
            .collect();
        assert_eq!(press(&streams, true, 0, true, false), Press::Play(1));
        assert_eq!(press(&streams[..1], true, 0, true, false), Press::Play(0));
        assert_eq!(press(&streams, true, 0, true, true), Press::Stop);
        assert_eq!(press(&[], true, 0, false, false), Press::Stop);
    }

    #[test]
    fn neighbours_stop_at_the_ends_unless_the_list_wraps() {
        assert_eq!(neighbours(1, 0, true), (None, None), "a single track");
        assert_eq!(neighbours(3, 0, false), (None, Some(1)));
        assert_eq!(neighbours(3, 1, false), (Some(0), Some(2)));
        assert_eq!(neighbours(3, 2, false), (Some(1), None));
        assert_eq!(neighbours(3, 2, true), (Some(1), Some(0)));
        assert_eq!(neighbours(3, 0, true), (Some(2), Some(1)));
        assert_eq!(
            neighbours(2, 9, false),
            (Some(0), None),
            "past the end: the last"
        );
    }

    #[test]
    fn a_click_stops_a_playlist_and_a_double_click_goes_on() {
        let files: Vec<Entry> = ["a.mp3", "b.mp3", "c.mp3"]
            .iter()
            .map(|f| Entry {
                location: (*f).to_owned(),
                title: None,
                seconds: None,
            })
            .collect();
        // Stopped: a click or a double-click starts where it was.
        assert_eq!(press_by(&files, true, 1, false, How::Click), Press::Play(1));
        assert_eq!(
            press_by(&files, true, 1, false, How::DoubleClick),
            Press::Play(1)
        );
        // Playing: a click stops, a double-click goes to the next (round to the first).
        assert_eq!(press_by(&files, true, 1, true, How::Click), Press::Stop);
        assert_eq!(
            press_by(&files, true, 2, true, How::DoubleClick),
            Press::Play(0)
        );
        // The keys are as they were.
        assert_eq!(press_by(&files, true, 1, true, How::Key), Press::Play(2));
        assert_eq!(
            press_by(&files, true, 1, true, How::KeyBack),
            Press::Play(0)
        );
        // A single file plays again from its start on a click.
        assert_eq!(
            press_by(&files[..1], false, 0, true, How::Click),
            Press::Play(0)
        );
    }
}
