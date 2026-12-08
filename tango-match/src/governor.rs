//! Phase governor: keeps the two peers' pacers ticking at the same wall
//! clock moment. Feeds on the clock sync's tick phase (µs this side runs a
//! tick later than the peer) and returns a factor for the pacer's period.
//!
//! Each side corrects half the phase (the peer corrects the other half), so
//! the P term is `phase / 2 / 1.5 s`. The I term removes the steady error a
//! clock rate difference between the two PCs leaves; it integrates only
//! while the P term is small (anti-windup) and is bounded to ±500 ppm. The
//! sum is clamped to ±0.25% of the period.
//!
//! The trim is for the pacer alone, never the fps target: the audio
//! stream's pitch follows the fps target, and its queue servo absorbs a
//! production rate this close to nominal. The Throttler stays the backstop
//! for leads a whole tick or more.

/// Largest period trim either way.
pub const MAX_TRIM: f64 = 0.0025;
/// P term time constant, seconds.
const TAU_S: f64 = 1.5;
/// I term integration time, seconds.
const TI_S: f64 = 10.0;
/// I term bound.
const MAX_INTEGRAL: f64 = 500e-6;

pub struct PhaseGovernor {
    /// Ticks per second the governor is stepped at.
    fps: f64,
    integral: f64,
}

impl PhaseGovernor {
    pub fn new(fps: f32) -> Self {
        Self {
            fps: if fps > 0.0 { fps as f64 } else { 60.0 },
            integral: 0.0,
        }
    }

    /// One tick: the period factor for the pacer (below 1 runs faster).
    /// 1.0 when there is no phase; the caller passes `None` at the gate,
    /// while paused or stalled, and after either side's EndOfMatch.
    pub fn step(&mut self, phase_us: Option<f32>) -> f64 {
        let Some(phase) = phase_us.filter(|p| p.is_finite()) else {
            return 1.0;
        };
        let p = phase as f64 / 2.0 / (TAU_S * 1e6);
        if p.abs() < MAX_TRIM / 4.0 {
            self.integral = (self.integral + p / self.fps / TI_S).clamp(-MAX_INTEGRAL, MAX_INTEGRAL);
        }
        1.0 - (p + self.integral).clamp(-MAX_TRIM, MAX_TRIM)
    }

    /// The I term, for logs.
    pub fn integral(&self) -> f64 {
        self.integral
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: f32 = 60.0;

    #[test]
    fn no_phase_is_no_trim() {
        let mut g = PhaseGovernor::new(FPS);
        assert_eq!(g.step(None), 1.0);
        assert_eq!(g.step(Some(f32::NAN)), 1.0);
        assert_eq!(g.integral(), 0.0);
    }

    #[test]
    fn running_late_shortens_the_period() {
        // 300 µs late: P = 300 / 2 / 1.5 s = 100 ppm, plus the first I step.
        let mut g = PhaseGovernor::new(FPS);
        let scale = g.step(Some(300.0));
        let p = 100e-6;
        let i = p / 60.0 / 10.0;
        assert!((scale - (1.0 - p - i)).abs() < 1e-12, "{scale}");
        // And early lengthens it, symmetrically.
        let mut g = PhaseGovernor::new(FPS);
        assert!((g.step(Some(-300.0)) - (1.0 + p + i)).abs() < 1e-12);
    }

    #[test]
    fn trim_is_clamped() {
        let mut g = PhaseGovernor::new(FPS);
        assert_eq!(g.step(Some(1e9)), 1.0 - MAX_TRIM);
        assert_eq!(g.step(Some(-1e9)), 1.0 + MAX_TRIM);
    }

    #[test]
    fn integral_builds_on_a_steady_phase() {
        // A steady 30 µs (10 ppm P) for 10 s brings the I term up to P.
        let mut g = PhaseGovernor::new(FPS);
        for _ in 0..600 {
            g.step(Some(30.0));
        }
        assert!((g.integral() - 10e-6).abs() < 1e-9, "{}", g.integral());
    }

    #[test]
    fn integral_holds_while_the_phase_is_large() {
        // Anti-windup: a P term at or above MAX_TRIM / 4 leaves I alone.
        let mut g = PhaseGovernor::new(FPS);
        let big = (MAX_TRIM / 4.0 * 2.0 * TAU_S * 1e6) as f32;
        for _ in 0..10_000 {
            g.step(Some(big));
        }
        assert_eq!(g.integral(), 0.0);
        // A phase that is gone (None) does not move it either.
        g.step(Some(30.0));
        let i = g.integral();
        g.step(None);
        assert_eq!(g.integral(), i);
    }

    #[test]
    fn integral_is_bounded() {
        let mut g = PhaseGovernor::new(FPS);
        let just_under = (MAX_TRIM / 4.0 * 2.0 * TAU_S * 1e6) as f32 * 0.99;
        for _ in 0..1_000_000 {
            g.step(Some(just_under));
        }
        assert_eq!(g.integral(), MAX_INTEGRAL);
    }

    /// A closed loop: two peers whose clocks differ by 100 ppm settle to
    /// a mean phase within a microsecond, and the I term carries the rate
    /// difference.
    #[test]
    fn closed_loop_cancels_a_clock_rate_difference() {
        let period_us = 1e6 / FPS as f64;
        let mut a = PhaseGovernor::new(FPS);
        let mut b = PhaseGovernor::new(FPS);
        // B's clock runs 100 ppm fast: its nominal period is 100 ppm short
        // in true time. Start B 2 ms late.
        let (mut ta, mut tb) = (0.0f64, 2_000.0f64);
        let mut sum = 0.0;
        let n = 60 * 120;
        for k in 0..n {
            let phase_a = (ta - tb) as f32;
            let sa = a.step(Some(phase_a));
            let sb = b.step(Some(-phase_a));
            ta += period_us * sa;
            tb += period_us * (1.0 - 100e-6) * sb;
            if k >= n - 600 {
                sum += ta - tb;
            }
        }
        let mean = sum / 600.0;
        assert!(mean.abs() < 1.0, "mean phase {mean} µs");
        // Half the difference each: A (slow clock) shortens, B lengthens.
        assert!((a.integral() - 50e-6).abs() < 10e-6, "a {}", a.integral());
        assert!((b.integral() + 50e-6).abs() < 10e-6, "b {}", b.integral());
    }
}
