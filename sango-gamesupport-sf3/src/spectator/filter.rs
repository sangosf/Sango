//! The viewer's frame edits ([`Filter`]): what each console's frame
//! shows, observed every tick and applied to each frame.

use super::addrs::{addrs_of, BATTLE_OVER, FIGHTING, HEADER_GAME_CODE, IN_CUSTOM};
use super::banner::{
    banner_looks, banner_map, find_shadow, map_lit, set_banner, BannerCover, BannerLooks, BANNER_PASTE_RECT,
    BANNER_RECT, COUNTER_TO_SCREEN_TICKS, CUSTOM_COUNTER, OK_HOLD_COUNTS,
};
use super::card_bar::{
    bar_on_screen, blank_cards, cover_bar, current_card_class, draw_art, draw_hidden, white_square, BAR_ROWS,
    BAR_SAMPLE, MAX_SQUARES, PICTURE, SQUARES_END_X, SQUARES_RIGHT_X, SQUARES_Y, SQUARE_H, SQUARE_W, WHITE,
};
use super::frame::{brightness_shift, fill_rows, pixel, tint, Rect, H, W};
use super::hidden_label::{hidden_text, NameSource};
use super::lock_on::{hidden_tags, TAG_LOADED};
use super::noise::{
    noise_band, noise_sheets, NOISE_BOX_COLOURS, NOISE_BOX_COLOUR_AT, NOISE_BOX_SAMPLE_X, NOISE_CHANGE_PERCENT,
    NOISE_DIGITS, NOISE_STEP_TICKS,
};
use super::timer_digits::{paint_sprite, timer_digits, Sprite, DIGITS_TO_SCREEN_TICKS};
use super::traps::count;
use sango_backend_melonds::{Link, Nds};
use sango_match::spectator::{self as item, Hiding};
use std::sync::{Arc, Mutex};

/// One console's state for the frame edits.
#[derive(Default)]
struct Console {
    /// On the battle's screens: fighting (the Custom Screen is the
    /// bottom screen all battle), or the battle over until the results
    /// ([`BATTLE_OVER`]).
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
    /// "Hidden" in the game's font, once read.
    hidden_text: Option<Vec<u8>>,
    /// The counter's last step before OK, seen (its value and tick): the
    /// banner's blink goes on from it, exactly, for a viewer there then.
    last_step: Option<(u8, u64)>,
    /// The counter last tick.
    last_counter: Option<u8>,
    /// The banner's lit map entries (rows 0-1, [`BANNER_MAP_COLS`]), as
    /// last seen before OK.
    ///
    /// [`BANNER_MAP_COLS`]: super::banner::BANNER_MAP_COLS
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
    /// The timer's digits to paint over this console's top screen, while
    /// its player hides being done: the other console's
    /// ([`timer_digits`]), as read the last few ticks (oldest first; the
    /// screen trails them, [`DIGITS_TO_SCREEN_TICKS`]). Empty: none.
    timer_trail: std::collections::VecDeque<Vec<Sprite>>,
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

impl sango_backend_melonds::DisplayFilter for Filter {
    fn observe(&self, link: &mut Link) {
        let mut consoles = self.consoles.lock().unwrap();
        for seat in 0..2 {
            let nds = link.console(seat);
            let Some(a) = addrs_of(nds) else { continue };
            let c = &mut consoles[seat];
            let state = nds.read8(a.battle);
            c.fighting = state == FIGHTING || state == BATTLE_OVER;
            c.faded = [c.faded[1], top_faded(nds)];
            let in_custom = state == FIGHTING && nds.read8(a.battle + 0x07) == IN_CUSTOM;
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
        // A done player's timer, while they hide being done: the game
        // clears it at OK and its digits go. The other console, still
        // choosing, counts the same (both screens open on the same battle
        // step and count every step), so its digits, as its video memory
        // holds them, go over this console's top screen (`apply`): on the
        // picture alone, the console left to do the player's work (keeping
        // its count going moved its frames). Both done: no digits on
        // either, as in the game.
        for seat in 0..2 {
            let paint = {
                let (c, o) = (&consoles[seat], &consoles[1 - seat]);
                c.in_custom && c.done && self.hiding.hides(seat, item::CUSTOM_DONE) && o.in_custom && !o.done
            };
            let digits = if paint { timer_digits(link.console(1 - seat)) } else { Vec::new() };
            let trail = &mut consoles[seat].timer_trail;
            trail.push_back(digits);
            while trail.len() > DIGITS_TO_SCREEN_TICKS + 1 {
                trail.pop_front();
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
            let state = nds.read8(a.battle);
            c.fighting = state == FIGHTING || state == BATTLE_OVER;
            c.in_custom = state == FIGHTING && nds.read8(a.battle + 0x07) == IN_CUSTOM;
            let step = nds.read8(a.custom + 0x04);
            c.done = c.in_custom && (step == 7 || (step == 2 && nds.read8(a.custom + 0x05) == 2));
            c.last_step = None;
            c.last_counter = None;
            c.lit_map = None;
            c.looks = None;
            c.lit_trail.clear();
            c.banner_lit = false;
            c.paste_banner = false;
            c.timer_trail.clear();
            // Of another moment too: the memory it would put back is the
            // snapshot's now.
            c.banner_cover = None;
            c.build = nds.read32(HEADER_GAME_CODE);
            if c.in_custom && c.shadow.is_none() {
                c.shadow = find_shadow(nds, a);
            }
        }
        for seat in 0..2 {
            let nds = link.console(seat);
            if addrs_of(nds).is_none() {
                continue;
            }
            // The players' consoles draw the Lock-On markers, so what a
            // jump brings came untagged: a marker would show from it
            // until the game's next flushes, one that stood when the
            // state was taken too (gone since, its polygons still
            // latched). In a battle, with either hidden, all of it is
            // left out of the picture, the draw the state cut in two
            // included (host state, like the tags): the first few
            // pictures' 3D, which the viewer is never shown, is missing
            // all or part of it.
            let hidden = hidden_tags(&self.hiding, seat);
            if hidden != 0 && consoles[seat].fighting {
                nds.set_hidden_gx_host_tags(hidden);
                nds.tag_held_gx(TAG_LOADED);
            }
            // Sounds: what the traps knew is of another moment. Until
            // they read the engine's records again, at the sound
            // driver's next pass (about 5 ms), nothing is heard.
            if [item::CUSTOM_SCREEN, item::LOCK_ON, item::LOCK_ON_TYPE].into_iter().any(|i| self.hiding.hides(seat, i)) {
                nds.set_audio_host_mute(u16::MAX);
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
        // A done player's timer, while they hide being done: the other
        // console's digits (see `observe`).
        if c.timer_trail.len() > DIGITS_TO_SCREEN_TICKS {
            for sprite in &c.timer_trail[0] {
                paint_sprite(frame, scale, sprite);
            }
        }
        // The Noise number: the box's colour over the digits, then what
        // stands in its place for this box colour.
        if h.hides(seat, item::NOISE_NUMBER) {
            fill_rows(frame, scale, NOISE_DIGITS, NOISE_BOX_SAMPLE_X);
            let sheet = match h.hidden_noise() {
                sango_match::spectator::HiddenNoise::Ranges => Some(0),
                sango_match::spectator::HiddenNoise::QuestionMarks => Some(1 + c.noise_question),
                sango_match::spectator::HiddenNoise::ColourOnly => None,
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
        // shown. Under them are the game's own squares in their classes'
        // colours; every class's square has the same outline, and what
        // the art leaves uncovered at its corners is the same for all of
        // them (checked on a recorded match's 64 squares).
        if h.hides(seat, item::CARD_CLASS) && !h.hides(seat, item::HAND_COUNT) && bar_on_screen(frame, scale) {
            if let Some(bar) = pixel(frame, scale, BAR_SAMPLE) {
                let mut covered = false;
                for k in 0..MAX_SQUARES {
                    let r = Rect { x: SQUARES_RIGHT_X - SQUARE_W * k, y: SQUARES_Y, w: SQUARE_W, h: SQUARE_H };
                    if pixel(frame, scale, (r.x + SQUARE_W / 2, r.y + SQUARE_H / 2)) != Some(bar) {
                        draw_art(frame, scale, r, white_square(), bar);
                        covered = true;
                    }
                }
                if covered {
                    count(3);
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
