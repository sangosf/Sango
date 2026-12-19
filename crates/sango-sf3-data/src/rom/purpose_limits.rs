//! The Purpose bonuses' steps and caps, read from the cart's code.

use super::*;

/// The Purpose bonuses' steps and caps, read from the code that applies
/// them (`func_0202b820`, the ability switch: RE notes
/// docs/card_damage_bonus.md), so a Mod that changed them is shown as
/// it plays. Each bonus has its own case, found by its shape in Thumb:
///
/// ```text
/// adds r0, r4, #0 ; adds r0, #OFF ; ldrb r0, [r0] ; adds r1, r0, #STEP
/// ```
///
/// `OFF` is the bonus's byte in the player's stats (+0x24 Access Lv,
/// +0x25 Finalize Turns, +0x26..+0x2c the Attack Stars). The cap follows
/// as `cmp r0, #CAP ; bls ; movs r0, #CAP` (Access Lv), or in a `bl` to
/// a helper starting `cmp r1, #CAP` (the others). Anything not found
/// exactly as expected keeps the game's number, so a cart whose code was
/// rewritten some other way reads as the game as sold.
pub fn purpose_limits(code: &[u8]) -> PurposeLimits {
    let hw: Vec<u16> = code.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let at = |i: usize| hw.get(i).copied().unwrap_or(0);
    // (offset, step, cap) of every case, in code order.
    let mut cases: Vec<(u8, u8, Option<u8>)> = Vec::new();
    for i in 0..hw.len().saturating_sub(4) {
        if !(hw[i] == 0x1c20 && hw[i + 1] & 0xff00 == 0x3000 && hw[i + 2] == 0x7800 && hw[i + 3] & 0xfe3f == 0x1c01) {
            continue;
        }
        let off = (hw[i + 1] & 0xff) as u8;
        if !(0x24..=0x2c).contains(&off) {
            continue;
        }
        let step = ((hw[i + 3] >> 6) & 7) as u8;
        let mut cap = None;
        for j in i + 4..i + 14 {
            let h = at(j);
            if h & 0xf800 == 0xf000 && at(j + 1) & 0xf800 == 0xf800 {
                let mut o = (((h & 0x7ff) as i32) << 12) | (((at(j + 1) & 0x7ff) as i32) << 1);
                if o & 0x40_0000 != 0 {
                    o -= 0x80_0000;
                }
                let target = (2 * j as i64 + 4 + o as i64) / 2;
                let t = usize::try_from(target).ok().map_or(0, at);
                if t & 0xff00 == 0x2900 && at(usize::try_from(target).unwrap_or(0) + 2) == 0x2000 | (t & 0xff) {
                    cap = Some((t & 0xff) as u8);
                }
                break;
            }
            if h & 0xff00 == 0x2800 && at(j + 2) == 0x2000 | (h & 0xff) {
                cap = Some((h & 0xff) as u8);
                break;
            }
        }
        cases.push((off, step, cap));
    }
    let only = |off: u8| -> Vec<(u8, Option<u8>)> {
        cases.iter().filter(|c| c.0 == off).map(|c| (c.1, c.2)).collect()
    };
    let mut limits = PurposeLimits::default();
    if let [(s1, Some(c1)), (s2, Some(c2))] = only(0x25)[..] {
        if c1 == c2 {
            limits.turn_steps = [s1, s2];
            limits.turn_cap = c1;
        }
    }
    if let [(s, Some(c))] = only(0x24)[..] {
        limits.access_step = s;
        limits.access_cap = c;
    }
    // The stats' star bytes: none, Sword, Break, then the elements.
    const STAR_BYTES: [u8; NUM_STAR_KINDS] = [0x26, 0x29, 0x2a, 0x2b, 0x2c, 0x27, 0x28];
    for (kind, off) in STAR_BYTES.into_iter().enumerate() {
        if let [(s, Some(c))] = only(off)[..] {
            limits.star_steps[kind] = s;
            limits.star_caps[kind] = c;
        }
    }
    limits
}
