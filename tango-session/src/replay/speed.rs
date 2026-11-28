//! Replay speed: the transport's preset plus the custom-screen override,
//! carried to the drive loop and audio stream on the shared [`Pacing`]
//! dial. A live match being watched adds a small trim of its own that
//! holds playback a set distance behind the live edge.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

/// The live trim's bounds: never slower than the match (a viewer ahead
/// of where it should be just has less to spare, and running dry only
/// waits for the next moves); up to a quarter faster when well behind
/// (after a hitch), so that is made up in seconds.
const LIVE_TRIM_MIN: f32 = 1.0;
const LIVE_TRIM_MAX: f32 = 1.25;
/// Trim per tick of distance from the target (a second over: +24%).
const LIVE_TRIM_GAIN: f32 = 0.004;
/// How much of the way to the wanted trim each tick moves, so the rate
/// glides rather than jumps.
const LIVE_TRIM_EASE: f32 = 0.02;
/// The distance behind the edge is judged by its average over this many
/// ticks (a second): moves arrive in batches (six ticks ten times a
/// second, and less evenly over a real network), so the distance itself
/// is a sawtooth, and following it swung the speed a few percent several
/// times a second for nothing.
const LIVE_AVERAGE_TICKS: usize = 60;
/// More than this many ticks past the target (on average, a second) is
/// a hitch to make up, faster, until back at the target. Short of it,
/// the speed is exactly the match's own.
const LIVE_HITCH: f32 = 60.0;

use crate::local::Pacing;

/// Replay speed has two layers: the base preset selected in the transport,
/// and the effective rate the [`Pacing`] dial carries to the drive loop and
/// audio stream. With the custom-screen option on, an open custom screen
/// raises that effective rate to at least 2× without replacing the user's
/// preset.
pub(super) struct SpeedControl {
    pacing: Pacing,
    /// Source settings are kept together so every effective-rate update is
    /// derived from one coherent state.
    state: Mutex<SpeedState>,
    /// How many ticks behind a live match's edge playback holds itself;
    /// 0 when it doesn't (a replay, or a viewer looking around).
    live_target: AtomicU32,
    /// Per player (P1, P2): the tick their Custom Screen opened at, while
    /// it's open (`u32::MAX` while it isn't).
    custom_from: [AtomicU32; 2],
}

struct SpeedState {
    factor: f32,
    custom_screen_speedup: bool,
    custom_screen_active: bool,
    /// The live trim on top of the rest (1 when off).
    live_trim: f32,
    /// Making up a hitch ([`LIVE_HITCH`]) until back at the target.
    catching_up: bool,
    /// The last [`LIVE_AVERAGE_TICKS`] distances behind the edge.
    behind: std::collections::VecDeque<u32>,
    /// The trim as eased tick by tick; `live_trim` is what was last
    /// published of it (a change under 0.05% isn't), so small steps add
    /// up instead of each being too small to ever land.
    live_trim_eased: f32,
}

impl SpeedControl {
    pub(super) fn new(pacing: Pacing) -> Self {
        Self {
            pacing,
            state: Mutex::new(SpeedState {
                factor: 1.0,
                custom_screen_speedup: false,
                custom_screen_active: false,
                live_trim: 1.0,
                behind: Default::default(),
                catching_up: false,
                live_trim_eased: 1.0,
            }),
            live_target: AtomicU32::new(0),
            custom_from: [AtomicU32::new(u32::MAX), AtomicU32::new(u32::MAX)],
        }
    }

    /// Whose Custom Screen is open at `cursor`: keeps when each opened,
    /// and engages the custom-screen speedup while either is.
    pub(super) fn set_custom_screens(&self, open: [bool; 2], cursor: u32) {
        for (from, open) in self.custom_from.iter().zip(open) {
            if !open {
                from.store(u32::MAX, Ordering::Relaxed);
            } else if from.load(Ordering::Relaxed) == u32::MAX {
                from.store(cursor, Ordering::Relaxed);
            }
        }
        self.set_custom_screen_active(open.iter().any(|&o| o));
    }

    /// The tick `player`'s open Custom Screen opened at, if it's open.
    pub(super) fn custom_from(&self, player: usize) -> Option<u32> {
        let from = self.custom_from[player.min(1)].load(Ordering::Relaxed);
        (from != u32::MAX).then_some(from)
    }

    /// Hold playback `ticks` behind a live match's edge (0: don't).
    pub(super) fn set_live_target(&self, ticks: u32) {
        if self.live_target.swap(ticks, Ordering::Relaxed) == ticks || ticks != 0 {
            return;
        }
        let mut state = self.state.lock().unwrap();
        state.live_trim = 1.0;
        state.live_trim_eased = 1.0;
        state.catching_up = false;
        state.behind.clear();
        self.refresh_locked(&state);
    }

    /// Once per tick while a live match plays: ease the trim toward what
    /// brings playback `behind` ticks from the edge to the target.
    pub(super) fn follow_live(&self, behind: u32) {
        let target = self.live_target.load(Ordering::Relaxed);
        if target == 0 {
            return;
        }
        let mut state = self.state.lock().unwrap();
        if state.behind.len() >= LIVE_AVERAGE_TICKS {
            state.behind.pop_front();
        }
        state.behind.push_back(behind);
        let average = state.behind.iter().map(|&b| b as f32).sum::<f32>() / state.behind.len() as f32;
        let off = average - target as f32;
        if off > LIVE_HITCH {
            state.catching_up = true;
        } else if off <= 0.0 {
            state.catching_up = false;
        }
        let off = if state.catching_up { off } else { 0.0 };
        let wanted = (1.0 + off * LIVE_TRIM_GAIN).clamp(LIVE_TRIM_MIN, LIVE_TRIM_MAX);
        let eased = state.live_trim_eased + (wanted - state.live_trim_eased) * LIVE_TRIM_EASE;
        // Settle exactly on native rather than creeping at it forever.
        let eased = if wanted == 1.0 && (eased - 1.0).abs() < 0.001 { 1.0 } else { eased };
        state.live_trim_eased = eased;
        let trim = eased;
        if trim == state.live_trim || ((trim - state.live_trim).abs() < 0.0005 && trim != 1.0) {
            return;
        }
        state.live_trim = trim;
        self.refresh_locked(&state);
    }

    /// The live trim now, for a diagnostics line.
    pub(super) fn live_trim(&self) -> f32 {
        self.state.lock().unwrap().live_trim
    }

    /// The dial the drive loop and audio stream follow.
    pub(super) fn pacing(&self) -> &Pacing {
        &self.pacing
    }

    pub(super) fn factor(&self) -> f32 {
        self.state.lock().unwrap().factor
    }

    pub(super) fn set_factor(&self, factor: f32) {
        let mut state = self.state.lock().unwrap();
        state.factor = factor;
        self.refresh_locked(&state);
    }

    pub(super) fn custom_screen_speedup(&self) -> bool {
        self.state.lock().unwrap().custom_screen_speedup
    }

    pub(super) fn set_custom_screen_speedup(&self, enabled: bool) {
        let mut state = self.state.lock().unwrap();
        state.custom_screen_speedup = enabled;
        self.refresh_locked(&state);
    }

    pub(super) fn set_custom_screen_active(&self, active: bool) {
        let mut state = self.state.lock().unwrap();
        if state.custom_screen_active == active {
            return;
        }
        state.custom_screen_active = active;
        self.refresh_locked(&state);
    }

    fn refresh_locked(&self, state: &SpeedState) {
        self.pacing.set_speed(
            effective_factor(state.factor, state.custom_screen_speedup, state.custom_screen_active) * state.live_trim,
        );
    }

    pub(super) fn fps_target(&self) -> f32 {
        self.pacing.fps_target()
    }
}

fn effective_factor(factor: f32, speedup_enabled: bool, custom_open: bool) -> f32 {
    if speedup_enabled && custom_open {
        factor.max(2.0)
    } else {
        factor
    }
}

#[cfg(test)]
mod tests {
    use super::{effective_factor, Pacing, SpeedControl};

    #[test]
    fn custom_screen_speedup_is_a_two_x_floor() {
        assert_eq!(effective_factor(1.0, true, true), 2.0);
        assert_eq!(effective_factor(0.5, true, true), 2.0);
        assert_eq!(effective_factor(4.0, true, true), 4.0);
        assert_eq!(effective_factor(1.0, false, true), 1.0);
        assert_eq!(effective_factor(1.0, true, false), 1.0);

        const NATIVE: f32 = 59.7275;
        let speed = SpeedControl::new(Pacing::at(NATIVE));
        speed.set_factor(0.5);
        speed.set_custom_screen_speedup(true);
        speed.set_custom_screen_active(true);
        assert_eq!(speed.factor(), 0.5);
        assert_eq!(speed.fps_target(), NATIVE * 2.0);
        speed.set_custom_screen_active(false);
        assert_eq!(speed.fps_target(), NATIVE * 0.5);
    }
}
