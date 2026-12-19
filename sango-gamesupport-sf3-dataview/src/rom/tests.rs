use super::*;
use sango_gamesupport_common_dataview::rom::Assets as _;

/// The Purposes every cart carries: `gPurposeTable` is the same in
/// all four (the save's own copy is its fallback).
fn check_purposes(assets: &Assets) -> Vec<String> {
    let table: [&[u16]; NUM_PURPOSES] = [
        &[0x3887, 0x3848],
        &[0x3888, 0x3849],
        &[0x3889, 0x384f],
        &[0x388a, 0x3850],
        &[0x388b, 0x384e],
        &[0x388c, 0x384c],
        &[0x388d, 0x384a],
        &[0x3884, 0x3851, 0x384d],
        &[0x384b, 0x3852],
        &[0x3885, 0x3886, 0x3847],
    ];
    for (i, abilities) in table.iter().enumerate() {
        assert_eq!(assets.purpose(i).unwrap().abilities, *abilities, "Purpose {i}");
    }
    (0..NUM_PURPOSES).map(|i| assets.purpose(i).unwrap().name.clone()).collect()
}

/// Against a real Black Ace US cart in `SF3_ROM_BA_US`.
#[test]
#[ignore = "needs SF3_ROM_BA_US"]
fn real_cart_ba_us() {
    let assets = Assets::new(&CRBE_00, std::fs::read(std::env::var("SF3_ROM_BA_US").unwrap()).unwrap());
    let card = |id| assets.chip(id).unwrap();
    assert_eq!(card(0x001).name().as_deref(), Some("Cannon"));
    assert_eq!(card(0x001).attack_power(), 40);
    assert_eq!(card(0x089).name().as_deref(), Some("Invisible"));
    // Black Ace's own cards go in its folders; Red Joker's don't.
    assert!(assets.chip_is_legal(0x0c4));
    let legal = (0..assets.num_chips()).filter(|&id| assets.chip_is_legal(id)).count();
    let joker_only = (0..assets.num_chips())
        .filter(|&id| assets.raw(id).is_some_and(|c| c[1] == 1))
        .collect::<Vec<_>>();
    assert!(joker_only.iter().all(|&id| !assets.chip_is_legal(id)));
    eprintln!("{legal} cards a Black Ace folder can hold; Red Joker only: {joker_only:x?}");
    assert_eq!(card(0x0ce).library_sort_order(), Some(397));
    assert_eq!(assets.num_white_card_sets(), 97);
    assert_eq!(assets.abilities().len(), NUM_ABILITIES);
    assert_eq!(assets.ability(0x3892).unwrap().name, "UndrShrt");
    assert_eq!(assets.noise_cards().len(), NUM_NOISE_CARDS);
    assert!(!assets.noise_card(0x43).unwrap().name.is_empty());
    assert_eq!(assets.mega_weapon(0x1812).unwrap().name, "WhiteFang");
    for form in 0..NUM_NOISE_FORMS {
        assert_eq!(assets.noise_art(form).unwrap().portrait.dimensions(), (40, 48));
    }
    assert!(assets.element_icon(3).is_some());
    assert_eq!(check_purposes(&assets)[7], "UltmteGuardMstr");
}

/// Every cart's code gives the game's Purpose limits, and a cap
/// changed in the code is read back.
#[test]
#[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
fn purpose_limits_read() {
    for var in ["SF3_ROM", "SF3_ROM_BA_US", "SF3_ROM_RJ_JP", "SF3_ROM_BA_JP"] {
        let rom = std::fs::read(std::env::var(var).unwrap()).unwrap();
        let mut code = Arm9 { rom: &rom }.code().to_vec();
        assert_eq!(purpose_limits(&code), PurposeLimits::default(), "{var}");
        // Access Lv's `cmp r0, #7 ; bls ; movs r0, #7`, made 10.
        let at = code.windows(6).position(|w| w == [0x07, 0x28, 0x01, 0xd9, 0x07, 0x20]).unwrap();
        code[at] = 10;
        code[at + 4] = 10;
        assert_eq!(purpose_limits(&code).access_cap, 10, "{var}");
    }
}

/// The save picker's card table ([`picker_cards`]) reads in every
/// cart, with the cards' whole pictures.
#[test]
#[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
fn save_picker_cards_read() {
    for var in ["SF3_ROM", "SF3_ROM_BA_US", "SF3_ROM_RJ_JP", "SF3_ROM_BA_JP"] {
        let rom = std::fs::read(std::env::var(var).unwrap()).unwrap();
        let cards = picker_cards(&rom).unwrap();
        let with_art = cards.cards.iter().flatten().count();
        assert_eq!(cards.cards[1].as_ref().unwrap().1.dimensions(), CARD_PICTURE_SIZE);
        assert!(cards.white_cards.len() > 1);
        assert_eq!(cards.archives.len(), NUM_ARCHIVES, "{var}");
        eprintln!("{var}: {with_art} cards with art of {}", cards.cards.len());
    }
}

/// Every cart's ten team logos and their Purpose texts; with
/// SF3_TEAM_LOGOS_OUT set, each cart's logos written there side by
/// side as one PNG.
#[test]
#[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
fn team_logos_in_every_cart() {
    let mut first: Option<Vec<Picture>> = None;
    for (offsets, var) in
        [(&CRRE_00, "SF3_ROM"), (&CRBE_00, "SF3_ROM_BA_US"), (&CRRJ_01, "SF3_ROM_RJ_JP"), (&CRBJ_01, "SF3_ROM_BA_JP")]
    {
        let assets = Assets::new(offsets, std::fs::read(std::env::var(var).unwrap()).unwrap());
        assert!(assets.team_logo(0).is_none());
        for version in [crate::save::Version::BlackAce, crate::save::Version::RedJoker] {
            assert_eq!(assets.version_mugshot(version).unwrap().dimensions(), (40, 48), "{var} {version:?}");
            assert_eq!(assets.version_banner(version).unwrap().dimensions(), (128, 64), "{var} {version:?}");
            if let Ok(dir) = std::env::var("SF3_TEAM_LOGOS_OUT") {
                assets.version_banner(version).unwrap().save(format!("{dir}/banner_{var}_{version:?}.png")).unwrap();
            }
        }
        assert!(assets.team_logo(NUM_TEAM_LOGOS as u8).is_none());
        let logos: Vec<Picture> = (1..NUM_TEAM_LOGOS as u8).map(|n| assets.team_logo(n).unwrap().clone()).collect();
        for (n, logo) in logos.iter().enumerate() {
            assert!(logo.pixels().filter(|p| p.0[3] != 0).count() > 500, "{var} logo {}", n + 1);
            eprintln!("{var} {}: {}", n + 1, assets.team_purpose(n as u8 + 1).unwrap());
        }
        // The same pictures in all four carts.
        match &first {
            None => first = Some(logos.clone()),
            Some(f) => assert!(f == &logos, "{var}"),
        }
        if let Ok(dir) = std::env::var("SF3_TEAM_LOGOS_OUT") {
            let (w, h) = TEAM_LOGO_CANVAS;
            let mut sheet = Picture::from_pixel(w * logos.len() as u32, h, image::Rgba([96, 96, 96, 255]));
            for (n, logo) in logos.iter().enumerate() {
                image::imageops::overlay(&mut sheet, logo, (w * n as u32) as i64, 0);
            }
            sheet.save(format!("{dir}/team_logos_{var}.png")).unwrap();
        }
    }
}

/// Every cart holds both versions' Gigas (0x0c4-0x0c8 Black Ace's,
/// 0x0c9-0x0cd Red Joker's), named and drawn, and a Brother's folder
/// takes those of the version the Brother plays. The carts in
/// `SF3_ROM`, `SF3_ROM_BA_US`, `SF3_ROM_RJ_JP` and `SF3_ROM_BA_JP`.
#[test]
#[ignore = "needs SF3_ROM, SF3_ROM_BA_US, SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
fn both_versions_gigas_in_every_cart() {
    for (offsets, var) in
        [(&CRRE_00, "SF3_ROM"), (&CRBE_00, "SF3_ROM_BA_US"), (&CRRJ_01, "SF3_ROM_RJ_JP"), (&CRBJ_01, "SF3_ROM_BA_JP")]
    {
        let assets = Assets::new(offsets, std::fs::read(std::env::var(var).unwrap()).unwrap());
        for id in 0x0c4..=0x0cd {
            let version = (id >= 0x0c9) as u8;
            assert_eq!(assets.chip(id).unwrap().class(), ChipClass::Giga, "{var} {id:x}");
            assert_eq!(assets.card_version(id), Some(version), "{var} {id:x}");
            let edition = if version == 0 { Version::BlackAce } else { Version::RedJoker };
            assert_eq!(assets.exclusive_giga_version(id), Some(edition), "{var} {id:x}");
            assert!(assets.chip(id).unwrap().name().is_some(), "{var} {id:x} has a name");
            assert!(assets.pictures(id).is_some(), "{var} {id:x} has art");
            assert!(assets.card_is_legal_for(id, version), "{var} {id:x}");
            assert!(!assets.card_is_legal_for(id, 1 - version), "{var} {id:x}");
        }
        // Other cards go by the cart, whoever holds them.
        assert!(assets.card_is_legal_for(0x001, 0) && assets.card_is_legal_for(0x001, 1));
        assert_eq!(assets.exclusive_giga_version(0x001), None);
    }
}

/// The Brother screen's cards and the servers' card lists of a cart.
fn check_brother_cards(assets: &Assets, tag: &str) {
    let out = std::env::var("SF3_BROTHER_CARDS_OUT").ok();
    assert!(assets.opponent_card(0).is_none() && assets.opponent_card(11).is_none());
    for form in 1..=10u8 {
        let card = assets.opponent_card(form).unwrap();
        assert_eq!(card.dimensions(), (80, 48));
        if let Some(dir) = &out {
            card.save(format!("{dir}/{tag}_opponent_{form:02}.png")).unwrap();
        }
    }
    for meteor in [false, true] {
        let card = assets.access_card(meteor).unwrap();
        assert_eq!(card.dimensions(), (80, 48));
        if let Some(dir) = &out {
            card.save(format!("{dir}/{tag}_access_{}.png", if meteor { "meteor" } else { "satellite" })).unwrap();
        }
    }
    if tag == "us" {
        let brother = assets.brother_card_description(BrotherCardSource::Brother).unwrap();
        assert_eq!(brother.split_whitespace().collect::<Vec<_>>(), ["DL", "data", "from", "BroAccsPoint"]);
    }
    for source in [
        BrotherCardSource::Brother,
        BrotherCardSource::SatelliteServer,
        BrotherCardSource::MeteorServer,
        BrotherCardSource::OpponentNoise,
    ] {
        assert!(assets.brother_card_description(source).is_some(), "{tag} {source:?}");
    }
    // The Custom Screen's server cards, a Standard card's size, not
    // blank.
    for meteor in [false, true] {
        let card = assets.battle_server_card(meteor).unwrap();
        assert_eq!(card.dimensions(), CARD_PICTURE_SIZE);
        assert!(card.pixels().all(|p| p.0[3] != 0), "{tag} meteor {meteor}: a hole in the card");
        if let Some(dir) = &out {
            card.save(format!("{dir}/{tag}_battle_server_{}.png", if meteor { "meteor" } else { "satellite" })).unwrap();
        }
    }
    // The Results screen's NO DATA card, a Standard card's size.
    let no_data = assets.no_data_picture().unwrap();
    assert_eq!(no_data.dimensions(), CARD_PICTURE_SIZE);
    if let Some(dir) = &out {
        no_data.save(format!("{dir}/{tag}_no_data.png")).unwrap();
    }
    // The Results screen's ABILITY card, a Standard card's size.
    let ability = assets.ability_picture().unwrap();
    assert_eq!(ability.dimensions(), CARD_PICTURE_SIZE);
    if let Some(dir) = &out {
        ability.save(format!("{dir}/{tag}_ability.png")).unwrap();
    }
    // The folder screen's Brother card backgrounds, filled with their
    // palette's colour 8: Black Ace's dark gray, Red Joker's red.
    for (red_joker, fill) in [(false, [74, 74, 82]), (true, [172, 16, 0])] {
        let card = assets.brother_card_background(red_joker).unwrap();
        assert_eq!(card.dimensions(), CARD_PICTURE_SIZE);
        let window = assets.brother_card_window(red_joker).unwrap();
        assert_eq!(window.dimensions(), CARD_PANEL_WINDOW_SIZE);
        let (x, y) = assets.brother_card_picture_at();
        assert_eq!(&image::imageops::crop_imm(window, x, y, card.width(), card.height()).to_image(), card);
        let mut counts = std::collections::HashMap::new();
        for px in card.pixels() {
            *counts.entry([px.0[0], px.0[1], px.0[2]]).or_insert(0) += 1;
        }
        // Only the fill and the lines: the tab's own colours are above
        // the window.
        assert_eq!(counts.len(), 2, "{tag} red_joker {red_joker}");
        let most = counts.into_iter().max_by_key(|&(_, n)| n).unwrap().0;
        assert_eq!(most, fill, "{tag} red_joker {red_joker}");
        if let Some(dir) = &out {
            card.save(format!("{dir}/{tag}_brother_bg_{}.png", if red_joker { "rj" } else { "ba" })).unwrap();
        }
    }
    // Satellite Server LV1 opens TaursFire, LongSword (RE notes
    // data/servers.txt); every card has a Standard-size picture.
    let lv1 = assets.server_cards(1).unwrap();
    assert_eq!(&lv1[..2], &[0x0ac, 0x015]);
    assert!(assets.server_cards(0).is_none() && assets.server_cards(57).is_none());
    // The 30 Transformation Archives (RE notes
    // data/transformation_archive.tsv): TaurusF1 first, CorvusF3 last.
    let archives = assets.archives();
    assert_eq!(archives.len(), NUM_ARCHIVES);
    let first = &archives[0];
    assert_eq!((first.id, first.noise, first.level()), (0x3004, 7, 0));
    assert_eq!(&first.cards[..5], &[0x002, 0x002, 0x002, 0x002, 0x009]);
    let last = &archives[NUM_ARCHIVES - 1];
    assert_eq!((last.id, last.noise, last.level(), last.cards[29]), (0x3021, 2, 2, 0x0a4));
    assert_eq!(assets.archive(0x3010).map(|a| (a.noise, a.cards[29])), Some((4, 0x150)), "GeminiF1");
    assert!(archives.iter().all(|a| a.name.ends_with(['1', '2', '3', '１', '２', '３'])), "{:?}", archives.iter().map(|a| &a.name).collect::<Vec<_>>());
    for server in 1..=56 {
        for &id in assets.server_cards(server).unwrap() {
            let picture = assets.standard_size_picture(id as usize);
            assert_eq!(picture.map(|p| p.dimensions()), Some(CARD_PICTURE_SIZE), "server {server} card {id:#x}");
        }
    }
}

/// [`archives_from_rom`] reads the same table [`Assets::archives`]
/// does, from each cart set in `SF3_ROM`, `SF3_ROM_BA_US`,
/// `SF3_ROM_RJ_JP` and `SF3_ROM_BA_JP`.
#[test]
#[ignore = "needs SF3_ROM (and the other carts' variables to check them too)"]
fn archives_from_rom_match_the_assets() {
    for var in ["SF3_ROM", "SF3_ROM_BA_US", "SF3_ROM_RJ_JP", "SF3_ROM_BA_JP"] {
        let Ok(path) = std::env::var(var) else { continue };
        let rom = std::fs::read(path).unwrap();
        let from_rom = archives_from_rom(&rom).unwrap();
        let offsets: &'static Offsets = match &rom[0x0c..0x10] {
            b"CRRE" => &CRRE_00,
            b"CRBE" => &CRBE_00,
            b"CRRJ" => &CRRJ_01,
            _ => &CRBJ_01,
        };
        let assets = Assets::new(offsets, rom);
        assert_eq!(from_rom.len(), NUM_ARCHIVES, "{var}");
        assert_eq!(format!("{from_rom:?}"), format!("{:?}", assets.archives()), "{var}");
    }
    assert!(archives_from_rom(&[0u8; 0x200]).is_none(), "not an SF3 cart");
}

/// Against real JP carts in `SF3_ROM_RJ_JP` and `SF3_ROM_BA_JP`; the
/// names as the RE notes' `text/jpn` has them.
#[test]
#[ignore = "needs SF3_ROM_RJ_JP and SF3_ROM_BA_JP"]
fn real_carts_jp() {
    for (offsets, var, joker) in [(&CRRJ_01, "SF3_ROM_RJ_JP", true), (&CRBJ_01, "SF3_ROM_BA_JP", false)] {
        let assets = Assets::new(offsets, std::fs::read(std::env::var(var).unwrap()).unwrap());
        let card = |id| assets.chip(id).unwrap();
        assert_eq!(card(0x001).name().as_deref(), Some("キャノン"));
        assert_eq!(
            card(0x001).description().as_deref(),
            Some("前方の敵１体を攻撃！\nヒットさせると\u{3000}１マス\nおくに\u{3000}ふきとばす！")
        );
        assert_eq!(card(0x001).attack_power(), 40);
        assert_eq!(assets.chip_is_legal(0x0c4), !joker);
        assert_eq!(card(0x0ce).library_sort_order(), Some(397));
        assert_eq!(card(0x001).library_name_order(), Some(90));
        assert_eq!(card(0x0ce).name().as_deref(), Some("メテオオブクリムゾン"));
        assert_eq!(card(0x53a).name().as_deref(), Some("メテオライトＢ"));
        assert_eq!(card(0x53b).name().as_deref(), Some("Ａブレイザー"));
        assert_eq!(card(0x0cf).name().as_deref(), Some("アシッドイリーガル"));
        assert!(card(0x0cf).description().is_some_and(|d| d.starts_with("ぼうそうしたアシッドが")));
        assert_eq!(assets.num_white_card_sets(), 97);
        check_brother_cards(&assets, if joker { "rj_jp" } else { "ba_jp" });
        assert!((0..6).all(|n| assets.sub_card_name(n).is_some_and(|s| !s.is_empty())));
        assert_eq!(assets.server_name(33), Some("アルファ"));
        assert!((1..=56).all(|s| assets.server_name(s).is_some()));
        assert_eq!(assets.abilities().len(), NUM_ABILITIES);
        assert_eq!(assets.noise_cards().len(), NUM_NOISE_CARDS);
        assert_eq!(assets.noise_card(0x43).unwrap().name, "エンプティーＮ");
        assert_eq!(assets.joker_program(), "ジョーカーＰＧＭ");
        let purposes = check_purposes(&assets);
        assert_eq!(purposes[0], "アルティメットバトルマスター");
        assert_eq!(purposes[9], "アルティメットファイナライズ");
        assert_eq!(assets.purpose_card_label(PURPOSE_LABEL_TURN), Some("ターン"));
        assert!(!assets.mega_weapon(0x1812).unwrap().name.is_empty());
        for form in 0..NUM_NOISE_FORMS {
            let art = assets.noise_art(form).unwrap();
            assert_eq!(art.portrait.dimensions(), (40, 48));
            assert_eq!(art.card.dimensions(), (40, 48));
            assert_eq!(art.symbol.dimensions(), (48, 40));
        }
        assert!(assets.element_icon(3).is_some());
        assert!((0..assets.num_chips()).any(|id| assets.card_marks(id).contains(&MARK_SWORD)));
        eprintln!(
            "{var}: {:?} / {:?} / {:?} / {:?} / {:?}",
            card(0x0c4).name(),
            card(0x18d).name(),
            assets.ability(0x3892).map(|a| &a.name),
            assets.mega_weapon(0x1812).map(|w| &w.name),
            assets.ability(0x3892).map(|a| &a.description),
        );
        if let Ok(dir) = std::env::var("SF3_ART_OUT") {
            for form in 0..NUM_NOISE_FORMS {
                let art = assets.noise_art(form).unwrap();
                art.portrait.save(format!("{dir}/{var}_portrait_{form:02}.png")).unwrap();
                art.card.save(format!("{dir}/{var}_card_{form:02}.png")).unwrap();
                art.symbol.save(format!("{dir}/{var}_symbol_{form:02}.png")).unwrap();
            }
            for frame in 0..10 {
                if let Some(mark) = assets.mark(frame) {
                    mark.save(format!("{dir}/{var}_mark{frame}.png")).unwrap();
                }
            }
        }
    }
}

/// Against a real cart in `SF3_ROM` (RJ US).
#[test]
#[ignore = "needs SF3_ROM"]
fn real_cart() {
    let assets = Assets::new(&CRRE_00, std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap());
    // The DS menu icon, from the banner.
    let (version, icon) = assets.version_icon().unwrap();
    assert_eq!((version, icon.dimensions()), (crate::save::Version::RedJoker, (32, 32)));
    let card = |id| assets.chip(id).unwrap();
    assert_eq!(card(0x001).name().as_deref(), Some("Cannon"));
    // The title screen's marks: 32x32 stars, the 48x48 emblem; with
    // SF3_TITLE_MARKS_OUT set, written there as PNGs.
    for (i, &star) in crate::save::MAIN_MENU_STARS.iter().enumerate() {
        let mark = assets.title_mark(star).unwrap();
        let size = if star == crate::save::MainMenuStar::Emblem { 48 } else { 32 };
        assert_eq!(mark.dimensions(), (size, size), "{star:?}");
        if let Ok(dir) = std::env::var("SF3_TITLE_MARKS_OUT") {
            mark.save(format!("{dir}/mark_{i}_{star:?}.png")).unwrap();
        }
    }
    // The Noise pictures, and with SF3_NOISE_ART_OUT set, written
    // there as PNGs to set beside the RE notes' tools/noise_art.py.
    for form in 0..NUM_NOISE_FORMS {
        let art = assets.noise_art(form).unwrap();
        assert_eq!(art.portrait.dimensions(), (40, 48));
        assert_eq!(art.card.dimensions(), (40, 48));
        assert_eq!(art.symbol.dimensions(), (48, 40));
        if let Ok(dir) = std::env::var("SF3_NOISE_ART_OUT") {
            art.portrait.save(format!("{dir}/portrait_{form:02}.png")).unwrap();
            art.card.save(format!("{dir}/icon_{form:02}.png")).unwrap();
            art.symbol.save(format!("{dir}/emblem_{form:02}.png")).unwrap();
        }
    }
    // The Brother screen's Opponent Noise and ACCESS cards, and with
    // SF3_BROTHER_CARDS_OUT set, written there as PNGs.
    check_brother_cards(&assets, "us");
    assert_eq!(assets.sub_card_name(0), Some("SmEnrgy"));
    assert_eq!((assets.hp_memory_name(0), assets.hp_memory_name(1)), (Some("HPMem10"), Some("HPMem20")));
    assert_eq!(assets.sub_card_name(5), Some("SrchEye"));
    assert_eq!(assets.server_name(1), Some("Taurus"));
    assert_eq!(assets.server_name(32), Some("Bass"));
    assert_eq!(assets.server_name(33), Some("Alpha"));
    assert_eq!(assets.server_name(56), Some("Omega"));
    assert_eq!(card(0x001).attack_power(), 40);
    assert!(matches!(card(0x001).class(), ChipClass::Standard));
    assert_eq!(card(0x005).name().as_deref(), Some("AirSpread1"));
    // The White Card sets' 100-damage NFB cards, from gBattleCards500
    // and the second name table; the Brother cards stay unnamed.
    assert_eq!(card(0x53a).name().as_deref(), Some("MteorLight"));
    assert_eq!(card(0x53b).name().as_deref(), Some("AtomBlazer"));
    assert_eq!((card(0x53a).attack_power(), card(0x53b).attack_power()), (50, 100));
    assert!(assets.chip(0x501).is_none());
    assert!(assets.pictures(0x53a).is_some() && assets.pictures(0x53b).is_some());
    assert!(!assets.chip_is_legal(0x53a));
    // The game's ID order: Cannon, PlusCannon, HevyCannon, then
    // ImpctCanon (0x110); Crimson Meteor last, at 397.
    assert_eq!(card(0x001).library_sort_order(), Some(1));
    assert_eq!(card(0x110).library_sort_order(), Some(4));
    assert_eq!(card(0x0ce).library_sort_order(), Some(397));
    assert_eq!(card(0x001).library_name_order(), Some(70));
    // Flag 0x0001 clear: the Attack sort takes 0x072 as 0.
    assert_eq!(card(0x072).attack_power(), 100);
    assert_eq!(card(0x072).library_attack(), 0);
    assert_eq!(card(0x001).library_attack(), 40);
    assert_eq!(card(0x0ce).name().as_deref(), Some("CrmsnMteor"));
    assert_eq!(card(0x0cf).name().as_deref(), Some("AcidArrest"));
    assert_eq!(
        card(0x0ce).description().as_deref(),
        Some("Dbl shot of
CrimsnDragn
DstryrBreath")
    );
    assert!(assets.chip_is_legal(0x001));
    // Support cards carry class 0 and go in folders too.
    assert_eq!(card(0x089).name().as_deref(), Some("Invisible"));
    assert!(assets.chip_is_legal(0x089));
    // Black Ace's own cards don't, on Red Joker.
    assert!(!assets.chip_is_legal(0x0c4));
    assert!(!assets.chip_is_legal(0x000));
    let legal = (0..assets.num_chips()).filter(|&id| assets.chip_is_legal(id)).count();
    for id in [0x001, 0x005, 0x0ce, 0x112, 0x18d] {
        let c = card(id);
        eprintln!(
            "{id:#05x} {:?} {:?} element {} damage {} {:?}",
            c.name(),
            c.class() as u8,
            c.element(),
            c.attack_power(),
            c.description()
        );
    }
    eprintln!("{legal} cards a Red Joker folder can hold");
    // Standard, Mega, Giga: the shown sizes.
    assert_eq!(card(0x001).image().dimensions(), (72, 54));
    assert_eq!(card(0x0c4).image().dimensions(), (108, 84), "WingBlade, a Giga card");
    // The White Card set of the Libra saves (RE notes docs/save.md).
    assert_eq!(assets.num_white_card_sets(), 97);
    let set = assets.white_card_set(0x3a).unwrap();
    let names: Vec<_> = set.iter().map(|&c| card(c as usize).name().unwrap()).collect();
    assert_eq!(names, ["Bushido3", "Bushido3", "Bushido2", "Bushido1"]);
    // Abilities: 0x3892 is UndrShrt's level 1; SprArmr level 1 costs 700.
    assert_eq!(assets.joker_program(), "JokrPrgm");
    let purposes = check_purposes(&assets);
    assert_eq!(purposes[0], "UltmteBattleMstr");
    assert_eq!(purposes[9], "UltmteFinalize");
    assert_eq!(assets.purpose_card_label(PURPOSE_LABEL_TURN), Some("Turn"));
    assert_eq!(assets.purpose_card_label(PURPOSE_LABEL_ACCESS), Some("Access"));
    let undershirt = assets.ability(0x3892).unwrap();
    assert_eq!((undershirt.effect, undershirt.level, undershirt.name.as_str()), (0x3800, 1, "UndrShrt"));
    assert_eq!(assets.ability(0x3896).unwrap().capacity, 700);
    // Every level of an effect shares its group; HP+ stacks (group 0).
    assert_ne!(assets.ability(0x3800).unwrap().group, 0);
    assert_eq!(assets.ability(0x38c6).unwrap().group, assets.ability(0x3800).unwrap().group);
    assert_eq!(assets.ability(0x3867).unwrap().group, 0);
    // The game's ID order opens with HP+50, then UndrShrt.
    assert!(assets.ability(0x3867).unwrap().sort_key < assets.ability(0x3800).unwrap().sort_key);
    assert_eq!(assets.abilities().len(), NUM_ABILITIES);
    // Noise Cards and Mega Weapons.
    assert_eq!(assets.noise_cards().len(), NUM_NOISE_CARDS);
    assert!(!assets.noise_card(0x43).unwrap().name.is_empty());
    let fang = assets.mega_weapon(0x1812).unwrap();
    assert_eq!(
        (fang.name.as_str(), fang.attack, fang.rapid, fang.charge, fang.effect),
        ("WhiteFang", 1, 3, 3, 20)
    );
    // The element and property marks.
    assert!(assets.element_icon(3).is_some_and(|i| i.dimensions() == (MARK_ICON_SIZE, MARK_ICON_SIZE)));
    assert!((0..assets.num_chips()).any(|id| assets.card_marks(id).contains(&MARK_SWORD)));
    eprintln!(
        "noise 0x43: {:?}; ability 0x38c6: {:?}",
        assets.noise_card(0x43),
        assets.ability(0x38c6)
    );
    let with_pictures = (1..=LAST_CARD).filter(|&id| assets.pictures(id).is_some()).count();
    eprintln!("{with_pictures} cards with a picture");
    if let Ok(dir) = std::env::var("SF3_ART_OUT") {
        for id in [0x001, 0x089, 0x0c4, 0x0d0, 0x112, 0x18d] {
            card(id).image().save(format!("{dir}/{id:03x}.png")).unwrap();
            card(id).icon().save(format!("{dir}/{id:03x}_icon.png")).unwrap();
        }
        for frame in 0..10 {
            if let Some(mark) = assets.mark(frame) {
                mark.save(format!("{dir}/mark{frame}.png")).unwrap();
            }
        }
    }
}
