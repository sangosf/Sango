//! What the replay viewer's main screen shows around a seek with a
//! display renderer (OpenGL) on: a [`sango_session::ReplaySession`] run on
//! the viewer's threads, sought around paused and playing, every picture
//! put up on the way listed with its scale. A 1x picture is a capture's,
//! the software renderer's look, and shouldn't show.
//!
//! Usage: replay_seek_probe <replay.sangoreplay> <rom0> <rom1> [scale]

use sango_session::{Drive, Session};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn game_of(family: &str, variant: u32) -> &'static sango_gamesupport::Game {
    sango_library::game::FAMILIES
        .iter()
        .find(|f| f.id == family)
        .expect("family")
        .games
        .iter()
        .find(|g| g.variant == variant as u8)
        .expect("variant")
}

/// Mean difference per byte between a picture (sampled down to native)
/// and a native one.
fn difference(size: (u32, u32), scale: u32, picture: &[u8], native: &[u8]) -> f64 {
    let (w, h, s) = (size.0 as usize, size.1 as usize, scale as usize);
    let mut sum = 0u64;
    for y in 0..h {
        for x in 0..w {
            let at = ((y * s + s / 2) * w * s + x * s + s / 2) * 4;
            for c in 0..3 {
                sum += picture[at + c].abs_diff(native[(y * w + x) * 4 + c]) as u64;
            }
        }
    }
    sum as f64 / (w * h * 3) as f64
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = std::fs::File::open(&args[0]).expect("replay unreadable");
    let replay = Arc::new(sango_replay::Replay::decode(std::io::BufReader::new(file)).expect("replay undecodable"));
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).expect("game info");
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let roms = [&args[1], &args[2]].map(|p| std::fs::read(p).expect("rom unreadable"));
    let scale: u8 = args.get(3).map_or(4, |s| s.parse().expect("scale"));
    let (session, workers, _stream) =
        sango_session::replay::ReplaySession::new(games, roms, replay, 48_000, false, false, vec![]).expect("session");
    let renderer = |scale| sango_match::DisplayRenderer {
        kind: sango_match::DisplayRendererKind::OpenGl,
        scale,
        ..Default::default()
    };
    session.set_display_renderer(renderer(scale));
    let (mut drive, seek, mut prefetch) = workers.split();
    std::thread::spawn(move || loop {
        if drive.paused() {
            drive.wait_while_paused();
            continue;
        }
        let started = Instant::now();
        if !drive.tick() {
            break;
        }
        std::thread::sleep(Duration::from_secs_f32(1.0 / drive.fps_target()).saturating_sub(started.elapsed()));
    });
    std::thread::spawn(move || while seek.wait_for_request() {
        while seek.step(u32::MAX) {}
    });
    std::thread::spawn(move || while prefetch.step(256) {});

    let far = 1500.min(session.total_ticks() - 200);
    let started = Instant::now();
    while session.is_booting() || session.prefetch_progress() < far + 200 || session.current_tick() < 300 {
        assert!(started.elapsed().as_secs() < 90, "the replay didn't get going");
        std::thread::sleep(Duration::from_millis(5));
    }
    let size = session.frame_size();
    let mut native_shown = 0;
    let mut watch = |name: &str, go: &dyn Fn()| {
        let mut last = session.frame_scaled().1;
        let started = Instant::now();
        go();
        println!("{name}:");
        let mut listed = 0;
        while started.elapsed() < Duration::from_millis(900) {
            let (scale, frame) = session.frame_scaled();
            if !Arc::ptr_eq(&frame, &last) {
                native_shown += (scale == 1) as u32;
                if listed < 6 || scale == 1 {
                    println!(
                        "  +{:3} ms: {scale}x at tick {}, {:.1} from the nearest capture's",
                        started.elapsed().as_millis(),
                        session.current_tick(),
                        session
                            .nearest_snapshot(session.current_tick())
                            .map_or(-1.0, |s| difference(size, scale, &frame, &s.framebuffer(session.swap_perspective()))),
                    );
                    listed += 1;
                }
                last = frame;
            }
            std::thread::sleep(Duration::from_micros(500));
        }
    };
    watch("playing, forward", &|| session.seek_to(far, true));
    watch("playing, back", &|| session.seek_to(700, true));
    watch("playing, back half a second (captures)", &|| {
        session.seek_to(session.current_tick() - 10, true)
    });
    watch("playing, to the start", &|| session.seek_to(0, true));
    session.set_paused(true);
    watch("paused, to a keyframe", &|| session.seek_to(960, false));
    watch("paused, forward", &|| session.seek_to(far, false));
    watch("paused, back 5", &|| session.seek_to(session.current_tick() - 5, false));
    watch("paused, swap to the opponent", &|| session.toggle_swap_perspective());
    watch("paused, back", &|| session.seek_to(800, false));
    watch("paused, pressed on an exact capture", &|| {
        session.scrub_preview_exact(790);
        std::thread::sleep(Duration::from_millis(80));
        session.seek_to(790, false);
    });
    watch("paused, to the start", &|| session.seek_to(0, false));
    session.set_pip_display_renderer(renderer(2));
    session.set_display_renderer(renderer(scale));
    session.set_opponent_visible(true);
    watch("paused with the opponent view, forward", &|| session.seek_to(1000, false));
    watch("paused with the opponent view, back", &|| session.seek_to(990, false));
    println!("  opponent view at {:?}x", session.pip_frame_scaled().map(|(scale, _)| scale));
    println!("{native_shown} native pictures shown");
    // A drag held still: its preview is a capture's, and stays up.
    session.scrub_preview(400, true);
    let preview = session.frame_scaled().1;
    std::thread::sleep(Duration::from_millis(600));
    let kept = Arc::ptr_eq(&preview, &session.frame_scaled().1);
    println!("a held drag's preview stayed up: {kept}");
    session.seek_to(400, false);
    std::thread::sleep(Duration::from_millis(900));
    println!("released: {}x at tick {}", session.frame_scaled().0, session.current_tick());
}
