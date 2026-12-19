//! Where the decoded file keeps its plain fields, their limits, and the
//! byte helpers that read and write them.

/// The play time in the small region: a u32 count of 1/60 s ticks
/// (RJ US `0x021002a8`, +1 per frame). The tick (ITCM `func_01ff8000`)
/// stops it at [`MAX_PLAY_TIME`], 999:59:59.99. The menu's status page
/// (ov003 `func_ov003_0212cfb4`) reads it through `func_02009170`, which
/// splits it into hours (216000 ticks), minutes (3600), seconds (60), and
/// shows only hours and minutes; anything past the cap reads 999:59.
pub(super) const PLAY_TIME: usize = 0x44;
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
pub(super) const ONLINE_POWEROFF: usize = 0x41;
/// Mega Man's null match count in the small region (RJ US `0x021002ac`,
/// a u8): one per disconnect warning (ov136 `func_ov136_021660b4`, which
/// picks the warning by it: 0, 1, 2, then 3 and more), stopping at
/// [`MAX_NULL_MATCHES`]. The stats refresh (`func_0202cb08`) copies it
/// into Mega Man's profile +0x5e, the "NulMtch" his profile page shows.
pub(super) const NULL_MATCHES: usize = 0x48;
pub const MAX_NULL_MATCHES: u16 = 99;

pub(super) fn u32_at(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

pub(super) fn u16_at(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(buf[offset..offset + 2].try_into().unwrap())
}

/// `N` u16s from `offset` on, as `buf` holds them.
pub(super) fn u16s_at<const N: usize>(buf: &[u8], offset: usize) -> [u16; N] {
    std::array::from_fn(|i| u16_at(buf, offset + i * 2))
}

pub(super) fn put_u32(buf: &mut [u8], offset: usize, v: u32) {
    buf[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
}

pub(super) fn put_u16(buf: &mut [u8], offset: usize, v: u16) {
    buf[offset..offset + 2].copy_from_slice(&v.to_le_bytes());
}

/// The game's flags: flag n is bit n & 15 of the u16 n >> 4.
pub(super) const FLAGS: usize = 0x3d4c;

/// Zenny, a u32.
pub(super) const ZENNY: usize = 0x6d4;
/// Zenny's check (u32): Zenny XORed with this key.
pub(super) const ZENNY_CHECK: usize = 0x6d8;
pub(super) const ZENNY_CHECK_KEY: u32 = 0x02312890;

/// Mega Man's max HP (u16) and the equipped folder (u8, 0-3).
pub(super) const MAX_HP: usize = 0x00c;
pub(super) const EQUIPPED_FOLDER: usize = 0x00e;

/// The equipped Mega Weapon (u16 item ID 0x1800-0x1815), and a byte per
/// Mega Weapon, owned or not (item list 3; RE notes `docs/save.md`).
pub(super) const MEGA_WEAPON: usize = 0x010;
pub(super) const MEGA_WEAPONS_OWNED: usize = 0x741;

/// Item list 2 (items 0x1000 + n): a count byte per item, 0-99
/// (`ItemList2_SetCount`).
pub(super) const KEY_ITEMS: usize = 0x6f0;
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
pub(super) const SUB_CARD_LIST: usize = 0x758;
pub(super) const SUB_CARD_LIST_COUNTS: usize = 6;
pub(super) const SUB_CARD_LIST_CLEAN: usize = SUB_CARD_LIST + 7;
pub(super) const SUB_CARD_LIST_CLEAN_VALUE: u8 = 0xac;
pub(super) const SUB_CARD_LIST_TOTAL: usize = SUB_CARD_LIST + 8;
pub const NUM_SUB_CARDS: usize = SUB_CARD_LIST_COUNTS;
/// The most of one Sub Card the game keeps.
pub const MAX_SUB_CARD_COUNT: u8 = 99;

/// The battle camera mode picked on the battle pause screen (Left/Right
/// step it 0 -> 1 -> 2 and wrap): 0 Normal, 1 Side, 2 Off (no camera move
/// when Mega Man steps forward to use a card). Same offset in all 4
/// versions (BA JP RAM 0x020f9db8). Pause is blocked in link battles, so
/// there the saved value is what each DS uses.
pub(super) const BATTLE_CAMERA: usize = 0x7118;
/// How many battle camera modes there are ([`Save::battle_camera`]).
pub const NUM_CAMERA_MODES: u8 = 3;

/// The counts of items 0x2800 (HP Memory) and 0x2801, a byte each.
pub(super) const HP_MEMORY_COUNTS: usize = 0x768;
/// The kinds of HP Memory: items 0x2800 (HPMem10) and 0x2801 (HPMem20).
pub const NUM_HP_MEMORY_KINDS: usize = 2;
/// The MAX HP one HP Memory of each kind adds.
pub const HP_MEMORY_HP: [u32; NUM_HP_MEMORY_KINDS] = [10, 20];
/// The most of each kind the game keeps (`ItemList5_SetCount`).
pub const MAX_HP_MEMORIES: u8 = 30;
pub(super) const MAX_BASE_HP: u32 = 1000;
