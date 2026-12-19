//! The card each save's row in the save picker leads with: the card with
//! the most copies in the equipped folder, Mega Man's White Cards
//! included ([`crate::save::Save::lead_card`]). Its element and picture
//! come from the first SF3 cart the ROM scan finds; nothing is built in,
//! so with no SF3 cart in the scan the rows have no picture.

use std::sync::{Arc, RwLock};

use crate::rom::PickerCards;

/// The cards read, with the header of the cart they came from.
static FOUND: RwLock<Option<(Vec<u8>, Arc<PickerCards>)>> = RwLock::new(None);

/// The part of a cart's header that tells carts apart (title, game code,
/// revision, header CRC), so a rescan finding the same cart again keeps
/// what was read from it rather than reading it again.
fn header(rom: &[u8]) -> Option<Vec<u8>> {
    rom.get(0..0x160).map(<[u8]>::to_vec)
}

/// One ROM scan's SF3 carts: offer each, then [`finish`](Scan::finish)
/// to make the first one's cards the ones [`cards`] gives (card
/// pictures, elements and White Card sets are the same in all four).
#[derive(Default)]
pub struct Scan {
    cards: Option<(Vec<u8>, Arc<PickerCards>)>,
}

impl Scan {
    pub fn offer(&mut self, rom: &[u8]) {
        if self.cards.is_some() {
            return;
        }
        let Some(header) = header(rom) else { return };
        let kept = FOUND.read().unwrap_or_else(|e| e.into_inner()).clone();
        self.cards = match kept {
            Some((h, cards)) if h == header => Some((h, cards)),
            _ => crate::rom::picker_cards(rom).map(|cards| (header, Arc::new(cards))),
        };
    }

    pub fn finish(self) {
        *FOUND.write().unwrap_or_else(|e| e.into_inner()) = self.cards;
    }
}

/// The last scan's cards, if it found an SF3 cart.
pub fn cards() -> Option<Arc<PickerCards>> {
    FOUND.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, cards)| cards.clone())
}

/// Make `cards` the ones [`cards`] gives, as a scan finding a cart with
/// them would.
#[cfg(test)]
pub(crate) fn keep_for_test(cards: PickerCards) {
    *FOUND.write().unwrap_or_else(|e| e.into_inner()) = Some((vec![], Arc::new(cards)));
}

/// Card `id`'s picture (72x54).
pub fn icon(id: u16) -> Option<image::RgbaImage> {
    Some(cards()?.cards.get(id as usize)?.as_ref()?.1.clone())
}
