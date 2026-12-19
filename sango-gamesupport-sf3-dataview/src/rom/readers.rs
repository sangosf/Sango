//! The readers [`Assets::new_with`] builds its tables with: one small
//! function per cart table, each given the bytes it reads, and the
//! fixed-size record helpers they share. A table that is short or
//! missing reads as fewer records (or none), never as a panic.

use super::*;

/// The little-endian u16 at `at` in `data`, 0 past the end.
pub(super) fn u16_at(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
        .unwrap_or(0)
}

/// The little-endian u32 at `at` in `data`, `u32::MAX` past the end.
pub(super) fn u32_at(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .unwrap_or(u32::MAX)
}

/// The first `N` little-endian u16s of `record` (0 past its end).
pub(super) fn u16s<const N: usize>(record: &[u8]) -> [u16; N] {
    std::array::from_fn(|i| u16_at(record, 2 * i))
}

/// A table of fixed-size records: record `i` is bytes `size * i` up to
/// `size * (i + 1)` of the data, and one that runs past the end is
/// missing.
#[derive(Clone, Copy)]
pub(super) struct Records<'a> {
    data: &'a [u8],
    size: usize,
}

impl<'a> Records<'a> {
    pub(super) fn new(data: &'a [u8], size: usize) -> Self {
        Self { data, size }
    }

    /// Record `i`, or `None` if it runs past the end.
    pub(super) fn get(self, i: usize) -> Option<&'a [u8]> {
        self.data.get(self.size * i..self.size * i + self.size)
    }

    /// The records in order, up to the last whole one.
    pub(super) fn iter(self) -> std::slice::ChunksExact<'a, u8> {
        self.data.chunks_exact(self.size)
    }
}

/// The cart's message tables as text, the language's way: the JP
/// carts' as `display` shows them, the US carts' as they are.
pub(super) struct Messages<'a> {
    pub(super) cart: &'a nds::Cart,
    pub(super) japanese: bool,
    pub(super) display: &'a sango_gamesupport::AssetDisplay,
}

impl Messages<'_> {
    /// Message table `index` of the archive `file`, empty if it doesn't
    /// decode.
    pub(super) fn table(&self, (file, index): (&str, usize)) -> Vec<String> {
        message_table(self.cart.file(file), index)
            .unwrap_or_default()
            .iter()
            .map(|m| {
                if self.japanese {
                    self.display.apply(decode_japanese(m))
                } else {
                    decode(m)
                }
            })
            .collect::<Vec<_>>()
    }
}

/// A card table (`gBattleCards`, `gBattleCards500`): up to `count`
/// records of 16 bytes from `table`.
pub(super) fn read_cards(table: &[u8], count: usize) -> Vec<[u8; 16]> {
    Records::new(table, 16)
        .iter()
        .take(count)
        .map(|c| c.try_into().unwrap())
        .collect()
}

/// Each card's picture and icon from the picture archive, by the card's
/// place in `cards`.
pub(super) fn read_card_pictures(
    archive: &[u8],
    cards: &[[u8; 16]],
) -> Vec<Option<(image::RgbaImage, image::RgbaImage)>> {
    let card_picture = |card: &[u8]| {
        let family = u16::from_le_bytes([card[4], card[5]]) as usize;
        let palette = u16::from_le_bytes([card[6], card[7]]) as usize;
        if family == 0 || palette == 0 {
            return None;
        }
        picture(&archive_entry(archive, family)?, &archive_entry(archive, palette)?)
    };
    let picture_and_icon = |card: &[u8; 16]| {
        let picture = card_picture(card)?;
        let icon = icon(&picture);
        Some((picture, icon))
    };
    // Each card's tile decode and Lanczos icon is its own work, so
    // it runs on all cores (the editor builds these on the window's
    // thread); same pictures, same order.
    sango_gamesupport_common_dataview::par_map(cards.len(), |i| picture_and_icon(&cards[i]))
}

/// The White Card sets (`subscreen_infotbl.bin` entry 8): four card IDs
/// each.
pub(super) fn read_white_cards(sets: &[u8]) -> Vec<[u16; 4]> {
    Records::new(sets, 8).iter().map(u16s).collect()
}

/// One sort key of every card in the card sort table
/// (`subscreen_infotbl.bin` entry 4): 14 bytes per card from card 1,
/// the first u16 the "ID" order key (1-397, unique; 0 for unused IDs),
/// then a name key per language (RE notes docs/card_order.md). `key`
/// is the key's byte offset in the record.
pub(super) fn read_card_order(sort_table: &[u8], key: usize) -> Vec<u16> {
    Records::new(sort_table, 14).iter().map(|r| u16_at(r, key)).collect()
}

/// The abilities: each ability ID's effect and level (`gAbilityEffects`,
/// 4 bytes), the effect's name and capacity record (14 bytes: u8 sort
/// key, u8 group, u8 levels, u8, then a u16 capacity per level). Stops
/// at the first ability whose effect or record is missing.
pub(super) fn read_abilities(
    effects: &[u8],
    records: &[u8],
    names: &[String],
    descriptions: &[String],
) -> Vec<Ability> {
    let (effects, records) = (Records::new(effects, 4), Records::new(records, 14));
    (0..NUM_ABILITIES)
        .map_while(|i| {
            let effect = u16_at(effects.get(i)?, 0);
            let level = u16_at(effects.get(i)?, 2) as usize;
            let index = effect.checked_sub(FIRST_ABILITY)? as usize;
            let record = records.get(index)?;
            Some(Ability {
                id: FIRST_ABILITY + i as u16,
                effect,
                level: level as u8,
                name: names.get(index).cloned().unwrap_or_default(),
                description: descriptions.get(index).cloned().unwrap_or_default(),
                capacity: u16_at(record, 4 + 2 * level.min(4)),
                sort_key: record[0],
                group: record[1],
            })
        })
        .collect()
}

/// The Noise Cards (`gNoiseCards`, 10 bytes each).
pub(super) fn read_noise_cards(table: &[u8], names: &[String]) -> Vec<NoiseCard> {
    Records::new(table, 10)
        .iter()
        .take(NUM_NOISE_CARDS)
        .enumerate()
        .map(|(i, r)| NoiseCard {
            number: r[0],
            suit: r[2],
            rank: r[3],
            ability: u16_at(r, 4),
            name: names.get(i).cloned().unwrap_or_default(),
        })
        .collect()
}

/// The Mega Weapons' stats (`subscreen_infotbl.bin` entry 2, 5 bytes
/// each).
pub(super) fn read_mega_weapons(stats: &[u8], names: &[String], descriptions: &[String]) -> Vec<MegaWeapon> {
    Records::new(stats, 5)
        .iter()
        .take(NUM_MEGA_WEAPONS)
        .enumerate()
        .map(|(i, s)| MegaWeapon {
            id: FIRST_MEGA_WEAPON + i as u16,
            name: names.get(i).cloned().unwrap_or_default(),
            description: descriptions.get(i).cloned().unwrap_or_default(),
            attack: s[0],
            rapid: s[1],
            charge: s[2],
            effect: s[3],
        })
        .collect()
}

/// `gPurposeTable`: three ability IDs, the count that counts, the
/// Purpose's number.
pub(super) fn read_purposes(table: &[u8], names: &[String]) -> Vec<Purpose> {
    Records::new(table, 8)
        .iter()
        .take(NUM_PURPOSES)
        .enumerate()
        .map(|(i, r)| Purpose {
            name: names.get(PURPOSE_NAMES_FIRST + i).cloned().unwrap_or_default(),
            abilities: (0..(r[6] as usize).min(3)).map(|k| u16_at(r, 2 * k)).collect(),
        })
        .collect()
}

/// [`BROTHER_CARDS_FIRST`]'s cards in the language's sprite archive
/// `local`; none unless every one decodes.
pub(super) fn read_brother_cards(local: &[u8]) -> Vec<Picture> {
    (BROTHER_CARDS_FIRST..BROTHER_CARDS_FIRST + NUM_BROTHER_CARDS)
        .map(|entry| menu_sprite(&archive_entry(local, entry)?, 0, 0))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// The folder screen's Brother card backgrounds, Black Ace's and Red
/// Joker's ([`card_panel_background`]).
pub(super) fn read_brother_card_backgrounds(local: &[u8]) -> [Option<Picture>; 2] {
    CARD_PANEL_PALETTES.map(|palette| card_panel_background(&archive_entry(local, CARD_PANEL_ENTRY)?, palette))
}

/// The same, the panel's whole picture window ([`card_panel_window`]).
pub(super) fn read_brother_card_windows(local: &[u8]) -> [Option<Picture>; 2] {
    CARD_PANEL_PALETTES.map(|palette| card_panel_window(&archive_entry(local, CARD_PANEL_ENTRY)?, palette))
}

/// The folder screen's EQUIPD label, on and off.
pub(super) fn read_equipped_labels(local: &[u8]) -> [Option<Picture>; 2] {
    [0, 1]
        .map(|frame| menu_sprite(&archive_entry(local, EQUIPPED_LABEL_ENTRY)?, frame, 0).map(|p| trim_transparent(&p)))
}

/// The folder list's "E".
pub(super) fn read_equipped_folder_mark(local: &[u8]) -> Option<Picture> {
    archive_entry(local, EQUIPPED_FOLDER_ENTRY)
        .and_then(|d| menu_sprite(&d, 0, 0))
        .map(|p| trim_transparent(&p))
}

/// The BCD Access Port servers' cards (`subscreen_infotbl.bin`
/// [`SERVERS_ENTRY`]), by server number.
pub(super) fn read_servers(table: &[u8]) -> Vec<[u16; SERVER_CARDS]> {
    Records::new(table, 2 * SERVER_CARDS).iter().map(u16s).collect()
}

/// Each Noise form's portrait, Brother screen card and profile symbol;
/// none unless every form's three decode.
pub(super) fn read_noise_art(cart: &nds::Cart, offsets: &Offsets) -> Vec<NoiseArt> {
    let (fieldobj, none, libra) = offsets.portraits;
    let (subscreen, cards_entry, symbols_entry) = offsets.noise_art;
    let noise_cards_file = archive_entry(cart.file(subscreen), cards_entry).unwrap_or_default();
    let symbols_file = archive_entry(cart.file(subscreen), symbols_entry).unwrap_or_default();
    (0..NUM_NOISE_FORMS)
        .map(|form| {
            let entry = if form == 0 { none } else { libra + 2 * (form - 1) };
            Some(NoiseArt {
                portrait: menu_sprite(&archive_entry(cart.file(fieldobj), entry)?, 0, 0)?,
                card: menu_sprite(&noise_cards_file, NOISE_CARD_FRAMES[form], 0)?,
                symbol: menu_sprite(&symbols_file, NOISE_SYMBOL_FRAMES[form], 0)?,
            })
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// The entry after the Brother screen's Noise cards: the purple Rogue
/// card an empty slot shows while Mega Man has Rogue Noise, 80x48 (the
/// same in all four carts).
pub(super) fn read_rogue_empty_card(cart: &nds::Cart, offsets: &Offsets) -> Option<Picture> {
    let (subscreen, cards_entry, _) = offsets.noise_art;
    archive_entry(cart.file(subscreen), cards_entry + 1).and_then(|data| menu_sprite(&data, 0, 0))
}

/// Black Ace's and Red Joker's mugshots: the field sprite archive's
/// entries 62 and 63 after the Noise-less portrait (US 584/585, JP
/// 585/586), cell 0 the still face, the same in all four carts.
pub(super) fn read_version_mugshots(cart: &nds::Cart, offsets: &Offsets) -> [Option<Picture>; 2] {
    let (fieldobj, none, _) = offsets.portraits;
    [VERSION_MUGSHOT_BLACK_ACE, VERSION_MUGSHOT_RED_JOKER]
        .map(|after| menu_sprite(&archive_entry(cart.file(fieldobj), none + after)?, 0, 0))
}

/// The two cards whose own entries are "????" are named in the next
/// tables, the ones for IDs 0x500 up (Brother and server cards):
/// mess_static 16 / mess_sub 2, as the game's lists show them. `text`
/// is a name or description table, `text_500` the one after it.
pub(super) fn name_shown_as(text: &mut [String], text_500: &[String]) {
    for (card, shown_as) in SHOWN_AS {
        let at = shown_as - FIRST_SPECIAL_ID;
        if let (Some(entry), Some(shown)) = (text.get_mut(card), text_500.get(at)) {
            *entry = shown.clone();
        }
    }
}

/// The Record screen's list (6 bytes a row), named from mess_static's
/// enemy names; stops at the first row that is missing or names no boss
/// record.
pub(super) fn read_boss_records(table: &[u8], boss_names: &[String]) -> Vec<BossRecord> {
    let rows = Records::new(table, 6);
    (0..NUM_BOSS_RECORDS)
        .map_while(|i| {
            let r = rows.get(i)?;
            let record = u16_at(r, 0);
            let at = BOSS_NAMES_FIRST
                + BOSS_NAMES_PER_BOSS * record.checked_sub(FIRST_BOSS_RECORD)? as usize
                + BOSS_NAME_SHOWN;
            Some(BossRecord {
                record,
                card: u16_at(r, 2),
                flag: u16_at(r, 4),
                name: boss_names.get(at).map(|n| n.trim().to_string()).unwrap_or_default(),
            })
        })
        .collect()
}

/// `gGaTimeLimits`: the packed times at the start of `table` (`u32::MAX`
/// where it is short).
pub(super) fn read_ga_time_limits(table: &[u8]) -> [u32; NUM_GA_TIME_LIMITS] {
    std::array::from_fn(|i| u32_at(table, 4 * i))
}

/// `gGalaxyAdvances`, after the time limits: per row, the boss record it
/// reads and its 12 damage values (26 bytes).
pub(super) fn read_galaxy_advances(table: &[u8]) -> Vec<(u16, [u16; NUM_GA_DAMAGES])> {
    let rows = table.get(4 * NUM_GA_TIME_LIMITS..).unwrap_or(&[]);
    Records::new(rows, 26)
        .iter()
        .take(NUM_GALAXY_ADVANCES)
        .map(|r| (u16_at(r, 0), u16s(&r[2..])))
        .collect()
}

/// The team logos by logo number, from their file table (4 bytes each):
/// the file must be in the menu sprite archive `subscreen`, or the logo
/// is none (0 always is).
pub(super) fn read_team_logos(table: &[u8], subscreen: &[u8]) -> Vec<Option<Picture>> {
    let ids = Records::new(table, 4);
    (0..NUM_TEAM_LOGOS)
        .map(|n| {
            let id = ids.get(n).map(|b| u32::from_le_bytes(b.try_into().unwrap()))?;
            if n == 0 || id >> 16 != TEAM_LOGO_ARCHIVE {
                return None;
            }
            let (sprite, origin) = menu_sprite_placed(&archive_entry(subscreen, (id & 0xffff) as usize)?, 0, 0, 0)?;
            Some(team_logo_canvas(&sprite, origin))
        })
        .collect()
}

/// The Custom Screen's METEOR SERVER ACCESS banners ([`VERSION_BANNERS`]).
pub(super) fn read_version_banners(cart: &nds::Cart) -> [Option<Picture>; 2] {
    VERSION_BANNERS
        .1
        .map(|entry| menu_sprite(&archive_entry(cart.file(VERSION_BANNERS.0), entry)?, 0, 0))
}

/// The Custom Screen's Satellite and Meteor Server cards
/// ([`BATTLE_SERVER_CARDS`]).
pub(super) fn read_battle_server_cards(cart: &nds::Cart) -> [Option<Picture>; 2] {
    BATTLE_SERVER_CARDS
        .1
        .map(|entry| battle_server_card(cart.file(BATTLE_SERVER_CARDS.0), entry))
}
