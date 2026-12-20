//! Turning a selection — or a peer's committed settings — into exactly
//! what a session boots: the patched ROM, the parsed save, and its
//! validation findings.

use super::{Error, Selection};
use crate::{game, rom, storage::Storage};
use std::path::PathBuf;
use sango_net_protocol::control as protocol;

/// Exact ROM, parsed save, and structured validation findings.
pub struct ResolvedLoadout {
    pub sram: Vec<u8>,
    pub rom: std::sync::Arc<Vec<u8>>,
    pub prepared: sango_gamesupport::PreparedSave,
    pub validation: Box<dyn sango_gamesupport::Validation>,
}

impl ResolvedLoadout {
    /// The SRAM image a linked match boots this seat from: the parsed
    /// save dumped back out in the game's own layout. It can differ from
    /// [`sram`](Self::sram), the bytes as supplied — a dump is sized to
    /// the cart's SRAM, re-masked, and for Battle Chip Challenge carries
    /// only the live file — and it is what matches have always booted.
    pub fn match_sram(&self) -> Vec<u8> {
        self.prepared.save.to_sram_dump()
    }
}

/// Both seats in local/remote order. Player assignment remains the session's job.
pub struct PreparedMatch {
    pub local: ResolvedLoadout,
    pub remote: ResolvedLoadout,
}

/// ROM assets [`Resolver::preview`] parsed, with what they were built
/// from.
struct PreviewAssets {
    roms: rom::Scanner,
    generation: u64,
    packages: std::sync::Arc<Vec<std::sync::Arc<crate::mods::Package>>>,
    game: rom::GameRef,
    mods: Vec<crate::mods::ModKey>,
    assets: sango_common_data::SharedAssets,
}

/// How many versions' [`PreviewAssets`] are kept: one per SF3 version
/// (about 10 MB each, mostly card pictures), so going back to a version,
/// or over to the other region's (built ahead by
/// [`Resolver::warm_preview_assets`]), costs no ROM load or asset parse,
/// as a save switch doesn't.
const PREVIEW_ASSETS_KEPT: usize = 4;

/// The kept [`PreviewAssets`], the one used last first.
static PREVIEW_ASSETS: std::sync::Mutex<Vec<PreviewAssets>> = std::sync::Mutex::new(Vec::new());

/// The save editor's ROM assets for `game` with `mods`, if its last pick
/// built them from the ROMs and packages there are now.
pub(crate) fn preview_assets(
    roms: &rom::Scanner,
    game: rom::GameRef,
    mods: &[crate::mods::ModKey],
) -> Option<sango_common_data::SharedAssets> {
    cached_preview_assets(roms, roms.generation(), &crate::mods::all(), game, mods, true)
}

/// [`preview_assets`] for a scan `generation` and installed `packages`
/// read beforehand; `used` makes a hit the one used last. The lock is
/// held only to look: a build runs without it, so a pick that hits isn't
/// kept waiting by another pick's build.
fn cached_preview_assets(
    roms: &rom::Scanner,
    generation: u64,
    packages: &std::sync::Arc<Vec<std::sync::Arc<crate::mods::Package>>>,
    game: rom::GameRef,
    mods: &[crate::mods::ModKey],
    used: bool,
) -> Option<sango_common_data::SharedAssets> {
    let mut cached = PREVIEW_ASSETS.lock().unwrap_or_else(|e| e.into_inner());
    let at = cached.iter().position(|c| {
        c.game == game && c.mods == mods && c.built_from(roms, generation, packages)
    })?;
    let assets = cached[at].assets.clone();
    if used {
        let hit = cached.remove(at);
        cached.insert(0, hit);
    }
    Some(assets)
}

/// Keep `entry` as the one used last (or, for one built ahead, `used`
/// false, the one used next to last). Entries from other scans or
/// installed packages go: they can't be hit again.
fn remember_preview_assets(entry: PreviewAssets, used: bool) {
    let mut cached = PREVIEW_ASSETS.lock().unwrap_or_else(|e| e.into_inner());
    cached.retain(|c| {
        c.built_from(&entry.roms, entry.generation, &entry.packages) && !(c.game == entry.game && c.mods == entry.mods)
    });
    let at = if used { 0 } else { cached.len().min(1) };
    cached.insert(at, entry);
    cached.truncate(PREVIEW_ASSETS_KEPT);
}

impl PreviewAssets {
    /// Whether these came from the scanned ROMs and installed packages
    /// given.
    fn built_from(
        &self,
        roms: &rom::Scanner,
        generation: u64,
        packages: &std::sync::Arc<Vec<std::sync::Arc<crate::mods::Package>>>,
    ) -> bool {
        self.generation == generation && self.roms.same_as(roms) && std::sync::Arc::ptr_eq(&self.packages, packages)
    }
}

/// The catalog resources a preparation operation is allowed to read.
pub struct Resolver<'a> {
    pub storage: &'a dyn Storage,
    pub roms: &'a rom::Scanner,
}
impl Resolver<'_> {
    pub fn resolve(&self, selection: &Selection, snapshot: Option<&[u8]>) -> Result<ResolvedLoadout, Error> {
        let game = selection.game.ok_or(Error::MissingGame)?;
        let bytes = match snapshot {
            Some(bytes) => bytes.to_vec(),
            None => self
                .storage
                .read(selection.save.as_deref().ok_or(Error::MissingSave)?)?,
        };
        let save = game.parse_save(&bytes)?;
        let rom = rom::load(self.roms, game, selection.mods())?;
        // The session keeps the ROM itself (below); the assets parse a copy.
        let prepared = sango_common_data::model::prepare(
            game,
            rom.clone(),
            selection.save.clone().unwrap_or_default(),
            save,
            crate::mods::display(selection.mods()),
        );
        let validation = prepared.validate();
        Ok(ResolvedLoadout {
            sram: bytes,
            rom: std::sync::Arc::new(rom),
            prepared,
            validation,
        })
    }
    /// Prepare `save` for the save editor's preview, best-effort: a stack
    /// that fails to apply (not installed, or clashing) falls back to the
    /// clean ROM, logged, so the save still renders. Simulation input
    /// preparation goes through [`resolve`](Self::resolve), which never
    /// substitutes a clean ROM.
    pub fn preview(
        &self,
        game: rom::GameRef,
        save_path: PathBuf,
        save: sango_gamesupport::BoxedSave,
        mods: &[crate::mods::ModKey],
    ) -> Result<sango_gamesupport::PreparedSave, rom::LoadError> {
        // The ROM's assets don't depend on the save: the last pick's are
        // reused while the game, the packages asked for, the scanned
        // ROMs and the installed packages are all the ones they came from.
        let generation = self.roms.generation();
        let packages = crate::mods::all();
        if let Some(assets) = cached_preview_assets(self.roms, generation, &packages, game, mods, true) {
            return Ok(sango_common_data::model::prepare_with_assets(
                game,
                save_path,
                save,
                assets,
            ));
        }
        let (rom, display) = self.preview_rom(game, mods)?;
        let prepared = sango_common_data::model::prepare(game, rom, save_path, save, display);
        remember_preview_assets(
            PreviewAssets {
                roms: self.roms.clone(),
                generation,
                packages,
                game,
                mods: mods.to_vec(),
                assets: sango_common_data::shared_assets(prepared.assets.as_ref()),
            },
            true,
        );
        Ok(prepared)
    }

    /// The ROM the editor reads for `game` with `mods`: the one the match
    /// would run, Sango Mod and Patches included, so a changed card shows
    /// changed; the clean ROM, logged, when the stack doesn't apply.
    fn preview_rom(
        &self,
        game: rom::GameRef,
        mods: &[crate::mods::ModKey],
    ) -> Result<(Vec<u8>, sango_gamesupport::AssetDisplay), rom::LoadError> {
        match rom::load(self.roms, game, mods) {
            Ok(rom) => Ok((rom, crate::mods::display(mods))),
            Err(e @ rom::LoadError::Mods(_)) => {
                log::warn!("{e} for {:?}; previewing the clean ROM", game.family_and_variant());
                Ok((rom::load(self.roms, game, &[])?, sango_gamesupport::AssetDisplay::default()))
            }
            Err(e) => Err(e),
        }
    }

    /// Build ahead the assets a [`preview`](Self::preview) of `game` with
    /// `mods` will use, unless they're kept already: a version the
    /// player is likely to switch to next (the other SF3 region of the
    /// open save) then shows as fast as a save switch. Only for games
    /// whose assets don't read the save (SF3's). Returns whether it
    /// built them.
    pub fn warm_preview_assets(&self, game: rom::GameRef, mods: &[crate::mods::ModKey]) -> Result<bool, rom::LoadError> {
        let generation = self.roms.generation();
        let packages = crate::mods::all();
        if cached_preview_assets(self.roms, generation, &packages, game, mods, false).is_some() {
            return Ok(false);
        }
        let (rom, display) = self.preview_rom(game, mods)?;
        let Some(assets) = game.load_rom_assets(rom, &[], None, display) else {
            return Ok(false);
        };
        remember_preview_assets(
            PreviewAssets {
                roms: self.roms.clone(),
                generation,
                packages,
                game,
                mods: mods.to_vec(),
                assets: sango_common_data::unwrap_assets(assets),
            },
            false,
        );
        Ok(true)
    }

    /// [`preview`](Self::preview) when the last pick's ROM assets serve
    /// this one, which costs no ROM load or asset parse. `Err` hands the
    /// save back when they don't, for a full [`preview`](Self::preview).
    pub fn preview_cached(
        &self,
        game: rom::GameRef,
        save_path: PathBuf,
        save: sango_gamesupport::BoxedSave,
        mods: &[crate::mods::ModKey],
    ) -> Result<sango_gamesupport::PreparedSave, sango_gamesupport::BoxedSave> {
        match preview_assets(self.roms, game, mods) {
            Some(assets) => Ok(sango_common_data::model::prepare_with_assets(
                game,
                save_path,
                save,
                assets,
            )),
            None => Err(save),
        }
    }

    /// [`preview`](Self::preview) one absolute player seat of a
    /// recording: that seat's game (checked against this build's
    /// simulation version) and recorded Mod and Patches, and its
    /// embedded SRAM.
    pub fn preview_replay_seat(
        &self,
        replay: &sango_replay::Replay,
        player: u8,
    ) -> Result<sango_gamesupport::PreparedSave, Error> {
        let info = replay
            .metadata
            .side(player)
            .ok_or(Error::MissingReplaySeat(player))?
            .game_info
            .as_ref()
            .ok_or(Error::MissingGameInfo)?;
        let game = game::find_for_replay_side(info).map_err(|source| Error::ReplaySeat { player, source })?;
        let sram = replay
            .srams
            .get(player as usize)
            .ok_or(Error::MissingReplaySeat(player))?;
        let save = game.parse_save(sram)?;
        let mods: Vec<crate::mods::ModKey> = info
            .mods
            .iter()
            .filter_map(|m| Some((m.name.clone(), semver::Version::parse(&m.version).ok()?)))
            .collect();
        Ok(self.preview(game, PathBuf::new(), save, &mods)?)
    }

    pub fn prepare_match(
        &self,
        local: &protocol::Settings,
        remote: &protocol::Settings,
        saves: [&[u8]; 2],
    ) -> Result<PreparedMatch, Error> {
        Ok(PreparedMatch {
            local: self.resolve(
                &Selection::from_game_info(local.game_info.as_ref().ok_or(Error::MissingGameInfo)?)?,
                Some(saves[0]),
            )?,
            remote: self.resolve(
                &Selection::from_game_info(remote.game_info.as_ref().ok_or(Error::MissingGameInfo)?)?,
                Some(saves[1]),
            )?,
        })
    }
}
