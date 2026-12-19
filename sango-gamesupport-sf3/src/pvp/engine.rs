//! The game's engine support: each build's registration and what it
//! runs for a match (arming, priming, spectating, telemetry).

use sango_backend_melonds::{Link, Nds};

use super::objects::{battle, player_obj, BATTLE_ROUND, CUSTOM_GAUGE_FULL, CUSTOM_OPEN};
use super::priming;
use super::rules::Rules;
use super::settings::{direct_input, long_slices};

/// The game's engine support.
pub struct Pvp {
    layout: &'static priming::Layout,
    /// Feed both players' pads straight into the battle instead of
    /// through the game's DataSharing ring ([`priming::feed`]): fixed,
    /// or `None` to follow [`set_direct_input`].
    direct_input: Option<bool>,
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
