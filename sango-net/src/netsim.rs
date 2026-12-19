//! Simulated network conditions, for testing netplay on a good connection.
//!
//! Every datagram of the in-match channel ([`crate::data::Sender`] /
//! [`crate::data::Receiver`]) asks [`fate`] what happens to it: pass as
//! is, get lost, or arrive late (once, or twice when duplicated). The
//! conditions are this process's, set live from the netgraph's network
//! conditions flyout, kept until changed or the app quits, and never
//! saved. Off (every value zero, nothing pending) costs one lock per
//! datagram and changes nothing.
//!
//! Only the in-match channel is touched: it is the one the match and its
//! clock sync run over, and being unreliable it may lose, repeat and
//! reorder datagrams anyway. The reliable control channel, spectating and
//! matchmaking keep the real network.

use std::sync::Mutex;
use std::time::Duration;

use std::time::Instant;

/// Conditions on one direction of the in-match channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Direction {
    /// Added to every datagram, in milliseconds.
    pub delay_ms: u32,
    /// Up to this many more milliseconds, picked per datagram (so
    /// datagrams also arrive out of order once it exceeds their spacing).
    pub jitter_ms: u32,
    /// Datagrams lost, in percent (on average, bursts included).
    pub loss_pct: u8,
    /// How long a loss lasts, on average, in ticks (1/60 s each): 1 is
    /// single datagrams lost one at a time; above 1 a loss takes every
    /// datagram for that long, however many are sent in it (the in-match
    /// channel sends a copy of each datagram half a tick after it, and a
    /// real outage takes both).
    pub burst: u8,
    /// Datagrams that arrive twice, in percent.
    pub dup_pct: u8,
}

impl Direction {
    pub fn is_off(&self) -> bool {
        self.delay_ms == 0 && self.jitter_ms == 0 && self.loss_pct == 0 && self.dup_pct == 0
    }
}

/// Every condition, as the flyout edits them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    /// Datagrams this side sends.
    pub outgoing: Direction,
    /// Datagrams this side receives.
    pub incoming: Direction,
    /// Lag spikes: every this many seconds (0 = none) ...
    pub spike_every_s: u32,
    /// ... both directions hold their datagrams for this many
    /// milliseconds, then deliver them all at once.
    pub spike_ms: u32,
    /// A slow PC, not the network: every tick that rolls back takes
    /// this many milliseconds longer on this side (a PC whose rollbacks
    /// don't fit in a frame), from [`stall_for`].
    pub slow_rollback_ms: u32,
}

impl Conditions {
    pub fn is_off(&self) -> bool {
        self.outgoing.is_off()
            && self.incoming.is_off()
            && (self.spike_every_s == 0 || self.spike_ms == 0)
            && self.slow_rollback_ms == 0
    }
}

/// Which way a datagram goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Outgoing,
    Incoming,
}

/// What happens to one datagram.
#[derive(Debug, PartialEq, Eq)]
pub enum Fate {
    /// Untouched (the simulation is off).
    Pass,
    /// Lost.
    Drop,
    /// Delivered once per entry, each after its delay.
    Deliver(Vec<Duration>),
}

/// Datagrams counted since the counters were last reset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub seen: u64,
    pub dropped: u64,
    pub delayed: u64,
    pub duplicated: u64,
}

struct Sim {
    conditions: Conditions,
    /// The next tick runs this much late (a one-off late frame).
    late_frame: Option<Duration>,
    /// Everything is lost until then (a one-off outage).
    drop_until: Option<Instant>,
    /// Everything waits until then (a one-off or periodic spike).
    hold_until: Option<Instant>,
    next_spike: Option<Instant>,
    /// The current burst loses everything until then, per way.
    burst_until: [Option<Instant>; 2],
    /// The last datagram seen, per way: a burst starts per unit of time,
    /// not per datagram.
    last_seen: [Option<Instant>; 2],
    counts: [Counts; 2],
    rng: u64,
    /// What changed since a match log last asked ([`take_changes`]),
    /// oldest first, at most [`CHANGES_KEPT`].
    changes: Vec<String>,
}

/// Changes kept for a match log to pick up; older ones go first.
const CHANGES_KEPT: usize = 32;

static SIM: Mutex<Sim> = Mutex::new(Sim {
    conditions: Conditions {
        outgoing: Direction {
            delay_ms: 0,
            jitter_ms: 0,
            loss_pct: 0,
            burst: 1,
            dup_pct: 0,
        },
        incoming: Direction {
            delay_ms: 0,
            jitter_ms: 0,
            loss_pct: 0,
            burst: 1,
            dup_pct: 0,
        },
        spike_every_s: 0,
        spike_ms: 0,
        slow_rollback_ms: 0,
    },
    late_frame: None,
    drop_until: None,
    hold_until: None,
    next_spike: None,
    burst_until: [None; 2],
    last_seen: [None; 2],
    counts: [Counts {
        seen: 0,
        dropped: 0,
        delayed: 0,
        duplicated: 0,
    }; 2],
    rng: 0x9e37_79b9_7f4a_7c15,
    changes: Vec::new(),
});

fn sim() -> std::sync::MutexGuard<'static, Sim> {
    SIM.lock().unwrap_or_else(|e| e.into_inner())
}

impl Sim {
    /// xorshift64*: plenty for coin flips.
    fn next(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// True with probability `pct` / 100 (fractional percent allowed).
    fn chance(&mut self, pct: f64) -> bool {
        pct > 0.0 && (self.next() >> 11) as f64 / (1u64 << 53) as f64 * 100.0 < pct
    }

    fn up_to(&mut self, max: u32) -> u32 {
        if max == 0 {
            0
        } else {
            (self.next() % (max as u64 + 1)) as u32
        }
    }

    fn note(&mut self, change: String) {
        if self.changes.len() >= CHANGES_KEPT {
            self.changes.remove(0);
        }
        self.changes.push(change);
    }

    fn pending(&self, now: Instant) -> bool {
        self.drop_until.is_some_and(|t| t > now) || self.hold_until.is_some_and(|t| t > now)
    }
}

/// The conditions in force.
pub fn conditions() -> Conditions {
    sim().conditions
}

/// Replace the conditions. Takes effect on the next datagram; datagrams
/// already waiting keep their delays.
pub fn set_conditions(conditions: Conditions) {
    let mut s = sim();
    if (conditions.spike_every_s, conditions.spike_ms) != (s.conditions.spike_every_s, s.conditions.spike_ms) {
        s.next_spike = None;
    }
    if conditions != s.conditions {
        s.burst_until = [None; 2];
        s.note(describe(&conditions));
    }
    s.conditions = conditions;
}

/// The conditions in words, for a match log.
pub fn describe(c: &Conditions) -> String {
    if c.is_off() {
        return "network tester: off".to_string();
    }
    let way = |d: &Direction| {
        format!(
            "+{} ms (jitter {} ms), loss {}% (burst {} ticks), duplicates {}%",
            d.delay_ms, d.jitter_ms, d.loss_pct, d.burst, d.dup_pct
        )
    };
    let spikes = if c.spike_every_s == 0 || c.spike_ms == 0 {
        "no spikes".to_string()
    } else {
        format!("a {} ms spike every {} s", c.spike_ms, c.spike_every_s)
    };
    let slow = if c.slow_rollback_ms == 0 {
        String::new()
    } else {
        format!("; every rollback {} ms slower", c.slow_rollback_ms)
    };
    format!(
        "network tester: sent {}; received {}; {spikes}{slow}",
        way(&c.outgoing),
        way(&c.incoming)
    )
}

/// What the tester did since the last call, oldest first: each change
/// of conditions and each one-off outage or hold, in words. A match log
/// takes these every tick.
pub fn take_changes() -> Vec<String> {
    let mut s = sim();
    if s.changes.is_empty() {
        Vec::new()
    } else {
        std::mem::take(&mut s.changes)
    }
}

/// Held by every test that sends through the simulation or changes it: the
/// state is one per process, and cargo runs tests in parallel.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Lose every datagram, both ways, for `d` from now.
pub fn drop_for(d: Duration) {
    let mut s = sim();
    s.drop_until = Some(Instant::now() + d);
    s.note(format!("network tester: every match datagram lost for {} ms", d.as_millis()));
}

/// Hold every datagram, both ways, for `d` from now; they all arrive when
/// it ends.
pub fn hold_for(d: Duration) {
    let mut s = sim();
    let until = Instant::now() + d;
    s.hold_until = Some(s.hold_until.map_or(until, |t| t.max(until)));
    s.note(format!("network tester: every match datagram held for {} ms", d.as_millis()));
}

/// Make this side's next tick run `d` late: one late frame, as a PC
/// too slow for one tick has.
pub fn late_frame(d: Duration) {
    let mut s = sim();
    s.late_frame = Some(s.late_frame.map_or(d, |t| t.max(d)));
    s.note(format!("tester: one frame {} ms late", d.as_millis()));
}

/// How long this tick should stall to play a slow PC: a pending late
/// frame, plus the slow-rollback time if this tick rolled back. Zero
/// when the tester is off.
pub fn stall_for(rolled_back: bool) -> Duration {
    let mut s = sim();
    let mut d = s.late_frame.take().unwrap_or_default();
    if rolled_back {
        d += Duration::from_millis(s.conditions.slow_rollback_ms as u64);
    }
    d
}

/// Everything back to normal: conditions off, no outage or hold pending.
/// Datagrams already waiting still arrive.
pub fn reset() {
    let mut s = sim();
    s.conditions = Conditions::default();
    s.conditions.outgoing.burst = 1;
    s.conditions.incoming.burst = 1;
    s.drop_until = None;
    s.hold_until = None;
    s.late_frame = None;
    s.next_spike = None;
    s.burst_until = [None; 2];
    s.last_seen = [None; 2];
    s.note("network tester: off".to_string());
}

/// Whether anything is simulated right now (a condition, or a one-off
/// outage or hold still running).
pub fn active() -> bool {
    let s = sim();
    !s.conditions.is_off() || s.pending(Instant::now())
}

/// Time left on a one-off outage (`.0`) and hold (`.1`).
pub fn pending() -> (Option<Duration>, Option<Duration>) {
    let s = sim();
    let now = Instant::now();
    let left = |t: Option<Instant>| t.filter(|t| *t > now).map(|t| t - now);
    (left(s.drop_until), left(s.hold_until))
}

/// Datagrams counted per way since [`reset_counts`].
pub fn counts() -> (Counts, Counts) {
    let s = sim();
    (s.counts[0], s.counts[1])
}

pub fn reset_counts() {
    sim().counts = [Counts::default(); 2];
}

/// One tick, the unit of a burst's length.
const TICK: Duration = Duration::from_micros(16_667);

/// Decide one datagram's fate.
pub fn fate(way: Way) -> Fate {
    fate_at(way, Instant::now())
}

fn fate_at(way: Way, now: Instant) -> Fate {
    let mut s = sim();
    let i = way as usize;
    let c = s.conditions;
    let dir = match way {
        Way::Outgoing => c.outgoing,
        Way::Incoming => c.incoming,
    };

    // Periodic spikes start a hold when they are due.
    if c.spike_every_s > 0 && c.spike_ms > 0 {
        let every = Duration::from_secs(c.spike_every_s as u64);
        match s.next_spike {
            None => s.next_spike = Some(now + every),
            Some(t) if t <= now => {
                let until = now + Duration::from_millis(c.spike_ms as u64);
                s.hold_until = Some(s.hold_until.map_or(until, |h| h.max(until)));
                s.next_spike = Some(now + every);
            }
            Some(_) => {}
        }
    }

    if dir.is_off() && !s.pending(now) {
        return Fate::Pass;
    }
    s.counts[i].seen += 1;

    if s.drop_until.is_some_and(|t| t > now) {
        s.counts[i].dropped += 1;
        return Fate::Drop;
    }
    // Single losses (`burst` 1) take each datagram on its own. Longer
    // bursts last `burst` ticks on average and take every datagram in
    // them; one starts with loss / burst a tick's worth of time (scaled by
    // the time since the previous datagram), which keeps the share of time
    // lost at about `loss_pct` however many datagrams a tick carries.
    let since = s.last_seen[i].map_or(TICK, |t| now.saturating_duration_since(t));
    s.last_seen[i] = Some(now);
    if s.burst_until[i].is_some_and(|t| t > now) {
        s.counts[i].dropped += 1;
        return Fate::Drop;
    }
    let burst = dir.burst.max(1) as u32;
    let start = if burst == 1 {
        dir.loss_pct as f64
    } else {
        let ticks = (since.as_secs_f64() / TICK.as_secs_f64()).min(1.0);
        dir.loss_pct as f64 / burst as f64 * ticks
    };
    if s.chance(start) {
        if burst > 1 {
            // The burst's length: 1 + geometric with mean burst - 1 ticks.
            let keep = (burst - 1) as f64 / burst as f64 * 100.0;
            let mut ticks = 1u32;
            while ticks < 1000 && s.chance(keep) {
                ticks += 1;
            }
            s.burst_until[i] = Some(now + TICK * ticks);
        }
        s.counts[i].dropped += 1;
        return Fate::Drop;
    }

    let hold = s.hold_until.filter(|t| *t > now).map(|t| t - now).unwrap_or_default();
    let one = |s: &mut Sim| {
        let d = Duration::from_millis((dir.delay_ms + s.up_to(dir.jitter_ms)) as u64);
        d.max(hold)
    };
    let mut delays = vec![one(&mut *s)];
    if s.chance(dir.dup_pct as f64) {
        let d = one(&mut *s);
        delays.push(d);
        s.counts[i].duplicated += 1;
    }
    if delays.iter().any(|d| !d.is_zero()) {
        s.counts[i].delayed += 1;
    }
    Fate::Deliver(delays)
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test touches the shared state, so the cases can't race.
    /// A match log hears of every change, once, in order, and an
    /// unchanged setting adds nothing.
    #[test]
    fn changes_reach_the_match_log_once() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let _ = take_changes();
        let mut c = conditions();
        c.outgoing.delay_ms = 120;
        set_conditions(c);
        set_conditions(c);
        drop_for(Duration::from_millis(500));
        reset();
        let got = take_changes();
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got[0].contains("sent +120 ms"), "{}", got[0]);
        assert!(got[1].contains("lost for 500 ms"), "{}", got[1]);
        assert_eq!(got[2], "network tester: off");
        assert!(take_changes().is_empty());
    }

    #[test]
    fn fates() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        assert_eq!(fate(Way::Outgoing), Fate::Pass);
        assert!(!active());

        let mut c = conditions();
        c.outgoing.loss_pct = 20;
        c.outgoing.burst = 4;
        set_conditions(c);
        assert!(active());
        // Bursts are time: one datagram a tick or two (an original and its
        // copy half a tick later) lose about the same share, and a burst
        // takes both copies of a tick.
        let t0 = Instant::now();
        for per_tick in [1u32, 2] {
            let n = 200_000u32;
            let step = TICK / per_tick;
            let fates: Vec<bool> = (0..n)
                .map(|k| fate_at(Way::Outgoing, t0 + TICK * (3 * n * per_tick) + step * k) == Fate::Drop)
                .collect();
            let share = fates.iter().filter(|&&d| d).count() as f64 / n as f64 * 100.0;
            assert!((15.0..23.0).contains(&share), "{per_tick} a tick: lost {share}%");
            if per_tick == 2 {
                let pairs = fates.chunks(2).filter(|p| p[0] != p[1]).count() as f64;
                assert!(pairs / (n / 2) as f64 * 100.0 < 8.0, "a tick's two datagrams mostly share a fate");
            }
        }
        assert_eq!(fate(Way::Incoming), Fate::Pass);

        // Single losses stay per datagram.
        let mut c = Conditions::default();
        c.outgoing.loss_pct = 20;
        set_conditions(c);
        let n = 200_000;
        let dropped = (0..n).filter(|_| fate(Way::Outgoing) == Fate::Drop).count();
        let share = dropped as f64 / n as f64 * 100.0;
        assert!((19.0..21.0).contains(&share), "lost {share}%");

        let mut c = Conditions::default();
        c.incoming.delay_ms = 50;
        c.incoming.jitter_ms = 10;
        c.incoming.dup_pct = 100;
        set_conditions(c);
        match fate(Way::Incoming) {
            Fate::Deliver(d) => {
                assert_eq!(d.len(), 2);
                assert!(d.iter().all(|d| (50..=60).contains(&(d.as_millis() as u32))));
            }
            f => panic!("{f:?}"),
        }

        reset();
        drop_for(Duration::from_secs(5));
        assert!(active());
        assert_eq!(fate(Way::Incoming), Fate::Drop);
        reset();
        hold_for(Duration::from_secs(5));
        match fate(Way::Outgoing) {
            Fate::Deliver(d) => assert!(d[0] > Duration::from_secs(4)),
            f => panic!("{f:?}"),
        }
        reset();
        assert_eq!(fate(Way::Outgoing), Fate::Pass);
    }
}
