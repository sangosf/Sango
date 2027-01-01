//! Sango's Mods and Patches.
//!
//! - A **Mod** is a big change to many parts of the game. Both players
//!   always need the same one.
//! - A **Patch** is a small fix or rule tweak. It can stack on a Mod or
//!   on other Patches, and it can be marked local when only the player
//!   using it needs it.
//!
//! A loadout is at most one Mod plus any number of Patches. Packages
//! say what they change by region (a file, an overlay, the ARM9
//! binary) rather than by position in the image, so two packages stack
//! as long as they keep out of each other's way: see [`footprint`] for
//! the rules and [`apply::build`] for the load.

pub mod apply;
pub mod bps_encode;
pub mod builtin;
pub mod diff;
pub mod footprint;
pub mod index;
pub mod manifest;
pub mod nds;
pub mod own;
pub mod package;

pub use apply::{build, Built, Package};
pub use manifest::{Button, CardId, CardMatch, CardType, Change, ColorOrder, Display, Editor, HiddenLabel, Kind, Manifest, Netplay, RomTarget, Startup};
pub use nds::{Cart, Region};

#[cfg(test)]
mod tests;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("not a usable DS image: {0}")]
    BadRom(String),
    #[error("the game has no {0}")]
    NoSuchRegion(Region),
    #[error("{package} doesn't support {target}")]
    NotForGame { package: String, target: RomTarget },
    #[error("only one Mod at a time ({0} and {1} are both Mods)")]
    TwoMods(String, String),
    #[error("{package} can't be used with {other}")]
    Incompatible { package: String, other: String },
    #[error("{0} is in the list twice")]
    Duplicate(String),
    #[error("{package} needs one of these ROMs imported: {games}")]
    MissingSourceRom { package: String, games: String },
    #[error("{package} is missing its file {file}")]
    MissingPackageFile { package: String, file: String },
    #[error("{package}: edit at {region}+{offset:#x} runs past the end")]
    EditOutOfRange { package: String, region: Region, offset: u32 },
    #[error("{package}: {region}+{offset:#x} doesn't hold what the edit expects (made for another version?)")]
    OriginalMismatch { package: String, region: Region, offset: u32 },
    #[error("{first} and {second} can't be used together: {why}")]
    Conflict {
        first: String,
        second: String,
        why: footprint::Collision,
    },
    #[error("{0}: bps patch failed: {1}")]
    Bps(String, String),
    #[error("{0} patches the whole ROM, so it has to be the lowest Patch, with no Mod")]
    BpsNeedsPlainRom(String),
}
