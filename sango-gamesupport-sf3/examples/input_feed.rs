//! The direct input feed, checked headless: a pair walked into a Wave
//! Battle by the registration's own walk, then about 30 seconds of
//! scripted presses, once with the game's own DataSharing feed and once
//! with the direct one.
//!
//!     input_feed <rom.nds | rom0.nds+rom1.nds> <save0> <save1> [seconds 30]
//!
//! Any build, and a Red Joker / Black Ace pair of one region (one cart
//! each): the addresses are each console's own (`common/addrs.rs`).
//!
//! For each press it prints how many ticks it took to move the player
//! on each console, then checks that both consoles saw the same moves
//! and HP changes, the feed's own counters, and (direct feed) that a
//! capture restored and re-run lands on the same RAM.

use sango_backend_melonds::{GameSupport, Nds};
use sango_match::{keys, HostInput, Link as _};

#[path = "common/addrs.rs"]
mod addrs;

/// One console's view of one side's player: (lane, HP).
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

fn ram_hash(nds: &mut Nds) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for a in (0x0200_0000u32..0x0240_0000).step_by(4) {
        h = (h ^ nds.read32(a) as u64).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The scripted inputs: per tick, both seats' keys.
struct Script {
    /// Custom Screen confirm sequence still to send, per seat.
    confirm: [Vec<u32>; 2],
}

impl Script {
    fn confirm_sequence() -> Vec<u32> {
        let mut q = Vec::new();
        let mut tap = |k| {
            q.extend([k; 4]);
            q.extend([0; 6]);
        };
        tap(keys::A);
        for _ in 0..3 {
            tap(keys::RIGHT);
        }
        tap(keys::UP);
        tap(keys::A);
        q.reverse();
        q
    }
}

struct Run {
    /// (seat, press tick, ticks to move on console 0, on console 1)
    presses: Vec<(usize, u32, Option<u32>, Option<u32>)>,
    /// Per console: the sequence of (side, lane, hp) changes.
    changes: [Vec<(u8, u8, u16)>; 2],
    /// The tick each change was seen at, per console.
    change_ticks: [Vec<u32>; 2],
    /// Per console: direct frames, kept frames, applied hash, own stamp, conflicts.
    counts: [[u32; 6]; 2],
    rollback_ok: Option<bool>,
    /// Presses that moved the other seat's player instead (must be 0).
    wrong_player: u32,
    /// Each console's (aid, battle side).
    roles: [(u8, u8); 2],
    sim_version: String,
    builds: String,
}

fn run(direct: bool, roms: &[Vec<u8>; 2], saves: &[Vec<u8>; 2], ticks: u32) -> Run {
    sango_gamesupport_sf3::pvp::set_direct_input(direct);
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let mut link = addrs::boot(roms, saves, rtc);
    let pvp = addrs::pvp(link.console(0));
    pvp.arm(&mut link, pvp.sim_version());
    let events = sango_match::telemetry::EventSink::new();
    pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, pvp.sim_version())
        .expect("walk");

    // FEED_GL: console 0 drawn by the OpenGL compute renderer at 4x as
    // well (display only: the match must come out the same).
    if std::env::var_os("FEED_GL").is_some() {
        let ok = link.side(0).set_display_renderer(sango_match::DisplayRenderer {
            kind: sango_match::DisplayRendererKind::OpenGlCompute,
            scale: 4,
            hires_coordinates: true,
            better_polygons: false,
            output_scale: 0,
        });
        println!("  display renderer on console 0: {ok}");
    }

    let mut script = Script {
        confirm: [Vec::new(), Vec::new()],
    };
    let sides = [0, 1].map(|c| {
        let nds = link.console(c);
        let battle = addrs::of(nds).battle;
        nds.read8(battle + 0xa) & 1
    });
    let mut last: [[Option<(u8, u16)>; 2]; 2] = [[None; 2]; 2];
    let mut out = Run {
        presses: Vec::new(),
        changes: [Vec::new(), Vec::new()],
        change_ticks: [Vec::new(), Vec::new()],
        counts: [[0; 6]; 2],
        rollback_ok: None,
        wrong_player: 0,
        sim_version: pvp.sim_version().to_string(),
        builds: format!("{} / {}", addrs::of(link.console(0)).name, addrs::of(link.console(1)).name),
        roles: [0, 1].map(|c| {
            let nds = link.console(c);
            let aid = addrs::of(nds).aid;
            (nds.read8(aid), sides[c])
        }),
    };
    // A press under measurement: (seat, tick, lane before on each console).
    let mut pending: Vec<(usize, u32, [Option<u8>; 2], [Option<u32>; 2])> = Vec::new();
    let mut fighting_since = None;
    let mut inputs_log: Vec<[HostInput; 2]> = Vec::new();
    let mut snapshot = None;
    let mut last_lane: [[Option<u8>; 2]; 2] = [[None; 2]; 2];
    // Each console's feed counters by the frame it was about to feed.
    let mut at_frame: [std::collections::HashMap<u32, [u32; 6]>; 2] = Default::default();
    // Seats press 40 ticks apart, so within 10 ticks of a press the
    // other seat isn't pressing.
    let other_pressing = |_seat: usize, _t: u32, _at: u32| false;

    for t in 0..ticks {
        let open = [custom_open(link.console(0)), custom_open(link.console(1))];
        let mut keys_now = [0u32; 2];
        for seat in 0..2 {
            if let Some(k) = script.confirm[seat].pop() {
                keys_now[seat] = k;
            } else if open[seat] {
                script.confirm[seat] = Script::confirm_sequence();
            }
        }
        if !open[0] && !open[1] && script.confirm.iter().all(|q| q.is_empty()) {
            let since = *fighting_since.get_or_insert(t);
            // Every 40 ticks one seat taps a direction (alternating seats
            // and directions); every 100 ticks seat 0 taps B as well.
            let period: u32 = std::env::var("FEED_PERIOD").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
            let phase = (t - since) % period;
            let n = (t - since) / period;
            let seat = (n % 2) as usize;
            let dir = if (n / 2) % 2 == 0 { keys::LEFT } else { keys::RIGHT };
            // FEED_JITTER: every other press of a seat one tick later, so
            // each seat's presses land on both parities of the 30 FPS step.
            let j = if std::env::var_os("FEED_JITTER").is_some() { (n / 2) % 2 } else { 0 };
            if t > since + 20 && phase >= j && phase < 4 + j {
                keys_now[seat] |= dir;
                if phase == j {
                    let side = sides[seat];
                    let before = [0, 1].map(|c| player(link.console(c), side).map(|p| p.0));
                    pending.push((seat, t, before, [None; 2]));
                }
            }
            if std::env::var_os("FEED_NO_B").is_none() && (t - since) % 100 >= 50 && (t - since) % 100 < 54 {
                keys_now[0] |= keys::B;
            }
        } else {
            fighting_since = None;
        }

        let inputs = keys_now.map(|k| HostInput { keys: k, touch: None });
        if direct && t == ticks / 3 {
            snapshot = Some((link.snapshot(None).expect("snapshot"), inputs_log.len()));
        }
        inputs_log.push(inputs);
        link.tick(inputs);

        if direct && std::env::var_os("FEED_SKEW").is_some() {
            let o0 = { let n = link.console(0); let a = addrs::of(n).own; n.read32(a) as i64 };
            let o1 = { let n = link.console(1); let a = addrs::of(n).own; n.read32(a) as i64 };
            let custom = [custom_open(link.console(0)), custom_open(link.console(1))];
            println!("  skew t={t} c1-c0 {} (own {o0:x}/{o1:x}) custom {custom:?}", o1 - o0);
        }
        for c in 0..2 {
            for side in 0..2u8 {
                let now = player(link.console(c), side);
                if now.is_some() && now != last[c][side as usize] {
                    if let Some((lane, hp)) = now {
                        out.changes[c].push((side, lane, hp));
                        out.change_ticks[c].push(t);
                    }
                    last[c][side as usize] = now;
                }
            }
        }
        // Any move of the player the pressing seat does NOT control,
        // right after its press, means its pad went to the other one.
        for (seat, at, _, _) in &pending {
            let other = sides[1 - *seat];
            if t == *at {
                continue;
            }
            for c in 0..2 {
                let now = player(link.console(c), other).map(|p| p.0);
                let prev = last_lane[c][other as usize];
                if now.is_some() && prev.is_some() && now != prev && t - *at <= 10 && !other_pressing(*seat, t, *at) {
                    out.wrong_player += 1;
                }
            }
        }
        if direct {
            for c in 0..2 {
                let k = pvp.feed_counts(link.console(c));
                at_frame[c].insert(k[3], k);
            }
        }
        // FEED_TRACE: for 7 ticks after each press, the presser's own
        // console: feed stamp, both slot pads, both pad objects' first
        // two halfwords, and the presser's lane.
        if direct && std::env::var_os("FEED_TRACE").is_some() {
            for (seat, at, _, _) in &pending {
                if t - *at > 6 {
                    continue;
                }
                let c = *seat;
                let nds = link.console(c);
                let a = addrs::of(nds);
                let own = nds.read32(a.own) & 0xffff;
                let slots = [nds.read16(a.battle + 0x2a4), nds.read16(a.battle + 0x2b0)];
                let pads = a.pads.map(|o| (nds.read16(o), nds.read16(o + 2)));
                let scene = nds.read32(a.scene + 8);
                let lane = player(nds, sides[c]).map(|p| p.0);
                println!(
                    "  trace seat {c} press@{at} +{}: own {own:x} slots {:x}/{:x} padobjs {:x?} scene {scene:x} lane {lane:?}",
                    t - *at,
                    slots[0],
                    slots[1],
                    pads
                );
            }
        }
        for c in 0..2 {
            for side in 0..2u8 {
                last_lane[c][side as usize] = player(link.console(c), side).map(|p| p.0);
            }
        }
        pending.retain_mut(|(seat, at, before, moved)| {
            for c in 0..2 {
                if moved[c].is_none() {
                    let lane = player(link.console(c), sides[*seat]).map(|p| p.0);
                    if lane.is_some() && before[c].is_some() && lane != before[c] {
                        moved[c] = Some(t - *at);
                    }
                }
            }
            let done = moved.iter().all(|m| m.is_some()) || t >= *at + 30;
            if done {
                out.presses.push((*seat, *at, moved[0], moved[1]));
            }
            !done
        });
    }
    // Compare both consoles at the newest frame both reached.
    let common = at_frame[0]
        .keys()
        .filter(|k| at_frame[1].contains_key(k))
        .max()
        .copied();
    if let Some(k) = common {
        out.counts = [at_frame[0][&k], at_frame[1][&k]];
    }

    if direct {
        println!(
            "  final RAM hashes: console 0 {:016x}, console 1 {:016x}",
            ram_hash(link.console(0)),
            ram_hash(link.console(1))
        );
        if let Some((scale, px)) = link.side(0).frame_scaled() {
            println!("  console 0 frame: {scale}x, {} bytes", px.len());
        }
    }

    // Rollback: restore the capture, re-run the same inputs, compare.
    if let Some((snap, from)) = snapshot {
        let hashes = [ram_hash(link.console(0)), ram_hash(link.console(1))];
        link.restore(&snap).expect("restore");
        for inputs in &inputs_log[from..] {
            link.tick(*inputs);
        }
        let again = [ram_hash(link.console(0)), ram_hash(link.console(1))];
        out.rollback_ok = Some(hashes == again);
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let roms = addrs::read_roms(&args[0]);
    let saves = [
        std::fs::read(&args[1]).expect("save0"),
        std::fs::read(&args[2]).expect("save1"),
    ];
    let seconds: u32 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(30);
    let ticks = seconds * 60;

    let mut ok = true;
    for (name, direct) in [("DataSharing feed", false), ("direct feed", true)] {
        let t0 = std::time::Instant::now();
        let r = run(direct, &roms, &saves, ticks);
        println!("== {name} ({:.1?}, sim_version {}, {})", t0.elapsed(), r.sim_version, r.builds);
        let mut lat = [Vec::new(), Vec::new()];
        for &(seat, at, m0, m1) in &r.presses {
            println!("  seat {seat} press @{at:5}: moved after {m0:?} ticks on console 0, {m1:?} on console 1");
            if let (Some(a), Some(b)) = (m0, m1) {
                lat[0].push(a);
                lat[1].push(b);
            }
        }
        for c in 0..2 {
            if !lat[c].is_empty() {
                let (min, max) = (lat[c].iter().min().unwrap(), lat[c].iter().max().unwrap());
                let avg = lat[c].iter().sum::<u32>() as f64 / lat[c].len() as f64;
                println!(
                    "  console {c}: {} moves, press to move {min}..{max} ticks (avg {avg:.2})",
                    lat[c].len()
                );
            }
        }
        println!(
            "  roles (aid, side): console 0 {:?}, console 1 {:?}",
            r.roles[0], r.roles[1]
        );
        println!("  moves of the other seat's player after a press: {}", r.wrong_player);
        ok &= r.wrong_player == 0 && lat[0].len() >= r.presses.len() / 2;
        let same = r.changes[0] == r.changes[1];
        if !same {
            let n = r.changes[0].len().min(r.changes[1].len());
            let first = (0..n).find(|&i| r.changes[0][i] != r.changes[1][i]);
            println!(
                "  changes differ: lengths {} / {}, first difference at {:?} ({:?} vs {:?})",
                r.changes[0].len(),
                r.changes[1].len(),
                first,
                first.map(|i| r.changes[0][i]),
                first.map(|i| r.changes[1][i])
            );
            if let Some(i) = first {
                for j in i.saturating_sub(3)..(i + 3).min(n) {
                    println!(
                        "    change {j}: console 0 {:?} @{}, console 1 {:?} @{}",
                        r.changes[0][j], r.change_ticks[0][j], r.changes[1][j], r.change_ticks[1][j]
                    );
                }
            }
        }
        println!(
            "  both consoles saw the same {} lane/HP changes: {same}",
            r.changes[0].len().max(r.changes[1].len())
        );
        ok &= same;
        if direct {
            let [c0, c1] = r.counts;
            println!(
                "  frames fed direct / kept DataSharing pads: console 0 {}/{}, console 1 {}/{}",
                c0[0], c0[1], c1[0], c1[1]
            );
            println!(
                "  direct frames from the freshest records: console 0 {}, console 1 {}",
                c0[5], c1[5]
            );
            let agree = c0[..4] == c1[..4] && c0[5] == c1[5] && c0[4] == 0 && c1[4] == 0;
            println!(
                "  both consoles applied the same decisions to the same frames: {agree} (conflicts {})",
                c0[4] + c1[4]
            );
            ok &= agree && c0[0] > 0;
            println!("  restore + re-run lands on the same RAM: {:?}", r.rollback_ok);
            ok &= r.rollback_ok == Some(true);
        }
    }
    println!("{}", if ok { "PASS" } else { "FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}
