//! Exercise replay preparation without emulating or needing a real ROM.

use super::*;
use crate::{game, rom};

struct Fixture {
    roms: rom::Scanner,
    games: [rom::GameRef; 2],
    metadata: tango_replay::Metadata,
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
            Some(tango_replay::metadata::Side {
                game_info: Some(tango_replay::metadata::GameInfo {
                    rom_family: game.family.id.into(),
                    rom_variant: game.variant as u32,
                    sim_version: game.pvp.sim_version(),
                    patch: None,
                    mods: Vec::new(),
                }),
                ..Default::default()
            })
        };
        let metadata = tango_replay::Metadata {
            p1_side: side(games[0]),
            p2_side: side(games[1]),
            ..Default::default()
        };
        Self { roms, games, metadata }
    }

    fn info(&mut self, player: u8) -> &mut tango_replay::metadata::GameInfo {
        let side = if player == 0 {
            &mut self.metadata.p1_side
        } else {
            &mut self.metadata.p2_side
        };
        side.as_mut().unwrap().game_info.as_mut().unwrap()
    }

    /// Record a Sango package `name` `version` for `player`.
    fn package(&mut self, player: u8, name: &str, version: &str) {
        self.info(player).mods.push(tango_replay::metadata::game_info::Patch {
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
    fixture.info(0).patch = Some(tango_replay::metadata::game_info::Patch {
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
