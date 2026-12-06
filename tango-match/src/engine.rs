//! The rollback loop, once, for every engine.
//!
//! Both peers run the *same* pair of consoles, and the only true inputs
//! are the two players' pads: everything on the wire between the
//! consoles is derived deterministically. So each frame a peer feeds its
//! own input in, predicts the remote's, and simulates ahead; when a
//! prediction turns out wrong it restores the last settled snapshot and
//! re-simulates.
//!
//! None of that reasoning is about a console. It needs a pair that
//! ticks, snapshots and restores — which is exactly [`Link`] — so it
//! lives here rather than being written once per emulator. [`Match`] is
//! the whole host-facing surface: a `Game` registration's backend hands
//! one back, and the host drives it without ever learning which
//! emulator is underneath.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use crate::link::{Link, Snapshot};
use crate::HostInput;

/// A snapshot tagged with the tick it was taken at, so a load that
/// targets where the pair already sits can skip the restore.
struct SnapshotAt {
    /// Filled when the save has run: at once on a pair the session
    /// drives itself, and whenever the simulation thread gets to it on a
    /// pipelined match ([`Match::new_pipelined`]).
    slot: Arc<Slot>,
    tick: u32,
    /// What the session's audio ring had published at save time, so a
    /// load knows how much its speculation voiced past this point. Not
    /// part of the snapshot itself: audio is playback state, and no
    /// savestate carries it.
    audio_mark: u64,
}

/// Where a save lands. A pipelined match's session asks for a save
/// long before its simulation thread has caught up to take it, so the
/// state it keeps is this promise; everything that reads the bytes
/// (a restore, a spectator export, the presenter catching up) waits
/// for it, and in practice it is long since filled when they do.
struct Slot {
    snap: Mutex<Option<Snapshot>>,
    filled: std::sync::Condvar,
    /// Set once the snapshot is in (or the save failed, `snap` staying
    /// `None`): the presenter's cheap "is it there yet".
    done: AtomicBool,
}

impl Slot {
    fn empty() -> Arc<Slot> {
        Arc::new(Slot {
            snap: Mutex::new(None),
            filled: std::sync::Condvar::new(),
            done: AtomicBool::new(false),
        })
    }

    fn with(snapshot: Snapshot) -> Arc<Slot> {
        let slot = Slot::empty();
        slot.fill(Some(snapshot));
        slot
    }

    fn fill(&self, snapshot: Option<Snapshot>) {
        *self.snap.lock().unwrap() = snapshot;
        self.done.store(true, Ordering::Release);
        self.filled.notify_all();
    }

    fn ready(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    /// The snapshot, once the save has run. `None` inside the guard if
    /// it failed.
    fn wait(&self) -> std::sync::MutexGuard<'_, Option<Snapshot>> {
        let mut guard = self.snap.lock().unwrap();
        while !self.done.load(Ordering::Acquire) {
            guard = self.filled.wait(guard).unwrap();
        }
        guard
    }
}

fn lost_save() -> crate::Error {
    crate::Error::Backend("a snapshot the simulation thread was to take failed".into())
}

/// What a pipelined match's simulation thread is asked to do, in the
/// order the session asked for it.
enum Cmd {
    /// A tick, and which seats draw it: the ones on screen, as on the
    /// presenter. A console that stepped dark leaves something in its
    /// state that a console drawing on from it shows wrongly for a few
    /// frames (found by comparing against the one-pair loop; not
    /// pinned down further), so the session's pair draws what the
    /// presenter will, off the frame's critical path.
    Step([HostInput; 2], [bool; 2], u8),
    Save(Arc<Slot>, Option<Snapshot>),
    Load(Arc<Slot>),
}

/// One thing the session did during an advance, as the presenter reads
/// it afterwards: which ticks were stepped with what, where it rewound.
#[derive(Clone, Copy)]
enum Done {
    /// Stepped to `tick` (the state after it) with these inputs.
    Step { tick: u32, inputs: [HostInput; 2] },
    /// Rewound to the state at `tick`.
    Load { tick: u32 },
}

/// The pipelined session's bookkeeping, shared between the world (on
/// the session's side) and the [`Match`] that presents.
#[derive(Default)]
struct Pipe {
    /// This advance's steps and rewinds, in order.
    log: Vec<Done>,
    /// The tick the session's timeline stands at.
    tick: u32,
    /// The inputs of each tick of the current timeline, by the tick they
    /// lead to, as far back as the presenter could want them.
    rows: std::collections::VecDeque<(u32, [HostInput; 2])>,
    /// The current timeline's recent saves, by tick. Weak: a save the
    /// session has retired is no use to anyone, and holding it would
    /// keep its buffers from going back to the pool.
    saves: std::collections::VecDeque<(u32, std::sync::Weak<Slot>)>,
}

impl Pipe {
    fn row(&self, tick: u32) -> Option<[HostInput; 2]> {
        self.rows.iter().rev().find(|(t, _)| *t == tick).map(|(_, i)| *i)
    }
}

/// The simulation thread's side of a pipelined match: the session's
/// pair, run in the order the session asked, never drawn and never
/// heard.
struct Sim {
    tx: std::sync::mpsc::Sender<Cmd>,
    pipe: Arc<Mutex<Pipe>>,
    /// The first thing the thread failed at, which the next advance
    /// reports.
    failed: Arc<Mutex<Option<String>>>,
}

fn run_sim(link: Arc<Mutex<dyn Link>>, rx: std::sync::mpsc::Receiver<Cmd>, work: Arc<Mutex<Work>>, failed: Arc<Mutex<Option<String>>>) {
    while let Ok(cmd) = rx.recv() {
        let broken = failed.lock().unwrap().is_some();
        let started = web_time::Instant::now();
        match cmd {
            Cmd::Step(inputs, render, screens) => {
                if broken {
                    continue;
                }
                let mut link = link.lock().unwrap();
                for seat in 0..2 {
                    let mut side = link.side(seat);
                    side.set_render(render[seat]);
                    side.set_displayed_screens(screens);
                }
                link.tick(inputs);
                // Nobody listens to this pair: what it voiced goes.
                crate::audio::drop_link_audio(&mut *link);
                drop(link);
                let mut w = work.lock().unwrap();
                let w = &mut *w;
                Work::note(&mut w.steps, &mut w.step_us, &mut w.step_max_us, started);
            }
            Cmd::Save(slot, recycled) => {
                if broken {
                    slot.fill(None);
                    continue;
                }
                let snap = link.lock().unwrap().snapshot(recycled);
                match snap {
                    Ok(snap) => slot.fill(Some(snap)),
                    Err(e) => {
                        *failed.lock().unwrap() = Some(e.to_string());
                        slot.fill(None);
                    }
                }
                let mut w = work.lock().unwrap();
                let w = &mut *w;
                Work::note(&mut w.saves, &mut w.save_us, &mut w.save_max_us, started);
            }
            Cmd::Load(slot) => {
                if broken {
                    continue;
                }
                let guard = slot.wait();
                let result = match guard.as_ref() {
                    Some(snap) => link.lock().unwrap().restore(snap).map_err(|e| e.to_string()),
                    None => Err(lost_save().to_string()),
                };
                drop(guard);
                if let Err(e) = result {
                    *failed.lock().unwrap() = Some(e);
                }
                let mut w = work.lock().unwrap();
                let w = &mut *w;
                Work::note(&mut w.loads, &mut w.load_us, &mut w.load_max_us, started);
            }
        }
    }
}

/// What the simulation spent, by kind, since a host last asked
/// ([`Match::take_work`]): pair steps, snapshots taken and snapshots
/// restored, each with its count, summed time and longest one. A
/// rollback is a restore followed by steps and snapshots, so this is
/// where a slow tick's time went.
#[derive(Clone, Copy, Debug, Default)]
pub struct Work {
    pub steps: u32,
    pub step_us: u64,
    pub step_max_us: u64,
    /// The steps above that drew a frame (the rest are rollback
    /// re-simulation nobody sees), and their summed time.
    pub drawn_steps: u32,
    pub drawn_step_us: u64,
    pub saves: u32,
    pub save_us: u64,
    pub save_max_us: u64,
    pub loads: u32,
    pub load_us: u64,
    pub load_max_us: u64,
    /// Pipelined matches ([`Match::new_pipelined`]): the times the
    /// presenter took the session's state over after running on a
    /// prediction, and what that cost (the restore and the steps after).
    pub syncs: u32,
    pub sync_us: u64,
    /// Ticks the presenter showed its own prediction while the session
    /// was still re-simulating.
    pub ahead_ticks: u32,
    /// Times it had to wait for the session instead (too long ahead),
    /// and how long.
    pub waits: u32,
    pub wait_us: u64,
}

impl Work {
    fn note(count: &mut u32, sum: &mut u64, max: &mut u64, since: web_time::Instant) {
        let us = since.elapsed().as_micros() as u64;
        *count += 1;
        *sum += us;
        *max = (*max).max(us);
    }
}

/// The [`getgud::World`] over a linked pair.
struct World {
    /// Shared with the [`Match`], which hands it to a host
    /// ([`Match::take_work`]).
    work: Arc<Mutex<Work>>,
    /// Shared with the [`Match`], which hands it out for video, audio
    /// and RAM readout while the session simulates.
    link: Arc<Mutex<dyn Link>>,
    live_tick: u32,
    local_player: usize,
    /// Snapshots the engine has retired, kept for their allocations —
    /// a rollback session retires one nearly every tick and they run to
    /// megabytes.
    pool: Vec<Snapshot>,
    /// Which seats the host displays — the local one, until something
    /// like training turns the remote back on. Shared with the
    /// [`Match`] so that can happen mid-session.
    visible: Arc<[AtomicBool; 2]>,
    /// Which screens the host actually puts in front of someone, as a
    /// mask over the composition order. All of them until a host says
    /// otherwise; shared with the [`Match`] because an arrangement
    /// setting can change mid-session.
    displayed_screens: Arc<AtomicU8>,
    /// First tick of the current advance whose frame could reach the
    /// screen. Ticks below it are rollback re-simulation: nobody ever
    /// sees their frames, so nobody draws them.
    render_from: Arc<AtomicU32>,
    /// Where this pair's sound goes, once a host has asked for any
    /// ([`Match::play_audio`]). Pumped at the end of every step, while
    /// the link is still in hand — the one moment its lock is certainly
    /// free, which is what a sound callback could never count on.
    audio: Option<crate::audio::Pump>,
    /// Pipelined: the thread this world's work goes to.
    sim: Option<Sim>,
}

/// Put getgud's local/remote-slot input view into Tango's absolute player
/// order.
fn player_inputs(local_player: usize, local: HostInput, remotes: &[HostInput]) -> [HostInput; 2] {
    debug_assert_eq!(remotes.len(), 1);
    let mut inputs = [local; 2];
    inputs[local_player] = local;
    inputs[1 - local_player] = remotes[0];
    inputs
}

impl getgud::World for World {
    type Input = HostInput;
    type State = SnapshotAt;
    type Error = crate::Error;

    fn step(&mut self, local: &HostInput, remotes: &[HostInput]) -> Result<(), crate::Error> {
        let started = web_time::Instant::now();
        let inputs = player_inputs(self.local_player, *local, remotes);
        if let Some(sim) = &self.sim {
            let render = [0, 1].map(|seat| self.visible[seat].load(Ordering::Relaxed));
            let screens = self.displayed_screens.load(Ordering::Relaxed);
            let _ = sim.tx.send(Cmd::Step(inputs, render, screens));
            self.live_tick += 1;
            let mut pipe = sim.pipe.lock().unwrap();
            pipe.log.push(Done::Step {
                tick: self.live_tick,
                inputs,
            });
            pipe.tick = self.live_tick;
            let tick = self.live_tick;
            pipe.rows.retain(|(t, _)| *t < tick);
            pipe.rows.push_back((tick, inputs));
            while pipe.rows.len() > 64 {
                pipe.rows.pop_front();
            }
            return Ok(());
        }
        let mut link = self.link.lock().unwrap();
        let render = self.live_tick + 1 >= self.render_from.load(Ordering::Relaxed);
        let screens = self.displayed_screens.load(Ordering::Relaxed);
        for player in 0..2 {
            let mut side = link.side(player);
            side.set_render(render && self.visible[player].load(Ordering::Relaxed));
            side.set_displayed_screens(screens);
        }
        link.tick(inputs);
        // Straight after the tick, with the link still in hand: this is
        // the one moment its lock is certainly free, and audio that does
        // not cross here waits behind it for as long as the drive loop
        // stays busy.
        if let Some(audio) = self.audio.as_mut() {
            audio.pump(&mut *link);
        }
        self.live_tick += 1;
        drop(link);
        let mut w = self.work.lock().unwrap();
        let w = &mut *w;
        if render {
            w.drawn_steps += 1;
            w.drawn_step_us += started.elapsed().as_micros() as u64;
        }
        Work::note(&mut w.steps, &mut w.step_us, &mut w.step_max_us, started);
        Ok(())
    }

    fn save(&mut self) -> Result<SnapshotAt, crate::Error> {
        if let Some(sim) = &self.sim {
            let slot = Slot::empty();
            let _ = sim.tx.send(Cmd::Save(slot.clone(), self.pool.pop()));
            let mut pipe = sim.pipe.lock().unwrap();
            let tick = self.live_tick;
            pipe.saves.retain(|(t, _)| *t < tick);
            pipe.saves.push_back((tick, Arc::downgrade(&slot)));
            while pipe.saves.len() > 16 {
                pipe.saves.pop_front();
            }
            return Ok(SnapshotAt {
                slot,
                tick,
                audio_mark: 0,
            });
        }
        let started = web_time::Instant::now();
        let mut link = self.link.lock().unwrap();
        let state = SnapshotAt {
            audio_mark: self.audio.as_ref().map_or(0, |a| a.produced()),
            slot: Slot::with(link.snapshot(self.pool.pop())?),
            tick: self.live_tick,
        };
        drop(link);
        let mut w = self.work.lock().unwrap();
        let w = &mut *w;
        Work::note(&mut w.saves, &mut w.save_us, &mut w.save_max_us, started);
        Ok(state)
    }

    fn load(&mut self, state: &SnapshotAt) -> Result<(), crate::Error> {
        // getgud loads only to move the pair: never the snapshot of the
        // tick it is parked at, except after an error, when the pair may be
        // part-way through a tick and has to be restored wherever it is.
        if let Some(sim) = &self.sim {
            let _ = sim.tx.send(Cmd::Load(state.slot.clone()));
            self.live_tick = state.tick;
            let mut pipe = sim.pipe.lock().unwrap();
            pipe.log.push(Done::Load { tick: state.tick });
            pipe.tick = state.tick;
            // Everything past the rewind belongs to the timeline it
            // leaves.
            pipe.saves.retain(|(t, _)| *t <= state.tick);
            return Ok(());
        }
        let started = web_time::Instant::now();
        let mut link = self.link.lock().unwrap();
        link.restore(state.slot.wait().as_ref().ok_or_else(lost_save)?)?;
        // The restore does not reach the audio the speculation voiced —
        // no savestate carries a frontend's buffer — so that comes back
        // by hand, or the re-simulation queues the same span a second
        // time.
        if let Some(audio) = self.audio.as_mut() {
            audio.revoke_to(state.audio_mark);
        }
        self.live_tick = state.tick;
        drop(link);
        let mut w = self.work.lock().unwrap();
        let w = &mut *w;
        Work::note(&mut w.loads, &mut w.load_us, &mut w.load_max_us, started);
        Ok(())
    }

    fn recycle(&mut self, state: SnapshotAt) {
        // Two deep covers the settled state plus the one replacing it.
        // A save still on its way (or one the presenter is reading) is
        // let go instead.
        if self.pool.len() < 2 {
            if let Ok(slot) = Arc::try_unwrap(state.slot) {
                if let Some(snapshot) = slot.snap.into_inner().unwrap() {
                    self.pool.push(snapshot);
                }
            }
        }
    }

    /// Repeat-last: a held button is far likelier to persist than to
    /// change on any given frame.
    fn predict(&self, last_remote: &HostInput) -> HostInput {
        *last_remote
    }
}

/// One tick's local input, ready for the wire before the simulation
/// runs: [`Match::prepare`] makes it, the host ships it to the peer, and
/// [`Match::advance`] applies it. Only `prepare` builds one, so what the
/// peer receives is always what this side simulates.
pub struct TickInput {
    tick: u32,
    input: HostInput,
    tick_advantage: i16,
}

impl TickInput {
    /// Sequence number of this input on the transport.
    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// The input as the engine applies it — sanitized through the link,
    /// so both peers feed their consoles identical values.
    pub fn input(&self) -> HostInput {
        self.input
    }

    /// This side's clock-sync hint to send beside the input.
    pub fn tick_advantage(&self) -> i16 {
        self.tick_advantage
    }
}

/// Everything produced by one [`Match::advance`] call.
pub struct Advance {
    /// Input rows that joined the authoritative settled state during this
    /// advance, in absolute player order and tick order.
    pub confirmed_inputs: Vec<[HostInput; 2]>,
}

/// A running two-player rollback match on any engine — the unified
/// session surface a host drives, one virtual call per tick into the
/// [`Link`] underneath.
pub struct Match {
    inner: getgud::Session<World>,
    link: Arc<Mutex<dyn Link>>,
    local_player: usize,
    visible: Arc<[AtomicBool; 2]>,
    /// See the world's copy: which screens are actually presented,
    /// live so an arrangement setting takes effect mid-session.
    displayed_screens: Arc<AtomicU8>,
    render_from: Arc<AtomicU32>,
    /// See [`Work`].
    work: Arc<Mutex<Work>>,
    /// How deep the last [`advance`](Match::advance) rolled back, kept
    /// because that is the only moment it is knowable and a host reads
    /// it on its own schedule.
    last_rollback_depth: u32,
    /// Which seat the host is listening to, shared with the world's
    /// pump. An atomic rather than a constructor argument because a host
    /// can move the sound mid-session (training's side swap) and the
    /// pump reads it every tick.
    audio_seat: Arc<std::sync::atomic::AtomicUsize>,
    /// The telemetry this match publishes, when its engine reads any —
    /// installed by the backend that wired the link's pollers up.
    telemetry: Option<crate::telemetry::TelemetryHandle>,
    /// Pipelined ([`new_pipelined`](Match::new_pipelined)): the pair on
    /// screen, which `link` then is, following the session's.
    presenter: Option<Presenter>,
}

/// A pipelined match's second pair: the one on screen and in the
/// speakers. While the session's pair only steps forward it takes the
/// same steps, so the two are the same machine; when the session
/// rewinds, this one carries on from its own prediction instead of
/// waiting for the re-simulation, then takes the session's state over
/// once that has caught up.
struct Presenter {
    pipe: Arc<Mutex<Pipe>>,
    /// The tick this pair's state is the end of.
    tick: u32,
    /// Whether it is the session's own timeline (otherwise it runs on a
    /// prediction the session has since thrown away).
    with_session: bool,
    /// Ticks shown since it left the session's timeline.
    ahead_for: u32,
    audio: Option<crate::audio::Pump>,
}

/// How long the presenter may show its own prediction before it waits
/// for the session instead: what a stall used to be, as a fallback for
/// input changes too frequent for the session to ever catch up.
const MAX_AHEAD: u32 = 12;

/// How far short of the target the presenter takes the session's state
/// over: two ticks, because the picture a step shows was drawn by the
/// step before it (and its 3D the one before that), and nothing the
/// session's dark pair saves carries a picture. Restoring there and
/// drawing both steps puts exactly the old loop's frame on screen.
const SYNC_STEPS: u32 = 2;

impl Match {
    /// Start a match over an already-booted, already-primed pair.
    ///
    /// `audio` is where the pair's sound goes — the producing end of a
    /// [`channel`](crate::audio::channel) whose other end the host plays.
    /// `None` for a caller with nobody listening (the offline analysis
    /// passes, the probe harnesses), which leaves each console holding
    /// its own audio exactly as it did before.
    pub fn new<L: Link>(
        link: L,
        local_player: usize,
        present_delay: u32,
        audio: Option<crate::AudioIn>,
    ) -> Result<Self, crate::Error> {
        Self::assemble(Arc::new(Mutex::new(link)), None, local_player, present_delay, audio)
    }

    /// Start a match whose rollback re-simulation runs on a thread of
    /// its own, off the frame being shown.
    ///
    /// `session` is the pair the rollback session drives, as in
    /// [`new`](Match::new), and `presenter` a second pair of the same
    /// games, armed the same way (the game's simulation hooks) but with
    /// nothing reporting from it. The session's pair moves to the
    /// simulation thread and is never drawn; the presenter is what a
    /// host sees and hears. It steps along with the session, and when a
    /// late input makes the session rewind it keeps going on its own
    /// prediction for the tick or two the re-simulation takes, then
    /// takes the corrected state over. So a rollback no longer holds up
    /// the frame: it shows up, a little later, as the picture moving to
    /// where the corrected inputs put it, exactly as it would have.
    pub fn new_pipelined<L: Link>(
        session: L,
        presenter: L,
        local_player: usize,
        present_delay: u32,
        audio: Option<crate::AudioIn>,
    ) -> Result<Self, crate::Error> {
        Self::assemble(
            Arc::new(Mutex::new(session)),
            Some(Arc::new(Mutex::new(presenter))),
            local_player,
            present_delay,
            audio,
        )
    }

    fn assemble(
        link: Arc<Mutex<dyn Link>>,
        presenter: Option<Arc<Mutex<dyn Link>>>,
        local_player: usize,
        present_delay: u32,
        audio: Option<crate::AudioIn>,
    ) -> Result<Self, crate::Error> {
        assert!(local_player < 2);
        let visible = Arc::new([AtomicBool::new(local_player == 0), AtomicBool::new(local_player == 1)]);
        let render_from = Arc::new(AtomicU32::new(0));
        let displayed_screens = Arc::new(AtomicU8::new(u8::MAX));
        let audio_seat = Arc::new(std::sync::atomic::AtomicUsize::new(local_player));
        let audio = audio.map(|into| crate::audio::Pump::new(into, audio_seat.clone()));
        let work = Arc::new(Mutex::new(Work::default()));
        // Pipelined: the session's pair goes to a thread of its own, dark
        // and silent, and the sound comes from the presenter.
        let (sim, presenter_audio, audio) = match &presenter {
            Some(_) => {
                {
                    let mut truth = link.lock().unwrap();
                    crate::audio::drop_link_audio(&mut *truth);
                }
                let pipe = Arc::new(Mutex::new(Pipe::default()));
                let (tx, rx) = std::sync::mpsc::channel();
                let failed = Arc::new(Mutex::new(None));
                {
                    let (truth, work, failed) = (link.clone(), work.clone(), failed.clone());
                    std::thread::Builder::new()
                        .name("match-sim".into())
                        .spawn(move || run_sim(truth, rx, work, failed))
                        .map_err(|e| crate::Error::Backend(Box::new(e)))?;
                }
                (Some(Sim { tx, pipe, failed }), audio, None)
            }
            None => (None, None, audio),
        };
        let pipe = sim.as_ref().map(|sim| sim.pipe.clone());
        let mut world = World {
            work: work.clone(),
            link: link.clone(),
            live_tick: 0,
            local_player,
            pool: Vec::new(),
            visible: visible.clone(),
            displayed_screens: displayed_screens.clone(),
            render_from: render_from.clone(),
            audio,
            sim,
        };
        // The priming walk ran on these consoles and left whatever it
        // voiced sitting in their buffers. Nobody wants to hear a menu
        // walk, so the session opens by throwing it away rather than
        // publishing it as tick 1's production.
        if let Some(audio) = world.audio.as_mut() {
            audio.discard(&mut *link.lock().unwrap());
        }
        let initial_state = {
            use getgud::World as _;
            world.save()?
        };
        let (link, presenter) = match (presenter, pipe) {
            (Some(shown), Some(pipe)) => {
                {
                    // The same machine as the session's: its opening
                    // state, and none of the walk's sound.
                    let start = initial_state.slot.wait();
                    let mut shown = shown.lock().unwrap();
                    shown.restore(start.as_ref().ok_or_else(lost_save)?)?;
                    crate::audio::drop_link_audio(&mut *shown);
                    // One save of its own, thrown away: an engine that
                    // learns what to watch from its first save (melonDS
                    // does) then restores the session's states at the
                    // price of a copy, not a walk of its whole memory.
                    drop(shown.snapshot(None)?);
                }
                (
                    shown,
                    Some(Presenter {
                        pipe,
                        tick: initial_state.tick,
                        with_session: true,
                        ahead_for: 0,
                        audio: presenter_audio,
                    }),
                )
            }
            _ => (link, None),
        };
        Ok(Match {
            inner: getgud::Session::new(getgud::SessionParams {
                present_delay,
                initial_remotes: vec![Default::default()],
                initial_state,
                world,
            }),
            link,
            local_player,
            visible,
            displayed_screens,
            render_from,
            work,
            last_rollback_depth: 0,
            audio_seat,
            telemetry: None,
            presenter,
        })
    }

    /// Install the telemetry handle this match publishes. Factory-side:
    /// the pollers themselves live inside the engine's link, wired up
    /// before the match started; this is just where a host finds the
    /// shared store.
    pub fn set_telemetry(&mut self, telemetry: crate::telemetry::TelemetryHandle) {
        self.telemetry = Some(telemetry);
    }

    /// Ready this tick's local input for the wire. No simulation runs,
    /// so a host can send it before [`advance`](Self::advance) spends
    /// the tick simulating — time the packet waits behind the advance
    /// is latency the peer's prediction has to cover.
    ///
    /// Call it after this tick's remote input has been fed in. Both
    /// halves of the packet are read before the advance enqueues the
    /// input: the tick is this input's own index, and the advantage must
    /// match the skew the peer will read against it (afterward the
    /// just-enqueued input biases it up by one).
    pub fn prepare(&self, local: HostInput) -> TickInput {
        TickInput {
            tick: self.inner.local_frontier(),
            input: self.link.lock().unwrap().sanitize(local),
            tick_advantage: self.inner.local_tick_advantage(),
        }
    }

    /// Advance one frame with the local input [`prepare`](Self::prepare)
    /// readied: settle what the peer's arrivals confirm, rolling back on
    /// a misprediction, then speculate to the present target. Returns
    /// every input row this advance settled for replay/telemetry
    /// consumers.
    pub fn advance(&mut self, input: TickInput) -> Result<Advance, crate::Error> {
        assert_eq!(
            input.tick,
            self.inner.local_frontier(),
            "a TickInput belongs to the tick it was prepared on"
        );
        let tick = input.tick;
        // The simulation only ever reaches the present target — the
        // state after this input, `present_delay` ticks back. Everything
        // this advance re-simulates below the target is rollback replay
        // whose frames nobody sees, except the tick just before it: a DS
        // rasterizes the 3D layer a frame ahead (scanline 215 of the
        // frame before the one that shows it), so that tick has to draw
        // too or the presented frame's 3D comes out stale or black.
        self.render_from
            .store(tick.saturating_sub(self.inner.present_delay()), Ordering::Relaxed);
        let local_player = self.local_player;
        // The rows borrow the session: take what the host keeps of them
        // before asking it anything else.
        let getgud::Advance { confirmed, .. } = self.inner.advance(input.input)?;
        let confirmed_inputs = confirmed
            .into_iter()
            .map(|row| player_inputs(local_player, row.local, &row.remotes))
            .collect();
        self.last_rollback_depth = self.inner.last_misprediction_depth();
        if self.presenter.is_some() {
            if let Some(e) = self.inner.world().sim.as_ref().and_then(|sim| sim.failed.lock().unwrap().clone()) {
                return Err(crate::Error::Backend(e.into()));
            }
            self.present()?;
        }
        Ok(Advance { confirmed_inputs })
    }

    /// Bring the presenter to the tick this advance presents.
    ///
    /// Three ways. While it is on the session's timeline and the session
    /// only stepped forward, it takes the same steps. When the session
    /// rewound, or the presenter already left its timeline, it looks for
    /// a save of the session's current timeline one or two ticks short
    /// of the target that the simulation thread has already taken: if
    /// there is one it restores that and steps the rest of the way,
    /// back on the session's timeline. Otherwise it steps on from its
    /// own state with the session's newest inputs for those ticks, and
    /// tries again next tick, unless it has been doing that too long, in
    /// which case it waits for the session as the old loop always did.
    fn present(&mut self) -> Result<(), crate::Error> {
        let Some(p) = self.presenter.as_mut() else {
            return Ok(());
        };
        let (log, end) = {
            let mut pipe = p.pipe.lock().unwrap();
            (std::mem::take(&mut pipe.log), pipe.tick)
        };
        let rewound = log.iter().any(|d| matches!(d, Done::Load { .. }));
        let render_from = self.render_from.load(Ordering::Relaxed);
        let screens = self.displayed_screens.load(Ordering::Relaxed);
        let visible = [0, 1].map(|seat| self.visible[seat].load(Ordering::Relaxed));
        let mut link = self.link.lock().unwrap();
        let mut drawn = 0u32;
        let mut drawn_us = 0u64;
        let mut step = |link: &mut dyn Link, audio: &mut Option<crate::audio::Pump>, tick: u32, inputs: [HostInput; 2]| {
            let started = web_time::Instant::now();
            let render = tick >= render_from;
            for seat in 0..2 {
                let mut side = link.side(seat);
                side.set_render(render && visible[seat]);
                side.set_displayed_screens(screens);
            }
            link.tick(inputs);
            if let Some(audio) = audio.as_mut() {
                audio.pump(link);
            }
            drawn += 1;
            drawn_us += started.elapsed().as_micros() as u64;
        };

        if p.with_session && !rewound {
            for done in &log {
                if let Done::Step { tick, inputs } = *done {
                    step(&mut *link, &mut p.audio, tick, inputs);
                    p.tick = tick;
                }
            }
            drop(link);
            let mut w = self.work.lock().unwrap();
            w.drawn_steps += drawn;
            w.drawn_step_us += drawn_us;
            return Ok(());
        }
        p.with_session = false;

        // A save of the current timeline, `SYNC_STEPS` short of the
        // target and already taken, with the inputs from there on.
        let pick = |pipe: &Pipe, wait: bool| -> Option<(u32, Arc<Slot>, Vec<(u32, [HostInput; 2])>)> {
            let reach = if wait { end } else { SYNC_STEPS };
            for (tick, slot) in pipe.saves.iter().rev() {
                if *tick + SYNC_STEPS > end || *tick + reach < end {
                    continue;
                }
                let Some(slot) = slot.upgrade() else {
                    continue;
                };
                if !wait && !slot.ready() {
                    continue;
                }
                let rows: Option<Vec<_>> = (*tick + 1..=end).map(|t| pipe.row(t).map(|i| (t, i))).collect();
                if let Some(rows) = rows {
                    return Some((*tick, slot, rows));
                }
            }
            None
        };
        let mut waited = None;
        let mut found = pick(&p.pipe.lock().unwrap(), false);
        if found.is_none() && p.ahead_for >= MAX_AHEAD {
            let t = web_time::Instant::now();
            found = pick(&p.pipe.lock().unwrap(), true);
            if let Some((_, slot, _)) = &found {
                drop(slot.wait());
            }
            waited = Some(t.elapsed().as_micros() as u64);
        }
        let mut synced = None;
        match found {
            Some((_, slot, rows)) => {
                let t = web_time::Instant::now();
                {
                    let snap = slot.wait();
                    link.restore(snap.as_ref().ok_or_else(lost_save)?)?;
                }
                for (tick, inputs) in rows {
                    step(&mut *link, &mut p.audio, tick, inputs);
                }
                p.tick = end;
                p.with_session = true;
                p.ahead_for = 0;
                synced = Some(t.elapsed().as_micros() as u64);
            }
            None => {
                // On from its own state with the session's newest word on
                // those ticks' inputs.
                let rows: Vec<_> = {
                    let pipe = p.pipe.lock().unwrap();
                    (p.tick + 1..=end).filter_map(|t| pipe.row(t).map(|i| (t, i))).collect()
                };
                for (tick, inputs) in rows {
                    step(&mut *link, &mut p.audio, tick, inputs);
                    p.tick = tick;
                }
                p.ahead_for += 1;
            }
        }
        drop(link);
        let mut w = self.work.lock().unwrap();
        w.drawn_steps += drawn;
        w.drawn_step_us += drawn_us;
        if let Some(us) = synced {
            w.syncs += 1;
            w.sync_us += us;
        } else {
            w.ahead_ticks += 1;
        }
        if let Some(us) = waited {
            w.waits += 1;
            w.wait_us += us;
        }
        Ok(())
    }

    /// Whether the picture is the session's own state (pipelined
    /// matches; always for the others): what a check comparing the two
    /// loops frame by frame needs to know.
    pub fn presenting_session(&self) -> bool {
        self.presenter.as_ref().map_or(true, |p| p.with_session)
    }

    /// What the simulation spent since the last call ([`Work`]), and
    /// start counting afresh.
    pub fn take_work(&self) -> Work {
        std::mem::take(&mut *self.work.lock().unwrap())
    }

    /// The session's settled state, the one built only from confirmed
    /// input rows (rollback keeps it to rewind to), as the link's own
    /// bytes ([`Link::encode_snapshot`]), with the tick it is poised at:
    /// exactly the state a replay of the confirmed rows reaches there,
    /// which a spectator can start from. A copy of the pair state (about
    /// 15 MB, a few ms); `None` if this engine can't encode its states.
    pub fn export_settled(&self) -> Option<(u32, Vec<u8>)> {
        let state = self.inner.settled_state();
        let snapshot = state.slot.wait();
        let link = self.link.lock().unwrap();
        link.encode_snapshot(snapshot.as_ref()?).map(|b| (self.inner.settled_tick(), b))
    }

    /// Feed one remote input packet, in tick order. Sanitized on the
    /// way in exactly as local input is, so a peer whose packet says
    /// more than the console can express still lands both simulations
    /// on the same value.
    pub fn add_remote_input(&mut self, input: HostInput, tick_advantage: i16) {
        let input = self.link.lock().unwrap().sanitize(input);
        self.inner.add_remote_input(0, input, tick_advantage);
    }

    /// The local console's display, RGBA8 in the backend's
    /// [`screen_layout`](crate::Backend::screen_layout) order.
    pub fn frame(&mut self) -> Option<Vec<u8>> {
        let player = self.local_player;
        self.with_link(|link| link.side(player).frame())
    }

    /// See [`Side::set_display_renderer`](crate::Side::set_display_renderer),
    /// for the local console (the one presented).
    pub fn set_display_renderer(&mut self, renderer: crate::DisplayRenderer) -> bool {
        let player = self.local_player;
        self.with_link(|link| link.side(player).set_display_renderer(renderer))
    }

    /// [`frame`](Self::frame) at the display renderer's resolution.
    pub fn frame_scaled(&mut self) -> Option<(u32, Vec<u8>)> {
        let player = self.local_player;
        self.with_link(|link| link.side(player).frame_scaled())
    }

    /// [`frame_scaled`](Self::frame_scaled) into `out`, reusing it
    /// ([`Side::frame_scaled_into`](crate::Side::frame_scaled_into)).
    pub fn frame_scaled_into(&mut self, out: &mut Vec<u8>) -> Option<u32> {
        let player = self.local_player;
        self.with_link(|link| link.side(player).frame_scaled_into(out))
    }

    /// See [`Side::frame_scaled_shared`](crate::Side::frame_scaled_shared).
    pub fn frame_scaled_shared(&mut self, spare: &mut Vec<u8>) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        let player = self.local_player;
        self.with_link(|link| link.side(player).frame_scaled_shared(spare))
    }

    /// See [`Side::main_engine_upper`](crate::Side::main_engine_upper),
    /// for the local console.
    pub fn main_engine_upper(&mut self) -> Option<bool> {
        let player = self.local_player;
        self.with_link(|link| link.side(player).main_engine_upper())
    }

    /// One seat's display, RGBA8, for a host showing more than the
    /// local side. `None` unless [`render_seats`](Self::render_seats)
    /// asked for that seat to be drawn.
    pub fn seat_frame(&mut self, player: usize) -> Option<Vec<u8>> {
        self.with_link(|link| link.side(player).frame())
    }

    /// Present only these screens from here on, as a mask over the
    /// composition order: what the host has actually arranged to show,
    /// which is the cart's own screen selection narrowed by whatever the
    /// user picked. A console composes nothing for a screen left out.
    ///
    /// Live, so an arrangement setting changed mid-session takes effect on
    /// the next tick, and it changes nothing about the match itself (see
    /// [`Side::set_displayed_screens`]).
    pub fn set_displayed_screens(&self, screens: u8) {
        self.displayed_screens.store(screens, Ordering::Relaxed);
    }

    /// Draw every seat, not just the local one.
    pub fn render_seats(&mut self) {
        for seat in &*self.visible {
            seat.store(true, Ordering::Relaxed);
        }
        self.with_link(|link| {
            for player in 0..2 {
                link.side(player).set_render(true);
            }
        });
    }

    /// Play this seat from now on — training's side swap, which moves
    /// the sound to whichever console the player took over. Takes effect
    /// on the next tick, and drops what the seat being left had queued:
    /// that audio belongs to a perspective the listener has gone from.
    pub fn listen_to(&self, seat: usize) {
        self.audio_seat.store(seat & 1, Ordering::Relaxed);
    }

    /// The telemetry this match publishes, if its engine reads any.
    pub fn telemetry(&self) -> Option<&crate::telemetry::TelemetryHandle> {
        self.telemetry.as_ref()
    }

    /// Run `f` against the live pair — video, audio and RAM readout.
    /// The pair is parked at the newest simulated tick. Do not tick or
    /// restore it behind the session's back.
    pub fn with_link<R>(&self, f: impl FnOnce(&mut dyn Link) -> R) -> R {
        f(&mut *self.link.lock().unwrap())
    }

    pub fn local_player(&self) -> usize {
        self.local_player
    }

    /// Clock-sync skew for the host's throttler; read before
    /// [`advance`](Self::advance).
    pub fn skew(&self) -> i32 {
        self.inner.skew()
    }

    /// How far speculation currently runs past what is settled, for the
    /// same governor.
    pub fn speculation_balance(&self) -> i32 {
        self.inner.speculation_balance()
    }

    /// Local inputs waiting on the peer. A full queue is what stalls a
    /// session when the peer goes quiet.
    pub fn local_queue_length(&self) -> usize {
        self.inner.local_queue_length()
    }

    /// Ticks the next [`advance`](Self::advance) could settle from
    /// input already buffered — nonzero means advancing drains the
    /// queue rather than only growing it.
    pub fn matchable(&self) -> usize {
        self.inner.matchable()
    }

    /// Ticks the host presents behind the simulation frontier.
    pub fn present_delay(&self) -> u32 {
        self.inner.present_delay()
    }

    pub fn set_present_delay(&mut self, present_delay: u32) {
        self.inner.set_present_delay(present_delay);
    }

    /// How deep the last advance's rollback went, 0 if none.
    pub fn last_rollback_depth(&self) -> u32 {
        self.last_rollback_depth
    }
}
