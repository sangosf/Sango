//! Replays: the library crate's index, plus the desktop's cached
//! re-simulation that turns one into match stats.
//!
//! The index half ([`sango_library::replays`], re-exported below) only
//! reads headers. The analysis itself is the portable
//! [`sango_session::replay::analyze`]; this file resolves the ROMs from
//! the desktop's scanners and writes the result to the stats cache.

pub use sango_library::replays::*;

pub use sango_library::stats::stats_path;
pub fn load_match_stats(
    cache: &std::path::Path,
    root: &std::path::Path,
    replay: &std::path::Path,
) -> Option<sango_match::analysis::MatchStats> {
    sango_library::stats::load_match_stats(super::storage(), cache, root, replay)
}
pub fn write_match_stats(path: &std::path::Path, stats: &sango_match::analysis::MatchStats) -> std::io::Result<()> {
    sango_library::stats::write_match_stats(super::storage(), path, stats)
}

/// Re-simulate a replay to produce its match stats and write the sidecar.
/// A full replay simulation — seconds of CPU; spawn on a blocking worker.
/// Resolves both sides' ROMs (with recorded Mod and Patches applied) the
/// same way playback does, so it fails cleanly when a ROM or package isn't
/// here.
/// `on_progress` is the analysis's per-tick reporter: `(ticks done,
/// ticks total)` plus the in-flight builder for live partial previews.
pub fn compute_and_cache_match_stats(
    scanners: super::Catalog,
    cache_path: std::path::PathBuf,
    replays_path: std::path::PathBuf,
    path: std::path::PathBuf,
    on_progress: &mut dyn FnMut(u32, u32, &sango_match::analysis::StatsBuilder),
    // Flipping this aborts the simulation mid-pass with a "cancelled"
    // error and nothing cached — used when a playback session's
    // prefetcher takes over the same analysis.
    cancel: &std::sync::atomic::AtomicBool,
) -> anyhow::Result<sango_match::analysis::MatchStats> {
    let analyzed = (|| -> anyhow::Result<_> {
        let (replay, resolved) = open(crate::library::storage(), &scanners.roms, &path)?;
        Ok(sango_session::replay::analyze(
            resolved.games,
            resolved.roms,
            &replay,
            on_progress,
            cancel,
        )?)
    })();
    let stats = match analyzed {
        Ok(stats) => stats,
        Err(e) if cancel.load(std::sync::atomic::Ordering::Relaxed) => return Err(e),
        // It can't be replayed here (a ROM or package is gone): what an
        // old entry has, even if it may miss the winner and the cards.
        Err(e) => {
            let storage = super::storage();
            return sango_library::stats::load_match_stats_unchecked(storage, &cache_path, &replays_path, &path)
                .ok_or(e);
        }
    };
    write_match_stats(&stats_path(&cache_path, &replays_path, &path), &stats)?;
    Ok(stats)
}
