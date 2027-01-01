//! Making a package from ROM edits, inside Sango: the player's edited
//! ROMs against the clean ones already imported, diffed
//! ([`sango_mods::diff`]), checked, packed and added to the local mod
//! list, so the next rescan offers it. What `sango_mod diff` + `pack` +
//! `index` do by hand.

use crate::config::Config;
use crate::rom::GameRef;
use crate::mods::{Kind, ModKey, Netplay, Source};
use crate::rom::Scanner;
use crate::storage::Storage;
use std::path::{Path, PathBuf};
use sango_mods::index::{Entry, Index};
use sango_mods::Change;

/// What the player filled in.
#[derive(Debug, Clone)]
pub struct Request {
    pub roms: Vec<PathBuf>,
    pub name: String,
    pub version: String,
    pub kind: Kind,
    pub title: String,
    pub description: String,
    pub authors: Vec<String>,
    pub netplay: Netplay,
    /// The versions an editor-only package (no edited ROM) is for.
    pub games: Vec<GameRef>,
    pub source: Option<String>,
    pub incompatible_with: Vec<String>,
    pub only_with: Vec<String>,
    /// A Mod: the lobby shows the game's version before the match.
    pub reveal_version: bool,
    pub display: sango_mods::Display,
    pub editor: sango_mods::Editor,
    /// The button that closes a screen shown before the game.
    pub startup: sango_mods::Startup,
    pub readme: Option<String>,
    /// What this version changed (CHANGELOG.md).
    pub changelog: Option<String>,
    /// The package the form started from. With no edited ROM picked,
    /// its changes and files are kept as they are, so its details and
    /// rules can be changed without the edited ROMs.
    pub base: Option<std::sync::Arc<sango_mods::Package>>,
}

/// What came out.
#[derive(Debug, Clone)]
pub struct Made {
    pub key: ModKey,
    pub file: PathBuf,
    /// The same name and version was there already, and this replaced it.
    pub replaced: bool,
    /// It went in the mod list (only the default local one is written
    /// to; otherwise it's a loose package in the mods folder).
    pub listed: bool,
    pub edits: usize,
    pub replaced_files: usize,
    pub added_files: usize,
    /// Differences the package can't carry (header, banner, an
    /// overlay's load address).
    pub not_carried: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}: {1}")]
    Read(PathBuf, String),
    #[error("{0} isn't a DS ROM")]
    NotARom(PathBuf),
    #[error("{0} isn't a version Sango supports")]
    Unsupported(PathBuf),
    #[error("the clean {0} ROM isn't imported")]
    NoCleanRom(String),
    #[error("two ROMs of {0}")]
    SameVersionTwice(String),
    #[error("{0} is the same as the clean ROM")]
    NoDifferences(PathBuf),
    #[error("no edited ROM picked")]
    NoRoms,
    #[error("{0} isn't a version number like 1.0.0")]
    BadVersion(String),
    #[error("the package wouldn't rebuild: {0}")]
    WouldNotRebuild(String),
    #[error("{0}: {1}")]
    Write(PathBuf, String),
    #[error(transparent)]
    Build(#[from] sango_mods::Error),
}

/// The game an edited ROM is: by its header's code and revision, or,
/// when the edit changed the revision byte (the English translation
/// does), the one supported revision with that code.
pub fn identify(header: &[u8]) -> Option<GameRef> {
    let code: &[u8; 4] = header.get(0xc..0x10)?.try_into().ok()?;
    let revision = *header.get(0x1e)?;
    crate::game::find_by_rom_info(code, revision).or_else(|| {
        let mut same_code = crate::game::GAMES
            .iter()
            .copied()
            .filter(|g| g.rom_code_and_revision().0 == code);
        match (same_code.next(), same_code.next()) {
            (Some(g), None) => Some(g),
            _ => None,
        }
    })
}

/// A package name from a title: lowercase letters, digits and `_`, with
/// the naming rule's prefix (`rnr3_` when every ROM is Japanese, `sf3_`
/// otherwise) unless it already has one.
pub fn suggest_name(title: &str, games: &[GameRef]) -> String {
    let mut body = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            body.push(c.to_ascii_lowercase());
        } else if !body.ends_with('_') && !body.is_empty() {
            body.push('_');
        }
    }
    let body = body.trim_end_matches('_');
    let japanese = !games.is_empty() && games.iter().all(|g| g.rom_code_and_revision().0[3] == b'J');
    let prefix = if japanese { "rnr3_" } else { "sf3_" };
    if body.is_empty() {
        return format!("{prefix}my_patch");
    }
    if body.starts_with("rnr3_") || body.starts_with("sf3_") {
        return body.to_owned();
    }
    format!("{prefix}{body}")
}

fn read_rom(storage: &dyn Storage, path: &Path) -> Result<Vec<u8>, Error> {
    let raw = storage.read(path).map_err(|e| Error::Read(path.to_path_buf(), e.to_string()))?;
    if raw.len() < 0x200 {
        return Err(Error::NotARom(path.to_path_buf()));
    }
    Ok(raw)
}

/// Diff, check, pack, write and list. Blocking: it reads and rebuilds
/// whole ROMs.
pub fn make(
    storage: &dyn Storage,
    roms: &Scanner,
    config: &Config,
    lang: &unic_langid::LanguageIdentifier,
    request: &Request,
) -> Result<Made, Error> {
    let base = request
        .base
        .as_deref()
        .filter(|b| request.roms.is_empty() && !b.manifest.changes.is_empty());
    if request.roms.is_empty() && request.games.is_empty() && base.is_none() {
        return Err(Error::NoRoms);
    }
    let version = semver::Version::parse(request.version.trim())
        .map_err(|_| Error::BadVersion(request.version.clone()))?;
    let mut pairs = Vec::new();
    let mut seen = Vec::new();
    for path in &request.roms {
        let edited = read_rom(storage, path)?;
        let game = identify(&edited).ok_or_else(|| Error::Unsupported(path.clone()))?;
        let label = crate::game::display_name(lang, game);
        if seen.contains(&game) {
            return Err(Error::SameVersionTwice(label));
        }
        seen.push(game);
        let clean = roms.read().get(&game).cloned().ok_or(Error::NoCleanRom(label))?;
        if clean == edited {
            return Err(Error::NoDifferences(path.clone()));
        }
        pairs.push(sango_mods::diff::Pair {
            target: crate::mods::target(game),
            clean,
            edited,
        });
    }

    // No edited ROM, starting from a package that changes the game: its
    // changes, files and versions, rebuilt with the form's details.
    let (mut package, report) = if let Some(base) = base {
        let mut package = sango_mods::Package::new(base.manifest.clone());
        package.files = base.files.clone();
        (package, sango_mods::diff::Report::default())
    // No edited ROM: a package of rules only, for the versions picked.
    } else if pairs.is_empty() {
        let mut games: Vec<_> = request.games.iter().map(|g| crate::mods::target(*g)).collect();
        games.dedup();
        let manifest = sango_mods::Manifest {
            format: sango_mods::manifest::FORMAT,
            kind: request.kind,
            name: request.name.clone(),
            version: version.clone(),
            title: String::new(),
            description: String::new(),
            authors: Vec::new(),
            source: None,
            netplay: Netplay::Isolated,
            games,
            incompatible_with: Vec::new(),
            only_with: Vec::new(),
            reveal_version: false,
            changes: Vec::new(),
            display: Default::default(),
            editor: Default::default(),
            startup: Default::default(),
        };
        (sango_mods::Package::new(manifest), sango_mods::diff::Report::default())
    } else {
        sango_mods::diff::package(&request.name, &pairs)?
    };
    {
        let m = &mut package.manifest;
        m.kind = request.kind;
        m.version = version.clone();
        m.title = if request.title.trim().is_empty() {
            request.name.clone()
        } else {
            request.title.trim().to_owned()
        };
        m.description = request.description.trim().to_owned();
        m.authors = request.authors.clone();
        m.netplay = request.netplay.clone();
        m.source = request.source.clone().filter(|s| !s.trim().is_empty());
        m.incompatible_with = request.incompatible_with.clone();
        m.only_with = request.only_with.clone();
        m.reveal_version = request.reveal_version && request.kind == sango_mods::Kind::Mod;
        m.display = request.display;
        m.editor = request.editor.clone();
        m.startup = request.startup;
        m.validate()?;
    }
    let wrong = sango_mods::diff::check(&package, &pairs)?;
    if !wrong.is_empty() {
        return Err(Error::WouldNotRebuild(wrong.join(", ")));
    }

    package.changelog = request.changelog.clone().filter(|c| !c.trim().is_empty());
    let mut raw = std::io::Cursor::new(Vec::new());
    let readme = request.readme.as_deref().filter(|r| !r.trim().is_empty());
    sango_mods::package::write(&package, readme, &mut raw)?;
    let raw = raw.into_inner();
    let dir = config.mods_path();
    let file_name = sango_mods::package::file_name(&package.manifest);
    let file = dir.join(&file_name);
    let replaced = storage.is_file(&file);
    storage.create_dir_all(&dir).map_err(|e| Error::Write(dir.clone(), e.to_string()))?;
    crate::storage::write_atomic(storage, &file, &raw).map_err(|e| Error::Write(file.clone(), e.to_string()))?;

    // The default list lives in the mods folder: add it there, so it's
    // listed like any other. Any other list is the player's own to edit;
    // the loose file is still found.
    let default_list = dir.join(sango_mods::index::FILE_NAME);
    let listed = Source::from_setting(config) == Source::Local(default_list.clone());
    if listed {
        let mut index = match crate::storage::read_opt(storage, &default_list) {
            Ok(Some(raw)) => Index::parse(&String::from_utf8_lossy(&raw))?,
            _ => Index::default(),
        };
        index.insert(
            package.manifest.name.clone(),
            version.clone(),
            Entry::describe(&package.manifest, file_name, &raw),
        );
        crate::storage::write_atomic(storage, &default_list, index.to_json().as_bytes())
            .map_err(|e| Error::Write(default_list.clone(), e.to_string()))?;
    }

    let count = |f: fn(&Change) -> bool| package.manifest.changes.iter().filter(|c| f(c)).count();
    Ok(Made {
        key: (package.manifest.name.clone(), version),
        file,
        replaced,
        listed,
        edits: count(|c| matches!(c, Change::Edit { .. })),
        replaced_files: count(|c| matches!(c, Change::ReplaceFile { .. })),
        added_files: count(|c| matches!(c, Change::AddFile { .. } | Change::AddOverlay { .. })),
        not_carried: report.not_carried,
    })
}

#[cfg(all(test, feature = "gamesupport-sf3"))]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_prefix_rule() {
        let rj_jp = crate::game::find_by_rom_info(b"CRRJ", 1).unwrap();
        let ba_us = crate::game::find_by_rom_info(b"CRBE", 0).unwrap();
        assert_eq!(suggest_name("Faster Custom Screen!", &[rj_jp]), "rnr3_faster_custom_screen");
        assert_eq!(suggest_name("Faster Custom Screen", &[rj_jp, ba_us]), "sf3_faster_custom_screen");
        assert_eq!(suggest_name("sf3_mine", &[rj_jp]), "sf3_mine");
        assert_eq!(suggest_name("  ", &[]), "sf3_my_patch");
    }

    #[test]
    fn an_edited_revision_byte_still_finds_the_game() {
        let mut header = vec![0u8; 0x200];
        header[0xc..0x10].copy_from_slice(b"CRBJ");
        header[0x1e] = 0;
        let game = identify(&header).unwrap();
        assert_eq!(game.rom_code_and_revision(), (b"CRBJ", 1));
        header[0xc..0x10].copy_from_slice(b"XXXX");
        assert!(identify(&header).is_none());
    }

    /// The real thing, when `SANGO_TEST_ROMS` names a folder with the
    /// clean `rj_jp.nds` and `SANGO_TEST_EDITED` an edited copy of it
    /// (the English translation, say): a package lands in the mods
    /// folder and the list, the catalog finds it after a scan, and saving
    /// again replaces it.
    #[test]
    fn makes_a_listed_package_from_a_real_edit() {
        let (Ok(dir), Ok(edited)) = (std::env::var("SANGO_TEST_ROMS"), std::env::var("SANGO_TEST_EDITED")) else {
            eprintln!("SANGO_TEST_ROMS / SANGO_TEST_EDITED not set, skipping");
            return;
        };
        let _turn = crate::mods::SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let rj_jp = crate::game::find_by_rom_info(b"CRRJ", 1).unwrap();
        let clean = std::fs::read(Path::new(&dir).join("rj_jp.nds")).unwrap();
        let storage = crate::test_support::Memory::default();
        let edited_path = PathBuf::from("/edits/edited.nds");
        storage.write(&edited_path, &std::fs::read(edited).unwrap()).unwrap();
        let roms = Scanner::new();
        roms.rescan(|| Some(crate::rom::Library::with_games([(rj_jp, clean)])));
        let config = Config {
            data_path: PathBuf::from("/data"),
            ..Config::default()
        };
        let request = Request {
            roms: vec![edited_path],
            name: "rnr3_test_edit".into(),
            version: "1.0.0".into(),
            kind: Kind::Patch,
            title: "Test edit".into(),
            description: "A test.".into(),
            authors: vec!["Me".into()],
            netplay: Netplay::Isolated,
            games: Vec::new(),
            source: None,
            incompatible_with: Vec::new(),
            only_with: Vec::new(),
            reveal_version: false,
            display: Default::default(),
            editor: Default::default(),
            startup: sango_mods::Startup { press: Some(sango_mods::Button::A) },
            readme: Some("# Test".into()),
            changelog: Some("- First".into()),
            base: None,
        };
        let lang: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
        let made = make(&storage, &roms, &config, &lang, &request).unwrap();
        eprintln!("{made:?}");
        assert!(made.listed && !made.replaced);
        assert!(made.edits + made.replaced_files + made.added_files > 0);
        let list = storage.read(&config.mods_path().join(sango_mods::index::FILE_NAME)).unwrap();
        assert!(String::from_utf8_lossy(&list).contains("rnr3_test_edit"));
        let listing = crate::storage::Listing::new(vec![]);
        assert!(crate::mods::scan(&storage, &config, &listing).is_empty());
        let found = crate::mods::find("rnr3_test_edit", &semver::Version::new(1, 0, 0)).unwrap();
        assert_eq!(found.manifest.title, "Test edit");
        assert_eq!(found.manifest.startup, request.startup);
        assert!(make(&storage, &roms, &config, &lang, &request).unwrap().replaced);
        assert_eq!(found.readme.as_deref(), Some("# Test"));
        assert_eq!(found.changelog.as_deref(), Some("- First"));
    }

    #[test]
    fn a_rules_only_package_needs_no_rom() {
        let storage = crate::test_support::Memory::default();
        let roms = Scanner::new();
        let config = Config {
            data_path: PathBuf::from("/data"),
            ..Config::default()
        };
        let rj_us = crate::game::find_by_rom_info(b"CRRE", 0).unwrap();
        let mut request = Request {
            roms: Vec::new(),
            name: "sf3_rules".into(),
            version: "1.0.0".into(),
            kind: Kind::Patch,
            title: "Rules".into(),
            description: String::new(),
            authors: Vec::new(),
            netplay: Netplay::Vanilla,
            games: vec![rj_us],
            source: None,
            incompatible_with: Vec::new(),
            only_with: Vec::new(),
            reveal_version: false,
            display: Default::default(),
            editor: sango_mods::Editor { version_exclusive_cards: false, ..Default::default() },
            startup: Default::default(),
            readme: None,
            changelog: None,
            base: None,
        };
        let lang: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
        let made = make(&storage, &roms, &config, &lang, &request).unwrap();
        assert_eq!(made.edits + made.replaced_files + made.added_files, 0);
        // Nothing at all to make.
        request.editor = Default::default();
        assert!(make(&storage, &roms, &config, &lang, &request).is_err());
    }

    /// Starting from a package that changes the game, with no edited ROM:
    /// its changes and files stay, the form's details and rules replace
    /// its own, and it's written over itself.
    #[test]
    fn a_package_rebuilds_without_its_roms() {
        let storage = crate::test_support::Memory::default();
        let roms = Scanner::new();
        let config = Config {
            data_path: PathBuf::from("/data"),
            ..Config::default()
        };
        let raw = "format = 1
kind = \"mod\"
name = \"rnr3_base\"
version = \"1.0.0\"
title = \"Base\"
games = [\"CRRJ_01\"]
[[changes]]
type = \"add_file\"
file = \"datbin/new.bin\"
from_package = \"files/new.bin\"
";
        let mut base = sango_mods::Package::new(sango_mods::Manifest::parse(raw).unwrap());
        base.files.insert("files/new.bin".into(), vec![1, 2, 3]);
        let base = std::sync::Arc::new(base);
        let card_types = vec![sango_mods::CardType {
            name: "Example Type".into(),
            color: Some("#5a7ab0".into()),
            strip: true,
            separate_class: false,
            folder_limit: Some(3),
            copies: true,
            copy_limit: Some(2),
            def_reg: true,
            tag: true,
            color_order: None,
            brother_roulette: false,
            ids: vec![sango_mods::CardId(0x1a2)],
            when: Some(sango_mods::CardMatch { byte: 0, mask: 0xff, values: vec![2] }),
        }];
        let request = Request {
            roms: Vec::new(),
            name: "rnr3_base".into(),
            version: "1.0.0".into(),
            kind: Kind::Mod,
            title: "Base, recolored".into(),
            description: String::new(),
            authors: Vec::new(),
            netplay: Netplay::Isolated,
            games: Vec::new(),
            source: None,
            incompatible_with: Vec::new(),
            only_with: Vec::new(),
            reveal_version: false,
            display: Default::default(),
            editor: sango_mods::Editor { card_types: card_types.clone(), ..Default::default() },
            startup: sango_mods::Startup { press: Some(sango_mods::Button::Start) },
            readme: None,
            changelog: None,
            base: Some(base.clone()),
        };
        let lang: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
        let made = make(&storage, &roms, &config, &lang, &request).unwrap();
        assert_eq!(made.added_files, 1);
        let (written, _) = sango_mods::package::read(std::io::Cursor::new(storage.read(&made.file).unwrap())).unwrap();
        assert_eq!(written.manifest.changes, base.manifest.changes);
        assert_eq!(written.manifest.games, base.manifest.games);
        assert_eq!(written.files, base.files);
        assert_eq!(written.manifest.title, "Base, recolored");
        assert_eq!(written.manifest.editor.card_types, card_types);
        assert_eq!(written.manifest.startup, request.startup);
        // An edited ROM picked still wins: without the clean one it fails.
        let mut with_rom = request.clone();
        with_rom.roms = vec![PathBuf::from("/missing.nds")];
        assert!(make(&storage, &roms, &config, &lang, &with_rom).is_err());
    }
}
