//! The Wi-Fi battle's Custom Screen timer in a Sango pair, headless: a pair
//! walked into a Wave Battle at a given game half (sim version), left
//! alone in its first Custom Screen. Prints both consoles' timer
//! (Custom Screen object +0x2d5c, 30 Hz steps) and the Custom Screen's
//! state now and then, and whether the turn started on its own.
//!
//! With the timer (7 or 8) the count starts at 3600 on both consoles,
//! falls by 30 a second, and at 0 the game presses OK for both players:
//! the Custom Screen closes. Without it (6 or 1) the count stays 0 and the
//! Custom Screen stays open.
//!
//!     wifi_timer_check <rom> <save0> <save1> [sim 7] [seconds 130]
//!
//! US Red Joker only (its addresses).

use sango_backend_melonds::{GameSupport, Link};
use sango_match::{HostInput, Link as _};

const BATTLE: u32 = 0x0218_97ac;
const CUSTOM: u32 = 0x0219_2a44;
const TIMER: u32 = 0x2d5c;
/// Battle +0x07: 2 while the Custom Screen is up.
const BATTLE_PHASE: u32 = 0x07;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [std::fs::read(&args[1]).expect("save0"), std::fs::read(&args[2]).expect("save1")];
    let sim: u16 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(7);
    let seconds: u32 = args.get(4).map(|s| s.parse().unwrap()).unwrap_or(130);

    let pvp = &sango_gamesupport_sf3::pvp::US_RJ;
    assert!(pvp.replays(sim), "sim version {sim} isn't run by this build");
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let mut link = Link::new(&rom, [Some(&saves[0]), Some(&saves[1])], rtc).expect("boot");
    pvp.arm(&mut link, sim);
    let events = sango_match::telemetry::EventSink::new();
    pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, sim).expect("walk");

    let read = |link: &mut Link, c: usize| {
        let n = link.console(c);
        (
            n.read32(CUSTOM + TIMER),
            n.read8(BATTLE + BATTLE_PHASE),
            n.read8(CUSTOM + 0x04),
            n.read8(CUSTOM + 0x05),
        )
    };
    println!("sim {sim}: tick | console 0 timer, phase, custom state.sub | console 1 ...");
    let ticks = seconds * 60;
    let mut first_open = None;
    let mut closed = None;
    let mut peak = [0u32; 2];
    for t in 0..ticks {
        link.tick([HostInput::default(); 2]);
        let s = [read(&mut link, 0), read(&mut link, 1)];
        for c in 0..2 {
            peak[c] = peak[c].max(s[c].0);
        }
        let open = s.iter().all(|s| s.1 == 2);
        if open && first_open.is_none() {
            first_open = Some(t);
        }
        if first_open.is_some() && closed.is_none() && s.iter().all(|s| s.1 != 2) {
            closed = Some(t);
            println!("{t:6} | Custom Screen closed on both: {s:?}");
        }
        if t % 600 == 0 {
            println!(
                "{t:6} | {:5} {} {}.{} | {:5} {} {}.{}",
                s[0].0, s[0].1, s[0].2, s[0].3, s[1].0, s[1].1, s[1].2, s[1].3
            );
        }
        if closed.is_some_and(|c| t > c + 120) {
            break;
        }
    }
    println!("first Custom Screen tick {first_open:?}, closed at {closed:?}, highest timer {peak:?}");
    match (sim >= 7, closed) {
        (true, Some(c)) => println!(
            "PASS: timer ran ({:?}) and OK came by itself after {:.1} s",
            peak,
            (c - first_open.unwrap_or(0)) as f64 / 60.0
        ),
        (false, None) if peak == [0, 0] => println!("PASS: no timer, Custom Screen still open"),
        _ => println!("FAIL"),
    }
}
