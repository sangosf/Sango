//! Per-tick telemetry over the pair, with rollback revocation.
//!
//! A game reports two kinds of things, and the pipeline keeps them
//! distinct end to end:
//!
//! * **Levels** — instantaneous facts polled out of RAM after every
//!   simulated tick: HP, tile, whether the custom screen stands open.
//!   They arrive as [`CoreObs`] from the per-core [`CorePoller`]s and
//!   land in the store as dense per-tick samples.
//! * **Edges** — things that HAPPEN: a round starting, a round's
//!   verdict being announced, the match ending, a chip being used.
//!   Several can fire in one tick. They all go through one
//!   [`EventSink`], whoever detects them: a PC-sited trap firing at the
//!   game's own code path (the mgba families' lifecycle anchors), or
//!   the poller itself catching a RAM transition as it reads the tick's
//!   levels (chip fires everywhere; round/match lifecycle on the DS
//!   engine, whose anchors are RAM facts rather than PC sites). The
//!   collector drains the sink once per tick, stamps each report with
//!   the tick, and lands them in the store as [`Event`]s.
//!
//! The revocation model covers both: traps re-fire on rollback
//! re-simulation exactly as they fired the first time (the pair is
//! deterministic), and a poller's edge detection is a pure function of
//! (previous state, this tick's RAM) whose previous state the store
//! carries per tick (see [`PollerState`]) — so samples AND
//! events from speculative ticks are recorded eagerly and truncated
//! again when a rollback rewinds past them, and everything at or below
//! the session's confirmed boundary is final.
//!
//! Each core gets its own poller (its own game variant's offsets — the
//! two sides of a crossplay pair are different ROMs), and a poll splits
//! along what the game's RAM actually holds. The battle SIM is
//! both-sided on every core — under lockstep each game simulates both
//! units, and `unit_owner` resolves slot to absolute player — so
//! [`CoreObs::units`] carries both players and the merge takes them from
//! player 0's core, arbitrarily but consistently (core 1's copy is the
//! same values; splicing one player from each core would assemble a
//! state neither game ever computed if they ever disagreed). LOCAL state
//! has no second copy to read: bn1–3 keep the custom screen as this
//! side's battle-mode handler value, so [`CoreObs::custom_self`] answers
//! for the polling core's own player only and the merge pairs the two
//! cores' answers. Chip-use events follow the same rule from the other
//! direction: core `p` reports player `p`'s uses only — bn1 records its
//! picks per console and a peer's are nowhere in the other's RAM, and
//! on the games whose sim carries both, each core answering for its own
//! player is what keeps a use from being reported twice.
//!
//! Round-start and verdict traps live on core 0 only, for the same
//! reason — but MATCH-END anchors live on both cores: each game exits
//! the link session through its own path, and on a one-sided decline
//! only the decliner's game exits (the other waits at its menu forever —
//! a link cable has no detach signal), so whichever core leaves first is
//! the match end.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// How a finished round came out, in **absolute** player terms; hosts
/// reorient by local player index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    P0Win,
    P1Win,
    Draw,
}

/// One player's unit in the battle sim, as one core sees it. Every field
/// here comes out of the shared simulation, so both cores of a pair read
/// the same values at a settled tick — new per-player battle readings
/// belong in here.
#[derive(Clone, Copy, Debug)]
pub struct UnitObs {
    /// In-battle HP.
    pub hp: u16,
    /// In-battle max HP (the battle screen's low-HP colour is under a
    /// quarter of it).
    pub max_hp: u16,
    /// HP Bug: its level (0 none, 1-4) and the drain's step counter
    /// (1 HP every 30/20/15/10 battle steps by level, never below 1).
    /// For the spectating list, not the analysis.
    pub hp_bug: u8,
    pub hp_bug_counter: u8,
    /// The tile the unit stands on, `(x, y)`, 1-based over the whole
    /// field: x 1..=6 left to right (columns 1-3 are the left player's
    /// side), y 1..=3 top to bottom. Where the unit IS — a move in
    /// flight reads as its origin until it lands.
    pub tile: (u8, u8),
}

/// One core's view of one simulated tick — the LEVELS half of a game's
/// reporting. Edges go through the [`EventSink`] instead.
#[derive(Clone, Copy, Debug)]
pub struct CoreObs {
    /// Both players' units, absolute player order.
    pub units: [UnitObs; 2],
    /// Whether **this core's own player** has the custom (chip-select)
    /// screen open — the one reading a game may only know for its local
    /// side (bn1–3), hence the per-core shape.
    pub custom_self: bool,
    /// This core's own player has pressed OK on the open custom screen
    /// (Star Force); false where a game doesn't say.
    pub custom_done_self: bool,
    /// This core's own player's gauge where the game has one it only
    /// knows for its local side (Star Force: the Noise Gauge, in tenths
    /// of a percent). For the spectating list, not the analysis.
    pub gauge_self: Option<u16>,
    /// The Custom Gauge is full: the Custom Screen can be opened (Star
    /// Force). For a live match's viewer, not the analysis.
    pub custom_ready: bool,
    /// The battle's turn as this core counts it (Star Force: up by one
    /// each time the Custom Screen opens; 0 before the first). For the
    /// spectating list, not the analysis.
    pub turn: u8,
}

/// One edge report, as a game hands it to the [`EventSink`]. Private:
/// the sink's methods are the reporting surface, and the store's
/// [`Event`]s are the reading one.
#[derive(Clone, Copy, Debug)]
enum Report {
    RoundStarted,
    RoundOutcome(Outcome),
    MatchEnded,
    MatchAborted,
    ChipUsed { player: usize, chip: u16 },
    ConsoleView(ConsoleView),
}

/// Where every edge-triggered report lands, whoever detects it: the
/// primer traps (the mgba families' round/verdict/match-end anchors)
/// and the pollers (chip fires; the DS engine's poll-derived lifecycle)
/// share one sink per pair. Reports queue — several may fire in one
/// tick — until the tick's [`Telemetry::observe`] drains them, stamping
/// each with the tick; rollback truncation plus deterministic re-firing
/// keep the record consistent with the current timeline.
///
/// A report queued during PRIMING (round 1 starts before the session on
/// most families — priming runs until the battle is live) is drained by
/// [`Telemetry::new`] into a baseline event at tick 0, which no rewind
/// can truncate.
///
/// Firings are host-side signals only — they never touch core state, so
/// they can't perturb the simulation.
#[derive(Clone, Default)]
pub struct EventSink {
    queue: Arc<Mutex<Vec<Report>>>,
    /// Whether anyone reads [`ConsoleView`]s
    /// ([`Store::want_console_views`]): off, none is queued, so the
    /// pairs whose stores are never drained of them (display, viewer,
    /// stats) pay nothing.
    views: Arc<AtomicBool>,
}

impl EventSink {
    pub fn new() -> Self {
        Self::default()
    }

    /// The game's battle-start routine completed: a round is live.
    pub fn round_started(&self) {
        self.queue.lock().unwrap().push(Report::RoundStarted);
    }

    /// The game's own result-deciding code path ran (the win/loss/judge
    /// sites) — the standing verdict for the round in progress. The
    /// verdict is stamped onto the round when it closes; there is
    /// deliberately no HP-based fallback, so a round with no announced
    /// verdict reports `None`.
    pub fn round_outcome(&self, outcome: Outcome) {
        self.queue.lock().unwrap().push(Report::RoundOutcome(outcome));
    }

    /// The game's own match-end path ran — the players left the battle
    /// loop for good.
    pub fn match_ended(&self) {
        self.queue.lock().unwrap().push(Report::MatchEnded);
    }

    /// The players abandoned the match before any battle: the game's
    /// own pre-battle exit path ran (bn6 random battle's rank-select
    /// cancel is the one reporter). Lands as the store's
    /// [`aborted`](Store::aborted) latch, not a tick-stamped event —
    /// there is no round record for it to annotate, and the host reads
    /// it as a session-end signal, not telemetry.
    pub fn match_aborted(&self) {
        self.queue.lock().unwrap().push(Report::MatchAborted);
    }

    /// `player` used chip `chip` this tick. Report only for the
    /// reporting core's OWN player — on the games whose sim carries both
    /// players' chips, each core answering for its own player is what
    /// keeps a use from landing twice.
    pub fn chip_used(&self, player: usize, chip: u16) {
        self.queue.lock().unwrap().push(Report::ChipUsed { player, chip });
    }

    /// Whether [`console_view`](Self::console_view) reports are wanted:
    /// a reporter checks it first and skips its reads when not.
    pub fn wants_views(&self) -> bool {
        self.views.load(Ordering::Relaxed)
    }

    /// Console `seat` (0 is player 1's) started its battle frame `frame`
    /// seeing the fight as `view`: see [`ConsoleView`]. Dropped unless
    /// [`wants_views`](Self::wants_views).
    pub fn console_view(&self, seat: u8, frame: u32, view: u64) {
        if self.wants_views() {
            self.queue
                .lock()
                .unwrap()
                .push(Report::ConsoleView(ConsoleView { seat, frame, view }));
        }
    }

    fn take(&self) -> Vec<Report> {
        std::mem::take(&mut self.queue.lock().unwrap())
    }
}

/// The per-game reader for one core of the pair: polls one tick's worth
/// of battle LEVELS out of that game's RAM, and pushes any EDGES it
/// detects while reading into `events`. Implementations live in the
/// gamesupport crates and must never write game memory.
///
/// A poller runs on speculative ticks and again on their re-simulation,
/// so everything it does must be a pure function of (its cross-tick
/// state, the core's state) — and that state must rewind when the
/// engine does, or re-simulated ticks would re-detect edges from
/// speculated history. [`PollerState`] is that contract, and it is why
/// a poller must be [`Clone`]: a poller's whole self IS its cross-tick
/// state, so the collector snapshots one by cloning it and rewinds by
/// cloning back, with nothing to write per game and no field a game can
/// forget to cover.
///
/// `round` is how many rounds the collector has seen start (its store's
/// own count, itself rollback-consistent) — trackers use it to scope
/// their per-round state without any reset call reaching into them.
///
/// Returns `None` when this game has no live battle state to read
/// (menus, the round intro before unit init).
pub trait CorePoller<Core>: PollerState {
    fn poll(&mut self, core: &mut Core, events: &EventSink, round: u32) -> Option<CoreObs>;
}

/// Rollback for a poller, by cloning it. Blanket over every
/// `Clone + Send` poller — a game writes `#[derive(Clone)]` and is
/// done. The collector holds the clones type-erased, so a [`Store`]
/// never learns what console (let alone what game) it belongs to.
pub trait PollerState: Send {
    fn capture(&self) -> PollerSnapshot;
    fn restore(&mut self, snapshot: &PollerSnapshot);
}

impl<T: Clone + Send + 'static> PollerState for T {
    fn capture(&self) -> PollerSnapshot {
        PollerSnapshot(Box::new(self.clone()))
    }

    fn restore(&mut self, snapshot: &PollerSnapshot) {
        *self = snapshot
            .0
            .downcast_ref::<T>()
            .expect("a poller is only ever restored from its own snapshots")
            .clone();
    }
}

/// One poller's state at one tick, opaque to the collector: it only
/// ever records these and hands them back to the poller they came from.
pub struct PollerSnapshot(Box<dyn std::any::Any + Send>);

/// Any stateless `FnMut` over a core is a poller — game support without
/// edges to report hands back a plain closure reading its RAM offsets.
impl<Core, F: FnMut(&mut Core) -> Option<CoreObs> + Clone + Send + 'static> CorePoller<Core> for F {
    fn poll(&mut self, core: &mut Core, _events: &EventSink, _round: u32) -> Option<CoreObs> {
        self(core)
    }
}

/// Both players' merged observation for one simulated tick: the shared
/// sim's units from player 0's core, per-player custom flags from each
/// side's own core. Absolute player order.
#[derive(Clone, Copy, Debug)]
pub struct BattleObs {
    pub units: [UnitObs; 2],
    pub custom: [bool; 2],
    /// Each player's [`CoreObs::custom_done_self`].
    pub custom_done: [bool; 2],
    /// Each player's [`CoreObs::gauge_self`].
    pub gauge: [Option<u16>; 2],
    /// [`CoreObs::custom_ready`], from player 0's core.
    pub custom_ready: bool,
    /// [`CoreObs::turn`], from player 0's core.
    pub turn: u8,
}

/// A tick-stamped event, as the store records it. Lifecycle events are
/// synthesized from the games' reports (an `Ended` closes the open
/// round, carrying the last verdict announced inside it); chip uses are
/// recorded as reported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// The game's battle-start routine completed for a round.
    RoundStarted,
    /// A round closed, at the next round's start or at the match end —
    /// there is no separate teardown report, because nothing reads a
    /// round's contents between its last sample and whichever of those
    /// arrives (the games stop producing samples and chip fires the
    /// moment their battle struct dies). Carries the verdict the game's
    /// own result code path announced during the round
    /// ([`EventSink::round_outcome`]), `None` if none fired.
    RoundEnded { outcome: Option<Outcome> },
    /// The game's own match-end path ran: the match is over. Always
    /// preceded by the final round's `RoundEnded`.
    MatchEnded,
    /// `player` (absolute) used chip `chip`. Only within an open,
    /// undecided round — chip motion on the result screens and the
    /// between-rounds interlude (where the older families' battle
    /// structs stay stale-live) is teardown, not play.
    ChipUsed { player: usize, chip: u16 },
}

/// One console's view of the fight at the start of one battle frame, for
/// checking the pair's two consoles against each other
/// ([`crate::split::SplitCheck`]). Each console of a pair runs the whole
/// battle for both players, so for the same frame both must see the
/// same thing; when they don't, the pair has split and is showing two
/// different fights. A tick-stamped record like the samples, truncated
/// on rewind; read through [`Store::take_views_through`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConsoleView {
    /// The console: 0 is player 1's (the host's), 1 is player 2's.
    pub seat: u8,
    /// The game's own number for the battle frame, the same on both
    /// consoles for the same frame wherever in the tick each runs it
    /// (Star Force 3: the input feed's stamp, `round << 16 | frame`).
    pub frame: u32,
    /// What the console sees, in absolute player order, opaque here
    /// (Star Force 3: player 1's `lane << 16 | HP` in the high half,
    /// player 2's in the low half).
    pub view: u64,
}

/// The revocable telemetry buffers, shared between the engine-owned
/// observer and the host via [`TelemetryHandle`]. Under a mutex because
/// the observer writes it from inside `session.advance` (on the engine
/// thread) while the host reads it between advances.
#[derive(Default)]
pub struct Store {
    /// In-battle samples, tick ascending, dense within a round.
    samples: Vec<(u32, BattleObs)>,
    /// Events, tick ascending. Never drained — a match only has a
    /// handful of lifecycle entries plus its chip uses, and
    /// [`on_rewind`](Telemetry::on_rewind) re-derives the open-round
    /// state from this history, so consuming it would corrupt that
    /// derivation. [`take_through`](Store::take_through) hands out
    /// clones past a cursor instead.
    events: Vec<(u32, Event)>,
    /// How many leading `events` entries [`take_through`](Store::take_through) has already
    /// handed out.
    events_drained: usize,
    /// Whether a round is open (a `RoundStarted` without a closing
    /// `RoundEnded`).
    round_open: bool,
    /// Tick the open round started at (0 for the priming baseline).
    round_started_at: u32,
    /// The games' announced verdicts, tick-stamped for revocation. Read
    /// — never consumed — at round close (the last report inside the
    /// closing round wins); a rewound close must be able to re-read
    /// them, so pruning would race the rollback horizon. A handful of
    /// entries per match.
    outcome_reports: Vec<(u32, Outcome)>,
    /// The pollers as they stood after each tick, opaque to this store
    /// — the ring that makes stateful edge detection
    /// rollback-transparent: a rewind to tick T hands the pollers back
    /// exactly the state they held after T, so the re-simulation
    /// re-detects exactly what the first pass did. Truncated with
    /// everything else on rewind; pruned below the confirmed boundary
    /// on drain (a rewind can never reach below it).
    poller_states: Vec<(u32, [PollerSnapshot; 2])>,
    /// The players abandoned the match before any battle
    /// ([`EventSink::match_aborted`]). A set-once host-side latch, not
    /// a tick-stamped event, and deliberately NOT truncated by
    /// [`on_rewind`](Telemetry::on_rewind): the exit is caused by a
    /// button press EDGE, and the input predictor (repeat-last) can
    /// only extend held state — a press edge is always a received,
    /// confirmed input — so a simulated exit can never be rolled back
    /// away; re-simulation re-fires the same report.
    aborted: bool,
    /// The consoles' [`ConsoleView`]s, tick ascending, while
    /// [`want_console_views`](Store::want_console_views) is on.
    /// Truncated on rewind like the samples, drained by
    /// [`take_views_through`](Store::take_views_through).
    views: Vec<(u32, ConsoleView)>,
    /// The pair's [`EventSink`]'s switch for them.
    views_wanted: Arc<AtomicBool>,
}

impl Store {
    /// All standing samples, tick ascending. Ticks above the session's
    /// confirmed boundary are still speculative.
    pub fn samples(&self) -> &[(u32, BattleObs)] {
        &self.samples
    }

    /// All standing events, tick ascending. Same speculation caveat as
    /// [`samples`](Store::samples).
    pub fn events(&self) -> &[(u32, Event)] {
        &self.events
    }

    /// Whether the players abandoned the match before any battle — see
    /// the field. Readable the moment the exit is simulated (no
    /// confirmation wait); the host ends the session on it.
    pub fn aborted(&self) -> bool {
        self.aborted
    }

    /// Hand out every sample and event at or below `tick` (a confirmed
    /// boundary) not handed out before: they are final. Samples are
    /// physically drained (they're the bulk, and nothing re-derives
    /// from them); events are cloned past a cursor — the event history
    /// must survive for [`on_rewind`](Telemetry::on_rewind)'s
    /// open-round re-derivation.
    pub fn take_through(&mut self, tick: u32) -> (Vec<(u32, BattleObs)>, Vec<(u32, Event)>) {
        let s = self.samples.partition_point(|(t, _)| *t <= tick);
        let e = self
            .events
            .partition_point(|(t, _)| *t <= tick)
            .max(self.events_drained);
        let events = self.events[self.events_drained..e].to_vec();
        self.events_drained = e;
        // Poller states below the confirmed boundary can never be
        // restored again (a rewind can't reach below it) — keep the
        // boundary entry itself, a rewind can land exactly there.
        let p = self.poller_states.partition_point(|(t, _)| *t < tick);
        self.poller_states.drain(..p);
        (self.samples.drain(..s).collect(), events)
    }

    /// Have the pair report its consoles' [`ConsoleView`]s from here on
    /// (or stop). Whoever turns them on drains them with
    /// [`take_views_through`](Store::take_views_through), or they pile
    /// up.
    pub fn want_console_views(&self, on: bool) {
        self.views_wanted.store(on, Ordering::Relaxed);
    }

    /// Hand out every [`ConsoleView`] reported at or below `tick` (a
    /// confirmed boundary) not handed out before: they are final.
    pub fn take_views_through(&mut self, tick: u32) -> Vec<(u32, ConsoleView)> {
        let v = self.views.partition_point(|(t, _)| *t <= tick);
        self.views.drain(..v).collect()
    }

    /// Close the open round, if any, stamping the last verdict the
    /// game's result code announced inside it (`None` if none fired —
    /// there is deliberately no HP-based inference).
    fn close_round(&mut self, tick: u32) {
        if self.round_open {
            let started_at = self.round_started_at;
            let outcome = self
                .outcome_reports
                .iter()
                .rev()
                .find(|(t, _)| *t >= started_at)
                .map(|(_, o)| *o);
            self.events.push((tick, Event::RoundEnded { outcome }));
            self.round_open = false;
        }
    }

    /// Whether the open round's verdict was announced BEFORE `tick` —
    /// the gate that stops samples and chip events once the battle is
    /// decided: what follows is result screens and the rematch
    /// conversation, whose battle structs linger stale-live on the older
    /// families. The verdict tick's own readings still record (the KO
    /// frame's HP drop). Derived from `outcome_reports`, so rewind
    /// truncation + re-fire keep it rollback-deterministic.
    fn decided(&self, tick: u32) -> bool {
        self.outcome_reports
            .iter()
            .rev()
            .any(|&(t, _)| t >= self.round_started_at && t < tick)
    }
}

/// A host-side handle to the shared telemetry [`Store`].
pub type TelemetryHandle = std::sync::Arc<std::sync::Mutex<Store>>;

/// The tick observer that turns a pair of [`CorePoller`]s plus the
/// shared [`EventSink`] into revocable telemetry in a shared [`Store`]:
/// dense per-tick samples plus tick-stamped events, both truncated on
/// rewind.
pub struct Telemetry<Core> {
    pollers: [Box<dyn CorePoller<Core>>; 2],
    events: EventSink,
    store: TelemetryHandle,
    /// Rounds seen start so far (the baseline included) — handed to the
    /// pollers so their trackers can scope per-round state. Recomputed
    /// from the event history on rewind, like everything else.
    rounds: u32,
    /// The pollers as they were handed over, for a rewind to before the
    /// first observation: the store's ring starts at tick 1, and this
    /// is what sits under it.
    fresh: [PollerSnapshot; 2],
}

impl<Core> Telemetry<Core> {
    /// Read one console's battle state. Engines call this per core —
    /// a link hands out one core at a time, so the two reads cannot
    /// share a borrow.
    pub fn poll(&mut self, player: usize, core: &mut Core) -> Option<CoreObs> {
        self.pollers[player].poll(core, &self.events, self.rounds)
    }

    /// Fold one tick's readings into the store: merge the levels,
    /// drain the sink's edge reports and stamp them with the tick.
    /// Everything from here on is the same arithmetic for any console.
    pub fn observe(&mut self, obs0: Option<CoreObs>, obs1: Option<CoreObs>, tick: u32) {
        let obs = match (obs0, obs1) {
            (Some(c0), Some(c1)) => Some(BattleObs {
                // The sim's own readings come from player 0's core; the
                // per-core custom answers pair up.
                units: c0.units,
                custom: [c0.custom_self, c1.custom_self],
                custom_done: [c0.custom_done_self, c1.custom_done_self],
                gauge: [c0.gauge_self, c1.gauge_self],
                custom_ready: c0.custom_ready,
                turn: c0.turn,
            }),
            _ => None,
        };

        let reports = self.events.take();
        let mut store = self.store.lock().unwrap();
        // Reports process by kind, not arrival order — the one order
        // that composes when several fire in one tick: the verdict
        // lands before the close that reads it, chip uses belong to the
        // round that was live when they fired (so they precede any
        // close), a start closes the previous round, and the match end
        // comes last.
        for r in &reports {
            if let Report::RoundOutcome(outcome) = r {
                store.outcome_reports.push((tick, *outcome));
            }
        }
        for r in &reports {
            if let Report::ChipUsed { player, chip } = r {
                if store.round_open && !store.decided(tick) {
                    store.events.push((
                        tick,
                        Event::ChipUsed {
                            player: *player,
                            chip: *chip,
                        },
                    ));
                }
            }
        }
        if reports.iter().any(|r| matches!(r, Report::RoundStarted)) {
            store.close_round(tick);
            store.events.push((tick, Event::RoundStarted));
            store.round_open = true;
            store.round_started_at = tick;
            self.rounds += 1;
        }
        if reports.iter().any(|r| matches!(r, Report::MatchEnded)) {
            // Match-end anchors live on BOTH cores (either game leaving
            // the link session ends the match - on a one-sided decline
            // only the decliner's game exits; the other waits at its
            // menu for a peer that isn't coming back). When both games
            // do exit (mutual decline), the second core's firing lands a
            // few ticks after the first - the event history (never
            // drained) dedups it, and rewind truncation keeps the check
            // timeline-consistent.
            if !store.events.iter().any(|(_, e)| matches!(e, Event::MatchEnded)) {
                store.close_round(tick);
                store.events.push((tick, Event::MatchEnded));
            }
        }
        if reports.iter().any(|r| matches!(r, Report::MatchAborted)) {
            store.aborted = true;
        }
        // Console views are frame records, whatever the round state:
        // the check pairs them up by frame, not by tick.
        for r in &reports {
            if let Report::ConsoleView(view) = r {
                store.views.push((tick, *view));
            }
        }
        if store.round_open && !store.decided(tick) {
            if let Some(obs) = obs {
                store.samples.push((tick, obs));
            }
        }
        store
            .poller_states
            .push((tick, [self.pollers[0].capture(), self.pollers[1].capture()]));
    }

    /// Revoke everything an engine speculated past `tick`. Called when
    /// a rollback discards work: also engine-neutral.
    pub fn on_rewind(&mut self, tick: u32) {
        let mut store = self.store.lock().unwrap();
        let s = store.samples.partition_point(|(t, _)| *t <= tick);
        store.samples.truncate(s);
        let v = store.views.partition_point(|(t, _)| *t <= tick);
        store.views.truncate(v);
        // A rewind can never reach below the confirmed boundary, and
        // only confirmed events are handed out - the clamp just keeps
        // the drain cursor coherent if that invariant ever slips.
        let e = store
            .events
            .partition_point(|(t, _)| *t <= tick)
            .max(store.events_drained);
        store.events.truncate(e);
        let r = store.outcome_reports.partition_point(|(t, _)| *t <= tick);
        store.outcome_reports.truncate(r);
        // Re-derive the open-round state and the round count at the
        // rewind point from the surviving event tail; the re-simulation
        // re-fires whatever the truncation dropped. (The sink's queue is
        // always empty at a rewind - every tick's reports are drained by
        // its own observe.)
        match store
            .events
            .iter()
            .rev()
            .find(|(_, e)| !matches!(e, Event::ChipUsed { .. }))
        {
            Some(&(t, Event::RoundStarted)) => {
                store.round_open = true;
                store.round_started_at = t;
            }
            _ => {
                store.round_open = false;
            }
        }
        self.rounds = store
            .events
            .iter()
            .filter(|(_, e)| matches!(e, Event::RoundStarted))
            .count() as u32;
        // Hand the pollers back the edge-detection state they held
        // after the restored tick, so re-simulated ticks re-detect
        // exactly what the first pass did.
        let p = store.poller_states.partition_point(|(t, _)| *t <= tick);
        store.poller_states.truncate(p);
        let states = store.poller_states.last().map(|(_, s)| s).unwrap_or(&self.fresh);
        for (poller, s) in self.pollers.iter_mut().zip(states) {
            poller.restore(s);
        }
    }

    /// `pollers[i]` reads core `i` (player `i`'s game); `events` is the
    /// sink the pair's traps and pollers report into. Returns the
    /// observer (hand to the engine's link) and a handle onto the
    /// shared store for the host to read.
    ///
    /// A round start queued during priming (round 1 begins before the
    /// session on most families) becomes a baseline `RoundStarted` at
    /// tick 0 here — rewinds can't reach below tick 0, so it can never
    /// be truncated (nor would its trap re-fire if it were). Any other
    /// report queued by the walk is boot noise and is dropped with the
    /// drain.
    pub fn new(pollers: [Box<dyn CorePoller<Core>>; 2], events: EventSink) -> (Self, TelemetryHandle) {
        let store: TelemetryHandle = Default::default();
        store.lock().unwrap().views_wanted = events.views.clone();
        let mut rounds = 0;
        if events.take().iter().any(|r| matches!(r, Report::RoundStarted)) {
            let mut s = store.lock().unwrap();
            s.events.push((0, Event::RoundStarted));
            s.round_open = true;
            s.round_started_at = 0;
            rounds = 1;
        }
        (
            Telemetry {
                fresh: [pollers[0].capture(), pollers[1].capture()],
                pollers,
                events,
                store: store.clone(),
                rounds,
            },
            store,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pair of stateless pollers over no console at all: only the
    /// sink's reports reach the store.
    fn pair() -> (EventSink, Telemetry<()>, TelemetryHandle) {
        let sink = EventSink::new();
        let poller = || -> Box<dyn CorePoller<()>> { Box::new(|_: &mut ()| None::<CoreObs>) };
        let (telemetry, store) = Telemetry::new([poller(), poller()], sink.clone());
        (sink, telemetry, store)
    }

    fn view(seat: u8, frame: u32) -> ConsoleView {
        ConsoleView { seat, frame, view: frame as u64 }
    }

    #[test]
    fn console_views_are_dropped_until_the_store_wants_them() {
        let (sink, mut telemetry, store) = pair();
        assert!(!sink.wants_views());
        sink.console_view(0, 1, 1);
        telemetry.observe(None, None, 0);
        assert!(store.lock().unwrap().take_views_through(u32::MAX).is_empty());
        // The store's switch is the pair's sink's, clones included: the
        // walk's traps hold clones.
        store.lock().unwrap().want_console_views(true);
        let trap_sink = sink.clone();
        assert!(trap_sink.wants_views());
        trap_sink.console_view(1, 2, 2);
        telemetry.observe(None, None, 1);
        assert_eq!(store.lock().unwrap().take_views_through(u32::MAX), vec![(1, view(1, 2))]);
        store.lock().unwrap().want_console_views(false);
        assert!(!trap_sink.wants_views());
        trap_sink.console_view(1, 3, 3);
        telemetry.observe(None, None, 2);
        assert!(store.lock().unwrap().take_views_through(u32::MAX).is_empty());
    }

    #[test]
    fn console_views_drain_through_a_tick_and_rewind_past_it() {
        let (sink, mut telemetry, store) = pair();
        store.lock().unwrap().want_console_views(true);
        for tick in 0..6 {
            sink.console_view((tick & 1) as u8, 100 + tick, (100 + tick) as u64);
            telemetry.observe(None, None, tick);
        }
        // Through tick 1: ticks 0 and 1, once.
        assert_eq!(
            store.lock().unwrap().take_views_through(1),
            vec![(0, view(0, 100)), (1, view(1, 101))]
        );
        assert!(store.lock().unwrap().take_views_through(1).is_empty());
        // A rollback to after tick 3 revokes ticks 4 and 5; the
        // re-simulation's views replace them.
        telemetry.on_rewind(3);
        sink.console_view(0, 204, 204);
        telemetry.observe(None, None, 4);
        assert_eq!(
            store.lock().unwrap().take_views_through(u32::MAX),
            vec![(2, view(0, 102)), (3, view(1, 103)), (4, view(0, 204))]
        );
    }
}
