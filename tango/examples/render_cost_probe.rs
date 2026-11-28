//! What drawing costs a live viewer's walk: steps a recorded match as a
//! viewer hiding everything, from `--from` for `--ticks`, once drawing
//! both seats and once drawing neither, and prints the time per tick.
//!
//! Usage: render_cost_probe <replay.sangoreplay>:<rom> [--from N] [--ticks N]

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let from: u32 = flag("--from").map(|v| v.parse().unwrap()).unwrap_or(1500);
    let ticks: u32 = flag("--ticks").map(|v| v.parse().unwrap()).unwrap_or(600);
    let replay = Arc::new(tango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    let open = || {
        let e = tango_session::replay::EngineReplay::new(games, [rom.clone(), rom.clone()], &replay).unwrap();
        let mut c = e.config;
        c.hiding = Some(Arc::new(tango_match::spectator::Hiding::new([0, 0])));
        e.backend.open_replay(c).unwrap().playback().unwrap()
    };
    // The state at `from`, for both runs to start from.
    let mut pb = open();
    while pb.cursor() < from {
        pb.step_bare();
    }
    let state = pb.export_state().unwrap().unwrap();
    drop(pb);
    for render in [true, false, true] {
        let mut pb = open();
        pb.import_state(&state, from).unwrap();
        pb.set_render(render);
        let t = std::time::Instant::now();
        for _ in 0..ticks {
            pb.step_bare();
        }
        let per = t.elapsed().as_secs_f64() * 1000.0 / ticks as f64;
        println!("drawing {}: {per:.2} ms a tick over {ticks} ticks", if render { "both seats" } else { "neither seat" });
    }
}
