//! Packages Sango ships itself. Recipes only: whatever game data they
//! use is read from the player's own imported ROMs when they load.

use crate::apply::Package;
use crate::manifest::Manifest;

/// The US Red Joker and Black Ace with the Japanese release's sound
/// archive. Both US carts carry the same `sound_data.sdat`, and so do
/// both JP carts, with the same tables in the same order, so either
/// imported JP ROM serves both US games.
///
/// Vanilla: it plays against anyone, picked or not. Only the player who
/// picks it hears it, but the opponent has to have it too, since their
/// PC runs this player's console.
pub const JP_SOUND: &str = r#"
format = 1
kind = "patch"
name = "sf3_jp_sound"
version = "1.0.0"
title = "Japanese sound"
description = "Plays the Japanese release's music, sound effects and voices in the US games. Needs either Japanese ROM (Red Joker or Black Ace) imported."
authors = ["Sango"]
netplay = "vanilla"
games = ["CRRE_00", "CRBE_00"]

[[changes]]
type = "replace_file"
file = "datbin/com/sound_data.sdat"
from_rom = { games = ["CRRJ_01", "CRBJ_01"], file = "datbin/com/sound_data.sdat" }
"#;

/// Every built-in package.
pub fn all() -> Vec<Package> {
    [JP_SOUND]
        .into_iter()
        .map(|raw| Package::new(Manifest::parse(raw).expect("built-in manifests are valid")))
        .collect()
}
