//! The engine-neutral seam every Tango netplay match speaks.
//!
//! A match is two consoles linked together, simulated locally, with the
//! pair as the rollback unit — but *which* consoles, and what links
//! them, is the engine's business. The DS games run on melonDS over
//! emulated local wireless (`sango-backend-melonds`).
//!
//! Nothing here names an emulator, so a game pulls in exactly the engine
//! it needs and no other.
//!
//! - [`link`]: [`Link`] — the linked pair — and [`Side`], one console
//!   of any boot; plus [`Backend`], what a `Game` registration holds.
//! - [`audio`]: the ring a simulation pushes its consoles' sound into
//!   and a host's device callback plays out of.
//! - [`resample`]: the windowed-sinc kernel the live player and a
//!   replay export both convert a console's sound rate with.
//! - [`engine`]: [`Match`], the rollback loop over any [`Link`] and the
//!   unified session surface a host drives.
//! - [`solo`]: [`Solo`], the single-console ride over any [`Console`].
//! - [`replay`]: [`ReplaySet`], playback + the statistics pass over any
//!   [`Link`] — an engine contributes only the boot.
//! - [`seek`]: requesting a seek and the chase that walks a playback
//!   between its captures to get there.
//! - [`pair_check`]: [`pair_check::SplitCheck`], the pair's two consoles checked
//!   against each other, frame by frame.
//! - [`analysis`]: folding per-tick samples and telemetry events into
//!   match statistics, live or offline.
//! - [`screens`]: re-arranging a multi-screen composition for display
//!   or export.
//! - [`input`]: [`HostInput`], the joypad word plus stylus a host
//!   collects for its player.
//! - [`throttler`]: the clock-sync governor both engines pace with.
//! - [`keys`]: the joypad bit vocabulary.

pub mod analysis;
pub mod audio;
pub mod engine;
pub mod governor;

pub mod display_share;
/// Counters an engine's backend keeps for a host's diagnostics log, and
/// where those logs go.
pub mod diag {
    /// Snapshots a backend had to take again (a buffer too small, say),
    /// since the process started. Each is a whole extra snapshot on the
    /// tick that took it.
    pub static SNAPSHOT_REDOS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    /// State hashes the desync check took (speculative and re-simulated
    /// checkpoint steps included), and the µs they cost in all, since the
    /// process started.
    pub static STATE_HASHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    pub static STATE_HASH_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// Whether the diagnostics logs are on, and where they go: the
    /// directory in `SANGO_DIAG_DIR`, or `logs/` beside the executable
    /// when its [`flag_file`] is there. Off otherwise.
    pub fn log_dir() -> Option<std::path::PathBuf> {
        if let Some(dir) = std::env::var_os("SANGO_DIAG_DIR") {
            return Some(dir.into());
        }
        let flag = flag_file()?;
        flag.exists().then(|| flag.with_file_name("logs"))
    }

    /// `sango-log.on` beside the executable, there or not: the file that
    /// turns the diagnostics logs on ([`log_dir`]).
    pub fn flag_file() -> Option<std::path::PathBuf> {
        Some(std::env::current_exe().ok()?.parent()?.join("sango-log.on"))
    }
}
pub mod input;
pub mod link;
pub mod pair_check;
pub mod replay;
pub mod resample;
pub mod screens;
pub mod seek;
pub mod solo;
pub mod spectator;
pub mod startup;
pub mod statehash;
pub mod stretch;
pub mod telemetry;
pub mod throttler;

pub use audio::{AudioIn, AudioOut};
pub use display_share::DisplayShare;
pub use engine::{Advance, Arrivals, Match, TickInput, Work};
pub use input::HostInput;
pub use link::{
    Backend, DisplayRenderer, DisplayRendererKind, FrameTimes, Link, PeerRom, Screen, ScreenLayout, SessionMode, Side, Snapshot,
    StartConfig,
};
pub use replay::{BootedReplay, Capture, Captures, LiveFrames, Playback, Replay, ReplayBoot, ReplayConfig, ReplayInputs, ReplaySet, StatsPass};
pub use seek::SeekStep;
pub use solo::{Console, Solo, SoloConfig};

/// The clock-sync governor: feed it `skew()` + `speculation_balance()`
/// each frame and shave the returned fps off the tick rate. Shared by
/// every engine, so it lives here rather than in a backend.
pub use governor::PhaseGovernor;
pub use throttler::Throttler;

/// Why a match failed to start or advance.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Priming never reached a wireless battle within the tick bound — a
    /// wedged menu walk, or the wrong ROM/save for the primer.
    #[error("priming did not reach a wireless battle within {0} ticks")]
    PrimeTimeout(u32),

    /// The caller's cancel flag flipped mid-simulation.
    #[error("cancelled")]
    Cancelled,

    /// Whatever the engine underneath reported. Boxed because every
    /// engine has its own error type and this crate refuses to name
    /// any of them.
    #[error(transparent)]
    Backend(Box<dyn std::error::Error + Send + Sync>),

    /// A ride this game's engine doesn't offer — a netplay-only game
    /// asked for single-player, say. Not a failure: the host reports
    /// the option isn't available and carries on.
    #[error("{0}")]
    Unsupported(&'static str),
}

/// The input bits a match speaks, engine-neutral.
///
/// This is the GBA layout, which the DS extends with X and Y — so one
/// vocabulary covers both consoles and hosts need no emulator
/// dependency to name a button.
pub mod keys {
    pub const A: u32 = 1 << 0;
    pub const B: u32 = 1 << 1;
    pub const SELECT: u32 = 1 << 2;
    pub const START: u32 = 1 << 3;
    pub const RIGHT: u32 = 1 << 4;
    pub const LEFT: u32 = 1 << 5;
    pub const UP: u32 = 1 << 6;
    pub const DOWN: u32 = 1 << 7;
    pub const R: u32 = 1 << 8;
    pub const L: u32 = 1 << 9;
    /// DS only.
    pub const X: u32 = 1 << 10;
    /// DS only.
    pub const Y: u32 = 1 << 11;

    /// DS only, and the one bit here that is not a button: white noise
    /// held on the console's microphone.
    ///
    /// It rides the pad word because everything that has to carry it
    /// already carries that word and nothing else — the netplay wire,
    /// the rollback engine's input queues and its prediction, the replay
    /// stream. A mic channel of its own would be the same bit spelled
    /// four more times, and every one of those places would have to be
    /// taught that a console can be blown into.
    pub const MIC: u32 = 1 << 12;

    /// Every named bit — the widest input this vocabulary can express,
    /// which is also what the netplay wire's input element carries.
    pub const MASK: u32 = 0x1fff;
}
