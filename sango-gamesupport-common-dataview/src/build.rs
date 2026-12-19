//! Headless build-legality rules for the shared folder editor.
//! The violations contain only domain data; frontends adapt them separately.

use crate::{rom, save};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildViolationKind {
    ChipIllegalForGame,
    TooManyCopiesOfChip { used: usize, limit: usize },
    TooManyMegaChips { used: usize, limit: usize },
    TooManyGigaChips { used: usize, limit: usize },
    /// Over a package card type's folder limit.
    TooManyCustomCards { name: String, used: usize, limit: usize },
}

/// One headless legality finding. Subjects retain their save/ROM facts, but no
/// display names. Name snapshots, grouping, localization, and editor placement
/// belong to the consuming UI adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildViolation {
    FolderNotFull {
        used: usize,
        required: usize,
    },
    Chip {
        slot: usize,
        id: usize,
        kind: BuildViolationKind,
    },
}

pub struct FolderUsage {
    pub mega: usize,
    pub giga: usize,
    pub copies: std::collections::HashMap<usize, usize>,
    /// Package card types in the folder, by name.
    pub custom: std::collections::BTreeMap<String, usize>,
}

impl FolderUsage {
    pub fn scan(save: &dyn save::Save, assets: &dyn rom::Assets, folder_idx: usize) -> Self {
        use rom::ChipClass;
        let mut mega = 0;
        let mut giga = 0;
        let mut copies = std::collections::HashMap::new();
        let mut custom = std::collections::BTreeMap::new();
        if let Some(view) = save.view_chips(assets) {
            for slot in 0..view.folder_size() {
                let Some(chip) = view.chip(folder_idx, slot) else {
                    continue;
                };
                *copies.entry(chip.id).or_insert(0) += 1;
                let Some(info) = assets.chip(chip.id) else {
                    continue;
                };
                match info.class() {
                    ChipClass::Mega => mega += 1,
                    ChipClass::Giga => giga += 1,
                    ChipClass::Custom => {
                        if let Some(t) = info.card_type() {
                            *custom.entry(t.name.clone()).or_insert(0) += 1;
                        }
                    }
                    ChipClass::Standard => {}
                }
            }
        }
        Self { mega, giga, copies, custom }
    }

    pub fn chip_issues(
        &self,
        assets: &dyn rom::Assets,
        chip_id: usize,
        limits: &save::FolderLimits,
        additional: usize,
    ) -> Vec<BuildViolationKind> {
        use rom::ChipClass;
        let mut issues = vec![];
        if !limits.id_is_legal(assets, chip_id) {
            issues.push(BuildViolationKind::ChipIllegalForGame);
        }
        let Some(info) = assets.chip(chip_id) else {
            return issues;
        };
        let copies = self.copies.get(&chip_id).copied().unwrap_or(0) + additional;
        let copy_limit = (limits.max_copies)(info.as_ref());
        if copies > copy_limit {
            issues.push(BuildViolationKind::TooManyCopiesOfChip {
                used: copies,
                limit: copy_limit,
            });
        }
        let issue = match info.class() {
            ChipClass::Mega => {
                let used = self.mega + additional;
                limits
                    .mega_limit
                    .filter(|&limit| used > limit)
                    .map(|limit| BuildViolationKind::TooManyMegaChips { used, limit })
            }
            ChipClass::Giga => {
                let used = self.giga + additional;
                limits
                    .giga_limit
                    .filter(|&limit| used > limit)
                    .map(|limit| BuildViolationKind::TooManyGigaChips { used, limit })
            }
            ChipClass::Custom => info.card_type().filter(|_| limits.card_type_limits).and_then(|t| {
                let used = self.custom.get(&t.name).copied().unwrap_or(0) + additional;
                t.folder_limit
                    .filter(|&limit| used > limit)
                    .map(|limit| BuildViolationKind::TooManyCustomCards {
                        name: t.name.clone(),
                        used,
                        limit,
                    })
            }),
            ChipClass::Standard => None,
        };
        issues.extend(issue);
        issues
    }

    pub fn issues_for_slot(
        &self,
        save: &dyn save::Save,
        assets: &dyn rom::Assets,
        folder_idx: usize,
        slot: usize,
        limits: &save::FolderLimits,
    ) -> Vec<BuildViolationKind> {
        let Some(view) = save.view_chips(assets) else {
            return vec![];
        };
        let Some(chip) = view.chip(folder_idx, slot) else {
            return vec![];
        };
        self.chip_issues(assets, chip.id, limits, 0)
    }
}

/// The rules folder `folder_idx` is built to: the player's limits, or none
/// at all for a folder the game doesn't check
/// ([`save::ChipsView::folder_checked`]).
pub fn folder_limits(save: &dyn save::Save, assets: &dyn rom::Assets, folder_idx: usize) -> save::FolderLimits {
    if save.view_chips(assets).is_some_and(|v| !v.folder_checked(folder_idx)) {
        // The game's own checks skip such a folder, but its battle still
        // enforces the folder rules on a Mega or Giga DEF or tag card.
        let navi = save.view_navi();
        return save::FolderLimits {
            legal_ids: navi.as_ref().and_then(|navi| navi.unchecked_legal_ids(assets)),
            reg_tag_standard_only: navi.is_some_and(|navi| navi.limits_of_folder(assets, folder_idx).reg_tag_standard_only),
            ..Default::default()
        };
    }
    save.view_navi()
        .map(|navi| navi.limits_of_folder(assets, folder_idx))
        .unwrap_or_default()
}

pub fn folder_violations(save: &dyn save::Save, assets: &dyn rom::Assets) -> Vec<BuildViolation> {
    let Some(view) = save.view_chips(assets) else {
        return vec![];
    };
    let folder_idx = view.equipped_folder_index();
    let folder_size = view.folder_size();
    let limits = folder_limits(save, assets, folder_idx);
    let usage = FolderUsage::scan(save, assets, folder_idx);
    let mut violations = vec![];
    let used = (0..folder_size)
        .filter(|&slot| view.chip(folder_idx, slot).is_some())
        .count();
    if used < folder_size && view.folder_checked(folder_idx) {
        violations.push(BuildViolation::FolderNotFull {
            used,
            required: folder_size,
        });
    }
    for slot in 0..folder_size {
        let Some(chip) = view.chip(folder_idx, slot) else {
            continue;
        };
        for kind in usage.issues_for_slot(save, assets, folder_idx, slot, &limits) {
            violations.push(BuildViolation::Chip { slot, id: chip.id, kind });
        }
    }
    violations
}

/// Run every shared legality check against one exact save and its
/// effective (already patch-overridden) ROM dataview.
pub fn violations(save: &dyn save::Save, assets: &dyn rom::Assets) -> Vec<BuildViolation> {
    folder_violations(save, assets)
}

/// Common findings plus a game's own typed findings, without display state.
#[derive(Default)]
pub struct Validation {
    pub common: Vec<BuildViolation>,
    pub game: Option<Box<dyn std::any::Any + Send + Sync>>,
}
impl sango_gamesupport::Validation for Validation {
    fn is_empty(&self) -> bool {
        self.common.is_empty() && self.game.is_none()
    }
}
impl Validation {
    pub fn game<T: 'static>(&self) -> Option<&T> {
        self.game.as_ref()?.downcast_ref()
    }
}
pub fn validate(save: &dyn save::Save, assets: &dyn rom::Assets) -> Validation {
    Validation {
        common: if save.uses_common_rules() {
            violations(save, assets)
        } else {
            vec![]
        },
        game: save.game_violations(assets),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One card, of a package card type limited to 3 per folder.
    struct Dark(sango_gamesupport::CardType);
    impl rom::Chip for &Dark {
        fn name(&self) -> Option<String> {
            None
        }
        fn description(&self) -> Option<String> {
            None
        }
        fn icon(&self) -> image::RgbaImage {
            image::RgbaImage::new(1, 1)
        }
        fn image(&self) -> image::RgbaImage {
            image::RgbaImage::new(1, 1)
        }
        fn element(&self) -> usize {
            0
        }
        fn class(&self) -> rom::ChipClass {
            rom::ChipClass::Custom
        }
        fn attack_power(&self) -> u32 {
            0
        }
        fn library_sort_order(&self) -> Option<usize> {
            None
        }
        fn card_type(&self) -> Option<&sango_gamesupport::CardType> {
            Some(&self.0)
        }
    }
    impl rom::Assets for Dark {
        fn chip(&self, _id: usize) -> Option<Box<dyn rom::Chip + '_>> {
            Some(Box::new(self))
        }
    }

    #[test]
    fn a_card_type_limit_holds_only_in_a_checked_folder() {
        let assets = Dark(sango_gamesupport::CardType {
            name: "Example Type".into(),
            color: None,
            strip: false,
            separate_class: true,
            folder_limit: Some(3),
            copies: true,
            copy_limit: None,
            regular: true,
            tag: true,
            ids: vec![],
            byte: 0,
            mask: 0xff,
            values: vec![2],
            color_slot: None,
            brother_roulette: true,
        });
        let usage = FolderUsage {
            mega: 0,
            giga: 0,
            copies: Default::default(),
            custom: [("Example Type".to_string(), 3)].into(),
        };
        let legal = Some(vec![true; 2]);
        // A checked folder (the player's limits)...
        let checked = save::FolderLimits { card_type_limits: true, legal_ids: legal.clone(), ..Default::default() };
        assert_eq!(
            usage.chip_issues(&assets, 1, &checked, 1),
            [BuildViolationKind::TooManyCustomCards { name: "Example Type".into(), used: 4, limit: 3 }]
        );
        assert!(usage.chip_issues(&assets, 1, &checked, 0).is_empty());
        // ...and one the game doesn't check, such as a Transformation
        // Archive folder: no limit.
        let unchecked = save::FolderLimits { legal_ids: legal, ..Default::default() };
        assert!(usage.chip_issues(&assets, 1, &unchecked, 1).is_empty());
    }
}
