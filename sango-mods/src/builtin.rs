//! Packages Sango ships itself. They carry none of the game's own data:
//! files they take from the game (the Japanese sounds) are read from the
//! player's imported ROMs when they load, and an edit checks the bytes it
//! replaces by hash instead of carrying them. The two single-player input
//! edits do carry code: Sango's own rewrites of a game routine, in place
//! and the same size, which call the game's functions at their addresses.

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

/// The Japanese Rev 1 Red Joker and Black Ace with the US release's
/// sound archive, read from the same edition's US cart, as the package
/// always did. It was a
/// bundled package of the same name and version; built in now, it
/// carries no game data either way.
///
/// Vanilla, like [`JP_SOUND`].
pub const US_SOUND: &str = r#"
format = 1
kind = "patch"
name = "rnr3_us_sound"
version = "1.0.0"
title = "US sounds"
description = "Plays the US release's music, sound effects and voices in the Japanese Rev 1 games. Requires the matching US ROM."
authors = ["Sango"]
netplay = "vanilla"
games = ["CRRJ_01", "CRBJ_01"]

[[changes]]
type = "replace_file"
file = "datbin/com/sound_data.sdat"
games = ["CRRJ_01"]
from_rom = { games = ["CRRE_00"], file = "datbin/com/sound_data.sdat" }

[[changes]]
type = "replace_file"
file = "datbin/com/sound_data.sdat"
games = ["CRBJ_01"]
from_rom = { games = ["CRBE_00"], file = "datbin/com/sound_data.sdat" }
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

/// Star Force 3's touch screen read in the same game frame, for single
/// player: the touch manager update (ARM9, the same function in every
/// version) used to take the sample it had asked the ARM7 for at the end
/// of the previous game frame, so a tap reached the game one game frame
/// late (two vblanks in a battle). Rewritten in place, same size, it asks
/// for a sample and waits for it at the start of the update instead (the
/// ARM7 answers in about 0.1 ms) and asks for nothing at the end. Taps on
/// the Custom Screen then land as soon as the D-pad does with
/// [`SOLO_BATTLE_INPUT`].
///
/// Not listed among the packages a player picks: the single-player launch
/// applies it with [`SOLO_BATTLE_INPUT`] ([`solo_touch_input`]).
pub const SOLO_TOUCH_INPUT: &str = r#"
format = 1
kind = "patch"
name = "sf3_solo_touch_input"
version = "1.0.0"
title = "Faster touch input (single player)"
description = "The game reads the touch screen in the same frame instead of using the sample it asked for a frame earlier."
authors = ["Sango"]
netplay = "isolated"
games = ["CRRE_00", "CRBE_00", "CRRJ_01", "CRBJ_01"]

# CRRE_00: touch manager update (ARM9 0x0201b508), 0x184 bytes
[[changes]]
type = "edit"
file = "arm9"
offset = 0x1b508
original_sha256 = "42c0682b92de484431da58a244d1c54197fc9fdd64eecada436efcdfd0674c64"
bytes = "f8 b5 82 b0 05 1c 28 79 00 28 00 d1 b1 e0 01 20 7a f0 76 eb 7a f0 9a e8 00 a8 7a f0 08 e9 00 28 22 d1 28 1c 25 30 00 78 00 28 11 d0 00 a8 c0 88 00 28 0d d1 50 48 01 88 02 20 80 03 08 40 c0 13 06 d1 7b f0 48 ea 01 28 02 d1 00 a8 84 88 00 e0 00 24 28 1c 24 30 00 78 00 28 06 d0 00 2c 02 d1 00 20 24 35 28 70 84 e0 ac 8a 01 2c 62 d1 00 a9 ca 88 01 20 ef 88 2e 89 10 42 01 d1 08 88 e8 80 00 a9 ca 88 02 20 10 42 01 d1 48 88 28 81 01 21 69 81 28 6a 00 28 09 d1 28 1c 0a 30 01 21 00 f0 71 f8 ef 88 2e 89 af 81 28 89 e8 81 e9 88 28 89 79 1a 0a 1c 30 1a 4a 43 01 1c 41 43 51 18 08 29 02 db 2e 48 81 42 01 db ef 80 2e 81 28 1c 26 30 00 78 00 28 05 d0 28 1c 0a 30 04 21 00 f0 52 f8 15 e0 e9 89 28 89 aa 89 08 1a e9 88 51 1a 0a 1c 4a 43 01 1c 41 43 50 18 80 28 08 db 28 1c 0a 30 04 21 00 f0 3f f8 28 1c 01 21 26 30 01 70 28 6a 40 1c 28 62 ea 69 a9 69 90 42 29 d3 00 29 03 d0 8e f0 ba ea 00 29 23 d1 28 1c 0a 30 03 21 00 f0 29 f8 1d e0 00 20 68 81 a8 8a 01 28 18 d1 28 1c 0a 30 02 21 00 f0 1e f8 00 20 28 62 e8 88 28 82 28 89 68 82 28 1c 26 30 00 78 00 28 08 d0 28 1c 0a 30 05 21 00 f0 0e f8 28 1c 00 21 26 30 01 70 ac 82 02 b0 f8 bd 00 00 a8 ff 7f 02 20 4e 00 00 00 00 00 00"
games = ["CRRE_00"]

# CRBE_00: touch manager update (ARM9 0x0201b508), 0x184 bytes
[[changes]]
type = "edit"
file = "arm9"
offset = 0x1b508
original_sha256 = "5f9641285114f822fd878c2782548136dc8c8fa26f411de6127c433d06390642"
bytes = "f8 b5 82 b0 05 1c 28 79 00 28 00 d1 b1 e0 01 20 7a f0 6a eb 7a f0 8e e8 00 a8 7a f0 fc e8 00 28 22 d1 28 1c 25 30 00 78 00 28 11 d0 00 a8 c0 88 00 28 0d d1 50 48 01 88 02 20 80 03 08 40 c0 13 06 d1 7b f0 3c ea 01 28 02 d1 00 a8 84 88 00 e0 00 24 28 1c 24 30 00 78 00 28 06 d0 00 2c 02 d1 00 20 24 35 28 70 84 e0 ac 8a 01 2c 62 d1 00 a9 ca 88 01 20 ef 88 2e 89 10 42 01 d1 08 88 e8 80 00 a9 ca 88 02 20 10 42 01 d1 48 88 28 81 01 21 69 81 28 6a 00 28 09 d1 28 1c 0a 30 01 21 00 f0 71 f8 ef 88 2e 89 af 81 28 89 e8 81 e9 88 28 89 79 1a 0a 1c 30 1a 4a 43 01 1c 41 43 51 18 08 29 02 db 2e 48 81 42 01 db ef 80 2e 81 28 1c 26 30 00 78 00 28 05 d0 28 1c 0a 30 04 21 00 f0 52 f8 15 e0 e9 89 28 89 aa 89 08 1a e9 88 51 1a 0a 1c 4a 43 01 1c 41 43 50 18 80 28 08 db 28 1c 0a 30 04 21 00 f0 3f f8 28 1c 01 21 26 30 01 70 28 6a 40 1c 28 62 ea 69 a9 69 90 42 29 d3 00 29 03 d0 8e f0 ae ea 00 29 23 d1 28 1c 0a 30 03 21 00 f0 29 f8 1d e0 00 20 68 81 a8 8a 01 28 18 d1 28 1c 0a 30 02 21 00 f0 1e f8 00 20 28 62 e8 88 28 82 28 89 68 82 28 1c 26 30 00 78 00 28 08 d0 28 1c 0a 30 05 21 00 f0 0e f8 28 1c 00 21 26 30 01 70 ac 82 02 b0 f8 bd 00 00 a8 ff 7f 02 20 4e 00 00 00 00 00 00"
games = ["CRBE_00"]

# CRRJ_01: touch manager update (ARM9 0x0201b4bc), 0x184 bytes
[[changes]]
type = "edit"
file = "arm9"
offset = 0x1b4bc
original_sha256 = "6d102811d2ff31f5a8ebdf785e11d36f1de7f6c9663bcafc632ab7ed7cc8c984"
bytes = "f8 b5 82 b0 05 1c 28 79 00 28 00 d1 b1 e0 01 20 7b f0 36 ea 7a f0 5a ef 00 a8 7a f0 c8 ef 00 28 22 d1 28 1c 25 30 00 78 00 28 11 d0 00 a8 c0 88 00 28 0d d1 50 48 01 88 02 20 80 03 08 40 c0 13 06 d1 7b f0 e2 ef 01 28 02 d1 00 a8 84 88 00 e0 00 24 28 1c 24 30 00 78 00 28 06 d0 00 2c 02 d1 00 20 24 35 28 70 84 e0 ac 8a 01 2c 62 d1 00 a9 ca 88 01 20 ef 88 2e 89 10 42 01 d1 08 88 e8 80 00 a9 ca 88 02 20 10 42 01 d1 48 88 28 81 01 21 69 81 28 6a 00 28 09 d1 28 1c 0a 30 01 21 00 f0 71 f8 ef 88 2e 89 af 81 28 89 e8 81 e9 88 28 89 79 1a 0a 1c 30 1a 4a 43 01 1c 41 43 51 18 08 29 02 db 2e 48 81 42 01 db ef 80 2e 81 28 1c 26 30 00 78 00 28 05 d0 28 1c 0a 30 04 21 00 f0 52 f8 15 e0 e9 89 28 89 aa 89 08 1a e9 88 51 1a 0a 1c 4a 43 01 1c 41 43 50 18 80 28 08 db 28 1c 0a 30 04 21 00 f0 3f f8 28 1c 01 21 26 30 01 70 28 6a 40 1c 28 62 ea 69 a9 69 90 42 29 d3 00 29 03 d0 91 f0 a0 ee 00 29 23 d1 28 1c 0a 30 03 21 00 f0 29 f8 1d e0 00 20 68 81 a8 8a 01 28 18 d1 28 1c 0a 30 02 21 00 f0 1e f8 00 20 28 62 e8 88 28 82 28 89 68 82 28 1c 26 30 00 78 00 28 08 d0 28 1c 0a 30 05 21 00 f0 0e f8 28 1c 00 21 26 30 01 70 ac 82 02 b0 f8 bd 00 00 a8 ff 7f 02 20 4e 00 00 00 00 00 00"
games = ["CRRJ_01"]

# CRBJ_01: touch manager update (ARM9 0x0201b4bc), 0x184 bytes
[[changes]]
type = "edit"
file = "arm9"
offset = 0x1b4bc
original_sha256 = "18d845eec0d443422f058efbeeb445624de146c97015ebede82d7b375de58898"
bytes = "f8 b5 82 b0 05 1c 28 79 00 28 00 d1 b1 e0 01 20 7b f0 2a ea 7a f0 4e ef 00 a8 7a f0 bc ef 00 28 22 d1 28 1c 25 30 00 78 00 28 11 d0 00 a8 c0 88 00 28 0d d1 50 48 01 88 02 20 80 03 08 40 c0 13 06 d1 7b f0 d6 ef 01 28 02 d1 00 a8 84 88 00 e0 00 24 28 1c 24 30 00 78 00 28 06 d0 00 2c 02 d1 00 20 24 35 28 70 84 e0 ac 8a 01 2c 62 d1 00 a9 ca 88 01 20 ef 88 2e 89 10 42 01 d1 08 88 e8 80 00 a9 ca 88 02 20 10 42 01 d1 48 88 28 81 01 21 69 81 28 6a 00 28 09 d1 28 1c 0a 30 01 21 00 f0 71 f8 ef 88 2e 89 af 81 28 89 e8 81 e9 88 28 89 79 1a 0a 1c 30 1a 4a 43 01 1c 41 43 51 18 08 29 02 db 2e 48 81 42 01 db ef 80 2e 81 28 1c 26 30 00 78 00 28 05 d0 28 1c 0a 30 04 21 00 f0 52 f8 15 e0 e9 89 28 89 aa 89 08 1a e9 88 51 1a 0a 1c 4a 43 01 1c 41 43 50 18 80 28 08 db 28 1c 0a 30 04 21 00 f0 3f f8 28 1c 01 21 26 30 01 70 28 6a 40 1c 28 62 ea 69 a9 69 90 42 29 d3 00 29 03 d0 91 f0 94 ee 00 29 23 d1 28 1c 0a 30 03 21 00 f0 29 f8 1d e0 00 20 68 81 a8 8a 01 28 18 d1 28 1c 0a 30 02 21 00 f0 1e f8 00 20 28 62 e8 88 28 82 28 89 68 82 28 1c 26 30 00 78 00 28 08 d0 28 1c 0a 30 05 21 00 f0 0e f8 28 1c 00 21 26 30 01 70 ac 82 02 b0 f8 bd 00 00 a8 ff 7f 02 20 4e 00 00 00 00 00 00"
games = ["CRBJ_01"]
"#;

/// [`SOLO_TOUCH_INPUT`], ready to apply.
pub fn solo_touch_input() -> Package {
    Package::new(Manifest::parse(SOLO_TOUCH_INPUT).expect("built-in manifests are valid"))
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
    [JP_SOUND, UNOBTAINABLE_CARDS, US_SOUND]
        .into_iter()
        .map(|raw| Package::new(Manifest::parse(raw).expect("built-in manifests are valid")))
        .collect()
}
