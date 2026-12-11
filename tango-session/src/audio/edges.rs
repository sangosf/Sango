//! Soft edges for the gaps in a session's sound.
//!
//! A PC that can't make a tick (a deep rollback, mostly) in a frame's
//! time runs the sound queue dry, and the device then gets silence
//! where the sound should be ([`Stream`](super::Stream) concedes a
//! clean gap and re-primes). Cut straight from the waveform to zero and
//! back, both edges of that gap are a step, heard as a pop. The
//! rollback seam has its own fade ([`tango_match::audio`]); this one is
//! for the sound that was never made in time: the last sound heard
//! fades out over [`FADE_SECS`] and the sound after the gap fades in
//! over the same, so a late PC is heard as a short dip, not a pop.
//!
//! Only what plays changes: nothing here reaches the simulation.

use super::NUM_CHANNELS;

/// How long each edge of a gap takes to fade, in seconds: long enough
/// that the step is gone, short enough to keep the gap short.
pub const FADE_SECS: f64 = 0.004;

pub struct Edges {
    /// Frames an edge lasts at the output rate.
    len: usize,
    /// What the fade-out starts from: the last frame played before the
    /// gap.
    from: [f32; NUM_CHANNELS],
    /// Frames of the fade-out still to play.
    out_left: usize,
    /// Frames of the fade-in played since the sound came back (`len`
    /// once it is fully in).
    in_done: usize,
    /// The last frame played, real or faded.
    last: [f32; NUM_CHANNELS],
}

impl Edges {
    pub fn new(out_rate: u32) -> Self {
        let len = ((out_rate as f64 * FADE_SECS).round() as usize).max(1);
        Self {
            len,
            from: [0.0; NUM_CHANNELS],
            out_left: 0,
            // A session's first sound fades in too.
            in_done: 0,
            last: [0.0; NUM_CHANNELS],
        }
    }

    /// `buf[..delivered]` is the sound a source gave, the rest a gap.
    /// Writes the whole buffer and returns its length.
    pub fn apply(&mut self, buf: &mut [[i16; NUM_CHANNELS]], delivered: usize) -> usize {
        let delivered = delivered.min(buf.len());
        // The common case: fully in, no fade-out running, nothing
        // missing.
        if delivered == buf.len() && self.in_done >= self.len && self.out_left == 0 {
            if let Some(f) = buf.last() {
                self.last = f.map(|s| s as f32);
            }
            return buf.len();
        }
        let len = self.len as f32;
        for (k, frame) in buf.iter_mut().enumerate() {
            let real = k < delivered;
            if !real && self.in_done > 0 {
                // The sound just ran out: fade from what was heard last.
                self.from = self.last;
                self.out_left = self.len;
                self.in_done = 0;
            }
            let gin = if real {
                if self.in_done < self.len {
                    self.in_done += 1;
                }
                self.in_done as f32 / len
            } else {
                0.0
            };
            let gout = self.out_left as f32 / len;
            self.out_left = self.out_left.saturating_sub(1);
            for c in 0..NUM_CHANNELS {
                let s = if real { frame[c] as f32 } else { 0.0 };
                let v = s * gin + self.from[c] * gout;
                self.last[c] = v;
                frame[c] = v.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            }
        }
        buf.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// The largest jump between neighbouring frames of channel 0.
    fn widest_step(frames: &[[i16; NUM_CHANNELS]]) -> i32 {
        frames.windows(2).map(|w| (w[1][0] as i32 - w[0][0] as i32).abs()).max().unwrap_or(0)
    }

    fn loud(n: usize) -> Vec<[i16; NUM_CHANNELS]> {
        vec![[20_000, -20_000]; n]
    }

    #[test]
    fn full_fills_pass_through_once_faded_in() {
        let mut e = Edges::new(RATE);
        let mut warm = loud(512);
        e.apply(&mut warm, 512);
        let mut buf = loud(512);
        assert_eq!(e.apply(&mut buf, 512), 512);
        assert_eq!(buf, loud(512));
    }

    #[test]
    fn a_gap_has_no_step_at_either_edge() {
        let mut e = Edges::new(RATE);
        let mut out = Vec::new();
        let mut warm = loud(512);
        e.apply(&mut warm, 512);
        out.extend_from_slice(&warm);
        // Short by 300 frames, then a fill with nothing, then sound again.
        for delivered in [212, 0, 512, 512] {
            let mut buf = loud(512);
            assert_eq!(e.apply(&mut buf, delivered), 512);
            out.extend_from_slice(&buf);
        }
        let len = (RATE as f64 * FADE_SECS).round() as i32;
        // A linear 4 ms edge moves 20000 / 192 per frame, not 20000 at once.
        assert!(widest_step(&out) <= 20_000 / len + 1, "step {}", widest_step(&out));
        // And it is a gap: silence in the middle, full sound at the end.
        assert_eq!(out[512 + 512 + 256], [0, 0]);
        assert_eq!(*out.last().unwrap(), [20_000, -20_000]);
    }

    #[test]
    fn a_gap_of_one_frame_does_not_pop() {
        let mut e = Edges::new(RATE);
        let mut out = Vec::new();
        let mut warm = loud(512);
        e.apply(&mut warm, 512);
        out.extend_from_slice(&warm);
        let mut buf = loud(512);
        e.apply(&mut buf, 511);
        out.extend_from_slice(&buf);
        let mut buf = loud(512);
        e.apply(&mut buf, 512);
        out.extend_from_slice(&buf);
        let len = (RATE as f64 * FADE_SECS).round() as i32;
        assert!(widest_step(&out) <= 2 * (20_000 / len + 1), "step {}", widest_step(&out));
    }
}
