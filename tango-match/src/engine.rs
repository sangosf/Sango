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
    snapshot: Snapshot,
    tick: u32,
    /// What the session's audio ring had published at save time, so a
    /// load knows how much its speculation voiced past this point. Not
    /// part of the snapshot itself: audio is playback state, and no
    /// savestate carries it.
    audio_mark: u64,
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
        let mut link = self.link.lock().unwrap();
        // The tick at `render_from` is the one before the presented one:
        // it draws only what the presented tick shows from it (a DS's 3D).
        let render_from = self.render_from.load(Ordering::Relaxed);
        let render = self.live_tick + 1 >= render_from;
        let prep = self.live_tick + 1 == render_from;
        let screens = self.displayed_screens.load(Ordering::Relaxed);
        for player in 0..2 {
            let mut side = link.side(player);
            side.set_render(render && self.visible[player].load(Ordering::Relaxed));
            side.set_render_prep(prep);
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
        let started = web_time::Instant::now();
        let mut link = self.link.lock().unwrap();
        let state = SnapshotAt {
            audio_mark: self.audio.as_ref().map_or(0, |a| a.produced()),
            snapshot: link.snapshot(self.pool.pop())?,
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
        let started = web_time::Instant::now();
        let mut link = self.link.lock().unwrap();
        link.restore(&state.snapshot)?;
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
        // A rollback hands back every state past the one it restores and
        // re-saves as many: with only two kept, the rest were dropped and
        // the re-saves allocated (and fully copied) fresh 12 MB buffers.
        // Ten covers the deepest rollbacks a match sees in practice; each
        // kept buffer is one more state's memory held for the session.
        if self.pool.len() < 10 {
            self.pool.push(state.snapshot);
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

/// Where a [`Match::advance_with`] poll feeds the peer's inputs that
/// landed while the advance simulates.
pub struct Arrivals<'a, 'b> {
    inner: &'a mut getgud::Arrivals<'b, HostInput>,
    link: &'a Arc<Mutex<dyn Link>>,
}

impl Arrivals<'_, '_> {
    /// Feed one remote input packet, in tick order: exactly
    /// [`Match::add_remote_input`], sanitized the same way.
    pub fn add_remote_input(&mut self, input: HostInput, tick_advantage: i16) {
        let input = self.link.lock().unwrap().sanitize(input);
        self.inner.add_remote_input(0, input, tick_advantage);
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
}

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
        assert!(local_player < 2);
        let link: Arc<Mutex<dyn Link>> = Arc::new(Mutex::new(link));
        let visible = Arc::new([AtomicBool::new(local_player == 0), AtomicBool::new(local_player == 1)]);
        let render_from = Arc::new(AtomicU32::new(0));
        let displayed_screens = Arc::new(AtomicU8::new(u8::MAX));
        let audio_seat = Arc::new(std::sync::atomic::AtomicUsize::new(local_player));
        let audio = audio.map(|into| crate::audio::Pump::new(into, audio_seat.clone()));
        let work = Arc::new(Mutex::new(Work::default()));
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
        self.advance_with(input, |_| {})
    }

    /// [`advance`](Self::advance), taking the peer's inputs that land
    /// while it simulates: `poll` feeds them to the [`Arrivals`] it is
    /// handed, the way [`add_remote_input`](Self::add_remote_input) does
    /// between ticks. A rollback re-steps the rows they confirm (up to
    /// the present target) with the rest under the save it takes anyway,
    /// instead of speculating them and, on a wrong guess, rolling back
    /// again next tick. Everything settles exactly as if they had been
    /// fed before the call (see [`getgud::Session::advance_with`]); `poll`
    /// is called at least once, and again while it feeds any.
    pub fn advance_with(
        &mut self,
        input: TickInput,
        mut poll: impl FnMut(&mut Arrivals<'_, '_>),
    ) -> Result<Advance, crate::Error> {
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
        let link = &self.link;
        let getgud::Advance { confirmed, .. } = self.inner.advance_with(input.input, |inner| {
            poll(&mut Arrivals { inner, link });
        })?;
        let confirmed_inputs = confirmed
            .into_iter()
            .map(|row| player_inputs(local_player, row.local, &row.remotes))
            .collect();
        self.last_rollback_depth = self.inner.last_misprediction_depth();
        Ok(Advance { confirmed_inputs })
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
        let link = self.link.lock().unwrap();
        link.encode_snapshot(&state.snapshot).map(|b| (self.inner.settled_tick(), b))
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

    /// See [`Side::jit_active`](crate::Side::jit_active), for the local
    /// console.
    pub fn jit_active(&mut self) -> Option<bool> {
        let player = self.local_player;
        self.with_link(|link| link.side(player).jit_active())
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
