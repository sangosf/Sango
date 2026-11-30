//! Writes every Noise form's portrait (the Spectate tab's match-box art,
//! 0 No Noise ... 11 Rogue) from an SF3 cart as PNGs, for the relay's
//! link pages (`sango-spectate-server/tools/portraits.sh`). The pictures
//! come from the user's own ROM and stay off every repo: the output
//! folder is gitignored and is copied to the server by
//! `deploy/deploy.sh --portraits`.
//!
//!     noise_portraits <out dir> <rom.nds>...
//!
//! The first ROM that is a supported SF3 cart is used (the forms' art is
//! the same in every version). Each portrait is written at 2x (80x96),
//! nearest neighbour, as `<form>.png`: none, libra, corvus, cancer,
//! gemini, ophiuca, cygnus, taurus, virgo, crown, wolf, rogue.

const NAMES: [&str; 12] = [
    "none", "libra", "corvus", "cancer", "gemini", "ophiuca", "cygnus", "taurus", "virgo", "crown", "wolf", "rogue",
];
const SCALE: u32 = 2;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((out, roms)) = args.split_first().filter(|(_, roms)| !roms.is_empty()) else {
        eprintln!("usage: noise_portraits <out dir> <rom.nds>...");
        std::process::exit(2);
    };
    let out = std::path::Path::new(out);
    for rom_path in roms {
        let Ok(rom) = std::fs::read(rom_path) else { continue };
        let Some(portraits) = tango_gamesupport_sf3_dataview::rom::noise_portraits(&rom) else { continue };
        std::fs::create_dir_all(out).expect("create the output folder");
        let mut written = 0;
        for (name, portrait) in NAMES.iter().zip(&portraits) {
            let Some(p) = portrait else {
                eprintln!("{name}: no portrait in this cart");
                continue;
            };
            let big = image::imageops::resize(p, p.width() * SCALE, p.height() * SCALE, image::imageops::FilterType::Nearest);
            let path = out.join(format!("{name}.png"));
            big.save(&path).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
            written += 1;
        }
        println!("{written} portraits from {rom_path} in {}", out.display());
        return;
    }
    eprintln!("none of these is a supported SF3 cart");
    std::process::exit(1);
}
