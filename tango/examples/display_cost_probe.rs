//! What the display renderer's picture costs per tick, headless: steps a
//! recorded match from `--from` for `--ticks` with seat 0 drawn by each
//! renderer and scale in turn (seat 1 dark), and splits the time into the
//! emulation step (melonDS draws and reads back inside it) and the
//! session's take of the frame (`frame_scaled_shared`).
//!
//! Usage: display_cost_probe <replay.sangoreplay>:<rom> [--from N] [--ticks N] [--muted]
//!
//! `--muted` steps as a catch-up or a seek does (`step_muted`: frames as
//! fast as they go, GPU work allowed to queue up).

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
    let muted = args.iter().any(|a| a == "--muted");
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

    // The last field is the scale frames are read back at (0: drawn).
    let runs: &[(&str, K, u8, u8)] = &[
        ("software", K::Native, 1, 0),
        ("opengl 1x", K::OpenGl, 1, 0),
        ("opengl 5x", K::OpenGl, 5, 0),
        ("compute 5x", K::OpenGlCompute, 5, 0),
        ("compute 8x", K::OpenGlCompute, 8, 0),
        ("compute 16x", K::OpenGlCompute, 16, 0),
        ("16x shown 4x", K::OpenGlCompute, 16, 4),
        ("16x shown 3x", K::OpenGlCompute, 16, 3),
        ("16x shown 5x", K::OpenGlCompute, 16, 5),
        ("software", K::Native, 1, 0),
    ];
    for &(name, kind, scale, output_scale) in runs {
        let mut pb = open();
        pb.import_state(&state, from).unwrap();
        pb.set_seat_render(1, false);
        let renderer = DisplayRenderer {
            kind,
            scale,
            output_scale,
            ..DisplayRenderer::default()
        };
        if !pb.set_display_renderer(0, renderer, native) {
            println!("{name}: renderer not available");
            continue;
        }
        let mut spare = Vec::new();
        // Settle: shaders, the readback ring, the first frames.
        for _ in 0..10 {
            pb.step_bare();
            pb.frame_scaled_shared(0, &mut spare);
        }
        let (mut step, mut copy) = (Duration::ZERO, Duration::ZERO);
        let mut got = 0;
        let mut len = 0;
        // What the host holds: the frame up, as the window would.
        let mut held = None;
        for _ in 0..ticks {
            let t = Instant::now();
            if muted {
                pb.step_muted();
            } else {
                pb.step_bare();
            }
            let t1 = Instant::now();
            let s = pb.frame_scaled_shared(0, &mut spare);
            let t2 = Instant::now();
            step += t1 - t;
            copy += t2 - t1;
            if let Some((scale, frame)) = s {
                got = scale;
                len = frame.len();
                held = Some(frame);
            }
        }
        // PROBE_DUMP=<dir>: each run's last frame as a .ppm, to look at.
        if let (Some(dir), Some(frame)) = (std::env::var_os("PROBE_DUMP"), &held) {
            let (w, h) = (512 * got as usize, 192 * got as usize);
            let mut ppm = format!("P6 {w} {h} 255
").into_bytes();
            ppm.extend(frame.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
            let file = std::path::Path::new(&dir).join(format!("{}.ppm", name.trim().replace(' ', "_")));
            std::fs::write(file, ppm).unwrap();
        }
        drop(held);
        let ms = |d: Duration| d.as_secs_f64() * 1000.0 / ticks as f64;
        println!(
            "{name:>12}: step {:.2} ms, take {:.2} ms a tick (frame {}x, {:.1} MB)",
            ms(step),
            ms(copy),
            got,
            len as f64 / 1e6
        );
    }
}
