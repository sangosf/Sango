//! `sango.toml`: what a Mod or Patch is and what it changes.
//!
//! ```toml
//! format = 1
//! kind = "patch"                 # or "mod"
//! name = "sf3_jp_sound"
//! version = "1.0.0"
//! title = "Japanese sounds"
//! description = "..."
//! authors = ["Someone"]
//! netplay = "vanilla"            # "isolated" (default), "vanilla" or "group:NAME", as in Tango
//! games = ["CRRE_00", "CRBE_00"]
//!
//! [[changes]]
//! type = "replace_file"
//! file = "datbin/com/sound_data.sdat"
//! from_rom = { games = ["CRRJ_01", "CRBJ_01"], file = "datbin/com/sound_data.sdat" }
//!
//! [[changes]]
//! type = "edit"
//! file = "overlay/12"
//! offset = 0x1a4
//! original = "00 20 70 47"
//! bytes = "01 20 70 47"
//!
//! [[changes]]
//! type = "bps"
//! patch = "roms/CRBE_00.bps"     # whole-image patch, for big Mods
//! games = ["CRBE_00"]
//! ```
//!
//! Every change names a region (see [`crate::nds::Region`]), never a
//! position in the image, which is what lets changes from different
//! packages land on the same cart as long as they keep out of each
//! other's way. A change's `games` narrows it to some of the package's
//! games; without it, the change applies to all of them.

use crate::nds::Region;
use crate::Error;
use serde::{Deserialize, Serialize};
pub use tango_patch::RomTarget;

pub const FORMAT: u32 = 1;
pub const FILE_NAME: &str = "sango.toml";

/// Mods are the big ones, Patches the small ones. A loadout is at most
/// one Mod with any number of Patches on top.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mod,
    Patch,
}

/// Who a package can netplay against, written exactly as a Tango
/// patch's `netplay`:
///
/// | value | plays against |
/// |---|---|
/// | `"isolated"` | only the same package at the same version (default) |
/// | `"vanilla"` | anyone, picked or not: it doesn't change the match |
/// | `"group:NAME"` | anyone whose packages declare the same group |
///
/// One thing differs from Tango: whatever the value, the opponent must
/// *have* every package this player picked. Each player's PC runs both
/// consoles, so the opponent's PC runs this player's console with this
/// player's packages. A headless match with the JP sound on one seat
/// agrees on both PCs that way; one PC running a console without it
/// desyncs.
pub use tango_patch::Compatibility as Netplay;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub kind: Kind,
    /// Stable identifier; same charset as a Tango patch name.
    pub name: String,
    pub version: semver::Version,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default)]
    pub netplay: Netplay,
    /// The ROM builds this package applies to.
    pub games: Vec<RomTarget>,
    /// Packages (by name, any version) this one refuses to be picked
    /// with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incompatible_with: Vec<String>,
    /// When set, the only packages (by name, any version) this one can
    /// be picked with; anything else alongside it is refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_with: Vec<String>,
    /// A Mod: show the game's version (Red Joker, Black Ace) in the
    /// lobby before the match, in place of the game alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reveal_version: bool,
    #[serde(default)]
    pub changes: Vec<Change>,
    /// How the save viewer/editor shows the data of a ROM running this
    /// package. Leaves the game itself alone.
    #[serde(default, skip_serializing_if = "Display::is_default")]
    pub display: Display,
    /// Rules the save editor follows for a ROM running this package.
    /// Leaves the game itself alone.
    #[serde(default, skip_serializing_if = "Editor::is_default")]
    pub editor: Editor,
    /// How a match gets the package's game started.
    #[serde(default, skip_serializing_if = "Startup::is_default")]
    pub startup: Startup,
}

/// `[startup]`: how a match gets the package's game started.
///
/// ```toml
/// [startup]
/// press = "a"
/// ```
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Startup {
    /// The button that closes a screen the package shows before the
    /// game's own start (a credits picture, say). A match, its replay
    /// and its live view walk the game to the battle by themselves, and
    /// tap this until the game starts. Without it such a screen waits
    /// forever. Playing alone, the player presses it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub press: Option<Button>,
}

impl Startup {
    fn is_default(&self) -> bool {
        *self == Startup::default()
    }
}

/// A console button, as a package names it.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    A,
    B,
    Select,
    Start,
    Right,
    Left,
    Up,
    Down,
    R,
    L,
    X,
    Y,
}

impl Button {
    pub const ALL: [Button; 12] = [
        Button::A,
        Button::B,
        Button::X,
        Button::Y,
        Button::L,
        Button::R,
        Button::Start,
        Button::Select,
        Button::Up,
        Button::Down,
        Button::Left,
        Button::Right,
    ];

    /// Its bit in the DS's own button order.
    pub fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// `[editor]`: rules the save editor follows for a ROM running the
/// package, for a package that changes what the game allows. The game
/// itself is untouched.
///
/// ```toml
/// [editor]
/// version_exclusive_cards = false   # either version's Gigas in any folder
/// unobtainable_cards = true         # the GX cards the game never gives out
///
/// [[editor.card_types]]             # a kind of card the package adds
/// name = "Example Type"
/// color = "#3a5a8c"                 # popover tint (and stripe)
/// strip = true                      # stripe the folder row, like Mega and Giga
/// folder_limit = 3                  # at most 3 in a folder
/// copies = true                     # the same card more than once
/// def_reg = true                    # may be the Regular card
/// tag = true                        # may be a Tag card
/// copy_limit = 3                    # with copies: at most 3 of one card
/// when = { byte = 0, in = [0x01, 0x05, 0x09, 0x0D, 0x11, 0x15] }
///
/// [[editor.card_types]]             # cards that keep their class
/// name = "Pseudo Giga"
/// separate_class = false            # only the attributes below apply
/// brother_roulette = false          # never comes up in the Brother Roulette
/// ids = ["0x1A2", "0x1A3"]          # these cards, by ID (as well as `when`)
/// ```
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Editor {
    /// Whether cards of one version (Red Joker or Black Ace Gigas) stay
    /// that version's in the editor. false lets a folder of either
    /// version hold them.
    pub version_exclusive_cards: bool,
    /// Whether the editor offers the cards the game has but never gives
    /// out (PegasusMagic GX, LeoKingdom GX, DragonSky GX) for folders.
    pub unobtainable_cards: bool,
    /// Kinds of card the package adds, matched on the cards' stats or
    /// IDs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_types: Vec<CardType>,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            version_exclusive_cards: true,
            unobtainable_cards: false,
            card_types: Vec::new(),
        }
    }
}

/// `[[editor.card_types]]`: a kind of card the package adds, for a
/// package whose game tells some cards apart by their stats (or that
/// names them by ID). As a separate class (the default) the editor
/// colors them, counts them against their own folder limit and lets them
/// be the Regular or a Tag card as set here, in place of their class's
/// rules. With `separate_class = false` the cards keep their game class
/// and its rules, and take only the type's color and attributes
/// (`brother_roulette`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CardType {
    pub name: String,
    /// `#rrggbb`: the card popover's tint, and the folder row's stripe
    /// with `strip`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub strip: bool,
    /// Whether these are a class of their own (the folder limit, copies,
    /// Regular and Tag rules below), or keep their game class.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub separate_class: bool,
    /// How many of these one folder may hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_limit: Option<u32>,
    /// The same card more than once (up to the folder limit).
    #[serde(default)]
    pub copies: bool,
    /// With `copies`: how many of one card a folder may hold. Left out:
    /// 5, as a Standard card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_limit: Option<u32>,
    /// May be the folder's Regular card.
    #[serde(default)]
    pub def_reg: bool,
    /// May be a Tag card.
    #[serde(default)]
    pub tag: bool,
    /// Where these land in the editor's Color sort. Left out: just after
    /// their own in-game color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_order: Option<ColorOrder>,
    /// Whether these can come up in the Brother Roulette (Star Force 3:
    /// a Brother's folder may hold them). Left out: yes, as their class
    /// allows.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub brother_roulette: bool,
    /// These cards, by ID, as well as the ones `when` matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<CardId>,
    /// Which cards are this type, by their stats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<CardMatch>,
}

fn yes() -> bool {
    true
}

fn is_yes(b: &bool) -> bool {
    *b
}

/// A card ID. Reads a number, or a string of one (`"0x1A2"` hex, else
/// decimal); writes the `"0x1A2"` string, since TOML writes no hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardId(pub u16);

impl CardId {
    /// An ID as typed: hex with `0x`, else decimal.
    pub fn parse(raw: &str) -> Option<CardId> {
        let raw = raw.trim();
        match raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
            Some(hex) => u16::from_str_radix(hex, 16).ok(),
            None => raw.parse().ok(),
        }
        .map(CardId)
    }
}

impl std::fmt::Display for CardId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "0x{:03X}", self.0)
    }
}

impl Serialize for CardId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for CardId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = CardId;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a card ID (a number, or a string like \"0x1A2\")")
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<CardId, E> {
                u16::try_from(v).map(CardId).map_err(|_| E::custom(format!("card ID {v} is out of range")))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<CardId, E> {
                u16::try_from(v).map(CardId).map_err(|_| E::custom(format!("card ID {v} is out of range")))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<CardId, E> {
                CardId::parse(v).ok_or_else(|| E::custom(format!("{v:?} isn't a card ID")))
            }
        }
        d.deserialize_any(V)
    }
}

/// A [`CardType`]'s place in the Color sort: just before or after one of
/// Star Force 3's card colors, in the game's ascending order (White,
/// Standard, Mega, Giga).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ColorOrder {
    BeforeWhite,
    AfterWhite,
    BeforeStandard,
    AfterStandard,
    BeforeMega,
    AfterMega,
    BeforeGiga,
    AfterGiga,
}

impl ColorOrder {
    pub const ALL: [ColorOrder; 8] = [
        ColorOrder::BeforeWhite,
        ColorOrder::AfterWhite,
        ColorOrder::BeforeStandard,
        ColorOrder::AfterStandard,
        ColorOrder::BeforeMega,
        ColorOrder::AfterMega,
        ColorOrder::BeforeGiga,
        ColorOrder::AfterGiga,
    ];

    /// The sort slot: Star Force 3's color `c` (White 0, Standard 1,
    /// Mega 2, Giga 3) sorts at `2c + 1`; before it is `2c`, after it
    /// `2c + 2`.
    pub fn slot(self) -> usize {
        let i = self as usize;
        i + i % 2
    }
}

/// The cards of a [`CardType`]: byte `byte` of a card's stats entry (Star
/// Force 3: its 16 bytes in `gBattleCards`), ANDed with `mask`, is one of
/// `in`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CardMatch {
    pub byte: u8,
    #[serde(default = "full_mask", skip_serializing_if = "is_full_mask")]
    pub mask: u8,
    #[serde(rename = "in")]
    pub values: Vec<u8>,
}

fn full_mask() -> u8 {
    0xff
}

fn is_full_mask(mask: &u8) -> bool {
    *mask == 0xff
}

impl CardType {
    /// `color` as RGB. `None` when it's left out; an error when it isn't
    /// `#rrggbb`.
    pub fn rgb(&self) -> Result<Option<[u8; 3]>, String> {
        let Some(color) = &self.color else {
            return Ok(None);
        };
        let hex = color.trim().trim_start_matches('#');
        if hex.len() != 6 {
            return Err(format!("color {color:?} isn't #rrggbb"));
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| format!("color {color:?} isn't #rrggbb"));
        Ok(Some([channel(0)?, channel(2)?, channel(4)?]))
    }

    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("a card type needs a name".into());
        }
        self.rgb()?;
        if self.when.is_none() && self.ids.is_empty() {
            return Err(format!("{}: names no cards (no when, no ids)", self.name));
        }
        if let Some(when) = &self.when {
            if when.byte >= 16 {
                return Err(format!("{}: when.byte {} is past a card's 16 bytes", self.name, when.byte));
            }
            if when.values.is_empty() {
                return Err(format!("{}: when.in lists no values", self.name));
            }
        }
        if self.folder_limit == Some(0) {
            return Err(format!("{}: folder_limit 0 leaves no room for one", self.name));
        }
        if self.copy_limit == Some(0) {
            return Err(format!("{}: copy_limit 0 leaves no room for one", self.name));
        }
        Ok(())
    }
}

impl Editor {
    fn is_default(&self) -> bool {
        *self == Editor::default()
    }

    /// Two packages' rules: each one loosens what the editor allows, so
    /// either package loosening it is enough.
    /// The card types are both packages', the first package's first
    /// where two name the same type.
    pub fn merge(self, other: Editor) -> Editor {
        let mut card_types = self.card_types;
        for t in other.card_types {
            if !card_types.iter().any(|c| c.name == t.name) {
                card_types.push(t);
            }
        }
        Editor {
            version_exclusive_cards: self.version_exclusive_cards && other.version_exclusive_cards,
            unobtainable_cards: self.unobtainable_cards || other.unobtainable_cards,
            card_types,
        }
    }
}

/// `[display]`: settings for how Sango's save viewer/editor shows a ROM
/// running the package.
///
/// ```toml
/// [display]
/// standard_letters = true
/// reload_editor = true
/// ```
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Display {
    /// Show the Japanese carts' full-width letters, digits and symbols
    /// (Ａ, ｂ, １, ＋) and their wide space as the standard ones (A, b,
    /// 1, +, space), so names written with them, like an English
    /// translation's card names, read and search as plain text.
    pub standard_letters: bool,
    /// Whether picking, dropping or changing this package reloads the
    /// save viewer/editor's data (with the refresh animation), for a
    /// package that changes what it shows: an English translation's
    /// names, a Mod's card values. Left out, a Mod reloads and a Patch
    /// doesn't.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reload_editor: Option<bool>,
    /// How live spectating writes "Hidden" where a hidden card's name
    /// goes, for a package whose cart writes names differently. Left out,
    /// the version's own: "Hidden" on the US carts, かくれた on the JP ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_label: Option<HiddenLabel>,
}

/// `[display] hidden_label`: the letters live spectating writes "Hidden"
/// in, where a hidden card's name goes.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HiddenLabel {
    /// かくれた, as the Japanese carts write it.
    Japanese,
    /// Ｈｉｄｄｅｎ, in the Japanese carts' full-width Latin letters.
    FullWidth,
    /// Hidden, in plain letters, as the US carts write it.
    Standard,
}

impl HiddenLabel {
    pub fn text(&self) -> &'static str {
        match self {
            HiddenLabel::Japanese => "かくれた",
            HiddenLabel::FullWidth => "Ｈｉｄｄｅｎ",
            HiddenLabel::Standard => "Hidden",
        }
    }
}

impl Display {
    fn is_default(&self) -> bool {
        *self == Display::default()
    }

    /// Both packages' settings: a setting is on when any package turns
    /// it on.
    pub fn merge(self, other: Display) -> Display {
        Display {
            standard_letters: self.standard_letters || other.standard_letters,
            reload_editor: match (self.reload_editor, other.reload_editor) {
                (Some(a), Some(b)) => Some(a || b),
                (a, b) => a.or(b),
            },
            // The first one that says wins.
            hidden_label: self.hidden_label.or(other.hidden_label),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Swap a whole region for new contents of any size.
    ReplaceFile {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_rom: Option<FromRom>,
        /// A file inside the package.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_package: Option<String>,
        /// A BPS patch inside the package that turns the game's own copy
        /// of the region (from the clean cart) into the new one, so the
        /// package carries only the bytes that are new.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        patch: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        games: Option<Vec<RomTarget>>,
    },
    /// Overwrite bytes inside a region, without changing its size.
    Edit {
        file: String,
        offset: u32,
        /// Hex. When given, the bytes there must match first, so an
        /// edit made for another build fails instead of corrupting.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        original: Option<String>,
        /// Hex SHA-256 of the bytes there before the edit: the same check
        /// as `original` without carrying the game's own bytes (Sango's
        /// built-in recipes ship none of the game).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        original_sha256: Option<String>,
        bytes: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        games: Option<Vec<RomTarget>>,
    },
    /// A whole-image BPS patch inside the package. What it touches is
    /// found by comparing the cart before and after.
    Bps {
        patch: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        games: Option<Vec<RomTarget>>,
    },
    /// Put a new file on the cart, at a path in a directory it already
    /// has, with contents from the package. The cart's file table is
    /// renumbered for it (see [`crate::nds::Cart::with_additions`]).
    AddFile {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_package: Option<String>,
        /// Instead of `from_package`: a BPS patch inside the package that
        /// turns `patch_of`, a region of the clean cart, into the new
        /// file, so what the file copies from the game comes from the
        /// player's own cart (see [`crate::own`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        patch: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        patch_of: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        games: Option<Vec<RomTarget>>,
    },
    /// Put a new ARM9 overlay on the cart, its code from the package and
    /// its overlay table entry from these fields. `overlay` has to be the
    /// next free id.
    AddOverlay {
        overlay: u32,
        from_package: String,
        ram_address: u32,
        #[serde(default)]
        bss_size: u32,
        #[serde(default)]
        static_init_start: u32,
        #[serde(default)]
        static_init_end: u32,
        /// The entry's last word (compression flag and stored size); 0
        /// for plain code.
        #[serde(default)]
        flags: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        games: Option<Vec<RomTarget>>,
    },
}

/// Contents taken from another ROM the player has imported. Nothing of
/// the game ships in the package: the bytes come from the player's own
/// cart at load time.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FromRom {
    /// Any one of these will do, tried in order.
    pub games: Vec<RomTarget>,
    pub file: String,
}

impl Change {
    pub fn games(&self) -> Option<&[RomTarget]> {
        match self {
            Change::ReplaceFile { games, .. }
            | Change::Edit { games, .. }
            | Change::Bps { games, .. }
            | Change::AddFile { games, .. }
            | Change::AddOverlay { games, .. } => games.as_deref(),
        }
    }

    pub fn applies_to(&self, target: RomTarget) -> bool {
        self.games().is_none_or(|g| g.contains(&target))
    }
}

impl Manifest {
    pub fn parse(raw: &str) -> Result<Self, Error> {
        let manifest: Manifest = toml::from_str(raw).map_err(|e| Error::Invalid(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn to_toml(&self) -> Result<String, Error> {
        toml::to_string_pretty(self).map_err(|e| Error::Invalid(e.to_string()))
    }

    pub fn validate(&self) -> Result<(), Error> {
        let bad = |what: String| Err(Error::Invalid(format!("{}: {what}", self.name)));
        if self.format != FORMAT {
            return Err(Error::Invalid(format!("format {} is not supported", self.format)));
        }
        if let Err(e) = tango_patch::validate_name(&self.name) {
            return bad(format!("name: {e}"));
        }
        if self.title.trim().is_empty() {
            return bad("title must not be empty".into());
        }
        if self.games.is_empty() {
            return bad("games must list at least one ROM".into());
        }
        if self.kind == Kind::Mod && self.netplay == Netplay::Vanilla {
            return bad("a Mod changes too much to play against the unpatched game".into());
        }
        // A package may change only what the editor allows or shows,
        // and leave the ROM alone.
        if self.changes.is_empty() && self.editor.is_default() && self.display == Display::default() && self.startup.is_default() {
            return bad("no changes".into());
        }
        for t in &self.editor.card_types {
            t.validate().or_else(bad)?;
        }
        for other in self.incompatible_with.iter().chain(&self.only_with) {
            if let Err(e) = tango_patch::validate_name(other) {
                return bad(format!("{other}: {e}"));
            }
        }
        for change in &self.changes {
            if let Some(games) = change.games() {
                if let Some(g) = games.iter().find(|g| !self.games.contains(g)) {
                    return bad(format!("a change names {g}, which isn't in games"));
                }
            }
            match change {
                Change::ReplaceFile {
                    file,
                    from_rom,
                    from_package,
                    patch,
                    ..
                } => {
                    file.parse::<Region>()?;
                    match (from_rom, from_package, patch) {
                        (Some(from), None, None) => {
                            from.file.parse::<Region>()?;
                            if from.games.is_empty() {
                                return bad(format!("{file}: from_rom names no games"));
                            }
                        }
                        (None, Some(_), None) | (None, None, Some(_)) => {}
                        _ => return bad(format!("{file}: give exactly one of from_rom, from_package and patch")),
                    }
                }
                Change::Edit {
                    file,
                    original,
                    original_sha256,
                    bytes,
                    ..
                } => {
                    file.parse::<Region>()?;
                    let new = parse_hex(bytes)?;
                    if new.is_empty() {
                        return bad(format!("{file}: an edit with no bytes"));
                    }
                    if let Some(original) = original {
                        if parse_hex(original)?.len() != new.len() {
                            return bad(format!("{file}: original and bytes differ in length"));
                        }
                    }
                    if let Some(hash) = original_sha256 {
                        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return bad(format!("{file}: original_sha256 is not a SHA-256 in hex"));
                        }
                    }
                }
                // A Patch may carry one too: it then has to go on a plain
                // cart, which apply::build checks.
                Change::Bps { .. } => {}
                Change::AddFile {
                    file,
                    from_package,
                    patch,
                    patch_of,
                    ..
                } => {
                    match (from_package, patch, patch_of) {
                        (Some(_), None, None) => {}
                        (None, Some(_), Some(of)) => {
                            of.parse::<Region>()?;
                        }
                        _ => return bad(format!("{file}: give from_package, or patch and patch_of")),
                    }
                    if !matches!(file.parse::<Region>()?, Region::File(_)) {
                        return bad(format!("{file}: add_file adds a file; use add_overlay for code"));
                    }
                }
                Change::AddOverlay { .. } => {}
            }
        }
        Ok(())
    }

    /// `name version`, for messages.
    /// Whether a change to this package reloads the save editor (see
    /// [`Display::reload_editor`]).
    pub fn reloads_editor(&self) -> bool {
        self.display
            .reload_editor
            .unwrap_or(self.kind == Kind::Mod || !self.editor.is_default())
    }

    /// Whether the package changes the ROM at all. One that doesn't (only
    /// editor rules or display settings) is this player's own business:
    /// it isn't sent to an opponent. A startup button counts: both sides
    /// walk both games from power-on.
    pub fn changes_rom(&self) -> bool {
        !self.changes.is_empty() || !self.startup.is_default()
    }

    pub fn label(&self) -> String {
        format!("{} {}", self.name, self.version)
    }
}

/// Hex digits, with any whitespace between them.
pub fn parse_hex(s: &str) -> Result<Vec<u8>, Error> {
    let digits: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if digits.len() % 2 != 0 {
        return Err(Error::Invalid(format!("odd number of hex digits in {s:?}")));
    }
    digits
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or_else(|| Error::Invalid(format!("bad hex in {s:?}")))
        })
        .collect()
}

#[cfg(test)]
mod color_order_tests {
    use super::ColorOrder as O;

    #[test]
    fn color_order_slots_sit_around_the_colors() {
        // Color c sorts at 2c + 1.
        assert_eq!(O::BeforeWhite.slot(), 0);
        assert_eq!(O::AfterWhite.slot(), 2);
        assert_eq!(O::BeforeStandard.slot(), 2);
        assert_eq!(O::AfterMega.slot(), 6);
        assert_eq!(O::BeforeGiga.slot(), 6);
        assert_eq!(O::AfterGiga.slot(), 8);
        let t: super::CardType = toml::from_str("name = \"X\"\ncolor_order = \"before_mega\"\nwhen = { byte = 0, in = [2] }").unwrap();
        assert_eq!(t.color_order, Some(O::BeforeMega));
    }
}

#[cfg(test)]
mod card_type_tests {
    use super::{CardId, CardType};

    fn read(s: &str) -> CardType {
        toml::from_str(s).unwrap()
    }

    #[test]
    fn card_ids_read_as_numbers_or_strings_and_write_as_hex_strings() {
        let t = read("name = \"X\"\nids = [0x1A2, \"0x1a3\", \"5\"]");
        assert_eq!(t.ids, vec![CardId(0x1a2), CardId(0x1a3), CardId(5)]);
        assert_eq!(t.when, None);
        let written = toml::to_string(&t).unwrap();
        assert!(written.contains("\"0x1A2\""), "{written}");
        assert_eq!(read(&written), t);
        assert!(toml::from_str::<CardType>("name = \"X\"\nids = [70000]").is_err());
    }

    #[test]
    fn a_card_type_is_a_separate_class_in_the_brother_roulette_unless_it_says_not() {
        let t = read("name = \"X\"\nwhen = { byte = 0, in = [2] }");
        assert!(t.separate_class && t.brother_roulette);
        let written = toml::to_string(&t).unwrap();
        assert!(!written.contains("brother_roulette") && !written.contains("separate_class"), "{written}");
        let t = read("name = \"X\"\nseparate_class = false\nbrother_roulette = false\nids = [1]");
        assert!(!t.separate_class && !t.brother_roulette);
    }

    #[test]
    fn a_card_type_names_cards_by_stats_or_ids() {
        assert!(read("name = \"X\"").validate().is_err());
        assert!(read("name = \"X\"\nids = [1]").validate().is_ok());
        assert!(read("name = \"X\"\nwhen = { byte = 0, in = [2] }").validate().is_ok());
        assert!(read("name = \"X\"\nids = [1]\ncopies = true\ncopy_limit = 0").validate().is_err());
    }
}
