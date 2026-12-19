//! The session's subscription: the per-frame wake stream, the gate that
//! holds the next frame until the last one is painted, and the timers
//! that redraw a session with no frames coming.

use super::*;

/// Session-redraw cadence while a priming walk holds the session up
/// (~30 fps), so the notice's pulse and its clock keep moving with no
/// frames coming off the pair. Purely cosmetic, and only ever alive for
/// the length of a walk.
const PRIME_WAIT_UI_TICK: std::time::Duration = std::time::Duration::from_millis(33);

/// Per-emulator-frame wake stream. Yields
/// [`Message::UpdateFramebuffer`] each time someone signals the active
/// session's [`wake`](Session::wake) — the
/// per-frame callback for new screen contents, and the PvP
/// end-detection wires (peer-end packet, peer disconnect, grace
/// timeout) for state-transition checks. Lives only while a session is
/// active, keyed by [`State::session_seq`] so each new session swaps in
/// a stream on its own fresh wake (a signal fired before the stream
/// spins up isn't lost — Notify stores the permit). Keyboard input still
/// flows through [`crate::platform::input_capture`] — see that
/// module's docs for why the subscription path is too laggy for
/// joypad state.
pub fn subscription(state: &State) -> iced::Subscription<Message> {
    let mut subs = Vec::new();
    if let Some(wake) = state.active.as_deref().map(|s| s.wake()) {
        subs.push(iced::Subscription::run_with(
            FrameTag {
                id: state.session_seq,
                wake,
            },
            build_frame_stream,
        ));
    }
    // The scrub bar's prefetch-progress fill is only repainted on redraw,
    // and a paused (or mid-seek) replay fires no `frame_notify` — so the bar
    // would sit frozen while the background prefetcher races ahead. Tick a
    // redraw at ~20 Hz for the duration of the prefetch so it fills live.
    // Playback already redraws at 60 Hz from the frame callback, hence the
    // `is_paused` gate, and the whole thing switches off once prefetch lands.
    let prefetching = state
        .active_as::<replay::ReplaySession>()
        .is_some_and(|r| r.is_paused() && r.prefetch_progress() < r.total_ticks());
    if prefetching {
        subs.push(iced::time::every(std::time::Duration::from_millis(50)).map(|_| Message::UpdateFramebuffer));
    }
    // A live viewer's view change waiting for its frames lets go at most
    // a second later even when none come (the match stalled).
    if state.live.is_some() && state.view_hold.pending() {
        subs.push(iced::time::every(std::time::Duration::from_millis(100)).map(|_| Message::UpdateFramebuffer));
    }
    // A session mid-priming publishes no frames at all — the pair is
    // either not up yet or idling at the ready gate — so its wake never
    // fires and the view would freeze on the frame that installed it.
    // Tick ~30 Hz for the duration so the notice animates and its clock
    // runs; it stops the moment the pair starts producing frames. A
    // failed walk needs no tick: its notice is static, and the boot
    // fired the wake that put it up.
    if state.prime_wait().is_some_and(|w| w.in_progress()) {
        subs.push(iced::time::every(PRIME_WAIT_UI_TICK).map(|_| Message::UpdateFramebuffer));
    }
    // While Esc is held, tick ~30 Hz so the exit overlay's progress
    // bar fills (and the quit fires) even when the emulator isn't
    // producing frame wakes — a paused replay or a mid-reconnect
    // PvP pause. Live sessions redraw at 60 Hz regardless; the tick
    // is only ever load-bearing on the paused paths, and it stops
    // the moment the key comes back up.
    if state.esc_hold.is_some() {
        subs.push(iced::time::every(std::time::Duration::from_millis(33)).map(|_| Message::EscHoldTick));
    }
    iced::Subscription::batch(subs)
}

/// Frame-stream subscription identity. Hashes the install counter
/// ([`State::session_seq`]), so iced keeps one stream alive per
/// session (stable across view rebuilds) and rebuilds it when a new
/// session — with a fresh wake — comes up. The `wake` payload carries
/// the actual handle through to [`build_frame_stream`].
struct FrameTag {
    id: u64,
    wake: std::sync::Arc<tokio::sync::Notify>,
}

/// Paces the frame stream by the window's paints: after a
/// [`Message::UpdateFramebuffer`], the next one waits until the window
/// has drawn ([`frame_painted`], called from the framebuffer's GPU
/// prepare). Windows only paints a window whose message queue is empty,
/// so a session producing frames faster than that (a replay at 2x) must
/// never keep a frame message queued, or the picture freezes while frames
/// pile in. The handler reads the latest frame, so a wake that waits
/// loses nothing, and at normal speed the paint comes long before the
/// next frame, so nothing waits.
///
/// (Before: a timer, at most one message every 16 ms. Windows rounds its
/// short sleeps up to ~15.6 ms, so a frame arriving early waited ~34 ms
/// and the next one replaced it: 1 frame in 9 was never shown. Opening
/// the gate when the message was handled instead of when the window
/// painted kept one message queued at all times at 2x: no paints.)
#[derive(Default)]
struct FrameGate {
    /// A frame message was sent and the window hasn't painted since.
    pending: std::sync::atomic::AtomicBool,
    /// Signalled when it has.
    done: tokio::sync::Notify,
}

static FRAME_GATE: std::sync::LazyLock<FrameGate> = std::sync::LazyLock::new(FrameGate::default);

/// The longest a frame message waits for a paint: a window that isn't
/// painting (minimized, the framebuffer not on screen) still gets its
/// frame messages, which also drive autosave and the match-end checks.
const FRAME_PAINT_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// The window drew the session's framebuffer: the frame stream may send
/// the next frame message.
pub(crate) fn frame_painted() {
    if FRAME_GATE.pending.swap(false, std::sync::atomic::Ordering::AcqRel) {
        FRAME_GATE.done.notify_one();
    }
}

impl std::hash::Hash for FrameTag {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        ("session-frame", self.id).hash(h);
    }
}

fn build_frame_stream(tag: &FrameTag) -> impl futures::Stream<Item = Message> {
    use std::sync::atomic::Ordering;
    // A new stream (a new session) starts with nothing waiting.
    FRAME_GATE.pending.store(false, Ordering::Release);
    futures::stream::unfold(tag.wake.clone(), |wake| async move {
        wake.notified().await;
        // Wait for a paint since the last frame message ([`FrameGate`]).
        // A stale `done` permit only loops once more.
        let gate = &*FRAME_GATE;
        let started = std::time::Instant::now();
        while gate.pending.load(Ordering::Acquire) {
            let left = FRAME_PAINT_WAIT.saturating_sub(started.elapsed());
            if left.is_zero() || tokio::time::timeout(left, gate.done.notified()).await.is_err() {
                break;
            }
        }
        gate.pending.store(true, Ordering::Release);
        Some((Message::UpdateFramebuffer, wake))
    })
}
