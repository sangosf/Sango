//! Game-specific staged edits, without a frontend dependency.

use crate::save::{ProfileNumber, ProfileText, Save, SaveCheck, FIRST_BROTHER_FOLDER, FOLDER_SIZE};
use tango_gamesupport_common_dataview::model::edit::{GameEdit, Invalidation};
use tango_gamesupport_common_dataview::rom::{Assets, ChipClass};

/// Make one of the game's anti-cheat checks pass or fail
/// ([`Save::set_check_clean`]).
#[derive(Debug)]
pub struct SetSaveCheck(pub SaveCheck, pub bool);

impl GameEdit for SetSaveCheck {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_check_clean(self.0, self.1);
        }
        Invalidation::default()
    }
}

/// Make the distribution cards' owner keys match the player ID, or not
/// ([`Save::set_owner_keys`]).
#[derive(Debug)]
pub struct SetOwnerKeys(pub bool);

impl GameEdit for SetOwnerKeys {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_owner_keys(self.0);
        }
        Invalidation::default()
    }
}

/// Set the equipped abilities, in order, the rest of the 20 slots empty
/// ([`Save::set_equipped_abilities`]).
#[derive(Debug)]
pub struct SetAbilities(pub Vec<u16>);

impl GameEdit for SetAbilities {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_equipped_abilities(&self.0);
        }
        Invalidation::default()
    }
}

/// Set the equipped Noise Cards, in order, the rest of the 5 slots
/// empty ([`Save::set_noise_cards`]).
#[derive(Debug)]
pub struct SetNoiseCards(pub Vec<u16>);

impl GameEdit for SetNoiseCards {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_noise_cards(&self.0);
        }
        Invalidation::default()
    }
}

/// Set a profile's text field ([`Save::set_profile_text`]).
#[derive(Debug)]
pub struct SetProfileText(pub usize, pub ProfileText, pub String);

impl GameEdit for SetProfileText {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_profile_text(self.0, self.1, &self.2);
        }
        Invalidation::default()
    }
}

/// Rename a folder ([`Save::set_folder_name`]).
#[derive(Debug)]
pub struct SetFolderName(pub usize, pub String);

impl GameEdit for SetFolderName {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_folder_name(self.0, &self.1);
        }
        Invalidation::default()
    }
}

/// Make a folder editable in the game, or not ([`Save::set_folder_checked`]).
#[derive(Debug)]
pub struct SetFolderChecked(pub usize, pub bool);

impl GameEdit for SetFolderChecked {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_folder_checked(self.0, self.1);
        }
        Invalidation::default()
    }
}

/// Equip a folder ([`Save::set_equipped_folder`]).
#[derive(Debug)]
pub struct EquipFolder(pub usize);

impl GameEdit for EquipFolder {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_equipped_folder(self.0);
        }
        Invalidation::default()
    }
}

/// Set a profile's number field ([`Save::set_profile_number`]).
#[derive(Debug)]
pub struct SetProfileNumber(pub usize, pub ProfileNumber, pub u16);

impl GameEdit for SetProfileNumber {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_profile_number(self.0, self.1, self.2);
        }
        Invalidation::default()
    }
}

/// Set a profile's Noise form ([`Save::set_profile_noise`]).
#[derive(Debug)]
pub struct SetProfileNoise(pub usize, pub u8);

impl GameEdit for SetProfileNoise {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_profile_noise(self.0, self.1);
        }
        Invalidation::default()
    }
}

/// Set a profile's Purpose ([`Save::set_profile_purpose`]).
#[derive(Debug)]
pub struct SetProfilePurpose(pub usize, pub u8);

impl GameEdit for SetProfilePurpose {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_profile_purpose(self.0, self.1);
        }
        Invalidation::default()
    }
}

/// Set profiles' White Card sets, (profile, set) pairs in one edit
/// ([`Save::set_profile_white_card`]).
#[derive(Debug)]
pub struct SetWhiteCards(pub Vec<(usize, u8)>);

impl GameEdit for SetWhiteCards {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            for &(profile, set) in &self.0 {
                save.set_profile_white_card(profile, set);
            }
        }
        Invalidation::default()
    }
}

/// A folder card's class; `None` for an empty slot or an unknown card.
fn card_class(assets: &dyn Assets, card: u16) -> Option<ChipClass> {
    (card != 0 && card != 0xffff)
        .then(|| assets.chip(card as usize).map(|c| c.class()))
        .flatten()
}

/// The Brother's Mega or Giga: the first of `class` in their folder.
pub fn brother_class_card(save: &Save, assets: &dyn Assets, brother: usize, class: ChipClass) -> Option<u16> {
    (0..FOLDER_SIZE)
        .map(|slot| save.folder_card(FIRST_BROTHER_FOLDER + brother, slot))
        .find(|&card| card_class(assets, card) == Some(class))
}

/// How many of `class` the Brother's folder holds past their first one.
pub fn brother_extra_class_cards(save: &Save, assets: &dyn Assets, brother: usize, class: ChipClass) -> usize {
    (0..FOLDER_SIZE)
        .map(|slot| save.folder_card(FIRST_BROTHER_FOLDER + brother, slot))
        .filter(|&card| card_class(assets, card) == Some(class))
        .count()
        .saturating_sub(1)
}

/// `cards` with `mega` in the first slot, `giga` in the second and no
/// other Mega or Giga. A card that has to leave one of those two slots
/// moves to the first slot that's empty after that, if there is one.
fn with_class_cards(
    mut cards: [u16; FOLDER_SIZE],
    mega: Option<u16>,
    giga: Option<u16>,
    class_of: impl Fn(u16) -> Option<ChipClass>,
) -> [u16; FOLDER_SIZE] {
    for card in cards.iter_mut() {
        if matches!(class_of(*card), Some(ChipClass::Mega | ChipClass::Giga)) {
            *card = 0;
        }
    }
    for (slot, card) in [(0, mega), (1, giga)] {
        let Some(card) = card else { continue };
        let displaced = std::mem::replace(&mut cards[slot], card);
        if displaced != 0 && displaced != 0xffff {
            if let Some(gap) = (2..FOLDER_SIZE).find(|&s| cards[s] == 0 || cards[s] == 0xffff) {
                cards[gap] = displaced;
            }
        }
    }
    cards
}

/// A change to a Brother's Mega and Giga. `None` keeps the card they
/// have, `Some(None)` removes it.
#[derive(Debug, Clone, Copy)]
pub struct BrotherClassCards {
    pub brother: usize,
    pub mega: Option<Option<u16>>,
    pub giga: Option<Option<u16>>,
}

/// Set Brothers' Mega and Giga, the first two slots of their folders,
/// clearing every other Mega and Giga out of those folders. Staged like
/// any edit, so it reaches the file on Save.
#[derive(Debug)]
pub struct SetBrotherClassCards(pub Vec<BrotherClassCards>);

impl GameEdit for SetBrotherClassCards {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        let assets = model.assets.as_ref();
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            for change in &self.0 {
                let folder = FIRST_BROTHER_FOLDER + change.brother;
                let mega = change
                    .mega
                    .unwrap_or_else(|| brother_class_card(save, assets, change.brother, ChipClass::Mega));
                let giga = change
                    .giga
                    .unwrap_or_else(|| brother_class_card(save, assets, change.brother, ChipClass::Giga));
                let cards = std::array::from_fn(|slot| save.folder_card(folder, slot));
                let cards = with_class_cards(cards, mega, giga, |card| card_class(assets, card));
                for (slot, card) in cards.into_iter().enumerate() {
                    save.set_folder_card(folder, slot, card);
                }
            }
        }
        Invalidation::default()
    }
}

/// Set the Purpose Card's order ([`Save::set_purpose_order`]).
#[derive(Debug)]
pub struct SetPurposeOrder(pub Vec<usize>);

impl GameEdit for SetPurposeOrder {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_purpose_order(&self.0);
        }
        Invalidation::default()
    }
}

/// The equipped abilities (empty slots dropped) after equipping `id` the
/// way the game does: an ability whose exclusive group isn't 0 takes the
/// place of the equipped one of its group; group 0 (HP, Mega and Giga
/// Class) stacks, and goes after the rest. `None` when there is no room.
pub fn with_ability(equipped: &[u16], id: u16, group: impl Fn(u16) -> u8) -> Option<Vec<u16>> {
    let mut out: Vec<u16> = equipped.iter().copied().filter(|&a| a != 0).collect();
    let g = group(id);
    if g != 0 {
        if let Some(i) = out.iter().position(|&a| group(a) == g) {
            out[i] = id;
            return Some(out);
        }
    }
    if out.len() >= crate::save::NUM_ABILITY_SLOTS {
        return None;
    }
    out.push(id);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_cards_take_the_first_slots_and_clear_the_others() {
        const STANDARD: u16 = 1;
        let class_of = |card: u16| match card {
            0 => None,
            10..=19 => Some(ChipClass::Mega),
            20..=29 => Some(ChipClass::Giga),
            _ => Some(ChipClass::Standard),
        };
        let mut cards = [STANDARD; FOLDER_SIZE];
        cards[5] = 11;
        cards[6] = 12;
        cards[7] = 21;
        let out = with_class_cards(cards, Some(13), Some(21), class_of);
        assert_eq!(&out[..2], &[13, 21]);
        assert_eq!(out[2..].iter().filter(|&&c| c == STANDARD).count(), 27, "no card was lost but the removed ones");
        assert_eq!(out[5..8], [STANDARD, STANDARD, 0], "the two moved Standards took the first gaps");

        // Removing leaves a Standard in the first slot where it is.
        let mut cards = [STANDARD; FOLDER_SIZE];
        cards[9] = 11;
        let out = with_class_cards(cards, None, None, class_of);
        assert_eq!(out[0], STANDARD);
        assert_eq!(out[9], 0);
    }

    #[test]
    fn an_ability_replaces_its_group_and_group_0_stacks() {
        // 0x3800/0x3892: UndrShrt (group 1); 0x3801: AirShoes (2); 0x3867: HP+50 (0).
        let group = |id: u16| match id {
            0x3800 | 0x3892 => 1,
            0x3801 => 2,
            _ => 0,
        };
        let equipped = [0x3801, 0, 0x3800, 0x3867];
        assert_eq!(
            with_ability(&equipped, 0x3892, group),
            Some(vec![0x3801, 0x3892, 0x3867]),
            "in the replaced one's place"
        );
        assert_eq!(
            with_ability(&equipped, 0x3867, group),
            Some(vec![0x3801, 0x3800, 0x3867, 0x3867])
        );
        assert_eq!(with_ability(&[0x3867; 20], 0x3867, group), None, "no room");
        assert_eq!(with_ability(&[0x3867; 20], 0x3801, group), None);
    }
}
