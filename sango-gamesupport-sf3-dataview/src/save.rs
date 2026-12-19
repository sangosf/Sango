//! A Star Force 3 cartridge save.
//!
//! The cart carries a 2 Mbit flash (0x40000 bytes) holding the game's
//! two files, DATA01 and DATA02. Each file is a region: a 0x100-byte
//! header, then two banks the game writes in turn, so a save that dies
//! halfway leaves the other bank whole. A bank is a 0x100-byte header and
//! the file's data, Nintendo LZ77 (type 0x10) when it is shorter that
//! way. Every header and every bank's data carries a CRC32. Next to each
//! file sits a small region of the same shape holding 0x50 raw bytes:
//! RAM `0x02100264` (RJ US), right after `gSaveData`, with the play time
//! at +0x44 ([`Save::play_time`]); the rest rides along untouched.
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

use sango_gamesupport_common_dataview::save::{self, Error};

use crate::rom;

/// The flash's size, which is what a raw dump of it is.
pub const SIZE: usize = 0x40000;

/// The build tag each version writes at the head of every region.
pub const TAG_RED_JOKER: &[u8] = b"rr3_r080711";
pub const TAG_BLACK_ACE: &[u8] = b"rr3_b080711";

/// A decoded file's size.
pub const DATA_SIZE: usize = 0x7564;

/// Where each file's region header sits: DATA01, DATA02.
const FILE_REGIONS: [usize; 2] = [0x0, 0xf500];

/// Where each file's small region header sits: DATA01, DATA02. Its 0x50
/// bytes are RJ US `0x02100264`, the struct after `gSaveData`.
const SMALL_REGIONS: [usize; 2] = [0xef00, 0x1e400];
const SMALL_SIZE: usize = 0x50;

/// The play time in the small region: a u32 count of 1/60 s ticks
/// (RJ US `0x021002a8`, +1 per frame). The tick (ITCM `func_01ff8000`)
/// stops it at [`MAX_PLAY_TIME`], 999:59:59.99. The menu's status page
/// (ov003 `func_ov003_0212cfb4`) reads it through `func_02009170`, which
/// splits it into hours (216000 ticks), minutes (3600), seconds (60), and
/// shows only hours and minutes; anything past the cap reads 999:59.
const PLAY_TIME: usize = 0x44;
pub const PLAY_TIME_TICKS_PER_SECOND: u32 = 60;
pub const MAX_PLAY_TIME: u32 = 0xcdfe5ff;

/// The online match poweroff flag in the small region (RJ US
/// `0x021002a5`). An online Wi-Fi battle sets it to 1 and saves the small
/// region as it starts (ov111 `func_ov111_02166a88`, only when the
/// battle setup's mode byte is 1), then clears it and saves again after
/// the battle (ov115 `func_ov115_02166148`). Still set at boot means the
/// console was turned off mid-match: the title screen (ov107
/// `func_ov107_02166e54`) shows the disconnect warning (ov136), which
/// clears it and adds to [`NULL_MATCHES`].
const ONLINE_POWEROFF: usize = 0x41;
/// Mega Man's null match count in the small region (RJ US `0x021002ac`,
/// a u8): one per disconnect warning (ov136 `func_ov136_021660b4`, which
/// picks the warning by it: 0, 1, 2, then 3 and more), stopping at
/// [`MAX_NULL_MATCHES`]. The stats refresh (`func_0202cb08`) copies it
/// into Mega Man's profile +0x5e, the "NulMtch" his profile page shows.
const NULL_MATCHES: usize = 0x48;
pub const MAX_NULL_MATCHES: u16 = 99;

/// The title screen's 8 marks, each lit by its game flags: all of them
/// when there are several, the version's own for the one the versions
/// split (Black Ace 0x18c5, Red Joker 0x18c6, checked on the 12 dumps).
/// The title screen (ov012, RJ US `0x0212e3e0` on) draws them, and
/// `func_02009574` counts them the same way. Which mark is which: the
/// sprite each one shows (`title_local.bin` entry 3, animations 0-5 and
/// 7: S, M, G, SS, AJ, Σ, Rogue; the version emblem is `title.bin` entry
/// 17), and The Rockman EXE Zone's list.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MainMenuStar {
    /// The Black Ace / Red Joker emblem: the story's final boss beaten.
    Emblem,
    /// S COMP: Standard Class cards complete in the Library.
    StandardComplete,
    /// M COMP: Mega Class cards complete in the Library.
    MegaComplete,
    /// G COMP: Giga Class cards complete in the Library.
    GigaComplete,
    /// SS: Sirius beaten in the Black Hole Server.
    Sirius,
    /// AJ: AcidAceBB (Black Ace) or DreadJokerRR (Red Joker) beaten.
    AceJoker,
    /// Σ: MoonDestroyerΣ, ApolloFlameΣ and SiriusΣ beaten.
    Sigma,
    /// Rogue: RogueZZ beaten.
    Rogue,
}

/// The marks as the title screen places them, left to right: the top
/// row (gold) M, S, the emblem, G, SS; the bottom row (silver) AJ, Σ,
/// Rogue.
pub const MAIN_MENU_STARS: [MainMenuStar; 8] = [
    MainMenuStar::MegaComplete,
    MainMenuStar::StandardComplete,
    MainMenuStar::Emblem,
    MainMenuStar::GigaComplete,
    MainMenuStar::Sirius,
    MainMenuStar::AceJoker,
    MainMenuStar::Sigma,
    MainMenuStar::Rogue,
];

impl MainMenuStar {
    /// The flags that light it, for `version`.
    pub fn flags(self, version: Version) -> &'static [usize] {
        match self {
            MainMenuStar::Emblem => &[0x89f],
            MainMenuStar::StandardComplete => &[0x15c0],
            MainMenuStar::MegaComplete => &[0x15c1],
            MainMenuStar::GigaComplete => &[0x15c2],
            MainMenuStar::Sirius => &[0x1888],
            MainMenuStar::AceJoker => match version {
                Version::BlackAce => &[0x18c5],
                Version::RedJoker => &[0x18c6],
            },
            MainMenuStar::Sigma => &[0x18cb, 0x18cf, 0x18c8],
            MainMenuStar::Rogue => &[0x18ca],
        }
    }

    /// On the bottom row (silver)?
    pub fn bottom_row(self) -> bool {
        matches!(self, MainMenuStar::AceJoker | MainMenuStar::Sigma | MainMenuStar::Rogue)
    }
}

const BANK_MAGIC: u32 = u32::from_le_bytes(*b"BANK");
const HEADER_SIZE: usize = 0x100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Version {
    RedJoker,
    BlackAce,
}

impl Version {
    /// The version byte the game writes for it, in profiles and cards.
    pub fn byte(self) -> u8 {
        (self == Version::RedJoker) as u8
    }
}

fn u32_at(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

fn u16_at(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(buf[offset..offset + 2].try_into().unwrap())
}

/// `N` u16s from `offset` on, as `buf` holds them.
fn u16s_at<const N: usize>(buf: &[u8], offset: usize) -> [u16; N] {
    std::array::from_fn(|i| u16_at(buf, offset + i * 2))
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
    let data = sango_gamesupport_common_dataview::rom::unlz77(&mut &stored[..]).ok()?;
    (data.len() == bank.decoded).then_some(data)
}

/// The region header at `offset`, made from the matching header at
/// `from` (the other file's) when the flash there is blank: same fields,
/// moved to `offset`, its CRC32 redone. Its banks are left as they are.
fn region_or_copy(flash: &mut [u8], offset: usize, from: usize) -> Option<Region> {
    if let Some(region) = Region::read(flash, offset) {
        return Some(region);
    }
    let source = Region::read(flash, from)?;
    let mut header = flash[from..from + HEADER_SIZE].to_vec();
    put_u32(&mut header, 0x10, offset as u32);
    put_u32(&mut header, 0x20, (source.first - from + offset) as u32);
    put_u32(&mut header, 0x28, 0);
    let check = crc32fast::hash(&header[..0x2c]);
    put_u32(&mut header, 0x28, check);
    flash[offset..offset + HEADER_SIZE].copy_from_slice(&header);
    Region::read(flash, offset)
}

/// How far each file's regions reach: the file's own (header and two
/// 0x7700 banks) and its small one (header and two 0x200 banks).
const FILE_REGION_LEN: usize = 0xef00;
const SMALL_REGION_LEN: usize = 0x600;

/// The flash with `file` erased: both its regions' banks back to 0xff,
/// the way a cart that never saved there reads. A region header that
/// reads is kept, so the dump still carries its build tag (its version)
/// even with every file erased. The title screen then offers only NEW
/// GAME on that row, and the other file still loads (checked in melonDS
/// on RJ US: either file erased, with or without its headers, and both
/// erased with headers kept).
pub fn erase_file(flash: &[u8], file: usize) -> Vec<u8> {
    let mut flash = flash.to_vec();
    for (region, len) in [
        (FILE_REGIONS[file], FILE_REGION_LEN),
        (SMALL_REGIONS[file], SMALL_REGION_LEN),
    ] {
        let start = if Region::read(&flash, region).is_some() {
            region + HEADER_SIZE
        } else {
            region
        };
        flash[start..region + len].fill(0xff);
    }
    flash
}

/// The Gigas only one version holds, as (Black Ace, Red Joker) pairs:
/// each version's Giga library numbers 1-5 (RE notes
/// `build/<version>/card_order.tsv`). WingBlade / DreadLazer,
/// DrknssHole / DestrMissl, MilliKick / BusterMax, BrkTmeBmb / OxTackle
/// (both Fire), MuBarrier / MirrorsEdg.
pub const VERSION_GIGAS: [(u16, u16); 5] = [(0x0c4, 0x0c9), (0x0c5, 0x0ca), (0x0c6, 0x0cb), (0x0c7, 0x0cc), (0x0c8, 0x0cd)];

/// The game flags a card has (RE notes `docs/save.md`): 0xa80 + ID the
/// Library's "seen" mark, and 0x1080 + ID and 0x1a00 + ID.
const CARD_FLAGS: [usize; 3] = [0xa80, 0x1080, 0x1a00];

/// The title screen star each version lights for its own final boss
/// (Black Ace's, Red Joker's; see [`MainMenuStar`]).
const VERSION_STAR_FLAGS: (usize, usize) = (0x18c5, 0x18c6);

/// The dump made into the other version's (`to`): every file that reads
/// gets [`Save::convert_version`], then every region header the other
/// build tag (its CRC32 redone). None when it is `to`'s already.
/// `keep_gigas`: the version-only Gigas stay as they are (the running
/// package lets either version's be used).
pub fn convert_version(flash: &[u8], to: Version, keep_gigas: bool) -> Option<Vec<u8>> {
    let save = Save::new(flash).ok()?;
    if save.version == to {
        return None;
    }
    let mut out = save.flash.clone();
    for file in 0..FILE_REGIONS.len() {
        let Ok(mut save) = Save::open(&out, file) else {
            continue;
        };
        save.convert_version(to, keep_gigas);
        out = save::Save::to_sram_dump(&save);
    }
    let tag = match to {
        Version::RedJoker => TAG_RED_JOKER,
        Version::BlackAce => TAG_BLACK_ACE,
    };
    for &region in FILE_REGIONS.iter().chain(SMALL_REGIONS.iter()) {
        if Region::read(&out, region).is_none() {
            continue;
        }
        let header = &mut out[region..region + HEADER_SIZE];
        header[..tag.len()].copy_from_slice(tag);
        put_u32(header, 0x28, 0);
        let check = crc32fast::hash(&header[..0x2c]);
        put_u32(header, 0x28, check);
    }
    Some(out)
}

/// `dst` with its file `dst_file` replaced by `src`'s file `file`: the
/// data and the small region, written as the game writes a save (into
/// the bank after the current one). An erased `dst_file` gets its region
/// headers back from `dst`'s other file. None when `file` doesn't read.
pub fn copy_file(src: &[u8], file: usize, dst: &[u8], dst_file: usize) -> Option<Vec<u8>> {
    if file >= FILE_REGIONS.len() || dst_file >= FILE_REGIONS.len() {
        return None;
    }
    let (data, small) = read_file(src, file)?;
    let mut flash = dst.to_vec();
    let other = 1 - dst_file;
    let region = region_or_copy(&mut flash, FILE_REGIONS[dst_file], FILE_REGIONS[other])?;
    write_bank(&mut flash, &region, &data, true);
    if let Some(small) = small {
        if let Some(region) = region_or_copy(&mut flash, SMALL_REGIONS[dst_file], SMALL_REGIONS[other]) {
            write_bank(&mut flash, &region, &small, false);
        }
    }
    Some(flash)
}

/// Write `data` the way the game does: into the bank after the current
/// one, with the counter one past it. A crash between the two writes
/// would leave the old bank current, which is the point of having two.
fn write_bank(flash: &mut [u8], region: &Region, data: &[u8], compress: bool) {
    let (index, counter) = match current_bank(flash, region) {
        Some((offset, bank)) => (((offset - region.first) / region.stride + 1) % region.banks, bank.counter + 1),
        // An erased region's first bank. The game passes over a bank
        // whose counter is 0 (melonDS, RJ US: an erased DATA01 written
        // with counter 0 offers only NEW GAME, with 1 it continues).
        None => (0, 1),
    };
    let compressed = if compress { lz77(data) } else { data.to_vec() };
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

/// The in-store distribution cards, Crimson Meteor and Acid Arrest, and
/// what the game stores when it gives one (RE notes
/// `docs/card_text.md`, `CardOwnerKey_Compute`, RJ US `0x0202af10`): an
/// owner key from Mega Man's player ID, a u32 per card, and game flag
/// 0x339. Without a matching key the game shows the card as "????",
/// with no art, and battle turns it into card 0.
const OWNED_CARDS: [(usize, u16); 2] = [(0x0ce, 0xcc2c), (0x0cf, 0xb801)];
const OWNER_KEYS: usize = 0x3d1c;
/// Mega Man's own player ID: profile +0x454, 12 bytes.
const PLAYER_ID: usize = PROFILES + 0x454;
const PLAYER_ID_SIZE: usize = 12;
/// A profile's player ID, the same place in every profile.
const PROFILE_PLAYER_ID: usize = 0x454;
/// The profile fields a Brother paste leaves as the target has them,
/// (offset, length): the Brothers tab edits each in a section of its own
/// (owner, 2026-12-04): Purpose effect, boss times, White Card set and
/// the Brother folder.
const PASTE_KEEPS: [(usize, usize); 4] = [
    (PROFILE_PURPOSE, 1),
    (PROFILE_BOSS_TIMES, 4 * NUM_BOSS_TIMES),
    (PROFILE_WHITE_CARD, 1),
    (PROFILE_FOLDER, 2 * FOLDER_SIZE),
];
/// What [`Save::copy_brother`] puts before the profile: the slot's kind,
/// what it holds (u16) and whether it was Mega Man's.
const COPY_HEADER: usize = 4;
/// The most Brother slots that can hold a BCD Access Port server at once.
pub const MAX_SERVER_SLOTS: usize = 3;
/// Won battles: the total (u16 +0x14), then one counter per Noise form
/// (u16 +0x16 + 2 * form, forms 0-11), each stopping at 9999.
const TOTAL_WINS: usize = 0x14;
const NOISE_FORM_WINS: usize = 0x16;
pub const NUM_NOISE_FORM_COUNTERS: usize = 12;
pub const MAX_NOISE_FORM_WINS: u16 = 9999;
/// A card's Library "seen" flag is this + its ID; any card got sets
/// [`FLAG_CARD_OBTAINED`] too.
const FLAG_CARD_SEEN: usize = 0xa80;
const FLAG_CARD_OBTAINED: usize = 0x323;
/// The game's flags: flag n is bit n & 15 of the u16 n >> 4.
const FLAGS: usize = 0x3d4c;
const FLAG_DISTRIBUTION_CARD: usize = 0x339;
pub const NUM_LISTED_CARDS: usize = 0x18f;
/// The most of one card the game keeps.
pub const MAX_CARD_COUNT: usize = 99;

/// Each entry's check byte is its count XORed with its card's key
/// ([`rom::CheckKeys`], read from a cart).
fn card_key(card: usize) -> Option<u8> {
    rom::check_keys().map(|k| k.cards[card])
}

/// Where a card's 4-byte card list entry starts: the count, then (+1) the
/// check byte, then (+2) the u16 order it was first got in.
const fn card_entry(card: usize) -> usize {
    CARD_LIST_ENTRIES + card * 4
}

/// The folders: four entries (u16 0x3000 + folder number, u16
/// uneditable flag), then the four folders, 0x52 bytes each: a 9-char
/// name, then 30 card IDs.
const FOLDERS: usize = 0xb34;
const FOLDER_STRIDE: usize = 0x52;
/// A folder name's 9 chars: up to 8, then a 0. The game leaves what a
/// longer name had after the 0.
const FOLDER_NAME_CHARS: usize = 9;
const FOLDER_NAME_LEN: usize = 8;
const FOLDER_CARDS: usize = 0x12;
/// A folder's two tag cards (+0x4e) and its default card (+0x50): slot
/// numbers 0-29, 0xff none (RE notes `docs/save.md`).
const FOLDER_TAGS: usize = 0x4e;
const FOLDER_DEFAULT: usize = 0x50;
const NO_SLOT: u8 = 0xff;
pub const NUM_FOLDERS: usize = 4;
/// The folders that can hold a Transformation Archive: all four. The
/// game's Folder screen only adds one to Folders 1-3
/// (`func_0202c958`), but the load (`func_0202a2d0`) reloads an archive on
/// any folder, Folder 4 (XtraFldr) too, and battle uses it there.
pub const NUM_ARCHIVE_FOLDERS: usize = 4;
/// The Brothers' folders follow the save's own in the folder numbering:
/// profile +0x604, 30 card IDs copied from the sender's equipped folder,
/// with no name, default card or tag cards.
pub const FIRST_BROTHER_FOLDER: usize = NUM_FOLDERS;
pub const NUM_BROTHER_FOLDERS: usize = 6;
const ALL_FOLDERS: usize = FIRST_BROTHER_FOLDER + NUM_BROTHER_FOLDERS;
/// The folder view's indexes for Folders 1-3's own cards, the ones the
/// save keeps under a Transformation Archive: the plain index shows the
/// archive's cards while the folder holds one.
pub const FIRST_OWN_CARDS_FOLDER: usize = ALL_FOLDERS;

/// The save folder a folder view index stands for, and whether it is
/// that folder's own-cards view ([`FIRST_OWN_CARDS_FOLDER`]).
pub fn view_folder(index: usize) -> (usize, bool) {
    match index.checked_sub(FIRST_OWN_CARDS_FOLDER) {
        Some(folder) => (folder, true),
        None => (index, false),
    }
}
const PROFILE_FOLDER: usize = 0x604;
pub const FOLDER_SIZE: usize = 30;

/// Zenny, a u32.
const ZENNY: usize = 0x6d4;
/// Zenny's check (u32): Zenny XORed with this key.
const ZENNY_CHECK: usize = 0x6d8;
const ZENNY_CHECK_KEY: u32 = 0x02312890;

/// Mega Man's max HP (u16) and the equipped folder (u8, 0-3).
const MAX_HP: usize = 0x00c;
const EQUIPPED_FOLDER: usize = 0x00e;

/// The equipped Mega Weapon (u16 item ID 0x1800-0x1815), and a byte per
/// Mega Weapon, owned or not (item list 3; RE notes `docs/save.md`).
const MEGA_WEAPON: usize = 0x010;
const MEGA_WEAPONS_OWNED: usize = 0x741;

/// The 20 equipped abilities (u16 ability IDs, 0 empty).
const ABILITIES: usize = 0x02e;
pub const NUM_ABILITY_SLOTS: usize = 20;
/// The owned abilities (item list 7): a clean flag, then a count (0-9)
/// and a check byte per ability ID 0x3800-0x395d, as in the card list.
const ABILITY_LIST_ENTRIES: usize = 0x772;
/// The ability list's clean flag (u16) and what it holds while no entry
/// has been caught tampered.
const ABILITY_LIST_CLEAN: usize = 0x770;
const ABILITY_LIST_CLEAN_VALUE: u16 = 0x65;
pub const FIRST_ABILITY: u16 = 0x3800;
pub const NUM_LISTED_ABILITIES: usize = 0x15e;
/// The most of one ability the game keeps.
pub const MAX_ABILITY_COUNT: u8 = 9;
/// Each entry's check byte is its count XORed with its ability's key
/// ([`rom::CheckKeys`], read from a cart).
fn ability_key(index: usize) -> Option<u8> {
    rom::check_keys().map(|k| k.abilities[index])
}

/// The check byte for `count` in an entry now holding `old` (count and
/// check): signed with `key` when the keys are known, else changed by
/// the count's change, so the entry stays as valid as it was.
fn check_byte(key: Option<u8>, old: (u8, u8), count: u8) -> u8 {
    match key {
        Some(key) => key ^ count,
        None => old.1 ^ old.0 ^ count,
    }
}
/// The seven profiles, 0x640 bytes each: 0 Mega Man's own, 1-6 the
/// Brother slots' (a copy of the other player's own profile).
const PROFILES: usize = 0xc98;
const PROFILE_SIZE: usize = 0x640;
/// The u16 that breaks a profile's message into its two lines.
const LINE_BREAK: u16 = 0x000a;
/// The Ability Wave's capacity (Link Power): a u16 in Mega Man's own
/// profile, which the game recomputes from the Brothers.
const LINK_POWER: usize = PROFILES + ProfileNumber::LinkPowerShown.offset();
/// The six Brother slots, 0x1c bytes each; byte +0 is the slot's kind
/// ([`BrotherSlot`]), +6 what a server or Opponent Noise slot holds
/// (RE notes `docs/save.md`, "Brother slots").
const BROTHER_SLOTS: usize = 0x3948;
const BROTHER_SLOT_SIZE: usize = 0x1c;
const SLOT_HOLDS: usize = 6;
/// Per Brother slot, 4 bytes: the Brother card's ID base (u16 0x500) and
/// whether the slot is used (u8), set for every kind (`func_02028ccc`).
const BROTHER_CARDS: usize = 0xc7c;
const BROTHER_CARD_BASE: u16 = 0x500;
/// After the 6 Brother card entries: the folder screen's White Card
/// switch ([`Save::player_white_card_on`]).
const WHITE_CARD_ON: usize = BROTHER_CARDS + 0x18;
/// A real Brother's +0x64: 1 once it is a Brother (if it was 0).
const PROFILE_BROTHER_MARK: usize = 0x64;
/// The BCD Access Port servers: 1-32 Satellite Server LV1-32, 33-56
/// Meteor Server LV1-24.
pub const NUM_SERVERS: u8 = 56;
pub const FIRST_METEOR_SERVER: u8 = 33;
/// Server s's game flags: unlocked (0x196f + s), and in a Brother slot
/// (0x17c0 + s - 1; the game's Brother screen won't take a server whose
/// flag is set).
const SERVER_UNLOCKED_FLAG: usize = 0x196f;
const SERVER_IN_SLOT_FLAG: usize = 0x17c0 - 1;
/// The Opponent Noise records (Wi-Fi opponents beaten): 8 of 0x18 bytes,
/// a name (as a profile's), the Noise form (+0x16) and White Card set
/// (+0x17). Record n is item 0x100e + n, owned while its item list 2
/// byte isn't 0.
const OPPONENT_NOISE: usize = 0x3af0;
const OPPONENT_NOISE_SIZE: usize = 0x18;
pub const NUM_OPPONENT_NOISE: usize = 8;
const OPPONENT_NOISE_NAME: usize = 0x16;
const FIRST_OPPONENT_NOISE_ITEM: u16 = 0x100e;
/// The Noise forms an Opponent Noise can have, Libra to Wolf: the game
/// stores any other as Libra (`func_0202a374`).
pub const OPPONENT_NOISE_FORMS: std::ops::RangeInclusive<u8> = 1..=10;
const OPPONENT_NOISE_OWNED: usize = KEY_ITEMS + 0x0e;
/// Item list 2 (items 0x1000 + n): a count byte per item, 0-99
/// (`ItemList2_SetCount`).
const KEY_ITEMS: usize = 0x6f0;
pub const MAX_KEY_ITEM_COUNT: u8 = 99;
/// Item list 2's Mr. Hertz (item 0x1008, the Hertzes saved, which Mr.
/// Hertz's square counts) and Noise Frag (0x100d, the Noise Frag
/// Trader's currency).
pub const MR_HERTZ: usize = 8;
pub const NOISE_FRAG: usize = 13;
/// What a slot just made an Opponent Noise one holds: no record yet.
const NO_OPPONENT_NOISE: u16 = 0;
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
/// The Noise Card and Purpose Card switches: bit 0 Noise Cards on (the
/// Noise Card screen flips it, ov128 RJ US `0x0216654c`; equipping a card
/// into an empty hand turns it on, taking the last one off turns it off,
/// `0x02034ce4` / `0x02034d2c`), bit 1 Purposes on (the Purpose Card
/// screen's menu, ov133 `0x02166b3c`). Read by `func_0202cd60`.
const NOISE_ENABLED: usize = 0x013;
const PURPOSES_ENABLED_BIT: u8 = 2;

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
const ATTACK_BONUS_EFFECTS: [(u16, usize, u32); 12] = [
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
const MURAMASA: usize = 0xfb;

/// The 5 equipped Noise Cards (u16 card numbers 0-99; 100 an empty
/// slot). The game keeps no other list of them: a card is owned only
/// while it is in a slot.
const NOISE_CARDS: usize = 0x7454;
pub const NUM_NOISE_SLOTS: usize = 5;
pub const NUM_NOISE_CARDS: u16 = 100;
pub const NO_NOISE_CARD: u16 = NUM_NOISE_CARDS;

/// The folder entries (4 bytes each, before the folders): the folder's
/// ID, then its Transformation Archive ID (0 none). A folder whose +2 isn't
/// 0 can't be edited and isn't held to the folder rules; an ID from
/// 0x3000-0x303f also swaps in that ROM folder (`Folder_SetArchive`), the
/// save's cards staying under it.
const FOLDER_ENTRIES: usize = 0xb24;

/// Where a folder entry's +2 u16 sits: 0 for a checked folder, else the
/// uneditable 1 or a Transformation Archive ID.
const fn folder_flag_at(folder: usize) -> usize {
    FOLDER_ENTRIES + folder * 4 + 2
}

/// A profile's text fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileText {
    Name,
    Team,
    /// The purpose text, shown only; the Purpose Card's effect is a byte
    /// of its own.
    Purpose,
    /// Two lines of up to 16 chars.
    Message,
    /// The flavor text: Favorite Battle Card, Favorite Boss and Weakness
    /// (empty, the game shows a text by Noise form) on the profile page,
    /// then five fields the game keeps but doesn't show.
    FavCard,
    FavBoss,
    Weakness,
    Hometown,
    FavSport,
    OneLiner,
    DislikedFood,
    FavGame,
}

impl ProfileText {
    const fn offset(self) -> usize {
        match self {
            ProfileText::Name => 0x00,
            ProfileText::Team => 0x1a,
            ProfileText::Purpose => 0x34,
            ProfileText::Message => 0x4a8,
            // 0x22 bytes apiece from +0x4ee.
            ProfileText::FavCard => 0x4ee,
            ProfileText::FavBoss => 0x510,
            ProfileText::Weakness => 0x532,
            ProfileText::Hometown => 0x554,
            ProfileText::FavSport => 0x576,
            ProfileText::OneLiner => 0x598,
            ProfileText::DislikedFood => 0x5ba,
            ProfileText::FavGame => 0x5dc,
        }
    }

    /// The most chars a line takes: the game's keyboard's limit where
    /// known, else what the field has room for.
    pub const fn line_len(self) -> usize {
        match self {
            ProfileText::Name | ProfileText::FavCard => 10,
            ProfileText::FavBoss | ProfileText::Weakness => 11,
            ProfileText::Team => 12,
            _ => 16,
        }
    }

    /// The field's size in u16s, its ending 0 included.
    const fn capacity(self) -> usize {
        match self {
            ProfileText::Name | ProfileText::Team | ProfileText::Purpose => self.line_len() + 1,
            ProfileText::Message => 2 * 16 + 2,
            _ => 0x22 / 2,
        }
    }
}

/// A profile's number fields (u16s).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileNumber {
    DsWirelessBattles,
    DsWirelessWins,
    OnlineBattles,
    OnlineWins,
    /// Online null matches ("NulMtch" under the Online results on the
    /// profile page): the Brother screen reads it with the Online battles
    /// and wins (RJ US `func_ov114_02169e60`, message 0x40). A Brother's
    /// is theirs; Mega Man's is the small region's count of online
    /// matches the console was turned off in ([`NULL_MATCHES`]), which
    /// [`Save::profile_number`] reads and writes in its place.
    OnlineNullMatches,
    /// This player's own Link Power; on a Brother's page it is shown only.
    LinkPowerShown,
    /// The Link Power this player gives as a Brother.
    LinkPowerGiven,
}

impl ProfileNumber {
    const fn offset(self) -> usize {
        match self {
            ProfileNumber::DsWirelessBattles => 0x56,
            ProfileNumber::DsWirelessWins => 0x58,
            ProfileNumber::OnlineBattles => 0x5a,
            ProfileNumber::OnlineWins => 0x5c,
            ProfileNumber::OnlineNullMatches => 0x5e,
            ProfileNumber::LinkPowerShown => 0x60,
            ProfileNumber::LinkPowerGiven => 0x62,
        }
    }

    /// The most a field takes: all a u16 holds for Link Power shown (the
    /// game itself computes at most [`MAX_LINK_POWER`]), else the most
    /// the game counts (given, and the battle counts).
    pub const fn max(self) -> u16 {
        match self {
            ProfileNumber::LinkPowerShown => u16::MAX,
            ProfileNumber::LinkPowerGiven => 130,
            _ => 9999,
        }
    }
}

/// A profile's Purpose Card effect (+0x66): 0 Ultimate Battle Master ...
/// 9 Ultimate Finalize, 10 none ("Remove").
const PROFILE_PURPOSE: usize = 0x66;
pub const NUM_PURPOSES: u8 = 10;
pub const NO_PURPOSE: u8 = NUM_PURPOSES;
/// The Purpose Card's order: the profiles (0 Mega Man, 1-6 the Brother
/// slots) in the order their Purposes were set, 0xff ending the list.
/// A new Band, or Mega Man setting his own Purpose, moves that profile
/// to the end; a broken Band keeps its place (RJ US `0x02029b94`).
const PURPOSE_ORDER: usize = 0x721f;
pub const NUM_PROFILES: usize = 7;
const PURPOSE_ORDER_END: u8 = 0xff;
/// The abilities each Purpose adds (`gPurposeTable`, RJ US `0x020e4344`).
const PURPOSE_ABILITIES: [&[u16]; NUM_PURPOSES as usize] = [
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
/// The Purpose abilities that share a group: a later one replaces an
/// earlier one of its group (`PlayerStats_ApplyAbility`).
const PURPOSE_CHARGE_SHOTS: std::ops::RangeInclusive<u16> = 0x3847..=0x384b;
const PURPOSE_BARRIERS: std::ops::RangeInclusive<u16> = 0x384c..=0x384d;
const PURPOSE_PANELS: std::ops::RangeInclusive<u16> = 0x384e..=0x3852;
/// The first "cards 3+ Attack Stars" ability: Normal, then Fire, Aqua,
/// Elec, Wood, Sword and Break.
const PURPOSE_STARS: u16 = 0x3887;
pub const NUM_STAR_KINDS: usize = 7;

/// How much each Purpose bonus adds and where it stops: the game's own
/// numbers by default, or those a cart's code holds
/// ([`crate::rom::Assets::purpose_limits`]), which a Mod may have changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurposeLimits {
    /// Finalize Turns added by 0x3884 and 0x3885.
    pub turn_steps: [u8; 2],
    pub turn_cap: u8,
    /// Access Lv added by 0x3886.
    pub access_step: u8,
    pub access_cap: u8,
    /// Attack Stars added and their cap, by kind (Normal, Fire, Aqua,
    /// Elec, Wood, Sword, Break).
    pub star_steps: [u8; NUM_STAR_KINDS],
    pub star_caps: [u8; NUM_STAR_KINDS],
}

impl Default for PurposeLimits {
    fn default() -> Self {
        PurposeLimits {
            turn_steps: [1, 2],
            turn_cap: 9,
            access_step: 1,
            access_cap: 7,
            star_steps: [3; NUM_STAR_KINDS],
            star_caps: [6; NUM_STAR_KINDS],
        }
    }
}

/// What the Purpose Card adds when Finalizing, all counting Purposes put
/// together in the card's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurposeBonuses {
    /// Finalize Turns added, at most 9 (in the game as sold).
    pub finalize_turns: u8,
    /// Access Lv added, at most 7.
    pub access_lv: u8,
    /// The least Attack Stars by kind (Normal, Fire, Aqua, Elec, Wood,
    /// Sword, Break), 3 a Purpose, at most 6. [`PurposeLimits`] has a
    /// cart's own numbers.
    pub attack_stars: [u8; NUM_STAR_KINDS],
    /// The one ability of each group left: the last Purpose's.
    pub charge_shot: Option<u16>,
    pub barrier: Option<u16>,
    pub panel: Option<u16>,
}

/// A profile's team bonus byte: set when it was sent with the team flag on.
const PROFILE_TEAM_BONUS: usize = 0x6d;

/// A profile's team emblem: 16 BGR555 colors (color 0 transparent) at
/// +0x70, then 30 4bpp tiles at +0x90, drawn 40x48 the way the Noise
/// portraits are: a 32x32 object, an 8x32 one right of it, then a 32x16
/// and an 8x16 one under those, each object's tiles row by row (RE notes
/// docs/save.md profile table; checked against the game's profile page).
const PROFILE_EMBLEM: usize = 0x70;
const EMBLEM_PALETTE_LEN: usize = 0x20;
const EMBLEM_TILES_LEN: usize = 0x3c0;
/// The team emblem's size in pixels.
pub const EMBLEM_SIZE: (u32, u32) = (40, 48);
/// Profile +0x16 bit 0: the emblem number (+0x18) was set by hand, so
/// the game doesn't refill it from the team's default.
const PROFILE_CUSTOM: usize = 0x16;
const CUSTOM_EMBLEM: u8 = 1;
/// Profile +0x18: the team logo number. 0 draws the save's own picture
/// (+0x70); 1-10 draw that team's logo from the cart instead
/// (`func_0202c0e0`; RE notes docs/save.md profile table).
const PROFILE_LOGO: usize = 0x18;
/// The most colors a team emblem holds besides transparent.
pub const MAX_EMBLEM_COLORS: usize = 15;

/// Why a picture can't be a team emblem ([`Save::set_profile_emblem_rgba`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmblemError {
    /// Not [`EMBLEM_SIZE`]: its width and height.
    Size(u32, u32),
    /// More than [`MAX_EMBLEM_COLORS`] colors once cut to the DS's 5 bits
    /// a channel: how many.
    Colors(usize),
}

/// A team emblem's palette and tiles as the save keeps them, from
/// `rgba` ([`EMBLEM_SIZE`] RGBA pixels row by row): pixels under half
/// opaque are transparent (color 0), the rest keep their color cut to 5
/// bits a channel, at most [`MAX_EMBLEM_COLORS`] of them, numbered in the
/// order they first show.
pub fn encode_emblem(rgba: &[u8]) -> Result<Vec<u8>, EmblemError> {
    let (w, h) = EMBLEM_SIZE;
    if rgba.len() != (w * h * 4) as usize {
        return Err(EmblemError::Size(w, rgba.len() as u32 / 4 / w));
    }
    let mut colors: Vec<u16> = vec![];
    let mut indexes = Vec::with_capacity((w * h) as usize);
    for px in rgba.chunks_exact(4) {
        if px[3] < 128 {
            indexes.push(0u8);
            continue;
        }
        let five = |v: u8| (v as u16 * 31 + 127) / 255;
        let c = five(px[0]) | five(px[1]) << 5 | five(px[2]) << 10;
        let i = colors.iter().position(|&k| k == c).unwrap_or_else(|| {
            colors.push(c);
            colors.len() - 1
        });
        indexes.push(i as u8 + 1);
    }
    if colors.len() > MAX_EMBLEM_COLORS {
        return Err(EmblemError::Colors(colors.len()));
    }
    let mut out = vec![0; EMBLEM_PALETTE_LEN + EMBLEM_TILES_LEN];
    for (i, &c) in colors.iter().enumerate() {
        put_u16(&mut out, 2 * (i + 1), c);
    }
    for y in 0..h {
        for x in 0..w {
            let (tile, i) = emblem_tile_at(x, y);
            let v = indexes[(y * w + x) as usize];
            out[EMBLEM_PALETTE_LEN + tile * 32 + (i / 2) as usize] |= if i % 2 == 0 { v } else { v << 4 };
        }
    }
    Ok(out)
}

/// The emblem's objects: (x, y, width, height) in tiles.
const EMBLEM_OBJECTS: [(u32, u32, u32, u32); 4] = [(0, 0, 4, 4), (4, 0, 1, 4), (0, 4, 4, 2), (4, 4, 1, 2)];

/// Where emblem pixel (`x`, `y`) is in the tile data: its tile and its
/// place in that tile.
fn emblem_tile_at(x: u32, y: u32) -> (usize, u32) {
    let (tx, ty) = (x / 8, y / 8);
    let mut first = 0;
    for (ox, oy, w, h) in EMBLEM_OBJECTS {
        if (ox..ox + w).contains(&tx) && (oy..oy + h).contains(&ty) {
            let tile = first + (ty - oy) * w + (tx - ox);
            return (tile as usize, (y % 8) * 8 + x % 8);
        }
        first += w * h;
    }
    unreachable!("the objects cover 40x48")
}
/// The game flag (bit 15 of this u16) that turns team bonuses on at all.
const TEAM_FLAG: usize = 0x3e5e;

/// Link Power from the Brothers on Mega Man's team, by how many there are
/// (`gTeamLinkPowerBonus`).
const TEAM_LINK_POWER: [u16; 7] = [0, 50, 60, 70, 80, 90, 100];
/// The NPC Brothers the story adds: 15 u32 character IDs, 0 empty.
const NPC_BROTHERS: usize = 0x3ab4;
pub const NUM_NPC_BROTHERS: usize = 15;
/// Brother battles' Link Power (a byte, at most 120).
const BROTHER_BATTLE_LINK_POWER: usize = 0x3d19;
pub const MAX_BROTHER_BATTLE_LINK_POWER: u16 = 120;
/// The most Link Power the game computes (`LinkPower_Compute`).
pub const MAX_LINK_POWER: u16 = 1900;

/// The NPC Brothers that give Link Power (`subscreen_infotbl.bin` entry
/// 6), by character ID (the game's name table, `mess_static.bin` block 3):
/// the help quest flag that raises it, the Link Power without it and with
/// it. Luna, Bud, Zack and Sonia give 60, or 100 once their help quest's
/// flag is set; A.C. Eos 100; the rest 40. 900 all together.
pub const LINK_POWER_NPC_BROTHERS: [(u32, Option<usize>, u16, u16); 15] = [
    (3, Some(0x1615), 60, 100),
    (4, Some(0x1627), 60, 100),
    (5, Some(0x1617), 60, 100),
    (6, Some(0x1621), 60, 100),
    (13, None, 100, 100),
    (17, None, 40, 40),
    (19, None, 40, 40),
    (23, None, 40, 40),
    (35, None, 40, 40),
    (36, None, 40, 40),
    (57, None, 40, 40),
    (58, None, 40, 40),
    (64, None, 40, 40),
    (100, None, 40, 40),
    (122, None, 40, 40),
];

/// The Link Power an NPC Brother gives ([`LINK_POWER_NPC_BROTHERS`]); any
/// other character gives none.
fn npc_brother_link_power(id: u32, flag: impl Fn(usize) -> bool) -> u16 {
    LINK_POWER_NPC_BROTHERS
        .iter()
        .find(|n| n.0 == id)
        .map_or(0, |&(_, quest, without, with)| if quest.is_some_and(&flag) { with } else { without })
}

/// Where Mega Man's Link Power comes from (`LinkPower_Compute`), each part
/// as the game counts it; [`LinkPowerParts::total`] is what it stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkPowerParts {
    /// The real Brothers' given Link Power, at most 130 each.
    pub brothers: u16,
    /// The team bonus: 0, 50 ... 100 for 0-6 real Brothers on his team.
    pub team: u16,
    /// The NPC Brothers'.
    pub npcs: u16,
    /// Brother battles', at most 120.
    pub battles: u16,
}

impl LinkPowerParts {
    /// All of them, at most 1900.
    pub fn total(&self) -> u16 {
        (self.brothers + self.team + self.npcs + self.battles).min(MAX_LINK_POWER)
    }
}

/// What a Brother slot holds (its kind byte, RE notes `docs/save.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrotherSlot {
    /// Kind 0.
    Empty,
    /// Kind 1: a Wi-Fi Brother Band waiting for the other player's data.
    Pending,
    /// Kind 2: a real Brother, the only kind that gives Link Power, a
    /// Mega and Giga card, a Purpose and boss times.
    Brother,
    /// Kind 3: a BCD Access Port server (1-56). Its Brother card offers
    /// cards from the server's list.
    Server(u8),
    /// Kind 4: an Opponent Noise record (0-7, item 0x100e + n; anything
    /// else when none was picked yet). The profile lends its Noise form
    /// and White Card.
    OpponentNoise(usize),
    /// A kind byte the game doesn't make.
    Other(u8),
}

// The Brother slot kind bytes: byte +0 of each Brother slot, the byte
// [`BrotherSlot`] decodes (RE notes `docs/save.md`, "Brother slots").
/// Kind 0: an empty slot.
pub const SLOT_EMPTY: u8 = 0;
/// Kind 1: a Wi-Fi Brother Band waiting for the other player's data.
/// Only the game makes it.
pub const SLOT_PENDING: u8 = 1;
/// Kind 2: a real Brother, the only kind that gives Link Power, a Mega
/// and Giga card, a Purpose and boss times.
pub const SLOT_REAL_BROTHER: u8 = 2;
/// Kind 3: a BCD Access Port server (1-56, the byte at +6).
pub const SLOT_SERVER: u8 = 3;
/// Kind 4: an Opponent Noise record (item 0x100e + n, the u16 at +6),
/// which lends its Noise form and White Card.
pub const SLOT_OPPONENT_NOISE: u8 = 4;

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
const PROFILE_NOISE: usize = 0x68;
pub const NUM_NOISE_FORMS: u8 = 12;
/// Noise form 11, Rogue: Mega Man can't have Brothers or Opponent Noise with it.
const NOISE_ROGUE: u8 = 11;
/// Gemini Noise, the only form the tag cards are used with.
const GEMINI_NOISE: u8 = 4;

/// A profile's game version byte (+0x67): 0 Black Ace, 1 Red Joker. New
/// game sets Mega Man's own from the cart (a constant in each version), a
/// Brother's is the other player's, and NPC Brothers copy Mega Man's. The
/// game reads anything but 0 as Red Joker (RE notes `docs/save.md`).
const PROFILE_VERSION: usize = 0x67;

/// A profile's White Card set (+0x69): one of the cart's sets (0 the
/// empty one); numbers past the table give set 0 (RE notes
/// `docs/save.md`, `WhiteCard_GetCards`).
const PROFILE_WHITE_CARD: usize = 0x69;

/// A save text char: 0xff in the high byte and the char's code - 0x20
/// in the low byte. The codes are ASCII's from 0x21 to 0x7e, except 0x5c
/// is ¥ and 0x5f the space, and Latin-1's from 0xa1, except 0xa5 is a
/// symbol, 0xc6 Œ and 0xe6 œ (TextPet's US table). That is Unicode's
/// full-width forms for ASCII, and the JP carts write the rest of their
/// text as Unicode too: kana, kanji and punctuation are their own code
/// points.
fn decode_char(c: u16) -> char {
    let code = (c & 0xff) as u32 + 0x20;
    if c >> 8 != 0xff {
        return Some(c as u32)
            .filter(|c| (0x20..0xd800).contains(c))
            .and_then(char::from_u32)
            .unwrap_or('?');
    }
    match code {
        0x5c => '¥',
        0x5f => ' ',
        0xc6 => 'Œ',
        0xe6 => 'œ',
        0x21..=0x7e | 0xa1..=0xa4 | 0xa6..=0xff => char::from_u32(code).unwrap_or('?'),
        _ => '?',
    }
}

/// The JP text the editor writes as itself: dashes and ellipses, the
/// ideographic space and punctuation, kana, and the kanji.
fn is_japanese(c: u32) -> bool {
    matches!(c, 0x2010..=0x2026 | 0x3000..=0x30ff | 0x4e00..=0x9fff)
}

/// The save char for `ch` ([`decode_char`]), if the game has one.
fn encode_char(ch: char) -> Option<u16> {
    if is_japanese(ch as u32) {
        return Some(ch as u16);
    }
    let code = match ch {
        '¥' => 0x5c,
        ' ' => 0x5f,
        'Œ' => 0xc6,
        'œ' => 0xe6,
        '\\' | '_' | '\u{c6}' | '\u{e6}' => return None,
        c => match c as u32 {
            code @ (0x21..=0x7e | 0xa1..=0xff) => code,
            _ => return None,
        },
    };
    Some(0xff00 | (code - 0x20) as u16)
}

/// The first `max` of `text`'s chars the game has codes for
/// ([`encode_char`]); the others are dropped.
fn encode_text(text: &str, max: usize) -> Vec<u16> {
    text.chars().filter_map(encode_char).take(max).collect()
}

/// The Sub Card list (item list 4, `ItemList4_SetCount`): 6 count bytes
/// (SmEnrgy, LrgEnrgy, D.Enrgy, Unlocker, Cloaker, SrchEye), a clean flag
/// byte at +7, and the counts' sum (u32 at +8), kept up with each count.
/// The game lowers the flag when the counts add up to more than the sum
/// it kept.
const SUB_CARD_LIST: usize = 0x758;
const SUB_CARD_LIST_COUNTS: usize = 6;
const SUB_CARD_LIST_CLEAN: usize = SUB_CARD_LIST + 7;
const SUB_CARD_LIST_CLEAN_VALUE: u8 = 0xac;
const SUB_CARD_LIST_TOTAL: usize = SUB_CARD_LIST + 8;
pub const NUM_SUB_CARDS: usize = SUB_CARD_LIST_COUNTS;
/// The most of one Sub Card the game keeps.
pub const MAX_SUB_CARD_COUNT: u8 = 99;
/// Each profile's boss times (profile +0x460): a u32 per boss record
/// from 0x81, `hours << 24 | minutes << 16 | seconds << 8 | hundredths`,
/// [`NO_BOSS_TIME`] none. The game only ever writes Mega Man's
/// (RE notes `docs/galaxy_advance.md`).
const PROFILE_BOSS_TIMES: usize = 0x460;
const NUM_BOSS_TIMES: usize = 18;
pub const NO_BOSS_TIME: u32 = 0xffff_ffff;
/// The GA+ abilities' effects, by element (NrmlGA+ ... WoodGA+): the
/// Galaxy Advances of that element do their top damage.
const GA_PLUS_EFFECT: u16 = 0x3842;
/// Two bytes the game sets to 1 when it catches a mismatch: see
/// [`SaveCheck`].
const MYSTERY_DATA_CHEATED: usize = 0x3d18;
const CODE_MISMATCH: usize = 0x3d1a;
/// The battle camera mode picked on the battle pause screen (Left/Right
/// step it 0 -> 1 -> 2 and wrap): 0 Normal, 1 Side, 2 Off (no camera move
/// when Mega Man steps forward to use a card). Same offset in all 4
/// versions (BA JP RAM 0x020f9db8). Pause is blocked in link battles, so
/// there the saved value is what each DS uses.
const BATTLE_CAMERA: usize = 0x7118;
/// How many battle camera modes there are ([`Save::battle_camera`]).
pub const NUM_CAMERA_MODES: u8 = 3;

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
/// The counts of items 0x2800 (HP Memory) and 0x2801, a byte each.
const HP_MEMORY_COUNTS: usize = 0x768;
/// The kinds of HP Memory: items 0x2800 (HPMem10) and 0x2801 (HPMem20).
pub const NUM_HP_MEMORY_KINDS: usize = 2;
/// The MAX HP one HP Memory of each kind adds.
pub const HP_MEMORY_HP: [u32; NUM_HP_MEMORY_KINDS] = [10, 20];
/// The most of each kind the game keeps (`ItemList5_SetCount`).
pub const MAX_HP_MEMORIES: u8 = 30;
const MAX_BASE_HP: u32 = 1000;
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

/// The equipped Noise Cards of `data`, looked up in `cart`'s Noise Card
/// table, in slot order. Empty slots and numbers past the table are dropped.
fn equipped_noise_cards<'a>(data: &[u8], cart: &'a rom::Assets) -> Vec<&'a rom::NoiseCard> {
    u16s_at::<NUM_NOISE_SLOTS>(data, NOISE_CARDS).iter().filter_map(|&n| cart.noise_card(n as usize)).collect()
}

/// The Noise Card switch of `data` ([`NOISE_ENABLED`] bit 0).
/// [`Save::noise_cards_on`] over a bare buffer.
fn noise_cards_on_in(data: &[u8]) -> bool {
    data[NOISE_ENABLED] & 1 != 0
}

/// `cards`' own abilities, in order, then their Noise Hand's.
fn noise_abilities(cards: &[&rom::NoiseCard]) -> Vec<u16> {
    let mut out: Vec<u16> = cards.iter().map(|c| c.ability).collect();
    out.extend(crate::noise::noise_hand(cards).bonus);
    out
}

/// The effect ability `id` has in the cart's ability table, or `id`
/// itself when the table has no entry for it.
fn ability_effect(cart: &rom::Assets, id: u16) -> u16 {
    cart.ability(id).map_or(id, |a| a.effect)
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

/// The equipped folder byte as the game reads it: 0-3, anything else
/// Folder 1 (0).
fn equipped_folder_of(byte: u8) -> usize {
    match byte as usize {
        folder if folder < NUM_FOLDERS => folder,
        _ => 0,
    }
}

/// One file of the flash (0 DATA01, 1 DATA02), decoded: its data, and
/// its small region's bytes when they read. None when the data doesn't.
fn read_file(flash: &[u8], file: usize) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let region = Region::read(flash, FILE_REGIONS[file])?;
    let (offset, bank) = current_bank(flash, &region)?;
    let data = bank_data(flash, offset, &bank).filter(|d| d.len() == DATA_SIZE)?;
    let small = Region::read(flash, SMALL_REGIONS[file]).and_then(|region| {
        let (offset, bank) = current_bank(flash, &region)?;
        bank_data(flash, offset, &bank).filter(|d| d.len() == SMALL_SIZE)
    });
    Some((data, small))
}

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
    /// The small region's 0x50 bytes, when it reads; written back with
    /// the file when `small_edited`.
    small: Option<Vec<u8>>,
    small_edited: bool,
    /// What [`Save::set_card_list_fixed`] overwrote, so marking the list
    /// as cheated puts it back: each entry's count and check byte as they
    /// were.
    card_list_before_fix: Option<Vec<(u8, u8)>>,
}

impl Save {
    /// Recognize a dump and decode its DATA01, or its DATA02 when DATA01
    /// was erased; with both erased, an empty DATA01 (zeroed data, no
    /// file that [`files`](save::Save::files) reports). Shorter dumps are padded
    /// with erased flash, the way a trimmed dump would be. Longer dumps
    /// (emulators that give the cart a bigger chip) are taken when all
    /// they hold past the flash is erased, and keep their length.
    pub fn new(buf: &[u8]) -> Result<Self, Error> {
        let (flash, version) = Self::flash_and_version(buf)?;
        if let Some(save) = (0..FILE_REGIONS.len()).find_map(|file| Self::open(buf, file).ok()) {
            return Ok(save);
        }
        Ok(Self::untouched(flash, version, 0, vec![0; DATA_SIZE], None))
    }

    /// The flash a dump is (padded to the chip's size), and the version
    /// its build tag names.
    fn flash_and_version(buf: &[u8]) -> Result<(Vec<u8>, Version), Error> {
        if buf.get(SIZE..).is_some_and(|rest| rest.iter().any(|&b| b != 0xff)) {
            return Err(Error::InvalidSize(buf.len()));
        }
        let mut flash = buf.to_vec();
        if flash.len() < SIZE {
            flash.resize(SIZE, 0xff);
        }
        // Any region's header carries the tag; one erased with Sango
        // before headers were kept is blank.
        let tag = |t: &[u8]| {
            FILE_REGIONS
                .iter()
                .chain(SMALL_REGIONS.iter())
                .any(|&r| flash[r..].starts_with(t))
        };
        let version = if tag(TAG_RED_JOKER) {
            Version::RedJoker
        } else if tag(TAG_BLACK_ACE) {
            Version::BlackAce
        } else {
            return Err(Error::InvalidGameName(flash[..TAG_RED_JOKER.len()].to_vec()));
        };
        Ok((flash, version))
    }

    /// Recognize a dump and decode one of its files (0 DATA01, 1 DATA02).
    pub fn open(buf: &[u8], file: usize) -> Result<Self, Error> {
        let (flash, version) = Self::flash_and_version(buf)?;
        let (data, small) = read_file(&flash, file).ok_or(Error::InvalidSize(buf.len()))?;
        Ok(Self::untouched(flash, version, file, data, small))
    }

    /// A Save of file `file` (0 DATA01, 1 DATA02) with these bytes, nothing
    /// edited yet.
    fn untouched(flash: Vec<u8>, version: Version, file: usize, data: Vec<u8>, small: Option<Vec<u8>>) -> Save {
        Save {
            flash,
            version,
            file,
            data,
            small,
            small_edited: false,
            edited: false,
            card_list_before_fix: None,
        }
    }

    pub fn version(&self) -> Version {
        self.version
    }

    /// The play time in 1/60 s ticks, if the small region reads.
    pub fn play_time(&self) -> Option<u32> {
        self.small.as_ref().map(|small| u32_at(small, PLAY_TIME))
    }

    /// Set the play time, at most [`MAX_PLAY_TIME`] as the game's tick
    /// stops it. Nothing when the small region doesn't read.
    pub fn set_play_time(&mut self, ticks: u32) {
        self.edit_small(|small| put_u32(small, PLAY_TIME, ticks.min(MAX_PLAY_TIME)));
    }

    /// Run `f` on the small region's bytes and mark them edited. Nothing
    /// when the small region doesn't read.
    fn edit_small(&mut self, f: impl FnOnce(&mut Vec<u8>)) {
        if let Some(small) = self.small.as_mut() {
            f(small);
            self.small_edited = true;
        }
    }

    /// Whether a main menu star is lit.
    pub fn main_menu_star(&self, star: MainMenuStar) -> bool {
        star.flags(self.version).iter().all(|&f| self.flag(f))
    }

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

    /// Mark a card got, as the game does on every gain
    /// (`CardList_MarkObtained`): its Library "seen" flag 0xa80 + ID and
    /// flag 0x323.
    pub fn mark_card_obtained(&mut self, card: usize) {
        if card < NUM_LISTED_CARDS {
            self.set_flag(FLAG_CARD_SEEN + card, true);
            self.set_flag(FLAG_CARD_OBTAINED, true);
            self.edited = true;
        }
    }

    /// Light a main menu star (all its flags) or put it out. Putting out
    /// the split star clears both versions' flags.
    pub fn set_main_menu_star(&mut self, star: MainMenuStar, on: bool) {
        let flags: &[usize] = match (star, on) {
            (MainMenuStar::AceJoker, false) => &[0x18c5, 0x18c6],
            _ => star.flags(self.version),
        };
        for &f in flags {
            self.set_flag(f, on);
        }
        self.edited = true;
    }

    /// The decoded file (`gSaveData`).
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn equipped_folder(&self) -> usize {
        equipped_folder_of(self.data[EQUIPPED_FOLDER])
    }

    pub fn set_equipped_folder(&mut self, folder: usize) {
        self.data[EQUIPPED_FOLDER] = folder as u8;
        self.edited = true;
    }

    pub fn max_hp(&self) -> u16 {
        u16_at(&self.data, MAX_HP)
    }

    /// How many HP Memories of `kind` (0 HPMem10, 1 HPMem20) are
    /// collected, as stored.
    pub fn hp_memories(&self, kind: usize) -> u8 {
        self.data[HP_MEMORY_COUNTS + kind]
    }

    /// Set how many HP Memories of `kind` are collected, at most
    /// [`MAX_HP_MEMORIES`] as the game's item code keeps it.
    pub fn set_hp_memories(&mut self, kind: usize, count: u8) {
        if kind < NUM_HP_MEMORY_KINDS {
            self.data[HP_MEMORY_COUNTS + kind] = count.min(MAX_HP_MEMORIES);
            self.edited = true;
        }
    }

    /// Max HP before the abilities and Noise Cards: 100, plus 10 per HP
    /// Memory and 20 per item 0x2801, at most 1000 (`Player_ComputeMaxHp`).
    /// The item code keeps each count at 30 or less, but this reads the
    /// count as stored (an edited save may hold more, and the game's max
    /// HP counts all of them).
    pub fn base_hp(&self) -> u32 {
        let count = |item: usize| self.hp_memories(item) as u32;
        (100 + 10 * count(0) + 20 * count(1)).min(MAX_BASE_HP)
    }

    /// The equipped Mega Weapon's item ID, as the save holds it.
    pub fn mega_weapon(&self) -> u16 {
        u16_at(&self.data, MEGA_WEAPON)
    }

    /// The Mega Weapon battles use: Pointed Fangs when the equipped one
    /// isn't owned or isn't one (`Player_SetMegaWeaponStats`).
    pub fn mega_weapon_in_battle(&self) -> u16 {
        let id = self.mega_weapon();
        if self.mega_weapon_owned(id) {
            id
        } else {
            crate::rom::FIRST_MEGA_WEAPON
        }
    }

    fn mega_weapon_index(id: u16) -> Option<usize> {
        let index = id.checked_sub(crate::rom::FIRST_MEGA_WEAPON)? as usize;
        (index < crate::rom::NUM_MEGA_WEAPONS).then_some(index)
    }

    /// Whether item list 3 holds Mega Weapon `id`.
    pub fn mega_weapon_owned(&self, id: u16) -> bool {
        Self::mega_weapon_index(id).is_some_and(|i| self.data[MEGA_WEAPONS_OWNED + i] != 0)
    }

    /// Equip Mega Weapon `id`, marking it owned so battles use it.
    pub fn set_mega_weapon(&mut self, id: u16) {
        let Some(index) = Self::mega_weapon_index(id) else {
            return;
        };
        put_u16(&mut self.data, MEGA_WEAPON, id);
        if self.data[MEGA_WEAPONS_OWNED + index] == 0 {
            self.data[MEGA_WEAPONS_OWNED + index] = 1;
        }
        self.edited = true;
    }

    /// Whether the game holds the folder to its rules (copies, Mega and
    /// Giga counts): not when its entry's uneditable flag is set.
    pub fn folder_checked(&self, folder: usize) -> bool {
        u16_at(&self.data, folder_flag_at(folder)) == 0
    }

    /// Set or clear the folder entry's uneditable flag: an unchecked
    /// folder is written as 1.
    pub fn set_folder_checked(&mut self, folder: usize, checked: bool) {
        put_u16(&mut self.data, folder_flag_at(folder), if checked { 0 } else { 1 });
        self.edited = true;
    }

    /// The folder entry's +2 as stored: 0, a Transformation Archive ID
    /// (0x3004-0x3021), or the 1 the "Mark as Transformation Archive
    /// folder" tick writes.
    pub fn folder_archive(&self, folder: usize) -> u16 {
        u16_at(&self.data, folder_flag_at(folder))
    }

    /// The Transformation Archive the folder holds, if its entry names one
    /// of the 30 (needs a cart read once, [`rom::archive_table`]).
    pub fn folder_archive_loaded(&self, folder: usize) -> Option<&'static rom::Archive> {
        Self::archive_on(&self.data, folder)
    }

    /// The Transformation Archive folder `folder` holds in the file `data`,
    /// if its entry names one of the 30.
    fn archive_on(data: &[u8], folder: usize) -> Option<&'static rom::Archive> {
        if folder >= NUM_ARCHIVE_FOLDERS {
            return None;
        }
        let id = u16_at(data, folder_flag_at(folder));
        rom::archive_table().iter().find(|a| a.id == id)
    }

    /// The Noise form the equipped folder's Transformation Archive gives
    /// Mega Man in battle, over his own (`func_0202cd54`); `None` without
    /// one.
    pub fn archive_noise(&self) -> Option<u8> {
        self.folder_archive_loaded(self.equipped_folder()).map(|a| a.noise).filter(|&n| n != 0)
    }

    /// Put archive `id` on the folder, or take it off with 0. Any of the
    /// four folders can hold one ([`NUM_ARCHIVE_FOLDERS`]).
    pub fn set_folder_archive(&mut self, folder: usize, id: u16) {
        if folder < NUM_ARCHIVE_FOLDERS {
            put_u16(&mut self.data, folder_flag_at(folder), id);
            self.edited = true;
        }
    }

    /// How many of the equipped abilities are among `ids`.
    fn abilities_among(&self, ids: &[u16]) -> usize {
        self.equipped_abilities().iter().filter(|id| ids.contains(id)).count()
    }

    /// The Mega and Giga count bonuses from the equipped abilities and,
    /// `cards` being the equipped Noise Cards, from those cards' own
    /// abilities and their Noise Hand.
    fn class_bonuses(&self, cards: &[&rom::NoiseCard]) -> (usize, usize) {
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
    fn nonempty_abilities(&self) -> impl Iterator<Item = u16> {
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

    /// The Ability Wave's capacity (Link Power).
    pub fn link_power(&self) -> u16 {
        u16_at(&self.data, LINK_POWER)
    }

    /// Where game flag `flag` is: the u16 at [`FLAGS`] + 2 * (`flag >> 4`).
    fn flag_at(flag: usize) -> usize {
        FLAGS + 2 * (flag >> 4)
    }

    /// Game flag `flag`: bit `flag & 15` of the u16 at [`FLAGS`] + 2 * (`flag >> 4`).
    fn flag(&self, flag: usize) -> bool {
        u16_at(&self.data, Self::flag_at(flag)) & 1 << (flag & 15) != 0
    }

    /// The Link Power the game computes on opening the Ability Wave
    /// (`LinkPower_Compute`, RJ US `0x0202d568`): the real Brothers' given
    /// Link Power (at most 130 each), the team bonus, the NPC Brothers and
    /// Brother battles, at most 1900.
    pub fn computed_link_power(&self) -> u16 {
        self.link_power_parts().total()
    }

    /// [`Save::computed_link_power`]'s parts.
    pub fn link_power_parts(&self) -> LinkPowerParts {
        let real = self.slots_of_kind(SLOT_REAL_BROTHER);
        let brothers: u16 = real
            .clone()
            .map(|slot| {
                self.profile_number(slot, ProfileNumber::LinkPowerGiven)
                    .min(ProfileNumber::LinkPowerGiven.max())
            })
            .sum();
        let team = TEAM_LINK_POWER[real.filter(|&slot| self.on_players_team(slot)).count()];
        let npcs: u16 = (0..NUM_NPC_BROTHERS)
            .map(|i| npc_brother_link_power(u32_at(&self.data, NPC_BROTHERS + 4 * i), |f| self.flag(f)))
            .sum();
        let battles = (self.data[BROTHER_BATTLE_LINK_POWER] as u16).min(MAX_BROTHER_BATTLE_LINK_POWER);
        LinkPowerParts { brothers, team, npcs, battles }
    }

    /// Write [`Save::computed_link_power`] as Mega Man's stored Link Power
    /// (+0x60), as the game does when the Ability Wave opens.
    pub fn store_computed_link_power(&mut self) {
        let total = self.computed_link_power();
        put_u16(&mut self.data, LINK_POWER, total);
        self.edited = true;
    }

    /// The NPC Brothers list (+0x3ab4): 15 character IDs, 0 empty.
    pub fn npc_brothers(&self) -> [u32; NUM_NPC_BROTHERS] {
        std::array::from_fn(|i| u32_at(&self.data, NPC_BROTHERS + 4 * i))
    }

    /// Whether character `id` is an NPC Brother.
    pub fn has_npc_brother(&self, id: u32) -> bool {
        id != 0 && self.npc_brothers().contains(&id)
    }

    /// Make character `id` an NPC Brother or not, the way the story does
    /// (`NpcBrotherList_Add` / `_Remove`): added to the first empty place
    /// unless already there (nothing when the list is full), removed by
    /// clearing every place that holds it, the others staying put. Then
    /// Mega Man's stored Link Power is brought up to date.
    pub fn set_npc_brother(&mut self, id: u32, on: bool) {
        if id == 0 {
            return;
        }
        let list = self.npc_brothers();
        if on {
            if let Some(i) = (!list.contains(&id)).then(|| list.iter().position(|&n| n == 0)).flatten() {
                put_u32(&mut self.data, NPC_BROTHERS + 4 * i, id);
            }
        } else {
            for (i, _) in list.iter().enumerate().filter(|(_, &n)| n == id) {
                put_u32(&mut self.data, NPC_BROTHERS + 4 * i, 0);
            }
        }
        self.store_computed_link_power();
    }

    /// Whether NPC Brother help quest flag `flag` is set.
    pub fn help_quest_done(&self, flag: usize) -> bool {
        self.flag(flag)
    }

    /// Set or clear an NPC Brother's help quest flag (a story flag; only
    /// the ones in [`LINK_POWER_NPC_BROTHERS`] are taken), then bring Mega
    /// Man's stored Link Power up to date.
    pub fn set_help_quest_done(&mut self, flag: usize, on: bool) {
        if LINK_POWER_NPC_BROTHERS.iter().any(|n| n.1 == Some(flag)) {
            self.set_flag(flag, on);
            self.store_computed_link_power();
        }
    }

    /// The Brother battles byte (+0x3d19) as saved; the game counts at
    /// most [`MAX_BROTHER_BATTLE_LINK_POWER`] of it.
    pub fn brother_battle_link_power(&self) -> u8 {
        self.data[BROTHER_BATTLE_LINK_POWER]
    }

    /// Set the Brother battles byte (at most 120), then bring Mega Man's
    /// stored Link Power up to date.
    pub fn set_brother_battle_link_power(&mut self, value: u8) {
        self.data[BROTHER_BATTLE_LINK_POWER] = value.min(MAX_BROTHER_BATTLE_LINK_POWER as u8);
        self.store_computed_link_power();
    }

    /// Where the owned ability list's entry `index` (ability 0x3800 +
    /// index) is: the count, then its check byte.
    fn ability_entry_at(index: usize) -> usize {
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

    pub fn zenny(&self) -> u32 {
        u32_at(&self.data, ZENNY)
    }

    pub fn set_zenny(&mut self, zenny: u32) {
        put_u32(&mut self.data, ZENNY, zenny);
        put_u32(&mut self.data, ZENNY_CHECK, zenny ^ ZENNY_CHECK_KEY);
        self.edited = true;
    }

    /// The folder's name, decoded the way the RE notes give: a char
    /// is 0xff in the high byte and its code - 0x20 in the low byte, and
    /// the codes below 0x80 are ASCII.
    pub fn folder_name(&self, folder: usize) -> String {
        self.text_at(Self::folder_at(folder), FOLDER_NAME_CHARS)
    }

    /// Write the folder's name as [`Save::set_profile_text`] writes a
    /// line: the chars the game has codes for, up to 8, then zeros.
    pub fn set_folder_name(&mut self, folder: usize, name: &str) {
        let chars = encode_text(name, FOLDER_NAME_LEN);
        let at = Self::folder_at(folder);
        self.put_u16s(at, &chars, FOLDER_NAME_CHARS);
        self.edited = true;
    }

    /// Write `len` u16s at `at`: `values`, then zeros past their end.
    /// Values past `len` are not written.
    fn put_u16s(&mut self, at: usize, values: &[u16], len: usize) {
        for i in 0..len {
            put_u16(&mut self.data, at + i * 2, values.get(i).copied().unwrap_or(0));
        }
    }

    /// The save chars at `at`: up to `len`, stopping at the first 0 or
    /// 0xffff.
    fn chars_at(&self, at: usize, len: usize) -> impl Iterator<Item = u16> + '_ {
        (0..len).map(move |i| u16_at(&self.data, at + i * 2)).take_while(|c| *c != 0 && *c != 0xffff)
    }

    /// Up to `len` chars of save text at `at`, as [`Save::folder_name`]
    /// decodes them.
    fn text_at(&self, at: usize, len: usize) -> String {
        self.chars_at(at, len).map(decode_char).collect()
    }

    fn profile(profile: usize) -> usize {
        PROFILES + profile * PROFILE_SIZE
    }

    /// A profile's text field: 0 Mega Man's, 1-6 the Brother slots'. The
    /// message's two lines come joined by a newline.
    pub fn profile_text(&self, profile: usize, field: ProfileText) -> String {
        let at = Self::profile(profile) + field.offset();
        self.chars_at(at, field.capacity())
            .map(|c| if c == LINE_BREAK { '\n' } else { decode_char(c) })
            .collect()
    }

    /// Write a profile's text field the way the game does: the chars, a
    /// 0, then zeros to the field's end. Chars the game has no code for
    /// are dropped and each line is cut to the field's length; the
    /// message keeps two lines, the rest one.
    pub fn set_profile_text(&mut self, profile: usize, field: ProfileText, value: &str) {
        let lines: Vec<Vec<u16>> = value
            .split('\n')
            .take(if field == ProfileText::Message { 2 } else { 1 })
            .map(|line| encode_text(line, field.line_len()))
            .collect();
        let mut out = lines[0].clone();
        if let Some(second) = lines.get(1).filter(|l| !l.is_empty()) {
            out.push(LINE_BREAK);
            out.extend(second);
        }
        let at = Self::profile(profile) + field.offset();
        self.put_u16s(at, &out, field.capacity());
        self.edited = true;
    }

    /// The card a file (`data`, its `gSaveData`) leads with in the save
    /// picker: the one with the most copies in the equipped folder (a
    /// Transformation Archive's cards when it holds one), Mega Man's own
    /// White Cards counted in while they're switched on. A tie goes to
    /// the first such card whose element is one Mega Man's Noise form
    /// powers up (Libra Fire and Aqua, Corvus, Taurus Fire, Cancer,
    /// Virgo Aqua, Gemini, Crown Elec, Ophiuca, Wolf Wood; the others
    /// none), else to the first of them in the folder. None for an empty
    /// folder.
    pub fn lead_card(data: &[u8], cards: &rom::PickerCards) -> Option<u16> {
        let folder = equipped_folder_of(*data.get(EQUIPPED_FOLDER)?);
        let archive = Self::archive_on(data, folder);
        let mut ids: Vec<u16> = match archive {
            Some(archive) => archive.cards.to_vec(),
            None => (0..FOLDER_SIZE)
                .map(|slot| u16_at(data, Self::folder_card_at(folder, slot)))
                .collect(),
        };
        if *data.get(WHITE_CARD_ON)? != 0 {
            let set = *data.get(Self::profile(0) + PROFILE_WHITE_CARD)? as usize;
            ids.extend(cards.white_cards.get(set).into_iter().flatten());
        }
        // Copies by card, in the order each card first shows up.
        let mut counts: Vec<(u16, usize)> = Vec::new();
        for id in ids.into_iter().filter(|&id| id != 0 && id != 0xffff) {
            match counts.iter_mut().find(|(c, _)| *c == id) {
                Some((_, n)) => *n += 1,
                None => counts.push((id, 1)),
            }
        }
        let most = counts.iter().map(|&(_, n)| n).max()?;
        let tied: Vec<u16> = counts.iter().filter(|&&(_, n)| n == most).map(|&(id, _)| id).collect();
        let elements: &[u8] = match data.get(Self::profile(0) + PROFILE_NOISE)? {
            1 => &[1, 2],
            2 | 7 => &[1],
            3 | 8 => &[2],
            4 | 9 => &[3],
            5 | 10 => &[4],
            _ => &[],
        };
        let element = |id: u16| cards.cards.get(id as usize).and_then(|c| c.as_ref()).map(|(e, _)| *e);
        tied.iter()
            .copied()
            .find(|&id| element(id).is_some_and(|e| elements.contains(&e)))
            .or_else(|| tied.first().copied())
    }

    /// A profile's Noise form (0 none, 1 Libra ... 11 Rogue).
    pub fn profile_noise(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_NOISE]
    }

    /// Set a profile's Noise form; numbers past Rogue are dropped.
    pub fn set_profile_noise(&mut self, profile: usize, noise: u8) {
        if noise < NUM_NOISE_FORMS {
            self.data[Self::profile(profile) + PROFILE_NOISE] = noise;
            self.edited = true;
        }
    }

    /// Make this file the other version's (`to`): Mega Man's own game
    /// version, each version-only Giga swapped for its pair (the card
    /// list entries with their check bytes and Card Box places, the four
    /// folders, the folder sent to Brothers, the cards' flags), and the
    /// version's title screen star moved over. The Brothers' profiles and
    /// folders are theirs and stay as they are. With `keep_gigas` the
    /// Gigas stay as they are: a package that lets either version's be
    /// used means the save's own are still wanted.
    pub fn convert_version(&mut self, to: Version, keep_gigas: bool) {
        if self.version == to {
            return;
        }
        self.set_profile_version(0, to);
        let gigas: &[(u16, u16)] = if keep_gigas { &[] } else { &VERSION_GIGAS };
        for &(ba, rj) in gigas {
            let (ba, rj) = (ba as usize, rj as usize);
            let (a, b) = (card_entry(ba), card_entry(rj));
            // Without a cart's keys, each card's own entry gives its key
            // (check XOR count), as right as the entry was.
            let keys = [ba, rj].map(|card| {
                let entry = card_entry(card);
                card_key(card).unwrap_or(self.data[entry + 1] ^ self.data[entry])
            });
            for i in 0..4 {
                self.data.swap(a + i, b + i);
            }
            for (card, key) in [ba, rj].into_iter().zip(keys) {
                let entry = card_entry(card);
                self.data[entry + 1] = key ^ self.data[entry];
            }
            let swap = |id: u16| match id as usize {
                id if id == ba => rj as u16,
                id if id == rj => ba as u16,
                _ => id,
            };
            for folder in 0..NUM_FOLDERS {
                for slot in 0..FOLDER_SIZE {
                    self.map_u16(Self::folder_card_at(folder, slot), &swap);
                }
            }
            for slot in 0..FOLDER_SIZE {
                self.map_u16(Self::profile(0) + PROFILE_FOLDER + slot * 2, &swap);
            }
            for base in CARD_FLAGS {
                self.swap_flags(base + ba, base + rj);
            }
        }
        let (ba, rj) = VERSION_STAR_FLAGS;
        self.swap_flags(ba, rj);
        self.version = to;
        self.edited = true;
    }

    /// Replace the u16 at `at` with what `f` makes of it.
    fn map_u16(&mut self, at: usize, f: impl Fn(u16) -> u16) {
        let value = f(u16_at(&self.data, at));
        put_u16(&mut self.data, at, value);
    }

    /// A profile's game version ([`PROFILE_VERSION`]).
    pub fn profile_version(&self, profile: usize) -> Version {
        if self.data[Self::profile(profile) + PROFILE_VERSION] == 0 {
            Version::BlackAce
        } else {
            Version::RedJoker
        }
    }

    /// Set a profile's game version: 0 for Black Ace, 1 for Red Joker.
    pub fn set_profile_version(&mut self, profile: usize, version: Version) {
        self.data[Self::profile(profile) + PROFILE_VERSION] = version.byte();
        self.edited = true;
    }

    /// A profile's White Card set number, as the save holds it.
    pub fn profile_white_card(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_WHITE_CARD]
    }

    /// Set a profile's White Card set number (0 the empty set).
    pub fn set_profile_white_card(&mut self, profile: usize, set: u8) {
        self.data[Self::profile(profile) + PROFILE_WHITE_CARD] = set;
        self.edited = true;
    }

    /// The folder screen's White Card switch (save +0xc94, 1 on, 0 off;
    /// RJ US ov112 `func_0202c62c` writes it, `func_0202c734` reads it):
    /// off, Mega Man's own White Card cards stay out of his folder
    /// (`func_0202c684`) while his set is kept. One switch for all folders.
    pub fn player_white_card_on(&self) -> bool {
        self.data[WHITE_CARD_ON] != 0
    }

    pub fn set_player_white_card_on(&mut self, on: bool) {
        self.data[WHITE_CARD_ON] = on as u8;
        self.edited = true;
    }

    /// A profile's number field, as the save holds it. Mega Man's online
    /// null matches are the small region's count the game shows
    /// ([`NULL_MATCHES`]), 0 when the small region doesn't read.
    pub fn profile_number(&self, profile: usize, field: ProfileNumber) -> u16 {
        if Self::is_small_null_matches(profile, field) {
            return self.small.as_ref().map_or(0, |small| small[NULL_MATCHES] as u16);
        }
        u16_at(&self.data, Self::profile(profile) + field.offset())
    }

    /// The most a profile's number field takes: [`MAX_NULL_MATCHES`] for
    /// Mega Man's online null matches, else [`ProfileNumber::max`].
    pub fn profile_number_max(profile: usize, field: ProfileNumber) -> u16 {
        if Self::is_small_null_matches(profile, field) {
            MAX_NULL_MATCHES
        } else {
            field.max()
        }
    }

    /// Set a profile's number field, capped at [`Save::profile_number_max`].
    /// Mega Man's online null matches go to the small region's count and
    /// its +0x5e copy (nothing when the small region doesn't read).
    pub fn set_profile_number(&mut self, profile: usize, field: ProfileNumber, value: u16) {
        let value = value.min(Self::profile_number_max(profile, field));
        if Self::is_small_null_matches(profile, field) {
            let Some(small) = self.small.as_mut() else {
                return;
            };
            small[NULL_MATCHES] = value as u8;
            self.small_edited = true;
        }
        put_u16(&mut self.data, Self::profile(profile) + field.offset(), value);
        self.edited = true;
    }

    /// Whether `field` of `profile` is Mega Man's online null matches, the
    /// count the small region keeps ([`NULL_MATCHES`]).
    fn is_small_null_matches(profile: usize, field: ProfileNumber) -> bool {
        profile == 0 && field == ProfileNumber::OnlineNullMatches
    }

    /// Whether the online match poweroff flag is set ([`ONLINE_POWEROFF`]),
    /// None when the small region doesn't read.
    pub fn online_poweroff(&self) -> Option<bool> {
        self.small.as_ref().map(|small| small[ONLINE_POWEROFF] != 0)
    }

    /// Set or clear the online match poweroff flag. Nothing when the small
    /// region doesn't read.
    pub fn set_online_poweroff(&mut self, on: bool) {
        self.edit_small(|small| small[ONLINE_POWEROFF] = on as u8);
    }

    /// Brother slot `slot`'s kind byte (1-6), see [`BrotherSlot`].
    pub fn brother_kind(&self, slot: usize) -> u8 {
        self.data[Self::brother_slot_at(slot)]
    }

    /// The Brother slots (1-6) whose kind byte is `kind` ([`SLOT_REAL_BROTHER`]
    /// ...), in slot order.
    pub fn slots_of_kind(&self, kind: u8) -> impl Iterator<Item = usize> + Clone + '_ {
        (1..=6).filter(move |&slot| self.brother_kind(slot) == kind)
    }

    fn brother_slot_at(slot: usize) -> usize {
        BROTHER_SLOTS + (slot - 1) * BROTHER_SLOT_SIZE
    }

    /// Where Brother slot `slot` (1-6) keeps what it holds: a server's
    /// number (u8) or an Opponent Noise item (u16).
    fn slot_holds_at(slot: usize) -> usize {
        Self::brother_slot_at(slot) + SLOT_HOLDS
    }

    /// What Brother slot `slot` (1-6) holds.
    pub fn brother_slot(&self, slot: usize) -> BrotherSlot {
        let at = Self::brother_slot_at(slot);
        match self.data[at] {
            SLOT_EMPTY => BrotherSlot::Empty,
            SLOT_PENDING => BrotherSlot::Pending,
            SLOT_REAL_BROTHER => BrotherSlot::Brother,
            SLOT_SERVER => BrotherSlot::Server(self.data[at + SLOT_HOLDS]),
            SLOT_OPPONENT_NOISE => BrotherSlot::OpponentNoise(
                u16_at(&self.data, at + SLOT_HOLDS).wrapping_sub(FIRST_OPPONENT_NOISE_ITEM) as usize,
            ),
            kind => BrotherSlot::Other(kind),
        }
    }

    fn set_flag(&mut self, flag: usize, on: bool) {
        let at = Self::flag_at(flag);
        let bits = u16_at(&self.data, at) & !(1 << (flag & 15)) | (on as u16) << (flag & 15);
        put_u16(&mut self.data, at, bits);
    }

    /// Swap game flags `a` and `b`.
    fn swap_flags(&mut self, a: usize, b: usize) {
        let (x, y) = (self.flag(a), self.flag(b));
        self.set_flag(a, y);
        self.set_flag(b, x);
    }

    /// Whether server `server` (1-56) is unlocked; the game's Brother
    /// screen only takes unlocked ones.
    pub fn server_unlocked(&self, server: u8) -> bool {
        (1..=NUM_SERVERS).contains(&server) && self.flag(SERVER_UNLOCKED_FLAG + server as usize)
    }

    /// Boss record `record`'s place (0x81 up) in a profile's boss times,
    /// if it has one.
    fn boss_time_index(record: u16) -> Option<usize> {
        (record as usize).checked_sub(rom::FIRST_BOSS_RECORD as usize).filter(|&i| i < NUM_BOSS_TIMES)
    }

    /// Where profile `profile`'s boss time `i` is.
    fn boss_time_at(profile: usize, i: usize) -> usize {
        Self::profile(profile) + PROFILE_BOSS_TIMES + 4 * i
    }

    /// Profile `profile`'s (0 Mega Man, 1-6 the Brother slots) time
    /// for boss `record` (0x81 up), [`NO_BOSS_TIME`] none.
    pub fn boss_time(&self, profile: usize, record: u16) -> u32 {
        match Self::boss_time_index(record) {
            Some(i) => u32_at(&self.data, Self::boss_time_at(profile, i)),
            None => NO_BOSS_TIME,
        }
    }

    pub fn set_boss_time(&mut self, profile: usize, record: u16, time: u32) {
        if let Some(i) = Self::boss_time_index(record) {
            put_u32(&mut self.data, Self::boss_time_at(profile, i), time);
            self.edited = true;
        }
    }

    /// The profiles whose times count (`func_02029a30`): Mega Man's, and
    /// the Brother slots holding a real Brother.
    pub fn boss_time_profiles(&self) -> Vec<usize> {
        std::iter::once(0).chain(self.slots_of_kind(SLOT_REAL_BROTHER)).collect()
    }

    /// The best time for boss `record` among [`Save::boss_time_profiles`]
    /// (`func_02029a10`), the one the Galaxy Advance's damage uses.
    pub fn best_boss_time(&self, record: u16) -> u32 {
        self.boss_time_profiles().into_iter().map(|p| self.boss_time(p, record)).min().unwrap_or(NO_BOSS_TIME)
    }

    /// Whether the Record screen lists a row: its game flag
    /// ([`rom::BossRecord::flag`]).
    pub fn boss_record_shown(&self, flag: u16) -> bool {
        self.flag(flag as usize)
    }

    pub fn set_boss_record_shown(&mut self, flag: u16, on: bool) {
        self.set_flag(flag as usize, on);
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

    /// Where Opponent Noise record `n` (0-7) starts: name, Noise form
    /// (+0x16), White Card set (+0x17).
    fn opponent_noise_at(n: usize) -> usize {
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

    /// The kind of slot to make, in [`Save::set_brother_kind`].
    fn kind_byte(kind: BrotherSlot) -> Option<u8> {
        match kind {
            BrotherSlot::Empty => Some(SLOT_EMPTY),
            BrotherSlot::Brother => Some(SLOT_REAL_BROTHER),
            BrotherSlot::Server(_) => Some(SLOT_SERVER),
            BrotherSlot::OpponentNoise(_) => Some(SLOT_OPPONENT_NOISE),
            BrotherSlot::Pending | BrotherSlot::Other(_) => None,
        }
    }

    /// The kind [`Save::set_brother_kind`] makes for kind byte `kind`, holding
    /// nothing yet (the setter picks the server or record): the inverse of
    /// [`Save::kind_byte`]. `None` for a kind only the game makes.
    pub fn settable_kind(kind: u8) -> Option<BrotherSlot> {
        match kind {
            SLOT_EMPTY => Some(BrotherSlot::Empty),
            SLOT_REAL_BROTHER => Some(BrotherSlot::Brother),
            SLOT_SERVER => Some(BrotherSlot::Server(0)),
            SLOT_OPPONENT_NOISE => Some(BrotherSlot::OpponentNoise(0)),
            _ => None,
        }
    }

    /// Change what kind of thing Brother slot `slot` (1-6) holds, and only
    /// that: the profile (shared by every kind: name, Noise, White Card,
    /// folder ...) stays as it is.
    /// - The slot's Brother card entry is marked used, or unused for an
    ///   empty slot.
    /// - An emptied slot's team byte goes to 0, so the Purpose its
    ///   profile keeps no longer counts.
    /// - A server slot leaving gives up its server's in-a-slot flag.
    /// - A new server slot takes the first server no other slot holds,
    ///   and its team byte goes to 0 (a server is in no team).
    /// - A new Opponent Noise slot holds no record until one is picked
    ///   ([`Save::set_brother_opponent_noise`]), which is when its
    ///   profile takes the record's values. Its team byte goes to 0: an
    ///   Opponent Noise is in no team, so its Purpose never counts. A
    ///   Noise form it can't have (none, Rogue) becomes Libra.
    /// - A new Brother is marked as one (+0x64, if 0), its team byte goes
    ///   to 1, and it joins the end of the Purpose Card's order if it
    ///   isn't in it.
    ///
    /// Only the kind of `kind` counts, not what it holds. Nothing changes
    /// when the slot is of that kind already, or for
    /// [`BrotherSlot::Pending`] and [`BrotherSlot::Other`], which only the
    /// game makes.
    pub fn set_brother_kind(&mut self, slot: usize, kind: BrotherSlot) {
        let Some(byte) = Self::kind_byte(kind) else {
            return;
        };
        if !(1..=6).contains(&slot) || self.brother_kind(slot) == byte {
            return;
        }
        let at = Self::brother_slot_at(slot);
        if let BrotherSlot::Server(server) = self.brother_slot(slot) {
            self.release_server(server);
        }
        self.data[at] = byte;
        match kind {
            BrotherSlot::Brother => {
                self.mark_brother(slot);
                self.set_profile_team_bonus(slot, true);
                let mut order = self.purpose_order();
                if !order.contains(&slot) {
                    order.push(slot);
                    self.set_purpose_order(&order);
                }
            }
            BrotherSlot::Server(_) => {
                let taken = self.servers_in_slots(slot);
                let server = (1..=NUM_SERVERS).find(|s| !taken.contains(s)).unwrap_or(1);
                self.data[at + SLOT_HOLDS] = server;
                self.set_flag(SERVER_IN_SLOT_FLAG + server as usize, true);
                self.set_profile_team_bonus(slot, false);
            }
            BrotherSlot::OpponentNoise(_) => {
                put_u16(&mut self.data, at + SLOT_HOLDS, NO_OPPONENT_NOISE);
                let profile = Self::profile(slot);
                self.set_profile_team_bonus(slot, false);
                if !OPPONENT_NOISE_FORMS.contains(&self.data[profile + PROFILE_NOISE]) {
                    self.data[profile + PROFILE_NOISE] = *OPPONENT_NOISE_FORMS.start();
                }
            }
            // An emptied slot keeps its profile, Purpose and place in the
            // card's order, and the game goes on counting that Purpose
            // while the team byte is set (it doesn't look at the slot):
            // out of the team, as a server or an Opponent Noise.
            BrotherSlot::Empty => self.set_profile_team_bonus(slot, false),
            _ => {}
        }
        let card = Self::brother_card_at(slot);
        if byte == SLOT_EMPTY {
            self.data[card..card + 4].fill(0);
        } else {
            put_u16(&mut self.data, card, BROTHER_CARD_BASE);
            self.data[card + 2] = 1;
        }
        self.edited = true;
    }

    /// Mark profile `profile` (1-6) as a Brother's (+0x64 = 1), unless it
    /// is marked already.
    fn mark_brother(&mut self, profile: usize) {
        let at = Self::profile(profile) + PROFILE_BROTHER_MARK;
        if self.data[at] == 0 {
            self.data[at] = 1;
        }
    }

    /// Where Brother slot `slot`'s (1-6) Brother card entry is
    /// ([`BROTHER_CARDS`]: ID base u16, then the on byte).
    fn brother_card_at(slot: usize) -> usize {
        BROTHER_CARDS + 4 * (slot - 1)
    }

    /// Whether Brother slot `slot` (1-6) has a Brother card entry
    /// ([`BROTHER_CARDS`], set for every kind but empty), so the folder
    /// screen can turn its card on or off.
    pub fn has_brother_card(&self, slot: usize) -> bool {
        (1..=6).contains(&slot) && u16_at(&self.data, Self::brother_card_at(slot)) != 0
    }

    /// The folder screen's switch for Brother slot `slot`'s card (entry
    /// +2, 1 on): off, the Brother card stays out of every folder (RJ US
    /// `func_0202c6fc`; ov112 writes it with `func_0202c618`).
    pub fn brother_card_on(&self, slot: usize) -> bool {
        self.has_brother_card(slot) && self.data[Self::brother_card_at(slot) + 2] != 0
    }

    pub fn set_brother_card_on(&mut self, slot: usize, on: bool) {
        if self.has_brother_card(slot) {
            self.data[Self::brother_card_at(slot) + 2] = on as u8;
            self.edited = true;
        }
    }

    /// Whether Brother slot `slot` (1-6) can be a server slot: it is one,
    /// or fewer than [`MAX_SERVER_SLOTS`] other slots are.
    pub fn server_slot_free(&self, slot: usize) -> bool {
        self.brother_kind(slot) == SLOT_SERVER
            || self.slots_of_kind(SLOT_SERVER).filter(|&s| s != slot).count() < MAX_SERVER_SLOTS
    }

    /// Whether Brother slot `slot` can be made a real Brother (kind 2) or
    /// an Opponent Noise (kind 4): it is one already, or Mega Man doesn't
    /// have Rogue Noise, which the game allows neither with.
    pub fn brother_slot_allowed(&self, slot: usize) -> bool {
        self.brother_or_opponent(slot) || self.profile_noise(0) != NOISE_ROGUE
    }

    /// Whether Brother slot `slot` holds a real Brother or an Opponent
    /// Noise: the two kinds whose profile the game reads, and the two a
    /// Rogue Mega Man can't have.
    pub fn brother_or_opponent(&self, slot: usize) -> bool {
        matches!(self.brother_kind(slot), SLOT_REAL_BROTHER | SLOT_OPPONENT_NOISE)
    }

    /// A copy of profile `profile` (0 Mega Man's, 1-6 a Brother slot's)
    /// for [`Save::paste_brother`]: the slot's kind and what it holds
    /// (Mega Man's as a real Brother's), then the whole profile.
    pub fn copy_brother(&self, profile: usize) -> Vec<u8> {
        let (kind, holds) = if profile == 0 {
            (SLOT_REAL_BROTHER, 0)
        } else {
            let at = Self::brother_slot_at(profile);
            (self.data[at], u16_at(&self.data, at + SLOT_HOLDS))
        };
        let mut copy = vec![kind, holds as u8, (holds >> 8) as u8, (profile == 0) as u8];
        let at = Self::profile(profile);
        copy.extend_from_slice(&self.data[at..at + PROFILE_SIZE]);
        copy
    }

    /// Whether [`Save::paste_brother`] can put `copy` in slot `slot`:
    /// Mega Man's profile (0), or a Brother slot, a server only while the
    /// slot can be one, a real Brother or Opponent Noise only while Mega
    /// Man isn't Rogue.
    pub fn can_paste_brother(&self, slot: usize, copy: &[u8]) -> bool {
        copy.len() == COPY_HEADER + PROFILE_SIZE
            && (slot == 0
                || (1..=6).contains(&slot)
                    && (copy[0] != SLOT_SERVER || self.server_slot_free(slot))
                    && (!matches!(copy[0], SLOT_REAL_BROTHER | SLOT_OPPONENT_NOISE) || self.brother_slot_allowed(slot)))
    }

    /// Write a copy's profile over profile `profile`, keeping the
    /// target's own fields at `kept` (offset, length) and the ones every
    /// paste keeps ([`PASTE_KEEPS`]).
    fn paste_profile(&mut self, profile: usize, copy: &[u8], kept: &[(usize, usize)]) {
        let at = Self::profile(profile);
        let kept: Vec<(usize, Vec<u8>)> = kept
            .iter()
            .chain(PASTE_KEEPS.iter())
            .map(|&(off, len)| (off, self.data[at + off..at + off + len].to_vec()))
            .collect();
        self.data[at..at + PROFILE_SIZE].copy_from_slice(&copy[COPY_HEADER..]);
        for (off, bytes) in kept {
            self.data[at + off..at + off + bytes.len()].copy_from_slice(&bytes);
        }
    }

    /// Paste a copy over Mega Man's own profile: everything but what is
    /// his alone, his player ID, game version, the Link Power fields the
    /// game recomputes (+0x60-0x63), the Brother mark and the team byte,
    /// and what every paste keeps ([`PASTE_KEEPS`]).
    fn paste_over_player(&mut self, copy: &[u8]) {
        self.paste_profile(
            0,
            copy,
            &[
                (PROFILE_PLAYER_ID, PLAYER_ID_SIZE),
                (PROFILE_VERSION, 1),
                (ProfileNumber::LinkPowerShown.offset(), 4),
                (PROFILE_BROTHER_MARK, 1),
                (PROFILE_TEAM_BONUS, 1),
            ],
        );
        self.edited = true;
    }

    /// Paste a [`Save::copy_brother`] copy into Brother slot `slot` (over
    /// Mega Man's profile with 0, see [`Save::paste_over_player`]): its
    /// kind ([`Save::set_brother_kind`]), then the whole profile, team byte
    /// included, but the slot keeps its own player ID (+0x454) and what
    /// every paste keeps ([`PASTE_KEEPS`]). A server
    /// or Opponent Noise record another slot holds isn't taken twice: the
    /// slot gets the first free server, or no record. A copy of Mega Man
    /// becomes a real Brother on his team. False, changing nothing, when
    /// [`Save::can_paste_brother`] says no.
    pub fn paste_brother(&mut self, slot: usize, copy: &[u8]) -> bool {
        if !self.can_paste_brother(slot, copy) {
            return false;
        }
        if slot == 0 {
            self.paste_over_player(copy);
            return true;
        }
        let holds = u16::from_le_bytes([copy[1], copy[2]]);
        let kind = Self::settable_kind(copy[0]);
        if let Some(kind) = kind {
            self.set_brother_kind(slot, kind);
        }
        self.paste_profile(slot, copy, &[(PROFILE_PLAYER_ID, PLAYER_ID_SIZE)]);
        if copy[3] != 0 {
            self.set_profile_team_bonus(slot, true);
            self.mark_brother(slot);
        }
        match self.brother_slot(slot) {
            BrotherSlot::Server(_) => {
                let server = holds as u8;
                if !self.servers_in_slots(slot).contains(&server) {
                    self.set_brother_server(slot, server);
                }
            }
            BrotherSlot::OpponentNoise(_) => {
                let n = holds.wrapping_sub(FIRST_OPPONENT_NOISE_ITEM) as usize;
                let free = self.opponent_noise(n).is_some() && !self.opponent_noise_in_slots(slot).contains(&n);
                let value = if free { holds } else { NO_OPPONENT_NOISE };
                put_u16(&mut self.data, Self::slot_holds_at(slot), value);
            }
            _ => {}
        }
        self.edited = true;
        true
    }

    /// The servers the Brother slots other than `slot` hold.
    pub fn servers_in_slots(&self, slot: usize) -> Vec<u8> {
        self.held_by_other_slots(slot, |held| match held {
            BrotherSlot::Server(server) => Some(server),
            _ => None,
        })
    }

    /// The Opponent Noise records the Brother slots other than `slot` hold.
    pub fn opponent_noise_in_slots(&self, slot: usize) -> Vec<usize> {
        self.held_by_other_slots(slot, |held| match held {
            BrotherSlot::OpponentNoise(n) => Some(n),
            _ => None,
        })
    }

    /// What `holds` finds in each Brother slot other than `slot`, in slot
    /// order.
    fn held_by_other_slots<T>(&self, slot: usize, holds: impl Fn(BrotherSlot) -> Option<T>) -> Vec<T> {
        (1..=6).filter(|&s| s != slot).filter_map(|s| holds(self.brother_slot(s))).collect()
    }

    /// Put server `server` (1-56) in server slot `slot`, moving the
    /// in-a-slot flag from its old server to it. Nothing changes unless
    /// the slot is a server slot and the server in range.
    pub fn set_brother_server(&mut self, slot: usize, server: u8) {
        let BrotherSlot::Server(old) = self.brother_slot(slot) else {
            return;
        };
        if !(1..=NUM_SERVERS).contains(&server) || old == server {
            return;
        }
        self.release_server(old);
        self.data[Self::slot_holds_at(slot)] = server;
        self.set_flag(SERVER_IN_SLOT_FLAG + server as usize, true);
        self.edited = true;
    }

    /// Clear server `server`'s in-a-slot flag, if it is a server (1-56).
    fn release_server(&mut self, server: u8) {
        if (1..=NUM_SERVERS).contains(&server) {
            self.set_flag(SERVER_IN_SLOT_FLAG + server as usize, false);
        }
    }

    /// Put Opponent Noise record `n` in Opponent Noise slot `slot` the
    /// way the game does (`func_02028ed8`): the profile takes the record's
    /// name, Noise form and White Card, and Mega Man's game version; the
    /// rest of it stays. Nothing changes unless the slot is an Opponent
    /// Noise slot and the record owned.
    pub fn set_brother_opponent_noise(&mut self, slot: usize, n: usize) {
        if !matches!(self.brother_slot(slot), BrotherSlot::OpponentNoise(_)) || self.opponent_noise(n).is_none() {
            return;
        }
        let profile = Self::profile(slot);
        let from = Self::opponent_noise_at(n);
        self.data.copy_within(from..from + OPPONENT_NOISE_NAME, profile);
        self.data[profile + PROFILE_NOISE] = self.data[from + OPPONENT_NOISE_NAME];
        self.data[profile + PROFILE_WHITE_CARD] = self.data[from + OPPONENT_NOISE_NAME + 1];
        self.data[profile + PROFILE_VERSION] = self.data[PROFILES + PROFILE_VERSION];
        put_u16(&mut self.data, Self::slot_holds_at(slot), FIRST_OPPONENT_NOISE_ITEM + n as u16);
        self.edited = true;
    }

    /// A profile's Purpose (0-9, [`NO_PURPOSE`] none).
    pub fn profile_purpose(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_PURPOSE]
    }

    /// Set a profile's Purpose; numbers past [`NO_PURPOSE`] are dropped.
    pub fn set_profile_purpose(&mut self, profile: usize, purpose: u8) {
        if purpose <= NO_PURPOSE {
            self.data[Self::profile(profile) + PROFILE_PURPOSE] = purpose;
            self.edited = true;
        }
    }

    /// The Purpose Card's profiles, in order (up to the end mark).
    pub fn purpose_order(&self) -> Vec<usize> {
        self.data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES]
            .iter()
            .take_while(|&&p| p != PURPOSE_ORDER_END)
            .map(|&p| p as usize)
            .collect()
    }

    /// Write the Purpose Card's order: `order`'s profiles, each once, then
    /// the end mark.
    pub fn set_purpose_order(&mut self, order: &[usize]) {
        let mut seen = [false; NUM_PROFILES];
        let mut bytes = [PURPOSE_ORDER_END; NUM_PROFILES];
        let mut n = 0;
        for &p in order {
            if p < NUM_PROFILES && !std::mem::replace(&mut seen[p], true) {
                bytes[n] = p as u8;
                n += 1;
            }
        }
        self.data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES].copy_from_slice(&bytes);
        self.edited = true;
    }

    /// The Purpose Card's bonuses the way the game builds them
    /// (`Purposes_BuildStats`, RJ US `0x02034dfc`): the counting profiles'
    /// Purposes in the card's order, so of the abilities that share a group
    /// (Charge Shot, barrier, panel) the last one stays.
    pub fn purpose_bonuses(&self) -> PurposeBonuses {
        self.purpose_bonuses_with(
            |purpose| PURPOSE_ABILITIES.get(purpose as usize).map(|a| a.to_vec()),
            &PurposeLimits::default(),
        )
    }

    /// [`Save::purpose_bonuses`] with each Purpose's abilities taken from
    /// `abilities_of` (the cart's `gPurposeTable`), adding up and
    /// stopping as `limits` says (the cart's code).
    pub fn purpose_bonuses_with(
        &self,
        abilities_of: impl Fn(u8) -> Option<Vec<u16>>,
        limits: &PurposeLimits,
    ) -> PurposeBonuses {
        let mut out = PurposeBonuses::default();
        for profile in self.purpose_order() {
            let Some(abilities) = abilities_of(self.profile_purpose(profile)) else {
                continue;
            };
            if !self.on_players_team(profile) {
                continue;
            }
            for &a in abilities.iter() {
                match a {
                    // As the game: the byte goes up, then is cut to the cap.
                    0x3884 | 0x3885 => {
                        let step = limits.turn_steps[(a - 0x3884) as usize];
                        out.finalize_turns = out.finalize_turns.wrapping_add(step).min(limits.turn_cap);
                    }
                    0x3886 => out.access_lv = out.access_lv.wrapping_add(limits.access_step).min(limits.access_cap),
                    _ if PURPOSE_CHARGE_SHOTS.contains(&a) => out.charge_shot = Some(a),
                    _ if PURPOSE_BARRIERS.contains(&a) => out.barrier = Some(a),
                    _ if PURPOSE_PANELS.contains(&a) => out.panel = Some(a),
                    _ => {
                        let kind = a.wrapping_sub(PURPOSE_STARS) as usize;
                        if let Some(stars) = out.attack_stars.get_mut(kind) {
                            *stars = stars.wrapping_add(limits.star_steps[kind]).min(limits.star_caps[kind]);
                        }
                    }
                }
            }
        }
        out
    }

    /// The Noise Card switch ([`NOISE_ENABLED`] bit 0).
    pub fn noise_cards_on(&self) -> bool {
        noise_cards_on_in(&self.data)
    }

    pub fn set_noise_cards_on(&mut self, on: bool) {
        self.data[NOISE_ENABLED] = self.data[NOISE_ENABLED] & !1 | on as u8;
        self.edited = true;
    }

    /// The Purpose Card switch ([`NOISE_ENABLED`] bit 1).
    pub fn purposes_on(&self) -> bool {
        self.data[NOISE_ENABLED] & PURPOSES_ENABLED_BIT != 0
    }

    pub fn set_purposes_on(&mut self, on: bool) {
        let bit = if on { PURPOSES_ENABLED_BIT } else { 0 };
        self.data[NOISE_ENABLED] = self.data[NOISE_ENABLED] & !PURPOSES_ENABLED_BIT | bit;
        self.edited = true;
    }

    /// A Brother's team byte (+0x6d): set when the other player sent the
    /// profile with team bonuses on; one of the tests of
    /// [`Save::on_players_team`].
    pub fn profile_team_bonus(&self, profile: usize) -> bool {
        self.data[Self::profile(profile) + PROFILE_TEAM_BONUS] != 0
    }

    /// Set a Brother's team byte to 1, or 0.
    pub fn set_profile_team_bonus(&mut self, profile: usize, on: bool) {
        self.data[Self::profile(profile) + PROFILE_TEAM_BONUS] = on as u8;
        self.edited = true;
    }

    /// A profile's team emblem as stored: its palette then its tiles
    /// (0x3e0 bytes).
    pub fn profile_emblem_bytes(&self, profile: usize) -> &[u8] {
        let at = Self::profile(profile) + PROFILE_EMBLEM;
        &self.data[at..at + EMBLEM_PALETTE_LEN + EMBLEM_TILES_LEN]
    }

    /// A profile's team emblem, [`EMBLEM_SIZE`] RGBA pixels row by row,
    /// color 0 transparent.
    pub fn profile_emblem_rgba(&self, profile: usize) -> Vec<u8> {
        let bytes = self.profile_emblem_bytes(profile);
        let (palette, tiles) = bytes.split_at(EMBLEM_PALETTE_LEN);
        let (w, h) = EMBLEM_SIZE;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let (tile, i) = emblem_tile_at(x, y);
                let byte = tiles[tile * 32 + (i / 2) as usize];
                let index = if i % 2 == 0 { byte & 0xf } else { byte >> 4 } as usize;
                let c = u16::from_le_bytes([palette[2 * index], palette[2 * index + 1]]);
                let five = |v: u16| ((v & 0x1f) as u32 * 255 / 31) as u8;
                out.extend([five(c), five(c >> 5), five(c >> 10), if index == 0 { 0 } else { 255 }]);
            }
        }
        out
    }

    /// Write `rgba` ([`EMBLEM_SIZE`] RGBA pixels row by row) as a
    /// profile's team emblem ([`encode_emblem`]) and mark it as set by
    /// hand so the game keeps it. Nothing is written when the picture
    /// doesn't fit.
    pub fn set_profile_emblem_rgba(&mut self, profile: usize, rgba: &[u8]) -> Result<(), EmblemError> {
        let bytes = encode_emblem(rgba)?;
        let at = Self::profile(profile) + PROFILE_EMBLEM;
        self.data[at..at + bytes.len()].copy_from_slice(&bytes);
        self.set_profile_logo(profile, 0);
        self.edited = true;
        Ok(())
    }

    /// A profile's team logo number (+0x18): 0 for its own picture,
    /// 1-10 for a team's logo from the cart.
    pub fn profile_logo(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_LOGO]
    }

    /// Set a profile's team logo number and mark it as set by hand, as
    /// the game's logo pick does (`func_020284e4`), so it isn't refilled
    /// from the team's default. The save's own picture is kept.
    pub fn set_profile_logo(&mut self, profile: usize, logo: u8) {
        self.data[Self::profile(profile) + PROFILE_LOGO] = logo;
        self.data[Self::profile(profile) + PROFILE_CUSTOM] |= CUSTOM_EMBLEM;
        self.edited = true;
    }

    /// The real Brothers (slot kind 2) not on Mega Man's team by their
    /// own marks: the team byte, or a team name other than his.
    pub fn brothers_off_team(&self) -> Vec<usize> {
        let team = self.profile_text(0, ProfileText::Team);
        self.slots_of_kind(SLOT_REAL_BROTHER)
            .filter(|&slot| {
                !self.profile_team_bonus(slot)
                    || self.profile_text(slot, ProfileText::Team) != team
            })
            .collect()
    }

    /// Put every real Brother on Mega Man's team: team byte set, his team
    /// name. Opponent Noise and server slots stay in no team.
    pub fn put_brothers_on_team(&mut self) {
        let team = self.profile_text(0, ProfileText::Team);
        for slot in self.brothers_off_team() {
            self.set_profile_team_bonus(slot, true);
            self.set_profile_text(slot, ProfileText::Team, &team);
        }
    }

    /// Whether a profile's Purpose counts, as the game tests it
    /// (`Profiles_IsActive`, RJ US `0x02029a6c`): Mega Man's always does; a
    /// Brother's when team bonuses are on, its team bonus byte is set, and
    /// its team name is Mega Man's (not empty).
    pub fn on_players_team(&self, profile: usize) -> bool {
        if profile == 0 {
            return true;
        }
        let team = self.profile_text(0, ProfileText::Team);
        u16_at(&self.data, TEAM_FLAG) & 0x8000 != 0
            && self.profile_team_bonus(profile)
            && !team.is_empty()
            && self.profile_text(profile, ProfileText::Team) == team
    }

    /// The folder's default card slot, `None` if unset (or not a slot).
    pub fn folder_default(&self, folder: usize) -> Option<usize> {
        let slot = self.data[Self::folder_at(folder) + FOLDER_DEFAULT] as usize;
        (slot < FOLDER_SIZE).then_some(slot)
    }

    pub fn set_folder_default(&mut self, folder: usize, slot: Option<usize>) {
        self.data[Self::folder_at(folder) + FOLDER_DEFAULT] = slot.map_or(NO_SLOT, |s| s as u8);
        self.edited = true;
    }

    /// The folder's tag card pair, `None` unless both are slots.
    pub fn folder_tags(&self, folder: usize) -> Option<[usize; 2]> {
        let at = Self::folder_at(folder) + FOLDER_TAGS;
        let [a, b] = [self.data[at] as usize, self.data[at + 1] as usize];
        (a < FOLDER_SIZE && b < FOLDER_SIZE).then_some([a, b])
    }

    pub fn set_folder_tags(&mut self, folder: usize, slots: Option<[usize; 2]>) {
        let at = Self::folder_at(folder) + FOLDER_TAGS;
        let [a, b] = slots.map_or([NO_SLOT; 2], |t| t.map(|s| s as u8));
        self.data[at] = a;
        self.data[at + 1] = b;
        self.edited = true;
    }

    /// Whether the game uses the tag cards: only with Gemini Noise, Mega
    /// Man's own profile's form.
    pub fn tags_in_use(&self) -> bool {
        self.profile_noise(0) == GEMINI_NOISE
    }

    /// Where folder `folder` (0-3) starts: its name, then its cards, tags
    /// and default card.
    fn folder_at(folder: usize) -> usize {
        FOLDERS + folder * FOLDER_STRIDE
    }

    /// A card's place in the save, in one of the folders or a Brother's.
    fn folder_card_at(folder: usize, slot: usize) -> usize {
        match folder.checked_sub(FIRST_BROTHER_FOLDER) {
            Some(brother) => Self::profile(brother + 1) + PROFILE_FOLDER + slot * 2,
            None => Self::folder_at(folder) + FOLDER_CARDS + slot * 2,
        }
    }

    pub fn folder_card(&self, folder: usize, slot: usize) -> u16 {
        u16_at(&self.data, Self::folder_card_at(folder, slot))
    }

    pub fn set_folder_card(&mut self, folder: usize, slot: usize, card: u16) {
        put_u16(&mut self.data, Self::folder_card_at(folder, slot), card);
        self.edited = true;
    }

    /// How many of a card the card list holds (0 for a card past it).
    pub fn card_count(&self, card: usize) -> usize {
        if card >= NUM_LISTED_CARDS {
            return 0;
        }
        self.data[card_entry(card)] as usize
    }

    /// Whether an entry's check byte matches its count. The game clears
    /// the list's clean flag when it finds one that doesn't. True while
    /// no cart has given the keys: there's no telling.
    pub fn card_count_valid(&self, card: usize) -> bool {
        card >= NUM_LISTED_CARDS
            || card_key(card).is_none_or(|key| {
                self.data[card_entry(card) + 1] == key ^ self.data[card_entry(card)]
            })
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
        let entry = card_entry(card);
        let old = (self.data[entry], self.data[entry + 1]);
        if count > 0 && self.data[entry] == 0 && u16_at(&self.data, entry + 2) == 0 {
            let order = u16_at(&self.data, CARD_LIST);
            put_u16(&mut self.data, entry + 2, order);
            put_u16(&mut self.data, CARD_LIST, order.wrapping_sub(1));
        }
        self.data[entry] = count;
        self.data[entry + 1] = check_byte(card_key(card), old, count);
        if count > 0 {
            self.give_owner_key(card);
        }
        self.edited = true;
    }

    /// Give a card the order counter's value (`CardList_SetOrder`).
    fn stamp_card_order(&mut self, card: usize) {
        if card == 0 || card >= NUM_LISTED_CARDS {
            return;
        }
        let order = u16_at(&self.data, CARD_LIST);
        put_u16(&mut self.data, card_entry(card) + 2, order);
        put_u16(&mut self.data, CARD_LIST, order.saturating_sub(1));
    }

    /// Arrange the Card Box, which opens in ascending order values, as
    /// the game does when it leaves the folder screen
    /// (`func_ov112_0216a0b8`): the order counter starts over, the four
    /// folders' cards take the highest values, then `box_cards` from
    /// last to first.
    pub fn arrange_card_box(&mut self, box_cards: &[usize]) {
        put_u16(&mut self.data, CARD_LIST, 0xffff);
        for folder in 0..NUM_FOLDERS {
            for slot in 0..FOLDER_SIZE {
                self.stamp_card_order(self.folder_card(folder, slot) as usize);
            }
        }
        for &card in box_cards.iter().rev() {
            self.stamp_card_order(card);
        }
        self.edited = true;
    }

    /// What the game stores when it gives a distribution card ([`OWNED_CARDS`]):
    /// the owner key for this save's player ID, and the flag. Nothing for
    /// other cards.
    fn give_owner_key(&mut self, card: usize) {
        if let Some(key) = self.owner_key(card) {
            put_u32(&mut self.data, Self::owner_key_at(card), key as u32);
            self.set_flag(FLAG_DISTRIBUTION_CARD, true);
        }
    }

    /// The owner key a distribution card needs in this save: the player
    /// ID's bytes summed and inverted, plus the card's constant.
    fn owner_key(&self, card: usize) -> Option<u16> {
        let (_, constant) = OWNED_CARDS.iter().find(|(c, _)| *c == card)?;
        let sum = self.data[PLAYER_ID..PLAYER_ID + PLAYER_ID_SIZE]
            .iter()
            .fold(0u16, |s, &b| s.wrapping_add(b as u16));
        Some((!sum).wrapping_add(*constant))
    }

    /// Where distribution card `card`'s owner key (u32) is ([`OWNED_CARDS`]).
    fn owner_key_at(card: usize) -> usize {
        OWNER_KEYS + 4 * (card - OWNED_CARDS[0].0)
    }

    /// Whether a distribution card's owner key matches this save (the
    /// game's `CardOwnerKey_Check`); `None` for other cards.
    pub fn owner_key_valid(&self, card: usize) -> Option<bool> {
        let key = self.owner_key(card)?;
        Some(u32_at(&self.data, Self::owner_key_at(card)) == key as u32)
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

    /// The battle camera mode as saved: 0 Normal, 1 Side, 2 Off; anything
    /// else is out of the game's range (the battle treats it as Normal).
    pub fn battle_camera(&self) -> u8 {
        self.data[BATTLE_CAMERA]
    }

    /// Set it, one of the [`NUM_CAMERA_MODES`] modes.
    pub fn set_battle_camera(&mut self, mode: u8) {
        if mode < NUM_CAMERA_MODES {
            self.data[BATTLE_CAMERA] = mode;
            self.edited = true;
        }
    }

    /// How many of item list 2's item `n` (item 0x1000 + n; see
    /// [`MR_HERTZ`], [`NOISE_FRAG`]) the save holds.
    pub fn key_item_count(&self, n: usize) -> u8 {
        self.data[KEY_ITEMS + n]
    }

    /// Set it, at most [`MAX_KEY_ITEM_COUNT`] as the game keeps it.
    pub fn set_key_item_count(&mut self, n: usize, count: u8) {
        self.data[KEY_ITEMS + n] = count.min(MAX_KEY_ITEM_COUNT);
        self.edited = true;
    }

    /// How many of Sub Card `n` (0-5: SmEnrgy, LrgEnrgy, D.Enrgy,
    /// Unlocker, Cloaker, SrchEye) the save holds.
    pub fn sub_card_count(&self, n: usize) -> u8 {
        if n < NUM_SUB_CARDS { self.data[SUB_CARD_LIST + n] } else { 0 }
    }

    /// Set how many of Sub Card `n` the save holds (at most 99), moving
    /// the count total at +0x760 by as much, as `ItemList4_SetCount`
    /// does, so the list check doesn't change.
    pub fn set_sub_card_count(&mut self, n: usize, count: u8) {
        if n >= NUM_SUB_CARDS {
            return;
        }
        let count = count.min(MAX_SUB_CARD_COUNT);
        let old = self.data[SUB_CARD_LIST + n] as u32;
        let total = u32_at(&self.data, SUB_CARD_LIST_TOTAL);
        put_u32(&mut self.data, SUB_CARD_LIST_TOTAL, (total + count as u32).saturating_sub(old));
        self.data[SUB_CARD_LIST + n] = count;
        self.edited = true;
    }

    fn sub_card_sum(&self) -> u32 {
        self.data[SUB_CARD_LIST..SUB_CARD_LIST + SUB_CARD_LIST_COUNTS].iter().map(|c| *c as u32).sum()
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

impl save::Save for Save {
    fn to_sram_dump(&self) -> Vec<u8> {
        // The flags say what a setter touched; a setter that forgets its
        // flag would have its edit dropped without a trace (Folder DEF and
        // tag cards did), so what differs from the file as read counts too.
        let read = read_file(&self.flash, self.file);
        let edited = self.edited || read.as_ref().is_some_and(|(data, _)| *data != self.data);
        let small_edited = self.small_edited || read.as_ref().is_some_and(|(_, small)| *small != self.small);
        if !edited && !small_edited {
            return self.flash.clone();
        }
        let mut flash = self.flash.clone();
        if edited {
            if let Some(region) = Region::read(&flash, FILE_REGIONS[self.file]) {
                write_bank(&mut flash, &region, &self.data, true);
            }
        }
        if let (true, Some(small)) = (small_edited, self.small.as_ref()) {
            // Raw, as the game stores it.
            if let Some(region) = Region::read(&flash, SMALL_REGIONS[self.file]) {
                write_bank(&mut flash, &region, small, false);
            }
        }
        flash
    }

    /// A match always boots DATA01 (the walk picks its row on the file
    /// select), so a picked DATA02 is written into DATA01's place, its
    /// small region too. The file on disk keeps both as they are.
    fn session_sram_dump(&self) -> Vec<u8> {
        let mut flash = self.to_sram_dump();
        if self.file == 0 {
            return flash;
        }
        // An erased DATA01 gets its region headers back first.
        if let Some(region) = region_or_copy(&mut flash, FILE_REGIONS[0], FILE_REGIONS[self.file]) {
            write_bank(&mut flash, &region, &self.data, true);
        }
        if let Some(small) = self.small.as_ref() {
            if let Some(region) = region_or_copy(&mut flash, SMALL_REGIONS[0], SMALL_REGIONS[self.file]) {
                write_bank(&mut flash, &region, small, false);
            }
        }
        flash
    }

    /// The dump as loaded with `file` erased, the last one too: the
    /// headers keep the version tag, so the dump still opens.
    fn erase_file(&self, file: usize) -> Option<Vec<u8>> {
        self.files().get(file).copied()?.then(|| erase_file(&self.flash, file))
    }

    /// Another SF3 dump of the same version: the build tag is the
    /// version, and either region's cart writes the same one.
    fn can_copy_into(&self, dst: &(dyn save::Save + Send + Sync)) -> bool {
        dst.as_any().downcast_ref::<Save>().is_some_and(|dst| dst.version == self.version)
    }

    fn copy_file_into(&self, file: usize, dst: &(dyn save::Save + Send + Sync), dst_file: usize) -> Option<Vec<u8>> {
        if !self.can_copy_into(dst) || dst_file >= FILE_REGIONS.len() {
            return None;
        }
        let dst = dst.as_any().downcast_ref::<Save>()?;
        copy_file(&self.flash, file, &dst.flash, dst_file)
    }

    fn can_convert(&self) -> bool {
        true
    }

    /// The card `file` leads with in the save picker
    /// ([`Save::lead_card`]).
    fn picker_icon_id(&self, file: usize) -> Option<u32> {
        let cards = crate::picker_cards::cards()?;
        let card = if file == self.file {
            Save::lead_card(&self.data, &cards)
        } else {
            Save::lead_card(&read_file(&self.flash, file)?.0, &cards)
        };
        card.map(u32::from)
    }

    /// The dump as loaded, made the other version's ([`convert_version`]).
    fn converted(&self, keep_version_cards: bool) -> Option<Vec<u8>> {
        let to = match self.version {
            Version::RedJoker => Version::BlackAce,
            Version::BlackAce => Version::RedJoker,
        };
        convert_version(&self.flash, to, keep_version_cards)
    }

    fn files(&self) -> Vec<bool> {
        (0..FILE_REGIONS.len()).map(|f| read_file(&self.flash, f).is_some()).collect()
    }

    fn selected_file(&self) -> usize {
        self.file
    }

    fn select_file(&mut self, file: usize) -> bool {
        if file == self.file {
            return true;
        }
        let Some((data, small)) = (file < FILE_REGIONS.len()).then(|| read_file(&self.flash, file)).flatten() else {
            return false;
        };
        self.file = file;
        self.data = data;
        self.small = small;
        self.edited = false;
        self.small_edited = false;
        self.card_list_before_fix = None;
        true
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

    fn max_hp(&self, _assets: &dyn sango_gamesupport_common_dataview::rom::Assets) -> u16 {
        self.save.max_hp()
    }

    /// The game's folder rules (RE notes `docs/save.md`, `Folder_CheckSlot`):
    /// five copies of a Standard card, one of each Mega and Giga card, five
    /// Megas and one Giga, plus the bonuses from the equipped abilities,
    /// Noise Cards and Noise Hand ([`Save::class_bonuses`]). An uneditable
    /// folder isn't checked ([`save::ChipsView::folder_checked`]).
    fn folder_limits(&self, assets: &dyn sango_gamesupport_common_dataview::rom::Assets) -> save::FolderLimits {
        let cards: Vec<&rom::NoiseCard> = match assets.underlying_any().downcast_ref::<rom::Assets>() {
            Some(cart) => equipped_noise_cards(&self.save.data, cart),
            None => vec![],
        };
        let (mega, giga) = self.save.class_bonuses(&cards);
        save::FolderLimits {
            mega_limit: Some(5 + mega),
            giga_limit: Some(1 + giga),
            // A mod's card type allows copies like a Standard card (its
            // own folder limit still applies) or one, like a Mega.
            max_copies: |card| match card.class() {
                sango_gamesupport_common_dataview::rom::ChipClass::Mega
                | sango_gamesupport_common_dataview::rom::ChipClass::Giga => 1,
                sango_gamesupport_common_dataview::rom::ChipClass::Custom => {
                    // Never past the type's folder limit: one card that
                    // fills it is at its own limit too.
                    match card.card_type() {
                        Some(t) if t.copies => t.copy_limit.unwrap_or(5).min(t.folder_limit.unwrap_or(usize::MAX)),
                        _ => 1,
                    }
                }
                sango_gamesupport_common_dataview::rom::ChipClass::Standard => 5,
            },
            reg_tag_standard_only: true,
            card_type_limits: true,
            ..Default::default()
        }
    }

    /// A Brother's folder is held to what a legit player can reach, not
    /// to this save's bonuses.
    fn limits_of_folder(
        &self,
        assets: &dyn sango_gamesupport_common_dataview::rom::Assets,
        folder_idx: usize,
    ) -> save::FolderLimits {
        let mut limits = self.folder_limits(assets);
        if (FIRST_BROTHER_FOLDER..ALL_FOLDERS).contains(&folder_idx) {
            let usage = sango_gamesupport_common_dataview::build::FolderUsage::scan(self.save, assets, folder_idx);
            let (mega, giga) = legit_class_limits(usage.mega, usage.giga);
            limits.mega_limit = Some(mega);
            limits.giga_limit = Some(giga);
            limits.class_limit_choices = open_class_limits(usage.mega, usage.giga);
            // The Brother's Gigas are their own version's.
            if let Some(cart) = assets.underlying_any().downcast_ref::<rom::Assets>() {
                let version = self.save.profile_version(folder_idx - FIRST_BROTHER_FOLDER + 1).byte();
                limits.legal_ids = Some((0..assets.num_chips()).map(|id| cart.card_is_legal_for(id, version)).collect());
            }
        }
        limits
    }

    /// A folder marked as a Transformation Archive folder isn't checked:
    /// either version's cards, and the ones the game never gives out
    /// (owner, 2026-12-16).
    fn unchecked_legal_ids(&self, assets: &dyn sango_gamesupport_common_dataview::rom::Assets) -> Option<Vec<bool>> {
        let cart = assets.underlying_any().downcast_ref::<rom::Assets>()?;
        Some((0..assets.num_chips()).map(|id| cart.card_exists(id)).collect())
    }
}

/// The two best legit Mega and Giga limits, while a folder with `megas`
/// and `gigas` fits both.
fn open_class_limits(megas: usize, gigas: usize) -> Option<[(usize, usize); 2]> {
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

struct ChipsView<S> {
    save: S,
}

impl<S: std::ops::Deref<Target = Save>> ChipsView<S> {
    /// The archive whose cards `folder_index` shows: a folder's own index
    /// while it holds one, not its own-cards index.
    fn archive_shown(&self, folder_index: usize) -> Option<&'static rom::Archive> {
        match view_folder(folder_index) {
            (folder, false) => self.save.folder_archive_loaded(folder),
            (_, true) => None,
        }
    }

    /// The save folder `folder_index` writes to, unless it shows an
    /// archive's cards or names none.
    fn writable(&self, folder_index: usize) -> Option<usize> {
        let (folder, own) = view_folder(folder_index);
        let in_range = if own { folder < NUM_ARCHIVE_FOLDERS } else { folder < ALL_FOLDERS };
        (in_range && self.archive_shown(folder_index).is_none()).then_some(folder)
    }
}

impl<S: std::ops::Deref<Target = Save>> save::ChipsView for ChipsView<S> {
    /// Mega Man's 4, the 6 Brothers', then Folders 1-3's own cards
    /// ([`FIRST_OWN_CARDS_FOLDER`]).
    fn num_folders(&self) -> usize {
        ALL_FOLDERS + NUM_ARCHIVE_FOLDERS
    }

    fn folder_size(&self) -> usize {
        FOLDER_SIZE
    }

    fn equipped_folder_index(&self) -> usize {
        self.save.equipped_folder()
    }

    /// Not while the folder's uneditable flag is set.
    fn folder_checked(&self, folder_index: usize) -> bool {
        let (folder, _) = view_folder(folder_index);
        folder >= NUM_FOLDERS || self.save.folder_checked(folder)
    }

    /// The default card.
    /// An archive has none (the game sets its working copy's to 0xff).
    fn regular_chip_index(&self, folder_index: usize) -> Option<Option<usize>> {
        let (folder, _) = view_folder(folder_index);
        (folder < NUM_FOLDERS)
            .then(|| self.archive_shown(folder_index).map_or(self.save.folder_default(folder), |_| None))
    }

    /// The tag cards, shown only while the game uses them (Gemini Noise).
    fn tag_chip_indexes(&self, folder_index: usize) -> Option<Option<[usize; 2]>> {
        let (folder, _) = view_folder(folder_index);
        (folder < NUM_FOLDERS && self.save.tags_in_use())
            .then(|| self.archive_shown(folder_index).map_or(self.save.folder_tags(folder), |_| None))
    }

    /// A folder holding an archive shows the archive's cards, as the game
    /// uses them; its own-cards index shows the save's.
    fn chip(&self, folder_index: usize, chip_index: usize) -> Option<save::Chip> {
        let (folder, _) = view_folder(folder_index);
        if folder_index >= ALL_FOLDERS + NUM_ARCHIVE_FOLDERS || chip_index >= FOLDER_SIZE {
            return None;
        }
        let id = match self.archive_shown(folder_index) {
            Some(archive) => archive.cards[chip_index],
            None => self.save.folder_card(folder, chip_index),
        };
        match id {
            0 | 0xffff => None,
            id => Some(save::Chip { id: id as usize }),
        }
    }

    /// The card list counts the copies in the save's four folders too;
    /// the Card Box shows what's left (`func_ov112_02166e10`).
    fn box_counts(&self) -> Vec<usize> {
        let mut counts: Vec<usize> = (0..NUM_LISTED_CARDS).map(|card| self.save.card_count(card)).collect();
        // The save's own cards, under an archive too.
        for folder in 0..NUM_FOLDERS {
            for slot in 0..FOLDER_SIZE {
                let id = self.save.folder_card(folder, slot) as usize;
                if let (false, Some(count)) = (id == 0 || id == 0xffff, counts.get_mut(id)) {
                    *count = count.saturating_sub(1);
                }
            }
        }
        counts
    }

    /// The folder screen's "+n" ([`Save::card_attack_bonus`]), in Mega
    /// Man's own folders only: the Brothers' cards go by their abilities.
    fn attack_bonus(
        &self,
        assets: &dyn sango_gamesupport_common_dataview::rom::Assets,
        folder_index: usize,
        id: usize,
    ) -> u32 {
        match assets.underlying_any().downcast_ref::<rom::Assets>() {
            Some(cart) if view_folder(folder_index).0 < NUM_FOLDERS => self.save.card_attack_bonus(cart, id),
            _ => 0,
        }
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

    /// Not while an archive's cards are shown: they're the ROM's.
    fn set_chip(&mut self, folder_index: usize, chip_index: usize, chip: save::Chip) -> bool {
        let Some(folder) = self.writable(folder_index) else {
            return false;
        };
        if chip_index >= FOLDER_SIZE || chip.id > u16::MAX as usize {
            return false;
        }
        self.save.set_folder_card(folder, chip_index, chip.id as u16);
        true
    }

    /// An empty slot holds 0. The editor only saves a short folder when
    /// it's marked uneditable; how the game reads the gaps there is
    /// untested. A tag pair on the slot goes with it,
    /// even while the tags are hidden (not Gemini), so it can't pass to
    /// the card put there next.
    fn clear_chip(&mut self, folder_index: usize, chip_index: usize) -> bool {
        let Some(folder) = self.writable(folder_index) else {
            return false;
        };
        if chip_index >= FOLDER_SIZE {
            return false;
        }
        self.save.set_folder_card(folder, chip_index, 0);
        if folder < NUM_FOLDERS && self.save.folder_tags(folder).is_some_and(|t| t.contains(&chip_index)) {
            self.save.set_folder_tags(folder, None);
        }
        true
    }

    fn set_regular_chip_index(&mut self, folder_index: usize, chip_index: Option<usize>) -> bool {
        let Some(folder) = self.writable(folder_index).filter(|&f| f < NUM_FOLDERS) else {
            return false;
        };
        if chip_index.is_some_and(|s| s >= FOLDER_SIZE) {
            return false;
        }
        self.save.set_folder_default(folder, chip_index);
        true
    }

    /// `None` clears the pair. A folder rewrite clears it while the tags
    /// are hidden too: they'd no longer follow their cards.
    fn set_tag_chip_indexes(&mut self, folder_index: usize, chip_indexes: Option<[usize; 2]>) -> bool {
        let Some(folder) = self.writable(folder_index).filter(|&f| f < NUM_FOLDERS) else {
            return false;
        };
        if chip_indexes.is_some_and(|t| t.iter().any(|&s| s >= FOLDER_SIZE)) {
            return false;
        }
        self.save.set_folder_tags(folder, chip_indexes);
        true
    }

    /// Only the cards with copies left outside the folders are in the box.
    fn arrange_box(&mut self, chips: &[usize]) {
        let counts = save::ChipsView::box_counts(self);
        let box_cards: Vec<usize> = chips
            .iter()
            .copied()
            .filter(|&card| counts.get(card).is_some_and(|&count| count > 0))
            .collect();
        self.save.arrange_card_box(&box_cards);
    }

    /// Nothing to do: a count changed through [`Save::set_card_count`]
    /// gets its check byte with it. Cleaning up a list an earlier cheat
    /// left tampered is its own edit ([`Save::set_card_list_fixed`]), not
    /// a side effect of editing a folder.
    fn rebuild_anticheat(&mut self) {}
}

#[cfg(test)]
mod tests {
    fn test_keys() -> &'static rom::CheckKeys {
        rom::test_check_keys()
    }

    use super::*;
    use sango_gamesupport_common_dataview::save::Save as _;

    /// The card every SF3 save in `SF3_SAVES_DIR` leads with in the save
    /// picker, each file, against the cart in `SF3_ROM` (printed; a save
    /// with cards in its equipped folder must lead with one).
    #[test]
    #[ignore = "needs SF3_ROM and SF3_SAVES_DIR"]
    fn lead_cards_of_real_saves() {
        use sango_gamesupport_common_dataview::rom::Assets as _;
        let rom = std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap();
        let cards = rom::picker_cards(&rom).unwrap();
        let assets = rom::Assets::new(&rom::CRRE_00, rom);
        for entry in std::fs::read_dir(std::env::var("SF3_SAVES_DIR").unwrap()).unwrap() {
            let path = entry.unwrap().path();
            let Ok(save) = Save::new(&std::fs::read(&path).unwrap()) else { continue };
            for file in 0..FILE_REGIONS.len() {
                let Some((data, _)) = read_file(&save.flash, file) else { continue };
                let lead = Save::lead_card(&data, &cards);
                let name = lead.and_then(|id| assets.chip(id as usize)?.name());
                eprintln!(
                    "{} DATA0{}: noise {} -> {:?} {:?}",
                    path.file_name().unwrap().to_string_lossy(),
                    file + 1,
                    data[Save::profile(0) + PROFILE_NOISE],
                    lead.map(|id| format!("{id:#x}")),
                    name
                );
            }
        }
    }

    #[test]
    fn text_chars_round_trip() {
        for ch in "Az09!~ ¥éÿŒœ".chars() {
            assert_eq!(encode_char(ch).map(decode_char), Some(ch), "{ch:?}");
        }
        assert_eq!(encode_char(' '), Some(0xff3f), "the space is code 0x5f");
        for ch in ['_', '\\', 'Æ', '\n'] {
            assert_eq!(encode_char(ch), None, "{ch:?}");
        }
        // JP text is its own code points (a JP save's folder name:
        // スバルフォルダ, 0x30b9 ...).
        for ch in "あスバル星河　‐".chars() {
            assert_eq!(encode_char(ch).map(decode_char), Some(ch), "{ch:?}");
        }
        assert_eq!(encode_char('ス'), Some(0x30b9));
        assert_eq!(decode_char(0x0005), '?');
    }

    /// Every emblem pixel has its own place in the 30 tiles.
    #[test]
    fn emblem_layout() {
        let mut seen = std::collections::HashSet::new();
        for y in 0..EMBLEM_SIZE.1 {
            for x in 0..EMBLEM_SIZE.0 {
                let (tile, i) = emblem_tile_at(x, y);
                assert!(tile < EMBLEM_TILES_LEN / 32 && i < 64);
                assert!(seen.insert((tile, i)));
            }
        }
        assert_eq!(emblem_tile_at(32, 0), (16, 0));
        assert_eq!(emblem_tile_at(0, 32), (20, 0));
        assert_eq!(emblem_tile_at(39, 47), (29, 63));
    }

    /// An emblem written from RGBA reads back the same; too many colors
    /// or the wrong size are refused and change nothing.
    #[test]
    fn emblem_round_trip() {
        let mut save = Save {
            flash: vec![],
            version: Version::RedJoker,
            file: 0,
            data: vec![0; DATA_SIZE],
            small: None,
            small_edited: false,
            edited: false,
            card_list_before_fix: None,
        };
        let (w, h) = EMBLEM_SIZE;
        let colors = |n: u32| -> Vec<u8> {
            (0..w * h)
                .flat_map(|p| {
                    let k = p % (n + 1);
                    if k == 0 { [0, 0, 0, 0] } else { [(k * 16) as u8 | 7, 255 - (k * 8) as u8, 0, 255] }
                })
                .collect()
        };
        // Channels a DS can hold exactly: 5-bit values scaled up.
        let rgba: Vec<u8> = colors(15)
            .chunks_exact(4)
            .flat_map(|p| [p[0] >> 3, p[1] >> 3, p[2] >> 3].map(|v| (v as u32 * 255 / 31) as u8).into_iter().chain([p[3]]))
            .collect();
        save.set_profile_emblem_rgba(2, &rgba).unwrap();
        assert_eq!(save.profile_emblem_rgba(2).chunks_exact(4).map(|p| p[3]).collect::<Vec<_>>(),
            rgba.chunks_exact(4).map(|p| p[3]).collect::<Vec<_>>());
        assert_eq!(save.profile_emblem_rgba(2), rgba);
        assert_eq!(save.data[Save::profile(2) + PROFILE_CUSTOM] & CUSTOM_EMBLEM, 1);
        let before = save.profile_emblem_bytes(2).to_vec();
        assert_eq!(save.set_profile_emblem_rgba(2, &colors(16)), Err(EmblemError::Colors(16)));
        assert_eq!(save.set_profile_emblem_rgba(2, &rgba[..rgba.len() - 4 * w as usize]), Err(EmblemError::Size(40, 47)));
        assert_eq!(save.profile_emblem_bytes(2), &before[..]);
    }

    /// A Brother's text and number fields written into each dump in
    /// `SF3_SAVE_DIR` read back the same after the save is written out.
    #[test]
    #[ignore = "needs SF3_SAVE_DIR"]
    fn profile_fields_round_trip() {
        let dir = std::env::var("SF3_SAVE_DIR").unwrap();
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.extension().is_none_or(|e| e != "sav") {
                continue;
            }
            let mut save = Save::new(&std::fs::read(&path).unwrap()).unwrap();
            eprintln!("{:?}: message {:?}", path.file_name().unwrap(), save.profile_text(0, ProfileText::Message));
            save.set_profile_text(3, ProfileText::Name, "Bro Three!_");
            save.set_profile_text(3, ProfileText::Team, "a team name that is too long");
            save.set_profile_text(3, ProfileText::Message, "first line\nsecond line\nthird");
            save.set_profile_number(3, ProfileNumber::LinkPowerGiven, 500);
            save.set_profile_number(3, ProfileNumber::OnlineWins, 42);
            save.set_profile_text(3, ProfileText::Weakness, "rain");
            save.set_profile_noise(3, 7);
            save.set_profile_noise(3, NUM_NOISE_FORMS);
            let version = save.profile_version(3);
            let other = if version == Version::RedJoker { Version::BlackAce } else { Version::RedJoker };
            save.set_profile_version(3, other);
            save.set_profile_text(3, ProfileText::FavGame, "a game named 17 c");
            let back = Save::new(&save.to_sram_dump()).unwrap();
            assert_eq!(back.profile_text(3, ProfileText::Name), "Bro Three!");
            assert_eq!(back.profile_text(3, ProfileText::Team), "a team name ");
            assert_eq!(back.profile_text(3, ProfileText::Message), "first line\nsecond line");
            assert_eq!(back.profile_number(3, ProfileNumber::LinkPowerGiven), 130);
            assert_eq!(back.profile_number(3, ProfileNumber::OnlineWins), 42);
            assert_eq!(back.profile_text(3, ProfileText::Weakness), "rain");
            assert_eq!(back.profile_noise(3), 7, "Taurus, and past Rogue is dropped");
            assert_eq!(back.profile_version(3), other);
            assert_eq!(back.data()[Save::profile(3) + PROFILE_VERSION], (other == Version::RedJoker) as u8);
            assert_eq!(back.profile_text(3, ProfileText::FavGame), "a game named 17 ");
            assert_eq!(back.profile_text(3, ProfileText::DislikedFood), save.profile_text(3, ProfileText::DislikedFood));
            assert_eq!(back.data()[..Save::profile(3)], save.data()[..Save::profile(3)], "nothing before it moved");
        }
    }

    /// The Param box of the Libra save: its stored max HP, then one HP+500
    /// and the Noise Cards fewer;
    /// Mega Weapons equip and are marked owned.
    #[test]
    #[ignore = "needs SF3_ROM_DIR and SF3_SAVE_DIR"]
    fn param_box_and_mega_weapon() {
        let roms = std::path::PathBuf::from(std::env::var("SF3_ROM_DIR").unwrap());
        let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
        let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(roms.join("rj_us.nds")).unwrap());
        let mut save = Save::new(&std::fs::read(dir.join("rj_us_libra.sav")).unwrap()).unwrap();
        let param = save.param(&cart);
        assert_eq!(param.max_hp, 3200);
        assert!(param.noise_on);
        eprintln!("{param:?}");
        assert_eq!(param.support, Some(0x077), "DblStonS: DblStone");
        assert!(param.abilities.iter().any(|a| a.noise && a.effect == 0x3807), "HollowN's NoParlyz");
        let noise_rows = param.abilities.iter().take_while(|a| a.noise).count();
        assert_eq!(param.abilities.len() - noise_rows, 12, "every equipped ability, HP+500 twice too");
        let mut abilities: Vec<u16> = save.equipped_abilities().into_iter().filter(|&a| a != 0).collect();
        let hp500 = abilities.iter().position(|&a| cart.ability(a).unwrap().effect == 0x386e).unwrap();
        abilities.remove(hp500);
        save.set_equipped_abilities(&abilities);
        assert_eq!(save.param(&cart).max_hp, 2700);
        save.set_noise_cards_on(false);
        let off = save.param(&cart);
        assert_eq!(off.max_hp, 2700 - 900 - (3200 - 2000 - 900), "no Noise Card or Noise Hand HP");
        save.data[HP_MEMORY_COUNTS] = 10;
        save.data[HP_MEMORY_COUNTS + 1] = 5;
        assert_eq!(save.base_hp(), 300);
        save.set_hp_memories(0, 99);
        assert_eq!(save.hp_memories(0), MAX_HP_MEMORIES, "capped as the game caps it");
        save.set_hp_memories(1, 30);
        assert_eq!(save.base_hp(), 1000);
        save.set_hp_memories(0, 2);
        save.set_hp_memories(1, 1);
        assert_eq!(save.base_hp(), 140);
        assert!(!off.noise_on);
        save.data[MEGA_WEAPONS_OWNED + 3] = 0;
        save.set_mega_weapon(0x1803);
        assert_eq!(save.mega_weapon(), 0x1803);
        assert!(save.mega_weapon_owned(0x1803));
        assert_eq!(save.mega_weapon_in_battle(), 0x1803);
        save.data[MEGA_WEAPONS_OWNED + 3] = 0;
        assert_eq!(save.mega_weapon_in_battle(), 0x1800, "Pointed Fangs when not owned");
    }

    /// The Record screen's rows and the Galaxy Advance damage steps read
    /// from each cart in `SF3_ROM_DIR` (rj_us.nds, ba_us.nds, rj_jp.nds,
    /// ba_jp.nds), and a save's times setting the damage.
    #[test]
    #[ignore = "needs SF3_ROM_DIR and SF3_SAVE_DIR"]
    fn boss_records_and_ga_damage() {
        let roms = std::path::PathBuf::from(std::env::var("SF3_ROM_DIR").unwrap());
        let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
        for (file, offsets, spade) in [
            ("rj_us.nds", &rom::CRRE_00, "SpadMgnesR"),
            ("ba_us.nds", &rom::CRBE_00, "SpadMgnesR"),
            ("rj_jp.nds", &rom::CRRJ_01, "スペード・マグネッツＲ"),
            ("ba_jp.nds", &rom::CRBJ_01, "スペード・マグネッツＲ"),
        ] {
            let cart = rom::Assets::new(offsets, std::fs::read(roms.join(file)).unwrap());
            let rows = cart.boss_records();
            let ids: Vec<u16> = rows.iter().map(|r| r.record).collect();
            assert_eq!(ids, [0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x8a, 0x88, 0x8c, 0x8d, 0x8b, 0x8e], "{file}");
            let cards: Vec<u16> = rows.iter().map(|r| r.card).collect();
            assert_eq!(cards, [0x511, 0x512, 0x513, 0x514, 0x515, 0x516, 0x517, 0x518, 0x519, 0x51a, 0x51b, 0x51d]);
            assert_eq!(rows[0].flag, 0x18b0);
            assert_eq!(rows[0].name, spade, "{file}");
            eprintln!("{file}: {:?}", rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>());
            assert_eq!(cart.ga_time_limits()[0], 0xc00);
            assert_eq!(cart.galaxy_advance(0x511), Some((0x81, [190, 190, 195, 195, 200, 200, 205, 205, 210, 210, 215, 220])));
            assert_eq!(cart.galaxy_advance(0x51c).map(|g| g.0), Some(0), "Rogue reads no time");
            assert_eq!(cart.galaxy_advance(0x001), None);
        }
        let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(roms.join("rj_us.nds")).unwrap());
        let mut save = Save::new(&std::fs::read(dir.join("rj_us_libra.sav")).unwrap()).unwrap();
        let time = |s: u32, cs: u32| s << 8 | cs;
        for (own, damage) in [(time(12, 0), 220), (time(12, 1), 215), (time(32, 0), 190), (time(32, 1), 190), (NO_BOSS_TIME, 190)] {
            for p in save.boss_time_profiles() {
                save.set_boss_time(p, 0x81, NO_BOSS_TIME);
            }
            save.set_boss_time(0, 0x81, own);
            if !save.ga_plus(&cart, 3) {
                assert_eq!(save.ga_damage(&cart, 0x511), Some(damage), "{own:#x}");
            }
        }
        assert_eq!(save.ga_damage(&cart, 0x51c), Some(100), "no time: lowest");
    }

    /// The folder screen's "+n" on the RJ US dumps in `SF3_SAVE_DIR`,
    /// from their abilities and Noise Cards.
    #[test]
    #[ignore = "needs SF3_ROM and SF3_SAVE_DIR"]
    fn attack_bonuses_on_real_saves() {
        use sango_gamesupport_common_dataview::rom::Assets as _;
        let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap());
        let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
        let open = |name: &str| Save::new(&std::fs::read(dir.join(name)).unwrap()).unwrap();
        let shown = |save: &Save, card: usize| {
            let base = cart.chip(card).unwrap().attack_power();
            (base, save.card_attack_bonus(&cart, card))
        };
        for name in ["rj_us_libra.sav", "rj_us_gemini.sav", "rj_us_rogue.sav", "rj_us_taurus.sav", "rj_us_virgo.sav"] {
            let save = open(name);
            let attack: Vec<_> = save
                .equipped_abilities()
                .into_iter()
                .chain(equipped_noise_cards(&save.data, &cart).into_iter().map(|c| c.ability))
                .filter(|&id| ATTACK_BONUS_EFFECTS.iter().any(|e| Some(e.0) == cart.ability(id).map(|a| a.effect)))
                .filter_map(|id| cart.ability(id).map(|a| a.name.clone()))
                .collect();
            eprintln!(
                "{name}: noise bit {}, {attack:?} -> {:?}; Cannon {:?}, Sword {:?}, Drill Arm 1 {:?}, Heat Upper 1 {:?}, Gemini Spark {:?}, Muramasa {:?}",
                save.noise_cards_on() as u8,
                save.attack_bonuses(&cart),
                shown(&save, 0x001),
                shown(&save, 0x013),
                shown(&save, 0x009),
                shown(&save, 0x030),
                shown(&save, 0x150),
                shown(&save, MURAMASA),
            );
        }

        // Libra: JackCorvsN Fire+20 and RogueN Sword+20, no attack ability.
        let mut save = open("rj_us_libra.sav");
        assert_eq!(save.attack_bonuses(&cart), [0, 20, 0, 20, 0, 0, 0]);
        assert_eq!(shown(&save, 0x001), (40, 0), "Cannon: None");
        assert_eq!(shown(&save, 0x013), (80, 20), "Sword");
        assert_eq!(shown(&save, 0x030), (120, 20), "Heat Upper 1: Fire");
        assert_eq!(shown(&save, 0x150), (70, 20), "Gemini Spark: Elec, sword and break");
        assert_eq!(shown(&save, MURAMASA).1, 0);
        let view = ChipsView { save: &save };
        assert_eq!(save::ChipsView::attack_bonus(&view, &cart, 3, 0x013), 20);
        assert_eq!(save::ChipsView::attack_bonus(&view, &cart, FIRST_BROTHER_FOLDER, 0x013), 0, "Brothers: none");

        // Break+10, Fire+40 (does nothing), Sword+10.
        save.set_equipped_abilities(&[0x3881, 0x3874, 0x387e]);
        assert_eq!(shown(&save, 0x009), (40, 10), "Drill Arm 1: Break");
        assert_eq!(shown(&save, 0x013), (80, 30));
        assert_eq!(shown(&save, 0x030), (120, 30), "Heat Upper 1: Fire and break");
        assert_eq!(shown(&save, 0x150), (70, 40), "Sword and Break both");
        save.data[NOISE_ENABLED] &= !1;
        assert_eq!(shown(&save, 0x013), (80, 10), "the Noise bit off");
        save.data[NOISE_ENABLED] |= 1;
        // 80 from the abilities is capped at 70, and so is the total.
        save.set_equipped_abilities(&[0x3873; 4]);
        assert_eq!(save.attack_bonuses(&cart)[3], 70);
    }

    /// Every dump in `SF3_SAVE_DIR` decodes, and one edit round-trips
    /// through each. With `SF3_EDIT_OUT` set, the first dump's edit is
    /// written there to try in the game.
    #[test]
    #[ignore = "needs SF3_SAVE_DIR"]
    fn real_dumps() {
        rom::set_test_keys(rom::test_cart_keys());
        let dir = std::env::var("SF3_SAVE_DIR").unwrap();
        let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        paths.sort();
        for (i, path) in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "sav")).enumerate() {
            let dump = std::fs::read(path).unwrap();
            let mut save = Save::new(&dump).unwrap();
            assert_eq!(save.to_sram_dump(), dump, "{path:?}: untouched goes back as it came");
            // Every dump got both distribution cards the game's way: the
            // stored keys are what this player ID gives.
            assert_eq!(save.owner_key_valid(0x0ce), Some(true), "{path:?}");
            assert_eq!(save.owner_key_valid(0x0cf), Some(true), "{path:?}");
            eprintln!(
                "{:?}: {:?}, zenny {}, folders {:?}, card list clean {}",
                path.file_name().unwrap(),
                save.version(),
                save.zenny(),
                (0..NUM_FOLDERS).map(|f| save.folder_name(f)).collect::<Vec<_>>(),
                save.card_list_clean()
            );
            // Every dump has a play time and all 8 main menu stars.
            let time = save.play_time().expect("play time");
            assert!(time > 0 && time <= MAX_PLAY_TIME, "{path:?}");
            assert!(MAIN_MENU_STARS.iter().all(|&s| save.main_menu_star(s)), "{path:?}");
            save.set_zenny(123456);
            save.set_folder_card(0, 0, 0x001);
            save.set_card_count(0x001, 7);
            // 30 ticks on, or back when a maxed play time leaves no room.
            let moved = if time <= MAX_PLAY_TIME - 30 { time + 30 } else { time - 30 };
            save.set_play_time(moved);
            save.set_main_menu_star(MAIN_MENU_STARS[5], false);
            // Mega Man's null matches live in the small region, capped at
            // 99; a Brother's stay in its profile.
            save.set_profile_number(0, ProfileNumber::OnlineNullMatches, 500);
            save.set_profile_number(1, ProfileNumber::OnlineNullMatches, 1337);
            save.set_online_poweroff(true);
            let out = save.to_sram_dump();
            let back = Save::new(&out).unwrap();
            assert_eq!(back.data(), save.data());
            assert_eq!(back.play_time(), Some(moved));
            assert!(!back.main_menu_star(MAIN_MENU_STARS[5]));
            assert_eq!(back.profile_number(0, ProfileNumber::OnlineNullMatches), MAX_NULL_MATCHES);
            assert_eq!(back.small.as_ref().unwrap()[NULL_MATCHES], 99);
            assert_eq!(back.profile_number(1, ProfileNumber::OnlineNullMatches), 1337);
            assert_eq!(back.online_poweroff(), Some(true));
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
            data[CARD_LIST_ENTRIES + card * 4 + 1] = test_keys().cards[card];
        }
        let mut save = Save::new(&flash_with(&data)).unwrap();
        let before = save.data().to_vec();
        assert!(save.card_list_tampered());

        save.set_card_list_fixed(true);
        assert!(!save.card_list_tampered());
        save.set_card_count(5, 3);

        save.set_card_list_fixed(false);
        assert!(save.card_list_tampered());
        let mut expected = before.clone();
        expected[CARD_LIST_ENTRIES + 5 * 4] = 3;
        expected[CARD_LIST_ENTRIES + 5 * 4 + 1] = test_keys().cards[5] ^ 3;
        assert_eq!(save.data(), &expected[..], "all but the edited entry as before");
    }

    #[test]
    fn every_check_can_be_set_either_way() {
        use SaveCheck::*;
        let mut data = vec![0u8; DATA_SIZE];
        data[SUB_CARD_LIST] = 3;
        data[SUB_CARD_LIST + 1] = 2;
        put_u32(&mut data, SUB_CARD_LIST_TOTAL, 4);
        data[MYSTERY_DATA_CHEATED] = 1;
        data[ABILITY_LIST_ENTRIES] = 2;
        let mut save = Save::new(&flash_with(&data)).unwrap();
        for check in [Zenny, CardList, AbilityList, SubCardList, MysteryData, CodeMismatch] {
            save.set_check_clean(check, true);
            assert!(save.check_clean(check), "{check:?} clean");
            save.set_check_clean(check, false);
            assert!(!save.check_clean(check), "{check:?} cheated");
            save.set_check_clean(check, true);
            assert!(save.check_clean(check), "{check:?} clean again");
        }
        assert_eq!(u32_at(save.data(), SUB_CARD_LIST_TOTAL), 5, "raised to the counts' sum");
        assert_eq!(u16_at(save.data(), ABILITY_LIST_CLEAN), 0x65);
        assert_eq!(save.data()[ABILITY_LIST_ENTRIES + 1], test_keys().abilities[0] ^ 2);
        save.set_zenny(777);
        assert!(save.check_clean(Zenny), "an edit keeps Zenny's check right");
    }

    #[test]
    fn owner_keys_can_match_the_player_id_or_not() {
        let mut save = Save::new(&flash_with(&vec![0u8; DATA_SIZE])).unwrap();
        assert!(!save.owner_keys_match());
        save.set_owner_keys(true);
        assert!(save.owner_keys_match());
        assert_eq!(save.owner_key_valid(0x0ce), Some(true));
        assert_eq!(save.owner_key_valid(0x0cf), Some(true));
        save.set_owner_keys(false);
        assert_eq!(save.owner_key_valid(0x0ce), Some(false));
        assert_eq!(save.owner_key_valid(0x0cf), Some(false));
    }

    #[test]
    fn a_clean_card_list_can_be_marked_as_cheated() {
        let mut data = vec![0u8; DATA_SIZE];
        for card in 0..NUM_LISTED_CARDS {
            data[CARD_LIST_ENTRIES + card * 4 + 1] = test_keys().cards[card];
        }
        put_u16(&mut data, CARD_LIST_CLEAN, CARD_LIST_CLEAN_VALUE);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert!(!save.card_list_tampered());

        save.set_card_list_fixed(false);
        assert_eq!(u16_at(save.data(), CARD_LIST_CLEAN), 0);
        assert!(save.card_list_tampered());

        save.set_card_list_fixed(true);
        assert_eq!(u16_at(save.data(), CARD_LIST_CLEAN), CARD_LIST_CLEAN_VALUE);
        assert!(!save.card_list_tampered());
    }

    #[test]
    fn removing_a_card_empties_the_last_slot() {
        use sango_gamesupport_common_dataview::save::{ChipsView as _, ChipsViewMut as _};
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST, 0xffff);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        for slot in 0..FOLDER_SIZE {
            save.set_folder_card(0, slot, 1 + slot as u16);
        }
        let mut chips = save.view_chips_mut().unwrap();
        assert!(chips.clear_chip(0, FOLDER_SIZE - 1));
        assert!(chips.chip(0, FOLDER_SIZE - 1).is_none());
        assert_eq!(chips.chip(0, FOLDER_SIZE - 2).unwrap().id, FOLDER_SIZE - 1);
    }

    #[test]
    fn default_and_tag_cards_read_and_write_their_bytes() {
        use sango_gamesupport_common_dataview::save::{ChipsView as _, ChipsViewMut as _};
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST, 0xffff);
        let at = FOLDERS + FOLDER_STRIDE;
        data[at + FOLDER_DEFAULT] = 0x18;
        data[at + FOLDER_TAGS..][..2].copy_from_slice(&[3, 7]);
        data[FOLDERS + FOLDER_DEFAULT] = NO_SLOT;
        data[FOLDERS + FOLDER_TAGS..][..2].copy_from_slice(&[3, NO_SLOT]);
        data[FOLDERS + 2 * FOLDER_STRIDE + FOLDER_DEFAULT] = 30;
        let mut save = Save::new(&flash_with(&data)).unwrap();

        let chips = save.view_chips().unwrap();
        assert_eq!(chips.regular_chip_index(1), Some(Some(0x18)));
        assert_eq!(chips.regular_chip_index(0), Some(None));
        assert_eq!(chips.regular_chip_index(2), Some(None), "past the folder: none");
        assert_eq!(chips.tag_chip_indexes(1), None, "no Gemini Noise: no tag cards");
        drop(chips);

        save.set_profile_noise(0, GEMINI_NOISE);
        let mut chips = save.view_chips_mut().unwrap();
        assert_eq!(chips.tag_chip_indexes(1), Some(Some([3, 7])));
        assert_eq!(chips.tag_chip_indexes(0), Some(None), "one tag card isn't a pair");

        assert!(chips.set_regular_chip_index(1, Some(4)));
        assert!(!chips.set_regular_chip_index(1, Some(30)));
        assert!(chips.set_tag_chip_indexes(1, Some([9, 2])));
        assert!(!chips.set_tag_chip_indexes(1, Some([9, 30])));
        assert_eq!(chips.regular_chip_index(1), Some(Some(4)));
        assert_eq!(chips.tag_chip_indexes(1), Some(Some([9, 2])));
        assert!(chips.set_regular_chip_index(1, None));
        assert!(chips.set_tag_chip_indexes(1, None));
        drop(chips);
        assert_eq!(save.data()[at + FOLDER_TAGS..][..3], [NO_SLOT; 3]);
    }

    #[test]
    fn emptying_a_tag_cards_slot_drops_the_pair_even_when_hidden() {
        use sango_gamesupport_common_dataview::save::ChipsViewMut as _;
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST, 0xffff);
        data[FOLDERS + FOLDER_TAGS..][..2].copy_from_slice(&[3, 7]);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        let mut chips = save.view_chips_mut().unwrap();
        assert!(chips.clear_chip(0, 5));
        drop(chips);
        assert_eq!(save.folder_tags(0), Some([3, 7]), "another slot: kept");
        let mut chips = save.view_chips_mut().unwrap();
        assert!(chips.clear_chip(0, 7));
        drop(chips);
        assert_eq!(save.folder_tags(0), None);
    }

    #[test]
    fn folder_names_round_trip() {
        let mut save = Save::new(&flash_with(&vec![0u8; DATA_SIZE])).unwrap();
        save.set_folder_name(1, "Ace_Folder\u{1f600}!");
        assert_eq!(save.folder_name(1), "AceFolde", "no code for _ or the emoji; 8 chars");
        assert_eq!(u16_at(save.data(), FOLDERS + FOLDER_STRIDE), 0xff21, "'A' is code 0x41");
        save.set_folder_name(1, "Go");
        assert_eq!(save.folder_name(1), "Go");
        assert_eq!(u16_at(save.data(), FOLDERS + FOLDER_STRIDE + 2 * 2), 0, "zeros after the name");
        assert_eq!(save.folder_name(0), "");
    }

    #[test]
    fn brother_folders_are_the_profiles_cards() {
        let mut save = Save::new(&flash_with(&vec![0u8; DATA_SIZE])).unwrap();
        let brother = FIRST_BROTHER_FOLDER + 2;
        let mut view = ChipsView { save: &mut save };
        assert_eq!(save::ChipsView::regular_chip_index(&view, brother), None, "no default card");
        assert_eq!(save::ChipsView::tag_chip_indexes(&view, brother), None, "no tag cards");
        let card = save::Chip { id: 0x123 };
        assert!(save::ChipsViewMut::set_chip(&mut view, brother, 29, card.clone()));
        assert_eq!(save::ChipsView::chip(&view, brother, 29), Some(card));
        assert!(save::ChipsViewMut::clear_chip(&mut view, brother, 29));
        assert_eq!(save::ChipsView::chip(&view, brother, 29), None);
        assert!(!save::ChipsViewMut::set_chip(
            &mut view,
            ALL_FOLDERS + NUM_ARCHIVE_FOLDERS,
            0,
            save::Chip { id: 1 },
        ));
        save.set_folder_card(brother, 29, 0x123);
        assert_eq!(u16_at(&save.data, Save::profile(3) + 0x604 + 29 * 2), 0x123);
    }

    #[test]
    fn legit_class_limits_trade_megas_for_gigas() {
        assert_eq!(legit_class_limits(0, 0), (10, 5));
        assert_eq!(legit_class_limits(8, 4), (10, 5));
        assert_eq!(legit_class_limits(8, 5), (8, 5), "no more Megas at 5 Gigas");
        assert_eq!(legit_class_limits(9, 4), (10, 4), "no fifth Giga past 8 Megas");
        assert_eq!(legit_class_limits(10, 4), (10, 4));
        assert_eq!(open_class_limits(8, 4), Some([(8, 5), (10, 4)]));
        assert_eq!(open_class_limits(9, 1), None, "locked into 10 and 4");
        assert_eq!(open_class_limits(2, 5), None, "locked into 8 and 5");
    }

    #[test]
    fn class_bonuses_add_the_noise_cards_and_hand() {
        let card = |suit, rank, ability| rom::NoiseCard { number: 0, suit, rank, ability, name: String::new() };
        let filler = |suit, rank| card(suit, rank, 0x3869);
        let queen = card(1, 12, 0x386f); // QueenVrgoN

        let mut data = vec![0u8; DATA_SIZE];
        data[NOISE_ENABLED] = 3;
        put_u16(&mut data, ABILITIES, 0x38ae); // MegaClass+1
        put_u16(&mut data, ABILITIES + 2, 0x38c5); // GigaClass+1
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.class_bonuses(&[]), (1, 1));
        assert_eq!(save.class_bonuses(&[&queen]), (2, 1), "the card's own ability");

        let (c8, c9, c10, cj) = (filler(1, 8), filler(1, 9), filler(1, 10), filler(1, 11));
        let straight_flush = [&c8, &c9, &c10, &cj, &queen];
        assert_eq!(save.class_bonuses(&straight_flush), (3, 2), "the card's, and the hand's Mega and Giga");

        let (qh, qs, qc) = (filler(0, 12), filler(2, 12), filler(3, 12));
        assert_eq!(save.class_bonuses(&[&qh, &qs, &qc, &queen]), (4, 1), "Four of a Kind: Mega +2");

        // The abilities are capped at 5 on their own, the total too.
        for slot in 0..7 {
            put_u16(&mut data, ABILITIES + slot * 2, 0x38ae);
        }
        save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.class_bonuses(&straight_flush), (5, 1));

        data[NOISE_ENABLED] = 2;
        put_u16(&mut data, ABILITIES, 0x38ae);
        for slot in 1..7 {
            put_u16(&mut data, ABILITIES + slot * 2, 0);
        }
        save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.class_bonuses(&straight_flush), (1, 0), "the Noise bit off");
    }

    #[test]
    fn folder_limits_follow_the_class_abilities_and_the_uneditable_flag() {
        struct NoAssets;
        impl sango_gamesupport_common_dataview::rom::Assets for NoAssets {}

        let mut data = vec![0u8; DATA_SIZE];
        data[EQUIPPED_FOLDER] = 2;
        put_u16(&mut data, ABILITIES, 0x38ae); // MegaClass+1
        put_u16(&mut data, ABILITIES + 2, 0x386f); // MegaClass+1, another cost
        put_u16(&mut data, ABILITIES + 4, 0x38c5); // GigaClass+1
        let save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.equipped_folder(), 2);
        let limits = sango_gamesupport_common_dataview::build::folder_limits(&save, &NoAssets, 2);
        assert_eq!((limits.mega_limit, limits.giga_limit), (Some(7), Some(2)));
        assert!(limits.reg_tag_standard_only);

        put_u16(&mut data, FOLDER_ENTRIES + 2 * 4 + 2, 1);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        let limits = sango_gamesupport_common_dataview::build::folder_limits(&save, &NoAssets, 2);
        assert_eq!((limits.mega_limit, limits.giga_limit), (None, None), "uneditable: unchecked");
        assert!(sango_gamesupport_common_dataview::build::folder_violations(&save, &NoAssets).is_empty(), "may be short");
        let limits = sango_gamesupport_common_dataview::build::folder_limits(&save, &NoAssets, 1);
        assert_eq!(limits.mega_limit, Some(7), "the flag is the folder's own");
        assert_eq!(save.folder_archive(2), 1);
        save.set_folder_archive(2, 0x3010);
        assert_eq!(save.folder_archive(2), 0x3010);
        assert!(!save.folder_checked(2), "an archive is unchecked too");
        save.set_folder_archive(3, 0x3010);
        assert_eq!(save.folder_archive(3), 0x3010, "Folder 4 loads one too");
        save.set_folder_checked(2, true);
        assert!(save.folder_checked(2));
        assert!(matches!(
            sango_gamesupport_common_dataview::build::folder_violations(&save, &NoAssets)[..],
            [sango_gamesupport_common_dataview::build::BuildViolation::FolderNotFull { .. }]
        ));
        let limits = sango_gamesupport_common_dataview::build::folder_limits(&save, &NoAssets, 2);
        assert_eq!(limits.mega_limit, Some(7));
    }

    #[test]
    fn folder_default_and_tags_saved_test() {
        let mut data = vec![0u8; DATA_SIZE];
        data[FOLDERS + FOLDER_DEFAULT] = NO_SLOT;
        data[FOLDERS + FOLDER_TAGS..FOLDERS + FOLDER_TAGS + 2].fill(NO_SLOT);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        save.set_folder_default(0, Some(4));
        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.folder_default(0), Some(4), "a DEF change alone is written");

        let mut save = Save::new(&flash_with(&data)).unwrap();
        save.set_folder_tags(0, Some([1, 2]));
        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.folder_tags(0), Some([1, 2]), "a tag change alone is written");

        // Bytes changed without a flag still go out.
        let mut save = Save::new(&flash_with(&data)).unwrap();
        save.data[FOLDERS + FOLDER_DEFAULT] = 7;
        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.folder_default(0), Some(7));
    }

    #[test]
    fn purpose_order_and_team_test() {
        let mut data = vec![0u8; DATA_SIZE];
        data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES].copy_from_slice(&[0, 1, 0xff, 0xff, 0xff, 0xff, 0xff]);
        put_u16(&mut data, TEAM_FLAG, 0x8000);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.purpose_order(), [0, 1], "0xff ends it; 0 is Mega Man");

        // Repeats and numbers past the profiles are dropped.
        save.set_purpose_order(&[2, 0, 2, 9, 1]);
        save.set_profile_purpose(2, 7);
        save.set_profile_purpose(1, 11);
        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.purpose_order(), [2, 0, 1]);
        assert_eq!(back.data()[PURPOSE_ORDER + 3], 0xff);
        assert_eq!(back.profile_purpose(2), 7);
        assert_eq!(back.profile_purpose(1), 0, "past None is dropped");

        // A Brother counts on Mega Man's team, with its team bonus byte.
        save.set_profile_text(0, ProfileText::Team, "team");
        save.set_profile_text(2, ProfileText::Team, "team");
        save.set_profile_text(3, ProfileText::Team, "other");
        save.data[Save::profile(2) + PROFILE_TEAM_BONUS] = 1;
        save.data[Save::profile(3) + PROFILE_TEAM_BONUS] = 1;
        assert!(save.on_players_team(0));
        assert!(save.on_players_team(2));
        assert!(!save.on_players_team(3), "another team");
        save.data[Save::profile(2) + PROFILE_TEAM_BONUS] = 0;
        assert!(!save.on_players_team(2), "no team bonus byte");
    }

    #[test]
    fn purpose_bonuses_stack_and_the_last_of_a_group_stays() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, TEAM_FLAG, 0x8000);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        save.set_profile_text(0, ProfileText::Team, "team");
        for p in 1..NUM_PROFILES {
            save.set_profile_text(p, ProfileText::Team, "team");
            save.data[Save::profile(p) + PROFILE_TEAM_BONUS] = 1;
        }
        // Mega Man Finalize, then Brothers Battle, Guard, Finalize x2, Paralyze, Sword.
        for (p, purpose) in [9, 0, 7, 9, 9, 8, 5].into_iter().enumerate() {
            save.set_profile_purpose(p, purpose);
        }
        save.set_purpose_order(&[0, 1, 2, 3, 4, 5, 6]);
        let b = save.purpose_bonuses();
        assert_eq!(b.finalize_turns, 7, "2 + 1 + 2 + 2");
        assert_eq!(b.access_lv, 3);
        assert_eq!(b.attack_stars, [3, 0, 0, 0, 0, 3, 0], "Normal and Sword");
        assert_eq!(b.charge_shot, Some(0x384b), "Paralyze's Plasma Spread, after Finalize's Cannon");
        assert_eq!(b.panel, Some(0x3852), "Paralyze's, after Guard's Holy Panel");
        assert_eq!(b.barrier, Some(0x384c), "Sword's Super Barrier, after Guard's Aura");

        // Moving Mega Man last makes his Cannon the Charge Shot; Brother 6
        // off the team gives nothing, so Guard's Aura stays.
        save.set_purpose_order(&[1, 2, 3, 4, 5, 6, 0]);
        save.set_profile_text(6, ProfileText::Team, "other");
        let b = save.purpose_bonuses();
        assert_eq!(b.charge_shot, Some(0x3847));
        assert_eq!(b.barrier, Some(0x384d));
        assert_eq!(b.attack_stars[5], 0);
    }

    #[test]
    fn brother_slots_change_kind_keeping_the_profile() {
        let mut data = vec![0u8; DATA_SIZE];
        let profile = |p: usize| PROFILES + p * PROFILE_SIZE;
        let slot = |n: usize| BROTHER_SLOTS + (n - 1) * BROTHER_SLOT_SIZE;
        let flag = |data: &[u8], f: usize| u16_at(data, FLAGS + 2 * (f >> 4)) & 1 << (f & 15) != 0;
        data[profile(0) + PROFILE_VERSION] = 1;
        // A real Brother "A" in slot 1 with White Card 7, in the order.
        data[slot(1)] = SLOT_REAL_BROTHER;
        data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES].copy_from_slice(&[1, 0, 0xff, 0xff, 0xff, 0xff, 0xff]);
        put_u16(&mut data, profile(1), 0xff21);
        data[profile(1) + PROFILE_WHITE_CARD] = 7;
        data[profile(1) + PROFILE_TEAM_BONUS] = 1;
        data[profile(3) + PROFILE_TEAM_BONUS] = 1;
        // Server 1 in slot 2, with its flag.
        data[slot(2)] = SLOT_SERVER;
        data[slot(2) + SLOT_HOLDS] = 1;
        put_u16(&mut data, FLAGS + 2 * (0x17c0 >> 4), 1 << (0x17c0 & 15));
        // Opponent Noise record 3, owned: "AB", Crown, White Card 0x4f.
        let record = OPPONENT_NOISE + 3 * OPPONENT_NOISE_SIZE;
        put_u16(&mut data, record, 0xff21);
        put_u16(&mut data, record + 2, 0xff22);
        data[record + 0x16] = 9;
        data[record + 0x17] = 0x4f;
        data[OPPONENT_NOISE_OWNED + 3] = 1;
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.brother_slot(1), BrotherSlot::Brother);
        assert_eq!(save.brother_slot(2), BrotherSlot::Server(1));
        assert_eq!(save.opponent_noise(3).map(|o| (o.name, o.noise, o.white_card)), Some(("AB".into(), 9, 0x4f)));
        assert_eq!(save.opponent_noise(4), None, "not owned");

        // The Brother becomes an Opponent Noise slot: the profile stays
        // until a record is picked.
        save.set_brother_kind(1, BrotherSlot::OpponentNoise(0));
        assert_eq!(save.brother_kind(1), SLOT_OPPONENT_NOISE);
        assert_eq!(save.profile_noise(1), 1, "no Noise becomes Libra");
        assert_eq!(save.profile_text(1, ProfileText::Name), "A");
        assert_eq!(save.profile_white_card(1), 7);
        assert!(!save.profile_team_bonus(1), "an Opponent Noise is in no team");
        // Emptied, a Brother leaves the team too; a Brother again, it is back.
        save.set_brother_kind(1, BrotherSlot::Brother);
        assert!(save.profile_team_bonus(1));
        save.set_brother_kind(1, BrotherSlot::Empty);
        assert!(!save.profile_team_bonus(1), "an empty slot is in no team");
        save.set_brother_kind(1, BrotherSlot::OpponentNoise(0));
        assert_eq!(u16_at(&save.data, BROTHER_CARDS), 0x500);
        save.set_brother_opponent_noise(1, 4);
        assert_eq!(save.profile_text(1, ProfileText::Name), "A", "record 4 isn't owned");
        save.set_brother_opponent_noise(1, 3);
        assert_eq!(save.brother_slot(1), BrotherSlot::OpponentNoise(3));
        assert_eq!(u16_at(&save.data, slot(1) + SLOT_HOLDS), 0x1011);
        assert_eq!(save.profile_text(1, ProfileText::Name), "AB");
        assert_eq!((save.profile_noise(1), save.profile_white_card(1)), (9, 0x4f));
        assert_eq!(save.profile_version(1), Version::RedJoker, "Mega Man's");
        assert_eq!(save.purpose_order(), vec![1, 0], "left as it was");

        // A new server slot takes the first free server; a server moves
        // its flag.
        save.set_brother_kind(3, BrotherSlot::Server(0));
        assert_eq!(save.brother_slot(3), BrotherSlot::Server(2));
        assert!(!save.profile_team_bonus(3), "a server is in no team");
        assert!(flag(&save.data, 0x17c0 + 1));
        save.set_brother_server(3, 40);
        assert!(!flag(&save.data, 0x17c0 + 1) && flag(&save.data, 0x17c0 + 39));
        save.set_brother_server(3, 57);
        assert_eq!(save.brother_slot(3), BrotherSlot::Server(40), "out of range");

        // Server slot 2 becomes a Brother: its flag goes, the profile is
        // marked and joins the order. Slot 3 empties.
        save.set_brother_kind(2, BrotherSlot::Brother);
        assert!(!flag(&save.data, 0x17c0));
        assert_eq!(save.data[profile(2) + PROFILE_BROTHER_MARK], 1);
        assert!(save.profile_team_bonus(2), "a Brother is in a team");
        assert_eq!(save.purpose_order(), vec![1, 0, 2]);
        save.set_brother_kind(3, BrotherSlot::Empty);
        assert_eq!(save.brother_slot(3), BrotherSlot::Empty);
        assert!(!flag(&save.data, 0x17c0 + 39));
        assert_eq!(save.data[BROTHER_CARDS + 8 + 2], 0);

        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.brother_slot(1), BrotherSlot::OpponentNoise(3));
        assert_eq!(back.brother_slot(2), BrotherSlot::Brother);
    }

    #[test]
    fn brothers_copy_and_paste() {
        let mut data = vec![0u8; DATA_SIZE];
        let profile = |p: usize| PROFILES + p * PROFILE_SIZE;
        let slot = |n: usize| BROTHER_SLOTS + (n - 1) * BROTHER_SLOT_SIZE;
        // Brother "A" in slot 1, in a team; slots 2-4 servers 1-3.
        data[slot(1)] = SLOT_REAL_BROTHER;
        put_u16(&mut data, profile(1), 0xff21);
        data[profile(1) + PROFILE_TEAM_BONUS] = 1;
        for (n, server) in [(2, 1), (3, 2), (4, 3)] {
            data[slot(n)] = SLOT_SERVER;
            data[slot(n) + SLOT_HOLDS] = server;
        }
        for p in 0..NUM_PROFILES {
            data[profile(p) + PROFILE_PLAYER_ID] = p as u8 + 0x10;
        }
        let mut save = Save::new(&flash_with(&data)).unwrap();

        // The Brother into empty slot 5: kind, profile and team byte, but
        // slot 5's own player ID.
        save.data[profile(1) + PROFILE_PURPOSE] = 3;
        save.data[profile(1) + PROFILE_WHITE_CARD] = 7;
        save.data[profile(1) + PROFILE_FOLDER] = 0x55;
        save.data[profile(1) + PROFILE_BOSS_TIMES] = 0x66;
        save.data[profile(5) + PROFILE_PURPOSE] = 4;
        let copy = save.copy_brother(1);
        assert!(save.paste_brother(5, &copy));
        // Purpose, White Card, folder and boss times stay slot 5's own.
        assert_eq!(save.data[profile(5) + PROFILE_PURPOSE], 4);
        assert_eq!(save.data[profile(5) + PROFILE_WHITE_CARD], 0);
        assert_eq!(save.data[profile(5) + PROFILE_FOLDER], 0);
        assert_eq!(save.data[profile(5) + PROFILE_BOSS_TIMES], 0);
        assert_eq!(save.brother_slot(5), BrotherSlot::Brother);
        assert_eq!(save.profile_text(5, ProfileText::Name), "A");
        assert!(save.profile_team_bonus(5));
        assert_eq!(save.data[profile(5) + PROFILE_PLAYER_ID], 0x15);

        // A 4th server can't go in; a server slot can take one, the first
        // free server since slot 2's is taken.
        let server = save.copy_brother(2);
        assert!(!save.can_paste_brother(6, &server));
        assert!(!save.paste_brother(6, &server));
        assert_eq!(save.brother_slot(6), BrotherSlot::Empty);
        assert!(save.paste_brother(4, &server));
        assert_eq!(save.brother_slot(4), BrotherSlot::Server(3), "server 1 is slot 2's");

        // Mega Man pastes as a Brother on his team.
        let me = save.copy_brother(0);
        assert!(save.paste_brother(6, &me));
        assert_eq!(save.brother_slot(6), BrotherSlot::Brother);
        assert!(save.profile_team_bonus(6));
        assert_eq!(save.data[profile(6) + PROFILE_PLAYER_ID], 0x16);

        // A Brother over Mega Man: its name, but his own player ID,
        // version and team byte.
        save.data[profile(0) + PROFILE_VERSION] = 1;
        assert!(save.paste_brother(0, &copy));
        assert_eq!(save.profile_text(0, ProfileText::Name), "A");
        assert_eq!(save.data[profile(0) + PROFILE_PLAYER_ID], 0x10);
        assert_eq!(save.profile_version(0), Version::RedJoker);
        assert_eq!(save.data[profile(0) + PROFILE_TEAM_BONUS], 0);
    }

    #[test]
    fn brother_card_switch() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, BROTHER_CARDS + 4, 0x501);
        data[BROTHER_CARDS + 4 + 2] = 1;
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert!(!save.has_brother_card(1) && save.has_brother_card(2));
        save.set_brother_card_on(2, false);
        assert!(!save.brother_card_on(2));
        assert_eq!(save.data[BROTHER_CARDS + 6], 0);
        save.set_brother_card_on(1, true);
        assert!(!save.brother_card_on(1), "an empty slot has no card to turn on");
    }

    #[test]
    fn player_white_card_switch_keeps_the_set() {
        let mut data = vec![0u8; DATA_SIZE];
        data[Save::profile(0) + PROFILE_WHITE_CARD] = 0x3a;
        data[0xc94] = 1;
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert!(save.player_white_card_on());
        save.set_player_white_card_on(false);
        assert_eq!((save.data[0xc94], save.profile_white_card(0)), (0, 0x3a));
        save.set_player_white_card_on(true);
        assert_eq!(save.data[0xc94], 1);
    }

    #[test]
    fn sub_cards_and_opponent_noise_records_edit() {
        let mut data = vec![0u8; DATA_SIZE];
        data[SUB_CARD_LIST + 3] = 2;
        data[SUB_CARD_LIST_CLEAN] = SUB_CARD_LIST_CLEAN_VALUE;
        put_u32(&mut data, SUB_CARD_LIST_TOTAL, 5);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert!(save.check_clean(SaveCheck::SubCardList));
        save.set_sub_card_count(3, 7);
        save.set_sub_card_count(0, 200);
        assert_eq!((save.sub_card_count(3), save.sub_card_count(0)), (7, 99));
        assert_eq!(u32_at(&save.data, SUB_CARD_LIST_TOTAL), 5 + 5 + 99);
        assert!(save.check_clean(SaveCheck::SubCardList), "still clean");

        save.set_opponent_noise_owned(2, true);
        save.set_opponent_noise_name(2, "ABCDEFGHIJKL");
        save.set_opponent_noise_form(2, 4);
        save.set_opponent_noise_form(2, 11);
        save.set_opponent_noise_white_card(2, 0x3a);
        let back = Save::new(&save.to_sram_dump()).unwrap();
        let record = back.opponent_noise(2).unwrap();
        assert_eq!((record.name.as_str(), record.noise, record.white_card), ("ABCDEFGHIJ", 4, 0x3a));
        assert_eq!(u16_at(&back.data, OPPONENT_NOISE + 2 * OPPONENT_NOISE_SIZE + 20), 0, "ends in a 0");
        let mut back = back;
        back.set_opponent_noise_owned(2, false);
        assert!(back.opponent_noise(2).is_none() && back.opponent_noise_record(2).is_some());
    }

    #[test]
    fn computed_link_power_adds_brothers_team_npcs_and_battles() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, LINK_POWER, 1900);
        let profile = |p: usize| PROFILES + p * PROFILE_SIZE;
        // Two real Brothers giving 100 and 200 (counted as 130); a server.
        data[BROTHER_SLOTS] = SLOT_REAL_BROTHER;
        data[BROTHER_SLOTS + BROTHER_SLOT_SIZE] = SLOT_REAL_BROTHER;
        data[BROTHER_SLOTS + 2 * BROTHER_SLOT_SIZE] = SLOT_SERVER;
        put_u16(&mut data, profile(1) + 0x62, 100);
        put_u16(&mut data, profile(2) + 0x62, 200);
        put_u16(&mut data, profile(3) + 0x62, 130);
        // Brother 1 on Mega Man's team: one Brother, 50.
        put_u16(&mut data, TEAM_FLAG, 0x8000);
        for p in [0, 1] {
            put_u16(&mut data, profile(p) + 0x1a, 0x0021);
        }
        data[profile(1) + PROFILE_TEAM_BONUS] = 1;
        // Luna with her quest done (100), Bud without (60), Woody (40).
        put_u32(&mut data, NPC_BROTHERS, 3);
        put_u32(&mut data, NPC_BROTHERS + 4, 4);
        put_u32(&mut data, NPC_BROTHERS + 8, 17);
        let at = FLAGS + 2 * (0x1615 >> 4);
        put_u16(&mut data, at, 1 << (0x1615 & 15));
        // Brother battles, counted as 120.
        data[BROTHER_BATTLE_LINK_POWER] = 200;
        let save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.computed_link_power(), 100 + 130 + 50 + 100 + 60 + 40 + 120);
    }

    /// NPC Brothers go in the first empty place and come out without
    /// moving the others; quests and battles count; the stored total
    /// follows every change.
    #[test]
    fn npc_brother_edits_follow_the_game_and_store_link_power() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u32(&mut data, NPC_BROTHERS, 3);
        put_u32(&mut data, NPC_BROTHERS + 8, 17);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        save.set_npc_brother(4, true);
        save.set_npc_brother(4, true);
        assert_eq!(&save.npc_brothers()[..4], &[3, 4, 17, 0]);
        save.set_npc_brother(3, false);
        assert_eq!(&save.npc_brothers()[..4], &[0, 4, 17, 0]);
        assert_eq!(save.link_power(), 60 + 40);
        save.set_help_quest_done(0x1627, true);
        assert!(save.help_quest_done(0x1627));
        save.set_help_quest_done(0x10, true);
        assert!(!save.flag(0x10), "only the help quest flags");
        save.set_brother_battle_link_power(250);
        assert_eq!(save.brother_battle_link_power(), 120);
        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.link_power(), 100 + 40 + 120);
        assert_eq!(back.link_power_parts(), LinkPowerParts { brothers: 0, team: 0, npcs: 140, battles: 120 });
    }

    #[test]
    fn equipping_abilities_lists_them_owned_with_their_check_bytes() {
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, LINK_POWER, 1900);
        // Owned once already, with a valid check byte.
        data[ABILITY_LIST_ENTRIES + 2 * 0x67] = 1;
        data[ABILITY_LIST_ENTRIES + 2 * 0x67 + 1] = test_keys().abilities[0x67] ^ 1;
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.link_power(), 1900);

        // UndrShrt level 3, and HP+50 twice.
        save.set_equipped_abilities(&[0x38c6, 0x3867, 0x3867]);
        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(&back.equipped_abilities()[..4], &[0x38c6, 0x3867, 0x3867, 0]);
        assert_eq!(back.ability_count(0x38c6), 1);
        assert_eq!(back.ability_count(0x3867), 2, "as many as are equipped");
        for (id, count) in [(0x38c6u16, 1u8), (0x3867, 2)] {
            let i = (id - FIRST_ABILITY) as usize;
            assert_eq!(back.data()[ABILITY_LIST_ENTRIES + 2 * i + 1], test_keys().abilities[i] ^ count);
        }

        // Unequipping leaves them owned.
        save.set_equipped_abilities(&[]);
        assert_eq!(save.equipped_abilities(), [0; NUM_ABILITY_SLOTS]);
        assert_eq!(save.ability_count(0x3867), 2);
    }

    #[test]
    fn rejects_other_dumps() {
        let mut dump = vec![0u8; SIZE];
        dump[0] = b'x';
        assert!(Save::new(&dump).is_err());
        assert!(Save::new(&vec![0u8; SIZE + 1]).is_err());
    }

    /// Giving a distribution card stores the owner key for this save's
    /// player ID and the flag, as the game's distribution screen does.
    #[test]
    fn giving_a_distribution_card_stores_its_owner_key() {
        let mut data = vec![0u8; DATA_SIZE];
        data[PLAYER_ID..PLAYER_ID + PLAYER_ID_SIZE].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0xff]);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        assert_eq!(save.owner_key_valid(0x0ce), Some(false));
        assert_eq!(save.owner_key_valid(0x001), None);
        save.set_card_count(0x0ce, 1);
        assert_eq!(save.owner_key_valid(0x0ce), Some(true));
        assert_eq!(save.owner_key_valid(0x0cf), Some(false));
        // Sum 0x141: !0x141 + 0xcc2c = 0xcaea.
        assert_eq!(u32_at(save.data(), OWNER_KEYS), 0xcaea);
        assert_eq!(u16_at(save.data(), FLAGS + 0x66) & 1 << 9, 1 << 9, "flag 0x339");
        save.set_card_count(0x0cf, 2);
        assert_eq!(u32_at(save.data(), OWNER_KEYS + 4), (!0x141u16).wrapping_add(0xb801) as u32);
    }

    /// A 512 KB dump whose upper half is erased (what some emulators
    /// write) is this flash, and an edit keeps its length.
    #[test]
    fn takes_a_longer_dump_with_its_rest_erased() {
        use save::Save as _;
        let mut dump = flash_with(&vec![0u8; DATA_SIZE]);
        dump.resize(2 * SIZE, 0xff);
        let mut save = Save::new(&dump).unwrap();
        save.set_zenny(1234);
        let out = save.to_sram_dump();
        assert_eq!(out.len(), 2 * SIZE);
        assert_eq!(Save::new(&out).unwrap().zenny(), 1234);
        dump[SIZE + 7] = 0;
        assert!(Save::new(&dump).is_err());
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
            sango_gamesupport_common_dataview::rom::unlz77(&mut &packed[..]).unwrap(),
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
            write_bank(&mut flash, &region, data, true);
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
        assert_eq!(bank.counter, 2, "one past the first write's 1");

        let back = Save::new(&out).unwrap();
        assert_eq!(back.zenny(), 123456);
        assert_eq!(back.card_count(1), 3);
        assert!(back.card_count_valid(1));
        assert_eq!(u16_at(&back.data, CARD_LIST_ENTRIES + 4 + 2), 0xffff, "first got: takes the order counter");
        assert_eq!(u16_at(&back.data, CARD_LIST), 0xfffe);
        assert_eq!(back.folder_card(2, 29), 0x1ab);
    }

    #[test]
    fn box_counts_leave_out_the_folders() {
        use sango_gamesupport_common_dataview::save::ChipsView as _;
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST, 0xffff);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        save.set_card_count(1, 3);
        save.set_card_count(2, 1);
        save.set_folder_card(0, 0, 1);
        save.set_folder_card(3, 29, 1);
        save.set_folder_card(1, 0, 2);
        save.set_folder_card(1, 1, 2);
        // A Brother's folder isn't the player's: its copies stay in the box.
        save.set_folder_card(FIRST_BROTHER_FOLDER, 0, 1);
        let counts = ChipsView { save: &save }.box_counts();
        assert_eq!(counts[1], 1);
        assert_eq!(counts[2], 0, "never below none");
    }

    #[test]
    fn arranging_the_box_lists_it_in_the_order_given() {
        use sango_gamesupport_common_dataview::save::ChipsViewMut as _;
        let mut data = vec![0u8; DATA_SIZE];
        put_u16(&mut data, CARD_LIST, 0xffff);
        let mut save = Save::new(&flash_with(&data)).unwrap();
        for card in [1, 2, 3, 4] {
            save.set_card_count(card, 2);
        }
        save.set_card_count(5, 1);
        save.set_folder_card(0, 0, 5);
        ChipsView { save: &mut save }.arrange_box(&[4, 1, 5, 3, 2]);

        let order = |save: &Save, card: usize| u16_at(&save.data, CARD_LIST_ENTRIES + card * 4 + 2);
        let mut box_cards = vec![1, 2, 3, 4];
        box_cards.sort_by_key(|&card| order(&save, card));
        assert_eq!(box_cards, [4, 1, 3, 2]);
        // The folder's card sits past the box, and a new card goes first.
        assert_eq!(order(&save, 5), 0xffff);
        assert_eq!(order(&save, 2), 0xfffe);
        assert_eq!(u16_at(&save.data, CARD_LIST), order(&save, 4) - 1);
        assert_eq!(save.card_count(5), 1, "counts stay");
        assert!(save.card_count_valid(4));
    }
    /// Picking DATA02 shows its data, keeps the dump on disk as it was,
    /// and boots a session with DATA02's data and small block in
    /// DATA01's place.
    #[test]
    #[ignore = "needs SF3_SAVE_DIR"]
    fn picked_file_boots_as_data01() {
        let dir = std::env::var("SF3_SAVE_DIR").unwrap();
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.extension().is_none_or(|e| e != "sav") {
                continue;
            }
            let dump = std::fs::read(&path).unwrap();
            let first = Save::new(&dump).unwrap();
            let second = Save::open(&dump, 1).unwrap();
            assert_eq!(first.files(), vec![true, true]);
            let mut save = first.clone();
            assert!(save.select_file(1));
            assert_eq!(save.selected_file(), 1);
            assert_eq!(save.data, second.data);
            assert_eq!(save.to_sram_dump(), dump, "disk image unchanged");
            assert_eq!(first.session_sram_dump(), dump, "DATA01 boots as is");
            let booted = Save::new(&save.session_sram_dump()).unwrap();
            assert_eq!(booted.data, second.data);
            assert_eq!(booted.small, second.small);
            assert_eq!(Save::open(&save.session_sram_dump(), 1).unwrap().data, second.data);
        }
    }

    /// Erasing a file leaves the other one opening, and a dump whose
    /// DATA01 was erased boots its DATA02 in DATA01's place, region
    /// headers and all. `SF3_OUT` gets the erased dumps and that image.
    #[test]
    #[ignore = "needs SF3_SAVE_DIR"]
    fn erased_file() {
        let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
        let dump = std::fs::read(dir.join("rj_us_libra.sav")).unwrap();
        let save = Save::new(&dump).unwrap();
        let second = Save::open(&dump, 1).unwrap();
        let no_first = save.erase_file(0).unwrap();
        let no_second = save.erase_file(1).unwrap();
        assert_eq!(no_first[..0x100], dump[..0x100], "header kept");
        assert_eq!(no_first[0x100..0xef00], vec![0xff; 0xee00][..]);
        assert_eq!(no_first[0xef00..0xf000], dump[0xef00..0xf000], "small header kept");
        assert_eq!(no_first[0xf000..0xf500], vec![0xff; 0x500][..]);
        assert_eq!(no_first[0xf500..], dump[0xf500..]);
        assert_eq!(no_second[..0xf500], dump[..0xf500]);

        let only_second = Save::new(&no_first).unwrap();
        assert_eq!(only_second.files(), vec![false, true]);
        assert_eq!(only_second.selected_file(), 1);
        assert_eq!(only_second.data, second.data);
        let none = Save::new(&only_second.erase_file(1).unwrap()).unwrap();
        assert_eq!(none.files(), vec![false, false], "the last file goes too");
        assert_eq!(none.version(), Version::RedJoker, "the tag stays");
        assert_eq!(none.erase_file(0), None);
        assert!(!only_second.clone().select_file(0));
        assert_eq!(Save::new(&no_second).unwrap().files(), vec![true, false]);

        let image = only_second.session_sram_dump();
        let booted = Save::open(&image, 0).unwrap();
        assert_eq!(booted.data, second.data);
        assert_eq!(booted.small, second.small);
        assert_eq!(only_second.to_sram_dump(), no_first, "disk image unchanged");

        if let Ok(out) = std::env::var("SF3_OUT") {
            let out = std::path::PathBuf::from(out);
            std::fs::write(out.join("no_data01.sav"), &no_first).unwrap();
            std::fs::write(out.join("no_data02.sav"), &no_second).unwrap();
            std::fs::write(out.join("no_data01_session.sav"), &image).unwrap();
            let mut picked = save.clone();
            picked.select_file(1);
            std::fs::write(out.join("pick02_session.sav"), picked.session_sram_dump()).unwrap();
        }
    }

    /// Copying a file over the other one, over an erased one, and into
    /// another dump of the same version; never across versions.
    #[test]
    #[ignore = "needs SF3_SAVE_DIR"]
    fn copied_file() {
        let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
        let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
        let (libra, gemini, ba) = (read("rj_us_libra.sav"), read("rj_us_gemini.sav"), read("ba_us_ophiuca.sav"));
        let libra_save = Save::new(&libra).unwrap();
        let first = Save::open(&libra, 0).unwrap();

        // DATA01 over DATA02 of the same dump: DATA01 stays as it was.
        let out = libra_save.copy_file_into(0, &libra_save, 1).unwrap();
        assert_eq!(out[..0xf500], libra[..0xf500]);
        assert_eq!(Save::open(&out, 1).unwrap().data, first.data);
        assert_eq!(Save::open(&out, 1).unwrap().small, first.small);

        // Into an erased DATA02 of another dump.
        let gemini_erased = Save::new(&erase_file(&gemini, 1)).unwrap();
        let out = libra_save.copy_file_into(0, &gemini_erased, 1).unwrap();
        let back = Save::new(&out).unwrap();
        assert_eq!(back.files(), vec![true, true]);
        assert_eq!(Save::open(&out, 1).unwrap().data, first.data);
        assert_eq!(out[..0xf500], gemini[..0xf500]);

        // Into an erased DATA01.
        let gemini_no_first = Save::new(&erase_file(&gemini, 0)).unwrap();
        let out = libra_save.copy_file_into(0, &gemini_no_first, 0).unwrap();
        assert_eq!(Save::open(&out, 0).unwrap().data, first.data);

        // Red Joker into Black Ace: no.
        let ba_save = Save::new(&ba).unwrap();
        assert!(!libra_save.can_copy_into(&ba_save));
        assert_eq!(libra_save.copy_file_into(0, &ba_save, 0), None);

        if let Ok(out_dir) = std::env::var("SF3_OUT") {
            std::fs::write(std::path::PathBuf::from(out_dir).join("copy_into_no_data01.sav"), &out).unwrap();
        }
    }

    /// A Red Joker dump made Black Ace's and back: Gigas, folders, flags
    /// and version follow, and converting back gives the same data.
    #[test]
    #[ignore = "needs SF3_SAVE_DIR"]
    fn converted_version() {
        // The game's keys with `SF3_ROM`, else none: then each Giga's key
        // comes from its own entry, and only a valid entry stays valid.
        rom::set_test_keys(rom::test_cart_keys());
        let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
        let dump = std::fs::read(dir.join("rj_us_libra.sav")).unwrap();
        let before = Save::new(&dump).unwrap();
        assert_eq!(convert_version(&dump, Version::RedJoker, false), None);
        let ba = convert_version(&dump, Version::BlackAce, false).unwrap();
        let after = Save::new(&ba).unwrap();
        assert_eq!(after.version(), Version::BlackAce);
        assert_eq!(after.profile_version(0), Version::BlackAce);
        assert_eq!(Save::open(&ba, 1).unwrap().version(), Version::BlackAce);
        for (b, r) in VERSION_GIGAS {
            assert_eq!(after.card_count(b as usize), before.card_count(r as usize));
            assert_eq!(after.card_count(r as usize), before.card_count(b as usize));
            assert!(after.card_count_valid(b as usize) && after.card_count_valid(r as usize));
            assert_eq!(after.flag(0xa80 + b as usize), before.flag(0xa80 + r as usize));
        }
        for folder in 0..NUM_FOLDERS {
            for slot in 0..FOLDER_SIZE {
                let card = before.folder_card(folder, slot);
                let want = VERSION_GIGAS
                    .iter()
                    .find_map(|&(b, r)| (card == r).then_some(b).or((card == b).then_some(r)))
                    .unwrap_or(card);
                assert_eq!(after.folder_card(folder, slot), want);
            }
        }
        assert_eq!(after.flag(0x18c5), before.flag(0x18c6));
        // Back and forth again gives the same file (the first pass also
        // redid the swapped entries' check bytes, so compare from there).
        let rj = convert_version(&ba, Version::RedJoker, false).unwrap();
        let ba_again = Save::new(&convert_version(&rj, Version::BlackAce, false).unwrap()).unwrap();
        assert_eq!(ba_again.data, after.data, "and back again");
        if let Ok(out) = std::env::var("SF3_OUT") {
            std::fs::write(std::path::PathBuf::from(&out).join("libra_as_ba.sav"), &ba).unwrap();
            let ophiuca = std::fs::read(dir.join("ba_us_ophiuca.sav")).unwrap();
            let as_rj = convert_version(&ophiuca, Version::RedJoker, false).unwrap();
            assert_eq!(Save::new(&as_rj).unwrap().version(), Version::RedJoker);
            std::fs::write(std::path::PathBuf::from(out).join("ophiuca_as_rj.sav"), &as_rj).unwrap();
        }
    }

    /// With no cart read, a count change keeps each entry as valid as it
    /// was, and a version change keeps the swapped Gigas valid.
    #[test]
    fn without_keys_entries_stay_as_valid_as_they_were() {
        let keys = rom::test_check_keys();
        let mut data = vec![0u8; DATA_SIZE];
        for card in 0..NUM_LISTED_CARDS {
            data[CARD_LIST_ENTRIES + card * 4 + 1] = keys.cards[card];
        }
        for i in 0..NUM_LISTED_ABILITIES {
            data[ABILITY_LIST_ENTRIES + 2 * i + 1] = keys.abilities[i];
        }
        // One bad entry, which must stay bad.
        data[CARD_LIST_ENTRIES + 7 * 4 + 1] ^= 0x40;
        let mut save = Save::new(&flash_with(&data)).unwrap();
        rom::set_test_keys(None);
        save.set_card_count(5, 12);
        save.set_card_count(7, 3);
        save.set_ability_count(FIRST_ABILITY + 2, 4);
        save.convert_version(match save.version() {
            Version::RedJoker => Version::BlackAce,
            Version::BlackAce => Version::RedJoker,
        }, false);
        rom::set_test_keys(Some(keys));
        assert_eq!(save.card_count(5), 12);
        assert!(save.card_count_valid(5));
        assert!(!save.card_count_valid(7), "a bad entry stays bad");
        let at = ABILITY_LIST_ENTRIES + 2 * 2;
        assert_eq!(save.data()[at + 1], keys.abilities[2] ^ 4);
        for (b, r) in VERSION_GIGAS {
            assert!(save.card_count_valid(b as usize) && save.card_count_valid(r as usize));
        }
    }

    /// Under a package that lets either version's Gigas be used, the
    /// conversion leaves them where they are: only the version changes.
    #[test]
    fn kept_gigas_stay_where_they_are() {
        let keys = rom::test_check_keys();
        let mut data = vec![0u8; DATA_SIZE];
        for card in 0..NUM_LISTED_CARDS {
            data[CARD_LIST_ENTRIES + card * 4 + 1] = keys.cards[card];
        }
        let mut save = Save::new(&flash_with(&data)).unwrap();
        rom::set_test_keys(Some(keys));
        let (b, r) = (VERSION_GIGAS[0].0 as usize, VERSION_GIGAS[0].1 as usize);
        save.set_card_count(b, 1);
        let at = Save::folder_card_at(0, 0);
        put_u16(&mut save.data, at, b as u16);
        let to = match save.version() {
            Version::RedJoker => Version::BlackAce,
            Version::BlackAce => Version::RedJoker,
        };
        let mut swapped = save.clone();
        swapped.convert_version(to, false);
        assert_eq!(swapped.folder_card(0, 0), r as u16, "swapped without the package");
        save.convert_version(to, true);
        assert_eq!(save.version(), to);
        assert_eq!(save.profile_version(0), to);
        assert_eq!(save.folder_card(0, 0), b as u16);
        assert_eq!((save.card_count(b), save.card_count(r)), (1, 0));
    }
}
