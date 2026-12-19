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

use sango_gamesupport_common_dataview::save::{self, Error};

use crate::rom;

mod abilities;
mod brothers;
mod cards;
mod flash;
mod legit;
mod link_power;
mod noise;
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
pub use flash::*;
pub use legit::*;
pub use link_power::*;
pub use noise::*;
pub use profile::*;
pub use purposes::*;

/// The play time in the small region: a u32 count of 1/60 s ticks
/// (RJ US `0x021002a8`, +1 per frame). The tick (ITCM `func_01ff8000`)
/// stops it at [`MAX_PLAY_TIME`], 999:59:59.99. The menu's status page
/// (ov003 `func_ov003_0212cfb4`) reads it through `func_02009170`, which
/// splits it into hours (216000 ticks), minutes (3600), seconds (60), and
/// shows only hours and minutes; anything past the cap reads 999:59.
const PLAY_TIME: usize = 0x44;
pub const PLAY_TIME_TICKS_PER_SECOND: u32 = 60;
pub const MAX_PLAY_TIME: u32 = 0xcdfe5ff;

/// The online match poweroff flag in the small region (RJ US
/// `0x021002a5`). An online Wi-Fi battle sets it to 1 and saves the small
/// region as it starts (ov111 `func_ov111_02166a88`, only when the
/// battle setup's mode byte is 1), then clears it and saves again after
/// the battle (ov115 `func_ov115_02166148`). Still set at boot means the
/// console was turned off mid-match: the title screen (ov107
/// `func_ov107_02166e54`) shows the disconnect warning (ov136), which
/// clears it and adds to [`NULL_MATCHES`].
const ONLINE_POWEROFF: usize = 0x41;
/// Mega Man's null match count in the small region (RJ US `0x021002ac`,
/// a u8): one per disconnect warning (ov136 `func_ov136_021660b4`, which
/// picks the warning by it: 0, 1, 2, then 3 and more), stopping at
/// [`MAX_NULL_MATCHES`]. The stats refresh (`func_0202cb08`) copies it
/// into Mega Man's profile +0x5e, the "NulMtch" his profile page shows.
const NULL_MATCHES: usize = 0x48;
pub const MAX_NULL_MATCHES: u16 = 99;

/// The title screen's 8 marks, each lit by its game flags: all of them
/// when there are several, the version's own for the one the versions
/// split (Black Ace 0x18c5, Red Joker 0x18c6, checked on the 12 dumps).
/// The title screen (ov012, RJ US `0x0212e3e0` on) draws them, and
/// `func_02009574` counts them the same way. Which mark is which: the
/// sprite each one shows (`title_local.bin` entry 3, animations 0-5 and
/// 7: S, M, G, SS, AJ, Σ, Rogue; the version emblem is `title.bin` entry
/// 17), and The Rockman EXE Zone's list.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MainMenuStar {
    /// The Black Ace / Red Joker emblem: the story's final boss beaten.
    Emblem,
    /// S COMP: Standard Class cards complete in the Library.
    StandardComplete,
    /// M COMP: Mega Class cards complete in the Library.
    MegaComplete,
    /// G COMP: Giga Class cards complete in the Library.
    GigaComplete,
    /// SS: Sirius beaten in the Black Hole Server.
    Sirius,
    /// AJ: AcidAceBB (Black Ace) or DreadJokerRR (Red Joker) beaten.
    AceJoker,
    /// Σ: MoonDestroyerΣ, ApolloFlameΣ and SiriusΣ beaten.
    Sigma,
    /// Rogue: RogueZZ beaten.
    Rogue,
}

/// The marks as the title screen places them, left to right: the top
/// row (gold) M, S, the emblem, G, SS; the bottom row (silver) AJ, Σ,
/// Rogue.
pub const MAIN_MENU_STARS: [MainMenuStar; 8] = [
    MainMenuStar::MegaComplete,
    MainMenuStar::StandardComplete,
    MainMenuStar::Emblem,
    MainMenuStar::GigaComplete,
    MainMenuStar::Sirius,
    MainMenuStar::AceJoker,
    MainMenuStar::Sigma,
    MainMenuStar::Rogue,
];

impl MainMenuStar {
    /// The flags that light it, for `version`.
    pub fn flags(self, version: Version) -> &'static [usize] {
        match self {
            MainMenuStar::Emblem => &[0x89f],
            MainMenuStar::StandardComplete => &[0x15c0],
            MainMenuStar::MegaComplete => &[0x15c1],
            MainMenuStar::GigaComplete => &[0x15c2],
            MainMenuStar::Sirius => &[0x1888],
            MainMenuStar::AceJoker => match version {
                Version::BlackAce => &[0x18c5],
                Version::RedJoker => &[0x18c6],
            },
            MainMenuStar::Sigma => &[0x18cb, 0x18cf, 0x18c8],
            MainMenuStar::Rogue => &[0x18ca],
        }
    }

    /// On the bottom row (silver)?
    pub fn bottom_row(self) -> bool {
        matches!(self, MainMenuStar::AceJoker | MainMenuStar::Sigma | MainMenuStar::Rogue)
    }
}

fn u32_at(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

fn u16_at(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(buf[offset..offset + 2].try_into().unwrap())
}

/// `N` u16s from `offset` on, as `buf` holds them.
fn u16s_at<const N: usize>(buf: &[u8], offset: usize) -> [u16; N] {
    std::array::from_fn(|i| u16_at(buf, offset + i * 2))
}

fn put_u32(buf: &mut [u8], offset: usize, v: u32) {
    buf[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u16(buf: &mut [u8], offset: usize, v: u16) {
    buf[offset..offset + 2].copy_from_slice(&v.to_le_bytes());
}

/// The game's flags: flag n is bit n & 15 of the u16 n >> 4.
const FLAGS: usize = 0x3d4c;

/// Zenny, a u32.
const ZENNY: usize = 0x6d4;
/// Zenny's check (u32): Zenny XORed with this key.
const ZENNY_CHECK: usize = 0x6d8;
const ZENNY_CHECK_KEY: u32 = 0x02312890;

/// Mega Man's max HP (u16) and the equipped folder (u8, 0-3).
const MAX_HP: usize = 0x00c;
const EQUIPPED_FOLDER: usize = 0x00e;

/// The equipped Mega Weapon (u16 item ID 0x1800-0x1815), and a byte per
/// Mega Weapon, owned or not (item list 3; RE notes `docs/save.md`).
const MEGA_WEAPON: usize = 0x010;
const MEGA_WEAPONS_OWNED: usize = 0x741;

/// Item list 2 (items 0x1000 + n): a count byte per item, 0-99
/// (`ItemList2_SetCount`).
const KEY_ITEMS: usize = 0x6f0;
pub const MAX_KEY_ITEM_COUNT: u8 = 99;
/// Item list 2's Mr. Hertz (item 0x1008, the Hertzes saved, which Mr.
/// Hertz's square counts) and Noise Frag (0x100d, the Noise Frag
/// Trader's currency).
pub const MR_HERTZ: usize = 8;
pub const NOISE_FRAG: usize = 13;

/// The Sub Card list (item list 4, `ItemList4_SetCount`): 6 count bytes
/// (SmEnrgy, LrgEnrgy, D.Enrgy, Unlocker, Cloaker, SrchEye), a clean flag
/// byte at +7, and the counts' sum (u32 at +8), kept up with each count.
/// The game lowers the flag when the counts add up to more than the sum
/// it kept.
const SUB_CARD_LIST: usize = 0x758;
const SUB_CARD_LIST_COUNTS: usize = 6;
const SUB_CARD_LIST_CLEAN: usize = SUB_CARD_LIST + 7;
const SUB_CARD_LIST_CLEAN_VALUE: u8 = 0xac;
const SUB_CARD_LIST_TOTAL: usize = SUB_CARD_LIST + 8;
pub const NUM_SUB_CARDS: usize = SUB_CARD_LIST_COUNTS;
/// The most of one Sub Card the game keeps.
pub const MAX_SUB_CARD_COUNT: u8 = 99;

/// The battle camera mode picked on the battle pause screen (Left/Right
/// step it 0 -> 1 -> 2 and wrap): 0 Normal, 1 Side, 2 Off (no camera move
/// when Mega Man steps forward to use a card). Same offset in all 4
/// versions (BA JP RAM 0x020f9db8). Pause is blocked in link battles, so
/// there the saved value is what each DS uses.
const BATTLE_CAMERA: usize = 0x7118;
/// How many battle camera modes there are ([`Save::battle_camera`]).
pub const NUM_CAMERA_MODES: u8 = 3;

/// The counts of items 0x2800 (HP Memory) and 0x2801, a byte each.
const HP_MEMORY_COUNTS: usize = 0x768;
/// The kinds of HP Memory: items 0x2800 (HPMem10) and 0x2801 (HPMem20).
pub const NUM_HP_MEMORY_KINDS: usize = 2;
/// The MAX HP one HP Memory of each kind adds.
pub const HP_MEMORY_HP: [u32; NUM_HP_MEMORY_KINDS] = [10, 20];
/// The most of each kind the game keeps (`ItemList5_SetCount`).
pub const MAX_HP_MEMORIES: u8 = 30;
const MAX_BASE_HP: u32 = 1000;

#[derive(Clone)]
pub struct Save {
    /// The whole flash, as loaded; a file that is edited is written back
    /// into it on the way out.
    flash: Vec<u8>,
    version: Version,
    /// Which file this is: 0 DATA01, 1 DATA02.
    file: usize,
    /// The file, decoded.
    data: Vec<u8>,
    /// Whether `data` changed since it was read: an untouched save goes
    /// back out as the same bytes it came in as.
    edited: bool,
    /// The small region's 0x50 bytes, when it reads; written back with
    /// the file when `small_edited`.
    small: Option<Vec<u8>>,
    small_edited: bool,
    /// What [`Save::set_card_list_fixed`] overwrote, so marking the list
    /// as cheated puts it back: each entry's count and check byte as they
    /// were.
    card_list_before_fix: Option<Vec<(u8, u8)>>,
}

impl Save {
    /// The play time in 1/60 s ticks, if the small region reads.
    pub fn play_time(&self) -> Option<u32> {
        self.small.as_ref().map(|small| u32_at(small, PLAY_TIME))
    }

    /// Set the play time, at most [`MAX_PLAY_TIME`] as the game's tick
    /// stops it. Nothing when the small region doesn't read.
    pub fn set_play_time(&mut self, ticks: u32) {
        self.edit_small(|small| put_u32(small, PLAY_TIME, ticks.min(MAX_PLAY_TIME)));
    }

    /// Run `f` on the small region's bytes and mark them edited. Nothing
    /// when the small region doesn't read.
    fn edit_small(&mut self, f: impl FnOnce(&mut Vec<u8>)) {
        if let Some(small) = self.small.as_mut() {
            f(small);
            self.small_edited = true;
        }
    }

    /// Whether a main menu star is lit.
    pub fn main_menu_star(&self, star: MainMenuStar) -> bool {
        star.flags(self.version).iter().all(|&f| self.flag(f))
    }

    /// Light a main menu star (all its flags) or put it out. Putting out
    /// the split star clears both versions' flags.
    pub fn set_main_menu_star(&mut self, star: MainMenuStar, on: bool) {
        let flags: &[usize] = match (star, on) {
            (MainMenuStar::AceJoker, false) => &[0x18c5, 0x18c6],
            _ => star.flags(self.version),
        };
        for &f in flags {
            self.set_flag(f, on);
        }
        self.edited = true;
    }

    /// The decoded file (`gSaveData`).
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn max_hp(&self) -> u16 {
        u16_at(&self.data, MAX_HP)
    }

    /// How many HP Memories of `kind` (0 HPMem10, 1 HPMem20) are
    /// collected, as stored.
    pub fn hp_memories(&self, kind: usize) -> u8 {
        self.data[HP_MEMORY_COUNTS + kind]
    }

    /// Set how many HP Memories of `kind` are collected, at most
    /// [`MAX_HP_MEMORIES`] as the game's item code keeps it.
    pub fn set_hp_memories(&mut self, kind: usize, count: u8) {
        if kind < NUM_HP_MEMORY_KINDS {
            self.data[HP_MEMORY_COUNTS + kind] = count.min(MAX_HP_MEMORIES);
            self.edited = true;
        }
    }

    /// Max HP before the abilities and Noise Cards: 100, plus 10 per HP
    /// Memory and 20 per item 0x2801, at most 1000 (`Player_ComputeMaxHp`).
    /// The item code keeps each count at 30 or less, but this reads the
    /// count as stored (an edited save may hold more, and the game's max
    /// HP counts all of them).
    pub fn base_hp(&self) -> u32 {
        let count = |item: usize| self.hp_memories(item) as u32;
        (100 + 10 * count(0) + 20 * count(1)).min(MAX_BASE_HP)
    }

    /// The equipped Mega Weapon's item ID, as the save holds it.
    pub fn mega_weapon(&self) -> u16 {
        u16_at(&self.data, MEGA_WEAPON)
    }

    /// The Mega Weapon battles use: Pointed Fangs when the equipped one
    /// isn't owned or isn't one (`Player_SetMegaWeaponStats`).
    pub fn mega_weapon_in_battle(&self) -> u16 {
        let id = self.mega_weapon();
        if self.mega_weapon_owned(id) {
            id
        } else {
            crate::rom::FIRST_MEGA_WEAPON
        }
    }

    fn mega_weapon_index(id: u16) -> Option<usize> {
        let index = id.checked_sub(crate::rom::FIRST_MEGA_WEAPON)? as usize;
        (index < crate::rom::NUM_MEGA_WEAPONS).then_some(index)
    }

    /// Whether item list 3 holds Mega Weapon `id`.
    pub fn mega_weapon_owned(&self, id: u16) -> bool {
        Self::mega_weapon_index(id).is_some_and(|i| self.data[MEGA_WEAPONS_OWNED + i] != 0)
    }

    /// Equip Mega Weapon `id`, marking it owned so battles use it.
    pub fn set_mega_weapon(&mut self, id: u16) {
        let Some(index) = Self::mega_weapon_index(id) else {
            return;
        };
        put_u16(&mut self.data, MEGA_WEAPON, id);
        if self.data[MEGA_WEAPONS_OWNED + index] == 0 {
            self.data[MEGA_WEAPONS_OWNED + index] = 1;
        }
        self.edited = true;
    }

    /// Where game flag `flag` is: the u16 at [`FLAGS`] + 2 * (`flag >> 4`).
    fn flag_at(flag: usize) -> usize {
        FLAGS + 2 * (flag >> 4)
    }

    /// Game flag `flag`: bit `flag & 15` of the u16 at [`FLAGS`] + 2 * (`flag >> 4`).
    fn flag(&self, flag: usize) -> bool {
        u16_at(&self.data, Self::flag_at(flag)) & 1 << (flag & 15) != 0
    }

    pub fn zenny(&self) -> u32 {
        u32_at(&self.data, ZENNY)
    }

    pub fn set_zenny(&mut self, zenny: u32) {
        put_u32(&mut self.data, ZENNY, zenny);
        put_u32(&mut self.data, ZENNY_CHECK, zenny ^ ZENNY_CHECK_KEY);
        self.edited = true;
    }

    /// Write `len` u16s at `at`: `values`, then zeros past their end.
    /// Values past `len` are not written.
    fn put_u16s(&mut self, at: usize, values: &[u16], len: usize) {
        for i in 0..len {
            put_u16(&mut self.data, at + i * 2, values.get(i).copied().unwrap_or(0));
        }
    }

    /// Replace the u16 at `at` with what `f` makes of it.
    fn map_u16(&mut self, at: usize, f: impl Fn(u16) -> u16) {
        let value = f(u16_at(&self.data, at));
        put_u16(&mut self.data, at, value);
    }

    /// Whether the online match poweroff flag is set ([`ONLINE_POWEROFF`]),
    /// None when the small region doesn't read.
    pub fn online_poweroff(&self) -> Option<bool> {
        self.small.as_ref().map(|small| small[ONLINE_POWEROFF] != 0)
    }

    /// Set or clear the online match poweroff flag. Nothing when the small
    /// region doesn't read.
    pub fn set_online_poweroff(&mut self, on: bool) {
        self.edit_small(|small| small[ONLINE_POWEROFF] = on as u8);
    }

    fn set_flag(&mut self, flag: usize, on: bool) {
        let at = Self::flag_at(flag);
        let bits = u16_at(&self.data, at) & !(1 << (flag & 15)) | (on as u16) << (flag & 15);
        put_u16(&mut self.data, at, bits);
    }

    /// Swap game flags `a` and `b`.
    fn swap_flags(&mut self, a: usize, b: usize) {
        let (x, y) = (self.flag(a), self.flag(b));
        self.set_flag(a, y);
        self.set_flag(b, x);
    }

    /// The battle camera mode as saved: 0 Normal, 1 Side, 2 Off; anything
    /// else is out of the game's range (the battle treats it as Normal).
    pub fn battle_camera(&self) -> u8 {
        self.data[BATTLE_CAMERA]
    }

    /// Set it, one of the [`NUM_CAMERA_MODES`] modes.
    pub fn set_battle_camera(&mut self, mode: u8) {
        if mode < NUM_CAMERA_MODES {
            self.data[BATTLE_CAMERA] = mode;
            self.edited = true;
        }
    }

    /// How many of item list 2's item `n` (item 0x1000 + n; see
    /// [`MR_HERTZ`], [`NOISE_FRAG`]) the save holds.
    pub fn key_item_count(&self, n: usize) -> u8 {
        self.data[KEY_ITEMS + n]
    }

    /// Set it, at most [`MAX_KEY_ITEM_COUNT`] as the game keeps it.
    pub fn set_key_item_count(&mut self, n: usize, count: u8) {
        self.data[KEY_ITEMS + n] = count.min(MAX_KEY_ITEM_COUNT);
        self.edited = true;
    }

    /// How many of Sub Card `n` (0-5: SmEnrgy, LrgEnrgy, D.Enrgy,
    /// Unlocker, Cloaker, SrchEye) the save holds.
    pub fn sub_card_count(&self, n: usize) -> u8 {
        if n < NUM_SUB_CARDS { self.data[SUB_CARD_LIST + n] } else { 0 }
    }

    /// Set how many of Sub Card `n` the save holds (at most 99), moving
    /// the count total at +0x760 by as much, as `ItemList4_SetCount`
    /// does, so the list check doesn't change.
    pub fn set_sub_card_count(&mut self, n: usize, count: u8) {
        if n >= NUM_SUB_CARDS {
            return;
        }
        let count = count.min(MAX_SUB_CARD_COUNT);
        let old = self.data[SUB_CARD_LIST + n] as u32;
        let total = u32_at(&self.data, SUB_CARD_LIST_TOTAL);
        put_u32(&mut self.data, SUB_CARD_LIST_TOTAL, (total + count as u32).saturating_sub(old));
        self.data[SUB_CARD_LIST + n] = count;
        self.edited = true;
    }

    fn sub_card_sum(&self) -> u32 {
        self.data[SUB_CARD_LIST..SUB_CARD_LIST + SUB_CARD_LIST_COUNTS].iter().map(|c| *c as u32).sum()
    }
}
