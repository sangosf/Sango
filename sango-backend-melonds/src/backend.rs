//! This engine as a game registration holds it.
//!
//! A `Game` registration cannot name an emulator — that is the whole
//! point of [`sango_match::Backend`] — so everything a host asks of the
//! melonDS engine arrives through one object per registered cartridge.
//! [`DsBackend`] is that object. The one thing the engine cannot know
//! is how to get a booted pair into a game's link battle, so that
//! arrives through [`GameSupport`] — the game crate's half of the deal.

use std::sync::atomic::AtomicBool;

use crate::link::Link;

/// Per-game support for the melonDS engine, implemented in the game's
/// own crate: walking a freshly booted pair into its link battle.
pub trait GameSupport: Sync {
    /// The game half of a registration's
    /// [`sim_version`](sango_match::Backend::sim_version): bump it when
    /// this game's own support starts producing a different match out of
    /// the same inputs — where the walk hands off, what it writes on the
    /// way, where a round or a match is read to begin and end. The
    /// implementations carry a line per bump, because "which recordings
    /// did this cost, and what for" is only answerable if it was written
    /// down at the time.
    fn sim_version(&self) -> u16;

    /// Whether this support can still run a match the way an older game
    /// half `sim` did, for that version's recordings. [`arm`](GameSupport::arm)
    /// and [`prime`](GameSupport::prime) then get that version instead of
    /// the current one. The default runs only the current one.
    fn replays(&self, sim: u16) -> bool {
        sim == self.sim_version()
    }

    /// See [`sango_match::Backend::peer_input_delay`]. The default: not
    /// known.
    fn peer_input_delay(&self) -> Option<u32> {
        None
    }

    /// Set up a freshly booted pair for a link battle, before anything
    /// runs on it: whatever the game keeps standing for the pair's whole
    /// life ([`Link::set_post_tick`], traps). Called on every PvP pair —
    /// the live one, a replay's display pair and its stats pair, which
    /// lands on a capture without ever walking — so a standing
    /// mechanism that changes the match must be installed here and not
    /// only by [`prime`](GameSupport::prime). The default does nothing.
    /// `sim` is the game half to run: the current
    /// [`sim_version`](GameSupport::sim_version) live, a recording's own
    /// (one [`replays`](GameSupport::replays) takes) on its replay pairs.
    fn arm(&self, link: &mut Link, sim: u16) {
        let _ = (link, sim);
    }

    /// A live match viewer's pair, primed: install whatever hides what
    /// [`Link::spectator`] keeps from viewers that the walk's traps
    /// don't (frame edits: [`Link::set_display_filter`]). Display and
    /// sound only. The default hides nothing.
    /// `roms`: each console's cart image, as it runs.
    fn spectate(&self, link: &mut Link, roms: [&[u8]; 2]) {
        let _ = (link, roms);
    }

    /// Walk a booted pair into the game's link battle. The walk must be
    /// a pure function of ROM/save/rtc/`match_type`/`rng_seed` — both
    /// peers run it on their own pairs and must reach identical state,
    /// because priming is simulation state and a difference here is a
    /// desync. Flipping `cancel` mid-walk fails it with
    /// [`Error::Cancelled`](sango_match::Error::Cancelled) — replay
    /// boots run on host worker threads whose teardown joins them.
    ///
    /// `match_type` is the mode the two players agreed on, indexed as
    /// the registration's `match_types` table lists it. Which console
    /// takes the game's own host seat is the walk's business, not the
    /// caller's: the pair is symmetric, and both peers walk both
    /// consoles, so the walk simply assigns it.
    ///
    /// `rng_seed` is the negotiated match seed
    /// ([`StartConfig::rng_seed`](sango_match::StartConfig::rng_seed);
    /// a replay boot passes the recording's). The pair boots
    /// bit-identically every match, so a game whose randomness free-runs
    /// from power-on would deal the same draws match after match — the
    /// walk reseeds the game's own RNG state from values derived here,
    /// exactly as the mgba families' primers do.
    ///
    /// `events` is the pair's lifecycle sink, exactly what the mgba
    /// primer traps close over: the walk installs the game's STANDING
    /// battle-start trap (console 0's reports
    /// [`round_started`](sango_match::telemetry::EventSink::round_started))
    /// and runs until it fires — the game's own battle-start code
    /// determines every round start, round 1's firing during priming
    /// (drained by [`Telemetry::new`] into the tick-0 baseline: the
    /// recording and its first round begin together) and the later
    /// rounds' firing live. The trap outlives the walk; the pollers
    /// never report a round start.
    ///
    /// [`Telemetry::new`]: sango_match::telemetry::Telemetry::new
    fn prime(
        &self,
        link: &mut Link,
        match_type: (u8, u8),
        rng_seed: [u8; 16],
        events: &sango_match::telemetry::EventSink,
        cancel: Option<&AtomicBool>,
        sim: u16,
    ) -> Result<(), sango_match::Error>;

    /// The telemetry reader for one console running this game. `player`
    /// is which console (and player) this poller answers for. Pure
    /// reads over that console's RAM, `None` while the game has no live
    /// battle state.
    ///
    /// Everything this game reports goes through the poller: the tick's
    /// levels come back as the observation, and the edges — chip uses,
    /// and this engine's round/match lifecycle — go into the sink as
    /// the poller catches them. A standing melonDS trap is what the
    /// mgba families use for lifecycle; this engine's anchors are RAM
    /// facts instead, so console 0's poller reads where the match
    /// stands and reports the transitions (see
    /// [`CorePoller`](sango_match::telemetry::CorePoller) for the
    /// rollback contract, including the scratch that keeps edge
    /// detection re-simulation-exact). The default reads nothing, for a
    /// game that hasn't wired telemetry up — which also means no
    /// automatic session end, the match-end report being the engine's
    /// only end signal.
    fn core_poller(&self, player: usize) -> Box<dyn sango_match::telemetry::CorePoller<crate::Nds>> {
        let _ = player;
        Box::new(|_: &mut crate::Nds| None)
    }

    /// Which of the console's screens this cart's *link battle* uses,
    /// in the mode the pair was primed into.
    ///
    /// A game that spends a netbattle on one screen names just that one
    /// and the rest follows — the pane, the video exports and the
    /// host's stylus area all come off the
    /// [`ScreenLayout`](sango_match::ScreenLayout) it produces, and a
    /// single-screen layout leaves the DS arrangement settings nothing
    /// to arrange. Per mode because a cart can differ between its own:
    /// BN5DS's Team Battle uses the touch screen where its plain
    /// subtypes don't.
    ///
    /// Played alone the cart always gets its whole console, so this is
    /// the link answer only. The default is the whole console, for a
    /// game whose battle uses the stylus throughout.
    fn pvp_screens(&self, match_type: (u8, u8)) -> crate::link::Screens {
        let _ = match_type;
        crate::link::Screens::BOTH
    }
}

/// A DS cartridge's engine support, as the engine-neutral backend its
/// registration holds. No family table here: a DS link is one cart in two
/// consoles, so there is no crossplay seat to resolve.
pub struct DsBackend {
    support: &'static (dyn GameSupport + Send + Sync),
}

impl DsBackend {
    pub const fn new(support: &'static (dyn GameSupport + Send + Sync)) -> Self {
        DsBackend { support }
    }
}

/// The engine half of every DS registration's
/// [`sim_version`](sango_match::Backend::sim_version) — this crate and
/// melonDS under it, which every cart here shares. Bump it when a match
/// on this engine stops running the way it used to for reasons that
/// have nothing to do with which cart it is: what a tick of emulated
/// time is and how it gets filled, whether execution is compiled or
/// interpreted, what a savestate carries, what the cartridge and
/// wireless servers cost, what the BIOS answers.
///
/// Every one of those has already happened, and each is written into
/// *both* games' halves below because there was nowhere else to put it
/// — the same emulator change spelled twice, once as EXE OSS 2 and once
/// as BN5DS 5. The next one is spelled here instead, once, and costs
/// exactly what it always did: every DS recording, and every DS peer on
/// an older build.
///
/// 2: the last of those. FreeBIOS's sqrt SWI takes an unsigned integer
/// and compared it signed, so every argument with bit 31 set failed the
/// very first comparison and the call came back 0. The blob the console
/// actually boots is rebuilt from the fixed source, so a cart that ever
/// takes the root of a large number gets a different answer here than
/// it did on any build before this one.
///
/// 3: the console can be blown into. A tick's input carries a mic bit
/// now ([`MIC`](sango_match::keys::MIC)), the noise it feeds is
/// generated inside the core so a rewound console hears the same static
/// twice, and the savestate carries that generator. An older build
/// reading a recording of this drops the bit and hears silence.
///
/// 4: a host takes a reply only if it was stamped at or after the
/// command that asked for it (melonds-rollback). The lower edge of that
/// window used to be a fixed video frame, which is wide enough to hold a
/// whole MP round: a round the tick boundary made the peer miss came
/// back as the *next* round's answer, and the pair read each other one
/// round stale from then on — BN5DS's link battle stopped stepping
/// outright, its WM read answering NO_DATASET every frame with the
/// wireless still up. Which replies a pair hears is what a match is made
/// of, so every DS recording predating this replays into a different
/// one.
///
/// 5: a savestate carries both 2D engines' pending sprite line. Sprites
/// are pre-rendered a line ahead of the line that reads them, so a tick
/// that ends inside the visible area — which is most of them — took a
/// state holding one the console had not composited yet, and nothing
/// carried it. A restore redrew line 0's sprites instead, which is the
/// pending line only across a frame boundary, and the rolled-back
/// console came back with them on whatever line it drew next. Those
/// pixels reach the display capture unit, and what it captures is
/// written into VRAM, so this is a match's state and not just its
/// picture.
///
/// 6: the CPUs run on melonDS's JIT ([`melonds::jit_built`]), which
/// times them differently from the interpreter every version before ran
/// on, so the same inputs make a different match. A build without the
/// JIT still makes 5. A recording of 5 replays here on the interpreter
/// ([`Boot::jit`]); one of 6 needs a build with the JIT.
const BACKEND_SIM_VERSION_INTERPRETER: u16 = 5;
const BACKEND_SIM_VERSION_JIT: u16 = 6;

/// The engine half this build makes: which of the two above its
/// consoles run.
fn backend_sim_version() -> u16 {
    if melonds::jit_built() {
        BACKEND_SIM_VERSION_JIT
    } else {
        BACKEND_SIM_VERSION_INTERPRETER
    }
}

impl sango_match::Backend for DsBackend {
    fn sim_version(&self) -> u32 {
        ((backend_sim_version() as u32) << 16) | self.support.sim_version() as u32
    }

    /// The engine half must be this one or the interpreter's (which
    /// every build still runs); the game half may be an older one the
    /// game's support still runs.
    fn replays_sim_version(&self, recorded: u32) -> bool {
        let engine = (recorded >> 16) as u16;
        (engine == backend_sim_version() || engine == BACKEND_SIM_VERSION_INTERPRETER)
            && self.support.replays(recorded as u16)
    }

    fn peer_input_delay(&self) -> Option<u32> {
        self.support.peer_input_delay()
    }

    fn screen_layout(&self, mode: sango_match::SessionMode) -> sango_match::ScreenLayout {
        match mode {
            // What `start`/`open_replay` set on the pair below.
            sango_match::SessionMode::PvP { match_type } => self.support.pvp_screens(match_type),
            // A cart played alone gets the console it shipped for.
            sango_match::SessionMode::Solo => crate::link::Screens::BOTH,
        }
        .layout()
    }

    fn keys_mask(&self) -> u32 {
        crate::link::KEYS_MASK
    }

    #[cfg(target_arch = "wasm32")]
    fn prepare(&self, consoles: u32) {
        // The workers' bootstrap needs the app's glue URL, and the
        // host's word for it beats melonds-rollback's stack-trace
        // guesswork whenever the host has given one.
        if let Some(url) = sango_match::hosting::wasm_glue_url() {
            melonds_rollback::set_worker_shim_url(url);
        }
        // Spawn the link workers while the session build is still
        // yielding — see the trait doc and melonds_rollback's own.
        melonds_rollback::warm_workers(consoles as usize);
    }

    #[cfg(target_arch = "wasm32")]
    fn ready(&self, consoles: u32) -> bool {
        melonds_rollback::workers_ready(consoles as usize)
    }

    fn tps(&self) -> num_rational::Ratio<u32> {
        crate::link::TPS
    }

    fn start(&self, config: sango_match::StartConfig) -> Result<sango_match::Match, sango_match::Error> {
        // Each console runs its own player's cart: usually the same
        // one, but two versions that link with each other (Star Force
        // 3's Red Joker and Black Ace) are two images.
        let mut link = Link::new_pair_with_firmware_colors(config.roms, config.saves, config.rtc, config.firmware_colors)
            .map_err(|e| sango_match::Error::Backend(Box::new(e)))?;
        link.set_screens(self.support.pvp_screens(config.match_type));
        let sim = self.support.sim_version();
        self.support.arm(&mut link, sim);

        // The sink is alive across the walk, exactly as the mgba primer
        // traps' is: the walk leaves round 1's report in it at its
        // finish, and `observe`'s `Telemetry::new` drains that into the
        // tick-0 baseline.
        let events = sango_match::telemetry::EventSink::new();
        prime_dark(
            self.support,
            &mut link,
            config.match_type,
            config.rng_seed,
            &events,
            config.cancel,
            sim,
        )?;
        let handle = observe(&mut link, self.support, events);

        // The rollback loop is the seam's — this engine contributes the
        // boot, not another copy of it.
        let mut match_ = sango_match::Match::new(link, config.local_player, config.present_delay, config.audio)?;
        match_.set_telemetry(handle);
        Ok(match_)
    }

    fn start_solo(&self, config: sango_match::SoloConfig) -> Result<sango_match::Solo, sango_match::Error> {
        // One console, no pair: the game runs from power-on exactly as
        // a lone cart would, and the ride is the seam's.
        let rtc = config.rtc.unwrap_or_else(std::time::SystemTime::now);
        let console = crate::solo::SoloConsole::new(config.rom, config.save, rtc, config.firmware_color)
            .map_err(|e| sango_match::Error::Backend(Box::new(e)))?;
        Ok(sango_match::Solo::new(console, config.audio))
    }

    fn open_replay(&self, config: sango_match::ReplayConfig) -> Result<sango_match::ReplaySet, sango_match::Error> {
        if !self.replays_sim_version(config.sim_version) {
            return Err(sango_match::Error::Unsupported("this recording's sim version can't be replayed here"));
        }
        let boot = Boot {
            support: self.support,
            roms: config.roms.clone(),
            saves: config.saves.clone(),
            firmware_colors: config.firmware_colors,
            rtc: config.rtc,
            match_type: config.match_type,
            rng_seed: config.rng_seed,
            hiding: config.hiding.clone(),
            battle_music_off: config.battle_music_off,
            sim: config.sim_version as u16,
            jit: (config.sim_version >> 16) as u16 == BACKEND_SIM_VERSION_JIT,
        };
        Ok(sango_match::ReplaySet::new(&config, boot))
    }
}

/// The engine's replay boot ([`sango_match::ReplayBoot`]): boot the
/// pair from the recording's saves and prime it exactly as the live
/// match did. The recording's input stream picks up where priming left
/// off, so the walk must reproduce the one the match ran — same saves,
/// same clock, same deterministic route.
struct Boot {
    support: &'static (dyn GameSupport + Send + Sync),
    /// Each console's cart image, as the live match ran them.
    roms: [Vec<u8>; 2],
    /// Per-seat saves as they stood when the match started.
    saves: [Vec<u8>; 2],
    firmware_colors: [Option<u8>; 2],
    /// The negotiated match clock, so the re-sim lands where the
    /// original did.
    rtc: std::time::SystemTime,
    /// The mode the recording was played in, so the walk picks the
    /// same one out of the game's menus.
    match_type: (u8, u8),
    /// The recording's match seed, so the re-primed walk seeds the
    /// game's rngs exactly as the live one did.
    rng_seed: [u8; 16],
    /// A live match's viewer: what it may see ([`Link::set_spectator`]).
    hiding: Option<std::sync::Arc<sango_match::spectator::Hiding>>,
    /// The export's own battle music choice ([`Link::set_battle_music_off`]).
    battle_music_off: Option<bool>,
    /// The game half the recording was made at, which its pairs run.
    sim: u16,
    /// Whether the recording's consoles ran on the JIT (engine half 6)
    /// or the interpreter (5): its pairs run the same.
    jit: bool,
}

impl sango_match::ReplayBoot for Boot {
    fn boot(&self, want_stats: bool, cancel: &AtomicBool) -> Result<sango_match::BootedReplay, sango_match::Error> {
        let mut link = self.pair()?;
        let events = sango_match::telemetry::EventSink::new();
        prime_dark(
            self.support,
            &mut link,
            self.match_type,
            self.rng_seed,
            &events,
            Some(cancel),
            self.sim,
        )?;
        if link.spectator().is_some() {
            self.support.spectate(&mut link, [&self.roms[0], &self.roms[1]]);
        }
        // Session tick numbering starts after the walk, observed or
        // not (the walk drives the pair through the seam's tick, so it
        // counts otherwise). Captures then carry session ticks, which
        // is what lets the stats pass land its own pair on the display
        // pair's first one.
        link.zero_clock();
        // The stats pass wants the game observed, exactly as a live
        // match is; the display pair pays for no pollers (its sink,
        // walk report and all, is dropped — a write-only stub, same as
        // the mgba display boots').
        let handle = want_stats.then(|| observe(&mut link, self.support, events));
        Ok(sango_match::BootedReplay {
            link: Box::new(link),
            telemetry: handle,
        })
    }

    /// A bare pair for the stats pass to land on the display pair's
    /// primed capture ([`sango_match::ReplaySet::stats_reusing_playback`]),
    /// skipping the second priming walk.
    ///
    /// Pure construction: the pair comes back at power-on, having run
    /// nothing, and the caller's restore is what puts it where it
    /// belongs.
    ///
    /// It used to run one throwaway frame first, on the theory that a
    /// console which has never run one is not equivalent to a console
    /// that has. What was really being papered over was melonDS keeping
    /// state a savestate did not carry — the CPUs' fetch-timing scratch,
    /// and the derived timing tables a load only rebuilt when the
    /// registers it could see had changed — which the JIT then baked
    /// into compiled blocks. The frame moved the symptom around without
    /// fixing it, and a landed pair still parted ways on screen about a
    /// minute into a recording. With that carried properly, landing
    /// straight out of construction was checked exact across whole
    /// recordings.
    fn boot_unprimed(&self, want_stats: bool) -> Result<sango_match::BootedReplay, sango_match::Error> {
        let mut link = self.pair()?;
        // The capture this pair is about to land on is a walk's handoff
        // — round 1 already opening, its report left in the sink by the
        // walk that took the capture. Reproduce the latch, since no
        // walk runs here to leave it — exactly as the mgba engine's
        // `boot_unprimed` does.
        let events = sango_match::telemetry::EventSink::new();
        events.round_started();
        let handle = want_stats.then(|| observe(&mut link, self.support, events));
        Ok(sango_match::BootedReplay {
            link: Box::new(link),
            telemetry: handle,
        })
    }
}

impl Boot {
    /// The pair at power-on, from the recording's own header. Composes
    /// the screens the live match did, so a replay of it fills the same
    /// pane and exports at the same size.
    fn pair(&self) -> Result<Link, sango_match::Error> {
        let mut link = Link::new_pair_with_firmware_colors(
            [&self.roms[0], &self.roms[1]],
            [Some(self.saves[0].as_slice()), Some(self.saves[1].as_slice())],
            self.rtc,
            self.firmware_colors,
        )
        .map_err(|e| sango_match::Error::Backend(Box::new(e)))?;
        // Before the first frame: a console keeps one regime for life.
        for player in 0..2 {
            link.console(player).set_jit(self.jit);
        }
        link.set_screens(self.support.pvp_screens(self.match_type));
        link.set_spectator(self.hiding.clone());
        link.set_battle_music_off(self.battle_music_off);
        self.support.arm(&mut link, self.sim);
        Ok(link)
    }
}

/// Run the walk with both framebuffers dark. Nothing displays a priming
/// pair, and compositing frames for it anyway is about a sixth of the
/// walk's wall clock. Emulated state is bit-identical either way — the
/// toggle skips only the framebuffer nobody reads — so peers and
/// recordings can't tell, whichever side of this change they're on.
/// Render comes back on before the pair is handed over: the boot leaves
/// the consoles as it found them, and per-seat visibility stays the
/// session's business.
fn prime_dark(
    support: &'static (dyn GameSupport + Send + Sync),
    link: &mut Link,
    match_type: (u8, u8),
    rng_seed: [u8; 16],
    events: &sango_match::telemetry::EventSink,
    cancel: Option<&AtomicBool>,
    sim: u16,
) -> Result<(), sango_match::Error> {
    for player in 0..2 {
        link.console(player).set_render(false);
    }
    let walked = support.prime(link, match_type, rng_seed, events, cancel, sim);
    for player in 0..2 {
        link.console(player).set_render(true);
    }
    walked
}

/// Arm a primed pair's telemetry: the game's pollers, which carry the
/// battle levels and — on console 0 — the poll-derived verdict and
/// match-end lifecycle (see [`GameSupport::core_poller`]). Armed only
/// after priming, so the boot's screens predate the watch; `events` is
/// the sink the walk reported into ([`GameSupport::prime`]), whose
/// round-1 report `Telemetry::new` drains into the tick-0 baseline.
/// Returns the handle the backend installs on the match for the host
/// to read.
fn observe(
    link: &mut Link,
    support: &'static (dyn GameSupport + Send + Sync),
    events: sango_match::telemetry::EventSink,
) -> sango_match::telemetry::TelemetryHandle {
    let (telemetry, handle) =
        sango_match::telemetry::Telemetry::new([support.core_poller(0), support.core_poller(1)], events);
    link.set_telemetry(telemetry);
    handle
}
