//! The update check: reading GitHub's answer.
//!
//! GitHub's "latest release" answer and whether it's newer than this build. The request
//! itself is made by `seraphim-win` (WinHTTP); it's the only network request Seraphim
//! makes, and Settings → Window & Tray turns it off.

/// Where releases are published.
pub const REPO: &str = "Arty2/seraphim";

/// The latest release GitHub reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// "v0.2.0".
    pub tag: String,
    /// The release page, for the Download link.
    pub url: String,
    /// Its notes (Markdown), shown in the changelog popover.
    pub notes: String,
}

#[derive(serde::Deserialize)]
struct Latest {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Reads `GET /repos/{owner}/{repo}/releases/latest`. Drafts and pre-releases don't count.
pub fn parse_latest(json: &str) -> Option<Release> {
    let l: Latest = serde_json::from_str(json).ok()?;
    if l.draft || l.prerelease {
        return None;
    }
    // Only links to GitHub, whatever the answer says.
    if !l.html_url.starts_with("https://github.com/") {
        return None;
    }
    Some(Release {
        tag: l.tag_name,
        url: l.html_url,
        notes: l.body.unwrap_or_default(),
    })
}

/// "v1.2.3" / "1.2" → (1, 2, 3, true); a pre-release (-beta) ranks below its release, so
/// the last field is false for it. Build metadata (+abc) is ignored.
fn version(s: &str) -> Option<(u64, u64, u64, bool)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+', ' ']).next()?;
    let release = !s[core.len()..].starts_with('-');
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().flatten().unwrap_or(0);
    let patch = parts.next().flatten().unwrap_or(0);
    Some((major, minor, patch, release))
}

/// Whether `tag` is a newer version than `current`.
pub fn is_newer(tag: &str, current: &str) -> bool {
    matches!((version(tag), version(current)), (Some(a), Some(b)) if a > b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("v0.1.10", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
        assert!(!is_newer("v0.2.0-beta", "0.2.0"));
        assert!(is_newer("v0.2.0", "0.2.0-beta"));
        assert!(!is_newer("v0.2.0+build", "0.2.0"));
    }

    #[test]
    fn reads_the_latest_release() {
        let json = r#"{"tag_name":"v0.2.0","html_url":"https://github.com/Arty2/seraphim/releases/tag/v0.2.0","body":"Notes","draft":false,"prerelease":false,"assets":[]}"#;
        let r = parse_latest(json).unwrap();
        assert_eq!(r.tag, "v0.2.0");
        assert_eq!(r.notes, "Notes");
        assert!(parse_latest(r#"{"message":"Not Found"}"#).is_none());
        let pre = json.replace(r#""prerelease":false"#, r#""prerelease":true"#);
        assert!(parse_latest(&pre).is_none());
        let elsewhere = json.replace("https://github.com/", "https://example.com/");
        assert!(parse_latest(&elsewhere).is_none());
    }
}
