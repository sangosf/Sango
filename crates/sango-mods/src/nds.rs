//! The DS cartridge as named regions, and the rebuild that swaps them.
//!
//! A change never names a position in the image. It names a *region*:
//! the ARM9 or ARM7 binary, an ARM9 overlay by id, or a file by its
//! path in the name table. The game itself reaches all of these through
//! the header and the file allocation table, so a region can grow or
//! shrink and everything after it can move: the rebuild rewrites those
//! tables, and the game follows them.
//!
//! The rebuild keeps everything it doesn't have to touch byte for byte.
//! Blocks keep their order and their padding; only a block that no
//! longer fits its slot pushes the ones after it along, by a whole
//! number of 0x200-byte sectors so every start stays aligned. A rebuild
//! with no replacements returns the input unchanged.

use crate::Error;
use std::collections::{BTreeMap, HashMap};

const ARM9_OFFSET: usize = 0x20;
const ARM9_LEN: usize = 0x2c;
const ARM7_OFFSET: usize = 0x30;
const ARM7_LEN: usize = 0x3c;
const FNT_OFFSET: usize = 0x40;
const FNT_LEN: usize = 0x44;
const FAT_OFFSET: usize = 0x48;
const FAT_LEN: usize = 0x4c;
const OVT9_OFFSET: usize = 0x50;
const OVT9_LEN: usize = 0x54;
const OVT7_OFFSET: usize = 0x58;
const OVT7_LEN: usize = 0x5c;
const BANNER_OFFSET: usize = 0x68;
const USED_SIZE: usize = 0x80;
const CAPACITY_SHIFT: usize = 0x14;
const HEADER_CRC: usize = 0x15e;
const HEADER_SIZE: usize = 0x200;

const FAT_ENTRY: usize = 8;
const OVERLAY_ENTRY: usize = 0x20;
/// In an overlay entry's last word: the overlay is compressed, and its
/// stored size.
const OVERLAY_COMPRESSED: usize = 0x0100_0000;
const OVERLAY_STORED_SIZE: usize = 0x00ff_ffff;
/// Every block starts on a sector boundary.
const ALIGN: usize = 0x200;
/// The ARM9 binary can be followed by a 12-byte "nitrocode" footer
/// that its stored length doesn't count.
const NITROCODE: u32 = 0xdec0_0621;
const NITROCODE_FOOTER: usize = 12;

/// Something a change can name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Region {
    Arm9,
    Arm7,
    /// An ARM9 overlay, by its id in the overlay table.
    Overlay(u32),
    /// A file, by its `/`-joined path in the name table.
    File(String),
}

impl Region {
    /// The ARM9/ARM7 binaries and the overlays: the regions whose
    /// size is also a memory layout.
    pub fn is_code(&self) -> bool {
        !matches!(self, Region::File(_))
    }
}

impl std::fmt::Display for Region {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Region::Arm9 => f.write_str("arm9"),
            Region::Arm7 => f.write_str("arm7"),
            Region::Overlay(id) => write!(f, "overlay/{id}"),
            Region::File(path) => f.write_str(path),
        }
    }
}

impl std::str::FromStr for Region {
    type Err = Error;

    /// `arm9`, `arm7`, `overlay/N`, or a file path.
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(match s {
            "arm9" => Region::Arm9,
            "arm7" => Region::Arm7,
            _ => match s.strip_prefix("overlay/") {
                Some(id) => Region::Overlay(
                    id.parse()
                        .map_err(|_| Error::Invalid(format!("bad overlay id in {s:?}")))?,
                ),
                None if !s.is_empty() && !s.starts_with('/') && !s.contains("//") => Region::File(s.to_owned()),
                None => return Err(Error::Invalid(format!("bad region {s:?}"))),
            },
        })
    }
}

/// What a block of the image is, so the rebuild knows which table
/// entry points at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Owner {
    /// Pointed at by a header offset field, sized by a header length
    /// field (or a fixed size, for the banner).
    Header { offset: usize, len: Option<usize> },
    /// File allocation table entry `n`.
    Fat(usize),
}

#[derive(Debug, Clone, Copy)]
struct Block {
    owner: Owner,
    start: usize,
    len: usize,
}

/// A parsed cartridge image.
pub struct Cart {
    rom: Vec<u8>,
    blocks: Vec<Block>,
    /// FAT ids by region, for every overlay and named file.
    fat_ids: HashMap<Region, usize>,
    /// The other direction, for every FAT id that has a name.
    regions: BTreeMap<usize, Region>,
}

fn word(rom: &[u8], at: usize) -> Result<usize, Error> {
    rom.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
        .ok_or_else(|| Error::BadRom(format!("read past the end at {at:#x}")))
}

fn half(rom: &[u8], at: usize) -> Result<usize, Error> {
    rom.get(at..at + 2)
        .map(|b| u16::from_le_bytes(b.try_into().unwrap()) as usize)
        .ok_or_else(|| Error::BadRom(format!("read past the end at {at:#x}")))
}

fn put_word(rom: &mut [u8], at: usize, value: usize) {
    rom[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
}

fn align_up(n: usize) -> usize {
    n.div_ceil(ALIGN) * ALIGN
}

/// The banner's size follows from its version.
fn banner_len(rom: &[u8], at: usize) -> Result<usize, Error> {
    Ok(match half(rom, at)? {
        0x0001 => 0x840,
        0x0002 => 0x940,
        0x0003 => 0xa40,
        0x0103 => 0x23c0,
        v => return Err(Error::BadRom(format!("unknown banner version {v:#x}"))),
    })
}

/// CRC-16/MODBUS, the header checksum.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xffff;
    for &byte in data {
        crc ^= byte as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xa001 } else { crc >> 1 };
        }
    }
    crc
}

impl Cart {
    pub fn parse(rom: Vec<u8>) -> Result<Self, Error> {
        if rom.len() < HEADER_SIZE {
            return Err(Error::BadRom("shorter than a header".into()));
        }
        let mut blocks = Vec::new();
        let mut header_block = |offset: usize, len: Option<usize>, fixed: Option<usize>| -> Result<(), Error> {
            let start = word(&rom, offset)?;
            let size = match (len, fixed) {
                (Some(len), _) => word(&rom, len)?,
                (None, Some(size)) => size,
                (None, None) => unreachable!(),
            };
            if start != 0 && size != 0 {
                blocks.push(Block {
                    owner: Owner::Header { offset, len },
                    start,
                    len: size,
                });
            }
            Ok(())
        };
        header_block(ARM9_OFFSET, Some(ARM9_LEN), None)?;
        header_block(ARM7_OFFSET, Some(ARM7_LEN), None)?;
        header_block(FNT_OFFSET, Some(FNT_LEN), None)?;
        header_block(FAT_OFFSET, Some(FAT_LEN), None)?;
        header_block(OVT9_OFFSET, Some(OVT9_LEN), None)?;
        header_block(OVT7_OFFSET, Some(OVT7_LEN), None)?;
        let banner = word(&rom, BANNER_OFFSET)?;
        if banner != 0 {
            header_block(BANNER_OFFSET, None, Some(banner_len(&rom, banner)?))?;
        }

        let fat = word(&rom, FAT_OFFSET)?;
        let fat_count = word(&rom, FAT_LEN)? / FAT_ENTRY;
        for id in 0..fat_count {
            let start = word(&rom, fat + id * FAT_ENTRY)?;
            let end = word(&rom, fat + id * FAT_ENTRY + 4)?;
            if end < start || end > rom.len() {
                return Err(Error::BadRom(format!("file {id} has a bad extent {start:#x}..{end:#x}")));
            }
            blocks.push(Block {
                owner: Owner::Fat(id),
                start,
                len: end - start,
            });
        }
        for b in &blocks {
            if b.start < HEADER_SIZE || b.start + b.len > rom.len() {
                return Err(Error::BadRom(format!("a block lies outside the image at {:#x}", b.start)));
            }
        }
        // Zero-length entries sort ahead of whatever shares their start,
        // so they never own the slot that follows them.
        blocks.sort_by_key(|b| (b.start, b.len));

        let mut fat_ids = HashMap::new();
        let ovt9 = word(&rom, OVT9_OFFSET)?;
        for n in 0..word(&rom, OVT9_LEN)? / OVERLAY_ENTRY {
            let entry = ovt9 + n * OVERLAY_ENTRY;
            fat_ids.insert(Region::Overlay(word(&rom, entry)? as u32), word(&rom, entry + 0x18)?);
        }
        walk_fnt(&rom, &mut fat_ids)?;
        let regions = fat_ids.iter().map(|(r, id)| (*id, r.clone())).collect();

        Ok(Cart {
            rom,
            blocks,
            fat_ids,
            regions,
        })
    }

    pub fn rom(&self) -> &[u8] {
        &self.rom
    }

    pub fn into_rom(self) -> Vec<u8> {
        self.rom
    }

    fn block(&self, region: &Region) -> Option<&Block> {
        let owner = match region {
            Region::Arm9 => Owner::Header {
                offset: ARM9_OFFSET,
                len: Some(ARM9_LEN),
            },
            Region::Arm7 => Owner::Header {
                offset: ARM7_OFFSET,
                len: Some(ARM7_LEN),
            },
            _ => Owner::Fat(*self.fat_ids.get(region)?),
        };
        self.blocks.iter().find(|b| b.owner == owner)
    }

    /// A region's bytes, or `None` when the cart has no such region.
    pub fn get(&self, region: &Region) -> Option<&[u8]> {
        self.block(region).map(|b| &self.rom[b.start..b.start + b.len])
    }

    /// Overlay `id`'s table entry: its eight words (id, load address,
    /// size, bss size, static init start and end, file id, flags).
    pub fn overlay_entry(&self, id: u32) -> Option<[u32; 8]> {
        let ovt = word(&self.rom, OVT9_OFFSET).ok()?;
        let count = word(&self.rom, OVT9_LEN).ok()? / OVERLAY_ENTRY;
        (0..count)
            .map(|n| ovt + n * OVERLAY_ENTRY)
            .find(|&e| word(&self.rom, e).ok() == Some(id as usize))
            .map(|e| std::array::from_fn(|k| word(&self.rom, e + 4 * k).unwrap_or(0) as u32))
    }

    /// The banner (menu icon and title), when the cart has one.
    pub fn banner(&self) -> Option<&[u8]> {
        let at = word(&self.rom, BANNER_OFFSET).ok().filter(|&a| a != 0)?;
        self.rom.get(at..at + banner_len(&self.rom, at).ok()?)
    }

    /// Every region on the cart, in name order.
    pub fn regions(&self) -> impl Iterator<Item = Region> + '_ {
        [Region::Arm9, Region::Arm7]
            .into_iter()
            .filter(|r| self.block(r).is_some())
            .chain(self.regions.values().cloned())
    }

    /// The image with `replacements` swapped in, everything else kept.
    pub fn rebuild(&self, replacements: &BTreeMap<Region, Vec<u8>>) -> Result<Vec<u8>, Error> {
        let mut by_owner: HashMap<Owner, &[u8]> = HashMap::new();
        for (region, data) in replacements {
            let block = self
                .block(region)
                .ok_or_else(|| Error::NoSuchRegion(region.clone()))?;
            by_owner.insert(block.owner, data.as_slice());
        }
        if by_owner.is_empty() {
            return Ok(self.rom.clone());
        }

        let used = word(&self.rom, USED_SIZE)?.max(self.blocks.iter().map(|b| b.start + b.len).max().unwrap_or(0));
        let first = self.blocks.first().map(|b| b.start).unwrap_or(used);
        let mut out = self.rom[..first].to_vec();
        let mut placed: Vec<(Owner, usize, usize)> = Vec::with_capacity(self.blocks.len());
        let mut end = first;

        for (i, block) in self.blocks.iter().enumerate() {
            let slot_end = self.blocks.get(i + 1).map_or(used, |next| next.start).max(block.start + block.len);
            let slot = slot_end - block.start;
            let start = out.len();
            match by_owner.get(&block.owner) {
                None => {
                    out.extend_from_slice(&self.rom[block.start..slot_end]);
                    placed.push((block.owner, start, block.len));
                }
                Some(data) => {
                    out.extend_from_slice(data);
                    // Carry the ARM9 footer along: it sits just past the
                    // stored length, so a resized binary would lose it.
                    let footer_at = block.start + block.len;
                    let arm9 = block.owner
                        == Owner::Header {
                            offset: ARM9_OFFSET,
                            len: Some(ARM9_LEN),
                        };
                    if arm9 && word(&self.rom, footer_at).ok() == Some(NITROCODE as usize) {
                        out.extend_from_slice(&self.rom[footer_at..footer_at + NITROCODE_FOOTER]);
                    }
                    let taken = out.len() - start;
                    let new_slot = if taken <= slot { slot } else { align_up(taken) };
                    out.resize(start + new_slot, 0xff);
                    placed.push((block.owner, start, data.len()));
                }
            }
            end = end.max(placed.last().map(|&(_, s, l)| s + l).unwrap());
        }
        out.truncate(end.max(first));

        // Point every table at where its block landed.
        let fat = placed
            .iter()
            .find(|(o, ..)| {
                *o == Owner::Header {
                    offset: FAT_OFFSET,
                    len: Some(FAT_LEN),
                }
            })
            .map(|&(_, s, _)| s);
        for &(owner, start, len) in &placed {
            match owner {
                Owner::Header { offset, len: len_field } => {
                    put_word(&mut out, offset, start);
                    if let Some(field) = len_field {
                        put_word(&mut out, field, len);
                    }
                }
                Owner::Fat(id) => {
                    let fat = fat.ok_or_else(|| Error::BadRom("no file allocation table".into()))?;
                    put_word(&mut out, fat + id * FAT_ENTRY, start);
                    put_word(&mut out, fat + id * FAT_ENTRY + 4, start + len);
                }
            }
        }
        // The game loads an overlay by the size in its table entry, not by
        // its file's length: a resized one needs its new size there.
        let ovt9 = word(&out, OVT9_OFFSET)?;
        for n in 0..word(&out, OVT9_LEN)? / OVERLAY_ENTRY {
            let entry = ovt9 + n * OVERLAY_ENTRY;
            let region = Region::Overlay(word(&out, entry)? as u32);
            let (Some(new), Some(old)) = (replacements.get(&region), self.get(&region)) else {
                continue;
            };
            if new.len() == old.len() {
                continue;
            }
            let flags = word(&out, entry + 0x1c)?;
            if flags & OVERLAY_COMPRESSED != 0 {
                // The size field is the unpacked size; the stored one sits
                // in the flags.
                put_word(&mut out, entry + 0x1c, (flags & !OVERLAY_STORED_SIZE) | new.len());
            } else {
                put_word(&mut out, entry + 8, new.len());
            }
        }

        let used = out.len();
        put_word(&mut out, USED_SIZE, used);

        // Pad to the original image size, or the next power of two
        // when the rebuild no longer fits it, and say so in the header.
        let total = if used <= self.rom.len() {
            self.rom.len()
        } else {
            used.next_power_of_two()
        };
        out.resize(total, 0xff);
        let mut shift = out[CAPACITY_SHIFT];
        while (0x2_0000usize << shift) < total {
            shift += 1;
        }
        out[CAPACITY_SHIFT] = shift;
        let crc = crc16(&out[..HEADER_CRC]);
        out[HEADER_CRC..HEADER_CRC + 2].copy_from_slice(&crc.to_le_bytes());
        Ok(out)
    }
}

/// Walk the file name table into `out`, path → FAT id.
fn walk_fnt(rom: &[u8], out: &mut HashMap<Region, usize>) -> Result<(), Error> {
    let fnt = word(rom, FNT_OFFSET)?;
    let dirs = half(rom, fnt + 6)?;
    let mut stack = vec![(0xf000usize, String::new())];
    let mut seen = 0;
    while let Some((dir, prefix)) = stack.pop() {
        seen += 1;
        if seen > dirs.max(1) * 2 {
            return Err(Error::BadRom("the file name table loops".into()));
        }
        let entry = fnt + (dir & 0xfff) * 8;
        let mut at = fnt + word(rom, entry)?;
        let mut file = half(rom, entry + 4)?;
        loop {
            let kind = *rom
                .get(at)
                .ok_or_else(|| Error::BadRom("the file name table runs off the end".into()))?
                as usize;
            at += 1;
            if kind == 0 {
                break;
            }
            let len = kind & 0x7f;
            let name = rom
                .get(at..at + len)
                .ok_or_else(|| Error::BadRom("the file name table runs off the end".into()))?;
            let name = String::from_utf8_lossy(name);
            at += len;
            if kind & 0x80 != 0 {
                let sub = half(rom, at)?;
                at += 2;
                stack.push((sub, format!("{prefix}{name}/")));
            } else {
                out.insert(Region::File(format!("{prefix}{name}")), file);
                file += 1;
            }
        }
    }
    Ok(())
}

/// A file to add to the cart: its path in the name table (its directory
/// must exist) and its contents.
#[derive(Debug, Clone)]
pub struct NewFile {
    pub path: String,
    pub data: Vec<u8>,
}

/// An ARM9 overlay to add: its id (the next free one), its code, and the
/// overlay table entry's fields the game loads it with.
#[derive(Debug, Clone)]
pub struct NewOverlay {
    pub id: u32,
    pub data: Vec<u8>,
    pub ram_address: u32,
    pub bss_size: u32,
    pub static_init_start: u32,
    pub static_init_end: u32,
    /// The entry's last word: compression flag and stored size, 0 for
    /// plain code.
    pub flags: u32,
}

/// One directory of the name table: its subtable's entries (name, and
/// the directory id for a subdirectory), its first file's id and its
/// parent field.
struct Dir {
    entries: Vec<(Vec<u8>, Option<u16>)>,
    first: usize,
    parent: u16,
}

/// A file going in: where, in the old numbering, the directory it joins
/// (`None` for an overlay's file), and its bytes.
struct Insert {
    at: usize,
    dir: Option<usize>,
    name: Vec<u8>,
    data: Vec<u8>,
}

impl Cart {
    /// The image with `files` and `overlays` added, repacked.
    ///
    /// The numbering follows the cart's own scheme, as `ndstool` lays a
    /// cart out: overlay files come first, so a new overlay's file takes
    /// the id after the last overlay's, and a new file takes the id after
    /// its directory's last file. Every file after either moves up by
    /// one, and the name, allocation and overlay tables say so; the game
    /// finds its files through them. The image is then laid out afresh in
    /// the usual order (ARM9, overlay table, overlays, ARM7, name table,
    /// allocation table, banner, files), each block on a sector, padded
    /// to the original size.
    pub fn with_additions(&self, files: &[NewFile], overlays: &[NewOverlay]) -> Result<Vec<u8>, Error> {
        let rom = &self.rom;
        if word(rom, OVT7_LEN)? != 0 {
            return Err(Error::BadRom("adding files to a cart with ARM7 overlays isn't supported".into()));
        }
        let bad = |what: &str| Error::BadRom(what.to_owned());

        // The allocation table's files.
        let fat = word(rom, FAT_OFFSET)?;
        let fat_count = word(rom, FAT_LEN)? / FAT_ENTRY;
        let data: Vec<Vec<u8>> = (0..fat_count)
            .map(|id| {
                let start = word(rom, fat + id * FAT_ENTRY)?;
                let end = word(rom, fat + id * FAT_ENTRY + 4)?;
                rom.get(start..end).map(<[u8]>::to_vec).ok_or_else(|| bad("a file lies outside the image"))
            })
            .collect::<Result<_, Error>>()?;

        // The name table's directories.
        let fnt = word(rom, FNT_OFFSET)?;
        let dir_count = half(rom, fnt + 6)?;
        let mut dirs: Vec<Dir> = Vec::with_capacity(dir_count);
        for d in 0..dir_count {
            let entry = fnt + d * 8;
            let mut at = fnt + word(rom, entry)?;
            let mut entries = Vec::new();
            loop {
                let kind = *rom.get(at).ok_or_else(|| bad("the name table runs off the end"))? as usize;
                at += 1;
                if kind == 0 {
                    break;
                }
                let len = kind & 0x7f;
                let name = rom.get(at..at + len).ok_or_else(|| bad("the name table runs off the end"))?.to_vec();
                at += len;
                let sub = if kind & 0x80 != 0 {
                    let sub = half(rom, at)? as u16;
                    at += 2;
                    Some(sub)
                } else {
                    None
                };
                entries.push((name, sub));
            }
            dirs.push(Dir {
                entries,
                first: half(rom, entry + 4)?,
                parent: half(rom, entry + 6)? as u16,
            });
        }
        let dir_of = |dirs: &[Dir], path: &str| -> Option<usize> {
            let mut d = 0usize;
            for part in path.split('/').filter(|p| !p.is_empty()) {
                let sub = dirs[d]
                    .entries
                    .iter()
                    .find(|(n, s)| s.is_some() && n.as_slice() == part.as_bytes())?
                    .1?;
                d = (sub & 0xfff) as usize;
                if d >= dirs.len() {
                    return None;
                }
            }
            Some(d)
        };

        // The overlay table. The overlays' files are the first ones.
        let ovt9 = word(rom, OVT9_OFFSET)?;
        let ov_count = word(rom, OVT9_LEN)? / OVERLAY_ENTRY;
        let mut ovt: Vec<[u8; OVERLAY_ENTRY]> = (0..ov_count)
            .map(|n| {
                rom.get(ovt9 + n * OVERLAY_ENTRY..ovt9 + (n + 1) * OVERLAY_ENTRY)
                    .map(|e| e.try_into().unwrap())
                    .ok_or_else(|| bad("the overlay table runs off the end"))
            })
            .collect::<Result<_, Error>>()?;
        let ov_file = |e: &[u8; OVERLAY_ENTRY]| u32::from_le_bytes(e[0x18..0x1c].try_into().unwrap()) as usize;
        let ov_files: std::collections::BTreeSet<usize> = ovt.iter().map(ov_file).collect();
        let overlay_files = ov_files.len();
        if ov_files.iter().next_back().is_some_and(|&m| m + 1 != overlay_files) {
            return Err(bad("the overlays' files aren't the first ones"));
        }

        // Where each new file goes.
        let mut inserts: Vec<Insert> = Vec::new();
        for (i, o) in overlays.iter().enumerate() {
            if o.id as usize != ov_count + i {
                return Err(Error::Invalid(format!(
                    "a new overlay takes the next id ({}), not {}",
                    ov_count + i,
                    o.id
                )));
            }
            inserts.push(Insert {
                at: overlay_files,
                dir: None,
                name: Vec::new(),
                data: o.data.clone(),
            });
        }
        let mut new_names: Vec<(usize, Vec<u8>)> = Vec::new();
        for f in files {
            if self.fat_ids.contains_key(&Region::File(f.path.clone())) {
                return Err(Error::Invalid(format!("{} is already on the cart", f.path)));
            }
            let (dir_path, name) = f.path.rsplit_once('/').unwrap_or(("", f.path.as_str()));
            if name.is_empty() || name.len() > 0x7f {
                return Err(Error::Invalid(format!("bad file name in {}", f.path)));
            }
            let d = dir_of(&dirs, dir_path)
                .ok_or_else(|| Error::Invalid(format!("the cart has no directory {dir_path:?} for {}", f.path)))?;
            // Names keep the directory's sorted order, as ndstool writes
            // them: the new file's id is the one its name sorts into.
            let files_before = dirs[d]
                .entries
                .iter()
                .filter(|(n, s)| s.is_none() && n.as_slice() < name.as_bytes())
                .count();
            inserts.push(Insert {
                at: dirs[d].first + files_before,
                dir: Some(d),
                name: name.as_bytes().to_vec(),
                data: f.data.clone(),
            });
            new_names.push((d, name.as_bytes().to_vec()));
        }

        // New ids: inserts at one place keep their order, and every file
        // at or after a place moves past what goes in there.
        let mut order: Vec<usize> = (0..inserts.len()).collect();
        // Overlays before files at one place, files by name.
        order.sort_by(|&a, &b| {
            let (x, y) = (&inserts[a], &inserts[b]);
            (x.at, x.dir.is_some(), &x.name, a).cmp(&(y.at, y.dir.is_some(), &y.name, b))
        });
        let mut new_id = vec![0usize; inserts.len()];
        for (rank, &i) in order.iter().enumerate() {
            new_id[i] = inserts[i].at + rank;
        }
        let moved = |old: usize| old + inserts.iter().filter(|x| x.at <= old).count();
        let mut new_data: Vec<Option<Vec<u8>>> = vec![None; data.len() + inserts.len()];
        for (old, d) in data.into_iter().enumerate() {
            new_data[moved(old)] = Some(d);
        }
        for (i, x) in inserts.iter().enumerate() {
            new_data[new_id[i]] = Some(x.data.clone());
        }
        let new_data: Vec<Vec<u8>> = new_data
            .into_iter()
            .map(|d| d.ok_or_else(|| bad("the new numbering came out with a gap")))
            .collect::<Result<_, _>>()?;

        // Directories: a first id moves past what goes in before it (a
        // directory's own new file goes after its files, not before).
        for (d, dir) in dirs.iter_mut().enumerate() {
            let old = dir.first;
            dir.first = old
                + inserts
                    .iter()
                    .filter(|x| x.at < old || (x.at == old && x.dir != Some(d)))
                    .count();
        }
        for (d, name) in new_names {
            let at = dirs[d]
                .entries
                .iter()
                .position(|(n, s)| s.is_none() && n.as_slice() > name.as_slice())
                .unwrap_or_else(|| {
                    // After the last file, ahead of the subdirectories.
                    dirs[d].entries.iter().rposition(|(_, s)| s.is_none()).map_or(0, |i| i + 1)
                });
            dirs[d].entries.insert(at, (name, None));
        }

        // Overlay entries: their files' new ids, then the new ones.
        for e in ovt.iter_mut() {
            let id = moved(ov_file(e)) as u32;
            e[0x18..0x1c].copy_from_slice(&id.to_le_bytes());
        }
        for (i, o) in overlays.iter().enumerate() {
            let fields = [
                o.id,
                o.ram_address,
                o.data.len() as u32,
                o.bss_size,
                o.static_init_start,
                o.static_init_end,
                new_id[i] as u32,
                o.flags,
            ];
            let mut e = [0u8; OVERLAY_ENTRY];
            for (k, v) in fields.iter().enumerate() {
                e[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            ovt.push(e);
        }

        // The name table, written out again.
        let mut fnt_bytes = vec![0u8; dirs.len() * 8];
        let mut subtables: Vec<u8> = Vec::new();
        for (d, dir) in dirs.iter().enumerate() {
            let offset = (dirs.len() * 8 + subtables.len()) as u32;
            fnt_bytes[d * 8..d * 8 + 4].copy_from_slice(&offset.to_le_bytes());
            fnt_bytes[d * 8 + 4..d * 8 + 6].copy_from_slice(&(dir.first as u16).to_le_bytes());
            fnt_bytes[d * 8 + 6..d * 8 + 8].copy_from_slice(&dir.parent.to_le_bytes());
            for (name, sub) in &dir.entries {
                subtables.push(name.len() as u8 | if sub.is_some() { 0x80 } else { 0 });
                subtables.extend_from_slice(name);
                if let Some(sub) = sub {
                    subtables.extend_from_slice(&sub.to_le_bytes());
                }
            }
            subtables.push(0);
        }
        fnt_bytes.extend(subtables);

        // Lay the image out.
        let arm9_at = word(rom, ARM9_OFFSET)?;
        let arm9_len = word(rom, ARM9_LEN)?;
        let mut arm9 = rom[arm9_at..arm9_at + arm9_len].to_vec();
        if word(rom, arm9_at + arm9_len).ok() == Some(NITROCODE as usize) {
            arm9.extend_from_slice(&rom[arm9_at + arm9_len..arm9_at + arm9_len + NITROCODE_FOOTER]);
        }
        let arm7_at = word(rom, ARM7_OFFSET)?;
        let arm7 = rom[arm7_at..arm7_at + word(rom, ARM7_LEN)?].to_vec();
        let banner_at = word(rom, BANNER_OFFSET)?;
        let banner = if banner_at != 0 {
            rom[banner_at..banner_at + banner_len(rom, banner_at)?].to_vec()
        } else {
            Vec::new()
        };
        let ovt_bytes: Vec<u8> = ovt.iter().flat_map(|e| e.iter().copied()).collect();
        let overlay_files = overlay_files + overlays.len();

        let mut out = rom[..arm9_at].to_vec();
        let place = |out: &mut Vec<u8>, bytes: &[u8]| -> usize {
            let at = align_up(out.len());
            out.resize(at, 0xff);
            out.extend_from_slice(bytes);
            at
        };
        let arm9_new = place(&mut out, &arm9);
        let ovt_new = place(&mut out, &ovt_bytes);
        let mut starts = vec![0usize; new_data.len()];
        for id in 0..overlay_files {
            starts[id] = place(&mut out, &new_data[id]);
        }
        let arm7_new = place(&mut out, &arm7);
        let fnt_new = place(&mut out, &fnt_bytes);
        let fat_new = place(&mut out, &vec![0u8; new_data.len() * FAT_ENTRY]);
        let banner_new = if banner.is_empty() { 0 } else { place(&mut out, &banner) };
        for id in overlay_files..new_data.len() {
            starts[id] = place(&mut out, &new_data[id]);
        }
        for (id, start) in starts.iter().enumerate() {
            put_word(&mut out, fat_new + id * FAT_ENTRY, *start);
            put_word(&mut out, fat_new + id * FAT_ENTRY + 4, start + new_data[id].len());
        }
        put_word(&mut out, ARM9_OFFSET, arm9_new);
        put_word(&mut out, OVT9_OFFSET, ovt_new);
        put_word(&mut out, OVT9_LEN, ovt_bytes.len());
        put_word(&mut out, ARM7_OFFSET, arm7_new);
        put_word(&mut out, FNT_OFFSET, fnt_new);
        put_word(&mut out, FNT_LEN, fnt_bytes.len());
        put_word(&mut out, FAT_OFFSET, fat_new);
        put_word(&mut out, FAT_LEN, new_data.len() * FAT_ENTRY);
        put_word(&mut out, BANNER_OFFSET, banner_new);
        let used = out.len();
        put_word(&mut out, USED_SIZE, used);
        let total = if used <= rom.len() { rom.len() } else { used.next_power_of_two() };
        out.resize(total, 0xff);
        let mut capacity = out[CAPACITY_SHIFT];
        while (0x2_0000usize << capacity) < total {
            capacity += 1;
        }
        out[CAPACITY_SHIFT] = capacity;
        let crc = crc16(&out[..HEADER_CRC]);
        out[HEADER_CRC..HEADER_CRC + 2].copy_from_slice(&crc.to_le_bytes());
        Ok(out)
    }
}
