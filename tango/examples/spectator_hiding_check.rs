//! Spectator hiding, checked on a recorded match: plays it twice, as the
//! replay player and as a live viewer that hides `--hide` of both
//! players' screens (default: everything), and checks the hiding changes
//! nothing the battle computes: per tick, on both consoles, the battle
//! state, the link record each console sends (pad, flags, the second
//! RNG's word) and the Noise value must be the same in both runs, per
//! console battle frame (a frame may fall on another tick). Also
//! saves side-by-side pictures (plain | hidden) of both consoles every
//! `--every` ticks into `--out`, to look at.
//!
//! Usage: spectator_hiding_check <replay.sangoreplay>:<rom> --out DIR [--every N] [--hide BITS] [--ticks N] [--lock-on] [--noise-ranges]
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
/// record: pad, flags, RNG2), the Noise object's value, and the battle
/// feed's own frame count (its staging block +0x00).
fn words(code: &[u8]) -> Vec<u32> {
    let (battle, noise, feed) = match code {
        b"CRRE" => (0x021897ac, 0x0219a2a8, 0x0210c6bc),
        b"CRBE" => (0x0218978c, 0x0219a288, 0x0210c69c),
        b"CRRJ" => (0x021832cc, 0x02193b18, 0x0210667c),
        _ => (0x0218328c, 0x02193ad8, 0x0210665c),
    };
    vec![battle, battle + 4, battle + 0x298, battle + 0x29c, battle + 0x2a0, noise + 8, feed]
}

/// Words per console in a log line ([`words`]), and the feed count's.
const PER_CONSOLE: usize = 7;
const FEED_AT: usize = 6;

/// The ROM with the mods P1's side of the recording ran (both sides
/// run the same game here): the built-in ones, and those in Sango's mods
/// folder (`%APPDATA%/Sango/mods`).
fn with_mods(clean: Vec<u8>, rom_dir: &std::path::Path, replay: &tango_replay::Replay, side: u8, game: &'static tango_gamesupport::Game) -> Vec<u8> {
    let gi = replay.metadata.side(side).and_then(|s| s.game_info.as_ref()).unwrap();
    if gi.mods.is_empty() || std::env::args().any(|a| a == "--no-mods") {
        return clean;
    }
    let mut packages = tango_mods::builtin::all();
    let dir = std::path::PathBuf::from(std::env::var("APPDATA").unwrap()).join("Sango").join("mods");
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == "sangomod") {
            if let Ok((p, _)) = tango_mods::package::read(std::fs::File::open(entry.path()).unwrap()) {
                packages.push(p);
            }
        }
    }
    let stack: Vec<&tango_mods::Package> = gi
        .mods
        .iter()
        .map(|m| {
            packages
                .iter()
                .find(|p| p.manifest.name == m.name && p.manifest.version.to_string() == m.version)
                .unwrap_or_else(|| panic!("mod {} {} not found", m.name, m.version))
        })
        .collect();
    // A mod built from another cart (the JP sound) reads it from the
    // ROM folder next to the given one, by its header.
    let rom_dir = std::path::PathBuf::from(rom_dir);
    let other = |t: tango_mods::RomTarget| {
        std::fs::read_dir(&rom_dir).ok()?.flatten().find_map(|e| {
            let rom = std::fs::read(e.path()).ok()?;
            (e.path().extension()? == "nds" && rom.len() > 0x20 && rom[0xc..0x10] == t.code && rom[0x1e] == t.revision).then_some(rom)
        })
    };
    tango_mods::build(clean, tango_library::mods::target(game), &stack, &other).unwrap().rom
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let out = std::path::PathBuf::from(flag("--out").expect("--out DIR"));
    let every: u32 = flag("--every").map(|v| v.parse().unwrap()).unwrap_or(600);
    let hide: u32 = flag("--hide").map(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap()).unwrap_or(tango_match::spectator::EVERYTHING);
    let replay = Arc::new(tango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let total = replay.inputs.len() as u32;
    let ticks: u32 = flag("--ticks").map(|v| v.parse().unwrap()).unwrap_or(total).min(total);
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    for p in [0u8, 1] {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        println!("P{} plays {} variant {} (patch {:?}, mods {:?})", p + 1, gi.rom_family, gi.rom_variant, gi.patch, gi.mods.iter().map(|m| (&m.name, &m.version)).collect::<Vec<_>>());
    }
    // Each side's own mods (they can differ).
    let roms = [0u8, 1].map(|side| with_mods(std::fs::read(rom_path).unwrap(), std::path::Path::new(rom_path).parent().unwrap(), &replay, side, games[side as usize]));
    std::fs::create_dir_all(&out).unwrap();
    let logs = out.join("ram");
    let _ = std::fs::remove_dir_all(&logs);
    std::fs::create_dir_all(&logs).unwrap();
    let spec: Vec<String> = words(&roms[0][0xc..0x10]).iter().map(|w| format!("{w:x}")).collect();
    // The link's RAM log: one file per pair, in the order they're made.
    std::env::set_var("SANGO_DIAG_DIR", &logs);
    std::env::set_var("SANGO_DIAG_RAM", spec.join(","));

    let open = |hiding: Option<Arc<tango_match::spectator::Hiding>>| {
        let e = tango_session::replay::EngineReplay::new(games, roms.clone(), &replay).unwrap();
        let mut c = e.config;
        c.hiding = hiding;
        e.backend.open_replay(c).unwrap().playback().unwrap()
    };
    let shown = tango_match::spectator::EVERYTHING & !hide;
    let mut plain = open(None);
    let hiding = Arc::new(tango_match::spectator::Hiding::new([shown, shown]));
    // --noise-ranges: a hidden Noise number as its range, not question marks.
    if args.iter().any(|a| a == "--noise-ranges") {
        hiding.set_hidden_noise(tango_match::spectator::HiddenNoise::Ranges);
    }
    let mut hidden = open(Some(hiding));
    let started = std::time::Instant::now();
    let mut saved = 0;
    // With --lock-on, also a picture each 8 ticks while a Lock-On
    // marker's draw is being skipped (up to 40).
    let lock_on = args.iter().any(|a| a == "--lock-on");
    let mut lock_on_saved = 0;
    let mut markers_before = 0;
    let banner_check = args.iter().any(|a| a == "--banner");
    // --from N: pictures only from tick N on.
    let pictures_from: u32 = flag("--from").map(|v| v.parse().unwrap()).unwrap_or(0);
    let mut plated: Vec<(u32, usize)> = vec![];
    // The hidden banners' turns lit/unlit, per seat: a blink of 32 ticks
    // each way all through each Custom Screen, OK or not.
    let mut lit_was: [Option<bool>; 2] = [None, None];
    let mut turns: [Vec<(u32, bool)>; 2] = [vec![], vec![]];
    while plain.cursor() < ticks {
        plain.step_bare();
        hidden.step_bare();
        let [r, a, ..] = tango_gamesupport_sf3::spectator::hidden_counts();
        let marked = lock_on && r + a != markers_before && lock_on_saved < 40 && plain.cursor() % 8 == 0;
        markers_before = r + a;
        if marked {
            lock_on_saved += 1;
        }
        // --banner: a done player's "CUSTOMIZING" plate in a hidden
        // banner, any tick (it must never show).
        if banner_check {
            let b = hidden.frames();
            for seat in 0..2 {
                let f = &b.frames[seat];
                if f.len() != 512 * 192 * 4 {
                    continue;
                }
                let px = |x: usize, y: usize| [f[(y * 512 + x) * 4], f[(y * 512 + x) * 4 + 1], f[(y * 512 + x) * 4 + 2]];
                if px(130, 3) == [48, 56, 81] || px(130, 14) == [48, 56, 81] {
                    plated.push((plain.cursor(), seat + 1));
                }
                let white = (4..14).flat_map(|y| (81..176).map(move |x| (x, y))).filter(|&(x, y)| px(x, y).iter().all(|&c| c > 200)).count();
                let lit = white > 40 && white < 600;
                if lit_was[seat] != Some(lit) {
                    turns[seat].push((plain.cursor(), lit));
                    lit_was[seat] = Some(lit);
                }
            }
        }
        if (plain.cursor() % every == 0 && plain.cursor() >= pictures_from) || marked {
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
    if banner_check {
        println!("     banner: \"CUSTOMIZING\" plate in {} hidden frames {:?}", plated.len(), &plated[..plated.len().min(20)]);
        for seat in 0..2 {
            // Halves not 32 ticks long (a Custom Screen's first and last
            // are cut short by its opening and closing).
            let odd: Vec<(u32, u32)> = turns[seat].windows(2).map(|w| (w[0].0, w[1].0 - w[0].0)).filter(|&(_, n)| n != 32).collect();
            println!("     banner P{}: {} turns; halves not 32 ticks: {:?}", seat + 1, turns[seat].len(), odd);
        }
    }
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
    for (tick, la) in &a {
        if b.get(tick) != Some(la) {
            differing += 1;
        }
    }
    // Per console, what it had at each of its battle frames (its feed
    // count), as last seen (the record's word comes a tick before the
    // count moves on): a console's frames can fall a tick earlier
    // or later in one run (skipping a sound's work can spare a lag
    // frame, as with the Japanese sound data), which shifts the ticks
    // but must not change what each frame computes.
    let frames = |log: &std::collections::BTreeMap<u32, String>, c: usize| {
        let mut out = std::collections::BTreeMap::<String, Vec<String>>::new();
        for line in log.values() {
            let w: Vec<String> = line.split(' ').map(str::to_owned).collect();
            let mine = &w[2 + c * PER_CONSOLE..2 + (c + 1) * PER_CONSOLE];
            out.insert(mine[FEED_AT].clone(), mine.to_vec());
        }
        out
    };
    let mut bad = 0;
    let mut first = None;
    let mut counted = 0;
    for c in 0..2 {
        let (fa, fb) = (frames(&a, c), frames(&b, c));
        counted += fa.len();
        for (n, wa) in &fa {
            if fb.get(n) != Some(wa) {
                bad += 1;
                first.get_or_insert((c, n.clone(), wa.clone(), fb.get(n).cloned()));
            }
        }
    }
    let compared = a.len().min(b.len());
    if differing > 0 {
        println!("     {differing} of {compared} ticks differ tick by tick (a console's frames fell on other ticks)");
    }
    if bad == 0 && compared as u32 >= ticks {
        println!("ok   the battle computed the same with hiding on: {counted} battle frames over {compared} ticks, battle state, both link records (pad, flags, RNG2) and Noise on both consoles");
    } else {
        println!("FAIL {bad} battle frames differ; first (console, frame, plain, hidden): {first:?}");
        std::process::exit(1);
    }
}
