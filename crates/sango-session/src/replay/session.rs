//! The replay session's state and how it is built: the recording's
//! pair, its workers and its audio stream, and the [`crate::Session`]
//! readouts the host draws from.

use super::*;

/// What the input display overlay reads off a replay: the recorded
/// input rows (read per tick, so a live match being spectated shows
/// its rows as they arrive), which seat is local, and the two sides'
/// nicknames for the chip captions.
pub(super) struct InputDisplay {
    pub(super) inputs: Arc<sango_match::ReplayInputs>,
    pub(super) local_player: usize,
    pub(super) nicknames: (String, String),
}

pub struct ReplaySession {
    pub(super) game: &'static sango_gamesupport::Game,
    /// Header carried by the recording. Playback itself only needs a
    /// handful of these fields, but the host's viewer uses the full header
    /// to identify the replay without reopening the file or reaching back
    /// into its library index.
    pub(super) metadata: sango_replay::Metadata,
    /// Inter-round seek-bar marks (see [`Self::round_boundaries`]):
    /// either handed in by a host that already had the recording's
    /// analysis, or discovered from telemetry by the prefetch pass as it
    /// runs.
    pub(super) round_boundaries: Arc<Mutex<Vec<u32>>>,
    /// The recording's input rows; their count is the length of the
    /// replay, which grows while a live match is being spectated.
    /// Input display lookup data ([`Self::input_at`] /
    /// [`Self::nicknames`]). Boxed to keep this struct — and with it
    /// the `Session` enum — small, same as the PvP variant.
    pub(super) input_display: Box<InputDisplay>,
    /// The console's screens, as the local game's engine presents them
    /// — what the surfaces below are sized for.
    pub(super) layout: sango_match::ScreenLayout,
    /// This session's display, kept so [`Self::scrub_preview`] can blit
    /// snapshot framebuffers without going through the emulator at all.
    /// The PiP (a per-session toggle on the transport bar) carries the
    /// opponent's screen.
    pub(super) surfaces: Surfaces,
    /// Whether the main screen shows the opponent's perspective instead
    /// of the local one — a per-session toggle on the transport bar. The
    /// PiP, when also on, carries the local screen so the two surfaces
    /// always show both sides.
    pub(super) swap_perspective: Arc<AtomicBool>,
    /// The selected transport rate plus the custom-screen override that
    /// derives the effective drive/audio rate from it.
    pub(super) speed: Arc<SpeedControl>,
    /// A live match's viewer: what each player keeps from spectators
    /// (here, their inputs while their Custom Screen is open).
    pub(super) hiding: Option<Arc<sango_match::spectator::Hiding>>,
    /// The host's display renderer for the shown seat
    /// ([`DisplayRenderer::to_bits`](sango_match::DisplayRenderer::to_bits)),
    /// applied by the drive loop on its next tick.
    pub(super) display_renderer: Arc<AtomicU32>,
    /// The inset's renderer changed since the main one was last handed
    /// over ([`crate::Session::set_pip_display_renderer`]).
    pub(super) pip_changed: AtomicBool,
    /// The drive loop's presentation state, for redrawing a paused frame.
    pub(super) perspective: Perspective,
    /// The playback machinery (pair, workers, seek state).
    pub(super) engine: Engine,
}

/// Playback: the recording's pair behind a mutex, paced by a host
/// drive thread; the seek worker chases targets through the engine's
/// own captures, and the prefetch worker races a second simulation
/// ahead for keyframes, statistics and round marks.
pub(super) struct Engine {
    /// Which pair core is the replay's local perspective.
    pub(super) local_player: usize,
    /// Lock-free playhead mirror for UI reads.
    pub(super) cursor: Arc<AtomicU32>,
    pub(super) paused: Arc<crate::PauseGate>,
    /// The recording as the game's engine offers it: the pair below and
    /// the statistics pass share the captures they lay down.
    pub(super) set: Arc<sango_match::ReplaySet>,
    pub(super) playback: SharedPlayback,
    /// How far the stats pass has run, mirrored per slice by the
    /// prefetch worker for UI reads.
    pub(super) prefetch_progress: Arc<AtomicU32>,
    pub(super) seek: Arc<SeekController>,
    /// Cancels the loops the host is running, on Drop; whoever is
    /// running them notices on their next tick (and a host with threads
    /// joins them afterwards).
    pub(super) cancel: Arc<AtomicBool>,
    /// Set once the display pair is up. The session exists from the
    /// moment it is built, but its pair is booted and primed on the
    /// drive loop's first tick — seconds of emulation on a DS-class
    /// game — and there is nothing to show until then, which is what
    /// [`is_booting`](ReplaySession::is_booting) lets the host say.
    pub(super) booted: Arc<AtomicBool>,
    /// Why that boot failed, if it did: a recording whose games can't
    /// be walked back into their battle plays nothing at all, and the
    /// session stays up on a black frame with only this to show for it
    /// ([`prime_error`](ReplaySession::prime_error)).
    pub(super) prime_error: Arc<Mutex<Option<sango_match::Error>>>,
    /// A jump the drive loop makes on its next tick (see
    /// [`ReplaySession::jump_to_raw_state`]).
    pub(super) jump: Arc<Mutex<Option<(u32, Arc<Vec<u8>>)>>>,
    /// A live match's viewer, joining: nothing played or shown until
    /// the first snapshot is in ([`ReplaySession::release_live_hold`]).
    pub(super) held: Arc<AtomicBool>,
    /// That viewer, from its first snapshot until it's caught up with the
    /// live match: since when (see [`Playhead::joining`]).
    pub(super) joining: Arc<Mutex<Option<std::time::Instant>>>,
    /// The first tick shown after a jump (see [`Playhead::shown_from`]).
    pub(super) shown_from: Arc<AtomicU32>,
    /// The display pair's captures, readable while a seek holds the pair
    /// for its whole walk (seconds, in a live match): the window's scrub
    /// previews read these and never wait on the pair.
    pub(super) captures: Arc<Mutex<Option<sango_match::Captures>>>,
}

pub(super) type SharedPlayback = Arc<Mutex<Option<sango_match::Replay>>>;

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
        // threads is the host's call: the app gives each one
        // ([`Workers::split`]), the probe examples tick them in turn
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
