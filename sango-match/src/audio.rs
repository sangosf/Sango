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
//! letting the producer *rewind*: everything past the mark that the
//! callback has not read yet is un-published by truncating the queue,
//! which is a length store rather than a copy. What the callback already
//! read cannot be unplayed, so it comes back as a debt
//! ([`AudioIn::revoke_to`]'s return) that the next pushes pay off by
//! dropping the regeneration on the way in.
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

use num_traits::ToPrimitive;
use std::sync::atomic::Ordering;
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
}

impl Ring {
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
    }));
    let sustain = Arc::new(Mutex::new(None));
    (
        AudioIn {
            ring: ring.clone(),
            sustain: sustain.clone(),
        },
        AudioOut { ring, sustain },
    )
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
        let mut ring = self.ring.lock().unwrap();
        // Never underflows: this is the only thing that grows the queue,
        // and it is what holds it to the capacity reserved up front — so
        // the extend below is a copy and never an allocation.
        let n = (frames.len() / CHANNELS).min(ring.capacity - ring.queued());
        let from = ring.published();
        ring.frames.extend_from_slice(&frames[..n * CHANNELS]);
        ring.blend(from);
        n
    }

    /// Frames ever published — the coordinate a snapshot marks so a
    /// rollback knows what its speculation voiced.
    pub fn produced(&self) -> u64 {
        self.ring.lock().unwrap().published()
    }

    /// Take back everything published since `mark`, and answer with what
    /// could not be taken back.
    ///
    /// What the consumer has not reached is un-published by truncating
    /// the queue — no copying, and the room is taken again by the
    /// re-simulation. What it already read cannot be unplayed, so it
    /// comes back as a frame count: the caller owes that many frames of
    /// the regeneration, and dropping them on the way in is what stops
    /// the listener hearing the span twice.
    pub fn revoke_to(&mut self, mark: u64) -> u64 {
        let mut ring = self.ring.lock().unwrap();
        if ring.published() <= mark {
            return 0;
        }
        // The listener heard past the mark: the corrected sound will
        // start mid-waveform, so a seam opens over what it would have
        // heard next.
        if ring.head > mark {
            ring.open_seam();
        }
        // The floor: audio the consumer has taken is gone, whatever the
        // mark says.
        let kept = ring.head.max(mark);
        let keeping = (kept - ring.head) as usize * CHANNELS;
        ring.frames.truncate(keeping);
        kept - mark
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
}

impl AudioOut {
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
/// debt to settle, so it lives here rather than three times over.
pub(crate) struct Pump {
    into: AudioIn,
    /// Which seat is being listened to, read every tick: a host can move
    /// the sound between seats mid-session (training's side swap) and
    /// nothing downstream should be rebuilt when it does.
    seat: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// What [`seat`](Self::seat) said last tick, so a swap can be
    /// noticed and the previous seat's tail dropped.
    playing: usize,
    /// Frames of re-simulated audio still to swallow: the corrected
    /// regeneration of spans whose speculative version already played.
    /// See [`AudioIn::revoke_to`].
    debt: u64,
    /// Landing buffer for the drain. Reused because this runs every
    /// tick.
    scratch: Vec<i16>,
    /// The sound chip captured after a tick, before it is offered; and
    /// the one offered before, back for the next capture to reuse.
    spare: Option<Box<dyn Sustain>>,
}

impl Pump {
    pub(crate) fn new(into: AudioIn, seat: std::sync::Arc<std::sync::atomic::AtomicUsize>) -> Self {
        let playing = seat.load(Ordering::Relaxed);
        Pump {
            into,
            seat,
            playing,
            debt: 0,
            scratch: Vec::new(),
            spare: None,
        }
    }

    /// A pump over a console with no seats to choose between.
    pub(crate) fn lone(into: AudioIn) -> Self {
        Pump::new(into, std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)))
    }

    /// Frames ever published — what a snapshot marks.
    pub(crate) fn produced(&self) -> u64 {
        self.into.produced()
    }

    /// Take back everything published since `mark`, keeping whatever
    /// could not be taken back as debt against the regeneration.
    pub(crate) fn revoke_to(&mut self, mark: u64) {
        self.debt += self.into.revoke_to(mark);
    }

    /// Drop everything queued (a seek chase's burst).
    pub(crate) fn clear(&mut self) {
        self.into.clear();
        self.debt = 0;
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
        // The chip as it stands now is how the sound about to be
        // published ends.
        if side.capture_sustain(&mut self.spare) {
            self.into.offer_sustain(&mut self.spare);
        }
        loop {
            self.scratch.resize(DRAIN_CHUNK * CHANNELS, 0);
            // A drain fills as far as it goes and answers with the
            // console's whole total, so what landed is the total or a
            // chunk of it and anything over stays for the next pass.
            let total = side.drain_audio(&mut self.scratch);
            let got = total.min(DRAIN_CHUNK);
            if got == 0 {
                return;
            }
            // The debt comes off the oldest end of the fresh span, so
            // what is published picks up exactly where the listener left
            // off.
            let paid = self.debt.min(got as u64) as usize;
            self.debt -= paid as u64;
            self.into.push(&self.scratch[paid * CHANNELS..got * CHANNELS]);
            if total <= DRAIN_CHUNK {
                return;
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
    fn revoking_unread_audio_takes_it_back_with_no_debt() {
        let (mut into, mut out) = channel(64);
        into.push(&ramp(0, 10));
        let mark = into.produced();
        into.push(&ramp(100, 10));
        assert_eq!(into.revoke_to(mark), 0);
        assert_eq!(out.available(), 10);

        // The corrected span lands where the speculation was.
        into.push(&ramp(200, 10));
        let mut buf = [0i16; 20 * CHANNELS];
        assert_eq!(out.read(&mut buf), 20);
        assert_eq!(buf[..10 * CHANNELS], ramp(0, 10)[..]);
        assert_eq!(buf[10 * CHANNELS..], ramp(200, 10)[..]);
    }

    /// What already played cannot be unplayed, so it comes back as a
    /// debt instead — and paying it is what keeps the regeneration from
    /// queuing as an echo.
    #[test]
    fn revoking_played_audio_comes_back_as_debt() {
        let (mut into, mut out) = channel(64);
        into.push(&ramp(0, 10));
        let mark = into.produced();
        into.push(&ramp(100, 10));

        // The listener got six frames past the mark before the rollback.
        let mut buf = [0i16; 16 * CHANNELS];
        assert_eq!(out.read(&mut buf), 16);
        assert_eq!(into.revoke_to(mark), 6);

        // Four unread frames came back; the six that played are owed.
        assert_eq!(out.available(), 0);
    }

    /// A revoke reaching past everything the listener has left — the
    /// deepest rollback there is — empties the ring rather than
    /// confusing it, and what comes next is heard from where the
    /// listener stopped.
    #[test]
    fn a_revoke_past_the_whole_queue_empties_it() {
        let (mut into, mut out) = channel(64);
        into.push(&ramp(0, 10));
        let mut buf = [0i16; 10 * CHANNELS];
        out.read(&mut buf);
        let mark = into.produced();
        into.push(&ramp(50, 4));
        assert_eq!(into.revoke_to(mark - 6), 6);
        assert_eq!(out.available(), 0);
        into.push(&ramp(50, 3));
        assert_eq!(out.available(), 3);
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

    /// The debt is paid off the oldest end of the regeneration, so what
    /// plays after a rollback picks up exactly where the listener left
    /// off rather than repeating the span.
    #[test]
    fn the_pump_swallows_the_regeneration_it_owes() {
        let (into, mut out) = channel(1 << 12);
        let mut pump = Pump::lone(into);
        let mut console = Console {
            queued: ramp(0, 10),
            rate: num_rational::Ratio::from_integer(32_768),
        };
        pump.take(&mut console);

        let mark = pump.produced();
        console.queued = ramp(100, 10);
        pump.take(&mut console);
        let mut buf = [0i16; 16 * CHANNELS];
        assert_eq!(out.read(&mut buf), 16);

        // Six of the speculated frames played, so six of the corrected
        // ten are owed and only the last four should reach the listener.
        pump.revoke_to(mark);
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
        assert_eq!(into.revoke_to(mark), 20);
        into.push(&vec![-1000; 300 * CHANNELS]);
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
        assert_eq!(into.revoke_to(mark), 8);
        into.push(&vec![0; 200 * CHANNELS]);
        let mut rest = vec![0i16; 200 * CHANNELS];
        out.read(&mut rest);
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
