//! Scrubbing: the captures a seek bar's hover and drag preview read,
//! and a clip export's starting capture.

use super::*;

impl ReplaySession {
    /// The whole-pair capture best suited to jump-start a clip export
    /// at playhead tick `start`: the latest one strictly *before* it
    /// (keyframe store ∪ rewind ring), so the clip's first frame is
    /// still produced by a stepped tick rather than promised from a
    /// framebuffer we can't re-emit. `None` means the export falls
    /// back to simulating from boot.
    pub fn clip_start_capture(&self, start: u32) -> Option<Arc<sango_match::Capture>> {
        self.captures()?.nearest(start.checked_sub(1)?)
    }

    /// The display pair's captures, once it is up.
    fn captures(&self) -> Option<sango_match::Captures> {
        self.engine.captures.lock().unwrap().clone()
    }

    /// The captured snapshot nearest `target`, if any — backs the hover
    /// thumbnail above the scrub bar and the drag preview blit. Near the
    /// playhead the rewind window supplies exact frames; elsewhere it's
    /// the store's keyframes.
    ///
    /// Never waits on the pair (a seek holds it while it walks).
    pub fn nearest_snapshot(&self, target: u32) -> Option<NearestSnapshot> {
        let capture = self.captures()?.nearest(target)?;
        Some(NearestSnapshot {
            frames: capture.frames.clone(),
            local_player: self.engine.local_player,
        })
    }

    /// Blit the captured framebuffer of the snapshot nearest `target`
    /// straight into the shared display buffer — instant, emulation-free
    /// feedback while the user drags the scrubber. The exact landing
    /// happens on release via [`Self::seek_to`].
    ///
    /// Unless `force_keyframe`, the blit is skipped while the playhead's
    /// own (exact) frame is at least as close to `target` as the nearest
    /// snapshot — every drag starts by pressing on the handle, and
    /// jumping the display to a keyframe seconds away would glitch.
    /// Once a drag has swapped to keyframes the live frame is no longer
    /// in the buffer, so callers pass `force_keyframe` from then on.
    /// Returns whether a blit happened.
    pub fn scrub_preview(&self, target: u32, force_keyframe: bool) -> bool {
        let Some(snap) = self.nearest_snapshot(target) else {
            return false;
        };
        if !force_keyframe {
            let cur = self.current_tick();
            if cur.abs_diff(target) <= snap.frame_index().abs_diff(target) {
                return false;
            }
        }
        self.blit_snapshot(&snap);
        // Not for the drive loop to draw again: that would be the tick the
        // pair is at, where the drag started. The seek on release draws.
        self.perspective.capture_shown.store(false, Ordering::Relaxed);
        true
    }

    /// Blit the frame at exactly `target`, if a snapshot holds it —
    /// the scrub *press*'s preview. Unlike [`Self::scrub_preview`] this
    /// never substitutes a nearby keyframe: a click seeks to whatever
    /// tick is under the cursor, and blitting the nearest keyframe
    /// there would flash a wrong frame for the chase's duration before
    /// snapping to the real one. Nor with a display renderer on, whose
    /// picture a capture doesn't have: it would flash the native one.
    /// Returns whether a blit happened.
    pub fn scrub_preview_exact(&self, target: u32) -> bool {
        if self.perspective.display_drawn() {
            return false;
        }
        match self.nearest_snapshot(target) {
            Some(snap) if snap.frame_index() == target => {
                self.blit_snapshot(&snap);
                true
            }
            _ => false,
        }
    }

    /// Copy `snap`'s stored framebuffers into the display surfaces —
    /// see [`Perspective`].
    pub(super) fn blit_snapshot(&self, snap: &NearestSnapshot) {
        Perspective {
            shown_seat: Arc::new(AtomicUsize::new(snap.local_player)),
            displayed: self.perspective.displayed.clone(),
            published_seat: self.perspective.published_seat.clone(),
            idle_hidden: self.perspective.idle_hidden,
            rendering: self.perspective.rendering.clone(),
            surfaces: self.surfaces.clone(),
            swap_perspective: self.swap_perspective.clone(),
            local_player: snap.local_player,
            // A snapshot blit never touches the pair's renderer.
            display_renderer: self.display_renderer.clone(),
            pip_renderer: self.perspective.pip_renderer.clone(),
            redraw_gen: self.perspective.redraw_gen.clone(),
            capture_shown: self.perspective.capture_shown.clone(),
            display_applied: self.perspective.display_applied.clone(),
            held_odd: self.perspective.held_odd.clone(),
            native_size: self.layout.composite_size(),
            spare: self.perspective.spare.clone(),
        }
        .publish_frames(&snap.frames);
    }
}

/// A captured playback snapshot — what
/// [`ReplaySession::nearest_snapshot`] hands the scrub/hover UI.
pub struct NearestSnapshot {
    /// Both seats' frames as they were captured, owned as the seam's
    /// own capture type.
    frames: sango_match::LiveFrames,
    local_player: usize,
}

impl NearestSnapshot {
    /// The captured frame's position on the playhead scale.
    pub fn frame_index(&self) -> u32 {
        self.frames.tick
    }

    /// The pixels of the perspective the main screen shows: the
    /// recording's own player's, or the opponent's while `swapped`
    /// ([`ReplaySession::swap_perspective`]). Same RGBA8 as
    /// [`Session::frame`](crate::Session::frame). May be empty if the
    /// capture had no rendered frame.
    pub fn framebuffer(&self, swapped: bool) -> Vec<u8> {
        let seat = if swapped { 1 - self.local_player } else { self.local_player };
        self.frames.frames[seat].clone()
    }
}
