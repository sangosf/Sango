//! Exercise replay preparation without emulating or needing a real ROM.

use super::*;
use crate::{game, rom};

struct Fixture {
    roms: rom::Scanner,
    games: [rom::GameRef; 2],
    metadata: sango_replay::Metadata,
}

impl Fixture {
    fn new() -> Self {
        let games = [
            game::find_by_rom_info(b"CRRE", 0).unwrap(),
            game::find_by_rom_info(b"CRBE", 0).unwrap(),
        ];
        let roms = rom::Scanner::new();
        roms.rescan(|| Some(rom::Library::with_games([(games[0], b"rom".to_vec()), (games[1], b"rom".to_vec())])));
        let side = |game: rom::GameRef| {
            Some(sango_replay::metadata::Side {
                game_info: Some(sango_replay::metadata::GameInfo {
                    rom_family: game.family.id.into(),
                    rom_variant: game.variant as u32,
                    sim_version: game.pvp.sim_version(),
                    patch: None,
                    mods: Vec::new(),
                }),
                ..Default::default()
            })
        };
        let metadata = sango_replay::Metadata {
            p1_side: side(games[0]),
            p2_side: side(games[1]),
            ..Default::default()
        };
        Self { roms, games, metadata }
    }

    fn info(&mut self, player: u8) -> &mut sango_replay::metadata::GameInfo {
        let side = if player == 0 {
            &mut self.metadata.p1_side
        } else {
            &mut self.metadata.p2_side
        };
        side.as_mut().unwrap().game_info.as_mut().unwrap()
    }

    /// Record a Sango package `name` `version` for `player`.
    fn package(&mut self, player: u8, name: &str, version: &str) {
        self.info(player).mods.push(sango_replay::metadata::game_info::Patch {
            name: name.into(),
            version: version.into(),
        });
    }

    fn resolve(&self) -> Result<ResolvedRoms, ResolveError> {
        resolve_roms(&self.roms, &self.metadata)
    }
}

#[test]
fn resolves_in_absolute_seat_order_without_mutating_the_library() {
    let fixture = Fixture::new();
    let mut resolved = fixture.resolve().unwrap();
    assert_eq!(resolved.games, fixture.games);
    resolved.roms[0][0] = b'X';
    assert_eq!(fixture.roms.read()[&fixture.games[0]], b"rom");
    assert_eq!(resolved.roms[1], b"rom");
}

#[test]
fn refuses_a_tango_patch() {
    let mut fixture = Fixture::new();
    fixture.info(0).patch = Some(sango_replay::metadata::game_info::Patch {
        name: "test".into(),
        version: "1.0.0".into(),
    });
    assert!(matches!(fixture.resolve(), Err(ResolveError::TangoPatch { player: 1, .. })));
}

#[test]
fn missing_recorded_package_does_not_fall_back_to_the_clean_rom() {
    let mut fixture = Fixture::new();
    fixture.package(0, "sango_test_missing", "1.0.0");
    assert!(matches!(
        fixture.resolve(),
        Err(ResolveError::Rom {
            player: 1,
            source: rom::LoadError::Mods(_)
        })
    ));
}

#[test]
fn reports_the_seat_with_a_missing_rom() {
    let fixture = Fixture::new();
    fixture
        .roms
        .rescan(|| Some(rom::Library::with_games([(fixture.games[0], b"rom".to_vec())])));
    assert!(matches!(
        fixture.resolve(),
        Err(ResolveError::Rom {
            player: 2,
            source: rom::LoadError::MissingRom { .. }
        })
    ));
}

#[test]
fn rejects_incompatible_simulation_and_malformed_package_version() {
    let mut fixture = Fixture::new();
    fixture
        .metadata
        .p1_side
        .as_mut()
        .unwrap()
        .game_info
        .as_mut()
        .unwrap()
        // Another backend's simulation: the game half alone can land on
        // an older version this build still replays.
        .sim_version += 1 << 16;
    assert!(matches!(
        fixture.resolve(),
        Err(ResolveError::Game {
            player: 1,
            source: game::ReplaySideError::SimVersionMismatch { .. }
        })
    ));
    fixture
        .metadata
        .p1_side
        .as_mut()
        .unwrap()
        .game_info
        .as_mut()
        .unwrap()
        .sim_version = fixture.games[0].pvp.sim_version();
    fixture.package(1, "sango_test", "not-a-version");
    assert!(matches!(
        fixture.resolve(),
        Err(ResolveError::PatchVersion { player: 2, .. })
    ));
}

#[test]
fn rejects_missing_game_metadata() {
    assert!(matches!(
        resolve_roms(&rom::Scanner::new(), &Default::default()),
        Err(ResolveError::MissingGameInfo { player: 1 })
    ));
}

/// [`crate::test_support::Memory`] that counts the opens of each file.
#[derive(Default)]
struct Counted {
    files: crate::test_support::Memory,
    opens: std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, usize>>,
}

impl Storage for Counted {
    fn read(&self, path: &std::path::Path) -> std::io::Result<Vec<u8>> {
        self.files.read(path)
    }
    fn open(&self, path: &std::path::Path) -> std::io::Result<Box<dyn crate::storage::ReadSeek>> {
        *self.opens.lock().unwrap().entry(path.to_path_buf()).or_default() += 1;
        self.files.open(path)
    }
    fn write(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
        self.files.write(path, data)
    }
    fn remove_file(&self, path: &std::path::Path) -> std::io::Result<()> {
        self.files.remove_file(path)
    }
    fn create_dir_all(&self, path: &std::path::Path) -> std::io::Result<()> {
        self.files.create_dir_all(path)
    }
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        self.files.rename(from, to)
    }
    fn is_file(&self, path: &std::path::Path) -> bool {
        self.files.is_file(path)
    }
    fn list<'a>(&'a self, roots: &'a [std::path::PathBuf]) -> crate::storage::ListFuture<'a> {
        self.files.list(roots)
    }
}

#[test]
fn a_rescan_opens_only_the_replays_added_or_changed() {
    let fixture = Fixture::new();
    let storage = Counted::default();
    let dir = std::path::PathBuf::from("/replays");
    let write = |name: &str, ts: u64| {
        let metadata = sango_replay::Metadata {
            ts,
            link_code: name.into(),
            ..fixture.metadata.clone()
        };
        let raw = sango_replay::encode_header(sango_replay::VERSION, 0, &metadata, [0; 16], [b"", b""]).unwrap();
        storage.write(&dir.join(format!("{name}.sangoreplay")), &raw).unwrap();
    };
    write("a", 1);
    write("b", 2);
    storage.write(&dir.join("junk.sangoreplay"), b"nope").unwrap();
    storage.write(&dir.join("a.mp4"), b"a video").unwrap();
    // A listing as a disk gives it: a time per file, here its tick.
    let times = std::sync::Mutex::new(std::collections::HashMap::<std::path::PathBuf, u64>::new());
    let listing = |touched: &[&str]| {
        let mut times = times.lock().unwrap();
        for name in touched {
            *times.entry(dir.join(name)).or_default() += 1;
        }
        Listing::new(
            storage
                .files
                .0
                .lock()
                .unwrap()
                .iter()
                .map(|(path, data)| Entry {
                    path: path.clone(),
                    len: data.len() as u64,
                    modified: Some(times.get(path).copied().unwrap_or(0)),
                })
                .collect(),
        )
    };
    let opens = |name: &str| storage.opens.lock().unwrap().get(&dir.join(name)).copied().unwrap_or(0);
    let catalog = crate::catalog::Catalog::new();
    let names = |replays: &[ScannedReplay]| {
        replays
            .iter()
            .map(|r| format!("{} {}", r.metadata.link_code, r.metadata.ts))
            .collect::<Vec<_>>()
    };
    let check = |listing: &Listing, want: &[&str]| {
        catalog.rescan_replays(&storage, listing);
        let got = names(&catalog.replays.read());
        assert_eq!(got, want);
        // What a full scan finds (it opens everything; counted apart).
        let before = storage.opens.lock().unwrap().clone();
        assert_eq!(names(&scan_replays(&storage, listing)), got);
        *storage.opens.lock().unwrap() = before;
    };

    check(&listing(&[]), &["b 2", "a 1"]);
    assert_eq!((opens("a.sangoreplay"), opens("b.sangoreplay"), opens("junk.sangoreplay")), (1, 1, 1));
    assert_eq!(opens("a.mp4"), 0, "an export isn't a replay");

    // A match adds a replay: only it is opened.
    write("c", 3);
    check(&listing(&["c.sangoreplay"]), &["c 3", "b 2", "a 1"]);
    assert_eq!(
        (opens("a.sangoreplay"), opens("b.sangoreplay"), opens("junk.sangoreplay"), opens("c.sangoreplay")),
        (1, 1, 1, 1)
    );

    // A file rewritten in place is opened again; a removed one goes.
    write("a", 4);
    storage.remove_file(&dir.join("b.sangoreplay")).unwrap();
    check(&listing(&["a.sangoreplay"]), &["a 4", "c 3"]);
    assert_eq!((opens("a.sangoreplay"), opens("c.sangoreplay")), (2, 1));
    // So is a bad file that changed (it may be a replay now).
    write("junk", 5);
    check(&listing(&["junk.sangoreplay"]), &["junk 5", "a 4", "c 3"]);
    assert_eq!(opens("junk.sangoreplay"), 2);

    // A listing without times can't tell: everything is opened.
    let untimed = Listing::new(
        listing(&[])
            .entries()
            .iter()
            .map(|e| Entry {
                modified: None,
                ..e.clone()
            })
            .collect(),
    );
    check(&untimed, &["junk 5", "a 4", "c 3"]);
    assert_eq!((opens("a.sangoreplay"), opens("c.sangoreplay"), opens("junk.sangoreplay")), (3, 2, 3));
}
