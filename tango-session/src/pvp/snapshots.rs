//! Turn-start snapshots for spectators.
//!
//! The live pair can't give a viewer its state: it runs ahead of what
//! both sides have confirmed and rolls back, so the state it holds is
//! speculative. Instead the side that sends the match follows it a
//! second time, on a thread of its own, as a replay viewer would: a
//! replay pair fed exactly the confirmed ticks the recording gets. Its
//! state at any tick is the state every viewer's player reaches there,
//! which is what a viewer can load and play on from.
//!
//! At every turn start (the tick a Custom Screen closes) it exports
//! that state, zstd-compressed, and hands it on; and whenever the
//! spectating server asks for one (a viewer pressed Go live), at the
//! tick it has got to. The netplay tick only queues the ticks; all the
//! emulation, capturing and compressing happens here.

use std::sync::Arc;
use tango_match::ReplayInputs;

/// Where a finished snapshot goes: `(frame, zstd bytes)`, the frame
/// being the playhead tick it was taken at (the state at the start of
/// that input frame).
pub type SnapshotOut = Box<dyn FnMut(u32, Vec<u8>) + Send>;

/// What the follower plays: the match as its recording runs it.
pub struct FollowConfig {
    pub backend: &'static (dyn tango_match::Backend + Send + Sync),
    pub roms: [Vec<u8>; 2],
    pub saves: [Vec<u8>; 2],
    pub rng_seed: [u8; 16],
    pub rtc: std::time::SystemTime,
    pub match_type: (u8, u8),
    pub local_player: usize,
    pub peer_rom: tango_match::PeerRom,
}

/// zstd level for snapshots: 3 compresses a 15 MB pair state to about
/// 4 MB in ~35 ms on the follower's thread.
const ZSTD_LEVEL: i32 = 3;

/// Which snapshots the follower makes.
pub struct FollowOptions {
    /// One at every turn start (one player's Sango makes these).
    pub turn_starts: bool,
    /// Raised when the server wants one of now; the follower takes one
    /// at its next tick and lowers it.
    pub wanted: Option<Arc<std::sync::atomic::AtomicBool>>,
}

impl Default for FollowOptions {
    fn default() -> Self {
        Self {
            turn_starts: true,
            wanted: None,
        }
    }
}

/// Start following the match on a thread of its own, snapshotting every
/// turn start. Returns the rows it plays, which the session extends with
/// every confirmed tick and finishes at the end.
pub fn spawn(config: FollowConfig, out: SnapshotOut) -> Arc<ReplayInputs> {
    spawn_with(config, out, FollowOptions::default())
}

/// [`spawn`], making the snapshots `options` says.
pub fn spawn_with(config: FollowConfig, mut out: SnapshotOut, options: FollowOptions) -> Arc<ReplayInputs> {
    let rows = Arc::new(ReplayInputs::growing(Vec::new()));
    let thread_rows = rows.clone();
    let spawned = std::thread::Builder::new()
        .name("sango-spectate-snapshots".to_owned())
        .spawn(move || {
            let rows = thread_rows;
            let replay_config = tango_match::ReplayConfig {
                roms: config.roms,
                saves: config.saves,
                inputs: rows.clone(),
                rng_seed: config.rng_seed,
                rtc: config.rtc,
                match_type: config.match_type,
                local_player: config.local_player,
                peer_rom: config.peer_rom,
                want_stats: false,
            };
            let mut pair = match config.backend.open_replay(replay_config).and_then(|set| set.playback()) {
                Ok(pair) => pair,
                Err(e) => {
                    log::warn!("spectate snapshots: can't follow the match: {e}");
                    return;
                }
            };
            let mut in_custom = false;
            // Export the pair's state now and hand it on; `false` when
            // this game's engine can't export one at all.
            let mut take = |pair: &mut tango_match::Replay, why: &str| -> bool {
                let frame = pair.cursor();
                let started = web_time::Instant::now();
                match pair.export_state() {
                    Ok(Some(raw)) => {
                        let exported = started.elapsed();
                        match zstd::bulk::compress(&raw, ZSTD_LEVEL) {
                            Ok(z) => {
                                log::info!(
                                    "spectate snapshot ({why}) at frame {frame}: {:.2} MB ({:.2} MB raw), export {:.1?}, zstd {:.1?}",
                                    z.len() as f64 / 1e6,
                                    raw.len() as f64 / 1e6,
                                    exported,
                                    started.elapsed() - exported
                                );
                                out(frame, z);
                            }
                            Err(e) => log::warn!("spectate snapshot: zstd: {e}"),
                        }
                        true
                    }
                    Ok(None) => {
                        log::info!("spectate snapshots: this game's engine can't export a state");
                        false
                    }
                    Err(e) => {
                        log::warn!("spectate snapshot: export failed: {e}");
                        true
                    }
                }
            };
            let wanted = || {
                options
                    .wanted
                    .as_ref()
                    .is_some_and(|w| w.swap(false, std::sync::atomic::Ordering::Relaxed))
            };
            loop {
                if pair.cursor() >= rows.len() as u32 {
                    if rows.is_complete() {
                        break;
                    }
                    // Caught up with the match: a snapshot asked for now
                    // is of the newest confirmed tick.
                    if wanted() && !take(&mut pair, "asked for") {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                }
                if !pair.step_bare() {
                    continue;
                }
                let custom = pair.either_player_in_custom_screen();
                if options.turn_starts && in_custom && !custom && !take(&mut pair, "turn start") {
                    break;
                }
                if wanted() && !take(&mut pair, "asked for") {
                    break;
                }
                in_custom = custom;
            }
        });
    if let Err(e) = spawned {
        log::warn!("spectate snapshots: no thread: {e}");
        rows.finish();
    }
    rows
}

/// Decompress a snapshot as [`spawn`] makes them.
pub fn decompress(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    // A pair state is ~15 MB; leave room.
    zstd::bulk::decompress(bytes, 64 << 20)
}
