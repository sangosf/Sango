//! Spectator hiding, checked on a recorded match: plays it twice, as the
//! replay player and as a live viewer that hides `--hide` of both
//! players' screens (default: everything), and checks the hiding changes
//! nothing the battle computes: per tick, on both consoles, the battle
//! state, the link record each console sends (pad, flags, the second
//! RNG's word) and the Noise value must be the same in both runs. Also
//! saves side-by-side pictures (plain | hidden) of both consoles every
//! `--every` ticks into `--out`, to look at.
//!
//! Usage: spectator_hiding_check <replay.sangoreplay>:<rom> --out DIR [--every N] [--hide BITS] [--ticks N]
//!
//! The words compared come from SANGO_DIAG_RAM (the link's RAM log); the
//! battle object's address is the build's (BA US by default here).

use std::sync::Arc;

fn game_of(family: &str, variant: u32) -> &'static tango_gamesupport::Game {
    tango_library::game::FAMILIES
        .iter()
        .find(|f| f.id == family)
        .unwrap()
        .games
        .iter()
        .find(|g| g.variant == variant as u8)
        .unwrap()
}

/// Battle object per build (+0x00 state, +0x07 Custom, +0x298 the link
/// record: pad, flags, RNG2), and the Noise object's value.
fn words(code: &[u8]) -> Vec<u32> {
    let (battle, noise) = match code {
        b"CRRE" => (0x021897ac, 0x0219a2a8),
        b"CRBE" => (0x0218978c, 0x0219a288),
        b"CRRJ" => (0x021832cc, 0x02193b18),
        _ => (0x0218328c, 0x02193ad8),
    };
    vec![battle, battle + 4, battle + 0x298, battle + 0x29c, battle + 0x2a0, noise + 8]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let out = std::path::PathBuf::from(flag("--out").expect("--out DIR"));
    let every: u32 = flag("--every").map(|v| v.parse().unwrap()).unwrap_or(600);
    let hide: u32 = flag("--hide").map(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap()).unwrap_or(0xff);
    let replay = Arc::new(tango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let total = replay.inputs.len() as u32;
    let ticks: u32 = flag("--ticks").map(|v| v.parse().unwrap()).unwrap_or(total).min(total);
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let logs = out.join("ram");
    let _ = std::fs::remove_dir_all(&logs);
    std::fs::create_dir_all(&logs).unwrap();
    let spec: Vec<String> = words(&rom[0xc..0x10]).iter().map(|w| format!("{w:x}")).collect();
    // The link's RAM log: one file per pair, in the order they're made.
    std::env::set_var("SANGO_DIAG_DIR", &logs);
    std::env::set_var("SANGO_DIAG_RAM", spec.join(","));

    let open = |hiding: Option<Arc<tango_match::spectator::Hiding>>| {
        let e = tango_session::replay::EngineReplay::new(games, [rom.clone(), rom.clone()], &replay).unwrap();
        let mut c = e.config;
        c.hiding = hiding;
        e.backend.open_replay(c).unwrap().playback().unwrap()
    };
    let shown = tango_match::spectator::EVERYTHING & !hide;
    let mut plain = open(None);
    let mut hidden = open(Some(Arc::new(tango_match::spectator::Hiding::new([shown, shown]))));
    let started = std::time::Instant::now();
    let mut saved = 0;
    while plain.cursor() < ticks {
        plain.step_bare();
        hidden.step_bare();
        if plain.cursor() % every == 0 {
            let (a, b) = (plain.frames(), hidden.frames());
            for seat in 0..2 {
                let (fa, fb) = (&a.frames[seat], &b.frames[seat]);
                if fa.len() != 512 * 192 * 4 || fb.len() != fa.len() {
                    continue;
                }
                // plain on the left, hidden on the right.
                let mut img = image::RgbaImage::new(1024 + 8, 192);
                for y in 0..192u32 {
                    for x in 0..512u32 {
                        let at = ((y * 512 + x) * 4) as usize;
                        img.put_pixel(x, y, image::Rgba(fa[at..at + 4].try_into().unwrap()));
                        img.put_pixel(x + 520, y, image::Rgba(fb[at..at + 4].try_into().unwrap()));
                    }
                }
                img.save(out.join(format!("t{:05}_p{}.png", plain.cursor(), seat + 1))).unwrap();
                saved += 1;
            }
        }
    }
    drop(plain);
    drop(hidden);
    println!("{ticks} ticks played twice in {:.1?}; {saved} pictures in {}", started.elapsed(), out.display());
    let [reticule, arrows, sounds, classes] = tango_gamesupport_sf3::spectator::hidden_counts();
    println!("     hidden: {reticule} Lock-On reticule draws, {arrows} Lock-On arrow draws, {sounds} sounds, {classes} class frames");

    // Compare the two runs' logs: every column but the wall clock; the
    // last line per tick (rollback never happens in a replay, but stay
    // general).
    let mut files: Vec<_> = std::fs::read_dir(&logs).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort_by_key(|p| {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        name.rsplit('_').next().unwrap().trim_end_matches(".log").parse::<u32>().unwrap_or(0)
    });
    if files.len() < 2 {
        println!("FAIL: expected two RAM logs, found {}", files.len());
        std::process::exit(1);
    }
    let read = |p: &std::path::Path| -> std::collections::BTreeMap<u32, String> {
        std::fs::read_to_string(p)
            .unwrap()
            .lines()
            .filter_map(|l| {
                let mut it = l.split(' ');
                it.next()?;
                let tick: u32 = it.next()?.parse().ok()?;
                Some((tick, it.collect::<Vec<_>>().join(" ")))
            })
            .collect()
    };
    let (a, b) = (read(&files[files.len() - 2]), read(&files[files.len() - 1]));
    let mut differing = 0;
    let mut first = None;
    for (tick, la) in &a {
        if b.get(tick) != Some(la) {
            differing += 1;
            first.get_or_insert((*tick, la.clone(), b.get(tick).cloned()));
        }
    }
    let compared = a.len().min(b.len());
    if differing == 0 && compared as u32 >= ticks {
        println!("ok   the battle computed the same with hiding on: {compared} ticks, battle state, both link records (pad, flags, RNG2) and Noise on both consoles");
    } else {
        println!("FAIL {differing} of {compared} ticks differ; first: {first:?}");
        std::process::exit(1);
    }
}
