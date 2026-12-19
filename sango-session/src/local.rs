//! Plumbing the locally-simulated sessions share: the display surfaces
//! a pair of seats publishes into, and the speed dial single-player and
//! training pace to.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use num_traits::ToPrimitive;

/// The engine's native tick rate for `game`, in frames per second —
/// what a speed dial's 1.0× means and what an audio stream starts at.
pub(crate) fn native_fps(game: &sango_gamesupport::Game) -> f32 {
    game.pvp.tps().to_f32().unwrap()
}

/// A session's display: the main screen, the auxiliary (opponent/PiP)
/// screen, and the repaint wake, clone-shared between the session and
/// whatever publishes into it.
#[derive(Clone)]
pub(crate) struct Surfaces {
    pub(crate) screen: Arc<crate::Framebuffer>,
    /// The other seat's screen, written once per published frame while
    /// the auxiliary surface is on.
    pip: Arc<crate::Framebuffer>,
    /// Whether `pip` holds a frame from the current activation (cleared
    /// while off, so a stale capture never flashes on re-toggle).
    pip_fresh: Arc<AtomicBool>,
    show_pip: Arc<AtomicBool>,
    /// Repaint wake, fired once per published frame pair.
    pub(crate) wake: Arc<tokio::sync::Notify>,
}

impl Surfaces {
    pub(crate) fn new(layout: &sango_match::ScreenLayout, show_pip: bool) -> Self {
        Self {
            screen: crate::Framebuffer::new(layout),
            pip: crate::Framebuffer::new(layout),
            pip_fresh: Arc::new(AtomicBool::new(false)),
            show_pip: Arc::new(AtomicBool::new(show_pip)),
            wake: Arc::new(tokio::sync::Notify::new()),
        }
    }

    pub(crate) fn set_pip_visible(&self, visible: bool) {
        self.show_pip.store(visible, Ordering::Relaxed);
    }

    pub(crate) fn pip_visible(&self) -> bool {
        self.show_pip.load(Ordering::Relaxed)
    }

    /// Copy a (main, other) frame pair into the surfaces and wake the
    /// renderer. Either side may be absent — that surface keeps its last
    /// frame.
    pub(crate) fn publish(&self, main: Option<&[u8]>, other: Option<&[u8]>) {
        self.publish_scaled(main.map(|m| (1, m)), other.map(|o| (1, o)));
    }

    /// [`publish`](Self::publish) with the main frame at a display
    /// renderer's `scale`.
    pub(crate) fn publish_scaled(&self, main: Option<(u32, &[u8])>, other: Option<(u32, &[u8])>) {
        if let Some((scale, main)) = main {
            self.screen.write_scaled(scale, main);
        }
        if self.pip_visible() {
            if let Some((scale, other)) = other {
                self.pip.write_scaled(scale, other);
                self.pip_fresh.store(true, Ordering::Relaxed);
            }
        } else {
            self.pip_fresh.store(false, Ordering::Relaxed);
        }
        // One wake for the pair, after both surfaces are up.
        self.wake.notify_one();
    }

    /// [`publish_scaled`](Self::publish_scaled) swapping buffers with the
    /// surfaces (see [`crate::Framebuffer::swap_scaled`]): each slot gets
    /// the old frame's buffer back, for the next frame.
    pub(crate) fn publish_swapped(&self, main: Option<(u32, &mut Vec<u8>)>, other: Option<(u32, &mut Vec<u8>)>) {
        if let Some((scale, main)) = main {
            self.screen.swap_scaled(scale, main);
        }
        if self.pip_visible() {
            if let Some((scale, other)) = other {
                self.pip.swap_scaled(scale, other);
                self.pip_fresh.store(true, Ordering::Relaxed);
            }
        } else {
            self.pip_fresh.store(false, Ordering::Relaxed);
        }
        self.wake.notify_one();
    }

    /// [`publish_scaled`](Self::publish_scaled) with shared frames (see
    /// [`crate::Framebuffer::put_shared`]): each spare gets an old
    /// frame's buffer back when it was used up.
    pub(crate) fn publish_shared(
        &self,
        main: Option<(u32, std::sync::Arc<Vec<u8>>)>,
        other: Option<(u32, std::sync::Arc<Vec<u8>>)>,
        main_spare: &mut Vec<u8>,
        other_spare: &mut Vec<u8>,
    ) {
        if let Some((scale, main)) = main {
            self.screen.put_shared(scale, main, main_spare);
        }
        if self.pip_visible() {
            if let Some((scale, other)) = other {
                self.pip.put_shared(scale, other, other_spare);
                self.pip_fresh.store(true, Ordering::Relaxed);
            }
        } else {
            self.pip_fresh.store(false, Ordering::Relaxed);
        }
        self.wake.notify_one();
    }

    /// The auxiliary screen — `None` while it is off or before its first
    /// captured frame.
    pub(crate) fn pip_frame(&self) -> Option<Vec<u8>> {
        (self.show_pip.load(Ordering::Relaxed) && self.pip_fresh.load(Ordering::Relaxed)).then(|| self.pip.read())
    }

    /// [`pip_frame`](Self::pip_frame) at a display renderer's
    /// resolution, with its scale.
    pub(crate) fn pip_frame_scaled(&self) -> Option<(u32, std::sync::Arc<Vec<u8>>)> {
        (self.show_pip.load(Ordering::Relaxed) && self.pip_fresh.load(Ordering::Relaxed)).then(|| self.pip.read_scaled())
    }
}

/// A local session's speed dial: the engine's native rate and the
/// pacing target the drive loop and audio stream follow, as f32 bits.
/// Realtime by default; fast-forward raises it and the audio stream
/// compresses to match.
#[derive(Clone)]
pub(crate) struct Pacing {
    expected_fps: f32,
    fps_bits: Arc<AtomicU32>,
    /// The rate the drive loop is actually reaching, as f32 bits (`0` =
    /// not measured yet): [`note_tick`](Self::note_tick)'s average.
    achieved_bits: Arc<AtomicU32>,
    /// When the drive loop last ticked.
    last_tick: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    /// Counts the speed changes asked for ([`Self::set_speed`]): the
    /// sound takes one at once, where it rides out a dip in the pace.
    speed_epoch: Arc<AtomicU32>,
}

impl Pacing {
    pub(crate) fn new(game: &sango_gamesupport::Game) -> Self {
        Self::at(native_fps(game))
    }

    /// A dial for an engine whose native rate is `expected_fps`.
    pub(crate) fn at(expected_fps: f32) -> Self {
        Self {
            expected_fps,
            fps_bits: Arc::new(AtomicU32::new(expected_fps.to_bits())),
            achieved_bits: Arc::new(AtomicU32::new(0)),
            last_tick: Default::default(),
            speed_epoch: Arc::new(AtomicU32::new(0)),
        }
    }

    /// The drive loop stopped on purpose (a pause, a seek): the time
    /// until its next tick is not its pace. The rate it had carries on
    /// from there, so the sound resumes at the speed it stopped at.
    pub(crate) fn restart_clock(&self) {
        *self.last_tick.lock().unwrap() = None;
    }

    /// The drive loop ticked: fold it into the achieved rate, a ~0.3 s
    /// running average. A gap longer than a quarter second (a stall)
    /// is left out rather than read as a slow rate; the rate before it
    /// carries on. (It used to start the average over, so the first
    /// tick after a pause or seek set the sound's speed on its own,
    /// and a pause too short for the cut-off counted in full.)
    pub(crate) fn note_tick(&self) {
        const WINDOW: f32 = 0.3;
        let now = std::time::Instant::now();
        let last = self.last_tick.lock().unwrap().replace(now);
        let Some(last) = last else { return };
        let dt = now.duration_since(last).as_secs_f32();
        if dt <= 0.0 {
            return;
        }
        if dt > 0.25 {
            return;
        }
        let rate = 1.0 / dt;
        // Folded in only over the value it was computed from: a speed
        // change landing meanwhile ([`Self::set_speed`]) keeps its step.
        let _ = self
            .achieved_bits
            .try_update(Ordering::AcqRel, Ordering::Acquire, |bits| {
                let old = f32::from_bits(bits);
                let avg = if old > 0.0 {
                    old + (rate - old) * (dt / WINDOW).min(1.0)
                } else {
                    rate
                };
                Some(avg.to_bits())
            });
    }

    /// An audio stream over `audio_out` whose rate control follows this
    /// dial.
    pub(crate) fn audio_stream(&self, audio_out: sango_match::AudioOut, sample_rate: u32) -> crate::audio::Stream {
        // The sound follows the pace the loop actually reaches, not the
        // one it was asked for: a sim that can't make its target (two
        // DS consoles at 2x) produces less sound than the target would
        // play, and following the target ran the queue dry every few
        // fills — re-priming silences, the stutter.
        let target = self.fps_bits.clone();
        let achieved = self.achieved_bits.clone();
        crate::audio::Stream::new(
            audio_out,
            self.expected_fps,
            move || {
                let target = f32::from_bits(target.load(Ordering::Relaxed));
                let achieved = f32::from_bits(achieved.load(Ordering::Relaxed));
                if achieved > 0.0 {
                    // Never above the target (pacing jitter), and never
                    // below a quarter of it (a long frame isn't a pace).
                    achieved.clamp(target * 0.25, target)
                } else {
                    target
                }
            },
            sample_rate,
        )
        .speed_set_by(self.speed_epoch.clone())
    }

    /// An audio stream over `audio_out` that plays at this dial's target
    /// rate, whatever pace the drive loop is reaching: what a player's
    /// sound does, and what a live match's viewer needs. It only ever
    /// plays at 1x (or a short catch-up), where the pacer makes up a
    /// slow tick at once with the next ones, so the game's own timing
    /// stays exact and the queued sound covers the gap. Following the
    /// measured pace there turned every slow tick (a busy PC) into a dip
    /// in speed and pitch, and a pitch-keeper switch on and off.
    pub(crate) fn audio_stream_at_target(&self, audio_out: sango_match::AudioOut, sample_rate: u32) -> crate::audio::Stream {
        let target = self.fps_bits.clone();
        crate::audio::Stream::new(
            audio_out,
            self.expected_fps,
            crate::audio::Stream::fps_from_bits(target),
            sample_rate,
        )
        .speed_set_by(self.speed_epoch.clone())
    }

    /// Fast-forward pacing target: native rate × `factor`, clamped to
    /// `[1, 4×native]`. Above ~4× one audio callback interval's
    /// production overshoots the [`Stream`](crate::audio::Stream)
    /// discard cap and fast-forward turns into constant skips, so the
    /// clamp keeps it coherent.
    ///
    /// A change is a step, not a ramp: the measured pace jumps to the
    /// new target (it falls from there only if the loop can't reach it)
    /// and the sound takes the new speed on its next fill. Before, the
    /// pace's running average carried the old speed into the new one
    /// for a third of a second, and a kept pitch waited another 0.4 s
    /// before it engaged, so a speed change glided.
    pub(crate) fn set_speed(&self, factor: f32) {
        let target = (self.expected_fps * factor).clamp(1.0, self.expected_fps * 4.0);
        let old = f32::from_bits(self.fps_bits.swap(target.to_bits(), Ordering::AcqRel));
        if old != target {
            // The share of its target the loop was reaching carries over
            // (a PC that made 1.6x of 2x is asked 3.2x of 4x, not 4x, so
            // the sound doesn't outrun it); a loop keeping up takes the
            // new speed exactly.
            let achieved = f32::from_bits(self.achieved_bits.load(Ordering::Acquire));
            let share = if achieved > 0.0 && old > 0.0 {
                (achieved / old).clamp(0.25, 1.0)
            } else {
                1.0
            };
            let share = if share > 0.95 { 1.0 } else { share };
            self.achieved_bits.store((target * share).to_bits(), Ordering::Release);
            self.restart_clock();
            // Last, so a fill that sees the count sees the new speed.
            self.speed_epoch.fetch_add(1, Ordering::Release);
        }
    }

    pub(crate) fn fps_target(&self) -> f32 {
        f32::from_bits(self.fps_bits.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn achieved(p: &Pacing) -> f32 {
        f32::from_bits(p.achieved_bits.load(Ordering::Relaxed))
    }

    /// A pause in the middle of playback leaves the measured pace where
    /// it was: the sound resumes at the speed it stopped at.
    #[test]
    fn a_pause_is_not_a_pace() {
        let p = Pacing::at(60.0);
        for _ in 0..30 {
            p.note_tick();
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let before = achieved(&p);
        assert!(before > 20.0);
        p.restart_clock();
        std::thread::sleep(std::time::Duration::from_millis(120));
        p.note_tick();
        assert_eq!(achieved(&p), before);
        // A stall past the cut-off is left out too.
        std::thread::sleep(std::time::Duration::from_millis(300));
        p.note_tick();
        assert_eq!(achieved(&p), before);
    }

    /// A speed change is a step: the pace is the new target at once.
    #[test]
    fn a_speed_change_is_a_step() {
        let p = Pacing::at(60.0);
        let epoch = p.speed_epoch.load(Ordering::Relaxed);
        p.set_speed(2.0);
        assert_eq!(achieved(&p), 120.0);
        assert_eq!(p.speed_epoch.load(Ordering::Relaxed), epoch + 1);
        // The same speed again is no change.
        p.set_speed(2.0);
        assert_eq!(p.speed_epoch.load(Ordering::Relaxed), epoch + 1);
        p.set_speed(1.0);
        assert_eq!(achieved(&p), 60.0);
        // A loop reaching 80% of its target is asked 80% of the next.
        p.achieved_bits.store(48.0f32.to_bits(), Ordering::Relaxed);
        p.set_speed(2.0);
        assert_eq!(achieved(&p), 96.0);
    }
}
