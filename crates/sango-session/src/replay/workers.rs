//! The three loops a replay session needs run — playing, seeking, and
//! the prefetch pass — as workers a host gives threads to or
//! interleaves on one event loop.

use super::*;

/// Everything the playback half of a replay session needs, whoever is
/// driving it. A desktop gives each of the session's three concerns a
/// thread of its own (see [`Workers::split`]); a host with one loop
/// (the probe examples) has [`Driver`] interleave them.
pub(super) struct Playhead {
    pub(super) set: Arc<sango_match::ReplaySet>,
    pub(super) playback: SharedPlayback,
    pub(super) cursor: Arc<AtomicU32>,
    pub(super) paused: Arc<crate::PauseGate>,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) perspective: Perspective,
    /// The producing end of the ring the host's stream is already bound
    /// to, handed to the pair when the boot brings one up. `None` once
    /// it has been; until then the ring reads empty and the stream
    /// primes.
    pub(super) audio: Mutex<Option<sango_match::AudioIn>>,
    pub(super) seat: Arc<AtomicUsize>,
    /// Raised when the boot below is over — landed or failed — for the
    /// host's priming notice (see [`Engine::booted`]).
    pub(super) booted: Arc<AtomicBool>,
    /// Why the boot failed, if it did (see [`Engine::prime_error`]).
    pub(super) prime_error: Arc<Mutex<Option<sango_match::Error>>>,
    pub(super) speed: Arc<SpeedControl>,
    /// The viewer's timing log, when diagnostics are on.
    pub(super) timing: Mutex<Option<super::timing::TimingLog>>,
    /// A live viewer's hitches, logged every few seconds there are any.
    pub(super) hitches: Mutex<Hitches>,
    /// A live match's snapshot to jump to before the next tick.
    pub(super) jump: Arc<Mutex<Option<(u32, Arc<Vec<u8>>)>>>,
    /// A joining live viewer before its first snapshot: nothing played
    /// or shown (the match's start, its opening fade and all, isn't what
    /// it joined for).
    pub(super) held: Arc<AtomicBool>,
    /// Since its first snapshot, until it has caught up with the live
    /// match: the moves since the snapshot are run unseen and unheard, as
    /// fast as they go, and the match is shown from just behind its edge
    /// (shown at once, the sound ran fast for half a second).
    pub(super) joining: Arc<Mutex<Option<std::time::Instant>>>,
    /// The first tick shown after the last load (a live viewer's join or
    /// jump): the pictures of the two ticks after a load are still partly
    /// or wholly drawn by the console the state came from, a player's
    /// (the emulator shows a frame a tick late, and a state taken
    /// mid-frame carries the lines drawn so far). What the viewer's own
    /// consoles leave out of their pictures, a hidden Lock-On marker's
    /// polygons, is in them, so they are never shown
    /// ([`LOAD_UNSHOWN_TICKS`]).
    pub(super) shown_from: Arc<AtomicU32>,
    /// Set when the match is shown after a jump or the unseen catch-up:
    /// that work ran long (several ticks a step, a state's load), and
    /// the host's pacer, still on its old schedule, would make the time
    /// up by playing the next ticks back to back, seen and heard. The
    /// host restarts its cadence instead ([`DriveWorker::take_resync`]).
    pub(super) resync: AtomicBool,
    /// A live match being watched: it plays forward only, so its ticks
    /// are stepped without the per-tick captures (rewind ring, keyframes)
    /// that seeking needs.
    pub(super) live: bool,
    /// The display pair's captures once it is up, for the window to read
    /// without waiting on the pair (see [`Engine::captures`]).
    pub(super) captures: Arc<Mutex<Option<sango_match::Captures>>>,
}

impl Playhead {
    /// Boot + prime the display pair and show its first frame. Blocks
    /// for the priming walk — the one part of a session that can't be
    /// sliced, since it runs until the games' own traps say it's there.
    fn boot(&self) -> bool {
        let mut pb = match self.set.playback() {
            Ok(pb) => pb,
            // Torn down mid-prime — the host is waiting on this thread's
            // join, not on a session that will never come up. Nothing to
            // report: the session it would report to is going away.
            Err(sango_match::Error::Cancelled) => return false,
            Err(e) => {
                log::error!("replay: boot failed: {e:?}");
                *self.prime_error.lock().unwrap() = Some(e);
                // The view is watching a black frame for this.
                self.perspective.surfaces.wake.notify_one();
                return false;
            }
        };
        // Point the pair at the host's ring; the stream has been priming
        // on an empty one since the session was built.
        if let Some(into) = self.audio.lock().unwrap().take() {
            pb.play_audio(self.seat.clone(), into);
        }
        // Show the primed first frame while paused-at-start or still
        // spinning up (not a joining live viewer's: the match's start).
        if !self.held.load(Ordering::Relaxed) {
            self.perspective.publish_live(&mut pb);
        }
        // Forward only: a walk up to the live edge keeps no captures.
        pb.set_light_seeks(self.live);
        *self.captures.lock().unwrap() = Some(pb.captures());
        *self.playback.lock().unwrap() = Some(pb);
        true
    }

    /// Advance the playhead one tick, capturing and publishing it.
    /// `false` once there is nothing left to drive — cancelled, or the
    /// pair went away.
    fn step(&self) -> bool {
        if self.cancel.load(Ordering::Relaxed) {
            return false;
        }
        let started = std::time::Instant::now();
        let mut guard = self.playback.lock().unwrap();
        let locked = std::time::Instant::now();
        let Some(pb) = guard.as_mut() else { return false };
        let first = self.held.load(Ordering::Relaxed);
        if first && self.jump.lock().unwrap().is_some() {
            // The first snapshot: loaded unseen, then caught up below.
            let (frame, raw) = self.jump.lock().unwrap().take().unwrap();
            match pb.import_state(&raw, frame) {
                Ok(true) => {
                    self.cursor.store(frame, Ordering::Relaxed);
                    self.shown_from.store(frame.saturating_add(LOAD_UNSHOWN_TICKS), Ordering::Relaxed);
                    *self.joining.lock().unwrap() = Some(std::time::Instant::now());
                    self.held.store(false, Ordering::Relaxed);
                    log::info!("replay: joined at the snapshot of {frame}; catching up unseen");
                }
                Ok(false) => log::warn!("replay: the snapshot at {frame} didn't load"),
                Err(e) => log::warn!("replay: the snapshot at {frame} didn't load: {e:?}"),
            }
            return true;
        }
        if apply_jump(&self.jump, &self.cursor, &self.shown_from, &self.perspective, pb, &self.held) {
            self.resync.store(true, Ordering::Relaxed);
            self.speed.pacing().restart_clock();
            return true;
        }
        if first {
            // Joining: still waiting for the snapshot to start from.
            return true;
        }
        if self.joining.lock().unwrap().is_some() {
            // Catching up unseen: several ticks a call, up to just behind
            // the edge (the hold playback keeps), then shown.
            // A batch of moves short of the target: the next batch's
            // arrival then leaves it at the target, not behind it.
            let target = self.speed.live_target().saturating_sub(JOIN_UNDER_TARGET).max(1);
            for _ in 0..JOIN_TICKS_PER_STEP {
                // The ticks just after the load are run unseen whatever
                // the target ([`Playhead::shown_from`]).
                let unshown = load_unshown(&self.shown_from, pb);
                if pb.at_end() || (!unshown && pb.len().saturating_sub(pb.cursor()) <= target) {
                    break;
                }
                pb.step_muted();
            }
            self.cursor.store(pb.cursor(), Ordering::Relaxed);
            // The display renderers up meanwhile (the 3D one compiles for
            // a while when it starts; started as the match first showed,
            // playback stalled there and then had to catch up, seen and
            // heard), and drawing before the match is shown.
            let seat = self.perspective.settle_shown(pb);
            // (A finished recording caught up with has no more frames to
            // come: shown as it is.)
            let drawn = (pb.display_ready(seat)
                && (!self.perspective.surfaces.pip_visible() || pb.display_ready(1 - seat)))
                || (pb.at_end() && !pb.waiting_for_more());
            let shown = !load_unshown(&self.shown_from, pb);
            if drawn && shown && pb.len().saturating_sub(pb.cursor()) <= target {
                *self.joining.lock().unwrap() = None;
                self.speed.forget_behind();
                self.resync.store(true, Ordering::Relaxed);
                self.perspective.publish_live(pb);
                log::info!("replay: caught up at {}; showing the match", pb.cursor());
            }
            return true;
        }
        if pb.waiting_for_more() {
            // Caught up with a live match: nothing to play until more
            // of it arrives. The host keeps ticking; so do we.
            self.speed.follow_live(0);
            return true;
        }
        if pb.at_end() {
            // A recording that ended in the ticks after a load: its last
            // picture, unshown so far, is shown as it is.
            if after_load(&self.shown_from, pb.cursor()) {
                self.perspective.publish_live(pb);
            }
            self.paused.set(true);
            return true;
        }
        let (emulate, capture) = if self.live {
            let t = std::time::Instant::now();
            pb.step_bare();
            (t.elapsed(), std::time::Duration::ZERO)
        } else {
            let (_, [emulate, capture]) = pb.step_timed();
            (emulate, capture)
        };
        self.speed.pacing().note_tick();
        self.speed.follow_live(pb.len().saturating_sub(pb.cursor()));
        self.cursor.store(pb.cursor(), Ordering::Relaxed);
        self.speed.set_custom_screens(pb.players_in_custom_screen(), pb.custom_gauge_full(), pb.cursor());
        let publishing = std::time::Instant::now();
        if !load_unshown(&self.shown_from, pb) {
            self.perspective.publish_live(pb);
        }
        let done = std::time::Instant::now();
        drop(guard);
        let waited = locked - started;
        if waited + emulate + capture > SLOW_STEP {
            log::warn!(
                "replay: a slow tick at {}: waited {waited:.1?} for the pair (a seek holds it while it walks), emulated {emulate:.1?}, captured {capture:.1?}, published {:.1?}",
                self.cursor.load(Ordering::Relaxed),
                done - publishing
            );
        }
        if self.live {
            self.hitches.lock().unwrap().tick(started, emulate);
        }
        if let Some(log) = self.timing.lock().unwrap().as_mut() {
            log.tick(
                [locked - started, emulate, capture, done - publishing],
                self.speed.fps_target(),
                &self.perspective,
            );
        }
        true
    }
}

/// Make the jump waiting in `jump`, if there is one: load the snapshot,
/// move the playhead there and show it. `true` if there was one to make.
pub(super) fn apply_jump(
    jump: &Mutex<Option<(u32, Arc<Vec<u8>>)>>,
    cursor: &AtomicU32,
    shown_from: &AtomicU32,
    perspective: &Perspective,
    pb: &mut sango_match::Replay,
    held: &AtomicBool,
) -> bool {
    let Some((frame, raw)) = jump.lock().unwrap().take() else {
        return false;
    };
    let t = std::time::Instant::now();
    match pb.import_state(&raw, frame) {
        Ok(true) => {
            // The screens shown a tick after a jump are still the ones
            // drawn before it (the emulator shows a frame a tick late):
            // a few ticks on, as moves allow, before anything is shown
            // ([`Playhead::shown_from`]; if the moves aren't in yet, the
            // ticks that bring them).
            let from = frame.saturating_add(LOAD_UNSHOWN_TICKS);
            shown_from.store(from, Ordering::Relaxed);
            while pb.cursor() < from && pb.cursor() < pb.len() {
                pb.step_bare();
            }
            cursor.store(pb.cursor(), Ordering::Relaxed);
            held.store(false, Ordering::Relaxed);
            if !load_unshown(shown_from, pb) {
                perspective.publish_live(pb);
            }
            log::info!("replay: jumped to the snapshot at {frame} in {:.1?}", t.elapsed());
        }
        Ok(false) => log::warn!("replay: the snapshot at {frame} didn't load"),
        Err(e) => log::warn!("replay: the snapshot at {frame} didn't load: {e:?}"),
    }
    true
}

/// A live viewer's ticks late to start (the host loop or the tick before
/// it running long), with what the audio stream had to do meanwhile
/// ([`crate::audio::glitches`]): one log line per [`Hitches::EVERY`]
/// that had any, to find where a crackle came from.
#[derive(Default)]
pub(super) struct Hitches {
    last: Option<std::time::Instant>,
    since: Option<std::time::Instant>,
    late: u32,
    worst_gap: std::time::Duration,
    worst_tick: std::time::Duration,
}

impl Hitches {
    const EVERY: std::time::Duration = std::time::Duration::from_secs(10);
    /// A tick starting this long after the one before is late (60 a
    /// second is 16.7 ms apart).
    const LATE: std::time::Duration = std::time::Duration::from_millis(25);

    fn tick(&mut self, started: std::time::Instant, emulated: std::time::Duration) {
        if let Some(last) = self.last {
            let gap = started - last;
            if gap > Self::LATE {
                self.late += 1;
                self.worst_gap = self.worst_gap.max(gap);
            }
        }
        self.worst_tick = self.worst_tick.max(emulated);
        self.last = Some(started);
        let since = *self.since.get_or_insert(started);
        if started - since < Self::EVERY {
            return;
        }
        let [short, missing, silent, reprimes, skips, switches] = crate::audio::glitches::take();
        if self.late + short + silent + reprimes + skips + switches > 0 {
            log::info!(
                "spectate: last {:?}: {} ticks late (worst gap {:.1?}, slowest tick {:.1?}); audio: {short} short fills ({missing} frames missing), {silent} silent fills, {reprimes} re-primes, {skips} skips, {switches} pitch-keeping switches",
                Self::EVERY,
                self.late,
                self.worst_gap,
                self.worst_tick,
            );
        }
        *self = Self {
            last: self.last,
            since: Some(started),
            ..Default::default()
        };
    }
}

/// Ticks after a load whose pictures aren't the loading console's own
/// ([`Playhead::shown_from`]): two, and two more for a game that leaves
/// the geometry a load brought out of the picture (an SF3 battle's,
/// with the Lock-On hidden), drawn again in full from its second flush,
/// a battle frame (two ticks) later.
const LOAD_UNSHOWN_TICKS: u32 = 4;

/// Whether `cursor` is one of the ticks just after a load
/// ([`Playhead::shown_from`]). A seek since, back or on, leaves them
/// behind.
fn after_load(shown_from: &AtomicU32, cursor: u32) -> bool {
    let from = shown_from.load(Ordering::Relaxed);
    cursor < from && from - cursor <= LOAD_UNSHOWN_TICKS
}

/// Whether the pictures now are still a load's and so not shown: one of
/// the ticks just after it, in a recording that goes on (one that ended
/// there is shown as it is).
fn load_unshown(shown_from: &AtomicU32, pb: &sango_match::Replay) -> bool {
    // This order can't race the moves arriving: once more may not come,
    // the end is where it stays.
    let ended = !pb.waiting_for_more() && pb.at_end();
    after_load(shown_from, pb.cursor()) && !ended
}

/// Ticks a joining live viewer runs per drive step while catching up
/// unseen (a step comes 60 times a second): a few seconds behind takes
/// about a second.
const JOIN_TICKS_PER_STEP: usize = 6;
/// How far short of the hold's target that catch-up stops: a batch of
/// moves (six ticks).
const JOIN_UNDER_TARGET: u32 = 6;

/// A playback step slower than this is logged (with what took the time):
/// at 60 a second a step has 16.7 ms, so this is a visible hitch.
const SLOW_STEP: std::time::Duration = std::time::Duration::from_millis(50);

/// The playback loop, as something a host drives: boot on the first
/// tick, then advance the playhead one frame per tick at the rate
/// [`Drive::fps_target`] publishes.
///
/// Pausing is the host's too — a paused tick does nothing and says so,
/// so a thread can sleep on the gate and an event loop can just come
/// back later.
pub struct DriveWorker {
    pub(super) playhead: Playhead,
    pub(super) speed: Arc<SpeedControl>,
    pub(super) paused: Arc<crate::PauseGate>,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) booted: bool,
    /// The tick and window redraw count a paused picture was last settled
    /// at ([`Self::finish_paused_settle`]), so each change is tried once,
    /// not on every wake.
    pub(super) settled_at: std::sync::atomic::AtomicU64,
    /// A seek asked for gives up a settle's walk ([`Self::finish_paused_settle`]).
    pub(super) seek: Arc<SeekController>,
}

impl DriveWorker {
    /// A paused picture not yet what it should be (a swap the pause
    /// caught halfway, a renderer changed while paused that the window's
    /// short redraw couldn't settle), with nothing ticking to settle it:
    /// the tick drawn again, from as far back as that takes. Here, where
    /// the loop only waits, not on the window's thread.
    fn finish_paused_settle(&self) {
        let ph = &self.playhead;
        let perspective = &ph.perspective;
        let needed = match ph.playback.try_lock() {
            Ok(mut guard) => match guard.as_mut() {
                Some(pb) => {
                    // A live match's jump queued while the pair was busy
                    // (only playing ticks take it up otherwise).
                    apply_jump(&ph.jump, &ph.cursor, &ph.shown_from, perspective, pb, &ph.held);
                    perspective.settle_needed(pb)
                }
                None => false,
            },
            // A seek's walk: its landing draws the picture.
            Err(_) => return,
        };
        let at = (u64::from(ph.cursor.load(Ordering::Relaxed)) << 32)
            | u64::from(perspective.redraw_gen.load(Ordering::Relaxed));
        if !needed || self.settled_at.load(Ordering::Relaxed) == at {
            return;
        }
        // Given up for a close, a play or a seek, which all draw anew.
        let stop = || self.cancel.load(Ordering::Relaxed) || !self.paused.paused() || self.seek.pending_target().is_some();
        perspective.redraw_paused_within(&ph.playback, super::DRIVE_REDRAW_REACH, &stop);
        if !stop() {
            self.settled_at.store(at, Ordering::Relaxed);
        }
    }

    /// Whether the host's pacer should start its cadence over from now
    /// (see [`Playhead::resync`]); once per time it's set.
    pub fn take_resync(&self) -> bool {
        self.playhead.resync.swap(false, Ordering::Relaxed)
    }

    /// Boot the display pair if this is the first tick. Blocks for the
    /// priming walk; `false` if it failed, which ends the session.
    fn boot_if_needed(&mut self) -> bool {
        if self.booted {
            return true;
        }
        self.booted = true;
        let ok = self.playhead.boot();
        // Published either way, and after the boot has put its first
        // frame up: the wait is over even when it ended badly, and a
        // notice still saying "starting" would be claiming progress
        // that isn't coming. What went wrong travels in `prime_error`.
        self.playhead.booted.store(true, Ordering::Release);
        ok
    }

    /// Whether the user has playback stopped. A host that can park
    /// (a thread) should, rather than spinning on ticks that do nothing.
    pub fn paused(&self) -> bool {
        self.paused.paused()
    }

    /// Park until unpaused, for a host that has a thread to park.
    pub fn wait_while_paused(&self) {
        self.finish_paused_settle();
        self.paused.wait();
        // Paused time is not the drive loop's pace.
        self.speed.pacing().restart_clock();
    }
}

impl crate::Drive for DriveWorker {
    fn tick(&mut self) -> bool {
        if self.cancel.load(Ordering::Relaxed) {
            return false;
        }
        if !self.boot_if_needed() {
            return false;
        }
        if self.paused.paused() {
            self.speed.pacing().restart_clock();
            self.finish_paused_settle();
            return true;
        }
        self.playhead.step()
    }

    fn fps_target(&self) -> f32 {
        self.speed.fps_target()
    }
}

/// The seek loop: chases the targets the transport bar requests.
pub struct SeekWorker {
    pub(super) seek: Arc<SeekController>,
    pub(super) playback: SharedPlayback,
    pub(super) cursor: Arc<AtomicU32>,
    pub(super) paused: Arc<crate::PauseGate>,
    pub(super) perspective: Perspective,
    pub(super) speed: Arc<SpeedControl>,
}

impl SeekWorker {
    /// Advance an in-flight chase by at most `budget` ticks, starting
    /// one if a request is pending. `true` while a chase is still
    /// walking — a pumped host should come straight back rather than
    /// advancing playback underneath it.
    pub fn step(&self, budget: u32) -> bool {
        let mut guard = self.playback.lock().unwrap();
        let Some(pb) = guard.as_mut() else { return false };
        // A capture holds only the native picture, the software
        // renderer's: with a display renderer on, the tick landed on is
        // drawn with it below and the picture before stays up until then.
        // (A live match's viewer keeps no captures to draw it from.)
        let draw = self.perspective.display_drawn() && !self.perspective.idle_hidden;
        let mut capture = None;
        let step = pb.seek_step(
            &self.seek,
            budget,
            &mut |tick| self.cursor.store(tick, Ordering::Relaxed),
            &mut |frames| {
                if draw {
                    capture = Some(frames.clone());
                } else {
                    self.perspective.publish_frames(frames);
                }
            },
            &mut || self.paused.set(false),
        );
        let working = step == sango_match::SeekStep::Working;
        // Also a landing with no capture of its own, on the tick the pair
        // was at already: a drag's previews may be up.
        if draw && step == sango_match::SeekStep::Landed {
            // Given up for a newer seek, whose landing is drawn instead.
            // The pair is held all along: a playback resumed by the
            // landing goes on after this.
            let stop = || self.seek.pending_target().is_some() || self.seek.is_cancelled();
            if !self.perspective.redraw(pb, super::DRIVE_REDRAW_REACH, &stop) && !stop() {
                if let Some(frames) = &capture {
                    self.perspective.publish_frames(frames);
                }
            }
        }
        if step != sango_match::SeekStep::Idle {
            // The drive loop waited on the pair for the chase: that wait
            // is not its pace. Cleared with the pair still held, so the
            // drive loop's next tick sees it.
            self.speed.pacing().restart_clock();
        }
        self.speed.set_custom_screens(pb.players_in_custom_screen(), pb.custom_gauge_full(), pb.cursor());
        working
    }

    /// Where the seek asked for is going, if one is.
    pub fn pending_target(&self) -> Option<u32> {
        self.seek.pending_target()
    }

    /// The playhead now.
    pub fn cursor(&self) -> u32 {
        self.cursor.load(Ordering::Relaxed)
    }

    /// Park until a seek is requested, or the session shuts down
    /// (`false`). What a host's seek thread waits on between chases; a
    /// pumped host just keeps calling [`SeekWorker::step`], which does
    /// nothing until there's something to chase.
    pub fn wait_for_request(&self) -> bool {
        self.seek.wait_for_request()
    }
}

/// The prefetch loop: races its own pair through the whole stream for
/// keyframes, round marks and (when the host asked for them) the
/// match-stats analysis. Where the engine allows, that pair opens by
/// landing on the display pair's primed first state rather than
/// walking a prime of its own.
pub struct PrefetchWorker {
    pub(super) set: Arc<sango_match::ReplaySet>,
    /// The session's mark list, when the host didn't already know where
    /// the rounds fall and the pass has to find them.
    pub(super) round_marks: Option<Arc<Mutex<Vec<u32>>>>,
    /// The session's progress mirror ([`Engine::prefetch_progress`]),
    /// refreshed from the pass once per slice — like the marks.
    pub(super) progress: Arc<AtomicU32>,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) pass: Option<sango_match::StatsPass>,
    /// What the pass produced, kept so a host can take it after the
    /// loop.
    pub(super) finished: Option<sango_match::analysis::MatchStats>,
    /// The pass finished, failed, or was cancelled — don't reopen it.
    pub(super) done: bool,
}

impl PrefetchWorker {
    /// Advance the pass, opening it on the first call. `false` once the
    /// pass is done (or was never wanted).
    ///
    /// Deliberately the host's to schedule: this is background work
    /// competing with playback for the same thread, so *when* and *how
    /// much* is its call.
    pub fn step(&mut self, budget: u32) -> bool {
        if self.done {
            return false;
        }
        if self.cancel.load(Ordering::Relaxed) {
            self.done = true;
            return false;
        }
        if self.pass.is_none() {
            // Reuses the display pair's primed state where the engine
            // allows, so the open blocks until the drive worker's boot
            // lands — the same second or two a walk of its own costs,
            // minus the walk.
            match self.set.stats_reusing_playback() {
                Ok(mut pass) => {
                    // The pass reports every tick into the session's
                    // cell from here on, so the scrub bar's shading
                    // tracks it continuously — a slice is sized for how
                    // often this loop wants control back, which is far
                    // coarser than what a bar should move in.
                    pass.report_progress_into(self.progress.clone());
                    self.pass = Some(pass);
                }
                Err(sango_match::Error::Cancelled) => {
                    self.done = true;
                    return false;
                }
                Err(e) => {
                    log::error!("replay prefetch failed to open: {e:?}");
                    self.done = true;
                    return false;
                }
            }
        }
        let Some(pass) = self.pass.as_mut() else {
            return false;
        };
        // No progress store here: the pass publishes its own, per tick.
        match pass.step(budget) {
            Ok(true) => {
                self.mirror_marks();
                true
            }
            Ok(false) => {
                self.mirror_marks();
                self.finished = self.pass.take().and_then(|p| p.finish());
                self.done = true;
                false
            }
            Err(e) => {
                log::error!("replay prefetch failed: {e:?}");
                self.pass = None;
                self.done = true;
                false
            }
        }
    }

    /// Copy whatever round boundaries the pass has found so far into the
    /// session's list, so the scrub bar picks each one up as the pass
    /// crosses it rather than all at once at the end. A fold in progress
    /// is a truthful prefix — the boundaries it has are real, and the
    /// ones it hasn't reached simply aren't drawn yet.
    fn mirror_marks(&self) {
        let (Some(into), Some(pass)) = (self.round_marks.as_ref(), self.pass.as_ref()) else {
            return;
        };
        let Some(found) = pass.preview().map(|s| s.round_marks()) else {
            return;
        };
        *into.lock().unwrap() = found;
    }

    /// Caught up with a live match: nothing to do until more of it
    /// arrives, so a host with a thread can sleep a little.
    pub fn waiting(&self) -> bool {
        self.pass.as_ref().is_some_and(|p| p.waiting_for_more())
    }

    /// The fold so far, for a host previewing the chart mid-pass.
    pub fn preview(&self) -> Option<sango_match::analysis::MatchStats> {
        self.pass.as_ref()?.preview()
    }

    /// The finished statistics, once [`step`](Self::step) has reported
    /// the pass over. The host writes the cache.
    pub fn finished(&self) -> Option<sango_match::analysis::MatchStats> {
        self.finished.clone()
    }
}

/// The three loops a replay session needs run, before anyone has
/// decided what runs them.
pub struct Workers {
    pub drive: DriveWorker,
    pub seek: SeekWorker,
    pub prefetch: PrefetchWorker,
}

impl Workers {
    /// Take the three loops apart, for a host that gives each a thread.
    pub fn split(self) -> (DriveWorker, SeekWorker, PrefetchWorker) {
        (self.drive, self.seek, self.prefetch)
    }

    /// Fold them into one driver, for a host with a single event loop.
    pub fn into_driver(self) -> Driver {
        Driver {
            drive: self.drive,
            seek: self.seek,
            prefetch: self.prefetch,
        }
    }
}

/// All three replay loops on one thread of control, a slice at a time.
///
/// A seek in flight owns the tick — advancing playback underneath a
/// chase would fight it — and otherwise the playhead advances. The
/// prefetch pass is *not* in here: it's background work on the same
/// thread, so the host schedules it with
/// [`Driver::prefetch_step`] out of whatever the frame left over.
pub struct Driver {
    pub(super) drive: DriveWorker,
    pub(super) seek: SeekWorker,
    pub(super) prefetch: PrefetchWorker,
}

impl Driver {
    /// Ticks of chase per pumped frame. A seek is the user waiting, so
    /// it gets the most.
    const SEEK_SLICE: u32 = 64;

    /// Advance the prefetch pass, opening its pair on the first call.
    /// `false` once the pass is done (or was never wanted).
    ///
    /// Deliberately not part of [`Drive::tick`]: this is background work
    /// that competes with playback for the same thread, so *when* and
    /// *how much* is the host's to decide.
    pub fn prefetch_step(&mut self, budget: u32) -> bool {
        self.prefetch.step(budget)
    }
}

impl crate::Drive for Driver {
    fn tick(&mut self) -> bool {
        if self.seek.step(Self::SEEK_SLICE) {
            // A chase is mid-walk: it owns this tick.
            return true;
        }
        self.drive.tick()
    }

    fn fps_target(&self) -> f32 {
        self.drive.fps_target()
    }
}
