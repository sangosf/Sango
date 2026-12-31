use super::views::ChipsView;

fn test_keys() -> &'static rom::CheckKeys {
    rom::test_check_keys()
}

use super::*;
use sango_common_data::save::Save as _;

/// The card every SF3 save in `SF3_SAVES_DIR` leads with in the save
/// picker, each file, against the cart in `SF3_ROM` (printed; a save
/// with cards in its equipped folder must lead with one).
#[test]
#[ignore = "needs SF3_ROM and SF3_SAVES_DIR"]
fn lead_cards_of_real_saves() {
    use sango_common_data::rom::Assets as _;
    let rom = std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap();
    let cards = rom::picker_cards(&rom).unwrap();
    let assets = rom::Assets::new(&rom::CRRE_00, rom);
    for entry in std::fs::read_dir(std::env::var("SF3_SAVES_DIR").unwrap()).unwrap() {
        let path = entry.unwrap().path();
        let Ok(save) = Save::new(&std::fs::read(&path).unwrap()) else { continue };
        for file in 0..FILE_REGIONS.len() {
            let Some((data, _)) = read_file(&save.flash, file) else { continue };
            let lead = Save::lead_card(&data, &cards);
            let name = lead.and_then(|id| assets.chip(id as usize)?.name());
            eprintln!(
                "{} DATA0{}: noise {} -> {:?} {:?}",
                path.file_name().unwrap().to_string_lossy(),
                file + 1,
                data[Save::profile(0) + PROFILE_NOISE],
                lead.map(|id| format!("{id:#x}")),
                name
            );
        }
    }
}

/// The archive a folder holds, its Noise form, the cards the folder view
/// shows and the card the save picker leads with all come from the table
/// passed in (the cart in use, a Mod's included), not one for the run.
#[test]
fn archives_come_from_the_table_passed() {
    use sango_common_data::save::ChipsView as _;
    let archive = |cards: [u16; 30], noise| rom::Archive {
        id: rom::FIRST_ARCHIVE_ID,
        name: String::new(),
        cards,
        noise,
    };
    let clean = vec![archive([0x011; 30], 3)];
    let modded = vec![archive([0x022; 30], 7)];
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    for slot in 0..FOLDER_SIZE {
        save.set_folder_card(1, slot, 0x033);
    }
    save.set_equipped_folder(1);
    save.set_folder_archive(1, rom::FIRST_ARCHIVE_ID);

    assert_eq!(save.folder_archive_loaded(1, &clean).map(|a| a.cards[0]), Some(0x011));
    assert_eq!(save.folder_archive_loaded(1, &modded).map(|a| a.cards[0]), Some(0x022));
    assert!(save.folder_archive_loaded(1, &[]).is_none(), "no cart: no archive");
    assert_eq!(save.archive_noise(&clean), Some(3));
    assert_eq!(save.archive_noise(&modded), Some(7));
    assert_eq!(save.archive_noise(&[]), None);

    let cards = |archives| rom::PickerCards { cards: vec![], white_cards: vec![], archives };
    assert_eq!(Save::lead_card(save.data(), &cards(clean.clone())), Some(0x011));
    assert_eq!(Save::lead_card(save.data(), &cards(modded.clone())), Some(0x022));
    assert_eq!(Save::lead_card(save.data(), &cards(vec![])), Some(0x033), "no archive: the folder's own");

    assert_eq!(ChipsView { save: &save, archives: &modded }.chip(1, 0).map(|c| c.id), Some(0x022));
    assert_eq!(ChipsView { save: &save, archives: &[] }.chip(1, 0).map(|c| c.id), Some(0x033));
}

/// The save picker's card comes from the cards its picture is drawn
/// from: the picked Mod's when they are passed, the clean cart's from
/// the last ROM scan (as before they could be passed) otherwise.
#[test]
fn picker_card_comes_from_the_cards_passed() {
    let archive = |cards: [u16; 30]| rom::Archive {
        id: rom::FIRST_ARCHIVE_ID,
        name: String::new(),
        cards,
        noise: 0,
    };
    let cards = |archives| rom::PickerCards { cards: vec![], white_cards: vec![], archives };
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    for slot in 0..FOLDER_SIZE {
        save.set_folder_card(1, slot, 0x033);
    }
    save.set_equipped_folder(1);
    save.set_folder_archive(1, rom::FIRST_ARCHIVE_ID);
    let file = save.file;

    crate::picker_cards::keep_for_test(cards(vec![archive([0x011; 30])]));
    let clean = Save::lead_card(save.data(), &crate::picker_cards::cards().unwrap()).map(u32::from);
    assert_eq!(clean, Some(0x011));
    assert_eq!(save.picker_icon_id(file, None), clean, "no cards passed: the clean cart's, as before");
    let modded = cards(vec![archive([0x022; 30])]);
    assert_eq!(save.picker_icon_id(file, Some(&modded)), Some(0x022));
    assert_eq!(save.picker_icon_id(file, Some(&cards(vec![]))), Some(0x033), "the Mod's cart has no archive");
    assert_eq!(save.picker_icon_id(file, Some(&5u8)), clean, "another game's data: the clean cart's");
}

#[test]
fn text_chars_round_trip() {
    for ch in "Az09!~ ¥éÿŒœ".chars() {
        assert_eq!(encode_char(ch).map(decode_char), Some(ch), "{ch:?}");
    }
    assert_eq!(encode_char(' '), Some(0xff3f), "the space is code 0x5f");
    for ch in ['_', '\\', 'Æ', '\n'] {
        assert_eq!(encode_char(ch), None, "{ch:?}");
    }
    // JP text is its own code points (a JP save's folder name:
    // スバルフォルダ, 0x30b9 ...).
    for ch in "あスバル星河　‐".chars() {
        assert_eq!(encode_char(ch).map(decode_char), Some(ch), "{ch:?}");
    }
    assert_eq!(encode_char('ス'), Some(0x30b9));
    assert_eq!(decode_char(0x0005), '?');
}

/// Every emblem pixel has its own place in the 30 tiles.
#[test]
fn emblem_layout() {
    let mut seen = std::collections::HashSet::new();
    for y in 0..EMBLEM_SIZE.1 {
        for x in 0..EMBLEM_SIZE.0 {
            let (tile, i) = emblem_tile_at(x, y);
            assert!(tile < EMBLEM_TILES_LEN / 32 && i < 64);
            assert!(seen.insert((tile, i)));
        }
    }
    assert_eq!(emblem_tile_at(32, 0), (16, 0));
    assert_eq!(emblem_tile_at(0, 32), (20, 0));
    assert_eq!(emblem_tile_at(39, 47), (29, 63));
}

/// An emblem written from RGBA reads back the same; too many colors
/// or the wrong size are refused and change nothing.
#[test]
fn emblem_round_trip() {
    let mut save = Save {
        flash: vec![],
        version: Version::RedJoker,
        file: 0,
        data: vec![0; DATA_SIZE],
        small: None,
        small_edited: false,
        edited: false,
        card_list_before_fix: None,
    };
    let (w, h) = EMBLEM_SIZE;
    let colors = |n: u32| -> Vec<u8> {
        (0..w * h)
            .flat_map(|p| {
                let k = p % (n + 1);
                if k == 0 { [0, 0, 0, 0] } else { [(k * 16) as u8 | 7, 255 - (k * 8) as u8, 0, 255] }
            })
            .collect()
    };
    // Channels a DS can hold exactly: 5-bit values scaled up.
    let rgba: Vec<u8> = colors(15)
        .chunks_exact(4)
        .flat_map(|p| [p[0] >> 3, p[1] >> 3, p[2] >> 3].map(|v| (v as u32 * 255 / 31) as u8).into_iter().chain([p[3]]))
        .collect();
    save.set_profile_emblem_rgba(2, &rgba).unwrap();
    assert_eq!(save.profile_emblem_rgba(2).chunks_exact(4).map(|p| p[3]).collect::<Vec<_>>(),
        rgba.chunks_exact(4).map(|p| p[3]).collect::<Vec<_>>());
    assert_eq!(save.profile_emblem_rgba(2), rgba);
    assert_eq!(save.data[Save::profile(2) + PROFILE_CUSTOM] & CUSTOM_EMBLEM, 1);
    let before = save.profile_emblem_bytes(2).to_vec();
    assert_eq!(save.set_profile_emblem_rgba(2, &colors(16)), Err(EmblemError::Colors(16)));
    assert_eq!(save.set_profile_emblem_rgba(2, &rgba[..rgba.len() - 4 * w as usize]), Err(EmblemError::Size(40, 47)));
    assert_eq!(save.profile_emblem_bytes(2), &before[..]);
}

/// A Brother's text and number fields written into each dump in
/// `SF3_SAVE_DIR` read back the same after the save is written out.
#[test]
#[ignore = "needs SF3_SAVE_DIR"]
fn profile_fields_round_trip() {
    let dir = std::env::var("SF3_SAVE_DIR").unwrap();
    for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        if path.extension().is_none_or(|e| e != "sav") {
            continue;
        }
        let mut save = Save::new(&std::fs::read(&path).unwrap()).unwrap();
        eprintln!("{:?}: message {:?}", path.file_name().unwrap(), save.profile_text(0, ProfileText::Message));
        save.set_profile_text(3, ProfileText::Name, "Bro Three!_");
        save.set_profile_text(3, ProfileText::Team, "a team name that is too long");
        save.set_profile_text(3, ProfileText::Message, "first line\nsecond line\nthird");
        save.set_profile_number(3, ProfileNumber::LinkPowerGiven, 500);
        save.set_profile_number(3, ProfileNumber::OnlineWins, 42);
        save.set_profile_text(3, ProfileText::Weakness, "rain");
        save.set_profile_noise(3, 7);
        save.set_profile_noise(3, NUM_NOISE_FORMS);
        let version = save.profile_version(3);
        let other = if version == Version::RedJoker { Version::BlackAce } else { Version::RedJoker };
        save.set_profile_version(3, other);
        save.set_profile_text(3, ProfileText::FavGame, "a game named 17 c");
        let back = Save::new(&save.to_sram_dump()).unwrap();
        assert_eq!(back.profile_text(3, ProfileText::Name), "Bro Three!");
        assert_eq!(back.profile_text(3, ProfileText::Team), "a team name ");
        assert_eq!(back.profile_text(3, ProfileText::Message), "first line\nsecond line");
        assert_eq!(back.profile_number(3, ProfileNumber::LinkPowerGiven), 130);
        assert_eq!(back.profile_number(3, ProfileNumber::OnlineWins), 42);
        assert_eq!(back.profile_text(3, ProfileText::Weakness), "rain");
        assert_eq!(back.profile_noise(3), 7, "Taurus, and past Rogue is dropped");
        assert_eq!(back.profile_version(3), other);
        assert_eq!(back.data()[Save::profile(3) + PROFILE_VERSION], (other == Version::RedJoker) as u8);
        assert_eq!(back.profile_text(3, ProfileText::FavGame), "a game named 17 ");
        assert_eq!(back.profile_text(3, ProfileText::DislikedFood), save.profile_text(3, ProfileText::DislikedFood));
        assert_eq!(back.data()[..Save::profile(3)], save.data()[..Save::profile(3)], "nothing before it moved");
    }
}

/// The Param box of the Libra save: its stored max HP, then one HP+500
/// and the Noise Cards fewer;
/// Mega Weapons equip and are marked owned.
#[test]
#[ignore = "needs SF3_ROM_DIR and SF3_SAVE_DIR"]
fn param_box_and_mega_weapon() {
    let roms = std::path::PathBuf::from(std::env::var("SF3_ROM_DIR").unwrap());
    let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
    let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(roms.join("rj_us.nds")).unwrap());
    let mut save = Save::new(&std::fs::read(dir.join("rj_us_libra.sav")).unwrap()).unwrap();
    let param = save.param(&cart);
    assert_eq!(param.max_hp, 3200);
    assert!(param.noise_on);
    eprintln!("{param:?}");
    assert_eq!(param.support, Some(0x077), "DblStonS: DblStone");
    assert!(param.abilities.iter().any(|a| a.noise && a.effect == 0x3807), "HollowN's NoParlyz");
    let noise_rows = param.abilities.iter().take_while(|a| a.noise).count();
    assert_eq!(param.abilities.len() - noise_rows, 12, "every equipped ability, HP+500 twice too");
    let mut abilities: Vec<u16> = save.equipped_abilities().into_iter().filter(|&a| a != 0).collect();
    let hp500 = abilities.iter().position(|&a| cart.ability(a).unwrap().effect == 0x386e).unwrap();
    abilities.remove(hp500);
    save.set_equipped_abilities(&abilities);
    assert_eq!(save.param(&cart).max_hp, 2700);
    save.set_noise_cards_on(false);
    let off = save.param(&cart);
    assert_eq!(off.max_hp, 2700 - 900 - (3200 - 2000 - 900), "no Noise Card or Noise Hand HP");
    save.data[HP_MEMORY_COUNTS] = 10;
    save.data[HP_MEMORY_COUNTS + 1] = 5;
    assert_eq!(save.base_hp(), 300);
    save.set_hp_memories(0, 99);
    assert_eq!(save.hp_memories(0), MAX_HP_MEMORIES, "capped as the game caps it");
    save.set_hp_memories(1, 30);
    assert_eq!(save.base_hp(), 1000);
    save.set_hp_memories(0, 2);
    save.set_hp_memories(1, 1);
    assert_eq!(save.base_hp(), 140);
    assert!(!off.noise_on);
    save.data[MEGA_WEAPONS_OWNED + 3] = 0;
    save.set_mega_weapon(0x1803);
    assert_eq!(save.mega_weapon(), 0x1803);
    assert!(save.mega_weapon_owned(0x1803));
    assert_eq!(save.mega_weapon_in_battle(), 0x1803);
    save.data[MEGA_WEAPONS_OWNED + 3] = 0;
    assert_eq!(save.mega_weapon_in_battle(), 0x1800, "Pointed Fangs when not owned");
}

/// The Record screen's rows and the Galaxy Advance damage steps read
/// from each cart in `SF3_ROM_DIR` (rj_us.nds, ba_us.nds, rj_jp.nds,
/// ba_jp.nds), and a save's times setting the damage.
#[test]
#[ignore = "needs SF3_ROM_DIR and SF3_SAVE_DIR"]
fn boss_records_and_ga_damage() {
    let roms = std::path::PathBuf::from(std::env::var("SF3_ROM_DIR").unwrap());
    let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
    for (file, offsets, spade) in [
        ("rj_us.nds", &rom::CRRE_00, "SpadMgnesR"),
        ("ba_us.nds", &rom::CRBE_00, "SpadMgnesR"),
        ("rj_jp.nds", &rom::CRRJ_01, "スペード・マグネッツＲ"),
        ("ba_jp.nds", &rom::CRBJ_01, "スペード・マグネッツＲ"),
    ] {
        let cart = rom::Assets::new(offsets, std::fs::read(roms.join(file)).unwrap());
        let rows = cart.boss_records();
        let ids: Vec<u16> = rows.iter().map(|r| r.record).collect();
        assert_eq!(ids, [0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x8a, 0x88, 0x8c, 0x8d, 0x8b, 0x8e], "{file}");
        let cards: Vec<u16> = rows.iter().map(|r| r.card).collect();
        assert_eq!(cards, [0x511, 0x512, 0x513, 0x514, 0x515, 0x516, 0x517, 0x518, 0x519, 0x51a, 0x51b, 0x51d]);
        assert_eq!(rows[0].flag, 0x18b0);
        assert_eq!(rows[0].name, spade, "{file}");
        eprintln!("{file}: {:?}", rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>());
        assert_eq!(cart.ga_time_limits()[0], 0xc00);
        assert_eq!(cart.galaxy_advance(0x511), Some((0x81, [190, 190, 195, 195, 200, 200, 205, 205, 210, 210, 215, 220])));
        assert_eq!(cart.galaxy_advance(0x51c).map(|g| g.0), Some(0), "Rogue reads no time");
        assert_eq!(cart.galaxy_advance(0x001), None);
    }
    let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(roms.join("rj_us.nds")).unwrap());
    let mut save = Save::new(&std::fs::read(dir.join("rj_us_libra.sav")).unwrap()).unwrap();
    let time = |s: u32, cs: u32| s << 8 | cs;
    for (own, damage) in [(time(12, 0), 220), (time(12, 1), 215), (time(32, 0), 190), (time(32, 1), 190), (NO_BOSS_TIME, 190)] {
        for p in save.boss_time_profiles() {
            save.set_boss_time(p, 0x81, NO_BOSS_TIME);
        }
        save.set_boss_time(0, 0x81, own);
        if !save.ga_plus(&cart, 3) {
            assert_eq!(save.ga_damage(&cart, 0x511), Some(damage), "{own:#x}");
        }
    }
    assert_eq!(save.ga_damage(&cart, 0x51c), Some(100), "no time: lowest");
}

/// The folder screen's "+n" on the RJ US dumps in `SF3_SAVE_DIR`,
/// from their abilities and Noise Cards.
#[test]
#[ignore = "needs SF3_ROM and SF3_SAVE_DIR"]
fn attack_bonuses_on_real_saves() {
    use sango_common_data::rom::Assets as _;
    let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap());
    let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
    let open = |name: &str| Save::new(&std::fs::read(dir.join(name)).unwrap()).unwrap();
    let shown = |save: &Save, card: usize| {
        let base = cart.chip(card).unwrap().attack_power();
        (base, save.card_attack_bonus(&cart, card))
    };
    for name in ["rj_us_libra.sav", "rj_us_gemini.sav", "rj_us_rogue.sav", "rj_us_taurus.sav", "rj_us_virgo.sav"] {
        let save = open(name);
        let attack: Vec<_> = save
            .equipped_abilities()
            .into_iter()
            .chain(equipped_noise_cards(&save.data, &cart).into_iter().map(|c| c.ability))
            .filter(|&id| ATTACK_BONUS_EFFECTS.iter().any(|e| Some(e.0) == cart.ability(id).map(|a| a.effect)))
            .filter_map(|id| cart.ability(id).map(|a| a.name.clone()))
            .collect();
        eprintln!(
            "{name}: noise bit {}, {attack:?} -> {:?}; Cannon {:?}, Sword {:?}, Drill Arm 1 {:?}, Heat Upper 1 {:?}, Gemini Spark {:?}, Muramasa {:?}",
            save.noise_cards_on() as u8,
            save.attack_bonuses(&cart),
            shown(&save, 0x001),
            shown(&save, 0x013),
            shown(&save, 0x009),
            shown(&save, 0x030),
            shown(&save, 0x150),
            shown(&save, MURAMASA),
        );
    }

    // Libra: JackCorvsN Fire+20 and RogueN Sword+20, no attack ability.
    let mut save = open("rj_us_libra.sav");
    assert_eq!(save.attack_bonuses(&cart), [0, 20, 0, 20, 0, 0, 0]);
    assert_eq!(shown(&save, 0x001), (40, 0), "Cannon: None");
    assert_eq!(shown(&save, 0x013), (80, 20), "Sword");
    assert_eq!(shown(&save, 0x030), (120, 20), "Heat Upper 1: Fire");
    assert_eq!(shown(&save, 0x150), (70, 20), "Gemini Spark: Elec, sword and break");
    assert_eq!(shown(&save, MURAMASA).1, 0);
    let view = ChipsView { save: &save, archives: &[] };
    assert_eq!(save::ChipsView::attack_bonus(&view, &cart, 3, 0x013), 20);
    assert_eq!(save::ChipsView::attack_bonus(&view, &cart, FIRST_BROTHER_FOLDER, 0x013), 0, "Brothers: none");

    // Break+10, Fire+40 (does nothing), Sword+10.
    save.set_equipped_abilities(&[0x3881, 0x3874, 0x387e]);
    assert_eq!(shown(&save, 0x009), (40, 10), "Drill Arm 1: Break");
    assert_eq!(shown(&save, 0x013), (80, 30));
    assert_eq!(shown(&save, 0x030), (120, 30), "Heat Upper 1: Fire and break");
    assert_eq!(shown(&save, 0x150), (70, 40), "Sword and Break both");
    save.data[NOISE_ENABLED] &= !1;
    assert_eq!(shown(&save, 0x013), (80, 10), "the Noise bit off");
    save.data[NOISE_ENABLED] |= 1;
    // 80 from the abilities is capped at 70, and so is the total.
    save.set_equipped_abilities(&[0x3873; 4]);
    assert_eq!(save.attack_bonuses(&cart)[3], 70);
}

/// Every dump in `SF3_SAVE_DIR` decodes, and one edit round-trips
/// through each. With `SF3_EDIT_OUT` set, the first dump's edit is
/// written there to try in the game.
#[test]
#[ignore = "needs SF3_SAVE_DIR"]
fn real_dumps() {
    rom::set_test_keys(rom::test_cart_keys());
    let dir = std::env::var("SF3_SAVE_DIR").unwrap();
    let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    for (i, path) in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "sav")).enumerate() {
        let dump = std::fs::read(path).unwrap();
        let mut save = Save::new(&dump).unwrap();
        assert_eq!(save.to_sram_dump(), dump, "{path:?}: untouched goes back as it came");
        // Every dump got both distribution cards the game's way: the
        // stored keys are what this player ID gives.
        assert_eq!(save.owner_key_valid(0x0ce), Some(true), "{path:?}");
        assert_eq!(save.owner_key_valid(0x0cf), Some(true), "{path:?}");
        eprintln!(
            "{:?}: {:?}, zenny {}, folders {:?}, card list clean {}",
            path.file_name().unwrap(),
            save.version(),
            save.zenny(),
            (0..NUM_FOLDERS).map(|f| save.folder_name(f)).collect::<Vec<_>>(),
            save.card_list_clean()
        );
        // Every dump has a play time and all 8 main menu stars.
        let time = save.play_time().expect("play time");
        assert!(time > 0 && time <= MAX_PLAY_TIME, "{path:?}");
        assert!(MAIN_MENU_STARS.iter().all(|&s| save.main_menu_star(s)), "{path:?}");
        save.set_zenny(123456);
        save.set_folder_card(0, 0, 0x001);
        save.set_card_count(0x001, 7);
        // 30 ticks on, or back when a maxed play time leaves no room.
        let moved = if time <= MAX_PLAY_TIME - 30 { time + 30 } else { time - 30 };
        save.set_play_time(moved);
        save.set_main_menu_star(MAIN_MENU_STARS[5], false);
        // Mega Man's null matches live in the small region, capped at
        // 99; a Brother's stay in its profile.
        save.set_profile_number(0, ProfileNumber::OnlineNullMatches, 500);
        save.set_profile_number(1, ProfileNumber::OnlineNullMatches, 1337);
        save.set_online_poweroff(true);
        let out = save.to_sram_dump();
        let back = Save::new(&out).unwrap();
        assert_eq!(back.data(), save.data());
        assert_eq!(back.play_time(), Some(moved));
        assert!(!back.main_menu_star(MAIN_MENU_STARS[5]));
        assert_eq!(back.profile_number(0, ProfileNumber::OnlineNullMatches), MAX_NULL_MATCHES);
        assert_eq!(back.small.as_ref().unwrap()[NULL_MATCHES], 99);
        assert_eq!(back.profile_number(1, ProfileNumber::OnlineNullMatches), 1337);
        assert_eq!(back.online_poweroff(), Some(true));
        if i == 0 {
            if let Ok(to) = std::env::var("SF3_EDIT_OUT") {
                std::fs::write(to, &out).unwrap();
            }
        }
    }
}

#[test]
fn fixing_the_card_list_cleans_it_and_unfixing_restores_it() {
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    // A cheat's work: counts of 99 with the check bytes left at the key.
    for card in 0..NUM_LISTED_CARDS {
        data[CARD_LIST_ENTRIES + card * 4] = 99;
        data[CARD_LIST_ENTRIES + card * 4 + 1] = test_keys().cards[card];
    }
    let mut save = Save::new(&flash_with(&data)).unwrap();
    let before = save.data().to_vec();
    assert!(save.card_list_tampered());

    save.set_card_list_fixed(true);
    assert!(!save.card_list_tampered());
    save.set_card_count(5, 3);

    save.set_card_list_fixed(false);
    assert!(save.card_list_tampered());
    let mut expected = before.clone();
    expected[CARD_LIST_ENTRIES + 5 * 4] = 3;
    expected[CARD_LIST_ENTRIES + 5 * 4 + 1] = test_keys().cards[5] ^ 3;
    assert_eq!(save.data(), &expected[..], "all but the edited entry as before");
}

#[test]
fn every_check_can_be_set_either_way() {
    use SaveCheck::*;
    let mut data = vec![0u8; DATA_SIZE];
    data[SUB_CARD_LIST] = 3;
    data[SUB_CARD_LIST + 1] = 2;
    put_u32(&mut data, SUB_CARD_LIST_TOTAL, 4);
    data[MYSTERY_DATA_CHEATED] = 1;
    data[ABILITY_LIST_ENTRIES] = 2;
    let mut save = Save::new(&flash_with(&data)).unwrap();
    for check in [Zenny, CardList, AbilityList, SubCardList, MysteryData, CodeMismatch] {
        save.set_check_clean(check, true);
        assert!(save.check_clean(check), "{check:?} clean");
        save.set_check_clean(check, false);
        assert!(!save.check_clean(check), "{check:?} cheated");
        save.set_check_clean(check, true);
        assert!(save.check_clean(check), "{check:?} clean again");
    }
    assert_eq!(u32_at(save.data(), SUB_CARD_LIST_TOTAL), 5, "raised to the counts' sum");
    assert_eq!(u16_at(save.data(), ABILITY_LIST_CLEAN), 0x65);
    assert_eq!(save.data()[ABILITY_LIST_ENTRIES + 1], test_keys().abilities[0] ^ 2);
    save.set_zenny(777);
    assert!(save.check_clean(Zenny), "an edit keeps Zenny's check right");
}

#[test]
fn owner_keys_can_match_the_player_id_or_not() {
    let mut save = Save::new(&flash_with(&vec![0u8; DATA_SIZE])).unwrap();
    assert!(!save.owner_keys_match());
    save.set_owner_keys(true);
    assert!(save.owner_keys_match());
    assert_eq!(save.owner_key_valid(0x0ce), Some(true));
    assert_eq!(save.owner_key_valid(0x0cf), Some(true));
    save.set_owner_keys(false);
    assert_eq!(save.owner_key_valid(0x0ce), Some(false));
    assert_eq!(save.owner_key_valid(0x0cf), Some(false));
}

#[test]
fn a_clean_card_list_can_be_marked_as_cheated() {
    let mut data = vec![0u8; DATA_SIZE];
    for card in 0..NUM_LISTED_CARDS {
        data[CARD_LIST_ENTRIES + card * 4 + 1] = test_keys().cards[card];
    }
    put_u16(&mut data, CARD_LIST_CLEAN, CARD_LIST_CLEAN_VALUE);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert!(!save.card_list_tampered());

    save.set_card_list_fixed(false);
    assert_eq!(u16_at(save.data(), CARD_LIST_CLEAN), 0);
    assert!(save.card_list_tampered());

    save.set_card_list_fixed(true);
    assert_eq!(u16_at(save.data(), CARD_LIST_CLEAN), CARD_LIST_CLEAN_VALUE);
    assert!(!save.card_list_tampered());
}

#[test]
fn removing_a_card_empties_the_last_slot() {
    use sango_common_data::save::{ChipsView as _, ChipsViewMut as _};
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    for slot in 0..FOLDER_SIZE {
        save.set_folder_card(0, slot, 1 + slot as u16);
    }
    let mut chips = save.view_chips_mut(&sango_common_data::rom::EmptyAssets).unwrap();
    assert!(chips.clear_chip(0, FOLDER_SIZE - 1));
    assert!(chips.chip(0, FOLDER_SIZE - 1).is_none());
    assert_eq!(chips.chip(0, FOLDER_SIZE - 2).unwrap().id, FOLDER_SIZE - 1);
}

#[test]
fn default_and_tag_cards_read_and_write_their_bytes() {
    use sango_common_data::save::{ChipsView as _, ChipsViewMut as _};
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    let at = FOLDERS + FOLDER_STRIDE;
    data[at + FOLDER_DEFAULT] = 0x18;
    data[at + FOLDER_TAGS..][..2].copy_from_slice(&[3, 7]);
    data[FOLDERS + FOLDER_DEFAULT] = NO_SLOT;
    data[FOLDERS + FOLDER_TAGS..][..2].copy_from_slice(&[3, NO_SLOT]);
    data[FOLDERS + 2 * FOLDER_STRIDE + FOLDER_DEFAULT] = 30;
    let mut save = Save::new(&flash_with(&data)).unwrap();

    let chips = save.view_chips(&sango_common_data::rom::EmptyAssets).unwrap();
    assert_eq!(chips.regular_chip_index(1), Some(Some(0x18)));
    assert_eq!(chips.regular_chip_index(0), Some(None));
    assert_eq!(chips.regular_chip_index(2), Some(None), "past the folder: none");
    assert_eq!(chips.tag_chip_indexes(1), None, "no Gemini Noise: no tag cards");
    drop(chips);

    save.set_profile_noise(0, GEMINI_NOISE);
    let mut chips = save.view_chips_mut(&sango_common_data::rom::EmptyAssets).unwrap();
    assert_eq!(chips.tag_chip_indexes(1), Some(Some([3, 7])));
    assert_eq!(chips.tag_chip_indexes(0), Some(None), "one tag card isn't a pair");

    assert!(chips.set_regular_chip_index(1, Some(4)));
    assert!(!chips.set_regular_chip_index(1, Some(30)));
    assert!(chips.set_tag_chip_indexes(1, Some([9, 2])));
    assert!(!chips.set_tag_chip_indexes(1, Some([9, 30])));
    assert_eq!(chips.regular_chip_index(1), Some(Some(4)));
    assert_eq!(chips.tag_chip_indexes(1), Some(Some([9, 2])));
    assert!(chips.set_regular_chip_index(1, None));
    assert!(chips.set_tag_chip_indexes(1, None));
    drop(chips);
    assert_eq!(save.data()[at + FOLDER_TAGS..][..3], [NO_SLOT; 3]);
}

#[test]
fn emptying_a_tag_cards_slot_drops_the_pair_even_when_hidden() {
    use sango_common_data::save::ChipsViewMut as _;
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    data[FOLDERS + FOLDER_TAGS..][..2].copy_from_slice(&[3, 7]);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    let mut chips = save.view_chips_mut(&sango_common_data::rom::EmptyAssets).unwrap();
    assert!(chips.clear_chip(0, 5));
    drop(chips);
    assert_eq!(save.folder_tags(0), Some([3, 7]), "another slot: kept");
    let mut chips = save.view_chips_mut(&sango_common_data::rom::EmptyAssets).unwrap();
    assert!(chips.clear_chip(0, 7));
    drop(chips);
    assert_eq!(save.folder_tags(0), None);
}

#[test]
fn folder_names_round_trip() {
    let mut save = Save::new(&flash_with(&vec![0u8; DATA_SIZE])).unwrap();
    save.set_folder_name(1, "Ace_Folder\u{1f600}!");
    assert_eq!(save.folder_name(1), "AceFolde", "no code for _ or the emoji; 8 chars");
    assert_eq!(u16_at(save.data(), FOLDERS + FOLDER_STRIDE), 0xff21, "'A' is code 0x41");
    save.set_folder_name(1, "Go");
    assert_eq!(save.folder_name(1), "Go");
    assert_eq!(u16_at(save.data(), FOLDERS + FOLDER_STRIDE + 2 * 2), 0, "zeros after the name");
    assert_eq!(save.folder_name(0), "");
}

#[test]
fn brother_folders_are_the_profiles_cards() {
    let mut save = Save::new(&flash_with(&vec![0u8; DATA_SIZE])).unwrap();
    let brother = FIRST_BROTHER_FOLDER + 2;
    let mut view = ChipsView { save: &mut save, archives: &[] };
    assert_eq!(save::ChipsView::regular_chip_index(&view, brother), None, "no default card");
    assert_eq!(save::ChipsView::tag_chip_indexes(&view, brother), None, "no tag cards");
    let card = save::Chip { id: 0x123 };
    assert!(save::ChipsViewMut::set_chip(&mut view, brother, 29, card.clone()));
    assert_eq!(save::ChipsView::chip(&view, brother, 29), Some(card));
    assert!(save::ChipsViewMut::clear_chip(&mut view, brother, 29));
    assert_eq!(save::ChipsView::chip(&view, brother, 29), None);
    assert!(!save::ChipsViewMut::set_chip(
        &mut view,
        ALL_FOLDERS + NUM_ARCHIVE_FOLDERS,
        0,
        save::Chip { id: 1 },
    ));
    save.set_folder_card(brother, 29, 0x123);
    assert_eq!(u16_at(&save.data, Save::profile(3) + 0x604 + 29 * 2), 0x123);
}

#[test]
fn legit_class_limits_trade_megas_for_gigas() {
    assert_eq!(legit_class_limits(0, 0), (10, 5));
    assert_eq!(legit_class_limits(8, 4), (10, 5));
    assert_eq!(legit_class_limits(8, 5), (8, 5), "no more Megas at 5 Gigas");
    assert_eq!(legit_class_limits(9, 4), (10, 4), "no fifth Giga past 8 Megas");
    assert_eq!(legit_class_limits(10, 4), (10, 4));
    assert_eq!(open_class_limits(8, 4), Some([(8, 5), (10, 4)]));
    assert_eq!(open_class_limits(9, 1), None, "locked into 10 and 4");
    assert_eq!(open_class_limits(2, 5), None, "locked into 8 and 5");
}

#[test]
fn class_bonuses_add_the_noise_cards_and_hand() {
    let card = |suit, rank, ability| rom::NoiseCard { number: 0, suit, rank, ability, name: String::new() };
    let filler = |suit, rank| card(suit, rank, 0x3869);
    let queen = card(1, 12, 0x386f); // QueenVrgoN

    let mut data = vec![0u8; DATA_SIZE];
    data[NOISE_ENABLED] = 3;
    put_u16(&mut data, ABILITIES, 0x38ae); // MegaClass+1
    put_u16(&mut data, ABILITIES + 2, 0x38c5); // GigaClass+1
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.class_bonuses(&[]), (1, 1));
    assert_eq!(save.class_bonuses(&[&queen]), (2, 1), "the card's own ability");

    let (c8, c9, c10, cj) = (filler(1, 8), filler(1, 9), filler(1, 10), filler(1, 11));
    let straight_flush = [&c8, &c9, &c10, &cj, &queen];
    assert_eq!(save.class_bonuses(&straight_flush), (3, 2), "the card's, and the hand's Mega and Giga");

    let (qh, qs, qc) = (filler(0, 12), filler(2, 12), filler(3, 12));
    assert_eq!(save.class_bonuses(&[&qh, &qs, &qc, &queen]), (4, 1), "Four of a Kind: Mega +2");

    // The abilities are capped at 5 on their own, the total too.
    for slot in 0..7 {
        put_u16(&mut data, ABILITIES + slot * 2, 0x38ae);
    }
    save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.class_bonuses(&straight_flush), (5, 1));

    data[NOISE_ENABLED] = 2;
    put_u16(&mut data, ABILITIES, 0x38ae);
    for slot in 1..7 {
        put_u16(&mut data, ABILITIES + slot * 2, 0);
    }
    save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.class_bonuses(&straight_flush), (1, 0), "the Noise bit off");
}

#[test]
fn folder_limits_follow_the_class_abilities_and_the_uneditable_flag() {
    struct NoAssets;
    impl sango_common_data::rom::Assets for NoAssets {}

    let mut data = vec![0u8; DATA_SIZE];
    data[EQUIPPED_FOLDER] = 2;
    put_u16(&mut data, ABILITIES, 0x38ae); // MegaClass+1
    put_u16(&mut data, ABILITIES + 2, 0x386f); // MegaClass+1, another cost
    put_u16(&mut data, ABILITIES + 4, 0x38c5); // GigaClass+1
    let save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.equipped_folder(), 2);
    let limits = sango_common_data::legality::folder_limits(&save, &NoAssets, 2);
    assert_eq!((limits.mega_limit, limits.giga_limit), (Some(7), Some(2)));
    assert!(limits.reg_tag_standard_only);

    put_u16(&mut data, FOLDER_ENTRIES + 2 * 4 + 2, 1);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    let limits = sango_common_data::legality::folder_limits(&save, &NoAssets, 2);
    assert_eq!((limits.mega_limit, limits.giga_limit), (None, None), "uneditable: unchecked");
    assert!(sango_common_data::legality::folder_violations(&save, &NoAssets).is_empty(), "may be short");
    let limits = sango_common_data::legality::folder_limits(&save, &NoAssets, 1);
    assert_eq!(limits.mega_limit, Some(7), "the flag is the folder's own");
    assert_eq!(save.folder_archive(2), 1);
    save.set_folder_archive(2, 0x3010);
    assert_eq!(save.folder_archive(2), 0x3010);
    assert!(!save.folder_checked(2), "an archive is unchecked too");
    save.set_folder_archive(3, 0x3010);
    assert_eq!(save.folder_archive(3), 0x3010, "Folder 4 loads one too");
    save.set_folder_checked(2, true);
    assert!(save.folder_checked(2));
    assert!(matches!(
        sango_common_data::legality::folder_violations(&save, &NoAssets)[..],
        [sango_common_data::legality::BuildViolation::FolderNotFull { .. }]
    ));
    let limits = sango_common_data::legality::folder_limits(&save, &NoAssets, 2);
    assert_eq!(limits.mega_limit, Some(7));
}

#[test]
fn folder_default_and_tags_saved_test() {
    let mut data = vec![0u8; DATA_SIZE];
    data[FOLDERS + FOLDER_DEFAULT] = NO_SLOT;
    data[FOLDERS + FOLDER_TAGS..FOLDERS + FOLDER_TAGS + 2].fill(NO_SLOT);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    save.set_folder_default(0, Some(4));
    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert_eq!(back.folder_default(0), Some(4), "a DEF change alone is written");

    let mut save = Save::new(&flash_with(&data)).unwrap();
    save.set_folder_tags(0, Some([1, 2]));
    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert_eq!(back.folder_tags(0), Some([1, 2]), "a tag change alone is written");

    // Bytes changed without a flag still go out.
    let mut save = Save::new(&flash_with(&data)).unwrap();
    save.data[FOLDERS + FOLDER_DEFAULT] = 7;
    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert_eq!(back.folder_default(0), Some(7));
}

#[test]
fn purpose_order_and_team_test() {
    let mut data = vec![0u8; DATA_SIZE];
    data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES].copy_from_slice(&[0, 1, 0xff, 0xff, 0xff, 0xff, 0xff]);
    put_u16(&mut data, TEAM_FLAG, 0x8000);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.purpose_order(), [0, 1], "0xff ends it; 0 is Mega Man");

    // Repeats and numbers past the profiles are dropped.
    save.set_purpose_order(&[2, 0, 2, 9, 1]);
    save.set_profile_purpose(2, 7);
    save.set_profile_purpose(1, 11);
    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert_eq!(back.purpose_order(), [2, 0, 1]);
    assert_eq!(back.data()[PURPOSE_ORDER + 3], 0xff);
    assert_eq!(back.profile_purpose(2), 7);
    assert_eq!(back.profile_purpose(1), 0, "past None is dropped");

    // A Brother counts on Mega Man's team, with its team bonus byte.
    save.set_profile_text(0, ProfileText::Team, "team");
    save.set_profile_text(2, ProfileText::Team, "team");
    save.set_profile_text(3, ProfileText::Team, "other");
    save.data[Save::profile(2) + PROFILE_TEAM_BONUS] = 1;
    save.data[Save::profile(3) + PROFILE_TEAM_BONUS] = 1;
    assert!(save.on_players_team(0));
    assert!(save.on_players_team(2));
    assert!(!save.on_players_team(3), "another team");
    save.data[Save::profile(2) + PROFILE_TEAM_BONUS] = 0;
    assert!(!save.on_players_team(2), "no team bonus byte");
}

#[test]
fn purpose_bonuses_stack_and_the_last_of_a_group_stays() {
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, TEAM_FLAG, 0x8000);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    save.set_profile_text(0, ProfileText::Team, "team");
    for p in 1..NUM_PROFILES {
        save.set_profile_text(p, ProfileText::Team, "team");
        save.data[Save::profile(p) + PROFILE_TEAM_BONUS] = 1;
    }
    // Mega Man Finalize, then Brothers Battle, Guard, Finalize x2, Paralyze, Sword.
    for (p, purpose) in [9, 0, 7, 9, 9, 8, 5].into_iter().enumerate() {
        save.set_profile_purpose(p, purpose);
    }
    save.set_purpose_order(&[0, 1, 2, 3, 4, 5, 6]);
    let b = save.purpose_bonuses();
    assert_eq!(b.finalize_turns, 7, "2 + 1 + 2 + 2");
    assert_eq!(b.access_lv, 3);
    assert_eq!(b.attack_stars, [3, 0, 0, 0, 0, 3, 0], "Normal and Sword");
    assert_eq!(b.charge_shot, Some(0x384b), "Paralyze's Plasma Spread, after Finalize's Cannon");
    assert_eq!(b.panel, Some(0x3852), "Paralyze's, after Guard's Holy Panel");
    assert_eq!(b.barrier, Some(0x384c), "Sword's Super Barrier, after Guard's Aura");

    // Moving Mega Man last makes his Cannon the Charge Shot; Brother 6
    // off the team gives nothing, so Guard's Aura stays.
    save.set_purpose_order(&[1, 2, 3, 4, 5, 6, 0]);
    save.set_profile_text(6, ProfileText::Team, "other");
    let b = save.purpose_bonuses();
    assert_eq!(b.charge_shot, Some(0x3847));
    assert_eq!(b.barrier, Some(0x384d));
    assert_eq!(b.attack_stars[5], 0);
}

#[test]
fn brother_slots_change_kind_keeping_the_profile() {
    let mut data = vec![0u8; DATA_SIZE];
    let profile = |p: usize| PROFILES + p * PROFILE_SIZE;
    let slot = |n: usize| BROTHER_SLOTS + (n - 1) * BROTHER_SLOT_SIZE;
    let flag = |data: &[u8], f: usize| u16_at(data, FLAGS + 2 * (f >> 4)) & 1 << (f & 15) != 0;
    data[profile(0) + PROFILE_VERSION] = 1;
    // A real Brother "A" in slot 1 with White Card 7, in the order.
    data[slot(1)] = SLOT_REAL_BROTHER;
    data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES].copy_from_slice(&[1, 0, 0xff, 0xff, 0xff, 0xff, 0xff]);
    put_u16(&mut data, profile(1), 0xff21);
    data[profile(1) + PROFILE_WHITE_CARD] = 7;
    data[profile(1) + PROFILE_TEAM_BONUS] = 1;
    data[profile(3) + PROFILE_TEAM_BONUS] = 1;
    // Server 1 in slot 2, with its flag.
    data[slot(2)] = SLOT_SERVER;
    data[slot(2) + SLOT_HOLDS] = 1;
    put_u16(&mut data, FLAGS + 2 * (0x17c0 >> 4), 1 << (0x17c0 & 15));
    // Opponent Noise record 3, owned: "AB", Crown, White Card 0x4f.
    let record = OPPONENT_NOISE + 3 * OPPONENT_NOISE_SIZE;
    put_u16(&mut data, record, 0xff21);
    put_u16(&mut data, record + 2, 0xff22);
    data[record + 0x16] = 9;
    data[record + 0x17] = 0x4f;
    data[OPPONENT_NOISE_OWNED + 3] = 1;
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.brother_slot(1), BrotherSlot::Brother);
    assert_eq!(save.brother_slot(2), BrotherSlot::Server(1));
    assert_eq!(save.opponent_noise(3).map(|o| (o.name, o.noise, o.white_card)), Some(("AB".into(), 9, 0x4f)));
    assert_eq!(save.opponent_noise(4), None, "not owned");

    // The Brother becomes an Opponent Noise slot: the profile stays
    // until a record is picked.
    save.set_brother_kind(1, BrotherSlot::OpponentNoise(0));
    assert_eq!(save.brother_kind(1), SLOT_OPPONENT_NOISE);
    assert_eq!(save.profile_noise(1), 1, "no Noise becomes Libra");
    assert_eq!(save.profile_text(1, ProfileText::Name), "A");
    assert_eq!(save.profile_white_card(1), 7);
    assert!(!save.profile_team_bonus(1), "an Opponent Noise is in no team");
    // Emptied, a Brother leaves the team too; a Brother again, it is back.
    save.set_brother_kind(1, BrotherSlot::Brother);
    assert!(save.profile_team_bonus(1));
    save.set_brother_kind(1, BrotherSlot::Empty);
    assert!(!save.profile_team_bonus(1), "an empty slot is in no team");
    save.set_brother_kind(1, BrotherSlot::OpponentNoise(0));
    assert_eq!(u16_at(&save.data, BROTHER_CARDS), 0x500);
    save.set_brother_opponent_noise(1, 4);
    assert_eq!(save.profile_text(1, ProfileText::Name), "A", "record 4 isn't owned");
    save.set_brother_opponent_noise(1, 3);
    assert_eq!(save.brother_slot(1), BrotherSlot::OpponentNoise(3));
    assert_eq!(u16_at(&save.data, slot(1) + SLOT_HOLDS), 0x1011);
    assert_eq!(save.profile_text(1, ProfileText::Name), "AB");
    assert_eq!((save.profile_noise(1), save.profile_white_card(1)), (9, 0x4f));
    assert_eq!(save.profile_version(1), Version::RedJoker, "Mega Man's");
    assert_eq!(save.purpose_order(), vec![1, 0], "left as it was");

    // A new server slot takes the first free server; a server moves
    // its flag.
    save.set_brother_kind(3, BrotherSlot::Server(0));
    assert_eq!(save.brother_slot(3), BrotherSlot::Server(2));
    assert!(!save.profile_team_bonus(3), "a server is in no team");
    assert!(flag(&save.data, 0x17c0 + 1));
    save.set_brother_server(3, 40);
    assert!(!flag(&save.data, 0x17c0 + 1) && flag(&save.data, 0x17c0 + 39));
    save.set_brother_server(3, 57);
    assert_eq!(save.brother_slot(3), BrotherSlot::Server(40), "out of range");

    // Server slot 2 becomes a Brother: its flag goes, the profile is
    // marked and joins the order. Slot 3 empties.
    save.set_brother_kind(2, BrotherSlot::Brother);
    assert!(!flag(&save.data, 0x17c0));
    assert_eq!(save.data[profile(2) + PROFILE_BROTHER_MARK], 1);
    assert!(save.profile_team_bonus(2), "a Brother is in a team");
    assert_eq!(save.purpose_order(), vec![1, 0, 2]);
    save.set_brother_kind(3, BrotherSlot::Empty);
    assert_eq!(save.brother_slot(3), BrotherSlot::Empty);
    assert!(!flag(&save.data, 0x17c0 + 39));
    assert_eq!(save.data[BROTHER_CARDS + 8 + 2], 0);

    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert_eq!(back.brother_slot(1), BrotherSlot::OpponentNoise(3));
    assert_eq!(back.brother_slot(2), BrotherSlot::Brother);
}

#[test]
fn brothers_copy_and_paste() {
    let mut data = vec![0u8; DATA_SIZE];
    let profile = |p: usize| PROFILES + p * PROFILE_SIZE;
    let slot = |n: usize| BROTHER_SLOTS + (n - 1) * BROTHER_SLOT_SIZE;
    // Brother "A" in slot 1, in a team; slots 2-4 servers 1-3.
    data[slot(1)] = SLOT_REAL_BROTHER;
    put_u16(&mut data, profile(1), 0xff21);
    data[profile(1) + PROFILE_TEAM_BONUS] = 1;
    for (n, server) in [(2, 1), (3, 2), (4, 3)] {
        data[slot(n)] = SLOT_SERVER;
        data[slot(n) + SLOT_HOLDS] = server;
    }
    for p in 0..NUM_PROFILES {
        data[profile(p) + PROFILE_PLAYER_ID] = p as u8 + 0x10;
    }
    let mut save = Save::new(&flash_with(&data)).unwrap();

    // The Brother into empty slot 5: kind, profile and team byte, but
    // slot 5's own player ID.
    save.data[profile(1) + PROFILE_PURPOSE] = 3;
    save.data[profile(1) + PROFILE_WHITE_CARD] = 7;
    save.data[profile(1) + PROFILE_FOLDER] = 0x55;
    save.data[profile(1) + PROFILE_BOSS_TIMES] = 0x66;
    save.data[profile(5) + PROFILE_PURPOSE] = 4;
    let copy = save.copy_brother(1);
    assert!(save.paste_brother(5, &copy));
    // Purpose, White Card, folder and boss times stay slot 5's own.
    assert_eq!(save.data[profile(5) + PROFILE_PURPOSE], 4);
    assert_eq!(save.data[profile(5) + PROFILE_WHITE_CARD], 0);
    assert_eq!(save.data[profile(5) + PROFILE_FOLDER], 0);
    assert_eq!(save.data[profile(5) + PROFILE_BOSS_TIMES], 0);
    assert_eq!(save.brother_slot(5), BrotherSlot::Brother);
    assert_eq!(save.profile_text(5, ProfileText::Name), "A");
    assert!(save.profile_team_bonus(5));
    assert_eq!(save.data[profile(5) + PROFILE_PLAYER_ID], 0x15);

    // A 4th server can't go in; a server slot can take one, the first
    // free server since slot 2's is taken.
    let server = save.copy_brother(2);
    assert!(!save.can_paste_brother(6, &server));
    assert!(!save.paste_brother(6, &server));
    assert_eq!(save.brother_slot(6), BrotherSlot::Empty);
    assert!(save.paste_brother(4, &server));
    assert_eq!(save.brother_slot(4), BrotherSlot::Server(3), "server 1 is slot 2's");

    // Mega Man pastes as a Brother on his team.
    let me = save.copy_brother(0);
    assert!(save.paste_brother(6, &me));
    assert_eq!(save.brother_slot(6), BrotherSlot::Brother);
    assert!(save.profile_team_bonus(6));
    assert_eq!(save.data[profile(6) + PROFILE_PLAYER_ID], 0x16);

    // A Brother over Mega Man: its name, but his own player ID,
    // version and team byte.
    save.data[profile(0) + PROFILE_VERSION] = 1;
    assert!(save.paste_brother(0, &copy));
    assert_eq!(save.profile_text(0, ProfileText::Name), "A");
    assert_eq!(save.data[profile(0) + PROFILE_PLAYER_ID], 0x10);
    assert_eq!(save.profile_version(0), Version::RedJoker);
    assert_eq!(save.data[profile(0) + PROFILE_TEAM_BONUS], 0);
}

#[test]
fn brother_card_switch() {
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, BROTHER_CARDS + 4, 0x501);
    data[BROTHER_CARDS + 4 + 2] = 1;
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert!(!save.has_brother_card(1) && save.has_brother_card(2));
    save.set_brother_card_on(2, false);
    assert!(!save.brother_card_on(2));
    assert_eq!(save.data[BROTHER_CARDS + 6], 0);
    save.set_brother_card_on(1, true);
    assert!(!save.brother_card_on(1), "an empty slot has no card to turn on");
}

#[test]
fn player_white_card_switch_keeps_the_set() {
    let mut data = vec![0u8; DATA_SIZE];
    data[Save::profile(0) + PROFILE_WHITE_CARD] = 0x3a;
    data[0xc94] = 1;
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert!(save.player_white_card_on());
    save.set_player_white_card_on(false);
    assert_eq!((save.data[0xc94], save.profile_white_card(0)), (0, 0x3a));
    save.set_player_white_card_on(true);
    assert_eq!(save.data[0xc94], 1);
}

#[test]
fn sub_cards_and_opponent_noise_records_edit() {
    let mut data = vec![0u8; DATA_SIZE];
    data[SUB_CARD_LIST + 3] = 2;
    data[SUB_CARD_LIST_CLEAN] = SUB_CARD_LIST_CLEAN_VALUE;
    put_u32(&mut data, SUB_CARD_LIST_TOTAL, 5);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert!(save.check_clean(SaveCheck::SubCardList));
    save.set_sub_card_count(3, 7);
    save.set_sub_card_count(0, 200);
    assert_eq!((save.sub_card_count(3), save.sub_card_count(0)), (7, 99));
    assert_eq!(u32_at(&save.data, SUB_CARD_LIST_TOTAL), 5 + 5 + 99);
    assert!(save.check_clean(SaveCheck::SubCardList), "still clean");

    save.set_opponent_noise_owned(2, true);
    save.set_opponent_noise_name(2, "ABCDEFGHIJKL");
    save.set_opponent_noise_form(2, 4);
    save.set_opponent_noise_form(2, 11);
    save.set_opponent_noise_white_card(2, 0x3a);
    let back = Save::new(&save.to_sram_dump()).unwrap();
    let record = back.opponent_noise(2).unwrap();
    assert_eq!((record.name.as_str(), record.noise, record.white_card), ("ABCDEFGHIJ", 4, 0x3a));
    assert_eq!(u16_at(&back.data, OPPONENT_NOISE + 2 * OPPONENT_NOISE_SIZE + 20), 0, "ends in a 0");
    let mut back = back;
    back.set_opponent_noise_owned(2, false);
    assert!(back.opponent_noise(2).is_none() && back.opponent_noise_record(2).is_some());
}

#[test]
fn computed_link_power_adds_brothers_team_npcs_and_battles() {
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, LINK_POWER, 1900);
    let profile = |p: usize| PROFILES + p * PROFILE_SIZE;
    // Two real Brothers giving 100 and 200 (counted as 130); a server.
    data[BROTHER_SLOTS] = SLOT_REAL_BROTHER;
    data[BROTHER_SLOTS + BROTHER_SLOT_SIZE] = SLOT_REAL_BROTHER;
    data[BROTHER_SLOTS + 2 * BROTHER_SLOT_SIZE] = SLOT_SERVER;
    put_u16(&mut data, profile(1) + 0x62, 100);
    put_u16(&mut data, profile(2) + 0x62, 200);
    put_u16(&mut data, profile(3) + 0x62, 130);
    // Brother 1 on Mega Man's team: one Brother, 50.
    put_u16(&mut data, TEAM_FLAG, 0x8000);
    for p in [0, 1] {
        put_u16(&mut data, profile(p) + 0x1a, 0x0021);
    }
    data[profile(1) + PROFILE_TEAM_BONUS] = 1;
    // Luna with her quest done (100), Bud without (60), Woody (40).
    put_u32(&mut data, NPC_BROTHERS, 3);
    put_u32(&mut data, NPC_BROTHERS + 4, 4);
    put_u32(&mut data, NPC_BROTHERS + 8, 17);
    let at = FLAGS + 2 * (0x1615 >> 4);
    put_u16(&mut data, at, 1 << (0x1615 & 15));
    // Brother battles, counted as 120.
    data[BROTHER_BATTLE_LINK_POWER] = 200;
    let save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.computed_link_power(), 100 + 130 + 50 + 100 + 60 + 40 + 120);
}

/// NPC Brothers go in the first empty place and come out without
/// moving the others; quests and battles count; the stored total
/// follows every change.
#[test]
fn npc_brother_edits_follow_the_game_and_store_link_power() {
    let mut data = vec![0u8; DATA_SIZE];
    put_u32(&mut data, NPC_BROTHERS, 3);
    put_u32(&mut data, NPC_BROTHERS + 8, 17);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    save.set_npc_brother(4, true);
    save.set_npc_brother(4, true);
    assert_eq!(&save.npc_brothers()[..4], &[3, 4, 17, 0]);
    save.set_npc_brother(3, false);
    assert_eq!(&save.npc_brothers()[..4], &[0, 4, 17, 0]);
    assert_eq!(save.link_power(), 60 + 40);
    save.set_help_quest_done(0x1627, true);
    assert!(save.help_quest_done(0x1627));
    save.set_help_quest_done(0x10, true);
    assert!(!save.flag(0x10), "only the help quest flags");
    save.set_brother_battle_link_power(250);
    assert_eq!(save.brother_battle_link_power(), 120);
    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert_eq!(back.link_power(), 100 + 40 + 120);
    assert_eq!(back.link_power_parts(), LinkPowerParts { brothers: 0, team: 0, npcs: 140, battles: 120 });
}

#[test]
fn equipping_abilities_lists_them_owned_with_their_check_bytes() {
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, LINK_POWER, 1900);
    // Owned once already, with a valid check byte.
    data[ABILITY_LIST_ENTRIES + 2 * 0x67] = 1;
    data[ABILITY_LIST_ENTRIES + 2 * 0x67 + 1] = test_keys().abilities[0x67] ^ 1;
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.link_power(), 1900);

    // UndrShrt level 3, and HP+50 twice.
    save.set_equipped_abilities(&[0x38c6, 0x3867, 0x3867]);
    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert_eq!(&back.equipped_abilities()[..4], &[0x38c6, 0x3867, 0x3867, 0]);
    assert_eq!(back.ability_count(0x38c6), 1);
    assert_eq!(back.ability_count(0x3867), 2, "as many as are equipped");
    for (id, count) in [(0x38c6u16, 1u8), (0x3867, 2)] {
        let i = (id - FIRST_ABILITY) as usize;
        assert_eq!(back.data()[ABILITY_LIST_ENTRIES + 2 * i + 1], test_keys().abilities[i] ^ count);
    }

    // Unequipping leaves them owned.
    save.set_equipped_abilities(&[]);
    assert_eq!(save.equipped_abilities(), [0; NUM_ABILITY_SLOTS]);
    assert_eq!(save.ability_count(0x3867), 2);
}

#[test]
fn rejects_other_dumps() {
    let mut dump = vec![0u8; SIZE];
    dump[0] = b'x';
    assert!(Save::new(&dump).is_err());
    assert!(Save::new(&vec![0u8; SIZE + 1]).is_err());
}

/// Giving a distribution card stores the owner key for this save's
/// player ID and the flag, as the game's distribution screen does.
#[test]
fn giving_a_distribution_card_stores_its_owner_key() {
    let mut data = vec![0u8; DATA_SIZE];
    data[PLAYER_ID..PLAYER_ID + PLAYER_ID_SIZE].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0xff]);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert_eq!(save.owner_key_valid(0x0ce), Some(false));
    assert_eq!(save.owner_key_valid(0x001), None);
    save.set_card_count(0x0ce, 1);
    assert_eq!(save.owner_key_valid(0x0ce), Some(true));
    assert_eq!(save.owner_key_valid(0x0cf), Some(false));
    // Sum 0x141: !0x141 + 0xcc2c = 0xcaea.
    assert_eq!(u32_at(save.data(), OWNER_KEYS), 0xcaea);
    assert_eq!(u16_at(save.data(), FLAGS + 0x66) & 1 << 9, 1 << 9, "flag 0x339");
    save.set_card_count(0x0cf, 2);
    assert_eq!(u32_at(save.data(), OWNER_KEYS + 4), (!0x141u16).wrapping_add(0xb801) as u32);
}

/// A 512 KB dump whose upper half is erased (what some emulators
/// write) is this flash, and an edit keeps its length.
#[test]
fn takes_a_longer_dump_with_its_rest_erased() {
    use save::Save as _;
    let mut dump = flash_with(&vec![0u8; DATA_SIZE]);
    dump.resize(2 * SIZE, 0xff);
    let mut save = Save::new(&dump).unwrap();
    save.set_zenny(1234);
    let out = save.to_sram_dump();
    assert_eq!(out.len(), 2 * SIZE);
    assert_eq!(Save::new(&out).unwrap().zenny(), 1234);
    dump[SIZE + 7] = 0;
    assert!(Save::new(&dump).is_err());
}

#[test]
fn lz77_round_trips() {
    let mut data = Vec::new();
    for i in 0..5000u32 {
        data.extend_from_slice(&(i % 37).to_le_bytes());
        data.push((i * 7 % 251) as u8);
    }
    let packed = lz77(&data);
    assert!(packed.len() < data.len());
    assert_eq!(sango_common_data::rom::unlz77(&mut &packed[..]).unwrap(), data);
}

/// A blank flash with one file region holding `data`, written the way
/// the game writes it.
fn flash_with(data: &[u8]) -> Vec<u8> {
    let mut flash = vec![0xffu8; SIZE];
    for (start, length, stride, first) in [(0x0, 0xef00, 0x7700, 0x100), (0xf500, 0xef00, 0x7700, 0xf600)] {
        let header = &mut flash[start..start + HEADER_SIZE];
        header.fill(0);
        header[..TAG_RED_JOKER.len()].copy_from_slice(TAG_RED_JOKER);
        put_u32(header, 0x10, start as u32);
        put_u32(header, 0x14, length);
        put_u32(header, 0x18, 2);
        put_u32(header, 0x1c, stride);
        put_u32(header, 0x20, first);
        let check = crc32fast::hash(&header[..0x2c]);
        put_u32(header, 0x28, check);
        let region = Region::read(&flash, start).unwrap();
        write_bank(&mut flash, &region, data, true);
    }
    flash
}

#[test]
fn an_edit_goes_to_the_other_bank_and_reads_back() {
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    put_u16(&mut data, CARD_LIST_CLEAN, CARD_LIST_CLEAN_VALUE);
    let flash = flash_with(&data);
    let mut save = Save::new(&flash).unwrap();
    assert_eq!(save.to_sram_dump(), flash, "an untouched save goes back as it came");

    save.set_zenny(123456);
    save.set_card_count(1, 3);
    save.set_folder_card(2, 29, 0x1ab);
    let out = save.to_sram_dump();
    let region = Region::read(&out, 0).unwrap();
    let (offset, bank) = current_bank(&out, &region).unwrap();
    assert_eq!(offset, region.bank(1), "written to the bank after the current one");
    assert_eq!(bank.counter, 2, "one past the first write's 1");

    let back = Save::new(&out).unwrap();
    assert_eq!(back.zenny(), 123456);
    assert_eq!(back.card_count(1), 3);
    assert!(back.card_count_valid(1));
    assert_eq!(u16_at(&back.data, CARD_LIST_ENTRIES + 4 + 2), 0xffff, "first got: takes the order counter");
    assert_eq!(u16_at(&back.data, CARD_LIST), 0xfffe);
    assert_eq!(back.folder_card(2, 29), 0x1ab);
}

#[test]
fn box_counts_leave_out_the_folders() {
    use sango_common_data::save::ChipsView as _;
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    save.set_card_count(1, 3);
    save.set_card_count(2, 1);
    save.set_folder_card(0, 0, 1);
    save.set_folder_card(3, 29, 1);
    save.set_folder_card(1, 0, 2);
    save.set_folder_card(1, 1, 2);
    // A Brother's folder isn't the player's: its copies stay in the box.
    save.set_folder_card(FIRST_BROTHER_FOLDER, 0, 1);
    let counts = ChipsView { save: &save, archives: &[] }.box_counts();
    assert_eq!(counts[1], 1);
    assert_eq!(counts[2], 0, "never below none");
}

#[test]
fn arranging_the_box_lists_it_in_the_order_given() {
    use sango_common_data::save::ChipsViewMut as _;
    let mut data = vec![0u8; DATA_SIZE];
    put_u16(&mut data, CARD_LIST, 0xffff);
    let mut save = Save::new(&flash_with(&data)).unwrap();
    for card in [1, 2, 3, 4] {
        save.set_card_count(card, 2);
    }
    save.set_card_count(5, 1);
    save.set_folder_card(0, 0, 5);
    ChipsView { save: &mut save, archives: &[] }.arrange_box(&[4, 1, 5, 3, 2]);

    let order = |save: &Save, card: usize| u16_at(&save.data, CARD_LIST_ENTRIES + card * 4 + 2);
    let mut box_cards = vec![1, 2, 3, 4];
    box_cards.sort_by_key(|&card| order(&save, card));
    assert_eq!(box_cards, [4, 1, 3, 2]);
    // The folder's card sits past the box, and a new card goes first.
    assert_eq!(order(&save, 5), 0xffff);
    assert_eq!(order(&save, 2), 0xfffe);
    assert_eq!(u16_at(&save.data, CARD_LIST), order(&save, 4) - 1);
    assert_eq!(save.card_count(5), 1, "counts stay");
    assert!(save.card_count_valid(4));
}
/// Picking DATA02 shows its data, keeps the dump on disk as it was,
/// and boots a session with DATA02's data and small block in
/// DATA01's place.
#[test]
#[ignore = "needs SF3_SAVE_DIR"]
fn picked_file_boots_as_data01() {
    let dir = std::env::var("SF3_SAVE_DIR").unwrap();
    for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        if path.extension().is_none_or(|e| e != "sav") {
            continue;
        }
        let dump = std::fs::read(&path).unwrap();
        let first = Save::new(&dump).unwrap();
        let second = Save::open(&dump, 1).unwrap();
        assert_eq!(first.files(), vec![true, true]);
        let mut save = first.clone();
        assert!(save.select_file(1));
        assert_eq!(save.selected_file(), 1);
        assert_eq!(save.data, second.data);
        assert_eq!(save.to_sram_dump(), dump, "disk image unchanged");
        assert_eq!(first.session_sram_dump(), dump, "DATA01 boots as is");
        let booted = Save::new(&save.session_sram_dump()).unwrap();
        assert_eq!(booted.data, second.data);
        assert_eq!(booted.small, second.small);
        assert_eq!(Save::open(&save.session_sram_dump(), 1).unwrap().data, second.data);
    }
}

/// Erasing a file leaves the other one opening, and a dump whose
/// DATA01 was erased boots its DATA02 in DATA01's place, region
/// headers and all. `SF3_OUT` gets the erased dumps and that image.
#[test]
#[ignore = "needs SF3_SAVE_DIR"]
fn erased_file() {
    let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
    let dump = std::fs::read(dir.join("rj_us_libra.sav")).unwrap();
    let save = Save::new(&dump).unwrap();
    let second = Save::open(&dump, 1).unwrap();
    let no_first = save.erase_file(0).unwrap();
    let no_second = save.erase_file(1).unwrap();
    assert_eq!(no_first[..0x100], dump[..0x100], "header kept");
    assert_eq!(no_first[0x100..0xef00], vec![0xff; 0xee00][..]);
    assert_eq!(no_first[0xef00..0xf000], dump[0xef00..0xf000], "small header kept");
    assert_eq!(no_first[0xf000..0xf500], vec![0xff; 0x500][..]);
    assert_eq!(no_first[0xf500..], dump[0xf500..]);
    assert_eq!(no_second[..0xf500], dump[..0xf500]);

    let only_second = Save::new(&no_first).unwrap();
    assert_eq!(only_second.files(), vec![false, true]);
    assert_eq!(only_second.selected_file(), 1);
    assert_eq!(only_second.data, second.data);
    let none = Save::new(&only_second.erase_file(1).unwrap()).unwrap();
    assert_eq!(none.files(), vec![false, false], "the last file goes too");
    assert_eq!(none.version(), Version::RedJoker, "the tag stays");
    assert_eq!(none.erase_file(0), None);
    assert!(!only_second.clone().select_file(0));
    assert_eq!(Save::new(&no_second).unwrap().files(), vec![true, false]);

    let image = only_second.session_sram_dump();
    let booted = Save::open(&image, 0).unwrap();
    assert_eq!(booted.data, second.data);
    assert_eq!(booted.small, second.small);
    assert_eq!(only_second.to_sram_dump(), no_first, "disk image unchanged");

    if let Ok(out) = std::env::var("SF3_OUT") {
        let out = std::path::PathBuf::from(out);
        std::fs::write(out.join("no_data01.sav"), &no_first).unwrap();
        std::fs::write(out.join("no_data02.sav"), &no_second).unwrap();
        std::fs::write(out.join("no_data01_session.sav"), &image).unwrap();
        let mut picked = save.clone();
        picked.select_file(1);
        std::fs::write(out.join("pick02_session.sav"), picked.session_sram_dump()).unwrap();
    }
}

/// Copying a file over the other one, over an erased one, and into
/// another dump of the same version; never across versions.
#[test]
#[ignore = "needs SF3_SAVE_DIR"]
fn copied_file() {
    let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    let (libra, gemini, ba) = (read("rj_us_libra.sav"), read("rj_us_gemini.sav"), read("ba_us_ophiuca.sav"));
    let libra_save = Save::new(&libra).unwrap();
    let first = Save::open(&libra, 0).unwrap();

    // DATA01 over DATA02 of the same dump: DATA01 stays as it was.
    let out = libra_save.copy_file_into(0, &libra_save, 1).unwrap();
    assert_eq!(out[..0xf500], libra[..0xf500]);
    assert_eq!(Save::open(&out, 1).unwrap().data, first.data);
    assert_eq!(Save::open(&out, 1).unwrap().small, first.small);

    // Into an erased DATA02 of another dump.
    let gemini_erased = Save::new(&erase_file(&gemini, 1)).unwrap();
    let out = libra_save.copy_file_into(0, &gemini_erased, 1).unwrap();
    let back = Save::new(&out).unwrap();
    assert_eq!(back.files(), vec![true, true]);
    assert_eq!(Save::open(&out, 1).unwrap().data, first.data);
    assert_eq!(out[..0xf500], gemini[..0xf500]);

    // Into an erased DATA01.
    let gemini_no_first = Save::new(&erase_file(&gemini, 0)).unwrap();
    let out = libra_save.copy_file_into(0, &gemini_no_first, 0).unwrap();
    assert_eq!(Save::open(&out, 0).unwrap().data, first.data);

    // Red Joker into Black Ace: no.
    let ba_save = Save::new(&ba).unwrap();
    assert!(!libra_save.can_copy_into(&ba_save));
    assert_eq!(libra_save.copy_file_into(0, &ba_save, 0), None);

    if let Ok(out_dir) = std::env::var("SF3_OUT") {
        std::fs::write(std::path::PathBuf::from(out_dir).join("copy_into_no_data01.sav"), &out).unwrap();
    }
}

/// A Red Joker dump made Black Ace's and back: Gigas, folders, flags
/// and version follow, and converting back gives the same data.
#[test]
#[ignore = "needs SF3_SAVE_DIR"]
fn converted_version() {
    // The game's keys with `SF3_ROM`, else none: then each Giga's key
    // comes from its own entry, and only a valid entry stays valid.
    rom::set_test_keys(rom::test_cart_keys());
    let dir = std::path::PathBuf::from(std::env::var("SF3_SAVE_DIR").unwrap());
    let dump = std::fs::read(dir.join("rj_us_libra.sav")).unwrap();
    let before = Save::new(&dump).unwrap();
    assert_eq!(convert_version(&dump, Version::RedJoker, false), None);
    let ba = convert_version(&dump, Version::BlackAce, false).unwrap();
    let after = Save::new(&ba).unwrap();
    assert_eq!(after.version(), Version::BlackAce);
    assert_eq!(after.profile_version(0), Version::BlackAce);
    assert_eq!(Save::open(&ba, 1).unwrap().version(), Version::BlackAce);
    for (b, r) in VERSION_GIGAS {
        assert_eq!(after.card_count(b as usize), before.card_count(r as usize));
        assert_eq!(after.card_count(r as usize), before.card_count(b as usize));
        assert!(after.card_count_valid(b as usize) && after.card_count_valid(r as usize));
        assert_eq!(after.flag(0xa80 + b as usize), before.flag(0xa80 + r as usize));
    }
    for folder in 0..NUM_FOLDERS {
        for slot in 0..FOLDER_SIZE {
            let card = before.folder_card(folder, slot);
            let want = VERSION_GIGAS
                .iter()
                .find_map(|&(b, r)| (card == r).then_some(b).or((card == b).then_some(r)))
                .unwrap_or(card);
            assert_eq!(after.folder_card(folder, slot), want);
        }
    }
    assert_eq!(after.flag(0x18c5), before.flag(0x18c6));
    // Back and forth again gives the same file (the first pass also
    // redid the swapped entries' check bytes, so compare from there).
    let rj = convert_version(&ba, Version::RedJoker, false).unwrap();
    let ba_again = Save::new(&convert_version(&rj, Version::BlackAce, false).unwrap()).unwrap();
    assert_eq!(ba_again.data, after.data, "and back again");
    if let Ok(out) = std::env::var("SF3_OUT") {
        std::fs::write(std::path::PathBuf::from(&out).join("libra_as_ba.sav"), &ba).unwrap();
        let ophiuca = std::fs::read(dir.join("ba_us_ophiuca.sav")).unwrap();
        let as_rj = convert_version(&ophiuca, Version::RedJoker, false).unwrap();
        assert_eq!(Save::new(&as_rj).unwrap().version(), Version::RedJoker);
        std::fs::write(std::path::PathBuf::from(out).join("ophiuca_as_rj.sav"), &as_rj).unwrap();
    }
}

/// With no cart read, a count change keeps each entry as valid as it
/// was, and a version change keeps the swapped Gigas valid.
#[test]
fn without_keys_entries_stay_as_valid_as_they_were() {
    let keys = rom::test_check_keys();
    let mut data = vec![0u8; DATA_SIZE];
    for card in 0..NUM_LISTED_CARDS {
        data[CARD_LIST_ENTRIES + card * 4 + 1] = keys.cards[card];
    }
    for i in 0..NUM_LISTED_ABILITIES {
        data[ABILITY_LIST_ENTRIES + 2 * i + 1] = keys.abilities[i];
    }
    // One bad entry, which must stay bad.
    data[CARD_LIST_ENTRIES + 7 * 4 + 1] ^= 0x40;
    let mut save = Save::new(&flash_with(&data)).unwrap();
    rom::set_test_keys(None);
    save.set_card_count(5, 12);
    save.set_card_count(7, 3);
    save.set_ability_count(FIRST_ABILITY + 2, 4);
    save.convert_version(match save.version() {
        Version::RedJoker => Version::BlackAce,
        Version::BlackAce => Version::RedJoker,
    }, false);
    rom::set_test_keys(Some(keys));
    assert_eq!(save.card_count(5), 12);
    assert!(save.card_count_valid(5));
    assert!(!save.card_count_valid(7), "a bad entry stays bad");
    let at = ABILITY_LIST_ENTRIES + 2 * 2;
    assert_eq!(save.data()[at + 1], keys.abilities[2] ^ 4);
    for (b, r) in VERSION_GIGAS {
        assert!(save.card_count_valid(b as usize) && save.card_count_valid(r as usize));
    }
}

/// Under a package that lets either version's Gigas be used, the
/// conversion leaves them where they are: only the version changes.
#[test]
fn kept_gigas_stay_where_they_are() {
    let keys = rom::test_check_keys();
    let mut data = vec![0u8; DATA_SIZE];
    for card in 0..NUM_LISTED_CARDS {
        data[CARD_LIST_ENTRIES + card * 4 + 1] = keys.cards[card];
    }
    let mut save = Save::new(&flash_with(&data)).unwrap();
    rom::set_test_keys(Some(keys));
    let (b, r) = (VERSION_GIGAS[0].0 as usize, VERSION_GIGAS[0].1 as usize);
    save.set_card_count(b, 1);
    let at = Save::folder_card_at(0, 0);
    put_u16(&mut save.data, at, b as u16);
    let to = match save.version() {
        Version::RedJoker => Version::BlackAce,
        Version::BlackAce => Version::RedJoker,
    };
    let mut swapped = save.clone();
    swapped.convert_version(to, false);
    assert_eq!(swapped.folder_card(0, 0), r as u16, "swapped without the package");
    save.convert_version(to, true);
    assert_eq!(save.version(), to);
    assert_eq!(save.profile_version(0), to);
    assert_eq!(save.folder_card(0, 0), b as u16);
    assert_eq!((save.card_count(b), save.card_count(r)), (1, 0));
}

/// The game takes Rogue Noise away from a Mega Man whose own profile has
/// the Brother mark: picking Rogue and saving with it both clear it, any
/// other form keeps it, and a Brother's profile keeps his.
#[test]
fn rogue_noise_clears_mega_mans_own_brother_mark() {
    use sango_common_data::save::Save as _;
    let mut data = vec![0u8; DATA_SIZE];
    for profile in 0..=1 {
        put_u16(&mut data, Save::profile(profile) + PROFILE_BROTHER_MARK, 1);
    }
    let mut save = Save::new(&flash_with(&data)).unwrap();
    let flash = save.to_sram_dump();

    // Another form: neither picking it nor saving touches the mark.
    save.rebuild_checksum();
    assert_eq!(save.to_sram_dump(), flash, "nothing to repair: goes back as it came");
    save.set_profile_noise(0, GEMINI_NOISE);
    save.rebuild_checksum();
    assert!(save.player_brother_mark());

    save.set_profile_noise(1, NOISE_ROGUE);
    assert!(save.player_brother_mark(), "a Brother's form isn't Mega Man's");
    save.set_profile_noise(0, NOISE_ROGUE);
    assert!(!save.player_brother_mark(), "cleared by the pick");
    assert_eq!(save.data()[Save::profile(1) + PROFILE_BROTHER_MARK], 1);

    // A save that already holds both, as read: repaired by Save alone.
    data[Save::profile(0) + PROFILE_NOISE] = NOISE_ROGUE;
    let mut save = Save::new(&flash_with(&data)).unwrap();
    assert!(save.player_brother_mark());
    save.rebuild_checksum();
    let back = Save::new(&save.to_sram_dump()).unwrap();
    assert!(!back.player_brother_mark());
    assert_eq!(back.profile_noise(0), NOISE_ROGUE);
}
