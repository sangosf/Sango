//! Repro for the 3D flicker after a rollback: two peers in one process,
//! each peer's inputs reaching the other `delay` ticks late (different
//! per direction, as at a match's start before clock sync), a bot pressing
//! on both seats. After every advance, the presented frame's 3D area (top
//! screen, upper rows) is checked for black and for a frame identical to
//! the one before while the reference changed.
//!
//!     flicker_repro <rom> <save0> <save1> <delay0to1> <delay1to0> [ticks]

use std::collections::VecDeque;
use tango_match::{keys, HostInput};

fn black_fraction(rgba: &[u8]) -> f64 {
    // Composed frame: top screen then touch screen side by side, 512 wide.
    let (w, mut n, mut black) = (512usize, 0u32, 0u32);
    for y in 8..110 {
        for x in 0..256 {
            let p = &rgba[(y * w + x) * 4..][..3];
            n += 1;
            if p[0] < 8 && p[1] < 8 && p[2] < 8 {
                black += 1;
            }
        }
    }
    black as f64 / n as f64
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [std::fs::read(&args[1]).expect("save0"), std::fs::read(&args[2]).expect("save1")];
    let delays: [usize; 2] = [args[3].parse().unwrap(), args[4].parse().unwrap()];
    let ticks: u32 = args.get(5).map(|s| s.parse().unwrap()).unwrap_or(3000);

    let game = *tango_gamesupport_sf3::FAMILIES
        .iter()
        .flat_map(|f| f.games.iter())
        .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
        .expect("not a registered Star Force 3 cart");
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let mut matches: Vec<tango_match::Match> = (0..2)
        .map(|local_player| {
            game.pvp
                .start(tango_match::StartConfig {
                    roms: [&rom, &rom],
                    saves: [Some(&saves[0]), Some(&saves[1])],
                    firmware_colors: [None; 2],
                    rng_seed: *b"sango-sf3-test01",
                    rtc,
                    match_type: (0, 0),
                    peer_rom: tango_match::PeerRom {
                        code: *game.rom_code,
                        revision: game.revision,
                    },
                    local_player,
                    present_delay: 0,
                    audio: None,
                    cancel: None,
                })
                .expect("start")
        })
        .collect();
    println!("primed; delays 0->1 {} 1->0 {}", delays[0], delays[1]);

    // In flight: per direction, (deliver at tick, input, advantage).
    let mut wire: [VecDeque<(u32, HostInput, i16)>; 2] = Default::default();
    let mut last_black = [0u32; 2];
    let mut flashes = [0u32; 2];
    let mut depths = [[0u32; 8]; 2];
    for tick in 0..ticks {
        // Both seats tap B every 24 ticks (offset), left/right now and then.
        let k = |p: u32| {
            let t = tick + p * 12;
            if t % 24 < 3 {
                keys::B
            } else if t % 96 < 3 {
                keys::LEFT
            } else if t % 96 >= 48 && t % 96 < 51 {
                keys::RIGHT
            } else {
                0
            }
        };
        let inputs = [0, 1].map(|p| HostInput {
            keys: k(p),
            touch: None,
        });
        let prepared: Vec<_> = (0..2).map(|p| matches[p].prepare(inputs[p])).collect();
        for p in 0..2 {
            wire[p].push_back((tick + delays[p] as u32, prepared[p].input(), prepared[p].tick_advantage()));
        }
        for from in 0..2 {
            while wire[from].front().is_some_and(|(at, _, _)| *at <= tick) {
                let (_, i, a) = wire[from].pop_front().unwrap();
                matches[1 - from].add_remote_input(i, a);
            }
        }
        for (m, t) in matches.iter_mut().zip(prepared) {
            m.advance(t).expect("advance");
        }
        for p in 0..2 {
            let depth = matches[p].last_rollback_depth();
            depths[p][(depth as usize).min(7)] += 1;
            let Some(frame) = matches[p].frame() else { continue };
            let b = black_fraction(&frame);
            if let Ok(dir) = std::env::var("FLICKER_DUMP") {
                if (100..200).contains(&tick) {
                    std::fs::write(format!("{dir}/p{p}_{tick:04}_d{depth}.rgba"), &frame).unwrap();
                }
            }
            let was = last_black[p];
            last_black[p] = (b * 1000.0) as u32;
            if b > 0.5 && was < 200 && tick > 60 {
                flashes[p] += 1;
                if flashes[p] <= 20 {
                    println!("peer {p} tick {tick}: 3D area {:.0}% black (was {:.0}%), rollback depth {depth}", b * 100.0, was as f64 / 10.0);
                }
            }
        }
        if tick % 600 == 599 {
            println!(
                "tick {tick}: black now {:.1}%/{:.1}%, flashes {:?}, skew {}/{}",
                last_black[0] as f64 / 10.0,
                last_black[1] as f64 / 10.0,
                flashes,
                matches[0].skew(),
                matches[1].skew()
            );
        }
    }
    println!("flashes per peer: {flashes:?}");
    println!("rollback depth histogram (0..7+): peer 0 {:?}, peer 1 {:?}", depths[0], depths[1]);
}
