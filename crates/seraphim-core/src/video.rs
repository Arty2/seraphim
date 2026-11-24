//! Video as a screen's media: which files are videos, where the picture goes on the
//! screen, and what the players are told.
//!
//! Seraphim decodes no video itself. `seraphim-win::video` plays it with mpv when it's
//! installed (it plays nearly everything), and otherwise with the player built into
//! Windows (Media Foundation: MP4/H.264 everywhere, more with the Store's codec
//! extensions). Pure: the sums and the words for mpv are tested here.

use crate::model::IRect;
use crate::settings::ImageFit;

/// Video files the media takes, by extension: what mpv or Windows can play.
pub const VIDEO_TYPES: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "ts", "m2ts", "ogv",
];

/// Where Seraphim looks for `mpv.exe`, in order (it installs nothing).
///
/// Beside `seraphim.exe`; in an `mpv` folder beside it; in any folder named `mpv…` next to
/// Seraphim's own folder (portable downloads unpacked side by side, such as
/// `mpv-x86_64-20251018-git`); each at its root, where mpv's portable builds put it, or in
/// a `bin` subfolder, where some packages do; then every folder on PATH.
///
/// `exe_dir` is Seraphim's folder, `siblings` the folder names next to it (in its parent),
/// `path` the PATH entries.
pub fn mpv_candidates(
    exe_dir: Option<&std::path::Path>,
    siblings: &[String],
    path: &[std::path::PathBuf],
) -> Vec<std::path::PathBuf> {
    let at = |dir: std::path::PathBuf| [dir.join("mpv.exe"), dir.join("bin").join("mpv.exe")];
    let mut out = Vec::new();
    if let Some(exe_dir) = exe_dir {
        out.push(exe_dir.join("mpv.exe"));
        out.extend(at(exe_dir.join("mpv")));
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
            out.extend(at(parent.join(n)));
        }
    }
    out.extend(path.iter().map(|d| d.join("mpv.exe")));
    out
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
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| VIDEO_TYPES.contains(&ext.to_ascii_lowercase().as_str()))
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

/// What mpv is started with to draw inside window `wid`, answering on `pipe`.
///
/// No window of its own, no on-screen display or keys, the pointer hidden, the last
/// frame kept at the end, and the user's own mpv settings left out so it behaves the
/// same everywhere.
pub fn mpv_args(
    wid: isize,
    pipe: &str,
    fit: ImageFit,
    scale: f64,
    looping: bool,
    muted: bool,
    paused: bool,
) -> Vec<String> {
    let yes = |b: bool| if b { "yes" } else { "no" };
    let mut args = vec![
        "--no-config".to_owned(),
        format!("--wid={wid}"),
        format!("--input-ipc-server={pipe}"),
        "--terminal=no".to_owned(),
        "--idle=no".to_owned(),
        "--force-window=yes".to_owned(),
        "--keep-open=yes".to_owned(),
        "--osc=no".to_owned(),
        "--osd-level=0".to_owned(),
        "--input-default-bindings=no".to_owned(),
        "--input-vo-keyboard=no".to_owned(),
        "--cursor-autohide=always".to_owned(),
        "--hwdec=auto-safe".to_owned(),
        format!("--loop-file={}", if looping { "inf" } else { "no" }),
        format!("--mute={}", yes(muted)),
        format!("--pause={}", yes(paused)),
    ];
    for (name, value) in mpv_fit(fit, scale) {
        let v = match value {
            serde_json::Value::Bool(b) => yes(b).to_owned(),
            v => v.to_string(),
        };
        args.push(format!("--{name}={v}"));
    }
    args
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

/// Seeks `delta` seconds from where it plays.
pub fn mpv_seek(delta: f64) -> String {
    mpv_command(&["seek".into(), delta.into(), "relative".into()])
}

/// Whether a line from mpv's pipe answers a command (it has `error`), rather than
/// being an event (it has `event`, and may have an `error` too).
pub fn mpv_is_answer(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line)
        .is_ok_and(|v| v.get("event").is_none() && v.get("error").is_some())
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

#[cfg(test)]
mod tests {
    use super::*;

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
            "/apps/seraphim/mpv/bin/mpv.exe",
            "/apps/MPV/mpv.exe",
            "/apps/MPV/bin/mpv.exe",
            "/apps/mpv-x86_64-20250101-git/mpv.exe",
            "/apps/mpv-x86_64-20250101-git/bin/mpv.exe",
            "/apps/mpv-x86_64-v3-20250201-git/mpv.exe",
            "/apps/mpv-x86_64-v3-20250201-git/bin/mpv.exe",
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
    fn mpv_words() {
        let args = mpv_args(1234, r"\\.\pipe\x", ImageFit::Cover, 2.0, true, true, true);
        for want in [
            "--wid=1234",
            r"--input-ipc-server=\\.\pipe\x",
            "--loop-file=inf",
            "--mute=yes",
            "--keepaspect=yes",
            "--panscan=1.0",
            "--video-zoom=1.0",
            "--pause=yes",
        ] {
            assert!(args.iter().any(|a| a == want), "{want} in {args:?}");
        }
        let args = mpv_args(1, "p", ImageFit::Stretch, 1.0, false, false, false);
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
}
