//! The netgraph of a replay shown as the match its player played (Debug
//! tab: "Show replays as matches being played"), made up tick by tick.
//!
//! A match rolls back when the other side's input turns out otherwise
//! than guessed (the last one, held), once it comes in: so the rollbacks
//! come from the recording's own inputs, the other side's pad changing.
//! Their input for a tick comes in `lead` ticks later; the frame delay
//! covers that many of them, and the rest were guessed: the depth.
//!
//! The match's netplay log, when it is still here, gives every second's
//! ping, lead, skew, speed and deepest rollback, so the made-up graph
//! reads as that match's did (its rollbacks land on the same seconds, at
//! the same depths). Without it, a LAN's. The network conditions tester
//! adds its own on top either way.

use super::update::pvp::MetricSample;
use std::sync::Arc;

const FPS: f32 = 59.8261;
const FRAME_MS: f32 = 1000.0 / FPS;
/// How far a match guesses the other side's inputs before it waits for
/// them (the engine's ceiling).
const GUESS_CAP: i32 = 24;
/// Ticks gone past since the last sample that are still played through
/// one at a time; past that (a jump), the guessing starts over.
const CATCH_UP: u32 = 600;

/// One second of a match's netplay log (its `S` line).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Second {
    /// The match tick this second ends before.
    end: u32,
    /// Ticks run per second.
    tps: f32,
    /// The ping as the second ended, its lowest, highest and median.
    ping: [f32; 4],
    /// The deepest rollback in it.
    depth_max: u32,
    /// The lead's lowest, mean and highest.
    lead: (i32, f32, i32),
    /// The skew's lowest and highest.
    skew: (i32, i32),
    /// The frame delay it was played at.
    frame_delay: Option<u32>,
}

/// A match's netplay log, as far as the netgraph reads it.
#[derive(Debug, PartialEq)]
pub struct MatchLog {
    seconds: Vec<Second>,
    /// Each second's rollbacks, and their mean depth (when the log has
    /// them: `has_rollbacks`).
    rollbacks: Vec<u32>,
    has_rollbacks: bool,
    depth_mean: Vec<f32>,
    /// The frame delay it started at.
    frame_delay: Option<u32>,
}

/// What [`MatchLog::parse`] reads of a log's header, to tell which match
/// it is.
#[derive(Debug, PartialEq)]
struct LogHeader {
    /// "you are P1" = 0.
    seat: Option<u8>,
    /// When the log started, in unix seconds.
    started: Option<i64>,
}

impl MatchLog {
    fn parse(text: &str) -> (LogHeader, Self) {
        let mut header = LogHeader { seat: None, started: None };
        let mut frame_delay = None;
        let mut columns: Vec<&str> = Vec::new();
        let mut seconds = Vec::new();
        let (mut rollbacks, mut depth_mean) = (Vec::new(), Vec::new());
        let mut tick = 0u32;
        let mut prev_secs: Option<f32> = None;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("# started ") {
                header.started = chrono::DateTime::parse_from_str(rest.trim(), "%Y-%m-%d %H:%M:%S %:z")
                    .ok()
                    .map(|t| t.timestamp());
            } else if let Some(rest) = line.strip_prefix("# you are P") {
                header.seat = rest.chars().next().and_then(|c| c.to_digit(10)).and_then(|n| (n as u8).checked_sub(1));
                frame_delay = rest
                    .split("frame delay ")
                    .nth(1)
                    .and_then(|r| r.split_whitespace().next())
                    .and_then(|n| n.parse().ok());
            } else if let Some(rest) = line.strip_prefix("# S columns:") {
                columns = rest.split_whitespace().collect();
            } else if line.starts_with("S ") && !columns.is_empty() {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let at = |name: &str| columns.iter().position(|c| *c == name).and_then(|i| fields.get(i).copied());
                let num = |name: &str| at(name).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite());
                let Some(ticks) = at("ticks").and_then(|v| v.parse::<u32>().ok()) else { continue };
                let secs = num("secs");
                tick += ticks;
                let last: Option<&Second> = seconds.last();
                let tps = match (secs, prev_secs) {
                    (Some(now), Some(before)) if now > before => (ticks as f32 / (now - before)).clamp(0.0, 70.0),
                    _ => FPS,
                };
                prev_secs = secs.or(prev_secs);
                let ping = ["ping_ms", "ping_min_ms", "ping_max_ms", "ping_median_ms"];
                let ping = std::array::from_fn(|i| num(ping[i]).or(last.map(|s| s.ping[i])).unwrap_or(0.0));
                let int = |name: &str, or: i32| num(name).map_or(or, |v| v.round() as i32);
                let lead_or = last.map_or((1, 1.0, 1), |s| s.lead);
                let delay_or = last.map_or(frame_delay, |s| s.frame_delay);
                let skew_or = last.map_or((0, 0), |s| s.skew);
                rollbacks.push(num("rollbacks").map_or(0, |v| v.max(0.0) as u32));
                depth_mean.push(num("depth_avg").unwrap_or(0.0));
                seconds.push(Second {
                    end: tick,
                    tps,
                    ping,
                    depth_max: num("depth_max").map_or(0, |v| v.max(0.0) as u32),
                    lead: (
                        int("lead_min", lead_or.0),
                        num("lead_avg").unwrap_or(lead_or.1),
                        int("lead_max", lead_or.2),
                    ),
                    skew: (int("skew_min", skew_or.0), int("skew_max", skew_or.1)),
                    frame_delay: num("frame_delay").map(|v| v.max(0.0) as u32).or(delay_or),
                });
            }
        }
        // The one it was played at from the first tick, when the lines say.
        let frame_delay = seconds.first().and_then(|s: &Second| s.frame_delay).or(frame_delay);
        let has_rollbacks = columns.contains(&"rollbacks") && !seconds.is_empty();
        (header, Self { seconds, rollbacks, has_rollbacks, depth_mean, frame_delay })
    }

    /// Ticks the log covers.
    fn ticks(&self) -> u32 {
        self.seconds.last().map_or(0, |s| s.end)
    }

    /// The netplay log of the match a recording was made of, if it is
    /// still in `dir` (or its `kept` folder): from the recorder's seat `seat`, as long as the
    /// recording's `ticks`, and opened right after the recording was
    /// named (`named`, the local time its file name starts with, both
    /// written as the match starts) or, for a renamed recording, after
    /// its match clock `ts_ms` (the offerer's Ready, on their clock).
    pub fn find(
        dir: &std::path::Path,
        named: Option<chrono::NaiveDateTime>,
        ts_ms: u64,
        seat: u8,
        ticks: usize,
    ) -> Option<(std::path::PathBuf, Self)> {
        use std::io::BufRead as _;
        let ts = (ts_ms / 1000) as i64;
        let suffix = format!("_p{}.log", seat + 1);
        // How far after (false) or before (true) it opened.
        let mut near: Vec<((bool, i64), std::path::PathBuf)> = Vec::new();
        // `kept/` holds logs put aside by hand: only the newest 40 stay in
        // `dir` itself.
        let dirs = [dir.to_path_buf(), dir.join("kept")];
        for entry in dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(stamp) = name.strip_prefix("netplay_").and_then(|n| n.strip_suffix(&suffix)) else {
                continue;
            };
            let off = match (named, chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d_%H-%M-%S").ok()) {
                // Both named in local time on this PC, the recording first.
                (Some(named), Some(stamp)) => {
                    let off = (stamp - named).num_seconds();
                    if !(0..=120).contains(&off) {
                        continue;
                    }
                    (false, off)
                }
                // From its header: when it started, against the match clock.
                _ => {
                    let Ok(file) = std::fs::File::open(entry.path()) else { continue };
                    let head: String = std::io::BufReader::new(file)
                        .lines()
                        .take(4)
                        .map_while(Result::ok)
                        .collect::<Vec<_>>()
                        .join("\n");
                    let Some(started) = Self::parse(&head).0.started else { continue };
                    // After it, or a little before on a clock that's off.
                    let off = started - ts;
                    if !(-120..=1800).contains(&off) {
                        continue;
                    }
                    (off < 0, off.abs())
                }
            };
            near.push((off, entry.path()));
        }
        // The nearest that is this match's.
        near.sort();
        near.into_iter().find_map(|(_, path)| {
            let text = std::fs::read_to_string(&path).ok()?;
            let (header, log) = Self::parse(&text);
            let covered = log.ticks() as usize;
            (header.seat == Some(seat) && covered > 0 && covered <= ticks + 60 && covered + 1200 >= ticks)
                .then_some((path, log))
        })
    }

    /// The frame delay the match was played at, at `tick`.
    pub fn frame_delay_at(&self, tick: u32) -> Option<u32> {
        self.second(tick).and_then(|(_, s)| s.frame_delay).or(self.frame_delay)
    }

    fn second(&self, tick: u32) -> Option<(usize, &Second)> {
        let i = self.seconds.partition_point(|s| s.end <= tick).min(self.seconds.len().checked_sub(1)?);
        Some((i, &self.seconds[i]))
    }
}

/// The same numbers for the same tick, different from one to the next
/// (splitmix64, one stream per salt).
fn roll(n: u64, salt: u64) -> f32 {
    let mut z = n.wrapping_mul(16).wrapping_add(salt).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f32 / (1u64 << 53) as f32
}

/// The skew at tick `at` of a second `len` ticks long whose skew ran from
/// `range.0` to `range.1` (second `sec`): a match's moves in steps it
/// holds, not tick by tick. Level at the value nearest 0, it steps out to
/// the second's lowest and its highest once each, for a few ticks to a
/// fifth of the second.
fn steady_skew(sec: u64, at: u32, len: u32, range: (i32, i32)) -> i32 {
    let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
    let level = 0.clamp(lo, hi);
    let step = |value: i32, salt: u64| {
        let width = (4.0 + roll(sec, salt) * len as f32 * 0.2) as u32;
        let from = (roll(sec, salt + 1) * len.saturating_sub(width) as f32) as u32;
        (value != level && at >= from && at < from + width).then_some(value)
    };
    step(hi, 12).or_else(|| step(lo, 14)).unwrap_or(level)
}

/// One tick as the match read it before the tester's own.
#[derive(Clone, Copy)]
struct Base {
    ping: f32,
    lead: i32,
    skew: i32,
    tps: f32,
    /// The deepest rollback its second had (the log's).
    depth_max: Option<u32>,
}

/// The made-up network of a replay shown as a match, carried from tick to
/// tick: what the other side's inputs are, how far they have come in.
#[derive(Default)]
pub struct MadeUpNet {
    /// The other side's input (pad and stylus), tick by tick.
    remote: Arc<Vec<sango_replay::stream::Input>>,
    /// The match's own netplay log, when found.
    log: Option<Arc<MatchLog>>,
    /// The last tick sampled.
    tick: Option<u32>,
    /// The last tick of theirs that has come in.
    frontier: i64,
    /// Ticks their inputs have been held up (a cut, a freeze, a lag
    /// spike, a lost datagram).
    starved: u32,
    /// Held up by a freeze or a spike (they all come in at its end), not
    /// a cut (they never do).
    held: bool,
    /// Ticks a lost datagram's input still waits.
    late: u32,
    /// The last ping heard; a match keeps showing it while nothing comes.
    ping: Option<u128>,
    /// The match's own rollbacks (tick, depth), from its log, when it
    /// has them.
    exact: Option<Vec<(u32, u32)>>,
}

impl MadeUpNet {
    /// For a recording whose other side pressed `remote`, tick by tick,
    /// with its match's netplay log when it is still here.
    pub fn new(remote: Vec<sango_replay::stream::Input>, log: Option<MatchLog>) -> Self {
        let mut net = Self {
            remote: Arc::new(remote),
            log: log.map(Arc::new),
            ..Self::default()
        };
        net.exact = net.exact_depths();
        net
    }

    fn base(&self, t: u32) -> Base {
        let n = t as u64;
        let Some((i, s)) = self.log.as_ref().and_then(|l| l.second(t)) else {
            // A LAN: a ping of a millisecond or two, their inputs in a
            // tick or so.
            return Base {
                ping: 1.0 + roll(n, 0) * 2.0,
                lead: 1 + (roll(n, 2) < 0.3) as i32,
                // Level, but for a short step off it now and then.
                skew: steady_skew(n / 120, (t % 120) as u32, 120, if roll(n / 120, 15) < 0.3 { (-1, 1) } else { (0, 0) }),
                tps: FPS + (roll(n, 8) - 0.5) * 0.2,
                depth_max: None,
            };
        };
        let start = if i == 0 { 0 } else { self.log.as_ref().unwrap().seconds[i - 1].end };
        let len = s.end.saturating_sub(start).max(1);
        let at = t.saturating_sub(start);
        let sec = i as u64;
        // Ping: about its median, at its highest and lowest once each,
        // ending on what it read as the second ended.
        let [last, lo, hi, median] = s.ping;
        let ping = if at + 1 >= len {
            last
        } else if at == (roll(sec, 10) * len as f32) as u32 {
            hi
        } else if at == (roll(sec, 11) * len as f32) as u32 {
            lo
        } else {
            (median + (roll(n, 0) - 0.5) * (hi - lo).min(12.0) * 0.5).clamp(lo.min(hi), hi.max(lo))
        };
        // Lead: its mean's two sides, mixed to the mean, now and then its
        // highest or lowest.
        let (lead_lo, lead_avg, lead_hi) = s.lead;
        let floor = lead_avg.floor();
        let r = roll(n, 1);
        let lead = if r < 0.02 {
            lead_hi
        } else if r < 0.03 {
            lead_lo
        } else if roll(n, 2) < lead_avg - floor {
            floor as i32 + 1
        } else {
            floor as i32
        };
        let skew = steady_skew(sec, at, len, s.skew);
        Base {
            ping,
            lead,
            skew,
            tps: s.tps + (roll(n, 8) - 0.5) * 0.2,
            depth_max: Some(s.depth_max).filter(|d| *d > 0),
        }
    }

    fn remote_at(&self, k: i64) -> sango_replay::stream::Input {
        let last = self.remote.len().saturating_sub(1);
        self.remote.get((k.max(0) as usize).min(last)).copied().unwrap_or_default()
    }

    /// The frame delay the match was played at, at `tick`, from its log.
    pub fn log_frame_delay(&self, tick: u32) -> Option<u32> {
        self.log.as_ref()?.frame_delay_at(tick)
    }

    /// Back to how far their inputs would have come by `tick`, with
    /// nothing held up.
    fn restart(&mut self, tick: u32) {
        self.frontier = tick as i64 - self.base(tick).lead as i64;
        self.starved = 0;
        self.held = false;
        self.late = 0;
    }

    /// One tick of the match, `t`: whatever of their inputs comes in, and
    /// the rollback it makes, if any. `fresh` false is the same tick again
    /// (nothing comes in).
    fn step(&mut self, t: u32, fresh: bool, net: &Net) -> (Base, f32, u32) {
        let n = t as u64;
        let c = &net.conditions;
        let base = self.base(t);
        let extra = (c.outgoing.delay_ms + c.incoming.delay_ms) as f32
            + roll(n, 3) * c.outgoing.jitter_ms as f32
            + roll(n, 4) * c.incoming.jitter_ms as f32;
        let rtt = base.ping + extra;
        let lead = base.lead + (extra / 2.0 / FRAME_MS).round() as i32;
        // A lag spike holds everything for its length, every so often.
        let spiking = c.spike_every_s > 0 && c.spike_ms > 0 && {
            let period = (c.spike_every_s as f32 * 1000.0 / FRAME_MS).max(1.0) as u64;
            ((n % period) as f32 * FRAME_MS) < c.spike_ms as f32
        };
        // A lost datagram's input comes a tick or a burst late (its
        // copies are lost with it).
        if fresh && roll(n, 5) * 100.0 < (c.outgoing.loss_pct + c.incoming.loss_pct) as f32 {
            self.late = self.late.max(c.outgoing.burst.max(c.incoming.burst).max(1) as u32);
        }
        if !fresh || net.cut || net.frozen || spiking || self.late > 0 {
            // Nothing comes in: the inputs this side waits on pile up.
            if fresh {
                self.starved += 1;
                self.held |= !net.cut;
                self.late = self.late.saturating_sub(1);
            }
            return (base, rtt, 0);
        }
        let reach = (t as i64 - lead as i64).max(self.frontier);
        // Their inputs up to `reach` come in: the first that isn't the
        // one guessed (their last, held) rolls back from there, as far as
        // the delay didn't cover it.
        let guessed = self.remote_at(self.frontier);
        let mut depth = 0;
        if let Some(k) = (self.frontier + 1..=reach).find(|&k| self.remote_at(k) != guessed) {
            let ahead = t as i64 - k - net.frame_delay as i64;
            if ahead > 0 {
                let cap = if net.quiet { base.depth_max.map_or(GUESS_CAP, |d| d as i32) } else { GUESS_CAP };
                depth = ahead.min(cap as i64) as u32;
            }
        }
        self.ping = Some(if self.starved > 0 && self.held {
            // Held ones answer late: the ping reads the wait.
            (rtt + self.starved as f32 * FRAME_MS).round() as u128
        } else {
            rtt.round() as u128
        });
        self.starved = 0;
        self.held = false;
        self.frontier = reach;
        (base, rtt, depth)
    }

    /// The rollbacks the match had, tick and depth, played through with
    /// nothing added at its own frame delay: each second whose rollbacks
    /// came out as many as its log line's gets that line's depths (as
    /// many at its deepest, its mean).
    fn exact_depths(&self) -> Option<Vec<(u32, u32)>> {
        let log = self.log.clone().filter(|l| l.has_rollbacks)?;
        let start_delay = log.frame_delay?;
        let mut sim = Self {
            remote: self.remote.clone(),
            log: Some(log.clone()),
            ..Self::default()
        };
        let mut net = Net {
            conditions: Default::default(),
            cut: false,
            frozen: false,
            frame_delay: start_delay,
            // Each at most its second's deepest.
            quiet: true,
        };
        let ticks = self.remote.len() as u32;
        sim.restart(0);
        let mut events: Vec<(u32, u32)> = (0..ticks)
            .filter_map(|t| {
                // At the frame delay it was played at then.
                net.frame_delay = log.frame_delay_at(t).unwrap_or(start_delay);
                let (_, _, depth) = sim.step(t, true, &net);
                (depth > 0).then_some((t, depth))
            })
            .collect();
        // A rollback that landed a tick or two over a second's edge goes
        // back over it, when that evens both seconds' counts with the log.
        let count = |events: &[(u32, u32)], i: usize| {
            let start = if i == 0 { 0 } else { log.seconds[i - 1].end };
            let end = log.seconds[i].end;
            events.partition_point(|e| e.0 < end) - events.partition_point(|e| e.0 < start)
        };
        for i in 0..log.seconds.len().saturating_sub(1) {
            let (Some(&a), Some(&b)) = (log.rollbacks.get(i), log.rollbacks.get(i + 1)) else { continue };
            let (have_a, have_b) = (count(&events, i), count(&events, i + 1));
            let edge = log.seconds[i].end;
            if have_a == a as usize + 1 && have_b + 1 == b as usize {
                // The last of `i` over the edge, if it is close and the
                // tick there is free.
                let at = events.partition_point(|e| e.0 < edge);
                if at > 0 && edge - events[at - 1].0 <= 3 && events.get(at).is_none_or(|e| e.0 > edge) {
                    events[at - 1].0 = edge;
                }
            } else if have_a + 1 == a as usize && have_b == b as usize + 1 {
                let at = events.partition_point(|e| e.0 < edge);
                if edge > 0 && at < events.len() && events[at].0 - edge <= 2 && (at == 0 || events[at - 1].0 < edge - 1) {
                    events[at].0 = edge - 1;
                }
            }
        }
        // A second with more than the log's (two of their changes the
        // match took in one go): its shallowest ones go.
        let mut drop = Vec::new();
        for (i, second) in log.seconds.iter().enumerate() {
            let Some(&want) = log.rollbacks.get(i) else { continue };
            let start = if i == 0 { 0 } else { log.seconds[i - 1].end };
            let (a, b) = (events.partition_point(|e| e.0 < start), events.partition_point(|e| e.0 < second.end));
            let extra = (b - a).saturating_sub(want as usize);
            let mut these: Vec<usize> = (a..b).collect();
            these.sort_by_key(|&j| (events[j].1, std::cmp::Reverse(j)));
            drop.extend(these.into_iter().take(extra));
        }
        drop.sort_unstable();
        let mut j = 0;
        let mut at = 0;
        events.retain(|_| {
            let keep = drop.get(j) != Some(&at);
            if !keep {
                j += 1;
            }
            at += 1;
            keep
        });
        // One with fewer (two changes the match took a tick apart, taken
        // here in one go): the next tick rolls back too.
        let mut added = Vec::new();
        for (i, second) in log.seconds.iter().enumerate() {
            let Some(&want) = log.rollbacks.get(i) else { continue };
            let start = if i == 0 { 0 } else { log.seconds[i - 1].end };
            let (a, b) = (events.partition_point(|e| e.0 < start), events.partition_point(|e| e.0 < second.end));
            let mut short = (want as usize).saturating_sub(b - a);
            for j in a..b {
                let (t, depth) = events[j];
                let free = t + 1 < second.end && events.get(j + 1).is_none_or(|e| e.0 > t + 1);
                if short > 0 && free {
                    added.push((t + 1, depth));
                    short -= 1;
                }
            }
        }
        events.extend(added);
        events.sort_unstable();
        let mut from = 0;
        for (i, second) in log.seconds.iter().enumerate() {
            let to = from + events[from..].partition_point(|e| e.0 < second.end);
            let these = &mut events[from..to];
            from = to;
            let (Some(rollbacks), Some(mean)) = (log.rollbacks.get(i), log.depth_mean.get(i)) else { continue };
            if these.len() != *rollbacks as usize || these.is_empty() || second.depth_max == 0 {
                continue;
            }
            let deepest = second.depth_max;
            let n = these.len() as u32;
            let want = ((mean * n as f32).round() as u32).clamp(n, n * deepest);
            for e in these.iter_mut() {
                e.1 = e.1.clamp(1, deepest);
            }
            // Its deepest one at the log's deepest, when the mean leaves
            // room for it; the rest evened out to the mean.
            let room = want.checked_sub(deepest).is_some_and(|rest| rest >= n - 1 && rest <= (n - 1) * deepest);
            let pinned = (n == 1 || room)
                .then(|| (0..these.len()).max_by_key(|&i| (these[i].1, std::cmp::Reverse(i))))
                .flatten();
            if let Some(i) = pinned {
                these[i].1 = deepest;
            }
            let mut sum: u32 = these.iter().map(|e| e.1).sum();
            let free = |i: usize| pinned != Some(i);
            while sum < want {
                let Some(i) = (0..these.len()).filter(|&i| free(i) && these[i].1 < deepest).min_by_key(|&i| these[i].1)
                else {
                    break;
                };
                these[i].1 += 1;
                sum += 1;
            }
            while sum > want {
                let Some(i) = (0..these.len()).filter(|&i| free(i) && these[i].1 > 1).max_by_key(|&i| these[i].1) else {
                    break;
                };
                these[i].1 -= 1;
                sum -= 1;
            }
        }
        Some(events)
    }

    /// The sample for the replay at tick `tick`, at frame delay
    /// `frame_delay`: the ticks since the last one played through.
    pub(in crate::session) fn sample(&mut self, frame_delay: u32, tick: u32) -> MetricSample {
        use sango_net::netsim;
        let (outage, hold) = netsim::pending();
        let net = Net {
            conditions: netsim::conditions(),
            cut: outage.is_some(),
            frozen: hold.is_some(),
            frame_delay,
            // The log's depths hold while the tester adds nothing and the
            // frame delay is the match's.
            quiet: !netsim::active()
                && self.log.as_ref().is_some_and(|l| l.frame_delay_at(tick).is_none_or(|d| d == frame_delay)),
        };
        let first = match self.tick {
            Some(last) if tick > last && tick - last <= CATCH_UP => last + 1,
            Some(last) if tick == last => tick,
            // A jump, or the start: their inputs as far as they'd have come.
            _ => {
                self.restart(tick);
                tick
            }
        };
        let fresh = self.tick != Some(tick);
        self.tick = Some(tick);
        let mut depth = 0u32;
        let mut last = None;
        for t in first..=tick {
            let (base, rtt, d) = self.step(t, fresh, &net);
            depth = depth.max(d);
            last = Some((base, rtt));
        }
        if let (true, Some(exact)) = (net.quiet, &self.exact) {
            // As the match had them, while nothing is added to it.
            let from = if fresh { first } else { tick + 1 };
            let at = exact.partition_point(|e| e.0 < from);
            depth = exact[at..].iter().take_while(|e| e.0 <= tick).map(|e| e.1).max().unwrap_or(0);
        }
        let (base, rtt) = last.unwrap_or_else(|| (self.base(tick), 0.0));
        let mut tps = base.tps;
        let mut lead = (tick as i64 - self.frontier).max(0) as i32;
        if lead > frame_delay as i32 + GUESS_CAP {
            // Past the guessing: the match waits for them.
            lead = frame_delay as i32 + GUESS_CAP;
            tps = roll(tick as u64, 9) * 6.0;
        }
        // A slow PC (the tester's late frame, slow rollbacks) drops ticks.
        let stall = netsim::stall_for(depth > 0);
        if !stall.is_zero() {
            tps = tps.min(1000.0 / (FRAME_MS + stall.as_secs_f32() * 1000.0));
        }
        if self.ping.is_none() {
            self.ping = Some(rtt.round() as u128);
        }
        MetricSample {
            tps,
            fps_target: FPS,
            ping_ms: self.ping,
            round: Some((base.skew, depth, lead)),
        }
    }
}

/// What the network is doing this sample, as the tester has it.
struct Net {
    conditions: sango_net::netsim::Conditions,
    /// Every datagram lost (a cut).
    cut: bool,
    /// Every datagram held (a freeze).
    frozen: bool,
    frame_delay: u32,
    /// Nothing added to the match's own log at its own frame delay.
    quiet: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Sango netplay log, version 0.9.8-61-dev
# started 2026-12-21 06:11:57 +01:00
# you are P1; P1 CRRE rev 0; P2 CRBE rev 0; match type (0, 1); frame delay 3 at start
# S columns: S secs ticks tick_avg_ms ping_ms ping_min_ms ping_max_ms ping_median_ms rollbacks depth_avg depth_max lead_min lead_avg lead_max skew_min skew_max
S 2.310 1 0.31 130 130 130 130 0 0.00 0 0 0.00 0 0 0
S 3.321 59 2.94 105 52 157 95 0 0.00 0 1 nan 5 -3 13
S 4.324 60 3.20 138 99 172 134 2 1.50 2 4 4.70 5 -1 1
";

    #[test]
    fn a_match_log_reads_its_seconds() {
        let (header, log) = MatchLog::parse(LOG);
        assert_eq!(header.seat, Some(0));
        assert_eq!(header.started, Some(1797829917));
        assert_eq!(log.frame_delay, Some(3));
        assert_eq!(log.seconds.len(), 3);
        assert_eq!(log.ticks(), 120);
        let s = log.seconds[2];
        assert_eq!(s.end, 120);
        assert_eq!(s.ping, [138.0, 99.0, 172.0, 134.0]);
        assert_eq!(s.depth_max, 2);
        assert_eq!(s.lead, (4, 4.7, 5));
        assert_eq!(s.skew, (-1, 1));
        assert!((s.tps - 60.0 / 1.003).abs() < 0.01);
        // A nan keeps the second before's.
        assert_eq!(log.seconds[1].lead, (1, 0.0, 5));
        assert_eq!(log.second(119).map(|(i, _)| i), Some(2));
        assert_eq!(log.second(60).map(|(i, _)| i), Some(2));
        assert_eq!(log.second(59).map(|(i, _)| i), Some(1));
        assert_eq!(log.second(9999).map(|(i, _)| i), Some(2));
    }

    #[test]
    fn rollbacks_come_when_their_input_changes() {
        // Their pad changes at tick 200 and nowhere else; on a LAN the
        // frame delay covers it, at a ping like the log's it doesn't.
        use sango_replay::stream::Input;
        let mut remote = vec![Input::keys(0); 400];
        remote[200..].fill(Input::keys(1));
        let mut lan = MadeUpNet::new(remote.clone(), None);
        let lan_depths: Vec<u32> = (0..400).map(|t| lan.sample(3, t).round.unwrap().1).collect();
        assert!(lan_depths.iter().all(|d| *d == 0), "{lan_depths:?}");

        let far = "# started 2026-12-21 06:11:57 +01:00
# you are P1; frame delay 3 at start
# S columns: S secs ticks ping_ms ping_min_ms ping_max_ms ping_median_ms depth_max lead_min lead_avg lead_max skew_min skew_max
S 1 400 130 125 140 132 2 5 5.0 5 0 0
";
        let (_, log) = MatchLog::parse(far);
        let mut net = MadeUpNet::new(remote, Some(log));
        let depths: Vec<(u32, u32)> =
            (0..400).map(|t| (t, net.sample(3, t).round.unwrap().1)).filter(|(_, d)| *d > 0).collect();
        // Their tick 200 comes in at 205, two ticks past the delay.
        assert_eq!(depths, vec![(205, 2)]);
    }

    #[test]
    fn each_second_gets_its_logged_rollbacks() {
        use sango_replay::stream::Input;
        // Their pad changes at ticks 10, 30 and 70; at a lead of 5 and a
        // frame delay of 3 each would roll back 2, but the log says the
        // first second had a 1 and a 2 and the next a 3.
        let mut remote = vec![Input::keys(0); 120];
        remote[10..30].fill(Input::keys(1));
        remote[30..70].fill(Input::keys(2));
        remote[70..].fill(Input::keys(3));
        let text = "# started 2026-12-21 06:11:57 +01:00
# you are P2; frame delay 3 at start
# S columns: S secs ticks ping_ms ping_min_ms ping_max_ms ping_median_ms rollbacks depth_avg depth_max lead_min lead_avg lead_max skew_min skew_max frame_delay
S 1 60 130 125 140 132 2 1.50 2 5 5.0 5 0 0 3
S 2 60 130 125 140 132 1 3.00 3 5 5.0 5 0 0 3
";
        let (header, log) = MatchLog::parse(text);
        assert_eq!(header.seat, Some(1));
        let mut net = MadeUpNet::new(remote, Some(log));
        assert_eq!(net.log_frame_delay(0), Some(3));
        let mut seconds = [Vec::new(), Vec::new()];
        for t in 0..120 {
            let depth = net.sample(3, t).round.unwrap().1;
            if depth > 0 {
                seconds[(t / 60) as usize].push(depth);
            }
        }
        seconds[0].sort();
        assert_eq!(seconds, [vec![1, 2], vec![3]]);
    }
}
