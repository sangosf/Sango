//! The Fluent lookups the app and the save editor share. Each crate keeps
//! its own bundle (`fluent_templates::static_loader!` over its own
//! `locales/`) and its own `t!` / `t_opt!` macros, which expand to its own
//! `i18n` functions; those hand the bundle to these.

pub use fluent_templates::fluent_bundle::FluentValue;
use fluent_templates::Loader;
use unic_langid::LanguageIdentifier;

/// Look up `key` in `bundle`; returns `None` if the locale (and the
/// fallback locale) don't define it, OR if the template references a
/// placeholder the caller didn't pass — `try_lookup` (fluent-templates
/// 0.14) downgrades format errors to `None` instead of panicking the way
/// `lookup` does.
pub fn t_opt(bundle: &(impl Loader + ?Sized), lang: &LanguageIdentifier, key: &str) -> Option<String> {
    bundle.try_lookup(lang, key)
}

/// [`t_opt`], with a missing string rendered as `⟦key⟧`. The wrapping is
/// a visual sentinel so a missing string sticks out in the UI. Never
/// pattern-match it — use `t_opt` if you need the missing-key signal.
pub fn t(bundle: &(impl Loader + ?Sized), lang: &LanguageIdentifier, key: &str) -> String {
    t_opt(bundle, lang, key).unwrap_or_else(|| format!("⟦{key}⟧"))
}

/// Like [`t_opt`], but substitutes Fluent placeholders. Returns `None` if
/// the locale (and fallback locale) don't define `key` or if formatting
/// fails (e.g. a placeholder we didn't pass).
pub fn t_args_opt(
    bundle: &(impl Loader + ?Sized),
    lang: &LanguageIdentifier,
    key: &str,
    args: &[(&'static str, FluentValue<'_>)],
) -> Option<String> {
    let map: std::collections::HashMap<std::borrow::Cow<'static, str>, FluentValue<'_>> = args
        .iter()
        .map(|(k, v)| (std::borrow::Cow::Borrowed(*k), v.clone()))
        .collect();
    bundle.try_lookup_with_args(lang, key, &map)
}

/// Like [`t`], but substitutes Fluent placeholders. Pass each
/// `(name, value)` as a borrowed slice so callers don't have to build a
/// HashMap inline.
pub fn t_args(
    bundle: &(impl Loader + ?Sized),
    lang: &LanguageIdentifier,
    key: &str,
    args: &[(&'static str, FluentValue<'_>)],
) -> String {
    t_args_opt(bundle, lang, key, args).unwrap_or_else(|| format!("⟦{key}⟧"))
}
