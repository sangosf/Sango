//! The Custom Screen cursor's input delay in a netplay pair, headless:
//! a pair walked into a Wave Battle, left on its first Custom Screen,
//! one seat at a time taps Right then Left (4 ticks held, 13 ticks
//! apart, so the taps fall on both parities of the 30 FPS battle step).
//! For each tap it prints how many ticks it took the presser's own
//! cursor to move, with the direct feed off (the game's DataSharing
//! timing, as on hardware) and on.
//!
//!     custom_cursor_lag <rom.nds | rom0.nds+rom1.nds> <save0> <save1> [taps per seat 12]
//!
//! The cursor is the Custom Screen object's (the battle's turn byte
//! - 0x1e) +0x2cfc on US builds, +0x2cd4 on JP: 0-7 card slots, 8 OK.

use sango_backend_melonds::GameSupport;
use sango_match::{keys, HostInput, Link as _};

#[path = "common/addrs.rs"]
mod addrs;

fn cursor_addr(name: &str) -> u32 {
    match name {
        "rj us" => 0x0219_2a62 - 0x1e + 0x2cfc,
        "ba us" => 0x0219_2a42 - 0x1e + 0x2cfc,
        "rj jp" => 0x0218_c37a - 0x1e + 0x2cd4,
        _ => 0x0218_c33a - 0x1e + 0x2cd4,
    }
}

fn custom_open(nds: &mut sango_backend_melonds::Nds) -> bool {
    let a = addrs::of(nds);
    nds.read32(a.scene) == a.scene_battle && nds.read8(a.battle + 7) == 2
}

fn cursor(nds: &mut sango_backend_melonds::Nds) -> u32 {
    let at = cursor_addr(addrs::of(nds).name);
    nds.read32(at)
}

fn run(direct: bool, roms: &[Vec<u8>; 2], saves: &[Vec<u8>; 2], taps: u32) -> Vec<(usize, u32, Option<u32>)> {
    sango_gamesupport_sf3::pvp::set_direct_input(direct);
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let mut link = addrs::boot(roms, saves, rtc);
    let pvp = addrs::pvp(link.console(0));
    pvp.arm(&mut link, pvp.sim_version());
    let events = sango_match::telemetry::EventSink::new();
    pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, pvp.sim_version())
        .expect("walk");
    let idle = [HostInput { keys: 0, touch: None }; 2];
    // Wait for both Custom Screens, then let them settle (slide-in).
    let mut t = 0u32;
    while !(custom_open(link.console(0)) && custom_open(link.console(1))) {
        link.tick(idle);
        t += 1;
        assert!(t < 3000, "no Custom Screen");
    }
    for _ in 0..120 {
        link.tick(idle);
    }
    println!(
        "  sim {}, cursors {:x?}",
        pvp.sim_version(),
        [0, 1].map(|c| cursor(link.console(c)))
    );
    let mut out = Vec::new();
    for seat in 0..2 {
        for i in 0..taps * 2 {
            let key = if i % 2 == 0 { keys::RIGHT } else { keys::LEFT };
            let before = cursor(link.console(seat));
            let mut moved = None;
            for k in 0..13u32 {
                let mut inputs = idle;
                if k < 4 {
                    inputs[seat].keys = key;
                }
                link.tick(inputs);
                if moved.is_none() && cursor(link.console(seat)) != before {
                    moved = Some(k);
                }
            }
            if moved.is_none() {
                for k in 13..40u32 {
                    link.tick(idle);
                    if cursor(link.console(seat)) != before {
                        moved = Some(k);
                        break;
                    }
                }
            }
            assert!(custom_open(link.console(seat)), "Custom Screen closed");
            out.push((seat, i, moved));
        }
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
    let taps: u32 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(12);
    for (name, direct) in [("feed off (DataSharing, as on hardware)", false), ("direct feed", true)] {
        println!("== {name}");
        let r = run(direct, &roms, &saves, taps);
        for seat in 0..2 {
            let mut hist = std::collections::BTreeMap::new();
            for &(s, _, m) in &r {
                if s == seat {
                    *hist.entry(m).or_insert(0) += 1;
                }
            }
            println!("  seat {seat}: ticks from press to own cursor move {hist:?}");
        }
    }
}
