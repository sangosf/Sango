//! The DS cart's assets: the Battle Cards' stats, names, descriptions,
//! pictures and element marks, the White Card sets, and the abilities,
//! Noise Cards and Mega Weapons with their names and stats — what the
//! editor's views draw from. Where each lives is the RE notes'
//! `docs/save.md` and `docs/card_art.md`.
//!
//! The stats are the game's `gBattleCards` table in the ARM9 static
//! image (16 bytes a card: class, element, version, flags, art ids,
//! damage, star bonuses; the RE notes' `include/battle/battle_card.h`).
//! The text lives in cart files: `mess_static.bin` holds the names,
//! `mess_sub.bin` the descriptions. Both are archives of message
//! tables, LZ11-compressed where an entry's size says so, whose 16-bit
//! character codes are XORed with 0x5555.
//!
//! The pictures are in `card.bin`, an archive of the same shape: a
//! card's table entry names the picture (shared by a card family) and
//! its palette (one per card). See [`picture`] and the RE notes'
//! `docs/card_art.md`. The game's lists draw no per-card icon, so a
//! card's icon is its picture, scaled down.

use crate::save::{MainMenuStar, PurposeLimits, Version, MAIN_MENU_STARS, NUM_STAR_KINDS};
use sango_gamesupport_common_dataview::nds;
use sango_gamesupport_common_dataview::rom::ChipClass;

/// `gBattleCards` holds cards 0x001-0x197, the first at index 0; IDs past
/// 0x18d are unused entries, so no folder takes them.
pub const NUM_CARDS: usize = 407;

/// PegasusMagic GX, LeoKingdom GX and DragonSky GX: in the card table
/// of every cart, for both versions, but never obtainable in Star Force 3.
pub const NEVER_OBTAINABLE_CARDS: [usize; 3] = [0x183, 0x184, 0x185];
const LAST_CARD: usize = 0x18d;

pub struct Offsets {
    /// `gBattleCards` (RAM, in the ARM9 static image): [`NUM_CARDS`]
    /// entries of 16 bytes, card 0x001 first.
    cards: u32,
    /// The version byte a card must carry (or 0xff, both) to go in a
    /// folder of this cart.
    version: u8,
    /// How the cart's text is written: the JP carts' character codes are
    /// Unicode's ([`decode_japanese`]), the US carts' ASCII's with a few
    /// marks ([`decode`]).
    japanese: bool,
    /// The message archives, and which of their message tables hold the
    /// cards' names and descriptions (from card 0).
    names: (&'static str, usize),
    descriptions: (&'static str, usize),
    /// The picture archive.
    pictures: &'static str,
    /// The sprite archive and entry holding the element and property
    /// marks (10 frames: none, fire, aqua, elec, wood, favorite, star,
    /// sword, break, wind).
    marks: (&'static str, usize),
    /// `subscreen_infotbl.bin`: the Mega Weapon stats (entry 2), the
    /// card sort table (entry 4), the ability capacity records (entry 5)
    /// and the White Card sets (entry 8).
    infotbl: &'static str,
    /// `gAbilityEffects` (RAM): an effect ID and a level per ability ID.
    ability_effects: u32,
    /// `gNoiseCards` (RAM): 100 records of 10 bytes.
    noise_cards: u32,
    ability_names: (&'static str, usize),
    ability_descriptions: (&'static str, usize),
    noise_card_names: (&'static str, usize),
    mega_weapon_names: (&'static str, usize),
    mega_weapon_descriptions: (&'static str, usize),
    /// The field sprite archive and the Noise portraits in it: form 0's
    /// entry, then form 1's, the other forms 2 entries apart.
    portraits: (&'static str, usize, usize),
    /// The menu sprite archive and, in it, the Brother screen's Noise
    /// cards and profile page 2's Noise symbols.
    noise_art: (&'static str, usize, usize),
    /// `gPurposeTable` (RAM): per Purpose, up to three ability IDs, then
    /// how many count and the Purpose's number (8 bytes).
    purposes: u32,
    /// The message table holding the Purposes' names, from entry
    /// [`PURPOSE_NAMES_FIRST`].
    purpose_names: (&'static str, usize),
    /// The Purpose Card screen's labels ([`PURPOSE_LABEL_TURN`],
    /// [`PURPOSE_LABEL_ACCESS`]).
    purpose_card_labels: (&'static str, usize),
    /// `gGaTimeLimits` (RAM): 11 packed times, then `gGalaxyAdvances`,
    /// 39 rows of a u16 boss record and 12 u16 damage values.
    galaxy_advances: u32,
    /// The Record screen's list (RAM, `func_0202dae4`): 12 rows of a u16
    /// boss record, the Galaxy Advance card and the game flag that shows
    /// the row.
    boss_records: u32,
    /// The team logos' sprite files (RAM, `func_0202c0e0`): 11 file IDs
    /// in the menu sprite archive ([`Offsets::noise_art`]), by the
    /// profile's logo number (+0x18). 0 is the frame a hand-drawn logo
    /// is drawn into; 1-10 are the ten teams' logos.
    team_logos: u32,
    /// The anti-cheat check keys (RAM): `gCardListCheckKeys`, then
    /// `gAbilityListCheckKeys` 0x190 bytes on ([`CheckKeys`]).
    check_keys: u32,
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

/// Cards whose own name and description entries are "????": Crimson
/// Meteor and Acid Arrest, which the game names by the entries of these
/// IDs (CrmsnMteor / メテオオブクリムゾン, AcidArrest / アシッドイリーガル).
const SHOWN_AS: [(usize, usize); 2] = [(0x0ce, 0x53d), (0x0cf, 0x53e)];
/// The first ID of the second name and description tables.
const FIRST_SPECIAL_ID: usize = 0x500;
/// `gBattleCards500`'s entries, 0x500-0x542.
const NUM_CARDS_500: usize = 0x43;
/// The first card from 0x500 up that is a card of its own, named by the
/// second name table: 0x500-0x505 are the Brother cards, which the game
/// names from the Brother's profile.
const FIRST_NAMED_500: usize = 0x506;

/// The Purposes: 0 Ultimate Battle Master ... 9 Ultimate Finalize.
pub const NUM_PURPOSES: usize = 10;
/// Where the Purposes' names start in their message table.
const PURPOSE_NAMES_FIRST: usize = 3;
/// The Purpose Card screen's labels for Finalize Turns and Access Lv.
pub const PURPOSE_LABEL_TURN: usize = 17;
pub const PURPOSE_LABEL_ACCESS: usize = 18;

/// The ability names' entry Red Joker shows for Ace Program: after
/// the effects' own, in every version.
const JOKER_PROGRAM_NAME: usize = 146;

/// Ability IDs: 0x3800 up, one per effect and level.
pub const FIRST_ABILITY: u16 = 0x3800;
pub const NUM_ABILITIES: usize = 0xe7;
/// Noise Cards are numbered 0-99.
pub const NUM_NOISE_CARDS: usize = 100;
/// Mega Weapons: item IDs 0x1800-0x1815.
pub const FIRST_MEGA_WEAPON: u16 = 0x1800;
pub const NUM_MEGA_WEAPONS: usize = 22;

/// The Noise forms: 0 none, 1 Libra ... 11 Rogue.
pub const NUM_NOISE_FORMS: usize = 12;
/// Each form's frame of the Brother screen's Noise cards (the empty card
/// for none and Rogue) and of profile page 2's symbols, from the game's
/// own tables (RE notes `docs/noise_art.md`).
const NOISE_CARD_FRAMES: [usize; NUM_NOISE_FORMS] = [10, 1, 2, 0, 4, 5, 6, 8, 9, 3, 7, 10];
const NOISE_SYMBOL_FRAMES: [usize; NUM_NOISE_FORMS] = [0, 2, 3, 1, 5, 6, 7, 9, 10, 4, 8, 11];

/// The Brother screen's cards for slots that hold no Brother, 80x48, in
/// the language's `subscreen_local.bin` (the archive of the marks), the
/// same entries in the US and JP carts: an Opponent Noise card per form
/// ("OPPONENT", "RIVAL" on the JP carts), then the Satellite and Meteor
/// Server ACCESS cards. Found by their size; which form a card is, by
/// its Noise symbol, and which server card is which, by its colour
/// (blue Satellite, red Meteor), not from the game's code.
const BROTHER_CARDS_FIRST: usize = 5;
/// The message block of the Sub Cards' names in `mess_static.bin`.
const SUB_CARD_NAMES_BLOCK: usize = 10;
/// The message block of item list 2's names (items 0x1000 up) in
/// `mess_static.bin`: entry 8 Mr. Hertz, 13 Noise Frag.
const KEY_ITEM_NAMES_BLOCK: usize = 8;
/// The message block of the HP Memories' names in `mess_static.bin`:
/// entry 0 HPMem10 (item 0x2800), 1 HPMem20 (0x2801).
const HP_MEMORY_NAMES_BLOCK: usize = 11;
/// The message block of the BCD Access Port servers' names in
/// `mess_static.bin`, by server number: Taurus ... Bass for Satellite
/// Server LV1-32, Alpha ... Omega for Meteor Server LV1-24 (US and JP).
const SERVER_NAMES_BLOCK: usize = 17;
/// mess_static's enemy names (both languages): six per boss from
/// [`BOSS_NAMES_FIRST`], record 0x81's first; the Record screen shows
/// the fourth, the [R] one.
const BOSS_NAMES_BLOCK: usize = 4;
const BOSS_NAMES_FIRST: usize = 0xbd;
const BOSS_NAMES_PER_BOSS: usize = 6;
const BOSS_NAME_SHOWN: usize = 3;
/// The first boss record ID (Spade Magnes).
pub const FIRST_BOSS_RECORD: u16 = 0x81;
pub const NUM_BOSS_RECORDS: usize = 12;
pub const NUM_GA_TIME_LIMITS: usize = 11;
pub const NUM_GA_DAMAGES: usize = NUM_GA_TIME_LIMITS + 1;
const NUM_GALAXY_ADVANCES: usize = 39;
/// A Galaxy Advance card's damage word: this bit and its row.
const GA_DAMAGE_ROW: u32 = 0x8000;
const NUM_BROTHER_CARDS: usize = 12;
/// Each form's Opponent Noise card (none and Rogue have none): the cards
/// go Cancer, Corvus, Crown, Cygnus, Gemini, Libra, Ophiuca, Taurus,
/// Wolf, Virgo.
const OPPONENT_CARDS: [Option<usize>; NUM_NOISE_FORMS] =
    [None, Some(5), Some(1), Some(0), Some(4), Some(6), Some(3), Some(7), Some(9), Some(2), Some(8), None];
const SATELLITE_ACCESS_CARD: usize = 10;
const METEOR_ACCESS_CARD: usize = 11;
/// The BCD Access Port servers' cards (`subscreen_infotbl.bin` entry
/// 14): 57 servers (0 empty) of 35 card IDs, 7 rows of 5.
const SERVERS_ENTRY: usize = 14;
pub const SERVER_ROWS: usize = 7;
/// The folder table (`subscreen_infotbl.bin` entry 1, the same in all
/// four carts): 64 entries of 30 card IDs and a Noise form byte. Entries
/// 0-3 are the default folders, 4-33 the 30 Transformation Archives
/// (Taurus, Cygnus, Libra, Ophiuca, Gemini, Cancer, Wolf, Crown, Virgo,
/// Corvus; F1, F2, F3 each), the rest unused Cannon filler.
const FOLDERS_ENTRY: usize = 1;
const FOLDER_RECORD: usize = 0x3e;
/// The folder names in `mess_static.bin`, by folder table entry (US
/// "TaurusF1", JP "オックスF1").
const FOLDER_NAMES_BLOCK: usize = 12;
/// The first archive's folder table entry, and how many there are.
const FIRST_ARCHIVE_ENTRY: usize = 4;
pub const NUM_ARCHIVES: usize = 30;
/// An archive's ID, as a folder entry holds it: item list 6 (0x3000) plus
/// its folder table entry.
pub const FIRST_ARCHIVE_ID: u16 = 0x3000 + FIRST_ARCHIVE_ENTRY as u16;
pub const SERVER_COLUMNS: usize = 5;
const SERVER_CARDS: usize = SERVER_ROWS * SERVER_COLUMNS;
/// The size a Standard card's picture shows at (see [`picture`]).
pub const CARD_PICTURE_SIZE: (u32, u32) = (72, 54);

/// The marks' frames.
pub const MARK_SWORD: usize = 7;
pub const MARK_BREAK: usize = 8;
pub const MARK_WIND: usize = 9;
/// The side of the box the element and property frames draw.
pub const MARK_ICON_SIZE: u32 = 12;

/// An ability: one level of one effect.
#[derive(Clone, Debug)]
pub struct Ability {
    pub id: u16,
    /// The effect the battle code checks; abilities of one effect at
    /// different capacities share it.
    pub effect: u16,
    pub level: u8,
    pub name: String,
    pub description: String,
    /// What it takes of the Ability Wave.
    pub capacity: u16,
    /// Where the game's Ability Wave screen lists the effect when it sorts
    /// by ID (capacity record byte 0; then by level, the dearest first).
    pub sort_key: u8,
    /// Abilities of one group replace each other when equipped (most
    /// effects are a group of their own).
    pub group: u8,
}

/// A Noise Card.
#[derive(Clone, Debug)]
pub struct NoiseCard {
    pub number: u8,
    /// 0 Hearts, 1 Diamonds, 2 Spades, 3 Clubs, 4 Joker.
    pub suit: u8,
    /// 1-13; 0 for the Jokers.
    pub rank: u8,
    /// The ability it gives.
    pub ability: u16,
    pub name: String,
}

/// A Purpose: its name, and the abilities it adds when Finalizing.
#[derive(Clone, Debug)]
pub struct Purpose {
    pub name: String,
    pub abilities: Vec<u16>,
}

/// A Mega Weapon: the Buster's starting levels and its extra effect.
#[derive(Clone, Debug)]
pub struct MegaWeapon {
    pub id: u16,
    pub name: String,
    pub description: String,
    pub attack: u8,
    pub rapid: u8,
    pub charge: u8,
    /// 0 none; the others from the descriptions (RE notes `docs/save.md`).
    pub effect: u8,
}

/// The cart image's ARM9 static binary, by RAM address.
struct Arm9<'a> {
    rom: &'a [u8],
}

impl Arm9<'_> {
    /// The whole ARM9 binary as the header places it.
    fn code(&self) -> &[u8] {
        let word = |at: usize| {
            self.rom
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .unwrap_or(0) as usize
        };
        self.rom.get(word(0x20)..word(0x20) + word(0x2c)).unwrap_or(&[])
    }

    fn get(&self, addr: u32) -> &[u8] {
        let word = |at: usize| {
            self.rom
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .unwrap_or(0)
        };
        let (offset, ram, len) = (word(0x20) as usize, word(0x28), word(0x2c) as usize);
        addr.checked_sub(ram)
            .filter(|at| (*at as usize) < len)
            .and_then(|at| self.rom.get(offset + at as usize..offset + len))
            .unwrap_or(&[])
    }
}

/// Nintendo LZ11 (type 0x11), as the message archives use it.
fn unlz11(src: &[u8]) -> Option<Vec<u8>> {
    let byte = |i: usize| src.get(i).copied();
    if byte(0)? != 0x11 {
        return None;
    }
    let (mut size, mut pos) = (
        byte(1)? as usize | (byte(2)? as usize) << 8 | (byte(3)? as usize) << 16,
        4,
    );
    if size == 0 {
        size = u32::from_le_bytes(src.get(4..8)?.try_into().unwrap()) as usize;
        pos = 8;
    }
    let mut out = Vec::with_capacity(size);
    while out.len() < size {
        let flags = byte(pos)?;
        pos += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags & (0x80 >> bit) == 0 {
                out.push(byte(pos)?);
                pos += 1;
                continue;
            }
            let b0 = byte(pos)? as usize;
            let (count, disp) = match b0 >> 4 {
                0 => {
                    let (b1, b2) = (byte(pos + 1)? as usize, byte(pos + 2)? as usize);
                    pos += 3;
                    (((b0 & 0xf) << 4 | b1 >> 4) + 0x11, ((b1 & 0xf) << 8 | b2) + 1)
                }
                1 => {
                    let (b1, b2, b3) = (byte(pos + 1)? as usize, byte(pos + 2)? as usize, byte(pos + 3)? as usize);
                    pos += 4;
                    (((b0 & 0xf) << 12 | b1 << 4 | b2 >> 4) + 0x111, ((b2 & 0xf) << 8 | b3) + 1)
                }
                n => {
                    let b1 = byte(pos + 1)? as usize;
                    pos += 2;
                    (n + 1, ((b0 & 0xf) << 8 | b1) + 1)
                }
            };
            for _ in 0..count {
                out.push(*out.get(out.len().checked_sub(disp)?)?);
            }
        }
    }
    out.truncate(size);
    Some(out)
}

/// One entry of one of the game's archives: a table of (offset, size)
/// words, a size with bit 31 set being LZ11 that runs to the next
/// entry's offset.
fn archive_entry(archive: &[u8], index: usize) -> Option<Vec<u8>> {
    let word = |at: usize| archive.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let count = word(0)? as usize / 8;
    if index >= count {
        return None;
    }
    let (offset, size) = (word(8 * index)? as usize, word(8 * index + 4)?);
    if size & 0x8000_0000 != 0 {
        let end = (index + 1..count)
            .filter_map(|i| Some((word(8 * i)? as usize, word(8 * i + 4)?)))
            .find(|(_, s)| *s != 0)
            .map(|(o, _)| o)
            .unwrap_or(archive.len());
        unlz11(archive.get(offset..end)?)
    } else {
        Some(archive.get(offset..offset + size as usize)?.to_vec())
    }
}

/// A message archive's message table.
fn message_table(archive: &[u8], index: usize) -> Option<Vec<Vec<u16>>> {
    let block = archive_entry(archive, index)?;
    // A message table: " GSM", u16 0x100, the message count at +6, then
    // (offset, length) u16 pairs from +0xc.
    let half = |at: usize| block.get(at..at + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()));
    let messages = half(6)? as usize;
    (0..messages)
        .map(|i| {
            let (at, len) = (half(0xc + 4 * i)? as usize, half(0xe + 4 * i)? as usize);
            (0..len).map(|k| Some(half(at + 2 * k)? ^ 0x5555)).collect()
        })
        .collect()
}

/// A message's text. The US carts write ASCII as itself, except that
/// the space is 0x5f; the few other codes the cards use are the version
/// marks after Mega and Giga names. Control codes (0xe000 up, numbers
/// the game fills in) drop out, and so does the padding that fills a
/// description's lines out to 12.
fn decode(codes: &[u16]) -> String {
    let mut text = String::new();
    for &code in codes {
        match code {
            0x0a => text.push('\n'),
            0x5f => text.push(' '),
            0x20..=0x7e => text.push(code as u8 as char),
            0x5d50 => text.push_str("[V2]"),
            0x25c7 => text.push_str("[V3]"),
            0x2165 => text.push_str("[GA]"),
            0x2163 => text.push_str("[GX]"),
            0xff1f => text.push('?'),
            // The full-width R of the bosses' [R] names (SpadMgnesR).
            0xff32 => text.push('R'),
            _ => {}
        }
    }
    text.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n")
}

/// A JP cart's message. Its character codes are Unicode code points
/// (TextPet's `rnr3-utf8.tbl` differs from Unicode only in the marks):
/// kana and kanji, full-width digits and letters, 0xff3f the padding
/// space. The marks are the US carts' codes. Control codes (0xe000 up
/// to the full-width forms) drop out, and so does the padding at the
/// ends of a description's lines.
fn decode_japanese(codes: &[u16]) -> String {
    let mut text = String::new();
    for &code in codes {
        match code {
            0x0a => text.push('\n'),
            0xff3f => text.push('\u{3000}'),
            0x5d50 => text.push_str("[V2]"),
            0x25c7 => text.push_str("[V3]"),
            0x2165 => text.push_str("[GA]"),
            0x2163 => text.push_str("[GX]"),
            0x0000..=0x001f | 0xe000..=0xf8ff => {}
            c => text.extend(char::from_u32(c as u32)),
        }
    }
    text.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n")
}

/// The Results screen's Zenny picture: `btl_result.bin` entry 6, a
/// sprite file (four u32 offsets: tiles, palettes, frames, cells; the
/// same in all 4 versions). Frame 0 is the Zenny coins: 64 tiles laid out
/// as a Standard card picture, palette 0; colour 0 is see-through.
fn zenny_picture(archive: &[u8]) -> Option<Picture> {
    results_picture(archive, RESULTS_ZENNY)
}

/// The Results screen's pictures in `btl_result.bin` entry 6, by its
/// animations (0-4: Zenny, HP+, HP MAX, NO DATA, BLANK OPP, as `mess_battle`
/// block 0 messages 48-52 name them): (first tile, palette). Each is 64
/// tiles laid out as a Standard card picture (RE notes `docs/card_art.md`).
const RESULTS_ZENNY: (usize, usize) = (0, 0);
/// "NO DATA": what Card Finder shows after a battle that drops no card.
const RESULTS_NO_DATA: (usize, usize) = (192, 3);

/// One of the Results screen's pictures ([`RESULTS_ZENNY`]...): `first`
/// tile on, in palette `palette`; colour 0 see-through.
fn results_picture(archive: &[u8], (first, palette): (usize, usize)) -> Option<Picture> {
    sprite_card(&archive_entry(archive, 6)?, first, palette)
}

/// The Results screen's ABILITY card, what it shows for an ability
/// reward: `btl_result_local.bin` entry 1 (in `com/` on every cart, the
/// same in all 4 versions), a sprite file of one frame, 64 tiles laid out
/// as a Standard card picture, palette 0.
fn ability_picture(archive: &[u8]) -> Option<Picture> {
    sprite_card(&archive_entry(archive, 1)?, 0, 0)
}

/// A card-sized picture in a sprite file (four u32 offsets: tiles,
/// palettes, frames, cells): 64 tiles from `first` laid out as a Standard
/// card picture, in palette `palette`; colour 0 see-through.
fn sprite_card(data: &[u8], first: usize, palette: usize) -> Option<Picture> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (tiles_at, palettes_at) = (word(0)?, word(4)?);
    let header = word(tiles_at + 4)?;
    let start = tiles_at + header + first * 32;
    let tiles = data.get(start..start + 64 * 32)?;
    let palette = data.get(palettes_at + 4 + 32 * palette..palettes_at + 4 + 32 * (palette + 1))?;
    let mut with_header = vec![0u8; 12];
    with_header.extend_from_slice(tiles);
    let mut img = picture(&with_header, palette)?;
    let c = u16::from_le_bytes([palette[0], palette[1]]) as u32;
    let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
    let clear = [channel(0), channel(5), channel(10)];
    for p in img.pixels_mut() {
        if p.0[..3] == clear {
            p.0[3] = 0;
        }
    }
    Some(img)
}

/// Split a picture's side into sprite-sized runs, largest first.
fn split(mut n: u32) -> Vec<u32> {
    let mut out = vec![];
    for size in [64, 32, 16, 8] {
        while n >= size {
            out.push(size);
            n -= size;
        }
    }
    out
}

/// The sprites a picture's tiles fill, in tile order: rows of pieces,
/// each `split` both ways. The DS draws neither 64x16 nor 64x8, so those
/// pieces are two 32-wide sprites; a 16x64 piece is two 32-tall ones.
fn sprites(width: u32, height: u32) -> Vec<(u32, u32, u32, u32)> {
    const DRAWABLE: [(u32, u32); 12] = [
        (8, 8),
        (16, 16),
        (32, 32),
        (64, 64),
        (16, 8),
        (32, 8),
        (32, 16),
        (64, 32),
        (8, 16),
        (8, 32),
        (16, 32),
        (32, 64),
    ];
    let mut out = vec![];
    let mut y = 0;
    for h in split(height) {
        let mut x = 0;
        for w in split(width) {
            if DRAWABLE.contains(&(w, h)) {
                out.push((x, y, w, h));
            } else if w == 64 {
                out.extend([(x, y, 32, h), (x + 32, y, 32, h)]);
            } else {
                out.extend([(x, y, w, 32), (x, y + 32, w, 32)]);
            }
            x += w;
        }
        y += h;
    }
    out
}

/// A card picture: a 12-byte header, then 4-bit 8x8 tiles (low nibble
/// left) filling [`sprites`] of a size the tile count gives, coloured
/// by a 16-colour BGR555 palette. A count of twice a size's is two
/// frames, of which the first is the picture. Cropped to the part the
/// game shows (as the RE notes' reference shots have it).
pub(crate) fn picture(tiles: &[u8], palette: &[u8]) -> Option<image::RgbaImage> {
    let tiles = tiles.get(12..)?;
    let count = tiles.len() / 32;
    // (picture, shown part: x, y, width, height)
    let sizes = [
        (64, (72, 56), (0, 0, 72, 54)),
        (108, (96, 72), (3, 2, 90, 68)),
        (154, (112, 88), (2, 2, 108, 84)),
    ];
    let &(_, (width, height), (cx, cy, cw, ch)) = sizes.iter().find(|(n, ..)| count == *n || count == 2 * *n)?;
    let colours: Vec<image::Rgba<u8>> = (0..16)
        .map(|i| {
            let c = u16::from_le_bytes(palette.get(2 * i..2 * i + 2)?.try_into().unwrap()) as u32;
            let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
            Some(image::Rgba([channel(0), channel(5), channel(10), 0xff]))
        })
        .collect::<Option<_>>()?;
    let mut img = image::RgbaImage::new(width, height);
    let mut tile = 0;
    for (x0, y0, w, h) in sprites(width, height) {
        for ty in 0..h / 8 {
            for tx in 0..w / 8 {
                let data = tiles.get(tile * 32..tile * 32 + 32)?;
                for y in 0..8 {
                    for x in 0..8 {
                        let byte = data[(y * 4 + x / 2) as usize];
                        let v = if x & 1 == 1 { byte >> 4 } else { byte & 0xf };
                        img.put_pixel(x0 + tx * 8 + x, y0 + ty * 8 + y, colours[v as usize]);
                    }
                }
                tile += 1;
            }
        }
    }
    Some(image::imageops::crop_imm(&img, cx, cy, cw, ch).to_image())
}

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

/// What the save picker needs from an SF3 cart to lead each save's row
/// with a card of its folder ([`crate::picker_cards`]).
pub struct PickerCards {
    /// Each card's element (0 none, 1 fire, 2 aqua, 3 elec, 4 wood) and
    /// picture (72x54, the folder rows' list icons are scaled from it),
    /// by card ID; `None` for an ID
    /// with no card or no picture.
    pub cards: Vec<Option<(u8, image::RgbaImage)>>,
    /// The White Card sets' four cards, by set number.
    pub white_cards: Vec<[u16; 4]>,
    /// The cart's Transformation Archives ([`Assets::archives`]), for a
    /// folder that holds one.
    pub archives: Vec<Archive>,
}

/// Every Noise form's portrait (0 none ... 11 Rogue; the same forms in
/// every version) from an SF3 cart, for live spectating's list. Builds
/// the whole [`Assets`] once and keeps only these. None for a cart that
/// isn't a supported SF3 one.
pub fn noise_portraits(rom: &[u8]) -> Option<Vec<Option<Picture>>> {
    let offsets: &'static Offsets = match rom.get(0x0c..0x10)? {
        b"CRRE" => &CRRE_00,
        b"CRBE" => &CRBE_00,
        b"CRRJ" => &CRRJ_01,
        b"CRBJ" => &CRBJ_01,
        _ => return None,
    };
    let assets = Assets::new(offsets, rom.to_vec());
    Some((0..NUM_NOISE_FORM_PICTURES).map(|form| assets.noise_art(form).map(|a| a.portrait.clone())).collect())
}

/// The battle screen's HP box and Noise Gauge pieces, for the live
/// spectating list: from `/datbin/com/btl_cockpit.bin`, the same in
/// every version.
pub struct HudArt {
    /// The HP box's cells in each of its palettes (0 normal, 1 orange:
    /// low HP or HP going down, 2 green: HP going up).
    pub hp: Vec<HpCells>,
    /// The Noise box in green, orange and red (56x16).
    pub noise_boxes: Vec<Picture>,
    /// The Noise number's digits 0-9, decimals .0-.9 and "%" (8x16).
    pub noise_digits: Vec<Picture>,
    pub noise_decimals: Vec<Picture>,
    pub noise_percent: Picture,
    /// The battle banners' glyphs (8x16): 0 the bar's left end, 1 the
    /// bar, 2 its right end, 3-28 A-Z, 29 "!", 30-39 the digits.
    pub banner: Vec<Picture>,
}

/// The HP box's left and right caps, a blank cell and the digits 0-9:
/// 8x16 each; and the shadow under it, left, middle and right pieces,
/// 8x8 each.
pub struct HpCells {
    pub left: Picture,
    pub right: Picture,
    pub blank: Picture,
    pub digits: Vec<Picture>,
    pub shadow: Vec<Picture>,
    /// A "?" in the digits' style, for an HP not known yet: the game has
    /// none, so it is the blank cell with [`HP_QUESTION`] in the digits'
    /// colour.
    pub question: Picture,
}

/// The HP box's "?" (the owner's drawing, 2026-12-12): `#` is the
/// digits' colour, `.` the blank cell as it is. 8x16, as a digit cell.
pub const HP_QUESTION: [&str; 16] = [
    "........",
    "........",
    "........",
    "..####..",
    ".######.",
    ".##..##.",
    ".##..##.",
    "....###.",
    "...###..",
    "...##...",
    "........",
    "...##...",
    "...##...",
    "........",
    "........",
    "........",
];

/// The battle HUD's archive: the HP box is raw 4bpp entries 8 px wide
/// (3 left cap, 4 right cap, 5-7 the shadow under it, 8 blank, 9-18 the
/// digits) in one of entry
/// 1's three palettes (the game copies the one it wants into OBJ palette
/// 0 each frame; RE notes docs/hp_box.md); the Noise Gauge is entry 35, a menu sprite file (cells
/// 0-2 the box by colour, 3-12 digits, 13-22 decimals, 23 "%"; cell i
/// with frame i).
const HUD_ARCHIVE: &str = "/datbin/com/btl_cockpit.bin";
/// The battle banners' glyphs (entry 4).
const BANNER_ARCHIVE: &str = "/datbin/com/btl_cockpit_local.bin";

/// [`HudArt`] from an SF3 cart; `None` if it isn't one.
pub fn hud_art(rom: &[u8]) -> Option<HudArt> {
    match rom.get(0x0c..0x10)? {
        b"CRRE" | b"CRBE" | b"CRRJ" | b"CRBJ" => {}
        _ => return None,
    }
    let cart = nds::Cart::new(rom.to_vec());
    let archive = cart.file(HUD_ARCHIVE);
    let palettes = archive_entry(archive, 1)?;
    // BGR555 as the screen shows it (5 bits to 6, then 8).
    let colours = |palette: usize| -> Vec<image::Rgba<u8>> {
        (0..16)
            .map(|i| {
                let at = 32 * palette + 2 * i;
                let c = palettes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
                let expand = |v: u16| {
                    let v = ((v & 0x1f) * 2) as u8;
                    (v << 2) | (v >> 4)
                };
                image::Rgba([expand(c), expand(c >> 5), expand(c >> 10), if i == 0 { 0 } else { 0xff }])
            })
            .collect()
    };
    let tile = |index: usize, colours: &[image::Rgba<u8>]| -> Option<Picture> {
        let data = archive_entry(archive, index)?;
        let h = (data.len() / 4) as u32;
        if h == 0 {
            return None;
        }
        Some(image::RgbaImage::from_fn(8, h, |x, y| {
            let byte = data[(y * 4 + x / 2) as usize];
            colours[(if x & 1 == 1 { byte >> 4 } else { byte & 0xf }) as usize]
        }))
    };
    let gauge = archive_entry(archive, 35)?;
    // The menu sprites' colours are c * 255 / 31; the screen's 6-bit
    // ones as the HP box's.
    let screen_colours = |mut img: Picture| {
        for p in img.pixels_mut() {
            for c in &mut p.0[..3] {
                let v = ((*c as u32 * 31 + 127) / 255 * 2) as u8;
                *c = (v << 2) | (v >> 4);
            }
        }
        img
    };
    let cell = |i: usize| Some(screen_colours(menu_sprite(&gauge, i, i)?));
    // The banners: btl_cockpit_local.bin entry 4, a menu sprite file of
    // 40 one-glyph cells (cell i with frame i), the same in every
    // version (RE notes docs/turn_banner.md).
    let local = [BANNER_ARCHIVE, "/datbin/eng/btl_cockpit_local.bin", "/datbin/jpn/btl_cockpit_local.bin"]
        .iter()
        .map(|path| cart.file(path))
        .find(|f| !f.is_empty())?;
    let glyphs = archive_entry(local, 4)?;
    let glyph = |i: usize| Some(screen_colours(menu_sprite(&glyphs, i, i)?));
    let cells = |palette: usize| -> Option<HpCells> {
        let colours = colours(palette);
        let blank = tile(8, &colours)?;
        let mut question = blank.clone();
        for (y, row) in HP_QUESTION.iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                if c == b'#' && (x as u32) < question.width() && (y as u32) < question.height() {
                    // Colour 3: the digits' (2 is the cell's).
                    question.put_pixel(x as u32, y as u32, colours[3]);
                }
            }
        }
        Some(HpCells {
            left: tile(3, &colours)?,
            right: tile(4, &colours)?,
            blank,
            question,
            digits: (9..19).map(|i| tile(i, &colours)).collect::<Option<_>>()?,
            shadow: (5..8).map(|i| tile(i, &colours)).collect::<Option<_>>()?,
        })
    };
    Some(HudArt {
        hp: (0..3).map(cells).collect::<Option<_>>()?,
        noise_boxes: (0..3).map(cell).collect::<Option<_>>()?,
        noise_digits: (3..13).map(cell).collect::<Option<_>>()?,
        noise_decimals: (13..23).map(cell).collect::<Option<_>>()?,
        noise_percent: cell(23)?,
        banner: (0..40).map(glyph).collect::<Option<_>>()?,
    })
}

impl HudArt {
    /// The HP box with `hp` (up to 4 digits, right-aligned) in `palette`
    /// (0 normal, 1 orange, 2 green), 48x18: the box and, its last two
    /// rows, the shadow under it (matched against a battle frame).
    pub fn hp_box(&self, hp: u32, palette: usize) -> Picture {
        let digits = hp.min(9999).to_string();
        let mut out = image::RgbaImage::new(48, 18);
        let set = &self.hp[palette.min(2)];
        let cells = std::iter::once(&set.left)
            .chain((digits.len()..4).map(|_| &set.blank))
            .chain(digits.bytes().map(|d| &set.digits[(d - b'0') as usize]))
            .chain(std::iter::once(&set.right));
        for (i, cell) in cells.enumerate() {
            image::imageops::overlay(&mut out, cell, 8 * i as i64, 0);
        }
        let shadow = std::iter::once(&set.shadow[0])
            .chain(std::iter::repeat_n(&set.shadow[1], 4))
            .chain(std::iter::once(&set.shadow[2]));
        for (i, piece) in shadow.enumerate() {
            image::imageops::overlay(&mut out, piece, 8 * i as i64, 16);
        }
        out
    }

    /// The short turn banner, "TURN n" on the orange bar (88x16): the
    /// game's "TURN n START!" glyphs up to the number, then the bar's end.
    /// The number (1-99) stands over the 2nd and 3rd bar glyphs after
    /// TURN as the game puts it: two digits 8 px apart, one 4 px in.
    pub fn turn_banner(&self, turn: u32) -> Picture {
        let letter = |c: u8| 3 + (c - b'A') as usize;
        let parts = [0, 1, letter(b'T'), letter(b'U'), letter(b'R'), letter(b'N'), 1, 1, 1, 1, 2];
        let mut out = image::RgbaImage::new(8 * parts.len() as u32, 16);
        for (i, &g) in parts.iter().enumerate() {
            image::imageops::overlay(&mut out, &self.banner[g], 8 * i as i64, 0);
        }
        let turn = turn.clamp(1, 99) as usize;
        let digit = |d: usize| &self.banner[30 + d];
        if turn >= 10 {
            image::imageops::overlay(&mut out, digit(turn / 10), 8 * 7, 0);
            image::imageops::overlay(&mut out, digit(turn % 10), 8 * 8, 0);
        } else {
            image::imageops::overlay(&mut out, digit(turn), 8 * 7 + 4, 0);
        }
        out
    }

    /// The Noise box in `band` (0 green, 1 orange, 2 red) with `noise`
    /// (tenths of a percent) as the game writes it, or none: 48x17, as
    /// the screen shows it (the box sits at x 208, so its last 8 columns
    /// are past the screen's edge), the box from row 1 (the digits stand
    /// a row above it). The digits at 8, 16 and 24, the decimal at 32,
    /// "%" at 40 (matched against a battle frame).
    pub fn noise_gauge(&self, band: usize, noise: Option<u32>) -> Picture {
        let mut out = image::RgbaImage::new(48, 17);
        image::imageops::overlay(&mut out, &self.noise_boxes[band.min(2)], 0, 1);
        if let Some(noise) = noise {
            let noise = noise.min(9999);
            let whole = noise / 10;
            let mut put = |cell: &Picture, x: i64| image::imageops::overlay(&mut out, cell, x, 0);
            if whole >= 100 {
                put(&self.noise_digits[(whole / 100) as usize], 8);
            }
            if whole >= 10 {
                put(&self.noise_digits[(whole / 10 % 10) as usize], 16);
            }
            put(&self.noise_digits[(whole % 10) as usize], 24);
            put(&self.noise_decimals[(noise % 10) as usize], 32);
            put(&self.noise_percent, 40);
        }
        out
    }
}

/// Noise forms with pictures: none, then Libra ... Rogue.
const NUM_NOISE_FORM_PICTURES: usize = 12;

/// [`PickerCards`] from an SF3 cart. Builds the whole [`Assets`] once and
/// keeps only that. None for a cart that isn't a supported SF3 one.
pub fn picker_cards(rom: &[u8]) -> Option<PickerCards> {
    let offsets: &'static Offsets = match rom.get(0x0c..0x10)? {
        b"CRRE" => &CRRE_00,
        b"CRBE" => &CRBE_00,
        b"CRRJ" => &CRRJ_01,
        b"CRBJ" => &CRBJ_01,
        _ => return None,
    };
    Some(picker_cards_from(&Assets::new(offsets, rom.to_vec())))
}

/// [`PickerCards`] from a cart's [`Assets`] already built (the save
/// editor's, Mod and Patches included).
pub fn picker_cards_from(assets: &Assets) -> PickerCards {
    use sango_gamesupport_common_dataview::rom::Assets as _;
    let cards = (0..assets.num_chips())
        .map(|id| Some((assets.raw(id)?[0] >> 2 & 0x7, assets.pictures(id)?.0.clone())))
        .collect();
    PickerCards {
        cards,
        white_cards: assets.white_cards.clone(),
        archives: assets.archives.clone(),
    }
}

/// The list icon: the picture at half size, 36 px wide (36x27 for the
/// 72x54 art), the size the folder rows draw it at, one pixel for one.
fn icon(picture: &image::RgbaImage) -> image::RgbaImage {
    let scale = 36.0 / picture.width().max(picture.height()) as f32;
    let (w, h) = (
        (picture.width() as f32 * scale).round() as u32,
        (picture.height() as f32 * scale).round() as u32,
    );
    image::imageops::resize(picture, w, h, image::imageops::FilterType::Lanczos3)
}

/// The menus' sprite file (the element and property marks): a header of
/// offsets (tiles, palette, ...); the tile block opens with u16 tiles per
/// frame, u16 tile count, u32 header size, then a (u16 tile count, u16
/// first tile) pair per frame; the palette with u16 5, u16 1, then 16
/// BGR555 colours, the first transparent. Frames are 2 tiles wide.
fn marks(data: &[u8]) -> Vec<image::RgbaImage> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let half = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()) as usize);
    let (Some(tiles_at), Some(palette_at)) = (word(0), word(4)) else {
        return vec![];
    };
    let Some(header_size) = word(tiles_at + 4) else {
        return vec![];
    };
    let colours: Vec<image::Rgba<u8>> = (0..16)
        .map(|i| {
            let c = half(palette_at + 4 + 2 * i).unwrap_or(0) as u32;
            let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
            image::Rgba([channel(0), channel(5), channel(10), if i == 0 { 0 } else { 0xff }])
        })
        .collect();
    let tiles = tiles_at + header_size;
    (0..10)
        .map_while(|frame| {
            let (count, first) = (half(tiles_at + 8 + 4 * frame)?, half(tiles_at + 10 + 4 * frame)?);
            let mut img = image::RgbaImage::new(16, (count / 2 * 8) as u32);
            for t in 0..count {
                let tile = data.get(tiles + (first + t) * 32..tiles + (first + t) * 32 + 32)?;
                for y in 0..8 {
                    for x in 0..8 {
                        let byte = tile[y * 4 + x / 2];
                        let v = if x & 1 == 1 { byte >> 4 } else { byte & 0xf };
                        img.put_pixel((t % 2 * 8 + x) as u32, (t / 2 * 8 + y) as u32, colours[v as usize]);
                    }
                }
            }
            Some(img)
        })
        .collect()
}

/// One cell of a menu sprite file (as [`marks`] reads the tiles and
/// palette), drawn with `frame`'s tiles. The cells section is a u16
/// count, u16 0 and a u32 offset per cell; a cell is 8-byte objects, the
/// first drawn on top: u8 tile (in 2-tile steps from the frame's first),
/// s8 x, s8 y, u8 size, u8 shape (the DS's), u8 flip (1 horizontal, 2
/// vertical), u8 last (bit 0 ends the cell), u8 tile high byte. Tiles run
/// row by row through an object.
fn menu_sprite(data: &[u8], frame: usize, cell: usize) -> Option<image::RgbaImage> {
    menu_sprite_placed(data, frame, cell, 0).map(|(img, _)| img)
}

/// [`menu_sprite`] in palette `palette` (the file's palettes one after
/// the other), with where the cell's origin falls in the picture.
fn menu_sprite_placed(
    data: &[u8],
    frame: usize,
    cell: usize,
    palette: usize,
) -> Option<(image::RgbaImage, (i32, i32))> {
    const SIZES: [[(i32, i32); 4]; 3] = [
        [(8, 8), (16, 16), (32, 32), (64, 64)],
        [(16, 8), (32, 8), (32, 16), (64, 32)],
        [(8, 16), (8, 32), (16, 32), (32, 64)],
    ];
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let half = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()) as usize);
    let (tiles_at, palette_at, cells_at) = (word(0)?, word(4)?, word(12)?);
    let tiles = tiles_at + word(tiles_at + 4)?;
    let first = half(tiles_at + 10 + 4 * frame)?;
    let colours: Vec<image::Rgba<u8>> = (0..16)
        .map(|i| {
            let c = half(palette_at + 4 + 32 * palette + 2 * i).unwrap_or(0) as u32;
            let channel = |shift: u32| ((c >> shift & 0x1f) * 255 / 31) as u8;
            image::Rgba([channel(0), channel(5), channel(10), if i == 0 { 0 } else { 0xff }])
        })
        .collect();
    let mut at = cells_at + word(cells_at + 4 + 4 * cell)?;
    // (first tile, x, y, width, height, flip)
    let mut objects = vec![];
    loop {
        let o = data.get(at..at + 8)?;
        let (w, h) = *SIZES.get(o[4] as usize)?.get(o[3] as usize)?;
        let tile = first + 2 * (o[0] as usize | (o[7] as usize) << 8);
        objects.push((tile, o[1] as i8 as i32, o[2] as i8 as i32, w, h, o[5]));
        at += 8;
        if o[6] & 1 != 0 {
            break;
        }
    }
    let left = objects.iter().map(|o| o.1).min()?;
    let top = objects.iter().map(|o| o.2).min()?;
    let width = objects.iter().map(|o| o.1 + o.3).max()? - left;
    let height = objects.iter().map(|o| o.2 + o.4).max()? - top;
    let mut img = image::RgbaImage::new(width as u32, height as u32);
    for &(tile, x, y, w, h, flip) in objects.iter().rev() {
        for py in 0..h {
            for px in 0..w {
                let sx = if flip & 1 != 0 { w - 1 - px } else { px };
                let sy = if flip & 2 != 0 { h - 1 - py } else { py };
                let t = tile + (sy / 8 * (w / 8) + sx / 8) as usize;
                let byte = *data.get(tiles + t * 32 + (sy % 8 * 4 + sx % 8 / 2) as usize)?;
                let v = if sx & 1 == 1 { byte >> 4 } else { byte & 0xf };
                if v != 0 {
                    img.put_pixel((x - left + px) as u32, (y - top + py) as u32, colours[v as usize]);
                }
            }
        }
    }
    Some((img, (-left, -top)))
}

/// `picture` without its fully transparent edge rows and columns (the
/// sprite's objects are whole tiles; the art inside them is smaller: the
/// folder list's "E" is 11x11 in a 16x16 object).
fn trim_transparent(picture: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = picture.dimensions();
    let opaque = |x: u32, y: u32| picture.get_pixel(x, y)[3] != 0;
    let cols: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| opaque(x, y))).collect();
    let rows: Vec<u32> = (0..h).filter(|&y| (0..w).any(|x| opaque(x, y))).collect();
    match (cols.first(), cols.last(), rows.first(), rows.last()) {
        (Some(&l), Some(&r), Some(&t), Some(&b)) => {
            image::imageops::crop_imm(picture, l, t, r - l + 1, b - t + 1).to_image()
        }
        _ => picture.clone(),
    }
}

/// A title screen mark (ov012 RJ US `0x0212e3e0` on sets each one's
/// animation): the stars are the language's `title_local.bin` entry 3,
/// animations S COMP 0, M COMP 1, G COMP 2, SS 3, AJ 4, Σ 5, Rogue 7
/// (gold palette 0 on the top row, silver 1 on the bottom, from the
/// animations); the version emblem is `title.bin` entry 17, animation 0.
fn title_mark(cart: &nds::Cart, offsets: &Offsets, star: MainMenuStar) -> Option<Picture> {
    let (data, animation) = match star {
        MainMenuStar::Emblem => (archive_entry(cart.file("/datbin/com/title.bin"), 17)?, 0),
        star => {
            let local = offsets.marks.0.replace("subscreen_local", "title_local");
            let animation = match star {
                MainMenuStar::StandardComplete => 0,
                MainMenuStar::MegaComplete => 1,
                MainMenuStar::GigaComplete => 2,
                MainMenuStar::Sirius => 3,
                MainMenuStar::AceJoker => 4,
                MainMenuStar::Sigma => 5,
                _ => 7,
            };
            (archive_entry(cart.file(&local), 3)?, animation)
        }
    };
    let (cell, palette) = first_cell(&data, animation)?;
    menu_sprite_placed(&data, 0, cell, palette).map(|(img, _)| img)
}

/// A menu sprite file's animation (the section at header word 2: u32
/// count, then a u32 offset per animation from the section; 4-byte steps
/// of u8 cell, u8 duration, u8 flags, u8 palette): its first step's cell
/// and palette.
fn first_cell(data: &[u8], animation: usize) -> Option<(usize, usize)> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let section = word(8)?;
    if animation >= word(section)? {
        return None;
    }
    let step = section + word(section + 4 + 4 * animation)?;
    Some((*data.get(step)? as usize, *data.get(step + 3)? as usize))
}

/// The folder screen's card panel (the language's `subscreen_local.bin`
/// entry 0, cell 0, frame 0; ov112 resource slot 0x1e), whose palette is
/// the card's frame style: 6 for a Black Ace Brother's card, 9 for a Red
/// Joker one's (RJ US `func_ov137_021759e8`). Its picture window is the
/// 77x59 rectangle from (-49, -28) of the cell's origin; a Brother's
/// face is drawn over it.
const CARD_PANEL_ENTRY: usize = 0;
/// The folder screen's EQUIPD label (frame 0 on, 1 off) and the folder
/// list's "E", in the language's `subscreen_local.bin`.
const EQUIPPED_LABEL_ENTRY: usize = 4;
const EQUIPPED_FOLDER_ENTRY: usize = 2;
const CARD_PANEL_PALETTES: [usize; 2] = [6, 9];
const CARD_PANEL_WINDOW: (i32, i32) = (-49, -28);
const CARD_PANEL_WINDOW_SIZE: (u32, u32) = (77, 59);
/// Where a Standard card's 72x54 picture sits in the window.
const CARD_PANEL_PICTURE: (i32, i32) = (2, 2);
/// The panel's cell with the top left tab, which cell 0 leaves out, and
/// its frame with no label: the window's corner with only the line that
/// runs up from cell 0's (the others hold the class labels and their
/// patterns).
const CARD_PANEL_TAB_CELL: usize = 1;
const CARD_PANEL_PLAIN_TAB: usize = 1;

/// The window of the card panel in palette `palette`, cut to a Standard
/// card's picture (at [`CARD_PANEL_PICTURE`] in it).
fn card_panel_background(data: &[u8], palette: usize) -> Option<image::RgbaImage> {
    let window = card_panel_window(data, palette)?;
    let (w, h) = CARD_PICTURE_SIZE;
    let (x, y) = CARD_PANEL_PICTURE;
    Some(image::imageops::crop_imm(&window, x as u32, y as u32, w, h).to_image())
}

/// The card panel's whole picture window in palette `palette`.
fn card_panel_window(data: &[u8], palette: usize) -> Option<image::RgbaImage> {
    let (w, h) = CARD_PANEL_WINDOW_SIZE;
    let (x, y) = CARD_PANEL_WINDOW;
    let mut picture = image::RgbaImage::new(w, h);
    // Cell 0 leaves out the panel's top left 64x32, the tab, which the
    // tab's cell draws in a frame per tab; its bottom rows are the
    // window's top left corner, plain in the frame with no label.
    for (cell, frame) in [(CARD_PANEL_TAB_CELL, CARD_PANEL_PLAIN_TAB), (0, 0)] {
        let (part, (ox, oy)) = menu_sprite_placed(data, frame, cell, palette)?;
        image::imageops::overlay(&mut picture, &part, (-ox - x) as i64, (-oy - y) as i64);
    }
    Some(picture)
}

/// A decoded picture.
pub type Picture = image::RgbaImage;

/// How many team logo numbers the game knows (`func_0202c0e0` reads any
/// other number as 0).
pub const NUM_TEAM_LOGOS: usize = 11;
/// The team logos' file IDs: the menu sprite archive's (`subscreen.bin`).
const TEAM_LOGO_ARCHIVE: u32 = 0x5003;
/// The block of `mess_static.bin` with each team's Purpose text, by the
/// team's number (the same as its logo's; both languages).
const TEAM_PURPOSES_BLOCK: usize = 1;
/// The block of `mess_static.bin` with the characters' names, by
/// character ID (3 Luna; both languages).
const CHARACTER_NAMES_BLOCK: usize = 3;
/// The box every team logo is drawn in, so a hand-drawn one (40x48) and
/// the teams' (up to 52x56) sit where the game puts them: the sprite's
/// origin goes at [`TEAM_LOGO_ORIGIN`].
pub const TEAM_LOGO_CANVAS: (u32, u32) = (56, 56);
/// Black Ace's and Red Joker's mugshots in the field sprite archive,
/// counted from the Noise-less portrait ([`Offsets::portraits`]).
const VERSION_MUGSHOT_BLACK_ACE: usize = 62;
const VERSION_MUGSHOT_RED_JOKER: usize = 63;
/// The Custom Screen's METEOR SERVER ACCESS banners (shown when Finalize
/// can be used): `btl_custom_local.bin` entries 4 (Black Ace) and 5 (Red
/// Joker), 128x64, the same in all four carts.
const VERSION_BANNERS: (&str, [usize; 2]) = ("/datbin/com/btl_custom_local.bin", [4, 5]);
pub const TEAM_LOGO_ORIGIN: (i32, i32) = (28, 29);
/// Where a hand-drawn logo's top left corner falls from the origin (its
/// frame, logo 0's sprite, is drawn from (-20, -24)).
pub const HAND_DRAWN_LOGO_AT: (i32, i32) = (-20, -24);

/// A sprite placed on the [`TEAM_LOGO_CANVAS`] with its origin at
/// [`TEAM_LOGO_ORIGIN`]; whatever falls outside is cut.
fn team_logo_canvas(sprite: &Picture, origin: (i32, i32)) -> Picture {
    let (w, h) = TEAM_LOGO_CANVAS;
    let mut canvas = Picture::new(w, h);
    let (dx, dy) = (TEAM_LOGO_ORIGIN.0 - origin.0, TEAM_LOGO_ORIGIN.1 - origin.1);
    for (x, y, p) in sprite.enumerate_pixels() {
        let (cx, cy) = (x as i32 + dx, y as i32 + dy);
        if p.0[3] != 0 && (0..w as i32).contains(&cx) && (0..h as i32).contains(&cy) {
            canvas.put_pixel(cx as u32, cy as u32, *p);
        }
    }
    canvas
}

/// A hand-drawn team logo (40x48, from the save) on the
/// [`TEAM_LOGO_CANVAS`], where the game draws it.
pub fn hand_drawn_logo_canvas(logo: &Picture) -> Picture {
    team_logo_canvas(logo, (-HAND_DRAWN_LOGO_AT.0, -HAND_DRAWN_LOGO_AT.1))
}

/// The Custom Screen's server cards (a Brother slot that holds a BCD
/// Access Port server): `btl_custom_local.bin` entries 6 (Satellite
/// Server) and 7 (Meteor Server), menu sprites of 72x64 whose drawn part
/// is the top 72x54, a Standard card's picture, in their own palettes
/// (RE notes `docs/card_art.md`, "Brother and server cards"; the same in
/// all four versions).
const BATTLE_SERVER_CARDS: (&str, [usize; 2]) = ("/datbin/com/btl_custom_local.bin", [6, 7]);

/// A battle server card, cut to the part that is drawn.
fn battle_server_card(archive: &[u8], entry: usize) -> Option<Picture> {
    let card = menu_sprite(&archive_entry(archive, entry)?, 0, 0)?;
    let (w, h) = CARD_PICTURE_SIZE;
    (card.width() >= w && card.height() >= h).then(|| image::imageops::crop_imm(&card, 0, 0, w, h).to_image())
}

/// Where a Brother card's Brother came from, which picks its description
/// ([`Assets::brother_card_description`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrotherCardSource {
    Brother,
    SatelliteServer,
    MeteorServer,
    OpponentNoise,
}

/// A Noise form's pictures.
pub struct NoiseArt {
    /// The face on the Brother screen and profile page 1, 40x48.
    pub portrait: Picture,
    /// The Noise card beside a Brother's face on the Brother screen, 40x48.
    pub card: Picture,
    /// The symbol in profile page 2's hexagon, 48x40.
    pub symbol: Picture,
}

/// A Transformation Archive: a premade folder that replaces one of the
/// four folders while its ID is in the folder's entry.
#[derive(Clone, Debug)]
pub struct Archive {
    /// The ID a folder entry holds ([`FIRST_ARCHIVE_ID`] up).
    pub id: u16,
    pub name: String,
    pub cards: [u16; 30],
    /// The Noise form Mega Man fights in (1 Libra ... 10 Wolf).
    pub noise: u8,
}

impl Archive {
    /// 0 F1, 1 F2, 2 F3 (`TransformationArchive_GetLevel`).
    pub fn level(&self) -> u8 {
        ((self.id - FIRST_ARCHIVE_ID) % 3) as u8
    }

    /// The base max HP the game wants before it lets you put the archive
    /// on (`FolderScreen_EquipArchive`): 200 for F2, 350 for F3.
    pub fn min_base_hp(&self) -> u32 {
        [0, 200, 350][self.level() as usize]
    }
}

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

/// The Transformation Archives in the folder table's entry 1 (`folders`,
/// [`FOLDERS_ENTRY`]), named from the folder names (`names`,
/// [`FOLDER_NAMES_BLOCK`]).
fn archives_of(folders: &[u8], names: &[String]) -> Vec<Archive> {
    folders
        .chunks_exact(FOLDER_RECORD)
        .enumerate()
        .skip(FIRST_ARCHIVE_ENTRY)
        .take(NUM_ARCHIVES)
        .map(|(entry, r)| Archive {
            id: 0x3000 + entry as u16,
            name: names.get(entry).map(|n| n.trim().to_string()).unwrap_or_default(),
            cards: std::array::from_fn(|i| u16::from_le_bytes([r[2 * i], r[2 * i + 1]])),
            noise: r[0x3c],
        })
        .collect()
}

/// The Transformation Archives of an SF3 cart (the one a match runs, its
/// Mod and Patches in), read without building its [`Assets`]: the same
/// table [`Assets::archives`] gives for it, names as the cart spells them.
/// None for a cart that isn't a supported SF3 one.
pub fn archives_from_rom(rom: &[u8]) -> Option<Vec<Archive>> {
    let offsets: &'static Offsets = match rom.get(0x0c..0x10)? {
        b"CRRE" => &CRRE_00,
        b"CRBE" => &CRBE_00,
        b"CRRJ" => &CRRJ_01,
        b"CRBJ" => &CRBJ_01,
        _ => return None,
    };
    let cart = nds::Cart::new(rom.to_vec());
    let folders = archive_entry(cart.file(offsets.infotbl), FOLDERS_ENTRY).unwrap_or_default();
    let names: Vec<String> = message_table(cart.file(offsets.names.0), FOLDER_NAMES_BLOCK)
        .unwrap_or_default()
        .iter()
        .map(|m| if offsets.japanese { decode_japanese(m) } else { decode(m) })
        .collect();
    Some(archives_of(&folders, &names))
}

pub struct Assets {
    /// This load's number, unique for the run: what the editor's
    /// picture caches key on (an address can come back for another
    /// cart once this one is freed).
    load_id: usize,
    offsets: &'static Offsets,
    /// How the packages the ROM runs ask the editor to show and allow
    /// things (letters, either version's cards, unobtainable cards).
    display: sango_gamesupport::AssetDisplay,
    cards: Vec<[u8; 16]>,
    names: Vec<String>,
    descriptions: Vec<String>,
    /// `gBattleCards500` (cards 0x500 up) and their names and
    /// descriptions (mess_static 16 / mess_sub 2), by card ID - 0x500.
    cards_500: Vec<[u8; 16]>,
    names_500: Vec<String>,
    descriptions_500: Vec<String>,
    /// Each card's picture and icon, by card ID - 1.
    pictures: Vec<Option<(image::RgbaImage, image::RgbaImage)>>,
    /// The pictures and icons of cards 0x500 up (Brother, server and
    /// Galaxy Advance cards, `gBattleCards500`), by card ID - 0x500.
    pictures_500: Vec<Option<(image::RgbaImage, image::RgbaImage)>>,
    marks: Vec<image::RgbaImage>,
    white_cards: Vec<[u16; 4]>,
    /// Each card's place in the game's "ID" order, by card ID - 1.
    card_order: Vec<u16>,
    /// Each card's place in the game's "ABCD" order, by card ID - 1.
    card_name_order: Vec<u16>,
    abilities: Vec<Ability>,
    noise_cards: Vec<NoiseCard>,
    mega_weapons: Vec<MegaWeapon>,
    /// The battle Results screen's Zenny picture ([`Assets::zenny_picture`]).
    zenny_picture: Option<Picture>,
    /// The battle Results screen's NO DATA picture ([`Assets::no_data_picture`]).
    no_data_picture: Option<Picture>,
    /// The battle Results screen's ABILITY picture ([`Assets::ability_picture`]).
    ability_picture: Option<Picture>,
    purposes: Vec<Purpose>,
    purpose_limits: PurposeLimits,
    purpose_card_labels: Vec<String>,
    /// By Noise form; empty if the cart's files don't decode.
    noise_art: Vec<NoiseArt>,
    /// The Sub Cards' names (SmEnrgy ... SrchEye).
    sub_card_names: Vec<String>,
    hp_memory_names: Vec<String>,
    /// Item list 2's names ([`KEY_ITEM_NAMES_BLOCK`]).
    key_item_names: Vec<String>,
    /// The servers' names by server number ([`SERVER_NAMES_BLOCK`]).
    server_names: Vec<String>,
    /// [`BROTHER_CARDS_FIRST`]'s cards; empty if the cart's files don't
    /// decode.
    brother_cards: Vec<Picture>,
    /// The Brother screen's card for an empty slot while Mega Man has
    /// Rogue Noise ([`Assets::rogue_empty_card`]).
    rogue_empty_card: Option<Picture>,
    /// The field's talking mugshots of Black Ace and Red Joker, 40x48.
    version_mugshots: [Option<Picture>; 2],
    /// The Custom Screen's METEOR SERVER ACCESS banners of Black Ace and
    /// Red Joker, 128x64.
    version_banners: [Option<Picture>; 2],
    /// The folder screen's Brother card backgrounds, Black Ace's and Red
    /// Joker's ([`card_panel_background`]).
    brother_card_backgrounds: [Option<Picture>; 2],
    /// The same, the panel's whole picture window.
    brother_card_windows: [Option<Picture>; 2],
    /// The folder screen's EQUIPD label, on and off ([`equipped_label`](Assets::equipped_label)).
    equipped_labels: [Option<Picture>; 2],
    /// The folder list's "E" ([`equipped_folder_mark`](Assets::equipped_folder_mark)).
    equipped_folder_mark: Option<Picture>,
    /// The Custom Screen's Satellite and Meteor Server cards
    /// ([`BATTLE_SERVER_CARDS`]).
    battle_server_cards: [Option<Picture>; 2],
    /// By server number.
    servers: Vec<[u16; SERVER_CARDS]>,
    /// The Transformation Archives, in ID order.
    archives: Vec<Archive>,
    /// Ace Program's name on Red Joker, from the ability names' table.
    joker_program: String,
    /// The cart's version and its DS menu icon.
    version_icon: Option<(Version, image::RgbaImage)>,
    /// The title screen's marks, in [`MAIN_MENU_STARS`] order
    /// ([`title_mark`]).
    title_marks: Vec<Option<Picture>>,
    boss_records: Vec<BossRecord>,
    ga_time_limits: [u32; NUM_GA_TIME_LIMITS],
    /// By row: the boss record it reads (0 none) and its 12 values.
    galaxy_advances: Vec<(u16, [u16; NUM_GA_DAMAGES])>,
    /// The ten teams' logos by logo number (0 has none), each on the
    /// [`TEAM_LOGO_CANVAS`].
    team_logos: Vec<Option<Picture>>,
    /// Each team's Purpose text, by logo number.
    team_purposes: Vec<String>,
    /// The characters' names, by character ID.
    character_names: Vec<String>,
}

/// A row of the Record screen.
#[derive(Clone, Debug)]
pub struct BossRecord {
    /// The boss's record ID (0x81 Spade Magnes ...).
    pub record: u16,
    /// Its Galaxy Advance card.
    pub card: u16,
    /// The game flag the row needs to be shown.
    pub flag: u16,
    /// The [R] name the screen shows (SpadMgnesR).
    pub name: String,
}

impl Assets {
    /// This load's number, unique for the run (see the field).
    pub fn load_id(&self) -> usize {
        self.load_id
    }

    pub fn new(offsets: &'static Offsets, rom: Vec<u8>) -> Self {
        Self::new_with(offsets, rom, sango_gamesupport::AssetDisplay::default())
    }

    /// [`new`](Self::new), with the text shown as `display` asks (a
    /// package's `[display]`, such as an English translation's names in
    /// full-width letters shown as plain ones).
    pub fn new_with(offsets: &'static Offsets, rom: Vec<u8>, display: sango_gamesupport::AssetDisplay) -> Self {
        load_check_keys(&rom);
        let cart = nds::Cart::new(rom);
        let arm9 = Arm9 { rom: cart.rom() };
        let table = arm9.get(offsets.cards);
        let cards: Vec<[u8; 16]> = table
            .chunks_exact(16)
            .take(NUM_CARDS)
            .map(|c| c.try_into().unwrap())
            .collect();
        let archive = cart.file(offsets.pictures);
        let card_picture = |card: &[u8]| {
            let family = u16::from_le_bytes([card[4], card[5]]) as usize;
            let palette = u16::from_le_bytes([card[6], card[7]]) as usize;
            if family == 0 || palette == 0 {
                return None;
            }
            picture(&archive_entry(archive, family)?, &archive_entry(archive, palette)?)
        };
        let picture_and_icon = |card: &[u8; 16]| {
            let picture = card_picture(card)?;
            let icon = icon(&picture);
            Some((picture, icon))
        };
        // Each card's tile decode and Lanczos icon is its own work, so
        // it runs on all cores (the editor builds these on the window's
        // thread); same pictures, same order.
        let pictures = sango_gamesupport_common_dataview::par_map(cards.len(), |i| picture_and_icon(&cards[i]));
        // gBattleCards500 sits just before gBattleCards in every build.
        let cards_500: Vec<[u8; 16]> = arm9
            .get(offsets.cards - (16 * NUM_CARDS_500) as u32)
            .chunks_exact(16)
            .take(NUM_CARDS_500)
            .map(|c| c.try_into().unwrap())
            .collect();
        let pictures_500 = sango_gamesupport_common_dataview::par_map(cards_500.len(), |i| picture_and_icon(&cards_500[i]));
        let text = |(file, index): (&str, usize)| {
            message_table(cart.file(file), index)
                .unwrap_or_default()
                .iter()
                .map(|m| if offsets.japanese { display.apply(decode_japanese(m)) } else { decode(m) })
                .collect::<Vec<_>>()
        };
        let marks = archive_entry(cart.file(offsets.marks.0), offsets.marks.1)
            .map(|d| marks(&d))
            .unwrap_or_default();
        let infotbl = |entry: usize| archive_entry(cart.file(offsets.infotbl), entry).unwrap_or_default();
        let u16_at = |data: &[u8], at: usize| {
            data.get(at..at + 2)
                .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
                .unwrap_or(0)
        };

        let white_cards = infotbl(8)
            .chunks_exact(8)
            .map(|set| std::array::from_fn(|i| u16_at(set, 2 * i)))
            .collect();

        // The card sort table: 14 bytes per card from card 1, the first
        // u16 the "ID" order key (1-397, unique; 0 for unused IDs), then
        // a name key per language (RE notes docs/card_order.md).
        let card_order = infotbl(4).chunks_exact(14).map(|r| u16_at(r, 0)).collect();
        let name_key = if offsets.japanese { 2 } else { 4 };
        let card_name_order = infotbl(4).chunks_exact(14).map(|r| u16_at(r, name_key)).collect();

        // Each ability ID: an effect and a level (gAbilityEffects), the
        // effect's name and capacity record (14 bytes: u8 sort key, u8 group, u8
        // levels, u8, then a u16 capacity per level).
        let ability_names = text(offsets.ability_names);
        let ability_descriptions = text(offsets.ability_descriptions);
        let records = infotbl(5);
        let effects = arm9.get(offsets.ability_effects);
        let abilities = (0..NUM_ABILITIES)
            .map_while(|i| {
                let effect = u16_at(effects.get(4 * i..4 * i + 4)?, 0);
                let level = u16_at(effects.get(4 * i..4 * i + 4)?, 2) as usize;
                let index = effect.checked_sub(FIRST_ABILITY)? as usize;
                let record = records.get(index * 14..index * 14 + 14)?;
                Some(Ability {
                    id: FIRST_ABILITY + i as u16,
                    effect,
                    level: level as u8,
                    name: ability_names.get(index).cloned().unwrap_or_default(),
                    description: ability_descriptions.get(index).cloned().unwrap_or_default(),
                    capacity: u16_at(record, 4 + 2 * level.min(4)),
                    sort_key: record[0],
                    group: record[1],
                })
            })
            .collect();

        let noise_card_names = text(offsets.noise_card_names);
        // Item names by kind (`func_0202a5a4`): the Sub Cards (0x2000 up)
        // are mess_static block 10 in both languages.
        let sub_card_names = text((offsets.names.0, SUB_CARD_NAMES_BLOCK));
        let hp_memory_names = text((offsets.names.0, HP_MEMORY_NAMES_BLOCK));
        let key_item_names = text((offsets.names.0, KEY_ITEM_NAMES_BLOCK));
        let server_names = text((offsets.names.0, SERVER_NAMES_BLOCK));
        let noise_table = arm9.get(offsets.noise_cards);
        let noise_cards = (0..NUM_NOISE_CARDS)
            .map_while(|i| {
                let r = noise_table.get(10 * i..10 * i + 10)?;
                Some(NoiseCard {
                    number: r[0],
                    suit: r[2],
                    rank: r[3],
                    ability: u16_at(r, 4),
                    name: noise_card_names.get(i).cloned().unwrap_or_default(),
                })
            })
            .collect();

        let weapon_names = text(offsets.mega_weapon_names);
        let weapon_descriptions = text(offsets.mega_weapon_descriptions);
        let weapon_stats = infotbl(2);
        let mega_weapons = (0..NUM_MEGA_WEAPONS)
            .map_while(|i| {
                let s = weapon_stats.get(5 * i..5 * i + 5)?;
                Some(MegaWeapon {
                    id: FIRST_MEGA_WEAPON + i as u16,
                    name: weapon_names.get(i).cloned().unwrap_or_default(),
                    description: weapon_descriptions.get(i).cloned().unwrap_or_default(),
                    attack: s[0],
                    rapid: s[1],
                    charge: s[2],
                    effect: s[3],
                })
            })
            .collect();

        // gPurposeTable: three ability IDs, the count that counts, the
        // Purpose's number.
        let purpose_names = text(offsets.purpose_names);
        let purpose_table = arm9.get(offsets.purposes);
        let purposes = (0..NUM_PURPOSES)
            .map_while(|i| {
                let r = purpose_table.get(8 * i..8 * i + 8)?;
                Some(Purpose {
                    name: purpose_names.get(PURPOSE_NAMES_FIRST + i).cloned().unwrap_or_default(),
                    abilities: (0..(r[6] as usize).min(3)).map(|k| u16_at(r, 2 * k)).collect(),
                })
            })
            .collect();

        let local = cart.file(offsets.marks.0);
        let brother_cards = (BROTHER_CARDS_FIRST..BROTHER_CARDS_FIRST + NUM_BROTHER_CARDS)
            .map(|entry| menu_sprite(&archive_entry(local, entry)?, 0, 0))
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default();
        let brother_card_backgrounds = CARD_PANEL_PALETTES.map(|palette| {
            card_panel_background(&archive_entry(local, CARD_PANEL_ENTRY)?, palette)
        });
        let brother_card_windows = CARD_PANEL_PALETTES.map(|palette| {
            card_panel_window(&archive_entry(local, CARD_PANEL_ENTRY)?, palette)
        });
        let equipped_labels = [0, 1].map(|frame| {
            menu_sprite(&archive_entry(local, EQUIPPED_LABEL_ENTRY)?, frame, 0).map(|p| trim_transparent(&p))
        });
        let equipped_folder_mark = archive_entry(local, EQUIPPED_FOLDER_ENTRY)
            .and_then(|d| menu_sprite(&d, 0, 0))
            .map(|p| trim_transparent(&p));
        let servers = infotbl(SERVERS_ENTRY)
            .chunks_exact(2 * SERVER_CARDS)
            .map(|s| std::array::from_fn(|i| u16_at(s, 2 * i)))
            .collect();

        let folder_names = text((offsets.names.0, FOLDER_NAMES_BLOCK));
        let archives = archives_of(&infotbl(FOLDERS_ENTRY), &folder_names);

        let (fieldobj, none, libra) = offsets.portraits;
        let (subscreen, cards_entry, symbols_entry) = offsets.noise_art;
        let noise_cards_file = archive_entry(cart.file(subscreen), cards_entry).unwrap_or_default();
        let symbols_file = archive_entry(cart.file(subscreen), symbols_entry).unwrap_or_default();
        let noise_art = (0..NUM_NOISE_FORMS)
            .map(|form| {
                let entry = if form == 0 { none } else { libra + 2 * (form - 1) };
                Some(NoiseArt {
                    portrait: menu_sprite(&archive_entry(cart.file(fieldobj), entry)?, 0, 0)?,
                    card: menu_sprite(&noise_cards_file, NOISE_CARD_FRAMES[form], 0)?,
                    symbol: menu_sprite(&symbols_file, NOISE_SYMBOL_FRAMES[form], 0)?,
                })
            })
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default();
        // The entry after the Brother screen's Noise cards: the purple
        // Rogue card an empty slot shows while Mega Man has Rogue Noise,
        // 80x48 (the same in all four carts).
        let rogue_empty_card =
            archive_entry(cart.file(subscreen), cards_entry + 1).and_then(|data| menu_sprite(&data, 0, 0));

        // Black Ace's and Red Joker's mugshots: the field sprite archive's
        // entries 62 and 63 after the Noise-less portrait (US 584/585,
        // JP 585/586), cell 0 the still face, the same in all four carts.
        let version_mugshots = [VERSION_MUGSHOT_BLACK_ACE, VERSION_MUGSHOT_RED_JOKER]
            .map(|after| menu_sprite(&archive_entry(cart.file(fieldobj), none + after)?, 0, 0));

        // The two cards whose own entries are "????" are named in the
        // next tables, the ones for IDs 0x500 up (Brother and server
        // cards): mess_static 16 / mess_sub 2, as the game's lists show
        // them.
        let mut names = text(offsets.names);
        let mut descriptions = text(offsets.descriptions);
        let names_500 = text((offsets.names.0, offsets.names.1 + 1));
        let descriptions_500 = text((offsets.descriptions.0, offsets.descriptions.1 + 1));
        for (card, shown_as) in SHOWN_AS {
            let at = shown_as - FIRST_SPECIAL_ID;
            if let (Some(name), Some(shown)) = (names.get_mut(card), names_500.get(at)) {
                *name = shown.clone();
            }
            if let (Some(description), Some(shown)) = (descriptions.get_mut(card), descriptions_500.get(at)) {
                *description = shown.clone();
            }
        }

        let boss_names = text((offsets.names.0, BOSS_NAMES_BLOCK));
        let record_table = arm9.get(offsets.boss_records);
        let boss_records = (0..NUM_BOSS_RECORDS)
            .map_while(|i| {
                let r = record_table.get(6 * i..6 * i + 6)?;
                let record = u16_at(r, 0);
                let at = BOSS_NAMES_FIRST
                    + BOSS_NAMES_PER_BOSS * record.checked_sub(FIRST_BOSS_RECORD)? as usize
                    + BOSS_NAME_SHOWN;
                Some(BossRecord {
                    record,
                    card: u16_at(r, 2),
                    flag: u16_at(r, 4),
                    name: boss_names.get(at).map(|n| n.trim().to_string()).unwrap_or_default(),
                })
            })
            .collect();
        let ga_table = arm9.get(offsets.galaxy_advances);
        let u32_at = |data: &[u8], at: usize| {
            data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).unwrap_or(u32::MAX)
        };
        let ga_time_limits = std::array::from_fn(|i| u32_at(ga_table, 4 * i));
        let galaxy_advances = (0..NUM_GALAXY_ADVANCES)
            .map_while(|i| {
                let r = ga_table.get(4 * NUM_GA_TIME_LIMITS + 26 * i..)?.get(..26)?;
                Some((u16_at(r, 0), std::array::from_fn(|k| u16_at(r, 2 + 2 * k))))
            })
            .collect();

        // The team logos: the file table must point into the menu sprite
        // archive, or there are none.
        let logo_table = arm9.get(offsets.team_logos);
        let team_logos = (0..NUM_TEAM_LOGOS)
            .map(|n| {
                let id = logo_table.get(4 * n..4 * n + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))?;
                if n == 0 || id >> 16 != TEAM_LOGO_ARCHIVE {
                    return None;
                }
                let (sprite, origin) =
                    menu_sprite_placed(&archive_entry(cart.file(subscreen), (id & 0xffff) as usize)?, 0, 0, 0)?;
                Some(team_logo_canvas(&sprite, origin))
            })
            .collect();
        let team_purposes = text((offsets.names.0, TEAM_PURPOSES_BLOCK));

        Self {
            load_id: {
                static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
            offsets,
            cards,
            names,
            descriptions,
            cards_500,
            names_500,
            descriptions_500,
            pictures,
            pictures_500,
            marks,
            white_cards,
            card_order,
            card_name_order,
            abilities,
            noise_cards,
            mega_weapons,
            zenny_picture: zenny_picture(cart.file("/datbin/com/btl_result.bin")),
            no_data_picture: results_picture(cart.file("/datbin/com/btl_result.bin"), RESULTS_NO_DATA),
            ability_picture: ability_picture(cart.file("/datbin/com/btl_result_local.bin")),
            purposes,
            purpose_limits: purpose_limits(arm9.code()),
            purpose_card_labels: text(offsets.purpose_card_labels),
            noise_art,
            sub_card_names,
            hp_memory_names,
            key_item_names,
            server_names,
            brother_cards,
            rogue_empty_card,
            version_mugshots,
            version_banners: VERSION_BANNERS
                .1
                .map(|entry| menu_sprite(&archive_entry(cart.file(VERSION_BANNERS.0), entry)?, 0, 0)),
            brother_card_backgrounds,
            brother_card_windows,
            equipped_labels,
            equipped_folder_mark,
            battle_server_cards: BATTLE_SERVER_CARDS
                .1
                .map(|entry| battle_server_card(cart.file(BATTLE_SERVER_CARDS.0), entry)),
            servers,
            archives,
            joker_program: ability_names.get(JOKER_PROGRAM_NAME).cloned().unwrap_or_default(),
            version_icon: version_icon(cart.rom()),
            title_marks: MAIN_MENU_STARS
                .iter()
                .map(|&star| title_mark(&cart, offsets, star))
                .collect(),
            boss_records,
            ga_time_limits,
            galaxy_advances,
            team_logos,
            team_purposes,
            character_names: text((offsets.names.0, CHARACTER_NAMES_BLOCK)),
            // Last: `text` above borrows it.
            display,
        }
    }

    /// Team logo `n` (1-10, the profile's logo number) on the
    /// [`TEAM_LOGO_CANVAS`]; `None` for 0 (hand-drawn), unknown numbers
    /// or a cart it can't be read from.
    pub fn team_logo(&self, n: u8) -> Option<&Picture> {
        self.team_logos.get(n as usize)?.as_ref()
    }

    /// The Purpose text of the team whose logo is `n` (1-10), as the cart
    /// writes it ("Luna for SBPrez").
    pub fn team_purpose(&self, n: u8) -> Option<&str> {
        self.team_purposes.get(n as usize).map(|t| t.trim()).filter(|t| !t.is_empty() && n != 0)
    }

    /// Character `id`'s name, as the cart writes it (3 "Luna Platz").
    pub fn character_name(&self, id: u32) -> Option<&str> {
        self.character_names.get(id as usize).map(|t| t.trim()).filter(|t| !t.is_empty())
    }

    /// Black Ace's or Red Joker's mugshot (the field's still face, 40x48).
    pub fn version_mugshot(&self, version: crate::save::Version) -> Option<&Picture> {
        self.version_mugshots[(version == crate::save::Version::RedJoker) as usize].as_ref()
    }

    /// Black Ace's or Red Joker's METEOR SERVER ACCESS banner (128x64).
    pub fn version_banner(&self, version: crate::save::Version) -> Option<&Picture> {
        self.version_banners[(version == crate::save::Version::RedJoker) as usize].as_ref()
    }

    /// The Record screen's 12 rows, in its order.
    pub fn boss_records(&self) -> &[BossRecord] {
        &self.boss_records
    }

    /// The best-time steps of the Galaxy Advance damage (12.00 s, 14.00 s
    /// ... 32.00 s, packed like the save's times).
    pub fn ga_time_limits(&self) -> &[u32; NUM_GA_TIME_LIMITS] {
        &self.ga_time_limits
    }

    /// Galaxy Advance card `card`'s row: the boss record it reads (0 none)
    /// and its 12 values, slowest first. `None` for any other card.
    pub fn galaxy_advance(&self, card: usize) -> Option<(u16, [u16; NUM_GA_DAMAGES])> {
        let damage = u16::from_le_bytes(self.raw(card)?[8..10].try_into().unwrap()) as u32;
        if damage & GA_DAMAGE_ROW == 0 {
            return None;
        }
        let row = (damage & !GA_DAMAGE_ROW) as usize;
        // The game falls back to row 0 past the table.
        self.galaxy_advances.get(row).or(self.galaxy_advances.first()).copied()
    }

    /// The cart's version and its DS menu icon, 32x32.
    /// A title screen mark as the game draws it, if the cart's files
    /// decode.
    pub fn title_mark(&self, star: MainMenuStar) -> Option<&Picture> {
        let at = MAIN_MENU_STARS.iter().position(|&s| s == star)?;
        self.title_marks.get(at)?.as_ref()
    }

    pub fn version_icon(&self) -> Option<(Version, &image::RgbaImage)> {
        self.version_icon.as_ref().map(|(v, icon)| (*v, icon))
    }

    /// Whether this is a JP cart (its text is Japanese).
    pub fn japanese(&self) -> bool {
        self.offsets.japanese
    }

    /// What Red Joker calls Ace Program (JokrPrgm, ジョーカーＰＧＭ).
    pub fn joker_program(&self) -> &str {
        &self.joker_program
    }

    /// A Noise form's pictures (0 none ... 11 Rogue).
    pub fn noise_art(&self, form: usize) -> Option<&NoiseArt> {
        self.noise_art.get(form)
    }

    /// Server `server`'s name (1-56): "Taurus" for Satellite Server LV1,
    /// "Alpha" for Meteor Server LV1.
    pub fn server_name(&self, server: u8) -> Option<&str> {
        self.server_names.get(server as usize).map(|n| n.trim()).filter(|n| !n.is_empty() && server != 0)
    }

    /// HP Memory kind `n`'s name (0 HPMem10, 1 HPMem20).
    pub fn hp_memory_name(&self, n: usize) -> Option<&str> {
        self.hp_memory_names.get(n).map(String::as_str).filter(|s| !s.is_empty())
    }

    /// Item list 2's item `n`'s name (item 0x1000 + n; 8 Mr. Hertz, 13
    /// Noise Frag).
    pub fn key_item_name(&self, n: usize) -> Option<&str> {
        self.key_item_names.get(n).map(String::as_str).filter(|s| !s.is_empty())
    }

    /// Sub Card `n`'s name (0 SmEnrgy ... 5 SrchEye).
    pub fn sub_card_name(&self, n: usize) -> Option<&str> {
        self.sub_card_names.get(n).map(String::as_str)
    }

    /// The Brother screen's card for an Opponent Noise slot of `form`
    /// (1-10), 80x48.
    pub fn opponent_card(&self, form: u8) -> Option<&Picture> {
        self.brother_cards.get(OPPONENT_CARDS.get(form as usize).copied().flatten()?)
    }

    /// The background of a Brother's card on the folder screen, 72x54
    /// (a Standard card's picture): dark gray with green lines for a
    /// Black Ace Brother, red with orange lines for a Red Joker one.
    pub fn brother_card_background(&self, red_joker: bool) -> Option<&Picture> {
        self.brother_card_backgrounds[red_joker as usize].as_ref()
    }

    /// [`brother_card_background`](Self::brother_card_background) uncut:
    /// the folder screen's whole 77x59 picture window, with the 72x54 one
    /// at [`brother_card_picture_at`](Self::brother_card_picture_at) in it.
    pub fn brother_card_window(&self, red_joker: bool) -> Option<&Picture> {
        self.brother_card_windows[red_joker as usize].as_ref()
    }

    /// The folder screen's EQUIPD label, without its empty edges: green and yellow while
    /// `on`, blue while off, as the game shows a Brother card switched on
    /// or off (the language's `subscreen_local.bin` entry 4, cell 0,
    /// frames 0 and 1).
    pub fn equipped_label(&self, on: bool) -> Option<&Picture> {
        self.equipped_labels[!on as usize].as_ref()
    }

    /// The "E" the folder list puts before the equipped folder's name,
    /// 11x11 without its empty edges (the language's `subscreen_local.bin` entry 2, cell 0).
    pub fn equipped_folder_mark(&self) -> Option<&Picture> {
        self.equipped_folder_mark.as_ref()
    }

    /// Where a card's 72x54 picture sits in the folder screen's window.
    pub fn brother_card_picture_at(&self) -> (u32, u32) {
        (CARD_PANEL_PICTURE.0 as u32, CARD_PANEL_PICTURE.1 as u32)
    }

    /// The description the game gives a Brother card (0x500-0x505), by
    /// where its Brother's data came from (`BattleCard_GetDescriptionIndex`,
    /// RE notes `docs/card_text.md`): `mess_sub` block 2 entry 0 for a real
    /// Brother ("DL data from BroAccsPoint"), 1 for a Satellite Server, 3
    /// for a Meteor Server, 2 for an Opponent Noise.
    pub fn brother_card_description(&self, source: BrotherCardSource) -> Option<&str> {
        let entry = match source {
            BrotherCardSource::Brother => 0,
            BrotherCardSource::SatelliteServer => 1,
            BrotherCardSource::OpponentNoise => 2,
            BrotherCardSource::MeteorServer => 3,
        };
        self.descriptions_500.get(entry).map(String::as_str).filter(|d| !d.is_empty())
    }

    /// The Custom Screen's card for a Satellite Server slot, or a Meteor
    /// Server one, 72x54 like a Standard card's picture.
    pub fn battle_server_card(&self, meteor: bool) -> Option<&Picture> {
        self.battle_server_cards[meteor as usize].as_ref()
    }

    /// The Brother screen's card for an empty Brother slot while Mega Man
    /// has Rogue Noise (purple, the Rogue mark), 80x48.
    pub fn rogue_empty_card(&self) -> Option<&Picture> {
        self.rogue_empty_card.as_ref()
    }

    /// The Brother screen's ACCESS card for a Satellite Server slot, or a
    /// Meteor Server one, 80x48.
    pub fn access_card(&self, meteor: bool) -> Option<&Picture> {
        self.brother_cards.get(if meteor { METEOR_ACCESS_CARD } else { SATELLITE_ACCESS_CARD })
    }

    /// The 30 Transformation Archives, in ID order; empty if the cart's
    /// files don't decode.
    pub fn archives(&self) -> &[Archive] {
        &self.archives
    }

    /// The archive with ID `id`, if it is one of the 30.
    pub fn archive(&self, id: u16) -> Option<&Archive> {
        self.archives.iter().find(|a| a.id == id)
    }

    /// Server `server`'s 35 cards (1-56), row by row.
    pub fn server_cards(&self, server: u8) -> Option<&[u16; SERVER_CARDS]> {
        self.servers.get(server as usize).filter(|_| server != 0)
    }

    /// A card's picture at a Standard card's size: a Mega's or Giga's
    /// bigger picture scaled down to it.
    pub fn standard_size_picture(&self, id: usize) -> Option<Picture> {
        let picture = match id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => &self.pictures_500.get(i)?.as_ref()?.0,
            None => &self.pictures(id)?.0,
        };
        let (w, h) = CARD_PICTURE_SIZE;
        if picture.dimensions() == (w, h) {
            return Some(picture.clone());
        }
        Some(image::imageops::resize(picture, w, h, image::imageops::FilterType::Lanczos3))
    }

    /// White Card set `n`'s four cards, or `None` past the table (the
    /// game reads those as the empty set 0).
    pub fn white_card_set(&self, n: usize) -> Option<[u16; 4]> {
        self.white_cards.get(n).copied()
    }

    pub fn num_white_card_sets(&self) -> usize {
        self.white_cards.len()
    }

    pub fn ability(&self, id: u16) -> Option<&Ability> {
        self.abilities.get(id.checked_sub(FIRST_ABILITY)? as usize)
    }

    pub fn abilities(&self) -> &[Ability] {
        &self.abilities
    }

    pub fn noise_card(&self, number: usize) -> Option<&NoiseCard> {
        self.noise_cards.get(number)
    }

    pub fn noise_cards(&self) -> &[NoiseCard] {
        &self.noise_cards
    }

    /// A Purpose (0-9).
    pub fn purpose(&self, purpose: usize) -> Option<&Purpose> {
        self.purposes.get(purpose)
    }

    /// How the Purpose bonuses add up on this cart ([`purpose_limits`]).
    pub fn purpose_limits(&self) -> &PurposeLimits {
        &self.purpose_limits
    }

    /// One of the Purpose Card screen's labels ([`PURPOSE_LABEL_TURN`],
    /// [`PURPOSE_LABEL_ACCESS`]).
    pub fn purpose_card_label(&self, label: usize) -> Option<&str> {
        self.purpose_card_labels.get(label).map(String::as_str).filter(|l| !l.is_empty())
    }

    pub fn mega_weapon(&self, id: u16) -> Option<&MegaWeapon> {
        self.mega_weapons.get(id.checked_sub(FIRST_MEGA_WEAPON)? as usize)
    }

    /// The green Zenny coins the battle Results screen shows for a Zenny
    /// reward, 72x54 like a Standard card's picture.
    pub fn zenny_picture(&self) -> Option<&Picture> {
        self.zenny_picture.as_ref()
    }

    /// The "NO DATA" card the battle Results screen shows when Card Finder
    /// finds no card, 72x54 like a Standard card's picture.
    pub fn no_data_picture(&self) -> Option<&Picture> {
        self.no_data_picture.as_ref()
    }

    /// The "ABILITY" card the battle Results screen shows for an ability
    /// reward, 72x54 like a Standard card's picture.
    pub fn ability_picture(&self) -> Option<&Picture> {
        self.ability_picture.as_ref()
    }

    pub fn mega_weapons(&self) -> &[MegaWeapon] {
        &self.mega_weapons
    }

    /// A mark frame (see [`Offsets::marks`]).
    pub fn mark(&self, frame: usize) -> Option<&image::RgbaImage> {
        self.marks.get(frame)
    }

    /// A mark drawn as a row icon: the element and property frames draw
    /// a 12x12 box in the top-left corner of their 16x16 cell, so the
    /// empty rest is cut away.
    fn mark_icon(&self, frame: usize) -> Option<image::RgbaImage> {
        let mark = self.marks.get(frame)?;
        Some(image::imageops::crop_imm(mark, 0, 0, MARK_ICON_SIZE, MARK_ICON_SIZE).to_image())
    }

    /// A card's property marks, in the game's order: sword (flag 0x80),
    /// break (0x100), wind (0x400).
    pub fn card_marks(&self, id: usize) -> Vec<usize> {
        let Some(card) = self.raw(id) else {
            return vec![];
        };
        let flags = u16::from_le_bytes([card[2], card[3]]);
        [(0x0080, MARK_SWORD), (0x0100, MARK_BREAK), (0x0400, MARK_WIND)]
            .into_iter()
            .filter(|(bit, _)| flags & bit != 0)
            .map(|(_, mark)| mark)
            .collect()
    }

    /// A card's flags (0x0001 an attack, 0x0080 sword, 0x0100 break, 0x4000
    /// attack not shown; RE notes `docs/battle_card_fields.md`).
    pub fn card_flags(&self, id: usize) -> Option<u16> {
        let card = self.raw(id)?;
        Some(u16::from_le_bytes([card[2], card[3]]))
    }

    /// A card's 16-byte entry: `gBattleCards`, or for 0x506 up (the
    /// server and Galaxy Advance cards, and the White Card sets'
    /// MteorLight 0x53a and AtomBlazer 0x53b) `gBattleCards500`.
    fn raw(&self, id: usize) -> Option<&[u8; 16]> {
        match id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) if id >= FIRST_NAMED_500 => self.cards_500.get(i),
            Some(_) => None,
            None => self.cards.get(id.checked_sub(1)?),
        }
    }

    /// Whether a folder of a player of `version` (the version byte: 0
    /// Black Ace, 1 Red Joker) can hold card `id`: as `chip_is_legal`,
    /// but a Giga goes by `version` rather than the cart's. Every cart
    /// holds both versions' Gigas, names, art and stats included.
    pub fn card_is_legal_for(&self, id: usize, version: u8) -> bool {
        use sango_gamesupport_common_dataview::rom::Assets as _;
        match self.raw(id) {
            Some(card) if card[0] & 0x3 == 3 && card[1] != 0xff => {
                (card[1] == version || self.display.any_version_cards)
                    && (1..=LAST_CARD).contains(&id)
                    && self.names.get(id).is_some_and(|n| !n.is_empty())
            }
            _ => self.chip_is_legal(id),
        }
    }

    /// Whether card `id` is a card at all: of either version, obtainable
    /// or not.
    pub fn card_exists(&self, id: usize) -> bool {
        (1..=LAST_CARD).contains(&id) && self.raw(id).is_some() && self.names.get(id).is_some_and(|n| !n.is_empty())
    }

    /// Whether card `id` is one the game never gives out
    /// ([`NEVER_OBTAINABLE_CARDS`]) and no package the ROM runs offers it
    /// (`[editor] unobtainable_cards`).
    pub fn never_obtainable(&self, id: usize) -> bool {
        NEVER_OBTAINABLE_CARDS.contains(&id) && !self.display.unobtainable_cards
    }

    /// The edition required by a version-exclusive Giga that can go in a folder.
    pub fn exclusive_giga_version(&self, id: usize) -> Option<Version> {
        match (
            self.card_is_legal_for(id, Version::BlackAce.byte()),
            self.card_is_legal_for(id, Version::RedJoker.byte()),
        ) {
            (true, false) => Some(Version::BlackAce),
            (false, true) => Some(Version::RedJoker),
            _ => None,
        }
    }

    /// A card's version byte (0 Black Ace, 1 Red Joker, 0xff both).
    pub fn card_version(&self, id: usize) -> Option<u8> {
        Some(self.raw(id)?[1])
    }

    fn pictures(&self, id: usize) -> Option<&(image::RgbaImage, image::RgbaImage)> {
        match id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => self.pictures_500.get(i)?.as_ref(),
            None => self.pictures.get(id.checked_sub(1)?)?.as_ref(),
        }
    }
}

impl sango_gamesupport_common_dataview::rom::Assets for Assets {
    /// A card a folder of this cart can hold: in the card range and for
    /// this version (or both). Class 0 isn't only the White Card's: the
    /// support cards (Invisible, Attack+10, the panel and gauge cards)
    /// carry it too, and go in folders like any other.
    fn chip_is_legal(&self, id: usize) -> bool {
        (1..=LAST_CARD).contains(&id)
            && self
                .raw(id)
                .is_some_and(|c| c[1] == self.offsets.version || c[1] == 0xff || self.display.any_version_cards)
            && self.names.get(id).is_some_and(|n| !n.is_empty())
    }

    fn chip(&self, id: usize) -> Option<Box<dyn sango_gamesupport_common_dataview::rom::Chip + '_>> {
        self.raw(id)?;
        Some(Box::new(Chip { id, assets: self }))
    }

    /// Up to the last `gBattleCards500` card, so the editor loads the
    /// pictures of cards 0x506 up (White Card sets' MteorLight and
    /// AtomBlazer, server and Galaxy Advance cards) too; IDs between the
    /// two tables have no card. None of them is legal in a folder.
    fn num_chips(&self) -> usize {
        FIRST_SPECIAL_ID + NUM_CARDS_500
    }

    fn card_types(&self) -> &[sango_gamesupport::CardType] {
        &self.display.card_types
    }

    fn in_brother_roulette(&self, id: usize) -> bool {
        self.chip(id).and_then(|c| c.card_type().map(|t| t.brother_roulette)).unwrap_or(true)
    }

    /// The default card: DEF on the US carts, REG (as the JP carts'
    /// own text has it) on the JP ones.
    fn regular_chip_label(&self) -> &'static str {
        if self.offsets.japanese {
            "REG"
        } else {
            "DEF"
        }
    }

    /// The game's element marks, by its own numbering (0 none, 1 fire, 2
    /// aqua, 3 elec, 4 wood).
    fn element_icon(&self, id: usize) -> Option<image::RgbaImage> {
        (id < 5).then(|| self.mark_icon(id)).flatten()
    }

    fn chip_marks(&self, id: usize) -> Vec<image::RgbaImage> {
        self.card_marks(id)
            .into_iter()
            .filter_map(|m| self.mark_icon(m))
            .collect()
    }
}

struct Chip<'a> {
    id: usize,
    assets: &'a Assets,
}

impl Chip<'_> {
    fn raw(&self) -> &[u8; 16] {
        self.assets.raw(self.id).unwrap()
    }
}

impl sango_gamesupport_common_dataview::rom::Chip for Chip<'_> {
    fn name(&self) -> Option<String> {
        let name = match self.id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => self.assets.names_500.get(i),
            None => self.assets.names.get(self.id),
        };
        name.filter(|n| !n.is_empty()).cloned()
    }

    fn description(&self) -> Option<String> {
        let description = match self.id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => self.assets.descriptions_500.get(i),
            None => self.assets.descriptions.get(self.id),
        };
        description.filter(|d| !d.is_empty()).cloned()
    }

    fn icon(&self) -> image::RgbaImage {
        self.assets
            .pictures(self.id)
            .map(|(_, icon)| icon.clone())
            .unwrap_or_else(|| image::RgbaImage::new(36, 27))
    }

    fn image(&self) -> image::RgbaImage {
        self.assets
            .pictures(self.id)
            .map(|(picture, _)| picture.clone())
            .unwrap_or_else(|| image::RgbaImage::new(72, 54))
    }

    /// The game's own numbering: 0 none, 1 fire, 2 aqua, 3 elec, 4 wood.
    fn element(&self) -> usize {
        (self.raw()[0] >> 2 & 0x7) as usize
    }

    fn class(&self) -> ChipClass {
        if self.card_type().is_some_and(|t| t.separate_class) {
            return ChipClass::Custom;
        }
        match self.raw()[0] & 0x3 {
            0 | 1 => ChipClass::Standard,
            2 => ChipClass::Mega,
            3 => ChipClass::Giga,
            _ => unreachable!(),
        }
    }

    fn attack_power(&self) -> u32 {
        u16::from_le_bytes([self.raw()[8], self.raw()[9]]) as u32
    }

    /// The first of the running package's card types this card's
    /// `gBattleCards` entry matches. Only folder cards (below 0x500)
    /// take one: the special cards' entries aren't folder cards.
    fn card_type(&self) -> Option<&sango_gamesupport::CardType> {
        if self.id >= FIRST_SPECIAL_ID {
            return None;
        }
        let raw = self.raw();
        self.assets.display.card_types.iter().find(|t| t.matches(self.id as u16, raw))
    }

    /// Where the game's Card Box lists the card when it sorts by ID
    /// (Standard and White cards, then Mega, then Giga; X cards right
    /// after their family). Every other sort breaks ties by it.
    fn library_sort_order(&self) -> Option<usize> {
        let key = *self.assets.card_order.get(self.id - 1)?;
        (key != 0).then_some(key as usize)
    }

    /// Where the Card Box lists the card when it sorts by ABCD.
    fn library_name_order(&self) -> Option<usize> {
        let key = *self.assets.card_name_order.get(self.id - 1)?;
        (key != 0).then_some(key as usize)
    }

    /// The Card Box's Color sort: White, Standard, Mega, Giga.
    fn library_color(&self) -> usize {
        (self.raw()[0] & 0x3) as usize
    }

    /// White (color 0) or Standard (1), both Standard by every rule.
    fn standard_color(&self) -> Option<sango_gamesupport_common_dataview::rom::StandardColor> {
        match self.raw()[0] & 0x3 {
            0 => Some(sango_gamesupport_common_dataview::rom::StandardColor::White),
            1 => Some(sango_gamesupport_common_dataview::rom::StandardColor::Standard),
            _ => None,
        }
    }

    /// The Card Box's Attack sort counts a card as 0 when it doesn't
    /// show its attack (flag 0x0001 clear or 0x4000 set).
    fn library_attack(&self) -> u32 {
        let flags = u16::from_le_bytes([self.raw()[2], self.raw()[3]]);
        if flags & 0x0001 != 0 && flags & 0x4000 == 0 {
            self.attack_power()
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sango_gamesupport_common_dataview::rom::Assets as _;

    /// The Purposes every cart carries: `gPurposeTable` is the same in
    /// all four (the save's own copy is its fallback).
    fn check_purposes(assets: &Assets) -> Vec<String> {
        let table: [&[u16]; NUM_PURPOSES] = [
            &[0x3887, 0x3848],
            &[0x3888, 0x3849],
            &[0x3889, 0x384f],
            &[0x388a, 0x3850],
            &[0x388b, 0x384e],
            &[0x388c, 0x384c],
            &[0x388d, 0x384a],
            &[0x3884, 0x3851, 0x384d],
            &[0x384b, 0x3852],
            &[0x3885, 0x3886, 0x3847],
        ];
        for (i, abilities) in table.iter().enumerate() {
            assert_eq!(assets.purpose(i).unwrap().abilities, *abilities, "Purpose {i}");
        }
        (0..NUM_PURPOSES).map(|i| assets.purpose(i).unwrap().name.clone()).collect()
    }

    /// Against a real Black Ace US cart in `SF3_ROM_BA_US`.
    #[test]
    #[ignore = "needs SF3_ROM_BA_US"]
    fn real_cart_ba_us() {
        let assets = Assets::new(&CRBE_00, std::fs::read(std::env::var("SF3_ROM_BA_US").unwrap()).unwrap());
        let card = |id| assets.chip(id).unwrap();
        assert_eq!(card(0x001).name().as_deref(), Some("Cannon"));
        assert_eq!(card(0x001).attack_power(), 40);
        assert_eq!(card(0x089).name().as_deref(), Some("Invisible"));
        // Black Ace's own cards go in its folders; Red Joker's don't.
        assert!(assets.chip_is_legal(0x0c4));
        let legal = (0..assets.num_chips()).filter(|&id| assets.chip_is_legal(id)).count();
        let joker_only = (0..assets.num_chips())
            .filter(|&id| assets.raw(id).is_some_and(|c| c[1] == 1))
            .collect::<Vec<_>>();
        assert!(joker_only.iter().all(|&id| !assets.chip_is_legal(id)));
        eprintln!("{legal} cards a Black Ace folder can hold; Red Joker only: {joker_only:x?}");
        assert_eq!(card(0x0ce).library_sort_order(), Some(397));
        assert_eq!(assets.num_white_card_sets(), 97);
        assert_eq!(assets.abilities().len(), NUM_ABILITIES);
        assert_eq!(assets.ability(0x3892).unwrap().name, "UndrShrt");
        assert_eq!(assets.noise_cards().len(), NUM_NOISE_CARDS);
        assert!(!assets.noise_card(0x43).unwrap().name.is_empty());
        assert_eq!(assets.mega_weapon(0x1812).unwrap().name, "WhiteFang");
        for form in 0..NUM_NOISE_FORMS {
            assert_eq!(assets.noise_art(form).unwrap().portrait.dimensions(), (40, 48));
        }
        assert!(assets.element_icon(3).is_some());
        assert_eq!(check_purposes(&assets)[7], "UltmteGuardMstr");
    }

    /// Every cart's code gives the game's Purpose limits, and a cap
    /// changed in the code is read back.
    #[test]
    #[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
    fn purpose_limits_read() {
        for var in ["SF3_ROM", "SF3_ROM_BA_US", "SF3_ROM_RJ_JP", "SF3_ROM_BA_JP"] {
            let rom = std::fs::read(std::env::var(var).unwrap()).unwrap();
            let mut code = Arm9 { rom: &rom }.code().to_vec();
            assert_eq!(purpose_limits(&code), PurposeLimits::default(), "{var}");
            // Access Lv's `cmp r0, #7 ; bls ; movs r0, #7`, made 10.
            let at = code.windows(6).position(|w| w == [0x07, 0x28, 0x01, 0xd9, 0x07, 0x20]).unwrap();
            code[at] = 10;
            code[at + 4] = 10;
            assert_eq!(purpose_limits(&code).access_cap, 10, "{var}");
        }
    }

    /// The save picker's card table ([`picker_cards`]) reads in every
    /// cart, with the cards' whole pictures.
    #[test]
    #[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
    fn save_picker_cards_read() {
        for var in ["SF3_ROM", "SF3_ROM_BA_US", "SF3_ROM_RJ_JP", "SF3_ROM_BA_JP"] {
            let rom = std::fs::read(std::env::var(var).unwrap()).unwrap();
            let cards = picker_cards(&rom).unwrap();
            let with_art = cards.cards.iter().flatten().count();
            assert_eq!(cards.cards[1].as_ref().unwrap().1.dimensions(), CARD_PICTURE_SIZE);
            assert!(cards.white_cards.len() > 1);
            assert_eq!(cards.archives.len(), NUM_ARCHIVES, "{var}");
            eprintln!("{var}: {with_art} cards with art of {}", cards.cards.len());
        }
    }

    /// Every cart's ten team logos and their Purpose texts; with
    /// SF3_TEAM_LOGOS_OUT set, each cart's logos written there side by
    /// side as one PNG.
    #[test]
    #[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
    fn team_logos_in_every_cart() {
        let mut first: Option<Vec<Picture>> = None;
        for (offsets, var) in
            [(&CRRE_00, "SF3_ROM"), (&CRBE_00, "SF3_ROM_BA_US"), (&CRRJ_01, "SF3_ROM_RJ_JP"), (&CRBJ_01, "SF3_ROM_BA_JP")]
        {
            let assets = Assets::new(offsets, std::fs::read(std::env::var(var).unwrap()).unwrap());
            assert!(assets.team_logo(0).is_none());
            for version in [crate::save::Version::BlackAce, crate::save::Version::RedJoker] {
                assert_eq!(assets.version_mugshot(version).unwrap().dimensions(), (40, 48), "{var} {version:?}");
                assert_eq!(assets.version_banner(version).unwrap().dimensions(), (128, 64), "{var} {version:?}");
                if let Ok(dir) = std::env::var("SF3_TEAM_LOGOS_OUT") {
                    assets.version_banner(version).unwrap().save(format!("{dir}/banner_{var}_{version:?}.png")).unwrap();
                }
            }
            assert!(assets.team_logo(NUM_TEAM_LOGOS as u8).is_none());
            let logos: Vec<Picture> = (1..NUM_TEAM_LOGOS as u8).map(|n| assets.team_logo(n).unwrap().clone()).collect();
            for (n, logo) in logos.iter().enumerate() {
                assert!(logo.pixels().filter(|p| p.0[3] != 0).count() > 500, "{var} logo {}", n + 1);
                eprintln!("{var} {}: {}", n + 1, assets.team_purpose(n as u8 + 1).unwrap());
            }
            // The same pictures in all four carts.
            match &first {
                None => first = Some(logos.clone()),
                Some(f) => assert!(f == &logos, "{var}"),
            }
            if let Ok(dir) = std::env::var("SF3_TEAM_LOGOS_OUT") {
                let (w, h) = TEAM_LOGO_CANVAS;
                let mut sheet = Picture::from_pixel(w * logos.len() as u32, h, image::Rgba([96, 96, 96, 255]));
                for (n, logo) in logos.iter().enumerate() {
                    image::imageops::overlay(&mut sheet, logo, (w * n as u32) as i64, 0);
                }
                sheet.save(format!("{dir}/team_logos_{var}.png")).unwrap();
            }
        }
    }

    /// Every cart holds both versions' Gigas (0x0c4-0x0c8 Black Ace's,
    /// 0x0c9-0x0cd Red Joker's), named and drawn, and a Brother's folder
    /// takes those of the version the Brother plays. The carts in
    /// `SF3_ROM`, `SF3_ROM_BA_US`, `SF3_ROM_RJ_JP` and `SF3_ROM_BA_JP`.
    #[test]
    #[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
    fn both_versions_gigas_in_every_cart() {
        for (offsets, var) in
            [(&CRRE_00, "SF3_ROM"), (&CRBE_00, "SF3_ROM_BA_US"), (&CRRJ_01, "SF3_ROM_RJ_JP"), (&CRBJ_01, "SF3_ROM_BA_JP")]
        {
            let assets = Assets::new(offsets, std::fs::read(std::env::var(var).unwrap()).unwrap());
            for id in 0x0c4..=0x0cd {
                let version = (id >= 0x0c9) as u8;
                assert_eq!(assets.chip(id).unwrap().class(), ChipClass::Giga, "{var} {id:x}");
                assert_eq!(assets.card_version(id), Some(version), "{var} {id:x}");
                let edition = if version == 0 { Version::BlackAce } else { Version::RedJoker };
                assert_eq!(assets.exclusive_giga_version(id), Some(edition), "{var} {id:x}");
                assert!(assets.chip(id).unwrap().name().is_some(), "{var} {id:x} has a name");
                assert!(assets.pictures(id).is_some(), "{var} {id:x} has art");
                assert!(assets.card_is_legal_for(id, version), "{var} {id:x}");
                assert!(!assets.card_is_legal_for(id, 1 - version), "{var} {id:x}");
            }
            // Other cards go by the cart, whoever holds them.
            assert!(assets.card_is_legal_for(0x001, 0) && assets.card_is_legal_for(0x001, 1));
            assert_eq!(assets.exclusive_giga_version(0x001), None);
        }
    }

    /// The Brother screen's cards and the servers' card lists of a cart.
    fn check_brother_cards(assets: &Assets, tag: &str) {
        let out = std::env::var("SF3_BROTHER_CARDS_OUT").ok();
        assert!(assets.opponent_card(0).is_none() && assets.opponent_card(11).is_none());
        for form in 1..=10u8 {
            let card = assets.opponent_card(form).unwrap();
            assert_eq!(card.dimensions(), (80, 48));
            if let Some(dir) = &out {
                card.save(format!("{dir}/{tag}_opponent_{form:02}.png")).unwrap();
            }
        }
        for meteor in [false, true] {
            let card = assets.access_card(meteor).unwrap();
            assert_eq!(card.dimensions(), (80, 48));
            if let Some(dir) = &out {
                card.save(format!("{dir}/{tag}_access_{}.png", if meteor { "meteor" } else { "satellite" })).unwrap();
            }
        }
        if tag == "us" {
            let brother = assets.brother_card_description(BrotherCardSource::Brother).unwrap();
            assert_eq!(brother.split_whitespace().collect::<Vec<_>>(), ["DL", "data", "from", "BroAccsPoint"]);
        }
        for source in [
            BrotherCardSource::Brother,
            BrotherCardSource::SatelliteServer,
            BrotherCardSource::MeteorServer,
            BrotherCardSource::OpponentNoise,
        ] {
            assert!(assets.brother_card_description(source).is_some(), "{tag} {source:?}");
        }
        // The Custom Screen's server cards, a Standard card's size, not
        // blank.
        for meteor in [false, true] {
            let card = assets.battle_server_card(meteor).unwrap();
            assert_eq!(card.dimensions(), CARD_PICTURE_SIZE);
            assert!(card.pixels().all(|p| p.0[3] != 0), "{tag} meteor {meteor}: a hole in the card");
            if let Some(dir) = &out {
                card.save(format!("{dir}/{tag}_battle_server_{}.png", if meteor { "meteor" } else { "satellite" })).unwrap();
            }
        }
        // The Results screen's NO DATA card, a Standard card's size.
        let no_data = assets.no_data_picture().unwrap();
        assert_eq!(no_data.dimensions(), CARD_PICTURE_SIZE);
        if let Some(dir) = &out {
            no_data.save(format!("{dir}/{tag}_no_data.png")).unwrap();
        }
        // The Results screen's ABILITY card, a Standard card's size.
        let ability = assets.ability_picture().unwrap();
        assert_eq!(ability.dimensions(), CARD_PICTURE_SIZE);
        if let Some(dir) = &out {
            ability.save(format!("{dir}/{tag}_ability.png")).unwrap();
        }
        // The folder screen's Brother card backgrounds, filled with their
        // palette's colour 8: Black Ace's dark gray, Red Joker's red.
        for (red_joker, fill) in [(false, [74, 74, 82]), (true, [172, 16, 0])] {
            let card = assets.brother_card_background(red_joker).unwrap();
            assert_eq!(card.dimensions(), CARD_PICTURE_SIZE);
            let window = assets.brother_card_window(red_joker).unwrap();
            assert_eq!(window.dimensions(), CARD_PANEL_WINDOW_SIZE);
            let (x, y) = assets.brother_card_picture_at();
            assert_eq!(&image::imageops::crop_imm(window, x, y, card.width(), card.height()).to_image(), card);
            let mut counts = std::collections::HashMap::new();
            for px in card.pixels() {
                *counts.entry([px.0[0], px.0[1], px.0[2]]).or_insert(0) += 1;
            }
            // Only the fill and the lines: the tab's own colours are above
            // the window.
            assert_eq!(counts.len(), 2, "{tag} red_joker {red_joker}");
            let most = counts.into_iter().max_by_key(|&(_, n)| n).unwrap().0;
            assert_eq!(most, fill, "{tag} red_joker {red_joker}");
            if let Some(dir) = &out {
                card.save(format!("{dir}/{tag}_brother_bg_{}.png", if red_joker { "rj" } else { "ba" })).unwrap();
            }
        }
        // Satellite Server LV1 opens TaursFire, LongSword (RE notes
        // data/servers.txt); every card has a Standard-size picture.
        let lv1 = assets.server_cards(1).unwrap();
        assert_eq!(&lv1[..2], &[0x0ac, 0x015]);
        assert!(assets.server_cards(0).is_none() && assets.server_cards(57).is_none());
        // The 30 Transformation Archives (RE notes
        // data/transformation_archive.tsv): TaurusF1 first, CorvusF3 last.
        let archives = assets.archives();
        assert_eq!(archives.len(), NUM_ARCHIVES);
        let first = &archives[0];
        assert_eq!((first.id, first.noise, first.level()), (0x3004, 7, 0));
        assert_eq!(&first.cards[..5], &[0x002, 0x002, 0x002, 0x002, 0x009]);
        let last = &archives[NUM_ARCHIVES - 1];
        assert_eq!((last.id, last.noise, last.level(), last.cards[29]), (0x3021, 2, 2, 0x0a4));
        assert_eq!(assets.archive(0x3010).map(|a| (a.noise, a.cards[29])), Some((4, 0x150)), "GeminiF1");
        assert!(archives.iter().all(|a| a.name.ends_with(['1', '2', '3', '１', '２', '３'])), "{:?}", archives.iter().map(|a| &a.name).collect::<Vec<_>>());
        for server in 1..=56 {
            for &id in assets.server_cards(server).unwrap() {
                let picture = assets.standard_size_picture(id as usize);
                assert_eq!(picture.map(|p| p.dimensions()), Some(CARD_PICTURE_SIZE), "server {server} card {id:#x}");
            }
        }
    }

    /// [`archives_from_rom`] reads the same table [`Assets::archives`]
    /// does, from each cart set in `SF3_ROM`, `SF3_ROM_BA_US`,
    /// `SF3_ROM_RJ_JP` and `SF3_ROM_BA_JP`.
    #[test]
    #[ignore = "needs SF3_ROM (and the other carts' variables to check them too)"]
    fn archives_from_rom_match_the_assets() {
        for var in ["SF3_ROM", "SF3_ROM_BA_US", "SF3_ROM_RJ_JP", "SF3_ROM_BA_JP"] {
            let Ok(path) = std::env::var(var) else { continue };
            let rom = std::fs::read(path).unwrap();
            let from_rom = archives_from_rom(&rom).unwrap();
            let offsets: &'static Offsets = match &rom[0x0c..0x10] {
                b"CRRE" => &CRRE_00,
                b"CRBE" => &CRBE_00,
                b"CRRJ" => &CRRJ_01,
                _ => &CRBJ_01,
            };
            let assets = Assets::new(offsets, rom);
            assert_eq!(from_rom.len(), NUM_ARCHIVES, "{var}");
            assert_eq!(format!("{from_rom:?}"), format!("{:?}", assets.archives()), "{var}");
        }
        assert!(archives_from_rom(&[0u8; 0x200]).is_none(), "not an SF3 cart");
    }

    /// Against real JP carts in `SF3_ROM_RJ_JP` and `SF3_ROM_BA_JP`; the
    /// names as the RE notes' `text/jpn` has them.
    #[test]
    #[ignore = "needs SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
    fn real_carts_jp() {
        for (offsets, var, joker) in [(&CRRJ_01, "SF3_ROM_RJ_JP", true), (&CRBJ_01, "SF3_ROM_BA_JP", false)] {
            let assets = Assets::new(offsets, std::fs::read(std::env::var(var).unwrap()).unwrap());
            let card = |id| assets.chip(id).unwrap();
            assert_eq!(card(0x001).name().as_deref(), Some("キャノン"));
            assert_eq!(
                card(0x001).description().as_deref(),
                Some("前方の敵１体を攻撃！\nヒットさせると\u{3000}１マス\nおくに\u{3000}ふきとばす！")
            );
            assert_eq!(card(0x001).attack_power(), 40);
            assert_eq!(assets.chip_is_legal(0x0c4), !joker);
            assert_eq!(card(0x0ce).library_sort_order(), Some(397));
            assert_eq!(card(0x001).library_name_order(), Some(90));
            assert_eq!(card(0x0ce).name().as_deref(), Some("メテオオブクリムゾン"));
            assert_eq!(card(0x53a).name().as_deref(), Some("メテオライトＢ"));
            assert_eq!(card(0x53b).name().as_deref(), Some("Ａブレイザー"));
            assert_eq!(card(0x0cf).name().as_deref(), Some("アシッドイリーガル"));
            assert!(card(0x0cf).description().is_some_and(|d| d.starts_with("ぼうそうしたアシッドが")));
            assert_eq!(assets.num_white_card_sets(), 97);
            check_brother_cards(&assets, if joker { "rj_jp" } else { "ba_jp" });
            assert!((0..6).all(|n| assets.sub_card_name(n).is_some_and(|s| !s.is_empty())));
            assert_eq!(assets.server_name(33), Some("アルファ"));
            assert!((1..=56).all(|s| assets.server_name(s).is_some()));
            assert_eq!(assets.abilities().len(), NUM_ABILITIES);
            assert_eq!(assets.noise_cards().len(), NUM_NOISE_CARDS);
            assert_eq!(assets.noise_card(0x43).unwrap().name, "エンプティーＮ");
            assert_eq!(assets.joker_program(), "ジョーカーＰＧＭ");
            let purposes = check_purposes(&assets);
            assert_eq!(purposes[0], "アルティメットバトルマスター");
            assert_eq!(purposes[9], "アルティメットファイナライズ");
            assert_eq!(assets.purpose_card_label(PURPOSE_LABEL_TURN), Some("ターン"));
            assert!(!assets.mega_weapon(0x1812).unwrap().name.is_empty());
            for form in 0..NUM_NOISE_FORMS {
                let art = assets.noise_art(form).unwrap();
                assert_eq!(art.portrait.dimensions(), (40, 48));
                assert_eq!(art.card.dimensions(), (40, 48));
                assert_eq!(art.symbol.dimensions(), (48, 40));
            }
            assert!(assets.element_icon(3).is_some());
            assert!((0..assets.num_chips()).any(|id| assets.card_marks(id).contains(&MARK_SWORD)));
            eprintln!(
                "{var}: {:?} / {:?} / {:?} / {:?} / {:?}",
                card(0x0c4).name(),
                card(0x18d).name(),
                assets.ability(0x3892).map(|a| &a.name),
                assets.mega_weapon(0x1812).map(|w| &w.name),
                assets.ability(0x3892).map(|a| &a.description),
            );
            if let Ok(dir) = std::env::var("SF3_ART_OUT") {
                for form in 0..NUM_NOISE_FORMS {
                    let art = assets.noise_art(form).unwrap();
                    art.portrait.save(format!("{dir}/{var}_portrait_{form:02}.png")).unwrap();
                    art.card.save(format!("{dir}/{var}_card_{form:02}.png")).unwrap();
                    art.symbol.save(format!("{dir}/{var}_symbol_{form:02}.png")).unwrap();
                }
                for frame in 0..10 {
                    if let Some(mark) = assets.mark(frame) {
                        mark.save(format!("{dir}/{var}_mark{frame}.png")).unwrap();
                    }
                }
            }
        }
    }

    /// Against a real cart in `SF3_ROM` (RJ US).
    #[test]
    #[ignore = "needs SF3_ROM"]
    fn real_cart() {
        let assets = Assets::new(&CRRE_00, std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap());
        // The DS menu icon, from the banner.
        let (version, icon) = assets.version_icon().unwrap();
        assert_eq!((version, icon.dimensions()), (crate::save::Version::RedJoker, (32, 32)));
        let card = |id| assets.chip(id).unwrap();
        assert_eq!(card(0x001).name().as_deref(), Some("Cannon"));
        // The title screen's marks: 32x32 stars, the 48x48 emblem; with
        // SF3_TITLE_MARKS_OUT set, written there as PNGs.
        for (i, &star) in crate::save::MAIN_MENU_STARS.iter().enumerate() {
            let mark = assets.title_mark(star).unwrap();
            let size = if star == crate::save::MainMenuStar::Emblem { 48 } else { 32 };
            assert_eq!(mark.dimensions(), (size, size), "{star:?}");
            if let Ok(dir) = std::env::var("SF3_TITLE_MARKS_OUT") {
                mark.save(format!("{dir}/mark_{i}_{star:?}.png")).unwrap();
            }
        }
        // The Noise pictures, and with SF3_NOISE_ART_OUT set, written
        // there as PNGs to set beside the RE notes' tools/noise_art.py.
        for form in 0..NUM_NOISE_FORMS {
            let art = assets.noise_art(form).unwrap();
            assert_eq!(art.portrait.dimensions(), (40, 48));
            assert_eq!(art.card.dimensions(), (40, 48));
            assert_eq!(art.symbol.dimensions(), (48, 40));
            if let Ok(dir) = std::env::var("SF3_NOISE_ART_OUT") {
                art.portrait.save(format!("{dir}/portrait_{form:02}.png")).unwrap();
                art.card.save(format!("{dir}/icon_{form:02}.png")).unwrap();
                art.symbol.save(format!("{dir}/emblem_{form:02}.png")).unwrap();
            }
        }
        // The Brother screen's Opponent Noise and ACCESS cards, and with
        // SF3_BROTHER_CARDS_OUT set, written there as PNGs.
        check_brother_cards(&assets, "us");
        assert_eq!(assets.sub_card_name(0), Some("SmEnrgy"));
        assert_eq!((assets.hp_memory_name(0), assets.hp_memory_name(1)), (Some("HPMem10"), Some("HPMem20")));
        assert_eq!(assets.sub_card_name(5), Some("SrchEye"));
        assert_eq!(assets.server_name(1), Some("Taurus"));
        assert_eq!(assets.server_name(32), Some("Bass"));
        assert_eq!(assets.server_name(33), Some("Alpha"));
        assert_eq!(assets.server_name(56), Some("Omega"));
        assert_eq!(card(0x001).attack_power(), 40);
        assert!(matches!(card(0x001).class(), ChipClass::Standard));
        assert_eq!(card(0x005).name().as_deref(), Some("AirSpread1"));
        // The White Card sets' 100-damage NFB cards, from gBattleCards500
        // and the second name table; the Brother cards stay unnamed.
        assert_eq!(card(0x53a).name().as_deref(), Some("MteorLight"));
        assert_eq!(card(0x53b).name().as_deref(), Some("AtomBlazer"));
        assert_eq!((card(0x53a).attack_power(), card(0x53b).attack_power()), (50, 100));
        assert!(assets.chip(0x501).is_none());
        assert!(assets.pictures(0x53a).is_some() && assets.pictures(0x53b).is_some());
        assert!(!assets.chip_is_legal(0x53a));
        // The game's ID order: Cannon, PlusCannon, HevyCannon, then
        // ImpctCanon (0x110); Crimson Meteor last, at 397.
        assert_eq!(card(0x001).library_sort_order(), Some(1));
        assert_eq!(card(0x110).library_sort_order(), Some(4));
        assert_eq!(card(0x0ce).library_sort_order(), Some(397));
        assert_eq!(card(0x001).library_name_order(), Some(70));
        // Flag 0x0001 clear: the Attack sort takes 0x072 as 0.
        assert_eq!(card(0x072).attack_power(), 100);
        assert_eq!(card(0x072).library_attack(), 0);
        assert_eq!(card(0x001).library_attack(), 40);
        assert_eq!(card(0x0ce).name().as_deref(), Some("CrmsnMteor"));
        assert_eq!(card(0x0cf).name().as_deref(), Some("AcidArrest"));
        assert_eq!(
            card(0x0ce).description().as_deref(),
            Some("Dbl shot of
CrimsnDragn
DstryrBreath")
        );
        assert!(assets.chip_is_legal(0x001));
        // Support cards carry class 0 and go in folders too.
        assert_eq!(card(0x089).name().as_deref(), Some("Invisible"));
        assert!(assets.chip_is_legal(0x089));
        // Black Ace's own cards don't, on Red Joker.
        assert!(!assets.chip_is_legal(0x0c4));
        assert!(!assets.chip_is_legal(0x000));
        let legal = (0..assets.num_chips()).filter(|&id| assets.chip_is_legal(id)).count();
        for id in [0x001, 0x005, 0x0ce, 0x112, 0x18d] {
            let c = card(id);
            eprintln!(
                "{id:#05x} {:?} {:?} element {} damage {} {:?}",
                c.name(),
                c.class() as u8,
                c.element(),
                c.attack_power(),
                c.description()
            );
        }
        eprintln!("{legal} cards a Red Joker folder can hold");
        // Standard, Mega, Giga: the shown sizes.
        assert_eq!(card(0x001).image().dimensions(), (72, 54));
        assert_eq!(card(0x0c4).image().dimensions(), (108, 84), "WingBlade, a Giga card");
        // The White Card set of the Libra saves (RE notes docs/save.md).
        assert_eq!(assets.num_white_card_sets(), 97);
        let set = assets.white_card_set(0x3a).unwrap();
        let names: Vec<_> = set.iter().map(|&c| card(c as usize).name().unwrap()).collect();
        assert_eq!(names, ["Bushido3", "Bushido3", "Bushido2", "Bushido1"]);
        // Abilities: 0x3892 is UndrShrt's level 1; SprArmr level 1 costs 700.
        assert_eq!(assets.joker_program(), "JokrPrgm");
        let purposes = check_purposes(&assets);
        assert_eq!(purposes[0], "UltmteBattleMstr");
        assert_eq!(purposes[9], "UltmteFinalize");
        assert_eq!(assets.purpose_card_label(PURPOSE_LABEL_TURN), Some("Turn"));
        assert_eq!(assets.purpose_card_label(PURPOSE_LABEL_ACCESS), Some("Access"));
        let undershirt = assets.ability(0x3892).unwrap();
        assert_eq!((undershirt.effect, undershirt.level, undershirt.name.as_str()), (0x3800, 1, "UndrShrt"));
        assert_eq!(assets.ability(0x3896).unwrap().capacity, 700);
        // Every level of an effect shares its group; HP+ stacks (group 0).
        assert_ne!(assets.ability(0x3800).unwrap().group, 0);
        assert_eq!(assets.ability(0x38c6).unwrap().group, assets.ability(0x3800).unwrap().group);
        assert_eq!(assets.ability(0x3867).unwrap().group, 0);
        // The game's ID order opens with HP+50, then UndrShrt.
        assert!(assets.ability(0x3867).unwrap().sort_key < assets.ability(0x3800).unwrap().sort_key);
        assert_eq!(assets.abilities().len(), NUM_ABILITIES);
        // Noise Cards and Mega Weapons.
        assert_eq!(assets.noise_cards().len(), NUM_NOISE_CARDS);
        assert!(!assets.noise_card(0x43).unwrap().name.is_empty());
        let fang = assets.mega_weapon(0x1812).unwrap();
        assert_eq!(
            (fang.name.as_str(), fang.attack, fang.rapid, fang.charge, fang.effect),
            ("WhiteFang", 1, 3, 3, 20)
        );
        // The element and property marks.
        assert!(assets.element_icon(3).is_some_and(|i| i.dimensions() == (MARK_ICON_SIZE, MARK_ICON_SIZE)));
        assert!((0..assets.num_chips()).any(|id| assets.card_marks(id).contains(&MARK_SWORD)));
        eprintln!(
            "noise 0x43: {:?}; ability 0x38c6: {:?}",
            assets.noise_card(0x43),
            assets.ability(0x38c6)
        );
        let with_pictures = (1..=LAST_CARD).filter(|&id| assets.pictures(id).is_some()).count();
        eprintln!("{with_pictures} cards with a picture");
        if let Ok(dir) = std::env::var("SF3_ART_OUT") {
            for id in [0x001, 0x089, 0x0c4, 0x0d0, 0x112, 0x18d] {
                card(id).image().save(format!("{dir}/{id:03x}.png")).unwrap();
                card(id).icon().save(format!("{dir}/{id:03x}_icon.png")).unwrap();
            }
            for frame in 0..10 {
                if let Some(mark) = assets.mark(frame) {
                    mark.save(format!("{dir}/mark{frame}.png")).unwrap();
                }
            }
        }
    }
}

/// The Purpose bonuses' steps and caps, read from the code that applies
/// them (`func_0202b820`, the ability switch: RE notes
/// docs/card_damage_bonus.md), so a Mod that changed them is shown as
/// it plays. Each bonus has its own case, found by its shape in Thumb:
///
/// ```text
/// adds r0, r4, #0 ; adds r0, #OFF ; ldrb r0, [r0] ; adds r1, r0, #STEP
/// ```
///
/// `OFF` is the bonus's byte in the player's stats (+0x24 Access Lv,
/// +0x25 Finalize Turns, +0x26..+0x2c the Attack Stars). The cap follows
/// as `cmp r0, #CAP ; bls ; movs r0, #CAP` (Access Lv), or in a `bl` to
/// a helper starting `cmp r1, #CAP` (the others). Anything not found
/// exactly as expected keeps the game's number, so a cart whose code was
/// rewritten some other way reads as the game as sold.
pub fn purpose_limits(code: &[u8]) -> PurposeLimits {
    let hw: Vec<u16> = code.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let at = |i: usize| hw.get(i).copied().unwrap_or(0);
    // (offset, step, cap) of every case, in code order.
    let mut cases: Vec<(u8, u8, Option<u8>)> = Vec::new();
    for i in 0..hw.len().saturating_sub(4) {
        if !(hw[i] == 0x1c20 && hw[i + 1] & 0xff00 == 0x3000 && hw[i + 2] == 0x7800 && hw[i + 3] & 0xfe3f == 0x1c01) {
            continue;
        }
        let off = (hw[i + 1] & 0xff) as u8;
        if !(0x24..=0x2c).contains(&off) {
            continue;
        }
        let step = ((hw[i + 3] >> 6) & 7) as u8;
        let mut cap = None;
        for j in i + 4..i + 14 {
            let h = at(j);
            if h & 0xf800 == 0xf000 && at(j + 1) & 0xf800 == 0xf800 {
                let mut o = (((h & 0x7ff) as i32) << 12) | (((at(j + 1) & 0x7ff) as i32) << 1);
                if o & 0x40_0000 != 0 {
                    o -= 0x80_0000;
                }
                let target = (2 * j as i64 + 4 + o as i64) / 2;
                let t = usize::try_from(target).ok().map_or(0, at);
                if t & 0xff00 == 0x2900 && at(usize::try_from(target).unwrap_or(0) + 2) == 0x2000 | (t & 0xff) {
                    cap = Some((t & 0xff) as u8);
                }
                break;
            }
            if h & 0xff00 == 0x2800 && at(j + 2) == 0x2000 | (h & 0xff) {
                cap = Some((h & 0xff) as u8);
                break;
            }
        }
        cases.push((off, step, cap));
    }
    let only = |off: u8| -> Vec<(u8, Option<u8>)> {
        cases.iter().filter(|c| c.0 == off).map(|c| (c.1, c.2)).collect()
    };
    let mut limits = PurposeLimits::default();
    if let [(s1, Some(c1)), (s2, Some(c2))] = only(0x25)[..] {
        if c1 == c2 {
            limits.turn_steps = [s1, s2];
            limits.turn_cap = c1;
        }
    }
    if let [(s, Some(c))] = only(0x24)[..] {
        limits.access_step = s;
        limits.access_cap = c;
    }
    // The stats' star bytes: none, Sword, Break, then the elements.
    const STAR_BYTES: [u8; NUM_STAR_KINDS] = [0x26, 0x29, 0x2a, 0x2b, 0x2c, 0x27, 0x28];
    for (kind, off) in STAR_BYTES.into_iter().enumerate() {
        if let [(s, Some(c))] = only(off)[..] {
            limits.star_steps[kind] = s;
            limits.star_caps[kind] = c;
        }
    }
    limits
}
