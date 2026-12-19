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
    // The quick recheck, with dates the in-memory store doesn't keep.
    let sources = catalog.roms.read().sf3_sources();
    let dated = |changed: Option<&Path>| {
        Listing::new(
            listing
                .entries()
                .iter()
                .map(|e| crate::storage::Entry {
                    modified: Some(if Some(e.path.as_path()) == changed { 2 } else { 1 }),
                    ..e.clone()
                })
                .collect(),
        )
    };
    assert!(verify_sf3_sources_if_changed(&storage, &sources, &dated(None)));

    let red_joker = crate::game::find_by_rom_info(b"CRRE", 0).unwrap();
    let jp_red_joker = crate::game::find_by_rom_info(b"CRRJ", 1).unwrap();
    let retail = storage.read(&clean_paths[0]).unwrap();
    let mut modified = retail.clone();
    modified[0x4000] ^= 1;
    let sound_patch = [("sf3_jp_sound".to_owned(), semver::Version::new(1, 0, 0))];
    let patched = load(&catalog.roms, red_joker, &sound_patch).unwrap();
    assert!(patched != retail);
    assert!(catalog.roms.read().get(&red_joker) == Some(&retail));

    storage.write(&clean_paths[0], &modified).unwrap();
    let unchanged_listing = storage.list(&roots).await;
    assert_eq!(unchanged_listing, listing);
    assert!(!verify_sf3_sources(&storage, &catalog.roms.read().sf3_sources()));
    // Same size and date: the quick recheck doesn't read it (its one miss).
    assert!(verify_sf3_sources_if_changed(&storage, &sources, &dated(None)));
    // A new date has it read again, and once a check fails nothing is
    // taken on trust.
    assert!(!verify_sf3_sources_if_changed(
        &storage,
        &sources,
        &dated(Some(&clean_paths[0]))
    ));
    assert!(!verify_sf3_sources_if_changed(&storage, &sources, &dated(None)));
    catalog.rescan_roms(&storage, &unchanged_listing, true);
    // The US Red Joker is out; the Japanese pair still makes the set.
    assert!(!catalog.roms.read().sf3_checklist(&root).verified[0]);
    assert!(catalog.roms.read().sf3_complete(&root));
    assert_eq!(catalog.roms.read().sf3_checklist(&root).rejected[0][0].reason, Rejection::Checksum);
    assert!(matches!(
        load(&catalog.roms, red_joker, &[]),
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
        load(&catalog.roms, red_joker, &sound_patch),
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

/// The recheck before each ROM use hashes the file as it reads it; it
/// must give the whole-image check's answer, however the reads split up.
#[test]
fn file_check_matches_the_whole_image_check() {
    /// Hands out at most `step` bytes a read, with an `Interrupted`
    /// error before each one.
    struct Trickle<'a>(&'a [u8], usize, bool);
    impl std::io::Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.2 = !self.2;
            if self.2 {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            let n = buf.len().min(self.1).min(self.0.len());
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }
    let mut image: Vec<u8> = (0..(1u32 << 20) + 77).map(|i| (i * 7 + i / 251) as u8).collect();
    image[0x0c..0x10].copy_from_slice(b"TEST");
    image[0x1e] = 1;
    let sha1: &'static str = format!("{:x}", Sha1::digest(&image)).leak();
    let release = Sf3Release {
        code: b"TEST",
        revision: 1,
        sha1,
    };
    let mut cases = vec![
        image.clone(),
        image[..0x1e].to_vec(),
        image[..0x1f].to_vec(),
        image[..image.len() - 1].to_vec(),
        [&image[..], &[0]].concat(),
    ];
    for at in [0x0c, 0x1e, 0x1f, 0x4000, 1 << 20, image.len() - 1] {
        let mut changed = image.clone();
        changed[at] ^= 1;
        cases.push(changed);
    }
    for (i, bytes) in cases.iter().enumerate() {
        let whole = release.verify(bytes).is_ok();
        assert_eq!(whole, i == 0, "case {i}");
        assert_eq!(release.verify_file(&bytes[..]), whole, "case {i}");
        for step in [7, 0x1f, 4096, 1 << 21] {
            assert_eq!(
                release.verify_file(Trickle(bytes, step, false)),
                whole,
                "case {i}, {step} bytes a read"
            );
        }
    }
}
