//! A frame-by-frame reference of a recording: per tick, a hash of each
//! console's whole emulated state, so an emulator change can be proven
//! to leave every match exactly as it was.
//!
//!     replay_hashes play <replay.sangoreplay> <rom dir> <out.txt> [--mods DIR]
//!                        [--every N] [--to TICK] [--rollback D/K] [--no-render] [--observe] [--music]
//!                        [--viewer] [--stats]
//!     replay_hashes diff <a.txt> <b.txt> [--ignore SEC,SEC,...] [--partial]
//!     replay_hashes info <replay.sangoreplay>...
//!
//! `play` opens the recording the way the app's viewer does
//! (`sango_session::replay::EngineReplay` -> the game's backend ->
//! `ReplaySet`), so it runs at the sim version the recording was made
//! with (engine half 6 = JIT, 5 = interpreter; the game half picks the
//! SF3 rules), and plays it front to back as a bare linear pass. Each
//! seat's cart is the clean one in `<rom dir>` with the header's game
//! code and revision, with the recorded Mod and Patches applied
//! (built-ins, else `<name>-<version>` packages found in `--mods DIR`).
//!
//! What is hashed, per tick (the state after `tick` input rows; tick 0
//! is the primed state before the first row): the pair's exported state
//! (`Playback::export_state`, the bytes a spectator's snapshot carries),
//! split into
//!   - each console's melonDS savestate, hashed per section (by the
//!     sections' own magic: NDSG, CP15, NDCS, GBAC, GPUG, GP3D, SPU., ...;
//!     NDSG further split into main RAM, shared WRAM, ARM7 WRAM and the
//!     rest: system registers, timers, scheduler, DMA, ARM9 registers);
//!     the console's column is XXH64 over those section hashes;
//!   - the link: everything else in the export (frames in flight between
//!     the consoles, each seat's wireless clock and attach state).
//! Left out, because they differ between identical runs and are not
//! emulated state: each console's melonDS instance cookie (NDSG, written,
//! never loaded) and the 3D command queues' (GP3D CmdFIFO / CmdPIPE)
//! unoccupied slots and the two padding bytes of every slot (the union
//! entry is 8 bytes, its fields 6: those two bytes are whatever the
//! stack held).
//!
//! `--every N` hashes every Nth tick only (and the last), which also
//! proves taking the state doesn't perturb the run. `--rollback D/K`
//! plays like a rollback session: a capture every tick, and every K
//! ticks the pair is loaded back D ticks and re-run, each re-run tick
//! checked against its first pass; the file it writes must equal the
//! plain run's. `--no-render` turns both consoles' 2D/3D drawing off.
//! `--observe` attaches the game's telemetry pollers (what the viewer's
//! pair runs). `--music` also prints, per console, the tick of every
//! round start, round outcome and music start (read-only traps), so the two
//! consoles' music can be checked round by round; with `--every` large it
//! is quick.
//!
//! `--stats` works out the match's results instead (HP, rounds, winners,
//! card uses), both ways the app does: from its own walked pair (a replay
//! selected in the list) and landed on the viewer's first state (a replay
//! being watched). They must be the same; it fails when they aren't.
//!
//! With `REPLAY_SPLIT=1` (implies `--observe`) the pair also reports its
//! consoles' views of each battle frame, as a live match's does, and the
//! same check a live match runs (`sango_match::pair_check::SplitCheck`) compares
//! player 1's console with player 2's frame by frame: it prints the first
//! frame they saw differently, if any, and how many frames it compared.
//!
//! Desync hunting, with `REPLAY_HP=1` (the per-step probe): `REPLAY_STEPS`
//! writes each step's feed counters, `REPLAY_OBJ` both consoles' pad
//! objects (and player objects with `REPLAY_OBJ_PLAYERS`) per step,
//! `REPLAY_PADMAIN` each console's battle frames and round starts.
//!
//! `diff` prints the first tick where two files disagree and which
//! columns / sections differ there, and how many ticks differ.
//! A second file missing ticks the first has fails unless `--partial`.
//! `--ignore` leaves sections out (e.g. `hdr` when only the savestate
//! version changed); the 64-bit console columns then can't be used and
//! the remaining sections are compared one by one (their 32-bit hashes).

use std::io::{BufRead, Write as _};
use std::sync::Arc;
use sango_match::Side as _;

#[path = "common/addrs.rs"]
mod addrs;

/// REPLAY_STRETCH_WAV: the sound played so far, and the ticks it is of.
struct StretchPlayed {
    out: sango_match::AudioOut,
    frames: Vec<i16>,
    ticks: String,
}

/// REPLAY_STRETCH: at native speed a stretching chip makes the console's
/// own sound, sample for sample; and once a slowdown ends, how long until
/// every note is back in step with the console's.
#[derive(Default)]
struct StretchCheck {
    exact: Option<Box<dyn sango_match::audio::Stretched>>,
    /// The console's sound and the chip's not yet held against each
    /// other: the console hands its over in blocks.
    own: std::collections::VecDeque<i16>,
    chip: std::collections::VecDeque<i16>,
    made: Vec<i16>,
    ticks: u64,
    refused: u64,
    same: u64,
    differ: u64,
    out_of_step: u64,
    slow: Option<(Box<dyn sango_match::audio::Stretched>, u64)>,
    slow_ns: u128,
    slow_ticks: u64,
    back: Vec<u64>,
    lengths: (u64, u64),
}

impl StretchCheck {
    fn tick(&mut self, side: &mut dyn sango_match::Side, own: &[i16]) {
        self.ticks += 1;
        // Both chips take the console's writes, so only one runs a tick.
        if self.ticks % 6000 < 3000 {
            self.slow = None;
            if self.exact.is_none() {
                self.exact = side.stretch_start();
                self.refused += self.exact.is_none() as u64;
                self.own.clear();
                self.chip.clear();
                return;
            }
            self.own.extend(own);
            self.made.clear();
            let chip = self.exact.as_mut().unwrap();
            if !side.stretch_advance(&mut **chip, 1.0, &mut self.made) {
                self.refused += 1;
                self.exact = None;
                return;
            }
            self.out_of_step += !side.stretch_in_step(&mut **chip) as u64;
            self.chip.extend(&self.made);
            while !self.own.is_empty() && !self.chip.is_empty() {
                if self.own.pop_front() == self.chip.pop_front() {
                    self.same += 1;
                } else {
                    self.differ += 1;
                }
            }
        } else {
            self.exact = None;
            if self.slow.is_none() {
                self.slow = side.stretch_start().map(|c| (c, 0));
                return;
            }
            let (chip, age) = self.slow.as_mut().unwrap();
            *age += 1;
            let factor = if *age < 300 { 1.0 / 0.97 } else { 1.0 };
            self.made.clear();
            let t0 = std::time::Instant::now();
            let made = side.stretch_advance(&mut **chip, factor, &mut self.made);
            self.slow_ns += t0.elapsed().as_nanos();
            self.slow_ticks += 1;
            if *age < 300 {
                self.lengths.0 += own.len() as u64 / 2;
                self.lengths.1 += self.made.len() as u64 / 2;
            }
            if !made {
                self.refused += 1;
                self.slow = None;
            } else if *age >= 300 && side.stretch_in_step(&mut **chip) {
                self.back.push(*age - 300);
                self.slow = None;
            }
        }
    }

    fn report(&self) {
        println!(
            "stretch: at native speed {} samples the same, {} not, out of step on {} ticks; refused {} times",
            self.same, self.differ, self.out_of_step, self.refused
        );
        println!(
            "stretch: at 0.97 {:.4} times as long; {:.1} us a tick; back in step after {:?} ticks",
            self.lengths.1 as f64 / self.lengths.0.max(1) as f64,
            self.slow_ns as f64 / self.slow_ticks.max(1) as f64 / 1000.0,
            self.back
        );
    }
}

fn write_wav(path: &std::path::Path, rate: u32, frames: &[i16]) {
    let data = (frames.len() * 2) as u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for v in frames {
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

// ------------------------------------------------------- --music events

/// The pair's tick while a step runs (set before each step).
static MUSIC_TICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// (tick, console's wireless aid, what, value).
static MUSIC_EVENTS: std::sync::Mutex<Vec<(u32, u8, &'static str, u32)>> = std::sync::Mutex::new(Vec::new());

fn music_event(nds: &mut sango_backend_melonds::Nds, what: &'static str, value: u32) {
    let a = addrs::of(nds);
    let aid = nds.read8(a.aid) & 1;
    let tick = MUSIC_TICK.load(std::sync::atomic::Ordering::Relaxed);
    MUSIC_EVENTS.lock().unwrap().push((tick, aid, what, value));
}

/// Round init just after `state = 1`, per build (`Layout::round_start`);
/// the music start handler (r0 = the music's ID) is at the same address
/// in all four builds (RE notes `docs/sound.md`).
fn music_traps() -> Vec<(u32, Box<dyn FnMut(&mut sango_backend_melonds::Nds)>)> {
    let mut t: Vec<(u32, Box<dyn FnMut(&mut sango_backend_melonds::Nds)>)> = vec![(
        0x0200_511c,
        Box::new(|n: &mut sango_backend_melonds::Nds| {
            let id = n.reg(0);
            music_event(n, "music", id)
        }),
    )];
    // Round start (just after `state = 1`) and round decided (where every
    // outcome path joins), per build (`Layout`'s `round_start` and
    // `round_outcome`).
    for (name, what, site) in [
        ("rj us", "round", 0x0212_d27a),
        ("ba us", "round", 0x0212_d25a),
        ("rj jp", "round", 0x0212_717a),
        ("ba jp", "round", 0x0212_715a),
        ("rj us", "outcome", 0x0212_d58c),
        ("ba us", "outcome", 0x0212_d56c),
        ("rj jp", "outcome", 0x0212_748c),
        ("ba jp", "outcome", 0x0212_746c),
    ] {
        t.push((
            site,
            Box::new(move |n: &mut sango_backend_melonds::Nds| {
                let a = addrs::of(n);
                if a.name == name && n.read32(a.scene) == a.scene_battle {
                    music_event(n, what, 0)
                }
            }),
        ));
    }
    // REPLAY_MUSICRE: the music API's calls (slot, song) and the music
    // prepares (player, the engine slot's song / kind / player, and the
    // sound manager's slot-1 song at mgr+0x180e).
    if std::env::var_os("REPLAY_MUSICRE").is_some() {
        for (name, api, mgr) in [
            ("rj jp", 0x0201_ada4u32, 0x0210_08dcu32),
            ("ba jp", 0x0201_ada4, 0x0210_08bc),
            ("rj us", 0x0201_ade0, 0x0210_691c),
            ("ba us", 0x0201_ade0, 0x0210_68fc),
        ] {
            t.push((
                api,
                Box::new(move |n: &mut sango_backend_melonds::Nds| {
                    if addrs::of(n).name == name {
                        let v = (n.reg(1) & 0xff) << 16 | (n.reg(2) & 0xffff);
                        let r0 = n.reg(0);
                        music_event(n, "api", v);
                        if r0 != mgr {
                            music_event(n, "api-mgr-differs", r0)
                        }
                    }
                }),
            ));
            t.push((
                0x0200_1ad0,
                Box::new(move |n: &mut sango_backend_melonds::Nds| {
                    if addrs::of(n).name == name && n.reg(14) == 0x0200_5329 {
                        let slot = n.reg(4);
                        let v = (n.reg(0) & 0xf) << 28
                            | (n.read8(slot + 0x30) as u32 & 0xf) << 24
                            | (n.read32(slot + 4) & 0xf) << 20
                            | (n.read16(slot) as u32 & 0xfff) << 8
                            | (n.read16(mgr + 0x180e) as u32 & 0xff);
                        music_event(n, "prep", v);
                        // The engine's slots for this player (kind, +0, +2).
                        let eng = match name { "rj jp" => 0x020e_2f74u32, "ba jp" => 0x020e_2f54, "rj us" => 0x020e_8f34, _ => 0x020e_8f14 };
                        let work = n.read32(eng + 8);
                        let player = n.reg(0) & 0xf;
                        for i in 0..16u32 {
                            let sl = work + 0x14f4 + i * 0x4c;
                            if n.read8(sl + 0x30) as u32 == player {
                                let w = (i << 28) | (n.read32(sl + 4) & 0xf) << 24 | (n.read16(sl) as u32 & 0xfff) << 12 | (n.read16(sl + 2) as u32 & 0xfff);
                                music_event(n, "slot", w);
                            }
                        }
                        music_event(n, "r4-is-slot", ((slot.wrapping_sub(work + 0x14f4)) / 0x4c) | ((slot.wrapping_sub(work + 0x14f4)) % 0x4c) << 16);
                    }
                }),
            ));
        }
    }
    // `--hp`: each battle step, both battle sides' (lane, HP), recorded
    // when it changes, so the two consoles' views of the fight compare.
    // REPLAY_PADMAIN=<path>: at every battle frame's end (the pad feed)
    // and every round start, on each console: tick, aid, feed stamp,
    // scene, both pad objects' key-repeat phase bytes (+0x29, +0x38,
    // +0x47) and the battle state word. Shows a console running more
    // frames than the other between rounds.
    if let Ok(path) = std::env::var("REPLAY_PADMAIN") {
        static PM_OUT: std::sync::OnceLock<std::sync::Arc<std::sync::Mutex<std::fs::File>>> = std::sync::OnceLock::new();
        let out = PM_OUT.get_or_init(|| std::sync::Arc::new(std::sync::Mutex::new(std::fs::File::create(path).unwrap()))).clone();
        for (name, site, what) in [
            ("rj us", 0x0212_ca4cu32, "feed"), ("ba us", 0x0212_ca2c, "feed"), ("rj jp", 0x0212_694c, "feed"), ("ba jp", 0x0212_692c, "feed"),
            ("rj us", 0x0212_d27a, "start"), ("ba us", 0x0212_d25a, "start"), ("rj jp", 0x0212_717a, "start"), ("ba jp", 0x0212_715a, "start"),
        ] {
            let out = out.clone();
            t.push((
                site,
                Box::new(move |n: &mut sango_backend_melonds::Nds| {
                    let a = addrs::of(n);
                    if a.name != name {
                        return;
                    }
                    let mut o = out.lock().unwrap();
                    let _ = write!(o, "{what},");
                    let tick = MUSIC_TICK.load(std::sync::atomic::Ordering::Relaxed);
                    let aid = n.read8(a.aid) & 1;
                    let ph = |n: &mut sango_backend_melonds::Nds, p: u32| (n.read8(p + 0x29) as u32) << 16 | (n.read8(p + 0x38) as u32) << 8 | n.read8(p + 0x47) as u32;
                    let (p0, p1) = (ph(n, a.pads[0]), ph(n, a.pads[1]));
                    let _ = writeln!(o, "{tick},{aid},{:08x},{:08x},{:06x},{:06x},{:08x}", n.read32(a.own), n.read32(a.scene), p0, p1, n.read32(a.battle));
                }),
            ));
        }
    }
    if std::env::var_os("REPLAY_HP").is_some() {
        for (name, site) in [("rj us", 0x0212_c8b0), ("ba us", 0x0212_c890), ("rj jp", 0x0212_67b0), ("ba jp", 0x0212_6790)] {
            t.push((
                site,
                Box::new(move |n: &mut sango_backend_melonds::Nds| {
                    let a = addrs::of(n);
                    if a.name != name || n.read32(a.scene) != a.scene_battle {
                        return;
                    }
                    let mut v = [0u32; 2];
                    for slot in 0..2 {
                        let obj = n.read32(a.players + 4 * slot);
                        if !(0x0200_0000..0x0240_0000).contains(&obj) {
                            return;
                        }
                        let side = (n.read8(obj + 0x28) & 1) as usize;
                        v[side] = (n.read8(obj + 0x54) as u32) << 16 | n.read16(obj + 0xf4) as u32;
                    }
                    let aid = (n.read8(a.aid) & 1) as usize;
                    let packed = (v[0] as u64) << 32 | v[1] as u64;
                    {
                        let tick = MUSIC_TICK.load(std::sync::atomic::Ordering::Relaxed);
                        let fc = addrs::pvp(n).feed_counts(n);
                        // (own stamp, both pads, direct << 16 | kept frames,
                        // fresh << 8 | conflicts)
                        let pads = (n.read16(a.pads[0]) as u32) << 16 | n.read16(a.pads[1]) as u32;
                        let rng = [fc[3], pads, fc[0] << 16 | (fc[1] & 0xffff), fc[5] << 8 | fc[4]];
                        STEP_EVENTS.lock().unwrap().push((tick, aid as u8, rng, packed));
                        // REPLAY_RAM=<first stamp hex>,<last>,<dir>: both
                        // consoles' main RAM at each step in that range, as
                        // <dir>/ram_<stamp>_<aid>.bin, to diff.
                        if let Ok(spec) = std::env::var("REPLAY_RAM") {
                            let v: Vec<&str> = spec.split(',').collect();
                            let (lo, hi) = (u32::from_str_radix(v[0], 16).unwrap(), u32::from_str_radix(v[1], 16).unwrap());
                            if (lo..=hi).contains(&fc[3]) {
                                let ram: Vec<u8> = (0..0x40_0000u32).step_by(4).flat_map(|i| n.read32(0x0200_0000 + i).to_le_bytes()).collect();
                                std::fs::write(format!("{}/ram_{:08x}_{}.bin", v[2], fc[3], aid), ram).unwrap();
                            }
                        }
                        // REPLAY_PEEK=<path>,<lo>,<hi>,<addr>:<len>,...: those
                        // memory ranges on both consoles at each step from
                        // stamp lo to hi, as hex (with REPLAY_HP=1, which installs
                        // this step hook).
                        if let Ok(spec) = std::env::var("REPLAY_PEEK") {
                            let v: Vec<&str> = spec.split(',').collect();
                            let (lo, hi) = (u32::from_str_radix(v[1], 16).unwrap(), u32::from_str_radix(v[2], 16).unwrap());
                            if (lo..=hi).contains(&fc[3]) {
                                static PEEK_OUT: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
                                let mut g = PEEK_OUT.lock().unwrap();
                                let fo = g.get_or_insert_with(|| std::fs::File::create(v[0]).unwrap());
                                for r in &v[3..] {
                                    let (ad, len) = r.split_once(':').unwrap();
                                    let (ad, len) = (u32::from_str_radix(ad, 16).unwrap(), u32::from_str_radix(len, 16).unwrap());
                                    let bytes: String = (0..len).map(|i| format!("{:02x}", n.read8(ad + i))).collect();
                                    writeln!(fo, "{:08x},{},{:08x},{}", fc[3], aid, ad, bytes).unwrap();
                                }
                            }
                        }
                        // REPLAY_OBJ=<path>: both pad objects each battle
                        // step (and with REPLAY_OBJ_PLAYERS both player
                        // objects), as hex, by feed stamp and console.
                        if let Ok(path) = std::env::var("REPLAY_OBJ") {
                            if fc[3] & 0xffff != 0 {
                                static OBJ_OUT: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
                                let mut g = OBJ_OUT.lock().unwrap();
                                let fo = g.get_or_insert_with(|| std::fs::File::create(&path).unwrap());
                                for slot in 0..2u32 {
                                    if std::env::var_os("REPLAY_OBJ_PLAYERS").is_none() { break }
                                    let obj = n.read32(a.players + 4 * slot);
                                    let side = n.read8(obj + 0x28) & 1;
                                    let bytes: String = (0..0x400u32).map(|i| format!("{:02x}", n.read8(obj + i))).collect();
                                    writeln!(fo, "{:08x},{},{},{:08x},{}", fc[3], aid, side, obj, bytes).unwrap();
                                }
                                for (i, &pa) in a.pads.iter().enumerate() {
                                    let bytes: String = (0..0x4au32).map(|j| format!("{:02x}", n.read8(pa + j))).collect();
                                    writeln!(fo, "{:08x},{},p{},{:08x},{}", fc[3], aid, i, pa, bytes).unwrap();
                                }
                            }
                        }
                    }
                    let mut last = HP_LAST.lock().unwrap();
                    if last[aid] != Some(packed) {
                        last[aid] = Some(packed);
                        drop(last);
                        let tick = MUSIC_TICK.load(std::sync::atomic::Ordering::Relaxed);
                        HP_EVENTS.lock().unwrap().push((tick, aid as u8, packed));
                    }
                }),
            ));
        }
    }
    t
}

/// A console's view of a frame (`sango_match::telemetry::ConsoleView`):
/// each player's HP and lane.
fn describe_view(v: u64) -> String {
    let p = |w: u32| format!("hp {} lane {}", w & 0xffff, w >> 16);
    format!("P1 {}, P2 {}", p((v >> 32) as u32), p(v as u32))
}

static STEP_EVENTS: std::sync::Mutex<Vec<(u32, u8, [u32; 4], u64)>> = std::sync::Mutex::new(Vec::new());
static HP_LAST: std::sync::Mutex<[Option<u64>; 2]> = std::sync::Mutex::new([None, None]);
static HP_EVENTS: std::sync::Mutex<Vec<(u32, u8, u64)>> = std::sync::Mutex::new(Vec::new());

// ---------------------------------------------------------------- XXH64

/// XXH64 (the reference algorithm, seed 0): the match's own state hash.
fn xxh64(b: &[u8]) -> u64 {
    sango_match::statehash::xxh64(b, 0)
}

fn rd64(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

fn rd32(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}

// ------------------------------------------------------- state layout

/// melonDS savestate: a 16-byte header ("MELN", version, length), then
/// sections of [magic 4][length 4, header included][reserved 8][data].
const STATE_HEADER: usize = 16;
const SECTION_HEADER: usize = 16;
/// NDSG data: config word, then main RAM (DS: 4 MB), shared WRAM (32 KB),
/// ARM7 WRAM (64 KB) — the first things NDS::DoSavestate writes.
const MAIN_RAM: usize = 4 << 20;
const SHARED_WRAM: usize = 32 << 10;
const ARM7_WRAM: usize = 64 << 10;
/// The instance cookie's offset from the NDSG magic (savestate 14.3;
/// rollback_snapshot_check zeroes the same one). Checked on every state.
const NDSG_COOKIE: usize = 4_293_508;

/// Zero what isn't emulated state, in place; see the module docs.
fn mask_console(state: &mut [u8]) -> Result<(), String> {
    for (magic, start, end) in sections(state)? {
        match &magic {
            b"NDSG" => {
                let at = start + NDSG_COOKIE;
                if at + 8 > end {
                    return Err("NDSG shorter than the cookie offset".into());
                }
                let cookie = rd64(state, at);
                if cookie == 0 || cookie > 1 << 20 {
                    return Err(format!(
                        "NDSG cookie offset looks wrong (value {cookie:#x}); the savestate layout changed, update NDSG_COOKIE"
                    ));
                }
                state[at..at + 8].fill(0);
            }
            b"GP3D" => {
                // CmdFIFO (256 slots) then CmdPIPE (4): NumOccupied,
                // ReadPos, WritePos, then the slots, 8 bytes each.
                let mut at = start + SECTION_HEADER;
                for slots in [256usize, 4] {
                    if at + 12 + 8 * slots > end {
                        return Err("GP3D shorter than its command queues".into());
                    }
                    let occupied = rd32(state, at) as usize;
                    let read = rd32(state, at + 4) as usize;
                    if occupied > slots || read >= slots {
                        return Err(format!("GP3D queue counters look wrong ({occupied}, {read})"));
                    }
                    let base = at + 12;
                    for slot in 0..slots {
                        let used = (slot + slots - read) % slots < occupied;
                        let e = base + 8 * slot;
                        if used {
                            state[e + 6..e + 8].fill(0);
                        } else {
                            state[e..e + 8].fill(0);
                        }
                    }
                    at = base + 8 * slots;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The sections of a savestate: (magic, start of its header, end).
fn sections(state: &[u8]) -> Result<Vec<([u8; 4], usize, usize)>, String> {
    if state.len() < STATE_HEADER || &state[..4] != b"MELN" {
        return Err("not a melonDS savestate".into());
    }
    let total = (rd32(state, 8) as usize).min(state.len());
    let mut out = Vec::new();
    let mut at = STATE_HEADER;
    while at + SECTION_HEADER <= total {
        let magic: [u8; 4] = state[at..at + 4].try_into().unwrap();
        let len = rd32(state, at + 4) as usize;
        if len < SECTION_HEADER || at + len > total {
            return Err(format!("bad section {:?} at {at}", String::from_utf8_lossy(&magic)));
        }
        out.push((magic, at, at + len));
        at += len;
    }
    Ok(out)
}

/// Named hashes of one (masked) console state, in state order.
fn console_hashes(state: &[u8]) -> Result<Vec<(String, u64)>, String> {
    let mut out = vec![("hdr".to_string(), xxh64(&state[..STATE_HEADER]))];
    let mut seen = std::collections::HashMap::<[u8; 4], u32>::new();
    for (magic, start, end) in sections(state)? {
        let n = seen.entry(magic).or_default();
        let mut name = String::from_utf8_lossy(&magic).into_owned();
        if *n > 0 {
            name += &format!("#{n}");
        }
        *n += 1;
        if &magic == b"NDSG" {
            let ram = start + SECTION_HEADER + 4;
            let swram = ram + MAIN_RAM;
            let wram7 = swram + SHARED_WRAM;
            let rest = wram7 + ARM7_WRAM;
            if rest > end {
                return Err("NDSG shorter than its RAM".into());
            }
            out.push(("NDSG.ram".into(), xxh64(&state[ram..swram])));
            out.push(("NDSG.swram".into(), xxh64(&state[swram..wram7])));
            out.push(("NDSG.wram7".into(), xxh64(&state[wram7..rest])));
            let mut regs = state[start..ram].to_vec();
            regs.extend_from_slice(&state[rest..end]);
            out.push(("NDSG.regs".into(), xxh64(&regs)));
        } else {
            out.push((name, xxh64(&state[start..end])));
        }
    }
    Ok(out)
}

/// The console column: XXH64 over the section hashes (and names).
fn combine(parts: &[(String, u64)]) -> u64 {
    let mut b = Vec::with_capacity(parts.len() * 16);
    for (name, h) in parts {
        b.extend_from_slice(name.as_bytes());
        b.extend_from_slice(&h.to_le_bytes());
    }
    xxh64(&b)
}

/// One tick's hashes.
struct TickHashes {
    consoles: [Vec<(String, u64)>; 2],
    link: u64,
}

impl TickHashes {
    fn line(&self, tick: u32) -> String {
        let mut s = format!(
            "{tick} {:016x} {:016x} {:016x}",
            combine(&self.consoles[0]),
            combine(&self.consoles[1]),
            self.link
        );
        for c in &self.consoles {
            for (_, h) in c {
                s += &format!(" {:08x}", *h as u32);
            }
        }
        s
    }

    fn names(&self) -> String {
        let mut s = "tick c0 c1 link".to_string();
        for (i, c) in self.consoles.iter().enumerate() {
            for (name, _) in c {
                s += &format!(" c{i}.{name}");
            }
        }
        s
    }
}

/// Split `Link::encode_snapshot`'s bytes: [tick u32] then
/// `melonds_rollback::Snapshot::to_bytes` — per console [len u64][state]
/// [incoming frames][reply frames][progress u64][attached u8]
/// [attached_at u64][last_cmd_ts u64][last_cmd_window u64], then one
/// legacy byte.
fn hash_export(mut bytes: Vec<u8>) -> Result<TickHashes, String> {
    let u64_at = |b: &[u8], at: usize| -> Result<u64, String> {
        b.get(at..at + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap())).ok_or("short export".to_string())
    };
    let mut at = 4;
    let mut console_spans = Vec::new();
    let mut link = Vec::new();
    for _ in 0..2 {
        let len = u64_at(&bytes, at)? as usize;
        at += 8;
        console_spans.push(at..at + len);
        at += len;
        let from = at;
        for _queue in 0..2 {
            let count = u64_at(&bytes, at)?;
            at += 8;
            for _ in 0..count {
                // kind u8, ts u64, aid u16, len u64, data
                let len = u64_at(&bytes, at + 11)? as usize;
                at += 19 + len;
            }
        }
        at += 8 + 1 + 8 + 8 + 8;
        link.extend_from_slice(bytes.get(from..at).ok_or("short export")?);
    }
    link.extend_from_slice(bytes.get(at..).ok_or("short export")?);
    let mut consoles: [Vec<(String, u64)>; 2] = Default::default();
    for (c, span) in console_spans.into_iter().enumerate() {
        let state = bytes.get_mut(span).ok_or("short export")?;
        mask_console(state)?;
        consoles[c] = console_hashes(state)?;
    }
    Ok(TickHashes {
        consoles,
        link: xxh64(&link),
    })
}

/// Where two exports of the same layout differ: per differing run, the
/// console, section and offset in it (up to 6 runs), and the byte count.
fn differences(a: &[u8], b: &[u8]) -> String {
    if a.len() != b.len() {
        return format!("lengths {} vs {}", a.len(), b.len());
    }
    let u64_at = |at: usize| a.get(at..at + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap())).unwrap_or(0) as usize;
    // The console states' spans, as `hash_export` walks them.
    let mut spans = Vec::new();
    let mut at = 4;
    for _ in 0..2 {
        let len = u64_at(at);
        spans.push(at + 8..at + 8 + len);
        at += 8 + len;
        for _queue in 0..2 {
            let count = u64_at(at);
            at += 8;
            for _ in 0..count {
                at += 19 + u64_at(at + 11);
            }
        }
        at += 8 + 1 + 8 + 8 + 8;
    }
    let place = |i: usize| -> String {
        for (c, span) in spans.iter().enumerate() {
            if span.contains(&i) {
                let off = i - span.start;
                for (magic, start, end) in sections(&a[span.clone()]).unwrap_or_default() {
                    if (start..end).contains(&off) {
                        return format!("c{c}.{}+{}/{}", String::from_utf8_lossy(&magic), off - start, end - start);
                    }
                }
                return format!("c{c}+{off}");
            }
        }
        format!("link@{i}")
    };
    let (mut runs, mut bytes, mut i) = (Vec::new(), 0usize, 0usize);
    while i < a.len() {
        if a[i] != b[i] {
            let from = i;
            while i < a.len() && a[i] != b[i] {
                i += 1;
            }
            bytes += i - from;
            if runs.len() < 6 {
                runs.push(format!("{} ({} bytes)", place(from), i - from));
            }
        }
        i += 1;
    }
    format!("{bytes} bytes differ: {}", runs.join(", "))
}

// ------------------------------------------------------------ play

fn game_of(family: &str, variant: u32) -> sango_gamesupport::GameRef {
    sango_sf3::FAMILIES
        .iter()
        .find(|f| f.id == family)
        .unwrap_or_else(|| panic!("family {family:?} is not a Star Force 3 family"))
        .games
        .iter()
        .find(|g| g.variant == variant as u8)
        .copied()
        .expect("variant")
}

fn describe(path: &str, replay: &sango_replay::Replay) -> String {
    let mut s = format!(
        "{} local p{} ticks {} complete {} match ({}, {})",
        std::path::Path::new(path).file_name().unwrap().to_string_lossy(),
        replay.local_player_index + 1,
        replay.inputs.len(),
        replay.is_complete,
        replay.metadata.match_type,
        replay.metadata.match_subtype
    );
    for p in 0..2u8 {
        if let Some(gi) = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()) {
            s += &format!(
                "; p{} {} v{} sim {:#x} (engine {}, game {}) mods [{}]",
                p + 1,
                gi.rom_family,
                gi.rom_variant,
                gi.sim_version,
                gi.sim_version >> 16,
                gi.sim_version & 0xffff,
                gi.mods.iter().map(|m| format!("{} {}", m.name, m.version)).collect::<Vec<_>>().join(", ")
            );
        }
    }
    s
}

/// The clean carts in `dir` (*.nds), by header game code and revision.
fn clean_roms(dir: &str) -> std::collections::HashMap<([u8; 4], u8), Vec<u8>> {
    let mut out = std::collections::HashMap::new();
    for entry in std::fs::read_dir(dir).expect("rom dir") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "nds") {
            let rom = std::fs::read(&path).unwrap();
            out.insert((rom[0xc..0x10].try_into().unwrap(), rom[0x1e]), rom);
        }
    }
    out
}

/// The cart a recorded side ran: its clean image with the recorded Mod
/// and Patches applied, as the app's replay resolve does
/// (`sango_library::mods::apply`): packages by exact name and version,
/// built-ins first, then `*.sangomod` files in `mods_dir`.
fn with_mods(
    clean: Vec<u8>,
    game: sango_gamesupport::GameRef,
    mods: &[sango_replay::metadata::game_info::Patch],
    mods_dir: Option<&str>,
    carts: &std::collections::HashMap<([u8; 4], u8), Vec<u8>>,
) -> Vec<u8> {
    if mods.is_empty() {
        return clean;
    }
    let mut available = sango_mods::builtin::all();
    if let Some(dir) = mods_dir {
        for entry in std::fs::read_dir(dir).expect("mods dir") {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "sangomod") {
                available.push(sango_mods::package::read(std::fs::File::open(&path).unwrap()).expect("package").0);
            }
        }
    }
    let stack: Vec<&sango_mods::Package> = mods
        .iter()
        .map(|m| {
            available
                .iter()
                .find(|p| p.manifest.name == m.name && p.manifest.version.to_string() == m.version)
                // REPLAY_MOD_ANY_VERSION: another version of the same
                // package when the recorded one is gone (state hashes
                // then may differ; good enough for timing checks).
                .or_else(|| {
                    std::env::var_os("REPLAY_MOD_ANY_VERSION").and(available.iter().find(|p| p.manifest.name == m.name)).inspect(|p| {
                        eprintln!("package {} {}: using {} instead", m.name, m.version, p.manifest.version)
                    })
                })
                .unwrap_or_else(|| panic!("package {} {} not found (built-ins, --mods)", m.name, m.version))
        })
        .collect();
    let target = sango_mods::RomTarget::new(*game.rom_code, game.revision);
    let other = |t: sango_mods::RomTarget| carts.get(&(t.code, t.revision)).cloned();
    sango_mods::build(clean, target, &stack, &other).expect("build the cart").rom
}

fn play(args: &[String]) {
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let every: u32 = flag("--every").map(|v| v.parse().unwrap()).unwrap_or(1).max(1);
    let to: u32 = flag("--to").map(|v| v.parse().unwrap()).unwrap_or(u32::MAX);
    let rollback: Option<(u32, u32)> = flag("--rollback").map(|v| {
        let (d, k) = v.split_once('/').expect("--rollback D/K");
        (d.parse().unwrap(), k.parse().unwrap())
    });
    let no_render = args.iter().any(|a| a == "--no-render");
    let split_check = std::env::var_os("REPLAY_SPLIT").is_some();
    let observe = args.iter().any(|a| a == "--observe") || split_check;
    let music = args.iter().any(|a| a == "--music");
    if music || std::env::var_os("REPLAY_HP").is_some() || std::env::var_os("REPLAY_MUSICRE").is_some() {
        sango_sf3::pvp::priming::set_observer(Some(music_traps));
    }
    let (replay_path, rom_dir, out_path) = (&args[0], &args[1], &args[2]);
    let mods_dir = flag("--mods");

    let replay = sango_replay::Replay::decode(std::fs::File::open(replay_path).expect("replay")).expect("decode");
    println!("{}", describe(replay_path, &replay));
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).expect("game info");
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let clean = clean_roms(rom_dir);
    let roms = [0u8, 1].map(|p| {
        let g = games[p as usize];
        let rom = clean
            .get(&(*g.rom_code, g.revision))
            .unwrap_or_else(|| panic!("no clean {} cart in {rom_dir}", String::from_utf8_lossy(g.rom_code)))
            .clone();
        let mut mods = replay.metadata.side(p).unwrap().game_info.as_ref().unwrap().mods.clone();
        // REPLAY_DROP=p<n>:<name>,...: leave a package out of a seat's stack.
        if let Ok(drop) = std::env::var("REPLAY_DROP") {
            for d in drop.split(',') {
                if let Some((seat, name)) = d.split_once(':') {
                    if seat == format!("p{}", p + 1) {
                        mods.retain(|m| m.name != name);
                    }
                }
            }
        }
        // REPLAY_ADD=p<n>:<name>:<version>,...: add a package on top of a seat's stack.
        if let Ok(add) = std::env::var("REPLAY_ADD") {
            for d in add.split(',') {
                let f: Vec<&str> = d.split(':').collect();
                if f.len() == 3 && f[0] == format!("p{}", p + 1) {
                    mods.push(sango_replay::metadata::game_info::Patch { name: f[1].into(), version: f[2].into() });
                }
            }
        }
        if std::env::var_os("REPLAY_DROP").is_some() || std::env::var_os("REPLAY_ADD").is_some() {
            println!("p{} stack {:?}", p + 1, mods.iter().map(|m| &m.name).collect::<Vec<_>>());
        }
        with_mods(rom, g, &mods, mods_dir.as_deref(), &clean)
    });
    let mut engine = sango_session::replay::EngineReplay::new(games, roms, &replay).expect("engine");
    let stats = args.iter().any(|a| a == "--stats");
    engine.config.want_stats = stats;
    let sim = engine.config.sim_version;
    println!("sim {sim:#x} (engine {}, game {})", sim >> 16, sim & 0xffff);
    let set = engine.backend.open_replay(engine.config).expect("open");
    if stats {
        compare_stats(&set, out_path);
        return;
    }
    if args.iter().any(|a| a == "--viewer") {
        play_viewer(&set, out_path, &describe(replay_path, &replay), sim, every, to, rollback);
        return;
    }
    let t = std::time::Instant::now();
    let mut pb = set.linear_observed(None, observe).expect("boot");
    println!("primed in {:.1?}", t.elapsed());
    // REPLAY_LAND: play on a bare pair landed on the walked pair's first
    // capture instead, the way the replay viewer's statistics pair and
    // its seeks' keyframes are made.
    if std::env::var_os("REPLAY_LAND").is_some() {
        let first = pb.capture().expect("capture");
        pb = set.linear_observed(Some(&first), observe).expect("landed boot");
        println!("landed on the walked pair's first capture");
    }
    if no_render {
        for seat in 0..2 {
            pb.set_seat_render(seat, false);
        }
    }
    let jit = [0, 1].map(|s| pb.side(s).jit_active());
    println!("jit active {jit:?}");
    // REPLAY_SPLIT: the consoles' views, drained after every step (a
    // linear pass never rewinds, so each is final), checked as a live
    // match checks them.
    let split_views = split_check.then(|| {
        let telemetry = pb.telemetry().expect("an observed pair publishes telemetry").clone();
        telemetry.lock().unwrap().want_console_views(true);
        telemetry
    });
    let mut split = sango_match::pair_check::SplitCheck::default();
    let mut splits_shown = 0;
    // Every frame each console reported (frame -> tick), for listing the
    // ones only one did.
    let mut reported: [std::collections::BTreeMap<u32, u32>; 2] = Default::default();
    let mut take_split_views = |split: &mut sango_match::pair_check::SplitCheck| {
        let Some(telemetry) = &split_views else { return };
        let views = telemetry.lock().unwrap().take_views_through(u32::MAX);
        for (tick, v) in &views {
            reported[(v.seat & 1) as usize].insert(v.frame, *tick);
        }
        for s in split.take(views) {
            if splits_shown < 5 {
                println!(
                    "split: frame {:#x} (round {} frame {}) at tick {} (console ticks {:?}): P1's console {}; P2's console {}",
                    s.frame,
                    s.round(),
                    s.frame_in_round(),
                    s.tick,
                    s.ticks,
                    describe_view(s.views[0]),
                    describe_view(s.views[1])
                );
            }
            splits_shown += 1;
        }
    };

    let mut out = std::io::BufWriter::new(std::fs::File::create(out_path).expect("out"));
    writeln!(out, "# replay_hashes 1").unwrap();
    writeln!(out, "# {}", describe(replay_path, &replay)).unwrap();
    writeln!(out, "# sim {sim:#x} jit {jit:?}").unwrap();

    let hash_now = |pb: &mut sango_match::Playback| -> TickHashes {
        hash_export(pb.export_state().expect("export").expect("an exportable state")).expect("hash")
    };

    let total = pb.total().min(to);
    // REPLAY_AUDIO=<csv>: per 60 ticks, each console's audio mean square
    // (with REPLAY_NO_BATTLE_MUSIC=1, "No battle music" on).
    if std::env::var_os("REPLAY_NO_BATTLE_MUSIC").is_some() {
        sango_sf3::spectator::set_no_battle_music(true);
    }
    let mut audio_energy = std::env::var_os("REPLAY_AUDIO")
        .map(|p| (std::io::BufWriter::new(std::fs::File::create(p).unwrap()), [0.0f64; 2], [0u64; 2]));
    let mut audio_buf = vec![0i16; 4096];
    let start = std::time::Instant::now();
    let mut hash_time = std::time::Duration::ZERO;
    let mut first: std::collections::HashMap<u32, String> = Default::default();
    let mut ring: std::collections::VecDeque<Arc<sango_match::Capture>> = Default::default();
    let (mut rollbacks, mut rerun_ticks, mut rerun_mismatch) = (0u32, 0u32, 0u32);
    // REPLAY_AUDIO_RERUN=1 (with --rollback): each tick's sound from
    // seat 0, and whether a re-run tick (same inputs) voices exactly
    // the same: a restore that misses sound state shows up here.
    let audio_rerun = std::env::var_os("REPLAY_AUDIO_RERUN").is_some() && rollback.is_some();
    let mut tick_audio: std::collections::HashMap<u32, Vec<i16>> = Default::default();
    let (mut rerun_audio_ticks, mut rerun_audio_differ, mut rerun_audio_len_differ) = (0u32, 0u32, 0u32);
    let drain0 = |pb: &mut sango_match::Playback, buf: &mut Vec<i16>| {
        let mut all = Vec::new();
        for seat in 0..2 {
            let mut side = pb.side(seat);
            loop {
                buf.resize(8192, 0);
                let total = side.drain_audio(buf);
                let got = total.min(buf.len() / 2);
                if seat == 0 {
                    all.extend_from_slice(&buf[..got * 2]);
                }
                if total <= buf.len() / 2 {
                    break;
                }
            }
        }
        all
    };
    let mut abuf: Vec<i16> = Vec::new();
    // REPLAY_SUSTAIN=1: before every tick, the console's sound chip is
    // captured and played on by itself for that tick's length; it should
    // match the tick's real sound until the game changes a register.
    // Reports how long it matched and what a capture costs.
    // REPLAY_SUSTAIN_WAV=<dir>: also writes the match's sound with a gap
    // every 2 s (30, 60, 120, 250, 500 ms) filled by the chip playing on,
    // and the same without gaps.
    // REPLAY_STRETCH=1: a second sound chip follows console 0's
    // (`Side::stretch_start`): see `StretchCheck`.
    // REPLAY_STRETCH_WAV=<dir>: writes the match's sound as a match whose
    // speed keeps changing a little plays it, and each tick's speed.
    let mut stretch_check = std::env::var_os("REPLAY_STRETCH").map(|_| StretchCheck::default());
    let mut stretch_wav = std::env::var_os("REPLAY_STRETCH_WAV").map(|dir| {
        let (into, out) = sango_match::audio::channel(1 << 16);
        pb.play_audio(Default::default(), into);
        let played = StretchPlayed { out, frames: Vec::new(), ticks: String::new() };
        (played, std::path::PathBuf::from(dir))
    });
    let sustain_check = std::env::var_os("REPLAY_SUSTAIN").is_some() || std::env::var_os("REPLAY_SUSTAIN_WAV").is_some();
    let sustain_wav = std::env::var_os("REPLAY_SUSTAIN_WAV").map(std::path::PathBuf::from);
    let mut kit: Option<Box<dyn sango_match::audio::Sustain>> = None;
    let (mut sus_ticks, mut sus_exact, mut sus_match_sum, mut sus_cap_ns, mut sus_cap_max) = (0u64, 0u64, 0u64, 0u128, 0u128);
    let (mut wav_plain, mut wav_gaps): (Vec<i16>, Vec<i16>) = (Vec::new(), Vec::new());
    let (mut next_gap_at, mut gap_i) = (2.0f64, 0usize);
    let mut wrote_names = false;
    // REPLAY_RECYCLE=1: captures are made in retired captures' buffers
    // (`Playback::capture_recycled`): the rollback ring's from the one it
    // drops, and on every hashed tick one more from the capture before,
    // whose bytes must equal the fresh export's.
    let recycle = std::env::var_os("REPLAY_RECYCLE").is_some();
    let retired = |c: Arc<sango_match::Capture>| Arc::try_unwrap(c).ok().and_then(sango_match::Capture::into_snapshot);
    let mut chain: Option<Arc<sango_match::Capture>> = None;
    let (mut recycled_same, mut recycled_differ, mut recycled_masked_same) = (0u32, 0u32, 0u32);
    loop {
        let tick = pb.cursor();
        if tick % every == 0 || tick == total {
            let h0 = std::time::Instant::now();
            let h = if recycle {
                let fresh = pb.export_state().expect("export").expect("an exportable state");
                let c = pb.capture_recycled(chain.take().and_then(retired)).expect("capture");
                let enc = pb.encode_capture(&c).expect("an encodable capture");
                if enc == fresh {
                    recycled_same += 1;
                } else {
                    recycled_differ += 1;
                    let masked_same = hash_export(enc.clone()).map(|h| h.line(tick)) == hash_export(fresh.clone()).map(|h| h.line(tick));
                    if masked_same {
                        recycled_masked_same += 1;
                    }
                    if recycled_differ <= 5 || !masked_same {
                        println!(
                            "recycled capture differs from a fresh one at tick {tick}: {}; {}",
                            differences(&fresh, &enc),
                            if masked_same { "same once masked" } else { "DIFFERS MASKED" }
                        );
                    }
                }
                chain = Some(c);
                hash_export(fresh).expect("hash")
            } else {
                hash_now(&mut pb)
            };
            hash_time += h0.elapsed();
            if !wrote_names {
                writeln!(out, "# {}", h.names()).unwrap();
                wrote_names = true;
            }
            let line = h.line(tick);
            writeln!(out, "{line}").unwrap();
            if rollback.is_some() {
                first.insert(tick, line);
            }
        }
        if let Some((depth, period)) = rollback {
            let spare = if recycle && ring.len() > depth as usize {
                ring.pop_front().and_then(retired)
            } else {
                None
            };
            ring.push_back(pb.capture_recycled(spare).expect("capture"));
            while ring.len() > depth as usize + 1 {
                ring.pop_front();
            }
            if tick > 0 && tick % period == 0 && ring.len() == depth as usize + 1 {
                let back = ring.front().unwrap().clone();
                pb.load(&back).expect("load");
                rollbacks += 1;
                while pb.cursor() < tick {
                    if audio_rerun {
                        let was = pb.cursor();
                        pb.step();
                        let got = drain0(&mut pb, &mut abuf);
                        if let Some(want) = tick_audio.get(&was) {
                            rerun_audio_ticks += 1;
                            if want.len() != got.len() {
                                rerun_audio_len_differ += 1;
                            }
                            if *want != got {
                                rerun_audio_differ += 1;
                                if rerun_audio_differ <= 10 {
                                    let first = want.iter().zip(&got).position(|(a, b)| a != b);
                                    // Is it the same sound shifted? The lag
                                    // (in stereo frames) that lines it up best.
                                    let best = (-64i64..=64)
                                        .map(|lag| {
                                            let mut err = 0u64;
                                            let mut n = 0u64;
                                            for i in 0..want.len() as i64 / 2 {
                                                let j = i + lag;
                                                if j >= 0 && j < got.len() as i64 / 2 {
                                                    err += (want[i as usize * 2] as i64 - got[j as usize * 2] as i64).unsigned_abs();
                                                    n += 1;
                                                }
                                            }
                                            (err / n.max(1), lag)
                                        })
                                        .min()
                                        .unwrap();
                                    let maxdiff = want.iter().zip(&got).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0);
                                    println!(
                                        "re-run sound differs at tick {was}: {} vs {} samples, first different sample {first:?}, max diff {maxdiff}, best lag {} frames (mean err {}), want {:?} got {:?}",
                                        want.len(),
                                        got.len(),
                                        best.1,
                                        best.0,
                                        &want[..8.min(want.len())],
                                        &got[..8.min(got.len())]
                                    );
                                }
                            }
                        }
                    } else {
                        pb.step_muted();
                    }
                    rerun_ticks += 1;
                    let at = pb.cursor();
                    if let Some(want) = first.get(&at) {
                        let got = hash_now(&mut pb).line(at);
                        if &got != want {
                            rerun_mismatch += 1;
                            if rerun_mismatch <= 5 {
                                println!("rollback re-run differs at tick {at}");
                            }
                        }
                    }
                }
                // Re-capture the re-run ticks, as a session's re-run does.
                ring.clear();
                let spare = if recycle { retired(back) } else { None };
                ring.push_back(pb.capture_recycled(spare).expect("capture"));
            }
            first.retain(|&t, _| t + depth + 1 >= tick);
        }
        MUSIC_TICK.store(tick + 1, std::sync::atomic::Ordering::Relaxed);
        if tick >= total {
            break;
        }
        if let Some(energy) = audio_energy.as_mut() {
            // REPLAY_AUDIO: what each console hands the host to play,
            // as its mean square per 60 ticks.
            if !pb.step() {
                break;
            }
            for seat in 0..2 {
                let mut side = pb.side(seat);
                loop {
                    let total = side.drain_audio(&mut audio_buf);
                    let got = total.min(audio_buf.len() / 2);
                    for v in &audio_buf[..got * 2] {
                        energy.1[seat] += (*v as f64) * (*v as f64);
                    }
                    energy.2[seat] += got as u64;
                    if total <= audio_buf.len() / 2 {
                        break;
                    }
                }
            }
            if (tick + 1) % 60 == 0 {
                use std::io::Write as _;
                let ms = |i: usize| energy.1[i] / (energy.2[i].max(1) as f64 * 2.0);
                writeln!(energy.0, "{},{:.0},{:.0}", tick + 1, ms(0), ms(1)).unwrap();
                energy.1 = [0.0; 2];
                energy.2 = [0; 2];
            }
        } else if let Some(check) = stretch_check.as_mut() {
            if !pb.step() {
                break;
            }
            let own = drain0(&mut pb, &mut abuf);
            check.tick(&mut *pb.side(0), &own);
        } else if let Some((played, dir)) = stretch_wav.as_mut() {
            // The match's speed over its time, each held 10 s: native,
            // then a little slow, and so on.
            // REPLAY_SPEEDS=1,0.5,2: these instead.
            let speeds: Vec<f64> = match std::env::var("REPLAY_SPEEDS") {
                Ok(list) => list.split(',').map(|v| v.parse().expect("REPLAY_SPEEDS")).collect(),
                Err(_) => vec![1.0, 0.97, 1.0, 0.985, 1.0, 0.94, 1.0, 0.8, 1.0, 1.05],
            };
            let speed = speeds[(tick / 600) as usize % speeds.len()];
            played.out.set_speed(speed);
            if !pb.step() {
                break;
            }
            let at = played.frames.len();
            let n = played.out.available();
            let stretch = played.out.stretch();
            played.frames.resize(at + n * 2, 0);
            played.out.read(&mut played.frames[at..]);
            played.ticks.push_str(&format!("{tick},{speed},{n},{stretch}\n"));
            if tick + 1 == total {
                std::fs::create_dir_all(&dir).unwrap();
                write_wav(&dir.join("stretched.wav"), played.out.sample_rate().round() as u32, &played.frames);
                std::fs::write(dir.join("ticks.csv"), &played.ticks).unwrap();
            }
        } else if sustain_check {
            let t0 = std::time::Instant::now();
            let have = pb.side(0).capture_sustain(&mut kit);
            let ns = t0.elapsed().as_nanos();
            sus_cap_ns += ns;
            sus_cap_max = sus_cap_max.max(ns);
            if !pb.step() {
                break;
            }
            let got = drain0(&mut pb, &mut abuf);
            if have && !got.is_empty() {
                let k = kit.as_mut().unwrap();
                let mut played = vec![0i16; got.len()];
                k.render(&mut played);
                let same = got.iter().zip(&played).take_while(|(a, b)| a == b).count() / 2;
                sus_ticks += 1;
                sus_match_sum += same as u64;
                if same * 2 == got.len() {
                    sus_exact += 1;
                }
                if sustain_wav.is_some() {
                    let rate = k.rate();
                    wav_plain.extend_from_slice(&got);
                    let secs = wav_gaps.len() as f64 / 2.0 / rate;
                    if secs >= next_gap_at {
                        // A gap here: the chip plays on for its length,
                        // then the real sound (this tick's) crossfades in
                        // over 4 ms of it.
                        let ms = [30.0, 60.0, 120.0, 250.0, 500.0][gap_i % 5];
                        gap_i += 1;
                        next_gap_at += 2.0;
                        // The gap starts where the last tick's sound
                        // ended, which is where the kit (captured then)
                        // starts: it has played this tick's length
                        // already, and plays on for the rest of the gap.
                        let fill = ((ms / 1000.0 * rate) as usize).saturating_sub(played.len() / 2);
                        wav_gaps.extend_from_slice(&played);
                        let mut on = vec![0i16; fill * 2];
                        k.render(&mut on);
                        wav_gaps.extend_from_slice(&on);
                        // Then this tick's real sound, late, crossfading
                        // in over 4 ms of the chip.
                        let fade = ((0.004 * rate) as usize).min(got.len() / 2);
                        let mut tail = vec![0i16; fade * 2];
                        k.render(&mut tail);
                        for i in 0..fade {
                            let g = (i + 1) as f64 / fade as f64;
                            for c in 0..2 {
                                let v = got[i * 2 + c] as f64 * g + tail[i * 2 + c] as f64 * (1.0 - g);
                                wav_gaps.push(v.round() as i16);
                            }
                        }
                        wav_gaps.extend_from_slice(&got[fade * 2..]);
                    } else {
                        wav_gaps.extend_from_slice(&got);
                    }
                }
            }
        } else if audio_rerun {
            if !pb.step() {
                break;
            }
            let got = drain0(&mut pb, &mut abuf);
            tick_audio.insert(tick, got);
            tick_audio.retain(|&t, _| t + 64 >= tick);
        } else if !pb.step_muted() {
            break;
        }
        take_split_views(&mut split);
    }
    out.flush().unwrap();
    if recycle {
        println!(
            "recycle: {recycled_same} recycled captures equal a fresh export, {recycled_differ} differ ({recycled_masked_same} of them only in what the hashes mask)"
        );
    }
    if let Some(check) = &stretch_check {
        check.report();
    }
    if sustain_check {
        println!(
            "sustain: {sus_ticks} ticks, {sus_exact} played on exactly as the console did, {:.1} ms matched on average; capture {:.1} us mean, {:.1} us max",
            sus_match_sum as f64 / sus_ticks.max(1) as f64 / 32.728,
            sus_cap_ns as f64 / sus_ticks.max(1) as f64 / 1000.0,
            sus_cap_max as f64 / 1000.0
        );
        if let Some(dir) = &sustain_wav {
            std::fs::create_dir_all(dir).unwrap();
            let rate = kit.as_ref().map(|k| k.rate()).unwrap_or(32728.5) as u32;
            write_wav(&dir.join("plain.wav"), rate, &wav_plain);
            write_wav(&dir.join("extend_notes.wav"), rate, &wav_gaps);
        }
    }
    if split_check {
        take_split_views(&mut split);
        for seat in 0..2 {
            let only: Vec<String> = reported[seat]
                .iter()
                .filter(|(f, _)| !reported[1 - seat].contains_key(f))
                .map(|(f, t)| format!("{f:#x}@{t}"))
                .collect();
            println!("frames only console {seat} reported: {} {:?}", only.len(), &only[..only.len().min(40)]);
        }
        // Frames both consoles saw, on different ticks: stretches where
        // the pair ran out of step (P2's tick minus P1's).
        let mut stretches: Vec<(u32, u32, i64, u32)> = Vec::new();
        for (f, &t0) in &reported[0] {
            let Some(&t1) = reported[1].get(f) else { continue };
            let d = t1 as i64 - t0 as i64;
            if d == 0 {
                continue;
            }
            match stretches.last_mut() {
                Some(last) if last.2 == d && t0 <= last.1 + 120 => {
                    last.1 = t0;
                    last.3 += 1;
                }
                _ => stretches.push((t0, t0, d, 1)),
            }
        }
        println!(
            "frames seen on different ticks: {} in {} stretches (from tick, to tick, P2 minus P1, frames): {:?}",
            stretches.iter().map(|s| s.3).sum::<u32>(),
            stretches.len(),
            &stretches[..stretches.len().min(40)]
        );
        // Per minute of ticks: frames out of step and the widest gap.
        let mut per_minute: std::collections::BTreeMap<u32, (u32, i64)> = Default::default();
        for s in &stretches {
            let e = per_minute.entry(s.0 / 3600).or_default();
            e.0 += s.3;
            e.1 = e.1.max(s.2.abs());
        }
        println!("out of step per minute (minute: frames, widest): {per_minute:?}");
        println!(
            "split check: {} frames compared, {} differed, {} unmatched, {} pending, {} reported twice; first {}; one console alone {}",
            split.compared,
            split.differed,
            split.unmatched,
            split.pending(),
            split.duplicates,
            match split.first {
                Some(s) => format!("at tick {}, round {} frame {} ({:#x})", s.tick, s.round(), s.frame_in_round(), s.frame),
                None => "none".to_string(),
            },
            match split.one_sided {
                Some(o) => format!(
                    "from tick {}, round {} frame {} (console {})",
                    o.tick,
                    o.round(),
                    o.frame_in_round(),
                    o.seat
                ),
                None => "never".to_string(),
            }
        );
    }
    if music {
        // Pair each console's events in order: round starts and music
        // starts, aid 0 against aid 1.
        let ev = MUSIC_EVENTS.lock().unwrap();
        for what in ["round", "outcome", "music", "api", "api-mgr-differs", "prep", "slot", "r4-is-slot"] {
            let of = |aid: u8| ev.iter().filter(|e| e.1 == aid && e.2 == what).map(|e| (e.0, e.3)).collect::<Vec<_>>();
            let (a, b) = (of(0), of(1));
            println!("{what}: aid 0 {} events, aid 1 {}", a.len(), b.len());
            for i in 0..a.len().max(b.len()) {
                let (x, y) = (a.get(i), b.get(i));
                let d = match (x, y) {
                    (Some(x), Some(y)) => format!("{:+}", y.0 as i64 - x.0 as i64),
                    _ => "-".into(),
                };
                println!("  {what} {i}: aid 0 {x:?} aid 1 {y:?} diff {d}");
            }
        }
    }
    if std::env::var_os("REPLAY_HP").is_some() {
        let ev = HP_EVENTS.lock().unwrap();
        let of = |aid: u8| ev.iter().filter(|e| e.1 == aid).map(|e| (e.0, e.2)).collect::<Vec<_>>();
        let (a, b) = (of(0), of(1));
        println!("hp: aid 0 {} changes, aid 1 {}", a.len(), b.len());
        let fmt = |v: u64| format!("s0 lane {} hp {} | s1 lane {} hp {}", (v >> 48) & 0xff, (v >> 32) & 0xffff, (v >> 16) & 0xff, v & 0xffff);
        let mut shown = 0;
        for i in 0..a.len().max(b.len()) {
            let (x, y) = (a.get(i), b.get(i));
            if x.map(|x| x.1) != y.map(|y| y.1) {
                println!("  first difference at change {i}:");
                for j in i.saturating_sub(3)..(i + 6).min(a.len().max(b.len())) {
                    println!("    {j}: aid 0 {:?} | aid 1 {:?}", a.get(j).map(|x| (x.0, fmt(x.1))), b.get(j).map(|y| (y.0, fmt(y.1))));
                }
                shown += 1;
                break;
            }
        }
        if shown == 0 {
            println!("  the two consoles saw the same lanes and HP throughout");
        }
        // Every battle step, in order: both RNGs and the two sides.
        {
            let st = STEP_EVENTS.lock().unwrap();
            let of = |aid: u8| st.iter().filter(|e| e.1 == aid).map(|e| (e.0, e.2, e.3)).collect::<Vec<_>>();
            let (sa, sb) = (of(0), of(1));
            println!("steps: aid 0 {}, aid 1 {}", sa.len(), sb.len());
            if let Ok(path) = std::env::var("REPLAY_STEPS") {
                let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
                for e in st.iter() {
                    writeln!(f, "{},{},{:08x},{:08x},{:08x},{:x},{:016x}", e.0, e.1, e.2[0], e.2[1], e.2[2], e.2[3], e.3).unwrap();
                }
            }
            let mut first = [None, None];
            for i in 0..sa.len().min(sb.len()) {
                if first[0].is_none() && sa[i].1 != sb[i].1 {
                    first[0] = Some(i);
                }
                if first[1].is_none() && sa[i].2 != sb[i].2 {
                    first[1] = Some(i);
                }
            }
            println!("  first step with different RNGs {:?}, different lanes/HP {:?}", first[0], first[1]);
            if let Some(i) = first[0] {
                for j in i.saturating_sub(4)..(i + 4).min(sa.len().min(sb.len())) {
                    println!("    {j}: aid 0 t{} rng {:08x?} {} | aid 1 t{} rng {:08x?} {}", sa[j].0, sa[j].1, fmt(sa[j].2), sb[j].0, sb[j].1, fmt(sb[j].2));
                }
            }
        }
        // HP alone (lanes move between samples), changes compared in order.
        let hp_only = |v: &Vec<(u32, u64)>| {
            let mut out: Vec<(u32, u64)> = Vec::new();
            for &(t, x) in v {
                let h = x & 0x0000_ffff_0000_ffff;
                if out.last().map(|l| l.1) != Some(h) {
                    out.push((t, h));
                }
            }
            out
        };
        let (ha, hb) = (hp_only(&a), hp_only(&b));
        println!("hp only: aid 0 {} changes, aid 1 {}", ha.len(), hb.len());
        for i in 0..ha.len().max(hb.len()) {
            if ha.get(i).map(|x| x.1) != hb.get(i).map(|y| y.1) {
                for j in i.saturating_sub(4)..(i + 6).min(ha.len().max(hb.len())) {
                    println!("    {j}: aid 0 {:?} | aid 1 {:?}", ha.get(j).map(|x| (x.0, fmt(x.1))), hb.get(j).map(|y| (y.0, fmt(y.1))));
                }
                break;
            }
        }
        if let (Some(x), Some(y)) = (a.last(), b.last()) {
            println!("  last: aid 0 {} {} | aid 1 {} {}", x.0, fmt(x.1), y.0, fmt(y.1));
        }
    }
    let ticks = pb.cursor();
    let secs = start.elapsed().as_secs_f64();
    println!(
        "{ticks} ticks in {secs:.1} s ({:.2} ms/tick, hashing {:.2} ms/tick)",
        secs * 1000.0 / ticks.max(1) as f64,
        hash_time.as_secs_f64() * 1000.0 / ticks.max(1) as f64
    );
    if let Some((d, k)) = rollback {
        println!("rollback {d}/{k}: {rollbacks} rollbacks, {rerun_ticks} re-run ticks, {rerun_mismatch} re-run ticks differ");
        if audio_rerun {
            println!(
                "re-run sound: {rerun_audio_ticks} ticks compared, {rerun_audio_differ} differ ({rerun_audio_len_differ} in length)"
            );
        }
        if rerun_mismatch > 0 {
            std::process::exit(2);
        }
    }
}

// ------------------------------------------------------------ diff

struct HashFile {
    names: Vec<String>,
    rows: std::collections::BTreeMap<u32, Vec<String>>,
}

fn read_hash_file(path: &str) -> HashFile {
    let f = std::fs::File::open(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut names = Vec::new();
    let mut rows = std::collections::BTreeMap::new();
    for line in std::io::BufReader::new(f).lines() {
        let line = line.unwrap();
        if let Some(rest) = line.strip_prefix("# tick ") {
            names = std::iter::once("tick".to_string())
                .chain(rest.split(' ').map(str::to_string))
                .collect();
        } else if !line.starts_with('#') && !line.is_empty() {
            let fields: Vec<String> = line.split(' ').map(str::to_string).collect();
            rows.insert(fields[0].parse().unwrap(), fields);
        }
    }
    HashFile { names, rows }
}

fn diff(args: &[String]) {
    let ignore: Vec<String> = args
        .iter()
        .position(|a| a == "--ignore")
        .map(|i| args[i + 1].split(',').map(str::to_string).collect())
        .unwrap_or_default();
    let (a, b) = (read_hash_file(&args[0]), read_hash_file(&args[1]));
    // Columns compared: by name, both files' sections, minus the ignored
    // (matched with or without the console prefix).
    let ignored = |name: &str| {
        ignore
            .iter()
            .any(|i| name == i || name.split_once('.').is_some_and(|(_, rest)| rest == i))
    };
    let section_cols = |f: &HashFile| -> Vec<String> {
        f.names.iter().filter(|n| n.starts_with("c0.") || n.starts_with("c1.")).cloned().collect()
    };
    let (sa, sb) = (section_cols(&a), section_cols(&b));
    let compare: Vec<String> = if ignore.is_empty() {
        ["c0", "c1", "link"].iter().map(|s| s.to_string()).chain(sa.iter().cloned()).collect()
    } else {
        std::iter::once("link".to_string())
            .chain(sa.iter().filter(|n| !ignored(n)).cloned())
            .collect()
    };
    let missing: Vec<&String> = compare.iter().filter(|n| n.as_str() != "link" && !sb.contains(n) && !["c0", "c1"].contains(&n.as_str())).collect();
    if !missing.is_empty() {
        println!("columns only in the first file: {missing:?}");
    }
    let extra: Vec<&String> = sb.iter().filter(|n| !sa.contains(n)).collect();
    if !extra.is_empty() {
        println!("columns only in the second file: {extra:?}");
    }
    let col = |f: &HashFile, name: &str| f.names.iter().position(|n| n == name);
    let mut first = None;
    let mut differing = 0usize;
    let mut compared = 0usize;
    for (tick, ra) in &a.rows {
        let Some(rb) = b.rows.get(tick) else { continue };
        compared += 1;
        let bad: Vec<&String> = compare
            .iter()
            .filter(|n| match (col(&a, n), col(&b, n)) {
                (Some(i), Some(j)) => ra[i] != rb[j],
                _ => false,
            })
            .collect();
        if !bad.is_empty() {
            differing += 1;
            if first.is_none() {
                let sections: Vec<&String> = bad.iter().filter(|n| n.contains('.')).copied().collect();
                first = Some((*tick, sections, bad.iter().filter(|n| !n.contains('.')).count()));
            }
        }
    }
    let only_a = a.rows.keys().filter(|t| !b.rows.contains_key(t)).count();
    let only_b = b.rows.keys().filter(|t| !a.rows.contains_key(t)).count();
    let partial = args.iter().any(|a| a == "--partial");
    match first {
        None if only_a > 0 && !partial => {
            println!(
                "INCOMPLETE: the {compared} ticks both have are the same, but {only_a} ticks of the first are missing from the second (--partial accepts that)"
            );
            std::process::exit(1);
        }
        None => println!(
            "SAME: {compared} ticks compared{}{}",
            if only_a > 0 { format!(", {only_a} ticks only in the first") } else { String::new() },
            if only_b > 0 { format!(", {only_b} ticks only in the second") } else { String::new() }
        ),
        Some((tick, sections, _)) => {
            println!(
                "DIFFER: first at tick {tick}, sections {:?}; {differing} of {compared} ticks differ",
                sections
            );
            std::process::exit(1);
        }
    }
}

/// `play --viewer`: the recording through the replay viewer's own pair
/// (`ReplaySet::playback`, stepped by `Replay::step`, which captures every
/// tick into the rewind ring and keyframes into the store), its exported
/// state hashed per tick like the linear pass. With `--rollback D/K`,
/// every K ticks it seeks D ticks back the viewer's way
/// (`Replay::seek_step`, which lands on a rewind-ring capture) and steps
/// on again, checking each re-run tick against the first pass.
#[allow(clippy::too_many_arguments)]
fn play_viewer(
    set: &sango_match::ReplaySet,
    out_path: &str,
    header: &str,
    sim: u32,
    every: u32,
    to: u32,
    rollback: Option<(u32, u32)>,
) {
    let t = std::time::Instant::now();
    let mut replay = set.playback().expect("viewer boot");
    println!("viewer pair primed in {:.1?}", t.elapsed());
    let mut out = std::io::BufWriter::new(std::fs::File::create(out_path).expect("out"));
    writeln!(out, "# replay_hashes 1").unwrap();
    writeln!(out, "# {header}").unwrap();
    writeln!(out, "# sim {sim:#x} viewer").unwrap();
    let hash_now = |replay: &mut sango_match::Replay| -> TickHashes {
        hash_export(replay.export_state().expect("export").expect("an exportable state")).expect("hash")
    };
    let total = replay.len().min(to);
    let ctrl = sango_match::seek::SeekController::new();
    let mut first: std::collections::HashMap<u32, String> = Default::default();
    let (mut seeks, mut misses, mut rerun_ticks, mut rerun_mismatch) = (0u32, 0u32, 0u32, 0u32);
    let mut wrote_names = false;
    let start = std::time::Instant::now();
    loop {
        let tick = replay.cursor();
        if tick % every == 0 || tick == total {
            let h = hash_now(&mut replay);
            if !wrote_names {
                writeln!(out, "# {}", h.names()).unwrap();
                wrote_names = true;
            }
            let line = h.line(tick);
            writeln!(out, "{line}").unwrap();
            if rollback.is_some() {
                first.insert(tick, line);
            }
        }
        if let Some((depth, period)) = rollback {
            if tick >= depth && tick > 0 && tick % period == 0 {
                ctrl.request(tick - depth, false);
                while replay.seek_step(&ctrl, u32::MAX, &mut |_| {}, &mut |_| {}, &mut || {}) == sango_match::SeekStep::Working {}
                seeks += 1;
                if replay.cursor() != tick - depth {
                    misses += 1;
                }
                while replay.cursor() < tick && replay.step() {
                    rerun_ticks += 1;
                    let at = replay.cursor();
                    if let Some(want) = first.get(&at) {
                        if hash_now(&mut replay).line(at) != *want {
                            rerun_mismatch += 1;
                            if rerun_mismatch <= 5 {
                                println!("viewer re-run differs at tick {at}");
                            }
                        }
                    }
                }
            }
            first.retain(|&t, _| t + depth + 1 >= tick);
        }
        if tick >= total || !replay.step() {
            break;
        }
    }
    out.flush().unwrap();
    println!("viewer: {total} ticks in {:.1?}", start.elapsed());
    if let Some((d, k)) = rollback {
        println!(
            "rollback {d}/{k} (viewer seeks): {seeks} seeks, {misses} landed elsewhere, {rerun_ticks} re-run ticks, {rerun_mismatch} re-run ticks differ"
        );
    }
}

/// `--stats`: the match's results from the pair that walked and from the
/// one that landed on the viewer's first state, at the same time.
fn compare_stats(set: &sango_match::ReplaySet, out_path: &str) {
    let (walked, landed) = std::thread::scope(|scope| {
        let walked = scope.spawn(|| {
            set.analyze(&mut |_, _, _| {}, &std::sync::atomic::AtomicBool::new(false))
                .expect("analyze")
        });
        let landed = scope.spawn(|| {
            let _viewer = set.playback().expect("viewer boot");
            let mut pass = set.stats_reusing_playback().expect("stats pass");
            while pass.step(4096).expect("stats pass") {}
            pass.finish().expect("a finished pass")
        });
        (walked.join().unwrap(), landed.join().unwrap())
    });
    let bytes = |s: &sango_match::analysis::MatchStats| {
        let mut b = Vec::new();
        s.write(&mut b).unwrap();
        b
    };
    for (name, s) in [("walked", &walked), ("landed", &landed)] {
        println!(
            "{name}: {} HP points, {} + {} card uses, rounds {:?}",
            s.hp.len(),
            s.chip_uses[0].len(),
            s.chip_uses[1].len(),
            s.rounds.iter().map(|r| (r.start, r.outcome)).collect::<Vec<_>>()
        );
    }
    std::fs::write(out_path, bytes(&walked)).expect("out");
    if bytes(&walked) != bytes(&landed) {
        println!("the results DIFFER");
        std::process::exit(1);
    }
    println!("the same results both ways");
}

fn main() {
    // Self-test against the reference vectors.
    assert_eq!(xxh64(b""), 0xEF46_DB37_51D8_E999);
    assert_eq!(xxh64(b"abc"), 0x44BC_2CF5_AD77_0999);
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("play") => play(&args[1..]),
        Some("diff") => diff(&args[1..]),
        Some("info") => {
            for path in &args[1..] {
                match sango_replay::Replay::decode(std::fs::File::open(path).expect("open")) {
                    Ok(r) => println!("{}", describe(path, &r)),
                    Err(e) => println!("{path}: {e}"),
                }
            }
        }
        _ => {
            eprintln!("usage: replay_hashes play|diff|info ... (see the file's docs)");
            std::process::exit(64);
        }
    }
}
