//! Fabricate a Star Force 3 match recording: two seeded bots play a
//! pair booted the way a recording is replayed (the game's backend ->
//! `ReplaySet` -> a linear pass whose input rows grow as the bots pick
//! them), and the rows are written out as a `.sangoreplay` that
//! `replay_hashes` (or the app) plays back into the same match.
//!
//!     sf3_bot_replay <rom0.nds> <rom1.nds> <save0> <save1> <out.sangoreplay>
//!                    [--ticks N] [--seed S] [--match TYPE,SUBTYPE] [--stats]
//!
//! Clean carts only (no Mod or Patch). The recording's sim version is
//! the build's current one for seat 0's game. The bots read only the
//! telemetry the viewer's pair has (Custom Screen open per seat, gauge
//! full) and otherwise act at random from a fixed seed: walking,
//! buster taps and charges, card use (A), shield (R), X / Y (Noise
//! Change, Final Transformation where the save has them), the mic, and
//! stylus taps and drags; on the Custom Screen they tap and drag over the
//! touch screen and press around, then confirm with the buttons. Outside
//! a battle they press A now and then (result screens, rematch).

use std::sync::Arc;

use sango_match::{keys, HostInput};

/// splitmix64 (a `Cell`, so it can feed a `&mut self` call's arguments).
struct Rng(std::cell::Cell<u64>);

impl Rng {
    fn next(&self) -> u64 {
        self.0.set(self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15));
        let mut z = self.0.get();
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&self, n: u64) -> u64 {
        self.next() % n
    }

    fn chance(&self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

struct Bot {
    rng: Rng,
    queue: std::collections::VecDeque<HostInput>,
    /// Ticks spent on the current Custom Screen.
    custom_for: u32,
}

fn press(k: u32) -> HostInput {
    HostInput { keys: k, touch: None }
}

const RELEASE: HostInput = HostInput { keys: 0, touch: None };

impl Bot {
    fn new(seed: u64) -> Self {
        Bot {
            rng: Rng(std::cell::Cell::new(seed)),
            queue: Default::default(),
            custom_for: 0,
        }
    }

    fn tap(&mut self, k: u32, hold: u32, gap: u32) {
        for _ in 0..hold {
            self.queue.push_back(press(k));
        }
        for _ in 0..gap {
            self.queue.push_back(RELEASE);
        }
    }

    fn stylus_tap(&mut self) {
        let (x, y) = (self.rng.below(256) as u16, self.rng.below(192) as u16);
        let hold = 2 + self.rng.below(6) as u32;
        for _ in 0..hold {
            self.queue.push_back(HostInput { keys: 0, touch: Some((x, y)) });
        }
        self.tap(0, 0, 3 + self.rng.below(5) as u32);
    }

    fn stylus_drag(&mut self) {
        let (x, y) = (self.rng.below(256) as i32, self.rng.below(192) as i32);
        let (tx, ty) = (self.rng.below(256) as i32, self.rng.below(192) as i32);
        let steps = 6 + self.rng.below(20) as i32;
        for i in 0..=steps {
            let px = x + (tx - x) * i / steps;
            let py = y + (ty - y) * i / steps;
            self.queue.push_back(HostInput {
                keys: 0,
                touch: Some((px.clamp(0, 255) as u16, py.clamp(0, 191) as u16)),
            });
        }
        self.tap(0, 0, 4);
    }

    /// The next input, given this seat's Custom Screen state.
    fn next(&mut self, in_battle: bool, custom_open: bool, gauge_full: bool) -> HostInput {
        if custom_open {
            self.custom_for += 1;
        } else {
            self.custom_for = 0;
        }
        if let Some(i) = self.queue.pop_front() {
            return i;
        }
        if custom_open {
            // Fiddle a while, then confirm the way headless_match does
            // (take a card, over to OK, press it). The Wi-Fi Custom
            // Screen timer closes it anyway after 120 s.
            if self.custom_for < 40 || self.rng.chance(45) {
                match self.rng.below(10) {
                    0..=3 => self.stylus_tap(),
                    4 => self.stylus_drag(),
                    5 => self.tap(keys::A, 3, 6),
                    6 => self.tap(keys::B, 3, 6),
                    7 => {
                        let d = [keys::LEFT, keys::RIGHT, keys::UP, keys::DOWN][self.rng.below(4) as usize];
                        self.tap(d, 3, 5)
                    }
                    8 => self.tap(keys::L, 3, 6),
                    _ => self.tap(0, 0, 10),
                }
            } else {
                self.tap(keys::A, 4, 6);
                for _ in 0..3 {
                    self.tap(keys::RIGHT, 4, 6);
                }
                self.tap(keys::UP, 4, 6);
                self.tap(keys::A, 4, 6);
            }
        } else if in_battle {
            if gauge_full && self.rng.chance(30) {
                self.tap(keys::L, 4, 20);
            } else {
                match self.rng.below(20) {
                    0..=3 => {
                        let d = if self.rng.chance(50) { keys::LEFT } else { keys::RIGHT };
                        self.tap(d, 2 + self.rng.below(12) as u32, 2)
                    }
                    4..=7 => self.tap(keys::A, 3, 8 + self.rng.below(20) as u32),
                    8..=9 => self.tap(keys::B, 3, 4),
                    10 => self.tap(keys::B, 30 + self.rng.below(90) as u32, 4),
                    11 => self.tap(keys::R, 4 + self.rng.below(20) as u32, 6),
                    12 => self.tap(keys::X, 3, 10),
                    13 => self.tap(keys::Y, 3, 10),
                    14 => self.stylus_tap(),
                    15 => self.stylus_drag(),
                    16 => self.tap(keys::MIC, 10 + self.rng.below(30) as u32, 4),
                    17 => self.tap(keys::UP | keys::A, 3, 6),
                    _ => self.tap(0, 0, 5 + self.rng.below(30) as u32),
                }
            }
        } else if self.rng.chance(8) {
            self.tap(keys::A, 3, 10);
        } else {
            self.tap(0, 0, 5);
        }
        self.queue.pop_front().unwrap_or(RELEASE)
    }
}

fn game_of(rom: &[u8]) -> sango_gamesupport::GameRef {
    sango_gamesupport_sf3::FAMILIES
        .iter()
        .flat_map(|f| f.games.iter())
        .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
        .copied()
        .expect("not a registered Star Force 3 cart")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // SF3_SIM15=1: sim 15 (the Settings > Netplay toggle) instead of 14.
    sango_gamesupport_sf3::pvp::set_long_slices(std::env::var_os("SF3_SIM15").is_some());
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let ticks: u32 = flag("--ticks").map(|v| v.parse().unwrap()).unwrap_or(6600);
    let seed: u64 = flag("--seed").map(|v| v.parse().unwrap()).unwrap_or(1);
    let match_type = flag("--match")
        .map(|v| {
            let (a, b) = v.split_once(',').unwrap();
            (a.parse::<u32>().unwrap(), b.parse::<u32>().unwrap())
        })
        .unwrap_or((1, 1));
    let roms = [std::fs::read(&args[0]).expect("rom0"), std::fs::read(&args[1]).expect("rom1")];
    let roms_again = roms.clone();
    let saves = [std::fs::read(&args[2]).expect("save0"), std::fs::read(&args[3]).expect("save1")];
    let out_path = &args[4];
    let games = [game_of(&roms[0]), game_of(&roms[1])];
    for (i, s) in saves.iter().enumerate() {
        if let Err(e) = (games[i].parse_save_fn)(s) {
            println!("save {i}: NOT recognized by its game: {e}");
        }
    }

    let sim = games[0].pvp.sim_version();
    let side = |p: usize| sango_replay::metadata::Side {
        nickname: format!("bot{p}"),
        game_info: Some(sango_replay::metadata::GameInfo {
            rom_family: games[p].family.id.to_string(),
            rom_variant: games[p].variant as u32,
            patch: None,
            sim_version: sim,
            mods: vec![],
        }),
        reveal_setup: false,
        firmware_color: None,
    };
    let metadata = sango_replay::Metadata {
        ts: 1_790_000_000_000,
        link_code: format!("bot-seed-{seed}"),
        p1_side: Some(side(0)),
        p2_side: Some(side(1)),
        match_type: match_type.0,
        match_subtype: match_type.1,
    };
    let mut rng_seed = [0u8; 16];
    rng_seed[..8].copy_from_slice(&seed.to_le_bytes());
    rng_seed[8..].copy_from_slice(b"sangobot");
    let header = sango_replay::Replay {
        is_complete: true,
        metadata: metadata.clone(),
        local_player_index: 0,
        rng_seed,
        srams: saves.clone(),
        inputs: vec![],
    };
    let rows = Arc::new(sango_match::ReplayInputs::growing(vec![]));
    let engine =
        sango_session::replay::EngineReplay::with_rows(games, roms, &header, Some(rows.clone())).expect("engine");
    println!("sim {:#x}, match {match_type:?}, seed {seed}", engine.config.sim_version);
    let set = engine.backend.open_replay(engine.config).expect("open");
    let t = std::time::Instant::now();
    let mut pb = set.linear_observed(None, true).expect("boot");
    println!("primed in {:.1?}", t.elapsed());

    let mut writer = sango_replay::Writer::new(
        std::fs::File::create(out_path).expect("out"),
        sango_replay::VERSION,
        0,
        metadata,
        rng_seed,
        [&saves[0], &saves[1]],
    )
    .expect("writer");
    let mut bots = [Bot::new(seed.wrapping_mul(2) + 1), Bot::new(seed.wrapping_mul(2) + 2)];
    let (mut battle_ticks, mut custom_ticks, mut touches) = (0u32, [0u32; 2], 0u32);
    let mut was_battle = false;
    let mut last_reading: Option<u32> = None;
    for tick in 0..ticks {
        let custom = pb.players_in_custom_screen();
        let gauge = pb.custom_gauge_full();
        // The viewer's pair only reports the Custom Screens and the
        // gauge, not whether a round is running: count a battle as on
        // while either was seen in the last 1200 ticks (the gauge fills
        // well within that), which only steers the bots' habits.
        if custom != [false; 2] || gauge {
            last_reading = Some(tick);
        }
        let in_battle = last_reading.is_some_and(|t| tick - t < 1200) || tick < 1200;
        if in_battle != was_battle {
            println!("tick {tick}: {}", if in_battle { "battle" } else { "no battle reading for 1200 ticks" });
            was_battle = in_battle;
        }
        battle_ticks += in_battle as u32;
        let row = [0, 1].map(|p| {
            custom_ticks[p] += custom[p] as u32;
            bots[p].next(in_battle, custom[p], gauge)
        });
        touches += row.iter().filter(|i| i.touch.is_some()).count() as u32;
        rows.extend([row]);
        writer
            .write_input(row.map(|i| sango_replay::stream::Input {
                keys: i.keys as u16,
                touch: i.touch.map(|(x, y)| (x as u8, y as u8)),
            }))
            .unwrap();
        assert!(pb.step_muted());
    }
    rows.finish();
    writer.finish().unwrap();
    println!(
        "{ticks} ticks in {:.1?}: {battle_ticks} in battle, Custom Screen open {custom_ticks:?}, {touches} stylus rows",
        t.elapsed()
    );
    if args.iter().any(|a| a == "--stats") {
        stats(out_path, games, roms_again);
    }
}

/// The recording's match statistics, as the app's replay list folds
/// them (a separate re-simulation of the file just written).
fn stats(path: &str, games: [sango_gamesupport::GameRef; 2], roms: [Vec<u8>; 2]) {
    let replay = sango_replay::Replay::decode(std::fs::File::open(path).unwrap()).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let stats = sango_session::replay::analyze(games, roms, &replay, &mut |_, _, _| {}, &cancel).expect("analyze");
    println!(
        "stats: {} rounds {:?}, card uses {} / {}, {} Custom Screens, {} HP points",
        stats.rounds.len(),
        stats.rounds,
        stats.chip_uses[0].len(),
        stats.chip_uses[1].len(),
        stats.custom.len(),
        stats.hp.len()
    );
}
