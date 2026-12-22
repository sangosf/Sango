//! Following a slightly slower or faster game without bending the pitch.
//!
//! The sound plays at the console's own pitch, untouched, and the time a
//! small speed change adds or takes is made up in rare joins: a few
//! milliseconds of the waveform are played again (the game runs slow) or
//! left out (fast), where the two sides line up best, under a crossfade.
//! At 2% slow that is about two joins a second and nothing else.
//!
//! The full stretcher ([`sango_match::stretch`]) rebuilds the sound from
//! pieces all the time and reads ~80 ms ahead, more than a match keeps
//! queued. A join back reads only what was already heard and the few
//! frames about to play, so this adds no latency.

use super::NUM_CHANNELS;

/// Length of a join's crossfade, and of the waveform compared to place
/// it, in seconds.
const FADE_SECS: f64 = 0.010;
/// The shortest and longest stretch one join repeats or skips, in
/// seconds: periods of 200 Hz down to 67 Hz, so a bass note has a place
/// to line up.
const MIN_JUMP_SECS: f64 = 0.005;
const MAX_JUMP_SECS: f64 = 0.015;
/// How alike (normalized correlation) the two sides must be for a join
/// that can still wait for a better moment.
const ALIKE: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump {
    /// Play a little again: the game runs slow.
    Back,
    /// Leave a little out: the game runs fast.
    Ahead,
}

pub struct Nudger {
    fade_len: usize,
    min_jump: usize,
    max_jump: usize,
    /// Device-rate stereo: what was heard last (up to `max_jump` frames
    /// of it), then what plays next.
    buf: Vec<[i16; NUM_CHANNELS]>,
    /// Where in `buf` the next frame to play is.
    pos: usize,
    mix: Vec<[i16; NUM_CHANNELS]>,
}

impl Nudger {
    pub fn new(rate: u32) -> Self {
        let frames = |secs: f64| ((rate as f64 * secs) as usize).max(8);
        Self {
            fade_len: frames(FADE_SECS),
            min_jump: frames(MIN_JUMP_SECS),
            max_jump: frames(MAX_JUMP_SECS),
            buf: Vec::new(),
            pos: 0,
            mix: Vec::new(),
        }
    }

    /// Forget everything: what comes next doesn't follow on from it.
    pub fn reset(&mut self) {
        self.buf.clear();
        self.pos = 0;
    }

    /// Frames waiting to play.
    pub fn pending(&self) -> usize {
        self.buf.len() - self.pos
    }

    /// Frames waiting to play, themselves.
    pub fn pending_frames(&self) -> &[[i16; NUM_CHANNELS]] {
        &self.buf[self.pos..]
    }

    /// Frames that have to be waiting for a join of this kind.
    pub fn reach(&self, jump: Jump) -> usize {
        match jump {
            Jump::Back => self.fade_len,
            Jump::Ahead => self.fade_len + self.max_jump,
        }
    }

    pub fn push(&mut self, frames: &[[i16; NUM_CHANNELS]]) {
        self.buf.extend_from_slice(frames);
    }

    /// Make a join at the next frame to play, if there is a good place
    /// for one (any place, when `force`d). Returns how many frames it
    /// repeats or skips.
    pub fn join(&mut self, jump: Jump, force: bool) -> Option<usize> {
        let fade = self.fade_len;
        if self.pending() < fade {
            return None;
        }
        let max = match jump {
            Jump::Back => self.max_jump.min(self.pos),
            Jump::Ahead => self.max_jump.min(self.pending() - fade),
        };
        if max < self.min_jump {
            return None;
        }
        // Every other frame of the channels' sum places it well enough.
        let mono = |f: usize| self.buf[f][0] as f32 + self.buf[f][1] as f32;
        let start = |by: usize| match jump {
            Jump::Back => self.pos - by,
            Jump::Ahead => self.pos + by,
        };
        let energy = |from: usize| (0..fade).step_by(2).map(|n| mono(from + n).powi(2)).sum::<f32>();
        let here = energy(self.pos);
        let score = |by: usize| {
            let from = start(by);
            let dot: f32 = (0..fade).step_by(2).map(|n| mono(self.pos + n) * mono(from + n)).sum();
            // Silence on both sides is a perfect match.
            (dot + 1.0) / ((here + 1.0) * (energy(from) + 1.0)).sqrt()
        };
        let (mut by, mut alike) = (self.min_jump, f32::MIN);
        let mut consider = |cand: usize| {
            let s = score(cand);
            if s > alike {
                (by, alike) = (cand, s);
            }
            by
        };
        // Every other place, then the ones either side of the best.
        let mut near = self.min_jump;
        for cand in (self.min_jump..=max).step_by(2) {
            near = consider(cand);
        }
        for cand in [near - 1, near + 1] {
            if (self.min_jump..=max).contains(&cand) {
                consider(cand);
            }
        }
        if alike < ALIKE && !force {
            return None;
        }
        let from = start(by);
        // Alike sides add up in step; unlike ones (noise) would dip in
        // the middle of the fade, so the sum is brought back to level.
        let alike = alike.clamp(0.0, 1.0);
        self.mix.clear();
        for n in 0..fade {
            let w = 0.5 - 0.5 * (std::f32::consts::PI * (n as f32 + 0.5) / fade as f32).cos();
            let v = 1.0 - w;
            let level = (v * v + w * w + 2.0 * alike * v * w).sqrt();
            let (a, b) = (self.buf[self.pos + n], self.buf[from + n]);
            self.mix.push(std::array::from_fn(|c| {
                ((a[c] as f32 * v + b[c] as f32 * w) / level)
                    .round()
                    .clamp(i16::MIN as f32, i16::MAX as f32) as i16
            }));
        }
        // What was heard, the crossfade, then on from the other side.
        match jump {
            Jump::Back => {
                // The frames the jump goes back over play again after
                // the crossfade: `from + fade` on, up to where the
                // crossfade's own frames end.
                let again = from + fade..self.pos + fade;
                let at = self.buf.len();
                self.buf.extend_from_within(again.clone());
                self.buf[self.pos + fade..].rotate_right(again.len());
                debug_assert_eq!(self.buf.len(), at + by);
            }
            Jump::Ahead => {
                self.buf.drain(self.pos + fade..from + fade);
            }
        }
        self.buf[self.pos..self.pos + fade].copy_from_slice(&self.mix);
        Some(by)
    }

    /// Play up to `out.len()` frames.
    pub fn read(&mut self, out: &mut [[i16; NUM_CHANNELS]]) -> usize {
        let n = out.len().min(self.pending());
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        let old = self.pos.saturating_sub(self.max_jump);
        if old > 0 {
            self.buf.drain(..old);
            self.pos -= old;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(freq: f64, at: usize, n: usize) -> Vec<[i16; NUM_CHANNELS]> {
        (at..at + n)
            .map(|i| [((i as f64 * freq * std::f64::consts::TAU / RATE as f64).sin() * 10_000.0) as i16; NUM_CHANNELS])
            .collect()
    }

    /// With no join asked for, what goes in comes out.
    #[test]
    fn it_passes_sound_through_untouched() {
        let mut s = Nudger::new(RATE);
        let input = tone(440.0, 0, 5_000);
        let mut out = Vec::new();
        for part in input.chunks(500) {
            s.push(part);
            let mut buf = vec![[0; NUM_CHANNELS]; 500];
            assert_eq!(s.read(&mut buf), 500);
            out.extend(buf);
        }
        assert_eq!(out, input);
    }

    /// Joins either way change the length by what they say, and leave
    /// no step wider than the tone's own.
    #[test]
    fn joins_are_smooth_and_as_long_as_they_say() {
        for jump in [Jump::Back, Jump::Ahead] {
            for freq in [90.0, 220.0, 440.0, 1234.5] {
                let mut s = Nudger::new(RATE);
                let (mut fed, mut moved) = (0, 0i64);
                let mut out = Vec::new();
                for i in 0..200 {
                    let want = s.reach(jump).max(512);
                    if s.pending() < want {
                        let n = want - s.pending();
                        s.push(&tone(freq, fed, n));
                        fed += n;
                    }
                    if i % 10 == 9 {
                        let by = s.join(jump, false).expect("a tone lines up with itself") as i64;
                        moved += if jump == Jump::Back { by } else { -by };
                    }
                    let mut buf = vec![[0; NUM_CHANNELS]; 512];
                    assert_eq!(s.read(&mut buf), 512);
                    out.extend(buf);
                }
                assert_eq!((out.len() + s.pending()) as i64, fed as i64 + moved);
                let own = (10_000.0 * freq * std::f64::consts::TAU / RATE as f64) as i32 + 2;
                let step = out.windows(2).map(|w| (w[1][0] as i32 - w[0][0] as i32).abs()).max().unwrap();
                assert!(step <= own * 5 / 4 + 20, "{jump:?} {freq} Hz: a {step} step, the tone's own is {own}");
            }
        }
    }

    /// Sound with no like place waits, unless it can't any longer.
    #[test]
    fn unlike_sound_waits_until_forced() {
        let mut s = Nudger::new(RATE);
        let mut x = 1u32;
        let noise: Vec<[i16; NUM_CHANNELS]> = (0..4_000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                [((x >> 16) as i16) / 4; NUM_CHANNELS]
            })
            .collect();
        s.push(&noise);
        let mut buf = vec![[0; NUM_CHANNELS]; 1_000];
        s.read(&mut buf);
        assert_eq!(s.join(Jump::Back, false), None);
        assert_eq!(s.join(Jump::Ahead, false), None);
        assert!(s.join(Jump::Back, true).is_some());
    }
}
