//! Sango's Mods and Patches (`tango_mods`) in the library: which
//! packages exist, which a game can use, and applying a chosen stack to
//! a clean ROM.
//!
//! Only the built-in packages exist so far. They carry no game data:
//! whatever they need is read from the player's other imported ROMs.

use crate::rom::{GameRef, Scanner};
use std::sync::OnceLock;
pub use tango_mods::{Kind, Netplay, Package};

/// One package version, the unit a selection, the wire and a replay
/// all name.
pub type ModKey = (String, semver::Version);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} {1} isn't available here")]
    Unknown(String, semver::Version),
    #[error(transparent)]
    Build(#[from] tango_mods::Error),
}

/// Every package this build knows.
pub fn all() -> &'static [Package] {
    static PACKAGES: OnceLock<Vec<Package>> = OnceLock::new();
    PACKAGES.get_or_init(tango_mods::builtin::all)
}

pub fn find(name: &str, version: &semver::Version) -> Option<&'static Package> {
    all()
        .iter()
        .find(|p| p.manifest.name == name && &p.manifest.version == version)
}

pub fn target(game: GameRef) -> tango_mods::RomTarget {
    let (code, revision) = game.rom_code_and_revision();
    tango_mods::RomTarget::new(*code, revision)
}

pub fn supports(package: &Package, game: GameRef) -> bool {
    package.manifest.games.contains(&target(game))
}

/// The packages `game` can use, Mods first, then by title.
pub fn available_for(game: GameRef) -> Vec<&'static Package> {
    let mut out: Vec<_> = all().iter().filter(|p| supports(p, game)).collect();
    out.sort_by(|a, b| (a.manifest.kind, &a.manifest.title).cmp(&(b.manifest.kind, &b.manifest.title)));
    out
}

/// The canonical form of a stack: no duplicates, sorted by name. Load
/// order is decided by [`tango_mods::apply::order`] (the Mod first), so
/// two players naming the same packages in a different order are the
/// same stack.
pub fn normalize(mut mods: Vec<ModKey>) -> Vec<ModKey> {
    mods.sort();
    mods.dedup();
    mods
}

/// The shared part of a stack: what the opponent has to match. An
/// unknown package counts as shared, so it can't be waved through.
pub fn shared(mods: &[ModKey]) -> Vec<ModKey> {
    mods.iter()
        .filter(|(name, version)| find(name, version).is_none_or(|p| p.manifest.netplay == Netplay::Shared))
        .cloned()
        .collect()
}

/// Apply `mods` to `clean`, the clean image of `game`. Other games'
/// clean images come from `roms` when a package reads from them.
pub fn apply(roms: &Scanner, game: GameRef, clean: Vec<u8>, mods: &[ModKey]) -> Result<Vec<u8>, Error> {
    if mods.is_empty() {
        return Ok(clean);
    }
    let stack = mods
        .iter()
        .map(|(name, version)| find(name, version).ok_or_else(|| Error::Unknown(name.clone(), version.clone())))
        .collect::<Result<Vec<_>, _>>()?;
    let other = |t: tango_mods::RomTarget| {
        let game = crate::game::find_by_rom_info(&t.code, t.revision)?;
        roms.read().get(&game).cloned()
    };
    Ok(tango_mods::build(clean, target(game), &stack, &other)?.rom)
}

/// Why `mods` can't be used on `game`, or `None` when it can, for a
/// picker to explain itself without building anything. Collisions are
/// only found by [`apply`], which needs the ROMs.
pub fn problem(game: GameRef, mods: &[ModKey]) -> Option<String> {
    let mut packages = Vec::new();
    for (name, version) in mods {
        let Some(p) = find(name, version) else {
            return Some(Error::Unknown(name.clone(), version.clone()).to_string());
        };
        if !supports(p, game) {
            return Some(format!("{} doesn't support this version", p.manifest.title));
        }
        packages.push(p);
    }
    tango_mods::apply::order(&packages).err().map(|e| e.to_string())
}

/// Whether `mods` can be built on `game` with the ROMs this player has:
/// [`problem`]'s checks, then an actual build, which is what finds
/// clashes and a missing source ROM. Builds and throws the cart away,
/// so it's for when the stack changes, not for every frame.
pub fn check(roms: &Scanner, game: GameRef, mods: &[ModKey]) -> Result<(), String> {
    if let Some(problem) = problem(game, mods) {
        return Err(problem);
    }
    let clean = roms
        .read()
        .get(&game)
        .cloned()
        .ok_or_else(|| "the ROM for this version isn't imported".to_owned())?;
    apply(roms, game, clean, mods).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(all(test, feature = "gamesupport-sf3"))]
mod tests {
    use super::*;

    fn key(name: &str) -> ModKey {
        (name.to_owned(), semver::Version::new(1, 0, 0))
    }

    #[test]
    fn the_jp_sound_patch_is_for_the_us_games_only() {
        let us_ba = crate::game::find_by_rom_info(b"CRBE", 0).unwrap();
        let jp_ba = crate::game::find_by_rom_info(b"CRBJ", 1).unwrap();
        assert!(available_for(us_ba).iter().any(|p| p.manifest.name == "sf3_jp_sound"));
        assert!(available_for(jp_ba).is_empty());
        assert_eq!(problem(us_ba, &[key("sf3_jp_sound")]), None);
        assert!(problem(jp_ba, &[key("sf3_jp_sound")]).is_some());
        assert!(problem(us_ba, &[key("nope")]).is_some());
    }

    #[test]
    fn stacks_compare_by_content_not_order() {
        assert_eq!(
            normalize(vec![key("b"), key("a"), key("b")]),
            normalize(vec![key("a"), key("b")])
        );
        assert!(shared(&[key("sf3_jp_sound")]).is_empty());
        assert_eq!(shared(&[key("unknown")]), vec![key("unknown")]);
    }

    #[test]
    fn a_selection_sends_its_stack_and_a_peer_brings_it_back() {
        let us_ba = crate::game::find_by_rom_info(b"CRBE", 0).unwrap();
        let config = crate::config::Config::default();
        let catalog = crate::Catalog::default();
        let mut selection = crate::loadout::Selection::default();
        selection.pick_game(us_ba, &catalog, &config);
        selection.set_mods(vec![key("sf3_jp_sound"), key("unknown")]);
        assert_eq!(selection.mods(), &[key("sf3_jp_sound")]);
        let info = selection.game_info().unwrap();
        assert_eq!(info.mods.len(), 1);
        let back = crate::loadout::Selection::from_game_info(&info).unwrap();
        assert_eq!(back.mods(), selection.mods());
    }

    #[test]
    fn a_local_patch_pairs_with_a_peer_who_has_it_but_doesnt_run_it() {
        use tango_net_protocol::control as protocol;
        let us_ba = crate::game::find_by_rom_info(b"CRBE", 0).unwrap();
        let settings = |mods: Vec<ModKey>| {
            let config = crate::config::Config::default();
            let mut selection = crate::loadout::Selection::default();
            selection.pick_game(us_ba, &crate::Catalog::default(), &config);
            selection.set_mods(mods);
            let info = selection.game_info().unwrap();
            protocol::Settings {
                nickname: String::new(),
                match_type: (0, 0),
                blind_setup: false,
                game_info: Some(info),
            }
        };
        let catalog = crate::Catalog::default();
        let with = settings(vec![key("sf3_jp_sound")]);
        let without = settings(vec![]);
        assert!(catalog.compatibility_facts(&with, &without).matching_mods);
        assert!(catalog.compatibility_facts(&without, &with).matching_mods);

        let mut stranger = without.clone();
        stranger.game_info.as_mut().unwrap().mods.push(protocol::PatchInfo {
            name: "not_here".into(),
            version: semver::Version::new(1, 0, 0),
        });
        assert!(!catalog.compatibility_facts(&without, &stranger).matching_mods);
    }
}
