//! The audio stream, shared by every session kind: the host output
//! stream plays a live emulator core directly, pulling samples out of
//! its queue and resampling them to the device rate. This is dynamic
//! rate control (the same technique as mGBA's own frontend rate
//! control and RetroArch's DRC): the simulation is paced elsewhere —
//! the match clock (PvP), the playback drive loop (replay), a
//! wall-clock pacer (singleplayer) — and audio may never pause it, so
//! all regulation lives on the consumption side. The mechanisms:
//!
//! - The faux clock scales nominal consumption to the host's published
//!   fps target (read through a closure, since the host drive loop owns
//!   pacing): a throttled sim stretches playback by the same ratio and
//!   a fast-forwarded one compresses into it, instead of starving or
//!   flooding the device. With the pitch kept ([`super::KEEP_PITCH`],
//!   the default) the console's own sound chip makes up a moderate
//!   change, such as the leading side of a match easing off: it plays
//!   the notes longer or shorter
//!   ([`AudioOut::set_speed`](sango_match::AudioOut::set_speed)), so
//!   what is queued already fits the speed. A larger one goes through
//!   the time stretcher ([`sango_match::stretch`]). What is left folds
//!   into the resample ratio, so it reads as pitch.
//! - The occupancy servo. A bare rate match leaves the queue level only
//!   neutrally stable — production minus consumption integrates into
//!   the level, so any perturbation (a stall draining the queue, a
//!   drive-loop cadence resync, OS-clock-vs-DAC-crystal drift of tens
//!   to hundreds of ppm whose sign is random per machine) would
//!   permanently re-base it, ratcheting toward chronic underrun crackle
//!   or latency creep. Trimming the claimed source rate against the
//!   level error turns the target level into an attractor.
//! - The discard cap sheds, in one skip, a backlog only a producer
//!   burst can create — a replay seek chase, a perspective swap onto an
//!   undrained core's full ring, a device stall's catch-up.
//! - Re-priming. A fully drained queue means the sim stalled; refilled
//!   at the servo's authority alone it would ride near-empty for ~10
//!   seconds, where every jitter trough is an audible underrun. After a
//!   drain the stream serves silence until the queue reaches target
//!   once — one clean ~50 ms gap instead of seconds of crackle. A sim
//!   that can't hold its published pace (DS-class load) never fully
//!   drains — it starves every fill a little instead — so a few starved
//!   fills in a row concede the same way.
//!
//! The level the servo steers is the *unresampled* queue, which is why
//! [`Resampler`](super::Resampler) converts only what each fill plays:
//! resampling everything queued would put the backlog downstream of the
//! only thing regulating it.
//!
//! What a fill reads is the consuming end of the ring the simulation
//! pushes into ([`audio`](sango_match::audio)), so a fill never reaches
//! for a console and never takes a lock. That is what it costs to
//! survive load: a fill used to try-lock the same mutex the drive loop
//! ticks under, which lands only while that lock is mostly free — and a
//! drive loop running at its wall-clock budget (4x fast-forward,
//! DS-class tick costs) holds it for essentially all of every period.
//! The reaches then failed exactly against the sessions producing the
//! most audio, with whole seconds of production sitting unreachable
//! behind the lock while the device got silence. A stalled sim
//! (reconnect pause, replay pause, a parked drive loop) still drains the
//! queue and goes quiet — there is genuinely nothing to play — but a
//! busy one no longer does.

use std::sync::atomic::Ordering;
use std::sync::Arc;

/// How much audio to keep queued in the played core's sample buffer,
/// in seconds of *playback* — the level the servo holds, and the floor
/// on audio latency. Big enough to ride out drive-thread/callback
/// phase jitter and a couple of ticks of rollback burst.
///
/// Playback seconds, not source seconds: at 4x the device consumes
/// source four times as fast, so holding the same playback margin
/// takes four times the source frames. Sized in source seconds alone
/// the queue thins from ~4.7 fills deep to ~1.2 at 4x — every jitter
/// trough a short fill, fast-forward audibly dropping audio.
const AUDIO_TARGET_QUEUED_SECS: f64 = 0.05;

/// The target with low-latency sound on ([`super::LOW_LATENCY_SOLO`],
/// single player and training only): sound feedback (the Custom Screen
/// cursor) lands ~25 ms sooner after its picture, and a tick more than
/// ~15 ms late now runs the queue dry instead of riding it out.
const AUDIO_LOW_TARGET_QUEUED_SECS: f64 = 0.025;

/// The occupancy servo's authority: the largest fractional trim it may
/// put on the resample ratio. ±0.5% is ~9 cents of pitch — inaudible —
/// yet 10-100x the clock drift it has to cancel, recentering the queue
/// at up to ~5 ms per second (a half-target error in a few seconds).
const AUDIO_MAX_TRIM: f64 = 0.005;

/// Queue level, as a multiple of the target, past which `fill` stops
/// absorbing and discards the oldest samples back down to target.
/// Healthy operation never exceeds ~1.7x (target plus two ticks of
/// phase swing) — only producer bursts get here: a replay seek chase, a
/// perspective swap onto an undrained core's full ring, a device
/// stall's catch-up. One skip beats seconds of extra latency (the servo
/// alone would need ~10 s per 50 ms of backlog).
const AUDIO_DISCARD_FACTOR: f64 = 3.0;

/// Consecutive starved fills — short, with the queue genuinely low —
/// that latch re-priming. Sustained starvation is the signature of a
/// sim that can't hold its published pace (DS-class load): it starves
/// every fill a little, which the total-stall latch below never sees.
/// Three fills is ~30 ms of continuous artifact before conceding; a
/// one-off delivery hiccup recovers on the next fill and resets the
/// count instead.
const STARVED_FILLS_TO_REPRIME: u32 = 3;

/// The least queue (in source seconds) the stream keeps while time
/// stretching: what the stretcher reads ahead of its output.
const STRETCH_QUEUED_SECS: f64 = 0.08;

/// How long the speed has to stay off native before the stretcher
/// engages. One slow tick dips the measured pace for a fraction of a
/// second (the pacer makes it up at once with the next ticks), and
/// engaging on that cost a silent re-prime up to the stretch depth and
/// left ~30 ms of extra queue behind, which the servo takes ~10 s to
/// drain: late sound after every stutter. A real speed change (a
/// fast-forward, a slow PC, a viewer's catch-up) lasts far longer.
const STRETCH_AFTER_SECS: f64 = 0.4;

/// Queue level, as a multiple of the target, above which the fill that
/// leaves stretching sheds the surplus in one skip, instead of letting
/// the servo carry the stretch depth's extra latency for seconds.
const LEAVE_STRETCH_DISCARD_FACTOR: f64 = 1.25;

/// How far the length of the queued sound may be off the speed's own
/// before it counts as left over from another speed
/// ([`Stream::leftover`]). Less is a pace that wobbles, which the
/// resample ratio follows.
const LEFTOVER_OFF: f64 = 0.05;

pub struct Stream {
    /// The console's audio on its way to the device rate. Owned
    /// outright: the ring underneath it is the only thing shared with
    /// the simulation, and reaching into it costs a copy rather than a
    /// wait on whatever the sim is doing. This stream never learns which
    /// emulator produced what it plays.
    pull: super::Resampler,
    /// The console's own frame rate
    /// ([`Backend::tps`](sango_match::Backend::tps)) — the pace
    /// its audio production is a function of, and so what the faux
    /// clock below measures the host's target against.
    expected_fps: f32,
    /// The host drive loop's current pacing target, f32. Zero or less is
    /// treated as the console's own rate.
    fps_target: Box<dyn Fn() -> f32 + Send>,
    out_rate: u32,
    /// Serve silence until the queue reaches target once. Latched at
    /// construction (the session starts with an empty queue) and again
    /// whenever the queue fully drains — the signature of a stalled sim.
    /// Without it, the post-stall rebuild happens at the trim's few ms of
    /// queue per second and the stream rides near-empty for seconds,
    /// crackling on every jitter trough; one clean gap beats that.
    /// (The wall-clock-era reservoir learned this; the mechanism was lost
    /// in the revert.)
    priming: bool,
    /// The previous fill's queue target, in source frames — a jump in it
    /// (fast-forward engaging, a console's rate flip) re-latches priming,
    /// since the servo alone would take seconds to deepen the queue and
    /// ride thin the whole way there.
    last_target: f64,
    /// Consecutive fills that came up short with the queue below target
    /// — the sustained-starvation detector behind the partial-deficit
    /// re-prime (see [`STARVED_FILLS_TO_REPRIME`]).
    starved_fills: u32,
    /// The time stretcher, while the speed is off native and the pitch
    /// is kept ([`super::KEEP_PITCH`]), and the device-rate audio on its
    /// way into it.
    stretch: sango_match::stretch::Stretcher,
    stretching: bool,
    /// Seconds of playback the speed has been off native while not
    /// stretching ([`STRETCH_AFTER_SECS`]).
    off_secs: f64,
    /// Source frames still to play of what was queued for another speed
    /// when the speed changed (the ticks of a replay from before it went
    /// to half speed). They play as long as they were made, at their own
    /// pitch: bent to the new speed they were 50 ms of sound an octave
    /// off. `None` while the queue fits the speed; run out with the
    /// queue still not fitting, the console isn't stretching after all.
    leftover: Option<f64>,
    /// Follows [`super::LOW_LATENCY_SOLO`] (set by [`Stream::low_latency`]).
    low_latency: bool,
    /// The gate that pauses the session's sim on purpose
    /// ([`Stream::held_by`]): while it is shut the queue stays where it
    /// is, so the sound stops and goes on from there, instead of
    /// draining into a gap that [`super::Edges`] fills.
    hold: Option<Arc<crate::PauseGate>>,
    /// A seek in flight ([`Stream::dropped_while`]): what is queued
    /// belongs to the position being left, so it goes, and the sound
    /// stays stopped until the landing's own has queued up.
    seeking: Option<Box<dyn Fn() -> bool + Send>>,
    /// Stopped by a seek and not yet refilled: held, so nothing plays on
    /// in the gap (see [`super::Source::held`]).
    reopening: bool,
    /// Counts the speed changes the host asked for
    /// ([`Stream::speed_set_by`]), and the count last seen.
    speed_epoch: Option<Arc<std::sync::atomic::AtomicU32>>,
    seen_epoch: u32,
    scratch: Vec<i16>,
}

impl Stream {
    pub fn new(
        pull: sango_match::AudioOut,
        expected_fps: f32,
        fps_target: impl Fn() -> f32 + Send + 'static,
        out_rate: u32,
    ) -> Self {
        Self {
            pull: super::Resampler::new(pull),
            expected_fps,
            fps_target: Box::new(fps_target),
            out_rate: if out_rate == 0 { 48000 } else { out_rate },
            priming: true,
            last_target: f64::INFINITY,
            starved_fills: 0,
            stretch: sango_match::stretch::Stretcher::new(if out_rate == 0 { 48000 } else { out_rate }),
            stretching: false,
            off_secs: 0.0,
            leftover: None,
            low_latency: false,
            hold: None,
            seeking: None,
            reopening: false,
            speed_epoch: None,
            seen_epoch: 0,
            scratch: Vec::new(),
        }
    }

    /// Stop with `gate`: a replay's pause (the button, a scrub, a seek's
    /// chase, the end) pauses the sound with the picture.
    pub fn held_by(mut self, gate: Arc<crate::PauseGate>) -> Self {
        self.hold = Some(gate);
        self
    }

    /// Stop for good while `seeking` says a seek is in flight: the
    /// queue is dropped (it is the sound of where playback was), and
    /// the sound starts again, at once and at speed, from the landing.
    /// Before, a seek let the queue run dry under the chase, the gap
    /// filler played the last notes on, and the chase's wait read as a
    /// slow pace: the music warped.
    pub fn dropped_while(mut self, seeking: impl Fn() -> bool + Send + 'static) -> Self {
        self.seeking = Some(Box::new(seeking));
        self
    }

    /// Take a speed change the host asked for (`epoch` counts them) at
    /// once: a kept pitch engages on the fill that sees it, instead of
    /// waiting out [`STRETCH_AFTER_SECS`], which is for dips in the pace
    /// nobody asked for.
    pub fn speed_set_by(mut self, epoch: Arc<std::sync::atomic::AtomicU32>) -> Self {
        self.seen_epoch = epoch.load(Ordering::Relaxed);
        self.speed_epoch = Some(epoch);
        self
    }

    /// Let the host's low-latency sound setting halve this stream's
    /// queue: single player and training, where nothing is rolled back.
    pub fn low_latency(mut self) -> Self {
        self.low_latency = true;
        self
    }

    /// A `fps_target` closure over an `f32`-bits atomic — the shape most
    /// hosts publish their pacing through.
    pub fn fps_from_bits(bits: Arc<std::sync::atomic::AtomicU32>) -> impl Fn() -> f32 + Send + 'static {
        move || f32::from_bits(bits.load(Ordering::Relaxed))
    }
}

impl super::Source for Stream {
    fn take_sustain(&mut self) -> Option<Box<dyn sango_match::audio::Sustain>> {
        self.pull.take_sustain()
    }
    fn held(&self) -> bool {
        self.reopening || self.hold.as_ref().is_some_and(|g| g.paused())
    }
    fn fill(&mut self, buf: &mut [[i16; super::NUM_CHANNELS]]) -> usize {
        let frame_count = buf.len();
        let pull = &mut self.pull;

        // Before the pace: a speed change publishes its count last, so
        // the pace read after it is the new one.
        let epoch_now = self.speed_epoch.as_ref().map(|e| e.load(Ordering::Acquire));

        let mut fps_target = (self.fps_target)();
        if fps_target <= 0.0 {
            fps_target = self.expected_fps;
        }

        // The console's production rate can change at runtime (BN4+
        // flip from 32768 to 65536 Hz after boot), so it is re-read
        // every fill.
        let source_rate = pull.sample_rate();

        // The faux clock: production scales with the sim's pace, so a
        // throttled sim stretches playback by the same ratio instead of
        // starving it (and a fast-forwarded one compresses).
        //
        // Native over target, *not* the other way round: at twice the
        // console's framerate it emits twice the audio per wall-clock
        // second, so what it produced in a second now has to play in
        // half of one and the ratio falls. It scales the resampler's
        // destination rate directly, so inverting it would make a
        // fast-forward play *slower* rather than faster.
        //
        // Arithmetic on the console's own frame clock rather than a
        // question for the console: production per frame is fixed, and
        // both terms are already here. Asking meant a lock-guarded read
        // per fill, with a cached answer for the fills that missed —
        // and a fast-forwarded drive loop holds the console for most of
        // wall time, so those were exactly the fills a speed change
        // landed on.
        let mut faux_clock = self.expected_fps as f64 / fps_target as f64;
        if !faux_clock.is_finite() || faux_clock <= 0.0 {
            faux_clock = 1.0;
        }

        // The console's sound chip takes a moderate speed on itself: the
        // ticks from here on are made as long as they last. What is
        // queued now was made for the speed of its own ticks, and only
        // the difference is left to do here.
        let keep_pitch = super::KEEP_PITCH.load(Ordering::Relaxed);
        let game_speed = 1.0 / faux_clock;
        pull.set_speed(if keep_pitch { game_speed } else { 0.0 });
        let by_chip = keep_pitch && pull.can_stretch() && sango_match::audio::STRETCH_SPEEDS.contains(&game_speed);
        let made = pull.stretch();
        faux_clock /= made;
        if epoch_now.is_some_and(|now| now != self.seen_epoch) {
            self.leftover = None;
        }
        let fits = if by_chip { faux_clock } else { made };
        if (fits - 1.0).abs() <= LEFTOVER_OFF {
            if self.leftover.take().is_some() {
                // A speed the stretcher does has already lasted.
                self.off_secs = STRETCH_AFTER_SECS;
            }
        } else {
            // The tick under way and the one planned are as before too.
            let ticks = 2.0 * made * source_rate / self.expected_fps as f64;
            let left = *self
                .leftover
                .get_or_insert_with(|| pull.source_available() as f64 + ticks);
            if left > 0.0 {
                faux_clock = 1.0;
            } else {
                self.off_secs = STRETCH_AFTER_SECS;
            }
        }

        // The faux clock folds into the target too: consumption scales
        // by 1/faux_clock, so this is what keeps the queue's depth *in
        // fills* — the margin that actually rides out jitter — constant
        // at every speed (~4.7 fills at 512-frame fills), instead of
        // fast-forward thinning it toward a short fill per trough.
        // Stretch (keep the pitch) while the speed is off native, with
        // wide hysteresis: on past 5%, off only back within 1%. Entering
        // drops a few ms and deepens the queue (a short gap while it
        // refills), so it must not flip on a wobble: a live viewer's
        // speed is exactly native once it has caught up (its trim has a
        // deadband), and a catch-up after a join or a hitch goes up to
        // 25% and back once, so it stretches once, start to end, rather
        // than bending the pitch the whole way.
        let speed = 1.0 / faux_clock;
        let off = (speed - 1.0).abs();
        if let Some(now) = epoch_now {
            if now != self.seen_epoch {
                // Asked for: no waiting to see whether it lasts.
                self.seen_epoch = now;
                if !by_chip {
                    self.off_secs = STRETCH_AFTER_SECS;
                }
            }
        }
        let want = keep_pitch
            && if self.stretching { off > 0.01 } else { off > 0.05 };
        let stretch = if want && !self.stretching {
            self.off_secs += frame_count as f64 / self.out_rate as f64;
            self.off_secs >= STRETCH_AFTER_SECS
        } else {
            self.off_secs = 0.0;
            want
        };
        let leaving_stretch = self.stretching && !stretch;
        if stretch != self.stretching {
            self.stretch.reset();
            self.stretching = stretch;
            super::glitches::count(&super::glitches::STRETCH_SWITCHES, 1);
            super::glitches::count(&super::glitches::SPLICES, 1);
        }
        let base = if self.low_latency && super::LOW_LATENCY_SOLO.load(Ordering::Relaxed) {
            AUDIO_LOW_TARGET_QUEUED_SECS
        } else {
            AUDIO_TARGET_QUEUED_SECS
        };
        let target = source_rate * base / faux_clock;
        // The stretcher reads ahead of what it plays (two crossfades and
        // its search window before the first one), more than a slowed
        // target holds: at 0.5x the queue never reached it and the
        // stream re-primed forever, silent.
        let target = if self.stretching {
            target.max(source_rate * STRETCH_QUEUED_SECS)
        } else {
            target
        };
        // A speed-up moves the target out from under the queue in one
        // step, and the servo's authority would take seconds to deepen
        // it — riding thin (short fills, dropped audio) the whole way.
        // Re-prime instead: one clean gap on the edge the user just
        // caused, then a queue at full depth. A slow-down needs nothing;
        // the discard cap sheds the surplus in one skip.
        if target > self.last_target * 1.5 {
            self.priming = true;
        }
        self.last_target = target;

        let mut queued = pull.source_available() as f64;

        let discard_factor = if leaving_stretch {
            LEAVE_STRETCH_DISCARD_FACTOR
        } else {
            AUDIO_DISCARD_FACTOR
        };
        if queued > target * discard_factor {
            // Producer-burst backlog (seek chase, perspective swap,
            // device-stall catch-up): skip the oldest samples in one go
            // rather than carrying seconds of extra latency.
            pull.discard_source((queued - target) as usize);
            super::glitches::count(&super::glitches::SKIPS, 1);
            super::glitches::count(&super::glitches::SPLICES, 1);
            queued = target;
            self.stretch.reset();
        }

        if self.seeking.as_ref().is_some_and(|s| s()) {
            // Seeking: what is queued is where playback was. The landing
            // re-primes, held, so it opens on a full queue and nothing
            // plays on meanwhile.
            pull.discard_all();
            self.stretch.reset();
            self.leftover = None;
            self.priming = true;
            self.reopening = true;
            return 0;
        }

        if self.hold.as_ref().is_some_and(|g| g.paused()) {
            // Paused: keep the queue for the unpause. Whatever the sim
            // still makes meanwhile (a step, a seek's chase) leaves the
            // newest of it, what leads into the frame shown.
            if queued > target {
                pull.discard_source((queued - target) as usize);
            }
            return 0;
        }

        // Re-prime across stalls: hold silence until the queue is back
        // at target, instead of riding near-empty at the servo's slow
        // refill.
        if self.priming {
            if queued < target {
                self.stretch.reset();
                super::glitches::count(&super::glitches::SILENT_FILLS, 1);
                return 0;
            }
            self.priming = false;
            self.reopening = false;
        }

        // Servo: nudge the claimed source rate so the queue level
        // converges on the target. Claiming the source faster than it is
        // makes each output frame consume more of it (drains); slower,
        // less (refills).
        let trim = AUDIO_MAX_TRIM * ((queued - target) / target).clamp(-1.0, 1.0);
        // The faux clock folds into the destination claim: a
        // fast-forwarded sim asks for fewer device frames per second of
        // production, which plays it back faster (and higher). Pitch is
        // the artifact; continuity is what it buys.
        let linear_buf: &mut [i16] = bytemuck::cast_slice_mut(buf);
        let delivered = if self.stretching {
            // Resample at the music's own pitch, then stretch to the
            // speed: the same source consumed per device frame as the
            // pitched path, so the servo above steers it unchanged.
            while self.stretch.available() < frame_count {
                let need = self.stretch.needed(speed);
                if need > 0 {
                    pull.process(source_rate * (1.0 + trim), self.out_rate as f64, need);
                    let got = pull.available().min(need);
                    self.scratch.resize(got * super::NUM_CHANNELS, 0);
                    pull.read(&mut self.scratch, got);
                    self.stretch.push(&self.scratch);
                    if got < need {
                        break;
                    }
                }
                if !self.stretch.hop(speed) {
                    break;
                }
            }
            self.stretch
                .read(&mut linear_buf[..frame_count * super::NUM_CHANNELS], frame_count)
        } else {
            pull.process(
                source_rate * (1.0 + trim),
                self.out_rate as f64 * faux_clock,
                frame_count,
            );
            let delivered = pull.available().min(frame_count);
            pull.read(&mut linear_buf[..delivered * super::NUM_CHANNELS], delivered);
            delivered
        };

        if let Some(left) = self.leftover.as_mut() {
            *left -= delivered as f64 * source_rate / self.out_rate as f64;
        }

        // A fill with nothing at all to give AND nothing queued is the
        // stall signature — and the moment an artifact was unavoidable
        // anyway. Latch priming so recovery is one clean gap instead of
        // seconds of jitter-trough crackle at a near-empty queue.
        // (Nothing at all, not merely short: re-priming answers with a
        // whole target's worth of silence, which is a fine trade
        // against a stalled sim and a terrible one against a fill that
        // came up a few frames light. And only with the queue empty
        // too — a short fill with a backlog sitting behind it is a
        // delivery blip, and answering that with a whole target of
        // silence would make it far worse than it was.)
        let was_priming = self.priming;
        if delivered < frame_count {
            super::glitches::count(&super::glitches::SHORT_FILLS, 1);
            super::glitches::count(&super::glitches::MISSING_FRAMES, (frame_count - delivered) as u32);
        }
        if delivered == 0 && queued < target {
            self.priming = true;
        }
        // Sustained partial starvation: a sim that can't hold its
        // published pace (DS-class load) produces slightly less than
        // every fill consumes, so fills come up a few frames short —
        // never empty, so the stall latch above never fires — and the
        // host splices a sliver of silence into every one, indefinitely.
        // A few of those in a row with the queue genuinely low is that
        // signature; concede and re-prime, trading continuous per-fill
        // crackle for one clean gap per drain cycle. This is the one
        // shortfall the ring cannot fix: the audio was never produced,
        // so there is nothing anywhere to reach for.
        if delivered < frame_count && queued < target {
            self.starved_fills += 1;
            if self.starved_fills >= STARVED_FILLS_TO_REPRIME {
                self.priming = true;
            }
        } else {
            self.starved_fills = 0;
        }
        if self.priming {
            self.starved_fills = 0;
            if !was_priming {
                super::glitches::count(&super::glitches::REPRIMES, 1);
            }
        }
        delivered
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Source, NUM_CHANNELS};
    use super::*;

    const RATE: f64 = 32768.0;
    const OUT_RATE: u32 = 48000;
    const FILL: usize = 512;

    /// The producing end of a session's ring, driven by hand: the same
    /// job the simulation's pump does, including the rollback debt.
    struct Feed {
        into: sango_match::AudioIn,
        /// Production is fractional per fill; frames are not.
        carry: f64,
        /// Regeneration still owed after a revoke — what the listener
        /// already heard and must not hear twice.
        debt: u64,
        mark: u64,
    }

    impl Feed {
        fn push(&mut self, frames: f64) {
            self.carry += frames;
            let n = self.carry as usize;
            self.carry -= n as f64;
            let paid = self.debt.min(n as u64) as usize;
            self.debt -= paid as u64;
            self.into.push(&vec![1i16; (n - paid) * NUM_CHANNELS]);
        }

        /// Snapshot the ring, as the engine does before speculating.
        fn mark(&mut self) {
            self.mark = self.into.produced();
        }

        /// Roll back to the mark, as a mispredict does.
        fn revoke(&mut self) {
            self.debt += self.into.revoke_to(self.mark);
        }
    }

    /// One run's observations: the queue level the servo saw on each
    /// fill (in source frames — the audio latency), which fills the
    /// queues could not cover, and which of those were partial — some
    /// frames delivered, the rest spliced silence, the ugliest artifact
    /// a fill can produce.
    struct Run {
        queued: Vec<f64>,
        short: Vec<usize>,
        partial: Vec<usize>,
    }

    /// GBA fps: what an unthrottled host publishes, and the pace a
    /// console's production is measured against.
    const NATIVE_FPS: f64 = 59.7275;

    /// Drive `fills` device callbacks against a console producing in
    /// real time. `fps` is what the host publishes as its pacing target
    /// on each fill (the console's production follows it, since the
    /// drive loop hits its target); `deliver` decides *when* that
    /// production reaches the ring.
    fn run(fills: usize, fps: impl Fn(usize) -> f64, mut deliver: impl FnMut(usize, f64, &mut Feed)) -> Run {
        let (mut into, out) = super::super::ring();
        into.set_sample_rate(RATE);
        let mut feed = Feed {
            into,
            carry: 0.0,
            debt: 0,
            mark: 0,
        };
        feed.push(RATE * AUDIO_TARGET_QUEUED_SECS);
        let published = Arc::new(std::sync::atomic::AtomicU32::new((NATIVE_FPS as f32).to_bits()));
        let mut stream = Stream::new(
            out,
            NATIVE_FPS as f32,
            Stream::fps_from_bits(published.clone()),
            OUT_RATE,
        );

        let secs_per_fill = FILL as f64 / OUT_RATE as f64;
        let mut buf = vec![[0i16; NUM_CHANNELS]; FILL];
        let mut run = Run {
            queued: Vec::new(),
            short: Vec::new(),
            partial: Vec::new(),
        };
        for i in 0..fills {
            let fps = fps(i);
            published.store((fps as f32).to_bits(), Ordering::Relaxed);
            // A sim paced at `fps` produces that fraction of a native
            // second's audio per second of wall clock.
            deliver(i, RATE * secs_per_fill * fps / NATIVE_FPS, &mut feed);
            // The unresampled backlog: the audio latency, and the level
            // the servo steers. Sampled where the servo itself sees it —
            // before this fill consumes — since after would read a
            // fill's worth low and make a settled queue look starved.
            run.queued.push(stream.pull.source_available() as f64);
            let delivered = stream.fill(&mut buf);
            if delivered < FILL {
                run.short.push(i);
            }
            if 0 < delivered && delivered < FILL {
                run.partial.push(i);
            }
        }
        run
    }

    fn native(_: usize) -> f64 {
        NATIVE_FPS
    }

    /// The plain case: everything the console produced lands in the ring
    /// on the tick that produced it.
    fn promptly(_: usize, produced: f64, feed: &mut Feed) {
        feed.push(produced);
    }

    /// The servo holds the queue at its target. Resampling the whole
    /// source queue per fill instead of just the fill's worth used to
    /// move the backlog downstream of the level the servo measures: the
    /// trim then sat pinned at full authority against a level it could
    /// not move, latency crept up by ~4 ms per second, and once the
    /// resampled side hit its cap every fill shed the oldest samples it
    /// held — continuous, audible skipping.
    #[test]
    fn the_queue_settles_at_the_target_instead_of_creeping() {
        let run = run(6000, native, promptly);
        assert!(
            run.short.is_empty(),
            "fills went short at steady state: {:?}",
            run.short
        );
        assert_settled(&run, 0.8, 1.25);
    }

    /// The queue stays inside `[lo, hi]` multiples of the target once
    /// settled — it neither creeps upward (latency, then shedding) nor
    /// walks down toward the underruns that latch re-priming.
    fn assert_settled(run: &Run, lo: f64, hi: f64) {
        let target = RATE * AUDIO_TARGET_QUEUED_SECS;
        let settled = &run.queued[run.queued.len() / 2..];
        let low = settled.iter().copied().fold(f64::MAX, f64::min);
        let high = settled.iter().copied().fold(f64::MIN, f64::max);
        assert!(
            low > target * lo && high < target * hi,
            "queue ranged {low:.0}..{high:.0} source frames, target {target:.0}"
        );
    }

    /// A real rollback across the ring: the speculative span is pushed
    /// early, then taken back and regenerated. What the stream has
    /// already played cannot be unplayed, so the regeneration of it is
    /// swallowed; what it has not reached is simply un-published. Either
    /// way the stream has to ride the swing out of its queue — no
    /// shortfall (which latches re-priming, and that is a ~50 ms
    /// silence) and no discard-cap skip.
    #[test]
    fn a_rollback_does_not_break_the_stream() {
        let run = run(6000, native, |i, produced, feed| match i % 40 {
            // This tick's settled audio, then a snapshot, then four
            // fills' worth of speculation past it.
            19 => {
                feed.push(produced);
                feed.mark();
                feed.push(produced * 4.0);
            }
            // Already spoken for by the speculation above.
            20..=22 => {}
            // The mispredict: take the speculation back and re-simulate
            // the same four ticks.
            23 => {
                feed.revoke();
                feed.push(produced * 4.0);
            }
            _ => feed.push(produced),
        });
        assert!(run.short.is_empty(), "a rollback starved fills: {:?}", run.short);
        // Absorbed, not shed: the queue swings with the burst but never
        // reaches the cap, which would be an audible skip.
        assert_settled(&run, 0.4, AUDIO_DISCARD_FACTOR);
    }

    /// Fast-forward is a step change in how fast the console produces
    /// AND how fast the device consumes source. The faux clock carries
    /// both through: the queue deepens to the scaled target (one
    /// re-prime gap on the edge — the moment the user pressed the
    /// button), then rides there without piling into the discard cap.
    /// Slowed playback with the pitch kept still plays: the stretcher
    /// reads further ahead than a slowed target holds.
    #[test]
    fn slow_motion_keeps_playing() {
        // A slowed drive loop ticks every three fills or so: lumps.
        let run = run(
            600,
            |_| NATIVE_FPS * 0.5,
            |i, produced, feed| {
                if i % 3 == 2 {
                    feed.push(3.0 * produced);
                }
            },
        );
        let short = run.short.iter().filter(|&&i| i >= 200).count();
        assert!(short < 10, "{short} of 400 settled fills came up short");
    }

    /// One slow tick dips the measured pace for a fraction of a second
    /// and the pacer makes it up at once. Engaging the stretcher on that
    /// went silent to re-prime and left the queue at the stretch depth,
    /// ~30 ms of extra latency for ~10 s, after every stutter.
    #[test]
    fn a_stutter_does_not_engage_the_stretcher() {
        let dip = |i: usize| if (1000..1020).contains(&i) { NATIVE_FPS * 0.9 } else { NATIVE_FPS };
        let run = run(3000, dip, promptly);
        assert!(
            run.short.is_empty(),
            "the stutter cost silent fills: {:?}",
            run.short
        );
        assert_settled(&run, 0.8, 1.25);
        let target = RATE * AUDIO_TARGET_QUEUED_SECS;
        let after = run.queued[1020..1100].iter().copied().fold(f64::MIN, f64::max);
        assert!(after < target * 1.25, "queue rose to {after:.0} after the stutter, target {target:.0}");
    }

    #[test]
    fn fast_forward_lands_without_a_flood() {
        // 4x from fill 1000 on, production following.
        let speed = |i: usize| if i < 1000 { NATIVE_FPS } else { NATIVE_FPS * 4.0 };
        let run = run(3000, speed, promptly);
        // The target scales with speed, holding the queue's depth in
        // fills constant.
        let target = RATE * AUDIO_TARGET_QUEUED_SECS * 4.0;

        // The only silence is the re-prime right at the edge, while the
        // deeper queue builds.
        assert!(
            run.short.iter().all(|&i| (1000..1040).contains(&i)),
            "fills went short outside the flip's re-prime: {:?}",
            run.short
        );
        let settled = &run.queued[1100..];
        let low = settled.iter().copied().fold(f64::MAX, f64::min);
        let peak = settled.iter().copied().fold(0.0, f64::max);
        assert!(
            low > target * 0.6 && peak < target * 1.5,
            "queue ranged {low:.0}..{peak:.0} source frames at 4x, target {target:.0}"
        );
        assert!(
            peak < target * AUDIO_DISCARD_FACTOR,
            "queue piled up to {peak:.0} source frames, past a discard cap of {:.0}",
            target * AUDIO_DISCARD_FACTOR
        );
    }

    /// A sim that can't hold its published pace — DS-class load — makes
    /// every fill a little, never nothing, so the total-stall latch
    /// can't see it: before the starvation latch, this scenario spliced
    /// a sliver of silence into every single settled fill (5799 of
    /// 5800), indefinitely. The deficit can't be conjured away — this is
    /// the one shortfall the ring cannot carry, because the audio was
    /// never produced — so what the latch buys is where it lands: whole
    /// clean gaps (re-prime silences) between runs of full fills, with
    /// partial fills bounded by the trigger window.
    #[test]
    fn sustained_overload_concedes_clean_gaps_not_per_fill_crackle() {
        let run = run(6000, native, |_, produced, feed| {
            // 8% short of the published pace, forever.
            feed.push(produced * 0.92);
        });
        let settled: Vec<usize> = run.short.iter().copied().filter(|&i| i >= 200).collect();
        assert!(!settled.is_empty(), "an 8% deficit must still cost something");
        // Most fills play complete audio…
        assert!(
            settled.len() * 4 < 5800,
            "starvation ate {} of 5800 settled fills",
            settled.len()
        );
        // …and the incomplete ones are re-prime silence, not splices:
        // partial fills appear only as the latch's trigger runs.
        let mut longest = 0usize;
        let mut current = 0usize;
        let mut prev = None::<usize>;
        for &i in run.partial.iter().filter(|&&i| i >= 200) {
            current = if prev == Some(i - 1) { current + 1 } else { 1 };
            longest = longest.max(current);
            prev = Some(i);
        }
        assert!(
            longest <= STARVED_FILLS_TO_REPRIME as usize,
            "a run of {longest} partial fills — the starvation latch should have conceded"
        );
    }

    /// The regression that motivated the playback-seconds target: sized
    /// in source seconds, the queue at 4x held barely more than one
    /// fill's consumption, so production arriving even a couple of
    /// fills late — a drive thread losing the race with the callback,
    /// far likelier at 4x — went short on every trough, and
    /// fast-forward audibly dropped audio. With the depth in fills held
    /// constant, delivery lag rides out of the queue.
    #[test]
    fn fast_forward_survives_lumpy_delivery() {
        // Steady 4x; three fills' production lands at once, at the END
        // of each three-fill cycle — two dry fills lead every lump.
        let run = run(
            4000,
            |_| NATIVE_FPS * 4.0,
            |i, produced, feed| {
                if i % 3 == 2 {
                    feed.push(3.0 * produced);
                }
            },
        );
        // Construction primes across the first lumps; after that, no
        // fill goes short.
        assert!(
            run.short.iter().all(|&i| i < 100),
            "lumpy 4x delivery starved fills: {:?}",
            &run.short.iter().filter(|&&i| i >= 100).collect::<Vec<_>>()
        );
    }

    /// A seek stops the sound outright: the old position's queue goes,
    /// the stream stays held (nothing plays on in the gap) until the
    /// landing's sound has queued to target, then plays it in full.
    #[test]
    fn a_seek_drops_the_queue_and_resumes_clean() {
        let (mut into, out) = super::super::ring();
        into.set_sample_rate(RATE);
        let seeking = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut stream = Stream::new(out, NATIVE_FPS as f32, || NATIVE_FPS as f32, OUT_RATE).dropped_while({
            let seeking = seeking.clone();
            move || seeking.load(Ordering::Relaxed)
        });
        let per_fill = (RATE * FILL as f64 / OUT_RATE as f64) as usize + 1;
        let mut buf = vec![[0i16; NUM_CHANNELS]; FILL];
        into.push(&vec![100i16; (RATE * AUDIO_TARGET_QUEUED_SECS) as usize * NUM_CHANNELS]);
        for _ in 0..20 {
            into.push(&vec![100i16; per_fill * NUM_CHANNELS]);
            assert_eq!(stream.fill(&mut buf), FILL);
            assert!(!stream.held());
        }
        // The chase: the old queue is dropped, and the sound is held.
        seeking.store(true, Ordering::Relaxed);
        assert_eq!(stream.fill(&mut buf), 0);
        assert!(stream.held());
        assert_eq!(stream.pull.source_available(), 0);
        // Landed: held while the landing's sound queues up...
        seeking.store(false, Ordering::Relaxed);
        let mut held_fills = 0;
        loop {
            into.push(&vec![1000i16; per_fill * NUM_CHANNELS]);
            let n = stream.fill(&mut buf);
            if n > 0 {
                // The first sound after the landing is the landing's.
                assert!(buf[..n].iter().all(|f| f[0] > 500), "{:?}", &buf[..4]);
                break;
            }
            assert!(stream.held());
            held_fills += 1;
            assert!(held_fills < 10);
        }
        // ...then whole fills of it, and nothing from before the seek.
        assert!(!stream.held());
        for _ in 0..20 {
            into.push(&vec![1000i16; per_fill * NUM_CHANNELS]);
            assert_eq!(stream.fill(&mut buf), FILL);
            assert!(buf.iter().all(|f| f[0] > 500));
        }
    }

    /// A console that stretches its own sound (as [`sango_match`]'s pump
    /// has it do) keeps the pitch of a match a little off its speed, with
    /// no gaps, no steps, and the queue where it belongs.
    #[test]
    fn a_console_stretching_its_sound_keeps_the_pitch() {
        for speed in [0.5, 0.6, 0.952, 0.97, 0.99, 1.0, 1.01, 1.03, 1.25] {
            let (mut into, out) = super::super::ring();
            into.set_sample_rate(RATE);
            into.set_can_stretch(true);
            let fps = NATIVE_FPS * speed;
            let mut stream = Stream::new(out, NATIVE_FPS as f32, move || fps as f32, OUT_RATE);
            let (mut made, mut ticks) = (0.0f64, 0u64);
            let mut played = Vec::new();
            let mut buf = vec![[0i16; NUM_CHANNELS]; FILL];
            for i in 0..3_000 {
                let now = i as f64 * FILL as f64 / OUT_RATE as f64;
                while (ticks as f64) < now * fps {
                    ticks += 1;
                    let stretch = 1.0 / into.speed();
                    let until = made + RATE / NATIVE_FPS * stretch;
                    let tick: Vec<i16> = (made as u64..until as u64)
                        .flat_map(|n| [((n as f64 * 440.0 * std::f64::consts::TAU / RATE).sin() * 10_000.0) as i16; NUM_CHANNELS])
                        .collect();
                    into.push_stretched(&tick, stretch);
                    made = until;
                }
                let queued = stream.pull.source_available() as f64 / RATE;
                let got = stream.fill(&mut buf);
                if i >= 100 {
                    assert_eq!(got, FILL, "speed {speed}: fill {i} came up short");
                    assert!((0.02..0.09).contains(&queued), "speed {speed}: {queued} s queued at fill {i}");
                    assert!(!stream.stretching);
                    played.extend(buf[..got].iter().map(|f| f[0]));
                }
            }
            let ups = played.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
            let hz = ups as f64 * OUT_RATE as f64 / played.len() as f64;
            let cents = 1200.0 * (hz / 440.0).log2();
            assert!(cents.abs() < 5.0, "speed {speed}: {cents:.1} cents off");
            let own = (10_000.0 * 440.0 * std::f64::consts::TAU / OUT_RATE as f64) as i32;
            let step = played.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
            assert!(step < own * 5 / 4, "speed {speed}: a {step} step, the tone's own is {own}");
        }
    }

    /// Seeking and pausing at half speed: the sound comes back with the
    /// landing's (whose first tick the console makes at its own length)
    /// and after the pause, whole and at its own pitch.
    #[test]
    fn half_speed_survives_a_seek_and_a_pause() {
        let (mut into, out) = super::super::ring();
        into.set_sample_rate(RATE);
        into.set_can_stretch(true);
        let seeking = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let gate = Arc::new(crate::PauseGate::new(false));
        let mut stream = Stream::new(out, NATIVE_FPS as f32, || NATIVE_FPS as f32 * 0.5, OUT_RATE)
            .held_by(gate.clone())
            .dropped_while({
                let seeking = seeking.clone();
                move || seeking.load(Ordering::Relaxed)
            });
        let (mut made, mut due, mut plan) = (0.0f64, 0.0f64, 1.0f64);
        let mut buf = vec![[0i16; NUM_CHANNELS]; FILL];
        let mut played: Vec<i16> = Vec::new();
        for i in 0..600 {
            seeking.store((200..210).contains(&i), Ordering::Relaxed);
            gate.set((400..450).contains(&i));
            if i == 200 {
                plan = 1.0;
            }
            if !(200..210).contains(&i) && !gate.paused() {
                due += FILL as f64 / OUT_RATE as f64 * NATIVE_FPS * 0.5;
            }
            while due >= 1.0 {
                due -= 1.0;
                let until = made + RATE / NATIVE_FPS * plan;
                let tick: Vec<i16> = (made as u64..until as u64)
                    .flat_map(|n| [((n as f64 * 440.0 * std::f64::consts::TAU / RATE).sin() * 10_000.0) as i16; NUM_CHANNELS])
                    .collect();
                into.push_stretched(&tick, plan);
                made = until;
                plan = 1.0 / into.speed();
            }
            let got = stream.fill(&mut buf);
            assert!(!stream.stretching, "fill {i}");
            match i {
                20..200 | 220..400 | 450.. => assert_eq!(got, FILL, "fill {i} came up short"),
                200..210 | 400..450 => assert_eq!(got, 0, "fill {i}"),
                _ => {}
            }
            if i == 220 || i == 450 {
                played.clear();
            }
            played.extend(buf[..got].iter().map(|f| f[0]));
            if i == 399 || i == 599 {
                let ups = played.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
                let hz = ups as f64 * OUT_RATE as f64 / played.len() as f64;
                assert!((hz / 440.0 - 1.0).abs() < 0.01, "{hz} Hz by fill {i}");
            }
        }
    }

    /// Changing a replay's speed never bends the pitch: what is queued
    /// for the old speed plays out as it was made, whichever of the
    /// console's chip and the stretcher keeps the pitch before and after.
    /// The same goes for a console that says it can stretch and doesn't.
    #[test]
    fn a_speed_change_does_not_bend_what_is_queued() {
        for stretches in [true, false] {
            for speeds in [[1.0, 0.5, 1.0], [2.0, 0.5, 2.0], [0.5, 1.0, 0.5], [0.5, 2.0, 0.5], [0.5, 4.0, 1.0]] {
                let (mut into, out) = super::super::ring();
                into.set_sample_rate(RATE);
                into.set_can_stretch(true);
                let published = Arc::new(std::sync::atomic::AtomicU32::new(0));
                let epoch = Arc::new(std::sync::atomic::AtomicU32::new(0));
                let mut stream = Stream::new(out, NATIVE_FPS as f32, Stream::fps_from_bits(published.clone()), OUT_RATE)
                    .speed_set_by(epoch.clone());
                let (mut made, mut due, mut plan) = (0.0f64, 0.0f64, 1.0f64);
                let mut played: Vec<i16> = Vec::new();
                let mut silent = 0;
                let mut buf = vec![[0i16; NUM_CHANNELS]; FILL];
                for i in 0..600 {
                    let speed = speeds[i / 200];
                    if i % 200 == 0 {
                        published.store(((NATIVE_FPS * speed) as f32).to_bits(), Ordering::Relaxed);
                        epoch.fetch_add(1, Ordering::Release);
                    }
                    due += FILL as f64 / OUT_RATE as f64 * NATIVE_FPS * speed;
                    while due >= 1.0 {
                        due -= 1.0;
                        let until = made + RATE / NATIVE_FPS * plan;
                        let tick: Vec<i16> = (made as u64..until as u64)
                            .flat_map(|n| {
                                [((n as f64 * 440.0 * std::f64::consts::TAU / RATE).sin() * 10_000.0) as i16; NUM_CHANNELS]
                            })
                            .collect();
                        into.push_stretched(&tick, plan);
                        made = until;
                        // As the pump does: settled a tick ahead.
                        let asked = into.speed();
                        plan = if stretches && sango_match::audio::STRETCH_SPEEDS.contains(&asked) {
                            1.0 / asked
                        } else {
                            1.0
                        };
                    }
                    let got = stream.fill(&mut buf);
                    if i >= 20 {
                        silent += FILL - got;
                        played.extend(buf[..got].iter().map(|f| f[0]));
                    }
                }
                let what = format!("speeds {speeds:?}, stretches {stretches}");
                // A wave of the tone is 109 frames: no run of ten is off.
                let ups: Vec<usize> = (1..played.len()).filter(|&i| played[i - 1] < 0 && played[i] >= 0).collect();
                let own = OUT_RATE as f64 / 440.0 * 10.0;
                for w in ups.windows(11) {
                    let len = (w[10] - w[0]) as f64;
                    assert!((len / own - 1.0).abs() < 0.12, "{what}: ten waves in {len} frames at {}", w[0]);
                }
                let silent = silent as f64 / OUT_RATE as f64;
                println!("{what}: {silent:.3} s silent");
                assert!(silent < 0.25, "{what}: {silent} s of silence");
            }
        }
    }

    /// A speed change the host asked for keeps the pitch from the fill
    /// that sees it; the same change unasked (a dip in the pace) waits
    /// to see whether it lasts.
    #[test]
    fn an_asked_speed_change_stretches_at_once() {
        for asked in [true, false] {
            let (mut into, out) = super::super::ring();
            into.set_sample_rate(RATE);
            let published = Arc::new(std::sync::atomic::AtomicU32::new((NATIVE_FPS as f32).to_bits()));
            let epoch = Arc::new(std::sync::atomic::AtomicU32::new(0));
            let mut stream = Stream::new(out, NATIVE_FPS as f32, Stream::fps_from_bits(published.clone()), OUT_RATE)
                .speed_set_by(epoch.clone());
            let mut buf = vec![[0i16; NUM_CHANNELS]; FILL];
            for _ in 0..20 {
                into.push(&vec![100i16; 2 * FILL * NUM_CHANNELS]);
                stream.fill(&mut buf);
            }
            assert!(!stream.stretching);
            published.store(((NATIVE_FPS * 2.0) as f32).to_bits(), Ordering::Relaxed);
            if asked {
                epoch.fetch_add(1, Ordering::Relaxed);
            }
            into.push(&vec![100i16; 2 * FILL * NUM_CHANNELS]);
            stream.fill(&mut buf);
            assert_eq!(stream.stretching, asked);
        }
    }
}
