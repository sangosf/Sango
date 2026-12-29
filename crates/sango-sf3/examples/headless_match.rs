//! Two peers, one process: each starts the match through the
//! registration's own engine (`Game::pvp.start`, i.e. boot a pair, run
//! the priming walk, arm telemetry, wrap it in the rollback `Match`),
//! and the two exchange inputs every tick as a lossless network would.
//! A simple bot plays both seats until the game reports the match over.
//!
//!     headless_match <rom.nds[+rom1.nds]> <save0> <save1> [mode subtype] [max_ticks] [--passive1] [--shots DIR] [--peer1-roms A.nds+B.nds] [--lag N]
//!
//! `--lag N` delivers each peer's input N ticks late, so both peers
//! speculate and roll back (the telemetry must revoke and re-record).
//!
//! `--peer1-roms` gives peer 1 its own view of the two carts, as when
//! one player runs a local-only Patch the other doesn't have: if the
//! peers' records still agree, the Patch doesn't change the match.
//!
//! mode 0 Practice / 1 Battle, subtype 0 one match / 1 best of three.
//! Prints the walk's outcome, the lifecycle events Tango records, HP
//! samples, and whether the two peers' records agree.

use sango_match::telemetry::Event;
use sango_match::{keys, HostInput};

/// A tiny per-seat bot: confirms its Custom Screen (take the first card,
/// then OK), then alternates using a card and the buster, and keeps
/// asking for the Custom Screen (L) so turns keep coming, which is
/// what ends a match that nobody wins by KO.
struct Bot {
    queue: std::collections::VecDeque<u32>,
    t: u32,
    /// Only confirm the Custom Screen and ask for the next one: never
    /// attack, so the other seat wins on HP at the turn limit.
    passive: bool,
}

impl Bot {
    fn new(passive: bool) -> Self {
        Bot {
            queue: Default::default(),
            t: 0,
            passive,
        }
    }

    fn tap(&mut self, k: u32) {
        for _ in 0..4 {
            self.queue.push_back(k);
        }
        for _ in 0..6 {
            self.queue.push_back(0);
        }
    }

    /// A fixed cycle that doesn't depend on reading the Custom Screen:
    /// ask for it (L), confirm it (first card, then over to OK), then
    /// fight for a while. Outside the Custom Screen the confirm keys are
    /// just a card use and a step; inside it, they close it.
    fn next(&mut self, _custom_open: bool) -> u32 {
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
            if self.passive {
                self.tap(0);
            } else if self.t % 2 == 0 {
                self.tap(keys::B);
            } else {
                self.tap(keys::A);
            }
            self.t += 1;
        }
        self.queue.pop_front().unwrap_or(0)
    }
}

fn main() {
    // SF3_DATASHARING: the direct feed off (the game's own DataSharing path).
    if std::env::var_os("SF3_DATASHARING").is_some() {
        sango_sf3::pvp::set_direct_input(false);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lag: usize = args.iter().position(|a| a == "--lag").map(|i| args[i + 1].parse().unwrap()).unwrap_or(0);
    let args: Vec<String> = match args.iter().position(|a| a == "--lag") {
        Some(i) => [&args[..i], &args[i + 2..]].concat(),
        None => args,
    };
    let shots = args.iter().position(|a| a == "--shots").map(|i| args[i + 1].clone());
    let args: Vec<String> = match args.iter().position(|a| a == "--shots") {
        Some(i) => args[..i].to_vec(),
        None => args,
    };
    let peer1_roms = args.iter().position(|a| a == "--peer1-roms").map(|i| args[i + 1].clone());
    let args: Vec<String> = match args.iter().position(|a| a == "--peer1-roms") {
        Some(i) => [&args[..i], &args[i + 2..]].concat(),
        None => args,
    };
    let args: Vec<String> = args.into_iter().filter(|a| a != "--passive1").collect();
    // `rom.nds` may be `rom0.nds+rom1.nds`: seat 1 on the other version.
    let mut rom_paths = args[0].split('+');
    let rom = std::fs::read(rom_paths.next().unwrap()).expect("rom");
    let rom1 = rom_paths.next().map(|p| std::fs::read(p).expect("rom1"));
    let rom1 = rom1.as_ref().unwrap_or(&rom);
    let peer1: Option<[Vec<u8>; 2]> = peer1_roms.map(|spec| {
        let mut it = spec.split('+').map(|p| std::fs::read(p).expect("peer1 rom"));
        let a = it.next().unwrap();
        let b = it.next().unwrap_or_else(|| a.clone());
        [a, b]
    });
    let saves = [
        std::fs::read(&args[1]).expect("save0"),
        std::fs::read(&args[2]).expect("save1"),
    ];
    let match_type = (
        args.get(3).map(|s| s.parse().unwrap()).unwrap_or(0u8),
        args.get(4).map(|s| s.parse().unwrap()).unwrap_or(0u8),
    );
    let max_ticks: u32 = args.get(5).map(|s| s.parse().unwrap()).unwrap_or(30000);

    // The registration the cart's header names (game code, revision).
    let game = *sango_sf3::FAMILIES
        .iter()
        .flat_map(|f| f.games.iter())
        .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
        .expect("not a registered Star Force 3 cart");
    // Recognition: the dumps must parse as this game's saves.
    for (i, s) in saves.iter().enumerate() {
        match (game.parse_save_fn)(s) {
            Ok(_) => println!("save {i}: recognized"),
            Err(e) => println!("save {i}: NOT recognized: {e}"),
        }
    }

    let rng_seed: [u8; 16] = *b"sango-sf3-test01";
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let start = std::time::Instant::now();
    // HEADLESS_SOUND=<file.raw>: peer 0's sound as a host plays it, with
    // 3 ticks queued (so a rollback finds part of it heard), at the
    // match speed HEADLESS_SPEED (0.97) for 5 s of every 10: s16 stereo.
    // HEADLESS_LISTEN=1: in real time instead, each peer on its own
    // thread, with a sound callback taking 10 ms every 10 ms from 50 ms
    // queued; counts the ones that come up short.
    let sound_path = std::env::var_os("HEADLESS_SOUND");
    let listen = std::env::var_os("HEADLESS_LISTEN").is_some();
    let slow: f64 = std::env::var("HEADLESS_SPEED").map_or(0.97, |s| s.parse().unwrap());
    let (mut sound_in, mut sound_out) = match listen || sound_path.is_some() {
        true => {
            let (into, out) = sango_match::audio::channel(1 << 16);
            (Some(into), Some(out))
        }
        false => (None, None),
    };
    let mut sound: Vec<i16> = Vec::new();
    let mut matches: Vec<sango_match::Match> = (0..2)
        .map(|local_player| {
            let t = std::time::Instant::now();
            let m = game
                .pvp
                .start(sango_match::StartConfig {
                    roms: match (&peer1, local_player) {
                        (Some([a, b]), 1) => [a, b],
                        _ => [&rom, rom1],
                    },
                    saves: [Some(&saves[0]), Some(&saves[1])],
                    firmware_colors: [None; 2],
                    rng_seed,
                    rtc,
                    match_type,
                    peer_rom: sango_match::PeerRom {
                        code: *game.rom_code,
                        revision: game.revision,
                    },
                    local_player,
                    present_delay: 0,
                    audio: if local_player == 0 { sound_in.take() } else { None },
                    cancel: None,
                })
                .unwrap_or_else(|e| panic!("peer {local_player}: start failed: {e}"));
            println!("peer {local_player}: primed in {:.1?}", t.elapsed());
            m
        })
        .collect();
    if shots.is_some() {
        for m in &mut matches {
            m.render_seats();
        }
    }

    let passive1 = std::env::args().any(|a| a == "--passive1");
    let mut bots = [Bot::new(false), Bot::new(passive1)];
    let mut seen = [0usize; 2];
    let mut ended_at = None;
    let loop_start = std::time::Instant::now();
    let mut advance_time = std::time::Duration::ZERO;
    let mut rollback_max = 0;
    let (mut rollbacks, mut longest) = (0u32, std::time::Duration::ZERO);
    let mut wire: [std::collections::VecDeque<_>; 2] = Default::default();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let listener = sound_out.take_if(|_| listen).map(|mut out| {
        let done = done.clone();
        std::thread::spawn(move || {
            let (mut fills, mut short, mut missing) = (0u32, 0u32, 0.0f64);
            let (mut least, mut level) = (f64::MAX, 0.0f64);
            let mut buf = Vec::new();
            while (out.available() as f64) < out.sample_rate() * 0.05 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let start = std::time::Instant::now();
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                fills += 1;
                std::thread::sleep((start + std::time::Duration::from_millis(10) * fills).saturating_duration_since(std::time::Instant::now()));
                let want = (out.sample_rate() * 0.01) as usize;
                buf.resize(want * 2, 0);
                let queued = out.available() as f64 / out.sample_rate() * 1000.0;
                (least, level) = (least.min(queued), level + queued);
                // Held near 50 ms, as a host's stream does.
                if queued > 75.0 {
                    out.skip(((queued - 50.0) / 1000.0 * out.sample_rate()) as usize);
                }
                let got = out.read(&mut buf);
                short += (got < want) as u32;
                missing += (want - got) as f64 / out.sample_rate() * 1000.0;
            }
            println!("listener: {fills} fills of 10 ms, {short} short, {missing:.0} ms missing; {least:.0} ms queued at least, {:.0} on average", level / fills as f64);
        })
    });
    for tick in 0..max_ticks {
        if listen {
            let due = loop_start + std::time::Duration::from_secs_f64(tick as f64 / 59.8261);
            std::thread::sleep(due.saturating_duration_since(std::time::Instant::now()));
        }
        // Each seat's bot reads the Custom Screen flags off peer 0's
        // latest sample (both peers hold the same ones).
        let custom = matches[0]
            .telemetry()
            .and_then(|h| h.lock().unwrap().samples().last().map(|(_, s)| s.custom))
            .unwrap_or([false; 2]);
        let inputs = [0, 1].map(|p| HostInput {
            keys: bots[p].next(custom[p]),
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
        let t0 = std::time::Instant::now();
        if listen {
            std::thread::scope(|s| {
                for (m, t) in matches.iter_mut().zip(prepared) {
                    s.spawn(move || m.advance(t).expect("advance"));
                }
            });
        } else {
            for (m, t) in matches.iter_mut().zip(prepared) {
                m.advance(t).expect("advance");
            }
        }
        advance_time += t0.elapsed();
        longest = longest.max(t0.elapsed());
        rollbacks += (matches[0].last_rollback_depth() > 0) as u32;
        if let Some(out) = &sound_out {
            let speed = if tick % 600 >= 300 { slow } else { 1.0 };
            out.set_speed(speed);
        }
        if let Some(out) = sound_out.as_mut().filter(|_| tick >= 3) {
            let n = out.available().saturating_sub((out.sample_rate() * 0.05) as usize);
            let at = sound.len();
            sound.resize(at + n * 2, 0);
            out.read(&mut sound[at..]);
        }
        rollback_max = rollback_max.max(matches[0].last_rollback_depth().max(matches[1].last_rollback_depth()));
        if tick % 300 == 299 {
            println!(
                "tick {tick:6}: {:.1} ticks/s overall, advance {:.2} ms/tick, max rollback depth {rollback_max}",
                (tick + 1) as f64 / loop_start.elapsed().as_secs_f64(),
                advance_time.as_secs_f64() * 1000.0 / (tick + 1) as f64
            );
        }

        for (p, m) in matches.iter().enumerate() {
            let Some(h) = m.telemetry() else { continue };
            let store = h.lock().unwrap();
            // A rollback may have revoked events printed before.
            seen[p] = seen[p].min(store.events().len());
            for (at, e) in &store.events()[seen[p]..] {
                println!("peer {p} tick {at:6}: {e:?}");
                if *e == Event::MatchEnded && p == 0 {
                    ended_at.get_or_insert(tick);
                }
            }
            seen[p] = store.events().len();
        }
        if tick % 600 == 0 {
            if let Some((at, s)) = matches[0]
                .telemetry()
                .and_then(|h| h.lock().unwrap().samples().last().cloned())
            {
                println!(
                    "tick {tick:6}: sample @{at}: hp {}/{} tiles {:?}/{:?} custom {:?}",
                    s.units[0].hp, s.units[1].hp, s.units[0].tile, s.units[1].tile, s.custom
                );
            }
            if let Some(dir) = &shots {
                for (p, m) in matches.iter_mut().enumerate() {
                    if let Some(rgba) = m.frame() {
                        let _ = std::fs::create_dir_all(dir);
                        std::fs::write(format!("{dir}/peer{p}_{tick:06}.rgba"), rgba).unwrap();
                    }
                }
            }
        }
        if ended_at.is_some_and(|e| tick >= e + 120) {
            break;
        }
    }

    println!("peer 0: {rollbacks} rollbacks; longest advance {longest:.1?}");
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(listener) = listener {
        listener.join().unwrap();
    }
    if let Some(path) = &sound_path {
        std::fs::write(path, sound.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    }

    let records: Vec<Vec<(u32, Event)>> = matches
        .iter()
        .map(|m| {
            m.telemetry()
                .map(|h| h.lock().unwrap().events().to_vec())
                .unwrap_or_default()
        })
        .collect();
    let samples: Vec<Vec<_>> = matches
        .iter()
        .map(|m| {
            m.telemetry()
                .map(|h| {
                    h.lock()
                        .unwrap()
                        .samples()
                        .iter()
                        .map(|(at, s)| format!("{at} {:?}", s))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    for (p, r) in records.iter().enumerate() {
        let uses: Vec<_> = r
            .iter()
            .filter_map(|(at, e)| match e {
                Event::ChipUsed { player, chip } => Some(format!("{at}:p{player}:{chip}")),
                _ => None,
            })
            .collect();
        println!("peer {p} card uses ({}): {}", uses.len(), uses.join(" "));
    }
    println!(
        "done in {:.1?}: match ended at tick {ended_at:?}; peers' event records agree: {}; samples agree: {} ({} samples)",
        start.elapsed(),
        records[0] == records[1],
        samples[0] == samples[1],
        samples[0].len()
    );
}
