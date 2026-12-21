use crate::scanner;
/// A DS cart's menu icon, for the pickers that show one.
pub use sango_common_data::nds::banner_icon;
use crate::storage::{Listing, Storage};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub type GameRef = sango_gamesupport::GameRef;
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
        self.verify_header(bytes)?;
        if format!("{:x}", Sha1::digest(bytes)) != self.sha1 {
            return Err(Rejection::Checksum);
        }
        Ok(())
    }

    /// The cart code and revision, which sit in the first 0x1f bytes.
    fn verify_header(&self, head: &[u8]) -> Result<(), Rejection> {
        let revision = head.get(0x1e).copied();
        if revision != Some(self.revision) {
            return Err(Rejection::Revision(revision));
        }
        if head.get(0x0c..0x10) != Some(self.code.as_slice()) {
            return Err(Rejection::Checksum);
        }
        Ok(())
    }

    /// Whether [`Self::verify`] passes the file, hashed a megabyte at a
    /// time as it is read instead of held whole: for the recheck before
    /// each ROM use, which only needs yes or no.
    fn verify_file(&self, mut file: impl std::io::Read) -> bool {
        use std::io::Read;
        let mut head = Vec::with_capacity(0x1f);
        if (&mut file).take(0x1f).read_to_end(&mut head).is_err() || self.verify_header(&head).is_err() {
            return false;
        }
        let mut hasher = Sha1::new();
        hasher.update(&head);
        let mut buf = vec![0; 1 << 20];
        loop {
            match file.read(&mut buf) {
                Ok(0) => return format!("{:x}", hasher.finalize()) == self.sha1,
                Ok(n) => hasher.update(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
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
    /// A clean Black Ace and Red Joker of one region in `root`: the
    /// checklist's [`complete`](Sf3Checklist::complete), without making
    /// the rest of it (this is asked several times per message).
    pub fn sf3_complete(&self, root: &Path) -> bool {
        sf3_pair_complete(&self.sf3_verified(root))
    }

    /// Which releases have a clean source in `root`.
    fn sf3_verified(&self, root: &Path) -> [bool; SF3_RELEASES.len()] {
        std::array::from_fn(|i| self.sources[i].as_ref().is_some_and(|path| path.starts_with(root)))
    }

    pub fn sf3_checklist(&self, root: &Path) -> Sf3Checklist {
        Sf3Checklist {
            verified: self.sf3_verified(root),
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
/// The files are hashed at the same time, each on its own thread, as they
/// are read.
pub fn verify_sf3_sources(storage: &dyn Storage, sources: &[Option<PathBuf>; SF3_RELEASES.len()]) -> bool {
    verify_sources(storage, sources, |_| false)
}

/// The sources' size and date as they last passed
/// [`verify_sf3_sources_if_changed`].
static LAST_CLEAN: std::sync::Mutex<Vec<crate::storage::Entry>> = std::sync::Mutex::new(Vec::new());

/// [`verify_sf3_sources`], but a file whose size and date in `listing`
/// (a listing of the sources themselves) are the ones it last passed this
/// check with isn't read again. This runs before every save pick, Search
/// and Ready; the one change it misses is a ROM rewritten in place to the
/// same size with its date put back. A file without a date is always read.
pub fn verify_sf3_sources_if_changed(
    storage: &dyn Storage,
    sources: &[Option<PathBuf>; SF3_RELEASES.len()],
    listing: &Listing,
) -> bool {
    let entry = |path: &Path| {
        listing
            .entries()
            .iter()
            .find(|entry| entry.path == path && entry.modified.is_some())
            .cloned()
    };
    let last = std::mem::take(&mut *LAST_CLEAN.lock().unwrap_or_else(|e| e.into_inner()));
    let clean = verify_sources(storage, sources, |path| entry(path).is_some_and(|entry| last.contains(&entry)));
    if clean {
        *LAST_CLEAN.lock().unwrap_or_else(|e| e.into_inner()) =
            sources.iter().flatten().filter_map(|path| entry(path)).collect();
    }
    clean
}

/// Whether the sources make a pair and every one is clean, hashing the
/// ones `unchanged` doesn't vouch for at the same time.
fn verify_sources(
    storage: &dyn Storage,
    sources: &[Option<PathBuf>; SF3_RELEASES.len()],
    unchanged: impl Fn(&Path) -> bool,
) -> bool {
    let verified: [bool; SF3_RELEASES.len()] = std::array::from_fn(|i| sources[i].is_some());
    if !sf3_pair_complete(&verified) {
        return false;
    }
    let files: Vec<(&Sf3Release, &Path)> = SF3_RELEASES
        .iter()
        .zip(sources)
        .filter_map(|(release, path)| Some((release, path.as_deref()?)))
        .filter(|(_, path)| !unchanged(path))
        .collect();
    let clean = |release: &Sf3Release, path: &Path| storage.open(path).is_ok_and(|file| release.verify_file(file));
    std::thread::scope(|s| {
        let checks: Vec<_> = files
            .into_iter()
            .map(|(release, path)| s.spawn(move || clean(release, path)))
            .collect();
        checks
            .into_iter()
            .fold(true, |all, check| check.join().unwrap_or(false) && all)
    })
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("ROM for {family} v{variant} is not in the library")]
    MissingRom { family: &'static str, variant: u8 },
    #[error(transparent)]
    Mods(#[from] crate::mods::Error),
}

/// Load the scanned ROM with the Sango Mod and Patches in `mods`. The
/// scanner keeps the clean image; every session and replay consumer gets
/// its own bytes.
pub fn load(roms: &Scanner, game: GameRef, mods: &[crate::mods::ModKey]) -> Result<Vec<u8>, LoadError> {
    // The cart a pick's check just built, when it's this one.
    if let Some(cart) = crate::mods::take_checked_cart(roms, game, mods) {
        return Ok(cart);
    }
    let raw = roms.read().get(&game).cloned().ok_or(LoadError::MissingRom {
        family: game.family.id,
        variant: game.variant,
    })?;
    Ok(crate::mods::apply(roms, game, raw, mods)?)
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
        use sango_sf3::dataview::older::{found, Game};
        [found(Game::Sf1), found(Game::Sf2)]
    }
    #[cfg(not(feature = "gamesupport-sf3"))]
    {
        [false, false]
    }
}

/// The picked Mod and Patches' card pictures for the save rows, built
/// from the ROM they make: kept for one stack at a time, while the game,
/// the stack, the scanned ROMs and the installed packages are the ones
/// they came from.
struct ModCards {
    roms: Scanner,
    generation: u64,
    packages: std::sync::Arc<Vec<std::sync::Arc<crate::mods::Package>>>,
    game: GameRef,
    mods: Vec<crate::mods::ModKey>,
    /// `None`: the stack's ROM gave no card pictures (it didn't build);
    /// the rows keep the clean cart's.
    #[cfg(feature = "gamesupport-sf3")]
    cards: Option<std::sync::Arc<sango_sf3::dataview::rom::PickerCards>>,
    /// Tells this set of pictures from the ones before it (never 0).
    source: u64,
}

impl ModCards {
    fn matches(&self, roms: &Scanner, game: GameRef, mods: &[crate::mods::ModKey]) -> bool {
        self.game == game
            && self.mods == mods
            && self.generation == roms.generation()
            && self.roms.same_as(roms)
            && std::sync::Arc::ptr_eq(&self.packages, &crate::mods::all())
    }
}

static MOD_CARDS: std::sync::Mutex<Option<ModCards>> = std::sync::Mutex::new(None);

/// Where the save rows' pictures for `game` with `mods` come from, for
/// [`save_picker_icon`]: 0 the clean cart the ROM scan read (no Mod or
/// Patch picked, or the stack's ROM gave none), otherwise that stack's
/// built pictures. `None` while they aren't built: the rows show the
/// clean cart's meanwhile, and the caller starts
/// [`build_save_picker_cards`].
pub fn save_picker_source(roms: &Scanner, game: Option<GameRef>, mods: &[crate::mods::ModKey]) -> Option<u64> {
    let Some(game) = game.filter(|_| !mods.is_empty()) else {
        return Some(0);
    };
    let kept = MOD_CARDS.lock().unwrap_or_else(|e| e.into_inner());
    let kept = kept.as_ref().filter(|k| k.matches(roms, game, mods))?;
    #[cfg(feature = "gamesupport-sf3")]
    {
        Some(if kept.cards.is_some() { kept.source } else { 0 })
    }
    #[cfg(not(feature = "gamesupport-sf3"))]
    {
        let _ = kept;
        Some(0)
    }
}

/// Build the save rows' pictures for `game` with `mods`: from the save
/// editor's assets when it has built this stack's, otherwise from the
/// ROM the stack makes. Slow (the ROM and its pictures): run it off the
/// UI thread, once per stack (the caller keeps which one is building).
pub fn build_save_picker_cards(roms: &Scanner, game: GameRef, mods: &[crate::mods::ModKey]) {
    let generation = roms.generation();
    let packages = crate::mods::all();
    #[cfg(feature = "gamesupport-sf3")]
    let cards = {
        use sango_sf3::dataview::rom as sf3;
        let from_editor = crate::loadout::preview_assets(roms, game, mods).and_then(|assets| {
            assets
                .underlying_any()
                .downcast_ref::<sf3::Assets>()
                .map(sf3::picker_cards_from)
        });
        from_editor
            .or_else(|| match load(roms, game, mods) {
                Ok(rom) => sf3::picker_cards(&rom),
                Err(e) => {
                    log::warn!("save row pictures: {e}; showing the clean cart's");
                    None
                }
            })
            .map(std::sync::Arc::new)
    };
    keep_save_picker_cards(
        roms,
        generation,
        packages,
        game,
        mods,
        #[cfg(feature = "gamesupport-sf3")]
        cards,
    );
}

/// Keep the clean cart's pictures for `game` with `mods`' save rows
/// when [`build_save_picker_cards`] stopped without finishing (it
/// panicked), as when the stack's ROM gives none, so the build isn't
/// started again until the scan or the packages change.
pub fn skip_save_picker_cards(roms: &Scanner, game: GameRef, mods: &[crate::mods::ModKey]) {
    keep_save_picker_cards(
        roms,
        roms.generation(),
        crate::mods::all(),
        game,
        mods,
        #[cfg(feature = "gamesupport-sf3")]
        None,
    );
}

fn keep_save_picker_cards(
    roms: &Scanner,
    generation: u64,
    packages: std::sync::Arc<Vec<std::sync::Arc<crate::mods::Package>>>,
    game: GameRef,
    mods: &[crate::mods::ModKey],
    #[cfg(feature = "gamesupport-sf3")] cards: Option<std::sync::Arc<sango_sf3::dataview::rom::PickerCards>>,
) {
    static SOURCES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    *MOD_CARDS.lock().unwrap_or_else(|e| e.into_inner()) = Some(ModCards {
        roms: roms.clone(),
        generation,
        packages,
        game,
        mods: mods.to_vec(),
        #[cfg(feature = "gamesupport-sf3")]
        cards,
        source: SOURCES.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    });
}

/// The card data `source`'s pictures ([`save_picker_icon`]) come from,
/// for a save's `SaveData::picker_icon_id` to pick its card from the same
/// cards: the picked Mod's while they are still the ones kept; None for
/// the clean cart's (`source` 0, or replaced since).
pub fn save_picker_cards(source: u64) -> Option<std::sync::Arc<dyn std::any::Any + Send + Sync>> {
    #[cfg(feature = "gamesupport-sf3")]
    {
        if source == 0 {
            return None;
        }
        let kept = MOD_CARDS.lock().unwrap_or_else(|e| e.into_inner());
        let cards = kept.as_ref().filter(|k| k.source == source)?.cards.clone()?;
        Some(cards)
    }
    #[cfg(not(feature = "gamesupport-sf3"))]
    {
        let _ = source;
        None
    }
}

/// The picture a save's `SaveData::picker_icon_id` names, as (width,
/// height, RGBA pixels): Star Force 3's Battle Card pictures (72x54),
/// from `source` ([`save_picker_source`]): the picked Mod's when they
/// are still the ones kept, otherwise the clean cart's from the last ROM
/// scan. None without them.
pub fn save_picker_icon(source: u64, id: u32) -> Option<(u32, u32, Vec<u8>)> {
    #[cfg(feature = "gamesupport-sf3")]
    {
        let id = u16::try_from(id).ok()?;
        let modded = (source != 0)
            .then(|| {
                let kept = MOD_CARDS.lock().unwrap_or_else(|e| e.into_inner());
                let cards = kept.as_ref().filter(|k| k.source == source)?.cards.clone()?;
                Some(cards.cards.get(id as usize)?.as_ref()?.1.clone())
            })
            .flatten();
        modded
            .or_else(|| sango_sf3::dataview::picker_cards::icon(id))
            .map(|icon| (icon.width(), icon.height(), icon.into_raw()))
    }
    #[cfg(not(feature = "gamesupport-sf3"))]
    {
        let _ = (source, id);
        None
    }
}

/// A file the ROM scan reads: a DS ROM, `.nds` or `.srl` (any case).
fn is_rom_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("nds") || e.eq_ignore_ascii_case("srl"))
}

/// How many ROM files [`scan_roms`] reads and checks at once.
const SCAN_AT_ONCE: usize = 4;

/// A ROM file's bytes and, for an SF3 release, which one and whether the
/// file is a clean copy of it.
type Examined = (Vec<u8>, Option<(usize, Result<(), Rejection>)>);

/// Read `entry` and, if its header names an SF3 release, check it.
fn examine(storage: &dyn Storage, entry: &crate::storage::Entry) -> std::io::Result<Examined> {
    let buf = storage.read(&entry.path)?;
    let code = buf.get(0x0c..0x10);
    let sf3 = SF3_RELEASES
        .iter()
        .enumerate()
        .find(|(_, release)| code == Some(release.code.as_slice()))
        .map(|(index, release)| (index, release.verify(&buf)));
    Ok((buf, sf3))
}

/// [`examine`] for each of `entries`, at the same time, in their order.
fn examine_all(storage: &dyn Storage, entries: &[&crate::storage::Entry]) -> Vec<std::io::Result<Examined>> {
    std::thread::scope(|s| {
        let reads: Vec<_> = entries.iter().map(|entry| s.spawn(move || examine(storage, entry))).collect();
        reads
            .into_iter()
            .map(|read| read.join().unwrap_or_else(|_| Err(std::io::Error::other("scan thread panicked"))))
            .collect()
    })
}

/// Discover verified SF3 ROMs and optional art in the configured folder.
pub fn scan_roms(storage: &dyn Storage, listing: &Listing) -> Library {
    let mut library = Library::default();
    // Star Force 1 and 2 aren't playable, but SF3's editor draws some of
    // their Battle Card art, read from their ROMs here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut older = sango_sf3::dataview::older::Scan::default();
    // The SF3 Brother tab draws both versions' DS menu icons, read from
    // the SF3 ROMs here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut sf3_icons = sango_sf3::dataview::version_icons::Scan::default();
    // The save picker leads each save's row with a card of its folder,
    // whose element and picture are read from an SF3 ROM here.
    #[cfg(feature = "gamesupport-sf3")]
    let mut sf3_cards = sango_sf3::dataview::picker_cards::Scan::default();
    log::info!("rom scan: {} file(s) listed", listing.entries().len());
    if listing.is_empty() {
        log::warn!("rom scan: no files found: the roms folder is empty or missing");
    }
    // Reading and hashing are the cost, so up to four ROMs are read and
    // checked at once; what each turned out to be is then taken in
    // listing order, so the decisions and log lines are the same as one
    // by one. Four at a time keeps the memory to four ROMs.
    let entries = listing.entries();
    let mut next = 0;
    while next < entries.len() {
        let mut batch: Vec<&crate::storage::Entry> = Vec::new();
        let mut end = next;
        while end < entries.len() && batch.len() < SCAN_AT_ONCE {
            if is_rom_file(&entries[end].path) {
                batch.push(&entries[end]);
            }
            end += 1;
        }
        let mut examined = examine_all(storage, &batch).into_iter();
        for entry in &entries[next..end] {
            let path = entry.path.display();
            // Only DS ROM files are read: anything else in the folder (a
            // video, an archive) is never loaded into memory.
            if !is_rom_file(&entry.path) {
                log::info!("rom scan: {path} ({} bytes): skipped, not a .nds / .srl file", entry.len);
                continue;
            }
            let (buf, sf3) = match examined.next().expect("one result per ROM file") {
                Ok(examined) => examined,
                Err(e) => {
                    log::warn!("rom scan: {path}: can't read: {e}");
                    continue;
                }
            };
            let Some((index, verdict)) = sf3 else {
                #[cfg(feature = "gamesupport-sf3")]
                older.offer(&buf);
                continue;
            };
            let release = &SF3_RELEASES[index];
            let Some(game) = crate::game::find_by_rom_info(release.code, release.revision) else {
                continue;
            };
            if let Err(reason) = verdict {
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
                // The save editor signs card and ability counts with these.
                sango_sf3::dataview::rom::load_check_keys(&buf);
            }
            log::info!("rom scan: {path}: {:?}, verified retail dump", game.family_and_variant());
            library.sources[index] = Some(entry.path.clone());
            library.games.insert(game, buf);
        }
        next = end;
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
