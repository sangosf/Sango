//! The Custom Screen's "MORE n TURN" banner on both consoles of a
//! recorded match, tick by tick: prints each console's lit/unlit turns
//! and, per turn of one console, how many ticks later the other's same
//! turn came. Also notes when a console's banner shows the "CUSTOMIZING"
//! plate (that player is done).
//!
//! Usage: banner_blink_probe <replay.sangoreplay>:<rom>

use std::sync::Arc;

fn game_of(family: &str, variant: u32) -> &'static tango_gamesupport::Game {
    tango_library::game::FAMILIES
        .iter()
        .find(|f| f.id == family)
        .unwrap()
        .games
        .iter()
        .find(|g| g.variant == variant as u8)
        .unwrap()
}

const BANNER: (usize, usize, usize, usize) = (81, 3, 95, 12);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let replay = Arc::new(tango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    let e = tango_session::replay::EngineReplay::new(games, [rom.clone(), rom], &replay).unwrap();
    let mut pb = e.backend.open_replay(e.config).unwrap().playback().unwrap();
    let total = replay.inputs.len() as u32;
    // Per seat: last state (lit, plate), and the ticks it turned lit/unlit.
    let mut last: [Option<(bool, bool)>; 2] = [None, None];
    let mut turns: [Vec<(u32, bool)>; 2] = [vec![], vec![]];
    while pb.cursor() < total {
        pb.step_bare();
        let t = pb.cursor();
        let f = pb.frames();
        for seat in 0..2 {
            let fr = &f.frames[seat];
            if fr.len() != 512 * 192 * 4 {
                continue;
            }
            let px = |x: usize, y: usize| -> [u8; 3] {
                let a = (y * 512 + x) * 4;
                [fr[a], fr[a + 1], fr[a + 2]]
            };
            let (bx, by, bw, bh) = BANNER;
            let mut white = 0;
            for y in by..by + bh {
                for x in bx..bx + bw {
                    let p = px(x, y);
                    if p[0] > 200 && p[1] > 200 && p[2] > 200 {
                        white += 1;
                    }
                }
            }
            let all_white = white * 2 >= bw * bh;
            let lit = white > 40 && !all_white;
            let plate = px(88, 3) == [48, 56, 81] && px(171, 14) == [48, 56, 81];
            let now = (lit, plate);
            if last[seat] != Some(now) {
                println!("t{t:6} P{} lit={} plate={}{}", seat + 1, lit as u8, plate as u8, if all_white { " (white)" } else { "" });
                if last[seat].is_some_and(|(l, _)| l != lit) && !plate {
                    turns[seat].push((t, lit));
                }
                last[seat] = Some(now);
            }
        }
    }
    println!("--- gaps: P2's same turn minus P1's (nearest, within 32)");
    let mut hist = std::collections::BTreeMap::<i64, u32>::new();
    for &(t, lit) in &turns[0] {
        if let Some(d) = turns[1].iter().filter(|&&(_, l)| l == lit).map(|&(u, _)| u as i64 - t as i64).filter(|d| d.abs() <= 32).min_by_key(|d| d.abs()) {
            *hist.entry(d).or_default() += 1;
        }
    }
    println!("{hist:?}");
}
