use crate::scanner;
/// A DS cart's menu icon, for the pickers that show one.
pub use tango_gamesupport_common_dataview::nds::banner_icon;
use crate::storage::{Listing, Storage};

pub type GameRef = tango_gamesupport::GameRef;
pub type Scanner = scanner::Scanner<std::collections::HashMap<GameRef, Vec<u8>>>;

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
}

/// Load the scanned ROM with the exact requested patch. The scanner keeps
/// the clean image; every session and replay consumer gets its own bytes.
/// Release the scanner lock before reading or applying a patch.
pub fn load(
    storage: &dyn Storage,
    roms: &Scanner,
    patches_path: &std::path::Path,
    game: GameRef,
    patch: Option<(&str, &semver::Version)>,
) -> Result<Vec<u8>, LoadError> {
    let raw = roms.read().get(&game).cloned().ok_or(LoadError::MissingRom {
        family: game.family.id,
        variant: game.variant,
    })?;
    match patch {
        None => Ok(raw),
        Some((name, version)) => {
            crate::patch::apply_patch(storage, &raw, game, patches_path, name, version).map_err(|source| {
                LoadError::Patch {
                    name: name.to_owned(),
                    version: version.clone(),
                    source,
                }
            })
        }
    }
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

/// Discover ROMs in the library's roms directory.
///
/// `listing` is the snapshot of [`scan_roots`] the caller already
/// gathered; see [`Listing`] for why the enumeration happens there and
/// not here.
pub fn scan_roms(storage: &dyn Storage, listing: &Listing) -> std::collections::HashMap<GameRef, Vec<u8>> {
    scan_stored_roms(storage, listing)
}

/// A file the ROM scan reads: a DS ROM, `.nds` or `.srl` (any case).
fn is_rom_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("nds") || e.eq_ignore_ascii_case("srl"))
}

fn scan_stored_roms(storage: &dyn Storage, listing: &Listing) -> std::collections::HashMap<GameRef, Vec<u8>> {
    let mut roms = std::collections::HashMap::new();
    let mut unclean = std::collections::HashMap::new();
    // Star Force 1 and 2 aren't playable, but SF3's editor draws some of
    // their Battle Card art, read from their ROMs here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut older = tango_gamesupport_sf3::dataview::older::Scan::default();
    // The SF3 Brother tab draws both versions' DS menu icons, read from
    // the SF3 ROMs here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut sf3_icons = tango_gamesupport_sf3::dataview::version_icons::Scan::default();
    for entry in listing.entries() {
        // Only DS ROM files are read: anything else in the folder (a
        // video, an archive) is never loaded into memory.
        if !is_rom_file(&entry.path) {
            log::debug!("rom scan: {}: not a .nds / .srl file, skipped", entry.path.display());
            continue;
        }
        let mut buf = match storage.read(&entry.path) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("{}: {e}", entry.path.display());
                continue;
            }
        };
        // A clean dump (header and CRC32 match), or else one whose
        // header names a supported game: used anyway, with a warning.
        let (game, clean) = if let Some(game) = crate::game::detect(&mut buf) {
            (game, true)
        } else if let Some(game) = crate::game::detect_by_header(&mut buf) {
            (game, false)
        } else {
            log::debug!("rom scan: {}: not a recognized rom", entry.path.display());
            #[cfg(feature = "gamesupport-sf3")]
            older.offer(&buf);
            continue;
        };
        if clean {
            log::info!("rom scan: {}: {:?}", entry.path.display(), game.family_and_variant());
        } else {
            log::warn!(
                "rom scan: {}: {:?}, but not a clean dump (CRC32 mismatch); used anyway",
                entry.path.display(),
                game.family_and_variant(),
            );
        }
        // A clean dump of a game wins over an unclean one, whatever
        // order the files come in.
        if clean {
            unclean.remove(&game);
        } else if roms.contains_key(&game) {
            continue;
        } else {
            unclean.insert(game, entry.path.clone());
        }
        #[cfg(feature = "gamesupport-sf3")]
        sf3_icons.offer(&buf);
        roms.insert(game, buf);
    }
    #[cfg(feature = "gamesupport-sf3")]
    {
        older.finish();
        sf3_icons.finish();
    }
    *UNCLEAN.write().unwrap_or_else(|e| e.into_inner()) = unclean;
    roms
}

/// The games whose ROM in the last scan isn't a clean dump, with its file.
static UNCLEAN: std::sync::LazyLock<std::sync::RwLock<std::collections::HashMap<GameRef, std::path::PathBuf>>> =
    std::sync::LazyLock::new(Default::default);

/// The file of `game`'s ROM when the last scan found only an unclean
/// dump of it (its header names the game but the CRC32 isn't the clean
/// dump's). Sango plays it anyway; the UI warns.
pub fn unclean_rom(game: GameRef) -> Option<std::path::PathBuf> {
    UNCLEAN.read().unwrap_or_else(|e| e.into_inner()).get(&game).cloned()
}
