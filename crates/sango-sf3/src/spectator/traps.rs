//! The viewer pair's traps, and how often they hid something.

use super::addrs::addrs_of;
use super::lock_on::marker_traps;
use super::sound::sound_traps;
use sango_backend_melonds::Nds;
use sango_match::spectator::Hiding;
use std::sync::Arc;

pub type Trap = (u32, Box<dyn FnMut(&mut Nds)>);

/// How often each trap has hidden something, for checks and diagnostics:
/// Lock-On reticule draws, Lock-On arrow draws, sounds, and the frames
/// whose class squares were covered.
static HIDDEN: [std::sync::atomic::AtomicU32; 4] = [const { std::sync::atomic::AtomicU32::new(0) }; 4];

/// See [`HIDDEN`]: (reticule draws, arrow draws, sounds, class frames).
pub fn hidden_counts() -> [u32; 4] {
    HIDDEN.each_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed))
}

pub(super) fn count(i: usize) {
    HIDDEN[i].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// The viewer pair's traps on console `seat` (player `seat`), the ARM9's
/// and the ARM7's, to join the standing sets the walk leaves. Each checks
/// `hiding` as it fires, so a changed setting takes effect at once (on
/// sounds from their next start).
pub fn traps(nds: &mut Nds, seat: usize, hiding: Arc<Hiding>, music: Option<bool>) -> (Vec<Trap>, Vec<Trap>) {
    let Some(a) = addrs_of(nds) else { return (Vec::new(), Vec::new()) };
    let (mut traps, traps7) = sound_traps(nds, seat, Some(hiding.clone()), music);
    traps.extend(marker_traps(a, seat, hiding));
    (traps, traps7)
}
