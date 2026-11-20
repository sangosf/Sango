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
