//! The engine seam: what a match needs from an emulator, and what a
//! host needs from a match.
//!
//! A netplay match is two consoles linked together — but *which*
//! consoles, and what links them, is the engine's business. The DS
//! games are two DSes on emulated local wireless
//! (`sango-backend-melonds`). An engine's outline is the same whatever
//! the hardware — boot a pair, prime it into a battle, run a rollback
//! session over it, feed local input in and forward the peer's — and
//! the details below it are its own.
//!
//! So the seam is [`Link`], the linked pair itself, and [`Side`], one
//! console of it. An engine hands a link over and the shared
//! [`Match`](crate::Match) does the rest — the rollback loop, the
//! confirmed-input record. Pair-level operations (ticking,
//! snapshotting) live on the link; everything one console answers for
//! itself (display, audio out, savedata) lives on its side, which is
//! also how a console booted with no pair at all
//! ([`Console`](crate::Console)) presents itself. The traits are
//! object-safe on purpose: a `Game` registration cannot name an
//! emulator, so the erasure happens here, at the link, where it costs a
//! virtual call per tick instead of per instruction.
//!
//! A side is borrowed for one call chain and reached only from the
//! thread turning the simulation's crank — a host never holds one. What
//! a host plays is [`audio`](crate::audio)'s ring, which that thread
//! pushes each console's production into on its way past.

/// A whole-link capture — both consoles and anything in flight between
/// them — as the seam carries it. Opaque: only the link that produced
/// it can read it back, and it downcasts to find out. `Sync` because a
/// capture is inert data — threads only ever read one — and the replay
/// machinery shares its keyframes across the host's workers.
pub type Snapshot = Box<dyn std::any::Any + Send + Sync>;

/// Where a pair's frames spent their time ([`Link::take_frame_times`]),
/// summed over both consoles.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameTimes {
    /// All frames' time in the emulator core.
    pub core_us: u64,
    /// Frames drawn, and their time presenting after the core (the
    /// display renderer's composing and hand-over to the window), and the
    /// part of that spent waiting for the GPU to finish.
    pub drawn: u32,
    pub present_us: u64,
    pub gpu_wait_us: u64,
}

/// An emulator's linked pair: two consoles plus whatever connects
/// them, snapshotted and restored as one unit. That is the rollback
/// unit, because the wire between two consoles carries state just as
/// much as the consoles do.
///
/// Everything speaks [`HostInput`](crate::HostInput) — the
/// engine-neutral word hosts, the wire and replays already share — so
/// nothing above a link ever names an emulator's own input type.
pub trait Link: Send + 'static {
    /// Reduce a host's input to what this console could really
    /// produce: keys masked to the pad, a touch clamped to the screen
    /// (or dropped outright by a console with no screen to touch).
    ///
    /// This matters because inputs are simulation state — both peers
    /// must feed their consoles identical values, whatever a host or
    /// the wire handed over. Everything a [`Match`](crate::Match)
    /// applies goes through here first, local and remote alike, and
    /// what the local peer forwards is the sanitized value.
    /// Idempotent by construction: sanitizing twice is sanitizing
    /// once.
    fn sanitize(&self, input: crate::HostInput) -> crate::HostInput;

    /// Advance the pair one video frame.
    fn tick(&mut self, inputs: [crate::HostInput; 2]);

    /// Where the consoles' frames spent their time since the last call,
    /// summed over both, which starts the counts over. Zero where the
    /// engine doesn't measure it.
    fn take_frame_times(&mut self) -> FrameTimes {
        FrameTimes::default()
    }

    /// Capture the link. Reuses `recycled`'s allocations when one is
    /// offered — rollback retires a snapshot nearly every tick, and
    /// these run to megabytes. A recycled snapshot is always one this
    /// link produced earlier.
    fn snapshot(&mut self, recycled: Option<Snapshot>) -> Result<Snapshot, crate::Error>;

    /// Resume from a capture. Simulation continues from the frame
    /// *after* the one that had completed when it was taken.
    fn restore(&mut self, snapshot: &Snapshot) -> Result<(), crate::Error>;

    /// A capture as bytes another process can restore from
    /// ([`decode_snapshot`](Self::decode_snapshot) on a pair of the same
    /// games) — what a live match being spectated ships to its viewers.
    /// `None`: this engine can't.
    fn encode_snapshot(&self, snapshot: &Snapshot) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        self.encode_snapshot_into(snapshot, &mut out).then_some(out)
    }

    /// [`encode_snapshot`](Self::encode_snapshot), appended to `out`, so
    /// a caller can keep one buffer between encodings. `false`: this
    /// engine can't (`out` is then left as it was).
    fn encode_snapshot_into(&self, _snapshot: &Snapshot, _out: &mut Vec<u8>) -> bool {
        false
    }

    /// Inverse of [`encode_snapshot`](Self::encode_snapshot). `None` if
    /// the bytes aren't one, or this engine can't.
    fn decode_snapshot(&self, _bytes: &[u8]) -> Option<Snapshot> {
        None
    }

    /// A hash of the pair's live state, for the in-match desync check:
    /// both peers hash the same settled tick and compare. It must depend
    /// only on what the simulation is — the same on both peers at the
    /// same tick — and nothing a peer keeps for itself (which seat it
    /// draws, its display renderer, an instance's own bookkeeping), or
    /// the check cries wolf. A few hundred microseconds is fine: it runs
    /// on one tick in many ([`StateHasher`](crate::statehash::StateHasher)
    /// is there to build it with). `None`: this engine has none, and the
    /// check stays off.
    fn state_hash(&mut self) -> Option<u64> {
        None
    }

    /// One console's per-side surface: display, audio out, savedata.
    ///
    /// Boxed because the trait must stay object-safe; the box lives
    /// for one call chain, so the cost is a small allocation, not a
    /// design constraint.
    fn side(&mut self, player: usize) -> Box<dyn Side + '_>;
}

/// One console of a boot, as the seam reads it: everything a console
/// answers for itself, with no player index in sight.
///
/// [`Link::side`] hands one out per seat and
/// [`Console::side`](crate::Console) for a machine booted alone, so
/// everything above — a host's audio, the solo ride, a host's frame
/// pump — reads any console through this one surface.
///
/// Borrowed, not owned: a side is a view into wherever the engine
/// keeps the console, alive for one call chain.
/// Which renderer draws a console's picture for display, as melonDS
/// offers them: presentation only (see [`Side::set_display_renderer`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DisplayRendererKind {
    /// The console's own frames, at native resolution.
    #[default]
    Native,
    /// OpenGL (classic).
    OpenGl,
    /// OpenGL (compute shader).
    OpenGlCompute,
}

/// A display renderer and its settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DisplayRenderer {
    pub kind: DisplayRendererKind,
    /// Internal resolution, 1 to 16 times native.
    pub scale: u8,
    /// Compute renderer: "use high resolution coordinates".
    pub hires_coordinates: bool,
    /// Classic renderer: "improved polygon splitting".
    pub better_polygons: bool,
    /// The scale frames come out at, 1 to `scale`, when the window shows
    /// the screens smaller than they are drawn: the GPU shrinks them
    /// before they are copied out (the 3D is still drawn at `scale`).
    /// 0 is `scale`.
    pub output_scale: u8,
}

impl Default for DisplayRenderer {
    fn default() -> Self {
        Self {
            kind: DisplayRendererKind::Native,
            scale: 1,
            hires_coordinates: true,
            better_polygons: false,
            output_scale: 0,
        }
    }
}

impl DisplayRenderer {
    /// Packed into one word, for handing across threads in an atomic.
    pub fn to_bits(self) -> u32 {
        let kind = match self.kind {
            DisplayRendererKind::Native => 0,
            DisplayRendererKind::OpenGl => 1,
            DisplayRendererKind::OpenGlCompute => 2,
        };
        kind | (self.scale.clamp(1, 16) as u32) << 2
            | (self.hires_coordinates as u32) << 7
            | (self.better_polygons as u32) << 8
            | (self.output_scale.min(16) as u32) << 9
    }

    pub fn from_bits(bits: u32) -> Self {
        Self {
            kind: match bits & 3 {
                1 => DisplayRendererKind::OpenGl,
                2 => DisplayRendererKind::OpenGlCompute,
                _ => DisplayRendererKind::Native,
            },
            scale: ((bits >> 2) & 0x1f).clamp(1, 16) as u8,
            hires_coordinates: bits & (1 << 7) != 0,
            better_polygons: bits & (1 << 8) != 0,
            output_scale: ((bits >> 9) & 0x1f).min(16) as u8,
        }
    }
}

pub trait Side {
    /// The console's current display as RGBA8, in the layout order the
    /// engine's [`Backend::screen_layout`] declares. `None`
    /// before its first frame.
    fn frame(&mut self) -> Option<Vec<u8>>;

    /// On a two-screen console, whether the main display engine (the
    /// one with 3D) draws on the upper screen: what a host's "auto"
    /// screen sizing follows. A read of display state that changes
    /// nothing; `None` where it doesn't apply.
    fn main_engine_upper(&mut self) -> Option<bool> {
        None
    }

    /// Draw this console's picture with `renderer` from here on, for
    /// display only: nothing it does reaches the simulation, so it is a
    /// host's choice like the screen arrangement, never part of a match.
    /// `false` where the engine can't (the setting then reads as
    /// native). The default can only do native.
    fn set_display_renderer(&mut self, renderer: DisplayRenderer) -> bool {
        renderer.kind == DisplayRendererKind::Native
    }

    /// Draw the display renderer's frames into `share`'s images on the
    /// GPU ([`DisplayShare`](crate::DisplayShare)), or read them back
    /// again (`None`). Frames the images can't take still come back the
    /// usual way. The default has no display renderer to share.
    fn set_display_share(&mut self, share: Option<std::sync::Arc<crate::DisplayShare>>) {
        let _ = share;
    }

    /// [`frame`](Self::frame) at the display renderer's resolution:
    /// `(scale, pixels)`, the same layout `scale` times larger each way.
    fn frame_scaled(&mut self) -> Option<(u32, Vec<u8>)> {
        self.frame().map(|f| (1, f))
    }

    /// [`frame_scaled`](Self::frame_scaled) into `out`, reusing its
    /// allocation: a display renderer's frame is megabytes, and a fresh
    /// one every tick costs more than the copy. Returns the scale.
    fn frame_scaled_into(&mut self, out: &mut Vec<u8>) -> Option<u32> {
        let (scale, frame) = self.frame_scaled()?;
        *out = frame;
        Some(scale)
    }

    /// [`frame_scaled`](Self::frame_scaled), shared: a display
    /// renderer's frame as the console holds it, not copied. `spare` is
    /// for a frame that has to be made here (edited, or native), and is
    /// taken when it is used.
    fn frame_scaled_shared(&mut self, spare: &mut Vec<u8>) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        let _ = spare;
        self.frame_scaled().map(|(scale, f)| (scale, std::sync::Arc::new(f)))
    }

    /// Whether the display renderer has drawn a frame yet (it takes a
    /// moment to start: until then [`frame_scaled`](Self::frame_scaled)
    /// is the native picture). The default has none.
    fn has_display_frame(&mut self) -> bool {
        false
    }

    /// The picture at native resolution even while a display renderer
    /// draws it (when the console's own picture goes dark): the display
    /// renderer's, cut down to one pixel per native pixel. What a
    /// replay's captures keep, every tick, so it has to be cheap.
    fn frame_native(&mut self) -> Option<Vec<u8>> {
        self.frame()
    }

    /// Turn rasterization on or off for this console.
    ///
    /// A netplay match renders only the local side — skipping the
    /// remote one is most of what makes a rollback tick cheap — but a
    /// host showing both (training's picture-in-picture) turns the
    /// other back on. Frameskip is unserialized and invisible to the
    /// simulation, so this is rollback-safe.
    fn set_render(&mut self, on: bool) {
        let _ = on;
    }

    /// Make this console's sound for the host, or not. Off for a seat
    /// nobody can ever listen to (a live match's remote seat, whose sound
    /// is drained and dropped every tick), which saves its synthesis.
    /// Host-side only: the console's own work and its savestates are the
    /// same either way, so it is rollback-safe. Turning it back on starts
    /// from silence, so it follows what the session is, never who is
    /// listening at the moment.
    fn set_host_audio(&mut self, on: bool) {
        let _ = on;
    }

    /// With rendering on: whether this tick is only the one before a
    /// shown tick. A console whose picture for a tick is prepared during
    /// the tick before (the DS draws a frame's 3D in the frame ahead of
    /// it, and a tick need not start at a frame boundary) draws only
    /// what the shown tick's picture takes from it. Presentation only,
    /// like [`set_render`](Self::set_render).
    fn set_render_prep(&mut self, prep: bool) {
        let _ = prep;
    }

    /// Which frame a tick hands over: on (the default) the one it just
    /// finished, off the one before it, a tick later. Set before the
    /// step and before [`set_render_prep`](Self::set_render_prep), which
    /// has a prep tick draw that earlier frame in full when this is off.
    /// Presentation only, like [`set_render`](Self::set_render). Engines
    /// that always hand over the finished frame ignore it.
    fn set_present_finished(&mut self, on: bool) {
        let _ = on;
    }

    /// Whether the console's CPUs run on a recompiler (a JIT) right now,
    /// for a host's diagnostics; `None` where the backend has no such
    /// choice.
    fn jit_active(&mut self) -> Option<bool> {
        None
    }

    /// Whether the console's frames run at the pace they are watched
    /// (the default) or as fast as they go (a catch-up, a seek): a
    /// display renderer keeps its GPU work shallow for the first, so the
    /// window drawing beside it isn't held up, and lets it queue up for
    /// the second. The default has no display renderer to tell.
    fn set_display_paced(&mut self, paced: bool) {
        let _ = paced;
    }

    /// Which of this console's screens the host will actually put in
    /// front of someone, as a bitmask over the order
    /// [`Backend::screen_layout`] declares.
    ///
    /// A console may compose a screen nobody is shown: a cart can spend a
    /// whole mode on one of them, and a host can be arranged to present
    /// one of the two. Whatever draws the screen that is dropped is doing
    /// work for nobody, and on the DS that is a whole 2D engine.
    ///
    /// Like [`Side::set_render`] this is presentation, not simulation:
    /// what the skipped engine would have drawn is read by nothing the
    /// match depends on, so it is rollback-safe and two peers arranged
    /// differently still play the same match.
    fn set_displayed_screens(&mut self, screens: u8) {
        let _ = screens;
    }

    /// The cartridge's savedata as it stands, or `None` for a game
    /// that has never written any.
    fn export_save(&mut self) -> Option<Vec<u8>> {
        None
    }

    /// The exact audio clock in samples per second, with a nonzero denominator.
    fn audio_sample_rate(&mut self) -> num_rational::Ratio<u32>;

    /// Take up to `out`'s worth of this console's produced audio, as
    /// interleaved stereo, and answer with how much it had in total —
    /// frames, counting both what went into `out` and what would not
    /// fit. Taking it consumes it.
    ///
    /// One number, because the split is the caller's own arithmetic: a
    /// drain always fills `out` as far as it goes, so the frames that
    /// landed are `min(total, out.len() / 2)` and the rest is still in
    /// the console. What a caller cannot derive is the total — which is
    /// how a caller knows to come back for the rest — so that is what
    /// comes back.
    ///
    /// Called from the thread that ticks the console, right after the
    /// tick: a session's [`Pump`](crate::audio) empties it into the ring
    /// a host plays, so nothing a console keeps ever has to survive
    /// until a sound callback comes asking.
    fn drain_audio(&mut self, out: &mut [i16]) -> usize;

    /// Capture the console's sound chip as it stands, to play on by
    /// itself where the sound runs out (see
    /// [`Sustain`](crate::audio::Sustain)): into `into`'s own if it holds
    /// one this console made, else a new one. Answers whether it did; a
    /// console with no such chip leaves `into` alone and answers false.
    fn capture_sustain(&mut self, _into: &mut Option<Box<dyn crate::audio::Sustain>>) -> bool {
        false
    }

    /// The console's sound can be made at another speed than its game's
    /// with every note at its own pitch ([`stretch_start`](Self::stretch_start)).
    fn can_stretch(&self) -> bool {
        false
    }

    /// A second sound chip, going on from where the console's sound is
    /// now. After each tick, [`stretch_advance`](Self::stretch_advance)
    /// has it play what the game played, at another speed: the notes
    /// last longer or shorter, and nothing is cut or repeated. `None`
    /// where it can't be done (now, or on this console).
    fn stretch_start(&mut self) -> Option<Box<dyn crate::audio::Stretched>> {
        None
    }

    /// The sound of what the console ran since `chip` was started or
    /// last advanced, `factor` times as long, onto the end of `out`.
    /// False, with nothing added, if it can't be made: `chip` is no use
    /// any more.
    fn stretch_advance(&mut self, _chip: &mut dyn crate::audio::Stretched, _factor: f64, _out: &mut Vec<i16>) -> bool {
        false
    }

    /// Every note `chip` plays stands exactly where the console's own
    /// does.
    fn stretch_in_step(&mut self, _chip: &mut dyn crate::audio::Stretched) -> bool {
        false
    }

    /// Frames of the console's own sound, up to the end of the last
    /// tick, that [`drain_audio`](Self::drain_audio) has yet to give.
    fn stretch_console_behind(&mut self, _chip: &mut dyn crate::audio::Stretched) -> usize {
        0
    }

    /// [`capture_sustain`](Self::capture_sustain) from where `chip`'s
    /// sound is.
    fn capture_stretched_sustain(
        &mut self,
        _chip: &mut dyn crate::audio::Stretched,
        _into: &mut Option<Box<dyn crate::audio::Sustain>>,
    ) -> bool {
        false
    }
}

/// One screen a console presents.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
}

impl Screen {
    /// Size of this screen in a frame buffer, in bytes (RGBA8).
    pub fn len(&self) -> usize {
        (self.width * self.height * 4) as usize
    }
}

/// The screens a console presents, left to right in the order a
/// [`frame`](Link::frame) buffer lays them out.
///
/// A GBA has one; a DS has two. They are listed rather than described
/// by a count and a shared size because nothing guarantees a console's
/// screens match each other — and a host laying out a pane wants each
/// one's dimensions anyway.
///
/// A session may compose fewer screens than its console has — see
/// [`Backend::screen_layout`] — so this describes what the frames
/// actually carry, not what the hardware owns.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScreenLayout {
    pub screens: Vec<Screen>,
    /// Index into [`screens`](Self::screens) of the one a stylus points
    /// at. `None` both for a console with no touch screen and for a
    /// session that composes without it — a host has nothing to point
    /// at either way, which is the only question it asks. Positional
    /// guessing is not an option: a selection can put the touch screen
    /// anywhere in the layout, or leave it out.
    pub touch: Option<usize>,
}

impl ScreenLayout {
    /// A layout with no touch screen in it. Composers that present one
    /// say so with [`with_touch`](Self::with_touch).
    pub fn new(screens: impl IntoIterator<Item = Screen>) -> Self {
        ScreenLayout {
            screens: screens.into_iter().collect(),
            touch: None,
        }
    }

    /// Mark the screen at `index` as the stylus target. Panics on an
    /// index this layout has no screen for: a console that composes a
    /// touch screen it isn't presenting is a bug in the composer, and
    /// one that reaches a host silently misplaces every stylus press.
    pub fn with_touch(mut self, index: usize) -> Self {
        assert!(index < self.screens.len(), "touch screen is not in this layout");
        self.touch = Some(index);
        self
    }

    /// A single-screen layout, the common case.
    pub fn single(width: u32, height: u32) -> Self {
        ScreenLayout::new([Screen { width, height }])
    }

    /// The same screens `scale` times larger each way: the shape of a
    /// display renderer's frame ([`Side::frame_scaled`]).
    pub fn scaled(&self, scale: u32) -> Self {
        ScreenLayout {
            screens: self
                .screens
                .iter()
                .map(|s| Screen {
                    width: s.width * scale,
                    height: s.height * scale,
                })
                .collect(),
            touch: self.touch,
        }
    }

    /// Size of a whole frame in bytes (RGBA8).
    pub fn buffer_len(&self) -> usize {
        self.screens.iter().map(Screen::len).sum()
    }

    /// The screens side by side, as a host sizes one texture for them.
    /// Screens of unequal height take the tallest, which is what leaves
    /// a shorter one letterboxed rather than skewed.
    ///
    /// Side by side because a DS's two screens stacked are twice as tall
    /// as they are wide, and every display a host draws into is wider
    /// than it is tall: stacked, the pane fits to height and wastes most
    /// of the width, leaving both screens small. Turned on their side the
    /// pair is 4:3 and fills what is actually there. Other arrangements
    /// are re-packed from this one ([`crate::screens`]).
    pub fn composite_size(&self) -> (u32, u32) {
        (
            self.screens.iter().map(|s| s.width).sum(),
            self.screens.iter().map(|s| s.height).max().unwrap_or(0),
        )
    }
}

/// Which session a console's shape is being asked for, described
/// enough to answer.
///
/// A cart can use fewer of its console's screens in a link battle than
/// it does played alone — EXE OSS runs its whole netbattle on the
/// upper screen — and fewer in one match mode than another: BN5DS
/// carries its touch screen for Team Battle and not for the plain
/// subtypes. So the layout is a question about the session, and the
/// match type is part of what a session is; carrying it here is what
/// makes the question unaskable without the answer's input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionMode {
    /// A primed pair: live netplay, its replay, and training against
    /// it — everything [`Backend::start`] and
    /// [`Backend::open_replay`] produce. `match_type` is the mode the
    /// pair was primed into, indexed as the registration's
    /// `match_types` table lists it (the same pair
    /// [`StartConfig::match_type`] carries).
    PvP { match_type: (u8, u8) },
    /// One console on its own, as [`Backend::start_solo`] boots it.
    /// No match type: a cart played alone is in no mode.
    Solo,
}

/// Starts matches for one game on whatever engine that game uses.
///
/// This is the registration seam: a `Game` registration holds one of
/// these, so the registry never names a backend and the app never
/// learns which emulator a game runs on. What comes back from
/// [`start`](Backend::start) is the one concrete
/// [`Match`](crate::Match) — the engine underneath it is erased at the
/// [`Link`].
pub trait Backend: Sync {
    /// How this build simulates this game, as one number: bumping it
    /// says "a match here no longer runs the way it used to". Both
    /// consumers of that fact use this same value.
    ///
    /// - Replays. Recorders stamp it into each side's metadata, and
    ///   playback requires the recorded value to equal the current one
    ///   — so a bump invalidates this game's existing recordings and
    ///   nobody else's.
    /// - Netplay. Peers announce it beside the game they've picked, and
    ///   a pairing whose two values differ is refused before either
    ///   side commits — the two builds would simulate the same inputs
    ///   into different matches.
    ///
    /// Bump it when anything under this backend changes in a way that
    /// makes the same inputs produce a different match (input mapping,
    /// priming, trap layout, the emulated timeline underneath it).
    /// Because the number comes off the backend a registration holds,
    /// that costs the games that changed and no others — the wire's own
    /// `PROTOCOL_VERSION` is for changes to the netplay protocol
    /// itself, and container-wide replay layout changes still belong to
    /// `sango_replay::VERSION`.
    ///
    /// Two independent things can move a match, though, and one backend
    /// serves every game on its emulator: so both engines pack their
    /// own version into the high 16 bits and the game's into the low
    /// 16. An emulator change bumps the engine half once and re-cuts
    /// every game it runs; a game's own priming or traps bump only that
    /// game's half. Nobody outside reads the halves apart — to its two
    /// consumers this is one opaque number, compared for equality (and,
    /// in the lobby, for which of the two peers is behind).
    fn sim_version(&self) -> u32;

    /// Whether this backend can still re-simulate a recording made at
    /// sim version `recorded` ([`ReplayConfig::sim_version`](crate::ReplayConfig::sim_version)
    /// tells [`open_replay`](Self::open_replay) which). A backend that
    /// keeps an older behavior around for its recordings says so here;
    /// netplay still pairs on [`sim_version`](Self::sim_version) alone.
    /// The default plays only the current one.
    fn replays_sim_version(&self, recorded: u32) -> bool {
        recorded == self.sim_version()
    }

    /// How many ticks the game's own link takes to bring the other
    /// player's input onto a console's screen in a match: a frame shown
    /// that many ticks or fewer past the last confirmed input is exact,
    /// whatever was guessed after it. What a host holding back guessed
    /// frames goes by ([`Match::set_hold_guessed`](crate::Match::set_hold_guessed)).
    /// `None` where it isn't known (the default).
    fn peer_input_delay(&self) -> Option<u32> {
        None
    }

    /// How this game's console presents its display in `mode`, known
    /// before a session exists so a host can lay out its pane.
    ///
    /// Per-mode because a cart may compose fewer screens in a link
    /// battle than it does played alone, or in one match mode than
    /// another: a DS game whose netbattle lives entirely on the upper
    /// screen presents that one, and a pane, an export and a stylus
    /// area all follow from the layout rather than each re-deriving
    /// the rule. Whatever comes back must
    /// match what that mode's frames actually carry — a session sizes
    /// its framebuffer from this, and a frame of the wrong size is
    /// dropped rather than drawn.
    fn screen_layout(&self, mode: SessionMode) -> ScreenLayout;

    /// The buttons this game's console has, as a mask over the
    /// [`keys`](crate::keys) bits a host sets in
    /// [`HostInput::keys`](crate::HostInput). A GBA's pad is ten; the
    /// DS adds X and Y.
    ///
    /// A host draws its input displays from this. The screen count used
    /// to stand in for the question — two screens meant a DS — and
    /// can't any more, now that a session composes whichever screens
    /// its mode uses.
    fn keys_mask(&self) -> u32;

    /// The console's native rate in emulated ticks (video frames) per second.
    /// The denominator must be nonzero. Hosts convert this to floating point
    /// for pacing; video encoders retain the ratio for exact timestamps.
    /// GBA and DS clocks differ, and neither is exactly 60 Hz.
    fn tps(&self) -> num_rational::Ratio<u32>;

    /// Boot a pair, prime it into a link battle, and start the rollback
    /// session over it.
    fn start(&self, config: StartConfig) -> Result<crate::Match, crate::Error>;

    /// Boot one console on its own, for a host that just wants to play
    /// the game. Not every engine offers this — a game supported for
    /// netplay only says so by leaving it alone.
    fn start_solo(&self, config: crate::SoloConfig) -> Result<crate::Solo, crate::Error> {
        let _ = config;
        Err(crate::Error::Unsupported("this game has no single-player support"))
    }

    /// Re-simulate a recorded match from its inputs. Cheap: the two
    /// simulations a [`ReplaySet`](crate::ReplaySet) offers boot when
    /// the host asks for them. An engine implements this by handing
    /// [`ReplaySet::new`](crate::ReplaySet::new) its
    /// [`ReplayBoot`](crate::ReplayBoot) — the machinery above the boot
    /// is the seam's.
    fn open_replay(&self, config: crate::ReplayConfig) -> Result<crate::ReplaySet, crate::Error> {
        let _ = config;
        Err(crate::Error::Unsupported("this game has no replay support"))
    }
}

/// A cartridge as its own ROM header names it.
///
/// A match can span two variants and two regions — Gregar against
/// Falzar, a Japanese cart against an American one — and an engine may
/// need per-cartridge support for each seat. But a backend hangs off
/// the *local* game, so the peer arrives as an identity the game's own
/// crate resolves against its siblings, which is the only place that
/// knows what they are. That keeps the seam free of registry types and
/// needs no downcasting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PeerRom {
    /// 4-byte ROM code, e.g. `b"BR5E"`.
    pub code: [u8; 4],
    /// Mask-ROM revision.
    pub revision: u8,
}

/// Everything a match needs to come up, in terms every engine shares.
/// Both peers pass identical values except
/// [`local_player`](Self::local_player).
pub struct StartConfig<'a> {
    /// Per-console ROM images, already patched. `roms[i]` runs on
    /// console `i`; a single-cart game passes the same image twice.
    pub roms: [&'a [u8]; 2],
    /// Per-console save memory.
    pub saves: [Option<&'a [u8]>; 2],
    /// Optional DS firmware color indices in console order.
    pub firmware_colors: [Option<u8>; 2],
    /// The negotiated match seed, for whatever reseeding the game's
    /// priming does.
    pub rng_seed: [u8; 16],
    /// The negotiated match clock, pinned into both consoles.
    pub rtc: std::time::SystemTime,
    /// The game's mode selection (type and subtype).
    pub match_type: (u8, u8),
    /// The peer's cartridge (see [`PeerRom`](crate::PeerRom)), which
    /// the local game's crate resolves against its siblings when the
    /// engine needs per-cartridge support for that seat.
    pub peer_rom: crate::PeerRom,
    /// Which console this peer drives.
    pub local_player: usize,
    /// How many ticks behind the frontier to present. Purely local.
    pub present_delay: u32,
    /// Where the pair's sound goes — the producing end of a
    /// [`channel`](crate::audio::channel) whose other end the host
    /// plays. The simulation pushes into it every tick and takes back
    /// what a rollback revokes, so a host's device callback never
    /// reaches past the lock this pair ticks under. `None` for a caller
    /// with nobody listening (the offline analysis passes, the probe
    /// harnesses).
    pub audio: Option<crate::AudioIn>,
    /// Abandon the priming walk if this flips, failing the start with
    /// [`Error::Cancelled`]. The walk is seconds of blocking emulation
    /// on a DS-class game and a host runs it under a session the user
    /// can already leave — without this, leaving waits out the whole
    /// walk. `None` for a caller with nothing to cancel from (the
    /// offline analysis passes, the probe harnesses).
    pub cancel: Option<&'a std::sync::atomic::AtomicBool>,
}
