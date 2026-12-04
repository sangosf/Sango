//! What the display renderer's picture costs per tick, headless: steps a
//! recorded match from `--from` for `--ticks` with seat 0 drawn by each
//! renderer and scale in turn (seat 1 dark), and splits the time into the
//! emulation step (melonDS draws and reads back inside it), the session's
//! copy out of melonDS (`frame_scaled_into`) and the host's copy of the
//! screen (`read_scaled`'s clone).
//!
//! Usage: display_cost_probe <replay.sangoreplay>:<rom> [--from N] [--ticks N]

use std::sync::Arc;
use std::time::{Duration, Instant};

use tango_match::{DisplayRenderer, DisplayRendererKind as K};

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
        e.backend.open_replay(e.config).unwrap().playback().unwrap()
    };
    let mut pb = open();
    while pb.cursor() < from {
        pb.step_bare();
    }
    let state = pb.export_state().unwrap().unwrap();
    let native = (512, 192);
    drop(pb);

    let runs: &[(&str, K, u8)] = &[
        ("software", K::Native, 1),
        ("opengl 1x", K::OpenGl, 1),
        ("opengl 2x", K::OpenGl, 2),
        ("opengl 3x", K::OpenGl, 3),
        ("opengl 5x", K::OpenGl, 5),
        ("compute 5x", K::OpenGlCompute, 5),
        ("compute 8x", K::OpenGlCompute, 8),
        ("compute 16x", K::OpenGlCompute, 16),
        ("software", K::Native, 1),
    ];
    for &(name, kind, scale) in runs {
        let mut pb = open();
        pb.import_state(&state, from).unwrap();
        pb.set_seat_render(1, false);
        let renderer = DisplayRenderer {
            kind,
            scale,
            ..DisplayRenderer::default()
        };
        if !pb.set_display_renderer(0, renderer, native) {
            println!("{name}: renderer not available");
            continue;
        }
        let mut out = Vec::new();
        // Settle: shaders, the readback ring, the first frames.
        for _ in 0..10 {
            pb.step_bare();
            pb.frame_scaled_into(0, &mut out);
        }
        let (mut step, mut copy, mut clone) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
        let mut got = 0;
        for _ in 0..ticks {
            let t = Instant::now();
            pb.step_bare();
            let t1 = Instant::now();
            let s = pb.frame_scaled_into(0, &mut out);
            let t2 = Instant::now();
            let held = std::hint::black_box(out.clone());
            let t3 = Instant::now();
            drop(held);
            step += t1 - t;
            copy += t2 - t1;
            clone += t3 - t2;
            got = s.unwrap_or(0);
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0 / ticks as f64;
        println!(
            "{name:>11}: step {:.2} ms, copy out {:.2} ms, host copy {:.2} ms a tick (frame {}x, {:.1} MB)",
            ms(step),
            ms(copy),
            ms(clone),
            got,
            out.len() as f64 / 1e6
        );
    }
}
