//! The save's anti-cheat check keys, read from the first cart.

use super::*;

/// The save's anti-cheat check keys: each card list entry's check byte
/// is its count XORed with its card's key, each owned-ability entry's
/// with its ability's. The game's `gCardListCheckKeys` and
/// `gAbilityListCheckKeys`, the same bytes in all four carts; nothing is
/// built in, they come from the first cart read ([`load_check_keys`]).
pub struct CheckKeys {
    pub cards: [u8; crate::save::NUM_LISTED_CARDS],
    pub abilities: [u8; crate::save::NUM_LISTED_ABILITIES],
}

/// CRC32s of the two tables, to tell them from a modified cart's bytes.
const CARD_KEYS_CRC32: u32 = 0x48a28c24;
const ABILITY_KEYS_CRC32: u32 = 0x60adb7b1;
/// `gAbilityListCheckKeys` after `gCardListCheckKeys`.
const ABILITY_KEYS_AFTER: u32 = 0x190;

static CHECK_KEYS: std::sync::OnceLock<CheckKeys> = std::sync::OnceLock::new();

/// The check keys, once a cart has been read ([`load_check_keys`]).
pub fn check_keys() -> Option<&'static CheckKeys> {
    #[cfg(test)]
    if let Some(keys) = TEST_KEYS.get() {
        return keys;
    }
    #[cfg(test)]
    return Some(test_check_keys());
    #[cfg(not(test))]
    CHECK_KEYS.get()
}

/// Read the check keys from `rom` if it is a supported SF3 cart and they
/// aren't known yet. Whether they are known afterwards.
pub fn load_check_keys(rom: &[u8]) -> bool {
    if CHECK_KEYS.get().is_some() {
        return true;
    }
    let offsets: &'static Offsets = match rom.get(0x0c..0x10) {
        Some(b"CRRE") => &CRRE_00,
        Some(b"CRBE") => &CRBE_00,
        Some(b"CRRJ") => &CRRJ_01,
        Some(b"CRBJ") => &CRBJ_01,
        _ => return false,
    };
    let arm9 = Arm9 { rom };
    let (cards, abilities) = (
        arm9.get(offsets.check_keys).get(..crate::save::NUM_LISTED_CARDS),
        arm9.get(offsets.check_keys + ABILITY_KEYS_AFTER).get(..crate::save::NUM_LISTED_ABILITIES),
    );
    let (Some(cards), Some(abilities)) = (cards, abilities) else {
        return false;
    };
    if crc32fast::hash(cards) != CARD_KEYS_CRC32 || crc32fast::hash(abilities) != ABILITY_KEYS_CRC32 {
        // A modified cart's: the next cart read may have the game's.
        return false;
    }
    let _ = CHECK_KEYS.set(CheckKeys {
        cards: cards.try_into().unwrap(),
        abilities: abilities.try_into().unwrap(),
    });
    true
}

/// Made-up check keys, what [`check_keys`] gives a test unless it picks
/// others ([`set_test_keys`]): most tests only need the editor to sign
/// and check with the same keys.
#[cfg(test)]
pub(crate) fn test_check_keys() -> &'static CheckKeys {
    static FAKE: std::sync::OnceLock<CheckKeys> = std::sync::OnceLock::new();
    FAKE.get_or_init(|| CheckKeys {
        cards: std::array::from_fn(|i| (i * 37 + 11) as u8),
        abilities: std::array::from_fn(|i| (i * 53 + 7) as u8),
    })
}

#[cfg(test)]
thread_local! {
    static TEST_KEYS: std::cell::Cell<Option<Option<&'static CheckKeys>>> = const { std::cell::Cell::new(None) };
}

/// The keys [`check_keys`] gives this test's thread: none (no cart read)
/// or a cart's ([`test_cart_keys`]).
#[cfg(test)]
pub(crate) fn set_test_keys(keys: Option<&'static CheckKeys>) {
    TEST_KEYS.set(Some(keys));
}

/// The game's keys from the cart `SF3_ROM` names, for the tests that run
/// on real saves; None when it isn't set or isn't a supported cart.
#[cfg(test)]
pub(crate) fn test_cart_keys() -> Option<&'static CheckKeys> {
    let rom = std::fs::read(std::env::var("SF3_ROM").ok()?).ok()?;
    load_check_keys(&rom).then(|| CHECK_KEYS.get()).flatten()
}
