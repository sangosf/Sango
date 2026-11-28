//! A viewer joining a live match while one player waits after OK on the
//! Custom Screen, checked on a recorded match: finds each Custom Screen
//! where one console shows the "CUSTOMIZING" plate (that player done)
//! and the other doesn't yet, then for each, jumps a fresh viewer that
//! hides everything to a snapshot taken there (as a late joiner does)
//! and checks every frame after: the done player's banner never shows
//! the plate, and never blinks in step with the other's. Saves the
//! first frames after each jump (plain | hidden) into `--out`.
//!
//! Usage: late_join_check <replay.sangoreplay>:<rom> --out DIR [--into N] [--frames N] [--max N] [--ticks N] [--watch]
//!
//! `--into`: ticks into the wait to jump at (default 20); `--frames`:
//! ticks checked after it (default 240); `--max`: waits tried (default
//! all).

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

/// The plate behind "CUSTOMIZING": its colour on its top and bottom rows,
/// over and under the words.
const PLATE: [u8; 3] = [48, 56, 81];
const PLATE_AT: [(usize, usize); 2] = [(130, 3), (130, 14)];
const BANNER: (usize, usize, usize, usize) = (81, 3, 95, 12);

fn px(f: &[u8], x: usize, y: usize) -> [u8; 3] {
    let a = (y * 512 + x) * 4;
    [f[a], f[a + 1], f[a + 2]]
}

fn plate(f: &[u8]) -> bool {
    PLATE_AT.iter().all(|&(x, y)| px(f, x, y) == PLATE)
}

/// White pixels in the banner (the words lit).
fn white(f: &[u8]) -> usize {
    let (bx, by, bw, bh) = BANNER;
    (by..by + bh).flat_map(|y| (bx..bx + bw).map(move |x| (x, y))).filter(|&(x, y)| px(f, x, y).iter().all(|&c| c > 200)).count()
}

/// Pixels of the two consoles' banners that differ where neither has
/// words (a white pixel, or the shadow right, below or right-below of
/// one): the sky behind should be the same.
fn sky_differs(a: &[u8], b: &[u8]) -> usize {
    let (bx, by, bw, bh) = BANNER;
    let w = |f: &[u8], x: usize, y: usize| px(f, x, y).iter().all(|&c| c > 200);
    let words = |f: &[u8], x: usize, y: usize| w(f, x, y) || w(f, x - 1, y) || w(f, x, y - 1) || w(f, x - 1, y - 1);
    (by..by + bh)
        .flat_map(|y| (bx..bx + bw).map(move |x| (x, y)))
        .filter(|&(x, y)| !words(a, x, y) && !words(b, x, y) && px(a, x, y) != px(b, x, y))
        .count()
}

/// Ticks right after a join both banners stay unlit (the filter's own).
const HIDE: u32 = 64;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let out = std::path::PathBuf::from(flag("--out").expect("--out DIR"));
    let into: u32 = flag("--into").map(|v| v.parse().unwrap()).unwrap_or(20);
    let frames: u32 = flag("--frames").map(|v| v.parse().unwrap()).unwrap_or(240);
    let max: usize = flag("--max").map(|v| v.parse().unwrap()).unwrap_or(usize::MAX);
    std::fs::create_dir_all(&out).unwrap();
    let replay = Arc::new(tango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    let open = |hiding: Option<Arc<tango_match::spectator::Hiding>>| {
        let e = tango_session::replay::EngineReplay::new(games, [rom.clone(), rom.clone()], &replay).unwrap();
        let mut c = e.config;
        c.hiding = hiding;
        e.backend.open_replay(c).unwrap().playback().unwrap()
    };
    // --ticks: only the match's start (a long match's first minutes).
    let total = (replay.inputs.len() as u32).min(flag("--ticks").map_or(u32::MAX, |v| v.parse().unwrap()));

    // Pass 1: the waits (one console's plate on, the other's off), as
    // (tick the plate came, done seat).
    let mut plain = open(None);
    let mut waits = vec![];
    // The plate blinks (32 ticks on, 32 off): a wait goes on while it
    // came back within GAP ticks.
    const GAP: u32 = 80;
    let mut last: [Option<u32>; 2] = [None, None];
    while plain.cursor() < total {
        plain.step_bare();
        let t = plain.cursor();
        let f = plain.frames();
        let now = [0, 1].map(|s| f.frames[s].len() == 512 * 192 * 4 && plate(&f.frames[s]));
        for s in 0..2 {
            if now[s] {
                let other_waiting = last[1 - s].is_some_and(|u| t - u < GAP);
                if !last[s].is_some_and(|u| t - u < GAP) && !other_waiting {
                    waits.push((t, s));
                }
                last[s] = Some(t);
            }
        }
    }
    drop(plain);
    println!("{} waits found: {:?}", waits.len(), waits);

    // --watch: a viewer there from the start instead (no jump): through
    // every wait, the done player's banner never shows the plate or goes
    // white, and blinks on, 32 ticks lit and 32 unlit, across the OK.
    if args.iter().any(|a| a == "--watch") {
        let hiding = Arc::new(tango_match::spectator::Hiding::new([0, 0]));
        let mut plain = open(None);
        let mut hidden = open(Some(hiding));
        let mut bad = 0;
        let mut odd_halves = vec![];
        let mut checked = 0;
        // Per seat: (lit, since) of the hidden banner, while its Custom
        // Screen is open (the plain banner lit or plated lately).
        let mut half: [Option<(bool, u32)>; 2] = [None, None];
        let mut last_seen: [Option<u32>; 2] = [None, None];
        while plain.cursor() < total {
            plain.step_bare();
            hidden.step_bare();
            let t = plain.cursor();
            let (fa, fb) = (plain.frames(), hidden.frames());
            for s in 0..2 {
                if fa.frames[s].len() != 512 * 192 * 4 || fb.frames[s].len() != fa.frames[s].len() {
                    continue;
                }
                // A white screen (the boot, a flash) is no banner.
                let (_, _, bw, bh) = BANNER;
                if white(&fa.frames[s]) * 2 >= bw * bh {
                    continue;
                }
                let plain_banner = plate(&fa.frames[s]) || white(&fa.frames[s]) > 40;
                if plain_banner {
                    last_seen[s] = Some(t);
                }
                let open_now = last_seen[s].is_some_and(|u| t - u < GAP);
                if !open_now {
                    half[s] = None;
                    continue;
                }
                checked += 1;
                if plate(&fb.frames[s]) || white(&fb.frames[s]) * 2 >= bw * bh {
                    bad += 1;
                    if bad <= 12 || bad % 50 == 0 {
                        println!("  t{t} P{}: plate {} white {}", s + 1, plate(&fb.frames[s]), white(&fb.frames[s]));
                        let mut img = image::RgbaImage::new(1024 + 8, 192);
                        for y in 0..192u32 {
                            for x in 0..512u32 {
                                let a = ((y * 512 + x) * 4) as usize;
                                img.put_pixel(x, y, image::Rgba(fa.frames[s][a..a + 4].try_into().unwrap()));
                                img.put_pixel(x + 520, y, image::Rgba(fb.frames[s][a..a + 4].try_into().unwrap()));
                            }
                        }
                        img.save(out.join(format!("bad_t{t:05}_p{}.png", s + 1))).unwrap();
                    }
                }
                let lit = white(&fb.frames[s]) > 40;
                match half[s] {
                    Some((was, since)) if was != lit => {
                        // A whole half (the first one seen may be cut).
                        if t - since != 32 && last_seen[s].is_some_and(|_| since > 0) {
                            odd_halves.push((s, since, t - since));
                        }
                        half[s] = Some((lit, t));
                    }
                    None => half[s] = Some((lit, 0)),
                    _ => {}
                }
            }
        }
        // The first half of each Custom Screen is cut short (the
        // viewer's own step starts anywhere in it): list them, not fail.
        println!("watch: {checked} banner frames in Custom Screens, plate or white {bad}, halves not 32 ticks: {odd_halves:?}");
        if bad > 0 {
            println!("FAIL");
            std::process::exit(1);
        }
        return;
    }
    let mut failed = 0;
    for (n, &(at, done)) in waits.iter().take(max).enumerate() {
        let jump = at + into;
        // The snapshot a late joiner gets, taken by a plain pair there.
        let mut plain = open(None);
        while plain.cursor() < jump {
            plain.step_bare();
        }
        let state = plain.export_state().unwrap().expect("a snapshot");
        let hiding = Arc::new(tango_match::spectator::Hiding::new([0, 0]));
        let mut hidden = open(Some(hiding));
        assert!(hidden.import_state(&state, jump).unwrap(), "snapshot didn't load");
        // The frame shown before the next tick: both Custom Screens
        // (touch screens) blank already.
        let first = hidden.frames();
        let open_first = (0..2)
            .filter(|&s| {
                let f = &first.frames[s];
                f.len() == 512 * 192 * 4 && (0..192).any(|y| (256..512).any(|x| px(f, x, y) != [0, 0, 0]))
            })
            .count();
        let mut plates = 0;
        let mut plain_plates = 0;
        let mut whites = 0;
        let mut turns: [Vec<(u32, bool)>; 2] = [vec![], vec![]];
        let mut lit_was: [Option<bool>; 2] = [None, None];
        let mut checked = 0;
        let mut lit_in_hide = 0;
        let mut sky_frames = 0;
        let mut last_plate = jump;
        for k in 0..frames {
            if plain.cursor() >= total {
                break;
            }
            plain.step_bare();
            hidden.step_bare();
            let (fa, fb) = (plain.frames(), hidden.frames());
            if fb.frames[done].len() != 512 * 192 * 4 {
                continue;
            }
            // Still the wait (the plate on the plain picture lately)?
            if plate(&fa.frames[done]) {
                last_plate = hidden.cursor();
            }
            if hidden.cursor() - last_plate >= GAP {
                break;
            }
            checked += 1;
            plain_plates += plate(&fa.frames[done]) as u32;
            if plate(&fb.frames[done]) {
                plates += 1;
            }
            let (_, _, bw, bh) = BANNER;
            if white(&fb.frames[done]) * 2 >= bw * bh {
                whites += 1;
            }
            // Both the same then: unlit, or lit both while the unlit look
            // isn't known yet.
            if k < HIDE - 1 && (white(&fb.frames[0]) > 40) != (white(&fb.frames[1]) > 40) {
                lit_in_hide += 1;
            }
            if sky_differs(&fb.frames[done], &fb.frames[1 - done]) > 0 {
                sky_frames += 1;
            }
            for s in 0..2 {
                let lit = white(&fb.frames[s]) > 40;
                if lit_was[s].is_some_and(|w| w != lit) {
                    turns[s].push((hidden.cursor(), lit));
                }
                lit_was[s] = Some(lit);
            }
            // The other console's banner too, while it is covered.
            if k < HIDE && k % 8 == 0 {
                let mut img = image::RgbaImage::new(2 * 100 + 8, 16);
                for (i, f) in [&fa.frames[1 - done], &fb.frames[1 - done]].into_iter().enumerate() {
                    for y in 0..16u32 {
                        for x in 0..100u32 {
                            let a = ((y * 512 + 78 + x) * 4) as usize;
                            img.put_pixel(x + i as u32 * 108, y, image::Rgba(f[a..a + 4].try_into().unwrap()));
                        }
                    }
                }
                img.save(out.join(format!("w{n:02}_t{:05}_other_banner.png", hidden.cursor()))).unwrap();
            }
            if k < 3 || k % 40 == 0 {
                let mut img = image::RgbaImage::new(1024 + 8, 192);
                for y in 0..192u32 {
                    for x in 0..512u32 {
                        let a = ((y * 512 + x) * 4) as usize;
                        img.put_pixel(x, y, image::Rgba(fa.frames[done][a..a + 4].try_into().unwrap()));
                        img.put_pixel(x + 520, y, image::Rgba(fb.frames[done][a..a + 4].try_into().unwrap()));
                    }
                }
                img.save(out.join(format!("w{n:02}_t{:05}_p{}.png", hidden.cursor(), done + 1))).unwrap();
            }
        }
        // The done banner's turns against the other's: how far apart.
        // (After the first second: the two may turn together in it, as
        // they often do anyway.)
        let gaps: Vec<i64> = turns[done]
            .iter()
            .filter(|&&(t, _)| t >= jump + HIDE)
            .filter_map(|&(t, lit)| {
                turns[1 - done].iter().filter(|&&(_, l)| l == lit).map(|&(u, _)| t as i64 - u as i64).min_by_key(|d| d.abs())
            })
            .collect();
        let in_step = gaps.iter().filter(|&&d| d == 0).count();
        let ok = open_first == 0 && lit_in_hide == 0 && sky_frames == 0 && plates == 0 && whites == 0 && in_step == 0 && gaps.len() >= 2;
        if !ok {
            failed += 1;
        }
        println!(
            "{} wait {n} at {at} P{} done, joined at {jump}: Custom Screens shown on the first frame {open_first}, banners unlike in the first second {lit_in_hide}, sky unlike the other's {sky_frames}, {checked} frames, plate shown {plates}/{plain_plates}, white {whites}, blink turns {} (gaps {:?})",
            if ok { "ok  " } else { "FAIL" },
            done + 1,
            turns[done].len(),
            gaps
        );
    }
    if failed > 0 {
        println!("FAIL {failed} waits");
        std::process::exit(1);
    }
    println!("ok   every wait");
}
