//! "Hidden" in the game's own name font, where the card's name goes.

use super::addrs::{in_ram, Addrs};
use sango_backend_melonds::Nds;

/// What stands where the card's name would with the cards hidden, in
/// the game's own name font and colours, read from the cart as it runs:
/// the label the player's packages pick (`sango_library::mods::
/// hidden_label`: かくれた, Ｈｉｄｄｅｎ in the JP carts' full-width
/// letters, or Hidden in the US carts' own), else by the cart: a US
/// cart's Hidden, a JP cart's かくれた, or Ｈｉｄｄｅｎ with an English
/// translation's font ([`TRANSLATION_FONT`]).
fn default_label(japanese: bool, translated: bool) -> &'static str {
    match (japanese, translated) {
        (false, _) => "Hidden",
        (true, true) => "Ｈｉｄｄｅｎ",
        (true, false) => "かくれた",
    }
}

/// An English translation's bold name font (the JP carts' Chinese English
/// translation adds it): u32 count, u32 bitmaps' offset, then per glyph
/// u16 code and u16 width, then 64-byte bitmaps as the game's own. The
/// game loads its glyphs as names need them, so the cart's file, not
/// the game's memory, has every letter.
const TRANSLATION_FONT: &str = "/datbin/jpn/font8_16_bold.bin";

/// One console's "Hidden": its codes and, from a translation's font
/// file, their glyphs (else read from the game's memory as it runs).
#[derive(Clone, Default)]
pub struct NameSource {
    codes: Vec<u32>,
    glyphs: Option<Vec<[u8; GLYPH_BYTES]>>,
}

impl NameSource {
    /// From the console's cart: `label`, or the cart's default.
    pub fn from_rom(rom: &[u8], label: Option<&str>) -> Self {
        let japanese = rom.get(0xf) == Some(&b'J');
        let cart = sango_gamesupport_common_dataview::nds::Cart::new(rom.to_vec());
        let font = cart.file(TRANSLATION_FONT);
        let translated = font.len() >= 8;
        let codes: Vec<u32> = label.unwrap_or(default_label(japanese, translated)).chars().map(|c| c as u32).collect();
        let glyphs = if translated { font_file_glyphs(font, &codes) } else { None };
        Self { codes, glyphs }
    }
}

/// `codes`' glyphs from a translation's font file; `None` if one is
/// missing.
fn font_file_glyphs(font: &[u8], codes: &[u32]) -> Option<Vec<[u8; GLYPH_BYTES]>> {
    let u32_at = |at: usize| font.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (count, bitmaps) = (u32_at(0)?, u32_at(4)?);
    codes
        .iter()
        .map(|&code| {
            let g = (0..count).find(|&g| font.get(8 + 4 * g..10 + 4 * g) == Some(&(code as u16).to_le_bytes()[..]))?;
            font.get(bitmaps + GLYPH_BYTES * g..bitmaps + GLYPH_BYTES * (g + 1)).map(|b| b.try_into().unwrap())
        })
        .collect()
}

/// The name: 8x16 cells from (112, 168), 8 px apart.
pub(super) const NAME_X: usize = 112;
pub(super) const NAME_Y: usize = 168;
const GLYPH_W: usize = 8;
pub(super) const GLYPH_H: usize = 16;
/// A glyph's 4bpp bitmap (low nibble the left pixel).
const GLYPH_BYTES: usize = GLYPH_W * GLYPH_H / 2;
/// Its glyph values: 1 fill, 2 shadow, the colours of that index in
/// the top screen's BG palette 14 (measured: the name's colours on
/// screen are those; palette 0 is close but not the same).
const NAME_PALETTE: u32 = 0x0500_0000 + 14 * 32;

/// The text drawn in the game's name font (native RGBA8, see-through
/// where the font is, a cell per code), or `None` if a glyph can't be
/// had.
pub(super) fn hidden_text(nds: &mut Nds, a: &Addrs, source: &NameSource) -> Option<Vec<u8>> {
    // BGR555 -> the frame's colour (5 bits to the screen's 6, then 8).
    let colour = |nds: &mut Nds, index: u32| {
        let c = nds.read16(NAME_PALETTE + 2 * index);
        let expand = |v: u16| {
            let v = ((v & 0x1f) * 2) as u8;
            (v << 2) | (v >> 4)
        };
        [expand(c), expand(c >> 5), expand(c >> 10), 0xff]
    };
    let ink = [colour(nds, 1), colour(nds, 2)];
    let glyphs = match &source.glyphs {
        Some(glyphs) => glyphs.clone(),
        None => {
            // The game's font in memory (8x16; a table of u16 code, u8
            // width, u8 0, u32 bitmap).
            let count = nds.read16(a.font + 2) as u32;
            let table = nds.read32(a.font + 4);
            if nds.read8(a.font) as usize != GLYPH_W || nds.read8(a.font + 1) as usize != GLYPH_H || !in_ram(table) || count > 0x1000 {
                return None;
            }
            let mut glyphs = Vec::new();
            for &code in &source.codes {
                let bitmap = (0..count)
                    .find(|&g| nds.read16(table + 8 * g) as u32 == code)
                    .map(|g| nds.read32(table + 8 * g + 4))
                    .filter(|&b| in_ram(b))?;
                let glyph: [u8; GLYPH_BYTES] = std::array::from_fn(|i| nds.read8(bitmap + i as u32));
                glyphs.push(glyph);
            }
            glyphs
        }
    };
    let w = GLYPH_W * glyphs.len();
    let mut out = vec![0u8; w * GLYPH_H * 4];
    for (i, glyph) in glyphs.iter().enumerate() {
        for y in 0..GLYPH_H {
            for x in 0..GLYPH_W {
                let byte = glyph[y * GLYPH_W / 2 + x / 2];
                let v = if x % 2 == 0 { byte & 0xf } else { byte >> 4 };
                if v == 1 || v == 2 {
                    let at = (y * w + i * GLYPH_W + x) * 4;
                    out[at..at + 4].copy_from_slice(&ink[v as usize - 1]);
                }
            }
        }
    }
    Some(out)
}
