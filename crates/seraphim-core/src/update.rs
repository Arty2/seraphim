//! The update check: reading GitHub's answer.
//!
//! GitHub's list of releases, the newest one for the update channel, and whether it's
//! newer than this build. The request itself is made by `seraphim-win` (WinHTTP); it's
//! the only network request Seraphim makes, and Settings → About turns it off.

/// Where releases are published.
pub const REPO: &str = "Arty2/seraphim";

/// The release tag this build was made for: CI's `RELEASE_TAG` when it built it (empty,
/// or unset, for a build that isn't a release).
pub const BUILT_FOR_TAG: Option<&str> = option_env!("RELEASE_TAG");

/// What a build is, by the tag it was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildKind {
    /// A tagged release (`v0.4.8`): starts on the Stable channel.
    Stable,
    /// A tagged pre-release (`v0.4.8-beta`, `-alpha`, `-rc`): starts on Pre-release.
    PreRelease,
    /// Not tagged (a branch, a local build): no update checks at all.
    Development,
}

impl BuildKind {
    /// The kind of a build made for `tag` (`None` or empty: not a release).
    pub fn of(tag: Option<&str>) -> Self {
        match tag.map(str::trim) {
            None | Some("") => BuildKind::Development,
            Some(t) if t.contains('-') => BuildKind::PreRelease,
            Some(_) => BuildKind::Stable,
        }
    }

    /// This build's kind.
    pub fn current() -> Self {
        Self::of(BUILT_FOR_TAG)
    }

    /// The channel it starts on; `None` for a development build, which never checks.
    pub fn channel(self) -> Option<crate::settings::UpdateChannel> {
        match self {
            BuildKind::Stable => Some(crate::settings::UpdateChannel::Stable),
            BuildKind::PreRelease => Some(crate::settings::UpdateChannel::PreRelease),
            BuildKind::Development => None,
        }
    }
}

/// The newest release GitHub lists for the channel.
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
struct Listed {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The path of GitHub's release list, newest first.
pub fn releases_path(repo: &str) -> String {
    format!("/repos/{repo}/releases?per_page=30")
}

/// Reads `GET /repos/{owner}/{repo}/releases`: the newest release by version. Drafts
/// never count; test versions (pre-releases) only with `prerelease`.
pub fn parse_releases(json: &str, prerelease: bool) -> Option<Release> {
    let list: Vec<Listed> = serde_json::from_str(json).ok()?;
    list.into_iter()
        .filter(|l| !l.draft && (prerelease || !l.prerelease))
        // Only links to GitHub, whatever the answer says.
        .filter(|l| l.html_url.starts_with("https://github.com/"))
        .filter_map(|l| version(&l.tag_name).map(|v| (v, l)))
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, l)| Release {
            tag: l.tag_name,
            url: l.html_url,
            notes: l.body.unwrap_or_default(),
        })
}

/// A version's parts, in the order versions sort: "v1.2.3-beta.2" → 1, 2, 3, then the
/// test part (beta.2), which ranks below the release itself. Build metadata (+abc) is
/// ignored.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    core: (u64, u64, u64),
    /// `None` for a release, which ranks above any of its test versions.
    test: std::cmp::Reverse<Option<std::cmp::Reverse<Vec<Part>>>>,
}

/// One dot-separated piece of a test version: numbers sort as numbers, below words.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

fn version(s: &str) -> Option<Version> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let s = s.split(['+', ' ']).next()?;
    let (core, test) = match s.split_once('-') {
        Some((c, t)) => (c, Some(t)),
        None => (s, None),
    };
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().flatten().unwrap_or(0);
    let patch = parts.next().flatten().unwrap_or(0);
    let test = test.map(|t| {
        std::cmp::Reverse(
            t.split('.')
                .map(|p| {
                    p.parse()
                        .map_or_else(|_| Part::Word(p.to_owned()), Part::Number)
                })
                .collect(),
        )
    });
    Some(Version {
        core: (major, minor, patch),
        test: std::cmp::Reverse(test),
    })
}

/// Whether `tag` is a newer version than `current`.
pub fn is_newer(tag: &str, current: &str) -> bool {
    matches!((version(tag), version(current)), (Some(a), Some(b)) if a > b)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_build_is_known_by_its_tag() {
        use super::BuildKind;
        assert_eq!(BuildKind::of(None), BuildKind::Development);
        assert_eq!(BuildKind::of(Some("")), BuildKind::Development);
        assert_eq!(BuildKind::of(Some("v0.4.8")), BuildKind::Stable);
        assert_eq!(BuildKind::of(Some("v0.4.8-beta")), BuildKind::PreRelease);
        assert_eq!(BuildKind::of(Some("v0.4.8-rc.1")), BuildKind::PreRelease);
    }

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
    fn test_versions_sort_by_their_numbers() {
        assert!(is_newer("v0.4.0-beta.2", "0.4.0-beta.1"));
        assert!(is_newer("v0.4.0-beta.10", "0.4.0-beta.9"));
        assert!(is_newer("v0.4.0-beta", "0.4.0-alpha.3"));
        assert!(is_newer("v0.4.0-rc.1", "0.4.0-beta.4"));
        assert!(!is_newer("v0.4.0-rc.1", "0.4.0"));
    }

    #[test]
    fn reads_the_newest_release_for_the_channel() {
        let one = |tag: &str, pre: bool, draft: bool| {
            format!(
                r#"{{"tag_name":"{tag}","html_url":"https://github.com/Arty2/seraphim/releases/tag/{tag}","body":"Notes {tag}","draft":{draft},"prerelease":{pre},"assets":[]}}"#
            )
        };
        let json = format!(
            "[{},{},{},{}]",
            one("v0.5.0", false, true),
            one("v0.4.1-beta.1", true, false),
            one("v0.4.0", false, false),
            one("v0.3.9", false, false)
        );
        let stable = parse_releases(&json, false).unwrap();
        assert_eq!(stable.tag, "v0.4.0", "no drafts, no test versions");
        assert_eq!(stable.notes, "Notes v0.4.0");
        assert_eq!(parse_releases(&json, true).unwrap().tag, "v0.4.1-beta.1");
        assert!(parse_releases(r#"{"message":"Not Found"}"#, false).is_none());
        assert!(parse_releases("[]", true).is_none());
        let elsewhere = json.replace("https://github.com/", "https://example.com/");
        assert!(parse_releases(&elsewhere, true).is_none());
    }
}
