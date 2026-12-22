//! Export a recorded SF3 match headlessly through
//! [`sango_replay_renderer::render`], the way the app's replay export
//! does, with one of a few fixed setting sets: for checking that a change
//! to the renderer leaves its output as it was.
//!
//!     export_check <set> <replay.sangoreplay> <rom dir> <out file> [--mods DIR]
//!
//! `<set>` is `mp4` (both consoles stacked at 2x, both mixed, custom
//! screens at 2x, a cut, an overlay) or `raw` (a canvas with an Auto
//! placement, separate tracks, pitch-kept speedup, a cut waiting for the
//! OK) or `gl` (the whole match, one console through OpenGL at 2x
//! resampled to 3x, cuts and pitch-kept speedup). The clean carts in `<rom dir>` get each side's recorded Mod and
//! Patches (built-ins, else `*.sangomod` files in `--mods DIR`). ffmpeg
//! comes from beside the executable or `PATH`.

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
                available.push(
                    sango_mods::package::read(std::fs::File::open(&path).unwrap())
                        .expect("package")
                        .0,
                );
            }
        }
    }
    let stack: Vec<&sango_mods::Package> = mods
        .iter()
        .map(|m| {
            available
                .iter()
                .find(|p| p.manifest.name == m.name && p.manifest.version.to_string() == m.version)
                .unwrap_or_else(|| panic!("package {} {} not found (built-ins, --mods)", m.name, m.version))
        })
        .collect();
    let target = sango_mods::RomTarget::new(*game.rom_code, game.revision);
    let other = |t: sango_mods::RomTarget| carts.get(&(t.code, t.revision)).cloned();
    sango_mods::build(clean, target, &stack, &other)
        .expect("build the cart")
        .rom
}

/// Marks each written frame with its tick and the number of seats placed.
struct Marker;

impl sango_replay_renderer::Overlay for Marker {
    fn draw(
        &mut self,
        tick: u32,
        frame: &mut [u8],
        width: u32,
        height: u32,
        screens: &[&[sango_replay_renderer::Placement]],
    ) {
        let (w, h) = (width as usize, height as usize);
        let x = tick as usize % w.saturating_sub(8).max(1);
        for row in 0..8.min(h) {
            for col in x..(x + 8).min(w) {
                let at = (row * w + col) * 4;
                frame[at..at + 4].copy_from_slice(&[0xff, (tick % 256) as u8, screens.len() as u8 * 80, 0xff]);
            }
        }
    }
}

fn at(screen: usize, s: f32, x: f32, y: f32) -> sango_replay_renderer::Placement {
    sango_replay_renderer::Placement {
        screen,
        transform: [s, 0.0, 0.0, s, x, y],
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let (set, replay_path, rom_dir, out_path) = (&args[0], &args[1], &args[2], &args[3]);
    let mods_dir = flag("--mods");

    let replay = sango_replay::Replay::decode(std::fs::File::open(replay_path).expect("replay")).expect("decode");
    let games = [0u8, 1].map(|p| {
        let gi = replay
            .metadata
            .side(p)
            .and_then(|s| s.game_info.as_ref())
            .expect("game info");
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let clean = clean_roms(rom_dir);
    let roms = [0u8, 1].map(|p| {
        let g = games[p as usize];
        let rom = clean.get(&(*g.rom_code, g.revision)).expect("clean cart").clone();
        let mods = replay
            .metadata
            .side(p)
            .unwrap()
            .game_info
            .as_ref()
            .unwrap()
            .mods
            .clone();
        with_mods(rom, g, &mods, mods_dir.as_deref(), &clean)
    });
    let engine = sango_session::replay::EngineReplay::new(games, roms, &replay).expect("engine");

    use sango_replay_renderer::*;
    let titles = vec!["First".to_string(), "Second".to_string()];
    let clip = match set.as_str() {
        "mp4" => Clip {
            start: 200,
            end: 1100,
            snapshot: None,
            round_marks: vec![600],
        },
        "raw" => Clip {
            start: 300,
            end: 900,
            snapshot: None,
            round_marks: vec![500, 800],
        },
        "gl" => Clip {
            start: 0,
            end: replay.inputs.len() as u32,
            snapshot: None,
            round_marks: vec![1500],
        },
        other => panic!("unknown set {other:?}"),
    };
    let mask: Vec<bool> = match set.as_str() {
        "mp4" | "gl" => vec![true, true],
        _ => vec![true, false, true],
    };
    let request = match set.as_str() {
        "mp4" => Request {
            backend: engine.backend,
            config: engine.config,
            rounds_mask: &mask,
            round_titles: &titles,
            clip: &clip,
            twosided: true,
            audio: ExportAudio::BothMixed,
            seat_names: ["One".into(), "Two".into()],
            swap_sides: false,
            scale: Some(2),
            encoding: Encoding::default(),
            renderer: sango_match::DisplayRenderer::default(),
            canvas: None,
            overlay: Some(Box::new(Marker)),
            custom_screen_speedup: true,
            keep_pitch: false,
            cuts: vec![Cut {
                open: 700,
                from: 750,
                to: 820,
            }],
            ok_hold: None,
        },
        "gl" => Request {
            backend: engine.backend,
            config: engine.config,
            rounds_mask: &mask,
            round_titles: &titles,
            clip: &clip,
            twosided: false,
            audio: ExportAudio::SeparateTracks,
            seat_names: ["One".into(), "Two".into()],
            swap_sides: false,
            scale: Some(3),
            encoding: Encoding {
                quality: Quality::Small,
                speed: Speed::Faster,
                color: ColorMode::Editing,
                sharp_colors: true,
            },
            renderer: sango_match::DisplayRenderer {
                kind: sango_match::DisplayRendererKind::OpenGl,
                scale: 2,
                ..Default::default()
            },
            canvas: None,
            overlay: None,
            custom_screen_speedup: true,
            keep_pitch: true,
            cuts: vec![Cut {
                open: 900,
                from: 950,
                to: 1200,
            }],
            ok_hold: Some(20),
        },
        _ => Request {
            backend: engine.backend,
            config: engine.config,
            rounds_mask: &mask,
            round_titles: &titles,
            clip: &clip,
            twosided: true,
            audio: ExportAudio::SeparateTracks,
            seat_names: ["One".into(), "Two".into()],
            swap_sides: true,
            scale: None,
            encoding: Encoding::default(),
            renderer: sango_match::DisplayRenderer::default(),
            canvas: Some(Canvas {
                width: 640,
                height: 400,
                seats: vec![
                    SeatPlacement::Auto {
                        even: vec![at(0, 1.0, 0.0, 0.0), at(1, 1.0, 0.0, 192.0)],
                        upper: vec![at(0, 1.5, 0.0, 0.0), at(1, 0.5, 0.0, 300.0)],
                        lower: vec![at(1, 1.5, 0.0, 0.0), at(0, 0.5, 0.0, 300.0)],
                    },
                    SeatPlacement::Fixed(vec![at(0, 0.75, 400.0, 0.0), at(1, 0.75, 400.0, 150.0)]),
                ],
                smooth: true,
            }),
            overlay: Some(Box::new(Marker)),
            custom_screen_speedup: true,
            keep_pitch: true,
            cuts: vec![
                Cut {
                    open: 350,
                    from: 380,
                    to: 460,
                },
                Cut {
                    open: 820,
                    from: 840,
                    to: 880,
                },
            ],
            ok_hold: Some(10),
        },
    };
    let canceller = Canceller::new();
    let t = std::time::Instant::now();
    let path = out_path.clone();
    let file = render(
        request,
        move || {
            Ok(std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&path)?)
        },
        &canceller,
        |report| {
            if !matches!(report, Report::Rendering { .. }) {
                println!("{report:?}");
            }
        },
    )
    .expect("render");
    drop(file);
    println!("wrote {out_path} in {:.1?}", t.elapsed());
}
