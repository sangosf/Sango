//! When each console of a Sango pair starts the battle music, headless: a
//! pair walked into a Wave Battle at a given game half (sim version), with
//! read-only traps on the sound engine (`priming::set_observer`).
//!
//! The music is started by the game's sound thread: the start handler
//! `0x0200511c` (r0 = the music's ID) takes a sequence player and prepares
//! it through the engine's `SND_PrepareSeq` wrapper `0x02001ad0`, called
//! from `0x02005324` (return address `0x02005329`) with r0 = the player.
//! The sound engine is at the same addresses in all four builds (RE notes
//! `docs/sound.md`). Each event is stamped with the pair's tick (0 the
//! first tick after boot), counted by a display filter's per-tick observe
//! (reads nothing, edits nothing), and with the console's own vblank
//! count (`HW_VBLANK_COUNT_BUF`, `0x027ffc3c`) for comparison. The
//! console is told by its wireless aid (the host, console 0, is aid 0),
//! valid from the link up.
//!
//! After the walk (the first round's start on both) the pair runs on idle
//! with the first Custom Screen open, and each tick both consoles' music
//! players are compared in the ARM7's sound driver (`SNDi_Work`, US
//! `0x03807ee0`, JP `0x03807d18`: the player at +0x540 + 0x24 n, its
//! tracks at +0x780 + 0x40 n), main-RAM pointers made relative and the
//! track numbers left out, at tick offsets -4..4: offset 0 all equal means
//! the two consoles' music is in step.
//!
//!     music_start <rom.nds | rom0.nds+rom1.nds> <save0> <save1> [sims 10,9] [ticks after 900]

use std::sync::Mutex;

use tango_backend_melonds::{GameSupport, Nds};
use tango_match::{HostInput, Link as _};

#[path = "common/addrs.rs"]
mod addrs;

/// `HW_VBLANK_COUNT_BUF`: the vblanks since boot.
const VBLANK_COUNT: u32 = 0x027f_fc3c;
/// The music start handler (Thumb), r0 = the music's ID.
const MUSIC_START: u32 = 0x0200_511c;
/// The engine's `SND_PrepareSeq` wrapper, r0 = the sequence player.
const PREPARE: u32 = 0x0200_1ad0;
/// Its return address from the music start handler.
const PREPARE_FROM_MUSIC: u32 = 0x0200_5329;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// The music start handler ran (value = the music's ID).
    Start,
    /// The music's sequence player was prepared (value = the player).
    Prepare,
    /// Battle round init, `state = 1` (value 0).
    RoundStart,
    /// Debug: a sound command taken by the sound thread (value =
    /// command << 24 | its first argument's low 24 bits).
    Cmd,
    /// Debug: any prepare (value = return address).
    PrepareAny,
}

#[derive(Clone, Copy, Debug)]
struct Ev {
    kind: Kind,
    aid: u8,
    tick: u32,
    vbc: u32,
    value: u32,
    in_battle: bool,
    battle_state: u8,
}

static EVENTS: Mutex<Vec<Ev>> = Mutex::new(Vec::new());

/// Ticks the pair has finished: a trap during a tick reads that tick's
/// index here.
static TICKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Counts the pair's ticks: `Link::tick` calls `observe` after every one.
struct TickCounter;

impl tango_backend_melonds::DisplayFilter for TickCounter {
    fn observe(&self, _link: &mut tango_backend_melonds::Link) {
        TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    fn apply(&self, _seat: usize, _frame: &mut [u8], _scale: usize) {}
}

fn record(nds: &mut Nds, kind: Kind, value: u32) {
    let a = addrs::of(nds);
    let ev = Ev {
        kind,
        aid: nds.read8(a.aid) & 1,
        tick: TICKS.load(std::sync::atomic::Ordering::Relaxed),
        vbc: nds.read32(VBLANK_COUNT),
        value,
        in_battle: nds.read32(a.scene) == a.scene_battle,
        battle_state: nds.read8(a.battle),
    };
    EVENTS.lock().unwrap().push(ev);
}

/// Battle round init, just after `state = 1`, per build (`Layout::round_start`).
fn round_start_site(name: &str) -> u32 {
    match name {
        "rj us" => 0x0212_d27a,
        "ba us" => 0x0212_d25a,
        "rj jp" => 0x0212_717a,
        _ => 0x0212_715a,
    }
}

fn observer() -> Vec<(u32, Box<dyn FnMut(&mut Nds)>)> {
    let mut traps: Vec<(u32, Box<dyn FnMut(&mut Nds)>)> = vec![
        (MUSIC_START, Box::new(|nds: &mut Nds| {
            let id = nds.reg(0);
            record(nds, Kind::Start, id);
        })),
        (PREPARE, Box::new(|nds: &mut Nds| {
            if nds.reg(14) == PREPARE_FROM_MUSIC {
                let player = nds.reg(0);
                record(nds, Kind::Prepare, player);
            } else if std::env::var_os("MUSIC_START_DUMP").is_some() {
                let lr = nds.reg(14);
                record(nds, Kind::PrepareAny, lr);
            }
        })),
    ];
    if std::env::var_os("MUSIC_START_DUMP").is_some() {
        // The queue processor's command dispatch (r3 = the request).
        traps.push((
            0x0200_15ac,
            Box::new(|nds: &mut Nds| {
                let r3 = nds.reg(3);
                let cmd = nds.read32(r3);
                let arg = nds.read32(r3 + 4);
                if cmd != 0x18 {
                    record(nds, Kind::Cmd, cmd << 24 | (arg & 0x00ff_ffff));
                }
            }),
        ));
    }
    // Every build's site; each fires only for its own cart in battle.
    for name in ["rj us", "ba us", "rj jp", "ba jp"] {
        let site = round_start_site(name);
        traps.push((
            site,
            Box::new(move |nds: &mut Nds| {
                let a = addrs::of(nds);
                if a.name == name && nds.read32(a.scene) == a.scene_battle {
                    record(nds, Kind::RoundStart, 0);
                }
            }),
        ));
    }
    traps
}

fn snd_work(nds: &mut Nds) -> u32 {
    if addrs::of(nds).name.ends_with("jp") {
        0x0380_7d18
    } else {
        0x0380_7ee0
    }
}

fn is_main_ram(w: u32) -> bool {
    (0x0200_0000..0x0240_0000).contains(&w)
}

/// A music player's state in the ARM7 driver, comparable between the two
/// consoles (and two carts): main-RAM pointers relative to the first one
/// in each track, the player's own pointer and track numbers left out.
fn music_state(nds: &mut Nds, player: u32) -> Vec<u32> {
    let work = snd_work(nds);
    let p = work + 0x540 + 0x24 * player;
    let mut out = Vec::new();
    for o in (0..0x24).step_by(4) {
        if (0x08..0x18).contains(&o) {
            continue;
        }
        let w = nds.arm7_read32(p + o);
        out.push(if is_main_ram(w) { 0xdead_0000 } else { w });
    }
    for i in 0..16 {
        let n = nds.arm7_read8(p + 8 + i);
        if n == 0xff {
            continue;
        }
        let t = work + 0x780 + 0x40 * n as u32;
        let mut base = None;
        for o in (0..0x40).step_by(4) {
            let w = nds.arm7_read32(t + o);
            if is_main_ram(w) {
                let b = *base.get_or_insert(w);
                out.push(0x8000_0000 ^ w.wrapping_sub(b));
            } else if (0x0370_0000..0x0381_0000).contains(&w) {
                // A channel list pointer: which channels it got.
                out.push(0xc4a7_0000);
            } else {
                out.push(w);
            }
        }
    }
    out
}

struct Run {
    /// Per console: the battle music's start tick, its ID, the prepare tick
    /// and player, the round start tick.
    start: [Option<(u32, u32, u8)>; 2],
    prepare: [Option<(u32, u32)>; 2],
    round: [Option<u32>; 2],
    /// Music starts before the battle (title, menus) per console.
    earlier: [usize; 2],
    /// Ticks to the walk's end (the first round's start on both).
    walk_ticks: u32,
    /// The pair's tick less the console's vblank count, at the music start.
    vbc_lag: [Option<i64>; 2],
    /// The vblank count less the tick, per console (constant if a tick is
    /// a vblank): at boot, and its range over the ticks after the walk.
    vbc_offset: [u32; 2],
    vbc_drift: [(i64, i64); 2],
    /// Ticks after the walk on which the music players' states matched at
    /// each offset -4..=4 (console 1 at tick t + k vs console 0 at t).
    matches: Vec<(i32, usize, usize)>,
    active: [bool; 2],
}

fn run(roms: &[Vec<u8>; 2], saves: &[Vec<u8>; 2], sim: u16, after: usize) -> Run {
    EVENTS.lock().unwrap().clear();
    tango_gamesupport_sf3::pvp::priming::set_observer(Some(observer));
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let mut link = addrs::boot(roms, saves, rtc);
    TICKS.store(0, std::sync::atomic::Ordering::Relaxed);
    link.set_display_filter(Some(std::sync::Arc::new(TickCounter)));
    let vbc_offset = [0, 1].map(|c| link.console(c).read32(VBLANK_COUNT));
    let pvp = addrs::pvp(link.console(0));
    assert!(pvp.replays(sim), "sim version {sim} isn't run by this build");
    pvp.arm(&mut link, sim);
    let events = tango_match::telemetry::EventSink::new();
    pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, sim).expect("walk");

    // The walk ends at the first round's start (the Custom Screen opens);
    // the battle music comes a little after, so the pair runs on.
    let walk_ticks = TICKS.load(std::sync::atomic::Ordering::Relaxed);
    let tick_of = |_c: usize, e: &Ev| e.tick;
    let mut vbc_lag = [None; 2];
    let mut start = [None; 2];
    let mut prepare = [None; 2];
    let mut round = [None; 2];
    let mut earlier = [0; 2];
    let mut seen = 0;
    let dump = std::env::var_os("MUSIC_START_DUMP").is_some();
    // Per console, per tick after the walk: its music player's state.
    let mut states: [Vec<Option<Vec<u32>>>; 2] = [Vec::new(), Vec::new()];
    let mut active = [false; 2];
    let mut drift = [(i64::MAX, i64::MIN); 2];
    for t in 0..=after {
        if t > 0 {
            link.tick([HostInput::default(); 2]);
        }
        let new: Vec<Ev> = EVENTS.lock().unwrap()[seen..].to_vec();
        seen += new.len();
        for e in &new {
            if dump {
                println!("  {}{e:?}", if t > 0 { "after walk: " } else { "" });
            }
            let c = e.aid as usize;
            match e.kind {
                Kind::Start if e.in_battle => {
                    if start[c].is_none() {
                        start[c] = Some((tick_of(c, e), e.value, e.battle_state));
                        vbc_lag[c] = Some(e.tick as i64 - e.vbc.wrapping_sub(vbc_offset[c]) as i64);
                    }
                }
                Kind::Start => earlier[c] += 1,
                Kind::Prepare if e.in_battle => {
                    if prepare[c].is_none() {
                        prepare[c] = Some((tick_of(c, e), e.value));
                    }
                }
                Kind::RoundStart => {
                    if round[c].is_none() {
                        round[c] = Some(tick_of(c, e));
                    }
                }
                _ => {}
            }
        }
        for c in 0..2 {
            let nds = link.console(c);
            // Boot is tick 0: the count less the boot count less the ticks
            // run must stay the same, and the same on both consoles.
            let d = nds.read32(VBLANK_COUNT).wrapping_sub(vbc_offset[c]) as i64 - TICKS.load(std::sync::atomic::Ordering::Relaxed) as i64;
            drift[c] = (drift[c].0.min(d), drift[c].1.max(d));
            let state = prepare[c].map(|(_, p)| {
                let work = snd_work(nds);
                if nds.arm7_read8(work + 0x540 + 0x24 * p) & 1 != 0 {
                    active[c] = true;
                }
                music_state(nds, p)
            });
            states[c].push(state);
        }
    }
    let mut matches = Vec::new();
    for k in -4i32..=4 {
        let mut n = 0;
        let mut of = 0;
        for t in 0..=after as i32 {
            let u = t + k;
            if u < 0 || u > after as i32 {
                continue;
            }
            if let (Some(a), Some(b)) = (&states[0][t as usize], &states[1][u as usize]) {
                of += 1;
                if a == b {
                    n += 1;
                }
            }
        }
        matches.push((k, n, of));
    }
    tango_gamesupport_sf3::pvp::priming::set_observer(None);
    Run {
        start,
        prepare,
        round,
        earlier,
        walk_ticks,
        vbc_lag,
        vbc_offset,
        vbc_drift: drift,
        matches,
        active,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let roms = addrs::read_roms(&args[0]);
    let saves = [
        std::fs::read(&args[1]).expect("save0"),
        std::fs::read(&args[2]).expect("save1"),
    ];
    let sims: Vec<u16> = args
        .get(3)
        .map(|s| s.split(',').map(|v| v.parse().unwrap()).collect())
        .unwrap_or_else(|| vec![10, 9]);
    let after: usize = args.get(4).map(|s| s.parse().unwrap()).unwrap_or(900);
    for sim in sims {
        let r = run(&roms, &saves, sim, after);
        let diff = |a: Option<u32>, b: Option<u32>| match (a, b) {
            (Some(a), Some(b)) => format!("{:+}", b as i64 - a as i64),
            _ => "-".into(),
        };
        println!(
            "sim {sim:2}: music start tick {:?} / {:?} (diff {}), prepared {:?} / {:?} (diff {}), round start {:?} / {:?} (diff {})",
            r.start[0],
            r.start[1],
            diff(r.start[0].map(|s| s.0), r.start[1].map(|s| s.0)),
            r.prepare[0],
            r.prepare[1],
            diff(r.prepare[0].map(|s| s.0), r.prepare[1].map(|s| s.0)),
            r.round[0],
            r.round[1],
            diff(r.round[0], r.round[1]),
        );
        println!(
            "        walk {} ticks, music starts before the link {:?}, vblank count at boot {:?}, vblank count less ticks: at music start {:?}, after {:?}, music players active {:?}",
            r.walk_ticks, r.earlier, r.vbc_offset, r.vbc_lag.map(|l| l.map(|l| -l)), r.vbc_drift, r.active
        );
        let m: Vec<String> = r.matches.iter().map(|(k, n, of)| format!("{k:+}:{n}/{of}")).collect();
        println!("        ARM7 music state equal at offset (console 1 later by k): {}", m.join(" "));
    }
}
