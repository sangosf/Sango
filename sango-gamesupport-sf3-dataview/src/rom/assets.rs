//! [`Assets`]: everything the editor reads from a cart, built once.

use super::*;

pub struct Assets {
    /// This load's number, unique for the run: what the editor's
    /// picture caches key on (an address can come back for another
    /// cart once this one is freed).
    load_id: usize,
    pub(super) offsets: &'static Offsets,
    /// How the packages the ROM runs ask the editor to show and allow
    /// things (letters, either version's cards, unobtainable cards).
    pub(super) display: sango_gamesupport::AssetDisplay,
    pub(super) cards: Vec<[u8; 16]>,
    pub(super) names: Vec<String>,
    pub(super) descriptions: Vec<String>,
    /// `gBattleCards500` (cards 0x500 up) and their names and
    /// descriptions (mess_static 16 / mess_sub 2), by card ID - 0x500.
    pub(super) cards_500: Vec<[u8; 16]>,
    pub(super) names_500: Vec<String>,
    pub(super) descriptions_500: Vec<String>,
    /// Each card's picture and icon, by card ID - 1.
    pub(super) pictures: Vec<Option<(image::RgbaImage, image::RgbaImage)>>,
    /// The pictures and icons of cards 0x500 up (Brother, server and
    /// Galaxy Advance cards, `gBattleCards500`), by card ID - 0x500.
    pub(super) pictures_500: Vec<Option<(image::RgbaImage, image::RgbaImage)>>,
    pub(super) marks: Vec<image::RgbaImage>,
    pub(super) white_cards: Vec<[u16; 4]>,
    /// Each card's place in the game's "ID" order, by card ID - 1.
    pub(super) card_order: Vec<u16>,
    /// Each card's place in the game's "ABCD" order, by card ID - 1.
    pub(super) card_name_order: Vec<u16>,
    pub(super) abilities: Vec<Ability>,
    pub(super) noise_cards: Vec<NoiseCard>,
    pub(super) mega_weapons: Vec<MegaWeapon>,
    /// The battle Results screen's Zenny picture ([`Assets::zenny_picture`]).
    pub(super) zenny_picture: Option<Picture>,
    /// The battle Results screen's NO DATA picture ([`Assets::no_data_picture`]).
    pub(super) no_data_picture: Option<Picture>,
    /// The battle Results screen's ABILITY picture ([`Assets::ability_picture`]).
    pub(super) ability_picture: Option<Picture>,
    pub(super) purposes: Vec<Purpose>,
    pub(super) purpose_limits: PurposeLimits,
    pub(super) purpose_card_labels: Vec<String>,
    /// By Noise form; empty if the cart's files don't decode.
    pub(super) noise_art: Vec<NoiseArt>,
    /// The Sub Cards' names (SmEnrgy ... SrchEye).
    pub(super) sub_card_names: Vec<String>,
    pub(super) hp_memory_names: Vec<String>,
    /// Item list 2's names ([`KEY_ITEM_NAMES_BLOCK`]).
    pub(super) key_item_names: Vec<String>,
    /// The servers' names by server number ([`SERVER_NAMES_BLOCK`]).
    pub(super) server_names: Vec<String>,
    /// [`BROTHER_CARDS_FIRST`]'s cards; empty if the cart's files don't
    /// decode.
    pub(super) brother_cards: Vec<Picture>,
    /// The Brother screen's card for an empty slot while Mega Man has
    /// Rogue Noise ([`Assets::rogue_empty_card`]).
    pub(super) rogue_empty_card: Option<Picture>,
    /// The field's talking mugshots of Black Ace and Red Joker, 40x48.
    pub(super) version_mugshots: [Option<Picture>; 2],
    /// The Custom Screen's METEOR SERVER ACCESS banners of Black Ace and
    /// Red Joker, 128x64.
    pub(super) version_banners: [Option<Picture>; 2],
    /// The folder screen's Brother card backgrounds, Black Ace's and Red
    /// Joker's ([`card_panel_background`]).
    pub(super) brother_card_backgrounds: [Option<Picture>; 2],
    /// The same, the panel's whole picture window.
    pub(super) brother_card_windows: [Option<Picture>; 2],
    /// The folder screen's EQUIPD label, on and off ([`equipped_label`](Assets::equipped_label)).
    pub(super) equipped_labels: [Option<Picture>; 2],
    /// The folder list's "E" ([`equipped_folder_mark`](Assets::equipped_folder_mark)).
    pub(super) equipped_folder_mark: Option<Picture>,
    /// The Custom Screen's Satellite and Meteor Server cards
    /// ([`BATTLE_SERVER_CARDS`]).
    pub(super) battle_server_cards: [Option<Picture>; 2],
    /// By server number.
    pub(super) servers: Vec<[u16; SERVER_CARDS]>,
    /// The Transformation Archives, in ID order.
    pub(super) archives: Vec<Archive>,
    /// Ace Program's name on Red Joker, from the ability names' table.
    pub(super) joker_program: String,
    /// The cart's version and its DS menu icon.
    pub(super) version_icon: Option<(Version, image::RgbaImage)>,
    /// The title screen's marks, in [`MAIN_MENU_STARS`] order
    /// ([`title_mark`]).
    pub(super) title_marks: Vec<Option<Picture>>,
    pub(super) boss_records: Vec<BossRecord>,
    pub(super) ga_time_limits: [u32; NUM_GA_TIME_LIMITS],
    /// By row: the boss record it reads (0 none) and its 12 values.
    pub(super) galaxy_advances: Vec<(u16, [u16; NUM_GA_DAMAGES])>,
    /// The ten teams' logos by logo number (0 has none), each on the
    /// [`TEAM_LOGO_CANVAS`].
    pub(super) team_logos: Vec<Option<Picture>>,
    /// Each team's Purpose text, by logo number.
    pub(super) team_purposes: Vec<String>,
    /// The characters' names, by character ID.
    pub(super) character_names: Vec<String>,
}

impl Assets {
    /// This load's number, unique for the run (see the field).
    pub fn load_id(&self) -> usize {
        self.load_id
    }

    pub fn new(offsets: &'static Offsets, rom: Vec<u8>) -> Self {
        Self::new_with(offsets, rom, sango_gamesupport::AssetDisplay::default())
    }

    /// [`new`](Self::new), with the text shown as `display` asks (a
    /// package's `[display]`, such as an English translation's names in
    /// full-width letters shown as plain ones).
    pub fn new_with(offsets: &'static Offsets, rom: Vec<u8>, display: sango_gamesupport::AssetDisplay) -> Self {
        load_check_keys(&rom);
        let cart = nds::Cart::new(rom);
        let arm9 = Arm9 { rom: cart.rom() };
        let table = arm9.get(offsets.cards);
        let cards: Vec<[u8; 16]> = table
            .chunks_exact(16)
            .take(NUM_CARDS)
            .map(|c| c.try_into().unwrap())
            .collect();
        let archive = cart.file(offsets.pictures);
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
        let pictures = sango_gamesupport_common_dataview::par_map(cards.len(), |i| picture_and_icon(&cards[i]));
        // gBattleCards500 sits just before gBattleCards in every build.
        let cards_500: Vec<[u8; 16]> = arm9
            .get(offsets.cards - (16 * NUM_CARDS_500) as u32)
            .chunks_exact(16)
            .take(NUM_CARDS_500)
            .map(|c| c.try_into().unwrap())
            .collect();
        let pictures_500 = sango_gamesupport_common_dataview::par_map(cards_500.len(), |i| picture_and_icon(&cards_500[i]));
        let text = |(file, index): (&str, usize)| {
            message_table(cart.file(file), index)
                .unwrap_or_default()
                .iter()
                .map(|m| if offsets.japanese { display.apply(decode_japanese(m)) } else { decode(m) })
                .collect::<Vec<_>>()
        };
        let marks = archive_entry(cart.file(offsets.marks.0), offsets.marks.1)
            .map(|d| marks(&d))
            .unwrap_or_default();
        let infotbl = |entry: usize| archive_entry(cart.file(offsets.infotbl), entry).unwrap_or_default();
        let u16_at = |data: &[u8], at: usize| {
            data.get(at..at + 2)
                .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
                .unwrap_or(0)
        };

        let white_cards = infotbl(8)
            .chunks_exact(8)
            .map(|set| std::array::from_fn(|i| u16_at(set, 2 * i)))
            .collect();

        // The card sort table: 14 bytes per card from card 1, the first
        // u16 the "ID" order key (1-397, unique; 0 for unused IDs), then
        // a name key per language (RE notes docs/card_order.md).
        let card_order = infotbl(4).chunks_exact(14).map(|r| u16_at(r, 0)).collect();
        let name_key = if offsets.japanese { 2 } else { 4 };
        let card_name_order = infotbl(4).chunks_exact(14).map(|r| u16_at(r, name_key)).collect();

        // Each ability ID: an effect and a level (gAbilityEffects), the
        // effect's name and capacity record (14 bytes: u8 sort key, u8 group, u8
        // levels, u8, then a u16 capacity per level).
        let ability_names = text(offsets.ability_names);
        let ability_descriptions = text(offsets.ability_descriptions);
        let records = infotbl(5);
        let effects = arm9.get(offsets.ability_effects);
        let abilities = (0..NUM_ABILITIES)
            .map_while(|i| {
                let effect = u16_at(effects.get(4 * i..4 * i + 4)?, 0);
                let level = u16_at(effects.get(4 * i..4 * i + 4)?, 2) as usize;
                let index = effect.checked_sub(FIRST_ABILITY)? as usize;
                let record = records.get(index * 14..index * 14 + 14)?;
                Some(Ability {
                    id: FIRST_ABILITY + i as u16,
                    effect,
                    level: level as u8,
                    name: ability_names.get(index).cloned().unwrap_or_default(),
                    description: ability_descriptions.get(index).cloned().unwrap_or_default(),
                    capacity: u16_at(record, 4 + 2 * level.min(4)),
                    sort_key: record[0],
                    group: record[1],
                })
            })
            .collect();

        let noise_card_names = text(offsets.noise_card_names);
        // Item names by kind (`func_0202a5a4`): the Sub Cards (0x2000 up)
        // are mess_static block 10 in both languages.
        let sub_card_names = text((offsets.names.0, SUB_CARD_NAMES_BLOCK));
        let hp_memory_names = text((offsets.names.0, HP_MEMORY_NAMES_BLOCK));
        let key_item_names = text((offsets.names.0, KEY_ITEM_NAMES_BLOCK));
        let server_names = text((offsets.names.0, SERVER_NAMES_BLOCK));
        let noise_table = arm9.get(offsets.noise_cards);
        let noise_cards = (0..NUM_NOISE_CARDS)
            .map_while(|i| {
                let r = noise_table.get(10 * i..10 * i + 10)?;
                Some(NoiseCard {
                    number: r[0],
                    suit: r[2],
                    rank: r[3],
                    ability: u16_at(r, 4),
                    name: noise_card_names.get(i).cloned().unwrap_or_default(),
                })
            })
            .collect();

        let weapon_names = text(offsets.mega_weapon_names);
        let weapon_descriptions = text(offsets.mega_weapon_descriptions);
        let weapon_stats = infotbl(2);
        let mega_weapons = (0..NUM_MEGA_WEAPONS)
            .map_while(|i| {
                let s = weapon_stats.get(5 * i..5 * i + 5)?;
                Some(MegaWeapon {
                    id: FIRST_MEGA_WEAPON + i as u16,
                    name: weapon_names.get(i).cloned().unwrap_or_default(),
                    description: weapon_descriptions.get(i).cloned().unwrap_or_default(),
                    attack: s[0],
                    rapid: s[1],
                    charge: s[2],
                    effect: s[3],
                })
            })
            .collect();

        // gPurposeTable: three ability IDs, the count that counts, the
        // Purpose's number.
        let purpose_names = text(offsets.purpose_names);
        let purpose_table = arm9.get(offsets.purposes);
        let purposes = (0..NUM_PURPOSES)
            .map_while(|i| {
                let r = purpose_table.get(8 * i..8 * i + 8)?;
                Some(Purpose {
                    name: purpose_names.get(PURPOSE_NAMES_FIRST + i).cloned().unwrap_or_default(),
                    abilities: (0..(r[6] as usize).min(3)).map(|k| u16_at(r, 2 * k)).collect(),
                })
            })
            .collect();

        let local = cart.file(offsets.marks.0);
        let brother_cards = (BROTHER_CARDS_FIRST..BROTHER_CARDS_FIRST + NUM_BROTHER_CARDS)
            .map(|entry| menu_sprite(&archive_entry(local, entry)?, 0, 0))
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default();
        let brother_card_backgrounds = CARD_PANEL_PALETTES.map(|palette| {
            card_panel_background(&archive_entry(local, CARD_PANEL_ENTRY)?, palette)
        });
        let brother_card_windows = CARD_PANEL_PALETTES.map(|palette| {
            card_panel_window(&archive_entry(local, CARD_PANEL_ENTRY)?, palette)
        });
        let equipped_labels = [0, 1].map(|frame| {
            menu_sprite(&archive_entry(local, EQUIPPED_LABEL_ENTRY)?, frame, 0).map(|p| trim_transparent(&p))
        });
        let equipped_folder_mark = archive_entry(local, EQUIPPED_FOLDER_ENTRY)
            .and_then(|d| menu_sprite(&d, 0, 0))
            .map(|p| trim_transparent(&p));
        let servers = infotbl(SERVERS_ENTRY)
            .chunks_exact(2 * SERVER_CARDS)
            .map(|s| std::array::from_fn(|i| u16_at(s, 2 * i)))
            .collect();

        let folder_names = text((offsets.names.0, FOLDER_NAMES_BLOCK));
        let archives = archives_of(&infotbl(FOLDERS_ENTRY), &folder_names);

        let (fieldobj, none, libra) = offsets.portraits;
        let (subscreen, cards_entry, symbols_entry) = offsets.noise_art;
        let noise_cards_file = archive_entry(cart.file(subscreen), cards_entry).unwrap_or_default();
        let symbols_file = archive_entry(cart.file(subscreen), symbols_entry).unwrap_or_default();
        let noise_art = (0..NUM_NOISE_FORMS)
            .map(|form| {
                let entry = if form == 0 { none } else { libra + 2 * (form - 1) };
                Some(NoiseArt {
                    portrait: menu_sprite(&archive_entry(cart.file(fieldobj), entry)?, 0, 0)?,
                    card: menu_sprite(&noise_cards_file, NOISE_CARD_FRAMES[form], 0)?,
                    symbol: menu_sprite(&symbols_file, NOISE_SYMBOL_FRAMES[form], 0)?,
                })
            })
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default();
        // The entry after the Brother screen's Noise cards: the purple
        // Rogue card an empty slot shows while Mega Man has Rogue Noise,
        // 80x48 (the same in all four carts).
        let rogue_empty_card =
            archive_entry(cart.file(subscreen), cards_entry + 1).and_then(|data| menu_sprite(&data, 0, 0));

        // Black Ace's and Red Joker's mugshots: the field sprite archive's
        // entries 62 and 63 after the Noise-less portrait (US 584/585,
        // JP 585/586), cell 0 the still face, the same in all four carts.
        let version_mugshots = [VERSION_MUGSHOT_BLACK_ACE, VERSION_MUGSHOT_RED_JOKER]
            .map(|after| menu_sprite(&archive_entry(cart.file(fieldobj), none + after)?, 0, 0));

        // The two cards whose own entries are "????" are named in the
        // next tables, the ones for IDs 0x500 up (Brother and server
        // cards): mess_static 16 / mess_sub 2, as the game's lists show
        // them.
        let mut names = text(offsets.names);
        let mut descriptions = text(offsets.descriptions);
        let names_500 = text((offsets.names.0, offsets.names.1 + 1));
        let descriptions_500 = text((offsets.descriptions.0, offsets.descriptions.1 + 1));
        for (card, shown_as) in SHOWN_AS {
            let at = shown_as - FIRST_SPECIAL_ID;
            if let (Some(name), Some(shown)) = (names.get_mut(card), names_500.get(at)) {
                *name = shown.clone();
            }
            if let (Some(description), Some(shown)) = (descriptions.get_mut(card), descriptions_500.get(at)) {
                *description = shown.clone();
            }
        }

        let boss_names = text((offsets.names.0, BOSS_NAMES_BLOCK));
        let record_table = arm9.get(offsets.boss_records);
        let boss_records = (0..NUM_BOSS_RECORDS)
            .map_while(|i| {
                let r = record_table.get(6 * i..6 * i + 6)?;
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
            .collect();
        let ga_table = arm9.get(offsets.galaxy_advances);
        let u32_at = |data: &[u8], at: usize| {
            data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).unwrap_or(u32::MAX)
        };
        let ga_time_limits = std::array::from_fn(|i| u32_at(ga_table, 4 * i));
        let galaxy_advances = (0..NUM_GALAXY_ADVANCES)
            .map_while(|i| {
                let r = ga_table.get(4 * NUM_GA_TIME_LIMITS + 26 * i..)?.get(..26)?;
                Some((u16_at(r, 0), std::array::from_fn(|k| u16_at(r, 2 + 2 * k))))
            })
            .collect();

        // The team logos: the file table must point into the menu sprite
        // archive, or there are none.
        let logo_table = arm9.get(offsets.team_logos);
        let team_logos = (0..NUM_TEAM_LOGOS)
            .map(|n| {
                let id = logo_table.get(4 * n..4 * n + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))?;
                if n == 0 || id >> 16 != TEAM_LOGO_ARCHIVE {
                    return None;
                }
                let (sprite, origin) =
                    menu_sprite_placed(&archive_entry(cart.file(subscreen), (id & 0xffff) as usize)?, 0, 0, 0)?;
                Some(team_logo_canvas(&sprite, origin))
            })
            .collect();
        let team_purposes = text((offsets.names.0, TEAM_PURPOSES_BLOCK));

        Self {
            load_id: {
                static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
            offsets,
            cards,
            names,
            descriptions,
            cards_500,
            names_500,
            descriptions_500,
            pictures,
            pictures_500,
            marks,
            white_cards,
            card_order,
            card_name_order,
            abilities,
            noise_cards,
            mega_weapons,
            zenny_picture: zenny_picture(cart.file("/datbin/com/btl_result.bin")),
            no_data_picture: results_picture(cart.file("/datbin/com/btl_result.bin"), RESULTS_NO_DATA),
            ability_picture: ability_picture(cart.file("/datbin/com/btl_result_local.bin")),
            purposes,
            purpose_limits: purpose_limits(arm9.code()),
            purpose_card_labels: text(offsets.purpose_card_labels),
            noise_art,
            sub_card_names,
            hp_memory_names,
            key_item_names,
            server_names,
            brother_cards,
            rogue_empty_card,
            version_mugshots,
            version_banners: VERSION_BANNERS
                .1
                .map(|entry| menu_sprite(&archive_entry(cart.file(VERSION_BANNERS.0), entry)?, 0, 0)),
            brother_card_backgrounds,
            brother_card_windows,
            equipped_labels,
            equipped_folder_mark,
            battle_server_cards: BATTLE_SERVER_CARDS
                .1
                .map(|entry| battle_server_card(cart.file(BATTLE_SERVER_CARDS.0), entry)),
            servers,
            archives,
            joker_program: ability_names.get(JOKER_PROGRAM_NAME).cloned().unwrap_or_default(),
            version_icon: version_icon(cart.rom()),
            title_marks: MAIN_MENU_STARS
                .iter()
                .map(|&star| title_mark(&cart, offsets, star))
                .collect(),
            boss_records,
            ga_time_limits,
            galaxy_advances,
            team_logos,
            team_purposes,
            character_names: text((offsets.names.0, CHARACTER_NAMES_BLOCK)),
            // Last: `text` above borrows it.
            display,
        }
    }
}
