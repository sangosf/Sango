//! PvP-engine support: the priming walk.
//!
//! Nothing here touches the link protocol: the two consoles negotiate
//! for real over emulated local wireless. Priming is PC redirects into
//! the game's own code, as BN5DS's and EXE OSS's are: every menu state,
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

use tango_backend_melonds::{Link, Nds};

/// The game's engine support.
pub struct Pvp {
    layout: &'static priming::Layout,
}

/// What US Red Joker's registration closes over.
pub static US_RJ: Pvp = Pvp {
    layout: &priming::US_RJ,
};

impl tango_backend_melonds::GameSupport for Pvp {
    /// 1: the first shipped walk.
    fn sim_version(&self) -> u16 {
        1
    }

    fn prime(
        &self,
        link: &mut Link,
        match_type: (u8, u8),
        rng_seed: [u8; 16],
        events: &tango_match::telemetry::EventSink,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<(), tango_match::Error> {
        // The walk installs everything (its own traps and the standing
        // lifecycle set) and runs to the first round's start on both
        // consoles; see `Layout::walk`.
        self.layout.walk(link, match_type, rng_seed, events, cancel)
    }

    /// Both screens: the Custom Screen is on the touch screen and takes
    /// the stylus as well as the buttons.
    fn pvp_screens(&self, _match_type: (u8, u8)) -> tango_backend_melonds::Screens {
        tango_backend_melonds::Screens::BOTH
    }

    /// Both players' HP and where they stand, and whether this console's
    /// own player has the Custom Screen open. The battle sim is
    /// both-sided (each console simulates both players under the
    /// wireless lockstep), so the two consoles read the same units.
    ///
    /// The lifecycle (round start, verdict, match end) is the standing
    /// traps' (see [`priming::Layout::lifecycle_traps`]); chip fires are
    /// not reported yet.
    fn core_poller(&self, player: usize) -> Box<dyn tango_match::telemetry::CorePoller<Nds>> {
        use tango_match::telemetry::{CoreObs, EventSink, UnitObs};

        #[derive(Clone)]
        struct Poller {
            layout: &'static priming::Layout,
            /// Which console this poller reads: 0 is the host's.
            player: usize,
        }

        impl tango_match::telemetry::CorePoller<Nds> for Poller {
            fn poll(&mut self, nds: &mut Nds, _events: &EventSink, _round: u32) -> Option<CoreObs> {
                let ram = &self.layout.ram;
                // Only while a round is running: battle state 1 under the
                // battle scene. Before the round's init the player objects
                // are whatever the last battle left.
                if nds.read32(ram.scene) != SCENE_BATTLE || nds.read8(ram.battle) != BATTLE_ROUND {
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
                })
            }
        }

        Box::new(Poller {
            layout: self.layout,
            player,
        })
    }
}

/// The scene handler while a battle runs (`RAMOffsets::scene`).
const SCENE_BATTLE: u32 = 0x0201_4799;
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
}

/// Fields of a player object (pointed to from `RAMOffsets::players`).
mod player_obj {
    /// Which side this player is (0 or 1); matches `battle::LOCAL_SIDE`.
    pub const SIDE: u32 = 0x28;
    /// The lane the player stands in.
    pub const LANE: u32 = 0x54;
    /// HP, then max HP at +2.
    pub const HP: u32 = 0xf4;
}

pub mod priming {
    use tango_backend_melonds::{Link, Nds};
    use tango_match::{HostInput, Link as _};

    /// One build's addresses. Everything about the walk is shared; only
    /// these move between builds.
    pub struct Layout {
        tag: &'static str,
        pub(super) code: CodeOffsets,
        pub(super) ram: RAMOffsets,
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
            round_start:        0x0212_d27a,
            round_outcome:      0x0212_d58c,
            match_end:          [(0x0212_d9f8, 4), (0x0212_d750, 5)],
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
        },
    };

    /// Scene handlers the speed-ups key on.
    const SCENE_LOGO: u32 = 0x0201_3db5;
    const SCENE_TITLE: u32 = 0x0201_3f05;
    const SCENE_BATTLE: u32 = super::SCENE_BATTLE;
    /// The printer's typing state.
    const PRINTER_TYPING: u32 = 0x0200_e19d;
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
    /// The ARM7 backup server's wait-for-ready, and the cap on its
    /// pre-poll delay (one tick, not zero, as for EXE OSS).
    const ARM7_FLASH_WAIT: u32 = 0x0380_272c;
    const FLASH_DELAY_CAP: u32 = 1;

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

    type Trap = (u32, Box<dyn FnMut(&mut Nds)>);

    impl Layout {
        /// One console's walk. `row` is the WaveBattle menu row both
        /// consoles pick (mode * 2 + subtype).
        fn traps(&'static self, host: bool, row: u16, seeds: [[u32; 4]; 2]) -> Vec<Trap> {
            let code = &self.code;
            let ram = &self.ram;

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
                            if scene == SCENE_LOGO {
                                nds.write16(ram.logo_delay, 0);
                            } else if scene == SCENE_TITLE {
                                nds.write16(ram.title_delay, 0);
                            }
                            if scene != SCENE_BATTLE {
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
                        if nds.read32(ram.printer_state) == PRINTER_TYPING {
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
        /// end. These stay for the pair's life. Starts and outcomes are
        /// console 0's reports (console 0 is the host, player 0); the
        /// match end comes from both and the store dedups it. `fired` is
        /// this console's latch the walk runs until.
        fn lifecycle_traps(
            &'static self,
            host: bool,
            events: &tango_match::telemetry::EventSink,
            fired: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ) -> Vec<Trap> {
            let ram = &self.ram;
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
                        use tango_match::telemetry::Outcome;
                        let Some(sink) = &outcome_sink else { return };
                        if nds.reg(BATTLE_REG) != ram.battle || nds.read32(ram.scene) != SCENE_BATTLE {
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
                        if nds.reg(reg) == ram.battle && nds.read32(ram.scene) == SCENE_BATTLE {
                            end_sink.match_ended();
                        }
                    }),
                ));
            }
            traps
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

        /// Run both consoles from power-on to the first round's start.
        pub fn walk(
            &'static self,
            link: &mut Link,
            match_type: (u8, u8),
            rng_seed: [u8; 16],
            events: &tango_match::telemetry::EventSink,
            cancel: Option<&std::sync::atomic::AtomicBool>,
        ) -> Result<(), tango_match::Error> {
            let row = (match_type.0 as u16) * 2 + match_type.1 as u16;
            let fired = [
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            ];
            for seat in 0..2 {
                let host = seat == 0;
                let mut traps = self.traps(host, row, console_rng_seeds(&rng_seed, seat));
                traps.extend(self.lifecycle_traps(host, events, fired[seat].clone()));
                link.console(seat).set_traps(traps);
                link.console(seat).set_traps7(Self::traps7());
            }

            let mut frames = 0;
            let both = || fired.iter().all(|f| f.load(std::sync::atomic::Ordering::Relaxed));
            while !both() {
                if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                    return Err(tango_match::Error::Cancelled);
                }
                if frames >= BUDGET {
                    log::warn!(
                        "{} priming: no round start after {frames} frames (connected={}, scenes {:#010x}/{:#010x}, \
                         comm screens {:#04x}.{:#04x}/{:#04x}.{:#04x}, link {:#04x}.{:#04x}/{:#04x}.{:#04x})",
                        self.tag,
                        link.connected(),
                        link.console(0).read32(self.ram.scene),
                        link.console(1).read32(self.ram.scene),
                        comm_word(link.console(0), COMM_SCREEN),
                        comm_word(link.console(0), COMM_STEP),
                        comm_word(link.console(1), COMM_SCREEN),
                        comm_word(link.console(1), COMM_STEP),
                        link.console(0).read8(self.ram.link_state),
                        link.console(0).read8(self.ram.link_step),
                        link.console(1).read8(self.ram.link_state),
                        link.console(1).read8(self.ram.link_step),
                    );
                    return Err(tango_match::Error::PrimeTimeout(frames));
                }
                link.tick([HostInput::default(); 2]);
                frames += 1;
            }
            let connected = [0, 1].map(|seat| link.console(seat).read8(self.ram.link_state) == LINK_CONNECTED);
            // Retire the walk, keeping the lifecycle set: ov8 now sits on
            // the title's, field's and comm module's addresses.
            for seat in 0..2 {
                link.console(seat)
                    .set_traps(self.lifecycle_traps(seat == 0, events, fired[seat].clone()));
                link.console(seat).set_traps7(Vec::new());
            }
            log::info!(
                "{} priming: match type {match_type:?} (row {row}), round 1 after {frames} frames, link {connected:?}",
                self.tag
            );
            Ok(())
        }
    }

    /// A comm screen object field, for the stall log. The object is heap
    /// allocated but sits at the same address on every run seen.
    fn comm_word(nds: &mut Nds, field: u32) -> u8 {
        const COMM_OBJECT: u32 = 0x021a_f730;
        nds.read8(COMM_OBJECT + field)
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
