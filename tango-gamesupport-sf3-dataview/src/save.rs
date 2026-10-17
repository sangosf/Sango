//! A Star Force 3 cartridge save.
//!
//! The cart carries a 2 Mbit flash (0x40000 bytes) holding the game's
//! two files, DATA01 and DATA02. Each file is a region: a 0x100-byte
//! header, then two banks the game writes in turn, so a save that dies
//! halfway leaves the other bank whole. A bank is a 0x100-byte header and
//! the file's data, Nintendo LZ77 (type 0x10) when it is shorter that
//! way. Every header and every bank's data carries a CRC32. Next to each
//! file sits a small region of the same shape holding 0x50 raw bytes
//! (what they are isn't mapped yet; they ride along untouched).
//!
//! Decoded, a file is 0x7564 bytes: the game's live `gSaveData` struct
//! (RJ US `0x020f8d00`), so an offset here is that address's offset into
//! it. The field map is the RE notes' `docs/save.md`; the container is
//! `sango/docs/save_format.md`.
//!
//! Every region header opens with the game's build tag, NUL-padded:
//! `rr3_r080711` for Red Joker and `rr3_b080711` for Black Ace. The US
//! and JP builds of a version write the same tag, so the tag says which
//! version a dump is, not which region.

use tango_gamesupport_common_dataview::save::{self, Error};

/// The flash's size, which is what a raw dump of it is.
pub const SIZE: usize = 0x40000;

/// The build tag each version writes at the head of every region.
pub const TAG_RED_JOKER: &[u8] = b"rr3_r080711";
pub const TAG_BLACK_ACE: &[u8] = b"rr3_b080711";

/// A decoded file's size.
pub const DATA_SIZE: usize = 0x7564;

/// Where each file's region header sits: DATA01, DATA02.
const FILE_REGIONS: [usize; 2] = [0x0, 0xf500];

const BANK_MAGIC: u32 = u32::from_le_bytes(*b"BANK");
const HEADER_SIZE: usize = 0x100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Version {
    RedJoker,
    BlackAce,
}

fn u32_at(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

fn u16_at(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(buf[offset..offset + 2].try_into().unwrap())
}

fn put_u32(buf: &mut [u8], offset: usize, v: u32) {
    buf[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u16(buf: &mut [u8], offset: usize, v: u16) {
    buf[offset..offset + 2].copy_from_slice(&v.to_le_bytes());
}

/// A region header's fields (after the 0x10-byte tag).
#[derive(Clone, Copy, Debug)]
struct Region {
    banks: usize,
    stride: usize,
    first: usize,
}

impl Region {
    /// The header at `offset`, if its CRC32 holds: the CRC of header bytes
    /// 0x00-0x2b with its own field (+0x28) zeroed.
    fn read(flash: &[u8], offset: usize) -> Option<Self> {
        let header = flash.get(offset..offset + 0x2c)?;
        let mut check = header.to_vec();
        check[0x28..0x2c].fill(0);
        if crc32fast::hash(&check) != u32_at(header, 0x28) {
            return None;
        }
        let region = Self {
            banks: u32_at(header, 0x18) as usize,
            stride: u32_at(header, 0x1c) as usize,
            first: u32_at(header, 0x20) as usize,
        };
        (region.banks > 0 && region.stride > HEADER_SIZE && region.bank(region.banks - 1) + region.stride <= SIZE)
            .then_some(region)
    }

    fn bank(&self, index: usize) -> usize {
        self.first + index * self.stride
    }
}

/// A bank header's fields.
#[derive(Clone, Copy, Debug)]
struct Bank {
    counter: u32,
    stored: usize,
    decoded: usize,
}

impl Bank {
    /// The bank at `offset`, if its header and data CRC32s both hold. The
    /// header's covers bytes 0x00-0x1b with both checks (+0xc, +0x10)
    /// zeroed; the data's covers the stored bytes.
    fn read(flash: &[u8], offset: usize, stride: usize) -> Option<Self> {
        let header = flash.get(offset..offset + 0x1c)?;
        if u32_at(header, 0) != BANK_MAGIC {
            return None;
        }
        let bank = Self {
            counter: u32_at(header, 0x8),
            stored: u32_at(header, 0x14) as usize,
            decoded: u32_at(header, 0x18) as usize,
        };
        if HEADER_SIZE + bank.stored > stride {
            return None;
        }
        let mut check = header.to_vec();
        check[0xc..0x14].fill(0);
        let data = &flash[offset + HEADER_SIZE..offset + HEADER_SIZE + bank.stored];
        (crc32fast::hash(&check) == u32_at(header, 0xc) && crc32fast::hash(data) == u32_at(header, 0x10)).then_some(bank)
    }
}

/// The region's newest valid bank: its offset and header.
fn current_bank(flash: &[u8], region: &Region) -> Option<(usize, Bank)> {
    (0..region.banks)
        .filter_map(|i| Bank::read(flash, region.bank(i), region.stride).map(|b| (region.bank(i), b)))
        .max_by_key(|(_, b)| b.counter)
}

/// The data a bank holds, decompressed when it is stored shorter.
fn bank_data(flash: &[u8], offset: usize, bank: &Bank) -> Option<Vec<u8>> {
    let stored = &flash[offset + HEADER_SIZE..offset + HEADER_SIZE + bank.stored];
    if bank.stored == bank.decoded {
        return Some(stored.to_vec());
    }
    let data = tango_gamesupport_common_dataview::rom::unlz77(&mut &stored[..]).ok()?;
    (data.len() == bank.decoded).then_some(data)
}

/// Write `data` the way the game does: into the bank after the current
/// one, with the counter one past it. A crash between the two writes
/// would leave the old bank current, which is the point of having two.
fn write_bank(flash: &mut [u8], region: &Region, data: &[u8]) {
    let (index, counter) = match current_bank(flash, region) {
        Some((offset, bank)) => (((offset - region.first) / region.stride + 1) % region.banks, bank.counter + 1),
        None => (0, 0),
    };
    let compressed = lz77(data);
    let stored = if HEADER_SIZE + compressed.len() <= region.stride && compressed.len() < data.len() {
        compressed
    } else {
        data.to_vec()
    };
    let offset = region.bank(index);
    let bank = &mut flash[offset..offset + region.stride];
    bank.fill(0);
    put_u32(bank, 0x0, BANK_MAGIC);
    put_u32(bank, 0x4, index as u32);
    put_u32(bank, 0x8, counter);
    put_u32(bank, 0x14, stored.len() as u32);
    put_u32(bank, 0x18, data.len() as u32);
    let header_check = crc32fast::hash(&bank[..0x1c]);
    put_u32(bank, 0xc, header_check);
    put_u32(bank, 0x10, crc32fast::hash(&stored));
    bank[HEADER_SIZE..HEADER_SIZE + stored.len()].copy_from_slice(&stored);
}

/// Nintendo LZ77 (type 0x10), greedy: the longest match in the 4 KiB
/// window behind. Any valid stream decodes, so it needn't match the
/// game's own compressor byte for byte.
fn lz77(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x10, data.len() as u8, (data.len() >> 8) as u8, (data.len() >> 16) as u8];
    let mut i = 0;
    while i < data.len() {
        let flags_at = out.len();
        out.push(0);
        for bit in 0..8 {
            if i >= data.len() {
                break;
            }
            let max = (data.len() - i).min(18);
            let (mut best_len, mut best_disp) = (0, 0);
            if max >= 3 {
                for j in (i.saturating_sub(0x1000)..i).rev() {
                    let mut len = 0;
                    while len < max && data[j + len] == data[i + len] {
                        len += 1;
                    }
                    if len > best_len {
                        (best_len, best_disp) = (len, i - j);
                        if len == max {
                            break;
                        }
                    }
                }
            }
            if best_len >= 3 {
                out[flags_at] |= 0x80 >> bit;
                let d = best_disp - 1;
                out.push(((best_len - 3) << 4 | d >> 8) as u8);
                out.push(d as u8);
                i += best_len;
            } else {
                out.push(data[i]);
                i += 1;
            }
        }
    }
    out
}

/// The card list (item list 0): an order counter, a clean flag, then one
/// 4-byte entry per card ID: the count, a check byte, the order the card
/// was first got in.
const CARD_LIST: usize = 0x090;
const CARD_LIST_CLEAN: usize = 0x092;
const CARD_LIST_ENTRIES: usize = 0x094;
/// What the clean flag holds while no entry has been caught tampered.
const CARD_LIST_CLEAN_VALUE: u16 = 0x00a1;
pub const NUM_LISTED_CARDS: usize = 0x18f;
/// The most of one card the game keeps.
pub const MAX_CARD_COUNT: usize = 99;

/// Each entry's check byte is its count XORed with this key (the game's
/// `gCardListCheckKeys`, the same 0x18f bytes in all four builds: RJ US
/// `0x020d9284`, BA JP `0x020d22c4`).
const CARD_LIST_KEYS: [u8; NUM_LISTED_CARDS] = *include_bytes!("card_list_keys.bin");

/// The folders: four entries (u16 0x3000 + folder number, u16
/// uneditable flag), then the four folders, 0x52 bytes each: a 9-char
/// name, then 30 card IDs.
const FOLDERS: usize = 0xb34;
const FOLDER_STRIDE: usize = 0x52;
const FOLDER_CARDS: usize = 0x12;
pub const NUM_FOLDERS: usize = 4;
pub const FOLDER_SIZE: usize = 30;

/// Zenny, a u32, and its check: Zenny XORed with a constant.
const ZENNY: usize = 0x6d4;
const ZENNY_CHECK: usize = 0x6d8;
const ZENNY_KEY: u32 = 0x02312890;
/// The most Zenny the game keeps.
pub const MAX_ZENNY: u32 = 999999;

/// The equipped Mega Weapon (u16 item ID 0x1800-0x1815), and a byte per
/// Mega Weapon: owned or not.
const MEGA_WEAPON: usize = 0x010;
const MEGA_WEAPONS_OWNED: usize = 0x741;
pub const FIRST_MEGA_WEAPON: u16 = 0x1800;
pub const NUM_MEGA_WEAPONS: usize = 22;

/// The owned abilities (item list 7): a clean flag, then a count and a
/// check byte per ability ID 0x3800-0x395d, as in the card list.
const ABILITY_LIST_CLEAN: usize = 0x770;
const ABILITY_LIST_ENTRIES: usize = 0x772;
const ABILITY_LIST_CLEAN_VALUE: u16 = 0x0065;
pub const FIRST_ABILITY: u16 = 0x3800;
const NUM_LISTED_ABILITIES: usize = 0x15e;
/// `gAbilityListCheckKeys` (RJ US `0x020d9414`, BA JP `0x020d2454`).
const ABILITY_LIST_KEYS: [u8; NUM_LISTED_ABILITIES] = *include_bytes!("ability_list_keys.bin");

/// Mega Man's profile: his Noise form (u8), White Card set (u8) and
/// Ability Wave capacity (u16).
const PROFILE: usize = 0xc98;
const LINK_POWER: usize = PROFILE + 0x60;
const NOISE_FORM: usize = PROFILE + 0x68;
const WHITE_CARD: usize = PROFILE + 0x69;
/// Gemini Noise: the form whose folders use their tag cards.
pub const NOISE_GEMINI: u8 = 4;

/// The 5 equipped Noise Cards (u16 card numbers; 100 an empty slot).
const NOISE_CARDS: usize = 0x7454;
pub const NUM_NOISE_SLOTS: usize = 5;
pub const NO_NOISE_CARD: u16 = 100;

/// A folder's tag card slots (2 bytes) and default card slot (a byte),
/// after its 30 cards; 0xff for none.
const FOLDER_TAGS: usize = 0x4e;
const FOLDER_REGULAR: usize = 0x50;
const NO_SLOT: u8 = 0xff;

/// Mega Man's max HP (u16) and the equipped folder (u8, 0-3).
const MAX_HP: usize = 0x00c;
const EQUIPPED_FOLDER: usize = 0x00e;

/// The 20 equipped abilities (u16 ability IDs, 0 empty).
const ABILITIES: usize = 0x02e;
pub const NUM_ABILITY_SLOTS: usize = 20;
/// The MegaClass+1 and GigaClass+1 abilities (each capacity cost has an
/// ID of its own): one more Mega, or Giga, card in the folder apiece.
const MEGA_CLASS_ABILITIES: [u16; 5] = [0x386f, 0x38ae, 0x38c4, 0x38da, 0x38e6];
const GIGA_CLASS_ABILITIES: [u16; 4] = [0x3871, 0x38af, 0x38c5, 0x38db];

/// A folder entry's uneditable flag (+2 of the entry, before the
/// folders): a folder with it set isn't held to the folder rules.
const FOLDER_ENTRIES: usize = 0xb24;

#[derive(Clone)]
pub struct Save {
    /// The whole flash, as loaded; a file that is edited is written back
    /// into it on the way out.
    flash: Vec<u8>,
    version: Version,
    /// Which file this is: 0 DATA01, 1 DATA02.
    file: usize,
    /// The file, decoded.
    data: Vec<u8>,
    /// Whether `data` changed since it was read: an untouched save goes
    /// back out as the same bytes it came in as.
    edited: bool,
    /// What [`Save::set_card_list_fixed`] overwrote, so unticking it puts
    /// the lists back: each list's clean flag, and each entry's count and
    /// check byte as they were (the card list's, then the ability list's).
    card_list_before_fix: Option<[(u16, Vec<(u8, u8)>); 2]>,
    /// The folder the editor shows and edits, when not the equipped one.
    /// A view, not save data: nothing writes it out.
    viewed_folder: Option<usize>,
}

impl Save {
    /// Recognize a dump and decode its DATA01. Shorter dumps are padded
    /// with erased flash, the way a trimmed dump would be; anything longer
    /// than the flash is not one of this cart's saves.
    pub fn new(buf: &[u8]) -> Result<Self, Error> {
        Self::open(buf, 0)
    }

    /// Recognize a dump and decode one of its files (0 DATA01, 1 DATA02).
    pub fn open(buf: &[u8], file: usize) -> Result<Self, Error> {
        if buf.len() > SIZE {
            return Err(Error::InvalidSize(buf.len()));
        }
        let mut flash = buf.to_vec();
        flash.resize(SIZE, 0xff);
        let version = if flash.starts_with(TAG_RED_JOKER) {
            Version::RedJoker
        } else if flash.starts_with(TAG_BLACK_ACE) {
            Version::BlackAce
        } else {
            return Err(Error::InvalidGameName(flash[..TAG_RED_JOKER.len()].to_vec()));
        };
        let region = Region::read(&flash, FILE_REGIONS[file]).ok_or(Error::InvalidSize(buf.len()))?;
        let (offset, bank) = current_bank(&flash, &region).ok_or(Error::InvalidSize(buf.len()))?;
        let data = bank_data(&flash, offset, &bank)
            .filter(|d| d.len() == DATA_SIZE)
            .ok_or(Error::InvalidSize(buf.len()))?;
        Ok(Save {
            flash,
            version,
            file,
            data,
            edited: false,
            card_list_before_fix: None,
            viewed_folder: None,
        })
    }

    pub fn version(&self) -> Version {
        self.version
    }

    /// The decoded file (`gSaveData`).
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn equipped_folder(&self) -> usize {
        match self.data[EQUIPPED_FOLDER] as usize {
            folder if folder < NUM_FOLDERS => folder,
            _ => 0,
        }
    }

    pub fn set_equipped_folder(&mut self, folder: usize) {
        self.data[EQUIPPED_FOLDER] = folder as u8;
        self.edited = true;
    }

    pub fn max_hp(&self) -> u16 {
        u16_at(&self.data, MAX_HP)
    }

    /// Whether the game holds the folder to its rules (copies, Mega and
    /// Giga counts): not when its entry's uneditable flag is set.
    pub fn folder_checked(&self, folder: usize) -> bool {
        u16_at(&self.data, FOLDER_ENTRIES + folder * 4 + 2) == 0
    }

    /// How many of the equipped abilities are among `ids`.
    fn abilities_among(&self, ids: &[u16]) -> usize {
        (0..NUM_ABILITY_SLOTS)
            .filter(|i| ids.contains(&u16_at(&self.data, ABILITIES + i * 2)))
            .count()
    }

    pub fn zenny(&self) -> u32 {
        u32_at(&self.data, ZENNY)
    }

    /// Set Zenny, capped at what the game keeps, with its check value.
    pub fn set_zenny(&mut self, zenny: u32) {
        let zenny = zenny.min(MAX_ZENNY);
        put_u32(&mut self.data, ZENNY, zenny);
        put_u32(&mut self.data, ZENNY_CHECK, zenny ^ ZENNY_KEY);
        self.edited = true;
    }

    /// The folder the editor shows: the one picked to look at, else the
    /// equipped one.
    pub fn viewed_folder(&self) -> usize {
        self.viewed_folder.unwrap_or_else(|| self.equipped_folder())
    }

    /// Look at another folder. Not an edit: the save's bytes don't change.
    pub fn set_viewed_folder(&mut self, folder: usize) {
        if folder < NUM_FOLDERS {
            self.viewed_folder = Some(folder);
        }
    }

    fn folder_offset(folder: usize) -> usize {
        FOLDERS + folder * FOLDER_STRIDE
    }

    /// The folder's default (regular) card slot.
    pub fn regular_slot(&self, folder: usize) -> Option<usize> {
        let slot = self.data[Self::folder_offset(folder) + FOLDER_REGULAR];
        ((slot as usize) < FOLDER_SIZE).then_some(slot as usize)
    }

    pub fn set_regular_slot(&mut self, folder: usize, slot: Option<usize>) {
        self.data[Self::folder_offset(folder) + FOLDER_REGULAR] = slot.map_or(NO_SLOT, |s| s as u8);
        self.edited = true;
    }

    /// The folder's two tag card slots, when both are set.
    pub fn tag_slots(&self, folder: usize) -> Option<[usize; 2]> {
        let at = Self::folder_offset(folder) + FOLDER_TAGS;
        let [a, b] = [self.data[at] as usize, self.data[at + 1] as usize];
        (a < FOLDER_SIZE && b < FOLDER_SIZE).then_some([a, b])
    }

    pub fn set_tag_slots(&mut self, folder: usize, slots: Option<[usize; 2]>) {
        let at = Self::folder_offset(folder) + FOLDER_TAGS;
        let [a, b] = slots.map_or([NO_SLOT; 2], |s| s.map(|s| s as u8));
        self.data[at] = a;
        self.data[at + 1] = b;
        self.edited = true;
    }

    /// Mega Man's Noise form (`NOISE_*`: 1 Libra ... 11 Rogue; 0 none).
    pub fn noise_form(&self) -> u8 {
        self.data[NOISE_FORM]
    }

    /// Whether the game uses the folders' tag cards: only in Gemini Noise.
    pub fn uses_tag_cards(&self) -> bool {
        self.noise_form() == NOISE_GEMINI
    }

    /// The White Card: a set number into the cart's table.
    pub fn white_card_set(&self) -> u8 {
        self.data[WHITE_CARD]
    }

    pub fn set_white_card_set(&mut self, set: u8) {
        self.data[WHITE_CARD] = set;
        self.edited = true;
    }

    /// The equipped Mega Weapon's item ID.
    pub fn mega_weapon(&self) -> u16 {
        u16_at(&self.data, MEGA_WEAPON)
    }

    /// Equip a Mega Weapon. The game falls back to Pointed Fangs when the
    /// equipped one isn't owned, so it is marked owned too.
    pub fn set_mega_weapon(&mut self, id: u16) {
        let Some(index) = id.checked_sub(FIRST_MEGA_WEAPON).filter(|i| (*i as usize) < NUM_MEGA_WEAPONS) else {
            return;
        };
        put_u16(&mut self.data, MEGA_WEAPON, id);
        self.data[MEGA_WEAPONS_OWNED + index as usize] = 1;
        self.edited = true;
    }

    pub fn mega_weapon_owned(&self, id: u16) -> bool {
        id.checked_sub(FIRST_MEGA_WEAPON)
            .filter(|i| (*i as usize) < NUM_MEGA_WEAPONS)
            .is_some_and(|i| self.data[MEGA_WEAPONS_OWNED + i as usize] != 0)
    }

    /// The 20 ability slots (0 empty).
    pub fn equipped_abilities(&self) -> [u16; NUM_ABILITY_SLOTS] {
        std::array::from_fn(|i| u16_at(&self.data, ABILITIES + i * 2))
    }

    /// Fill the ability slots with `abilities`, in order, the rest empty.
    /// An ability equipped that the owned list lacks is listed there once,
    /// with its check byte, so the game finds it owned.
    pub fn set_equipped_abilities(&mut self, abilities: &[u16]) {
        for i in 0..NUM_ABILITY_SLOTS {
            let id = abilities.get(i).copied().unwrap_or(0);
            put_u16(&mut self.data, ABILITIES + i * 2, id);
            if id != 0 && self.ability_count(id) == 0 {
                self.set_ability_count(id, 1);
            }
        }
        self.edited = true;
    }

    /// The Ability Wave's capacity (link power), recomputed by the game
    /// from the Brothers.
    pub fn ability_capacity(&self) -> u16 {
        u16_at(&self.data, LINK_POWER)
    }

    fn ability_entry(id: u16) -> Option<usize> {
        let index = id.checked_sub(FIRST_ABILITY)? as usize;
        (index < NUM_LISTED_ABILITIES).then_some(index)
    }

    /// How many of an ability the owned list holds.
    pub fn ability_count(&self, id: u16) -> u8 {
        Self::ability_entry(id).map_or(0, |i| self.data[ABILITY_LIST_ENTRIES + 2 * i])
    }

    /// Set an owned ability's count (0-9) with its check byte.
    pub fn set_ability_count(&mut self, id: u16, count: u8) {
        let Some(i) = Self::ability_entry(id) else {
            return;
        };
        let count = count.min(9);
        self.data[ABILITY_LIST_ENTRIES + 2 * i] = count;
        self.data[ABILITY_LIST_ENTRIES + 2 * i + 1] = ABILITY_LIST_KEYS[i] ^ count;
        self.edited = true;
    }

    /// The equipped Noise Cards' numbers (100 for an empty slot).
    pub fn noise_cards(&self) -> [u16; NUM_NOISE_SLOTS] {
        std::array::from_fn(|i| u16_at(&self.data, NOISE_CARDS + 2 * i))
    }

    pub fn set_noise_card(&mut self, slot: usize, number: u16) {
        if slot < NUM_NOISE_SLOTS && number <= NO_NOISE_CARD {
            put_u16(&mut self.data, NOISE_CARDS + 2 * slot, number);
            self.edited = true;
        }
    }

    /// The folder's name, decoded the way the RE notes give: a char
    /// is 0xff in the high byte and its code - 0x20 in the low byte, and
    /// the codes below 0x80 are ASCII.
    pub fn folder_name(&self, folder: usize) -> String {
        let name = FOLDERS + folder * FOLDER_STRIDE;
        (0..9)
            .map(|i| u16_at(&self.data, name + i * 2))
            .take_while(|c| *c != 0 && *c != 0xffff)
            .map(|c| match c >> 8 {
                0xff if (c & 0xff) + 0x20 < 0x80 => char::from((c & 0xff) as u8 + 0x20),
                _ => '?',
            })
            .collect()
    }

    pub fn folder_card(&self, folder: usize, slot: usize) -> u16 {
        u16_at(&self.data, FOLDERS + folder * FOLDER_STRIDE + FOLDER_CARDS + slot * 2)
    }

    pub fn set_folder_card(&mut self, folder: usize, slot: usize, card: u16) {
        put_u16(&mut self.data, FOLDERS + folder * FOLDER_STRIDE + FOLDER_CARDS + slot * 2, card);
        self.edited = true;
    }

    /// How many of a card the card list holds (0 for a card past it).
    pub fn card_count(&self, card: usize) -> usize {
        if card >= NUM_LISTED_CARDS {
            return 0;
        }
        self.data[CARD_LIST_ENTRIES + card * 4] as usize
    }

    /// Whether an entry's check byte matches its count. The game clears
    /// the list's clean flag when it finds one that doesn't.
    pub fn card_count_valid(&self, card: usize) -> bool {
        card >= NUM_LISTED_CARDS
            || self.data[CARD_LIST_ENTRIES + card * 4 + 1] == CARD_LIST_KEYS[card] ^ self.data[CARD_LIST_ENTRIES + card * 4]
    }

    /// Whether the game still counts the card list as untampered.
    pub fn card_list_clean(&self) -> bool {
        u16_at(&self.data, CARD_LIST_CLEAN) == CARD_LIST_CLEAN_VALUE
    }

    /// Set a card's count, capped at what the game keeps, with its check
    /// byte. A card got for the first time takes the next place in the
    /// order the game files new cards in.
    pub fn set_card_count(&mut self, card: usize, count: usize) {
        if card >= NUM_LISTED_CARDS {
            return;
        }
        let count = count.min(MAX_CARD_COUNT) as u8;
        let entry = CARD_LIST_ENTRIES + card * 4;
        if count > 0 && self.data[entry] == 0 && u16_at(&self.data, entry + 2) == 0 {
            let order = u16_at(&self.data, CARD_LIST);
            put_u16(&mut self.data, entry + 2, order);
            put_u16(&mut self.data, CARD_LIST, order.wrapping_sub(1));
        }
        self.data[entry] = count;
        self.data[entry + 1] = CARD_LIST_KEYS[card] ^ count;
        self.edited = true;
    }

    /// Whether the game would take the card list or the owned abilities
    /// for tampered: a clean flag is down, or an entry's check byte
    /// doesn't match its count (which the game catches, and then lowers
    /// the flag).
    pub fn card_list_tampered(&self) -> bool {
        !self.card_list_clean()
            || (0..NUM_LISTED_CARDS).any(|card| !self.card_count_valid(card))
            || u16_at(&self.data, ABILITY_LIST_CLEAN) != ABILITY_LIST_CLEAN_VALUE
            || (0..NUM_LISTED_ABILITIES).any(|i| {
                self.data[ABILITY_LIST_ENTRIES + 2 * i + 1] != ABILITY_LIST_KEYS[i] ^ self.data[ABILITY_LIST_ENTRIES + 2 * i]
            })
    }

    /// The two signed lists: (clean flag, its value when clean, first
    /// entry, entry stride, keys).
    fn signed_lists() -> [(usize, u16, usize, usize, &'static [u8]); 2] {
        [
            (CARD_LIST_CLEAN, CARD_LIST_CLEAN_VALUE, CARD_LIST_ENTRIES, 4, &CARD_LIST_KEYS),
            (ABILITY_LIST_CLEAN, ABILITY_LIST_CLEAN_VALUE, ABILITY_LIST_ENTRIES, 2, &ABILITY_LIST_KEYS),
        ]
    }

    /// Whether [`Save::set_card_list_fixed`] has cleaned the list and can
    /// put it back.
    pub fn card_list_fix_undoable(&self) -> bool {
        self.card_list_before_fix.is_some()
    }

    /// Clean the anti-cheat state of the card list and the owned
    /// abilities, or put back what cleaning overwrote. Cleaning re-signs
    /// every entry for the count it holds and raises the clean flags, the
    /// way the lists read in a game that never saw a cheat. Putting them
    /// back restores the old check bytes of the entries whose count hasn't
    /// changed since (one that has keeps its valid byte) and the old
    /// flags.
    pub fn set_card_list_fixed(&mut self, fixed: bool) {
        if fixed {
            if !self.card_list_tampered() {
                return;
            }
            let before = Self::signed_lists().map(|(flag, clean, entries, stride, keys)| {
                let old = (0..keys.len())
                    .map(|i| (self.data[entries + stride * i], self.data[entries + stride * i + 1]))
                    .collect();
                let old_flag = u16_at(&self.data, flag);
                for (i, key) in keys.iter().enumerate() {
                    let at = entries + stride * i;
                    self.data[at + 1] = key ^ self.data[at];
                }
                put_u16(&mut self.data, flag, clean);
                (old_flag, old)
            });
            self.card_list_before_fix = Some(before);
        } else {
            let Some(before) = self.card_list_before_fix.take() else {
                return;
            };
            for ((flag, _, entries, stride, _), (old_flag, old)) in Self::signed_lists().into_iter().zip(before) {
                for (i, (count, check)) in old.into_iter().enumerate() {
                    let at = entries + stride * i;
                    if self.data[at] == count {
                        self.data[at + 1] = check;
                    }
                }
                put_u16(&mut self.data, flag, old_flag);
            }
        }
        self.edited = true;
    }
}

impl save::Save for Save {
    fn to_sram_dump(&self) -> Vec<u8> {
        if !self.edited {
            return self.flash.clone();
        }
        let mut flash = self.flash.clone();
        if let Some(region) = Region::read(&flash, FILE_REGIONS[self.file]) {
            write_bank(&mut flash, &region, &self.data);
        }
        flash
    }

    fn as_raw_wram(&self) -> std::borrow::Cow<'_, [u8]> {
        std::borrow::Cow::Borrowed(&self.data)
    }

    /// The checks are written with the file, on the way out.
    fn rebuild_checksum(&mut self) {}

    fn view_chips(&self) -> Option<Box<dyn save::ChipsView + '_>> {
        Some(Box::new(ChipsView { save: self }))
    }

    fn view_chips_mut(&mut self) -> Option<Box<dyn save::ChipsViewMut + '_>> {
        Some(Box::new(ChipsView { save: self }))
    }

    /// Mega Man, for his max HP and the folder rules the shared editor
    /// checks folders against.
    fn view_navi(&self) -> Option<Box<dyn save::NaviView + '_>> {
        Some(Box::new(NaviView { save: self }))
    }
}

struct NaviView<'a> {
    save: &'a Save,
}

impl save::NaviView for NaviView<'_> {
    fn navi(&self) -> usize {
        0
    }

    fn max_hp(&self, _assets: &dyn tango_gamesupport_common_dataview::rom::Assets) -> u16 {
        self.save.max_hp()
    }

    /// The game's folder rules (RE notes `docs/save.md`, `Folder_CheckSlot`):
    /// five copies of a Standard card, one of each Mega and Giga card, five
    /// Megas and one Giga, plus one apiece per MegaClass+1 / GigaClass+1
    /// equipped. Items can raise the Mega and Giga counts too in the game;
    /// which ones isn't mapped. An uneditable folder isn't checked.
    fn folder_limits(&self, _assets: &dyn tango_gamesupport_common_dataview::rom::Assets) -> save::FolderLimits {
        if !self.save.folder_checked(self.save.viewed_folder()) {
            return save::FolderLimits::default();
        }
        save::FolderLimits {
            mega_limit: Some(5 + self.save.abilities_among(&MEGA_CLASS_ABILITIES)),
            giga_limit: Some(1 + self.save.abilities_among(&GIGA_CLASS_ABILITIES)),
            // The default and tag cards must be Standard cards. The cart
            // gives Mega and Giga cards a stand-in MB of 1 for this, so a
            // budget of 0 keeps them out (see rom::Chip::mb).
            reg_memory: Some(0),
            tag_memory: Some(0),
            max_copies: |card| match card.class() {
                tango_gamesupport_common_dataview::rom::ChipClass::Mega
                | tango_gamesupport_common_dataview::rom::ChipClass::Giga => 1,
                _ => 5,
            },
            ..Default::default()
        }
    }
}

struct ChipsView<S> {
    save: S,
}

impl<S: std::ops::Deref<Target = Save>> save::ChipsView for ChipsView<S> {
    fn num_folders(&self) -> usize {
        NUM_FOLDERS
    }

    fn folder_size(&self) -> usize {
        FOLDER_SIZE
    }

    /// The folder the editor is looking at ([`Save::viewed_folder`]): the
    /// equipped one unless another was picked, so a freshly read save
    /// (a match's, a replay's) always answers the equipped one.
    fn equipped_folder_index(&self) -> usize {
        self.save.viewed_folder()
    }

    /// Every folder has a default card slot.
    fn regular_chip_index(&self, folder_index: usize) -> Option<Option<usize>> {
        (folder_index < NUM_FOLDERS).then(|| self.save.regular_slot(folder_index))
    }

    /// The tag pair, only in Gemini Noise: the one form whose battles use
    /// it.
    fn tag_chip_indexes(&self, folder_index: usize) -> Option<Option<[usize; 2]>> {
        (folder_index < NUM_FOLDERS && self.save.uses_tag_cards()).then(|| self.save.tag_slots(folder_index))
    }

    fn chip(&self, folder_index: usize, chip_index: usize) -> Option<save::Chip> {
        if folder_index >= NUM_FOLDERS || chip_index >= FOLDER_SIZE {
            return None;
        }
        match self.save.folder_card(folder_index, chip_index) {
            0 | 0xffff => None,
            id => Some(save::Chip {
                id: id as usize,
                // Star Force cards have no codes.
                code: save::ChipCode::Star,
            }),
        }
    }

    fn pack_count(&self, id: usize, variant: usize) -> Option<usize> {
        (variant == 0 && id < NUM_LISTED_CARDS).then(|| self.save.card_count(id))
    }
}

impl<S: std::ops::DerefMut<Target = Save>> save::ChipsViewMut for ChipsView<S> {
    fn set_equipped_folder(&mut self, folder_index: usize) -> bool {
        if folder_index >= NUM_FOLDERS {
            return false;
        }
        self.save.set_equipped_folder(folder_index);
        true
    }

    fn set_chip(&mut self, folder_index: usize, chip_index: usize, chip: save::Chip) -> bool {
        if folder_index >= NUM_FOLDERS || chip_index >= FOLDER_SIZE || chip.id > u16::MAX as usize {
            return false;
        }
        self.save.set_folder_card(folder_index, chip_index, chip.id as u16);
        true
    }

    fn set_regular_chip_index(&mut self, folder_index: usize, chip_index: Option<usize>) -> bool {
        if folder_index >= NUM_FOLDERS || chip_index.is_some_and(|s| s >= FOLDER_SIZE) {
            return false;
        }
        self.save.set_regular_slot(folder_index, chip_index);
        true
    }

    fn set_tag_chip_indexes(&mut self, folder_index: usize, chip_indexes: Option<[usize; 2]>) -> bool {
        if folder_index >= NUM_FOLDERS
            || !self.save.uses_tag_cards()
            || chip_indexes.is_some_and(|s| s.iter().any(|&s| s >= FOLDER_SIZE))
        {
            return false;
        }
        self.save.set_tag_slots(folder_index, chip_indexes);
        true
    }

    fn set_pack_count(&mut self, id: usize, variant: usize, count: usize) -> bool {
        if variant != 0 || id >= NUM_LISTED_CARDS {
            return false;
        }
        self.save.set_card_count(id, count);
        true
    }

    /// Nothing to do: a count changed through [`Save::set_card_count`]
    /// gets its check byte with it. Cleaning up a list an earlier cheat
    /// left tampered is its own edit ([`Save::set_card_list_fixed`]), not
    /// a side effect of editing a folder.
    fn rebuild_anticheat(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use tango_gamesupport_common_dataview::save::Save as _;

    /// Every dump in `SF3_SAVE_DIR` decodes, and one edit round-trips
    /// through each. With `SF3_EDIT_OUT` set, the first dump's edit is
    /// written there to try in the game.
    #[test]
    #[ignore = "needs SF3_SAVE_DIR"]
    fn real_dumps() {
        let dir = std::env::var("SF3_SAVE_DIR").unwrap();
        let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        paths.sort();
        for (i, path) in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "sav")).enumerate() {
            let dump = std::fs::read(path).unwrap();
            let mut save = Save::new(&dump).unwrap();
            assert_eq!(save.to_sram_dump(), dump, "{path:?}: untouched goes back as it came");
            eprintln!(
                "{:?}: {:?}, zenny {}, folders {:?}, card list clean {}",
                path.file_name().unwrap(),
                save.version(),
                save.zenny(),
                (0..NUM_FOLDERS).map(|f| save.folder_name(f)).collect::<Vec<_>>(),
                save.card_list_clean()
            );
            save.set_zenny(123456);
            save.set_folder_card(0, 0, 0x001);
            save.set_card_count(0x001, 7);
            save.set_mega_weapon(0x1809);
            save.set_white_card_set(1);
            save.set_noise_card(0, 0);
            let mut abilities: Vec<u16> = save.equipped_abilities().into_iter().filter(|&a| a != 0).collect();
            abilities.push(0x3800);
            save.set_equipped_abilities(&abilities);
            save.set_regular_slot(0, Some(3));
            let out = save.to_sram_dump();
            let back = Save::new(&out).unwrap();
            assert_eq!(back.data(), save.data());
            if i == 0 {
                if let Ok(to) = std::env::var("SF3_EDIT_OUT") {
                    std::fs::write(to, &out).unwrap();
                }
            }
        }
    }

    #[test]
    fn fixing_the_card_list_cleans_it_and_unfixing_restores_it() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST, 0xffff);
        // A cheat's work: counts of 99 with the check bytes left at the key.
        for card in 0..NUM_LISTED_CARDS {
            data[CARD_LIST_ENTRIES + card * 4] = 99;
            data[CARD_LIST_ENTRIES + card * 4 + 1] = CARD_LIST_KEYS[card];
        }
        let mut save = Save::new(&flash_with(&data)).unwrap();
        let before = save.data().to_vec();
        assert!(save.card_list_tampered());

        save.set_card_list_fixed(true);
        assert!(!save.card_list_tampered());
        assert!(save.card_list_fix_undoable());
        save.set_card_count(5, 3);

        save.set_card_list_fixed(false);
        assert!(save.card_list_tampered());
        let mut expected = before.clone();
        expected[CARD_LIST_ENTRIES + 5 * 4] = 3;
        expected[CARD_LIST_ENTRIES + 5 * 4 + 1] = CARD_LIST_KEYS[5] ^ 3;
        assert_eq!(save.data(), &expected[..], "all but the edited entry as before");
    }

    #[test]
    fn folder_limits_follow_the_class_abilities_and_the_uneditable_flag() {
        use tango_gamesupport_common_dataview::save::NaviView as _;
        struct NoAssets;
        impl tango_gamesupport_common_dataview::rom::Assets for NoAssets {}

        let mut data = vec![0u8; DATA_SIZE];
        data[EQUIPPED_FOLDER] = 2;
        put_u16(&mut data, ABILITIES, 0x38ae); // MegaClass+1
        put_u16(&mut data, ABILITIES + 2, 0x386f); // MegaClass+1, another cost
        put_u16(&mut data, ABILITIES + 4, 0x38c5); // GigaClass+1
        let save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.equipped_folder(), 2);
        let limits = save.view_navi().unwrap().folder_limits(&NoAssets);
        assert_eq!((limits.mega_limit, limits.giga_limit), (Some(7), Some(2)));

        put_u16(&mut data, FOLDER_ENTRIES + 2 * 4 + 2, 1);
        let save = Save::new(&flash_with(&data)).unwrap();
        let limits = save.view_navi().unwrap().folder_limits(&NoAssets);
        assert_eq!((limits.mega_limit, limits.giga_limit), (None, None), "uneditable: unchecked");
    }

    #[test]
    fn the_new_fields_read_and_write_back() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST_CLEAN, CARD_LIST_CLEAN_VALUE);
        put_u16(&mut data, ABILITY_LIST_CLEAN, ABILITY_LIST_CLEAN_VALUE);
        for i in 0..NUM_LISTED_CARDS {
            data[CARD_LIST_ENTRIES + 4 * i + 1] = CARD_LIST_KEYS[i];
        }
        for i in 0..NUM_LISTED_ABILITIES {
            data[ABILITY_LIST_ENTRIES + 2 * i + 1] = ABILITY_LIST_KEYS[i];
        }
        data[NOISE_FORM] = NOISE_GEMINI;
        let flash = flash_with(&data);
        let mut save = Save::new(&flash).unwrap();
        assert!(!save.card_list_tampered());

        // Looking at another folder isn't an edit.
        save.set_viewed_folder(2);
        assert_eq!(save.viewed_folder(), 2);
        assert_eq!(save.to_sram_dump(), flash);

        save.set_zenny(1_234_567);
        assert_eq!(save.zenny(), MAX_ZENNY, "capped");
        assert_eq!(u32_at(save.data(), ZENNY_CHECK), MAX_ZENNY ^ ZENNY_KEY);
        save.set_regular_slot(2, Some(7));
        save.set_tag_slots(2, Some([3, 9]));
        save.set_white_card_set(0x3a);
        save.set_mega_weapon(0x1812);
        save.set_equipped_abilities(&[0x38c6, 0x386f]);
        save.set_noise_card(4, 0x43);

        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.regular_slot(2), Some(7));
        assert_eq!(back.tag_slots(2), Some([3, 9]));
        assert_eq!(back.white_card_set(), 0x3a);
        assert_eq!(back.mega_weapon(), 0x1812);
        assert!(back.mega_weapon_owned(0x1812), "equipping marks it owned");
        assert_eq!(&back.equipped_abilities()[..3], &[0x38c6, 0x386f, 0]);
        assert_eq!(back.ability_count(0x38c6), 1, "equipping lists it owned");
        assert!(!back.card_list_tampered(), "with its check byte");
        assert_eq!(back.noise_cards(), [0, 0, 0, 0, 0x43]);
    }

    #[test]
    fn rejects_other_dumps() {
        let mut dump = vec![0u8; SIZE];
        dump[0] = b'x';
        assert!(Save::new(&dump).is_err());
        assert!(Save::new(&vec![0u8; SIZE + 1]).is_err());
    }

    #[test]
    fn lz77_round_trips() {
        let mut data = Vec::new();
        for i in 0..5000u32 {
            data.extend_from_slice(&(i % 37).to_le_bytes());
            data.push((i * 7 % 251) as u8);
        }
        let packed = lz77(&data);
        assert!(packed.len() < data.len());
        assert_eq!(
            tango_gamesupport_common_dataview::rom::unlz77(&mut &packed[..]).unwrap(),
            data
        );
    }

    /// A blank flash with one file region holding `data`, written the way
    /// the game writes it.
    fn flash_with(data: &[u8]) -> Vec<u8> {
        let mut flash = vec![0xffu8; SIZE];
        for (start, length, stride, first) in [(0x0, 0xef00, 0x7700, 0x100), (0xf500, 0xef00, 0x7700, 0xf600)] {
            let header = &mut flash[start..start + HEADER_SIZE];
            header.fill(0);
            header[..TAG_RED_JOKER.len()].copy_from_slice(TAG_RED_JOKER);
            put_u32(header, 0x10, start as u32);
            put_u32(header, 0x14, length);
            put_u32(header, 0x18, 2);
            put_u32(header, 0x1c, stride);
            put_u32(header, 0x20, first);
            let check = crc32fast::hash(&header[..0x2c]);
            put_u32(header, 0x28, check);
            let region = Region::read(&flash, start).unwrap();
            write_bank(&mut flash, &region, data);
        }
        flash
    }

    #[test]
    fn an_edit_goes_to_the_other_bank_and_reads_back() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST, 0xffff);
        put_u16(&mut data, CARD_LIST_CLEAN, CARD_LIST_CLEAN_VALUE);
        let flash = flash_with(&data);
        let mut save = Save::new(&flash).unwrap();
        assert_eq!(save.to_sram_dump(), flash, "an untouched save goes back as it came");

        save.set_zenny(123456);
        save.set_card_count(1, 3);
        save.set_folder_card(2, 29, 0x1ab);
        let out = save.to_sram_dump();
        let region = Region::read(&out, 0).unwrap();
        let (offset, bank) = current_bank(&out, &region).unwrap();
        assert_eq!(offset, region.bank(1), "written to the bank after the current one");
        assert_eq!(bank.counter, 1);

        let back = Save::new(&out).unwrap();
        assert_eq!(back.zenny(), 123456);
        assert_eq!(back.card_count(1), 3);
        assert!(back.card_count_valid(1));
        assert_eq!(u16_at(&back.data, CARD_LIST_ENTRIES + 4 + 2), 0xffff, "first got: takes the order counter");
        assert_eq!(u16_at(&back.data, CARD_LIST), 0xfffe);
        assert_eq!(back.folder_card(2, 29), 0x1ab);
    }
}
