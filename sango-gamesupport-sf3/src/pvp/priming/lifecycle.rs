//! The standing lifecycle set (round start and outcome, match end, card
//! uses) and the consoles' views of the fight.

use sango_backend_melonds::Nds;

use super::consts::{BATTLE_REG, BATTLE_REG_ROUND_START, CARD_USE_PLAYER_REG};
use super::feed;
use super::layouts::Layout;
use super::traps::Trap;

impl Layout {
    /// The standing lifecycle set: round start, round outcome, match
    /// end, card uses. These stay for the pair's life. Starts and
    /// outcomes are console 0's reports (console 0 is the host, player
    /// 0); the match end comes from both and the store dedups it; card
    /// uses come from both, each for its own player. `fired` is
    /// this console's latch the walk runs until.
    pub(super) fn lifecycle_traps(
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
    /// each other ([`sango_match::pair_check::SplitCheck`]): both players'
    /// lane and HP, in absolute player order (player 1's, the host's,
    /// first), with the frame's feed stamp, which both consoles give
    /// the same frame. Rides the whole pair's slot fill (the battle
    /// step, before the players move), which the feed already traps:
    /// a trapped address starts its own compiled block under the JIT,
    /// so a new one could change the run. Reads only, and only while
    /// the sink wants views. Not merged; callers merge.
    pub(super) fn step_view_trap(&'static self, seat: usize, sink: sango_match::telemetry::EventSink) -> Trap {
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
}
