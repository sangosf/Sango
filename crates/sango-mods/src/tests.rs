use crate::footprint::Collision;
use crate::manifest::RomTarget;
use crate::nds::crc16;
use crate::*;
use std::collections::BTreeMap;

const GAME: &str = "TEST_00";

fn target(s: &str) -> RomTarget {
    s.parse().unwrap()
}

fn put(rom: &mut [u8], at: usize, v: u32) {
    rom[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn put16(rom: &mut [u8], at: usize, v: u16) {
    rom[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

/// A tiny but well-formed cart: ARM9 (with footer), two overlays,
/// ARM7, a name table with `a.bin` and `dir/b.bin`, a banner.
fn test_rom() -> Vec<u8> {
    let mut rom = vec![0xffu8; 0x2_0000];
    rom[..0x200].fill(0);
    rom[0xc..0x10].copy_from_slice(b"TEST");
    rom[0x14] = 0;
    let block = |rom: &mut Vec<u8>, at: usize, len: usize, fill: u8| rom[at..at + len].fill(fill);
    // ARM9 + nitrocode footer.
    block(&mut rom, 0x4000, 0x100, 0x99);
    put(&mut rom, 0x4100, 0xdec0_0621);
    put(&mut rom, 0x20, 0x4000);
    put(&mut rom, 0x2c, 0x100);
    // Overlay table: overlays 0 and 1 are files 0 and 1.
    put(&mut rom, 0x50, 0x4200);
    put(&mut rom, 0x54, 0x40);
    for n in 0..2u32 {
        let e = 0x4200 + n as usize * 0x20;
        rom[e..e + 0x20].fill(0);
        put(&mut rom, e, n);
        put(&mut rom, e + 0x18, n);
    }
    block(&mut rom, 0x4400, 0x80, 0x10);
    block(&mut rom, 0x4600, 0x80, 0x11);
    // ARM7.
    block(&mut rom, 0x4800, 0x100, 0x77);
    put(&mut rom, 0x30, 0x4800);
    put(&mut rom, 0x3c, 0x100);
    // Name table.
    let fnt = 0x4a00;
    rom[fnt..fnt + 0x100].fill(0);
    put(&mut rom, fnt, 16);
    put16(&mut rom, fnt + 4, 2);
    put16(&mut rom, fnt + 6, 2);
    put(&mut rom, fnt + 8, 30);
    put16(&mut rom, fnt + 12, 3);
    put16(&mut rom, fnt + 14, 0xf000);
    let root: Vec<u8> = [&[5u8][..], b"a.bin", &[0x83], b"dir", &[0x01, 0xf0], &[0]].concat();
    rom[fnt + 16..fnt + 16 + root.len()].copy_from_slice(&root);
    let sub: Vec<u8> = [&[5u8][..], b"b.bin", &[0]].concat();
    rom[fnt + 30..fnt + 30 + sub.len()].copy_from_slice(&sub);
    put(&mut rom, 0x40, fnt as u32);
    put(&mut rom, 0x44, 0x40);
    // Allocation table.
    let fat = 0x4c00;
    let files = [(0x4400, 0x80), (0x4600, 0x80), (0x5800, 0x300), (0x5c00, 0x10)];
    for (id, (start, len)) in files.iter().enumerate() {
        put(&mut rom, fat + id * 8, *start);
        put(&mut rom, fat + id * 8 + 4, start + len);
    }
    put(&mut rom, 0x48, fat as u32);
    put(&mut rom, 0x4c, (files.len() * 8) as u32);
    // Banner.
    block(&mut rom, 0x4e00, 0x840, 0x00);
    put16(&mut rom, 0x4e00, 1);
    put(&mut rom, 0x68, 0x4e00);
    block(&mut rom, 0x5800, 0x300, 0xaa);
    block(&mut rom, 0x5c00, 0x10, 0xbb);
    put(&mut rom, 0x80, 0x5c10);
    let crc = crc16(&rom[..0x15e]);
    put16(&mut rom, 0x15e, crc);
    rom
}

fn package(raw: &str) -> Package {
    Package::new(Manifest::parse(raw).unwrap())
}

fn patch(name: &str, changes: &str) -> Package {
    package(&format!(
        "format = 1\nkind = \"patch\"\nname = \"{name}\"\nversion = \"1.0.0\"\ntitle = \"{name}\"\ngames = [\"{GAME}\"]\n{changes}"
    ))
}

fn replace(file: &str, with: &str) -> String {
    format!("[[changes]]\ntype = \"replace_file\"\nfile = \"{file}\"\nfrom_package = \"{with}\"\n")
}

fn edit(file: &str, offset: u32, bytes: &str) -> String {
    format!("[[changes]]\ntype = \"edit\"\nfile = \"{file}\"\noffset = {offset}\nbytes = \"{bytes}\"\n")
}

fn with_file(mut p: Package, name: &str, data: Vec<u8>) -> Package {
    p.files.insert(name.into(), data);
    p
}

fn no_roms(_: RomTarget) -> Option<Vec<u8>> {
    None
}

fn run(stack: &[&Package]) -> Result<Built, Error> {
    build(test_rom(), target(GAME), stack, &no_roms)
}

fn file(path: &str) -> Region {
    Region::File(path.into())
}

#[test]
fn the_test_cart_parses() {
    let cart = Cart::parse(test_rom()).unwrap();
    assert_eq!(cart.get(&file("a.bin")).unwrap(), &[0xaa; 0x300][..]);
    assert_eq!(cart.get(&file("dir/b.bin")).unwrap(), &[0xbb; 0x10][..]);
    assert_eq!(cart.get(&Region::Overlay(1)).unwrap(), &[0x11; 0x80][..]);
    assert_eq!(cart.get(&Region::Arm9).unwrap().len(), 0x100);
}

#[test]
fn rebuilding_with_the_same_contents_changes_nothing() {
    let cart = Cart::parse(test_rom()).unwrap();
    let same: BTreeMap<_, _> = cart.regions().map(|r| (r.clone(), cart.get(&r).unwrap().to_vec())).collect();
    assert_eq!(cart.rebuild(&BTreeMap::new()).unwrap(), test_rom());
    assert_eq!(cart.rebuild(&same).unwrap(), test_rom());
}

#[test]
fn a_grown_file_moves_what_follows_and_keeps_everything_else() {
    let big = vec![0x5a; 0x1234];
    let p = with_file(patch("grow", &replace("a.bin", "x")), "x", big.clone());
    let built = run(&[&p]).unwrap();
    let before = Cart::parse(test_rom()).unwrap();
    let after = Cart::parse(built.rom.clone()).unwrap();
    assert_eq!(after.get(&file("a.bin")).unwrap(), &big[..]);
    for region in before.regions().filter(|r| *r != file("a.bin")) {
        assert_eq!(before.get(&region), after.get(&region), "{region} changed");
    }
    // ARM9 footer and header checksum survive.
    assert_eq!(&built.rom[0x4100..0x4104], &0xdec0_0621u32.to_le_bytes());
    assert_eq!(
        u16::from_le_bytes(built.rom[0x15e..0x160].try_into().unwrap()),
        crc16(&built.rom[..0x15e])
    );
    let used = u32::from_le_bytes(built.rom[0x80..0x84].try_into().unwrap()) as usize;
    assert!(used > 0x5c10);
}

#[test]
fn a_shrunk_file_stays_put() {
    let p = with_file(patch("shrink", &replace("a.bin", "x")), "x", vec![1, 2, 3]);
    let rom = run(&[&p]).unwrap().rom;
    let after = Cart::parse(rom).unwrap();
    assert_eq!(after.get(&file("a.bin")).unwrap(), &[1, 2, 3]);
    assert_eq!(after.get(&file("dir/b.bin")).unwrap(), &[0xbb; 0x10][..]);
}

#[test]
fn edits_to_different_bytes_stack() {
    let a = patch("a", &edit("dir/b.bin", 0, "01 02"));
    let b = patch("b", &edit("dir/b.bin", 4, "03"));
    let rom = run(&[&a, &b]).unwrap().rom;
    let got = Cart::parse(rom).unwrap().get(&file("dir/b.bin")).unwrap().to_vec();
    assert_eq!(&got[..5], &[1, 2, 0xbb, 0xbb, 3]);
}

#[test]
fn overlapping_edits_go_by_priority() {
    // `a` is listed first, so it wins where the two overlap.
    let a = patch("a", &edit("dir/b.bin", 0, "01 02"));
    let b = patch("b", &edit("dir/b.bin", 1, "03 04"));
    let got = |stack: &[&Package]| {
        let rom = run(stack).unwrap().rom;
        Cart::parse(rom).unwrap().get(&file("dir/b.bin")).unwrap()[..3].to_vec()
    };
    assert_eq!(got(&[&a, &b]), [1, 2, 4]);
    assert_eq!(got(&[&b, &a]), [1, 3, 4]);
}

#[test]
fn an_overriding_edit_checks_its_original_against_the_cart_before_any_patch() {
    let low = patch("low", &edit("dir/b.bin", 0, "01"));
    let high = patch(
        "high",
        "[[changes]]\ntype = \"edit\"\nfile = \"dir/b.bin\"\noffset = 0\noriginal = \"bb\"\nbytes = \"02\"\n",
    );
    let rom = run(&[&high, &low]).unwrap().rom;
    assert_eq!(Cart::parse(rom).unwrap().get(&file("dir/b.bin")).unwrap()[0], 2);
}

#[test]
fn a_replaced_file_and_an_edit_to_it_go_by_priority() {
    let a = with_file(patch("a", &replace("a.bin", "x")), "x", vec![0; 4]);
    let b = patch("b", &edit("a.bin", 0, "01"));
    // The replacement listed first wins whole; listed second, the edit
    // lands on top of it.
    let first = |stack: &[&Package]| Cart::parse(run(stack).unwrap().rom).unwrap().get(&file("a.bin")).unwrap().to_vec();
    assert_eq!(first(&[&a, &b]), [0, 0, 0, 0]);
    assert_eq!(first(&[&b, &a]), [1, 0, 0, 0]);
}

#[test]
fn a_replacement_keeps_the_changes_below_it_where_it_left_the_bytes_alone() {
    // The clean file, with enough variety for the bytes around a change
    // to count as context.
    let clean: Vec<u8> = (0..0x300u32).map(|i| (i * 7 + i / 3) as u8).collect();
    // The Mod edits two spots; the Patch replaces the file, grown by
    // eight bytes, its own change at 0x200 (past the first spot, on top
    // of the second).
    let mut below = clean.clone();
    below[0x40..0x48].fill(0xee);
    below[0x4c] = 0xee;
    below[0x204..0x206].fill(0xdd);
    let mut replacement = clean.clone();
    replacement[0x200..0x210].fill(0x55);
    replacement.extend_from_slice(&[0x55; 8]);
    let mut got = replacement.clone();
    crate::apply::carry_over(&clean, &below, &mut got);
    // The first spot (two runs, each in the other's context) comes
    // through; the second one is the Patch's.
    let mut expect = replacement.clone();
    expect[0x40..0x48].fill(0xee);
    expect[0x4c] = 0xee;
    assert_eq!(got, expect);

    // A replacement that shifted everything by an insertion at the
    // start keeps nothing from below.
    let mut shifted = vec![0x99u8; 4];
    shifted.extend_from_slice(&clean);
    let mut got = shifted.clone();
    crate::apply::carry_over(&clean, &below, &mut got);
    assert_eq!(got, shifted);

    // A change inside a run of padding isn't carried: padding lines up
    // however the file moved.
    let mut padded = clean.clone();
    padded[0x100..0x180].fill(0);
    let mut below = padded.clone();
    below[0x140] = 1;
    let mut got = padded.clone();
    crate::apply::carry_over(&padded, &below, &mut got);
    assert_eq!(got, padded);
}

#[test]
fn a_patch_replacing_a_file_keeps_the_mods_edits_elsewhere_in_it() {
    // A cart whose `dir/b.bin` has varied bytes (the test cart's is one
    // fill value, which carries nothing).
    let clean: Vec<u8> = (0..0x300u32).map(|i| (i * 13 + i / 5) as u8).collect();
    let setup = with_file(patch("setup", &replace("dir/b.bin", "f")), "f", clean.clone());
    let cart = run(&[&setup]).unwrap().rom;
    let m = package(&format!(
        "format = 1
kind = \"mod\"
name = \"m\"
version = \"1.0.0\"
title = \"m\"
games = [\"{GAME}\"]
{}",
        edit("dir/b.bin", 0x100, "01 02")
    ));
    let mut redrawn = clean.clone();
    redrawn[0x10..0x14].fill(0x77);
    let p = with_file(patch("p", &replace("dir/b.bin", "f")), "f", redrawn.clone());
    let get = |stack: &[&Package]| {
        let rom = build(cart.clone(), target(GAME), stack, &no_roms).unwrap().rom;
        Cart::parse(rom).unwrap().get(&file("dir/b.bin")).unwrap().to_vec()
    };
    let mut expect = redrawn.clone();
    expect[0x100..0x102].copy_from_slice(&[1, 2]);
    assert_eq!(get(&[&m, &p]), expect);
    // Alone, the Patch is just its file.
    assert_eq!(get(&[&p]), redrawn);
}

#[test]
fn resizing_a_binary_collides_with_other_code_changes_but_not_data() {
    let grow = with_file(patch("grow", &replace("arm9", "x")), "x", vec![0; 0x400]);
    let code = patch("code", &edit("overlay/1", 0, "01"));
    let data = patch("data", &edit("a.bin", 0, "01"));
    assert!(matches!(
        run(&[&grow, &code]),
        Err(Error::Conflict { why: Collision::CodeLayout { .. }, .. })
    ));
    assert!(run(&[&grow, &data]).is_ok());
    // Same-size code swaps don't move anything.
    let swap = with_file(patch("swap", &replace("overlay/0", "x")), "x", vec![0; 0x80]);
    assert!(run(&[&swap, &code]).is_ok());
}

#[test]
fn a_resized_overlay_leaves_other_code_free_and_loads_at_its_new_size() {
    let grow = with_file(patch("grow", &replace("overlay/0", "x")), "x", vec![0x22; 0x400]);
    let code = patch("code", &edit("overlay/1", 0, "01"));
    for stack in [[&grow, &code], [&code, &grow]] {
        let cart = Cart::parse(run(&stack).unwrap().rom).unwrap();
        assert_eq!(cart.get(&Region::Overlay(0)).unwrap(), &[0x22; 0x400][..]);
        assert_eq!(cart.get(&Region::Overlay(1)).unwrap()[..2], [0x01, 0x11]);
        assert_eq!(cart.overlay_entry(0).unwrap()[2], 0x400);
        // The other overlay's entry is as it was.
        assert_eq!(cart.overlay_entry(1), Cart::parse(test_rom()).unwrap().overlay_entry(1));
    }
}

#[test]
fn a_resized_compressed_overlay_keeps_its_unpacked_size() {
    let mut rom = test_rom();
    put(&mut rom, 0x4208, 0x500);
    put(&mut rom, 0x421c, 0x0100_0080);
    let grow = with_file(patch("grow", &replace("overlay/0", "x")), "x", vec![0x22; 0x400]);
    let cart = Cart::parse(build(rom, target(GAME), &[&grow], &no_roms).unwrap().rom).unwrap();
    let entry = cart.overlay_entry(0).unwrap();
    assert_eq!((entry[2], entry[7]), (0x500, 0x0100_0400));
}

#[test]
fn resizing_a_data_file_leaves_other_files_free() {
    let a = with_file(patch("a", &replace("a.bin", "x")), "x", vec![0; 0x2000]);
    let b = patch("b", &edit("dir/b.bin", 0, "01"));
    let rom = run(&[&a, &b]).unwrap().rom;
    let cart = Cart::parse(rom).unwrap();
    assert_eq!(cart.get(&file("dir/b.bin")).unwrap()[0], 1);
}

#[test]
fn an_edit_checks_the_original_bytes() {
    let p = patch(
        "p",
        "[[changes]]\ntype = \"edit\"\nfile = \"a.bin\"\noffset = 0\noriginal = \"00\"\nbytes = \"01\"\n",
    );
    assert!(matches!(run(&[&p]), Err(Error::OriginalMismatch { .. })));
}

#[test]
fn an_edit_checks_the_original_hash() {
    let at = file("a.bin");
    let before = Cart::parse(test_rom()).unwrap().get(&at).unwrap()[0];
    let hash = |b: u8| crate::index::sha256_hex(&[b]);
    let changes = |h: String| {
        format!("[[changes]]
type = \"edit\"
file = \"a.bin\"
offset = 0
original_sha256 = \"{h}\"
bytes = \"{:02x}\"
", before ^ 0xff)
    };
    let wrong = patch("p", &changes(hash(before ^ 1)));
    assert!(matches!(run(&[&wrong]), Err(Error::OriginalMismatch { .. })));
    let right = patch("p", &changes(hash(before).to_uppercase()));
    let built = run(&[&right]).unwrap();
    assert_eq!(Cart::parse(built.rom).unwrap().get(&at).unwrap()[0], before ^ 0xff);
    let bad = format!(
        "format = 1
kind = \"patch\"
name = \"p\"
version = \"1.0.0\"
title = \"p\"
games = [\"{GAME}\"]
{}",
        changes("12".into())
    );
    assert!(Manifest::parse(&bad).is_err());
}

#[test]
fn one_mod_at_most_and_it_loads_first() {
    let m = |name: &str| {
        package(&format!(
            "format = 1\nkind = \"mod\"\nname = \"{name}\"\nversion = \"1.0.0\"\ntitle = \"m\"\ngames = [\"{GAME}\"]\n{}",
            edit("arm9", 0, "01")
        ))
    };
    let (a, b) = (m("a"), m("b"));
    assert!(matches!(run(&[&a, &b]), Err(Error::TwoMods(..))));
    let p = patch("p", &edit("arm7", 0, "02"));
    let order = apply::order(&[&p, &a]).unwrap();
    assert_eq!(order[0].manifest.name, "a");
}

#[test]
fn manifests_refuse_what_cant_work() {
    let local_mod = format!(
        "format = 1\nkind = \"mod\"\nname = \"m\"\nversion = \"1.0.0\"\ntitle = \"m\"\nnetplay = \"vanilla\"\ngames = [\"{GAME}\"]\n{}",
        edit("arm9", 0, "01")
    );
    assert!(Manifest::parse(&local_mod).is_err());
    let local_rom_patch = format!(
        "format = 1
kind = \"patch\"
name = \"p\"
version = \"1.0.0\"
title = \"p\"
netplay = \"vanilla\"
games = [\"{GAME}\"]
{}",
        edit("a.bin", 0, "01")
    );
    assert!(Manifest::parse(&local_rom_patch).is_ok());
    let bps_patch = format!(
        "format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\ngames = [\"{GAME}\"]\n[[changes]]\ntype = \"bps\"\npatch = \"x.bps\"\n"
    );
    // A Patch may carry a whole-ROM BPS (it then needs a plain cart).
    assert!(Manifest::parse(&bps_patch).is_ok());
    let both_sources = format!(
        "format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\ngames = [\"{GAME}\"]\n[[changes]]\ntype = \"replace_file\"\nfile = \"a.bin\"\n"
    );
    assert!(Manifest::parse(&both_sources).is_err());
    assert_eq!(Manifest::parse(&patch("p", &edit("a.bin", 0, "01")).manifest.to_toml().unwrap()).unwrap().name, "p");
}

/// Single player's "Faster battle input" on the four real carts, when
/// `SANGO_TEST_ROMS` names a folder holding them (`rj_us.nds`,
/// `ba_us.nds`, `rj_jp.nds`, `ba_jp.nds`): the edit lands on each, only
/// overlay 8 changes, and applying it a second time is refused (the
/// original is gone), not doubled.
#[test]
fn solo_battle_input_on_the_real_carts() {
    let Ok(dir) = std::env::var("SANGO_TEST_ROMS") else {
        eprintln!("SANGO_TEST_ROMS not set, skipping");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let package = builtin::solo_battle_input();
    let ov8: Region = "overlay/8".parse().unwrap();
    for (name, game) in [
        ("rj_us.nds", "CRRE_00"),
        ("ba_us.nds", "CRBE_00"),
        ("rj_jp.nds", "CRRJ_01"),
        ("ba_jp.nds", "CRBJ_01"),
    ] {
        let clean = std::fs::read(dir.join(name)).unwrap();
        let before = Cart::parse(clean.clone()).unwrap();
        let built = build(clean, target(game), &[&package], &no_roms).unwrap();
        let after = Cart::parse(built.rom.clone()).unwrap();
        let Change::Edit { bytes, .. } = package
            .manifest
            .changes
            .iter()
            .find(|c| c.applies_to(target(game)))
            .unwrap()
        else {
            panic!("an edit")
        };
        let want = crate::manifest::parse_hex(bytes).unwrap();
        assert_eq!(&after.get(&ov8).unwrap()[0x3ac..0x3ac + want.len()], &want[..], "{name}");
        for region in before.regions().filter(|r| *r != ov8) {
            assert_eq!(before.get(&region), after.get(&region), "{name}: {region} changed");
        }
        assert!(
            matches!(
                build(built.rom, target(game), &[&package], &no_roms),
                Err(Error::OriginalMismatch { .. })
            ),
            "{name}: applied twice"
        );
    }
}

#[test]
fn built_ins_parse() {
    let all = builtin::all();
    assert_eq!(all[0].manifest.name, "sf3_jp_sound");
    assert_eq!(all[0].manifest.netplay, Netplay::Vanilla);
    let cards = &all[1].manifest;
    assert_eq!(cards.name, "sf3_unobtainable_cards");
    assert!(cards.editor.unobtainable_cards && !cards.changes_rom());
    let us = &all[2].manifest;
    assert_eq!((us.name.as_str(), us.version.to_string().as_str()), ("rnr3_us_sound", "1.0.0"), "the bundled package's name and version");
    assert_eq!(us.netplay, Netplay::Vanilla);
}

/// The real thing, when `SANGO_TEST_ROMS` names a folder holding the
/// four SF3 carts (`rj_us_clean.nds`, `ba_us.nds`, `rj_jp.nds`,
/// `ba_jp.nds`). Skipped otherwise: no game data is in the repo.
#[test]
fn jp_sound_on_the_real_us_carts() {
    let Ok(dir) = std::env::var("SANGO_TEST_ROMS") else {
        eprintln!("SANGO_TEST_ROMS not set, skipping");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    let jp = |t: RomTarget| match t.to_string().as_str() {
        "CRRJ_01" => Some(read("rj_jp.nds")),
        "CRBJ_01" => Some(read("ba_jp.nds")),
        _ => None,
    };
    let sdat = file("datbin/com/sound_data.sdat");
    let jp_sdat = Cart::parse(read("rj_jp.nds")).unwrap().get(&sdat).unwrap().to_vec();
    let sound = &builtin::all()[0];

    for (name, game) in [("rj_us_clean.nds", "CRRE_00"), ("ba_us.nds", "CRBE_00")] {
        let clean = read(name);
        let before = Cart::parse(clean.clone()).unwrap();
        assert_eq!(before.rebuild(&BTreeMap::new()).unwrap(), clean);

        let built = build(clean.clone(), target(game), &[sound], &jp).unwrap();
        assert_eq!(built.rom.len(), clean.len(), "{name}: still fits the cart");
        let after = Cart::parse(built.rom.clone()).unwrap();
        assert_eq!(after.get(&sdat).unwrap(), &jp_sdat[..], "{name}: JP sound in place");
        for region in before.regions().filter(|r| *r != sdat) {
            assert_eq!(before.get(&region), after.get(&region), "{name}: {region} changed");
        }
        // Everything up to the moved files is untouched apart from the
        // header fields the rebuild owns.
        assert_eq!(&built.rom[..0x80], &clean[..0x80]);
        assert_eq!(
            u16::from_le_bytes(built.rom[0x15e..0x160].try_into().unwrap()),
            crc16(&built.rom[..0x15e])
        );
        if let Ok(out) = std::env::var("SANGO_TEST_OUT") {
            std::fs::write(std::path::Path::new(&out).join(format!("{game}_jp_sound.nds")), &built.rom).unwrap();
        }
    }

    // Without a JP cart the patch says what it needs.
    let clean = read("ba_us.nds");
    assert!(matches!(
        build(clean, target("CRBE_00"), &[sound], &no_roms),
        Err(Error::MissingSourceRom { .. })
    ));
}

#[test]
fn a_package_round_trips_through_its_file_and_the_list_vouches_for_it() {
    let p = with_file(patch("packed", &replace("a.bin", "data/new.bin")), "data/new.bin", vec![7; 100]);
    let mut first = std::io::Cursor::new(Vec::new());
    package::write(&p, Some("# hi"), &mut first).unwrap();
    let mut second = std::io::Cursor::new(Vec::new());
    package::write(&p, Some("# hi"), &mut second).unwrap();
    let raw = first.into_inner();
    assert_eq!(raw, second.into_inner(), "packing is reproducible");

    let (back, readme) = package::read(std::io::Cursor::new(&raw)).unwrap();
    assert_eq!(back.manifest, p.manifest);
    assert_eq!(back.files, p.files);
    assert_eq!(readme.as_deref(), Some("# hi"));
    assert_eq!(package::file_name(&back.manifest), "packed-1.0.0.sangomod");

    let entry = index::Entry::describe(&back.manifest, "packed-1.0.0.sangomod".into(), &raw);
    entry.verify(&raw).unwrap();
    entry.matches("packed", &semver::Version::new(1, 0, 0), &back.manifest).unwrap();
    assert!(entry.verify(&raw[1..]).is_err());
    assert!(entry.matches("other", &semver::Version::new(1, 0, 0), &back.manifest).is_err());

    let mut list = index::Index::default();
    list.insert("packed".into(), semver::Version::new(1, 0, 0), entry);
    assert_eq!(index::Index::parse(&list.to_json()).unwrap(), list);

    // A hand-written local list can leave the size and hash out.
    let hand = r#"{"format": 1, "packages": {"packed": {"1.0.0": {
        "kind": "patch", "title": "packed", "games": ["TEST_00"], "path": "packed-1.0.0.sangomod"}}}}"#;
    let hand = index::Index::parse(hand).unwrap();
    hand.entries().next().unwrap().2.verify(&raw).unwrap();
}

#[test]
fn a_package_missing_a_file_it_names_is_refused() {
    let p = patch("broken", &replace("a.bin", "gone.bin"));
    assert!(matches!(
        package::write(&p, None, std::io::Cursor::new(Vec::new())),
        Err(Error::MissingPackageFile { .. })
    ));
}

#[test]
fn netplay_is_written_as_in_tango() {
    let with = |netplay: &str| {
        format!(
            "format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\nnetplay = \"{netplay}\"\ngames = [\"{GAME}\"]\n{}",
            edit("a.bin", 0, "01")
        )
    };
    assert_eq!(Manifest::parse(&with("isolated")).unwrap().netplay, Netplay::Isolated);
    assert_eq!(Manifest::parse(&with("vanilla")).unwrap().netplay, Netplay::Vanilla);
    assert_eq!(
        Manifest::parse(&with("group:sf3_rules")).unwrap().netplay,
        Netplay::Group("sf3_rules".into())
    );
    for bad in ["shared", "local", "group:", "Vanilla"] {
        assert!(Manifest::parse(&with(bad)).is_err(), "{bad}");
    }
    // Leaving it out is isolated, Tango's default.
    assert_eq!(patch("p", &edit("a.bin", 0, "01")).manifest.netplay, Netplay::Isolated);
}

#[test]
fn reload_editor_defaults_to_mods_only() {
    let p = patch("p", &edit("a.bin", 0, "01"));
    assert!(!p.manifest.reloads_editor());
    let with = |extra: &str| {
        Manifest::parse(&format!(
            "format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\ngames = [\"{GAME}\"]\n{}\n[display]\n{extra}\n",
            edit("a.bin", 0, "01")
        ))
        .unwrap()
    };
    assert!(with("reload_editor = true").reloads_editor());
    assert!(with("standard_letters = true").display.standard_letters);
    assert!(Manifest::parse("format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\ngames = [\"TEST_00\"]\n[display]\nnope = 1\n").is_err());
}

#[test]
fn a_new_file_copied_from_the_game_ships_as_a_patch_of_it() {
    // Varied bytes in a.bin, and a new file holding a run of them (at no
    // round offset) between bytes of its own.
    let own: Vec<u8> = (0..0x300u32).map(|i| (i * i * 7 + i / 3) as u8).collect();
    let clean = Cart::parse(test_rom()).unwrap().rebuild(&[(file("a.bin"), own.clone())].into()).unwrap();
    let mut new = vec![9u8; 100];
    new.extend((0..28u8).map(|i| i.wrapping_mul(31)));
    new.extend_from_slice(&own[0x35..0x235]);
    new.extend((0..90u8).map(|i| i ^ 0x5a));
    let edited = Cart::parse(clean.clone())
        .unwrap()
        .with_additions(&[crate::nds::NewFile { path: "dir/c.bin".into(), data: new.clone() }], &[])
        .unwrap();
    let pairs = [crate::diff::Pair { target: target("CRBE_00"), clean, edited }];
    let (package, _) = crate::diff::package("copies", &pairs).unwrap();
    let Change::AddFile { from_package: None, patch: Some(path), patch_of: Some(of), .. } = &package.manifest.changes[0] else {
        panic!("{:?}", package.manifest.changes);
    };
    assert_eq!(of, "a.bin");
    assert!(crate::bps_encode::new_bytes(&package.files[path]).unwrap() < 0x100);
    assert!(crate::diff::check(&package, &pairs).unwrap().is_empty());
    // And through its file.
    let mut raw = std::io::Cursor::new(Vec::new());
    crate::package::write(&package, None, &mut raw).unwrap();
    let (read, _) = crate::package::read(raw).unwrap();
    assert!(crate::diff::check(&read, &pairs).unwrap().is_empty());
}

#[test]
fn the_rom_hash_follows_the_changes_and_not_the_words() {
    let make = |data: Vec<u8>| with_file(patch("p", &replace("a.bin", "x")), "x", data);
    let one = make(vec![1; 8]);
    let mut words = make(vec![1; 8]);
    words.manifest.description = "other words".into();
    words.manifest.authors = vec!["someone".into()];
    words.readme = Some("new".into());
    assert_eq!(one.rom_hash(), words.rom_hash());
    assert_ne!(one.rom_hash(), make(vec![2; 8]).rom_hash());
    assert_ne!(patch("p", &edit("a.bin", 0, "01")).rom_hash(), patch("p", &edit("a.bin", 1, "01")).rom_hash());
    // The same through its file.
    let mut raw = std::io::Cursor::new(Vec::new());
    crate::package::write(&one, None, &mut raw).unwrap();
    assert_eq!(crate::package::read(raw).unwrap().0.rom_hash(), one.rom_hash());
}

#[test]
fn files_and_overlays_can_be_added() {
    let add = |file: &str, with: &str| format!("[[changes]]\ntype = \"add_file\"\nfile = \"{file}\"\nfrom_package = \"{with}\"\n");
    let overlay = "[[changes]]\ntype = \"add_overlay\"\noverlay = 2\nfrom_package = \"ov\"\nram_address = 0x02100000\nbss_size = 0x10\n";
    let p = patch("adds", &format!("{}{}{}{}", add("0.bin", "x"), add("dir/c.bin", "y"), overlay, edit("a.bin", 0, "01")));
    let p = with_file(with_file(with_file(p, "x", vec![1; 10]), "y", vec![2; 20]), "ov", vec![3; 30]);
    let before = Cart::parse(test_rom()).unwrap();
    let rom = run(&[&p]).unwrap().rom;
    assert_eq!(rom.len(), test_rom().len(), "keeps the cart's size");
    let after = Cart::parse(rom).unwrap();
    assert_eq!(after.get(&file("0.bin")).unwrap(), &[1; 10][..]);
    assert_eq!(after.get(&file("dir/c.bin")).unwrap(), &[2; 20][..]);
    assert_eq!(after.get(&Region::Overlay(2)).unwrap(), &[3; 30][..]);
    // Everything that was there still is, and the edit landed after.
    for region in before.regions().filter(|r| *r != file("a.bin")) {
        assert_eq!(before.get(&region), after.get(&region), "{region}");
    }
    assert_eq!(after.get(&file("a.bin")).unwrap()[0], 1);
    // Two packages adding files clash.
    let q = with_file(patch("more", &add("dir/d.bin", "z")), "z", vec![4]);
    assert!(matches!(run(&[&p, &q]), Err(Error::Conflict { why: Collision::FileTable, .. })));
    // Even when they add the same file, the clash names both packages.
    let same = with_file(patch("same", &add("0.bin", "w")), "w", vec![5]);
    assert!(matches!(run(&[&p, &same]), Err(Error::Conflict { why: Collision::FileTable, .. })));
    // An overlay has to take the next id.
    let bad = with_file(
        patch("bad", "[[changes]]\ntype = \"add_overlay\"\noverlay = 7\nfrom_package = \"ov\"\nram_address = 0\n"),
        "ov",
        vec![0],
    );
    assert!(run(&[&bad]).is_err());
}

#[test]
fn diff_turns_rom_edits_into_a_package_that_rebuilds_them() {
    // An edited cart: two bytes of a.bin changed, dir/b.bin grown, a
    // file added, made the way the app would.
    let p = with_file(
        with_file(
            patch(
                "src",
                &format!("{}{}{}", edit("a.bin", 4, "01 02"), replace("dir/b.bin", "big"), "[[changes]]\ntype = \"add_file\"\nfile = \"dir/new.bin\"\nfrom_package = \"n\"\n"),
            ),
            "big",
            vec![9; 0x400],
        ),
        "n",
        vec![7; 5],
    );
    let edited = run(&[&p]).unwrap().rom;
    let pair = diff::Pair {
        target: target(GAME),
        clean: test_rom(),
        edited: edited.clone(),
    };
    let (made, report) = diff::package("made", std::slice::from_ref(&pair)).unwrap();
    assert!(report.not_carried.is_empty());
    let kinds: Vec<&str> = made
        .manifest
        .changes
        .iter()
        .map(|c| match c {
            Change::AddFile { .. } => "add",
            Change::ReplaceFile { .. } => "replace",
            Change::Edit { .. } => "edit",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["add", "replace", "edit"]);
    assert!(diff::check(&made, &[pair]).unwrap().is_empty());
}

#[test]
fn hidden_label_is_written_as_a_display_setting() {
    let with = |value: &str| {
        Manifest::parse(&format!(
            "format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\ngames = [\"{GAME}\"]\n{}\n[display]\nhidden_label = \"{value}\"\n",
            edit("a.bin", 0, "01")
        ))
    };
    assert_eq!(with("japanese").unwrap().display.hidden_label, Some(HiddenLabel::Japanese));
    assert_eq!(with("full_width").unwrap().display.hidden_label.unwrap().text(), "Ｈｉｄｄｅｎ");
    assert_eq!(with("standard").unwrap().display.hidden_label.unwrap().text(), "Hidden");
    assert!(with("Hidden").is_err());
    assert_eq!(patch("q", &edit("a.bin", 0, "01")).manifest.display.hidden_label, None);
}

#[test]
fn a_package_can_refuse_others_by_name() {
    let a = patch("a", &format!("incompatible_with = [\"b\"]\n{}", edit("a.bin", 0, "01")));
    let b = patch("b", &edit("dir/b.bin", 0, "02"));
    let c = patch("c", &edit("dir/b.bin", 1, "03"));
    assert!(matches!(run(&[&a, &b]), Err(Error::Incompatible { .. })));
    // Either order, since the refusal is a's.
    assert!(matches!(run(&[&b, &a]), Err(Error::Incompatible { .. })));
    assert!(run(&[&a, &c]).is_ok());
    let only = patch("o", &format!("only_with = [\"c\"]\n{}", edit("a.bin", 0, "01")));
    assert!(run(&[&only, &c]).is_ok());
    assert!(run(&[&only]).is_ok());
    assert!(matches!(run(&[&only, &b]), Err(Error::Incompatible { .. })));
    // A name that can't be a package's is refused when read.
    let bad = format!(
        "format = 1\nkind = \"patch\"\nname = \"x\"\nversion = \"1.0.0\"\ntitle = \"x\"\ngames = [\"{GAME}\"]\nincompatible_with = [\"Bad Name\"]\n{}",
        edit("a.bin", 0, "01")
    );
    assert!(Manifest::parse(&bad).is_err());
}

#[test]
fn a_package_may_only_change_the_editor() {
    let raw = format!(
        "format = 1\nkind = \"patch\"\nname = \"e\"\nversion = \"1.0.0\"\ntitle = \"e\"\ngames = [\"{GAME}\"]\n[editor]\nunobtainable_cards = true\n"
    );
    let m = Manifest::parse(&raw).unwrap();
    assert!(!m.changes_rom());
    assert!(m.reloads_editor());
    assert!(m.editor.unobtainable_cards && m.editor.version_exclusive_cards);
    let e = package(&raw);
    assert_eq!(run(&[&e]).unwrap().rom, test_rom());
    // Each package loosens what the editor allows.
    let any = crate::Editor { version_exclusive_cards: false, ..Default::default() };
    let merged = m.editor.merge(any);
    assert!(merged.unobtainable_cards && !merged.version_exclusive_cards);
    // Nothing at all is still refused, and so is an unknown rule.
    assert!(Manifest::parse(&raw.replace("[editor]\nunobtainable_cards = true\n", "")).is_err());
    assert!(Manifest::parse(&raw.replace("unobtainable_cards", "nope")).is_err());
}

#[test]
fn card_types_are_read_checked_and_merged() {
    let with = |rule: &str| {
        format!(
            "format = 1
kind = \"patch\"
name = \"e\"
version = \"1.0.0\"
title = \"e\"
games = [\"{GAME}\"]
[[editor.card_types]]
{rule}
"
        )
    };
    let example_type = "name = \"Example Type\"
color = \"#3a5a8c\"
strip = true
folder_limit = 3
copies = true
def_reg = true
tag = true
when = { byte = 0, in = [0x01, 0x05, 0x09, 0x0D, 0x11, 0x15] }";
    // A card type alone is an editor change.
    let m = Manifest::parse(&with(example_type)).unwrap();
    assert!(!m.changes_rom() && m.reloads_editor());
    let t = &m.editor.card_types[0];
    assert_eq!(t.name, "Example Type");
    assert_eq!(t.rgb(), Ok(Some([0x3a, 0x5a, 0x8c])));
    assert_eq!((t.strip, t.folder_limit, t.copies, t.def_reg, t.tag), (true, Some(3), true, true, true));
    let when = t.when.as_ref().unwrap();
    assert_eq!((when.byte, when.mask), (0, 0xff));
    assert_eq!(when.values, [0x01, 0x05, 0x09, 0x0d, 0x11, 0x15]);
    // Written back as it was read.
    assert_eq!(Manifest::parse(&m.to_toml().unwrap()).unwrap().editor, m.editor);

    // Only a name and a match are needed; the rest are off.
    let bare = Manifest::parse(&with("name = \"Plain\"
when = { byte = 0, mask = 3, in = [2] }")).unwrap();
    let t = &bare.editor.card_types[0];
    assert_eq!((t.rgb(), t.strip, t.folder_limit, t.copies, t.when.as_ref().unwrap().mask), (Ok(None), false, None, false, 3));

    for bad in [
        example_type.replace("#3a5a8c", "#3a5a8"),
        example_type.replace("#3a5a8c", "blue"),
        example_type.replace("byte = 0", "byte = 16"),
        example_type.replace("in = [0x01, 0x05, 0x09, 0x0D, 0x11, 0x15]", "in = []"),
        example_type.replace("folder_limit = 3", "folder_limit = 0"),
        example_type.replace("name = \"Example Type\"", "name = \" \""),
        example_type.replace("tag = true", "tags = true"),
    ] {
        assert!(Manifest::parse(&with(&bad)).is_err(), "{bad}");
    }

    // Two packages' types are both kept; the first wins a shared name.
    let merged = m.editor.clone().merge(bare.editor.clone()).merge(m.editor.clone());
    let names: Vec<_> = merged.card_types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Example Type", "Plain"]);
}

/// Single player's touch read on the four real carts, when
/// `SANGO_TEST_ROMS` names a folder holding them: the edit lands on each,
/// only the ARM9 binary changes, and applying it a second time is refused.
#[test]
fn solo_touch_input_on_the_real_carts() {
    let Ok(dir) = std::env::var("SANGO_TEST_ROMS") else {
        eprintln!("SANGO_TEST_ROMS not set, skipping");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let package = builtin::solo_touch_input();
    let arm9: Region = "arm9".parse().unwrap();
    for (name, game, offset) in [
        ("rj_us.nds", "CRRE_00", 0x1b508usize),
        ("ba_us.nds", "CRBE_00", 0x1b508),
        ("rj_jp.nds", "CRRJ_01", 0x1b4bc),
        ("ba_jp.nds", "CRBJ_01", 0x1b4bc),
    ] {
        let clean = std::fs::read(dir.join(name)).unwrap();
        let before = Cart::parse(clean.clone()).unwrap();
        let built = build(clean, target(game), &[&package], &no_roms).unwrap();
        let after = Cart::parse(built.rom.clone()).unwrap();
        let Change::Edit { bytes, .. } = package
            .manifest
            .changes
            .iter()
            .find(|c| c.applies_to(target(game)))
            .unwrap()
        else {
            panic!("an edit")
        };
        let want = crate::manifest::parse_hex(bytes).unwrap();
        assert_eq!(want.len(), 0x184, "{name}");
        assert_eq!(&after.get(&arm9).unwrap()[offset..offset + want.len()], &want[..], "{name}");
        for region in before.regions().filter(|r| *r != arm9) {
            assert_eq!(before.get(&region), after.get(&region), "{name}: {region} changed");
        }
        assert!(
            matches!(
                build(built.rom, target(game), &[&package], &no_roms),
                Err(Error::OriginalMismatch { .. })
            ),
            "{name}: applied twice"
        );
    }
}

#[test]
fn a_startup_button_is_noted_in_the_image_and_in_the_hash() {
    let with = |button: &str| {
        let manifest = Manifest::parse(&format!(
            "format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\ngames = [\"{GAME}\"]\n{}\n[startup]\npress = \"{button}\"\n",
            edit("a.bin", 0, "01")
        ));
        manifest.map(Package::new)
    };
    let (plain, a, start) = (patch("p", &edit("a.bin", 0, "01")), with("a").unwrap(), with("start").unwrap());
    assert!(with("z").is_err());
    assert_ne!(plain.rom_hash(), a.rom_hash());
    assert_ne!(a.rom_hash(), start.rom_hash());
    // Only the note differs, and only when a button is set.
    let mut rom = vec![0xaa; 0x4000];
    crate::apply::note_startup(&mut rom, 0);
    assert!(rom.iter().all(|b| *b == 0xaa));
    crate::apply::note_startup(&mut rom, a.manifest.startup.press.unwrap().bit());
    assert_eq!(&rom[crate::apply::STARTUP_NOTE..][..10], b"SANGOKEY\x01\x00");
    // On its own it is still part of a match, so an opponent gets it.
    let alone = Manifest::parse(&format!(
        "format = 1\nkind = \"patch\"\nname = \"p\"\nversion = \"1.0.0\"\ntitle = \"p\"\ngames = [\"{GAME}\"]\n[startup]\npress = \"a\"\n"
    ));
    assert!(alone.unwrap().changes_rom());
    // A package written again keeps it.
    assert_eq!(Manifest::parse(&a.manifest.to_toml().unwrap()).unwrap(), a.manifest);
}
