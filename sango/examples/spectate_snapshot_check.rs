//! Spectating with snapshots, end to end through a relay: plays a
//! recorded match as the sending player's Sango does (the ticks queued
//! at match pace to the stream, a snapshot of now made whenever the
//! relay asks), while a viewer joins partway in, asks for a snapshot,
//! starts from it and plays at normal speed.
//! Checks the viewer ends on exactly the state the from-start replay
//! player reaches, and times the sending side's per-tick work.
//!
//! Usage: spectate_snapshot_check <relay ws url> <replay.sangoreplay>:<rom> [--speed N] [--join-at F] [--go-live-every S]
//!
//! `--go-live-every S` pauses the viewer 5 s and then presses Go live,
//! every S seconds after joining: it asks for a snapshot of now (the
//! relay asks the sending side's follower for one), and reports how long
//! each took to arrive and how far behind the newest tick it landed.
//!
//! The ROM must be the one the recording ran on, as is.

use std::sync::{Arc, Mutex};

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

/// A state with each console's producer cookie zeroed (see
/// snapshot_probe.rs).
fn without_cookies(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let mut from = 0;
    while let Some(at) = out[from..].windows(4).position(|w| w == b"NDSG").map(|p| p + from) {
        let cookie = at + 4_293_508;
        if cookie + 8 <= out.len() {
            out[cookie..cookie + 8].fill(0);
        }
        from = at + 4;
    }
    out
}

fn hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

#[derive(Default)]
struct Seen {
    header: Option<Vec<u8>>,
    snapshot: Option<(u32, Vec<u8>)>,
    available: u32,
    ended: bool,
}

struct Sink {
    seen: Arc<Mutex<Seen>>,
    rows: Arc<sango_match::ReplayInputs>,
}

impl sango_spectate::watch::WatchSink for Sink {
    fn joined(&mut self, joined: &sango_spectate::watch::Joined) {
        self.seen.lock().unwrap().header = Some(joined.header.clone());
    }
    fn ticks(&mut self, ticks: Vec<[sango_replay::stream::Input; 2]>) {
        self.rows.extend(ticks.into_iter().map(|r| {
            r.map(|i| sango_match::HostInput {
                keys: i.keys as u32,
                touch: i.touch.map(|(x, y)| (x as u16, y as u16)),
            })
        }));
    }
    fn ended(&mut self, _completed: bool) {
        self.rows.finish();
        self.seen.lock().unwrap().ended = true;
    }
    fn snapshot_available(&mut self, frame: u32) {
        println!("     viewer: snapshot at frame {frame} announced ({} ticks in)", self.rows.len());
        let mut s = self.seen.lock().unwrap();
        s.available = s.available.max(frame);
    }
    fn snapshot(&mut self, frame: u32, bytes: Vec<u8>) {
        println!("     viewer: snapshot at frame {frame} received ({} ticks in)", self.rows.len());
        self.seen.lock().unwrap().snapshot = Some((frame, bytes));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let relay = args[0].clone();
    let (replay_path, rom_path) = args[1].rsplit_once(':').expect("replay:rom");
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].parse::<f64>().unwrap());
    let speed = flag("--speed").unwrap_or(4.0);
    let file = std::fs::read(replay_path).unwrap();
    let replay = Arc::new(sango_replay::Replay::decode(&file[..]).unwrap());
    let total = replay.inputs.len() as u32;
    let join_at = flag("--join-at").map(|f| f as u32).unwrap_or(total / 2);
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    let engine = || sango_session::replay::EngineReplay::new(games, [rom.clone(), rom.clone()], &replay).unwrap();
    let mut failures = 0;
    let mut check = |ok: bool, what: String| {
        println!("{} {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            failures += 1;
        }
    };

    // The from-start state at the end, to check the viewer against.
    let (reference_end, follow_cost) = {
        let e = engine();
        let mut pb = e.backend.open_replay(e.config).unwrap().playback().unwrap();
        let t = std::time::Instant::now();
        while pb.step_bare() {}
        let cost = t.elapsed() / total.max(1);
        (hash(&without_cookies(&pb.export_state().unwrap().unwrap())), cost)
    };
    println!("from-start end state {reference_end:016x} ({total} ticks)");
    let (dark_end, dark_cost) = {
        let e = engine();
        let mut pb = e.backend.open_replay(e.config).unwrap().playback().unwrap();
        pb.set_render(false);
        let t = std::time::Instant::now();
        while pb.step_bare() {}
        let cost = t.elapsed() / total.max(1);
        (hash(&without_cookies(&pb.export_state().unwrap().unwrap())), cost)
    };
    // Not a check: following without pictures doesn't reach the same
    // state, which is why followers draw. Reported for the cost.
    println!(
        "{} {}",
        if dark_end == reference_end { "     " } else { "note:" },
        format!(
            "following without pictures: state {dark_end:016x} (from-start {reference_end:016x}), {dark_cost:.2?} a tick ({:.0}% of one core at match pace)",
            dark_cost.as_secs_f64() * 6000.0
        ),
    );
    // What following a match costs, the work the sending side's (or a
    // server's) follower does per tick: both consoles, drawing.
    println!(
        "     following costs {follow_cost:.2?} a tick ({:.0}% of one core at match pace)",
        follow_cost.as_secs_f64() * 60.0 * 100.0
    );

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let code = sango_net_protocol::derive::spectate_code(&replay.rng_seed);
    let header = sango_replay::encode_header(
        sango_replay::VERSION,
        replay.local_player_index,
        &replay.metadata,
        replay.rng_seed,
        [&replay.srams[0], &replay.srams[1]],
    )
    .unwrap();
    let (mut streamer, status) = sango_spectate::Streamer::new(
        rt.handle(),
        sango_spectate::Config {
            endpoint: relay.clone(),
            match_id: code.clone(),
            listed: false,
            info: sango_spectate::proto::MatchInfo::default(),
            passwords: Default::default(),
            hidden: [true; 2],
            sender_proof: Vec::new(),
        },
    );
    // The sending side's snapshot source. A player's Sango copies the
    // netplay session's settled state when asked (proven the same as a
    // replay pair's by rollback_snapshot_check); here a replay pair fed
    // the confirmed ticks at match pace stands in for that session.
    let sent_snapshots = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let follow_rows = Arc::new(sango_match::ReplayInputs::growing(Vec::new()));
    {
        let e = engine();
        let mut c = e.config;
        c.inputs = follow_rows.clone();
        let backend = e.backend;
        let sender = streamer.snapshot_sender();
        let count = sent_snapshots.clone();
        let wanted = streamer.snapshot_wanted();
        let rows = follow_rows.clone();
        std::thread::spawn(move || {
            let mut pair = backend.open_replay(c).unwrap().playback().unwrap();
            loop {
                if wanted.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    let raw = pair.export_state().unwrap().unwrap();
                    let z = sango_session::pvp::snapshots::compress(&raw).unwrap();
                    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    println!("     sender: snapshot at frame {}, {:.2} MB", pair.cursor(), z.len() as f64 / 1e6);
                    sender.send(pair.cursor(), z);
                }
                if pair.cursor() >= rows.len() as u32 {
                    if rows.is_complete() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    continue;
                }
                pair.step_bare();
            }
        });
    }
    streamer.start(header, replay.local_player_index);
    let tick = std::time::Duration::from_secs_f64(1.0 / (60.0 * speed));
    let feed_inputs = replay.inputs.clone();
    let completed = replay.is_complete;
    let feeder = std::thread::spawn(move || {
        let mut per_tick: Vec<u128> = Vec::with_capacity(feed_inputs.len());
        let started = std::time::Instant::now();
        for (n, &row) in feed_inputs.iter().enumerate() {
            if let Some(w) = (started + tick * n as u32).checked_duration_since(std::time::Instant::now()) {
                std::thread::sleep(w);
            }
            // What the netplay tick does per confirmed tick: the stream's
            // push and the follower's row.
            let t = std::time::Instant::now();
            streamer.push(row);
            follow_rows.extend([row.map(|i| sango_match::HostInput {
                keys: i.keys as u32,
                touch: i.touch.map(|(x, y)| (x as u16, y as u16)),
            })]);
            per_tick.push(t.elapsed().as_nanos());
        }
        follow_rows.finish();
        streamer.finish(completed);
        // Keep the streamer until the stream is done.
        (per_tick, streamer)
    });

    // The viewer joins partway in.
    while status.match_id().is_none() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    std::thread::sleep(tick * join_at);
    let seen = Arc::new(Mutex::new(Seen::default()));
    let rows = Arc::new(sango_match::ReplayInputs::growing(Vec::new()));
    let (watch, _wstatus) = sango_spectate::watch::Watch::start(
        rt.handle(),
        sango_spectate::watch::WatchConfig {
            endpoint: relay.clone(),
            match_id: code,
            password: String::new(),
            name: String::new(),
        },
        Box::new(Sink {
            seen: seen.clone(),
            rows: rows.clone(),
        }),
    );
    // As Sango does: open the player from the start data alone, as soon
    // as it comes (no ticks may have arrived yet).
    while seen.lock().unwrap().header.is_none() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let header = seen.lock().unwrap().header.clone().unwrap();
    let viewer_replay = sango_replay::Replay::decode(&header[..]).unwrap();
    check(viewer_replay.rng_seed == replay.rng_seed, "viewer: start data decodes".into());
    check(viewer_replay.inputs.is_empty(), "viewer: start data holds no ticks".into());
    let opened = sango_session::replay::EngineReplay::with_rows(games, [rom.clone(), rom.clone()], &viewer_replay, Some(rows.clone()));
    check(opened.is_ok(), format!("viewer: player opens from the start data with {} ticks in", rows.len()));
    let opened = opened.unwrap();
    let mut viewer = opened.backend.open_replay(opened.config).unwrap().playback().unwrap();
    // No snapshot is kept for joiners: ask for one of now, as Sango does.
    watch.request_fresh_snapshot();
    let join_asked = std::time::Instant::now();

    // Wait briefly for the join's snapshot (the follower may not have
    // made one yet), then play at normal speed, jumping when behind.
    let mut jumps = Vec::new();
    let mut requested = 0;
    let go_live_every = flag("--go-live-every").map(std::time::Duration::from_secs_f64);
    // A Go live in flight: when it was pressed.
    let mut go_live: Option<std::time::Instant> = None;
    let mut last_go_live = std::time::Instant::now();
    // Each Go live: (ms until the snapshot came, ticks it was behind the
    // newest tick then).
    let mut go_lives: Vec<(u128, u32)> = Vec::new();
    let started = std::time::Instant::now();
    let frame_time = std::time::Duration::from_secs_f64(1.0 / 60.0);
    let mut next = std::time::Instant::now();
    loop {
        let edge = rows.len() as u32;
        // Kept until the ticks up to it are in, as Sango does.
        let snap = {
            let mut s = seen.lock().unwrap();
            if s.snapshot.as_ref().is_some_and(|(frame, _)| *frame <= edge) {
                s.snapshot.take()
            } else {
                None
            }
        };
        let behind = edge.saturating_sub(viewer.cursor());
        if let (Some(every), None) = (go_live_every, go_live) {
            if !jumps.is_empty() && last_go_live.elapsed() >= every {
                watch.request_fresh_snapshot();
                go_live = Some(std::time::Instant::now());
            }
        }
        if let (Some((frame, _)), Some(pressed)) = (snap.as_ref(), go_live) {
            if *frame > viewer.cursor() {
                go_lives.push((pressed.elapsed().as_millis(), edge - frame));
                println!(
                    "     go live: a snapshot at frame {frame} came {} ms after asking, {} ticks behind the newest",
                    pressed.elapsed().as_millis(),
                    edge - frame
                );
                go_live = None;
                last_go_live = std::time::Instant::now();
            }
        }
        if let Some((frame, z)) = snap {
            let first = jumps.is_empty() && viewer.cursor() == 0;
            if jumps.is_empty() {
                println!("     viewer: joined from a snapshot of frame {frame} {} ms after asking, {} ticks behind the newest", join_asked.elapsed().as_millis(), edge - frame);
            }
            if frame <= edge && frame > viewer.cursor() && (first || behind > 120 || go_live_every.is_some()) {
                let raw = sango_session::pvp::snapshots::decompress(&z).unwrap();
                assert!(viewer.import_state(&raw, frame).unwrap());
                jumps.push((frame, behind));
            }
        }
        let available = seen.lock().unwrap().available;
        if go_live.is_none() && available > requested && available > viewer.cursor() && behind > 120 {
            requested = available;
            watch.request_snapshot();
        }
        // Before each Go live the viewer pauses 5 s (it has been looking
        // at something), so it is behind when it presses.
        let pausing = go_live_every.is_some_and(|every| {
            go_live.is_none() && !jumps.is_empty() && last_go_live.elapsed() + std::time::Duration::from_secs(5) >= every
        });
        if pausing {
        } else if viewer.cursor() < edge {
            viewer.step_bare();
        } else if rows.is_complete() {
            break;
        } else {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        next += frame_time;
        if let Some(w) = next.checked_duration_since(std::time::Instant::now()) {
            std::thread::sleep(w);
        } else {
            next = std::time::Instant::now();
        }
        if started.elapsed().as_secs() > 900 {
            break;
        }
    }
    let (per_tick, _streamer) = feeder.join().unwrap();
    let end = hash(&without_cookies(&viewer.export_state().unwrap().unwrap()));
    println!("viewer jumps (frame, ticks behind): {jumps:?}");
    check(!jumps.is_empty(), format!("viewer started from a snapshot (joined at frame {join_at}) and jumped {} time(s)", jumps.len()));
    check(
        viewer.cursor() == total && end == reference_end,
        format!("viewer ends on the from-start state ({end:016x} at {})", viewer.cursor()),
    );
    if go_live_every.is_some() {
        let n = go_lives.len().max(1) as f64;
        check(
            !go_lives.is_empty() && go_lives.iter().all(|&(ms, behind)| ms < 8000 && behind < 600),
            format!(
                "go live {} times: snapshot after {:.0} ms on average (worst {} ms), {:.1} ticks behind the newest on average",
                go_lives.len(),
                go_lives.iter().map(|g| g.0 as f64).sum::<f64>() / n,
                go_lives.iter().map(|g| g.0).max().unwrap_or(0),
                go_lives.iter().map(|g| g.1 as f64).sum::<f64>() / n
            ),
        );
    }
    check(
        sent_snapshots.load(std::sync::atomic::Ordering::Relaxed) > 0,
        format!("sender made {} snapshots", sent_snapshots.load(std::sync::atomic::Ordering::Relaxed)),
    );
    let mut sorted = per_tick.clone();
    sorted.sort_unstable();
    let mean = per_tick.iter().sum::<u128>() as f64 / per_tick.len().max(1) as f64;
    check(
        sorted[sorted.len() * 99 / 100] < 100_000,
        format!(
            "sending side per tick: mean {mean:.0} ns, p99 {} ns, max {} ns",
            sorted[sorted.len() * 99 / 100],
            sorted.last().unwrap()
        ),
    );
    drop(watch);
    println!("{}", if failures == 0 { "all passed".to_string() } else { format!("{failures} failed") });
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
