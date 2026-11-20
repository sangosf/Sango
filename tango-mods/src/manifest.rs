//! `sango.toml`: what a Mod or Patch is and what it changes.
//!
//! ```toml
//! format = 1
//! kind = "patch"                 # or "mod"
//! name = "sf3_jp_sound"
//! version = "1.0.0"
//! title = "Japanese sound"
//! description = "..."
//! authors = ["Someone"]
//! netplay = "shared"             # the default; see Netplay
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

/// Who has to have a package for two players to play.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Netplay {
    /// Both players need the same package at the same version. The
    /// default, because a change that alters the game on one side only
    /// desyncs the match.
    #[default]
    Shared,
    /// Only on this player's side; the opponent neither needs it nor
    /// learns of it. Never for a change to the cart: each player's PC
    /// runs *both* consoles, so the opponent would run this player's
    /// console without it, and even a sound archive swap desyncs that
    /// way (tested 2026-11-20). Kept for changes that live outside the
    /// emulation, such as save editor rules.
    Local,
}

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
    #[serde(default)]
    pub changes: Vec<Change>,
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
            Change::ReplaceFile { games, .. } | Change::Edit { games, .. } | Change::Bps { games, .. } => {
                games.as_deref()
            }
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
        if self.kind == Kind::Mod && self.netplay == Netplay::Local {
            return bad("a Mod changes too much to be local-only".into());
        }
        if self.netplay == Netplay::Local && !self.changes.is_empty() {
            return bad("changes to the ROM can't be local-only: the opponent's PC runs this console too".into());
        }
        if self.changes.is_empty() {
            return bad("no changes".into());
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
                    file, original, bytes, ..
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
                }
                Change::Bps { .. } => {
                    if self.kind != Kind::Mod {
                        return bad("whole-image BPS changes are for Mods only".into());
                    }
                }
            }
        }
        Ok(())
    }

    /// `name version`, for messages.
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
