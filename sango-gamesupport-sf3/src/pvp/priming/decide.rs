//! How the feed decides a frame: from this console's staging, applied to
//! the battle's slots, and held in the staging for the other console.

use sango_backend_melonds::Nds;

use super::feed;
use super::layouts::{Layout, US_RJ};

/// One frame's decision: the frame, the slots' records (pad, flags,
/// RNG word; slot 0, slot 1), the mode, and each slot's record stamp
/// its pad came from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Decision {
    pub(super) stamp: u32,
    pub(super) pads: [u16; 2],
    pub(super) flags: [u32; 2],
    pub(super) rngs: [u32; 2],
    pub(super) mode: u32,
    pub(super) from: [u32; 2],
}

/// One staged record's contents.
#[derive(Clone, Copy)]
struct Staged {
    pad: u16,
    flags: u32,
    rng: u32,
}

impl Layout {
    /// Apply frame `own`'s decision (deciding it here from this
    /// console's staging if nobody has yet): the slots' pads, or with
    /// `whole` their whole records, and the counters. With `ahead`
    /// (a whole pair), each slot's pad is the one its console reads
    /// on this very frame (record `own + 1`) when it is known, as in
    /// [`Layout::choose`].
    pub(super) fn apply_frame(&self, nds: &mut Nds, own: u32, whole: bool, ahead: bool) {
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
    pub(super) fn whole_pair(lays: [&'static Layout; 2], all: bool) -> bool {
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
    pub(super) fn choose(&self, nds: &mut Nds, c: u32, fresh_only: bool, ahead: bool) -> Option<Decision> {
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

    pub(super) fn read_decision(&self, nds: &mut Nds, stamp: u32) -> Option<Decision> {
        let d = self.read_decision_slot(nds, (stamp & 0xffff) % feed::DECISION_DEPTH)?;
        (d.stamp == stamp).then_some(d)
    }

    pub(super) fn read_decision_slot(&self, nds: &mut Nds, slot: u32) -> Option<Decision> {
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

    pub(super) fn write_decision(&self, nds: &mut Nds, d: Decision) {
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
}
