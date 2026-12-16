//! End-to-end check of the netplay clock sync: two whole PvP sessions in
//! one process, over an in-process network with per-direction latency,
//! jitter and loss.
//!
//! Everything from `PvpSession::new` down is the real code: the link
//! (`Link::bring_up`, the Primed latch and announcer, the heartbeat), the
//! in-match channel with its clock sync, the receive pump and supervisor,
//! `PvpBoot`/`PvpDriver` with the ready gate, the agreed start, the
//! Throttler and the PhaseGovernor, and a real rollback `Match`. Fake are
//! the game (a backend whose "console" is a hash of the inputs, priming
//! at a chosen instant), the transport (no WebRTC: datagrams go through
//! [`Wire`]), and the host's drive loop, a copy of
//! `sango/src/session/runtime.rs` `spawn_drive_thread` + `Pacer` (that
//! crate is the GUI app) with one addition: a clock rate factor on the
//! pacer's period, which stands in for one PC's clock running fast.
//!
//! Both peers share the process clock, so the wall-clock offset between
//! their ticks is measured directly. Each peer's link clock still counts
//! from its own epoch (the sessions are made apart), so the clock offset
//! the stamps measure is not zero.
//!
//! Real time, about three minutes in all (judged: the first seven
//! scenarios; the last two are reported only):
//!
//!     cargo test --release -p sango-session --test clock_sync_e2e -- --ignored --nocapture
//!
//! `CLOCK_SYNC_E2E=name,name` runs only those scenarios.
//!
//! The `reconnect` scenarios drop the network mid-match and run the real
//! reconnect: the supervisor's trip (the channel's close, or the stalled
//! input queue), `Link::reconnect` with its teardown, rebuild and hot-swap
//! (`swap_sink`, `TimeSync::on_resume`), the primed re-announce and the
//! drain grace. Only the rebuild's transport is the test's: sango-net's
//! `test-transport` feature lets the link rebuild through fresh [`Wire`]
//! pipes (`ReconnectRecipe::Test`), both peers meeting once the outage
//! ends. Each side records its replay (the rows the engine confirmed) in
//! memory, and the two recordings are compared row by row.
//!
//! `outage1500` drops every data datagram for 1.5 s mid-match (the
//! control channel only delays, as a reliable channel does), shorter than
//! the stall trip: each driver must hold at the guess-ahead cap (the
//! peer's inputs [`sango_session::pvp::LATE_HOLD_TICKS`] later than
//! normal) instead of guessing on, and the match must go on from where it
//! was with no reconnect. `bursts200` drops B's data datagrams (and their
//! copies) for 200 ms every 1.5 s, shorter than that: neither side may
//! hold a single tick, and the match must run at full rate. `bursts400`
//! drops them for 400 ms: A must hold, without a reconnect. `desync`
//! makes one seat's fake console stray at tick 290 (its state hash, not
//! its inputs): both sides must report the in-match desync check's
//! mismatch at the 300th tick, once, and play on. Every other scenario
//! must report no desync.
//!
//! The fake console costs nothing, except in the scenarios that give it
//! a cost per tick, snapshot and restore (busy waits about what a DS pair
//! costs), where a rollback takes long enough for the peer's next input
//! to land while it runs.

#![cfg(not(target_arch = "wasm32"))]

use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sango_match::HostInput;
use sango_session::Drive as _;

// ---------------------------------------------------------------------------
// The fake game: a "console" that hashes its inputs, primed at a set time.

/// The touch the drive loop puts on every local input, so the fake
/// console can tell `Match::prepare` (one per tick the driver runs) from a
/// remote input (the wire narrows touches to a byte). Stripped on the way
/// in, like any touch.
const LOCAL_MARK: Option<(u16, u16)> = Some((1000, 1000));

#[derive(Default)]
struct PeerStats {
    /// Local inputs prepared: the ticks the driver has run.
    prepared: AtomicU32,
    /// Ticks simulated at least once (the newest tick number).
    forward: AtomicU32,
    /// Every simulated tick, re-simulations included.
    sims: AtomicU64,
    /// Rollbacks (restores).
    restores: AtomicU64,
    /// The most ticks one restore went back.
    deepest_rollback: AtomicU32,
}

/// The fake console's cost, µs: per tick, per snapshot, per restore.
/// Set per scenario ([`Scenario::sim_cost_us`]).
static SIM_COST_US: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// Busy-wait `SIM_COST_US[kind]`, as a console would compute.
fn sim_cost(kind: usize) {
    let us = SIM_COST_US[kind].load(Ordering::Relaxed);
    if us > 0 {
        let until = Instant::now() + Duration::from_micros(us);
        while Instant::now() < until {
            std::hint::spin_loop();
        }
    }
}

struct FakeLink {
    tick: u32,
    hash: u64,
    stats: Arc<PeerStats>,
    /// The player index this console belongs to.
    seat: usize,
}

/// The `desync` scenario: the seat whose console strays, and the tick at
/// which it does (`u32::MAX`: none).
static DESYNC_SEAT: AtomicU32 = AtomicU32::new(0);
static DESYNC_AT: AtomicU32 = AtomicU32::new(u32::MAX);

/// `outage1500`: data datagrams sent in this window are lost, control
/// ones are held to its end (a reliable channel resends).
static DROP_WINDOW: Mutex<Option<(Instant, Instant)>> = Mutex::new(None);

/// `bursts200`/`bursts400`: B's data datagrams are lost for a while at a
/// steady interval, between two instants (from, to, every, for).
static BURSTS: Mutex<Option<(Instant, Instant, Duration, Duration)>> = Mutex::new(None);

struct FakeSide;

impl sango_match::link::Side for FakeSide {
    fn frame(&mut self) -> Option<Vec<u8>> {
        None
    }
    fn audio_sample_rate(&mut self) -> num_rational::Ratio<u32> {
        num_rational::Ratio::new(32768, 1)
    }
    fn drain_audio(&mut self, _out: &mut [i16]) -> usize {
        0
    }
}

impl sango_match::Link for FakeLink {
    fn sanitize(&self, input: HostInput) -> HostInput {
        if input.touch == LOCAL_MARK {
            self.stats.prepared.fetch_add(1, Ordering::Release);
        }
        HostInput {
            keys: input.keys & sango_match::keys::MASK,
            touch: None,
        }
    }
    fn tick(&mut self, inputs: [HostInput; 2]) {
        sim_cost(0);
        self.tick += 1;
        self.hash = self.hash.wrapping_mul(1_000_003) ^ ((inputs[0].keys as u64) << 16) ^ inputs[1].keys as u64;
        if self.tick == DESYNC_AT.load(Ordering::Relaxed) && self.seat as u32 == DESYNC_SEAT.load(Ordering::Relaxed) {
            // A simulation that strays without any input saying so.
            self.hash ^= 0x0bad_5eed;
        }
        self.stats.sims.fetch_add(1, Ordering::Relaxed);
        self.stats.forward.fetch_max(self.tick, Ordering::Release);
    }
    fn snapshot(
        &mut self,
        _recycled: Option<sango_match::link::Snapshot>,
    ) -> Result<sango_match::link::Snapshot, sango_match::Error> {
        sim_cost(1);
        Ok(Box::new((self.tick, self.hash)))
    }
    fn restore(&mut self, snapshot: &sango_match::link::Snapshot) -> Result<(), sango_match::Error> {
        sim_cost(2);
        let &(tick, hash) = snapshot.downcast_ref::<(u32, u64)>().unwrap();
        self.stats
            .deepest_rollback
            .fetch_max(self.tick.saturating_sub(tick), Ordering::Relaxed);
        self.tick = tick;
        self.hash = hash;
        self.stats.restores.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn side(&mut self, _player: usize) -> Box<dyn sango_match::link::Side + '_> {
        Box::new(FakeSide)
    }
    fn state_hash(&mut self) -> Option<u64> {
        Some(self.hash ^ self.tick as u64)
    }
}

/// Per player index: when its boot finishes priming, and its stats.
struct Seats {
    prime_at: [Option<Instant>; 2],
    stats: [Option<Arc<PeerStats>>; 2],
}

static SEATS: Mutex<Seats> = Mutex::new(Seats {
    prime_at: [None, None],
    stats: [None, None],
});

struct FakeBackend;

impl sango_match::Backend for FakeBackend {
    fn sim_version(&self) -> u32 {
        1
    }
    fn screen_layout(&self, _mode: sango_match::SessionMode) -> sango_match::ScreenLayout {
        sango_match::ScreenLayout::single(1, 1)
    }
    fn keys_mask(&self) -> u32 {
        sango_match::keys::MASK
    }
    fn tps(&self) -> num_rational::Ratio<u32> {
        // The DS rate Sango ticks at.
        num_rational::Ratio::new(16_756_991, 280_095)
    }
    fn start(&self, config: sango_match::StartConfig) -> Result<sango_match::Match, sango_match::Error> {
        let p = config.local_player;
        // "Priming": until this seat's set instant.
        let at = SEATS.lock().unwrap().prime_at[p].expect("prime time set");
        let now = Instant::now();
        if at > now {
            std::thread::sleep(at - now);
        }
        let stats = Arc::new(PeerStats::default());
        SEATS.lock().unwrap().stats[p] = Some(stats.clone());
        sango_match::Match::new(
            FakeLink {
                tick: 0,
                hash: 1,
                stats,
                seat: p,
            },
            p,
            config.present_delay,
            config.audio,
        )
    }
}

fn no_save(_: &[u8]) -> Result<sango_gamesupport::BoxedSave, sango_gamesupport::Error> {
    Err(sango_gamesupport::Error::Save("no saves in this test".into()))
}

static FAMILY: sango_gamesupport::Family = sango_gamesupport::Family {
    id: "e2e",
    games: &[],
    match_types: &[1],
    players_colored_by_seat: false,
    translations: &[],
};
static BACKEND: FakeBackend = FakeBackend;
static GAME: sango_gamesupport::Game = sango_gamesupport::Game {
    family: &FAMILY,
    variant: 0,
    rom_code: b"E2EX",
    revision: 0,
    crc32: 0,
    rom_size: 0,
    region: sango_gamesupport::Region::US,
    parse_save_fn: no_save,
    load_rom_assets_fn: None,
    pvp: &BACKEND,
    save_templates: None,
    logo_image: None,
};

// ---------------------------------------------------------------------------
// The network: datagrams held until their delivery instant.

/// xorshift, deterministic per pipe.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    /// One-sided exponential, mean `mean`.
    fn exp(&mut self, mean: f64) -> f64 {
        if mean <= 0.0 {
            0.0
        } else {
            -mean * (1.0 - self.next()).ln()
        }
    }
}

struct Item {
    at: Instant,
    seq: u64,
    bytes: Vec<u8>,
    to: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
}

impl PartialEq for Item {
    fn eq(&self, o: &Self) -> bool {
        (self.at, self.seq) == (o.at, o.seq)
    }
}
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    // Earliest first out of the max-heap.
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (o.at, o.seq).cmp(&(self.at, self.seq))
    }
}

#[derive(Default)]
struct WireState {
    heap: BinaryHeap<Item>,
    seq: u64,
}

/// One thread delivering every pipe's datagrams at their instants. It
/// spins the last 1.5 ms before a delivery, so deliveries land within a
/// few µs of it (a timer wait on Windows can be a whole ms late).
struct Wire {
    state: Arc<Mutex<WireState>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Wire {
    fn new() -> Self {
        let state = Arc::new(Mutex::new(WireState::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let state = state.clone();
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("e2e-wire".into())
                .spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let now = Instant::now();
                        let mut due = Vec::new();
                        let next = {
                            let mut st = state.lock().unwrap();
                            while st.heap.peek().is_some_and(|i| i.at <= now) {
                                due.push(st.heap.pop().unwrap());
                            }
                            st.heap.peek().map(|i| i.at)
                        };
                        for item in due {
                            let _ = item.to.send(item.bytes);
                        }
                        match next.map(|at| at.saturating_duration_since(Instant::now())) {
                            Some(wait) if wait < Duration::from_micros(1500) => std::thread::yield_now(),
                            // New datagrams come at most one way latency
                            // out, so a short nap never oversleeps one.
                            _ => std::thread::sleep(Duration::from_micros(300)),
                        }
                    }
                })
                .unwrap()
        };
        Self {
            state,
            stop,
            thread: Some(thread),
        }
    }

    fn pipe(&self, cfg: PipeCfg, seed: u64) -> (PipeSink, PipeStream) {
        make_pipe(&self.state, cfg, seed)
    }
}

fn make_pipe(state: &Arc<Mutex<WireState>>, cfg: PipeCfg, seed: u64) -> (PipeSink, PipeStream) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let closed = cfg.kill.as_ref().map(|k| k.closed.clone());
    (
        PipeSink {
            cfg,
            rng: Mutex::new((Rng(seed | 1), None)),
            state: state.clone(),
            to: tx,
        },
        PipeStream { rx, closed },
    )
}

impl Drop for Wire {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// One generation of pipes' outage switch: `dead` drops everything sent,
/// `closed` ends the receive halves (the transport reports the channel
/// closed).
#[derive(Default)]
struct Kill {
    dead: AtomicBool,
    closed: tokio_util::sync::CancellationToken,
}

#[derive(Clone)]
struct PipeCfg {
    owd: Duration,
    jitter_mean: Duration,
    loss: f64,
    /// FIFO (the reliable control channel): never overtakes.
    ordered: bool,
    /// Every datagram sent before this is lost.
    blackout_until: Option<Instant>,
    /// The mid-match outage's switch (the first generation of pipes only).
    kill: Option<Arc<Kill>>,
    /// B is the sender ([`BURSTS`]).
    from_b: bool,
}

struct PipeSink {
    cfg: PipeCfg,
    /// The pipe's random stream, and its last delivery instant (ordered).
    rng: Mutex<(Rng, Option<Instant>)>,
    state: Arc<Mutex<WireState>>,
    to: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
}

#[async_trait::async_trait]
impl sango_net::PacketSink for PipeSink {
    async fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let now = Instant::now();
        let at = {
            let mut g = self.rng.lock().unwrap();
            let (rng, last) = &mut *g;
            if self.cfg.loss > 0.0 && rng.next() < self.cfg.loss {
                return Ok(());
            }
            if self.cfg.blackout_until.is_some_and(|until| now < until) {
                return Ok(());
            }
            if self.cfg.kill.as_ref().is_some_and(|k| k.dead.load(Ordering::Relaxed)) {
                return Ok(());
            }
            if !self.cfg.ordered && self.cfg.from_b {
                let burst = (*BURSTS.lock().unwrap()).is_some_and(|(from, to, every, len)| {
                    now >= from && now < to && (now - from).as_nanos() % every.as_nanos() < len.as_nanos()
                });
                if burst {
                    return Ok(());
                }
            }
            let window = (*DROP_WINDOW.lock().unwrap()).filter(|&(from, to)| now >= from && now < to);
            if window.is_some() && !self.cfg.ordered {
                return Ok(());
            }
            let jitter = rng.exp(self.cfg.jitter_mean.as_secs_f64());
            let mut at = now + self.cfg.owd + Duration::from_secs_f64(jitter);
            if let Some((_, to)) = window {
                at = at.max(to + self.cfg.owd);
            }
            if self.cfg.ordered {
                if let Some(l) = *last {
                    at = at.max(l);
                }
                *last = Some(at);
            }
            at
        };
        let mut st = self.state.lock().unwrap();
        st.seq += 1;
        let seq = st.seq;
        st.heap.push(Item {
            at,
            seq,
            bytes: bytes.to_vec(),
            to: self.to.clone(),
        });
        Ok(())
    }
}

struct PipeStream {
    rx: tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>,
    /// Cancelled: the channel reports closed (EOF).
    closed: Option<tokio_util::sync::CancellationToken>,
}

#[async_trait::async_trait]
impl sango_net::PacketStream for PipeStream {
    async fn recv(&mut self) -> std::io::Result<Vec<u8>> {
        let eof = || std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
        match &self.closed {
            Some(closed) => tokio::select! {
                _ = closed.cancelled() => Err(eof()),
                m = self.rx.recv() => m.ok_or_else(eof),
            },
            None => self.rx.recv().await.ok_or_else(eof),
        }
    }
}

// ---------------------------------------------------------------------------
// The reconnect's transport: fresh pipes on the same wire, once both peers
// have come to rebuild and the outage is over.

struct Rebuilder {
    state: Arc<Mutex<WireState>>,
    /// The scenario's two directions (A->B, B->A), each as (control, data).
    dirs: [(PipeCfg, PipeCfg); 2],
    seed: u64,
    /// The network is back from here on.
    back_at: Mutex<Option<Instant>>,
    /// A peer waiting for the other: where its channels go.
    waiting: Mutex<[Option<tokio::sync::oneshot::Sender<sango_net::channel::Channels>>; 2]>,
    /// Rebuilds handed out, per side.
    rebuilt: [AtomicU32; 2],
    /// The first peer back learns of the rebuild this much after the
    /// second (on top of the one-way latency), ms: the two resume apart.
    skew_ms: f64,
}

impl Rebuilder {
    fn channels(
        is_offerer: bool,
        ctrl: (PipeSink, PipeStream),
        data: (PipeSink, PipeStream),
    ) -> sango_net::channel::Channels {
        let (peer_conn, _events) = datachannel_wrapper::PeerConnection::new(datachannel_wrapper::RtcConfig {
            disable_auto_negotiation: true,
            ..Default::default()
        })
        .expect("peer connection");
        sango_net::channel::Channels {
            control: (
                sango_net::Sender::new(Box::new(ctrl.0)),
                sango_net::Receiver::new(Box::new(ctrl.1)),
            ),
            in_match: (
                sango_net::data::Sender::new(Box::new(data.0)),
                sango_net::data::Receiver::new(Box::new(data.1)),
            ),
            peer_conn,
            is_offerer,
            local_dtls_fingerprint: Vec::new(),
            peer_dtls_fingerprint: Vec::new(),
        }
    }

    /// Fresh pipes both ways: side 0's channels and side 1's.
    fn fresh(&self) -> [sango_net::channel::Channels; 2] {
        let n = self.rebuilt.iter().map(|r| r.load(Ordering::Relaxed) as u64).sum::<u64>() + 1;
        let seed = self.seed ^ (n << 32);
        let (c01, c01_rx) = make_pipe(&self.state, self.dirs[0].0.clone(), seed ^ 11);
        let (c10, c10_rx) = make_pipe(&self.state, self.dirs[1].0.clone(), seed ^ 12);
        let (d01, d01_rx) = make_pipe(&self.state, self.dirs[0].1.clone(), seed ^ 13);
        let (d10, d10_rx) = make_pipe(&self.state, self.dirs[1].1.clone(), seed ^ 14);
        [
            Self::channels(true, (c01, c10_rx), (d01, d10_rx)),
            Self::channels(false, (c10, c01_rx), (d10, d01_rx)),
        ]
    }

    async fn rebuild(self: Arc<Self>, side: usize) -> Result<sango_net::channel::Channels, String> {
        let back_at = *self.back_at.lock().unwrap();
        if let Some(at) = back_at {
            let now = Instant::now();
            if at > now {
                tokio::time::sleep(at - now).await;
            }
        }
        let rx = {
            let mut waiting = self.waiting.lock().unwrap();
            if let Some(tx) = waiting[1 - side].take().filter(|tx| !tx.is_closed()) {
                let [a, b] = self.fresh();
                let (mine, theirs) = if side == 0 { (a, b) } else { (b, a) };
                self.rebuilt[side].fetch_add(1, Ordering::Relaxed);
                self.rebuilt[1 - side].fetch_add(1, Ordering::Relaxed);
                // The waiting peer hears of it a one-way trip (and the
                // skew) later.
                let delay = self.dirs[side].0.owd + ms(self.skew_ms);
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    let _ = tx.send(theirs);
                });
                return Ok(mine);
            }
            let (tx, rx) = tokio::sync::oneshot::channel();
            waiting[side] = Some(tx);
            rx
        };
        rx.await.map_err(|_| "the peer's attempt went away".to_string())
    }

    fn recipe(self: &Arc<Self>, side: usize) -> sango_net::link::ReconnectRecipe {
        let me = self.clone();
        sango_net::link::ReconnectRecipe::Test(sango_net::link::TestRebuild(Arc::new(move || {
            Box::pin(me.clone().rebuild(side))
        })))
    }
}

// ---------------------------------------------------------------------------
// Each side's recording, in memory: the rows its engine confirmed.

#[derive(Clone, Default)]
struct MemFile(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for MemFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct MemStore(MemFile);

impl sango_session::pvp::ReplayStore for MemStore {
    fn create(&self, name: &str) -> std::io::Result<sango_session::pvp::Recording> {
        Ok(sango_session::pvp::Recording {
            sink: Box::new(self.0.clone()),
            key: name.into(),
        })
    }
}

/// Panics anywhere in the process (drive threads, the runtime's tasks).
static PANICS: AtomicU32 = AtomicU32::new(0);

// ---------------------------------------------------------------------------
// The host's drive loop: sango/src/session/runtime.rs, copied.

/// `Pacer` from sango/src/session/runtime.rs, verbatim but for
/// `clock_scale`: this PC's clock runs `1 / clock_scale` times true time,
/// so its periods last `clock_scale` true periods.
struct Pacer {
    next_tick: Instant,
    start_applied: Option<Instant>,
    clock_scale: f64,
}

impl Pacer {
    const RESYNC_AFTER: Duration = Duration::from_millis(250);
    const START_SLICE: Duration = Duration::from_millis(50);

    fn new(clock_scale: f64) -> Self {
        Self {
            next_tick: Instant::now(),
            start_applied: None,
            clock_scale,
        }
    }

    fn wait_paced(&mut self, fps: f32, pace: sango_session::Pace) {
        if let Some(at) = pace.start_at.filter(|&at| self.start_applied != Some(at)) {
            let now = Instant::now();
            if at > now + Self::START_SLICE {
                std::thread::sleep(Self::START_SLICE);
                return;
            }
            self.start_applied = Some(at);
            self.next_tick = at;
            if at > now {
                std::thread::sleep(at - now);
            }
            return;
        }
        self.next_tick += pace.period(fps).mul_f64(self.clock_scale);
        let now = Instant::now();
        if self.next_tick > now {
            std::thread::sleep(self.next_tick - now);
        } else if now - self.next_tick > Self::RESYNC_AFTER {
            self.next_tick = now;
        }
    }

    fn deadline(&self) -> Instant {
        self.next_tick
    }
}

/// Set per scenario ([`Scenario::double_changes`]).
static DOUBLE_CHANGES: AtomicBool = AtomicBool::new(false);

/// Piecewise-constant keys: player `p` changes keys every 7-29 ticks
/// (with [`DOUBLE_CHANGES`], twice in a row: the first tick of each new
/// segment holds keys of its own).
fn script_keys(p: usize, tick: u32) -> u32 {
    let mut seg = 0u64;
    let mut at = 0u64;
    let mut start = 0u64;
    let mut h = 0x9e37_79b9_7f4a_7c15u64 ^ (p as u64 * 0x123_4567);
    while at <= tick as u64 {
        h ^= h << 13;
        h ^= h >> 7;
        h ^= h << 17;
        start = at;
        at += 7 + h % 23;
        seg += 1;
    }
    if DOUBLE_CHANGES.load(Ordering::Relaxed) && seg > 1 && tick as u64 == start {
        return ((seg as u32).wrapping_mul(2_654_435_761) ^ 0x2aa ^ p as u32) & 0x3ff;
    }
    ((seg as u32).wrapping_mul(2_654_435_761) ^ p as u32) & 0x3ff
}

/// What one drive thread saw.
#[derive(Default)]
struct DriveRecord {
    /// Per tick, in order: (pacer deadline, when `tick` was entered).
    ticks: Vec<(Instant, Instant)>,
    /// (when, period factor) after every tick that ran the match.
    trims: Vec<(Instant, f64)>,
    /// Ticks where the throttler's fps target was off nominal, and the
    /// sum and largest of its shave (fps).
    throttled: u32,
    shave_sum: f64,
    shave_max: f64,
    /// Driver iterations that advanced more than one new tick.
    multi_advance: u32,
    /// `tick` returned false before we stopped it.
    ended_early: bool,
}

fn spawn_drive(
    name: &str,
    mut driver: sango_session::pvp::PvpBoot,
    player: usize,
    clock_scale: f64,
    stop: Arc<AtomicBool>,
    rt: tokio::runtime::Handle,
) -> std::thread::JoinHandle<DriveRecord> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let _guard = rt.enter();
            let mut rec = DriveRecord::default();
            let mut pacer = Pacer::new(clock_scale);
            let mut stats: Option<Arc<PeerStats>> = None;
            let mut seen = 0u32;
            let nominal = driver.fps_target();
            while !stop.load(Ordering::Relaxed) {
                driver.set_input(HostInput {
                    keys: script_keys(player, seen),
                    touch: LOCAL_MARK,
                });
                let deadline = pacer.deadline();
                driver.set_tick_deadline(deadline);
                let entered = Instant::now();
                if !driver.tick() {
                    rec.ended_early = true;
                    break;
                }
                if stats.is_none() {
                    stats = SEATS.lock().unwrap().stats[player].clone();
                }
                let prepared = stats.as_ref().map_or(0, |s| s.prepared.load(Ordering::Acquire));
                if prepared > seen {
                    if prepared > seen + 1 {
                        rec.multi_advance += 1;
                    }
                    for _ in seen..prepared {
                        rec.ticks.push((deadline, entered));
                    }
                    seen = prepared;
                    let pace = driver.pace();
                    rec.trims.push((entered, pace.period_scale));
                    let shave = (nominal - driver.fps_target()) as f64;
                    if shave.abs() > 1e-6 {
                        rec.throttled += 1;
                        rec.shave_sum += shave;
                        rec.shave_max = rec.shave_max.max(shave);
                    }
                }
                pacer.wait_paced(driver.fps_target(), driver.pace());
            }
            driver.finish();
            rec
        })
        .unwrap()
}

// ---------------------------------------------------------------------------
// Log capture: the driver's start decision, and anything that warns.

struct Capture(Mutex<Vec<(String, log::Level, String)>>);

impl log::Log for Capture {
    fn enabled(&self, m: &log::Metadata) -> bool {
        // The driver's debug lines too: every hold, however short.
        (m.level() <= log::Level::Info
            && (m.target().starts_with("sango_session") || m.target().starts_with("sango_net")))
            || (m.level() <= log::Level::Debug && m.target() == "sango_session::pvp::driver")
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            let msg = r.args().to_string();
            if msg.starts_with("pvp link dropped") || msg.starts_with("pvp transparently reconnected") {
                LINK_EVENTS.lock().unwrap().push((Instant::now(), msg));
            }
            let thread = std::thread::current().name().unwrap_or("?").to_owned();
            self.0.lock().unwrap().push((thread, r.level(), r.args().to_string()));
        }
    }
    fn flush(&self) {}
}

static CAPTURE: Capture = Capture(Mutex::new(Vec::new()));

/// The supervisor's pause and resume lines, with their instants.
static LINK_EVENTS: Mutex<Vec<(Instant, String)>> = Mutex::new(Vec::new());

// ---------------------------------------------------------------------------
// Scenarios.

#[derive(Clone, Copy)]
struct Scenario {
    name: &'static str,
    /// One-way latency A->B and B->A, ms.
    owd_ms: [f64; 2],
    /// Mean of one-sided exponential jitter, each direction, ms.
    jitter_ms: f64,
    /// Data datagram loss, each direction.
    loss: f64,
    frame_delay: u32,
    /// When each peer finishes priming, ms after the drive threads start.
    prime_ms: [f64; 2],
    /// B's PC clock runs this much fast (its pacer periods are short).
    b_fast_ppm: f64,
    /// How long the match runs, s.
    secs: f64,
    /// Data datagrams are all lost for this long after the link comes up,
    /// ms: no clock samples, so the gate falls back to starting unagreed.
    data_blackout_ms: f64,
    /// Judged against the pass criteria; else reported only.
    judged: bool,
    /// The fake console's cost, µs: per tick, per snapshot, per restore
    /// (zero: free).
    sim_cost_us: [u64; 3],
    /// Keys change on two ticks in a row at every change.
    double_changes: bool,
    /// A mid-match network outage, and the reconnect it causes.
    outage: Option<Outage>,
}

#[derive(Clone, Copy)]
struct Outage {
    /// When it starts, s after tick 0 (A's).
    at_s: f64,
    /// How long nothing gets through, ms. The rebuilt link comes up at its
    /// end.
    len_ms: f64,
    /// The transport also reports its channels closed at the start (the
    /// supervisor trips at once); else they go quiet, and the stalled
    /// input queue trips it (about 3 s).
    close: bool,
    /// [`Rebuilder::skew_ms`].
    skew_ms: f64,
}

const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "lan",
        owd_ms: [0.5, 0.5],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 1,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    Scenario {
        name: "inet16_j2_l2",
        owd_ms: [16.0, 16.0],
        jitter_ms: 2.0,
        loss: 0.02,
        frame_delay: 2,
        prime_ms: [1507.0, 1500.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    Scenario {
        name: "far50",
        owd_ms: [50.0, 50.0],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 4,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    Scenario {
        name: "asym10_22",
        owd_ms: [10.0, 22.0],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    Scenario {
        name: "prime300",
        owd_ms: [16.0, 16.0],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 2,
        prime_ms: [1500.0, 1800.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    Scenario {
        name: "ppm100",
        owd_ms: [16.0, 16.0],
        jitter_ms: 0.5,
        loss: 0.0,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 100.0,
        secs: 40.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // Rollbacks: Frame Delay well under the one-way latency.
    Scenario {
        name: "far50_pd1",
        owd_ms: [50.0, 50.0],
        jitter_ms: 1.0,
        loss: 0.01,
        frame_delay: 1,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // The governor alone (the path a start without clock samples, or a
    // reconnect, takes): no data until well after both primed.
    Scenario {
        name: "unagreed",
        owd_ms: [16.0, 16.0],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 4000.0,
        judged: false,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // One-way latency past the start margin: the later primer's peer
    // learns of it after the agreed start, and starts at once.
    Scenario {
        name: "far250",
        owd_ms: [250.0, 250.0],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 10,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 20.0,
        data_blackout_ms: 0.0,
        judged: false,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // A rollback long enough for the peer's next input to land during
    // it: a DS pair's costs (undrawn tick 2.8 ms, snapshot 0.4, restore
    // 0.7), keys that change twice in a row, and a one-way latency that
    // puts each input about 1.9 ms into the tick (52 ms = 3 ticks + 1.9).
    Scenario {
        name: "mid_rollback",
        owd_ms: [52.0, 52.0],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 1,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 15.0,
        data_blackout_ms: 0.0,
        judged: false,
        sim_cost_us: [2800, 400, 700],
        double_changes: true,
        outage: None,
    },
    // A 2.5 s outage mid-match, the channels closing: the real reconnect
    // (Link::reconnect, swap_sink, TimeSync::on_resume) over fresh pipes.
    Scenario {
        name: "reconnect",
        owd_ms: [16.0, 16.0],
        jitter_ms: 1.0,
        loss: 0.01,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 20.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: Some(Outage {
            at_s: 6.0,
            len_ms: 2500.0,
            close: true,
            skew_ms: 0.0,
        }),
    },
    // The same with a DS pair's costs and an asymmetric route.
    Scenario {
        name: "reconnect_cost",
        owd_ms: [10.0, 22.0],
        jitter_ms: 1.0,
        loss: 0.01,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 20.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [2800, 400, 700],
        double_changes: true,
        outage: Some(Outage {
            at_s: 6.0,
            len_ms: 2000.0,
            close: true,
            skew_ms: 40.0,
        }),
    },
    // A quiet outage: nothing closes, the input queue climbs until the
    // stall watch trips (about 3 s), the rebuild waits out the rest.
    Scenario {
        name: "reconnect_stall",
        owd_ms: [16.0, 16.0],
        jitter_ms: 1.0,
        loss: 0.01,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 22.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: Some(Outage {
            at_s: 6.0,
            len_ms: 4500.0,
            close: false,
            skew_ms: 10.0,
        }),
    },
    // A 1.5 s data outage, under the stall trip: both hold at the
    // guess-ahead cap and play on, no reconnect ([`drop_window_of`]).
    Scenario {
        name: "outage1500",
        owd_ms: [16.0, 16.0],
        jitter_ms: 1.0,
        loss: 0.01,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 16.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // The netgraph's network conditions tester (`sango_net::netsim`) on a
    // LAN wire: delay, jitter, burst loss, duplicates and lag spikes the
    // whole match, a 1.5 s cut off and a 1 s freeze mid-match. Reported
    // only (both seats run in this process, so every datagram goes
    // through the simulation twice); it must play on to the end with the
    // recordings equal and no desync ([`net_sim_of`]).
    Scenario {
        name: "netsim",
        owd_ms: [0.5, 0.5],
        jitter_ms: 0.0,
        loss: 0.0,
        frame_delay: 4,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 18.0,
        data_blackout_ms: 0.0,
        judged: false,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // B's data datagrams lost for 200 ms every 1.5 s on an 80 ms link: a
    // loss burst, not an outage. Neither side may hold, and no game time
    // may be lost ([`bursts_of`]).
    Scenario {
        name: "bursts200",
        owd_ms: [80.0, 80.0],
        jitter_ms: 2.0,
        loss: 0.0,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 24.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // The same for 400 ms every 3 s: longer than the cap lets a peer's
    // inputs be late, so A holds, and plays on with no reconnect.
    Scenario {
        name: "bursts400",
        owd_ms: [80.0, 80.0],
        jitter_ms: 2.0,
        loss: 0.0,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 24.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
    // One console strays at tick 290: the desync check must say so
    // ([`desync_of`]).
    Scenario {
        name: "desync",
        owd_ms: [16.0, 16.0],
        jitter_ms: 1.0,
        loss: 0.01,
        frame_delay: 2,
        prime_ms: [1500.0, 1507.0],
        b_fast_ppm: 0.0,
        secs: 10.0,
        data_blackout_ms: 0.0,
        judged: true,
        sim_cost_us: [0; 3],
        double_changes: false,
        outage: None,
    },
];

/// The scenarios whose B loses its data datagrams in bursts: from when
/// (s after the later prime), for how long (s), every how often and for
/// how long each time (ms).
fn bursts_of(name: &str) -> Option<(f64, f64, f64, f64)> {
    match name {
        "bursts200" => Some((4.0, 12.0, 1500.0, 200.0)),
        "bursts400" => Some((4.0, 12.0, 3000.0, 400.0)),
        _ => None,
    }
}

/// The scenarios with a data outage too short to reconnect: when it
/// starts (s after the later prime) and how long it lasts (ms).
fn drop_window_of(name: &str) -> Option<(f64, f64)> {
    (name == "outage1500").then_some((6.0, 1500.0))
}

/// The scenario run under simulated network conditions: the conditions,
/// and when (s after the later prime) the one-off cut off and freeze start.
fn net_sim_of(name: &str) -> Option<(sango_net::netsim::Conditions, f64, f64)> {
    use sango_net::netsim::{Conditions, Direction};
    let dir = Direction {
        delay_ms: 20,
        jitter_ms: 10,
        loss_pct: 4,
        burst: 3,
        dup_pct: 5,
    };
    (name == "netsim").then_some((
        Conditions {
            outgoing: dir,
            incoming: dir,
            spike_every_s: 4,
            spike_ms: 250,
            slow_rollback_ms: 0,
        },
        6.0,
        11.0,
    ))
}

/// The scenarios with a stray console: which side's (0 A, 1 B) and the
/// tick it strays at, and the settled tick the check must name.
fn desync_of(name: &str) -> Option<(usize, u32, u32)> {
    (name == "desync").then_some((1, 290, 300))
}

/// Make the session B this long after A, so their link clocks differ.
const EPOCH_GAP: Duration = Duration::from_millis(123);
/// Statistics start this long after tick 0.
const SETTLE: Duration = Duration::from_secs(5);

fn ms(d: f64) -> Duration {
    Duration::from_secs_f64(d / 1000.0)
}

fn signed_ms(a: Instant, b: Instant) -> f64 {
    if a >= b {
        (a - b).as_secs_f64() * 1000.0
    } else {
        -((b - a).as_secs_f64() * 1000.0)
    }
}

fn pre_match(
    is_offerer: bool,
    ctrl_out: PipeSink,
    ctrl_in: PipeStream,
    data_out: PipeSink,
    data_in: PipeStream,
    recipe: Option<sango_net::link::ReconnectRecipe>,
) -> sango_session::pvp::PreMatchData {
    // A recording needs both sides' game info.
    let game_info = recipe.is_some().then(|| sango_net_protocol::control::GameInfo {
        family_and_variant: ("e2e".into(), 0),
        sim_version: 1,
        ..Default::default()
    });
    let rng_seed = [7u8; 16];
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = tx.send(sango_net::Receiver::new(Box::new(ctrl_in)));
    let (peer_conn, _events) = datachannel_wrapper::PeerConnection::new(datachannel_wrapper::RtcConfig {
        disable_auto_negotiation: true,
        ..Default::default()
    })
    .expect("peer connection");
    let settings = |nickname: &str| sango_net_protocol::control::Settings {
        nickname: nickname.into(),
        game_info: game_info.clone(),
        ..Default::default()
    };
    sango_session::pvp::PreMatchData {
        terms: sango_net::handoff::MatchTerms {
            is_offerer,
            rng_seed,
            match_ts: 1_700_000_000_000,
            local_save_data: Vec::new(),
            remote_save_data: Vec::new(),
            local_settings: settings(if is_offerer { "A" } else { "B" }),
            remote_settings: settings(if is_offerer { "B" } else { "A" }),
            link_code: "e2e".into(),
            match_type: (0, 0),
        },
        link_parts: sango_net::link::LinkParts {
            control_sender: Arc::new(tokio::sync::Mutex::new(sango_net::Sender::new(Box::new(ctrl_out)))),
            control_receiver_rx: rx,
            in_match_sender: sango_net::data::Sender::new(Box::new(data_out)),
            in_match_receiver: sango_net::data::Receiver::new(Box::new(data_in)),
            peer_conn,
            recipe,
            rng_seed,
        },
    }
}

fn args(
    pre_match: sango_session::pvp::PreMatchData,
    frame_delay: u32,
    replays: Option<&'static dyn sango_session::pvp::ReplayStore>,
) -> sango_session::pvp::PvpSessionArgs<'static> {
    let seat = || sango_session::pvp::Seat {
        game: &GAME,
        rom: Arc::new(vec![0; 16]),
        sram: Vec::new(),
    };
    sango_session::pvp::PvpSessionArgs {
        local: seat(),
        remote: seat(),
        pre_match,
        frame_delay,
        replays,
        stats_sink: None,
        sample_rate: 48_000,
        spectate: None,
    }
}

struct Stats {
    mean: f64,
    max_abs: f64,
    /// 99th percentile of the magnitude.
    p99_abs: f64,
    /// Samples 1 ms or more from zero.
    over_1ms: usize,
    n: usize,
}

fn stats(v: impl Iterator<Item = f64>) -> Stats {
    let v: Vec<f64> = v.collect();
    let n = v.len();
    let mean = if n == 0 {
        f64::NAN
    } else {
        v.iter().sum::<f64>() / n as f64
    };
    let max_abs = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let mut mags: Vec<f64> = v.iter().map(|x| x.abs()).collect();
    mags.sort_by(|a, b| a.total_cmp(b));
    let p99_abs = mags
        .get((n * 99 / 100).min(n.saturating_sub(1)))
        .copied()
        .unwrap_or(f64::NAN);
    let over_1ms = mags.iter().filter(|&&m| m >= 1.0).count();
    Stats {
        mean,
        max_abs,
        p99_abs,
        over_1ms,
        n,
    }
}

struct Outcome {
    pass: bool,
    line: String,
}

fn run(sc: Scenario, rt: &tokio::runtime::Runtime) -> Outcome {
    for (cost, us) in SIM_COST_US.iter().zip(sc.sim_cost_us) {
        cost.store(us, Ordering::Relaxed);
    }
    DOUBLE_CHANGES.store(sc.double_changes, Ordering::Relaxed);
    DESYNC_AT.store(u32::MAX, Ordering::Relaxed);
    *DROP_WINDOW.lock().unwrap() = None;
    *BURSTS.lock().unwrap() = None;
    CAPTURE.0.lock().unwrap().clear();
    *SEATS.lock().unwrap() = Seats {
        prime_at: [None, None],
        stats: [None, None],
    };
    let wire = Wire::new();
    let link_up = Instant::now();
    let seed = sc.name.bytes().fold(0x5eedu64, |h, b| h.wrapping_mul(31) ^ b as u64);
    // The outage's switch, on the first generation of pipes.
    let kill = sc.outage.map(|_| Arc::new(Kill::default()));
    let dir = |i: usize, ordered: bool| PipeCfg {
        owd: ms(sc.owd_ms[i]),
        jitter_mean: ms(sc.jitter_ms),
        loss: if ordered { 0.0 } else { sc.loss },
        ordered,
        blackout_until: (!ordered && sc.data_blackout_ms > 0.0).then(|| link_up + ms(sc.data_blackout_ms)),
        kill: kill.clone(),
        from_b: i == 1,
    };
    let (ctrl_ab, ctrl_ab_rx) = wire.pipe(dir(0, true), seed ^ 1);
    let (ctrl_ba, ctrl_ba_rx) = wire.pipe(dir(1, true), seed ^ 2);
    let (data_ab, data_ab_rx) = wire.pipe(dir(0, false), seed ^ 3);
    let (data_ba, data_ba_rx) = wire.pipe(dir(1, false), seed ^ 4);
    let rebuilder = sc.outage.map(|o| {
        let fresh = |i: usize, ordered: bool| PipeCfg {
            blackout_until: None,
            kill: None,
            ..dir(i, ordered)
        };
        Arc::new(Rebuilder {
            state: wire.state.clone(),
            dirs: [(fresh(0, true), fresh(0, false)), (fresh(1, true), fresh(1, false))],
            seed: seed ^ 0xabcd,
            back_at: Mutex::new(None),
            waiting: Mutex::new([None, None]),
            rebuilt: [AtomicU32::new(0), AtomicU32::new(0)],
            skew_ms: std::env::var("CLOCK_SYNC_E2E_SKEW_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(o.skew_ms),
        })
    });
    // Each side's recording (the rows its engine confirmed), with an outage.
    let files = [MemFile::default(), MemFile::default()];
    let store = |i: usize| -> Option<&'static dyn sango_session::pvp::ReplayStore> {
        sc.outage
            .map(|_| &*Box::leak(Box::new(MemStore(files[i].clone()))) as &'static dyn sango_session::pvp::ReplayStore)
    };

    let (session_a, boot_a, audio_a) = rt
        .block_on(sango_session::pvp::PvpSession::new(args(
            pre_match(
                true,
                ctrl_ab,
                ctrl_ba_rx,
                data_ab,
                data_ba_rx,
                rebuilder.as_ref().map(|r| r.recipe(0)),
            ),
            sc.frame_delay,
            store(0),
        )))
        .expect("session A");
    std::thread::sleep(EPOCH_GAP);
    let (session_b, boot_b, audio_b) = rt
        .block_on(sango_session::pvp::PvpSession::new(args(
            pre_match(
                false,
                ctrl_ba,
                ctrl_ab_rx,
                data_ba,
                data_ab_rx,
                rebuilder.as_ref().map(|r| r.recipe(1)),
            ),
            sc.frame_delay,
            store(1),
        )))
        .expect("session B");
    LINK_EVENTS.lock().unwrap().clear();
    let panics_before = PANICS.load(Ordering::Relaxed);
    let pa = session_a.local_player_index() as usize;
    let pb = session_b.local_player_index() as usize;
    assert_ne!(pa, pb);

    let t0 = Instant::now();
    {
        let mut seats = SEATS.lock().unwrap();
        seats.prime_at[pa] = Some(t0 + ms(sc.prime_ms[0]));
        seats.prime_at[pb] = Some(t0 + ms(sc.prime_ms[1]));
    }
    let drop_window = drop_window_of(sc.name).map(|(at_s, len_ms)| {
        let from = t0 + ms(sc.prime_ms[0].max(sc.prime_ms[1])) + Duration::from_secs_f64(at_s);
        (from, from + ms(len_ms))
    });
    *DROP_WINDOW.lock().unwrap() = drop_window;
    let bursts = bursts_of(sc.name).map(|(at_s, for_s, every_ms, len_ms)| {
        let from = t0 + ms(sc.prime_ms[0].max(sc.prime_ms[1])) + Duration::from_secs_f64(at_s);
        (from, from + Duration::from_secs_f64(for_s), ms(every_ms), ms(len_ms))
    });
    *BURSTS.lock().unwrap() = bursts;
    sango_net::netsim::reset();
    sango_net::netsim::reset_counts();
    if let Some((c, cut_s, freeze_s)) = net_sim_of(sc.name) {
        sango_net::netsim::set_conditions(c);
        let start = t0 + ms(sc.prime_ms[0].max(sc.prime_ms[1]));
        std::thread::spawn(move || {
            let at = start + Duration::from_secs_f64(cut_s);
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            sango_net::netsim::drop_for(Duration::from_millis(1500));
            let at = start + Duration::from_secs_f64(freeze_s);
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            sango_net::netsim::hold_for(Duration::from_millis(1000));
        });
    }
    let stray = desync_of(sc.name);
    if let Some((side, at, _)) = stray {
        DESYNC_SEAT.store([pa, pb][side] as u32, Ordering::Relaxed);
        DESYNC_AT.store(at, Ordering::Relaxed);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let drive_a = spawn_drive("drive-A", boot_a, pa, 1.0, stop.clone(), rt.handle().clone());
    let drive_b = spawn_drive(
        "drive-B",
        boot_b,
        pb,
        1.0 - sc.b_fast_ppm * 1e-6,
        stop.clone(),
        rt.handle().clone(),
    );

    // The outage: from `at_s` after the later prime, for `len_ms`.
    let outage_at = sc
        .outage
        .map(|o| t0 + ms(sc.prime_ms[0].max(sc.prime_ms[1])) + Duration::from_secs_f64(o.at_s));
    let outage_thread = sc.outage.map(|o| {
        let kill = kill.clone().unwrap();
        let rebuilder = rebuilder.clone().unwrap();
        let at = outage_at.unwrap();
        std::thread::spawn(move || {
            *rebuilder.back_at.lock().unwrap() = Some(at + ms(o.len_ms));
            let now = Instant::now();
            if at > now {
                std::thread::sleep(at - now);
            }
            kill.dead.store(true, Ordering::Relaxed);
            if o.close {
                kill.closed.cancel();
            }
        })
    });

    // Ping and sync readouts, twice a second once the match settles; with
    // an outage, also every 100 ms throughout: (when, ping, sync rtt,
    // reconnecting) per side.
    let mut pings: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    let mut sync_rtts: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    type Reading = (Instant, [Option<f64>; 2], [Option<f64>; 2], [bool; 2], [Option<f64>; 2]);
    let mut readings: Vec<Reading> = Vec::new();
    let total = ms(sc.prime_ms[0].max(sc.prime_ms[1])) + Duration::from_millis(200) + Duration::from_secs_f64(sc.secs);
    let mut hung = false;
    let mut last_half = t0;
    while t0.elapsed() < total {
        if sc.outage.is_some() {
            std::thread::sleep(Duration::from_millis(100));
            let both = [&session_a, &session_b];
            readings.push((
                Instant::now(),
                both.map(|s| s.latency_raw().map(|p| p.as_secs_f64() * 1000.0)),
                both.map(|s| s.clock_sync().rtt_us.map(|r| r as f64 / 1000.0)),
                both.map(|s| s.is_reconnecting()),
                both.map(|s| s.latency().map(|p| p.as_secs_f64() * 1000.0)),
            ));
            if last_half.elapsed() < Duration::from_millis(500) {
                continue;
            }
            last_half = Instant::now();
        } else {
            std::thread::sleep(Duration::from_millis(500));
        }
        if drive_a.is_finished() || drive_b.is_finished() {
            break;
        }
        if t0.elapsed() > total.saturating_sub(Duration::from_secs_f64(sc.secs)) + SETTLE {
            for (i, s) in [&session_a, &session_b].into_iter().enumerate() {
                if let Some(p) = s.latency() {
                    pings[i].push(p.as_secs_f64() * 1000.0);
                }
                if let Some(r) = s.clock_sync().rtt_us {
                    sync_rtts[i].push(r as f64 / 1000.0);
                }
            }
        }
    }
    let end_sync = [session_a.clock_sync(), session_b.clock_sync()];
    let desyncs = [session_a.desync(), session_b.desync()];
    let disconnected = [session_a.remote_disconnected(), session_b.remote_disconnected()];
    if let Some(t) = outage_thread {
        let _ = t.join();
    }
    // The supervisor's lines from here on are the teardown's.
    let stopped_at = Instant::now();
    let rebuilt = rebuilder
        .as_ref()
        .map_or([0, 0], |r| [0, 1].map(|i| r.rebuilt[i].load(Ordering::Relaxed)));
    stop.store(true, Ordering::Relaxed);
    let join = |h: std::thread::JoinHandle<DriveRecord>| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !h.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if h.is_finished() {
            Some(h.join().unwrap())
        } else {
            None
        }
    };
    let rec_a = join(drive_a);
    let rec_b = join(drive_b);
    if rec_a.is_none() || rec_b.is_none() {
        hung = true;
    }
    {
        let _g = rt.enter();
        drop(session_a);
        drop(session_b);
        drop(audio_a);
        drop(audio_b);
    }
    drop(wire);
    let (Some(rec_a), Some(rec_b)) = (rec_a, rec_b) else {
        return Outcome {
            pass: false,
            line: format!("{}: HANG (a drive thread did not stop)", sc.name),
        };
    };

    let seats = SEATS.lock().unwrap();
    let st = |p: usize| {
        seats.stats[p].as_ref().map_or((0, 0), |s| {
            (
                s.restores.load(Ordering::Relaxed),
                s.sims.load(Ordering::Relaxed) - s.forward.load(Ordering::Relaxed) as u64,
            )
        })
    };
    let (restores_a, resims_a) = st(pa);
    let (restores_b, resims_b) = st(pb);
    let deepest = [pa, pb].map(|p| {
        seats.stats[p]
            .as_ref()
            .map_or(0, |s| s.deepest_rollback.load(Ordering::Relaxed))
    });
    drop(seats);

    let log = CAPTURE.0.lock().unwrap().clone();
    let start_line = |thread: &str| {
        log.iter()
            .find(|(t, _, m)| t == thread && m.starts_with("pvp: start"))
            .map(|(_, _, m)| m.clone())
            .unwrap_or_else(|| "no start line".into())
    };
    let warnings: Vec<String> = log
        .iter()
        .filter(|(_, l, _)| *l <= log::Level::Warn)
        .map(|(t, _, m)| format!("[{t}] {m}"))
        .collect();

    // `CLOCK_SYNC_E2E_HOLDS`: every hold, with the rule that held.
    if std::env::var_os("CLOCK_SYNC_E2E_HOLDS").is_some() {
        for (t, _, m) in log.iter().filter(|(_, _, m)| m.starts_with("pvp: held")) {
            eprintln!("  [{t}] {m}");
        }
    }
    let n = rec_a.ticks.len().min(rec_b.ticks.len());
    if n == 0 {
        return Outcome {
            pass: false,
            line: format!(
                "{}: NO TICKS (a: {}, b: {}, ended early {}/{}); {}; {}",
                sc.name,
                rec_a.ticks.len(),
                rec_b.ticks.len(),
                rec_a.ended_early,
                rec_b.ended_early,
                start_line("drive-A"),
                start_line("drive-B")
            ),
        };
    }
    let (dl_a0, en_a0) = rec_a.ticks[0];
    let (dl_b0, en_b0) = rec_b.ticks[0];
    let start_entered = signed_ms(en_a0, en_b0);
    let start_deadline = signed_ms(dl_a0, dl_b0);
    let settled = |k: usize| rec_a.ticks[k].1 >= en_a0 + SETTLE;
    let entered = stats(
        (0..n)
            .filter(|&k| settled(k))
            .map(|k| signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1)),
    );
    let deadlines = stats(
        (0..n)
            .filter(|&k| settled(k))
            .map(|k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0)),
    );
    // The first second, for convergence.
    let first_s = stats(
        (0..n)
            .filter(|&k| rec_a.ticks[k].1 < en_a0 + Duration::from_secs(1))
            .map(|k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0)),
    );
    let trims = |r: &DriveRecord| {
        let v: Vec<f64> = r
            .trims
            .iter()
            .filter(|(t, _)| *t >= r.ticks[0].1 + SETTLE)
            .map(|(_, s)| (s - 1.0) * 1e6)
            .collect();
        let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
        let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (mean, lo, hi)
    };
    let (trim_a, ta_lo, ta_hi) = trims(&rec_a);
    let (trim_b, tb_lo, tb_hi) = trims(&rec_b);
    // How late each pacer's wake ran past its deadline (sleep overshoot):
    // part of what the lead sums, and so the ping, count.
    let late = |r: &DriveRecord| stats(r.ticks.iter().skip(1).map(|&(d, e)| signed_ms(e, d)));
    let (late_a, late_b) = (late(&rec_a), late(&rec_b));
    let median = |v: &[f64]| {
        let mut v = v.to_vec();
        v.sort_by(|a, b| a.total_cmp(b));
        v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
    };
    let base_rtt = sc.owd_ms[0] + sc.owd_ms[1];
    // With exponential jitter of mean m each way, the round trip's jitter
    // is a sum of two: Gamma(2, m), median 1.678 m.
    let median_rtt = base_rtt + 1.678_35 * sc.jitter_ms;
    let ping = [median(&pings[0]), median(&pings[1])];
    let ping_range = |v: &[f64]| {
        (
            v.iter().copied().fold(f64::INFINITY, f64::min),
            v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let (pa_lo, pa_hi) = ping_range(&pings[0]);
    let (pb_lo, pb_hi) = ping_range(&pings[1]);

    // Pass criteria. The asymmetric route's offset is (B->A - A->B) / 2
    // by construction (no two-party estimator can see it), so it is
    // judged against that instead of zero.
    let symmetric = (sc.owd_ms[0] - sc.owd_ms[1]).abs() < 1e-9;
    let expected_offset = (sc.owd_ms[1] - sc.owd_ms[0]) / 2.0;
    let mut fails = Vec::new();
    // Ping: the lead sums count each side's wake past its deadline (sleep
    // overshoot) too, so that is reported apart.
    if (start_deadline - if symmetric { 0.0 } else { expected_offset }).abs() >= 1.0 {
        fails.push("start offset");
    }
    // The wake times add each OS's sleep overshoot, which no protocol
    // controls (a busy machine wakes a thread ms late now and then): the
    // mean is judged on them, the largest offset on the pacer deadlines.
    if (entered.mean - expected_offset).abs() >= 1.0 || (deadlines.max_abs - expected_offset.abs()) >= 1.0 {
        fails.push("offset after 5 s");
    }
    if (ping[0] - median_rtt).abs() > 1.0 || (ping[1] - median_rtt).abs() > 1.0 {
        fails.push("ping");
    }
    if hung || rec_a.ended_early || rec_b.ended_early {
        fails.push("ended early");
    }

    // The outage: the reconnect, the pair's re-alignment after it, the
    // ping's recovery, and the two recordings. These replace the checks
    // above, which the outage's own seconds would fail by design.
    let mut outage_line = String::new();
    if let (Some(o), Some(at)) = (sc.outage, outage_at) {
        fails.retain(|f| *f == "ended early");
        let events: Vec<(Instant, String)> = LINK_EVENTS
            .lock()
            .unwrap()
            .iter()
            .filter(|(t, _)| *t < stopped_at)
            .cloned()
            .collect();
        let since = |t: Instant| signed_ms(t, at) / 1000.0;
        let drops: Vec<f64> = events
            .iter()
            .filter(|(_, m)| m.starts_with("pvp link dropped"))
            .map(|(t, _)| since(*t))
            .collect();
        let resumes: Vec<Instant> = events
            .iter()
            .filter(|(_, m)| m.starts_with("pvp transparently"))
            .map(|(t, _)| *t)
            .collect();
        if rebuilt[0] == 0 || rebuilt[1] == 0 || resumes.len() < 2 {
            fails.push("no reconnect");
        }
        if disconnected[0] || disconnected[1] {
            fails.push("match ended as a disconnect");
        }
        let panics = PANICS.load(Ordering::Relaxed) - panics_before;
        if panics > 0 {
            fails.push("panic");
        }
        // Both drive loops run again from the later resume.
        let resume = resumes.iter().copied().max().unwrap_or(at);
        let before = (0..n).filter(|&k| rec_a.ticks[k].1 < at).count();
        let after: Vec<usize> = (0..n)
            .filter(|&k| rec_a.ticks[k].1 >= resume && rec_b.ticks[k].1 >= resume)
            .collect();
        let after_s = (total + Duration::from_millis(0))
            .saturating_sub(resume.saturating_duration_since(t0))
            .as_secs_f64();
        if (after.len() as f64) < after_s * 59.8 * 0.8 {
            fails.push("match did not go on");
        }
        // Where the pair sat in the 3 s before the outage: what the sync
        // had settled on (the route's (B->A - A->B) / 2 by construction,
        // give or take what a busy machine adds), and what it must find
        // again.
        let baseline = stats(
            (0..n)
                .filter(|&k| rec_a.ticks[k].1 < at && rec_a.ticks[k].1 + Duration::from_secs(3) >= at)
                .map(|k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0)),
        )
        .mean;
        // When the deadline offset last left 1 ms of that, after the
        // resume.
        let off = |k: usize| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0) - baseline;
        let last_out = after
            .iter()
            .rev()
            .find(|&&k| off(k).abs() >= 1.0)
            .map(|&k| signed_ms(rec_a.ticks[k].1, resume) / 1000.0);
        let aligned_in = last_out.unwrap_or(0.0);
        // `CLOCK_SYNC_E2E_TRACE`: the offsets every half second from the
        // resume, and the ping readings.
        if std::env::var_os("CLOCK_SYNC_E2E_TRACE").is_some() {
            for k in after.iter().copied().step_by(30) {
                let t = signed_ms(rec_a.ticks[k].1, resume) / 1000.0;
                let near = readings
                    .iter()
                    .min_by_key(|r| (r.0.max(rec_a.ticks[k].1) - r.0.min(rec_a.ticks[k].1)).as_micros());
                println!(
                    "    trace {t:6.2} s: tick {k} deadline A-B {:+8.3} ms, entered A-B {:+8.3} ms; ping raw {:?} median {:?} sync rtt {:?}",
                    signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0),
                    signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1),
                    near.map(|r| r.1.map(|p| p.map(|p| p.round()))),
                    near.map(|r| r.4.map(|p| p.map(|p| p.round()))),
                    near.map(|r| r.2.map(|p| p.map(|p| p.round()))),
                );
            }
        }
        if aligned_in > 5.0 {
            fails.push("not re-aligned within 5 s");
        }
        let late: Vec<usize> = after
            .iter()
            .copied()
            .filter(|&k| rec_a.ticks[k].1 >= resume + Duration::from_secs(5))
            .collect();
        let entered_late = stats(late.iter().map(|&k| signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1)));
        let deadlines_late = stats(late.iter().map(|&k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0)));
        if late.is_empty()
            || (entered_late.mean - baseline).abs() >= 1.0
            || late.iter().any(|&k| off(k).abs() >= 1.0)
        {
            fails.push("offset 5 s after the resume");
        }
        // The ping and the sync's rtt: their largest 3 s after the resume,
        // and while the link was down.
        let max_of = |from: Instant, to: Instant, pick: &dyn Fn(&Reading) -> [Option<f64>; 2]| {
            readings
                .iter()
                .filter(|r| r.0 >= from && r.0 < to)
                .flat_map(|r| pick(r).into_iter().flatten())
                .fold(f64::NAN, f64::max)
        };
        let far = Instant::now() + Duration::from_secs(3600);
        let ping_after = max_of(resume + Duration::from_secs(3), far, &|r| r.1);
        let rtt_after = max_of(resume + Duration::from_secs(3), far, &|r| r.2);
        let ping_first3 = max_of(resume, resume + Duration::from_secs(3), &|r| r.1);
        let rtt_first3 = max_of(resume, resume + Duration::from_secs(3), &|r| r.2);
        let ping_before = max_of(at - Duration::from_secs(3), at, &|r| r.1);
        let median_before = max_of(at - Duration::from_secs(3), at, &|r| r.4);
        let median_after = max_of(resume + Duration::from_secs(3), far, &|r| r.4);
        // The first reading from which both medians (`Link::latency`) stay
        // within 10 ms of the route's round trip.
        let settled_ping = readings
            .iter()
            .rposition(|r| r.0 >= resume && r.4.iter().any(|p| p.is_none_or(|p| p > base_rtt + 10.0 || p == 0.0)))
            .and_then(|i| readings.get(i + 1))
            .map(|r| signed_ms(r.0, resume) / 1000.0)
            .unwrap_or(0.0);
        // No multi-second readings: a raw ping may still catch a pacing
        // wait or a lost datagram's resend.
        let limit = base_rtt + 200.0;
        if !(ping_after < limit) || !(rtt_after < limit) {
            fails.push("ping/rtt not recovered 3 s after the resume");
        }
        let down_reads = readings.iter().filter(|r| r.3.iter().any(|&b| b)).count();
        // The confirmed rows, as each side recorded them.
        let decode = |f: &MemFile| sango_replay::Replay::decode(&f.0.lock().unwrap()[..]);
        let (rows, rows_note) = match (decode(&files[0]), decode(&files[1])) {
            (Ok(a), Ok(b)) => {
                let common = a.inputs.len().min(b.inputs.len());
                let differ = (0..common).filter(|&i| a.inputs[i] != b.inputs[i]).count();
                if differ > 0 {
                    fails.push("confirmed rows differ");
                }
                if common < before + after.len() / 2 {
                    fails.push("too few confirmed rows");
                }
                (
                    Some((a.inputs.len(), b.inputs.len(), differ)),
                    format!(
                        "A {} rows (complete {}), B {} rows (complete {}), {} of {} in common differ",
                        a.inputs.len(),
                        a.is_complete,
                        b.inputs.len(),
                        b.is_complete,
                        differ,
                        common
                    ),
                )
            }
            (a, b) => {
                fails.push("recording unreadable");
                (None, format!("decode A {:?} B {:?}", a.err(), b.err()))
            }
        };
        let _ = rows;
        outage_line = format!(
            "  outage: {len:.0} ms from {at_t:.2} s after tick 0 ({kind}, resume skew {skew} ms + one way); ticks before it {before}\n\
             \x20   supervisor paused at {drops:?} s into it; rebuilds A {ra} B {rb}; resumed {res:?} s into it; reconnecting readings {down}\n\
             \x20   after the resume: {na} ticks, deadline offset A-B at the first {first:+.2} ms; last >= 1 ms from the pre-outage {base:+.2} ms (route's {exp:+.2}) {aligned:.2} s after it\n\
             \x20   from 5 s after it ({nl} ticks): entered mean {em:+.3} p99 |{ep:.3}| max |{ex:.3}| ms; deadlines mean {dm:+.3} max |{dx:.3}| ms\n\
             \x20   ping (raw) max: 3 s before the outage {pb:.1} ms, first 3 s after the resume {p3:.1} ms, later {pa:.1} ms (limit {lim:.1}); median within 10 ms of the route's {rtt:.1} ms from {sp:.2} s after the resume\n\
             \x20   ping median (Link::latency) max: 3 s before the outage {mb:.1} ms, from 3 s after the resume {ma:.1} ms\n\
             \x20   sync rtt max: first 3 s {r3:.1} ms, later {ra2:.1} ms\n\
             \x20   recordings: {rows_note}; panics {panics}; remote disconnected {disconnected:?}\n",
            len = o.len_ms,
            skew = rebuilder.as_ref().map_or(o.skew_ms, |r| r.skew_ms),
            at_t = signed_ms(at, en_a0) / 1000.0,
            kind = if o.close { "channels closed" } else { "quiet" },
            drops = drops.iter().map(|d| (d * 100.0).round() / 100.0).collect::<Vec<_>>(),
            ra = rebuilt[0],
            rb = rebuilt[1],
            res = resumes.iter().map(|t| (since(*t) * 100.0).round() / 100.0).collect::<Vec<_>>(),
            down = down_reads,
            na = after.len(),
            exp = expected_offset,
            base = baseline,
            first = after
                .first()
                .map_or(f64::NAN, |&k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0)),
            aligned = aligned_in,
            nl = entered_late.n,
            em = entered_late.mean,
            ep = entered_late.p99_abs,
            ex = entered_late.max_abs,
            dm = deadlines_late.mean,
            dx = deadlines_late.max_abs,
            pb = ping_before,
            p3 = ping_first3,
            pa = ping_after,
            lim = limit,
            rtt = base_rtt,
            sp = settled_ping,
            mb = median_before,
            ma = median_after,
            r3 = rtt_first3,
            ra2 = rtt_after,
        );
    }

    // The in-match desync check: a mismatch where (and only where) a
    // console was made to stray, said once per side.
    let desync_warnings = |thread: &str| {
        log.iter()
            .filter(|(t, l, m)| t == thread && *l == log::Level::Warn && m.starts_with("pvp: desync at tick"))
            .map(|(_, _, m)| m.clone())
            .collect::<Vec<_>>()
    };
    let desync_warned = [desync_warnings("drive-A"), desync_warnings("drive-B")];
    match stray {
        Some((_, _, expect)) => {
            let named = format!("pvp: desync at tick {expect}:");
            if desyncs.iter().any(|d| d.as_ref().map(|d| d.first_tick) != Some(expect))
                || desync_warned.iter().any(|w| w.len() != 1 || !w[0].starts_with(&named))
            {
                fails.push("desync not reported as expected");
            }
        }
        None => {
            if desyncs.iter().any(|d| d.is_some()) || desync_warned.iter().any(|w| !w.is_empty()) {
                fails.push("false desync");
            }
        }
    }
    let mut desync_line = format!(
        "  desync check: A {:?} B {:?}; warnings A {} B {}\n",
        desyncs[0], desyncs[1], desync_warned[0].len(), desync_warned[1].len()
    );
    // The short outage: each side holds at the guess-ahead cap (a few
    // ticks run in the window, not 90), no reconnect, and the match goes
    // on in step. These replace the offset and ping checks, which the
    // held seconds would fail by design.
    if let Some((from, to)) = drop_window {
        fails.retain(|f| *f == "ended early" || *f == "start offset" || f.contains("desync"));
        let cap = sango_session::pvp::LATE_HOLD_TICKS;
        // A tick runs past the last input heard when the window opened:
        // those in flight (one way, about a tick), then up to the peer's
        // inputs `LATE_HOLD_TICKS` later than normal.
        let allowed = (cap + 4) as usize;
        let in_window = [&rec_a, &rec_b].map(|r| r.ticks.iter().filter(|t| t.1 >= from && t.1 < to).count());
        if in_window.iter().any(|&n| n > allowed) {
            fails.push("ran past the guess-ahead cap");
        }
        if deepest.iter().any(|&d| d > cap + 4) {
            fails.push("rollback deeper than the cap");
        }
        let dropped = LINK_EVENTS
            .lock()
            .unwrap()
            .iter()
            .filter(|(t, m)| *t < stopped_at && m.starts_with("pvp link dropped"))
            .count();
        if dropped > 0 || disconnected[0] || disconnected[1] {
            fails.push("reconnected or disconnected");
        }
        let held = ["drive-A", "drive-B"].map(|th| {
            log.iter()
                .filter(|(t, _, m)| t == th && m.starts_with("pvp: held at the guess-ahead cap"))
                .count()
        });
        if held.iter().any(|&h| h == 0) {
            fails.push("no hold logged");
        }
        // Back in step: from 3 s after the window, ticks keep coming at
        // the rate, and the two peers' ticks sit within 1 ms of each other.
        let after: Vec<usize> = (0..n)
            .filter(|&k| rec_a.ticks[k].1 >= to + Duration::from_secs(3))
            .collect();
        let after_s = (t0 + total).saturating_duration_since(to + Duration::from_secs(3)).as_secs_f64();
        if (after.len() as f64) < after_s * 59.8 * 0.8 {
            fails.push("match did not go on");
        }
        let entered_after = stats(after.iter().map(|&k| signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1)));
        let deadlines_after = stats(after.iter().map(|&k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0)));
        if entered_after.n == 0 || entered_after.mean.abs() >= 1.0 || deadlines_after.max_abs >= 1.0 {
            fails.push("offset 3 s after the outage");
        }
        desync_line.push_str(&format!(
            "  short outage: {:.0} ms; ticks run in it A {} B {} (allowed {allowed}); deepest rollback A {} B {} (cap {cap}); holds logged A {} B {}; link drops {dropped}\n\
             \x20   from 3 s after it ({} ticks): entered mean {:+.3} max |{:.3}| ms; deadlines mean {:+.3} max |{:.3}| ms\n",
            (to - from).as_secs_f64() * 1000.0,
            in_window[0],
            in_window[1],
            deepest[0],
            deepest[1],
            held[0],
            held[1],
            entered_after.n,
            entered_after.mean,
            entered_after.max_abs,
            deadlines_after.mean,
            deadlines_after.max_abs,
        ));
    }
    // Loss bursts on B's sends: under the cap's allowance no tick holds
    // and the ticks keep their rate through the bursts; over it, A holds
    // and plays on. Either way no reconnect. These replace the offset and
    // ping checks, which a burst moves by design (the clock sync loses
    // its samples meanwhile).
    if let Some((from, to, _, len)) = bursts {
        fails.retain(|f| *f == "ended early" || *f == "start offset" || f.contains("desync"));
        let holds = ["drive-A", "drive-B"].map(|th| {
            log.iter()
                .filter(|(t, _, m)| t == th && m.starts_with("pvp: held"))
                // "... (N ticks, cap C)"
                .map(|(_, _, m)| {
                    m.split_once('(')
                        .and_then(|(_, r)| r.split(' ').next())
                        .and_then(|w| w.parse::<u32>().ok())
                        .unwrap_or(1)
                })
                .collect::<Vec<u32>>()
        });
        let held_ticks = holds.clone().map(|h| h.iter().sum::<u32>());
        let span_s = (to - from).as_secs_f64();
        let in_span = [&rec_a, &rec_b].map(|r| r.ticks.iter().filter(|t| t.1 >= from && t.1 < to).count());
        let rate = in_span.map(|n| n as f64 / span_s);
        let dropped = LINK_EVENTS
            .lock()
            .unwrap()
            .iter()
            .filter(|(t, m)| *t < stopped_at && m.starts_with("pvp link dropped"))
            .count();
        if dropped > 0 || disconnected[0] || disconnected[1] {
            fails.push("reconnected or disconnected");
        }
        // In step: the two sides' ticks during the bursts, and from 3 s
        // after them, as after the short outage.
        let during = stats(
            (0..n)
                .filter(|&k| rec_a.ticks[k].1 >= from && rec_a.ticks[k].1 < to)
                .map(|k| signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1)),
        );
        let after: Vec<usize> = (0..n)
            .filter(|&k| rec_a.ticks[k].1 >= to + Duration::from_secs(3))
            .collect();
        let entered_after = stats(after.iter().map(|&k| signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1)));
        let deadlines_after = stats(after.iter().map(|&k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0)));
        if entered_after.n == 0 || entered_after.mean.abs() >= 1.0 || deadlines_after.max_abs >= 1.0 {
            fails.push("offset 3 s after the bursts");
        }
        if std::env::var_os("CLOCK_SYNC_E2E_TRACE").is_some() {
            for k in (0..n).filter(|&k| rec_a.ticks[k].1 >= from && rec_a.ticks[k].1 < to + Duration::from_secs(1)).step_by(6) {
                println!(
                    "    trace {:6.2} s: tick {k} entered A-B {:+8.2} ms",
                    signed_ms(rec_a.ticks[k].1, from) / 1000.0,
                    signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1)
                );
            }
        }
        // Apart by at most what one side runs while the other holds: until
        // the holding side's heartbeats show it is not ticking (a one-way
        // trip, plus the peer-idle wait) and the plain cap is reached. The
        // gap left after each hold must close within a few hundred ms:
        // the side ahead holds it back down (the offset and phase rules), so
        // at most a fifth of the span's ticks may be over a tick apart (the
        // old cap left them apart for seconds).
        let apart_ms = if len < Duration::from_millis(250) { 2.0 } else { 12.0 } * 16.7;
        let in_span: Vec<usize> = (0..n)
            .filter(|&k| rec_a.ticks[k].1 >= from && rec_a.ticks[k].1 < to)
            .collect();
        let far = in_span
            .iter()
            .filter(|&&k| signed_ms(rec_a.ticks[k].1, rec_b.ticks[k].1).abs() > 16.7)
            .count() as f64
            / in_span.len().max(1) as f64;
        if far > 0.2 {
            fails.push("apart between the bursts");
        }
        if during.max_abs > apart_ms {
            fails.push("apart during the bursts");
        }
        let late = sango_session::pvp::LATE_HOLD_TICKS;
        if len < Duration::from_millis(250) {
            if held_ticks.iter().any(|&h| h > 0) {
                fails.push("held during a loss burst");
            }
            if rate.iter().any(|&r| r < 59.83 * 0.995) {
                fails.push("game time lost to loss bursts");
            }
            if deepest[0] > late + 8 {
                fails.push("rollback deeper than the late allowance");
            }
        } else if held_ticks[0] == 0 {
            fails.push("no hold in a burst over the allowance");
        }
        desync_line.push_str(&format!(
            "  bursts: B's data lost {:.0} ms at a time for {span_s:.0} s; ticks a second in them A {:.2} B {:.2};              held ticks A {} B {} (holds {:?} / {:?}); deepest rollback A {} B {}; link drops {dropped}
                 apart in them: mean {:+.2} max |{:.2}| ms (allowed {apart_ms:.0}), over a tick apart {:.0}% of ticks; from 3 s after ({} ticks): entered mean {:+.3} max |{:.3}| ms; deadlines max |{:.3}| ms
",
            len.as_secs_f64() * 1000.0,
            rate[0],
            rate[1],
            held_ticks[0],
            held_ticks[1],
            holds[0],
            holds[1],
            deepest[0],
            deepest[1],
            during.mean,
            during.max_abs,
            far * 100.0,
            entered_after.n,
            entered_after.mean,
            entered_after.max_abs,
            deadlines_after.max_abs,
        ));
    }

    let mut line = format!(
        "{name}: owd {ab}/{ba} ms, jitter {j} ms, loss {loss:.0}%, pd {pd}, primes {p0}/{p1} ms, B +{ppm} ppm, {secs} s\n\
         \x20 start: A `{sa}`\n\
         \x20        B `{sb}`\n\
         \x20 tick 0 offset A-B: deadline {sd:+.3} ms, entered {se:+.3} ms; first 1 s deadlines mean {f1m:+.3} max {f1x:.3} ms\n\
         \x20 after 5 s ({nn} ticks): entered mean {em:+.3} p99 |{ep:.3}| max |{ex:.3}| ms ({eo} >= 1 ms); deadlines mean {dm:+.3} max |{dx:.3}| ms\n\
         \x20 ping (median of Link::latency, 2 Hz): A {pa:.2} [{pa_lo:.2}..{pa_hi:.2}] B {pb:.2} [{pb_lo:.2}..{pb_hi:.2}] ms; configured RTT {rtt:.2} ms, median {mrtt:.2} ms; sync rtt A {sra:.2} B {srb:.2} ms\n\
         \x20 phase at end: A {pha:?} B {phb:?} us; trim after 5 s ppm: A {ta:+.1} [{ta_lo:+.1}..{ta_hi:+.1}] B {tb:+.1} [{tb_lo:+.1}..{tb_hi:+.1}]\n\
         \x20 rollbacks: A {ra} ({rsa} re-simulated ticks) B {rb} ({rsb}); throttled ticks A {tha} (mean {sha:.0} ppm, max {shxa:.0}) B {thb} (mean {shb:.0}, max {shxb:.0}); multi-advance A {ma} B {mb}; ticks A {na} B {nb}\n\
         \x20 wake past deadline: A mean {lam:.3} max {lax:.3} ms, B mean {lbm:.3} max {lbx:.3} ms\n",
        name = sc.name,
        ab = sc.owd_ms[0],
        ba = sc.owd_ms[1],
        j = sc.jitter_ms,
        loss = sc.loss * 100.0,
        pd = sc.frame_delay,
        p0 = sc.prime_ms[0],
        p1 = sc.prime_ms[1],
        ppm = sc.b_fast_ppm,
        secs = sc.secs,
        sa = start_line("drive-A"),
        sb = start_line("drive-B"),
        sd = start_deadline,
        se = start_entered,
        f1m = first_s.mean,
        f1x = first_s.max_abs,
        nn = entered.n,
        em = entered.mean,
        ex = entered.max_abs,
        ep = entered.p99_abs,
        eo = entered.over_1ms,
        dm = deadlines.mean,
        dx = deadlines.max_abs,
        pa = ping[0],
        pb = ping[1],
        rtt = base_rtt,
        mrtt = median_rtt,
        sra = median(&sync_rtts[0]),
        srb = median(&sync_rtts[1]),
        pha = end_sync[0].phase_us,
        phb = end_sync[1].phase_us,
        ta = trim_a,
        tb = trim_b,
        ra = restores_a,
        rsa = resims_a,
        rb = restores_b,
        rsb = resims_b,
        tha = rec_a.throttled,
        thb = rec_b.throttled,
        sha = rec_a.shave_sum / rec_a.ticks.len().max(1) as f64 / 59.8261 * 1e6,
        shxa = rec_a.shave_max / 59.8261 * 1e6,
        shb = rec_b.shave_sum / rec_b.ticks.len().max(1) as f64 / 59.8261 * 1e6,
        shxb = rec_b.shave_max / 59.8261 * 1e6,
        ma = rec_a.multi_advance,
        mb = rec_b.multi_advance,
        na = rec_a.ticks.len(),
        nb = rec_b.ticks.len(),
        lam = late_a.mean,
        lax = late_a.max_abs,
        lbm = late_b.mean,
        lbx = late_b.max_abs,
    );
    line.push_str(&outage_line);
    line.push_str(&desync_line);
    for w in warnings.iter().take(8) {
        line.push_str(&format!("  log: {w}\n"));
    }
    line.push_str(&format!(
        "  => {}\n",
        if fails.is_empty() {
            "PASS".to_string()
        } else {
            format!("FAIL: {}", fails.join(", "))
        }
    ));
    // Convergence for the reported-only runs: when the deadline offset
    // last left 1 ms.
    let last_out = (0..n)
        .rev()
        .find(|&k| signed_ms(rec_a.ticks[k].0, rec_b.ticks[k].0).abs() >= 1.0)
        .map(|k| signed_ms(rec_a.ticks[k].1, en_a0) / 1000.0);
    line.push_str(&format!(
        "  deadline offset last >= 1 ms at {}
",
        last_out.map_or("never".into(), |s| format!("{s:.2} s after tick 0"))
    ));
    if !sc.judged {
        line.push_str(
            "  (reported only)
",
        );
    }
    Outcome {
        pass: !sc.judged || fails.is_empty(),
        line,
    }
}

#[test]
#[ignore = "real time, about three minutes; run with --ignored --nocapture"]
fn clock_sync_end_to_end() {
    let _ = log::set_logger(&CAPTURE);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        PANICS.fetch_add(1, Ordering::Relaxed);
        default_hook(info);
    }));
    log::set_max_level(log::LevelFilter::Debug);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    let only = std::env::var("CLOCK_SYNC_E2E").ok();
    let mut failed = Vec::new();
    for sc in SCENARIOS {
        if only.as_deref().is_some_and(|o| !o.split(',').any(|n| n == sc.name)) {
            continue;
        }
        // A scenario that hangs fails the run rather than stalling it.
        let watchdog = {
            let name = sc.name;
            let limit = Duration::from_secs_f64(sc.secs + 40.0);
            let done = Arc::new(AtomicBool::new(false));
            let d = done.clone();
            std::thread::spawn(move || {
                let t = Instant::now();
                while !d.load(Ordering::Relaxed) {
                    if t.elapsed() > limit {
                        eprintln!("{name}: HANG, aborting");
                        std::process::abort();
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
            done
        };
        let out = run(*sc, &rt);
        watchdog.store(true, Ordering::Relaxed);
        println!("{}", out.line);
        if !out.pass {
            failed.push(sc.name);
        }
    }
    assert!(failed.is_empty(), "failed: {failed:?}");
}
