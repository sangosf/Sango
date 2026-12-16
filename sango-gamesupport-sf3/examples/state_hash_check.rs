//! Does the in-match desync check agree between two honest peers?
//!
//! Plays a recorded match (or a bot match) the way netplay does: two
//! peers in one process, each a real rollback `Match` showing its own
//! seat (so each draws a different console, as two PCs do), the peer's
//! inputs arriving `--lag` ticks late each way so both guess and roll
//! back. Both run the desync check every `--every` ticks; every settled
//! hash one peer hands over is compared with the other's for the same
//! tick. Any difference is a false alarm (the peers are in sync by
//! construction: same inputs, same build). Also times the state hash
//! itself and the whole run with the check on and off.
//!
//!     state_hash_check <rom.nds> <replay.sangoreplay> [--rom2 <p2 rom.nds>] [--lag N] [--every N] [--pd N] [--ticks N] [--compare-off]
//!     state_hash_check <rom.nds> --bot <save0> <save1> [...]
//!
//! A recording's Mods and Patches are not applied (the peers are in
//! sync all the same; the match just strays from the recorded one).

use sango_match::HostInput;

struct Run {
    hashes: [Vec<(u32, u64)>; 2],
    rollbacks: u32,
    deepest: u32,
    secs: f64,
    ticks: u32,
}

#[allow(clippy::too_many_arguments)]
fn play(
    games: [&'static sango_gamesupport::Game; 2],
    roms: [&[u8]; 2],
    saves: &[Vec<u8>; 2],
    firmware_colors: [Option<u8>; 2],
    rng_seed: [u8; 16],
    rtc: std::time::SystemTime,
    match_type: (u8, u8),
    rows: &[[HostInput; 2]],
    lag: usize,
    every: u32,
    pd: u32,
) -> Run {
    let mut peers: Vec<sango_match::Match> = (0..2)
        .map(|local_player| {
            let peer = games[1 - local_player];
            let peer_rom = sango_match::PeerRom {
                code: *peer.rom_code,
                revision: peer.revision,
            };
            let m = games[local_player]
                .pvp
                .start(sango_match::StartConfig {
                    roms,
                    saves: [Some(&saves[0]), Some(&saves[1])],
                    firmware_colors,
                    rng_seed,
                    rtc,
                    match_type,
                    peer_rom,
                    local_player,
                    present_delay: pd,
                    audio: None,
                    cancel: None,
                })
                .unwrap_or_else(|e| panic!("peer {local_player}: start failed: {e}"));
            m.set_state_checks(every);
            m
        })
        .collect();
    let mut wire: [std::collections::VecDeque<(HostInput, i16)>; 2] = Default::default();
    let mut hashes: [Vec<(u32, u64)>; 2] = Default::default();
    let mut rollbacks = 0;
    let mut deepest = 0;
    let started = std::time::Instant::now();
    for row in rows {
        let prepared: Vec<_> = (0..2).map(|p| peers[p].prepare(row[p])).collect();
        for (p, input) in prepared.iter().enumerate() {
            wire[1 - p].push_back((input.input(), input.tick_advantage()));
        }
        for (p, input) in prepared.into_iter().enumerate() {
            while wire[p].len() > lag {
                let (i, adv) = wire[p].pop_front().unwrap();
                peers[p].add_remote_input(i, adv);
            }
            peers[p].advance(input).expect("advance");
            let depth = peers[p].last_rollback_depth();
            if depth > 0 {
                rollbacks += 1;
                deepest = deepest.max(depth);
            }
            hashes[p].extend(peers[p].take_state_hashes());
        }
    }
    let secs = started.elapsed().as_secs_f64();
    if every > 0 {
        let n = sango_match::diag::STATE_HASHES.swap(0, std::sync::atomic::Ordering::Relaxed);
        let us = sango_match::diag::STATE_HASH_US.swap(0, std::sync::atomic::Ordering::Relaxed);
        println!(
            "  desync check: {n} hashes for {} ticks of 2 peers, {:.3} ms each, {:.4} ms a tick per peer on average",
            rows.len(),
            us as f64 / 1000.0 / n.max(1) as f64,
            us as f64 / 1000.0 / (2 * rows.len()) as f64
        );
        // The hash's own cost, on the pair as it stands.
        let n = 50;
        let t = std::time::Instant::now();
        let mut x = 0u64;
        for _ in 0..n {
            x ^= peers[0].with_link(|l| l.state_hash()).unwrap_or(0);
        }
        println!(
            "  state hash: {:.3} ms each ({x:016x})",
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        );
    }
    Run {
        hashes,
        rollbacks,
        deepest,
        secs,
        ticks: rows.len() as u32,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].parse::<u32>().unwrap());
    let lag = flag("--lag").unwrap_or(4) as usize;
    let every = flag("--every").unwrap_or(60);
    let pd = flag("--pd").unwrap_or(1);
    let rom = std::fs::read(&args[0]).expect("rom");
    let rom2 = args
        .iter()
        .position(|a| a == "--rom2")
        .map(|i| std::fs::read(&args[i + 1]).expect("rom2"))
        .unwrap_or_else(|| rom.clone());
    let game_of = |rom: &[u8]| {
        *sango_gamesupport_sf3::FAMILIES
            .iter()
            .flat_map(|f| f.games.iter())
            .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
            .expect("not a registered Star Force 3 cart")
    };
    let games = [game_of(&rom), game_of(&rom2)];

    let (saves, firmware_colors, rng_seed, rtc, match_type, mut rows) = if args[1] == "--bot" {
        let saves = [std::fs::read(&args[2]).expect("save0"), std::fs::read(&args[3]).expect("save1")];
        // Keys that change every few ticks, a different rhythm each.
        let rows: Vec<[HostInput; 2]> = (0..flag("--ticks").unwrap_or(6000))
            .map(|t: u32| {
                [0u32, 1].map(|p| {
                    let seg = t / (5 + 4 * p);
                    let k = [0, sango_match::keys::A, sango_match::keys::B, sango_match::keys::UP, sango_match::keys::DOWN, sango_match::keys::L, 0]
                        [((seg.wrapping_mul(2_654_435_761) >> 9) % 7) as usize];
                    HostInput { keys: k, touch: None }
                })
            })
            .collect();
        (
            saves,
            [None; 2],
            *b"sango-statehash1",
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000),
            (1, 0),
            rows,
        )
    } else {
        let f = std::fs::File::open(&args[1]).expect("replay");
        let replay = sango_replay::Replay::decode(std::io::BufReader::new(f)).expect("decode");
        let rows: Vec<[HostInput; 2]> = replay
            .inputs
            .iter()
            .map(|row| {
                row.map(|i| HostInput {
                    keys: i.keys as u32,
                    touch: i.touch.map(|(x, y)| (x as u16, y as u16)),
                })
            })
            .collect();
        let colors = [0u8, 1].map(|seat| {
            replay
                .metadata
                .side(seat)
                .and_then(|side| side.firmware_color)
                .and_then(|c| u8::try_from(c).ok())
                .filter(|&c| c < 16)
        });
        (
            replay.srams.clone(),
            colors,
            replay.rng_seed,
            replay.rtc_time(),
            (replay.metadata.match_type as u8, replay.metadata.match_subtype as u8),
            rows,
        )
    };
    if let Some(t) = flag("--ticks") {
        rows.truncate(t as usize);
    }
    println!(
        "{} ticks, lag {lag}, present delay {pd}, a check every {every} ticks",
        rows.len()
    );
    let run = play(games, [&rom, &rom2], &saves, firmware_colors, rng_seed, rtc, match_type, &rows, lag, every, pd);
    let a: std::collections::BTreeMap<u32, u64> = run.hashes[0].iter().copied().collect();
    let b: std::collections::BTreeMap<u32, u64> = run.hashes[1].iter().copied().collect();
    let mut compared = 0;
    let mut differ = Vec::new();
    for (t, h) in &a {
        if let Some(h2) = b.get(t) {
            compared += 1;
            if h != h2 {
                differ.push(*t);
            }
        }
    }
    let in_order = run.hashes.iter().all(|h| h.windows(2).all(|w| w[0].0 + every == w[1].0));
    println!(
        "  with the check: {:.2} s ({:.3} ms a tick for both peers), {} rollbacks (deepest {}), hashes {} / {}, \
         in order with none missing: {in_order}; compared {compared}, differing {} {:?}",
        run.secs,
        run.secs * 1000.0 / run.ticks as f64,
        run.rollbacks,
        run.deepest,
        run.hashes[0].len(),
        run.hashes[1].len(),
        differ.len(),
        &differ[..differ.len().min(10)],
    );
    if args.iter().any(|a| a == "--compare-off") {
        let off = play(games, [&rom, &rom2], &saves, firmware_colors, rng_seed, rtc, match_type, &rows, lag, 0, pd);
        println!(
            "  without: {:.2} s ({:.3} ms a tick for both peers), {} rollbacks",
            off.secs,
            off.secs * 1000.0 / off.ticks as f64,
            off.rollbacks
        );
    }
    assert!(differ.is_empty(), "false desync reports");
    assert!(compared > 0, "nothing compared");
}
