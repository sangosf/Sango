//! The [`Save`] itself, and its plain fields: play time, the main menu's
//! stars, HP, the Mega Weapon, flags, Zenny, the online flag, the battle
//! camera, key items and sub cards.

use super::*;

#[derive(Clone)]
pub struct Save {
    /// The whole flash, as loaded; a file that is edited is written back
    /// into it on the way out.
    pub(super) flash: Vec<u8>,
    pub(super) version: Version,
    /// Which file this is: 0 DATA01, 1 DATA02.
    pub(super) file: usize,
    /// The file, decoded.
    pub(super) data: Vec<u8>,
    /// Whether `data` changed since it was read: an untouched save goes
    /// back out as the same bytes it came in as.
    pub(super) edited: bool,
    /// The small region's 0x50 bytes, when it reads; written back with
    /// the file when `small_edited`.
    pub(super) small: Option<Vec<u8>>,
    pub(super) small_edited: bool,
    /// What [`Save::set_card_list_fixed`] overwrote, so marking the list
    /// as cheated puts it back: each entry's count and check byte as they
    /// were.
    pub(super) card_list_before_fix: Option<Vec<(u8, u8)>>,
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
    pub(super) fn flag(&self, flag: usize) -> bool {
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
    pub(super) fn put_u16s(&mut self, at: usize, values: &[u16], len: usize) {
        for i in 0..len {
            put_u16(&mut self.data, at + i * 2, values.get(i).copied().unwrap_or(0));
        }
    }

    /// Replace the u16 at `at` with what `f` makes of it.
    pub(super) fn map_u16(&mut self, at: usize, f: impl Fn(u16) -> u16) {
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

    pub(super) fn set_flag(&mut self, flag: usize, on: bool) {
        let at = Self::flag_at(flag);
        let bits = u16_at(&self.data, at) & !(1 << (flag & 15)) | (on as u16) << (flag & 15);
        put_u16(&mut self.data, at, bits);
    }

    /// Swap game flags `a` and `b`.
    pub(super) fn swap_flags(&mut self, a: usize, b: usize) {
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

    pub(super) fn sub_card_sum(&self) -> u32 {
        self.data[SUB_CARD_LIST..SUB_CARD_LIST + SUB_CARD_LIST_COUNTS].iter().map(|c| *c as u32).sum()
    }
}
