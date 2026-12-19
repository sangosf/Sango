//! The game's battle objects: the fields and values the telemetry poller
//! and the priming traps read.

/// The Custom Gauge's value once it is full: the Custom Screen may be
/// opened (`RAMOffsets::custom_gauge`).
pub(super) const CUSTOM_GAUGE_FULL: u32 = 0x4000;

/// Battle state byte: a round running (Custom Screen or fighting).
pub(super) const BATTLE_ROUND: u8 = 1;
/// `battle::CUSTOM` while this console's own Custom Screen is open.
pub(super) const CUSTOM_OPEN: u8 = 2;

/// Fields of the battle state object (`RAMOffsets::battle`, ov8).
pub(super) mod battle {
    /// This console's own side index (the host's console reads 1, the
    /// client's 0 on this route).
    pub const LOCAL_SIDE: u32 = 0x0a;
    /// 2 while this console's own Custom Screen is open, 1 while fighting.
    pub const CUSTOM: u32 = 0x07;
    /// Round outcome, this console's view: 1 won, 2 lost, 3 neither.
    pub const ROUND_OUTCOME: u32 = 0x18;
    /// The record this console sends each battle frame: u16 pad, u32
    /// flags at +4, u32 RNG2 word at +8. Written at the end of the
    /// frame (`0x0212ca4c`), after the pads were fed.
    pub const OUT_RECORD: u32 = 0x298;
    /// The two consoles' input slots, 12 bytes each, the same layout,
    /// indexed by wireless aid (the host's is slot 0), which is NOT the
    /// battle side: the host may play either side. Filled from the comm
    /// layer at the frame's start;
    /// their pads are fed to the players at its end.
    pub const SLOTS: u32 = 0x2a4;
    pub const SLOT_SIZE: u32 = 12;
}

/// Fields of a player object (pointed to from `RAMOffsets::players`).
pub(super) mod player_obj {
    /// Which side this player is (0 or 1); matches `battle::LOCAL_SIDE`.
    pub const SIDE: u32 = 0x28;
    /// The lane the player stands in.
    pub const LANE: u32 = 0x54;
    /// HP, then max HP at +2.
    pub const HP: u32 = 0xf4;
    /// The HP Bug drain's step counter (u8; RE notes
    /// docs/hp_bug_noise_jitter.md).
    pub const HP_BUG_COUNTER: u32 = 0x100;
    /// A pointer to the player's hit record, whose u16 at +0x58 is the
    /// HP Bug level (0-4).
    pub const HIT_RECORD: u32 = 0x10c;
    pub const HIT_RECORD_HP_BUG: u32 = 0x58;
    /// The card being used: a pointer to its attack request.
    pub const CARD_ATTACK: u32 = 0x134;
}

/// Fields of a card's attack request (0x2c bytes, copied from the hand
/// when the card is taken).
pub(super) mod attack_request {
    /// The card ID, as the ROM's card table numbers it.
    pub const CARD_ID: u32 = 0x08;
}
