//! Mega Man Star Force 3.
//!
//! Two versions, Red Joker and Black Ace, in the US and in Japan
//! (Ryuusei no Rockman 3). US Red Joker's route from power-on to a Wave
//! Battle was mapped first; the other builds are ports of the same walk
//! (see `pvp::priming`'s layouts).
//!
//! Netplay runs on melonDS: two emulated DSes talking over emulated
//! local wireless, with the pair as
//! the rollback unit. The game runs its real DS Wireless Play protocol,
//! so a Wave Battle behaves exactly as it does on hardware.

pub use sango_gamesupport_sf3_dataview as dataview;
#[cfg(feature = "ui")]
pub use sango_gamesupport_sf3_ui as ui;

pub mod pvp;
pub mod spectator;

use sango_gamesupport::{Family, Game, Region};

/// The project owner's Red Joker "New save" templates, shared by US and
/// JP: the clean 100% save (the default), then his sample builds.
static RED_JOKER_T: sango_gamesupport::SaveTemplates = std::sync::LazyLock::new(|| {
    vec![
        ("", parse_save_red_joker(include_bytes!("saves/red_joker.sav")).unwrap()),
        (
            "Gemini Whistle 5x BushidoX [f-00.xyz]",
            parse_save_red_joker(include_bytes!("saves/red_joker_gemini.sav")).unwrap(),
        ),
        (
            "Rogue Atomic Blazers Grassburn [f-00.xyz]",
            parse_save_red_joker(include_bytes!("saves/red_joker_rogue.sav")).unwrap(),
        ),
        (
            "Taurus CardRevive Panel Bug Dreadlock [f-00.xyz]",
            parse_save_red_joker(include_bytes!("saves/red_joker_taurus.sav")).unwrap(),
        ),
        (
            "Virgo Panel Format Bushido [f-00.xyz]",
            parse_save_red_joker(include_bytes!("saves/red_joker_virgo.sav")).unwrap(),
        ),
    ]
});

/// The project owner's Black Ace "New save" template, shared by US and JP.
static BLACK_ACE_T: sango_gamesupport::SaveTemplates = std::sync::LazyLock::new(|| {
    vec![("", parse_save_black_ace(include_bytes!("saves/black_ace.sav")).unwrap())]
});

/// What the WaveBattle menu offers, as two modes of two subtypes each:
/// mode 0 Practice, mode 1 Battle; subtype 0 one match, subtype 1 best
/// of three. That is the menu's own row order, row = mode * 2 + subtype
/// (see [`pvp::priming`]).
const MATCH_TYPES: &[usize] = &[2, 2];

/// The melonDS engine over each cart's priming walk.
static ENGINE_PVP_CRRE_00: sango_backend_melonds::DsBackend = sango_backend_melonds::DsBackend::new(&pvp::US_RJ);
static ENGINE_PVP_CRBE_00: sango_backend_melonds::DsBackend = sango_backend_melonds::DsBackend::new(&pvp::US_BA);
static ENGINE_PVP_CRRJ_01: sango_backend_melonds::DsBackend = sango_backend_melonds::DsBackend::new(&pvp::JP_RJ);
static ENGINE_PVP_CRBJ_01: sango_backend_melonds::DsBackend = sango_backend_melonds::DsBackend::new(&pvp::JP_BA);

/// A dump is recognized by the build tag at the head of the flash. The
/// tag names the version, not the region, so the other version's dump is
/// turned away here and either region's dump of this one is accepted.
fn parse_save_of(
    data: &[u8],
    version: dataview::save::Version,
) -> Result<sango_gamesupport::BoxedSave, sango_gamesupport::Error> {
    let save = dataview::save::Save::new(data)?;
    if save.version() != version {
        return Err(sango_gamesupport::Error::IncompatibleSave);
    }
    Ok(sango_gamesupport_common_dataview::wrap_save(Box::new(save)))
}

fn parse_save_red_joker(data: &[u8]) -> Result<sango_gamesupport::BoxedSave, sango_gamesupport::Error> {
    parse_save_of(data, dataview::save::Version::RedJoker)
}

fn parse_save_black_ace(data: &[u8]) -> Result<sango_gamesupport::BoxedSave, sango_gamesupport::Error> {
    parse_save_of(data, dataview::save::Version::BlackAce)
}

/// Mega Man Star Force 3: Red Joker, US.
pub static SF3_RJ_US: Game = Game {
    family: &SF3_FAMILY,
    variant: 0,
    rom_code: b"CRRE",
    revision: 0x00,
    crc32: 0x8714_a7f5,
    rom_size: 0x0200_0000,
    region: Region::US,

    parse_save_fn: parse_save_red_joker,
    // Everything comes off the cart image itself.
    load_rom_assets_fn: Some(|rom, _wram, _charset, display| {
        sango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new_with(&dataview::rom::CRRE_00, rom.to_vec(), display)))
    }),

    pvp: &ENGINE_PVP_CRRE_00,
    save_templates: Some(&RED_JOKER_T),
    logo_image: None,
};

/// Mega Man Star Force 3: Black Ace, US.
pub static SF3_BA_US: Game = Game {
    family: &SF3_FAMILY,
    variant: 1,
    rom_code: b"CRBE",
    revision: 0x00,
    crc32: 0x76b7_6dc6,
    rom_size: 0x0200_0000,
    region: Region::US,

    parse_save_fn: parse_save_black_ace,
    load_rom_assets_fn: Some(|rom, _wram, _charset, display| {
        sango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new_with(&dataview::rom::CRBE_00, rom.to_vec(), display)))
    }),

    pvp: &ENGINE_PVP_CRBE_00,
    save_templates: Some(&BLACK_ACE_T),
    logo_image: None,
};

/// Ryuusei no Rockman 3: Red Joker, Japan (Rev 1). Its own family, as
/// with the other JP releases: netplay compatibility is family-scoped.
/// The cart's text is Japanese (see `dataview::rom::CRRJ_01`).
pub static RNR3_RJ: Game = Game {
    family: &RNR3_FAMILY,
    variant: 0,
    rom_code: b"CRRJ",
    revision: 0x01,
    crc32: 0xfa95_c5a4,
    rom_size: 0x0200_0000,
    region: Region::JP,

    parse_save_fn: parse_save_red_joker,
    load_rom_assets_fn: Some(|rom, _wram, _charset, display| {
        sango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new_with(&dataview::rom::CRRJ_01, rom.to_vec(), display)))
    }),

    pvp: &ENGINE_PVP_CRRJ_01,
    save_templates: Some(&RED_JOKER_T),
    logo_image: None,
};

/// Ryuusei no Rockman 3: Black Ace, Japan (Rev 1).
pub static RNR3_BA: Game = Game {
    family: &RNR3_FAMILY,
    variant: 1,
    rom_code: b"CRBJ",
    revision: 0x01,
    crc32: 0xb1e3_225d,
    rom_size: 0x0200_0000,
    region: Region::JP,

    parse_save_fn: parse_save_black_ace,
    load_rom_assets_fn: Some(|rom, _wram, _charset, display| {
        sango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new_with(&dataview::rom::CRBJ_01, rom.to_vec(), display)))
    }),

    pvp: &ENGINE_PVP_CRBJ_01,
    save_templates: Some(&BLACK_ACE_T),
    logo_image: None,
};

// Both retail regions offer the same four match types. Their localized
// labels are shared, while each region's title remains its own.
macro_rules! family_translations {
    ($family:literal, $japanese:expr) => {
        &[
            ("en-US", include_str!(concat!("../locales/en-US/", $family, ".ftl"))),
            ("ja-JP", $japanese),
            ("zh-CN", include_str!("../locales/zh-CN/match.ftl")),
            ("zh-TW", include_str!("../locales/zh-TW/match.ftl")),
            ("de-DE", include_str!("../locales/de-DE/match.ftl")),
            ("es-419", include_str!("../locales/es-419/match.ftl")),
            ("fr-FR", include_str!("../locales/fr-FR/match.ftl")),
            ("nl-NL", include_str!("../locales/nl-NL/match.ftl")),
            ("pt-BR", include_str!("../locales/pt-BR/match.ftl")),
            ("ru-RU", include_str!("../locales/ru-RU/match.ftl")),
            ("vi-VN", include_str!("../locales/vi-VN/match.ftl")),
        ]
    };
}

pub static SF3_FAMILY: Family = Family {
    id: "sf3",
    games: &[&SF3_RJ_US, &SF3_BA_US],
    match_types: MATCH_TYPES,
    players_colored_by_seat: false,
    translations: family_translations!("sf3", include_str!("../locales/ja-JP/match.ftl")),
};

pub static RNR3_FAMILY: Family = Family {
    id: "rnr3",
    games: &[&RNR3_RJ, &RNR3_BA],
    match_types: MATCH_TYPES,
    players_colored_by_seat: false,
    translations: family_translations!(
        "rnr3",
        concat!(include_str!("../locales/ja-JP/rnr3.ftl"), include_str!("../locales/ja-JP/match.ftl"))
    ),
};

/// Every game family this crate provides.
pub static FAMILIES: &[&Family] = &[&SF3_FAMILY, &RNR3_FAMILY];
