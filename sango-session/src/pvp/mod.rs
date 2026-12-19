//! Live PvP emulator session — peer-paired netplay sibling of
//! [`crate::singleplayer::SinglePlayerSession`].
//!
//! Both consoles run locally as one [`sango_match::Match`], with the pair
//! as the rollback unit. The host paces [`PvpBoot`] and [`PvpDriver`]; this
//! module exposes the controls and readouts it uses between ticks.
//!
//! - `setup` assembles the transport, shared state, driver, and recording.
//! - `driver` primes the pair, advances frames, and records confirmed inputs.
//! - `supervisor` pumps network input and handles reconnect and shutdown.
//! - `recording` owns replay storage adapters and metadata construction.
//!
//! Construction awaits the lobby's transport handoff. Emulation starts on
//! the driver's first tick, after the host can display the session's status.

mod driver;
mod netlog;
mod recording;
pub mod snapshots;
mod setup;
mod supervisor;

pub use driver::{PvpBoot, PvpDriver};
pub use recording::{Recording, ReplayStore};

// The pure codec crate carries its own copy of the key mask so it
// doesn't drag in the emulator stack; this crate sees both, so a drift
// becomes a build failure here.
const _: () = assert!(
    sango_net_protocol::data::KEYS_MASK as u32 == sango_match::keys::MASK,
    "sango-net-protocol's KEYS_MASK drifted from sango-match's"
);

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::time::Instant;

/// Inclusive bounds for a side's `frame_delay`, which is realized purely as
/// local frame delay (how far the display trails the netcode frontier).
/// Each side picks its own; there's no negotiation. The lobby slider and config
/// clamp to this range. 0 presents the frontier itself — pure rollback, every
/// misprediction visible immediately; [`DEFAULT_FRAME_DELAY`] stays above it,
/// and the ping-based suggestion never lands below the game's floor.
pub const MIN_FRAME_DELAY: u32 = 0;
pub const MAX_FRAME_DELAY: u32 = 10;
/// Local frame delay before the user (or a ping-based suggestion) picks one.
pub const DEFAULT_FRAME_DELAY: u32 = 3;

/// The Frame Delay suggested for a round trip of `rtt`, never under
/// `floor`.
///
/// For a game whose own link takes `peer_input_delay` ticks to bring the
/// other player's press onto the screen
/// ([`sango_match::Backend::peer_input_delay`]), the lowest one that
/// keeps every guessed peer input off the screen: a guess that many
/// ticks deep or less is corrected before it can show, and with
/// [`HOLD_GUESSED`] on, one tick deeper too. The guess runs the one-way
/// trip in ticks plus about half a tick ahead of the peer's last input
/// (netplay logs: 60 ms -> 2, 215 ms -> 7, 326 ms -> 10), minus the
/// Frame Delay.
///
/// Without one (`None`), one-way frames + 1: no guessing at all.
pub fn suggest_frame_delay(rtt: std::time::Duration, peer_input_delay: Option<u32>, floor: u32) -> u32 {
    suggest_frame_delay_with(rtt, peer_input_delay, floor, HOLD_GUESSED.load(Ordering::Relaxed))
}

fn suggest_frame_delay_with(rtt: std::time::Duration, peer_input_delay: Option<u32>, floor: u32, hold: bool) -> u32 {
    let suggested = match peer_input_delay {
        Some(delay) => {
            let hidden = delay + hold as u32;
            let lead = (rtt.as_secs_f64() * DS_TICKS_PER_SECOND / 2.0 + 0.5).round() as i64;
            lead - hidden as i64
        }
        None => (rtt.as_millis() * 60 / 2 / std::time::Duration::from_secs(1).as_millis()) as i64 + 1,
    };
    suggested.clamp(floor.max(MIN_FRAME_DELAY) as i64, MAX_FRAME_DELAY as i64) as u32
}

/// A DS's frame rate (one tick each).
const DS_TICKS_PER_SECOND: f64 = 59.8261;

/// Debug tab: hold back a match's frames that may show a guessed input
/// from the peer ([`sango_match::Match::set_hold_guessed`]). Read by a
/// running match every tick, so it takes effect mid-match.
pub static HOLD_GUESSED: AtomicBool = AtomicBool::new(false);

/// Debug tab: take a spectator snapshot every [`SNAPSHOT_TEST_EVERY`]
/// settled ticks in a match that streams to spectators, whether or not
/// anyone asks, as if viewers kept joining: what that costs the match
/// shows in the logs (the copy and the packing in Sango's log, each
/// snapshot as an event in the netplay log). Off at every launch.
pub static SNAPSHOT_TEST: AtomicBool = AtomicBool::new(false);
/// About 10 s: the relay's fastest ask.
pub const SNAPSHOT_TEST_EVERY: u32 = 600;

/// A stored or user-entered frame delay, clamped into the supported range.
pub fn clamp_frame_delay(frame_delay: u32) -> u32 {
    frame_delay.clamp(MIN_FRAME_DELAY, MAX_FRAME_DELAY)
}

/// The frame delay to start a match at when the user hasn't picked one:
/// suggested from the lobby's median RTT, or `fallback` while no Pong
/// has come back yet. A zero median is "we don't know", not a 0 ms link.
pub fn initial_frame_delay(median_rtt: std::time::Duration, fallback: u32, peer_input_delay: Option<u32>, floor: u32) -> u32 {
    if median_rtt.is_zero() {
        clamp_frame_delay(fallback)
    } else {
        suggest_frame_delay(median_rtt, peer_input_delay, floor)
    }
}

/// The guess-ahead floor: how many ticks past the peer's last input the
/// presented frame may always be guessed. The drive loop never holds below
/// it, and until the peer's normal arrival is known (the first half second
/// of a match, or after a reconnect) it is the whole rule. When the next
/// tick would go further than the rule allows, the drive loop holds instead
/// (sending, receiving and pacing as ever) until the peer's inputs bring it
/// back under; a peer input it can settle is always taken.
///
/// Without a cap the only bound was the dead-link watch, ~3 s of guessing:
/// a one-second hiccup then ended in one tick re-simulating some 60 ticks
/// (about 200 ms on a DS pair) on a pile of 60 snapshots of 12 MB.
pub const GUESS_AHEAD_CAP: u32 = 10;

/// How many ticks later than their normal arrival the peer's inputs may be
/// before the drive loop holds: 15 ticks, 250 ms. Normal arrival is learnt
/// from the ticks the peer's inputs come in ([`arrival`]), so the rule is
/// the same whatever the ping. A run of lost datagrams shorter than this
/// costs no game time: the next datagram that gets through carries the
/// whole unacked window, and the gap becomes one deeper rollback instead of
/// a pause on both PCs. Only an outage holds.
pub const LATE_HOLD_TICKS: u32 = 15;

/// The hard ceiling on how far past the peer's last input a frame is
/// guessed, whatever the normal arrival: the deepest rollback then costs
/// about 12.5 + 3.1 x 23 = 84 ms on the reference machine (once, as a gap
/// ends), and 24 snapshots of 12 MB are held while it lasts. Above about
/// 300 ms of ping this, not [`LATE_HOLD_TICKS`], sets when the loop holds.
pub const GUESS_AHEAD_CEILING: u32 = 24;

mod arrival;

/// How long the peer's inputs may stay away while the drive loop holds
/// past the allowed guess depth before the link counts as dead and the
/// supervisor reconnects: about what 180 unmatched ticks
/// ([`sango_net::data::RECONNECT_QUEUE_LENGTH`]) took to build up before
/// the cap, when the queue depth was the trip.
const STALL_TRIP: Duration = Duration::from_secs(3);

/// The in-match desync check runs every this many settled ticks (about a
/// second). Both peers must agree on it, so it is fixed here.
const STATE_CHECK_EVERY: u32 = 60;

/// Upper bound on how long `is_ended` waits for the peer's
/// `EndOfMatch` packet after local completion. Wide enough to
/// cover slow networks + the typical match-end animation, tight
/// enough that a crashed peer doesn't pin the UI for long.
const PEER_END_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// The latching end-of-match signals, grouped so the teardown policy
/// lives in one place instead of four loose atomics on the session.
///
/// Each field starts cleared and flips exactly once as the match winds
/// down; [`PvpSession::is_ended`] combines them with the completion +
/// cancellation tokens. Every field is an `Arc`, so [`Clone`] hands out a
/// shared handle: the net receive task, the supervisor, and the drive
/// thread each keep one and raise their own signal.
#[derive(Clone, Default)]
struct EndState {
    /// Remote's in-game match-end handshake (the in-band `data::wire`
    /// `EndOfMatch` marker) arrived — raised by the net receive task
    /// ([`sango_net::PvpReceiver`]).
    /// `is_ended` honors it so the lagging side gets time to write its
    /// replay tail before we drop the data channel.
    remote_ended: Arc<AtomicBool>,
    /// The first terminal disconnect or explicit local quit. For a remote
    /// disconnect `is_ended` skips straight past the grace window.
    disconnect: Arc<AtomicU8>,
    /// Wall-clock instant we first observed local completion, or `None`
    /// until then. Pulls double duty: the drive thread fires our
    /// `EndOfMatch` exactly once on the `None → Some` edge, and `is_ended`
    /// reads the stamp as the fallback grace deadline so a silent peer
    /// can't pin us forever.
    local_ended_at: Arc<Mutex<Option<std::time::Instant>>>,
    /// The players abandoned the match in-game before any battle (the
    /// telemetry store's abort latch — bn6 random battle's rank-select
    /// cancel), raised by the drive thread. The match ends uncleanly:
    /// no results card, no reconnect, no disconnect dress. Both peers
    /// simulate the same exit on the same tick, so each raises this for
    /// itself — the supervisor reads it to keep the peer's near-
    /// simultaneous teardown from being mistaken for a disconnect.
    aborted: Arc<AtomicBool>,
}

/// Why an unfinished PvP match lost a player, as observed by this client.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum MatchDisconnect {
    RemoteUnknown = 1,
    RemoteTimeout = 2,
    RemoteQuit = 3,
    LocalQuit = 4,
}

impl EndState {
    fn disconnect(&self) -> Option<MatchDisconnect> {
        match self.disconnect.load(Ordering::Acquire) {
            1 => Some(MatchDisconnect::RemoteUnknown),
            2 => Some(MatchDisconnect::RemoteTimeout),
            3 => Some(MatchDisconnect::RemoteQuit),
            4 => Some(MatchDisconnect::LocalQuit),
            _ => None,
        }
    }

    fn mark_disconnect(&self, reason: MatchDisconnect) {
        let _ = self.disconnect.compare_exchange(0, reason as u8, Ordering::AcqRel, Ordering::Acquire);
    }

    fn remote_disconnected(&self) -> bool {
        matches!(self.disconnect(), Some(reason) if !matches!(reason, MatchDisconnect::LocalQuit))
    }
}

/// Live per-frame readouts the drive thread publishes for the UI —
/// the instrument panel and sparklines read these between frames.
#[derive(Default)]
struct Metrics {
    /// Clock-sync skew the throttler reacts to (positive = we lead).
    skew: std::sync::atomic::AtomicI32,
    /// Local inputs not yet matched by a remote input.
    queue_len: AtomicU32,
    /// Speculative ticks the last advance rolled back.
    depth: AtomicU32,
    /// What the pacing loop currently targets, f32 bits (base rate minus
    /// the throttler's shave).
    fps_target: AtomicU32,
    /// Clock sync tick phase, µs this side runs later than the peer, f32
    /// bits (NaN while unknown).
    phase_us: AtomicU32,
    /// Clock sync true round trip, µs, f32 bits (NaN while unknown).
    rtt_true_us: AtomicU32,
    /// The phase governor's pacer period factor, f64 bits.
    period_scale: std::sync::atomic::AtomicU64,
    /// While the drive loop holds at the guess-ahead cap: ms since the
    /// peer's last input arrived (at least 1). 0 while it advances. The
    /// supervisor's stall trip reads it.
    stall_quiet_ms: AtomicU32,
    /// Desync checks whose hashes differed, and the settled tick of the
    /// first (`u32::MAX` until one does).
    desyncs: AtomicU32,
    first_desync_tick: AtomicU32,
    /// Battle frames the pair's two consoles saw differently; the
    /// settled tick the consoles were first found split on (`u32::MAX`
    /// until they are), and its round.
    splits: AtomicU32,
    first_split_tick: AtomicU32,
    split_round: AtomicU32,
}

impl Metrics {
    fn new(expected_fps: f32) -> Self {
        let m = Self::default();
        m.fps_target.store(expected_fps.to_bits(), Ordering::Relaxed);
        m.phase_us.store(f32::NAN.to_bits(), Ordering::Relaxed);
        m.rtt_true_us.store(f32::NAN.to_bits(), Ordering::Relaxed);
        m.period_scale.store(1.0f64.to_bits(), Ordering::Relaxed);
        m.first_desync_tick.store(u32::MAX, Ordering::Relaxed);
        m.first_split_tick.store(u32::MAX, Ordering::Relaxed);
        m
    }

    /// The consoles were found split at `tick`, in `round`: kept if it is
    /// the first time. Whether it was.
    fn first_split(&self, tick: u32, round: u32) -> bool {
        if self.first_split_tick.load(Ordering::Relaxed) != u32::MAX {
            return false;
        }
        // The drive loop is the only writer: the round lands before the
        // tick that makes it readable.
        self.split_round.store(round, Ordering::Relaxed);
        self.first_split_tick.store(tick, Ordering::Release);
        true
    }
}

/// What the in-match desync check found (see [`PvpSession::desync`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desync {
    /// The settled tick of the first check whose hashes differed.
    pub first_tick: u32,
    /// How many checks have differed.
    pub checks: u32,
}

/// What the in-match console check found (see
/// [`PvpSession::console_split`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsoleSplit {
    /// The settled tick the split first showed on: the first frame the
    /// two consoles saw differently, or a run of frames only one of them
    /// reported.
    pub first_tick: u32,
    /// The round it showed in (Star Force 3's round count, 1 the first).
    pub round: u32,
    /// How many battle frames they have seen differently (0 if they
    /// stopped pairing up instead).
    pub frames: u32,
}

/// The clock sync as the drive loop last published it (see
/// [`PvpSession::clock_sync`]).
#[derive(Clone, Copy, Debug)]
pub struct ClockSync {
    /// µs this side runs a tick later than the peer.
    pub phase_us: Option<f32>,
    /// The true round trip, µs.
    pub rtt_us: Option<f32>,
    /// The pacer's period factor.
    pub period_scale: f64,
}

pub struct PvpSession {
    local_game: &'static sango_gamesupport::Game,
    /// This side's player index (P1 = 0, P2 = 1), picked once at match start and
    /// stable for the whole match. The pair is symmetric — core 0 always runs
    /// player 0's game on both peers — so this is also which core is "ours".
    local_player_index: u8,
    local_input: Arc<crate::InputCell>,
    /// Flipped once the games' own match-end path is confirmed — the
    /// direct successor of the trap engine's per-game completion hook.
    completed: Arc<AtomicBool>,
    /// Which of the console's screens the host is actually showing,
    /// shared with the drive loop so the setting can move mid-match.
    displayed_screens: Arc<std::sync::atomic::AtomicU8>,
    /// The host's display renderer, packed
    /// ([`DisplayRenderer::to_bits`](sango_match::DisplayRenderer::to_bits)),
    /// shared with the drive loop, which applies changes.
    display_renderer: Arc<AtomicU32>,
    /// Latching end-of-match signals (remote-ended / remote-disconnected /
    /// local-ended). Grouped in [`EndState`]; `is_ended` reads them
    /// alongside `completed` and `cancellation_token`.
    end: EndState,
    /// Sliding-window timestamp counter marked once per drive-loop frame —
    /// yields the true simulation TPS regardless of how often the UI polls.
    tps_counter: Arc<Mutex<TpsCounter>>,
    /// Drops fire-cancellation through the drive thread and the network
    /// tasks. On Close we cancel + drop the session, which tears the
    /// network loop down cleanly.
    cancellation_token: tokio_util::sync::CancellationToken,
    /// Cancelled when the receive supervisor has finished teardown. The
    /// desktop exit path waits on this so its bounded best-effort `Goodbye`
    /// can leave before iced destroys the async runtime.
    supervisor_done: tokio_util::sync::CancellationToken,
    /// The console's screens, as the local game's engine presents them
    /// — what `screen` is sized for and what the host sizes its
    /// texture from.
    layout: sango_match::ScreenLayout,
    /// The peer link: owns the peer connection, both channels' halves, the
    /// latency readout, and the transparent mid-match reconnect (see
    /// [`sango_net::link`]). The supervisor task holds its own `Arc`; the
    /// session's keeps the transport alive for the match's lifetime, and its
    /// eventual drop closes the connection gracefully (DTLS close_notify → the
    /// peer's prompt EOF).
    link: Arc<sango_net::link::Link>,
    /// The two halves of the ready gate, as the session's own readouts:
    /// `local_primed` is set when our pair reaches its link battle
    /// ([`is_booting`](Self::is_booting) until then), `peer_primed`
    /// when the peer says the same
    /// ([`waiting_for_peer`](Self::waiting_for_peer) in between). The
    /// session is on screen for both waits, which is why it publishes
    /// them at all.
    local_primed: Arc<AtomicBool>,
    peer_primed: Arc<AtomicBool>,
    /// Why the boot failed, if it did — the priming walk timing out on
    /// a game that never reached its link battle, or the engine
    /// refusing to start at all. Filled in by the drive loop
    /// ([`PvpBoot::tick`](crate::Drive::tick)); the session stays up
    /// with nothing to run so the host can say what happened.
    prime_error: Arc<Mutex<Option<crate::Error>>>,
    /// Aborts a priming walk still in flight when the session closes,
    /// so the host's drive-thread join doesn't wait out the seconds of
    /// emulation the user just walked away from.
    boot_cancel: Arc<AtomicBool>,
    /// Live UI readouts published by the drive thread.
    metrics: Arc<Metrics>,
    pub link_code: String,
    pub remote_nickname: String,
    firmware_colors: [Option<u8>; 2],
    /// Live local frame delay — realized as the engine's present delay
    /// (how far the displayed tick trails the local input frontier). The
    /// footer slider writes it; the drive loop applies changes each frame.
    /// Purely local — never negotiated or sent to the peer.
    frame_delay: Arc<AtomicU32>,
    /// Incremental local-perspective match stats, fed by the drive thread
    /// from confirmed telemetry as rounds close. Our own `Arc` (the drive
    /// thread holds a clone), so the post-match results snapshot and the
    /// sidecar write can read it during teardown regardless of how far the
    /// background tasks have already wound down.
    stats: Arc<Mutex<sango_match::analysis::StatsBuilder>>,
    /// Where this match's replay is being recorded, or `None` if the writer
    /// failed to open. The post-match results screen offers to play it back.
    pub replay_path: Option<std::path::PathBuf>,
    /// This session's display, written by the drive thread once per
    /// simulated frame.
    screen: Arc<crate::Framebuffer>,
    /// Repaint/re-check wake — fired per frame by the drive thread and
    /// by the end-detection wires that produce no frame at all (the
    /// receive pump, the reconnect supervisor, the peer-end grace).
    wake: Arc<tokio::sync::Notify>,
    /// When the session was built, for the results screen's match duration.
    started_at: std::time::Instant,
}

pub use sango_net::handoff::PreMatchData;

/// One seat's prepared launch inputs, in local/remote terms: its game,
/// its ROM with any patch already applied, and the SRAM image its
/// console boots. The host builds these from its library's preparation
/// of the committed saves; the session never parses a save itself.
pub struct Seat {
    pub game: &'static sango_gamesupport::Game,
    pub rom: Arc<Vec<u8>>,
    pub sram: Vec<u8>,
}

/// Everything [`PvpSession::new`] needs, as named fields. Assembled by
/// the app's `spawn_pvp` glue.
pub struct PvpSessionArgs<'a> {
    pub local: Seat,
    pub remote: Seat,
    /// The netplay handoff: negotiated terms + the transport bundle.
    pub pre_match: crate::pvp::PreMatchData,
    /// This side's frame delay — realized purely as local display lag (the
    /// engine's present delay). Comes straight from local config; never
    /// negotiated with or sent to the peer.
    pub frame_delay: u32,
    /// Where the match is recorded, or `None` not to record it.
    pub replays: Option<&'a dyn ReplayStore>,
    /// Optional host-owned destination for the finished recording's statistics.
    pub stats_sink: Option<Arc<dyn crate::stats::StatsSink>>,
    /// The host output rate the session's audio stream resamples to.
    pub sample_rate: u32,
    /// Where to stream the match live to spectators, or `None` not to.
    pub spectate: Option<Box<dyn SpectateSink>>,
}

/// A live spectating stream of the match. The session hands it the
/// recording's header once, then every confirmed tick exactly as the
/// replay writer gets it, then the end, so what a viewer receives
/// rebuilds into the match's own replay file byte for byte.
///
/// Every call comes from the drive thread, inside the netplay tick, so
/// an implementation must not block or fail: it queues and returns,
/// and does its networking elsewhere. Nothing it does can affect the
/// match.
pub trait SpectateSink: Send {
    /// The recording's header ([`sango_replay::encode_header`]), once,
    /// before any input, and which player this side is (P1 = 0).
    fn start(&mut self, header: Vec<u8>, local_player_index: u8);
    /// One confirmed tick's inputs, in absolute player order.
    fn push(&mut self, inputs: [sango_replay::stream::Input; 2]);
    /// The match is over. `completed` is the replay's policy: only a
    /// completed match gets its end-of-stream sentinel. `stats`: the
    /// match's statistics as this side folded them, for viewers' results
    /// screen.
    fn finish(&mut self, completed: bool, stats: &sango_match::analysis::MatchStats);
    /// Before [`finish`](Self::finish), if a player left this match.
    fn disconnected(&mut self, _reason: MatchDisconnect) {}
    /// Raised when a spectator wants a snapshot of now: the drive loop
    /// lowers it and hands [`snapshot`](Self::snapshot) the session's
    /// settled state on its next tick. Asked once, at start.
    fn snapshot_wanted(&self) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        None
    }
    /// The state at the start of input `frame` (every tick before it has
    /// been pushed), as the link's bytes, uncompressed: compress and send
    /// it elsewhere, not on the drive thread.
    fn snapshot(&mut self, _frame: u32, _raw: snapshots::SnapshotBytes) {}
    /// A round ended: the rounds each player (absolute, P1 then P2) has
    /// won so far.
    fn score(&mut self, _rounds_won: [u32; 2]) {}
    /// About once a second in a round: each player's (absolute) unit
    /// (HP, max HP, HP Bug) and gauge (Star Force: Noise, tenths of a
    /// percent), whether their Custom Screen is open, and the battle's
    /// turn.
    fn live(
        &mut self,
        _units: &[sango_match::telemetry::UnitObs; 2],
        _gauge: [Option<u16>; 2],
        _custom: [bool; 2],
        _turn: u8,
    ) {
    }
}

impl PvpSession {
    /// This side's player index (P1 = 0, P2 = 1) for the match. Stable across
    /// rounds, so the instrument panel's P1/P2 tag reads it directly rather than
    /// pulling it from the per-round [`RoundStats`].
    pub fn local_player_index(&self) -> u8 {
        self.local_player_index
    }

    /// Player colors in local, then opponent order.
    pub fn firmware_colors(&self) -> [Option<u8>; 2] {
        self.firmware_colors
    }

    /// Current local frame delay — drives the footer slider's
    /// displayed value.
    pub fn frame_delay(&self) -> u32 {
        self.frame_delay.load(Ordering::Relaxed)
    }

    /// Live-set the local frame delay. Purely local: the drive loop applies
    /// it as the engine's present delay on the next frame, no peer
    /// coordination. Clamped to the supported range as a guard against an
    /// out-of-range caller.
    pub fn set_frame_delay(&self, frame_delay: u32) {
        self.frame_delay
            .store(clamp_frame_delay(frame_delay), Ordering::Relaxed);
    }

    /// Completion signal for an orderly process exit. Request the session's
    /// close first, then keep the async runtime alive until this is cancelled.
    pub fn supervisor_done(&self) -> tokio_util::sync::CancellationToken {
        self.supervisor_done.clone()
    }

    /// `true` while our own pair is still being booted and primed on
    /// the drive loop — the session comes up the moment the lobby
    /// exchange is done, and the walk into the games' link battle
    /// happens under it. Seconds on a DS-class game, an instant on a
    /// GBA one; no frame and no sound until it lands.
    pub fn is_booting(&self) -> bool {
        !self.local_primed.load(Ordering::Acquire)
    }

    /// `true` while the drive loop is idling at the ready gate for the
    /// peer to finish priming their own pair (see [`PvpDriver::tick`]).
    /// Our pair is already at its link battle; theirs isn't, so nothing
    /// advances and no frame is published — the match's screen would
    /// otherwise sit black with nothing said about why. A slower
    /// machine on the other end can make this wait quite long.
    pub fn waiting_for_peer(&self) -> bool {
        !self.is_booting() && !self.peer_primed.load(Ordering::Acquire)
    }

    /// Why the boot failed, ready to show, or `None` while it is still
    /// running or has succeeded. A failed boot leaves the session up
    /// with nothing to run: there is no frame coming, and this is the
    /// only thing left to tell the user.
    pub fn prime_error(&self) -> Option<String> {
        self.prime_error.lock().unwrap().as_ref().map(|e| e.to_string())
    }

    /// `true` while the link has dropped and the session is transparently
    /// rebuilding it (direct or matchmaking) — the drive loop is paused and the
    /// PvP view shows a "Reconnecting…" overlay.
    pub fn is_reconnecting(&self) -> bool {
        matches!(self.link.health(), sango_net::link::LinkHealth::Reconnecting { .. })
    }

    /// Fraction of the reconnect give-up window still remaining — `1.0` when a
    /// reconnect just started, falling to `0.0` at the give-up deadline, or
    /// `None` when not reconnecting. Drives the overlay's depleting progress bar.
    pub fn reconnect_progress(&self) -> Option<f32> {
        match self.link.health() {
            sango_net::link::LinkHealth::Reconnecting { started, give_up_at } => {
                let total = give_up_at
                    .saturating_duration_since(started)
                    .as_secs_f32()
                    .max(f32::EPSILON);
                let remaining = give_up_at
                    .saturating_duration_since(std::time::Instant::now())
                    .as_secs_f32();
                Some((remaining / total).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }

    /// Whether the match ran to its natural end (a final round ended and
    /// the runout elapsed) — as opposed to ending by disconnect or quit.
    /// Gates the post-match results screen.
    pub fn is_completed(&self) -> bool {
        self.completed.load(Ordering::Acquire)
    }

    /// Whether the match ended because the remote vanished mid-match —
    /// the peer announced a quit, its channel EOF'd (crash, its own
    /// give-up) or the reconnect window expired (see the link
    /// supervisor). Never set by our own quit paths. Gates the
    /// disconnect dress of the results screen.
    pub fn remote_disconnected(&self) -> bool {
        self.end.remote_disconnected()
    }

    /// Record a player-initiated quit before closing the session.
    pub fn note_local_quit(&self) {
        if !self.completed.load(Ordering::Acquire)
            && !self.end.aborted.load(Ordering::Acquire)
            && !self.cancellation_token.is_cancelled()
        {
            self.end.mark_disconnect(MatchDisconnect::LocalQuit);
        }
    }

    /// Median ping over the last few seconds — drives the frame-delay
    /// suggestion, where smoothing out a transient spike is what we want.
    /// `Some(ZERO)` until the first sample arrives, then `Some(median)`
    /// while the link is up; `None` once the remote drops (the supervisor
    /// retires the link's counter). The UI keys the instrument panel off this:
    /// `None` means "no live link".
    pub fn latency(&self) -> Option<std::time::Duration> {
        self.link.latency()
    }

    /// Raw latest ping — the most recent single measurement, unsmoothed.
    /// Drives the live telemetry plate + sparkline, where the median's lag
    /// would mask a real spike. Same `Some`/`None` link-up semantics as
    /// [`latency`](Self::latency) (both read the same counter), so it gates
    /// the instrument panel identically; only the reported value differs.
    pub fn latency_raw(&self) -> Option<std::time::Duration> {
        self.link.latency_raw()
    }

    /// Smoothed simulation ticks-per-second from the drive loop's
    /// per-frame marks. Independent of UI refresh rate. ZERO until the
    /// second sample lands.
    pub fn tps(&self) -> f32 {
        let mean = self.tps_counter.lock().unwrap().mean_duration();
        if mean.is_zero() {
            0.0
        } else {
            1.0 / mean.as_secs_f32()
        }
    }

    /// What the pacing loop is currently targeting. Pairs with `tps()` —
    /// gap between the two tells you whether the throttler is the cause of
    /// a slow tps or just observing one.
    pub fn fps_target(&self) -> f32 {
        f32::from_bits(self.metrics.fps_target.load(Ordering::Relaxed))
    }

    /// The match stats aggregated so far, in play order. Read at teardown
    /// for the post-match results screen; a round the match never
    /// finished (mid-round disconnect) is in it with its telemetry
    /// intact and no outcome — only the verdict is missing.
    pub fn stats_snapshot(&self) -> sango_match::analysis::MatchStats {
        self.stats.lock().unwrap().snapshot()
    }

    /// How long the match ran, start of session to local completion — or to
    /// now, if completion hasn't been observed yet (it is stamped a frame
    /// after the completion flag flips). For the results screen.
    pub fn match_duration(&self) -> std::time::Duration {
        match *self.end.local_ended_at.lock().unwrap() {
            Some(ended_at) => ended_at.duration_since(self.started_at),
            None => self.started_at.elapsed(),
        }
    }

    /// The clock sync's tick phase, true round trip and pacer trim.
    pub fn clock_sync(&self) -> ClockSync {
        let f = |a: &AtomicU32| Some(f32::from_bits(a.load(Ordering::Relaxed))).filter(|v| v.is_finite());
        ClockSync {
            phase_us: f(&self.metrics.phase_us),
            rtt_us: f(&self.metrics.rtt_true_us),
            period_scale: f64::from_bits(self.metrics.period_scale.load(Ordering::Relaxed)),
        }
    }

    /// What the in-match desync check has found: `None` while every
    /// check has agreed. Once the two simulations differ they never meet
    /// again, so the match plays on but its result is not to be trusted.
    pub fn desync(&self) -> Option<Desync> {
        let first_tick = self.metrics.first_desync_tick.load(Ordering::Relaxed);
        (first_tick != u32::MAX).then(|| Desync {
            first_tick,
            checks: self.metrics.desyncs.load(Ordering::Relaxed),
        })
    }

    /// What the in-match console check has found: `None` while the
    /// pair's two consoles have seen every battle frame alike. Once they
    /// differ (or stop stepping through the same battle frames, see
    /// [`sango_match::split::OneSided`]), player 1's console and player
    /// 2's are playing out two
    /// different fights (on both PCs alike, so [`Self::desync`] stays
    /// quiet); the match plays on, but its result is not to be trusted.
    pub fn console_split(&self) -> Option<ConsoleSplit> {
        let first_tick = self.metrics.first_split_tick.load(Ordering::Acquire);
        (first_tick != u32::MAX).then(|| ConsoleSplit {
            first_tick,
            round: self.metrics.split_round.load(Ordering::Relaxed),
            frames: self.metrics.splits.load(Ordering::Relaxed),
        })
    }

    /// Snapshot of the live netcode metrics for the status bar
    /// (skew, lead, rollback depth). Always available while the
    /// session runs — the SIO engine's simulation never stops
    /// between rounds.
    pub fn round_stats(&self) -> Option<RoundStats> {
        Some(RoundStats {
            skew: self.metrics.skew.load(Ordering::Relaxed),
            lead: self.metrics.queue_len.load(Ordering::Relaxed) as i32,
            depth: self.metrics.depth.load(Ordering::Relaxed),
        })
    }
}

impl crate::Session for PvpSession {
    fn set_displayed_screens(&self, screens: u8) {
        self.displayed_screens.store(screens, Ordering::Relaxed);
    }

    fn local_game(&self) -> &'static sango_gamesupport::Game {
        self.local_game
    }

    fn frame(&self) -> Vec<u8> {
        self.screen.read()
    }

    fn main_engine_history(&self) -> Option<[bool; 3]> {
        self.screen.main_engine_history()
    }

    fn frame_scaled(&self) -> (u32, std::sync::Arc<Vec<u8>>) {
        self.screen.read_scaled()
    }

    fn shareable_screen(&self) -> Option<std::sync::Arc<crate::Framebuffer>> {
        Some(self.screen.clone())
    }

    fn set_display_renderer(&self, renderer: sango_match::DisplayRenderer) {
        self.display_renderer.store(renderer.to_bits(), Ordering::Relaxed);
    }

    fn screen_layout(&self) -> sango_match::ScreenLayout {
        self.layout.clone()
    }

    fn wake(&self) -> Arc<tokio::sync::Notify> {
        self.wake.clone()
    }

    fn set_input(&self, input: crate::HostInput) {
        self.local_input.store(input);
    }

    fn request_close(&self) {
        // Cancelling the token is the whole close signal: it stops the
        // drive thread and the supervisor and flips `is_ended`'s
        // cancellation check. The supervisor announces the quit to the
        // peer (best-effort `Goodbye`) on its way out, so the peer ends
        // at once instead of trying to reconnect to us.
        self.cancellation_token.cancel();
        // Its plain-flag twin, which is what a priming walk deep in a
        // backend can read (see `driver::DriveContext::boot_cancel`). A close
        // during the walk is the one case the token can't reach.
        self.boot_cancel.store(true, Ordering::Release);
    }

    /// True once it's safe to tear the session down. Requires
    /// local completion (the deciding round's end confirmed + runout)
    /// PLUS one of:
    ///   * the peer also sent us `EndOfMatch`, or
    ///   * `PEER_END_GRACE` has elapsed since local completion
    ///     (peer crashed / disconnected — give up waiting).
    ///
    /// The handshake keeps the data channel alive long enough
    /// for the lagging side to also confirm its end and write
    /// its replay tail before we drop the connection. Without it,
    /// whichever side finishes first kills the connection out
    /// from under the other and the other side's replay ends up
    /// truncated.
    fn is_ended(&self) -> bool {
        // A failed boot outranks every check below: the session has
        // nothing left to run, but its reason is on screen and the host
        // tears down on the user's dismissal, not from under it. (The
        // peer dropping while it is up is exactly the case that would
        // otherwise swallow the message.)
        if self.prime_error.lock().unwrap().is_some() {
            return false;
        }
        // The dead-link checks come before the completion gate: a match
        // that ends by disconnect (the peer quit, the reconnect window
        // expired, our own netcode tore down) is over whether or not it
        // ever completed — leaving these behind `completed` stranded
        // mid-match disconnects on a frozen session forever.
        //
        // Remote's data channel closed (RTCPeerConnection drop or
        // SCTP-level disconnect): no EndOfMatch is ever coming, so skip
        // straight to teardown without burning the grace window.
        if self.end.remote_disconnected() {
            return true;
        }
        // The players abandoned the match in-game before any battle:
        // over, uncleanly — nothing to hand the results screen and no
        // EndOfMatch handshake to wait for (the peer's simulation ends
        // its session the same way, on the same pair tick).
        if self.end.aborted.load(Ordering::Acquire) {
            return true;
        }
        // We tore our own netcode down. Same rationale, from our side.
        if self.cancellation_token.is_cancelled() {
            return true;
        }
        if !self.completed.load(Ordering::Acquire) {
            return false;
        }
        if self.end.remote_ended.load(Ordering::Acquire) {
            return true;
        }
        match *self.end.local_ended_at.lock().unwrap() {
            Some(t) => t.elapsed() >= PEER_END_GRACE,
            // The completion flag can flip before the drive loop
            // observes it and stamps the deadline. Hold off
            // teardown for one extra tick rather than firing the
            // grace timer from t=0.
            None => false,
        }
    }
}

/// Subset of the engine's per-frame metrics surfaced in the status bar.
#[derive(Clone, Copy, Debug)]
pub struct RoundStats {
    /// Real-time clock skew the throttler reacts to (see
    /// [`sango_match::Throttler`]). The symmetric network term cancels
    /// in the difference, so this reads ~0 at clock sync, positive when
    /// we're leading (and being slowed), and negative when the peer is
    /// leading.
    pub skew: i32,
    /// Local tick lead: how many local inputs are still unmatched by a
    /// confirmed remote input. Steady around the wire latency at clock
    /// sync; ramps up when the remote falls behind or a delivery stall
    /// holds its confirmed frontier still.
    pub lead: i32,
    /// Misprediction depth: how many speculative frames the last advance
    /// discarded and re-simulated because a confirmed remote input
    /// contradicted the prediction. 0 on a clean frame; spikes mark the
    /// size of each rollback.
    pub depth: u32,
}

impl std::fmt::Debug for PvpSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PvpSession")
            .field("link_code", &self.link_code)
            .field("remote_nickname", &self.remote_nickname)
            .finish_non_exhaustive()
    }
}

impl Drop for PvpSession {
    fn drop(&mut self) {
        // Belt-and-suspenders: even if request_close wasn't
        // called, cancelling the token signals the drive thread and
        // network tasks to wind down.
        self.cancellation_token.cancel();
    }
}

/// Rolling-window tick counter behind the status bar's TPS readout.
/// Marked once per emulated frame, so the reading follows the match
/// rather than the host's refresh rate.
pub struct TpsCounter {
    marks: VecDeque<Instant>,
    window_size: usize,
}

impl TpsCounter {
    pub fn new(window_size: usize) -> Self {
        Self {
            marks: VecDeque::with_capacity(window_size),
            window_size,
        }
    }

    pub fn mark(&mut self) {
        while self.marks.len() >= self.window_size {
            self.marks.pop_front();
        }
        self.marks.push_back(Instant::now());
    }

    /// Average interval between consecutive marks. ZERO if the
    /// counter has fewer than two marks.
    pub fn mean_duration(&self) -> Duration {
        if self.marks.len() < 2 {
            return Duration::ZERO;
        }
        let mut total = Duration::ZERO;
        let mut count = 0u32;
        for (a, b) in self.marks.iter().zip(self.marks.iter().skip(1)) {
            total += *b - *a;
            count += 1;
        }
        total / count
    }
}

#[cfg(test)]
mod frame_delay_tests {
    use super::suggest_frame_delay_with as suggest;
    use std::time::Duration;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_suggestion_leaves_guesses_the_game_hides() {
        // Leads seen in netplay logs: 60 ms -> 2, 215 ms -> 7, 326 ms -> 10.
        assert_eq!(suggest(ms(215), Some(2), 0, false), 5);
        assert_eq!(suggest(ms(215), Some(2), 0, true), 4);
        assert_eq!(suggest(ms(326), Some(2), 0, false), 8);
        assert_eq!(suggest(ms(326), Some(2), 0, true), 7);
        assert_eq!(suggest(ms(60), Some(2), 0, false), 0);
        // Never under the floor, nor past the range.
        assert_eq!(suggest(ms(60), Some(2), 2, false), 2);
        assert_eq!(suggest(ms(0), Some(2), 0, true), 0);
        assert_eq!(suggest(ms(2000), Some(2), 0, false), super::MAX_FRAME_DELAY);
    }

    #[test]
    fn without_a_known_delay_the_suggestion_avoids_guessing() {
        assert_eq!(suggest(ms(215), None, 0, false), 7);
        assert_eq!(suggest(ms(215), None, 0, true), 7);
        assert_eq!(suggest(ms(0), None, 0, false), 1);
    }
}
