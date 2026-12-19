//! Each build's addresses, and the battle's states read from them.

use sango_backend_melonds::Nds;

/// One build's addresses (`docs/spectator_hiding.md`'s table).
pub(super) struct Addrs {
    /// Battle object: +0x00 1 while fighting, +0x07 2 while this
    /// console's Custom Screen is open, +0x0a this console's side.
    pub(super) battle: u32,
    /// Custom Screen object: +0x04 == 2 && +0x05 == 2 once OK is pressed.
    pub(super) custom: u32,
    pub(super) sound_play_se: u32,
    /// The ARM7 sound driver's work area (`SNDi_Work`, in ARM7 memory):
    /// 16 channels of 0x54 bytes, then 16 players of 0x24 from +0x540,
    /// then 32 tracks of 0x40 from +0x780. The same for both carts of a
    /// region; US's 0x1c8 further on.
    pub(super) sound_work: u32,
    /// The ARM9 sound engine's globals: +8 its work area, which holds the
    /// 16 sound slots ([`snd::SLOTS`]); the request queue's header just
    /// before ([`snd::QUEUE_HEADER`]).
    ///
    /// [`snd::SLOTS`]: super::sound::snd::SLOTS
    /// [`snd::QUEUE_HEADER`]: super::sound::snd::QUEUE_HEADER
    pub(super) sound_engine: u32,
    /// `gSoundManager`, the game's music manager: +0x180c + 2 n the song
    /// its music slot n was last given (u16, 0xffff none), written before
    /// the song's request is queued. Battles play theirs in slot 1
    /// ([`snd::BATTLE_SONG`]).
    ///
    /// [`snd::BATTLE_SONG`]: super::sound::snd::BATTLE_SONG
    pub(super) sound_manager: u32,
    /// The Lock-On markers' class vtable.
    pub(super) marker_vtable: u32,
    /// Object handle table: handle * 8 -> object.
    pub(super) handles: u32,
    /// The ov157 NNS model draw (ARM): r1 = render object = model +0x7c.
    /// Every model is drawn through it, the Lock-On markers included.
    pub(super) model_draw: u32,
    /// Player objects, by slot (pointers).
    pub(super) players: u32,
    /// HUD object: the current card's ID at +0x798 (u16).
    pub(super) hud: u32,
    /// `gBattleCards`: 16 bytes per card from ID 1, class in byte 0's
    /// low 2 bits (0/1 Standard, 2 Mega, 3 Giga).
    pub(super) cards: u32,
    /// The card bar's name font's header (static ARM9 data): u8 width,
    /// u8 height, u16 glyph count, u32 glyph table (8 bytes a glyph: u16
    /// code, u8 width, u8 0, u32 4bpp bitmap, sorted by code).
    pub(super) font: u32,
    /// Where the game keeps background 3's map in main memory, copied to
    /// video memory every battle step: RJ US's and BA JP's seen, RJ JP's
    /// and BA US's by the same shift as between the other builds' (unseen,
    /// so checked against video memory before use, and looked for near
    /// there, [`find_shadow`]).
    ///
    /// [`find_shadow`]: super::banner::find_shadow
    pub(super) bg3_shadow: u32,
    pub(super) bg3_shadow_seen: bool,
}

const US_RJ: Addrs = Addrs {
    battle: 0x021897ac,
    custom: 0x02192a44,
    sound_play_se: 0x0201add0,
    sound_work: 0x0380_7ee0,
    sound_engine: 0x020e_8f34,
    sound_manager: 0x0210_691c,
    marker_vtable: 0x02183900,
    handles: 0x0219604c,
    model_draw: 0x01ffa81c,
    players: 0x0219_5ef4,
    hud: 0x021909d0,
    cards: 0x020d18e4,
    font: 0x020e27f4,
    bg3_shadow: 0x020f136c,
    bg3_shadow_seen: true,
};
const US_BA: Addrs = Addrs {
    battle: 0x0218978c,
    custom: 0x02192a24,
    sound_play_se: 0x0201add0,
    sound_work: 0x0380_7ee0,
    sound_engine: 0x020e_8f14,
    sound_manager: 0x0210_68fc,
    marker_vtable: 0x021838e0,
    handles: 0x0219602c,
    model_draw: 0x01ffa81c,
    players: 0x0219_5ed4,
    hud: 0x021909b0,
    cards: 0x020d18cc,
    font: 0x020e27d4,
    bg3_shadow: 0x020f134c,
    bg3_shadow_seen: false,
};
const JP_RJ: Addrs = Addrs {
    battle: 0x021832cc,
    custom: 0x0218c35c,
    sound_play_se: 0x0201ad94,
    sound_work: 0x0380_7d18,
    sound_engine: 0x020e_2f74,
    sound_manager: 0x0210_08dc,
    marker_vtable: 0x0217d41c,
    handles: 0x0218f93c,
    model_draw: 0x01ffa7dc,
    players: 0x0218_f7e4,
    hud: 0x0218a2e8,
    cards: 0x020ca93c,
    font: 0x020db870,
    bg3_shadow: 0x020eb3ac,
    bg3_shadow_seen: false,
};
const JP_BA: Addrs = Addrs {
    battle: 0x0218328c,
    custom: 0x0218c31c,
    sound_play_se: 0x0201ad94,
    sound_work: 0x0380_7d18,
    sound_engine: 0x020e_2f54,
    sound_manager: 0x0210_08bc,
    marker_vtable: 0x0217d3dc,
    handles: 0x0218f8fc,
    model_draw: 0x01ffa7dc,
    players: 0x0218_f7a4,
    hud: 0x0218a2a8,
    cards: 0x020ca924,
    font: 0x020db850,
    bg3_shadow: 0x020eb38c,
    bg3_shadow_seen: true,
};

pub(super) const HEADER_GAME_CODE: u32 = 0x027f_fe0c;

pub(super) fn addrs_of(nds: &mut Nds) -> Option<&'static Addrs> {
    match &nds.read32(HEADER_GAME_CODE).to_le_bytes() {
        b"CRRE" => Some(&US_RJ),
        b"CRBE" => Some(&US_BA),
        b"CRRJ" => Some(&JP_RJ),
        b"CRBJ" => Some(&JP_BA),
        _ => None,
    }
}

/// This console's player has pressed OK on the Custom Screen: the
/// Custom Screen object's step 2 with sub-step 2 for a moment, then 7
/// until it closes. Only meaningful while the Custom Screen is open.
pub(crate) fn custom_ok_pressed(nds: &mut Nds) -> bool {
    let Some(a) = addrs_of(nds) else { return false };
    let step = nds.read8(a.custom + 0x04);
    step == 7 || (step == 2 && nds.read8(a.custom + 0x05) == 2)
}

pub(super) const FIGHTING: u8 = 1;
/// The battle over (a player deleted): both consoles keep the battle's
/// screens up for about 220 ticks, until the results, the touch screen's
/// Custom Screen with the next cards and the top screen's Noise number
/// (and the bar, its first few frames) included (battle +0x00, seen on
/// a recorded match).
pub(super) const BATTLE_OVER: u8 = 2;
pub(super) const IN_CUSTOM: u8 = 2;

pub(super) fn in_ram(p: u32) -> bool {
    (0x0200_0000..0x0240_0000).contains(&p)
}
