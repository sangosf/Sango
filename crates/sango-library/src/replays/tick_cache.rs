//! The replay list's tick counts, kept between launches.
//!
//! [`compute_stats`] reads a whole replay to count its ticks, and a launch
//! would otherwise do that again for every replay in the folder.
//! [`TickCache`] keeps each count in one small file in the cache folder
//! ([`Config::cache_path`](crate::config::Config::cache_path): the
//! platform cache folder, `%LOCALAPPDATA%\Sango` on Windows, not the data
//! folder; `<data>/cache` only for a host without one), keyed by the
//! replay's path, size and time and stamped with the replay format and
//! counting versions, so a changed file or a changed counter is counted
//! again. A file that is missing, unreadable or of another version
//! reads as empty.

use super::{compute_stats, ReplayStats, ScannedReplay};
use crate::storage::{self, Storage};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const FILE_NAME: &str = "replay-ticks.json";

/// This file's own layout: bump with a change to [`Disk`] or [`Ticks`].
const LAYOUT: u32 = 1;

/// New counts written out together: what a quit part way through a
/// folder loses at most.
const SAVE_EVERY: usize = 16;

#[derive(serde::Serialize, serde::Deserialize, PartialEq, Eq, Clone, Copy, Debug)]
struct Version {
    layout: u32,
    /// [`sango_replay::VERSION`].
    replay: u8,
    /// [`sango_replay::TICK_COUNT_VERSION`].
    count: u32,
}

impl Version {
    fn current() -> Self {
        Self {
            layout: LAYOUT,
            replay: sango_replay::VERSION,
            count: sango_replay::TICK_COUNT_VERSION,
        }
    }
}

/// One replay's count, and the size and time it was counted at.
#[derive(serde::Serialize, serde::Deserialize, PartialEq, Eq, Clone, Copy, Debug)]
struct Ticks {
    len: u64,
    modified: u64,
    tick_count: u32,
    is_complete: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Disk {
    version: Version,
    /// By path relative to the replays folder, `/`-separated.
    replays: BTreeMap<String, Ticks>,
}

/// The counts of one cache file, as read from disk plus what was counted
/// since.
struct Loaded {
    file: PathBuf,
    root: PathBuf,
    replays: BTreeMap<String, Ticks>,
    /// Changes not yet written to `file`.
    unsaved: usize,
}

impl Loaded {
    fn read(storage: &dyn Storage, cache_path: &Path, replays_path: &Path) -> Self {
        let file = cache_path.join(FILE_NAME);
        let replays = match storage::read_opt(storage, &file) {
            Ok(Some(raw)) => match serde_json::from_slice::<Disk>(&raw) {
                Ok(disk) if disk.version == Version::current() => disk.replays,
                Ok(_) => BTreeMap::new(),
                Err(e) => {
                    log::debug!("{}: {e}", file.display());
                    BTreeMap::new()
                }
            },
            Ok(None) => BTreeMap::new(),
            Err(e) => {
                log::debug!("{}: {e}", file.display());
                BTreeMap::new()
            }
        };
        Self {
            file,
            root: replays_path.to_path_buf(),
            replays,
            unsaved: 0,
        }
    }

    fn key(&self, path: &Path) -> String {
        match path.strip_prefix(&self.root) {
            Ok(rel) => rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
            // Not something the scanner hands out; kept whole so it can't
            // stand in for a file inside the folder.
            Err(_) => path.to_string_lossy().into_owned(),
        }
    }

    fn get(&self, replay: &ScannedReplay) -> Option<ReplayStats> {
        let modified = replay.modified?;
        let t = self.replays.get(&self.key(&replay.path))?;
        (t.len == replay.len && t.modified == modified).then_some(ReplayStats {
            tick_count: t.tick_count,
            round_count: None,
            is_complete: t.is_complete,
        })
    }

    fn insert(&mut self, replay: &ScannedReplay, stats: &ReplayStats) {
        // Without a time a rewrite of the same size can't be told apart.
        let Some(modified) = replay.modified else {
            return;
        };
        let ticks = Ticks {
            len: replay.len,
            modified,
            tick_count: stats.tick_count,
            is_complete: stats.is_complete,
        };
        if self.replays.insert(self.key(&replay.path), ticks) != Some(ticks) {
            self.unsaved += 1;
        }
    }

    fn save(&mut self, storage: &dyn Storage) -> std::io::Result<()> {
        if self.unsaved == 0 {
            return Ok(());
        }
        /// [`Disk`] as written: borrowed, to not copy the counts.
        #[derive(serde::Serialize)]
        struct Out<'a> {
            version: Version,
            replays: &'a BTreeMap<String, Ticks>,
        }
        let raw = serde_json::to_vec(&Out {
            version: Version::current(),
            replays: &self.replays,
        })
        .map_err(std::io::Error::other)?;
        storage::write_atomic(storage, &self.file, &raw)?;
        self.unsaved = 0;
        Ok(())
    }
}

/// [`compute_stats`] results kept in `<cache>/replay-ticks.json`, shared
/// by the workers counting a folder's replays. Cheap to clone: clones
/// share the counts.
#[derive(Clone, Default)]
pub struct TickCache(std::sync::Arc<std::sync::Mutex<Option<Loaded>>>);

impl TickCache {
    /// The cache file for these folders, read the first time and again
    /// when either folder changes (after writing out the old one).
    fn loaded<'a>(
        slot: &'a mut Option<Loaded>,
        storage: &dyn Storage,
        cache_path: &Path,
        replays_path: &Path,
    ) -> &'a mut Loaded {
        if let Some(old) = slot
            .as_mut()
            .filter(|l| l.file != cache_path.join(FILE_NAME) || l.root != replays_path)
        {
            if let Err(e) = old.save(storage) {
                log::warn!("{}: {e}", old.file.display());
            }
            *slot = None;
        }
        slot.get_or_insert_with(|| Loaded::read(storage, cache_path, replays_path))
    }

    /// [`compute_stats`] for `replay`, from the kept count when the file
    /// is the size and time it was counted at. A new count is kept and,
    /// every few, written out; [`finish`](Self::finish) writes the rest.
    /// Call on a worker thread: a miss reads the whole replay.
    pub fn stats(
        &self,
        storage: &dyn Storage,
        cache_path: &Path,
        replays_path: &Path,
        replay: &ScannedReplay,
    ) -> Result<ReplayStats, sango_replay::DecodeError> {
        let lock = || self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(kept) = Self::loaded(&mut lock(), storage, cache_path, replays_path).get(replay) {
            return Ok(kept);
        }
        // Counted with the lock released, so other workers' hits go on.
        let stats = compute_stats(storage, &replay.path)?;
        let mut slot = lock();
        let cache = Self::loaded(&mut slot, storage, cache_path, replays_path);
        cache.insert(replay, &stats);
        if cache.unsaved >= SAVE_EVERY {
            if let Err(e) = cache.save(storage) {
                log::warn!("{}: {e}", cache.file.display());
            }
        }
        Ok(stats)
    }

    /// Forget the replays not in `live` (the folder's replays now) and
    /// write out what changed. Nothing to do before the first
    /// [`stats`](Self::stats).
    pub fn finish<'a>(&self, storage: &dyn Storage, live: impl IntoIterator<Item = &'a Path>) -> std::io::Result<()> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some(cache) = slot.as_mut() else {
            return Ok(());
        };
        let live: std::collections::HashSet<String> = live.into_iter().map(|p| cache.key(p)).collect();
        let before = cache.replays.len();
        cache.replays.retain(|key, _| live.contains(key));
        cache.unsaved += before - cache.replays.len();
        cache.save(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Memory;

    /// [`Memory`] that counts the opens of each file.
    #[derive(Default)]
    struct Counted {
        files: Memory,
        opens: std::sync::Mutex<std::collections::HashMap<PathBuf, usize>>,
    }

    impl Storage for Counted {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            self.files.read(path)
        }
        fn open(&self, path: &Path) -> std::io::Result<Box<dyn crate::storage::ReadSeek>> {
            *self.opens.lock().unwrap().entry(path.to_path_buf()).or_default() += 1;
            self.files.open(path)
        }
        fn write(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
            self.files.write(path, data)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            self.files.remove_file(path)
        }
        fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
            self.files.create_dir_all(path)
        }
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            self.files.rename(from, to)
        }
        fn is_file(&self, path: &Path) -> bool {
            self.files.is_file(path)
        }
        fn list<'a>(&'a self, roots: &'a [PathBuf]) -> crate::storage::ListFuture<'a> {
            self.files.list(roots)
        }
    }

    impl Counted {
        fn opens(&self, path: &Path) -> usize {
            self.opens.lock().unwrap().get(path).copied().unwrap_or(0)
        }
    }

    /// A recording of `ticks` input pairs, ended on the sentinel or cut
    /// off mid-match.
    fn replay_bytes(ticks: u16, complete: bool) -> Vec<u8> {
        let mut out =
            sango_replay::encode_header(sango_replay::VERSION, 0, &Default::default(), [0; 16], [b"a", b"b"]).unwrap();
        let mut w = sango_replay::stream::Writer::new(Vec::new());
        for i in 0..ticks {
            let input = |keys| sango_replay::stream::Input { keys, touch: None };
            w.push([input(i), input(i / 3)]).unwrap();
        }
        let records = if complete {
            w.finish().unwrap()
        } else {
            std::mem::take(w.get_mut())
        };
        out.extend(records);
        out
    }

    fn scanned(storage: &Counted, path: &Path, modified: Option<u64>) -> ScannedReplay {
        ScannedReplay {
            path: path.to_path_buf(),
            local_player_index: 0,
            metadata: Default::default(),
            len: storage.files.read(path).unwrap().len() as u64,
            modified,
        }
    }

    fn same(a: ReplayStats, b: ReplayStats) -> bool {
        (a.tick_count, a.round_count, a.is_complete) == (b.tick_count, b.round_count, b.is_complete)
    }

    #[test]
    fn kept_counts_match_a_fresh_count_and_survive_a_relaunch() {
        let storage = Counted::default();
        let (cache_dir, root) = (Path::new("/cache"), Path::new("/replays"));
        let files = [
            (root.join("a.sangoreplay"), replay_bytes(300, true)),
            (root.join("nested/b.sangoreplay"), replay_bytes(41, false)),
            (root.join("c.sangoreplay"), replay_bytes(0, true)),
        ];
        for (path, raw) in &files {
            storage.write(path, raw).unwrap();
        }
        let replays: Vec<_> = files.iter().map(|(p, _)| scanned(&storage, p, Some(7))).collect();
        let fresh: Vec<_> = replays
            .iter()
            .map(|r| compute_stats(&storage, &r.path).unwrap())
            .collect();
        assert_eq!(
            fresh.iter().map(|s| (s.tick_count, s.is_complete)).collect::<Vec<_>>(),
            [(300, true), (41, false), (0, true)]
        );
        storage.opens.lock().unwrap().clear();

        let launch = |opens: usize| {
            let cache = TickCache::default();
            for (r, want) in replays.iter().zip(&fresh) {
                assert!(same(cache.stats(&storage, cache_dir, root, r).unwrap(), *want));
                assert_eq!(storage.opens(&r.path), opens, "{}", r.path.display());
            }
            cache
                .finish(&storage, replays.iter().map(|r| r.path.as_path()))
                .unwrap();
        };
        // The first launch counts each replay; the next opens none.
        launch(1);
        launch(1);

        // A rewritten replay is counted again; the others stay kept.
        storage.write(&replays[1].path, &replay_bytes(42, true)).unwrap();
        let rewritten = scanned(&storage, &replays[1].path, Some(8));
        let cache = TickCache::default();
        let s = cache.stats(&storage, cache_dir, root, &rewritten).unwrap();
        assert_eq!((s.tick_count, s.is_complete), (42, true));
        assert_eq!(storage.opens(&rewritten.path), 2);
        assert!(same(
            cache.stats(&storage, cache_dir, root, &replays[0]).unwrap(),
            fresh[0]
        ));
        assert_eq!(storage.opens(&replays[0].path), 1);
        // A replay gone from the folder is dropped from the file.
        cache
            .finish(&storage, [replays[0].path.as_path(), rewritten.path.as_path()])
            .unwrap();
        let raw = storage.read(&cache_dir.join(FILE_NAME)).unwrap();
        let disk: Disk = serde_json::from_slice(&raw).unwrap();
        assert_eq!(
            disk.replays.keys().collect::<Vec<_>>(),
            ["a.sangoreplay", "nested/b.sangoreplay"]
        );
    }

    #[test]
    fn a_bad_or_other_version_file_and_an_untimed_listing_count_again() {
        let storage = Counted::default();
        let (cache_dir, root) = (Path::new("/cache"), Path::new("/replays"));
        let path = root.join("a.sangoreplay");
        storage.write(&path, &replay_bytes(5, true)).unwrap();
        let replay = scanned(&storage, &path, Some(1));
        // One launch: count the folder's one replay, write out.
        let count = |replay: &ScannedReplay| {
            let cache = TickCache::default();
            let stats = cache.stats(&storage, cache_dir, root, replay).unwrap();
            cache.finish(&storage, [path.as_path()]).unwrap();
            stats
        };
        let file = cache_dir.join(FILE_NAME);

        count(&replay);
        assert_eq!(storage.opens(&path), 1);
        count(&replay);
        assert_eq!(storage.opens(&path), 1);

        storage.write(&file, b"{ not json").unwrap();
        assert_eq!(count(&replay).tick_count, 5);
        assert_eq!(storage.opens(&path), 2);

        let mut disk: Disk = serde_json::from_slice(&storage.read(&file).unwrap()).unwrap();
        assert_eq!(disk.version, Version::current());
        disk.version.count += 1;
        storage.write(&file, &serde_json::to_vec(&disk).unwrap()).unwrap();
        assert_eq!(count(&replay).tick_count, 5);
        assert_eq!(storage.opens(&path), 3);
        count(&replay);
        assert_eq!(storage.opens(&path), 3);

        // A listing without times can't tell a rewrite of the same size.
        let untimed = ScannedReplay {
            modified: None,
            ..replay.clone()
        };
        count(&untimed);
        count(&untimed);
        assert_eq!(storage.opens(&path), 5);
    }
}
