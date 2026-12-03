//! Wall-clock cost of one tick, single player vs a PvP match, on this
//! machine: the time between a host reading the local input and the
//! frame being ready to present.
//!
//!     tick_cost <rom.nds> <save0> <save1> [ticks 600]
//!
//! Measured, each over `ticks` ticks (frame read-out included, as a
//! host does it):
//! - single player: `Solo::tick` + `frame`, from power-on;
//! - a pair, unprimed: `Link::tick` + the local console's frame, from
//!   power-on (the same boot workload, two consoles);
//! - a primed match in battle: `Match::prepare` + `advance` + `frame`,
//!   the remote input fed before each tick so nothing rolls back.

use tango_match::{HostInput, Link as _};

fn stats(name: &str, mut ms: Vec<f64>) {
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = ms.iter().sum::<f64>() / ms.len() as f64;
    let pct = |p: f64| ms[((ms.len() - 1) as f64 * p) as usize];
    println!(
        "{name:38} avg {avg:6.2} ms   median {:6.2}   p95 {:6.2}   max {:6.2}",
        pct(0.5),
        pct(0.95),
        pct(1.0)
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [
        std::fs::read(&args[1]).expect("save0"),
        std::fs::read(&args[2]).expect("save1"),
    ];
    let ticks: usize = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(600);
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let game = &tango_gamesupport_sf3::SF3_RJ_US;

    // Single player, from power-on.
    let solo = game
        .pvp
        .start_solo(tango_match::SoloConfig {
            rom: &rom,
            save: Some(&saves[0]),
            firmware_color: None,
            rtc: Some(rtc),
            audio: None,
        })
        .expect("solo");
    let mut ms = Vec::new();
    for _ in 0..ticks {
        let t = std::time::Instant::now();
        solo.tick(HostInput::default()).unwrap();
        let _ = solo.frame();
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    stats("single player (boot)", ms);

    // A pair from power-on: the same workload, twice, linked.
    let mut link = tango_backend_melonds::Link::new(&rom, [Some(&saves[0]), Some(&saves[1])], rtc).expect("pair");
    link.console(1).set_render(false);
    let mut ms = Vec::new();
    for _ in 0..ticks {
        let t = std::time::Instant::now();
        link.tick([HostInput::default(); 2]);
        let _ = link.side(0).frame();
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    stats("pair, unprimed (boot)", ms);

    // A primed pair in battle, bare: the link alone, then with a
    // capture per tick (what the rollback engine adds).
    {
        use tango_backend_melonds::GameSupport;
        let pvp = &tango_gamesupport_sf3::pvp::US_RJ_DIRECT;
        let mut link = tango_backend_melonds::Link::new(&rom, [Some(&saves[0]), Some(&saves[1])], rtc).expect("pair");
        pvp.arm(&mut link, pvp.sim_version());
        let events = tango_match::telemetry::EventSink::new();
        pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, pvp.sim_version())
            .expect("walk");
        link.console(1).set_render(false);
        let mut bare = Vec::new();
        let mut snap_ms = Vec::new();
        let mut recycled = None;
        for i in 0..ticks {
            let t = std::time::Instant::now();
            link.tick([HostInput::default(); 2]);
            let _ = link.side(0).frame();
            bare.push(t.elapsed().as_secs_f64() * 1000.0);
            if i % 2 == 0 {
                let t = std::time::Instant::now();
                recycled = Some(link.snapshot(recycled.take()).unwrap());
                snap_ms.push(t.elapsed().as_secs_f64() * 1000.0);
            }
        }
        stats("pair in battle, bare tick", bare);
        stats("pair in battle, one capture", snap_ms);
    }

    // A primed match in battle, as a host drives it.
    for direct in [false, true] {
        tango_gamesupport_sf3::pvp::set_direct_input(direct);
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
        let mut ms = Vec::new();
        for _ in 0..ticks {
            let t = std::time::Instant::now();
            let input = m.prepare(HostInput::default());
            m.add_remote_input(HostInput::default(), 0);
            m.advance(input).unwrap();
            let _ = m.frame();
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        stats(
            if direct {
                "match in battle (direct feed)"
            } else {
                "match in battle (DataSharing feed)"
            },
            ms,
        );
    }
}
