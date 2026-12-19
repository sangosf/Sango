//! The feed's traps, its installation on a pair, and its counters.

use sango_backend_melonds::{Link, Nds};
use sango_match::HostInput;

use super::consts::{
    BATTLE_OPENING, BATTLE_REG_ROUND_START, FIGHTING, FIGHTING_AFTER, FRAME_INTERVAL, FRAME_VBLANKS, GAME_PAD_MASK,
};
use super::feed;
use super::layouts::{layout_of, Gate, Layout};
use super::traps::{merge, Trap};
use super::Rules;

impl Layout {
    /// The feed's traps: the feed itself, and the round start that
    /// opens a new epoch; with `whole` (both builds of the pair ported,
    /// [`Layout::whole_pair`]) also the whole-record fill and the open
    /// frame gate; the rest by the sim's `rules`. Not merged; callers
    /// merge.
    pub(super) fn feed_traps(&'static self, whole: bool, rules: Rules) -> Vec<Trap> {
        let Rules {
            pad_reset,
            opening_whole,
            set_lockstep,
            ..
        } = rules;
        let mut traps: Vec<Trap> = vec![self.round_start_trap(pad_reset), self.pad_feed_trap(whole)];
        if whole {
            traps.push(self.frame_pace_trap(set_lockstep));
            traps.push(self.slot_fill_trap(opening_whole));
            traps.push(self.pad_refresh_trap());
            if let Some(check) = self.code.link_check {
                traps.push(self.link_check_trap(check));
            }
            traps.push(self.frame_gate_trap(set_lockstep));
        }
        traps
    }

    /// The round start: a new epoch on the feed's own stamp, and with
    /// `pad_reset` both pad objects cleared.
    fn round_start_trap(&'static self, pad_reset: bool) -> Trap {
        let ram = &self.ram;
        let stage = ram.feed_stage;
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
        )
    }

    /// The feed itself, at the pad feed: the pads' frame applied
    /// (unless `whole`, where the slot fill does it), and the stamp
    /// counted on.
    fn pad_feed_trap(&'static self, whole: bool) -> Trap {
        let ram = &self.ram;
        let scene_battle = self.scenes.battle;
        let stage = ram.feed_stage;
        let g = self.code.pad_feed;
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
        )
    }

    /// The frame pacing (a whole pair's): the alignment's advance,
    /// delays and, with `set_lockstep`, held frames.
    fn frame_pace_trap(&'static self, set_lockstep: bool) -> Trap {
        let ram = &self.ram;
        let stage = ram.feed_stage;
        let pace = self.code.frame_pace.unwrap();
        let scene = ram.scene;
        (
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
        )
    }

    /// The whole-record fill (a whole pair's): the frame applied, whole
    /// while fighting (and, with `opening_whole`, in a round's opening).
    fn slot_fill_trap(&'static self, opening_whole: bool) -> Trap {
        let ram = &self.ram;
        let scene_battle = self.scenes.battle;
        let stage = ram.feed_stage;
        let fill = self.code.slot_fill.unwrap();
        (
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
        )
    }

    /// The pad refresh's return (a whole pair's): the pad read noted
    /// for `stage_live`.
    fn pad_refresh_trap(&'static self) -> Trap {
        let ram = &self.ram;
        let scene_battle = self.scenes.battle;
        let stage = ram.feed_stage;
        let refresh = self.code.pad_refresh_ret;
        let held = ram.pressed - 2;
        (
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
        )
    }

    /// The link check `check` (a whole pair's, where the build has
    /// one): passed while fighting, under [`super::LINK_GUARD`].
    fn link_check_trap(&'static self, check: Gate) -> Trap {
        let stage = self.ram.feed_stage;
        (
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
        )
    }

    /// The frame gate (a whole pair's): with `set_lockstep` a frame
    /// waits for its DataSharing set, before that the alignment's
    /// held frames.
    fn frame_gate_trap(&'static self, set_lockstep: bool) -> Trap {
        let stage = self.ram.feed_stage;
        let scene = self.ram.scene;
        let gate = self.code.frame_gate.unwrap();
        (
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
        )
    }

    /// Whether this console is in a round's fighting part with the
    /// direct feed established: the battle scene, a round running, its
    /// Custom Screen closed, and some frames into the round. Then its
    /// frames take their records from the feed; before sim 14 the
    /// outer loop also ran a game frame on every due vblank instead of
    /// waiting for a data set.
    pub(super) fn fighting(&self, nds: &mut Nds) -> bool {
        nds.read32(self.ram.scene) == self.scenes.battle
            && nds.read8(self.ram.battle) == super::BATTLE_ROUND
            && nds.read8(self.ram.battle + super::battle::CUSTOM) == FIGHTING
            && nds.read32(self.ram.feed_stage + feed::OWN) & 0xffff >= FIGHTING_AFTER
    }

    /// Install the feed on a fresh pair: the between-ticks step and
    /// the traps (which the walk re-installs with its own sets), with
    /// the timer's when the sim's `rules` run it.
    pub(crate) fn arm_feed(&'static self, link: &mut Link, rules: Rules) {
        let Rules {
            wifi_timer,
            whole_all,
            aligned,
            ..
        } = rules;
        let lays = self.pair(link);
        let whole = Self::whole_pair(lays, whole_all);
        link.set_post_tick(Some(Box::new(move |link: &mut Link| {
            Self::stage_records(lays, whole, aligned, link)
        })));
        link.set_pre_tick(Some(Box::new(move |link: &mut Link, inputs: [HostInput; 2]| {
            Self::stage_live(lays, whole, link, inputs)
        })));
        for seat in 0..2 {
            let mut traps = lays[seat].feed_traps(whole, rules);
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
