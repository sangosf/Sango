//! Network readiness, receive pumping, reconnection, and orderly shutdown.

use super::{EndState, MatchDisconnect, Metrics, STALL_TRIP};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Session-redraw cadence while reconnecting (~30 fps), so the give-up progress
/// bar drains smoothly even though the paused drive loop emits no frames. Purely
/// cosmetic.
const RECONNECT_UI_TICK: std::time::Duration = std::time::Duration::from_millis(33);

/// Grace window after a successful reconnect during which the stall watchdog
/// is suppressed. On reconnect the drive loop is still held at the
/// guess-ahead cap — that's *why* we reconnected — and only resumes as the
/// peer's resent window arrives. The drive loop counts the peer's silence
/// afresh once the pause ends, so this is belt and braces: whatever the
/// reading, the stall can't re-trip the instant the supervisor loops back,
/// before a single resend could land, and renegotiate the transport forever
/// while the sim never resumes. The grace ends early the moment the drive
/// loop advances again; the deadline only bounds the wait so a reconnect
/// that genuinely fails to recover still re-trips.
const RECONNECT_DRAIN_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

// ---------------------------------------------------------------------------
// The ready gate's announcer.

/// Tell the peer our pair is primed, once the boot says so.
///
/// A task of its own because the boot is synchronous and the host
/// chooses where it runs (a blocking thread on the desktop), so it
/// can't await a send itself.
pub(super) fn spawn_primed_announcer(
    link: Arc<sango_net::link::Link>,
    local_primed: Arc<AtomicBool>,
    announce: Arc<tokio::sync::Notify>,
    end: EndState,
    cancel: tokio_util::sync::CancellationToken,
) {
    sango_platform::spawn(async move {
        while !local_primed.load(Ordering::Acquire) {
            tokio::select! {
                _ = cancel.cancelled() => return,
                // `notify_one` before the first `notified()` still wakes
                // it: Notify holds the permit. Re-checking the flag on
                // each pass is what makes the ordering irrelevant.
                _ = announce.notified() => {}
            }
        }
        match link.send_primed().await {
            Ok(()) => log::info!("pvp: announced primed"),
            Err(e) => {
                // The control channel is reliable and ordered, so this
                // only fails when it is dead or dying — its status
                // settled to Error/Closed, or libdatachannel refused the
                // write. There is nothing to retry into: the peer's gate
                // never opens without this packet, and a gate that never
                // opens is a match that hangs with both sides idle. End
                // it as the disconnect it is.
                log::warn!("pvp: could not announce primed, ending match: {e}");
                end.mark_disconnect(MatchDisconnect::RemoteUnknown);
                cancel.cancel();
            }
        }
    });
}

// ---------------------------------------------------------------------------
// The receive pump + link supervisor.

pub(super) struct SupervisorContext {
    pub(super) link: Arc<sango_net::link::Link>,
    pub(super) in_match: sango_net::InMatchTx,
    pub(super) event_tx: std::sync::mpsc::Sender<sango_net::data::Input>,
    pub(super) end: EndState,
    pub(super) completed: Arc<AtomicBool>,
    pub(super) cancel: tokio_util::sync::CancellationToken,
    pub(super) metrics: Arc<Metrics>,
    pub(super) drive_paused: Arc<crate::PauseGate>,
    pub(super) wake: Arc<tokio::sync::Notify>,
    /// Whether our own pair is primed, so a reconnect can re-announce it
    /// (the rebuild drops anything the old transport hadn't delivered).
    pub(super) local_primed: Arc<AtomicBool>,
    /// Process-exit waiter, cancelled after the bounded quit announcement and
    /// the rest of supervisor teardown have completed.
    pub(super) done: tokio_util::sync::CancellationToken,
}

/// Pump one receiver until error/EOF, forwarding events to the drive
/// thread. Returns when the channel dies (the reconnect decision is the
/// supervisor's).
async fn run_receive_pump(
    mut receiver: sango_net::PvpReceiver,
    event_tx: std::sync::mpsc::Sender<sango_net::data::Input>,
    wake: Arc<tokio::sync::Notify>,
) -> std::io::Error {
    loop {
        match receiver.receive().await {
            Ok(input) => {
                if event_tx.send(input).is_err() {
                    return std::io::Error::new(std::io::ErrorKind::BrokenPipe, "drive thread gone");
                }
                // Remote inputs settle ticks; make sure a paused/idle UI
                // still observes progress.
                wake.notify_one();
            }
            Err(e) => return e,
        }
    }
}

/// Receive loop + link supervisor. Reads peer frames into the drive
/// thread's queue until the match ends (completion / cancel) or, when the
/// link drops, until reconnection gives up. Policy lives here — deciding
/// when a trip is worth reconnecting and freezing/unfreezing the drive
/// loop around the attempt. The transport surgery (silent teardown,
/// rebuild, hot-swap under the persistent rennet streams) is
/// [`sango_net::link::Link::reconnect`]'s; the lockstep sim treats the
/// whole gap as a pause, so no state resync is needed.
pub(super) fn spawn_supervisor(ctx: SupervisorContext) {
    let SupervisorContext {
        link,
        in_match,
        event_tx,
        end,
        completed,
        cancel,
        metrics,
        drive_paused,
        wake,
        local_primed,
        done,
    } = ctx;

    let make_receiver = {
        let link = link.clone();
        let in_match = in_match.clone();
        let end = end.clone();
        let wake = wake.clone();
        move || -> Option<sango_net::PvpReceiver> {
            Some(sango_net::PvpReceiver::new(
                link.take_match_receiver()?,
                in_match.clone(),
                link.latency_handle(),
                end.remote_ended.clone(),
                wake.clone(),
            ))
        }
    };

    sango_platform::spawn(async move {
        // Why the receive loop ended this iteration.
        enum Trip {
            /// Local teardown (user quit, match ended, or a fatal error).
            Cancelled,
            /// The peer announced a deliberate quit (the control channel's
            /// `Goodbye`): it is leaving and will never be at a rendezvous,
            /// so the match ends at once — no reconnect window at all.
            PeerQuit,
            /// A channel hit EOF without a goodbye — the peer's reconnect
            /// dropping its old transport (libdatachannel closes gracefully;
            /// there is no silent teardown), its transport declaring the
            /// link dead, or a quit whose goodbye was lost. An unannounced
            /// close is treated as recoverable link loss and gets the normal
            /// per-transport reconnect window.
            Closed,
            /// The drive loop has held at the guess-ahead cap with nothing
            /// from the peer for `STALL_TRIP`: the peer stopped sending
            /// inputs, i.e. a quiet/dead link. Reconnects on the full
            /// per-transport window.
            Stalled,
            /// The peer's inputs overran the rollback horizon
            /// ([`sango_net::data::InputOverrun`]). The streams carry across a
            /// reconnect, so one can't help: ends the match, and says so.
            Overrun,
        }

        let mut receiver = make_receiver().expect("bring_up parks the in-match receiver");
        // Set after each successful reconnect to `now + RECONNECT_DRAIN_GRACE`:
        // the stall watch stays quiet until the drive loop advances again or
        // this passes, so the just-reconnected (still-held) loop can't
        // instantly re-trip.
        let mut drain_until: Option<std::time::Instant> = None;
        let trip_ms = STALL_TRIP.as_millis() as u32;
        loop {
            // The stall watch: poll how long the drive loop, held at the
            // guess-ahead cap, has gone without a peer input. Coarse (10 Hz)
            // is fine — the trip is seconds out. A loop that advances (0)
            // clears any post-reconnect drain grace (the link recovered); a
            // hold quiet for `STALL_TRIP` trips a stall — unless we're still
            // inside the grace, where a held loop is the expected pre-drain
            // state.
            //
            // Not the queue depth, which this watched before the cap: held at
            // the cap, the queue stays at a dozen ticks however dead the link.
            let stall_watch = async {
                loop {
                    let quiet_ms = metrics.stall_quiet_ms.load(Ordering::Relaxed);
                    if quiet_ms == 0 {
                        drain_until = None;
                    } else if quiet_ms >= trip_ms && drain_until.is_none_or(|t| std::time::Instant::now() >= t) {
                        log::info!("pvp: no input from the peer for {quiet_ms} ms while holding");
                        return;
                    }
                    sango_platform::sleep(std::time::Duration::from_millis(100)).await;
                }
            };
            let trip = tokio::select! {
                biased;
                _ = cancel.cancelled() => Trip::Cancelled,
                end = link.watch_control() => match end {
                    sango_net::link::ControlEnd::Goodbye => {
                        log::info!("pvp: peer announced a quit");
                        Trip::PeerQuit
                    }
                    sango_net::link::ControlEnd::Eof => Trip::Closed,
                },
                e = run_receive_pump(receiver, event_tx.clone(), wake.clone()) => {
                    if sango_net::data::InputOverrun::is(&e) {
                        log::warn!("pvp: {e}; ending match");
                        Trip::Overrun
                    } else {
                        log::info!("pvp in-match channel closed: {e:?}");
                        Trip::Closed
                    }
                }
                _ = stall_watch => Trip::Stalled,
            };

            // Announce a deliberate quit before closing the transport. An
            // internal failure can also cancel the session; don't send a
            // deliberate-quit signal for that. Keep orderly teardown for a
            // match the simulations already ended.
            if matches!(trip, Trip::Cancelled) {
                if matches!(end.disconnect(), Some(MatchDisconnect::LocalQuit)) || completed.load(Ordering::Acquire) {
                    link.send_goodbye().await;
                }
                break;
            }

            // Leaving on purpose, so the peer hears it like any other quit
            // rather than trying to reconnect. The match ends just below.
            if matches!(trip, Trip::Overrun) {
                link.send_goodbye().await;
            }

            // Reconnect on any mid-match link loss — a stalled input queue
            // *or* a bare channel close — as long as the transport can
            // rebuild and the match isn't ending (our completion, the
            // peer's EndOfMatch). An announced quit
            // (`PeerQuit`) never reconnects — the peer told us it isn't
            // coming back; every unannounced loss uses the normal transport
            // budget.
            let reconnectable = matches!(trip, Trip::Stalled | Trip::Closed)
                && link.can_reconnect()
                && !completed.load(Ordering::Acquire)
                && !end.remote_ended.load(Ordering::Acquire);
            if !reconnectable {
                end.mark_disconnect(if matches!(trip, Trip::PeerQuit) {
                    MatchDisconnect::RemoteQuit
                } else {
                    MatchDisconnect::RemoteUnknown
                });
                cancel.cancel();
                break;
            }

            // Freeze the drive loop while the link is down. Both peers
            // converge on the rebuild: whoever trips first goes silent,
            // which stall-trips the other within `STALL_TRIP`.
            drive_paused.set(true);
            wake.notify_one();
            log::info!("pvp link dropped — pausing to reconnect");

            // Rebuild + hot-swap (the link's job), ticking the UI at
            // ~30 fps so the give-up bar drains smoothly while the paused
            // drive loop produces no frames.
            let restored = {
                let ui_tick = async {
                    let mut iv = sango_platform::Ticker::immediate(RECONNECT_UI_TICK);
                    loop {
                        iv.tick().await;
                        wake.notify_one();
                    }
                };
                let timeout = link.reconnect_timeout().unwrap_or_default();
                let watchdog_done = tokio_util::sync::CancellationToken::new();
                {
                    let end = end.clone();
                    let cancel = cancel.clone();
                    let drive_paused = drive_paused.clone();
                    let wake = wake.clone();
                    let watchdog_done = watchdog_done.clone();
                    // This task is deliberately independent of the reconnect
                    // future: when the displayed budget runs out, end the
                    // session even if WebRTC cleanup is still stuck.
                    sango_platform::spawn(async move {
                        tokio::select! {
                            biased;
                            _ = watchdog_done.cancelled() => {}
                            _ = cancel.cancelled() => {}
                            _ = sango_platform::sleep(timeout) => {
                                end.mark_disconnect(MatchDisconnect::RemoteTimeout);
                                drive_paused.set(false);
                                cancel.cancel();
                                wake.notify_one();
                            }
                        }
                    });
                }

                let restored = tokio::select! {
                    restored = link.reconnect() => restored,
                    _ = ui_tick => unreachable!(),
                };
                watchdog_done.cancel();
                restored
            };

            if !restored {
                // A failed rebuild without cancellation exhausted the
                // reconnect budget. The watchdog may have recorded it first.
                if !cancel.is_cancelled() {
                    end.mark_disconnect(MatchDisconnect::RemoteTimeout);
                }
                cancel.cancel();
                drive_paused.set(false);
                break;
            }

            // Fresh receiver over the swapped channel, same `in_match` —
            // the rennet in-stream (seq/ack) carries across the swap, so
            // the peer's resent window fills our gap contiguously. The
            // drive loop resumes; the guess-ahead cap holds it until the
            // resends let it settle on.
            receiver = make_receiver().expect("reconnect parks a fresh receiver");
            // The swap rebuilds the control channel too, so an earlier
            // `Primed` may have died with the old transport. Say it again:
            // a peer still waiting on the ready gate has nothing else to
            // wait for, and one it has already latched is a no-op. A
            // rejected send means the fresh channel is already gone —
            // same as the first announcement, there is nothing to retry
            // into, so end rather than leave the peer at a gate that
            // never opens.
            if local_primed.load(Ordering::Acquire) {
                if let Err(e) = link.send_primed().await {
                    log::warn!("pvp: primed re-announce failed after reconnect, ending match: {e}");
                    end.mark_disconnect(MatchDisconnect::RemoteUnknown);
                    cancel.cancel();
                    drive_paused.set(false);
                    break;
                }
            }
            // Hold the stall watch off until the resumed drive loop advances
            // again (or the grace lapses), so a still-held loop can't
            // instantly re-trip the stall and bounce us straight back into
            // another reconnect.
            drain_until = Some(std::time::Instant::now() + RECONNECT_DRAIN_GRACE);
            drive_paused.set(false);
            wake.notify_one();
            log::info!("pvp transparently reconnected the link");
        }

        // Teardown: retire latency so `latency()` reads `None` and the
        // telemetry panel retires, and wake the session to re-check
        // `is_ended` (the drive loop may already be gone, so no frame is
        // coming).
        link.retire_latency();
        drive_paused.set(false);
        wake.notify_one();
        done.cancel();
    });
}
