//! One-off: Mr. Hertz (the Hertzes saved) and Noise Frags at the game's
//! cap in a save's DATA01, nothing else touched.
//!
//!     max_key_items <in.sav> <out.sav>

use tango_gamesupport_common_dataview::save::Save as _;
use tango_gamesupport_sf3_dataview::save::{Save, MAX_KEY_ITEM_COUNT, MR_HERTZ, NOISE_FRAG};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output] = &args[..] else {
        eprintln!("usage: max_key_items <in.sav> <out.sav>");
        std::process::exit(2);
    };
    let mut save = Save::open(&std::fs::read(input).unwrap(), 0).unwrap();
    for n in [MR_HERTZ, NOISE_FRAG] {
        eprintln!("item {n}: {} -> {MAX_KEY_ITEM_COUNT}", save.key_item_count(n));
        save.set_key_item_count(n, MAX_KEY_ITEM_COUNT);
    }
    std::fs::write(output, save.to_sram_dump()).unwrap();
}
