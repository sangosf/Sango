use super::*;
use crate::{test_support::Memory, Catalog};

#[tokio::test]
async fn headers_and_filenames_cannot_fill_the_checklist() {
    let storage = Memory::default();
    let root = PathBuf::from("roms");
    for (i, release) in SF3_RELEASES.iter().enumerate() {
        let mut bytes = vec![0; 31];
        bytes[0x0c..0x10].copy_from_slice(release.code);
        bytes[0x1e] = release.revision;
        storage.write(&root.join(format!("{i}.nds")), &bytes).unwrap();
    }

    let library = scan_roms(&storage, &storage.list(&[root.clone()]).await);
    assert!(library.is_empty());
    let checklist = library.sf3_checklist(&root);
    assert!(!checklist.complete());
    assert!(checklist.rejected.iter().all(|items| items[0].reason == Rejection::Checksum));
}

#[tokio::test]
#[ignore = "requires the owner's retail dumps in SANGO_TEST_ROM_DIR"]
async fn retail_dumps_duplicates_and_same_metadata_replacements() {
    let fixtures = PathBuf::from(std::env::var_os("SANGO_TEST_ROM_DIR").expect("SANGO_TEST_ROM_DIR"));
    let storage = Memory::default();
    let root = PathBuf::from("roms");
    let roots = [root.clone()];
    let clean_paths = ["m.nds", "n.SRL", "subfolder/o.nds", "p.nds"].map(|file| root.join(file));
    let names = ["rj_us_clean.nds", "ba_us.nds", "rj_jp.nds", "ba_jp.nds"];
    for (path, name) in clean_paths.iter().zip(names) {
        storage.write(path, &std::fs::read(fixtures.join(name)).unwrap()).unwrap();
    }
    let catalog = Catalog::new();
    let listing = storage.list(&roots).await;
    catalog.rescan_roms(&storage, &listing, false);
    assert!(catalog.roms.read().sf3_complete(&root));
    assert!(verify_sf3_sources(&storage, &catalog.roms.read().sf3_sources()));
    assert_eq!(older_star_force_found(), [false, false]);

    let red_joker = crate::game::find_by_rom_info(b"CRRE", 0).unwrap();
    let jp_red_joker = crate::game::find_by_rom_info(b"CRRJ", 1).unwrap();
    let retail = storage.read(&clean_paths[0]).unwrap();
    let mut modified = retail.clone();
    modified[0x4000] ^= 1;
    let sound_patch = [("sf3_jp_sound".to_owned(), semver::Version::new(1, 0, 0))];
    let patched = load(&storage, &catalog.roms, Path::new("patches"), red_joker, None, &sound_patch).unwrap();
    assert!(patched != retail);
    assert!(catalog.roms.read().get(&red_joker) == Some(&retail));

    storage.write(&clean_paths[0], &modified).unwrap();
    let unchanged_listing = storage.list(&roots).await;
    assert_eq!(unchanged_listing, listing);
    assert!(!verify_sf3_sources(&storage, &catalog.roms.read().sf3_sources()));
    catalog.rescan_roms(&storage, &unchanged_listing, true);
    // The US Red Joker is out; the Japanese pair still makes the set.
    assert!(!catalog.roms.read().sf3_checklist(&root).verified[0]);
    assert!(catalog.roms.read().sf3_complete(&root));
    assert_eq!(catalog.roms.read().sf3_checklist(&root).rejected[0][0].reason, Rejection::Checksum);
    assert!(matches!(
        load(&storage, &catalog.roms, Path::new("patches"), red_joker, None, &[]),
        Err(LoadError::MissingRom { .. }),
    ));

    // Two clean copies fill the same slot. A modified copy before or after
    // them remains excluded from the library.
    let early = root.join("a.nds");
    let late = root.join("z.nds");
    storage.write(&early, &retail).unwrap();
    storage.write(&late, &retail).unwrap();
    catalog.rescan_roms(&storage, &storage.list(&roots).await, true);
    assert_eq!(catalog.roms.read().len(), SF3_RELEASES.len());
    assert!(catalog.roms.read().sf3_complete(&root));
    assert!(catalog.roms.read().get(&red_joker) == Some(&retail));
    assert_eq!(catalog.roms.read().sf3_sources()[0].as_ref(), Some(&early));
    storage.remove_file(&early).unwrap();
    catalog.rescan_roms(&storage, &storage.list(&roots).await, true);
    assert_eq!(catalog.roms.read().sf3_sources()[0].as_ref(), Some(&late));
    storage.remove_file(&late).unwrap();

    storage.write(&clean_paths[0], &retail[..retail.len() - 1]).unwrap();
    let mut jp = storage.read(&clean_paths[2]).unwrap();
    jp[0x1e] = 0;
    storage.write(&clean_paths[2], &jp).unwrap();
    let mut jp_black_ace = storage.read(&clean_paths[3]).unwrap();
    jp_black_ace[0x4000] ^= 1;
    storage.write(&clean_paths[3], &jp_black_ace).unwrap();
    storage.write(&root.join("other-copy.nds"), &storage.read(&clean_paths[1]).unwrap()).unwrap();
    catalog.rescan_roms(&storage, &storage.list(&roots).await, true);
    let checklist = catalog.roms.read().sf3_checklist(&root);
    assert_eq!(checklist.verified, [false, true, false, false]);
    assert!(!checklist.complete());
    assert_eq!(checklist.rejected[0][0].reason, Rejection::Checksum);
    assert_eq!(checklist.rejected[2][0].reason, Rejection::Revision(Some(0)));
    assert!(!catalog.roms.read().contains_key(&jp_red_joker));

    storage.write(&clean_paths[0], &retail).unwrap();
    catalog.rescan_roms(&storage, &storage.list(&roots).await, true);
    assert!(matches!(
        load(&storage, &catalog.roms, Path::new("patches"), red_joker, None, &sound_patch),
        Err(LoadError::Mods(_)),
    ));
    for i in [2, 3] {
        storage.write(&clean_paths[i], &std::fs::read(fixtures.join(names[i])).unwrap()).unwrap();
    }
    for name in [
        "Mega Man Star Force - Dragon (USA).nds",
        "Mega Man Star Force 2 - Zerker x Ninja (USA).nds",
    ] {
        storage.write(&root.join(name), &std::fs::read(fixtures.join(name)).unwrap()).unwrap();
    }
    catalog.rescan_roms(&storage, &storage.list(&roots).await, true);
    assert!(catalog.roms.read().sf3_complete(&root));
    assert!(verify_sf3_sources(&storage, &catalog.roms.read().sf3_sources()));
    assert_eq!(older_star_force_found(), [true, true]);
}
