//! Wall-clock cost of rollbacks in a primed battle, on this machine:
//! one peer's `Match`, its opponent's inputs (a bot pressing buttons)
//! delivered `lag` ticks late, so every change of the opponent's keys
//! rolls back about `lag` ticks, as on a link with that much delay.
//!
//!     rollback_cost <rom.nds> <save0> <save1> [ticks 3000] [lag 0 3 5]
//!
//! Prints, per lag, the advance time by rollback depth and what the
//! simulation spent (pair steps, snapshots, restores), and the ticks
//! that went over one 60 Hz frame.

use tango_match::{keys, HostInput};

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
    let game = *tango_gamesupport_sf3::FAMILIES
        .iter()
        .flat_map(|f| f.games.iter())
        .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
        .expect("not a registered Star Force 3 cart");
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);

    // A primed pair, bare, under different render settings: what a step
    // costs, and how much of it is each console's frame and the radio
    // wait between them.
    {
        use tango_backend_melonds::GameSupport;
        use tango_match::Link as _;
        let pvp = &tango_gamesupport_sf3::pvp::US_RJ_DIRECT;
        let mut link = tango_backend_melonds::Link::new(&rom, [Some(&saves[0]), Some(&saves[1])], rtc).expect("pair");
        pvp.arm(&mut link, pvp.sim_version());
        let events = tango_match::telemetry::EventSink::new();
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
            let _ = tango_backend_melonds::pair_diag::take();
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
            let p = tango_backend_melonds::pair_diag::take();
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

    let start = |pipelined: bool| {
        std::env::set_var("SANGO_PIPELINE", if pipelined { "1" } else { "0" });
        game.pvp
            .start(tango_match::StartConfig {
                roms: [&rom, &rom],
                saves: [Some(&saves[0]), Some(&saves[1])],
                firmware_colors: [None; 2],
                rng_seed: *b"sango-sf3-test01",
                rtc,
                match_type: (0, 0),
                peer_rom: tango_match::PeerRom {
                    code: *game.rom_code,
                    revision: game.revision,
                },
                local_player: 0,
                present_delay: 0,
                audio: None,
                cancel: None,
            })
            .expect("match")
    };

    for &lag in &lags {
        std::env::set_var("SANGO_PIPELINE", "0");
        let t = std::time::Instant::now();
        let mut m = game
            .pvp
            .start(tango_match::StartConfig {
                roms: [&rom, &rom],
                saves: [Some(&saves[0]), Some(&saves[1])],
                firmware_colors: [None; 2],
                rng_seed: *b"sango-sf3-test01",
                rtc,
                match_type: (0, 0),
                peer_rom: tango_match::PeerRom {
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
        let _ = m.take_work();
        let redos0 = tango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed);

        let mut me = Bot { t: 7 };
        let mut them = Bot { t: 0 };
        let mut wire = std::collections::VecDeque::new();
        let mut by_depth: std::collections::BTreeMap<u32, Vec<f64>> = Default::default();
        let mut total = tango_match::Work::default();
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
            m.advance(input).unwrap();
            let _ = m.frame();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            let depth = m.last_rollback_depth();
            let w = m.take_work();
            if w.steps == 1 {
                rendered_step.push(w.step_us as f64 / 1000.0);
            }
            total.steps += w.steps;
            total.drawn_steps += w.drawn_steps;
            total.drawn_step_us += w.drawn_step_us;
            total.step_us += w.step_us;
            total.saves += w.saves;
            total.save_us += w.save_us;
            total.loads += w.loads;
            total.load_us += w.load_us;
            if ms > 16.7 {
                slow += 1;
            }
            let redos = tango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed);
            if redos != last_redos {
                redo_ticks += 1;
            }
            last_redos = redos;
            by_depth.entry(depth).or_default().push(ms);
        }
        let redos = tango_match::diag::SNAPSHOT_REDOS.load(std::sync::atomic::Ordering::Relaxed) - redos0;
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

    // The pipelined loop against the old one, fed the same inputs on the
    // same schedule: every frame the pipelined match shows as the
    // session's own must be the old loop's frame, on both seats.
    for &lag in &lags {
        let mut old = start(false);
        let mut new = start(std::env::var_os("CHECK_OLD_OLD").is_none());
        old.render_seats();
        new.render_seats();
        let mut me = Bot { t: 7 };
        let mut them = Bot { t: 0 };
        let mut wire = std::collections::VecDeque::new();
        let (mut compared, mut differ, mut first_diff) = (0, 0, None);
        let mut since_sync = 0u32;
        let check_ticks = ticks.min(1500);
        for i in 0..check_ticks {
            wire.push_back(HostInput {
                keys: them.next(),
                touch: None,
            });
            while wire.len() > lag {
                let input = wire.pop_front().unwrap();
                old.add_remote_input(input, 0);
                new.add_remote_input(input, 0);
            }
            let local = HostInput {
                keys: me.next(),
                touch: None,
            };
            let a = old.prepare(local);
            old.advance(a).unwrap();
            let b = new.prepare(local);
            new.advance(b).unwrap();
            let w = new.take_work();
            if w.syncs > 0 {
                since_sync = 0;
            } else {
                since_sync += 1;
            }
            if new.presenting_session() {
                compared += 1;
                let d: Vec<usize> = (0..2).filter(|&seat| old.seat_frame(seat) != new.seat_frame(seat)).collect();
                if !d.is_empty() {
                    differ += 1;
                    first_diff.get_or_insert(i);
                    if std::env::var_os("DIFF_LOG").is_some() {
                        let o = old.seat_frame(0).unwrap();
                        let n = new.seat_frame(0).unwrap();
                        let px = o.chunks(4).zip(n.chunks(4)).filter(|(a, b)| a != b).count();
                        let first = o.chunks(4).zip(n.chunks(4)).position(|(a, b)| a != b);
                        println!("  diff tick {i}: seats {d:?}, {since_sync} ticks after a sync (syncs this tick {}), seat0 pixels {px} first {first:?}", w.syncs);
                        if since_sync == 0 || i == first_diff.unwrap() {
                            let enc = |m: &mut tango_match::Match| {
                                m.with_link(|l| {
                                    let s = l.snapshot(None).unwrap();
                                    l.encode_snapshot(&s).unwrap()
                                })
                            };
                            let (a, b) = (enc(&mut old), enc(&mut new));
                            const MAGICS: [&[u8; 4]; 29] = [
                                b"NDSG", b"DMA0", b"DMA1", b"DMA2", b"DMA3", b"DMA4", b"DMA5", b"DMA6", b"DMA7", b"ARM9", b"CP15", b"ARM7", b"NDSC", b"NDCS",
                                b"GBAC", b"GPUG", b"GP2A", b"GP2B", b"GP3D", b"SPU.", b"MIC.", b"SPIG", b"SPPW", b"SPFW", b"SPTS", b"RTC.", b"WIFI", b"DSBK", b"MELN",
                            ];
                            let section = |buf: &[u8], at: usize| -> String {
                                let mut best = None;
                                for m in MAGICS {
                                    if let Some(pos) = buf[..at.min(buf.len())].windows(4).rposition(|w| w == m) {
                                        if best.as_ref().map_or(true, |(p, _): &(usize, String)| pos > *p) {
                                            best = Some((pos, String::from_utf8_lossy(m).to_string()));
                                        }
                                    }
                                }
                                best.map_or("?".into(), |(p, m)| format!("{m}+{:#x}", at - p))
                            };
                            println!("    state sizes {} / {}", a.len(), b.len());
                            let mut runs = Vec::new();
                            let mut k = 0;
                            while k < a.len().min(b.len()) {
                                if a[k] != b[k] {
                                    let s0 = k;
                                    while k < a.len().min(b.len()) && (a[k] != b[k] || (k + 16 < a.len() && a[k..k + 16] != b[k..k + 16])) {
                                        k += 1;
                                    }
                                    runs.push((s0, k));
                                } else {
                                    k += 1;
                                }
                            }
                            for (s0, e) in runs.iter().take(12) {
                                println!("    differ {s0:#x}..{e:#x} ({} bytes) in {}", e - s0, section(&a, *s0));
                            }
                            println!("    {} differing runs", runs.len());
                        }
                    }
                }
            }
        }
        println!(
            "pipelined check lag {lag}: {check_ticks} ticks, {compared} shown as the session's, {differ} differ from the old loop (first at {first_diff:?})"
        );
    }

    // And its cost, drawing the local seat only.
    for &lag in &lags {
        let mut m = start(true);
        let _ = m.take_work();
        let mut me = Bot { t: 7 };
        let mut them = Bot { t: 0 };
        let mut wire = std::collections::VecDeque::new();
        let mut v = Vec::new();
        let mut rolled = Vec::new();
        let mut total = tango_match::Work::default();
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
            m.advance(input).unwrap();
            let _ = m.frame();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            v.push(ms);
            if m.last_rollback_depth() > 0 {
                rolled.push(ms);
            }
            let w = m.take_work();
            total.steps += w.steps;
            total.drawn_steps += w.drawn_steps;
            total.drawn_step_us += w.drawn_step_us;
            total.syncs += w.syncs;
            total.sync_us += w.sync_us;
            total.ahead_ticks += w.ahead_ticks;
            total.waits += w.waits;
            total.wait_us += w.wait_us;
            // Real time: the old loop is paced at 60 Hz by the host, so
            // the simulation thread gets the rest of each frame.
            let left = 1000.0 / 60.0 - ms;
            if left > 0.0 {
                std::thread::sleep(std::time::Duration::from_secs_f64(left / 1000.0));
            }
        }
        let slow = v.iter().filter(|&&ms| ms > 16.7).count();
        println!(
            "pipelined lag {lag}: {ticks} ticks, {slow} over 16.7 ms; tick median {:.2} p95 {:.2} max {:.2}; rollback ticks {} median {:.2} max {:.2}",
            pct(&mut v.clone(), 0.5),
            pct(&mut v.clone(), 0.95),
            pct(&mut v, 1.0),
            rolled.len(),
            pct(&mut rolled.clone(), 0.5),
            pct(&mut rolled, 1.0),
        );
        println!(
            "  presenter steps {} avg {:.2} ms; syncs {} avg {:.2} ms; ticks on its own prediction {}; waits {} ({:.1} ms total); session steps {}",
            total.drawn_steps,
            total.drawn_step_us as f64 / 1000.0 / total.drawn_steps.max(1) as f64,
            total.syncs,
            total.sync_us as f64 / 1000.0 / total.syncs.max(1) as f64,
            total.ahead_ticks,
            total.waits,
            total.wait_us as f64 / 1000.0,
            total.steps,
        );
    }
}
