//! The melonDS link: [`sango_match::Link`] over a pair of emulated
//! DSes on emulated local wireless.
//!
//! It answers the seam's questions — how does a pair tick, snapshot,
//! restore and draw — which is what lets a
//! [`Match`](sango_match::Match) drive it.

use num_rational::Ratio;
use sango_match::telemetry::Telemetry;
use sango_match::{HostInput, Screen, ScreenLayout};

/// The rate the SPU hands samples out at.
///
/// The DS master clock is 33,513,982 Hz and the SPU emits one sample
/// every 1,024 cycles. The melonDS shim configures its output to this
/// exact rate, so rate conversion belongs to the host audio path rather
/// than happening inside the emulator first.
pub const SAMPLE_RATE: Ratio<u32> = Ratio::new_raw(
    melonds::AUDIO_SAMPLE_RATE.numerator,
    melonds::AUDIO_SAMPLE_RATE.denominator,
);

/// The DS's video framerate, which is also the rate audio production
/// scales against when a host paces the simulation faster or slower.
pub const TPS: Ratio<u32> = Ratio::new_raw(16_756_991, 280_095);

/// The DS's whole input word: the GBA's ten buttons, X and Y, and the
/// mic — which is every bit [`keys`](sango_match::keys) names, all of
/// them reaching this console.
pub const KEYS_MASK: u32 = sango_match::keys::MASK;

/// The pad half of [`KEYS_MASK`] — what melonDS's own key word takes.
/// The mic rides above it and is handed to the console separately.
const PAD_MASK: u32 = KEYS_MASK & !sango_match::keys::MIC;

/// The DS presents two identically-sized screens. Listed in the order
/// [`Link::frame`](sango_match::Link::frame) lays them out, which is
/// the console's top screen then its bottom (touch) one — left to
/// right in the composed frame rather than the console's own physical
/// stack.
const SCREENS: [Screen; 2] = [
    Screen {
        width: 256,
        height: 192,
    },
    Screen {
        width: 256,
        height: 192,
    },
];

/// One of the console's physical screens, so a [`Screens`] selection
/// names what it picks instead of indexing it. Discriminants are
/// [`SCREENS`]' order, which is what makes the mapping a cast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DsScreen {
    Upper = 0,
    Touch = 1,
}

/// The screens a session composes, in the order its frames lay them
/// out: the console's whole display, or whatever subset of it the
/// game actually uses.
///
/// A subset because a cart can spend a whole mode on one screen —
/// EXE OSS's netbattle never leaves the upper one — and a pane
/// carrying the other is half dead menu. Deciding it here rather than
/// cropping downstream keeps one answer: the composed frame, the
/// [`ScreenLayout`] a session sizes its framebuffer from, and the
/// exports all come off the same selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Screens(pub &'static [DsScreen]);

impl Screens {
    /// The whole console, upper screen first — what a DS shows when
    /// nothing says otherwise.
    pub const BOTH: Screens = Screens(&[DsScreen::Upper, DsScreen::Touch]);
    /// The upper screen alone, for a mode that never uses the stylus.
    pub const UPPER: Screens = Screens(&[DsScreen::Upper]);
    /// The touch screen alone.
    pub const TOUCH: Screens = Screens(&[DsScreen::Touch]);

    /// This selection as a backend's
    /// [`screen_layout`](sango_match::Backend::screen_layout) — sizes
    /// in composed order, with the stylus target marked wherever the
    /// selection put it.
    pub fn layout(self) -> ScreenLayout {
        let layout = ScreenLayout::new(self.0.iter().map(|&s| SCREENS[s as usize]));
        match self.0.iter().position(|&s| s == DsScreen::Touch) {
            Some(i) => layout.with_touch(i),
            None => layout,
        }
    }
}

/// A whole-link capture stamped with the tick it was taken at, so a
/// restore can rewind the wrapper's own clock (and its telemetry) to
/// where the capture was made.
struct DsSnapshot {
    snap: melonds_rollback::Snapshot,
    tick: u32,
}

/// The linked pair: two DSes on emulated local wireless, as the seam's
/// [`Link`](sango_match::Link).
pub struct Link {
    inner: melonds_rollback::Link,
    /// Ticks simulated since the session started. Priming isn't
    /// counted: [`set_telemetry`](Link::set_telemetry) zeroes the clock
    /// when it arms, so tick 1 is the session's first simulated tick —
    /// the numbering telemetry and the confirmed-input record agree on.
    live_tick: u32,
    /// The RAM-poll collector, when this pair runs one. Polled after
    /// every tick, rewound on every restore; the store it feeds is the
    /// handle the backend installs on the match. Lifecycle rides the
    /// polls on this engine: console 0's poller reads where the match
    /// stands and reports the transitions into the collector's sink.
    telemetry: Option<Telemetry<crate::Nds>>,
    /// The screens this pair's frames carry. Both until the backend
    /// says otherwise ([`set_screens`](Link::set_screens)), which is
    /// what a probe harness booting a pair of its own wants.
    screens: Screens,
    /// The game's between-ticks step, when it installed one
    /// ([`set_post_tick`](Link::set_post_tick)).
    post_tick: Option<PostTick>,
    /// The game's step before each tick, when it installed one
    /// ([`set_pre_tick`](Link::set_pre_tick)).
    pre_tick: Option<PreTick>,
    /// Diagnostics: per tick, both seats' keys and some RAM words of
    /// both consoles ([`RamLog`]). Off unless asked for.
    ram_log: Option<RamLog>,
    /// A live match's viewer: what it may see of each player's screens
    /// ([`set_spectator`](Link::set_spectator)).
    spectator: Option<std::sync::Arc<sango_match::spectator::Hiding>>,
    battle_music_off: Option<bool>,
    /// See [`startup_keys`](Link::startup_keys).
    startup_keys: [u32; 2],
    /// The game's edits to the frames a viewer is shown
    /// ([`set_display_filter`](Link::set_display_filter)).
    display_filter: Option<std::sync::Arc<dyn DisplayFilter>>,
    /// Each console's shared display images, while the host gives some.
    shares: [Option<std::sync::Arc<sango_match::DisplayShare>>; 2],
}

/// A game's edits to a live match viewer's frames, hiding what a player
/// keeps from spectators where it can't be hidden at the source. Display
/// only: it never touches the consoles.
pub trait DisplayFilter: Send + Sync {
    /// After every tick: read what the edits need from the consoles
    /// (reads only).
    fn observe(&self, link: &mut Link);
    /// Edit console `seat`'s composed frame: both screens side by side
    /// (upper, then touch), `scale` pixels per native pixel, RGBA8.
    fn apply(&self, seat: usize, frame: &mut [u8], scale: usize);
    /// The consoles were just restored to a snapshot (a viewer's join or
    /// catch-up), before any tick from it.
    fn restored(&self, link: &mut Link) {
        let _ = link;
    }
}

/// A per-tick log of RAM words on both consoles, in the diagnostics
/// folder ([`sango_match::diag::log_dir`]): the addresses are the hex
/// words in `SANGO_DIAG_RAM` or, failing that, in `sango-log.on`.
/// Each line: wall-clock µs, the link's tick, both seats' keys, then
/// every word on console 0, then on console 1. Re-simulated ticks are
/// logged again under the same tick number; the last line for a tick
/// is the one that stands.
struct RamLog {
    out: std::io::BufWriter<std::fs::File>,
    addrs: Vec<u32>,
    start: std::time::Instant,
    lines: u32,
}

impl RamLog {
    fn open() -> Option<RamLog> {
        let dir = sango_match::diag::log_dir()?;
        let spec = std::env::var("SANGO_DIAG_RAM")
            .ok()
            .or_else(|| std::fs::read_to_string(sango_match::diag::flag_file()?).ok())?;
        let addrs: Vec<u32> = spec
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|w| u32::from_str_radix(w.trim().trim_start_matches("0x"), 16).ok())
            .collect();
        if addrs.is_empty() {
            return None;
        }
        std::fs::create_dir_all(&dir).ok()?;
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = dir.join(format!("ram_{}_{n}.log", std::process::id()));
        let file = std::fs::File::create(&path).ok()?;
        Some(RamLog {
            out: std::io::BufWriter::new(file),
            addrs,
            start: std::time::Instant::now(),
            lines: 0,
        })
    }
}

/// A game's step between ticks: the one place both consoles are at
/// rest at once, since a tick runs them concurrently.
pub type PostTick = Box<dyn FnMut(&mut Link) + Send>;

/// A game's step just before a tick, with both seats' inputs for it:
/// what each console is about to read, known to both before either
/// runs.
pub type PreTick = Box<dyn FnMut(&mut Link, [HostInput; 2]) + Send>;

impl Link {
    /// Boot a pair. Both consoles run the same cart — a DS link is one
    /// game, two consoles — so the pair takes one image; the saves
    /// still differ, since each player brings their own. `rtc` is the
    /// negotiated match clock, pinned into both consoles so both peers
    /// reach the same state from the same inputs.
    pub fn new(rom: &[u8], saves: [Option<&[u8]>; 2], rtc: std::time::SystemTime) -> Result<Self, melonds::Error> {
        Self::new_pair([rom, rom], saves, rtc)
    }

    /// Boot a pair with a cart each, `roms[i]` in console `i`: two
    /// versions of one game that link with each other (Star Force 3's
    /// Red Joker and Black Ace) are two images. Otherwise as
    /// [`new`](Link::new).
    pub fn new_pair(
        roms: [&[u8]; 2],
        saves: [Option<&[u8]>; 2],
        rtc: std::time::SystemTime,
    ) -> Result<Self, melonds::Error> {
        Self::new_pair_with_firmware_colors(roms, saves, rtc, [None; 2])
    }

    /// Boot with the selected DS firmware color for each console.
    pub fn new_pair_with_firmware_colors(
        roms: [&[u8]; 2],
        saves: [Option<&[u8]>; 2],
        rtc: std::time::SystemTime,
        firmware_colors: [Option<u8>; 2],
    ) -> Result<Self, melonds::Error> {
        Ok(Link {
            startup_keys: roms.map(sango_match::startup::keys),
            inner: melonds_rollback::Link::new_pair_with_firmware_colors(roms, saves, rtc_parts(rtc), firmware_colors)?,
            live_tick: 0,
            telemetry: None,
            screens: Screens::BOTH,
            post_tick: None,
            pre_tick: None,
            spectator: None,
            battle_music_off: None,
            display_filter: None,
            shares: [None, None],
            ram_log: RamLog::open(),
        })
    }

    /// Make this pair a live match viewer's, hiding what `hiding` says of
    /// each player's screens. Set before the game's support arms and walks
    /// the pair, which is when it installs what does the hiding.
    pub fn set_spectator(&mut self, hiding: Option<std::sync::Arc<sango_match::spectator::Hiding>>) {
        self.spectator = hiding;
    }

    /// See [`set_spectator`](Link::set_spectator).
    pub fn spectator(&self) -> Option<std::sync::Arc<sango_match::spectator::Hiding>> {
        self.spectator.clone()
    }

    /// Leave the battle music out of what this pair's consoles hand the
    /// host to play (`Some`), or follow the app's setting (`None`): a
    /// replay export's own choice. Sound only, so it changes no
    /// console's work. Set before the game's support arms the pair.
    pub fn set_battle_music_off(&mut self, off: Option<bool>) {
        self.battle_music_off = off;
    }

    /// See [`set_battle_music_off`](Link::set_battle_music_off).
    pub fn battle_music_off(&self) -> Option<bool> {
        self.battle_music_off
    }

    /// What each console's cart asks for before its game starts
    /// ([`sango_match::startup`]): a game's walk taps it until then.
    pub fn startup_keys(&self) -> [u32; 2] {
        self.startup_keys
    }

    /// The game's frame edits for a viewer ([`DisplayFilter`]).
    pub fn set_display_filter(&mut self, filter: Option<std::sync::Arc<dyn DisplayFilter>>) {
        self.display_filter = filter;
    }

    /// Run `step` after every tick, once both consoles have finished
    /// it: a game that has to carry something from one console to the
    /// other does it here, where nothing runs.
    ///
    /// **Simulation state lives in the consoles.** The step may read
    /// and write both consoles' memory, but anything it keeps on the
    /// host side survives a [`restore`](sango_match::Link::restore)
    /// unrewound, so it must be a pure function of the pair's state
    /// after the tick. The step runs before the tick's telemetry poll
    /// and before any capture of the tick is taken.
    pub fn set_post_tick(&mut self, step: Option<PostTick>) {
        self.post_tick = step;
    }

    /// Run `step` before every tick, with the tick's two inputs (as the
    /// consoles will get them), while both consoles are at rest.
    ///
    /// The same rule as [`set_post_tick`](Link::set_post_tick): the step
    /// may write both consoles' memory, but must be a pure function of
    /// the pair's state and the inputs, keeping nothing on the host side.
    pub fn set_pre_tick(&mut self, step: Option<PreTick>) {
        self.pre_tick = step;
    }

    /// Whether a between-ticks step is installed.
    pub fn has_post_tick(&self) -> bool {
        self.post_tick.is_some()
    }

    /// Compose only these screens from here on. The backend sets it
    /// from the game's own selection before the session starts, so
    /// every frame this pair publishes matches the
    /// [`ScreenLayout`](sango_match::ScreenLayout) the host sized its
    /// framebuffer from. Priming runs dark, so a walk never sees the
    /// difference.
    pub fn set_screens(&mut self, screens: Screens) {
        self.screens = screens;
        // A screen this selection leaves out is never composed, so
        // nothing will ever look at the engine that draws it: say so
        // once here rather than waiting for a host to ask. That is what
        // gets replay playback, and any other boot, the saving without
        // having to know about screens at all.
        //
        // A host may narrow this further per tick
        // ([`sango_match::Side::set_displayed_screens`]); it can never
        // widen it, since that mask is indexed by this same selection.
        let mask = screens.0.iter().fold(0u8, |m, &s| m | 1 << s as u8);
        for player in 0..2 {
            self.inner.console(player).set_displayed_screens(mask);
        }
    }

    /// Arm the telemetry collector and zero the tick clock. Called
    /// between priming and the session, so the boot's ticks aren't
    /// counted and the boot's own screens predate the phase watch.
    pub fn set_telemetry(&mut self, telemetry: Telemetry<crate::Nds>) {
        self.live_tick = 0;
        self.telemetry = Some(telemetry);
    }

    /// Zero the tick clock without arming telemetry — what
    /// [`set_telemetry`](Link::set_telemetry) does for an observed
    /// pair, for one that runs without a collector. The walk drives
    /// this pair through the seam's own tick, so without this an
    /// unobserved pair's captures would carry boot-inflated ticks — and
    /// a telemetry-armed pair landing on one (the stats pass reusing
    /// the display pair's primed state) would stamp its observations
    /// off the session's numbering.
    pub(crate) fn zero_clock(&mut self) {
        self.live_tick = 0;
    }

    /// One console of the pair. A game crate needs this to reach past
    /// the link when priming: execution traps are installed per
    /// console.
    pub fn console(&mut self, player: usize) -> &mut crate::Nds {
        self.inner.console(player)
    }

    /// Whether the two consoles' wireless has associated — the probe
    /// harnesses' readout for whether a walk actually reached a link.
    pub fn connected(&self) -> bool {
        self.inner.connected()
    }
}

impl sango_match::Link for Link {
    fn sanitize(&self, input: HostInput) -> HostInput {
        sanitize(input)
    }

    fn take_frame_times(&mut self) -> sango_match::FrameTimes {
        let mut t = sango_match::FrameTimes::default();
        for c in 0..2 {
            let s = self.inner.console(c).take_frame_stats();
            t.core_us += s.run_ns / 1000;
            t.drawn += s.drawn as u32;
            t.present_us += s.present_ns / 1000;
            t.gpu_wait_us += s.gpu_wait_ns / 1000;
        }
        t
    }

    fn tick(&mut self, inputs: [HostInput; 2]) {
        if let Some(mut step) = self.pre_tick.take() {
            step(self, inputs.map(sanitize));
            self.pre_tick = Some(step);
        }
        self.inner.tick(inputs.map(input_of));
        if let Some(mut step) = self.post_tick.take() {
            step(self);
            self.post_tick = Some(step);
        }
        if let Some(filter) = self.display_filter.clone() {
            filter.observe(self);
        }
        if let Some(mut log) = self.ram_log.take() {
            use std::fmt::Write as _;
            let mut line = format!(
                "{} {} {:x} {:x}",
                log.start.elapsed().as_micros(),
                self.live_tick,
                inputs[0].keys,
                inputs[1].keys
            );
            for c in 0..2 {
                for &a in &log.addrs {
                    let _ = write!(line, " {:x}", self.inner.console(c).read32(a));
                }
            }
            use std::io::Write as _;
            let _ = writeln!(log.out, "{line}");
            log.lines += 1;
            if log.lines % 120 == 0 {
                let _ = log.out.flush();
            }
            self.ram_log = Some(log);
        }
        // Observations are stamped with the just-simulated tick's own
        // index — the first session tick is tick 0, the mgba engine's
        // numbering and the input stream's. (They were stamped with the
        // post-increment count once, which shifted every DS recording's
        // telemetry one tick late — invisible until a first-round start
        // at tick 1 began reading as a setup section.)
        if let Some(telemetry) = self.telemetry.as_mut() {
            let obs0 = telemetry.poll(0, self.inner.console(0));
            let obs1 = telemetry.poll(1, self.inner.console(1));
            telemetry.observe(obs0, obs1, self.live_tick);
        }
        self.live_tick += 1;
    }

    fn snapshot(
        &mut self,
        recycled: Option<sango_match::Snapshot>,
    ) -> Result<sango_match::Snapshot, sango_match::Error> {
        let recycled = recycled.and_then(|s| s.downcast::<DsSnapshot>().ok().map(|s| s.snap));
        let snap = self
            .inner
            .snapshot_into(recycled)
            .map_err(|e| sango_match::Error::Backend(Box::new(e)))?;
        sango_match::diag::SNAPSHOT_REDOS.store(crate::Nds::savestate_redos(), std::sync::atomic::Ordering::Relaxed);
        Ok(Box::new(DsSnapshot {
            snap,
            tick: self.live_tick,
        }))
    }

    fn restore(&mut self, snapshot: &sango_match::Snapshot) -> Result<(), sango_match::Error> {
        let snapshot = snapshot
            .downcast_ref::<DsSnapshot>()
            .expect("a melonDS link can only restore its own snapshots");
        self.inner
            .restore(&snapshot.snap)
            .map_err(|e| sango_match::Error::Backend(Box::new(e)))?;
        self.live_tick = snapshot.tick;
        if let Some(filter) = self.display_filter.clone() {
            filter.restored(self);
        }
        if let Some(telemetry) = self.telemetry.as_mut() {
            // A snapshot's tick is a COUNT — the state after ticks
            // 0..tick — so those are the observations that survive it:
            // revoke tick and up, the re-simulation re-reports them.
            // (`on_rewind` keeps ≤ its argument.) The saturated case —
            // restoring the pre-first-tick capture — over-keeps tick
            // 0's observation; the re-simulated tick 0 re-observes it
            // identically and the fold's same-tick dedup absorbs it.
            telemetry.on_rewind(snapshot.tick.saturating_sub(1));
        }
        Ok(())
    }

    fn encode_snapshot_into(&self, snapshot: &sango_match::Snapshot, out: &mut Vec<u8>) -> bool {
        let Some(snapshot) = snapshot.downcast_ref::<DsSnapshot>() else {
            return false;
        };
        out.extend_from_slice(&snapshot.tick.to_le_bytes());
        snapshot.snap.write_bytes(out);
        true
    }

    fn decode_snapshot(&self, bytes: &[u8]) -> Option<sango_match::Snapshot> {
        let tick = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?);
        let snap = melonds_rollback::Snapshot::from_bytes(bytes.get(4..)?)?;
        Some(Box::new(DsSnapshot { snap, tick }))
    }

    /// Both consoles' main RAM (4 MB each: everything a game keeps) and
    /// the two CPUs' registers r0-r14. Not the savestate: that carries
    /// what differs between two runs of the same match (each instance's
    /// cookie, the drawn frames of whichever seat this PC shows), and r15
    /// is the prefetch pointer, which the JIT keeps its own way.
    fn state_hash(&mut self) -> Option<u64> {
        let mut h = sango_match::statehash::StateHasher::new(0x5a6e_676f);
        for c in 0..2 {
            let nds = self.inner.console(c);
            h.update(nds.main_ram());
            for r in 0..15 {
                h.update_u32(nds.reg(r));
            }
            for r in 0..15 {
                h.update_u32(nds.arm7_reg(r));
            }
        }
        Some(h.finish())
    }

    fn side(&mut self, player: usize) -> Box<dyn sango_match::Side + '_> {
        Box::new(DsSide(
            self.inner.side(player),
            self.screens,
            self.display_filter.clone().map(|f| (f, player)),
            &mut self.shares[player],
        ))
    }
}

/// One DS of a boot — the seam's [`Side`](sango_match::Side) over the
/// per-console view `melonds_rollback` shares between its pair and its
/// solo boot, so this exists once for both. Carries the screens its
/// boot composes, since that differs by mode and not by console.
pub(crate) struct DsSide<'a>(
    pub(crate) melonds_rollback::Side<'a>,
    pub(crate) Screens,
    /// A viewer's frame edits, and which console this is.
    pub(crate) Option<(std::sync::Arc<dyn DisplayFilter>, usize)>,
    /// The console's shared display images (see
    /// [`Side::set_display_share`](sango_match::Side::set_display_share)).
    pub(crate) &'a mut Option<std::sync::Arc<sango_match::DisplayShare>>,
);

impl DsSide<'_> {
    /// Tell the shared images' window what the last frames did, and name
    /// the image the next one goes into. A frame is drawn once per tick
    /// at most, after which this runs (the host takes its frame).
    fn settle_share(&mut self) {
        let Some(share) = self.3.clone() else {
            return;
        };
        let console = self.0.console();
        match console.display_share_state() {
            // Not given yet, or the display renderer that had them went
            // (it was off a while): give them again. No display renderer
            // takes none, and frames are just read back meanwhile.
            None => {
                if !console.set_display_share(Some((&share.handles, share.mem_size, share.width, share.height, share.srgb))) {
                    return;
                }
            }
            Some(false) => {
                share.fail();
                return;
            }
            Some(true) => {}
        }
        match console.take_display_share_written() {
            (Some(image), _) => share.publish(image),
            (None, true) => share.clear_latest(),
            _ => {}
        }
        console.set_display_share_target(share.pick());
    }

    /// A viewer's edits on a frame of both screens (`scale` per pixel).
    fn filtered(&self, mut frame: Vec<u8>, scale: usize) -> Vec<u8> {
        self.filter(&mut frame, scale);
        frame
    }

    /// [`filtered`](Self::filtered) in place.
    fn filter(&self, frame: &mut Vec<u8>, scale: usize) {
        if let (Some((filter, seat)), true) = (&self.2, self.1 == Screens::BOTH) {
            filter.apply(*seat, frame, scale);
        }
    }

    /// The native frame (with a viewer's edits) composed into `out`,
    /// reusing its allocation; `out` is left as it was when the console
    /// has no frame.
    fn frame_into(&mut self, out: &mut Vec<u8>) -> Option<()> {
        let (top, bottom) = self.0.console().framebuffers()?;
        compose_frame_into(top, bottom, self.1, out);
        self.filter(out, 1);
        Some(())
    }
}

impl sango_match::Side for DsSide<'_> {
    fn frame(&mut self) -> Option<Vec<u8>> {
        let mut frame = Vec::new();
        self.frame_into(&mut frame)?;
        Some(frame)
    }

    fn set_render(&mut self, on: bool) {
        self.0.console().set_render(on);
    }

    fn set_render_prep(&mut self, prep: bool) {
        self.0.console().set_render_prep(prep);
    }

    fn set_host_audio(&mut self, on: bool) {
        self.0.console().set_host_audio(on);
    }

    fn set_present_finished(&mut self, on: bool) {
        self.0.console().set_present_finished(on);
    }

    fn jit_active(&mut self) -> Option<bool> {
        Some(self.0.console().jit_active())
    }

    fn set_display_paced(&mut self, paced: bool) {
        self.0.console().set_display_paced(paced);
    }

    /// Shared images only for a picture shown as drawn: both screens, no
    /// viewer's edits (those are made on the CPU, on a read-back frame).
    fn set_display_share(&mut self, share: Option<std::sync::Arc<sango_match::DisplayShare>>) {
        let share = share.filter(|_| self.1 == Screens::BOTH && self.2.is_none());
        let same = match (&*self.3, &share) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let console = self.0.console();
        match &share {
            // Without a display renderer to take them yet, they are given
            // again at a frame (settle_share).
            Some(s) => {
                if console.set_display_share(Some((&s.handles, s.mem_size, s.width, s.height, s.srgb))) {
                    console.set_display_share_target(s.pick());
                }
            }
            None => {
                console.set_display_share(None);
            }
        }
        *self.3 = share;
    }

    /// melonDS's OpenGL renderer as the console's display-only second
    /// renderer (melonds-rs `set_display_renderer`): the software one
    /// stays the console's own.
    fn set_display_renderer(&mut self, renderer: sango_match::DisplayRenderer) -> bool {
        use sango_match::DisplayRendererKind as K;
        let ok = self.0.console().set_display_renderer(melonds::DisplayRenderer {
            kind: match renderer.kind {
                K::Native => melonds::DisplayRendererKind::Software,
                K::OpenGl => melonds::DisplayRendererKind::OpenGl,
                K::OpenGlCompute => melonds::DisplayRendererKind::OpenGlCompute,
            },
            scale: renderer.scale,
            hires_coordinates: renderer.hires_coordinates,
            better_polygons: renderer.better_polygons,
        });
        // Read back at the size shown (melonDS skips settings it has).
        self.0.console().set_display_output_scale(renderer.output_scale);
        ok
    }

    /// The display renderer's frame when it has one (both screens side
    /// by side, which is this side's composition for both screens),
    /// else the native one.
    fn frame_scaled(&mut self) -> Option<(u32, Vec<u8>)> {
        if self.1 == Screens::BOTH {
            if let Some((w, _, pixels)) = self.0.console().display_frame() {
                let pixels = pixels.to_vec();
                return Some((w / 512, self.filtered(pixels, (w / 512).max(1) as usize)));
            }
        }
        self.frame().map(|f| (1, f))
    }

    fn has_display_frame(&mut self) -> bool {
        // One drawn with the settings it has now: a change keeps the last
        // frame up until the new ones settle.
        let console = self.0.console();
        console.display_settled() && console.display_frame().is_some()
    }

    fn frame_scaled_into(&mut self, out: &mut Vec<u8>) -> Option<u32> {
        if self.1 == Screens::BOTH {
            if let Some((w, _, pixels)) = self.0.console().display_frame() {
                out.clear();
                out.extend_from_slice(pixels);
                if let Some((filter, seat)) = &self.2 {
                    filter.apply(*seat, out, (w / 512).max(1) as usize);
                }
                return Some(w / 512);
            }
        }
        self.frame_into(out)?;
        Some(1)
    }

    fn frame_scaled_shared(&mut self, spare: &mut Vec<u8>) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        self.settle_share();
        if self.1 == Screens::BOTH {
            if let Some((w, _, pixels)) = self.0.console().display_frame_shared() {
                let scale = w / 512;
                let Some((filter, seat)) = &self.2 else {
                    return Some((scale, pixels));
                };
                // A viewer's hiding edits the picture: on a copy.
                spare.clear();
                spare.extend_from_slice(&pixels);
                filter.apply(*seat, spare, scale.max(1) as usize);
                return Some((scale, std::sync::Arc::new(std::mem::take(spare))));
            }
        }
        // The native frame is made here too: in the host's spare buffer.
        self.frame_into(spare)?;
        Some((1, std::sync::Arc::new(std::mem::take(spare))))
    }

    /// The display renderer's frame point sampled down to native (the
    /// center of each `scale`² block): no full-size copy, a read per
    /// native pixel.
    fn frame_native(&mut self) -> Option<Vec<u8>> {
        if self.1 == Screens::BOTH {
            if let Some((w, h, pixels)) = self.0.console().display_frame() {
                let s = (w / 512).max(1) as usize;
                let (nw, nh) = (w as usize / s, h as usize / s);
                let mut out = Vec::with_capacity(nw * nh * 4);
                let stride = w as usize * 4;
                for y in 0..nh {
                    let row = (y * s + s / 2) * stride;
                    for x in 0..nw {
                        let at = row + (x * s + s / 2) * 4;
                        out.extend_from_slice(&pixels[at..at + 4]);
                    }
                }
                return Some(self.filtered(out, 1));
            }
        }
        self.frame()
    }

    /// `POWCNT1` bit 15: the main engine (3D) drives the upper screen.
    /// Reading the register has no side effect.
    fn main_engine_upper(&mut self) -> Option<bool> {
        Some(self.0.console().read16(0x0400_0304) & 0x8000 != 0)
    }

    /// The mask arrives over the composition's order, which is this
    /// boot's [`Screens`] selection - so a touch-only mode's bit 0 is the
    /// console's *bottom* screen. Translate to the console's own order
    /// before handing it over.
    ///
    /// A screen the composition leaves out is therefore never displayed
    /// whatever the host asks for, which is what gets a cart that spends
    /// its netbattle on one screen the saving without anyone opting in.
    ///
    /// A display renderer draws both screens whichever are shown, and
    /// melonDS keeps the console's own renderer dark only while both are
    /// (`GPU::MainRenderEnabled`): one shown screen would have it draw
    /// that screen, 3D and all, as well. So while a display renderer has
    /// a picture, any shown screen counts as both.
    fn set_displayed_screens(&mut self, screens: u8) {
        let mut mask = 0u8;
        for (i, &screen) in self.1 .0.iter().enumerate() {
            if screens & (1 << i) != 0 {
                mask |= 1 << screen as u8;
            }
        }
        if mask != 0 && self.1 == Screens::BOTH && self.0.console().display_frame().is_some() {
            mask = 0b11;
        }
        self.0.console().set_displayed_screens(mask);
    }

    fn export_save(&mut self) -> Option<Vec<u8>> {
        Some(self.0.console().save_memory())
    }

    fn audio_sample_rate(&mut self) -> Ratio<u32> {
        SAMPLE_RATE
    }

    /// Taken from the boot rather than straight off the SPU, which at
    /// ~43 ms overflows within a couple of frames of a re-simulation
    /// appending a span twice — destroying its own oldest audio to make
    /// room. The boot empties it every tick into a buffer of its own,
    /// and a session empties that every tick in turn, so neither ever
    /// has to hold more than the tick just finished.
    fn drain_audio(&mut self, out: &mut [i16]) -> usize {
        let (written, queued) = self.0.take_audio(out);
        written + queued
    }

    fn capture_sustain(&mut self, into: &mut Option<Box<dyn sango_match::audio::Sustain>>) -> bool {
        self.0.console().capture_sustain(ds_sustain(into));
        true
    }

    fn can_stretch(&self) -> bool {
        true
    }

    fn stretch_start(&mut self) -> Option<Box<dyn sango_match::audio::Stretched>> {
        let mut chip = melonds::Stretch::new();
        chip.start(self.0.console()).then(|| Box::new(DsStretch(chip)) as _)
    }

    fn stretch_advance(&mut self, chip: &mut dyn sango_match::audio::Stretched, factor: f64, out: &mut Vec<i16>) -> bool {
        ds_stretch(chip).is_some_and(|c| c.advance(self.0.console(), factor, out))
    }

    fn stretch_in_step(&mut self, chip: &mut dyn sango_match::audio::Stretched) -> bool {
        ds_stretch(chip).is_some_and(|c| c.in_step(self.0.console()))
    }

    fn stretch_console_behind(&mut self, chip: &mut dyn sango_match::audio::Stretched) -> usize {
        ds_stretch(chip).map_or(0, |c| c.console_behind(self.0.console()).round() as usize)
    }

    fn capture_stretched_sustain(
        &mut self,
        chip: &mut dyn sango_match::audio::Stretched,
        into: &mut Option<Box<dyn sango_match::audio::Sustain>>,
    ) -> bool {
        let Some(chip) = ds_stretch(chip) else { return false };
        chip.capture_sustain(self.0.console(), ds_sustain(into));
        true
    }
}

/// `into`'s sound chip, made first if it holds none of this console's.
fn ds_sustain(into: &mut Option<Box<dyn sango_match::audio::Sustain>>) -> &mut melonds::Sustain {
    if !into.as_mut().is_some_and(|s| s.as_any_mut().is::<DsSustain>()) {
        *into = Some(Box::new(DsSustain(melonds::Sustain::new())));
    }
    &mut into.as_mut().unwrap().as_any_mut().downcast_mut::<DsSustain>().unwrap().0
}

/// The DS sound chip playing at another speed: see [`melonds::Stretch`].
struct DsStretch(melonds::Stretch);

fn ds_stretch(chip: &mut dyn sango_match::audio::Stretched) -> Option<&mut melonds::Stretch> {
    chip.as_any_mut().downcast_mut::<DsStretch>().map(|c| &mut c.0)
}

impl sango_match::audio::Stretched for DsStretch {
    fn boxed(&self) -> Box<dyn sango_match::audio::Stretched> {
        let mut copy = melonds::Stretch::new();
        copy.copy_from(&self.0);
        Box::new(DsStretch(copy))
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// The DS sound chip playing on by itself: see [`melonds::Sustain`].
struct DsSustain(melonds::Sustain);

impl sango_match::audio::Sustain for DsSustain {
    fn render(&mut self, out: &mut [i16]) {
        self.0.render(out);
    }

    fn rate(&self) -> f64 {
        self.0.rate()
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// Compose the core's unpacked BGR666 screens into one RGBA8 frame, in
/// the selection's own order — which is [`Screens::layout`]'s, so the
/// frame and the layout describing it never disagree.
///
/// Side by side, so a row of the composite is a row of each selected
/// screen in turn. Stacked would be the cheaper concatenation — a
/// vertical stack is free when the widths match — but a 256x384 pane
/// wastes most of the width of any display it is drawn into.
///
/// Into `rgba`, reusing its allocation: every byte of the frame is
/// written, so what the buffer held before never shows.
fn compose_frame_into(
    top: &[melonds::UnpackedBgr666],
    bottom: &[melonds::UnpackedBgr666],
    screens: Screens,
    rgba: &mut Vec<u8>,
) {
    let sources = [top, bottom];
    let (width, height) = (SCREENS[0].width as usize, SCREENS[0].height as usize);
    let len = screens.layout().buffer_len();
    if rgba.capacity() < len {
        // Fresh zeroed memory is cheaper than growing and filling.
        *rgba = vec![0u8; len];
    } else {
        rgba.resize(len, 0);
    }
    // A row of the composite is a row of each selected screen in turn,
    // so walk the destination in those spans and pair each with its
    // source row. Handing the inner loop a slice of known length and a
    // 4-byte destination is what keeps a bounds check off every pixel —
    // this runs on a whole frame every tick a session presents one.
    let span = width * 4;
    let mut at = 0usize;
    for row in 0..height {
        for &screen in screens.0 {
            let src = &sources[screen as usize][row * width..(row + 1) * width];
            let dst = &mut rgba[at..at + span];
            for (pixel, out) in src.iter().zip(dst.chunks_exact_mut(4)) {
                out.copy_from_slice(&unpacked_bgr666_to_rgba8(*pixel));
            }
            at += span;
        }
    }
}

/// [`compose_frame_into`] a fresh buffer.
#[cfg(test)]
fn compose_frame(top: &[melonds::UnpackedBgr666], bottom: &[melonds::UnpackedBgr666], screens: Screens) -> Vec<u8> {
    let mut rgba = Vec::new();
    compose_frame_into(top, bottom, screens, &mut rgba);
    rgba
}

/// Expand one of melonDS's native six-bit compositor pixels to the
/// RGBA8 presentation format the backend seam promises hosts. Each
/// component is bit-replicated, `(value << 2) | (value >> 4)`: what
/// melonDS 1.1's own Software output (`ExpandColor`) and its OpenGL /
/// Compute compositor shaders do, so all renderers present the same
/// bytes (5-bit 31 -> 251, not the truncated `value * 255 / 63` = 250).
#[inline]
pub fn unpacked_bgr666_to_rgba8(pixel: melonds::UnpackedBgr666) -> [u8; 4] {
    let expand = |value: u8| (value << 2) | (value >> 4);
    [expand(pixel.red()), expand(pixel.green()), expand(pixel.blue()), 0xff]
}

/// Reduce the seam's input word to what this console could produce.
///
/// The DS pad is the GBA's plus X and Y, and Tango's own bit order
/// already matches the console's for the buttons both share, so the pad
/// half is a mask rather than a remap. The touch position clamps into
/// the bottom screen rather than trusting the host's mapping
/// arithmetic: an out-of-range sample is simulation state here, and
/// both peers must derive the same one.
fn sanitize(input: HostInput) -> HostInput {
    HostInput {
        keys: input.keys & KEYS_MASK,
        touch: input
            .touch
            .map(|(x, y)| (x.min(SCREENS[1].width as u16 - 1), y.min(SCREENS[1].height as u16 - 1))),
    }
}

/// The console's own input for one sanitized host input. The mic is a
/// bit of the seam's word and a field of the console's, so this is where
/// the two part company.
pub(crate) fn input_of(input: HostInput) -> crate::Input {
    let input = sanitize(input);
    crate::Input {
        keys: input.keys & PAD_MASK,
        touch: input.touch,
        mic: input.keys & sango_match::keys::MIC != 0,
    }
}

/// Split an instant into the fields a cart RTC takes. Both peers pass
/// the same one, so both consoles agree without a date library.
pub(crate) fn rtc_parts(rtc: std::time::SystemTime) -> (i32, i32, i32, i32, i32, i32) {
    let secs = rtc.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    // Civil-from-days, so this needs no date library and stays
    // identical on every platform.
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        year as i32,
        month as i32,
        day as i32,
        (rem / 3_600) as i32,
        (rem % 3_600 / 60) as i32,
        (rem % 60) as i32,
    )
}

#[cfg(test)]
mod tests {
    use num_traits::ToPrimitive;

    /// Six-bit components expand by bit replication, as melonDS 1.1's
    /// Software and OpenGL outputs do (2D levels are 5-bit doubled).
    #[test]
    fn six_bit_components_expand_like_melonds() {
        let rgba = |c: u32| super::unpacked_bgr666_to_rgba8(melonds::UnpackedBgr666::from_raw(c | c << 8 | c << 16));
        assert_eq!(rgba(0), [0, 0, 0, 0xff]);
        assert_eq!(rgba(31 * 2), [251, 251, 251, 0xff]);
        assert_eq!(rgba(8 * 2), [65, 65, 65, 0xff]);
        assert_eq!(rgba(63), [255, 255, 255, 0xff]);
        for c in 0..64u32 {
            let v = rgba(c)[0] as u32;
            assert_eq!(v, (c << 2) | (c >> 4));
        }
    }

    #[test]
    fn the_spu_rate_keeps_the_hardware_ratio() {
        assert_eq!(super::SAMPLE_RATE, num_rational::Ratio::new(33_513_982, 1_024));
        assert_eq!(super::SAMPLE_RATE.to_f64().unwrap(), 33_513_982.0 / 1_024.0);
    }

    /// The shared rollback loop accepts this link — the point of the
    /// seam. A DS match and a GBA match are the same
    /// [`sango_match::Match`], and neither engine reimplements the
    /// loop.
    #[test]
    fn the_shared_engine_accepts_this_link() {
        let _: fn(
            super::Link,
            usize,
            u32,
            Option<sango_match::AudioIn>,
        ) -> Result<sango_match::Match, sango_match::Error> = sango_match::Match::new::<super::Link>;
    }

    /// The mic rides the seam's input word and the console takes it as
    /// a field, so [`input_of`](super::input_of) is where the two part.
    /// A pad bit left in the console's key word would be a key the DS
    /// does not have; a mic bit dropped here would be a binding that
    /// does nothing.
    #[test]
    fn the_mic_bit_reaches_the_console_without_reaching_its_pad() {
        use sango_match::keys;
        let held = super::input_of(sango_match::HostInput::keys(keys::MIC | keys::A));
        assert!(held.mic);
        assert_eq!(held.keys, keys::A);

        let lifted = super::input_of(sango_match::HostInput::keys(keys::A));
        assert!(!lifted.mic);
        assert_eq!(lifted.keys, keys::A);
    }

    /// The core hands out unpacked BGR666 and a host wants RGBA8, with
    /// the alpha the console has no opinion about forced opaque. Pin the
    /// proportional component expansion rather than trusting the
    /// composition loop around it.
    #[test]
    fn an_unpacked_bgr666_word_composes_to_opaque_rgba8() {
        let px = (super::SCREENS[0].width * super::SCREENS[0].height) as usize;
        // 0xXXBBGGRR: b=0x11, g=0x22, r=0x33. XX and each component's
        // upper two byte bits carry no color information.
        let top = vec![melonds::UnpackedBgr666::from_raw(0x44_d1_a2_f3); px];
        let bottom = vec![melonds::UnpackedBgr666::from_raw(0); px];
        let out = super::compose_frame(&top, &bottom, super::Screens::UPPER);
        // Bit-replicated: 0x33 -> 0xcf, 0x22 -> 0x8a, 0x11 -> 0x45.
        assert_eq!(&out[..8], &[0xcf, 0x8a, 0x45, 0xff, 0xcf, 0x8a, 0x45, 0xff]);
        assert_eq!(&out[out.len() - 4..], &[0xcf, 0x8a, 0x45, 0xff]);
    }

    /// A red top screen and a blue bottom one, as the core hands them
    /// out: unpacked BGR666 words, so red is `0x0000003f`.
    fn framebuffers() -> (Vec<melonds::UnpackedBgr666>, Vec<melonds::UnpackedBgr666>) {
        let px = (super::SCREENS[0].width * super::SCREENS[0].height) as usize;
        (
            vec![melonds::UnpackedBgr666::from_raw(0x0000_003f); px],
            vec![melonds::UnpackedBgr666::from_raw(0x003f_0000); px],
        )
    }

    /// A selection's composed frame is exactly the size its layout
    /// claims. The session sizes its framebuffer from the layout and
    /// *silently drops* a frame of any other size, so a disagreement
    /// here is a permanently black pane rather than a crash.
    #[test]
    fn a_composed_frame_is_the_size_its_layout_claims() {
        let (top, bottom) = framebuffers();
        for screens in [super::Screens::BOTH, super::Screens::UPPER, super::Screens::TOUCH] {
            assert_eq!(
                super::compose_frame(&top, &bottom, screens).len(),
                screens.layout().buffer_len(),
                "{screens:?}"
            );
        }
    }

    /// A selection composes the screens it named, in the order it named
    /// them — including one that leaves the upper screen out, which is
    /// the case no two-variant "both or the top one" knob could state.
    #[test]
    fn a_selection_composes_the_screens_it_named() {
        let (top, bottom) = framebuffers();
        const RED: [u8; 4] = [0xff, 0, 0, 0xff];
        const BLUE: [u8; 4] = [0, 0, 0xff, 0xff];
        let first_pixel = |screens| super::compose_frame(&top, &bottom, screens)[..4].to_vec();

        assert_eq!(first_pixel(super::Screens::UPPER), RED);
        assert_eq!(first_pixel(super::Screens::TOUCH), BLUE);
        // Both starts on the upper screen and crosses to the touch one
        // partway along the first row, since the pair composes side by
        // side rather than stacked.
        let both = super::compose_frame(&top, &bottom, super::Screens::BOTH);
        let seam = super::SCREENS[0].width as usize * 4;
        assert_eq!(both[..4], RED);
        assert_eq!(both[seam..seam + 4], BLUE);
    }

    /// A reused buffer, larger or smaller than the frame and full of
    /// another picture, comes out exactly as a fresh one: the host hands
    /// its last frame's buffer back for the next.
    #[test]
    fn a_frame_composed_into_a_used_buffer_is_the_fresh_one() {
        let (top, bottom) = framebuffers();
        for screens in [super::Screens::BOTH, super::Screens::UPPER, super::Screens::TOUCH] {
            let fresh = super::compose_frame(&top, &bottom, screens);
            for used in [vec![0x5a; fresh.len() * 2], vec![0xa5; fresh.len() / 2], vec![0x77; fresh.len()]] {
                let mut out = used;
                super::compose_frame_into(&top, &bottom, screens, &mut out);
                assert!(out == fresh, "{screens:?}");
            }
        }
    }

    /// The stylus target travels with the selection: named wherever the
    /// composition put it, and absent when the composition left it out.
    /// A host places its stylus area from this, having no other way to
    /// find the screen.
    #[test]
    fn a_layout_names_where_its_touch_screen_landed() {
        assert_eq!(super::Screens::BOTH.layout().touch, Some(1));
        assert_eq!(super::Screens::TOUCH.layout().touch, Some(0));
        assert_eq!(super::Screens::UPPER.layout().touch, None);
    }
}
