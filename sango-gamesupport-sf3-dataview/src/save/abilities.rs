//! The abilities: the 20 equipped slots, the owned ability list and its
//! check bytes, and what they give: the Mega and Giga class bonuses, the
//! attack bonus table and the GA+ Galaxy Advance damage.

use super::*;

/// The 20 equipped abilities (u16 ability IDs, 0 empty).
pub(super) const ABILITIES: usize = 0x02e;
pub const NUM_ABILITY_SLOTS: usize = 20;
/// The owned abilities (item list 7): a clean flag, then a count (0-9)
/// and a check byte per ability ID 0x3800-0x395d, as in the card list.
pub(super) const ABILITY_LIST_ENTRIES: usize = 0x772;
/// The ability list's clean flag (u16) and what it holds while no entry
/// has been caught tampered.
pub(super) const ABILITY_LIST_CLEAN: usize = 0x770;
pub(super) const ABILITY_LIST_CLEAN_VALUE: u16 = 0x65;
pub const FIRST_ABILITY: u16 = 0x3800;
pub const NUM_LISTED_ABILITIES: usize = 0x15e;
/// The most of one ability the game keeps.
pub const MAX_ABILITY_COUNT: u8 = 9;
/// Each entry's check byte is its count XORed with its ability's key
/// ([`rom::CheckKeys`], read from a cart).
pub(super) fn ability_key(index: usize) -> Option<u8> {
    rom::check_keys().map(|k| k.abilities[index])
}

/// The check byte for `count` in an entry now holding `old` (count and
/// check): signed with `key` when the keys are known, else changed by
/// the count's change, so the entry stays as valid as it was.
pub(super) fn check_byte(key: Option<u8>, old: (u8, u8), count: u8) -> u8 {
    match key {
        Some(key) => key ^ count,
        None => old.1 ^ old.0 ^ count,
    }
}

/// The MegaClass+1 and GigaClass+1 abilities (each capacity cost has an
/// ID of its own): one more Mega, or Giga, card in the folder apiece.
const MEGA_CLASS_ABILITIES: [u16; 5] = [0x386f, 0x38ae, 0x38c4, 0x38da, 0x38e6];
const GIGA_CLASS_ABILITIES: [u16; 4] = [0x3871, 0x38af, 0x38c5, 0x38db];
/// MegaClass+2: only a Four of a Kind gives it.
const MEGA_CLASS_2_ABILITY: u16 = 0x3870;
/// The most a source (the abilities, the Noise Cards) can add to either
/// class count, and the most they can add together
/// (`PlayerStats_ApplyAbility`, `PlayerStats_Clamp`).
const MAX_CLASS_BONUS: usize = 5;

/// The battle's attack bonus table (`gPlayerStats + 0x1d`): what a card
/// of each kind gets on top of its attack, by slot.
pub type AttackBonuses = [u32; NUM_ATTACK_BONUS_SLOTS];
const NUM_ATTACK_BONUS_SLOTS: usize = 7;
/// The table's slots: None, Sword, Break, Fire, Aqua, Elec, Wood.
const SWORD_SLOT: usize = 1;
const BREAK_SLOT: usize = 2;
/// The slot of the element a card has (0 none, 1 fire ... 4 wood).
const fn element_slot(element: usize) -> Option<usize> {
    match element {
        0 => Some(0),
        1..=4 => Some(element + 2),
        _ => None,
    }
}
/// The ability effects that add to the table (`PlayerStats_ApplyAbility`):
/// slot and amount. Fire/Aqua/Elec/Wood/Sword+40 and Break+30 have no
/// case there and add nothing; nothing adds to the None slot.
pub(super) const ATTACK_BONUS_EFFECTS: [(u16, usize, u32); 12] = [
    (0x3872, 3, 10), // Fire+10
    (0x3873, 3, 20),
    (0x3875, 4, 10), // Aqua+10
    (0x3876, 4, 20),
    (0x3878, 5, 10), // Elec+10
    (0x3879, 5, 20),
    (0x387b, 6, 10), // Wood+10
    (0x387c, 6, 20),
    (0x387e, SWORD_SLOT, 10), // Sword+10
    (0x387f, SWORD_SLOT, 20),
    (0x3881, BREAK_SLOT, 10), // Break+10
    (0x3882, BREAK_SLOT, 20),
];
/// The most a source (the abilities, the Noise Cards) adds to a slot, and
/// the most they add together (`func_0202bde8`, `PlayerStats_Clamp`).
const MAX_ATTACK_BONUS: u32 = 70;
/// Muramasa: its attack depends on Mega Man's HP, so the folder screen
/// shows a text instead of a number.
pub(super) const MURAMASA: usize = 0xfb;

/// The GA+ abilities' effects, by element (NrmlGA+ ... WoodGA+): the
/// Galaxy Advances of that element do their top damage.
const GA_PLUS_EFFECT: u16 = 0x3842;

/// The effect ability `id` has in the cart's ability table, or `id`
/// itself when the table has no entry for it.
pub(super) fn ability_effect(cart: &rom::Assets, id: u16) -> u16 {
    cart.ability(id).map_or(id, |a| a.effect)
}

impl Save {
    /// How many of the equipped abilities are among `ids`.
    fn abilities_among(&self, ids: &[u16]) -> usize {
        self.equipped_abilities().iter().filter(|id| ids.contains(id)).count()
    }

    /// The Mega and Giga count bonuses from the equipped abilities and,
    /// `cards` being the equipped Noise Cards, from those cards' own
    /// abilities and their Noise Hand.
    pub(super) fn class_bonuses(&self, cards: &[&rom::NoiseCard]) -> (usize, usize) {
        let mut noise = noise_abilities(cards);
        if !self.noise_cards_on() {
            noise.clear();
        }
        let among = |ids: &[u16]| noise.iter().filter(|a| ids.contains(a)).count();
        let noise_mega = among(&MEGA_CLASS_ABILITIES) + 2 * among(&[MEGA_CLASS_2_ABILITY]);
        let noise_giga = among(&GIGA_CLASS_ABILITIES);
        let total = |abilities: usize, noise: usize| {
            (abilities.min(MAX_CLASS_BONUS) + noise.min(MAX_CLASS_BONUS)).min(MAX_CLASS_BONUS)
        };
        (
            total(self.abilities_among(&MEGA_CLASS_ABILITIES), noise_mega),
            total(self.abilities_among(&GIGA_CLASS_ABILITIES), noise_giga),
        )
    }

    /// The attack bonus table battles start with: the equipped abilities'
    /// bonuses and, while their bit is on, the equipped Noise Cards'
    /// (RE notes `docs/card_damage_bonus.md`). The Purposes add none.
    pub fn attack_bonuses(&self, cart: &rom::Assets) -> AttackBonuses {
        let block = |ids: &mut dyn Iterator<Item = u16>| {
            let mut block = [0; NUM_ATTACK_BONUS_SLOTS];
            for id in ids {
                let effect = ability_effect(cart, id);
                for &(_, slot, amount) in ATTACK_BONUS_EFFECTS.iter().filter(|(e, _, _)| *e == effect) {
                    block[slot] = (block[slot] + amount).min(MAX_ATTACK_BONUS);
                }
            }
            block
        };
        let abilities = block(&mut self.nonempty_abilities());
        let cards = equipped_noise_cards(&self.data, cart);
        let noise = if self.noise_cards_on() {
            block(&mut noise_abilities(&cards).into_iter())
        } else {
            [0; NUM_ATTACK_BONUS_SLOTS]
        };
        std::array::from_fn(|slot| (abilities[slot] + noise[slot]).min(MAX_ATTACK_BONUS))
    }

    /// What the folder screen shows after `card`'s attack as "+n"
    /// (`func_020226e4` without its base, `func_ov112_021675b4`): its
    /// element's bonus, plus Sword's and Break's when it is one. 0 for a
    /// card that shows no attack. Attack Stars aren't saved, so their part
    /// is 0, as after the game is turned on.
    pub fn card_attack_bonus(&self, cart: &rom::Assets, card: usize) -> u32 {
        use sango_gamesupport_common_dataview::rom::Assets as _;
        let (Some(flags), Some(chip)) = (cart.card_flags(card), cart.chip(card)) else {
            return 0;
        };
        if card == MURAMASA || flags & 0x0001 == 0 || flags & 0x4000 != 0 || chip.attack_power() == 0 {
            return 0;
        }
        let table = self.attack_bonuses(cart);
        let mut bonus = element_slot(chip.element()).map_or(0, |slot| table[slot]);
        if flags & 0x0080 != 0 {
            bonus += table[SWORD_SLOT];
        }
        if flags & 0x0100 != 0 {
            bonus += table[BREAK_SLOT];
        }
        bonus
    }

    /// The 20 ability slots, as the save holds them (0 empty; the game
    /// can leave a gap).
    pub fn equipped_abilities(&self) -> [u16; NUM_ABILITY_SLOTS] {
        u16s_at(&self.data, ABILITIES)
    }

    /// The equipped abilities, empty slots skipped.
    pub(super) fn nonempty_abilities(&self) -> impl Iterator<Item = u16> {
        self.equipped_abilities().into_iter().filter(|&id| id != 0)
    }

    /// Fill the ability slots with `abilities`, in order, the rest empty.
    /// Each ability is listed owned at least as many times as it is
    /// equipped, with its check byte, so the game finds it owned.
    pub fn set_equipped_abilities(&mut self, abilities: &[u16]) {
        self.put_u16s(ABILITIES, abilities, NUM_ABILITY_SLOTS);
        for &id in abilities.iter().take(NUM_ABILITY_SLOTS) {
            let equipped = abilities.iter().take(NUM_ABILITY_SLOTS).filter(|&&a| a == id).count() as u8;
            if id != 0 && self.ability_count(id) < equipped {
                self.set_ability_count(id, equipped);
            }
        }
        self.edited = true;
    }

    /// Where the owned ability list's entry `index` (ability 0x3800 +
    /// index) is: the count, then its check byte.
    pub(super) fn ability_entry_at(index: usize) -> usize {
        ABILITY_LIST_ENTRIES + 2 * index
    }

    fn ability_entry(id: u16) -> Option<usize> {
        let index = id.checked_sub(FIRST_ABILITY)? as usize;
        (index < NUM_LISTED_ABILITIES).then_some(Self::ability_entry_at(index))
    }

    /// How many of an ability the owned list holds.
    pub fn ability_count(&self, id: u16) -> u8 {
        Self::ability_entry(id).map_or(0, |at| self.data[at])
    }

    /// Set how many of an ability are owned, capped at what the game
    /// keeps, with its check byte.
    pub fn set_ability_count(&mut self, id: u16, count: u8) {
        let Some(at) = Self::ability_entry(id) else {
            return;
        };
        let count = count.min(MAX_ABILITY_COUNT);
        let old = (self.data[at], self.data[at + 1]);
        self.data[at] = count;
        self.data[at + 1] = check_byte(ability_key((id - FIRST_ABILITY) as usize), old, count);
        self.edited = true;
    }

    /// Whether the GA+ ability of `element` is on: equipped, or on an
    /// equipped Noise Card while the Noise Cards are turned on.
    pub fn ga_plus(&self, cart: &rom::Assets, element: usize) -> bool {
        let effect = GA_PLUS_EFFECT + element as u16;
        let of = |id: u16| ability_effect(cart, id);
        let abilities = self.nonempty_abilities().any(|id| of(id) == effect);
        let noise =
            self.noise_cards_on() && equipped_noise_cards(&self.data, cart).iter().any(|c| of(c.ability) == effect);
        abilities || noise
    }

    /// Galaxy Advance `card`'s base damage (`func_020222ac`): the top
    /// value with its element's GA+; the lowest for one that reads no
    /// time; else the step the best time falls in. `None` for a card
    /// that isn't a Galaxy Advance.
    pub fn ga_damage(&self, cart: &rom::Assets, card: usize) -> Option<u32> {
        use sango_gamesupport_common_dataview::rom::Assets as _;
        let (record, damage) = cart.galaxy_advance(card)?;
        let element = cart.chip(card)?.element();
        if self.ga_plus(cart, element) {
            return Some(damage[rom::NUM_GA_DAMAGES - 1] as u32);
        }
        if record == 0 {
            return Some(damage[0] as u32);
        }
        let time = self.best_boss_time(record);
        let slower = cart.ga_time_limits().iter().take_while(|&&limit| time > limit).count();
        Some(damage[rom::NUM_GA_DAMAGES - 1 - slower] as u32)
    }
}
