//! What plays in the gaps in a session's sound.
//!
//! A PC that can't make a tick (a deep rollback, mostly) in a frame's
//! time runs the sound queue dry, and the device then gets nothing
//! where the sound should be ([`Stream`](super::Stream) concedes a gap
//! and re-primes). Cut straight from the waveform to zero and back,
//! both edges of that gap are a step, heard as a pop. The rollback seam
//! has its own fade ([`sango_match::audio`]); this is for the sound that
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
//! - [`GapMode::Extend`]: the notes sounding when the sound ran out go
//!   on, as notes made longer in a sequencer do: the console's sound
//!   chip, as it stood where the sound ran out
//!   ([`sango_match::audio::Sustain`]), plays on by itself, each channel
//!   through its own instrument's sample and loop at the volume, pan and
//!   pitch it had, as a real DS's chip does when its game freezes. A
//!   source with no chip to offer fades instead.
//! - [`GapMode::Freeze`]: the last [`EXTEND_WINDOW_SECS`] of the mixed
//!   sound is taken apart into its frequencies, and each goes on at the
//!   strength and pitch it had (a spectral freeze: smooth, but
//!   metallic).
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
    Extend = 3,
    Freeze = 4,
}

impl GapMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Cut,
            1 => Self::Fade,
            2 => Self::Hold,
            4 => Self::Freeze,
            _ => Self::Extend,
        }
    }
}

/// The host's choice (Debug tab), read at every gap.
pub static GAP_MODE: AtomicU8 = AtomicU8::new(GapMode::Extend as u8);

pub fn gap_mode() -> GapMode {
    GapMode::from_u8(GAP_MODE.load(Ordering::Relaxed))
}

/// How long each edge of a gap takes to fade, in seconds.
pub const FADE_SECS: f64 = 0.004;
/// The least the loop of [`GapMode::Hold`] lasts: long enough to be a
/// stretch of music repeating (a crashed DS's stutter), not one cycle
/// buzzing.
pub const LOOP_SECS: f64 = 0.06;

/// The sound [`GapMode::Freeze`] takes apart (to the nearest power of
/// two in frames): long enough to tell notes a few Hz apart.
pub const EXTEND_WINDOW_SECS: f64 = 0.043;

/// The longest a loop or extended note plays before it fades out
/// anyway: past this the sim has not merely fallen behind (a pause, a
/// peer gone quiet).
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
    /// Freeze: the frozen notes and what they have made so far.
    freeze: Freeze,
    /// Extend: the chip offered for the next gap, and the one playing.
    offered: Option<Box<dyn sango_match::audio::Sustain>>,
    /// The next gap is a pause ([`Edges::hold`]): it fades out whatever
    /// the mode.
    fade_next: bool,
    chip: Chip,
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
            freeze: Freeze::new(rate),
            offered: None,
            fade_next: false,
            chip: Chip::default(),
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

    /// The source is paused on purpose ([`super::Source::held`]): the
    /// sound stops with a 4 ms fade, and nothing plays on in its place.
    pub fn hold(&mut self) {
        self.offered = None;
        if self.in_gap {
            self.stop_fill();
        } else {
            self.fade_next = true;
        }
    }

    /// Whether a chip offered now would play in the next gap.
    pub fn wants_sustain(&self) -> bool {
        !self.in_gap && gap_mode() == GapMode::Extend
    }

    /// The sound chip as it stood where the sound delivered so far ends:
    /// what [`GapMode::Extend`] plays on in the gap that may start now.
    pub fn offer_sustain(&mut self, chip: Option<Box<dyn sango_match::audio::Sustain>>) {
        self.offered = chip;
    }

    /// `splice`: no gap, the sound jumped (the chip offered, if any, is
    /// not where the sound before it ended).
    fn start_gap(&mut self, splice: bool) {
        self.in_gap = true;
        self.mode = if std::mem::take(&mut self.fade_next) {
            GapMode::Fade
        } else {
            gap_mode()
        };
        self.gap_frames = 0;
        self.from = self.last;
        let offered = self.offered.take();
        match self.mode {
            GapMode::Hold => self.build_grain(),
            GapMode::Extend => match offered {
                Some(chip) if !splice => self.chip.start(chip, self.rate),
                _ => self.mode = GapMode::Fade,
            },
            GapMode::Freeze => {
                let n = self.freeze.n + self.freeze.ha;
                let past: Vec<[f32; NUM_CHANNELS]> = (0..n).rev().map(|b| self.hist_at(b)).collect();
                self.freeze.start(&past);
            }
            _ => {}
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
            GapMode::Extend => {
                let max = (self.rate * LOOP_MAX_SECS) as usize;
                if t >= max {
                    self.stop_fill();
                    return self.conceal();
                }
                let f = self.chip.next();
                // It carries on from the frame heard last; the few ms
                // from that frame only smooth over the two resamplers'
                // differing phase.
                let lead = (t as f32 / self.len as f32).min(1.0);
                std::array::from_fn(|c| f[c] * lead + self.from[c] * (1.0 - lead))
            }
            GapMode::Freeze => {
                let max = (self.rate * LOOP_MAX_SECS) as usize;
                if t >= max {
                    self.stop_fill();
                    return self.conceal();
                }
                let f = self.freeze.next();
                // As the loop: a few ms from the last frame heard.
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
                self.start_gap(true);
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
                self.start_gap(false);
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

/// [`GapMode::Extend`]'s chip, played on at the output's rate (a
/// Catmull-Rom curve through its own frames).
#[derive(Default)]
struct Chip {
    chip: Option<Box<dyn sango_match::audio::Sustain>>,
    /// Its frames not yet passed, the one before the cursor first.
    frames: Vec<[f32; NUM_CHANNELS]>,
    /// Where the next output frame falls in `frames`.
    pos: f64,
    /// Chip frames per output frame.
    step: f64,
    scratch: Vec<i16>,
}

impl Chip {
    const PULL: usize = 256;

    fn start(&mut self, chip: Box<dyn sango_match::audio::Sustain>, out_rate: f64) {
        self.step = chip.rate() / out_rate;
        self.chip = Some(chip);
        self.frames.clear();
        self.pull();
        // The first frame stands in for the one before it too.
        let first = self.frames[0];
        self.frames.insert(0, first);
        self.pos = 1.0;
    }

    fn pull(&mut self) {
        let Some(chip) = self.chip.as_mut() else {
            self.frames.extend(std::iter::repeat_n([0.0; NUM_CHANNELS], Self::PULL));
            return;
        };
        self.scratch.resize(Self::PULL * NUM_CHANNELS, 0);
        chip.render(&mut self.scratch);
        self.frames
            .extend(self.scratch.chunks_exact(NUM_CHANNELS).map(|f| std::array::from_fn(|c| f[c] as f32)));
    }

    fn next(&mut self) -> [f32; NUM_CHANNELS] {
        let i = self.pos as usize;
        while self.frames.len() < i + 3 {
            self.pull();
        }
        let t = (self.pos - i as f64) as f32;
        let (a, b, c, d) = (self.frames[i - 1], self.frames[i], self.frames[i + 1], self.frames[i + 2]);
        let out = std::array::from_fn(|ch| {
            let (a, b, c, d) = (a[ch], b[ch], c[ch], d[ch]);
            b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        });
        self.pos += self.step;
        if i > 4 * Self::PULL {
            self.frames.drain(..i - 1);
            self.pos -= (i - 1) as f64;
        }
        out
    }
}

/// [`GapMode::Freeze`]'s notes: the last sound's frequencies, each
/// carried on at its own strength and pitch (a phase vocoder that never
/// moves on: a "spectral freeze").
///
/// Two windows of the last sound, `ha` frames apart, give each
/// frequency band its strength (the newer window) and its true pitch
/// (how far its phase turned between them). Each output window, `h`
/// frames on from the one before, has the same strengths with each
/// phase turned on by its pitch; Hann-windowed and overlapped four deep
/// they add up to the notes going on unchanged.
#[derive(Clone)]
struct Freeze {
    /// Window length (a power of two), output step, and the gap between
    /// the two analysis windows (a quarter window: a pitch is read to
    /// within two bands either way, the width of a Hann peak).
    n: usize,
    h: usize,
    ha: usize,
    window: Vec<f32>,
    /// Per band and channel: strength, phase at the newest frame heard,
    /// and phase turn per frame.
    mag: Vec<[f32; NUM_CHANNELS]>,
    phase: Vec<[f64; NUM_CHANNELS]>,
    omega: Vec<[f64; NUM_CHANNELS]>,
    /// The next output window; window `j` ends `j * h` frames after the
    /// newest heard.
    next_win: usize,
    /// The output being added up, `n` frames from the next to play;
    /// `pos` of its first `h` are played.
    acc: Vec<[f32; NUM_CHANNELS]>,
    pos: usize,
    /// What the output is scaled by to be as loud as the sound heard.
    gain: f32,
    fft: Fft,
    buf: Vec<(f64, f64)>,
}

impl Freeze {
    fn new(rate: f64) -> Self {
        let n = ((rate * EXTEND_WINDOW_SECS).max(64.0).log2().round().exp2() as usize).max(64);
        let window = (0..n)
            .map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()) as f32)
            .collect();
        Self {
            n,
            h: n / 4,
            ha: n / 4,
            window,
            mag: Vec::new(),
            phase: Vec::new(),
            omega: Vec::new(),
            next_win: 1,
            acc: Vec::new(),
            pos: 0,
            gain: 1.0,
            fft: Fft::new(n),
            buf: vec![(0.0, 0.0); n],
        }
    }

    /// Take the notes from `past`, oldest first: `n + ha` frames ending
    /// with the newest heard.
    fn start(&mut self, past: &[[f32; NUM_CHANNELS]]) {
        let (n, ha) = (self.n, self.ha);
        let bins = n / 2 + 1;
        self.mag = vec![[0.0; NUM_CHANNELS]; bins];
        self.phase = vec![[0.0; NUM_CHANNELS]; bins];
        self.omega = vec![[0.0; NUM_CHANNELS]; bins];
        let tau = std::f64::consts::TAU;
        for ch in 0..NUM_CHANNELS {
            // Older window: frames [0, n); newer: [ha, ha + n).
            let older = self.spectrum(&past[..n], ch);
            let newer = self.spectrum(&past[ha..ha + n], ch);
            for k in 0..bins {
                let (re, im) = newer[k];
                let (ore, oim) = older[k];
                let ph = im.atan2(re);
                let expect = tau * k as f64 * ha as f64 / n as f64;
                let dev = wrap(ph - oim.atan2(ore) - expect);
                self.mag[k][ch] = (re * re + im * im).sqrt() as f32;
                self.phase[k][ch] = ph;
                self.omega[k][ch] = (expect + dev) / ha as f64;
            }
        }
        // The first frame to play (1 after the newest heard) is in
        // windows 1 to 4.
        self.acc = vec![[0.0; NUM_CHANNELS]; n];
        self.next_win = 1;
        self.pos = 0;
        self.gain = 1.0;
        for _ in 0..4 {
            self.add_window();
        }
        // Bands whose pitch is no steady note (noise, an attack) don't
        // add up window to window and partly cancel: make up what that
        // loses, so the gap is as loud as the window heard (up to
        // twice). Measured on a copy's first window's worth.
        let mut probe = self.clone();
        let made: f64 = (0..n).map(|_| probe.next().iter().map(|v| (*v as f64).powi(2)).sum::<f64>()).sum();
        let heard: f64 = past[ha..].iter().map(|f| f.iter().map(|v| (*v as f64).powi(2)).sum::<f64>()).sum();
        if made > 0.0 {
            self.gain = ((heard / made).sqrt() as f32).clamp(1.0, 2.0);
        }
    }

    fn spectrum(&mut self, frames: &[[f32; NUM_CHANNELS]], ch: usize) -> Vec<(f64, f64)> {
        let mut buf = std::mem::take(&mut self.buf);
        for (i, f) in frames.iter().enumerate() {
            buf[i] = ((f[ch] * self.window[i]) as f64, 0.0);
        }
        self.fft.run(&mut buf, false);
        let out = buf.clone();
        self.buf = buf;
        out
    }

    /// Add output window `next_win` into `acc`.
    fn add_window(&mut self) {
        let (n, h) = (self.n, self.h);
        let j = self.next_win;
        self.next_win += 1;
        // acc[0] is this frame after the newest heard: 1 while the
        // first four windows go in, then one step on per window.
        let base = j.saturating_sub(4) * h + 1;
        let bins = n / 2 + 1;
        let mut buf = std::mem::take(&mut self.buf);
        for ch in 0..NUM_CHANNELS {
            buf.fill((0.0, 0.0));
            for k in 0..bins {
                let ph = self.phase[k][ch] + self.omega[k][ch] * (j * h) as f64;
                let m = self.mag[k][ch] as f64;
                let (c, s) = (m * ph.cos(), m * ph.sin());
                buf[k] = (c, s);
                if k > 0 && k < n / 2 {
                    buf[n - k] = (c, -s);
                }
            }
            self.fft.run(&mut buf, true);
            // The newer analysis window's sample i was frame i - (n - 1)
            // (it ended on the newest heard); window j is the same
            // `j * h` frames on.
            for (i, v) in buf.iter().enumerate() {
                let at = (j * h + i) as isize - (n as isize - 1) - base as isize;
                if at < 0 || at >= n as isize {
                    continue;
                }
                // Hann in and Hann out, four deep, add up to 1.5.
                self.acc[at as usize][ch] += (v.0 / n as f64) as f32 * self.window[i] / 1.5;
            }
        }
        self.buf = buf;
    }

    /// The next frame of the extended notes.
    fn next(&mut self) -> [f32; NUM_CHANNELS] {
        if self.mag.is_empty() {
            return [0.0; NUM_CHANNELS];
        }
        if self.pos == self.h {
            // Those `h` are played: on a step, and add the window that
            // completes the next `h`.
            self.acc.drain(..self.h);
            self.acc.resize(self.n, [0.0; NUM_CHANNELS]);
            self.pos = 0;
            self.add_window();
        }
        let f = self.acc[self.pos];
        self.pos += 1;
        f.map(|v| v * self.gain)
    }
}

/// An angle into [-pi, pi).
fn wrap(a: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    a - tau * ((a + std::f64::consts::PI) / tau).floor()
}

/// A radix-2 complex FFT of one size.
#[derive(Clone)]
struct Fft {
    n: usize,
    twiddle: Vec<(f64, f64)>,
}

impl Fft {
    fn new(n: usize) -> Self {
        assert!(n.is_power_of_two());
        let twiddle = (0..n / 2)
            .map(|k| {
                let a = -std::f64::consts::TAU * k as f64 / n as f64;
                (a.cos(), a.sin())
            })
            .collect();
        Self { n, twiddle }
    }

    /// In place; `inverse` turns the other way (unscaled).
    fn run(&self, buf: &mut [(f64, f64)], inverse: bool) {
        let n = self.n;
        let bits = n.trailing_zeros();
        for i in 0..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if j > i {
                buf.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = self.twiddle[k * step];
                    let wi = if inverse { -wi } else { wi };
                    let (ar, ai) = buf[start + k];
                    let (br, bi) = buf[start + k + len / 2];
                    let (tr, ti) = (br * wr - bi * wi, br * wi + bi * wr);
                    buf[start + k] = (ar + tr, ai + ti);
                    buf[start + k + len / 2] = (ar - tr, ai - ti);
                }
            }
            len *= 2;
        }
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
        GAP_MODE.store(GapMode::Extend as u8, Ordering::Relaxed);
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

    /// A chip playing a 220 Hz tone at 32768 Hz from where `tone` left
    /// off at frame `at` (of RATE).
    struct ToneChip {
        t: f64,
    }

    impl sango_match::audio::Sustain for ToneChip {
        fn render(&mut self, out: &mut [i16]) {
            for f in out.chunks_exact_mut(2) {
                let v = (10_000.0 * (self.t * 2.0 * std::f64::consts::PI * 220.0).sin()) as i16;
                f[0] = v;
                f[1] = v;
                self.t += 1.0 / 32768.0;
            }
        }
        fn rate(&self) -> f64 {
            32768.0
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }

    #[test]
    fn extend_plays_the_chip_on() {
        let _g = LOCK.lock().unwrap();
        GAP_MODE.store(GapMode::Extend as u8, Ordering::Relaxed);
        let mut e = Edges::new(RATE);
        let mut out = Vec::new();
        let mut at = 0;
        for d in [512, 512, 512, 0, 0, 0, 0, 0, 0, 512, 512] {
            let mut buf = tone(at, 512);
            at += d;
            if d < 512 && e.wants_sustain() {
                e.offer_sustain(Some(Box::new(ToneChip { t: at as f64 / RATE as f64 })));
            }
            e.apply(&mut buf, d);
            out.extend_from_slice(&buf);
        }
        // Past the 4 ms lead, the gap is the tone going on, in phase.
        let lead = (RATE as f64 * FADE_SECS) as usize;
        let mut worst = 0i32;
        for k in lead..6 * 512 {
            let want = tone(1536 + k, 1)[0][0] as i32;
            worst = worst.max((out[1536 + k][0] as i32 - want).abs());
        }
        assert!(worst < 150, "off by {worst}");
        assert!(widest_step(&out) <= TONE_STEP + 60, "step {}", widest_step(&out));
    }

    /// A pause (the source held) fades out in 4 ms and stays silent,
    /// whatever the mode: no chip plays on, no loop, and the gap after
    /// it is filled as the mode says again.
    #[test]
    fn a_pause_stops_the_sound() {
        let _g = LOCK.lock().unwrap();
        for mode in [GapMode::Extend, GapMode::Hold, GapMode::Freeze] {
            GAP_MODE.store(mode as u8, Ordering::Relaxed);
            let mut e = Edges::new(RATE);
            let mut out = Vec::new();
            let mut at = 0;
            // 12 heard, 6 paused, 12 heard (the pause's end), 6 short.
            let fills = [512; 12].into_iter().map(|d| (d, false)).chain([(0, true); 6]).chain([(512, false); 12]).chain([(0, false); 6]);
            for (d, held) in fills {
                let mut buf = tone(at, 512);
                at += d;
                if held {
                    e.hold();
                } else if d < 512 && e.wants_sustain() {
                    e.offer_sustain(Some(Box::new(ToneChip { t: at as f64 / RATE as f64 })));
                }
                let n = e.apply(&mut buf, d);
                buf[n..].fill([0, 0]);
                out.extend_from_slice(&buf);
            }
            let lead = (RATE as f64 * FADE_SECS) as usize;
            assert!(out[6144 + lead..6144 + 3072].iter().all(|f| f[0] == 0), "{mode:?} paused");
            let at_step = out.windows(2).position(|w| (w[1][0] as i32 - w[0][0] as i32).abs() > TONE_STEP + 60);
            assert!(at_step.is_none(), "{mode:?} step at {at_step:?}");
            // The gap after the pause is filled again.
            let gap = &out[6144 + 3072 + 6144 + 2 * lead..6144 + 3072 + 6144 + 1024];
            let peak = gap.iter().map(|f| (f[0] as i32).abs()).max().unwrap();
            assert!(peak > 9_000, "{mode:?} peak {peak}");
        }
        GAP_MODE.store(GapMode::Extend as u8, Ordering::Relaxed);
    }

    #[test]
    fn extend_with_no_chip_fades() {
        let out = run(GapMode::Extend, &[512, 512, 200, 0, 512, 512]);
        assert!(widest_step(&out) <= TONE_STEP + 60, "step {}", widest_step(&out));
        assert!(out[1024 + 200 + 200..1536 + 512].iter().all(|f| f[0] == 0));
    }

    #[test]
    fn freeze_carries_the_notes_on_unchanged() {
        // A chord, 12 fills heard, then 120 ms of nothing.
        let chord = |i: usize| {
            let t = i as f64 / RATE as f64;
            let tau = 2.0 * std::f64::consts::PI;
            6_000.0 * (tau * 220.0 * t).sin() + 3_000.0 * (tau * 329.6 * t).sin() + 2_000.0 * (tau * 523.3 * t + 1.0).sin()
        };
        let _g = LOCK.lock().unwrap();
        GAP_MODE.store(GapMode::Freeze as u8, Ordering::Relaxed);
        let mut e = Edges::new(RATE);
        let mut out = Vec::new();
        let mut at = 0;
        for d in [512; 12].into_iter().chain([0; 12]).chain([512; 2]) {
            let mut buf: Vec<[i16; NUM_CHANNELS]> = (at..at + 512)
                .map(|i| {
                    let v = chord(i) as i16;
                    [v, v]
                })
                .collect();
            at += d;
            e.apply(&mut buf, d);
            out.extend_from_slice(&buf);
        }
        GAP_MODE.store(GapMode::Extend as u8, Ordering::Relaxed);
        // Past the 4 ms lead, the gap is the chord as it would have
        // gone on: the same notes, in phase.
        let lead = (RATE as f64 * FADE_SECS) as usize;
        let start = 6144;
        let mut worst = 0f64;
        for k in lead..12 * 512 {
            let want = chord(start + k);
            worst = worst.max((out[start + k][0] as f64 - want).abs());
        }
        assert!(worst < 300.0, "off by {worst}");
        let step = out.windows(2).map(|w| (w[1][0] as i32 - w[0][0] as i32).abs()).max().unwrap();
        assert!(step < 600, "step {step}");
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
        let tone_push = |into: &mut sango_match::AudioIn, n: usize, produced: &mut u64, shift: f64| {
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
        GAP_MODE.store(GapMode::Extend as u8, Ordering::Relaxed);
        (widest_step(&out_all[48_000..]), super::super::glitches::take())
    }

    #[test]
    fn a_slow_pc_never_pops_through_the_whole_path() {
        for mode in [GapMode::Fade, GapMode::Hold, GapMode::Freeze] {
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
