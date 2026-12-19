//! What each sim version's game half runs.

/// What a game half (sim version) runs: the version a pair was armed
/// with, live or a recording's.
#[derive(Clone, Copy, Default)]
pub(crate) struct Rules {
    /// The direct input feed ([`priming::feed`]).
    pub(super) direct: bool,
    /// The Wi-Fi battle's Custom Screen timer (`CodeOffsets::wifi_timer`).
    pub(super) wifi_timer: bool,
    /// The whole-pair feed on every build whose sites are known, not
    /// only on two RJ US consoles ([`priming::Layout::whole_pair`]).
    pub(super) whole_all: bool,
    /// Both consoles on the same DS frame in every battle phase: the
    /// wireless library's periodic one-line frame stretch dropped
    /// ([`priming::Layout::steady_frame_traps7`]), each round's first
    /// Custom Screen opened on both together
    /// ([`priming::Layout::round_open_hold`]), and the pair's battle
    /// steps put on the same vblank outside fighting too
    /// ([`priming::Layout::align`]).
    pub(super) aligned: bool,
    /// The longest ARM9 slice ahead of the ARM7, in system cycles
    /// ([`melonds::Nds::set_max_slice_cycles`]).
    pub(super) slice: u32,
    /// Both pad objects cleared at each round's start
    /// ([`priming::Layout::feed_traps`]): the consoles may run a
    /// different number of battle frames between rounds (the round
    /// opening's who-goes-first handshake rides the wireless link), and
    /// the pad objects' key-repeat phase counts every one of them.
    pub(super) pad_reset: bool,
    /// Whole records fed in each round's opening (battle state 0) too,
    /// not only while fighting: its who-goes-first handshake waits on
    /// the slots' flags and RNG words, which DataSharing can bring a
    /// frame apart on the two consoles; fed, both see them on the same
    /// frame and start the round together.
    pub(super) opening_whole: bool,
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
    pub(super) set_lockstep: bool,
}

impl Rules {
    /// The versions this build still runs; `None` for the rest.
    pub(super) fn of(sim: u16) -> Option<Rules> {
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
