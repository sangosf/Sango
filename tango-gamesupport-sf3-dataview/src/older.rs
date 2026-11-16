//! Battle Card pictures of Star Force 1 and 2, read from those games'
//! ROMs: art some Noise Cards borrow for cards SF3 doesn't have. Nothing
//! is built in; the ROM scan offers every cart it doesn't support here
//! ([`Scan`]), and a game whose ROM it didn't find has no pictures.
//!
//! Both games keep the pictures in `datbin/com/battlecard.bin` (SF1 in
//! archive entry 3, SF2 in entry 0): a 0x68-byte sprite header, the
//! pictures at 0x80C bytes each (a 12-byte header, 64 4-bit tiles laid
//! out like SF3's), then the palettes at 0x24 bytes each (a 4-byte
//! header, 16 BGR555 colours). The card tables are in the ARM9 image
//! (RE notes sf1/docs/card_art.md, sf2/docs/card_art.md).

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tango_gamesupport_common_dataview::nds;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Game {
    Sf1,
    Sf2,
}

const PICTURE_START: usize = 0x68;
const PICTURE_SIZE: usize = 0x80c;
const PALETTE_SIZE: usize = 0x24;
/// Card IDs in SF1's card table: 0x000-0x15F.
const SF1_CARD_SLOTS: usize = 0x160;
/// SF2's card groups.
const SF2_GROUPS: usize = 7;

/// The game a cart is, by its game code: SF1 is A6A? / A6B? / A6C?
/// (Pegasus, Leo, Dragon), SF2 YRV? / YRW? (Ninja, Saurian).
fn game_of(rom: &[u8]) -> Option<Game> {
    match rom.get(0x0c..0x0f)? {
        b"A6A" | b"A6B" | b"A6C" => Some(Game::Sf1),
        b"YRV" | b"YRW" => Some(Game::Sf2),
        _ => None,
    }
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn half(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

/// Entry `index` of an archive, stored plain.
fn archive_entry(archive: &[u8], index: usize) -> Option<&[u8]> {
    let (offset, size) = (word(archive, 8 * index)? as usize, word(archive, 8 * index + 4)? & 0x7fff_ffff);
    archive.get(offset..offset + size as usize)
}

/// Where the palettes start: after the pictures, each of which opens
/// with the header (64, 64, 12).
fn palette_start(block: &[u8]) -> usize {
    let mut at = PICTURE_START;
    while block.get(at..at + 8) == Some(&[64, 0, 64, 0, 12, 0, 0, 0]) {
        at += PICTURE_SIZE;
    }
    at
}

/// The picture at `picture` with the palette at `palette`, both offsets
/// into the block at their headers.
fn render(block: &[u8], picture: usize, palette: usize) -> Option<image::RgbaImage> {
    crate::rom::picture(
        block.get(picture..picture + PICTURE_SIZE)?,
        block.get(palette + 4..palette + PALETTE_SIZE)?,
    )
}

/// SF1: card n's entry is `table + n * stride` (0x2C, or 0x34 on the EU
/// carts), its last two words the picture's and palette's offsets in
/// the block (0 = none). The table is found by cards 1 and 2, whose
/// pictures are the first two.
fn sf1_cards(arm9: &[u8], block: &[u8]) -> HashMap<u16, image::RgbaImage> {
    let palettes = palette_start(block);
    let pair = |picture: usize, palette: usize| {
        let mut bytes = (picture as u32).to_le_bytes().to_vec();
        bytes.extend((palette as u32).to_le_bytes());
        bytes
    };
    let (one, two) = (
        pair(PICTURE_START, palettes),
        pair(PICTURE_START + PICTURE_SIZE, palettes + PALETTE_SIZE),
    );
    let table = arm9.windows(8).enumerate().filter(|(_, w)| *w == one).find_map(|(at, _)| {
        (0x20..0x40)
            .step_by(4)
            .find(|stride| arm9.get(at + stride..at + stride + 8) == Some(&two[..]))
            .and_then(|stride| Some(((at + 8).checked_sub(2 * stride)?, stride)))
    });
    let Some((table, stride)) = table else {
        return HashMap::new();
    };
    (1..SF1_CARD_SLOTS)
        .filter_map(|id| {
            let entry = table + id * stride + stride - 8;
            let (picture, palette) = (word(arm9, entry)? as usize, word(arm9, entry + 4)? as usize);
            if picture == 0 {
                return None;
            }
            Some((id as u16, render(block, picture, palette)?))
        })
        .collect()
}

/// SF1's Andromeda (0x0F7): its battlecard.bin picture is a blank
/// placeholder; the game draws the real one from the ARM9 image, the
/// picture and palette in the same format as battlecard.bin's, at
/// (picture, palette) by region (the game code's last letter).
const ANDROMEDA: u16 = 0x0f7;
fn andromeda(arm9: &nds::Overlay, region: u8) -> Option<image::RgbaImage> {
    let (picture, palette) = match region {
        b'E' => (0x020f_a798, 0x020f_a774),
        b'P' => (0x020f_b378, 0x020f_b354),
        b'J' => (0x0210_6ed4, 0x0210_6e6c),
        _ => return None,
    };
    let (picture, palette) = (arm9.get(picture), arm9.get(palette));
    // Both headers, so an address that moved gives no art, not noise.
    if picture.get(..8) != Some(&[64, 0, 64, 0, 12, 0, 0, 0]) || palette.get(..2) != Some(&[5, 0]) {
        return None;
    }
    crate::rom::picture(picture.get(..PICTURE_SIZE)?, palette.get(4..PALETTE_SIZE)?)
}

/// SF2: a list of card groups, 12 bytes each (u32 address, u16 first
/// card ID, u16 count, u32 entry size), found by its second group: card
/// 1 on, 150 cards of 24 bytes. An entry's u16 at +8 is its picture
/// number + 1, at +0xA its palette number + 1 (0 = none).
fn sf2_cards(arm9: &nds::Overlay, block: &[u8]) -> HashMap<u16, image::RgbaImage> {
    let image = arm9.bytes();
    let group = |at: usize| Some((word(image, at)?, half(image, at + 4)?, half(image, at + 6)?, word(image, at + 8)?));
    let Some(list) = (0..image.len().saturating_sub(12 * SF2_GROUPS))
        .step_by(4)
        .find(|&at| matches!(group(at + 12), Some((address, 1, 150, 24)) if address >> 24 == 2))
    else {
        return HashMap::new();
    };
    let palettes = palette_start(block);
    let mut cards = HashMap::new();
    for g in 0..SF2_GROUPS {
        let Some((address, first, count, size)) = group(list + 12 * g) else {
            continue;
        };
        let entries = arm9.get(address);
        for i in 0..count as usize {
            let id = first as usize + i;
            let entry = i * size as usize;
            let (Some(picture), Some(palette)) = (half(entries, entry + 8), half(entries, entry + 0xa)) else {
                continue;
            };
            if id == 0 || picture == 0 || palette == 0 {
                continue;
            }
            let picture = PICTURE_START + (picture as usize - 1) * PICTURE_SIZE;
            let palette = palettes + (palette as usize - 1) * PALETTE_SIZE;
            if let Some(img) = render(block, picture, palette) {
                cards.insert(id as u16, img);
            }
        }
    }
    cards
}

/// Every Battle Card picture of an SF1 or SF2 cart, by card ID; `None`
/// for any other cart.
pub fn read(rom: &[u8]) -> Option<(Game, HashMap<u16, image::RgbaImage>)> {
    let game = game_of(rom)?;
    let cart = nds::Cart::new(rom.to_vec());
    let arm9 = cart.arm9()?;
    let archive = cart.file("/datbin/com/battlecard.bin");
    let cards = match game {
        Game::Sf1 => {
            let mut cards = sf1_cards(arm9.bytes(), archive_entry(archive, 3)?);
            if let Some(picture) = andromeda(&arm9, *rom.get(0x0f)?) {
                cards.insert(ANDROMEDA, picture);
            }
            cards
        }
        Game::Sf2 => sf2_cards(&arm9, archive_entry(archive, 0)?),
    };
    (!cards.is_empty()).then_some((game, cards))
}

type Pictures = Arc<HashMap<u16, image::RgbaImage>>;

/// What the last ROM scan found, and how many scans have installed one.
static FOUND: RwLock<(u64, [Option<Pictures>; 2])> = RwLock::new((0, [None, None]));

fn slot(game: Game) -> usize {
    match game {
        Game::Sf1 => 0,
        Game::Sf2 => 1,
    }
}

/// One ROM scan's SF1 and SF2 carts: offer each cart the scan doesn't
/// support, then [`finish`](Scan::finish) to make them the ones the
/// pictures come from. The first cart of each game wins (the pictures
/// are the same in every version).
#[derive(Default)]
pub struct Scan {
    found: [Option<Pictures>; 2],
}

impl Scan {
    pub fn offer(&mut self, rom: &[u8]) {
        let Some(game) = game_of(rom) else {
            return;
        };
        if self.found[slot(game)].is_some() {
            return;
        }
        if let Some((game, cards)) = read(rom) {
            self.found[slot(game)] = Some(Arc::new(cards));
        }
    }

    pub fn finish(self) {
        let mut found = FOUND.write().unwrap_or_else(|e| e.into_inner());
        found.0 += 1;
        found.1 = self.found;
    }
}

/// Card `id`'s picture from the last scan's `game` cart; `None` when the
/// scan found no such cart or the card has no picture.
pub fn picture(game: Game, id: u16) -> Option<image::RgbaImage> {
    let found = FOUND.read().unwrap_or_else(|e| e.into_inner());
    found.1[slot(game)].as_ref()?.get(&id).cloned()
}

/// Whether the last scan found a `game` cart (any version or region).
pub fn found(game: Game) -> bool {
    FOUND.read().unwrap_or_else(|e| e.into_inner()).1[slot(game)].is_some()
}

/// Goes up with every scan, so a cache of [`picture`]s knows to refresh.
pub fn generation() -> u64 {
    FOUND.read().unwrap_or_else(|e| e.into_inner()).0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads every SF1/SF2 cart in `SF_OLDER_ROMS` (a folder of .nds
    /// files), as the RE notes' tools/card_art.py exports them: 232 SF1
    /// cards; 291 SF2 cards on the US/JP carts, 241 on the EU ones.
    /// Writes them as PNGs to `SF_OLDER_ART_OUT` when it is set.
    #[test]
    #[ignore = "needs SF1/SF2 ROMs"]
    fn reads_older_carts() {
        let dir = std::env::var("SF_OLDER_ROMS").unwrap();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rom = std::fs::read(&path).unwrap();
            let Some((game, cards)) = read(&rom) else {
                continue;
            };
            let code = String::from_utf8_lossy(&rom[0x0c..0x10]).into_owned();
            let expected = match (game, code.as_bytes()[3]) {
                (Game::Sf1, _) => 232,
                (Game::Sf2, b'P') => 241,
                (Game::Sf2, _) => 291,
            };
            eprintln!("{code}: {} cards", cards.len());
            assert_eq!(cards.len(), expected, "{code}");
            assert!(cards.values().all(|c| c.dimensions() == (72, 54)));
            if game == Game::Sf1 {
                // Andromeda's real picture, not the blank placeholder.
                let andromeda = &cards[&ANDROMEDA];
                assert!(andromeda.pixels().any(|p| p != andromeda.get_pixel(0, 0)), "{code}");
            }
            if let Ok(out) = std::env::var("SF_OLDER_ART_OUT") {
                for (id, card) in &cards {
                    card.save(format!("{out}/{code}_{id:03x}.png")).unwrap();
                }
            }
        }
    }
}
