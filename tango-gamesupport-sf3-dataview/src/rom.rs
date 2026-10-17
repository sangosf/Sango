//! The DS cart's assets: the Battle Cards' stats, names and
//! descriptions — what the folder view draws from.
//!
//! The stats are the game's `gBattleCards` table in the ARM9 static
//! image (16 bytes a card: class, element, version, flags, art ids,
//! damage, star bonuses; the RE notes' `include/battle/battle_card.h`).
//! The text lives in cart files: `mess_static.bin` holds the names,
//! `mess_sub.bin` the descriptions. Both are archives of message
//! tables, LZ11-compressed where an entry's size says so, whose 16-bit
//! character codes are XORed with 0x5555.
//!
//! Card icons and artwork aren't mapped yet, so cards draw blank.

use tango_gamesupport_common_dataview::nds;
use tango_gamesupport_common_dataview::rom::ChipClass;

/// `gBattleCards` holds cards 0x001-0x197, the first at index 0; IDs past
/// 0x18d are unused entries, so no folder takes them.
pub const NUM_CARDS: usize = 407;
const LAST_CARD: usize = 0x18d;

pub struct Offsets {
    /// `gBattleCards` (RAM, in the ARM9 static image): [`NUM_CARDS`]
    /// entries of 16 bytes, card 0x001 first.
    cards: u32,
    /// The version byte a card must carry (or 0xff, both) to go in a
    /// folder of this cart.
    version: u8,
    /// The message archives, and which of their message tables hold the
    /// cards' names and descriptions (from card 0).
    names: (&'static str, usize),
    descriptions: (&'static str, usize),
}

/// Mega Man Star Force 3: Red Joker, US.
pub static CRRE_00: Offsets = Offsets {
    cards: 0x020d18e4,
    version: 1,
    names: ("/datbin/eng/mess_static.bin", 15),
    descriptions: ("/datbin/eng/mess_sub.bin", 1),
};

/// The cart image's ARM9 static binary, by RAM address.
struct Arm9<'a> {
    rom: &'a [u8],
}

impl Arm9<'_> {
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

/// One message table out of a message archive: the archive is a table
/// of (offset, size) words, a size with bit 31 set being LZ11 that runs
/// to the next entry's offset.
fn message_table(archive: &[u8], index: usize) -> Option<Vec<Vec<u16>>> {
    let word = |at: usize| archive.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let count = word(0)? as usize / 8;
    if index >= count {
        return None;
    }
    let (offset, size) = (word(8 * index)? as usize, word(8 * index + 4)?);
    let block = if size & 0x8000_0000 != 0 {
        let end = (index + 1..count)
            .filter_map(|i| Some((word(8 * i)? as usize, word(8 * i + 4)?)))
            .find(|(_, s)| *s != 0)
            .map(|(o, _)| o)
            .unwrap_or(archive.len());
        unlz11(archive.get(offset..end)?)?
    } else {
        archive.get(offset..offset + size as usize)?.to_vec()
    };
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
            _ => {}
        }
    }
    text.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n")
}

pub struct Assets {
    offsets: &'static Offsets,
    cards: Vec<[u8; 16]>,
    names: Vec<String>,
    descriptions: Vec<String>,
}

impl Assets {
    pub fn new(offsets: &'static Offsets, rom: Vec<u8>) -> Self {
        let cart = nds::Cart::new(rom);
        let arm9 = Arm9 { rom: cart.rom() };
        let table = arm9.get(offsets.cards);
        let cards = table
            .chunks_exact(16)
            .take(NUM_CARDS)
            .map(|c| c.try_into().unwrap())
            .collect();
        let text = |(file, index): (&str, usize)| {
            message_table(cart.file(file), index)
                .unwrap_or_default()
                .iter()
                .map(|m| decode(m))
                .collect::<Vec<_>>()
        };
        Self {
            offsets,
            cards,
            names: text(offsets.names),
            descriptions: text(offsets.descriptions),
        }
    }

    fn raw(&self, id: usize) -> Option<&[u8; 16]> {
        self.cards.get(id.checked_sub(1)?)
    }
}

impl tango_gamesupport_common_dataview::rom::Assets for Assets {
    /// A card a folder of this cart can hold: in the card range and for
    /// this version (or both). Class 0 isn't only the White Card's: the
    /// support cards (Invisible, Attack+10, the panel and gauge cards)
    /// carry it too, and go in folders like any other.
    fn chip_is_legal(&self, id: usize) -> bool {
        (1..=LAST_CARD).contains(&id)
            && self
                .raw(id)
                .is_some_and(|c| c[1] == self.offsets.version || c[1] == 0xff)
            && self.names.get(id).is_some_and(|n| !n.is_empty())
    }

    fn chip(&self, id: usize) -> Option<Box<dyn tango_gamesupport_common_dataview::rom::Chip + '_>> {
        self.raw(id)?;
        Some(Box::new(Chip { id, assets: self }))
    }

    fn num_chips(&self) -> usize {
        self.cards.len() + 1
    }

    /// Star Force cards have no MB.
    fn chips_have_mb(&self) -> bool {
        false
    }

    /// Battle Cards, without codes.
    fn chips_are_cards(&self) -> bool {
        true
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

impl tango_gamesupport_common_dataview::rom::Chip for Chip<'_> {
    fn name(&self) -> Option<String> {
        self.assets.names.get(self.id).filter(|n| !n.is_empty()).cloned()
    }

    fn description(&self) -> Option<String> {
        self.assets.descriptions.get(self.id).filter(|d| !d.is_empty()).cloned()
    }

    fn icon(&self) -> image::RgbaImage {
        image::RgbaImage::new(16, 16)
    }

    fn image(&self) -> image::RgbaImage {
        image::RgbaImage::new(56, 48)
    }

    fn codes(&self) -> Vec<char> {
        vec!['*']
    }

    /// The game's own numbering: 0 none, 1 fire, 2 aqua, 3 elec, 4 wood.
    fn element(&self) -> usize {
        (self.raw()[0] >> 2 & 0x7) as usize
    }

    fn class(&self) -> ChipClass {
        match self.raw()[0] & 0x3 {
            0 | 1 => ChipClass::Standard,
            2 => ChipClass::Mega,
            3 => ChipClass::Giga,
            _ => unreachable!(),
        }
    }

    fn dark(&self) -> bool {
        false
    }

    fn mb(&self) -> u8 {
        0
    }

    fn attack_power(&self) -> u32 {
        u16::from_le_bytes([self.raw()[8], self.raw()[9]]) as u32
    }

    fn library_sort_order(&self) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tango_gamesupport_common_dataview::rom::Assets as _;

    /// Against a real cart in `SF3_ROM` (RJ US).
    #[test]
    #[ignore = "needs SF3_ROM"]
    fn real_cart() {
        let assets = Assets::new(&CRRE_00, std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap());
        let card = |id| assets.chip(id).unwrap();
        assert_eq!(card(0x001).name().as_deref(), Some("Cannon"));
        assert_eq!(card(0x001).attack_power(), 40);
        assert!(matches!(card(0x001).class(), ChipClass::Standard));
        assert_eq!(card(0x005).name().as_deref(), Some("AirSpread1"));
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
    }
}
