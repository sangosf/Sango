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
//! The pictures are in `card.bin`, an archive of the same shape: a
//! card's table entry names the picture (shared by a card family) and
//! its palette (one per card). See [`picture`] and the RE notes'
//! `docs/card_art.md`. The small list icons the game draws aren't
//! mapped, so a card's icon is its picture, scaled down.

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
    /// The picture archive.
    pictures: &'static str,
}

/// Mega Man Star Force 3: Red Joker, US.
pub static CRRE_00: Offsets = Offsets {
    cards: 0x020d18e4,
    version: 1,
    names: ("/datbin/eng/mess_static.bin", 15),
    descriptions: ("/datbin/eng/mess_sub.bin", 1),
    pictures: "/datbin/com/card.bin",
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
            _ => {}
        }
    }
    text.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n")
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
fn picture(tiles: &[u8], palette: &[u8]) -> Option<image::RgbaImage> {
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

/// The list icon: the picture fitted into 28x28, the size the folder
/// rows draw an icon at, so it is drawn one pixel for one.
fn icon(picture: &image::RgbaImage) -> image::RgbaImage {
    let scale = 28.0 / picture.width().max(picture.height()) as f32;
    let (w, h) = (
        (picture.width() as f32 * scale).round() as u32,
        (picture.height() as f32 * scale).round() as u32,
    );
    image::imageops::resize(picture, w, h, image::imageops::FilterType::Lanczos3)
}

pub struct Assets {
    offsets: &'static Offsets,
    cards: Vec<[u8; 16]>,
    names: Vec<String>,
    descriptions: Vec<String>,
    /// Each card's picture and icon, by card ID - 1.
    pictures: Vec<Option<(image::RgbaImage, image::RgbaImage)>>,
}

impl Assets {
    pub fn new(offsets: &'static Offsets, rom: Vec<u8>) -> Self {
        let cart = nds::Cart::new(rom);
        let arm9 = Arm9 { rom: cart.rom() };
        let table = arm9.get(offsets.cards);
        let cards: Vec<[u8; 16]> = table
            .chunks_exact(16)
            .take(NUM_CARDS)
            .map(|c| c.try_into().unwrap())
            .collect();
        let archive = cart.file(offsets.pictures);
        let pictures = cards
            .iter()
            .map(|card: &[u8; 16]| {
                let family = u16::from_le_bytes([card[4], card[5]]) as usize;
                let palette = u16::from_le_bytes([card[6], card[7]]) as usize;
                if family == 0 || palette == 0 {
                    return None;
                }
                let picture = picture(&archive_entry(archive, family)?, &archive_entry(archive, palette)?)?;
                let icon = icon(&picture);
                Some((picture, icon))
            })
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
            pictures,
        }
    }

    fn raw(&self, id: usize) -> Option<&[u8; 16]> {
        self.cards.get(id.checked_sub(1)?)
    }

    fn pictures(&self, id: usize) -> Option<&(image::RgbaImage, image::RgbaImage)> {
        self.pictures.get(id.checked_sub(1)?)?.as_ref()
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
        self.assets
            .pictures(self.id)
            .map(|(_, icon)| icon.clone())
            .unwrap_or_else(|| image::RgbaImage::new(28, 21))
    }

    fn image(&self) -> image::RgbaImage {
        self.assets
            .pictures(self.id)
            .map(|(picture, _)| picture.clone())
            .unwrap_or_else(|| image::RgbaImage::new(72, 54))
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
        // Standard, Mega, Giga: the shown sizes.
        assert_eq!(card(0x001).image().dimensions(), (72, 54));
        assert_eq!(card(0x0c4).image().dimensions(), (108, 84), "WingBlade, a Giga card");
        let with_pictures = (1..=LAST_CARD).filter(|&id| assets.pictures(id).is_some()).count();
        eprintln!("{with_pictures} cards with a picture");
        if let Ok(dir) = std::env::var("SF3_ART_OUT") {
            for id in [0x001, 0x089, 0x0c4, 0x0d0, 0x112, 0x18d] {
                card(id).image().save(format!("{dir}/{id:03x}.png")).unwrap();
                card(id).icon().save(format!("{dir}/{id:03x}_icon.png")).unwrap();
            }
        }
    }
}
