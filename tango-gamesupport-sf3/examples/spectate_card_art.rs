//! Export the desktop Spectate card's HUD pieces for the relay, from a local SF3 ROM.
//! The generated file belongs in the relay's gitignored `portraits` directory.

use tango_gamesupport_sf3::{
    dataview::rom::{hud_art, Picture},
    spectator,
};
use tango_match::spectator::HiddenNoise;

fn picture(p: &Picture) -> String {
    use std::fmt::Write;
    let mut rgba = String::with_capacity(p.as_raw().len() * 2);
    for byte in p.as_raw() {
        write!(&mut rgba, "{byte:02x}").unwrap();
    }
    format!("{{\"w\":{},\"h\":{},\"rgba\":\"{rgba}\"}}", p.width(), p.height())
}

fn pictures(ps: &[Picture]) -> String {
    format!("[{}]", ps.iter().map(picture).collect::<Vec<_>>().join(","))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let Some((dir, roms)) = args.split_first().filter(|(_, roms)| !roms.is_empty()) else {
        return Err("usage: spectate_card_art <out dir> <rom.nds>...".into());
    };
    let art = roms
        .iter()
        .filter_map(|path| std::fs::read(path).ok())
        .find_map(|rom| hud_art(&rom))
        .ok_or("none of these is a supported SF3 cart")?;
    let hp = art
        .hp
        .iter()
        .map(|cells| {
            format!(
                "{{\"left\":{},\"right\":{},\"blank\":{},\"digits\":{},\"shadow\":{}}}",
                picture(&cells.left),
                picture(&cells.right),
                picture(&cells.blank),
                pictures(&cells.digits),
                pictures(&cells.shadow),
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let hidden = (0..3)
        .map(|band| {
            let frames: Vec<_> = (0..3)
                .map(|question| spectator::list_hidden_noise(&art, band, HiddenNoise::QuestionMarks, question))
                .collect();
            pictures(&frames)
        })
        .collect::<Vec<_>>()
        .join(",");
    let turns: Vec<_> = std::iter::once(spectator::list_start_banner(&art))
        .chain((1..=99).map(|turn| art.turn_banner(turn)))
        .collect();
    let json = format!(
        "{{\"hp\":[{hp}],\"hidden\":[{hidden}],\"noiseBoxes\":{},\"noiseDigits\":{},\"noiseDecimals\":{},\"noisePercent\":{},\"turns\":{}}}\n",
        pictures(&art.noise_boxes), pictures(&art.noise_digits), pictures(&art.noise_decimals),
        picture(&art.noise_percent), pictures(&turns),
    );
    let dir = std::path::Path::new(dir);
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("live-hud.json"), json)?;
    Ok(())
}
