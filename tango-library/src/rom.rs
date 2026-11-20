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

/// Discover ROMs in the library's roms directory.
///
/// `listing` is the snapshot of [`scan_roots`] the caller already
/// gathered; see [`Listing`] for why the enumeration happens there and
/// not here.
pub fn scan_roms(storage: &dyn Storage, listing: &Listing) -> std::collections::HashMap<GameRef, Vec<u8>> {
    scan_stored_roms(storage, listing)
}

/// `len` header bytes at `at` as text for the log: printable ASCII kept,
/// anything else as `\xNN`.
fn header_text(rom: &[u8], at: usize, len: usize) -> String {
    rom.get(at..at + len)
        .unwrap_or_default()
        .iter()
        .map(|&b| {
            if (0x20..0x7f).contains(&b) {
                (b as char).to_string()
            } else {
                format!("\\x{b:02x}")
            }
        })
        .collect()
}

/// A file the ROM scan reads: a DS ROM, `.nds` or `.srl` (any case).
fn is_rom_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("nds") || e.eq_ignore_ascii_case("srl"))
}

fn scan_stored_roms(storage: &dyn Storage, listing: &Listing) -> std::collections::HashMap<GameRef, Vec<u8>> {
    let mut roms = std::collections::HashMap::new();
    let mut unclean: std::collections::HashMap<GameRef, std::path::PathBuf> = std::collections::HashMap::new();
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
    // Which file each game's kept ROM came from, for the summary.
    let mut sources: std::collections::HashMap<GameRef, std::path::PathBuf> = std::collections::HashMap::new();
    for entry in listing.entries() {
        let path = entry.path.display();
        // Only DS ROM files are read: anything else in the folder (a
        // video, an archive) is never loaded into memory.
        if !is_rom_file(&entry.path) {
            log::info!("rom scan: {path} ({} bytes): skipped, not a .nds / .srl file", entry.len);
            continue;
        }
        let mut buf = match storage.read(&entry.path) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("rom scan: {path}: can't read: {e}");
                continue;
            }
        };
        // What the header says, before detection pads a trimmed dump.
        let size = buf.len();
        let crc = crc32fast::hash(&buf);
        let title = header_text(&buf, 0x00, 12);
        let code = header_text(&buf, 0x0c, 4);
        let revision = buf.get(0x1e).copied();
        log::info!(
            "rom scan: {path}: {size} bytes, header title {title:?}, code {code:?}, revision {}, CRC32 {crc:08x}",
            revision.map_or_else(|| "none".to_string(), |r| r.to_string()),
        );
        // A clean dump (header and CRC32 match), or else one whose
        // header names a supported game: used anyway, with a warning.
        let (game, clean) = if let Some(game) = crate::game::detect(&mut buf) {
            (game, true)
        } else if let Some(game) = crate::game::detect_by_header(&mut buf) {
            (game, false)
        } else {
            log::info!(
                "rom scan: {path}: not a supported SF3 game (code {code:?} revision {}); offered as a Star Force 1 / 2 art source",
                revision.map_or_else(|| "none".to_string(), |r| r.to_string()),
            );
            #[cfg(feature = "gamesupport-sf3")]
            older.offer(&buf);
            continue;
        };
        if size < game.rom_size() {
            log::info!(
                "rom scan: {path}: trimmed dump ({size} of {} bytes), padded with 0xff",
                game.rom_size()
            );
        }
        if clean {
            log::info!("rom scan: {path}: {:?}, clean dump", game.family_and_variant());
        } else {
            log::warn!(
                "rom scan: {path}: {:?} by its header, but not a clean dump (CRC32 {:08x}, clean is {:08x}); used anyway",
                game.family_and_variant(),
                crc32fast::hash(&buf),
                game.crc32(),
            );
        }
        // A clean dump of a game wins over an unclean one, whatever
        // order the files come in.
        if clean {
            if let Some(old) = unclean.remove(&game) {
                log::info!("rom scan: {path}: replaces the unclean {}", old.display());
            } else if let Some(old) = sources.get(&game) {
                log::info!("rom scan: {path}: another clean copy, replaces {}", old.display());
            }
        } else if let Some(old) = sources.get(&game) {
            log::info!("rom scan: {path}: skipped, already have {}", old.display());
            continue;
        } else {
            unclean.insert(game, entry.path.clone());
        }
        #[cfg(feature = "gamesupport-sf3")]
        {
            sf3_icons.offer(&buf);
            sf3_cards.offer(&buf);
        }
        sources.insert(game, entry.path.clone());
        roms.insert(game, buf);
    }
    #[cfg(feature = "gamesupport-sf3")]
    {
        older.finish();
        sf3_icons.finish();
        sf3_cards.finish();
    }
    let mut summary: Vec<String> = sources
        .iter()
        .map(|(game, path)| {
            format!(
                "{:?} = {}{}",
                game.family_and_variant(),
                path.display(),
                if unclean.contains_key(game) { " (unclean)" } else { "" }
            )
        })
        .collect();
    summary.sort();
    let [sf1, sf2] = older_star_force_found();
    log::info!(
        "rom scan: done: {} game(s): [{}]; Star Force 1 art {}, Star Force 2 art {}",
        summary.len(),
        summary.join(", "),
        if sf1 { "found" } else { "missing" },
        if sf2 { "found" } else { "missing" },
    );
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
