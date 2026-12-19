//! The Lock-On markers, left out of the picture by their host tags.

use super::addrs::{in_ram, Addrs};
use super::traps::{count, Trap};
use sango_backend_melonds::Nds;
use sango_match::spectator::{self as item, Hiding};
use std::sync::Arc;

/// Player object -> its hand object; hand +0x0a the reticule's handle,
/// +0x0b the arrows'; object +0xa0 its model instance.
const PLAYER_HAND: u32 = 0x15c;
const HAND_RETICULE: u32 = 0x0a;
const HAND_ARROWS: u32 = 0x0b;
const OBJ_MODEL: u32 = 0xa0;
const RENDER_OBJ: u32 = 0x7c;
/// The model draw's one return (`pop {r4, r5, r6, pc}`), from its entry,
/// in all four builds: every geometry command a model sends goes
/// straight into the geometry FIFO between the two (no command buffer in
/// battle, seen on recorded JP matches).
const MODEL_DRAW_END: u32 = 0x1bc;
/// The emulator's host tags on a Lock-On marker's geometry commands and
/// so its polygons ([`Nds::set_gx_host_tag`]), one per marker.
const TAG_RETICULE: u8 = 1;
const TAG_ARROWS: u8 = 2;
/// The geometry a viewer's jump brought, which never had the host's tags
/// (the players' consoles draw the markers): [`Filter::restored`].
pub(super) const TAG_LOADED: u8 = 4;

/// The tags console `seat` leaves out of the picture: a hidden marker's,
/// and while either is hidden what a jump brought ([`TAG_LOADED`]).
pub(super) fn hidden_tags(hiding: &Hiding, seat: usize) -> u8 {
    let reticule = hiding.hides(seat, item::LOCK_ON);
    let arrows = hiding.hides(seat, item::LOCK_ON_TYPE);
    (if reticule { TAG_RETICULE } else { 0 })
        | (if arrows { TAG_ARROWS } else { 0 })
        | (if reticule || arrows { TAG_LOADED } else { 0 })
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

/// A viewer's Lock-On marker traps on console `seat`.
pub(super) fn marker_traps(a: &'static Addrs, seat: usize, hiding: Arc<Hiding>) -> Vec<Trap> {
    let mut traps: Vec<Trap> = Vec::new();

    // The Lock-On markers (3D models), drawn as the game draws them, all
    // their work done and every command sent: the emulator tags what each
    // marker's draw sends and leaves those polygons out of the picture
    // alone ([`Nds::set_hidden_gx_host_tags`]). They only stand on the
    // console of the player locking on, so they are that player's. The
    // BREAK effect is another object and still draws.
    let h = hiding;
    traps.push((
        a.model_draw,
        Box::new(move |nds: &mut Nds| {
            let hidden = hidden_tags(&h, seat);
            nds.set_hidden_gx_host_tags(hidden);
            let hide_reticule = hidden & TAG_RETICULE != 0;
            let hide_arrows = hidden & TAG_ARROWS != 0;
            let drawing = nds.reg(1).wrapping_sub(RENDER_OBJ);
            let tag = if !in_ram(drawing) {
                0
            } else if is_marker(nds, a, HAND_RETICULE, drawing) {
                if hide_reticule {
                    count(0);
                }
                TAG_RETICULE
            } else if is_marker(nds, a, HAND_ARROWS, drawing) {
                if hide_arrows {
                    count(1);
                }
                TAG_ARROWS
            } else {
                0
            };
            nds.set_gx_host_tag(tag);
        }),
    ));
    traps.push((
        a.model_draw + MODEL_DRAW_END,
        Box::new(|nds: &mut Nds| nds.set_gx_host_tag(0)),
    ));
    traps
}
