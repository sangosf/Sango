//! Boot and advance a match, publish frames, and finalize confirmed inputs.

use super::arrival::Hold;
use super::{
    EndState, MatchDisconnect, Metrics, TpsCounter, MAX_FRAME_DELAY, MIN_FRAME_DELAY, PEER_END_GRACE,
    STATE_CHECK_EVERY,
};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use tango_match::telemetry;

/// What the driver needs to boot the [`tango_match::Match`].
pub(super) struct BootPieces {
    pub(super) roms: [Vec<u8>; 2],
    pub(super) saves: [Vec<u8>; 2],
    pub(super) firmware_colors: [Option<u8>; 2],
    /// Both sides' netplay support, in seat order. Starting the match
    /// goes through these rather than an engine, so a DS game boots the
    /// same way a GBA one does.
    pub(super) pvp: [&'static (dyn tango_match::Backend + Send + Sync); 2],
    /// The peer's cartridge — a match can span two variants and two
    /// regions, and the local game's crate resolves that seat's engine
    /// support from it.
    pub(super) peer_rom: tango_match::PeerRom,
    pub(super) match_type: (u8, u8),
    pub(super) rng_seed: [u8; 16],
    pub(super) rtc: std::time::SystemTime,
    pub(super) local_player: usize,
    pub(super) present_delay: u32,
}

pub(super) struct DriveContext {
    pub(super) local_input: Arc<crate::InputCell>,
    pub(super) frame_delay: Arc<AtomicU32>,
    pub(super) metrics: Arc<Metrics>,
    pub(super) drive_paused: Arc<crate::PauseGate>,
    pub(super) cancel: tokio_util::sync::CancellationToken,
    pub(super) completed: Arc<AtomicBool>,
    /// See the session's copy.
    pub(super) displayed_screens: Arc<std::sync::atomic::AtomicU8>,
    /// See the session's copy.
    pub(super) display_renderer: Arc<std::sync::atomic::AtomicU32>,
    pub(super) end: EndState,
    pub(super) event_rx: std::sync::mpsc::Receiver<tango_net::data::Input>,
    pub(super) sender: tango_net::PvpSender,
    pub(super) in_match: tango_net::InMatchTx,
    /// The peer link, read by the netplay log for the ping and the
    /// connection path.
    pub(super) link: Arc<tango_net::link::Link>,
    /// What the netplay log's first lines say about the match.
    pub(super) netlog_header: super::netlog::Header,
    pub(super) replay_writer: Option<tango_replay::Writer>,
    /// The live spectating stream, fed the same confirmed ticks.
    pub(super) spectate: Option<Box<dyn super::SpectateSink>>,
    pub(super) stats: Arc<Mutex<tango_match::analysis::StatsBuilder>>,
    /// Recording identity and the host's optional statistics destination.
    pub(super) stats_key: Option<std::path::PathBuf>,
    pub(super) stats_sink: Option<Arc<dyn crate::stats::StatsSink>>,
    pub(super) tps_counter: Arc<Mutex<TpsCounter>>,
    pub(super) screen: Arc<crate::Framebuffer>,
    pub(super) wake: Arc<tokio::sync::Notify>,
    /// The ready gate. `local_primed` is set (and `announce_primed`
    /// notified) the moment our pair reaches its link battle;
    /// `peer_primed` is latched by the link's control watch when the
    /// peer says the same. [`PvpDriver::tick`] advances nothing until
    /// both are set.
    pub(super) local_primed: Arc<AtomicBool>,
    pub(super) peer_primed: Arc<AtomicBool>,
    pub(super) announce_primed: Arc<tokio::sync::Notify>,
    pub(super) local_player: usize,
    /// The close signal as the priming walk can read it — a plain flag
    /// because backends know nothing of this crate's cancellation
    /// token, raised beside it by
    /// [`request_close`](crate::Session::request_close).
    pub(super) boot_cancel: Arc<AtomicBool>,
}

impl DriveContext {
    /// Boot the match, then hand back the driver that runs it and a
    /// readout handle to its pair.
    fn boot(
        self,
        pieces: BootPieces,
        expected_fps: f32,
        audio: tango_match::AudioIn,
    ) -> Result<PvpDriver, tango_match::Error> {
        // The game's registration starts the match on whatever engine it
        // runs; this session never learns which.
        let local = pieces.pvp[pieces.local_player];
        let match_ = local.start(tango_match::StartConfig {
            roms: [&pieces.roms[0], &pieces.roms[1]],
            saves: [Some(&pieces.saves[0]), Some(&pieces.saves[1])],
            firmware_colors: pieces.firmware_colors,
            rng_seed: pieces.rng_seed,
            rtc: pieces.rtc,
            match_type: pieces.match_type,
            peer_rom: pieces.peer_rom,
            local_player: pieces.local_player,
            present_delay: pieces.present_delay.clamp(MIN_FRAME_DELAY, MAX_FRAME_DELAY),
            // The pair pushes the local seat's sound into the ring the
            // host's stream is already bound to, on its way out of every
            // tick.
            audio: Some(audio),
            // The session is on screen (and leavable) for the whole
            // walk, so a close has to reach into it — otherwise the
            // host's drive-thread join waits the walk out.
            cancel: Some(&self.boot_cancel),
        })?;
        // Nobody hears the remote seat in a live match: its sound is
        // drained and dropped every tick, so it isn't made at all.
        match_.with_link(|link| link.side(1 - pieces.local_player).set_host_audio(false));

        // Our half of the ready gate: the pair is at its link battle.
        // Release the announcer so the peer learns it — priming ran at
        // whatever speed this machine manages, and until both sides are
        // here neither may advance a tick. The prime time goes with it,
        // for the agreed start.
        self.in_match.mark_primed();
        self.local_primed.store(true, Ordering::Release);
        self.announce_primed.notify_one();

        // The desync check: both peers hash the same settled ticks.
        match_.set_state_checks(STATE_CHECK_EVERY);
        // The console check: the pair's two consoles against each other
        // (a split the desync check can't see: both PCs split alike).
        if let Some(t) = match_.telemetry() {
            t.lock().unwrap().want_console_views(true);
        }

        let timing = TimingLog::open(self.local_player);
        let mut netlog = super::netlog::NetLog::open(&self.netlog_header);
        // The network conditions tester (Debug tab): what it was set to
        // before the match, so the log never passes its delays off as
        // the real network; changes come each tick (see `tick`).
        let _ = tango_net::netsim::take_changes();
        // The sound's gaps are counted from here, for the match's end.
        let _ = crate::audio::glitches::take();
        if let Some(n) = netlog.as_mut() {
            let c = tango_net::netsim::conditions();
            if !c.is_off() {
                n.event(&tango_net::netsim::describe(&c));
            }
        }
        let snapshot_wanted = self.spectate.as_ref().and_then(|s| s.snapshot_wanted());
        Ok(PvpDriver {
            ctx: self,
            expected_fps,
            match_,
            throttler: tango_match::Throttler::new(),
            governor: tango_match::PhaseGovernor::new(expected_fps),
            period_scale: 1.0,
            start_at: None,
            both_primed_at: None,
            tick_deadline: None,
            fired_end_of_match: false,
            confirmed_through: 0,
            display_applied: None,
            hold_applied: false,
            peer_input_delay: local.peer_input_delay(),
            snapshot_wanted,
            rounds_won: [0; 2],
            live_sent_at: 0,
            test_snapshot_at: 0,
            snapshot_buffer: Default::default(),
            timing,
            netlog,
            last_remote_keys: 0,
            spare: Vec::new(),
            last_heard: web_time::Instant::now(),
            held: None,
            arrival: super::arrival::Arrival::new(),
            phase_held_at: None,
            desync: DesyncCheck::default(),
            split: tango_match::split::SplitCheck::default(),
        })
    }

    /// Fold a batch of confirmed telemetry into the stats builder (the
    /// shared [`tango_match::analysis::fold_confirmed`], so live stats
    /// and offline re-analysis stay byte-equivalent).
    fn fold_confirmed_telemetry(
        &mut self,
        samples: Vec<(u32, telemetry::BattleObs)>,
        events: Vec<(u32, telemetry::Event)>,
    ) {
        let mut stats = self.stats.lock().unwrap();
        tango_match::analysis::fold_confirmed(&mut stats, self.local_player, samples, events);
    }
}

/// The match as the thing a host drives: the first tick boots and
/// primes the pair, every tick after that runs the match.
///
/// The boot rides the drive loop rather than [`super::PvpSession::new`]
/// because priming the pair is seconds of blocking emulation and the
/// session is on screen for all of it — saying so ([`is_booting`](super::PvpSession::is_booting),
/// [`prime_error`](super::PvpSession::prime_error)) instead of making the
/// user wait at the lobby with nothing to read. Replay playback comes
/// up the same way, and for the same reason.
pub struct PvpBoot {
    /// What the first tick needs to bring the pair up, taken there.
    /// `None` once the boot has run, whichever way it went.
    pub(super) pending: Option<(BootPieces, DriveContext)>,
    /// The live match, once the boot has produced one.
    pub(super) driver: Option<PvpDriver>,
    /// The producing end of the ring the host's stream is already bound
    /// to, handed to the pair when the boot builds it. `None` once it
    /// has been. Until then the ring reads empty and the stream primes.
    pub(super) audio: Option<tango_match::AudioIn>,
    /// Where a failed boot leaves its reason, for the session to
    /// publish ([`super::PvpSession::prime_error`]).
    pub(super) prime_error: Arc<Mutex<Option<crate::Error>>>,
    pub(super) expected_fps: f32,
    pub(super) metrics: Arc<Metrics>,
    /// Repaint wake, so the failure reaches a host whose session is
    /// otherwise sitting on a frame that will never come.
    pub(super) wake: Arc<tokio::sync::Notify>,
    /// The engine the boot will run on, for its readiness gate.
    pub(super) backend: &'static (dyn tango_match::Backend + Send + Sync),
}

impl crate::Drive for PvpBoot {
    fn tick(&mut self) -> bool {
        // What `prepare` started may still be coming up — a browser
        // engine's worker threads finish starting only between ticks,
        // while the host's loop yields. Booting before then would spin
        // on threads that can never arrive, so the boot waits out the
        // gate; the priming notice is already up either way.
        if self.pending.is_some() && !self.backend.ready(2) {
            return true;
        }
        if let Some((pieces, drive)) = self.pending.take() {
            let audio = self.audio.take().expect("the boot runs once");
            let booted = drive.boot(pieces, self.expected_fps, audio);
            // Either outcome changes what the session shows, and
            // neither produces a frame — so wake the host itself.
            match booted {
                Ok(driver) => {
                    self.driver = Some(driver);
                    self.wake.notify_one();
                }
                // Cancelled is the session being torn down mid-walk,
                // not a failure to report: there is nobody left to
                // read it.
                Err(tango_match::Error::Cancelled) => return false,
                Err(e) => {
                    log::error!("pvp: boot failed: {e}");
                    *self.prime_error.lock().unwrap() = Some(e.into());
                    self.wake.notify_one();
                    return false;
                }
            }
        }
        match self.driver.as_mut() {
            Some(driver) => driver.tick(),
            // A boot that failed leaves the session up with its reason
            // on screen; there is simply nothing left to drive.
            None => false,
        }
    }

    fn finish(self) {
        // Only a match that ran has a replay tail to write.
        if let Some(driver) = self.driver {
            driver.finish();
        }
    }

    /// The throttler's target once the match runs; before that, the
    /// rate the pacer should idle the boot at.
    fn fps_target(&self) -> f32 {
        f32::from_bits(self.metrics.fps_target.load(Ordering::Relaxed))
    }

    fn set_input(&mut self, input: crate::HostInput) {
        match (self.driver.as_mut(), self.pending.as_ref()) {
            (Some(driver), _) => crate::Drive::set_input(driver, input),
            (None, Some((_, drive))) => drive.local_input.store(input),
            (None, None) => {}
        }
    }

    fn pace(&self) -> crate::Pace {
        self.driver.as_ref().map(crate::Drive::pace).unwrap_or_default()
    }

    fn set_tick_deadline(&mut self, at: web_time::Instant) {
        if let Some(driver) = self.driver.as_mut() {
            crate::Drive::set_tick_deadline(driver, at);
        }
    }
}

/// A received wire input in the seam's vocabulary. The wire's touch is
/// a byte per axis — every touch screen a backend has fits one — so
/// widening here is lossless.
fn host_input_of_wire(input: &tango_net::data::Input) -> tango_match::HostInput {
    tango_match::HostInput {
        keys: input.joyflags as u32,
        touch: input.touch.map(|(x, y)| (x as u16, y as u16)),
    }
}

/// A committed input as the wire ships it. The engine sanitized it
/// through the backend's conversions, so the narrowing casts cannot
/// truncate. `tick_deadline` is the pacer deadline of its tick and
/// `tick_started` when the tick really started, for the clock sync.
fn wire_input_of(
    input: tango_match::HostInput,
    tick_advantage: i16,
    tick_deadline: web_time::Instant,
    tick_started: web_time::Instant,
) -> tango_net::data::Input {
    tango_net::data::Input {
        joyflags: input.keys as u16,
        touch: input.touch.map(|(x, y)| (x.min(0xff) as u8, y.min(0xff) as u8)),
        tick_advantage,
        tick_deadline: Some(tick_deadline),
        tick_started: Some(tick_started),
    }
}

/// A confirmed input as the replay records it — same narrowing story as
/// [`wire_input_of`].
fn replay_input_of(input: tango_match::HostInput) -> tango_replay::stream::Input {
    tango_replay::stream::Input {
        keys: input.keys as u16,
        touch: input.touch.map(|(x, y)| (x.min(0xff) as u8, y.min(0xff) as u8)),
    }
}

/// How often (settled ticks) HP and the gauge go to the spectating list.
const LIVE_EVERY_TICKS: u32 = 60;

/// How long after both sides primed the gate waits for enough clock
/// samples to agree a start. The heartbeat brings 60 a second, so running
/// out means a link in trouble: start now and let the phase governor line
/// the ticks up.
const AGREED_START_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// A live match, one tick at a time.
///
/// The state below used to be locals of a `loop` on a thread of its
/// own; naming it is what lets a host drive the match instead — a
/// desktop thread paced by the wall clock today, an event loop once the
/// browser's signaling exists.
pub struct PvpDriver {
    ctx: DriveContext,
    expected_fps: f32,
    match_: tango_match::Match,
    throttler: tango_match::Throttler,
    /// Lines the two pacers' ticks up (see [`tango_match::PhaseGovernor`]).
    governor: tango_match::PhaseGovernor,
    /// The governor's latest period factor, for the host's pacer.
    period_scale: f64,
    /// When tick 0 runs, once both sides are primed (see
    /// [`PvpDriver::agree_start`]).
    start_at: Option<web_time::Instant>,
    /// When the gate first saw both sides primed.
    both_primed_at: Option<web_time::Instant>,
    /// The host pacer's deadline for the coming tick.
    tick_deadline: Option<web_time::Instant>,
    fired_end_of_match: bool,
    /// Number of authoritative input rows consumed so far: the tick boundary
    /// shared by the replay stream and confirmed telemetry.
    confirmed_through: u32,
    /// The display renderer last applied to the match (packed).
    display_applied: Option<u32>,
    /// The Debug tab's "hold guessed frames" as last applied to the match
    /// ([`super::HOLD_GUESSED`]).
    hold_applied: bool,
    /// The local game's [`peer_input_delay`](tango_match::Backend::peer_input_delay),
    /// what holding goes by.
    peer_input_delay: Option<u32>,
    /// Raised when a spectator wants a snapshot of now (see
    /// [`super::SpectateSink::snapshot_wanted`]).
    snapshot_wanted: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Rounds each player (absolute, P1 then P2) has won, from the
    /// settled round ends: the spectate list's score.
    rounds_won: [u32; 2],
    /// The settled tick HP and the gauge last went to the spectating
    /// list at.
    live_sent_at: u32,
    /// The settled tick the Debug tab's snapshot test last took one at
    /// ([`super::SNAPSHOT_TEST`]).
    test_snapshot_at: u32,
    /// The buffer the last spectator snapshot was copied into, back once
    /// it was packed ([`super::snapshots::SnapshotBytes`]).
    snapshot_buffer: Arc<std::sync::Mutex<Option<Vec<u8>>>>,
    /// Diagnostics, off unless asked for ([`TimingLog`]).
    timing: Option<TimingLog>,
    /// The netplay log ([`super::netlog`]), on whenever the host names
    /// a directory for it.
    netlog: Option<super::netlog::NetLog>,
    /// The last remote input's keys, to count the peer's key changes.
    last_remote_keys: u32,
    /// The buffer the next frame is read into, swapped with the screen's
    /// as it's presented: a display renderer's frame is megabytes, too
    /// big to allocate every tick.
    spare: Vec<u8>,
    /// When the peer's last input arrived — or the drive loop last stood
    /// still for another reason (the ready gate, a reconnect's pause),
    /// which is not the peer's silence. The stall trip counts from it.
    last_heard: web_time::Instant,
    /// The hold at the guess-ahead cap in progress: since when, the ticks
    /// it has held, and the rule that started it.
    held: Option<(web_time::Instant, u32, Hold)>,
    /// When the peer's inputs normally arrive: what tells a late input
    /// (guess on) from a link that stopped (hold).
    arrival: super::arrival::Arrival,
    /// When the last tick held for the phase ([`Hold::Phase`]).
    phase_held_at: Option<web_time::Instant>,
    /// The in-match desync check's bookkeeping.
    desync: DesyncCheck,
    /// The console check's: the pair's two consoles' views of each
    /// battle frame, settled ones only.
    split: tango_match::split::SplitCheck,
}

/// Holds below this long make no netplay-log line of their own (they
/// still count in the S lines' stalled ticks): a link riding the cap holds
/// a tick here and there.
const HOLD_LOG_MIN: std::time::Duration = std::time::Duration::from_millis(200);

/// The peer counts as alive but not ticking once its datagrams have
/// brought no new input for this long (three ticks) while still arriving:
/// it holds, and we hold with it under the plain cap.
const PEER_IDLE_AFTER: std::time::Duration = std::time::Duration::from_millis(50);

/// A phase further ahead than this (µs; 0.6 of a tick) is a whole tick
/// slipped, not a phase for the governor: hold a tick ([`Hold::Phase`]).
/// A route's asymmetry doesn't read as phase: the governor has already
/// lined the phase up to zero through it.
const PHASE_HOLD_US: f32 = 10_000.0;
/// At most one phase hold this often: the phase is a low envelope over
/// half a second of samples, and takes that long to show a hold.
const PHASE_HOLD_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// The two halves of the in-match desync check, matched up by tick: our
/// settled-state hashes and the peer's, each kept until the other side's
/// hash of the same tick turns up.
#[derive(Default)]
struct DesyncCheck {
    ours: std::collections::BTreeMap<u32, u64>,
    theirs: std::collections::BTreeMap<u32, u64>,
    compared: u32,
    differed: u32,
    first: Option<u32>,
    last_compared: Option<u32>,
}

/// Hashes kept waiting for their match, per side: a peer this far behind
/// (or ahead) has bigger problems, and the stale ones go.
const DESYNC_PENDING: usize = 32;

impl DesyncCheck {
    /// Take in new hashes from either side; every tick both now have is
    /// compared. Returns the mismatches found, (tick, ours, theirs).
    fn take(&mut self, ours: Vec<(u32, u64)>, theirs: Vec<(u32, u64)>) -> Vec<(u32, u64, u64)> {
        self.ours.extend(ours);
        self.theirs.extend(theirs);
        let both: Vec<u32> = self.ours.keys().filter(|t| self.theirs.contains_key(t)).copied().collect();
        let mut bad = Vec::new();
        for tick in both {
            let ours = self.ours.remove(&tick).unwrap();
            let theirs = self.theirs.remove(&tick).unwrap();
            self.compared += 1;
            self.last_compared = Some(tick);
            if ours != theirs {
                self.differed += 1;
                self.first.get_or_insert(tick);
                bad.push((tick, ours, theirs));
            }
        }
        // A side's hash of a tick older than the other side's newest
        // will never be matched (each side's hashes come in tick order).
        // Nor anything older than the last tick compared.
        let newest_theirs = self.theirs.keys().next_back().copied().max(self.last_compared);
        let newest_ours = self.ours.keys().next_back().copied().max(self.last_compared);
        for (mine, newest) in [(&mut self.ours, newest_theirs), (&mut self.theirs, newest_ours)] {
            if let Some(newest) = newest {
                mine.retain(|&t, _| t > newest);
            }
            while mine.len() > DESYNC_PENDING {
                mine.pop_first();
            }
        }
        bad
    }
}

/// Both consoles' views of a frame for the logs: each console's view of
/// each player's HP and lane (Star Force 3's `lane << 16 | HP`, player 1
/// in the high half). Star Force 3 only: it is the only game that
/// reports views so far, and another would need its own reading.
fn describe_split_views(views: [u64; 2]) -> String {
    let player = |v: u64, p: usize| {
        let w = (v >> (32 * (1 - p))) as u32;
        format!("P{} hp {} lane {}", p + 1, w & 0xffff, w >> 16)
    };
    let console = |v: u64| format!("{}, {}", player(v, 0), player(v, 1));
    format!("P1's console {}; P2's console {}", console(views[0]), console(views[1]))
}

/// The console check's totals for the netplay log's end.
/// The sound's gaps over the match, from
/// [`glitches`](crate::audio::glitches): what a PC too slow for its
/// ticks sounds like, so a log tells whether that is what was heard.
fn describe_sound_gaps([short, missing, silent, reprimes, skips, switches]: [u32; 6]) -> String {
    let mode = format!("{:?}", crate::audio::edges::gap_mode()).to_lowercase();
    if short == 0 && silent == 0 && skips == 0 && switches == 0 {
        return format!("sound: no gaps (gap mode {mode})");
    }
    // Missing frames are at the 48 kHz mix rate; silent fills are 512
    // of them each, roughly.
    format!(
        "sound: {short} short fills ({:.0} ms missing), {reprimes} ran dry ({silent} silent fills), {skips} backlogs skipped, {switches} stretcher switches (gap mode {mode})",
        missing as f64 / 48.0
    )
}

fn describe_console_checks(c: &tango_match::split::SplitCheck) -> String {
    if c.compared == 0 && c.unmatched == 0 && c.pending() == 0 {
        // Only Star Force 3's whole pairs (sim 10 on) report views.
        return "console checks: not run (no console views)".to_string();
    }
    let differed = match c.first {
        Some(first) => format!("{} differed (the first at tick {})", c.differed, first.tick),
        None => "all agreed".to_string(),
    };
    let mut what = format!(
        "console checks: {} frames compared, {differed}, {} unmatched, {} unanswered at the end",
        c.compared,
        c.unmatched,
        c.pending()
    );
    if let Some(o) = c.one_sided {
        what += &format!(", one console alone from tick {}", o.tick);
    }
    if c.duplicates > 0 {
        what += &format!(", {} reported twice", c.duplicates);
    }
    what
}

/// A per-tick timing log for latency work, written only when the
/// directory in `SANGO_DIAG_DIR` is set, or a file `sango-log.on` sits
/// beside the executable (then into `logs/` there). Each line, times in
/// µs on the process's diagnostics clock: the tick's start, its input
/// tick, the local keys, when the advance returned, when the frame was
/// handed over, the rollback depth, local lead, skew, the pacer's target
/// fps, when the local keys last changed on the host side, and when the
/// host last read a frame; then the display times, and last the clock
/// sync: tick phase (µs), true round trip (µs) and the pacer's period
/// factor.
struct TimingLog {
    out: std::io::BufWriter<std::fs::File>,
    lines: u32,
}

impl TimingLog {
    fn open(local_player: usize) -> Option<TimingLog> {
        let dir: std::path::PathBuf = match std::env::var_os("SANGO_DIAG_DIR") {
            Some(dir) => dir.into(),
            None => {
                let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
                if !exe_dir.join("sango-log.on").exists() {
                    return None;
                }
                exe_dir.join("logs")
            }
        };
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("timing_{}_p{local_player}.log", std::process::id()));
        let file = std::fs::File::create(&path).ok()?;
        log::info!("sango diag: timing log {}", path.display());
        Some(TimingLog {
            out: std::io::BufWriter::new(file),
            lines: 0,
        })
    }

    fn us(&self) -> u64 {
        crate::diag::now_us()
    }
}

impl PvpDriver {
    /// The pacer runs untrimmed while the match holds (paused, stalled,
    /// at the gate).
    /// Whether the clock sync's phase says we run a tick ahead of the peer
    /// ([`PHASE_HOLD_US`]), and the last such hold is long enough ago for
    /// the phase to show its effect ([`PHASE_HOLD_EVERY`]).
    fn phase_hold_due(&self) -> bool {
        if self.phase_held_at.is_some_and(|t| t.elapsed() < PHASE_HOLD_EVERY) {
            return false;
        }
        self.ctx
            .in_match
            .sync()
            .phase_us
            .is_some_and(|p| p.is_finite() && p < -PHASE_HOLD_US)
    }

    fn hold_governor(&mut self) {
        self.period_scale = 1.0;
        self.ctx.metrics.period_scale.store(1.0f64.to_bits(), Ordering::Relaxed);
    }

    /// Once both sides are primed, fix when tick 0 runs: the instant the
    /// clock sync agrees with the peer (the later prime time plus a margin,
    /// the same moment on both PCs), or now if the clock samples don't come.
    /// `None` while the gate stays shut.
    fn agree_start(&mut self) -> Option<web_time::Instant> {
        if !self.ctx.peer_primed.load(Ordering::Acquire) {
            return None;
        }
        let now = web_time::Instant::now();
        let both_since = *self.both_primed_at.get_or_insert(now);
        let (start, how) = match self.ctx.in_match.agreed_start() {
            Some(at) => (at, "agreed"),
            None if now.saturating_duration_since(both_since) >= AGREED_START_WAIT => (now, "unagreed"),
            None => return None,
        };
        self.start_at = Some(start);
        let sync = self.ctx.in_match.sync();
        let what = format!(
            "start {how}, in {:.1} ms; clock offset {:.2} ms from {} samples, ntp rtt {:.2} ms",
            start.saturating_duration_since(now).as_secs_f64() * 1000.0,
            sync.theta_us.map_or(f64::NAN, |t| t as f64 / 1000.0),
            sync.ntp_samples,
            sync.ntp_rtt_us.map_or(f32::NAN, |r| r / 1000.0),
        );
        log::info!("pvp: {what}");
        if let Some(n) = self.netlog.as_mut() {
            n.event(&what);
        }
        Some(start)
    }

    /// A desync check failed: the two simulations differ at `tick`. Said
    /// once in sango.log and the netplay log (every later check differs
    /// too: they never meet again), counted for the session's readout.
    /// The match plays on.
    fn report_desync(&mut self, tick: u32, ours: u64, theirs: u64) {
        let m = &self.ctx.metrics;
        m.desyncs.fetch_add(1, Ordering::Relaxed);
        if m.first_desync_tick
            .compare_exchange(u32::MAX, tick, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            log::warn!(
                "pvp: desync at tick {tick}: the two simulations differ (our state hash {ours:016x}, the peer's {theirs:016x})"
            );
            if let Some(n) = self.netlog.as_mut() {
                n.event(&format!("desync at tick {tick} (our hash {ours:016x}, peer {theirs:016x})"));
            }
        }
    }

    /// The console check failed: the pair's two consoles saw one battle
    /// frame differently, so player 1's console and player 2's are
    /// playing out two different fights (both PCs alike, which is why
    /// the desync check can't see it). Said once in sango.log and the
    /// netplay log, counted for the session's readout. The match plays
    /// on.
    fn report_split(&mut self, split: tango_match::split::Split) {
        let m = &self.ctx.metrics;
        m.splits.fetch_add(1, Ordering::Relaxed);
        if m.first_split(split.tick, split.round()) {
            let what = format!(
                "consoles split at tick {} (P1's console tick {}, P2's {}), round {} frame {}: {}",
                split.tick,
                split.ticks[0],
                split.ticks[1],
                split.round(),
                split.frame_in_round(),
                describe_split_views(split.views),
            );
            log::warn!("pvp: {what}");
            if let Some(n) = self.netlog.as_mut() {
                n.event(&what);
            }
        }
    }

    /// The console check failed the other way: a run of battle frames
    /// only one console reported ([`tango_match::split::OneSided`]), so
    /// the two no longer step through the same frames and nothing pairs
    /// up to differ. Said once in sango.log and the netplay log; the
    /// first split, if no frame differed before it.
    fn report_one_sided(&mut self, o: tango_match::split::OneSided) {
        self.ctx.metrics.first_split(o.tick, o.round());
        let what = format!(
            "consoles split at tick {}: from round {} frame {}, only P{}'s console reported battle frames ({} in a row, none compared)",
            o.tick,
            o.round(),
            o.frame_in_round(),
            o.seat + 1,
            tango_match::split::ONE_SIDED_RUN,
        );
        log::warn!("pvp: {what}");
        if let Some(n) = self.netlog.as_mut() {
            n.event(&what);
        }
    }

    /// Advance the match one tick. `false` once it's over — cancelled,
    /// a dead link, or a failed advance — after which the host calls
    /// [`PvpDriver::finish`].
    pub fn tick(&mut self) -> bool {
        if self.ctx.cancel.is_cancelled() {
            return false;
        }
        if self.ctx.drive_paused.paused() {
            if let Some(n) = self.netlog.as_mut() {
                n.paused();
            }
            self.hold_governor();
            // Nor toward the stall trip: the peer's silence is counted
            // afresh once the reconnect lets the match go.
            self.last_heard = web_time::Instant::now();
            // The link may come back on another route (direct or TURN):
            // its normal arrival is learnt afresh.
            self.arrival.reset();
            self.ctx.metrics.stall_quiet_ms.store(0, Ordering::Relaxed);
            // Paused time doesn't count toward the gate's sample wait.
            if self.start_at.is_none() {
                self.both_primed_at = None;
            }
            // The reconnect supervisor releases the gate on every
            // exit path. Nothing to advance meanwhile, so the tick
            // goes back to the host — which is also what lets a
            // browser pause without a thread to park.
            return true;
        }

        // The ready gate. Reaching `tick` means our own pair is primed;
        // hold here until the peer says the same, so both sides start
        // within a round trip of each other.
        //
        // Advancing alone is not merely early — `advance` buffers a
        // local input per tick that the absent peer cannot match, the
        // guess-ahead cap would soon hold it, and a hold without the
        // peer's inputs for `STALL_TRIP` is what the supervisor's stall
        // watch reads as a dead link, tearing the transport down for a
        // reconnect the peer never needed. Idling here holds nothing, so
        // the watch stays quiet however long the slower machine takes;
        // the in-match heartbeat runs off its own task and keeps the link
        // alive meanwhile.
        //
        // The wait is bounded without a timer: a peer that never primes
        // fails its own boot (`MAX_PRIME_TICKS`) and tears down, which
        // reaches us as the control channel's `Goodbye` or EOF.
        //
        // Once both are primed, the gate stays shut until the agreed
        // start, so both PCs run tick 0 at the same moment rather than a
        // one-way trip plus a pacer slot apart. The host's pacer sleeps
        // to it ([`crate::Drive::pace`]); this check is what holds a host
        // that doesn't.
        //
        // The tick that fixes the start still returns, even when the start
        // is now: the pacer applies it first, so tick 0 runs at it and
        // tick 1 a period later.
        let Some(start_at) = self.start_at else {
            self.last_heard = web_time::Instant::now();
            self.agree_start();
            return true;
        };
        if web_time::Instant::now() < start_at {
            self.last_heard = web_time::Instant::now();
            return true;
        }

        // Live present-delay adjustment from the footer slider.
        let pd = self.ctx.frame_delay.load(Ordering::Relaxed);
        if pd != self.match_.present_delay() {
            self.match_.set_present_delay(pd);
        }

        // Drain the network before advancing: every confirmed tick we
        // ingest now is a rollback we don't take deeper.
        let t_start = web_time::Instant::now();
        let mut received = 0u32;
        let mut remote_changes = 0u32;
        for input in self.ctx.event_rx.try_iter() {
            received += 1;
            let keys = input.joyflags as u32;
            if keys != self.last_remote_keys {
                remote_changes += 1;
                self.last_remote_keys = keys;
            }
            self.match_
                .add_remote_input(host_input_of_wire(&input), input.tick_advantage);
        }
        // Sample the skew before `advance` enqueues this tick's local
        // input, so our half matches the advantage we ship the peer.
        let skew = self.match_.skew();
        if received > 0 {
            self.last_heard = t_start;
            // The lead, floored at 0 like the speculation balance it's
            // read from.
            self.arrival.learn(self.match_.speculation_balance() + pd as i32, skew);
        }

        // The guess-ahead cap: the next tick would present a frame
        // guessed further past the peer's last input than the peer's
        // inputs are normally late by plus `LATE_HOLD_TICKS` (within
        // `GUESS_AHEAD_CAP`..=`GUESS_AHEAD_CEILING`), or the peer runs
        // behind in wall time, or is alive but not ticking (it holds), by
        // more than the plain cap allowed (see `arrival`). Its inputs have
        // stopped coming, or it has fallen behind. A shorter run of lost datagrams is guessed through: the
        // next datagram carries the whole unacked window, and the gap costs
        // one deeper rollback instead of a pause on both PCs.
        //
        // Hold here instead: the in-match heartbeat keeps
        // the redundancy window + acks flowing while we wait, the host
        // keeps pacing, and the supervisor decides from how long the
        // peer stays quiet whether this is a reconnect. The screen stands
        // still meanwhile rather than running on guesses that a rollback
        // would have to undo all at once.
        //
        // But hold for late inputs ONLY when advancing can't settle
        // anything (the offset rule is the exception: it holds while the
        // peer's inputs arrive, and each one closes the offset). `advance` is
        // the sole thing that drains the local queue (it matches buffered
        // remote inputs against local ones and confirms the pairs); merely
        // ingesting remote inputs above just buffers them. So if the peer
        // is feeding us matchable inputs — exactly the case as an outage
        // ends, or during a post-reconnect resend burst — we must keep
        // advancing to settle them: each such advance nets the queue
        // *down* or level (drains ≥1, adds 1 local), so the guess never
        // goes deeper. Holding whenever over the cap instead could leave
        // those inputs unconsumed — the queue never drains and the link
        // "reconnects but never resumes". (With a fixed frame delay an
        // advance never lands over the cap anyway; lowering the delay
        // mid-match can leave one there, until the peer catches up.)
        let queue_len = self.match_.local_queue_length() as u32;
        self.ctx.metrics.queue_len.store(queue_len, Ordering::Relaxed);
        let guess_cap = self.arrival.allowed_depth(pd);
        let peer_idle = self.ctx.in_match.peer_idle(PEER_IDLE_AFTER);
        let mut rule = self.arrival.hold(self.match_.next_speculation_depth(), pd, peer_idle);
        if rule == Hold::No && self.phase_hold_due() {
            rule = Hold::Phase;
            self.phase_held_at = Some(t_start);
        }
        if matches!(rule, Hold::Offset | Hold::Phase) || (rule != Hold::No && self.match_.matchable() == 0) {
            // Block on the event queue rather than poll it: the only
            // thing that clears a stall is the peer's next input, and
            // it arrives exactly here. Ingest it and loop — the drain
            // + stall re-check above decide whether we're unstuck.
            // The only thing that clears a stall is the peer's
            // next input. Take whatever has landed and give the
            // tick back; the drain + stall re-check above decide
            // next time whether we're unstuck. A dead channel
            // yields too — the supervisor owns what happens next,
            // and spinning on it would burn the host's loop.
            if let Ok(input) = self.ctx.event_rx.try_recv() {
                self.last_remote_keys = input.joyflags as u32;
                self.match_
                    .add_remote_input(host_input_of_wire(&input), input.tick_advantage);
                self.last_heard = web_time::Instant::now();
            }
            let held = self.held.get_or_insert((t_start, 0, rule));
            held.1 += 1;
            let quiet_ms = self.last_heard.elapsed().as_millis().clamp(1, u32::MAX as u128) as u32;
            self.ctx.metrics.stall_quiet_ms.store(quiet_ms, Ordering::Relaxed);
            if let Some(n) = self.netlog.as_mut() {
                n.stalled();
            }
            self.hold_governor();
            return true;
        }
        self.ctx.metrics.stall_quiet_ms.store(0, Ordering::Relaxed);
        if let Some((since, ticks, rule)) = self.held.take() {
            let held_for = since.elapsed();
            let rule = match rule {
                Hold::Late => format!("inputs late, cap {guess_cap}"),
                Hold::Idle => "peer not ticking".to_string(),
                Hold::Offset => "peer behind".to_string(),
                Hold::Phase => "a tick ahead".to_string(),
                Hold::No => "?".to_string(),
            };
            if held_for >= HOLD_LOG_MIN {
                let what = format!(
                    "held at the guess-ahead cap for {:.0} ms ({ticks} ticks, {rule})",
                    held_for.as_secs_f64() * 1000.0
                );
                log::info!("pvp: {what}");
                if let Some(n) = self.netlog.as_mut() {
                    n.event(&what);
                }
            } else {
                log::debug!("pvp: held briefly at the guess-ahead cap ({ticks} ticks, {rule})");
            }
        }

        self.ctx.metrics.skew.store(skew, Ordering::Relaxed);

        let t_enter = self.timing.as_ref().map(|t| t.us());
        let mut local = self.ctx.local_input.load();
        local.keys &= tango_match::keys::MASK;
        let input = self.match_.prepare(local);
        let input_tick = input.tick();
        let tick_deadline = self.tick_deadline.take().unwrap_or(t_start);

        // Ship this tick's local input before simulating it: the packet
        // needs nothing the advance produces, and every millisecond it
        // waited behind one — a whole re-simulation on a rollback frame —
        // would be latency the peer's prediction has to cover.
        // Push-before-send semantics live in the pump; a transport error
        // is non-terminal (the heartbeat retransmits once the reconnect
        // swaps a live channel back in).
        if self
            .ctx
            .sender
            .send(&wire_input_of(
                input.input(),
                input.tick_advantage(),
                tick_deadline,
                t_start,
            ))
            .is_err()
        {
            log::warn!("pvp: send pump terminated; ending match");
            self.ctx.end.mark_disconnect(MatchDisconnect::RemoteUnknown);
            self.ctx.cancel.cancel();
            return false;
        }

        // Keep taking the peer's inputs while the advance simulates: one
        // that lands during a rollback's re-simulation confirms its row
        // there, under the save the rollback takes anyway, instead of
        // being speculated and, when its change was guessed wrong, rolled
        // back to again next tick. It settles exactly as if it had been
        // drained above (see `tango_match::Match::advance_with`); it
        // counts toward this tick's `received`, as the drain above does.
        // Debug tab: hold back frames that may show a guessed input
        // (`tango_match::Match::set_hold_guessed`), from the next advance
        // on whenever it changes.
        let hold = super::HOLD_GUESSED.load(Ordering::Relaxed);
        if hold != self.hold_applied {
            self.hold_applied = hold;
            let delay = if hold { self.peer_input_delay } else { None };
            self.match_.set_hold_guessed(delay);
            if let Some(n) = self.netlog.as_mut() {
                n.event(&match (hold, delay) {
                    (true, Some(d)) => format!("hold guessed frames on (peer input delay {d})"),
                    (true, None) => "hold guessed frames: not known for this game".to_string(),
                    (false, _) => format!("hold guessed frames off, {} held", self.match_.held_ticks()),
                });
            }
        }
        let received_before = received;
        let event_rx = &self.ctx.event_rx;
        let last_remote_keys = &mut self.last_remote_keys;
        let poll = |arrivals: &mut tango_match::Arrivals<'_, '_>| {
            for input in event_rx.try_iter() {
                received += 1;
                let keys = input.joyflags as u32;
                if keys != *last_remote_keys {
                    remote_changes += 1;
                    *last_remote_keys = keys;
                }
                arrivals.add_remote_input(host_input_of_wire(&input), input.tick_advantage);
            }
        };
        let advanced = match self.match_.advance_with(input, poll) {
            Ok(r) => r,
            Err(e) => {
                log::error!("pvp: sio advance failed: {e}");
                self.ctx.cancel.cancel();
                return false;
            }
        };
        // The tester's slow PC (Debug tab): a late frame, or rollbacks
        // that take longer than this PC's do.
        let stall = tango_net::netsim::stall_for(self.match_.last_rollback_depth() > 0);
        if !stall.is_zero() {
            std::thread::sleep(stall);
        }
        if received > received_before {
            self.last_heard = web_time::Instant::now();
        }
        self.ctx
            .metrics
            .depth
            .store(self.match_.last_rollback_depth(), Ordering::Relaxed);
        let t_advanced = self.timing.as_ref().map(|t| t.us());
        let advance_us = t_start.elapsed().as_micros() as u64;

        // A successful advance returns every row it settled. Nothing else
        // settles the engine, so every early return below is already consumed
        // and teardown has no tail path.
        let tango_match::Advance { confirmed_inputs } = advanced;
        self.confirmed_through += confirmed_inputs.len() as u32;
        let (samples, events, views) = match self.match_.telemetry() {
            Some(telemetry) => {
                let mut store = telemetry.lock().unwrap();
                let (samples, events) = store.take_through(self.confirmed_through);
                // Tick `t` is simulated from input row `t`, so only the
                // ticks below the confirmed row count are final: a view
                // compared once must never be re-simulated differently.
                let views = match self.confirmed_through.checked_sub(1) {
                    Some(last) => store.take_views_through(last),
                    None => Vec::new(),
                };
                (samples, events, views)
            }
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
        let match_ended = events
            .iter()
            .any(|(_, event)| matches!(event, telemetry::Event::MatchEnded));
        if let Some(w) = self.ctx.replay_writer.as_mut() {
            for inputs in &confirmed_inputs {
                if let Err(e) = w.write_input(inputs.map(replay_input_of)) {
                    log::warn!("pvp: replay write failed (recording stops): {e}");
                    self.ctx.replay_writer = None;
                    break;
                }
            }
        }
        if let Some(s) = self.ctx.spectate.as_mut() {
            for inputs in &confirmed_inputs {
                s.push(inputs.map(replay_input_of));
            }
            // A settled round end: the score for the public list.
            let mut scored = false;
            for (_, event) in &events {
                if let telemetry::Event::RoundEnded { outcome: Some(outcome) } = event {
                    match outcome {
                        telemetry::Outcome::P0Win => self.rounds_won[0] += 1,
                        telemetry::Outcome::P1Win => self.rounds_won[1] += 1,
                        telemetry::Outcome::Draw => {}
                    }
                    scored = true;
                }
            }
            if scored {
                s.score(self.rounds_won);
            }
            // HP and the gauge, about once a second, from the newest
            // settled sample.
            if self.confirmed_through >= self.live_sent_at + LIVE_EVERY_TICKS {
                if let Some((_, obs)) = samples.last() {
                    s.live(&obs.units, obs.gauge, obs.custom, obs.turn);
                    self.live_sent_at = self.confirmed_through;
                }
            }
            // A spectator wants a snapshot of now: the settled state,
            // which rollback keeps anyway, is exactly the confirmed one.
            let wanted = self
                .snapshot_wanted
                .as_ref()
                .is_some_and(|w| w.swap(false, Ordering::Relaxed));
            let test = self.snapshot_wanted.is_some()
                && super::SNAPSHOT_TEST.load(Ordering::Relaxed)
                && self.confirmed_through >= self.test_snapshot_at + super::SNAPSHOT_TEST_EVERY;
            if wanted || test {
                let mut raw = self.snapshot_buffer.lock().unwrap().take().unwrap_or_default();
                let t = web_time::Instant::now();
                match self.match_.export_settled_into(&mut raw) {
                    Some(frame) if frame <= self.confirmed_through => {
                        let took = t.elapsed();
                        log::info!(
                            "spectate: snapshot of frame {frame} for a viewer ({:.1} MB, copied in {took:.1?}){}",
                            raw.len() as f64 / 1e6,
                            if wanted { "" } else { " (Debug test)" }
                        );
                        if let Some(n) = self.netlog.as_mut() {
                            n.event(&format!(
                                "spectate snapshot of frame {frame} copied in {:.2} ms{}",
                                took.as_secs_f64() * 1e3,
                                if wanted { "" } else { " (Debug test)" }
                            ));
                        }
                        self.test_snapshot_at = self.confirmed_through;
                        s.snapshot(frame, super::snapshots::SnapshotBytes::new(raw, &self.snapshot_buffer));
                    }
                    Some(frame) => {
                        log::warn!("spectate: the settled state is at {frame}, past the {} ticks sent", self.confirmed_through)
                    }
                    None => log::info!("spectate: this game's engine can't export its state"),
                }
            }
        }
        if !samples.is_empty() || !events.is_empty() {
            self.ctx.fold_confirmed_telemetry(samples, events);
        }

        // The in-match desync check: our settled-state hashes go to the
        // peer (the newest rides every datagram until the next), the
        // peer's come back, and each tick both sides hashed is compared.
        let ours = self.match_.take_state_hashes();
        if let Some(&(tick, hash)) = ours.last() {
            self.ctx.in_match.set_state_hash(tick, hash);
        }
        let theirs = self.ctx.in_match.take_peer_state_hashes();
        if !ours.is_empty() || !theirs.is_empty() {
            for (tick, ours, theirs) in self.desync.take(ours, theirs) {
                self.report_desync(tick, ours, theirs);
            }
        }

        // The console check: each settled battle frame as the two
        // consoles saw it.
        if !views.is_empty() {
            let one_sided = self.split.one_sided.is_some();
            for split in self.split.take(views) {
                self.report_split(split);
            }
            if let (false, Some(o)) = (one_sided, self.split.one_sided) {
                self.report_one_sided(o);
            }
        }

        // The players abandoned the match in-game before any battle
        // (the store's abort latch — see it for why this needs no
        // confirmation wait): end uncleanly, right now. The peer's
        // simulation raises the same latch on the same pair tick, so
        // both sessions end together — neither side's teardown reads
        // as a disconnect to the other (the supervisor checks this
        // flag on every trip).
        if self
            .match_
            .telemetry()
            .is_some_and(|handle| handle.lock().unwrap().aborted())
        {
            log::info!("pvp: match aborted in-game before any battle; ending uncleanly");
            self.ctx.end.aborted.store(true, Ordering::Release);
            self.ctx.cancel.cancel();
            return false;
        }

        // Completion: the games' own match-end path ran (confirmed —
        // both peers see it at the same pair tick). No runout needed:
        // the anchor fires after the result screens have played.
        if match_ended {
            self.ctx.completed.store(true, Ordering::Release);
        }
        if self.ctx.completed.load(Ordering::Acquire) && !self.fired_end_of_match {
            self.fired_end_of_match = true;
            let first_completion = {
                let mut completed_at = self.ctx.end.local_ended_at.lock().unwrap();
                if completed_at.is_some() {
                    false
                } else {
                    *completed_at = Some(web_time::Instant::now());
                    true
                }
            };
            if first_completion {
                // In-band EndOfMatch: rides the same ordered seq stream
                // as inputs, so the peer sees it exactly once and only
                // after every preceding input.
                let in_match = self.ctx.in_match.clone();
                tango_platform::spawn(async move {
                    if let Err(e) = in_match.send_end_of_match().await {
                        log::warn!("pvp: send EndOfMatch failed: {e}");
                    }
                });
                // Wall-clock fallback wake so `is_ended` is rechecked
                // even if the peer never sends EndOfMatch.
                let wake = self.ctx.wake.clone();
                tango_platform::spawn(async move {
                    tango_platform::sleep(PEER_END_GRACE).await;
                    wake.notify_one();
                });
            }
        }

        // The network conditions tester's changes, as they happen.
        let tester = tango_net::netsim::take_changes();
        if let Some(n) = self.netlog.as_mut() {
            for change in &tester {
                n.event(change);
            }
        }

        // Present the local screen to the UI. (Audio needs no push —
        // the output stream pulls it straight off the pair.)
        // The host's display renderer, applied when it changes.
        let renderer = self.ctx.display_renderer.load(Ordering::Relaxed);
        if self.display_applied != Some(renderer) {
            let renderer_now = tango_match::DisplayRenderer::from_bits(renderer);
            self.match_.set_display_renderer(renderer_now);
            self.display_applied = Some(renderer);
            if let Some(n) = self.netlog.as_mut() {
                n.event(&super::netlog::display_renderer_event(renderer_now));
                if let Some(jit) = self.match_.jit_active() {
                    n.event(if jit { "cpu jit" } else { "cpu interpreter" });
                }
            }
        }
        self.match_.set_display_share(self.ctx.screen.share());
        // Past the game's match end the picture holds: the session runs on
        // for the end handshake (up to a few frames, or seconds when the
        // peer is slow), and what the game draws then is its way out of
        // the battle, cut short when Sango leaves. The local console's
        // own end counts before it is confirmed; a rollback that takes it
        // back lets the picture go on.
        let past_end = self.ctx.completed.load(Ordering::Acquire)
            || self.match_.telemetry().is_some_and(|t| {
                t.lock()
                    .unwrap()
                    .events()
                    .iter()
                    .any(|(_, e)| matches!(e, telemetry::Event::MatchEnded))
            });
        if past_end {
            // Nothing published: the last frame stays on screen.
        } else if let Some((scale, frame)) = self.match_.frame_scaled_shared(&mut self.spare) {
            self.ctx.screen.put_shared(scale, frame, &mut self.spare);
            self.ctx.screen.push_main_engine(self.match_.main_engine_upper());
        }
        self.ctx.tps_counter.lock().unwrap().mark();
        self.ctx.wake.notify_one();
        let sync = self.ctx.in_match.sync();
        if let (Some(log), Some(t_enter), Some(t_advanced)) = (self.timing.as_mut(), t_enter, t_advanced) {
            use std::io::Write as _;
            let t_published = log.us();
            let _ = writeln!(
                log.out,
                "{t_enter} {input_tick} {:x} {t_advanced} {t_published} {} {queue_len} {skew} {:.2} {} {} {} {} {} {} {} {} {} {} {:.0} {:.0} {:.6}",
                local.keys,
                self.match_.last_rollback_depth(),
                f32::from_bits(self.ctx.metrics.fps_target.load(Ordering::Relaxed)),
                crate::diag::INPUT_CHANGED_US.load(Ordering::Relaxed),
                crate::diag::FRAME_READ_US.load(Ordering::Relaxed),
                crate::diag::FRAME_WRITTEN.load(Ordering::Relaxed),
                crate::diag::FRAME_READ.load(Ordering::Relaxed),
                crate::diag::FRAME_DRAWN_US.load(Ordering::Relaxed),
                crate::diag::FRAME_DRAWN.load(Ordering::Relaxed),
                // The first present carrying a new frame: acquired,
                // submitted, presented, and that frame's count.
                crate::diag::PRESENT_ACQUIRED_US.load(Ordering::Relaxed),
                crate::diag::PRESENT_SUBMITTED_US.load(Ordering::Relaxed),
                crate::diag::PRESENT_DONE_US.load(Ordering::Relaxed),
                crate::diag::PRESENT_FRAME.load(Ordering::Acquire),
                sync.phase_us.unwrap_or(f32::NAN),
                sync.rtt_us.unwrap_or(f32::NAN),
                self.period_scale,
            );
            log.lines += 1;
            if log.lines % 120 == 0 {
                let _ = log.out.flush();
            }
        }

        if let Some(n) = self.netlog.as_mut() {
            n.tick(
                super::netlog::Tick {
                    tick: input_tick,
                    start: t_start,
                    advance_us,
                    total_us: t_start.elapsed().as_micros() as u64,
                    received,
                    queue_len,
                    skew,
                    depth: self.match_.last_rollback_depth(),
                    local_keys: local.keys as u32,
                    frame_delay: pd,
                    fps_target: f32::from_bits(self.ctx.metrics.fps_target.load(Ordering::Relaxed)),
                    work: self.match_.take_work(),
                    remote_changes,
                    phase_us: sync.phase_us,
                    rtt_true_us: sync.rtt_us,
                    period_scale: self.period_scale,
                    guess_cap,
                    arrival_lead: self.arrival.baseline(),
                },
                &self.ctx.link,
            );
        }

        // Whatever the host is arranging to show, handed over each tick:
        // a console composes nothing for a screen nobody is looking at,
        // and the setting behind this can move mid-match.
        self.match_
            .set_displayed_screens(self.ctx.displayed_screens.load(Ordering::Relaxed));

        // Clock sync: only the leading peer shaves tick rate, and only
        // once the presented frame actually speculates past the present
        // delay. Between the peer's arrivals it sees the skew and balance
        // of the last one: a gap in delivery grows both a tick at a time,
        // which is lateness in flight, not a lead to shave, and shaving it
        // would make lost datagrams slow the game.
        let (throttle_skew, throttle_balance) =
            self.arrival.throttler_inputs(received > 0, skew, self.match_.speculation_balance());
        let slowdown = self.throttler.step(throttle_skew, throttle_balance);
        let target = self.expected_fps - slowdown;
        self.ctx.metrics.fps_target.store(target.to_bits(), Ordering::Relaxed);

        // Phase sync: line the two pacers' ticks up to well under a tick,
        // which the throttler leaves alone (it only acts on whole ticks
        // past the present delay). The trim reaches the pacer alone, never
        // the fps target, so the audio pitch doesn't move. An EndOfMatch
        // either way shifts the seq/tick pairing the phase comes from.
        let ended = self.fired_end_of_match || self.ctx.end.remote_ended.load(Ordering::Acquire);
        self.period_scale = self.governor.step(if ended { None } else { sync.phase_us });
        let m = &self.ctx.metrics;
        m.period_scale.store(self.period_scale.to_bits(), Ordering::Relaxed);
        m.phase_us
            .store(sync.phase_us.unwrap_or(f32::NAN).to_bits(), Ordering::Relaxed);
        m.rtt_true_us
            .store(sync.rtt_us.unwrap_or(f32::NAN).to_bits(), Ordering::Relaxed);

        true
    }

    /// Flush the replay tail and cache the match's stats. Called once,
    /// after [`PvpDriver::tick`] reports the match over — reached through
    /// [`crate::Drive::finish`], which is why a host must wind a driver
    /// down rather than drop it.
    pub fn finish(mut self) {
        // Nothing plays on after the match (a gap's loop), and a sound
        // recording (Debug tab) is saved.
        crate::audio::edges::cut();
        crate::audio::record::save_and_go_on();
        if let Some(mut n) = self.netlog.take() {
            let d = &self.desync;
            n.event(&match d.first {
                Some(first) => format!(
                    "desync checks: {} compared, {} differed, the first at tick {first}",
                    d.compared, d.differed
                ),
                None => format!("desync checks: {} compared, all agreed", d.compared),
            });
            n.event(&describe_console_checks(&self.split));
            n.event(&describe_sound_gaps(crate::audio::glitches::take()));
            if self.hold_applied {
                n.event(&format!("hold guessed frames: {} held", self.match_.held_ticks()));
            }
            let how = if self.ctx.completed.load(Ordering::Acquire) {
                "end completed".to_string()
            } else if self.ctx.end.aborted.load(Ordering::Acquire) {
                "end aborted in game".to_string()
            } else {
                match self.ctx.end.disconnect() {
                    Some(reason) => format!("end disconnect {reason:?}"),
                    None => "end closed".to_string(),
                }
            };
            n.finish(&how);
        }
        if let Some(mut s) = self.ctx.spectate.take() {
            let stats = self.ctx.stats.lock().unwrap().snapshot();
            let completed = self.ctx.completed.load(Ordering::Acquire);
            if !completed && !self.ctx.end.aborted.load(Ordering::Acquire) {
                if let Some(reason) = self.ctx.end.disconnect() {
                    s.disconnected(reason);
                }
            }
            s.finish(completed, &stats);
        }
        // Finalize (write the EOR sentinel) only if the match completed
        // — same policy as the trap engine, so an aborted match leaves
        // a truncated-but-parseable recording.
        if let Some(w) = self.ctx.replay_writer.take() {
            if self.ctx.completed.load(Ordering::Acquire) {
                if let Err(e) = w.finish() {
                    log::error!("finish replay failed: {e}");
                }
            }
            // Cache the match's stats, completed or not: the fold keeps
            // a round the match never decided (only its verdict is
            // absent), and writing the sidecar here is what spares the
            // Replays tab a full re-simulation of an aborted match — the
            // telemetry it would recover was already collected live.
            if let (Some(sink), Some(key)) = (self.ctx.stats_sink.as_ref(), self.ctx.stats_key.as_ref()) {
                let snapshot = self.ctx.stats.lock().unwrap().snapshot();
                if let Err(e) = sink.record(key, &snapshot) {
                    log::warn!("failed to write replay stats cache entry: {e}");
                }
            }
        }
    }
}

impl crate::Drive for PvpDriver {
    fn tick(&mut self) -> bool {
        PvpDriver::tick(self)
    }

    fn set_input(&mut self, input: crate::HostInput) {
        self.ctx.local_input.store(input);
    }

    fn finish(self) {
        PvpDriver::finish(self)
    }

    /// The throttler's target: the base rate minus whatever it shaved
    /// to bring the peers' clocks together.
    fn fps_target(&self) -> f32 {
        f32::from_bits(self.ctx.metrics.fps_target.load(Ordering::Relaxed))
    }

    /// The agreed start and the phase governor's trim.
    fn pace(&self) -> crate::Pace {
        crate::Pace {
            start_at: self.start_at,
            period_scale: self.period_scale,
        }
    }

    fn set_tick_deadline(&mut self, at: web_time::Instant) {
        self.tick_deadline = Some(at);
    }
}

#[cfg(test)]
mod tests {
    use super::DesyncCheck;

    #[test]
    fn console_checks_say_when_they_never_ran() {
        let mut c = tango_match::split::SplitCheck::default();
        assert_eq!(super::describe_console_checks(&c), "console checks: not run (no console views)");
        let v = |tick, seat, frame| (tick, tango_match::telemetry::ConsoleView { seat, frame, view: 1 });
        c.take([v(1, 0, 0x1_0020), v(1, 1, 0x1_0020), v(2, 0, 0x1_0021)]);
        assert_eq!(
            super::describe_console_checks(&c),
            "console checks: 1 frames compared, all agreed, 0 unmatched, 1 unanswered at the end"
        );
    }

    #[test]
    fn split_views_read_as_each_consoles_hp_and_lanes() {
        assert_eq!(
            super::describe_split_views([0x0001_0250_0000_0348, 0x0002_0250_0000_0300]),
            "P1's console P1 hp 592 lane 1, P2 hp 840 lane 0; P2's console P1 hp 592 lane 2, P2 hp 768 lane 0"
        );
    }

    #[test]
    fn desync_check_matches_ticks_whichever_side_is_first() {
        let mut d = DesyncCheck::default();
        // Ours first, theirs later; theirs first, ours later.
        assert!(d.take(vec![(60, 1), (120, 2)], vec![]).is_empty());
        assert!(d.take(vec![], vec![(60, 1)]).is_empty());
        assert!(d.take(vec![], vec![(180, 3)]).is_empty());
        assert!(d.take(vec![(180, 3)], vec![]).is_empty());
        assert_eq!((d.compared, d.differed, d.first), (2, 0, None));
        // 120 was never sent by the peer (it only sends its newest), and
        // goes once a later tick has been compared.
        assert!(d.ours.is_empty() && d.theirs.is_empty());
        // A difference is reported once per tick, with both hashes.
        assert_eq!(d.take(vec![(240, 4)], vec![(240, 5)]), vec![(240, 4, 5)]);
        assert_eq!(d.take(vec![(300, 6)], vec![(300, 7)]), vec![(300, 6, 7)]);
        assert_eq!((d.compared, d.differed, d.first), (4, 2, Some(240)));
    }

    #[test]
    fn desync_check_forgets_what_can_never_match() {
        let mut d = DesyncCheck::default();
        // The peer is far behind: our hashes wait, but only so many.
        let ours: Vec<(u32, u64)> = (1..=100).map(|i| (i * 60, i as u64)).collect();
        assert!(d.take(ours, vec![]).is_empty());
        assert_eq!(d.ours.len(), super::DESYNC_PENDING);
        // A peer hash older than everything we still hold is dropped, not
        // kept forever.
        assert!(d.take(vec![], vec![(60, 9)]).is_empty());
        assert!(d.theirs.is_empty());
        assert_eq!(d.compared, 0);
    }
}
