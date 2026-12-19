//! The steps around each tick: before it, the live record each console is
//! about to make; after it, the staged records and decisions, into both.

use sango_backend_melonds::Link;
use sango_match::HostInput;

use super::consts::{FRAME_INTERVAL, FRAME_VBLANKS, GAME_PAD_MASK};
use super::feed;
use super::layouts::Layout;

impl Layout {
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
    pub(super) fn stage_live(lays: [&'static Layout; 2], whole: bool, link: &mut Link, inputs: [HostInput; 2]) {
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

    /// The between-ticks step: stage each console's newest record
    /// into both, hand decisions across, and decide from fresh
    /// records the frame each console runs next. A function of RAM
    /// alone.
    pub(super) fn stage_records(lays: [&'static Layout; 2], whole: bool, aligned: bool, link: &mut Link) {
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
}
