//! A Star Force 3 cartridge save.
//!
//! The cart carries a 2 Mbit flash (0x40000 bytes) holding the game's
//! two files, DATA01 and DATA02. Each file is a region: a 0x100-byte
//! header, then two banks the game writes in turn, so a save that dies
//! halfway leaves the other bank whole. A bank is a 0x100-byte header and
//! the file's data, Nintendo LZ77 (type 0x10) when it is shorter that
//! way. Every header and every bank's data carries a CRC32. Next to each
//! file sits a small region of the same shape holding 0x50 raw bytes:
//! RAM `0x02100264` (RJ US), right after `gSaveData`, with the play time
//! at +0x44 ([`Save::play_time`]); the rest rides along untouched.
//!
//! Decoded, a file is 0x7564 bytes: the game's live `gSaveData` struct
//! (RJ US `0x020f8d00`), so an offset here is that address's offset into
//! it. The field map is the RE notes' `docs/save.md`; the container is
//! `sango/docs/save_format.md`.
//!
//! Every region header opens with the game's build tag, NUL-padded:
//! `rr3_r080711` for Red Joker and `rr3_b080711` for Black Ace. The US
//! and JP builds of a version write the same tag, so the tag says which
//! version a dump is, not which region.
//!
//! Split by topic; the [`Save`] itself and its plain fields are in
//! `fields`, the field offsets in `offsets`, the main menu's stars in
//! `main_menu`.

use sango_gamesupport_common_dataview::save::{self, Error};

use crate::rom;

mod abilities;
mod brothers;
mod cards;
mod fields;
mod flash;
mod legit;
mod link_power;
mod main_menu;
mod noise;
mod offsets;
mod profile;
mod purposes;
#[cfg(test)]
mod tests;
mod views;

// Every `pub` item of the topic files stays at `crate::save::NAME`; the
// globs also bring their `pub(super)` items (at that visibility) into this
// module for the other topic files and the tests (`use super::*`).
pub use abilities::*;
pub use brothers::*;
pub use cards::*;
pub use fields::*;
pub use flash::*;
pub use legit::*;
pub use link_power::*;
pub use main_menu::*;
pub use noise::*;
pub use offsets::*;
pub use profile::*;
pub use purposes::*;
