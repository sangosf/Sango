//! The link-check guard, headless: one pair primed and fought into, then a
//! DataSharing trip forced on one console (its connected count set to 1
//! just before the battle's link check runs), with the guard off and on.
//! Prints both consoles' battle state (+0x14), comm error byte, comm link
//! state, WH state, presence bitmap and count around the trip, and when
//! state 5 (link lost) shows.
//!
//!     link_guard_check <rom.nds> <save0> <save1> [trip aid 0|1]

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use sango_backend_melonds::{GameSupport, Link, Nds};
use sango_match::{keys, HostInput, Link as _};

const BATTLE: u32 = 0x0218_97ac;
const PLAYERS: u32 = 0x0219_5ef4;
const SCENE: u32 = 0x020f_8ca0;
const SCENE_BATTLE: u32 = 0x0201_4799;
const COMM_ERROR: u32 = 0x0211_2635;
const LINK_STATE: u32 = 0x0211_7b0c;
const WH_STATE: u32 = 0x0210_b104;
const BITMAP: u32 = 0x0210_b11e;
const CONNECTED: u32 = 0x0210_b120;
const AID: u32 = 0x0210_c62c;
/// The call into the link check (the trip is forced just before it).
const CHECK_CALL: u32 = 0x0203_17f4;

static TRIP: AtomicU32 = AtomicU32::new(u32::MAX);
static TRIPS_DONE: AtomicU32 = AtomicU32::new(0);

fn player(nds: &mut Nds, side: u8) -> Option<(u8, u16)> {
    if nds.read32(SCENE) != SCENE_BATTLE {
        return None;
    }
    for slot in 0..2 {
        let obj = nds.read32(PLAYERS + 4 * slot);
        if !(0x0200_0000..0x0240_0000).contains(&obj) {
            return None;
        }
        if nds.read8(obj + 0x28) & 1 == side {
            return Some((nds.read8(obj + 0x54), nds.read16(obj + 0xf4)));
        }
    }
    None
}

fn fighting(nds: &mut Nds) -> bool {
    nds.read32(SCENE) == SCENE_BATTLE && nds.read8(BATTLE) == 1 && nds.read8(BATTLE + 7) != 2 && player(nds, 0).is_some()
}

fn observer() -> Vec<(u32, Box<dyn FnMut(&mut Nds)>)> {
    let f: Box<dyn FnMut(&mut Nds)> = Box::new(|nds: &mut Nds| {
        // On the chosen console (by aid), while its trip is armed: the
        // set came without the other console.
        let want = TRIP.load(Ordering::Relaxed);
        if want != u32::MAX && nds.read8(AID) as u32 == want && fighting(nds) {
            nds.write8(CONNECTED, 1);
            TRIPS_DONE.fetch_add(1, Ordering::Relaxed);
        }
    });
    vec![(CHECK_CALL, f)]
}

fn confirm_sequence() -> Vec<u32> {
    let mut q = Vec::new();
    for k in [keys::A, keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::UP, keys::A] {
        q.extend([k; 4]);
        q.extend([0; 6]);
    }
    q.reverse();
    q
}

struct Run {
    state5: Option<(u32, usize)>,
    comm_err: Option<(u32, usize)>,
    end_state: [u8; 2],
    fighting_after: bool,
    units: [[Option<(u8, u16)>; 2]; 2],
    guarded: [u32; 2],
    trips: u32,
    hash: u64,
}

fn state_hash(link: &mut Link) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in 0..2 {
        for w in link.console(c).main_ram().chunks_exact(8) {
            h = (h ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

fn run(link: &mut Link, snap: &sango_match::Snapshot, guard: bool, trip_aid: u32, trip_at: u32, ticks: u32, verbose: bool) -> Run {
    let pvp = &sango_gamesupport_sf3::pvp::US_RJ_DIRECT;
    sango_gamesupport_sf3::pvp::set_link_guard(guard);
    link.restore(snap).expect("restore");
    TRIPS_DONE.store(0, Ordering::Relaxed);
    let mut r = Run {
        state5: None,
        comm_err: None,
        end_state: [0; 2],
        fighting_after: false,
        units: [[None; 2]; 2],
        guarded: [0; 2],
        trips: 0,
        hash: 0,
    };
    let mut confirm: [Vec<u32>; 2] = Default::default();
    for t in 0..ticks {
        // Armed for two ticks: one battle frame's check on that console.
        TRIP.store(if t == trip_at || t == trip_at + 1 { trip_aid } else { u32::MAX }, Ordering::Relaxed);
        let mut k = [0u32; 2];
        for c in 0..2 {
            if let Some(x) = confirm[c].pop() {
                k[c] = x;
            } else if link.console(c).read8(BATTLE + 7) == 2 {
                confirm[c] = confirm_sequence();
            }
        }
        link.tick(k.map(|k| HostInput { keys: k, touch: None }));
        for c in 0..2 {
            let nds = link.console(c);
            if verbose && t + 2 >= trip_at && t <= trip_at + 6 {
                println!(
                    "    t{t} c{c} state {} err {:x} link {:x} wh {} bitmap {:x} count {} battle0 {} custom {}",
                    nds.read8(BATTLE + 0x14),
                    nds.read8(COMM_ERROR),
                    nds.read8(LINK_STATE),
                    nds.read32(WH_STATE),
                    nds.read16(BITMAP),
                    nds.read8(CONNECTED),
                    nds.read8(BATTLE),
                    nds.read8(BATTLE + 7)
                );
            }
            if nds.read32(SCENE) == SCENE_BATTLE && nds.read8(BATTLE + 0x14) == 5 && r.state5.is_none() {
                r.state5 = Some((t, c));
            }
            if nds.read8(COMM_ERROR) & 1 != 0 && r.comm_err.is_none() {
                r.comm_err = Some((t, c));
            }
        }
    }
    TRIP.store(u32::MAX, Ordering::Relaxed);
    for c in 0..2 {
        let nds = link.console(c);
        r.end_state[c] = nds.read8(BATTLE + 0x14);
        r.units[c] = [player(nds, 0), player(nds, 1)];
        r.guarded[c] = pvp.link_guarded(nds);
    }
    r.fighting_after = fighting(link.console(0)) && fighting(link.console(1));
    r.trips = TRIPS_DONE.load(Ordering::Relaxed);
    r.hash = state_hash(link);
    sango_gamesupport_sf3::pvp::set_link_guard(true);
    r
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [std::fs::read(&args[1]).expect("save0"), std::fs::read(&args[2]).expect("save1")];
    let trip_aid: u32 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(0);
    let pvp = &sango_gamesupport_sf3::pvp::US_RJ_DIRECT;
    sango_gamesupport_sf3::pvp::priming::set_observer(Some(observer));
    let rtc = std::time::UNIX_EPOCH + Duration::from_secs(1_790_000_000);
    let mut link = Link::new(&rom, [Some(&saves[0]), Some(&saves[1])], rtc).expect("boot");
    pvp.arm(&mut link, pvp.sim_version());
    let events = sango_match::telemetry::EventSink::new();
    pvp.prime(&mut link, (0, 0), *b"sango-sf3-test01", &events, None, pvp.sim_version()).expect("walk");
    println!("primed, sim_version {}", pvp.sim_version());
    // Fight in: past the first Custom Screen and some frames of fighting.
    let mut confirm: [Vec<u32>; 2] = Default::default();
    let mut since = None;
    let mut ok = false;
    for t in 0..3000u32 {
        let mut k = [0u32; 2];
        for c in 0..2 {
            if let Some(x) = confirm[c].pop() {
                k[c] = x;
            } else if link.console(c).read8(BATTLE + 7) == 2 {
                confirm[c] = confirm_sequence();
            }
        }
        link.tick(k.map(|k| HostInput { keys: k, touch: None }));
        let f = fighting(link.console(0)) && fighting(link.console(1)) && confirm.iter().all(|q| q.is_empty());
        if f {
            let s = *since.get_or_insert(t);
            if t >= s + 60 {
                println!("fighting since t{s}, captured at t{t}");
                ok = true;
                break;
            }
        } else {
            since = None;
        }
    }
    assert!(ok, "never reached fighting");
    let snap = link.snapshot(None).expect("snapshot");
    let (ticks, trip_at) = (400, 20);
    let control = run(&mut link, &snap, true, u32::MAX, trip_at, ticks, false);
    let control_off = run(&mut link, &snap, false, u32::MAX, trip_at, ticks, false);
    println!(
        "control, no trip: guard on hash {:016x}, guard off hash {:016x} (equal: {}); state5 {:?}, end states {:?}, fighting {}, guarded {:?}",
        control.hash,
        control_off.hash,
        control.hash == control_off.hash,
        control.state5,
        control.end_state,
        control.fighting_after,
        control.guarded
    );
    for guard in [false, true] {
        println!("trip on console aid {trip_aid} at t{trip_at}, guard {guard}:");
        let r = run(&mut link, &snap, guard, trip_aid, trip_at, ticks, true);
        println!(
            "  => forced trips {}, state5 {:?}, comm_err {:?}, end states {:?}, fighting at end {}, guarded {:?}, units {:?}",
            r.trips, r.state5, r.comm_err, r.end_state, r.fighting_after, r.guarded, r.units
        );
    }
}
