//! Everything the library folders hold, scanned: the one bundle both
//! hosts keep and hand to their screens and session launchers.
//!
//! The individual ROM, save and replay scanners (and the Mods and
//! Patches catalog) live beside the
//! formats they index. A [`Catalog`] groups them, runs the rescan
//! pipeline over a [`Storage`], and builds the preparation helpers that
//! read from them, so neither host assembles those by hand.

use crate::config::Config;
use crate::storage::{Listing, Storage};
use crate::{game, loadout, replays, rom, save};
use sango_net_protocol::control as protocol;

/// The scanned library. Cloning shares the same scanners.
#[derive(Clone)]
pub struct Catalog {
    pub roms: rom::Scanner,
    rom_scan: std::sync::Arc<std::sync::Mutex<()>>,
    /// Like `rom_scan`, for the saves: a second scan waits for the one
    /// running instead of skipping, so it never reports stale saves.
    save_scan: std::sync::Arc<std::sync::Mutex<()>>,
    pub saves: save::Scanner,
    pub replays: replays::Scanner,
    /// The files the replay scan found unreadable, so the next one
    /// doesn't open them again while they're unchanged.
    replay_unreadable: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<crate::storage::Entry>>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}

/// One [`Listing`] per scanner, gathered before any file is parsed.
pub struct Listings {
    pub roms: Listing,
    pub saves: Listing,
    pub replays: Listing,
    pub mods: Listing,
}

/// One thing a library lacks to watch a match ([`Catalog::watch_missing`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchMissing {
    /// A game this build doesn't have.
    Game { family: String, variant: u32 },
    /// A game this build simulates differently than the players' did.
    SimVersion { family: String },
    /// A game whose ROM isn't in the library.
    Rom { game: crate::rom::GameRef },
    /// The other version of a game whose ROM is here: matches and
    /// spectating need both versions of a region
    /// ([`Catalog::region_partner_missing`]).
    RegionPair { game: crate::rom::GameRef },
    /// A Tango patch: Sango doesn't run them.
    Patch { name: String, version: String },
    /// A Sango Mod or Patch that isn't installed.
    Mod { name: String, version: String },
}

impl Catalog {
    pub fn new() -> Self {
        Self {
            roms: rom::Scanner::new(),
            rom_scan: Default::default(),
            save_scan: Default::default(),
            saves: save::Scanner::new(),
            replays: replays::Scanner::new(),
            replay_unreadable: Default::default(),
        }
    }

    /// What the four scans read, enumerated but not yet read: the cheap
    /// half of a rescan, and the only asynchronous one. See
    /// [`Catalog::rescan`].
    pub async fn list(storage: &dyn Storage, config: &Config) -> Listings {
        Listings {
            roms: storage.list(&rom::scan_roots(&config.roms_path())).await,
            saves: storage.list(&[config.saves_path()]).await,
            replays: storage.list(&[config.replays_path()]).await,
            mods: storage.list(&crate::mods::scan_roots(config)).await,
        }
    }

    /// Rescan all four collections from an already-gathered [`Listings`].
    /// Each scanner is gated on its listing, so automatic triggers skip the
    /// full read-and-parse unless files actually changed.
    pub fn rescan(&self, storage: &dyn Storage, config: &Config, listings: &Listings) {
        self.rescan_library(storage, config, listings);
        self.rescan_replays(storage, &listings.replays);
    }

    /// Everything a loadout is picked from. This is separate from the
    /// replay index so startup can show the main screen without waiting on a
    /// replay collection that can grow without bound.
    pub fn rescan_library(&self, storage: &dyn Storage, config: &Config, listings: &Listings) {
        let start = std::time::Instant::now();
        self.rescan_roms(storage, &listings.roms, false);
        let roms = start.elapsed();
        self.rescan_saves(storage, &listings.saves);
        let saves = start.elapsed() - roms;
        crate::mods::scan(storage, config, &listings.mods);
        log::debug!("rescan: roms {roms:.1?}, saves {saves:.1?}");
    }

    pub fn rescan_roms(&self, storage: &dyn Storage, listing: &Listing, force: bool) {
        let _scan_lock = self.rom_scan.lock().unwrap_or_else(|e| e.into_inner());
        self.roms.rescan_listing(listing, force, || Some(rom::scan_roms(storage, listing)));
    }

    /// Read one save file again (one a game just wrote), in place of its
    /// scanned copy under every game it was found for. Quick: one small
    /// file. False, changing nothing, when it can't be read, it isn't a
    /// scanned save, or a save scan is running (that one reads it anyway).
    pub fn reread_save(&self, storage: &dyn Storage, path: &std::path::Path) -> bool {
        let Ok(_scan_lock) = self.save_scan.try_lock() else {
            return false;
        };
        let buf = match storage.read(path) {
            Ok(buf) => buf,
            Err(e) => {
                log::warn!("{}: {e}", path.display());
                return false;
            }
        };
        let mut changed = false;
        self.saves.edit(|by_game| {
            for (game, saves) in by_game.iter_mut() {
                if let Some(scanned) = saves.iter_mut().find(|s| s.path == path) {
                    if let Ok(save) = game.parse_save(&buf) {
                        scanned.save = save;
                        changed = true;
                    }
                }
            }
        });
        changed
    }

    /// Refresh the saves from their own listing.
    pub fn rescan_saves(&self, storage: &dyn Storage, listing: &Listing) {
        let _scan_lock = self.save_scan.lock().unwrap_or_else(|e| e.into_inner());
        self.saves.rescan_if_changed(listing, || Some(save::scan_saves(storage, listing)));
    }

    /// Refresh the replay index from its own listing. Only the files
    /// added or changed since the last scan are opened: the rest keep
    /// what it found.
    pub fn rescan_replays(&self, storage: &dyn Storage, listing: &Listing) {
        let start = std::time::Instant::now();
        self.replays.rescan_if_changed(listing, || {
            // No lock is held while this runs, so reading the items
            // here is safe.
            let mut known = replays::Known {
                replays: self
                    .replays
                    .read()
                    .iter()
                    .filter(|r| r.modified.is_some())
                    .map(|r| (r.path.clone(), r.clone()))
                    .collect(),
                unreadable: std::mem::take(&mut *self.replay_unreadable.lock().unwrap_or_else(|e| e.into_inner())),
            };
            let found = replays::scan_replays_reusing(storage, listing, &mut known);
            *self.replay_unreadable.lock().unwrap_or_else(|e| e.into_inner()) = known.unreadable;
            Some(found)
        });
        log::debug!("rescan: replays {:.1?}", start.elapsed());
    }

    /// Launch preparation over this catalog's ROMs.
    pub fn resolver<'a>(&'a self, storage: &'a dyn Storage) -> loadout::Resolver<'a> {
        loadout::Resolver { storage, roms: &self.roms }
    }

    /// The library facts the lobby's compatibility verdict needs for
    /// `local` and `remote`'s settings: whether the opponent's game is
    /// one we own a ROM for, whether both sides play the same game
    /// family, whether their Mod and Patches match, and the first package
    /// the opponent uses that isn't here (to download).
    pub fn compatibility_facts(
        &self,
        local: &protocol::Settings,
        remote: &protocol::Settings,
    ) -> sango_net_protocol::compat::Facts {
        let resolve = |info: &protocol::GameInfo| {
            game::find_by_family_and_variant(&info.family_and_variant.0, info.family_and_variant.1)
        };
        // A Tango patch on either side is a game Sango can't run.
        let tag = |info: &protocol::GameInfo| {
            info.patch
                .is_none()
                .then(|| resolve(info).map(|g| g.family_and_variant().0))
                .flatten()
        };
        let local_tag = local.game_info.as_ref().and_then(tag);
        let remote_tag = remote.game_info.as_ref().and_then(tag);
        // The Sango Mod and Patches have to match by Tango's netplay rules
        // (isolated, vanilla, group:NAME). Every one the peer names, local or not, has to
        // be one we have: we run their console with it. Folded into the
        // own verdict: a different stack is a different game.
        let stack = |info: &protocol::GameInfo| {
            crate::mods::normalize(info.mods.iter().map(|p| (p.name.clone(), p.version.clone())).collect())
        };
        let local_mods = local.game_info.as_ref().map(stack);
        let remote_mods = remote.game_info.as_ref().map(stack);
        let mods_match = local_mods.as_deref().map(crate::mods::tags)
            == remote_mods.as_deref().map(crate::mods::tags)
            && remote_mods
                .iter()
                .flatten()
                .all(|(name, version)| crate::mods::find(name, version).is_some());
        sango_net_protocol::compat::Facts {
            remote_rom_available: remote
                .game_info
                .as_ref()
                .and_then(resolve)
                .is_some_and(|game| self.roms.read().contains_key(&game)),
            matching_tags: local_tag.is_some() && local_tag == remote_tag,
            matching_mods: mods_match,
            missing_package: remote_mods
                .iter()
                .flatten()
                .find(|(name, version)| crate::mods::find(name, version).is_none())
                .cloned(),
            different_package: remote
                .game_info
                .iter()
                .flat_map(|info| &info.mods)
                .chain(&remote.peer_mods)
                .find(|p| {
                    let ours = crate::mods::find(&p.name, &p.version).map(|ours| ours.rom_hash());
                    ours.zip(p.hash).is_some_and(|(ours, theirs)| ours != theirs)
                })
                .map(|p| sango_net_protocol::compat::DifferentPackage {
                    name: p.name.clone(),
                    version: p.version.clone(),
                    ours_is_listed: crate::mods::is_the_listed_file(&p.name, &p.version),
                }),
        }
    }

    /// What this library lacks to watch a match whose two sides ran
    /// `sides` (P1, P2): a game this build doesn't have or simulates
    /// differently, a ROM, a Tango patch, or a Sango Mod or Patch.
    /// Empty: it can be watched. Cheap (no ROM is loaded), for a list
    /// of live matches.
    /// The other version of `game`'s region (Black Ace for Red Joker,
    /// in the same family) when its ROM isn't here. Searching for a
    /// match and spectating need both versions of a region: either
    /// player may pick either one.
    pub fn region_partner_missing(&self, game: crate::rom::GameRef) -> Option<crate::rom::GameRef> {
        partner_missing(&self.roms.read(), game)
    }

    pub fn watch_missing(&self, sides: [&sango_replay::metadata::GameInfo; 2]) -> Vec<WatchMissing> {
        let mut missing = Vec::new();
        let roms = self.roms.read();
        for info in sides {
            match game::find_for_replay_side(info) {
                Err(game::ReplaySideError::UnknownGame { family, variant }) => {
                    missing.push(WatchMissing::Game { family, variant })
                }
                Err(game::ReplaySideError::SimVersionMismatch { family, .. }) => {
                    missing.push(WatchMissing::SimVersion { family })
                }
                Ok(g) => {
                    if !roms.contains_key(&g) {
                        missing.push(WatchMissing::Rom { game: g });
                    }
                    if let Some(other) = partner_missing(&roms, g) {
                        missing.push(WatchMissing::RegionPair { game: other });
                    }
                }
            }
            if let Some(p) = info.patch.as_ref() {
                missing.push(WatchMissing::Patch {
                    name: p.name.clone(),
                    version: p.version.clone(),
                });
            }
            for m in &info.mods {
                let have = semver::Version::parse(&m.version).is_ok_and(|v| crate::mods::find(&m.name, &v).is_some());
                if !have {
                    missing.push(WatchMissing::Mod {
                        name: m.name.clone(),
                        version: m.version.clone(),
                    });
                }
            }
        }
        name_each_once(&mut missing);
        missing
    }

    /// The exact games and patched ROMs a recording ran, from its
    /// metadata alone (a live match being spectated has no file); see
    /// [`replays::resolve_roms`].
    pub fn resolve_replay(
        &self,
        metadata: &sango_replay::Metadata,
    ) -> Result<replays::ResolvedRoms, replays::ResolveError> {
        replays::resolve_roms(&self.roms, metadata)
    }

    /// Open the recording at `path` with the exact games and patched
    /// ROMs it ran; see [`replays::open`].
    pub fn open_replay(
        &self,
        storage: &dyn Storage,
        path: &std::path::Path,
    ) -> Result<(sango_replay::Replay, replays::ResolvedRoms), replays::OpenError> {
        replays::open(storage, &self.roms, path)
    }
}

/// Keeps the first entry for each thing: both players often lack the same
/// ones, and a ROM can be missing as one player's own game and as the
/// other version of the other player's.
fn name_each_once(missing: &mut Vec<WatchMissing>) {
    let rom = |w: &WatchMissing| match w {
        WatchMissing::Rom { game } | WatchMissing::RegionPair { game } => Some(*game),
        _ => None,
    };
    let mut kept: Vec<WatchMissing> = Vec::new();
    for w in missing.drain(..) {
        let named = kept.iter().any(|k| *k == w || (rom(k).is_some() && rom(k) == rom(&w)));
        if !named {
            kept.push(w);
        }
    }
    *missing = kept;
}

/// See [`Catalog::region_partner_missing`].
fn partner_missing(roms: &rom::Library, game: crate::rom::GameRef) -> Option<crate::rom::GameRef> {
    game.family
        .games
        .iter()
        .copied()
        .find(|g| g.variant != game.variant && !roms.contains_key(g))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(family: &str, variant: u8, mods: &[&str]) -> sango_replay::metadata::GameInfo {
        let game = game::find_by_family_and_variant(family, variant).unwrap();
        sango_replay::metadata::GameInfo {
            rom_family: family.into(),
            rom_variant: variant.into(),
            sim_version: game.pvp.sim_version(),
            mods: mods
                .iter()
                .map(|name| sango_replay::metadata::game_info::Patch {
                    name: (*name).into(),
                    version: "1.0.0".into(),
                })
                .collect(),
            patch: None,
        }
    }

    /// With none of the match's ROMs here, both sides lack the same two:
    /// each is named once, whether the players picked the same version or
    /// not.
    #[test]
    fn missing_roms_are_named_once() {
        let catalog = Catalog::new();
        for (a, b) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let (a, b) = (side("sf3", a, &[]), side("sf3", b, &[]));
            let missing = catalog.watch_missing([&a, &b]);
            assert_eq!(missing.len(), 2, "{missing:?}");
            assert!(matches!(missing[0], WatchMissing::Rom { .. }));
            assert!(matches!(missing[1], WatchMissing::RegionPair { .. }));
        }
    }

    /// What only one side needs stays listed; what both need is there once.
    #[test]
    fn different_missing_packages_all_stay() {
        let a = side("sf3", 0, &["test-shared", "test-only-a"]);
        let b = side("sf3", 0, &["test-shared", "test-only-b"]);
        let names: Vec<String> = Catalog::new()
            .watch_missing([&a, &b])
            .into_iter()
            .filter_map(|w| match w {
                WatchMissing::Mod { name, .. } => Some(name),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["test-shared", "test-only-a", "test-only-b"]);
    }
}
