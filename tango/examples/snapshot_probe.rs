//! Spectating's snapshot check: play a recorded match the way the
//! sending player's Sango follows it, take a state snapshot at every
//! turn start (the tick a Custom Screen closes), and check that a pair
//! restored from each snapshot reaches exactly the state the from-start
//! player has at the next turn start — and, from the first and the last
//! snapshot, at the end. Also reports each snapshot's size (raw and
//! zstd-compressed) and how long taking and compressing it took.
//!
//! Usage: snapshot_probe <replay.sangoreplay>:<rom>
//!
//! The ROM must be the one the recording ran on, as is (a recording made
//! with Mods or Patches needs those applied; this probe doesn't).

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

/// A state with each console's producer cookie zeroed: melonDS writes the
/// id of the emulator instance that produced a savestate into it (its
/// NDSG section's `InstanceCookie`, never loaded), so two pairs' states
/// differ there even when the consoles are identical.
fn without_cookies(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let mut from = 0;
    while let Some(at) = out[from..].windows(4).position(|w| w == b"NDSG").map(|p| p + from) {
        // Section tag at `at`; the cookie sits at a fixed distance into it
        // (after the 4 MB main RAM, the WRAMs and the registers before it).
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

struct Snap {
    tick: u32,
    bytes: Vec<u8>,
}

/// Where two exported states differ: how many bytes, and the first few
/// offsets (into the console-0 state, console-1 state, ...).
fn diff(a: &[u8], b: &[u8]) -> String {
    let mut n = 0;
    let mut first = Vec::new();
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x != y {
            n += 1;
            if first.len() < 8 {
                first.push(i);
            }
        }
    }
    let around: Vec<String> = first
        .iter()
        .map(|&i| {
            let lo = i.saturating_sub(24);
            let hi = (i + 8).min(a.len());
            let tag: String = a[lo..i.min(lo + 24)].iter().map(|&c| if c.is_ascii_graphic() { c as char } else { '.' }).collect();
            // The nearest melonDS savestate section tag before it.
            const TAGS: [&[u8; 4]; 24] = [
                b"NDCS", b"AESi", b"I2BP", b"SPFW", b"TKah", b"TKdm", b"GPUG", b"NWFi", b"WIFI", b"DSIG", b"TKiu",
                b"TKpr", b"SPPW", b"GP3D", b"SPTS", b"I2Ci", b"SPIG", b"I2Si", b"GBCS", b"NDSG", b"SPTi", b"CP15",
                b"DSPH", b"GBAC",
            ];
            let section = (0..=i)
                .rev()
                .take(8_000_000)
                .find_map(|j| TAGS.iter().find(|t| a[j..].starts_with(&t[..])).map(|t| (j, String::from_utf8_lossy(&t[..]).to_string())));
            let _ = (tag, hi, lo);
            format!("@{i}: viewer {:02x} reference {:02x} (section {:?})", a[i], b[i], section.map(|(j, t)| format!("{t} +{}", i - j)))
        })
        .collect();
    format!("{n} bytes differ (lengths {} / {}): {}", a.len(), b.len(), around.join(" | "))
}

fn frames_hash(r: &mut tango_match::Replay) -> u64 {
    let f = r.frames();
    hash(&[f.frames[0].clone(), f.frames[1].clone()].concat())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let f = std::fs::File::open(replay_path).expect("replay unreadable");
    let replay = Arc::new(tango_replay::Replay::decode(std::io::BufReader::new(f)).expect("replay undecodable"));
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).expect("game info");
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).expect("rom unreadable");
    let total = replay.inputs.len() as u32;
    println!("{total} ticks");

    let open = || {
        let engine = tango_session::replay::EngineReplay::new(games, [rom.clone(), rom.clone()], &replay).expect("engine");
        let set = engine.backend.open_replay(engine.config).expect("open");
        set.playback().expect("boot")
    };

    // The sending side: follow the match, snapshot at every turn start,
    // and remember the full state there (and at the end) to check
    // against.
    let mut reference = open();
    let mut snaps: Vec<Snap> = Vec::new();
    let mut ref_hash: std::collections::BTreeMap<u32, u64> = Default::default();
    let mut ref_raw: std::collections::BTreeMap<u32, Vec<u8>> = Default::default();
    let mut ref_frames: std::collections::BTreeMap<u32, u64> = Default::default();
    let mut was_custom = false;
    let (mut take_ms, mut zstd_ms, mut raw_sum, mut z_sum) = (Vec::new(), Vec::new(), 0usize, 0usize);
    let t = std::time::Instant::now();
    while reference.step() {
        let custom = reference.either_player_in_custom_screen();
        if was_custom && !custom {
            let t0 = std::time::Instant::now();
            let bytes = reference.export_state().expect("export").expect("this engine can export");
            let t1 = std::time::Instant::now();
            let z = zstd::bulk::compress(&bytes, 3).expect("zstd");
            let t2 = std::time::Instant::now();
            take_ms.push((t1 - t0).as_secs_f64() * 1e3);
            zstd_ms.push((t2 - t1).as_secs_f64() * 1e3);
            raw_sum += bytes.len();
            z_sum += z.len();
            let tick = reference.cursor();
            ref_hash.insert(tick, hash(&without_cookies(&bytes)));
            ref_frames.insert(tick, frames_hash(&mut reference));
            ref_raw.insert(tick, without_cookies(&bytes));
            println!(
                "turn start at tick {tick}: {:.2} MB raw, {:.2} MB zstd, snapshot {:.1} ms + zstd {:.1} ms",
                bytes.len() as f64 / 1e6,
                z.len() as f64 / 1e6,
                (t1 - t0).as_secs_f64() * 1e3,
                (t2 - t1).as_secs_f64() * 1e3
            );
            snaps.push(Snap { tick, bytes: z });
        }
        was_custom = custom;
    }
    let end_hash = hash(&without_cookies(&reference.export_state().unwrap().unwrap()));
    println!("reference played {} ticks in {:.1?}", reference.cursor(), t.elapsed());
    drop(reference);
    if snaps.is_empty() {
        println!("FAIL no turn start found");
        std::process::exit(1);
    }
    let n = snaps.len() as f64;
    println!(
        "{} snapshots: mean {:.2} MB raw, {:.2} MB zstd; take mean {:.1} ms max {:.1} ms; zstd mean {:.1} ms max {:.1} ms",
        snaps.len(),
        raw_sum as f64 / n / 1e6,
        z_sum as f64 / n / 1e6,
        take_ms.iter().sum::<f64>() / n,
        take_ms.iter().cloned().fold(0.0, f64::max),
        zstd_ms.iter().sum::<f64>() / n,
        zstd_ms.iter().cloned().fold(0.0, f64::max),
    );

    // A viewer joining from each snapshot: one fresh pair, restored from
    // each in turn, played to the next turn start.
    let mut failures = 0;
    let mut viewer = open();
    for (i, s) in snaps.iter().enumerate() {
        let raw = zstd::bulk::decompress(&s.bytes, 64 << 20).expect("unzstd");
        assert!(viewer.import_state(&raw, s.tick).expect("import"), "import refused");
        let until = snaps.get(i + 1).map(|n| n.tick).unwrap_or(total);
        while viewer.cursor() < until && viewer.step() {}
        let got_raw = without_cookies(&viewer.export_state().unwrap().unwrap());
        let got = hash(&got_raw);
        let want = if until == total { end_hash } else { ref_hash[&until] };
        let ok = got == want;
        if !ok && until != total {
            let fr = frames_hash(&mut viewer) == ref_frames[&until];
            println!("     screens {}; {}", if fr { "same" } else { "differ" }, diff(&got_raw, &ref_raw[&until]));
            if std::env::var("PROBE_DIFF_ONLY").is_ok() {
                std::process::exit(1);
            }
        }
        if !ok {
            failures += 1;
        }
        println!(
            "{} from the snapshot at {} to {}: {}",
            if ok { "ok  " } else { "FAIL" },
            s.tick,
            until,
            if ok { "same state" } else { "different state" }
        );
    }
    // From the first snapshot all the way to the end.
    let first = &snaps[0];
    let raw = zstd::bulk::decompress(&first.bytes, 64 << 20).unwrap();
    viewer.import_state(&raw, first.tick).unwrap();
    while viewer.step() {}
    let ok = hash(&without_cookies(&viewer.export_state().unwrap().unwrap())) == end_hash;
    if !ok {
        failures += 1;
    }
    println!(
        "{} from the first snapshot ({}) to the end ({}): {}",
        if ok { "ok  " } else { "FAIL" },
        first.tick,
        viewer.cursor(),
        if ok { "same state" } else { "different state" }
    );
    println!("{}", if failures == 0 { "all passed".to_string() } else { format!("{failures} failed") });
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
