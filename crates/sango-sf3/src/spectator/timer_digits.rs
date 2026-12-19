//! The Custom Screen timer's digits, read from one console and painted
//! over the other's top screen.

use super::frame::{H, W};
use sango_backend_melonds::Nds;

/// A sprite as the screen shows it: its top-left (native pixels), size,
/// and RGBA8 pixels (alpha 0 where it lets the screen through).
#[derive(Clone)]
pub(super) struct Sprite {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

/// The Custom Screen timer's three digits: 8x16 sprites at x 116, 124
/// and 132, y 16, on the top screen (RE notes docs/wifi_timer.md; their
/// OAM entries seen on a recorded match: 16 colours, palette 2).
const TIMER_XS: [u32; 3] = [116, 124, 132];
const TIMER_Y: u32 = 16;
/// The sprites read after a tick are on screen two ticks later (the
/// painted digits matched the other console's own, pixel for pixel, on
/// every tick of a recorded Custom Screen).
pub(super) const DIGITS_TO_SCREEN_TICKS: usize = 2;

/// A sprite's size (width, height) by its shape (OAM attribute 0's top
/// bits) and size (attribute 1's).
const SPRITE_SIZES: [[(u32, u32); 4]; 3] = [
    [(8, 8), (16, 16), (32, 32), (64, 64)],
    [(16, 8), (32, 8), (32, 16), (64, 32)],
    [(8, 16), (8, 32), (16, 32), (32, 64)],
];

/// One of a 15-bit colour's channels as the emulator's frames have it.
fn channel(c: u16) -> u8 {
    let v = (c & 0x1f) as u8;
    (v << 3) | (v >> 3)
}

/// The timer's digits as `nds` shows them on its top screen now: its
/// sprites at the timer's places, from its OAM, video memory and
/// palette (reads only). None while they blink off or aren't drawn, and
/// none while the top screen is brightened or darkened or the sprites
/// are of a kind not read here (only unrotated 16-colour ones, mapped
/// in one dimension, as the game's are).
pub(super) fn timer_digits(nds: &mut Nds) -> Vec<Sprite> {
    // POWCNT1 bit 15: engine A on the top screen.
    let (io, oam, palette, vram) = if nds.read16(0x0400_0304) & 0x8000 != 0 {
        (0x0400_0000, 0x0700_0000, 0x0500_0200, 0x0640_0000)
    } else {
        (0x0400_1000, 0x0700_0400, 0x0500_0600, 0x0660_0000)
    };
    let dispcnt = nds.read32(io);
    if dispcnt & 0x10 == 0 {
        return Vec::new();
    }
    let bright = nds.read16(io + 0x6c);
    if bright & 0xc000 != 0 && bright & 0x1f != 0 {
        return Vec::new();
    }
    // The blend unit brightening or darkening sprites.
    let blend = nds.read16(io + 0x50);
    if blend & 0x10 != 0 && (blend >> 6) & 3 >= 2 && nds.read16(io + 0x54) & 0x1f != 0 {
        return Vec::new();
    }
    let boundary = 32u32 << ((dispcnt >> 20) & 3);
    let mut out = Vec::new();
    for i in 0..128u32 {
        let attr0 = nds.read16(oam + i * 8);
        let attr1 = nds.read16(oam + i * 8 + 2);
        let attr2 = nds.read16(oam + i * 8 + 4);
        // Rotated or hidden, 256 colours, or not a plain one (see-through,
        // a window, a bitmap).
        if attr0 & 0x0300 != 0 || attr0 & 0x2000 != 0 || (attr0 >> 10) & 3 != 0 {
            continue;
        }
        let (x, y) = ((attr1 & 0x1ff) as u32, (attr0 & 0xff) as u32);
        if y != TIMER_Y || !TIMER_XS.contains(&x) {
            continue;
        }
        let Some(&(w, h)) = SPRITE_SIZES.get((attr0 >> 14) as usize).map(|s| &s[(attr1 >> 14) as usize]) else {
            continue;
        };
        let bank = (attr2 >> 12) as u32;
        let colours: Vec<[u8; 4]> = (0..16)
            .map(|k| {
                let c = nds.read16(palette + bank * 32 + k * 2);
                [channel(c), channel(c >> 5), channel(c >> 10), 0xff]
            })
            .collect();
        let base = vram + (attr2 & 0x3ff) as u32 * boundary;
        let (hflip, vflip) = (attr1 & 0x1000 != 0, attr1 & 0x2000 != 0);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for py in 0..h {
            for px in 0..w {
                let sx = if hflip { w - 1 - px } else { px };
                let sy = if vflip { h - 1 - py } else { py };
                let byte = nds.read8(base + ((sy / 8) * (w / 8) + sx / 8) * 32 + (sy % 8) * 4 + (sx % 8) / 2);
                let index = if sx % 2 == 0 { byte & 0xf } else { byte >> 4 };
                if index != 0 {
                    let at = ((py * w + px) * 4) as usize;
                    rgba[at..at + 4].copy_from_slice(&colours[index as usize]);
                }
            }
        }
        out.push(Sprite { x: x as usize, y: y as usize, w: w as usize, h: h as usize, rgba });
    }
    out
}

/// `sprite` over the top screen, where it isn't see-through.
pub(super) fn paint_sprite(frame: &mut [u8], scale: usize, sprite: &Sprite) {
    let stride = 512 * scale * 4;
    for py in 0..sprite.h {
        for px in 0..sprite.w {
            let at = (py * sprite.w + px) * 4;
            let colour = &sprite.rgba[at..at + 4];
            if colour[3] == 0 || sprite.x + px >= W || sprite.y + py >= H {
                continue;
            }
            for sy in (sprite.y + py) * scale..(sprite.y + py + 1) * scale {
                for sx in (sprite.x + px) * scale..(sprite.x + px + 1) * scale {
                    let to = sy * stride + sx * 4;
                    if to + 4 <= frame.len() {
                        frame[to..to + 4].copy_from_slice(colour);
                    }
                }
            }
        }
    }
}
