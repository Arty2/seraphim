//! User-facing text for errors from the core and Windows crates, from `seraphim.ftl`
//! (their `Display` texts are for the log).

use seraphim_core::profiles::ProfileError;

use crate::i18n::I18n;

/// Why a profile file couldn't be read (Import).
pub fn profile_error(i18n: &I18n, e: &ProfileError) -> String {
    match e {
        ProfileError::Json(j) => {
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

/// Why Apply or Revert failed, for the Staged popover.
#[cfg(feature = "apply")]
pub fn apply_error(i18n: &I18n, e: &seraphim_win::apply::ApplyError) -> String {
    use seraphim_win::apply::ApplyError;
    match e {
        ApplyError::Query(d) => i18n.t_args("err-apply-query", &[("detail", d.to_string().into())]),
        ApplyError::Invalid(code) => i18n.t_args("err-apply-invalid", &[("code", (*code).into())]),
        ApplyError::Failed(code) => i18n.t_args("err-apply-failed", &[("code", (*code).into())]),
        ApplyError::Missing => i18n.t("err-apply-missing"),
        ApplyError::Topology => i18n.t("err-apply-topology"),
        ApplyError::CrossAdapter => i18n.t("err-apply-cross-adapter"),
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
        assert!(profile_error(&i18n, &ProfileError::Newer(9)).contains("newer Seraphim"));
        let way = std::io::Error::new(std::io::ErrorKind::AlreadyExists, "x");
        assert!(profile_save_error(&i18n, &way).contains("pick another name"));
    }
}
