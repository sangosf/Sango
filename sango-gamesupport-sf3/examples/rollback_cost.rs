//! Wall-clock cost of rollbacks in a primed battle, on this machine:
//! one peer's `Match`, its opponent's inputs (a bot pressing buttons)
//! delivered `lag` ticks late, so every change of the opponent's keys
//! rolls back about `lag` ticks, as on a link with that much delay.
//!
//!     rollback_cost <rom.nds> <save0> <save1> [ticks 3000] [lag 0 3 5]
//!
//! Prints, per lag, the advance time by rollback depth and what the
//! simulation spent (pair steps, snapshots, restores), and the ticks
//! that went over one 60 Hz frame; and, against the first lag's run
//! (give lag 0 first), the ticks whose presented picture differs.

use sango_match::{keys, HostInput};

/// The opponent: taps a key now and then, as a player does.
struct Bot {
    t: u32,
}

impl Bot {
    fn next(&mut self) -> u32 {
        self.t += 1;
        // A press every ~20 ticks, held 4: L for the Custom Screen,
        // A to confirm and use cards, B to shoot, a step now and then.
        let cycle = [keys::L, 0, keys::A, keys::A, keys::RIGHT, keys::UP, keys::A, keys::B, keys::B, keys::LEFT, keys::A, keys::B];
        let slot = self.t / 20;
        if self.t % 20 < 4 {
            cycle[slot as usize % cycle.len()]
        } else {
            0
        }
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p) as usize]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // SF3_SIM15=1: sim 15 (the Settings > Netplay toggle) instead of 14.
    sango_gamesupport_sf3::pvp::set_long_slices(std::env::var_os("SF3_SIM15").is_some());
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [
        std::fs::read(&args[1]).expect("save0"),
        std::fs::read(&args[2]).expect("save1"),
    ];
    let ticks: u32 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(3000);
    let lags: Vec<usize> = if args.len() > 4 {
        args[4..].iter().map(|s| s.parse().unwrap()).collect()
    } else {
        vec![0, 3, 5]
    };
    let game = *sango_gamesupport_sf3::FAMILIES
        .iter()
        .flat_map(|f| f.games.iter())
        .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
        .expect("not a registered Star Force 3 cart");
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);

    // A primed pair, bare, under different render settings: what a step
    // costs, and how much of it is each console's frame and the radio
    // wait between them.
    {
        use sango_backend_melonds::GameSupport;
        use sango_match::Link as _;
        let pvp = &sango_gamesupport_sf3::pvp::US_RJ_DIRECT;
        let mut link = sango_backend_melonds::Link::new(&rom, [Some(&saves[0]), Some(&saves[1])], rtc).expect("pair");
        pvp.arm(&mut link, pvp.sim_version());
        let events = sango_match::telemetry::EventSink::new();
        pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, pvp.sim_version())
            .expect("walk");
        let mut bots = [Bot { t: 7 }, Bot { t: 0 }];
        for (name, render) in [
            ("both consoles draw", [true, true]),
            ("local console draws (live tick)", [true, false]),
            ("neither draws (re-run tick)", [false, false]),
            ("local console draws (again)", [true, false]),
        ] {
            link.console(0).set_render(render[0]);
            link.console(1).set_render(render[1]);
            let _ = sango_backend_melonds::pair_diag::take();
            let mut v = Vec::new();
            for _ in 0..ticks {
                let inputs = [0, 1].map(|p| HostInput {
                    keys: bots[p].next(),
                    touch: None,
                });
                let t = std::time::Instant::now();
                link.tick(inputs);
                v.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            let p = sango_backend_melonds::pair_diag::take();
            let n = p.ticks.max(1) as f64;
            let ms = |ns: u64| ns as f64 / 1e6 / n;
            println!(
                "{name:34} tick median {:5.2} ms p95 {:5.2} | pair tick {:5.2}: console 0 frame {:5.2} (radio wait {:5.2}, {:.1}/tick), console 1 frame {:5.2} (radio wait {:5.2}, {:.1}/tick)",
                pct(&mut v.clone(), 0.5),
                pct(&mut v, 0.95),
                ms(p.tick_ns),
                ms(p.run_frame_ns[0]),
                ms(p.air_wait_ns[0]),
                p.air_waits[0] as f64 / n,
                ms(p.run_frame_ns[1]),
                ms(p.air_wait_ns[1]),
                p.air_waits[1] as f64 / n,
            );
        }
    }

    // The picture presented after every tick, as a hash, from the first
    // lag given: give 0 first and every other lag's pictures are checked
    // against a run with no rollbacks, tick by tick. A rollback must not
    // change what is shown; a speculation shown before its input arrived
    // (a tick with no rollback, past lag 3 here) may.
    let mut reference: Option<Vec<u64>> = None;
    for lag in lags {
        let mut pictures: Vec<u64> = Vec::new();
        let mut rolled: Vec<bool> = Vec::new();
        let mut held: Vec<bool> = Vec::new();
        let t = std::time::Instant::now();
        let mut m = game
            .pvp
            .start(sango_match::StartConfig {
                roms: [&rom, &rom],
                saves: [Some(&saves[0]), Some(&saves[1])],
                firmware_colors: [None; 2],
                rng_seed: *b"sango-sf3-test01",
                rtc,
                match_type: (0, 0),
                peer_rom: sango_match::PeerRom {
                    code: *game.rom_code,
                    revision: game.revision,
                },
                local_player: 0,
                present_delay: 0,
                audio: None,
                cancel: None,
            })
            .expect("match");
        println!("lag {lag}: primed in {:.1?}", t.elapsed());
        // As a live match does: the remote seat makes no sound for the
        // host (RC_REMOTE_AUDIO=1 keeps it, for comparisons).
        if std::env::var_os("RC_REMOTE_AUDIO").is_none() {
            m.with_link(|link| link.side(1).set_host_audio(false));
        }
        // RC_HOLD=<ticks>: hold back frames past that peer input delay
        // (Match::set_hold_guessed); a held tick's picture is checked
        // against the reference's tick before it.
        if let Some(d) = std::env::var("RC_HOLD").ok().and_then(|d| d.parse().ok()) {
            m.set_hold_guessed(Some(d));
        }
        // RC_GL=classic|compute[:scale]: the local console drawn by an
        // OpenGL display renderer (presentation only), as the app does.
        if let Ok(gl) = std::env::var("RC_GL") {
            let (kind, scale) = gl.split_once(':').unwrap_or((gl.as_str(), "1"));
            let ok = m.set_display_renderer(sango_match::DisplayRenderer {
                kind: if kind == "compute" {
                    sango_match::DisplayRendererKind::OpenGlCompute
                } else {
                    sango_match::DisplayRendererKind::OpenGl
                },
                scale: scale.parse().unwrap_or(1),
                hires_coordinates: true,
                better_polygons: false,
                output_scale: 0,
            });
            println!("lag {lag}: display renderer {gl}: {ok}");
        }
        let gl_on = std::env::var_os("RC_GL").is_some();
        let _ = m.take_work();
        let redos0 = sango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed);

        let mut me = Bot { t: 7 };
        let mut them = Bot { t: 0 };
        let mut wire = std::collections::VecDeque::new();
        let mut by_depth: std::collections::BTreeMap<u32, Vec<f64>> = Default::default();
        let mut total = sango_match::Work::default();
        let mut rendered_step = Vec::new();
        let mut slow = 0;
        let mut redo_ticks = 0;
        let mut last_redos = redos0;
        for _ in 0..ticks {
            wire.push_back(HostInput {
                keys: them.next(),
                touch: None,
            });
            while wire.len() > lag {
                m.add_remote_input(wire.pop_front().unwrap(), 0);
            }
            let start = std::time::Instant::now();
            let input = m.prepare(HostInput {
                keys: me.next(),
                touch: None,
            });
            let held_before = m.held_ticks();
            m.advance(input).unwrap();
            held.push(m.held_ticks() != held_before);
            // With a display renderer the picture is its output.
            let picture = if gl_on { m.frame_scaled().map(|(_, f)| f) } else { m.frame() };
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            let depth = m.last_rollback_depth();
            pictures.push({
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                picture.hash(&mut h);
                h.finish()
            });
            rolled.push(depth > 0);
            let w = m.take_work();
            if w.steps == 1 {
                rendered_step.push(w.step_us as f64 / 1000.0);
            }
            total.steps += w.steps;
            total.drawn_steps += w.drawn_steps;
            total.drawn_step_us += w.drawn_step_us;
            total.prep_steps += w.prep_steps;
            total.prep_step_us += w.prep_step_us;
            total.step_us += w.step_us;
            total.saves += w.saves;
            total.save_us += w.save_us;
            total.loads += w.loads;
            total.load_us += w.load_us;
            if ms > 16.7 {
                slow += 1;
            }
            let redos = sango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed);
            if redos != last_redos {
                redo_ticks += 1;
            }
            last_redos = redos;
            by_depth.entry(depth).or_default().push(ms);
        }
        // RC_PICTURES=prefix: each lag's per-tick picture hashes, one per
        // line, in <prefix><lag>.txt, to line runs up against each other.
        if let Ok(prefix) = std::env::var("RC_PICTURES") {
            let text: String = pictures.iter().map(|h| format!("{h:016x}
")).collect();
            std::fs::write(format!("{prefix}{lag}.txt"), text).expect("RC_PICTURES");
        }
        match &reference {
            None => reference = Some(pictures),
            Some(want) => {
                let differ: Vec<usize> = (0..want.len().min(pictures.len()))
                    .filter(|&i| want[if held[i] { i.saturating_sub(1) } else { i }] != pictures[i])
                    .collect();
                let n_held = held.iter().filter(|&&h| h).count();
                if n_held > 0 {
                    println!("lag {lag}: {n_held} ticks held their frame back");
                }
                let on_rollback = differ.iter().filter(|&&i| rolled[i]).count();
                println!(
                    "lag {lag}: picture differs from the first run's on {} of {} ticks, {on_rollback} of them rollback ticks ({} in all); first {:?}",
                    differ.len(),
                    pictures.len(),
                    rolled.iter().filter(|&&r| r).count(),
                    &differ[..differ.len().min(8)]
                );
            }
        }
        let redos = sango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed) - redos0;
        println!(
            "lag {lag}: {ticks} ticks, {slow} over 16.7 ms; steps {} avg {:.2} ms (single-step ticks: median {:.2} p95 {:.2}); saves {} avg {:.2} ms; loads {} avg {:.2} ms; snapshot redos {redos} on {redo_ticks} ticks",
            total.steps,
            total.step_us as f64 / 1000.0 / total.steps.max(1) as f64,
            pct(&mut rendered_step.clone(), 0.5),
            pct(&mut rendered_step, 0.95),
            total.saves,
            total.save_us as f64 / 1000.0 / total.saves.max(1) as f64,
            total.loads,
            total.load_us as f64 / 1000.0 / total.loads.max(1) as f64,
        );
        let undrawn = total.steps - total.drawn_steps;
        println!(
            "  drawn steps {} avg {:.2} ms; undrawn (re-run) steps {} avg {:.2} ms",
            total.drawn_steps,
            total.drawn_step_us as f64 / 1000.0 / total.drawn_steps.max(1) as f64,
            undrawn,
            (total.step_us - total.drawn_step_us) as f64 / 1000.0 / undrawn.max(1) as f64
        );
        let shown = total.drawn_steps - total.prep_steps;
        println!(
            "  of the drawn: render prep steps {} avg {:.2} ms; presented-tick steps {} avg {:.2} ms",
            total.prep_steps,
            total.prep_step_us as f64 / 1000.0 / total.prep_steps.max(1) as f64,
            shown,
            (total.drawn_step_us - total.prep_step_us) as f64 / 1000.0 / shown.max(1) as f64
        );
        for (depth, mut v) in by_depth {
            let n = v.len();
            println!(
                "  depth {depth:2}: {n:5} ticks, advance median {:6.2} ms  p95 {:6.2}  max {:6.2}",
                pct(&mut v, 0.5),
                pct(&mut v, 0.95),
                pct(&mut v, 1.0)
            );
        }
    }
}
