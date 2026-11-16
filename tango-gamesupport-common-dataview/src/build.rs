//! Headless build-legality rules for the shared folder editor.
//! The violations contain only domain data; frontends adapt them separately.

use crate::{rom, save};


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildViolationKind {
    ChipIllegalForGame,
    ChipCodeUnavailable,
    TooManyCopiesOfChip { used: usize, limit: usize },
    TooManyNaviChips { used: usize, limit: usize },
    TooManyMegaChips { used: usize, limit: usize },
    TooManyGigaChips { used: usize, limit: usize },
    TooManyDarkChips { used: usize, limit: usize },
    RegularChipExceedsMemory { used: u32, limit: u32 },
    TagChipsExceedMemory { used: u32, limit: u32 },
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
        code: save::ChipCode,
        kind: BuildViolationKind,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FolderSelections {
    pub regular: Option<usize>,
    pub tags: Option<[usize; 2]>,
}

pub struct FolderUsage {
    pub navi: usize,
    pub mega: usize,
    pub giga: usize,
    pub dark: usize,
    pub copies: std::collections::HashMap<usize, usize>,
}

fn chip_code_available(codes: impl IntoIterator<Item = char>, code: save::ChipCode) -> bool {
    codes
        .into_iter()
        .filter_map(save::ChipCode::from_char)
        .any(|available| available == code)
}

impl FolderUsage {
    pub fn scan(save: &dyn save::Save, assets: &dyn rom::Assets, folder_idx: usize) -> Self {
        use rom::ChipClass;
        let mut navi = 0;
        let mut mega = 0;
        let mut giga = 0;
        let mut dark = 0;
        let mut copies = std::collections::HashMap::new();
        if let Some(view) = save.view_chips() {
            for slot in 0..view.folder_size() {
                let Some(chip) = view.chip(folder_idx, slot) else {
                    continue;
                };
                *copies.entry(chip.id).or_insert(0) += 1;
                let Some(info) = assets.chip(chip.id) else {
                    continue;
                };
                if info.dark() {
                    dark += 1;
                    continue;
                }
                match info.class() {
                    ChipClass::Navi => navi += 1,
                    ChipClass::Mega => mega += 1,
                    ChipClass::Giga => giga += 1,
                    _ => {}
                }
            }
        }
        Self {
            navi,
            mega,
            giga,
            dark,
            copies,
        }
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
        if info.dark() {
            let used = self.dark + additional;
            if let Some(limit) = limits.dark_limit.filter(|&limit| used > limit) {
                issues.push(BuildViolationKind::TooManyDarkChips { used, limit });
            }
        } else {
            let issue = match info.class() {
                ChipClass::Navi => {
                    let used = self.navi + additional;
                    limits
                        .navi_limit
                        .filter(|&limit| used > limit)
                        .map(|limit| BuildViolationKind::TooManyNaviChips { used, limit })
                }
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
                _ => None,
            };
            if let Some(issue) = issue {
                issues.push(issue);
            }
        }
        issues
    }

    pub fn issues_for_slot(
        &self,
        save: &dyn save::Save,
        assets: &dyn rom::Assets,
        folder_idx: usize,
        slot: usize,
        limits: &save::FolderLimits,
        selections: FolderSelections,
    ) -> Vec<BuildViolationKind> {
        let Some(view) = save.view_chips() else {
            return vec![];
        };
        let Some(chip) = view.chip(folder_idx, slot) else {
            return vec![];
        };
        let mut issues = self.chip_issues(assets, chip.id, limits, 0);
        let Some(info) = assets.chip(chip.id) else {
            return issues;
        };
        if !chip_code_available(info.codes(), chip.code) {
            issues.push(BuildViolationKind::ChipCodeUnavailable);
        }
        let mb_at = |slot: usize| {
            view.chip(folder_idx, slot)
                .and_then(|chip| assets.chip(chip.id))
                .map_or(0u32, |chip| chip.mb() as u32)
        };
        if selections.regular == Some(slot) {
            if let Some(limit) = limits.reg_memory.map(u32::from) {
                let used = info.mb() as u32;
                if used > limit {
                    issues.push(BuildViolationKind::RegularChipExceedsMemory { used, limit });
                }
            }
        }
        if let Some(tags) = selections.tags.filter(|tags| tags.contains(&slot)) {
            if let Some(limit) = limits.tag_memory {
                let used = mb_at(tags[0]) + mb_at(tags[1]);
                if used > limit {
                    issues.push(BuildViolationKind::TagChipsExceedMemory { used, limit });
                }
            }
        }
        issues
    }
}

/// The rules folder `folder_idx` is built to: the navi's limits, or none
/// at all for a folder the game doesn't check
/// ([`save::ChipsView::folder_checked`]).
pub fn folder_limits(save: &dyn save::Save, assets: &dyn rom::Assets, folder_idx: usize) -> save::FolderLimits {
    if save.view_chips().is_some_and(|v| !v.folder_checked(folder_idx)) {
        return save::FolderLimits::default();
    }
    save.view_navi()
        .map(|navi| navi.limits_of_folder(assets, folder_idx))
        .unwrap_or_default()
}

pub fn folder_violations(save: &dyn save::Save, assets: &dyn rom::Assets) -> Vec<BuildViolation> {
    let Some(view) = save.view_chips() else {
        return vec![];
    };
    let folder_idx = view.equipped_folder_index();
    let folder_size = view.folder_size();
    let limits = folder_limits(save, assets, folder_idx);
    let usage = FolderUsage::scan(save, assets, folder_idx);
    let selections = FolderSelections {
        regular: view.regular_chip_index(folder_idx).flatten(),
        tags: view.tag_chip_indexes(folder_idx).flatten(),
    };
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
        for kind in usage.issues_for_slot(save, assets, folder_idx, slot, &limits, selections) {
            violations.push(BuildViolation::Chip {
                slot,
                id: chip.id,
                code: chip.code,
                kind,
            });
        }
    }
    violations
}

/// Run every shared legality check against one exact save and its
/// effective (already patch-overridden) ROM dataview.
pub fn violations(save: &dyn save::Save, assets: &dyn rom::Assets) -> Vec<BuildViolation> {
    folder_violations(save, assets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_code_must_be_in_the_chip_record() {
        assert!(chip_code_available(['A', 'B', '*'], save::ChipCode::A));
        assert!(chip_code_available(['A', 'B', '*'], save::ChipCode::Star));
        assert!(!chip_code_available(['A', 'B', '*'], save::ChipCode::C));
        assert!(!chip_code_available(['?'], save::ChipCode::Star));
    }
}

/// Common findings plus a game's own typed findings, without display state.
#[derive(Default)]
pub struct Validation {
    pub common: Vec<BuildViolation>,
    pub game: Option<Box<dyn std::any::Any + Send + Sync>>,
}
impl tango_gamesupport::Validation for Validation {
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
