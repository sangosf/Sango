//! The pair's alignment: each round's first Custom Screen opened on both
//! consoles together, and their battle frames run on the same ticks.

use sango_backend_melonds::Link;

use super::consts::{ALIGN_MAX, ALIGN_STABLE};
use super::feed;
use super::layouts::Layout;

impl Layout {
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
    pub(super) fn round_open_hold(lays: [&'static Layout; 2], link: &mut Link) {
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
    pub(super) fn align(lays: [&'static Layout; 2], aligned: bool, link: &mut Link) {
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
}
