//! Clock sync for the in-match link: the clock offset between the two PCs
//! (NTP-style stamps), the tick phase between the two pacers, and the true
//! round trip (tick-lead samples).
//!
//! Every datagram may carry `tx_us` (the sender's link clock) and an echo of
//! the newest peer `tx_us` with how long it was held. From those, each
//! side keeps the clock offset `theta` (peer minus us) of the sample with the
//! smallest round trip among the last [`NTP_KEEP`]. The stamps ride every
//! datagram before the first input — the heartbeat runs the whole priming
//! walk — and every [`NTP_EVERY`]th one after.
//!
//! Lead samples need no clock offset. For seq `k`, the own lead is when the
//! peer's seq `k` arrived minus our reference instant for tick `k`; the
//! peer sends its own lead the same way. With `lead_own` and `lead_peer` the
//! low envelopes (min over [`LEAD_WINDOW`] samples), `phase = (lead_peer -
//! lead_own) / 2` (positive: we run tick `k` later than the peer) and the
//! per-seq sum `lead_own + lead_peer` is the round trip without either
//! side's wait for its next tick. Seq and tick only pair while the stream
//! holds inputs alone, so an EndOfMatch marker either way stops the leads.
//!
//! The reference instant is the pacer deadline plus this side's typical
//! lateness (the median of how long after its deadline a tick really
//! starts, over [`LATE_WINDOW`] ticks). The deadline alone would leave half
//! a steady lateness difference between the PCs in the phase and both
//! sides' lateness in the round trip; the tick's own start would let one
//! late OS wake (its lead is a low outlier) drag the min envelope for a
//! whole window.
//!
//! A reconnect breaks the pairing too: the backlog either side ticked while
//! the link was down arrives in one burst. [`TimeSync::on_resume`] drops
//! the windows and takes no lead samples below a seq floor past that
//! backlog.

use std::collections::VecDeque;
use std::time::Duration;

use sango_net_protocol::data::{Echo, Lead, Meta};
use std::time::Instant;

/// After the first input, the NTP stamps ride every this many datagrams.
pub const NTP_EVERY: u32 = 30;
/// NTP samples kept; the one with the smallest round trip gives the offset.
const NTP_KEEP: usize = 16;
/// NTP samples needed before the agreed start can be computed.
pub const MIN_NTP_SAMPLES: u32 = 8;
/// A round trip above this is a stale or broken echo, not a sample.
const NTP_MAX_RTT_US: i64 = 10_000_000;
/// Lead samples the low envelope is taken over (0.5 s at 60 Hz).
const LEAD_WINDOW: usize = 30;
/// Lead samples needed on each side before a phase is reported.
const MIN_LEADS: usize = 10;
/// Per-seq round trips the readout's median is taken over (1 s at 60 Hz).
const RTT_WINDOW: usize = 60;
/// Per-seq round trips needed before one is reported.
const MIN_RTT_SUMS: usize = 5;
/// Seqs remembered for pairing deadlines, arrivals and leads.
const RING: usize = 512;
/// Ticks the lateness median is taken over (1 s at 60 Hz).
const LATE_WINDOW: usize = 60;

/// Added to the later of the two prime times to get the agreed start, the
/// same on both sides: room for the peer to learn the start before it is
/// due. A protocol constant: both sides must compute the same instant.
pub const START_MARGIN: Duration = Duration::from_millis(200);
/// A legit agreed start is at most [`START_MARGIN`] plus the offset error
/// past now (both prime times are past). Anything later is a bad prime time
/// or offset, clamped to this past now so the gate can't hold for long.
const START_SLACK: Duration = Duration::from_secs(1);

/// What the estimators read now. See the module docs for the signs.
#[derive(Clone, Copy, Debug)]
pub struct SyncReadout {
    /// µs this side runs a tick later than the peer, once both sides have
    /// enough lead samples. `None` after an EndOfMatch.
    pub phase_us: Option<f32>,
    /// True round trip, µs: median of the per-seq lead sums over about 1 s.
    /// `None` after an EndOfMatch.
    pub rtt_us: Option<f32>,
    /// Median NTP round trip, µs (includes the peers' send scheduling).
    pub ntp_rtt_us: Option<f32>,
    /// Peer clock minus ours, µs.
    pub theta_us: Option<i64>,
    /// NTP samples taken so far.
    pub ntp_samples: u32,
    /// Instant the link clock counts from.
    pub link_epoch: Instant,
}

/// A fixed ring keyed by seq, holding the newest value written for each.
struct SeqRing<T: Copy> {
    slots: Vec<Option<(u32, T)>>,
}

impl<T: Copy> SeqRing<T> {
    fn new() -> Self {
        Self {
            slots: vec![None; RING],
        }
    }

    fn put(&mut self, seq: u32, v: T) {
        self.slots[seq as usize % RING] = Some((seq, v));
    }

    fn get(&self, seq: u32) -> Option<T> {
        match self.slots[seq as usize % RING] {
            Some((s, v)) if s == seq => Some(v),
            _ => None,
        }
    }
}

/// `a - b` in signed µs.
fn signed_us(a: Instant, b: Instant) -> i64 {
    if a >= b {
        a.duration_since(b).as_micros() as i64
    } else {
        -(b.duration_since(a).as_micros() as i64)
    }
}

fn push_window<T>(q: &mut VecDeque<T>, v: T, cap: usize) {
    while q.len() >= cap {
        q.pop_front();
    }
    q.push_back(v);
}

fn median(values: impl Iterator<Item = i64>) -> Option<f32> {
    let mut v: Vec<i64> = values.collect();
    if v.is_empty() {
        return None;
    }
    let mid = v.len() / 2;
    let (_, m, _) = v.select_nth_unstable(mid);
    Some(*m as f32)
}

/// The estimator state. Lives inside the in-match channel's state lock.
pub(crate) struct TimeSync {
    epoch: Instant,
    /// Datagrams stamped so far (the NTP cadence after the first input).
    frames_sent: u32,
    /// A local input has been sent: the NTP stamps thin out from here.
    inputs_started: bool,
    /// The newest peer `tx_us` and when its datagram arrived.
    last_peer_tx: Option<(u32, Instant)>,
    /// (round trip, theta) µs, newest last.
    ntp: VecDeque<(i64, i64)>,
    ntp_samples: u32,
    /// How long after its deadline each recent tick started, µs.
    late: VecDeque<i64>,
    /// Our reference instant per seq (see the module docs).
    my_deadline: SeqRing<Instant>,
    peer_arrival: SeqRing<Instant>,
    /// The first peer seq not yet seen.
    peer_next: u32,
    own_raw: SeqRing<i64>,
    peer_raw: SeqRing<i64>,
    own_leads: VecDeque<i64>,
    peer_leads: VecDeque<i64>,
    /// The newest own sample, (seq, µs), sent on outgoing frames.
    newest_own: Option<(u32, i64)>,
    newest_peer_seq: Option<u32>,
    sums: VecDeque<i64>,
    /// The newest per-seq sum not yet taken by [`TimeSync::take_fresh_rtt`].
    fresh_sum: Option<i64>,
    /// No lead samples for seqs below this (see [`TimeSync::on_resume`]).
    seq_floor: u32,
    /// Resumed, and the peer's backlog not yet seen: the next frame with
    /// entries raises `seq_floor` past its newest seq.
    resume_pending: bool,
    /// An EndOfMatch went one way or the other: seq no longer pairs with tick.
    frozen: bool,
    primed_at: Option<Instant>,
    peer_primed_at_us: Option<u64>,
}

impl TimeSync {
    pub(crate) fn new(epoch: Instant) -> Self {
        Self {
            epoch,
            frames_sent: 0,
            inputs_started: false,
            last_peer_tx: None,
            ntp: VecDeque::with_capacity(NTP_KEEP),
            ntp_samples: 0,
            late: VecDeque::with_capacity(LATE_WINDOW),
            my_deadline: SeqRing::new(),
            peer_arrival: SeqRing::new(),
            peer_next: 0,
            own_raw: SeqRing::new(),
            peer_raw: SeqRing::new(),
            own_leads: VecDeque::with_capacity(LEAD_WINDOW),
            peer_leads: VecDeque::with_capacity(LEAD_WINDOW),
            newest_own: None,
            newest_peer_seq: None,
            sums: VecDeque::with_capacity(RTT_WINDOW),
            fresh_sum: None,
            seq_floor: 0,
            resume_pending: false,
            frozen: false,
            primed_at: None,
            peer_primed_at_us: None,
        }
    }

    /// The link clock at `t`: µs since the epoch.
    pub(crate) fn link_us(&self, t: Instant) -> u64 {
        t.saturating_duration_since(self.epoch).as_micros() as u64
    }

    /// Fill the clock fields of an outgoing datagram's meta. `newest_seq`
    /// is the frame's newest seq (`None` before the first push).
    pub(crate) fn stamp(&mut self, meta: &mut Meta, newest_seq: Option<u32>, now: Instant) {
        let ntp_due = !self.inputs_started || self.frames_sent % NTP_EVERY == 0;
        self.frames_sent = self.frames_sent.wrapping_add(1);
        if ntp_due {
            meta.tx_us = Some(self.link_us(now) as u32);
            meta.echo = self.last_peer_tx.map(|(tx_us, at)| Echo {
                tx_us,
                hold_us: now.saturating_duration_since(at).as_micros().min(u32::MAX as u128) as u32,
            });
        }
        if self.frozen {
            return;
        }
        if let (Some(newest), Some((seq, lead_us))) = (newest_seq, self.newest_own) {
            if let Some(seq_back) = newest.checked_sub(seq) {
                meta.lead = Some(Lead {
                    lead_us: lead_us.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                    seq_back,
                });
            }
        }
    }

    /// The tick whose input took `seq`: its pacer deadline and when it
    /// really started.
    pub(crate) fn record_tick(&mut self, seq: u32, deadline: Instant, started: Instant) {
        self.inputs_started = true;
        if self.frozen {
            return;
        }
        push_window(&mut self.late, signed_us(started, deadline), LATE_WINDOW);
        let late = median(self.late.iter().copied()).unwrap_or(0.0) as i64;
        let reference = if late >= 0 {
            deadline + Duration::from_micros(late as u64)
        } else {
            deadline.checked_sub(Duration::from_micros(late.unsigned_abs())).unwrap_or(deadline)
        };
        if seq < self.seq_floor {
            return;
        }
        self.my_deadline.put(seq, reference);
        if let Some(arrival) = self.peer_arrival.get(seq) {
            self.own_sample(seq, signed_us(arrival, reference));
        }
    }

    /// The link came back after a reconnect. Seqs either side ticked while
    /// it was down don't pair with arrivals: drop the lead windows and take
    /// no samples below the newest seq of ours (`own_next` is the next one)
    /// and of the peer's backlog (its first frame with entries).
    pub(crate) fn on_resume(&mut self, own_next: u32) {
        self.own_leads.clear();
        self.peer_leads.clear();
        self.sums.clear();
        self.fresh_sum = None;
        self.newest_own = None;
        self.newest_peer_seq = None;
        self.seq_floor = self.seq_floor.max(own_next).max(self.peer_next);
        self.resume_pending = true;
    }

    /// Stop the lead estimates: an EndOfMatch shifts the seq/tick pairing.
    pub(crate) fn freeze(&mut self) {
        self.frozen = true;
    }

    /// Read one incoming datagram's clock fields and seq arrivals.
    /// `has_marker` says the frame carries an EndOfMatch.
    pub(crate) fn on_receive(&mut self, meta: &Meta, base: u32, len: usize, has_marker: bool, now: Instant) {
        if let Some(tx) = meta.tx_us {
            if let Some(echo) = meta.echo {
                self.ntp_sample(tx, echo, now);
            }
            self.last_peer_tx = Some((tx, now));
        }
        if has_marker {
            self.freeze();
        }
        if self.frozen || len == 0 {
            return;
        }
        // A frame reaching u32::MAX fails `accept` (HorizonExceeded); not
        // walked, so the walk below always ends.
        let Some(newest) = base.checked_add(len as u32 - 1).filter(|&n| n < u32::MAX) else {
            return;
        };
        if std::mem::take(&mut self.resume_pending) {
            // The window holds every seq the peer sent and we hadn't
            // acked: its newest bounds the backlog.
            self.seq_floor = self.seq_floor.max(newest + 1);
        }
        // Every seq first seen in this frame arrived now.
        if newest >= self.peer_next {
            if newest - self.peer_next >= RING as u32 {
                self.peer_next = newest - (RING as u32 - 1);
            }
            while self.peer_next <= newest {
                let seq = self.peer_next;
                self.peer_arrival.put(seq, now);
                if let Some(deadline) = self.my_deadline.get(seq).filter(|_| seq >= self.seq_floor) {
                    self.own_sample(seq, signed_us(now, deadline));
                }
                self.peer_next += 1;
            }
        }
        if let Some(lead) = meta.lead {
            if let Some(seq) = newest.checked_sub(lead.seq_back).filter(|&s| s >= self.seq_floor) {
                if self.newest_peer_seq.is_none_or(|s| seq > s) {
                    self.newest_peer_seq = Some(seq);
                    let lead_us = lead.lead_us as i64;
                    push_window(&mut self.peer_leads, lead_us, LEAD_WINDOW);
                    self.peer_raw.put(seq, lead_us);
                    if let Some(own) = self.own_raw.get(seq) {
                        self.push_sum(own + lead_us);
                    }
                }
            }
        }
    }

    fn ntp_sample(&mut self, tx: u32, echo: Echo, now: Instant) {
        // t1 our send, t2 the peer's receipt, t3 the peer's send, t4 our
        // receipt. t1/t4 on our clock, t2/t3 on the peer's; differences
        // wrap with the u32 clocks.
        let t1 = echo.tx_us;
        let t3 = tx;
        let t2 = t3.wrapping_sub(echo.hold_us);
        let t4 = self.link_us(now) as u32;
        let rtt = t4.wrapping_sub(t1) as i32 as i64 - echo.hold_us as i64;
        if !(0..=NTP_MAX_RTT_US).contains(&rtt) {
            return;
        }
        let theta = (t2.wrapping_sub(t1) as i32 as i64 + t3.wrapping_sub(t4) as i32 as i64) / 2;
        push_window(&mut self.ntp, (rtt, theta), NTP_KEEP);
        self.ntp_samples += 1;
    }

    fn own_sample(&mut self, seq: u32, lead_us: i64) {
        self.own_raw.put(seq, lead_us);
        push_window(&mut self.own_leads, lead_us, LEAD_WINDOW);
        if self.newest_own.is_none_or(|(s, _)| seq > s) {
            self.newest_own = Some((seq, lead_us));
        }
        if let Some(peer) = self.peer_raw.get(seq) {
            self.push_sum(lead_us + peer);
        }
    }

    fn push_sum(&mut self, sum_us: i64) {
        push_window(&mut self.sums, sum_us, RTT_WINDOW);
        self.fresh_sum = Some(sum_us);
    }

    /// Whether the true round trip is known ([`SyncReadout::rtt_us`]).
    pub(crate) fn has_true_rtt(&self) -> bool {
        !self.frozen && self.sums.len() >= MIN_RTT_SUMS
    }

    /// The newest single per-seq round trip, µs, once: the raw ping.
    pub(crate) fn take_fresh_rtt(&mut self) -> Option<i64> {
        self.fresh_sum.take()
    }

    /// Median NTP round trip, µs.
    pub(crate) fn ntp_rtt_us(&self) -> Option<f32> {
        median(self.ntp.iter().map(|&(rtt, _)| rtt))
    }

    /// Peer clock minus ours, from the smallest-round-trip sample kept.
    pub(crate) fn theta(&self) -> Option<i64> {
        self.ntp.iter().min_by_key(|(rtt, _)| *rtt).map(|&(_, theta)| theta)
    }

    pub(crate) fn readout(&self) -> SyncReadout {
        let envelope = |q: &VecDeque<i64>| (q.len() >= MIN_LEADS).then(|| q.iter().copied().min().unwrap());
        let phase_us = match (self.frozen, envelope(&self.own_leads), envelope(&self.peer_leads)) {
            (false, Some(own), Some(peer)) => Some((peer - own) as f32 / 2.0),
            _ => None,
        };
        let rtt_us = if self.frozen || self.sums.len() < MIN_RTT_SUMS {
            None
        } else {
            median(self.sums.iter().copied())
        };
        SyncReadout {
            phase_us,
            rtt_us,
            ntp_rtt_us: self.ntp_rtt_us(),
            theta_us: self.theta(),
            ntp_samples: self.ntp_samples,
            link_epoch: self.epoch,
        }
    }

    /// Our pair primed at `at`. The first call wins: a re-announce carries
    /// the same time.
    pub(crate) fn mark_primed(&mut self, at: Instant) {
        self.primed_at.get_or_insert(at);
    }

    /// Our prime time on the link clock (now, if not yet marked).
    pub(crate) fn primed_at_us(&mut self, now: Instant) -> u64 {
        let at = *self.primed_at.get_or_insert(now);
        self.link_us(at)
    }

    pub(crate) fn set_peer_primed_at(&mut self, at_us: u64) {
        self.peer_primed_at_us = Some(at_us);
    }

    /// The agreed start of tick 0 on our clock: the later of the two prime
    /// times plus [`START_MARGIN`]. `None` until both prime times and
    /// [`MIN_NTP_SAMPLES`] clock samples are in. Kept between `now` and
    /// `now` + [`START_MARGIN`] + [`START_SLACK`].
    pub(crate) fn agreed_start(&self, now: Instant) -> Option<Instant> {
        let mine = self.link_us(self.primed_at?) as i64;
        let peer = i64::try_from(self.peer_primed_at_us?).unwrap_or(i64::MAX);
        if self.ntp_samples < MIN_NTP_SAMPLES {
            return None;
        }
        let theirs = peer.saturating_sub(self.theta()?);
        let start_us = mine.max(theirs).saturating_add(START_MARGIN.as_micros() as i64);
        let now_us = self.link_us(now) as i64;
        let latest = now_us + (START_MARGIN + START_SLACK).as_micros() as i64;
        let start_us = start_us.clamp(now_us, latest);
        Some(self.epoch + Duration::from_micros(start_us as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(epoch: Instant, us: u64) -> Instant {
        epoch + Duration::from_micros(us)
    }

    /// One datagram from `from` sent at `send`, landing at `to` `owd_us` later.
    fn exchange(from: &mut TimeSync, to: &mut TimeSync, send: Instant, owd_us: u64) {
        let mut meta = Meta::default();
        from.stamp(&mut meta, None, send);
        to.on_receive(&meta, 0, 0, false, send + Duration::from_micros(owd_us));
    }

    /// Rounds of A -> B, B holds `hold_us`, B -> A, 100 ms apart.
    fn rounds(a: &mut TimeSync, b: &mut TimeSync, start: Instant, out_us: &[u64], back_us: &[u64], hold_us: u64) {
        for (i, (&out, &back)) in out_us.iter().zip(back_us).enumerate() {
            let s = start + Duration::from_millis(100 * i as u64);
            exchange(a, b, s, out);
            exchange(b, a, s + Duration::from_micros(out + hold_us), back);
        }
    }

    #[test]
    fn ntp_offset_and_rtt() {
        // B's link clock started 3 s before A's, so it reads 3 s more.
        // 7 ms each way, B holds 2 ms.
        let base = Instant::now();
        let mut a = TimeSync::new(base + Duration::from_secs(3));
        let mut b = TimeSync::new(base);
        rounds(
            &mut a,
            &mut b,
            base + Duration::from_secs(4),
            &[7_000; 20],
            &[7_000; 20],
            2_000,
        );
        let r = a.readout();
        assert!(r.ntp_samples >= MIN_NTP_SAMPLES, "{} samples", r.ntp_samples);
        assert_eq!(r.theta_us, Some(3_000_000));
        assert_eq!(r.ntp_rtt_us, Some(14_000.0));
        // And from B's side, the mirror image.
        assert_eq!(b.theta(), Some(-3_000_000));
    }

    #[test]
    fn ntp_offset_is_half_the_asymmetry_off() {
        // 10 ms out, 22 ms back, same clocks: the estimate is off by
        // (22 - 10) / 2.
        let base = Instant::now();
        let mut a = TimeSync::new(base);
        let mut b = TimeSync::new(base);
        rounds(&mut a, &mut b, base, &[10_000; 20], &[22_000; 20], 1_000);
        assert_eq!(a.theta(), Some(-6_000));
    }

    #[test]
    fn ntp_keeps_the_smallest_round_trip() {
        // Replies queued 20 ms on the way back skew theta; the one clean
        // exchange among them wins.
        let base = Instant::now();
        let mut a = TimeSync::new(base);
        let mut b = TimeSync::new(base);
        let mut back = [25_000; 10];
        back[4] = 5_000;
        rounds(&mut a, &mut b, base, &[5_000; 10], &back, 1_000);
        assert_eq!(a.theta(), Some(0));
        assert_eq!(a.readout().ntp_rtt_us, Some(30_000.0));
    }

    #[test]
    fn stamps_thin_out_after_the_first_input() {
        let base = Instant::now();
        let mut a = TimeSync::new(base);
        let mut stamped = 0;
        for i in 0..10 {
            let mut meta = Meta::default();
            a.stamp(&mut meta, None, at(base, i * 1000));
            stamped += meta.tx_us.is_some() as u32;
        }
        assert_eq!(stamped, 10);
        a.record_tick(0, base, base);
        let mut stamped = 0;
        for i in 0..(NTP_EVERY * 4) {
            let mut meta = Meta::default();
            a.stamp(&mut meta, Some(0), at(base, i as u64 * 1000));
            stamped += meta.tx_us.is_some() as u32;
        }
        assert_eq!(stamped, 4);
    }

    /// Run two pacers at 60 Hz with B's deadlines `b_late_us` after A's,
    /// through a link of `owd_us` each way, exchanging inputs (with leads)
    /// every tick.
    fn run_pair(b_late_us: u64, owd_us: u64, ticks: u32) -> (TimeSync, TimeSync) {
        run_pair_late(b_late_us, owd_us, ticks, |_| 0, |_| 0)
    }

    /// [`run_pair`], each tick `k` starting (and sending) `late_a(k)` /
    /// `late_b(k)` µs after its deadline.
    fn run_pair_late(
        b_late_us: u64,
        owd_us: u64,
        ticks: u32,
        late_a: impl Fn(u32) -> u64,
        late_b: impl Fn(u32) -> u64,
    ) -> (TimeSync, TimeSync) {
        let base = Instant::now();
        let mut a = TimeSync::new(base);
        let mut b = TimeSync::new(base);
        // Events: (true µs, kind, seq, deadline µs) with kind 0 = A tick,
        // 1 = B tick, 2 = A's frame lands at B, 3 = B's frame lands at A.
        let mut events: Vec<(u64, u8, u32, u64)> = Vec::new();
        for k in 0..ticks {
            let da = 1_000_000 + k as u64 * 16_667;
            let db = da + b_late_us;
            let ta = da + late_a(k);
            let tb = db + late_b(k);
            events.push((ta, 0, k, da));
            events.push((tb, 1, k, db));
            events.push((ta + owd_us, 2, k, 0));
            events.push((tb + owd_us, 3, k, 0));
        }
        events.sort();
        let mut out_a: Vec<Meta> = vec![Meta::default(); ticks as usize];
        let mut out_b: Vec<Meta> = vec![Meta::default(); ticks as usize];
        for (t, kind, k, deadline) in events {
            let now = at(base, t);
            match kind {
                0 => {
                    a.record_tick(k, at(base, deadline), now);
                    a.stamp(&mut out_a[k as usize], Some(k), now);
                }
                1 => {
                    b.record_tick(k, at(base, deadline), now);
                    b.stamp(&mut out_b[k as usize], Some(k), now);
                }
                2 => b.on_receive(&out_a[k as usize], k, 1, false, now),
                _ => a.on_receive(&out_b[k as usize], k, 1, false, now),
            }
        }
        (a, b)
    }

    #[test]
    fn phase_and_true_rtt_from_leads() {
        // B ticks 5 ms after A; 8 ms one way.
        let (a, b) = run_pair(5_000, 8_000, 120);
        let ra = a.readout();
        let rb = b.readout();
        assert_eq!(ra.phase_us, Some(-5_000.0));
        assert_eq!(rb.phase_us, Some(5_000.0));
        assert_eq!(ra.rtt_us, Some(16_000.0));
        assert_eq!(rb.rtt_us, Some(16_000.0));
    }

    #[test]
    fn lined_up_pacers_read_zero_phase() {
        let (a, _) = run_pair(0, 500, 120);
        assert_eq!(a.readout().phase_us, Some(0.0));
        assert_eq!(a.readout().rtt_us, Some(1_000.0));
    }

    #[test]
    fn steady_lateness_counts_in_full() {
        // Same deadlines, but A's ticks start 300 µs after them and B's
        // 1.8 ms: B really runs 1.5 ms later, and the round trip is still
        // the link's.
        let (a, b) = run_pair_late(0, 8_000, 120, |_| 300, |_| 1_800);
        assert_eq!(a.readout().phase_us, Some(-1_500.0));
        assert_eq!(b.readout().phase_us, Some(1_500.0));
        assert_eq!(a.readout().rtt_us, Some(16_000.0));
    }

    #[test]
    fn a_late_wake_does_not_move_the_phase() {
        // B's tick 70 wakes 9 ms late: one sample, not the envelope.
        let (a, b) = run_pair_late(0, 8_000, 80, |_| 300, |k| if k == 70 { 9_300 } else { 300 });
        assert_eq!(a.readout().phase_us, Some(0.0));
        assert_eq!(b.readout().phase_us, Some(0.0));
        assert_eq!(a.readout().rtt_us, Some(16_000.0));
    }

    #[test]
    fn resume_drops_the_backlog() {
        // A runs 60 ticks with B, then B's next 50 seqs are held up (the
        // link is down) and land in one burst a second after A resumes;
        // A ticks them late, catching up. None of that is a lead sample.
        let base = Instant::now();
        let mut a = TimeSync::new(base);
        let tick = |k: u32| 1_000_000 + k as u64 * 16_667;
        for k in 0..60 {
            a.record_tick(k, at(base, tick(k)), at(base, tick(k)));
            let mut meta = Meta::default();
            meta.lead = Some(Lead { lead_us: 4_000, seq_back: 0 });
            a.on_receive(&meta, k, 1, false, at(base, tick(k) + 4_000));
        }
        let phase = a.readout().phase_us;
        assert_eq!(phase, Some(0.0));
        // A ticked 60..70 before the link went down.
        for k in 60..70 {
            a.record_tick(k, at(base, tick(k)), at(base, tick(k)));
        }
        a.on_resume(70);
        assert_eq!(a.readout().phase_us, None);
        assert_eq!(a.readout().rtt_us, None);
        // The burst: B's 60..110, long after they were ticked.
        let burst = tick(110) + 1_000_000;
        let mut meta = Meta::default();
        meta.lead = Some(Lead { lead_us: -900_000, seq_back: 0 });
        a.on_receive(&meta, 60, 50, false, at(base, burst));
        // A catches up through 70..110 after the burst: no samples.
        for k in 70..110 {
            let t = burst + 1_000 + (k - 70) as u64 * 100;
            a.record_tick(k, at(base, t), at(base, t));
        }
        assert!(a.own_leads.is_empty() && a.peer_leads.is_empty() && a.sums.is_empty());
        assert_eq!(a.newest_own, None);
        // Fresh ticks pair again.
        for k in 110..140 {
            let t = burst + 100_000 + (k - 110) as u64 * 16_667;
            a.record_tick(k, at(base, t), at(base, t));
            let mut meta = Meta::default();
            meta.lead = Some(Lead { lead_us: 4_000, seq_back: 0 });
            a.on_receive(&meta, k, 1, false, at(base, t + 4_000));
        }
        assert_eq!(a.readout().phase_us, Some(0.0));
        assert_eq!(a.readout().rtt_us, Some(8_000.0));
    }

    #[test]
    fn end_of_match_stops_the_leads() {
        let (mut a, _) = run_pair(1_000, 2_000, 60);
        assert!(a.readout().phase_us.is_some());
        a.on_receive(&Meta::default(), 60, 1, true, Instant::now());
        assert_eq!(a.readout().phase_us, None);
        assert_eq!(a.readout().rtt_us, None);
    }

    #[test]
    fn agreed_start_converts_the_peer_prime_time() {
        let base = Instant::now();
        let mut a = TimeSync::new(base);
        let mut b = TimeSync::new(base);
        let n = MIN_NTP_SAMPLES as usize + 2;
        rounds(&mut a, &mut b, base, &vec![4_000; n], &vec![4_000; n], 500);
        // Both clocks count from `base` (theta 0 by construction).
        a.mark_primed(at(base, 100_000));
        assert_eq!(a.agreed_start(base), None, "no peer prime time yet");
        a.set_peer_primed_at(250_000);
        assert_eq!(a.agreed_start(base), Some(at(base, 250_000) + START_MARGIN));
        // Our own prime is the later one.
        let mut c = TimeSync::new(base);
        c.ntp = a.ntp.clone();
        c.ntp_samples = a.ntp_samples;
        c.mark_primed(at(base, 400_000));
        c.set_peer_primed_at(250_000);
        assert_eq!(c.agreed_start(base), Some(at(base, 400_000) + START_MARGIN));
        // Never before now.
        assert_eq!(c.agreed_start(at(base, 900_000)), Some(at(base, 900_000)));
        // A prime time far ahead is clamped, without overflow.
        let latest = at(base, 500_000) + START_MARGIN + START_SLACK;
        for peer in [10_000_000, i64::MAX as u64, u64::MAX] {
            c.set_peer_primed_at(peer);
            assert_eq!(c.agreed_start(at(base, 500_000)), Some(latest));
        }
    }

    #[test]
    fn walk_stops_short_of_seq_max() {
        let mut a = TimeSync::new(Instant::now());
        // Would never end if walked: every u32 is <= u32::MAX.
        a.on_receive(&Meta::default(), u32::MAX, 1, false, Instant::now());
        a.on_receive(&Meta::default(), u32::MAX - 1, 2, false, Instant::now());
        a.on_receive(&Meta::default(), u32::MAX - 1, 1, false, Instant::now());
        assert_eq!(a.peer_next, u32::MAX);
    }

    #[test]
    fn agreed_start_waits_for_clock_samples() {
        let base = Instant::now();
        let mut a = TimeSync::new(base);
        a.mark_primed(at(base, 0));
        a.set_peer_primed_at(0);
        assert_eq!(a.agreed_start(base), None);
    }
}
