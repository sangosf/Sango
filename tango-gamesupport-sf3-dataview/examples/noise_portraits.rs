//! Writes the art the relay's link pages use (`sango-spectate-server/tools/
//! portraits.sh`), from an SF3 cart: the pictures come from the user's own
//! ROM and stay off every repo (the output folder is gitignored and is
//! copied to the server by `deploy/deploy.sh --portraits`).
//!
//!     noise_portraits <out dir> <rom.nds>...
//!
//! The first ROM that is a supported SF3 cart is used (this art is the
//! same in every version). It writes:
//!
//! - `<form>.png`: every Noise form's portrait (the Spectate tab's
//!   match-box art) at 2x (80x96), nearest neighbour, for the page: none,
//!   libra, corvus, cancer, gemini, ophiuca, cygnus, taurus, virgo, crown,
//!   wolf, rogue.
//! - `banner-parts.json`: the embed banner's pieces at 1x, as the relay
//!   puts them together (`banner.mjs`): the portraits (40x48), the HP
//!   box's cells in its normal palette (caps, blank, digits 0-9 and its
//!   shadow: `HudArt::hp_box`'s, and the "?" for an HP not known yet), and the "VS" banner (the battle
//!   banners' bar ends, bar and letters, as the turn banner is made).
//!   Each picture is `{w, h, rgba}`, `rgba` as hex.

use tango_gamesupport_sf3_dataview::rom::{hud_art, noise_portraits, HudArt, Picture};

const NAMES: [&str; 12] = [
    "none", "libra", "corvus", "cancer", "gemini", "ophiuca", "cygnus", "taurus", "virgo", "crown", "wolf", "rogue",
];
const SCALE: u32 = 2;

fn json(p: &Picture) -> String {
    let hex: String = p.as_raw().iter().map(|b| format!("{b:02x}")).collect();
    format!("{{\"w\":{},\"h\":{},\"rgba\":\"{hex}\"}}", p.width(), p.height())
}

/// "VS" on the battle banners' orange bar: left end, bar, V, S, bar,
/// right end (glyphs 8 px apart, as `banner_row` lays them), 48x17: the
/// two ends a pixel lower than the rest, as the project owner's sketch
/// has them.
fn vs_banner(art: &HudArt) -> Picture {
    let letter = |c: u8| 3 + (c - b'A') as usize;
    let parts = [0, 1, letter(b'V'), letter(b'S'), 1, 2];
    let mut out = image::RgbaImage::new(8 * parts.len() as u32, 17);
    for (i, &g) in parts.iter().enumerate() {
        let end = i == 0 || i == parts.len() - 1;
        image::imageops::overlay(&mut out, &art.banner[g], 8 * i as i64, end as i64);
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((out, roms)) = args.split_first().filter(|(_, roms)| !roms.is_empty()) else {
        eprintln!("usage: noise_portraits <out dir> <rom.nds>...");
        std::process::exit(2);
    };
    let out = std::path::Path::new(out);
    for rom_path in roms {
        let Ok(rom) = std::fs::read(rom_path) else { continue };
        let (Some(portraits), Some(art)) = (noise_portraits(&rom), hud_art(&rom)) else { continue };
        std::fs::create_dir_all(out).expect("create the output folder");
        let mut written = 0;
        let mut faces = Vec::new();
        for (name, portrait) in NAMES.iter().zip(&portraits) {
            let Some(p) = portrait else {
                eprintln!("{name}: no portrait in this cart");
                faces.push("null".to_string());
                continue;
            };
            let big = image::imageops::resize(p, p.width() * SCALE, p.height() * SCALE, image::imageops::FilterType::Nearest);
            let path = out.join(format!("{name}.png"));
            big.save(&path).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
            faces.push(json(p));
            written += 1;
        }
        let hp = &art.hp[0];
        let list = |ps: &[Picture]| ps.iter().map(json).collect::<Vec<_>>().join(",");
        let parts = format!(
            "{{\"portraits\":[{}],\"hp\":{{\"left\":{},\"right\":{},\"blank\":{},\"digits\":[{}],\"shadow\":[{}],\"question\":{}}},\"vs\":{}}}\n",
            faces.join(","),
            json(&hp.left),
            json(&hp.right),
            json(&hp.blank),
            list(&hp.digits),
            list(&hp.shadow),
            json(&hp.question),
            json(&vs_banner(&art)),
        );
        let path = out.join("banner-parts.json");
        std::fs::write(&path, parts).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        println!("{written} portraits and the banner parts from {rom_path} in {}", out.display());
        return;
    }
    eprintln!("none of these is a supported SF3 cart");
    std::process::exit(1);
}
