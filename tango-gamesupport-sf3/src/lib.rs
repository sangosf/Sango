//! Mega Man Star Force 3.
//!
//! Two versions, Red Joker and Black Ace, in the US and in Japan
//! (Ryuusei no Rockman 3). US Red Joker's route from power-on to a Wave
//! Battle was mapped first; the other builds are ports of the same walk
//! (see `pvp::priming`'s layouts).
//!
//! Netplay runs on melonDS the way BN5DS's and EXE OSS's does: two
//! emulated DSes talking over emulated local wireless, with the pair as
//! the rollback unit. The game runs its real DS Wireless Play protocol,
//! so a Wave Battle behaves exactly as it does on hardware.

pub use tango_gamesupport_sf3_dataview as dataview;
#[cfg(feature = "ui")]
pub use tango_gamesupport_sf3_ui as ui;

pub mod pvp;

use tango_gamesupport::{Family, Game, Region};

/// The "New save" templates: one save per version, the same for the US
/// and JP carts (they read the same saves). Dumps of real saves, to be
/// fixed up into proper starting saves later; the editor opens each on
/// the file that reads, and a session plays that one.
static RED_JOKER_T: tango_gamesupport::SaveTemplates = std::sync::LazyLock::new(|| {
    vec![("", parse_save_red_joker(include_bytes!("saves/red_joker.sav")).unwrap())]
});
static BLACK_ACE_T: tango_gamesupport::SaveTemplates = std::sync::LazyLock::new(|| {
    vec![("", parse_save_black_ace(include_bytes!("saves/black_ace.sav")).unwrap())]
});

/// What the WaveBattle menu offers, as two modes of two subtypes each:
/// mode 0 Practice, mode 1 Battle; subtype 0 one match, subtype 1 best
/// of three. That is the menu's own row order, row = mode * 2 + subtype
/// (see [`pvp::priming`]).
const MATCH_TYPES: &[usize] = &[2, 2];

/// The melonDS engine over each cart's priming walk.
static ENGINE_PVP_CRRE_00: tango_backend_melonds::DsBackend = tango_backend_melonds::DsBackend::new(&pvp::US_RJ);
static ENGINE_PVP_CRBE_00: tango_backend_melonds::DsBackend = tango_backend_melonds::DsBackend::new(&pvp::US_BA);
static ENGINE_PVP_CRRJ_01: tango_backend_melonds::DsBackend = tango_backend_melonds::DsBackend::new(&pvp::JP_RJ);
static ENGINE_PVP_CRBJ_01: tango_backend_melonds::DsBackend = tango_backend_melonds::DsBackend::new(&pvp::JP_BA);

/// A dump is recognized by the build tag at the head of the flash. The
/// tag names the version, not the region, so the other version's dump is
/// turned away here and either region's dump of this one is accepted.
fn parse_save_of(
    data: &[u8],
    version: dataview::save::Version,
) -> Result<tango_gamesupport::BoxedSave, tango_gamesupport::Error> {
    let save = dataview::save::Save::new(data)?;
    if save.version() != version {
        return Err(tango_gamesupport::Error::IncompatibleSave);
    }
    Ok(tango_gamesupport_common_dataview::wrap_save(Box::new(save)))
}

fn parse_save_red_joker(data: &[u8]) -> Result<tango_gamesupport::BoxedSave, tango_gamesupport::Error> {
    parse_save_of(data, dataview::save::Version::RedJoker)
}

fn parse_save_black_ace(data: &[u8]) -> Result<tango_gamesupport::BoxedSave, tango_gamesupport::Error> {
    parse_save_of(data, dataview::save::Version::BlackAce)
}

/// Mega Man Star Force 3: Red Joker, US.
pub static SF3_RJ_US: Game = Game {
    family: &SF3_FAMILY,
    variant: 0,
    rom_code: b"CRRE",
    revision: 0x00,
    crc32: 0x35b3_d11c,
    rom_size: 0x0200_0000,
    region: Region::US,

    parse_save_fn: parse_save_red_joker,
    // Everything comes off the cart image itself.
    load_rom_assets_fn: Some(|rom, _wram, _charset| {
        tango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new(
            &dataview::rom::CRRE_00,
            rom.to_vec(),
        )))
    }),

    pvp: &ENGINE_PVP_CRRE_00,
    save_templates: Some(&RED_JOKER_T),
    logo_image: None,
    background: None,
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
    load_rom_assets_fn: Some(|rom, _wram, _charset| {
        tango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new(
            &dataview::rom::CRBE_00,
            rom.to_vec(),
        )))
    }),

    pvp: &ENGINE_PVP_CRBE_00,
    save_templates: Some(&BLACK_ACE_T),
    logo_image: None,
    background: None,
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
    load_rom_assets_fn: Some(|rom, _wram, _charset| {
        tango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new(
            &dataview::rom::CRRJ_01,
            rom.to_vec(),
        )))
    }),

    pvp: &ENGINE_PVP_CRRJ_01,
    save_templates: Some(&RED_JOKER_T),
    logo_image: None,
    background: None,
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
    load_rom_assets_fn: Some(|rom, _wram, _charset| {
        tango_gamesupport_common_dataview::wrap_assets(Box::new(dataview::rom::Assets::new(
            &dataview::rom::CRBJ_01,
            rom.to_vec(),
        )))
    }),

    pvp: &ENGINE_PVP_CRBJ_01,
    save_templates: Some(&BLACK_ACE_T),
    logo_image: None,
    background: None,
};

pub static SF3_FAMILY: Family = Family {
    id: "sf3",
    games: &[&SF3_RJ_US, &SF3_BA_US],
    match_types: MATCH_TYPES,
    players_colored_by_seat: false,
    translations: &[("en-US", include_str!("../locales/en-US/sf3.ftl"))],
};

pub static RNR3_FAMILY: Family = Family {
    id: "rnr3",
    games: &[&RNR3_RJ, &RNR3_BA],
    match_types: MATCH_TYPES,
    players_colored_by_seat: false,
    translations: &[("en-US", include_str!("../locales/en-US/rnr3.ftl"))],
};

/// Every game family this crate provides.
pub static FAMILIES: &[&Family] = &[&SF3_FAMILY, &RNR3_FAMILY];
