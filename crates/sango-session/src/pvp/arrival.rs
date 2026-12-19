//! When the peer's inputs normally arrive, so the drive loop can tell an
//! input that is a little late (lost datagrams: the next one carries the
//! whole unacked window, so the gap becomes a deeper rollback) from a link
//! that has stopped delivering (hold).
//!
//! The measure is the lead: how many ticks our input leads the peer's
//! newest one. With the clock sync lining both PCs up, the peer's input for
//! a tick lands a one-way trip after ours is made, so on the ticks its
//! inputs come in the lead is the one-way delay in ticks. During a run of
//! lost datagrams no input comes in, so nothing is learnt and the baseline
//! can't creep up during an outage; the first datagram through brings the
//! lead straight back to normal.
//!
//! A peer that runs behind in wall time (a slow PC, or one that just held)
//! inflates our lead by the ticks it trails, and that is not lateness in
//! flight. The peer reports its own lead with every input, and the sample
//! is the mean of the two: the offset cancels out of it (it adds to one and
//! takes from the other), and both PCs learn the same value, the round trip
//! in ticks over two. Kept in half ticks, so both sides round it alike and
//! hold after the same number of late ticks: a side that held one tick
//! later than the other in an outage would come out of it a tick ahead.
//! The offset gets its own rule (see [`Hold::Offset`]).

use super::{GUESS_AHEAD_CAP, GUESS_AHEAD_CEILING, LATE_HOLD_TICKS};

/// Arrival ticks the median is taken over: about two seconds.
const WINDOW: usize = 120;
/// Arrival ticks before the baseline counts (about half a second); the
/// plain [`GUESS_AHEAD_CAP`] rule applies until then.
const MIN_SAMPLES: usize = 30;
/// Arrivals whose skew is further from zero than this teach nothing: the
/// two leads are not both fresh (the peer is missing our inputs, so the
/// lead it reports grows by a tick a tick), or the PCs are far apart. Both
/// sides skip the same arrivals, so they still learn alike.
const SKEW_LEARN_MAX: i32 = 12;
/// The offset rule reads the smallest skew of this many arrivals in a row:
/// as a gap ends the two sides' leads come down at different moments (each
/// side's backlog lands a one-way trip apart), and the skew swings for a
/// few arrivals without either PC being behind.
const OFFSET_ARRIVALS: usize = 8;
/// Sample values (half ticks) the histogram tells apart; a larger one
/// counts as the last.
const BUCKETS: usize = 128;
/// The most wall-time offset, in ticks, the offset rule lets stand. Half a
/// route's asymmetry reads as offset too (the skew is twice the offset plus
/// the difference of the two one-way delays): this lets 100 ms of it pass.
const OFFSET_TOLERANCE: u32 = 3;

/// Which rule says to hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hold {
    /// The guess is within every rule.
    No,
    /// The peer's inputs are later than the allowance past their normal
    /// arrival: the link has stopped delivering.
    Late,
    /// Past the plain cap while the peer is alive but not ticking.
    Idle,
    /// The peer runs behind us in wall time by more than
    /// [`OFFSET_TOLERANCE`]. Held even while the peer's inputs are buffered:
    /// they arrive, and the offset closes a tick per tick held.
    Offset,
    /// The clock sync's tick phase says we run a whole tick ahead of the
    /// peer (a hold on one side a tick longer than on the other): one tick,
    /// like [`Hold::Offset`]. The phase governor only trims a quarter of a
    /// percent, about seven seconds a tick, and the throttler leaves a lead
    /// inside the frame delay alone.
    Phase,
}

/// The peer's normal arrival, and the skew it last arrived with.
pub(super) struct Arrival {
    ring: [u8; WINDOW],
    len: usize,
    next: usize,
    counts: [u16; BUCKETS],
    /// The skew on the last [`OFFSET_ARRIVALS`] ticks inputs arrived on
    /// (fresh, unlike the skew between arrivals, which grows with the gap),
    /// newest last.
    skews: std::collections::VecDeque<i32>,
    /// The skew and speculation balance the throttler was last given on a
    /// tick an input arrived.
    last_throttle: Option<(i32, i32)>,
}

impl Arrival {
    pub(super) fn new() -> Self {
        Self {
            ring: [0; WINDOW],
            len: 0,
            next: 0,
            counts: [0; BUCKETS],
            skews: std::collections::VecDeque::with_capacity(OFFSET_ARRIVALS),
            last_throttle: None,
        }
    }

    /// Forget everything: the route may have changed (a reconnect).
    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

    /// A tick the peer's inputs arrived on, before it advances: `lead` the
    /// ticks our input leads the peer's newest, `skew` our lead less the one
    /// the peer reported.
    pub(super) fn learn(&mut self, lead: i32, skew: i32) {
        if self.skews.len() == OFFSET_ARRIVALS {
            self.skews.pop_front();
        }
        self.skews.push_back(skew);
        if skew.abs() > SKEW_LEARN_MAX {
            return;
        }
        // Our lead plus the peer's, the mean lead in half ticks.
        let s = (2 * lead - skew).clamp(0, BUCKETS as i32 - 1) as usize;
        if self.len == WINDOW {
            self.counts[self.ring[self.next] as usize] -= 1;
        } else {
            self.len += 1;
        }
        self.ring[self.next] = s as u8;
        self.counts[s] += 1;
        self.next = (self.next + 1) % WINDOW;
    }

    /// The median mean lead on arrival ticks, in half ticks, once enough
    /// are in.
    pub(super) fn baseline_x2(&self) -> Option<u32> {
        if self.len < MIN_SAMPLES {
            return None;
        }
        let half = self.len.div_ceil(2);
        let mut seen = 0;
        for (v, &c) in self.counts.iter().enumerate() {
            seen += c as usize;
            if seen >= half {
                return Some(v as u32);
            }
        }
        None
    }

    /// The skew and balance the throttler should see this tick: the ones
    /// from the last arrival on a tick nothing arrived. Between arrivals the
    /// raw skew climbs one a tick with the gap, which is lateness in flight,
    /// not a lead to shave.
    pub(super) fn throttler_inputs(&mut self, arrived: bool, skew: i32, balance: i32) -> (i32, i32) {
        match self.last_throttle {
            Some(last) if !arrived => last,
            _ => {
                if arrived {
                    self.last_throttle = Some((skew, balance));
                }
                (skew, balance)
            }
        }
    }

    /// The deepest guess allowed now, in ticks past the peer's last input
    /// (as `next_speculation_depth` counts them):
    /// [`LATE_HOLD_TICKS`] past normal arrival, never under
    /// [`GUESS_AHEAD_CAP`] nor over [`GUESS_AHEAD_CEILING`].
    pub(super) fn allowed_depth(&self, present_delay: u32) -> u32 {
        self.baseline_x2().map_or(GUESS_AHEAD_CAP, |b2| {
            ((b2 + 2 + 2 * LATE_HOLD_TICKS).saturating_sub(2 * present_delay) / 2)
                .clamp(GUESS_AHEAD_CAP, GUESS_AHEAD_CEILING)
        })
    }

    /// The baseline in ticks, for the netplay log.
    pub(super) fn baseline(&self) -> Option<f32> {
        self.baseline_x2().map(|b2| b2 as f32 / 2.0)
    }

    /// The wall-time offset the last [`OFFSET_ARRIVALS`] arrivals all
    /// showed, in ticks (the peer behind us), while the baseline is known.
    fn offset(&self) -> Option<u32> {
        if self.baseline_x2().is_none() || self.skews.len() < OFFSET_ARRIVALS {
            return None;
        }
        self.skews.iter().min().map(|&skew| skew.max(0) as u32 / 2)
    }

    /// Whether to hold, and by which rule: inputs later than
    /// [`allowed_depth`](Self::allowed_depth); past the plain
    /// [`GUESS_AHEAD_CAP`] while the peer is alive but not ticking
    /// (`peer_idle`: it holds, or its PC stalled); or the peer behind us in
    /// wall time by more than [`OFFSET_TOLERANCE`]. The last two keep the two PCs
    /// within a few ticks of each other when one of them stops: the other
    /// holds with it, and a gap left behind closes by holding, rather than
    /// being left to the throttler's slow climb. A run of lost datagrams
    /// trips neither: nothing arrives during it, and the offset is read
    /// only off ticks inputs arrived on.
    pub(super) fn hold(&self, depth: u32, present_delay: u32, peer_idle: bool) -> Hold {
        if depth > self.allowed_depth(present_delay) {
            return Hold::Late;
        }
        if self.offset().is_some_and(|o| o > OFFSET_TOLERANCE) {
            return Hold::Offset;
        }
        if depth > GUESS_AHEAD_CAP && peer_idle {
            return Hold::Idle;
        }
        Hold::No
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(lead: i32) -> Arrival {
        let mut a = Arrival::new();
        for _ in 0..WINDOW {
            a.learn(lead, 0);
        }
        a
    }

    #[test]
    fn plain_cap_until_learnt() {
        let mut a = Arrival::new();
        for _ in 0..MIN_SAMPLES - 1 {
            a.learn(5, 0);
        }
        assert_eq!(a.allowed_depth(2), GUESS_AHEAD_CAP);
        assert_eq!(a.hold(GUESS_AHEAD_CAP + 1, 2, false), Hold::Late);
        a.learn(5, 0);
        assert_eq!(a.allowed_depth(2), 19);
    }

    #[test]
    fn allowed_depth_follows_arrival_within_floor_and_ceiling() {
        assert_eq!(filled(5).allowed_depth(2), 19);
        assert_eq!(filled(9).allowed_depth(2), 23);
        assert_eq!(filled(12).allowed_depth(2), GUESS_AHEAD_CEILING);
        assert_eq!(filled(5).allowed_depth(6), 15);
        assert_eq!(filled(1).allowed_depth(2), 15);
        assert_eq!(filled(0).allowed_depth(10), GUESS_AHEAD_CAP);
    }

    #[test]
    fn both_sides_learn_the_mean_lead() {
        // Our lead 15, the peer's 5 (it trails us by 5): the mean, 10.
        let mut a = Arrival::new();
        let mut b = Arrival::new();
        for _ in 0..WINDOW {
            a.learn(15, 10);
            b.learn(5, -10);
        }
        assert_eq!(a.baseline(), Some(10.0));
        assert_eq!(a.baseline_x2(), b.baseline_x2());
        // Leads of 1 and 2: both learn 1.5, so both hold at the same depth.
        let mut a = Arrival::new();
        let mut b = Arrival::new();
        for _ in 0..WINDOW {
            a.learn(1, -1);
            b.learn(2, 1);
        }
        assert_eq!(a.baseline(), Some(1.5));
        assert_eq!(a.allowed_depth(2), b.allowed_depth(2));
    }

    #[test]
    fn median_ignores_a_minority() {
        let mut a = Arrival::new();
        for _ in 0..100 {
            a.learn(5, 0);
        }
        for _ in 0..20 {
            a.learn(20, 0);
        }
        assert_eq!(a.baseline(), Some(5.0));
    }

    #[test]
    fn window_slides() {
        let mut a = filled(5);
        for _ in 0..WINDOW {
            a.learn(8, 0);
        }
        assert_eq!(a.baseline(), Some(8.0));
    }

    #[test]
    fn reset_forgets() {
        let mut a = filled(5);
        a.throttler_inputs(true, 1, 3);
        a.reset();
        assert_eq!(a.baseline(), None);
        assert_eq!(a.throttler_inputs(false, 7, 3), (7, 3));
    }

    #[test]
    fn late_inputs_hold_only_past_the_allowance() {
        // Lead 5 at pd 2: steady depth 4, allowed 19.
        let a = filled(5);
        assert_eq!(a.hold(19, 2, false), Hold::No);
        assert_eq!(a.hold(20, 2, false), Hold::Late);
    }

    #[test]
    fn a_peer_alive_but_not_ticking_gets_the_plain_cap() {
        let a = filled(5);
        assert_eq!(a.hold(10, 2, true), Hold::No);
        assert_eq!(a.hold(11, 2, true), Hold::Idle);
    }

    #[test]
    fn a_peer_behind_in_wall_time_holds_past_the_tolerance() {
        // The peer OFFSET_TOLERANCE behind: it stands.
        let t = OFFSET_TOLERANCE as i32;
        let mut a = filled(5);
        for _ in 0..OFFSET_ARRIVALS {
            a.learn(5 + t, 2 * t);
        }
        assert_eq!(a.hold(5, 2, false), Hold::No);
        // One more, for all of the last arrivals: hold, at any depth.
        for _ in 0..OFFSET_ARRIVALS - 1 {
            a.learn(6 + t, 2 * t + 2);
        }
        assert_eq!(a.hold(5, 2, false), Hold::No, "one arrival short");
        a.learn(6 + t, 2 * t + 2);
        assert_eq!(a.hold(5, 2, false), Hold::Offset);
        // A swing as a gap ends: one arrival far out is not an offset.
        let mut s = filled(5);
        for _ in 0..OFFSET_ARRIVALS - 1 {
            s.learn(5, 0);
        }
        s.learn(12, 14);
        assert_eq!(s.hold(5, 2, false), Hold::No);
        // Far apart: nothing learnt.
        let mut e = Arrival::new();
        e.learn(20, 30);
        assert_eq!(e.len, 0);
        // Loss on our outgoing side makes the skew negative: no offset.
        let mut d = filled(5);
        d.learn(5, -12);
        assert_eq!(d.hold(12, 2, false), Hold::No);
    }

    #[test]
    fn high_ping_has_no_plain_cap() {
        // Lead 12 at pd 2: the steady depth is past the plain cap. Nothing
        // holds short of the allowance (here the ceiling).
        let a = filled(12);
        assert_eq!(a.hold(GUESS_AHEAD_CEILING, 2, false), Hold::No);
        assert_eq!(a.hold(GUESS_AHEAD_CEILING + 1, 2, false), Hold::Late);
    }

    #[test]
    fn throttler_sees_the_last_arrival_between_arrivals() {
        let mut a = Arrival::new();
        // Nothing arrived yet: the raw values.
        assert_eq!(a.throttler_inputs(false, 9, 7), (9, 7));
        assert_eq!(a.throttler_inputs(true, 1, 3), (1, 3));
        assert_eq!(a.throttler_inputs(false, 9, 7), (1, 3));
        assert_eq!(a.throttler_inputs(false, 10, 8), (1, 3));
        assert_eq!(a.throttler_inputs(true, 2, 4), (2, 4));
    }
}
