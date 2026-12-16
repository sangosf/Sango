//! One-off: fill a save's DATA01 the way the project owner asked
//! (2026-11-14): every Noise form's win counter at the cap (9999),
//! and the Card Box at its legit maximum.
//!
//!     max_save <in.sav> <out.sav> <card_order.tsv of the save's version> <the version's .nds>
//!
//! The tsv is the RE notes' `build/<version>/card_order.tsv`, the cart's
//! whole card table. Every card in it goes in the Card Box (the project
//! owner wants the ones outside the Library too): Gigas and the two
//! distribution cards (0x0ce, 0x0cf) 1, the rest 99. Left at 0: the
//! other version's Gigas and the three GX Gigas nothing ever gives
//! (PegasuMgc[GX], LeoKingdm[GX], DragonSky[GX], 0x183-0x185).
//!
//! Abilities: one the Ability Wave can take (a name, a P value under
//! 3000, an effect that does something; the Sango Abilities editor's
//! test) 9, those obtainable only once 1, the rest 0. "Once", by the
//! project owner's rules over each level's sources on The Rockman EXE
//! Zone wiki ("Ability (MMSF3)"): only from Blue or Purple Mystery Waves,
//! a Noise Form battle reward, the story, a Help Quest or a Cipher code,
//! or a P value under 10. A level that a Green or Yellow Mystery Wave,
//! Mr. Hertz's square or the Noise Frag Trader also gives is 9.

use sango_gamesupport_common_dataview::save::Save as _;
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{Save, MAX_NOISE_FORM_WINS, NUM_LISTED_CARDS, NUM_NOISE_FORM_COUNTERS};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output, tsv, nds] = &args[..] else {
        eprintln!("usage: max_save <in.sav> <out.sav> <card_order.tsv> <rom.nds>");
        std::process::exit(2);
    };
    let dump = std::fs::read(input).unwrap();
    let mut save = Save::open(&dump, 0).unwrap();
    // The card and ability counts are signed with the cart's keys.
    assert!(rom::load_check_keys(&std::fs::read(nds).unwrap()), "{nds}: not a supported SF3 cart");

    // Every form's wins (No Noise too) at the game's cap, so every Noise
    // Form reward's win has passed; the total stops at the cap as well.
    for form in 0..NUM_NOISE_FORM_COUNTERS {
        save.set_noise_form_wins(form, MAX_NOISE_FORM_WINS);
    }

    // id -> (class, which version has it: "both", "RJ" or "BA")
    let own = match save.version() {
        sango_gamesupport_sf3_dataview::save::Version::RedJoker => "RJ",
        sango_gamesupport_sf3_dataview::save::Version::BlackAce => "BA",
    };
    let mut library = std::collections::HashMap::new();
    for line in std::fs::read_to_string(tsv).unwrap().lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        let id = usize::from_str_radix(cols[1].trim_start_matches("0x"), 16).unwrap();
        library.insert(id, (cols[4].to_string(), cols[6].to_string()));
    }
    let mut counts = [0usize; 3];
    for card in 1..NUM_LISTED_CARDS {
        let count = match library.get(&card) {
            None => 0,
            _ if (0x183..=0x185).contains(&card) => 0,
            Some((_, game)) if game != "both" && game != own => 0,
            _ if card == 0x0ce || card == 0x0cf => 1,
            Some((class, _)) if class == "Giga" => 1,
            Some(_) => 99,
        };
        save.set_card_count(card, count);
        if count > 0 {
            save.mark_card_obtained(card);
        }
        counts[match count {
            0 => 0,
            1 => 1,
            _ => 2,
        }] += 1;
    }
    eprintln!("cards: {} at 0, {} at 1, {} at 99", counts[0], counts[1], counts[2]);
    eprintln!(
        "wins: forms {:?}",
        (0..12).map(|f| save.noise_form_wins(f)).collect::<Vec<_>>()
    );
    // The Ability Wave test (sf3-ui abilities.rs NO_P_VALUE, DO_NOTHING).
    const NO_P_VALUE: u16 = 3000;
    const DO_NOTHING: [u16; 6] = [0x3874, 0x3877, 0x387a, 0x387d, 0x3880, 0x3883];
    // The levels obtainable only once (see the header), by ID.
    const ONCE: &[u16] = &[
        0x38d9, 0x38e5, // HP+500 450 Cipher, 350 Libra
        0x3800, 0x38c6, // UndrShrt 60 BMW, 5
        0x38c7, 0x38dc, // AirShoes 260 Cipher, 200 Corvus
        0x3894, 0x38dd, // FlotShoe 270 Help Quest, 150 Cygnus
        0x38de, // Reflect 50 Rogue
        0x3804, 0x3896, // SprArmr 900 BMW, 700 Taurus
        0x3897, 0x3898, 0x3899, 0x389a, 0x389b, // NoFlash, NoGravty, NoParlyz, NoFreeze, NoBubble rewards
        0x380b, // FstBarr 60 BMW
        0x380c, 0x389d, // FstAura 600 PMW, 400 Rogue
        0x38da, 0x38e6, // MegCls+1 270 Cipher, 200 Crown
        0x38db, // GigCls+1 400 Cipher
        0x38df, // +X-Shot 45 Cancer
        0x380f, 0x38e0, // +SprdSht 200 BMW, 100 Libra
        0x3810, 0x38e1, // +WoodPnl 220 BMW, 50 Ophiuca
        0x3811, 0x38a2, 0x38e2, // +IcePnl 220 BMW, 210 BMW, 50 Virgo
        0x38e3, // +ParaPnl 70 Gemini
        0x38e4, // +GNulPnl 50 Cygnus
        0x3825, // AutoLock 950 BMW
        0x3826, 0x38a6, // QuckGage 500 BMW, 300 Wolf
        0x38a7, 0x38bd, 0x38d3, // AntiDmg 350 BMW, 330 Help Quest, 250 Cipher
        0x3828, 0x3829, 0x382a, 0x382b, 0x382c, 0x382d, 0x3831, 0x3832, 0x3836, // under 10 P
    ];
    let offsets = match save.version() {
        sango_gamesupport_sf3_dataview::save::Version::RedJoker => &rom::CRRE_00,
        sango_gamesupport_sf3_dataview::save::Version::BlackAce => &rom::CRBE_00,
    };
    let cart = rom::Assets::new(offsets, std::fs::read(nds).unwrap());
    let mut abilities = [0usize; 3];
    for a in cart.abilities() {
        let equippable = a.capacity < NO_P_VALUE && !a.name.is_empty() && !DO_NOTHING.contains(&a.effect);
        let count = match (equippable, ONCE.contains(&a.id)) {
            (false, _) => 0,
            (true, true) => 1,
            (true, false) => 9,
        };
        if ONCE.contains(&a.id) && count == 0 {
            eprintln!("once-only {:#x} {} not equippable", a.id, a.name);
        }
        save.set_ability_count(a.id, count);
        abilities[match count {
            0 => 0,
            1 => 1,
            _ => 2,
        }] += 1;
    }
    for id in ONCE {
        if !cart.abilities().iter().any(|a| a.id == *id) {
            eprintln!("once-only {id:#x} not in the cart's table");
        }
    }
    eprintln!("abilities: {} at 0, {} at 1, {} at 9", abilities[0], abilities[1], abilities[2]);
    std::fs::write(output, save.to_sram_dump()).unwrap();
}
