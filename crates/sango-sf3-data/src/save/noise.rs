//! Noise: the won battles per Noise form, the five Noise Card slots and
//! their switch, each profile's Noise form, and the Opponent Noise
//! records (Wi-Fi opponents beaten).

use super::*;

/// Won battles: the total (u16 +0x14), then one counter per Noise form
/// (u16 +0x16 + 2 * form, forms 0-11), each stopping at 9999.
const TOTAL_WINS: usize = 0x14;
const NOISE_FORM_WINS: usize = 0x16;
pub const NUM_NOISE_FORM_COUNTERS: usize = 12;
pub const MAX_NOISE_FORM_WINS: u16 = 9999;

/// The Opponent Noise records (Wi-Fi opponents beaten): 8 of 0x18 bytes,
/// a name (as a profile's), the Noise form (+0x16) and White Card set
/// (+0x17). Record n is item 0x100e + n, owned while its item list 2
/// byte isn't 0.
pub(super) const OPPONENT_NOISE: usize = 0x3af0;
pub(super) const OPPONENT_NOISE_SIZE: usize = 0x18;
pub const NUM_OPPONENT_NOISE: usize = 8;
pub(super) const OPPONENT_NOISE_NAME: usize = 0x16;
pub(super) const FIRST_OPPONENT_NOISE_ITEM: u16 = 0x100e;
/// The Noise forms an Opponent Noise can have, Libra to Wolf: the game
/// stores any other as Libra (`func_0202a374`).
pub const OPPONENT_NOISE_FORMS: std::ops::RangeInclusive<u8> = 1..=10;
pub(super) const OPPONENT_NOISE_OWNED: usize = KEY_ITEMS + 0x0e;

/// What a slot just made an Opponent Noise one holds: no record yet.
pub(super) const NO_OPPONENT_NOISE: u16 = 0;

/// The Noise Card and Purpose Card switches: bit 0 Noise Cards on (the
/// Noise Card screen flips it, ov128 RJ US `0x0216654c`; equipping a card
/// into an empty hand turns it on, taking the last one off turns it off,
/// `0x02034ce4` / `0x02034d2c`), bit 1 Purposes on (the Purpose Card
/// screen's menu, ov133 `0x02166b3c`). Read by `func_0202cd60`.
pub(super) const NOISE_ENABLED: usize = 0x013;
pub(super) const PURPOSES_ENABLED_BIT: u8 = 2;

/// The 5 equipped Noise Cards (u16 card numbers 0-99; 100 an empty
/// slot). The game keeps no other list of them: a card is owned only
/// while it is in a slot.
const NOISE_CARDS: usize = 0x7454;
pub const NUM_NOISE_SLOTS: usize = 5;
pub const NUM_NOISE_CARDS: u16 = 100;
pub const NO_NOISE_CARD: u16 = NUM_NOISE_CARDS;

/// A Wi-Fi opponent beaten, kept for an Opponent Noise Brother slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpponentNoise {
    pub name: String,
    /// The Noise form, 1-10.
    pub noise: u8,
    pub white_card: u8,
}

/// A profile's Noise form byte (+0x68): 0 none, then Libra, Corvus,
/// Cancer, Gemini, Ophiuca, Cygnus, Taurus, Virgo, Crown, Wolf and Rogue.
pub(super) const PROFILE_NOISE: usize = 0x68;
pub const NUM_NOISE_FORMS: u8 = 12;
/// Noise form 11, Rogue: Mega Man can't have Brothers or Opponent Noise with it.
pub(super) const NOISE_ROGUE: u8 = 11;
/// Gemini Noise, the only form the tag cards are used with.
pub(super) const GEMINI_NOISE: u8 = 4;

/// The equipped Noise Cards of `data`, looked up in `cart`'s Noise Card
/// table, in slot order. Empty slots and numbers past the table are dropped.
pub(super) fn equipped_noise_cards<'a>(data: &[u8], cart: &'a rom::Assets) -> Vec<&'a rom::NoiseCard> {
    u16s_at::<NUM_NOISE_SLOTS>(data, NOISE_CARDS).iter().filter_map(|&n| cart.noise_card(n as usize)).collect()
}

/// The Noise Card switch of `data` ([`NOISE_ENABLED`] bit 0).
/// [`Save::noise_cards_on`] over a bare buffer.
pub(super) fn noise_cards_on_in(data: &[u8]) -> bool {
    data[NOISE_ENABLED] & 1 != 0
}

/// `cards`' own abilities, in order, then their Noise Hand's.
pub(super) fn noise_abilities(cards: &[&rom::NoiseCard]) -> Vec<u16> {
    let mut out: Vec<u16> = cards.iter().map(|c| c.ability).collect();
    out.extend(crate::noise::noise_hand(cards).bonus);
    out
}

impl Save {
    /// Wins in Noise form `form` (0 No Noise, 1 Libra ... 11 Rogue): the
    /// u16 at +0x16 + 2 * form, which the game raises after a won kind-0
    /// battle that isn't wireless, for the form it started in, up to
    /// [`MAX_NOISE_FORM_WINS`]. A form's Noise Form rewards come on set
    /// wins (RE notes `docs/noise_forms.md`).
    pub fn noise_form_wins(&self, form: usize) -> u16 {
        u16_at(&self.data, NOISE_FORM_WINS + 2 * form)
    }

    /// Set a form's wins, and the total (+0x14) to the sum of all twelve,
    /// as the game keeps it.
    pub fn set_noise_form_wins(&mut self, form: usize, wins: u16) {
        if form >= NUM_NOISE_FORM_COUNTERS {
            return;
        }
        put_u16(&mut self.data, NOISE_FORM_WINS + 2 * form, wins.min(MAX_NOISE_FORM_WINS));
        let total: u32 = (0..NUM_NOISE_FORM_COUNTERS).map(|f| self.noise_form_wins(f) as u32).sum();
        put_u16(&mut self.data, TOTAL_WINS, total.min(MAX_NOISE_FORM_WINS as u32) as u16);
        self.edited = true;
    }

    /// The 5 Noise Card slots, as the save holds them
    /// ([`NO_NOISE_CARD`] empty).
    pub fn noise_cards(&self) -> [u16; NUM_NOISE_SLOTS] {
        u16s_at(&self.data, NOISE_CARDS)
    }

    /// Fill the Noise Card slots with `cards`, in order, the rest empty.
    /// Numbers past the table are dropped.
    pub fn set_noise_cards(&mut self, cards: &[u16]) {
        let mut cards = cards.iter().copied().filter(|&c| c < NUM_NOISE_CARDS);
        for i in 0..NUM_NOISE_SLOTS {
            put_u16(&mut self.data, NOISE_CARDS + i * 2, cards.next().unwrap_or(NO_NOISE_CARD));
        }
        self.edited = true;
    }

    /// A profile's Noise form (0 none, 1 Libra ... 11 Rogue).
    pub fn profile_noise(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_NOISE]
    }

    /// Set a profile's Noise form; numbers past Rogue are dropped. Rogue
    /// for Mega Man clears his own Brother mark ([`Save::keep_rogue_noise`]).
    pub fn set_profile_noise(&mut self, profile: usize, noise: u8) {
        if noise < NUM_NOISE_FORMS {
            self.data[Self::profile(profile) + PROFILE_NOISE] = noise;
            self.edited = true;
            if profile == 0 {
                self.keep_rogue_noise();
            }
        }
    }

    /// Where Opponent Noise record `n` (0-7) starts: name, Noise form
    /// (+0x16), White Card set (+0x17).
    pub(super) fn opponent_noise_at(n: usize) -> usize {
        OPPONENT_NOISE + n * OPPONENT_NOISE_SIZE
    }

    /// Opponent Noise record `n` (0-7) as the save holds it, owned or not.
    pub fn opponent_noise_record(&self, n: usize) -> Option<OpponentNoise> {
        if n >= NUM_OPPONENT_NOISE {
            return None;
        }
        let at = Self::opponent_noise_at(n);
        Some(OpponentNoise {
            name: self.text_at(at, OPPONENT_NOISE_NAME / 2),
            noise: self.data[at + OPPONENT_NOISE_NAME],
            white_card: self.data[at + OPPONENT_NOISE_NAME + 1],
        })
    }

    /// Whether Opponent Noise record `n` is kept (its item 0x100e + n).
    pub fn opponent_noise_owned(&self, n: usize) -> bool {
        n < NUM_OPPONENT_NOISE && self.data[OPPONENT_NOISE_OWNED + n] != 0
    }

    /// Keep Opponent Noise record `n`, or not: its item list 2 byte, 1 or 0.
    pub fn set_opponent_noise_owned(&mut self, n: usize, owned: bool) {
        if n < NUM_OPPONENT_NOISE {
            self.data[OPPONENT_NOISE_OWNED + n] = owned as u8;
            self.edited = true;
        }
    }

    /// Set record `n`'s name the way [`Save::set_folder_name`] writes one:
    /// the chars the game has codes for, up to 10, then zeros.
    pub fn set_opponent_noise_name(&mut self, n: usize, name: &str) {
        if n >= NUM_OPPONENT_NOISE {
            return;
        }
        let chars = encode_text(name, OPPONENT_NOISE_NAME / 2 - 1);
        let at = Self::opponent_noise_at(n);
        self.put_u16s(at, &chars, OPPONENT_NOISE_NAME / 2);
        self.edited = true;
    }

    /// Set record `n`'s Noise form, 1-10 (the game stores no other).
    pub fn set_opponent_noise_form(&mut self, n: usize, form: u8) {
        if n < NUM_OPPONENT_NOISE && (1..=10).contains(&form) {
            self.data[Self::opponent_noise_at(n) + OPPONENT_NOISE_NAME] = form;
            self.edited = true;
        }
    }

    /// Set record `n`'s White Card set.
    pub fn set_opponent_noise_white_card(&mut self, n: usize, set: u8) {
        if n < NUM_OPPONENT_NOISE {
            self.data[Self::opponent_noise_at(n) + OPPONENT_NOISE_NAME + 1] = set;
            self.edited = true;
        }
    }

    /// Opponent Noise record `n` (0-7), if owned.
    pub fn opponent_noise(&self, n: usize) -> Option<OpponentNoise> {
        if !self.opponent_noise_owned(n) {
            return None;
        }
        self.opponent_noise_record(n)
    }

    /// The Noise Card switch ([`NOISE_ENABLED`] bit 0).
    pub fn noise_cards_on(&self) -> bool {
        noise_cards_on_in(&self.data)
    }

    pub fn set_noise_cards_on(&mut self, on: bool) {
        self.data[NOISE_ENABLED] = self.data[NOISE_ENABLED] & !1 | on as u8;
        self.edited = true;
    }
}
