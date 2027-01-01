//! Sango's Mods and Patches (`sango_mods`) in the library: which
//! packages exist, which a game can use, and applying a chosen stack to
//! a clean ROM.
//!
//! Packages come from these places, first one wins on a name+version:
//!
//! 1. the built-ins, which carry no game data (whatever they need is
//!    read from the player's other imported ROMs);
//! 2. Sango's main mod list ([`MAIN_LIST`]), fetched into
//!    `<data>/mods/sango`: mostly entries that hand a package to its
//!    author's own list, so adding a package goes through us and its
//!    versions don't (see `sango_mods::index`);
//! 3. the player's mod list ([`Source`]): Tango's patch `index.json`,
//!    Sango's way — a local file or folder, or a URL whose list and
//!    packages are fetched into `<data>/mods/remote`;
//! 4. any other `.sangomod` dropped into `<data>/mods`, which includes
//!    a downloaded version its list no longer has;
//! 5. the packages that ship with the program (`Config::bundled_mods_dir`,
//!    the `mods` folder the installer puts beside the exe).
//!
//! [`scan`] reads them all into the process-wide catalog the pickers,
//! the netplay check and the ROM build consult.

use crate::config::Config;
use crate::rom::{GameRef, Scanner};
use crate::storage::{Entry as FileEntry, Listing, Storage};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use sango_mods::index::{Entry, Index};
pub use sango_mods::footprint::Collision as BuildCollision;
pub use sango_mods::{Button, CardId, CardMatch, CardType, ColorOrder, Display, Editor, Error as BuildError, HiddenLabel, Kind, Netplay, Package, Startup};

/// One package version, the unit a selection, the wire and a replay
/// all name.
pub type ModKey = (String, semver::Version);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} {1} isn't available here")]
    Unknown(String, semver::Version),
    #[error("{0} doesn't support this version")]
    UnsupportedVersion(String),
    #[error("the ROM for this version isn't imported")]
    MissingRom,
    #[error(transparent)]
    Build(#[from] sango_mods::Error),
}

type Packages = Arc<Vec<Arc<Package>>>;

static CATALOG: RwLock<Option<Packages>> = RwLock::new(None);

fn builtins() -> Vec<Arc<Package>> {
    sango_mods::builtin::all().into_iter().map(Arc::new).collect()
}

/// Every package available here: the built-ins until the first
/// [`scan`], then whatever it found.
pub fn all() -> Packages {
    if let Some(packages) = CATALOG.read().unwrap().as_ref() {
        return packages.clone();
    }
    // Under the write lock, so a scan that lands between the two locks
    // isn't overwritten with the built-ins.
    CATALOG.write().unwrap().get_or_insert_with(|| Arc::new(builtins())).clone()
}

pub fn find(name: &str, version: &semver::Version) -> Option<Arc<Package>> {
    all()
        .iter()
        .find(|p| p.manifest.name == name && &p.manifest.version == version)
        .cloned()
}

/// Where the mod list comes from, as the "Mod list" setting reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// An `index.json` on disk. Its entries' paths are relative to its
    /// folder.
    Local(PathBuf),
    /// The URL of an `index.json`; packages are fetched relative to it.
    Remote(String),
}

impl Source {
    /// Blank: the local list in the data folder. `http(s)://…`: a URL,
    /// with `/index.json` added unless it names a `.json` already.
    /// Anything else: a path, to the list itself or to its folder.
    pub fn from_setting(config: &Config) -> Source {
        let raw = config.mod_list.trim();
        if raw.is_empty() {
            return Source::Local(config.mods_path().join(sango_mods::index::FILE_NAME));
        }
        if raw.starts_with("http://") || raw.starts_with("https://") {
            let url = if raw.ends_with(".json") {
                raw.to_owned()
            } else {
                format!("{}/{}", raw.trim_end_matches('/'), sango_mods::index::FILE_NAME)
            };
            return Source::Remote(url);
        }
        let path = PathBuf::from(raw);
        if path.extension().is_some_and(|e| e == "json") {
            Source::Local(path)
        } else {
            Source::Local(path.join(sango_mods::index::FILE_NAME))
        }
    }
}

/// Where a remote list and its packages are kept.
pub fn remote_dir(config: &Config) -> PathBuf {
    config.mods_path().join("remote")
}

/// Sango's main mod list, read by every install on top of the player's
/// own (`Config::main_mod_list` overrides it). Unlisted until release
/// day, when it moves to the public repo's site.
pub const MAIN_LIST: &str = "https://sango.f-00.xyz/mods/index.json";

/// A mod list fetched from the web, and the folder it's kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub url: String,
    pub dir: PathBuf,
}

/// Every mod list read from the web: Sango's main one, then the
/// player's when that is a URL.
pub fn remotes(config: &Config) -> Vec<Remote> {
    let mut out = Vec::new();
    let main = config.main_mod_list.trim();
    if !main.eq_ignore_ascii_case("off") {
        out.push(Remote {
            url: if main.is_empty() { MAIN_LIST.to_owned() } else { main.to_owned() },
            dir: config.mods_path().join("sango"),
        });
    }
    if let Source::Remote(url) = Source::from_setting(config) {
        if out.iter().all(|r| r.url != url) {
            out.push(Remote { url, dir: remote_dir(config) });
        }
    }
    out
}

/// Each package version's hash the first time a list gave it, so an
/// author can't swap a published version for a different file: two
/// players with "the same" version would run different games.
fn pins_path(config: &Config) -> PathBuf {
    config.mods_path().join("pins.json")
}

type Pins = std::collections::BTreeMap<String, std::collections::BTreeMap<semver::Version, String>>;

/// Everything [`scan`] reads, for the listing the rescan gates on.
pub fn scan_roots(config: &Config) -> Vec<PathBuf> {
    let mut roots = vec![config.mods_path()];
    roots.extend(config.bundled_mods_dir.clone());
    if let Source::Local(list) = Source::from_setting(config) {
        if let Some(dir) = list.parent().filter(|d| !d.starts_with(config.mods_path())) {
            roots.push(dir.to_path_buf());
        }
    }
    roots
}

/// Read one package file, checked against its list entry when it has
/// one.
fn read_package(
    storage: &dyn Storage,
    path: &Path,
    listed: Option<(&str, &semver::Version, &Entry)>,
    reads: &mut Reads,
) -> Result<Package, String> {
    let raw = storage.read(path).map_err(|e| {
        reads.failed();
        format!("{}: {e}", path.display())
    })?;
    if let Some((_, _, entry)) = listed {
        entry.verify(&raw).map_err(|e| e.to_string())?;
    }
    let (package, _) =
        sango_mods::package::read(std::io::Cursor::new(&raw)).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some((name, version, entry)) = listed {
        entry.matches(name, version, &package.manifest).map_err(|e| e.to_string())?;
    }
    Ok(Package {
        file: Some(path.to_path_buf()),
        ..package
    })
}

/// A listed package whose file no longer matches its entry but is still
/// a good package of that name and version, with the entry it has now.
fn replaced_package(
    storage: &dyn Storage,
    path: &Path,
    name: &str,
    version: &semver::Version,
    entry: &Entry,
    reads: &mut Reads,
) -> Option<(Package, Entry)> {
    let Ok(raw) = storage.read(path) else {
        reads.failed();
        return None;
    };
    let package = read_package(storage, path, None, reads).ok()?;
    let fresh = Entry::describe(&package.manifest, entry.path.clone(), &raw);
    fresh.matches(name, version, &package.manifest).ok()?;
    Some((package, fresh))
}

/// The settings that pick which files a [`scan`] reads.
#[derive(PartialEq)]
struct ScanSettings {
    remotes: Vec<Remote>,
    source: Source,
    mods_path: PathBuf,
    bundled: Option<PathBuf>,
}

/// Everything the catalog a [`scan`] leaves depends on: the settings,
/// every package file in the listing (by path, size and time), and
/// every other file it read or looked for. A scan with the same key
/// reads the same bytes. Files it doesn't read (`list.json`, ETags,
/// pins) are left out, so fetching a list doesn't make the next scan
/// read everything again.
struct ScanKey {
    settings: ScanSettings,
    packages: Vec<FileEntry>,
    looked: Vec<(PathBuf, Option<FileEntry>)>,
}

/// The package files in a listing: the ones a scan may read as loose
/// packages.
fn package_files(listing: &Listing) -> Vec<FileEntry> {
    listing
        .entries()
        .iter()
        .filter(|e| e.path.extension().is_some_and(|x| x == sango_mods::package::EXTENSION))
        .cloned()
        .collect()
}

/// The last [`scan`]'s key and problems, when the next scan with the
/// same key may be skipped (see [`Reads`]). Set together with
/// [`CATALOG`], under its lock.
static LAST_SCAN: std::sync::Mutex<Option<(ScanKey, Vec<String>)>> = std::sync::Mutex::new(None);

/// The catalog is process-wide: tests that scan take turns.
#[cfg(test)]
pub(crate) static SCAN_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What a [`scan`] looked at, for whether the next one may be skipped.
/// It may when every file it read or looked for is in the listing with
/// a time, or is missing from a folder the listing covers (one that
/// turns up there changes the listing), and it wrote nothing. A list
/// can name a file anywhere (`../x`, another drive, a link), and a
/// change there would not show in the listing.
struct Reads<'a> {
    listed: std::collections::HashMap<&'a Path, &'a FileEntry>,
    roots: Vec<PathBuf>,
    looked: Vec<(PathBuf, Option<FileEntry>)>,
    tracked: bool,
}

impl Reads<'_> {
    fn look(&mut self, storage: &dyn Storage, path: &Path) {
        if !self.tracked {
            return;
        }
        if let Some(&entry) = self.listed.get(path) {
            self.tracked = entry.modified.is_some();
            self.looked.push((path.to_path_buf(), Some(entry.clone())));
            return;
        }
        let under_root = self.roots.iter().any(|root| {
            path.strip_prefix(root)
                .is_ok_and(|rest| rest.components().all(|c| matches!(c, std::path::Component::Normal(_))))
        });
        self.tracked = under_root && !storage.is_file(path);
        self.looked.push((path.to_path_buf(), None));
    }

    fn wrote(&mut self) {
        self.tracked = false;
    }

    /// A file it couldn't read (one another program holds, say) may read
    /// next time with nothing in the listing changed.
    fn failed(&mut self) {
        self.tracked = false;
    }
}

/// Rebuild the catalog from the built-ins, the mod list, and the loose
/// packages in `listing` (a listing of [`scan_roots`]). Returns what
/// went wrong along the way, one line each, for the log and the UI;
/// a bad package is skipped, never fatal. Nothing is read again when
/// no file and no setting it depends on changed since the last scan:
/// the catalog is already what a scan would build.
pub fn scan(storage: &dyn Storage, config: &Config, listing: &Listing) -> Vec<String> {
    let settings = ScanSettings {
        remotes: remotes(config),
        source: Source::from_setting(config),
        mods_path: config.mods_path(),
        bundled: config.bundled_mods_dir.clone(),
    };
    let package_entries = package_files(listing);
    let listed: std::collections::HashMap<&Path, &FileEntry> =
        listing.entries().iter().map(|e| (e.path.as_path(), e)).collect();
    {
        let last = LAST_SCAN.lock().unwrap();
        if let Some((last, problems)) = last.as_ref() {
            if last.settings == settings
                && last.packages == package_entries
                && last.looked.iter().all(|(path, entry)| listed.get(path.as_path()).copied() == entry.as_ref())
            {
                log::debug!("mods: no package or list changed; the catalog stays");
                return problems.clone();
            }
        }
    }
    let mut reads = Reads {
        tracked: package_entries.iter().all(|e| e.modified.is_some()),
        listed,
        roots: scan_roots(config),
        looked: Vec::new(),
    };
    let mut problems = Vec::new();
    let mut packages = builtins();
    let push = |packages: &mut Vec<Arc<Package>>, p: Package| {
        let dup = packages
            .iter()
            .any(|q| q.manifest.name == p.manifest.name && q.manifest.version == p.manifest.version);
        if !dup {
            packages.push(Arc::new(p));
        }
    };

    let mut listed_files = std::collections::HashSet::new();
    let mut redacted = std::collections::BTreeSet::new();
    let mut offers = Vec::new();
    let mut main_offers = 0;
    // The lists fetched from the web, each kept with its packages.
    for remote in &settings.remotes {
        let list_path = remote.dir.join(sango_mods::index::FILE_NAME);
        reads.look(storage, &list_path);
        // Not fetched yet (offline since install): nothing to say.
        if storage.is_file(&list_path) {
            read_list(
                storage,
                config,
                &list_path,
                &remote.dir,
                true,
                &mut packages,
                &mut problems,
                &mut listed_files,
                &mut redacted,
                &mut offers,
                &mut reads,
            );
        }
        if remote.dir == config.mods_path().join("sango") {
            main_offers = offers.len();
        }
    }
    // The main list is read first, so its entry is each key's first.
    let main_hashes: Vec<(ModKey, String)> = if config.main_mod_list.trim().eq_ignore_ascii_case("off") {
        Vec::new()
    } else {
        offers.iter().take(main_offers).filter_map(|o: &Offer| Some((o.key(), o.entry.sha256.clone()?))).collect()
    };
    if let Source::Local(list_path) = &settings.source {
        let base = list_path.parent().map(Path::to_path_buf).unwrap_or_default();
        if *list_path == config.mods_path().join(sango_mods::index::FILE_NAME) && !storage.is_file(list_path) {
            // The default local list: start one, so there's a file to add to.
            let _ = storage.create_dir_all(&config.mods_path());
            let _ = storage.write(list_path, Index::default().to_json().as_bytes());
            reads.wrote();
        }
        reads.look(storage, list_path);
        read_list(
            storage,
            config,
            list_path,
            &base,
            false,
            &mut packages,
            &mut problems,
            &mut listed_files,
            &mut redacted,
            &mut offers,
            &mut reads,
        );
    }

    // Loose packages anywhere under the mods folder. Copies left from a
    // web list that isn't read any more come last: a package made here
    // under the same version is the one to show.
    let fetched = |e: &&FileEntry| e.path.starts_with(remote_dir(config)) || e.path.starts_with(config.mods_path().join("sango"));
    let (left_over, own): (Vec<_>, Vec<_>) = listing.entries().iter().partition(fetched);
    for entry in own.into_iter().chain(left_over) {
        let path = &entry.path;
        let bundled = config.bundled_mods_dir.as_ref().is_some_and(|d| path.starts_with(d));
        if path.extension().is_none_or(|e| e != sango_mods::package::EXTENSION)
            || listed_files.contains(path)
            || !(path.starts_with(config.mods_path()) || bundled)
        {
            continue;
        }
        match read_package(storage, path, None, &mut reads) {
            Ok(p) => push(&mut packages, p),
            Err(e) => problems.push(e),
        }
    }

    for problem in &problems {
        log::warn!("mods: {problem}");
    }
    log::info!("mods: {} packages ({} built in)", packages.len(), sango_mods::builtin::all().len());
    // The same packages as before keep the catalog it was: every cache
    // keyed by it (the save rows' and the editor's modded card art) stays
    // good, so saving a save doesn't flash the clean cart's art while
    // they're rebuilt (owner, 2026-12-15).
    // The main list's files against the ones here. Its own downloads were
    // checked as they were read.
    let main_dir = config.mods_path().join("sango");
    let mut listed_file = std::collections::BTreeMap::new();
    for (key, sha256) in main_hashes {
        let Some(file) = packages
            .iter()
            .find(|p| p.manifest.name == key.0 && p.manifest.version == key.1)
            .and_then(|p| p.file.as_ref())
        else {
            continue;
        };
        let same = file.starts_with(&main_dir)
            || match storage.read(file) {
                Ok(raw) => sango_mods::index::sha256_hex(&raw).eq_ignore_ascii_case(&sha256),
                Err(_) => continue,
            };
        listed_file.insert(key, same);
    }
    let mut seen = std::collections::HashSet::new();
    offers.retain(|o| {
        let here = packages.iter().any(|p| p.manifest.name == o.name && p.manifest.version == o.version);
        !here && seen.insert(o.key())
    });
    let web_dirs = [config.mods_path().join("sango"), remote_dir(config)];
    let downloaded = packages
        .iter()
        .filter(|p| p.file.as_ref().is_some_and(|f| web_dirs.iter().any(|d| f.starts_with(d))))
        .map(|p| (p.manifest.name.clone(), p.manifest.version.clone()))
        .collect();
    let mut catalog = CATALOG.write().unwrap();
    let unchanged = catalog.as_ref().is_some_and(|old| {
        old.len() == packages.len() && old.iter().zip(&packages).all(|(a, b)| same_package(a, b))
    });
    if !unchanged {
        *catalog = Some(Arc::new(packages));
    }
    *REDACTED.write().unwrap() = redacted;
    *DOWNLOADED.write().unwrap() = downloaded;
    *LISTED_FILE.write().unwrap() = listed_file;
    *OFFERS.write().unwrap() = Some(Arc::new(offers));
    *LAST_SCAN.lock().unwrap() = reads.tracked.then(|| {
        let key = ScanKey {
            settings,
            packages: package_entries,
            looked: reads.looked,
        };
        (key, problems.clone())
    });
    problems
}

/// Read one mod list's packages into `packages`. A remote list's
/// packages, and a local list's entries at a full address, are kept in
/// `base` as `<name>-<version>`.
#[allow(clippy::too_many_arguments)]
fn read_list(
    storage: &dyn Storage,
    config: &Config,
    list_path: &Path,
    base: &Path,
    remote: bool,
    packages: &mut Vec<Arc<Package>>,
    problems: &mut Vec<String>,
    listed_files: &mut std::collections::HashSet<PathBuf>,
    redacted: &mut std::collections::BTreeSet<ModKey>,
    offers: &mut Vec<Offer>,
    reads: &mut Reads,
) {
    let push = |packages: &mut Vec<Arc<Package>>, p: Package| {
        let dup = packages
            .iter()
            .any(|q| q.manifest.name == p.manifest.name && q.manifest.version == p.manifest.version);
        if !dup {
            packages.push(Arc::new(p));
        }
    };
    let raw = match crate::storage::read_opt(storage, list_path) {
        Ok(Some(raw)) => raw,
        Ok(None) => return problems.push(format!("{}: mod list not found", list_path.display())),
        Err(e) => {
            reads.failed();
            return problems.push(format!("{}: {e}", list_path.display()));
        }
    };
    let index = match Index::parse(&String::from_utf8_lossy(&raw)) {
        Ok(index) => index,
        Err(e) => return problems.push(format!("{}: {e}", list_path.display())),
    };
    redacted.extend(index.redacted.iter().flat_map(|(name, versions)| versions.iter().map(|v| (name.clone(), v.clone()))));
    // Sango's own list in the mods folder follows its files: a package
    // swapped in by hand under the same name and version (one a friend
    // sent) is listed as it is now.
    let own = list_path == config.mods_path().join(sango_mods::index::FILE_NAME);
    let mut refreshed = index.clone();
    let mut changed = false;
    for (name, version, entry) in index.entries() {
        let file = if remote || entry.is_url() {
            base.join(format!("{name}-{version}.{}", sango_mods::package::EXTENSION))
        } else {
            base.join(&entry.path)
        };
        listed_files.insert(file.clone());
        if remote {
            // Those here are taken out once the scan knows them all.
            offers.push(Offer {
                name: name.clone(),
                version: version.clone(),
                entry: entry.clone(),
            });
        }
        reads.look(storage, &file);
        // A remote list names every package it has; only the ones
        // fetched so far are here.
        if remote && !storage.is_file(&file) {
            continue;
        }
        match read_package(storage, &file, Some((name, version, entry)), reads) {
            Ok(p) => push(packages, p),
            // Only a file the list points at can be swapped by hand; a
            // package at a full address is the site's.
            Err(e) => match (own && !entry.is_url())
                .then(|| replaced_package(storage, &file, name, version, entry, reads))
                .flatten()
            {
                Some((p, fresh)) => {
                    log::info!("mods: {name} {version} was replaced; listing it as it is now");
                    refreshed.insert(name.clone(), version.clone(), fresh);
                    changed = true;
                    push(packages, p);
                }
                None => problems.push(e),
            },
        }
    }
    if changed {
        reads.wrote();
        if let Err(e) = crate::storage::write_atomic(storage, list_path, refreshed.to_json().as_bytes()) {
            problems.push(format!("{}: {e}", list_path.display()));
        }
    }
}

/// The versions the lists redact: here or not, they can't be picked, but
/// they still load for an opponent, a replay or a live match that uses
/// one. Set by [`scan`].
static REDACTED: RwLock<std::collections::BTreeSet<ModKey>> = RwLock::new(std::collections::BTreeSet::new());

/// Whether a list says nobody should pick this version any more.
pub fn is_redacted(name: &str, version: &semver::Version) -> bool {
    REDACTED.read().unwrap().contains(&(name.to_owned(), version.clone()))
}

/// For each package here that Sango's main list has too: whether the
/// file here is the one the list gives. Set by [`scan`].
static LISTED_FILE: RwLock<std::collections::BTreeMap<ModKey, bool>> = RwLock::new(std::collections::BTreeMap::new());

/// Whether the file here is the one on Sango's main list; `None` when
/// the list doesn't have this version (or it isn't here).
pub fn is_the_listed_file(name: &str, version: &semver::Version) -> Option<bool> {
    LISTED_FILE.read().unwrap().get(&(name.to_owned(), version.clone())).copied()
}

/// This player's copies of the packages `theirs` names, for the lobby to
/// compare (`Settings::peer_mods`). Only those that are here.
pub fn copies_of(
    theirs: &[sango_net_protocol::control::PatchInfo],
) -> Vec<sango_net_protocol::control::PatchInfo> {
    theirs
        .iter()
        .filter_map(|p| {
            Some(sango_net_protocol::control::PatchInfo {
                name: p.name.clone(),
                version: p.version.clone(),
                hash: Some(find(&p.name, &p.version)?.rom_hash()),
            })
        })
        .collect()
}

/// A package version a web list has that isn't here: it can be
/// downloaded.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub name: String,
    pub version: semver::Version,
    pub entry: Entry,
}

impl Offer {
    pub fn key(&self) -> ModKey {
        (self.name.clone(), self.version.clone())
    }
}

/// What the web lists have that isn't here. Set by [`scan`].
static OFFERS: RwLock<Option<Arc<Vec<Offer>>>> = RwLock::new(None);

/// Every version the web lists have that isn't here, redacted ones
/// included (an opponent or a replay may need one).
pub fn offers() -> Arc<Vec<Offer>> {
    OFFERS.read().unwrap().clone().unwrap_or_default()
}

/// Whether this version isn't here but can be downloaded.
pub fn can_download(name: &str, version: &semver::Version) -> bool {
    offers().iter().any(|o| o.name == name && &o.version == version)
}

/// For each package, the newest version to offer a player for download:
/// not redacted, and newer than every version already here.
pub fn new_offers() -> Vec<Offer> {
    let here = all();
    let mut newest: std::collections::BTreeMap<String, Offer> = Default::default();
    for o in offers().iter().filter(|o| !is_redacted(&o.name, &o.version)) {
        let older = here
            .iter()
            .any(|p| p.manifest.name == o.name && p.manifest.version >= o.version && !is_redacted(&o.name, &p.manifest.version));
        if !older && newest.get(&o.name).is_none_or(|q| q.version < o.version) {
            newest.insert(o.name.clone(), o.clone());
        }
    }
    newest.into_values().collect()
}

/// The packages here that came from a web list (not made or put here by
/// the player). Set by [`scan`].
static DOWNLOADED: RwLock<std::collections::BTreeSet<ModKey>> = RwLock::new(std::collections::BTreeSet::new());

/// A newer version on a web list of a package downloaded before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub name: String,
    /// The newest downloaded version here. It stays, for replays and
    /// opponents that use it.
    pub from: semver::Version,
    pub to: semver::Version,
}

impl Update {
    pub fn key(&self) -> ModKey {
        (self.name.clone(), self.to.clone())
    }

    /// The pick `stack` has instead once the new version is here, when it
    /// has the old one: an older version picked on purpose stays, and so
    /// does one whose new version isn't for `game`.
    pub fn apply(&self, stack: &[ModKey], game: GameRef) -> Option<Vec<ModKey>> {
        let at = stack.iter().position(|(n, v)| *n == self.name && *v == self.from)?;
        find(&self.name, &self.to).filter(|p| supports(p, game))?;
        let mut next = stack.to_vec();
        next[at].1 = self.to.clone();
        Some(next)
    }
}

/// The updates there are now. A player's own package gets none: its newer
/// version on a list is only offered ([`new_offers`]).
pub fn updates() -> Vec<Update> {
    new_offers().into_iter().filter_map(|o| update_of(&o)).collect()
}

/// The update downloading `offer` is, if an older version of it was
/// downloaded before.
pub fn update_of(offer: &Offer) -> Option<Update> {
    let downloaded = DOWNLOADED.read().unwrap();
    let from = downloaded.iter().filter(|(n, v)| *n == offer.name && *v < offer.version).map(|(_, v)| v).max()?;
    Some(Update {
        name: offer.name.clone(),
        from: from.clone(),
        to: offer.version.clone(),
    })
}

/// Whether two reads of a package are the same package: manifest, files,
/// texts and where it was read from.
fn same_package(a: &Package, b: &Package) -> bool {
    a.manifest == b.manifest
        && a.file == b.file
        && a.readme == b.readme
        && a.changelog == b.changelog
        && a.files == b.files
}

/// Bring every web mod list up to date: each list and its authors'
/// lists, when they changed (by ETag). No package: those are downloaded
/// when a player asks for one, or a lobby, a replay or a live match
/// needs it ([`crate::download`]). Call [`scan`] after, which says what
/// can be downloaded ([`offers`]).
pub async fn fetch_remote(
    http: &dyn crate::http::Http,
    storage: &dyn Storage,
    config: &Config,
) -> Result<(), String> {
    let mut errors = Vec::new();
    for remote in remotes(config) {
        if let Err(e) = fetch_one(http, storage, config, &remote).await {
            errors.push(e);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// Bring every web mod list itself up to date, without packages.
/// `false` when there are none.
pub async fn fetch_list(
    http: &dyn crate::http::Http,
    storage: &dyn Storage,
    config: &Config,
) -> Result<bool, String> {
    let remotes = remotes(config);
    let mut errors = Vec::new();
    for remote in &remotes {
        if let Err(e) = fetch_one(http, storage, config, remote).await {
            errors.push(e);
        }
    }
    if errors.is_empty() {
        Ok(!remotes.is_empty())
    } else {
        Err(errors.join("; "))
    }
}

/// GET `url` into `path` unless it's unchanged since the copy there (by
/// ETag, kept beside it as `<path>.etag`). The body must parse as a
/// list; a bad one leaves the old copy.
async fn fetch_cached(
    http: &dyn crate::http::Http,
    storage: &dyn Storage,
    url: &str,
    path: &Path,
) -> Result<(), String> {
    let etag_path = path.with_extension("etag");
    let etag = if storage.is_file(path) {
        crate::storage::read_opt(storage, &etag_path)
            .ok()
            .flatten()
            .map(|raw| String::from_utf8_lossy(&raw).trim().to_owned())
    } else {
        None
    };
    let fetched = http
        .get(crate::http::Request {
            url,
            if_none_match: etag.as_deref(),
            max_len: Some(16 * 1024 * 1024),
            on_progress: None,
        })
        .await
        .map_err(|e| format!("{url}: {e}"))?;
    if let crate::http::Fetch::Body { etag, body } = fetched {
        Index::parse(&String::from_utf8_lossy(&body)).map_err(|e| format!("{url}: {e}"))?;
        if let Some(dir) = path.parent() {
            storage.create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        crate::storage::write_atomic(storage, path, &body).map_err(|e| e.to_string())?;
        match etag {
            Some(etag) => {
                let _ = storage.write(&etag_path, etag.as_bytes());
            }
            None => {
                let _ = storage.remove_file(&etag_path);
            }
        }
    }
    Ok(())
}

fn read_index(storage: &dyn Storage, path: &Path) -> Option<Index> {
    let raw = crate::storage::read_opt(storage, path).ok().flatten()?;
    Index::parse(&String::from_utf8_lossy(&raw)).ok()
}

/// One web list: the list as served (`list.json`), each author's list it
/// names (`sources/<name>.json`, the last good copy when the author's
/// site is down), merged into the `index.json` the scan and downloads
/// read. A version whose hash differs from the one first seen is left
/// out (see [`pins_path`]).
async fn fetch_one(
    http: &dyn crate::http::Http,
    storage: &dyn Storage,
    config: &Config,
    remote: &Remote,
) -> Result<(), String> {
    storage.create_dir_all(&remote.dir).map_err(|e| e.to_string())?;
    let list_path = remote.dir.join("list.json");
    fetch_cached(http, storage, &remote.url, &list_path).await?;
    let mut merged = read_index(storage, &list_path).ok_or_else(|| format!("{}: unreadable", list_path.display()))?;
    let sources = std::mem::take(&mut merged.sources);
    for (name, url) in &sources {
        let path = remote.dir.join("sources").join(format!("{name}.json"));
        if let Err(e) = fetch_cached(http, storage, url, &path).await {
            log::warn!("mods: {name}'s list: {e}");
        }
        if let Some(author) = read_index(storage, &path) {
            for skipped in merged.merge_source(name, url, &author) {
                log::warn!("mods: {skipped}");
            }
        }
    }

    let pins_path = pins_path(config);
    let mut pins: Pins = crate::storage::read_opt(storage, &pins_path)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    let mut pinned = false;
    let mut swapped = Vec::new();
    for (name, version, entry) in merged.entries() {
        let Some(sha256) = &entry.sha256 else { continue };
        match pins.entry(name.clone()).or_default().entry(version.clone()) {
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(sha256.to_ascii_lowercase());
                pinned = true;
            }
            std::collections::btree_map::Entry::Occupied(o) => {
                if !o.get().eq_ignore_ascii_case(sha256) {
                    swapped.push((name.clone(), version.clone()));
                }
            }
        }
    }
    for (name, version) in swapped {
        log::warn!("mods: {name} {version} was replaced by a different file under the same version; ignoring it");
        if let Some(versions) = merged.packages.get_mut(&name) {
            versions.remove(&version);
            if versions.is_empty() {
                merged.packages.remove(&name);
            }
        }
    }
    if pinned {
        let raw = serde_json::to_vec_pretty(&pins).expect("pins serialize");
        crate::storage::write_atomic(storage, &pins_path, &raw).map_err(|e| e.to_string())?;
    }

    let index_path = remote.dir.join(sango_mods::index::FILE_NAME);
    let json = merged.to_json();
    if crate::storage::read_opt(storage, &index_path).ok().flatten().as_deref() != Some(json.as_bytes()) {
        crate::storage::write_atomic(storage, &index_path, json.as_bytes()).map_err(|e| e.to_string())?;
    }
    // From before the list was kept as served.
    let _ = storage.remove_file(&remote.dir.join("index.etag"));
    Ok(())
}

/// Author strings for display: an `Name <email>` entry shows as just the
/// name.
pub fn display_authors(authors: &[String]) -> Vec<String> {
    authors
        .iter()
        .map(|s| match mailparse::addrparse(s) {
            Ok(addrs) => addrs
                .iter()
                .filter_map(|addr| match addr {
                    mailparse::MailAddr::Single(info) => {
                        Some(info.display_name.clone().unwrap_or_else(|| info.addr.clone()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(", "),
            Err(_) => s.clone(),
        })
        .collect()
}

pub fn target(game: GameRef) -> sango_mods::RomTarget {
    let (code, revision) = game.rom_code_and_revision();
    sango_mods::RomTarget::new(*code, revision)
}

pub fn supports(package: &Package, game: GameRef) -> bool {
    package.manifest.games.contains(&target(game))
}

/// The newest version of package `name` there is for `game`, if it is
/// newer than `than`: where a remembered pick of a package that was
/// updated since (its old version gone) goes.
pub fn newer_for(name: &str, than: &semver::Version, game: GameRef) -> Option<semver::Version> {
    all()
        .iter()
        .filter(|p| p.manifest.name == name && &p.manifest.version > than && supports(p, game))
        .filter(|p| !is_redacted(name, &p.manifest.version))
        .map(|p| p.manifest.version.clone())
        .max()
}

/// The packages a player can pick for `game`, Mods first, then by title.
pub fn available_for(game: GameRef) -> Vec<Arc<Package>> {
    let mut out: Vec<_> = all()
        .iter()
        .filter(|p| supports(p, game) && !is_redacted(&p.manifest.name, &p.manifest.version))
        .cloned()
        .collect();
    out.sort_by(|a, b| (a.manifest.kind, &a.manifest.title).cmp(&(b.manifest.kind, &b.manifest.title)));
    out
}

/// The canonical form of a stack: the Mod first, then the Patches in
/// priority order (the first wins where two change the same thing), one
/// version of each package. Order is part of the stack: two players
/// with the same Patches in a different order run different games.
pub fn normalize(mods: Vec<ModKey>) -> Vec<ModKey> {
    let is_mod = |(name, version): &ModKey| find(name, version).is_some_and(|p| p.manifest.kind == Kind::Mod);
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<ModKey> = Vec::with_capacity(mods.len());
    for key in mods.iter().filter(|k| is_mod(k)).chain(mods.iter().filter(|k| !is_mod(k))) {
        if seen.insert(key.0.clone()) {
            out.push(key.clone());
        }
    }
    out
}

/// How the save viewer/editor shows a ROM running `mods`: each
/// package's `[display]`, merged.
pub fn display(mods: &[ModKey]) -> sango_gamesupport::AssetDisplay {
    let merged = mods
        .iter()
        .filter_map(|(name, version)| find(name, version))
        .fold(sango_mods::Display::default(), |d, p| d.merge(p.manifest.display));
    let editor = mods
        .iter()
        .filter_map(|(name, version)| find(name, version))
        .fold(sango_mods::Editor::default(), |e, p| e.merge(p.manifest.editor.clone()));
    let card_types = editor
        .card_types
        .iter()
        .map(|t| sango_gamesupport::CardType {
            name: t.name.clone(),
            // Checked when the package was read.
            color: t.rgb().ok().flatten(),
            strip: t.strip,
            separate_class: t.separate_class,
            folder_limit: t.folder_limit.map(|l| l as usize),
            copies: t.copies,
            copy_limit: t.copy_limit.map(|l| l as usize),
            regular: t.def_reg,
            tag: t.tag,
            ids: t.ids.iter().map(|i| i.0).collect(),
            byte: t.when.as_ref().map_or(0, |w| w.byte as usize),
            mask: t.when.as_ref().map_or(0xff, |w| w.mask),
            values: t.when.as_ref().map(|w| w.values.clone()).unwrap_or_default(),
            color_slot: t.color_order.map(|o| o.slot()),
            brother_roulette: t.brother_roulette,
        })
        .collect();
    sango_gamesupport::AssetDisplay {
        standard_letters: merged.standard_letters,
        any_version_cards: !editor.version_exclusive_cards,
        unobtainable_cards: editor.unobtainable_cards,
        card_types,
    }
}

/// How live spectating writes "Hidden" where a hidden card's name goes,
/// for `game` running `mods` (a side's stack, as its `GameInfo.mods`
/// lists it): the first package that sets `[display] hidden_label`, the
/// Patches top first and then the Mod, or else the version's own,
/// "Hidden" on the US carts and かくれた on the JP ones. Draw its
/// [`HiddenLabel::text`].
pub fn hidden_label(game: GameRef, mods: &[ModKey]) -> sango_mods::HiddenLabel {
    let packages: Vec<_> = mods.iter().filter_map(|(name, version)| find(name, version)).collect();
    packages
        .iter()
        .filter(|p| p.manifest.kind == Kind::Patch)
        .chain(packages.iter().filter(|p| p.manifest.kind == Kind::Mod))
        .find_map(|p| p.manifest.display.hidden_label)
        .unwrap_or(match game.region() {
            sango_gamesupport::Region::JP => sango_mods::HiddenLabel::Japanese,
            _ => sango_mods::HiddenLabel::Standard,
        })
}

/// What the opponent's stack has to match, as Tango's netplay tags:
/// an `isolated` package is itself at its version, a `group:NAME` one is
/// the group, and a `vanilla` one is nothing. Two players pair when
/// their lists (in stack order) are equal. An unknown package counts as isolated, so it
/// can't be waved through.
pub fn tags(mods: &[ModKey]) -> Vec<String> {
    mods.iter()
        .filter_map(|(name, version)| match find(name, version).map(|p| p.manifest.netplay.clone()) {
            Some(Netplay::Vanilla) => None,
            Some(Netplay::Group(group)) => Some(format!("group:{group}")),
            Some(Netplay::Isolated) | None => Some(format!("{name}@{version}")),
        })
        .collect()
}

/// Star Force 3's single-player same-step input on `rom`, the image a
/// single-player session is about to boot (Mod and Patches already
/// applied): the battle pad ([`sango_mods::builtin::SOLO_BATTLE_INPUT`])
/// and the touch screen ([`sango_mods::builtin::SOLO_TOUCH_INPUT`]), each
/// on its own. Any other game, or an image whose code there isn't the
/// original any more (a standalone package already did it, or another
/// package changed it), keeps that part as it is.
pub fn solo_input(game: GameRef, rom: Vec<u8>) -> Vec<u8> {
    static PACKAGES: std::sync::OnceLock<[Package; 2]> = std::sync::OnceLock::new();
    let packages = PACKAGES.get_or_init(|| {
        [
            sango_mods::builtin::solo_battle_input(),
            sango_mods::builtin::solo_touch_input(),
        ]
    });
    let target = target(game);
    let mut rom = rom;
    for package in packages {
        if !package.manifest.games.contains(&target) {
            continue;
        }
        match sango_mods::build(rom.clone(), target.clone(), &[package], &|_| None) {
            Ok(built) => rom = built.rom,
            Err(e) => log::info!("single-player {} not applied: {e}", package.manifest.title),
        }
    }
    rom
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
    let other = |t: sango_mods::RomTarget| {
        let game = crate::game::find_by_rom_info(&t.code, t.revision)?;
        roms.read().get(&game).cloned()
    };
    let stack: Vec<&Package> = stack.iter().map(|p| &**p).collect();
    Ok(sango_mods::build(clean, target(game), &stack, &other)?.rom)
}

/// Why `mods` can't be used on `game`, or `None` when it can, for a
/// picker to explain itself without building anything. Collisions are
/// only found by [`apply`], which needs the ROMs.
pub fn problem(game: GameRef, mods: &[ModKey]) -> Option<Error> {
    let mut packages = Vec::new();
    for (name, version) in mods {
        let Some(p) = find(name, version) else {
            return Some(Error::Unknown(name.clone(), version.clone()));
        };
        if !supports(&p, game) {
            return Some(Error::UnsupportedVersion(p.manifest.title.clone()));
        }
        packages.push(p);
    }
    let packages: Vec<&Package> = packages.iter().map(|p| &**p).collect();
    sango_mods::apply::order(&packages).err().map(Error::from)
}

/// Whether `mods` can be built on `game` with the ROMs this player has:
/// [`problem`]'s checks, then an actual build, which is what finds
/// clashes and a missing source ROM. A build takes a while (over 100 ms
/// for a big patch), so it's for off the window thread, when the stack
/// changes. A stack that passed for the same ROMs and packages passes
/// again without a build (see [`checked`]), and the cart built is kept
/// for the load of that stack that follows (see [`take_checked_cart`]).
pub fn check(roms: &Scanner, game: GameRef, mods: &[ModKey]) -> Result<(), Error> {
    if let Some(problem) = problem(game, mods) {
        return Err(problem);
    }
    let key = CheckKey::now(roms, game, mods);
    if passed(&key) {
        return Ok(());
    }
    let clean = roms
        .read()
        .get(&game)
        .cloned()
        .ok_or(Error::MissingRom)?;
    let cart = apply(roms, game, clean, mods)?;
    let mut passes = PASSED.lock().unwrap_or_else(|e| e.into_inner());
    passes.retain(|k| k.current(roms) && k.game_mods() != key.game_mods());
    passes.insert(0, key.clone());
    passes.truncate(PASSES_KEPT);
    drop(passes);
    if !mods.is_empty() {
        *CHECKED_CART.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, cart));
    }
    Ok(())
}

/// Whether [`check`] passed `mods` on `game` for the ROMs scanned now and
/// the packages installed now: then it passes again at once, so a pick
/// of it needn't wait for one.
pub fn checked(roms: &Scanner, game: GameRef, mods: &[ModKey]) -> bool {
    problem(game, mods).is_none() && passed(&CheckKey::now(roms, game, mods))
}

/// The cart the last passing [`check`] built, when it's `mods` on `game`
/// for the ROMs and packages here now: the load that follows a pick then
/// doesn't build it again. Taken by the first load after the check, of
/// it or of anything else (that one is dropped then: a ROM's worth of
/// memory, and the pick's load comes first when it needs one).
pub fn take_checked_cart(roms: &Scanner, game: GameRef, mods: &[ModKey]) -> Option<Vec<u8>> {
    let (key, cart) = CHECKED_CART.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    (key.current(roms) && key.game_mods() == (game, mods)).then_some(cart)
}

/// Drop the cart the last [`check`] kept, when its pick was taken without
/// waiting for it (and loaded its own).
pub fn forget_checked_cart() {
    *CHECKED_CART.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// How many stacks that passed [`check`] are kept.
const PASSES_KEPT: usize = 16;

/// The stacks that passed [`check`], the newest first.
static PASSED: std::sync::Mutex<Vec<CheckKey>> = std::sync::Mutex::new(Vec::new());

/// The cart the last passing [`check`] built, until a load takes it.
static CHECKED_CART: std::sync::Mutex<Option<(CheckKey, Vec<u8>)>> = std::sync::Mutex::new(None);

fn passed(key: &CheckKey) -> bool {
    PASSED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|k| k.current(&key.roms) && k.generation == key.generation && k.game_mods() == key.game_mods())
}

/// A stack on a game, with the ROM scan and the installed packages it
/// was checked against: another scan or another install checks again.
#[derive(Clone)]
struct CheckKey {
    roms: Scanner,
    generation: u64,
    packages: Packages,
    game: GameRef,
    mods: Vec<ModKey>,
}

impl CheckKey {
    fn now(roms: &Scanner, game: GameRef, mods: &[ModKey]) -> Self {
        Self {
            roms: roms.clone(),
            generation: roms.generation(),
            packages: all(),
            game,
            mods: mods.to_vec(),
        }
    }

    /// Whether this was checked against the ROMs and packages here now.
    fn current(&self, roms: &Scanner) -> bool {
        self.roms.same_as(roms) && self.generation == roms.generation() && Arc::ptr_eq(&self.packages, &all())
    }

    fn game_mods(&self) -> (GameRef, &[ModKey]) {
        (self.game, &self.mods)
    }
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
        assert!(!available_for(jp_ba).iter().any(|p| p.manifest.name == "sf3_jp_sound"));
        assert!(problem(us_ba, &[key("sf3_jp_sound")]).is_none());
        assert!(matches!(problem(jp_ba, &[key("sf3_jp_sound")]), Some(Error::UnsupportedVersion(_))));
        assert!(matches!(problem(us_ba, &[key("nope")]), Some(Error::Unknown(..))));
    }

    #[test]
    fn a_pick_whose_version_is_gone_moves_to_a_newer_one() {
        let us_ba = crate::game::find_by_rom_info(b"CRBE", 0).unwrap();
        let mut config = crate::config::Config::default();
        let (family, variant) = us_ba.family_and_variant();
        let at = |v: semver::Version| ("sf3_jp_sound".to_owned(), v);
        let older = semver::Version::new(0, 9, 0);
        let newest = semver::Version::new(99, 0, 0);
        config.last_mods_per_version.insert(
            crate::config::Config::version_key(family, variant),
            vec![at(older.clone()), ("gone".into(), older.clone())],
        );
        let catalog = crate::Catalog::default();
        let mut selection = crate::loadout::Selection::default();
        selection.pick_game(us_ba, &catalog, &config);
        assert_eq!(selection.mods(), &[key("sf3_jp_sound")], "updated: kept, at the version there is");
        // Nothing newer than what was picked: dropped, as before.
        config
            .last_mods_per_version
            .insert(crate::config::Config::version_key(family, variant), vec![at(newest)]);
        selection.pick_game(us_ba, &catalog, &config);
        assert!(selection.mods().is_empty());
    }

    #[test]
    fn stacks_keep_their_order() {
        // Order is kept (it's the Patches' priority); a second copy of
        // a name goes.
        assert_eq!(normalize(vec![key("b"), key("a"), key("b")]), vec![key("b"), key("a")]);
        assert!(tags(&[key("sf3_jp_sound")]).is_empty(), "vanilla");
        assert_eq!(tags(&[key("unknown")]).into_iter().collect::<Vec<_>>(), ["unknown@1.0.0"]);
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
        use sango_net_protocol::control as protocol;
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
            spectators: Default::default(),
                firmware_color: None,
                sf3_sim15: false,
                peer_mods: Vec::new(),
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
            hash: None,
        });
        assert!(!catalog.compatibility_facts(&without, &stranger).matching_mods);

        // The same name and version, but another file.
        assert_eq!(catalog.compatibility_facts(&without, &with).different_package, None);
        let mut other = with.clone();
        other.game_info.as_mut().unwrap().mods[0].hash = Some([0; 32]);
        let different = |settings: &protocol::Settings| {
            let found = catalog.compatibility_facts(&without, settings).different_package;
            found.map(|d| ((d.name, d.version), d.ours_is_listed))
        };
        assert_eq!(different(&other), Some((key("sf3_jp_sound"), None)));
        // Heard from the side that uses it too: the peer's copy of ours.
        let mut answer = without.clone();
        answer.peer_mods = copies_of(&with.game_info.as_ref().unwrap().mods);
        assert_eq!(answer.peer_mods.len(), 1);
        assert_eq!(different(&answer), None);
        answer.peer_mods[0].hash = Some([0; 32]);
        assert_eq!(different(&answer), Some((key("sf3_jp_sound"), None)));
    }

    #[test]
    fn the_mod_list_and_loose_packages_join_the_built_ins() {
        use crate::storage::{Entry as FileEntry, Listing};
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = crate::test_support::Memory::default();
        let mut config = crate::config::Config::default();
        config.data_path = std::path::PathBuf::from("/data");
        config.main_mod_list = "off".into();

        let pack = |name: &str| {
            let raw = format!(
                "format = 1
kind = \"patch\"
name = \"{name}\"
version = \"1.0.0\"
title = \"{name}\"
games = [\"CRBE_00\"]
[[changes]]
type = \"edit\"
file = \"arm9\"
offset = 0
bytes = \"00\"
"
            );
            let package = Package::new(sango_mods::Manifest::parse(&raw).unwrap());
            let mut out = std::io::Cursor::new(Vec::new());
            sango_mods::package::write(&package, None, &mut out).unwrap();
            (package, out.into_inner())
        };
        let (listed, listed_raw) = pack("listed");
        let (_, loose_raw) = pack("loose");
        let (_, tampered_raw) = pack("tampered");
        let (_, bundled_raw) = pack("bundled");
        config.bundled_mods_dir = Some(std::path::PathBuf::from("/program/mods"));
        storage.write(std::path::Path::new("/program/mods/bundled-1.0.0.sangomod"), &bundled_raw).unwrap();

        // A local list in its own folder, as the setting can name.
        let list_dir = std::path::PathBuf::from("/mylist");
        storage.write(&list_dir.join("pkgs/listed-1.0.0.sangomod"), &listed_raw).unwrap();
        storage.write(&list_dir.join("tampered-1.0.0.sangomod"), &tampered_raw).unwrap();
        let mut index = Index::default();
        index.insert(
            "listed".into(),
            semver::Version::new(1, 0, 0),
            Entry::describe(&listed.manifest, "pkgs/listed-1.0.0.sangomod".into(), &listed_raw),
        );
        let mut wrong = Entry::describe(&listed.manifest, "tampered-1.0.0.sangomod".into(), &listed_raw);
        wrong.title = "tampered".into();
        index.insert("tampered".into(), semver::Version::new(1, 0, 0), wrong);
        storage.write(&list_dir.join("index.json"), index.to_json().as_bytes()).unwrap();
        storage.write(&config.mods_path().join("loose-1.0.0.sangomod"), &loose_raw).unwrap();
        config.mod_list = "/mylist".into();
        assert_eq!(Source::from_setting(&config), Source::Local(list_dir.join("index.json")));

        let roots = scan_roots(&config);
        let listing = Listing::new(
            storage
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|(p, _)| roots.iter().any(|r| p.starts_with(r)))
                .map(|(path, data)| FileEntry {
                    path: path.clone(),
                    len: data.len() as u64,
                    modified: None,
                })
                .collect(),
        );
        let problems = scan(&storage, &config, &listing);
        let v = semver::Version::new(1, 0, 0);
        assert!(find("listed", &v).is_some());
        assert!(find("loose", &v).is_some());
        assert!(find("bundled", &v).is_some(), "the packages beside the exe load too");
        assert!(find("sf3_jp_sound", &v).is_some(), "built-ins stay");
        assert!(find("tampered", &v).is_none(), "a package that isn't what its list says is skipped");
        assert_eq!(problems.len(), 1, "{problems:?}");

        // URL settings.
        config.mod_list = "https://example.invalid/mods".into();
        assert_eq!(
            Source::from_setting(&config),
            Source::Remote("https://example.invalid/mods/index.json".into())
        );
        config.mod_list = String::new();
        assert_eq!(
            Source::from_setting(&config),
            Source::Local(config.mods_path().join("index.json"))
        );

        // Sango's own list: a package swapped in by hand under the same
        // name and version is listed as it is now, not dropped.
        let (old, old_raw) = pack("swapped");
        let mut index = Index::default();
        index.insert(
            "swapped".into(),
            v.clone(),
            Entry::describe(&old.manifest, "swapped-1.0.0.sangomod".into(), &old_raw),
        );
        let list = config.mods_path().join("index.json");
        storage.write(&list, index.to_json().as_bytes()).unwrap();
        let mut new = old.clone();
        new.manifest.title = "Swapped again".into();
        let mut out = std::io::Cursor::new(Vec::new());
        sango_mods::package::write(&new, None, &mut out).unwrap();
        let new_raw = out.into_inner();
        assert_ne!(new_raw, old_raw);
        storage.write(&config.mods_path().join("swapped-1.0.0.sangomod"), &new_raw).unwrap();
        let roots = scan_roots(&config);
        let listing = Listing::new(
            storage
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|(p, _)| roots.iter().any(|r| p.starts_with(r)))
                .map(|(path, data)| FileEntry { path: path.clone(), len: data.len() as u64, modified: None })
                .collect(),
        );
        scan(&storage, &config, &listing);
        assert_eq!(find("swapped", &v).unwrap().manifest.title, "Swapped again");
        let index = Index::parse(&String::from_utf8_lossy(&storage.read(&list).unwrap())).unwrap();
        let entry = index.entries().find(|(n, _, _)| n.as_str() == "swapped").unwrap().2;
        assert!(entry.verify(&new_raw).is_ok(), "the list follows the file");
    }

    #[test]
    fn the_hidden_label_defaults_to_the_version() {
        let us_ba = crate::game::find_by_rom_info(b"CRBE", 0).unwrap();
        let jp_ba = crate::game::find_by_rom_info(b"CRBJ", 1).unwrap();
        assert_eq!(hidden_label(us_ba, &[]), HiddenLabel::Standard);
        assert_eq!(hidden_label(jp_ba, &[]), HiddenLabel::Japanese);
        // A package that doesn't set it leaves the default.
        assert_eq!(hidden_label(us_ba, &[key("sf3_jp_sound")]), HiddenLabel::Standard);
    }

    /// A package whose title (one letter) sets its bytes but not its size.
    fn titled(name: &str, title: &str) -> (Package, Vec<u8>) {
        let raw = format!(
            "format = 1\nkind = \"patch\"\nname = \"{name}\"\nversion = \"1.0.0\"\ntitle = \"{title}\"\ngames = [\"CRBE_00\"]\n[[changes]]\ntype = \"edit\"\nfile = \"arm9\"\noffset = 0\nbytes = \"00\"\n"
        );
        let package = Package::new(sango_mods::Manifest::parse(&raw).unwrap());
        let mut out = std::io::Cursor::new(Vec::new());
        sango_mods::package::write(&package, None, &mut out).unwrap();
        (package, out.into_inner())
    }

    /// What a disk listing of the scan roots gives: each file with a time.
    fn timed_listing(storage: &crate::test_support::Memory, config: &Config, time: impl Fn(&Path) -> u64) -> Listing {
        let roots = scan_roots(config);
        Listing::new(
            storage
                .0
                .lock()
                .unwrap()
                .iter()
                // A disk walk never gives a `..`.
                .filter(|(p, _)| roots.iter().any(|r| p.starts_with(r)))
                .filter(|(p, _)| p.components().all(|c| c != std::path::Component::ParentDir))
                .map(|(path, data)| crate::storage::Entry {
                    path: path.clone(),
                    len: data.len() as u64,
                    modified: Some(time(path)),
                })
                .collect(),
        )
    }

    #[test]
    fn a_scan_with_nothing_changed_reads_nothing_again() {
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = crate::test_support::Memory::default();
        let mut config = Config::default();
        config.data_path = PathBuf::from("/gate");
        config.main_mod_list = "off".into();
        let v = semver::Version::new(1, 0, 0);
        let title = || find("gated", &v).unwrap().manifest.title.clone();

        let loose = config.mods_path().join("gated-1.0.0.sangomod");
        let (_, a) = titled("gated", "a");
        let (_, b) = titled("gated", "b");
        assert_eq!(a.len(), b.len());
        storage.write(&loose, &a).unwrap();
        storage
            .write(&config.mods_path().join(sango_mods::index::FILE_NAME), Index::default().to_json().as_bytes())
            .unwrap();
        let listing = timed_listing(&storage, &config, |_| 1);
        scan(&storage, &config, &listing);
        assert_eq!(title(), "a");

        // Swapped behind a listing that says nothing changed: not read.
        storage.write(&loose, &b).unwrap();
        scan(&storage, &config, &listing);
        assert_eq!(title(), "a", "an unchanged listing skips the scan");
        // So does a file it doesn't read (a list fetch writes these).
        storage.write(&config.mods_path().join("pins.json"), b"{}").unwrap();
        let fetched = timed_listing(&storage, &config, |_| 1);
        assert_ne!(fetched, listing);
        scan(&storage, &config, &fetched);
        assert_eq!(title(), "a", "a file the scan doesn't read changes nothing");
        // The file's new time is a change.
        let later = timed_listing(&storage, &config, |p| if p == loose { 2 } else { 1 });
        scan(&storage, &config, &later);
        assert_eq!(title(), "b");
        // A listing without times (a store that keeps none) always reads.
        let untimed = Listing::new(
            later
                .entries()
                .iter()
                .map(|e| crate::storage::Entry {
                    modified: None,
                    ..e.clone()
                })
                .collect(),
        );
        storage.write(&loose, &a).unwrap();
        scan(&storage, &config, &untimed);
        assert_eq!(title(), "a");
        storage.write(&loose, &b).unwrap();
        scan(&storage, &config, &untimed);
        assert_eq!(title(), "b");
        // A setting that picks other lists is a change too.
        storage.write(&loose, &a).unwrap();
        scan(&storage, &config, &later);
        assert_eq!(title(), "a");
        storage.write(&loose, &b).unwrap();
        config.mod_list = "/gate/nowhere".into();
        assert_eq!(scan(&storage, &config, &later).len(), 1, "the list it names is missing");
        assert_eq!(title(), "b");
        config.mod_list = String::new();

        // A list may name a file outside every folder the listing covers;
        // a scan that read one always reads again.
        storage.remove_file(&loose).unwrap();
        let outside = config.mods_path().join("../outside/gated-1.0.0.sangomod");
        storage.write(&outside, &a).unwrap();
        let (package, _) = titled("gated", "a");
        let mut index = Index::default();
        index.insert(
            "gated".into(),
            v.clone(),
            Entry::describe(&package.manifest, "../outside/gated-1.0.0.sangomod".into(), &a),
        );
        storage
            .write(&config.mods_path().join(sango_mods::index::FILE_NAME), index.to_json().as_bytes())
            .unwrap();
        let listing = timed_listing(&storage, &config, |_| 3);
        assert!(listing.entries().iter().all(|e| e.path != outside));
        assert!(scan(&storage, &config, &listing).is_empty());
        assert_eq!(title(), "a");
        // Swapped by hand: Sango's own list takes it as it is now.
        storage.write(&outside, &b).unwrap();
        assert!(scan(&storage, &config, &listing).is_empty());
        assert_eq!(title(), "b", "a file outside the listing is read every time");
    }

    /// [`crate::test_support::Memory`] with a time per file (each write
    /// is the next tick) and a count of the reads of each file.
    #[derive(Default)]
    struct Timed {
        files: crate::test_support::Memory,
        times: std::sync::Mutex<std::collections::HashMap<PathBuf, u64>>,
        clock: std::sync::atomic::AtomicU64,
        reads: std::sync::Mutex<std::collections::HashMap<PathBuf, usize>>,
        /// A file another program holds: reading it fails.
        locked: std::sync::Mutex<Option<PathBuf>>,
    }

    impl Storage for Timed {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            if self.locked.lock().unwrap().as_deref() == Some(path) {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
            let raw = self.files.read(path)?;
            *self.reads.lock().unwrap().entry(path.to_path_buf()).or_default() += 1;
            Ok(raw)
        }
        fn open(&self, path: &Path) -> std::io::Result<Box<dyn crate::storage::ReadSeek>> {
            Ok(Box::new(std::io::Cursor::new(self.read(path)?)))
        }
        fn write(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
            let tick = self.clock.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            self.times.lock().unwrap().insert(path.to_path_buf(), tick);
            self.files.write(path, data)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            self.times.lock().unwrap().remove(path);
            self.files.remove_file(path)
        }
        fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
            self.files.create_dir_all(path)
        }
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            let mut times = self.times.lock().unwrap();
            if let Some(time) = times.remove(from) {
                times.insert(to.to_path_buf(), time);
            }
            self.files.rename(from, to)
        }
        fn is_file(&self, path: &Path) -> bool {
            self.files.is_file(path)
        }
        fn list<'a>(&'a self, roots: &'a [PathBuf]) -> crate::storage::ListFuture<'a> {
            Box::pin(async move {
                let times = self.times.lock().unwrap();
                Listing::new(
                    self.files
                        .0
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|(p, _)| roots.iter().any(|root| p.starts_with(root)))
                        .map(|(path, data)| crate::storage::Entry {
                            path: path.clone(),
                            len: data.len() as u64,
                            modified: times.get(path).copied(),
                        })
                        .collect(),
                )
            })
        }
    }

    /// Serves fixed bodies by URL.
    struct Served(std::collections::HashMap<String, Vec<u8>>);

    impl crate::http::Http for Served {
        fn get<'a>(&'a self, request: crate::http::Request<'a>) -> crate::http::GetFuture<'a> {
            let body = self.0.get(request.url).cloned();
            Box::pin(async move {
                let body = body.ok_or(crate::http::Error::Status(404))?;
                Ok(crate::http::Fetch::Body { etag: None, body })
            })
        }
    }

    #[tokio::test]
    async fn a_web_list_offers_its_packages_and_downloads_none() {
        const LIST: &str = "https://offer.example.invalid/mods/index.json";
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = Timed::default();
        let mut config = Config::default();
        config.data_path = PathBuf::from("/offer");
        config.main_mod_list = "off".into();
        config.mod_list = LIST.into();
        let v = semver::Version::new(1, 0, 0);
        let (package, raw) = titled("offered", "a");
        let mut index = Index::default();
        index.insert(
            "offered".into(),
            v.clone(),
            Entry::describe(&package.manifest, "offered-1.0.0.sangomod".into(), &raw),
        );
        let http = Served(
            [
                (LIST.to_owned(), index.to_json().into_bytes()),
                ("https://offer.example.invalid/mods/offered-1.0.0.sangomod".to_owned(), raw.clone()),
            ]
            .into(),
        );
        let file = remote_dir(&config).join("offered-1.0.0.sangomod");
        let rescan = || async {
            fetch_remote(&http, &storage, &config).await.unwrap();
            let listing = storage.list(&scan_roots(&config)).await;
            scan(&storage, &config, &listing)
        };

        assert!(rescan().await.is_empty());
        assert!(!storage.is_file(&file) && find("offered", &v).is_none());
        assert!(can_download("offered", &v));

        crate::download::download(&http, &storage, &config, "offered", &v, |_| true).await.unwrap();
        assert!(rescan().await.is_empty());
        assert!(find("offered", &v).is_some() && !can_download("offered", &v));

        // Spoiled on disk: not used, and offered again.
        storage.write(&file, &titled("offered", "b").1).unwrap();
        assert_eq!(rescan().await.len(), 1);
        assert!(find("offered", &v).is_none() && can_download("offered", &v));
        *OFFERS.write().unwrap() = None;
    }

    #[tokio::test]
    async fn a_package_made_here_comes_before_a_web_list_left_behind() {
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = Timed::default();
        let mut config = Config::default();
        config.data_path = PathBuf::from("/left");
        config.main_mod_list = "off".into();
        let (_, old) = titled("zz_made", "old");
        let (_, new) = titled("zz_made", "new");
        storage.write(&remote_dir(&config).join("zz_made-1.0.0.sangomod"), &old).unwrap();
        storage.write(&config.mods_path().join("zz_made-1.0.0.sangomod"), &new).unwrap();
        let listing = storage.list(&scan_roots(&config)).await;
        scan(&storage, &config, &listing);
        let found = find("zz_made", &semver::Version::new(1, 0, 0)).unwrap();
        assert_eq!(found.manifest.title, "new");
    }

    #[tokio::test]
    async fn a_file_that_isnt_the_main_lists_is_told_apart() {
        const LIST: &str = "https://main.example.invalid/mods/index.json";
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = Timed::default();
        let mut config = Config::default();
        config.data_path = PathBuf::from("/told");
        config.main_mod_list = LIST.into();
        let v = semver::Version::new(1, 0, 0);
        let (package, raw) = titled("told", "a");
        let mut index = Index::default();
        index.insert("told".into(), v.clone(), Entry::describe(&package.manifest, "told-1.0.0.sangomod".into(), &raw));
        let http = Served([(LIST.to_owned(), index.to_json().into_bytes())].into());
        let own = config.mods_path().join("told-1.0.0.sangomod");
        let rescan = || async {
            fetch_remote(&http, &storage, &config).await.unwrap();
            let listing = storage.list(&scan_roots(&config)).await;
            scan(&storage, &config, &listing);
        };
        rescan().await;
        assert_eq!(is_the_listed_file("told", &v), None, "not here");
        storage.write(&own, &raw).unwrap();
        rescan().await;
        assert_eq!(is_the_listed_file("told", &v), Some(true));
        storage.write(&own, &titled("told", "another").1).unwrap();
        rescan().await;
        assert_eq!(is_the_listed_file("told", &v), Some(false));
        *OFFERS.write().unwrap() = None;
        LISTED_FILE.write().unwrap().clear();
    }

    #[tokio::test]
    async fn a_downloaded_package_gets_its_update_and_an_own_one_doesnt() {
        const LIST: &str = "https://update.example.invalid/mods/index.json";
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let game = crate::game::find_by_rom_info(b"CRBE", 0).unwrap();
        let storage = Timed::default();
        let mut config = Config::default();
        config.data_path = PathBuf::from("/update");
        config.main_mod_list = LIST.into();
        let (v1, v2) = (semver::Version::new(1, 0, 0), semver::Version::new(1, 1, 0));
        let pack = |name: &str, version: &semver::Version| {
            let (mut package, _) = titled(name, "a");
            package.manifest.version = version.clone();
            let mut raw = std::io::Cursor::new(Vec::new());
            sango_mods::package::write(&package, None, &mut raw).unwrap();
            (package, raw.into_inner())
        };
        // The list gives only the newest version of each.
        let served = |version: &semver::Version| {
            let mut index = Index::default();
            let mut files = std::collections::HashMap::new();
            for name in ["got", "own"] {
                let (package, raw) = pack(name, version);
                let file = format!("{name}-{version}.sangomod");
                files.insert(format!("https://update.example.invalid/mods/{file}"), raw.clone());
                index.insert(name.into(), version.clone(), Entry::describe(&package.manifest, file, &raw));
            }
            files.insert(LIST.to_owned(), index.to_json().into_bytes());
            Served(files.into_iter().collect())
        };
        storage.write(&config.mods_path().join("own-1.0.0.sangomod"), &pack("own", &v1).1).unwrap();
        let (first, second) = (served(&v1), served(&v2));
        let rescan = |http| {
            let (storage, config) = (&storage, &config);
            async move {
                fetch_remote(http, storage, config).await.unwrap();
                let listing = storage.list(&scan_roots(config)).await;
                scan(storage, config, &listing);
            }
        };
        rescan(&first).await;
        assert!(updates().is_empty(), "nothing downloaded yet");
        crate::download::download(&first, &storage, &config, "got", &v1, |_| true).await.unwrap();
        rescan(&first).await;
        assert!(updates().is_empty(), "the newest is here");

        rescan(&second).await;
        let update = Update { name: "got".into(), from: v1.clone(), to: v2.clone() };
        assert_eq!(updates(), std::slice::from_ref(&update));
        assert!(new_offers().iter().any(|o| o.name == "own"), "offered, not updated");
        let picked = vec![("got".to_owned(), v1.clone())];
        assert_eq!(update.apply(&picked, game), None, "not here yet");

        crate::download::download(&second, &storage, &config, "got", &v2, |_| true).await.unwrap();
        rescan(&second).await;
        assert!(updates().is_empty());
        assert!(find("got", &v1).is_some(), "the old one stays");
        assert_eq!(update.apply(&picked, game), Some(vec![("got".to_owned(), v2.clone())]));
        let older = vec![("got".to_owned(), semver::Version::new(0, 9, 0))];
        assert_eq!(update.apply(&older, game), None, "an older one picked on purpose stays");
        *OFFERS.write().unwrap() = None;
        DOWNLOADED.write().unwrap().clear();
        LISTED_FILE.write().unwrap().clear();
    }

    #[tokio::test]
    async fn a_redacted_version_cant_be_picked_but_still_loads() {
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = Timed::default();
        let mut config = Config::default();
        config.data_path = PathBuf::from("/redacted");
        config.main_mod_list = "off".into();
        let (package, raw) = titled("pulled", "a");
        let game = crate::game::GAMES
            .iter()
            .copied()
            .find(|g| supports(&package, g))
            .unwrap();
        storage.write(&config.mods_path().join("pulled-1.0.0.sangomod"), &raw).unwrap();
        let v = semver::Version::new(1, 0, 0);
        let list = config.mods_path().join(sango_mods::index::FILE_NAME);
        let mut index = Index::default();
        let (family, variant) = game.family_and_variant();
        config
            .last_mods_per_version
            .insert(Config::version_key(family, variant), vec![("pulled".into(), v.clone())]);
        let catalog = crate::Catalog::default();
        let mut picked_when = |redacted: bool| {
            index.redacted.clear();
            if redacted {
                index.redacted.insert("pulled".into(), vec![v.clone()]);
            }
            storage.write(&list, index.to_json().as_bytes()).unwrap();
            let listing = futures::executor::block_on(storage.list(&scan_roots(&config)));
            assert!(scan(&storage, &config, &listing).is_empty());
            assert!(find("pulled", &v).is_some(), "still loads");
            let mut selection = crate::loadout::Selection::default();
            selection.pick_game(game, &catalog, &config);
            let offered = available_for(game).iter().any(|p| p.manifest.name == "pulled");
            (offered, !selection.mods().is_empty())
        };
        assert_eq!(picked_when(false), (true, true));
        assert_eq!(picked_when(true), (false, false));
        assert_eq!(picked_when(false), (true, true));
        *REDACTED.write().unwrap() = Default::default();
    }

    #[tokio::test]
    async fn a_package_that_could_not_be_read_is_read_again() {
        let _turn = SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = Timed::default();
        let mut config = Config::default();
        config.data_path = PathBuf::from("/locked");
        config.main_mod_list = "off".into();
        let v = semver::Version::new(1, 0, 0);
        let loose = config.mods_path().join("locked-1.0.0.sangomod");
        let (_, raw) = titled("locked", "a");
        storage.write(&loose, &raw).unwrap();
        storage
            .write(&config.mods_path().join(sango_mods::index::FILE_NAME), Index::default().to_json().as_bytes())
            .unwrap();
        let listing = storage.list(&scan_roots(&config)).await;
        assert!(listing.entries().iter().all(|e| e.modified.is_some()));

        *storage.locked.lock().unwrap() = Some(loose.clone());
        assert_eq!(scan(&storage, &config, &listing).len(), 1, "held by another program");
        assert!(find("locked", &v).is_none());
        // Let go: the same listing reads it again.
        *storage.locked.lock().unwrap() = None;
        assert!(scan(&storage, &config, &listing).is_empty());
        assert!(find("locked", &v).is_some());
        // Read once, it may be skipped.
        let reads = || storage.reads.lock().unwrap().get(&loose).copied().unwrap_or(0);
        let before = reads();
        assert!(scan(&storage, &config, &listing).is_empty());
        assert_eq!(reads(), before);
    }
}
