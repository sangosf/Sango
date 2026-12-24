//! Data plane: the live in-match protocol.
//!
//! tango's concrete [`protocol`] [`Element`](protocol::Element) (wired into the
//! generic [`rennet`] frame codec + redundancy-window / cumulative-ack
//! reliability streams), plus the [`InMatchTx`] / [`PvpSender`] / [`PvpReceiver`]
//! adapters that run them over the unreliable in-match channel and present the
//! match's ordered [`Input`] stream. Loss-tolerant by design — it never assumes
//! the reliable/ordered guarantee the control plane relies on.

use sango_net_protocol::data as protocol;

use super::{LatencyCounter, PacketSink, PacketStream};

/// Send half of the data plane's transport: a thin, untyped byte pipe over the
/// unreliable in-match channel. Where the control plane's
/// [`Sender`](super::Sender) frames typed `Packet`s, this one ships whatever
/// bytes it's handed — a `protocol::Frame` already owns its wire format — so its
/// whole surface is [`send`](Self::send). Pairs with [`Receiver`].
pub struct Sender {
    /// Shared with the sends [`crate::netsim`] delays, which go out later
    /// from their own tasks.
    sink: std::sync::Arc<tokio::sync::Mutex<Box<dyn PacketSink>>>,
}

impl Sender {
    pub fn new(sink: Box<dyn PacketSink>) -> Self {
        Self {
            sink: std::sync::Arc::new(tokio::sync::Mutex::new(sink)),
        }
    }

    /// Ship one pre-serialized `protocol::Frame` (or any opaque datagram) to the
    /// peer — one `send` is one datagram on the wire. Simulated network
    /// conditions ([`crate::netsim`]) may lose it, or send it late from a
    /// task of its own (whose error, like a lost datagram's, goes unseen).
    pub async fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        use crate::netsim::{fate, Fate, Way};
        match fate(Way::Outgoing) {
            Fate::Pass => self.sink.lock().await.send(bytes).await,
            Fate::Drop => Ok(()),
            Fate::Deliver(delays) => {
                for d in delays {
                    if d.is_zero() {
                        self.sink.lock().await.send(bytes).await?;
                        continue;
                    }
                    let sink = self.sink.clone();
                    let bytes = bytes.to_vec();
                    crate::platform::spawn(async move {
                        crate::platform::sleep(d).await;
                        let _ = sink.lock().await.send(&bytes).await;
                    });
                }
                Ok(())
            }
        }
    }
}

/// A received datagram [`crate::netsim`] holds back, ordered by when it is
/// due (earliest first, then by arrival).
struct Held {
    due: std::time::Instant,
    seq: u64,
    bytes: Vec<u8>,
}

impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        (self.due, self.seq) == (other.due, other.seq)
    }
}
impl Eq for Held {}
impl PartialOrd for Held {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Held {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Reversed: `BinaryHeap` pops its greatest.
        (other.due, other.seq).cmp(&(self.due, self.seq))
    }
}

/// Receive half of the data plane's transport — the counterpart to [`Sender`].
/// Yields whole datagrams as raw bytes; the caller ([`PvpReceiver`]) decodes each
/// into a `protocol::Frame`. A clean channel close surfaces as
/// `io::ErrorKind::UnexpectedEof`.
pub struct Receiver {
    stream: Box<dyn PacketStream>,
    /// Datagrams simulated network conditions delay, until they are due.
    held: std::collections::BinaryHeap<Held>,
    seq: u64,
}

impl Receiver {
    pub fn new(stream: Box<dyn PacketStream>) -> Self {
        Self {
            stream,
            held: Default::default(),
            seq: 0,
        }
    }

    /// Read one datagram off the unreliable channel. Cancel-safe: a
    /// datagram held back stays held when the call is dropped.
    pub async fn recv(&mut self) -> std::io::Result<Vec<u8>> {
        use crate::netsim::{fate, Fate, Way};
        loop {
            let now = std::time::Instant::now();
            let wait = match self.held.peek() {
                Some(h) if h.due <= now => return Ok(self.held.pop().unwrap().bytes),
                Some(h) => Some(h.due - now),
                None => None,
            };
            let bytes = match wait {
                None => self.stream.recv().await?,
                Some(wait) => {
                    let recv = std::pin::pin!(self.stream.recv());
                    let sleep = std::pin::pin!(crate::platform::sleep(wait));
                    match futures::future::select(recv, sleep).await {
                        futures::future::Either::Left((r, _)) => r?,
                        futures::future::Either::Right(_) => continue,
                    }
                }
            };
            match fate(Way::Incoming) {
                Fate::Pass => return Ok(bytes),
                Fate::Drop => {}
                Fate::Deliver(delays) => {
                    let now = std::time::Instant::now();
                    for d in delays {
                        self.seq += 1;
                        self.held.push(Held {
                            due: now + d,
                            seq: self.seq,
                            bytes: bytes.clone(),
                        });
                    }
                }
            }
        }
    }
}

/// The in-match streams, keyed on tango's [`protocol::InMatch`] descriptor.
type OutStream = rennet::OutStream<protocol::InMatch>;
type InStream = rennet::InStream<protocol::InMatch>;

/// In-match input-buffer budget — two coupled depths expressed as one.
///
/// [`RECONNECT_QUEUE_LENGTH`] was the depth the session waited for before
/// declaring a dead link; [`MAX_QUEUE_LENGTH`] (the rollback horizon, which
/// rennet's redundancy window and reorder buffer are sized against) is
/// *derived* from it, so the horizon can't end up smaller than the depth it
/// has to out-cover.
///
/// The session no longer lets the queue get there: its guess-ahead cap
/// holds the drive loop at most `sango_session::pvp::GUESS_AHEAD_CEILING`
/// ticks past the peer's last input, and its dead-link trip is how long the
/// peer stays silent while held (about the 3 s the queue took to reach this
/// depth before). The depth stays as the bound a peer's queue can never
/// outgrow, with [`STALL_HEADROOM`](sango_net_protocol::data) as margin.
///
/// 180 frames ≈ 3 s of play (at 60 fps, just above the GBA frame rate).
/// The value lives with the wire codec in sango-net-protocol (the
/// horizon is protocol-visible — every implementation must agree).
pub use sango_net_protocol::data::{MAX_QUEUE_LENGTH, RECONNECT_QUEUE_LENGTH};

/// Send-pump queue depth. Deeper than the unacked-local-input cap so that
/// under a genuinely stalled wire the overflow bail fires before the pump's
/// channel ever blocks the frame — backpressure semantics match the old
/// inline send. The slack on top is margin, nothing sized against it.
const SEND_PUMP_DEPTH: usize = MAX_QUEUE_LENGTH + 8;

/// Upper bound on the outstanding-send timestamps kept for RTT measurement.
/// The deque is trimmed by the peer's acks every frame, so it stays tiny in
/// steady state; this only bounds the book-keeping if the peer goes silent
/// (acks stop), at which point a sample beyond the rollback horizon would be
/// meaningless anyway. Sized to the horizon for that reason.
const MAX_RTT_SAMPLES: usize = MAX_QUEUE_LENGTH;

/// Every data send is followed by a copy of the window this long after, as
/// a fraction of the heartbeat (one nominal tick): about half a tick, so a
/// loss that takes one datagram rarely takes its copy too. The copy is built
/// fresh (its own clock stamps, our newest ack), and the receiver already
/// takes repeats: each seq once, the newest meta.
const COPY_DIVISOR: u32 = 2;

/// Copies stop while our oldest unacked input has waited this much longer
/// than a round trip: the round trip is down, both copies die anyway, and
/// SCTP may be backing off (a retransmit timeout drops its congestion
/// window to one MTU, which doubled traffic could then fill at about
/// 150 ms of ping, queueing the originals behind copies)...
const COPY_STALL: std::time::Duration = std::time::Duration::from_millis(200);
/// ...and for this long after the acks catch up again, while the window
/// grows back.
const COPY_RESUME: std::time::Duration = std::time::Duration::from_secs(1);

/// One tick's input as it crosses the wire, oriented to its sender: the
/// committed local joyflags (and, on a console with one, the stylus) for
/// that tick, plus the sender's local tick
/// advantage at send time — how far its local input leads the remote input
/// it has received (the input queue's signed lead). The receiver subtracts
/// the advantage from its own to get the raw skew that drives the time-sync
/// throttler ([`sango_match::Throttler`]). Tick is positional — seq order on
/// the wire, never embedded.
#[derive(Clone, Debug)]
pub struct Input {
    pub joyflags: u16,
    pub touch: Option<(u8, u8)>,
    pub tick_advantage: i16,
    /// The pacer deadline of the tick this input belongs to, for the
    /// clock sync's lead samples. Local only: never sent, `None` on a
    /// received input.
    pub tick_deadline: Option<std::time::Instant>,
    /// When that tick really started (with `tick_deadline`, its lateness).
    /// Local only, like `tick_deadline`.
    pub tick_started: Option<std::time::Instant>,
}

/// Shared per-match stream state: the outbound seq/redundancy window
/// ([`rennet::OutStream`]) and the inbound reorder/ack machinery
/// ([`rennet::InStream`]). Locked briefly — no awaits held — from the send
/// pump, the receive loop, and the session's in-band EndOfMatch fire.
struct InMatchState {
    out: OutStream,
    inn: InStream,
    /// First-send wall time of each unconfirmed seq, ascending by seq. Pushed
    /// when a brand-new seq ships; popped as the peer's cumulative ack confirms
    /// it, and the freshest just-confirmed entry dates the round-trip. This is
    /// how RTT is measured now that there's no separate ping/pong probe — the
    /// ack the peer already piggybacks on every frame is the echo.
    sent_times: std::collections::VecDeque<(u32, std::time::Instant)>,
    /// Clock offset, tick phase and true round trip (see
    /// [`crate::timesync`]).
    sync: crate::timesync::TimeSync,
    /// Our newest settled-state hash, ridden on every datagram's meta
    /// until a newer one replaces it (the desync check).
    state_hash: Option<protocol::StateHash>,
    /// The peer's state hashes not yet taken, oldest first, each tick
    /// once (every datagram repeats the newest), and the newest tick seen.
    peer_state_hashes: std::collections::VecDeque<protocol::StateHash>,
    peer_state_hash_tick: Option<u32>,
    /// When the acks last caught up after a stall (see
    /// [`InMatchState::ack_stalled`]): copies pause across both (see
    /// [`InMatchTx::schedule_copy`]).
    ack_resumed_at: Option<std::time::Instant>,
    /// When the peer's last datagram arrived, and the last one that brought
    /// something new: datagrams without anything new are the peer's
    /// heartbeat, while it isn't ticking (see [`InMatchTx::peer_idle`]).
    last_datagram: Option<std::time::Instant>,
    last_new: Option<std::time::Instant>,
}

impl InMatchState {
    /// Whether our oldest unacked input has waited more than a round trip
    /// (the NTP median, which includes the peer's send wait; half a second
    /// before there is one) plus [`COPY_STALL`]. Nothing owed is never a
    /// stall.
    fn ack_stalled(&self, now: std::time::Instant) -> bool {
        let rtt = self
            .sync
            .ntp_rtt_us()
            .map_or(std::time::Duration::from_millis(500), |us| {
                std::time::Duration::from_micros(us.max(0.0) as u64)
            });
        self.sent_times
            .front()
            .is_some_and(|&(_, t)| now.saturating_duration_since(t) > rtt + COPY_STALL)
    }

    /// Whether a copy may go out now.
    fn copies_open(&self, now: std::time::Instant) -> bool {
        let resuming = self
            .ack_resumed_at
            .is_some_and(|t| now.saturating_duration_since(t) < COPY_RESUME);
        !resuming && !self.ack_stalled(now)
    }
}

/// Peer state hashes kept untaken before the oldest are dropped: a
/// minute of checks at one a second, far more than a host lets pile up.
const MAX_PEER_STATE_HASHES: usize = 64;

impl InMatchState {
    /// The frame for the current window, with the clock fields built fresh
    /// for this datagram (rennet repeats the stored meta on every resend).
    fn frame(&mut self) -> protocol::Frame {
        let w = self.out.window();
        let mut meta = protocol::Meta {
            tick_advantage: w.meta.tick_advantage,
            state_hash: self.state_hash,
            ..protocol::Meta::default()
        };
        self.sync
            .stamp(&mut meta, self.out.newest_seq(), std::time::Instant::now());
        protocol::data_frame(w.base, self.inn.ack(), meta, w.entries)
    }
}

impl InMatchState {
    /// Reassemble a frame's elements, and refuse a peer that can't be keeping
    /// its own guess-ahead cap: it holds at most
    /// `sango_session::pvp::GUESS_AHEAD_CEILING` ticks plus its frame delay
    /// past the last input it got from us, and it can only have got what we
    /// have sent, so its stream never runs a horizon ahead of ours. One that
    /// does sends faster than it plays, and would grow the session's input
    /// queue without end.
    fn accept(&mut self, frame: &protocol::Frame) -> Result<rennet::Window<protocol::InMatch>, InputOverrun> {
        let window = self.inn.accept(frame).map_err(|rennet::HorizonExceeded| InputOverrun)?;
        if self.inn.ack().saturating_sub(self.out.next_seq()) > protocol::HORIZON {
            return Err(InputOverrun);
        }
        Ok(window)
    }
}

/// The peer's inputs overran the rollback horizon: a gap wider than the peer
/// still holds the inputs for, or a stream running that far ahead of ours.
/// Neither can be recovered from, by a reconnect either, since the streams
/// carry across one: the match has to end. [`PvpReceiver::receive`] returns it
/// inside an [`std::io::Error`]; [`InputOverrun::is`] tells it from a lost link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputOverrun;

impl InputOverrun {
    pub fn is(e: &std::io::Error) -> bool {
        e.get_ref().is_some_and(|inner| inner.is::<InputOverrun>())
    }
}

impl std::fmt::Display for InputOverrun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the peer's inputs overran the rollback horizon")
    }
}

impl std::error::Error for InputOverrun {}

/// What [`InMatchTx::recv`] extracts from one incoming frame: the elements it
/// made contiguous (seq order), the freshest per-frame [`protocol::Meta`] (whose
/// `tick_advantage` feeds the throttler), and a ping sample, if any.
struct Delivery {
    elements: Vec<protocol::Element>,
    meta: protocol::Meta,
    rtt: Option<std::time::Duration>,
}

/// Send handle for the unreliable in-match channel (stream-1 data channel).
/// Shared by the per-frame input pump, the receive loop's ack
/// replies, and the session's in-band `EndOfMatch`. Carries [`protocol`] frames
/// over [`Sender::send`].
#[derive(Clone)]
pub struct InMatchTx {
    state: std::sync::Arc<std::sync::Mutex<InMatchState>>,
    sink: std::sync::Arc<tokio::sync::Mutex<Sender>>,
    /// Count of data frames (inputs/markers) sent. The heartbeat watches this
    /// to tell "the emulator is sending" from "the emulator has stalled".
    data_sends: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Retransmit-heartbeat cadence. The heartbeat task is spawned in [`new`]
    /// and runs for the life of the channel.
    heartbeat: std::time::Duration,
    /// Match teardown: no copy goes out after it.
    cancel: tokio_util::sync::CancellationToken,
}

impl InMatchTx {
    /// Build the in-match send handle and start its retransmit heartbeat. The
    /// heartbeat is transparent — callers just `send_*`; the channel keeps the
    /// unacked window flowing on its own when the emulator goes quiet (see
    /// [`run_heartbeat`](Self::run_heartbeat)). `heartbeat` is the resend
    /// cadence (the caller picks it — typically one emulator frame). `cancel`
    /// stops the heartbeat at match teardown — and *only* then: a transport
    /// error doesn't end it, so the heartbeat keeps running (and the unacked
    /// window keeps living in the out-stream) across a mid-match reconnect,
    /// resending the moment the coordinator swaps a live `sink` back in.
    ///
    /// Must be called within a Tokio runtime (it spawns the heartbeat task).
    pub fn new(sink: Sender, heartbeat: std::time::Duration, cancel: tokio_util::sync::CancellationToken) -> Self {
        let this = Self {
            state: std::sync::Arc::new(std::sync::Mutex::new(InMatchState {
                out: OutStream::new(protocol::HORIZON),
                inn: InStream::new(protocol::HORIZON),
                sent_times: std::collections::VecDeque::new(),
                sync: crate::timesync::TimeSync::new(std::time::Instant::now()),
                state_hash: None,
                peer_state_hashes: std::collections::VecDeque::new(),
                peer_state_hash_tick: None,
                ack_resumed_at: None,
                last_datagram: None,
                last_new: None,
            })),
            sink: std::sync::Arc::new(tokio::sync::Mutex::new(sink)),
            data_sends: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            heartbeat,
            cancel: cancel.clone(),
        };
        crate::platform::spawn(this.clone().run_heartbeat(cancel));
        this
    }

    /// Retarget the sink at a rebuilt transport — the reconnect hot-swap. The
    /// out/in streams (and the unacked window) are untouched: the heartbeat's
    /// next resend through the new sink bridges the whole outage.
    pub async fn swap_sink(&self, new: Sender) {
        *self.sink.lock().await = new;
    }

    /// Push an element, snapshot the current redundancy window + cumulative ack into
    /// one frame, and ship it. The state lock is dropped before the await.
    /// `tick` is an input's tick (pacer deadline, real start), for the
    /// clock sync.
    async fn send_frame_with(
        &self,
        push: impl FnOnce(&mut OutStream),
        tick: Option<(std::time::Instant, std::time::Instant)>,
    ) -> std::io::Result<()> {
        let sends = self.data_sends.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let frame = {
            let mut st = self.state.lock().unwrap();
            push(&mut st.out);
            if let (Some(seq), Some((deadline, started))) = (st.out.newest_seq(), tick) {
                st.sync.record_tick(seq, deadline, started);
            }
            // Stamp the newest seq's first-send time for ack-derived RTT. Only a
            // brand-new (higher) seq lands here; resends and the heartbeat don't
            // touch this, so the time stays anchored to first transmission.
            if let Some(seq) = st.out.newest_seq() {
                if st.sent_times.back().is_none_or(|&(prev, _)| seq > prev) {
                    st.sent_times.push_back((seq, std::time::Instant::now()));
                    while st.sent_times.len() > MAX_RTT_SAMPLES {
                        st.sent_times.pop_front();
                    }
                }
            }
            st.frame()
        };
        self.sink.lock().await.send(&frame.to_vec()).await?;
        self.schedule_copy(sends);
        Ok(())
    }

    /// Send the window again half a tick from now ([`COPY_DIVISOR`]), so a
    /// lost datagram rarely costs the peer a tick: unless another data send
    /// goes out first (its own copy then covers this window), the match
    /// ends, or the round trip is down ([`COPY_STALL`], [`COPY_RESUME`]).
    /// Built fresh, like a heartbeat resend. Copies don't count as data
    /// sends, so the heartbeat's "the emulator is sending" test is
    /// unchanged.
    fn schedule_copy(&self, sends: u64) {
        let this = self.clone();
        crate::platform::spawn(async move {
            crate::platform::sleep(this.heartbeat / COPY_DIVISOR).await;
            if this.cancel.is_cancelled()
                || this.data_sends.load(std::sync::atomic::Ordering::Relaxed) != sends
                || !this.state.lock().unwrap().copies_open(std::time::Instant::now())
            {
                return;
            }
            if let Err(e) = this.resend_window().await {
                // Mid-reconnect the sink is a dropped channel; like the
                // heartbeat's resends, not terminal.
                log::debug!("pvp copy send failed (continuing): {e}");
            }
        });
    }

    pub async fn send_input(&self, input: Input) -> std::io::Result<()> {
        let tick = input
            .tick_deadline
            .map(|deadline| (deadline, input.tick_started.unwrap_or(deadline)));
        self.send_frame_with(
            move |out| {
                out.push_with_meta(
                    protocol::Element::Input {
                        joyflags: input.joyflags & sango_net_protocol::data::KEYS_MASK,
                        touch: input.touch,
                    },
                    protocol::Meta {
                        tick_advantage: input.tick_advantage,
                        ..protocol::Meta::default()
                    },
                );
            },
            tick,
        )
        .await
    }

    /// In-band match-end: rides the same ordered seq stream as inputs, so the
    /// peer sees it exactly once and only after every preceding input.
    pub async fn send_end_of_match(&self) -> std::io::Result<()> {
        // The marker takes a seq, so seqs stop pairing with ticks.
        self.state.lock().unwrap().sync.freeze();
        self.send_frame_with(
            move |out| {
                out.push(protocol::Element::EndOfMatch);
            },
            None,
        )
        .await
    }

    /// The link came back after a reconnect: the clock sync drops what the
    /// outage's backlog would pollute (see [`crate::timesync`]). Call before
    /// the rebuilt channel's frames are read.
    pub fn on_resume(&self) {
        let mut st = self.state.lock().unwrap();
        let own_next = st.out.newest_seq().map_or(0, |s| s.saturating_add(1));
        st.sync.on_resume(own_next);
    }

    /// Our newest settled-state hash, for the peer's desync check: every
    /// datagram from now on carries it, until the next call.
    pub fn set_state_hash(&self, tick: u32, hash: u64) {
        self.state.lock().unwrap().state_hash = Some(protocol::StateHash { tick, hash });
    }

    /// The peer's settled-state hashes received since the last call,
    /// as (tick, hash), oldest first, each once.
    pub fn take_peer_state_hashes(&self) -> Vec<(u32, u64)> {
        self.state
            .lock()
            .unwrap()
            .peer_state_hashes
            .drain(..)
            .map(|sh| (sh.tick, sh.hash))
            .collect()
    }

    /// Whether the peer is alive but not ticking: its datagrams kept coming
    /// (the heartbeat's resends) for `quiet` past the last one that brought
    /// anything new. A peer that holds, or whose emulator stalls, looks
    /// like this; a run of lost datagrams does not (nothing comes at all,
    /// then the next one brings everything new at once), nor does an input's
    /// copy (half a tick after it). Latched until something new arrives, so
    /// heartbeats lost meanwhile don't lift it.
    pub fn peer_idle(&self, quiet: std::time::Duration) -> bool {
        let st = self.state.lock().unwrap();
        match (st.last_new, st.last_datagram) {
            (Some(new), Some(last)) => last.saturating_duration_since(new) >= quiet,
            _ => false,
        }
    }

    /// The clock sync's current estimates.
    pub fn sync(&self) -> crate::timesync::SyncReadout {
        self.state.lock().unwrap().sync.readout()
    }

    /// Our pair primed now (the first call wins).
    pub fn mark_primed(&self) {
        self.state.lock().unwrap().sync.mark_primed(std::time::Instant::now());
    }

    /// Our prime time on the link clock, for the `Primed` announcement.
    pub fn primed_at_us(&self) -> u64 {
        self.state.lock().unwrap().sync.primed_at_us(std::time::Instant::now())
    }

    /// The peer's prime time on its link clock, from its `Primed`.
    pub fn set_peer_primed_at(&self, at_us: u64) {
        self.state.lock().unwrap().sync.set_peer_primed_at(at_us);
    }

    /// The agreed start of tick 0 on our clock, once both prime times and
    /// enough clock samples are in (see [`crate::timesync`]). Never earlier
    /// than now, and at most about 1.2 s after it.
    pub fn agreed_start(&self) -> Option<std::time::Instant> {
        self.state.lock().unwrap().sync.agreed_start(std::time::Instant::now())
    }

    /// Re-send the current redundancy window without advancing the stream — the
    /// heartbeat's retransmit. Before the first input the window is empty, so this
    /// is just a bare ack. Lets recovery and the peer's acks keep flowing while
    /// the emulator is throttled/stalled. (Also keeps RTT samples coming: the
    /// peer keeps acking our resent window, and each returning ack dates a
    /// round-trip.)
    async fn resend_window(&self) -> std::io::Result<()> {
        let frame = self.state.lock().unwrap().frame();
        self.sink.lock().await.send(&frame.to_vec()).await
    }

    /// Retransmit heartbeat: keep the unacked window (and our ack) flowing at
    /// roughly the frame rate even when the emulator slows or stalls.
    ///
    /// Sends are otherwise emulator-driven, so throttling the local sim to brake
    /// a runaway lead would also throttle *recovery* — defeating the brake and
    /// risking a bail on otherwise-recoverable loss. This decouples the two: it
    /// resends only on intervals where the emulator sent nothing, so it adds no
    /// traffic during normal play but fills the gaps during a stall. Runs until
    /// `cancel` fires (match teardown) — a transport error is non-terminal so it
    /// survives a mid-match reconnect.
    async fn run_heartbeat(self, cancel: tokio_util::sync::CancellationToken) {
        let mut interval = crate::platform::Ticker::immediate(self.heartbeat);
        let mut last_seen = self.data_sends.load(std::sync::atomic::Ordering::Relaxed);
        loop {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return,
                _ = interval.tick() => {}
            }
            let now = self.data_sends.load(std::sync::atomic::Ordering::Relaxed);
            if now != last_seen {
                // The emulator sent a frame this interval; nothing to fill in.
                last_seen = now;
                continue;
            }
            if let Err(e) = self.resend_window().await {
                // Not terminal: mid-reconnect the `sink` is a dropped channel,
                // and the coordinator swaps a live one back under us. Keep
                // ticking — the unacked window persists in the out-stream across
                // the swap, so the next resend bridges the whole gap. Only
                // `cancel` (teardown) stops this loop.
                log::debug!("pvp heartbeat resend failed (continuing): {e}");
            }
        }
    }

    /// Apply an incoming frame: feed its cumulative ack to the out-stream and its
    /// entries to the in-stream. Returns the newly-contiguous elements (seq
    /// order), the freshest frame-advantage, and an RTT sample when the ack
    /// confirmed one of our timestamped seqs. `Err` => the peer's inputs
    /// overran the rollback horizon and the match must tear down. `arrived` is when the
    /// datagram came off the channel.
    fn recv(&self, frame: &protocol::Frame, arrived: std::time::Instant) -> Result<Delivery, InputOverrun> {
        let mut st = self.state.lock().unwrap();
        // The peer's state hash, off every datagram (any order, repeats):
        // each tick once, and only ever forward.
        if let Some(sh) = frame.meta.state_hash {
            if st.peer_state_hash_tick.is_none_or(|t| sh.tick > t) {
                st.peer_state_hash_tick = Some(sh.tick);
                st.peer_state_hashes.push_back(sh);
                while st.peer_state_hashes.len() > MAX_PEER_STATE_HASHES {
                    st.peer_state_hashes.pop_front();
                }
            }
        }
        // Per datagram, before `accept` keeps only the newest-by-seq meta.
        let has_marker = frame.entries.contains(&protocol::Element::EndOfMatch);
        st.sync
            .on_receive(&frame.meta, frame.base, frame.entries.len(), has_marker, arrived);
        // The ack is the out-stream's concern (it acks what we sent); the
        // in-stream reassembly below only consumes the data entries. Every frame
        // carries one in its header, so applying it is unconditional.
        let was_stalled = st.ack_stalled(arrived);
        st.out.apply_ack(frame.ack());
        // The ack confirms every seq below the peer's frontier. Retire the
        // confirmed first-send timestamps; the newest one just retired dates
        // the round-trip (now − when we first sent that seq).
        let frontier = st.out.peer_ack_base();

        let mut confirmed_at = None;
        while st.sent_times.front().is_some_and(|&(seq, _)| seq < frontier) {
            confirmed_at = st.sent_times.pop_front().map(|(_, t)| t);
        }
        if was_stalled && !st.ack_stalled(arrived) {
            st.ack_resumed_at = Some(arrived);
        }
        let delivered = st.accept(frame)?;
        st.last_datagram = Some(arrived);
        if !delivered.entries.is_empty() {
            st.last_new = Some(arrived);
        }
        // The ping: once the clock sync has the true round trip, each new
        // per-seq sum (one per tick), raw; before that the NTP median, else
        // (before either exists) a returning ack that confirmed one of our
        // seqs, which includes the peer's wait for its next tick.
        let fresh = st.sync.take_fresh_rtt();
        let rtt = if st.sync.has_true_rtt() {
            fresh.map(|us| std::time::Duration::from_micros(us.max(0) as u64))
        } else {
            st.sync
                .ntp_rtt_us()
                .map(|us| std::time::Duration::from_micros(us.max(0.0) as u64))
                .or_else(|| confirmed_at.map(|t| std::time::Instant::now().saturating_duration_since(t)))
        };
        Ok(Delivery {
            elements: delivered.entries,
            meta: delivered.meta,
            rtt,
        })
    }
}

/// Send adapter — pushes each per-frame [`Input`] through a bounded pump
/// ([`SEND_PUMP_DEPTH`]) that ships it as a [`protocol`] frame over the
/// unreliable in-match channel. The pump keeps the emulator thread off the
/// shared sink mutex (also taken by the heartbeat's window resends) and off the
/// await, and preserves input ordering into the out-stream's seq space.
pub struct PvpSender {
    tx: tokio::sync::mpsc::Sender<Input>,
}

impl PvpSender {
    pub fn new(im: InMatchTx) -> Self {
        // The retransmit heartbeat is the in-match channel's own concern
        // (started by `InMatchTx::new`), so the pump just forwards inputs.
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Input>(SEND_PUMP_DEPTH);
        crate::platform::spawn(async move {
            while let Some(input) = rx.recv().await {
                if let Err(e) = im.send_input(input).await {
                    // Non-terminal: the element was pushed into the out-stream's
                    // window *before* the send await (see `send_frame_with`), so a
                    // failed send loses nothing — the heartbeat/next frame
                    // retransmits it once the reconnect coordinator swaps a live
                    // channel back in. Keep pumping; the task ends when `rx`
                    // closes (the `PvpSender`/`Match` dropped at teardown).
                    log::debug!("pvp send pump (continuing): {e}");
                }
            }
        });
        Self { tx }
    }

    pub fn send(&mut self, input: &Input) -> std::io::Result<()> {
        // blocking_send, not try_send: the pump channel feeds the reliable
        // out-stream window, so dropping here would lose an input *before* it
        // becomes retransmittable — a permanent hole in the ordered input
        // stream, i.e. desync. Blocking applies the same backpressure the old
        // `send().await` did (the emulator thread waited on channel space via
        // block_on then too), and is safe only because the emulator thread no
        // longer has a tokio runtime entered.
        self.tx
            .blocking_send(input.clone())
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "pvp send pump terminated"))
    }
}

/// Receive adapter — reads [`protocol`] frames off the unreliable in-match
/// channel, feeds them through the shared [`InMatchTx`]
/// reassembly, and yields the resulting [`Input`]s in strict seq order. The ack
/// piggybacked on each frame drives both loss recovery and the latency readout:
/// when it confirms one of our timestamped seqs, the round-trip is marked as a
/// latency sample (there's no separate ping/pong probe). An in-band
/// `EndOfMatch` marker raises `remote_ended`. One frame can deliver several
/// elements, so surplus inputs buffer in `pending` and drain before the next
/// read.
pub struct PvpReceiver {
    receiver: Receiver,
    im: InMatchTx,
    /// `None` once the remote drops — the session swaps the counter out so the
    /// UI can tell "no live link" from "0 ms ping on LAN". While the link is up
    /// it's `Some` and latency samples land here.
    latency_counter: std::sync::Arc<std::sync::Mutex<Option<LatencyCounter>>>,
    /// Flipped `true` the first time an in-band `EndOfMatch` marker is
    /// delivered. `PvpSession::is_ended` reads this to know the remote reached
    /// its match_end_ret hook and the connection is safe to tear down.
    remote_ended: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Session wake, signalled after `remote_ended` flips so `is_ended`
    /// is re-checked without waiting on the next vblank.
    wake: std::sync::Arc<tokio::sync::Notify>,
    /// Inputs made contiguous by the last frame but not yet yielded.
    pending: std::collections::VecDeque<Input>,
}

impl PvpReceiver {
    pub fn new(
        receiver: Receiver,
        im: InMatchTx,
        latency_counter: std::sync::Arc<std::sync::Mutex<Option<LatencyCounter>>>,
        remote_ended: std::sync::Arc<std::sync::atomic::AtomicBool>,
        wake: std::sync::Arc<tokio::sync::Notify>,
    ) -> Self {
        Self {
            receiver,
            im,
            latency_counter,
            remote_ended,
            wake,
            pending: std::collections::VecDeque::new(),
        }
    }

    pub async fn receive(&mut self) -> std::io::Result<Input> {
        loop {
            if let Some(input) = self.pending.pop_front() {
                return Ok(input);
            }
            let msg = self.receiver.recv().await?;
            let arrived = std::time::Instant::now();
            let frame = protocol::Frame::decode(&mut &msg[..])?;
            let delivery = self
                .im
                .recv(&frame, arrived)
                .map_err(std::io::Error::other)?;
            if let Some(rtt) = delivery.rtt {
                if let Some(c) = self.latency_counter.lock().unwrap().as_mut() {
                    c.mark(rtt);
                }
            }
            for element in delivery.elements {
                match element {
                    protocol::Element::Input { joyflags, touch } => {
                        self.pending.push_back(Input {
                            joyflags,
                            touch,
                            tick_advantage: delivery.meta.tick_advantage,
                            tick_deadline: None,
                            tick_started: None,
                        });
                    }
                    protocol::Element::EndOfMatch => {
                        self.remote_ended.store(true, std::sync::atomic::Ordering::Release);
                        self.wake.notify_one();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sink that keeps every datagram.
    struct Capture(std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>);

    #[async_trait::async_trait]
    impl PacketSink for Capture {
        async fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.0.lock().unwrap().push(bytes.to_vec());
            Ok(())
        }
    }

    fn channel() -> (InMatchTx, std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>) {
        let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let tx = InMatchTx::new(
            Sender::new(Box::new(Capture(sent.clone()))),
            std::time::Duration::from_secs(3600),
            tokio_util::sync::CancellationToken::new(),
        );
        (tx, sent)
    }

    fn input() -> Input {
        Input {
            joyflags: 1,
            touch: None,
            tick_advantage: 0,
            tick_deadline: None,
            tick_started: None,
        }
    }

    /// The desync check's hash rides every datagram until replaced, and
    /// the receiver hands each tick over once, newest-forward, whatever
    /// the datagrams' order and repeats.
    #[tokio::test]
    async fn state_hashes_cross_once_each() {
        let _lock = crate::netsim::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (a, sent) = channel();
        let (b, _) = channel();
        let last = || {
            let bytes = sent.lock().unwrap().last().cloned().unwrap();
            protocol::Frame::decode(&mut &bytes[..]).unwrap()
        };
        let now = std::time::Instant::now();

        a.send_input(input()).await.unwrap();
        let before = last();
        assert_eq!(before.meta.state_hash, None);
        b.recv(&before, now).unwrap();
        assert!(b.take_peer_state_hashes().is_empty());

        a.set_state_hash(60, 0xabc);
        a.send_input(input()).await.unwrap();
        let first = last();
        a.resend_window().await.unwrap();
        let repeat = last();
        assert_eq!(repeat.meta.state_hash, first.meta.state_hash, "repeated until replaced");
        b.recv(&first, now).unwrap();
        b.recv(&repeat, now).unwrap();
        assert_eq!(b.take_peer_state_hashes(), vec![(60, 0xabc)]);

        a.set_state_hash(120, 0xdef);
        a.send_input(input()).await.unwrap();
        let second = last();
        b.recv(&second, now).unwrap();
        // A datagram from before, arriving late, takes nothing back.
        let _ = b.recv(&first, now);
        assert_eq!(b.take_peer_state_hashes(), vec![(120, 0xdef)]);
        assert!(b.take_peer_state_hashes().is_empty());
    }

    const INPUT: protocol::Element = protocol::Element::Input {
        joyflags: 0,
        touch: None,
    };

    fn state() -> InMatchState {
        InMatchState {
            out: OutStream::new(protocol::HORIZON),
            inn: InStream::new(protocol::HORIZON),
            sent_times: Default::default(),
            sync: crate::timesync::TimeSync::new(std::time::Instant::now()),
            state_hash: None,
            peer_state_hashes: Default::default(),
            peer_state_hash_tick: None,
            ack_resumed_at: None,
            last_datagram: None,
            last_new: None,
        }
    }

    /// The peer's `seq`th input, alone in its frame.
    fn peer_input(seq: u32) -> protocol::Frame {
        protocol::data_frame(seq, 0, protocol::Meta::default(), vec![INPUT])
    }

    #[test]
    fn a_peer_may_run_a_horizon_ahead_and_no_further() {
        let mut st = state();
        for seq in 0..protocol::HORIZON {
            assert_eq!(st.accept(&peer_input(seq)).unwrap().entries.len(), 1);
        }
        assert_eq!(st.accept(&peer_input(protocol::HORIZON)), Err(InputOverrun));
    }

    #[test]
    fn a_peer_that_keeps_pace_is_never_refused() {
        let mut st = state();
        let lead = RECONNECT_QUEUE_LENGTH as u32;
        for seq in 0..lead {
            st.accept(&peer_input(seq)).unwrap();
        }
        for seq in lead..lead + 40_000 {
            st.out.push(INPUT);
            st.accept(&peer_input(seq)).unwrap();
        }
    }

    #[test]
    fn a_gap_past_the_horizon_is_an_overrun() {
        assert_eq!(state().accept(&peer_input(protocol::HORIZON)), Err(InputOverrun));
    }

    #[test]
    fn an_overrun_is_told_from_a_lost_link() {
        assert!(InputOverrun::is(&std::io::Error::other(InputOverrun)));
        assert!(!InputOverrun::is(&std::io::ErrorKind::UnexpectedEof.into()));
        assert!(!InputOverrun::is(&std::io::Error::other("closed")));
    }
}
