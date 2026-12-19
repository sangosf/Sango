//! The flash container: each file's region and small region, their two
//! banks (CRC32-checked, LZ77-compressed when shorter), reading a dump
//! into a [`Save`], writing a bank back the way the game does, and
//! erasing, copying and converting files.

use super::*;

/// The flash's size, which is what a raw dump of it is.
pub const SIZE: usize = 0x40000;

/// The build tag each version writes at the head of every region.
pub const TAG_RED_JOKER: &[u8] = b"rr3_r080711";
pub const TAG_BLACK_ACE: &[u8] = b"rr3_b080711";

/// A decoded file's size.
pub const DATA_SIZE: usize = 0x7564;

/// Where each file's region header sits: DATA01, DATA02.
pub(super) const FILE_REGIONS: [usize; 2] = [0x0, 0xf500];

/// Where each file's small region header sits: DATA01, DATA02. Its 0x50
/// bytes are RJ US `0x02100264`, the struct after `gSaveData`.
pub(super) const SMALL_REGIONS: [usize; 2] = [0xef00, 0x1e400];
const SMALL_SIZE: usize = 0x50;

const BANK_MAGIC: u32 = u32::from_le_bytes(*b"BANK");
pub(super) const HEADER_SIZE: usize = 0x100;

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

/// A region header's fields (after the 0x10-byte tag).
#[derive(Clone, Copy, Debug)]
pub(super) struct Region {
    banks: usize,
    stride: usize,
    first: usize,
}

impl Region {
    /// The header at `offset`, if its CRC32 holds: the CRC of header bytes
    /// 0x00-0x2b with its own field (+0x28) zeroed.
    pub(super) fn read(flash: &[u8], offset: usize) -> Option<Self> {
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

    pub(super) fn bank(&self, index: usize) -> usize {
        self.first + index * self.stride
    }
}

/// A bank header's fields.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bank {
    pub(super) counter: u32,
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
pub(super) fn current_bank(flash: &[u8], region: &Region) -> Option<(usize, Bank)> {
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
pub(super) fn region_or_copy(flash: &mut [u8], offset: usize, from: usize) -> Option<Region> {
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
pub(super) fn write_bank(flash: &mut [u8], region: &Region, data: &[u8], compress: bool) {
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
pub(super) fn lz77(data: &[u8]) -> Vec<u8> {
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

/// One file of the flash (0 DATA01, 1 DATA02), decoded: its data, and
/// its small region's bytes when they read. None when the data doesn't.
pub(super) fn read_file(flash: &[u8], file: usize) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let region = Region::read(flash, FILE_REGIONS[file])?;
    let (offset, bank) = current_bank(flash, &region)?;
    let data = bank_data(flash, offset, &bank).filter(|d| d.len() == DATA_SIZE)?;
    let small = Region::read(flash, SMALL_REGIONS[file]).and_then(|region| {
        let (offset, bank) = current_bank(flash, &region)?;
        bank_data(flash, offset, &bank).filter(|d| d.len() == SMALL_SIZE)
    });
    Some((data, small))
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
}
