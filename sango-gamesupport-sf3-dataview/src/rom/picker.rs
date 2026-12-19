//! What the save picker and the live spectating list read from a cart:
//! its cards' elements and pictures, and the Noise portraits.

use super::*;

/// What the save picker needs from an SF3 cart to lead each save's row
/// with a card of its folder ([`crate::picker_cards`]).
pub struct PickerCards {
    /// Each card's element (0 none, 1 fire, 2 aqua, 3 elec, 4 wood) and
    /// picture (72x54, the folder rows' list icons are scaled from it),
    /// by card ID; `None` for an ID
    /// with no card or no picture.
    pub cards: Vec<Option<(u8, image::RgbaImage)>>,
    /// The White Card sets' four cards, by set number.
    pub white_cards: Vec<[u16; 4]>,
    /// The cart's Transformation Archives ([`Assets::archives`]), for a
    /// folder that holds one.
    pub archives: Vec<Archive>,
}

/// Every Noise form's portrait (0 none ... 11 Rogue; the same forms in
/// every version) from an SF3 cart, for live spectating's list. Builds
/// the whole [`Assets`] once and keeps only these. None for a cart that
/// isn't a supported SF3 one.
pub fn noise_portraits(rom: &[u8]) -> Option<Vec<Option<Picture>>> {
    let offsets: &'static Offsets = match rom.get(0x0c..0x10)? {
        b"CRRE" => &CRRE_00,
        b"CRBE" => &CRBE_00,
        b"CRRJ" => &CRRJ_01,
        b"CRBJ" => &CRBJ_01,
        _ => return None,
    };
    let assets = Assets::new(offsets, rom.to_vec());
    Some((0..NUM_NOISE_FORM_PICTURES).map(|form| assets.noise_art(form).map(|a| a.portrait.clone())).collect())
}

/// Noise forms with pictures: none, then Libra ... Rogue.
const NUM_NOISE_FORM_PICTURES: usize = 12;

/// [`PickerCards`] from an SF3 cart. Builds the whole [`Assets`] once and
/// keeps only that. None for a cart that isn't a supported SF3 one.
pub fn picker_cards(rom: &[u8]) -> Option<PickerCards> {
    let offsets: &'static Offsets = match rom.get(0x0c..0x10)? {
        b"CRRE" => &CRRE_00,
        b"CRBE" => &CRBE_00,
        b"CRRJ" => &CRRJ_01,
        b"CRBJ" => &CRBJ_01,
        _ => return None,
    };
    Some(picker_cards_from(&Assets::new(offsets, rom.to_vec())))
}

/// [`PickerCards`] from a cart's [`Assets`] already built (the save
/// editor's, Mod and Patches included).
pub fn picker_cards_from(assets: &Assets) -> PickerCards {
    use sango_gamesupport_common_dataview::rom::Assets as _;
    let cards = (0..assets.num_chips())
        .map(|id| Some((assets.raw(id)?[0] >> 2 & 0x7, assets.pictures(id)?.0.clone())))
        .collect();
    PickerCards {
        cards,
        white_cards: assets.white_cards.clone(),
        archives: assets.archives.clone(),
    }
}
