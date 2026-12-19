//! The battle HUD's HP box, Noise Gauge and turn banner, for the live
//! spectating list.

use super::*;

/// The battle screen's HP box and Noise Gauge pieces, for the live
/// spectating list: from `/datbin/com/btl_cockpit.bin`, the same in
/// every version.
pub struct HudArt {
    /// The HP box's cells in each of its palettes (0 normal, 1 orange:
    /// low HP or HP going down, 2 green: HP going up).
    pub hp: Vec<HpCells>,
    /// The Noise box in green, orange and red (56x16).
    pub noise_boxes: Vec<Picture>,
    /// The Noise number's digits 0-9, decimals .0-.9 and "%" (8x16).
    pub noise_digits: Vec<Picture>,
    pub noise_decimals: Vec<Picture>,
    pub noise_percent: Picture,
    /// The battle banners' glyphs (8x16): 0 the bar's left end, 1 the
    /// bar, 2 its right end, 3-28 A-Z, 29 "!", 30-39 the digits.
    pub banner: Vec<Picture>,
}

/// The HP box's left and right caps, a blank cell and the digits 0-9:
/// 8x16 each; and the shadow under it, left, middle and right pieces,
/// 8x8 each.
pub struct HpCells {
    pub left: Picture,
    pub right: Picture,
    pub blank: Picture,
    pub digits: Vec<Picture>,
    pub shadow: Vec<Picture>,
    /// A "?" in the digits' style, for an HP not known yet: the game has
    /// none, so it is the blank cell with [`HP_QUESTION`] in the digits'
    /// colour.
    pub question: Picture,
}

/// The HP box's "?" (the owner's drawing, 2026-12-12): `#` is the
/// digits' colour, `.` the blank cell as it is. 8x16, as a digit cell.
pub const HP_QUESTION: [&str; 16] = [
    "........",
    "........",
    "........",
    "..####..",
    ".######.",
    ".##..##.",
    ".##..##.",
    "....###.",
    "...###..",
    "...##...",
    "........",
    "...##...",
    "...##...",
    "........",
    "........",
    "........",
];

/// The battle HUD's archive: the HP box is raw 4bpp entries 8 px wide
/// (3 left cap, 4 right cap, 5-7 the shadow under it, 8 blank, 9-18 the
/// digits) in one of entry
/// 1's three palettes (the game copies the one it wants into OBJ palette
/// 0 each frame; RE notes docs/hp_box.md); the Noise Gauge is entry 35, a menu sprite file (cells
/// 0-2 the box by colour, 3-12 digits, 13-22 decimals, 23 "%"; cell i
/// with frame i).
const HUD_ARCHIVE: &str = "/datbin/com/btl_cockpit.bin";
/// The battle banners' glyphs (entry 4).
const BANNER_ARCHIVE: &str = "/datbin/com/btl_cockpit_local.bin";

/// [`HudArt`] from an SF3 cart; `None` if it isn't one.
pub fn hud_art(rom: &[u8]) -> Option<HudArt> {
    match rom.get(0x0c..0x10)? {
        b"CRRE" | b"CRBE" | b"CRRJ" | b"CRBJ" => {}
        _ => return None,
    }
    let cart = nds::Cart::new(rom.to_vec());
    let archive = cart.file(HUD_ARCHIVE);
    let palettes = archive_entry(archive, 1)?;
    // BGR555 as the screen shows it (5 bits to 6, then 8).
    let colours = |palette: usize| -> Vec<image::Rgba<u8>> {
        (0..16)
            .map(|i| {
                let at = 32 * palette + 2 * i;
                let c = palettes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
                let expand = |v: u16| {
                    let v = ((v & 0x1f) * 2) as u8;
                    (v << 2) | (v >> 4)
                };
                image::Rgba([expand(c), expand(c >> 5), expand(c >> 10), if i == 0 { 0 } else { 0xff }])
            })
            .collect()
    };
    let tile = |index: usize, colours: &[image::Rgba<u8>]| -> Option<Picture> {
        let data = archive_entry(archive, index)?;
        let h = (data.len() / 4) as u32;
        if h == 0 {
            return None;
        }
        Some(image::RgbaImage::from_fn(8, h, |x, y| {
            let byte = data[(y * 4 + x / 2) as usize];
            colours[(if x & 1 == 1 { byte >> 4 } else { byte & 0xf }) as usize]
        }))
    };
    let gauge = archive_entry(archive, 35)?;
    // The menu sprites' colours are c * 255 / 31; the screen's 6-bit
    // ones as the HP box's.
    let screen_colours = |mut img: Picture| {
        for p in img.pixels_mut() {
            for c in &mut p.0[..3] {
                let v = ((*c as u32 * 31 + 127) / 255 * 2) as u8;
                *c = (v << 2) | (v >> 4);
            }
        }
        img
    };
    let cell = |i: usize| Some(screen_colours(menu_sprite(&gauge, i, i)?));
    // The banners: btl_cockpit_local.bin entry 4, a menu sprite file of
    // 40 one-glyph cells (cell i with frame i), the same in every
    // version (RE notes docs/turn_banner.md).
    let local = [BANNER_ARCHIVE, "/datbin/eng/btl_cockpit_local.bin", "/datbin/jpn/btl_cockpit_local.bin"]
        .iter()
        .map(|path| cart.file(path))
        .find(|f| !f.is_empty())?;
    let glyphs = archive_entry(local, 4)?;
    let glyph = |i: usize| Some(screen_colours(menu_sprite(&glyphs, i, i)?));
    let cells = |palette: usize| -> Option<HpCells> {
        let colours = colours(palette);
        let blank = tile(8, &colours)?;
        let mut question = blank.clone();
        for (y, row) in HP_QUESTION.iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                if c == b'#' && (x as u32) < question.width() && (y as u32) < question.height() {
                    // Colour 3: the digits' (2 is the cell's).
                    question.put_pixel(x as u32, y as u32, colours[3]);
                }
            }
        }
        Some(HpCells {
            left: tile(3, &colours)?,
            right: tile(4, &colours)?,
            blank,
            question,
            digits: (9..19).map(|i| tile(i, &colours)).collect::<Option<_>>()?,
            shadow: (5..8).map(|i| tile(i, &colours)).collect::<Option<_>>()?,
        })
    };
    Some(HudArt {
        hp: (0..3).map(cells).collect::<Option<_>>()?,
        noise_boxes: (0..3).map(cell).collect::<Option<_>>()?,
        noise_digits: (3..13).map(cell).collect::<Option<_>>()?,
        noise_decimals: (13..23).map(cell).collect::<Option<_>>()?,
        noise_percent: cell(23)?,
        banner: (0..40).map(glyph).collect::<Option<_>>()?,
    })
}

impl HudArt {
    /// The HP box with `hp` (up to 4 digits, right-aligned) in `palette`
    /// (0 normal, 1 orange, 2 green), 48x18: the box and, its last two
    /// rows, the shadow under it (matched against a battle frame).
    pub fn hp_box(&self, hp: u32, palette: usize) -> Picture {
        let digits = hp.min(9999).to_string();
        let mut out = image::RgbaImage::new(48, 18);
        let set = &self.hp[palette.min(2)];
        let cells = std::iter::once(&set.left)
            .chain((digits.len()..4).map(|_| &set.blank))
            .chain(digits.bytes().map(|d| &set.digits[(d - b'0') as usize]))
            .chain(std::iter::once(&set.right));
        for (i, cell) in cells.enumerate() {
            image::imageops::overlay(&mut out, cell, 8 * i as i64, 0);
        }
        let shadow = std::iter::once(&set.shadow[0])
            .chain(std::iter::repeat_n(&set.shadow[1], 4))
            .chain(std::iter::once(&set.shadow[2]));
        for (i, piece) in shadow.enumerate() {
            image::imageops::overlay(&mut out, piece, 8 * i as i64, 16);
        }
        out
    }

    /// The short turn banner, "TURN n" on the orange bar (88x16): the
    /// game's "TURN n START!" glyphs up to the number, then the bar's end.
    /// The number (1-99) stands over the 2nd and 3rd bar glyphs after
    /// TURN as the game puts it: two digits 8 px apart, one 4 px in.
    pub fn turn_banner(&self, turn: u32) -> Picture {
        let letter = |c: u8| 3 + (c - b'A') as usize;
        let parts = [0, 1, letter(b'T'), letter(b'U'), letter(b'R'), letter(b'N'), 1, 1, 1, 1, 2];
        let mut out = image::RgbaImage::new(8 * parts.len() as u32, 16);
        for (i, &g) in parts.iter().enumerate() {
            image::imageops::overlay(&mut out, &self.banner[g], 8 * i as i64, 0);
        }
        let turn = turn.clamp(1, 99) as usize;
        let digit = |d: usize| &self.banner[30 + d];
        if turn >= 10 {
            image::imageops::overlay(&mut out, digit(turn / 10), 8 * 7, 0);
            image::imageops::overlay(&mut out, digit(turn % 10), 8 * 8, 0);
        } else {
            image::imageops::overlay(&mut out, digit(turn), 8 * 7 + 4, 0);
        }
        out
    }

    /// The Noise box in `band` (0 green, 1 orange, 2 red) with `noise`
    /// (tenths of a percent) as the game writes it, or none: 48x17, as
    /// the screen shows it (the box sits at x 208, so its last 8 columns
    /// are past the screen's edge), the box from row 1 (the digits stand
    /// a row above it). The digits at 8, 16 and 24, the decimal at 32,
    /// "%" at 40 (matched against a battle frame).
    pub fn noise_gauge(&self, band: usize, noise: Option<u32>) -> Picture {
        let mut out = image::RgbaImage::new(48, 17);
        image::imageops::overlay(&mut out, &self.noise_boxes[band.min(2)], 0, 1);
        if let Some(noise) = noise {
            let noise = noise.min(9999);
            let whole = noise / 10;
            let mut put = |cell: &Picture, x: i64| image::imageops::overlay(&mut out, cell, x, 0);
            if whole >= 100 {
                put(&self.noise_digits[(whole / 100) as usize], 8);
            }
            if whole >= 10 {
                put(&self.noise_digits[(whole / 10 % 10) as usize], 16);
            }
            put(&self.noise_digits[(whole % 10) as usize], 24);
            put(&self.noise_decimals[(noise % 10) as usize], 32);
            put(&self.noise_percent, 40);
        }
        out
    }
}
