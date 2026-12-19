//! The windowed-sinc kernel both of a console's sound paths resample
//! with: the live player on its way to a device
//! (`sango-session`'s audio resampler), and a replay export on its way
//! to the encoder (`sango-replay-renderer`).
//!
//! It lives here, under both, so the two can't drift apart: an export
//! that resampled with a plain lerp dulled the highs the player kept,
//! and a video should sound like the match did.
//!
//! Only the kernel is shared. When to pull audio, how far to convert
//! and what history to keep differ between a paced device and an
//! unpaced export, so each side keeps its own staging around
//! [`Kernel::interpolate`].

/// Source frames on each side of the cursor the kernel reads: `RADIUS`
/// ahead of the frame the cursor stands on and `RADIUS - 1` behind it.
pub const RADIUS: usize = 4;

/// The kernel's width in taps.
pub const TAPS: usize = 2 * RADIUS;

/// Tabulated fractional positions per source frame. The kernel for a
/// cursor between two of them is lerped from both rows, which is what
/// lets the table stay this small.
const PHASES: usize = 256;

/// The normalized sinc, sin(πx)/(πx): the ideal interpolation kernel,
/// which is infinitely wide.
fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    let px = std::f64::consts::PI * x;
    px.sin() / px
}

/// The Blackman window, which tapers the ideal kernel's infinite tails
/// down to the `TAPS` frames actually summed, reaching zero at ±`RADIUS`.
fn blackman(x: f64) -> f64 {
    let t = std::f64::consts::PI * x / RADIUS as f64;
    0.42 + 0.5 * t.cos() + 0.08 * (2.0 * t).cos()
}

/// Windowed-sinc interpolation over a fractional cursor: each output
/// sample is a `TAPS`-wide kernel over the source rather than a lerp of
/// two frames, which keeps the passband flat and pushes imaging noise
/// down where linear interpolation rolled off highs and let images
/// through.
pub struct Kernel {
    /// Coefficients for every tabulated phase: `PHASES + 1` rows of
    /// `TAPS`, the extra row being phase 1.0 so the last real phase
    /// still has a next row to lerp toward. Built once so a fill — which
    /// may run in a sound callback — never touches trigonometry.
    table: Vec<f64>,
}

impl Default for Kernel {
    fn default() -> Self {
        Self::new()
    }
}

impl Kernel {
    pub fn new() -> Self {
        let mut table = Vec::with_capacity((PHASES + 1) * TAPS);
        for phase in 0..=PHASES {
            let frac = phase as f64 / PHASES as f64;
            let row_at = table.len();
            let mut sum = 0.0;
            for tap in 0..TAPS {
                let x = (tap as isize - (RADIUS as isize - 1)) as f64 - frac;
                let coeff = sinc(x) * blackman(x);
                sum += coeff;
                table.push(coeff);
            }
            // Truncating the ideal kernel's tails leaves each row summing
            // slightly off 1, by an amount that varies with the phase;
            // dividing it back out pins the gain at exactly 1 so a
            // sustained tone doesn't tremolo at the beat between the
            // rates.
            for coeff in &mut table[row_at..] {
                *coeff /= sum;
            }
        }
        Self { table }
    }

    /// Push one output frame — `channels` samples — read at `cursor`
    /// frames into the interleaved `source`.
    ///
    /// The caller keeps `cursor as usize + RADIUS` inside `source`; the
    /// frames behind the cursor are history it may have dropped. Taps
    /// run from `RADIUS - 1` frames behind the frame the cursor stands
    /// on to `RADIUS` ahead; until any history exists — at stream start
    /// and after a discard — the leading ones clamp onto the head,
    /// repeating the edge frame.
    pub fn interpolate(&self, source: &[i16], channels: usize, cursor: f64, out: &mut Vec<i16>) {
        let i = cursor as usize;
        // The kernel for this exact fraction sits between two tabulated
        // rows; lerp them tap by tap, once for every channel.
        let phase = (cursor - i as f64) * PHASES as f64;
        let row = phase as usize;
        let between = phase - row as f64;
        let mut taps = [0.0f64; TAPS];
        for (tap, coeff) in taps.iter_mut().enumerate() {
            let a = self.table[row * TAPS + tap];
            let b = self.table[(row + 1) * TAPS + tap];
            *coeff = a + (b - a) * between;
        }
        let first = i as isize - (RADIUS as isize - 1);
        for channel in 0..channels {
            let mut acc = 0.0;
            for (tap, coeff) in taps.iter().enumerate() {
                let frame = (first + tap as isize).max(0) as usize;
                acc += source[frame * channels + channel] as f64 * coeff;
            }
            // The saturating cast absorbs the kernel's ringing on hard
            // edges, which can carry a near-full-scale step past i16's
            // range.
            out.push(acc as i16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a source frame exactly, the kernel is that frame: every other
    /// tap sits on a zero of the sinc (to within float rounding, which
    /// the truncating cast can turn into one step).
    #[test]
    fn a_whole_cursor_reads_the_frame_it_stands_on() {
        let kernel = Kernel::new();
        let source: Vec<i16> = (0..16).flat_map(|f| [f * 100, -f * 100]).collect();
        let mut out = Vec::new();
        kernel.interpolate(&source, 2, 5.0, &mut out);
        assert!((out[0] - 500).abs() <= 1 && (out[1] + 500).abs() <= 1, "{out:?}");
    }

    /// Every row sums to one, so a constant passes through unchanged at
    /// any fraction.
    #[test]
    fn a_constant_is_kept_at_every_fraction() {
        let kernel = Kernel::new();
        let source = vec![1000i16; 32];
        for step in 0..100 {
            let mut out = Vec::new();
            kernel.interpolate(&source, 1, 8.0 + step as f64 / 100.0, &mut out);
            assert!((out[0] - 1000).abs() <= 1, "{} at fraction {step}/100", out[0]);
        }
    }
}
