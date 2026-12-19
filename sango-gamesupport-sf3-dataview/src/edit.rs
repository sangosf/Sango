//! Game-specific staged edits, without a frontend dependency.

use crate::rom;
use crate::save::{
    BrotherSlot, MainMenuStar, ProfileNumber, ProfileText, Save, SaveCheck, Version, FIRST_BROTHER_FOLDER, FOLDER_SIZE,
};
use sango_gamesupport_common_dataview::model::edit::{GameEdit, Invalidation};
use sango_gamesupport_common_dataview::rom::{Assets, ChipClass};

/// Run `f` on the model's save when it is an SF3 one. None of these edits
/// changes frontend-derived art, so the answer is always
/// [`Invalidation::default`]. Takes the `save` field, not the whole model,
/// so an edit can hold `model.assets` while it runs.
fn on_save(
    save: &mut Box<dyn sango_gamesupport_common_dataview::save::Save + Send + Sync>,
    f: impl FnOnce(&mut Save),
) -> Invalidation {
    if let Some(save) = save.as_any_mut().downcast_mut::<Save>() {
        f(save);
    }
    Invalidation::default()
}

/// Defines a staged edit that calls [`Save`] setters: a `#[derive(Debug)]`
/// struct with `pub` fields, given as a tuple (`Name(T, U)`) or with no
/// fields at all (`Name`). Its `apply` binds the edit to the first closure
/// name and runs the body through [`on_save`] with the save bound to the
/// second, as a statement. Doc comments pass through to the struct.
macro_rules! save_edit {
    ($(#[$meta:meta])* $name:ident($($field:ty),+ $(,)?) => |$edit:ident, $save:ident| $body:expr) => {
        $(#[$meta])*
        #[derive(Debug)]
        pub struct $name($(pub $field),+);

        impl GameEdit for $name {
            fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
                let $edit = self;
                on_save(&mut model.save, |$save| {
                    $body;
                })
            }
        }
    };
    ($(#[$meta:meta])* $name:ident => |$save:ident| $body:expr) => {
        $(#[$meta])*
        #[derive(Debug)]
        pub struct $name;

        impl GameEdit for $name {
            fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
                on_save(&mut model.save, |$save| {
                    $body;
                })
            }
        }
    };
}

save_edit! {
    /// Make one of the game's anti-cheat checks pass or fail
    /// ([`Save::set_check_clean`]).
    SetSaveCheck(SaveCheck, bool) => |e, save| save.set_check_clean(e.0, e.1)
}

save_edit! {
    /// Set or clear the online match poweroff flag
    /// ([`Save::set_online_poweroff`]).
    SetOnlinePoweroff(bool) => |e, save| save.set_online_poweroff(e.0)
}

/// The most Zenny the game holds (`ZennyList_SetCount`).
pub const MAX_ZENNY: u32 = 999_999;

/// Set the Zenny, at most [`MAX_ZENNY`]. The Zenny check stays as it
/// was: passing if it passed, failing if it was marked as cheated.
#[derive(Debug)]
pub struct SetZenny(pub u32);

impl GameEdit for SetZenny {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        on_save(&mut model.save, |save| {
            let clean = save.check_clean(SaveCheck::Zenny);
            save.set_zenny(self.0.min(MAX_ZENNY));
            if !clean {
                save.set_check_clean(SaveCheck::Zenny, false);
            }
        })
    }
}

save_edit! {
    /// Set the play time in 1/60 s ticks ([`Save::set_play_time`]).
    SetPlayTime(u32) => |e, save| save.set_play_time(e.0)
}

save_edit! {
    /// Light a main menu star or put it out ([`Save::set_main_menu_star`]).
    SetMainMenuStar(MainMenuStar, bool) => |e, save| save.set_main_menu_star(e.0, e.1)
}

save_edit! {
    /// Make the distribution cards' owner keys match the player ID, or not
    /// ([`Save::set_owner_keys`]).
    SetOwnerKeys(bool) => |e, save| save.set_owner_keys(e.0)
}

save_edit! {
    /// Set the equipped abilities, in order, the rest of the 20 slots empty
    /// ([`Save::set_equipped_abilities`]).
    SetAbilities(Vec<u16>) => |e, save| save.set_equipped_abilities(&e.0)
}

save_edit! {
    /// Set the equipped Noise Cards, in order, the rest of the 5 slots
    /// empty ([`Save::set_noise_cards`]).
    SetNoiseCards(Vec<u16>) => |e, save| save.set_noise_cards(&e.0)
}

save_edit! {
    /// Set a profile's text field ([`Save::set_profile_text`]).
    SetProfileText(usize, ProfileText, String) => |e, save| save.set_profile_text(e.0, e.1, &e.2)
}

save_edit! {
    /// Rename a folder ([`Save::set_folder_name`]).
    SetFolderName(usize, String) => |e, save| save.set_folder_name(e.0, &e.1)
}

save_edit! {
    /// Make a folder editable in the game, or not ([`Save::set_folder_checked`]).
    SetFolderChecked(usize, bool) => |e, save| save.set_folder_checked(e.0, e.1)
}

save_edit! {
    /// Put a Transformation Archive on a folder, or take it off with 0
    /// ([`Save::set_folder_archive`]).
    SetFolderArchive(usize, u16) => |e, save| save.set_folder_archive(e.0, e.1)
}

save_edit! {
    /// Equip a folder ([`Save::set_equipped_folder`]).
    EquipFolder(usize) => |e, save| save.set_equipped_folder(e.0)
}

save_edit! {
    /// Set a profile's number field ([`Save::set_profile_number`]).
    SetProfileNumber(usize, ProfileNumber, u16) => |e, save| save.set_profile_number(e.0, e.1, e.2)
}

save_edit! {
    /// Set a profile's Noise form ([`Save::set_profile_noise`]).
    SetProfileNoise(usize, u8) => |e, save| save.set_profile_noise(e.0, e.1)
}

save_edit! {
    /// Change the kind of a Brother slot ([`Save::set_brother_kind`]).
    SetBrotherKind(usize, BrotherSlot) => |e, save| save.set_brother_kind(e.0, e.1)
}

save_edit! {
    /// Pick a server slot's server ([`Save::set_brother_server`]).
    SetBrotherServer(usize, u8) => |e, save| save.set_brother_server(e.0, e.1)
}

save_edit! {
    /// Pick an Opponent Noise slot's record ([`Save::set_brother_opponent_noise`]).
    SetBrotherOpponentNoise(usize, usize) => |e, save| save.set_brother_opponent_noise(e.0, e.1)
}

save_edit! {
    /// Turn the Noise Card switch on or off ([`Save::set_noise_cards_on`]).
    SetNoiseCardsOn(bool) => |e, save| save.set_noise_cards_on(e.0)
}

save_edit! {
    /// Turn the Purpose Card switch on or off ([`Save::set_purposes_on`]).
    SetPurposesOn(bool) => |e, save| save.set_purposes_on(e.0)
}

save_edit! {
    /// Turn Mega Man's White Card off or back on
    /// ([`Save::set_player_white_card_on`]).
    SetPlayerWhiteCardOn(bool) => |e, save| save.set_player_white_card_on(e.0)
}

save_edit! {
    /// Turn Brother slot n's card on or off in folders
    /// ([`Save::set_brother_card_on`]).
    SetBrotherCardOn(usize, bool) => |e, save| save.set_brother_card_on(e.0, e.1)
}

/// Turn the cards of Brother slots `.0` on or off in folders at once
/// ([`Save::set_brother_card_on`]): the Folder tab's row for Brothers
/// alike.
#[derive(Debug)]
pub struct SetBrotherCardsOn(pub Vec<usize>, pub bool);

impl GameEdit for SetBrotherCardsOn {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        on_save(&mut model.save, |save| {
            for &slot in &self.0 {
                save.set_brother_card_on(slot, self.1);
            }
        })
    }
}

save_edit! {
    /// Set the battle camera mode ([`Save::set_battle_camera`]).
    SetBattleCamera(u8) => |e, save| save.set_battle_camera(e.0)
}

save_edit! {
    /// Set how many of a Sub Card the save holds ([`Save::set_sub_card_count`]).
    SetSubCardCount(usize, u8) => |e, save| save.set_sub_card_count(e.0, e.1)
}

save_edit! {
    /// Set item list 2's item `n`'s count ([`Save::set_key_item_count`]).
    SetKeyItemCount(usize, u8) => |e, save| save.set_key_item_count(e.0, e.1)
}

save_edit! {
    /// Set a profile's time for a boss ([`Save::set_boss_time`]): profile,
    /// boss record, packed time.
    SetBossTime(usize, u16, u32) => |e, save| save.set_boss_time(e.0, e.1, e.2)
}

/// Set Mega Man's and all 6 Brother slots' times for these bosses to one
/// time ([`Save::set_boss_time`]): boss records, packed time.
#[derive(Debug)]
pub struct SetAllBossTimes(pub Vec<u16>, pub u32);

impl GameEdit for SetAllBossTimes {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        on_save(&mut model.save, |save| {
            for profile in 0..crate::save::NUM_PROFILES {
                for &record in &self.0 {
                    save.set_boss_time(profile, record, self.1);
                }
            }
        })
    }
}

save_edit! {
    /// Show a boss on the Record screen, or not ([`Save::set_boss_record_shown`]).
    SetBossRecordShown(u16, bool) => |e, save| save.set_boss_record_shown(e.0, e.1)
}

save_edit! {
    /// Keep an Opponent Noise record, or not ([`Save::set_opponent_noise_owned`]).
    SetOpponentNoiseOwned(usize, bool) => |e, save| save.set_opponent_noise_owned(e.0, e.1)
}

save_edit! {
    /// Rename an Opponent Noise record ([`Save::set_opponent_noise_name`]).
    SetOpponentNoiseName(usize, String) => |e, save| save.set_opponent_noise_name(e.0, &e.1)
}

save_edit! {
    /// Set an Opponent Noise record's Noise form ([`Save::set_opponent_noise_form`]).
    SetOpponentNoiseForm(usize, u8) => |e, save| save.set_opponent_noise_form(e.0, e.1)
}

save_edit! {
    /// Set an Opponent Noise record's White Card set ([`Save::set_opponent_noise_white_card`]).
    SetOpponentNoiseWhiteCard(usize, u8) => |e, save| save.set_opponent_noise_white_card(e.0, e.1)
}

save_edit! {
    /// Set a Brother's team byte ([`Save::set_profile_team_bonus`]).
    SetProfileTeamBonus(usize, bool) => |e, save| save.set_profile_team_bonus(e.0, e.1)
}

save_edit! {
    /// Write a profile's team emblem from [`crate::save::EMBLEM_SIZE`] RGBA pixels
    /// ([`Save::set_profile_emblem_rgba`]; checked before it's sent).
    SetProfileEmblem(usize, Vec<u8>) => |e, save| {
        let _ = save.set_profile_emblem_rgba(e.0, &e.1);
    }
}

/// Paste a [`Save::copy_brother`] copy into each of the slots in turn
/// ([`Save::paste_brother`]); one it can't go in (a 4th server) is
/// skipped.
#[derive(Debug)]
pub struct PasteBrother(pub Vec<usize>, pub std::sync::Arc<Vec<u8>>);

impl GameEdit for PasteBrother {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        on_save(&mut model.save, |save| {
            for &slot in &self.0 {
                save.paste_brother(slot, &self.1);
            }
        })
    }
}

save_edit! {
    /// Put every real Brother on Mega Man's team
    /// ([`Save::put_brothers_on_team`]).
    PutBrothersOnTeam => |save| save.put_brothers_on_team()
}

save_edit! {
    /// Set a profile's game version ([`Save::set_profile_version`]).
    SetProfileVersion(usize, Version) => |e, save| save.set_profile_version(e.0, e.1)
}

save_edit! {
    /// Set a profile's team logo number ([`Save::set_profile_logo`]).
    SetProfileLogo(usize, u8) => |e, save| save.set_profile_logo(e.0, e.1)
}

save_edit! {
    /// Make a character an NPC Brother or not ([`Save::set_npc_brother`]).
    SetNpcBrother(u32, bool) => |e, save| save.set_npc_brother(e.0, e.1)
}

save_edit! {
    /// Set an NPC Brother's help quest flag ([`Save::set_help_quest_done`]).
    SetHelpQuestDone(usize, bool) => |e, save| save.set_help_quest_done(e.0, e.1)
}

save_edit! {
    /// Set the Brother battles' Link Power ([`Save::set_brother_battle_link_power`]).
    SetBrotherBattleLinkPower(u8) => |e, save| save.set_brother_battle_link_power(e.0)
}

save_edit! {
    /// Set a profile's Purpose ([`Save::set_profile_purpose`]).
    SetProfilePurpose(usize, u8) => |e, save| save.set_profile_purpose(e.0, e.1)
}

/// Set profiles' Purposes, (profile, Purpose) pairs in one edit
/// ([`Save::set_profile_purpose`]).
#[derive(Debug)]
pub struct SetProfilePurposes(pub Vec<(usize, u8)>);

impl GameEdit for SetProfilePurposes {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        on_save(&mut model.save, |save| {
            for &(profile, purpose) in &self.0 {
                save.set_profile_purpose(profile, purpose);
            }
        })
    }
}

/// Set profiles' White Card sets, (profile, set) pairs in one edit
/// ([`Save::set_profile_white_card`]).
#[derive(Debug)]
pub struct SetWhiteCards(pub Vec<(usize, u8)>);

impl GameEdit for SetWhiteCards {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        on_save(&mut model.save, |save| {
            for &(profile, set) in &self.0 {
                save.set_profile_white_card(profile, set);
            }
        })
    }
}

/// Whether a folder slot holds no card (0, or 0xffff as some saves have
/// it).
fn is_empty_card(card: u16) -> bool {
    card == 0 || card == 0xffff
}

/// Whether a card's class is Mega or Giga.
fn is_mega_or_giga(class: Option<ChipClass>) -> bool {
    matches!(class, Some(ChipClass::Mega | ChipClass::Giga))
}

/// A folder card's class; `None` for an empty slot or an unknown card.
fn card_class(assets: &dyn Assets, card: u16) -> Option<ChipClass> {
    (!is_empty_card(card))
        .then(|| assets.chip(card as usize).map(|c| c.class()))
        .flatten()
}

/// Brother `brother`'s (0-5) folder cards of `class`, in folder order.
fn brother_cards_of_class<'a>(
    save: &'a Save,
    assets: &'a dyn Assets,
    brother: usize,
    class: ChipClass,
) -> impl Iterator<Item = u16> + 'a {
    (0..FOLDER_SIZE)
        .map(move |slot| save.folder_card(FIRST_BROTHER_FOLDER + brother, slot))
        .filter(move |&card| card_class(assets, card) == Some(class))
}

/// The Brother's Mega or Giga: the first of `class` in their folder.
pub fn brother_class_card(save: &Save, assets: &dyn Assets, brother: usize, class: ChipClass) -> Option<u16> {
    brother_cards_of_class(save, assets, brother, class).next()
}

/// How many of `class` the Brother's folder holds past their first one.
pub fn brother_extra_class_cards(save: &Save, assets: &dyn Assets, brother: usize, class: ChipClass) -> usize {
    brother_cards_of_class(save, assets, brother, class).count().saturating_sub(1)
}

/// A version-exclusive Giga requires a Brother of its edition in the slot.
pub fn brother_can_hold(save: &Save, assets: &dyn Assets, brother: usize, card: usize) -> bool {
    let Some(cart) = assets.underlying_any().downcast_ref::<rom::Assets>() else {
        return assets.chip_is_legal(card);
    };
    let profile = brother + 1;
    let version = save.profile_version(profile);
    match cart.exclusive_giga_version(card) {
        Some(required) => save.brother_slot(profile) == BrotherSlot::Brother && version == required,
        None => cart.card_is_legal_for(card, version.byte()),
    }
}

/// How many Gigas of the other version than the Brother plays their
/// folder holds, none while a package lets folders take either version's
/// Gigas ([`rom::Assets::card_is_legal_for`]).
pub fn brother_opposing_gigas(save: &Save, assets: &dyn Assets, brother: usize) -> usize {
    let Some(cart) = assets.underlying_any().downcast_ref::<rom::Assets>() else {
        return 0;
    };
    let version = save.profile_version(brother + 1).byte();
    brother_cards_of_class(save, assets, brother, ChipClass::Giga)
        .filter(|&card| cart.card_version(card as usize).is_some_and(|v| v != 0xff && v != version))
        .filter(|&card| !cart.card_is_legal_for(card as usize, version))
        .count()
}

/// `cards` with the first card of `class`, the one Simple mode shows,
/// changed to `card`, or removed; every other Mega and Giga stays. With no
/// card of `class` yet, `card` goes to slot `home`, or if a Mega or Giga
/// sits there to the first empty slot, else over a Standard card. A card
/// it pushes out moves to the first empty slot, if there is one.
fn with_class_card(
    mut cards: [u16; FOLDER_SIZE],
    class: ChipClass,
    card: Option<u16>,
    home: usize,
    class_of: &impl Fn(u16) -> Option<ChipClass>,
) -> [u16; FOLDER_SIZE] {
    let first = cards.iter().position(|&c| class_of(c) == Some(class));
    let Some(card) = card else {
        if let Some(slot) = first {
            cards[slot] = 0;
        }
        return cards;
    };
    if let Some(slot) = first {
        // Already further down the folder: they trade places.
        if let Some(copy) = cards.iter().position(|&c| c == card) {
            cards[copy] = cards[slot];
        }
        cards[slot] = card;
        return cards;
    }
    let empty = is_empty_card;
    let taken = |c: u16| is_mega_or_giga(class_of(c));
    let target = if !taken(cards[home]) {
        Some(home)
    } else {
        let find = |test: &dyn Fn(u16) -> bool| cards.iter().position(|&c| test(c));
        find(&empty).or_else(|| find(&|c| !taken(c)))
    };
    let Some(target) = target else { return cards };
    let pushed_out = std::mem::replace(&mut cards[target], card);
    if !empty(pushed_out) {
        if let Some(gap) = cards.iter().position(|&c| empty(c)) {
            cards[gap] = pushed_out;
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

/// Folder `folder`'s 30 cards, in slot order.
fn folder_cards(save: &Save, folder: usize) -> [u16; FOLDER_SIZE] {
    std::array::from_fn(|slot| save.folder_card(folder, slot))
}

/// Write `cards` over folder `folder`, slot 0 first.
fn set_folder_cards(save: &mut Save, folder: usize, cards: [u16; FOLDER_SIZE]) {
    for (slot, card) in cards.into_iter().enumerate() {
        save.set_folder_card(folder, slot, card);
    }
}

/// The slot the first Mega (0) or Giga (1) of a Brother's folder goes to
/// when the folder has none of that class yet.
fn class_home(class: ChipClass) -> usize {
    if class == ChipClass::Mega {
        0
    } else {
        1
    }
}

/// Change Brothers' Mega and Giga, the first of each in their folders,
/// leaving any others alone.
#[derive(Debug)]
pub struct SetBrotherClassCards(pub Vec<BrotherClassCards>);

impl GameEdit for SetBrotherClassCards {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        let assets = model.assets.as_ref();
        let class_of = |card: u16| card_class(assets, card);
        on_save(&mut model.save, |save| {
            for change in &self.0 {
                let folder = FIRST_BROTHER_FOLDER + change.brother;
                let mut cards = folder_cards(save, folder);
                if let Some(card) = change.mega {
                    cards = with_class_card(cards, ChipClass::Mega, card, class_home(ChipClass::Mega), &class_of);
                }
                if let Some(card) = change.giga {
                    cards = with_class_card(cards, ChipClass::Giga, card, class_home(ChipClass::Giga), &class_of);
                }
                set_folder_cards(save, folder, cards);
            }
        })
    }
}

/// The Brother's cards of `class`, in folder order.
pub fn brother_class_cards(save: &Save, assets: &dyn Assets, brother: usize, class: ChipClass) -> Vec<u16> {
    brother_cards_of_class(save, assets, brother, class).collect()
}

/// Whether a Brother's folder with `megas` Megas and `gigas` Gigas can
/// legitimately take one more of `class` (at best 10 Megas with 4 Gigas,
/// or 8 with 5).
pub fn brother_can_add_class(megas: usize, gigas: usize, class: ChipClass) -> bool {
    let (megas, gigas) = match class {
        ChipClass::Mega => (megas + 1, gigas),
        ChipClass::Giga => (megas, gigas + 1),
        _ => return false,
    };
    let (mega_limit, giga_limit) = crate::save::legit_class_limits(megas, gigas);
    megas <= mega_limit && gigas <= giga_limit
}

/// `cards` with Mega or Giga `card` added: where the first of its class
/// goes ([`with_class_card`]) when there's none yet, else in the first
/// empty slot or over a Standard card. Unchanged if it's there already.
fn with_added_class_card(
    mut cards: [u16; FOLDER_SIZE],
    card: u16,
    copies: bool,
    class_of: &impl Fn(u16) -> Option<ChipClass>,
) -> [u16; FOLDER_SIZE] {
    let class = match class_of(card) {
        Some(class @ (ChipClass::Mega | ChipClass::Giga)) => class,
        _ => return cards,
    };
    if cards.contains(&card) && !copies {
        return cards;
    }
    if !cards.iter().any(|&c| class_of(c) == Some(class)) {
        let home = class_home(class);
        return with_class_card(cards, class, Some(card), home, class_of);
    }
    let empty = is_empty_card;
    let taken = |c: u16| is_mega_or_giga(class_of(c));
    let target = cards.iter().position(|&c| empty(c)).or_else(|| cards.iter().position(|&c| !taken(c)));
    if let Some(target) = target {
        cards[target] = card;
    }
    cards
}

/// Give Brothers a Mega or Giga each, (brother, card) pairs
/// ([`with_added_class_card`]); every other card of theirs stays. With
/// `copies` (the Debug tab's Ignore editor limits) a Brother who has the
/// card already gets another copy.
#[derive(Debug)]
pub struct AddBrotherClassCards {
    pub cards: Vec<(usize, u16)>,
    pub copies: bool,
}

impl GameEdit for AddBrotherClassCards {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        let assets = model.assets.as_ref();
        let class_of = |card: u16| card_class(assets, card);
        on_save(&mut model.save, |save| {
            for &(brother, card) in &self.cards {
                let folder = FIRST_BROTHER_FOLDER + brother;
                let cards = with_added_class_card(folder_cards(save, folder), card, self.copies, &class_of);
                set_folder_cards(save, folder, cards);
            }
        })
    }
}

/// Take cards out of Brothers' folders, (brother, card) pairs: the last
/// copy of each, or with `every_copy` every slot holding it.
#[derive(Debug)]
pub struct RemoveBrotherCards {
    pub cards: Vec<(usize, u16)>,
    pub every_copy: bool,
}

impl GameEdit for RemoveBrotherCards {
    fn apply(&self, model: &mut sango_gamesupport_common_dataview::model::SaveModel) -> Invalidation {
        on_save(&mut model.save, |save| {
            for &(brother, card) in &self.cards {
                let folder = FIRST_BROTHER_FOLDER + brother;
                for slot in (0..FOLDER_SIZE).rev() {
                    if save.folder_card(folder, slot) == card {
                        save.set_folder_card(folder, slot, 0);
                        if !self.every_copy {
                            break;
                        }
                    }
                }
            }
        })
    }
}

save_edit! {
    /// Set the Purpose Card's order ([`Save::set_purpose_order`]).
    SetPurposeOrder(Vec<usize>) => |e, save| save.set_purpose_order(&e.0)
}

/// `out` with `id` in place of the first entry `same` picks (when there is
/// a `same`), else with `id` added at the end; `None` when `out` already
/// holds `room` entries.
fn replace_or_push(mut out: Vec<u16>, id: u16, same: Option<impl Fn(u16) -> bool>, room: usize) -> Option<Vec<u16>> {
    if let Some(same) = same {
        if let Some(i) = out.iter().position(|&a| same(a)) {
            out[i] = id;
            return Some(out);
        }
    }
    if out.len() >= room {
        return None;
    }
    out.push(id);
    Some(out)
}

/// The equipped abilities (empty slots dropped) after equipping `id` the
/// way the game does: an ability whose exclusive group isn't 0 takes the
/// place of the equipped one of its group; group 0 (HP, Mega and Giga
/// Class) stacks, and goes after the rest. `None` when there is no room.
pub fn with_ability(equipped: &[u16], id: u16, group: impl Fn(u16) -> u8) -> Option<Vec<u16>> {
    let out: Vec<u16> = equipped.iter().copied().filter(|&a| a != 0).collect();
    let g = group(id);
    replace_or_push(out, id, (g != 0).then_some(|a: u16| group(a) == g), crate::save::NUM_ABILITY_SLOTS)
}

/// The equipped Noise Cards (empty slots dropped) after equipping
/// `number` the way the game does: a card takes the place of the
/// equipped one of its suit and rank (`key`), the Jokers sharing one; a
/// card whose `key` is `None` only adds. `None` when there is no room.
pub fn with_noise_card(equipped: &[u16], number: u16, key: impl Fn(u16) -> Option<(u8, u8)>) -> Option<Vec<u16>> {
    let k = key(number);
    replace_or_push(equipped.to_vec(), number, k.map(|k| move |n: u16| key(n) == Some(k)), crate::save::NUM_NOISE_SLOTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs SF3_ROM and SF3_SAVE"]
    fn exclusive_gigas_require_matching_brother_slots() {
        let read = |name| std::fs::read(std::env::var(name).unwrap()).unwrap();
        let assets = rom::Assets::new(&rom::CRRE_00, read("SF3_ROM"));
        let mut save = Save::new(&read("SF3_SAVE")).unwrap();
        for (edition, card, other) in [(Version::BlackAce, 0x0c4, 0x0c9), (Version::RedJoker, 0x0c9, 0x0c4)] {
            save.set_profile_version(1, edition);
            for kind in [BrotherSlot::Empty, BrotherSlot::Server(1), BrotherSlot::OpponentNoise(0)] {
                save.set_brother_kind(1, kind);
                assert!(!brother_can_hold(&save, &assets, 0, card), "{edition:?}, {kind:?}");
                assert!(brother_can_hold(&save, &assets, 0, 0x001), "{kind:?}");
            }
            save.set_brother_kind(1, BrotherSlot::Brother);
            assert!(brother_can_hold(&save, &assets, 0, card), "{edition:?}");
            assert!(!brother_can_hold(&save, &assets, 0, other), "{edition:?}");
        }
    }

    /// The RJ US dumps in `SF3_SAVE_DIR` against the cart in `SF3_ROM`: a
    /// Brother's folder takes the Gigas of the version they play, and a
    /// Brother switched to the other version has their Giga flagged.
    #[test]
    #[ignore = "needs SF3_ROM and SF3_SAVE_DIR"]
    fn brother_gigas_follow_their_version() {
        let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap());
        let path = std::path::Path::new(&std::env::var("SF3_SAVE_DIR").unwrap()).join("rj_us_libra.sav");
        let mut save = Save::new(&std::fs::read(path).unwrap()).unwrap();
        for brother in 0..crate::save::NUM_BROTHER_FOLDERS {
            let version = save.profile_version(brother + 1);
            let giga = brother_class_card(&save, &cart, brother, ChipClass::Giga);
            eprintln!("Brother {}: {version:?}, Giga {giga:x?}", brother + 1);
            let (own, other) = if version == Version::BlackAce { (0x0c4, 0x0c9) } else { (0x0c9, 0x0c4) };
            assert!(brother_can_hold(&save, &cart, brother, own) && !brother_can_hold(&save, &cart, brother, other));
            assert!(brother_can_hold(&save, &cart, brother, 0x001));
        }
        // Brother 1 with a Giga of their version, then switched.
        set_folder_cards(&mut save, FIRST_BROTHER_FOLDER, [0; FOLDER_SIZE]);
        let giga = if save.profile_version(1) == Version::BlackAce { 0x0c4 } else { 0x0c9 };
        save.set_folder_card(FIRST_BROTHER_FOLDER, 0, giga);
        assert_eq!(brother_opposing_gigas(&save, &cart, 0), 0);
        let other = if save.profile_version(1) == Version::BlackAce { Version::RedJoker } else { Version::BlackAce };
        save.set_profile_version(1, other);
        assert_eq!(brother_opposing_gigas(&save, &cart, 0), 1);
    }

    #[test]
    fn an_added_class_card_takes_an_empty_slot_or_a_standard() {
        const STANDARD: u16 = 1;
        let class_of = |card: u16| match card {
            0 => None,
            10..=19 => Some(ChipClass::Mega),
            20..=29 => Some(ChipClass::Giga),
            _ => Some(ChipClass::Standard),
        };
        let mut cards = [STANDARD; FOLDER_SIZE];
        let out = with_added_class_card(cards, 11, false, &class_of);
        assert_eq!(out[0], 11, "the first Mega goes home");
        let out = with_added_class_card(out, 21, false, &class_of);
        assert_eq!(out[..2], [11, 21], "the first Giga goes home");
        let out = with_added_class_card(out, 12, false, &class_of);
        assert_eq!(out[..3], [11, 21, 12], "a second Mega over a Standard");
        assert_eq!(with_added_class_card(out, 12, false, &class_of), out, "no second copy");
        assert_eq!(with_added_class_card(out, 12, true, &class_of).iter().filter(|&&c| c == 12).count(), 2, "unless asked");
        cards = out;
        cards[20] = 0;
        let out = with_added_class_card(cards, 22, false, &class_of);
        assert_eq!((out[3], out[20]), (STANDARD, 22), "an empty slot first");
        assert_eq!(with_added_class_card(cards, STANDARD, false, &class_of), cards, "only Megas and Gigas");
    }

    #[test]
    fn brother_class_limits_are_the_legit_ones() {
        assert!(brother_can_add_class(9, 4, ChipClass::Mega));
        assert!(!brother_can_add_class(10, 4, ChipClass::Mega));
        assert!(!brother_can_add_class(8, 5, ChipClass::Mega));
        assert!(brother_can_add_class(8, 4, ChipClass::Giga));
        assert!(!brother_can_add_class(9, 4, ChipClass::Giga));
        assert!(!brother_can_add_class(0, 5, ChipClass::Giga));
        assert!(!brother_can_add_class(0, 0, ChipClass::Standard));
    }

    #[test]
    fn a_class_card_change_leaves_the_other_megas_and_gigas() {
        const STANDARD: u16 = 1;
        let class_of = |card: u16| match card {
            0 => None,
            10..=19 => Some(ChipClass::Mega),
            20..=29 => Some(ChipClass::Giga),
            _ => Some(ChipClass::Standard),
        };
        let mega = |cards, card| with_class_card(cards, ChipClass::Mega, card, 0, &class_of);
        let giga = |cards, card| with_class_card(cards, ChipClass::Giga, card, 1, &class_of);

        let mut cards = [STANDARD; FOLDER_SIZE];
        cards[5] = 11;
        cards[6] = 12;
        cards[7] = 21;

        let out = mega(cards, Some(13));
        assert_eq!(out[5..8], [13, 12, 21], "the first Mega changes where it is");
        assert_eq!(out[0], STANDARD);

        let out = mega(cards, Some(12));
        assert_eq!(out[5..7], [12, 11], "a card further down trades places");

        let out = mega(cards, None);
        assert_eq!(out[5..8], [0, 12, 21], "only the first goes");

        // With none of the class, the card takes its slot; the card there
        // moves to a gap.
        let mut cards = [STANDARD; FOLDER_SIZE];
        cards[9] = 0;
        let out = giga(cards, Some(21));
        assert_eq!((out[1], out[9]), (21, STANDARD));
        let out = mega(out, Some(11));
        assert_eq!(out[0], 11);
        assert_eq!(out.iter().filter(|&&c| c == STANDARD).count(), 28, "the full folder lost one Standard");

        // A Giga in the Mega's slot stays.
        let mut cards = [STANDARD; FOLDER_SIZE];
        cards[0] = 21;
        cards[4] = 0;
        let out = mega(cards, Some(11));
        assert_eq!((out[0], out[4]), (21, 11));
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

    #[test]
    fn a_noise_card_replaces_its_suit_and_rank() {
        // 0 and 12: ♥ 1; 1: ♥ 2; 13: ♦ 1; 95, 96: Jokers; 97: none.
        let key = |n: u16| match n {
            0 | 12 => Some((0, 1)),
            1 => Some((0, 2)),
            13 => Some((1, 1)),
            95 | 96 => Some((4, 0)),
            _ => None,
        };
        let equipped = [1, 0, 95];
        assert_eq!(with_noise_card(&equipped, 12, key), Some(vec![1, 12, 95]), "in the replaced one's place");
        assert_eq!(with_noise_card(&equipped, 13, key), Some(vec![1, 0, 95, 13]));
        assert_eq!(with_noise_card(&equipped, 96, key), Some(vec![1, 0, 96]), "one Joker");
        assert_eq!(with_noise_card(&[1, 0, 13, 95, 97], 12, key), Some(vec![1, 12, 13, 95, 97]), "full, but replaces");
        assert_eq!(with_noise_card(&[1, 0, 13, 95, 97], 96, key), Some(vec![1, 0, 13, 96, 97]), "full, but replaces the Joker");
        assert_eq!(with_noise_card(&[1, 0, 13, 97], 98, key), Some(vec![1, 0, 13, 97, 98]), "no key only adds");
        assert_eq!(with_noise_card(&[1, 0, 13, 95, 97], 98, key), None, "no room");
    }
}

save_edit! {
    /// Set how many HP Memories of a kind are collected
    /// ([`Save::set_hp_memories`]).
    SetHpMemories(usize, u8) => |e, save| save.set_hp_memories(e.0, e.1)
}

save_edit! {
    /// Equip a Mega Weapon, marking it owned ([`Save::set_mega_weapon`]).
    SetMegaWeapon(u16) => |e, save| save.set_mega_weapon(e.0)
}
