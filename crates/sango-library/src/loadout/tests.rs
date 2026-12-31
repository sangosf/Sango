use super::*;
use crate::storage::Storage;
use crate::test_support::Memory;
use sango_gamesupport::{Family, Game, Region};
struct NoEmulator;
impl sango_match::Backend for NoEmulator {
    fn sim_version(&self) -> u32 {
        7
    }
    fn screen_layout(&self, _: sango_match::SessionMode) -> sango_match::ScreenLayout {
        panic!("preparation must not create a session")
    }
    fn keys_mask(&self) -> u32 {
        0
    }
    fn tps(&self) -> num_rational::Ratio<u32> {
        num_rational::Ratio::new(60, 1)
    }
    fn start(&self, _: sango_match::StartConfig) -> Result<sango_match::Match, sango_match::Error> {
        panic!("preparation must not boot an emulator")
    }
}
#[derive(Clone)]
struct Save(Vec<u8>);
impl sango_common_data::save::Save for Save {
    fn to_sram_dump(&self) -> Vec<u8> {
        self.0.clone()
    }
    fn as_raw_wram(&self) -> std::borrow::Cow<'_, [u8]> {
        self.0.as_slice().into()
    }
    fn rebuild_checksum(&mut self) {
        self.0[1] = self.0[0];
    }
    fn game_violations(&self, _: &dyn sango_common_data::rom::Assets) -> Option<Box<dyn std::any::Any + Send + Sync>> {
        (self.0[0] == 9).then(|| Box::new(vec!["invalid setup"]) as Box<dyn std::any::Any + Send + Sync>)
    }
}
static FAMILY: Family = Family {
    id: "test",
    games: &[&GAME, &OTHER_VARIANT],
    match_types: &[1],
    players_colored_by_seat: false,
    translations: &[],
};
static GAME: Game = Game {
    family: &FAMILY,
    variant: 0,
    rom_code: b"TEST",
    revision: 0,
    crc32: 0,
    rom_size: 3,
    region: Region::US,
    parse_save_fn: |bytes| {
        if bytes.len() != 2 {
            return Err(sango_gamesupport::Error::IncompatibleSave);
        }
        Ok(sango_common_data::wrap_save(Box::new(Save(bytes.into()))))
    },
    load_rom_assets_fn: None,
    pvp: &NoEmulator,
    save_templates: None,
    logo_image: None,
};
static OTHER_VARIANT: Game = Game { variant: 1, ..GAME };

fn scanned_save(path: &str) -> crate::save::ScannedSave {
    crate::save::ScannedSave {
        path: path.into(),
        save: GAME.parse_save(&[1, 1]).unwrap(),
    }
}

/// A catalog owning both test variants, with `saves` scanned.
fn catalog(saves: &[(rom::GameRef, &str)]) -> Catalog {
    let catalog = Catalog::new();
    catalog
        .roms
        .rescan(|| Some(rom::Library::with_games([(&GAME, b"rom".to_vec()), (&OTHER_VARIANT, b"rom".to_vec())])));
    rescan_saves(&catalog, saves);
    catalog
}

fn rescan_saves(catalog: &Catalog, saves: &[(rom::GameRef, &str)]) {
    let mut by_game: std::collections::HashMap<rom::GameRef, Vec<crate::save::ScannedSave>> = Default::default();
    for (game, path) in saves {
        by_game.entry(*game).or_default().push(scanned_save(path));
    }
    catalog.saves.rescan(|| Some(by_game));
}

#[test]
fn reconcile_drops_what_a_rescan_retired() {
    let catalog = catalog(&[(&GAME, "/saves/a.sav"), (&GAME, "/saves/b.sav")]);
    let mut config = Config::with_data_path("/".into());
    let mut selection = Selection::default();
    selection.pick_save(&GAME, "/saves/b.sav".into(), &config);
    selection.persist(&mut config);
    selection.pick_save(&GAME, "/saves/a.sav".into(), &config);

    // The picked save is gone: fall back to the remembered one.
    rescan_saves(&catalog, &[(&GAME, "/saves/b.sav")]);
    selection.reconcile(&catalog, &config);
    assert_eq!(selection.save(), Some(Path::new("/saves/b.sav")));

    // A game whose ROM is gone clears everything.
    catalog.roms.rescan(|| Some(Default::default()));
    selection.reconcile(&catalog, &config);
    assert!(selection == Selection::default());
}

/// Restoring and family picks resolve through the game registry.
#[cfg(feature = "gamesupport-sf3")]
#[test]
fn a_persisted_selection_restores_once_scanned() {
    let games: Vec<rom::GameRef> = game::games_in_family("sf3").collect();
    let (red_joker, black_ace) = (games[0], games[1]);
    let catalog = Catalog::new();
    catalog
        .roms
        .rescan(|| Some(rom::Library::with_games([(red_joker, b"rom".to_vec()), (black_ace, b"rom".to_vec())])));
    rescan_saves(
        &catalog,
        &[
            (red_joker, "/saves/e.sav"),
            (black_ace, "/saves/f.sav"),
            (red_joker, "/saves/g.sav"),
        ],
    );
    let mut config = Config::with_data_path("/".into());
    let mut selection = Selection::default();
    selection.pick_save(black_ace, "/saves/f.sav".into(), &config);
    selection.persist(&mut config);

    // Before the first scan only the family comes back.
    let mut restored = Selection::default();
    restored.restore(&config, &Catalog::new());
    assert_eq!(restored.family(), Some("sf3"));
    assert_eq!(restored.game(), None);
    restored.restore(&config, &catalog);
    assert!(restored == selection);

    // A family pick lands on the remembered save, else the first one.
    let mut picked = Selection::default();
    picked.pick_family("sf3", &catalog, &config);
    assert_eq!(picked.save(), Some(Path::new("/saves/f.sav")));
    assert_eq!(picked.game(), Some(black_ace));
    config.last_save_per_family.clear();
    picked.pick_family("sf3", &catalog, &config);
    assert_eq!(picked.save(), Some(Path::new("/saves/e.sav")));
    assert_eq!(picked.game(), Some(red_joker));

    // Deleting the save lands on the same version's next one.
    rescan_saves(&catalog, &[(black_ace, "/saves/f.sav"), (red_joker, "/saves/g.sav")]);
    picked.clear_save();
    picked.pick_first_save(&catalog, &config);
    assert_eq!(picked.save(), Some(Path::new("/saves/g.sav")));
    assert_eq!(picked.game(), Some(red_joker));

    // With none of that version left, the version stays, with no save.
    rescan_saves(&catalog, &[(black_ace, "/saves/f.sav")]);
    picked.clear_save();
    picked.pick_first_save(&catalog, &config);
    assert_eq!(picked.save(), None);
    assert_eq!(picked.game(), Some(red_joker));

    // Each version comes back to its own last save.
    rescan_saves(
        &catalog,
        &[
            (red_joker, "/saves/e.sav"),
            (black_ace, "/saves/f.sav"),
            (red_joker, "/saves/g.sav"),
        ],
    );
    picked.pick_save(red_joker, "/saves/g.sav".into(), &config);
    picked.persist(&mut config);
    picked.pick_save(black_ace, "/saves/f.sav".into(), &config);
    picked.persist(&mut config);
    picked.pick_game(red_joker, &catalog, &config);
    assert_eq!(picked.save(), Some(Path::new("/saves/g.sav")));
}

#[cfg(feature = "gamesupport-sf3")]
#[test]
fn region_switch_keeps_sf3_save_and_edition() {
    use crate::storage::{Entry, Listing};
    use sango_sf3::dataview::save::{convert_version, copy_file, Version};

    let us_red = game::find_by_family_and_variant("sf3", 0).unwrap();
    let red = us_red.save_templates.unwrap()[0].1.to_sram_dump();
    let red = copy_file(&red, 0, &red, 1).unwrap();
    let black = convert_version(&red, Version::BlackAce, false).unwrap();
    let bytes = [red, black];
    let releases = [
        ("sf3", 0, b"CRRE", 0),
        ("sf3", 1, b"CRBE", 0),
        ("rnr3", 0, b"CRRJ", 1),
        ("rnr3", 1, b"CRBJ", 1),
    ];
    let catalog = Catalog::new();
    catalog.roms.rescan(|| {
        Some(rom::Library::with_games(releases.iter().map(|&(family, edition, code, rev)| {
            let game = game::find_by_family_and_variant(family, edition).unwrap();
            assert_eq!(game.rom_code_and_revision(), (code, rev));
            (game, code.to_vec())
        })))
    });

    let mut config = Config::with_data_path("/library".into());
    let files = Memory::default();
    let saves_path = config.saves_path();
    let selected = [saves_path.join("red.sav"), saves_path.join("black.sav")];
    let other = [saves_path.join("red-other.sav"), saves_path.join("black-other.sav")];
    let mut listing = Vec::new();
    for (i, dump) in bytes.iter().enumerate() {
        for path in [&selected[i], &other[i]] {
            files.write(path, dump).unwrap();
            listing.push(Entry { path: path.clone(), len: dump.len() as u64, modified: None });
        }
    }
    catalog.saves.rescan(|| Some(crate::save::scan_saves(&files, &Listing::new(listing))));

    for (i, path) in selected.iter().enumerate() {
        let edition = i as u8;
        let rel = config.data_relative_string(path).unwrap();
        let family_memory = config.data_relative_string(&selected[1 - i]).unwrap();
        let edition_memory = config.data_relative_string(&other[i]).unwrap();
        config.save_file_per_save.insert(rel.clone(), 1);
        let mut selection = Selection::default();
        selection.pick_save(game::find_by_family_and_variant("sf3", edition).unwrap(), path.clone(), &config);
        for family in ["rnr3", "sf3"] {
            config.last_save_per_family.insert(family.into(), family_memory.clone());
            config.last_save_per_version.insert(Config::version_key(family, edition), edition_memory.clone());

            let previous_game = selection.game().unwrap();
            selection.pick_family(family, &catalog, &config);
            assert_eq!(selection.save(), Some(path.as_path()));
            let game = selection.game().unwrap();
            assert_eq!(game.family_and_variant(), (family, edition));
            assert!(selection.keeps_editor_session(previous_game, path));
            assert!(selection.keeps_editor_session(game, path));
            assert!(!selection.keeps_editor_session(previous_game, &other[i]));
            for other_family in ["rnr3", "sf3"] {
                let opposite = game::find_by_family_and_variant(other_family, 1 - edition).unwrap();
                assert!(!selection.keeps_editor_session(opposite, path));
            }
            let expected_code = releases.iter().find(|r| (r.0, r.1) == (family, edition)).unwrap().2;
            let loaded_rom = rom::load(&catalog.roms, game, &[]).unwrap();
            assert_eq!(loaded_rom.as_slice(), expected_code);
            selection.persist(&mut config);
            let picked_file = usize::from(config.save_file_per_save[&rel]);
            let mut scanned = catalog.saves.read()[&game].iter().find(|s| s.path == *path).unwrap().save.clone_box();
            assert!(scanned.select_file(picked_file));
            assert_eq!(scanned.selected_file(), 1);
            assert_eq!(files.read(path).unwrap(), bytes[i]);
        }
    }
}

#[cfg(feature = "gamesupport-sf3")]
#[test]
fn region_switch_with_missing_counterpart_uses_the_installed_rom() {
    let us_red = game::find_by_family_and_variant("sf3", 0).unwrap();
    let jp_black = game::find_by_family_and_variant("rnr3", 1).unwrap();
    let catalog = Catalog::new();
    catalog.roms.rescan(|| Some(rom::Library::with_games([(us_red, vec![]), (jp_black, vec![])])));
    rescan_saves(&catalog, &[(us_red, "/saves/red.sav"), (jp_black, "/saves/black.sav")]);
    let config = Config::with_data_path("/".into());
    let mut selection = Selection::default();
    selection.pick_save(us_red, "/saves/red.sav".into(), &config);

    selection.pick_family("rnr3", &catalog, &config);
    assert_eq!(selection.save(), Some(Path::new("/saves/black.sav")));
    assert_eq!(selection.game(), Some(jp_black));
    assert!(!selection.keeps_editor_session(us_red, Path::new("/saves/red.sav")));
}

#[test]
fn committed_snapshot_takes_precedence_and_validation_is_headless() {
    let files = Memory::default();
    let path = PathBuf::from("/save.sav");
    files.write(&path, &[1, 1]).unwrap();
    let roms = rom::Scanner::new();
    roms.rescan(|| Some(rom::Library::with_games([(&GAME, b"rom".to_vec())])));
    let resolver = Resolver {
        storage: &files,
        roms: &roms,
    };
    let selection = Selection {
        game: Some(&GAME),
        save: Some(path.clone()),
        ..Default::default()
    };
    let resolved = resolver.resolve(&selection, Some(&[9, 0])).unwrap();
    assert_eq!(resolved.sram, [9, 0]);
    assert!(!resolved.validation.is_empty());
    assert_eq!(resolved.prepared.snapshot_sram(), [9, 9]);
    assert_eq!(resolved.prepared.save.to_sram_dump(), [9, 0]);
    assert_eq!(
        files.read(&path).unwrap(),
        [1, 1],
        "preparing and snapshotting must not commit edits"
    );
    assert_eq!(roms.read()[&GAME], b"rom");
    let disk = resolver.resolve(&selection, None).unwrap();
    assert!(disk.validation.is_empty());
    assert_eq!(disk.sram, [1, 1]);
}
#[test]
fn broken_selection_fails_before_launch_and_missing_mods_never_fall_back() {
    let files = Memory::default();
    let roms = rom::Scanner::new();
    let resolver = Resolver {
        storage: &files,
        roms: &roms,
    };
    assert!(matches!(
        resolver.resolve(&Selection::default(), Some(&[1, 1])),
        Err(Error::MissingGame)
    ));
    let mut selection = Selection {
        game: Some(&GAME),
        ..Default::default()
    };
    assert!(matches!(resolver.resolve(&selection, None), Err(Error::MissingSave)));
    assert!(matches!(
        resolver.resolve(&selection, Some(&[1, 1])),
        Err(Error::Rom(rom::LoadError::MissingRom { .. }))
    ));
    roms.rescan(|| Some(rom::Library::with_games([(&GAME, b"rom".to_vec())])));
    selection.mods = vec![("missing".into(), semver::Version::new(1, 0, 0))];
    assert!(matches!(
        resolver.resolve(&selection, Some(&[1, 1])),
        Err(Error::Rom(rom::LoadError::Mods(_)))
    ));
    assert_eq!(roms.read()[&GAME], b"rom");

    // The save editor's preview recovers from the same missing package.
    let preview = resolver
        .preview(&GAME, PathBuf::new(), GAME.parse_save(&[1, 1]).unwrap(), selection.mods())
        .unwrap();
    assert_eq!(preview.save.to_sram_dump(), [1, 1]);
}

/// A package made for several versions is picked or dropped for all of
/// them; each version keeps its own picks of packages only it can use.
#[cfg(feature = "gamesupport-sf3")]
#[test]
fn shared_packages_follow_every_version() {
    let us: Vec<rom::GameRef> = game::games_in_family("sf3").collect();
    let jp: Vec<rom::GameRef> = game::games_in_family("rnr3").collect();
    let key = |g: rom::GameRef| {
        let (f, v) = g.family_and_variant();
        Config::version_key(f, v)
    };
    let pick = |name: &str| (name.to_owned(), semver::Version::new(1, 0, 0));
    let (cards, jp_sound, us_sound) = (pick("sf3_unobtainable_cards"), pick("sf3_jp_sound"), pick("rnr3_us_sound"));
    let mut config = Config::with_data_path("/".into());
    config.last_mods_per_version.insert(key(jp[1]), vec![us_sound.clone()]);

    let mut selection = Selection::default();
    selection.pick_save(us[0], "/saves/a.sav".into(), &config);
    selection.set_mods(vec![cards.clone(), jp_sound.clone()]);
    selection.persist(&mut config);
    let stack = |g| config.last_mods_per_version.get(&key(g)).cloned().unwrap_or_default();
    assert_eq!(stack(us[1]), mods::normalize(vec![cards.clone(), jp_sound.clone()]), "the other US edition");
    assert_eq!(stack(jp[0]), vec![cards.clone()], "Japanese sounds is US only");
    assert_eq!(stack(jp[1]), vec![cards.clone(), us_sound.clone()], "its own US sounds stays");

    selection.set_mods(vec![jp_sound.clone()]);
    selection.persist(&mut config);
    let stack = |g| config.last_mods_per_version.get(&key(g)).cloned().unwrap_or_default();
    assert_eq!(stack(us[1]), vec![jp_sound.clone()]);
    assert_eq!(stack(jp[0]), Vec::<mods::ModKey>::new(), "dropped everywhere");
    assert_eq!(stack(jp[1]), vec![us_sound.clone()]);
}

#[test]
fn a_first_launch_picks_the_game_for_the_language_or_the_only_one_here() {
    let game_of = |family: &str, variant: u8| game::find_by_family_and_variant(family, variant).unwrap();
    let (us_red, us_black) = (game_of("sf3", 0), game_of("sf3", 1));
    let (jp_red, jp_black) = (game_of("rnr3", 0), game_of("rnr3", 1));
    let english: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
    let japanese: unic_langid::LanguageIdentifier = "ja-JP".parse().unwrap();
    let config = Config::with_data_path("/".into());
    let first_launch = |roms: &[rom::GameRef], lang: &unic_langid::LanguageIdentifier| {
        let catalog = Catalog::new();
        let owned: Vec<(rom::GameRef, Vec<u8>)> = roms.iter().map(|g| (*g, vec![])).collect();
        catalog.roms.rescan(|| Some(rom::Library::with_games(owned)));
        rescan_saves(&catalog, &[]);
        let mut selection = Selection::default();
        selection.restore(&config, &catalog);
        selection.pick_default_family(lang, &catalog, &config);
        (selection.family(), selection.game(), selection.save().map(Path::to_path_buf))
    };
    let all = [us_red, us_black, jp_red, jp_black];
    // Both games here: the language's, Red Joker when both versions are.
    assert_eq!(first_launch(&all, &english), (Some("sf3"), Some(us_red), None));
    assert_eq!(first_launch(&all, &japanese), (Some("rnr3"), Some(jp_red), None));
    // Only one game here: that one, whatever the language.
    assert_eq!(first_launch(&[jp_red], &english), (Some("rnr3"), Some(jp_red), None));
    assert_eq!(first_launch(&[us_red], &japanese), (Some("sf3"), Some(us_red), None));
    // Only Black Ace: Black Ace.
    assert_eq!(first_launch(&[us_black], &english), (Some("sf3"), Some(us_black), None));
    // No ROMs: nothing picked.
    assert_eq!(first_launch(&[], &english), (None, None, None));

    // A game picked before stays.
    let catalog = Catalog::new();
    catalog.roms.rescan(|| Some(rom::Library::with_games(all.iter().map(|g| (*g, vec![])))));
    rescan_saves(&catalog, &[]);
    let mut config = Config::with_data_path("/".into());
    config.last_family = Some("rnr3".into());
    config.last_game = Some(("rnr3".into(), 1));
    let mut selection = Selection::default();
    selection.restore(&config, &catalog);
    selection.pick_default_family(&english, &catalog, &config);
    assert_eq!(selection.game(), Some(jp_black));
}
