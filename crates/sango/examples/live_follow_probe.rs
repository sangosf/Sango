//! How a live viewer keeps up: plays a recorded match through
//! [`sango_session::replay::ReplaySession::new_live`] paced as Sango
//! paces it (60 ticks a second on a thread of its own), with the moves
//! arriving as the relay delivers them (a batch of six about every 100
//! ms, with jitter), and reports how far behind the newest move playback
//! runs and how often it ran out and had to wait.
//!
//! Usage: live_follow_probe <replay.sangoreplay>:<rom> [--seconds N] [--no-hold] [--batch-ms N]
//!
//! `--no-hold` plays without holding a distance behind the edge (as
//! before), and `--batch-ms 1000` delivers a batch a second (as
//! before), for comparison. The ROM must be the one the recording ran on.

use std::sync::atomic::{AtomicBool, Ordering};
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

/// The players' tick rate (the DS's frame rate), which moves arrive at.
const TPS: f64 = 16_756_991.0 / 280_095.0;

/// Sango's buffer behind the live edge (crates/sango/src/app/spectate.rs).
const LIVE_BUFFER: u32 = 24;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].parse::<u64>().unwrap());
    let seconds = flag("--seconds").unwrap_or(60);
    let hold = !args.iter().any(|a| a == "--no-hold");
    let batch_ms = flag("--batch-ms").unwrap_or(100) as i64;
    let replay = Arc::new(sango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    let rom_for_snapshot = rom.clone();
    let rows: Vec<_> = replay
        .inputs
        .iter()
        .map(|r| {
            r.map(|i| sango_match::HostInput {
                keys: i.keys as u32,
                touch: i.touch.map(|(x, y)| (x as u16, y as u16)),
            })
        })
        .collect();
    let first = 120;
    let inputs = Arc::new(sango_match::ReplayInputs::growing(rows[..first].to_vec()));
    let (session, workers, audio) =
        sango_session::replay::ReplaySession::new_live(
            games,
            [rom.clone(), rom],
            replay.clone(),
            inputs.clone(),
            48_000,
            false,
            // Everything hidden: the viewer's heaviest case.
            Arc::new(sango_match::spectator::Hiding::new(if args.iter().any(|a| a == "--show-all") {
                [sango_match::spectator::EVERYTHING; 2]
            } else {
                [0, 0]
            })),
        )
            .unwrap();
    let session = Arc::new(session);
    let (drive, seek, prefetch) = workers.split();
    let stop = Arc::new(AtomicBool::new(false));

    // The drive thread, paced like Sango's.
    let drive_thread = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            use sango_session::Drive as _;
            let mut drive = drive;
            let mut next = std::time::Instant::now();
            // Each tick's own time, and the gaps between ticks starting
            // (what the audio feels as a hitch).
            let mut took = vec![];
            let mut gaps = vec![];
            let mut last = std::time::Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let t0 = std::time::Instant::now();
                gaps.push((t0 - last).as_secs_f64() * 1000.0);
                last = t0;
                if !drive.tick() {
                    break;
                }
                took.push(t0.elapsed().as_secs_f64() * 1000.0);
                next += std::time::Duration::from_secs_f32(1.0 / drive.fps_target().max(1.0));
                // As Sango's pacer: a late tick is made up by the next
                // ones; only far behind does the cadence start over.
                let now = std::time::Instant::now();
                if next > now {
                    std::thread::sleep(next - now);
                } else if now - next > std::time::Duration::from_millis(250) {
                    next = now;
                }
            }
            // Skip the boot and the first catch-up.
            let n = took.len();
            let skip = n.min(600);
            let (took, gaps) = (&mut took[skip..], &mut gaps[skip..]);
            let long = |v: &[f64], over: f64| v.iter().filter(|&&x| x > over).count();
            let worst: Vec<String> = {
                let mut w: Vec<(usize, f64)> = took.iter().copied().enumerate().collect();
                w.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
                w.iter().take(8).map(|(i, x)| format!("#{}: {x:.1} ms", i + skip)).collect()
            };
            took.sort_by(|a, b| a.partial_cmp(b).unwrap());
            gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let pct = |v: &[f64], p: f64| v[((v.len() - 1) as f64 * p) as usize];
            println!(
                "drive ticks: median {:.2} ms, p99 {:.2}, max {:.1}; over 16.7 ms {}, over 8 ms {}; gaps between ticks: median {:.2} ms, p99 {:.2}, max {:.1}, over 25 ms {}",
                pct(took, 0.5), pct(took, 0.99), pct(took, 1.0), long(took, 16.7), long(took, 8.0),
                pct(gaps, 0.5), pct(gaps, 0.99), pct(gaps, 1.0), long(gaps, 25.0)
            );
            println!("slowest ticks: {}", worst.join(", "));
        })
    };
    // The sound device: 512 frames at 48 kHz, on time.
    let audio_thread = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            use sango_session::audio::Source as _;
            let mut audio = audio;
            let mut buf = vec![[0i16; sango_session::audio::NUM_CHANNELS]; 512];
            let period = std::time::Duration::from_secs_f64(512.0 / 48_000.0);
            let mut next = std::time::Instant::now();
            while !stop.load(Ordering::Relaxed) {
                audio.fill(&mut buf);
                next += period;
                if let Some(w) = next.checked_duration_since(std::time::Instant::now()) {
                    std::thread::sleep(w);
                }
            }
        })
    };
    let seek_thread = std::thread::spawn(move || {
        while seek.wait_for_request() {
            while seek.step(u32::MAX) {}
        }
    });
    let no_prefetch = args.iter().any(|a| a == "--no-prefetch");
    let prefetch_thread = std::thread::spawn(move || {
        let mut prefetch = prefetch;
        while !no_prefetch && prefetch.step(256) {
            if prefetch.waiting() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    });

    // The relay: from where the first rows end, six ticks per batch at
    // match pace, delivered every 100 ms give or take 40.
    let feeder = {
        let inputs = inputs.clone();
        let stop = stop.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let mut sent = first;
            let mut seed = 0x9e37_79b9u32;
            while sent < rows.len() && !stop.load(Ordering::Relaxed) {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let jitter = (seed as i64 % (batch_ms * 4 / 5 + 1)) - batch_ms * 2 / 5;
                std::thread::sleep(std::time::Duration::from_millis((batch_ms + jitter) as u64));
                // Everything played by now, as the sending side has it.
                let due = (first as f64 + started.elapsed().as_secs_f64() * TPS) as usize;
                let to = due.min(rows.len());
                if to > sent {
                    inputs.extend(rows[sent..to].iter().copied());
                    sent = to;
                }
            }
            if sent >= rows.len() {
                inputs.finish();
            }
        })
    };

    // The viewer: once the player is up, land just behind the edge and
    // hold there, as Sango does.
    while session.is_booting() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if args.iter().any(|a| a == "--snapshot") {
        // As a joining viewer: a snapshot of a moment 2 s back (made by a
        // pair of our own), loaded and caught up from unseen.
        let at = session.total_ticks().saturating_sub(120);
        let e = sango_session::replay::EngineReplay::new(games, [rom_for_snapshot.clone(), rom_for_snapshot.clone()], &replay).unwrap();
        let mut pb = e.backend.open_replay(e.config).unwrap().playback().unwrap();
        while pb.cursor() < at {
            pb.step_bare();
        }
        let raw = pb.export_state().unwrap().unwrap();
        drop(pb);
        let asked = std::time::Instant::now();
        assert!(session.jump_to_raw_state(Arc::new(raw), at));
        let mut seen = vec![];
        while asked.elapsed().as_secs() < 20 {
            let now = session.live_joining();
            let label = format!("{now:?}").split(' ').next().unwrap_or("").to_owned();
            if seen.last() != Some(&label) {
                println!("  {:>6.0} ms: {label} (at {} of {})", asked.elapsed().as_secs_f64() * 1000.0, session.current_tick(), session.total_ticks());
                seen.push(label);
            }
            if now.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    } else {
        // No snapshot here: play from the start, as Sango does when none
        // comes.
        session.release_live_hold();
        session.seek_to(session.total_ticks().saturating_sub(LIVE_BUFFER), true);
        while session.pending_seek_target().is_some() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    session.set_paused(false);
    if hold {
        session.set_live_target(Some(LIVE_BUFFER));
    }
    std::thread::sleep(std::time::Duration::from_secs(1));
    sango_session::audio::glitches::take();
    let started = std::time::Instant::now();
    let mut behinds = Vec::new();
    let mut waits = 0u32;
    let mut was_waiting = false;
    let mut waiting_ms = 0u64;
    let mut last_print = std::time::Instant::now();
    // The audio keeps the pitch by time-stretching once the speed is
    // more than 5% off native, and stops within 1% (sango-session audio
    // stream): each switch drops a few ms. How often the trim does that.
    let (mut stretching, mut switches, mut stretch_ms) = (false, 0u32, 0u64);
    let mut max_off = 0f32;
    // After the first 20 s (the catch-up): time off native, and changes.
    let (mut off_ms, mut changes, mut last_trim) = (0u64, 0u32, 1f32);
    let start_tick = session.current_tick();
    while started.elapsed().as_secs() < seconds {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let behind = session.total_ticks().saturating_sub(session.current_tick());
        behinds.push(behind);
        let waiting = session.waiting_for_live();
        if waiting {
            waiting_ms += 5;
            if !was_waiting {
                waits += 1;
            }
        }
        was_waiting = waiting;
        let trim_now = session.live_trim();
        if started.elapsed().as_secs() >= 20 {
            if trim_now != 1.0 {
                off_ms += 5;
            }
            if trim_now != last_trim {
                changes += 1;
            }
        }
        last_trim = trim_now;
        let off = (trim_now - 1.0).abs();
        max_off = max_off.max(off);
        let now = if stretching { off > 0.01 } else { off > 0.05 };
        if now != stretching {
            switches += 1;
            stretching = now;
        }
        if stretching {
            stretch_ms += 5;
        }
        if last_print.elapsed().as_secs() >= 5 {
            last_print = std::time::Instant::now();
            println!(
                "  {:>4.0} s: {behind:>3} ticks behind ({:.2} s), trim {:.3}",
                started.elapsed().as_secs_f32(),
                behind as f32 / 60.0,
                session.live_trim()
            );
        }
    }
    let played = session.current_tick() - start_tick;
    let [short, missing, silent, reprimes, skips, switches] = sango_session::audio::glitches::take();
    println!("audio after the first second: {short} short fills ({missing} frames missing), {silent} silent fills, {reprimes} re-primes, {skips} skips, {switches} pitch-keeping switches");
    stop.store(true, Ordering::Relaxed);
    let mut sorted = behinds.clone();
    sorted.sort_unstable();
    let mean = behinds.iter().map(|&b| b as f64).sum::<f64>() / behinds.len() as f64;
    let last = &behinds[behinds.len() * 3 / 4..];
    let mean_last = last.iter().map(|&b| b as f64).sum::<f64>() / last.len() as f64;
    println!(
        "{}: behind the newest move: mean {:.2} s (last quarter {:.2} s), p95 {:.2} s, max {:.2} s",
        if hold { "holding 0.4 s" } else { "no hold" },
        mean / 60.0,
        mean_last / 60.0,
        sorted[sorted.len() * 95 / 100] as f64 / 60.0,
        *sorted.last().unwrap() as f64 / 60.0
    );
    println!(
        "ran out and waited {waits} times ({:.1} s in all), played {played} ticks in {seconds} s ({:.1} a second)",
        waiting_ms as f64 / 1000.0,
        played as f64 / seconds as f64
    );
    println!(
        "after 20 s: speed off native {:.1} s of {}, changed {changes} times",
        off_ms as f64 / 1000.0,
        seconds.saturating_sub(20)
    );
    println!(
        "speed off native by up to {:.1}%; time-stretching {:.1} s of {seconds} s, switched on or off {switches} times",
        max_off * 100.0,
        stretch_ms as f64 / 1000.0
    );
    drop(session);
    let _ = drive_thread.join();
    let _ = audio_thread.join();
    let _ = feeder.join();
    drop(seek_thread);
    drop(prefetch_thread);
    std::process::exit(0);
}
