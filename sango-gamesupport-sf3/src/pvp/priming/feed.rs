//! The direct input feed.
//!
//! The game sends each battle frame's record (its pad, among other
//! things) through WM DataSharing, whose four-deep ring holds every
//! record until the whole set is committed: a press reaches the
//! battle three battle frames after it was made, on both consoles.
//! Tango runs both consoles in one place, so the pair can skip the
//! ring: after every tick, each console's newest record is staged
//! into both consoles' RAM, and at the end of a battle frame the two
//! slots' pads are taken from the staging instead. Everything else
//! in the slots (the RNG words, the flags) and every other packet
//! still go through DataSharing, which keeps running.
//! `docs/input_delay.md` in sango has the mapping.
//!
//! The slots are indexed by wireless aid (the host's is slot 0), as
//! DataSharing files them: not by battle side, which the host may
//! play either of.
//!
//! Frames are numbered by counting a console's own feeds since the
//! round started (`epoch << 16 | count`), which both consoles do in
//! step; a record is stamped with the frame after the one that made
//! it. Frame `c` ideally takes records `c` (made on frame `c - 1`,
//! the battle loop's own minimum). How far apart the two consoles
//! run decides whether those exist in time: a tick apart (the
//! usual), both do; a whole frame apart (some pairs, all match
//! long), the other console makes its record `c` in the very tick
//! the leading one runs frame `c`, so the step before each tick
//! stages that record from the tick's input as well (the live
//! record), and the leader takes it; further apart, only the other's
//! record `c - 1` is there. Around a round's opening they drift up to
//! two frames.
//! So each frame is **decided** once, for both consoles, per slot:
//!
//! - the between-ticks step decides frame `c` from records `c` as
//!   soon as both are staged;
//! - a console reaching a frame nobody decided decides it itself,
//!   each slot from its freshest staged record (`c` or `c - 1`), or
//!   keeps the DataSharing pads when a slot has neither, and the
//!   step hands that decision to the other console before it gets
//!   there. Two consoles reaching it in the same tick decide from
//!   identical staging, so they decide alike.
//!
//! A slot never goes back to an older record than the frame before
//! took, and when it moves on by more than one, the records it
//! skips are OR-ed in, so a short tap is never lost. Both consoles
//! always apply the same decision to the same frame.
//!
//! A whole pair (sim version 5; RJ US only before 9) goes one frame further: frame
//! `c` takes each slot's pad from record `c + 1`, the pad its console
//! reads on frame `c` itself. Only the live record has it, in the
//! tick that console runs frame `c`, so a whole pair decides only
//! when a console reaches the frame, never between ticks. The pair
//! alignment keeps both consoles on the same ticks while fighting,
//! so both get the other's pad too; a slot whose console runs `c` on
//! another tick falls back to records `c` / `c - 1` as above. The
//! flags and RNG words stay record `c`'s.
//!
//! The staging lives in the consoles, so captures carry it and the
//! between-ticks step stays a pure function of the pair's state.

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
