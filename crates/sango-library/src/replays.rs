//! Replay indexing and resolution of the games and ROMs a recording needs.
//!
//! Re-simulating a replay to produce match stats is deliberately *not*
//! here — that needs an emulator core and the analysis engine, which is
//! the session layer's business. This module prepares its library inputs.

use crate::scanner;
use crate::storage::{Entry, Listing, Storage};

mod tick_cache;
pub use tick_cache::TickCache;

#[derive(Clone)]
pub struct ScannedReplay {
    pub path: std::path::PathBuf,
    /// The recorder's player slot — picks the "you" side out of the
    /// metadata's player-ordered sides.
    pub local_player_index: u8,
    pub metadata: sango_replay::Metadata,
    /// File size in bytes, from the listing.
    pub len: u64,
    /// Modification time from the listing (see [`Entry::modified`]).
    pub modified: Option<u64>,
}

impl ScannedReplay {
    pub fn local_side(&self) -> Option<&sango_replay::metadata::Side> {
        self.metadata.side(self.local_player_index)
    }

    pub fn remote_side(&self) -> Option<&sango_replay::metadata::Side> {
        self.metadata.side(1 - self.local_player_index)
    }
}

/// Output of [`compute_stats`]. Cheap to copy.
#[derive(Clone, Copy, Debug)]
pub struct ReplayStats {
    /// One tick per recorded input pair. Convert at 60 FPS for
    /// wall-clock duration.
    pub tick_count: u32,
    /// Number of rounds the recorded match got through — 2-3 for a
    /// finished best-of-3, whatever made it to disk for incompletes.
    ///
    /// `None` until somebody has re-simulated the recording: a replay is
    /// inputs, and only the games' telemetry knows what those inputs
    /// added up to. [`compute_stats`] never fills this in — a host that
    /// caches match analyses (tango does, as `.stats` sidecars) can,
    /// from the analysis it already has.
    pub round_count: Option<u32>,
    /// Whether the recorded stream ended with `END_OF_REPLAY`.
    pub is_complete: bool,
}

pub type Scanner = scanner::Scanner<Vec<ScannedReplay>>;

/// The exact games and patched ROMs a replay ran, in absolute player order.
/// Playback, analysis, and video export all use the same resolution path.
pub struct ResolvedRoms {
    pub games: [crate::rom::GameRef; 2],
    pub roms: [Vec<u8>; 2],
}

#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("replay player {player} has no game info")]
    MissingGameInfo { player: u8 },
    #[error("replay player {player}: {source}")]
    Game {
        player: u8,
        #[source]
        source: crate::game::ReplaySideError,
    },
    #[error("replay player {player} ran the Tango patch {name} {version}, which Sango doesn't run")]
    TangoPatch { player: u8, name: String, version: String },
    #[error("replay player {player}: invalid package version: {source}")]
    PatchVersion {
        player: u8,
        #[source]
        source: semver::Error,
    },
    #[error("replay player {player}: {source}")]
    Rom {
        player: u8,
        #[source]
        source: crate::rom::LoadError,
    },
}

/// Resolve both recorded seats, checking simulation versions and applying
/// the recorded Mod and Patches. Never substitutes a newer package or a
/// clean ROM when a recording's package is unavailable.
pub fn resolve_roms(roms: &crate::rom::Scanner, metadata: &sango_replay::Metadata) -> Result<ResolvedRoms, ResolveError> {
    let resolve = |index: u8| {
        let player = index + 1;
        let info = metadata
            .side(index)
            .and_then(|side| side.game_info.as_ref())
            .ok_or(ResolveError::MissingGameInfo { player })?;
        let game = crate::game::find_for_replay_side(info).map_err(|source| ResolveError::Game { player, source })?;
        if let Some(p) = &info.patch {
            return Err(ResolveError::TangoPatch {
                player,
                name: p.name.clone(),
                version: p.version.clone(),
            });
        }
        let mods = info
            .mods
            .iter()
            .map(|m| {
                m.version
                    .parse::<semver::Version>()
                    .map(|version| (m.name.clone(), version))
                    .map_err(|source| ResolveError::PatchVersion { player, source })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let rom = crate::rom::load(roms, game, &mods).map_err(|source| ResolveError::Rom { player, source })?;
        Ok((game, rom))
    };
    let (p1, p1_rom) = resolve(0)?;
    let (p2, p2_rom) = resolve(1)?;
    Ok(ResolvedRoms {
        games: [p1, p2],
        roms: [p1_rom, p2_rom],
    })
}

/// Why a recording couldn't be opened for simulation.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Decode(#[from] sango_replay::DecodeError),
    #[error(transparent)]
    Resolve(#[from] ResolveError),
}

/// Read and decode the recording at `path`, then resolve the exact games
/// and ROMs it ran ([`resolve_roms`]). The one entry point playback,
/// analysis, and video export open a recording through.
pub fn open(
    storage: &dyn Storage,
    roms: &crate::rom::Scanner,
    path: &std::path::Path,
) -> Result<(sango_replay::Replay, ResolvedRoms), OpenError> {
    let replay = sango_replay::Replay::decode(storage.open(path)?)?;
    let resolved = resolve_roms(roms, &replay.metadata)?;
    Ok((replay, resolved))
}

/// Whether the replay's local-side game resolves for re-simulation
/// ([`crate::game::find_for_replay_side`]). A replay with no recorded
/// local game info can't be filtered on, so it's kept; one that names a
/// game we don't have compiled in — or whose family has bumped its
/// replay version since it was recorded — is hidden.
fn local_game_playable(side: Option<&sango_replay::metadata::Side>) -> bool {
    match side.and_then(|s| s.game_info.as_ref()) {
        None => true,
        Some(gi) => crate::game::find_for_replay_side(gi).is_ok(),
    }
}

/// What the replays folder holds besides replays: video exports (and
/// the `.part` of one being written) and other media. Never opened.
const NOT_REPLAYS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "part", "png", "jpg", "jpeg", "gif", "bmp", "wav", "mp3", "flac", "ogg",
];

fn not_a_replay(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| NOT_REPLAYS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// What earlier scans found, for [`scan_replays_reusing`]: a file whose
/// path, size and time are what they were is not opened again.
#[derive(Default)]
pub struct Known {
    /// The replays found, by path.
    pub replays: std::collections::HashMap<std::path::PathBuf, ScannedReplay>,
    /// The files that didn't parse or aren't playable here, as listed
    /// then. Only files with a time are kept.
    pub unreadable: std::collections::BTreeSet<Entry>,
}

/// Reads the metadata header out of each file in `listing`, skipping
/// anything that doesn't parse. Goes through [`Storage::open`] rather
/// than reading whole files — a replay runs to megabytes and only its
/// header is wanted here. The heavier per-replay stats (length, round
/// count, completion) are intentionally NOT computed either; see
/// [`compute_stats`] for the lazy follow-up. Sorts results newest-first,
/// with ties broken by link code.
pub fn scan_replays(storage: &dyn Storage, listing: &Listing) -> Vec<ScannedReplay> {
    scan_replays_reusing(storage, listing, &mut Known::default())
}

/// [`scan_replays`], taking what `known` has for a file listed with the
/// same path, size and time instead of opening it, and leaving in
/// `known.unreadable` the files of `listing` that were skipped.
pub fn scan_replays_reusing(storage: &dyn Storage, listing: &Listing, known: &mut Known) -> Vec<ScannedReplay> {
    let mut out = Vec::new();
    let mut unreadable = std::collections::BTreeSet::new();
    for entry in listing.entries() {
        if not_a_replay(&entry.path) {
            continue;
        }
        if entry.modified.is_some() {
            if known.unreadable.contains(entry) {
                unreadable.insert(entry.clone());
                continue;
            }
            if let Some(replay) = known
                .replays
                .remove(&entry.path)
                .filter(|r| r.len == entry.len && r.modified == entry.modified)
            {
                out.push(replay);
                continue;
            }
        }
        let mut f = match storage.open(&entry.path) {
            Ok(f) => f,
            Err(e) => {
                log::warn!("{}: {e}", entry.path.display());
                continue;
            }
        };
        let (local_player_index, metadata) = match sango_replay::read_metadata(&mut f) {
            Ok((_version, lpi, m)) => (lpi, m),
            // Debug, not warn: a library carried across a schema bump is
            // full of recordings this build can't read, and that's not
            // news every launch. Logged at all because a silent skip is
            // what made a pathological one invisible.
            Err(e) => {
                log::debug!("replay scan: {}: {e}", entry.path.display());
                if entry.modified.is_some() {
                    unreadable.insert(entry.clone());
                }
                continue;
            }
        };
        // Hide replays whose game isn't registered (its
        // `gamesupport-<game>` feature is disabled / its crate isn't
        // compiled in) or whose family has bumped its replay version
        // past the recording's — there's no way to view or export them.
        if !local_game_playable(metadata.side(local_player_index)) {
            if entry.modified.is_some() {
                unreadable.insert(entry.clone());
            }
            continue;
        }
        out.push(ScannedReplay {
            path: entry.path.clone(),
            local_player_index,
            metadata,
            len: entry.len,
            modified: entry.modified,
        });
    }
    known.unreadable = unreadable;
    out.sort_by_key(|r| (std::cmp::Reverse(r.metadata.ts), r.metadata.link_code.clone()));
    out
}

/// Stats computation for a single replay: reads the whole file and
/// walks every input tick, stepping over the two saves rather than
/// unpacking them ([`sango_replay::read_tick_count`]). Spawn this on a
/// worker thread, never from the UI path. [`TickCache::stats`] is this
/// with the counts kept between launches.
pub fn compute_stats(storage: &dyn Storage, path: &std::path::Path) -> Result<ReplayStats, sango_replay::DecodeError> {
    let (tick_count, is_complete) = sango_replay::read_tick_count(storage.open(path)?)?;
    Ok(ReplayStats {
        tick_count: tick_count as u32,
        // Not a header fact — see [`ReplayStats::round_count`].
        round_count: None,
        is_complete,
    })
}

/// Pretty path relative to the replays root.
pub fn format_rel_path(replays_path: &std::path::Path, path: &std::path::Path) -> String {
    let s = path.strip_prefix(replays_path).unwrap_or(path).to_string_lossy();
    if s.is_empty() {
        "/".to_string()
    } else {
        format!("/{s}/")
    }
}

#[cfg(all(test, feature = "gamesupport-sf3"))]
mod tests;
