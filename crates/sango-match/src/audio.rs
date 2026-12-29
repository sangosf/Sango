//! Where a console's sound comes out: the ring the simulation pushes
//! into and a host's sound callback pulls from.
//!
//! A console's audio has to cross from the thread turning the
//! simulation's crank to the thread the device's callback runs on, and
//! the crossing is the whole problem. Reaching *into* a console means
//! taking the lock its simulation ticks under — where a tick is a
//! console (or two) emulating a whole frame and a rollback puts a
//! multi-megabyte restore in front of that — so a callback can only try
//! the lock and give up. Under real load it gives up essentially every
//! time: a saturated drive loop holds that lock for almost all of wall
//! time, which is exactly when there is the most audio to play. Whole
//! seconds of production sit unreachable and the device gets silence.
//!
//! So the direction inverts. The simulation pushes what each tick
//! produced into [`channel`]'s ring — it is already holding the console,
//! so the push is free — and the callback reads the other end without
//! reaching for a console at all. What the callback can play is whatever
//! has crossed, which is everything the sim produced up to the last
//! tick, rather than whatever it managed to steal a console for.
//!
//! Which leaves the one lock the callback does take: this ring's own.
//! It is never held for longer than a copy of the audio actually
//! crossing — microseconds, against the tens of milliseconds a console's
//! lock is held for — so it cannot be the thing that starves anybody.
//! *Which* lock the callback waits on was always the point, not whether
//! there was one, so the ring is a mutex over a plain `Vec` drained off
//! the front: being lock-free bought nothing a listener could hear, and
//! cost a pile of hand-proved cursor arithmetic to have.
//!
//! # Taking audio back
//!
//! Rollback is what makes this more than a queue. Audio is not machine
//! state — no emulator's savestate carries the buffer a frontend reads
//! from — so when the engine restores a snapshot and re-simulates, the
//! span the speculation already voiced is still sitting there and the
//! re-simulation produces it a second time. The ring answers that by
//! letting the producer *rewind* ([`AudioIn::revoke_to`]): what is
//! pushed next is what comes after the mark, made again. What the
//! callback already read cannot be unplayed, so that much of it is
//! dropped on the way in, and the rest takes the place of what the
//! speculation left queued.
//!
//! Until it does, the speculation stays queued and plays on: making the
//! ticks again takes a deep rollback longer than a sound callback waits,
//! and an emptied queue was a gap in the sound at every one of them. The
//! corrected sound goes in once it reaches [`REMADE_AHEAD_SECS`] past
//! the listener, or as far as the speculation did.
//!
//! Because the backlog stays in the ring until it is genuinely played,
//! the revocable window is the whole queue depth — much more than a
//! console's own small ring could ever hold.
//!
//! # The seam
//!
//! When the listener already took part of the speculation, the corrected
//! sound starts right after the last speculated frame it heard. Where the
//! two versions differ that is a jump in the waveform, heard as a click.
//! So the speculation's unheard continuation is kept for a few
//! milliseconds ([`FADE_SECS`]) and the corrected sound fades in over it
//! ([`Ring::fade`]). Only what is played changes: the emulator never sees
//! this ring, so nothing about the simulation does.
//!
//! # Another speed at the same pitch
//!
//! A tick makes the same sound however long it lasts, so a match running
//! a little slow makes too little of it for the time it has to fill, and
//! playing it slower would lower the pitch. A console whose sound chip
//! can do it ([`Side::stretch_start`](crate::Side::stretch_start)) makes
//! each tick's sound as long as the tick instead: its notes simply last
//! longer, as if the music were played slower. The host says how fast
//! the game runs ([`AudioOut::set_speed`]), [`Pump`] has the ticks'
//! sound made at that length, and what is queued carries how much longer
//! it is than the console's own ([`AudioOut::stretch`]).

use num_traits::ToPrimitive;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Interleaved stereo, everywhere audio crosses this seam.
pub const CHANNELS: usize = 2;

/// Ceiling on one [`Side::drain_audio`](crate::Side) call, in frames —
/// a bound on the pump's scratch buffer. One tick of a 65536 Hz cart is
/// about 1100 frames, so a chunk this size takes any single tick's
/// production in one call and the loop below is only ever a guard.
const DRAIN_CHUNK: usize = 4096;

/// How long a rollback's corrected sound takes to fade in over the
/// speculation's, where the listener heard part of the speculation.
const FADE_SECS: f64 = 0.004;

/// The longest fade, in frames: [`FADE_SECS`] at 128 kHz. Its buffer is
/// allocated once, with the ring.
const FADE_MAX: usize = 512;

/// How far past the listener the sound made again after a rollback has
/// to reach before it takes the speculation's place: two sound
/// callbacks' worth, so none comes up short before the next tick of it.
const REMADE_AHEAD_SECS: f64 = 0.02;

/// The speeds a console's sound chip stretches the sound to: a match
/// easing off or held back by a slow PC, a live viewer catching up, and
/// a replay at half speed (down to 0.4 for a PC that falls short of
/// it). Past them (a replay at 2x and 4x) the host's
/// [`stretch`](crate::stretch) does it.
pub const STRETCH_SPEEDS: std::ops::RangeInclusive<f64> = 0.4..=1.3;

/// How far off native speed the stretching starts, and how close it
/// counts as native again: the first is 9 cents of pitch, which is what
/// the host's rate control may bend anyway.
const STRETCH_FROM: f64 = 0.005;
const STRETCH_UNTIL: f64 = 0.0025;

/// Ticks whose stretch is remembered, for a rollback to make them again
/// at the same length: more than one ever goes back.
const FACTORS_KEPT: usize = 256;

/// A ring of interleaved stereo frames with one producer and one
/// consumer, holding what has been published and not yet played.
///
/// Both ends reach it under the same lock, so neither can see half of
/// what the other did: a fill and a rewind cannot interleave, and what
/// is queued is simply the length of the queue.
struct Ring {
    /// The queue itself, oldest frame first: published, unplayed, and
    /// still revocable from the young end.
    frames: Vec<i16>,
    /// The coordinate the front of `frames` sits at — frames the
    /// consumer has taken, and so the floor a rewind may not go below.
    /// What makes [`AudioIn::produced`] something a snapshot can hold on
    /// to rather than a position that shifts as the queue drains.
    head: u64,
    /// How many frames the queue may hold before a push starts dropping.
    capacity: usize,
    /// The console's production rate in Hz, published by whoever pushes.
    /// Read per fill because a cart can change it at runtime — BN4+ flip
    /// from 32768 to 65536 after boot — and the whole resample ratio is
    /// built on it.
    rate: f64,
    /// The seam a rollback left where the listener had heard part of the
    /// speculation (see the module docs): what the speculation would
    /// have played next, from `fade_at`, for the corrected sound pushed
    /// there to fade in over. Empty when there is no seam to smooth.
    fade: Vec<i16>,
    /// The coordinate `fade`'s first frame sits at.
    fade_at: u64,
    /// The last frame the listener took: what a seam fades from when the
    /// speculation had nothing queued past it.
    last: [i16; CHANNELS],
    /// How many times its console's length what is queued is: from each
    /// coordinate on, oldest first. The front one is what plays now.
    stretches: std::collections::VecDeque<(u64, f64)>,
    /// A rollback's sound being made again, not yet in the queue.
    remake: Option<Remake>,
}

/// The sound after a rollback's mark, made again, while the speculation's
/// is still what is queued.
struct Remake {
    /// The rollback's mark: from here on the two versions may differ.
    from: u64,
    /// The coordinate the next push lands at.
    end: u64,
    /// What was made so far up to `end`, less what the listener had
    /// passed when it was pushed.
    frames: Vec<i16>,
    /// As [`Ring::stretches`], for `frames`.
    stretches: Vec<(u64, f64)>,
}

impl Ring {
    /// The coordinate the next push lands at.
    fn next(&self) -> u64 {
        self.remake.as_ref().map_or(self.published(), |m| m.end)
    }

    /// Queue `frames` at the young end, as many as fit.
    fn append(&mut self, frames: &[i16]) -> usize {
        // Never underflows: this is the only thing that grows the queue,
        // and it is what holds it to the capacity reserved up front, so
        // the extend below is a copy and never an allocation.
        let n = (frames.len() / CHANNELS).min(self.capacity - self.queued());
        let from = self.published();
        self.frames.extend_from_slice(&frames[..n * CHANNELS]);
        self.blend(from);
        n
    }

    /// What is queued from `at` on was made `stretch` times as long.
    fn stretch_from(&mut self, at: u64, stretch: f64) {
        if self.stretches.back().map_or(1.0, |(_, s)| *s) != stretch {
            self.stretches.push_back((at, stretch));
            self.settle_stretches();
        }
    }

    /// Put the sound made again in the speculation's place, once it
    /// reaches far enough.
    fn land(&mut self) {
        let ahead = (self.rate * REMADE_AHEAD_SECS) as u64;
        let enough = self.published().min(self.head + ahead);
        let Some(made) = self.remake.take_if(|m| m.end >= enough) else { return };
        // The listener heard past the mark: the corrected sound starts
        // mid-waveform, so a seam opens over what comes next there.
        if self.head > made.from {
            self.open_seam();
        }
        let at = self.head.max(made.from);
        self.frames.truncate((at - self.head) as usize * CHANNELS);
        while self.stretches.len() > 1 && self.stretches.back().is_some_and(|(from, _)| *from >= at) {
            self.stretches.pop_back();
        }
        // From the one `at` falls in on.
        let first = made.stretches.iter().rposition(|(from, _)| *from <= at).unwrap_or(0);
        for (from, stretch) in &made.stretches[first.min(made.stretches.len())..] {
            self.stretch_from(at.max(*from), *stretch);
        }
        let start = made.end - (made.frames.len() / CHANNELS) as u64;
        let passed = (at.saturating_sub(start) as usize * CHANNELS).min(made.frames.len());
        self.append(&made.frames[passed..]);
    }

    /// Forget the stretches played past.
    fn settle_stretches(&mut self) {
        while self.stretches.get(1).is_some_and(|(at, _)| *at <= self.head) {
            self.stretches.pop_front();
        }
    }

    /// Frames queued.
    fn queued(&self) -> usize {
        self.frames.len() / CHANNELS
    }

    /// Frames ever published: the coordinate the young end of the queue
    /// sits at.
    fn published(&self) -> u64 {
        self.head + self.queued() as u64
    }

    /// Hand `frames` over off the old end; the head follows them.
    fn take(&mut self, frames: usize) {
        if frames > 0 {
            let at = (frames - 1) * CHANNELS;
            self.last.copy_from_slice(&self.frames[at..at + CHANNELS]);
        }
        self.frames.drain(..frames * CHANNELS);
        self.head += frames as u64;
        self.settle_stretches();
    }

    /// Frames a seam's fade lasts at the current rate.
    fn fade_frames(&self) -> usize {
        ((self.rate * FADE_SECS).round() as usize).clamp(1, FADE_MAX)
    }

    /// The listener heard the speculation up to the head and a rollback
    /// is about to take back the rest: keep what would have played next
    /// (held at its last value where the queue runs out), for the
    /// corrected sound to fade in over.
    fn open_seam(&mut self) {
        let len = self.fade_frames();
        let queued = self.queued();
        let mut held = self.last;
        self.fade.clear();
        for i in 0..len {
            if i < queued {
                held.copy_from_slice(&self.frames[i * CHANNELS..(i + 1) * CHANNELS]);
            }
            self.fade.extend_from_slice(&held);
        }
        self.fade_at = self.head;
    }

    /// Fade the frames just pushed at coordinate `from` in over the
    /// seam's, where they overlap it.
    fn blend(&mut self, from: u64) {
        let len = (self.fade.len() / CHANNELS) as u64;
        let end = self.fade_at + len;
        let pushed_end = self.published();
        if self.fade.is_empty() || pushed_end <= self.fade_at || from >= end {
            return;
        }
        let start = from.max(self.fade_at);
        let stop = pushed_end.min(end);
        for c in start..stop {
            let i = (c - self.fade_at) as usize;
            let q = (c - self.head) as usize;
            // Weight of the corrected sound: rises to 1 just past the end.
            let w = (i + 1) as f32 / (len + 1) as f32;
            for ch in 0..CHANNELS {
                let old = self.fade[i * CHANNELS + ch] as f32;
                let new = self.frames[q * CHANNELS + ch] as f32;
                self.frames[q * CHANNELS + ch] = (old + (new - old) * w).round() as i16;
            }
        }
        if pushed_end >= end {
            self.fade.clear();
        }
    }
}

/// A ring sized to hold `capacity` frames, as the two ends that share
/// it: [`AudioIn`] for whoever runs the simulation, [`AudioOut`] for
/// whoever plays it.
///
/// Size it well past the queue a host means to hold: a producer that
/// runs out of room drops what will not fit, and the point of the ring
/// is that a burst — a seek chase, a device stall's catch-up — lands
/// somewhere the consumer can shed it deliberately.
pub fn channel(capacity: usize) -> (AudioIn, AudioOut) {
    let capacity = capacity.max(1);
    let ring = Arc::new(Mutex::new(Ring {
        // The whole capacity up front, since a push may not grow it
        // past that and a drain off the front never gives room back: the
        // allocation happens here and never again on either end's path.
        frames: Vec::with_capacity(capacity * CHANNELS),
        head: 0,
        capacity,
        // Stood in for until the first push, and only ever divided by:
        // the GBA's own rate is what every game a session runs produces
        // at, and a zero here would rebase the first fill's resampling.
        rate: 32768.0,
        fade: Vec::with_capacity(FADE_MAX * CHANNELS),
        fade_at: 0,
        last: [0; CHANNELS],
        stretches: Default::default(),
        remake: None,
    }));
    let sustain = Arc::new(Mutex::new(None));
    let dial = Arc::new(Dial {
        speed: AtomicU32::new(1.0f32.to_bits()),
        stretches: AtomicBool::new(false),
    });
    (
        AudioIn {
            ring: ring.clone(),
            sustain: sustain.clone(),
            dial: dial.clone(),
        },
        AudioOut { ring, sustain, dial },
    )
}

/// What the two ends tell each other about the speed.
struct Dial {
    /// The game's speed over native, as f32 bits, as the playing end
    /// last had it; 0 where the pitch is to follow the speed.
    speed: AtomicU32,
    /// The console heard can stretch its own sound.
    stretches: AtomicBool,
}

/// A console's sound chip kept playing at another speed than its game
/// (see [`Side::stretch_start`](crate::Side::stretch_start)).
pub trait Stretched: Send {
    /// A copy, for a rollback to come back to.
    fn boxed(&self) -> Box<dyn Stretched>;
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

/// A console's sound chip playing on by itself, as a real DS's does when
/// its CPUs stop: what the console would sound like from the end of the
/// sound published so far if its game froze there. The notes sounding go
/// on, each as its own instrument. A host plays it where the sound runs
/// out before the next tick is made (see [`AudioOut::take_sustain`]).
pub trait Sustain: Send {
    /// The next `out.len() / 2` stereo frames, interleaved, at
    /// [`rate`](Self::rate).
    fn render(&mut self, out: &mut [i16]);
    fn rate(&self) -> f64;
    /// For a console to capture into one it made before.
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

/// The newest [`Sustain`], handed from the producing end to the playing
/// one.
type SustainSlot = Arc<Mutex<Option<Box<dyn Sustain>>>>;

/// The producing end, held by whoever turns the simulation's crank.
pub struct AudioIn {
    ring: Arc<Mutex<Ring>>,
    sustain: SustainSlot,
    dial: Arc<Dial>,
}

impl AudioIn {
    /// Offer the sound chip as it stands at the end of what is published
    /// (swapped with `spare`, which gets back whatever was offered
    /// before, for the next capture to reuse).
    pub fn offer_sustain(&mut self, spare: &mut Option<Box<dyn Sustain>>) {
        std::mem::swap(&mut *self.sustain.lock().unwrap(), spare);
    }

    /// Publish interleaved stereo frames, dropping whatever will not
    /// fit. Answers with how many landed.
    ///
    /// Dropping the newest rather than making room is deliberate: a full
    /// ring means the consumer is already far past the level it steers
    /// for and is shedding the backlog from the oldest end itself.
    /// Racing it from this end would drop audio out of the middle of
    /// what is about to play.
    pub fn push(&mut self, frames: &[i16]) -> usize {
        self.push_stretched(frames, 1.0)
    }

    /// [`push`](Self::push) sound made `stretch` times as long as the
    /// console's own.
    pub fn push_stretched(&mut self, frames: &[i16], stretch: f64) -> usize {
        let mut ring = self.ring.lock().unwrap();
        let ring = &mut *ring;
        let count = frames.len() / CHANNELS;
        if let Some(made) = ring.remake.as_mut() {
            let from = made.end;
            made.end += count as u64;
            // Kept from where the listener is on: that never goes back.
            let heard = (ring.head.saturating_sub(from) as usize).min(count);
            if heard > 0 {
                // Then so is all that was kept before it.
                made.frames.clear();
            }
            made.frames.extend_from_slice(&frames[heard * CHANNELS..count * CHANNELS]);
            if heard < count && made.stretches.last().is_none_or(|(_, s)| *s != stretch) {
                made.stretches.push((from, stretch));
            }
            ring.land();
            return count - heard;
        }
        let from = ring.published();
        let n = ring.append(&frames[..count * CHANNELS]);
        if n > 0 {
            ring.stretch_from(from, stretch);
        }
        n
    }

    /// Whether the sound after a rollback is still being made again: what
    /// is queued ends where the speculation did, not where the last push
    /// does.
    pub fn remaking(&self) -> bool {
        self.ring.lock().unwrap().remake.is_some()
    }

    /// The game's speed over native, as the playing end has it
    /// ([`AudioOut::set_speed`]).
    pub fn speed(&self) -> f64 {
        f32::from_bits(self.dial.speed.load(Ordering::Relaxed)) as f64
    }

    /// Say whether the console heard can stretch its own sound.
    pub fn set_can_stretch(&mut self, can: bool) {
        self.dial.stretches.store(can, Ordering::Relaxed);
    }

    /// Frames ever published — the coordinate a snapshot marks so a
    /// rollback knows what its speculation voiced.
    pub fn produced(&self) -> u64 {
        self.ring.lock().unwrap().next()
    }

    /// Go back to `mark`: what is pushed from here on is the sound since
    /// then made again. It takes the place of what is queued past the
    /// mark; what the listener has already heard of that span is dropped
    /// from it, which is what stops the span being heard twice.
    pub fn revoke_to(&mut self, mark: u64) {
        let mut ring = self.ring.lock().unwrap();
        if let Some(made) = ring.remake.as_mut() {
            // Rolled back again before the last one was made good.
            let over = (made.end.saturating_sub(mark) as usize).min(made.frames.len() / CHANNELS);
            made.frames.truncate(made.frames.len() - over * CHANNELS);
            made.stretches.retain(|(at, _)| *at < mark);
            made.end = made.end.min(mark);
            made.from = made.from.min(mark);
        } else if ring.published() > mark {
            ring.remake = Some(Remake {
                from: mark,
                end: mark,
                frames: Vec::new(),
                stretches: Vec::new(),
            });
        }
    }

    /// Drop everything queued — a seek chase's fast-forward burst, or
    /// the tail of a seat a host just swapped away from, neither of
    /// which anyone wants to hear.
    ///
    /// The head stays where it is, so what comes next is published at
    /// the coordinates the discarded audio held: exactly what a rewind
    /// all the way back to the consumer would have done.
    pub fn clear(&mut self) {
        let mut ring = self.ring.lock().unwrap();
        ring.frames.clear();
        ring.fade.clear();
        ring.remake = None;
    }

    /// Publish the rate the console is producing at.
    pub fn set_sample_rate(&mut self, hz: f64) {
        if hz > 0.0 {
            self.ring.lock().unwrap().rate = hz;
        }
    }
}

/// The consuming end, held by whoever plays the sound. Every call here
/// takes the ring's lock and nothing else — never a console's — so a
/// device callback may use it directly.
pub struct AudioOut {
    ring: Arc<Mutex<Ring>>,
    sustain: SustainSlot,
    dial: Arc<Dial>,
}

impl AudioOut {
    /// Say how fast the game runs, over native: the ticks to come are
    /// made as long as they last, where the console can
    /// ([`can_stretch`](Self::can_stretch)) and the speed is one of
    /// [`STRETCH_SPEEDS`]. 0: make them as the console does, for a pitch
    /// that follows the speed.
    pub fn set_speed(&self, speed: f64) {
        self.dial.speed.store((speed as f32).to_bits(), Ordering::Relaxed);
    }

    /// Whether the console heard can stretch its own sound.
    pub fn can_stretch(&self) -> bool {
        self.dial.stretches.load(Ordering::Relaxed)
    }

    /// How many times as long as the console's own sound the oldest
    /// queued was made: 1, or 1 over the speed it was made for.
    pub fn stretch(&self) -> f64 {
        self.ring.lock().unwrap().stretches.front().map_or(1.0, |(_, s)| *s)
    }

    /// The sound chip as it stood at the end of the newest sound
    /// published, if the console offers one: to play where the sound
    /// runs out. Taken: the next tick offers a fresh one.
    pub fn take_sustain(&mut self) -> Option<Box<dyn Sustain>> {
        self.sustain.lock().unwrap().take()
    }

    /// Frames ready to play.
    pub fn available(&self) -> usize {
        self.ring.lock().unwrap().queued()
    }

    /// The rate the console is producing at, in Hz.
    pub fn sample_rate(&self) -> f64 {
        self.ring.lock().unwrap().rate
    }

    /// Take up to `out`'s worth, interleaved. Answers with the frames
    /// copied, which is short only when the ring is short.
    pub fn read(&mut self, out: &mut [i16]) -> usize {
        let mut ring = self.ring.lock().unwrap();
        let n = ring.queued().min(out.len() / CHANNELS);
        out[..n * CHANNELS].copy_from_slice(&ring.frames[..n * CHANNELS]);
        ring.take(n);
        n
    }

    /// Throw away up to `frames` of the oldest audio, answering with how
    /// much went. The backlog shed when a burst has put the queue far
    /// past the level a host steers for.
    pub fn skip(&mut self, frames: usize) -> usize {
        let mut ring = self.ring.lock().unwrap();
        let n = ring.queued().min(frames);
        ring.take(n);
        n
    }
}

/// Empty one console into nothing: the seat nobody is listening to, a
/// priming walk's sound, a seek chase's fast-forward burst. A console's
/// own buffer is small, so what is left in one is not left for long —
/// it is destroyed by the next thing written over it, which is how a
/// stale burst opens the span after it.
pub(crate) fn drop_audio(side: &mut dyn crate::Side, scratch: &mut Vec<i16>) {
    loop {
        scratch.resize(DRAIN_CHUNK * CHANNELS, 0);
        // A drain answers with the console's whole total, so anything
        // over a chunk means there is more behind it.
        if side.drain_audio(scratch) <= DRAIN_CHUNK {
            return;
        }
    }
}

/// Empty both of a pair's consoles into nothing — what a boot and a
/// seek landing want, whether or not anyone is listening to the pair.
pub(crate) fn drop_link_audio(link: &mut dyn crate::Link) {
    let mut scratch = Vec::new();
    for seat in 0..2 {
        drop_audio(&mut *link.side(seat), &mut scratch);
    }
}

/// Moving a console's audio into a ring, once, for every shape that
/// runs one.
///
/// A live pair, a lone console and a playback pair all do the same
/// thing — after the tick, while the console is still in hand, take what
/// it produced and publish it — and all three have the same rollback
/// to go through, so it lives here rather than three times over.
pub(crate) struct Pump {
    into: AudioIn,
    /// Which seat is being listened to, read every tick: a host can move
    /// the sound between seats mid-session (training's side swap) and
    /// nothing downstream should be rebuilt when it does.
    seat: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// What [`seat`](Self::seat) said last tick, so a swap can be
    /// noticed and the previous seat's tail dropped.
    playing: usize,
    /// Landing buffer for the drain. Reused because this runs every
    /// tick.
    scratch: Vec<i16>,
    /// The tick's sound: the console's own, and as the stretched chip
    /// makes it.
    plain: Vec<i16>,
    made: Vec<i16>,
    /// The sound chip playing at the game's speed, while that is off
    /// native.
    chip: Option<Chip>,
    /// How each tick's sound is made, from tick `first` on: a rollback's
    /// re-run makes the same lengths again, so the correction meets what
    /// was heard where it left off.
    plans: std::collections::VecDeque<Plan>,
    first: u64,
    /// Ticks taken: the next one's plan is this far in.
    ticks: u64,
    /// Counts the times everything was dropped: a chip marked before one
    /// is not to be gone back to.
    dropped: u64,
    /// The sound chip captured after a tick, before it is offered; and
    /// the one offered before, back for the next capture to reuse.
    spare: Option<Box<dyn Sustain>>,
}

/// How a tick's sound is made.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Plan {
    /// This many times as long as the console's own.
    Stretch(f64),
    /// As the console makes it, for any chip stretching it to give way.
    Plain,
}

struct Chip {
    chip: Box<dyn Stretched>,
    /// Gives way to the console's own sound over the next tick, whose
    /// first this many frames are from before it.
    leaving: Option<usize>,
}

impl Chip {
    fn copy(&self) -> Chip {
        Chip {
            chip: self.chip.boxed(),
            leaving: self.leaving,
        }
    }
}

/// Where the sound stood when a snapshot was taken ([`Pump::mark`]).
pub(crate) struct Mark {
    produced: u64,
    ticks: u64,
    dropped: u64,
    chip: Option<Chip>,
}

impl Pump {
    pub(crate) fn new(into: AudioIn, seat: std::sync::Arc<std::sync::atomic::AtomicUsize>) -> Self {
        let playing = seat.load(Ordering::Relaxed);
        Pump {
            into,
            seat,
            playing,
            scratch: Vec::new(),
            plain: Vec::new(),
            made: Vec::new(),
            chip: None,
            plans: Default::default(),
            first: 0,
            ticks: 0,
            dropped: 0,
            spare: None,
        }
    }

    /// A pump over a console with no seats to choose between.
    pub(crate) fn lone(into: AudioIn) -> Self {
        Pump::new(into, std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)))
    }

    /// Where the sound stands, for a snapshot to keep.
    pub(crate) fn mark(&self) -> Mark {
        Mark {
            produced: self.into.produced(),
            ticks: self.ticks,
            dropped: self.dropped,
            chip: self.chip.as_ref().map(Chip::copy),
        }
    }

    /// Go back to `mark`: the ticks since are about to be made again.
    pub(crate) fn revoke_to(&mut self, mark: &Mark) {
        self.into.revoke_to(mark.produced);
        if mark.dropped == self.dropped && mark.ticks >= self.first {
            self.ticks = mark.ticks;
            self.chip = mark.chip.as_ref().map(Chip::copy);
        } else {
            self.forget_stretch();
        }
    }

    fn forget_stretch(&mut self) {
        self.dropped += 1;
        self.chip = None;
        self.plans.clear();
        self.first = self.ticks;
    }

    /// Drop everything queued (a seek chase's burst).
    pub(crate) fn clear(&mut self) {
        self.into.clear();
        self.forget_stretch();
    }

    /// Empty a linked pair's consoles: the seat being listened to into
    /// the ring, the other one into nothing.
    ///
    /// The other one still gets emptied, because a console's own ring is
    /// small and holding a whole session's unheard audio in it means a
    /// seat swap would open with however much stale sound the ring
    /// happened to keep.
    pub(crate) fn pump(&mut self, link: &mut dyn crate::Link) {
        let seat = self.listening();
        self.take(&mut *link.side(seat));
        drop_audio(&mut *link.side(1 - seat), &mut self.scratch);
    }

    /// Empty a console booted alone.
    pub(crate) fn pump_console(&mut self, console: &mut dyn crate::Console) {
        self.take(&mut *console.side());
    }

    /// Empty a pair's consoles into nothing, and drop whatever is
    /// already queued: what a priming walk voiced before the session
    /// began, and what a seek chase's fast-forward piled up. Neither is
    /// audio anyone wants to hear.
    pub(crate) fn discard(&mut self, link: &mut dyn crate::Link) {
        drop_link_audio(link);
        self.clear();
    }

    /// The seat to listen to this tick, dropping the old seat's queued
    /// tail if it just changed — that audio belongs to a perspective the
    /// listener has left.
    fn listening(&mut self) -> usize {
        let seat = self.seat.load(Ordering::Relaxed) & 1;
        if seat != self.playing {
            self.playing = seat;
            self.clear();
        }
        seat
    }

    /// Empty one console, publishing what comes out.
    fn take(&mut self, side: &mut dyn crate::Side) {
        self.into.set_sample_rate(side.audio_sample_rate().to_f64().unwrap());
        self.into.set_can_stretch(side.can_stretch());

        self.plain.clear();
        loop {
            self.scratch.resize(DRAIN_CHUNK * CHANNELS, 0);
            // A drain fills as far as it goes and answers with the
            // console's whole total, so what landed is the total or a
            // chunk of it and anything over stays for the next pass.
            let total = side.drain_audio(&mut self.scratch);
            let got = total.min(DRAIN_CHUNK);
            self.plain.extend_from_slice(&self.scratch[..got * CHANNELS]);
            if total <= DRAIN_CHUNK {
                break;
            }
        }

        let factor = match self.plan(self.ticks) {
            Some(Plan::Stretch(factor)) => factor,
            _ => 1.0,
        };
        self.ticks += 1;
        let stretched = self.stretch(side, factor);

        let (sound, factor) = if stretched {
            (&self.made, factor)
        } else {
            (&self.plain, 1.0)
        };
        self.into.push_stretched(sound, factor);

        // The chip as it stands now is how the sound just published ends.
        // While a rollback's ticks are made again and not queued yet, the
        // sound queued ends where the speculation did, and the chip
        // offered then is still the one to play on from there: offering
        // these held the notes of another moment in a gap.
        if !self.into.remaking() {
            let offered = match self.chip.as_mut() {
                Some(chip) => side.capture_stretched_sustain(&mut *chip.chip, &mut self.spare),
                None => side.capture_sustain(&mut self.spare),
            };
            if offered {
                self.into.offer_sustain(&mut self.spare);
            }
        }

        self.plan_next(side);
    }

    fn plan(&self, tick: u64) -> Option<Plan> {
        self.plans.get(tick.checked_sub(self.first)? as usize).copied()
    }

    /// Make the tick's sound `factor` times as long into `made`. False
    /// while the console's own is what plays.
    fn stretch(&mut self, side: &mut dyn crate::Side, factor: f64) -> bool {
        let Some(chip) = self.chip.as_mut() else { return false };
        self.made.clear();
        if !side.stretch_advance(&mut *chip.chip, factor, &mut self.made) {
            self.chip = None;
            return false;
        }
        if let Some(before) = chip.leaving {
            // The console's own sound fades in where this tick starts in
            // it, and goes on from there.
            let own = &self.plain[(before * CHANNELS).min(self.plain.len())..];
            let rate = side.audio_sample_rate().to_f64().unwrap();
            let len = ((rate * FADE_SECS) as usize).min(own.len() / CHANNELS).min(self.made.len() / CHANNELS);
            self.made.truncate(len * CHANNELS);
            for (i, (made, own)) in self.made.iter_mut().zip(own).enumerate() {
                let w = (i / CHANNELS + 1) as f32 / (len + 1) as f32;
                *made = (*made as f32 + (*own as f32 - *made as f32) * w).round() as i16;
            }
            self.made.extend_from_slice(&own[len * CHANNELS..]);
            self.chip = None;
        }
        true
    }

    /// Settle how the next tick's sound is made, and have the chip
    /// stretching it take over or give way here, between the ticks.
    fn plan_next(&mut self, side: &mut dyn crate::Side) {
        let plan = match self.plan(self.ticks) {
            // Being made again after a rollback: as it was.
            Some(plan) => plan,
            None => {
                let speed = self.into.speed();
                let off = (speed - 1.0).abs();
                let plan = if !STRETCH_SPEEDS.contains(&speed) {
                    Plan::Plain
                } else if off < if self.chip.is_some() { STRETCH_UNTIL } else { STRETCH_FROM } {
                    Plan::Stretch(1.0)
                } else {
                    Plan::Stretch(1.0 / speed)
                };
                if self.plans.is_empty() {
                    self.first = self.ticks;
                }
                self.plans.push_back(plan);
                if self.plans.len() > FACTORS_KEPT {
                    self.plans.pop_front();
                    self.first += 1;
                }
                plan
            }
        };
        match self.chip.as_mut() {
            Some(chip) => {
                // At native speed every note that starts, starts where
                // the console's own does: once they all have, its sound
                // takes over with nothing to hear.
                let leave = plan == Plan::Plain || (plan == Plan::Stretch(1.0) && side.stretch_in_step(&mut *chip.chip));
                if leave {
                    chip.leaving = Some(side.stretch_console_behind(&mut *chip.chip));
                }
            }
            None => {
                if !matches!(plan, Plan::Plain) && plan != Plan::Stretch(1.0) {
                    self.chip = side.stretch_start().map(|chip| Chip { chip, leaving: None });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames counting up from `base`, so a test can tell which span it
    /// is looking at.
    fn ramp(base: i16, frames: usize) -> Vec<i16> {
        (0..frames as i16).flat_map(|i| [base + i, base + i]).collect()
    }

    #[test]
    fn frames_cross_in_order() {
        let (mut into, mut out) = channel(8);
        let mut buf = [0i16; 8 * CHANNELS];
        // Several times the capacity over, so the queue empties and
        // refills again and again.
        for round in 0..20i16 {
            assert_eq!(into.push(&ramp(round * 4, 4)), 4);
            assert_eq!(out.read(&mut buf[..4 * CHANNELS]), 4);
            assert_eq!(buf[..4 * CHANNELS], ramp(round * 4, 4)[..]);
        }
    }

    #[test]
    fn a_full_ring_drops_what_will_not_fit() {
        let (mut into, out) = channel(8);
        assert_eq!(into.push(&ramp(0, 6)), 6);
        assert_eq!(into.push(&ramp(6, 6)), 2);
        assert_eq!(out.available(), 8);
    }

    /// The rollback case: what the listener has not reached is taken
    /// back outright, and the re-simulation's version of it plays
    /// instead.
    #[test]
    fn unread_audio_made_again_takes_its_place() {
        let (mut into, mut out) = channel(64);
        into.push(&ramp(0, 10));
        let mark = into.produced();
        into.push(&ramp(100, 10));
        into.revoke_to(mark);

        // The corrected span lands where the speculation was.
        into.push(&ramp(200, 10));
        let mut buf = [0i16; 20 * CHANNELS];
        assert_eq!(out.read(&mut buf), 20);
        assert_eq!(buf[..10 * CHANNELS], ramp(0, 10)[..]);
        assert_eq!(buf[10 * CHANNELS..], ramp(200, 10)[..]);
    }

    /// What already played cannot be unplayed: that much of the sound
    /// made again is dropped, so it does not queue as an echo.
    #[test]
    fn what_was_heard_is_not_heard_again() {
        let (mut into, mut out) = channel(4096);
        into.push(&ramp(0, 10));
        let mark = into.produced();
        into.push(&ramp(1000, 10));
        let mut buf = [0i16; 16 * CHANNELS];
        assert_eq!(out.read(&mut buf), 16);
        into.revoke_to(mark);
        assert_eq!(into.produced(), mark);

        into.push(&ramp(1000, 200));
        assert_eq!(into.produced(), mark + 200);
        let mut rest = vec![0i16; 194 * CHANNELS];
        assert_eq!(out.read(&mut rest), 194);
        // Past the seam's fade, frame for frame.
        let fade = (32768.0 * FADE_SECS).round() as usize;
        assert_eq!(rest[fade * CHANNELS..], ramp(1006, 194)[fade * CHANNELS..]);
    }

    /// A deep rollback takes longer than what is queued lasts a sound
    /// callback or two: the speculation plays on until the sound made
    /// again is far enough past the listener, then that takes over where
    /// the listener is, with nothing left out or heard twice.
    #[test]
    fn the_speculation_plays_on_while_its_ticks_are_made_again() {
        const TICK: usize = 500;
        let (mut into, mut out) = channel(1 << 14);
        into.set_sample_rate(32768.0);
        let mark = into.produced();
        for t in 0..6 {
            into.push(&ramp((t * TICK) as i16, TICK));
        }
        let read = |out: &mut AudioOut, frames: usize| {
            let mut buf = vec![0i16; frames * CHANNELS];
            assert_eq!(out.read(&mut buf), frames, "the sound ran out");
            buf
        };
        let mut heard = read(&mut out, 1500);
        into.revoke_to(mark);
        // The same sound again: whatever is spliced must not show.
        for t in 0..6 {
            heard.extend(read(&mut out, 130));
            into.push(&ramp((t * TICK) as i16, TICK));
            // Past the listener by a tick or two: taken up.
            assert_eq!(into.remaking(), t < 5, "tick {t}, heard {}", heard.len() / CHANNELS);
        }
        assert_eq!(into.produced(), mark + 6 * TICK as u64);
        let left = out.available();
        heard.extend(read(&mut out, left));
        assert_eq!(heard, ramp(0, 6 * TICK));

        // Nothing heard past the mark, and far from it: at once.
        into.push(&ramp(0, 2 * TICK));
        let mark = into.produced();
        into.push(&ramp(5000, TICK));
        into.revoke_to(mark);
        into.push(&ramp(6000, TICK));
        assert!(!into.remaking());
        assert_eq!(out.available(), 3 * TICK);
        read(&mut out, 2 * TICK);
        assert_eq!(read(&mut out, TICK), ramp(6000, TICK));
    }

    /// The listener overtakes what was made again and kept: what comes
    /// after joins on where it stands. And a second rollback before the
    /// first one's sound was taken up.
    #[test]
    fn a_remake_the_listener_overtakes_or_rolled_back_again() {
        let (mut into, mut out) = channel(1 << 14);
        into.set_sample_rate(32768.0);
        let mut heard = vec![0i16; 100 * CHANNELS];
        let mark = into.produced();
        into.push(&ramp(0, 2000));
        out.read(&mut heard);
        into.revoke_to(mark);
        into.push(&ramp(0, 300));
        assert!(into.remaking());
        let mut more = vec![0i16; 400 * CHANNELS];
        out.read(&mut more);
        into.push(&ramp(300, 300));
        // Back to 200 again, past which 0..200 stays as made.
        into.revoke_to(mark + 200);
        assert_eq!(into.produced(), mark + 200);
        into.push(&ramp(200, 1000));
        assert_eq!(out.available(), 700);
        into.push(&ramp(1200, 800));
        assert!(!into.remaking());
        assert_eq!(out.available(), 1500);
        let mut rest = vec![0i16; 1500 * CHANNELS];
        out.read(&mut rest);
        assert_eq!(rest, ramp(500, 1500));

        // Heard to the end: the sound made again goes on from there.
        let mark = into.produced();
        into.push(&ramp(0, 100));
        out.read(&mut heard);
        into.revoke_to(mark);
        into.push(&ramp(0, 60));
        assert!(into.remaking());
        assert_eq!(out.available(), 0);
        into.push(&ramp(60, 60));
        assert!(!into.remaking());
        assert_eq!(out.available(), 20);
    }

    /// A console handing over a tick of audio at a time, with a total
    /// bigger than one call can carry.
    struct Console {
        queued: Vec<i16>,
        rate: num_rational::Ratio<u32>,
    }

    impl crate::Side for Console {
        fn frame(&mut self) -> Option<Vec<u8>> {
            None
        }

        fn audio_sample_rate(&mut self) -> num_rational::Ratio<u32> {
            self.rate
        }

        fn drain_audio(&mut self, out: &mut [i16]) -> usize {
            let total = self.queued.len() / CHANNELS;
            let written = total.min(out.len() / CHANNELS);
            out[..written * CHANNELS].copy_from_slice(&self.queued[..written * CHANNELS]);
            self.queued.drain(..written * CHANNELS);
            total
        }
    }

    /// A console whose sound counts up a frame at a time, and a chip
    /// that stretches it by saying each frame as many times over.
    #[derive(Default)]
    struct Counter {
        at: i16,
        queued: Vec<i16>,
        ticked: usize,
    }

    #[derive(Clone)]
    struct Repeats {
        at: i16,
    }

    impl Stretched for Repeats {
        fn boxed(&self) -> Box<dyn Stretched> {
            Box::new(self.clone())
        }

        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }

    /// A chip going on from this frame.
    struct GoesOn(i16);

    impl Sustain for GoesOn {
        fn render(&mut self, _: &mut [i16]) {}

        fn rate(&self) -> f64 {
            1000.0
        }

        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }

    impl Counter {
        fn tick(&mut self) {
            self.queued.extend(ramp(self.at, 10));
            self.at += 10;
            self.ticked = 10;
        }
    }

    impl crate::Side for Counter {
        fn frame(&mut self) -> Option<Vec<u8>> {
            None
        }

        fn audio_sample_rate(&mut self) -> num_rational::Ratio<u32> {
            num_rational::Ratio::from_integer(1000)
        }

        fn drain_audio(&mut self, out: &mut [i16]) -> usize {
            out[..self.queued.len()].copy_from_slice(&self.queued);
            self.queued.drain(..).count() / CHANNELS
        }

        fn can_stretch(&self) -> bool {
            true
        }

        fn stretch_start(&mut self) -> Option<Box<dyn Stretched>> {
            Some(Box::new(Repeats { at: self.at }))
        }

        fn stretch_advance(&mut self, chip: &mut dyn Stretched, factor: f64, out: &mut Vec<i16>) -> bool {
            let chip = chip.as_any_mut().downcast_mut::<Repeats>().unwrap();
            let n = (self.ticked as f64 * factor).round() as usize;
            out.extend((0..n).flat_map(|i| [chip.at + (i as f64 / factor) as i16; CHANNELS]));
            chip.at += self.ticked as i16;
            true
        }

        fn stretch_in_step(&mut self, chip: &mut dyn Stretched) -> bool {
            chip.as_any_mut().downcast_mut::<Repeats>().unwrap().at == self.at
        }

        fn capture_sustain(&mut self, into: &mut Option<Box<dyn Sustain>>) -> bool {
            *into = Some(Box::new(GoesOn(self.at)));
            true
        }
    }

    /// Off native speed the ticks' sound comes as long as the ticks; a
    /// rollback makes the same sound of them again, whatever the speed
    /// is by then; and back at native the console's own takes over.
    #[test]
    fn the_pump_stretches_the_ticks_and_makes_them_again_the_same() {
        let (into, mut out) = channel(1 << 12);
        let mut pump = Pump::lone(into);
        let mut console = Counter::default();
        let read = |out: &mut AudioOut| {
            let mut buf = vec![0i16; out.available() * CHANNELS];
            out.read(&mut buf);
            buf
        };

        out.set_speed(0.75);
        console.tick();
        pump.take(&mut console);
        assert_eq!(read(&mut out), ramp(0, 10));
        assert_eq!(out.stretch(), 1.0);

        // The next tick lasts 13 frames.
        console.tick();
        pump.take(&mut console);
        assert_eq!(out.available(), 13);
        read(&mut out);

        let (mark, at) = (pump.mark(), console.at);
        for _ in 0..2 {
            console.tick();
            pump.take(&mut console);
        }
        assert_eq!(out.stretch(), 1.0 / 0.75);
        let mut first = vec![0i16; 20 * CHANNELS];
        assert_eq!(out.read(&mut first), 20);
        out.set_speed(1.0);
        pump.revoke_to(&mark);
        console.at = at;
        for _ in 0..2 {
            console.tick();
            pump.take(&mut console);
        }
        first.extend(read(&mut out));
        let whole: Vec<i16> = (0..2).flat_map(|t| (0..13).flat_map(move |i| [20 + t * 10 + (i as f64 * 0.75) as i16; CHANNELS])).collect();
        assert_eq!(first, whole);

        // One more as planned, one to hand over in, then the console's.
        for _ in 0..3 {
            console.tick();
            pump.take(&mut console);
        }
        assert!(pump.chip.is_none());
        let rest = read(&mut out);
        assert_eq!(rest[rest.len() - 20 * CHANNELS..], ramp(50, 20)[..]);
        assert_eq!(out.stretch(), 1.0);
    }

    /// Whenever the sound runs out, in a rollback too, the chip offered
    /// goes on from the last frame of it.
    #[test]
    fn a_gap_holds_the_notes_where_the_sound_ends() {
        let ends = |out: &mut AudioOut, last: &mut i16| {
            let mut buf = vec![0i16; out.available() * CHANNELS];
            out.read(&mut buf);
            *last = buf.last().map_or(*last, |v| v + 1);
            let chip = out.take_sustain();
            chip.map(|mut chip| assert_eq!(chip.as_any_mut().downcast_mut::<GoesOn>().unwrap().0, *last))
        };
        // The gap comes after this many of the re-made ticks.
        for gap in 0..=7 {
            let (into, mut out) = channel(1 << 12);
            let mut pump = Pump::lone(into);
            let mut console = Counter::default();
            let (mark, at) = (pump.mark(), console.at);
            for _ in 0..7 {
                console.tick();
                pump.take(&mut console);
            }
            let mut last = 0;
            out.read(&mut [0i16; 40 * CHANNELS]);
            pump.revoke_to(&mark);
            console.at = at;
            for n in 0..=7 {
                if n == gap {
                    assert!(ends(&mut out, &mut last).is_some());
                }
                if n < 7 {
                    console.tick();
                    pump.take(&mut console);
                }
            }
            ends(&mut out, &mut last);
            assert_eq!(last, 70);
        }
    }

    /// A console with more queued than one drain call can carry still
    /// comes out whole — the pump loops until the console says it is
    /// empty.
    #[test]
    fn the_pump_empties_a_console_bigger_than_one_chunk() {
        let (into, out) = channel(1 << 16);
        let mut pump = Pump::lone(into);
        let mut console = Console {
            queued: ramp(0, DRAIN_CHUNK * 2 + 7),
            rate: num_rational::Ratio::from_integer(65_536),
        };
        pump.take(&mut console);
        assert_eq!(out.available(), DRAIN_CHUNK * 2 + 7);
        assert_eq!(out.sample_rate(), 65536.0);
    }

    /// What was heard comes off the oldest end of the sound made again, so
    /// what plays after a rollback picks up exactly where the listener left
    /// off rather than repeating the span.
    #[test]
    fn the_pump_drops_what_was_heard_already() {
        let (into, mut out) = channel(1 << 12);
        let mut pump = Pump::lone(into);
        let mut console = Console {
            queued: ramp(0, 10),
            rate: num_rational::Ratio::from_integer(32_768),
        };
        pump.take(&mut console);

        let mark = pump.mark();
        console.queued = ramp(100, 10);
        pump.take(&mut console);
        let mut buf = [0i16; 16 * CHANNELS];
        assert_eq!(out.read(&mut buf), 16);

        // Six of the speculated frames played, so six of the corrected
        // ten are owed and only the last four should reach the listener.
        pump.revoke_to(&mark);
        console.queued = ramp(200, 10);
        pump.take(&mut console);
        assert_eq!(out.available(), 4);
        assert_eq!(out.read(&mut buf), 4);
        // Frames 206.. of the correction, fading in over the
        // speculation's unheard 106..: always between the two, nearer
        // the correction the later it is.
        let mut previous = 0.0;
        for f in 0..4 {
            let (old, new, got) = (106.0 + f as f32, 206.0 + f as f32, buf[f * CHANNELS] as f32);
            let share = (got - old) / (new - old);
            // (Whole-number samples: a step of 100 rounds to 1%.)
            assert!(share > 0.0 && share < 1.0 && share + 0.011 >= previous, "frame {f}: {got}");
            previous = share;
        }
    }

    /// Past the fade, the corrected sound plays exactly; and a rollback
    /// the listener heard none of has no seam at all.
    #[test]
    fn a_seam_fades_then_plays_true() {
        let (mut into, mut out) = channel(1 << 12);
        into.set_sample_rate(32768.0);
        let fade = (32768.0 * FADE_SECS).round() as usize;
        into.push(&vec![1000; 10 * CHANNELS]);
        let mark = into.produced();
        into.push(&vec![1000; 300 * CHANNELS]);
        let mut buf = vec![0i16; 4 * CHANNELS];
        out.read(&mut buf);
        // Heard 10 of the old frames plus none of the speculation: no seam.
        into.revoke_to(mark);
        into.push(&vec![-1000; 300 * CHANNELS]);
        let mut all = vec![0i16; 306 * CHANNELS];
        assert_eq!(out.read(&mut all), 306);
        assert_eq!(all[6 * CHANNELS], -1000);

        // Now one the listener heard: 20 speculated frames played.
        let mark = into.produced();
        into.push(&vec![1000; 300 * CHANNELS]);
        let mut heard = vec![0i16; 20 * CHANNELS];
        out.read(&mut heard);
        into.revoke_to(mark);
        into.push(&vec![-1000; 320 * CHANNELS]);
        let mut rest = vec![0i16; 300 * CHANNELS];
        assert_eq!(out.read(&mut rest), 300);
        // Starts near the old level, ends on the new one exactly.
        assert!(rest[0] > 900, "{}", rest[0]);
        assert!(rest[(fade / 2) * CHANNELS].abs() < 100);
        assert!(rest[fade * CHANNELS..].iter().all(|&v| v == -1000));
    }

    /// A seam with nothing of the speculation left queued fades from the
    /// last frame the listener heard.
    #[test]
    fn a_seam_past_the_queue_fades_from_the_last_heard_frame() {
        let (mut into, mut out) = channel(1 << 12);
        let mark = into.produced();
        into.push(&vec![800; 8 * CHANNELS]);
        let mut buf = vec![0i16; 8 * CHANNELS];
        out.read(&mut buf);
        into.revoke_to(mark);
        into.push(&vec![0; 208 * CHANNELS]);
        let mut rest = vec![0i16; 200 * CHANNELS];
        assert_eq!(out.read(&mut rest), 200);
        assert!(rest[0] > 700, "{}", rest[0]);
        assert_eq!(rest[199 * CHANNELS], 0);
    }

    /// A seat swap drops what the seat being left had queued: it is a
    /// perspective the listener has moved off, and playing its tail
    /// under the new one is the burst a host would otherwise have to
    /// shed.
    #[test]
    fn a_seat_swap_drops_the_old_seats_tail() {
        let seat = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (into, out) = channel(1 << 12);
        let mut pump = Pump::new(into, seat.clone());
        let mut console = Console {
            queued: ramp(0, 10),
            rate: num_rational::Ratio::from_integer(32_768),
        };
        pump.take(&mut console);
        assert_eq!(out.available(), 10);

        seat.store(1, Ordering::Relaxed);
        assert_eq!(pump.listening(), 1);
        assert_eq!(out.available(), 0);
    }
}
