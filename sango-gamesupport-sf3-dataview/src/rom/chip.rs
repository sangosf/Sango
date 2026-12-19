//! The common editor's view of the [`Assets`] and their cards.

use super::*;

impl sango_gamesupport_common_dataview::rom::Assets for Assets {
    /// A card a folder of this cart can hold: in the card range and for
    /// this version (or both). Class 0 isn't only the White Card's: the
    /// support cards (Invisible, Attack+10, the panel and gauge cards)
    /// carry it too, and go in folders like any other.
    fn chip_is_legal(&self, id: usize) -> bool {
        (1..=LAST_CARD).contains(&id)
            && self
                .raw(id)
                .is_some_and(|c| c[1] == self.offsets.version || c[1] == 0xff || self.display.any_version_cards)
            && self.names.get(id).is_some_and(|n| !n.is_empty())
    }

    fn chip(&self, id: usize) -> Option<Box<dyn sango_gamesupport_common_dataview::rom::Chip + '_>> {
        self.raw(id)?;
        Some(Box::new(Chip { id, assets: self }))
    }

    /// Up to the last `gBattleCards500` card, so the editor loads the
    /// pictures of cards 0x506 up (White Card sets' MteorLight and
    /// AtomBlazer, server and Galaxy Advance cards) too; IDs between the
    /// two tables have no card. None of them is legal in a folder.
    fn num_chips(&self) -> usize {
        FIRST_SPECIAL_ID + NUM_CARDS_500
    }

    fn card_types(&self) -> &[sango_gamesupport::CardType] {
        &self.display.card_types
    }

    fn in_brother_roulette(&self, id: usize) -> bool {
        self.chip(id).and_then(|c| c.card_type().map(|t| t.brother_roulette)).unwrap_or(true)
    }

    /// The default card: DEF on the US carts, REG (as the JP carts'
    /// own text has it) on the JP ones.
    fn regular_chip_label(&self) -> &'static str {
        if self.offsets.japanese {
            "REG"
        } else {
            "DEF"
        }
    }

    /// The game's element marks, by its own numbering (0 none, 1 fire, 2
    /// aqua, 3 elec, 4 wood).
    fn element_icon(&self, id: usize) -> Option<image::RgbaImage> {
        (id < 5).then(|| self.mark_icon(id)).flatten()
    }

    fn chip_marks(&self, id: usize) -> Vec<image::RgbaImage> {
        self.card_marks(id)
            .into_iter()
            .filter_map(|m| self.mark_icon(m))
            .collect()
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

impl sango_gamesupport_common_dataview::rom::Chip for Chip<'_> {
    fn name(&self) -> Option<String> {
        let name = match self.id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => self.assets.names_500.get(i),
            None => self.assets.names.get(self.id),
        };
        name.filter(|n| !n.is_empty()).cloned()
    }

    fn description(&self) -> Option<String> {
        let description = match self.id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => self.assets.descriptions_500.get(i),
            None => self.assets.descriptions.get(self.id),
        };
        description.filter(|d| !d.is_empty()).cloned()
    }

    fn icon(&self) -> image::RgbaImage {
        self.assets
            .pictures(self.id)
            .map(|(_, icon)| icon.clone())
            .unwrap_or_else(|| image::RgbaImage::new(36, 27))
    }

    fn image(&self) -> image::RgbaImage {
        self.assets
            .pictures(self.id)
            .map(|(picture, _)| picture.clone())
            .unwrap_or_else(|| image::RgbaImage::new(72, 54))
    }

    /// The game's own numbering: 0 none, 1 fire, 2 aqua, 3 elec, 4 wood.
    fn element(&self) -> usize {
        (self.raw()[0] >> 2 & 0x7) as usize
    }

    fn class(&self) -> ChipClass {
        if self.card_type().is_some_and(|t| t.separate_class) {
            return ChipClass::Custom;
        }
        match self.raw()[0] & 0x3 {
            0 | 1 => ChipClass::Standard,
            2 => ChipClass::Mega,
            3 => ChipClass::Giga,
            _ => unreachable!(),
        }
    }

    fn attack_power(&self) -> u32 {
        u16::from_le_bytes([self.raw()[8], self.raw()[9]]) as u32
    }

    /// The first of the running package's card types this card's
    /// `gBattleCards` entry matches. Only folder cards (below 0x500)
    /// take one: the special cards' entries aren't folder cards.
    fn card_type(&self) -> Option<&sango_gamesupport::CardType> {
        if self.id >= FIRST_SPECIAL_ID {
            return None;
        }
        let raw = self.raw();
        self.assets.display.card_types.iter().find(|t| t.matches(self.id as u16, raw))
    }

    /// Where the game's Card Box lists the card when it sorts by ID
    /// (Standard and White cards, then Mega, then Giga; X cards right
    /// after their family). Every other sort breaks ties by it.
    fn library_sort_order(&self) -> Option<usize> {
        let key = *self.assets.card_order.get(self.id - 1)?;
        (key != 0).then_some(key as usize)
    }

    /// Where the Card Box lists the card when it sorts by ABCD.
    fn library_name_order(&self) -> Option<usize> {
        let key = *self.assets.card_name_order.get(self.id - 1)?;
        (key != 0).then_some(key as usize)
    }

    /// The Card Box's Color sort: White, Standard, Mega, Giga.
    fn library_color(&self) -> usize {
        (self.raw()[0] & 0x3) as usize
    }

    /// White (color 0) or Standard (1), both Standard by every rule.
    fn standard_color(&self) -> Option<sango_gamesupport_common_dataview::rom::StandardColor> {
        match self.raw()[0] & 0x3 {
            0 => Some(sango_gamesupport_common_dataview::rom::StandardColor::White),
            1 => Some(sango_gamesupport_common_dataview::rom::StandardColor::Standard),
            _ => None,
        }
    }

    /// The Card Box's Attack sort counts a card as 0 when it doesn't
    /// show its attack (flag 0x0001 clear or 0x4000 set).
    fn library_attack(&self) -> u32 {
        let flags = u16::from_le_bytes([self.raw()[2], self.raw()[3]]);
        if flags & 0x0001 != 0 && flags & 0x4000 == 0 {
            self.attack_power()
        } else {
            0
        }
    }
}
