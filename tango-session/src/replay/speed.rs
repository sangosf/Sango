//! Replay speed: the transport's preset plus the custom-screen override,
//! carried to the drive loop and audio stream on the shared [`Pacing`]
//! dial. A live match being watched adds a catch-up of its own (Custom
//! Screens only) that holds playback a set distance behind the edge.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

/// How much faster a viewer behind its target plays to catch up, and
/// only while a Custom Screen is open: in battle it always plays at the
/// match's own speed (never slower either: a viewer ahead of where it
/// should be just has less to spare, and running dry only waits for the
/// next moves), so nothing speeds up in the middle of a turn.
const LIVE_CATCH_UP: f32 = 1.25;
/// The distance behind the edge is judged by its average over this many
/// ticks (a second): moves arrive in batches (six ticks ten times a
/// second, and less evenly over a real network), so the distance itself
/// is a sawtooth, and following it swung the speed a few percent several
/// times a second for nothing.
const LIVE_AVERAGE_TICKS: usize = 60;
/// More than this many ticks past the target (on average, a second) is
/// behind: a Custom Screen then plays faster until back at the target.
/// One batch of moves (six ticks), so the batches' own sawtooth isn't.
const LIVE_BEHIND: f32 = 6.0;
/// How long (ticks, 15 s) the Custom Gauge may stay full with no Custom
/// Screen opened before a viewer behind catches up in battle anyway: a
/// player holding the Custom Screen off would keep it behind for good.
const LIVE_FORCE_AFTER: u32 = 15 * 60;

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
    /// The live trim on top of the rest: 1, or [`LIVE_CATCH_UP`] while
    /// a Custom Screen makes up for being behind.
    live_trim: f32,
    /// Behind the target ([`LIVE_BEHIND`]) and not back at it yet.
    catching_up: bool,
    /// The tick the Custom Gauge filled at, while it's full and no Custom
    /// Screen is open.
    ready_from: Option<u32>,
    /// Catching up in battle: the gauge stayed full past
    /// [`LIVE_FORCE_AFTER`] (until back at the target, or a Custom Screen
    /// opens).
    forced: bool,
    /// The last [`LIVE_AVERAGE_TICKS`] distances behind the edge.
    behind: std::collections::VecDeque<u32>,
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
                ready_from: None,
                forced: false,
            }),
            live_target: AtomicU32::new(0),
            custom_from: [AtomicU32::new(u32::MAX), AtomicU32::new(u32::MAX)],
        }
    }

    /// Whose Custom Screen is open at `cursor`: keeps when each opened,
    /// and engages the custom-screen speedup while either is.
    pub(super) fn set_custom_screens(&self, open: [bool; 2], gauge_full: bool, cursor: u32) {
        {
            let mut state = self.state.lock().unwrap();
            if gauge_full && !open.iter().any(|&o| o) {
                let from = *state.ready_from.get_or_insert(cursor);
                if cursor.saturating_sub(from) >= LIVE_FORCE_AFTER && state.catching_up {
                    state.forced = true;
                }
            } else {
                state.ready_from = None;
                state.forced = false;
            }
        }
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

    /// How many ticks behind a live match's edge playback holds itself
    /// (24 until the host says, as it does).
    pub(super) fn live_target(&self) -> u32 {
        match self.live_target.load(Ordering::Relaxed) {
            0 => 24,
            n => n,
        }
    }

    /// A joining viewer caught up unseen: the distance so far is of the
    /// catch-up, not of playback (left in, a join during a Custom Screen
    /// read as behind and played on faster, heard).
    pub(super) fn forget_behind(&self) {
        let mut state = self.state.lock().unwrap();
        state.behind.clear();
        state.catching_up = false;
        state.forced = false;
        state.live_trim = 1.0;
        self.refresh_locked(&state);
    }

    /// Hold playback `ticks` behind a live match's edge (0: don't).
    pub(super) fn set_live_target(&self, ticks: u32) {
        if self.live_target.swap(ticks, Ordering::Relaxed) == ticks || ticks != 0 {
            return;
        }
        let mut state = self.state.lock().unwrap();
        state.live_trim = 1.0;
        state.catching_up = false;
        state.forced = false;
        state.behind.clear();
        self.refresh_locked(&state);
    }

    /// Once per tick while a live match plays, `behind` ticks from the
    /// edge: behind the target, play faster while a Custom Screen is open
    /// (until back at it); otherwise at the match's own speed.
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
        if off > LIVE_BEHIND {
            state.catching_up = true;
        } else if off <= 0.0 {
            state.catching_up = false;
            state.forced = false;
        }
        let trim = if state.catching_up && (state.custom_screen_active || state.forced) {
            LIVE_CATCH_UP
        } else {
            1.0
        };
        if trim != state.live_trim {
            state.live_trim = trim;
            self.refresh_locked(&state);
        }
    }

    /// Behind a live match's target: playing faster to catch up, or
    /// waiting for a Custom Screen to.
    pub(super) fn live_behind(&self) -> bool {
        self.live_target.load(Ordering::Relaxed) != 0 && self.state.lock().unwrap().catching_up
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
        // Back in battle: the match's own speed from its first tick.
        if !active && !state.forced {
            state.live_trim = 1.0;
        }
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
