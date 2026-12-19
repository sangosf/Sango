//! The top screen's "MORE n TURN" banner, kept blinking for a done
//! player in their console's video memory and map copy.

use super::addrs::Addrs;
use super::frame::Rect;
use sango_backend_melonds::Nds;

/// The top screen's "MORE n TURN" banner: background 3's map, rows 0-1,
/// columns 9-22 (its tiles from 0x60, palette 14; a done player's
/// "CUSTOMIZING" takes the same tile slots with its own graphics, in
/// palette 5, and its plate). Unlit, those entries are 0.
pub(super) const BANNER_MAP_COLS: std::ops::Range<u32> = 9..23;
const BANNER_MAP_ROWS: u32 = 2;
/// The banner on screen, "CUSTOMIZING"'s plate included (x 81..175,
/// y 3..14).
pub(super) const BANNER_RECT: Rect = Rect { x: 81, y: 3, w: 95, h: 12 };
/// The banner and the rows the game's letters spill into when they
/// land under a lit cover (x 72..183, y 0..15; the timer starts at y 16).
pub(super) const BANNER_PASTE_RECT: Rect = Rect { x: 72, y: 0, w: 112, h: 16 };
/// The Custom Screen object's counter, +1 every battle step (30 a
/// second): "MORE n TURN" (and "CUSTOMIZING") is lit while bit 4 is set,
/// on screen 3 ticks after the counter (checked on every tick of a
/// recorded match). At OK it holds, then counts on 57 ticks behind where
/// it was going (all 10 OKs in 6 recorded matches): 28 counts behind on
/// the ticks it counts, 29 on the others.
pub(super) const CUSTOM_COUNTER: u32 = 0x30;
pub(super) const OK_HOLD_COUNTS: u8 = 28;
pub(super) const COUNTER_TO_SCREEN_TICKS: usize = 3;

/// Background 3's map entry address and its tiles' base (engine A, the
/// top screen in battle), from its control register.
fn bg3(nds: &mut Nds) -> (u32, u32) {
    let cnt = nds.read16(0x0400_000e) as u32;
    (0x0600_0000 + ((cnt >> 8) & 0x1f) * 0x800, 0x0600_0000 + ((cnt >> 2) & 0xf) * 0x4000)
}

/// The banner's map entries (rows 0-1, [`BANNER_MAP_COLS`]).
pub(super) fn banner_map(nds: &mut Nds) -> Option<Vec<u16>> {
    let (map, _) = bg3(nds);
    Some(
        (0..BANNER_MAP_ROWS)
            .flat_map(|y| BANNER_MAP_COLS.map(move |x| (y, x)))
            .map(|(y, x)| nds.read16(map + (y * 32 + x) * 2))
            .collect(),
    )
}

/// Whether banner map entries show "MORE n TURN" (palette 14).
pub(super) fn map_lit(map: &[u16]) -> bool {
    map.iter().any(|&e| e & 0x3ff != 0 && e >> 12 == 14)
}

/// Background 3's map in main memory: the build's address, once it holds
/// what video memory does with the banner showing, or the place near it
/// that does (the copy can trail by a step, so it is asked again until
/// then). `None` until then.
pub(super) fn find_shadow(nds: &mut Nds, a: &Addrs) -> Option<Option<u32>> {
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
pub(super) struct BannerCover {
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
    pub(super) fn overwritten(&self, nds: &mut Nds) -> bool {
        self.words32.iter().any(|(&at, &(_, ours))| nds.read32(at) != ours)
    }

    /// At the Custom Screen's close: the game's graphics back where ours
    /// still stand, and the banner's map entries emptied (the game's,
    /// "CUSTOMIZING", are gone by then: put back, they stayed on).
    pub(super) fn undo(self, nds: &mut Nds) {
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
pub(super) struct BannerLooks {
    tiles: Vec<(u32, Vec<u32>)>,
    palette: Vec<u32>,
}

/// A console's banner graphics for `map`, as in its video memory now.
pub(super) fn banner_looks(nds: &mut Nds, map: &[u16]) -> BannerLooks {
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
pub(super) fn set_banner(dst: &mut Nds, lit: Option<(&[u16], &BannerLooks)>, shadow: Option<u32>, cover: &mut BannerCover) {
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
