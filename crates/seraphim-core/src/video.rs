//! Video as a screen's media: which files are videos, where the picture goes on the
//! screen, and what the players are told.
//!
//! Seraphim decodes no video itself. `seraphim-win::video` plays it with mpv when it's
//! installed (it plays nearly everything), and otherwise with the player built into
//! Windows (Media Foundation: MP4/H.264 everywhere, more with the Store's codec
//! extensions). Pure: the sums and the words for mpv are tested here.

use crate::model::IRect;
use crate::settings::{ImageFit, MediaFlip};

/// Video files the media takes, by extension: what mpv or Windows can play.
pub const VIDEO_TYPES: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "ts", "m2ts", "ogv",
];

/// Where Seraphim looks for `mpv.exe`, in order (it installs nothing).
///
/// Beside `seraphim.exe`; in an `mpv` folder beside it; in any folder named `mpv…` next to
/// Seraphim's own folder (portable downloads unpacked side by side, such as
/// `mpv-x86_64-20251018-git`), at its root, where mpv's portable builds put it; then every
/// folder on PATH.
///
/// `exe_dir` is Seraphim's folder, `siblings` the folder names next to it (in its parent),
/// `path` the PATH entries.
pub fn mpv_candidates(
    exe_dir: Option<&std::path::Path>,
    siblings: &[String],
    path: &[std::path::PathBuf],
) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Some(exe_dir) = exe_dir {
        out.push(exe_dir.join("mpv.exe"));
        out.push(exe_dir.join("mpv").join("mpv.exe"));
    }
    if let Some(parent) = exe_dir.and_then(std::path::Path::parent) {
        let mut named: Vec<&String> = siblings
            .iter()
            .filter(|n| n.to_ascii_lowercase().starts_with("mpv"))
            .collect();
        // A plain `mpv` first; builds for newer processors only (`x86_64-v3`, which crash
        // on older ones) last; otherwise the newest-looking (dates sort last).
        named.sort_by_key(|n| {
            (
                !n.eq_ignore_ascii_case("mpv"),
                n.to_ascii_lowercase().contains("-v3"),
                std::cmp::Reverse((*n).clone()),
            )
        });
        for n in named {
            out.push(parent.join(n).join("mpv.exe"));
        }
    }
    out.extend(path.iter().map(|d| d.join("mpv.exe")));
    out
}

/// Whether videos play with mpv: when it's found, unless Windows' player is chosen.
pub fn uses_mpv(choice: crate::settings::VideoPlayer, mpv_found: bool) -> bool {
    mpv_found && choice != crate::settings::VideoPlayer::Windows
}

/// Where mpv was found, as Settings says it (the full path is shown beside, never in
/// Debug).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MpvPlace {
    /// `mpv.exe` beside `seraphim.exe`, or in an `mpv` folder there.
    Beside,
    /// In a folder next to Seraphim's own (its name, like `mpv-x86_64-20251018-git`).
    Folder(String),
    /// On PATH (installed, e.g. with Scoop or winget).
    Path,
}

/// Where `found` (from [`mpv_candidates`]) is, for Seraphim in `exe_dir`.
pub fn mpv_place(found: &std::path::Path, exe_dir: Option<&std::path::Path>) -> MpvPlace {
    let folder = found.parent();
    match exe_dir {
        Some(d) if folder == Some(d) || folder == Some(&d.join("mpv")) => MpvPlace::Beside,
        Some(d) if folder.and_then(std::path::Path::parent) == d.parent() => folder
            .and_then(|f| f.file_name())
            .map_or(MpvPlace::Path, |n| {
                MpvPlace::Folder(n.to_string_lossy().into_owned())
            }),
        _ => MpvPlace::Path,
    }
}

/// A seek from the pattern window's ← →, seconds.
pub const SEEK_STEP: f64 = 5.0;
/// With Shift held, seconds.
pub const SEEK_STEP_BIG: f64 = 30.0;

/// The scale factors a video takes: what the % field allows
/// ([`crate::settings::IMAGE_SCALE`]), as factors; anything outside is brought inside.
pub fn clamp_scale(scale: f64) -> f64 {
    let pct = crate::settings::IMAGE_SCALE;
    scale.clamp(
        f64::from(*pct.start()) / 100.0,
        f64::from(*pct.end()) / 100.0,
    )
}

/// Whether `name` (a file name or path) is a video, by its extension.
pub fn is_video(name: &str) -> bool {
    is_stream(name)
        || name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| VIDEO_TYPES.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Where a camera's picture comes from, for mpv: `av://dshow:video=<its name>`.
const CAMERA_PREFIX: &str = "av://dshow:video=";

/// What a device shares, as a media's source: `device:<its key>`
/// ([`crate::remote::devices::Device::key`]).
const DEVICE_PREFIX: &str = "device:";

/// Whether `name` is a stream rather than a file: a web link (played by mpv through
/// yt-dlp, as YouTube's), a camera ([`camera_source`]) or a device that shares
/// ([`device_source`]). Only mpv plays them.
pub fn is_stream(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("av://")
        || lower.starts_with(DEVICE_PREFIX)
}

/// The source of what the device with `key` shares.
pub fn device_source(key: &str) -> String {
    format!("{DEVICE_PREFIX}{key}")
}

/// The key of the device whose camera or screen a source is; `None` for anything else.
pub fn device_of(source: &str) -> Option<&str> {
    source.strip_prefix(DEVICE_PREFIX)
}

/// Whether a source is live pictures: a camera, or what a device shares. There's nothing to
/// pause, loop or seek in it; it can only freeze.
pub fn is_live(source: &str) -> bool {
    camera_of(source).is_some() || device_of(source).is_some()
}

/// The source mpv opens for the camera named `device`.
pub fn camera_source(device: &str) -> String {
    format!("{CAMERA_PREFIX}{device}")
}

/// The camera a source is, by its name; `None` for anything else.
pub fn camera_of(source: &str) -> Option<&str> {
    source.strip_prefix(CAMERA_PREFIX)
}

/// The camera `query` names, among `names` (the cameras Windows has).
///
/// The same name, the same but for upper and lower case, or the only one with `query` in
/// its name (`usb` finds "USB Camera"). No name (or a blank one): the only camera there is.
///
/// # Errors
///
/// Why none was picked: no camera, none matching, or several matching (named).
pub fn find_camera<'a>(names: &'a [String], query: Option<&str>) -> Result<&'a str, String> {
    let query = query.map_or("", str::trim);
    match names {
        [] => return Err("no camera found".into()),
        [only] if query.is_empty() => return Ok(only),
        _ if query.is_empty() => {
            return Err(format!("several cameras, name one: {}", names.join(", ")));
        }
        _ => {}
    }
    if let Some(n) = names.iter().find(|n| *n == query) {
        return Ok(n);
    }
    let lower = query.to_lowercase();
    if let Some(n) = names.iter().find(|n| n.to_lowercase() == lower) {
        return Ok(n);
    }
    let found: Vec<&String> = names
        .iter()
        .filter(|n| n.to_lowercase().contains(&lower))
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(format!(
            "no camera named {query} (cameras: {})",
            names.join(", ")
        )),
        several => Err(format!(
            "{query} matches several cameras: {}",
            several
                .iter()
                .map(|n| n.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// A web link as typed or pasted, if it is one: trimmed, `http(s)://` and a host.
///
/// Not one with a user name before its host (`https://youtube.com@evil.example`) or a
/// backslash: what they go to isn't what they seem to, and players and browsers can
/// read them differently. Nor one with `|`, which separates the Media places where
/// they're kept.
pub fn parse_link(text: &str) -> Option<String> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    (host.contains('.')
        && !host.contains('@')
        && !t.contains(['\\', '|'])
        && !t.contains(char::is_whitespace))
    .then(|| t.to_owned())
}

/// Where a `vw`×`vh` video goes on a `w`×`h` screen, from the screen's corner.
///
/// Fitted, covering or stretched, then scaled by `scale` about the centre. It can be bigger than
/// the screen (Cover, or scaled up); the window crops it. Tile has no meaning for a
/// video and fits.
pub fn video_rect(vw: u32, vh: u32, w: u32, h: u32, fit: ImageFit, scale: f64) -> IRect {
    let scale = clamp_scale(scale);
    let (vw, vh) = (f64::from(vw.max(1)), f64::from(vh.max(1)));
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let (dw, dh) = match fit {
        ImageFit::Stretch => (w, h),
        ImageFit::Fit | ImageFit::Tile | ImageFit::Cover => {
            let k = if fit == ImageFit::Cover {
                (w / vw).max(h / vh)
            } else {
                (w / vw).min(h / vh)
            };
            (vw * k, vh * k)
        }
    };
    let (dw, dh) = (dw * scale, dh * scale);
    IRect::new(
        ((w - dw) / 2.0).round() as i32,
        ((h - dh) / 2.0).round() as i32,
        dw.round().max(1.0) as i32,
        dh.round().max(1.0) as i32,
    )
}

/// [`video_rect`] moved `offset` screen pixels (right, down) from the centre.
pub fn video_rect_at(
    vw: u32,
    vh: u32,
    w: u32,
    h: u32,
    fit: ImageFit,
    scale: f64,
    offset: (i32, i32),
) -> IRect {
    let r = video_rect(vw, vh, w, h, fit, scale);
    IRect::new(r.x + offset.0, r.y + offset.1, r.w, r.h)
}

/// The playing position after a seek of `delta` seconds from `pos`, kept inside the
/// video (`duration`, when known).
pub fn seek_target(pos: f64, delta: f64, duration: Option<f64>) -> f64 {
    let to = (pos + delta).max(0.0);
    match duration {
        Some(d) if d > 0.0 => to.min(d),
        _ => to,
    }
}

/// mpv's settings for a fit and scale, as (property, value): what `--name=value` sets
/// at the start and `set_property` changes later.
pub fn mpv_fit(fit: ImageFit, scale: f64) -> [(&'static str, serde_json::Value); 3] {
    let (keep, panscan) = match fit {
        ImageFit::Stretch => (false, 0.0),
        ImageFit::Cover => (true, 1.0),
        ImageFit::Fit | ImageFit::Tile => (true, 0.0),
    };
    // mpv's zoom is a power of two.
    let zoom = clamp_scale(scale).log2();
    [
        ("keepaspect", keep.into()),
        ("panscan", panscan.into()),
        ("video-zoom", zoom.into()),
    ]
}

/// How mpv starts playing a video: its fit and size, looping, sound, and whether it
/// waits paused.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MpvStart {
    pub fit: ImageFit,
    /// 1.0 as fitted.
    pub scale: f64,
    pub looping: bool,
    pub muted: bool,
    pub paused: bool,
    /// Percent of the video's own level, up to [`VOLUME_MAX`].
    pub volume_pct: u32,
    /// Turned clockwise, degrees, any angle.
    pub rotation_deg: u32,
    /// Mirrored (before it's turned).
    pub flip: MediaFlip,
    /// A camera asked for this size, pixels; `None` for its own.
    pub camera_size: Option<(u32, u32)>,
}

/// mpv's video filter that mirrors as `flip` says; empty for none. Filters come before
/// mpv's own turn, so the picture is mirrored, then turned, as a still one is.
pub fn mpv_flip(flip: MediaFlip) -> &'static str {
    match flip {
        MediaFlip::None => "",
        MediaFlip::Horizontal => "hflip",
        MediaFlip::Vertical => "vflip",
    }
}

/// What mpv is started with to draw inside window `wid`, answering on `pipe`.
///
/// No window of its own, no on-screen display or keys, the pointer hidden, the last
/// frame kept at the end, and the user's own mpv settings left out so it behaves the
/// same everywhere.
pub fn mpv_args(wid: isize, pipe: &str, start: &MpvStart) -> Vec<String> {
    let MpvStart {
        fit,
        scale,
        looping,
        muted,
        paused,
        volume_pct,
        rotation_deg,
        flip,
        camera_size,
    } = *start;
    let yes = |b: bool| if b { "yes" } else { "no" };
    let mut args = vec![
        "--no-config".to_owned(),
        format!("--wid={wid}"),
        format!("--input-ipc-server={pipe}"),
        "--terminal=no".to_owned(),
        "--idle=no".to_owned(),
        "--force-window=yes".to_owned(),
        "--keep-open=yes".to_owned(),
        // Nothing of mpv's own over the picture, and nothing it reacts to: Seraphim has
        // the controls (play, pause, stop, seek, volume). Its controls bar off, no
        // scripts of the user's, no on-screen text or bars, no keys (so its stats and
        // console can't open), mouse or media keys. Only options every mpv in use
        // knows: one it doesn't stops it from starting.
        "--osc=no".to_owned(),
        "--load-scripts=no".to_owned(),
        "--osd-level=0".to_owned(),
        "--osd-bar=no".to_owned(),
        "--osd-on-seek=no".to_owned(),
        "--input-default-bindings=no".to_owned(),
        "--input-vo-keyboard=no".to_owned(),
        "--input-cursor=no".to_owned(),
        "--input-media-keys=no".to_owned(),
        "--cursor-autohide=always".to_owned(),
        "--hwdec=auto-safe".to_owned(),
        // Subtitles are the ones chosen, not any it finds.
        "--sub-auto=no".to_owned(),
        format!("--loop-file={}", if looping { "inf" } else { "no" }),
        format!("--mute={}", yes(muted)),
        format!("--pause={}", yes(paused)),
        format!("--volume-max={}", VOLUME_MAX),
        format!("--volume={}", volume_pct.min(VOLUME_MAX)),
        format!("--video-rotate={}", rotation_deg % 360),
    ];
    if flip != MediaFlip::None {
        args.push(format!("--vf={}", mpv_flip(flip)));
    }
    if let Some((w, h)) = camera_size {
        args.push(format!("--demuxer-lavf-o=video_size={w}x{h}"));
    }
    for (name, value) in mpv_fit(fit, scale) {
        let v = match value {
            serde_json::Value::Bool(b) => yes(b).to_owned(),
            v => v.to_string(),
        };
        args.push(format!("--{name}={v}"));
    }
    args
}

/// What mpv plays, and how, when it's fed a film as it's made ([`crate::remote::share`]):
/// its standard input, with nothing kept that would make it late. After [`mpv_args`].
pub fn mpv_fed_args() -> [&'static str; 6] {
    [
        "--cache=no",
        // Out of pictures, the last one stays, and nothing waits for more than the next.
        "--cache-pause=no",
        "--demuxer-readahead-secs=0",
        "--ytdl=no",
        "--",
        "-",
    ]
}

/// What yt-dlp is started with to download into the folder `dir`; `--` and the link follow.
///
/// The folder is in the file name's template, not given with `-P`: yt-dlp reads a
/// `yt-dlp.conf` it finds in the `-P` folder, and one can run any command (`--exec`).
/// It reads the current folder's too, so start it in its own.
pub fn download_args(dir: &std::path::Path) -> Vec<String> {
    // In a template a percent sign is written twice.
    let dir = dir.to_string_lossy().replace('%', "%%");
    let template = std::path::Path::new(&dir).join("%(title).80B.%(ext)s");
    [
        "--no-playlist",
        "--no-progress",
        "--quiet",
        "--no-warnings",
        "--no-simulate",
        "--windows-filenames",
        // The printed path in UTF-8 (read as such), not the console's code page, so a
        // title outside it still names the file that was made.
        "--encoding",
        "utf-8",
        "--print",
        "after_move:filepath",
        "-o",
    ]
    .map(str::to_owned)
    .into_iter()
    .chain([template.to_string_lossy().into_owned()])
    .collect()
}

/// The loudest a video plays, percent of its own level: mpv's `--volume-max` (its own
/// limit too), the top of Settings' video volume.
pub const VOLUME_MAX: u32 = 200;

/// A volume fade's level `elapsed_ms` into a fade of `over_ms` from `from` to `to`
/// (percent), eased in and out as the system volume's fades are.
pub fn volume_at(from: u32, to: u32, elapsed_ms: u32, over_ms: u32) -> u32 {
    if over_ms == 0 || elapsed_ms >= over_ms {
        return to;
    }
    let t = elapsed_ms as f64 / over_ms as f64;
    let eased = t * t * (3.0 - 2.0 * t);
    (f64::from(from) + (f64::from(to) - f64::from(from)) * eased).round() as u32
}

/// One line for mpv's control pipe: a command and its arguments.
pub fn mpv_command(words: &[serde_json::Value]) -> String {
    let mut line = serde_json::json!({ "command": words }).to_string();
    line.push('\n');
    line
}

/// Sets one of mpv's properties.
pub fn mpv_set(name: &str, value: serde_json::Value) -> String {
    mpv_command(&["set_property".into(), name.into(), value])
}

/// Asks one of mpv's properties.
pub fn mpv_get(name: &str) -> String {
    mpv_command(&["get_property".into(), name.into()])
}

/// The properties that colour mpv's ground round the picture: `background-color` on a
/// newer mpv, `background` on an older one (each ignores the other's).
pub fn mpv_ground(white: bool) -> [(&'static str, &'static str); 2] {
    let colour = if white { "#FFFFFF" } else { "#000000" };
    [("background-color", colour), ("background", colour)]
}

/// Seeks `delta` seconds from where it plays.
pub fn mpv_seek(delta: f64) -> String {
    mpv_command(&["seek".into(), delta.into(), "relative".into()])
}

/// Seeks to `secs` from the start, to the exact frame.
pub fn mpv_seek_to(secs: f64) -> String {
    mpv_command(&["seek".into(), secs.into(), "absolute+exact".into()])
}

/// A video's length as mpv tells it over and over. A live stream's grows as it plays: it
/// has none.
#[derive(Debug, Default)]
pub struct LengthTold {
    last: Option<f64>,
    grown: u32,
}

impl LengthTold {
    /// Takes the next answer; the length, if it's one to go by.
    pub fn next(&mut self, told: Option<f64>) -> Option<f64> {
        /// A file's may be put right once or twice as it opens.
        const LIVE: u32 = 3;
        if let (Some(was), Some(now)) = (self.last, told)
            && now > was
        {
            self.grown += 1;
        }
        self.last = told.or(self.last);
        told.filter(|l| *l > 0.0 && self.grown < LIVE)
    }
}

/// Whether a line from mpv's pipe answers a command (it has `error`), rather than
/// being an event (it has `event`, and may have an `error` too).
pub fn mpv_is_answer(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line)
        .is_ok_and(|v| v.get("event").is_none() && v.get("error").is_some())
}

/// The longest line read from mpv's pipe, bytes: a film's list of tracks is the longest
/// answer asked for.
const MAX_MPV_LINE: usize = 1024 * 1024;

/// The next answer from mpv's pipe, events skipped; `None` once mpv has gone.
///
/// Titles in a file aren't always text, and one with an endless list of tracks
/// answers nothing (`""`) rather than holding the pipe up.
pub fn mpv_read_answer(r: &mut impl std::io::BufRead) -> Option<String> {
    loop {
        let mut line = Vec::new();
        let mut too_long = false;
        loop {
            let part = r.fill_buf().ok()?;
            if part.is_empty() {
                return None;
            }
            let end = part.iter().position(|b| *b == b'\n');
            let n = end.map_or(part.len(), |i| i + 1);
            too_long |= line.len() + n > MAX_MPV_LINE;
            if !too_long {
                line.extend_from_slice(&part[..n]);
            }
            r.consume(n);
            if end.is_some() {
                break;
            }
        }
        if too_long {
            return Some(String::new());
        }
        let line = String::from_utf8_lossy(&line);
        if mpv_is_answer(&line) {
            return Some(line.into_owned());
        }
    }
}

/// The number in an answer from mpv's pipe (`{"data":12.5,"error":"success"}`).
pub fn mpv_answer_number(line: &str) -> Option<f64> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v.get("error").and_then(serde_json::Value::as_str) != Some("success") {
        return None;
    }
    v.get("data").and_then(serde_json::Value::as_f64)
}

/// Whether an answer from mpv's pipe says yes (`{"data":true,"error":"success"}`).
pub fn mpv_answer_is_true(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| {
        v.get("error").and_then(serde_json::Value::as_str) == Some("success")
            && v.get("data") == Some(&serde_json::Value::Bool(true))
    })
}

/// Whether an answer from mpv's pipe says no.
pub fn mpv_answer_is_false(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line)
        .is_ok_and(|v| v.get("data") == Some(&serde_json::Value::Bool(false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read_whatever_a_file_puts_in_them() {
        let mut lines =
            b"{\"event\":\"seek\"}\n{\"data\":\"\xff\",\"error\":\"success\"}\n".to_vec();
        lines.extend(vec![b'x'; MAX_MPV_LINE + 1]);
        lines.extend(b"\n{\"data\":2,\"error\":\"success\"}\n{\"data\":3");
        let mut r = std::io::BufReader::new(lines.as_slice());
        assert!(mpv_read_answer(&mut r).unwrap().contains('\u{fffd}'));
        assert_eq!(mpv_read_answer(&mut r).unwrap(), "");
        assert_eq!(
            mpv_answer_number(&mpv_read_answer(&mut r).unwrap()),
            Some(2.0)
        );
        assert_eq!(mpv_read_answer(&mut r), None, "gone halfway through a line");
    }

    #[test]
    fn the_chosen_player_and_where_mpv_is() {
        use crate::settings::VideoPlayer;
        use std::path::{Path, PathBuf};
        assert!(uses_mpv(VideoPlayer::Auto, true));
        assert!(uses_mpv(VideoPlayer::Mpv, true));
        assert!(!uses_mpv(VideoPlayer::Windows, true), "chosen: never mpv");
        assert!(
            !uses_mpv(VideoPlayer::Mpv, false),
            "not found: Windows' player"
        );
        let app = Path::new("/apps/seraphim");
        let at = |p: &str| mpv_place(&PathBuf::from(p), Some(app));
        assert_eq!(at("/apps/seraphim/mpv.exe"), MpvPlace::Beside);
        assert_eq!(at("/apps/seraphim/mpv/mpv.exe"), MpvPlace::Beside);
        assert_eq!(
            at("/apps/mpv-x86_64-2025/mpv.exe"),
            MpvPlace::Folder("mpv-x86_64-2025".into())
        );
        assert_eq!(at("/usr/bin/mpv.exe"), MpvPlace::Path);
        assert_eq!(
            mpv_place(Path::new("/apps/mpv/mpv.exe"), None),
            MpvPlace::Path
        );
    }

    #[test]
    fn the_ground_is_set_under_both_names() {
        let white = mpv_ground(true);
        assert_eq!(white.map(|(n, _)| n), ["background-color", "background"]);
        assert!(white.iter().all(|(_, c)| *c == "#FFFFFF"));
        assert!(mpv_ground(false).iter().all(|(_, c)| *c == "#000000"));
    }

    #[test]
    fn mpv_is_looked_for_beside_and_one_up() {
        use std::path::PathBuf;
        let exe = PathBuf::from("/apps/seraphim");
        assert_eq!(
            mpv_candidates(None, &[], &[PathBuf::from("/bin")]),
            [PathBuf::from("/bin/mpv.exe")],
            "PATH even without Seraphim's own folder"
        );
        let c = mpv_candidates(
            Some(&exe),
            &[
                "seraphim".into(),
                "mpv-x86_64-20250101-git".into(),
                "mpv-x86_64-v3-20250201-git".into(),
                "MPV".into(),
                "tools".into(),
            ],
            &[PathBuf::from("/bin")],
        );
        let want: Vec<PathBuf> = [
            "/apps/seraphim/mpv.exe",
            "/apps/seraphim/mpv/mpv.exe",
            "/apps/MPV/mpv.exe",
            "/apps/mpv-x86_64-20250101-git/mpv.exe",
            "/apps/mpv-x86_64-v3-20250201-git/mpv.exe",
            "/bin/mpv.exe",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(c, want);
    }

    #[test]
    fn videos_by_extension() {
        assert!(is_video("talk.MP4"));
        assert!(is_video(r"C:\clips\loop.webm"));
        assert!(!is_video("slide.png"));
        assert!(!is_video("mp4"));
    }

    #[test]
    fn rects_fit_cover_stretch_and_scale() {
        // 16:9 video on a 4:3 screen.
        assert_eq!(
            video_rect(1920, 1080, 1600, 1200, ImageFit::Fit, 1.0),
            IRect::new(0, 150, 1600, 900)
        );
        let c = video_rect(1920, 1080, 1600, 1200, ImageFit::Cover, 1.0);
        assert_eq!((c.h, c.y), (1200, 0));
        assert!(c.w > 1600 && c.x < 0, "wider than the screen, centred");
        assert_eq!(
            video_rect(1920, 1080, 1600, 1200, ImageFit::Stretch, 1.0),
            IRect::new(0, 0, 1600, 1200)
        );
        assert_eq!(
            video_rect(1920, 1080, 1920, 1080, ImageFit::Fit, 0.5),
            IRect::new(480, 270, 960, 540)
        );
        assert_eq!(
            video_rect(1920, 1080, 1920, 1080, ImageFit::Tile, 1.0),
            IRect::new(0, 0, 1920, 1080)
        );
        // Nothing divides by zero.
        let r = video_rect(0, 0, 0, 0, ImageFit::Cover, 0.0);
        assert!(r.w >= 1 && r.h >= 1);
    }

    #[test]
    fn seeks_stay_inside() {
        assert_eq!(seek_target(3.0, -5.0, Some(60.0)), 0.0);
        assert_eq!(seek_target(58.0, 5.0, Some(60.0)), 60.0);
        assert_eq!(seek_target(10.0, 30.0, None), 40.0);
    }

    #[test]
    fn a_live_stream_has_no_length() {
        let mut file = LengthTold::default();
        let told: Vec<_> = [None, Some(9.5), Some(10.0), Some(10.0), Some(10.0)]
            .map(|l| file.next(l))
            .to_vec();
        assert_eq!(told, [None, Some(9.5), Some(10.0), Some(10.0), Some(10.0)]);
        let mut live = LengthTold::default();
        let last = (1..9).map(|n| live.next(Some(f64::from(n)))).last();
        assert_eq!(last, Some(None));
        assert_eq!(live.next(Some(8.0)), None, "nor once it stops growing");
    }

    #[test]
    fn a_volume_fade_eases_from_one_level_to_the_other() {
        assert_eq!(volume_at(100, 200, 0, 1000), 100);
        assert_eq!(volume_at(100, 200, 500, 1000), 150, "halfway, halfway");
        assert_eq!(volume_at(100, 200, 1000, 1000), 200);
        assert_eq!(volume_at(100, 200, 5000, 1000), 200, "and stays");
        assert_eq!(volume_at(80, 0, 0, 0), 0, "no fade time: at once");
        // Gentle at the ends: the first tenth moves less than a tenth of the way.
        assert!(volume_at(0, 200, 100, 1000) < 20);
        // Steady: never back on itself.
        let steps: Vec<u32> = (0..=20).map(|i| volume_at(200, 40, i * 50, 1000)).collect();
        assert!(steps.windows(2).all(|w| w[1] <= w[0]), "{steps:?}");
    }

    #[test]
    fn mpv_words() {
        let start = MpvStart {
            fit: ImageFit::Cover,
            scale: 2.0,
            looping: true,
            muted: true,
            paused: true,
            volume_pct: 150,
            rotation_deg: 90,
            flip: MediaFlip::Horizontal,
            camera_size: None,
        };
        let args = mpv_args(1234, r"\\.\pipe\x", &start);
        for want in [
            "--wid=1234",
            r"--input-ipc-server=\\.\pipe\x",
            "--loop-file=inf",
            "--mute=yes",
            "--keepaspect=yes",
            "--panscan=1.0",
            "--video-zoom=1.0",
            "--pause=yes",
            "--volume=150",
            "--volume-max=200",
            "--video-rotate=90",
            "--vf=hflip",
            // Nothing of mpv's own shows or reacts.
            "--osc=no",
            "--load-scripts=no",
            "--osd-level=0",
            "--input-default-bindings=no",
            "--input-cursor=no",
        ] {
            assert!(args.iter().any(|a| a == want), "{want} in {args:?}");
        }
        let args = mpv_args(
            1,
            "p",
            &MpvStart {
                fit: ImageFit::Stretch,
                scale: 1.0,
                looping: false,
                muted: false,
                paused: false,
                volume_pct: 999,
                rotation_deg: 0,
                flip: MediaFlip::None,
                camera_size: Some((1280, 720)),
            },
        );
        assert!(args.iter().any(|a| a == "--volume=200"), "capped");
        assert!(!args.iter().any(|a| a.starts_with("--vf")), "not mirrored");
        assert!(
            args.iter()
                .any(|a| a == "--demuxer-lavf-o=video_size=1280x720")
        );
        assert!(args.iter().any(|a| a == "--keepaspect=no"));
        assert!(args.iter().any(|a| a == "--loop-file=no"));
        assert!(args.iter().any(|a| a == "--video-zoom=0.0"));
        assert_eq!(
            mpv_set("pause", true.into()),
            "{\"command\":[\"set_property\",\"pause\",true]}\n"
        );
        assert!(mpv_answer_is_true(
            r#"{"data":true,"request_id":0,"error":"success"}"#
        ));
        assert!(!mpv_answer_is_true(r#"{"data":false,"error":"success"}"#));
        assert!(!mpv_answer_is_true(r#"{"error":"property unavailable"}"#));
        assert!(mpv_is_answer(r#"{"data":null,"error":"success"}"#));
        assert_eq!(
            mpv_answer_number(r#"{"data":12.5,"error":"success"}"#),
            Some(12.5)
        );
        assert_eq!(
            mpv_answer_number(r#"{"error":"property unavailable"}"#),
            None
        );
        assert!(!mpv_is_answer(
            r#"{"event":"end-file","reason":"error","error":"loading failed"}"#
        ));
        assert!(!mpv_is_answer("not json"));
        assert_eq!(
            mpv_seek(-5.0),
            "{\"command\":[\"seek\",-5.0,\"relative\"]}\n"
        );
    }

    #[test]
    fn cameras_are_found_by_name() {
        let names: Vec<String> = ["USB Camera", "OBS Virtual Camera", "Integrated Webcam"]
            .map(str::to_owned)
            .to_vec();
        let find = |q| find_camera(&names, Some(q));
        assert_eq!(find("USB Camera"), Ok("USB Camera"));
        assert_eq!(find("usb camera"), Ok("USB Camera"));
        assert_eq!(find(" webcam "), Ok("Integrated Webcam"));
        assert!(find("camera").unwrap_err().contains("several"));
        assert!(find("hdmi").unwrap_err().contains("USB Camera"));
        assert_eq!(find_camera(&[], Some("usb")), Err("no camera found".into()));
        // No name with several: refused, naming them; with one: that one.
        assert!(
            find_camera(&names, None)
                .unwrap_err()
                .contains("Integrated Webcam")
        );
        assert!(find(" ").unwrap_err().contains("several cameras"));
        let one = vec!["USB Camera".to_owned()];
        assert_eq!(find_camera(&one, None), Ok("USB Camera"));
        assert_eq!(find_camera(&[], None), Err("no camera found".into()));
        // The same name beats one it's part of.
        let names: Vec<String> = ["Cam", "Cam 2"].map(str::to_owned).to_vec();
        assert_eq!(find_camera(&names, Some("cam")), Ok("Cam"));
    }

    #[test]
    fn a_download_gives_no_folder_to_read_a_config_from() {
        let dir = std::path::Path::new("media").join("50% %(id)s");
        let args = download_args(&dir);
        assert!(
            !args.iter().any(|a| a.starts_with("-P") || a == "--paths"),
            "{args:?}"
        );
        let at = args.iter().position(|a| a == "-o").unwrap();
        let expected = std::path::Path::new("media")
            .join("50%% %%(id)s")
            .join("%(title).80B.%(ext)s");
        assert_eq!(args[at + 1], expected.to_string_lossy());
        assert_eq!(args.len(), at + 2, "the template is the last");
    }

    #[test]
    fn streams_are_links_and_cameras() {
        assert!(is_stream("https://www.youtube.com/watch?v=x") && is_video("https://a.b/c"));
        let cam = camera_source("USB Camera");
        assert_eq!(cam, "av://dshow:video=USB Camera");
        assert!(is_stream(&cam) && is_video(&cam));
        assert_eq!(camera_of(&cam), Some("USB Camera"));
        assert_eq!(camera_of("clip.mp4"), None);
        let device = device_source("0a1b");
        assert!(is_stream(&device) && is_live(&device) && is_live(&cam));
        assert_eq!((device_of(&device), device_of(&cam)), (Some("0a1b"), None));
        assert!(camera_of(&device).is_none() && !is_live("https://a.b/c"));
        assert!(!is_stream("C:\\clips\\a.mp4") && is_video("a.MP4"));
        assert_eq!(
            parse_link("  https://youtu.be/abc  ").as_deref(),
            Some("https://youtu.be/abc")
        );
        assert_eq!(parse_link("youtube.com/x"), None);
        assert_eq!(parse_link("https://localhost"), None);
        assert_eq!(parse_link("https://a.b/c d"), None);
        assert_eq!(parse_link("https://youtube.com@evil.example/watch"), None);
        assert_eq!(parse_link("https://evil.example\\@youtube.com/"), None);
        assert!(
            parse_link("https://example.com/a@b").is_some(),
            "@ in the path is fine"
        );
        assert_eq!(parse_link("https://example.com/v?a=1|2"), None);
    }
}
