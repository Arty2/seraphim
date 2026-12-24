//! The update check and the updater: reading GitHub's answers.
//!
//! GitHub's list of releases, the newest one for the update channel, and whether it's
//! newer than this build; then, when the user asks for it, its zip checked
//! ([`download`]: its SHA-256, its build-provenance attestation, its contents) and staged
//! beside the running copy ([`install`]). The requests themselves are made by
//! `seraphim-win` (WinHTTP); they're the only network requests Seraphim makes, and
//! Settings → About turns the check off.

pub mod attest;
pub mod install;
pub mod unzip;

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
    /// Its notes (Markdown): its changelog, a `---` rule, then its hashes.
    pub notes: String,
    /// The day GitHub published it, `2026-12-15`; empty when the answer had none.
    pub published: String,
    /// The zip for this build's processor, if the release has one with a published hash.
    pub zip: Option<Asset>,
}

/// A release's zip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// "seraphim-v0.4.9-windows-x64.zip".
    pub name: String,
    /// Its download, on github.com (GitHub sends it on from there).
    pub url: String,
    /// Its SHA-256 as GitHub lists it, lowercase hex.
    pub sha256: String,
}

/// The processor a release zip is for, as CI names it.
pub const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};

/// The name of `tag`'s zip for this processor.
pub fn zip_name(tag: &str) -> String {
    format!("seraphim-{tag}-windows-{ARCH}.zip")
}

#[derive(serde::Deserialize)]
struct ListedAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// The tag's zip among a release's assets: downloaded from this repository's releases
/// only, and only with its SHA-256.
fn pick_zip(tag: &str, assets: Vec<ListedAsset>) -> Option<Asset> {
    let name = zip_name(tag);
    let from = format!("https://github.com/{REPO}/releases/download/");
    assets
        .into_iter()
        .find(|a| a.name == name && a.browser_download_url.starts_with(&from))
        .and_then(|a| {
            let sha256 = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
            (sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())).then_some(Asset {
                name: a.name,
                url: a.browser_download_url,
                sha256,
            })
        })
}

/// An `https://` URL's host and path ("github.com", "/Arty2/…").
pub fn split_https(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let at = rest.find('/')?;
    let (host, path) = rest.split_at(at);
    (!host.is_empty() && !host.contains(['@', ':'])).then_some((host, path))
}

/// The path of GitHub's attestations for a file with this SHA-256.
pub fn attestations_path(repo: &str, sha256: &str) -> String {
    format!("/repos/{repo}/attestations/sha256:{sha256}")
}

/// A file's SHA-256, lowercase hex.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    sha2::Sha256::digest(data)
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

#[derive(serde::Deserialize)]
struct Listed {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ListedAsset>,
}

/// What the updater asks the network for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetch {
    /// A release zip, from its github.com URL.
    Zip(String),
    /// GitHub's attestations for a SHA-256: a path on api.github.com.
    Attestations(String),
}

/// Why an update wasn't staged. Each is said to the user (the app maps it).
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// The release has no zip for this processor with a published hash.
    #[error("no zip with a hash for this processor")]
    NoZip,
    /// A request failed (no connection, an HTTP error).
    #[error("request failed: {0}")]
    Network(String),
    /// The download's SHA-256 isn't the one GitHub lists.
    #[error("SHA-256 doesn't match")]
    Hash,
    /// Its build-provenance attestation doesn't check.
    #[error("attestation refused: {0}")]
    Attestation(attest::Refused),
    /// The zip is cut short, damaged or holds something it shouldn't.
    #[error("{0}")]
    Zip(unzip::ZipError),
    /// It couldn't be unpacked into Seraphim's folder.
    #[error("not staged: {0}")]
    Install(install::InstallError),
}

/// Downloads `release`'s zip with `fetch`, checks it and stages it in Seraphim's folder.
///
/// The checks: its hash, then its attestation, then its contents. Nothing is written
/// unless every check passes. Returns the staged tag.
pub fn download(
    app: &std::path::Path,
    release: &Release,
    mut fetch: impl FnMut(Fetch) -> Result<Vec<u8>, String>,
) -> Result<String, Refusal> {
    let zip = release.zip.as_ref().ok_or(Refusal::NoZip)?;
    let data = fetch(Fetch::Zip(zip.url.clone())).map_err(Refusal::Network)?;
    if sha256_hex(&data) != zip.sha256 {
        return Err(Refusal::Hash);
    }
    let answer = fetch(Fetch::Attestations(attestations_path(REPO, &zip.sha256)))
        .map_err(Refusal::Network)?;
    // By the name the tag gives, not only the one listed: an older zip is another version.
    attest::verify(
        &String::from_utf8_lossy(&answer),
        &zip.sha256,
        &zip_name(&release.tag),
        REPO,
    )
    .map_err(Refusal::Attestation)?;
    let files = unzip::read(&data).map_err(Refusal::Zip)?;
    install::stage(app, &files, &release.tag).map_err(Refusal::Install)?;
    Ok(release.tag.clone())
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
            zip: pick_zip(&l.tag_name, l.assets),
            tag: l.tag_name,
            url: l.html_url,
            notes: l.body.unwrap_or_default(),
            published: l
                .published_at
                .as_deref()
                .and_then(|p| p.get(..10))
                .filter(|d| d.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
                .unwrap_or_default()
                .to_owned(),
        })
}

/// The heading CI's release notes give the zips' hashes, after the changelog.
const HASHES_HEADING: &str = "### SHA-256";

impl Release {
    /// The changelog its notes start with, as `CHANGELOG.md` has it under its heading.
    ///
    /// `### New`, `### Fixed` and their bullets: the notes up to their first `---` rule or
    /// hashes heading. Empty for notes that start with anything else (the hashes, text).
    pub fn changelog(&self) -> &str {
        let notes = self.notes.trim_start();
        if !notes.starts_with("### ") || notes.starts_with(HASHES_HEADING) {
            return "";
        }
        // GitHub may give the lines with `\r\n`: split keeping them, to count bytes.
        let mut end = 0;
        for line in notes.split_inclusive('\n') {
            if line.trim() == "---" || line.starts_with(HASHES_HEADING) {
                break;
            }
            end += line.len();
        }
        notes[..end].trim_end()
    }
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

    #[test]
    fn a_release_gives_its_changelog_and_day() {
        let json = r####"[{"tag_name":"v0.4.10-beta","html_url":"https://github.com/Arty2/seraphim/releases/tag/v0.4.10-beta","published_at":"2026-12-15T09:30:00Z","body":"### New\r\n- Sounds play whole\r\n\r\n### Fixed\r\n- Pipe after updates\r\n\r\n---\r\n\r\n### SHA-256\r\n```","prerelease":true}]"####;
        let r = parse_releases(json, true).unwrap();
        assert_eq!(r.published, "2026-12-15");
        assert_eq!(
            r.changelog(),
            "### New\r\n- Sounds play whole\r\n\r\n### Fixed\r\n- Pipe after updates"
        );
        // Notes that start with the hashes: no changelog, not the hashes.
        let hashes = Release {
            notes: "### SHA-256\n\n```\nab  x.zip\n```\n\n> [!WARNING]\n> - Unblock it".into(),
            ..r.clone()
        };
        assert_eq!(hashes.changelog(), "");
        // Hashes with no rule before them end it too.
        let no_rule = Release {
            notes: "### New\n- One\n\n### SHA-256\n```".into(),
            ..r.clone()
        };
        assert_eq!(no_rule.changelog(), "### New\n- One");
        // No rule: all of it.
        let whole = Release {
            notes: "\n### New\n- One\n".into(),
            ..r
        };
        assert_eq!(whole.changelog(), "### New\n- One");
    }

    #[test]
    fn a_release_offers_its_zip_with_its_hash() {
        let hash = "56f6b16158bd82185da77e66ac462af6c14884443dbdce324bd95894179827f5";
        let asset = |name: &str, url: &str, digest: &str| {
            format!(r#"{{"name":"{name}","browser_download_url":"{url}","digest":"{digest}"}}"#)
        };
        let release = |assets: &[String]| {
            format!(
                r#"[{{"tag_name":"v0.4.9","html_url":"https://github.com/Arty2/seraphim/releases/tag/v0.4.9","draft":false,"prerelease":false,"assets":[{}]}}]"#,
                assets.join(",")
            )
        };
        let name = zip_name("v0.4.9");
        let url = format!("https://github.com/Arty2/seraphim/releases/download/v0.4.9/{name}");
        let good = asset(&name, &url, &format!("sha256:{}", hash.to_uppercase()));
        let sums = asset(
            "SHA256SUMS.txt",
            &url.replace(&name, "SHA256SUMS.txt"),
            "sha256:00",
        );
        let zip = parse_releases(&release(&[sums.clone(), good]), false)
            .unwrap()
            .zip
            .unwrap();
        assert_eq!(
            (zip.name, zip.url, zip.sha256),
            (name.clone(), url.clone(), hash.into())
        );
        // No hash, another repository's download, or none at all: no zip offered.
        for assets in [
            vec![asset(&name, &url, "")],
            vec![asset(
                &name,
                &url.replace("Arty2", "someone"),
                &format!("sha256:{hash}"),
            )],
            vec![sums],
        ] {
            assert_eq!(parse_releases(&release(&assets), false).unwrap().zip, None);
        }
    }

    /// The updater with the network faked: `zip` for the download, `attestation` for
    /// GitHub's answer. Returns the result and what was asked for.
    fn faked(
        app: &std::path::Path,
        zip: &[u8],
        listed: &str,
        attestation: &str,
    ) -> (Result<String, Refusal>, Vec<Fetch>) {
        let release = Release {
            tag: "v9.9.9".into(),
            url: String::new(),
            notes: String::new(),
            published: String::new(),
            zip: Some(Asset {
                name: zip_name("v9.9.9"),
                url: "https://github.com/Arty2/seraphim/releases/download/v9.9.9/z.zip".into(),
                sha256: listed.into(),
            }),
        };
        let mut asked = Vec::new();
        let result = download(app, &release, |f| {
            asked.push(f.clone());
            Ok(match f {
                Fetch::Zip(_) => zip.to_vec(),
                Fetch::Attestations(_) => attestation.as_bytes().to_vec(),
            })
        });
        (result, asked)
    }

    #[test]
    fn a_download_is_refused_before_anything_is_written() {
        let app = std::env::temp_dir().join(format!("seraphim-download-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&app);
        std::fs::create_dir_all(&app).unwrap();
        let zip = unzip::build::zip(&[("seraphim.exe", b"MZ")], true);
        let hash = sha256_hex(&zip);

        // Not the listed hash: refused before the attestation is even asked for.
        let (r, asked) = faked(&app, &zip, &"0".repeat(64), "");
        assert!(matches!(r, Err(Refusal::Hash)), "{r:?}");
        assert_eq!(asked.len(), 1);
        // The right hash, but the attestation is for another file (the real one, for
        // v0.4.7-beta's zip): refused.
        let real = include_str!("../../tests/update/attestation-v0.4.7-beta.json");
        let (r, asked) = faked(&app, &zip, &hash, real);
        assert!(
            matches!(r, Err(Refusal::Attestation(attest::Refused::OtherFile))),
            "{r:?}"
        );
        assert_eq!(
            asked[1],
            Fetch::Attestations(format!("/repos/Arty2/seraphim/attestations/sha256:{hash}"))
        );
        let (r, _) = faked(&app, &zip, &hash, r#"{"attestations":[]}"#);
        assert!(matches!(
            r,
            Err(Refusal::Attestation(attest::Refused::Missing))
        ));
        // A failed request.
        let release = Release {
            tag: "v9.9.9".into(),
            url: String::new(),
            notes: String::new(),
            published: String::new(),
            zip: None,
        };
        assert!(matches!(
            download(&app, &release, |_| Ok(Vec::new())),
            Err(Refusal::NoZip)
        ));
        let release = Release {
            zip: Some(Asset {
                name: String::new(),
                url: String::new(),
                sha256: hash,
            }),
            ..release
        };
        let r = download(&app, &release, |_| Err("offline".into()));
        assert!(matches!(r, Err(Refusal::Network(e)) if e == "offline"));
        assert_eq!(install::staged(&app), None, "nothing staged");
        let _ = std::fs::remove_dir_all(app);
    }

    #[test]
    fn hashes_and_urls() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            split_https("https://github.com/Arty2/seraphim/releases/download/v1/a.zip"),
            Some(("github.com", "/Arty2/seraphim/releases/download/v1/a.zip"))
        );
        assert_eq!(split_https("http://github.com/a"), None);
        assert_eq!(split_https("https://user@github.com/a"), None);
        assert_eq!(split_https("https://github.com"), None);
    }
}
