//! The "BATTLECARD" bar: covering it, blank cards and white class
//! squares.

use super::addrs::Addrs;
use super::frame::{brightness_shift, pixel, tint, Rect};
use super::hidden_label::{GLYPH_H, NAME_X, NAME_Y};
use sango_backend_melonds::Nds;

/// The inside of the "BATTLECARD" bar at the top screen's bottom, one
/// flat colour when the hand is empty: per row, its first and last x.
/// Rows 172..183 are the bar, 184..189 the tab above the label. The
/// class squares, the card's picture, name and damage are drawn only
/// over it (x 47..215, and the picture down to 187 in the tab; squares
/// further left while cards are being picked).
const BAR_INSIDE: [(usize, usize, usize); 18] = [
    (172, 10, 249),
    (173, 9, 249),
    (174, 8, 249),
    (175, 7, 249),
    (176, 6, 249),
    (177, 5, 249),
    (178, 5, 249),
    (179, 5, 249),
    (180, 5, 248),
    (181, 5, 247),
    (182, 5, 246),
    (183, 5, 245),
    (184, 67, 112),
    (185, 68, 111),
    (186, 69, 110),
    (187, 70, 109),
    (188, 71, 108),
    (189, 72, 107),
];
/// The bar's top border rows (168..171), each one colour across: a
/// name's marks above its letters (a JP name's dakuten) reach into them.
const BAR_BORDER_ROWS: std::ops::Range<usize> = 168..172;
const BAR_BORDER_FROM_X: usize = 10;
const BAR_BORDER_TO_X: usize = 248;
/// Where each border row's colour is read: never drawn over.
const BAR_BORDER_SAMPLE_X: usize = 12;
/// Where the inside's colour is read: never drawn over.
pub(super) const BAR_SAMPLE: (usize, usize) = (5, 179);
/// The bar is on screen when the inside's colour is also at its right
/// end and at the tab, and the border left of it differs.
const BAR_CHECKS: [(usize, usize); 2] = [(249, 172), (90, 189)];
const BAR_BORDER: (usize, usize) = (4, 179);
/// The class squares' part of the bar ends here; the card's picture,
/// name and damage start right of it (x 81).
pub(super) const SQUARES_END_X: usize = 77;
/// The bar's rows, all of them.
pub(super) const BAR_ROWS: std::ops::Range<usize> = 168..192;
/// The current card's picture (20x15). The class squares count the
/// cards behind it, so with only the count shown it stands as a blank
/// card of its class (white while the class is hidden): the project
/// owner's own art, in the class squares' colours.
pub(super) const PICTURE: Rect = Rect { x: 81, y: 173, w: 20, h: 15 };
const BLANK_CARDS: [&[u8]; 4] = [
    include_bytes!("../../assets/blank_card_standard.png"),
    include_bytes!("../../assets/blank_card_mega.png"),
    include_bytes!("../../assets/blank_card_giga.png"),
    include_bytes!("../../assets/blank_card_white.png"),
];
pub(super) const WHITE: usize = 3;
/// A class square while the class is hidden (the game has no white
/// one): the project owner's art, over each square shown.
const WHITE_SQUARE: &[u8] = include_bytes!("../../assets/class_square_white.png");
/// The class squares, 13x11, right to left from x 60 (13 apart) at
/// y 172, one per card behind the current one.
pub(super) const SQUARE_W: usize = 13;
pub(super) const SQUARE_H: usize = 11;
pub(super) const SQUARES_RIGHT_X: usize = 60;
pub(super) const SQUARES_Y: usize = 172;
pub(super) const MAX_SQUARES: usize = 5;
/// The bar's inside colour on an ordinary frame; a screen flash or fade
/// moves it, and the blank card is moved the same way.
const BAR_COLOUR: [u8; 3] = [56, 56, 89];
const HUD_CURRENT_CARD: u32 = 0x798;

const FIRST_SPECIAL_CARD: u32 = 0x500;

fn decode(png: &[u8]) -> Vec<u8> {
    image::load_from_memory(png).unwrap().to_rgba8().into_raw()
}

/// The blank cards, decoded (native RGBA8, 20x15), by class, then white.
pub(super) fn blank_cards() -> &'static [Vec<u8>; 4] {
    static CARDS: std::sync::OnceLock<[Vec<u8>; 4]> = std::sync::OnceLock::new();
    CARDS.get_or_init(|| BLANK_CARDS.map(decode))
}

pub(super) fn white_square() -> &'static [u8] {
    static SQUARE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    SQUARE.get_or_init(|| decode(WHITE_SQUARE))
}

/// The current card's class (0 Standard, 1 Mega, 2 Giga), from the
/// game's card table.
pub(super) fn current_card_class(nds: &mut Nds, a: &Addrs) -> usize {
    let id = nds.read16(a.hud + HUD_CURRENT_CARD) as u32;
    if id == 0 || id >= FIRST_SPECIAL_CARD {
        return 0;
    }
    match nds.read8(a.cards + (id - 1) * 16) & 3 {
        2 => 1,
        3 => 2,
        _ => 0,
    }
}

/// Fill the card bar's inside (native x `xs` of it) with its own
/// colour, read from the frame, if the bar is on screen. A screen flash
/// changes the colour read with the rest, so the cover flashes too.
/// "Hidden" where the card's name goes.
pub(super) fn draw_hidden(frame: &mut [u8], scale: usize, text: Option<&[u8]>, bar: [u8; 4]) {
    if let Some(text) = text {
        let r = Rect { x: NAME_X, y: NAME_Y, w: text.len() / 4 / GLYPH_H, h: GLYPH_H };
        draw_art(frame, scale, r, text, bar);
    }
}

/// Whether the card bar is on screen (its inside's colour where it
/// should be, and not on its border).
pub(super) fn bar_on_screen(frame: &[u8], scale: usize) -> bool {
    let Some(colour) = pixel(frame, scale, BAR_SAMPLE) else { return false };
    BAR_CHECKS.iter().all(|&p| pixel(frame, scale, p) == Some(colour)) && pixel(frame, scale, BAR_BORDER) != Some(colour)
}

/// Returns the bar's inside colour if the bar is on screen.
pub(super) fn cover_bar(frame: &mut [u8], scale: usize, xs: std::ops::RangeInclusive<usize>) -> Option<[u8; 4]> {
    let colour = pixel(frame, scale, BAR_SAMPLE)?;
    if !bar_on_screen(frame, scale) {
        return None;
    }
    let stride = 512 * scale * 4;
    // The border rows above, in their own colours.
    for y in BAR_BORDER_ROWS {
        let (x0, x1) = (BAR_BORDER_FROM_X.max(*xs.start()), BAR_BORDER_TO_X.min(*xs.end()));
        let Some(row) = pixel(frame, scale, (BAR_BORDER_SAMPLE_X, y)) else { continue };
        if x1 < x0 {
            continue;
        }
        for sy in y * scale..(y + 1) * scale {
            for sx in x0 * scale..(x1 + 1) * scale {
                let at = sy * stride + sx * 4;
                if at + 4 <= frame.len() {
                    frame[at..at + 4].copy_from_slice(&row);
                }
            }
        }
    }
    for &(y, x0, x1) in &BAR_INSIDE {
        let (x0, x1) = (x0.max(*xs.start()), x1.min(*xs.end()));
        if x1 < x0 {
            continue;
        }
        for sy in y * scale..(y + 1) * scale {
            for sx in x0 * scale..(x1 + 1) * scale {
                let at = sy * stride + sx * 4;
                if at + 4 <= frame.len() {
                    frame[at..at + 4].copy_from_slice(&colour);
                }
            }
        }
    }
    Some(colour)
}

/// `art` (native RGBA8, `r` sized) at `r` over the bar (its see-through
/// pixels stay), lightened or darkened as the bar's colour `bar` is from
/// its ordinary one (a flash or fade).
pub(super) fn draw_art(frame: &mut [u8], scale: usize, r: Rect, art: &[u8], bar: [u8; 4]) {
    let stride = 512 * scale * 4;
    // How far the bar has gone toward white (> 0) or black (< 0).
    let shift = brightness_shift(bar, BAR_COLOUR);
    let tint = |v: u8| tint(v, shift);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let at = ((y - r.y) * r.w + (x - r.x)) * 4;
            let p = &art[at..at + 4];
            if p[3] == 0 {
                continue;
            }
            let c = [tint(p[0]), tint(p[1]), tint(p[2]), 0xff];
            for sy in y * scale..(y + 1) * scale {
                for sx in x * scale..(x + 1) * scale {
                    let at = sy * stride + sx * 4;
                    if at + 4 <= frame.len() {
                        frame[at..at + 4].copy_from_slice(&c);
                    }
                }
            }
        }
    }
}
