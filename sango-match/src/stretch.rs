//! Changing the music's speed without changing its pitch: a waveform
//! similarity overlap-add (WSOLA) time stretcher, for playback that runs
//! faster or slower than the console's own pace (replay speeds,
//! fast-forward, a sim that can't keep up).
//!
//! The input is audio already at the device rate and the music's own
//! pitch. Output comes in hops; each hop crossfades the natural
//! continuation of the piece played last into a new piece taken from
//! where the input *should* be by now (`speed` times further along than
//! the output), nudged within a small window to wherever its waveform
//! lines up best with that continuation. Lining the pieces up is what
//! keeps the joins from clicking or sounding crunchy; the long
//! crossfades (a whole hop) smooth what alignment can't.
//!
//! Tango had a stretcher before whose joins made fast-forward audio
//! crunchy; it took short pieces with no alignment search. This one
//! searches ±10 ms with 20 ms crossfades, the usual choice for music.

/// Hop and crossfade length, in seconds: long enough that a crossfade
/// smears no transient into a click, short enough that pieces don't
/// audibly repeat at 0.5x.
const HOP_SECS: f64 = 0.020;
/// How far either side of its nominal place a piece may move to line
/// up, in seconds: about one period of a 100 Hz bass note.
const SEARCH_SECS: f64 = 0.010;

const CHANNELS: usize = 2;

pub struct Stretcher {
    hop: usize,
    search: usize,
    /// Fade-in weights for one hop (the fade-out is `1 - w`).
    fade: Vec<f32>,
    /// Input, interleaved stereo; `base` is the absolute frame index of
    /// its first frame.
    input: Vec<f32>,
    base: u64,
    /// Absolute start of the piece playing now; its continuation (what
    /// the next hop fades out of) starts one hop after it.
    piece: u64,
    /// Where the input should be read from next, absolute, fractional.
    nominal: f64,
    started: bool,
    /// Finished hops, interleaved stereo, waiting for the device.
    output: Vec<i16>,
}

impl Stretcher {
    pub fn new(rate: u32) -> Self {
        let hop = ((rate as f64 * HOP_SECS) as usize).max(64);
        let search = ((rate as f64 * SEARCH_SECS) as usize).max(16);
        let fade = (0..hop)
            .map(|n| 0.5 - 0.5 * (std::f32::consts::PI * (n as f32 + 0.5) / hop as f32).cos())
            .collect();
        Self {
            hop,
            search,
            fade,
            input: Vec::new(),
            base: 0,
            piece: 0,
            nominal: 0.0,
            started: false,
            output: Vec::new(),
        }
    }

    /// Forget everything: the next input starts a fresh piece. For a
    /// discontinuity anyway (a skip, a re-prime, a mode change).
    pub fn reset(&mut self) {
        self.input.clear();
        self.base = 0;
        self.piece = 0;
        self.nominal = 0.0;
        self.started = false;
        self.output.clear();
    }

    fn frames(&self) -> u64 {
        (self.input.len() / CHANNELS) as u64
    }

    /// Input frames still needed before [`hop`](Self::hop) can make the
    /// next hop at `speed`.
    pub fn needed(&self, speed: f64) -> usize {
        let hop = self.hop as u64;
        let end = if !self.started {
            hop * 2
        } else {
            let next = (self.nominal + hop as f64 * speed).ceil() as u64;
            (self.piece + 2 * hop).max(next + self.search as u64 + hop)
        };
        end.saturating_sub(self.base + self.frames()) as usize
    }

    /// Take `frames` (interleaved stereo) as more input.
    pub fn push(&mut self, frames: &[i16]) {
        self.input.extend(frames.iter().map(|&s| s as f32));
    }

    fn at(&self, frame: u64, channel: usize) -> f32 {
        self.input[(frame - self.base) as usize * CHANNELS + channel]
    }

    /// Make one more hop of output at `speed` (input frames per output
    /// frame). `false` if the input for it isn't there yet.
    pub fn hop(&mut self, speed: f64) -> bool {
        if self.needed(speed) > 0 {
            return false;
        }
        let hop = self.hop as u64;
        if !self.started {
            // The first piece plays as it is.
            self.started = true;
            self.piece = self.base;
            self.nominal = self.base as f64;
            for f in 0..hop {
                for c in 0..CHANNELS {
                    self.output.push(self.at(self.piece + f, c) as i16);
                }
            }
            return true;
        }
        self.nominal += hop as f64 * speed;
        let continuation = self.piece + hop;
        // The candidate that lines up best with the continuation, by
        // normalized cross-correlation of the channels' sum (every other
        // sample: plenty for alignment, half the work).
        let lo = (self.nominal as u64).saturating_sub(self.search as u64).max(self.base);
        let hi = self.nominal as u64 + self.search as u64;
        let mono = |s: &Self, f: u64| s.at(f, 0) + s.at(f, 1);
        let mut best = (self.nominal as u64).max(lo);
        let mut best_score = f32::MIN;
        let mut cand = lo;
        while cand <= hi {
            let (mut dot, mut energy) = (0.0f32, 1e-3f32);
            let mut n = 0;
            while n < hop {
                let a = mono(self, continuation + n);
                let b = mono(self, cand + n);
                dot += a * b;
                energy += b * b;
                n += 2;
            }
            let score = dot / energy.sqrt();
            if score > best_score {
                best_score = score;
                best = cand;
            }
            cand += 2;
        }
        for (f, &w) in self.fade.iter().enumerate() {
            let f = f as u64;
            for c in 0..CHANNELS {
                let out = self.at(continuation + f, c) * (1.0 - w) + self.at(best + f, c) * w;
                self.output.push(out.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16);
            }
        }
        self.piece = best;
        // Drop input nothing will read again.
        let keep_from = self.piece.min((self.nominal as u64).saturating_sub(self.search as u64));
        if keep_from > self.base {
            let drop = (keep_from - self.base) as usize;
            self.input.drain(..drop * CHANNELS);
            self.base = keep_from;
        }
        true
    }

    /// Output frames ready.
    pub fn available(&self) -> usize {
        self.output.len() / CHANNELS
    }

    /// Move up to `frames` of output into `out` (interleaved stereo).
    pub fn read(&mut self, out: &mut [i16], frames: usize) -> usize {
        let frames = frames.min(self.available()).min(out.len() / CHANNELS);
        out[..frames * CHANNELS].copy_from_slice(&self.output[..frames * CHANNELS]);
        self.output.drain(..frames * CHANNELS);
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48000;

    fn sine(freq: f64, frames: usize) -> Vec<i16> {
        (0..frames)
            .flat_map(|i| {
                let v = ((i as f64 * freq * std::f64::consts::TAU / RATE as f64).sin() * 10000.0) as i16;
                [v, v]
            })
            .collect()
    }

    fn run(speed: f64, input_frames: usize) -> (usize, Vec<i16>) {
        let mut s = Stretcher::new(RATE);
        let input = sine(440.0, input_frames);
        let mut fed = 0;
        let mut out = Vec::new();
        loop {
            let need = s.needed(speed);
            if need > 0 {
                if fed + need > input_frames {
                    break;
                }
                s.push(&input[fed * 2..(fed + need) * 2]);
                fed += need;
            }
            assert!(s.hop(speed));
            let mut buf = vec![0i16; s.available() * 2];
            let n = s.available();
            s.read(&mut buf, n);
            out.extend(buf);
        }
        (fed, out)
    }

    /// Output length tracks input / speed.
    #[test]
    fn the_output_is_the_input_over_the_speed() {
        for speed in [0.5, 1.0, 2.0, 4.0] {
            let (fed, out) = run(speed, RATE as usize * 4);
            let want = fed as f64 / speed;
            let got = (out.len() / 2) as f64;
            assert!((got - want).abs() / want < 0.05, "speed {speed}: {got} frames for {want}");
        }
    }

    /// A tone keeps its pitch: count zero crossings per second.
    #[test]
    fn a_tone_keeps_its_pitch() {
        for speed in [0.5, 2.0] {
            let (_, out) = run(speed, RATE as usize * 4);
            let left: Vec<i16> = out.iter().step_by(2).copied().collect();
            let crossings = left.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
            let hz = crossings as f64 / 2.0 / (left.len() as f64 / RATE as f64);
            assert!((hz - 440.0).abs() < 8.0, "speed {speed}: {hz} Hz");
        }
    }

    /// Aligned joins: a steady tone comes out without jumps bigger than
    /// the tone's own steepest step.
    #[test]
    fn the_joins_are_smooth() {
        let (_, out) = run(2.0, RATE as usize * 2);
        let left: Vec<i16> = out.iter().step_by(2).copied().collect();
        let steepest = (10000.0 * 440.0 * std::f64::consts::TAU / RATE as f64) as i32;
        let worst = left.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
        assert!(worst < steepest * 3 / 2, "a {worst} step against {steepest}");
    }
}
