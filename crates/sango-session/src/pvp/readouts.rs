//! What the host reads between ticks: boot, link and end state, ping and
//! tick rate, the checks' findings, and the status bar's numbers.

use super::*;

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
        if !self.completed.load(Ordering::Acquire) && !self.cancellation_token.is_cancelled()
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
    /// [`sango_match::pair_check::OneSided`]), player 1's console and player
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
