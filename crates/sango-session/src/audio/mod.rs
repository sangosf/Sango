//! Audio: what a host's output stream pulls from.
//!
//! [`Source`] is the seam — a host's output device pulls frames from
//! one — and [`Stream`] is the only implementation a session needs: it
//! takes the consuming end of the ring the simulation pushes into
//! ([`AudioOut`](sango_match::AudioOut)), owns the resampler over it,
//! and runs the dynamic rate control that decides how fast to play (see
//! [`stream`] for why that's the whole design).
//!
//! All of it lives above the engine seam, because none of it is an
//! emulator's business: a backend answers for one console's rate and
//! its sample queue ([`Side`](sango_match::Side)) and nothing else, and
//! the ring is what carries that across to the thread a device callback
//! runs on — without the callback ever reaching for a console, so a
//! loaded drive loop cannot starve the sound by holding them.

pub mod edges;
mod nudge;
pub mod record;
mod resampler;
pub mod stream;

pub use edges::Edges;
pub use resampler::Resampler;
pub use stream::Stream;

pub const NUM_CHANNELS: usize = sango_match::audio::CHANNELS;

/// Keep the music's pitch when playback runs at another speed (time
/// stretching) instead of letting it rise and fall with the speed. The
/// host's setting, read every fill.
pub static KEEP_PITCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Hold half the usual sound queue in single player and training (see
/// [`Stream::low_latency`]): the sound comes ~25 ms sooner, at the cost
/// of a gap whenever a tick runs that much late. The host's setting,
/// read every fill.
pub static LOW_LATENCY_SOLO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const SAMPLES: usize = 512;

/// What the audio stream had to do to its sound, counted since the last
/// read: a live viewer's drive loop logs them now and then, to find
/// where a crackle came from.
pub mod glitches {
    use std::sync::atomic::{AtomicU32, Ordering};
    /// Fills that came up short (frames of silence spliced in), and how
    /// many frames were missing in all.
    pub static SHORT_FILLS: AtomicU32 = AtomicU32::new(0);
    pub static MISSING_FRAMES: AtomicU32 = AtomicU32::new(0);
    /// Fills served as silence while the queue refills after a drain.
    pub static SILENT_FILLS: AtomicU32 = AtomicU32::new(0);
    /// Drains (the queue ran dry, or starved fills in a row).
    pub static REPRIMES: AtomicU32 = AtomicU32::new(0);
    /// Backlogs shed in one skip.
    pub static SKIPS: AtomicU32 = AtomicU32::new(0);
    /// The pitch-keeping stretcher switched on or off (each drops a few
    /// ms).
    pub static STRETCH_SWITCHES: AtomicU32 = AtomicU32::new(0);

    /// Every time the stream cut out a stretch of sound mid-flow (a
    /// backlog skipped, the stretcher switched): never zeroed, so
    /// [`Edges`](super::Edges) can tell a new one happened and
    /// crossfade over the cut.
    pub static SPLICES: AtomicU32 = AtomicU32::new(0);

    pub(crate) fn count(c: &AtomicU32, n: u32) {
        c.fetch_add(n, Ordering::Relaxed);
    }

    /// Read and zero them all, in the order above.
    pub fn take() -> [u32; 6] {
        [&SHORT_FILLS, &MISSING_FRAMES, &SILENT_FILLS, &REPRIMES, &SKIPS, &STRETCH_SWITCHES].map(|c| c.swap(0, Ordering::Relaxed))
    }
}

/// How much audio the ring between the simulation and the device can
/// hold, in frames.
///
/// Far more than anything ever plays out of it: the stream holds ~50 ms
/// and sheds whatever gets past three times that, so at a GBA's
/// 32768 Hz this is two seconds of headroom over a queue that never
/// legitimately reaches a twentieth of it. The headroom is where a burst
/// lands — a replay seek chase, a device stall's catch-up — so the
/// stream gets to shed it deliberately from the oldest end rather than
/// the ring dropping the newest on the producer's behalf. 256 KB per
/// session, which is nothing beside a console's savestates.
pub const RING_FRAMES: usize = 65536;

/// A session's audio ring, as the two ends that share it: the producing
/// end for whatever boots the pair, the consuming end for the [`Stream`]
/// the host plays.
///
/// Made before the pair exists, which is what lets a host bind its
/// output stream at session construction while the boot — a priming
/// walk, seconds on a DS-class game — is still running. An unfed ring
/// reads empty, so the stream simply primes until the pair comes up.
pub fn ring() -> (sango_match::AudioIn, sango_match::AudioOut) {
    sango_match::audio::channel(RING_FRAMES)
}

/// Whatever a host's output device pulls its frames from. A session
/// hands over a [`Stream`]; a host may put its own between (the
/// desktop's late-binding mux, so the device outlives any one session).
pub trait Source {
    fn fill(&mut self, buf: &mut [[i16; NUM_CHANNELS]]) -> usize;

    /// The console's sound chip as it stood where the sound delivered so
    /// far ends, to play on by itself in a gap
    /// ([`sango_match::audio::Sustain`]), if there is one.
    fn take_sustain(&mut self) -> Option<Box<dyn sango_match::audio::Sustain>> {
        None
    }

    /// Paused on purpose (a replay's pause): nothing comes, and nothing
    /// may fill in for it either; the sound stops and, unpaused, goes on
    /// from where it stopped.
    fn held(&self) -> bool {
        false
    }
}
