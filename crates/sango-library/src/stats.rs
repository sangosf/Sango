//! The match-stats sidecar cache: where a replay's cooked
//! [`sango_match::analysis::MatchStats`] are stored through [`crate::Storage`].
//! Hosts persist live-match completion and replay analysis results here;
//! readers can inspect stats without re-simulating the recording.

/// Where a replay's cached match stats live: the replay's path relative
/// to the replays root, mirrored under `<cache>/replay-stats/` (`<cache>`
/// being [`Config::cache_path`](crate::config::Config::cache_path), the
/// platform cache folder, `%LOCALAPPDATA%\Sango` on Windows) with
/// `.stats` appended — NOT a sidecar next to the replay, so the replays
/// folder stays clean and writing stats doesn't churn the rescan
/// fingerprint.
pub fn stats_path(
    cache_path: &std::path::Path,
    replays_path: &std::path::Path,
    replay_path: &std::path::Path,
) -> std::path::PathBuf {
    // A replay outside the replays root shouldn't happen (the scanner is
    // the only source of replay paths) — keyed degraded by file name.
    let rel = replay_path
        .strip_prefix(replays_path)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|_| {
            replay_path
                .file_name()
                .map(std::path::PathBuf::from)
                .unwrap_or_default()
        });
    let mut s = cache_path.join("replay-stats").join(rel).into_os_string();
    s.push(".stats");
    std::path::PathBuf::from(s)
}

/// Follows the stats in every cache entry written since 0.9.8-86. Before
/// it, stats worked out while a replay without any was playing (a copied
/// or imported one) missed the winner, the later rounds and every card
/// use, and were kept. An entry without the mark that looks like that
/// can't be trusted; one with it can, however the match went. Readers
/// from before it stop at the end of the stats and never see it.
const EVENTS_SEEN: &[u8] = b"EVTS";

/// The cached match stats for a replay, if a readable cache entry of the
/// current format version is on disk. Any failure (missing, malformed,
/// stale version, or an old entry that may miss the match's events) is
/// just `None` — the caller recomputes.
pub fn load_match_stats(
    storage: &dyn crate::Storage,
    cache_path: &std::path::Path,
    replays_path: &std::path::Path,
    replay_path: &std::path::Path,
) -> Option<sango_match::analysis::MatchStats> {
    let (stats, trusted) = read_entry(storage, &stats_path(cache_path, replays_path, replay_path))?;
    trusted.then_some(stats)
}

/// [`load_match_stats`] whatever the entry may miss: what there is to
/// show for a replay that can't be recomputed (its ROM or Mod is gone).
pub fn load_match_stats_unchecked(
    storage: &dyn crate::Storage,
    cache_path: &std::path::Path,
    replays_path: &std::path::Path,
    replay_path: &std::path::Path,
) -> Option<sango_match::analysis::MatchStats> {
    read_entry(storage, &stats_path(cache_path, replays_path, replay_path)).map(|(stats, _)| stats)
}

/// A cache entry's stats, and whether they hold the match's events (see
/// [`EVENTS_SEEN`]).
fn read_entry(
    storage: &dyn crate::Storage,
    stats_file: &std::path::Path,
) -> Option<(sango_match::analysis::MatchStats, bool)> {
    let bytes = storage.read(stats_file).ok()?;
    let mut rest = &bytes[..];
    let stats = sango_match::analysis::MatchStats::read(&mut rest).ok()?;
    let any_event =
        stats.rounds.iter().any(|r| r.outcome.is_some()) || stats.chip_uses.iter().any(|uses| !uses.is_empty());
    Some((stats, any_event || rest == EVENTS_SEEN))
}

/// Write `stats` to a replay's cache slot, creating the mirrored
/// directory as needed.
pub fn write_match_stats(
    storage: &dyn crate::Storage,
    stats_file: &std::path::Path,
    stats: &sango_match::analysis::MatchStats,
) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    stats.write(&mut bytes)?;
    bytes.extend_from_slice(EVENTS_SEEN);
    crate::storage::write_atomic(storage, stats_file, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{test_support::Memory, Storage};
    use std::path::Path;
    #[test]
    fn stats_roundtrip_and_invalid_cache_use_only_the_storage_adapter() {
        let store = Memory::default();
        let (cache, root, replay) = (
            Path::new("/cache"),
            Path::new("/replays"),
            Path::new("/replays/nested/match.sangoreplay"),
        );
        let path = stats_path(cache, root, replay);
        assert!(load_match_stats(&store, cache, root, replay).is_none());
        write_match_stats(&store, &path, &sango_match::analysis::MatchStats::default()).unwrap();
        assert!(load_match_stats(&store, cache, root, replay).is_some());
        assert_eq!(store.0.lock().unwrap().len(), 1, "the atomic write leaves no temporary");
        store.write(&path, b"invalid cache").unwrap();
        assert!(load_match_stats(&store, cache, root, replay).is_none());
    }

    /// An entry from before the mark is recomputed only when it has no
    /// winner and no card use, and once recomputed it stands, even when
    /// the match really had neither.
    #[test]
    fn old_stats_without_events_are_recomputed_once() {
        use sango_match::analysis::{BattleOutcome, MatchStats, Round};
        let store = Memory::default();
        let (cache, root, replay) = (
            Path::new("/cache"),
            Path::new("/replays"),
            Path::new("/replays/a.sangoreplay"),
        );
        let path = stats_path(cache, root, replay);
        let load = || load_match_stats(&store, cache, root, replay);
        let old = |stats: &MatchStats| {
            let mut bytes = Vec::new();
            stats.write(&mut bytes).unwrap();
            store.write(&path, &bytes).unwrap();
        };
        let mut stats = MatchStats {
            rounds: vec![Round {
                start: 0,
                outcome: None,
            }],
            ..Default::default()
        };
        old(&stats);
        assert!(load().is_none());
        assert!(load_match_stats_unchecked(&store, cache, root, replay).is_some());
        write_match_stats(&store, &path, &stats).unwrap();
        assert!(load().is_some());
        // Readers from before the mark still read the entry.
        let bytes = store.read(&path).unwrap();
        assert_eq!(MatchStats::read(&bytes[..]).unwrap().rounds.len(), 1);

        stats.chip_uses[1].push((100, 42));
        old(&stats);
        assert!(load().is_some());
        stats.chip_uses[1].clear();
        stats.rounds[0].outcome = Some((500, BattleOutcome::Win));
        old(&stats);
        assert!(load().is_some());
    }
}
