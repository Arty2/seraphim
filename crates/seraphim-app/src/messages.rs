//! User-facing text for errors from the core and Windows crates, from `seraphim.ftl`
//! (their `Display` texts are for the log).

use seraphim_core::profiles::ProfileError;

use crate::i18n::I18n;

/// Why a profile file couldn't be read (Import).
pub fn profile_error(i18n: &I18n, e: &ProfileError) -> String {
    match e {
        ProfileError::Format(j) => {
            i18n.t_args("err-profile-json", &[("detail", j.to_string().into())])
        }
        ProfileError::Newer(_) => i18n.t("err-profile-newer"),
        ProfileError::Io(io) => io.to_string(),
    }
}

/// Why a profile couldn't be written. The system's own message, except for a file in the
/// way that Seraphim can't read (`ProfileStore::save` refuses to replace it).
pub fn profile_save_error(i18n: &I18n, e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::AlreadyExists => i18n.t("err-profile-in-the-way"),
        _ => e.to_string(),
    }
}

/// A pattern file whose contents aren't an SVG ([`seraphim_core::filetype::check`]).
pub fn not_svg(i18n: &I18n, file: &str, why: seraphim_core::filetype::Mismatch) -> String {
    use seraphim_core::filetype::Mismatch;
    match why {
        Mismatch::Other(f) => i18n.t_args(
            "pattern-file-not-svg",
            &[("name", file.to_owned().into()), ("found", f.name().into())],
        ),
        Mismatch::Unknown => {
            i18n.t_args("pattern-file-unknown", &[("name", file.to_owned().into())])
        }
    }
}

/// A media file whose contents aren't what its name says: a picture (`video` false) or
/// a video.
pub fn wrong_media(
    i18n: &I18n,
    file: &str,
    video: bool,
    why: seraphim_core::filetype::Mismatch,
) -> String {
    use seraphim_core::filetype::Mismatch;
    let name = ("name", file.to_owned().into());
    match (why, video) {
        (Mismatch::Other(f), false) => {
            i18n.t_args("media-not-picture", &[name, ("found", f.name().into())])
        }
        (Mismatch::Other(f), true) => {
            i18n.t_args("media-not-video", &[name, ("found", f.name().into())])
        }
        (Mismatch::Unknown, _) => i18n.t_args("media-unknown-content", &[name]),
    }
}

/// Why a link wasn't downloaded, with yt-dlp's or the system's own words as the detail.
pub fn download_error(i18n: &I18n, e: &seraphim_win::video::DownloadError) -> String {
    use seraphim_win::video::DownloadError;
    match e {
        DownloadError::Start(d) => {
            i18n.t_args("err-download-start", &[("detail", d.clone().into())])
        }
        DownloadError::Failed(d) => {
            i18n.t_args("err-download-failed", &[("detail", d.clone().into())])
        }
    }
}

/// Why Apply or Revert failed, for the Staged popover.
#[cfg(feature = "apply")]
pub fn apply_error(i18n: &I18n, e: &seraphim_win::apply::ApplyError) -> String {
    use seraphim_win::apply::ApplyError;
    match e {
        ApplyError::Query(d) => i18n.t_args("err-apply-query", &[("detail", d.to_string().into())]),
        ApplyError::Invalid(code) => i18n.t_args("err-apply-invalid", &[("code", (*code).into())]),
        ApplyError::Failed(code) => i18n.t_args("err-apply-failed", &[("code", (*code).into())]),
        ApplyError::NotSaved(code) => {
            i18n.t_args("err-apply-not-saved", &[("code", (*code).into())])
        }
        ApplyError::Missing => i18n.t("err-apply-missing"),
        ApplyError::Topology => i18n.t("err-apply-topology"),
        ApplyError::CrossAdapter => i18n.t("err-apply-cross-adapter"),
    }
}

/// The Fluent id saying why an update download was refused (its `Display` is for the
/// log).
pub fn update_refusal(r: &seraphim_core::update::Refusal) -> &'static str {
    use seraphim_core::update::{Refusal, attest::Refused, unzip::ZipError};
    match r {
        Refusal::NoZip => "update-refused-no-zip",
        Refusal::Network(_) => "update-refused-network",
        Refusal::Hash => "update-refused-hash",
        Refusal::Attestation(Refused::Missing) => "update-refused-no-attestation",
        Refusal::Attestation(Refused::OtherBuilder) => "update-refused-other-builder",
        Refusal::Attestation(Refused::OtherFile) => "update-refused-other-file",
        Refusal::Attestation(
            Refused::Unreadable | Refused::NotFulcio | Refused::BadSignature | Refused::NotLogged,
        ) => "update-refused-attestation",
        Refusal::Zip(ZipError::Truncated) => "update-refused-truncated",
        Refusal::Zip(
            ZipError::Unsupported | ZipError::BadPath | ZipError::Corrupt | ZipError::TooLarge,
        ) => "update-refused-zip",
        Refusal::Install(_) => "update-refused-folder",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_resolves() {
        let i18n = I18n::english();
        for id in [
            "filter-pictures",
            "filter-videos",
            "filter-media",
            "video-failed",
            "video-failed-detail",
            "filter-profiles",
            "err-profile-newer",
            "err-profile-in-the-way",
            "err-apply-missing",
            "err-apply-topology",
            "err-apply-cross-adapter",
            "err-no-data-folder",
            "err-no-window",
            "profile-save-failed",
            "profile-delete-failed",
        ] {
            let text = i18n.t(id);
            assert!(!text.is_empty() && text != id, "{id} → {text:?}");
        }
        assert!(
            profile_error(&i18n, &ProfileError::Newer(9)).contains("newer version of Seraphim")
        );
        use seraphim_core::filetype::{Format, Mismatch};
        for text in [
            not_svg(&i18n, "01_black.svg", Mismatch::Other(Format::Png)),
            not_svg(&i18n, "01_black.svg", Mismatch::Unknown),
            wrong_media(&i18n, "a.mp4", true, Mismatch::Other(Format::Jpeg)),
            wrong_media(&i18n, "a.png", false, Mismatch::Other(Format::Matroska)),
            wrong_media(&i18n, "a.png", false, Mismatch::Unknown),
        ] {
            // Every placeable filled: Fluent shows a missing one as `{$name}`.
            assert!(!text.is_empty() && !text.contains('{'), "{text}");
        }
        let way = std::io::Error::new(std::io::ErrorKind::AlreadyExists, "x");
        assert!(profile_save_error(&i18n, &way).contains("choose another name"));
    }
}
