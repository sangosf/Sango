//! The legit checks: the game's anti-cheat checks ([`SaveCheck`]) and
//! the edits that pass or fail them, the Mega Man screen's Param box
//! ([`Param`]), and the Mega and Giga limits (the save's own and the best
//! a legit player can reach).

use super::*;

/// Two bytes the game sets to 1 when it catches a mismatch: see
/// [`SaveCheck`].
pub(super) const MYSTERY_DATA_CHEATED: usize = 0x3d18;
const CODE_MISMATCH: usize = 0x3d1a;

/// The checks the game's anti-cheat combines (RJ US `func_0202a6c8`):
/// a save has to pass all six to count as clean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveCheck {
    /// The check value of Zenny.
    Zenny,
    /// The card list's clean flag and check bytes.
    CardList,
    /// The ability list's clean flag and check bytes.
    AbilityList,
    /// The Sub Card list's clean flag and count total.
    SubCardList,
    /// +0x3d18, set by ov002 when an opened Mystery Data's value or item
    /// doesn't match its entry in the ROM (`func_ov002_02137828`). Both
    /// are copied from there at spawn, so only a memory cheat trips it.
    MysteryData,
    /// +0x3d1a, set when 64 bytes of code in ITCM no longer match the copy
    /// taken at startup (`func_0202225c`, from ov008).
    CodeMismatch,
}

/// The Mega and Giga limits before the class bonuses.
const BASE_MEGA_LIMIT: usize = 5;
const BASE_GIGA_LIMIT: usize = 1;
/// The HP+ effects and what each adds.
const HP_EFFECTS: [(u16, u32); 8] = [
    (0x3867, 50),
    (0x3868, 100),
    (0x3869, 150),
    (0x386a, 200),
    (0x386b, 250),
    (0x386c, 300),
    (0x386d, 400),
    (0x386e, 500),
];

/// The most max HP the Param box shows.
const MAX_PARAM_HP: u32 = 5300;
/// The Battle Card Support Use becomes with each Support (S) ability,
/// AreaEtrS ... BomblzrS (`PlayerStats_ApplyAbility`, RJ US `0x0202b85c`).
const SUPPORT_CARDS: [(u16, u16); 17] = [
    (0x3831, 0x506), // AreaEater
    (0x3832, 0x077), // DblStone
    (0x3833, 0x090), // GrassStage
    (0x3834, 0x091), // IceStage
    (0x3835, 0x096), // Attack+10
    (0x3836, 0x07a), // PanlFormat
    (0x3837, 0x08a), // Whistle
    (0x3838, 0x07f), // Recover30
    (0x3839, 0x012), // PanicCloud
    (0x383a, 0x01c), // BlackInk
    (0x383b, 0x01d), // DblEater
    (0x383c, 0x089), // Invisible
    (0x383d, 0x095), // ParlyzPlus
    (0x383e, 0x092), // PrlyzeStg
    (0x383f, 0x094), // AtkPanel
    (0x3840, 0x079), // DivideLine
    (0x3841, 0x078), // Bombalizer
];

fn support_card(effect: u16) -> Option<u16> {
    SUPPORT_CARDS.iter().find(|&&(e, _)| e == effect).map(|&(_, card)| card)
}

/// One line of the Param box's ability list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParamAbility {
    /// The ability ID it was found under (the equipped one, or the Noise
    /// Card's or Noise Hand's).
    pub id: u16,
    pub effect: u16,
    /// From the Noise Cards (a card or the Noise Hand): the game shows
    /// these in red, and they count only while Noise Cards are on.
    pub noise: bool,
}

/// What the Mega Man screen's Param box shows ([`Save::param`]).
#[derive(Clone, Debug)]
pub struct Param {
    /// The max HP battles start with.
    pub max_hp: u32,
    /// How many Mega and Giga cards folders may hold.
    pub mega: usize,
    pub giga: usize,
    /// The Battle Card Support Use becomes (the last Support ability
    /// applied: the equipped ones, then the Noise Cards' while on). The
    /// box has no Supt row without one.
    pub support: Option<u16>,
    pub abilities: Vec<ParamAbility>,
    /// Whether the Noise Cards' lines count (save +0x13 bit 0).
    pub noise_on: bool,
}

/// What the HP+ effects add to max HP: the equipped abilities' and, while
/// Noise Cards are on, the Noise Cards' and their Noise Hand's.
fn hp_bonus(data: &[u8], cart: &rom::Assets) -> u32 {
    let hp = |id: u16| {
        let effect = ability_effect(cart, id);
        HP_EFFECTS.iter().find(|&&(e, _)| e == effect).map_or(0, |&(_, hp)| hp)
    };
    let abilities: u32 = (0..NUM_ABILITY_SLOTS).map(|i| hp(u16_at(data, ABILITIES + i * 2))).sum();
    let noise: u32 = if noise_cards_on_in(data) {
        noise_abilities(&equipped_noise_cards(data, cart)).into_iter().map(hp).sum()
    } else {
        0
    };
    abilities + noise
}

impl Save {
    /// The Mega and Giga card limits of folders the game checks: 5 Megas
    /// and 1 Giga, plus the class bonuses ([`Save::class_bonuses`]).
    pub fn class_limits(&self, cart: &rom::Assets) -> (usize, usize) {
        let (mega, giga) = self.class_bonuses(&equipped_noise_cards(&self.data, cart));
        (BASE_MEGA_LIMIT + mega, BASE_GIGA_LIMIT + giga)
    }

    /// The Mega Man screen's Param box: max HP, the Mega and Giga
    /// limits, the Support Use summon and the ability effects, each
    /// marked with where it comes from ([`Param`]).
    pub fn param(&self, cart: &rom::Assets) -> Param {
        let noise_on = self.noise_cards_on();
        // The Noise Cards' rows first (the 5 cards, the Noise Hand and the
        // suit bugs), sorted by the Ability Wave's key, then the equipped
        // abilities in slot order; nothing left out or merged
        // (`func_ov128_02166760`).
        let mut noise: Vec<u16> = noise_abilities(&equipped_noise_cards(&self.data, cart));
        noise.sort_by_key(|&id| cart.ability(id).map_or((u8::MAX, 0, id), |a| (a.sort_key, a.level, id)));
        let mut abilities: Vec<ParamAbility> =
            noise.into_iter().map(|id| ParamAbility { id, effect: ability_effect(cart, id), noise: true }).collect();
        let equipped: Vec<ParamAbility> = self
            .nonempty_abilities()
            .map(|id| ParamAbility { id, effect: ability_effect(cart, id), noise: false })
            .collect();
        // The last Support applied wins: the abilities', then the Noise
        // Cards' while they're on.
        let support = equipped
            .iter()
            .chain(abilities.iter().filter(|_| noise_on))
            .filter_map(|a| support_card(a.effect))
            .last();
        abilities.extend(equipped);
        let (mega, giga) = self.class_limits(cart);
        Param {
            max_hp: (self.base_hp() + hp_bonus(&self.data, cart)).min(MAX_PARAM_HP),
            mega,
            giga,
            support,
            abilities,
            noise_on,
        }
    }

    /// Whether a check of the game's anti-cheat passes.
    pub fn check_clean(&self, check: SaveCheck) -> bool {
        match check {
            SaveCheck::Zenny => u32_at(&self.data, ZENNY_CHECK) == self.zenny() ^ ZENNY_CHECK_KEY,
            SaveCheck::CardList => !self.card_list_tampered(),
            SaveCheck::AbilityList => {
                u16_at(&self.data, ABILITY_LIST_CLEAN) == ABILITY_LIST_CLEAN_VALUE
                    && (0..NUM_LISTED_ABILITIES).all(|i| {
                        let at = Self::ability_entry_at(i);
                        ability_key(i).is_none_or(|key| self.data[at + 1] == key ^ self.data[at])
                    })
            }
            SaveCheck::SubCardList => {
                self.data[SUB_CARD_LIST_CLEAN] == SUB_CARD_LIST_CLEAN_VALUE
                    && self.sub_card_sum() <= u32_at(&self.data, SUB_CARD_LIST_TOTAL)
            }
            SaveCheck::MysteryData => self.data[MYSTERY_DATA_CHEATED] != 1,
            SaveCheck::CodeMismatch => self.data[CODE_MISMATCH] != 1,
        }
    }

    /// Make a check pass, with whatever it takes for the game to go on
    /// passing it, or fail. A failing Zenny check is one off the right
    /// value.
    pub fn set_check_clean(&mut self, check: SaveCheck, clean: bool) {
        match check {
            SaveCheck::Zenny => {
                let right = self.zenny() ^ ZENNY_CHECK_KEY;
                put_u32(&mut self.data, ZENNY_CHECK, if clean { right } else { right ^ 1 });
            }
            SaveCheck::CardList => self.set_card_list_fixed(clean),
            SaveCheck::AbilityList if clean => {
                // Without a cart's keys the entries stay as they are.
                for i in 0..NUM_LISTED_ABILITIES {
                    let at = Self::ability_entry_at(i);
                    if let Some(key) = ability_key(i) {
                        self.data[at + 1] = key ^ self.data[at];
                    }
                }
                put_u16(&mut self.data, ABILITY_LIST_CLEAN, ABILITY_LIST_CLEAN_VALUE);
            }
            SaveCheck::AbilityList => put_u16(&mut self.data, ABILITY_LIST_CLEAN, 0),
            SaveCheck::SubCardList if clean => {
                let total = u32_at(&self.data, SUB_CARD_LIST_TOTAL).max(self.sub_card_sum());
                put_u32(&mut self.data, SUB_CARD_LIST_TOTAL, total);
                self.data[SUB_CARD_LIST_CLEAN] = SUB_CARD_LIST_CLEAN_VALUE;
            }
            SaveCheck::SubCardList => self.data[SUB_CARD_LIST_CLEAN] = 0,
            SaveCheck::MysteryData => self.data[MYSTERY_DATA_CHEATED] = !clean as u8,
            SaveCheck::CodeMismatch => self.data[CODE_MISMATCH] = !clean as u8,
        }
        self.edited = true;
    }

    /// Whether both distribution cards' owner keys match this save.
    pub fn owner_keys_match(&self) -> bool {
        OWNED_CARDS.iter().all(|(card, _)| self.owner_key_valid(*card) == Some(true))
    }

    /// Write both distribution cards' owner keys, as this save's player
    /// ID gives them or, for `matching` false, as a save that never got
    /// the cards holds them: 0 (1 in the rare save whose key is 0).
    pub fn set_owner_keys(&mut self, matching: bool) {
        for (card, _) in OWNED_CARDS {
            let Some(key) = self.owner_key(card) else {
                continue;
            };
            let stored = match (matching, key) {
                (true, key) => key as u32,
                (false, 0) => 1,
                (false, _) => 0,
            };
            put_u32(&mut self.data, Self::owner_key_at(card), stored);
        }
        self.edited = true;
    }

    /// Whether the game would take the card list for tampered: its clean
    /// flag is down, or an entry's check byte doesn't match its count
    /// (which the game catches, and then lowers the flag).
    pub fn card_list_tampered(&self) -> bool {
        !self.card_list_clean() || (0..NUM_LISTED_CARDS).any(|card| !self.card_count_valid(card))
    }

    /// Clean the card list's anti-cheat state, or mark it as cheated.
    /// Cleaning re-signs every entry for the count it holds and raises
    /// the clean flag, the way the list reads in a game that never saw a
    /// cheat. Marking it clears the flag, as the game does when it
    /// catches a bad entry, and restores the old check bytes of the
    /// entries cleaning overwrote and whose count hasn't changed since
    /// (one that has keeps its valid byte).
    pub fn set_card_list_fixed(&mut self, fixed: bool) {
        if fixed {
            if !self.card_list_tampered() {
                return;
            }
            let entries = (0..NUM_LISTED_CARDS)
                .map(|card| {
                    let entry = card_entry(card);
                    (self.data[entry], self.data[entry + 1])
                })
                .collect();
            self.card_list_before_fix = Some(entries);
            // Without a cart's keys the entries stay as they are.
            for card in 0..NUM_LISTED_CARDS {
                let entry = card_entry(card);
                if let Some(key) = card_key(card) {
                    self.data[entry + 1] = key ^ self.data[entry];
                }
            }
            put_u16(&mut self.data, CARD_LIST_CLEAN, CARD_LIST_CLEAN_VALUE);
        } else {
            if let Some(entries) = self.card_list_before_fix.take() {
                for (card, (count, check)) in entries.into_iter().enumerate() {
                    let entry = card_entry(card);
                    if self.data[entry] == count {
                        self.data[entry + 1] = check;
                    }
                }
            }
            put_u16(&mut self.data, CARD_LIST_CLEAN, 0);
        }
        self.edited = true;
    }
}

/// The two best legit Mega and Giga limits, while a folder with `megas`
/// and `gigas` fits both.
pub(super) fn open_class_limits(megas: usize, gigas: usize) -> Option<[(usize, usize); 2]> {
    (megas <= 8 && gigas <= 4).then_some([(8, 5), (10, 4)])
}

/// The most Megas a folder with `gigas` Gigas can legitimately hold, and
/// the most Gigas one with `megas` Megas can: at best 10 Megas with 4
/// Gigas, or 8 with 5. Both take a Diamond Straight Flush with QueenVrgoN
/// and the abilities that fit 1900 Link Power (RE notes `docs/save.md`,
/// "Legit Mega and Giga limits").
pub(crate) fn legit_class_limits(megas: usize, gigas: usize) -> (usize, usize) {
    (if gigas >= 5 { 8 } else { 10 }, if megas > 8 { 4 } else { 5 })
}
