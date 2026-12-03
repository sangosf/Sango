//! Hiding a player's secrets from live spectators, on the viewer's pair
//! only: what [`tango_match::spectator::Hiding`] keeps from viewers.
//!
//! From RE notes `docs/spectator_hiding.md` (all four builds). Every
//! piece is display or sound alone, because the viewer's emulation must
//! stay the match's:
//! - traps that pick a fixed sprite frame, skip a 3D model's draw, or
//!   skip a sound request (which only queues; no caller reads its
//!   result). Never a whole HUD function: some call the battle's second
//!   RNG, whose output goes into the link record. Not a sprite's "show"
//!   either: hiding the Noise number's digits that way changed the
//!   second RNG's draws (a whole-match drift check caught it), so the
//!   number is covered on screen instead.
//! - edits of the frames the viewer is shown ([`Filter`]): the Custom
//!   Screen blanked, the top screen's banner frozen once its player is
//!   done with the Custom Screen, the card bar and the Noise number
//!   covered.
//!
//! Each console draws only its own player's Custom Screen, hand, Noise
//! number and Lock-On, so console `n` is player `n`'s and follows
//! player `n`'s setting.

use std::sync::{Arc, Mutex};
use tango_backend_melonds::{Link, Nds};
use tango_match::spectator::{self as item, Hiding};

pub type Trap = (u32, Box<dyn FnMut(&mut Nds)>);

/// How often each trap has hidden something, for checks and diagnostics:
/// Lock-On reticule draws, Lock-On arrow draws, sounds, class frames.
static HIDDEN: [std::sync::atomic::AtomicU32; 4] = [const { std::sync::atomic::AtomicU32::new(0) }; 4];

/// See [`HIDDEN`]: (reticule draws, arrow draws, sounds, class frames).
pub fn hidden_counts() -> [u32; 4] {
    HIDDEN.each_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed))
}

fn count(i: usize) {
    HIDDEN[i].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// One build's addresses (`docs/spectator_hiding.md`'s table).
struct Addrs {
    /// Battle object: +0x00 1 while fighting, +0x07 2 while this
    /// console's Custom Screen is open, +0x0a this console's side.
    battle: u32,
    /// Custom Screen object: +0x04 == 2 && +0x05 == 2 once OK is pressed.
    custom: u32,
    /// `blx` picking a class square's sprite frame (r1 = frame).
    class_frame_pick: u32,
    sound_play_se: u32,
    /// The Lock-On markers' class vtable.
    marker_vtable: u32,
    /// Object handle table: handle * 8 -> object.
    handles: u32,
    /// The ov157 NNS model draw (ARM): r1 = render object = model +0x7c.
    /// Every model is drawn through it, the Lock-On markers included.
    model_draw: u32,
    /// Player objects, by slot (pointers).
    players: u32,
    /// HUD object: the current card's ID at +0x798 (u16).
    hud: u32,
    /// `gBattleCards`: 16 bytes per card from ID 1, class in byte 0's
    /// low 2 bits (0/1 Standard, 2 Mega, 3 Giga).
    cards: u32,
    /// The card bar's name font's header (static ARM9 data): u8 width,
    /// u8 height, u16 glyph count, u32 glyph table (8 bytes a glyph: u16
    /// code, u8 width, u8 0, u32 4bpp bitmap, sorted by code).
    font: u32,
    /// Where the game keeps background 3's map in main memory, copied to
    /// video memory every battle step: RJ US's and BA JP's seen, RJ JP's
    /// and BA US's by the same shift as between the other builds' (unseen,
    /// so checked against video memory before use, and looked for near
    /// there, [`find_shadow`]).
    bg3_shadow: u32,
    bg3_shadow_seen: bool,
    /// The battle camera setting (`gSaveData` +0x7118: 0 Normal, 1 Side,
    /// 2 Off), read when Mega Man steps forward to use a card; display
    /// only (RE notes docs/save.md).
    camera: u32,
    /// The Wi-Fi Custom Screen timer (Sango runs it in every match): its
    /// count on the Custom Screen object (30 a second), and where OK
    /// clears it (`ldr r0, =count; movs r1, #0; str r1, [r5, r0]` in state
    /// 7's first step), with that code as its guard (RE notes
    /// docs/wifi_timer.md).
    timer: u32,
    timer_clear: u32,
    timer_clear_guard: u32,
}

const US_RJ: Addrs = Addrs {
    battle: 0x021897ac,
    custom: 0x02192a44,
    class_frame_pick: 0x0213a826,
    sound_play_se: 0x0201add0,
    marker_vtable: 0x02183900,
    handles: 0x0219604c,
    model_draw: 0x01ffa81c,
    players: 0x0219_5ef4,
    hud: 0x021909d0,
    cards: 0x020d18e4,
    font: 0x020e27f4,
    bg3_shadow: 0x020f136c,
    bg3_shadow_seen: true,
    camera: 0x020ffe18,
    timer: 0x2d5c,
    timer_clear: 0x02131a92,
    timer_clear_guard: 0x2100481a,
};
const US_BA: Addrs = Addrs {
    battle: 0x0218978c,
    custom: 0x02192a24,
    class_frame_pick: 0x0213a802,
    sound_play_se: 0x0201add0,
    marker_vtable: 0x021838e0,
    handles: 0x0219602c,
    model_draw: 0x01ffa81c,
    players: 0x0219_5ed4,
    hud: 0x021909b0,
    cards: 0x020d18cc,
    font: 0x020e27d4,
    bg3_shadow: 0x020f134c,
    bg3_shadow_seen: false,
    camera: 0x020ffdf8,
    timer: 0x2d5c,
    timer_clear: 0x02131a72,
    timer_clear_guard: 0x2100481a,
};
const JP_RJ: Addrs = Addrs {
    battle: 0x021832cc,
    custom: 0x0218c35c,
    class_frame_pick: 0x0213464e,
    sound_play_se: 0x0201ad94,
    marker_vtable: 0x0217d41c,
    handles: 0x0218f93c,
    model_draw: 0x01ffa7dc,
    players: 0x0218_f7e4,
    hud: 0x0218a2e8,
    cards: 0x020ca93c,
    font: 0x020db870,
    bg3_shadow: 0x020eb3ac,
    bg3_shadow_seen: false,
    camera: 0x020f9dd8,
    timer: 0x2d34,
    timer_clear: 0x0212b952,
    timer_clear_guard: 0x21004817,
};
const JP_BA: Addrs = Addrs {
    battle: 0x0218328c,
    custom: 0x0218c31c,
    class_frame_pick: 0x0213462a,
    sound_play_se: 0x0201ad94,
    marker_vtable: 0x0217d3dc,
    handles: 0x0218f8fc,
    model_draw: 0x01ffa7dc,
    players: 0x0218_f7a4,
    hud: 0x0218a2a8,
    cards: 0x020ca924,
    font: 0x020db850,
    bg3_shadow: 0x020eb38c,
    bg3_shadow_seen: true,
    camera: 0x020f9db8,
    timer: 0x2d34,
    timer_clear: 0x0212b932,
    timer_clear_guard: 0x21004817,
};

const HEADER_GAME_CODE: u32 = 0x027f_fe0c;

fn addrs_of(nds: &mut Nds) -> Option<&'static Addrs> {
    match &nds.read32(HEADER_GAME_CODE).to_le_bytes() {
        b"CRRE" => Some(&US_RJ),
        b"CRBE" => Some(&US_BA),
        b"CRRJ" => Some(&JP_RJ),
        b"CRBJ" => Some(&JP_BA),
        _ => None,
    }
}

const FIGHTING: u8 = 1;
const IN_CUSTOM: u8 = 2;
/// The Custom Screen opening: both consoles play it as the turn ends,
/// the same for both players, so it tells nothing (seen on a recorded RJ
/// US match: the first sound with battle +0x07 at 2 and the screen's step
/// at 0; the OK is 0x8a).
const SE_CUSTOM_OPEN: u32 = 0x185;

/// The Lock-On sounds: acquired (reticule), and every 10 frames while
/// the type's arrows show.
const SE_LOCK_ON: u32 = 0x178;
const SE_LOCK_ON_TYPE: u32 = 0x177;
/// Player object -> its hand object; hand +0x0a the reticule's handle,
/// +0x0b the arrows'; object +0xa0 its model instance.
const PLAYER_HAND: u32 = 0x15c;
const HAND_RETICULE: u32 = 0x0a;
const HAND_ARROWS: u32 = 0x0b;
const OBJ_MODEL: u32 = 0xa0;
const RENDER_OBJ: u32 = 0x7c;
/// NNS_G3dRenderObj's flag NOGECMD (flags at +0): the draw does all its
/// work but sends no geometry commands.
const RENDER_NO_OUTPUT: u32 = 0x2;
/// The class squares' frame a hidden class shows: Standard's (Mega's
/// is 1; 0 is blue).
const NEUTRAL_CLASS_FRAME: u32 = 2;

fn in_ram(p: u32) -> bool {
    (0x0200_0000..0x0240_0000).contains(&p)
}

/// The local player's object on this console (its side is battle +0x0a).
fn local_player(nds: &mut Nds, a: &Addrs) -> Option<u32> {
    let side = nds.read8(a.battle + 0x0a) & 1;
    for slot in 0..2 {
        let obj = nds.read32(a.players + 4 * slot);
        if in_ram(obj) && nds.read8(obj + 0x28) & 1 == side {
            return Some(obj);
        }
    }
    None
}

/// Whether `model` is the Lock-On marker at `field` of the local
/// player's hand.
fn is_marker(nds: &mut Nds, a: &Addrs, field: u32, model: u32) -> bool {
    // Only +0xa0: +0x1e4 often holds the other marker's model, so
    // matching it would hide the arrows with the reticule (or back).
    marker_obj(nds, a, field).is_some_and(|obj| nds.read32(obj + OBJ_MODEL) == model)
}

/// The Lock-On marker object at `field` of the local player's hand, if
/// one stands.
fn marker_obj(nds: &mut Nds, a: &Addrs, field: u32) -> Option<u32> {
    let player = local_player(nds, a)?;
    let hand = nds.read32(player + PLAYER_HAND);
    if !in_ram(hand) {
        return None;
    }
    let handle = nds.read8(hand + field) as u32;
    if handle == 0 || handle == 0xff {
        return None;
    }
    let obj = nds.read32(a.handles + handle * 8);
    if !in_ram(obj) || nds.read32(obj) != a.marker_vtable {
        return None;
    }
    Some(obj)
}

/// Return from the function the CPU is about to enter.
fn skip_call(nds: &mut Nds) {
    let lr = nds.reg(14);
    nds.jump(lr);
}

/// The viewer pair's traps on console `seat` (player `seat`), to join
/// the standing set the walk leaves. Each checks `hiding` as it fires,
/// so a changed setting takes effect at once.
pub fn traps(nds: &mut Nds, seat: usize, hiding: Arc<Hiding>) -> Vec<Trap> {
    let Some(a) = addrs_of(nds) else { return Vec::new() };
    let mut traps: Vec<Trap> = Vec::new();

    // The card class: every class square takes the same frame.
    let h = hiding.clone();
    traps.push((
        a.class_frame_pick,
        Box::new(move |nds: &mut Nds| {
            if h.hides(seat, item::CARD_CLASS) {
                nds.set_reg(1, NEUTRAL_CLASS_FRAME);
                count(3);
            }
        }),
    ));

    // Sounds: the Custom Screen's while it is open (but its opening),
    // and the Lock-On's.
    let h = hiding.clone();
    traps.push((
        a.sound_play_se,
        Box::new(move |nds: &mut Nds| {
            // r0 is the sound object, r1 the sound's ID.
            let se = nds.reg(1);
            let skip = (h.hides(seat, item::CUSTOM_SCREEN) && nds.read8(a.battle + 0x07) == IN_CUSTOM && se != SE_CUSTOM_OPEN)
                || (h.hides(seat, item::LOCK_ON) && se == SE_LOCK_ON)
                || (h.hides(seat, item::LOCK_ON_TYPE) && se == SE_LOCK_ON_TYPE);
            if skip {
                count(2);
                skip_call(nds);
            }
        }),
    ));

    // The Custom Screen timer: OK clears it, and its digits go with it.
    // While a player hides being done, their console's count goes on
    // instead, so the game draws it (and blinks it) as if they were
    // still choosing. Nothing but its drawing reads it until the screen
    // opens again and sets it afresh (the time-up test runs only while
    // choosing).
    let h = hiding.clone();
    traps.push((
        a.timer_clear,
        Box::new(move |nds: &mut Nds| {
            let here = (0..4).fold(0u32, |v, i| v | (nds.read8(a.timer_clear + i) as u32) << (8 * i));
            if here == a.timer_clear_guard && h.hides(seat, item::CUSTOM_DONE) {
                // Past the store, as after it: r1 0.
                nds.set_reg(1, 0);
                nds.jump_here(a.timer_clear + 6);
            }
        }),
    ));

    // The Lock-On markers (3D models): their model draw is skipped. They
    // only stand on the console of the player locking on, so they are
    // that player's. The BREAK effect is another object and still draws.
    let h = hiding;
    traps.push((
        a.model_draw,
        Box::new({
            // The marker last drawn without output, and its flags before:
            // put back on the next draw (any model's).
            let mut restore: Option<(u32, u32)> = None;
            move |nds: &mut Nds| {
                if let Some((render_obj, flags)) = restore.take() {
                    let now = nds.read32(render_obj);
                    nds.write32(render_obj, (now & !RENDER_NO_OUTPUT) | (flags & RENDER_NO_OUTPUT));
                }
                let hide_reticule = h.hides(seat, item::LOCK_ON);
                let hide_arrows = h.hides(seat, item::LOCK_ON_TYPE);
                if !hide_reticule && !hide_arrows {
                    return;
                }
                let render_obj = nds.reg(1);
                let drawing = render_obj.wrapping_sub(RENDER_OBJ);
                if !in_ram(drawing) {
                    return;
                }
                let is = |nds: &mut Nds, field: u32| is_marker(nds, a, field, drawing);
                let hide = if hide_reticule && is(nds, HAND_RETICULE) {
                    count(0);
                    true
                } else if hide_arrows && is(nds, HAND_ARROWS) {
                    count(1);
                    true
                } else {
                    false
                };
                // Drawn all the same, with nothing sent to the screen:
                // skipping the whole draw changed the battle later (the
                // second RNG drifted, 2026-11-24; the draw's own work is
                // read back).
                if hide {
                    let flags = nds.read32(render_obj);
                    nds.write32(render_obj, flags | RENDER_NO_OUTPUT);
                    restore = Some((render_obj, flags));
                }
            }
        }),
    ));
    traps
}

/// Native screen size.
const W: usize = 256;
const H: usize = 192;
/// The top screen's "MORE n TURN" banner: background 3's map, rows 0-1,
/// columns 9-22 (its tiles from 0x60, palette 14; a done player's
/// "CUSTOMIZING" takes the same tile slots with its own graphics, in
/// palette 5, and its plate). Unlit, those entries are 0.
const BANNER_MAP_COLS: std::ops::Range<u32> = 9..23;
const BANNER_MAP_ROWS: u32 = 2;
/// The banner on screen, "CUSTOMIZING"'s plate included (x 81..175,
/// y 3..14).
const BANNER_RECT: Rect = Rect { x: 81, y: 3, w: 95, h: 12 };
/// The banner and the rows the game's letters spill into when they
/// land under a lit cover (x 72..183, y 0..15; the timer starts at y 16).
const BANNER_PASTE_RECT: Rect = Rect { x: 72, y: 0, w: 112, h: 16 };
/// The Custom Screen object's counter, +1 every battle step (30 a
/// second): "MORE n TURN" (and "CUSTOMIZING") is lit while bit 4 is set,
/// on screen 3 ticks after the counter (checked on every tick of a
/// recorded match). At OK it holds, then counts on 57 ticks behind where
/// it was going (all 10 OKs in 6 recorded matches): 28 counts behind on
/// the ticks it counts, 29 on the others.
const CUSTOM_COUNTER: u32 = 0x30;
const OK_HOLD_COUNTS: u8 = 28;
const COUNTER_TO_SCREEN_TICKS: usize = 3;
/// The inside of the "BATTLECARD" bar at the top screen's bottom, one
/// flat colour when the hand is empty: per row, its first and last x.
/// Rows 172..183 are the bar, 184..189 the tab above the label. The
/// class squares, the card's picture, name and damage are drawn only
/// over it (x 47..215, and the picture down to 187 in the tab; squares
/// further left while cards are being picked).
const BAR_INSIDE: [(usize, usize, usize); 18] = [
    (172, 10, 249),
    (173, 9, 249),
    (174, 8, 249),
    (175, 7, 249),
    (176, 6, 249),
    (177, 5, 249),
    (178, 5, 249),
    (179, 5, 249),
    (180, 5, 248),
    (181, 5, 247),
    (182, 5, 246),
    (183, 5, 245),
    (184, 67, 112),
    (185, 68, 111),
    (186, 69, 110),
    (187, 70, 109),
    (188, 71, 108),
    (189, 72, 107),
];
/// The bar's top border rows (168..171), each one colour across: a
/// name's marks above its letters (a JP name's dakuten) reach into them.
const BAR_BORDER_ROWS: std::ops::Range<usize> = 168..172;
const BAR_BORDER_FROM_X: usize = 10;
const BAR_BORDER_TO_X: usize = 248;
/// Where each border row's colour is read: never drawn over.
const BAR_BORDER_SAMPLE_X: usize = 12;
/// Where the inside's colour is read: never drawn over.
const BAR_SAMPLE: (usize, usize) = (5, 179);
/// The bar is on screen when the inside's colour is also at its right
/// end and at the tab, and the border left of it differs.
const BAR_CHECKS: [(usize, usize); 2] = [(249, 172), (90, 189)];
const BAR_BORDER: (usize, usize) = (4, 179);
/// The class squares' part of the bar ends here; the card's picture,
/// name and damage start right of it (x 81).
const SQUARES_END_X: usize = 77;
/// The bar's rows, all of them.
const BAR_ROWS: std::ops::Range<usize> = 168..192;
/// The current card's picture (20x15). The class squares count the
/// cards behind it, so with only the count shown it stands as a blank
/// card of its class (white while the class is hidden): the project
/// owner's own art, in the class squares' colours.
const PICTURE: Rect = Rect { x: 81, y: 173, w: 20, h: 15 };
const BLANK_CARDS: [&[u8]; 4] = [
    include_bytes!("../assets/blank_card_standard.png"),
    include_bytes!("../assets/blank_card_mega.png"),
    include_bytes!("../assets/blank_card_giga.png"),
    include_bytes!("../assets/blank_card_white.png"),
];
const WHITE: usize = 3;
/// A class square while the class is hidden (the game has no white
/// one): the project owner's art, over each square shown.
const WHITE_SQUARE: &[u8] = include_bytes!("../assets/class_square_white.png");
/// The class squares, 13x11, right to left from x 60 (13 apart) at
/// y 172, one per card behind the current one.
const SQUARE_W: usize = 13;
const SQUARE_H: usize = 11;
const SQUARES_RIGHT_X: usize = 60;
const SQUARES_Y: usize = 172;
const MAX_SQUARES: usize = 5;
/// The bar's inside colour on an ordinary frame; a screen flash or fade
/// moves it, and the blank card is moved the same way.
const BAR_COLOUR: [u8; 3] = [56, 56, 89];
const HUD_CURRENT_CARD: u32 = 0x798;
/// What stands where the card's name would with the cards hidden, in
/// the game's own name font and colours, read from the cart as it runs:
/// the label the player's packages pick (`tango_library::mods::
/// hidden_label`: かくれた, Ｈｉｄｄｅｎ in the JP carts' full-width
/// letters, or Hidden in the US carts' own), else by the cart: a US
/// cart's Hidden, a JP cart's かくれた, or Ｈｉｄｄｅｎ with an English
/// translation's font ([`TRANSLATION_FONT`]).
fn default_label(japanese: bool, translated: bool) -> &'static str {
    match (japanese, translated) {
        (false, _) => "Hidden",
        (true, true) => "Ｈｉｄｄｅｎ",
        (true, false) => "かくれた",
    }
}

/// An English translation's bold name font (the JP carts' Chinese English
/// translation adds it): u32 count, u32 bitmaps' offset, then per glyph
/// u16 code and u16 width, then 64-byte bitmaps as the game's own. The
/// game loads its glyphs as names need them, so the cart's file, not
/// the game's memory, has every letter.
const TRANSLATION_FONT: &str = "/datbin/jpn/font8_16_bold.bin";

/// One console's "Hidden": its codes and, from a translation's font
/// file, their glyphs (else read from the game's memory as it runs).
#[derive(Clone, Default)]
pub struct NameSource {
    codes: Vec<u32>,
    glyphs: Option<Vec<[u8; GLYPH_BYTES]>>,
}

impl NameSource {
    /// From the console's cart: `label`, or the cart's default.
    pub fn from_rom(rom: &[u8], label: Option<&str>) -> Self {
        let japanese = rom.get(0xf) == Some(&b'J');
        let cart = tango_gamesupport_common_dataview::nds::Cart::new(rom.to_vec());
        let font = cart.file(TRANSLATION_FONT);
        let translated = font.len() >= 8;
        let codes: Vec<u32> = label.unwrap_or(default_label(japanese, translated)).chars().map(|c| c as u32).collect();
        let glyphs = if translated { font_file_glyphs(font, &codes) } else { None };
        Self { codes, glyphs }
    }
}

/// `codes`' glyphs from a translation's font file; `None` if one is
/// missing.
fn font_file_glyphs(font: &[u8], codes: &[u32]) -> Option<Vec<[u8; GLYPH_BYTES]>> {
    let u32_at = |at: usize| font.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (count, bitmaps) = (u32_at(0)?, u32_at(4)?);
    codes
        .iter()
        .map(|&code| {
            let g = (0..count).find(|&g| font.get(8 + 4 * g..10 + 4 * g) == Some(&(code as u16).to_le_bytes()[..]))?;
            font.get(bitmaps + GLYPH_BYTES * g..bitmaps + GLYPH_BYTES * (g + 1)).map(|b| b.try_into().unwrap())
        })
        .collect()
}

/// The name: 8x16 cells from (112, 168), 8 px apart.
const NAME_X: usize = 112;
const NAME_Y: usize = 168;
const GLYPH_W: usize = 8;
const GLYPH_H: usize = 16;
/// A glyph's 4bpp bitmap (low nibble the left pixel).
const GLYPH_BYTES: usize = GLYPH_W * GLYPH_H / 2;
/// Its glyph values: 1 fill, 2 shadow, the colours of that index in
/// the top screen's BG palette 14 (measured: the name's colours on
/// screen are those; palette 0 is close but not the same).
const NAME_PALETTE: u32 = 0x0500_0000 + 14 * 32;

/// The text drawn in the game's name font (native RGBA8, see-through
/// where the font is, a cell per code), or `None` if a glyph can't be
/// had.
fn hidden_text(nds: &mut Nds, a: &Addrs, source: &NameSource) -> Option<Vec<u8>> {
    // BGR555 -> the frame's colour (5 bits to the screen's 6, then 8).
    let colour = |nds: &mut Nds, index: u32| {
        let c = nds.read16(NAME_PALETTE + 2 * index);
        let expand = |v: u16| {
            let v = ((v & 0x1f) * 2) as u8;
            (v << 2) | (v >> 4)
        };
        [expand(c), expand(c >> 5), expand(c >> 10), 0xff]
    };
    let ink = [colour(nds, 1), colour(nds, 2)];
    let glyphs = match &source.glyphs {
        Some(glyphs) => glyphs.clone(),
        None => {
            // The game's font in memory (8x16; a table of u16 code, u8
            // width, u8 0, u32 bitmap).
            let count = nds.read16(a.font + 2) as u32;
            let table = nds.read32(a.font + 4);
            if nds.read8(a.font) as usize != GLYPH_W || nds.read8(a.font + 1) as usize != GLYPH_H || !in_ram(table) || count > 0x1000 {
                return None;
            }
            let mut glyphs = Vec::new();
            for &code in &source.codes {
                let bitmap = (0..count)
                    .find(|&g| nds.read16(table + 8 * g) as u32 == code)
                    .map(|g| nds.read32(table + 8 * g + 4))
                    .filter(|&b| in_ram(b))?;
                let glyph: [u8; GLYPH_BYTES] = std::array::from_fn(|i| nds.read8(bitmap + i as u32));
                glyphs.push(glyph);
            }
            glyphs
        }
    };
    let w = GLYPH_W * glyphs.len();
    let mut out = vec![0u8; w * GLYPH_H * 4];
    for (i, glyph) in glyphs.iter().enumerate() {
        for y in 0..GLYPH_H {
            for x in 0..GLYPH_W {
                let byte = glyph[y * GLYPH_W / 2 + x / 2];
                let v = if x % 2 == 0 { byte & 0xf } else { byte >> 4 };
                if v == 1 || v == 2 {
                    let at = (y * w + i * GLYPH_W + x) * 4;
                    out[at..at + 4].copy_from_slice(&ink[v as usize - 1]);
                }
            }
        }
    }
    Some(out)
}
const FIRST_SPECIAL_CARD: u32 = 0x500;

fn decode(png: &[u8]) -> Vec<u8> {
    image::load_from_memory(png).unwrap().to_rgba8().into_raw()
}

/// The blank cards, decoded (native RGBA8, 20x15), by class, then white.
fn blank_cards() -> &'static [Vec<u8>; 4] {
    static CARDS: std::sync::OnceLock<[Vec<u8>; 4]> = std::sync::OnceLock::new();
    CARDS.get_or_init(|| BLANK_CARDS.map(decode))
}

fn white_square() -> &'static [u8] {
    static SQUARE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    SQUARE.get_or_init(|| decode(WHITE_SQUARE))
}

/// The current card's class (0 Standard, 1 Mega, 2 Giga), from the
/// game's card table.
fn current_card_class(nds: &mut Nds, a: &Addrs) -> usize {
    let id = nds.read16(a.hud + HUD_CURRENT_CARD) as u32;
    if id == 0 || id >= FIRST_SPECIAL_CARD {
        return 0;
    }
    match nds.read8(a.cards + (id - 1) * 16) & 3 {
        2 => 1,
        3 => 2,
        _ => 0,
    }
}
/// The Noise number in the top-right box (up to "999.9", the % sign
/// right of it stays): covered with the box's own colour, taken per row
/// just left of it, so the box keeps its colour. From row 2: row 1 is
/// the box's top border, whose colour differs left of the digits.
const NOISE_DIGITS: Rect = Rect { x: 214, y: 2, w: 34, h: 13 };
const NOISE_BOX_SAMPLE_X: usize = 213;
/// Where the Noise box's own colour (green under 50%, orange to 200%,
/// red from there) is read: left of the digits, never drawn over.
const NOISE_BOX_COLOUR_AT: (usize, usize) = (213, 8);
/// What stands in the hidden number's place: the project owner's art,
/// sheets of three gauges (green, orange, red; 20 rows apart), drawn on
/// the preview sheet of the game's gauge graphics. Their digits' place
/// (x 2..39, y 1..13) is the screen's x 210..247, y 2..14; in it, the
/// greys and the digits' shadow colour are the letters, the rest box.
const NOISE_RANGES: &[u8] = include_bytes!("../assets/noise_ranges.png");
const NOISE_QUESTIONS: [&[u8]; 3] = [
    include_bytes!("../assets/noise_question_1.png"),
    include_bytes!("../assets/noise_question_2.png"),
    include_bytes!("../assets/noise_question_3.png"),
];
const NOISE_SHEET_ROW: usize = 20;
/// The letters start left of the digits' place: "<200" / ">200" reach
/// x 211 (the box is there; only the sheets' greys and shadow count).
const NOISE_LETTERS_FROM_X: usize = 210;
const NOISE_SHEET_TO_SCREEN: (usize, usize) = (208, 1);
/// The question marks' decimal changes as the game's own decimal does
/// (measured frame by frame): a step every 2 frames, taken about 2
/// times in 3, so mostly 2-frame holds, now and then 4 to 8.
const NOISE_STEP_TICKS: u64 = 2;
const NOISE_CHANGE_PERCENT: u32 = 68;
/// The box's colours on an ordinary frame (green, orange, red); a fade
/// or flash moves them, and the letters are moved the same way.
const NOISE_BOX_COLOURS: [[u8; 3]; 3] = [[0, 146, 0], [211, 154, 56], [195, 0, 0]];

/// One gauge's letters from a sheet: (screen x, y, colour) by band.
type NoiseLetters = [Vec<(usize, usize, [u8; 4])>; 3];

fn noise_letters(png: &[u8]) -> NoiseLetters {
    let sheet = image::load_from_memory(png).unwrap().to_rgba8();
    // The sheet's colours are 5-bit ones as the preview drew them (c *
    // 255 / 31); the screen's are 6-bit ones (see `hidden_text`).
    let screen = |c: u8| {
        let v = ((c as u32 * 31 + 127) / 255 * 2) as u8;
        (v << 2) | (v >> 4)
    };
    std::array::from_fn(|band| {
        let mut letters = Vec::new();
        for y in NOISE_DIGITS.y..NOISE_DIGITS.y + NOISE_DIGITS.h {
            for x in NOISE_LETTERS_FROM_X..NOISE_DIGITS.x + NOISE_DIGITS.w {
                let (sx, sy) = (x - NOISE_SHEET_TO_SCREEN.0, band * NOISE_SHEET_ROW + y - NOISE_SHEET_TO_SCREEN.1);
                let p = sheet.get_pixel(sx as u32, sy as u32).0;
                let grey = p[0] == p[1] && p[1] == p[2];
                // The digits' shadow, and the "<" and ">"'s.
                if p[3] != 0 && (grey || p[..3] == [41, 41, 57] || p[..3] == [40, 40, 56]) {
                    letters.push((x, y, [screen(p[0]), screen(p[1]), screen(p[2]), 0xff]));
                }
            }
        }
        letters
    })
}

/// The sheets, decoded: the ranges, then the three question marks.
fn noise_sheets() -> &'static [NoiseLetters; 4] {
    static SHEETS: std::sync::OnceLock<[NoiseLetters; 4]> = std::sync::OnceLock::new();
    SHEETS.get_or_init(|| [NOISE_RANGES, NOISE_QUESTIONS[0], NOISE_QUESTIONS[1], NOISE_QUESTIONS[2]].map(noise_letters))
}

/// The owner's dash for the list's score banner: a bar glyph (8x16)
/// with a dash on it, as the game's set has none.
const SCORE_DASH: &[u8] = include_bytes!("../assets/score_dash.png");

/// The banner glyphs in a row, 8 px apart, with `over` glyphs drawn on
/// top at their x (the digits over the bar, as the game puts them).
fn banner_row(art: &crate::dataview::rom::HudArt, parts: &[&image::RgbaImage], over: &[(usize, i64)]) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(8 * parts.len() as u32, 16);
    for (i, part) in parts.iter().enumerate() {
        image::imageops::overlay(&mut out, *part, 8 * i as i64, 0);
    }
    for &(glyph, x) in over {
        image::imageops::overlay(&mut out, &art.banner[glyph], x, 0);
    }
    out
}

/// The live spectating list's final score for an ended match, "a - b"
/// on the turn banner's orange bar: the bar's ends, each number's digits
/// over bar glyphs, the owner's dash between with a glyph's room either
/// side.
pub fn list_score_banner(art: &crate::dataview::rom::HudArt, a: u32, b: u32) -> image::RgbaImage {
    static DASH: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    let dash = DASH.get_or_init(|| image::load_from_memory(SCORE_DASH).unwrap().to_rgba8());
    let (a, b) = (a.min(99).to_string(), b.min(99).to_string());
    let bar = &art.banner[1];
    let mut parts = vec![&art.banner[0], bar];
    let mut over = vec![];
    for (i, side) in [&a, &b].into_iter().enumerate() {
        // A bar's width of room either side of the dash.
        if i == 1 {
            parts.extend([bar, dash, bar]);
        }
        for d in side.bytes() {
            over.push((30 + (d - b'0') as usize, 8 * parts.len() as i64));
            parts.push(bar);
        }
    }
    parts.extend([bar, &art.banner[2]]);
    banner_row(art, &parts, &over)
}

/// Its width in pixels (16 high).
pub fn list_score_banner_width(a: u32, b: u32) -> u32 {
    8 * (7 + a.min(99).to_string().len() + b.min(99).to_string().len()) as u32
}

/// The game's own "DRAW!" banner (72x16), for an ended match neither
/// player won.
pub fn list_draw_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    let letter = |c: u8| &art.banner[3 + (c - b'A') as usize];
    let parts = [&art.banner[0], &art.banner[1], letter(b'D'), letter(b'R'), letter(b'A'), letter(b'W'), &art.banner[29], &art.banner[1], &art.banner[2]];
    banner_row(art, &parts, &[])
}

/// The owner's "?" glyph (8x16, as the game's letters) and "D/C" mark
/// (39x16, its own bar ends), as the game's set has neither.
const QUESTION_MARK: &[u8] = include_bytes!("../assets/question_mark.png");
const DISCONNECTED_DC: &[u8] = include_bytes!("../assets/disconnected_dc.png");

/// What goes under an ended match's player's HP box.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ListResult {
    Lost,
    Won,
    /// The other player disconnected.
    WonMaybe,
    /// This player disconnected.
    Disconnected,
}

impl ListResult {
    /// Its width in pixels (16 high).
    pub fn width(self) -> u32 {
        match self {
            Self::Disconnected => 39,
            _ => 48,
        }
    }
}

/// [`ListResult`]'s picture: "LOST", "WON!" or "WON?" (48x16), the
/// banner's letters between its slanted ends; or the owner's "D/C".
pub fn list_result_banner(art: &crate::dataview::rom::HudArt, result: ListResult) -> image::RgbaImage {
    static OWN: std::sync::OnceLock<[image::RgbaImage; 2]> = std::sync::OnceLock::new();
    let [question, dc] = OWN.get_or_init(|| {
        [QUESTION_MARK, DISCONNECTED_DC].map(|png| image::load_from_memory(png).unwrap().to_rgba8())
    });
    let word: &[u8] = match result {
        ListResult::Disconnected => return dc.clone(),
        ListResult::Lost => b"LOST",
        ListResult::Won => b"WON!",
        ListResult::WonMaybe => b"WON?",
    };
    let mut parts = vec![&art.banner[0]];
    parts.extend(word.iter().map(|&c| match c {
        b'!' => &art.banner[29],
        b'?' => question,
        _ => &art.banner[3 + (c - b'A') as usize],
    }));
    parts.push(&art.banner[2]);
    banner_row(art, &parts, &[])
}

/// A word on the banner's bar between its ends, as the game's banners
/// (letters and "!").
fn word_banner(art: &crate::dataview::rom::HudArt, word: &[u8]) -> image::RgbaImage {
    let mut parts = vec![&art.banner[0], &art.banner[1]];
    parts.extend(word.iter().map(|&c| if c == b'!' { &art.banner[29] } else { &art.banner[3 + (c - b'A') as usize] }));
    parts.extend([&art.banner[1], &art.banner[2]]);
    banner_row(art, &parts, &[])
}

/// "ERROR" on the banner's bar (72x16), for a match the relay ended
/// (its limits or errors, its network, its shutdown).
pub fn list_error_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"ERROR")
}

/// "START!" on the banner's bar (80x16; STARTING would be 96, past the
/// turn banner's 88), for a live match before its first turn.
pub fn list_start_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"START!")
}

/// "! D/C !" on the banner's bar (88x16, the turn banner's width), for
/// an ended match that ended by a disconnect: the game's glyphs and the
/// "/" from the owner's D/C mark (its third 8 px cell, at x 15).
pub fn list_disconnect_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    static SLASH: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    let slash = SLASH.get_or_init(|| {
        let dc = image::load_from_memory(DISCONNECTED_DC).unwrap().to_rgba8();
        image::imageops::crop_imm(&dc, 15, 0, 8, 16).to_image()
    });
    let letter = |c: u8| &art.banner[3 + (c - b'A') as usize];
    let (bar, bang) = (&art.banner[1], &art.banner[29]);
    let parts = [&art.banner[0], bar, bang, bar, letter(b'D'), slash, letter(b'C'), bar, bang, bar, &art.banner[2]];
    banner_row(art, &parts, &[])
}

/// The live spectating list's Noise Gauge with its number hidden: the
/// box in `band` (0 green, 1 orange, 2 red) and "%", with the owner's
/// ranges, question marks or nothing where the number would be (`hidden`), as
/// [`HudArt::noise_gauge`] draws it (its x 0 the box's, the screen's 208;
/// its rows the screen's).
///
/// [`HudArt::noise_gauge`]: crate::dataview::rom::HudArt::noise_gauge
///
/// `question` is the question marks' decimal (0 ?, 1 !, 2 ¿).
pub fn list_hidden_noise(
    art: &crate::dataview::rom::HudArt,
    band: usize,
    hidden: tango_match::spectator::HiddenNoise,
    question: usize,
) -> image::RgbaImage {
    const GAUGE_X: usize = NOISE_SHEET_TO_SCREEN.0;
    let band = band.min(2);
    let mut out = art.noise_gauge(band, None);
    image::imageops::overlay(&mut out, &art.noise_percent, 40, 0);
    let sheet = match hidden {
        tango_match::spectator::HiddenNoise::Ranges => 0,
        tango_match::spectator::HiddenNoise::QuestionMarks => 1 + question.min(2),
        tango_match::spectator::HiddenNoise::ColourOnly => return out,
    };
    for &(x, y, colour) in &noise_sheets()[sheet][band] {
        if let Some(p) = out.get_pixel_mut_checked((x - GAUGE_X) as u32, y as u32) {
            p.0 = colour;
        }
    }
    out
}

/// The viewer's camera override (`value`) in a console, or the game's own
/// back once it ends; `state`: the game's value and ours while it lasts.
fn set_camera(nds: &mut Nds, a: &Addrs, value: Option<u8>, state: &mut Option<(u8, u8)>) {
    let now = nds.read8(a.camera);
    match value {
        Some(v) => {
            // Not ours: the game's (first time, or a snapshot's).
            let game = match *state {
                Some((game, ours)) if now == ours => game,
                _ => now,
            };
            if now != v {
                nds.write8(a.camera, v);
            }
            *state = Some((game, v));
        }
        None => {
            if let Some((game, ours)) = state.take() {
                if now == ours {
                    nds.write8(a.camera, game);
                }
            }
        }
    }
}

/// The Noise box's band from its colour: 0 green, 1 orange, 2 red.
fn noise_band(c: [u8; 4]) -> usize {
    if c[1] > c[0] {
        0
    } else if c[1] >= c[0] / 3 {
        1
    } else {
        2
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// One console's state for the frame edits.
#[derive(Default)]
struct Console {
    /// Fighting (the Custom Screen is the bottom screen all battle).
    fighting: bool,
    /// The Custom Screen open on this console.
    in_custom: bool,
    /// Its player pressed OK this Custom Screen (it is still open).
    done: bool,
    /// The card bar as the viewer last saw it before OK (scale, the
    /// composed frame's rows), kept while the cards when done are
    /// hidden: emptying it then would tell that the player is done.
    shown_bar: Option<(usize, Vec<u8>)>,
    /// Ticks seen, for the banner's blink.
    tick: u64,
    /// The current card's class (0 Standard, 1 Mega, 2 Giga).
    card_class: usize,
    /// The question marks' decimal (0 ?, 1 !, 2 ¿), stepped by Sango's
    /// own random numbers, never the game's.
    noise_question: usize,
    noise_random: u32,
    /// The viewer's camera override in this console: the game's own
    /// value and ours, while it lasts (the game's put back after).
    camera: Option<(u8, u8)>,
    /// "Hidden" in the game's font, once read.
    hidden_text: Option<Vec<u8>>,
    /// The counter's last step before OK, seen (its value and tick): the
    /// banner's blink goes on from it, exactly, for a viewer there then.
    last_step: Option<(u8, u64)>,
    /// The counter last tick.
    last_counter: Option<u8>,
    /// The banner's lit map entries (rows 0-1, [`BANNER_MAP_COLS`]), as
    /// last seen before OK.
    lit_map: Option<Vec<u16>>,
    /// The top screen faded (to white or black) this tick or the one
    /// before (a frame shows a tick late): nothing is kept from it.
    faded: [bool; 2],
    /// The banner's cover while it lasts ([`BannerCover`]).
    banner_cover: Option<BannerCover>,
    /// The lit banner's graphics, as last seen on this console before OK
    /// (a done one draws "CUSTOMIZING" in the same tiles).
    looks: Option<BannerLooks>,
    /// Frames still to cover after a jump: the first one shown is drawn
    /// from before it (the emulator shows a frame a tick late), with the
    /// game's "CUSTOMIZING". Also after the game put its "CUSTOMIZING"
    /// letters into the tiles our lit banner stands on (garbled letters
    /// for a frame or two): then with the banner as last shown
    /// (`paste_banner`).
    cover_frames: u8,
    paste_banner: bool,
    /// Our banner lit, as last written over a done player's.
    banner_lit: bool,
    /// The banner as last shown without a cover (scale, its rows).
    shown_banner: Option<(usize, Vec<u8>)>,
    /// This console's build (its game code), to share what's found.
    build: u32,
    /// Background 3's map in main memory, once found ([`find_shadow`]).
    shadow: Option<Option<u32>>,
    /// Lit or not, as the banner should show the last few ticks (the
    /// screen trails the counter, see [`COUNTER_TO_SCREEN_TICKS`]).
    lit_trail: std::collections::VecDeque<bool>,
    /// The Custom Screen timer's count, this tick.
    timer: u32,
    /// This Custom Screen's timer counts on from what this console
    /// counted: seen choosing, or filled in. Not after a jump past OK
    /// (the snapshot holds the cleared count), nor while being done is
    /// shown (the game's clear stands then).
    timer_own: bool,
}

/// Whether the top screen is faded: its engine's master brightness (the
/// match opens fading from white, to and from black between rounds) at
/// some level.
fn top_faded(nds: &mut Nds) -> bool {
    // POWCNT1 bit 15: engine A on the top screen.
    let engine = if nds.read16(0x0400_0304) & 0x8000 != 0 { 0x0400_006c } else { 0x0400_106c };
    let bright = nds.read16(engine);
    bright & 0xc000 != 0 && bright & 0x1f != 0
}

/// Background 3's map entry address and its tiles' base (engine A, the
/// top screen in battle), from its control register.
fn bg3(nds: &mut Nds) -> (u32, u32) {
    let cnt = nds.read16(0x0400_000e) as u32;
    (0x0600_0000 + ((cnt >> 8) & 0x1f) * 0x800, 0x0600_0000 + ((cnt >> 2) & 0xf) * 0x4000)
}

/// The banner's map entries (rows 0-1, [`BANNER_MAP_COLS`]).
fn banner_map(nds: &mut Nds) -> Option<Vec<u16>> {
    let (map, _) = bg3(nds);
    Some(
        (0..BANNER_MAP_ROWS)
            .flat_map(|y| BANNER_MAP_COLS.map(move |x| (y, x)))
            .map(|(y, x)| nds.read16(map + (y * 32 + x) * 2))
            .collect(),
    )
}

/// Whether banner map entries show "MORE n TURN" (palette 14).
fn map_lit(map: &[u16]) -> bool {
    map.iter().any(|&e| e & 0x3ff != 0 && e >> 12 == 14)
}

/// Background 3's map in main memory: the build's address, once it holds
/// what video memory does with the banner showing, or the place near it
/// that does (the copy can trail by a step, so it is asked again until
/// then). `None` until then.
fn find_shadow(nds: &mut Nds, a: &Addrs) -> Option<Option<u32>> {
    if a.bg3_shadow_seen {
        return Some(Some(a.bg3_shadow));
    }
    let map = banner_map(nds)?;
    if map.iter().all(|&e| e == 0) {
        return None;
    }
    let cols = BANNER_MAP_COLS.end - BANNER_MAP_COLS.start;
    let holds = |nds: &mut Nds, base: u32| {
        (0..BANNER_MAP_ROWS)
            .all(|y| BANNER_MAP_COLS.enumerate().all(|(k, x)| nds.read16(base + (y * 32 + x) * 2) == map[(y * cols) as usize + k]))
    };
    let near = (0..=0x400u32).step_by(2).flat_map(|d| [a.bg3_shadow.wrapping_add(d), a.bg3_shadow.wrapping_sub(d)]);
    let found = near.into_iter().find(|&base| holds(nds, base))?;
    log::info!("spectate: background 3's map copy at {found:#x} (guessed {:#x})", a.bg3_shadow);
    Some(Some(found))
}

/// What a done player's banner cover put in their console's video memory
/// and map copy, and what the game had there: undone when it ends, where
/// still ours (left in, the next turn showed stray letters).
#[derive(Default)]
struct BannerCover {
    /// Address -> (the game's, ours), for the map entries (video memory
    /// and the copy) and the tiles' words written.
    #[allow(dead_code)]
    words16: std::collections::HashMap<u32, (u16, u16)>,
    words32: std::collections::HashMap<u32, (u32, u32)>,
}

impl BannerCover {
    fn write16(&mut self, nds: &mut Nds, at: u32, value: u16) {
        let now = nds.read16(at);
        let entry = self.words16.entry(at).or_insert((now, value));
        // Changed since we wrote it: the game's new one.
        if now != entry.1 {
            entry.0 = now;
        }
        entry.1 = value;
        nds.write16(at, value);
    }

    fn write32(&mut self, nds: &mut Nds, at: u32, value: u32) {
        let now = nds.read32(at);
        let entry = self.words32.entry(at).or_insert((now, value));
        if now != entry.1 {
            entry.0 = now;
        }
        entry.1 = value;
        nds.write32(at, value);
    }

    /// Whether the game wrote over our graphics since we did (its
    /// "CUSTOMIZING" letters go into the same tiles).
    fn overwritten(&self, nds: &mut Nds) -> bool {
        self.words32.iter().any(|(&at, &(_, ours))| nds.read32(at) != ours)
    }

    /// At the Custom Screen's close: the game's graphics back where ours
    /// still stand, and the banner's map entries emptied (the game's,
    /// "CUSTOMIZING", are gone by then: put back, they stayed on).
    fn undo(self, nds: &mut Nds) {
        for (at, (game, ours)) in self.words32 {
            if nds.read32(at) == ours {
                nds.write32(at, game);
            }
        }
        for (at, (_, ours)) in self.words16 {
            if nds.read16(at) == ours {
                nds.write16(at, 0);
            }
        }
    }
}

/// The graphics behind a lit banner's map: its tiles' words (address,
/// eight words each) and palette 14.
#[derive(Clone, Default)]
struct BannerLooks {
    tiles: Vec<(u32, Vec<u32>)>,
    palette: Vec<u32>,
}

/// A console's banner graphics for `map`, as in its video memory now.
fn banner_looks(nds: &mut Nds, map: &[u16]) -> BannerLooks {
    let (_, chars) = bg3(nds);
    let mut ids: Vec<u32> = map.iter().map(|&e| (e & 0x3ff) as u32).filter(|&t| t != 0).collect();
    ids.sort_unstable();
    ids.dedup();
    BannerLooks {
        tiles: ids
            .into_iter()
            .map(|id| {
                let at = chars + id * 32;
                (at, (0..8).map(|i| nds.read32(at + i * 4)).collect())
            })
            .collect(),
        palette: (0..8).map(|i| nds.read32(0x0500_0000 + 14 * 32 + i * 4)).collect(),
    }
}

/// A console's banner lit (`lit`: the map's entries and their graphics)
/// or unlit: written to its video memory and the game's copy of the map,
/// after the game's own (kept in `cover`).
fn set_banner(dst: &mut Nds, lit: Option<(&[u16], &BannerLooks)>, shadow: Option<u32>, cover: &mut BannerCover) {
    let lit_map = lit.map(|(map, _)| map);
    let (map_at, _) = bg3(dst);
    if let Some((_, looks)) = lit {
        for (at, words) in &looks.tiles {
            for (i, w) in words.iter().enumerate() {
                cover.write32(dst, at + i as u32 * 4, *w);
            }
        }
        for (i, w) in looks.palette.iter().enumerate() {
            cover.write32(dst, 0x0500_0000 + 14 * 32 + i as u32 * 4, *w);
        }
    }
    let cols = BANNER_MAP_COLS.end - BANNER_MAP_COLS.start;
    for y in 0..BANNER_MAP_ROWS {
        for (k, x) in BANNER_MAP_COLS.enumerate() {
            let e = lit_map.map_or(0, |m| m[(y * cols) as usize + k]);
            cover.write16(dst, map_at + (y * 32 + x) * 2, e);
            // The game's own copy too, or its next copy undoes this.
            if let Some(shadow) = shadow {
                cover.write16(dst, shadow + (y * 32 + x) * 2, e);
            }
        }
    }
}

/// The viewer's frame edits (see the module doc).
pub struct Filter {
    hiding: Arc<Hiding>,
    names: [NameSource; 2],
    consoles: Mutex<[Console; 2]>,
}

impl Filter {
    /// `names`: each console's "Hidden" ([`NameSource::from_rom`]).
    pub fn new(hiding: Arc<Hiding>, names: [NameSource; 2]) -> Self {
        Self {
            hiding,
            names,
            consoles: Mutex::new(Default::default()),
        }
    }
}

/// Fill `r` of the top screen, row by row, with that row's colour at
/// native x `sample_x` (so a gradient or a box keeps its colour).
fn fill_rows(frame: &mut [u8], scale: usize, r: Rect, sample_x: usize) {
    let stride = 512 * scale * 4;
    for y in r.y * scale..(r.y + r.h) * scale {
        let sample = y * stride + sample_x * scale * 4;
        if sample + 4 > frame.len() {
            break;
        }
        let colour: [u8; 4] = frame[sample..sample + 4].try_into().unwrap();
        for x in r.x * scale..(r.x + r.w) * scale {
            let at = y * stride + x * 4;
            if at + 4 <= frame.len() {
                frame[at..at + 4].copy_from_slice(&colour);
            }
        }
    }
}

/// The composed frame's top-screen pixel at native (x, y), at `scale`'s
/// first sub-pixel.
fn pixel(frame: &[u8], scale: usize, (x, y): (usize, usize)) -> Option<[u8; 4]> {
    let at = (y * scale * 512 * scale + x * scale) * 4;
    frame.get(at..at + 4).map(|p| p.try_into().unwrap())
}

/// Fill the card bar's inside (native x `xs` of it) with its own
/// colour, read from the frame, if the bar is on screen. A screen flash
/// changes the colour read with the rest, so the cover flashes too.
/// "Hidden" where the card's name goes.
fn draw_hidden(frame: &mut [u8], scale: usize, text: Option<&[u8]>, bar: [u8; 4]) {
    if let Some(text) = text {
        let r = Rect { x: NAME_X, y: NAME_Y, w: text.len() / 4 / GLYPH_H, h: GLYPH_H };
        draw_art(frame, scale, r, text, bar);
    }
}

/// How far a colour `now` has gone from its ordinary `was` toward white
/// (> 0) or black (< 0), as a fade or flash moves the whole screen; a
/// channel at that end already doesn't tell.
fn brightness_shift(now: [u8; 4], was: [u8; 3]) -> f32 {
    let toward_white = (0..3).any(|i| now[i] > was[i]);
    let shifts: Vec<f32> = (0..3)
        .filter_map(|i| {
            let (now, was) = (now[i] as f32, was[i] as f32);
            if toward_white {
                (was < 255.0).then(|| (now - was) / (255.0 - was))
            } else {
                (was > 0.0).then(|| now / was - 1.0)
            }
        })
        .collect();
    if shifts.is_empty() { 0.0 } else { shifts.iter().sum::<f32>() / shifts.len() as f32 }
}

/// `v` moved by `shift` ([`brightness_shift`]).
fn tint(v: u8, shift: f32) -> u8 {
    let v = v as f32;
    (if shift >= 0.0 { v + (255.0 - v) * shift } else { v * (1.0 + shift) }).round().clamp(0.0, 255.0) as u8
}

/// Whether the card bar is on screen (its inside's colour where it
/// should be, and not on its border).
fn bar_on_screen(frame: &[u8], scale: usize) -> bool {
    let Some(colour) = pixel(frame, scale, BAR_SAMPLE) else { return false };
    BAR_CHECKS.iter().all(|&p| pixel(frame, scale, p) == Some(colour)) && pixel(frame, scale, BAR_BORDER) != Some(colour)
}

/// Returns the bar's inside colour if the bar is on screen.
fn cover_bar(frame: &mut [u8], scale: usize, xs: std::ops::RangeInclusive<usize>) -> Option<[u8; 4]> {
    let colour = pixel(frame, scale, BAR_SAMPLE)?;
    if !bar_on_screen(frame, scale) {
        return None;
    }
    let stride = 512 * scale * 4;
    // The border rows above, in their own colours.
    for y in BAR_BORDER_ROWS {
        let (x0, x1) = (BAR_BORDER_FROM_X.max(*xs.start()), BAR_BORDER_TO_X.min(*xs.end()));
        let Some(row) = pixel(frame, scale, (BAR_BORDER_SAMPLE_X, y)) else { continue };
        if x1 < x0 {
            continue;
        }
        for sy in y * scale..(y + 1) * scale {
            for sx in x0 * scale..(x1 + 1) * scale {
                let at = sy * stride + sx * 4;
                if at + 4 <= frame.len() {
                    frame[at..at + 4].copy_from_slice(&row);
                }
            }
        }
    }
    for &(y, x0, x1) in &BAR_INSIDE {
        let (x0, x1) = (x0.max(*xs.start()), x1.min(*xs.end()));
        if x1 < x0 {
            continue;
        }
        for sy in y * scale..(y + 1) * scale {
            for sx in x0 * scale..(x1 + 1) * scale {
                let at = sy * stride + sx * 4;
                if at + 4 <= frame.len() {
                    frame[at..at + 4].copy_from_slice(&colour);
                }
            }
        }
    }
    Some(colour)
}

/// `art` (native RGBA8, `r` sized) at `r` over the bar (its see-through
/// pixels stay), lightened or darkened as the bar's colour `bar` is from
/// its ordinary one (a flash or fade).
fn draw_art(frame: &mut [u8], scale: usize, r: Rect, art: &[u8], bar: [u8; 4]) {
    let stride = 512 * scale * 4;
    // How far the bar has gone toward white (> 0) or black (< 0).
    let shift = brightness_shift(bar, BAR_COLOUR);
    let tint = |v: u8| tint(v, shift);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let at = ((y - r.y) * r.w + (x - r.x)) * 4;
            let p = &art[at..at + 4];
            if p[3] == 0 {
                continue;
            }
            let c = [tint(p[0]), tint(p[1]), tint(p[2]), 0xff];
            for sy in y * scale..(y + 1) * scale {
                for sx in x * scale..(x + 1) * scale {
                    let at = sy * stride + sx * 4;
                    if at + 4 <= frame.len() {
                        frame[at..at + 4].copy_from_slice(&c);
                    }
                }
            }
        }
    }
}

impl tango_backend_melonds::DisplayFilter for Filter {
    fn observe(&self, link: &mut Link) {
        let mut consoles = self.consoles.lock().unwrap();
        for seat in 0..2 {
            let nds = link.console(seat);
            let Some(a) = addrs_of(nds) else { continue };
            let c = &mut consoles[seat];
            set_camera(nds, a, self.hiding.camera(), &mut c.camera);
            c.fighting = nds.read8(a.battle) == FIGHTING;
            c.faded = [c.faded[1], top_faded(nds)];
            let in_custom = c.fighting && nds.read8(a.battle + 0x07) == IN_CUSTOM;
            // OK: the Custom Screen object's step +0x04 2 with +0x05 2 for
            // a moment, then +0x04 7 until the screen closes (a viewer who
            // came in since only ever sees the 7).
            let step = nds.read8(a.custom + 0x04);
            let ok_now = step == 2 && nds.read8(a.custom + 0x05) == 2;
            let done = ok_now || step == 7;
            let counter = nds.read8(a.custom + CUSTOM_COUNTER);
            let stepped = c.last_counter.is_some_and(|n| n != counter);
            if in_custom && !done && stepped {
                c.last_step = Some((counter, c.tick));
            }
            c.last_counter = in_custom.then_some(counter);
            c.build = nds.read32(HEADER_GAME_CODE);
            // Not on a done console being covered: its video memory holds
            // what we wrote.
            if in_custom && c.shadow.is_none() && !(c.done && self.hiding.hides(seat, item::CUSTOM_DONE)) {
                c.shadow = find_shadow(nds, a);
            }
            if in_custom && !done {
                // The banner's lit map, as the game writes it this turn.
                if let Some(map) = banner_map(nds).filter(|m| map_lit(m)) {
                    c.looks = Some(banner_looks(nds, &map));
                    c.lit_map = Some(map);
                }
            }
            if !in_custom {
                c.last_step = None;
                c.lit_map = None;
                c.looks = None;
                c.lit_trail.clear();
            }
            c.in_custom = in_custom;
            c.timer = nds.read32(a.custom + a.timer);
            if in_custom && !done {
                c.timer_own = true;
            }
            if !in_custom {
                c.timer_own = false;
            }
            c.card_class = if c.fighting { current_card_class(nds, a) } else { 0 };
            if c.tick % NOISE_STEP_TICKS == 0 {
                // xorshift32, seeded per console.
                let mut r = if c.noise_random == 0 { 0x9e37_79b9 ^ seat as u32 } else { c.noise_random };
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                c.noise_random = r;
                if (r >> 8) % 100 < NOISE_CHANGE_PERCENT {
                    c.noise_question = (c.noise_question + 1 + (r & 1) as usize) % 3;
                }
            }
            // Not every cart's font has the letters (see `hidden_text`):
            // look again now and then, not every tick.
            if c.fighting && c.hidden_text.is_none() && c.tick % 60 == 0 {
                c.hidden_text = hidden_text(nds, a, &self.names[seat]);
            }
            // Latched from OK until the screen closes.
            c.done = in_custom && (c.done || done);
            c.tick += 1;
            c.cover_frames = c.cover_frames.saturating_sub(1);
            // Where the banner's blink stands, as it would had the player
            // not pressed OK: counted on from the counter's last step
            // before it, for a viewer there then; for one who came in
            // since, the counter plus what its hold cost (unlit while it
            // holds).
            let held = step == 7 && nds.read8(a.custom + 0x05) < 2 || ok_now;
            let would_be = if !c.done {
                Some(counter)
            } else if let Some((at, tick)) = c.last_step {
                // (Ticks counted to the frame after this one: what the
                // screen trail below lands on, checked frame by frame
                // across OK on a recorded match.)
                Some(at.wrapping_add(((c.tick + 1 - tick) / 2) as u8))
            } else if !held {
                // (+1: as the count from before OK, which runs a count
                // ahead of the counter to land on the screen's frames;
                // checked against a viewer there before OK.)
                Some(counter.wrapping_add(OK_HOLD_COUNTS + 1 + u8::from(!stepped)))
            } else {
                None
            };
            if c.lit_trail.len() >= COUNTER_TO_SCREEN_TICKS {
                c.lit_trail.pop_front();
            }
            c.lit_trail.push_back(would_be.is_some_and(|n| n & 0x10 != 0));
        }
        // The map copy, found on either console (the one still choosing:
        // its video memory is the game's alone), is the other's too on
        // the same build.
        for seat in 0..2 {
            if consoles[seat].shadow.is_none() && consoles[1 - seat].shadow.is_some() && consoles[0].build == consoles[1].build {
                consoles[seat].shadow = consoles[1 - seat].shadow;
            }
        }
        // A done player's banner, while they hide being done: the game
        // draws "CUSTOMIZING" (and nothing, while the counter holds)
        // where "MORE n TURN" blinked. Put the turn's banner back into that
        // console's own background, as the game draws it, from the other
        // console (still choosing: the same turn, the same graphics),
        // blinking where it would have: the same for every viewer, there
        // before OK or not. Video memory and the game's copy of the map
        // only, which nothing but its drawing reads (the battle checked
        // unchanged); the game's own put back when it ends.
        for seat in 0..2 {
            let [c0, c1] = &mut *consoles;
            let (c, o) = if seat == 0 { (c0, &*c1) } else { (c1, &*c0) };
            if !(c.in_custom && c.done && self.hiding.hides(seat, item::CUSTOM_DONE)) {
                // Over (the screen closed): the game's own back.
                if let Some(cover) = c.banner_cover.take() {
                    cover.undo(link.console(seat));
                }
                continue;
            }
            // The frame after this tick shows what the counter said a
            // few ticks before.
            let lit = c.lit_trail.front().copied().unwrap_or(false);
            // The turn's banner: as the other console draws it, still
            // choosing; both done (the screen about to close), as seen
            // before, so neither tells which went last. Not seen yet
            // (just after a join): unlit, never the game's own.
            let map = o.lit_map.clone().or_else(|| c.lit_map.clone());
            let looks = if o.done { c.looks.clone().or_else(|| o.looks.clone()) } else { o.looks.clone() };
            let shadow = c.shadow.flatten();
            let cover = c.banner_cover.get_or_insert_with(Default::default);
            // The game's "CUSTOMIZING" letters went into the tiles under
            // our lit banner during this tick (its first step after the
            // hold): the frames drawn meanwhile show garbled letters, so
            // they get the banner as last shown.
            if c.banner_lit && cover.overwritten(link.console(seat)) {
                c.cover_frames = c.cover_frames.max(4);
                c.paste_banner = true;
            }
            let lit_parts = map.as_deref().zip(looks.as_ref()).filter(|_| lit);
            c.banner_lit = lit_parts.is_some();
            set_banner(link.console(seat), lit_parts, shadow, cover);
        }
        // A done player's timer, while they hide being done: the trap
        // keeps its count going from OK. Where the count was cleared
        // anyway (a viewer who came in after OK, or hiding turned on since),
        // it starts again from the other console's, still choosing: its
        // own was not seen, so no viewer can tell. Shown done: the game's
        // clear, as the game draws it. Both done: both cleared together,
        // on their next step, so neither tells which went last (the screen
        // closes a fixed time after the last OK anyway), and no count is
        // left standing for the game to draw over the turn.
        let both_done = consoles.iter().all(|c| c.in_custom && c.done);
        for seat in 0..2 {
            let [c0, c1] = &mut *consoles;
            let (c, o) = if seat == 0 { (c0, &*c1) } else { (c1, &*c0) };
            let Some(a) = addrs_of(link.console(seat)) else { continue };
            if !(c.in_custom && c.done) || both_done {
                if both_done && c.timer != 0 {
                    link.console(seat).write32(a.custom + a.timer, 0);
                    c.timer = 0;
                }
                continue;
            }
            if !self.hiding.hides(seat, item::CUSTOM_DONE) {
                if c.timer != 0 {
                    link.console(seat).write32(a.custom + a.timer, 0);
                    c.timer = 0;
                }
                c.timer_own = false;
            } else if !c.timer_own && o.in_custom && !o.done && o.timer != 0 {
                link.console(seat).write32(a.custom + a.timer, o.timer);
                c.timer = o.timer;
                c.timer_own = true;
            }
        }
    }

    fn restored(&self, link: &mut Link) {
        // A jump (a join, a catch-up): what was seen before is of another
        // moment. A done player's banner is covered (unlit) before the
        // first tick from here draws it: its blink is taken up from the
        // next tick on.
        let mut consoles = self.consoles.lock().unwrap();
        for seat in 0..2 {
            let nds = link.console(seat);
            let Some(a) = addrs_of(nds) else { continue };
            let c = &mut consoles[seat];
            c.fighting = nds.read8(a.battle) == FIGHTING;
            c.in_custom = c.fighting && nds.read8(a.battle + 0x07) == IN_CUSTOM;
            let step = nds.read8(a.custom + 0x04);
            c.done = c.in_custom && (step == 7 || (step == 2 && nds.read8(a.custom + 0x05) == 2));
            c.last_step = None;
            c.last_counter = None;
            c.lit_map = None;
            c.looks = None;
            c.lit_trail.clear();
            c.banner_lit = false;
            c.paste_banner = false;
            // Its timer counts on its own only while still choosing.
            c.timer = nds.read32(a.custom + a.timer);
            c.timer_own = c.in_custom && !c.done;
            // Of another moment too: the memory it would put back is the
            // snapshot's now.
            c.banner_cover = None;
            c.camera = None;
            c.build = nds.read32(HEADER_GAME_CODE);
            if c.in_custom && c.shadow.is_none() {
                c.shadow = find_shadow(nds, a);
            }
        }
        for seat in 0..2 {
            if consoles[seat].shadow.is_none() && consoles[1 - seat].shadow.is_some() && consoles[0].build == consoles[1].build {
                consoles[seat].shadow = consoles[1 - seat].shadow;
            }
        }
        for seat in 0..2 {
            let c = &consoles[seat];
            if c.in_custom && c.done && self.hiding.hides(seat, item::CUSTOM_DONE) {
                let shadow = c.shadow.flatten();
                let mut cover = BannerCover::default();
                set_banner(link.console(seat), None, shadow, &mut cover);
                consoles[seat].banner_cover = Some(cover);
                consoles[seat].cover_frames = 2;
            }
        }
    }

    fn apply(&self, seat: usize, frame: &mut [u8], scale: usize) {
        let mut consoles = self.consoles.lock().unwrap();
        let c = &mut consoles[seat];
        let h = &self.hiding;
        if !c.fighting {
            c.shown_bar = None;
            return;
        }
        // The bar as the game drew it, asked before any edit ("Hidden"
        // drawn over it reads as no bar), and not faded (the match opens
        // in a fade from white: a bar kept then stayed faded).
        let bar_drawn = bar_on_screen(frame, scale) && !c.faded.iter().any(|&f| f);
        // The Custom Screen: that console's touch screen, blank all battle.
        if h.hides(seat, item::CUSTOM_SCREEN) {
            let stride = 512 * scale * 4;
            for y in 0..H * scale {
                let at = y * stride + 256 * scale * 4;
                if at + 256 * scale * 4 <= frame.len() {
                    for px in frame[at..at + 256 * scale * 4].chunks_exact_mut(4) {
                        px.copy_from_slice(&[0, 0, 0, 0xff]);
                    }
                }
            }
        }
        // Right after a jump, a done player's banner as drawn before it:
        // the sky beside it over it, for that frame. Garbled by the game's
        // letters: the banner as last shown.
        let stride = 512 * scale * 4;
        let banner_rows = |y: usize| {
            let at = (BANNER_PASTE_RECT.y * scale + y) * stride + BANNER_PASTE_RECT.x * scale * 4;
            at..at + BANNER_PASTE_RECT.w * scale * 4
        };
        if c.cover_frames > 0 {
            match &c.shown_banner {
                Some((s, rows)) if c.paste_banner && *s == scale && BANNER_PASTE_RECT.y * scale * stride + rows.len() <= frame.len() => {
                    let w = BANNER_PASTE_RECT.w * scale * 4;
                    for y in 0..BANNER_PASTE_RECT.h * scale {
                        frame[banner_rows(y)].copy_from_slice(&rows[y * w..(y + 1) * w]);
                    }
                }
                _ => fill_rows(frame, scale, BANNER_RECT, BANNER_RECT.x - 1),
            }
        } else {
            c.paste_banner = false;
            if (BANNER_PASTE_RECT.y + BANNER_PASTE_RECT.h) * scale * stride <= frame.len() {
                let mut rows = Vec::with_capacity(BANNER_PASTE_RECT.w * BANNER_PASTE_RECT.h * scale * scale * 4);
                for y in 0..BANNER_PASTE_RECT.h * scale {
                    rows.extend_from_slice(&frame[banner_rows(y)]);
                }
                c.shown_banner = Some((scale, rows));
            }
        }
        // The Noise number: the box's colour over the digits, then what
        // stands in its place for this box colour.
        if h.hides(seat, item::NOISE_NUMBER) {
            fill_rows(frame, scale, NOISE_DIGITS, NOISE_BOX_SAMPLE_X);
            let sheet = match h.hidden_noise() {
                tango_match::spectator::HiddenNoise::Ranges => Some(0),
                tango_match::spectator::HiddenNoise::QuestionMarks => Some(1 + c.noise_question),
                tango_match::spectator::HiddenNoise::ColourOnly => None,
            };
            if let (Some(sheet), Some(box_colour)) = (sheet, pixel(frame, scale, NOISE_BOX_COLOUR_AT)) {
                let band = noise_band(box_colour);
                let shift = brightness_shift(box_colour, NOISE_BOX_COLOURS[band]);
                let stride = 512 * scale * 4;
                for &(x, y, colour) in &noise_sheets()[sheet][band] {
                    let colour = [tint(colour[0], shift), tint(colour[1], shift), tint(colour[2], shift), 0xff];
                    for sy in y * scale..(y + 1) * scale {
                        for sx in x * scale..(x + 1) * scale {
                            let at = sy * stride + sx * 4;
                            if at + 4 <= frame.len() {
                                frame[at..at + 4].copy_from_slice(&colour);
                            }
                        }
                    }
                }
            }
        }
        // Done with the Custom Screen: the bar shows the cards just
        // picked, so unless the player shows them, it stays as the viewer
        // last saw it before OK (emptied, it would tell that they're
        // done) until the Custom Screen closes. Joined since: empty.
        let stride = 512 * scale * 4;
        let bar_rows = BAR_ROWS.start * scale * stride..(BAR_ROWS.end * scale * stride).min(frame.len());
        if c.done && h.hides(seat, item::HAND_WHEN_DONE) {
            // Hand and count both hidden: before OK the bar only ever
            // said "Hidden" on an empty bar, so that, drawn on the live
            // bar (a bar kept from the match's opening fade stayed faded).
            if h.hides(seat, item::HAND) && h.hides(seat, item::HAND_COUNT) {
                if let Some(bar) = cover_bar(frame, scale, 0..=W) {
                    draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                }
                return;
            }
            match &c.shown_bar {
                Some((s, bar)) if *s == scale && bar.len() == bar_rows.len() => {
                    // Only the top screen's half of each row.
                    for (row, src) in frame[bar_rows].chunks_mut(stride).zip(bar.chunks(stride)) {
                        row[..256 * scale * 4].copy_from_slice(&src[..256 * scale * 4]);
                    }
                }
                _ => {
                    // Joined since (nothing seen before OK): the bar as
                    // this player's hiding shows it with no card up, and
                    // "Hidden" where they hide their hand.
                    if let Some(bar) = cover_bar(frame, scale, 0..=W) {
                        if h.hides(seat, item::HAND) {
                            draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                        }
                    }
                }
            }
            return;
        }
        // The bar's inside in its own colour, as it looks with no card:
        // the class squares' part for the count, the rest for the cards.
        match (h.hides(seat, item::HAND), h.hides(seat, item::HAND_COUNT)) {
            (true, true) => {
                // The count hidden too: "Hidden" whether or not a card
                // is up, so it tells nothing.
                if let Some(bar) = cover_bar(frame, scale, 0..=W) {
                    draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                }
            }
            (true, false) => {
                // A card up now? Then a blank one in its place.
                let up = pixel(frame, scale, BAR_SAMPLE).is_some_and(|bar| {
                        (PICTURE.y..PICTURE.y + PICTURE.h)
                            .any(|y| (PICTURE.x..PICTURE.x + PICTURE.w).any(|x| pixel(frame, scale, (x, y)) != Some(bar)))
                    });
                let class = if h.hides(seat, item::CARD_CLASS) { WHITE } else { c.card_class };
                if let Some(bar) = cover_bar(frame, scale, SQUARES_END_X + 1..=W) {
                    if up {
                        draw_art(frame, scale, PICTURE, &blank_cards()[class], bar);
                        draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                    }
                }
            }
            (false, true) => {
                cover_bar(frame, scale, 0..=SQUARES_END_X);
            }
            (false, false) => {}
        }
        // The class hidden, the count shown: white squares over the ones
        // shown (under them, Standard's frame, from the trap).
        if h.hides(seat, item::CARD_CLASS) && !h.hides(seat, item::HAND_COUNT) && bar_on_screen(frame, scale) {
            if let Some(bar) = pixel(frame, scale, BAR_SAMPLE) {
                for k in 0..MAX_SQUARES {
                    let r = Rect { x: SQUARES_RIGHT_X - SQUARE_W * k, y: SQUARES_Y, w: SQUARE_W, h: SQUARE_H };
                    if pixel(frame, scale, (r.x + SQUARE_W / 2, r.y + SQUARE_H / 2)) != Some(bar) {
                        draw_art(frame, scale, r, white_square(), bar);
                    }
                }
            }
        }
        // Kept only as the game drew it: a viewer catching up (a jump to
        // a snapshot), or a console not drawn while not shown, can give a
        // frame that isn't (all white), which kept and pasted after OK
        // was a white strip.
        if bar_drawn {
            c.shown_bar = Some((scale, frame[bar_rows].to_vec()));
        }
    }
}
