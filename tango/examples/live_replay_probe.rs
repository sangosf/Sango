//! Spectating's playback check: play a recorded match through
//! [`tango_session::replay::ReplaySession::new_live`] the way a viewer
//! does — its rows arriving a batch at a time on another thread, the
//! player waiting at the end of what has arrived, one catch-up seek
//! toward the live edge — and through the ordinary replay player, and
//! check both land on the same final state (tick and both screens).
//!
//! Usage: live_replay_probe <replay.sangoreplay>:<rom> [--info]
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
    // No snapshots here: play from the start (as Sango does when none
    // comes), not hold for one.
    session.release_live_hold();
    loop {
        if !driver.tick() || started.elapsed().as_secs() > 600 {
            break;
        }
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
    let file_end = play_out(&session, &mut driver, None, false);
    println!("replay player: tick {} screens {:016x} {:016x} ({:.1?})", file_end.0, file_end.1[0], file_end.1[1], t.elapsed());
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
        // Everything shown: the pictures are compared with the replay player's.
        Arc::new(tango_match::spectator::Hiding::new([tango_match::spectator::EVERYTHING; 2])),
    )
    .expect("open live");
    let feeder = {
        let inputs = inputs.clone();
        std::thread::spawn(move || {
            // About a second of match per batch, a little faster than
            // the player can keep up with at times and slower at others.
            for chunk in rows[first..].chunks(60) {
                std::thread::sleep(std::time::Duration::from_millis(40));
                inputs.extend(chunk.iter().copied());
            }
            inputs.finish();
        })
    };
    let mut driver = workers.into_driver();
    let t = std::time::Instant::now();
    let live_end = play_out(&session, &mut driver, Some(&inputs), true);
    feeder.join().unwrap();
    println!("live viewer:   tick {} screens {:016x} {:016x} ({:.1?})", live_end.0, live_end.1[0], live_end.1[1], t.elapsed());
    let ok = live_end == file_end && file_end.0 as usize == total;
    println!("{}", if ok { "ok   same final state" } else { "FAIL final states differ" });
    std::process::exit(if ok { 0 } else { 1 });
}
