//! What the drive loop, the supervisor and the session share: the
//! end-of-match signals, the live metrics, and what the in-match checks
//! found.

use super::*;

/// How long the peer's inputs may stay away while the drive loop holds
/// past the allowed guess depth before the link counts as dead and the
/// supervisor reconnects: about what 180 unmatched ticks
/// ([`sango_net::data::RECONNECT_QUEUE_LENGTH`]) took to build up before
/// the cap, when the queue depth was the trip.
pub(super) const STALL_TRIP: Duration = Duration::from_secs(3);

/// The in-match desync check runs every this many settled ticks (about a
/// second). Both peers must agree on it, so it is fixed here.
pub(super) const STATE_CHECK_EVERY: u32 = 60;

/// Upper bound on how long `is_ended` waits for the peer's
/// `EndOfMatch` packet after local completion. Wide enough to
/// cover slow networks + the typical match-end animation, tight
/// enough that a crashed peer doesn't pin the UI for long.
pub(super) const PEER_END_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// The latching end-of-match signals, grouped so the teardown policy
/// lives in one place instead of four loose atomics on the session.
///
/// Each field starts cleared and flips exactly once as the match winds
/// down; [`PvpSession::is_ended`] combines them with the completion +
/// cancellation tokens. Every field is an `Arc`, so [`Clone`] hands out a
/// shared handle: the net receive task, the supervisor, and the drive
/// thread each keep one and raise their own signal.
#[derive(Clone, Default)]
pub(super) struct EndState {
    /// Remote's in-game match-end handshake (the in-band `data::wire`
    /// `EndOfMatch` marker) arrived — raised by the net receive task
    /// ([`sango_net::PvpReceiver`]).
    /// `is_ended` honors it so the lagging side gets time to write its
    /// replay tail before we drop the data channel.
    pub(super) remote_ended: Arc<AtomicBool>,
    /// The first terminal disconnect or explicit local quit. For a remote
    /// disconnect `is_ended` skips straight past the grace window.
    pub(super) disconnect: Arc<AtomicU8>,
    /// Wall-clock instant we first observed local completion, or `None`
    /// until then. Pulls double duty: the drive thread fires our
    /// `EndOfMatch` exactly once on the `None → Some` edge, and `is_ended`
    /// reads the stamp as the fallback grace deadline so a silent peer
    /// can't pin us forever.
    pub(super) local_ended_at: Arc<Mutex<Option<std::time::Instant>>>,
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
    pub(super) fn disconnect(&self) -> Option<MatchDisconnect> {
        match self.disconnect.load(Ordering::Acquire) {
            1 => Some(MatchDisconnect::RemoteUnknown),
            2 => Some(MatchDisconnect::RemoteTimeout),
            3 => Some(MatchDisconnect::RemoteQuit),
            4 => Some(MatchDisconnect::LocalQuit),
            _ => None,
        }
    }

    pub(super) fn mark_disconnect(&self, reason: MatchDisconnect) {
        let _ = self.disconnect.compare_exchange(0, reason as u8, Ordering::AcqRel, Ordering::Acquire);
    }

    pub(super) fn remote_disconnected(&self) -> bool {
        matches!(self.disconnect(), Some(reason) if !matches!(reason, MatchDisconnect::LocalQuit))
    }
}

/// Live per-frame readouts the drive thread publishes for the UI —
/// the instrument panel and sparklines read these between frames.
#[derive(Default)]
pub(super) struct Metrics {
    /// Clock-sync skew the throttler reacts to (positive = we lead).
    pub(super) skew: std::sync::atomic::AtomicI32,
    /// Local inputs not yet matched by a remote input.
    pub(super) queue_len: AtomicU32,
    /// Speculative ticks the last advance rolled back.
    pub(super) depth: AtomicU32,
    /// What the pacing loop currently targets, f32 bits (base rate minus
    /// the throttler's shave).
    pub(super) fps_target: AtomicU32,
    /// Clock sync tick phase, µs this side runs later than the peer, f32
    /// bits (NaN while unknown).
    pub(super) phase_us: AtomicU32,
    /// Clock sync true round trip, µs, f32 bits (NaN while unknown).
    pub(super) rtt_true_us: AtomicU32,
    /// The phase governor's pacer period factor, f64 bits.
    pub(super) period_scale: std::sync::atomic::AtomicU64,
    /// While the drive loop holds at the guess-ahead cap: ms since the
    /// peer's last input arrived (at least 1). 0 while it advances. The
    /// supervisor's stall trip reads it.
    pub(super) stall_quiet_ms: AtomicU32,
    /// Desync checks whose hashes differed, and the settled tick of the
    /// first (`u32::MAX` until one does).
    pub(super) desyncs: AtomicU32,
    pub(super) first_desync_tick: AtomicU32,
    /// Battle frames the pair's two consoles saw differently; the
    /// settled tick the consoles were first found split on (`u32::MAX`
    /// until they are), and its round.
    pub(super) splits: AtomicU32,
    pub(super) first_split_tick: AtomicU32,
    pub(super) split_round: AtomicU32,
}

impl Metrics {
    pub(super) fn new(expected_fps: f32) -> Self {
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
    pub(super) fn first_split(&self, tick: u32, round: u32) -> bool {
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
