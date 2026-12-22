//! Live PvP emulator session — peer-paired netplay sibling of
//! [`crate::singleplayer::SinglePlayerSession`].
//!
//! Both consoles run locally as one [`sango_match::Match`], with the pair
//! as the rollback unit. The host paces [`PvpBoot`] and [`PvpDriver`]; this
//! module exposes the controls and readouts it uses between ticks.
//!
//! - `setup` assembles the transport, shared state, driver, and recording.
//! - `driver` primes the pair, advances frames, and records confirmed inputs.
//! - `supervisor` pumps network input and handles reconnect and shutdown.
//! - `recording` owns replay storage adapters and metadata construction.
//! - `session` and `readouts` are the session the host holds, `state` what
//!   it shares with the drive loop, `frame_delay` the Frame Delay rules.
//!
//! Construction awaits the lobby's transport handoff. Emulation starts on
//! the driver's first tick, after the host can display the session's status.

mod arrival;
mod driver;
mod frame_delay;
mod netlog;
mod playback;
mod readouts;
mod recording;
mod session;
pub mod snapshots;
mod setup;
mod state;
mod supervisor;

pub use driver::{PvpBoot, PvpDriver};
pub use frame_delay::*;
pub use playback::{set_input_playback, InputPlayback};
pub use readouts::*;
pub use recording::{Recording, ReplayStore};
pub use sango_net::handoff::PreMatchData;
pub use session::*;
pub use state::*;

// The pure codec crate carries its own copy of the key mask so it
// doesn't drag in the emulator stack; this crate sees both, so a drift
// becomes a build failure here.
const _: () = assert!(
    sango_net_protocol::data::KEYS_MASK as u32 == sango_match::keys::MASK,
    "sango-net-protocol's KEYS_MASK drifted from sango-match's"
);

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::time::Instant;
