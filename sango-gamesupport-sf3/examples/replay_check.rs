//! Re-simulate a recorded SF3 match headlessly, the way the replay viewer
//! boots it, and log per tick both consoles' lanes and HP (by battle side),
//! the health words, and the pad objects; then summarize cross-console
//! disagreements and health trips.
//!
//!     replay_check <replay.sangoreplay> <rom.nds> <out.csv>

use std::io::Write as _;

use sango_backend_melonds::{GameSupport, Link, Nds};
use sango_match::{HostInput, Link as _};

const BATTLE: u32 = 0x0218_97ac;
const PLAYERS: u32 = 0x0219_5ef4;
const SCENE: u32 = 0x020f_8ca0;
const SCENE_BATTLE: u32 = 0x0201_4799;
const COMM_ERROR: u32 = 0x0211_2635;
const WH_ERROR: u32 = 0x0210_b100;
const CONNECTED: u32 = 0x0210_b120;
const OWN: u32 = 0x0210_c6bc;

fn player(nds: &mut Nds, side: u8) -> Option<(u8, u16)> {
    if nds.read32(SCENE) != SCENE_BATTLE {
        return None;
    }
    for slot in 0..2 {
        let obj = nds.read32(PLAYERS + 4 * slot);
        if !(0x0200_0000..0x0240_0000).contains(&obj) {
            return None;
        }
        if nds.read8(obj + 0x28) & 1 == side {
            return Some((nds.read8(obj + 0x54), nds.read16(obj + 0xf4)));
        }
    }
    None
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let f = std::fs::File::open(&args[0]).expect("replay");
    let replay = sango_replay::Replay::decode(std::io::BufReader::new(f)).expect("decode");
    let rom = std::fs::read(&args[1]).expect("rom");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[2]).expect("out"));
    for p in 0..2u8 {
        if let Some(s) = replay.metadata.side(p) {
            println!("side p{}: {:?}", p + 1, s.game_info);
        }
    }
    println!(
        "local {}, complete {}, ticks {}, match type ({}, {})",
        replay.local_player_index,
        replay.is_complete,
        replay.inputs.len(),
        replay.metadata.match_type,
        replay.metadata.match_subtype
    );
    let pvp = &sango_gamesupport_sf3::pvp::US_RJ_DIRECT;
    println!("sim_version {}", pvp.sim_version());
    let mut link = Link::new_pair(
        [&rom, &rom],
        [Some(replay.srams[0].as_slice()), Some(replay.srams[1].as_slice())],
        replay.rtc_time(),
    )
    .expect("boot");
    link.set_screens(pvp.pvp_screens((replay.metadata.match_type as u8, replay.metadata.match_subtype as u8)));
    pvp.arm(&mut link, pvp.sim_version());
    let events = sango_match::telemetry::EventSink::new();
    pvp.prime(
        &mut link,
        (replay.metadata.match_type as u8, replay.metadata.match_subtype as u8),
        replay.rng_seed,
        &events,
        None,
        pvp.sim_version(),
    )
    .expect("prime");
    let sides = [0, 1].map(|c| link.console(c).read8(BATTLE + 0xa) & 1);
    println!("primed; console sides {sides:?}");
    if let Ok(spec) = std::env::var("REPLAY_PEEK") {
        // "addr,count": halfwords at addr on console 0, then exit.
        let (a, n) = spec.split_once(',').unwrap();
        let a = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        let n: u32 = n.parse().unwrap();
        let nds = link.console(0);
        for i in 0..n {
            println!("{:08x}: {:04x}", a + 2 * i, nds.read16(a + 2 * i));
        }
        return;
    }
    writeln!(
        out,
        "tick,keys0,keys1,{}",
        (0..2)
            .map(|c| format!(
                "own{c},lane{c}_s0,lane{c}_s1,hp{c}_s0,hp{c}_s1,padobj{c}_0,padobj{c}_1,err{c},state{c},wh{c},conn{c},custom{c}"
            ))
            .collect::<Vec<_>>()
            .join(",")
    )
    .unwrap();
    let mut differ = 0u32;
    let mut first_differ = None;
    let mut trips = 0u32;
    let mut first_trip = None;
    let mut prev: Option<[[Option<(u8, u16)>; 2]; 2]> = None;
    let mut last_keys = [0u16; 2];
    let mut lane_moves: [Vec<(usize, u8, u8)>; 2] = Default::default();
    for (t, row) in replay.inputs.iter().enumerate() {
        link.tick(row.map(|i| HostInput { keys: i.keys as u32, touch: i.touch.map(|(x, y)| (x as u16, y as u16)) }));
        let mut line = format!("{t},{:x},{:x}", row[0].keys, row[1].keys);
        let mut units = [[None; 2]; 2];
        for c in 0..2 {
            let nds = link.console(c);
            let p = [player(nds, 0), player(nds, 1)];
            units[c] = p;
            let err = nds.read8(COMM_ERROR);
            let state = nds.read8(BATTLE + 0x14);
            let wh = nds.read32(WH_ERROR);
            let conn = nds.read8(CONNECTED);
            if (err & 1 != 0 || state == 5 || wh != 0 || conn != 2) && nds.read32(SCENE) == SCENE_BATTLE {
                trips += 1;
                first_trip.get_or_insert(t);
            }
            line += &format!(
                ",{:x},{},{},{},{},{:x},{:x},{:x},{},{:x},{},{}",
                nds.read32(OWN),
                opt(p[0].map(|x| x.0)),
                opt(p[1].map(|x| x.0)),
                opt(p[0].map(|x| x.1)),
                opt(p[1].map(|x| x.1)),
                nds.read16(0x0218_f09c),
                nds.read16(0x0218_f0e6),
                err,
                state,
                wh,
                conn,
                nds.read8(BATTLE + 7)
            );
        }
        if units[0] != units[1] && units[0].iter().all(|u| u.is_some()) && units[1].iter().all(|u| u.is_some()) {
            differ += 1;
            first_differ.get_or_insert(t);
        }
        // Lane changes of each side on console 0, with the keys at hand.
        if let Some(p) = prev {
            for s in 0..2 {
                if let (Some(a), Some(b)) = (p[0][s], units[0][s]) {
                    if a.0 != b.0 {
                        lane_moves[s].push((t, a.0, b.0));
                    }
                }
            }
        }
        let _ = last_keys;
        last_keys = row.map(|i| i.keys);
        prev = Some(units);
        writeln!(out, "{line}").unwrap();
    }
    println!("ticks with consoles disagreeing on lanes/HP (both in battle): {differ}, first {first_differ:?}");
    println!("health trips: {trips}, first {first_trip:?}");
    for s in 0..2 {
        println!("side {s} lane moves on console 0: {} (first 12: {:?})", lane_moves[s].len(), &lane_moves[s][..lane_moves[s].len().min(12)]);
    }
    let final_units = [0, 1].map(|c| [player(link.console(c), 0), player(link.console(c), 1)]);
    println!("final units {final_units:?}");
    println!("link checks guarded {:?}", [0, 1].map(|c| pvp.link_guarded(link.console(c))));
}
