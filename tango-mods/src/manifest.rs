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
}

/// `[editor]`: rules the save editor follows for a ROM running the
/// package, for a package that changes what the game allows. The game
/// itself is untouched.
///
/// ```toml
/// [editor]
/// version_exclusive_cards = false   # either version's Gigas in any folder
/// unobtainable_cards = true         # the GX cards the game never gives out
/// ```
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Editor {
    /// Whether cards of one version (Red Joker or Black Ace Gigas) stay
    /// that version's in the editor. false lets a folder of either
    /// version hold them.
    pub version_exclusive_cards: bool,
    /// Whether the editor offers the cards the game has but never gives
    /// out (PegasusMagic GX, LeoKingdom GX, DragonSky GX) for folders.
    pub unobtainable_cards: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            version_exclusive_cards: true,
            unobtainable_cards: false,
        }
    }
}

impl Editor {
    fn is_default(&self) -> bool {
        *self == Editor::default()
    }

    /// Two packages' rules: each one loosens what the editor allows, so
    /// either package loosening it is enough.
    pub fn merge(self, other: Editor) -> Editor {
        Editor {
            version_exclusive_cards: self.version_exclusive_cards && other.version_exclusive_cards,
            unobtainable_cards: self.unobtainable_cards || other.unobtainable_cards,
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
        from_package: String,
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
        if self.changes.is_empty() && self.editor.is_default() && self.display == Display::default() {
            return bad("no changes".into());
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
                    ..
                } => {
                    file.parse::<Region>()?;
                    match (from_rom, from_package) {
                        (Some(from), None) => {
                            from.file.parse::<Region>()?;
                            if from.games.is_empty() {
                                return bad(format!("{file}: from_rom names no games"));
                            }
                        }
                        (None, Some(_)) => {}
                        _ => return bad(format!("{file}: give exactly one of from_rom and from_package")),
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
                Change::AddFile { file, .. } => {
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
    /// it isn't sent to an opponent.
    pub fn changes_rom(&self) -> bool {
        !self.changes.is_empty()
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
