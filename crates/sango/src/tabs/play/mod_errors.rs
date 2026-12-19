//! How a Mod's problems read on the Play tab and its Patches screen.

use super::*;

pub(super) fn mods_problem_text(lang: &LanguageIdentifier, error: &crate::library::mods::Error) -> String {
    use crate::library::mods::Error;
    match error {
        Error::Unknown(name, version) =>
            t!(lang, "mod-error-unavailable", name = name.as_str(), version = version.to_string()),
        Error::UnsupportedVersion(name) => t!(lang, "mod-error-unsupported-version", name = name.as_str()),
        Error::MissingRom => t!(lang, "mod-error-missing-rom"),
        Error::Build(issue) => mod_build_problem_text(lang, issue),
    }
}

pub(crate) fn mod_build_problem_text(lang: &LanguageIdentifier, issue: &crate::library::mods::BuildError) -> String {
    use crate::library::mods::{BuildCollision as Collision, BuildError as Error};
    match issue {
        Error::Invalid(details) => t!(lang, "mod-error-check", details = details.as_str()),
        Error::BadRom(details) => t!(lang, "mod-error-rom-image", details = details.as_str()),
        Error::NoSuchRegion(region) => t!(lang, "mod-error-missing-region", region = region.to_string()),
        Error::NotForGame { package, target } =>
            t!(lang, "mod-error-not-for-game", package = package.as_str(), target = target.to_string()),
        Error::TwoMods(first, second) =>
            t!(lang, "mod-error-two-mods", first = first.as_str(), second = second.as_str()),
        Error::Duplicate(package) => t!(lang, "mod-error-duplicate", package = package.as_str()),
        Error::Incompatible { package, other } =>
            t!(lang, "mod-error-incompatible", package = package.as_str(), other = other.as_str()),
        Error::MissingSourceRom { package, games } =>
            t!(lang, "mod-error-missing-source", package = package.as_str(), games = games.as_str()),
        Error::MissingPackageFile { package, file } =>
            t!(lang, "mod-error-missing-file", package = package.as_str(), file = file.as_str()),
        Error::EditOutOfRange { package, region, offset } =>
            t!(lang, "mod-error-out-of-range", package = package.as_str(), region = region.to_string(), offset = format!("{offset:#x}")),
        Error::OriginalMismatch { package, region, offset } =>
            t!(lang, "mod-error-original-mismatch", package = package.as_str(), region = region.to_string(), offset = format!("{offset:#x}")),
        Error::Conflict { first, second, why } => {
            let reason = match why {
                Collision::SameRegion(region) => t!(lang, "mod-error-conflict-region", region = region.to_string()),
                Collision::CodeLayout { resized, other } => t!(lang, "mod-error-conflict-layout", resized = resized.to_string(), other = other.to_string()),
                Collision::FileTable => t!(lang, "mod-error-conflict-files"),
            };
            t!(lang, "mod-error-conflict", first = first.as_str(), second = second.as_str(), reason = reason)
        }
        Error::Bps(package, details) => t!(lang, "mod-error-bps", package = package.as_str(), details = details.as_str()),
        Error::BpsNeedsPlainRom(package) => t!(lang, "mod-error-bps-plain", package = package.as_str()),
    }
}
