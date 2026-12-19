//! Which cart is which: the four supported carts' offsets and their
//! card table's size, and a cart's version and DS menu icon.

use super::*;

/// `gBattleCards` holds cards 0x001-0x197, the first at index 0; IDs past
/// 0x18d are unused entries, so no folder takes them.
pub const NUM_CARDS: usize = 407;

/// PegasusMagic GX, LeoKingdom GX and DragonSky GX: in the card table
/// of every cart, for both versions, but never obtainable in Star Force 3.
pub const NEVER_OBTAINABLE_CARDS: [usize; 3] = [0x183, 0x184, 0x185];
pub(super) const LAST_CARD: usize = 0x18d;

pub struct Offsets {
    /// `gBattleCards` (RAM, in the ARM9 static image): [`NUM_CARDS`]
    /// entries of 16 bytes, card 0x001 first.
    pub(super) cards: u32,
    /// The version byte a card must carry (or 0xff, both) to go in a
    /// folder of this cart.
    pub(super) version: u8,
    /// How the cart's text is written: the JP carts' character codes are
    /// Unicode's ([`decode_japanese`]), the US carts' ASCII's with a few
    /// marks ([`decode`]).
    pub(super) japanese: bool,
    /// The message archives, and which of their message tables hold the
    /// cards' names and descriptions (from card 0).
    pub(super) names: (&'static str, usize),
    pub(super) descriptions: (&'static str, usize),
    /// The picture archive.
    pub(super) pictures: &'static str,
    /// The sprite archive and entry holding the element and property
    /// marks (10 frames: none, fire, aqua, elec, wood, favorite, star,
    /// sword, break, wind).
    pub(super) marks: (&'static str, usize),
    /// `subscreen_infotbl.bin`: the Mega Weapon stats (entry 2), the
    /// card sort table (entry 4), the ability capacity records (entry 5)
    /// and the White Card sets (entry 8).
    pub(super) infotbl: &'static str,
    /// `gAbilityEffects` (RAM): an effect ID and a level per ability ID.
    pub(super) ability_effects: u32,
    /// `gNoiseCards` (RAM): 100 records of 10 bytes.
    pub(super) noise_cards: u32,
    pub(super) ability_names: (&'static str, usize),
    pub(super) ability_descriptions: (&'static str, usize),
    pub(super) noise_card_names: (&'static str, usize),
    pub(super) mega_weapon_names: (&'static str, usize),
    pub(super) mega_weapon_descriptions: (&'static str, usize),
    /// The field sprite archive and the Noise portraits in it: form 0's
    /// entry, then form 1's, the other forms 2 entries apart.
    pub(super) portraits: (&'static str, usize, usize),
    /// The menu sprite archive and, in it, the Brother screen's Noise
    /// cards and profile page 2's Noise symbols.
    pub(super) noise_art: (&'static str, usize, usize),
    /// `gPurposeTable` (RAM): per Purpose, up to three ability IDs, then
    /// how many count and the Purpose's number (8 bytes).
    pub(super) purposes: u32,
    /// The message table holding the Purposes' names, from entry
    /// [`PURPOSE_NAMES_FIRST`].
    pub(super) purpose_names: (&'static str, usize),
    /// The Purpose Card screen's labels ([`PURPOSE_LABEL_TURN`],
    /// [`PURPOSE_LABEL_ACCESS`]).
    pub(super) purpose_card_labels: (&'static str, usize),
    /// `gGaTimeLimits` (RAM): 11 packed times, then `gGalaxyAdvances`,
    /// 39 rows of a u16 boss record and 12 u16 damage values.
    pub(super) galaxy_advances: u32,
    /// The Record screen's list (RAM, `func_0202dae4`): 12 rows of a u16
    /// boss record, the Galaxy Advance card and the game flag that shows
    /// the row.
    pub(super) boss_records: u32,
    /// The team logos' sprite files (RAM, `func_0202c0e0`): 11 file IDs
    /// in the menu sprite archive ([`Offsets::noise_art`]), by the
    /// profile's logo number (+0x18). 0 is the frame a hand-drawn logo
    /// is drawn into; 1-10 are the ten teams' logos.
    pub(super) team_logos: u32,
    /// The anti-cheat check keys (RAM): `gCardListCheckKeys`, then
    /// `gAbilityListCheckKeys` 0x190 bytes on ([`CheckKeys`]).
    pub(super) check_keys: u32,
}

/// Mega Man Star Force 3: Red Joker, US.
pub static CRRE_00: Offsets = Offsets {
    cards: 0x020d18e4,
    version: 1,
    japanese: false,
    names: ("/datbin/eng/mess_static.bin", 15),
    descriptions: ("/datbin/eng/mess_sub.bin", 1),
    pictures: "/datbin/com/card.bin",
    marks: ("/datbin/eng/subscreen_local.bin", 3),
    infotbl: "/datbin/com/subscreen_infotbl.bin",
    ability_effects: 0x020d9574,
    noise_cards: 0x020e3f5c,
    ability_names: ("/datbin/eng/mess_static.bin", 13),
    ability_descriptions: ("/datbin/eng/mess_sub.bin", 7),
    noise_card_names: ("/datbin/eng/mess_sub.bin", 65),
    mega_weapon_names: ("/datbin/eng/mess_static.bin", 9),
    mega_weapon_descriptions: ("/datbin/eng/mess_sub.bin", 4),
    portraits: ("/datbin/com/fieldobj.bin", 522, 603),
    noise_art: ("/datbin/com/subscreen.bin", 223, 34),
    purposes: 0x020e4344,
    purpose_names: ("/datbin/eng/mess_sub.bin", 10),
    purpose_card_labels: ("/datbin/eng/mess_sub.bin", 72),
    galaxy_advances: 0x020d107c,
    boss_records: 0x020d9b28,
    team_logos: 0x020d9910,
    check_keys: 0x020d9284,
};

/// Mega Man Star Force 3: Black Ace, US. The same files and tables as
/// Red Joker's; the ARM9 image is 0x18 bytes shorter before them.
pub static CRBE_00: Offsets = Offsets {
    cards: 0x020d18cc,
    version: 0,
    ability_effects: 0x020d955c,
    noise_cards: 0x020e3f3c,
    purposes: 0x020e4324,
    galaxy_advances: 0x020d1064,
    boss_records: 0x020d9b10,
    team_logos: 0x020d98f8,
    check_keys: 0x020d926c,
    ..CRRE_00
};

/// Ryuusei no Rockman 3: Red Joker, Japan (Rev 1). The JP files are in
/// `/datbin/jpn/`, and three shared archives have entries the US ones
/// lack before the ones read here: `mess_sub.bin` one (from table 10),
/// `fieldobj.bin` one, `subscreen.bin` four. The tables are found by
/// matching the US carts' (the RE notes' extracts), the stats by
/// the RE notes' addresses (`gAbilityEffects`, `gNoiseCards`).
pub static CRRJ_01: Offsets = Offsets {
    cards: 0x020ca93c,
    version: 1,
    japanese: true,
    names: ("/datbin/jpn/mess_static.bin", 15),
    descriptions: ("/datbin/jpn/mess_sub.bin", 1),
    pictures: "/datbin/com/card.bin",
    marks: ("/datbin/jpn/subscreen_local.bin", 3),
    infotbl: "/datbin/com/subscreen_infotbl.bin",
    ability_effects: 0x020d25cc,
    noise_cards: 0x020dcfd8,
    ability_names: ("/datbin/jpn/mess_static.bin", 13),
    ability_descriptions: ("/datbin/jpn/mess_sub.bin", 7),
    noise_card_names: ("/datbin/jpn/mess_sub.bin", 68),
    mega_weapon_names: ("/datbin/jpn/mess_static.bin", 9),
    mega_weapon_descriptions: ("/datbin/jpn/mess_sub.bin", 4),
    portraits: ("/datbin/com/fieldobj.bin", 523, 604),
    noise_art: ("/datbin/com/subscreen.bin", 227, 34),
    purposes: 0x020dd3c0,
    purpose_names: ("/datbin/jpn/mess_sub.bin", 11),
    purpose_card_labels: ("/datbin/jpn/mess_sub.bin", 75),
    galaxy_advances: 0x020ca0d4,
    boss_records: 0x020d2b80,
    team_logos: 0x020d2968,
    check_keys: 0x020d22dc,
};

/// Ryuusei no Rockman 3: Black Ace, Japan (Rev 1): JP Red Joker's files,
/// the ARM9 image 0x18 bytes shorter before the tables, as in the US.
pub static CRBJ_01: Offsets = Offsets {
    cards: 0x020ca924,
    version: 0,
    ability_effects: 0x020d25b4,
    noise_cards: 0x020dcfb8,
    purposes: 0x020dd3a0,
    galaxy_advances: 0x020ca0bc,
    boss_records: 0x020d2b68,
    team_logos: 0x020d2950,
    check_keys: 0x020d22c4,
    ..CRRJ_01
};

/// An SF3 cart's version, by its game code: CRR? Red Joker, CRB? Black
/// Ace.
pub fn version_of(rom: &[u8]) -> Option<Version> {
    match rom.get(0x0c..0x0f)? {
        b"CRR" => Some(Version::RedJoker),
        b"CRB" => Some(Version::BlackAce),
        _ => None,
    }
}

/// An SF3 cart's version and its DS menu icon: the banner (at the
/// header's word at 0x68) holds a 32x32 picture of 4x4 4-bit 8x8 tiles
/// (low nibble left) at +0x20 and its 16 BGR555 colours at +0x220, the
/// first transparent.
pub fn version_icon(rom: &[u8]) -> Option<(Version, image::RgbaImage)> {
    let version = version_of(rom)?;
    Some((version, sango_gamesupport_common_dataview::nds::banner_icon(rom)?))
}
