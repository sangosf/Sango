//! The walk's and the feed's constants: the game's own values, and how
//! the walk and the alignment are tuned.

/// Printer flags: waiting for a confirm, or a choice open.
pub(super) const PRINTER_WANTS_CONFIRM: u8 = 0x24;
/// A in the pressed word.
pub(super) const CONFIRM: u16 = 0x0001;

/// File select row: 0 is DATA01. (Which file a cart plays is not read
/// out of the save yet.)
pub(super) const FILE_ROW: u8 = 0;
pub(super) const FILE_ROW_FIELD: u32 = 0x1a;
/// CONTINUE: cursor 1, in the object and in r4.
pub(super) const CONTINUE_FIELD: u32 = 0x1b;
pub(super) const CONTINUE_ROW: u32 = 1;
/// The field subscreen's Menu widget hit code.
pub(super) const MENU_BUTTON_CODE: u32 = 0x14;
/// The field menu's cursor word, and NETWORK's item.
pub(super) const MENU_CURSOR_FIELD: u32 = 0xfc;
pub(super) const MENU_NETWORK: u32 = 0x1f;
/// The comm screen object's fields: screen, step, cursor, hosts found.
pub(super) const COMM_SCREEN: u32 = 0x94;
pub(super) const COMM_STEP: u32 = 0xd8;
pub(super) const COMM_CURSOR: u32 = 0x84;
pub(super) const COMM_HOSTS: u32 = 0xb7;
/// The client's list: host row 0, retried after this many polls of
/// its screen if the host has not been joined by then.
pub(super) const RETRY_COOLDOWN: u32 = 300;
/// What the comm manager's link state reads once associated.
pub(super) const LINK_CONNECTED: u8 = 0x0b;
/// The battle object as the lifecycle sites hold it.
pub(super) const BATTLE_REG_ROUND_START: u32 = 5;
pub(super) const BATTLE_REG: u32 = 4;
/// The player object at the card-use site.
pub(super) const CARD_USE_PLAYER_REG: u32 = 4;
/// The ARM7 backup server's wait-for-ready, and the cap on its
/// pre-poll delay (one tick, not zero, as for EXE OSS).
pub(super) const ARM7_FLASH_WAIT: u32 = 0x0380_272c;
/// The wireless V-sync's VCOUNT stores (ARM): the host's (`strhlt r1,
/// [r2]`) and the client's catch-up (`strh r2, [r1]`), see
/// `Layout::steady_frame_traps7`.
pub(super) const VSYNC_STORES7: [(u32, u32); 2] = [(0x027e_5fb8, 0xb1c2_10b0), (0x027e_5e18, 0xe1c1_20b0)];
pub(super) const FLASH_DELAY_CAP: u32 = 1;
/// The game's pad word as the main loop builds it from the keys
/// (`0x02008678`): the ten buttons and X/Y, in Tango's bit order.
pub(super) const GAME_PAD_MASK: u32 = 0x0fff;
/// `battle::CUSTOM` while fighting (the Custom Screen closed).
pub(super) const FIGHTING: u8 = 1;
/// The battle state of a round's opening (ov8 `0x0212cdb0`): who
/// goes first, decided over the slots (RE notes docs/battle_input.md).
pub(super) const BATTLE_OPENING: u8 = 0;
/// Frames into a round before the feed runs it free of DataSharing,
/// so both consoles' records are staged before the first one.
pub(super) const FIGHTING_AFTER: u32 = 8;
/// The most ticks one console is held back to align the pair; a
/// larger gap is left alone (it isn't a fighting pair's).
pub(super) const ALIGN_MAX: i64 = 8;
/// Ticks in a row a lag must be seen before the alignment acts on it.
pub(super) const ALIGN_STABLE: u32 = 2;
/// The scene object's vblanks since its last game frame
/// (`RAMOffsets::scene` + 0x12), which the frame pacing compares with
/// the frame interval at + 0x11.
pub(super) const FRAME_VBLANKS: u32 = 0x12;
/// The frame interval those are compared with (+ 0x11; 2 in battle).
pub(super) const FRAME_INTERVAL: u32 = 0x11;

/// How long the walk may take, power-on to round start on both. The
/// measured walk takes 950 to 1100 frames, most of the spread being
/// where the client's scan lines up with the host's beacon.
pub(super) const BUDGET: u32 = 4800;

/// A screen a package puts before the game starts (the Chinese
/// Translation's splash) can wait for A with no scene set yet, so none
/// of the walk's sites run. A console still without a scene after this
/// many frames gets A tapped, `SPLASH_TAP` frames of every
/// `SPLASH_TAP_EVERY`. The game itself sets its first scene well before
/// (see the walk's log), so a cart without such a screen is walked with
/// no press at all, as before, and its matches and replays don't change.
pub(super) const SPLASH_AFTER: u32 = 240;
pub(super) const SPLASH_TAP: u32 = 2;
pub(super) const SPLASH_TAP_EVERY: u32 = 16;
