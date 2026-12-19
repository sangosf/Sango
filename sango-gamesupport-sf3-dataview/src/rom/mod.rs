//! The DS cart's assets: the Battle Cards' stats, names, descriptions,
//! pictures and element marks, the White Card sets, and the abilities,
//! Noise Cards and Mega Weapons with their names and stats — what the
//! editor's views draw from. Where each lives is the RE notes'
//! `docs/save.md` and `docs/card_art.md`.
//!
//! The stats are the game's `gBattleCards` table in the ARM9 static
//! image (16 bytes a card: class, element, version, flags, art ids,
//! damage, star bonuses; the RE notes' `include/battle/battle_card.h`).
//! The text lives in cart files: `mess_static.bin` holds the names,
//! `mess_sub.bin` the descriptions. Both are archives of message
//! tables, LZ11-compressed where an entry's size says so, whose 16-bit
//! character codes are XORed with 0x5555.
//!
//! The pictures are in `card.bin`, an archive of the same shape: a
//! card's table entry names the picture (shared by a card family) and
//! its palette (one per card). See [`picture`] and the RE notes'
//! `docs/card_art.md`. The game's lists draw no per-card icon, so a
//! card's icon is its picture, scaled down.
//!
//! Split by topic; everything is reached through the re-exports below,
//! so outside paths stay `crate::rom::<item>`.

use crate::save::{MainMenuStar, PurposeLimits, Version, MAIN_MENU_STARS, NUM_STAR_KINDS};
use sango_gamesupport_common_dataview::nds;
use sango_gamesupport_common_dataview::rom::ChipClass;

mod archives;
mod assets;
mod carts;
mod check_keys;
mod chip;
mod files;
mod hud;
mod lookups;
mod picker;
mod purpose_limits;
mod readers;
mod screen_art;
mod sprites;
mod tables;
#[cfg(test)]
mod tests;
mod text;

// Every `pub` item of the topic files stays at `crate::rom::NAME`; the
// globs also bring their `pub(super)` items (at that visibility) into this
// module for the other topic files and the tests (`use super::*`).
pub use archives::*;
pub use assets::*;
pub use carts::*;
pub use check_keys::*;
pub use hud::*;
pub use picker::*;
pub use purpose_limits::*;
pub use screen_art::*;
pub use sprites::*;
pub use tables::*;

// `files`, `readers` and `text` hold only `pub(super)` items.
use files::*;
use readers::*;
use text::*;
