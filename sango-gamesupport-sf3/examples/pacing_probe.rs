//! How SF3 paces a battle frame, measured: a pair walked into a Wave
//! Battle on the game's own DataSharing feed, the Custom Screen closed,
//! then per tick and per console how often each branch of the outer loop
//! and the scene runner ran, with the pacing counters at the tick's end.
//!
//!     pacing_probe <rom> <save0> <save1> [ticks 600]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use sango_backend_melonds::{GameSupport, Link, Nds};
use sango_match::{keys, HostInput, Link as _};

const BATTLE: u32 = 0x0218_97ac;
const SCENE: u32 = 0x020f_8ca0;

/// The branches counted, by trap address.
const SITES: [(u32, &str); 8] = [
    (0x0201_3a54, "pace-due"),
    (0x0201_3a58, "pace-wait"),
    (0x0200_0cda, "gate-pass"),
    (0x0200_0cde, "gate-fail"),
    (0x0201_3798, "main"),
    (0x0201_381a, "run-skip"),
    (0x0201_3820, "run-call"),
    (0x0212_c8b0, "battle-step"),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [std::fs::read(&args[1]).expect("save0"), std::fs::read(&args[2]).expect("save1")];
    let ticks: u32 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(600);

    let pvp = &sango_gamesupport_sf3::pvp::US_RJ_DATASHARING;
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let mut link = Link::new(&rom, [Some(&saves[0]), Some(&saves[1])], rtc).expect("boot");
    pvp.arm(&mut link, pvp.sim_version());
    let events = sango_match::telemetry::EventSink::new();
    pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, pvp.sim_version()).expect("walk");

    let counts: [[Arc<AtomicU32>; 8]; 2] = Default::default();
    for c in 0..2 {
        let traps: Vec<(u32, Box<dyn FnMut(&mut Nds)>)> = SITES
            .iter()
            .enumerate()
            .map(|(i, &(site, _))| {
                let n = counts[c][i].clone();
                let f: Box<dyn FnMut(&mut Nds)> = Box::new(move |_nds: &mut Nds| {
                    n.fetch_add(1, Ordering::Relaxed);
                });
                (site, f)
            })
            .collect();
        link.console(c).set_traps(traps);
    }

    let mut confirm: [Vec<u32>; 2] = Default::default();
    println!("tick | per console: {} | scene+8 count, +a skip, +11 interval, +12 vblanks | own", SITES.map(|s| s.1).join(" "));
    for t in 0..ticks {
        let mut k = [0u32; 2];
        for c in 0..2 {
            if let Some(x) = confirm[c].pop() {
                k[c] = x;
            } else if link.console(c).read8(BATTLE + 7) == 2 {
                let mut q = Vec::new();
                for key in [keys::A, keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::UP, keys::A] {
                    q.extend([key; 4]);
                    q.extend([0; 6]);
                }
                q.reverse();
                confirm[c] = q;
            }
        }
        link.tick(k.map(|keys| HostInput { keys, touch: None }));
        let mut line = format!("{t:5}");
        for c in 0..2 {
            let n: Vec<String> = counts[c].iter().map(|x| x.swap(0, Ordering::Relaxed).to_string()).collect();
            let nds = link.console(c);
            line += &format!(
                " | {} | {:x} {} {} {} | custom {}",
                n.join(""),
                nds.read16(SCENE + 8),
                nds.read16(SCENE + 0xa),
                nds.read8(SCENE + 0x11),
                nds.read8(SCENE + 0x12),
                nds.read8(BATTLE + 7)
            );
        }
        println!("{line}");
    }
}
