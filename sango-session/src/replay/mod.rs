//! Replay playback session: a recording re-simulated on the game's own
//! engine ([`sango_match::Replay`]) behind a mutex, paced by a drive
//! thread, with a second pass racing ahead of the playhead for the
//! match statistics and the keyframes that make seeking cheap.
//!
//! Seeks are asynchronous: requests land on a
//! [`SeekController`](sango_match::seek::SeekController) and a
//! dedicated worker chases the newest target a slice at a time, so the
//! UI never blocks on catch-up emulation. What the player keeps to
//! serve those chases — keyframes, a rewind ring — is the player's
//! business; this session only says where to go and how much time it
//! may take getting there.
//!
//! Split by topic; everything is reached through the re-exports below,
//! so outside paths stay `crate::replay::<item>`.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use sango_match::seek::SeekController;

use crate::local::Surfaces;

mod controls;
mod engine;
mod perspective;
mod scrub;
mod session;
mod speed;
mod timing;
mod workers;
pub use engine::{analyze, ConfigError, EngineReplay};
use perspective::*;
pub use scrub::*;
pub use session::*;
use speed::SpeedControl;
use workers::Playhead;
pub use workers::{DriveWorker, Driver, PrefetchWorker, SeekWorker, Workers};
