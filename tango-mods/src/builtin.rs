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
title = "Japanese sounds"
description = "Plays the Japanese release's music, sound effects and voices in the US games. Needs either Japanese ROM (Red Joker or Black Ace) imported."
authors = ["Sango"]
netplay = "vanilla"
games = ["CRRE_00", "CRBE_00"]

[[changes]]
type = "replace_file"
file = "datbin/com/sound_data.sdat"
from_rom = { games = ["CRRJ_01", "CRBJ_01"], file = "datbin/com/sound_data.sdat" }
"#;

/// Star Force 3's "Faster battle input" for single player: the battle pad
/// feed (ov008 +0x3ac in every version) stores this frame's pad into the
/// console's own slot before the slots feed the pad objects, so a local
/// battle acts on this frame's buttons instead of last frame's (one battle
/// frame, 2 vblanks, sooner). In link battles the routine keeps the
/// original order, so it never changes one. The same edit as the
/// standalone `sf3_battle_input_lag` package, checked by hash instead of
/// carrying the game's bytes.
///
/// Not listed among the packages a player picks: the single-player launch
/// applies it on its own when the setting is on ([`solo_battle_input`]).
pub const SOLO_BATTLE_INPUT: &str = r#"
format = 1
kind = "patch"
name = "sf3_solo_battle_input"
version = "1.0.0"
title = "Faster battle input (single player)"
description = "In local battles, the battle reads this frame's buttons instead of last frame's. Link battles are unchanged."
authors = ["Sango"]
netplay = "isolated"
games = ["CRRE_00", "CRBE_00", "CRRJ_01", "CRBJ_01"]

# CRRE_00: ov008 +0x3ac (RAM 0x0212ca4c), 0xac bytes
[[changes]]
type = "edit"
file = "overlay/8"
offset = 0x3ac
original_sha256 = "80c6755db17e1ad1b20c6fd37a0694b14c4d0a10b04cbfe7fe3a6d47d0a9504b"
bytes = "f8 b5 04 1c 21 4d 2e 68 02 20 06 40 01 d1 00 f0 29 f8 a9 21 89 00 62 18 11 88 93 89 00 2e 05 d0 50 68 80 04 02 d4 59 40 4b 40 59 40 1f 1c 18 48 db f6 1c fe 39 1c 17 48 db f6 18 fe 00 2e 10 d0 dc f6 5e fe 00 28 0a d0 a6 21 89 00 61 5a 0f 1c 0f 48 db f6 0b fe 39 1c 0e 48 db f6 07 fe 00 f0 01 f8 f8 bd 08 b5 a3 7a 0c 21 4b 43 a9 22 92 00 a0 18 09 49 09 88 c1 52 0c 3a a1 52 07 48 cc f6 72 ef 2a 21 09 01 60 50 08 bd c0 46 a0 fe 0f 02 9c f0 18 02 e6 f0 18 02 a0 8f 0e 02 d4 8b 10 02 c0 46 c0 46 c0 46 c0 46 c0 46 c0 46"
games = ["CRRE_00"]

# CRBE_00: ov008 +0x3ac (RAM 0x0212ca2c), 0xac bytes
[[changes]]
type = "edit"
file = "overlay/8"
offset = 0x3ac
original_sha256 = "bc0ca763ff821318de4de9653d6a97ded7879fa21cc941fdec597e72f7839c8e"
bytes = "f8 b5 04 1c 21 4d 2e 68 02 20 06 40 01 d1 00 f0 29 f8 a9 21 89 00 62 18 11 88 93 89 00 2e 05 d0 50 68 80 04 02 d4 59 40 4b 40 59 40 1f 1c 18 48 db f6 2c fe 39 1c 17 48 db f6 28 fe 00 2e 10 d0 dc f6 6e fe 00 28 0a d0 a6 21 89 00 61 5a 0f 1c 0f 48 db f6 1b fe 39 1c 0e 48 db f6 17 fe 00 f0 01 f8 f8 bd 08 b5 a3 7a 0c 21 4b 43 a9 22 92 00 a0 18 09 49 09 88 c1 52 0c 3a a1 52 07 48 cc f6 82 ef 2a 21 09 01 60 50 08 bd c0 46 80 fe 0f 02 7c f0 18 02 c6 f0 18 02 80 8f 0e 02 b4 8b 10 02 c0 46 c0 46 c0 46 c0 46 c0 46 c0 46"
games = ["CRBE_00"]

# CRRJ_01: ov008 +0x3ac (RAM 0x0212694c), 0xac bytes
[[changes]]
type = "edit"
file = "overlay/8"
offset = 0x3ac
original_sha256 = "2f9dcc186ae60fb63bb006c98e4bdabb962a34c41ad9034f900140bf3feaa1cc"
bytes = "f8 b5 04 1c 21 4d 2e 68 02 20 06 40 01 d1 00 f0 29 f8 a9 21 89 00 62 18 11 88 93 89 00 2e 05 d0 50 68 80 04 02 d4 59 40 4b 40 59 40 1f 1c 18 48 e1 f6 9c fe 39 1c 17 48 e1 f6 98 fe 00 2e 10 d0 e2 f6 e0 fe 00 28 0a d0 a6 21 89 00 61 5a 0f 1c 0f 48 e1 f6 8b fe 39 1c 0e 48 e1 f6 87 fe 00 f0 01 f8 f8 bd 08 b5 a3 7a 0c 21 4b 43 a9 22 92 00 a0 18 09 49 09 88 c1 52 0c 3a a1 52 07 48 d2 f6 d4 ef 2a 21 09 01 60 50 08 bd c0 46 60 9e 0f 02 b4 89 18 02 fe 89 18 02 e0 2f 0e 02 94 2b 10 02 c0 46 c0 46 c0 46 c0 46 c0 46 c0 46"
games = ["CRRJ_01"]

# CRBJ_01: ov008 +0x3ac (RAM 0x0212692c), 0xac bytes
[[changes]]
type = "edit"
file = "overlay/8"
offset = 0x3ac
original_sha256 = "d3a6e5718abd7273a60dd49c81f6a8efa6cecd6621df7e6d622a92f8ef78eca3"
bytes = "f8 b5 04 1c 21 4d 2e 68 02 20 06 40 01 d1 00 f0 29 f8 a9 21 89 00 62 18 11 88 93 89 00 2e 05 d0 50 68 80 04 02 d4 59 40 4b 40 59 40 1f 1c 18 48 e1 f6 ac fe 39 1c 17 48 e1 f6 a8 fe 00 2e 10 d0 e2 f6 f0 fe 00 28 0a d0 a6 21 89 00 61 5a 0f 1c 0f 48 e1 f6 9b fe 39 1c 0e 48 e1 f6 97 fe 00 f0 01 f8 f8 bd 08 b5 a3 7a 0c 21 4b 43 a9 22 92 00 a0 18 09 49 09 88 c1 52 0c 3a a1 52 07 48 d2 f6 e4 ef 2a 21 09 01 60 50 08 bd c0 46 40 9e 0f 02 74 89 18 02 be 89 18 02 c0 2f 0e 02 74 2b 10 02 c0 46 c0 46 c0 46 c0 46 c0 46 c0 46"
games = ["CRBJ_01"]
"#;

/// [`SOLO_BATTLE_INPUT`], ready to apply.
pub fn solo_battle_input() -> Package {
    Package::new(Manifest::parse(SOLO_BATTLE_INPUT).expect("built-in manifests are valid"))
}

/// Every built-in package.
/// The three GX cards every version carries but never gives out
/// (PegasusMagic GX, LeoKingdom GX, DragonSky GX), offered by the save
/// editor for folders. Editor rules only: the ROM is untouched, so it
/// isn't sent to an opponent and plays against anyone.
pub const UNOBTAINABLE_CARDS: &str = r#"
format = 1
kind = "patch"
name = "sf3_unobtainable_cards"
version = "1.0.0"
title = "Unobtainable Cards"
description = "Lets the save editor put PegasusMagic GX, LeoKingdom GX and DragonSky GX in folders. The game has these cards but never gives them out. Changes nothing in the game itself."
authors = ["Sango"]
netplay = "vanilla"
games = ["CRRE_00", "CRBE_00", "CRRJ_01", "CRBJ_01"]

[editor]
unobtainable_cards = true
"#;

pub fn all() -> Vec<Package> {
    [JP_SOUND, UNOBTAINABLE_CARDS]
        .into_iter()
        .map(|raw| Package::new(Manifest::parse(raw).expect("built-in manifests are valid")))
        .collect()
}
