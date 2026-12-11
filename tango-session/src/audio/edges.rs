//! What plays in the gaps in a session's sound.
//!
//! A PC that can't make a tick (a deep rollback, mostly) in a frame's
//! time runs the sound queue dry, and the device then gets nothing
//! where the sound should be ([`Stream`](super::Stream) concedes a gap
//! and re-primes). Cut straight from the waveform to zero and back,
//! both edges of that gap are a step, heard as a pop. The rollback seam
//! has its own fade ([`tango_match::audio`]); this is for the sound that
//! was never made in time. [`GAP_MODE`] picks what fills the gap:
//!
//! - [`GapMode::Cut`]: nothing, as before (the pops).
//! - [`GapMode::Fade`]: the last sound heard fades out over
//!   [`FADE_SECS`] and the sound after the gap fades in over the same:
//!   a short dip.
//! - [`GapMode::Hold`]: the last sound loops, as a DS's does when its
//!   game crashes: the last [`LOOP_SECS`] or so (whole cycles of the
//!   waveform's repeat length, so the loop point lines up) plays over
//!   and over at full volume for as long as the gap lasts, and the
//!   sound after the gap crossfades in over it.
//!
//! The stream also cuts sound out mid-flow now and then (a backlog
//! skipped after a stall's catch-up, the time stretcher switching):
//! each is counted in [`glitches::SPLICES`](super::glitches::SPLICES)
//! and gets the same crossfade, from the mode's fill into the sound
//! after the cut, as a gap of no length.
//!
//! Only what plays changes: nothing here reaches the simulation.

use std::sync::atomic::{AtomicU8, Ordering};

use super::NUM_CHANNELS;

/// What fills a gap in the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum GapMode {
    Cut = 0,
    Fade = 1,
    Hold = 2,
}

impl GapMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Cut,
            1 => Self::Fade,
            _ => Self::Hold,
        }
    }
}

/// The host's choice (Debug tab), read at every gap.
pub static GAP_MODE: AtomicU8 = AtomicU8::new(GapMode::Hold as u8);

pub fn gap_mode() -> GapMode {
    GapMode::from_u8(GAP_MODE.load(Ordering::Relaxed))
}

/// How long each edge of a gap takes to fade, in seconds.
pub const FADE_SECS: f64 = 0.004;
/// The least the loop of [`GapMode::Hold`] lasts: long enough to be a
/// stretch of music repeating (a crashed DS's stutter), not one cycle
/// buzzing.
pub const LOOP_SECS: f64 = 0.06;

/// The longest a loop plays before it fades out anyway: past this the
/// sim has not merely fallen behind (a pause, a peer gone quiet).
pub const LOOP_MAX_SECS: f64 = 1.0;

/// Bumped when a match ends ([`cut`]): a loop or fade running then
/// stops at once (a 4 ms fade), so nothing plays on after the match.
static CUTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The match is over: whatever fills a gap now stops.
pub fn cut() {
    CUTS.fetch_add(1, Ordering::Relaxed);
}

/// Sound kept to find the repeat length in and loop, in seconds: two
/// loops of the longest length.
const HISTORY_SECS: f64 = 0.2;
/// The stretch compared when looking for the repeat length.
const MATCH_SECS: f64 = 0.01;
/// Repeat lengths looked at: a 400 Hz cycle to a 50 Hz one.
const MIN_PERIOD_SECS: f64 = 0.0025;
const MAX_PERIOD_SECS: f64 = 0.02;

pub struct Edges {
    rate: f64,
    /// Frames an edge lasts.
    len: usize,
    /// The last sound played, oldest first from `hist_pos`.
    hist: Vec<[f32; NUM_CHANNELS]>,
    hist_pos: usize,
    /// In a gap now.
    in_gap: bool,
    /// The gap's mode, taken when it started.
    mode: GapMode,
    /// Frames since the gap started (counting on through the crossfade
    /// after it).
    gap_frames: usize,
    /// Fade: what the fade-out starts from.
    from: [f32; NUM_CHANNELS],
    /// Hold: the loop, and where in it the next frame is.
    grain: Vec<[f32; NUM_CHANNELS]>,
    grain_pos: usize,
    /// Frames of the fade-in played since the sound came back (`len`
    /// once it is fully in).
    in_done: usize,
    /// The last frame played.
    last: [f32; NUM_CHANNELS],
    /// [`glitches::SPLICES`](super::glitches::SPLICES) as last seen.
    splices: u32,
    /// [`CUTS`] as last seen.
    cuts: u32,
}

impl Edges {
    pub fn new(out_rate: u32) -> Self {
        let rate = out_rate.max(1) as f64;
        let len = ((rate * FADE_SECS).round() as usize).max(1);
        Self {
            rate,
            len,
            hist: vec![[0.0; NUM_CHANNELS]; ((rate * HISTORY_SECS) as usize).max(16)],
            hist_pos: 0,
            in_gap: false,
            mode: GapMode::Fade,
            gap_frames: 0,
            from: [0.0; NUM_CHANNELS],
            grain: Vec::new(),
            grain_pos: 0,
            // A session's first sound fades in.
            in_done: 0,
            last: [0.0; NUM_CHANNELS],
            splices: super::glitches::SPLICES.load(Ordering::Relaxed),
            cuts: CUTS.load(Ordering::Relaxed),
        }
    }

    fn remember(&mut self, f: [f32; NUM_CHANNELS]) {
        self.hist[self.hist_pos] = f;
        self.hist_pos = (self.hist_pos + 1) % self.hist.len();
        self.last = f;
    }

    /// `back` frames before the newest one remembered (0 = newest).
    fn hist_at(&self, back: usize) -> [f32; NUM_CHANNELS] {
        let n = self.hist.len();
        self.hist[(self.hist_pos + n - 1 - back % n) % n]
    }

    /// Build the loop a held note plays: whole cycles of the last sound,
    /// its end blended into what came before its start so it wraps
    /// without a step.
    fn build_grain(&mut self) {
        let secs = |s: f64| ((self.rate * s) as usize).max(1);
        let w = secs(MATCH_SECS);
        let (lo, hi) = (secs(MIN_PERIOD_SECS), secs(MAX_PERIOD_SECS));
        let mono = |e: &Self, back: usize| {
            let f = e.hist_at(back);
            f.iter().sum::<f32>() / NUM_CHANNELS as f32
        };
        // The newest `w` frames against the same stretch `lag` earlier.
        let mut best = (f32::MIN, lo);
        for lag in lo..=hi {
            let (mut xy, mut xx, mut yy) = (0f32, 0f32, 0f32);
            for i in 0..w {
                let x = mono(self, i);
                let y = mono(self, i + lag);
                xy += x * y;
                xx += x * x;
                yy += y * y;
            }
            let c = if xx > 0.0 && yy > 0.0 { xy / (xx * yy).sqrt() } else { 0.0 };
            if c > best.0 {
                best = (c, lag);
            }
        }
        let period = best.1;
        let looplen = period * secs(LOOP_SECS).div_ceil(period);
        // grain[j] = the sound `looplen - j` frames back, so it starts
        // one loop before the end and its last frame is the newest one;
        // the tail crossfades into the loop before that, which runs
        // into grain[0].
        let c = self.len.min(looplen / 2).max(1);
        self.grain.clear();
        for j in 0..looplen {
            let here = self.hist_at(looplen - 1 - j);
            let v = if j + c >= looplen {
                let t = (j + c + 1 - looplen) as f32 / c as f32;
                let before = self.hist_at(2 * looplen - 1 - j);
                std::array::from_fn(|ch| here[ch] * (1.0 - t) + before[ch] * t)
            } else {
                here
            };
            self.grain.push(v);
        }
        // Played from the start: grain[0] follows on from the newest
        // frame as one loop earlier did.
        self.grain_pos = 0;
    }

    /// Stop what fills the gap: a 4 ms fade from the last frame played,
    /// then silence until the sound comes back.
    pub fn stop_fill(&mut self) {
        if self.in_gap || self.in_done < self.len {
            self.mode = GapMode::Fade;
            self.from = self.last;
            self.gap_frames = 0;
            self.grain.clear();
        }
    }

    fn start_gap(&mut self) {
        self.in_gap = true;
        self.mode = gap_mode();
        self.gap_frames = 0;
        self.from = self.last;
        if self.mode == GapMode::Hold {
            self.build_grain();
        }
    }

    /// The next frame of whatever fills the gap, at its own volume.
    fn conceal(&mut self) -> [f32; NUM_CHANNELS] {
        let t = self.gap_frames;
        self.gap_frames = self.gap_frames.saturating_add(1);
        match self.mode {
            GapMode::Cut => [0.0; NUM_CHANNELS],
            GapMode::Fade => {
                let g = 1.0 - (t as f32 / self.len as f32).min(1.0);
                self.from.map(|v| v * g)
            }
            GapMode::Hold => {
                if self.grain.is_empty() {
                    return [0.0; NUM_CHANNELS];
                }
                let max = (self.rate * LOOP_MAX_SECS) as usize;
                if t >= max {
                    // Too long: fade out from wherever the loop is.
                    self.stop_fill();
                    return self.conceal();
                }
                let f = self.grain[self.grain_pos];
                self.grain_pos = (self.grain_pos + 1) % self.grain.len();
                // The first few ms blend from the last frame heard, so
                // the loop's start can't be a step.
                let lead = (t as f32 / self.len as f32).min(1.0);
                std::array::from_fn(|c| f[c] * lead + self.from[c] * (1.0 - lead))
            }
        }
    }

    /// `buf[..delivered]` is the sound a source gave, the rest a gap.
    /// Returns how much of the buffer holds sound: `delivered` when the
    /// mode is [`GapMode::Cut`] (the rest left for the host to zero),
    /// else all of it.
    pub fn apply(&mut self, buf: &mut [[i16; NUM_CHANNELS]], delivered: usize) -> usize {
        if !super::record::recording() {
            return self.apply_inner(buf, delivered);
        }
        let splices = self.splices;
        let n = self.apply_inner(buf, delivered);
        // What the device plays: the rest of a Cut fill is zeroed by
        // the host.
        buf[n..].fill([0; NUM_CHANNELS]);
        super::record::fill(
            self.rate as u32,
            buf,
            delivered,
            self.in_gap,
            splices != self.splices,
            gap_mode() as u8,
        );
        n
    }

    fn apply_inner(&mut self, buf: &mut [[i16; NUM_CHANNELS]], delivered: usize) -> usize {
        let delivered = delivered.min(buf.len());
        let cuts = CUTS.load(Ordering::Relaxed);
        if cuts != self.cuts {
            self.cuts = cuts;
            self.stop_fill();
        }
        // The stream cut sound out before this fill: the fill's first
        // frame follows on from something else. Crossfade into it from
        // the mode's fill, as after a gap of no length.
        let splices = super::glitches::SPLICES.load(Ordering::Relaxed);
        if splices != self.splices {
            self.splices = splices;
            if !self.in_gap && delivered > 0 && gap_mode() != GapMode::Cut {
                self.start_gap();
                self.in_gap = false;
                self.in_done = 0;
            }
        }
        // The common case: fully in, nothing missing.
        if delivered == buf.len() && !self.in_gap && self.in_done >= self.len {
            for f in buf.iter() {
                self.remember(f.map(|s| s as f32));
            }
            return buf.len();
        }
        if !self.in_gap && delivered < buf.len() && gap_mode() == GapMode::Cut {
            for f in &buf[..delivered] {
                self.remember(f.map(|s| s as f32));
            }
            // Heard from silence, so whatever comes next fades in only
            // if the mode changes.
            self.in_done = self.len;
            return delivered;
        }
        for (k, frame) in buf.iter_mut().enumerate() {
            let real = k < delivered;
            if !real && !self.in_gap {
                // The sound just ran out.
                self.start_gap();
            }
            let v: [f32; NUM_CHANNELS] = if real {
                if self.in_gap {
                    // Back: crossfade from the fill into the sound.
                    self.in_gap = false;
                    self.in_done = 0;
                }
                let s = frame.map(|s| s as f32);
                if self.in_done < self.len {
                    self.in_done += 1;
                    let g = self.in_done as f32 / self.len as f32;
                    let c = self.conceal();
                    std::array::from_fn(|ch| s[ch] * g + c[ch] * (1.0 - g))
                } else {
                    s
                }
            } else {
                self.conceal()
            };
            *frame = v.map(|x| x.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16);
            // Remember only real sound: a held note loops what was
            // heard, not itself.
            if real {
                self.remember(v);
            } else {
                self.last = v;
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

    /// A 220 Hz tone, from frame `at`.
    fn tone(at: usize, n: usize) -> Vec<[i16; NUM_CHANNELS]> {
        (at..at + n)
            .map(|i| {
                let v = (10_000.0 * (i as f64 * 2.0 * std::f64::consts::PI * 220.0 / RATE as f64).sin()) as i16;
                [v, v]
            })
            .collect()
    }

    /// Plays `pattern` (sound delivered per 512-frame fill) of a tone.
    fn run(mode: GapMode, pattern: &[usize]) -> Vec<[i16; NUM_CHANNELS]> {
        let _g = LOCK.lock().unwrap();
        GAP_MODE.store(mode as u8, Ordering::Relaxed);
        let mut e = Edges::new(RATE);
        let mut out = Vec::new();
        let mut at = 0;
        for &d in pattern {
            let mut buf = tone(at, 512);
            at += d;
            let n = e.apply(&mut buf, d);
            buf[n..].fill([0, 0]);
            out.extend_from_slice(&buf);
        }
        GAP_MODE.store(GapMode::Hold as u8, Ordering::Relaxed);
        out
    }

    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The tone moves at most 10000 * 2pi * 220 / 48000 = ~288 a frame.
    const TONE_STEP: i32 = 300;

    #[test]
    fn full_fills_pass_through_once_faded_in() {
        let out = run(GapMode::Hold, &[512, 512, 512]);
        assert_eq!(&out[1024..], &tone(1024, 512)[..]);
    }

    #[test]
    fn cut_leaves_the_step() {
        let out = run(GapMode::Cut, &[512, 512, 200, 0, 512]);
        assert!(widest_step(&out) > 2 * TONE_STEP);
    }

    #[test]
    fn fade_has_no_step_at_either_edge() {
        let out = run(GapMode::Fade, &[512, 512, 200, 0, 512, 512]);
        assert!(widest_step(&out) <= TONE_STEP + 60, "step {}", widest_step(&out));
        // A dip: silence in the gap.
        assert_eq!(out[1024 + 512 + 100], [0, 0]);
    }

    #[test]
    fn hold_keeps_the_note_through_a_short_gap() {
        // 12 fills first: the loop is taken from the last ~130 ms heard.
        let out = run(GapMode::Hold, &[512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 200, 0, 512, 512]);
        // No step anywhere, and the gap is not silent: the tone goes on.
        assert!(widest_step(&out) <= TONE_STEP + 60, "step {}", widest_step(&out));
        let gap = &out[6144 + 200..6656 + 512];
        let peak = gap.iter().map(|f| (f[0] as i32).abs()).max().unwrap();
        assert!(peak > 9_000, "peak {peak}");
    }

    #[test]
    fn hold_loops_through_a_long_gap() {
        let out = run(GapMode::Hold, &[512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 512, 0, 0, 0, 0, 0, 0, 512]);
        // 60 ms (2880 frames) in, the loop still plays at full volume.
        let late = &out[6144 + 2900..6144 + 3072];
        let peak = late.iter().map(|f| (f[0] as i32).abs()).max().unwrap();
        assert!(peak > 9_000, "peak {peak}");
        assert!(widest_step(&out) <= TONE_STEP + 60, "step {}", widest_step(&out));
    }

    #[test]
    fn a_splice_is_crossfaded() {
        let _g = LOCK.lock().unwrap();
        let mut e = Edges::new(RATE);
        let mut out = Vec::new();
        for at in [0, 512, 1024] {
            let mut buf = tone(at, 512);
            e.apply(&mut buf, 512);
            out.extend_from_slice(&buf);
        }
        // The stream skipped 300 frames: the next fill starts mid-cycle.
        super::super::glitches::SPLICES.fetch_add(1, Ordering::Relaxed);
        let mut buf = tone(1536 + 300, 512);
        e.apply(&mut buf, 512);
        out.extend_from_slice(&buf);
        assert!(widest_step(&out) <= TONE_STEP + 60, "step {}", widest_step(&out));
    }

    /// The whole path a match's sound takes (ring, stream, edges) with
    /// a PC that falls behind: rollbacks that rewrite sound the
    /// listener partly heard, a 250 ms stall and its catch-up burst,
    /// and rollbacks 50 ms slow. Whatever the stream does about it, no
    /// two neighbouring frames may jump further than the tone itself
    /// moves (a pop is exactly such a jump).
    fn whole_path_widest_step(mode: GapMode) -> (i32, [u32; 6]) {
        use super::super::{Source, Stream};
        const SRC: f64 = 32768.0;
        const FPS: f64 = 59.8261;
        let _g = LOCK.lock().unwrap();
        GAP_MODE.store(mode as u8, Ordering::Relaxed);
        let (mut into, out) = super::super::ring();
        into.set_sample_rate(SRC);
        let mut stream = Stream::new(out, FPS as f32, move || FPS as f32, RATE);
        let mut edges = Edges::new(RATE);
        // The console: a 220 Hz tone, phase from the frame number, so a
        // rollback that rewrites sound can play it a little shifted.
        let mut produced = 0u64;
        let mut shift = 0.0f64;
        let mut tone_push = |into: &mut tango_match::AudioIn, n: usize, produced: &mut u64, shift: f64| {
            let mut v = Vec::with_capacity(n * NUM_CHANNELS);
            for k in 0..n {
                let t = (*produced + k as u64) as f64 / SRC;
                let x = (10_000.0 * (2.0 * std::f64::consts::PI * 220.0 * t + shift).sin()) as i16;
                v.extend_from_slice(&[x; NUM_CHANNELS]);
            }
            into.push(&v);
            *produced += n as u64;
        };
        let _ = super::super::glitches::take();
        let per_tick = SRC / FPS;
        let fill = 512usize;
        let secs_per_fill = fill as f64 / RATE as f64;
        let mut wall = 0.0f64;
        let mut ticks_done = 0u64;
        let mut out_all: Vec<[i16; NUM_CHANNELS]> = Vec::new();
        let mut buf = vec![[0i16; NUM_CHANNELS]; fill];
        let mut stall_until = 0.0f64;
        for f in 0..1500 {
            wall += secs_per_fill;
            // A 250 ms stall at 4 s; from 8 s every 6th tick rolls back
            // 4 deep and takes 50 ms more.
            if f == 375 {
                stall_until = wall + 0.25;
            }
            while wall >= stall_until && (ticks_done as f64) < wall * FPS {
                let n = ((ticks_done + 1) as f64 * per_tick) as u64 - (ticks_done as f64 * per_tick) as u64;
                if f > 750 && ticks_done % 6 == 0 {
                    // Roll back: take back 4 ticks of sound and play
                    // them again a little shifted (the corrected sound).
                    let mark = produced.saturating_sub((4.0 * per_tick) as u64);
                    let debt = into.revoke_to(mark);
                    produced = mark;
                    shift += 0.7;
                    let again = (4.0 * per_tick) as u64;
                    let mut regen = Vec::new();
                    for k in 0..again {
                        let t = (produced + k) as f64 / SRC;
                        let x = (10_000.0 * (2.0 * std::f64::consts::PI * 220.0 * t + shift).sin()) as i16;
                        regen.extend_from_slice(&[x; NUM_CHANNELS]);
                    }
                    let skip = (debt as usize).min(again as usize);
                    into.push(&regen[skip * NUM_CHANNELS..]);
                    produced += again;
                    stall_until = wall + 0.05;
                }
                tone_push(&mut into, n as usize, &mut produced, shift);
                ticks_done += 1;
                if wall < stall_until {
                    break;
                }
            }
            let d = stream.fill(&mut buf);
            let n = edges.apply(&mut buf, d);
            buf[n..].fill([0, 0]);
            out_all.extend_from_slice(&buf);
        }
        GAP_MODE.store(GapMode::Hold as u8, Ordering::Relaxed);
        (widest_step(&out_all[48_000..]), super::super::glitches::take())
    }

    #[test]
    fn a_slow_pc_never_pops_through_the_whole_path() {
        for mode in [GapMode::Fade, GapMode::Hold] {
            let (step, g) = whole_path_widest_step(mode);
            eprintln!("{mode:?}: widest step {step}, glitches {g:?}");
            assert!(g[0] + g[2] > 0, "the test made no gaps: {g:?}");
            assert!(step <= TONE_STEP * 2, "{mode:?}: step {step}, glitches {g:?}");
        }
        let (step, g) = whole_path_widest_step(GapMode::Cut);
        eprintln!("Cut: widest step {step}, glitches {g:?}");
    }

    #[test]
    fn a_cut_or_a_long_gap_ends_the_loop() {
        // A cut (the match ended) stops it within the fade.
        {
            let _g = LOCK.lock().unwrap();
            GAP_MODE.store(GapMode::Hold as u8, Ordering::Relaxed);
            let mut e = Edges::new(RATE);
            for k in 0..12 {
                let mut buf = tone(k * 512, 512);
                e.apply(&mut buf, 512);
            }
            let mut buf = tone(0, 512);
            e.apply(&mut buf, 0);
            assert!(buf.iter().any(|f| f[0] != 0), "the loop plays");
            cut();
            let mut buf = tone(0, 512);
            e.apply(&mut buf, 0);
            assert!(buf[200..].iter().all(|f| *f == [0, 0]), "cut");
        }
        // With no cut, it fades out after LOOP_MAX_SECS.
        let mut pattern = vec![512; 12];
        pattern.extend(std::iter::repeat_n(0, 110));
        let out = run(GapMode::Hold, &pattern);
        assert!(out[out.len() - 512..].iter().all(|f| *f == [0, 0]));
        assert!(widest_step(&out) <= TONE_STEP + 60, "step {}", widest_step(&out));
    }
}
