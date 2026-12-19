//! PvP-engine support: the priming walk.
//!
//! Nothing here touches the link protocol: the two consoles negotiate
//! for real over emulated local wireless. Priming is PC redirects into
//! the game's own code: every menu state,
//! sound and byte of the save is written by the game itself.
//!
//! The route, power-on to a Wave Battle: the logo and notice (timed),
//! the intro movie (skippable), the title's PRESS START, the file select
//! (DATA01/DATA02), CONTINUE, the field's Menu button, the menu's
//! NETWORK, the two save prompts and "Save Complete!", the Network
//! menu's DS Wireless Play, Wave Battle, As Host / As Client, the
//! client's pick of the host out of its list, the host's "Initiate a
//! connection?", the mode both pick, and the host's turn count. The
//! mapping, with every site's surroundings, is `docs/route_rj_us.md` in
//! the sango project this crate came out of.
//!
//! Three kinds of answer:
//!
//! - **Redirects** at a screen's input check into the branch the press
//!   or touch would have taken, with the cursor written first where the
//!   branch reads one. Every one of them sits inside an overlay that
//!   shares its addresses with others (the title, the field and the
//!   battle all load at 0x0212c6a0; the field's subscreen and the comm
//!   module both load at 0x02166020), so each checks the four code
//!   bytes at its own site before acting.
//! - **One confirm**: A, written into the game's own newly-pressed pad
//!   word right after the main loop refreshes it, but only while the
//!   message printer is waiting for a confirm or holding a choice open.
//!   That answers both save prompts (and the game saves for itself),
//!   "Save Complete!", the Network welcome box, the host's "Initiate a
//!   connection?" and the host's turn count, each of which opens with
//!   its cursor on the answer wanted (Yes, 15 turns).
//! - **Speed-ups** that change how long the boot takes, never what it
//!   does: the logo's and title's dwells, whole message boxes per
//!   frame, instant fades, and the ARM7's flash wait capped at a tick.
//!
//! The pair is symmetric, so the seats are assigned rather than
//! negotiated: **console 0 takes As Host and console 1 As Client**. Both
//! peers walk both consoles, so both agree without asking.

use sango_backend_melonds::{Link, Nds};

use std::sync::atomic::{AtomicBool, Ordering};

/// The game's engine support.
pub struct Pvp {
    layout: &'static priming::Layout,
    /// Feed both players' pads straight into the battle instead of
    /// through the game's DataSharing ring ([`priming::feed`]): fixed,
    /// or `None` to follow [`set_direct_input`].
    direct_input: Option<bool>,
}

/// The direct input feed's setting, which the registration follows:
/// on, the battle sees a press one battle frame after it was made (the
/// game's own minimum); off, three, as on hardware. Both peers must
/// agree, so it is part of the sim version, and the lobby turns away a
/// peer on the other setting. On by default.
static DIRECT_INPUT: AtomicBool = AtomicBool::new(true);

/// Flip the direct input feed for every match started from here on.
/// A host's settings toggle.
pub fn set_direct_input(on: bool) {
    DIRECT_INPUT.store(on, Ordering::Relaxed);
}

/// Whether matches started now use the direct input feed.
pub fn direct_input() -> bool {
    DIRECT_INPUT.load(Ordering::Relaxed)
}

/// Sim 15's longer CPU slices for matches started from here on (the
/// Settings > Netplay toggle). Like the feed, both peers must agree, so it is part of
/// the sim version and the lobby turns away a peer on the other one. Off
/// by default: sim 14.
static LONG_SLICES: AtomicBool = AtomicBool::new(false);

/// Flip sim 15 for every match started from here on.
pub fn set_long_slices(on: bool) {
    LONG_SLICES.store(on, Ordering::Relaxed);
}

/// Whether matches started now run sim 15.
pub fn long_slices() -> bool {
    LONG_SLICES.load(Ordering::Relaxed)
}

/// Whether the feed passes the battle's link check while fighting
/// ([`priming`]'s `link_check`). Always on in play; a test harness turns
/// it off to show what a trip does without it.
static LINK_GUARD: AtomicBool = AtomicBool::new(true);

#[doc(hidden)]
pub fn set_link_guard(on: bool) {
    LINK_GUARD.store(on, Ordering::Relaxed);
}

/// What US Red Joker's registration closes over: the feed follows the
/// setting.
pub static US_RJ: Pvp = Pvp {
    layout: &priming::US_RJ,
    direct_input: None,
};

/// US Red Joker with the feed fixed on, and fixed off, for comparing
/// the two.
pub static US_RJ_DIRECT: Pvp = Pvp {
    layout: &priming::US_RJ,
    direct_input: Some(true),
};
pub static US_RJ_DATASHARING: Pvp = Pvp {
    layout: &priming::US_RJ,
    direct_input: Some(false),
};

/// US Black Ace's: the feed follows the setting.
pub static US_BA: Pvp = Pvp {
    layout: &priming::US_BA,
    direct_input: None,
};

/// JP Red Joker's: the feed follows the setting.
pub static JP_RJ: Pvp = Pvp {
    layout: &priming::JP_RJ,
    direct_input: None,
};

/// JP Black Ace's: the feed follows the setting.
pub static JP_BA: Pvp = Pvp {
    layout: &priming::JP_BA,
    direct_input: None,
};

impl Pvp {
    fn direct(&self) -> bool {
        self.direct_input.unwrap_or_else(direct_input)
    }

    /// The direct feed's counters on one console: direct frames, kept
    /// frames, applied-decisions hash, own stamp, conflicts, direct
    /// frames from the freshest records. Zero with the feed off.
    pub fn feed_counts(&self, nds: &mut Nds) -> [u32; 6] {
        self.layout.feed_counts(nds)
    }

    /// Link checks the feed passed while fighting that the game would
    /// have failed, on one console. Zero with the feed off.
    pub fn link_guarded(&self, nds: &mut Nds) -> u32 {
        let stage = priming::layout_of(nds).unwrap_or(self.layout).ram.feed_stage;
        nds.read32(stage + priming::feed::LINK_GUARDED)
    }
}

/// What a game half (sim version) runs: the version a pair was armed
/// with, live or a recording's.
#[derive(Clone, Copy, Default)]
struct Rules {
    /// The direct input feed ([`priming::feed`]).
    direct: bool,
    /// The Wi-Fi battle's Custom Screen timer (`CodeOffsets::wifi_timer`).
    wifi_timer: bool,
    /// The whole-pair feed on every build whose sites are known, not
    /// only on two RJ US consoles ([`priming::Layout::whole_pair`]).
    whole_all: bool,
    /// Both consoles on the same DS frame in every battle phase: the
    /// wireless library's periodic one-line frame stretch dropped
    /// ([`priming::Layout::steady_frame_traps7`]), each round's first
    /// Custom Screen opened on both together
    /// ([`priming::Layout::round_open_hold`]), and the pair's battle
    /// steps put on the same vblank outside fighting too
    /// ([`priming::Layout::align`]).
    aligned: bool,
    /// The longest ARM9 slice ahead of the ARM7, in system cycles
    /// ([`melonds::Nds::set_max_slice_cycles`]).
    slice: u32,
    /// Both pad objects cleared at each round's start
    /// ([`priming::Layout::feed_traps`]): the consoles may run a
    /// different number of battle frames between rounds (the round
    /// opening's who-goes-first handshake rides the wireless link), and
    /// the pad objects' key-repeat phase counts every one of them.
    pad_reset: bool,
    /// Whole records fed in each round's opening (battle state 0) too,
    /// not only while fighting: its who-goes-first handshake waits on
    /// the slots' flags and RNG words, which DataSharing can bring a
    /// frame apart on the two consoles; fed, both see them on the same
    /// frame and start the round together.
    opening_whole: bool,
    /// While fighting, a frame runs only once its DataSharing set is in,
    /// as in the game, instead of on every due vblank whatever came. The
    /// game pairs each frame with one set: a frame that runs without
    /// one leaves that console a set behind its frames for good, so
    /// once the frames wait on sets again (the Custom Screen, a round's
    /// end) everything DataSharing brings, the Custom Screen's OK
    /// included, reaches it a frame earlier or later than the other
    /// console (RE notes `docs/wireless_netcode.md`, "A frame without
    /// its set"). With the feed and the alignment a set is nearly always
    /// in by then; when one console's frame runs long, the other now
    /// waits for it as a real pair would.
    set_lockstep: bool,
}

impl Rules {
    /// The versions this build still runs; `None` for the rest.
    fn of(sim: u16) -> Option<Rules> {
        match sim {
            1 => Some(Rules { direct: false, wifi_timer: false, whole_all: false, aligned: false, slice: 256, pad_reset: false, opening_whole: false, set_lockstep: false }),
            6 => Some(Rules { direct: true, wifi_timer: false, whole_all: false, aligned: false, slice: 256, pad_reset: false, opening_whole: false, set_lockstep: false }),
            7 => Some(Rules { direct: true, wifi_timer: true, whole_all: false, aligned: false, slice: 256, pad_reset: false, opening_whole: false, set_lockstep: false }),
            8 => Some(Rules { direct: false, wifi_timer: true, whole_all: false, aligned: false, slice: 256, pad_reset: false, opening_whole: false, set_lockstep: false }),
            9 => Some(Rules { direct: true, wifi_timer: true, whole_all: true, aligned: false, slice: 256, pad_reset: false, opening_whole: false, set_lockstep: false }),
            10 => Some(Rules { direct: true, wifi_timer: true, whole_all: true, aligned: true, slice: 256, pad_reset: false, opening_whole: false, set_lockstep: false }),
            11 => Some(Rules { direct: true, wifi_timer: true, whole_all: true, aligned: true, slice: 1024, pad_reset: false, opening_whole: false, set_lockstep: false }),
            12 => Some(Rules { direct: true, wifi_timer: true, whole_all: true, aligned: true, slice: 256, pad_reset: true, opening_whole: true, set_lockstep: false }),
            13 => Some(Rules { direct: true, wifi_timer: true, whole_all: true, aligned: true, slice: 1024, pad_reset: true, opening_whole: true, set_lockstep: false }),
            14 => Some(Rules { direct: true, wifi_timer: true, whole_all: true, aligned: true, slice: 256, pad_reset: true, opening_whole: true, set_lockstep: true }),
            15 => Some(Rules { direct: true, wifi_timer: true, whole_all: true, aligned: true, slice: 1024, pad_reset: true, opening_whole: true, set_lockstep: true }),
            _ => None,
        }
    }
}

/// See [`peer_input_delay`](sango_backend_melonds::GameSupport::peer_input_delay).
/// Also what the ping-based Frame Delay suggestion goes by.
pub const PEER_INPUT_DELAY: u32 = 2;

/// The Frame Delay below which, with the direct input feed on, a match
/// runs ahead of the original hardware's own link delay: the lobby warns
/// under it and the ping-based suggestion never goes under it.
pub const MIN_RECOMMENDED_FRAME_DELAY: u32 = 3;

impl sango_backend_melonds::GameSupport for Pvp {
    /// 1: the first shipped walk.
    /// 2: the direct input feed (only with it on; 1 with it off).
    /// 3: the feed takes a trailing console's same-tick record.
    /// 4: whole records, the frame gate open while fighting, the pair aligned.
    /// 5: a whole pair's step takes both players' pads read on that step.
    /// 6: a whole pair's live record follows the pad each console actually
    ///    reads, also when its frame straddles a tick; and the battle's link
    ///    check passes while fighting (RJ US).
    /// 7: 6 with the Wi-Fi battle's Custom Screen timer (120 s, then OK is
    ///    pressed for the player).
    /// 8: 1 (the feed off) with that timer.
    /// 9: 7 with the whole-pair feed (5 and 6) on every build, not only
    ///    on two RJ US consoles (BA US, RJ JP, BA JP and mixed pairs).
    /// 10: 9 with both consoles on the same DS frame in every battle
    ///    phase: no wireless frame stretch or catch-up, each round's first Custom
    ///    Screen opened together, the steps aligned outside fighting.
    /// 11: 10 with the CPUs in slices of up to 1024 system cycles instead
    ///    of 256 (~14% less to run a frame). DEPRECATED (2026-12-11): a
    ///    match on it split the two consoles' own link (replayed exactly,
    ///    so the simulation, not the network). Kept only for its
    ///    recordings; no setting picks it.
    ///
    ///    (That split was the round-opening gap 12 fixes, not the slices:
    ///    it shows on 10 the same way.)
    /// 12: 10 with each round's opening (battle state 0, who goes first)
    ///    fed whole records, as fighting is, so both consoles finish it
    ///    on the same frame: through DataSharing one could finish a
    ///    frame sooner, and the pad objects' key-repeat phase, which
    ///    counts every battle frame, then ran a frame apart for the
    ///    whole next round. Both pad objects are also cleared at each
    ///    round's start, so nothing from before it can carry over.
    /// 13: 12 with 11's CPU slices (picked by the slices toggle until 15
    ///    replaced it).
    /// 14: 12 with fighting frames waiting for their DataSharing set: a
    ///    console that ran one without it (its partner's frame had run
    ///    long) was a set behind for the rest of the match, so the next
    ///    round's Custom Screen took its OK a frame apart on the two
    ///    consoles and the round went on from there apart.
    /// 15: 14 with 11's CPU slices (the Settings > Netplay toggle).
    ///
    /// The next simulation revision is 16.
    ///
    /// Recordings at 1, 6, 7, 8, 9, 10, 11, 12 and 13 still replay as they were made
    /// ([`replays`](sango_backend_melonds::GameSupport::replays)).
    fn sim_version(&self) -> u16 {
        if self.direct() {
            if long_slices() {
                15
            } else {
                14
            }
        } else {
            8
        }
    }

    fn replays(&self, sim: u16) -> bool {
        Rules::of(sim).is_some()
    }

    /// Measured with `rollback_cost` (the picture check at each lag, frames
    /// handed over as they finish): a console's picture first differs from
    /// the no-rollback run's PEER_INPUT_DELAY + 1 ticks past the last
    /// confirmed input, never sooner, the game's link taking that long to
    /// carry a press from one console onto the other's screen.
    fn peer_input_delay(&self) -> Option<u32> {
        Some(PEER_INPUT_DELAY)
    }

    /// The direct feed and the Custom Screen timer stand for the pair's
    /// whole life, replay stats pairs included: the feed's between-ticks
    /// step and both's traps.
    fn arm(&self, link: &mut Link, sim: u16) {
        let rules = Rules::of(sim).unwrap_or_default();
        // Sim 11's, 13's and 15's slices, and 256 for the others: a pair
        // is reused only within one sim, but set it either way.
        for seat in 0..2 {
            link.console(seat).set_max_slice_cycles(rules.slice.max(256));
        }
        if rules.direct {
            self.layout.arm_feed(link, rules.wifi_timer, rules.whole_all, rules.aligned, rules.pad_reset, rules.opening_whole, rules.set_lockstep);
        } else {
            // The listener's traps on a pair that may never walk (see
            // `arm_feed`), and the timer's.
            for (seat, lay) in self.layout.pair(link).into_iter().enumerate() {
                let (mut traps, traps7) = priming::Layout::listener_traps(link, seat);
                if rules.wifi_timer {
                    traps.extend(lay.wifi_timer_traps());
                }
                link.console(seat).set_traps(priming::merge(traps));
                link.console(seat).set_traps7(traps7);
            }
        }
    }

    fn prime(
        &self,
        link: &mut Link,
        match_type: (u8, u8),
        rng_seed: [u8; 16],
        events: &sango_match::telemetry::EventSink,
        cancel: Option<&std::sync::atomic::AtomicBool>,
        sim: u16,
    ) -> Result<(), sango_match::Error> {
        // The walk installs everything (its own traps and the standing
        // lifecycle set) and runs to the first round's start on both
        // consoles; see `Layout::walk`. The feed and the timer ride along
        // by the same version `arm` was given, so a setting flipped in
        // between can't split the pair's own setup.
        let rules = Rules::of(sim).unwrap_or_default();
        self.layout.walk(
            link,
            match_type,
            rng_seed,
            events,
            cancel,
            rules.direct,
            rules.wifi_timer,
            rules.whole_all,
            rules.aligned,
            rules.pad_reset,
            rules.opening_whole,
            rules.set_lockstep,
        )
    }

    /// A live match viewer's pair: the frame edits that hide what the
    /// traps the walk installed can't (see `crate::spectator`).
    fn spectate(&self, link: &mut Link, roms: [&[u8]; 2]) {
        if let Some(hiding) = link.spectator() {
            // Each console's "Hidden": its player's packages' label
            // (the viewer sets it), else its cart's own.
            let names = [0, 1].map(|seat| crate::spectator::NameSource::from_rom(roms[seat], hiding.label(seat)));
            link.set_display_filter(Some(std::sync::Arc::new(crate::spectator::Filter::new(hiding, names))));
        }
    }

    /// Both screens: the Custom Screen is on the touch screen and takes
    /// the stylus as well as the buttons.
    fn pvp_screens(&self, _match_type: (u8, u8)) -> sango_backend_melonds::Screens {
        sango_backend_melonds::Screens::BOTH
    }

    /// Both players' HP and where they stand, and whether this console's
    /// own player has the Custom Screen open. The battle sim is
    /// both-sided (each console simulates both players under the
    /// wireless lockstep), so the two consoles read the same units.
    ///
    /// The lifecycle (round start, verdict, match end) and card uses are
    /// the standing traps' (see [`priming::Layout::lifecycle_traps`]).
    fn core_poller(&self, player: usize) -> Box<dyn sango_match::telemetry::CorePoller<Nds>> {
        use sango_match::telemetry::{CoreObs, EventSink, UnitObs};

        #[derive(Clone)]
        struct Poller {
            layout: &'static priming::Layout,
            /// Which console this poller reads: 0 is the host's.
            player: usize,
        }

        impl sango_match::telemetry::CorePoller<Nds> for Poller {
            fn poll(&mut self, nds: &mut Nds, _events: &EventSink, _round: u32) -> Option<CoreObs> {
                // This console's own cart's layout: the pair may be Red
                // Joker and Black Ace.
                let own = priming::layout_of(nds);
                let layout = own.unwrap_or(self.layout);
                let ram = &layout.ram;
                // Only while a round is running: battle state 1 under the
                // battle scene. Before the round's init the player objects
                // are whatever the last battle left.
                if nds.read32(ram.scene) != layout.scenes.battle || nds.read8(ram.battle) != BATTLE_ROUND {
                    return None;
                }
                // The two player objects. Their slot order in the table
                // changes between rounds, so each is placed by its own
                // side byte. The host's side is the local side as console
                // 0 reads it; the client console reads the other one.
                let local_side = nds.read8(ram.battle + battle::LOCAL_SIDE) & 1;
                let host_side = if self.player == 0 { local_side } else { local_side ^ 1 };
                let mut units = [None, None];
                for slot in 0..2 {
                    let obj = nds.read32(ram.players + 4 * slot);
                    if !(0x0200_0000..0x0240_0000).contains(&obj) {
                        return None;
                    }
                    let side = nds.read8(obj + player_obj::SIDE) & 1;
                    let seat = if side == host_side { 0 } else { 1 };
                    units[seat] = Some(UnitObs {
                        hp: nds.read16(obj + player_obj::HP),
                        max_hp: nds.read16(obj + player_obj::HP + 2),
                        hp_bug: {
                            let record = nds.read32(obj + player_obj::HIT_RECORD);
                            if (0x0200_0000..0x0240_0000).contains(&record) {
                                nds.read16(record + player_obj::HIT_RECORD_HP_BUG).min(4) as u8
                            } else {
                                0
                            }
                        },
                        hp_bug_counter: nds.read8(obj + player_obj::HP_BUG_COUNTER),
                        // Star Force players move sideways only: the lane
                        // byte is reported as x (1-based), y fixed at 1.
                        // Approximate until the lane encoding is pinned.
                        tile: (nds.read8(obj + player_obj::LANE).wrapping_add(1), 1),
                    });
                }
                let [Some(p0), Some(p1)] = units else {
                    return None;
                };
                Some(CoreObs {
                    units: [p0, p1],
                    custom_self: nds.read8(ram.battle + battle::CUSTOM) == CUSTOM_OPEN,
                    custom_done_self: nds.read8(ram.battle + battle::CUSTOM) == CUSTOM_OPEN
                        && crate::spectator::custom_ok_pressed(nds),
                    // The Noise and the Custom Gauge only from a cart
                    // whose layout is known.
                    gauge_self: own.map(|own| nds.read32(own.ram.noise_object + 8).min(u16::MAX as u32) as u16),
                    custom_ready: own.is_some_and(|own| nds.read32(own.ram.custom_gauge) >= CUSTOM_GAUGE_FULL),
                    turn: nds.read8(ram.turn),
                })
            }
        }

        Box::new(Poller {
            layout: self.layout,
            player,
        })
    }
}

/// The Custom Gauge's value once it is full: the Custom Screen may be
/// opened (`RAMOffsets::custom_gauge`).
const CUSTOM_GAUGE_FULL: u32 = 0x4000;

/// Battle state byte: a round running (Custom Screen or fighting).
const BATTLE_ROUND: u8 = 1;
/// `battle::CUSTOM` while this console's own Custom Screen is open.
const CUSTOM_OPEN: u8 = 2;

/// Fields of the battle state object (`RAMOffsets::battle`, ov8).
mod battle {
    /// This console's own side index (the host's console reads 1, the
    /// client's 0 on this route).
    pub const LOCAL_SIDE: u32 = 0x0a;
    /// 2 while this console's own Custom Screen is open, 1 while fighting.
    pub const CUSTOM: u32 = 0x07;
    /// Round outcome, this console's view: 1 won, 2 lost, 3 neither.
    pub const ROUND_OUTCOME: u32 = 0x18;
    /// The record this console sends each battle frame: u16 pad, u32
    /// flags at +4, u32 RNG2 word at +8. Written at the end of the
    /// frame (`0x0212ca4c`), after the pads were fed.
    pub const OUT_RECORD: u32 = 0x298;
    /// The two consoles' input slots, 12 bytes each, the same layout,
    /// indexed by wireless aid (the host's is slot 0), which is NOT the
    /// battle side: the host may play either side. Filled from the comm
    /// layer at the frame's start;
    /// their pads are fed to the players at its end.
    pub const SLOTS: u32 = 0x2a4;
    pub const SLOT_SIZE: u32 = 12;
}

/// Fields of a player object (pointed to from `RAMOffsets::players`).
mod player_obj {
    /// Which side this player is (0 or 1); matches `battle::LOCAL_SIDE`.
    pub const SIDE: u32 = 0x28;
    /// The lane the player stands in.
    pub const LANE: u32 = 0x54;
    /// HP, then max HP at +2.
    pub const HP: u32 = 0xf4;
    /// The HP Bug drain's step counter (u8; RE notes
    /// docs/hp_bug_noise_jitter.md).
    pub const HP_BUG_COUNTER: u32 = 0x100;
    /// A pointer to the player's hit record, whose u16 at +0x58 is the
    /// HP Bug level (0-4).
    pub const HIT_RECORD: u32 = 0x10c;
    pub const HIT_RECORD_HP_BUG: u32 = 0x58;
    /// The card being used: a pointer to its attack request.
    pub const CARD_ATTACK: u32 = 0x134;
}

/// Fields of a card's attack request (0x2c bytes, copied from the hand
/// when the card is taken).
mod attack_request {
    /// The card ID, as the ROM's card table numbers it.
    pub const CARD_ID: u32 = 0x08;
}

pub mod priming {
    use sango_backend_melonds::{Link, Nds};
    use sango_match::{HostInput, Link as _};

    /// One build's addresses. Everything about the walk is shared; only
    /// these move between builds.
    pub struct Layout {
        tag: &'static str,
        pub(super) code: CodeOffsets,
        pub(super) ram: RAMOffsets,
        pub(super) scenes: Scenes,
    }

    /// Scene handlers (`RAMOffsets::scene`'s values, Thumb) the walk and
    /// the poller key on.
    pub(super) struct Scenes {
        logo: u32,
        title: u32,
        pub(super) battle: u32,
    }

    /// A redirect site: where the game decides, the four code bytes that
    /// say the right overlay is resident there, and where to jump.
    #[derive(Clone, Copy)]
    pub(super) struct Gate {
        site: u32,
        guard: u32,
        target: u32,
    }

    impl Gate {
        /// Whether the code at the site is this gate's. Read byte-wise:
        /// most sites are only two-byte aligned (Thumb).
        fn resident(&self, nds: &mut Nds) -> bool {
            (0..4).fold(0u32, |v, i| v | (nds.read8(self.site + i) as u32) << (8 * i)) == self.guard
        }
    }

    /// Sites in the ARM9's code. All Thumb.
    pub(super) struct CodeOffsets {
        /// The intro movie's skip predicate, into its `return 1`.
        movie_skip: Gate,
        /// The title's START test, into the START-taken branch.
        title_start: Gate,
        /// The file select's A|START test (r5 = title object), into its
        /// confirm; the row is written first.
        file_select: Gate,
        /// The NEW GAME / CONTINUE test, into its confirm. The confirm
        /// indexes its table with r4, the cursor loaded before the test,
        /// so the register is set as well as the cursor.
        continue_: Gate,
        /// The field subscreen's widget hit-test call (r5 = subscreen),
        /// into the dispatch of a hit, with the Menu widget's code in r1.
        field_menu_button: Gate,
        /// The field menu's A test (r4 = menu), into the A branch, with
        /// the cursor on NETWORK.
        field_menu_network: Gate,
        /// The comm module's screens, each at its `beq` after the A test
        /// (so the event-bit index the confirm uses is already in r1),
        /// into the confirm; the cursor halfword is at obj + 0x84.
        net_top: Gate,
        ds_wireless: Gate,
        host_client: Gate,
        client_list: Gate,
        modes: Gate,

        /// The main loop's game frame, just after the pad refresh call.
        pad_refresh_ret: u32,
        /// The generic state runner, just after it calls a state: where
        /// the printer's delay is cleared while it is typing.
        runner_after_call: u32,
        /// The printer's typing state function (Thumb), as
        /// `RAMOffsets::printer_state` holds it.
        printer_typing: u32,

        /// Battle round init, just after `state = 1` (r5 = battle).
        round_start: u32,
        /// Round decided, where every outcome path joins (r4 = battle).
        round_outcome: u32,
        /// The match decided: just after either of the two `state = 3`
        /// stores, the post-match prompts about to open. Each with the
        /// register holding the battle object there. The first is the
        /// results path a decided set takes (a KO); the second is the
        /// early one a draw (the judge at the turn limit with equal HP)
        /// and the comm battle's own skip take.
        match_end: [(u32, u32); 2],
        /// A battle card was just taken from a hand: in Mega Man's action
        /// handler, the `beq` after the take-card call (`0x02136aac` on RJ
        /// US) returned nonzero. The trap sits on the next instruction
        /// (`site + 2`), with r4 = the player object, whose `cardAttack`
        /// now holds the card (see [`Layout::card_use_trap`]).
        card_use: Gate,
        /// The battle frame's end (`r0` = battle): the two slots' pads
        /// are fed to the players here, then this console's record is
        /// stored. The direct feed's site ([`feed`]).
        pad_feed: Gate,
        /// The battle step just after it copied both slots from the comm
        /// layer and before RNG1 is reseeded from them (r4 = battle): where
        /// the feed writes whole records. `None` on a build not ported yet,
        /// which keeps the pads-only feed (every build but RJ US before
        /// sim version 9).
        slot_fill: Option<Gate>,
        /// The outer loop's test of the wireless receive step's result
        /// (`cmp r0, #0`): a game frame runs only when it is nonzero. The
        /// feed opens it while fighting. `None` as above.
        frame_gate: Option<u32>,
        /// The frame pacing check (r0 = the scene object): whether a game
        /// frame is due on this vblank. The alignment makes a trailing
        /// console due a vblank early here. `None` as above.
        frame_pace: Option<u32>,
        /// The battle's link check result test (`cmp r0, #0`, then `beq`
        /// to the pass path): the check (`0x02024f4c`) fails at once when
        /// DataSharing hands a set without one console (connected count
        /// 1), which the open frame gate exposes, and the battle goes to
        /// state 5 (link lost). The feed passes it while fighting. `None`
        /// as above.
        link_check: Option<Gate>,
        /// Battle state 0's handler in the battle's state machine
        /// (`RAMOffsets::machine`), as the machine stores it (Thumb). Its
        /// step 2 (machine + 0x148) opens a round's first Custom Screen.
        /// `None` as above.
        round_open: Option<u32>,
        /// The Wi-Fi battle's Custom Screen timer: the three
        /// `bl <is Wi-Fi>` calls in its start (sets 120 s), its count and
        /// draw (every Custom Screen update) and its time-up test (which
        /// presses OK at 0). Each is skipped with r0 = 1, so the timer runs
        /// in this local wireless battle as it does over Wi-Fi. The rest of
        /// the game's Wi-Fi checks stay as they are. RE notes
        /// `docs/wifi_timer.md`.
        wifi_timer: [Gate; 3],
    }

    /// The game's own variables in main RAM.
    pub(super) struct RAMOffsets {
        /// Scene handler, the engine's top-level state.
        pub(super) scene: u32,
        /// Newly-pressed pad halfword.
        pressed: u32,
        /// Message printer flag byte: 0x20 waiting for a confirm, 0x04 a
        /// choice open.
        printer_flags: u32,
        /// The printer's state runner: its current state function, and
        /// its delay.
        printer_state: u32,
        printer_delay: u32,
        /// The logo and title runners' delays.
        logo_delay: u32,
        title_delay: u32,
        /// Both screens' fade durations.
        fade_durations: [u32; 2],
        /// The two RNG streams (xorshift128, four words each).
        rngs: [u32; 2],
        /// Comm manager link state (0x0b connected) and protocol step.
        link_state: u32,
        link_step: u32,
        /// Battle state object (ov8): byte 0 the battle state.
        pub(super) battle: u32,
        /// Player object table: two pointers.
        pub(super) players: u32,
        /// The battle's state machine (`players - 0xc`): + 0 the state
        /// handler, + 0xa a frame delay it waits out before running it,
        /// + 0x148 the handler's step.
        machine: u32,
        /// The battle's turn (u8, Custom Screen object +0x1e): up by one
        /// each time the Custom Screen opens (RE notes
        /// docs/turn_banner.md).
        pub(super) turn: u32,
        /// The direct feed's staging ([`feed`]): one of the comm layer's
        /// per-console records the game never uses (it has eight, a
        /// Wave Battle uses the first two).
        pub(super) feed_stage: u32,
        /// This console's wireless aid (0 the host), the comm layer's
        /// first byte: the slot its record goes in.
        comm_aid: u32,
        /// The two battle sides' pad objects (ov8), fed from the slots
        /// at each battle frame's end (`0x020086b8`, RE notes
        /// docs/battle_input.md): held / pressed / released, and three
        /// key-repeat sets of 15 bytes from +0x1c (13 per-key counters,
        /// then a free-running phase byte at +0xd).
        pads: [u32; 2],
        /// The comm screen object, for the stall log only. It is heap
        /// allocated but sits at the same address on every run seen.
        comm_object: u32,
        /// The Custom Gauge, a u32 (ov8 data, battle object + 0x584c US /
        /// + 0x5644 JP) that counts up to 0x4000, when the Custom Screen
        /// may be opened (its test, RJ US `0x021456f0`, called from the
        /// L/R check `0x0212cbc0`; RE notes docs/wireless_netcode.md).
        pub(super) custom_gauge: u32,
        /// The Noise object: + 8 this console's own player's Noise, in
        /// tenths of a percent (3317 is 331.7%; RE notes
        /// docs/noise_decay.md).
        pub(super) noise_object: u32,
    }

    /// US Red Joker (`CRRE`), where all of this was found.
    #[rustfmt::skip]
    pub static US_RJ: Layout = Layout {
        tag: "sf3 rj us",
        code: CodeOffsets {
            movie_skip:         Gate { site: 0x0212_cc14, guard: 0x8841_4807, target: 0x0212_cc1e },
            title_start:        Gate { site: 0x0212_d71e, guard: 0x8841_4815, target: 0x0212_d728 },
            file_select:        Gate { site: 0x0212_d862, guard: 0xd007_4201, target: 0x0212_d866 },
            continue_:          Gate { site: 0x0212_dbd4, guard: 0xd00a_4201, target: 0x0212_dbd8 },
            field_menu_button:  Gate { site: 0x0216_69a0, guard: 0xfd9c_f6c7, target: 0x0216_69b6 },
            field_menu_network: Gate { site: 0x0216_6d3e, guard: 0x2001_8a61, target: 0x0216_6d46 },
            net_top:            Gate { site: 0x0216_77a8, guard: 0x1c28_d00a, target: 0x0216_77aa },
            ds_wireless:        Gate { site: 0x0216_8144, guard: 0x1c20_d00a, target: 0x0216_8146 },
            host_client:        Gate { site: 0x0216_8e0c, guard: 0x1c28_d00a, target: 0x0216_8e0e },
            client_list:        Gate { site: 0x0216_9f2a, guard: 0x1c28_d00b, target: 0x0216_9f2c },
            modes:              Gate { site: 0x0216_adb4, guard: 0x4879_d010, target: 0x0216_adb6 },
            pad_refresh_ret:    0x0201_37de,
            runner_after_call:  0x0201_083a,
            printer_typing:     0x0200_e19d,
            round_start:        0x0212_d27a,
            round_outcome:      0x0212_d58c,
            match_end:          [(0x0212_d9f8, 4), (0x0212_d750, 5)],
            card_use:           Gate { site: 0x0214_1b48, guard: 0x1c20_d00c, target: 0 },
            pad_feed:           Gate { site: 0x0212_ca4c, guard: 0x4d25_b538, target: 0 },
            slot_fill:          Some(Gate { site: 0x0212_c8d4, guard: 0x0089_21ab, target: 0 }),
            frame_gate:         Some(0x0200_0cd6),
            frame_pace:         Some(0x0201_3a48),
            link_check:         Some(Gate { site: 0x0203_17f8, guard: 0xd010_2800, target: 0 }),
            round_open:         Some(0x0214_0561),
            wifi_timer:         [Gate { site: 0x0213_7758, guard: 0xfe88_f008, target: 0x0213_775c }, Gate { site: 0x0213_7780, guard: 0xfe74_f008, target: 0x0213_7784 }, Gate { site: 0x0213_788c, guard: 0xfdee_f008, target: 0x0213_7890 }],
        },
        ram: RAMOffsets {
            scene:              0x020f_8ca0,
            pressed:            0x020e_8fa2,
            printer_flags:      0x0211_55f2,
            printer_state:      0x0211_5388,
            printer_delay:      0x0211_5392,
            logo_delay:         0x0212_cb96,
            title_delay:        0x0212_e89e,
            fade_durations:     [0x020f_63a0, 0x020f_63ac],
            rngs:               [0x0210_8bc4, 0x0210_8bd4],
            link_state:         0x0211_7b0c,
            link_step:          0x0211_7b21,
            battle:             0x0218_97ac,
            players:            0x0219_5ef4,
            machine:            0x0219_5ee8,
            turn:               0x0219_2a62,
            feed_stage:         0x0210_c6bc,
            comm_aid:           0x0210_c62c,
            pads:               [0x0218_f09c, 0x0218_f0e6],
            comm_object:        0x021a_f730,
            custom_gauge:       0x0218_eff8,
            noise_object:       0x0219_a2a8,
        },
        scenes: Scenes {
            logo:               0x0201_3db5,
            title:              0x0201_3f05,
            battle:             0x0201_4799,
        },
    };

    /// US Black Ace (`CRBE`): RJ US's code throughout, mostly 0x20
    /// bytes lower (the main image's shift; ARM7 identical). Ported by
    /// matching each RJ US site's surrounding code (relocations masked)
    /// and each variable's literal-pool references, from the RE notes'
    /// extracts of the two carts.
    #[rustfmt::skip]
    pub static US_BA: Layout = Layout {
        tag: "sf3 ba us",
        code: CodeOffsets {
            movie_skip:         Gate { site: 0x0212_cbf4, guard: 0x8841_4807, target: 0x0212_cbfe },
            title_start:        Gate { site: 0x0212_d6fe, guard: 0x8841_4815, target: 0x0212_d708 },
            file_select:        Gate { site: 0x0212_d842, guard: 0xd007_4201, target: 0x0212_d846 },
            continue_:          Gate { site: 0x0212_dbb4, guard: 0xd00a_4201, target: 0x0212_dbb8 },
            field_menu_button:  Gate { site: 0x0216_6980, guard: 0xfda0_f6c7, target: 0x0216_6996 },
            field_menu_network: Gate { site: 0x0216_6d1e, guard: 0x2001_8a61, target: 0x0216_6d26 },
            net_top:            Gate { site: 0x0216_7788, guard: 0x1c28_d00a, target: 0x0216_778a },
            ds_wireless:        Gate { site: 0x0216_8124, guard: 0x1c20_d00a, target: 0x0216_8126 },
            host_client:        Gate { site: 0x0216_8dec, guard: 0x1c28_d00a, target: 0x0216_8dee },
            client_list:        Gate { site: 0x0216_9f0a, guard: 0x1c28_d00b, target: 0x0216_9f0c },
            modes:              Gate { site: 0x0216_ad94, guard: 0x4879_d010, target: 0x0216_ad96 },
            pad_refresh_ret:    0x0201_37de,
            runner_after_call:  0x0201_083a,
            printer_typing:     0x0200_e19d,
            round_start:        0x0212_d25a,
            round_outcome:      0x0212_d56c,
            match_end:          [(0x0212_d9d8, 4), (0x0212_d730, 5)],
            card_use:           Gate { site: 0x0214_1b24, guard: 0x1c20_d00c, target: 0 },
            pad_feed:           Gate { site: 0x0212_ca2c, guard: 0x4d25_b538, target: 0 },
            slot_fill:          Some(Gate { site: 0x0212_c8b4, guard: 0x0089_21ab, target: 0 }),
            frame_gate:         Some(0x0200_0cd6),
            frame_pace:         Some(0x0201_3a48),
            link_check:         Some(Gate { site: 0x0203_17e0, guard: 0xd010_2800, target: 0 }),
            round_open:         Some(0x0214_053d),
            wifi_timer:         [Gate { site: 0x0213_7734, guard: 0xfe88_f008, target: 0x0213_7738 }, Gate { site: 0x0213_775c, guard: 0xfe74_f008, target: 0x0213_7760 }, Gate { site: 0x0213_7868, guard: 0xfdee_f008, target: 0x0213_786c }],
        },
        ram: RAMOffsets {
            scene:              0x020f_8c80,
            pressed:            0x020e_8f82,
            printer_flags:      0x0211_55d2,
            printer_state:      0x0211_5368,
            printer_delay:      0x0211_5372,
            logo_delay:         0x0212_cb76,
            title_delay:        0x0212_e87e,
            fade_durations:     [0x020f_6380, 0x020f_638c],
            rngs:               [0x0210_8ba4, 0x0210_8bb4],
            link_state:         0x0211_7aec,
            link_step:          0x0211_7b01,
            battle:             0x0218_978c,
            players:            0x0219_5ed4,
            machine:            0x0219_5ec8,
            turn:               0x0219_2a42,
            feed_stage:         0x0210_c69c,
            comm_aid:           0x0210_c60c,
            pads:               [0x0218_f07c, 0x0218_f0c6],
            comm_object:        0x021a_f710,
            custom_gauge:       0x0218_efd8,
            noise_object:       0x0219_a288,
        },
        scenes: Scenes {
            logo:               0x0201_3db5,
            title:              0x0201_3f05,
            battle:             0x0201_4799,
        },
    };

    /// JP Red Joker (`CRRJ`, rev 1): RJ US's code, moved (main image
    /// +0x10 around the pad refresh, overlays mostly 0x6100 lower, the
    /// field and comm module 0x8140 lower); ported like US_BA. The title
    /// overlay's file select and NEW GAME / CONTINUE are the same code
    /// with a differently laid out pool, matched by hand. The message
    /// printer is 0x80 bytes shorter (its flags at +0x1f2, not +0x272),
    /// checked on the live save prompt.
    #[rustfmt::skip]
    pub static JP_RJ: Layout = Layout {
        tag: "sf3 rj jp",
        code: CodeOffsets {
            movie_skip:         Gate { site: 0x0212_6b14, guard: 0x8841_4807, target: 0x0212_6b1e },
            title_start:        Gate { site: 0x0212_761a, guard: 0x8841_4815, target: 0x0212_7624 },
            file_select:        Gate { site: 0x0212_775e, guard: 0xd007_4201, target: 0x0212_7762 },
            continue_:          Gate { site: 0x0212_7ad4, guard: 0xd00a_4201, target: 0x0212_7ad8 },
            field_menu_button:  Gate { site: 0x0215_e860, guard: 0xfe2c_f6cf, target: 0x0215_e876 },
            field_menu_network: Gate { site: 0x0215_ebfe, guard: 0x2001_8a61, target: 0x0215_ec06 },
            net_top:            Gate { site: 0x0215_f668, guard: 0x1c28_d00a, target: 0x0215_f66a },
            ds_wireless:        Gate { site: 0x0216_0004, guard: 0x1c20_d00a, target: 0x0216_0006 },
            host_client:        Gate { site: 0x0216_0c98, guard: 0x1c28_d00a, target: 0x0216_0c9a },
            client_list:        Gate { site: 0x0216_1db6, guard: 0x1c28_d00b, target: 0x0216_1db8 },
            modes:              Gate { site: 0x0216_2c0c, guard: 0x4879_d010, target: 0x0216_2c0e },
            pad_refresh_ret:    0x0201_37ee,
            runner_after_call:  0x0201_084a,
            printer_typing:     0x0200_e195,
            round_start:        0x0212_717a,
            round_outcome:      0x0212_748c,
            slot_fill:          Some(Gate { site: 0x0212_67d4, guard: 0x0089_21ab, target: 0 }),
            frame_gate:         Some(0x0200_0cd6),
            frame_pace:         Some(0x0201_3a58),
            link_check:         Some(Gate { site: 0x0203_17b4, guard: 0xd010_2800, target: 0 }),
            round_open:         Some(0x0213_a351),
            wifi_timer:         [Gate { site: 0x0213_157c, guard: 0xfe70_f008, target: 0x0213_1580 }, Gate { site: 0x0213_15a4, guard: 0xfe5c_f008, target: 0x0213_15a8 }, Gate { site: 0x0213_16b0, guard: 0xfdd6_f008, target: 0x0213_16b4 }],
            match_end:          [(0x0212_78f8, 4), (0x0212_7650, 5)],
            card_use:           Gate { site: 0x0213_b938, guard: 0x1c20_d00c, target: 0 },
            pad_feed:           Gate { site: 0x0212_694c, guard: 0x4d25_b538, target: 0 },
        },
        ram: RAMOffsets {
            scene:              0x020f_2c60,
            pressed:            0x020e_2fe2,
            printer_flags:      0x0210_f4ae,
            printer_state:      0x0210_f2c4,
            printer_delay:      0x0210_f2ce,
            logo_delay:         0x0212_6816,
            title_delay:        0x0212_85fe,
            fade_durations:     [0x020f_03e0, 0x020f_03ec],
            rngs:               [0x0210_2b84, 0x0210_2b94],
            link_state:         0x0211_19c4,
            link_step:          0x0211_19d9,
            battle:             0x0218_32cc,
            players:            0x0218_f7e4,
            machine:            0x0218_f7d8,
            turn:               0x0218_c37a,
            feed_stage:         0x0210_667c,
            comm_aid:           0x0210_65ec,
            pads:               [0x0218_89b4, 0x0218_89fe],
            comm_object:        0x021a_8f30,
            custom_gauge:       0x0218_8910,
            noise_object:       0x0219_3b98,
        },
        scenes: Scenes {
            logo:               0x0201_3dc5,
            title:              0x0201_3f15,
            battle:             0x0201_47a9,
        },
    };

    /// JP Black Ace (`CRBJ`, rev 1): JP Red Joker's code, mostly 0x20
    /// bytes lower, with the same shorter printer.
    #[rustfmt::skip]
    pub static JP_BA: Layout = Layout {
        tag: "sf3 ba jp",
        code: CodeOffsets {
            movie_skip:         Gate { site: 0x0212_6af4, guard: 0x8841_4807, target: 0x0212_6afe },
            title_start:        Gate { site: 0x0212_75fa, guard: 0x8841_4815, target: 0x0212_7604 },
            file_select:        Gate { site: 0x0212_773e, guard: 0xd007_4201, target: 0x0212_7742 },
            continue_:          Gate { site: 0x0212_7ab4, guard: 0xd00a_4201, target: 0x0212_7ab8 },
            field_menu_button:  Gate { site: 0x0215_e840, guard: 0xfe30_f6cf, target: 0x0215_e856 },
            field_menu_network: Gate { site: 0x0215_ebde, guard: 0x2001_8a61, target: 0x0215_ebe6 },
            net_top:            Gate { site: 0x0215_f648, guard: 0x1c28_d00a, target: 0x0215_f64a },
            ds_wireless:        Gate { site: 0x0215_ffe4, guard: 0x1c20_d00a, target: 0x0215_ffe6 },
            host_client:        Gate { site: 0x0216_0c78, guard: 0x1c28_d00a, target: 0x0216_0c7a },
            client_list:        Gate { site: 0x0216_1d96, guard: 0x1c28_d00b, target: 0x0216_1d98 },
            modes:              Gate { site: 0x0216_2bec, guard: 0x4879_d010, target: 0x0216_2bee },
            pad_refresh_ret:    0x0201_37ee,
            runner_after_call:  0x0201_084a,
            printer_typing:     0x0200_e195,
            slot_fill:          Some(Gate { site: 0x0212_67b4, guard: 0x0089_21ab, target: 0 }),
            frame_gate:         Some(0x0200_0cd6),
            frame_pace:         Some(0x0201_3a58),
            link_check:         Some(Gate { site: 0x0203_179c, guard: 0xd010_2800, target: 0 }),
            round_open:         Some(0x0213_a32d),
            wifi_timer:         [Gate { site: 0x0213_1558, guard: 0xfe70_f008, target: 0x0213_155c }, Gate { site: 0x0213_1580, guard: 0xfe5c_f008, target: 0x0213_1584 }, Gate { site: 0x0213_168c, guard: 0xfdd6_f008, target: 0x0213_1690 }],
            round_start:        0x0212_715a,
            round_outcome:      0x0212_746c,
            match_end:          [(0x0212_78d8, 4), (0x0212_7630, 5)],
            card_use:           Gate { site: 0x0213_b914, guard: 0x1c20_d00c, target: 0 },
            pad_feed:           Gate { site: 0x0212_692c, guard: 0x4d25_b538, target: 0 },
        },
        ram: RAMOffsets {
            scene:              0x020f_2c40,
            pressed:            0x020e_2fc2,
            printer_flags:      0x0210_f48e,
            printer_state:      0x0210_f2a4,
            printer_delay:      0x0210_f2ae,
            logo_delay:         0x0212_67f6,
            title_delay:        0x0212_85de,
            fade_durations:     [0x020f_03c0, 0x020f_03cc],
            rngs:               [0x0210_2b64, 0x0210_2b74],
            link_state:         0x0211_19a4,
            link_step:          0x0211_19b9,
            battle:             0x0218_328c,
            players:            0x0218_f7a4,
            machine:            0x0218_f798,
            turn:               0x0218_c33a,
            feed_stage:         0x0210_665c,
            comm_aid:           0x0210_65cc,
            pads:               [0x0218_8974, 0x0218_89be],
            comm_object:        0x021a_8ef0,
            custom_gauge:       0x0218_88d0,
            noise_object:       0x0219_3b58,
        },
        scenes: Scenes {
            logo:               0x0201_3dc5,
            title:              0x0201_3f15,
            battle:             0x0201_47a9,
        },
    };

    /// The cart's game code, in the header the boot copies to main RAM.
    const HEADER_GAME_CODE: u32 = 0x027f_fe0c;

    /// The layout of the cart a console runs, by its game code. A Wave
    /// Battle pairs either version of a region, so the two consoles of
    /// a pair may need different ones.
    pub fn layout_of(nds: &mut Nds) -> Option<&'static Layout> {
        match &nds.read32(HEADER_GAME_CODE).to_le_bytes() {
            b"CRRE" => Some(&US_RJ),
            b"CRBE" => Some(&US_BA),
            b"CRRJ" => Some(&JP_RJ),
            b"CRBJ" => Some(&JP_BA),
            _ => None,
        }
    }

    /// Printer flags: waiting for a confirm, or a choice open.
    const PRINTER_WANTS_CONFIRM: u8 = 0x24;
    /// A in the pressed word.
    const CONFIRM: u16 = 0x0001;

    /// File select row: 0 is DATA01. (Which file a cart plays is not read
    /// out of the save yet.)
    const FILE_ROW: u8 = 0;
    const FILE_ROW_FIELD: u32 = 0x1a;
    /// CONTINUE: cursor 1, in the object and in r4.
    const CONTINUE_FIELD: u32 = 0x1b;
    const CONTINUE_ROW: u32 = 1;
    /// The field subscreen's Menu widget hit code.
    const MENU_BUTTON_CODE: u32 = 0x14;
    /// The field menu's cursor word, and NETWORK's item.
    const MENU_CURSOR_FIELD: u32 = 0xfc;
    const MENU_NETWORK: u32 = 0x1f;
    /// The comm screen object's fields: screen, step, cursor, hosts found.
    const COMM_SCREEN: u32 = 0x94;
    const COMM_STEP: u32 = 0xd8;
    const COMM_CURSOR: u32 = 0x84;
    const COMM_HOSTS: u32 = 0xb7;
    /// The client's list: host row 0, retried after this many polls of
    /// its screen if the host has not been joined by then.
    const RETRY_COOLDOWN: u32 = 300;
    /// What the comm manager's link state reads once associated.
    const LINK_CONNECTED: u8 = 0x0b;
    /// The battle object as the lifecycle sites hold it.
    const BATTLE_REG_ROUND_START: u32 = 5;
    const BATTLE_REG: u32 = 4;
    /// The player object at the card-use site.
    const CARD_USE_PLAYER_REG: u32 = 4;
    /// The ARM7 backup server's wait-for-ready, and the cap on its
    /// pre-poll delay (one tick, not zero, as for EXE OSS).
    const ARM7_FLASH_WAIT: u32 = 0x0380_272c;
    /// The wireless V-sync's VCOUNT stores (ARM): the host's (`strhlt r1,
    /// [r2]`) and the client's catch-up (`strh r2, [r1]`), see
    /// `Layout::steady_frame_traps7`.
    const VSYNC_STORES7: [(u32, u32); 2] = [(0x027e_5fb8, 0xb1c2_10b0), (0x027e_5e18, 0xe1c1_20b0)];
    const FLASH_DELAY_CAP: u32 = 1;
    /// The game's pad word as the main loop builds it from the keys
    /// (`0x02008678`): the ten buttons and X/Y, in Tango's bit order.
    const GAME_PAD_MASK: u32 = 0x0fff;
    /// `battle::CUSTOM` while fighting (the Custom Screen closed).
    const FIGHTING: u8 = 1;
    /// The battle state of a round's opening (ov8 `0x0212cdb0`): who
    /// goes first, decided over the slots (RE notes docs/battle_input.md).
    const BATTLE_OPENING: u8 = 0;
    /// Frames into a round before the feed runs it free of DataSharing,
    /// so both consoles' records are staged before the first one.
    const FIGHTING_AFTER: u32 = 8;
    /// The most ticks one console is held back to align the pair; a
    /// larger gap is left alone (it isn't a fighting pair's).
    const ALIGN_MAX: i64 = 8;
    /// Ticks in a row a lag must be seen before the alignment acts on it.
    const ALIGN_STABLE: u32 = 2;
    /// The scene object's vblanks since its last game frame
    /// (`RAMOffsets::scene` + 0x12), which the frame pacing compares with
    /// the frame interval at + 0x11.
    const FRAME_VBLANKS: u32 = 0x12;
    /// The frame interval those are compared with (+ 0x11; 2 in battle).
    const FRAME_INTERVAL: u32 = 0x11;

    /// How long the walk may take, power-on to round start on both. The
    /// measured walk takes 950 to 1100 frames, most of the spread being
    /// where the client's scan lines up with the host's beacon.
    const BUDGET: u32 = 4800;

    /// One console's two RNG streams off the match seed: four words per
    /// stream, distinct between the consoles and the streams. A
    /// xorshift128 state may not be all zero.
    fn console_rng_seeds(rng_seed: &[u8; 16], console: usize) -> [[u32; 4]; 2] {
        std::array::from_fn(|stream| {
            let mut words: [u32; 4] = std::array::from_fn(|i| {
                let lane = (console * 8 + stream * 4 + i) as u32;
                let at = (lane as usize * 4) % rng_seed.len();
                u32::from_le_bytes(rng_seed[at..at + 4].try_into().unwrap()) ^ 0x9e37_79b9u32.wrapping_mul(lane + 1)
            });
            if words == [0; 4] {
                words[0] = 1;
            }
            words
        })
    }

    pub type Trap = (u32, Box<dyn FnMut(&mut Nds)>);

    /// Extra traps a harness rides along in every set (`set_observer`).
    static OBSERVER: std::sync::Mutex<Option<fn() -> Vec<Trap>>> = std::sync::Mutex::new(None);

    /// Measurement only: traps that join every trap set installed from
    /// here on (walk, lifecycle, feed), since a set replaces whatever
    /// stood before. They must only read. A harness's step counters.
    pub fn set_observer(traps: Option<fn() -> Vec<Trap>>) {
        *OBSERVER.lock().unwrap() = traps;
    }

    /// One trap per address: a set keeps only the last handler given
    /// for an address, so handlers sharing one run in turn under it.
    pub(super) fn merge(mut traps: Vec<Trap>) -> Vec<Trap> {
        if let Some(observer) = *OBSERVER.lock().unwrap() {
            traps.extend(observer());
        }
        let mut sites: Vec<(u32, Vec<Box<dyn FnMut(&mut Nds)>>)> = Vec::new();
        for (site, handler) in traps {
            match sites.iter_mut().find(|(s, _)| *s == site) {
                Some((_, handlers)) => handlers.push(handler),
                None => sites.push((site, vec![handler])),
            }
        }
        sites
            .into_iter()
            .map(|(site, mut handlers)| {
                if handlers.len() == 1 {
                    return (site, handlers.pop().unwrap());
                }
                let all: Box<dyn FnMut(&mut Nds)> = Box::new(move |nds: &mut Nds| {
                    for handler in handlers.iter_mut() {
                        handler(nds);
                    }
                });
                (site, all)
            })
            .collect()
    }

    impl Layout {
        /// One console's walk. `row` is the WaveBattle menu row both
        /// consoles pick (mode * 2 + subtype).
        fn traps(&'static self, host: bool, row: u16, seeds: [[u32; 4]; 2]) -> Vec<Trap> {
            let code = &self.code;
            let ram = &self.ram;
            let scenes = &self.scenes;

            // A plain gate: when resident, write what the branch reads,
            // then jump.
            fn gate(g: Gate, mut before: impl FnMut(&mut Nds) + 'static) -> Trap {
                (
                    g.site,
                    Box::new(move |nds: &mut Nds| {
                        if g.resident(nds) {
                            before(nds);
                            nds.jump_here(g.target);
                        }
                    }),
                )
            }

            // A comm screen's gate: once per visit, on its own screen and
            // step only. `obj_reg` is the register holding the comm
            // screen object at the site.
            fn comm_gate(g: Gate, obj_reg: u32, screen: u8, step: u8, cursor: u16) -> Trap {
                let mut spent = false;
                (
                    g.site,
                    Box::new(move |nds: &mut Nds| {
                        if !g.resident(nds) {
                            return;
                        }
                        let obj = nds.reg(obj_reg);
                        let here = nds.read8(obj + COMM_SCREEN) == screen && nds.read8(obj + COMM_STEP) == step;
                        if !here {
                            spent = false;
                            return;
                        }
                        if std::mem::replace(&mut spent, true) {
                            return;
                        }
                        nds.write16(obj + COMM_CURSOR, cursor);
                        nds.jump_here(g.target);
                    }),
                )
            }

            let mut traps: Vec<Trap> = vec![
                // ----- boot -----
                gate(code.movie_skip, |_| {}),
                gate(code.title_start, |_| {}),
                gate(code.file_select, |nds| {
                    let obj = nds.reg(5);
                    nds.write8(obj + FILE_ROW_FIELD, FILE_ROW);
                }),
                gate(code.continue_, |nds| {
                    let obj = nds.reg(5);
                    nds.write8(obj + CONTINUE_FIELD, CONTINUE_ROW as u8);
                    nds.set_reg(4, CONTINUE_ROW);
                }),
                // ----- field -----
                // The Menu button. The field-entry code has just reseeded
                // both RNG streams from the frame counter, which a walk
                // reaches on the same frame every match; the match's own
                // seeds go in here, before anything comm-related draws.
                gate(code.field_menu_button, move |nds| {
                    for (stream, words) in ram.rngs.iter().zip(seeds) {
                        for (i, word) in words.into_iter().enumerate() {
                            nds.write32(stream + 4 * i as u32, word);
                        }
                    }
                    nds.set_reg(1, MENU_BUTTON_CODE);
                }),
                gate(code.field_menu_network, |nds| {
                    let obj = nds.reg(4);
                    nds.write32(obj + MENU_CURSOR_FIELD, MENU_NETWORK);
                }),
                // ----- the pad refresh: speed-ups and the confirm -----
                {
                    (
                        code.pad_refresh_ret,
                        Box::new(move |nds: &mut Nds| {
                            let scene = nds.read32(ram.scene);
                            if scene == scenes.logo {
                                nds.write16(ram.logo_delay, 0);
                            } else if scene == scenes.title {
                                nds.write16(ram.title_delay, 0);
                            }
                            if scene != scenes.battle {
                                for addr in ram.fade_durations {
                                    nds.write16(addr, 0);
                                }
                                if nds.read8(ram.printer_flags) & PRINTER_WANTS_CONFIRM != 0 {
                                    let pressed = nds.read16(ram.pressed);
                                    nds.write16(ram.pressed, pressed | CONFIRM);
                                }
                            }
                        }),
                    )
                },
                // ----- whole message boxes per frame -----
                (
                    code.runner_after_call,
                    Box::new(move |nds: &mut Nds| {
                        if nds.read32(ram.printer_state) == code.printer_typing {
                            nds.write16(ram.printer_delay, 0);
                        }
                    }),
                ),
                // ----- the comm module -----
                comm_gate(code.net_top, 5, 0, 1, 0),
                comm_gate(code.ds_wireless, 4, 1, 1, 0),
                comm_gate(code.host_client, 5, 2, 0, if host { 0 } else { 1 }),
                comm_gate(code.modes, 4, 5, 1, row),
            ];
            if !host {
                // The client's pick of the host, once its list holds it,
                // retried after a cooldown in case a scan's answer never
                // landed (the screen stays on the list then).
                let g = code.client_list;
                let mut cooldown = 0u32;
                traps.push((
                    g.site,
                    Box::new(move |nds: &mut Nds| {
                        if !g.resident(nds) {
                            return;
                        }
                        cooldown = cooldown.saturating_sub(1);
                        let obj = nds.reg(5);
                        let ready = nds.read8(obj + COMM_SCREEN) == 4
                            && nds.read8(obj + COMM_STEP) == 1
                            && nds.read8(obj + COMM_HOSTS) == 1;
                        if ready && cooldown == 0 {
                            cooldown = RETRY_COOLDOWN;
                            nds.write16(obj + COMM_CURSOR, 0);
                            nds.jump_here(g.target);
                        }
                    }),
                ));
            }
            traps
        }

        /// The standing lifecycle set: round start, round outcome, match
        /// end, card uses. These stay for the pair's life. Starts and
        /// outcomes are console 0's reports (console 0 is the host, player
        /// 0); the match end comes from both and the store dedups it; card
        /// uses come from both, each for its own player. `fired` is
        /// this console's latch the walk runs until.
        fn lifecycle_traps(
            &'static self,
            host: bool,
            events: &sango_match::telemetry::EventSink,
            fired: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ) -> Vec<Trap> {
            let ram = &self.ram;
            let scene_battle = self.scenes.battle;
            let start_sink = host.then(|| events.clone());
            let outcome_sink = host.then(|| events.clone());
            let mut traps: Vec<Trap> = vec![
                (
                    // Shares its address with title code, so it checks the
                    // battle object is the one being initialized.
                    self.code.round_start,
                    Box::new(move |nds: &mut Nds| {
                        if nds.reg(BATTLE_REG_ROUND_START) != ram.battle {
                            return;
                        }
                        if let Some(sink) = &start_sink {
                            sink.round_started();
                        }
                        fired.store(true, std::sync::atomic::Ordering::Relaxed);
                    }) as Box<dyn FnMut(&mut Nds)>,
                ),
                (
                    self.code.round_outcome,
                    Box::new(move |nds: &mut Nds| {
                        use sango_match::telemetry::Outcome;
                        let Some(sink) = &outcome_sink else { return };
                        if nds.reg(BATTLE_REG) != ram.battle || nds.read32(ram.scene) != scene_battle {
                            return;
                        }
                        // This console's (the host's, player 0's) view.
                        match nds.read8(ram.battle + super::battle::ROUND_OUTCOME) {
                            1 => sink.round_outcome(Outcome::P0Win),
                            2 => sink.round_outcome(Outcome::P1Win),
                            3 => sink.round_outcome(Outcome::Draw),
                            _ => {}
                        }
                    }),
                ),
            ];
            for (site, reg) in self.code.match_end {
                let end_sink = events.clone();
                traps.push((
                    site,
                    Box::new(move |nds: &mut Nds| {
                        if nds.reg(reg) == ram.battle && nds.read32(ram.scene) == scene_battle {
                            end_sink.match_ended();
                        }
                    }),
                ));
            }
            traps.push(self.card_use_trap(if host { 0 } else { 1 }, events.clone()));
            traps
        }

        /// The card-use trap for the console in `seat`: each battle card a
        /// player takes from the hand, reported for this console's OWN
        /// player only. The battle sim is both-sided, so both consoles take
        /// both players' cards on the same frame; each answering for its
        /// own player is what reports every use once. Everything that
        /// leaves the hand counts: White Cards, Galaxy Advance cards (as
        /// the GA card), cards that poof (the game sets routine 0x66 and
        /// keeps the ID), and a card that sets off a trap panel (its own
        /// ID; the trap's counter attack is not a use). Buster and charge
        /// shots never take a card. Reads only.
        fn card_use_trap(&'static self, seat: usize, sink: sango_match::telemetry::EventSink) -> Trap {
            let ram = &self.ram;
            let scene_battle = self.scenes.battle;
            let g = self.code.card_use;
            (
                g.site + 2,
                Box::new(move |nds: &mut Nds| {
                    // Overlay 8 shares the address with other overlays.
                    if !g.resident(nds) || nds.read32(ram.scene) != scene_battle {
                        return;
                    }
                    let player = nds.reg(CARD_USE_PLAYER_REG);
                    if player != nds.read32(ram.players) && player != nds.read32(ram.players + 4) {
                        return;
                    }
                    let side = nds.read8(player + super::player_obj::SIDE) & 1;
                    if side != nds.read8(ram.battle + super::battle::LOCAL_SIDE) & 1 {
                        return;
                    }
                    let request = nds.read32(player + super::player_obj::CARD_ATTACK);
                    if !(0x0200_0000..0x0240_0000).contains(&request) {
                        return;
                    }
                    sink.chip_used(seat, nds.read16(request + super::attack_request::CARD_ID));
                }),
            )
        }

        /// What the console in `seat` sees of the fight at the start of
        /// each battle frame, for checking the pair's two consoles against
        /// each other ([`sango_match::split::SplitCheck`]): both players'
        /// lane and HP, in absolute player order (player 1's, the host's,
        /// first), with the frame's feed stamp, which both consoles give
        /// the same frame. Rides the whole pair's slot fill (the battle
        /// step, before the players move), which the feed already traps:
        /// a trapped address starts its own compiled block under the JIT,
        /// so a new one could change the run. Reads only, and only while
        /// the sink wants views. Not merged; callers merge.
        fn step_view_trap(&'static self, seat: usize, sink: sango_match::telemetry::EventSink) -> Trap {
            let ram = &self.ram;
            let scene_battle = self.scenes.battle;
            let stage = ram.feed_stage;
            let fill = self.code.slot_fill.unwrap();
            (
                fill.site,
                Box::new(move |nds: &mut Nds| {
                    if !sink.wants_views()
                        || !fill.resident(nds)
                        || nds.reg(4) != ram.battle
                        || nds.read32(ram.scene) != scene_battle
                        || nds.read8(ram.battle) != super::BATTLE_ROUND
                    {
                        return;
                    }
                    let stamp = nds.read32(stage + feed::OWN);
                    if stamp & 0xffff == 0 {
                        return;
                    }
                    // The players by side, as the telemetry poller places
                    // them: the host's side is the local side as console 0
                    // reads it.
                    let local_side = nds.read8(ram.battle + super::battle::LOCAL_SIDE) & 1;
                    let host_side = if seat == 0 { local_side } else { local_side ^ 1 };
                    let mut v = [0u32; 2];
                    for slot in 0..2 {
                        let obj = nds.read32(ram.players + 4 * slot);
                        if !(0x0200_0000..0x0240_0000).contains(&obj) {
                            return;
                        }
                        let player = if nds.read8(obj + super::player_obj::SIDE) & 1 == host_side { 0 } else { 1 };
                        v[player] = (nds.read8(obj + super::player_obj::LANE) as u32) << 16
                            | nds.read16(obj + super::player_obj::HP) as u32;
                    }
                    sink.console_view(seat as u8, stamp, (v[0] as u64) << 32 | v[1] as u64);
                }),
            )
        }

        /// The Wi-Fi battle's Custom Screen timer in this local wireless
        /// battle: its three Wi-Fi tests skipped as passed (r0 = 1). Both
        /// consoles run it, so both count the same 120 s from the same
        /// opening and press OK at 0 alike. Not merged; callers merge.
        pub(super) fn wifi_timer_traps(&'static self) -> Vec<Trap> {
            self.code
                .wifi_timer
                .iter()
                .map(|&g| -> Trap {
                    (
                        g.site,
                        Box::new(move |nds: &mut Nds| {
                            // Overlay 8 shares the address with others.
                            if g.resident(nds) {
                                nds.set_reg(0, 1);
                                nds.jump_here(g.target);
                            }
                        }),
                    )
                })
                .collect()
        }

        /// The ARM7's trap: the backup server's flash wait, capped.
        fn traps7() -> Vec<Trap> {
            vec![(
                ARM7_FLASH_WAIT,
                Box::new(|nds: &mut Nds| {
                    let delay = nds.arm7_reg(0);
                    nds.arm7_set_reg(0, delay.min(FLASH_DELAY_CAP))
                }),
            )]
        }

        /// The ARM7's traps that keep a connected pair's DS frame at 263
        /// lines (sim version 10).
        ///
        /// The wireless library's V-sync on the host console (a VAlarm at
        /// line 0xcb, `0x027e5f8c`) writes VCOUNT with its current value
        /// every 61 frames, repeating a line, and the client's catch-up
        /// alarm (`0x027e5db4`) follows it, up to 7 lines a frame. So once
        /// connected, a DS frame is 263 + 1/61 lines while a tick is 263,
        /// and where each console's battle step falls in the tick slides
        /// all match long, crossing the tick boundary every 268 s, where
        /// the alignment would see the pair a vblank apart; and a client
        /// whose catch-up kicks in slips a whole frame. Both consoles run
        /// the same cycles per tick here, so there is nothing to follow:
        /// skipping both stores keeps each console on a fixed line at every
        /// tick's end, and nothing in the battle depends on them (RE notes
        /// `docs/wireless_netcode.md`). The code is at the same address on
        /// all four builds; each store is checked before it is skipped, at
        /// its address and the main RAM mirror.
        fn steady_frame_traps7() -> Vec<Trap> {
            VSYNC_STORES7
                .into_iter()
                .flat_map(|(at, code)| [(at, code), (at & !0x0040_0000, code)])
                .map(|(at, code)| {
                    let trap: Trap = (
                        at,
                        Box::new(move |nds: &mut Nds| {
                            let pc = nds.arm7_pc();
                            if !nds.arm7_thumb() && nds.arm7_read32(pc) == code {
                                nds.arm7_jump(pc + 4);
                            }
                        }),
                    );
                    trap
                })
                .collect()
        }

        /// Each console's layout, by the cart it runs; this one for a
        /// cart none is known for.
        pub(super) fn pair(&'static self, link: &mut Link) -> [&'static Layout; 2] {
            [0, 1].map(|seat| layout_of(link.console(seat)).unwrap_or(self))
        }

        /// Run both consoles from power-on to the first round's start.
        pub fn walk(
            &'static self,
            link: &mut Link,
            match_type: (u8, u8),
            rng_seed: [u8; 16],
            events: &sango_match::telemetry::EventSink,
            cancel: Option<&std::sync::atomic::AtomicBool>,
            direct_input: bool,
            wifi_timer: bool,
            whole_all: bool,
            aligned: bool,
            pad_reset: bool,
            opening_whole: bool,
            set_lockstep: bool,
        ) -> Result<(), sango_match::Error> {
            // Each console walks its own cart's addresses: the pair may
            // be Red Joker and Black Ace.
            let lays = self.pair(link);
            // The direct feed's and the timer's traps ride along in every
            // set the walk installs, since a set replaces whatever stood
            // before.
            let feed = |seat: usize, traps: Vec<Trap>| {
                let mut traps = traps;
                if direct_input {
                    let whole = Layout::whole_pair(lays, whole_all);
                    traps.extend(lays[seat].feed_traps(whole, pad_reset, opening_whole, set_lockstep));
                    // The consoles' views of the fight, for checking the
                    // pair's two consoles against each other: on the
                    // whole pair's slot fill, a site already trapped, so
                    // the check adds no trap address.
                    if whole {
                        traps.push(lays[seat].step_view_trap(seat, events.clone()));
                    }
                }
                if wifi_timer {
                    traps.extend(lays[seat].wifi_timer_traps());
                }
                merge(traps)
            };
            let row = (match_type.0 as u16) * 2 + match_type.1 as u16;
            let fired = [
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            ];
            for seat in 0..2 {
                let host = seat == 0;
                let mut traps = lays[seat].traps(host, row, console_rng_seeds(&rng_seed, seat));
                traps.extend(lays[seat].lifecycle_traps(host, events, fired[seat].clone()));
                link.console(seat).set_traps(feed(seat, traps));
                link.console(seat).set_traps7(Self::traps7());
            }

            let mut frames = 0;
            let both = || fired.iter().all(|f| f.load(std::sync::atomic::Ordering::Relaxed));
            while !both() {
                if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                    return Err(sango_match::Error::Cancelled);
                }
                if frames >= BUDGET {
                    log::warn!(
                        "{:?} priming: no round start after {frames} frames (connected={}, scenes {:#010x}/{:#010x}, \
                         comm screens {:#04x}.{:#04x}/{:#04x}.{:#04x}, link {:#04x}.{:#04x}/{:#04x}.{:#04x})",
                        lays.map(|l| l.tag),
                        link.connected(),
                        link.console(0).read32(lays[0].ram.scene),
                        link.console(1).read32(lays[1].ram.scene),
                        comm_word(link.console(0), lays[0].ram.comm_object, COMM_SCREEN),
                        comm_word(link.console(0), lays[0].ram.comm_object, COMM_STEP),
                        comm_word(link.console(1), lays[1].ram.comm_object, COMM_SCREEN),
                        comm_word(link.console(1), lays[1].ram.comm_object, COMM_STEP),
                        link.console(0).read8(lays[0].ram.link_state),
                        link.console(0).read8(lays[0].ram.link_step),
                        link.console(1).read8(lays[1].ram.link_state),
                        link.console(1).read8(lays[1].ram.link_step),
                    );
                    return Err(sango_match::Error::PrimeTimeout(frames));
                }
                link.tick([HostInput::default(); 2]);
                frames += 1;
            }
            let connected = [0, 1].map(|seat| link.console(seat).read8(lays[seat].ram.link_state) == LINK_CONNECTED);
            // Retire the walk, keeping the lifecycle set: ov8 now sits on
            // the title's, field's and comm module's addresses. A live
            // match viewer's pair also takes what hides a player's
            // secrets (display and sound only, see `crate::spectator`).
            for seat in 0..2 {
                let mut traps = lays[seat].lifecycle_traps(seat == 0, events, fired[seat].clone());
                let (hide, mut traps7) = Self::listener_traps(link, seat);
                traps.extend(hide);
                if aligned {
                    traps7.extend(Self::steady_frame_traps7());
                }
                link.console(seat).set_traps(feed(seat, traps));
                link.console(seat).set_traps7(traps7);
            }
            log::info!(
                "{:?} priming: match type {match_type:?} (row {row}), round 1 after {frames} frames, link {connected:?}",
                lays.map(|l| l.tag)
            );
            Ok(())
        }
    }

    /// The direct input feed.
    ///
    /// The game sends each battle frame's record (its pad, among other
    /// things) through WM DataSharing, whose four-deep ring holds every
    /// record until the whole set is committed: a press reaches the
    /// battle three battle frames after it was made, on both consoles.
    /// Tango runs both consoles in one place, so the pair can skip the
    /// ring: after every tick, each console's newest record is staged
    /// into both consoles' RAM, and at the end of a battle frame the two
    /// slots' pads are taken from the staging instead. Everything else
    /// in the slots (the RNG words, the flags) and every other packet
    /// still go through DataSharing, which keeps running.
    /// `docs/input_delay.md` in sango has the mapping.
    ///
    /// The slots are indexed by wireless aid (the host's is slot 0), as
    /// DataSharing files them: not by battle side, which the host may
    /// play either of.
    ///
    /// Frames are numbered by counting a console's own feeds since the
    /// round started (`epoch << 16 | count`), which both consoles do in
    /// step; a record is stamped with the frame after the one that made
    /// it. Frame `c` ideally takes records `c` (made on frame `c - 1`,
    /// the battle loop's own minimum). How far apart the two consoles
    /// run decides whether those exist in time: a tick apart (the
    /// usual), both do; a whole frame apart (some pairs, all match
    /// long), the other console makes its record `c` in the very tick
    /// the leading one runs frame `c`, so the step before each tick
    /// stages that record from the tick's input as well (the live
    /// record), and the leader takes it; further apart, only the other's
    /// record `c - 1` is there. Around a round's opening they drift up to
    /// two frames.
    /// So each frame is **decided** once, for both consoles, per slot:
    ///
    /// - the between-ticks step decides frame `c` from records `c` as
    ///   soon as both are staged;
    /// - a console reaching a frame nobody decided decides it itself,
    ///   each slot from its freshest staged record (`c` or `c - 1`), or
    ///   keeps the DataSharing pads when a slot has neither, and the
    ///   step hands that decision to the other console before it gets
    ///   there. Two consoles reaching it in the same tick decide from
    ///   identical staging, so they decide alike.
    ///
    /// A slot never goes back to an older record than the frame before
    /// took, and when it moves on by more than one, the records it
    /// skips are OR-ed in, so a short tap is never lost. Both consoles
    /// always apply the same decision to the same frame.
    ///
    /// A whole pair (sim version 5; RJ US only before 9) goes one frame further: frame
    /// `c` takes each slot's pad from record `c + 1`, the pad its console
    /// reads on frame `c` itself. Only the live record has it, in the
    /// tick that console runs frame `c`, so a whole pair decides only
    /// when a console reaches the frame, never between ticks. The pair
    /// alignment keeps both consoles on the same ticks while fighting,
    /// so both get the other's pad too; a slot whose console runs `c` on
    /// another tick falls back to records `c` / `c - 1` as above. The
    /// flags and RNG words stay record `c`'s.
    ///
    /// The staging lives in the consoles, so captures carry it and the
    /// between-ticks step stays a pure function of the pair's state.
    pub mod feed {
        /// Staging fields, from `RAMOffsets::feed_stage`.
        /// This console's own stamp: the frame its next feed is for.
        pub const OWN: u32 = 0x00;
        /// Frames fed the DataSharing pads, and the direct ones.
        pub const KEPT: u32 = 0x04;
        pub const DIRECT: u32 = 0x08;
        /// A running hash of every decision this console applied, so a
        /// harness can check both applied the same ones.
        pub const APPLIED: u32 = 0x0c;
        /// Two records per aid (slot), newest first: `u32 stamp, u16 pad,
        /// u16 valid, u32 flags, u32 RNG word` (the 12-byte battle
        /// record's three fields).
        pub const RECORDS: u32 = 0x10;
        pub const RECORD_SIZE: u32 = 16;
        pub const RECORD_DEPTH: u32 = 2;
        /// Three decisions, by `count % 3`: `u32 stamp, u16 pad slot 0,
        /// u16 pad slot 1, u32 mode, u32 slot 0's record stamp, u32 slot
        /// 1's, u32 flags slot 0, slot 1, u32 RNG word slot 0, slot 1`.
        pub const DECISIONS: u32 = 0x50;
        pub const DECISION_SIZE: u32 = 40;
        pub const DECISION_DEPTH: u32 = 3;
        pub const MODE_DIRECT: u32 = 1;
        pub const MODE_KEEP: u32 = 2;
        /// Two consoles holding different decisions for one frame (must
        /// stay 0).
        pub const CONFLICTS: u32 = 0xc8;
        /// Direct frames that took the freshest records (`c`) for both.
        pub const FRESH: u32 = 0xcc;
        /// Per aid, the pad its console is about to read this tick: `u32
        /// stamp, u16 pad, u16 valid`. Written before every tick from the
        /// tick's own inputs, valid only while that console runs a battle
        /// step in the tick.
        pub const LIVE: u32 = 0xd0;
        pub const LIVE_SIZE: u32 = 8;
        /// Frames this console's outer loop is still to hold back while
        /// the pair is aligned (`Layout::align`, low byte), and whether
        /// its next frame is to come a vblank early (`ADVANCE`).
        pub const HOLD: u32 = 0xe0;
        pub const HOLD_FRAMES: u32 = 0xff;
        pub const ADVANCE: u32 = 0x100;
        /// Vblanks its next due frame is still to come late (bits 16-23;
        /// outside fighting, where the frame gate stays the game's).
        pub const DELAY_SHIFT: u32 = 16;
        pub const DELAYS: u32 = 0xff << DELAY_SHIFT;
        /// The lag the alignment last saw (low half, signed) and for how
        /// many ticks in a row (high half).
        pub const LAG_SEEN: u32 = 0xe4;
        /// Ticks the between-ticks step has seen (it counts them).
        pub const TICKS: u32 = 0xe8;
        /// This console's last battle step: the tick (low half) and the
        /// stamp after it (high half).
        pub const STEP: u32 = 0xec;
        /// Link checks the feed passed while fighting that the game would
        /// have failed (`Layout::link_check`).
        pub const LINK_GUARDED: u32 = 0xf0;
        /// The pad this console's main frame read for its next step: `u32
        /// stamp` (the step's live stamp, `OWN + 1`), `u16 pad`. Written at
        /// the pad refresh, whole pairs only.
        pub const READ: u32 = 0xf4;
        /// Ticks this console's round-opening step has been held for the
        /// other's (`Layout::round_open_hold`).
        pub const OPEN_HELD: u32 = 0xfc;

        pub fn record(aid: u32, i: u32) -> u32 {
            RECORDS + (aid * RECORD_DEPTH + i) * RECORD_SIZE
        }

        pub fn live(aid: u32) -> u32 {
            LIVE + aid * LIVE_SIZE
        }

        pub fn decision(stamp: u32) -> u32 {
            DECISIONS + ((stamp & 0xffff) % DECISION_DEPTH) * DECISION_SIZE
        }
    }

    /// One frame's decision: the frame, the slots' records (pad, flags,
    /// RNG word; slot 0, slot 1), the mode, and each slot's record stamp
    /// its pad came from.
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Decision {
        stamp: u32,
        pads: [u16; 2],
        flags: [u32; 2],
        rngs: [u32; 2],
        mode: u32,
        from: [u32; 2],
    }

    /// One staged record's contents.
    #[derive(Clone, Copy)]
    struct Staged {
        pad: u16,
        flags: u32,
        rng: u32,
    }

    impl Layout {
        /// The feed's traps: the feed itself, and the round start that
        /// opens a new epoch; with `whole` (both builds of the pair ported,
        /// [`Layout::whole_pair`]) also the whole-record fill and the open
        /// frame gate. Not merged; callers merge.
        fn feed_traps(&'static self, whole: bool, pad_reset: bool, opening_whole: bool, set_lockstep: bool) -> Vec<Trap> {
            let ram = &self.ram;
            let scene_battle = self.scenes.battle;
            let stage = ram.feed_stage;
            let g = self.code.pad_feed;
            let mut traps: Vec<Trap> = vec![
                (
                    self.code.round_start,
                    Box::new(move |nds: &mut Nds| {
                        if nds.reg(BATTLE_REG_ROUND_START) != ram.battle {
                            return;
                        }
                        let epoch = nds.read32(stage + feed::OWN) >> 16;
                        nds.write32(stage + feed::OWN, (epoch + 1) << 16);
                        if pad_reset {
                            // The round's first frame is where both
                            // consoles' stamps restart together; the pad
                            // objects carry the frames before it (the
                            // round opening's, which the two consoles
                            // may count differently). Clear both alike:
                            // the keys, their repeat counters and the
                            // free-running repeat phase. +0x49 (a "wait
                            // for release" latch) is the game's own.
                            for pad in ram.pads {
                                // Halfword-aligned only (the second
                                // object sits at +0x4a).
                                for at in (0..0x48).step_by(2) {
                                    nds.write16(pad + at, 0);
                                }
                                nds.write8(pad + 0x48, 0);
                            }
                        }
                    }),
                ),
                (
                    g.site,
                    Box::new(move |nds: &mut Nds| {
                        if !g.resident(nds) || nds.reg(0) != ram.battle || nds.read32(ram.scene) != scene_battle {
                            return;
                        }
                        let own = nds.read32(stage + feed::OWN);
                        if !whole && own & 0xffff != 0 {
                            self.apply_frame(nds, own, false, false);
                        }
                        nds.write32(stage + feed::OWN, own.wrapping_add(1));
                    }),
                ),
            ];
            if whole {
                let pace = self.code.frame_pace.unwrap();
                let scene = ram.scene;
                traps.push((
                    pace,
                    Box::new(move |nds: &mut Nds| {
                        // The alignment asked this console for its next
                        // frame a vblank early: make it due now. Or some
                        // vblanks late: each time it is due, make it due
                        // on the next vblank instead. From sim 14 a frame
                        // held back is held here too, by a whole interval
                        // as the frame gate used to: there, once the
                        // receive step had run, it handed the same set to
                        // the game twice.
                        let hold = nds.read32(stage + feed::HOLD);
                        if nds.reg(0) != scene {
                            return;
                        }
                        let interval = nds.read8(scene + FRAME_INTERVAL);
                        if set_lockstep && hold & feed::HOLD_FRAMES > 0 {
                            if interval > 0 && nds.read8(scene + FRAME_VBLANKS) >= interval && self.fighting(nds) {
                                nds.write32(stage + feed::HOLD, hold - 1);
                                nds.write8(scene + FRAME_VBLANKS, 0);
                            }
                        } else if hold & feed::ADVANCE != 0 {
                            nds.write32(stage + feed::HOLD, hold & !feed::ADVANCE);
                            nds.write8(scene + FRAME_VBLANKS, interval);
                        } else if hold & feed::DELAYS != 0 && interval > 0 && nds.read8(scene + FRAME_VBLANKS) >= interval {
                            nds.write32(stage + feed::HOLD, hold - (1 << feed::DELAY_SHIFT));
                            nds.write8(scene + FRAME_VBLANKS, interval - 1);
                        }
                    }),
                ));
                let (fill, gate) = (self.code.slot_fill.unwrap(), self.code.frame_gate.unwrap());
                traps.push((
                    fill.site,
                    Box::new(move |nds: &mut Nds| {
                        if !fill.resident(nds) || nds.reg(4) != ram.battle || nds.read32(ram.scene) != scene_battle {
                            return;
                        }
                        // Whole records only while fighting (and, from sim
                        // 12, in a round's opening): on the Custom Screen
                        // the flags DataSharing brings are the screen's own
                        // (the confirm), newer than any record staged, so
                        // only the pads are fed then.
                        let own = nds.read32(stage + feed::OWN);
                        if own & 0xffff != 0 {
                            let whole = self.fighting(nds) || (opening_whole && nds.read8(ram.battle) == BATTLE_OPENING);
                            self.apply_frame(nds, own, whole, true);
                        }
                    }),
                ));
                let refresh = self.code.pad_refresh_ret;
                let held = ram.pressed - 2;
                traps.push((
                    refresh,
                    Box::new(move |nds: &mut Nds| {
                        // The main frame just read the pad its next battle
                        // step acts on: note which and what, for the step
                        // before the next tick (`stage_live`).
                        if nds.read32(ram.scene) != scene_battle {
                            return;
                        }
                        let own = nds.read32(stage + feed::OWN);
                        nds.write32(stage + feed::READ, own.wrapping_add(1));
                        let pad = (nds.read16(held) as u32 & GAME_PAD_MASK) as u16;
                        nds.write16(stage + feed::READ + 4, pad);
                    }),
                ));
                if let Some(check) = self.code.link_check {
                    traps.push((
                        check.site,
                        Box::new(move |nds: &mut Nds| {
                            // While fighting a DataSharing set can come
                            // without one console (before sim 14 the frame
                            // gate was open then, too) and the check would
                            // end the battle (state 5).
                            // Both consoles run on the feed's records then,
                            // so pass it; anywhere else the game's own check
                            // stands.
                            if !super::LINK_GUARD.load(std::sync::atomic::Ordering::Relaxed)
                                || !check.resident(nds)
                                || !self.fighting(nds)
                                || nds.reg(0) == 0
                            {
                                return;
                            }
                            nds.set_reg(0, 0);
                            let n = nds.read32(stage + feed::LINK_GUARDED);
                            nds.write32(stage + feed::LINK_GUARDED, n.wrapping_add(1));
                        }),
                    ));
                }
                traps.push((
                    gate,
                    Box::new(move |nds: &mut Nds| {
                        if !self.fighting(nds) {
                            return;
                        }
                        // From sim 14: run the frame only once its
                        // DataSharing set is in (the game's own answer
                        // here), so every frame still takes exactly one
                        // set. The game would try again a whole interval
                        // later (the pacing has already counted from 0);
                        // try on the next vblank instead, so a late set
                        // costs one vblank, not a battle frame.
                        if set_lockstep {
                            if nds.reg(0) == 0 {
                                let interval = nds.read8(scene + FRAME_INTERVAL);
                                nds.write8(scene + FRAME_VBLANKS, interval.saturating_sub(1));
                            }
                            return;
                        }
                        // Before: due a frame now, run it, unless the
                        // pair's alignment holds this console back one
                        // (the frame pacing then waits a whole interval).
                        let hold = nds.read32(stage + feed::HOLD);
                        if hold & feed::HOLD_FRAMES > 0 {
                            nds.write32(stage + feed::HOLD, hold - 1);
                            nds.set_reg(0, 0);
                        } else {
                            nds.set_reg(0, 1);
                        }
                    }),
                ));
            }
            traps
        }

        /// Whether this console is in a round's fighting part with the
        /// direct feed established: the battle scene, a round running, its
        /// Custom Screen closed, and some frames into the round. Then its
        /// frames take their records from the feed; before sim 14 the
        /// outer loop also ran a game frame on every due vblank instead of
        /// waiting for a data set.
        fn fighting(&self, nds: &mut Nds) -> bool {
            nds.read32(self.ram.scene) == self.scenes.battle
                && nds.read8(self.ram.battle) == super::BATTLE_ROUND
                && nds.read8(self.ram.battle + super::battle::CUSTOM) == FIGHTING
                && nds.read32(self.ram.feed_stage + feed::OWN) & 0xffff >= FIGHTING_AFTER
        }

        /// Apply frame `own`'s decision (deciding it here from this
        /// console's staging if nobody has yet): the slots' pads, or with
        /// `whole` their whole records, and the counters. With `ahead`
        /// (a whole pair), each slot's pad is the one its console reads
        /// on this very frame (record `own + 1`) when it is known, as in
        /// [`Layout::choose`].
        fn apply_frame(&self, nds: &mut Nds, own: u32, whole: bool, ahead: bool) {
            let stage = self.ram.feed_stage;
            let d = match self.read_decision(nds, own) {
                Some(d) => d,
                None => {
                    // Nobody decided this frame: decide it from what is
                    // staged here, and leave it for the other console.
                    let d = self
                        .choose(nds, own, false, ahead)
                        .or_else(|| whole.then(|| self.choose_newest(nds, own)).flatten())
                        .unwrap_or(Decision {
                            stamp: own,
                            pads: [0, 0],
                            flags: [0, 0],
                            rngs: [0, 0],
                            mode: feed::MODE_KEEP,
                            from: [0, 0],
                        });
                    self.write_decision(nds, d);
                    d
                }
            };
            if d.mode == feed::MODE_DIRECT {
                for aid in 0..2 {
                    let slot = self.ram.battle + super::battle::SLOTS + super::battle::SLOT_SIZE * aid as u32;
                    nds.write16(slot, d.pads[aid]);
                    if whole {
                        nds.write32(slot + 4, d.flags[aid]);
                        nds.write32(slot + 8, d.rngs[aid]);
                    }
                }
            }
            let mut bump = |field: u32| {
                let n = nds.read32(stage + field);
                nds.write32(stage + field, n.wrapping_add(1));
            };
            if d.mode == feed::MODE_DIRECT {
                bump(feed::DIRECT);
                let fresh = if ahead { own.wrapping_add(1) } else { own };
                if d.from == [fresh, fresh] {
                    bump(feed::FRESH);
                }
            } else {
                bump(feed::KEPT);
            }
            let h = nds.read32(stage + feed::APPLIED);
            let mix = own
                ^ (d.pads[0] as u32) << 8
                ^ (d.pads[1] as u32) << 20
                ^ d.mode << 30
                ^ d.from[0]
                ^ d.from[1].rotate_left(16)
                ^ d.rngs[0]
                ^ d.rngs[1].rotate_left(8)
                ^ d.flags[0].rotate_left(3)
                ^ d.flags[1].rotate_left(11);
            nds.write32(stage + feed::APPLIED, h.rotate_left(5) ^ mix);
        }

        /// Whether both consoles of a pair take whole records and run
        /// free of DataSharing while fighting: both builds' sites known,
        /// and (before sim version 9, `all` false) both consoles RJ US,
        /// the only build that had them then.
        fn whole_pair(lays: [&'static Layout; 2], all: bool) -> bool {
            lays.iter().all(|l| {
                l.code.slot_fill.is_some()
                    && l.code.frame_gate.is_some()
                    && l.code.frame_pace.is_some()
                    && l.code.link_check.is_some()
                    && (all || std::ptr::eq(*l, &US_RJ))
            })
        }

        /// One slot's record `stamp`, if this console has it staged, or
        /// else if that slot's console is making it in this very tick (the
        /// live record): its pad then, with the flags and RNG word of the
        /// newest record staged before it, since only the pad is known
        /// ahead of the tick.
        fn staged(&self, nds: &mut Nds, aid: u32, stamp: u32) -> Option<Staged> {
            let stage = self.ram.feed_stage;
            let full = |nds: &mut Nds, r: u32| Staged {
                pad: nds.read16(r + 4),
                flags: nds.read32(r + 8),
                rng: nds.read32(r + 12),
            };
            for i in 0..feed::RECORD_DEPTH {
                let r = stage + feed::record(aid, i);
                if nds.read32(r) == stamp && nds.read16(r + 6) == 1 {
                    return Some(full(nds, r));
                }
            }
            let live = stage + feed::live(aid);
            if nds.read32(live) == stamp && nds.read16(live + 6) == 1 {
                let newest = stage + feed::record(aid, 0);
                let mut s = if nds.read16(newest + 6) == 1 {
                    full(nds, newest)
                } else {
                    Staged { pad: 0, flags: 0, rng: 0 }
                };
                s.pad = nds.read16(live + 4);
                return Some(s);
            }
            None
        }

        /// The step before each tick: the record each console in battle is
        /// about to make, from the tick's own input, into both consoles.
        ///
        /// A console runs a battle step in a tick when its scene runner's
        /// skip counter (`scene + 0xa`) is 0 at the tick's start, and the
        /// step's feed reads the pad the main loop refreshed from this
        /// tick's keys (`0x02008678`: buttons and X/Y, bits 0-11). When the
        /// consoles run two ticks apart, the trailing one makes its record
        /// `c` in the same tick the leading one runs frame `c`; the live
        /// record lets the leader take it instead of the one before, so the
        /// trailing player's press acts on the same frame it would solo.
        fn stage_live(lays: [&'static Layout; 2], whole: bool, link: &mut Link, inputs: [HostInput; 2]) {
            for from in 0..2 {
                let lay = lays[from];
                let nds = link.console(from);
                if nds.read32(lay.ram.scene) != lay.scenes.battle {
                    continue;
                }
                // Due a frame at this tick's vblank (the pacing counter one
                // short of the interval) and not held back by the alignment.
                let stage = lay.ram.feed_stage;
                let hold = nds.read32(stage + feed::HOLD);
                let vblanks = nds.read8(lay.ram.scene + FRAME_VBLANKS);
                let stamp = nds.read32(stage + feed::OWN).wrapping_add(1);
                let aid = (nds.read8(lay.ram.comm_aid) & 1) as u32;
                let mut pad = (inputs[from].keys & GAME_PAD_MASK) as u16;
                let steps = if whole {
                    // A whole pair also follows a main frame that straddles
                    // the tick boundary. Its pacing check can pass at the
                    // very end of a tick: then the frame reads its pad
                    // either there (already noted: that pad stands) or at
                    // the very start of this tick (the counter reads 0 with
                    // no step in the last tick: this tick's pad). And a
                    // console overdue after a heavy frame (the counter past
                    // the interval's last vblank) runs its frame at this
                    // tick's pacing check.
                    let read = nds.read32(stage + feed::READ) == stamp;
                    if read {
                        pad = nds.read16(stage + feed::READ + 4);
                    }
                    let stepped_last = nds.read32(stage + feed::STEP) & 0xffff == nds.read32(stage + feed::TICKS) & 0xffff;
                    let due = vblanks + 1 >= nds.read8(lay.ram.scene + FRAME_INTERVAL) || (vblanks == 0 && !stepped_last);
                    // A frame held late (`feed::DELAYS`) comes in a later
                    // tick, not this one.
                    let due = due && hold & feed::DELAYS == 0;
                    read || ((due || hold & feed::ADVANCE != 0) && hold & feed::HOLD_FRAMES == 0)
                } else {
                    (vblanks == 1 || hold & feed::ADVANCE != 0) && hold & feed::HOLD_FRAMES == 0
                };
                for to in 0..2 {
                    let at = lays[to].ram.feed_stage + feed::live(aid);
                    let nds = link.console(to);
                    nds.write32(at, stamp);
                    nds.write16(at + 4, pad);
                    nds.write16(at + 6, steps as u16);
                }
            }
        }

        /// Decide frame `c` from this console's staging, each slot from
        /// its record `c`, or (unless `fresh_only`) `c - 1`, never older
        /// than the frame before took, OR-ing in any record skipped
        /// since.
        ///
        /// With `ahead`, a slot's pad comes from record `c + 1` first:
        /// the pad its console reads on the main frame of step `c`
        /// itself, which only the live record has (the console is about
        /// to read it in this tick). So when both consoles step `c` in
        /// the same tick, step `c` acts on both players' step-`c` pads,
        /// a battle frame sooner than the game's own path (which acts on
        /// the pads read on step `c - 1`). A slot whose console doesn't
        /// read its step-`c` pad in this tick falls back to `c`, then
        /// `c - 1`, as before. The flags and RNG words stay record `c`'s
        /// (or `c - 1`'s): the game's handshakes count on them lagging a
        /// step, as solo does. `from` is the pad's record stamp.
        fn choose(&self, nds: &mut Nds, c: u32, fresh_only: bool, ahead: bool) -> Option<Decision> {
            let prev = self
                .read_decision(nds, c.wrapping_sub(1))
                .filter(|p| p.mode == feed::MODE_DIRECT && p.stamp >> 16 == c >> 16);
            let backs: &[u32] = if fresh_only { &[0] } else { &[0, 1] };
            let mut pads = [0u16; 2];
            let mut flags = [0u32; 2];
            let mut rngs = [0u32; 2];
            let mut from = [0u32; 2];
            for aid in 0..2u32 {
                let (_, rec) = backs.iter().find_map(|&back| {
                    let stamp = c.wrapping_sub(back);
                    if stamp & 0xffff == 0 {
                        return None;
                    }
                    self.staged(nds, aid, stamp).map(|rec| (stamp, rec))
                })?;
                flags[aid as usize] = rec.flags;
                rngs[aid as usize] = rec.rng;
                let floor = prev.map(|p| p.from[aid as usize]);
                let ahead_pad = ahead
                    .then(|| {
                        let stamp = c.wrapping_add(1);
                        let live = self.staged(nds, aid, stamp)?;
                        (stamp & 0xffff != 0).then_some((stamp, live.pad))
                    })
                    .flatten();
                let (stamp, mut pad) = match ahead_pad {
                    Some(p) => p,
                    None => {
                        // The pad from the records the flags came from,
                        // never older than the frame before took.
                        let (stamp, rec) = backs.iter().find_map(|&back| {
                            let stamp = c.wrapping_sub(back);
                            if stamp & 0xffff == 0 || floor.is_some_and(|f| stamp < f) {
                                return None;
                            }
                            self.staged(nds, aid, stamp).map(|rec| (stamp, rec))
                        })?;
                        (stamp, rec.pad)
                    }
                };
                if let Some(f) = floor {
                    for skipped in f + 1..stamp {
                        pad |= self.staged(nds, aid, skipped).map_or(0, |s| s.pad);
                    }
                }
                pads[aid as usize] = pad;
                from[aid as usize] = stamp;
            }
            Some(Decision {
                stamp: c,
                pads,
                flags,
                rngs,
                mode: feed::MODE_DIRECT,
                from,
            })
        }

        /// Frame `c` from each slot's newest staged record, however old:
        /// with whole records a frame never goes back to DataSharing's,
        /// which the two consoles no longer receive alike.
        fn choose_newest(&self, nds: &mut Nds, c: u32) -> Option<Decision> {
            let stage = self.ram.feed_stage;
            let mut d = Decision {
                stamp: c,
                pads: [0, 0],
                flags: [0, 0],
                rngs: [0, 0],
                mode: feed::MODE_DIRECT,
                from: [0, 0],
            };
            for aid in 0..2u32 {
                let r = stage + feed::record(aid, 0);
                if nds.read16(r + 6) != 1 {
                    return None;
                }
                d.from[aid as usize] = nds.read32(r);
                d.pads[aid as usize] = nds.read16(r + 4);
                d.flags[aid as usize] = nds.read32(r + 8);
                d.rngs[aid as usize] = nds.read32(r + 12);
            }
            Some(d)
        }

        fn read_decision(&self, nds: &mut Nds, stamp: u32) -> Option<Decision> {
            let d = self.read_decision_slot(nds, (stamp & 0xffff) % feed::DECISION_DEPTH)?;
            (d.stamp == stamp).then_some(d)
        }

        fn read_decision_slot(&self, nds: &mut Nds, slot: u32) -> Option<Decision> {
            let at = self.ram.feed_stage + feed::DECISIONS + slot * feed::DECISION_SIZE;
            let mode = nds.read32(at + 8);
            (mode != 0).then(|| Decision {
                stamp: nds.read32(at),
                pads: [nds.read16(at + 4), nds.read16(at + 6)],
                mode,
                from: [nds.read32(at + 12), nds.read32(at + 16)],
                flags: [nds.read32(at + 20), nds.read32(at + 24)],
                rngs: [nds.read32(at + 28), nds.read32(at + 32)],
            })
        }

        fn write_decision(&self, nds: &mut Nds, d: Decision) {
            let at = self.ram.feed_stage + feed::decision(d.stamp);
            nds.write32(at, d.stamp);
            nds.write16(at + 4, d.pads[0]);
            nds.write16(at + 6, d.pads[1]);
            nds.write32(at + 8, d.mode);
            nds.write32(at + 12, d.from[0]);
            nds.write32(at + 16, d.from[1]);
            nds.write32(at + 20, d.flags[0]);
            nds.write32(at + 24, d.flags[1]);
            nds.write32(at + 28, d.rngs[0]);
            nds.write32(at + 32, d.rngs[1]);
        }

        /// The between-ticks step: stage each console's newest record
        /// into both, hand decisions across, and decide from fresh
        /// records the frame each console runs next. A function of RAM
        /// alone.
        fn stage_records(lays: [&'static Layout; 2], whole: bool, aligned: bool, link: &mut Link) {
            let in_battle = [0, 1].map(|c| link.console(c).read32(lays[c].ram.scene) == lays[c].scenes.battle);
            let own = [0, 1].map(|c| link.console(c).read32(lays[c].ram.feed_stage + feed::OWN));

            // Records: each console's newest, into both.
            for from in 0..2 {
                if !in_battle[from] || own[from] & 0xffff == 0 {
                    continue;
                }
                let nds = link.console(from);
                // The record was stored by the feed that last counted.
                let out = lays[from].ram.battle + super::battle::OUT_RECORD;
                let (pad, flags, rng) = (nds.read16(out), nds.read32(out + 4), nds.read32(out + 8));
                // Its slot is its aid, as DataSharing files it; the
                // battle side is a different thing.
                let aid = (nds.read8(lays[from].ram.comm_aid) & 1) as u32;
                for to in 0..2 {
                    let stage = lays[to].ram.feed_stage;
                    let nds = link.console(to);
                    let newest = stage + feed::record(aid, 0);
                    if nds.read32(newest) == own[from] && nds.read16(newest + 6) == 1 {
                        continue;
                    }
                    for i in (1..feed::RECORD_DEPTH).rev() {
                        let (dst, src) = (stage + feed::record(aid, i), stage + feed::record(aid, i - 1));
                        for off in (0..feed::RECORD_SIZE).step_by(4) {
                            let w = nds.read32(src + off);
                            nds.write32(dst + off, w);
                        }
                    }
                    nds.write32(newest, own[from]);
                    nds.write16(newest + 4, pad);
                    nds.write16(newest + 6, 1);
                    nds.write32(newest + 8, flags);
                    nds.write32(newest + 12, rng);
                }
            }

            // Decisions either console holds, onto the other.
            for slot in 0..feed::DECISION_DEPTH {
                let held = [
                    lays[0].read_decision_slot(link.console(0), slot),
                    lays[1].read_decision_slot(link.console(1), slot),
                ];
                match held {
                    [Some(a), Some(b)] if a.stamp == b.stamp => {
                        if a != b {
                            let stage = lays[0].ram.feed_stage;
                            let nds = link.console(0);
                            let n = nds.read32(stage + feed::CONFLICTS);
                            nds.write32(stage + feed::CONFLICTS, n + 1);
                        }
                    }
                    [Some(a), Some(b)] => {
                        let (newer, to) = if a.stamp > b.stamp { (a, 1) } else { (b, 0) };
                        lays[to].write_decision(link.console(to), newer);
                    }
                    [Some(a), None] => lays[1].write_decision(link.console(1), a),
                    [None, Some(b)] => lays[0].write_decision(link.console(0), b),
                    [None, None] => {}
                }
            }

            // Decide from fresh records the frame each console runs
            // next, once both are here. Anything less fresh is left to
            // the console that reaches the frame: deciding early would
            // fix the leading console's next frame a tick before the
            // trailing one's record arrives. A whole pair never decides
            // here: its frames want the pads read on the frame itself
            // (`choose`'s `ahead`), known only in the tick the frame runs.
            for c in 0..2 {
                if whole {
                    break;
                }
                let next = own[c];
                if !in_battle[c] || next & 0xffff == 0 || lays[c].read_decision(link.console(c), next).is_some() {
                    continue;
                }
                let Some(d) = lays[c].choose(link.console(c), next, true, false) else {
                    continue;
                };
                for to in 0..2 {
                    lays[to].write_decision(link.console(to), d);
                }
            }

            if aligned {
                Self::round_open_hold(lays, link);
            }
            if whole {
                Self::align(lays, aligned, link);
            }
        }

        /// The most ticks a round's opening is held for the other console
        /// (the gap measured is 15 to 50); past it, it goes on alone.
        const OPEN_HOLD_MAX: u32 = 240;

        /// Open each round's first Custom Screen on both consoles together.
        ///
        /// Before a round's first turn only the host side sends the battle
        /// settings, and the other side waits for them, so it reaches the
        /// first Custom Screen 15 to 50 ticks after the host side, every
        /// round: that player sees it later, and its cursor answers a step
        /// late on it. The battle's state machine opens it in battle state
        /// 0's step 2 (`CodeOffsets::round_open`), which neither console
        /// waits for the other in. So a console at that step whose partner
        /// isn't yet is held there (the machine's own frame delay, + 0xa,
        /// set each tick: its frames keep running, the step doesn't), and
        /// once both are there both go on with their next frames. A
        /// function of RAM alone.
        fn round_open_hold(lays: [&'static Layout; 2], link: &mut Link) {
            let at = [0, 1].map(|c| {
                let (lay, nds) = (lays[c], link.console(c));
                let Some(handler) = lay.code.round_open else {
                    return None;
                };
                let m = lay.ram.machine;
                Some(
                    nds.read32(lay.ram.scene) == lay.scenes.battle
                        && nds.read32(m) == handler
                        && nds.read8(m + 0x148) == 2,
                )
            });
            let [Some(a0), Some(a1)] = at else {
                return;
            };
            let at = [a0, a1];
            for c in 0..2 {
                let (lay, nds) = (lays[c], link.console(c));
                let held_at = lay.ram.feed_stage + feed::OPEN_HELD;
                let held = nds.read32(held_at);
                if at[c] && !at[1 - c] && held < Self::OPEN_HOLD_MAX {
                    // Not yet: its next frame waits again.
                    nds.write16(lay.ram.machine + 0xa, 1);
                    nds.write32(held_at, held + 1);
                } else if held != 0 {
                    // Both there (or held long enough): its next frame
                    // runs the step, as the other's does.
                    if at[c] && held < Self::OPEN_HOLD_MAX {
                        nds.write16(lay.ram.machine + 0xa, 0);
                    }
                    if !at[c] || at[1 - c] {
                        nds.write32(held_at, 0);
                    }
                }
            }
        }

        /// While both consoles are fighting free of DataSharing, run their
        /// battle frames on the same ticks. The game's frame pacing
        /// (`0x02013a48`) runs a frame once the vblank counter at
        /// `scene + 0x12` reaches the interval at `scene + 0x11` (2 in a
        /// battle) and resets it, so a console with counter `v` runs frame
        /// `k` in `2 - v + 2 * (k - own)` ticks. If one would run a frame
        /// earlier than the other, it is held back: a tick by setting its
        /// counter back from 1 to 0 (or the other's moved on from 0 to 1),
        /// two by holding its next due frame at the gate. From then on both
        /// read their pads and step together, so every frame takes both
        /// consoles' fresh records and each player's press acts as soon as
        /// it would solo.
        ///
        /// With `aligned` (sim version 10) the pair is also kept on the
        /// same ticks outside fighting (a round's intro, the Custom
        /// Screen), where DataSharing runs the frames: the leading one's
        /// next frame is held at the pacing check for as many vblanks as
        /// it leads (`feed::DELAYS`), so the frame isn't due, its receive
        /// step isn't run and no packet waits. The frame gate is never
        /// touched there. A function of RAM alone.
        fn align(lays: [&'static Layout; 2], aligned: bool, link: &mut Link) {
            // Count the tick, and note each console's latest battle step
            // (its stamp moved): when it actually stepped, whatever its
            // counters say mid-frame.
            // One clock for both: console 0's count, copied to console 1.
            let t = link.console(0).read32(lays[0].ram.feed_stage + feed::TICKS).wrapping_add(1);
            let tick = (t & 0xffff) as i64;
            let mut step = [(0i64, 0i64); 2];
            for c in 0..2 {
                let stage = lays[c].ram.feed_stage;
                let nds = link.console(c);
                nds.write32(stage + feed::TICKS, t);
                let own = nds.read32(stage + feed::OWN) & 0xffff;
                let mut last = nds.read32(stage + feed::STEP);
                if last >> 16 != own {
                    last = own << 16 | (t & 0xffff);
                    nds.write32(stage + feed::STEP, last);
                }
                step[c] = ((last & 0xffff) as i64, (last >> 16) as i64);
            }
            let fighting = [0, 1].map(|c| lays[c].fighting(link.console(c)));
            let gated = aligned
                && fighting == [false, false]
                && (0..2).all(|c| link.console(c).read32(lays[c].ram.scene) == lays[c].scenes.battle);
            if fighting != [true, true] && !gated {
                return;
            }
            let hold = [0, 1].map(|c| link.console(c).read32(lays[c].ram.feed_stage + feed::HOLD));
            if hold != [0, 0] {
                return;
            }
            // Both stepped lately (a whole frame's ticks), so both are
            // running and their last steps say where they stand.
            let age = |t: i64| (tick - t).rem_euclid(0x10000);
            if age(step[0].0) > 2 || age(step[1].0) > 2 {
                return;
            }
            // When console 1 runs a frame relative to console 0: its last
            // step's tick against console 0's, less two ticks for each
            // frame it is ahead.
            let dt = ((step[1].0 - step[0].0 + 0x8000).rem_euclid(0x10000)) - 0x8000;
            let lag = dt - 2 * (step[1].1 - step[0].1);
            // A console the game itself ran a frame late catches up by
            // itself on the next one: only a lag that stays put is acted
            // on. Kept in console 0's staging.
            let seen_at = lays[0].ram.feed_stage + feed::LAG_SEEN;
            let seen = link.console(0).read32(seen_at);
            let streak = if (seen & 0xffff) as u16 as i16 as i64 == lag { (seen >> 16) + 1 } else { 1 };
            link.console(0).write32(seen_at, streak.min(0xffff) << 16 | (lag as i16 as u16 as u32));
            if gated {
                // The leader's next frame as many vblanks late as it leads.
                // A whole frame happens too: the two consoles' rounds can
                // start (battle state 1) a frame apart.
                if lag != 0 && lag.abs() <= ALIGN_MAX && streak >= ALIGN_STABLE {
                    link.console(0).write32(seen_at, 0);
                    let lead = if lag > 0 { 0 } else { 1 };
                    link.console(lead).write32(
                        lays[lead].ram.feed_stage + feed::HOLD,
                        (lag.unsigned_abs() as u32) << feed::DELAY_SHIFT,
                    );
                }
                return;
            }
            if lag == 0 || lag.abs() > ALIGN_MAX || streak < ALIGN_STABLE {
                return;
            }
            link.console(0).write32(seen_at, 0);
            let (lead, trail) = if lag > 0 { (0, 1) } else { (1, 0) };
            if lag.abs() >= 2 {
                // A whole frame: hold the leader's next due frame at the
                // gate (the pacing then waits a whole interval).
                link.console(lead).write32(lays[lead].ram.feed_stage + feed::HOLD, 1);
            } else if step[trail].0 == tick {
                // A tick: the trailer just stepped, so its next frame is two
                // vblanks off; it comes one early, with the leader's.
                link.console(trail).write32(lays[trail].ram.feed_stage + feed::HOLD, feed::ADVANCE);
            } else {
                // Not yet: wait for the trailer's step (keep the streak).
                link.console(0).write32(seen_at, ALIGN_STABLE << 16 | (lag as i16 as u16 as u32));
            }
        }

        /// What every pair runs for its listener, on console `seat`, the
        /// ARM9's and the ARM7's: the sound traps ("No battle music", the
        /// app's or the pair's own choice), a viewer's with what it hides.
        /// Display and sound only, so they change no console's work.
        pub(super) fn listener_traps(link: &mut Link, seat: usize) -> (Vec<Trap>, Vec<Trap>) {
            let music = link.battle_music_off();
            match link.spectator() {
                Some(hiding) => crate::spectator::traps(link.console(seat), seat, hiding, music),
                None => crate::spectator::sound_traps(link.console(seat), seat, None, music),
            }
        }

        /// Install the feed on a fresh pair: the between-ticks step and
        /// the traps (which the walk re-installs with its own sets), with
        /// the timer's when `wifi_timer`.
        pub(super) fn arm_feed(
            &'static self,
            link: &mut Link,
            wifi_timer: bool,
            whole_all: bool,
            aligned: bool,
            pad_reset: bool,
            opening_whole: bool,
            set_lockstep: bool,
        ) {
            let lays = self.pair(link);
            let whole = Self::whole_pair(lays, whole_all);
            link.set_post_tick(Some(Box::new(move |link: &mut Link| {
                Self::stage_records(lays, whole, aligned, link)
            })));
            link.set_pre_tick(Some(Box::new(move |link: &mut Link, inputs: [HostInput; 2]| {
                Self::stage_live(lays, whole, link, inputs)
            })));
            for seat in 0..2 {
                let mut traps = lays[seat].feed_traps(whole, pad_reset, opening_whole, set_lockstep);
                if wifi_timer {
                    traps.extend(lays[seat].wifi_timer_traps());
                }
                // A pair that never walks (a replay's statistics pair, an
                // export from part way in) still hears what a walked one
                // does: "No battle music" left it the music.
                let (listen, listen7) = Self::listener_traps(link, seat);
                traps.extend(listen);
                link.console(seat).set_traps(merge(traps));
                // What the walk leaves standing on the ARM7 that changes
                // the match: a replay's statistics pair (and every seek
                // that lands on its keyframes) never walks, and without
                // the steady frame it played another match once fighting
                // waited on DataSharing (sim 14). A walk replaces this
                // with its own sets before its first frame and puts it
                // back when it retires.
                let mut traps7 = listen7;
                if aligned {
                    traps7.extend(Self::steady_frame_traps7());
                }
                link.console(seat).set_traps7(traps7);
            }
        }

        /// The feed's counters on one console: (direct frames, kept
        /// frames, applied-decisions hash, own stamp, conflicts, direct
        /// frames from the freshest records).
        pub fn feed_counts(&self, nds: &mut Nds) -> [u32; 6] {
            let stage = layout_of(nds).unwrap_or(self).ram.feed_stage;
            [
                feed::DIRECT,
                feed::KEPT,
                feed::APPLIED,
                feed::OWN,
                feed::CONFLICTS,
                feed::FRESH,
            ]
            .map(|f| nds.read32(stage + f))
        }
    }

    /// A comm screen object field, for the stall log
    /// (`RAMOffsets::comm_object`).
    fn comm_word(nds: &mut Nds, object: u32, field: u32) -> u8 {
        nds.read8(object + field)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn seeds_differ_between_consoles_and_streams_and_are_never_zero() {
            let a = super::console_rng_seeds(&[0; 16], 0);
            let b = super::console_rng_seeds(&[0; 16], 1);
            assert_ne!(a, b);
            assert_ne!(a[0], a[1]);
            for s in a.iter().chain(b.iter()) {
                assert_ne!(*s, [0; 4]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sango_backend_melonds::GameSupport;

    /// The registration follows the setting, and its sim version with it,
    /// so the lobby keeps players on different settings apart; the fixed
    /// ones don't move.
    #[test]
    fn the_sim_version_follows_the_direct_input_setting() {
        super::set_direct_input(false);
        assert_eq!(super::US_RJ.sim_version(), 8);
        super::set_direct_input(true);
        assert_eq!(super::US_RJ.sim_version(), 14);
        assert_eq!(super::US_RJ_DIRECT.sim_version(), 14);
        assert_eq!(super::US_RJ_DATASHARING.sim_version(), 8);
        // The Netplay setting's longer slices: sim 15, never 11 or 13 any more.
        super::set_long_slices(true);
        assert_eq!(super::US_RJ.sim_version(), 15);
        super::set_long_slices(false);
        assert_eq!(super::US_RJ.sim_version(), 14);
    }

    /// Recordings from before the Custom Screen timer still replay, each
    /// with the feed it was made with and no timer.
    #[test]
    fn older_recordings_keep_their_rules() {
        let rules = |sim| super::Rules::of(sim).map(|r| (r.direct, r.wifi_timer, r.whole_all, r.aligned));
        assert_eq!(rules(1), Some((false, false, false, false)));
        assert_eq!(rules(6), Some((true, false, false, false)));
        assert_eq!(rules(7), Some((true, true, false, false)));
        assert_eq!(rules(8), Some((false, true, false, false)));
        assert_eq!(rules(9), Some((true, true, true, false)));
        assert_eq!(rules(10), Some((true, true, true, true)));
        assert_eq!(rules(11), Some((true, true, true, true)));
        assert_eq!(super::Rules::of(11).map(|r| r.slice), Some(1024));
        assert_eq!(rules(12), Some((true, true, true, true)));
        assert_eq!(super::Rules::of(12).map(|r| (r.slice, r.pad_reset, r.opening_whole)), Some((256, true, true)));
        for old in [1, 6, 7, 8, 9, 10, 11] {
            let r = super::Rules::of(old).unwrap();
            assert!(!r.pad_reset && !r.opening_whole);
        }
        assert_eq!(super::Rules::of(13).map(|r| (r.slice, r.pad_reset, r.opening_whole)), Some((1024, true, true)));
        for old in [1, 6, 7, 8, 9, 10, 11, 12, 13] {
            assert!(!super::Rules::of(old).unwrap().set_lockstep);
        }
        assert_eq!(super::Rules::of(14).map(|r| (r.slice, r.pad_reset, r.opening_whole, r.set_lockstep)), Some((256, true, true, true)));
        assert_eq!(super::Rules::of(15).map(|r| (r.slice, r.pad_reset, r.opening_whole, r.set_lockstep)), Some((1024, true, true, true)));
        for gone in [0, 2, 3, 4, 5, 16] {
            assert_eq!(rules(gone), None);
        }
        assert!(super::US_RJ.replays(6) && super::US_RJ.replays(1));
        assert!(!super::US_RJ.replays(5));
    }
}
