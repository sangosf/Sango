//! Game-specific staged edits, without a frontend dependency.

use crate::save::Save;
use tango_gamesupport_common_dataview::model::edit::{GameEdit, Invalidation};

/// Clean the card list's anti-cheat state, or put it back
/// ([`Save::set_card_list_fixed`]).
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
