//! Checking a pair's two consoles against each other.
//!
//! Each PC of a match runs both consoles, from the same inputs, so the
//! PC-against-PC desync check compares two copies of the same pair: when
//! the pair itself splits (player 1's console and player 2's console
//! play out two different fights), both PCs split the same way, their
//! hashes still agree, and that check sees nothing. This one compares
//! the two consoles of one pair: per battle frame, what each console saw
//! of the fight at the frame's start ([`ConsoleView`]), paired up by the
//! game's own frame number. Each console reports a frame once, on
//! whatever tick it runs it, so the two reports of a frame can come
//! ticks apart.
//!
//! Fed with confirmed views only (a live session's
//! [`Store::take_views_through`](crate::telemetry::Store::take_views_through)
//! at its confirmed boundary, or a playback's), so nothing it compares is
//! ever rolled back.

use crate::telemetry::ConsoleView;

/// A frame's views kept waiting for the other console's, at most this
/// far (in frames) behind both consoles' newest: a console that skipped
/// the frame (it was not in a battle step the other was in, say) will
/// never report it.
pub const SPLIT_LAG: u32 = 16;
/// At most this many frames wait for their other half; the oldest go
/// first (a console that stopped reporting altogether).
pub const SPLIT_PENDING: usize = 64;

/// One frame the two consoles saw differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    /// The tick the second of the two views came on: when the split
    /// showed.
    pub tick: u32,
    /// Each console's tick for the frame (0 is player 1's console).
    pub ticks: [u32; 2],
    /// The game's frame number ([`ConsoleView::frame`]).
    pub frame: u32,
    /// Each console's view ([`ConsoleView::view`]).
    pub views: [u64; 2],
}

impl Split {
    /// The round, for Star Force 3's frame numbering (`round << 16 |
    /// frame`).
    pub fn round(&self) -> u32 {
        self.frame >> 16
    }

    /// The frame within the round, for the same numbering.
    pub fn frame_in_round(&self) -> u32 {
        self.frame & 0xffff
    }
}

/// The two consoles' views of each frame, matched up by frame number.
#[derive(Default)]
pub struct SplitCheck {
    /// Frames one console has reported and the other not yet: per
    /// console, its tick and view.
    pending: std::collections::BTreeMap<u32, [Option<(u32, u64)>; 2]>,
    /// The newest frame each console has reported.
    newest: [Option<u32>; 2],
    /// Frames both consoles reported, and how many of them differed.
    pub compared: u32,
    pub differed: u32,
    /// Frames only one console reported, given up on.
    pub unmatched: u32,
    /// The first frame that differed.
    pub first: Option<Split>,
}

impl SplitCheck {
    /// Take in confirmed views, `(tick, view)` in tick order; every frame
    /// both consoles have now reported is compared. Returns the frames
    /// that differed.
    pub fn take(&mut self, views: impl IntoIterator<Item = (u32, ConsoleView)>) -> Vec<Split> {
        let mut bad = Vec::new();
        for (tick, v) in views {
            let seat = (v.seat & 1) as usize;
            self.newest[seat] = Some(self.newest[seat].map_or(v.frame, |n| n.max(v.frame)));
            let entry = self.pending.entry(v.frame).or_default();
            entry[seat] = Some((tick, v.view));
            if let [Some((t0, v0)), Some((t1, v1))] = *entry {
                self.pending.remove(&v.frame);
                self.compared += 1;
                if v0 != v1 {
                    let split = Split {
                        tick: t0.max(t1),
                        ticks: [t0, t1],
                        frame: v.frame,
                        views: [v0, v1],
                    };
                    self.differed += 1;
                    self.first.get_or_insert(split);
                    bad.push(split);
                }
            }
        }
        // A frame well behind both consoles' newest will never get its
        // other half. Frame numbers order across rounds (the round is in
        // the high half), so a round change carries the old round's
        // leftovers out once both consoles are in the new one.
        if let [Some(a), Some(b)] = self.newest {
            let horizon = a.min(b).saturating_sub(SPLIT_LAG);
            let keep = self.pending.split_off(&horizon);
            self.unmatched += self.pending.len() as u32;
            self.pending = keep;
        }
        while self.pending.len() > SPLIT_PENDING {
            self.pending.pop_first();
            self.unmatched += 1;
        }
        bad
    }

    /// Frames still waiting for the other console's view.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(tick: u32, seat: u8, frame: u32, view: u64) -> (u32, ConsoleView) {
        (tick, ConsoleView { seat, frame, view })
    }

    const R1: u32 = 1 << 16;
    const R2: u32 = 2 << 16;

    #[test]
    fn equal_views_match_whichever_console_is_first() {
        let mut c = SplitCheck::default();
        // Console 0 a tick ahead, then console 1 ahead, then both in one
        // batch.
        assert!(c.take([v(10, 0, R1 | 1, 7)]).is_empty());
        assert!(c.take([v(11, 1, R1 | 1, 7), v(11, 1, R1 | 2, 8)]).is_empty());
        assert!(c.take([v(12, 0, R1 | 2, 8), v(12, 0, R1 | 3, 9), v(12, 1, R1 | 3, 9)]).is_empty());
        assert_eq!((c.compared, c.differed, c.unmatched, c.first), (3, 0, 0, None));
        assert_eq!(c.pending(), 0);
    }

    #[test]
    fn a_difference_is_reported_per_frame_with_both_views() {
        let mut c = SplitCheck::default();
        assert!(c.take([v(20, 0, R2 | 5, 1), v(20, 1, R2 | 5, 1)]).is_empty());
        let bad = c.take([v(21, 0, R2 | 6, 0x0001_0250_0000_0348), v(22, 1, R2 | 6, 0x0001_0250_0000_0300)]);
        assert_eq!(
            bad,
            vec![Split {
                tick: 22,
                ticks: [21, 22],
                frame: R2 | 6,
                views: [0x0001_0250_0000_0348, 0x0001_0250_0000_0300],
            }]
        );
        assert_eq!((bad[0].round(), bad[0].frame_in_round()), (2, 6));
        // Later frames that differ count, the first stays the first.
        assert_eq!(c.take([v(23, 1, R2 | 7, 3), v(23, 0, R2 | 7, 4)]).len(), 1);
        assert_eq!((c.compared, c.differed), (3, 2));
        assert_eq!(c.first.map(|s| s.frame), Some(R2 | 6));
    }

    #[test]
    fn a_frame_only_one_console_reported_is_given_up() {
        let mut c = SplitCheck::default();
        // Console 1 never reports frame 3.
        assert!(c.take([v(1, 0, R1 | 3, 1)]).is_empty());
        assert!(c.take([v(2, 1, R1 | 4, 1), v(2, 0, R1 | 4, 1)]).is_empty());
        assert_eq!(c.pending(), 1);
        // Kept while it is within the lag of both consoles' newest ...
        let both = |f: u32, t: u32| [v(t, 0, R1 | f, 1), v(t, 1, R1 | f, 1)];
        for f in 5..=3 + SPLIT_LAG {
            assert!(c.take(both(f, f)).is_empty());
        }
        assert_eq!((c.pending(), c.unmatched), (1, 0));
        // ... and dropped once it falls behind.
        assert!(c.take(both(4 + SPLIT_LAG, 99)).is_empty());
        assert_eq!((c.pending(), c.unmatched), (0, 1));
        assert_eq!(c.differed, 0);
    }

    #[test]
    fn a_console_that_stops_reporting_leaves_a_bounded_queue() {
        let mut c = SplitCheck::default();
        for f in 1..=200 {
            assert!(c.take([v(f, 0, R1 | f, 1)]).is_empty());
        }
        assert_eq!(c.pending(), SPLIT_PENDING);
        assert_eq!(c.unmatched, 200 - SPLIT_PENDING as u32);
    }

    #[test]
    fn a_round_change_carries_the_old_rounds_leftovers_out() {
        let mut c = SplitCheck::default();
        // Round 1 ends at frame 900 on console 0; console 1's last report
        // of it was frame 899, and its frame 900 never comes.
        assert!(c.take([v(1, 0, R1 | 899, 1), v(1, 1, R1 | 899, 1), v(2, 0, R1 | 900, 1)]).is_empty());
        // Console 0 is into round 2 first: the leftover waits, since
        // console 1 is still in round 1 ...
        assert!(c.take([v(5, 0, R2 | 1, 2)]).is_empty());
        assert_eq!((c.pending(), c.unmatched), (2, 0));
        // ... until console 1 is in round 2 too. Round 2's frame 1
        // matches across the round change, and frame 900 goes.
        assert!(c.take([v(6, 1, R2 | 1, 2)]).is_empty());
        for f in 2..=SPLIT_LAG + 1 {
            assert!(c.take([v(6 + f, 0, R2 | f, 2), v(6 + f, 1, R2 | f, 2)]).is_empty());
        }
        assert_eq!((c.pending(), c.unmatched), (0, 1));
        assert_eq!((c.compared, c.differed), (2 + SPLIT_LAG, 0));
    }
}
