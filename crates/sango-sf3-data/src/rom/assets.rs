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
        let cards = read_cards(arm9.get(offsets.cards), NUM_CARDS);
        let archive = cart.file(offsets.pictures);
        let pictures = read_card_pictures(archive, &cards);
        // gBattleCards500 sits just before gBattleCards in every build.
        let cards_500 = read_cards(arm9.get(offsets.cards - (16 * NUM_CARDS_500) as u32), NUM_CARDS_500);
        let pictures_500 = read_card_pictures(archive, &cards_500);
        let text = Messages { cart: &cart, japanese: offsets.japanese, display: &display };
        let marks = archive_entry(cart.file(offsets.marks.0), offsets.marks.1)
            .map(|d| marks(&d))
            .unwrap_or_default();
        let infotbl = |entry: usize| archive_entry(cart.file(offsets.infotbl), entry).unwrap_or_default();

        let white_cards = read_white_cards(&infotbl(8));
        let card_order = read_card_order(&infotbl(4), 0);
        let name_key = if offsets.japanese { 2 } else { 4 };
        let card_name_order = read_card_order(&infotbl(4), name_key);

        let ability_names = text.table(offsets.ability_names);
        let ability_descriptions = text.table(offsets.ability_descriptions);
        let abilities = read_abilities(
            arm9.get(offsets.ability_effects),
            &infotbl(5),
            &ability_names,
            &ability_descriptions,
        );

        let noise_card_names = text.table(offsets.noise_card_names);
        // Item names by kind (`func_0202a5a4`): the Sub Cards (0x2000 up)
        // are mess_static block 10 in both languages.
        let sub_card_names = text.table((offsets.names.0, SUB_CARD_NAMES_BLOCK));
        let hp_memory_names = text.table((offsets.names.0, HP_MEMORY_NAMES_BLOCK));
        let key_item_names = text.table((offsets.names.0, KEY_ITEM_NAMES_BLOCK));
        let server_names = text.table((offsets.names.0, SERVER_NAMES_BLOCK));
        let noise_cards = read_noise_cards(arm9.get(offsets.noise_cards), &noise_card_names);

        let weapon_names = text.table(offsets.mega_weapon_names);
        let weapon_descriptions = text.table(offsets.mega_weapon_descriptions);
        let mega_weapons = read_mega_weapons(&infotbl(2), &weapon_names, &weapon_descriptions);

        let purpose_names = text.table(offsets.purpose_names);
        let purposes = read_purposes(arm9.get(offsets.purposes), &purpose_names);

        let local = cart.file(offsets.marks.0);
        let brother_cards = read_brother_cards(local);
        let brother_card_backgrounds = read_brother_card_backgrounds(local);
        let brother_card_windows = read_brother_card_windows(local);
        let equipped_labels = read_equipped_labels(local);
        let equipped_folder_mark = read_equipped_folder_mark(local);
        let servers = read_servers(&infotbl(SERVERS_ENTRY));

        let folder_names = text.table((offsets.names.0, FOLDER_NAMES_BLOCK));
        let archives = archives_of(&infotbl(FOLDERS_ENTRY), &folder_names);

        let noise_art = read_noise_art(&cart, offsets);
        let rogue_empty_card = read_rogue_empty_card(&cart, offsets);
        let version_mugshots = read_version_mugshots(&cart, offsets);

        let mut names = text.table(offsets.names);
        let mut descriptions = text.table(offsets.descriptions);
        let names_500 = text.table((offsets.names.0, offsets.names.1 + 1));
        let descriptions_500 = text.table((offsets.descriptions.0, offsets.descriptions.1 + 1));
        name_shown_as(&mut names, &names_500);
        name_shown_as(&mut descriptions, &descriptions_500);

        let boss_names = text.table((offsets.names.0, BOSS_NAMES_BLOCK));
        let boss_records = read_boss_records(arm9.get(offsets.boss_records), &boss_names);
        let ga_table = arm9.get(offsets.galaxy_advances);
        let ga_time_limits = read_ga_time_limits(ga_table);
        let galaxy_advances = read_galaxy_advances(ga_table);

        let (subscreen, _, _) = offsets.noise_art;
        let team_logos = read_team_logos(arm9.get(offsets.team_logos), cart.file(subscreen));
        let team_purposes = text.table((offsets.names.0, TEAM_PURPOSES_BLOCK));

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
            purpose_card_labels: text.table(offsets.purpose_card_labels),
            noise_art,
            sub_card_names,
            hp_memory_names,
            key_item_names,
            server_names,
            brother_cards,
            rogue_empty_card,
            version_mugshots,
            version_banners: read_version_banners(&cart),
            brother_card_backgrounds,
            brother_card_windows,
            equipped_labels,
            equipped_folder_mark,
            battle_server_cards: read_battle_server_cards(&cart),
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
            character_names: text.table((offsets.names.0, CHARACTER_NAMES_BLOCK)),
            // Last: `text` above borrows it.
            display,
        }
    }
}
