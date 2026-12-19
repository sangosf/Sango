//! Where the cart's tables and message blocks hold what the editor
//! reads, and the records it reads from them.

/// Cards whose own name and description entries are "????": Crimson
/// Meteor and Acid Arrest, which the game names by the entries of these
/// IDs (CrmsnMteor / メテオオブクリムゾン, AcidArrest / アシッドイリーガル).
pub(super) const SHOWN_AS: [(usize, usize); 2] = [(0x0ce, 0x53d), (0x0cf, 0x53e)];
/// The first ID of the second name and description tables.
pub(super) const FIRST_SPECIAL_ID: usize = 0x500;
/// `gBattleCards500`'s entries, 0x500-0x542.
pub(super) const NUM_CARDS_500: usize = 0x43;
/// The first card from 0x500 up that is a card of its own, named by the
/// second name table: 0x500-0x505 are the Brother cards, which the game
/// names from the Brother's profile.
pub(super) const FIRST_NAMED_500: usize = 0x506;

/// The Purposes: 0 Ultimate Battle Master ... 9 Ultimate Finalize.
pub const NUM_PURPOSES: usize = 10;
/// Where the Purposes' names start in their message table.
pub(super) const PURPOSE_NAMES_FIRST: usize = 3;
/// The Purpose Card screen's labels for Finalize Turns and Access Lv.
pub const PURPOSE_LABEL_TURN: usize = 17;
pub const PURPOSE_LABEL_ACCESS: usize = 18;

/// The ability names' entry Red Joker shows for Ace Program: after
/// the effects' own, in every version.
pub(super) const JOKER_PROGRAM_NAME: usize = 146;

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
pub(super) const NOISE_CARD_FRAMES: [usize; NUM_NOISE_FORMS] = [10, 1, 2, 0, 4, 5, 6, 8, 9, 3, 7, 10];
pub(super) const NOISE_SYMBOL_FRAMES: [usize; NUM_NOISE_FORMS] = [0, 2, 3, 1, 5, 6, 7, 9, 10, 4, 8, 11];

/// The Brother screen's cards for slots that hold no Brother, 80x48, in
/// the language's `subscreen_local.bin` (the archive of the marks), the
/// same entries in the US and JP carts: an Opponent Noise card per form
/// ("OPPONENT", "RIVAL" on the JP carts), then the Satellite and Meteor
/// Server ACCESS cards. Found by their size; which form a card is, by
/// its Noise symbol, and which server card is which, by its colour
/// (blue Satellite, red Meteor), not from the game's code.
pub(super) const BROTHER_CARDS_FIRST: usize = 5;
/// The message block of the Sub Cards' names in `mess_static.bin`.
pub(super) const SUB_CARD_NAMES_BLOCK: usize = 10;
/// The message block of item list 2's names (items 0x1000 up) in
/// `mess_static.bin`: entry 8 Mr. Hertz, 13 Noise Frag.
pub(super) const KEY_ITEM_NAMES_BLOCK: usize = 8;
/// The message block of the HP Memories' names in `mess_static.bin`:
/// entry 0 HPMem10 (item 0x2800), 1 HPMem20 (0x2801).
pub(super) const HP_MEMORY_NAMES_BLOCK: usize = 11;
/// The message block of the BCD Access Port servers' names in
/// `mess_static.bin`, by server number: Taurus ... Bass for Satellite
/// Server LV1-32, Alpha ... Omega for Meteor Server LV1-24 (US and JP).
pub(super) const SERVER_NAMES_BLOCK: usize = 17;
/// mess_static's enemy names (both languages): six per boss from
/// [`BOSS_NAMES_FIRST`], record 0x81's first; the Record screen shows
/// the fourth, the [R] one.
pub(super) const BOSS_NAMES_BLOCK: usize = 4;
pub(super) const BOSS_NAMES_FIRST: usize = 0xbd;
pub(super) const BOSS_NAMES_PER_BOSS: usize = 6;
pub(super) const BOSS_NAME_SHOWN: usize = 3;
/// The first boss record ID (Spade Magnes).
pub const FIRST_BOSS_RECORD: u16 = 0x81;
pub const NUM_BOSS_RECORDS: usize = 12;
pub const NUM_GA_TIME_LIMITS: usize = 11;
pub const NUM_GA_DAMAGES: usize = NUM_GA_TIME_LIMITS + 1;
pub(super) const NUM_GALAXY_ADVANCES: usize = 39;
/// A Galaxy Advance card's damage word: this bit and its row.
pub(super) const GA_DAMAGE_ROW: u32 = 0x8000;
pub(super) const NUM_BROTHER_CARDS: usize = 12;
/// Each form's Opponent Noise card (none and Rogue have none): the cards
/// go Cancer, Corvus, Crown, Cygnus, Gemini, Libra, Ophiuca, Taurus,
/// Wolf, Virgo.
pub(super) const OPPONENT_CARDS: [Option<usize>; NUM_NOISE_FORMS] =
    [None, Some(5), Some(1), Some(0), Some(4), Some(6), Some(3), Some(7), Some(9), Some(2), Some(8), None];
pub(super) const SATELLITE_ACCESS_CARD: usize = 10;
pub(super) const METEOR_ACCESS_CARD: usize = 11;
/// The BCD Access Port servers' cards (`subscreen_infotbl.bin` entry
/// 14): 57 servers (0 empty) of 35 card IDs, 7 rows of 5.
pub(super) const SERVERS_ENTRY: usize = 14;
pub const SERVER_ROWS: usize = 7;
/// The folder table (`subscreen_infotbl.bin` entry 1, the same in all
/// four carts): 64 entries of 30 card IDs and a Noise form byte. Entries
/// 0-3 are the default folders, 4-33 the 30 Transformation Archives
/// (Taurus, Cygnus, Libra, Ophiuca, Gemini, Cancer, Wolf, Crown, Virgo,
/// Corvus; F1, F2, F3 each), the rest unused Cannon filler.
pub(super) const FOLDERS_ENTRY: usize = 1;
pub(super) const FOLDER_RECORD: usize = 0x3e;
/// The folder names in `mess_static.bin`, by folder table entry (US
/// "TaurusF1", JP "オックスF1").
pub(super) const FOLDER_NAMES_BLOCK: usize = 12;
/// The first archive's folder table entry, and how many there are.
pub(super) const FIRST_ARCHIVE_ENTRY: usize = 4;
pub const NUM_ARCHIVES: usize = 30;
/// An archive's ID, as a folder entry holds it: item list 6 (0x3000) plus
/// its folder table entry.
pub const FIRST_ARCHIVE_ID: u16 = 0x3000 + FIRST_ARCHIVE_ENTRY as u16;
pub const SERVER_COLUMNS: usize = 5;
pub(super) const SERVER_CARDS: usize = SERVER_ROWS * SERVER_COLUMNS;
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

/// Where a Brother card's Brother came from, which picks its description
/// ([`Assets::brother_card_description`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrotherCardSource {
    Brother,
    SatelliteServer,
    MeteorServer,
    OpponentNoise,
}
