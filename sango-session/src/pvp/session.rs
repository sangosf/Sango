//! The session the host holds: its state, what building one takes, the
//! live spectating stream it feeds, and the [`crate::Session`] the host
//! drives it through.

use super::*;

pub struct PvpSession {
    pub(super) local_game: &'static sango_gamesupport::Game,
    /// This side's player index (P1 = 0, P2 = 1), picked once at match start and
    /// stable for the whole match. The pair is symmetric — core 0 always runs
    /// player 0's game on both peers — so this is also which core is "ours".
    pub(super) local_player_index: u8,
    pub(super) local_input: Arc<crate::InputCell>,
    /// Flipped once the games' own match-end path is confirmed — the
    /// direct successor of the trap engine's per-game completion hook.
    pub(super) completed: Arc<AtomicBool>,
    /// Which of the console's screens the host is actually showing,
    /// shared with the drive loop so the setting can move mid-match.
    pub(super) displayed_screens: Arc<std::sync::atomic::AtomicU8>,
    /// The host's display renderer, packed
    /// ([`DisplayRenderer::to_bits`](sango_match::DisplayRenderer::to_bits)),
    /// shared with the drive loop, which applies changes.
    pub(super) display_renderer: Arc<AtomicU32>,
    /// Latching end-of-match signals (remote-ended / remote-disconnected /
    /// local-ended). Grouped in [`EndState`]; `is_ended` reads them
    /// alongside `completed` and `cancellation_token`.
    pub(super) end: EndState,
    /// Sliding-window timestamp counter marked once per drive-loop frame —
    /// yields the true simulation TPS regardless of how often the UI polls.
    pub(super) tps_counter: Arc<Mutex<TpsCounter>>,
    /// Drops fire-cancellation through the drive thread and the network
    /// tasks. On Close we cancel + drop the session, which tears the
    /// network loop down cleanly.
    pub(super) cancellation_token: tokio_util::sync::CancellationToken,
    /// Cancelled when the receive supervisor has finished teardown. The
    /// desktop exit path waits on this so its bounded best-effort `Goodbye`
    /// can leave before iced destroys the async runtime.
    pub(super) supervisor_done: tokio_util::sync::CancellationToken,
    /// The console's screens, as the local game's engine presents them
    /// — what `screen` is sized for and what the host sizes its
    /// texture from.
    pub(super) layout: sango_match::ScreenLayout,
    /// The peer link: owns the peer connection, both channels' halves, the
    /// latency readout, and the transparent mid-match reconnect (see
    /// [`sango_net::link`]). The supervisor task holds its own `Arc`; the
    /// session's keeps the transport alive for the match's lifetime, and its
    /// eventual drop closes the connection gracefully (DTLS close_notify → the
    /// peer's prompt EOF).
    pub(super) link: Arc<sango_net::link::Link>,
    /// The two halves of the ready gate, as the session's own readouts:
    /// `local_primed` is set when our pair reaches its link battle
    /// ([`is_booting`](Self::is_booting) until then), `peer_primed`
    /// when the peer says the same
    /// ([`waiting_for_peer`](Self::waiting_for_peer) in between). The
    /// session is on screen for both waits, which is why it publishes
    /// them at all.
    pub(super) local_primed: Arc<AtomicBool>,
    pub(super) peer_primed: Arc<AtomicBool>,
    /// Why the boot failed, if it did — the priming walk timing out on
    /// a game that never reached its link battle, or the engine
    /// refusing to start at all. Filled in by the drive loop
    /// ([`PvpBoot::tick`](crate::Drive::tick)); the session stays up
    /// with nothing to run so the host can say what happened.
    pub(super) prime_error: Arc<Mutex<Option<crate::Error>>>,
    /// Aborts a priming walk still in flight when the session closes,
    /// so the host's drive-thread join doesn't wait out the seconds of
    /// emulation the user just walked away from.
    pub(super) boot_cancel: Arc<AtomicBool>,
    /// Live UI readouts published by the drive thread.
    pub(super) metrics: Arc<Metrics>,
    pub link_code: String,
    pub remote_nickname: String,
    pub(super) firmware_colors: [Option<u8>; 2],
    /// Live local frame delay — realized as the engine's present delay
    /// (how far the displayed tick trails the local input frontier). The
    /// footer slider writes it; the drive loop applies changes each frame.
    /// Purely local — never negotiated or sent to the peer.
    pub(super) frame_delay: Arc<AtomicU32>,
    /// Incremental local-perspective match stats, fed by the drive thread
    /// from confirmed telemetry as rounds close. Our own `Arc` (the drive
    /// thread holds a clone), so the post-match results snapshot and the
    /// sidecar write can read it during teardown regardless of how far the
    /// background tasks have already wound down.
    pub(super) stats: Arc<Mutex<sango_match::analysis::StatsBuilder>>,
    /// Where this match's replay is being recorded, or `None` if the writer
    /// failed to open. The post-match results screen offers to play it back.
    pub replay_path: Option<std::path::PathBuf>,
    /// This session's display, written by the drive thread once per
    /// simulated frame.
    pub(super) screen: Arc<crate::Framebuffer>,
    /// Repaint/re-check wake — fired per frame by the drive thread and
    /// by the end-detection wires that produce no frame at all (the
    /// receive pump, the reconnect supervisor, the peer-end grace).
    pub(super) wake: Arc<tokio::sync::Notify>,
    /// When the session was built, for the results screen's match duration.
    pub(super) started_at: std::time::Instant,
}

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
