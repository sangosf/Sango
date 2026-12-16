//! How big spectating snapshots are when taken often: follows a
//! recorded match the way a follower does, exports the pair's state
//! every `--every` ticks (default 600, 10 s), and reports each one's size
//! compressed on its own (as the sending side sends them now) and as a
//! difference from the one before (zstd with the previous state as its
//! dictionary), with the time each took. Checks every difference
//! unpacks to exactly its state.
//!
//! Usage: snapshot_delta_probe <replay.sangoreplay>:<rom> [--every N]

use std::sync::Arc;

fn game_of(family: &str, variant: u32) -> &'static sango_gamesupport::Game {
    sango_library::game::FAMILIES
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
    let every = args
        .iter()
        .position(|a| a == "--every")
        .map(|i| args[i + 1].parse::<u32>().unwrap())
        .unwrap_or(600);
    let replay = Arc::new(sango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    let e = sango_session::replay::EngineReplay::new(games, [rom.clone(), rom], &replay).unwrap();
    let mut pb = e.backend.open_replay(e.config).unwrap().playback().unwrap();
    let mut prev: Option<Vec<u8>> = None;
    let (mut full_sum, mut delta_sum, mut n) = (0usize, 0usize, 0usize);
    let mut failures = 0;
    while pb.step_bare() {
        if pb.cursor() % every != 0 {
            continue;
        }
        let raw = pb.export_state().unwrap().unwrap();
        let t = std::time::Instant::now();
        let full = zstd::bulk::compress(&raw, 3).unwrap();
        let full_ms = t.elapsed().as_secs_f64() * 1000.0;
        if let Some(prev) = &prev {
            let t = std::time::Instant::now();
            let mut c = zstd::bulk::Compressor::with_dictionary(3, prev).unwrap();
            c.set_parameter(zstd::zstd_safe::CParameter::WindowLog(25)).unwrap();
            let delta = c.compress(&raw).unwrap();
            let delta_ms = t.elapsed().as_secs_f64() * 1000.0;
            let mut d = zstd::bulk::Decompressor::with_dictionary(prev).unwrap();
            d.set_parameter(zstd::zstd_safe::DParameter::WindowLogMax(25)).unwrap();
            let back = d.decompress(&delta, raw.len() + 1024).unwrap();
            if back != raw {
                failures += 1;
            }
            println!(
                "  frame {:>6}: full {:>5.0} KB ({full_ms:>4.0} ms), difference {:>5.0} KB ({delta_ms:>4.0} ms){}",
                pb.cursor(),
                full.len() as f64 / 1024.0,
                delta.len() as f64 / 1024.0,
                if back == raw { "" } else { "  FAIL: doesn't unpack to its state" }
            );
            full_sum += full.len();
            delta_sum += delta.len();
            n += 1;
        }
        prev = Some(raw);
    }
    if n > 0 {
        println!(
            "every {every} ticks: full {:.0} KB on average, difference {:.0} KB ({:.1} KB/s of match vs {:.1})",
            full_sum as f64 / n as f64 / 1024.0,
            delta_sum as f64 / n as f64 / 1024.0,
            delta_sum as f64 / n as f64 / 1024.0 / (every as f64 / 60.0),
            full_sum as f64 / n as f64 / 1024.0 / (every as f64 / 60.0),
        );
    }
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
