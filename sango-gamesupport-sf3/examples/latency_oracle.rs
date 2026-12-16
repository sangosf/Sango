//! A latency oracle for the direct feed, headless: in which battle step
//! each player's own press moves their player, on their own console,
//! against the step solo would move it in.
//!
//!     latency_oracle <rom.nds | rom0.nds+rom1.nds> <save0> <save1> <out prefix> [label]
//!
//! Any build, and a Red Joker / Black Ace pair of one region (one cart
//! each): the addresses are each console's own (`common/addrs.rs`).
//!
//! For a press entering seat P's input at tick t, S is the first battle
//! step on console P whose main frame (and so its pad read) starts at
//! or after t. `extra_steps` = the step the lane changed in - S. Solo
//! moves it in S + 1 (the pad read of main frame c reaches the pad
//! objects in step c + 1). Since sim version 5 the feed hands step c both
//! players' step-c pads, so the target is 0: the lane changes in S itself
//! ([`TARGET`]). Steps are counted
//! by traps at the main frame's entry, the battle step's entry and the
//! frame pacing check (read-only observers riding along every trap set,
//! `priming::set_observer`). The lane and the pad objects are read at each
//! battle step's entry, so a change seen at step k + 1's entry happened
//! in step k, however late in the tick k finished.
//!
//! The pair is primed once, captured, and every case starts from that
//! capture. A case: one seat taps out of its home column and back
//! (LEFT, then RIGHT), ~0.5 s apart, alternating the press tick's parity
//! against that console's next main frame (0: the press enters in the
//! main frame's own tick, 1: a tick before); optionally one console is
//! nudged a vblank early once fighting starts (pacing phase: its frame
//! pacing counter set to the interval, as the feed's own alignment
//! does). Each case runs three times: live, replayed from the same input
//! log (per-tick hash of both consoles' RAM must match) and replayed with
//! a forced 3-tick rollback every 7-11 ticks (must match too).
//!
//! Per case it also checks the health words (comm error bit, battle
//! state 5 = link lost, WH error, connected count) and, per step stamp,
//! that both consoles agree on lanes, HP, battle state and +0x1c (RNG2 and
//! the pacing counter are compared too; RNG2 is per console by design).
//! ORACLE_MAX_TICKS makes a long case: it runs to that many ticks (or the
//! match's end), pressing all along, instead of stopping after the presses.
//!
//! Writes `<prefix>_cases.csv`, `<prefix>_presses.csv` and a per-tick,
//! per-console `<prefix>_ticks.csv`; prints a progress line every 10 s,
//! and every case has a hard timeout.
//!
//! Environment: ORACLE_SEATS (default "0,1"), ORACLE_NUDGES ("-,0,1": no
//! nudge, console 0, console 1), ORACLE_SEEDS ("0,1"; 0 = fixed 30-tick
//! gaps and 4-tick holds, else seeded 24-36 / 3-6), ORACLE_PRESSES (16),
//! ORACLE_SETTLE (ticks of fighting before the first press, 90),
//! ORACLE_OUT / ORACLE_BACK (hex keys out of home and back, 20 / 10),
//! ORACLE_CAP (run at 60 ticks/s), ORACLE_B (seat 0 also taps B),
//! ORACLE_TIMEOUT (seconds per case, 300), ORACLE_NO_OBSERVER (no traps:
//! no presses either, for checking the prime hash is unchanged),
//! ORACLE_NO_RESTORE, ORACLE_DEBUG (state every 30 ticks), ORACLE_LR
//! (after the presses the presser taps L until its Custom Screen opens:
//! both consoles must open it, close it on the scripted confirm and fight
//! again).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sango_backend_melonds::{GameSupport, Link, Nds};
use sango_match::{keys, HostInput, Link as _};

#[path = "common/addrs.rs"]
mod addrs;

/// Scene object: the frame interval and the vblanks counted against it.
const FRAME_INTERVAL: u32 = 0x11;
const FRAME_VBLANKS: u32 = 0x12;

/// The pass target for `extra_steps` (sim version 5: the step the press
/// is read in moves the player).
const TARGET: i32 = 0;

/// System clock cycles per video frame (263 lines of 2130).
const FRAME_CYCLES: u64 = 263 * 2130;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Main,
    Step,
    Pace,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Ev {
    kind: Kind,
    tick: u32,
    ts: u64,
    own: u32,
    /// Lanes by battle side (battle step entries only).
    lane: [Option<u8>; 2],
    /// HP by side and the health words (battle step entries only).
    hp: [Option<u16>; 2],
    health: Health,
    /// Both pad objects' held word at step entry: what the previous
    /// step's feed put there.
    padobj: [u16; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Health {
    err: u8,
    state: u8,
    b1c: u32,
    rng2: [u32; 4],
    pacing: u8,
    wh: u32,
    connected: u8,
}

fn health(nds: &mut Nds) -> Health {
    let a = addrs::of(nds);
    Health {
        err: nds.read8(a.comm_error),
        state: nds.read8(a.battle + 0x14),
        b1c: nds.read32(a.battle + 0x1c),
        rng2: [0, 1, 2, 3].map(|i| nds.read32(a.rng2 + 4 * i)),
        pacing: nds.read8(a.scene + FRAME_VBLANKS),
        wh: nds.read32(a.wh_error),
        connected: nds.read8(a.connected),
    }
}

static TICK: AtomicU32 = AtomicU32::new(0);
static EVENTS: Mutex<[Vec<Ev>; 2]> = Mutex::new([Vec::new(), Vec::new()]);
/// Wall-clock ms of the last tick, for the watchdog.
static ALIVE: AtomicU64 = AtomicU64::new(0);

fn player(nds: &mut Nds, side: u8) -> Option<(u8, u16)> {
    let a = addrs::of(nds);
    if nds.read32(a.scene) != a.scene_battle {
        return None;
    }
    for slot in 0..2 {
        let obj = nds.read32(a.players + 4 * slot);
        if !(0x0200_0000..0x0240_0000).contains(&obj) {
            return None;
        }
        if nds.read8(obj + 0x28) & 1 == side {
            return Some((nds.read8(obj + 0x54), nds.read16(obj + 0xf4)));
        }
    }
    None
}

fn custom_open(nds: &mut Nds) -> bool {
    let battle = addrs::of(nds).battle;
    nds.read8(battle + 7) == 2
}

fn observe(nds: &mut Nds, kind: Kind) {
    let a = addrs::of(nds);
    if nds.read32(a.scene) != a.scene_battle {
        return;
    }
    let aid = nds.read8(a.aid);
    if aid > 1 {
        return;
    }
    let (lane, hp, health) = if kind == Kind::Step {
        let p = [0, 1].map(|s| player(nds, s));
        (p.map(|p| p.map(|p| p.0)), p.map(|p| p.map(|p| p.1)), health(nds))
    } else {
        ([None; 2], [None; 2], Health::default())
    };
    let ev = Ev {
        kind,
        tick: TICK.load(Ordering::Relaxed),
        ts: nds.sys_timestamp(),
        own: nds.read32(a.own),
        lane,
        hp,
        health,
        padobj: if kind == Kind::Step { a.pads.map(|p| nds.read16(p)) } else { [0; 2] },
    };
    EVENTS.lock().unwrap()[aid as usize].push(ev);
}

/// Every build's sites (a mixed pair's consoles run two), each handler
/// acting only on a console whose build has its site there.
fn observer() -> Vec<(u32, Box<dyn FnMut(&mut Nds)>)> {
    let site = |a: &addrs::Addrs, kind: Kind| match kind {
        Kind::Main => a.main,
        Kind::Step => a.step,
        Kind::Pace => a.pace,
    };
    let mut sites: Vec<(u32, Kind)> = Vec::new();
    for a in &addrs::ALL {
        for kind in [Kind::Main, Kind::Step, Kind::Pace] {
            if !sites.contains(&(site(a, kind), kind)) {
                sites.push((site(a, kind), kind));
            }
        }
    }
    sites
        .into_iter()
        .map(|(at, kind)| {
            let f: Box<dyn FnMut(&mut Nds)> = Box::new(move |nds: &mut Nds| {
                if site(addrs::of(nds), kind) == at {
                    observe(nds, kind)
                }
            });
            (at, f)
        })
        .collect()
}

fn state_hash(link: &mut Link) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in 0..2 {
        let nds = link.console(c);
        h = (h ^ nds.sys_timestamp()).wrapping_mul(0x0100_0000_01b3);
        for w in nds.main_ram().chunks_exact(8) {
            h = (h ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(0x0100_0000_01b3);
            h ^= h >> 29;
        }
    }
    h
}

/// A small deterministic RNG (splitmix64) for the case's spacing.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % (hi - lo + 1) as u64) as u32
    }
}

#[derive(Clone, Copy)]
struct Cfg {
    seat: usize,
    nudge: Option<usize>,
    seed: u64,
    presses: u32,
    b: bool,
    cap: bool,
    lr: bool,
}

/// Everything a run produced. The input log and nudges are what a
/// replay feeds back.
#[derive(Default)]
struct Out {
    inputs: Vec<[u32; 2]>,
    nudges: Vec<(u32, usize)>,
    /// (tick, parity aimed for)
    presses: Vec<(u32, u32)>,
    hashes: Vec<u64>,
    events: [Vec<Ev>; 2],
    /// Per tick end, per console, lanes by side.
    lanes: Vec<[[Option<u8>; 2]; 2]>,
    /// Per tick end: both consoles in a round with the Custom Screen shut.
    fighting: Vec<bool>,
    /// Per tick end, per console.
    health: Vec<[Health; 2]>,
    /// Per tick end, per console: its Custom Screen open.
    custom: Vec<[bool; 2]>,
    /// Ticks the L taps (ORACLE_LR) started.
    lr_taps: Vec<u32>,
    rollbacks: u32,
}

enum Mode<'a> {
    Live,
    Replay { log: &'a Out, rollback_every: Option<(u32, u32)> },
}

fn fighting(nds: &mut Nds) -> bool {
    let a = addrs::of(nds);
    nds.read32(a.scene) == a.scene_battle && nds.read8(a.battle) == 1 && !custom_open(nds) && player(nds, 0).is_some()
}

fn confirm_sequence() -> Vec<u32> {
    let mut q = Vec::new();
    for k in [keys::A, keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::UP, keys::A] {
        q.extend([k; 4]);
        q.extend([0; 6]);
    }
    q.reverse();
    q
}

fn tick_once(link: &mut Link, t: u32, keys_now: [u32; 2], cap: bool, frame_start: &mut Instant) {
    TICK.store(t, Ordering::Relaxed);
    link.tick(keys_now.map(|k| HostInput { keys: k, touch: None }));
    if cap {
        let next = *frame_start + Duration::from_micros(16_667);
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        }
        *frame_start = next.max(now - Duration::from_millis(100));
    }
}

fn after_tick(link: &mut Link, out: &mut Out, t: u32) {
    let lanes = [0, 1].map(|c| [0, 1].map(|s| player(link.console(c), s).map(|p| p.0)));
    let f = fighting(link.console(0)) && fighting(link.console(1));
    let h = state_hash(link);
    let i = t as usize;
    out.lanes.truncate(i);
    out.fighting.truncate(i);
    out.hashes.truncate(i);
    out.health.truncate(i);
    out.custom.truncate(i);
    out.custom.push([0, 1].map(|c| custom_open(link.console(c))));
    let hl = [0, 1].map(|c| health(link.console(c)));
    out.health.push(hl);
    out.lanes.push(lanes);
    out.fighting.push(f);
    out.hashes.push(h);
}

fn nudge(link: &mut Link, c: usize) {
    let nds = link.console(c);
    let scene = addrs::of(nds).scene;
    let interval = nds.read8(scene + FRAME_INTERVAL);
    nds.write8(scene + FRAME_VBLANKS, interval);
}

fn last_main(c: usize) -> Option<u32> {
    EVENTS.lock().unwrap()[c].iter().rev().find(|e| e.kind == Kind::Main).map(|e| e.tick)
}

fn truncate_events(from_tick: u32) {
    for evs in EVENTS.lock().unwrap().iter_mut() {
        evs.retain(|e| e.tick < from_tick);
    }
}

fn run(link: &mut Link, snap: &sango_match::Snapshot, sides: [u8; 2], cfg: Cfg, mode: Mode, deadline: Instant) -> Out {
    if std::env::var_os("ORACLE_NO_RESTORE").is_none() {
        link.restore(snap).expect("restore");
    }
    EVENTS.lock().unwrap().iter_mut().for_each(|v| v.clear());
    let mut out = Out::default();
    let mut frame_start = Instant::now();
    let mut last_progress = Instant::now();
    let started = Instant::now();

    let total = match &mode {
        Mode::Live => u32::MAX,
        Mode::Replay { log, .. } => log.inputs.len() as u32,
    };
    // Live scheduling state.
    let mut rng = Rng(cfg.seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ 0x5ad0);
    let mut confirm: [Vec<u32>; 2] = Default::default();
    let mut fighting_since: Option<u32> = None;
    let mut nudged = false;
    let mut next_after = 0u32;
    let mut hold_until = 0u32;
    let mut held_key = 0u32;
    let mut home: Option<u8> = None;
    let mut press_n = 0u32;
    let mut last_press = 0u32;
    let settle: u32 = std::env::var("ORACLE_SETTLE").ok().and_then(|v| v.parse().ok()).unwrap_or(90);
    let max_ticks: Option<u32> = std::env::var("ORACLE_MAX_TICKS").ok().and_then(|v| v.parse().ok());
    let mut last_fight = 0u32;

    let mut t = 0u32;
    while t < total {
        ALIVE.store(started.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
        if Instant::now() > deadline {
            eprintln!("TIMEOUT at tick {t}");
            std::process::exit(3);
        }
        if last_progress.elapsed() > Duration::from_secs(10) {
            println!("  .. tick {t}, {} presses, {:.0?}", out.presses.len(), started.elapsed());
            let _ = std::io::stdout().flush();
            last_progress = Instant::now();
        }
        let keys_now = match &mode {
            Mode::Replay { log, rollback_every } => {
                for &(at, c) in log.nudges.iter().filter(|n| n.0 == t) {
                    nudge(link, c);
                    out.nudges.push((at, c));
                }
                // Forced rollback: capture here, run ahead, come back,
                // and run the same ticks again.
                if let Some((every, depth)) = rollback_every {
                    if t > 0 && t % every == 0 && t + depth <= total {
                        let snap = link.snapshot(None).expect("snapshot");
                        for u in t..t + depth {
                            tick_once(link, u, log.inputs[u as usize], cfg.cap, &mut frame_start);
                            after_tick(link, &mut out, u);
                        }
                        link.restore(&snap).expect("restore");
                        truncate_events(t);
                        out.rollbacks += 1;
                    }
                }
                log.inputs[t as usize]
            }
            Mode::Live => {
                let mut k = [0u32; 2];
                let open = [custom_open(link.console(0)), custom_open(link.console(1))];
                for c in 0..2 {
                    if let Some(x) = confirm[c].pop() {
                        k[c] = x;
                    } else if open[c] {
                        confirm[c] = confirm_sequence();
                    }
                }
                let f = t > 0 && out.fighting[t as usize - 1] && confirm.iter().all(|q| q.is_empty());
                if !f {
                    fighting_since = None;
                } else {
                    let since = *fighting_since.get_or_insert(t);
                    // The phase nudge: once, 10 ticks in, on the tick right
                    // after the nudged console's main frame started.
                    if let (Some(c), false) = (cfg.nudge, nudged) {
                        if t >= since + 10 && last_main(c) == Some(t - 1) {
                            nudge(link, c);
                            out.nudges.push((t, c));
                            nudged = true;
                        }
                    }
                    let seat = cfg.seat;
                    let lane = out.lanes[t as usize - 1][seat][sides[seat] as usize];
                    if home.is_none() {
                        home = lane;
                    }
                    if t < hold_until {
                        k[seat] |= held_key;
                    } else if t >= since + settle && t >= next_after && press_n < cfg.presses && lane.is_some() {
                        // Aim at this console's next main frame: parity 0
                        // presses in its very tick, 1 a tick before.
                        let parity = press_n % 2;
                        if let Some(m) = last_main(seat) {
                            let mut due = m + 2;
                            while due < t + parity {
                                due += 2;
                            }
                            if due - parity == t {
                                let dir = |k: &str, d: u32| std::env::var(k).ok().and_then(|v| u32::from_str_radix(&v, 16).ok()).unwrap_or(d);
                                held_key = if lane == home { dir("ORACLE_OUT", keys::LEFT) } else { dir("ORACLE_BACK", keys::RIGHT) };
                                let hold = if cfg.seed == 0 { 4 } else { rng.range(3, 6) };
                                hold_until = t + hold;
                                k[seat] |= held_key;
                                out.presses.push((t, parity));
                                last_press = t;
                                press_n += 1;
                                let gap = if cfg.seed == 0 { 30 } else { rng.range(24, 36) };
                                next_after = t + gap;
                            }
                        }
                    }
                    if cfg.b && (t - since) % 100 >= 50 && (t - since) % 100 < 54 {
                        k[0] |= keys::B;
                    }
                }
                if max_ticks.is_none() && press_n >= cfg.presses && t > last_press + 40 {
                    if !cfg.lr {
                        break;
                    }
                    // The L/R check: tap L while fighting until the
                    // Custom Screen opens (the gauge may still be filling),
                    // then let the confirm close it and fight a while.
                    let opened = out.lr_taps.first().is_some_and(|&a| out.custom[a as usize..].iter().any(|c| c[0] || c[1]));
                    if !opened {
                        let tapping = out.lr_taps.last().is_some_and(|&a| t < a + 4);
                        if tapping {
                            k[cfg.seat] |= keys::L;
                        } else if f && out.lr_taps.last().map_or(true, |&a| t >= a + 40) {
                            out.lr_taps.push(t);
                            k[cfg.seat] |= keys::L;
                        }
                        if t > last_press + 3000 {
                            eprintln!("L/R: the Custom Screen never opened");
                            break;
                        }
                    } else if fighting_since.is_some_and(|s| t >= s + 60) {
                        break;
                    } else if t > last_press + 4000 {
                        eprintln!("L/R: fighting never resumed");
                        break;
                    }
                }
                // A long case (ORACLE_MAX_TICKS) runs until its cap or the
                // match's end: no fighting for 3000 ticks after some.
                if let Some(cap) = max_ticks {
                    if t > 0 && out.fighting[t as usize - 1] {
                        last_fight = t;
                    }
                    if t >= cap {
                        println!("  long case: reached the {cap}-tick cap");
                        break;
                    }
                    if press_n > 0 && t > last_fight + 3000 {
                        let st: Vec<String> = (0..2)
                            .map(|c| {
                                let nds = link.console(c);
                                let a = addrs::of(nds);
                                format!("c{c} scene {:x} battle {} +0x14 {}", nds.read32(a.scene), nds.read8(a.battle), nds.read8(a.battle + 0x14))
                            })
                            .collect();
                        println!("  long case: match over (last fighting t{last_fight}), {}", st.join(", "));
                        break;
                    }
                } else if t > 6000 + if cfg.lr { 4000 } else { 0 } || (t > 2400 && fighting_since.is_none() && press_n == 0) {
                    eprintln!("case gave up at tick {t}: {} presses", out.presses.len());
                    break;
                }
                k
            }
        };
        tick_once(link, t, keys_now, cfg.cap, &mut frame_start);
        if std::env::var_os("ORACLE_DEBUG").is_some() && t % 30 == 0 {
            let s: Vec<String> = (0..2)
                .map(|c| {
                    let nds = link.console(c);
                    let a = addrs::of(nds);
                    format!(
                        "scene {:x} b0 {} b7 {} b14 {} p0 {:?} p1 {:?}",
                        nds.read32(a.scene),
                        nds.read8(a.battle),
                        nds.read8(a.battle + 7),
                        nds.read8(a.battle + 0x14),
                        player(nds, 0),
                        player(nds, 1)
                    )
                })
                .collect();
            let n = EVENTS.lock().unwrap().iter().map(|v| v.len()).collect::<Vec<_>>();
            println!("  dbg t{t} keys {keys_now:x?} ev {n:?} lastmain {:?} {:?} f {:?} | {}", last_main(0), last_main(1), out.fighting.last(), s.join(" | "));
        }
        out.inputs.truncate(t as usize);
        out.inputs.push(keys_now);
        after_tick(link, &mut out, t);
        t += 1;
    }
    if let Mode::Replay { log, .. } = &mode {
        out.presses = log.presses.clone();
        out.lr_taps = log.lr_taps.clone();
    }
    out.events = std::mem::take(&mut *EVENTS.lock().unwrap());
    out
}

/// One console's battle steps: (pad-read tick, ts of the main frame,
/// step entry tick, own stamp, lanes at entry).
struct Steps {
    pad_tick: Vec<u32>,
    step_tick: Vec<u32>,
    own: Vec<u32>,
    lane: Vec<[Option<u8>; 2]>,
    padobj: Vec<[u16; 2]>,
}

fn steps(evs: &[Ev]) -> Steps {
    let mut s = Steps { pad_tick: vec![], step_tick: vec![], own: vec![], lane: vec![], padobj: vec![] };
    let mut main = None;
    for e in evs {
        match e.kind {
            Kind::Main => main = Some(e.tick),
            Kind::Step => {
                if let Some(m) = main.take() {
                    s.pad_tick.push(m);
                    s.step_tick.push(e.tick);
                    s.own.push(e.own);
                    s.lane.push(e.lane);
                    s.padobj.push(e.padobj);
                }
            }
            Kind::Pace => {}
        }
    }
    s
}

struct Press {
    tick: u32,
    aim: u32,
    /// Pad-read tick of S minus the press tick.
    parity: Option<u32>,
    extra: Option<i32>,
    ticks: Option<u32>,
    ticks_other: Option<u32>,
    /// Steps after S of the first step whose feed put the press in the
    /// presser's pad object (seen at the next step's entry).
    padobj_extra: Option<i32>,
    /// Ticks this console's step S reads its pad after the other's step
    /// of the same stamp (+: this console trails).
    lag: Option<i32>,
    s_tick: Option<u32>,
}

struct Analysis {
    presses: Vec<Press>,
    /// Per console: vblanks between fighting main frames -> count.
    intervals: [BTreeMap<u32, u32>; 2],
    /// Per console: fighting main frames whose next pacing check came a
    /// vblank late (the frame ran past the vblank it should have ended by).
    overruns: [u32; 2],
    /// Per console: main frame start scanline -> count.
    start_line: [BTreeMap<u32, u32>; 2],
    /// Per console, the first tick each health trip showed: comm error
    /// bit, battle state 5, WH error, connected count != 2.
    trips: [[Option<u32>; 4]; 2],
    /// Cross-console, by step stamp: per field (lanes, HP, state, +0x1c,
    /// RNG2, pacing) the steps that differed and the first one's stamp
    /// with both consoles' ticks.
    diverge: [(u32, Option<(u32, u32, u32)>); 6],
    /// Steps both consoles ran (compared above).
    common_steps: u32,
    /// First tick both consoles were fighting.
    first_fight: Option<u32>,
    /// (console, tick of the later main frame, vblanks) for every fighting
    /// interval other than 2, and (console, tick) of every overrun.
    odd: Vec<(usize, u32, u32)>,
    overrun_at: Vec<(usize, u32)>,
}

const TRIPS: [&str; 4] = ["comm_err", "state5", "wh_err", "conn!=2"];
const FIELDS: [&str; 6] = ["lane", "hp", "state", "b1c", "rng2", "pacing"];

fn analyse(o: &Out, seat: usize, sides: [u8; 2]) -> Analysis {
    let st = [steps(&o.events[0]), steps(&o.events[1])];
    let fighting = |t: u32| o.fighting.get(t as usize).copied().unwrap_or(false);
    let mut presses = Vec::new();
    for &(t, aim) in &o.presses {
        let c = seat;
        let side = sides[seat] as usize;
        let s = &st[c];
        let si = s.pad_tick.iter().position(|&p| p >= t);
        let from = s.step_tick.iter().position(|&p| p >= t);
        let before = s.lane.get(from.unwrap_or(0)).map(|l| l[side]).flatten();
        let mut actual = None;
        if let Some(f) = from {
            for i in f..s.lane.len().saturating_sub(1) {
                if s.lane[i + 1][side] != s.lane[i][side] {
                    actual = Some(i);
                    break;
                }
                if s.step_tick[i] > t + 40 {
                    break;
                }
            }
        }
        let _ = before;
        let tick_change = |cc: usize| {
            let before = o.lanes.get(t as usize - 1)?[cc][side];
            (t..(t + 40).min(o.lanes.len() as u32)).find(|&u| o.lanes[u as usize][cc][side] != before).map(|u| u - t)
        };
        let lag = si.and_then(|i| {
            let own = s.own[i];
            let j = st[1 - c].own.iter().position(|&x| x == own)?;
            Some(s.pad_tick[i] as i32 - st[1 - c].pad_tick[j] as i32)
        });
        let key = o.inputs.get(t as usize).map(|k| k[seat] as u16 & 0xf0).unwrap_or(0);
        let padobj_extra = match (si, from) {
            (Some(b), Some(f)) => (f + 1..s.lane.len().min(f + 20))
                .find(|&i| s.padobj[i].iter().any(|&p| p & key != 0))
                .map(|i| (i - 1) as i32 - b as i32),
            _ => None,
        };
        presses.push(Press {
            padobj_extra,
            tick: t,
            aim,
            parity: si.map(|i| s.pad_tick[i] - t),
            extra: match (actual, si) {
                (Some(a), Some(b)) => Some(a as i32 - b as i32),
                _ => None,
            },
            ticks: tick_change(c),
            ticks_other: tick_change(1 - c),
            lag,
            s_tick: si.map(|i| s.pad_tick[i]),
        });
    }
    let mut intervals: [BTreeMap<u32, u32>; 2] = Default::default();
    let mut overruns = [0; 2];
    let mut start_line: [BTreeMap<u32, u32>; 2] = Default::default();
    let mut odd = Vec::new();
    let mut overrun_at = Vec::new();
    for c in 0..2 {
        let evs = &o.events[c];
        let mains: Vec<&Ev> = evs.iter().filter(|e| e.kind == Kind::Main).collect();
        for w in mains.windows(2) {
            if fighting(w[0].tick) && fighting(w[1].tick) {
                let v = ((w[1].ts - w[0].ts + FRAME_CYCLES / 2) / FRAME_CYCLES) as u32;
                *intervals[c].entry(v).or_default() += 1;
                if v != 2 {
                    odd.push((c, w[1].tick, v));
                }
            }
        }
        for (i, e) in evs.iter().enumerate() {
            if e.kind != Kind::Main || !fighting(e.tick) {
                continue;
            }
            *start_line[c].entry(((e.ts % FRAME_CYCLES) / 2130) as u32).or_default() += 1;
            if let Some(p) = evs[i + 1..].iter().find(|x| x.kind == Kind::Pace) {
                if (p.ts - e.ts) * 2 > FRAME_CYCLES * 3 {
                    overruns[c] += 1;
                    overrun_at.push((c, e.tick));
                }
            }
        }
    }
    let mut trips = [[None; 4]; 2];
    for (t, h) in o.health.iter().enumerate() {
        for c in 0..2 {
            let x = &h[c];
            let hit = [x.err & 1 != 0, x.state == 5, x.wh != 0, x.connected != 2];
            for k in 0..4 {
                if hit[k] && trips[c][k].is_none() {
                    trips[c][k] = Some(t as u32);
                }
            }
        }
    }
    let mut diverge = [(0u32, None); 6];
    let mut common_steps = 0;
    let by_stamp: BTreeMap<u32, &Ev> =
        o.events[1].iter().filter(|e| e.kind == Kind::Step).map(|e| (e.own, e)).collect();
    for a in o.events[0].iter().filter(|e| e.kind == Kind::Step) {
        let Some(b) = by_stamp.get(&a.own) else { continue };
        if !fighting(a.tick) || !fighting(b.tick) {
            continue;
        }
        common_steps += 1;
        let differ = [
            a.lane != b.lane,
            a.hp != b.hp,
            a.health.state != b.health.state,
            a.health.b1c != b.health.b1c,
            a.health.rng2 != b.health.rng2,
            a.health.pacing != b.health.pacing,
        ];
        for k in 0..6 {
            if differ[k] {
                diverge[k].0 += 1;
                diverge[k].1.get_or_insert((a.own, a.tick, b.tick));
            }
        }
    }
    let first_fight = o.fighting.iter().position(|&f| f).map(|t| t as u32);
    Analysis { presses, intervals, overruns, start_line, trips, diverge, common_steps, first_fight, odd, overrun_at }
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

fn trips_str(t: &[[Option<u32>; 4]; 2]) -> String {
    let mut v = Vec::new();
    for c in 0..2 {
        for k in 0..4 {
            if let Some(at) = t[c][k] {
                v.push(format!("c{c}:{}@{at}", TRIPS[k]));
            }
        }
    }
    if v.is_empty() {
        "none".into()
    } else {
        v.join(" ")
    }
}

fn diverge_str(d: &[(u32, Option<(u32, u32, u32)>); 6]) -> String {
    let v: Vec<String> = (0..6)
        .filter(|&k| d[k].0 > 0)
        .map(|k| {
            let (own, t0, t1) = d[k].1.unwrap();
            format!("{}:{} first stamp {own:x} t{t0}/t{t1}", FIELDS[k], d[k].0)
        })
        .collect();
    if v.is_empty() {
        "agree".into()
    } else {
        v.join(" ")
    }
}

fn hist(m: &BTreeMap<u32, u32>) -> String {
    m.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(" ")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let roms = addrs::read_roms(&args[0]);
    let saves = [std::fs::read(&args[1]).expect("save0"), std::fs::read(&args[2]).expect("save1")];
    let prefix = args[3].clone();
    let label = args.get(4).cloned().unwrap_or_else(|| "pair".into());
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
    let list = |k: &str, d: &str| -> Vec<String> { env(k, d).split(',').map(|s| s.trim().to_string()).collect() };
    let timeout = Duration::from_secs(env("ORACLE_TIMEOUT", "300").parse().unwrap());
    let observed = std::env::var_os("ORACLE_NO_OBSERVER").is_none();
    let cap = std::env::var_os("ORACLE_CAP").is_some();

    // Watchdog: a tick that never returns ends the process.
    std::thread::spawn(|| {
        let mut last = 0;
        let mut since = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let now = ALIVE.load(Ordering::Relaxed);
            if now != last {
                last = now;
                since = Instant::now();
            } else if since.elapsed() > Duration::from_secs(60) {
                eprintln!("WATCHDOG: no tick for 60 s");
                std::process::exit(4);
            }
        }
    });

    sango_gamesupport_sf3::pvp::set_direct_input(true);
    if observed {
        sango_gamesupport_sf3::pvp::priming::set_observer(Some(observer));
    }
    let t0 = Instant::now();
    let rtc = std::time::UNIX_EPOCH + Duration::from_secs(1_790_000_000);
    let mut link = addrs::boot(&roms, &saves, rtc);
    let pvp = addrs::pvp(link.console(0));
    pvp.arm(&mut link, pvp.sim_version());
    let events = sango_match::telemetry::EventSink::new();
    pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, pvp.sim_version()).expect("walk");
    let sides = [0, 1].map(|c| {
        let nds = link.console(c);
        let battle = addrs::of(nds).battle;
        nds.read8(battle + 0xa) & 1
    });
    let snap = link.snapshot(None).expect("snapshot");
    println!(
        "{label} ({} / {}): primed in {:.1?}, sim_version {}, sides {sides:?}, prime hash {:016x}, observer {observed}",
        addrs::of(link.console(0)).name,
        addrs::of(link.console(1)).name,
        t0.elapsed(),
        pvp.sim_version(),
        state_hash(&mut link)
    );

    let seats: Vec<usize> = list("ORACLE_SEATS", "0,1").iter().map(|s| s.parse().unwrap()).collect();
    let nudges: Vec<Option<usize>> =
        list("ORACLE_NUDGES", "-,0,1").iter().map(|s| if s == "-" { None } else { Some(s.parse().unwrap()) }).collect();
    let seeds: Vec<u64> = list("ORACLE_SEEDS", "0,1").iter().map(|s| s.parse().unwrap()).collect();
    let presses: u32 = env("ORACLE_PRESSES", "16").parse().unwrap();
    let b = std::env::var_os("ORACLE_B").is_some();
    let lr = std::env::var_os("ORACLE_LR").is_some();

    let mut cases_csv = std::fs::File::create(format!("{prefix}_cases.csv")).unwrap();
    let mut press_csv = std::fs::File::create(format!("{prefix}_presses.csv")).unwrap();
    let mut tick_csv = std::io::BufWriter::new(std::fs::File::create(format!("{prefix}_ticks.csv")).unwrap());
    writeln!(
        tick_csv,
        "pair,seat,nudge,seed,tick,keys0,keys1,fighting,{}",
        (0..2)
            .map(|c| format!("lane_own{c},comm_err{c},state{c},b1c{c},rng2_{c},pacing{c},wh{c},conn{c}"))
            .collect::<Vec<_>>()
            .join(",")
    )
    .unwrap();
    writeln!(
        cases_csv,
        "pair,seat,nudge,seed,b,ticks,presses,deterministic,rollback_exact,rollbacks,intervals_c0,intervals_c1,overruns_c0,overruns_c1,start_line_c0,start_line_c1,nudged_at,final_hash,first_fight,trips,common_steps,diverge,health_at_first_fight_or_end,odd_intervals,overrun_ticks,lr"
    )
    .unwrap();
    writeln!(
        press_csv,
        "pair,seat,nudge,seed,press_tick,aim_parity,parity,s_pad_tick,lag,extra_steps,ticks_own,ticks_other,padobj_extra"
    )
    .unwrap();

    for &seat in &seats {
        for &nudge in &nudges {
            for &seed in &seeds {
                let cfg = Cfg { seat, nudge, seed, presses, b, cap, lr };
                let tag = format!("{label} seat {seat} nudge {} seed {seed}{}", opt(nudge), if b { " B" } else { "" });
                let c0 = Instant::now();
                let deadline = Instant::now() + timeout;
                let live = run(&mut link, &snap, sides, cfg, Mode::Live, deadline);
                let again = run(&mut link, &snap, sides, cfg, Mode::Replay { log: &live, rollback_every: None }, deadline);
                let every = 7 + (seed as u32 % 5);
                let rolled = run(
                    &mut link,
                    &snap,
                    sides,
                    cfg,
                    Mode::Replay { log: &live, rollback_every: Some((every, 3)) },
                    deadline,
                );
                let a = [analyse(&live, seat, sides), analyse(&again, seat, sides), analyse(&rolled, seat, sides)];
                let key = |x: &Analysis| {
                    (
                        x.presses.iter().map(|p| (p.extra, p.ticks, p.parity, p.lag, p.padobj_extra)).collect::<Vec<_>>(),
                        x.intervals.clone(),
                        x.overruns,
                    )
                };
                let det = live.hashes == again.hashes
                    && live.events == again.events
                    && live.health == again.health
                    && key(&a[0]) == key(&a[1]);
                let rb = live.hashes == rolled.hashes && live.health == rolled.health && key(&a[0]) == key(&a[2]);
                if !det || !rb {
                    let first = |x: &Out| live.hashes.iter().zip(&x.hashes).position(|(p, q)| p != q);
                    println!(
                        "  {tag}: MISMATCH deterministic {det} (first tick {:?}) rollback {rb} (first tick {:?})",
                        first(&again),
                        first(&rolled)
                    );
                }
                let r = &a[0];
                let hist_extra: BTreeMap<String, u32> = r.presses.iter().fold(BTreeMap::new(), |mut m, p| {
                    *m.entry(opt(p.extra)).or_default() += 1;
                    m
                });
                let guarded = [0, 1].map(|c| pvp.link_guarded(link.console(c)));
                println!(
                    "{tag}: link checks guarded {guarded:?} (end of the rollback run)",
                );
                println!(
                    "{tag}: {} ticks, {} presses, extra {:?}, intervals {} / {}, overruns {:?}, det {det}, rollback {rb} ({} forced), {:.1?}",
                    live.inputs.len(),
                    r.presses.len(),
                    hist_extra,
                    hist(&r.intervals[0]),
                    hist(&r.intervals[1]),
                    r.overruns,
                    rolled.rollbacks,
                    c0.elapsed()
                );
                let _ = std::io::stdout().flush();
                writeln!(
                    cases_csv,
                    "{label},{seat},{},{seed},{},{},{},{det},{rb},{},{},{},{},{},{},{},{},{:016x},{},{},{},{},{},{},{},{}",
                    opt(nudge),
                    b as u8,
                    live.inputs.len(),
                    r.presses.len(),
                    rolled.rollbacks,
                    hist(&r.intervals[0]),
                    hist(&r.intervals[1]),
                    r.overruns[0],
                    r.overruns[1],
                    hist(&r.start_line[0]),
                    hist(&r.start_line[1]),
                    live.nudges.first().map(|n| n.0.to_string()).unwrap_or_default(),
                    live.hashes.last().copied().unwrap_or(0),
                    opt(r.first_fight),
                    trips_str(&r.trips),
                    r.common_steps,
                    diverge_str(&r.diverge),
                    {
                        let t = r.first_fight.unwrap_or(live.health.len() as u32 - 1) as usize;
                        let h = live.health[t];
                        format!(
                            "t{t} c0 err {:x} state {} wh {:x} conn {} / c1 err {:x} state {} wh {:x} conn {}",
                            h[0].err, h[0].state, h[0].wh, h[0].connected, h[1].err, h[1].state, h[1].wh, h[1].connected
                        )
                    },
                    r.odd.iter().map(|(c, t, v)| format!("c{c}:t{t}={v}")).collect::<Vec<_>>().join(" "),
                    r.overrun_at.iter().map(|(c, t)| format!("c{c}:t{t}")).collect::<Vec<_>>().join(" "),
                    lr_str(&live)
                )
                .unwrap();
                if cfg.lr {
                    println!("  L/R: {}", lr_str(&live));
                }
                println!(
                    "  health trips {}, cross-console over {} steps: {}, first fight {:?}",
                    trips_str(&r.trips),
                    r.common_steps,
                    diverge_str(&r.diverge),
                    r.first_fight
                );
                for (t, h) in live.health.iter().enumerate() {
                    let k = live.inputs[t];
                    let mut line = format!(
                        "{label},{seat},{},{seed},{t},{:x},{:x},{}",
                        opt(nudge),
                        k[0],
                        k[1],
                        live.fighting[t] as u8
                    );
                    for c in 0..2 {
                        let x = &h[c];
                        line += &format!(
                            ",{},{:x},{},{:x},{:08x}{:08x}{:08x}{:08x},{},{:x},{}",
                            opt(live.lanes[t][c][sides[c] as usize]),
                            x.err,
                            x.state,
                            x.b1c,
                            x.rng2[0],
                            x.rng2[1],
                            x.rng2[2],
                            x.rng2[3],
                            x.pacing,
                            x.wh,
                            x.connected
                        );
                    }
                    writeln!(tick_csv, "{line}").unwrap();
                }
                tick_csv.flush().unwrap();
                for p in &r.presses {
                    writeln!(
                        press_csv,
                        "{label},{seat},{},{seed},{},{},{},{},{},{},{},{},{}",
                        opt(nudge),
                        p.tick,
                        p.aim,
                        opt(p.parity),
                        opt(p.s_tick),
                        opt(p.lag),
                        opt(p.extra),
                        opt(p.ticks),
                        opt(p.ticks_other),
                        opt(p.padobj_extra)
                    )
                    .unwrap();
                }
                // Traces: the first press off the target (S itself since sim
                // version 5), and the first odd interval and overrun.
                if let Some(p) = r.presses.iter().find(|p| p.extra != Some(TARGET)) {
                    println!(
                        "  trace: seat {seat} press @{} (aim {}, parity {:?}, extra {:?}, ticks {:?}, lag {:?})",
                        p.tick, p.aim, p.parity, p.extra, p.ticks, p.lag
                    );
                    print_trace(&live, seat, sides, p.tick.saturating_sub(3), p.tick + 10);
                }
                if let Some(&(c, t, v)) = r.odd.first() {
                    println!("  trace: first odd interval, console {c}, {v} vblanks ending at t{t}");
                    print_trace(&live, seat, sides, t.saturating_sub(6), t + 4);
                }
                if let Some(&(c, t)) = r.overrun_at.first() {
                    println!("  trace: first overrun, console {c}, main frame at t{t}");
                    print_trace(&live, seat, sides, t.saturating_sub(2), t + 5);
                }
            }
        }
    }
}

/// Ticks around one press: keys, both consoles' main frames and steps
/// (stamp, the presser's lane at entry) and lanes at tick end.
fn print_trace(o: &Out, seat: usize, sides: [u8; 2], from: u32, to: u32) {
    let side = sides[seat] as usize;
    for t in from..to.min(o.inputs.len() as u32) {
        let mut line = format!("    t{t:5} keys {:04x}/{:04x}", o.inputs[t as usize][0], o.inputs[t as usize][1]);
        for c in 0..2 {
            let evs: Vec<String> = o.events[c]
                .iter()
                .filter(|e| e.tick == t)
                .map(|e| {
                    let line = (e.ts % FRAME_CYCLES) / 2130;
                    match e.kind {
                        Kind::Main => format!("main@{line}"),
                        Kind::Pace => format!("pace@{line}"),
                        _ => format!(
                            "step{:x}@{line} lane{} padobj {:x}/{:x}",
                            e.own & 0xffff,
                            opt(e.lane[side]),
                            e.padobj[0],
                            e.padobj[1]
                        ),
                    }
                })
                .collect();
            let h = &o.health[t as usize][c];
            line += &format!(
                " | c{c} [{}] lane {} pacing {} state {}",
                evs.join(" "),
                opt(o.lanes[t as usize][c][side]),
                h.pacing,
                h.state
            );
        }
        println!("{line}");
    }
}

/// The L/R check's outcome: taps, then per console the tick its Custom
/// Screen opened and closed, and the tick both fought again; `PASS` when
/// both opened, closed and fought again.
fn lr_str(o: &Out) -> String {
    let Some(&a) = o.lr_taps.first() else {
        return "-".into();
    };
    let n = o.custom.len() as u32;
    let open = [0, 1].map(|c| (a..n).find(|&t| o.custom[t as usize][c]));
    let close = [0, 1].map(|c| open[c].and_then(|f| (f..n).find(|&t| !o.custom[t as usize][c])));
    let fight = match close {
        [Some(x), Some(y)] => (x.max(y)..n).find(|&t| o.fighting[t as usize]),
        _ => None,
    };
    let ok = fight.is_some();
    format!(
        "{} taps from t{a}, open t{}/t{}, closed t{}/t{}, fighting t{} {}",
        o.lr_taps.len(),
        opt(open[0]),
        opt(open[1]),
        opt(close[0]),
        opt(close[1]),
        opt(fight),
        if ok { "PASS" } else { "FAIL" }
    )
}
