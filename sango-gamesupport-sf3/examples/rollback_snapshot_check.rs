//! Can a spectator's snapshot come from the netplay session's own
//! rollback state, instead of a second (follower) emulation?
//!
//! Two peers in one process, each a real rollback `Match`, exchange
//! inputs with a lag of `--lag` ticks each way (so both speculate and
//! roll back). At chosen confirmed points each peer's settled state
//! (built only from confirmed inputs) is exported as the link's bytes.
//! Afterwards a replay pair loads each export, plays the confirmed
//! inputs on, and its whole state is compared with the from-start replay
//! pair's 600 ticks later and at the end (melonDS's per-instance cookie
//! zeroed). Also compares each export with the replay state at the same
//! tick directly, and times exporting and compressing.
//!
//!     rollback_snapshot_check <rom.nds> <save0> <save1> [--lag N] [--ticks N] [--viewer-hiding] [--replay-engine N]

use sango_match::{keys, HostInput};

/// A state with what differs between identical runs zeroed: each
/// console's melonDS instance cookie (written, never loaded) and its 3D
/// engine's command queue slots (GP3D section, CmdFIFO + CmdPIPE: an
/// unused slot can differ between two plain from-start replays).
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
    let mut from = 0;
    while let Some(at) = out[from..].windows(4).position(|w| w == b"GP3D").map(|p| p + from) {
        // Section header (16 bytes), then the two queues: counters and
        // 256 + 4 eight-byte entries.
        let queues = at + 16..(at + 16 + 2 * 12 + 260 * 8).min(out.len());
        out[queues].fill(0);
        from = at + 4;
    }
    out
}

/// Where two states differ: up to 8 (offset, length) runs.
fn differing_spans(a: &[u8], b: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    let n = a.len().min(b.len());
    while i < n && out.len() < 8 {
        if a[i] != b[i] {
            let start = i;
            while i < n && a[i] != b[i] {
                i += 1;
            }
            out.push((start, i - start));
        }
        i += 1;
    }
    if a.len() != b.len() {
        out.push((n, a.len().abs_diff(b.len())));
    }
    out
}

fn hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// The same simple bot as headless_match: asks for and confirms the
/// Custom Screen, then fights, so turns keep coming and inputs change
/// often (predictions miss).
struct Bot {
    queue: std::collections::VecDeque<u32>,
    t: u32,
    seed: u32,
}

impl Bot {
    fn tap(&mut self, k: u32) {
        for _ in 0..4 {
            self.queue.push_back(k);
        }
        for _ in 0..6 {
            self.queue.push_back(0);
        }
    }
    fn next(&mut self) -> u32 {
        self.t += 1;
        if let Some(k) = self.queue.pop_front() {
            return k;
        }
        self.tap(keys::L);
        for _ in 0..20 {
            self.queue.push_back(0);
        }
        self.tap(keys::A);
        for _ in 0..3 {
            self.tap(keys::RIGHT);
        }
        self.tap(keys::UP);
        self.tap(keys::A);
        for _ in 0..12 {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let k = match self.seed % 5 {
                0 => keys::B,
                1 => keys::A,
                2 => keys::UP,
                3 => keys::DOWN,
                _ => 0,
            };
            self.tap(k);
            self.t += 1;
        }
        self.queue.pop_front().unwrap_or(0)
    }
}

struct Export {
    peer: usize,
    tick: u32,
    why: &'static str,
    bytes: Vec<u8>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].parse::<u32>().unwrap());
    let lag = flag("--lag").unwrap_or(4) as usize;
    let max_ticks = flag("--ticks").unwrap_or(9000);
    let firmware_colors = if args.iter().any(|arg| arg == "--firmware-colors") {
        [Some(0), Some(15)]
    } else {
        [None; 2]
    };
    // `--only 2:611,2:6774`: check just these (peer:frame) exports.
    let only: Option<Vec<(usize, u32)>> = args.iter().position(|a| a == "--only").map(|i| {
        args[i + 1]
            .split(',')
            .map(|s| {
                let (p, f) = s.split_once(':').unwrap();
                (p.parse::<usize>().unwrap() - 1, f.parse().unwrap())
            })
            .collect()
    });
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [std::fs::read(&args[1]).expect("save0"), std::fs::read(&args[2]).expect("save1")];
    let game = *sango_gamesupport_sf3::FAMILIES
        .iter()
        .flat_map(|f| f.games.iter())
        .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
        .expect("not a registered Star Force 3 cart");
    let rng_seed: [u8; 16] = *b"sango-rollback01";
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let match_type = (if args.iter().any(|arg| arg == "--practice") { 0 } else { 1 }, 0);
    let peer_rom = sango_match::PeerRom {
        code: *game.rom_code,
        revision: game.revision,
    };
    let mut matches: Vec<sango_match::Match> = (0..2)
        .map(|local_player| {
            game.pvp
                .start(sango_match::StartConfig {
                    roms: [&rom, &rom],
                    saves: [Some(&saves[0]), Some(&saves[1])],
                    firmware_colors,
                    rng_seed,
                    rtc,
                    match_type,
                    peer_rom,
                    local_player,
                    present_delay: 0,
                    audio: None,
                    cancel: None,
                })
                .unwrap_or_else(|e| panic!("peer {local_player}: start failed: {e}"))
        })
        .collect();
    println!("both peers primed; remote inputs arrive {lag} ticks late each way");

    let mut bots = [
        Bot { queue: Default::default(), t: 0, seed: 0x1234_5678 },
        Bot { queue: Default::default(), t: 0, seed: 0x9abc_def1 },
    ];
    // Inputs in flight to each peer: (input, tick advantage).
    let mut wire: [std::collections::VecDeque<(HostInput, i16)>; 2] = Default::default();
    let mut rows: [Vec<[HostInput; 2]>; 2] = Default::default();
    let mut exports: Vec<Export> = Vec::new();
    let mut export_ms = Vec::new();
    let mut zstd_ms = Vec::new();
    let mut zstd_mb = Vec::new();
    let mut after_rollback = 0;
    let mut rollbacks = 0u32;
    let mut deepest = 0u32;
    let mut was_custom = [false; 2];
    let mut turn_exports = 0;
    for tick in 0..max_ticks {
        let inputs = [0, 1].map(|p| HostInput {
            keys: bots[p].next(),
            touch: None,
        });
        let prepared: Vec<_> = (0..2).map(|p| matches[p].prepare(inputs[p])).collect();
        for p in 0..2 {
            wire[1 - p].push_back((prepared[p].input(), prepared[p].tick_advantage()));
        }
        for p in 0..2 {
            while wire[p].len() > lag {
                let (i, adv) = wire[p].pop_front().unwrap();
                matches[p].add_remote_input(i, adv);
            }
        }
        for (p, t) in prepared.into_iter().enumerate() {
            let advance = matches[p].advance(t).expect("advance");
            rows[p].extend(advance.confirmed_inputs);
            let depth = matches[p].last_rollback_depth();
            if depth > 0 {
                rollbacks += 1;
                deepest = deepest.max(depth);
            }
            // What to export: right after a rollback (a few), at turn
            // starts (the Custom Screen closing, read off the confirmed
            // samples), and every 1500 ticks.
            let custom = matches[p]
                .telemetry()
                .and_then(|h| h.lock().unwrap().samples().last().map(|(_, s)| s.custom))
                .map(|c| c[0] || c[1])
                .unwrap_or(false);
            let turn_start = was_custom[p] && !custom;
            was_custom[p] = custom;
            let why = if depth > 0 && tick > 600 && after_rollback < 6 {
                after_rollback += 1;
                Some("right after a rollback")
            } else if turn_start && tick > 300 && turn_exports < 8 {
                turn_exports += 1;
                Some("at a turn start")
            } else if tick % 1500 == 777 {
                Some("at a random confirmed frame")
            } else {
                None
            };
            if let Some(why) = why {
                let t = std::time::Instant::now();
                let (at, bytes) = matches[p].export_settled().expect("export");
                export_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                let t = std::time::Instant::now();
                let z = zstd::bulk::compress(&bytes, 3).unwrap();
                zstd_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                zstd_mb.push(z.len() as f64 / 1e6);
                exports.push(Export { peer: p, tick: at, why, bytes });
            }
        }
    }
    let n = rows[0].len().min(rows[1].len());
    let rows_agree = rows[0][..n] == rows[1][..n];
    println!(
        "{max_ticks} ticks played: {rollbacks} rollbacks (deepest {deepest} ticks), {n} confirmed rows; peers' rows agree: {rows_agree}"
    );
    assert!(rows_agree, "the two peers disagree on confirmed inputs");
    let rows: Vec<[HostInput; 2]> = rows[0][..n].to_vec();
    let total = rows.len() as u32;
    // Exports past the last confirmed row can't be played on.
    exports.retain(|e| e.tick + 600 <= total);
    if let Some(only) = &only {
        exports.retain(|e| only.contains(&(e.peer, e.tick)));
    }

    // With --viewer-hiding, the control replay and every pair landing an
    // export run as a live viewer's do, with the spectator traps
    // installed, here hiding nothing: traps that change nothing must not
    // change the match (on the JIT they used to decide where its blocks
    // ended).
    let viewer_hiding = args.iter().any(|arg| arg == "--viewer-hiding");
    // With --replay-engine N, the replay pairs run as a recording made on
    // engine half N would (5: the interpreter), to compare their result
    // with another build's. Exports then can't land (the peers ran this
    // build's engine), so only the from-start line means anything.
    let replay_sim = match flag("--replay-engine") {
        Some(engine) => (engine << 16) | (game.pvp.sim_version() & 0xffff),
        None => game.pvp.sim_version(),
    };
    let open = |viewer: bool| {
        let set = game
            .pvp
            .open_replay(sango_match::ReplayConfig {
                roms: [rom.clone(), rom.clone()],
                saves: saves.clone(),
                firmware_colors,
                inputs: std::sync::Arc::new(sango_match::ReplayInputs::complete(rows.clone())),
                rng_seed,
                rtc,
                match_type,
                local_player: 0,
                peer_rom,
                want_stats: false,
                hiding: (viewer && viewer_hiding)
                    .then(|| std::sync::Arc::new(sango_match::spectator::Hiding::new([u32::MAX; 2]))),
                battle_music_off: None,
                sim_version: replay_sim,
            })
            .expect("open replay");
        set.playback().expect("boot replay")
    };

    // The from-start replay pair's state at every tick that matters.
    let mut wanted: std::collections::BTreeSet<u32> = Default::default();
    for e in &exports {
        wanted.insert(e.tick);
        wanted.insert(e.tick + 600);
    }
    let mut reference: std::collections::BTreeMap<u32, Vec<u8>> = Default::default();
    let mut pb = open(false);
    loop {
        if wanted.contains(&pb.cursor()) {
            reference.insert(pb.cursor(), without_cookies(&pb.export_state().unwrap().unwrap()));
        }
        if !pb.step_bare() {
            break;
        }
    }
    let end_state = without_cookies(&pb.export_state().unwrap().unwrap());
    let end = hash(&end_state);
    drop(pb);
    println!("from-start replay: {} ticks, end state {end:016x}", total);
    if let Ok(dir) = std::env::var("DUMP_DIR") {
        let _ = std::fs::write(format!("{dir}/end_reference_{}.bin", std::process::id()), &end_state);
    }
    // Control: the from-start replay a second time, which should match
    // itself; if it doesn't, an end that differs says nothing.
    let mut again = open(true);
    while again.step_bare() {}
    let again_state = without_cookies(&again.export_state().unwrap().unwrap());
    drop(again);
    let control_diff = differing_spans(&end_state, &again_state);
    println!(
        "control: the from-start replay again ends {}\n",
        if control_diff.is_empty() { "the same".to_string() } else { format!("DIFFERENT at {control_diff:?}") }
    );
    assert!(control_diff.is_empty(), "the reference replay did not reproduce its own result");

    let mut failures = 0;
    for e in &exports {
        let raw = without_cookies(&e.bytes);
        let at = &reference[&e.tick];
        let differing = raw.iter().zip(at.iter()).filter(|(a, b)| a != b).count() + raw.len().abs_diff(at.len());
        let mut v = open(true);
        while v.cursor() < 1 {
            v.step_bare();
        }
        assert!(v.import_state(&e.bytes, e.tick).unwrap(), "import");
        while v.cursor() < e.tick + 600 {
            v.step_bare();
        }
        let later = hash(&without_cookies(&v.export_state().unwrap().unwrap())) == hash(&reference[&(e.tick + 600)]);
        while v.step_bare() {}
        let v_end = without_cookies(&v.export_state().unwrap().unwrap());
        let at_end = hash(&v_end) == end;
        if !at_end {
            println!("     at the end it differs at {:?}", differing_spans(&end_state, &v_end));
            if let Ok(dir) = std::env::var("DUMP_DIR") {
                let _ = std::fs::write(format!("{dir}/end_reference.bin"), &end_state);
                let _ = std::fs::write(format!("{dir}/end_from_snapshot.bin"), &v_end);
            }
        }
        let ok = later && at_end;
        if !ok {
            failures += 1;
        }
        println!(
            "{} P{} {:<28} frame {:>5}: {} bytes differ there; 600 later {}, at the end {}",
            if ok { "ok  " } else { "FAIL" },
            e.peer + 1,
            e.why,
            e.tick,
            differing,
            if later { "same" } else { "DIFFERENT" },
            if at_end { "same" } else { "DIFFERENT" },
        );
    }
    let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let max = |v: &[f64]| v.iter().cloned().fold(0.0, f64::max);
    println!(
        "\nexporting the settled state: {:.1} ms on average (max {:.1}); zstd: {:.1} ms (max {:.1}), {:.2} MB",
        avg(&export_ms),
        max(&export_ms),
        avg(&zstd_ms),
        max(&zstd_ms),
        avg(&zstd_mb)
    );
    println!("{}", if failures == 0 { "all passed".to_string() } else { format!("{failures} failed") });
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
