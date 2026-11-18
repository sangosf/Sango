//! The Mega Man Star Force 3 dataview.
//!
//! The save: the flash's container (two files, each double-banked,
//! CRC32-checked and LZ77-compressed) decoded into the game's own
//! `gSaveData`, with its folders, card list and Zenny mapped. The cart:
//! the Battle Cards' stats, names and descriptions.

pub mod edit;
pub mod noise;
pub mod noise_portraits;
pub mod older;
pub mod rom;
pub mod save;
pub mod version_icons;
