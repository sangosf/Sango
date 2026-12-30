//! The netplay settings matches are armed with, and the harness's link
//! guard switch.

use std::sync::atomic::{AtomicBool, Ordering};

/// The direct input feed's setting, which the registration follows:
/// on, the battle sees a press one battle frame after it was made (the
/// game's own minimum); off, three, as on hardware. Both peers must
/// agree, so it is part of the sim version, and the lobby turns away a
/// peer on the other setting. On by default.
static DIRECT_INPUT: AtomicBool = AtomicBool::new(true);

/// Flip the direct input feed for every match started from here on.
/// A host's settings toggle.
pub fn set_direct_input(on: bool) {
    DIRECT_INPUT.store(on, Ordering::Relaxed);
}

/// Whether matches started now use the direct input feed.
pub fn direct_input() -> bool {
    DIRECT_INPUT.load(Ordering::Relaxed)
}

/// Sim 15's longer CPU slices for matches started from here on (off
/// with the Settings > Netplay toggle for sim 14). Like the feed, both peers must agree, so it is part of
/// the sim version and the lobby turns away a peer on the other one. On
/// by default: sim 15.
static LONG_SLICES: AtomicBool = AtomicBool::new(true);

/// Sim 15 (on) or 14 (off) for every match started from here on.
pub fn set_long_slices(on: bool) {
    LONG_SLICES.store(on, Ordering::Relaxed);
}

/// Whether matches started now run sim 15.
pub fn long_slices() -> bool {
    LONG_SLICES.load(Ordering::Relaxed)
}

/// The settings a peer reporting the live sim version `sim` plays with:
/// the direct input feed, and sim 15 (`None` while the feed is off, which
/// hides it). `None` for a sim no setting picks today: another build's.
pub fn settings_of(sim: u16) -> Option<(bool, Option<bool>)> {
    match sim {
        8 => Some((false, None)),
        14 => Some((true, Some(false))),
        15 => Some((true, Some(true))),
        _ => None,
    }
}

/// Whether the feed passes the battle's link check while fighting
/// ([`priming`]'s `link_check`). Always on in play; a test harness turns
/// it off to show what a trip does without it.
pub(super) static LINK_GUARD: AtomicBool = AtomicBool::new(true);

#[doc(hidden)]
pub fn set_link_guard(on: bool) {
    LINK_GUARD.store(on, Ordering::Relaxed);
}
