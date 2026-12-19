//! UI adaptation for headless build violations. Names, grouping, editor
//! placement, save policy, and localization stop here; the host receives only
//! opaque [`sango_gamesupport::BuildWarnings`] providers.

use crate::dataview::legality::BuildViolation as RawBuildViolation;
pub use crate::dataview::legality::BuildViolationKind;
use crate::i18n::t;

#[derive(Debug, Default)]
struct Names {
    chips: std::collections::HashMap<usize, String>,
}

impl Names {
    fn from_violations(violations: &[RawBuildViolation], assets: &dyn crate::dataview::rom::Assets) -> Self {
        let mut names = Self::default();
        for violation in violations {
            match violation {
                RawBuildViolation::Chip { id, .. } => {
                    if let Some(name) = assets.chip(*id).and_then(|info| info.name()) {
                        names.chips.entry(*id).or_insert(name);
                    }
                }
                RawBuildViolation::FolderNotFull { .. } => {}
            }
        }
        names
    }
}

#[derive(Debug)]
struct Warnings {
    violations: Vec<RawBuildViolation>,
    names: Names,
}

/// A card as a warning names it: its name, or its ID when it has none.
fn chip_label(lang: &unic_langid::LanguageIdentifier, id: usize, name: Option<&str>) -> String {
    name.map(str::to_owned)
        .unwrap_or_else(|| t!(lang, "build-card-unknown", id = id as i64))
}

pub fn violation_reason(lang: &unic_langid::LanguageIdentifier, kind: BuildViolationKind) -> String {
    match kind {
        BuildViolationKind::TooManyMegaChips { used, limit } => t!(
            lang,
            "build-violation-too-many-mega-cards",
            used = used as i64,
            limit = limit as i64
        ),
        BuildViolationKind::TooManyGigaChips { used, limit } => t!(
            lang,
            "build-violation-too-many-giga-cards",
            used = used as i64,
            limit = limit as i64
        ),
        BuildViolationKind::TooManyCustomCards { name, used, limit } => t!(
            lang,
            "build-violation-too-many-custom-cards",
            name = name,
            used = used as i64,
            limit = limit as i64
        ),
        BuildViolationKind::ChipIllegalForGame => t!(lang, "build-violation-chip-illegal-for-game"),
        BuildViolationKind::TooManyCopiesOfChip { used, limit } => t!(
            lang,
            "build-violation-too-many-copies-of-chip",
            used = used as i64,
            limit = limit as i64
        ),
    }
}

/// The single presentation boundary for legality text. Detailed reports pass
/// a subject; warnings attached to an already-labelled row pass `None`.
pub fn format_violation(lang: &unic_langid::LanguageIdentifier, subject: Option<&str>, reason: String) -> String {
    match subject.filter(|subject| !subject.is_empty()) {
        Some(subject) => t!(lang, "build-violation", subject = subject.to_string(), reason = reason),
        None => reason,
    }
}

/// The reason attached directly to one editor slot. It preserves useful
/// limit details while leaving the already-visible item label out.
pub fn slot_violation_reason(lang: &unic_langid::LanguageIdentifier, kind: BuildViolationKind) -> String {
    format_violation(lang, None, violation_reason(lang, kind))
}

/// Why the library can't add one more of a card, from the issues
/// `FolderUsage::chip_issues` found with that one addition counted. It
/// names what the folder holds now, without the hovered card.
pub fn library_add_reason(lang: &unic_langid::LanguageIdentifier, kind: BuildViolationKind) -> String {
    // Class totals name the class; a copy limit is about the hovered card.
    match kind {
        BuildViolationKind::TooManyMegaChips { used, limit } => t!(
            lang,
            "folder-cannot-add-mega-card-limit",
            current = used.saturating_sub(1) as i64,
            limit = limit as i64
        ),
        BuildViolationKind::TooManyGigaChips { used, limit } => t!(
            lang,
            "folder-cannot-add-giga-card-limit",
            current = used.saturating_sub(1) as i64,
            limit = limit as i64
        ),
        BuildViolationKind::TooManyCustomCards { name, used, limit } => t!(
            lang,
            "folder-cannot-add-custom-card-limit",
            name = name,
            current = used.saturating_sub(1) as i64,
            limit = limit as i64
        ),
        BuildViolationKind::TooManyCopiesOfChip { used, limit } => t!(
            lang,
            "folder-cannot-add-card-limit",
            current = used.saturating_sub(1) as i64,
            limit = limit as i64
        ),
        BuildViolationKind::ChipIllegalForGame => slot_violation_reason(lang, kind),
    }
}

pub fn folder_not_full(lang: &unic_langid::LanguageIdentifier, used: usize, required: usize) -> String {
    t!(
        lang,
        "build-violation-folder-not-full-cards",
        used = used as i64,
        required = required as i64
    )
}

fn group_by_kind<'a, K: Clone + PartialEq>(
    findings: impl IntoIterator<Item = (&'a RawBuildViolation, K)>,
) -> Vec<(K, Vec<&'a RawBuildViolation>)> {
    let mut groups: Vec<(K, Vec<&RawBuildViolation>)> = vec![];
    for (finding, kind) in findings {
        let group_idx = groups
            .iter()
            .position(|(grouped_kind, _)| grouped_kind == &kind)
            .unwrap_or_else(|| {
                groups.push((kind.clone(), vec![]));
                groups.len() - 1
            });
        groups[group_idx].1.push(finding);
    }
    groups
}

impl Warnings {
    fn new(violations: Vec<RawBuildViolation>, assets: &dyn crate::dataview::rom::Assets) -> Self {
        let names = Names::from_violations(&violations, assets);
        Self { violations, names }
    }

    fn chip_warnings(&self, lang: &unic_langid::LanguageIdentifier) -> Vec<String> {
        let mut findings = self
            .violations
            .iter()
            .filter(|violation| matches!(violation, RawBuildViolation::Chip { .. }))
            .collect::<Vec<_>>();
        findings.sort_by_key(|violation| match violation {
            RawBuildViolation::Chip { slot, id, .. } => (*id, *slot),
            _ => unreachable!("filtered to chip violations"),
        });
        group_by_kind(findings.into_iter().map(|violation| {
            let RawBuildViolation::Chip { kind, .. } = violation else {
                unreachable!("filtered to chip violations")
            };
            (violation, kind.clone())
        }))
        .into_iter()
        .map(|(kind, findings)| {
            let mut seen = std::collections::HashSet::new();
            let subject = findings
                .into_iter()
                .filter_map(|finding| {
                    let RawBuildViolation::Chip { id, .. } = finding else {
                        return None;
                    };
                    seen.insert(*id)
                        .then(|| chip_label(lang, *id, self.names.chips.get(id).map(String::as_str)))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format_violation(lang, Some(&subject), violation_reason(lang, kind))
        })
        .collect()
    }
}

impl sango_gamesupport::BuildWarnings for Warnings {
    fn format(&self, lang: &unic_langid::LanguageIdentifier) -> Vec<String> {
        let mut warnings = self
            .violations
            .iter()
            .filter_map(|violation| match violation {
                RawBuildViolation::FolderNotFull { used, required } => {
                    Some(folder_not_full(lang, *used, *required))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        warnings.extend(self.chip_warnings(lang));
        warnings
    }
}

fn violation_tab(violation: &RawBuildViolation) -> crate::editor::view::Tab {
    use crate::editor::view::Tab;

    match violation {
        RawBuildViolation::FolderNotFull { .. } | RawBuildViolation::Chip { .. } => Tab::Folder,
    }
}

/// Every localized shared-rule error belonging to one save-editor tab.
/// Keeping this beside [`Warnings`] means the tab tooltip uses the exact same
/// grouping, names, and translations as the in-match build warning.
pub fn tab_errors(
    lang: &unic_langid::LanguageIdentifier,
    tab: crate::editor::view::Tab,
    save: &crate::editor::Save,
    assets: &crate::editor::Assets,
) -> Vec<String> {
    let violations = crate::dataview::legality::violations(save, assets)
        .into_iter()
        .filter(|violation| violation_tab(violation) == tab)
        .collect();
    sango_gamesupport::BuildWarnings::format(&Warnings::new(violations, assets), lang)
}

fn report_metadata(violations: &[RawBuildViolation]) -> std::collections::HashSet<crate::editor::view::Tab> {
    let mut error_tabs = std::collections::HashSet::new();
    for violation in violations {
        error_tabs.insert(violation_tab(violation));
    }
    error_tabs
}

/// Adapt headless violations into save-editor-only metadata.
pub fn report(violations: &[RawBuildViolation]) -> crate::editor::BuildReport {
    crate::editor::BuildReport {
        error_tabs: report_metadata(violations),
    }
}

/// Build the shared warning provider independently of editor metadata.
pub fn warnings(
    save: &crate::editor::Save,
    assets: &crate::editor::Assets,
) -> Vec<sango_gamesupport::OpaqueBuildWarnings> {
    warnings_from_validation(&crate::dataview::legality::validate(save, assets).common, assets)
}

pub fn warnings_from_validation(
    violations: &[RawBuildViolation],
    assets: &crate::editor::Assets,
) -> Vec<sango_gamesupport::OpaqueBuildWarnings> {
    if violations.is_empty() {
        vec![]
    } else {
        vec![std::sync::Arc::new(Warnings::new(violations.to_vec(), assets)) as sango_gamesupport::OpaqueBuildWarnings]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sango_gamesupport::BuildWarnings as _;

    fn kinds() -> [BuildViolationKind; 5] {
        [
            BuildViolationKind::ChipIllegalForGame,
            BuildViolationKind::TooManyCopiesOfChip { used: 6, limit: 5 },
            BuildViolationKind::TooManyMegaChips { used: 6, limit: 5 },
            BuildViolationKind::TooManyGigaChips { used: 2, limit: 1 },
            BuildViolationKind::TooManyCustomCards { name: "Example Type".into(), used: 4, limit: 3 },
        ]
    }

    #[test]
    fn slot_warnings_omit_item_names_but_keep_details() {
        let english: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
        assert_eq!(
            format_violation(&english, Some("Shadow"), "Reason.".to_string()),
            "Shadow: Reason."
        );
        assert_eq!(format_violation(&english, None, "Reason.".to_string()), "Reason.");
        assert_eq!(
            violation_reason(&english, BuildViolationKind::TooManyCopiesOfChip { used: 1, limit: 0 }),
            "1 copy is installed; the limit is 0."
        );
        let english_texts: Vec<String> = kinds().into_iter().map(|kind| slot_violation_reason(&english, kind)).collect();
        assert_eq!(
            english_texts,
            [
                "Not legal for this game or version.",
                "6 copies are installed; the limit is 5.",
                "The folder contains 6 Mega cards; the limit is 5.",
                "The folder contains 2 Giga cards; the limit is 1.",
                "The folder contains 4 Example Type cards; the limit is 3.",
            ]
        );
    }

    /// The card-worded strings are en-US only for now; the rest have every
    /// language.
    #[test]
    fn every_supported_language_formats_the_translated_violations() {
        let english: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
        let translated = [
            BuildViolationKind::ChipIllegalForGame,
            BuildViolationKind::TooManyCopiesOfChip { used: 6, limit: 5 },
            BuildViolationKind::TooManyCustomCards { name: "Example Type".into(), used: 4, limit: 3 },
        ];
        let english_reasons = translated.clone().map(|kind| violation_reason(&english, kind));
        for language in [
            "de-DE", "es-419", "fr-FR", "ja-JP", "nl-NL", "pt-BR", "ru-RU", "vi-VN", "zh-CN", "zh-TW",
        ] {
            let language = language.parse().unwrap();
            for (kind, english_reason) in translated.iter().cloned().zip(&english_reasons) {
                assert_ne!(violation_reason(&language, kind), *english_reason);
            }
        }
    }

    #[test]
    fn editor_metadata_is_adapted_from_headless_violations() {
        let error_tabs = report_metadata(&[RawBuildViolation::FolderNotFull { used: 29, required: 30 }]);
        assert!(error_tabs.contains(&crate::editor::view::Tab::Folder));

        let error_tabs = report_metadata(&[RawBuildViolation::Chip {
            slot: 0,
            id: 1,
            kind: BuildViolationKind::TooManyCopiesOfChip { used: 6, limit: 5 },
        }]);
        assert!(error_tabs.contains(&crate::editor::view::Tab::Folder));

        assert!(report_metadata(&[]).is_empty());
    }

    #[test]
    fn chip_warnings_are_grouped_and_ordered_by_id() {
        let warnings = Warnings {
            violations: vec![
                RawBuildViolation::Chip {
                    slot: 0,
                    id: 2,
                    kind: BuildViolationKind::ChipIllegalForGame,
                },
                RawBuildViolation::Chip {
                    slot: 20,
                    id: 1,
                    kind: BuildViolationKind::TooManyCopiesOfChip { used: 6, limit: 5 },
                },
            ],
            names: Names {
                chips: [(1, "Cannon".to_string()), (2, "HiCannon".to_string())]
                    .into_iter()
                    .collect(),
            },
        };
        let english = "en-US".parse().unwrap();
        let warnings = warnings.format(&english);

        assert!(warnings[0].starts_with("Cannon:"));
        assert!(warnings[1].starts_with("HiCannon:"));
    }

    #[test]
    fn card_library_reason_counts_the_folder_without_the_hovered_card() {
        let english = "en-US".parse().unwrap();
        assert_eq!(
            library_add_reason(&english, BuildViolationKind::TooManyCopiesOfChip { used: 6, limit: 5 }),
            "Cannot add: the folder already contains 5; the limit is 5."
        );
        assert_eq!(
            library_add_reason(&english, BuildViolationKind::TooManyMegaChips { used: 6, limit: 5 }),
            "Cannot add: the folder already contains 5 Mega cards; the limit is 5."
        );
        assert_eq!(
            library_add_reason(&english, BuildViolationKind::TooManyGigaChips { used: 2, limit: 1 }),
            "Cannot add: the folder already contains 1 Giga card; the limit is 1."
        );
        assert_eq!(
            library_add_reason(&english, BuildViolationKind::TooManyCopiesOfChip { used: 2, limit: 1 }),
            "Cannot add: the folder already contains 1; the limit is 1."
        );
        assert_eq!(
            library_add_reason(
                &english,
                BuildViolationKind::TooManyCustomCards { name: "Example Type".into(), used: 4, limit: 3 }
            ),
            "Cannot add: the folder already contains 3 Example Type cards; the limit is 3."
        );
    }

    #[test]
    fn formatting_uses_the_language_passed_by_the_current_view() {
        let english = "en-US".parse().unwrap();
        let japanese = "ja-JP".parse().unwrap();
        let kind = BuildViolationKind::TooManyCopiesOfChip { used: 6, limit: 5 };

        assert_ne!(violation_reason(&english, kind.clone()), violation_reason(&japanese, kind));
    }
}
