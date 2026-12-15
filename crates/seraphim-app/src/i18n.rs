//! UI text through Fluent (PLAN.md §1 "Localisation-ready").
//!
//! v1 ships English, compiled in. Every visible string goes through [`I18n::t`] or
//! [`I18n::t_args`] so other languages can be added as `.ftl` files with the same ids.

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

const EN: &str = include_str!("../../../assets/i18n/en/seraphim.ftl");

pub struct I18n {
    bundle: FluentBundle<FluentResource>,
}

impl I18n {
    pub fn english() -> Self {
        let resource = FluentResource::try_new(EN.to_owned()).unwrap_or_else(|(res, errors)| {
            for e in errors {
                tracing::error!("en/seraphim.ftl: {e}");
            }
            res
        });
        let mut bundle = FluentBundle::new(vec![
            LanguageIdentifier::from_bytes(b"en").expect("valid language id"),
        ]);
        // egui draws the Unicode isolation marks Fluent adds around arguments; we don't
        // need them for left-to-right English.
        bundle.set_use_isolating(false);
        if let Err(errors) = bundle.add_resource(resource) {
            for e in errors {
                tracing::error!("en/seraphim.ftl: {e}");
            }
        }
        Self { bundle }
    }

    /// The text for `id`, or the id itself if it's missing (so gaps are visible, not blank).
    pub fn t(&self, id: &str) -> String {
        self.format(id, None)
    }

    pub fn t_args<'a>(&self, id: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
        let mut fa = FluentArgs::new();
        for (k, v) in args {
            fa.set(*k, v.clone());
        }
        self.format(id, Some(&fa))
    }

    fn format(&self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        let Some(pattern) = self.bundle.get_message(id).and_then(|m| m.value()) else {
            tracing::warn!("missing UI text `{id}`");
            return id.to_owned();
        };
        let mut errors = Vec::new();
        let text = self.bundle.format_pattern(pattern, args, &mut errors);
        for e in errors {
            tracing::warn!("UI text `{id}`: {e}");
        }
        text.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_loads_without_errors() {
        let resource = FluentResource::try_new(EN.to_owned());
        assert!(resource.is_ok(), "{:?}", resource.err().map(|(_, e)| e));
        let i = I18n::english();
        assert_eq!(i.t("preview"), "Preview");
        assert_eq!(i.t_args("fps-value", &[("fps", 30.into())]), "30 FPS");
        assert_eq!(i.t_args("fps-value", &[("fps", "05".into())]), "05 FPS");
        assert_eq!(i.t("no-such-id"), "no-such-id");
    }
}
