use crate::scanner;
/// A DS cart's menu icon, for the pickers that show one.
pub use tango_gamesupport_common_dataview::nds::banner_icon;
use crate::storage::{Listing, Storage};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub type GameRef = tango_gamesupport::GameRef;
pub type Scanner = scanner::Scanner<Library>;

pub struct Sf3Release {
    pub code: &'static [u8; 4],
    pub revision: u8,
    sha1: &'static str,
}

pub const SF3_RELEASES: [Sf3Release; 4] = [
    Sf3Release {
        code: b"CRRE",
        revision: 0,
        sha1: "f7f55361305c7bacba775537c20abbdf26041e67",
    },
    Sf3Release {
        code: b"CRBE",
        revision: 0,
        sha1: "882eea04f7cc46ffd8aa17fd030d3f6366d112e1",
    },
    Sf3Release {
        code: b"CRRJ",
        revision: 1,
        sha1: "eab4677a8b1bf28eb15dad2398f7c2a7fd15c117",
    },
    Sf3Release {
        code: b"CRBJ",
        revision: 1,
        sha1: "00bac5447254891f2d1c53b254d23d80318d2c7b",
    },
];

impl Sf3Release {
    fn verify(&self, bytes: &[u8]) -> Result<(), Rejection> {
        let revision = bytes.get(0x1e).copied();
        if revision != Some(self.revision) {
            return Err(Rejection::Revision(revision));
        }
        if bytes.get(0x0c..0x10) != Some(self.code.as_slice())
            || format!("{:x}", Sha1::digest(bytes)) != self.sha1
        {
            return Err(Rejection::Checksum);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    Revision(Option<u8>),
    Checksum,
}

#[derive(Debug, Clone)]
pub struct RejectedRom {
    pub path: PathBuf,
    pub reason: Rejection,
}

#[derive(Debug, Default, Clone)]
pub struct Sf3Checklist {
    pub verified: [bool; SF3_RELEASES.len()],
    pub rejected: [Vec<RejectedRom>; SF3_RELEASES.len()],
}

/// The SF3 releases by region, as indexes into [`SF3_RELEASES`]: Mega
/// Man Star Force 3 (US) and Ryuusei no Rockman 3 (Japan), each as
/// (Black Ace, Red Joker). Sango needs both versions of one region.
pub const SF3_REGION_PAIRS: [[usize; 2]; 2] = [[1, 0], [3, 2]];

/// Whether `verified` (by [`SF3_RELEASES`] index) holds both versions of
/// one region.
pub fn sf3_pair_complete(verified: &[bool; SF3_RELEASES.len()]) -> bool {
    SF3_REGION_PAIRS.iter().any(|pair| pair.iter().all(|&i| verified[i]))
}

impl Sf3Checklist {
    /// Both versions of one region are verified (see [`SF3_REGION_PAIRS`]).
    pub fn complete(&self) -> bool {
        sf3_pair_complete(&self.verified)
    }
}

#[derive(Default)]
pub struct Library {
    games: HashMap<GameRef, Vec<u8>>,
    sources: [Option<PathBuf>; SF3_RELEASES.len()],
    rejected: [Vec<RejectedRom>; SF3_RELEASES.len()],
}

impl std::ops::Deref for Library {
    type Target = HashMap<GameRef, Vec<u8>>;

    fn deref(&self) -> &Self::Target {
        &self.games
    }
}

impl Library {
    /// A clean Black Ace and Red Joker of one region in `root`.
    pub fn sf3_complete(&self, root: &Path) -> bool {
        self.sf3_checklist(root).complete()
    }

    pub fn sf3_checklist(&self, root: &Path) -> Sf3Checklist {
        Sf3Checklist {
            verified: std::array::from_fn(|i| self.sources[i].as_ref().is_some_and(|path| path.starts_with(root))),
            rejected: std::array::from_fn(|i| self.rejected[i].iter().filter(|item| item.path.starts_with(root)).cloned().collect()),
        }
    }

    pub fn sf3_sources(&self) -> [Option<PathBuf>; SF3_RELEASES.len()] {
        self.sources.clone()
    }

    #[cfg(test)]
    pub(crate) fn with_games(games: impl IntoIterator<Item = (GameRef, Vec<u8>)>) -> Self {
        Self { games: games.into_iter().collect(), ..Self::default() }
    }
}

/// Recheck the selected sources even if their file metadata is unchanged:
/// every one found must still be clean, and they must still make a pair.
pub fn verify_sf3_sources(storage: &dyn Storage, sources: &[Option<PathBuf>; SF3_RELEASES.len()]) -> bool {
    let verified: [bool; SF3_RELEASES.len()] = std::array::from_fn(|i| sources[i].is_some());
    sf3_pair_complete(&verified)
        && SF3_RELEASES.iter().zip(sources).all(|(release, path)| match path {
            Some(path) => storage.read(path).ok().is_some_and(|bytes| release.verify(&bytes).is_ok()),
            None => true,
        })
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("ROM for {family} v{variant} is not in the library")]
    MissingRom { family: &'static str, variant: u8 },
    #[error("apply {name} {version}: {source}")]
    Patch {
        name: String,
        version: semver::Version,
        #[source]
        source: crate::patch::Error,
    },
    #[error(transparent)]
    Mods(#[from] crate::mods::Error),
}

/// Load the scanned ROM with the exact requested patch, then the Sango
/// Mod and Patches in `mods`. The scanner keeps the clean image; every
/// session and replay consumer gets its own bytes. Release the scanner
/// lock before reading or applying a patch.
pub fn load(
    storage: &dyn Storage,
    roms: &Scanner,
    patches_path: &std::path::Path,
    game: GameRef,
    patch: Option<(&str, &semver::Version)>,
    mods: &[crate::mods::ModKey],
) -> Result<Vec<u8>, LoadError> {
    let raw = roms.read().get(&game).cloned().ok_or(LoadError::MissingRom {
        family: game.family.id,
        variant: game.variant,
    })?;
    let patched = match patch {
        None => raw,
        Some((name, version)) => {
            crate::patch::apply_patch(storage, &raw, game, patches_path, name, version).map_err(|source| {
                LoadError::Patch {
                    name: name.to_owned(),
                    version: version.clone(),
                    source,
                }
            })?
        }
    };
    Ok(crate::mods::apply(roms, game, patched, mods)?)
}

/// Everything [`scan_roms`] reads: the configured roms dir. Feeds the
/// scanner's change-detection fingerprint so an unchanged-on-disk rescan
/// can be skipped. (Sango doesn't look for a Steam Legacy Collection
/// install: ROMs only come from the roms folder.)
pub fn scan_roots(roms_path: &std::path::Path) -> Vec<std::path::PathBuf> {
    vec![roms_path.to_path_buf()]
}

/// Whether the last ROM scan found a Star Force 1 and a Star Force 2
/// cart (any version or region): the source of the older Battle Card
/// pictures some SF3 Noise Cards borrow. Both false without SF3 support.
pub fn older_star_force_found() -> [bool; 2] {
    #[cfg(feature = "gamesupport-sf3")]
    {
        use tango_gamesupport_sf3::dataview::older::{found, Game};
        [found(Game::Sf1), found(Game::Sf2)]
    }
    #[cfg(not(feature = "gamesupport-sf3"))]
    {
        [false, false]
    }
}

/// The picture a save's `SaveData::picker_icon_id` names, from the last
/// ROM scan, as (width, height, RGBA pixels): Star Force 3's Battle Card
/// pictures (72x54). None without it.
pub fn save_picker_icon(id: u32) -> Option<(u32, u32, Vec<u8>)> {
    #[cfg(feature = "gamesupport-sf3")]
    {
        tango_gamesupport_sf3::dataview::picker_cards::icon(u16::try_from(id).ok()?)
            .map(|icon| (icon.width(), icon.height(), icon.into_raw()))
    }
    #[cfg(not(feature = "gamesupport-sf3"))]
    {
        let _ = id;
        None
    }
}

/// A file the ROM scan reads: a DS ROM, `.nds` or `.srl` (any case).
fn is_rom_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("nds") || e.eq_ignore_ascii_case("srl"))
}

/// Discover verified SF3 ROMs and optional art in the configured folder.
pub fn scan_roms(storage: &dyn Storage, listing: &Listing) -> Library {
    let mut library = Library::default();
    // Star Force 1 and 2 aren't playable, but SF3's editor draws some of
    // their Battle Card art, read from their ROMs here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut older = tango_gamesupport_sf3::dataview::older::Scan::default();
    // The SF3 Brother tab draws both versions' DS menu icons, read from
    // the SF3 ROMs here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut sf3_icons = tango_gamesupport_sf3::dataview::version_icons::Scan::default();
    // The save picker leads each save's row with a card of its folder,
    // whose element and picture are read from an SF3 ROM here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut sf3_cards = tango_gamesupport_sf3::dataview::picker_cards::Scan::default();
    log::info!("rom scan: {} file(s) listed", listing.entries().len());
    if listing.is_empty() {
        log::warn!("rom scan: no files found: the roms folder is empty or missing");
    }
    for entry in listing.entries() {
        let path = entry.path.display();
        // Only DS ROM files are read: anything else in the folder (a
        // video, an archive) is never loaded into memory.
        if !is_rom_file(&entry.path) {
            log::info!("rom scan: {path} ({} bytes): skipped, not a .nds / .srl file", entry.len);
            continue;
        }
        let buf = match storage.read(&entry.path) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("rom scan: {path}: can't read: {e}");
                continue;
            }
        };
        let code = buf.get(0x0c..0x10);
        let Some((index, release)) = SF3_RELEASES.iter().enumerate().find(|(_, release)| {
            code == Some(release.code.as_slice())
        }) else {
            #[cfg(feature = "gamesupport-sf3")]
            older.offer(&buf);
            continue;
        };
        let Some(game) = crate::game::find_by_rom_info(release.code, release.revision) else {
            continue;
        };
        if let Err(reason) = release.verify(&buf) {
            log::warn!("rom scan: {path}: {:?}, rejected ({reason:?})", game.family_and_variant());
            library.rejected[index].push(RejectedRom { path: entry.path.clone(), reason });
            continue;
        }
        if library.sources[index].is_some() {
            log::info!("rom scan: {path}: duplicate verified copy of {:?}", game.family_and_variant());
            continue;
        }
        #[cfg(feature = "gamesupport-sf3")]
        {
            sf3_icons.offer(&buf);
            sf3_cards.offer(&buf);
        }
        log::info!("rom scan: {path}: {:?}, verified retail dump", game.family_and_variant());
        library.sources[index] = Some(entry.path.clone());
        library.games.insert(game, buf);
    }
    #[cfg(feature = "gamesupport-sf3")]
    {
        older.finish();
        sf3_icons.finish();
        sf3_cards.finish();
    }
    let [sf1, sf2] = older_star_force_found();
    log::info!(
        "rom scan: done: {} verified SF3 games; Star Force 1 art {}, Star Force 2 art {}",
        library.games.len(),
        if sf1 { "found" } else { "missing" },
        if sf2 { "found" } else { "missing" },
    );
    library
}

#[cfg(all(test, feature = "gamesupport-sf3"))]
mod tests;
