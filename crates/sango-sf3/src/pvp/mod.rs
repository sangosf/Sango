//! PvP-engine support: the priming walk.
//!
//! Nothing here touches the link protocol: the two consoles negotiate
//! for real over emulated local wireless. Priming is PC redirects into
//! the game's own code: every menu state,
//! sound and byte of the save is written by the game itself.
//!
//! The route, power-on to a Wave Battle: the logo and notice (timed),
//! the intro movie (skippable), the title's PRESS START, the file select
//! (DATA01/DATA02), CONTINUE, the field's Menu button, the menu's
//! NETWORK, the two save prompts and "Save Complete!", the Network
//! menu's DS Wireless Play, Wave Battle, As Host / As Client, the
//! client's pick of the host out of its list, the host's "Initiate a
//! connection?", the mode both pick, and the host's turn count. The
//! mapping, with every site's surroundings, is `docs/route_rj_us.md` in
//! the sango project this crate came out of.
//!
//! Three kinds of answer:
//!
//! - **Redirects** at a screen's input check into the branch the press
//!   or touch would have taken, with the cursor written first where the
//!   branch reads one. Every one of them sits inside an overlay that
//!   shares its addresses with others (the title, the field and the
//!   battle all load at 0x0212c6a0; the field's subscreen and the comm
//!   module both load at 0x02166020), so each checks the four code
//!   bytes at its own site before acting.
//! - **One confirm**: A, written into the game's own newly-pressed pad
//!   word right after the main loop refreshes it, but only while the
//!   message printer is waiting for a confirm or holding a choice open.
//!   That answers both save prompts (and the game saves for itself),
//!   "Save Complete!", the Network welcome box, the host's "Initiate a
//!   connection?" and the host's turn count, each of which opens with
//!   its cursor on the answer wanted (Yes, 15 turns).
//! - **Speed-ups** that change how long the boot takes, never what it
//!   does: the logo's and title's dwells, whole message boxes per
//!   frame, instant fades, and the ARM7's flash wait capped at a tick.
//!
//! The pair is symmetric, so the seats are assigned rather than
//! negotiated: **console 0 takes As Host and console 1 As Client**. Both
//! peers walk both consoles, so both agree without asking.

mod engine;
mod objects;
pub mod priming;
mod rules;
mod settings;
#[cfg(test)]
mod tests;

pub use engine::{
    Pvp, JP_BA, JP_RJ, MIN_RECOMMENDED_FRAME_DELAY, PEER_INPUT_DELAY, US_BA, US_RJ, US_RJ_DATASHARING, US_RJ_DIRECT,
};
pub use settings::{direct_input, long_slices, settings_of, set_direct_input, set_link_guard, set_long_slices};
