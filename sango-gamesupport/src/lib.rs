//! The single `Game` abstraction every game-specific crate plugs into.
//!
//! A [`Game`] is one ROM revision Tango supports, bundling *all* of its
//! per-game information in one place:
//!
//! - ROM identity (`family`/`variant`, `rom_code`/`revision`, `crc32`,
//!   `region`) — formerly the `tango-gamedb` crate.
//! - The save/ROM parsers (`parse_save_fn` / `load_rom_assets_fn`).
//! - The emulator backend ([`sango_match::Backend`]).
//! - The app-facing presentation bits (`save_templates`, `logo_image`,
//!   `background`).
//!
//! What the two versions of a family share sits on the [`Family`]
//! instead — its `match_types` and `players_colored_by_seat`. The family is
//! what the app's pickers offer and what its per-family memories are keyed
//! by, so a property that cannot
//! differ between Gregar and Falzar is stated once, where it is asked
//! for.
//!
//! Each `sango-gamesupport-<game>` crate builds the `&'static Game`
//! registrations for its ROM revisions out of its own `dataview` and
//! `pvp` submodules. The application collects those statics into a
//! single registry slice and drives lookup through [`detect`],
//! [`find_by_family_and_variant`], and [`find_by_rom_info`]. That registry
//! is the only place that needs editing to enable a game.
//!
//! Game identity is by `&'static` pointer: each registration is a unique
//! static, so two `&'static Game` referring to the same registration hash
//! and compare equal and everything else compares distinct. (`Game` is
//! deliberately neither `Clone` nor `Copy` so a registration can't be
//! moved off its static and lose its identity.)

use std::sync::LazyLock;
pub mod save;
pub use save::{PreparedSave, Validation};

/// Region a ROM revision targets.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Region {
    US,
    JP,
}

#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// The dump failed to parse as this game's save format. The concrete
    /// error type is the private gamesupport layer's; boxed here because
    /// the app only displays it.
    #[error("{0}")]
    Save(Box<dyn std::error::Error + Send + Sync>),

    /// `parse_save` was given a save for a different region/variant than
    /// this game.
    #[error("save is not compatible with this game")]
    IncompatibleSave,
}

/// A parsed save, as [`Game::parse_save`] hands it out. Implemented
/// only by the private gamesupport layer — the full view surface behind
/// it is private knowledge; the app clones it, serializes it, and hands
/// it back to the editor when the host enables UI support.
pub trait SaveData: std::any::Any + Send + Sync {
    /// Serialize back to a cartridge SRAM dump.
    fn to_sram_dump(&self) -> Vec<u8>;
    /// Recompute the save's checksum. Needed after cloning a bundled
    /// template into a fresh save file — the template's checksum
    /// predates the clone.
    fn rebuild_checksum(&mut self);
    fn clone_box(&self) -> BoxedSave;
    fn validate(&self, assets: &dyn AssetsData) -> Box<dyn Validation>;
    /// Serialize a repaired clone, preserving the staged save and its checksum.
    fn snapshot_sram(&self) -> Vec<u8> {
        let mut snapshot = self.clone_box();
        snapshot.rebuild_checksum();
        snapshot.to_sram_dump()
    }
    /// The files the dump holds, whether each one reads. One for a game
    /// with a single save file.
    fn files(&self) -> Vec<bool> {
        vec![true]
    }
    /// Which of [`files`](Self::files) this save shows and plays.
    fn selected_file(&self) -> usize {
        0
    }
    /// Show and play another file of the same dump. False, and nothing
    /// changes, when that file doesn't read.
    fn select_file(&mut self, file: usize) -> bool {
        file == 0
    }
    /// The dump as loaded, with `file` erased. None when it can't be
    /// (one file only, or that file doesn't read).
    fn erase_file(&self, _file: usize) -> Option<Vec<u8>> {
        None
    }
    /// Whether this save's files can be copied into `dst`'s (same game
    /// and version, any region).
    fn can_copy_into(&self, _dst: &dyn SaveData) -> bool {
        false
    }
    /// `dst`'s dump as loaded, with `dst_file` replaced by this dump's
    /// `file` as loaded. None when that can't be done.
    fn copy_file_into(&self, _file: usize, _dst: &dyn SaveData, _dst_file: usize) -> Option<Vec<u8>> {
        None
    }
    /// Whether [`converted`](Self::converted) gives anything, cheaply.
    fn can_convert(&self) -> bool {
        false
    }

    /// Which picture the save picker draws before `file` of this dump
    /// (Star Force 3: the Battle Card with the most copies in the
    /// equipped folder, whose picture the ROM scan keeps). `cards`: the
    /// card data the picture is drawn from when that is the picked Mod
    /// and Patches' (as the game's crate built it), so the card picked
    /// is one of theirs; None for the clean cart's. None for a game with
    /// no such picture, or a file that doesn't read.
    fn picker_icon_id(&self, _file: usize, _cards: Option<&(dyn std::any::Any + Send + Sync)>) -> Option<u32> {
        None
    }

    /// The dump made the family's other variant's (Star Force 3: Red
    /// Joker to Black Ace and back), as a new dump. None when the game
    /// has no such conversion. `keep_version_cards`: the running Mod or
    /// Patches let either version's cards be used, so the cards that
    /// belong to one version stay as they are.
    fn converted(&self, _keep_version_cards: bool) -> Option<Vec<u8>> {
        None
    }
}

/// Parsed ROM assets, as [`Game::load_rom_assets`] hands them out.
/// Purely opaque: only the private gamesupport layer reads them.
pub trait AssetsData: std::any::Any + Send + Sync {}

/// Bundled save templates for a game. Each entry is a
/// `(template_name, save)` pair; the empty-string name is the default
/// template. Lazily parsed from `include_bytes!` blobs on first access.
pub type SaveTemplates = LazyLock<Vec<(&'static str, BoxedSave)>>;

/// Lazily-decoded bundled image (logo). The `include_bytes!` blob is held
/// in `.rodata`; the decode runs on first access.
pub type LazyImage = LazyLock<image::DynamicImage>;

/// Boxed opaque save the parsers hand back.
pub type BoxedSave = Box<dyn SaveData>;
/// Boxed opaque ROM assets the parsers hand back.
pub type BoxedAssets = Box<dyn AssetsData>;

// The save-editor embedding API, feature-gated so the base crate stays
// a pure detection/registry surface. Deliberately shape-oblivious: the
// trait speaks opaque envelopes; the private gamesupport UI layer
// implements it.
#[cfg(feature = "ui")]
pub mod save_editor;
#[cfg(feature = "ui")]
pub use save_editor::{
    BuildWarnings, ChipDisplay, LoadedSave, LoadedSavePayload, OpaqueBuildWarnings, SaveEditor, SaveEditorEvent,
    SaveEditorMessage, SaveEditorState,
};

/// One ROM revision Tango supports, with all of its per-game info.
///
/// Built as a `&'static` in the owning `sango-gamesupport-<game>` crate.
/// See the module docs for the identity contract.
pub struct Game {
    /// The [`Family`] this game is a variant of — the back half of the
    /// families-own-their-games link, so anything holding a [`GameRef`]
    /// can reach its siblings (the other color version) without a
    /// registry to search. Its id is region-specific (`rnr3` JP vs
    /// `sf3` US).
    pub family: &'static Family,
    /// Which variant of [`family`](Self::family) this is, e.g. 0 for
    /// Gregar and 1 for Falzar.
    pub variant: u8,
    /// 4-byte ROM code (e.g. `b"BR5E"`) and mask-ROM revision.
    pub rom_code: &'static [u8; 4],
    pub revision: u8,
    /// CRC32 of the full clean ROM, used to validate a detected dump.
    pub crc32: u32,
    /// Size in bytes of the full clean ROM image. A dump trimmed below
    /// this is grown back with 0xff before the CRC32 check — see
    /// [`detect`].
    pub rom_size: usize,
    pub region: Region,

    /// Parse a cartridge SRAM dump into a save, validating that the dump
    /// matches this game (region/variant). Errors on a mismatch.
    ///
    /// Required even for a netplay-only game: this is how a dump is
    /// recognized as belonging to this game, which is what makes it
    /// selectable in the save picker before a match. A game with no
    /// save *model* still validates the dump and hands back an opaque
    /// save that only round-trips its bytes.
    pub parse_save_fn: fn(&[u8]) -> Result<BoxedSave, Error>,
    /// Build the ROM Assets for this game. `charset` overrides the
    /// per-game default character set; pass `None` for the default.
    /// `None` when this game has no save/ROM model. Takes the ROM by
    /// value, so a parser that wants an owned image makes no copy of it.
    pub load_rom_assets_fn:
        Option<fn(rom: Vec<u8>, wram: &[u8], charset: Option<&[&str]>, display: AssetDisplay) -> BoxedAssets>,
    /// How this game starts a match, plays on its own, and replays a
    /// recording — all on whatever emulator it runs, which nothing
    /// outside the game's own crate ever learns. Also how this build
    /// simulates it ([`sim_version`](sango_match::Backend::sim_version)),
    /// which used to be a field on the family: the number describes the
    /// engine support, so it belongs to the engine support.
    pub pvp: &'static (dyn sango_match::Backend + Send + Sync),

    /// Bundled save templates, lazily parsed on first access. `None`
    /// when this game has no save model to template.
    pub save_templates: Option<&'static SaveTemplates>,
    /// Logo for the game, decoded on first access.
    pub logo_image: Option<&'static LazyImage>,
}

impl Game {
    pub fn family_and_variant(&self) -> (&'static str, u8) {
        (self.family.id, self.variant)
    }

    pub fn rom_code_and_revision(&self) -> (&'static [u8; 4], u8) {
        (self.rom_code, self.revision)
    }

    pub fn crc32(&self) -> u32 {
        self.crc32
    }

    pub fn rom_size(&self) -> usize {
        self.rom_size
    }

    pub fn region(&self) -> Region {
        self.region
    }

    pub fn parse_save(&self, sram: &[u8]) -> Result<BoxedSave, Error> {
        (self.parse_save_fn)(sram)
    }

    pub fn load_rom_assets(
        &self,
        rom: Vec<u8>,
        wram: &[u8],
        charset: Option<&[&str]>,
        display: AssetDisplay,
    ) -> Option<BoxedAssets> {
        Some((self.load_rom_assets_fn?)(rom, wram, charset, display))
    }

    /// Whether this game models its save beyond identifying it — false
    /// for netplay-only games, which have no templates or ROM assets
    /// behind the dump they accept (their save editor is the shared
    /// empty one).
    pub fn has_save_model(&self) -> bool {
        self.load_rom_assets_fn.is_some()
    }
}

// Identity by static address: each registration is a unique `&'static`,
// so the same registration hashes/compares equal and distinct ones don't.
impl PartialEq for Game {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Eq for Game {}
impl std::hash::Hash for Game {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self as *const Game).hash(state);
    }
}
impl std::fmt::Debug for Game {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Game")
            .field("family_and_variant", &self.family_and_variant())
            .finish()
    }
}

/// A reference to a registered game. Cheap to copy and used as a map key.
pub type GameRef = &'static Game;

/// A game family — a region/title grouping (e.g. `"sf3"` / `"rnr3"`) that
/// owns its variant [`Game`]s and its localized strings. Each
/// `sango-gamesupport-<game>` crate exports its families as `FAMILIES`;
/// the app aggregates those into the single registry and the game-name
/// localizer, so games and their translations stay together and are
/// enabled by one feature.
pub struct Family {
    /// Family id, e.g. `"sf3"` / `"rnr3"`. Equal to the `family` field of
    /// every game in [`games`](Self::games).
    pub id: &'static str,
    /// The variants in this family (its `Game` registrations).
    pub games: &'static [GameRef],
    /// Length-per-mode list. Entry `i` is how many subtypes mode `i` has —
    /// e.g. `[1, 1]` for two modes with one subtype each. Drives the match-type pick_list in the lobby.
    ///
    /// A family property, not a per-version one: the two versions of a
    /// family offer the same modes, and the lobby's picker is offered
    /// against the family.
    pub match_types: &'static [usize],
    /// Whether these games color their players by *seat* rather than by
    /// field half. The BN games put your own navi on the red half
    /// whichever seat you take, so their panels lead with your side;
    /// Battle Chip Challenge instead paints P1 red and P2 blue for both
    /// players, and its panels follow that fixed order.
    pub players_colored_by_seat: bool,
    /// Per-locale Fluent fragments for this family, one `(lang, source)`
    /// entry per locale. Keys are *bare* (`name`, `short`,
    /// `variant-<n>`, `variant-<n>-short`, `match-type-<m>-<s>`,
    /// `save-<template>`) — the family supplies the namespace, so there's
    /// no error-prone `game-<family>` prefix to keep in sync.
    pub translations: &'static [(&'static str, &'static str)],
}

/// Flatten a family slice into the game registry it represents.
pub fn games_of(families: &[&'static Family]) -> Vec<GameRef> {
    families.iter().flat_map(|f| f.games.iter().copied()).collect()
}

pub fn find_by_family_and_variant(games: &[GameRef], family: &str, variant: u8) -> Option<GameRef> {
    games
        .iter()
        .copied()
        .find(|g| g.family_and_variant() == (family, variant))
}

pub fn find_by_rom_info(games: &[GameRef], code: &[u8; 4], revision: u8) -> Option<GameRef> {
    games
        .iter()
        .copied()
        .find(|g| g.rom_code_and_revision() == (code, revision))
}

/// Where a cartridge header keeps the game code and mask-ROM revision
/// (the DS layout; every registered game is a DS one). The CRC32 below
/// is the real gate either way.
const HEADER_LAYOUTS: &[(usize, usize)] = &[(0x0c, 0x1e)];

/// Identify a dump by its header alone, for one [`detect`] turned down:
/// the `code`/`revision` bytes name a registered game but the CRC32
/// doesn't match (a patched, modified or bad dump). A trimmed dump is
/// grown back to the game's size with 0xff, as [`detect`] does.
pub fn detect_by_header(games: &[GameRef], rom: &mut Vec<u8>) -> Option<GameRef> {
    let entry = HEADER_LAYOUTS.iter().find_map(|&(code_at, revision_at)| {
        let code: &[u8; 4] = rom.get(code_at..code_at + 4)?.try_into().ok()?;
        find_by_rom_info(games, code, *rom.get(revision_at)?)
    })?;
    if rom.len() < entry.rom_size() {
        rom.resize(entry.rom_size(), 0xff);
    }
    Some(entry)
}

/// Identify a ROM dump: match the `code`/`revision` header bytes, then
/// confirm the CRC32. Returns `None` if unrecognized or corrupted.
///
/// A dump trimmed below its game's registered [`Game::rom_size`] is
/// recognized too, and grown back in place: a cart reads 0xff past the
/// used image, which is exactly what trimming strips, and the CRC32
/// still gates the result. Either way a `Some` return leaves `rom`
/// holding the full clean image.
pub fn detect(games: &[GameRef], rom: &mut Vec<u8>) -> Option<GameRef> {
    let candidates: Vec<GameRef> = HEADER_LAYOUTS
        .iter()
        .filter_map(|&(code_at, revision_at)| {
            let code: &[u8; 4] = rom.get(code_at..code_at + 4)?.try_into().ok()?;
            find_by_rom_info(games, code, *rom.get(revision_at)?)
        })
        .collect();
    let trimmed_len = rom.len();
    for entry in candidates {
        if trimmed_len < entry.rom_size() {
            rom.resize(entry.rom_size(), 0xff);
        }
        if crc32fast::hash(rom) == entry.crc32() {
            return Some(entry);
        }
        rom.truncate(trimmed_len);
    }
    None
}

/// A kind of card a package adds to the editor (a package's
/// `[[editor.card_types]]`): the cards whose stats entry matches or whose
/// ID it names. As a separate class: with their own color, folder limit
/// and Regular/Tag rules in place of their class's. Otherwise they keep
/// their class and take only the color and attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardType {
    pub name: String,
    /// The card popover's tint, and the folder row's stripe when
    /// [`Self::strip`].
    pub color: Option<[u8; 3]>,
    pub strip: bool,
    /// Whether these are a class of their own (the limits and rules
    /// below), or keep their game class.
    pub separate_class: bool,
    /// How many of these cards one folder may hold. `None`: no limit of
    /// their own.
    pub folder_limit: Option<usize>,
    /// Whether a folder may hold the same card more than once (up to
    /// the folder limit).
    pub copies: bool,
    /// With [`Self::copies`]: how many of one card. `None`: a Standard
    /// card's.
    pub copy_limit: Option<usize>,
    /// Whether one of these may be the folder's Regular card.
    pub regular: bool,
    /// Whether these may be Tag cards.
    pub tag: bool,
    /// Which cards: these IDs, and those whose stats entry's byte
    /// `byte`, ANDed with `mask`, is one of `values` (none when empty).
    pub ids: Vec<u16>,
    pub byte: usize,
    pub mask: u8,
    pub values: Vec<u8>,
    /// Where these sort by Color, in the game's color order: a card of
    /// color `c` sorts at `2c + 1`, so `2c` is just before that color
    /// and `2c + 2` just after it. `None`: just after the cards' own
    /// color.
    pub color_slot: Option<usize>,
    /// Whether these can come up in the Brother Roulette.
    pub brother_roulette: bool,
}

impl CardType {
    /// Whether card `id`, with stats entry `entry`, is of this type.
    pub fn matches(&self, id: u16, entry: &[u8]) -> bool {
        self.ids.contains(&id) || entry.get(self.byte).is_some_and(|b| self.values.contains(&(b & self.mask)))
    }
}

#[cfg(test)]
mod card_type_tests {
    use super::CardType;

    #[test]
    fn a_card_type_matches_one_masked_byte() {
        let t = CardType {
            name: "T".into(),
            color: None,
            strip: false,
            separate_class: true,
            folder_limit: None,
            copies: false,
            copy_limit: None,
            regular: false,
            tag: false,
            ids: vec![7],
            byte: 1,
            mask: 0x03,
            values: vec![2],
            color_slot: None,
            brother_roulette: true,
        };
        assert!(t.matches(1, &[0, 0x02]));
        assert!(t.matches(1, &[0, 0xfe]));
        assert!(!t.matches(1, &[0x02, 0x01]));
        // An entry too short for the byte is no match.
        assert!(!t.matches(1, &[0x02]));
        // A named ID is, whatever its stats.
        assert!(t.matches(7, &[0x02, 0x01]));
        // No values: only the IDs.
        let ids_only = CardType { values: vec![], ..t };
        assert!(!ids_only.matches(1, &[0, 0x02]) && ids_only.matches(7, &[]));
    }
}

/// How a ROM's text is shown in the save viewer/editor, as the packages
/// it runs ask (a Sango Patch's `[display]`). Never changes the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetDisplay {
    /// Show full-width letters, digits and symbols (Ａ, ｂ, １, ＋) and the
    /// wide space as the standard ones, so text written with them reads
    /// and searches as plain text.
    pub standard_letters: bool,
    /// Let a folder of either version hold the other version's
    /// exclusive cards (a package's `[editor] version_exclusive_cards =
    /// false`).
    pub any_version_cards: bool,
    /// Offer the cards the game has but never gives out (a package's
    /// `[editor] unobtainable_cards = true`).
    pub unobtainable_cards: bool,
    /// Card types the packages add (`[[editor.card_types]]`), the first
    /// that matches a card wins.
    pub card_types: Vec<CardType>,
}

impl AssetDisplay {
    /// `text` as this setting shows it.
    pub fn apply(&self, text: String) -> String {
        if !self.standard_letters {
            return text;
        }
        text.chars()
            .map(|c| match c as u32 {
                0xff01..=0xff5e => char::from_u32(c as u32 - 0xff01 + 0x21).unwrap_or(c),
                0x3000 => ' ',
                _ => c,
            })
            .collect()
    }
}

#[cfg(test)]
mod asset_display_tests {
    use super::AssetDisplay;

    #[test]
    fn standard_letters_turns_full_width_forms_plain() {
        let on = AssetDisplay { standard_letters: true, ..Default::default() };
        assert_eq!(on.apply("Ｐ．Ｃａｎｎｏｎ\u{3000}１＋".into()), "P.Cannon 1+");
        // Kana and kanji stay as they are.
        assert_eq!(on.apply("キャノン".into()), "キャノン");
        assert_eq!(AssetDisplay::default().apply("Ｃａｎｎｏｎ".into()), "Ｃａｎｎｏｎ");
    }
}
