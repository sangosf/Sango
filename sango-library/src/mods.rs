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
use crate::storage::{Listing, Storage};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use sango_mods::index::{Entry, Index};
pub use sango_mods::footprint::Collision as BuildCollision;
pub use sango_mods::{CardId, CardMatch, CardType, ColorOrder, Display, Editor, Error as BuildError, HiddenLabel, Kind, Netplay, Package};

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
) -> Result<Package, String> {
    let raw = storage.read(path).map_err(|e| format!("{}: {e}", path.display()))?;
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
) -> Option<(Package, Entry)> {
    let raw = storage.read(path).ok()?;
    let package = read_package(storage, path, None).ok()?;
    let fresh = Entry::describe(&package.manifest, entry.path.clone(), &raw);
    fresh.matches(name, version, &package.manifest).ok()?;
    Some((package, fresh))
}

/// Rebuild the catalog from the built-ins, the mod list, and the loose
/// packages in `listing` (a listing of [`scan_roots`]). Returns what
/// went wrong along the way, one line each, for the log and the UI;
/// a bad package is skipped, never fatal.
pub fn scan(storage: &dyn Storage, config: &Config, listing: &Listing) -> Vec<String> {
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
    // The lists fetched from the web, each kept with its packages.
    for remote in remotes(config) {
        let list_path = remote.dir.join(sango_mods::index::FILE_NAME);
        // Not fetched yet (offline since install): nothing to say.
        if storage.is_file(&list_path) {
            read_list(storage, config, &list_path, &remote.dir, true, &mut packages, &mut problems, &mut listed_files);
        }
    }
    if let Source::Local(list_path) = Source::from_setting(config) {
        let base = list_path.parent().map(Path::to_path_buf).unwrap_or_default();
        if list_path == config.mods_path().join(sango_mods::index::FILE_NAME) && !storage.is_file(&list_path) {
            // The default local list: start one, so there's a file to add to.
            let _ = storage.create_dir_all(&config.mods_path());
            let _ = storage.write(&list_path, Index::default().to_json().as_bytes());
        }
        read_list(storage, config, &list_path, &base, false, &mut packages, &mut problems, &mut listed_files);
    }

    // Loose packages anywhere under the mods folder.
    for entry in listing.entries() {
        let path = &entry.path;
        let bundled = config.bundled_mods_dir.as_ref().is_some_and(|d| path.starts_with(d));
        if path.extension().is_none_or(|e| e != sango_mods::package::EXTENSION)
            || listed_files.contains(path)
            || !(path.starts_with(config.mods_path()) || bundled)
        {
            continue;
        }
        match read_package(storage, path, None) {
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
    let mut catalog = CATALOG.write().unwrap();
    let unchanged = catalog.as_ref().is_some_and(|old| {
        old.len() == packages.len() && old.iter().zip(&packages).all(|(a, b)| same_package(a, b))
    });
    if !unchanged {
        *catalog = Some(Arc::new(packages));
    }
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
        Err(e) => return problems.push(format!("{}: {e}", list_path.display())),
    };
    let index = match Index::parse(&String::from_utf8_lossy(&raw)) {
        Ok(index) => index,
        Err(e) => return problems.push(format!("{}: {e}", list_path.display())),
    };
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
        // A remote list names every package it has; only the ones
        // fetched so far are here.
        if remote && !storage.is_file(&file) {
            continue;
        }
        match read_package(storage, &file, Some((name, version, entry))) {
            Ok(p) => push(packages, p),
            // Only a file the list points at can be swapped by hand; a
            // package at a full address is the site's.
            Err(e) => match (own && !entry.is_url())
                .then(|| replaced_package(storage, &file, name, version, entry))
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
        if let Err(e) = crate::storage::write_atomic(storage, list_path, refreshed.to_json().as_bytes()) {
            problems.push(format!("{}: {e}", list_path.display()));
        }
    }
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
/// lists (when they changed, by ETag) and every package they name that
/// isn't here yet. Call [`scan`] after.
pub async fn fetch_remote(
    http: &dyn crate::http::Http,
    storage: &dyn Storage,
    config: &Config,
) -> Result<(), String> {
    let mut errors = Vec::new();
    for remote in remotes(config) {
        let fetched = match fetch_one(http, storage, config, &remote).await {
            Ok(()) => fetch_packages(http, storage, &remote).await,
            Err(e) => Err(e),
        };
        if let Err(e) = fetched {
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

/// Every package a web list names that isn't in its folder yet or no
/// longer matches the list.
async fn fetch_packages(http: &dyn crate::http::Http, storage: &dyn Storage, remote: &Remote) -> Result<(), String> {
    let Some(index) = read_index(storage, &remote.dir.join(sango_mods::index::FILE_NAME)) else {
        return Ok(());
    };
    for (name, version, entry) in index.entries() {
        let file = remote.dir.join(format!("{name}-{version}.{}", sango_mods::package::EXTENSION));
        let current = crate::storage::read_opt(storage, &file)
            .ok()
            .flatten()
            .is_some_and(|raw| entry.verify(&raw).is_ok());
        if current {
            continue;
        }
        let package_url = entry.package_url(&remote.url);
        let body = match http
            .get(crate::http::Request {
                url: &package_url,
                if_none_match: None,
                max_len: entry.size,
                on_progress: None,
            })
            .await
        {
            Ok(crate::http::Fetch::Body { body, .. }) => body,
            Ok(_) => continue,
            Err(e) => {
                log::warn!("mods: {package_url}: {e}");
                continue;
            }
        };
        if let Err(e) = entry.verify(&body) {
            log::warn!("mods: {package_url}: {e}");
            continue;
        }
        crate::storage::write_atomic(storage, &file, &body).map_err(|e| e.to_string())?;
        log::info!("mods: fetched {name} {version}");
    }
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
        .map(|p| p.manifest.version.clone())
        .max()
}

/// The packages `game` can use, Mods first, then by title.
pub fn available_for(game: GameRef) -> Vec<Arc<Package>> {
    let mut out: Vec<_> = all().iter().filter(|p| supports(p, game)).cloned().collect();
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
/// clashes and a missing source ROM. Builds and throws the cart away,
/// so it's for when the stack changes, not for every frame.
pub fn check(roms: &Scanner, game: GameRef, mods: &[ModKey]) -> Result<(), Error> {
    if let Some(problem) = problem(game, mods) {
        return Err(problem);
    }
    let clean = roms
        .read()
        .get(&game)
        .cloned()
        .ok_or(Error::MissingRom)?;
    apply(roms, game, clean, mods).map(|_| ())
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

    #[test]
    fn the_mod_list_and_loose_packages_join_the_built_ins() {
        use crate::storage::{Entry as FileEntry, Listing};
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
}
