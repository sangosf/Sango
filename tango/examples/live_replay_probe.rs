//! Spectating's playback check: play a recorded match through
//! [`tango_session::replay::ReplaySession::new_live`] the way a viewer
//! does — its rows arriving a batch at a time on another thread, the
//! player waiting at the end of what has arrived, one catch-up seek
//! toward the live edge — and through the ordinary replay player, and
//! check both land on the same final state (tick and both screens).
//! Then seeks both back to the same ticks and checks they land on the
//! same picture there: the live player's keyframe pass follows the
//! match, so seeking back works as in a replay.
//!
//! Usage: live_replay_probe <replay.sangoreplay>:<rom> [--info] [--seeks-only]
//!
//! `--seeks-only` skips playing both through (minutes) and checks only
//! the seeks: the live player's rows all arrive while it waits.
//!
//! The ROM must be the one the recording ran on, as is (a recording
//! made with Mods or Patches needs those applied; this probe doesn't).

use std::sync::Arc;

fn game_of(family: &str, variant: u32) -> &'static tango_gamesupport::Game {
    tango_library::game::FAMILIES
        .iter()
        .find(|f| f.id == family)
        .unwrap_or_else(|| panic!("family {family:?} not in this build"))
        .games
        .iter()
        .find(|g| g.variant == variant as u8)
        .expect("variant")
}

fn hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// Drive a session until it has played every row there will be; the
/// final capture's tick and both screens' hashes.
fn play_out(
    session: &tango_session::replay::ReplaySession,
    driver: &mut tango_session::replay::Driver,
    inputs: Option<&tango_match::ReplayInputs>,
    catch_up: bool,
) -> (u32, [u64; 2]) {
    use tango_session::Drive;
    let started = std::time::Instant::now();
    let mut sought = !catch_up;
    loop {
        if !driver.tick() || started.elapsed().as_secs() > 600 {
            break;
        }
        // The keyframe pass, a slice at a time beside playback (a live
        // pass waits at the edge).
        driver.prefetch_step(8);
        if !sought && !session.is_booting() && session.total_ticks() > 600 {
            // A new viewer's catch-up: jump close to what has arrived.
            session.seek_to(session.total_ticks() - 60, true);
            sought = true;
        }
        let complete = inputs.is_none_or(|i| i.is_complete());
        if complete && session.current_tick() >= session.total_ticks() && !session.is_booting() {
            break;
        }
    }
    let cap = session
        .clip_start_capture(session.current_tick() + 1)
        .expect("a capture at the end");
    (cap.tick(), [hash(&cap.frames.frames[0]), hash(&cap.frames.frames[1])])
}

/// Tick a session until its pair is up.
fn boot(session: &tango_session::replay::ReplaySession, driver: &mut tango_session::replay::Driver) {
    use tango_session::Drive;
    session.set_paused(true);
    while session.is_booting() {
        driver.tick();
    }
}

/// Seek to `target`, wait for the landing, and say where it landed and
/// what both screens show there, with how long the seek took.
fn seek_and_look(
    session: &tango_session::replay::ReplaySession,
    driver: &mut tango_session::replay::Driver,
    target: u32,
) -> ((u32, [u64; 2]), std::time::Duration) {
    use tango_session::Drive;
    session.seek_to(target, false);
    let t = std::time::Instant::now();
    while session.pending_seek_target().is_some() || session.current_tick() != target {
        driver.tick();
        if t.elapsed().as_secs() > 120 {
            break;
        }
    }
    let took = t.elapsed();
    let cap = session.clip_start_capture(session.current_tick() + 1).expect("a capture there");
    ((cap.tick(), [hash(&cap.frames.frames[0]), hash(&cap.frames.frames[1])]), took)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let f = std::fs::File::open(replay_path).expect("replay unreadable");
    let replay = Arc::new(tango_replay::Replay::decode(std::io::BufReader::new(f)).expect("replay undecodable"));
    for p in 0..2u8 {
        if let Some(s) = replay.metadata.side(p) {
            println!("p{}: {:?}", p + 1, s.game_info);
        }
    }
    if args.iter().any(|a| a == "--info") {
        return;
    }
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).expect("game info");
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).expect("rom unreadable");
    let rom_for_jump = rom.clone();
    let seeks_only = args.iter().any(|a| a == "--seeks-only");
    let total = replay.inputs.len();
    println!("{total} ticks, complete: {}", replay.is_complete);

    // The ordinary replay player.
    let (session, workers, _audio) = tango_session::replay::ReplaySession::new(
        games,
        [rom.clone(), rom.clone()],
        replay.clone(),
        48_000,
        false,
        false,
        vec![],
    )
    .expect("open");
    let mut driver = workers.into_driver();
    let t = std::time::Instant::now();
    let file_end = if seeks_only {
        boot(&session, &mut driver);
        (0, [0, 0])
    } else {
        play_out(&session, &mut driver, None, false)
    };
    println!("replay player: tick {} screens {:016x} {:016x} ({:.1?})", file_end.0, file_end.1[0], file_end.1[1], t.elapsed());
    while driver.prefetch_step(256) {}
    // The last is just past a snapshot the live player jumps to.
    let jump_at = total as u32 / 2 + 100;
    let targets = [total as u32 / 3, total as u32 / 2 + 7, 300, jump_at + 30];
    let file_seeks: Vec<_> = targets.iter().map(|&t| seek_and_look(&session, &mut driver, t).0).collect();
    drop(driver);
    drop(session);

    // A viewer: rows arrive in batches while it plays.
    let to_host = |row: &[tango_replay::stream::Input; 2]| {
        row.map(|i| tango_match::HostInput {
            keys: i.keys as u32,
            touch: i.touch.map(|(x, y)| (x as u16, y as u16)),
        })
    };
    let rows: Vec<_> = replay.inputs.iter().map(to_host).collect();
    let first = rows.len().min(120);
    let inputs = Arc::new(tango_match::ReplayInputs::growing(rows[..first].to_vec()));
    let (session, workers, _audio) = tango_session::replay::ReplaySession::new_live(
        games,
        [rom.clone(), rom],
        replay.clone(),
        inputs.clone(),
        48_000,
        false,
    )
    .expect("open live");
    let session = std::sync::Arc::new(session);
    let pace = if seeks_only { 0 } else { 40 };
    let feeder = {
        let inputs = inputs.clone();
        std::thread::spawn(move || {
            // About a second of match per batch, a little faster than
            // the player can keep up with at times and slower at others.
            for chunk in rows[first..].chunks(60) {
                std::thread::sleep(std::time::Duration::from_millis(pace));
                inputs.extend(chunk.iter().copied());
            }
            inputs.finish();
        })
    };
    let mut driver = workers.into_driver();
    let t = std::time::Instant::now();
    let mut ok = true;
    let mut seeks_ok = true;
    if seeks_only {
        boot(&session, &mut driver);
        feeder.join().unwrap();
        // A joiner's jump to a snapshot, as the sending side makes them:
        // the state of a pair played up to it.
        let snapshot = {
            let e = tango_session::replay::EngineReplay::new(games, [rom_for_jump.clone(), rom_for_jump.clone()], &replay).unwrap();
            let mut pb = e.backend.open_replay(e.config).unwrap().playback().unwrap();
            while pb.cursor() < jump_at {
                pb.step_bare();
            }
            pb.export_state().unwrap().unwrap()
        };
        let t = std::time::Instant::now();
        assert!(session.jump_to_raw_state(Arc::new(snapshot), jump_at));
        while session.current_tick() != jump_at && t.elapsed().as_secs() < 30 {
            use tango_session::Drive;
            driver.tick();
        }
        println!("     live player jumped to the snapshot at {} ({:.1?})", session.current_tick(), t.elapsed());
        // Play on from it a while, then seek back (before the snapshot
        // too, which the keyframe pass fills in after its own jump).
        // The seek walks on another thread (as Sango's seek thread does)
        // while this one asks for scrub previews, as a hovering window
        // would: they must not wait for the walk.
        let walker = {
            let session = session.clone();
            let mut driver = driver;
            std::thread::spawn(move || {
                let r = seek_and_look(&session, &mut driver, jump_at + 600);
                (r, driver)
            })
        };
        let mut slowest = std::time::Duration::ZERO;
        let mut asked = 0;
        while !walker.is_finished() {
            let t = std::time::Instant::now();
            let _ = session.nearest_snapshot(jump_at + asked % 600);
            slowest = slowest.max(t.elapsed());
            asked += 1;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let ((end, took), back) = walker.join().unwrap();
        driver = back;
        println!("     live player on past the snapshot: at {} in {took:.1?}", end.0);
        let quick = slowest < std::time::Duration::from_millis(20);
        println!(
            "{} {asked} scrub previews during that seek: slowest {slowest:.1?} (they don't wait for the walk)",
            if quick { "ok  " } else { "FAIL" }
        );
        if !quick {
            seeks_ok = false;
        }
    } else {
        let live_end = play_out(&session, &mut driver, Some(&inputs), true);
        feeder.join().unwrap();
        println!("live viewer:   tick {} screens {:016x} {:016x} ({:.1?})", live_end.0, live_end.1[0], live_end.1[1], t.elapsed());
        ok = live_end == file_end && file_end.0 as usize == total;
        println!("{}", if ok { "ok   same final state" } else { "FAIL final states differ" });
    }
    let pass = std::time::Instant::now();
    while driver.prefetch_step(256) {}
    println!("     live keyframe pass at {} of {total} ({:.1?} more to finish)", session.prefetch_progress(), pass.elapsed());
    for (&target, file) in targets.iter().zip(&file_seeks) {
        let (live, took) = seek_and_look(&session, &mut driver, target);
        let same = live == *file && live.0 == target;
        println!(
            "{} seek back to {target}: landed at {} in {took:.1?} (replay player: {}, screens {})",
            if same { "ok  " } else { "FAIL" },
            live.0,
            file.0,
            if live.1 == file.1 { "same" } else { "differ" }
        );
        ok &= same;
    }
    std::process::exit(if ok && seeks_ok { 0 } else { 1 });
}
