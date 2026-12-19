//! Each build's addresses: the sites and variables the walk and the feed
//! use, and which build a console runs.

use sango_backend_melonds::Nds;

/// One build's addresses. Everything about the walk is shared; only
/// these move between builds.
pub struct Layout {
    pub(super) tag: &'static str,
    pub(crate) code: CodeOffsets,
    pub(crate) ram: RAMOffsets,
    pub(crate) scenes: Scenes,
}

/// Scene handlers (`RAMOffsets::scene`'s values, Thumb) the walk and
/// the poller key on.
pub(crate) struct Scenes {
    pub(super) logo: u32,
    pub(super) title: u32,
    pub(crate) battle: u32,
}

/// A redirect site: where the game decides, the four code bytes that
/// say the right overlay is resident there, and where to jump.
#[derive(Clone, Copy)]
pub(crate) struct Gate {
    pub(super) site: u32,
    pub(super) guard: u32,
    pub(super) target: u32,
}

impl Gate {
    /// Whether the code at the site is this gate's. Read byte-wise:
    /// most sites are only two-byte aligned (Thumb).
    pub(super) fn resident(&self, nds: &mut Nds) -> bool {
        (0..4).fold(0u32, |v, i| v | (nds.read8(self.site + i) as u32) << (8 * i)) == self.guard
    }
}

/// Sites in the ARM9's code. All Thumb.
pub(crate) struct CodeOffsets {
    /// The intro movie's skip predicate, into its `return 1`.
    pub(super) movie_skip: Gate,
    /// The title's START test, into the START-taken branch.
    pub(super) title_start: Gate,
    /// The file select's A|START test (r5 = title object), into its
    /// confirm; the row is written first.
    pub(super) file_select: Gate,
    /// The NEW GAME / CONTINUE test, into its confirm. The confirm
    /// indexes its table with r4, the cursor loaded before the test,
    /// so the register is set as well as the cursor.
    pub(super) continue_: Gate,
    /// The field subscreen's widget hit-test call (r5 = subscreen),
    /// into the dispatch of a hit, with the Menu widget's code in r1.
    pub(super) field_menu_button: Gate,
    /// The field menu's A test (r4 = menu), into the A branch, with
    /// the cursor on NETWORK.
    pub(super) field_menu_network: Gate,
    /// The comm module's screens, each at its `beq` after the A test
    /// (so the event-bit index the confirm uses is already in r1),
    /// into the confirm; the cursor halfword is at obj + 0x84.
    pub(super) net_top: Gate,
    pub(super) ds_wireless: Gate,
    pub(super) host_client: Gate,
    pub(super) client_list: Gate,
    pub(super) modes: Gate,

    /// The main loop's game frame, just after the pad refresh call.
    pub(super) pad_refresh_ret: u32,
    /// The generic state runner, just after it calls a state: where
    /// the printer's delay is cleared while it is typing.
    pub(super) runner_after_call: u32,
    /// The printer's typing state function (Thumb), as
    /// `RAMOffsets::printer_state` holds it.
    pub(super) printer_typing: u32,

    /// Battle round init, just after `state = 1` (r5 = battle).
    pub(super) round_start: u32,
    /// Round decided, where every outcome path joins (r4 = battle).
    pub(super) round_outcome: u32,
    /// The match decided: just after either of the two `state = 3`
    /// stores, the post-match prompts about to open. Each with the
    /// register holding the battle object there. The first is the
    /// results path a decided set takes (a KO); the second is the
    /// early one a draw (the judge at the turn limit with equal HP)
    /// and the comm battle's own skip take.
    pub(super) match_end: [(u32, u32); 2],
    /// A battle card was just taken from a hand: in Mega Man's action
    /// handler, the `beq` after the take-card call (`0x02136aac` on RJ
    /// US) returned nonzero. The trap sits on the next instruction
    /// (`site + 2`), with r4 = the player object, whose `cardAttack`
    /// now holds the card (see [`Layout::card_use_trap`]).
    pub(super) card_use: Gate,
    /// The battle frame's end (`r0` = battle): the two slots' pads
    /// are fed to the players here, then this console's record is
    /// stored. The direct feed's site ([`feed`]).
    pub(super) pad_feed: Gate,
    /// The battle step just after it copied both slots from the comm
    /// layer and before RNG1 is reseeded from them (r4 = battle): where
    /// the feed writes whole records. `None` on a build not ported yet,
    /// which keeps the pads-only feed (every build but RJ US before
    /// sim version 9).
    pub(super) slot_fill: Option<Gate>,
    /// The outer loop's test of the wireless receive step's result
    /// (`cmp r0, #0`): a game frame runs only when it is nonzero. The
    /// feed opens it while fighting. `None` as above.
    pub(super) frame_gate: Option<u32>,
    /// The frame pacing check (r0 = the scene object): whether a game
    /// frame is due on this vblank. The alignment makes a trailing
    /// console due a vblank early here. `None` as above.
    pub(super) frame_pace: Option<u32>,
    /// The battle's link check result test (`cmp r0, #0`, then `beq`
    /// to the pass path): the check (`0x02024f4c`) fails at once when
    /// DataSharing hands a set without one console (connected count
    /// 1), which the open frame gate exposes, and the battle goes to
    /// state 5 (link lost). The feed passes it while fighting. `None`
    /// as above.
    pub(super) link_check: Option<Gate>,
    /// Battle state 0's handler in the battle's state machine
    /// (`RAMOffsets::machine`), as the machine stores it (Thumb). Its
    /// step 2 (machine + 0x148) opens a round's first Custom Screen.
    /// `None` as above.
    pub(super) round_open: Option<u32>,
    /// The Wi-Fi battle's Custom Screen timer: the three
    /// `bl <is Wi-Fi>` calls in its start (sets 120 s), its count and
    /// draw (every Custom Screen update) and its time-up test (which
    /// presses OK at 0). Each is skipped with r0 = 1, so the timer runs
    /// in this local wireless battle as it does over Wi-Fi. The rest of
    /// the game's Wi-Fi checks stay as they are. RE notes
    /// `docs/wifi_timer.md`.
    pub(super) wifi_timer: [Gate; 3],
}

/// The game's own variables in main RAM.
pub(crate) struct RAMOffsets {
    /// Scene handler, the engine's top-level state.
    pub(crate) scene: u32,
    /// Newly-pressed pad halfword.
    pub(super) pressed: u32,
    /// Message printer flag byte: 0x20 waiting for a confirm, 0x04 a
    /// choice open.
    pub(super) printer_flags: u32,
    /// The printer's state runner: its current state function, and
    /// its delay.
    pub(super) printer_state: u32,
    pub(super) printer_delay: u32,
    /// The logo and title runners' delays.
    pub(super) logo_delay: u32,
    pub(super) title_delay: u32,
    /// Both screens' fade durations.
    pub(super) fade_durations: [u32; 2],
    /// The two RNG streams (xorshift128, four words each).
    pub(super) rngs: [u32; 2],
    /// Comm manager link state (0x0b connected) and protocol step.
    pub(super) link_state: u32,
    pub(super) link_step: u32,
    /// Battle state object (ov8): byte 0 the battle state.
    pub(crate) battle: u32,
    /// Player object table: two pointers.
    pub(crate) players: u32,
    /// The battle's state machine (`players - 0xc`): + 0 the state
    /// handler, + 0xa a frame delay it waits out before running it,
    /// + 0x148 the handler's step.
    pub(super) machine: u32,
    /// The battle's turn (u8, Custom Screen object +0x1e): up by one
    /// each time the Custom Screen opens (RE notes
    /// docs/turn_banner.md).
    pub(crate) turn: u32,
    /// The direct feed's staging ([`feed`]): one of the comm layer's
    /// per-console records the game never uses (it has eight, a
    /// Wave Battle uses the first two).
    pub(crate) feed_stage: u32,
    /// This console's wireless aid (0 the host), the comm layer's
    /// first byte: the slot its record goes in.
    pub(super) comm_aid: u32,
    /// The two battle sides' pad objects (ov8), fed from the slots
    /// at each battle frame's end (`0x020086b8`, RE notes
    /// docs/battle_input.md): held / pressed / released, and three
    /// key-repeat sets of 15 bytes from +0x1c (13 per-key counters,
    /// then a free-running phase byte at +0xd).
    pub(super) pads: [u32; 2],
    /// The comm screen object, for the stall log only. It is heap
    /// allocated but sits at the same address on every run seen.
    pub(super) comm_object: u32,
    /// The Custom Gauge, a u32 (ov8 data, battle object + 0x584c US /
    /// + 0x5644 JP) that counts up to 0x4000, when the Custom Screen
    /// may be opened (its test, RJ US `0x021456f0`, called from the
    /// L/R check `0x0212cbc0`; RE notes docs/wireless_netcode.md).
    pub(crate) custom_gauge: u32,
    /// The Noise object: + 8 this console's own player's Noise, in
    /// tenths of a percent (3317 is 331.7%; RE notes
    /// docs/noise_decay.md).
    pub(crate) noise_object: u32,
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
