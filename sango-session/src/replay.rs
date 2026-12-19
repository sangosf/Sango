//! Replay playback session: a recording re-simulated on the game's own
//! engine ([`sango_match::Replay`]) behind a mutex, paced by a drive
//! thread, with a second pass racing ahead of the playhead for the
//! match statistics and the keyframes that make seeking cheap.
//!
//! Seeks are asynchronous: requests land on a
//! [`SeekController`](sango_match::seek::SeekController) and a
//! dedicated worker chases the newest target a slice at a time, so the
//! UI never blocks on catch-up emulation. What the player keeps to
//! serve those chases — keyframes, a rewind ring — is the player's
//! business; this session only says where to go and how much time it
//! may take getting there.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use sango_match::seek::SeekController;

use crate::local::Surfaces;

mod engine;
mod speed;
mod timing;
mod workers;
pub use engine::{analyze, ConfigError, EngineReplay};
use speed::SpeedControl;
use workers::Playhead;
pub use workers::{DriveWorker, Driver, PrefetchWorker, SeekWorker, Workers};

/// What the input display overlay reads off a replay: the recorded
/// input rows (read per tick, so a live match being spectated shows
/// its rows as they arrive), which seat is local, and the two sides'
/// nicknames for the chip captions.
struct InputDisplay {
    inputs: Arc<sango_match::ReplayInputs>,
    local_player: usize,
    nicknames: (String, String),
}

pub struct ReplaySession {
    game: &'static sango_gamesupport::Game,
    /// Header carried by the recording. Playback itself only needs a
    /// handful of these fields, but the host's viewer uses the full header
    /// to identify the replay without reopening the file or reaching back
    /// into its library index.
    metadata: sango_replay::Metadata,
    /// Inter-round seek-bar marks (see [`Self::round_boundaries`]):
    /// either handed in by a host that already had the recording's
    /// analysis, or discovered from telemetry by the prefetch pass as it
    /// runs.
    round_boundaries: Arc<Mutex<Vec<u32>>>,
    /// The recording's input rows; their count is the length of the
    /// replay, which grows while a live match is being spectated.
    /// Input display lookup data ([`Self::input_at`] /
    /// [`Self::nicknames`]). Boxed to keep this struct — and with it
    /// the `Session` enum — small, same as the PvP variant.
    input_display: Box<InputDisplay>,
    /// The console's screens, as the local game's engine presents them
    /// — what the surfaces below are sized for.
    layout: sango_match::ScreenLayout,
    /// This session's display, kept so [`Self::scrub_preview`] can blit
    /// snapshot framebuffers without going through the emulator at all.
    /// The PiP (a per-session toggle on the transport bar) carries the
    /// opponent's screen.
    surfaces: Surfaces,
    /// Whether the main screen shows the opponent's perspective instead
    /// of the local one — a per-session toggle on the transport bar. The
    /// PiP, when also on, carries the local screen so the two surfaces
    /// always show both sides.
    swap_perspective: Arc<AtomicBool>,
    /// The selected transport rate plus the custom-screen override that
    /// derives the effective drive/audio rate from it.
    speed: Arc<SpeedControl>,
    /// A live match's viewer: what each player keeps from spectators
    /// (here, their inputs while their Custom Screen is open).
    hiding: Option<Arc<sango_match::spectator::Hiding>>,
    /// The host's display renderer for the shown seat
    /// ([`DisplayRenderer::to_bits`](sango_match::DisplayRenderer::to_bits)),
    /// applied by the drive loop on its next tick.
    display_renderer: Arc<AtomicU32>,
    /// The inset's renderer changed since the main one was last handed
    /// over ([`crate::Session::set_pip_display_renderer`]).
    pip_changed: AtomicBool,
    /// The drive loop's presentation state, for redrawing a paused frame.
    perspective: Perspective,
    /// The playback machinery (pair, workers, seek state).
    engine: Engine,
}

/// Playback: the recording's pair behind a mutex, paced by a host
/// drive thread; the seek worker chases targets through the engine's
/// own captures, and the prefetch worker races a second simulation
/// ahead for keyframes, statistics and round marks.
struct Engine {
    /// Which pair core is the replay's local perspective.
    local_player: usize,
    /// Lock-free playhead mirror for UI reads.
    cursor: Arc<AtomicU32>,
    paused: Arc<crate::PauseGate>,
    /// The recording as the game's engine offers it: the pair below and
    /// the statistics pass share the captures they lay down.
    set: Arc<sango_match::ReplaySet>,
    playback: SharedPlayback,
    /// How far the stats pass has run, mirrored per slice by the
    /// prefetch worker for UI reads.
    prefetch_progress: Arc<AtomicU32>,
    seek: Arc<SeekController>,
    /// Cancels the loops the host is running, on Drop; whoever is
    /// running them notices on their next tick (and a host with threads
    /// joins them afterwards).
    cancel: Arc<AtomicBool>,
    /// Set once the display pair is up. The session exists from the
    /// moment it is built, but its pair is booted and primed on the
    /// drive loop's first tick — seconds of emulation on a DS-class
    /// game — and there is nothing to show until then, which is what
    /// [`is_booting`](ReplaySession::is_booting) lets the host say.
    booted: Arc<AtomicBool>,
    /// Why that boot failed, if it did: a recording whose games can't
    /// be walked back into their battle plays nothing at all, and the
    /// session stays up on a black frame with only this to show for it
    /// ([`prime_error`](ReplaySession::prime_error)).
    prime_error: Arc<Mutex<Option<sango_match::Error>>>,
    /// A jump the drive loop makes on its next tick (see
    /// [`ReplaySession::jump_to_raw_state`]).
    jump: Arc<Mutex<Option<(u32, Arc<Vec<u8>>)>>>,
    /// A live match's viewer, joining: nothing played or shown until
    /// the first snapshot is in ([`ReplaySession::release_live_hold`]).
    held: Arc<AtomicBool>,
    /// That viewer, from its first snapshot until it's caught up with the
    /// live match: since when (see [`Playhead::joining`]).
    joining: Arc<Mutex<Option<web_time::Instant>>>,
    /// The first tick shown after a jump (see [`Playhead::shown_from`]).
    shown_from: Arc<AtomicU32>,
    /// The display pair's captures, readable while a seek holds the pair
    /// for its whole walk (seconds, in a live match): the window's scrub
    /// previews read these and never wait on the pair.
    captures: Arc<Mutex<Option<sango_match::Captures>>>,
}

type SharedPlayback = Arc<Mutex<Option<sango_match::Replay>>>;

impl Drop for Engine {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // The engine's own flag, checked per tick deep inside the stats
        // pass and the priming walks (and it wakes a stats pass parked
        // on the display boot) — without it a host joining its workers
        // waits out whatever slice or boot is in flight.
        self.set.cancel();
        // Release a gate-parked drive loop so the host's join is prompt.
        self.paused.set(false);
        self.seek.shutdown();
    }
}

impl ReplaySession {
    /// Build a playback session for an SIO-engine replay
    /// ([`sango_replay::VERSION`]): one continuous run of pair
    /// ticks, re-simulated on a linearly-driven pair. Both sides must
    /// have replay support from their engine. Returns
    /// immediately — boot + priming (a second or two) happens on the
    /// drive thread, with a black frame and silence until it's up.
    /// Also returns the session's audio stream (the shown perspective's
    /// core at `sample_rate`, following the drive loop's pacing) for the
    /// host to route to its output.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        games: [&'static sango_gamesupport::Game; 2],
        roms: [Vec<u8>; 2],
        replay: Arc<sango_replay::Replay>,
        sample_rate: u32,
        show_pip: bool,
        // Whether the prefetch pass should also fold the match-stats
        // analysis, for a host that wants [`PrefetchWorker::preview`] and
        // [`PrefetchWorker::finished`].
        want_stats: bool,
        // The recording's round boundaries, when the host already had
        // its analysis (a stats sidecar) — the scrub bar draws them from
        // the first frame instead of waiting out a pass that would only
        // rediscover them. Empty otherwise, and the pass fills them in.
        round_boundaries: Vec<u32>,
    ) -> Result<(Self, Workers, crate::audio::Stream), crate::Error> {
        Self::build(games, roms, replay, None, sample_rate, show_pip, want_stats, round_boundaries)
    }

    /// A live match being spectated: `replay` carries its header (and
    /// any rows so far), `inputs` the rows, which the host keeps
    /// extending as they arrive ([`sango_match::ReplayInputs::extend`])
    /// and finishes when the match ends. Playback waits at the end of
    /// what has arrived instead of stopping. It plays forward only (a
    /// viewer joins from a snapshot and follows the match), so no
    /// keyframe pass runs and ticks aren't captured for seeking.
    pub fn new_live(
        games: [&'static sango_gamesupport::Game; 2],
        roms: [Vec<u8>; 2],
        replay: Arc<sango_replay::Replay>,
        inputs: Arc<sango_match::ReplayInputs>,
        sample_rate: u32,
        show_pip: bool,
        hiding: Arc<sango_match::spectator::Hiding>,
    ) -> Result<(Self, Workers, crate::audio::Stream), crate::Error> {
        Self::build(games, roms, replay, Some((inputs, hiding)), sample_rate, show_pip, false, Vec::new())
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        games: [&'static sango_gamesupport::Game; 2],
        roms: [Vec<u8>; 2],
        replay: Arc<sango_replay::Replay>,
        live: Option<(Arc<sango_match::ReplayInputs>, Arc<sango_match::spectator::Hiding>)>,
        sample_rate: u32,
        show_pip: bool,
        want_stats: bool,
        round_boundaries: Vec<u32>,
    ) -> Result<(Self, Workers, crate::audio::Stream), crate::Error> {
        let is_live = live.is_some();
        let (live, hiding) = live.unzip();
        let mut engine = EngineReplay::with_rows(games, roms, &replay, live)?;
        // A live match's viewer hides what each player keeps from
        // spectators (display and sound only, on this pair alone).
        engine.config.hiding = hiding.clone();
        let local_player = engine.config.local_player;
        let total_ticks = engine.total_ticks();

        // The engine gets a head start on the two pairs playback runs
        // (display + the keyframe pass's). The pairs boot lazily from
        // the host's tick loop, so by then the event loop has turned —
        // which is what a browser engine's worker startup needs.
        engine.backend.prepare(4);

        let nickname_of =
            |side: Option<&sango_replay::metadata::Side>| side.map(|s| s.nickname.clone()).unwrap_or_default();
        let input_display = Box::new(InputDisplay {
            inputs: engine.config.inputs.clone(),
            local_player,
            nicknames: (nickname_of(replay.local_side()), nickname_of(replay.remote_side())),
        });

        // The mode the recording was played in, which the re-primed
        // pair below walks back into and the pane is shaped by.
        let match_type = engine.config.match_type;
        let layout = engine
            .backend
            .screen_layout(sango_match::SessionMode::PvP { match_type });
        let surfaces = Surfaces::new(&layout, show_pip);
        let playback: SharedPlayback = Arc::new(Mutex::new(None));
        let cursor = Arc::new(AtomicU32::new(0));
        let paused = Arc::new(crate::PauseGate::new(false));
        let speed = Arc::new(SpeedControl::new(crate::local::Pacing::new(games[local_player])));
        let prefetch_progress = Arc::new(AtomicU32::new(0));
        // Inter-round marks. The recording holds none — where the rounds
        // fall is what the games' telemetry says on re-simulation — so
        // either the host handed in a finished analysis' boundaries or
        // the prefetch pass publishes them as it reaches them.
        let discover_marks = round_boundaries.is_empty();
        let round_marks = Arc::new(Mutex::new(round_boundaries));
        let seek = Arc::new(SeekController::new());
        let cancel = Arc::new(AtomicBool::new(false));
        let booted = Arc::new(AtomicBool::new(false));
        let prime_error = Arc::new(Mutex::new(None));
        let jump = Arc::new(Mutex::new(None));
        let held = Arc::new(AtomicBool::new(is_live));
        let joining = Arc::new(Mutex::new(None));
        let shown_from = Arc::new(AtomicU32::new(0));
        let captures = Arc::new(Mutex::new(None));
        let swap_perspective = Arc::new(AtomicBool::new(false));
        // Which seat is on screen and in the speakers. Kept as a number
        // rather than derived at each use, because the engine's audio
        // pull reads it per fill.
        let shown_seat = Arc::new(AtomicUsize::new(local_player));

        // The recording as the local game's engine offers it. Nothing
        // is simulated yet: the display pair boots on the drive worker,
        // and the prefetch worker's pass either reuses its primed first
        // state (parking until it lands) or — on an engine that can't
        // hand over a bare pair — walks its own prime concurrently.
        // The fold is also where round boundaries come from, so a
        // session that doesn't know them yet wants it even with no
        // host asking for the rest.
        engine.config.want_stats = want_stats || discover_marks;
        let set: Arc<sango_match::ReplaySet> = Arc::new(engine.backend.open_replay(engine.config)?);
        // The session's audio ring, made before the pair that feeds it
        // exists: the host binds the stream at construction, and the
        // ring simply reads empty — so the stream primes — through the
        // priming walk the boot runs.
        let (audio_in, audio_out) = crate::audio::ring();

        let display_renderer = Arc::new(AtomicU32::new(sango_match::DisplayRenderer::default().to_bits()));
        let pip_renderer = Arc::new(AtomicU32::new(sango_match::DisplayRenderer::default().to_bits()));
        let perspective = Perspective {
            shown_seat: shown_seat.clone(),
            displayed: Arc::new(AtomicUsize::new(local_player)),
            published_seat: Arc::new(AtomicUsize::new(local_player)),
            idle_hidden: is_live,
            rendering: Default::default(),
            surfaces: surfaces.clone(),
            swap_perspective: swap_perspective.clone(),
            local_player,
            display_renderer: display_renderer.clone(),
            pip_renderer: pip_renderer.clone(),
            redraw_gen: Default::default(),
            capture_shown: Default::default(),
            display_applied: Arc::new(Mutex::new([None; 2])),
            held_odd: Arc::new(AtomicU32::new(0)),
            native_size: layout.composite_size(),
            spare: Default::default(),
        };

        // Audio: play the shown perspective's core, following the drive
        // loop's pacing (see [`crate::audio::stream`]); a live match's
        // viewer at the set rate, as the players hear it.
        let audio = if is_live {
            speed.pacing().audio_stream_at_target(audio_out, sample_rate)
        } else {
            speed.pacing().audio_stream(audio_out, sample_rate)
        }
        .held_by(paused.clone())
        .dropped_while({
            // A seek still in flight, or one made since the last fill,
            // however fast it landed (a capture load takes a few ms; a
            // fill comes every ten or so).
            let seek = seek.clone();
            let seen = AtomicU32::new(seek.requests());
            move || {
                let now = seek.requests();
                seen.swap(now, Ordering::Relaxed) != now || seek.pending_target().is_some()
            }
        });

        // The three loops this session needs run. Which of them get
        // threads is the host's call: a desktop gives each one
        // ([`Workers::split`]), a browser ticks them in turn
        // ([`Workers::into_driver`]).
        let workers = Workers {
            drive: DriveWorker {
                playhead: Playhead {
                    set: set.clone(),
                    playback: playback.clone(),
                    cursor: cursor.clone(),
                    paused: paused.clone(),
                    cancel: cancel.clone(),
                    perspective: perspective.clone(),
                    audio: Mutex::new(Some(audio_in)),
                    seat: shown_seat.clone(),
                    booted: booted.clone(),
                    prime_error: prime_error.clone(),
                    speed: speed.clone(),
                    timing: Mutex::new(timing::TimingLog::open(prefetch_progress.clone(), total_ticks)),
                    hitches: Default::default(),
                    jump: jump.clone(),
                    held: held.clone(),
                    joining: joining.clone(),
                    shown_from: shown_from.clone(),
                    resync: AtomicBool::new(false),
                    live: is_live,
                    captures: captures.clone(),
                },
                speed: speed.clone(),
                paused: paused.clone(),
                cancel: cancel.clone(),
                booted: false,
                backend: engine.backend,
                settled_at: std::sync::atomic::AtomicU64::new(u64::MAX),
                seek: seek.clone(),
            },
            seek: SeekWorker {
                seek: seek.clone(),
                playback: playback.clone(),
                cursor: cursor.clone(),
                paused: paused.clone(),
                perspective: perspective.clone(),
                speed: speed.clone(),
            },
            prefetch: PrefetchWorker {
                set: set.clone(),
                round_marks: discover_marks.then(|| round_marks.clone()),
                progress: prefetch_progress.clone(),
                cancel: cancel.clone(),
                pass: None,
                finished: None,
                // A live match plays forward only: nothing to seek, so
                // no keyframes to lay.
                done: is_live,
            },
        };

        let session = Self {
            game: games[local_player],
            metadata: replay.metadata.clone(),
            round_boundaries: round_marks,
            input_display,
            layout,
            surfaces,
            swap_perspective,
            speed,
            hiding,
            display_renderer,
            pip_changed: AtomicBool::new(false),
            perspective: perspective.clone(),
            engine: Engine {
                local_player,
                cursor,
                paused,
                set,
                playback,
                prefetch_progress,
                seek,
                cancel,
                booted,
                prime_error,
                jump,
                held,
                joining,
                shown_from,
                captures,
            },
        };
        Ok((session, workers, audio))
    }

    /// Turn the auxiliary opponent surface on or off. While playing, it
    /// appears on the next published frame; on a paused replay it is
    /// re-blitted from the current frame's snapshot immediately. The host
    /// decides whether that surface is an inset or an equal second pane.
    pub fn set_opponent_visible(&self, visible: bool) {
        self.surfaces.set_pip_visible(visible);
        self.refresh_paused_frame();
    }

    /// [`set_opponent_visible`](Self::set_opponent_visible), only when it
    /// changes: what a live viewer's window says every repaint (its other
    /// console drawn while a view up or held back shows it).
    pub fn keep_opponent_visible(&self, visible: bool) {
        if self.surfaces.pip_visible() != visible {
            self.set_opponent_visible(visible);
        }
    }

    /// Whether the main screen shows the opponent's perspective — drives
    /// the transport bar toggle's lit state.
    pub fn swap_perspective(&self) -> bool {
        self.swap_perspective.load(Ordering::Relaxed)
    }

    /// Swap which perspective the main screen shows. Takes effect on
    /// the next published frame while playing, immediately while paused
    /// — like the PiP.
    pub fn toggle_swap_perspective(&self) {
        self.swap_perspective.fetch_xor(true, Ordering::Relaxed);
        self.refresh_paused_frame();
    }

    /// Re-blit the current frame's snapshot so a perspective toggle
    /// takes effect immediately on a paused replay — the frame callback
    /// won't run to repaint the surfaces until playback resumes.
    /// Reading the shadow's live video buffer instead would be wrong
    /// here: after a zero-frame seek landing the shadow core has loaded
    /// state but never run, so its buffer still holds pre-seek pixels.
    ///
    /// Nearest-within-2 rather than exact: a pause can land after the
    /// next frame's input was consumed but before that frame completed
    /// and published, leaving the playhead one tick ahead of both the
    /// displayed frame and the last capture — an exact lookup misses
    /// there (and the surfaces would silently stay stale, which is the
    /// bug this fixes). The bound keeps a genuine miss (the pre-round
    /// boot window, where no snapshots exist) from jumping the paused
    /// screen to some distant keyframe; those toggles just wait for the
    /// next published frame as before.
    fn refresh_paused_frame(&self) {
        if !self.is_paused() {
            return;
        }
        // A display renderer's picture can't come from a capture (it
        // holds the native one): draw the tick again instead.
        let native = sango_match::DisplayRenderer::default().to_bits();
        if self.display_renderer.load(Ordering::Relaxed) != native
            && self.perspective.redraw_paused(&self.engine.playback)
        {
            return;
        }
        let tick = self.current_tick();
        if let Some(snap) = self.nearest_snapshot(tick) {
            if snap.frame_index().abs_diff(tick) <= 2 {
                self.blit_snapshot(&snap);
            }
        }
    }

    pub fn is_paused(&self) -> bool {
        self.engine.paused.paused()
    }

    /// `true` until the display pair is booted and primed — the window
    /// between the session being built and its first frame, which is a
    /// priming walk long (seconds, on a DS-class game) and shows black
    /// and silent. Hosts put a notice over it; nothing else about the
    /// session is meaningful yet.
    pub fn is_booting(&self) -> bool {
        !self.engine.booted.load(Ordering::Acquire)
    }

    /// Why the boot failed, ready to show, or `None` while it is still
    /// running or has succeeded. A recording that can't be re-primed
    /// plays nothing at all, and this is the only thing left to tell
    /// the user about a session that will never show a frame.
    pub fn prime_error(&self) -> Option<String> {
        self.engine.prime_error.lock().unwrap().as_ref().map(|e| e.to_string())
    }

    /// The transport's selected base factor (1.0 = realtime). The
    /// effective rate may temporarily be higher while custom-screen
    /// fast-forwarding is active.
    pub fn speed(&self) -> f32 {
        self.speed.factor()
    }

    /// Whether the replay temporarily runs at least 2× while either
    /// player's custom screen is open.
    pub fn custom_screen_speedup(&self) -> bool {
        self.speed.custom_screen_speedup()
    }

    pub fn set_custom_screen_speedup(&self, enabled: bool) {
        self.speed.set_custom_screen_speedup(enabled);
    }

    /// Toggle playback between paused and running.
    pub fn set_paused(&self, paused: bool) {
        // Unpausing at end-of-stream is a no-op — the drive loop
        // re-pauses before running a frame.
        self.engine.paused.set(paused);
    }

    /// Playhead position on the seek bar: the recorded-frame index =
    /// cumulative input pairs consumed. Freezes during the input-less
    /// inter-round animation (so it rests on the round mark while it
    /// plays), and reaches `total_ticks` exactly when the replay finishes.
    pub fn current_tick(&self) -> u32 {
        self.engine.cursor.load(Ordering::Relaxed)
    }

    pub fn total_ticks(&self) -> u32 {
        self.input_display.inputs.len() as u32
    }

    /// Jump a live match's player to a turn-start snapshot (zstd bytes
    /// as the sending side makes them, see [`crate::pvp::snapshots`])
    /// taken at the start of input `frame`, and play on from there.
    /// `false` if the player isn't up yet or the snapshot doesn't
    /// unpack. Unpacks on the calling thread: a host with a window
    /// unpacks elsewhere and calls [`jump_to_raw_state`](Self::jump_to_raw_state).
    pub fn jump_to_state(&self, compressed: &[u8], frame: u32) -> bool {
        let Ok(raw) = crate::pvp::snapshots::decompress(compressed) else {
            return false;
        };
        self.jump_to_raw_state(Arc::new(raw), frame)
    }

    /// [`jump_to_state`](Self::jump_to_state) with the snapshot already
    /// unpacked. The drive loop makes the jump on its next tick (loading
    /// a whole pair's state takes milliseconds, not the window's to
    /// spend), so the playhead moves a tick later; `false` only if the
    /// player isn't up yet.
    ///
    /// A paused player's drive loop is parked, so that one jumps here
    /// and now.
    pub fn jump_to_raw_state(&self, raw: Arc<Vec<u8>>, frame: u32) -> bool {
        if self.is_booting() {
            return false;
        }
        *self.engine.jump.lock().unwrap() = Some((frame, raw));
        // A seek holding the pair: the jump stays queued for the drive
        // loop rather than the window waiting out the walk.
        if self.is_paused() {
            if let Ok(mut guard) = self.engine.playback.try_lock() {
                if let Some(pb) = guard.as_mut() {
                    workers::apply_jump(&self.engine.jump, &self.engine.cursor, &self.engine.shown_from, &self.perspective, pb, &self.engine.held);
                }
            }
        }
        true
    }

    /// Where a live match's viewer is in joining: waiting for its first
    /// snapshot, or catching up from it; `None` once it shows the match
    /// (or isn't a live viewer).
    pub fn live_joining(&self) -> Option<crate::Priming> {
        if let Some(since) = *self.engine.joining.lock().unwrap() {
            return Some(crate::Priming::LiveCatchingUp { since });
        }
        self.engine.held.load(Ordering::Relaxed).then_some(crate::Priming::LiveLoading)
    }

    /// A joining live viewer plays on with no snapshot to start from (none
    /// came): from the start, walking up to the live edge.
    pub fn release_live_hold(&self) {
        self.engine.held.store(false, Ordering::Relaxed);
    }

    /// Hold playback `ticks` behind a live match's edge: at the match's
    /// own speed, and faster during Custom Screens while behind it;
    /// `None` to stop (the viewer is looking around). The user's own
    /// speed setting is untouched.
    pub fn set_live_target(&self, ticks: Option<u32>) {
        self.speed.set_live_target(ticks.unwrap_or(0));
    }

    /// The live trim playback is running at (1 when not holding).
    pub fn live_trim(&self) -> f32 {
        self.speed.live_trim()
    }

    /// Behind a live match's target: catching up during Custom Screens,
    /// or waiting for the next one to.
    pub fn live_behind(&self) -> bool {
        self.speed.live_behind()
    }

    /// A live match being spectated: its rows are still arriving.
    pub fn is_live(&self) -> bool {
        !self.input_display.inputs.is_complete()
    }

    /// Caught up with a live match: the playhead is at the last row that
    /// has arrived, waiting for more.
    pub fn waiting_for_live(&self) -> bool {
        self.is_live() && self.current_tick() >= self.total_ticks()
    }

    /// The recorded (local, remote) joyflags behind the frame at
    /// `tick`. The playhead coordinate counts input pairs consumed,
    /// so the pair that produced tick `t` is index `t - 1`;
    /// all-released at tick 0, before anything has been consumed.
    /// While the playhead is frozen (the input-less inter-round
    /// animation), this holds the round's last pair.
    pub fn input_at(&self, tick: u32) -> (u16, u16) {
        let local = self.input_display.local_player;
        let keys = |player: usize| {
            self.row_at(player, tick)
                .map(|row| (row[player].keys & sango_match::keys::MASK) as u16)
                .unwrap_or(0)
        };
        (keys(local), keys(1 - local))
    }

    /// Whether this viewer is shown `item` of `player`'s (always, but for
    /// a live match's viewer).
    pub fn shows(&self, player: usize, item: u32) -> bool {
        self.hiding.as_ref().is_none_or(|h| !h.hides(player, item))
    }

    /// The input row `player`'s pad shows at `tick`: for a live match's
    /// viewer, while that player's Custom Screen is open and they keep
    /// their inputs there from spectators, nothing pressed (their presses
    /// there tell the cards picked; the row it opened at, held, kept L or
    /// R down the whole time).
    fn row_at(&self, player: usize, tick: u32) -> Option<[sango_match::HostInput; 2]> {
        use sango_match::spectator::INPUTS_IN_CUSTOM;
        let hides = self.hiding.as_ref().is_some_and(|h| h.hides(player, INPUTS_IN_CUSTOM));
        let mut row = tick.checked_sub(1).and_then(|i| self.input_display.inputs.get(i as usize))?;
        if hides && self.speed.custom_from(player).is_some_and(|from| tick > from) {
            row[player.min(1)] = sango_match::HostInput::default();
        }
        Some(row)
    }

    /// The recorded (local, remote) touch positions behind the frame
    /// at `tick`, in the touch screen's own pixels — same playhead
    /// coordinate as [`Self::input_at`]. `None` for a side that wasn't
    /// touching, and always for a console with no touch screen.
    pub fn touch_at(&self, tick: u32) -> (Option<(u16, u16)>, Option<(u16, u16)>) {
        let local = self.input_display.local_player;
        let touch = |player: usize| self.row_at(player, tick).and_then(|row| row[player].touch);
        (touch(local), touch(1 - local))
    }

    /// (local, remote) nicknames from the replay metadata — the
    /// input display chips' captions. Either may be empty.
    pub fn nicknames(&self) -> (&str, &str) {
        (&self.input_display.nicknames.0, &self.input_display.nicknames.1)
    }

    /// The recording header, retained for viewer presentation (filename
    /// lives with the host, while game/mode/players/date live here).
    /// The recording's own player (0 = player 1): the perspective shown
    /// unless swapped.
    pub fn local_player(&self) -> usize {
        self.engine.local_player
    }

    pub fn metadata(&self) -> &sango_replay::Metadata {
        &self.metadata
    }

    /// Highest tick the background prefetcher has reached, for the
    /// progress overlay on the scrub bar. Hits `total_ticks` when the
    /// prefetcher has run to completion.
    pub fn prefetch_progress(&self) -> u32 {
        self.engine.prefetch_progress.load(Ordering::Relaxed)
    }

    /// Recorded-frame index of each inter-round transition — the marks the
    /// scrubber draws. These sit on the same scale as the playhead
    /// ([`Self::current_tick`]), so a mark coincides exactly with the
    /// playhead as it crosses.
    ///
    /// A recording says nothing about its own rounds, so these come from
    /// the games' telemetry: complete from the first frame when the host
    /// had the recording's analysis to hand in, and otherwise arriving
    /// one at a time as the prefetch pass reaches them. Empty until the
    /// pass finds the second round — a single-round replay stays that
    /// way.
    pub fn round_boundaries(&self) -> Vec<u32> {
        self.round_boundaries.lock().unwrap().clone()
    }

    /// Jump the playhead to `target`, asynchronously. Records the request
    /// on the seek controller and returns immediately; the seek worker
    /// runs the capture load + frame catch-up on its own thread, and
    /// newer requests supersede in-flight ones mid-chase. With
    /// `resume_after`, playback unpauses once the chase lands (unless a
    /// newer request took over) — used by scrub commits, which pause
    /// playback for the duration of the drag.
    pub fn seek_to(&self, target: u32, resume_after: bool) {
        self.seek_ctrl().request(target.min(self.total_ticks()), resume_after);
    }

    /// Target of the in-flight seek, if any — lets the UI draw the
    /// playhead where it's headed instead of snapping back to the
    /// pre-seek tick until the chase lands.
    pub fn pending_seek_target(&self) -> Option<u32> {
        self.seek_ctrl().pending_target()
    }

    /// True while an in-flight seek will unpause playback on landing.
    /// The thread is paused for the chase's duration, but the session
    /// is logically still playing — the transport shouldn't flip to
    /// the paused state.
    pub fn seek_will_resume(&self) -> bool {
        self.seek_ctrl().resume_pending()
    }

    /// Withdraw an in-flight seek's pending resume, keeping playback
    /// paused once it lands.
    pub fn cancel_seek_resume(&self) {
        self.seek_ctrl().clear_resume();
    }

    fn seek_ctrl(&self) -> &SeekController {
        &self.engine.seek
    }

    /// The whole-pair capture best suited to jump-start a clip export
    /// at playhead tick `start`: the latest one strictly *before* it
    /// (keyframe store ∪ rewind ring), so the clip's first frame is
    /// still produced by a stepped tick rather than promised from a
    /// framebuffer we can't re-emit. `None` means the export falls
    /// back to simulating from boot.
    pub fn clip_start_capture(&self, start: u32) -> Option<Arc<sango_match::Capture>> {
        self.captures()?.nearest(start.checked_sub(1)?)
    }

    /// The display pair's captures, once it is up.
    fn captures(&self) -> Option<sango_match::Captures> {
        self.engine.captures.lock().unwrap().clone()
    }

    /// The captured snapshot nearest `target`, if any — backs the hover
    /// thumbnail above the scrub bar and the drag preview blit. Near the
    /// playhead the rewind window supplies exact frames; elsewhere it's
    /// the store's keyframes.
    ///
    /// Never waits on the pair (a seek holds it while it walks).
    pub fn nearest_snapshot(&self, target: u32) -> Option<NearestSnapshot> {
        let capture = self.captures()?.nearest(target)?;
        Some(NearestSnapshot {
            frames: capture.frames.clone(),
            local_player: self.engine.local_player,
        })
    }

    /// Blit the captured framebuffer of the snapshot nearest `target`
    /// straight into the shared display buffer — instant, emulation-free
    /// feedback while the user drags the scrubber. The exact landing
    /// happens on release via [`Self::seek_to`].
    ///
    /// Unless `force_keyframe`, the blit is skipped while the playhead's
    /// own (exact) frame is at least as close to `target` as the nearest
    /// snapshot — every drag starts by pressing on the handle, and
    /// jumping the display to a keyframe seconds away would glitch.
    /// Once a drag has swapped to keyframes the live frame is no longer
    /// in the buffer, so callers pass `force_keyframe` from then on.
    /// Returns whether a blit happened.
    pub fn scrub_preview(&self, target: u32, force_keyframe: bool) -> bool {
        let Some(snap) = self.nearest_snapshot(target) else {
            return false;
        };
        if !force_keyframe {
            let cur = self.current_tick();
            if cur.abs_diff(target) <= snap.frame_index().abs_diff(target) {
                return false;
            }
        }
        self.blit_snapshot(&snap)
    }

    /// Blit the frame at exactly `target`, if a snapshot holds it —
    /// the scrub *press*'s preview. Unlike [`Self::scrub_preview`] this
    /// never substitutes a nearby keyframe: a click seeks to whatever
    /// tick is under the cursor, and blitting the nearest keyframe
    /// there would flash a wrong frame for the chase's duration before
    /// snapping to the real one. Returns whether a blit happened.
    pub fn scrub_preview_exact(&self, target: u32) -> bool {
        match self.nearest_snapshot(target) {
            Some(snap) if snap.frame_index() == target => self.blit_snapshot(&snap),
            _ => false,
        }
    }

    /// Copy `snap`'s stored framebuffers into the display surfaces —
    /// see [`Perspective`].
    fn blit_snapshot(&self, snap: &NearestSnapshot) -> bool {
        Perspective {
            shown_seat: Arc::new(AtomicUsize::new(snap.local_player)),
            displayed: self.perspective.displayed.clone(),
            published_seat: self.perspective.published_seat.clone(),
            idle_hidden: self.perspective.idle_hidden,
            rendering: self.perspective.rendering.clone(),
            surfaces: self.surfaces.clone(),
            swap_perspective: self.swap_perspective.clone(),
            local_player: snap.local_player,
            // A snapshot blit never touches the pair's renderer.
            display_renderer: self.display_renderer.clone(),
            pip_renderer: self.perspective.pip_renderer.clone(),
            redraw_gen: self.perspective.redraw_gen.clone(),
            capture_shown: self.perspective.capture_shown.clone(),
            display_applied: self.perspective.display_applied.clone(),
            held_odd: self.perspective.held_odd.clone(),
            native_size: self.layout.composite_size(),
            spare: self.perspective.spare.clone(),
        }
        .publish_frames(&snap.frames);
        true
    }
}

impl crate::Session for ReplaySession {
    fn local_game(&self) -> &'static sango_gamesupport::Game {
        self.game
    }

    fn frame(&self) -> Vec<u8> {
        self.surfaces.screen.read()
    }

    fn frame_scaled(&self) -> (u32, std::sync::Arc<Vec<u8>>) {
        self.surfaces.screen.read_scaled()
    }

    fn set_display_renderer(&self, renderer: sango_match::DisplayRenderer) {
        let bits = renderer.to_bits();
        let changed = self.display_renderer.swap(bits, Ordering::Relaxed) != bits;
        let pip_changed = self.pip_changed.swap(false, Ordering::Relaxed) && self.surfaces.pip_visible();
        if (changed || pip_changed) && self.is_paused() {
            // Handed over every repaint; only a change while paused needs
            // the frame drawn again (playing, the next tick picks it up),
            // once for both.
            if !self.perspective.redraw_paused(&self.engine.playback) {
                self.refresh_paused_frame();
            }
        }
    }

    fn set_pip_display_renderer(&self, renderer: sango_match::DisplayRenderer) {
        // Applied with the main one, handed over next.
        let bits = renderer.to_bits();
        if self.perspective.pip_renderer.swap(bits, Ordering::Relaxed) != bits {
            self.pip_changed.store(true, Ordering::Relaxed);
        }
    }

    fn screen_layout(&self) -> sango_match::ScreenLayout {
        self.layout.clone()
    }

    fn wake(&self) -> Arc<tokio::sync::Notify> {
        self.surfaces.wake.clone()
    }

    /// The opponent's screen, or the local one while swapped — `None`
    /// while the PiP is off or before its first captured frame.
    fn pip_frame(&self) -> Option<Vec<u8>> {
        self.surfaces.pip_frame()
    }

    fn pip_frame_scaled(&self) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        self.surfaces.pip_frame_scaled()
    }

    /// 0.5 = slow-mo. This changes the selected base rate; an enabled
    /// custom-screen override can temporarily raise the effective rate.
    fn set_speed(&self, factor: f32) {
        self.speed.set_factor(factor);
    }
}

/// A captured playback snapshot — what
/// [`ReplaySession::nearest_snapshot`] hands the scrub/hover UI.
pub struct NearestSnapshot {
    /// Both seats' frames as they were captured, owned as the seam's
    /// own capture type.
    frames: sango_match::LiveFrames,
    local_player: usize,
}

impl NearestSnapshot {
    /// The captured frame's position on the playhead scale.
    pub fn frame_index(&self) -> u32 {
        self.frames.tick
    }

    /// The local perspective's pixels, same RGBA8 as
    /// [`Session::frame`](crate::Session::frame). May be empty if the
    /// capture had no rendered frame.
    pub fn local_framebuffer(&self) -> Vec<u8> {
        self.frames.frames[self.local_player].clone()
    }
}

/// How far back a paused redraw from the window may start to settle a
/// renderer ([`sango_match::Replay::redraw`]): a few ticks' work, which
/// the rewind ring just behind has whenever the ticks were played. What
/// needs more the drive loop settles while it waits
/// ([`Perspective::settle_needed`]).
const WINDOW_REDRAW_REACH: u32 = sango_match::replay::SETTLE_LEAD + 2;

/// The same for the drive loop, which only waits meanwhile: as far as
/// the keyframes are apart.
pub(super) const DRIVE_REDRAW_REACH: u32 = sango_match::replay::KEYFRAME_INTERVAL + sango_match::replay::SETTLE_LEAD;

/// The display surfaces an SIO playback session publishes into, plus
/// the perspective toggles that pick which core lands where — shared
/// between the drive loop, the seek worker's landing publisher, and
/// paused-frame blits so the paths can't drift.
#[derive(Clone)]
struct Perspective {
    /// Mirrors `swap_perspective` as a seat number, for the engine's
    /// audio pull.
    shown_seat: Arc<AtomicUsize>,
    /// The seat the main screen shows now: after a swap, the one before
    /// until the newly picked seat's display renderer has drawn (it
    /// takes a moment to start), so its native picture never shows.
    displayed: Arc<AtomicUsize>,
    /// The seat the main screen was last published from: a swap shown
    /// since (wherever `displayed` moved) is a change from it.
    published_seat: Arc<AtomicUsize>,
    /// A live match being watched: a seat on screen neither as the main
    /// picture nor the opponent view isn't drawn (its display renderer
    /// kept, idle), so a high resolution costs one seat's drawing, not
    /// two. A replay draws both, for its captures (seeking, pausing).
    idle_hidden: bool,
    /// Whether each seat draws, as last set (`None`: not yet).
    rendering: Arc<Mutex<[Option<bool>; 2]>>,
    surfaces: Surfaces,
    swap_perspective: Arc<AtomicBool>,
    local_player: usize,
    /// The host's display renderer, as [`ReplaySession::display_renderer`]
    /// holds it, and what each seat was last set to (renderer bits). The
    /// shown seat gets it, the other one the inset's while it is on
    /// screen (the opponent view); otherwise that one stays native.
    display_renderer: Arc<AtomicU32>,
    /// The host's renderer for the picture-in-picture: the main one at no
    /// more than the inset is drawn at ([`crate::Session::set_pip_display_renderer`]).
    pip_renderer: Arc<AtomicU32>,
    /// Counts the window's paused redraws: a change the window could
    /// draw only partly (its redraws stay short) is settled by the drive
    /// loop while it waits, once per change ([`Self::settle_needed`]).
    redraw_gen: Arc<AtomicU32>,
    /// The paused picture is a capture's (native) while a display
    /// renderer draws: a seek's landing, a redraw that couldn't be done.
    /// Drawn again by the drive loop ([`Self::settle_needed`]).
    capture_shown: Arc<AtomicBool>,
    display_applied: Arc<Mutex<[Option<u32>; 2]>>,
    /// Watching live: ticks in a row the main picture was held because
    /// it came out at another size than its renderer draws at (a
    /// console's native picture, the software renderer's, in its
    /// place); see [`Self::publish_live`].
    held_odd: Arc<AtomicU32>,
    /// One seat's composite frame size at native resolution.
    native_size: (u32, u32),
    /// The buffers the next live frames are read into (main, other),
    /// swapped with the surfaces' as they are published.
    spare: Arc<Mutex<[Vec<u8>; 2]>>,
}

impl Perspective {
    /// Put the pair's live frames up: the shown seat at its display
    /// renderer's resolution (switching the renderer first if the host's
    /// choice or the shown seat changed), the other seat native.
    fn publish_live(&self, pb: &mut sango_match::Replay) {
        let shown = self.settle_shown(pb);
        // The main screen changed seats since the last publish (a swap
        // shown, here or by the joining walk): the inset's last picture
        // is the seat now up there, drawn at the inset's size.
        let swapped = self.published_seat.swap(shown, Ordering::Relaxed) != shown;
        // Into buffers kept from the frames before: a display renderer's
        // frame is megabytes, too big to allocate every tick.
        let mut spare = self.spare.lock().unwrap();
        let [main_buf, other_buf] = &mut *spare;
        // (At a finished recording's end nothing more will come to settle
        // it: as it is.)
        let ended = pb.at_end() && !pb.waiting_for_more();
        // The main picture too: while its renderer settles after a change
        // (another resolution: the opponent view turned on or off), the
        // console has no frame drawn with it yet and would hand over its
        // native one, the software renderer's, for a few frames. Watching
        // live, the picture up stays instead (a replay's paused redraws
        // and seeks have their own settling, from captures).
        let mut main = (!self.idle_hidden || pb.display_ready(shown) || ended)
            .then(|| pb.frame_scaled_shared(shown, main_buf).filter(|(_, f)| !f.is_empty()))
            .flatten();
        // And whatever the reason, a frame at another size than the
        // renderer it has reads back (a native one, the software
        // renderer's look, in a display renderer's place) isn't put up
        // either: the picture up stays, for at most a second (a size
        // change shows from the next frame drawn), and it is logged, to
        // find where it came from.
        if self.idle_hidden && !ended {
            let expected = self.display_applied.lock().unwrap()[shown]
                .map(sango_match::DisplayRenderer::from_bits)
                .filter(|r| r.kind != sango_match::DisplayRendererKind::Native)
                .map(|r| match r.output_scale {
                    0 => r.scale.max(1),
                    o => o.min(r.scale.max(1)),
                } as u32);
            match (&main, expected) {
                (Some((scale, _)), Some(want)) if *scale != want => {
                    let held = self.held_odd.fetch_add(1, Ordering::Relaxed);
                    if held == 0 {
                        log::warn!(
                            "replay: seat {shown}'s frame came out at {scale}x, its renderer reads back at {want}x (ready {}); the picture up stays",
                            pb.display_ready(shown)
                        );
                    }
                    if held < 60 {
                        main = None;
                    } else if held == 60 {
                        log::warn!("replay: seat {shown} still at {scale}x after a second: shown as it is");
                    }
                }
                _ => {
                    let held = self.held_odd.swap(0, Ordering::Relaxed);
                    if held > 0 {
                        log::info!("replay: seat {shown}'s frames at their renderer's size again after {held} held");
                    }
                }
            }
        }
        // The inset once its console draws with the renderer it has now:
        // until then (just changed, or back from dark, whose last frame
        // may be minutes old) it keeps the picture it had.
        self.capture_shown.store(false, Ordering::Relaxed);
        // Its console, back to the inset's renderer after a swap, isn't
        // settled for a few frames, but its last frame (the main screen's
        // until now, at the main resolution) is the right console: up at
        // once, then held until the inset's are ready.
        let other = if self.surfaces.pip_visible() && (pb.display_ready(1 - shown) || ended || swapped) {
            pb.frame_scaled_shared(1 - shown, other_buf).filter(|(_, f)| !f.is_empty())
        } else {
            None
        };
        self.surfaces.publish_shared(main, other, main_buf, other_buf);
    }

    /// Give each seat its renderer, then pick the seat to show: the one
    /// picked (the swap) once its picture is at its renderer's
    /// resolution, the one before until then. The seat the audio
    /// follows too.
    fn settle_shown(&self, pb: &mut sango_match::Replay) -> usize {
        let picked = self.shown();
        let mut displayed = self.displayed.load(Ordering::Relaxed);
        self.apply_renderers(pb, picked, displayed);
        self.apply_rendering(pb, picked, displayed);
        if picked != displayed && pb.display_ready(picked) {
            log::info!("replay: showing seat {picked} (its display renderer is ready)");
            displayed = picked;
            self.displayed.store(displayed, Ordering::Relaxed);
        }
        self.shown_seat.store(displayed, Ordering::Relaxed);
        displayed
    }

    /// Give each seat the renderer it should draw with now: the host's
    /// for the seat picked and the seat on screen, the inset's (the same
    /// renderer at no more than the inset is drawn at) for the other one
    /// while the opponent view is up, and otherwise the host's for a seat
    /// that has one already, which keeps it (starting a display renderer
    /// takes a moment). `true` if any changed.
    fn apply_renderers(&self, pb: &mut sango_match::Replay, picked: usize, displayed: usize) -> bool {
        let want = self.display_renderer.load(Ordering::Relaxed);
        let native = sango_match::DisplayRenderer::default().to_bits();
        // The inset's: the same renderer, drawn and read back no bigger
        // than the inset shows (until the window says, the main one's).
        // Native when the main one is.
        let pip_want = {
            let pip = self.pip_renderer.load(Ordering::Relaxed);
            if want == native || pip == native {
                want
            } else {
                // The main one's kind and options (the inset's may be
                // from before they changed), at the inset's size.
                let pip = sango_match::DisplayRenderer::from_bits(pip);
                let mut r = sango_match::DisplayRenderer::from_bits(want);
                r.scale = pip.scale.max(1);
                r.output_scale = pip.output_scale;
                r.to_bits()
            }
        };
        let mut applied = self.display_applied.lock().unwrap();
        let wanted: [u32; 2] = std::array::from_fn(|seat| {
            let had = applied[seat].is_some_and(|bits| bits != native);
            if seat == picked || seat == displayed {
                want
            } else if self.surfaces.pip_visible() {
                if want == native || self.pip_renderer.load(Ordering::Relaxed) != native {
                    pip_want
                } else {
                    // The inset's size not handed over yet (the opponent
                    // view just came on): as it is until it is, rather
                    // than built at the main size and again at once.
                    applied[seat].unwrap_or(native)
                }
            } else if had {
                want
            } else {
                native
            }
        });
        let mut changed = false;
        for seat in 0..2 {
            if applied[seat] != Some(wanted[seat]) {
                log::info!(
                    "replay: seat {seat} renderer {:?} -> {:?} (picked {picked}, shown {displayed}, opponent view {})",
                    applied[seat].map(sango_match::DisplayRenderer::from_bits),
                    sango_match::DisplayRenderer::from_bits(wanted[seat]),
                    self.surfaces.pip_visible()
                );
                pb.set_display_renderer(
                    seat,
                    sango_match::DisplayRenderer::from_bits(wanted[seat]),
                    self.native_size,
                );
                applied[seat] = Some(wanted[seat]);
                changed = true;
            }
        }
        changed
    }

    /// While paused: draw the current tick again with the renderers as
    /// they should be now, at their resolution. `false` if it couldn't
    /// (nothing booted, or no capture to step from).
    ///
    /// Called from the window: while a seek holds the pair (its whole
    /// walk) it doesn't wait, and the caller falls back to a capture; the
    /// seek's landing draws the frame anyway.
    fn redraw_paused(&self, playback: &SharedPlayback) -> bool {
        self.redraw_gen.fetch_add(1, Ordering::Relaxed);
        self.redraw_paused_within(playback, WINDOW_REDRAW_REACH, &|| false)
    }

    /// [`redraw_paused`](Self::redraw_paused), settling a renderer from a
    /// capture up to `reach` ticks back ([`sango_match::Replay::redraw`]).
    pub(super) fn redraw_paused_within(&self, playback: &SharedPlayback, reach: u32, stop: &dyn Fn() -> bool) -> bool {
        let Ok(mut guard) = playback.try_lock() else { return false };
        let Some(pb) = guard.as_mut() else { return false };
        let picked = self.shown();
        let displayed = self.displayed.load(Ordering::Relaxed);
        self.apply_renderers(pb, picked, displayed);
        // Drawing before the walk, so a seat back from dark is drawn in it.
        self.apply_rendering(pb, picked, displayed);
        if !pb.redraw(reach, self.shown_seats(picked, displayed), stop) {
            return false;
        }
        self.publish_live(pb);
        true
    }

    /// The seats on screen: the one picked and the one shown (the same
    /// but in a swap), both while the opponent view is up.
    fn shown_seats(&self, picked: usize, displayed: usize) -> [bool; 2] {
        let both = self.surfaces.pip_visible();
        std::array::from_fn(|seat| both || seat == picked || seat == displayed)
    }

    /// A live viewer's consoles draw only while on screen
    /// ([`Self::idle_hidden`]).
    fn apply_rendering(&self, pb: &mut sango_match::Replay, picked: usize, displayed: usize) {
        if !self.idle_hidden {
            return;
        }
        let on = self.shown_seats(picked, displayed);
        let mut rendering = self.rendering.lock().unwrap();
        for seat in 0..2 {
            if rendering[seat] != Some(on[seat]) {
                pb.set_seat_render(seat, on[seat]);
                rendering[seat] = Some(on[seat]);
            }
        }
    }

    /// Whether a paused picture is not yet what it should be: a swap not
    /// on screen yet, or a seat on screen still settling its renderer.
    pub(super) fn settle_needed(&self, pb: &mut sango_match::Replay) -> bool {
        let picked = self.picked();
        let displayed = self.displayed.load(Ordering::Relaxed);
        let seats = self.shown_seats(picked, displayed);
        picked != displayed
            || self.capture_shown.load(Ordering::Relaxed)
            || (0..2).any(|seat| seats[seat] && !pb.display_ready(seat))
    }

    /// The seat picked for the main screen (the swap), without moving the
    /// sound to it as [`shown`](Self::shown) does.
    fn picked(&self) -> usize {
        if self.swap_perspective.load(Ordering::Relaxed) {
            1 - self.local_player
        } else {
            self.local_player
        }
    }

    /// Which seat the main screen currently shows.
    fn shown(&self) -> usize {
        let shown = if self.swap_perspective.load(Ordering::Relaxed) {
            1 - self.local_player
        } else {
            self.local_player
        };
        // The audio pull follows the picture.
        self.shown_seat.store(shown, Ordering::Relaxed);
        shown
    }

    /// Publish a capture's frames — live or landed, the player draws no
    /// distinction and neither does this.
    fn publish_frames(&self, frames: &sango_match::LiveFrames) {
        let native = sango_match::DisplayRenderer::default().to_bits();
        self.capture_shown
            .store(self.display_renderer.load(Ordering::Relaxed) != native, Ordering::Relaxed);
        let shown = self.shown();
        fn pick(fb: &[u8]) -> Option<&[u8]> {
            (!fb.is_empty()).then_some(fb)
        }
        self.surfaces
            .publish(pick(&frames.frames[shown]), pick(&frames.frames[1 - shown]));
    }
}
