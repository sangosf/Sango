//! Game-specific staged edits, without a frontend dependency.

use crate::save::Save;
use tango_gamesupport_common_dataview::model::edit::{GameEdit, Invalidation};

/// Clean the card list's and the owned abilities' anti-cheat state, or
/// put it back ([`Save::set_card_list_fixed`]).
#[derive(Debug)]
pub struct FixCardList(pub bool);

impl GameEdit for FixCardList {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_card_list_fixed(self.0);
        }
        Invalidation::default()
    }
}

/// Look at another folder: not an edit of the save's bytes, only which
/// folder the editor shows and edits ([`Save::set_viewed_folder`]).
#[derive(Debug)]
pub struct ViewFolder(pub usize);

impl GameEdit for ViewFolder {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_viewed_folder(self.0);
        }
        Invalidation::default()
    }
}

/// Make a folder the one battles use.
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

/// Pick the White Card set.
#[derive(Debug)]
pub struct SetWhiteCard(pub u8);

impl GameEdit for SetWhiteCard {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_white_card_set(self.0);
        }
        Invalidation::default()
    }
}

/// Equip a Mega Weapon (marking it owned).
#[derive(Debug)]
pub struct SetMegaWeapon(pub u16);

impl GameEdit for SetMegaWeapon {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_mega_weapon(self.0);
        }
        Invalidation::default()
    }
}

/// Set the equipped abilities, in order.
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

/// Put a Noise Card in a slot (100 empties it).
#[derive(Debug)]
pub struct SetNoiseCard {
    pub slot: usize,
    pub number: u16,
}

impl GameEdit for SetNoiseCard {
    fn apply(&self, model: &mut tango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        if let Some(save) = model.save.as_any_mut().downcast_mut::<Save>() {
            save.set_noise_card(self.slot, self.number);
        }
        Invalidation::default()
    }
}
