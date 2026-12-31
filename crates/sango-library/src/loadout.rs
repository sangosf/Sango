//! Pick and resolve launch inputs independently of UI, devices, and
//! session scheduling: the selection policy, and the
//! preparation that turns a selection into a bootable ROM and save.
use crate::{config::Config, game, mods, rom, Catalog};
use std::path::{Path, PathBuf};
use sango_net_protocol::control as protocol;

mod resolve;
pub use resolve::{PreparedMatch, ResolvedLoadout, Resolver};
pub(crate) use resolve::preview_assets;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no game selected")]
    MissingGame,
    #[error("no save selected")]
    MissingSave,
    #[error("unknown game {0} v{1}")]
    UnknownGame(String, u8),
    #[error("match settings missing game information")]
    MissingGameInfo,
    #[error("simulation version does not match for {0}")]
    SimulationVersion(String),
    #[error("replay has no player {0}")]
    MissingReplaySeat(u8),
    #[error("replay player {player}: {source}")]
    ReplaySeat {
        player: u8,
        #[source]
        source: game::ReplaySideError,
    },
    #[error(transparent)]
    Rom(#[from] rom::LoadError),
    #[error(transparent)]
    Save(#[from] sango_gamesupport::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// What the user is bringing to a session: a game family, the concrete
/// game and save picked within it, and the Sango Mod and Patches stack.
///
/// The *identity* of a selection is `(family, game, save)`. The stack is
/// remembered per version ([`Config::last_mods_per_version`]).
///
/// Fields change only through the methods below, which keep game, save
/// and stack consistent with each other and with the catalog.
#[derive(Clone, PartialEq, Default)]
pub struct Selection {
    /// The family picker's value. The concrete `game` is resolved from
    /// whichever save is chosen.
    family: Option<&'static str>,
    game: Option<rom::GameRef>,
    save: Option<PathBuf>,
    /// The Sango Mod and Patches stack ([`crate::mods`]), normalized.
    /// Remembered per version, not per save.
    mods: Vec<mods::ModKey>,
}

impl Selection {
    pub fn family(&self) -> Option<&'static str> {
        self.family
    }

    pub fn game(&self) -> Option<rom::GameRef> {
        self.game
    }

    pub fn save(&self) -> Option<&Path> {
        self.save.as_deref()
    }

    /// The Sango Mod and Patches stack, sorted by name.
    pub fn mods(&self) -> &[mods::ModKey] {
        &self.mods
    }

    /// Replace the stack. Packages the current game can't use are
    /// dropped; whether the rest can share a cart is only known once the
    /// ROM is built ([`mods::apply`]).
    pub fn set_mods(&mut self, stack: Vec<mods::ModKey>) {
        self.mods = mods::normalize(stack);
        self.retain_mods_for_game();
    }

    fn retain_mods_for_game(&mut self) {
        let game = self.game;
        self.mods.retain(|(name, version)| {
            game.zip(mods::find(name, version))
                .is_some_and(|(g, p)| mods::supports(&p, g))
        });
    }

    /// Bring back the stack last used with the current version.
    fn restore_mods(&mut self, config: &Config) {
        self.mods = self
            .game
            .and_then(|g| {
                let (family, variant) = g.family_and_variant();
                config.last_mods_per_version.get(&Config::version_key(family, variant)).cloned()
            })
            .unwrap_or_default();
        // A package updated since it was picked (the version picked is
        // gone or redacted, a newer one is here) stays picked, at the newest
        // version. A redacted one with nothing newer is dropped.
        if let Some(game) = self.game {
            for (name, version) in &mut self.mods {
                if mods::find(name, version).is_none() || mods::is_redacted(name, version) {
                    if let Some(newer) = mods::newer_for(name, version, game) {
                        *version = newer;
                    }
                }
            }
        }
        self.mods.retain(|(name, version)| !mods::is_redacted(name, version));
        self.mods = mods::normalize(std::mem::take(&mut self.mods));
        self.retain_mods_for_game();
    }

    /// Move the pick to a package's new version (see
    /// [`mods::Update::apply`]). Whether anything changed.
    pub fn apply_update(&mut self, update: &mods::Update) -> bool {
        let Some(next) = self.game.and_then(|g| update.apply(&self.mods, g)) else {
            return false;
        };
        self.mods = next;
        true
    }

    pub fn is_playable(&self) -> bool {
        self.game.is_some() && self.save.is_some()
    }

    pub fn game_info(&self) -> Option<protocol::GameInfo> {
        let game = self.game?;
        Some(protocol::GameInfo {
            family_and_variant: (game.family.id.to_owned(), game.variant),
            // Tango's patch field, kept on the wire: Sango has only Mods
            // and Patches.
            patch: None,
            // Local ones too: the peer runs this console with them. Not the
            // ones that leave the ROM alone (only editor rules or display
            // settings): they're nobody else's business.
            mods: self
                .mods
                .iter()
                .filter(|(name, version)| mods::find(name, version).is_none_or(|p| p.manifest.changes_rom()))
                .map(|(name, version)| protocol::PatchInfo {
                    name: name.clone(),
                    version: version.clone(),
                    hash: mods::find(name, version).map(|p| p.rom_hash()),
                })
                .collect(),
            sim_version: game.pvp.sim_version(),
        })
    }

    /// The selection a peer committed to, with no save of ours attached.
    pub fn from_game_info(info: &protocol::GameInfo) -> Result<Self, Error> {
        let (family, variant) = &info.family_and_variant;
        let game = game::find_by_family_and_variant(family, *variant)
            .ok_or_else(|| Error::UnknownGame(family.clone(), *variant))?;
        if game.pvp.sim_version() != info.sim_version {
            return Err(Error::SimulationVersion(family.clone()));
        }
        Ok(Self {
            family: Some(game.family_and_variant().0),
            game: Some(game),
            save: None,
            mods: mods::normalize(info.mods.iter().map(|p| (p.name.clone(), p.version.clone())).collect()),
        })
    }

    /// Bring back the selection [`persist`](Self::persist) recorded. The
    /// family needs no scan and is restored whenever none is picked yet;
    /// the game and its save each have to
    /// still be in `catalog` to come back, so a host calls this again
    /// once its first scan lands.
    pub fn restore(&mut self, config: &Config, catalog: &Catalog) {
        if self.family.is_none() {
            // Falls back to the family of `last_game` for configs
            // written before `last_family` existed.
            self.family = config
                .last_family
                .as_deref()
                .and_then(game::family_static)
                .or_else(|| config.last_game.as_ref().and_then(|(f, _)| game::family_static(f)));
        }
        let Some((family, variant)) = config.last_game.as_ref() else {
            return;
        };
        let Some(game) = game::find_by_family_and_variant(family, *variant) else {
            return;
        };
        if !catalog.roms.read().contains_key(&game) {
            return;
        }
        self.game = Some(game);
        self.family = Some(game.family_and_variant().0);
        self.restore_mods(config);
        let Some(rel) = config.last_save_per_family.get(game.family_and_variant().0) else {
            return;
        };
        let abs = config.data_relative_to_absolute(rel);
        if !has_save(catalog, game, &abs) {
            return;
        }
        self.save = Some(abs);
    }

    /// Record the selection in `config` so the next launch restores it.
    /// The save is remembered per family and per version, the stack per
    /// version.
    pub fn persist(&self, config: &mut Config) {
        config.last_family = self.family.map(str::to_owned);
        config.last_game = self
            .game
            .map(|g| (g.family_and_variant().0.to_owned(), g.family_and_variant().1));
        if let Some(game) = self.game {
            let (family, variant) = game.family_and_variant();
            config
                .last_mods_per_version
                .insert(Config::version_key(family, variant), self.mods.clone());
            share_mods_with_other_versions(game, &self.mods, config);
        }
        if let (Some(game), Some(path)) = (self.game, self.save.as_ref()) {
            if let Some(rel) = config.data_relative_string(path) {
                let (family, variant) = game.family_and_variant();
                config.last_save_per_family.insert(family.to_owned(), rel.clone());
                config
                    .last_save_per_version
                    .insert(Config::version_key(family, variant), rel);
            }
        }
    }

    /// Switch families. SF3 and RnR3 share saves by edition, so prefer the
    /// same edition's ROM and current save when they are in the catalog.
    /// Other picks land on the family's remembered or first available save.
    pub fn pick_family(&mut self, family: &'static str, catalog: &Catalog, config: &Config) {
        let counterpart = self.game.and_then(|current| sf3_region_counterpart(current, family));
        self.family = Some(family);
        if let Some(game) = counterpart.filter(|game| catalog.roms.read().contains_key(game)) {
            self.game = Some(game);
            self.save = self
                .save
                .take()
                .filter(|path| has_save(catalog, game, path))
                .or_else(|| remembered_save_for_game(config, catalog, game));
        } else if let Some((game, path)) = resolve_family_save(config, catalog, family) {
            self.game = Some(game);
            self.save = Some(path);
        } else {
            // With no save available, the version picker and New save still
            // need a version whose ROM is present.
            let roms = catalog.roms.read();
            let last = config
                .last_game
                .as_ref()
                .and_then(|(f, v)| game::find_by_family_and_variant(f, *v))
                .filter(|g| g.family_and_variant().0 == family);
            self.game = last
                .into_iter()
                .chain(game::games_in_family(family))
                .find(|g| roms.contains_key(g));
            self.save = None;
        }
        self.restore_mods(config);
    }

    /// With no game picked yet (a first launch), pick one whose ROM is
    /// here: Star Force 3, or Ryuusei no Rockman 3 when the language is
    /// Japanese, then the other one, then whatever game is here.
    pub fn pick_default_family(&mut self, lang: &unic_langid::LanguageIdentifier, catalog: &Catalog, config: &Config) {
        if self.family.is_some() {
            return;
        }
        if let Some(family) = default_family(lang, catalog) {
            self.pick_family(family, catalog, config);
        }
    }

    /// What switching to the other SF3 region would pick: the same
    /// edition's version there, with the stack remembered for it, when
    /// its ROM is here and the save stays the same. `None` off SF3.
    pub fn region_counterpart(&self, catalog: &Catalog, config: &Config) -> Option<(rom::GameRef, Vec<mods::ModKey>)> {
        let game = self.game?;
        let other = match game.family_and_variant().0 {
            "sf3" => "rnr3",
            "rnr3" => "sf3",
            _ => return None,
        };
        let mut next = self.clone();
        next.pick_family(other, catalog, config);
        let target = next.game.filter(|target| *target != game && next.save.is_some() && next.save == self.save)?;
        Some((target, next.mods))
    }

    /// Whether an open editor for `game` and `path` can carry its session
    /// into this selection, including between SF3 regions of the same edition.
    pub fn keeps_editor_session(&self, game: rom::GameRef, path: &Path) -> bool {
        self.save() == Some(path)
            && self.game.is_some_and(|target| {
                target == game || sf3_region_counterpart(game, target.family.id) == Some(target)
            })
    }

    /// Switch to one concrete game, landing on its remembered (or first)
    /// save — for a host whose picker lists
    /// games rather than families.
    pub fn pick_game(&mut self, game: rom::GameRef, catalog: &Catalog, config: &Config) {
        self.family = Some(game.family_and_variant().0);
        self.game = Some(game);
        self.save = remembered_save_for_game(config, catalog, game);
        self.restore_mods(config);
    }

    /// Pick a save, which carries the concrete game it resolves to (and
    /// that version's stack). Also the programmatic pick after a delete.
    pub fn pick_save(&mut self, game: rom::GameRef, path: PathBuf, config: &Config) {
        self.game = Some(game);
        self.family = Some(game.family_and_variant().0);
        self.save = Some(path);
        self.restore_mods(config);
    }

    /// Adopt a save just created for `game` from a template.
    pub fn adopt_created_save(&mut self, game: rom::GameRef, path: PathBuf) {
        self.game = Some(game);
        self.family = Some(game.family_and_variant().0);
        self.save = Some(path);
        self.retain_mods_for_game();
    }

    /// The selected save's file was renamed, or duplicated and the copy
    /// is taking over: point at `path`, keeping the game and stack.
    pub fn follow_save_file(&mut self, path: PathBuf) {
        self.save = Some(path);
    }

    /// Drop the save — deleted, or gone from the latest scan — keeping
    /// the family, game and stack.
    pub fn clear_save(&mut self) {
        self.save = None;
    }

    /// With no save selected, land on the picked version's remembered
    /// (or first) save; the version is the user's own pick, so it stays
    /// even with no save of it left. With no version picked, the first
    /// available save anywhere in the family, fixing the game to whatever
    /// that save resolves to.
    pub fn pick_first_save(&mut self, catalog: &Catalog, config: &Config) {
        if self.save.is_some() {
            return;
        }
        if let Some(game) = self.game {
            if let Some(path) = remembered_save_for_game(config, catalog, game) {
                self.pick_save(game, path, config);
            }
            return;
        }
        if let Some((game, path)) = self
            .family
            .and_then(|family| first_available_family_save(catalog, family))
        {
            self.pick_save(game, path, config);
        }
    }

    /// Re-validate after a rescan, for a host with no download-on-pick
    /// flow: a game whose ROM is gone clears everything, a save that's
    /// gone falls back to the game's remembered (or first) save.
    pub fn reconcile(&mut self, catalog: &Catalog, config: &Config) {
        let Some(game) = self.game.filter(|game| catalog.roms.read().contains_key(game)) else {
            *self = Self::default();
            return;
        };
        self.family = Some(game.family_and_variant().0);
        if !self.save.as_ref().is_some_and(|path| has_save(catalog, game, path)) {
            self.save = remembered_save_for_game(config, catalog, game);
            self.restore_mods(config);
        }
    }
}

/// A package made for more than one version (Red Joker and Black Ace,
/// or the US and Japanese releases) is picked or dropped for all of them
/// at once, so switching versions doesn't lose it. Each other version
/// keeps its own picks of packages `game` can't use; it takes `stack`'s
/// shared ones, in `stack`'s order, ahead of them. A shared Mod there
/// replaces that version's own Mod, since a cart holds one.
fn share_mods_with_other_versions(game: rom::GameRef, stack: &[mods::ModKey], config: &mut Config) {
    let package = |(name, version): &mods::ModKey| mods::find(name, version);
    for other in game::GAMES.iter().copied().filter(|g| *g != game) {
        let (family, variant) = other.family_and_variant();
        let key = Config::version_key(family, variant);
        let own = config.last_mods_per_version.get(&key).cloned().unwrap_or_default();
        let shared: Vec<mods::ModKey> =
            stack.iter().filter(|k| package(k).is_some_and(|p| mods::supports(&p, other))).cloned().collect();
        let shared_mod = shared.iter().any(|k| package(k).is_some_and(|p| p.manifest.kind == mods::Kind::Mod));
        let kept = own.into_iter().filter(|k| {
            let p = package(k);
            !p.as_ref().is_some_and(|p| mods::supports(p, game))
                && !(shared_mod && p.is_some_and(|p| p.manifest.kind == mods::Kind::Mod))
                && !shared.iter().any(|s| s.0 == k.0)
        });
        let next = mods::normalize(shared.iter().cloned().chain(kept).collect());
        if config.last_mods_per_version.get(&key).map_or(!next.is_empty(), |old| *old != next) {
            config.last_mods_per_version.insert(key, next);
        }
    }
}

fn sf3_region_counterpart(current: rom::GameRef, family: &str) -> Option<rom::GameRef> {
    let (from, edition) = current.family_and_variant();
    match (from, family) {
        ("sf3", "rnr3") | ("rnr3", "sf3") => game::find_by_family_and_variant(family, edition),
        _ => None,
    }
}

fn has_save(catalog: &Catalog, game: rom::GameRef, path: &Path) -> bool {
    catalog
        .saves
        .read()
        .get(&game)
        .is_some_and(|saves| saves.iter().any(|s| s.path == path))
}

/// The game a first launch lands on (see [`Selection::pick_default_family`]).
fn default_family(lang: &unic_langid::LanguageIdentifier, catalog: &Catalog) -> Option<&'static str> {
    let roms = catalog.roms.read();
    let here = |family: &str| game::games_in_family(family).any(|g| roms.contains_key(&g));
    let order = if lang.language.as_str() == "ja" { ["rnr3", "sf3"] } else { ["sf3", "rnr3"] };
    order
        .into_iter()
        .filter_map(game::family_static)
        .find(|f| here(f))
        .or_else(|| {
            game::GAMES
                .iter()
                .find(|g| roms.contains_key(*g))
                .map(|g| g.family_and_variant().0)
        })
}

/// The save `game` (this version) was last used with if it's still in
/// the scan, then the family's last save if it is of this version,
/// otherwise the first save listed for it.
fn remembered_save_for_game(config: &Config, catalog: &Catalog, game: rom::GameRef) -> Option<PathBuf> {
    let saves = catalog.saves.read();
    let saves_for_game = saves.get(&game);
    let (family, variant) = game.family_and_variant();
    let remembered = [
        config.last_save_per_version.get(&Config::version_key(family, variant)),
        config.last_save_per_family.get(family),
    ]
    .into_iter()
    .flatten()
    .map(|rel| config.data_relative_to_absolute(rel))
    .find(|p| saves_for_game.is_some_and(|v| v.iter().any(|s| s.path == *p)));
    remembered.or_else(|| saves_for_game.and_then(|v| v.first().map(|s| s.path.clone())))
}

/// Pick the (game, save) to land on after a *family* selection. Prefers
/// the remembered save of any owned-ROM game in the family; otherwise
/// the first available save. Saves whose ROM isn't owned are never
/// auto-selected.
fn resolve_family_save(config: &Config, catalog: &Catalog, family: &str) -> Option<(rom::GameRef, PathBuf)> {
    // One remembered save for the family, and it names the version:
    // whichever of the family's owned games actually has that save is
    // the game to land on.
    if let Some(rel) = config.last_save_per_family.get(family) {
        let roms = catalog.roms.read();
        let abs = config.data_relative_to_absolute(rel);
        for game in game::games_in_family(family) {
            if roms.contains_key(&game) && has_save(catalog, game, &abs) {
                return Some((game, abs));
            }
        }
    }
    first_available_family_save(catalog, family)
}

/// First owned-ROM save across every game in `family`, ordered by
/// extensionless name like the picker, with the concrete game alongside
/// so callers needn't re-sniff the save.
fn first_available_family_save(catalog: &Catalog, family: &str) -> Option<(rom::GameRef, PathBuf)> {
    let roms = catalog.roms.read();
    let saves = catalog.saves.read();
    let mut candidates: Vec<(rom::GameRef, PathBuf)> = Vec::new();
    for game in game::games_in_family(family) {
        if !roms.contains_key(&game) {
            continue;
        }
        if let Some(v) = saves.get(&game) {
            candidates.extend(v.iter().map(|s| (game, s.path.clone())));
        }
    }
    candidates.sort_by(|a, b| a.1.file_stem().cmp(&b.1.file_stem()).then_with(|| a.1.cmp(&b.1)));
    candidates.into_iter().next()
}

/// [`Selection::apply_update`] for the picks remembered per version.
/// Whether any changed.
pub fn update_remembered(update: &mods::Update, config: &mut Config) -> bool {
    let mut changed = false;
    for game in game::GAMES.iter().copied() {
        let (family, variant) = game.family_and_variant();
        if let Some(stack) = config.last_mods_per_version.get_mut(&Config::version_key(family, variant)) {
            if let Some(next) = update.apply(stack, game) {
                *stack = next;
                changed = true;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests;
